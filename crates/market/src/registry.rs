//! The instruments, their sessions and the records of their option series (05 §1, §3a; 11 §1).
//!
//! All of it is read once, at the start, from the files of `content/`. Zones and summer time are
//! worked out then, so every later question is a look-up.

mod files;

#[cfg(test)]
mod tests;

pub use files::RegistryError;

use files::{Entry, SeriesRecord};
use intellect_core::calendar::{ClockTime, Session, SessionDate, ZoneName};
use intellect_core::contract::{
    ContractId, Deliverable, ExpiryDate, OptionSeries, SeriesTimes, Settlement,
};
use intellect_core::fees::FeeSchedule;
use intellect_core::num::{CurrencyCode, Multiplier, Px};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::{InstrumentId, OptionClass, UnderlyingId, VenueId};
use intellect_core::time::TsNs;
use jiff::Timestamp;
use jiff::civil::{Date, Time, Weekday};
use jiff::tz::{TimeZone, TimeZoneDatabase};
use serde::Deserialize;
use std::error::Error;
use std::fmt;
use std::num::NonZeroU32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InstrumentKind {
    Index,
    Etf,
}

/// The hours in which an instrument has prices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TradingHours {
    /// The regular session alone.
    Rth,
    /// The extended hours too.
    Eth,
}

/// The facts of an instrument (11 §1). Its zone is that of its calendar. What holds for an option
/// is in the record of its series and not here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instrument {
    pub id: InstrumentId,
    pub name: String,
    pub kind: InstrumentKind,
    pub exchange: String,
    pub currency: CurrencyCode,
    pub multiplier: Multiplier,
    pub lot_size: NonZeroU32,
    pub strike_step: Px,
    /// The one class that is traded. The VIX has none: it is for analysis only (REQ-G-004).
    pub trading_class: Option<OptionClass>,
    pub hours: TradingHours,
    pub display_order: u8,
    pub color: String,
    pub icon: String,
}

/// Why the registry has no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The class is not the one that is traded on the underlying (`OUT_OF_SCOPE`).
    OutOfScope { class: OptionClass },
    /// There is no session: the calendar of the instrument knows those of these dates only, and a
    /// series needs one on its expiry date (`CALENDAR_UNKNOWN`).
    CalendarUnknown {
        instrument: InstrumentId,
        from: SessionDate,
        to: SessionDate,
    },
    /// The day has a session, but the class has no record of this version for it, or none at all
    /// when no version is named. The owner sees the same reason (REQ-MD-017).
    NoRecord {
        class: OptionClass,
        expiry: ExpiryDate,
        version: Option<NonZeroU32>,
        instrument: InstrumentId,
        from: SessionDate,
        to: SessionDate,
    },
    /// A newer record would change what an open position settles for, its multiplier or what it
    /// delivers (`SERIES_CHANGE_WITH_EXPOSURE`).
    SeriesChanged {
        class: OptionClass,
        expiry: ExpiryDate,
        held: NonZeroU32,
        newest: NonZeroU32,
    },
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfScope { class } => write!(f, "options of the class {class} are not traded"),
            Self::CalendarUnknown {
                instrument,
                from,
                to,
            } => write!(
                f,
                "{instrument} has no session for this in its calendar, which goes from {from} to {to}"
            ),
            Self::NoRecord {
                class,
                expiry,
                version,
                ..
            } => {
                f.write_str("there is no record ")?;
                if let Some(version) = version {
                    write!(f, "{version} ")?;
                }
                write!(f, "of {class} {expiry}")
            }
            Self::SeriesChanged {
                class,
                expiry,
                held,
                newest,
            } => write!(
                f,
                "record {newest} of {class} {expiry} changes the meaning of an open position \
                 made under record {held}"
            ),
        }
    }
}

impl Error for Refusal {}

