//! The one developer entry point. It runs cargo and the other tools as processes.
//!
//! May depend on: no workspace crate (04 §3).

#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::float_arithmetic))]

mod arch;
mod golden;
mod mutants;
mod notices;
mod release;
mod settings;
mod size;
mod smoke;

use std::env;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus};

const USAGE: &str = "\
usage: cargo xtask <subcommand>

subcommands:
  check [lints | tests | tests-all-features]
                the size of files and functions, format, clippy, the generated
                contract, tests, cargo-deny, the golden files, one
                implementation per concept, the manifest of the settings, the
                architecture test, and spec-check when Node is present; a part
                runs only its share, so that the parts can run at once: each
                test part compares the contract and runs the tests without the
                features or with all of them, and `lints` runs all the rest
  gen-config    writes the manifest of the settings and their reference page
  gen-contract  writes the generated files of the UI contract
  mutants [<part>/<parts>]
                turns each comparison of the evaluator and of the exit rules
                around, one at a time, and fails when no test sees it; needs
                cargo-mutants; `0/12` runs the first of twelve parts
  spec-check    the specification checker; needs Node
  rebuild-projections <data directory> <folder>
                rebuilds the database from its journal and compares every table;
                `--help` says more
  release       builds the installers of this system into `target/installers`;
                needs Node, git and tauri-cli
  smoke <installer>
                installs it as a user would, runs the self-check of the app and
                removes it again; the app opens its window; `README.md` says
                what stays when it is killed";

const NOT_FROM_CARGO: &str = "xtask: start it with `cargo xtask`";

const NODE_NOT_FOUND: &str =
    "xtask: `node scripts/check-spec.mjs` could not be started: node was not found on the PATH";

const SPEC_CHECK_NOT_RUN: &str =
    "xtask: the spec check was NOT run: node was not found on the PATH";

const COMPARE_CONTRACT: &[&str] = &[
    "run",
    "--package",
    "api",
    "--bin",
    "gen-contract",
    "--",
    "check",
];

/// Clippy and the tests run twice: as every build of the app is, without a feature, and with all of
/// them, because code behind a feature is not even compiled without it.
const CHECK: [&[&str]; 7] = [
    &["fmt", "--check"],
    &[
        "clippy",
        "--workspace",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ],
    &[
        "clippy",
        "--workspace",
        "--all-targets",
        "--all-features",
        "--",
        "-D",
        "warnings",
    ],
    COMPARE_CONTRACT,
    &["test", "--workspace"],
    &["test", "--workspace", "--all-features"],
    &["deny", "check"],
];

/// The whole check, or one share of it. The tests take most of its time, so CI runs the shares at
/// once, each on a machine of its own. Together they run every step.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Whole,
    Lints,
    Tests,
    TestsAllFeatures,
}

const PARTS: [(&str, Part); 3] = [
    ("lints", Part::Lints),
    ("tests", Part::Tests),
    ("tests-all-features", Part::TestsAllFeatures),
];

impl Part {
    fn named(name: &OsStr) -> Result<Self, String> {
        let found = PARTS.iter().find(|(known, _)| name == *known);
        found.map(|(_, part)| *part).ok_or_else(|| USAGE.to_owned())
    }

    /// A test part compares the contract first as well. It takes a minute, and only the generator
    /// names every stale file.
    fn runs(self, step: &[&str]) -> bool {
        let test = step.first() == Some(&"test");
        let all_features = step.contains(&"--all-features");
        match self {
            Self::Whole => true,
            Self::Lints => !test,
            Self::Tests => step == COMPARE_CONTRACT || (test && !all_features),
            Self::TestsAllFeatures => step == COMPARE_CONTRACT || (test && all_features),
        }
    }

    /// The size, the laws and the spec check need no build, so they go with the lints.
    fn judges_the_tree(self) -> bool {
        matches!(self, Self::Whole | Self::Lints)
    }

    fn steps(self) -> Vec<&'static [&'static str]> {
        CHECK.into_iter().filter(|step| self.runs(step)).collect()
    }
}

