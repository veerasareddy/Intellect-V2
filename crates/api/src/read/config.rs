//! `QUERY config.section`: one section of the configuration, as the tables hold it (19 §4, 10 §3a).
//! And `QUERY config.schema`: what the page has to know of each setting (18).

use crate::ops::config::{self, ConfigSection, ConfigWaitingItem, WaitsFor};
use crate::types::studio::{
    ConfigField, ConfigSchema, FieldActivation, FieldChoice, FieldLevel, FieldScope, FieldType,
    FieldWidget,
};
use crate::types::text::Text;
use intellect_core::config::{
    Activation, ConfigError, Defined, Entry, Field, LABELS, Level, MANIFEST, Range, Scope,
    SettingValue, ValueType, Widget, fields,
};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fmt;
use storage::read::{Configuration, ReadError, Reader, WaitingRow};

/// Every setting of this build with its words, and what each fixed label means.
pub fn schema() -> ConfigSchema {
    let labels = LABELS.iter();
    ConfigSchema {
        fields: fields_of(MANIFEST),
        labels: labels
            .map(|(label, sentence)| ((*label).to_owned(), (*sentence).to_owned()))
            .collect(),
    }
}

/// A setting of a scanner or a strategy stands there once for all of them, under the id with the
/// braces: the configuration holds no value of it (18 §Scanners).
fn fields_of(manifest: &[Entry]) -> Vec<ConfigField> {
    let entries = manifest.iter();
    let of_each = entries.flat_map(|entry| match entry.of_all_definitions() {
        Some(field) => vec![field],
        None => fields(std::slice::from_ref(entry), &Defined::default()),
    });
    of_each.map(|field| config_field(&field)).collect()
}

fn config_field(field: &Field<'_>) -> ConfigField {
    let entry = field.entry;
    let (field_type, [min, max]) = type_and_bounds(&entry.value_type);
    let (choices, zone) = match entry.value_type {
        ValueType::Choice { of, words, .. } => (of.iter().zip(words).collect(), None),
        ValueType::Time { zone, .. } => (Vec::new(), Some(zone.to_owned())),
        _ => (Vec::new(), None),
    };
    let choice = |(value, label): (&&str, &&str)| FieldChoice {
        value: (*value).to_owned(),
        label: (*label).to_owned(),
    };
    ConfigField {
        id: field.id.clone(),
        entry: entry.id.to_owned(),
        items: field.items.iter().map(ToString::to_string).collect(),
        section: entry.section.to_owned(),
        label: entry.label.to_owned(),
        help: entry.help.to_owned(),
        level: match entry.level {
            Level::Basic => FieldLevel::Basic,
            Level::Advanced => FieldLevel::Advanced,
        },
        unit: entry.unit.map(str::to_owned),
        factor: entry.factor.map(Text),
        field_type,
        min,
        max,
        default: field.default.clone(),
        choices: choices.into_iter().map(choice).collect(),
        zone,
        scope: match entry.scope {
            Scope::Global => FieldScope::Global,
            Scope::Instrument => FieldScope::Instrument,
            Scope::Strategy => FieldScope::Strategy,
            Scope::Scanner => FieldScope::Scanner,
            Scope::Venue => FieldScope::Venue,
        },
        activation: match entry.activation {
            Activation::Hot => FieldActivation::Hot,
            Activation::NextTrade => FieldActivation::NextTrade,
            Activation::NextFlat => FieldActivation::NextFlat,
            Activation::Restart => FieldActivation::Restart,
        },
        ui_widget: match entry.ui_widget {
            Widget::Toggle => FieldWidget::Toggle,
            Widget::Number => FieldWidget::Number,
            Widget::Percent => FieldWidget::Percent,
            Widget::Select => FieldWidget::Select,
            Widget::Time => FieldWidget::Time,
            Widget::Chips => FieldWidget::Chips,
            Widget::Table => FieldWidget::Table,
        },
    }
}

