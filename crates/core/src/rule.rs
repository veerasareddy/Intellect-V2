//! The schema of the rule catalogue: what one primitive declares (12 §9.2, REQ-STU-003).

use crate::num::{NumError, Pct, Reading};
use crate::scope::{InstrumentId, ScopeError};
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt;
use std::num::NonZeroU32;

/// The catalogue entry of one primitive.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Primitive {
    /// The rule type key. A changed meaning is a new key.
    #[serde(rename = "type")]
    pub rule_type: String,
    /// The name of the rule, as the builder and the lists show it.
    pub label: String,
    /// The group under which the builder offers it.
    pub family: String,
    /// The rule as one sentence, with a gap `{name}` for each parameter.
    pub sentence: String,
    pub params: Vec<Param>,
    pub inputs: Vec<Input>,
    pub relations: Vec<OfferedRelation>,
    /// The completed bars required before it can evaluate.
    pub warmup_bars: NonZeroU32,
    /// The paragraph the builder shows.
    pub semantics: String,
    /// The catalogue version that introduced it.
    pub since: NonZeroU32,
}

/// One parameter of a primitive.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Param {
    /// The name under which a definition gives the value.
    pub name: String,
    pub label: String,
    pub value_type: ParamType,
}

/// The type of a parameter's value, with the bounds and the default of that type.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ParamType {
    /// Both bounds are allowed values.
    Int { min: i64, max: i64, default: i64 },
    /// Both bounds are allowed values.
    Decimal {
        min: Decimal,
        max: Decimal,
        default: Decimal,
    },
    Choice {
        options: Vec<ChoiceOption>,
        /// The key of one of them.
        default: String,
    },
}

/// One of the values that a choice can have.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChoiceOption {
    /// What a definition stores.
    pub key: String,
    /// What people read in its place: in the sentence of the rule and in a refusal.
    pub text: String,
}

/// The texts of all options, one after the other.
pub fn shown(options: &[ChoiceOption]) -> String {
    let texts: Vec<_> = options.iter().map(|option| &*option.text).collect();
    texts.join(", ")
}

impl ParamType {
    /// Refuses a value of another type or outside the bounds.
    pub fn check(&self, value: &ParamValue) -> Result<(), RuleError> {
        let inside = match (self, value) {
            (Self::Int { min, max, .. }, ParamValue::Int(value)) => (min..=max).contains(&value),
            (Self::Decimal { min, max, .. }, ParamValue::Decimal(value)) => {
                (min..=max).contains(&value)
            }
            (Self::Choice { options, .. }, ParamValue::Choice(value)) => {
                options.iter().any(|option| option.key == *value)
            }
            _ => return Err(RuleError::WrongType),
        };
        if inside {
            Ok(())
        } else {
            let (value, allowed) = (value.clone(), self.clone());
            Err(RuleError::OutOfBounds { value, allowed })
        }
    }
}

/// The value of one parameter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParamValue {
    Int(i64),
    Decimal(Decimal),
    Choice(String),
}

impl fmt::Display for ParamValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(value) => write!(f, "{value}"),
            Self::Decimal(value) => write!(f, "{value}"),
            Self::Choice(value) => f.write_str(value),
        }
    }
}

/// A decimal without a unit, such as a level or a multiple. The file holds its text (05 §2).
///
/// It is made from its text and shows its text. The `Pct` inside is private, because it is only the
/// fixed-point storage: a level of 50 is 50.0, not a percentage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Decimal(Pct);

impl TryFrom<String> for Decimal {
    type Error = NumError;

    fn try_from(text: String) -> Result<Self, NumError> {
        text.parse().map(Self)
    }
}

impl From<Decimal> for String {
    fn from(value: Decimal) -> Self {
        value.to_string()
    }
}

/// A parameter and the value it is compared with have one scale.
impl From<Decimal> for Reading {
    fn from(value: Decimal) -> Self {
        Self::from_millionths(value.0.micros())
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// One thing a primitive may look at, and on which time frames.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub look_at: LookAt,
    pub time_frames: Vec<TimeFrame>,
}

/// What a condition reads. The VIX is one of the instruments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum LookAt {
    Instrument(InstrumentId),
    /// The strike's own option bars.
    OptionStrike,
}

const OPTION_STRIKE: &str = "OPTION_STRIKE";

impl TryFrom<String> for LookAt {
    type Error = ScopeError;

    fn try_from(text: String) -> Result<Self, ScopeError> {
        match &*text {
            OPTION_STRIKE => Ok(Self::OptionStrike),
            symbol => symbol.parse().map(Self::Instrument),
        }
    }
}