const GEN_CONTRACT: &[&str] = &[
    "run",
    "--package",
    "api",
    "--bin",
    "gen-contract",
    "--",
    "write",
];

const REBUILD_PROJECTIONS: [&str; 8] = [
    "run",
    "--quiet",
    "--package",
    "runtime",
    "--bin",
    "intellect-headless",
    "--",
    "rebuild-projections",
];

fn main() -> ExitCode {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    let ended = match &args[..] {
        [name, args @ ..] if name == "rebuild-projections" => rebuild_projections(args),
        [name, installer] if name == "smoke" => {
            smoke::run(Path::new(installer)).map(|()| ExitCode::SUCCESS)
        }
        [name, part] if name == "check" => Part::named(part)
            .and_then(check_part)
            .map(|()| ExitCode::SUCCESS),
        [name, part] if name == "mutants" => {
            mutants::run(&part.to_string_lossy()).map(|()| ExitCode::SUCCESS)
        }
        _ => subcommand(&args)
            .and_then(|run| run())
            .map(|()| ExitCode::SUCCESS),
    };
    ended.unwrap_or_else(|message| {
        eprintln!("{message}");
        ExitCode::FAILURE
    })
}

/// The program has said what is wrong, so its exit code is all that is left to pass on.
fn rebuild_projections(args: &[OsString]) -> Result<ExitCode, String> {
    let cargo = env::var_os("CARGO").ok_or(NOT_FROM_CARGO)?;
    let root = workspace_root(env::var_os("CARGO_MANIFEST_DIR"))?;
    let mut command = Command::new(cargo);
    command.args(REBUILD_PROJECTIONS).args(args);
    let status = command.current_dir(root).status();
    let code = status.as_ref().ok().and_then(ExitStatus::code);
    if let Some(code) = code.and_then(|code| u8::try_from(code).ok()) {
        return Ok(ExitCode::from(code));
    }
    let name = format!("cargo {}", REBUILD_PROJECTIONS.join(" "));
    step_result(&name, status).map(|()| ExitCode::SUCCESS)
}

fn subcommand(args: &[OsString]) -> Result<fn() -> Result<(), String>, String> {
    match args {
        [name] if name == "check" => Ok(check),
        [name] if name == "gen-config" => Ok(gen_config),
        [name] if name == "gen-contract" => Ok(gen_contract),
        [name] if name == "mutants" => Ok(|| mutants::run("0/1")),
        [name] if name == "release" => Ok(release::run),
        [name] if name == "spec-check" => Ok(spec_check),
        _ => Err(USAGE.to_owned()),
    }
}

fn check() -> Result<(), String> {
    check_part(Part::Whole)
}

fn check_part(part: Part) -> Result<(), String> {
    // Cargo names itself and the folder at run time; a path compiled in would go stale in a copied
    // checkout.
    let (cargo, manifest_dir) = (env::var_os("CARGO"), env::var_os("CARGO_MANIFEST_DIR"));
    if let Some(note) = check_from(cargo, manifest_dir, part, laws, OsStr::new("node"))? {
        eprintln!("{note}");
    }
    Ok(())
}

fn laws(cargo: &OsStr, root: &Path) -> Result<(), String> {
    golden::check(root)?;
    settings::check(root)?;
    arch::check(cargo, root)
}

/// The spec check comes last, so the note that it was not run is the last line of the run.
fn check_from(
    cargo: Option<OsString>,
    manifest_dir: Option<OsString>,
    part: Part,
    architecture: fn(&OsStr, &Path) -> Result<(), String>,
    node: &OsStr,
) -> Result<Option<&'static str>, String> {
    let cargo = cargo.ok_or(NOT_FROM_CARGO)?;
    let root = workspace_root(manifest_dir)?;
    let whole_tree = part.judges_the_tree();
    if whole_tree {
        size::check(&root)?;
    }
    run_steps(&part.steps(), |step| run_step(&cargo, &root, step))?;
    if !whole_tree {
        return Ok(None);
    }
    architecture(&cargo, &root)?;
    match run_checker(node, &root) {
        Some(result) => result.map(|()| None),
        None => Ok(Some(SPEC_CHECK_NOT_RUN)),
    }
}