fn type_and_bounds(value_type: &ValueType) -> (FieldType, [SettingValue; 2]) {
    fn bounds<T>(range: Range<T>, typed: fn(T) -> SettingValue) -> [SettingValue; 2] {
        [
            typed(range.min),
            range.max.map_or(SettingValue::Unset, typed),
        ]
    }
    let none = [SettingValue::Unset, SettingValue::Unset];
    match *value_type {
        ValueType::Flag(_) => (FieldType::Bool, none),
        ValueType::Int(range) => (FieldType::Int, bounds(range, SettingValue::Int)),
        ValueType::Ms(range) => (FieldType::Ms, bounds(range, SettingValue::Int)),
        ValueType::Seconds(range) => (FieldType::Seconds, bounds(range, SettingValue::Int)),
        ValueType::Minutes(range) => (FieldType::Minutes, bounds(range, SettingValue::Int)),
        ValueType::Pct(range) => (FieldType::Pct, bounds(range, SettingValue::Pct)),
        ValueType::Px(range) => (FieldType::Px, bounds(range, SettingValue::Px)),
        ValueType::Money(range) => (FieldType::Money, bounds(range, SettingValue::Money)),
        ValueType::Time { .. } => (FieldType::Time, none),
        ValueType::Choice { .. } => (FieldType::Enum, none),
        ValueType::List { .. } => (FieldType::List, none),
    }
}

/// The values in force of the section, its waiting items and the latest version of the whole
/// configuration.
///
/// No field of this build has its value in force in the ModeController's state (18 §Activation).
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
    let body = body(version, &stored.body)?;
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
        let item = waiting_item(declared, row, version)?;
        if latest.get(&declared.id) != Some(&item.value) {
            let field = item.field;
            return Err(ConfigReadError::WaitingValue { version, field });
        }
        if declared.entry.section == section {
            values.insert(item.field.clone(), item.in_force.clone());
            waiting.push(item);
        }
    }
    Ok(ConfigSection {
        version,
        values,
        waiting,
    })
}

/// The body of a stored version, whatever settings it has.
pub fn body(version: u64, text: &str) -> Result<Map<String, Value>, ConfigReadError> {
    let body: Map<String, Value> = serde_json::from_str(text)
        .map_err(|error| ConfigReadError::BodyNotRead { version, error })?;
    // The map keeps one value of a repeated key and sorts the keys.
    let written = Value::from(body.clone()).to_string();
    if written != text {
        return Err(ConfigReadError::BodyForm(version));
    }
    Ok(body)
}

fn declared<'f>(fields: &'f [Field<'f>], id: &str) -> Result<&'f Field<'f>, ConfigReadError> {
    let field = fields.iter().find(|field| field.id == id);
    field.ok_or_else(|| ConfigReadError::UnknownField(id.to_owned()))
}

/// What a row of `config_effective` says of its field. `latest` is the number of the latest version.
fn waiting_item(
    field: &Field<'_>,
    row: &WaitingRow,
    latest: u64,
) -> Result<ConfigWaitingItem, ConfigReadError> {
    Ok(ConfigWaitingItem {
        field: field.id.clone(),
        in_force: earlier_setting_of_text(field, &row.in_force)?,
        value: setting_of_text(field, &row.waiting)?,
        version: row.version,
        waits_for: waits_for(row, latest)?,
    })
}

/// What the value of a row waits for. Its version cannot be one after the latest.
pub fn waits_for(row: &WaitingRow, latest: u64) -> Result<WaitsFor, ConfigReadError> {
    let field = || row.field.clone();
    if row.version > latest {
        return Err(ConfigReadError::WaitingVersion {
            field: field(),
            version: row.version,
            latest,
        });
    }
    match row.waits_for.as_str() {
        "NEXT_FLAT" => Ok(WaitsFor::NextFlat),
        "RESTART" => Ok(WaitsFor::Restart),
        other => Err(ConfigReadError::UnknownWaitsFor {
            field: field(),
            waits_for: other.to_owned(),
        }),
    }
}

/// The same as `setting`, of a value that is written by itself.
pub fn setting_of_text(field: &Field<'_>, text: &str) -> Result<SettingValue, ConfigReadError> {
    setting(field, &value_of_text(field, text)?)
}

/// The value in force of a field that waits. Narrower bounds leave it in force until its moment, so
/// it can be outside of them (18, A new build and the stored values).
pub fn earlier_setting_of_text(
    field: &Field<'_>,
    text: &str,
) -> Result<SettingValue, ConfigReadError> {
    let stored = value_of_text(field, text)?;
    read_as(field, &stored, config::SettingValue::read_earlier)
}

/// The value of a setting in a body. Refuses one that the manifest does not allow for the setting.
pub fn setting(field: &Field<'_>, stored: &Value) -> Result<SettingValue, ConfigReadError> {
    read_as(field, stored, config::SettingValue::read)
}

fn value_of_text(field: &Field<'_>, text: &str) -> Result<Value, ConfigReadError> {
    serde_json::from_str(text).map_err(|_| not_a_value(field, text))
}

