//! The notices of the packages that are linked into the app, made anew for every release. They ship
//! inside the installer.

use crate::arch::{entry, field, texts};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The notices of the standard library, which the Rust toolchain brings, under this name.
pub const LIBRARY: &str = "RUST-STANDARD-LIBRARY-NOTICES.html";

/// Every file of licence terms begins its name with one of these, in capitals or not.
const TERMS: [&str; 6] = [
    "LICENSE",
    "LICENCE",
    "UNLICENSE",
    "COPYING",
    "COPYRIGHT",
    "NOTICE",
];

struct Package<'a> {
    name: &'a str,
    version: &'a str,
    licence: Option<&'a str>,
    authors: Vec<&'a str>,
    /// Where the source of exactly this version is.
    source: String,
    folder: PathBuf,
}

/// The text of the file, from `cargo metadata` and the lock file of the UI, whose folder is `ui`.
/// A package that gives neither a licence id nor a licence text is an error.
pub fn text(metadata: &Value, lock: &Value, ui: &Path) -> Result<String, String> {
    let mut list = String::new();
    let mut numbers = BTreeMap::new();
    let mut texts = Vec::new();
    for package in crates(metadata)?.into_iter().chain(npm(lock, ui)?) {
        let named = format!("{} {}", package.name, package.version);
        let terms = terms(&package.folder)
            .map_err(|error| format!("the licence of {named} could not be read: {error}"))?;
        if terms.is_empty() && package.licence.is_none() {
            return Err(format!(
                "{named} names no licence and holds no licence text"
            ));
        }
        let mut found = Vec::new();
        for text in terms {
            let number = *numbers.entry(text.clone()).or_insert_with(|| {
                texts.push(text);
                texts.len()
            });
            found.push(number.to_string());
        }
        let found = if found.is_empty() {
            let authors = package.authors.join(", ");
            format!("the package holds none; its authors are {authors}")
        } else {
            found.join(", ")
        };
        let licence = package.licence.unwrap_or("as in its text");
        let source = package.source;
        list += &format!(
            "\n{named}\n    licence: {licence}\n    source: {source}\n    text: {found}\n"
        );
    }
    let mut file = format!(
        "NOTICES OF THIRD PARTIES\n\n\
         Intellect V2 contains the packages below. The list is the same on macOS, Windows and Linux,\n\
         so it can name a package that only the app of another system contains. The notices of the\n\
         Rust standard library are in the file {LIBRARY} beside this one.\n\n{list}\n"
    );
    for (number, text) in (1..).zip(&texts) {
        let _ = write!(file, "\n======== text {number} ========\n\n{text}\n");
    }
    Ok(file)
}

/// Every crate that `desktop` links on some system. What only builds or tests it is not in the app.
fn crates(metadata: &Value) -> Result<Vec<Package<'_>>, String> {
    let mut packages = BTreeMap::new();
    for package in field(metadata, "packages", Value::as_array)? {
        packages.insert(field(package, "id", Value::as_str)?, package);
    }
    let mut graph = BTreeMap::new();
    let resolve = field(metadata, "resolve", Some)?;
    for node in field(resolve, "nodes", Value::as_array)? {
        let id = field(node, "id", Value::as_str)?;
        graph.insert(id, field(node, "deps", Value::as_array)?);
    }
    let app = packages
        .iter()
        .find(|(_, package)| package.get("name").is_some_and(|name| name == "desktop"));
    let (app, _) = app.ok_or("`cargo metadata` names no package `desktop`")?;
    let (mut linked, mut open) = (BTreeSet::from([*app]), vec![*app]);
    while let Some(id) = open.pop() {
        for dependency in *entry(&graph, id)? {
            let kinds = field(dependency, "dep_kinds", Value::as_array)?;
            let links = |kind: &Value| kind.get("kind").is_some_and(Value::is_null);
            let id = field(dependency, "pkg", Value::as_str)?;
            if kinds.iter().any(links) && linked.insert(id) {
                open.push(id);
            }
        }
    }
    let mut found = Vec::new();
    for id in linked {
        let package = *entry(&packages, id)?;
        // A crate of the workspace has no source.
        if field(package, "source", Some)?.is_null() {
            continue;
        }
        let name = field(package, "name", Value::as_str)?;
        let version = field(package, "version", Value::as_str)?;
        let mut folder = PathBuf::from(field(package, "manifest_path", Value::as_str)?);
        folder.pop();
        found.push(Package {
            name,
            version,
            licence: package.get("license").and_then(Value::as_str),
            authors: field(package, "authors", texts)?,
            source: format!("https://crates.io/crates/{name}/{version}"),
            folder,
        });
    }
    Ok(found)
}