impl From<LookAt> for String {
    fn from(look_at: LookAt) -> Self {
        match look_at {
            LookAt::Instrument(instrument) => instrument.to_string(),
            LookAt::OptionStrike => OPTION_STRIKE.to_owned(),
        }
    }
}

/// The time frame of a condition (12 §1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TimeFrame {
    #[serde(rename = "1m")]
    Min1,
    #[serde(rename = "2m")]
    Min2,
    #[serde(rename = "5m")]
    Min5,
    #[serde(rename = "10m")]
    Min10,
    #[serde(rename = "15m")]
    Min15,
    #[serde(rename = "30m")]
    Min30,
    #[serde(rename = "1h")]
    Hour1,
    #[serde(rename = "1d")]
    Day1,
}

impl TimeFrame {
    /// The length of a bar. That of `1d` is a calendar day and not the hours of its session.
    pub const fn seconds(self) -> i64 {
        match self {
            Self::Min1 => 60,
            Self::Min2 => 120,
            Self::Min5 => 300,
            Self::Min10 => 600,
            Self::Min15 => 900,
            Self::Min30 => 1_800,
            Self::Hour1 => 3_600,
            Self::Day1 => 86_400,
        }
    }

    /// How many of its bars fill so many minutes. `None`: no whole number of them does.
    pub fn bars_in(self, minutes: u32) -> Option<u32> {
        let seconds = i64::from(minutes) * 60;
        let bars = u32::try_from(seconds / self.seconds()).ok()?;
        (bars > 0 && seconds % self.seconds() == 0).then_some(bars)
    }
}

/// A relation of the evaluator contract (12 §10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    Above,
    Bullish,
    Up,
    Below,
    Bearish,
    Down,
    CrossesAbove,
    CrossesBelow,
    AtLeast,
    AtMost,
    NoMoreThan,
    Rising,
    Falling,
    Green,
    Red,
}

impl Relation {
    /// The result when the two sides are exactly equal.
    pub const fn at_equality(self) -> AtEquality {
        match self {
            Self::Above | Self::Bullish | Self::Up => AtEquality::Fail,
            Self::Below | Self::Bearish | Self::Down => AtEquality::Fail,
            Self::CrossesAbove | Self::CrossesBelow => AtEquality::OldSide,
            Self::AtLeast | Self::AtMost | Self::NoMoreThan => AtEquality::Pass,
            Self::Rising | Self::Falling => AtEquality::Fail,
            Self::Green | Self::Red => AtEquality::Neither,
        }
    }
}

/// What exact equality means for a relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AtEquality {
    Pass,
    Fail,
    /// Touching counts as the side before the cross, on either of its two bars.
    OldSide,
    /// The candle is neither green nor red.
    Neither,
}

/// A relation that a primitive offers. The file writes it with its result at exact equality, and
/// a file that gives another result is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "WrittenRelation", into = "WrittenRelation")]
pub struct OfferedRelation(pub Relation);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenRelation {
    relation: Relation,
    at_equality: AtEquality,
}

impl TryFrom<WrittenRelation> for OfferedRelation {
    type Error = RuleError;

    fn try_from(written: WrittenRelation) -> Result<Self, RuleError> {
        if written.at_equality == written.relation.at_equality() {
            Ok(Self(written.relation))
        } else {
            Err(RuleError::WrongEquality(written.relation))
        }
    }
}

impl From<OfferedRelation> for WrittenRelation {
    fn from(OfferedRelation(relation): OfferedRelation) -> Self {
        Self {
            relation,
            at_equality: relation.at_equality(),
        }
    }
}

/// Why a parameter value or a catalogue entry was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleError {
    OutOfBounds {
        value: ParamValue,
        allowed: ParamType,
    },
    /// The value is not of the parameter's type.
    WrongType,
    /// The entry gives the relation another result at exact equality than 12 §10.
    WrongEquality(Relation),
}

impl fmt::Display for RuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfBounds { value, allowed } => match allowed {
                ParamType::Int { min, max, .. } => {
                    write!(f, "{value} is outside the bounds {min} to {max}")
                }
                ParamType::Decimal { min, max, .. } => {
                    write!(f, "{value} is outside the bounds {min} to {max}")
                }
                ParamType::Choice { options, .. } => {
                    write!(f, "{value} is not one of: {}", shown(options))
                }
            },
            Self::WrongType => f.write_str("the value is not of the parameter's type"),
            Self::WrongEquality(relation) => {
                write!(f, "{relation:?} has another result at exact equality")
            }
        }
    }
}

