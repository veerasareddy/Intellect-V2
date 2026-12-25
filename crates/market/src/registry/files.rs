//! Reads the files of `content/`. A file that is wrong is refused with its name, the line and the
//! reason.

mod fees;

use super::{Instrument, InstrumentKind, TradingHours, clocks, day, moment};
use fees::Fees;
use intellect_core::calendar::{
    Calendar, ClockTime, EarlyClose, Hours, Session, SessionDate, Span, ZoneName,
};
use intellect_core::contract::{ExerciseStyle, Settlement, TickGrid, TickTier};
use intellect_core::num::{CurrencyCode, Multiplier, Px};
use intellect_core::scope::{InstrumentId, OptionClass, UnderlyingId};
use intellect_core::time::TsNs;
use jiff::civil::{Date, Weekday};
use jiff::tz::TimeZone;
use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::iter;
use std::num::NonZeroU32;
use std::ops::{Range, RangeInclusive};
use std::str::FromStr;
use toml::Spanned;

macro_rules! shipped {
    ($($name:literal),+ $(,)?) => {
        &[$(($name, include_str!(concat!("../../../../", $name)))),+]
    };
}

/// The files that ship inside the app, each with its name.
pub(super) const SHIPPED: &[(&str, &str)] = shipped![
    "content/calendars/cboe_index_options.toml",
    "content/calendars/us_equity_options.toml",
    "content/fees/ibkr.toml",
    "content/fees/tastytrade.toml",
    "content/instruments/qqq.toml",
    "content/instruments/spx.toml",
    "content/instruments/spy.toml",
    "content/instruments/vix.toml",
];

/// Why the files of `content/` were refused. The engine does not start with such a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegistryError {
    NoFile {
        file: String,
    },
    /// What stands at this line, counted from 1, cannot be right.
    Refused {
        file: String,
        line: usize,
        reason: String,
    },
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoFile { file } => write!(f, "there is no file {file}"),
            Self::Refused { file, line, reason } => write!(f, "{file}, line {line}: {reason}"),
        }
    }
}

impl Error for RegistryError {}

type Read<T> = Result<T, RegistryError>;

/// What the files say of one instrument.
#[derive(Debug)]
pub(super) struct Entry {
    pub(super) instrument: Instrument,
    pub(super) calendar: Calendar,
    /// The clocks of the calendar's zone.
    pub(super) clocks: TimeZone,
    /// The first moment of the calendar's first day.
    pub(super) begins: TsNs,
    pub(super) sessions: BTreeMap<SessionDate, Session>,
    /// The versions of a class rise from 1 without a gap.
    pub(super) series: Vec<SeriesRecord>,
    /// The VIX has none.
    pub(super) fees: Option<Fees>,
}

/// One version of the facts of a class, for its expiries from a date on.
#[derive(Debug)]
pub(super) struct SeriesRecord {
    pub(super) class: OptionClass,
    pub(super) version: NonZeroU32,
    pub(super) from: SessionDate,
    pub(super) settlement: Settlement,
    pub(super) exercise_style: ExerciseStyle,
    pub(super) multiplier: Multiplier,
    pub(super) deliverable_shares: u32,
    pub(super) last_trade: ClockTime,
    pub(super) last_trade_early: ClockTime,
    pub(super) price_steps: TickGrid,
}

/// A value that is written as a text, because a price may never pass through a float (02).
struct Text<T>(T);

impl<'de, T: FromStr<Err: fmt::Display>> Deserialize<'de> for Text<T> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        text.parse().map(Self).map_err(D::Error::custom)
    }
}

/// Where an entry comes from. The program does not read it: it is for whoever checks the file, and
/// an entry without it is refused.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    #[serde(rename = "page")]
    _page: Text<Page>,
    #[serde(rename = "read")]
    _read: SessionDate,
    #[serde(rename = "status")]
    _status: Status,
}

struct Page;

