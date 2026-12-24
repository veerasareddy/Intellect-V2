//! `cargo xtask release` builds the installers of this system. No build of M0 has a certificate of
//! the owner, so each one is an OWNER BUILD (25 §1).

use crate::arch::field;
use crate::smoke::without_database;
use crate::{NOT_FROM_CARGO, notices, step_result, workspace_root};
use serde_json::{Value, json};
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The one version of the bundler. The CI job `installer` installs the same one.
const TAURI_CLI: &str = "2.13.1";

/// The installers of 25 §1: the system that builds it, the folder of the bundler, and the ending.
pub const INSTALLERS: [(&str, &str, &str); 4] = [
    ("linux", "appimage", "AppImage"),
    ("linux", "deb", "deb"),
    ("macos", "dmg", "dmg"),
    ("windows", "msi", "msi"),
];

/// The file beside the installers, in the form that `shasum -c` reads.
pub const CHECKSUMS: &str = "SHA256SUMS";

/// The notices of third parties inside an installer.
pub const NOTICES: &str = "THIRD-PARTY-NOTICES.txt";

/// The variables that steer the bundler, its signing, the signing of an AppImage, the profile of
/// cargo or the build of the UI begin so. `TAURI_CONFIG` would replace the window policy of the
/// app, and debug assertions in the profile turn its inspector on.
const REFUSED: [&str; 5] = ["APPLE_", "CARGO_PROFILE_", "LDAI_SIGN", "TAURI_", "VITE_"];

const SHA256: &str = "for (const file of process.argv.slice(1)) { \
    const hash = require('node:crypto').createHash('sha256'); \
    console.log(hash.update(require('node:fs').readFileSync(file)).digest('hex')) }";

/// Finds the program of that name.
pub type Tool<'a> = &'a dyn Fn(&str) -> PathBuf;

pub fn run() -> Result<(), String> {
    let cargo = env::var_os("CARGO").ok_or(NOT_FROM_CARGO)?;
    let root = workspace_root(env::var_os("CARGO_MANIFEST_DIR"))?;
    let set = env::vars_os().map(|(name, _)| name);
    let folder = release(&root, set, env::consts::OS, &|name| match name {
        "cargo" => cargo.clone().into(),
        // A script there, which is only found under its whole name.
        "npm" if cfg!(windows) => "npm.cmd".into(),
        _ => name.into(),
    })?;
    println!("xtask: the installers are in {}", folder.display());
    Ok(())
}

