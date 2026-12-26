//! The trade windows of a strategy (12 §4, 05 §3a).

use super::contains;
use crate::signal::eval::not_valid;
use intellect_core::calendar::{ClockTime, Session, Span, ZoneName};
use intellect_core::reason::Reason;
use intellect_core::time::TsNs;
use std::error::Error;
use std::fmt;

const NEW_YORK: &str = "America/New_York";

/// What the clocks of a zone show at a moment. `None`: there is no such zone.
///
/// The table of the zones is on the market side, which this module does not name (06 L6). Whoever
/// reads a strategy hands the function in.
pub type ClockIn = fn(&ZoneName, TsNs) -> Option<ClockTime>;

/// When a strategy may enter: in any of its windows. Each includes its start and excludes its end.
#[derive(Clone, Debug)]
pub struct TradeWindows {
    windows: Vec<Window>,
    /// `None`: every window is counted from the session, which has the zone of its calendar.
    zone: Option<ZoneName>,
    clock: ClockIn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Window {
    /// Times of day in the zone of the strategy.
    OfTheDay(ClockTime, ClockTime),
    /// Counted from the regular session, so an early close moves them.
    Session(Offset, Offset),
}

/// In minutes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Offset {
    AfterOpen(u16),
    BeforeClose(u16),
}

/// Why the windows of a strategy were refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowError {
    /// There is none, so nothing could ever be traded.
    None,
    NotAWindow {
        place: usize,
        text: String,
    },
    /// Its end is not after its start.
    Empty {
        place: usize,
        text: String,
    },
    /// A time of day means nothing without its zone, and none is ever guessed.
    NoZone,
    UnknownZone(String),
}

impl fmt::Display for WindowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::None => f.write_str("There is no trade window. Add one"),
            Self::NotAWindow { text, .. } => write!(
                f,
                "\"{text}\" is not a window. Write it as 09:35-15:30, or as open+5m-close-30m"
            ),
            Self::Empty { text, .. } => {
                write!(
                    f,
                    "The window {text} does not end after its start on one day"
                )
            }
            Self::NoZone => f.write_str("A window with times of day needs its time zone"),
            Self::UnknownZone(zone) => write!(
                f,
                "\"{zone}\" is not a time zone. Write it as America/New_York, or as ET"
            ),
        }
    }
}

impl Error for WindowError {}

impl WindowError {
    /// `strategy` is the id of the definition that holds the windows.
    pub fn reason(&self, strategy: &str) -> Reason {
        let field = match self {
            Self::None => "trade_windows".to_owned(),
            Self::NotAWindow { place, .. } | Self::Empty { place, .. } => {
                format!("trade_windows[{place}]")
            }
            Self::NoZone | Self::UnknownZone(_) => "time_zone".to_owned(),
        };
        not_valid(strategy, field, self)
    }
}

impl TradeWindows {
    /// Reads the windows of a strategy version. "ET" means exactly `America/New_York` (05 §3a), and
    /// no other short name says which rules of summer time hold. A refusal names all that is wrong.
    pub fn read(
        texts: &[String],
        zone: Option<&str>,
        clock: ClockIn,
    ) -> Result<Self, Vec<WindowError>> {
        let (mut windows, mut wrong) = (Vec::new(), Vec::new());
        for (place, text) in texts.iter().enumerate() {
            let text = text.clone();
            let window = Window::read(&text);
            match window {
                None => wrong.push(WindowError::NotAWindow { place, text }),
                Some(window) if !window.ends_after_its_start() => {
                    wrong.push(WindowError::Empty { place, text });
                }
                Some(_) => {}
            }
            windows.extend(window);
        }
        if texts.is_empty() {
            wrong.push(WindowError::None);
        }
        let known = zone.and_then(|text| {
            let name = if text == "ET" { NEW_YORK } else { text };
            let zone = name.parse().ok();
            zone.filter(|zone| clock(zone, TsNs(0)).is_some())
        });
        let mut of_the_day = windows.iter();
        match zone {
            Some(zone) if known.is_none() => wrong.push(WindowError::UnknownZone(zone.to_owned())),
            None if of_the_day.any(|it| matches!(it, Window::OfTheDay(..))) => {
                wrong.push(WindowError::NoZone);
            }
            _ => {}
        }
        if wrong.is_empty() {
            Ok(Self {
                windows,
                zone: known,
                clock,
            })
        } else {
            Err(wrong)
        }
    }

