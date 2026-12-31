//! The manifest: every setting is declared once (18, REQ-CFG-001). What a setting is comes from the
//! tables of 18 and its words from `content/config/words.json`; `cargo xtask gen-config` makes the
//! module `manifest` from both.

mod manifest;

pub use manifest::*;

use crate::calendar::ClockTime;
use crate::contract::Right;
use crate::definition::{ScannerId, StrategyId};
use crate::enums::{Shield, closed_enum};
use crate::num::{Money, Pct, Px, Reading};
use crate::scope::{InstrumentId, VenueId};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::str::FromStr;
use std::time::Duration;

/// A value of a setting. The journal stores the position in this list, so a new kind goes at its
/// end. In JSON it is the value itself, which only the type of its setting can read back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub enum SettingValue {
    Flag(bool),
    /// A count, or a duration in the unit of the setting.
    Int(i64),
    Pct(Pct),
    Px(Px),
    /// In JSON its amount alone: a setting is in USD (REQ-A-016).
    Money(Money),
    Time(ClockTime),
    Text(String),
    List(Vec<String>),
    /// The setting has no value. It is said and never left out, and it is not zero.
    Unset,
}

impl fmt::Display for SettingValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Flag(flag) => flag.fmt(f),
            Self::Int(number) => number.fmt(f),
            Self::Pct(percent) => percent.fmt(f),
            Self::Px(price) => price.fmt(f),
            Self::Money(money) => f.write_str(&money.amount_text()),
            Self::Time(time) => time.fmt(f),
            Self::Text(text) => f.write_str(text),
            Self::List(items) => write!(f, "[{}]", items.join(", ")),
            Self::Unset => f.write_str("unset"),
        }
    }
}

impl Serialize for SettingValue {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        if !to.is_human_readable() {
            return Self::serialize(self, to);
        }
        match self {
            Self::Flag(flag) => to.serialize_bool(*flag),
            Self::Int(number) => to.serialize_i64(*number),
            Self::Pct(_) | Self::Px(_) | Self::Money(_) | Self::Time(_) | Self::Text(_) => {
                to.collect_str(self)
            }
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

/// A row of the manifest: the declaration of one setting, or of one for each item its id names.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    /// The dotted path. A part in braces stands for an item: `shield.{shield}.hard_stop_pct` is one
    /// setting for each shield.
    pub id: &'static str,
    /// The section of the Config page.
    pub section: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub level: Level,
    pub value_type: ValueType,
    /// Of a number, as the page shows it.
    pub unit: Option<&'static str>,
    /// Turns the stored number into the shown one.
    pub factor: Option<Reading>,
    pub scope: Scope,
    pub activation: Activation,
    pub ui_widget: Widget,
}

/// The type of a setting's value, with the bounds and the default of that type.
#[derive(Clone, Copy, Debug)]
pub enum ValueType {
    Flag(Shipped<bool>),
    Int(Range<i64>),
    /// Whole milliseconds, seconds and minutes.
    Ms(Range<i64>),
    Seconds(Range<i64>),
    Minutes(Range<i64>),
    Pct(Range<Pct>),
    Px(Range<Px>),
    Money(Range<Money>),
    /// A time of day in the zone that the setting `zone` holds.
    Time {
        zone: &'static str,
        default: Shipped<ClockTime>,
    },
    /// One of the texts `of`. The page shows its `words`, which stand in the same order.
    Choice {
        of: &'static [&'static str],
        words: &'static [&'static str],
        default: Shipped<&'static str>,
    },
    /// Any number of texts. `item` refuses one that cannot stand in the list.
    List {
        item: fn(&str) -> Result<(), ConfigError>,
        default: Shipped<&'static [&'static str]>,
    },
}

/// The bounds of a number, which are allowed values, and its default.
#[derive(Clone, Copy, Debug)]
pub struct Range<T: 'static> {
    pub min: T,
    /// `None`: there is no greatest value.
    pub max: Option<T>,
    pub default: Shipped<T>,
}

/// The value that Intellect ships.
#[derive(Clone, Copy, Debug)]
pub enum Shipped<T: 'static> {
    One(T),
    /// One for each item, under its text in the id. An item without one has no such setting: the
    /// VIX is not traded, so no setting asks whether it is tradeable.
    PerItem(&'static [(&'static str, T)]),
    /// No value, which the owner may choose as well: "or unset" in 18.
    Unset,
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
    /// The page shows the basic settings first (REQ-CFG-008).
    Level { Basic, Advanced }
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
}

/// What a part in braces of an id stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Instrument(InstrumentId),
    Venue(VenueId),
    Shield(Shield),
    Side(Right),
    VixBucket(VixBucket),
    /// `{lane}` in an id.
    Strategy(StrategyId),
    Scanner(ScannerId),
}

closed_enum! {
    /// The level of the VIX when a trade is entered. A value on a border is in the higher bucket.
    VixBucket {
        Under15 = "under_15",
        From15To20 = "15_to_20",
        From20To25 = "20_to_25",
        From25 = "from_25",
    }
}

impl VixBucket {
    pub fn of(level: Px) -> Self {
        match level.micros() {
            ..15_000_000 => Self::Under15,
            15_000_000..20_000_000 => Self::From15To20,
            20_000_000..25_000_000 => Self::From20To25,
            25_000_000.. => Self::From25,
        }
    }
}

/// As an id writes it (18, Manifest entry format).
impl fmt::Display for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Instrument(instrument) => instrument.fmt(f),
            Self::Venue(venue) => venue.fmt(f),
            Self::Shield(shield) => f.write_str(&shield.to_string().to_lowercase()),
            Self::Side(Right::Call) => f.write_str("call"),
            Self::Side(Right::Put) => f.write_str("put"),
            Self::VixBucket(bucket) => bucket.fmt(f),
            Self::Strategy(strategy) => strategy.fmt(f),
            Self::Scanner(scanner) => scanner.fmt(f),
        }
    }
}

/// The strategies and scanners that have settings of their own.
#[derive(Clone, Copy, Debug, Default)]
pub struct Defined<'a> {
    pub strategies: &'a [StrategyId],
    pub scanners: &'a [ScannerId],
}

