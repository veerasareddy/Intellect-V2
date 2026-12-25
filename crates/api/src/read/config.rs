//! `QUERY config.section`: one section of the configuration, as the tables hold it (19 §4, 10 §3a).

use crate::ops::config::{self, ConfigSection, ConfigWaitingItem};
use intellect_core::config::{ConfigError, Defined, Entry, Field, MANIFEST, SettingValue, fields};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fmt;
use storage::read::{Configuration, ReadError, Reader, WaitingRow};

/// The values in force of the section, its waiting items and the latest version of the whole
/// configuration.
///
/// No field of M0 has its value in force in the ModeController's state (18 §Activation).
pub fn section(reader: &mut Reader, section: &str) -> Result<ConfigSection, ConfigReadError> {
    let stored = reader.configuration().map_err(ConfigReadError::NotRead)?;
    answer(
        &stored.ok_or(ConfigReadError::NoVersion)?,
        MANIFEST,
        section,
    )
}

/// Reads everything that is stored, also what belongs to another section: a version is one whole.
///
/// The settings of a scanner or a strategy are in the versions of its definition (18 §Scanners).
pub fn answer(
    stored: &Configuration,
    manifest: &[Entry],
    section: &str,
) -> Result<ConfigSection, ConfigReadError> {
    if !manifest.iter().any(|entry| entry.section == section) {
        return Err(ConfigReadError::UnknownSection(section.to_owned()));
    }
    let fields = fields(manifest, &Defined::default());
    let version = stored.version;
    let body: Map<String, Value> = serde_json::from_str(&stored.body)
        .map_err(|error| ConfigReadError::BodyNotRead { version, error })?;
    // The map keeps one value of a repeated key and sorts the keys.
    let written = Value::from(body.clone()).to_string();
    if written != stored.body {
        return Err(ConfigReadError::BodyForm(version));
    }
    for id in body.keys() {
        declared(&fields, id)?;
    }
    let mut latest = BTreeMap::new();
    let mut values = BTreeMap::new();
    for field in &fields {
        let value = body
            .get(&field.id)
            .ok_or_else(|| ConfigReadError::NoValue {
                version,
                field: field.id.clone(),
            })?;
        let value = setting(field, value)?;
        if field.entry.section == section {
            values.insert(field.id.clone(), value.clone());
        }
        latest.insert(&field.id, value);
    }
    let mut waiting = Vec::new();
    for row in &stored.waiting {
        let declared = declared(&fields, &row.field)?;
        let (in_force, value, item) = waiting_item(declared, row)?;
        let field = declared.id.clone();
        if latest.get(&field) != Some(&value) {
            return Err(ConfigReadError::WaitingValue { version, field });
        }
        if row.version > version {
            return Err(ConfigReadError::WaitingVersion {
                field,
                version: row.version,
                latest: version,
            });
        }
        if declared.entry.section == section {
            values.insert(field, in_force);
            waiting.push(item);
        }
    }
    Ok(ConfigSection {
        version,
        values,
        waiting,
    })
}

fn declared<'f>(fields: &'f [Field<'f>], id: &str) -> Result<&'f Field<'f>, ConfigReadError> {
    let field = fields.iter().find(|field| field.id == id);
    field.ok_or_else(|| ConfigReadError::UnknownField(id.to_owned()))
}

/// The value in force of a row, its waiting value and its item.
fn waiting_item(
    field: &Field<'_>,
    row: &WaitingRow,
) -> Result<(SettingValue, SettingValue, ConfigWaitingItem), ConfigReadError> {
    let item = match row.waits_for.as_str() {
        "NEXT_FLAT" => ConfigWaitingItem::next_flat,
        "RESTART" => ConfigWaitingItem::restart,
        other => {
            return Err(ConfigReadError::UnknownWaitsFor {
                field: field.id.clone(),
                waits_for: other.to_owned(),
            });
        }
    };
    let read = |text: &str| {
        let value = serde_json::from_str(text).map_err(|_| not_a_value(field, text))?;
        setting(field, &value)
    };
    let in_force = read(&row.in_force)?;
    let value = read(&row.waiting)?;
    let item = item(&field.id, in_force.clone(), value.clone(), row.version);
    Ok((in_force, value, item))
}

