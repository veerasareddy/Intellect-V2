//! The strike, the entry price and the target of a strategy (12 §4). What comes out is a proposal
//! without a size (30 §1).

#[cfg(test)]
mod tests;

use super::eval::not_valid;
use super::scan::{Gated, instrument, mid, name, side, text};
use intellect_core::config::VixBucket;
use intellect_core::contract::{ContractId, OptionSeries, Right};
use intellect_core::enums::{FeedQuality, Shield};
use intellect_core::id::{ConfigVersion, DecisionId};
use intellect_core::market_types::{
    Chain, InstrumentState, MarketSnapshot, NoChain, OptionState, Unqualified,
};
use intellect_core::num::{Pct, Px, Reading};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::{InstrumentId, UnderlyingId};
use intellect_core::signal_types::{
    EntryBasis, EntryMarket, EntryTerms, ExitTerms, Gate, GateRecord, Outcome, Signal, SignalOn,
    StrategyRef, Target, TargetSource, TradeProposal,
};
use std::error::Error;
use std::fmt;

/// How a strategy chooses its strike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StrikeRules {
    /// Take the strike of the signal when its scanner chose one.
    pub from_signal: bool,
    /// Without a sign: the delta of a put is below zero.
    pub target_delta: Pct,
}

/// How a strategy prices its entry. It is always a limit order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntryRules {
    pub basis: EntryBasis,
    /// How far below that quote.
    pub discount: Pct,
    pub timeout_s: u32,
}

/// How a strategy leaves a trade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExitRules {
    pub shield: Shield,
    pub targets: Targets,
}

/// What the fourth gate gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selected<'a> {
    pub record: GateRecord,
    /// The strike that was found, also when the gate refused it.
    pub strike: Option<&'a OptionState>,
    /// `Err`: the Decision ends here, in this way.
    pub entry: Result<Entry<'a>, Outcome>,
}

/// A strike with the price at which it is to be bought.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry<'a> {
    state: &'a InstrumentState,
    series: &'a OptionSeries,
    pub strike: &'a OptionState,
    /// How far its delta may be from the target, in millionths. `None`: the scanner chose it.
    pub tolerance: Option<u64>,
    /// What the strategy asks for, before it was put on a price step.
    pub asked: Px,
    pub limit: Px,
}

/// The fourth gate: the strike, from the series of today's session and no other.
///
/// Nothing is tried a second time: a strike that cannot be bought ends the Decision, and its
/// neighbour is not taken in its place (REQ-SIG-018).
pub fn select<'a>(
    signal: &Signal,
    market: &'a MarketSnapshot,
    rules: &StrikeRules,
    entry: &EntryRules,
) -> Selected<'a> {
    let (underlying, right) = side(&signal.on);
    let named = match &signal.on {
        SignalOn::Contract(contract) if rules.from_signal => Some(contract),
        _ => None,
    };
    let target = rules.target_delta.micros().unsigned_abs();
    let tolerance = tolerance(underlying, target);
    let state = instrument(market, underlying);
    let today = series_of_today(underlying, state);

    let strikes = today.iter().flat_map(|(_, chain)| &chain.contracts);
    let mut strikes = strikes.map(|strike| &**strike);
    // How far its delta is from the target. The strike of the signal is taken with any delta, and
    // without one it is as far away as can be. M1-92 turns that case into `GREEKS_STALE`.
    let near = match named {
        Some(contract) => strikes
            .find(|strike| strike.contract == *contract)
            .map(|strike| (delta(strike).map_or(u64::MAX, |_| 0), strike)),
        None => strikes
            .filter(|strike| strike.contract.right() == right)
            .filter_map(|strike| Some((size(delta(strike)?).abs_diff(target), strike)))
            .min_by_key(|(off, strike)| (*off, strike.contract.strike())),
    };
    let strike = near.filter(|(off, _)| *off <= tolerance);
    let strike = strike.map(|(_, strike)| strike);

    let nearest = near.map(|(_, strike)| strike);
    let entry = today.and_then(|(state, chain)| {
        // What a feed that is not live lacks says nothing about the market.
        live(state).map_err(Outcome::Suppressed)?;
        let none = || no_strike(underlying, right, [target, tolerance], nearest);
        let strike = strike.ok_or_else(|| Outcome::Suppressed(none()))?;
        let [asked, limit] = price(strike, &chain.series, entry).map_err(Outcome::Suppressed)?;
        Ok(Entry {
            state,
            series: &chain.series,
            strike,
            tolerance: named.is_none().then_some(tolerance),
            asked,
            limit,
        })
    });

    let of_delta = |value: u64| match named {
        Some(_) => EvidenceValue::Absent,
        None => ratio(value),
    };
    let price_at = |price: fn(&Entry<'_>) -> Px| {
        let price = entry.as_ref().ok().map(price);
        price.map_or(EvidenceValue::Absent, EvidenceValue::Price)
    };
    let session = state.and_then(|state| state.session.as_ref());
    let values = [
        ("session_date", or_absent(session.map(|it| it.date))),
        ("expiry", or_absent(strike.map(|it| it.contract.expiry()))),
        ("contract", or_absent(strike.map(|it| &it.contract))),
        ("target_delta", of_delta(target)),
        ("tolerance", of_delta(tolerance)),
        ("delta", reading(strike.and_then(delta))),
        ("greeks_age_ms", greeks_age(market, strike)),
        ("asked", price_at(|entry| entry.asked)),
        ("limit", price_at(|entry| entry.limit)),
    ];
    let ended = entry.as_ref().err().cloned();
    Selected {
        record: Gated::of_values(Gate::StrikeSelection, values, ended).record,
        strike,
        entry,
    }
}

