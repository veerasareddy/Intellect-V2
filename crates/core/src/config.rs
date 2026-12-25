//! The manifest: every setting is declared once (18, REQ-CFG-001).

use crate::calendar::ClockTime;
use crate::num::{Money, Pct, Px};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::error::Error;
use std::fmt;

/// A value of a setting. The journal stores the position in this list, so a new kind goes at its
/// end. In JSON it is the value itself, which only the type of its field can read back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub enum SettingValue {
    Flag(bool),
    /// A count, or a duration in the unit of the field.
    Int(i64),
    Pct(Pct),
    Px(Px),
    /// In JSON its amount alone: a setting is in USD (REQ-A-016).
    Money(Money),
    Time(ClockTime),
    Text(String),
    List(Vec<Self>),
    /// The field has no value. It is said and never left out, and it is not zero.
    Unset,
}

impl Serialize for SettingValue {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        if !to.is_human_readable() {
            return Self::serialize(self, to);
        }
        match self {
            Self::Flag(flag) => to.serialize_bool(*flag),
            Self::Int(number) => to.serialize_i64(*number),
            Self::Pct(percent) => to.collect_str(percent),
            Self::Px(price) => to.collect_str(price),
            Self::Money(money) => to.serialize_str(&money.amount_text()),
            Self::Time(time) => to.collect_str(time),
            Self::Text(text) => to.serialize_str(text),
            Self::List(items) => items.serialize(to),
            Self::Unset => to.serialize_none(),
        }
    }
}

impl<'de> Deserialize<'de> for SettingValue {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        if from.is_human_readable() {
            // The text "0.25" can be a percentage, a price or a word.
            return Err(D::Error::custom("a setting in JSON does not say its type"));
        }
        Self::deserialize(from)
    }
}

/// The declaration of one setting.
#[derive(Debug)]
pub struct Entry {
    /// The dotted path.
    pub id: &'static str,
    /// The section of the Config page.
    pub section: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub value_type: ValueType,
    pub unit: Option<&'static str>,
    pub scope: Scope,
    pub activation: Activation,
    pub ui_widget: Widget,
}

/// The type of a setting's value, with the bounds and the default of that type.
#[derive(Debug)]
pub enum ValueType {
    /// Both bounds are allowed values.
    Int { min: i64, max: i64, default: i64 },
}

/// The one definition of the closed lists of the entry format.
macro_rules! closed_lists {
    ($($(#[$doc:meta])* $name:ident { $($(#[$note:meta])* $variant:ident),+ $(,)? })+) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name {
            $($(#[$note])* $variant),+
        }

        impl $name {
            #[cfg(test)]
            const ALL: &[Self] = &[$(Self::$variant),+];
        }
    )+};
}

closed_lists! {
    /// What one value of the setting holds for.
    Scope { Global, Instrument, Strategy, Scanner, Venue }
    /// When an applied change takes effect (REQ-CFG-004).
    Activation {
        /// At the next event.
        Hot,
        /// For new trades only.
        NextTrade,
        /// When there is no exposure.
        NextFlat,
        Restart,
    }
    /// The control of the Config page.
    Widget { Toggle, Number, Percent, Select, Time, Chips, Table }
}

impl Entry {
    /// No setting does: a trade keeps the version it entered under (REQ-CFG-005).
    pub const AFFECTS_OPEN_TRADES: bool = false;

    /// Refuses a value outside the bounds.
    pub fn check(&self, value: i64) -> Result<(), ConfigError> {
        let ValueType::Int { min, max, .. } = self.value_type;
        if (min..=max).contains(&value) {
            Ok(())
        } else {
            Err(ConfigError::OutOfBounds { value, min, max })
        }
    }
}

/// Why a value of a setting was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigError {
    OutOfBounds { value: i64, min: i64, max: i64 },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfBounds { value, min, max } => {
                write!(f, "{value} is outside the bounds {min} to {max}")
            }
        }
    }
}

impl Error for ConfigError {}

