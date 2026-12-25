//! Exchange calendars, and the times of day they are written in (05 §3a, 11 §1).
//!
//! A calendar is written in clock times of its zone. What the engine compares is a [`Session`]: the
//! same hours as UTC instants on one date. `market/registry` makes the one from the other.

use crate::contract::ExpiryDate;
use crate::stored::stored_as_text;
use crate::time::TsNs;
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;
use std::num::NonZeroU32;
use std::str::FromStr;

/// Why a time of day, a zone or the hours of a calendar were refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalendarError {
    /// The text is not `HH:MM`, from `00:00` to `23:59`.
    NotAClockTime,
    /// The text cannot be an IANA name such as `America/New_York`.
    NotAZone,
    /// The close does not lie after the open on the same date.
    CloseNotAfterOpen,
}

impl fmt::Display for CalendarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotAClockTime => "the time of day is not HH:MM, from 00:00 to 23:59",
            Self::NotAZone => "the time zone is not an IANA name such as America/New_York",
            Self::CloseNotAfterOpen => "the close is not after the open",
        })
    }
}

impl Error for CalendarError {}

/// A time of day in whole minutes. It means nothing without a zone, so whatever holds one names the
/// zone beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClockTime(u16);

impl ClockTime {
    /// The time so many minutes after midnight. After a whole day it is midnight again, so there is
    /// always one, also for a time that stands in the code.
    pub const fn from_minutes(minutes: u16) -> Self {
        Self(minutes % 1440)
    }

    /// The minutes since midnight, below 1440.
    pub const fn minutes(self) -> u16 {
        self.0
    }
}

impl FromStr for ClockTime {
    type Err = CalendarError;

    fn from_str(text: &str) -> Result<Self, CalendarError> {
        let parts = text.split_once(':').ok_or(CalendarError::NotAClockTime)?;
        let number = |part: &str| part.parse().map_err(|_| CalendarError::NotAClockTime);
        let (hours, minutes): (u8, u8) = (number(parts.0)?, number(parts.1)?);
        let time = Self(u16::from(hours) * 60 + u16::from(minutes));
        // A minute has one text, so `9:35`, `+9:35` and `08:95` are none.
        if time.0 < 1440 && time.to_string() == text {
            Ok(time)
        } else {
            Err(CalendarError::NotAClockTime)
        }
    }
}

impl fmt::Display for ClockTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.0 / 60, self.0 % 60)
    }
}

/// The IANA name of a time zone, `Area/Place`. Short forms such as `ET` or `EST` are refused,
/// because they do not say which rules of summer time hold. Only the form is checked here: whether
/// the zone exists is known where the zone data is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ZoneName(String);

impl FromStr for ZoneName {
    type Err = CalendarError;

    fn from_str(text: &str) -> Result<Self, CalendarError> {
        let part = |part: &str| {
            let letter = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+');
            !part.is_empty() && part.chars().all(letter)
        };
        if text.contains('/') && text.split('/').all(part) {
            Ok(Self(text.to_owned()))
        } else {
            Err(CalendarError::NotAZone)
        }
    }
}

impl fmt::Display for ZoneName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

stored_as_text!(ClockTime: ToString::to_string, ZoneName: ToString::to_string);

/// `session_date` (05 §3): the trading date in the exchange time zone. A 0DTE series expires on it,
/// so it is the same date as an expiry.
pub type SessionDate = ExpiryDate;

/// The first and the last moment of a session, on one date of the calendar's zone. Hours that begin
/// on the evening before are not held: no instrument of the closed set trades them here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hours {
    open: ClockTime,
    close: ClockTime,
}

impl Hours {
    pub fn new(open: ClockTime, close: ClockTime) -> Result<Self, CalendarError> {
        if open < close {
            Ok(Self { open, close })
        } else {
            Err(CalendarError::CloseNotAfterOpen)
        }
    }

    pub const fn open(self) -> ClockTime {
        self.open
    }

    pub const fn close(self) -> ClockTime {
        self.close
    }
}

/// When a session of this date closes before its usual time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EarlyClose {
    pub regular: ClockTime,
    /// `None`: there are no extended hours after this regular session.
    pub extended: Option<ClockTime>,
}

/// One version of an exchange calendar. A change is a new version; a version is never edited.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Calendar {
    /// As the instrument names it, `CBOE_INDEX_OPTIONS`.
    pub id: String,
    pub version: NonZeroU32,
    /// The market zone of every instrument with this calendar.
    pub zone: ZoneName,
    /// The first and the last date it knows. Outside them nothing trades (`CALENDAR_UNKNOWN`).
    pub from: SessionDate,
    pub to: SessionDate,
    pub regular: Hours,
    pub extended: Option<Hours>,
    /// The weekdays without a session. Saturdays and Sundays never have one.
    pub holidays: BTreeSet<SessionDate>,
    pub early_closes: BTreeMap<SessionDate, EarlyClose>,
}

/// From `open`, which is inside, to `close`, which is outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub open: TsNs,
    pub close: TsNs,
}

/// The hours of one session date, with the early close and the zone's summer time in them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub date: SessionDate,
    /// The market zone, in which the date and the hours are said.
    pub zone: ZoneName,
    pub regular: Span,
    pub extended: Option<Span>,
}

#[cfg(test)]
mod tests {
    use super::CalendarError::{CloseNotAfterOpen, NotAClockTime, NotAZone};
    use super::*;

    fn time(text: &str) -> ClockTime {
        text.parse().unwrap()
    }

    #[test]
    fn a_time_of_day_has_one_text_for_each_minute() {
        for minute in 0..1440_u16 {
            let text = format!("{:02}:{:02}", minute / 60, minute % 60);
            assert_eq!(time(&text).minutes(), minute);
            assert_eq!(time(&text).to_string(), text);
            assert_eq!(ClockTime::from_minutes(minute), time(&text));
            assert_eq!(ClockTime::from_minutes(1440 + minute), time(&text));
        }
        for text in [
            "", ":", "9:35", "09:5", "24:00", "23:60", "08:95", "009:35", "09:035", "+9:35",
            "09:+5", "09:35:00", "0935", " 09:35", "09:35 ", "-1:00", "09.35",
        ] {
            assert_eq!(text.parse::<ClockTime>(), Err(NotAClockTime), "{text:?}");
        }
    }

    #[test]
    fn a_zone_is_an_area_and_a_place_and_never_a_short_form() {
        for text in [
            "America/New_York",
            "America/Argentina/Buenos_Aires",
            "America/Port-au-Prince",
            "Etc/GMT+5",
            "Etc/UTC",
        ] {
            assert_eq!(text.parse::<ZoneName>().unwrap().to_string(), text);
        }
        for text in [
            "",
            "ET",
            "EST",
            "UTC",
            "America/",
            "/New_York",
            "America//New_York",
            "America/New York",
            "America/New_York ",
            "+05:00",
            "America/N\u{e9}w",
        ] {
            assert_eq!(text.parse::<ZoneName>(), Err(NotAZone), "{text:?}");
        }
    }

    #[test]
    fn hours_close_after_they_open() {
        let (open, close) = (time("08:30"), time("15:15"));
        let hours = Hours::new(open, close).unwrap();
        assert_eq!((hours.open(), hours.close()), (open, close));
        for close in ["08:30", "08:29"] {
            assert_eq!(Hours::new(open, time(close)), Err(CloseNotAfterOpen));
        }
    }
}