impl Error for RuleError {}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::de::DeserializeOwned;
    use serde_json::Value;

    const SPEC: &str = include_str!("../../../docs/spec/trading/12-rules-and-signals.md");

    /// The rows, cut into cells, of the one table with this header.
    fn table(header: &str) -> Vec<Vec<&'static str>> {
        assert_eq!(SPEC.matches(header).count(), 1, "{header}");
        let lines = SPEC.lines().skip_while(|line| *line != header).skip(2);
        let rows = lines.take_while(|line| line.starts_with('|'));
        rows.map(|row| row.trim_matches('|').split('|').map(str::trim).collect())
            .collect()
    }

    /// Every text a closed list accepts, in its order: serde names them all when it refuses one.
    fn accepted<T: DeserializeOwned + fmt::Debug>() -> Vec<String> {
        let refused = serde_json::from_str::<T>(r#""?""#).unwrap_err().to_string();
        let (_, expected) = refused.split_once("expected one of ").unwrap();
        let names = expected.split('`').skip(1).step_by(2);
        names.map(str::to_owned).collect()
    }

    fn read<T: DeserializeOwned>(value: impl Into<Value>) -> Result<T, String> {
        serde_json::from_value(value.into()).map_err(|error| error.to_string())
    }

    fn decimal(text: &str) -> Decimal {
        Decimal(text.parse().unwrap())
    }

    fn whole_number() -> ParamType {
        ParamType::Int {
            min: 2,
            max: 100,
            default: 14,
        }
    }

    fn decimal_number() -> ParamType {
        ParamType::Decimal {
            min: decimal("-0.5"),
            max: decimal("5"),
            default: decimal("1.5"),
        }
    }

    fn choice() -> ParamType {
        let options = [("either", "either direction"), ("plus", "up")];
        let options = options.map(|(key, text)| ChoiceOption {
            key: key.to_owned(),
            text: text.to_owned(),
        });
        ParamType::Choice {
            options: options.into(),
            default: "either".to_owned(),
        }
    }

    fn entry() -> Primitive {
        let param = |name: &str, label: &str, value_type| Param {
            name: name.to_owned(),
            label: label.to_owned(),
            value_type,
        };
        Primitive {
            rule_type: "example".to_owned(),
            label: "Example".to_owned(),
            family: "Examples".to_owned(),
            sentence: "{side} of {change} over {length} bars".to_owned(),
            params: vec![
                param("length", "Length", whole_number()),
                param("change", "Change", decimal_number()),
                param("side", "Side", choice()),
            ],
            inputs: vec![
                Input {
                    look_at: LookAt::Instrument(InstrumentId::Vix),
                    time_frames: vec![TimeFrame::Min1, TimeFrame::Day1],
                },
                Input {
                    look_at: LookAt::OptionStrike,
                    time_frames: vec![TimeFrame::Min2],
                },
            ],
            relations: vec![
                OfferedRelation(Relation::AtLeast),
                OfferedRelation(Relation::CrossesAbove),
            ],
            warmup_bars: NonZeroU32::new(15).unwrap(),
            semantics: "Holds on the last completed bar.".to_owned(),
            since: NonZeroU32::new(7).unwrap(),
        }
    }

    #[test]
    fn an_entry_survives_its_json_text() {
        let expected = concat!(
            r#"{"type":"example","label":"Example","family":"Examples","#,
            r#""sentence":"{side} of {change} over {length} bars","params":["#,
            r#"{"name":"length","label":"Length","#,
            r#""value_type":{"int":{"min":2,"max":100,"default":14}}},"#,
            r#"{"name":"change","label":"Change","#,
            r#""value_type":{"decimal":{"min":"-0.50","max":"5.00","default":"1.50"}}},"#,
            r#"{"name":"side","label":"Side","#,
            r#""value_type":{"choice":{"options":[{"key":"either","text":"either direction"},"#,
            r#"{"key":"plus","text":"up"}],"default":"either"}}}],"#,
            r#""inputs":[{"look_at":"VIX","time_frames":["1m","1d"]},"#,
            r#"{"look_at":"OPTION_STRIKE","time_frames":["2m"]}],"#,
            r#""relations":[{"relation":"at_least","at_equality":"PASS"},"#,
            r#"{"relation":"crosses_above","at_equality":"OLD_SIDE"}],"#,
            r#""warmup_bars":15,"semantics":"Holds on the last completed bar.","since":7}"#,
        );
        assert_eq!(serde_json::to_string(&entry()).unwrap(), expected);
        let back: Primitive = serde_json::from_str(expected).unwrap();
        assert_eq!(back, entry());
    }

    #[test]
    fn an_entry_has_exactly_the_fields_of_12() {
        let rows = table("| Catalogue field | Meaning |");
        let mut written: Vec<_> = rows.iter().map(|row| row[0].trim_matches('`')).collect();
        written.sort_unstable();
        let json = serde_json::to_value(entry()).unwrap();
        let mut fields: Vec<_> = json.as_object().unwrap().keys().collect();
        fields.sort_unstable();
        assert_eq!(fields, written);
    }

    /// The JSON pointer of every object in `value`.
    fn objects(value: &Value, at: String, found: &mut Vec<String>) {
        if let Some(fields) = value.as_object() {
            for (name, field) in fields {
                objects(field, format!("{at}/{name}"), found);
            }
            found.push(at);
        } else if let Some(items) = value.as_array() {
            for (index, item) in items.iter().enumerate() {
                objects(item, format!("{at}/{index}"), found);
            }
        }
    }

    #[test]
    fn an_unknown_or_a_missing_field_is_refused_at_every_level() {
        let json = serde_json::to_value(entry()).unwrap();
        assert_eq!(read(json.clone()), Ok(entry()));
        let mut found = Vec::new();
        objects(&json, String::new(), &mut found);
        // The entry, three for each of the 3 parameters, 2 options, 2 inputs and 2 relations.
        assert_eq!(found.len(), 16);
        for at in found {
            let fields = json.pointer(&at).unwrap().as_object().unwrap();
            let changed = |change: &dyn Fn(&mut serde_json::Map<String, Value>)| {
                let mut json = json.clone();
                change(json.pointer_mut(&at).unwrap().as_object_mut().unwrap());
                read::<Primitive>(json)
            };
            let added = changed(&|fields| {
                fields.insert("zz".to_owned(), Value::Null);
            });
            assert!(added.is_err(), "a field added at {at:?}");
            for name in fields.keys() {
                let removed = changed(&|fields| {
                    fields.remove(name);
                });
                assert!(removed.is_err(), "{at}/{name} removed");
            }
        }
    }

    #[test]
    fn a_warm_up_and_a_catalogue_version_are_at_least_1() {
        for field in ["warmup_bars", "since"] {
            let mut json = serde_json::to_value(entry()).unwrap();
            json[field] = 1.into();
            assert!(read::<Primitive>(json.clone()).is_ok());
            json[field] = 0.into();
            assert!(read::<Primitive>(json).is_err(), "{field}");
        }
    }

    #[test]
    fn a_decimal_is_read_only_from_a_text_it_holds_exactly() {
        assert_eq!(read("0.000001"), Ok(decimal("0.000001")));
        for number in [Value::from(5), serde_json::from_str("1.5").unwrap()] {
            assert!(read::<Decimal>(number).is_err());
        }
        let error = NumError::TooManyDecimals.to_string();
        assert_eq!(read::<Decimal>("1.5000000"), Err(error));
    }

    #[test]
    fn what_a_condition_looks_at_is_an_instrument_of_the_scope_or_the_option_strike() {
        for text in ["SPX", "SPY", "QQQ", "VIX"] {
            let instrument = LookAt::Instrument(text.parse().unwrap());
            assert_eq!(read(text), Ok(instrument));
            assert_eq!(serde_json::to_value(instrument).unwrap(), text);
        }
        for text in ["", "NDX", "vix", "option_strike"] {
            assert!(read::<LookAt>(text).is_err(), "{text:?}");
        }
    }

    #[test]
    fn the_time_frames_are_those_of_12() {
        let (_, after) = SPEC.split_once("An instrument or the VIX: ").unwrap();
        let (written, _) = after.split_once(". ").unwrap();
        assert_eq!(accepted::<TimeFrame>().join(", "), written);
    }

    #[test]
    fn a_time_frame_has_the_seconds_of_its_name() {
        for name in accepted::<TimeFrame>() {
            let (count, unit) = name.split_at(name.len() - 1);
            let unit = match unit {
                "m" => 60,
                "h" => 3_600,
                "d" => 86_400,
                other => panic!("a new unit: {other}"),
            };
            let frame: TimeFrame = read(&*name).unwrap();
            assert_eq!(
                frame.seconds(),
                count.parse::<i64>().unwrap() * unit,
                "{name}"
            );
        }
    }

    #[test]
    fn a_number_of_minutes_is_a_whole_number_of_bars_or_none() {
        use TimeFrame::{Day1, Hour1, Min1, Min2, Min5, Min10, Min30};
        for (frame, minutes, bars) in [
            (Min1, 1, Some(1)),
            (Min1, 0, None),
            (Min1, u32::MAX, Some(u32::MAX)),
            (Min2, 30, Some(15)),
            (Min2, 15, None),
            (Min5, 60, Some(12)),
            (Min10, 5, None),
            (Min30, 45, None),
            (Hour1, 60, Some(1)),
            (Hour1, 59, None),
            (Day1, 60, None),
            (Day1, 1_440, Some(1)),
        ] {
            assert_eq!(frame.bars_in(minutes), bars, "{frame:?} {minutes}");
        }
    }

    #[test]
    fn a_decimal_is_compared_with_a_reading_in_millionths() {
        for (text, millionths) in [("70", 70_000_000), ("-0.000001", -1)] {
            let level = Reading::from(decimal(text));
            assert_eq!(level, Reading::from_millionths(millionths));
        }
    }

    #[test]
    fn the_relations_and_their_results_at_equality_are_the_table_of_12() {
        let mut in_table = Vec::new();
        let mut above = None;
        for row in table("| Relation | Rule | At exact equality |") {
            let result = match row[2] {
                "PASS" => AtEquality::Pass,
                "FAIL" | "FAIL for both" => AtEquality::Fail,
                "Touching counts as the old side, so a cross is one bar and only one" => {
                    AtEquality::OldSide
                }
                "A candle with close equal to open is neither" => AtEquality::Neither,
                "The same" => above.unwrap(),
                other => panic!("a new result: {other}"),
            };
            above = Some(result);
            let names = row[0].split("; ");
            in_table.extend(names.map(|name| (name.replace(' ', "_"), result)));
        }
        let in_code = accepted::<Relation>().into_iter().map(|name| {
            let relation: Relation = read(&*name).unwrap();
            (name, relation.at_equality())
        });
        assert_eq!(in_code.collect::<Vec<_>>(), in_table);
    }

    #[test]
    fn a_relation_written_with_another_result_is_refused() {
        let json = r#"{"relation":"above","at_equality":"PASS"}"#;
        let refused = serde_json::from_str::<OfferedRelation>(json).unwrap_err();
        let error = RuleError::WrongEquality(Relation::Above).to_string();
        assert_eq!(error, "Above has another result at exact equality");
        assert_eq!(refused.to_string(), error);
    }

    #[test]
    fn a_parameter_takes_its_bounds_and_nothing_outside() {
        let int = ParamValue::Int;
        let number = |text| ParamValue::Decimal(decimal(text));
        let option = |text: &str| ParamValue::Choice(text.to_owned());
        let samples = [
            (
                whole_number(),
                vec![int(2), int(14), int(100)],
                vec![int(i64::MIN), int(1), int(101), int(i64::MAX)],
                "1 is outside the bounds 2 to 100",
            ),
            (
                decimal_number(),
                vec![number("-0.5"), number("0"), number("5")],
                vec![number("-5"), number("-0.500001"), number("5.000001")],
                "-0.500001 is outside the bounds -0.50 to 5.00",
            ),
            (
                choice(),
                vec![option("either"), option("plus")],
                // The text is no value.
                vec![option(""), option("minus"), option("Plus"), option("up")],
                "minus is not one of: either direction, up",
            ),
        ];
        for (allowed, inside, outside, shown) in &samples {
            for value in inside {
                assert_eq!(allowed.check(value), Ok(()));
            }
            for value in outside {
                let (value, allowed) = (value.clone(), allowed.clone());
                let refused = allowed.check(&value);
                assert_eq!(refused, Err(RuleError::OutOfBounds { value, allowed }));
            }
            let refused = allowed.check(&outside[1]).unwrap_err();
            assert_eq!(refused.to_string(), *shown);
            // A value of another type is refused, also when its number would fit.
            for value in [int(5), number("5"), option("5")] {
                let own = std::mem::discriminant(&value) == std::mem::discriminant(&inside[0]);
                let refused = allowed.check(&value) == Err(RuleError::WrongType);
                assert_eq!(refused, !own, "{value:?} for {allowed:?}");
            }
        }
        let error = RuleError::WrongType.to_string();
        assert_eq!(error, "the value is not of the parameter's type");
    }
}