/// Every setting of this build.
pub const MANIFEST: &[Entry] = &[Entry {
    id: "backups.keep",
    section: "Updates & Backups",
    label: "Backups kept",
    help: "Older backups are removed.",
    value_type: ValueType::Int {
        min: 3,
        max: 90,
        default: 14,
    },
    unit: Some("backups"),
    scope: Scope::Global,
    activation: Activation::Hot,
    ui_widget: Widget::Number,
}];

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: &str = include_str!("../../../docs/spec/interface/18-config-manifest.md");

    /// The cells of the one row whose first cell is `key`, and the heading above it.
    fn row(key: &str) -> (&'static str, Vec<&'static str>) {
        let start = format!("| `{key}` |");
        let mut rows = SPEC.match_indices(&start);
        let (at, _) = rows.next().unwrap();
        assert!(rows.next().is_none(), "two rows of {key}");
        let (above, from_row) = SPEC.split_at(at);
        let heading = above.lines().rfind(|line| line.starts_with("## ")).unwrap();
        let cells = from_row.lines().next().unwrap().trim_matches('|');
        let cells = cells.split('|').map(str::trim).collect();
        (heading.trim_start_matches("## "), cells)
    }

    #[test]
    fn the_manifest_of_m0_is_the_row_backups_keep_of_18() {
        let [entry] = MANIFEST else {
            panic!("not one entry");
        };
        let ValueType::Int { min, max, default } = entry.value_type;
        let (section, cells) = row("backups.keep");
        assert_eq!(entry.section, section);
        let written = [
            format!("`{}`", entry.id),
            "int".to_owned(),
            default.to_string(),
            format!("{min}–{max}"),
            format!("{:?}", entry.activation).to_uppercase(),
            "REQ-REL-008".to_owned(),
        ];
        assert_eq!(written[..], cells);
        // 18 gives these no column. The words are those of the approved Config screen.
        assert_eq!(entry.label, "Backups kept");
        assert_eq!(entry.help, "Older backups are removed.");
        assert_eq!(entry.unit, Some("backups"));
        assert_eq!(entry.scope, Scope::Global);
        assert_eq!(entry.ui_widget, Widget::Number);
    }

    #[test]
    fn the_closed_lists_are_those_of_the_entry_format() {
        let check = |key, names: Vec<String>| {
            let (heading, cells) = row(key);
            assert_eq!(heading, "Manifest entry format");
            // Every second piece is a code span.
            let written = cells[1].split('`').skip(1).step_by(2);
            let written: Vec<_> = written.map(|text| text.replace('_', "")).collect();
            assert_eq!(names.len(), written.len(), "{key}");
            for (name, text) in names.iter().zip(&written) {
                assert!(name.eq_ignore_ascii_case(text), "{name} is not {text}");
            }
        };
        let name = |value: &dyn std::fmt::Debug| format!("{value:?}");
        check("scope", Scope::ALL.iter().map(|v| name(v)).collect());
        check(
            "activation",
            Activation::ALL.iter().map(|v| name(v)).collect(),
        );
        check("ui_widget", Widget::ALL.iter().map(|v| name(v)).collect());
    }

    #[test]
    fn no_change_of_a_setting_reaches_an_open_trade() {
        let (_, cells) = row("affects_open_trades");
        assert!(cells[1].starts_with(&format!("Always `{}`", Entry::AFFECTS_OPEN_TRADES)));
    }

    #[test]
    fn a_value_is_accepted_from_the_least_to_the_greatest_and_not_outside() {
        let [entry] = MANIFEST else {
            panic!("not one entry");
        };
        for inside in [3, 14, 90] {
            assert_eq!(entry.check(inside), Ok(()));
        }
        for value in [i64::MIN, -14, 0, 2, 91, i64::MAX] {
            let (min, max) = (3, 90);
            let refused = ConfigError::OutOfBounds { value, min, max };
            assert_eq!(entry.check(value), Err(refused));
        }
        let shown = entry.check(2).unwrap_err().to_string();
        assert_eq!(shown, "2 is outside the bounds 3 to 90");
    }
}
