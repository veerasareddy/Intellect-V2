//! What the options of one instrument say at a moment (11 §6, §6b), and how much of their history
//! is there (§4a).
//!
//! Every figure follows 11 §5a: whole numbers, one fraction for each value, and a comparison of the
//! values as they are read. A figure that lacks any part is unknown and says why. It is never zero,
//! and never the sum of what happens to be there.

mod aggregate;
mod chain;
mod history;
#[cfg(test)]
mod tests;
mod volatility;

pub use aggregate::{Aggregate, AggregateSide, BARS_NEEDED, MoxyPoint};
pub use chain::{GammaExposure, GammaRegime, PutCall, Zones, at_the_money, implied};
pub use history::{Gated, Quiet, Readiness, entry_gate, gated, is_fillable};
pub use volatility::{Favours, MoveCard, Realised, Volatility};

use crate::quotes::{Values, reached};
use crate::registry::{Registry, instant};
use aggregate::STRIKES_NEEDED;
use chain::Chain;
use intellect_core::calendar::{ClockTime, Session};
use intellect_core::contract::ContractId;
use intellect_core::market_types::{Bar, HistoryState, LastPrice, Timed};
use intellect_core::num::{Carried, NumError, Pct, Px, Reading, fraction};
use intellect_core::scope::{InstrumentId, UnderlyingId};
use intellect_core::time::TsNs;
use std::fmt;
use std::sync::Arc;
use volatility::{CLOSES_NEEDED, Moves};

const MINUTE: i64 = 60_000_000_000;

pub type Known<T> = Result<T, Unknown>;

/// What a figure needs of each option.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Delta,
    Gamma,
    Theta,
    Vega,
    Iv,
    OpenInterest,
    /// With the price of the last trade.
    Volume,
}

impl fmt::Display for Part {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Delta => "delta",
            Self::Gamma => "gamma",
            Self::Theta => "theta",
            Self::Vega => "vega",
            Self::Iv => "implied volatility",
            Self::OpenInterest => "open interest",
            Self::Volume => "volume of today",
        })
    }
}

/// Why there is no figure. The owner reads its text beside the "—" (REQ-UI-055).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unknown {
    NoSession,
    NoPrice,
    /// Of those that expire in the session, either no calls or no puts are watched.
    NoOptions,
    Missing {
        part: Part,
        have: usize,
        of: usize,
    },
    /// No two neighbouring strikes have a delta of 0.50 between them.
    NotAtTheMoney,
    NoneInTheBand,
    NoQuote,
    NoPriorClose,
    FewDays {
        have: usize,
    },
    NoIvHistory,
    NoCallsTraded,
    NoOpenInterest,
    EvenGamma,
    /// Too few strikes of the band have a delta and a complete history.
    Warming {
        ready: usize,
        of: usize,
    },
    FewBars {
        have: usize,
    },
    /// What it would be divided by reads as zero.
    NothingToCompare,
    /// A step does not fit its number: a defect, for the log.
    OutOfRange,
}