/// The chain of the series that expires on the session date. No later expiry is ever taken.
fn series_of_today(
    underlying: UnderlyingId,
    state: Option<&InstrumentState>,
) -> Result<(&InstrumentState, &Chain), Outcome> {
    let known = state.and_then(|state| Some((state, state.session.as_ref()?.date)));
    let (class, date) = match known {
        Some((state, date)) => match &state.chain {
            Ok(chain) if chain.series.expiry == date => return Ok((state, chain)),
            Ok(chain) => (&chain.series.class, date),
            Err(NoChain::NoSeriesToday(class)) => (class, date),
            Err(NoChain::CalendarUnknown { .. } | NoChain::AnalyticsOnly) => {
                return Err(calendar_unknown(underlying, Some(&state.chain)));
            }
        },
        None => {
            return Err(calendar_unknown(
                underlying,
                state.map(|state| &state.chain),
            ));
        }
    };
    let evidence = [
        ("instrument", text(underlying)),
        ("trading_class", text(class)),
        ("session_date", text(date)),
    ];
    Err(Outcome::NoTrade(Reason::new(
        ReasonCode::NoSeriesToday,
        evidence,
    )))
}

/// The chain says from when to when the calendar goes. Without it nothing is known of the instrument.
fn calendar_unknown(underlying: UnderlyingId, chain: Option<&Result<Chain, NoChain>>) -> Outcome {
    let calendar = match chain {
        Some(Err(NoChain::CalendarUnknown { from, to })) => Some((from, to)),
        _ => None,
    };
    let unknown = || text("a date that is not known yet");
    let evidence = [
        ("instrument", text(underlying)),
        (
            "from",
            calendar.map_or_else(unknown, |(from, _)| text(from)),
        ),
        ("to", calendar.map_or_else(unknown, |(_, to)| text(to))),
    ];
    Outcome::Suppressed(Reason::new(ReasonCode::CalendarUnknown, evidence))
}

/// The table of 12 §4, in millionths. A target up to 0.34 is out of the money, and between that and
/// 0.45 the base holds.
const fn tolerance(underlying: UnderlyingId, target: u64) -> u64 {
    match (target, underlying) {
        (450_000.., _) => 20_000,
        (340_001.., _) => 30_000,
        (_, UnderlyingId::Spx) => 60_000,
        (_, UnderlyingId::Spy | UnderlyingId::Qqq) => 50_000,
    }
}

fn delta(strike: &OptionState) -> Option<Reading> {
    strike.greeks.and_then(|greeks| greeks.value.delta)
}

const fn size(delta: Reading) -> u64 {
    delta.millionths().unsigned_abs()
}

fn no_strike(
    underlying: UnderlyingId,
    right: Right,
    [target, tolerance]: [u64; 2],
    nearest: Option<&OptionState>,
) -> Reason {
    let evidence = [
        ("instrument", text(underlying)),
        ("direction", text(name(right).to_uppercase())),
        ("target_delta", ratio(target)),
        ("tolerance", ratio(tolerance)),
        ("nearest", or_absent(nearest.map(|it| &it.contract))),
        ("delta", reading(nearest.and_then(delta))),
    ];
    Reason::new(ReasonCode::NoStrikeInTolerance, evidence)
}

