//! "Confirm" of a strategy: the last gate before a proposal. It reads the own chart of the strike
//! that was selected (12 §6).

#[cfg(test)]
mod tests;

use super::eval::{Conditions, GateRules, Moment, Preset, evaluate, evaluate_to_the_end};
use super::scan::{Gated, Memory, SECOND, is_over, text, what_they_gave};
use intellect_core::definition::StrategyId;
use intellect_core::enums::VogOutcome;
use intellect_core::market_types::{ChartNeed, MarketSnapshot, OptionState};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::rule::{LookAt, TimeFrame};
use intellect_core::signal_types::{
    Gate, GateRecord, NodeResult, Outcome, Signal, SkipReason, Verdict,
};

/// The chart of the strike on which the data are judged.
const OWN_CHART: (LookAt, TimeFrame) = (LookAt::OptionStrike, TimeFrame::Min2);
/// This gate in words that the owner reads.
const THE_CHECK: &str = "the last check before an entry";
/// What the owner reads after missing data, after a condition that this build cannot use, and after an
/// error in the gate.
const IS_THE_RULE: &str =
    "This is the rule working. Nothing to do: the next signal is checked again";
const CHOOSE_ANOTHER: &str =
    "Open the strategy in Studio, and correct that condition or choose another one";
const IS_A_FAULT: &str =
    "This is a fault of Intellect, not of your strategy. The next signal is checked again";

/// How a strategy confirms a strike. It is the same for both sides: the price of the option has to
/// rise.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfirmRules {
    pub gate: GateRules,
    /// Without enough market data an entry goes on. It never does against a condition that fails,
    /// with one that the engine does not know, or after an error in the gate (REQ-SIG-008, 12 §6).
    pub bypass: bool,
    pub min_bars: u32,
    pub max_last_bar_age_min: u32,
    /// Bars of the current session.
    pub fresh_bars: u32,
    pub no_go_cooldown_s: u32,
}

/// What the fifth gate gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirmed {
    pub gated: Gated,
    /// `None`: nothing was judged, because the gate is off or waits after a NO_GO.
    pub vog: Option<VogOutcome>,
}

impl ConfirmRules {
    /// What has to be kept ready for it. The data are judged on a chart that no condition has to
    /// name.
    pub fn needs(&self) -> Vec<ChartNeed> {
        let mut needs = self.gate.needs();
        if self.gate.preset == Preset::Off {
            return needs;
        }
        let mut charts = needs.iter_mut();
        match charts.find(|need| (need.look_at, need.time_frame) == OWN_CHART) {
            Some(need) => need.warmup_bars = need.warmup_bars.max(self.min_bars),
            None => needs.push(ChartNeed {
                look_at: OWN_CHART.0,
                time_frame: OWN_CHART.1,
                warmup_bars: self.min_bars,
                bars: 1,
                indicators: Vec::new(),
            }),
        }
        needs
    }
}