fn read_as(
    field: &Field<'_>,
    stored: &Value,
    read: fn(&config::SettingValue, &Field<'_>) -> Result<SettingValue, ConfigError>,
) -> Result<SettingValue, ConfigReadError> {
    let not_a_value = || not_a_value(field, &stored.to_string());
    let value = config::SettingValue::deserialize(stored).map_err(|_| not_a_value())?;
    read(&value, field).map_err(|error| match error {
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
    use intellect_core::calendar::ClockTime;
    use intellect_core::config::Shipped;
    use intellect_core::event::{
        ConfigCause, ConfigChange, ConfigVersionApplied, Event, Record, Stream, WaitsFor,
    };
    use intellect_core::id::{EventId, IdempotencyKey};
    use intellect_core::num::{CurrencyCode, Money, Pct, Px, Reading};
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

    /// Commits version `number` with the value `keep` and the other shipped values, and with a
    /// change line unless it is the first.
    fn commit(writer: &JournalWriter, number: u8, keep: i64, waits_for: WaitsFor) {
        let id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000 + u128::from(number);
        let shipped = fields(MANIFEST, &Defined::default()).into_iter();
        let mut body: BTreeMap<_, _> = shipped.map(|field| (field.id, field.default)).collect();
        body.insert("backups.keep".to_owned(), SettingValue::Int(keep));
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
                body: json!(body).to_string(),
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
        // This setting never waits, so only a test makes this line.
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
            level: Level::Basic,
            value_type: ValueType::Int(Range {
                min: 0,
                max: Some(9),
                default: Shipped::One(9),
            }),
            unit: None,
            factor: None,
            scope: Scope::Global,
            activation: Activation::Hot,
            ui_widget: Widget::Number,
        }
    }

    /// The entry of a setting of this type.
    fn typed(id: &'static str, value_type: ValueType) -> Entry {
        Entry {
            value_type,
            ..entry(id, "One")
        }
    }

    #[test]
    fn t_api_064_the_schema_gives_every_type_its_bounds_its_choices_and_its_zone() {
        const PER_SHIELD: &[(&str, Pct)] = &[("rapid", Pct::from_micros(200_000))];
        let whole = |min, max| Range {
            min,
            max,
            default: Shipped::One(5),
        };
        let share = |hundredths: i64| Pct::from_micros(hundredths * 10_000);
        let usd = |dollars: i128| Money::from_micros(dollars * 1_000_000, CurrencyCode::Usd);
        let manifest = [
            typed("flag", ValueType::Flag(Shipped::One(true))),
            typed("int", ValueType::Int(whole(1, Some(9)))),
            typed("ms", ValueType::Ms(whole(1, None))),
            typed("seconds", ValueType::Seconds(whole(2, Some(9)))),
            typed("minutes", ValueType::Minutes(whole(3, Some(9)))),
            typed(
                "stop.{shield}",
                ValueType::Pct(Range {
                    min: share(1),
                    max: Some(share(99)),
                    default: Shipped::PerItem(PER_SHIELD),
                }),
            ),
            typed(
                "price",
                ValueType::Px(Range {
                    min: Px::from_micros(50_000),
                    max: None,
                    default: Shipped::Unset,
                }),
            ),
            typed(
                "cap",
                ValueType::Money(Range {
                    min: usd(1),
                    max: Some(usd(1_000)),
                    default: Shipped::Unset,
                }),
            ),
            typed(
                "at",
                ValueType::Time {
                    zone: "zone.of",
                    default: Shipped::One(ClockTime::from_minutes(1050)),
                },
            ),
            typed(
                "basis",
                ValueType::Choice {
                    of: &["BID", "ASK"],
                    words: &["What buyers pay", "What sellers ask"],
                    default: Shipped::One("ASK"),
                },
            ),
            typed(
                "names",
                ValueType::List {
                    item: |_| Ok(()),
                    default: Shipped::One(&["a", "b"]),
                },
            ),
            Entry {
                scope: Scope::Strategy,
                ..typed("lane.{lane}.bars", ValueType::Int(whole(1, Some(9))))
            },
        ];
        let choices = json!([
            {"value": "BID", "label": "What buyers pay"},
            {"value": "ASK", "label": "What sellers ask"},
        ]);
        let (none, no_choice) = (json!(null), json!([]));
        let found = fields_of(&manifest);
        let found = found.iter().map(|field| {
            let field = to_value(field).unwrap();
            let [id, entry, items] = ["id", "entry", "items"].map(|key| field[key].clone());
            assert_eq!(id != entry, items != json!([]), "{id}");
            let keys = ["type", "min", "max", "default", "choices", "zone"];
            (id, keys.map(|key| field[key].clone()))
        });
        let expected = [
            ("flag", "bool", [none.clone(), none.clone(), json!(true)]),
            ("int", "int", [json!(1), json!(9), json!(5)]),
            ("ms", "ms", [json!(1), none.clone(), json!(5)]),
            ("seconds", "seconds", [json!(2), json!(9), json!(5)]),
            ("minutes", "minutes", [json!(3), json!(9), json!(5)]),
            // The other shield has no such setting.
            (
                "stop.rapid",
                "pct",
                ["0.01", "0.99", "0.20"].map(Value::from),
            ),
            ("price", "px", [json!("0.05"), none.clone(), none.clone()]),
            (
                "cap",
                "money",
                [json!("1.00"), json!("1000.00"), none.clone()],
            ),
            ("at", "time", [none.clone(), none.clone(), json!("17:30")]),
            ("basis", "enum", [none.clone(), none.clone(), json!("ASK")]),
            (
                "names",
                "list",
                [none.clone(), none.clone(), json!(["a", "b"])],
            ),
            ("lane.{lane}.bars", "int", [json!(1), json!(9), json!(5)]),
        ];
        let expected = expected.map(|(id, field_type, [min, max, default])| {
            let choices = if id == "basis" { &choices } else { &no_choice };
            let zone = if id == "at" {
                json!("zone.of")
            } else {
                json!(null)
            };
            let field_type = json!(field_type);
            (
                json!(id),
                [field_type, min, max, default, choices.clone(), zone],
            )
        });
        assert_eq!(found.collect::<Vec<_>>(), expected);
    }

    #[test]
    fn t_api_064_the_schema_gives_each_setting_its_words_its_unit_and_its_class() {
        let factor = Some(Reading::from_millionths(1_000));
        let every = [Activation::Hot, Activation::NextTrade, Activation::NextFlat];
        let manifest = every.map(|activation| Entry {
            label: "Oldest price",
            help: "What it does.",
            level: Level::Advanced,
            unit: Some("seconds"),
            factor,
            scope: Scope::Venue,
            activation,
            ui_widget: Widget::Percent,
            ..entry("venue.{venue}.age", "One")
        });
        let found = fields_of(&manifest);
        assert_eq!(found.len(), 6);
        for (field, activation) in found
            .iter()
            .step_by(2)
            .zip(["HOT", "NEXT_TRADE", "NEXT_FLAT"])
        {
            let expected = json!({
                "id": "venue.ibkr.age", "entry": "venue.{venue}.age", "items": ["ibkr"],
                "section": "One", "label": "Oldest price", "help": "What it does.",
                "level": "advanced", "unit": "seconds", "factor": "0.001", "type": "int",
                "min": 0, "max": 9, "default": 9, "choices": [], "zone": null,
                "scope": "venue", "activation": activation, "ui_widget": "percent",
            });
            assert_eq!(to_value(field).unwrap(), expected);
        }
    }

    /// The manifest of a build has all its settings in few sections, so this one shows more.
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
            refused(BODY, vec![row("b", ["0", value], 7, "RESTART")], &message);
        }
    }

    /// Narrower bounds of a new build leave the value in force until the new one takes effect (18).
    #[test]
    fn a_value_in_force_outside_the_bounds_is_served_while_another_one_waits() {
        let rows = vec![row("b", ["10", "2"], 7, "NEXT_FLAT")];
        let section = answer(&stored(BODY, rows), TWO_SECTIONS, "Two").unwrap();
        assert_eq!(to_value(&section.values).unwrap(), json!({"b": 10}));
        let served = to_value(&section.waiting).unwrap();
        assert_eq!(served[0]["in_force"], json!(10));
        assert_eq!(served[0]["value"], json!(2));

        let mut manifest = [entry("a", "One")];
        manifest[0].value_type = ValueType::Choice {
            of: &["BID", "ASK"],
            words: &["Bid", "Ask"],
            default: Shipped::Unset,
        };
        let rows = |in_force| vec![row("a", [in_force, r#""BID""#], 7, "NEXT_FLAT")];
        let answer = |in_force| {
            let stored = stored(r#"{"a":"BID"}"#, rows(in_force));
            answer(&stored, &manifest, "One")
        };
        let section = answer(r#""MID""#).unwrap();
        assert_eq!(to_value(&section.values).unwrap(), json!({"a": "MID"}));
        // One of another type cannot have been in force.
        let error = answer("3").unwrap_err();
        assert_eq!(error.to_string(), "`a` cannot have the stored value `3`");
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
            words: &["Bid", "Ask"],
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
