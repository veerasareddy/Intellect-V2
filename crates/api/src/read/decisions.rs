//! The scanners, the signal tape and the decision log as a page sees them (19 §4). A signal is known
//! only by the Decision of a strategy that heard it (12 §5).

#[cfg(test)]
mod tests;

use crate::read::trades::{Around, TradesError, page, shown};
use crate::types::identity::Id;
use crate::types::studio::{
    ConditionGroup, ConditionNode, ConditionOutcome, ConditionResult, DecisionDetail,
    DecisionMarket, DecisionOutcome, DecisionRow, Decisions, DecisionsRequest, DefinitionBody,
    EndedBy, EntryGreeks, EvaluatedDefinition, GateVerdict, HeikinAshiCount, JudgedCondition,
    JudgedGate, JudgedGroup, JudgedNode, ScannerRow, Scanners, SignalTape, StrikeReadings,
    TapeDecision, TapeRow, TracedStage,
};
use crate::types::text::{OptionSide, Text, Word};
use crate::types::trading::OptionContract;
use intellect_core::id::DecisionId;
use intellect_core::market_types::Timed;
use intellect_core::rule::{LookAt, TimeFrame};
use intellect_core::scope::InstrumentId;
use intellect_core::signal_types::{
    EntryMarket, GroupKind, ScannerRef, SignalOn, SkipReason, Stamp, StrategyRef, StrikeState,
    Verdict,
};
use intellect_core::time::TsNs;
use std::collections::BTreeMap;
use storage::read::trading::Moment;
use storage::read::trading::decisions::{
    self as stored, DecisionsAsked, NodeRow, Place, SignalRow,
};

/// The most rows of an answer, and those of the snapshot of the topic `decisions` (19 §5).
pub const MOST: u32 = 200;

type Result<T> = std::result::Result<T, TradesError>;

/// The rows of an answer at one moment, and the names of what they are about.
#[derive(Debug, Default)]
pub struct Logged {
    decisions: Vec<stored::DecisionRow>,
    scanners: Vec<stored::ScannerRow>,
    names: BTreeMap<String, String>,
    /// Of the one Decision that was asked for.
    market: Option<EntryMarket>,
    /// Older Decisions follow.
    more: bool,
}

impl Logged {
    /// What the topics `decisions` and `scanners` have. `midnight` is the beginning of the day.
    pub fn newest(moment: &Moment<'_>, midnight: TsNs) -> Result<Self> {
        let log = Self::page(moment, &DecisionsAsked::default(), MOST)?;
        let scanners = moment.scanners(midnight)?;
        Ok(Self { scanners, ..log })
    }

    /// The Decisions that the request asks for, whose `instrument` is this one.
    pub fn of_list(
        moment: &Moment<'_>,
        request: &DecisionsRequest,
        instrument: Option<InstrumentId>,
    ) -> Result<Self> {
        let asked = DecisionsAsked {
            before: request.before.map(|id| id.0),
            instrument,
            outcome: request.outcome.map(DecisionOutcome::word),
            of_signals: false,
        };
        Self::page(moment, &asked, request.limit)
    }

    pub fn of_decision(moment: &Moment<'_>, decision_id: &DecisionId) -> Result<Self> {
        let decision = moment.decision(decision_id)?;
        let log = Self::of(moment, decision.into_iter().collect(), vec![])?;
        let market = moment.market_of(decision_id)?;
        Ok(Self { market, ..log })
    }

    fn page(moment: &Moment<'_>, asked: &DecisionsAsked, limit: u32) -> Result<Self> {
        let read = |limit| moment.decisions(asked, limit);
        let (decisions, more) = page(limit, read)?;
        let log = Self::of(moment, decisions, vec![])?;
        Ok(Self { more, ..log })
    }

    pub fn of_tape(moment: &Moment<'_>, limit: u32) -> Result<Self> {
        let asked = DecisionsAsked {
            of_signals: true,
            ..DecisionsAsked::default()
        };
        Self::page(moment, &asked, limit)
    }

    pub fn of_scanners(moment: &Moment<'_>, midnight: TsNs) -> Result<Self> {
        Self::of(moment, vec![], moment.scanners(midnight)?)
    }

    fn of(
        moment: &Moment<'_>,
        decisions: Vec<stored::DecisionRow>,
        scanners: Vec<stored::ScannerRow>,
    ) -> Result<Self> {
        let names = moment.names()?;
        Ok(Self {
            decisions,
            scanners,
            names,
            ..Self::default()
        })
    }