/// The fifth gate: whether the data are enough, then the conditions (REQ-SIG-007 to 009).
///
/// A strike that this strategy refused is not judged again until its pause is over. At exactly that
/// time it is.
pub fn confirm(
    strategy: &StrategyId,
    rules: &ConfirmRules,
    signal: &Signal,
    strike: &OptionState,
    market: &MarketSnapshot,
    memory: &Memory,
) -> Confirmed {
    let preset = ("preset", text(rules.gate.preset));
    if rules.gate.preset == Preset::Off {
        let gated = Gated::of_values(Gate::Vog, [preset], None);
        return Confirmed { gated, vog: None };
    }
    let key = (strategy.clone(), strike.contract.clone());
    let last_no_go = memory.refused.get(&key).copied();
    let pause = rules.no_go_cooldown_s;
    let waits = last_no_go.is_some_and(|last| !is_over(last, pause.into(), signal.bar_close));
    let data = Data::of(strike, market);
    let fault = data.fault(rules);
    let (given, conditions) = match &fault {
        _ if waits => (Verdict::Fail, Vec::new()),
        Some(fault) if !rules.bypass => (Verdict::Skip(fault.skip), Vec::new()),
        _ => judge_twice(&rules.gate.conditions, market, strike),
    };
    let has = |reason| {
        let skip = Some(Verdict::Skip(reason));
        conditions.iter().any(|node| node.verdict == skip)
    };
    let no_result = |why| format!("no result from {THE_CHECK}, because {why}");
    // The market data are there, and the engine did not build from them what a condition reads. This
    // is said before anything that is missing.
    let error = has(SkipReason::NotBuilt).then(|| Fault {
        skip: SkipReason::NotBuilt,
        rule: "gate_error".to_owned(),
        cause: no_result("Intellect could not work out one of its conditions"),
    });
    let is_unknown = has(SkipReason::RuleUnsupported);
    // The bypass is for missing market data alone.
    let bypass = rules.bypass && error.is_none() && !is_unknown;
    let fault = error.or(fault);
    let verdict = match (&fault, given) {
        (Some(fault), Verdict::Pass) => Verdict::Skip(fault.skip),
        _ => given,
    };
    let vog = match verdict {
        _ if waits => None,
        Verdict::Fail => Some(VogOutcome::NoGo),
        Verdict::Pass => Some(VogOutcome::Go),
        Verdict::Skip(_) if bypass => Some(VogOutcome::Bypassed),
        Verdict::Skip(_) => Some(VogOutcome::InsufficientData),
    };
    let contract = ("contract", text(&strike.contract));
    let ended = match vog {
        Some(VogOutcome::Go | VogOutcome::Bypassed) => None,
        Some(VogOutcome::InsufficientData) => {
            // It is named when it alone is in the way: with the bypass, missing data would go on.
            let is_in_the_way =
                rules.bypass || verdict == Verdict::Skip(SkipReason::RuleUnsupported);
            let (cause, next_step) = match &fault {
                Some(error) if error.skip == SkipReason::NotBuilt => {
                    (error.cause.clone(), IS_A_FAULT)
                }
                _ if is_unknown && is_in_the_way => {
                    let why = "this version of Intellect cannot use one of its conditions";
                    (no_result(why), CHOOSE_ANOTHER)
                }
                Some(fault) => (fault.cause.clone(), IS_THE_RULE),
                None => {
                    let cause = format!("no usable value for a condition of {THE_CHECK}");
                    (cause, IS_THE_RULE)
                }
            };
            let evidence = [
                ("bars", number(data.bars)),
                ("required", number(rules.min_bars)),
                contract,
                ("cause", text(cause)),
                ("next_step", text(next_step)),
            ];
            Some(Reason::new(ReasonCode::VogInsufficientData, evidence))
        }
        Some(VogOutcome::NoGo) | None => {
            let since = format!(", and {pause} seconds have not gone by since");
            let since = if waits { since } else { String::new() };
            let evidence = [
                ("strategy", text(strategy)),
                contract,
                ("cause", text(format!("it did not pass {THE_CHECK}{since}"))),
                (
                    "conditions",
                    what_they_gave("confirm.condition", &conditions),
                ),
            ];
            Some(Reason::new(ReasonCode::VogNoGo, evidence))
        }
    };
    let absent = EvidenceValue::Absent;
    let values = [
        preset,
        ("bypass", EvidenceValue::Flag(rules.bypass)),
        ("bars", number(data.bars)),
        ("min_bars", number(rules.min_bars)),
        (
            "last_bar_age_ms",
            data.age_ms.map_or(absent.clone(), EvidenceValue::Integer),
        ),
        ("max_last_bar_age_min", number(rules.max_last_bar_age_min)),
        ("session_bars", number(data.session_bars)),
        ("fresh_bars", number(rules.fresh_bars)),
        (
            "data_rule",
            fault.map_or(absent.clone(), |fault| text(fault.rule)),
        ),
        ("last_no_go", last_no_go.map_or(absent, EvidenceValue::At)),
        ("no_go_cooldown_s", number(pause)),
    ];
    let values = values.map(|(name, value)| (name.to_owned(), value));
    let record = GateRecord {
        gate: Gate::Vog,
        verdict: ended.as_ref().map_or(Verdict::Pass, |_| verdict),
        values: values.into(),
        conditions,
    };
    let ended = ended.map(Outcome::Suppressed);
    let gated = Gated { record, ended };
    Confirmed { gated, vog }
}