impl Defined<'_> {
    /// The items that a part of an id stands for, `None` for a part that stands for itself.
    fn items(&self, part: &str) -> Option<Vec<Item>> {
        use InstrumentId::{Qqq, Spx, Spy, Vix};
        use VixBucket::{From15To20, From20To25, From25, Under15};
        Some(match part {
            "{instrument}" => [Spx, Spy, Qqq, Vix].map(Item::Instrument).into(),
            // The simulator is built in and has no settings of a venue.
            "{venue}" => [VenueId::Ibkr, VenueId::Tastytrade].map(Item::Venue).into(),
            "{shield}" => [Shield::Rapid, Shield::Day].map(Item::Shield).into(),
            "{side}" => [Right::Call, Right::Put].map(Item::Side).into(),
            "{bucket}" => [Under15, From15To20, From20To25, From25]
                .map(Item::VixBucket)
                .into(),
            "{lane}" => self
                .strategies
                .iter()
                .cloned()
                .map(Item::Strategy)
                .collect(),
            "{scanner}" => self.scanners.iter().cloned().map(Item::Scanner).collect(),
            _ => return None,
        })
    }
}

/// One setting. An id that no field has is refused: its instrument, its lane or the whole setting
/// does not exist.
#[derive(Clone, Debug)]
pub struct Field<'m> {
    /// The id of the entry with its items filled in, such as `shield.rapid.hard_stop_pct`.
    pub id: String,
    /// In the order of the id.
    pub items: Vec<Item>,
    pub entry: &'m Entry,
    pub default: SettingValue,
}

/// Every setting of a manifest, in its order.
pub fn fields<'m>(manifest: &'m [Entry], defined: &Defined<'_>) -> Vec<Field<'m>> {
    let fields = manifest.iter().flat_map(|entry| entry.fields(defined));
    fields.collect()
}

impl Entry {
    fn fields(&self, defined: &Defined<'_>) -> Vec<Field<'_>> {
        let mut named = vec![(self.id.to_owned(), Vec::new())];
        for part in self.id.split('.') {
            let Some(items) = defined.items(part) else {
                continue;
            };
            let filled = |(id, before): (String, Vec<Item>)| {
                let filled = items.iter().map(move |item| {
                    let mut named = before.clone();
                    named.push(item.clone());
                    (id.replace(part, &item.to_string()), named)
                });
                filled.collect::<Vec<_>>()
            };
            named = named.into_iter().flat_map(filled).collect();
        }
        let fields = named.into_iter().filter_map(|(id, items)| {
            let default = self.value_type.default(&items)?;
            Some(Field {
                id,
                items,
                entry: self,
                default,
            })
        });
        fields.collect()
    }

    /// The setting of a scanner or a strategy, once for all of them: its id has the braces and it
    /// has no items. `None` for a setting of the configuration.
    pub fn of_all_definitions(&self) -> Option<Field<'_>> {
        let of_a_definition = matches!(self.scope, Scope::Strategy | Scope::Scanner);
        let default = self.value_type.default(&[]).filter(|_| of_a_definition)?;
        Some(Field {
            id: self.id.to_owned(),
            items: Vec::new(),
            entry: self,
            default,
        })
    }
}

impl<T: Copy> Shipped<T> {
    /// The value for these items, `None` when they have no such setting.
    fn value(&self, items: &[Item], typed: impl Fn(T) -> SettingValue) -> Option<SettingValue> {
        match self {
            Self::One(value) => Some(typed(*value)),
            Self::PerItem(values) => {
                let named = |name: &str| items.iter().any(|item| item.to_string() == name);
                let found = values.iter().find(|(name, _)| named(name));
                found.map(|(_, value)| typed(*value))
            }
            Self::Unset => Some(SettingValue::Unset),
        }
    }
}

impl<T: Copy> Range<T> {
    /// `size` gives the number that is compared.
    fn check<N: PartialOrd>(
        &self,
        value: T,
        size: fn(T) -> N,
        typed: fn(T) -> SettingValue,
    ) -> Result<(), ConfigError> {
        let not_above = |max: T| size(value) <= size(max);
        if size(self.min) <= size(value) && self.max.is_none_or(not_above) {
            return Ok(());
        }
        Err(ConfigError::OutOfBounds {
            value: typed(value),
            min: typed(self.min),
            max: self.max.map(typed),
        })
    }
}

impl ValueType {
    fn default(&self, items: &[Item]) -> Option<SettingValue> {
        let list = |texts: &[&str]| texts.iter().map(|text| (*text).to_owned()).collect();
        match self {
            Self::Flag(default) => default.value(items, SettingValue::Flag),
            Self::Int(range) | Self::Ms(range) | Self::Seconds(range) | Self::Minutes(range) => {
                range.default.value(items, SettingValue::Int)
            }
            Self::Pct(range) => range.default.value(items, SettingValue::Pct),
            Self::Px(range) => range.default.value(items, SettingValue::Px),
            Self::Money(range) => range.default.value(items, SettingValue::Money),
            Self::Time { default, .. } => default.value(items, SettingValue::Time),
            Self::Choice { default, .. } => {
                default.value(items, |text| SettingValue::Text(text.to_owned()))
            }
            Self::List { default, .. } => {
                default.value(items, |texts| SettingValue::List(list(texts)))
            }
        }
    }

    /// The value that a text stands for, inside the bounds or not.
    pub fn read(&self, text: &str) -> Result<SettingValue, ConfigError> {
        match self {
            Self::Pct(_) => read(text).map(SettingValue::Pct),
            Self::Px(_) => read(text).map(SettingValue::Px),
            Self::Money(_) => Money::parse(text, "USD")
                .map(SettingValue::Money)
                .map_err(|error| ConfigError::unreadable(text, &error)),
            Self::Time { .. } => read(text).map(SettingValue::Time),
            Self::Choice { .. } => Ok(SettingValue::Text(text.to_owned())),
            Self::Flag(_)
            | Self::Int(_)
            | Self::Ms(_)
            | Self::Seconds(_)
            | Self::Minutes(_)
            | Self::List { .. } => Err(ConfigError::WrongType),
        }
    }
}

