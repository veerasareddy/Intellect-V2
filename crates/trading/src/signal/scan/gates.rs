//! The gates that judge a signal for a strategy before a strike is chosen (12 §5).

use super::windows::{ClockIn, TradeWindows};
use super::{Memory, contains, instrument, is_over, side};
use crate::signal::eval::{GateRules, place};
use intellect_core::contract::Right;
use intellect_core::definition::StrategyId;
use intellect_core::market_types::{InstrumentState, MarketSnapshot};
use intellect_core::reason::{Evidence, EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::UnderlyingId;
use intellect_core::signal_types::{Gate, GateRecord, Node, NodeResult, Outcome, Signal, Verdict};

/// What a gate gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gated {
    pub record: GateRecord,
    /// `Some`: the Decision ends here, in this way.
    pub ended: Option<Outcome>,
}

impl Gated {
    /// A gate that compares values. It passes when there is no reason against it.
    fn of_values<const N: usize>(
        gate: Gate,
        values: [(&str, EvidenceValue); N],
        reason: Option<Reason>,
    ) -> Self {
        let verdict = if reason.is_none() {
            Verdict::Pass
        } else {
            Verdict::Fail
        };
        let values = values.map(|(name, value)| (name.to_owned(), value));
        Self {
            record: GateRecord {
                gate,
                verdict,
                values: values.into(),
                conditions: Vec::new(),
            },
            ended: reason.map(Outcome::Suppressed),
        }
    }
}

fn text(value: impl ToString) -> EvidenceValue {
    EvidenceValue::Text(value.to_string())
}

/// The first gate: the regular session of the signal's bar, then the trade windows. A session
/// includes its start and excludes its end, as a window does, and what is compared is the close of
/// the bar. So the bar that closes with the session is outside.
pub fn session_window(signal: &Signal, market: &MarketSnapshot, windows: &TradeWindows) -> Gated {
    let (underlying, _) = side(&signal.on);
    let state = instrument(market, underlying);
    let at = signal.bar_close;
    let session = state.and_then(|state| state.session.as_ref());
    let session = session.filter(|it| contains(it.regular.open, it.regular.close, at));
    let window = session.and_then(|session| windows.open_at(at, session));
    let reason = match (session, &window) {
        (None, _) => Some(session_closed(underlying, state, windows.clock())),
        (Some(session), None) => {
            let time = windows.time_at(at, session);
            let cause = format!("{time} is outside the trade windows of this strategy: {windows}");
            let evidence = [("cause", text(cause))];
            Some(Reason::new(ReasonCode::TradeWindowClosed, evidence))
        }
        (Some(_), Some(_)) => None,
    };
    let absent = || EvidenceValue::Absent;
    let values = [
        (
            "session_date",
            session.map_or_else(absent, |it| text(it.date)),
        ),
        ("bar_close", EvidenceValue::At(at)),
        ("windows", text(windows)),
        ("window", window.map_or_else(absent, EvidenceValue::Text)),
    ];
    Gated::of_values(Gate::SessionWindow, values, reason)
}

/// A signal ends with its session and is never carried into the next one (12 §5).
fn session_closed(
    underlying: UnderlyingId,
    state: Option<&InstrumentState>,
    clock: ClockIn,
) -> Reason {
    let ended = state.and_then(|state| state.ended);
    let next = state.and_then(|state| state.session.as_ref());
    let next = next.and_then(|session| {
        let time = clock(&session.zone, session.regular.open)?;
        Some(format!("{} {time} {}", session.date, session.zone))
    });
    let unknown = |what: &str| text(format!("a {what} that is not known yet"));
    let evidence = [
        ("instrument", text(underlying)),
        ("session_date", ended.map_or_else(|| unknown("date"), text)),
        ("next_open", next.map_or_else(|| unknown("time"), text)),
        (
            "next_step",
            text("Nothing to do: a signal ends with its session"),
        ),
    ];
    Reason::new(ReasonCode::SessionClosed, evidence)
}

/// The second gate: how long ago the strategy traded the same scanner on the same side
/// (REQ-SIG-013). At exactly the cooldown it is over.
pub fn cooling(
    strategy: &StrategyId,
    cooldown_minutes: u32,
    signal: &Signal,
    memory: &Memory,
) -> Gated {
    let (underlying, right) = side(&signal.on);
    let scanner = &signal.scanner.id;
    let key = (strategy.clone(), scanner.clone(), underlying, right);
    let last = memory.traded.get(&key).copied();
    let seconds = i64::from(cooldown_minutes) * 60;
    let minutes = EvidenceValue::Integer(cooldown_minutes.into());
    let cools = last.filter(|last| !is_over(*last, seconds, signal.bar_close));
    let reason = cools.map(|last| {
        let evidence = [
            ("strategy", text(strategy)),
            ("scanner", text(scanner)),
            ("instrument", text(underlying)),
            ("direction", text(name(right).to_uppercase())),
            ("last_trade", EvidenceValue::At(last)),
            ("cooldown_minutes", minutes.clone()),
        ];
        Reason::new(ReasonCode::SignalCooling, evidence)
    });
    let last = last.map_or(EvidenceValue::Absent, EvidenceValue::At);
    let values = [("last_trade", last), ("cooldown_minutes", minutes)];
    Gated::of_values(Gate::SignalCooling, values, reason)
}

/// "Only if" of a strategy: each side has rules of its own (12 §3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnlyIfRules {
    pub call: GateRules,
    pub put: GateRules,
}

/// The third gate: "Only if", with the rules of the side of the signal (12 §3).
pub fn only_if(
    strategy: &StrategyId,
    rules: &OnlyIfRules,
    signal: &Signal,
    market: &MarketSnapshot,
) -> Gated {
    let (_, right) = side(&signal.on);
    let own = match right {
        Right::Call => &rules.call,
        Right::Put => &rules.put,
    };
    let record = own.judge(Gate::StrategyRules, market, None);
    let ended = (record.verdict != Verdict::Pass).then(|| {
        let tree = format!("only_if.{}.condition", name(right));
        let conditions = record.conditions.iter();
        let conditions = conditions.filter_map(|node| what_it_gave(&tree, node));
        let evidence = [
            ("strategy", text(strategy)),
            ("conditions", EvidenceValue::Items(conditions.collect())),
        ];
        Outcome::Suppressed(Reason::new(ReasonCode::StrategyRuleFailed, evidence))
    });
    Gated { record, ended }
}

/// The side of a gate in a definition (19 §4).
const fn name(right: Right) -> &'static str {
    match right {
        Right::Call => "call",
        Right::Put => "put",
    }
}

/// `None` for a group: its conditions are in the list.
fn what_it_gave(tree: &str, node: &NodeResult) -> Option<Evidence> {
    let Node::Condition { rule_type, .. } = &node.node else {
        return None;
    };
    let result = match node.verdict {
        Some(Verdict::Pass) => "PASS".to_owned(),
        Some(Verdict::Fail) => "FAIL".to_owned(),
        Some(Verdict::Skip(reason)) => format!("SKIP {reason}"),
        None => "NOT_EVALUATED".to_owned(),
    };
    let evidence = [
        ("path", place(tree, &node.path)),
        ("rule_type", rule_type.clone()),
        ("result", result),
    ];
    let evidence = evidence.map(|(name, value)| (name.to_owned(), EvidenceValue::Text(value)));
    Some(evidence.into())
}