/// Only a PASS of 12 §10 is a PASS. A FAIL is one also when a missing value hides it there, so what
/// each condition gave is that of the second time (12 §6).
fn judge_twice(
    conditions: &Conditions,
    market: &MarketSnapshot,
    strike: &OptionState,
) -> (Verdict, Vec<NodeResult>) {
    let (first, _) = evaluate(conditions, market, Some(strike));
    let (second, nodes) = evaluate_to_the_end(conditions, market, strike);
    let fails = second == Verdict::Fail;
    (if fails { second } else { first }, nodes)
}

fn number(value: u32) -> EvidenceValue {
    EvidenceValue::Integer(value.into())
}

/// What the data rules read.
struct Data {
    /// Whether the chart is there at all.
    kept: bool,
    bars: u32,
    session_bars: u32,
    /// Since the close of the newest completed bar.
    age_ms: Option<i64>,
}

/// A data rule that does not hold, or an error in the gate.
struct Fault {
    skip: SkipReason,
    /// As 12 §6 names it, for the record.
    rule: String,
    /// What is missing, in plain words.
    cause: String,
}

impl Data {
    fn of(strike: &OptionState, market: &MarketSnapshot) -> Self {
        let (look_at, time_frame) = OWN_CHART;
        let strike = Some(strike);
        let moment = Moment { market, strike };
        let chart = moment.find(look_at, time_frame).map(|(_, chart)| chart);
        let newest = chart.and_then(|chart| chart.bars.first());
        let age = newest.map(|bar| {
            let close = bar.ts.0.saturating_add(time_frame.seconds() * SECOND);
            market.at.0.saturating_sub(close)
        });
        Self {
            kept: chart.is_some(),
            bars: chart.map_or(0, |chart| chart.stored_bars),
            session_bars: chart.map_or(0, |chart| chart.session_bars),
            // Rounded up, so that a bar that is too old never looks as if it were not.
            age_ms: age.map(|age| age / 1_000_000 + i64::from(age % 1_000_000 > 0)),
        }
    }

    /// The first rule that does not hold. At exactly its number a rule holds.
    fn fault(&self, rules: &ConfirmRules) -> Option<Fault> {
        let (bars, min_bars) = (self.bars, rules.min_bars);
        let (today, fresh_bars) = (self.session_bars, rules.fresh_bars);
        let minutes = rules.max_last_bar_age_min;
        if bars < min_bars {
            let evidence = match self.kept {
                true => format!("subscribed_but_only_{bars}_bars"),
                false => "contract_not_in_cache".to_owned(),
            };
            Some(Fault {
                skip: SkipReason::InsufficientBars,
                rule: format!("bars:{bars}/{min_bars} {evidence}"),
                cause: format!("only {bars} of the {min_bars} price bars that {THE_CHECK} needs"),
            })
        } else if self
            .age_ms
            .is_none_or(|age| age > i64::from(minutes) * 60_000)
        {
            Some(Fault {
                skip: SkipReason::Stale,
                rule: "last_bar_age".to_owned(),
                cause: match today {
                    0 => "no price bar of today yet".to_owned(),
                    _ => format!("no price bar that is at most {minutes} min old"),
                },
            })
        } else if today < fresh_bars {
            Some(Fault {
                skip: SkipReason::InsufficientBars,
                rule: "fresh_bars".to_owned(),
                cause: format!(
                    "only {today} of the {fresh_bars} price bars of this session that {THE_CHECK} \
                     needs"
                ),
            })
        } else {
            None
        }
    }
}