/// Builds the UI and the installers of `os`, and gives the folder that holds them. `set` names the
/// variables of the environment.
fn release(
    root: &Path,
    set: impl Iterator<Item = OsString>,
    os: &str,
    tool: Tool,
) -> Result<PathBuf, String> {
    refuse(set)?;
    if INSTALLERS.iter().all(|(system, ..)| *system != os) {
        return Err(format!("xtask: no installer is built on {os} (25 §1)"));
    }
    let ui = root.join("ui");
    if !ui.join("node_modules").is_dir() {
        return Err("xtask: the packages of the UI are missing: run `npm ci` in `ui/`".to_owned());
    }
    for entry in fs::read_dir(&ui).map_err(|error| failed("read", &ui, &error))? {
        let entry = entry.map_err(|error| failed("read", &ui, &error))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        // Vite reads its variables, and the mark of a changed tree does not show it.
        if name.to_lowercase().starts_with(".env") {
            return Err(format!("xtask: `ui/{name}` would change what is built"));
        }
    }
    let ask = |name, args: &[&str]| output(Command::new(tool(name)).args(args).current_dir(root));
    bundler(ask("cargo", &["tauri", "--version"]))?;
    let commit = ask("git", &["rev-parse", "HEAD"])?;
    let changes = ask("git", &["status", "--porcelain"])?;
    let mark = if changes.is_empty() { "" } else { "-modified" };
    let metadata = ask("cargo", &["metadata", "--format-version", "1", "--locked"])?;
    let metadata: Value = serde_json::from_str(&metadata)
        .map_err(|error| format!("xtask: the output of `cargo metadata` is not JSON: {error}"))?;
    let target = Path::new(field(&metadata, "target_directory", Value::as_str)?);
    let sysroot = ask("rustc", &["--print", "sysroot"])?;
    let library = Path::new(sysroot.trim()).join("share/doc/rust/COPYRIGHT-library.html");

    let mut build_ui = Command::new(tool("npm"));
    step(build_ui.args(["run", "build"]).current_dir(&ui))?;
    // It is embedded in the program, where the smoke test cannot see a file that `ui/public` held.
    without_database(&ui.join("dist")).map_err(|error| format!("xtask: the built UI: {error}"))?;

    let bundle = target.join("release").join("bundle");
    let folder = target.join("installers");
    for earlier in [&bundle, &folder] {
        if earlier.exists() {
            fs::remove_dir_all(earlier).map_err(|error| failed("remove", earlier, &error))?;
        }
    }
    fs::create_dir_all(&folder).map_err(|error| failed("create", &folder, &error))?;
    let notices = target.join(NOTICES);
    let text = notices::text(&metadata, &lock_file(&ui)?, &ui)?;
    fs::write(&notices, text).map_err(|error| failed("write", &notices, &error))?;

    let mut resources = serde_json::Map::new();
    for (file, name) in [(&notices, NOTICES), (&library, notices::LIBRARY)] {
        resources.insert(file.to_string_lossy().into_owned(), name.into());
    }
    let config = json!({ "bundle": { "resources": resources } }).to_string();
    let mut build = Command::new(tool("cargo"));
    build
        .args(["tauri", "build", "--ci", "--config", &config])
        .args(["--", "--locked"])
        .current_dir(root.join("desktop"))
        .env("INTELLECT_BUILD_VERSION", version(&metadata)?)
        .env("INTELLECT_BUILD_COMMIT", commit.trim().to_owned() + mark)
        // Without it the bundler opens a window of the Finder to lay out the disk image.
        .env("CI", "true");
    step(&mut build)?;
    collect(&bundle, &folder, os, tool)?;
    Ok(folder)
}

fn refuse(mut set: impl Iterator<Item = OsString>) -> Result<(), String> {
    let refused = set.find(|name| {
        let name = name.to_string_lossy().to_uppercase();
        ["NODE_ENV", "SIGN"].contains(&name.as_str())
            // Cargo knows several, one of them for each system.
            || name.contains("RUSTFLAGS")
            || REFUSED.iter().any(|start| name.starts_with(start))
    });
    refused.map_or(Ok(()), |name| {
        let name = name.to_string_lossy();
        Err(format!(
            "xtask: the variable `{name}` is set and would change what is built or sign it; an \
             OWNER BUILD is made without it"
        ))
    })
}

/// Any other version would build an installer that no check has seen.
fn bundler(version: Result<String, String>) -> Result<(), String> {
    let found = version.unwrap_or_else(|error| error);
    if found.trim() == format!("tauri-cli {TAURI_CLI}") {
        return Ok(());
    }
    Err(format!(
        "xtask: tauri-cli {TAURI_CLI} is needed: run `cargo install --locked \
         tauri-cli@{TAURI_CLI}`; `cargo tauri --version` gave: {}",
        found.trim()
    ))
}

fn version(metadata: &Value) -> Result<&str, String> {
    let mut packages = field(metadata, "packages", Value::as_array)?.iter();
    let desktop = packages.find(|package| {
        let name = package.get("name");
        name.is_some_and(|name| name == "desktop")
    });
    field(desktop.unwrap_or(&Value::Null), "version", Value::as_str)
}

fn lock_file(ui: &Path) -> Result<Value, String> {
    let path = ui.join("package-lock.json");
    let text = fs::read_to_string(&path).map_err(|error| failed("read", &path, &error))?;
    serde_json::from_str(&text).map_err(|error| format!("xtask: {}: {error}", path.display()))
}