impl Refusal {
    /// The registered reason, for whoever records the refusal or shows it (REQ-A-018).
    pub fn reason(&self) -> Reason {
        let text = |value: &dyn fmt::Display| EvidenceValue::Text(value.to_string());
        let version = |version: NonZeroU32| EvidenceValue::Integer(version.get().into());
        match self {
            Self::OutOfScope { class } => Reason::new(
                ReasonCode::OutOfScope,
                [("kind", text(&"option class")), ("value", text(class))],
            ),
            Self::CalendarUnknown {
                instrument,
                from,
                to,
            }
            | Self::NoRecord {
                instrument,
                from,
                to,
                ..
            } => Reason::new(
                ReasonCode::CalendarUnknown,
                [
                    ("instrument", text(instrument)),
                    ("from", text(from)),
                    ("to", text(to)),
                ],
            ),
            Self::SeriesChanged {
                class,
                expiry,
                held,
                newest,
            } => Reason::new(
                ReasonCode::SeriesChangeWithExposure,
                [
                    ("class", text(class)),
                    ("expiry", text(expiry)),
                    ("held", version(*held)),
                    ("newest", version(*newest)),
                ],
            ),
        }
    }
}

/// The closed set: SPX, SPY and QQQ, which are traded, and the VIX, which is not.
#[derive(Debug)]
pub struct Registry {
    spx: Entry,
    spy: Entry,
    qqq: Entry,
    vix: Entry,
}

impl Registry {
    /// All that it has, in the order in which the pages show them.
    pub const INSTRUMENTS: [InstrumentId; 4] = [
        InstrumentId::Spx,
        InstrumentId::Spy,
        InstrumentId::Qqq,
        InstrumentId::Vix,
    ];

    /// Reads the files that ship inside the app.
    pub fn shipped() -> Result<Self, RegistryError> {
        Self::read(files::SHIPPED)
    }

    fn read(files: &[(&str, &str)]) -> Result<Self, RegistryError> {
        let entry = |id| Entry::read(files, id);
        Ok(Self {
            spx: entry(InstrumentId::Spx)?,
            spy: entry(InstrumentId::Spy)?,
            qqq: entry(InstrumentId::Qqq)?,
            vix: entry(InstrumentId::Vix)?,
        })
    }

    fn entry(&self, id: InstrumentId) -> &Entry {
        match id {
            InstrumentId::Spx => &self.spx,
            InstrumentId::Spy => &self.spy,
            InstrumentId::Qqq => &self.qqq,
            InstrumentId::Vix => &self.vix,
        }
    }

    pub fn instrument(&self, id: InstrumentId) -> &Instrument {
        &self.entry(id).instrument
    }

    /// What a broker takes for an option on the underlying (09 §2a). The simulator has no fees of its
    /// own: it takes those of the broker that it stands for (33 §2).
    pub fn fees(&self, underlying: UnderlyingId, venue: VenueId) -> Option<&FeeSchedule> {
        let fees = self.entry(underlying.into()).fees.as_ref()?;
        match venue {
            VenueId::Ibkr => Some(&fees.ibkr),
            VenueId::Tastytrade => Some(&fees.tastytrade),
            VenueId::Sim => None,
        }
    }

    /// The session that runs at this moment, or the next one from the moment the regular hours end
    /// (11 §3).
    pub fn session(&self, id: InstrumentId, now: TsNs) -> Result<&Session, Refusal> {
        let entry = self.entry(id);
        let mut sessions = entry.sessions.values();
        let next = sessions.find(|session| now.0 < session.regular.close.0);
        // Before its first day the calendar knows of no session, and not that there was none.
        next.filter(|_| entry.begins.0 <= now.0)
            .ok_or_else(|| entry.unknown())
    }

    /// All sessions that the calendar of the instrument knows, from the oldest on.
    pub fn sessions(&self, id: InstrumentId) -> impl DoubleEndedIterator<Item = &Session> {
        self.entry(id).sessions.values()
    }

    /// The zone of the calendar of the instrument.
    pub fn zone(&self, id: InstrumentId) -> &ZoneName {
        &self.entry(id).calendar.zone
    }

    /// A moment on the clocks of that zone in whole seconds, with their offset:
    /// `2027-03-10T08:30:00-06:00`.
    pub fn local_time(&self, id: InstrumentId, moment: TsNs) -> String {
        let seconds = moment.0.div_euclid(1_000_000_000);
        // Every number of nanoseconds lies in the years that a time stamp has.
        let moment = Timestamp::from_second(seconds).unwrap_or_default();
        let offset = self.entry(id).clocks.to_offset(moment);
        moment.display_with_offset(offset).to_string()
    }

