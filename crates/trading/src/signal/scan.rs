//! The scanners (12 §1, §2) and the first three gates of a Decision: the session with the trade
//! windows, the cooling and "Only if" (12 §3 to §5).

mod gates;
#[cfg(test)]
mod tests;
mod windows;

pub use gates::{Gated, OnlyIfRules, cooling, only_if, session_window};
pub use windows::{ClockIn, TradeWindows, WindowError};

use super::eval::{Conditions, Moment, evaluate, not_valid};
use intellect_core::contract::Right;
use intellect_core::definition::{ScannerId, StrategyId};
use intellect_core::market_types::{
    ChartNeed, HistoryState, InstrumentState, MarketSnapshot, NoChain, OptionState, Unqualified,
};
use intellect_core::num::{Carried, Pct, Px, fraction};
use intellect_core::reason::Reason;
use intellect_core::rule::{LookAt, TimeFrame};
use intellect_core::scope::{InstrumentId, UnderlyingId};
use intellect_core::signal_types::{
    Decision, Judged, NodeResult, Outcome, ScannerRef, Signal, SignalOn, SkippedStrike,
    StrikeFault, Verdict,
};
use intellect_core::time::TsNs;
use std::collections::HashMap;
use std::error::Error;
use std::fmt;
use std::hash::Hash;
use std::num::NonZeroU32;

const SECOND: i64 = 1_000_000_000;

/// A scanner version, ready to be judged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scanner {
    scanner: ScannerRef,
    instrument: UnderlyingId,
    direction: Right,
    cooldown_s: NonZeroU32,
    conditions: Conditions,
    /// The chart whose bars it is judged at: the smallest time frame that its conditions name.
    clock: (LookAt, TimeFrame),
    /// `Some`: a condition looks at the option strike, so each strike is judged for itself.
    strikes: Option<StrikeFilter>,
}

/// The strikes that a scanner of option strikes looks at (12 §2). Both ends of a range are inside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StrikeFilter {
    price: [Px; 2],
    /// Without a sign: the delta of a put is below zero, and the range is the same for both sides.
    delta: [Pct; 2],
}

/// Why a scanner was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScannerError {
    NoCondition,
    PremiumBand,
    DeltaRange,
    /// A condition looks at the option strike, and nothing says at which strikes.
    NoStrikeFilter,
    /// No condition looks at the option strike, so the filter would be a setting without effect.
    UnusedStrikeFilter,
}

impl fmt::Display for ScannerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoCondition => "A scanner needs at least one condition. Add one",
            Self::PremiumBand => "The lowest premium has to be above zero and below the highest",
            Self::DeltaRange => "The lowest delta has to be above zero and below the highest",
            Self::NoStrikeFilter => {
                "A condition looks at the option strike, so the premium and the delta of the \
                 strikes are needed"
            }
            Self::UnusedStrikeFilter => {
                "No condition looks at the option strike, so a premium and a delta have no \
                 effect. Take them out"
            }
        })
    }
}

impl Error for ScannerError {}

impl ScannerError {
    /// `scanner` is the id of the definition.
    pub fn reason(self, scanner: &str) -> Reason {
        let field = match self {
            Self::NoCondition => "condition",
            Self::PremiumBand | Self::NoStrikeFilter | Self::UnusedStrikeFilter => "price_min",
            Self::DeltaRange => "delta_min",
        };
        not_valid(scanner, field.to_owned(), &self)
    }
}

impl StrikeFilter {
    /// The lowest and the highest of each.
    pub fn new(price: [Px; 2], delta: [Pct; 2]) -> Result<Self, ScannerError> {
        let rises = |[min, max]: [i64; 2]| 0 < min && min < max;
        if !rises(price.map(Px::micros)) {
            Err(ScannerError::PremiumBand)
        } else if !rises(delta.map(Pct::micros)) {
            Err(ScannerError::DeltaRange)
        } else {
            Ok(Self { price, delta })
        }
    }

    /// The price of a strike that is to be judged. `Ok(None)`: it is outside the filter. `Err`: it
    /// cannot be judged, which the signal says (REQ-MD-018).
    fn price_of(&self, strike: &OptionState) -> Result<Option<Px>, StrikeFault> {
        if strike.history != HistoryState::Complete {
            return Err(StrikeFault::History(strike.history));
        }
        strike.qualified.map_err(StrikeFault::Quote)?;
        let price = mid(strike).ok_or(StrikeFault::Quote(Unqualified::SideMissing))?;
        let [min, max] = self.price;
        if !(min..=max).contains(&price) {
            return Ok(None);
        }
        // Without a delta nothing says that the strike is in the range. It is unknown, and not 0.
        let delta = strike.greeks.and_then(|greeks| greeks.value.delta);
        let delta = delta.ok_or(StrikeFault::GreeksStale)?;
        let [min, max] = self.delta.map(|end| end.micros().unsigned_abs());
        let inside = (min..=max).contains(&delta.millionths().unsigned_abs());
        Ok(inside.then_some(price))
    }