    pub(in crate::signal) const fn clock(&self) -> ClockIn {
        self.clock
    }

    /// The first window that a moment of this session is in, as a text.
    pub(super) fn open_at(&self, at: TsNs, session: &Session) -> Option<String> {
        let mut windows = self.windows.iter();
        let open = windows.find(|window| match window {
            Window::OfTheDay(from, to) => {
                let zone = self.zone.as_ref();
                let time = zone.and_then(|zone| (self.clock)(zone, at));
                time.is_some_and(|time| *from <= time && time < *to)
            }
            Window::Session(from, to) => {
                contains(from.in_session(session), to.in_session(session), at)
            }
        });
        open.map(Window::to_string)
    }

    /// The time of day in the zone of the strategy, or in that of the calendar when it has none.
    pub(super) fn time_at(&self, at: TsNs, session: &Session) -> String {
        let zone = self.zone.as_ref().unwrap_or(&session.zone);
        let time = (self.clock)(zone, at);
        time.map_or_else(|| "now".to_owned(), |time| format!("{time} {zone}"))
    }
}

/// `09:35-11:30, 13:30-15:30 America/New_York`
impl fmt::Display for TradeWindows {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let windows: Vec<_> = self.windows.iter().map(Window::to_string).collect();
        f.write_str(&windows.join(", "))?;
        self.zone.iter().try_for_each(|zone| write!(f, " {zone}"))
    }
}

impl Window {
    /// The specification writes the dash and the minus as `-`, `–` and `−`, and all of them count
    /// as the same. The one between two ends is found by what stands beside it.
    fn read(text: &str) -> Option<Self> {
        let text = text.replace(['–', '−'], "-");
        let mut dashes = text.match_indices('-');
        dashes.find_map(|(at, dash)| {
            let (from, to) = (text.get(..at)?, text.get(at + dash.len()..)?);
            match (from.parse(), to.parse()) {
                (Ok(from), Ok(to)) => Some(Self::OfTheDay(from, to)),
                _ => Some(Self::Session(Offset::read(from)?, Offset::read(to)?)),
            }
        })
    }

    fn ends_after_its_start(self) -> bool {
        match self {
            Self::OfTheDay(from, to) => from < to,
            Self::Session(Offset::AfterOpen(from), Offset::AfterOpen(to)) => from < to,
            Self::Session(Offset::BeforeClose(from), Offset::BeforeClose(to)) => from > to,
            // Of a short session it can be empty, and then nothing is inside.
            Self::Session(Offset::AfterOpen(_), Offset::BeforeClose(_)) => true,
            Self::Session(Offset::BeforeClose(_), Offset::AfterOpen(_)) => false,
        }
    }
}

impl fmt::Display for Window {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OfTheDay(from, to) => write!(f, "{from}-{to}"),
            Self::Session(from, to) => write!(f, "{from}-{to}"),
        }
    }
}

impl Offset {
    /// `open+5m`, `open+5` or the same with `close-`.
    fn read(text: &str) -> Option<Self> {
        let (from, number) = text.split_at_checked(text.find(['+', '-'])? + 1)?;
        let number = number.strip_suffix('m').unwrap_or(number);
        let minutes = number
            .parse()
            .ok()
            .filter(|it: &u16| it.to_string() == number)?;
        match from {
            "open+" => Some(Self::AfterOpen(minutes)),
            "close-" => Some(Self::BeforeClose(minutes)),
            _ => None,
        }
    }

    fn in_session(self, session: &Session) -> TsNs {
        const MINUTE: i64 = 60_000_000_000;
        let Span { open, close } = session.regular;
        TsNs(match self {
            Self::AfterOpen(minutes) => open.0.saturating_add(i64::from(minutes) * MINUTE),
            Self::BeforeClose(minutes) => close.0.saturating_sub(i64::from(minutes) * MINUTE),
        })
    }
}

impl fmt::Display for Offset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AfterOpen(minutes) => write!(f, "open+{minutes}m"),
            Self::BeforeClose(minutes) => write!(f, "close-{minutes}m"),
        }
    }
}