/// Refuses a value that the manifest does not allow for the setting.
fn setting(field: &Field<'_>, stored: &Value) -> Result<SettingValue, ConfigReadError> {
    let not_a_value = || not_a_value(field, &stored.to_string());
    let value = config::SettingValue::deserialize(stored).map_err(|_| not_a_value())?;
    value.read(field).map_err(|error| match error {
        ConfigError::WrongType | ConfigError::Unreadable { .. } => not_a_value(),
        error => ConfigReadError::OutOfBounds {
            field: field.id.clone(),
            error: Box::new(error),
        },
    })
}

fn not_a_value(field: &Field<'_>, stored: &str) -> ConfigReadError {
    ConfigReadError::NotAValue {
        field: field.id.clone(),
        stored: stored.to_owned(),
    }
}

/// Why there is no answer.
///
/// `UnknownSection` is a fault of the request. `NotRead` says that storage failed, and `NoVersion`
/// that the engine has not finished its first start. Every other one says that this build and the
/// stored configuration do not fit together: no section can be answered, and asking again does not
/// help.
#[derive(Debug)]
pub enum ConfigReadError {
    /// The request names a section that the manifest does not hold.
    UnknownSection(String),
    /// The tables could not be read.
    NotRead(ReadError),
    /// Not even version 1 is stored, which the first start commits (19 §4).
    NoVersion,
    /// The body of the latest version is not a JSON object.
    BodyNotRead {
        version: u64,
        error: serde_json::Error,
    },
    /// The body of the latest version has a repeated key or is not in its one written form:
    /// compact JSON, the field ids in ascending order.
    BodyForm(u64),
    /// The latest version has no value for a field of the manifest.
    NoValue { version: u64, field: String },
    /// The latest version or a waiting row has a field that the manifest does not hold.
    UnknownField(String),
    /// A stored value is not of the type that the manifest gives the field.
    NotAValue { field: String, stored: String },
    /// A stored value is outside the bounds of the manifest.
    OutOfBounds {
        field: String,
        error: Box<ConfigError>,
    },
    /// The waiting value of a row is not the field's value in the latest version (10 §3a).
    WaitingValue { version: u64, field: String },
    /// A waiting row names a version above the latest.
    WaitingVersion {
        field: String,
        version: u64,
        latest: u64,
    },
    /// A waiting row has a condition that this build does not know.
    UnknownWaitsFor { field: String, waits_for: String },
}

impl fmt::Display for ConfigReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownSection(name) => write!(f, "the manifest has no section `{name}`"),
            Self::NotRead(error) => error.fmt(f),
            Self::NoVersion => f.write_str("no configuration version is stored"),
            Self::BodyNotRead { version, error } => write!(
                f,
                "the body of configuration version {version} cannot be read: {error}"
            ),
            Self::BodyForm(version) => write!(
                f,
                "the body of configuration version {version} is not compact JSON with each field \
                 once, in ascending order"
            ),
            Self::OutOfBounds { field, error } => {
                write!(f, "the stored value of `{field}`: {error}")
            }
            Self::WaitingValue { version, field } => write!(
                f,
                "the value that waits for `{field}` is not its value in configuration version \
                 {version}"
            ),
            Self::WaitingVersion {
                field,
                version,
                latest,
            } => write!(
                f,
                "the value that waits for `{field}` is of configuration version {version}, and \
                 the latest is {latest}"
            ),
            Self::NoValue { version, field } => {
                write!(
                    f,
                    "configuration version {version} has no value for `{field}`"
                )
            }
            Self::UnknownField(field) => write!(f, "the manifest has no field `{field}`"),
            Self::NotAValue { field, stored } => {
                write!(f, "`{field}` cannot have the stored value `{stored}`")
            }
            Self::UnknownWaitsFor { field, waits_for } => write!(
                f,
                "`{field}` waits for `{waits_for}`, which this build does not know"
            ),
        }
    }
}

impl std::error::Error for ConfigReadError {}

