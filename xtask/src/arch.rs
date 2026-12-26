//! The architecture test, from `cargo metadata` and `cargo tree` (T-A-002, T-A-006, T-A-014, AT-02,
//! T-G-011).

use crate::step_result;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

/// Every workspace member, with the members it may depend on: the table of 04 §3. "Snapshot types
/// only" (`trading` to `market`) and "read side" (`api` to `storage`) do not show in the metadata.
const CRATE_TABLE: &[(&str, &[&str])] = &[
    ("core", &[]),
    ("market", &["core"]),
    ("trading", &["core", "market"]),
    ("adapters", &["core"]),
    ("storage", &["core"]),
    ("research", &["core", "market", "storage"]),
    ("api", &["core", "storage"]),
    (
        "runtime",
        &[
            "core", "market", "trading", "adapters", "storage", "research", "api",
        ],
    ),
    ("desktop", &["runtime", "api"]),
    ("xtask", &[]),
];

/// The client libraries that 02 names for the brokers and for messages.
const BROKER_AND_MESSAGE_LIBRARIES: [&str; 4] = ["ibapi", "reqwest", "tokio-tungstenite", "lettre"];

/// The systems that the app is built for.
const SYSTEMS: [&str; 3] = [
    "aarch64-apple-darwin",
    "x86_64-pc-windows-msvc",
    "x86_64-unknown-linux-gnu",
];

/// With all features on, the graph also holds the optional dependencies.
const METADATA: [&str; 4] = ["metadata", "--format-version", "1", "--all-features"];

/// What the app is built from, as `cargo xtask release` builds it. The metadata cannot tell which
/// features are on in it, because there those that only the tests of `desktop` need are on too.
const APP: [&str; 9] = [
    "tree",
    "--package",
    "desktop",
    "--edges",
    "no-dev",
    "--prefix",
    "none",
    "--format",
    "{f}|{p}",
];

type ReadFile<'a> = &'a dyn Fn(&Path) -> io::Result<String>;

pub fn check(cargo: &OsStr, root: &Path) -> Result<(), String> {
    let metadata = output(cargo, root, &METADATA)?;
    let mut app = APP.to_vec();
    app.extend(SYSTEMS.iter().flat_map(|system| ["--target", system]));
    let app = output(cargo, root, &app)?;
    let on = |system| {
        let one = [&METADATA[..], &["--filter-platform", system]].concat();
        output(cargo, root, &one)
    };
    let [mac, windows, linux] = SYSTEMS.map(on);
    let systems = [mac?, windows?, linux?];
    verdict(violations(&metadata, &systems, &app, &|path| {
        fs::read_to_string(path)
    }))?;
    verdict(durable_command::violations(&metadata))?;
    verdict(pure_signal::violations(&metadata))?;
    println!("xtask: the architecture test passed");
    Ok(())
}

fn output(cargo: &OsStr, root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut command = Command::new(cargo);
    command
        .args(args)
        .current_dir(root)
        .stderr(Stdio::inherit());
    let (status, printed) = match command.output() {
        Ok(output) => (Ok(output.status), output.stdout),
        Err(error) => (Err(error), Vec::new()),
    };
    step_result(&format!("cargo {}", args.join(" ")), status)?;
    Ok(printed)
}

fn verdict(found: Result<Vec<String>, String>) -> Result<(), String> {
    const FAILED: &str = "xtask: the architecture test failed";
    let found = found.map_err(|error| format!("{FAILED}: {error}"))?;
    if found.is_empty() {
        return Ok(());
    }
    let (list, count) = (found.join("\n"), found.len());
    Err(format!("{list}\n{FAILED}: violations found: {count}"))
}

/// `systems` is the metadata again, for each system of the app alone.
fn violations(
    metadata: &[u8],
    systems: &[Vec<u8>; 3],
    app: &[u8],
    read: ReadFile,
) -> Result<Vec<String>, String> {
    let metadata = json(metadata)?;
    let workspace = Workspace::from_metadata(&metadata)?;
    let app = packages_of_the_app(app)?;
    let mut found = member_list(&workspace);
    found.extend(local_crates(&workspace)?);
    for member in &workspace.members {
        found.extend(dependencies_outside_the_table(&workspace, member)?);
        found.extend(libraries_named(member)?);
        found.extend(lints_not_inherited(member, read)?);
        if member.name == "trading" {
            found.extend(tokio_reached(&workspace, member)?);
        }
        if member.name == "desktop" {
            found.extend(features_from_other_files(&workspace, member, read)?);
        }
        if member.name != "desktop" {
            found.extend(m1_gate::violations(&workspace, member.name)?);
        }
    }
    found.extend(features_in_the_app(&app));
    // The whole graph also holds what Tauri needs on a phone, `reqwest` for one.
    let mut reached = BTreeSet::new();
    for system in systems {
        let system = json(system)?;
        reached.extend(m1_gate::violations(
            &Workspace::from_metadata(&system)?,
            "desktop",
        )?);
    }
    found.extend(reached);
    Ok(found)
}

fn json(metadata: &[u8]) -> Result<Value, String> {
    serde_json::from_slice(metadata)
        .map_err(|error| format!("the output of `cargo metadata` is not JSON: {error}"))
}

struct Workspace<'a> {
    root: &'a Path,
    members: Vec<Member<'a>>,
    /// By package id, as the graph.
    packages: BTreeMap<&'a str, &'a Value>,
    /// What each package depends on, over every kind of dependency and for every target system.
    graph: BTreeMap<&'a str, Vec<&'a str>>,
}

struct Member<'a> {
    id: &'a str,
    name: &'a str,
    manifest: &'a Path,
    package: &'a Value,
}

impl<'a> Workspace<'a> {
    fn from_metadata(metadata: &'a Value) -> Result<Self, String> {
        let mut packages = BTreeMap::new();
        for package in field(metadata, "packages", Value::as_array)? {
            packages.insert(field(package, "id", Value::as_str)?, package);
        }
        let mut graph = BTreeMap::new();
        let resolve = field(metadata, "resolve", |graph| {
            graph.is_object().then_some(graph)
        })?;
        for node in field(resolve, "nodes", Value::as_array)? {
            let id = field(node, "id", Value::as_str)?;
            graph.insert(id, field(node, "dependencies", texts)?);
        }
        let mut members = Vec::new();
        for id in field(metadata, "workspace_members", texts)? {
            let package = *entry(&packages, id)?;
            members.push(Member {
                id,
                name: field(package, "name", Value::as_str)?,
                manifest: Path::new(field(package, "manifest_path", Value::as_str)?),
                package,
            });
        }
        Ok(Self {
            root: Path::new(field(metadata, "workspace_root", Value::as_str)?),
            members,
            packages,
            graph,
        })
    }
}

/// A field that is missing or of another type is an error: a guard that read nothing must not pass.
pub fn field<'a, T>(
    value: &'a Value,
    key: &str,
    read: fn(&'a Value) -> Option<T>,
) -> Result<T, String> {
    let found = value.get(key).and_then(read);
    found.ok_or_else(|| format!("`cargo metadata` gives no `{key}` of the expected type"))
}

pub fn texts(value: &Value) -> Option<Vec<&str>> {
    value.as_array()?.iter().map(Value::as_str).collect()
}

pub fn entry<'m, T>(map: &'m BTreeMap<&str, T>, id: &str) -> Result<&'m T, String> {
    map.get(id)
        .ok_or_else(|| format!("`cargo metadata` does not describe the package `{id}`"))
}

