//! What becomes of a signal (12 §5, §9.3; 08, Decision). Each strategy that hears it makes a Decision
//! of its own, which ends at the first gate that does not let it pass, or goes on as a proposal.

#[cfg(test)]
pub(super) mod tests;

use super::confirm::{ConfirmRules, confirm};
use super::eval::Moment;
use super::scan::{
    ClockIn, Gated, Memory, OnlyIfRules, TradeWindows, cooling, name, only_if, session_over,
    session_window, side, text,
};
use super::select::{Entry, EntryRules, ExitRules, Proposer, StrikeRules, bucket, select};
use intellect_core::config::SettingValue;
use intellect_core::contract::{ContractId, Right};
use intellect_core::definition::{ScannerId, StrategyId};
use intellect_core::enums::{Book, VogOutcome, WealthPlan};
use intellect_core::id::DecisionId;
use intellect_core::market_types::{Indicator, MarketSnapshot, OptionState};
use intellect_core::num::{Pct, Px, Reading};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::rule::{LookAt, TimeFrame};
use intellect_core::scope::UnderlyingId;
use intellect_core::signal_types::{
    Adjustment, Candles, ConfigReceipt, Decision, Gate, GateRecord, Judged, Outcome, PipelineTrace,
    Resolved, Signal, SignalOn, StrategyRef, StrikeState, Target, TargetSource, TradeProposal,
};
use std::fmt;

/// A version of a strategy on one instrument, ready to judge what it hears (12 §4).
#[derive(Clone, Debug)]
pub struct Strategy {
    pub strategy: StrategyRef,
    /// Its targets and its receipt are those of this one. A strategy whose scanners look at two
    /// instruments is here twice.
    pub instrument: UnderlyingId,
    /// The scanners that it lists. Without one it hears nothing.
    pub scanners: Vec<ScannerId>,
    /// `None`: both sides.
    pub direction: Option<Right>,
    pub windows: TradeWindows,
    pub cooldown_minutes: u32,
    pub only_if: OnlyIfRules,
    pub strike: StrikeRules,
    pub entry: EntryRules,
    pub confirm: ConfirmRules,
    pub exit: ExitRules,
    /// The capital that its trades belong to.
    pub wealth_plan: WealthPlan,
    /// In percent of the risk capital. `None`: it has no limit of its own beside the one of all.
    pub risk_pct: Option<Pct>,
    /// How many of its trades may be open at once.
    pub max_concurrent: u32,
    /// Its positions stay until the cash settlement, so the window before the close leaves them.
    pub holds_to_settlement: bool,
    /// What the configuration says now: every value in force that matters to an entry, by the id of
    /// its field, and the fields that wait (REQ-CFG-009).
    pub receipt: ConfigReceipt,
}

/// What the engine gives to a Decision at its start. It is made once for each signal and strategy:
/// the memory knows an open proposal by its id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrival {
    pub decision_id: DecisionId,
    pub plan_epoch: Option<u64>,
    pub book: Book,
    /// The stages that the signal has passed on its way here (REQ-PERF-005). The later ones are not
    /// known here: whoever takes the Decision further adds them to its `trace`.
    pub trace: PipelineTrace,
}

/// A signal that a strategy hears.
#[derive(Clone, Copy, Debug)]
pub struct Heard<'a> {
    strategy: &'a Strategy,
    signal: &'a Signal,
}

/// Every strategy that lists the scanner and trades this side has the signal for itself (12 §9.3).
/// `strategies` are those that are ACTIVE.
pub fn heard<'a>(
    signal: &'a Signal,
    strategies: impl IntoIterator<Item = &'a Strategy>,
) -> impl Iterator<Item = Heard<'a>> {
    let (instrument, right) = side(&signal.on);
    let own = strategies.into_iter().filter(move |own| {
        let trades = own.direction.is_none_or(|own| own == right);
        trades && own.instrument == instrument && own.scanners.contains(&signal.scanner.id)
    });
    own.map(move |strategy| Heard { strategy, signal })
}