fn gen_config() -> Result<(), String> {
    settings::write(&workspace_root(env::var_os("CARGO_MANIFEST_DIR"))?)
}

fn gen_contract() -> Result<(), String> {
    gen_contract_from(env::var_os("CARGO"), env::var_os("CARGO_MANIFEST_DIR"))
}

fn gen_contract_from(
    cargo: Option<OsString>,
    manifest_dir: Option<OsString>,
) -> Result<(), String> {
    let cargo = cargo.ok_or(NOT_FROM_CARGO)?;
    run_step(&cargo, &workspace_root(manifest_dir)?, GEN_CONTRACT)
}

fn spec_check() -> Result<(), String> {
    spec_check_from(env::var_os("CARGO_MANIFEST_DIR"), OsStr::new("node"))
}

fn spec_check_from(manifest_dir: Option<OsString>, node: &OsStr) -> Result<(), String> {
    let root = workspace_root(manifest_dir)?;
    run_checker(node, &root).ok_or(NODE_NOT_FOUND)?
}

/// `cargo fmt` covers only the current package when it starts inside one, so the steps run in the
/// workspace root.
fn workspace_root(manifest_dir: Option<OsString>) -> Result<PathBuf, String> {
    let mut root = PathBuf::from(manifest_dir.ok_or(NOT_FROM_CARGO)?);
    root.pop();
    Ok(root)
}

fn run_steps(
    steps: &[&[&str]],
    mut run: impl FnMut(&[&str]) -> Result<(), String>,
) -> Result<(), String> {
    for step in steps {
        run(step)?;
    }
    Ok(())
}

fn run_step(cargo: &OsStr, root: &Path, step: &[&str]) -> Result<(), String> {
    let status = Command::new(cargo).args(step).current_dir(root).status();
    step_result(&format!("cargo {}", step.join(" ")), status)
}

fn step_result(name: &str, status: io::Result<ExitStatus>) -> Result<(), String> {
    let status =
        status.map_err(|error| format!("xtask: `{name}` could not be started: {error}"))?;
    // A child killed by a signal has no exit code and does not count as a success.
    if !status.success() {
        return Err(format!("xtask: `{name}` failed: {status}"));
    }
    Ok(())
}

/// `None` when there is no `node` to start: each command decides what that means for it.
fn run_checker(node: &OsStr, root: &Path) -> Option<Result<(), String>> {
    match checker(node, root).status() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        status => Some(step_result("node scripts/check-spec.mjs", status)),
    }
}