    /// The newest record of all contracts of a class that expire on a date. Whether the exchange
    /// lists such contracts is for the provider's chain to say.
    pub fn series(
        &self,
        underlying: UnderlyingId,
        class: &OptionClass,
        expiry: ExpiryDate,
    ) -> Result<OptionSeries, Refusal> {
        self.record(underlying, class, expiry, None)
    }

    /// The record that an order, an execution or a trade was made under (REQ-A-030).
    pub fn series_version(
        &self,
        underlying: UnderlyingId,
        class: &OptionClass,
        expiry: ExpiryDate,
        version: NonZeroU32,
    ) -> Result<OptionSeries, Refusal> {
        self.record(underlying, class, expiry, Some(version))
    }

    /// Without a version, the newest record.
    fn record(
        &self,
        underlying: UnderlyingId,
        class: &OptionClass,
        expiry: ExpiryDate,
        version: Option<NonZeroU32>,
    ) -> Result<OptionSeries, Refusal> {
        let entry = self.entry(underlying.into());
        let mut of_class = entry.series.iter().filter(|it| it.class == *class);
        if of_class.clone().next().is_none() {
            return Err(Refusal::OutOfScope {
                class: class.clone(),
            });
        }
        if !entry.sessions.contains_key(&expiry) {
            return Err(entry.unknown());
        }
        // The versions of a class rise in the file.
        let record = of_class.rfind(|record| {
            record.from <= expiry && version.is_none_or(|version| record.version == version)
        });
        let record = record.ok_or_else(|| Refusal::NoRecord {
            class: class.clone(),
            expiry,
            version,
            instrument: entry.instrument.id,
            from: entry.calendar.from,
            to: entry.calendar.to,
        })?;
        let series = record.series(entry, underlying, expiry);
        series.ok_or_else(|| entry.unknown())
    }

    /// The record for an order on this contract. Only the trading class of the underlying may be
    /// ordered (REQ-G-010).
    pub fn for_order(&self, contract: &ContractId) -> Result<OptionSeries, Refusal> {
        let (underlying, class) = (contract.underlying(), contract.class());
        let traded = &self.entry(underlying.into()).instrument.trading_class;
        if traded.as_ref() != Some(class) {
            return Err(Refusal::OutOfScope {
                class: class.clone(),
            });
        }
        self.series(underlying, class, contract.expiry())
    }

    /// Whether an open position still means what it meant when it was made. A change of its
    /// settlement, its multiplier or what it delivers is refused while it is open (REQ-A-030).
    pub fn holds_for(&self, contract: &ContractId, version: NonZeroU32) -> Result<(), Refusal> {
        let (underlying, class) = (contract.underlying(), contract.class());
        let held = self.series_version(underlying, class, contract.expiry(), version)?;
        let newest = self.series(underlying, class, contract.expiry())?;
        let meaning = |it: &OptionSeries| (it.settlement, it.multiplier, it.deliverable);
        if meaning(&held) == meaning(&newest) {
            return Ok(());
        }
        Err(Refusal::SeriesChanged {
            class: class.clone(),
            expiry: contract.expiry(),
            held: version,
            newest: newest.series_version,
        })
    }
}

impl Entry {
    fn unknown(&self) -> Refusal {
        Refusal::CalendarUnknown {
            instrument: self.instrument.id,
            from: self.calendar.from,
            to: self.calendar.to,
        }
    }
}

impl SeriesRecord {
    /// `None` when the calendar has no session for the last trade or for the settlement, and when
    /// the last trade does not lie between the open of its day and the settlement.
    fn series(
        &self,
        entry: &Entry,
        underlying: UnderlyingId,
        expiry: ExpiryDate,
    ) -> Option<OptionSeries> {
        let expires = entry.sessions.get(&expiry)?;
        let (last_day, settlement) = match self.settlement {
            Settlement::Pm => (expires, expires.regular.close),
            // Its value is taken at the opening, so it is traded for the last time the day before.
            Settlement::Am => {
                let (_, before) = entry.sessions.range(..expiry).next_back()?;
                (before, expires.regular.open)
            }
        };
        let early = entry.calendar.early_closes.contains_key(&last_day.date);
        let time = if early {
            self.last_trade_early
        } else {
            self.last_trade
        };
        let last_trade = moment(&entry.clocks, last_day.date, time)?;
        if last_trade.0 <= last_day.regular.open.0 {
            return None;
        }
        Some(OptionSeries {
            class: self.class.clone(),
            expiry,
            series_version: self.version,
            underlying,
            currency: entry.instrument.currency,
            multiplier: self.multiplier,
            settlement: self.settlement,
            exercise_style: self.exercise_style,
            times: SeriesTimes::new(last_trade, settlement).ok()?,
            deliverable: NonZeroU32::new(self.deliverable_shares)
                .map_or(Deliverable::Cash, Deliverable::Shares),
            tick_grid: self.price_steps.clone(),
            symbology: Vec::new(),
        })
    }
}