    /// The answer to `decisions.list`, and the snapshot of the topic `decisions`.
    pub fn decisions(&self, around: &dyn Around) -> Result<Decisions> {
        let shown = self.shown(around);
        let decisions = self.decisions.iter().map(|row| shown.decision(row));
        Ok(Decisions {
            decisions: decisions.collect::<Result<_>>()?,
            more: self.more,
        })
    }

    /// The answer to `decisions.get`. `None`: there is no such Decision.
    pub fn decision(&self, around: &dyn Around) -> Result<Option<DecisionDetail>> {
        let shown = self.shown(around);
        let first = self.decisions.first();
        let market = self.market.as_ref().map(|it| market(it, around));
        first.map(|row| shown.detail(row, market)).transpose()
    }

    /// The answer to `signals.tape`.
    pub fn tape(&self, around: &dyn Around) -> Result<SignalTape> {
        let shown = self.shown(around);
        let rows = self.decisions.iter();
        let signals = rows.filter_map(|row| shown.signal(row).transpose());
        Ok(SignalTape {
            signals: signals.collect::<Result<_>>()?,
            more: self.more,
        })
    }

    /// The answer to `scanners.list`, and the snapshot of the topic `scanners`. One whose version this
    /// build cannot read is in the Studio alone, which says so. `labels` are the names of the
    /// conditions in the catalogue, by their types.
    pub fn scanners(&self, labels: &BTreeMap<String, String>, around: &dyn Around) -> Scanners {
        let scanners = self.scanners.iter();
        Scanners {
            scanners: scanners
                .filter_map(|row| scanner(row, labels, around))
                .collect(),
        }
    }

    fn shown<'a>(&'a self, around: &'a dyn Around) -> Shown<'a> {
        let names = &self.names;
        Shown { around, names }
    }
}

struct Shown<'a> {
    around: &'a dyn Around,
    names: &'a BTreeMap<String, String>,
}

fn scanner(
    row: &stored::ScannerRow,
    labels: &BTreeMap<String, String>,
    around: &dyn Around,
) -> Option<ScannerRow> {
    let body = serde_json::from_str(&row.body).ok()?;
    let sentence = crate::ops::studio::sentence(&body);
    let DefinitionBody::Scanner(body) = body else {
        return None;
    };
    let condition = body.condition.as_ref()?;
    let (time_frame, per_strike) = frame_of(condition)?;
    let cooldown = body.cooldown_seconds?.checked_mul(1_000_000_000)?;
    let cools = row
        .last_signal
        .map(|at| TsNs(at.0.saturating_add(cooldown)));
    let cools = cools.filter(|until| around.now().0 < until.0);
    Some(ScannerRow {
        id: Text(row.id.clone()),
        name: row.name.clone(),
        state: Word(row.state),
        per_strike,
        instrument: Text(body.instrument?.parse().ok()?),
        direction: body.direction?,
        sentence,
        trigger: trigger(condition, labels),
        time_frame: Word(time_frame),
        price_min: body.price_min.filter(|_| per_strike),
        price_max: body.price_max.filter(|_| per_strike),
        last_signal: row.last_signal.map(|at| around.time(at)),
        cooling_until: cools.map(|until| around.time(until)),
        signals_today: row.is_heard.then_some(row.signals_since),
    })
}

/// What this version of a scanner waits for. `None`: this build cannot read it.
pub fn trigger_of(
    moment: &Moment<'_>,
    scanner: &ScannerRef,
    labels: &BTreeMap<String, String>,
) -> Result<Option<String>> {
    let body = moment.scanner_body(scanner)?;
    let body = body.and_then(|body| serde_json::from_str(&body).ok());
    let Some(DefinitionBody::Scanner(body)) = body else {
        return Ok(None);
    };
    Ok(body.condition.map(|it| trigger(&it, labels)))
}

/// The tree in words. A condition that this build does not know stands there by its type.
fn trigger(group: &ConditionGroup, labels: &BTreeMap<String, String>) -> String {
    let members = group.members.iter().map(|member| match member {
        ConditionNode::Condition(own) => {
            labels.get(&own.rule_type).unwrap_or(&own.rule_type).clone()
        }
        ConditionNode::Group(inner) if inner.members.len() > 1 => {
            format!("({})", trigger(inner, labels))
        }
        ConditionNode::Group(inner) => trigger(inner, labels),
    });
    let members: Vec<_> = members.collect();
    match group.group.0 {
        GroupKind::All => members.join(" and "),
        GroupKind::Any => members.join(" or "),
        // None of them is true (12 §10).
        GroupKind::Not if members.len() > 1 => format!("not ({})", members.join(" or ")),
        GroupKind::Not => format!("not {}", members.join(" or ")),
    }
}