fn member_list(workspace: &Workspace) -> Vec<String> {
    let table: BTreeSet<&str> = CRATE_TABLE.iter().map(|(name, _)| *name).collect();
    let members: BTreeSet<&str> = workspace.members.iter().map(|member| member.name).collect();
    let extra = members.difference(&table).map(|name| {
        format!("`{name}` is a workspace member and not in the crate table (04 §3, REQ-A-014)")
    });
    let missing = table.difference(&members).map(|name| {
        format!("`{name}` is in the crate table and not a workspace member (04 §3, REQ-A-014)")
    });
    extra.chain(missing).collect()
}

/// `cargo deny` skips the licence of an unpublished path crate and asks any other path crate only
/// for a licence, so nothing else would refuse one.
fn local_crates(workspace: &Workspace) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for (id, package) in &workspace.packages {
        // Null for a path crate.
        let source = field(package, "source", |source| {
            source.as_str().or(source.is_null().then_some(""))
        })?;
        let from_registry = source.starts_with("registry+");
        if !from_registry && !workspace.members.iter().any(|member| member.id == *id) {
            let name = field(package, "name", Value::as_str)?;
            found.push(format!(
                "`{name}` is a path or git crate and not a workspace member (04 §3): {id}"
            ));
        }
    }
    Ok(found)
}

fn dependencies_outside_the_table(
    workspace: &Workspace,
    member: &Member,
) -> Result<Vec<String>, String> {
    let row = CRATE_TABLE.iter().find(|(name, _)| *name == member.name);
    let allowed = row.map_or(&[][..], |(_, allowed)| allowed);
    let dependencies = entry(&workspace.graph, member.id)?;
    let others = workspace.members.iter();
    Ok(others
        .filter(|other| dependencies.contains(&other.id) && !allowed.contains(&other.name))
        .map(|other| {
            let (from, to) = (member.name, other.name);
            format!("`{from}` depends on `{to}`, which its row does not allow (04 §3)")
        })
        .collect())
}

/// No financial module calls a message provider or a broker, because it cannot name one.
fn libraries_named(member: &Member) -> Result<Vec<String>, String> {
    let mut named = BTreeSet::new();
    for dependency in field(member.package, "dependencies", Value::as_array)? {
        // The real name, also of a renamed dependency.
        named.insert(field(dependency, "name", Value::as_str)?);
    }
    let member = member.name;
    let refused = BROKER_AND_MESSAGE_LIBRARIES.iter();
    Ok(refused
        .filter(|library| member != "adapters" && named.contains(*library))
        .map(|library| {
            format!(
                "`{member}` names the library `{library}`, which only `adapters` may \
                 (02 §Engine, AT-02)"
            )
        })
        .collect())
}

/// `cargo metadata` does not report the lints, so the manifest is read as text, and only the form
/// that every manifest here has is accepted.
fn lints_not_inherited(member: &Member, read: ReadFile) -> Result<Option<String>, String> {
    let manifest = read_text(member.manifest, read)?;
    // Inside a multi-line string the two lines are text and not a table. Further down in the table
    // the second could be a key of an inline table that runs over several lines.
    let multi_line_string = manifest.contains("\"\"\"") || manifest.contains("'''");
    let mut lints = manifest.lines().skip_while(|line| *line != "[lints]");
    if !multi_line_string && lints.nth(1) == Some("workspace = true") {
        return Ok(None);
    }
    Ok(Some(format!(
        "`{}` does not inherit the workspace lints (02 §Engine): its manifest needs the line \
         `[lints]`, right under it `workspace = true`, and no multi-line string",
        member.name
    )))
}

fn read_text(path: &Path, read: ReadFile) -> Result<String, String> {
    read(path).map_err(|error| format!("{} could not be read: {error}", path.display()))
}

/// The name of every package that the member reaches, its own among them.
fn packages_reached<'a>(
    workspace: &Workspace<'a>,
    member: &Member<'a>,
) -> Result<BTreeSet<&'a str>, String> {
    let (mut seen, mut names) = (BTreeSet::new(), BTreeSet::new());
    let mut open = vec![member.id];
    while let Some(id) = open.pop() {
        if seen.insert(id) {
            let package = *entry(&workspace.packages, id)?;
            names.insert(field(package, "name", Value::as_str)?);
            open.extend(entry(&workspace.graph, id)?);
        }
    }
    Ok(names)
}

/// The trading core runs on plain threads, and only I/O at the edge uses Tokio. `trading` reaches
/// `core` and `market`, so the rule holds for what it takes from them too.
fn tokio_reached(workspace: &Workspace, trading: &Member) -> Result<Option<String>, String> {
    let reached = packages_reached(workspace, trading)?.contains("tokio");
    Ok(reached.then(|| {
        "`trading` reaches `tokio`, and no Tokio type may be in it (02 §Engine, 06 L6)".to_owned()
    }))
}

/// Each package of the app by its name, with the features that are on in it.
type App<'a> = BTreeSet<(&'a str, &'a str)>;

fn packages_of_the_app(tree: &[u8]) -> Result<App<'_>, String> {
    let tree = str::from_utf8(tree)
        .map_err(|error| format!("the output of `cargo tree` is not text: {error}"))?;
    let mut app = App::new();
    // An empty line stands between the systems.
    for line in tree.lines().filter(|line| !line.is_empty()) {
        let parts = line.split_once('|');
        let parts = parts.and_then(|(on, package)| Some((package.split_once(" v")?.0, on)));
        app.insert(parts.ok_or_else(|| format!("`cargo tree` gives the line `{line}`"))?);
    }
    if !app.iter().any(|(name, _)| *name == "desktop") {
        return Err("`cargo tree` does not show `desktop`".to_owned());
    }
    Ok(app)
}

/// A feature of our own crates is there for tests and measurements, whatever its name: it may make
/// what only one authority makes in the app, such as an approved intent. A test switches it on
/// through `[dev-dependencies]`. So there is no list to keep, and a forgotten name cannot ship.
fn features_in_the_app(app: &App) -> Vec<String> {
    let ours = |name| CRATE_TABLE.iter().any(|(member, _)| *member == name);
    let on = app
        .iter()
        .filter(|(name, on)| ours(*name) && !on.is_empty());
    on.map(|(name, on)| {
        format!("`{name}` is in the app with a feature on, and none may be (M1-104): {on}")
    })
    .collect()
}

