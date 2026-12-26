//! The one file of an export and an import (REQ-CFG-007).
//!
//! It is a JSON object: what it is, the build that made it, the values of the latest version, the
//! scanners and strategies that are in force and the SHA-256 of all the rest in its canonical form,
//! which is compact JSON with the keys in ascending order. Only that form is read. Somebody can make
//! a file with a checksum that fits, so an import trusts nothing in it.

#[cfg(test)]
mod tests;

use super::check::is_fact;
use super::{Edits, Values, hex};
use crate::definitions::Carried;
use api::ops::config;
use api::types::studio::DefinitionBody;
use intellect_core::config::MODE_FIELDS;
use intellect_core::event::DefinitionId;
use intellect_core::id::PayloadHash;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::fmt;

const FORMAT: &str = "intellect-settings";
const FORMAT_VERSION: u64 = 1;
const CHECKSUM: &str = "sha256";

/// Far above any that this build writes.
const MAX_BYTES: usize = 1024 * 1024;

/// All of it but the checksum.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bundle {
    format: String,
    format_version: u64,
    /// The version of the app that made it.
    build: String,
    values: Edits,
    scanners_and_strategies: Vec<Written>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    id: String,
    body: DefinitionBody,
}

/// Writes these values, and these scanners and strategies. The state of the ModeController and the
/// facts of the instruments are no settings of the owner. A secret is never one, because it is in
/// the keychain only.
pub(super) fn write(values: &Values, carried: Vec<Carried>, build: &str) -> String {
    let is_carried = |id: &str| !MODE_FIELDS.contains(&id) && !is_fact(id);
    let values = values.iter().filter(|(id, _)| is_carried(id));
    let values = values.map(|(id, value)| (id.clone(), config::SettingValue::from(value)));
    let mut bundle = json!(Bundle {
        format: FORMAT.to_owned(),
        format_version: FORMAT_VERSION,
        build: build.to_owned(),
        values: values.collect(),
        scanners_and_strategies: carried.into_iter().map(Written::from).collect(),
    });
    let sum = checksum(&bundle);
    if let Some(bundle) = bundle.as_object_mut() {
        bundle.insert(CHECKSUM.to_owned(), sum.into());
    }
    bundle.to_string()
}

fn checksum(rest: &Value) -> String {
    hex(PayloadHash::of(rest.to_string().as_bytes()).as_bytes())
}

/// The scanners and strategies as a bundle writes them, for the name of a draft.
pub(super) fn written(carried: &[Carried]) -> String {
    let written = carried.iter().cloned().map(Written::from);
    json!(written.collect::<Vec<_>>()).to_string()
}

impl From<Carried> for Written {
    fn from(Carried { id, body }: Carried) -> Self {
        let id = id.to_string();
        Self { id, body }
    }
}

impl Written {
    /// `None`: this is no id of what the body says it is.
    fn read(self) -> Option<Carried> {
        let id = match &self.body {
            DefinitionBody::Scanner(_) => DefinitionId::Scanner(self.id.parse().ok()?),
            DefinitionBody::Strategy(_) => DefinitionId::Strategy(self.id.parse().ok()?),
        };
        let body = self.body;
        Some(Carried { id, body })
    }
}

/// The values of a bundle, and its scanners and strategies. Nothing of them is checked yet but that
/// each has an id of its own.
pub(super) fn read(text: &str) -> Result<(Edits, Vec<Carried>), BundleError> {
    if text.len() > MAX_BYTES {
        return Err(BundleError::TooLarge(text.len()));
    }
    // An editor can put a byte order mark before it. That is a change like any other.
    let content = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut bundle: Map<String, Value> =
        serde_json::from_str(content).map_err(BundleError::NotAnObject)?;
    if bundle.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(BundleError::OtherFile);
    }
    // Before the form and the checksum, which belong to the format: a later one can have others.
    match bundle.get("format_version").and_then(Value::as_u64) {
        Some(FORMAT_VERSION) => {}
        Some(version) if version > FORMAT_VERSION => return Err(BundleError::Newer(version)),
        _ => return Err(BundleError::OtherFile),
    }
    // The checksum says nothing of a field that stands there twice, because only one of them is
    // read. The form does.
    let canonical = json!(bundle).to_string();
    let written = bundle.remove(CHECKSUM);
    let rest = Value::from(bundle);
    if canonical != text.strip_suffix('\n').unwrap_or(text)
        || written != Some(checksum(&rest).into())
    {
        return Err(BundleError::Changed);
    }
    let bundle: Bundle = serde_json::from_value(rest).map_err(BundleError::Shape)?;
    let mut seen = BTreeSet::new();
    let mut carried = Vec::new();
    for written in bundle.scanners_and_strategies {
        let id = written.id.clone();
        let read = written.read().filter(|_| seen.insert(id.clone()));
        carried.push(read.ok_or(BundleError::Id(id))?);
    }
    Ok((bundle.values, carried))
}

/// Why nothing of a bundle was read. Its text can repeat a part of the file, so it can be as long.
#[derive(Debug)]
pub(super) enum BundleError {
    /// These are its bytes.
    TooLarge(usize),
    NotAnObject(serde_json::Error),
    OtherFile,
    /// A later build made it. This is the number of its format.
    Newer(u64),
    /// It does not have the canonical form or its checksum. A line end after it is no change.
    Changed,
    Shape(serde_json::Error),
    /// A scanner or a strategy has it, and it is none or stands there twice.
    Id(String),
}

impl fmt::Display for BundleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge(bytes) => {
                write!(
                    f,
                    "the file has {bytes} bytes, and no more than {MAX_BYTES} are read"
                )
            }
            Self::NotAnObject(error) => write!(f, "the file is no JSON object: {error}"),
            Self::OtherFile => f.write_str("the file is no settings export of Intellect"),
            Self::Newer(version) => write!(
                f,
                "a newer Intellect made the file: its format is {version}, and this one reads \
                 {FORMAT_VERSION}"
            ),
            Self::Changed => f.write_str(
                "the file was changed after Intellect wrote it. Use the one that was exported, or \
                 export again",
            ),
            Self::Shape(error) => write!(f, "the file does not have the right parts: {error}"),
            Self::Id(id) => write!(
                f,
                "the file has a scanner or a strategy with the id {id:?}, which is no such id or \
                 stands there twice"
            ),
        }
    }
}

impl std::error::Error for BundleError {}