fn checker(node: &OsStr, root: &Path) -> Command {
    let mut command = Command::new(node);
    command
        .arg(Path::new("scripts").join("check-spec.mjs"))
        .current_dir(root);
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh folder under the system's temporary folder, removed at the end of the test.
    pub struct Temp(pub PathBuf);

    impl Temp {
        pub fn new(test: &str) -> Self {
            use std::sync::atomic::{AtomicU32, Ordering};
            static FOLDERS: AtomicU32 = AtomicU32::new(0);
            let number = FOLDERS.fetch_add(1, Ordering::Relaxed);
            let name = format!("intellect-xtask-{}-{number}-{test}", std::process::id());
            let dir = env::temp_dir().join(name);
            std::fs::create_dir(&dir).unwrap();
            Self(dir)
        }

        /// A program of the test. Another process writes it: while a file is open for writing in
        /// this one, Linux may refuse to start it.
        #[cfg(unix)]
        pub fn script(&self, name: &str, text: &str) -> PathBuf {
            let path = self.0.join(name);
            let write = "printf '#!/bin/sh\\n%s\\n' \"$1\" > \"$0\" && chmod +x \"$0\"";
            let mut sh = Command::new("sh");
            let status = sh.args(["-c", write]).arg(&path).arg(text).status();
            assert!(status.unwrap().success());
            path
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Stands in for the architecture test, which has its own tests.
    #[cfg(unix)]
    const ARCHITECTURE_HOLDS: fn(&OsStr, &Path) -> Result<(), String> = |_, _| Ok(());

    /// A tree in which the check of the size finds nothing.
    #[cfg(unix)]
    fn without_code() -> Temp {
        let tree = Temp::new("tree");
        for folder in ["crates", "desktop", "xtask/src"] {
            std::fs::create_dir_all(tree.0.join(folder)).unwrap();
        }
        std::fs::write(tree.0.join("xtask/src/size.txt"), "").unwrap();
        tree
    }

    #[test]
    fn a_missing_or_unknown_subcommand_lists_the_subcommands() {
        for args in [
            vec![],
            vec!["chek".into()],
            vec!["check".into(), "x".into()],
        ] {
            assert_eq!(subcommand(&args).unwrap_err(), USAGE);
        }
    }

    #[cfg(unix)]
    #[test]
    fn check_runs_its_steps_with_the_cargo_it_is_given() {
        // `true` and `false` stand in for cargo, and the steps run in the folder of the test.
        let (node, tree) = (OsStr::new("true"), without_code());
        let check = |cargo: &str| {
            let (cargo, folder) = (Some(cargo.into()), Some(tree.0.join("xtask").into()));
            check_from(cargo, folder, Part::Whole, ARCHITECTURE_HOLDS, node)
        };
        assert_eq!(check("true"), Ok(None));
        assert!(check("false").unwrap_err().contains("`cargo fmt --check`"));
        // The size comes first: no cargo has to run for it.
        std::fs::write(tree.0.join("crates/long.rs"), "use a;\n".repeat(501)).unwrap();
        let message = check("no-such-program").unwrap_err();
        assert!(message.contains("crates/long.rs: has 501"), "{message}");
        // A test part leaves the size, the architecture and the checker to the lints.
        let folder = || Some(tree.0.join("xtask").into());
        let broken = |_: &OsStr, _: &Path| Err("architecture".to_owned());
        let test_part = |cargo: &str| {
            let (cargo, node) = (Some(cargo.into()), OsStr::new("false"));
            check_from(cargo, folder(), Part::TestsAllFeatures, broken, node)
        };
        assert_eq!(test_part("true"), Ok(None));
        let message = test_part("false").unwrap_err();
        assert!(message.contains("`cargo run --package api"), "{message}");
        // No such folder: if a real cargo is ever started here, it must not run this test again.
        let folder = Some("no-such-folder/xtask".into());
        let refused = check_from(None, folder, Part::Whole, ARCHITECTURE_HOLDS, node);
        assert_eq!(refused, Err(NOT_FROM_CARGO.to_owned()));
    }

    #[test]
    fn check_judges_the_golden_files_the_settings_and_the_architecture() {
        let no_cargo = OsStr::new("no-such-program");
        let empty = Temp::new("laws");
        let message = laws(no_cargo, &empty.0).unwrap_err();
        assert!(message.contains("golden"), "{message}");
        for folder in ["testdata/golden", "crates", "desktop"] {
            std::fs::create_dir_all(empty.0.join(folder)).unwrap();
        }
        let message = laws(no_cargo, &empty.0).unwrap_err();
        assert!(message.contains("18-config-manifest.md"), "{message}");
        let root = workspace_root(env::var_os("CARGO_MANIFEST_DIR")).unwrap();
        let message = laws(no_cargo, &root).unwrap_err();
        assert!(message.contains("cargo metadata"), "{message}");
    }

    #[cfg(unix)]
    #[test]
    fn gen_contract_starts_the_generator_with_the_cargo_it_is_given() {
        let gen_contract =
            |cargo: &str| gen_contract_from(Some(cargo.into()), Some("./xtask".into()));
        assert_eq!(gen_contract("true"), Ok(()));
        let message = gen_contract("false").unwrap_err();
        let step = "`cargo run --package api --bin gen-contract -- write`";
        assert!(message.contains(step), "{message}");
        let refused = gen_contract_from(None, Some("no-such-folder/xtask".into()));
        assert_eq!(refused, Err(NOT_FROM_CARGO.to_owned()));
    }

    #[test]
    fn check_compares_the_contract_and_does_it_before_the_tests() {
        // The tests of `api` find a stale file too, but only the generator names every one.
        let position = |step: &str| CHECK.iter().position(|args| args.join(" ") == step);
        let compared = position("run --package api --bin gen-contract -- check").unwrap();
        assert!(compared < position("test --workspace").unwrap());
        assert!(CHECK.iter().all(|args| !args.contains(&"write")));
        // So does each part that tests.
        for (name, part) in PARTS {
            let steps = part.steps();
            let first_test = steps.iter().position(|step| step.first() == Some(&"test"));
            if let Some(first_test) = first_test {
                assert_eq!(steps.first(), Some(&COMPARE_CONTRACT), "{name}");
                assert!(first_test > 0, "{name}");
            }
        }
    }

    #[test]
    fn the_parts_together_run_every_step_of_the_check_in_its_order() {
        assert_eq!(Part::Whole.steps(), CHECK);
        for step in CHECK {
            let parts = PARTS.iter().filter(|(_, part)| part.runs(step));
            assert!(parts.count() >= 1, "{}", step.join(" "));
        }
        for (name, part) in PARTS {
            let (steps, mut rest) = (part.steps(), CHECK.iter());
            let in_order = steps.iter().all(|step| rest.any(|left| left == step));
            assert!(in_order, "{name}");
            assert_eq!(Part::named(OsStr::new(name)), Ok(part), "{name}");
        }
        let names = PARTS.map(|(name, _)| name).join(" | ");
        assert!(USAGE.contains(&format!("\n  check [{names}]\n")));
        // The size, the laws and the spec check run in exactly one part.
        let judges = PARTS.iter().filter(|(_, part)| part.judges_the_tree());
        assert_eq!(judges.map(|(name, _)| *name).collect::<Vec<_>>(), ["lints"]);
        assert_eq!(Part::named(OsStr::new("test")), Err(USAGE.to_owned()));
    }

    #[test]
    fn check_lints_and_tests_every_package_without_the_features_and_with_all_of_them() {
        for (step, more) in [
            ("clippy --workspace --all-targets", " -- -D warnings"),
            ("test --workspace", ""),
        ] {
            for features in ["", " --all-features"] {
                let step = format!("{step}{features}{more}");
                let found = CHECK.iter().filter(|args| args.join(" ") == step);
                assert_eq!(found.count(), 1, "{step}");
            }
        }
    }

    #[test]
    fn every_subcommand_is_known_and_listed() {
        type Run = fn() -> Result<(), String>;
        for (name, run) in [
            ("check", check as Run),
            ("gen-config", gen_config),
            ("gen-contract", gen_contract),
            ("release", release::run),
            ("spec-check", spec_check),
        ] {
            let found = subcommand(&[name.into()]).unwrap();
            assert!(std::ptr::fn_addr_eq(found, run), "{name}");
            assert!(USAGE.contains(&format!("\n  {name} ")), "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_checker_decides_in_both_commands() {
        // `true` stands in for cargo, and the other programs for node.
        let tree = without_code();
        let check = |node: &str| {
            let folder = Some(tree.0.join("xtask").into());
            let (cargo, node) = (Some("true".into()), OsStr::new(node));
            check_from(cargo, folder, Part::Whole, ARCHITECTURE_HOLDS, node)
        };
        let spec_check = |node: &str| spec_check_from(Some("./xtask".into()), OsStr::new(node));

        assert_eq!(check("true"), Ok(None));
        assert_eq!(spec_check("true"), Ok(()));

        // `/` is there and no folder can be started, so it is not the same as an absent node.
        for (node, reason) in [("false", "failed: "), ("/", "could not be started: ")] {
            let named = format!("xtask: `node scripts/check-spec.mjs` {reason}");
            assert!(check(node).unwrap_err().starts_with(&named), "{node}");
            assert!(spec_check(node).unwrap_err().starts_with(&named), "{node}");
        }

        assert_eq!(check("no-such-program"), Ok(Some(SPEC_CHECK_NOT_RUN)));
    }

    // Not only for unix: each system reports an absent program in its own way.
    #[test]
    fn spec_check_fails_when_node_is_absent() {
        let result = spec_check_from(Some("./xtask".into()), OsStr::new("no-such-program"));
        assert_eq!(result, Err(NODE_NOT_FOUND.to_owned()));
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_step_is_reported_before_the_next_is_considered() {
        // The architecture step fails too, and with false for node the checker as well, so the
        // message tells which ran first.
        let tree = without_code();
        for node in ["no-such-program", "false"] {
            let check = |cargo: &str| {
                let (cargo, folder) = (Some(cargo.into()), Some(tree.0.join("xtask").into()));
                let broken = |_: &OsStr, _: &Path| Err("architecture".to_owned());
                check_from(cargo, folder, Part::Whole, broken, OsStr::new(node)).unwrap_err()
            };
            let message = check("false");
            assert!(message.contains("`cargo fmt --check`"), "{node}: {message}");
            assert_eq!(check("true"), "architecture", "{node}");
        }
    }

    #[test]
    fn the_checker_is_the_script_of_the_folder_given() {
        // Built and not started, so no test runs the real checker.
        let command = checker(OsStr::new("node"), Path::new(".."));
        assert_eq!(command.get_program(), "node");
        assert_eq!(command.get_current_dir(), Some(Path::new("..")));
        let args: Vec<&OsStr> = command.get_args().collect();
        assert_eq!(args, [Path::new("scripts/check-spec.mjs")]);
        assert!(Path::new("../scripts/check-spec.mjs").is_file());
    }

    #[test]
    fn the_steps_run_in_the_folder_above_xtask() {
        let root = workspace_root(Some("w/xtask".into()));
        assert_eq!(root, Ok(PathBuf::from("w")));
        assert!(workspace_root(None).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_step_gets_its_arguments_and_runs_in_the_folder_given() {
        // `main.rs` lies in `src`, and cargo starts this test in the folder of `xtask`.
        let found = |folder| run_step(OsStr::new("test"), Path::new(folder), &["-f", "main.rs"]);
        assert_eq!(found("src"), Ok(()));
        assert!(found(".").is_err());
    }

    #[test]
    fn the_first_failing_step_stops_the_run() {
        let mut started = Vec::new();
        let result = run_steps(&[&["passes"], &["fails"], &["never-reached"]], |step| {
            started.push(step.join(" "));
            if step == ["fails"] {
                return Err("failed".to_owned());
            }
            Ok(())
        });
        assert_eq!(result, Err("failed".to_owned()));
        assert_eq!(started, ["passes", "fails"]);
    }

    #[test]
    fn a_step_that_cannot_be_started_is_a_failure_and_is_named() {
        let program = OsStr::new("no-such-program");
        let message = run_step(program, Path::new("."), &["--version"]).unwrap_err();
        assert!(message.contains("`cargo --version`"), "{message}");
    }

    #[cfg(unix)]
    #[test]
    fn a_step_that_ends_non_zero_or_by_a_signal_is_a_failure_and_is_named() {
        use std::os::unix::process::ExitStatusExt;
        let ended = |wait_status| step_result("cargo fmt", Ok(ExitStatus::from_raw(wait_status)));
        let (exit_1, killed) = (1 << 8, 9);
        assert_eq!(ended(0), Ok(()));
        assert!(ended(exit_1).unwrap_err().contains("`cargo fmt` failed"));
        assert!(ended(killed).unwrap_err().contains("`cargo fmt` failed"));
    }
}