    /// How far a price is from the middle of the band, counted twice so that it stays whole.
    fn off_the_middle(&self, price: Px) -> u128 {
        let [min, max] = self.price.map(|end| i128::from(end.micros()));
        (2 * i128::from(price.micros()) - min - max).unsigned_abs()
    }
}

/// The price in the middle of the quote, by the rule of the bars of an option (11 §4).
fn mid(strike: &OptionState) -> Option<Px> {
    let (bid, ask) = strike.quote.bid.zip(strike.quote.ask)?;
    let [bid, ask] = [bid, ask].map(|side| Carried::from(side.value.price).trillionths());
    let mid = fraction(bid + ask, 2).ok()?.read().ok()?;
    Some(Px::from_micros(mid.millionths()))
}

/// A bar that has just closed. The scanners whose clock it is are judged then and at no other
/// moment (12 §2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarClosed {
    pub of: BarOf,
    pub time_frame: TimeFrame,
    /// When it opened.
    pub ts: TsNs,
    pub close: TsNs,
}

/// Whose bar it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarOf {
    Instrument(InstrumentId),
    /// The strikes of this underlying. Their bars close together, and one of them is chosen.
    StrikesOf(UnderlyingId),
}

/// What came of a scanner at the close of a bar. The Decisions and the counts of the Preview (19 §4)
/// are both made of this. That there is nothing to trade is a correct result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scanned {
    /// The evaluator was not asked.
    NotJudged(NotJudged),
    /// The conditions hold nowhere. One that could not be judged is among the answers, as a SKIP.
    NoneHolds(Judgement),
    /// Wherever they hold, the scanner has fired less than its cooldown before.
    Cooled(Judgement),
    Fired(Box<Signal>, Judgement),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotJudged {
    /// The bar is of another chart than the one whose bars it is judged at.
    NotItsClock,
    /// The bar did not close after the start.
    BeforeTheStart,
    /// This bar was judged, or a later one.
    JudgedBefore,
    /// The snapshot does not have the instrument.
    NoInstrument,
    /// The newest completed bar of its clock opened at this time and is another one. `None`: there
    /// is no bar, or no such chart.
    OtherBar(Option<TsNs>),
    NoChain(NoChain),
    /// No strike of its side is inside the filter and can be judged. Those with a fault are named.
    NoStrike(Vec<SkippedStrike>),
}

impl NotJudged {
    /// Whether the bar has had its answer all the same. A strike that has another bar still waits
    /// for this one.
    fn uses_the_bar_up(&self) -> bool {
        let waits = |own: &SkippedStrike| own.fault == StrikeFault::OtherBar;
        matches!(self, Self::NoStrike(skipped) if !skipped.iter().any(waits))
    }
}

/// One evaluation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Judgement {
    /// The instrument, or each strike inside the filter: the nearest to the middle of the band
    /// first, and of two equally near ones the lower strike.
    pub answers: Vec<Answer>,
    pub skipped: Vec<SkippedStrike>,
}

/// What the evaluator said about the instrument or about one strike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub on: SignalOn,
    /// The price of the strike, or the value of the instrument when it has one.
    pub price: Option<Px>,
    /// The completed bars of the clock.
    pub bar_count: u32,
    pub verdict: Verdict,
    pub conditions: Vec<NodeResult>,
}

impl Scanner {
    /// The conditions are those of a tree that Validate has passed.
    pub fn new(
        scanner: ScannerRef,
        (instrument, direction): (UnderlyingId, Right),
        cooldown_s: NonZeroU32,
        conditions: Conditions,
        strikes: Option<StrikeFilter>,
    ) -> Result<Self, ScannerError> {
        let clock = conditions.smallest().ok_or(ScannerError::NoCondition)?;
        match (conditions.look_at_the_strike(), &strikes) {
            (true, None) => Err(ScannerError::NoStrikeFilter),
            (false, Some(_)) => Err(ScannerError::UnusedStrikeFilter),
            _ => Ok(Self {
                scanner,
                instrument,
                direction,
                cooldown_s,
                conditions,
                clock,
                strikes,
            }),
        }
    }

    /// What has to be kept ready for it.
    pub fn needs(&self) -> Vec<ChartNeed> {
        self.conditions.needs()
    }