/// Moves the installers that the bundler has made for `os` into `folder`, under their own names,
/// with their checksums.
fn collect(bundle: &Path, folder: &Path, os: &str, tool: Tool) -> Result<(), String> {
    let mut kept = Vec::new();
    for (_, sub_folder, ending) in INSTALLERS.iter().filter(|(system, ..)| *system == os) {
        let made = bundle.join(sub_folder);
        let entries = fs::read_dir(&made).map_err(|error| failed("read", &made, &error))?;
        let mut installers = entries
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| path.extension() == Some(OsStr::new(ending)));
        let installer = installers.next();
        let installer =
            installer.ok_or_else(|| format!("xtask: no .{ending} is in {}", made.display()))?;
        let name = installer.file_name().unwrap_or_default().to_string_lossy();
        let path = folder.join(owner_build(&name));
        fs::rename(&installer, &path).map_err(|error| failed("move", &installer, &error))?;
        kept.push(path);
    }
    let mut lines = String::new();
    for (sum, path) in output(&mut sha256(&kept, tool))?.lines().zip(&kept) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        lines += &format!("{sum}  {name}\n");
    }
    print!("{lines}");
    let checksums = folder.join(CHECKSUMS);
    fs::write(&checksums, lines).map_err(|error| failed("write", &checksums, &error))
}

fn owner_build(name: &str) -> String {
    let name = name.replace(' ', "-");
    let (name, ending) = name.rsplit_once('.').unwrap_or((&name, ""));
    format!("{name}_OWNER-BUILD.{ending}")
}

/// Prints the SHA-256 of each file on a line of its own. Node takes it, one way on every system.
pub fn sha256(files: &[PathBuf], tool: Tool) -> Command {
    let mut command = Command::new(tool("node"));
    command.args(["-e", SHA256]).args(files);
    command
}

/// What the program prints. What it reports goes to the terminal.
fn output(command: &mut Command) -> Result<String, String> {
    let printed = command.stderr(Stdio::inherit()).output();
    let (status, text) = match printed {
        Ok(printed) => (Ok(printed.status), printed.stdout),
        Err(error) => (Err(error), Vec::new()),
    };
    step_result(&name_of(command), status)?;
    Ok(String::from_utf8_lossy(&text).into_owned())
}

fn step(command: &mut Command) -> Result<(), String> {
    let status = command.status();
    step_result(&name_of(command), status)
}

/// The program and its first two arguments, which say what it was asked for.
fn name_of(command: &Command) -> String {
    let program = Path::new(command.get_program()).file_stem();
    let words = program.into_iter().chain(command.get_args().take(2));
    let words: Vec<_> = words.map(OsStr::to_string_lossy).collect();
    words.join(" ")
}

