//! The architecture test, from `cargo metadata` (T-A-014, AT-02, T-G-011).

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

/// With all features on, the graph also holds the optional dependencies.
const METADATA: [&str; 4] = ["metadata", "--format-version", "1", "--all-features"];

type ReadFile<'a> = &'a dyn Fn(&Path) -> io::Result<String>;

pub fn check(cargo: &OsStr, root: &Path) -> Result<(), String> {
    let metadata = cargo_metadata(cargo, root)?;
    verdict(violations(&metadata, &|path| fs::read_to_string(path)))?;
    println!("xtask: the architecture test passed");
    Ok(())
}

fn cargo_metadata(cargo: &OsStr, root: &Path) -> Result<Vec<u8>, String> {
    let mut command = Command::new(cargo);
    command
        .args(METADATA)
        .current_dir(root)
        .stderr(Stdio::inherit());
    let (status, metadata) = match command.output() {
        Ok(output) => (Ok(output.status), output.stdout),
        Err(error) => (Err(error), Vec::new()),
    };
    step_result(&format!("cargo {}", METADATA.join(" ")), status)?;
    Ok(metadata)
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

fn violations(metadata: &[u8], read: ReadFile) -> Result<Vec<String>, String> {
    let metadata = serde_json::from_slice(metadata)
        .map_err(|error| format!("the output of `cargo metadata` is not JSON: {error}"))?;
    let workspace = Workspace::from_metadata(&metadata)?;
    let mut found = member_list(&workspace);
    found.extend(local_crates(&workspace)?);
    for member in &workspace.members {
        found.extend(dependencies_outside_the_table(&workspace, member)?);
        found.extend(libraries_named(member)?);
        found.extend(lints_not_inherited(member, read)?);
    }
    found.extend(m0_gate::violations(&workspace, read)?);
    Ok(found)
}

struct Workspace<'a> {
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

/// Holds while M0 is the active milestone. The milestone that adds the first adapter deletes this
/// module, its call and its tests (`t_g_011_…`); no lasting rule uses it.
mod m0_gate {
    use super::{Member, ReadFile, Workspace, entry, field, read_text, texts};
    use serde_json::Value;
    use std::collections::BTreeSet;
    use std::path::Path;

    const ENGINE_CRATES: [&str; 8] = [
        "core", "market", "trading", "adapters", "storage", "research", "api", "runtime",
    ];
    const REFUSED: [&str; 5] = ["ibapi", "reqwest", "tokio-tungstenite", "lettre", "tokio"];
    const EMPTY_CRATES: [&str; 4] = ["market", "trading", "adapters", "research"];

    pub fn violations(workspace: &Workspace, read: ReadFile) -> Result<Vec<String>, String> {
        let mut found = Vec::new();
        for member in &workspace.members {
            if ENGINE_CRATES.contains(&member.name) {
                found.extend(libraries_reached(workspace, member)?);
            }
            if EMPTY_CRATES.contains(&member.name) {
                found.extend(source_not_empty(member, read)?);
            }
        }
        Ok(found)
    }

    fn libraries_reached(workspace: &Workspace, member: &Member) -> Result<Vec<String>, String> {
        let (mut seen, mut names) = (BTreeSet::new(), BTreeSet::new());
        let mut open = vec![member.id];
        while let Some(id) = open.pop() {
            if seen.insert(id) {
                let package = *entry(&workspace.packages, id)?;
                names.insert(field(package, "name", Value::as_str)?);
                open.extend(entry(&workspace.graph, id)?);
            }
        }
        let reached = REFUSED.iter().filter(|library| names.contains(*library));
        Ok(reached
            .map(|library| refused(member, &format!("reaches `{library}`")))
            .collect())
    }

    fn source_not_empty(member: &Member, read: ReadFile) -> Result<Vec<String>, String> {
        let library = member.manifest.with_file_name("src").join("lib.rs");
        let (mut found, mut has_library) = (Vec::new(), false);
        for target in field(member.package, "targets", Value::as_array)? {
            let path = field(target, "src_path", Value::as_str)?;
            if field(target, "kind", texts)? == ["lib"] && Path::new(path) == library {
                has_library = true;
            } else {
                found.push(refused(member, &format!("has the target `{path}`")));
            }
        }
        if !has_library {
            let name = member.name;
            found.push(format!(
                "`{name}` has no library `src/lib.rs` for the M0 gate to read (27 §3, T-G-011)"
            ));
            return Ok(found);
        }
        let text = read_text(&library, read)?;
        if let Some(index) = text.lines().position(may_hold_an_item) {
            let line = index + 1;
            let what = format!(
                "holds at line {line} of `src/lib.rs` something other than a blank line, a `//` \
                 comment or a one-line `#![...]` of letters, digits, spaces and `_:,()`"
            );
            found.push(refused(member, &what));
        }
        Ok(found)
    }

    /// Decided without a parser, and strict: a line that only looks like an item is refused too.
    fn may_hold_an_item(line: &str) -> bool {
        // These characters open no string and no comment and close no bracket, so the attribute
        // ends where the line does: not before, and not on a later line.
        let plain = |c: char| c.is_ascii_alphanumeric() || "_:,() ".contains(c);
        let attribute = line.strip_prefix("#![").and_then(|a| a.strip_suffix(']'));
        let whole = attribute.is_some_and(|inner| inner.chars().all(plain));
        !(line.is_empty() || line.starts_with("//") || whole)
    }

    fn refused(member: &Member, what: &str) -> String {
        let name = member.name;
        format!("`{name}` {what}, which M0 does not allow (27 §3, T-G-011)")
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
        files: BTreeMap<PathBuf, String>,
    }

    impl Sample {
        /// The members of the table, each an empty library that depends on nothing.
        fn new() -> Self {
            let metadata =
                json!({ "packages": [], "workspace_members": [], "resolve": { "nodes": [] } });
            let files = BTreeMap::new();
            let mut sample = Self { metadata, files };
            for (name, _) in CRATE_TABLE {
                sample.add_member(name);
            }
            sample
        }

        fn add_member(&mut self, name: &str) {
            self.add_package(name, Value::Null);
            self.list("/workspace_members").push(json!(id(name)));
            self.write(name, "Cargo.toml", "[lints]\nworkspace = true\n");
            self.write(name, "src/lib.rs", "//! Text.\n\n#![forbid(unsafe_code)]\n");
        }

        fn add_package(&mut self, name: &str, source: Value) {
            self.list("/packages").push(json!({
                "id": id(name),
                "name": name,
                "source": source,
                "manifest_path": format!("w/{name}/Cargo.toml"),
                "dependencies": [],
                "targets": [{ "kind": ["lib"], "src_path": format!("w/{name}/src/lib.rs") }],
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
            violations(self.metadata.to_string().as_bytes(), &|path| {
                let text = self.files.get(path).cloned();
                text.ok_or_else(|| io::ErrorKind::NotFound.into())
            })
        }

        fn violations(&self) -> Vec<String> {
            self.result().unwrap()
        }
    }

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

    #[test]
    fn t_g_011_no_engine_crate_reaches_a_network_library() {
        const ENGINE_CRATES: [&str; 8] = [
            "core", "market", "trading", "adapters", "storage", "research", "api", "runtime",
        ];
        for library in ["ibapi", "reqwest", "tokio-tungstenite", "lettre", "tokio"] {
            for name in ENGINE_CRATES {
                let mut sample = Sample::new();
                sample.add_package(library, json!(CRATES_IO));
                sample.depend(name, library);
                let named = names_a_library(name, library).filter(|_| library != "tokio");
                let reached = format!("`{name}` reaches `{library}`, which M0 does not allow");
                let mut expected = Vec::from_iter(named);
                expected.push(reached + " (27 §3, T-G-011)");
                assert_eq!(sample.violations(), expected);
            }
        }
        let mut sample = Sample::new();
        sample.add_package("tokio", json!(CRATES_IO));
        sample.depend("xtask", "tokio");
        assert_eq!(sample.result(), Ok(vec![]));
    }

    #[test]
    fn t_g_011_a_network_library_is_found_through_other_crates() {
        let mut sample = Sample::new();
        for name in ["pool", "tokio"] {
            sample.add_package(name, json!(CRATES_IO));
        }
        sample.depend("storage", "pool");
        sample.depend("pool", "tokio");
        sample.depend("tokio", "pool");
        assert_eq!(
            sample.violations(),
            ["`storage` reaches `tokio`, which M0 does not allow (27 §3, T-G-011)"]
        );
    }

    #[test]
    fn t_g_011_an_item_in_a_crate_that_stays_empty_is_refused() {
        // One character each: a quote or a comment runs on, so that a later line may close it and
        // hold an item.
        let refused = |c: &char| c.is_ascii_punctuation() && !"_:,()".contains(*c);
        let attributes = ('!'..='~').filter(refused).map(|c| format!("#![a{c}]"));
        let lines = [
            "pub mod quotes;",
            "/* a block comment */",
            "#![allow(",
            "#![allow(dead_code)] mod quotes; //]",
            "#[cfg(test)]",
        ];
        for line in lines.map(str::to_owned).into_iter().chain(attributes) {
            for name in ["market", "trading", "adapters", "research"] {
                let mut sample = Sample::new();
                sample.write(name, "src/lib.rs", &format!("//! Text.\n\n{line}\n"));
                let expected = format!(
                    "`{name}` holds at line 3 of `src/lib.rs` something other than a blank line, \
                     a `//` comment or a one-line `#![...]` of letters, digits, spaces and \
                     `_:,()`, which M0 does not allow (27 §3, T-G-011)"
                );
                assert_eq!(sample.violations(), [expected], "{line}");
            }
        }
        let mut sample = Sample::new();
        sample.write("storage", "src/lib.rs", "pub mod journal;\n");
        assert_eq!(sample.result(), Ok(vec![]));
    }

    #[test]
    fn t_g_011_a_crate_that_stays_empty_has_only_its_library() {
        let other = "`market` has the target `w/market/build.rs`, which M0 does not allow \
                     (27 §3, T-G-011)";
        let no_library = "`market` has no library `src/lib.rs` for the M0 gate to read \
                          (27 §3, T-G-011)";
        let build = json!({ "kind": ["custom-build"], "src_path": "w/market/build.rs" });

        let mut sample = Sample::new();
        sample.list("/packages/1/targets").push(build.clone());
        assert_eq!(sample.violations(), [other]);

        sample.metadata["packages"][1]["targets"] = json!([build]);
        assert_eq!(sample.violations(), [other, no_library]);

        let moved = json!({ "kind": ["lib"], "src_path": "w/market/src/other.rs" });
        sample.metadata["packages"][1]["targets"] = json!([moved]);
        let other = other.replace("build.rs", "src/other.rs");
        assert_eq!(sample.violations(), [other.as_str(), no_library]);
    }

    #[test]
    fn metadata_that_cannot_be_read_is_never_taken_as_empty() {
        for text in ["", "{}", "[]"] {
            assert!(violations(text.as_bytes(), &|_| Ok(String::new())).is_err());
        }
        for (parent, key) in [
            ("", "packages"),
            ("", "workspace_members"),
            ("", "resolve"),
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

    #[test]
    fn t_g_011_targets_that_cannot_be_read_are_never_taken_as_empty() {
        assert_field_is_needed("/packages/1", "targets");
        assert_field_is_needed("/packages/1/targets/0", "kind");
        assert_field_is_needed("/packages/1/targets/0", "src_path");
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
}
