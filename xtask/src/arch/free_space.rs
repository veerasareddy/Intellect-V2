//! The crate that measures the free disk space (02, ADR-0058): only `storage` names it, without its
//! default features, any feature or another name, and only its module `disk` uses it, there only
//! for `available_space`. A line of a comment does not count, a line of code that names it does.
use super::durable_command::{outside_tests, sources};
use super::{Member, Workspace, field, json, read_text};
use serde_json::Value;
use std::fs;
use std::path::Path;
// In parts, so that this file does not name it.
const LIBRARY: &str = concat!("fs", "4");
const CALL: &str = concat!("fs", "4::available_space");
const MEMBER: &str = "storage";
const MODULE: &str = "src/disk.rs";
pub fn violations(metadata: &[u8]) -> Result<Vec<String>, String> {
    let metadata = json(metadata)?;
    let mut found = Vec::new();
    for member in Workspace::from_metadata(&metadata)?.members {
        found.extend(declared(&member)?);
        found.extend(used(&member)?);
    }
    Ok(found)
}
fn declared(member: &Member) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for dependency in field(member.package, "dependencies", Value::as_array)? {
        if field(dependency, "name", Value::as_str)? != LIBRARY {
            continue;
        }
        let defaults = field(dependency, "uses_default_features", Value::as_bool)?;
        let features = field(dependency, "features", Value::as_array)?;
        let renamed = dependency.get("rename").is_some_and(|it| !it.is_null());
        let name = member.name;
        if name != MEMBER {
            found.push(format!(
                "`{name}` names `{LIBRARY}`, which only `{MEMBER}` may (02, ADR-0058)"
            ));
        } else if defaults || !features.is_empty() || renamed {
            found.push(format!(
                "`{name}` takes `{LIBRARY}` with a feature or another name, and it may only without \
                 its default features (02, ADR-0058)"
            ));
        }
    }
    Ok(found)
}
fn used(member: &Member) -> Result<Vec<String>, String> {
    let folder = member.manifest.with_file_name("");
    let files = sources(&folder)
        .map_err(|error| format!("{} could not be read: {error}", folder.display()))?;
    let mut found = Vec::new();
    for path in files {
        let text = read_text(&path, &|path| fs::read_to_string(path))?;
        let file = path.strip_prefix(&folder).unwrap_or(&path);
        let is_own = member.name == MEMBER && file == Path::new(MODULE);
        let code = outside_tests(&text).into_iter();
        let code = code.filter(|line| !line.trim_start().starts_with("//"));
        for line in code.filter(|line| line.contains(LIBRARY)) {
            let is_the_call = line.matches(LIBRARY).count() == line.matches(CALL).count();
            if !is_own || !is_the_call {
                let (member, file) = (member.name, file.display());
                found.push(format!(
                    "`{member}` uses `{LIBRARY}` in `{file}`, and only `{CALL}` in \
                     `{MEMBER}/{MODULE}` may (02, ADR-0058): {}",
                    line.trim()
                ));
            }
        }
    }
    Ok(found)
}