fn failed(what: &str, path: &Path, error: &std::io::Error) -> String {
    format!("xtask: could not {what} {}: {error}", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Temp;
    use std::fs;

    #[test]
    fn a_variable_that_steers_the_bundler_or_signs_is_refused_by_its_name() {
        let refuse = |name: &str| refuse(["PATH".into(), name.into()].into_iter());
        for name in [
            "TAURI_CONFIG",
            "TAURI_SIGNING_PRIVATE_KEY",
            "TAURI_BUNDLER_DMG_IGNORE_CI",
            "APPLE_CERTIFICATE",
            "APPLE_SIGNING_IDENTITY",
            "LDAI_SIGN",
            "LDAI_SIGN_KEY",
            "SIGN",
            "VITE_DATA_SOURCE",
            "NODE_ENV",
            "CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS",
            "RUSTFLAGS",
            "CARGO_ENCODED_RUSTFLAGS",
            "CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS",
            "RUSTFLAGS_BOOTSTRAP",
            // The names of Windows know no case.
            "Tauri_Config",
        ] {
            let refused = refuse(name).unwrap_err();
            assert!(refused.contains(&format!("`{name}`")), "{refused}");
        }
        for name in [
            "CARGO_TARGET_DIR",
            "LDAI_RUNTIME_FILE",
            "SIGNAL",
            "MY_TAURI_",
            "NODE_ENVIRONMENT",
        ] {
            assert_eq!(refuse(name), Ok(()), "{name}");
        }
    }

    #[test]
    fn each_installer_says_that_it_is_an_owner_build_and_has_no_space_in_its_name() {
        for (made, kept) in [
            (
                "Intellect V2_2.0.0_aarch64.dmg",
                "Intellect-V2_2.0.0_aarch64_OWNER-BUILD.dmg",
            ),
            (
                "Intellect V2_2.0.0_x64_en-US.msi",
                "Intellect-V2_2.0.0_x64_en-US_OWNER-BUILD.msi",
            ),
        ] {
            assert_eq!(owner_build(made), kept);
        }
    }

    #[test]
    fn ci_installs_the_same_version_of_the_bundler() {
        let ci = include_str!("../../.github/workflows/ci.yml");
        assert!(ci.contains(&format!("CARGO_TAURI_VERSION: {TAURI_CLI}\n")));
        assert_eq!(ci.matches("CARGO_TAURI_VERSION:").count(), 1);
        // The job has the variable set while it builds.
        assert_eq!(refuse(["CARGO_TAURI_VERSION".into()].into_iter()), Ok(()));
    }

    /// A new advisory says nothing about the build, so it must not hide the result of it.
    #[test]
    fn ci_looks_for_advisories_after_all_else_and_also_when_a_step_failed() {
        let ci = include_str!("../../.github/workflows/ci.yml");
        let (_, last) = ci.rsplit_once("\n      - ").unwrap();
        let condition = "if: ${{ !cancelled() && runner.os == 'Linux' }}\n";
        assert!(last.starts_with(condition), "{last}");
        assert!(last.contains("run: npm audit --audit-level=critical\n"));
        assert_eq!(ci.matches("npm audit").count(), 1);
    }

    /// The image of Linux has no such folder.
    #[test]
    fn ci_makes_the_folder_of_the_appimage_tools_before_it_enters_it() {
        let ci = include_str!("../../.github/workflows/ci.yml");
        assert!(ci.contains("          mkdir -p ~/.cache\n          cd ~/.cache\n"));
        assert_eq!(ci.matches("cd ~/.cache").count(), 1);
    }

    /// Neither the window nor a feature of Tauri turns the inspector on in the shipped app.
    #[test]
    fn the_shipped_app_has_no_devtools() {
        for file in [
            include_str!("../../desktop/tauri.conf.json"),
            include_str!("../../desktop/Cargo.toml"),
            include_str!("../../Cargo.toml"),
        ] {
            assert!(!file.contains("devtools"), "{file}");
        }
    }

    /// Without a seal macOS calls the downloaded app damaged. The smoke test verifies the seal.
    #[test]
    fn the_app_of_macos_is_sealed_without_a_certificate() {
        let config: Value =
            serde_json::from_str(include_str!("../../desktop/tauri.conf.json")).unwrap();
        assert_eq!(config["bundle"]["macOS"]["signingIdentity"], "-");
    }

    /// CI has Node; without it there is no release either.
    #[test]
    fn node_gives_the_checksum_of_each_file_in_their_order() {
        if Command::new("node").arg("--version").output().is_err() {
            return;
        }
        let temp = Temp::new("sha256");
        let files = ["a b", "empty"].map(|name| temp.0.join(name));
        fs::write(&files[0], "abc").unwrap();
        fs::write(&files[1], "").unwrap();
        let sums = |files: &[PathBuf]| output(&mut sha256(files, &|name| name.into()));
        assert_eq!(
            sums(&files).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\n\
             e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\n"
        );
        assert!(sums(&[temp.0.join("missing")]).is_err());
    }

    /// The tools of a release, played by one script. It notes each call, and the folder it ran in.
    #[cfg(unix)]
    mod with_stand_ins {
        use super::*;
        use serde_json::json;

        const TOOLS: &str = r#"
dir=$(dirname "$0"); name=$(basename "$0"); called="$name $1 $2"
[ "$name" = node ] || echo "$(basename "$PWD"): $name $*" >> "$dir/calls"
case "$name $*" in
"cargo tauri --version") cat "$dir/tauri-version" ;;
"cargo metadata "*) cat "$dir/metadata.json" ;;
"cargo tauri build "*)
  echo "$INTELLECT_BUILD_VERSION, $INTELLECT_BUILD_COMMIT, CI=$CI" >> "$dir/calls"
  bundle="$dir/target/release/bundle"
  mkdir -p "$bundle/deb/Intellect V2_2.0.0_amd64" "$bundle/appimage" "$bundle/dmg"
  echo deb > "$bundle/deb/Intellect V2_2.0.0_amd64.deb"
  echo image > "$bundle/appimage/Intellect V2_2.0.0_amd64.AppImage"
  ;;