/// The price that the strategy asks for, and the limit: the price step at or below it.
fn price(
    strike: &OptionState,
    series: &OptionSeries,
    rules: &EntryRules,
) -> Result<[Px; 2], Reason> {
    let missing = Unqualified::SideMissing;
    let quote = match rules.basis {
        EntryBasis::Bid => strike.quote.bid.map(|side| side.value.price),
        EntryBasis::Ask => strike.quote.ask.map(|side| side.value.price),
        EntryBasis::Mid => mid(strike),
    };
    let quote = strike.qualified.and(quote.ok_or(missing));
    let quote = quote.map_err(|why| not_qualified(&strike.contract, why))?;
    let limit = |asked: Px| {
        series
            .tick_grid
            .down(asked)
            .filter(|limit| limit.micros() > 0)
    };
    let asked = below(quote, rules.discount);
    let priced = asked.and_then(|asked| Some([asked, limit(asked)?]));
    priced.ok_or_else(|| {
        let cause = "the price for the order is below the smallest price step";
        refused(&strike.contract, &"PRICE_BELOW_STEP", cause)
    })
}

/// No entry is decided on an instrument whose feed is anything but LIVE (REQ-MD-002). The trading
/// core asks it too, before an entry leaves.
pub fn live(state: &InstrumentState) -> Result<(), Reason> {
    if state.feed == FeedQuality::Live {
        return Ok(());
    }
    let evidence = [
        ("instrument", text(state.instrument)),
        ("feed", text(state.feed)),
    ];
    Err(Reason::new(ReasonCode::FeedStale, evidence))
}

/// The refusal of a quote that is not good enough to act on. The trading core gives it too, before
/// an entry leaves.
pub fn not_qualified(contract: &ContractId, why: Unqualified) -> Reason {
    refused(contract, &why, in_words(why))
}

fn refused(contract: &ContractId, state: &dyn fmt::Display, cause: &str) -> Reason {
    let evidence = [
        ("contract", text(contract)),
        ("state", text(state)),
        ("cause", text(cause)),
    ];
    Reason::new(ReasonCode::QuoteNotQualified, evidence)
}

/// A price less a part of it, rounded down. `None` when no price can hold it.
fn below(price: Px, part: Pct) -> Option<Px> {
    let left = 1_000_000 - i128::from(part.micros());
    let micros = i128::from(price.micros()) * left / 1_000_000;
    i64::try_from(micros).ok().map(Px::from_micros)
}

const fn in_words(why: Unqualified) -> &'static str {
    match why {
        Unqualified::Warming => "it has only just begun to arrive",
        Unqualified::SideMissing => "its bid or its ask is missing",
        Unqualified::Crossed => "its bid is above its ask",
        Unqualified::ZeroSize => "its bid or its ask is for no contract",
        Unqualified::BidStale => "its bid is too old",
        Unqualified::AskStale => "its ask is too old",
        Unqualified::EpochChanged => "it is from before the market data were connected again",
        Unqualified::Unconfirmed => "nothing shows that it is still the current one",
    }
}

fn greeks_age(market: &MarketSnapshot, strike: Option<&OptionState>) -> EvidenceValue {
    let greeks = strike.and_then(|strike| strike.greeks);
    greeks.map_or(EvidenceValue::Absent, |greeks| {
        let since = greeks.source_ts.unwrap_or(greeks.recv_ts);
        EvidenceValue::Integer(market.at.0.saturating_sub(since.0) / 1_000_000)
    })
}

fn or_absent(value: Option<impl fmt::Display>) -> EvidenceValue {
    value.map_or(EvidenceValue::Absent, text)
}

fn reading(value: Option<Reading>) -> EvidenceValue {
    value.map_or(EvidenceValue::Absent, EvidenceValue::Reading)
}

fn ratio(millionths: u64) -> EvidenceValue {
    let millionths = i64::try_from(millionths).unwrap_or(i64::MAX);
    EvidenceValue::Reading(Reading::from_millionths(millionths))
}

/// Who proposes an entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposer {
    pub decision_id: DecisionId,
    pub strategy: StrategyRef,
    pub config: ConfigVersion,
}