/// The moment of a time of day in a zone. `None` when no such zone exists, and when the clocks of
/// the zone skip this time on the date or show it twice: a moment is never guessed (05 §3a).
pub fn instant(zone: &ZoneName, date: SessionDate, time: ClockTime) -> Option<TsNs> {
    moment(&clocks(zone)?, date, time)
}

/// The time of day that the clocks of a zone show at a moment, without its seconds. `None` when no
/// such zone exists.
pub fn clock_time(zone: &ZoneName, at: TsNs) -> Option<ClockTime> {
    let at = Timestamp::from_nanosecond(at.0.into()).ok()?;
    let shown = clocks(zone)?.to_datetime(at);
    let minutes = i32::from(shown.hour()) * 60 + i32::from(shown.minute());
    u16::try_from(minutes).ok().map(ClockTime::from_minutes)
}

/// The date that the clocks of a zone show at a moment, whether anything trades then or not. `None`
/// when no such zone exists.
pub fn date(zone: &ZoneName, at: TsNs) -> Option<SessionDate> {
    let at = Timestamp::from_nanosecond(at.0.into()).ok()?;
    let shown = clocks(zone)?.to_datetime(at);
    shown.strftime("%Y%m%d").to_string().parse().ok()
}

/// The first moment of a date in a zone, and that of the date after it. `None` when no such zone
/// exists, or a day there has no midnight.
pub fn day_of(zone: &ZoneName, date: SessionDate) -> Option<[TsNs; 2]> {
    let (clocks, date) = (clocks(zone)?, day(date)?);
    let begins = |date: Date| {
        let midnight = clocks.to_ambiguous_timestamp(date.to_datetime(Time::midnight()));
        let midnight = midnight.unambiguous().ok()?.as_nanosecond();
        i64::try_from(midnight).ok().map(TsNs)
    };
    Some([begins(date)?, begins(date.tomorrow().ok()?)?])
}

/// Whether the calendars of a zone show a Saturday or a Sunday at a moment. `None` when no such zone
/// exists.
pub fn is_weekend(zone: &ZoneName, at: TsNs) -> Option<bool> {
    let at = Timestamp::from_nanosecond(at.0.into()).ok()?;
    let day = clocks(zone)?.to_datetime(at).weekday();
    Some(matches!(day, Weekday::Saturday | Weekday::Sunday))
}

fn moment(clocks: &TimeZone, date: SessionDate, time: ClockTime) -> Option<TsNs> {
    let part = |minutes: u16| i8::try_from(minutes).ok();
    let (hour, minute) = (part(time.minutes() / 60)?, part(time.minutes() % 60)?);
    let local = day(date)?.to_datetime(Time::new(hour, minute, 0, 0).ok()?);
    let moment = clocks.to_ambiguous_timestamp(local);
    let moment = moment.unambiguous().ok()?.as_nanosecond();
    i64::try_from(moment).ok().map(TsNs)
}

/// The clocks of a zone, from the table that is built into the app and never from the one of the
/// computer: a session begins at the same moment everywhere (02, ADR-0050). Each call reads the
/// table, so whoever needs the clocks often keeps them.
fn clocks(zone: &ZoneName) -> Option<TimeZone> {
    let name = zone.to_string();
    let zone = TimeZoneDatabase::bundled().get(&name).ok()?;
    // The table also finds a name whose capitals are wrong, and a zone has one name.
    (zone.iana_name() == Some(name.as_str())).then_some(zone)
}

fn day(date: SessionDate) -> Option<Date> {
    Date::strptime("%Y%m%d", date.to_string()).ok()
}