    /// Judges it at the close of a bar, and once for each bar.
    ///
    /// The memory is asked and written in this one step, so that nothing fires twice on a bar.
    pub fn judge(&self, bar: BarClosed, market: &MarketSnapshot, memory: &mut Memory) -> Scanned {
        let id = &self.scanner.id;
        let judged = self.read(bar, market, memory);
        let why_not = judged.as_ref().err();
        if why_not.is_none_or(NotJudged::uses_the_bar_up) {
            let bar = JudgedBar {
                time_frame: bar.time_frame,
                ts: bar.ts,
                close: bar.close,
            };
            memory.judged.insert(id.clone(), bar);
        }
        let judged = match judged {
            Ok(judged) => judged,
            Err(why) => return Scanned::NotJudged(why),
        };
        let answers = judged.answers.iter();
        let hold: Vec<_> = answers.filter(|it| it.verdict == Verdict::Pass).collect();
        if hold.is_empty() {
            return Scanned::NoneHolds(judged);
        }
        let cooldown = i64::from(self.cooldown_s.get());
        let is_ready = |answer: &&Answer| {
            let last = memory.fired.get(&(id.clone(), answer.on.clone()));
            last.is_none_or(|last| is_over(*last, cooldown, bar.close))
        };
        let Some(first) = hold.into_iter().find(is_ready) else {
            return Scanned::Cooled(judged);
        };
        let key = (id.clone(), first.on.clone());
        memory.fired.insert(key, bar.close);
        let signal = Signal {
            scanner: self.scanner.clone(),
            on: first.on.clone(),
            price: first.price,
            time_frame: bar.time_frame,
            bar_ts: bar.ts,
            bar_close: bar.close,
            bar_count: first.bar_count,
            conditions: first.conditions.clone(),
            skipped: judged.skipped.clone(),
        };
        Scanned::Fired(Box::new(signal), judged)
    }

    /// Reads the conditions, on completed bars of which the newest is the one that has closed.
    fn read(
        &self,
        bar: BarClosed,
        market: &MarketSnapshot,
        memory: &Memory,
    ) -> Result<Judgement, NotJudged> {
        let (look_at, time_frame) = self.clock;
        let clock = match look_at {
            LookAt::Instrument(instrument) => BarOf::Instrument(instrument),
            LookAt::OptionStrike => BarOf::StrikesOf(self.instrument),
        };
        if (bar.of, bar.time_frame) != (clock, time_frame) {
            return Err(NotJudged::NotItsClock);
        }
        if bar.close.0 <= memory.start.0 {
            return Err(NotJudged::BeforeTheStart);
        }
        let last = memory.judged.get(&self.scanner.id);
        if last.is_some_and(|last| !last.is_before(bar)) {
            return Err(NotJudged::JudgedBefore);
        }
        let state = instrument(market, self.instrument).ok_or(NotJudged::NoInstrument)?;
        let strike = None;
        let newest = Moment { market, strike }.newest_bar(look_at, time_frame);
        if look_at != LookAt::OptionStrike && newest != Some(bar.ts) {
            return Err(NotJudged::OtherBar(newest));
        }
        if let Some(filter) = &self.strikes {
            return self.read_strikes(filter, bar, market, state);
        }
        let on = SignalOn::Instrument {
            underlying: self.instrument,
            right: self.direction,
        };
        let price = state.last.map(|last| last.value.price);
        Ok(Judgement {
            answers: vec![self.answer(on, price, &Moment { market, strike })],
            skipped: Vec::new(),
        })
    }

    fn read_strikes(
        &self,
        filter: &StrikeFilter,
        bar: BarClosed,
        market: &MarketSnapshot,
        state: &InstrumentState,
    ) -> Result<Judgement, NotJudged> {
        let (look_at, time_frame) = self.clock;
        let chain = state.chain.as_ref();
        let chain = chain.map_err(|why| NotJudged::NoChain(why.clone()))?;
        let strikes = chain.contracts.iter().map(|strike| &**strike);
        let (mut near, mut skipped) = (Vec::new(), Vec::new());
        for own in strikes.filter(|own| own.contract.right() == self.direction) {
            let strike = Some(own);
            let moment = Moment { market, strike };
            let has_the_bar = moment.newest_bar(look_at, time_frame) == Some(bar.ts);
            let fault = match filter.price_of(own) {
                Ok(None) => continue,
                Ok(Some(price)) if has_the_bar => {
                    let order = (filter.off_the_middle(price), own.contract.strike());
                    let on = SignalOn::Contract(own.contract.clone());
                    near.push((order, self.answer(on, Some(price), &moment)));
                    continue;
                }
                Ok(Some(_)) => StrikeFault::OtherBar,
                Err(fault) => fault,
            };
            let contract = own.contract.clone();
            skipped.push(SkippedStrike { contract, fault });
        }
        if near.is_empty() {
            return Err(NotJudged::NoStrike(skipped));
        }
        near.sort_by_key(|(order, _)| *order);
        Ok(Judgement {
            answers: near.into_iter().map(|(_, answer)| answer).collect(),
            skipped,
        })
    }