/// `cargo tree` shows only the features that the manifests switch on. `cargo tauri build` takes
/// more of them, or another runner than cargo, from its own files, and the compiler takes flags
/// from the configuration of cargo. So those files hold what is written here and nothing else.
fn features_from_other_files(
    workspace: &Workspace,
    desktop: &Member,
    read: ReadFile,
) -> Result<Vec<String>, String> {
    const CONFIG: &str = "tauri.conf.json";
    const ALIAS: [&str; 2] = ["[alias]", "xtask = \"run --locked --package xtask --\""];
    let config = read_text(&desktop.manifest.with_file_name(CONFIG), read)?;
    let config: Value = serde_json::from_str(&config)
        .map_err(|error| format!("`{CONFIG}` of `desktop` is not JSON: {error}"))?;
    let build = config.get("build").and_then(Value::as_object);
    let build = build.ok_or_else(|| format!("`{CONFIG}` of `desktop` gives no `build`"))?;
    let others = build
        .keys()
        .filter(|key| !matches!(key.as_str(), "devUrl" | "frontendDist"));
    let mut found: Vec<_> = others
        .map(|key| {
            format!(
                "`{CONFIG}` of `desktop` has `build.{key}`, which could switch a feature on \
                 (M1-104)"
            )
        })
        .collect();
    let alias = read_text(&workspace.root.join(".cargo/config.toml"), read)?;
    if !alias.lines().eq(ALIAS) {
        found.push(
            "`.cargo/config.toml` holds more or less than the alias `xtask`, and it could \
             switch a feature on (M1-104)"
                .to_owned(),
        );
    }
    let absent = |path: &Path| {
        let file = read(path);
        file.is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
    };
    if !absent(&workspace.root.join(".cargo/config")) {
        found.push(
            "the workspace has the file `.cargo/config`, which could switch a feature on (M1-104)"
                .to_owned(),
        );
    }
    let mut names = vec![".cargo/config".to_owned(), ".cargo/config.toml".to_owned()];
    for system in ["linux", "macos", "windows"] {
        names.push(format!("tauri.{system}.conf.json"));
        names.push(format!("tauri.{system}.conf.json5"));
        names.push(format!("Tauri.{system}.toml"));
    }
    names.retain(|name| !absent(&desktop.manifest.with_file_name(name)));
    found.extend(names.iter().map(|name| {
        format!("`desktop` has the file `{name}`, which could switch a feature on (M1-104)")
    }));
    Ok(found)
}

/// Holds while M1 is the active milestone: nothing that is built can reach a broker or send a
/// message. The milestone that links the first of these libraries deletes this module, its call and
/// its test (`t_g_011_…`); no lasting rule uses it.
mod m1_gate {
    use super::{BROKER_AND_MESSAGE_LIBRARIES, Workspace, packages_reached};

    pub fn violations(workspace: &Workspace, member: &str) -> Result<Vec<String>, String> {
        let mut members = workspace.members.iter();
        let member = members
            .find(|other| other.name == member)
            .ok_or_else(|| format!("`cargo metadata` does not hold `{member}`"))?;
        let (name, reached) = (member.name, packages_reached(workspace, member)?);
        let libraries = BROKER_AND_MESSAGE_LIBRARIES.iter();
        Ok(libraries
            .filter(|library| reached.contains(*library))
            .map(|library| {
                format!("`{name}` reaches `{library}`, which M1 does not allow (27 §3, T-G-011)")
            })
            .collect())
    }
}

/// Only the trading core makes a `DurableCommand`, and tests do (06 L15). The type lies in `core`,
/// where Rust cannot reserve its constructor for one other crate. So nothing else has its name, and
/// the name is looked for in every source file: it stands there whatever the type is called.
pub mod durable_command {
    use super::{Workspace, json, read_text};
    use std::path::{Path, PathBuf};
    use std::{fs, io};

    pub fn violations(metadata: &[u8]) -> Result<Vec<String>, String> {
        // In two parts, so that it does not stand in this file.
        const NAME: &str = concat!("after_durable", "_record");
        let definition = format!("    pub fn {NAME}(command: VenueCommand) -> Self {{");
        let metadata = json(metadata)?;
        let (mut found, mut definitions) = (Vec::new(), 0);
        for member in Workspace::from_metadata(&metadata)?.members {
            let folder = member.manifest.with_file_name("");
            let files = sources(&folder)
                .map_err(|error| format!("{} could not be read: {error}", folder.display()))?;
            for path in files {
                let text = read_text(&path, &|path| fs::read_to_string(path))?;
                let file = path.strip_prefix(&folder).unwrap_or(&path);
                let module = file.with_extension("");
                let trading_core =
                    member.name == "runtime" && module.starts_with("src/trading_core");
                let mut lines = outside_tests(&text);
                lines.retain(|line| line.contains(NAME));
                for line in lines {
                    if line == definition {
                        definitions += 1;
                    } else if !trading_core && !file.starts_with("tests") {
                        let (member, file) = (member.name, file.display());
                        found.push(format!(
                            "`{member}` makes a `DurableCommand` in `{file}`, and only \
                             `runtime/trading_core` and tests may (06 L15): {}",
                            line.trim()
                        ));
                    }
                }
            }
        }
        if definitions != 1 {
            return Err(format!(
                "`{NAME}` of `DurableCommand` is defined {definitions} times and not once"
            ));
        }
        Ok(found)
    }

    pub fn sources(folder: &Path) -> io::Result<Vec<PathBuf>> {
        let mut found = Vec::new();
        for entry in fs::read_dir(folder)? {
            let path = entry?.path();
            if path.is_dir() {
                found.extend(sources(&path)?);
            } else if path.extension().is_some_and(|ending| ending == "rs") {
                found.push(path);
            }
        }
        Ok(found)
    }

    /// The lines of a file without its module `tests`. `cargo fmt` puts the end of the module at
    /// the start of a line.
    pub fn outside_tests(text: &str) -> Vec<&str> {
        let mut outside = Vec::new();
        let (mut lines, mut for_tests) = (text.lines(), false);
        while let Some(line) = lines.next() {
            if for_tests && line.ends_with("mod tests {") {
                lines.find(|line| *line == "}");
            } else {
                outside.push(line);
            }
            for_tests = line == "#[cfg(test)]";
        }
        outside
    }
}

/// What `trading/signal` holds are pure functions, and there is one evaluator (06 L6). The module
/// names itself, `core`, where the types of a market snapshot lie too, and what only computes.
/// Nothing beside it in the crate reads a chart, so no second evaluator can grow there.
mod pure_signal {
    use super::durable_command::{outside_tests, sources};
    use super::{Workspace, json, read_text};
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::Path;

    const CRATES: [&str; 3] = ["intellect_core", "serde", "toml"];
    const OF_STD: [&str; 5] = ["collections", "error", "fmt", "hash", "num"];
    const NUMBERS: [&str; 7] = ["i64", "i128", "u8", "u16", "u32", "u64", "usize"];
    /// What `core` has for a time and for a new identifier.
    const FROM_OUTSIDE: [&str; 6] = [
        "Clock",
        "SystemClock",
        "VirtualClock",
        "IdSource",
        "RandomIds",
        "SeededIds",
    ];
    const OF_THE_EVALUATOR: [&str; 4] = ["Chart", "charts", "Indicator", "eval"];

    pub fn violations(metadata: &[u8]) -> Result<Vec<String>, String> {
        let metadata = json(metadata)?;
        let (mut found, mut read) = (Vec::new(), 0);
        for member in Workspace::from_metadata(&metadata)?.members {
            if member.name != "trading" {
                continue;
            }
            let folder = member.manifest.with_file_name("");
            let files = sources(&folder)
                .map_err(|error| format!("{} could not be read: {error}", folder.display()))?;
            for path in files {
                let file = path.strip_prefix(&folder).unwrap_or(&path);
                let module = file.with_extension("");
                if !module.starts_with("src") || module.iter().any(|part| part == "tests") {
                    continue;
                }
                let text = read_text(&path, &|path| fs::read_to_string(path))?;
                let words = words(&text);
                let (named, may) = if module.starts_with("src/signal") {
                    read += 1;
                    (not_pure(&text, &words, &module), "`trading/signal` may not")
                } else {
                    let own = |word: &&Word<'_>| OF_THE_EVALUATOR.contains(&word.0);
                    let named = words.iter().filter(own);
                    let named = named.map(|(name, line)| ((*name).to_owned(), *line));
                    (named.collect(), "only `trading/signal` may")
                };
                for (name, line) in named {
                    let file = file.display();
                    found.push(format!(
                        "`{file}` of `trading` names `{name}`, which {may} (06 L6, T-A-006): {line}"
                    ));
                }
            }
        }
        if read == 0 {
            return Err("`trading/src/signal` has no source file (T-A-006)".to_owned());
        }
        Ok(found)
    }

