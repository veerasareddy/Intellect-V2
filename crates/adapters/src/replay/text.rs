//! An invented session as a plain text file: the sample day, and the days that only tests play
//! (33 §3).
//!
//! ```text
//! intellect-session 1
//! date 20270310
//! midnight 1804654800 America/New_York
//! provider synthetic
//! contracts SPXW:SPX
//! # A line for people.
//! @09:29
//! 00 connected
//! 00 chain 5990C 5990P
//! 00 SPX 5987.42
//! 00 5990C 4.10x12 4.30x9
//! 00 5990P - 0.05x40
//! 00 5990C greeks 0.5012 0.0101 -4.20 0.91 0.1520
//! 00 5990C interest 1250
//! 00 bars 5990C 2m MID -14/09:30 0/09:29
//! - -1/09:30 4.10/4.30/4.00/4.20 4.20/4.20/4.15/4.15*
//! 01 alive
//! sha256 <of all bytes before this line>
//! ```
//!
//! - A line that begins with `@` names a minute, and each line after it begins with its second in
//!   that minute. A message has one time, which is the provider's too.
//! - A contract of the day is its strike and `C` or `P`. A quote is the bid and the ask with their
//!   sizes, and `-` where nobody quotes. The Greeks are delta, gamma, theta, vega and the implied
//!   volatility.
//! - `-14/09:30` is that time of day so many calendar days before. No earlier day of a file may have
//!   another distance to UTC than the day itself.
//! - `bars` names the span that they answer. Each line below it holds bars that follow each other
//!   without a hole, from the one that opens at its time: open, high, low and close. A star marks a
//!   bar that the end of its session cut short.
//!
//! The reader does not check the date against the calendar, nor the sign and the crossing of prices.
//! For the shipped files the registry test in `market` and the comparison with their rule do that.

use intellect_core::calendar::{ClockTime, SessionDate};
use intellect_core::contract::ContractId;
use intellect_core::enums::BarOrigin;
use intellect_core::market_types::{
    Bar, BarSeries, FeedCapabilities, FeedEpoch, FeedEvent, FeedMessage, Greeks, LastPrice,
    PriceBasis, Provider, QuoteSide, SeriesKey, SideChange,
};
use intellect_core::num::Px;
use intellect_core::rule::TimeFrame;
use intellect_core::scope::InstrumentId;
use intellect_core::time::TsNs;
use sha2::{Digest, Sha256};
use std::array;
use std::error::Error;
use std::fmt;

#[cfg(test)]
mod tests;

/// The sample day that ships inside the app.
pub const SAMPLE_DAY: &str = include_str!("../../../../content/sessions/sample_day.txt");

/// In nanoseconds.
const SECOND: i64 = 1_000_000_000;

/// One session of a text file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextSession {
    pub date: SessionDate,
    pub declared: FeedCapabilities,
    pub messages: Vec<FeedMessage>,
}

/// Why a file was refused. Nothing of it is played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextError {
    /// It does not begin like a session file of this version.
    UnknownVersion,
    /// Its last line is not the SHA-256 of what stands before it.
    WrongChecksum,
    /// This line, counted from 1, says nothing that such a file can say.
    Line(usize),
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownVersion => f.write_str("the file is no session file of version 1"),
            Self::WrongChecksum => f.write_str("the checksum of the session file is wrong"),
            Self::Line(number) => write!(f, "line {number} of the session file cannot be read"),
        }
    }
}

impl Error for TextError {}