/// Reads a text as a `T`. A refusal has the words of `T` on what its texts look like.
pub fn read<T: FromStr<Err: fmt::Display>>(text: &str) -> Result<T, ConfigError> {
    text.parse()
        .map_err(|error| ConfigError::unreadable(text, &error))
}

impl Field<'_> {
    /// Refuses a value of another type or outside the bounds.
    pub fn check(&self, value: &SettingValue) -> Result<(), ConfigError> {
        match (&self.entry.value_type, value) {
            (_, SettingValue::Unset) if self.default == SettingValue::Unset => Ok(()),
            (ValueType::Flag(_), SettingValue::Flag(_))
            | (ValueType::Time { .. }, SettingValue::Time(_)) => Ok(()),
            (
                ValueType::Int(range)
                | ValueType::Ms(range)
                | ValueType::Seconds(range)
                | ValueType::Minutes(range),
                SettingValue::Int(number),
            ) => range.check(*number, |number| number, SettingValue::Int),
            (ValueType::Pct(range), SettingValue::Pct(percent)) => {
                range.check(*percent, Pct::micros, SettingValue::Pct)
            }
            (ValueType::Px(range), SettingValue::Px(price)) => {
                range.check(*price, Px::micros, SettingValue::Px)
            }
            (ValueType::Money(range), SettingValue::Money(money)) => {
                range.check(*money, Money::micros, SettingValue::Money)
            }
            (ValueType::Choice { of, .. }, SettingValue::Text(text)) => {
                if of.contains(&text.as_str()) {
                    return Ok(());
                }
                let value = text.clone();
                Err(ConfigError::NotAChoice { value, of })
            }
            (ValueType::List { item, .. }, SettingValue::List(texts)) => {
                texts.iter().try_for_each(|text| item(text))
            }
            _ => Err(ConfigError::WrongType),
        }
    }
}

/// Why a value of a setting was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigError {
    /// The value is of another type, or the setting needs one and it is unset.
    WrongType,
    /// The type of the setting, or of an item of its list, has no such text.
    Unreadable { text: String, problem: String },
    /// Without a `max` there is no greatest value.
    OutOfBounds {
        value: SettingValue,
        min: SettingValue,
        max: Option<SettingValue>,
    },
    NotAChoice {
        value: String,
        of: &'static [&'static str],
    },
}

impl ConfigError {
    fn unreadable(text: &str, problem: &dyn fmt::Display) -> Self {
        Self::Unreadable {
            text: text.to_owned(),
            problem: problem.to_string(),
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongType => f.write_str("the setting does not take such a value"),
            Self::Unreadable { text, problem } => write!(f, "{text}: {problem}"),
            Self::OutOfBounds {
                value,
                min,
                max: Some(max),
            } => write!(f, "{value} is outside the bounds {min} to {max}"),
            Self::OutOfBounds {
                value,
                min,
                max: None,
            } => write!(f, "{value} is below {min}"),
            Self::NotAChoice { value, of } => write!(f, "{value} is not one of: {}", of.join(", ")),
        }
    }
}

impl Error for ConfigError {}

// How `Settings::of` reads a value of a version, by the type of its setting.

fn whole(values: &BTreeMap<String, SettingValue>, id: &str) -> Option<u64> {
    match values.get(id)? {
        SettingValue::Int(number) => u64::try_from(*number).ok(),
        _ => None,
    }
}

fn count(values: &BTreeMap<String, SettingValue>, id: &str) -> Option<u32> {
    whole(values, id).and_then(|number| u32::try_from(number).ok())
}

fn millis(values: &BTreeMap<String, SettingValue>, id: &str) -> Option<Duration> {
    whole(values, id).map(Duration::from_millis)
}

fn seconds(values: &BTreeMap<String, SettingValue>, id: &str) -> Option<Duration> {
    whole(values, id).map(Duration::from_secs)
}

/// The simulator has no such setting (`Defined::items`), so it has no value here.
fn seconds_by_venue(
    values: &BTreeMap<String, SettingValue>,
    id: &str,
) -> Option<[(VenueId, Duration); 2]> {
    let of = |venue: VenueId| {
        let id = id.replace("{venue}", &venue.to_string());
        Some((venue, seconds(values, &id)?))
    };
    Some([of(VenueId::Ibkr)?, of(VenueId::Tastytrade)?])
}

fn minutes(values: &BTreeMap<String, SettingValue>, id: &str) -> Option<Duration> {
    let seconds = whole(values, id)?.checked_mul(60)?;
    Some(Duration::from_secs(seconds))
}

fn percent(values: &BTreeMap<String, SettingValue>, id: &str) -> Option<Pct> {
    match values.get(id)? {
        SettingValue::Pct(percent) => Some(*percent),
        _ => None,
    }
}

fn choice(values: &BTreeMap<String, SettingValue>, id: &str) -> Option<String> {
    match values.get(id)? {
        SettingValue::Text(text) => Some(text.clone()),
        _ => None,
    }
}

/// The value of each shield in a setting that names one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PerShield<T> {
    pub rapid: T,
    pub day: T,
}

impl<T> PerShield<T> {
    pub const fn of(&self, shield: Shield) -> &T {
        match shield {
            Shield::Rapid => &self.rapid,
            Shield::Day => &self.day,
        }
    }
}

fn per_shield<T>(
    values: &BTreeMap<String, SettingValue>,
    id: &str,
    read: fn(&BTreeMap<String, SettingValue>, &str) -> Option<T>,
) -> Option<PerShield<T>> {
    let of = |shield| {
        read(
            values,
            &id.replace("{shield}", &Item::Shield(shield).to_string()),
        )
    };
    Some(PerShield {
        rapid: of(Shield::Rapid)?,
        day: of(Shield::Day)?,
    })
}

fn flag(values: &BTreeMap<String, SettingValue>, id: &str) -> Option<bool> {
    match values.get(id)? {
        SettingValue::Flag(flag) => Some(*flag),
        _ => None,
    }
}