#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::config::{Activation, Range, Scope, Shipped, ValueType, Widget};
    use intellect_core::event::{
        ConfigCause, ConfigChange, ConfigVersionApplied, Event, Record, Stream, WaitsFor,
    };
    use intellect_core::id::{EventId, IdempotencyKey};
    use intellect_core::time::{MonoNs, TsNs};
    use serde_json::{json, to_string, to_value};
    use std::fs;
    use storage::journal::{CHECKPOINT_THRESHOLD, JournalWriter};
    use storage::paths::DataDir;

    const BACKUPS: &str = "Updates & Backups";

    /// A fresh data directory under the system's temporary folder, removed at the end of the test.
    struct Temp(DataDir);

    impl Temp {
        fn new(test: &str) -> Self {
            let name = format!("intellect-api-read-{}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir(&dir).unwrap();
            Self(DataDir::open(Some(&dir)).unwrap())
        }

        fn writer(&self) -> JournalWriter {
            JournalWriter::start(&self.0, CHECKPOINT_THRESHOLD).unwrap()
        }

        /// The bytes of the database and of its write-ahead log.
        fn bytes(&self) -> [Vec<u8>; 2] {
            ["intellect.db", "intellect.db-wal"]
                .map(|name| fs::read(self.0.path().join(name)).unwrap())
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.0.path());
        }
    }

    /// Commits version `number` with the value `keep`, and with a change line unless it is the
    /// first.
    fn commit(writer: &JournalWriter, number: u8, keep: i64, waits_for: WaitsFor) {
        let id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000 + u128::from(number);
        let change = ConfigChange {
            field: "backups.keep".to_owned(),
            old: (keep - 1).to_string(),
            new: keep.to_string(),
            reason: None,
            waits_for,
            old_was_waiting: false,
        };
        let record = Record {
            event_id: EventId::from_bytes(id.to_be_bytes()).unwrap(),
            stream: Stream::Config,
            ts_ns: TsNs(1_000),
            mono_ns: MonoNs(5),
            causation_id: None,
            correlation_id: None,
            idempotency_key: IdempotencyKey::from_bytes([number; 32]),
            event: Event::ConfigVersionApplied(ConfigVersionApplied {
                number: number.into(),
                body: json!({ "backups.keep": keep }).to_string(),
                cause: ConfigCause::OwnerEdit,
                changes: if number == 1 { vec![] } else { vec![change] },
            }),
        };
        let seq = writer.append(record).unwrap();
        writer.wait_durable(seq).unwrap();
    }

    #[test]
    fn backups_keep_is_answered_from_the_committed_tables_and_nothing_is_written() {
        let temp = Temp::new("committed");
        let writer = temp.writer();
        let mut reader = Reader::open(&temp.0).unwrap();
        let error = section(&mut reader, BACKUPS).unwrap_err();
        assert_eq!(error.to_string(), "no configuration version is stored");

        let mut answer = || {
            let before = temp.bytes();
            let answer = to_string(&section(&mut reader, BACKUPS).unwrap()).unwrap();
            assert!(temp.bytes() == before);
            answer
        };
        commit(&writer, 1, 14, WaitsFor::Nothing);
        let first = r#"{"version":1,"values":{"backups.keep":14},"waiting":[]}"#;
        assert_eq!(answer(), first);
        commit(&writer, 2, 15, WaitsFor::Nothing);
        let second = r#"{"version":2,"values":{"backups.keep":15},"waiting":[]}"#;
        assert_eq!(answer(), second);
        // No value of M0 waits, so only a test makes this line.
        commit(&writer, 3, 16, WaitsFor::Restart);
        let third = concat!(
            r#"{"version":3,"values":{"backups.keep":15},"waiting":[{"field":"backups.keep","#,
            r#""in_force":15,"value":16,"version":3,"waits_for":"RESTART"}]}"#,
        );
        assert_eq!(answer(), third);
    }

    #[test]
    fn tables_that_cannot_be_read_are_an_error_with_the_cause_of_storage() {
        let temp = Temp::new("not-read");
        // An empty file is a database without tables.
        fs::write(temp.0.intellect_db(), "").unwrap();
        let mut reader = Reader::open(&temp.0).unwrap();
        let error = section(&mut reader, BACKUPS).unwrap_err();
        assert!(matches!(error, ConfigReadError::NotRead(_)), "{error}");
        let start = "cannot read the configuration: no such table: config_versions";
        assert!(error.to_string().starts_with(start), "{error}");
    }

    const fn entry(id: &'static str, section: &'static str) -> Entry {
        Entry {
            id,
            section,
            label: "",
            help: "",
            value_type: ValueType::Int(Range {
                min: 0,
                max: Some(9),
                default: Shipped::One(9),
            }),
            unit: None,
            scope: Scope::Global,
            activation: Activation::Hot,
            ui_widget: Widget::Number,
        }
    }

    /// M0's own manifest has one field, which cannot show what belongs to a section.
    const TWO_SECTIONS: &[Entry] = &[
        entry("a", "One"),
        entry("b", "Two"),
        entry("c", "One"),
        entry("d", "One"),
    ];
    /// Its values include both bounds of `entry`.
    const BODY: &str = r#"{"a":0,"b":2,"c":9,"d":4}"#;

    fn row(field: &str, [in_force, waiting]: [&str; 2], version: u64, waits: &str) -> WaitingRow {
        WaitingRow {
            field: field.to_owned(),
            in_force: in_force.to_owned(),
            waiting: waiting.to_owned(),
            version,
            waits_for: waits.to_owned(),
        }
    }

    fn stored(body: &str, waiting: Vec<WaitingRow>) -> Configuration {
        Configuration {
            version: 7,
            body: body.to_owned(),
            waiting,
        }
    }

    #[test]
    fn a_section_has_all_its_fields_and_waiting_items_and_none_of_another() {
        let stored = stored(
            BODY,
            vec![
                row("a", ["9", "0"], 6, "NEXT_FLAT"),
                row("b", ["0", "2"], 7, "NEXT_FLAT"),
                row("d", ["5", "4"], 7, "RESTART"),
            ],
        );
        let answer = |section| to_value(answer(&stored, TWO_SECTIONS, section).unwrap()).unwrap();
        let one = json!({
            "version": 7,
            "values": {"a": 9, "c": 9, "d": 5},
            "waiting": [
                {"field": "a", "in_force": 9, "value": 0, "version": 6, "waits_for": "NEXT_FLAT"},
                {"field": "d", "in_force": 5, "value": 4, "version": 7, "waits_for": "RESTART"},
            ],
        });
        assert_eq!(answer("One"), one);
        let two = json!({
            "version": 7,
            "values": {"b": 0},
            "waiting": [
                {"field": "b", "in_force": 0, "value": 2, "version": 7, "waits_for": "NEXT_FLAT"},
            ],
        });
        assert_eq!(answer("Two"), two);
    }

    /// Every section gives the same error.
    fn refused(body: &str, waiting: Vec<WaitingRow>, message: &str) {
        let stored = stored(body, waiting);
        for section in ["One", "Two"] {
            let error = answer(&stored, TWO_SECTIONS, section).unwrap_err();
            assert_eq!(error.to_string(), message);
        }
    }

    #[test]
    fn a_stored_value_outside_the_bounds_of_the_manifest_is_an_error() {
        // The bounds themselves are served in the test above.
        for value in ["-1", "10", "9223372036854775807"] {
            let message = format!("the stored value of `b`: {value} is outside the bounds 0 to 9");
            let body = BODY.replace(r#""b":2"#, &format!(r#""b":{value}"#));
            refused(&body, vec![], &message);
            for values in [[value, "2"], ["0", value]] {
                refused(BODY, vec![row("b", values, 7, "RESTART")], &message);
            }
        }
    }

    #[test]
    fn a_stored_text_that_the_type_of_its_field_refuses_is_an_error() {
        let mut manifest = [entry("at", "One"), entry("basis", "One")];
        manifest[0].value_type = ValueType::Time {
            zone: "zone",
            default: Shipped::Unset,
        };
        manifest[1].value_type = ValueType::Choice {
            of: &["BID", "ASK"],
            default: Shipped::Unset,
        };
        for (body, message) in [
            (
                r#"{"at":"24:00","basis":"BID"}"#,
                "`at` cannot have the stored value `\"24:00\"`",
            ),
            (
                r#"{"at":"09:35","basis":"MID"}"#,
                "the stored value of `basis`: MID is not one of: BID, ASK",
            ),
        ] {
            let error = answer(&stored(body, vec![]), &manifest, "One").unwrap_err();
            assert_eq!(error.to_string(), message);
        }
    }

    #[test]
    fn a_body_in_another_form_than_the_one_that_is_written_is_an_error() {
        // The third fails only while the map of `serde_json` sorts its keys.
        for body in [
            r#"{"a":0,"b":2,"b":2,"c":9,"d":4}"#,
            r#"{"a":0,"b":3,"b":2,"c":9,"d":4}"#,
            r#"{"b":2,"a":0,"c":9,"d":4}"#,
            r#"{"a":0,"b":2,"c":9, "d":4}"#,
            "{\"a\":0,\"b\":2,\"c\":9,\"d\":4}\n",
        ] {
            let message = "the body of configuration version 7 is not compact JSON with each \
                           field once, in ascending order";
            refused(body, vec![], message);
        }
    }

    #[test]
    fn a_waiting_row_that_contradicts_the_latest_version_is_an_error() {
        let message = "the value that waits for `b` is not its value in configuration version 7";
        refused(BODY, vec![row("b", ["0", "3"], 7, "RESTART")], message);
        // The value of another field does not stand in for it.
        refused(BODY, vec![row("b", ["0", "4"], 7, "RESTART")], message);
        let message = "the value that waits for `b` is of configuration version 8, \
                       and the latest is 7";
        refused(BODY, vec![row("b", ["0", "2"], 8, "RESTART")], message);
    }

    #[test]
    fn a_section_the_manifest_does_not_hold_is_an_error() {
        let stored = stored(BODY, vec![]);
        for name in ["Three", "one", ""] {
            let error = answer(&stored, TWO_SECTIONS, name).unwrap_err();
            let message = format!("the manifest has no section `{name}`");
            assert_eq!(error.to_string(), message);
        }
    }

    #[test]
    fn what_the_tables_and_the_manifest_do_not_agree_on_is_an_error_in_every_section() {
        let waits = |row| (BODY, vec![row]);
        for ((body, waiting), message) in [
            (
                ("", vec![]),
                "the body of configuration version 7 cannot be read: \
                 EOF while parsing a value at line 1 column 0",
            ),
            (
                ("[1,2,3,4]", vec![]),
                "the body of configuration version 7 cannot be read: \
                 invalid type: sequence, expected a map at line 1 column 0",
            ),
            (
                (r#"{"a":1,"c":3,"d":4}"#, vec![]),
                "configuration version 7 has no value for `b`",
            ),
            // Its row in `config_effective` does not stand in for it.
            (
                (
                    r#"{"a":1,"c":3,"d":4}"#,
                    vec![row("b", ["0", "2"], 7, "RESTART")],
                ),
                "configuration version 7 has no value for `b`",
            ),
            (
                (r#"{"a":1,"b":2,"c":3,"d":4,"e":5}"#, vec![]),
                "the manifest has no field `e`",
            ),
            (
                waits(row("e", ["1", "2"], 7, "RESTART")),
                "the manifest has no field `e`",
            ),
            (
                (r#"{"a":1,"b":"2","c":3,"d":4}"#, vec![]),
                "`b` cannot have the stored value `\"2\"`",
            ),
            (
                (r#"{"a":1,"b":2.0,"c":3,"d":4}"#, vec![]),
                "`b` cannot have the stored value `2.0`",
            ),
            (
                (r#"{"a":1,"b":null,"c":3,"d":4}"#, vec![]),
                "`b` cannot have the stored value `null`",
            ),
            (
                waits(row("b", ["", "2"], 7, "RESTART")),
                "`b` cannot have the stored value ``",
            ),
            (
                waits(row("b", ["0", "+2"], 7, "RESTART")),
                "`b` cannot have the stored value `+2`",
            ),
            (
                waits(row("b", ["0", "2"], 7, "HOT")),
                "`b` waits for `HOT`, which this build does not know",
            ),
        ] {
            refused(body, waiting, message);
        }
    }
}
