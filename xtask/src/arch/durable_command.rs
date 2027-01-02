//! Only the trading core makes a `DurableCommand`, and tests do (06 L15). The type lies in `core`,
//! where Rust cannot reserve its constructor for one other crate. So nothing else has its name, and
//! the name is looked for in every source file: it stands there whatever the type is called.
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
            let trading_core = member.name == "runtime" && module.starts_with("src/trading_core");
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