/// Reads a session file.
pub fn read(text: &str) -> Result<TextSession, TextError> {
    if !text.starts_with("intellect-session 1\n") {
        return Err(TextError::UnknownVersion);
    }
    let content = checked(text).ok_or(TextError::WrongChecksum)?;
    let mut lines = content.split_terminator('\n').zip(1..);
    let [_, date, midnight, provider, contracts] =
        array::from_fn(|_| lines.next().map_or("", |(line, _)| line));
    let date: Option<SessionDate> = date.strip_prefix("date ").and_then(|it| it.parse().ok());
    let date = date.ok_or(TextError::Line(2))?;
    let midnight = midnight.strip_prefix("midnight ");
    let midnight = midnight.and_then(|it| it.strip_suffix(" America/New_York"));
    let midnight = midnight.and_then(|it| it.parse().ok());
    let midnight = midnight.ok_or(TextError::Line(3))?;
    if provider != "provider synthetic" {
        return Err(TextError::Line(4));
    }
    let contracts = contracts.strip_prefix("contracts ");
    let contracts = contracts.ok_or(TextError::Line(5))?;
    let mut day = Day {
        midnight,
        contracts: format!("{contracts}:{date}"),
        minute: None,
        messages: Vec::new(),
    };
    for (line, number) in lines {
        day.take(line).ok_or(TextError::Line(number))?;
    }
    Ok(TextSession {
        date,
        declared: FeedCapabilities {
            provider: Provider::Synthetic,
            option_quotes: true,
            side_times: true,
            greeks: true,
            max_series: None,
            instruments: vec![InstrumentId::Spx, InstrumentId::Vix],
            sequence: false,
            history: vec![PriceBasis::Mid],
            expired_history: false,
        },
        messages: day.messages,
    })
}

/// What stands before the last line, when that line is its checksum.
fn checked(text: &str) -> Option<&str> {
    let before = text.strip_suffix('\n')?.rfind('\n')?;
    let (content, last) = text.split_at_checked(before + 1)?;
    let sum = Sha256::digest(content);
    let hex: String = sum.iter().map(|byte| format!("{byte:02x}")).collect();
    (last == format!("sha256 {hex}\n")).then_some(content)
}

/// The lines after the header, as far as they are read. A method gives `None` for what it cannot
/// read.
struct Day {
    /// The seconds since 1970 at the midnight with which the day begins.
    midnight: i64,
    /// What the text of each contract begins with: its class, its underlying and the day.
    contracts: String,
    minute: Option<TsNs>,
    messages: Vec<FeedMessage>,
}

impl Day {
    fn take(&mut self, line: &str) -> Option<()> {
        if line.starts_with('#') {
            return Some(());
        }
        if let Some(minute) = line.strip_prefix('@') {
            self.minute = Some(self.time(0, minute)?);
            return Some(());
        }
        let words: Vec<_> = line.split(' ').collect();
        let (first, words) = words.split_first()?;
        if *first == "-" {
            return self.take_bars(words);
        }
        let two_digits = first.len() == 2 && first.bytes().all(|byte| byte.is_ascii_digit());
        let second: i64 = first.parse().ok().filter(|it| two_digits && *it < 60)?;
        let recv_ts = TsNs(self.minute?.0.checked_add(second * SECOND)?);
        let event = self.event(words, recv_ts)?;
        self.messages.push(FeedMessage {
            recv_ts,
            epoch: FeedEpoch(1),
            seq: None,
            event,
        });
        Some(())
    }

    fn event(&self, words: &[&str], now: TsNs) -> Option<FeedEvent> {
        let source_ts = Some(now);
        Some(match words {
            ["connected"] => FeedEvent::Connected,
            ["alive"] => FeedEvent::Alive,
            ["chain", contracts @ ..] => {
                let contracts = contracts.iter().map(|name| self.contract(name));
                let contracts: Vec<_> = contracts.collect::<Option<_>>()?;
                FeedEvent::Chain {
                    underlying: contracts.first()?.underlying(),
                    contracts,
                }
            }
            ["bars", name, frame, basis, from, to] => FeedEvent::Bars {
                series: BarSeries {
                    key: self.key(name)?,
                    time_frame: time_frame(frame)?,
                    basis: basis.parse().ok()?,
                    provider: Provider::Synthetic,
                },
                from: self.day_and_time(from)?,
                to: self.day_and_time(to)?,
                bars: Vec::new(),
                complete: true,
            },
            [name, price] => FeedEvent::Last {
                key: self.key(name)?,
                last: LastPrice {
                    price: price.parse().ok()?,
                    size: None,
                    day_volume: None,
                },
                source_ts,
            },
            [name, "interest", count] => FeedEvent::OpenInterest {
                contract: self.contract(name)?,
                open_interest: count.parse().ok()?,
                source_ts,
            },
            [name, bid, ask] => FeedEvent::Quote {
                key: self.key(name)?,
                bid: side(bid, now)?,
                ask: side(ask, now)?,
            },
            [name, "greeks", delta, gamma, theta, vega, iv] => FeedEvent::Greeks {
                contract: self.contract(name)?,
                greeks: Greeks {
                    delta: Some(delta.parse().ok()?),
                    gamma: Some(gamma.parse().ok()?),
                    theta: Some(theta.parse().ok()?),
                    vega: Some(vega.parse().ok()?),
                    iv: Some(iv.parse().ok()?),
                },
                source_ts,
            },
            _ => return None,
        })
    }