"git rev-parse HEAD") echo 0f1e2d ;;
"git status --porcelain") cat "$dir/status" ;;
"rustc --print sysroot") echo "$dir/sysroot" ;;
"npm run build") rm -rf dist && cp -R public dist ;;
"node -e "*) shift 2; for file; do echo "sum of $(basename "$file")"; done ;;
esac
if [ -e "$dir/fails" ]; then case "$called" in "$(cat "$dir/fails")"*) exit 1 ;; esac; fi"#;

        const EARLIER: &str = "target/release/bundle/deb/Intellect V2_1.0.0_amd64.deb";

        /// A checkout whose tools are stand-ins, with what an earlier release left.
        fn checkout() -> Temp {
            let temp = Temp::new("release");
            for name in ["cargo", "git", "node", "npm", "rustc"] {
                temp.script(name, TOOLS);
            }
            let metadata = json!({
                "target_directory": temp.0.join("target"),
                "packages": [
                    { "id": "api", "name": "api", "version": "9.9.9", "source": null },
                    { "id": "app", "name": "desktop", "version": "2.0.0", "source": null },
                ],
                "resolve": { "nodes": [{ "id": "app", "deps": [] }] },
            });
            for (file, text) in [
                ("tauri-version", "tauri-cli 2.13.1\n"),
                ("status", ""),
                ("metadata.json", &metadata.to_string()),
                ("checkout/ui/node_modules/x", ""),
                ("checkout/ui/package-lock.json", r#"{ "packages": {} }"#),
                ("checkout/ui/public/index.html", ""),
                ("checkout/ui/env.d.ts", ""),
                ("checkout/desktop/tauri.conf.json", ""),
                ("target/installers/earlier.deb", ""),
                (EARLIER, ""),
            ] {
                let path = temp.0.join(file);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, text).unwrap();
            }
            temp
        }

        fn release_of(temp: &Temp, os: &str) -> Result<PathBuf, String> {
            let set = ["PATH".into()].into_iter();
            release(&temp.0.join("checkout"), set, os, &|name| temp.0.join(name))
        }

        fn calls(temp: &Temp) -> String {
            fs::read_to_string(temp.0.join("calls")).unwrap_or_default()
        }

        #[test]
        fn a_release_builds_the_ui_and_bundles_and_keeps_only_what_it_made() {
            let temp = checkout();
            let folder = release_of(&temp, "linux").unwrap();
            assert_eq!(folder, temp.0.join("target/installers"));

            let notices = temp.0.join("target/THIRD-PARTY-NOTICES.txt");
            let library = temp.0.join("sysroot/share/doc/rust/COPYRIGHT-library.html");
            let config = json!({ "bundle": { "resources": {
                notices.to_str().unwrap(): "THIRD-PARTY-NOTICES.txt",
                library.to_str().unwrap(): "RUST-STANDARD-LIBRARY-NOTICES.html",
            } } });
            let expected = [
                "checkout: cargo tauri --version",
                "checkout: git rev-parse HEAD",
                "checkout: git status --porcelain",
                "checkout: cargo metadata --format-version 1 --locked",
                "checkout: rustc --print sysroot",
                "ui: npm run build",
                &format!("desktop: cargo tauri build --ci --config {config} -- --locked"),
                "2.0.0, 0f1e2d, CI=true",
                "",
            ];
            assert_eq!(calls(&temp), expected.join("\n"));

            let mut kept: Vec<_> = fs::read_dir(&folder)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            kept.sort();
            let image = "Intellect-V2_2.0.0_amd64_OWNER-BUILD.AppImage";
            let package = "Intellect-V2_2.0.0_amd64_OWNER-BUILD.deb";
            assert_eq!(kept, [image, package, "SHA256SUMS"]);
            assert!(!temp.0.join(EARLIER).exists());
            let sums = fs::read_to_string(folder.join("SHA256SUMS")).unwrap();
            let sums: Vec<&str> = sums.lines().collect();
            assert_eq!(
                sums,
                [
                    format!("sum of {image}  {image}"),
                    format!("sum of {package}  {package}"),
                ]
            );
            assert_eq!(fs::read_to_string(folder.join(package)).unwrap(), "deb\n");
            let text = fs::read_to_string(notices).unwrap();
            assert!(text.contains("RUST-STANDARD-LIBRARY-NOTICES.html"));
        }

        #[test]
        fn a_changed_tree_is_built_and_marked() {
            let temp = checkout();
            fs::write(temp.0.join("status"), "?? new-file\n").unwrap();
            release_of(&temp, "linux").unwrap();
            assert!(calls(&temp).contains("\n2.0.0, 0f1e2d-modified, CI=true\n"));
        }

        #[test]
        fn nothing_is_built_without_the_pinned_bundler_the_ui_packages_or_git() {
            let temp = checkout();
            let set = ["TAURI_CONFIG".into()].into_iter();
            let refused = release(&temp.0, set, "linux", &|name| temp.0.join(name));
            assert!(refused.unwrap_err().contains("`TAURI_CONFIG`"));
            assert_eq!(calls(&temp), "");

            fs::write(temp.0.join("tauri-version"), "tauri-cli 2.13.2\n").unwrap();
            let refused = release_of(&temp, "linux").unwrap_err();
            assert!(refused.contains("tauri-cli 2.13.2"), "{refused}");
            let advice = "`cargo install --locked tauri-cli@2.13.1`";
            assert!(refused.contains(advice), "{refused}");

            let temp = checkout();
            fs::remove_dir_all(temp.0.join("checkout/ui/node_modules")).unwrap();
            let refused = release_of(&temp, "linux").unwrap_err();
            assert!(refused.contains("`npm ci` in `ui/`"), "{refused}");

            let temp = checkout();
            assert!(release_of(&temp, "plan9").unwrap_err().contains("plan9"));

            for temp in [temp, checkout()] {
                assert!(!calls(&temp).contains("run build"), "{}", calls(&temp));
            }
        }

        #[test]
        fn a_step_that_fails_ends_the_release_before_the_checksums_are_written() {
            for step in [
                "cargo tauri --version",
                "git rev-parse HEAD",
                "git status --porcelain",
                "cargo metadata --format-version",
                "rustc --print sysroot",
                "npm run build",
                "cargo tauri build",
                "node -e",
            ] {
                let temp = checkout();
                fs::write(temp.0.join("fails"), step).unwrap();
                let failed = release_of(&temp, "linux").unwrap_err();
                let program = step.split(' ').next().unwrap();
                assert!(failed.contains(program), "{step}: {failed}");
                assert!(!temp.0.join("target/installers/SHA256SUMS").exists());
            }
        }

        /// Vite reads them, and git ignores them.
        #[test]
        fn a_file_with_variables_of_the_ui_is_refused_before_the_ui_is_built() {
            for name in [".env", ".env.local", ".Env.production"] {
                let temp = checkout();
                fs::write(temp.0.join("checkout/ui").join(name), "").unwrap();
                let refused = release_of(&temp, "linux").unwrap_err();
                assert!(refused.contains(&format!("`ui/{name}`")), "{refused}");
                assert_eq!(calls(&temp), "", "{name}");
            }
        }

        /// It would be inside the program, where the smoke test cannot see it.
        #[test]
        fn t_sec_004_a_database_in_the_built_ui_ends_the_release() {
            let temp = checkout();
            fs::create_dir(temp.0.join("checkout/ui/public/data")).unwrap();
            let file = temp.0.join("checkout/ui/public/data/fees.dat");
            fs::write(file, "SQLite format 3\0").unwrap();
            let refused = release_of(&temp, "linux").unwrap_err();
            let said = "xtask: the built UI: it ships a database: data/fees.dat";
            assert_eq!(refused, said);
            assert!(calls(&temp).ends_with("ui: npm run build\n"));
        }

        /// The stand-in makes no `.dmg` and no `.msi`.
        #[test]
        fn a_missing_installer_is_an_error() {
            let temp = checkout();
            for (os, ending) in [("macos", "no .dmg is in "), ("windows", "bundle/msi")] {
                let failed = release_of(&temp, os).unwrap_err();
                assert!(failed.contains(ending), "{failed}");
            }
        }
    }
}