    fn answer(&self, on: SignalOn, price: Option<Px>, moment: &Moment<'_>) -> Answer {
        let (look_at, time_frame) = self.clock;
        let (verdict, conditions) = evaluate(&self.conditions, moment.market, moment.strike);
        Answer {
            on,
            price,
            bar_count: moment.stored_bars(look_at, time_frame),
            verdict,
            conditions,
        }
    }
}

fn instrument(market: &MarketSnapshot, id: UnderlyingId) -> Option<&InstrumentState> {
    let mut instruments = market.instruments.iter();
    let state = instruments.find(|state| state.instrument == id.into());
    state.map(|state| &**state)
}

/// Sessions and windows include their start and exclude their end.
fn contains(from: TsNs, to: TsNs, at: TsNs) -> bool {
    (from.0..to.0).contains(&at.0)
}

/// Whether so many seconds have gone by since. At exactly that time they have.
fn is_over(since: TsNs, seconds: i64, at: TsNs) -> bool {
    let passed = i128::from(at.0) - i128::from(since.0);
    passed >= i128::from(seconds) * i128::from(SECOND)
}

/// What a signal is about, as a strategy trades it.
fn side(on: &SignalOn) -> (UnderlyingId, Right) {
    match on {
        SignalOn::Contract(contract) => (contract.underlying(), contract.right()),
        SignalOn::Instrument { underlying, right } => (*underlying, *right),
    }
}

/// At which bar a scanner was judged last, when it fired last on a contract, and when a strategy
/// traded last on a scanner. Each time is the close of the bar, so a replay remembers the same as
/// the day it plays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Memory {
    start: TsNs,
    judged: HashMap<ScannerId, JudgedBar>,
    fired: HashMap<(ScannerId, SignalOn), TsNs>,
    traded: HashMap<TradeKey, TsNs>,
}

/// A call and a put cool apart (REQ-SIG-013).
type TradeKey = (StrategyId, ScannerId, UnderlyingId, Right);

/// The last bar at which a scanner was judged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct JudgedBar {
    time_frame: TimeFrame,
    ts: TsNs,
    close: TsNs,
}

impl JudgedBar {
    /// Of one time frame the bar that opened later is the later one, whatever its close says. A new
    /// version of the scanner can have another time frame.
    fn is_before(self, bar: BarClosed) -> bool {
        self.close.0 < bar.close.0 && (self.time_frame != bar.time_frame || self.ts.0 < bar.ts.0)
    }
}

impl Memory {
    /// Of an engine, or of a replay, that starts at this moment, with the Decisions of the day so
    /// far (04 §4). They do not name the bars at which nothing fired, so no bar that closed before
    /// the start is judged. `None`: a start at or before zero is no moment.
    pub fn since(start: TsNs, decisions: &[Decision]) -> Option<Self> {
        let mut memory = Self {
            start,
            judged: HashMap::new(),
            fired: HashMap::new(),
            traded: HashMap::new(),
        };
        decisions.iter().for_each(|it| memory.learn(it));
        (start.0 > 0).then_some(memory)
    }

    /// Takes in a Decision that has ended.
    pub fn learn(&mut self, decision: &Decision) {
        let Judged::Signal {
            strategy, signal, ..
        } = &decision.judged
        else {
            return;
        };
        let scanner = &signal.scanner.id;
        let bar = JudgedBar {
            time_frame: signal.time_frame,
            ts: signal.bar_ts,
            close: signal.bar_close,
        };
        let last = self.judged.entry(scanner.clone()).or_insert(bar);
        if last.close.0 < bar.close.0 {
            *last = bar;
        }
        let fired = (scanner.clone(), signal.on.clone());
        keep_the_last(&mut self.fired, fired, signal.bar_close);
        if decision.outcome == Outcome::Approved {
            let (instrument, right) = side(&signal.on);
            let traded = (strategy.id.clone(), scanner.clone(), instrument, right);
            keep_the_last(&mut self.traded, traded, signal.bar_close);
        }
    }
}

fn keep_the_last<K: Eq + Hash>(times: &mut HashMap<K, TsNs>, key: K, at: TsNs) {
    let last = times.entry(key).or_insert(at);
    last.0 = last.0.max(at.0);
}
