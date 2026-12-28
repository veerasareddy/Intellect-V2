//! What is stored, and what this build makes of it (18, A new build and the stored values).
//!
//! It only reads. The start makes one version of the differences, and an update tries it first.

#[cfg(test)]
mod tests;

use super::check::is_fact;
use super::latest::{Latest, condition};
use super::raises::reauth_for;
use super::{StartError, Values, hex};
use api::ops::config::{self, ConfigWaitingItem};
use api::read::config::{ConfigReadError, body, earlier_setting_of_text, setting, setting_of_text};
use intellect_core::config::{
    Activation, Defined, Entry, Field, MANIFEST, RENAMED, SettingValue, Settings, fields,
};
use intellect_core::event::{ConfigChange, ConfigVersionApplied, WaitsFor};
use intellect_core::id::ConfigVersion;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fmt;
use storage::read::{Reader, WaitingRow};

/// What a build knows of the settings.
#[derive(Clone, Copy)]
pub(super) struct Build {
    pub manifest: &'static [Entry],
    /// The old id and the new one, for each time that a record renamed a setting.
    pub renamed: &'static [(&'static str, &'static str)],
    /// The value for a stored one that is outside narrower bounds, as a body writes it. The record
    /// that narrowed them names it, and it raises no exposure.
    pub narrowed: &'static [(&'static str, &'static str)],
}

/// No record has narrowed the bounds of a setting yet.
pub(super) const THIS_BUILD: Build = Build {
    manifest: MANIFEST,
    renamed: RENAMED,
    narrowed: &[],
};

/// The latest version as this build has it. With changes it is the next one, which is not stored
/// yet.
pub(super) struct Stored {
    pub latest: Latest,
    /// One line for each difference, in the order of the ids. None: the version fits as it is.
    pub changes: Vec<ConfigChange>,
}

/// Why a stored value is not taken as it is. A change line has it as its reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Difference<'a> {
    NewField,
    Renamed { old_id: &'a str },
    FieldGone,
    NewLimits,
    ShippedFact,
}

/// Stands before the old id. No other place of the code looks into the text of a reason.
const RENAMED_FROM: &str = "RENAMED ";

impl fmt::Display for Difference<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NewField => f.write_str("NEW_FIELD"),
            Self::Renamed { old_id } => write!(f, "{RENAMED_FROM}{old_id}"),
            Self::FieldGone => f.write_str("FIELD_GONE"),
            Self::NewLimits => f.write_str("NEW_LIMITS"),
            Self::ShippedFact => f.write_str("SHIPPED_FACT"),
        }
    }
}

/// The old id, when the line renames a setting.
fn old_id(change: &ConfigChange) -> Option<&str> {
    change.reason.as_deref()?.strip_prefix(RENAMED_FROM)
}

/// The latest version of the tables, `None` when there is no version.
pub(super) fn stored(reader: &mut Reader, build: &Build) -> Result<Option<Stored>, StartError> {
    let stored = reader.configuration().map_err(StartError::NotRead)?;
    let newest = |stored: &storage::read::Configuration| {
        ConfigVersion::of(stored.version, stored.body.as_bytes())
    };
    let tables = stored.as_ref().map(newest);
    let journal = reader.journaled_version().map_err(StartError::NotRead)?;
    // Without this an earlier version or the defaults would silently replace the owner's values.
    if tables != journal {
        let [tables, journal] = [tables, journal].map(|newest| newest.map(|one| one.number));
        return Err(StartError::NotThatOfTheJournal { tables, journal });
    }
    let Some((stored, newest)) = stored.zip(tables) else {
        return Ok(None);
    };
    let version = stored.version;
    if reader.stored_hash(version).map_err(StartError::NotRead)? != hex(&newest.hash) {
        return Err(StartError::OtherHash { version });
    }
    let not_fitting = |error| StartError::NotFitting { version, error };
    let latest = body(version, &stored.body).map_err(not_fitting)?;
    let fields = fields(build.manifest, &Defined::default());
    let earlier = if fields.iter().all(|field| latest.contains_key(&field.id)) {
        Vec::new()
    } else {
        reader.journaled_versions().map_err(StartError::NotRead)?
    };
    let stored = InTables {
        version,
        body: latest,
        waiting: stored.waiting,
    };
    let brought = bring_over(build, &fields, stored, &earlier);
    brought.map(Some).map_err(not_fitting)
}

/// The settings of one version of the journal as this build reads them: an open trade exits by those
/// that it was entered with (13 §4). `versions` are all of the journal, the oldest first. `None`:
/// this build cannot read it.
pub(crate) fn settings_of(number: u64, versions: &[ConfigVersionApplied]) -> Option<Settings> {
    let at = versions.iter().position(|it| it.number == number)?;
    let (earlier, _) = versions.split_at_checked(at.checked_add(1)?)?;
    let stored = InTables {
        version: number,
        body: body(number, &earlier.last()?.body).ok()?,
        waiting: Vec::new(),
    };
    let fields = fields(THIS_BUILD.manifest, &Defined::default());
    let read = bring_over(&THIS_BUILD, &fields, stored, earlier).ok()?;
    Settings::of(&read.latest.in_force())
}