    /// Adds bars to the answer that stands in the line above.
    fn take_bars(&mut self, words: &[&str]) -> Option<()> {
        let (first, texts @ [_, ..]) = words.split_first()? else {
            return None;
        };
        let mut ts = self.day_and_time(first)?;
        let FeedMessage { recv_ts, event, .. } = self.messages.last_mut()?;
        let FeedEvent::Bars { series, bars, .. } = event else {
            return None;
        };
        let length = series.time_frame.seconds() * SECOND;
        for text in texts {
            // A bar that opens after its own receipt would show the future.
            if ts.0 > recv_ts.0 {
                return None;
            }
            bars.push(bar(text, ts)?);
            ts = TsNs(ts.0.checked_add(length)?);
        }
        Some(())
    }

    fn key(&self, name: &str) -> Option<SeriesKey> {
        match name.parse() {
            Ok(instrument) => Some(SeriesKey::Instrument(instrument)),
            Err(_) => self.contract(name).map(SeriesKey::Contract),
        }
    }

    fn contract(&self, name: &str) -> Option<ContractId> {
        let (strike, right) = name.split_at_checked(name.len().checked_sub(1)?)?;
        format!("{}:{strike}:{right}", self.contracts).parse().ok()
    }

    /// Reads `-14/09:30`.
    fn day_and_time(&self, text: &str) -> Option<TsNs> {
        let (day, clock) = text.split_once('/')?;
        self.time(day.parse().ok()?, clock)
    }

    fn time(&self, day: i64, clock: &str) -> Option<TsNs> {
        let minutes = clock.parse::<ClockTime>().ok()?.minutes();
        let seconds = day.checked_mul(24 * 60 * 60)?;
        let seconds = seconds.checked_add(i64::from(minutes) * 60)?;
        let seconds = self.midnight.checked_add(seconds)?;
        seconds.checked_mul(SECOND).map(TsNs)
    }
}

fn side(text: &str, now: TsNs) -> Option<SideChange> {
    if text == "-" {
        return Some(SideChange::Gone);
    }
    let (price, size) = text.split_once('x')?;
    Some(SideChange::Now {
        side: QuoteSide {
            price: price.parse().ok()?,
            size: Some(size.parse().ok()?),
        },
        source_ts: Some(now),
    })
}

fn bar(text: &str, ts: TsNs) -> Option<Bar> {
    let whole = text.strip_suffix('*');
    let prices: Option<Vec<Px>> = whole
        .unwrap_or(text)
        .split('/')
        .map(|price| price.parse().ok())
        .collect();
    let [open, high, low, close] = prices?.try_into().ok()?;
    Some(Bar {
        ts,
        open,
        high,
        low,
        close,
        volume: None,
        origin: BarOrigin::VendorHist,
        partial: whole.is_some(),
    })
}

fn time_frame(word: &str) -> Option<TimeFrame> {
    Some(match word {
        "1m" => TimeFrame::Min1,
        "2m" => TimeFrame::Min2,
        "5m" => TimeFrame::Min5,
        "10m" => TimeFrame::Min10,
        "15m" => TimeFrame::Min15,
        "30m" => TimeFrame::Min30,
        "1h" => TimeFrame::Hour1,
        "1d" => TimeFrame::Day1,
        _ => return None,
    })
}