impl Heard<'_> {
    /// Judges the gates of the signal pipeline in their order (12 §5). `Err`: the Decision has ended.
    ///
    /// The memory is asked and written in this one step, so that no signal is judged twice, and a
    /// proposal cools the strategy from its bar on. When it ends, with an order or without one, the
    /// caller hands the Decision to `Memory::learn`.
    pub fn judge(
        self,
        arrival: Arrival,
        market: &MarketSnapshot,
        memory: &mut Memory,
    ) -> Result<Proposed, Box<Decision>> {
        let decision_id = arrival.decision_id;
        let judged = self.pass_the_gates(arrival, market, memory);
        match &judged {
            Ok(_) => memory.propose(decision_id, &self.strategy.strategy.id, self.signal),
            Err(ended) => memory.learn(ended),
        }
        judged
    }

    fn pass_the_gates(
        self,
        arrival: Arrival,
        market: &MarketSnapshot,
        memory: &Memory,
    ) -> Result<Proposed, Box<Decision>> {
        let (own, signal) = (self.strategy, self.signal);
        let id = &own.strategy.id;
        let by = Proposer {
            decision_id: arrival.decision_id,
            strategy: own.strategy.clone(),
            config: own.receipt.config,
        };
        let open = Open {
            arrival,
            strategy: own.strategy.clone(),
            signal: Box::new(signal.clone()),
            contract: None,
            strike: None,
            gates: Vec::new(),
            vog: None,
        };
        if memory.has_heard(id, signal) {
            return Err(open.end(None, None, duplicate(id, signal)));
        }
        let mut open = open
            .pass(session_window(signal, market, &own.windows))?
            .pass(cooling(id, own.cooldown_minutes, signal, memory))?
            .pass(only_if(id, &own.only_if, signal, market))?;

        let selected = select(signal, market, &own.strike, &own.entry);
        open.contract = selected.strike.map(|strike| strike.contract.clone());
        open.strike = selected.strike.map(|strike| stands(strike, market));
        open.gates.push(selected.record);
        let entry = match selected.entry {
            Ok(entry) => entry,
            Err(outcome) => return Err(open.end(None, None, outcome)),
        };

        let confirmed = confirm(id, &own.confirm, signal, entry.strike, market, memory);
        open.vog = confirmed.vog;
        let open = open.pass(confirmed.gated)?;

        let proposal = entry.propose(by, signal, market, &own.entry, &own.exit);
        Ok(Proposed {
            open,
            receipt: own.receipt_of(&entry, &proposal),
            proposal: Box::new(proposal),
            clock: own.windows.clock(),
        })
    }
}

/// The same signal a second time (REQ-SIG-010).
fn duplicate(strategy: &StrategyId, signal: &Signal) -> Outcome {
    let (underlying, right) = side(&signal.on);
    let contract = match &signal.on {
        SignalOn::Contract(contract) => text(contract),
        SignalOn::Instrument { .. } => EvidenceValue::Absent,
    };
    let evidence = [
        ("strategy", text(strategy)),
        ("scanner", text(&signal.scanner.id)),
        ("instrument", text(underlying)),
        ("direction", text(name(right).to_uppercase())),
        ("contract", contract),
        ("bar_close", EvidenceValue::At(signal.bar_close)),
    ];
    Outcome::Suppressed(Reason::new(ReasonCode::DuplicateSignal, evidence))
}

/// EVALUATING, with what the gates gave so far.
#[derive(Debug)]
struct Open {
    arrival: Arrival,
    strategy: StrategyRef,
    signal: Box<Signal>,
    contract: Option<ContractId>,
    strike: Option<StrikeState>,
    gates: Vec<GateRecord>,
    vog: Option<VogOutcome>,
}

impl Open {
    fn pass(mut self, gated: Gated) -> Result<Self, Box<Decision>> {
        self.gates.push(gated.record);
        match gated.ended {
            None => Ok(self),
            Some(outcome) => Err(self.end(None, None, outcome)),
        }
    }