impl FromStr for Page {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text.starts_with("https://") || text.starts_with("docs/spec/") {
            Ok(Self)
        } else {
            Err("the source is neither a page nor a section of the specification")
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    Confirmed,
    Provisional,
}

struct Words;

impl FromStr for Words {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text.trim().is_empty() {
            Err("a new record needs its reason")
        } else {
            Ok(Self)
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InstrumentFile {
    #[serde(rename = "version")]
    _version: NonZeroU32,
    instrument: Facts,
    #[serde(default)]
    series: Vec<Spanned<RecordEntry>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Facts {
    symbol: Spanned<InstrumentId>,
    name: String,
    #[serde(rename = "type")]
    kind: InstrumentKind,
    exchange: String,
    currency: CurrencyCode,
    multiplier: Spanned<Multiplier>,
    lot_size: NonZeroU32,
    strike_step: Spanned<Text<Px>>,
    trading_class: Option<Spanned<OptionClass>>,
    session: Spanned<TradingHours>,
    calendar: String,
    fee_schedule: Option<Spanned<String>>,
    display_order: Spanned<u8>,
    color: String,
    icon: String,
    #[serde(rename = "source")]
    _source: Source,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecordEntry {
    class: Spanned<OptionClass>,
    version: NonZeroU32,
    #[serde(rename = "reason")]
    _reason: Text<Words>,
    from: SessionDate,
    terms: Terms,
    last_trade: LastTrade,
    price_steps: PriceSteps,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Terms {
    settlement: Settlement,
    exercise_style: ExerciseStyle,
    multiplier: Spanned<Multiplier>,
    deliverable_shares: u32,
    #[serde(rename = "source")]
    _source: Source,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LastTrade {
    normal: ClockTime,
    early_close: ClockTime,
    #[serde(rename = "source")]
    _source: Source,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PriceSteps {
    steps: Spanned<Vec<Step>>,
    #[serde(rename = "source")]
    _source: Source,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    below: Option<Text<Px>>,
    tick: Text<Px>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CalendarFile {
    version: NonZeroU32,
    id: Spanned<String>,
    zone: Spanned<ZoneName>,
    from: SessionDate,
    to: SessionDate,
    regular: Spanned<HoursEntry>,
    extended: Option<Spanned<HoursEntry>>,
    holidays: Holidays,
    early_closes: Spanned<EarlyCloses>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HoursEntry {
    open: ClockTime,
    close: ClockTime,
    #[serde(rename = "source")]
    _source: Source,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Holidays {
    /// Texts, because an item of a list that cannot be read would be refused at the line of the
    /// list and not at its own.
    dates: Vec<Spanned<String>>,
    #[serde(rename = "source")]
    _source: Source,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EarlyCloses {
    dates: Vec<Spanned<String>>,
    regular: ClockTime,
    extended: Option<ClockTime>,
    #[serde(rename = "source")]
    _source: Source,
}

struct File<'a> {
    name: String,
    text: &'a str,
}

impl<'a> File<'a> {
    fn find(files: &[(&'a str, &'a str)], folder: &str, name: &str) -> Read<Self> {
        let name = format!("content/{folder}/{}.toml", name.to_lowercase());
        match files.iter().find(|(known, _)| *known == name) {
            Some((_, text)) => Ok(Self { name, text }),
            None => Err(RegistryError::NoFile { file: name }),
        }
    }

    fn read<T: DeserializeOwned>(&self) -> Read<T> {
        toml::from_str(self.text).map_err(|error| {
            let at = error.span().unwrap_or_default();
            self.refused(at, error.message())
        })
    }

    fn refused(&self, at: Range<usize>, reason: impl fmt::Display) -> RegistryError {
        let before = self.text.bytes().take(at.start);
        RegistryError::Refused {
            file: self.name.clone(),
            line: before.filter(|byte| *byte == b'\n').count() + 1,
            reason: reason.to_string(),
        }
    }

    /// Refuses the file at this place unless the rule holds.
    fn check(&self, holds: bool, at: Range<usize>, reason: impl fmt::Display) -> Read<()> {
        if holds {
            Ok(())
        } else {
            Err(self.refused(at, reason))
        }
    }

    fn multiplier(&self, of: &Spanned<Multiplier>) -> Read<Multiplier> {
        let multiplier = *of.get_ref();
        let fits = (1..=1000).contains(&multiplier.get());
        self.check(fits, of.span(), "the multiplier is not between 1 and 1000")?;
        Ok(multiplier)
    }
}

impl Entry {
    pub(super) fn read(files: &[(&str, &str)], id: InstrumentId) -> Read<Self> {
        let file = File::find(files, "instruments", &id.to_string())?;
        let read = file.read()?;
        check_apart(files, &file, id, &read)?;
        let InstrumentFile {
            instrument: facts,
            series,
            ..
        } = read;
        let class = facts.trading_class.as_ref().map(Spanned::span);
        let symbol = facts.symbol.span();
        let (calendar, clocks, begins, sessions) =
            read_calendar(&File::find(files, "calendars", &facts.calendar)?, &facts)?;
        let schedule = facts.fee_schedule.as_ref();
        let fees = schedule
            .map(|id| Fees::read(files, &file, id))
            .transpose()?;
        let mut entry = Self {
            instrument: read_facts(&file, id, facts, &calendar)?,
            calendar,
            clocks,
            begins,
            sessions,
            series: Vec::new(),
            fees,
        };
        for record in &series {
            let read = read_record(&file, &entry, record)?;
            entry.series.push(read);
        }
        let traded = entry.instrument.trading_class.as_ref();
        let mut records = entry.series.iter().rev();
        let newest = records.find(|record| Some(&record.class) == traded);
        let multiplier = newest.map(|record| record.multiplier);
        let agrees = match traded {
            Some(_) => multiplier == Some(entry.instrument.multiplier),
            None => entry.series.is_empty(),
        };
        let reason = "the trading class needs a record with the multiplier of the instrument, \
                      and without a trading class there is no record";
        file.check(agrees, class.unwrap_or(symbol), reason)?;
        Ok(entry)
    }
}

/// A class belongs to one instrument, and each instrument has its own place on the screen.
fn check_apart(
    files: &[(&str, &str)],
    file: &File,
    id: InstrumentId,
    read: &InstrumentFile,
) -> Read<()> {
    let order = &read.instrument.display_order;
    for other in [
        InstrumentId::Spx,
        InstrumentId::Spy,
        InstrumentId::Qqq,
        InstrumentId::Vix,
    ] {
        if other == id {
            continue;
        }
        let theirs = File::find(files, "instruments", &other.to_string())?;
        let theirs: InstrumentFile = theirs.read()?;
        let apart = theirs.instrument.display_order.get_ref() != order.get_ref();
        let reason = format!("{other} has the same display order");
        file.check(apart, order.span(), reason)?;
        for record in &read.series {
            let class = &record.get_ref().class;
            let mut records = theirs.series.iter();
            let apart = !records.any(|it| it.get_ref().class.get_ref() == class.get_ref());
            let reason = format!("{other} has a record of this class too");
            file.check(apart, class.span(), reason)?;
        }
    }
    Ok(())
}

fn read_facts(
    file: &File,
    id: InstrumentId,
    facts: Facts,
    calendar: &Calendar,
) -> Read<Instrument> {
    let symbol = facts.symbol.span();
    let named = *facts.symbol.get_ref() == id;
    file.check(
        named,
        symbol.clone(),
        "the file has the name of another symbol",
    )?;
    // The closed set of REQ-G-004.
    let traded = UnderlyingId::try_from(id).is_ok();
    let fits = facts.trading_class.is_some() == traded && facts.fee_schedule.is_some() == traded;
    let reason = "SPX, SPY and QQQ have a trading class and a fee schedule, and the VIX has none";
    file.check(fits, symbol, reason)?;
    let step = facts.strike_step.get_ref().0;
    let rises = step.micros() > 0;
    file.check(
        rises,
        facts.strike_step.span(),
        "the strike step is not above zero",
    )?;
    let order = *facts.display_order.get_ref();
    let placed = (1..=99).contains(&order);
    let reason = "the display order is not between 1 and 99";
    file.check(placed, facts.display_order.span(), reason)?;
    let hours = *facts.session.get_ref();
    let has_hours = hours == TradingHours::Rth || calendar.extended.is_some();
    let reason = "the calendar of the instrument has no extended hours";
    file.check(has_hours, facts.session.span(), reason)?;
    Ok(Instrument {
        id,
        name: facts.name,
        kind: facts.kind,
        exchange: facts.exchange,
        currency: facts.currency,
        multiplier: file.multiplier(&facts.multiplier)?,
        lot_size: facts.lot_size,
        strike_step: step,
        trading_class: facts.trading_class.map(Spanned::into_inner),
        hours,
        display_order: order,
        color: facts.color,
        icon: facts.icon,
    })
}

/// Reads the next record. `entry` has the calendar and the records before this one.
fn read_record(file: &File, entry: &Entry, record: &Spanned<RecordEntry>) -> Read<SeriesRecord> {
    let (at, record) = (record.span(), record.get_ref());
    let class = record.class.get_ref();
    let before = entry.series.iter().filter(|it| it.class == *class);
    let next = usize::try_from(record.version.get()) == Ok(before.count() + 1);
    let reason = "the versions of a class do not rise from 1 without a gap";
    file.check(next, at.clone(), reason)?;

    let tier = |step: &Step| TickTier {
        below: step.below.as_ref().map(|below| below.0),
        tick: step.tick.0,
    };
    let steps = &record.price_steps.steps;
    let price_steps = TickGrid::new(steps.get_ref().iter().map(tier).collect());
    let read = SeriesRecord {
        class: class.clone(),
        version: record.version,
        from: record.from,
        settlement: record.terms.settlement,
        exercise_style: record.terms.exercise_style,
        multiplier: file.multiplier(&record.terms.multiplier)?,
        deliverable_shares: record.terms.deliverable_shares,
        last_trade: record.last_trade.normal,
        last_trade_early: record.last_trade.early_close,
        price_steps: price_steps.map_err(|error| file.refused(steps.span(), error))?,
    };
    let Ok(underlying) = UnderlyingId::try_from(entry.instrument.id) else {
        return Ok(read);
    };
    // The first session of the calendar has none before it, on which an AM series could end.
    let without_end = usize::from(read.settlement == Settlement::Am);
    let mut expiries = entry
        .sessions
        .keys()
        .skip(without_end)
        .filter(|date| **date >= read.from);
    let fits = expiries.all(|expiry| read.series(entry, underlying, *expiry).is_some());
    let reason = "on some session of the calendar the last trade is not after the open, or it is \
                  after the settlement";
    file.check(fits, at, reason)?;
    Ok(read)
}

type CalendarRead = (Calendar, TimeZone, TsNs, BTreeMap<SessionDate, Session>);

fn read_calendar(file: &File, facts: &Facts) -> Read<CalendarRead> {
    let read: CalendarFile = file.read()?;
    let named = *read.id.get_ref() == facts.calendar;
    file.check(
        named,
        read.id.span(),
        "the file has the name of another calendar",
    )?;
    let zone = read.zone.get_ref().clone();
    let Some(clocks) = clocks(&zone) else {
        let reason = format!("there is no time zone {zone}");
        return Err(file.refused(read.zone.span(), reason));
    };

    let regular = read_hours(file, &read.regular)?;
    let extended = match &read.extended {
        Some(entry) => {
            let hours = read_hours(file, entry)?;
            let encloses = hours.open() <= regular.open() && regular.close() <= hours.close();
            let reason = "the extended hours do not enclose the regular session";
            file.check(encloses, entry.span(), reason)?;
            Some(hours)
        }
        None => None,
    };
    let early = read.early_closes.get_ref();
    let early_close = EarlyClose {
        regular: early.regular,
        extended: early.extended,
    };
    let fits = regular.open() < early.regular
        && early.regular < regular.close()
        && match (early.extended, extended) {
            (Some(end), Some(hours)) => early.regular < end && end <= hours.close(),
            (end, _) => end.is_none(),
        };
    let reason = "an early close does not lie inside the usual hours";
    file.check(fits, read.early_closes.span(), reason)?;

    let days = read.from..=read.to;
    let holidays = read_dates(file, &days, &read.holidays.dates)?;
    let early_dates = read_dates(file, &days, &early.dates)?;
    let calendar = Calendar {
        id: read.id.get_ref().clone(),
        version: read.version,
        zone,
        from: read.from,
        to: read.to,
        regular,
        extended,
        holidays: holidays.into_iter().collect(),
        early_closes: early_dates
            .into_iter()
            .map(|date| (date, early_close))
            .collect(),
    };
    let mut both = calendar.early_closes.keys();
    let apart = !both.any(|date| calendar.holidays.contains(date));
    let reason = "a holiday cannot have an early close";
    file.check(apart, read.early_closes.span(), reason)?;

    let midnight = ClockTime::from_minutes(0);
    let begins = moment(&clocks, calendar.from, midnight);
    match begins.zip(sessions(&calendar, &clocks)) {
        Some((begins, sessions)) => Ok((calendar, clocks, begins, sessions)),
        None => {
            let reason = "the clocks of this zone skip or repeat a time of this calendar";
            Err(file.refused(read.zone.span(), reason))
        }
    }
}

fn read_hours(file: &File, entry: &Spanned<HoursEntry>) -> Read<Hours> {
    let hours = Hours::new(entry.get_ref().open, entry.get_ref().close);
    hours.map_err(|error| file.refused(entry.span(), error))
}

/// Dates that rise, each of them a weekday of the calendar. So no date can stand in the wrong year,
/// and none can be named twice.
fn read_dates(
    file: &File,
    days: &RangeInclusive<SessionDate>,
    dates: &[Spanned<String>],
) -> Read<Vec<SessionDate>> {
    let mut read: Vec<SessionDate> = Vec::new();
    for text in dates {
        let at = text.span();
        let date = text.get_ref().parse::<SessionDate>();
        let date = date.map_err(|error| file.refused(at.clone(), error))?;
        let rises = read.last().is_none_or(|last| *last < date);
        file.check(rises, at.clone(), "the dates do not rise")?;
        let inside = days.contains(&date);
        file.check(inside, at.clone(), "the date is not one of this calendar")?;
        let weekday = day(date).is_some_and(|day| !is_weekend(day));
        file.check(weekday, at, "the date is a Saturday or a Sunday")?;
        read.push(date);
    }
    Ok(read)
}

fn is_weekend(day: Date) -> bool {
    matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday)
}

/// Every session of the calendar. `None` when one of its times is not one moment.
fn sessions(calendar: &Calendar, clocks: &TimeZone) -> Option<BTreeMap<SessionDate, Session>> {
    let (first, last) = (day(calendar.from)?, day(calendar.to)?);
    let days = iter::successors(Some(first), |day| day.tomorrow().ok());
    let days = days.take_while(|day| *day <= last);
    let mut sessions = BTreeMap::new();
    for day in days.filter(|day| !is_weekend(*day)) {
        let date = format!("{:04}{:02}{:02}", day.year(), day.month(), day.day());
        let date: SessionDate = date.parse().ok()?;
        if !calendar.holidays.contains(&date) {
            sessions.insert(date, session(calendar, clocks, date)?);
        }
    }
    Some(sessions)
}

fn session(calendar: &Calendar, clocks: &TimeZone, date: SessionDate) -> Option<Session> {
    let span = |open, close| {
        Some(Span {
            open: moment(clocks, date, open)?,
            close: moment(clocks, date, close)?,
        })
    };
    let early = calendar.early_closes.get(&date);
    let close = early.map_or(calendar.regular.close(), |early| early.regular);
    let extended = match calendar.extended {
        Some(hours) => {
            // Without a time of their own the extended hours end with the regular session.
            let end = early.map_or(hours.close(), |early| early.extended.unwrap_or(close));
            Some(span(hours.open(), end)?)
        }
        None => None,
    };
    Some(Session {
        date,
        zone: calendar.zone.clone(),
        regular: span(calendar.regular.open(), close)?,
        extended,
    })
}