fn readings(it: &StrikeState) -> StrikeReadings {
    StrikeReadings {
        ema_8: it.ema_8.map(Text),
        ema_21: it.ema_21.map(Text),
        ema_50: it.ema_50.map(Text),
        sma_18: it.sma_18.map(Text),
        moxy_bullish: it.moxy_bullish,
        moxy_up: it.moxy_up,
        moxy_above_zero: it.moxy_above_zero,
        heikin_ashi: it.candles.map(|it| HeikinAshiCount {
            green: it.green,
            of: it.of,
        }),
        bars: it.bars,
    }
}

fn market(it: &EntryMarket, around: &dyn Around) -> DecisionMarket {
    let figures = it.figures;
    DecisionMarket {
        at: around.time_with_ms(it.at),
        underlying: it.underlying.map(Text),
        atm_strike: it.atm_strike.map(Text),
        bid: it.quote.bid.map(|side| Text(side.value.price)),
        ask: it.quote.ask.map(|side| Text(side.value.price)),
        greeks: it.greeks.map(|Timed { value: it, .. }| EntryGreeks {
            delta: it.delta.map(Text),
            gamma: it.gamma.map(Text),
            theta: it.theta.map(Text),
            vega: it.vega.map(Text),
            iv: it.iv.map(Text),
        }),
        vix: it.vix.map(Text),
        atm_iv: figures.atm_iv.map(Text),
        iv_rank: figures.iv_rank.map(Text),
        expected_move: figures.expected_move.map(Text),
        put_call: figures.put_call.map(Text),
        net_gex: figures.net_gex.map(Text),
        max_pain: figures.max_pain.map(Text),
    }
}

/// The smallest time frame of its conditions, and whether one of them looks at the option strike.
fn frame_of(group: &ConditionGroup) -> Option<(TimeFrame, bool)> {
    let members = group.members.iter().filter_map(|member| match member {
        ConditionNode::Group(inner) => frame_of(inner),
        ConditionNode::Condition(own) => {
            let per_strike = own.look_at == String::from(LookAt::OptionStrike);
            Some((own.time_frame.0, per_strike))
        }
    });
    members.reduce(|(frame, strike), (other, too)| (frame.min(other), strike || too))
}

impl Shown<'_> {
    fn decision(&self, row: &stored::DecisionRow) -> Result<DecisionRow> {
        let signal = row.judged.signal.as_ref();
        let of_contract = row.contract.as_ref().map(|it| it.right().into());
        let side = of_contract.or_else(|| signal.map(side_of));
        Ok(DecisionRow {
            decision_id: Id(row.decision_id),
            at: self.around.time(row.at),
            book: Word(row.book),
            scanner: row.scanner.as_ref().map(|it| self.scanner(it)),
            strategy: row.strategy.as_ref().map(|it| self.strategy(it)),
            instrument: Text(row.instrument),
            side: side.ok_or(TradesError::NoContract(row.decision_id))?,
            contract_id: row.contract.clone().map(Text),
            contract: row.contract.clone().map(OptionContract::from),
            outcome: outcome_of(row)?,
            ended_by: ended_by(row),
            vog: row.judged.vog.map(Word),
            bars: signal.map(|it| it.bar_count),
            readings: row.strike.as_ref().map(readings),
            trade_id: row.trade_id.map(Id),
        })
    }

    fn detail(
        &self,
        row: &stored::DecisionRow,
        market: Option<DecisionMarket>,
    ) -> Result<DecisionDetail> {
        let signal = row.judged.signal.as_ref();
        let gates = row.judged.gates.iter().map(|it| JudgedGate {
            gate: Word(it.gate),
            verdict: verdict(it.verdict),
            values: it.values.clone(),
            conditions: it.conditions.iter().map(node).collect(),
        });
        Ok(DecisionDetail {
            row: self.decision(row)?,
            signal: signal.map_or(vec![], |it| it.conditions.iter().map(node).collect()),
            gates: gates.collect(),
            market,
            trace: trace(&row.trace),
        })
    }

    /// `None`: no signal began it.
    fn signal(&self, row: &stored::DecisionRow) -> Result<Option<TapeRow>> {
        let judged = (&row.judged.signal, &row.scanner, &row.strategy);
        let (Some(signal), Some(scanner), Some(strategy)) = judged else {
            return Ok(None);
        };
        let contract = match &signal.on {
            SignalOn::Contract(contract) => Some(contract.clone()),
            SignalOn::Instrument { .. } => None,
        };
        Ok(Some(TapeRow {
            at: self.around.time(signal.bar_close),
            scanner: self.scanner(scanner),
            instrument: Text(row.instrument),
            side: side_of(signal),
            contract_id: contract.clone().map(Text),
            contract: contract.map(OptionContract::from),
            price: signal.price.map(Text),
            decision: Some(TapeDecision {
                decision_id: Id(row.decision_id),
                strategy: self.strategy(strategy),
                outcome: outcome_of(row)?,
                ended_by: ended_by(row),
            }),
        }))
    }

    fn scanner(&self, it: &ScannerRef) -> EvaluatedDefinition {
        EvaluatedDefinition::named(it.id.to_string(), it.version, self.names)
    }

    fn strategy(&self, it: &StrategyRef) -> EvaluatedDefinition {
        EvaluatedDefinition::named(it.id.to_string(), it.version, self.names)
    }
}