    fn end(
        self,
        proposal: Option<Box<TradeProposal>>,
        receipt: Option<ConfigReceipt>,
        outcome: Outcome,
    ) -> Box<Decision> {
        Box::new(Decision {
            decision_id: self.arrival.decision_id,
            plan_epoch: self.arrival.plan_epoch,
            book: self.arrival.book,
            judged: Judged::Signal {
                strategy: self.strategy,
                signal: self.signal,
                contract: self.contract,
                proposal,
            },
            gates: self.gates,
            vog: self.vog,
            receipt,
            outcome,
            trace: self.arrival.trace,
            strike: self.strike,
        })
    }
}

/// PROPOSED, and APPROVED as long as no order exists (08, Decision). The other judges add their gates
/// (12 §5), and each time the session of the signal is looked at first (T-FSM-340).
///
/// Everybody can read it:
///
/// ```
/// use intellect_core::signal_types::TradeProposal;
/// use trading::signal::decision::Proposed;
///
/// fn read(proposed: &Proposed) -> &TradeProposal {
///     proposed.proposal()
/// }
/// ```
///
/// Nobody can copy one, so that one signal is never two trades (REQ-SIG-010):
///
/// ```compile_fail
/// use trading::signal::decision::Proposed;
///
/// fn copy(proposed: &Proposed) -> Proposed {
///     proposed.clone()
/// }
/// ```
#[derive(Debug)]
pub struct Proposed {
    open: Open,
    proposal: Box<TradeProposal>,
    /// The other judges add the values that they used and what they changed.
    pub receipt: ConfigReceipt,
    clock: ClockIn,
}

impl Proposed {
    pub const fn proposal(&self) -> &TradeProposal {
        &self.proposal
    }

    /// One more gate. `Err`: the Decision has ended, and what was reserved for it ends with it.
    pub fn pass(self, gated: Gated, market: &MarketSnapshot) -> Result<Self, Box<Decision>> {
        self.in_session(market)?.with(gated)
    }

    /// The end as APPROVED, at the moment when the order is made. It proves nothing about the
    /// RiskAuthority: the `ApprovedIntent` does, and only from that an order is built (30).
    pub fn approve(self, market: &MarketSnapshot) -> Box<Decision> {
        match self.in_session(market) {
            Err(ended) => ended,
            Ok(own) => {
                let (proposal, receipt) = (Some(own.proposal), Some(own.receipt));
                own.open.end(proposal, receipt, Outcome::Approved)
            }
        }
    }

    fn in_session(self, market: &MarketSnapshot) -> Result<Self, Box<Decision>> {
        match session_over(&self.open.signal, market, self.clock) {
            None => Ok(self),
            Some(over) => self.with(over),
        }
    }

    fn with(mut self, gated: Gated) -> Result<Self, Box<Decision>> {
        self.open.gates.push(gated.record);
        match gated.ended {
            None => Ok(self),
            Some(outcome) => Err(self.open.end(Some(self.proposal), None, outcome)),
        }
    }
}

impl Strategy {
    /// What the configuration said, with the target that won and what was changed so far.
    fn receipt_of(&self, entry: &Entry<'_>, proposal: &TradeProposal) -> ConfigReceipt {
        let mut receipt = self.receipt.clone();
        let target = proposal.exit.target;
        let instrument = proposal.contract.underlying();
        let mut resolve = |name: &str, value, source| {
            let value = SettingValue::Pct(value);
            receipt
                .resolved
                .insert(name.to_owned(), Resolved { value, source });
        };
        let source = field_of(target, &self.strategy.id, instrument, proposal.market.vix);
        resolve("target_pct", target.pct, source);
        if let Some(tolerance) = entry.tolerance {
            let value = Pct::from_micros(tolerance.cast_signed());
            let source = format!("the table of the tolerances of a delta, for {instrument}");
            resolve("delta_tolerance", value, source);
        }
        if entry.asked != entry.limit {
            receipt.adjustments.push(Adjustment {
                field: "entry_limit".to_owned(),
                configured: SettingValue::Px(entry.asked),
                applied: SettingValue::Px(entry.limit),
                reason_code: ReasonCode::AdjustedToTick,
            });
        }
        receipt
    }
}