/// Every package of the UI that is no tool of its development.
fn npm<'a>(lock: &'a Value, ui: &Path) -> Result<Vec<Package<'a>>, String> {
    let packages = lock.get("packages").and_then(Value::as_object);
    let mut found = Vec::new();
    for (path, package) in packages.ok_or("package-lock.json lists no packages")? {
        // The UI itself is under the empty path.
        let Some((_, name)) = path.rsplit_once("node_modules/") else {
            continue;
        };
        if package.get("dev").is_some_and(|dev| *dev == true) {
            continue;
        }
        let version = package.get("version").and_then(Value::as_str);
        let version = version.ok_or_else(|| format!("package-lock.json: no version of {name}"))?;
        found.push(Package {
            name,
            version,
            licence: package.get("license").and_then(Value::as_str),
            authors: vec!["not named in package-lock.json"],
            source: format!("https://www.npmjs.com/package/{name}/v/{version}"),
            folder: ui.join(path),
        });
    }
    Ok(found)
}

/// The licence terms in the folder of a package, in the order of their file names.
fn terms(folder: &Path) -> io::Result<Vec<String>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_uppercase();
        if TERMS.iter().any(|terms| name.starts_with(terms)) && entry.path().is_file() {
            files.push(entry.path());
        }
    }
    files.sort();
    let read = |file: &PathBuf| Ok(String::from_utf8_lossy(&fs::read(file)?).into_owned());
    files.iter().map(read).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Temp;
    use serde_json::json;
    use std::fs;

    /// `desktop` links `linked` through a crate of the workspace, and `bare` through `linked`. The
    /// other two only build and test it.
    fn metadata(temp: &Temp) -> Value {
        let registry = "registry+https://github.com/rust-lang/crates.io-index";
        let package = |name: &str, source: Value, license: Value| {
            let manifest = temp.0.join(name).join("Cargo.toml");
            json!({
                "id": format!("id of {name}"), "name": name, "version": "1.2.3", "source": source,
                "license": license, "authors": ["Ann", "Bob"], "manifest_path": manifest,
            })
        };
        let node = |name: &str, deps: &[(&str, Value)]| {
            let deps = deps
                .iter()
                .map(|(to, kinds)| json!({ "pkg": format!("id of {to}"), "dep_kinds": kinds }));
            json!({ "id": format!("id of {name}"), "deps": deps.collect::<Vec<_>>() })
        };
        let linked = json!([{ "kind": null }]);
        let both = json!([{ "kind": "build" }, { "kind": null }]);
        json!({
            "packages": [
                package("desktop", Value::Null, Value::Null),
                package("runtime", Value::Null, Value::Null),
                package("linked", registry.into(), "MIT".into()),
                package("bare", registry.into(), "MPL-2.0".into()),
                package("builds", registry.into(), "MIT".into()),
                package("tests", registry.into(), "MIT".into()),
            ],
            "resolve": { "nodes": [
                node("desktop", &[
                    ("runtime", linked.clone()),
                    ("builds", json!([{ "kind": "build" }])),
                    ("tests", json!([{ "kind": "dev" }])),
                ]),
                node("runtime", &[("linked", both)]),
                node("linked", &[("bare", linked.clone()), ("runtime", linked)]),
                node("bare", &[]),
                node("builds", &[]),
                node("tests", &[]),
            ] },
        })
    }

    fn lock() -> Value {
        json!({ "packages": {
            "": { "version": "2.0.0" },
            "node_modules/@scope/shown": { "version": "4.5.6", "license": "OFL-1.1" },
            "node_modules/linter": { "version": "7.0.0", "license": "MIT", "dev": true },
            "node_modules/linter/node_modules/inner": { "version": "0.1.0", "license": "ISC" },
        } })
    }

    fn packages() -> Temp {
        let temp = Temp::new("notices");
        for (file, text) in [
            ("linked/LICENSE-MIT", "the text of MIT"),
            ("linked/copyright.txt", "Copyright Ann"),
            ("linked/README.md", "no notice"),
            ("linked/src/LICENSE", "too deep"),
            ("bare/Cargo.toml", ""),
            ("builds/LICENSE", "of a build tool"),
            ("ui/node_modules/@scope/shown/LICENCE.md", "the text of MIT"),
            (
                "ui/node_modules/linter/node_modules/inner/NOTICE",
                "of inner",
            ),
        ] {
            let path = temp.0.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        // A folder is no text.
        fs::create_dir(temp.0.join("linked/licenses")).unwrap();
        temp
    }

    #[test]
    fn every_linked_package_is_named_with_its_source_and_each_text_stands_once() {
        let temp = packages();
        let text = text(&metadata(&temp), &lock(), &temp.0.join("ui")).unwrap();
        let (_, listed) = text.split_once("\n\n\n").unwrap();
        assert_eq!(
            listed,
            "bare 1.2.3
    licence: MPL-2.0
    source: https://crates.io/crates/bare/1.2.3
    text: the package holds none; its authors are Ann, Bob

linked 1.2.3
    licence: MIT
    source: https://crates.io/crates/linked/1.2.3
    text: 1, 2

@scope/shown 4.5.6
    licence: OFL-1.1
    source: https://www.npmjs.com/package/@scope/shown/v/4.5.6
    text: 1

inner 0.1.0
    licence: ISC
    source: https://www.npmjs.com/package/inner/v/0.1.0
    text: 3


======== text 1 ========

the text of MIT

======== text 2 ========

Copyright Ann

======== text 3 ========

of inner
"
        );
    }

    #[test]
    fn a_text_is_found_under_every_name_that_packages_use() {
        let temp = Temp::new("terms");
        for name in [
            "COPYING",
            "COPYRIGHT.txt",
            "LICENCE",
            "License-MIT.md",
            "NOTICE",
            "UNLICENSE",
            "readme",
        ] {
            fs::write(temp.0.join(name), name).unwrap();
        }
        assert_eq!(
            terms(&temp.0).unwrap(),
            [
                "COPYING",
                "COPYRIGHT.txt",
                "LICENCE",
                "License-MIT.md",
                "NOTICE",
                "UNLICENSE"
            ]
        );
    }

    #[test]
    fn a_package_without_a_licence_id_needs_a_text_and_one_without_both_is_refused() {
        let temp = packages();
        let ui = temp.0.join("ui");
        let mut unnamed = metadata(&temp);
        unnamed["packages"][2]["license"] = Value::Null;
        let with_text = text(&unnamed, &lock(), &ui).unwrap();
        assert!(with_text.contains("linked 1.2.3\n    licence: as in its text\n"));

        unnamed["packages"][3]["license"] = Value::Null;
        let refused = text(&unnamed, &lock(), &ui).unwrap_err();
        assert!(refused.contains("bare 1.2.3 names no licence"), "{refused}");

        let mut lock = lock();
        lock["packages"]["node_modules/bare"] = json!({ "version": "1.0.0" });
        fs::create_dir(ui.join("node_modules/bare")).unwrap();
        let refused = text(&metadata(&temp), &lock, &ui).unwrap_err();
        assert!(refused.contains("bare 1.0.0 names no licence"), "{refused}");
    }

    #[test]
    fn what_cannot_be_read_is_an_error() {
        let temp = packages();
        let ui = temp.0.join("ui");
        // Not installed.
        let mut missing = lock();
        missing["packages"]["node_modules/gone"] = json!({ "version": "1.0.0", "license": "MIT" });
        let error = text(&metadata(&temp), &missing, &ui).unwrap_err();
        assert!(error.contains("gone"), "{error}");
        assert!(text(&metadata(&temp), &json!({}), &ui).is_err());

        for pointer in ["/resolve/nodes/1/deps", "/packages/3/version"] {
            let mut broken = metadata(&temp);
            *broken.pointer_mut(pointer).unwrap() = Value::Null;
            assert!(text(&broken, &lock(), &ui).is_err(), "{pointer}");
        }
        let mut no_app = metadata(&temp);
        no_app["packages"][0]["name"] = "other".into();
        assert!(text(&no_app, &lock(), &ui).is_err());
    }
}