impl fmt::Display for Unknown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::NoSession => "the calendar knows no session for this moment",
            Self::NoPrice => "the instrument has no price yet",
            Self::NoOptions => {
                "the calls and the puts that expire in this session are not both loaded"
            }
            Self::Missing { part, have, of } => {
                return write!(
                    f,
                    "the {part} is missing for {} of {of} options",
                    of.saturating_sub(*have)
                );
            }
            Self::NotAtTheMoney => {
                "the loaded options do not lie on both sides of the money (delta 0.50)"
            }
            Self::NoneInTheBand => "no option has a delta between 0.10 and 0.70",
            Self::NoQuote => "the option at the money has no bid and ask",
            Self::NoPriorClose => "the close of the session before is not stored",
            Self::FewDays { have } => {
                return write!(
                    f,
                    "{have} daily closes are stored without a hole up to yesterday, and at least \
                     {CLOSES_NEEDED} are needed"
                );
            }
            Self::NoIvHistory => {
                "this needs the implied volatility of 252 earlier sessions, and none is stored yet"
            }
            Self::NoCallsTraded => "no call between delta 0.10 and 0.70 was traded today",
            Self::NoOpenInterest => "no option has any open interest",
            Self::EvenGamma => "calls and puts have the same gamma",
            Self::Warming { ready, of } => {
                return write!(
                    f,
                    "not enough data yet: {ready} of {of} strikes have a delta and a complete \
                     history, and at least {STRIKES_NEEDED} are needed"
                );
            }
            Self::FewBars { have } => {
                return write!(
                    f,
                    "not enough data yet today: {have} of the {BARS_NEEDED} two-minute bars needed"
                );
            }
            Self::NothingToCompare => "what it would be compared with is zero",
            Self::OutOfRange => "this figure could not be worked out, which should never happen",
        };
        f.write_str(text)
    }
}

impl From<NumError> for Unknown {
    fn from(error: NumError) -> Self {
        match error {
            NumError::ZeroDivisor => Self::NothingToCompare,
            _ => Self::OutOfRange,
        }
    }
}

/// An exact step. One that does not fit never wraps round.
fn exact(step: Option<i128>) -> Known<i128> {
    step.ok_or(Unknown::OutOfRange)
}

fn total(parts: impl IntoIterator<Item = i128>) -> Known<i128> {
    let mut parts = parts.into_iter();
    exact(parts.try_fold(0_i128, |sum, part| sum.checked_add(part)))
}

/// One divided by the other, as it is read.
fn ratio(part: Carried, whole: Carried) -> Known<Reading> {
    let part = exact(part.trillionths().checked_mul(Carried::SCALE))?;
    Ok(fraction(part, whole.as_divisor()?)?.read()?)
}

/// The same as a share. It counts millionths too.
fn share(part: Carried, whole: Carried) -> Known<Pct> {
    ratio(part, whole).map(|it| Pct::from_micros(it.millionths()))
}

/// Which of three a value stands for: below the lower border, between the two, or above the upper
/// one. The borders, in millionths, lie between (11 §6b).
fn beside<T>(value: Reading, borders: [i64; 2], [below, between, above]: [T; 3]) -> T {
    let [low, high] = borders;
    match value.millionths() {
        value if value < low => below,
        value if high < value => above,
        _ => between,
    }
}

/// One option that is watched, with what the books hold of it.
#[derive(Clone, Copy)]
pub struct OptionNow<'a> {
    pub contract: &'a ContractId,
    pub values: &'a Values,
    pub history: HistoryState,
    /// Its completed two-minute bars of the mid, the oldest first.
    pub bars: &'a [Bar],
}

/// An instrument at a moment, with its options that are watched.
pub struct Watched<'a> {
    pub registry: &'a Arc<Registry>,
    pub underlying: UnderlyingId,
    pub now: TsNs,
    pub spot: Option<Px>,
    /// The completed daily bars of the instrument, the oldest first.
    pub days: &'a [Bar],
    pub options: &'a [OptionNow<'a>],
}

/// The figures of the Options page, card by card.
#[derive(Debug)]
pub struct Figures {
    pub volatility: Volatility,
    pub expected_move: Known<MoveCard>,
    pub put_call: Known<PutCall>,
    pub gamma: Known<GammaExposure>,
    pub zones: Zones,
    pub moxy: Aggregate,
    pub signal: Vote,
}