fn amount(values: &BTreeMap<String, SettingValue>, id: &str) -> Option<Money> {
    amount_or_unset(values, id)?
}

/// `Some(None)`: the owner has set no amount.
fn amount_or_unset(values: &BTreeMap<String, SettingValue>, id: &str) -> Option<Option<Money>> {
    match values.get(id)? {
        SettingValue::Money(amount) => Some(Some(*amount)),
        SettingValue::Unset => Some(None),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::num::CurrencyCode;
    use crate::stored::is_its_sample;

    const SPEC: &str = include_str!("../../../docs/spec/interface/18-config-manifest.md");

    /// The heading above each row whose first cell is `key`, and the cells of the row.
    fn rows(key: &str) -> impl Iterator<Item = (&'static str, Vec<&'static str>)> {
        let start = format!("| `{key}` |");
        let rows: Vec<_> = SPEC.match_indices(&start).map(|(at, _)| at).collect();
        rows.into_iter().map(|at| {
            let (above, from_row) = SPEC.split_at(at);
            let heading = above.lines().rfind(|line| line.starts_with("## ")).unwrap();
            let cells = from_row.lines().next().unwrap().trim_matches('|');
            let cells = cells.split('|').map(str::trim).collect();
            (heading.trim_start_matches("## "), cells)
        })
    }

    /// Where 18 gives the words of a setting, its table has these three columns.
    fn is_of_the_words(cells: &[&str]) -> bool {
        cells.len() == 3
    }

    /// The one row of `key` that says what it is.
    fn row(key: &str) -> (&'static str, Vec<&'static str>) {
        let mut rows = rows(key).filter(|(_, cells)| !is_of_the_words(cells));
        let row = rows.next().unwrap();
        assert!(rows.next().is_none(), "two rows of {key}");
        row
    }

    #[test]
    fn t_cfg_001_the_words_that_18_writes_out_are_those_of_the_setting() {
        let mut found = 0;
        for entry in MANIFEST {
            let of_it = rows(entry.id).map(|(_, cells)| cells);
            for cells in of_it.filter(|cells| is_of_the_words(cells)) {
                assert_eq!([entry.label, entry.help], cells[1..], "{}", entry.id);
                found += 1;
            }
        }
        assert_eq!(found, 2);
    }

    /// Reads the cells by itself: the generator, which wrote the manifest from them, is not asked.
    #[test]
    fn t_cfg_001_every_setting_of_the_manifest_is_its_row_of_18() {
        /// What stands before the remark of a cell.
        fn first(text: &str) -> &str {
            let end = text.find([';', ' ']).unwrap_or(text.len());
            text[..end].trim_end_matches([',', '.'])
        }
        fn numbers<T>(range: Range<T>, cells: &[&str], read: fn(&str) -> Option<T>)
        where
            T: Copy + PartialEq + fmt::Debug,
        {
            // 18 writes a minus as people do.
            let number = |text: &str| read(&text.replace(',', "").replace('−', "-")).unwrap();
            let (min, max) = match first(cells[3]).split_once('–') {
                Some((min, max)) => (number(min), Some(number(max))),
                None if cells[3].starts_with("≥ 0") => (number("0"), None),
                None => {
                    // The least amount above zero is one cent, and the least count is one.
                    assert!(cells[3].starts_with("> 0"), "{}", cells[3]);
                    let is_money = cells[1].starts_with("money");
                    (number(if is_money { "0.01" } else { "1" }), None)
                }
            };
            assert_eq!((range.min, range.max), (min, max));
            match range.default {
                Shipped::One(default) => assert_eq!(default, number(first(cells[2]))),
                Shipped::Unset => assert_eq!(cells[2], "unset"),
                Shipped::PerItem(values) if cells[2].contains(" / ") => {
                    let written = cells[2].split(" / ").map(number);
                    let written = ["rapid", "day"].into_iter().zip(written);
                    assert!(values.iter().copied().eq(written));
                }
                Shipped::PerItem(values) => {
                    let written = cells[2].split(", ").map(|one| {
                        let (value, name) = one.split_once(" (").unwrap();
                        (name.trim_end_matches(')').to_lowercase(), number(value))
                    });
                    let values = values
                        .iter()
                        .map(|(name, value)| ((*name).to_owned(), *value));
                    assert!(values.eq(written));
                }
            }
        }
        fn plain<T: FromStr>(text: &str) -> Option<T> {
            text.parse().ok()
        }
        for entry in MANIFEST {
            let (section, cells) = row(entry.id);
            assert_eq!(entry.section, section);
            let written_type = match entry.value_type {
                ValueType::Int(range) => {
                    numbers(range, &cells, plain);
                    "int"
                }
                ValueType::Ms(range) => {
                    numbers(range, &cells, plain);
                    "ms"
                }
                ValueType::Seconds(range) => {
                    numbers(range, &cells, plain);
                    "seconds"
                }
                ValueType::Pct(range) => {
                    numbers(range, &cells, plain);
                    "pct"
                }
                ValueType::Choice { of, default, .. } => {
                    assert!(matches!(default, Shipped::One(it) if it == cells[2]));
                    assert_eq!(of.join("/"), cells[3]);
                    "enum"
                }
                ValueType::Money(range) => {
                    numbers(range, &cells, |text| Money::parse(text, "USD").ok());
                    match range.default {
                        Shipped::Unset => "money or unset",
                        _ => "money",
                    }
                }
                ValueType::Flag(Shipped::One(default)) => {
                    assert_eq!(default.to_string(), cells[2]);
                    "bool"
                }
                ValueType::Flag(Shipped::PerItem([("rapid", rapid), ("day", day)])) => {
                    assert_eq!(format!("{rapid} / {day}"), cells[2]);
                    "bool"
                }
                ValueType::Minutes(range) => {
                    numbers(range, &cells, plain);
                    "minutes"
                }
                ValueType::Px(range) => {
                    numbers(range, &cells, plain);
                    "px"
                }
                _ => panic!(
                    "{}: the first setting of its type is compared here",
                    entry.id
                ),
            };
            // The cell of one type also says from what its minutes count.
            let (cell, _) = cells[1].split_once(" before ").unwrap_or((cells[1], ""));
            assert_eq!(written_type, cell, "{}", entry.id);
            let activation = cells[4].replace('_', "");
            assert!(activation.eq_ignore_ascii_case(&format!("{:?}", entry.activation)));
            let scope = match entry.id.split('.').nth(1) {
                Some("{lane}") => Scope::Strategy,
                Some("{scanner}") => Scope::Scanner,
                Some("{venue}") => Scope::Venue,
                _ => Scope::Global,
            };
            assert_eq!(entry.scope, scope, "{}", entry.id);
        }
        let mut ids: Vec<_> = MANIFEST.iter().map(|entry| entry.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), MANIFEST.len());
    }

    #[test]
    fn the_values_of_a_version_are_read_as_their_types() {
        use SettingValue::{Flag, Int, Pct as Percent, Text, Unset};
        const fn each<T>(rapid: T, day: T) -> PerShield<T> {
            PerShield { rapid, day }
        }
        let minutes = |minutes: u64| Duration::from_secs(minutes * 60);
        let shipped: BTreeMap<_, _> = fields(MANIFEST, &Defined::default())
            .into_iter()
            .map(|field| (field.id, field.default))
            .collect();
        let settings = Settings {
            journal_hang_limit_ms: Duration::from_secs(1),
            md_exec_quote_max_age_ms: Duration::from_secs(2),
            md_history_entry_gate_coverage_pct: pct(10_000),
            market_feed_stale_s: Duration::from_secs(15),
            market_feed_down_s: Duration::from_secs(60),
            market_option_bar_sessions: 10,
            studio_max_conditions_per_scanner: 12,
            studio_max_group_depth: 3,
            shield_hard_stop_pct: each(pct(20), pct(60)),
            shield_time_stop_minutes: each(minutes(6), minutes(15)),
            shield_time_stop_trail_pct: each(pct(3), pct(5)),
            shield_time_stop_negative_trail_pct: each(pct(1), pct(2)),
            shield_time_stop_extension_minutes: each(minutes(2), minutes(5)),
            shield_extension_loss_enabled: each(false, false),
            shield_extension_loss_pct: each(pct(6), pct(8)),
            shield_soft_stop_enabled: each(false, true),
            shield_soft_stop_pct: each(pct(25), pct(30)),
            shield_soft_stop_modify_pct: each(pct(20), pct(25)),
            shield_max_hold_minutes: each(minutes(10), minutes(60)),
            shield_max_hold_action: each("market_sell".to_owned(), "market_sell".to_owned()),
            shield_max_hold_custom_pct: each(pct(0), pct(0)),
            shield_stale_sell_enabled: each(false, true),
            shield_stale_sell_gap_pct: each(pct(20), pct(20)),
            shield_fresh_bid_max_age_s: Duration::from_secs(15),
            ladder_ticks_below_bid: 2,
            ladder_rung_interval_ms: 1_000,
            ladder_reprices: 3,
            risk_per_trade_risk_pct: pct(100),
            risk_capital_cap: None,
            risk_size_on_full_premium: true,
            risk_max_position_cost_pct: pct(2_000),
            risk_intent_ttl_ms: Duration::from_secs(2),
            risk_max_daily_loss_owner: usd(100_000),
            risk_max_daily_loss_account: usd(0),
            risk_max_open_positions: 5,
            risk_max_qty_per_contract: 50,
            risk_max_orders_per_second: 5,
            risk_fat_finger_pct: pct(20),
            expiry_liquidation_offset_min: minutes(15),
            venue_account_summary_max_age_s: [
                (VenueId::Ibkr, Duration::from_secs(200)),
                (VenueId::Tastytrade, Duration::from_secs(30)),
            ],
            trade_cancel_entry_remainder_on_flat: true,
            sim_slippage_ticks: 1,
            sim_latency_ms: Duration::from_millis(250),
            backups_keep: 14,
            owner_session_hours: 12,
            manual_preflight_token_ttl_s: Duration::from_secs(10),
        };
        assert_eq!(Settings::of(&shipped), Some(settings.clone()));
        assert_eq!(LANE_VOG_MIN_BARS, 200);
        assert_eq!(LANE_COOLDOWN_MINUTES, Duration::from_secs(15 * 60));
        assert_eq!(OSS_PRICE_MIN, px(250));
        // The value of a scanner or a strategy is in the version of its definition. One setting has
        // a value for each of the two brokers, and 15 have one for each of the two shields.
        let of_a_definition = |entry: &&Entry| entry.of_all_definitions().is_some();
        let of_definitions = MANIFEST.iter().filter(of_a_definition).count();
        assert_eq!(of_definitions, 14);
        assert_eq!(shipped.len(), MANIFEST.len() - of_definitions + 1 + 15);
        for (id, shipped_value) in &shipped {
            let mut values = shipped.clone();
            values.remove(id);
            assert_eq!(Settings::of(&values), None, "{id}");
            let other = match shipped_value {
                Int(_) => vec![Flag(true), Int(-1), Percent(pct(100)), Unset],
                SettingValue::Money(_) => vec![Int(100), Unset],
                Flag(_) => vec![Int(1), Text("true".to_owned())],
                Text(_) => vec![Int(1), Flag(true)],
                _ => vec![Int(100)],
            };
            for value in other {
                values.insert(id.clone(), value);
                assert_eq!(Settings::of(&values), None, "{id}");
            }
        }
        let mut values = shipped;
        let cap = SettingValue::Money(usd(250_000));
        values.insert("risk.capital_cap".to_owned(), cap);
        let with_a_cap = Settings {
            risk_capital_cap: Some(usd(250_000)),
            ..settings
        };
        assert_eq!(Settings::of(&values), Some(with_a_cap));
        values.insert("backups.keep".to_owned(), Int(1 << 32));
        assert_eq!(Settings::of(&values), None);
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
        // Its row has the keys of the words file together.
        let levels: Vec<_> = Level::ALL.iter().map(|v| name(v).to_lowercase()).collect();
        assert!(SPEC.contains(&format!("the explanation, `{}` (", levels.join("` or `"))));
    }

    #[test]
    fn a_duration_is_a_whole_number_inside_its_bounds() {
        let range = Range {
            min: 5,
            max: Some(60),
            default: Shipped::One(15),
        };
        let manifest = [ValueType::Ms, ValueType::Seconds, ValueType::Minutes]
            .map(|value_type| entry("wait", value_type(range)));
        for field in fields(&manifest, &Defined::default()) {
            assert_eq!(field.default, SettingValue::Int(15));
            assert_eq!(field.check(&SettingValue::Int(60)), Ok(()));
            let refused = field.check(&SettingValue::Int(61)).unwrap_err();
            assert_eq!(refused.to_string(), "61 is outside the bounds 5 to 60");
            let text = SettingValue::Text("15".to_owned());
            assert_eq!(field.check(&text), Err(ConfigError::WrongType));
            let read = field.entry.value_type.read("15");
            assert_eq!(read, Err(ConfigError::WrongType));
        }
    }

    #[test]
    fn a_vix_on_a_border_is_in_the_higher_bucket() {
        use VixBucket::{From15To20, From20To25, From25, Under15};
        for (level, bucket) in [
            ("14.999999", Under15),
            ("15", From15To20),
            ("19.999999", From15To20),
            ("20", From20To25),
            ("24.999999", From20To25),
            ("25", From25),
        ] {
            assert_eq!(VixBucket::of(level.parse().unwrap()), bucket, "{level}");
        }
    }

    #[test]
    fn no_change_of_a_setting_reaches_an_open_trade() {
        let (_, cells) = row("affects_open_trades");
        assert!(cells[1].starts_with(&format!("Always `{}`", Entry::AFFECTS_OPEN_TRADES)));
    }

    #[test]
    fn a_value_is_accepted_from_the_least_to_the_greatest_and_not_outside() {
        let fields = fields(MANIFEST, &Defined::default());
        let keep = fields.iter().find(|field| field.id == "backups.keep");
        let keep = keep.unwrap();
        assert_eq!(keep.default, SettingValue::Int(14));
        for inside in [3, 14, 90] {
            assert_eq!(keep.check(&SettingValue::Int(inside)), Ok(()));
        }
        for value in [i64::MIN, -14, 0, 2, 91, i64::MAX].map(SettingValue::Int) {
            let refused = ConfigError::OutOfBounds {
                value: value.clone(),
                min: SettingValue::Int(3),
                max: Some(SettingValue::Int(90)),
            };
            assert_eq!(keep.check(&value), Err(refused));
        }
        let shown = keep.check(&SettingValue::Int(2)).unwrap_err().to_string();
        assert_eq!(shown, "2 is outside the bounds 3 to 90");
    }

    const fn entry(id: &'static str, value_type: ValueType) -> Entry {
        Entry {
            id,
            section: "",
            label: "",
            help: "",
            level: Level::Basic,
            value_type,
            unit: None,
            factor: None,
            scope: Scope::Global,
            activation: Activation::Hot,
            ui_widget: Widget::Number,
        }
    }

    const fn pct(hundredths: i64) -> Pct {
        Pct::from_micros(hundredths * 10_000)
    }

    const fn px(cents: i64) -> Px {
        Px::from_micros(cents * 10_000)
    }

    const fn usd(cents: i128) -> Money {
        Money::from_micros(cents * 10_000, CurrencyCode::Usd)
    }

    /// Every type, and every part in braces.
    const EVERY_KIND: &[Entry] = &[
        entry(
            "instrument.{instrument}.tradeable",
            ValueType::Flag(Shipped::PerItem(&[
                ("SPX", true),
                ("SPY", true),
                ("QQQ", false),
            ])),
        ),
        entry(
            "venue.{venue}.wait",
            ValueType::Int(Range {
                min: 1,
                max: None,
                default: Shipped::PerItem(&[("tastytrade", 5), ("ibkr", 3)]),
            }),
        ),
        entry(
            "shield.{shield}.stop",
            ValueType::Pct(Range {
                min: pct(-1),
                max: Some(pct(99)),
                default: Shipped::PerItem(&[("rapid", pct(20)), ("day", pct(60))]),
            }),
        ),
        entry(
            "scanner.{scanner}.price",
            ValueType::Px(Range {
                min: px(5),
                max: Some(px(10_000)),
                default: Shipped::One(px(250)),
            }),
        ),
        entry(
            "cap",
            ValueType::Money(Range {
                min: usd(1),
                max: Some(usd(100_000_000)),
                default: Shipped::Unset,
            }),
        ),
        entry(
            "daily",
            ValueType::Time {
                zone: "zone",
                default: Shipped::One(ClockTime::from_minutes(17 * 60 + 30)),
            },
        ),
        entry(
            "lane.{lane}.only_if.{side}",
            ValueType::Choice {
                of: &["OFF", "STRICT"],
                words: &["Off", "Strict"],
                default: Shipped::One("OFF"),
            },
        ),
        entry(
            "lane.{lane}.scanners",
            ValueType::List {
                item: |text| read::<ScannerId>(text).map(drop),
                default: Shipped::One(&["dip", "rip"]),
            },
        ),
        entry("vix.{bucket}", ValueType::Flag(Shipped::Unset)),
        entry(
            "instrument.{instrument}.on",
            ValueType::Flag(Shipped::One(true)),
        ),
        entry("venue.{venue}.on", ValueType::Flag(Shipped::One(true))),
    ];

    /// The settings of `EVERY_KIND` with two strategies and a scanner.
    fn every_kind() -> Vec<Field<'static>> {
        let strategies = ["first", "second"].map(|id| id.parse().unwrap());
        let scanners = ["dip".parse().unwrap()];
        let defined = Defined {
            strategies: &strategies,
            scanners: &scanners,
        };
        fields(EVERY_KIND, &defined)
    }

    fn kind(id: &str) -> Field<'static> {
        let found = every_kind().into_iter().find(|field| field.id == id);
        found.unwrap_or_else(|| panic!("{id}"))
    }

    fn list(texts: &[&str]) -> SettingValue {
        SettingValue::List(texts.iter().map(|text| (*text).to_owned()).collect())
    }

    #[test]
    fn a_setting_stands_once_for_each_item_of_its_id_with_the_default_of_the_item() {
        use SettingValue::{Flag, Int, Unset};
        let instrument = |id: &str| vec![Item::Instrument(id.parse().unwrap())];
        let venue = |id: &str| vec![Item::Venue(id.parse().unwrap())];
        let lane = |id: &str| Item::Strategy(id.parse().unwrap());
        let off = SettingValue::Text("OFF".to_owned());
        let expected = [
            ("instrument.SPX.tradeable", instrument("SPX"), Flag(true)),
            ("instrument.SPY.tradeable", instrument("SPY"), Flag(true)),
            // The VIX is not in the list of the defaults, so it has no such setting.
            ("instrument.QQQ.tradeable", instrument("QQQ"), Flag(false)),
            ("venue.ibkr.wait", venue("ibkr"), Int(3)),
            ("venue.tastytrade.wait", venue("tastytrade"), Int(5)),
            (
                "shield.rapid.stop",
                vec![Item::Shield(Shield::Rapid)],
                SettingValue::Pct(pct(20)),
            ),
            (
                "shield.day.stop",
                vec![Item::Shield(Shield::Day)],
                SettingValue::Pct(pct(60)),
            ),
            (
                "scanner.dip.price",
                vec![Item::Scanner("dip".parse().unwrap())],
                SettingValue::Px(px(250)),
            ),
            ("cap", vec![], Unset),
            (
                "daily",
                vec![],
                SettingValue::Time("17:30".parse().unwrap()),
            ),
            (
                "lane.first.only_if.call",
                vec![lane("first"), Item::Side(Right::Call)],
                off.clone(),
            ),
            (
                "lane.first.only_if.put",
                vec![lane("first"), Item::Side(Right::Put)],
                off.clone(),
            ),
            (
                "lane.second.only_if.call",
                vec![lane("second"), Item::Side(Right::Call)],
                off.clone(),
            ),
            (
                "lane.second.only_if.put",
                vec![lane("second"), Item::Side(Right::Put)],
                off,
            ),
            (
                "lane.first.scanners",
                vec![lane("first")],
                list(&["dip", "rip"]),
            ),
            (
                "lane.second.scanners",
                vec![lane("second")],
                list(&["dip", "rip"]),
            ),
            (
                "vix.under_15",
                vec![Item::VixBucket(VixBucket::Under15)],
                Unset,
            ),
            (
                "vix.15_to_20",
                vec![Item::VixBucket(VixBucket::From15To20)],
                Unset,
            ),
            (
                "vix.20_to_25",
                vec![Item::VixBucket(VixBucket::From20To25)],
                Unset,
            ),
            (
                "vix.from_25",
                vec![Item::VixBucket(VixBucket::From25)],
                Unset,
            ),
            ("instrument.SPX.on", instrument("SPX"), Flag(true)),
            ("instrument.SPY.on", instrument("SPY"), Flag(true)),
            ("instrument.QQQ.on", instrument("QQQ"), Flag(true)),
            ("instrument.VIX.on", instrument("VIX"), Flag(true)),
            ("venue.ibkr.on", venue("ibkr"), Flag(true)),
            ("venue.tastytrade.on", venue("tastytrade"), Flag(true)),
        ];
        let fields = every_kind();
        let found = fields.iter().map(|field| {
            (
                field.id.as_str(),
                field.items.clone(),
                field.default.clone(),
            )
        });
        assert_eq!(found.collect::<Vec<_>>(), expected);
        for field in &fields {
            assert_eq!(field.check(&field.default), Ok(()), "{}", field.id);
        }
    }

    /// The generator knows no crate of the engine, so it has a list of its own.
    #[test]
    fn the_items_of_a_part_in_braces_are_those_of_the_generator() {
        let generator = include_str!("../../../xtask/src/settings/table.rs");
        for part in [
            "{instrument}",
            "{venue}",
            "{shield}",
            "{side}",
            "{bucket}",
            "{lane}",
            "{scanner}",
        ] {
            let items = Defined::default().items(part).unwrap();
            let items: Vec<_> = items.iter().map(ToString::to_string).collect();
            let line = format!("\n    ({part:?}, &{items:?}),\n");
            assert!(generator.contains(&line), "{line}");
        }
    }

    #[test]
    fn a_strategy_or_a_scanner_that_nobody_named_has_no_setting() {
        let named =
            |fields: Vec<Field<'_>>| fields.into_iter().map(|field| field.id).collect::<Vec<_>>();
        let known = named(every_kind());
        for unknown in [
            "lane.third.scanners",
            "scanner.rip.price",
            "instrument.IWM.on",
            "instrument.spx.on",
            "instrument.VIX.tradeable",
            "venue.sim.on",
            "shield.RAPID.stop",
            "lane.first.only_if.C",
            "lane.{lane}.scanners",
            "vix.30_to_40",
            "other",
            "",
        ] {
            assert!(!known.iter().any(|id| id == unknown), "{unknown}");
        }
        let nobody = named(fields(EVERY_KIND, &Defined::default()));
        assert_eq!(nobody.len(), known.len() - 7);
        assert!(
            !nobody
                .iter()
                .any(|id| id.starts_with("lane") || id.starts_with("scanner"))
        );
    }

    #[test]
    fn each_type_refuses_a_value_outside_its_bounds_and_names_them() {
        use SettingValue::{Flag, Int, Text, Time};
        let minutes = |minutes| Time(ClockTime::from_minutes(minutes));
        let [pct, px] = [
            |cents| SettingValue::Pct(pct(cents)),
            |cents| SettingValue::Px(px(cents)),
        ];
        let usd = |cents| SettingValue::Money(usd(cents));
        let text = |text: &str| Text(text.to_owned());
        for (id, inside, outside) in [
            ("instrument.VIX.on", vec![Flag(true), Flag(false)], vec![]),
            (
                "venue.ibkr.wait",
                vec![Int(1), Int(i64::MAX)],
                vec![(Int(0), "0 is below 1"), (Int(-7), "-7 is below 1")],
            ),
            (
                "shield.day.stop",
                vec![pct(-1), pct(0), pct(99)],
                vec![
                    (pct(-2), "-0.02 is outside the bounds -0.01 to 0.99"),
                    (pct(100), "1.00 is outside the bounds -0.01 to 0.99"),
                ],
            ),
            (
                "scanner.dip.price",
                vec![px(5), px(10_000)],
                vec![
                    (px(4), "0.04 is outside the bounds 0.05 to 100.00"),
                    (px(10_001), "100.01 is outside the bounds 0.05 to 100.00"),
                ],
            ),
            (
                "cap",
                vec![usd(1), usd(100_000_000), SettingValue::Unset],
                vec![
                    (usd(0), "0.00 is outside the bounds 0.01 to 1000000.00"),
                    (
                        usd(100_000_001),
                        "1000000.01 is outside the bounds 0.01 to 1000000.00",
                    ),
                ],
            ),
            ("daily", vec![minutes(0), minutes(1439)], vec![]),
            (
                "lane.first.only_if.put",
                vec![text("OFF"), text("STRICT")],
                vec![
                    (text("off"), "off is not one of: OFF, STRICT"),
                    (text(""), " is not one of: OFF, STRICT"),
                ],
            ),
            (
                "lane.first.scanners",
                vec![list(&[]), list(&["dip"])],
                vec![(
                    list(&["dip", "DIP"]),
                    "DIP: the id is not 3 to 40 characters of a-z, 0-9 and _ that start with a \
                     letter",
                )],
            ),
        ] {
            let field = kind(id);
            for value in inside {
                assert_eq!(field.check(&value), Ok(()), "{id} {value}");
            }
            for (value, refusal) in outside {
                assert_eq!(
                    field.check(&value).unwrap_err().to_string(),
                    refusal,
                    "{id}"
                );
            }
        }
    }

    /// One value of each kind, in the order of `SettingValue`, with the bytes of the journal, the
    /// JSON and the text that a person reads.
    fn one_of_each() -> [(SettingValue, [&'static str; 3]); 9] {
        let time = SettingValue::Time("17:30".parse().unwrap());
        let text = SettingValue::Text("BID".to_owned());
        let money = SettingValue::Money(usd(100_000));
        [
            (SettingValue::Flag(true), ["0001", "true", "true"]),
            (SettingValue::Int(-2), ["0103", "-2", "-2"]),
            (
                SettingValue::Pct(pct(25)),
                ["02a0c21e", r#""0.25""#, "0.25"],
            ),
            (
                SettingValue::Px(px(250)),
                ["03c096b102", r#""2.50""#, "2.50"],
            ),
            (money, ["0480a8d6b90700", r#""1000.00""#, "1000.00"]),
            (time, ["050531373a3330", r#""17:30""#, "17:30"]),
            (text, ["0603424944", r#""BID""#, "BID"]),
            (
                list(&["a", "b"]),
                ["070201610162", r#"["a","b"]"#, "[a, b]"],
            ),
            (SettingValue::Unset, ["08", "null", "unset"]),
        ]
    }

    #[test]
    fn a_value_keeps_its_place_in_the_journal_and_is_plain_in_json_and_for_a_person() {
        for (value, [bytes, json, shown]) in one_of_each() {
            is_its_sample(&value, bytes);
            assert_eq!(value.to_string(), shown);
            assert_eq!(serde_json::to_string(&value).unwrap(), json);
            let error = serde_json::from_str::<SettingValue>(json).unwrap_err();
            assert!(
                error
                    .to_string()
                    .starts_with("a setting in JSON does not say its type")
            );
        }
    }

    #[test]
    fn a_value_of_another_type_is_refused() {
        let ids = [
            "instrument.VIX.on",
            "venue.ibkr.wait",
            "shield.day.stop",
            "scanner.dip.price",
            "cap",
            "daily",
            "lane.first.only_if.put",
            "lane.first.scanners",
        ];
        for (place, id) in ids.into_iter().enumerate() {
            for (other, (value, ..)) in one_of_each().into_iter().enumerate() {
                let refused = kind(id).check(&value) == Err(ConfigError::WrongType);
                // Only `cap` has no default and so may be unset.
                let takes = other == place || (id == "cap" && value == SettingValue::Unset);
                assert_eq!(refused, !takes, "{id} {value}");
            }
        }
        let shown = ConfigError::WrongType.to_string();
        assert_eq!(shown, "the setting does not take such a value");
    }

    #[test]
    fn a_text_is_read_as_the_type_of_the_setting_says() {
        let number = "the text is not a number of the expected form";
        let decimals = "the number has more than six decimals";
        let time = "the time of day is not HH:MM, from 00:00 to 23:59";
        for (id, text, value, refused, problem) in [
            (
                "shield.day.stop",
                "0.250",
                SettingValue::Pct(pct(25)),
                "25%",
                number,
            ),
            (
                "shield.day.stop",
                "7",
                SettingValue::Pct(pct(700)),
                "0.1234567",
                decimals,
            ),
            (
                "scanner.dip.price",
                "2.5",
                SettingValue::Px(px(250)),
                "$2.50",
                number,
            ),
            (
                "cap",
                "1000",
                SettingValue::Money(usd(100_000)),
                "1,000",
                number,
            ),
            (
                "daily",
                "09:35",
                SettingValue::Time(ClockTime::from_minutes(575)),
                "24:00",
                time,
            ),
        ] {
            let value_type = &kind(id).entry.value_type;
            assert_eq!(value_type.read(text), Ok(value));
            let refusal = value_type.read(refused).unwrap_err().to_string();
            assert_eq!(refusal, format!("{refused}: {problem}"));
        }
        // Which texts are a choice, `check` says.
        let choice = kind("lane.first.only_if.put");
        assert_eq!(
            choice.entry.value_type.read("x"),
            Ok(SettingValue::Text("x".to_owned()))
        );
        for id in [
            "instrument.VIX.on",
            "venue.ibkr.wait",
            "lane.first.scanners",
        ] {
            let read = kind(id).entry.value_type.read("1");
            assert_eq!(read, Err(ConfigError::WrongType), "{id}");
        }
    }
}