/// The id of the field that gave the target (12 §4, 18).
fn field_of(
    target: Target,
    strategy: &StrategyId,
    instrument: UnderlyingId,
    vix: Option<Px>,
) -> String {
    let of_the_lane = format!("lane.{strategy}.target_pct");
    match (target.source, vix) {
        (TargetSource::LaneVixBucket, Some(vix)) => {
            format!("{of_the_lane}_by_vix.{}", bucket(vix))
        }
        (TargetSource::LaneInstrument, _) => format!("{of_the_lane}_by_instrument.{instrument}"),
        (TargetSource::Lane, _) => of_the_lane,
        (TargetSource::Instrument, _) => format!("instrument.{instrument}.default_target_pct"),
        // The target of a strategy has no other source.
        (source, _) => source.to_string(),
    }
}

/// How a strike stands on its own chart of 2 minutes (10 §2). A chart that no rule may read, such as
/// an old one, says nothing of this moment.
fn stands(strike: &OptionState, market: &MarketSnapshot) -> StrikeState {
    let strike = Some(strike);
    let moment = Moment { market, strike };
    let (look_at, time_frame) = (LookAt::OptionStrike, TimeFrame::Min2);
    let chart = moment.chart(look_at, time_frame).ok();
    let line = |indicator| {
        let mut lines = chart?.lines.iter();
        lines.find(|line| line.indicator == indicator)
    };
    let at = |indicator, place: usize| line(indicator)?.values.get(place).copied().flatten();
    let now = |indicator| at(indicator, 0);
    let ema = |length| now(Indicator::Ema { length });
    let momentum = now(Indicator::MoxyMomentum);
    let signal = now(Indicator::MoxySignal);
    let histogram = now(Indicator::MoxyHistogram).zip(at(Indicator::MoxyHistogram, 1));
    let (open, close) = (Indicator::HeikinAshiOpen, Indicator::HeikinAshiClose);
    let candles = line(open).zip(line(close)).map(|(open, close)| {
        let both = open.values.iter().zip(&close.values);
        let mut candles = Candles { green: 0, of: 0 };
        for (open, close) in both.map_while(|(open, close)| open.zip(*close)) {
            candles.of += 1;
            candles.green += u32::from(close > open);
        }
        candles
    });
    StrikeState {
        ema_8: ema(8),
        ema_21: ema(21),
        ema_50: ema(50),
        sma_18: now(Indicator::Sma { length: 18 }),
        moxy_bullish: momentum
            .zip(signal)
            .map(|(momentum, signal)| momentum > signal),
        moxy_up: histogram.map(|(now, before)| now > before),
        moxy_above_zero: momentum.map(|momentum| momentum > Reading::from_millionths(0)),
        candles: candles.filter(|candles| candles.of > 0),
        bars: moment
            .find(look_at, time_frame)
            .map(|(_, chart)| chart.stored_bars),
    }
}

/// The plan step of an entry whose size no stage bounds (30 §3a). `why` is the word of the
/// RiskAuthority for it, such as "plan not connected". The simulator and a paper account are sized by
/// the risk settings alone then. With real money nothing is entered.
pub fn without_a_plan(plan: WealthPlan, book: Book, why: impl fmt::Display) -> Gated {
    let values = [("plan", text(plan)), ("stage", text(why))];
    let ended = (book == Book::Live).then(|| {
        let evidence = [
            ("plan", text(plan)),
            ("environment", text("live")),
            ("cause", text("NOT_CONNECTED")),
        ];
        Outcome::NoTrade(Reason::new(ReasonCode::PlanCapitalUnknown, evidence))
    });
    Gated::of_values(Gate::PlanStep, values, ended)
}