impl Watched<'_> {
    fn instrument(&self) -> InstrumentId {
        self.underlying.into()
    }

    pub fn figures(&self) -> Figures {
        let session = self.registry.session(self.instrument(), self.now);
        let session = session.map_err(|_| Unknown::NoSession);
        let spot = self.spot.ok_or(Unknown::NoPrice);
        let chain = session.and_then(|session| Chain::of(self, session));
        let chain = chain.as_ref().map_err(|unknown| *unknown);
        let closes = session.map_or_else(|_| Vec::new(), |session| self.closes(session));

        let volatility = Volatility::of(chain, spot, &closes);
        let moves = session.and_then(|it| Moves::of(spot?, volatility.carried?, it, self.now));
        let expected_move = moves.and_then(|moves| moves.card(spot?, &closes));
        let multiplier = self.registry.instrument(self.instrument()).multiplier;
        let put_call = chain.and_then(|chain| chain.put_call(multiplier));
        let zones = Zones::of(chain, spot, moves.map(|it| it.of_the_day));
        let moxy = Aggregate::of(self, chain);
        let signal = Vote::of([
            expected_move.and_then(|card| card.lean).ok(),
            put_call.map(|card| card.lean).ok(),
            zones.lean.ok(),
            moxy.lean.ok(),
        ]);
        Figures {
            volatility,
            expected_move,
            put_call,
            gamma: chain.and_then(|chain| chain.gamma(spot?, multiplier)),
            zones,
            moxy,
            signal,
        }
    }

    fn closes(&self, session: &Session) -> Vec<Px> {
        closes(self.registry, self.instrument(), session, self.days).collect()
    }
}

/// The closes of the sessions before this one, the newest first, up to the first that is missing:
/// a move over a hole would be one of two days.
fn closes<'a>(
    registry: &'a Registry,
    instrument: InstrumentId,
    session: &'a Session,
    days: &'a [Bar],
) -> impl Iterator<Item = Px> {
    let sessions = registry.sessions(instrument).rev();
    let before = sessions.skip_while(|it| it.date >= session.date);
    before.map_while(|it| {
        let open = it.regular.open.0;
        let at = days.binary_search_by_key(&open, |bar| bar.ts.0).ok()?;
        days.get(at).map(|bar| bar.close)
    })
}

/// The change of a price against the close of the session before, and the same as a share of that
/// close. In the evening the day of the price is still the one that is over. `days`: the completed
/// daily bars of the instrument, the oldest first.
pub fn change(
    registry: &Registry,
    instrument: InstrumentId,
    last: &Timed<LastPrice>,
    days: &[Bar],
) -> Option<(Px, Pct)> {
    let at = reached(last.source_ts, last.recv_ts);
    let ended = registry
        .sessions(instrument)
        .rfind(|it| it.regular.close.0 <= at.0);
    let evening = ended.filter(|it| {
        let last_minute = instant(&it.zone, it.date, ClockTime::from_minutes(1439));
        last_minute.is_some_and(|begins| at.0 < begins.0 + MINUTE)
    });
    let session = evening.or_else(|| registry.session(instrument, at).ok())?;
    let close = closes(registry, instrument, session, days).next()?;
    let change = last.value.price.checked_sub(close).ok()?;
    Some((change, share(change.into(), close.into()).ok()?))
}

/// What a card says of the direction. The price of options and their gamma say nothing of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lean {
    Bull,
    Bear,
    Neutral,
}

/// The vote of the four cards that can lean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vote {
    pub lean: Lean,
    /// `false`: too few cards have a value to say anything, and the lean is NEUTRAL.
    pub enough: bool,
    pub voted: usize,
    pub up: usize,
    pub neither: usize,
    pub down: usize,
}

impl Vote {
    fn of(leans: [Option<Lean>; 4]) -> Self {
        let count = |lean| leans.iter().filter(|it| **it == Some(lean)).count();
        let (up, neither, down) = (count(Lean::Bull), count(Lean::Neutral), count(Lean::Bear));
        let voted = up + neither + down;
        let enough = voted >= 3;
        let lean = if enough && up >= down + 2 {
            Lean::Bull
        } else if enough && down >= up + 2 {
            Lean::Bear
        } else {
            Lean::Neutral
        };
        Self {
            lean,
            enough,
            voted,
            up,
            neither,
            down,
        }
    }
}