fn side_of(signal: &SignalRow) -> OptionSide {
    let right = match &signal.on {
        SignalOn::Contract(contract) => contract.right(),
        SignalOn::Instrument { right, .. } => *right,
    };
    right.into()
}

fn outcome_of(row: &stored::DecisionRow) -> Result<DecisionOutcome> {
    use DecisionOutcome::{Approved, NoTrade, Suppressed};
    let mut all = [Approved, NoTrade, Suppressed].into_iter();
    let found = all.find(|it| it.word() == row.outcome);
    found.ok_or_else(|| TradesError::NoSuchState(row.outcome.clone()))
}

fn ended_by(row: &stored::DecisionRow) -> Option<EndedBy> {
    let reason = shown(row.judged.reason.as_ref()?);
    Some(EndedBy {
        // Only the last one can be anything but a PASS.
        gate: row.judged.gates.last().map(|it| Word(it.gate)),
        reason_code: Text(reason.reason_code),
        message: reason.message,
    })
}

const fn verdict(it: Verdict) -> GateVerdict {
    match it {
        Verdict::Pass => GateVerdict::Pass,
        Verdict::Fail => GateVerdict::Fail,
        Verdict::Skip(_) => GateVerdict::Skip,
    }
}

fn node(row: &NodeRow) -> JudgedNode {
    let (result, reason) = match row.verdict {
        None => (ConditionOutcome::NotEvaluated, None),
        Some(Verdict::Pass) => (ConditionOutcome::Pass, None),
        Some(Verdict::Fail) => (ConditionOutcome::Fail, None),
        Some(Verdict::Skip(reason)) => (ConditionOutcome::Skip, Some(reason)),
    };
    let path = row.path.clone();
    match &row.node {
        Place::Group(group) => JudgedNode::Group(JudgedGroup {
            path,
            group: Word(*group),
            result,
        }),
        Place::Condition {
            look_at,
            time_frame,
            rule_type,
            values,
        } => JudgedNode::Condition(JudgedCondition {
            condition: ConditionResult {
                path,
                on: *look_at,
                frame: Word(*time_frame),
                rule_type: rule_type.clone(),
                result,
                reason: reason.map(|it| format!("{it}: {}", why(it))),
            },
            values: values.clone(),
        }),
    }
}

/// Why a condition could not be judged (12 §10).
const fn why(skipped: SkipReason) -> &'static str {
    match skipped {
        SkipReason::InsufficientBars => "there were not enough completed bars",
        SkipReason::Stale => "the newest bar was too old, or the feed had stopped",
        SkipReason::NoBars => "there was no bar",
        SkipReason::NoValue => "the indicator had no value on the bar",
        SkipReason::NoVolume => "the bars had no volume",
        SkipReason::FrameNotBuilt => "bars of this length are not built",
        SkipReason::NotBuilt => "this condition is not built yet",
        SkipReason::RuleUnsupported => "this version of the app does not know the condition",
    }
}

/// How long each stage took after the one before it.
fn trace(stamps: &[Stamp]) -> Vec<TracedStage> {
    let before = [None].into_iter().chain(stamps.iter().map(Some));
    let stages = before.zip(stamps).map(|(before, stamp)| TracedStage {
        stage: Word(stamp.stage),
        took_us: before.and_then(|before| {
            let took = stamp.at.0.checked_sub(before.at.0)?;
            u64::try_from(took).ok().map(|ns| ns / 1_000)
        }),
    });
    stages.collect()
}