/// The latest version as the tables hold it.
struct InTables {
    version: u64,
    body: Map<String, Value>,
    waiting: Vec<WaitingRow>,
}

/// The version as this build has it, and a line for each difference. `versions` are all of the
/// journal, the oldest first; only a field that the body lacks needs them.
fn bring_over(
    build: &Build,
    fields: &[Field<'_>],
    stored: InTables,
    versions: &[ConfigVersionApplied],
) -> Result<Stored, ConfigReadError> {
    let mut history = Vec::new();
    for version in versions {
        let body = api::read::config::body(version.number, &version.body)?;
        history.push((body, version.changes.as_slice()));
    }
    let InTables {
        version,
        mut body,
        waiting,
    } = stored;
    let mut rows = rows_that_fit(version, &body, waiting)?;
    let mut brought = Stored {
        latest: Latest {
            number: version,
            values: Values::new(),
            waiting: BTreeMap::new(),
        },
        changes: Vec::new(),
    };
    let mut named = Vec::new();
    for field in fields {
        let id = field.id.as_str();
        let ids = ids_of(build, id);
        let old_id = ids.iter().copied().find(|old| body.contains_key(*old));
        let (stored, difference, row) = if let Some(stored) = body.remove(id) {
            (Some(stored), None, rows.remove(id))
        } else if let Some(old_id) = old_id {
            let renamed = Some(Difference::Renamed { old_id });
            (body.remove(old_id), renamed, rows.remove(old_id))
        } else {
            (None, Some(Difference::NewField), None)
        };
        let last = || last_of(&history, &ids);
        let (value, other) = if is_fact(id) {
            // It is right in this build alone, whatever an earlier one has stored.
            let shipped = json!(field.default);
            let is_other = stored.as_ref().is_some_and(|stored| *stored != shipped);
            let other = is_other.then_some(Difference::ShippedFact);
            (field.default.clone(), other)
        } else {
            match stored.as_ref().or_else(last) {
                Some(stored) => {
                    let (value, outside) = fitting(build, field, stored)?;
                    let limits = outside.as_ref().map(|_| Difference::NewLimits);
                    named.extend(outside.map(|outside| (field, stored.to_string(), outside)));
                    (value, limits)
                }
                None => (field.default.clone(), None),
            }
        };
        let stands = Stands { field, stored, row };
        brought.add(stands, value, difference.or(other))?;
    }
    // A record that names a value which raises a risk limit has named none (18).
    for (field, stored, outside) in named {
        let after = &brought.latest.values;
        let old = earlier_setting_of_text(field, &stored)?;
        let new = after.get(&field.id).unwrap_or(&field.default);
        if reauth_for(field.entry, [&old, new], [after, after]).is_some() {
            return Err(outside);
        }
    }
    for (id, stored) in body {
        let was_waiting = rows.contains_key(&id);
        let gone = line(
            &id,
            [stored.to_string(), String::new()],
            Difference::FieldGone,
        );
        brought.changes.push(ConfigChange {
            old_was_waiting: was_waiting,
            ..gone
        });
    }
    if !brought.changes.is_empty() {
        brought.latest.number = version + 1;
        brought.changes.sort_by(|a, b| a.field.cmp(&b.field));
    }
    Ok(brought)
}

/// What the tables hold of a field, under the id that it had there.
struct Stands<'f> {
    field: &'f Field<'f>,
    /// `None` when the latest version does not have it.
    stored: Option<Value>,
    row: Option<(WaitingRow, config::WaitsFor)>,
}