    /// A name, a `::` or another sign, and the line in which it stands.
    type Word<'a> = (&'a str, &'a str);

    /// Without the comments and the module `tests`.
    fn words(text: &str) -> Vec<Word<'_>> {
        let mut words = Vec::new();
        for line in outside_tests(text) {
            let mut rest = line.split("//").next().unwrap_or_default().trim_start();
            while let Some(first) = rest.chars().next() {
                let length = match rest.find(|letter| !in_a_name(letter)) {
                    Some(0) if rest.starts_with("::") => 2,
                    Some(0) => first.len_utf8(),
                    end => end.unwrap_or(rest.len()),
                };
                let (word, after) = rest.split_at(length);
                words.push((word, line.trim()));
                rest = after.trim_start();
            }
        }
        words
    }

    fn in_a_name(letter: char) -> bool {
        letter.is_alphanumeric() || letter == '_'
    }

    /// What a file of the module names and may not.
    fn not_pure<'a>(text: &'a str, words: &[Word<'a>], module: &Path) -> Vec<(String, &'a str)> {
        let mut found = Vec::new();
        // `super` may be said so often before it leaves the module.
        let folders = module.iter().skip(2).filter(|part| *part != "mod");
        let depth = folders.count();
        let modules = words.iter().zip(words.iter().skip(1));
        let modules = modules.filter(|((word, _), _)| *word == "mod");
        let mut known: BTreeSet<&str> = modules.map(|(_, (name, _))| *name).collect();
        let (mut code, mut rest) = (Vec::new(), words.iter().copied());
        let mut imported = BTreeSet::new();
        while let Some((word, line)) = rest.next() {
            // `cargo fmt` begins a line with each import. A message can have the word too.
            let begins = line.starts_with("use ") || line.starts_with("pub");
            if word != "use" || !begins {
                code.push((word, line));
                continue;
            }
            let import = rest.by_ref().map(|(word, _)| word);
            let import: Vec<_> = import.take_while(|word| *word != ";").collect();
            let climbs = import.iter().filter(|word| **word == "super").count();
            let path = path(import.iter().copied());
            if climbs > depth || !may_be_named(&path, depth, &known) {
                found.push((path.join("::"), line));
            }
            imported.extend(import.into_iter().skip(1));
        }
        known.extend(imported);
        let mut before = "";
        for (at, (word, line)) in code.iter().enumerate() {
            let from = |at| path(code.iter().skip(at).map(|(word, _)| *word));
            let path = from(at);
            // `.parse::<u32>()` is no path, and a `::` after no name begins one at a crate.
            if before != "::" && path.len() > 1 && !may_be_named(&path, depth, &known) {
                found.push((path.join("::"), *line));
            }
            if *word == "::" && !before.ends_with(|end| in_a_name(end) || end == '>') {
                found.push((from(at + 1).join("::"), *line));
            }
            before = word;
        }
        let from_outside = words.iter().filter(|(word, _)| FROM_OUTSIDE.contains(word));
        found.extend(from_outside.map(|(word, line)| ((*word).to_owned(), *line)));
        let mut before = "";
        for line in text.lines().map(str::trim) {
            // The files of a module `tests` are not read, so it has to be one, and no other module
            // may have its code from there.
            let is_no_test = line.ends_with("mod tests;") && before != "#[cfg(test)]";
            for (is_there, name) in [
                (is_no_test, "tests"),
                (line.starts_with("#[path"), "path"),
                (line.contains("include!"), "include!"),
            ] {
                if is_there {
                    found.push((name.to_owned(), line));
                }
            }
            before = line;
        }
        found
    }

    /// The names with which these words begin, each after a `::`.
    fn path<'a>(mut words: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
        let mut path = Vec::new();
        while let Some(name) = words.next().filter(|word| word.starts_with(in_a_name)) {
            path.push(name);
            if words.next() != Some("::") {
                break;
            }
        }
        path
    }

    /// `known`: what the file declares or imports. Every import is judged by itself.
    fn may_be_named(path: &[&str], depth: usize, known: &BTreeSet<&str>) -> bool {
        match path {
            ["crate", next, ..] => *next == "signal",
            ["std", next, ..] => OF_STD.contains(next),
            ["self" | "super", ..] => path.iter().filter(|name| **name == "super").count() <= depth,
            [first, ..] => {
                let is_type = first.starts_with(char::is_uppercase);
                is_type || [&CRATES[..], &NUMBERS].concat().contains(first) || known.contains(first)
            }
            [] => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;

    const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

    /// What cargo reports for a workspace, and the files the test reads beside it.
    struct Sample {
        metadata: Value,
        app: String,
        files: BTreeMap<PathBuf, String>,
    }

    impl Sample {
        /// The members of the table, each a library that depends on nothing.
        fn new() -> Self {
            let metadata = json!({
                "packages": [],
                "workspace_members": [],
                "resolve": { "nodes": [] },
                "workspace_root": "w",
            });
            // As cargo prints it: one system after the other, and what it has shown before marked.
            let app = "|desktop v2.0.0 (/w/desktop)\n\
                       |core v0.0.0 (/w/core)\n\
                       default,std|serde v1.0.230\n\
                       |core v0.0.0 (/w/core) (*)\n\
                       \n\
                       |desktop v2.0.0 (/w/desktop)\n";
            let (app, files) = (app.to_owned(), BTreeMap::new());
            let mut sample = Self {
                metadata,
                app,
                files,
            };
            for (name, _) in CRATE_TABLE {
                sample.add_member(name);
            }
            let config = r#"{ "build": { "devUrl": "", "frontendDist": "" } }"#;
            sample.write("desktop", "tauri.conf.json", config);
            sample.write(".cargo", "config.toml", ALIAS);
            sample
        }

        fn add_member(&mut self, name: &str) {
            self.add_package(name, Value::Null);
            self.list("/workspace_members").push(json!(id(name)));
            self.write(name, "Cargo.toml", "[lints]\nworkspace = true\n");
        }

        fn add_package(&mut self, name: &str, source: Value) {
            self.list("/packages").push(json!({
                "id": id(name),
                "name": name,
                "source": source,
                "manifest_path": format!("w/{name}/Cargo.toml"),
                "dependencies": [],
            }));
            let node = json!({ "id": id(name), "dependencies": [] });
            self.list("/resolve/nodes").push(node);
        }

        /// Renamed, optional, and only for the tests on one system: it counts all the same.
        fn depend(&mut self, from: &str, to: &str) {
            let declared = json!({
                "name": to,
                "rename": "other",
                "kind": "dev",
                "optional": true,
                "target": "cfg(windows)",
            });
            self.entry("/packages", from).push(declared);
            self.entry("/resolve/nodes", from).push(json!(id(to)));
        }

        fn entry(&mut self, list: &str, name: &str) -> &mut Vec<Value> {
            let mut entries = self.list(list).iter_mut();
            let entry = entries.find(|entry| entry["id"] == id(name)).unwrap();
            entry["dependencies"].as_array_mut().unwrap()
        }

        fn list(&mut self, pointer: &str) -> &mut Vec<Value> {
            let list = self.metadata.pointer_mut(pointer).unwrap();
            list.as_array_mut().unwrap()
        }

        fn write(&mut self, name: &str, file: &str, text: &str) {
            let path = Path::new("w").join(name).join(file);
            self.files.insert(path, text.to_owned());
        }

        fn result(&self) -> Result<Vec<String>, String> {
            self.result_on([self; 3])
        }

        /// With what each system of the app takes from the graph.
        fn result_on(&self, systems: [&Self; 3]) -> Result<Vec<String>, String> {
            let [metadata, a, b, c] = [self, systems[0], systems[1], systems[2]]
                .map(|sample| sample.metadata.to_string().into_bytes());
            violations(&metadata, &[a, b, c], self.app.as_bytes(), &|path| {
                let text = self.files.get(path).cloned();
                text.ok_or_else(|| io::ErrorKind::NotFound.into())
            })
        }

        fn violations(&self) -> Vec<String> {
            self.result().unwrap()
        }
    }

    const ALIAS: &str = "[alias]\nxtask = \"run --locked --package xtask --\"\n";

    /// Unlike the name, so that a rule that takes one for the other finds nothing.
    fn id(name: &str) -> String {
        format!("id of {name}")
    }

    #[test]
    fn t_a_014_the_crate_table_itself_passes() {
        let mut sample = Sample::new();
        assert_eq!(sample.result(), Ok(vec![]));
        for (name, allowed) in CRATE_TABLE {
            for other in *allowed {
                sample.depend(name, other);
            }
        }
        assert_eq!(sample.result(), Ok(vec![]));
    }

    #[test]
    fn t_a_014_a_dependency_outside_the_table_is_refused() {
        // Written out a second time, so that a widened row of the table is seen. A new row of the
        // table needs its row here too.
        let rows = [
            ("core", ""),
            ("market", "core"),
            ("trading", "core market"),
            ("adapters", "core"),
            ("storage", "core"),
            ("research", "core market storage"),
            ("api", "core storage"),
            (
                "runtime",
                "core market trading adapters storage research api",
            ),
            ("desktop", "runtime api"),
            ("xtask", ""),
        ];
        let table = CRATE_TABLE.iter().map(|(name, _)| *name);
        assert!(table.eq(rows.iter().map(|(name, _)| *name)));
        for (from, allowed) in rows {
            for (to, _) in rows.into_iter().filter(|(to, _)| *to != from) {
                let mut sample = Sample::new();
                sample.depend(from, to);
                let refused = !allowed.split(' ').any(|name| name == to);
                let line =
                    format!("`{from}` depends on `{to}`, which its row does not allow (04 §3)");
                assert_eq!(sample.violations(), Vec::from_iter(refused.then_some(line)));
            }
        }
    }

    #[test]
    fn t_a_014_the_members_are_exactly_those_of_the_table() {
        let mut sample = Sample::new();
        sample.add_member("extra");
        assert_eq!(
            sample.violations(),
            ["`extra` is a workspace member and not in the crate table (04 §3, REQ-A-014)"]
        );

        let mut sample = Sample::new();
        let members = sample.list("/workspace_members");
        members.retain(|member| *member != id("api"));
        sample
            .list("/packages")
            .retain(|package| package["name"] != "api");
        assert_eq!(
            sample.violations(),
            ["`api` is in the crate table and not a workspace member (04 §3, REQ-A-014)"]
        );
    }

    #[test]
    fn t_a_014_a_local_crate_outside_the_member_list_is_refused() {
        for source in [Value::Null, json!("git+https://example.test/helper")] {
            let mut sample = Sample::new();
            sample.add_package("helper", source);
            sample.depend("storage", "helper");
            let refused = "`helper` is a path or git crate and not a workspace member (04 §3)";
            assert_eq!(sample.violations(), [format!("{refused}: id of helper")]);

            // The name of a member does not make it one.
            sample.list("/packages").last_mut().unwrap()["name"] = json!("core");
            let refused = refused.replace("helper", "core");
            assert_eq!(sample.violations(), [format!("{refused}: id of helper")]);
        }
        let mut sample = Sample::new();
        sample.add_package("helper", json!(CRATES_IO));
        sample.depend("storage", "helper");
        assert_eq!(sample.result(), Ok(vec![]));
    }

    #[test]
    fn t_a_014_a_member_without_the_workspace_lints_is_refused() {
        let expected = "`storage` does not inherit the workspace lints (02 §Engine): its manifest \
                        needs the line `[lints]`, right under it `workspace = true`, and no \
                        multi-line string";
        for manifest in [
            "[package]\ndescription = \"\"\"\n[lints]\nworkspace = true\n\"\"\"\n",
            "[package]\ndescription = '''\n[lints]\nworkspace = true\n'''\n",
            "[lints]\nrust.unused = {\nlevel = \"warn\",\nworkspace = true\n}\n",
            "[lints]\n  [dependencies]\nworkspace = true\n",
            "[package]\nname = \"storage\"\n",
            "[lints]\n\n[dependencies]\nworkspace = true\n",
            "[lints]\n# workspace = true\n",
            "lints.workspace = true\n",
            "[lints-off]\nworkspace = true\n",
            "[lints] \nworkspace = true\n",
        ] {
            let mut sample = Sample::new();
            sample.write("storage", "Cargo.toml", manifest);
            assert_eq!(sample.violations(), [expected]);
        }
        let mut sample = Sample::new();
        sample.files.remove(Path::new("w/storage/Cargo.toml"));
        assert!(sample.result().unwrap_err().contains("Cargo.toml"));
    }

    #[test]
    fn at_02_only_adapters_names_a_broker_or_message_library() {
        for library in ["ibapi", "reqwest", "tokio-tungstenite", "lettre"] {
            for (name, _) in CRATE_TABLE {
                let mut sample = Sample::new();
                sample.add_package(library, json!(CRATES_IO));
                sample.depend(name, library);
                // Other rules may refuse the same sample.
                let mut found = sample.violations();
                found.retain(|line| line.contains("AT-02"));
                assert_eq!(found, Vec::from_iter(names_a_library(name, library)));
            }
        }
    }

    fn names_a_library(name: &str, library: &str) -> Option<String> {
        let line = format!(
            "`{name}` names the library `{library}`, which only `adapters` may (02 §Engine, AT-02)"
        );
        (name != "adapters").then_some(line)
    }

    /// The part of 06 L2 that the graph shows.
    #[test]
    fn t_a_002_only_runtime_depends_on_adapters_and_no_other_crate_names_a_broker_library() {
        for (name, _) in CRATE_TABLE.iter().filter(|(name, _)| *name != "adapters") {
            let mut sample = Sample::new();
            sample.depend(name, "adapters");
            assert_eq!(sample.violations().is_empty(), *name == "runtime", "{name}");
            for library in ["ibapi", "reqwest", "tokio-tungstenite"] {
                let mut sample = Sample::new();
                sample.add_package(library, json!(CRATES_IO));
                sample.depend(name, library);
                let refused = names_a_library(name, library).unwrap();
                assert!(sample.violations().contains(&refused), "{refused}");
            }
        }
    }

    #[test]
    fn t_g_011_no_crate_reaches_a_broker_or_message_library() {
        let reached = |name: &str, library: &str| {
            format!("`{name}` reaches `{library}`, which M1 does not allow (27 §3, T-G-011)")
        };
        for library in ["ibapi", "reqwest", "tokio-tungstenite", "lettre"] {
            for (name, _) in CRATE_TABLE {
                let mut sample = Sample::new();
                sample.add_package(library, json!(CRATES_IO));
                sample.depend(name, library);
                let mut expected = Vec::from_iter(names_a_library(name, library));
                expected.push(reached(name, library));
                assert_eq!(sample.violations(), expected);

                // Through other crates, and round in a circle.
                let mut sample = Sample::new();
                sample.add_package("pool", json!(CRATES_IO));
                sample.add_package(library, json!(CRATES_IO));
                sample.depend(name, "pool");
                sample.depend("pool", library);
                sample.depend(library, "pool");
                assert_eq!(sample.violations(), [reached(name, library)]);
            }

            // For `desktop` each of its three systems counts: Tauri names `reqwest` for a phone.
            let mut phone = Sample::new();
            phone.add_package("tauri", json!(CRATES_IO));
            phone.add_package(library, json!(CRATES_IO));
            phone.depend("desktop", "tauri");
            phone.depend("tauri", library);
            let clean = Sample::new();
            assert_eq!(phone.result_on([&clean; 3]), Ok(vec![]));
            for at in 0..3 {
                let mut systems = [&clean; 3];
                systems[at] = &phone;
                let expected = Ok(vec![reached("desktop", library)]);
                assert_eq!(clean.result_on(systems), expected, "{at}");
            }
        }
    }

    #[test]
    fn trading_does_not_reach_tokio() {
        let refused = "`trading` reaches `tokio`, and no Tokio type may be in it \
                       (02 §Engine, 06 L6)";
        for (name, _) in CRATE_TABLE {
            let mut sample = Sample::new();
            sample.add_package("tokio", json!(CRATES_IO));
            sample.depend(name, "tokio");
            let expected = Vec::from_iter((*name == "trading").then_some(refused));
            assert_eq!(sample.violations(), expected, "{name}");
        }
        let mut sample = Sample::new();
        sample.add_package("tokio", json!(CRATES_IO));
        sample.depend("trading", "market");
        sample.depend("market", "tokio");
        assert_eq!(sample.violations(), [refused]);
    }

    #[test]
    fn no_crate_of_ours_is_in_the_app_with_a_feature_on() {
        for (name, _) in CRATE_TABLE {
            for on in ["contract-suite", "default", "default,measure"] {
                let app = Sample::new().app;
                let line = format!("{on}|{name} v0.0.0 (/w/{name}) (*)\n");
                let expected = format!(
                    "`{name}` is in the app with a feature on, and none may be (M1-104): {on}"
                );
                // On the first system and on the last, before and after a line without it.
                for app in [format!("{line}{app}"), format!("{app}{line}")] {
                    let mut sample = Sample::new();
                    sample.app = app;
                    assert_eq!(sample.violations(), [&*expected]);
                }
            }
        }
    }

    #[test]
    fn no_file_beside_the_manifests_switches_a_feature_on() {
        // A runner may be a command with its own arguments, and `features` the short form of it.
        for key in ["features", "runner", "beforeBuildCommand"] {
            let mut sample = Sample::new();
            let config = json!({ "build": { "devUrl": "", (key): ["runtime/contract-suite"] } });
            sample.write("desktop", "tauri.conf.json", &config.to_string());
            let refused = format!(
                "`tauri.conf.json` of `desktop` has `build.{key}`, which could switch a feature \
                 on (M1-104)"
            );
            assert_eq!(sample.violations(), [refused]);
        }

        let flags = "[build]\nrustflags = [\"--cfg\", \"feature=\\\"contract-suite\\\"\"]\n";
        // Without `--locked` cargo corrects `Cargo.lock` before any gate has read it.
        let unlocked = ALIAS.replace("--locked ", "");
        let more = format!("{ALIAS}{flags}");
        for config in [more, flags.to_owned(), unlocked, String::new()] {
            let mut sample = Sample::new();
            sample.write(".cargo", "config.toml", &config);
            let refused = "`.cargo/config.toml` holds more or less than the alias `xtask`, and it \
                           could switch a feature on (M1-104)";
            assert_eq!(sample.violations(), [refused]);
        }
        let mut sample = Sample::new();
        sample.files.remove(Path::new("w/.cargo/config.toml"));
        assert!(sample.result().unwrap_err().contains("config.toml"));
        let mut sample = Sample::new();
        sample.write(".cargo", "config", flags);
        let refused = "the workspace has the file `.cargo/config`, which could switch a feature \
                       on (M1-104)";
        assert_eq!(sample.violations(), [refused]);

        for name in [
            "tauri.linux.conf.json",
            "tauri.linux.conf.json5",
            "Tauri.linux.toml",
            "tauri.macos.conf.json",
            "tauri.macos.conf.json5",
            "Tauri.macos.toml",
            "tauri.windows.conf.json",
            "tauri.windows.conf.json5",
            "Tauri.windows.toml",
            ".cargo/config",
            ".cargo/config.toml",
        ] {
            let mut sample = Sample::new();
            sample.write("desktop", name, "");
            let refused = format!(
                "`desktop` has the file `{name}`, which could switch a feature on (M1-104)"
            );
            assert_eq!(sample.violations(), [refused]);
        }

        // Not JSON, although the bundler would read it, and not there.
        let mut sample = Sample::new();
        sample.write(
            "desktop",
            "tauri.conf.json",
            "{ build: { features: ['x'] } }",
        );
        assert!(sample.result().unwrap_err().contains("is not JSON"));
        for config in ["{}", r#"{ "build": [] }"#] {
            sample.write("desktop", "tauri.conf.json", config);
            assert!(sample.result().unwrap_err().contains("gives no `build`"));
        }
        sample.files.remove(Path::new("w/desktop/tauri.conf.json"));
        assert!(sample.result().unwrap_err().contains("tauri.conf.json"));
    }

    #[test]
    fn a_file_of_the_bundler_that_cannot_be_read_is_not_taken_as_absent() {
        let sample = Sample::new();
        let metadata = sample.metadata.to_string().into_bytes();
        let systems = [&metadata; 3].map(Clone::clone);
        let found = violations(&metadata, &systems, sample.app.as_bytes(), &|path| {
            if path.ends_with("Tauri.linux.toml") {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            let text = sample.files.get(path).cloned();
            text.ok_or_else(|| io::ErrorKind::NotFound.into())
        });
        let refused = "`desktop` has the file `Tauri.linux.toml`, which could switch a feature on \
                       (M1-104)";
        assert_eq!(found, Ok(vec![refused.to_owned()]));
    }

    #[test]
    fn a_tree_that_cannot_be_read_is_never_taken_as_an_app_without_features() {
        for (app, message) in [
            ("", "does not show `desktop`"),
            ("|core v0.0.0 (/w/core)\n", "does not show `desktop`"),
            ("|desktop v2.0.0\ncore v0.0.0\n", "the line `core v0.0.0`"),
            ("|desktop v2.0.0\n|core\n", "the line `|core`"),
        ] {
            let mut sample = Sample::new();
            sample.app = app.to_owned();
            let error = sample.result().unwrap_err();
            assert!(error.contains(message), "{app}: {error}");
        }
        let metadata = Sample::new().metadata.to_string().into_bytes();
        let systems = [&metadata; 3].map(Clone::clone);
        let error = violations(&metadata, &systems, b"\xff", &|_| Ok(String::new()));
        assert!(error.unwrap_err().contains("is not text"));
    }

    /// The build of the app is asked for as such: its three systems, and not what its tests add.
    #[cfg(unix)]
    #[test]
    fn a_cargo_that_does_not_show_the_app_fails_the_test() {
        let temp = crate::tests::Temp::new("arch");
        let cargo = temp.script("cargo", "[ \"$1\" = metadata ]");
        let step = "`cargo tree --package desktop --edges no-dev --prefix none --format {f}|{p} \
                    --target aarch64-apple-darwin --target x86_64-pc-windows-msvc \
                    --target x86_64-unknown-linux-gnu`";
        let failure = check(cargo.as_os_str(), Path::new(".")).unwrap_err();
        assert!(
            failure.starts_with(&format!("xtask: {step} failed: ")),
            "{failure}"
        );
        for system in [
            "aarch64-apple-darwin",
            "x86_64-pc-windows-msvc",
            "x86_64-unknown-linux-gnu",
        ] {
            let temp = crate::tests::Temp::new(system);
            let asked =
                format!("metadata --format-version 1 --all-features --filter-platform {system}");
            let cargo = temp.script("cargo", &format!("[ \"$*\" != \"{asked}\" ]"));
            let failure = check(cargo.as_os_str(), Path::new(".")).unwrap_err();
            let step = format!("xtask: `cargo {asked}` failed: ");
            assert!(failure.starts_with(&step), "{failure}");
        }
    }

    #[test]
    fn metadata_that_cannot_be_read_is_never_taken_as_empty() {
        let sample = Sample::new();
        let whole = sample.metadata.to_string().into_bytes();
        let read = |path: &Path| {
            let text = sample.files.get(path).cloned();
            text.ok_or_else(|| io::ErrorKind::NotFound.into())
        };
        let app = sample.app.as_bytes();
        let clean = [&whole; 3].map(Clone::clone);
        assert_eq!(violations(&whole, &clean, app, &read), Ok(vec![]));
        // Nor is that of one system, or one that does not hold `desktop`.
        let mut other = Sample::new();
        let members = other.list("/workspace_members");
        members.retain(|member| *member != id("desktop"));
        for text in ["", "{}", "[]", &other.metadata.to_string()] {
            for at in 0..3 {
                let mut systems = clean.clone();
                systems[at] = text.as_bytes().to_vec();
                assert!(
                    violations(&whole, &systems, app, &read).is_err(),
                    "{at} {text}"
                );
            }
        }
        for text in ["", "{}", "[]"] {
            assert!(violations(text.as_bytes(), &clean, app, &read).is_err());
        }
        for (parent, key) in [
            ("", "packages"),
            ("", "workspace_members"),
            ("", "resolve"),
            ("", "workspace_root"),
            ("/resolve", "nodes"),
            ("/resolve/nodes/1", "id"),
            ("/resolve/nodes/1", "dependencies"),
            ("/packages/1", "id"),
            ("/packages/1", "name"),
            ("/packages/1", "source"),
            ("/packages/1", "manifest_path"),
            ("/packages/1", "dependencies"),
            ("/packages/1/dependencies/0", "name"),
        ] {
            assert_field_is_needed(parent, key);
        }
        // A package that the graph does not hold.
        let mut sample = Sample::new();
        sample.list("/resolve/nodes").clear();
        assert!(sample.result().unwrap_err().contains("id of core"));
    }

    /// Package 1 is `market`, which every rule reads.
    fn assert_field_is_needed(parent: &str, key: &str) {
        for other_type in [None, Some(json!(1))] {
            let mut sample = Sample::new();
            sample.depend("market", "core");
            let fields = sample.metadata.pointer_mut(parent).unwrap();
            let fields = fields.as_object_mut().unwrap();
            fields.remove(key);
            fields.extend(other_type.map(|value| (key.to_owned(), value)));
            let message = sample.result().unwrap_err();
            assert!(message.contains(&format!("`{key}`")), "{key}: {message}");
        }
    }

    #[test]
    fn the_verdict_lists_every_violation_and_then_the_failure() {
        assert_eq!(verdict(Ok(vec![])), Ok(()));
        assert_eq!(
            verdict(Ok(vec!["one".to_owned()])).unwrap_err(),
            "one\nxtask: the architecture test failed: violations found: 1"
        );
        let found = vec!["one".to_owned(), "two".to_owned()];
        assert_eq!(
            verdict(Ok(found)).unwrap_err(),
            "one\ntwo\nxtask: the architecture test failed: violations found: 2"
        );
        assert_eq!(
            verdict(Err("no `name`".to_owned())).unwrap_err(),
            "xtask: the architecture test failed: no `name`"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_cargo_that_fails_or_reports_nothing_fails_the_test() {
        let failure = |cargo: &str| check(OsStr::new(cargo), Path::new(".")).unwrap_err();
        let step = "`cargo metadata --format-version 1 --all-features`";
        assert!(failure("false").starts_with(&format!("xtask: {step} failed: ")));
        assert!(failure("no-such-program").contains(step));
        assert!(failure("true").starts_with("xtask: the architecture test failed: "));
    }

    /// What `check` says of the members of the table with these sources on the disk.
    #[cfg(unix)]
    fn check_on_disk(sources: &[(&str, &str)]) -> Result<(), String> {
        let temp = crate::tests::Temp::new("sources");
        let mut sample = Sample::new();
        if !sources.iter().any(|(path, _)| path.contains("signal.")) {
            sample.write("", "trading/src/signal.rs", "");
        }
        for (path, text) in sources {
            sample.write("", path, text);
        }
        for (path, text) in &sample.files {
            let path = temp.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let root = temp.0.join("w").display().to_string();
        let metadata = sample.metadata.to_string();
        let metadata = metadata.replace("\"w/", &format!("\"{root}/"));
        let metadata = metadata.replace("\"w\"", &format!("\"{root}\""));
        fs::write(temp.0.join("metadata"), metadata).unwrap();
        fs::write(temp.0.join("tree"), sample.app).unwrap();
        let cargo = temp.script("cargo", "cat \"$(dirname \"$0\")/$1\"");
        check(cargo.as_os_str(), Path::new("."))
    }

    #[cfg(unix)]
    const DEFINED_IN: &str = "core/src/trading_types/venue.rs";
    #[cfg(unix)]
    const DEFINITION: &str =
        "impl X {\n    pub fn after_durable_record(command: VenueCommand) -> Self {\n";

    #[cfg(unix)]
    #[test]
    fn t_a_006_the_signal_module_names_only_itself_core_and_what_computes() {
        let good = "//! See `crate::risk::Rails`.\n\
                    mod gates;\n\
                    #[cfg(test)]\n\
                    pub(super) mod tests;\n\
                    \n\
                    pub use gates::Gated;\n\
                    \n\
                    use super::eval::{Catalogue, evaluate};\n\
                    use crate::signal::eval::place;\n\
                    use intellect_core::signal_types::{\n\
                    \x20   Outcome, Verdict,\n\
                    };\n\
                    use std::collections::BTreeMap;\n\
                    use std::fmt;\n\
                    \n\
                    fn f(account: u32, risk: &Risk) -> u32 {\n\
                    \x20   let one = gates::of(\"1\".parse::<u32>());\n\
                    \x20   let all = u32::from(one) + Vec::<u32>::new().len();\n\
                    \x20   let text = \"It cannot use this\";\n\
                    \x20   risk.account + account + all // like crate::account::Orders\n\
                    }\n\
                    \n\
                    impl fmt::Display for Gated {}\n";
        let tests = "#[cfg(test)]\nmod tests {\n    use market::registry::Registry;\n}\n";
        let deeper = "pub use super::super::eval::Catalogue;";
        for (path, text) in [
            ("trading/src/signal/scan.rs", good),
            ("trading/src/signal.rs", tests),
            ("trading/src/signal/scan/gates.rs", deeper),
            (
                "trading/src/signal/scan/tests.rs",
                "use market::bars::BarBook;",
            ),
            ("trading/src/signal/scan/tests/a.rs", "use tokio::spawn;"),
            ("trading/src/signals.rs", "use crate::risk::Rails;"),
            ("trading/src/account.rs", "use crate::risk::Rails;"),
            ("runtime/src/signal.rs", "use trading::risk::Rails;"),
        ] {
            let sources = [
                (DEFINED_IN, DEFINITION),
                ("trading/src/signal.rs", ""),
                (path, text),
            ];
            assert_eq!(check_on_disk(&sources), Ok(()), "{path}");
        }
        let refused = |file: &str, line: &str, name: &str, may: &str| {
            let path = format!("trading/{file}");
            let text = format!("//! What it does.\n\n    {line}\n");
            let sources = [
                (DEFINED_IN, DEFINITION),
                ("trading/src/signal.rs", ""),
                (&path, &text),
            ];
            // Of an import over several lines the first one is shown.
            let shown = line.lines().next().unwrap();
            let refused = format!(
                "`{file}` of `trading` names `{name}`, which {may} (06 L6, T-A-006): {shown}\n\
                 xtask: the architecture test failed: violations found: 1"
            );
            assert_eq!(check_on_disk(&sources), Err(refused), "{line}");
        };
        let not_in_signal = "`trading/signal` may not";
        for (name, line) in [
            // The authorities, what `lib.rs` exports again, and a module beside `signal`.
            (
                "crate::account::orders::Order",
                "use crate::account::orders::Order;",
            ),
            (
                "crate::account::Order::new",
                "let order = crate ::account:: Order::new();",
            ),
            ("crate::risk", "pub(super) use crate::risk;"),
            ("crate", "use crate::{risk as r, signal::eval};"),
            ("crate", "use crate as all;"),
            ("crate::Order", "use crate::Order;"),
            ("crate::helpers::now", "let now = crate::helpers::now();"),
            ("crate::wealth::stage", "crate::wealth::stage(),"),
            // Another crate.
            ("tokio::spawn", "tokio::spawn(work);"),
            ("tokio", "use tokio;"),
            ("tokio", "pub(super) use tokio;"),
            ("market::bars::BarBook", "use market::bars::BarBook;"),
            ("market", "use market::{\n        bars::BarBook,\n    };"),
            ("storage::Journal", "let journal: storage::Journal;"),
            ("", "use {storage::Journal};"),
            ("", "use ::storage::Journal;"),
            ("storage::open", "work(::storage::open());"),
            // What reads or keeps something outside the arguments.
            ("std::fs::read", "let file = std::fs::read(path);"),
            ("std::env::var", "std::env::var(name)"),
            ("std::net::TcpStream", "use std::net::TcpStream;"),
            (
                "std::sync::atomic::AtomicU32",
                "static COUNT: std::sync::atomic::AtomicU32;",
            ),
            ("std", "use std::{fmt, fs};"),
            ("core::cell::Cell", "use core::cell::Cell;"),
            ("SystemClock", "let clock = SystemClock::start();"),
            ("RandomIds", "let ids = RandomIds;"),
            // Code that this check does not read.
            ("tests", "mod tests;"),
            ("path", "#[path = \"tests/a.rs\"]"),
            ("include!", "include!(\"tests/a.rs\");"),
        ] {
            for file in [
                "src/signal.rs",
                "src/signal/eval.rs",
                "src/signal/eval/rules.rs",
            ] {
                refused(file, line, name, not_in_signal);
            }
        }
        for (file, name, line) in [
            ("src/signal.rs", "super::risk", "use super::risk;"),
            (
                "src/signal/eval.rs",
                "super::super::risk::rails",
                "let rails = super::super::risk::rails();",
            ),
            (
                "src/signal/eval/rules.rs",
                "self::super::super::super::risk",
                "use self::super::super::super::risk;",
            ),
            (
                "src/signal/eval.rs",
                "super",
                "use super::{eval, super::risk};",
            ),
        ] {
            refused(file, line, name, not_in_signal);
        }
        for (name, line) in [
            ("Chart", "fn holds(chart: &Chart) -> bool {"),
            ("Indicator", "use intellect_core::market_types::Indicator;"),
            ("charts", "let close = state.charts.first();"),
            ("eval", "pub use signal::eval::evaluate;"),
        ] {
            for file in ["src/lib.rs", "src/account.rs", "src/risk/evaluator.rs"] {
                refused(file, line, name, "only `trading/signal` may");
            }
        }
        // A folder that was renamed must not pass because nothing was read.
        let none = [(DEFINED_IN, DEFINITION), ("trading/src/signal.md", "")];
        let expected = "xtask: the architecture test failed: `trading/src/signal` has no source \
                        file (T-A-006)";
        assert_eq!(check_on_disk(&none), Err(expected.to_owned()));
    }

    #[cfg(unix)]
    #[test]
    fn only_the_trading_core_and_tests_make_a_durable_command() {
        const CALL: &str = "    let command = Released::after_durable_record(command);\n";
        let tests = format!("use x;\n\n#[cfg(test)]\nmod tests {{\n{CALL}}}\n");
        let (outside, item, always) = (
            format!("{tests}\nfn send() {{\n{CALL}}}\n"),
            format!("use x;\n\n#[cfg(test)]\nuse y;\n\nfn send() {{\n{CALL}}}\n"),
            format!("use x;\n\nmod tests {{\n{CALL}}}\n"),
        );
        for (path, text) in [
            ("runtime/src/trading_core.rs", CALL),
            ("runtime/src/trading_core/release.rs", CALL),
            ("runtime/tests/scenario/venue.rs", CALL),
            ("adapters/src/venue.rs", &tests),
            ("adapters/src/venue.md", CALL),
        ] {
            let sources = [(DEFINED_IN, DEFINITION), (path, text)];
            assert_eq!(check_on_disk(&sources), Ok(()), "{path}");
        }
        for (member, file, text) in [
            ("runtime", "src/trading_core_2.rs", CALL),
            ("runtime", "src/engine.rs", CALL),
            ("trading", "src/trading_core.rs", CALL),
            ("adapters", "src/tests/venue.rs", CALL),
            ("adapters", "src/venue.rs", &outside),
            ("adapters", "src/venue.rs", &item),
            ("adapters", "src/venue.rs", &always),
            ("core", "src/event.rs", CALL),
            ("desktop", "build.rs", CALL),
            ("xtask", "src/main.rs", CALL),
        ] {
            let path = format!("{member}/{file}");
            let sources = [(DEFINED_IN, DEFINITION), (&path, text)];
            let refused = format!(
                "`{member}` makes a `DurableCommand` in `{file}`, and only `runtime/trading_core` \
                 and tests may (06 L15): {}\n\
                 xtask: the architecture test failed: violations found: 1",
                CALL.trim()
            );
            assert_eq!(check_on_disk(&sources), Err(refused));
        }
        // Without the name the rule would find nothing.
        let twice = DEFINITION.repeat(2);
        for (text, times) in [("impl X {\n", 0), (&twice, 2)] {
            let error = check_on_disk(&[(DEFINED_IN, text)]).unwrap_err();
            let expected = format!(
                "xtask: the architecture test failed: `after_durable_record` of `DurableCommand` \
                 is defined {times} times and not once"
            );
            assert_eq!(error, expected);
        }
    }
}