impl Entry<'_> {
    pub fn propose(
        &self,
        by: Proposer,
        signal: &Signal,
        market: &MarketSnapshot,
        entry: &EntryRules,
        exit: &ExitRules,
    ) -> TradeProposal {
        let market = entry_market(market, self.state, Some(self.strike));
        TradeProposal {
            decision_id: by.decision_id,
            strategy: by.strategy,
            scanner: signal.scanner.clone(),
            config: by.config,
            contract: self.strike.contract.clone(),
            series_version: self.series.series_version,
            entry: EntryTerms {
                basis: entry.basis,
                limit: self.limit,
                timeout_s: entry.timeout_s,
            },
            exit: ExitTerms {
                shield: exit.shield,
                target: exit.targets.at(market.vix),
            },
            market,
        }
    }
}

/// What an entry in this contract is decided on, whoever decides it. Without a state of the contract
/// it has no quote.
pub fn entry_market(
    market: &MarketSnapshot,
    instrument: &InstrumentState,
    contract: Option<&OptionState>,
) -> EntryMarket {
    let underlying = instrument.last.map(|last| last.value.price);
    let strikes = instrument.chain.iter().flat_map(|chain| &chain.contracts);
    let strikes = strikes.map(|strike| strike.contract.strike());
    let atm_strike = underlying.and_then(|price| {
        strikes.min_by_key(|strike| (strike.micros().abs_diff(price.micros()), *strike))
    });
    EntryMarket {
        at: market.at,
        underlying,
        atm_strike,
        quote: contract.map_or_else(Default::default, |it| it.quote),
        greeks: contract.and_then(|it| it.greeks),
        vix: vix(market),
        figures: instrument.figures,
    }
}

/// The value of the VIX, only while its feed is LIVE (10 §3).
fn vix(market: &MarketSnapshot) -> Option<Px> {
    let mut instruments = market.instruments.iter();
    let vix = instruments.find(|state| state.instrument == InstrumentId::Vix)?;
    let last = vix.last.filter(|_| vix.feed == FeedQuality::Live);
    last.map(|last| last.value.price)
}

/// The profit targets that a strategy has on one instrument. The first place with a value wins, and
/// the trade keeps the value with its source (12 §4, REQ-SIG-017).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Targets {
    by_vix: [Option<Pct>; 4],
    otherwise: Target,
}

/// The bucket of a value of the VIX.
pub(super) const fn bucket(vix: Px) -> VixBucket {
    match vix.micros() {
        25_000_000.. => VixBucket::From25,
        20_000_000.. => VixBucket::From20To25,
        15_000_000.. => VixBucket::From15To20,
        _ => VixBucket::Under15,
    }
}

impl Targets {
    /// `by_vix`: in the order of [`VixBucket`]. `instrument` is the default of the instrument, for
    /// every strategy.
    pub fn new(
        by_vix: [Option<Pct>; 4],
        by_instrument: Option<Pct>,
        lane: Option<Pct>,
        instrument: Option<Pct>,
    ) -> Result<Self, NoTarget> {
        let places = [
            (by_instrument, TargetSource::LaneInstrument),
            (lane, TargetSource::Lane),
            (instrument, TargetSource::Instrument),
        ];
        let mut set = places.into_iter().filter_map(|(pct, source)| {
            let pct = pct?;
            Some(Target { pct, source })
        });
        let otherwise = set.next().ok_or(NoTarget)?;
        Ok(Self { by_vix, otherwise })
    }

    /// Whether the value of the VIX can choose the target.
    pub(super) fn read_the_vix(&self) -> bool {
        self.by_vix.iter().any(Option::is_some)
    }

    /// Without a value of the VIX no bucket is guessed.
    fn at(&self, vix: Option<Px>) -> Target {
        let own = vix.and_then(|vix| self.by_vix.get(bucket(vix) as usize));
        own.copied().flatten().map_or(self.otherwise, |pct| Target {
            pct,
            source: TargetSource::LaneVixBucket,
        })
    }
}

/// A strategy without a profit target that holds at every value of the VIX. It cannot be enabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoTarget;

impl fmt::Display for NoTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("There is no profit target that holds at every value of the VIX. Set one")
    }
}

impl Error for NoTarget {}

impl NoTarget {
    /// `strategy` is the id of the definition.
    pub fn reason(self, strategy: &str) -> Reason {
        not_valid(strategy, "target_pct".to_owned(), &self)
    }
}