impl Stored {
    /// Gives the field its value of this build, and with a difference the line for it. What was in
    /// force stays in force until the moment of its class; only a value that differs from it waits.
    fn add(
        &mut self,
        stands: Stands<'_>,
        value: SettingValue,
        difference: Option<Difference<'_>>,
    ) -> Result<(), ConfigReadError> {
        let Stands { field, stored, row } = stands;
        let id = field.id.as_str();
        let stored = stored.map(|stored| stored.to_string());
        let in_force_text = row.as_ref().map(|(row, _)| row.in_force.clone());
        let in_force_text = in_force_text.or_else(|| stored.clone());
        let in_force = in_force_text.as_deref();
        let in_force = in_force.map(|text| earlier_setting_of_text(field, text));
        let in_force = in_force.transpose()?;
        let mut waits = row
            .as_ref()
            .map(|(row, waits_for)| (row.version, *waits_for));
        if let Some(difference) = difference {
            let is_in_force = in_force.as_ref().is_none_or(|in_force| *in_force == value);
            let waits_for = if is_in_force {
                WaitsFor::Nothing
            } else {
                waits_for(field.entry)
            };
            waits = condition(waits_for).map(|waits_for| (self.latest.number + 1, waits_for));
            let is_renamed = matches!(difference, Difference::Renamed { .. });
            let old = if is_renamed {
                in_force_text
            } else {
                stored.clone()
            };
            let new = json!(value).to_string();
            self.changes.push(ConfigChange {
                waits_for,
                old_was_waiting: row.is_some() && !is_renamed,
                ..line(id, [old.unwrap_or_default(), new], difference)
            });
        }
        if let (Some(Difference::Renamed { old_id }), Some(_)) = (difference, row) {
            // The row under the old id ends with a line of its own.
            let values = [stored.unwrap_or_default(), String::new()];
            self.changes.push(ConfigChange {
                old_was_waiting: true,
                ..line(old_id, values, Difference::FieldGone)
            });
        }
        if let Some((in_force, (version, waits_for))) = in_force.zip(waits) {
            let item = ConfigWaitingItem {
                field: id.to_owned(),
                in_force,
                value: value.clone(),
                version,
                waits_for,
            };
            self.latest.waiting.insert(id.to_owned(), item);
        }
        self.latest.values.insert(id.to_owned(), value);
        Ok(())
    }
}

/// The rows of `config_effective` by their fields, each with what its value waits for. The waiting
/// value of a row is that of the latest version, or the tables contradict each other.
fn rows_that_fit(
    version: u64,
    body: &Map<String, Value>,
    waiting: Vec<WaitingRow>,
) -> Result<BTreeMap<String, (WaitingRow, config::WaitsFor)>, ConfigReadError> {
    let rows = waiting.into_iter().map(|row| {
        let waits_for = api::read::config::waits_for(&row, version)?;
        let field = row.field.clone();
        let latest = body.get(&field).map(Value::to_string);
        if latest.as_ref() != Some(&row.waiting) {
            return Err(ConfigReadError::WaitingValue { version, field });
        }
        Ok((field, (row, waits_for)))
    });
    rows.collect()
}

/// The id of a setting and every one that it had before: the owner may have left out any number of
/// the builds that renamed it. The generator refuses a circle.
fn ids_of<'a>(build: &Build, id: &'a str) -> Vec<&'a str> {
    let mut ids = vec![id];
    for _ in build.renamed {
        let mut lines = build.renamed.iter();
        ids.extend(
            lines
                .find(|(_, new)| ids.last() == Some(new))
                .map(|(old, _)| *old),
        );
    }
    ids
}

/// The value that the last version with one of these ids has. When a later version has renamed the
/// setting, the value is the one under the new id.
fn last_of<'h>(
    history: &'h [(Map<String, Value>, &[ConfigChange])],
    ids: &[&str],
) -> Option<&'h Value> {
    let of_a_version = |body: &'h Map<String, Value>| {
        let mut ids = ids.iter();
        ids.find_map(|id| body.get(*id).map(|value| (*id, value)))
    };
    let mut newest_first = history.iter().enumerate().rev();
    let (at, (id, value)) =
        newest_first.find_map(|(at, (body, _))| Some((at, of_a_version(body)?)))?;
    let later = history.get(at + 1..)?;
    let mut lines = later.iter().flat_map(|(_, changes)| changes.iter());
    match lines.find(|line| old_id(line) == Some(id)) {
        Some(line) => last_of(later, &[&line.field]),
        None => Some(value),
    }
}

/// The stored value, or the one that a record names when it is outside the bounds of this build:
/// then with the error of the stored one. Any other one that does not fit is an error.
fn fitting(
    build: &Build,
    field: &Field<'_>,
    stored: &Value,
) -> Result<(SettingValue, Option<ConfigReadError>), ConfigReadError> {
    match setting(field, stored) {
        Err(outside @ ConfigReadError::OutOfBounds { .. }) => {
            match build.narrowed.iter().find(|(id, _)| *id == field.id) {
                Some((_, named)) => Ok((setting_of_text(field, named)?, Some(outside))),
                None => Err(outside),
            }
        }
        fits => Ok((fits?, None)),
    }
}

/// What an applied value of the setting waits for (18 §Activation).
pub(super) fn waits_for(entry: &Entry) -> WaitsFor {
    match entry.activation {
        Activation::Hot | Activation::NextTrade => WaitsFor::Nothing,
        Activation::NextFlat => WaitsFor::NextFlat,
        Activation::Restart => WaitsFor::Restart,
    }
}

/// The line of a field whose value does not wait and did not. The text of a value is empty where
/// there was no such setting, or is none any more.
fn line(id: &str, [old, new]: [String; 2], difference: Difference<'_>) -> ConfigChange {
    ConfigChange {
        field: id.to_owned(),
        old,
        new,
        reason: Some(difference.to_string()),
        waits_for: WaitsFor::Nothing,
        old_was_waiting: false,
    }
}
