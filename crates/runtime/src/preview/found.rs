//! What a preview counts and what it shows (19 §4).

use api::ops::studio::condition_results;
use api::types::studio::{
    ConditionOutcome, ConditionResult, ConditionTally, GateVerdict, PreviewCount, PreviewCountKey,
    PreviewGate, PreviewGateName, PreviewOutcome, PreviewSample, PreviewSkipped, PreviewStep,
};
use api::types::text::{Text, Word};
use intellect_core::contract::{ContractId, Right};
use intellect_core::enums::VogOutcome;
use intellect_core::event::DefinitionId;
use intellect_core::num::Px;
use intellect_core::reason::EvidenceValue;
use intellect_core::signal_types::{
    Decision, Gate, GateRecord, Judged, NodeResult, Outcome, Signal, SignalOn, SkipReason, Verdict,
};
use intellect_core::time::TsNs;
use std::collections::BTreeMap;
use trading::signal::scan::{Judgement, NotJudged, Scanned};

/// How many samples a result shows. `samples_total` says how many there are.
const SHOWN: usize = 60;

/// In the order in which the gates run.
const OUTCOMES: [PreviewOutcome; 10] = [
    PreviewOutcome::OutsideWindow,
    PreviewOutcome::Cooling,
    PreviewOutcome::OnlyIfFailed,
    PreviewOutcome::OnlyIfSkipped,
    PreviewOutcome::NoStrike,
    PreviewOutcome::NoGoWait,
    PreviewOutcome::NoGo,
    PreviewOutcome::InsufficientData,
    PreviewOutcome::Bypassed,
    PreviewOutcome::Entry,
];

/// The tree of a condition and its place there. "Only if" has one tree for each side.
type Place = (PreviewGateName, Option<bool>, Vec<u16>);

#[derive(Default)]
pub(super) struct Found {
    moments: u32,
    passed: u32,
    cooled: u32,
    fired: u32,
    /// The moments of a scanner at which no strike was inside its limits.
    no_strike: u32,
    /// Those at which the market data for it were missing.
    no_data: u32,
    /// Of the decisions of a strategy, in the order of `OUTCOMES`.
    ended: [u32; OUTCOMES.len()],
    signals: Samples,
    entries: Samples,
    others: Samples,
    skipped: BTreeMap<String, (SkipReason, u32)>,
    of_scanner: BTreeMap<Place, ConditionTally>,
    of_strategy: BTreeMap<Place, ConditionTally>,
}

/// The first ones, and how many there are.
#[derive(Default)]
struct Samples(Vec<Sample>, u32);

struct Sample {
    at: TsNs,
    outcome: PreviewOutcome,
    signal: Signal,
    contract: Option<ContractId>,
    premium: Option<Px>,
    /// Those of the strategy.
    gates: Vec<(PreviewGateName, GateRecord)>,
}

/// The part of the result that depends on what was found.
pub(super) struct Told {
    pub(super) counts: Vec<PreviewCount>,
    pub(super) samples: Vec<PreviewSample>,
    pub(super) samples_total: u32,
    pub(super) skipped: Vec<PreviewSkipped>,
    pub(super) conditions: Vec<ConditionTally>,
    pub(super) notes: Vec<String>,
}

fn one_more(count: &mut u32) {
    *count = count.saturating_add(1);
}

impl Samples {
    fn add(&mut self, sample: impl FnOnce() -> Sample) {
        one_more(&mut self.1);
        if self.0.len() < SHOWN {
            self.0.push(sample());
        }
    }
}

impl Found {
    pub(super) fn scanned(&mut self, scanned: &Scanned) {
        let judged = match scanned {
            Scanned::NotJudged(why) => {
                match why {
                    NotJudged::NotItsClock
                    | NotJudged::BeforeTheStart
                    | NotJudged::JudgedBefore => {}
                    NotJudged::NoStrike(_) => one_more(&mut self.no_strike),
                    NotJudged::NoInstrument | NotJudged::OtherBar(_) | NotJudged::NoChain(_) => {
                        one_more(&mut self.no_data);
                    }
                }
                return;
            }
            Scanned::NoneHolds(judged) => {
                self.skips_of(judged);
                judged
            }
            Scanned::Cooled(judged) => {
                one_more(&mut self.passed);
                one_more(&mut self.cooled);
                judged
            }
            Scanned::Fired(signal, judged) => {
                one_more(&mut self.passed);
                one_more(&mut self.fired);
                self.signals.add(|| Sample {
                    at: signal.bar_close,
                    outcome: PreviewOutcome::Signal,
                    signal: (**signal).clone(),
                    contract: named(signal).cloned(),
                    premium: named(signal).and(signal.price),
                    gates: Vec::new(),
                });
                judged
            }
        };
        one_more(&mut self.moments);
        for answer in &judged.answers {
            let place = (PreviewGateName::Signal, None);
            tally(&mut self.of_scanner, place, &answer.conditions);
        }
    }

    /// One for the moment, however many strikes could not be judged at it.
    fn skips_of(&mut self, judged: &Judgement) {
        let mut verdicts = judged.answers.iter().map(|answer| answer.verdict);
        let skip = verdicts.find_map(|verdict| match verdict {
            Verdict::Skip(why) => Some(why),
            Verdict::Pass | Verdict::Fail => None,
        });
        if let Some(why) = skip {
            self.skip(why);
        }
    }

    fn skip(&mut self, why: SkipReason) {
        let (_, count) = self.skipped.entry(why.to_string()).or_insert((why, 0));
        one_more(count);
    }

    /// What one strategy made of one signal.
    pub(super) fn decided(&mut self, decision: &Decision) {
        let Judged::Signal {
            signal, contract, ..
        } = &decision.judged
        else {
            return;
        };
        // One that no gate has judged was heard before.
        let Some(outcome) = outcome(decision) else {
            return;
        };
        let places = OUTCOMES.iter().zip(&mut self.ended);
        for (_, count) in places.filter(|(of, _)| **of == outcome) {
            one_more(count);
        }
        let mut gates = Vec::new();
        for record in &decision.gates {
            let is_call = side(&signal.on) == Right::Call;
            let place = match record.gate {
                Gate::StrategyRules if record.conditions.is_empty() => continue,
                Gate::StrategyRules => (PreviewGateName::OnlyIf, Some(is_call)),
                Gate::Vog if decision.vog.is_some() => (PreviewGateName::Confirm, None),
                _ => continue,
            };
            tally(&mut self.of_strategy, place, &record.conditions);
            if let Verdict::Skip(why) = record.verdict {
                self.skip(why);
            }
            gates.push((place.0, record));
        }
        let mut records = decision.gates.iter();
        let chosen = records.find(|record| record.gate == Gate::StrikeSelection);
        let limit = chosen.and_then(|record| record.values.get("limit"));
        let premium = limit.and_then(|value| match value {
            EvidenceValue::Price(limit) => Some(*limit),
            _ => None,
        });
        let samples = match outcome {
            PreviewOutcome::Entry | PreviewOutcome::Bypassed => &mut self.entries,
            _ => &mut self.others,
        };
        samples.add(|| Sample {
            at: signal.bar_close,
            outcome,
            signal: (**signal).clone(),
            contract: contract.clone(),
            premium,
            gates: gates
                .into_iter()
                .map(|(name, it)| (name, it.clone()))
                .collect(),
        });
    }

    /// A strategy tells nothing of the moments of its scanners. Each has a preview of its own.
    pub(super) fn told(&self, id: &DefinitionId, at: &dyn Fn(TsNs) -> String) -> Told {
        let step = |step, count| PreviewCount {
            key: PreviewCountKey::Step(step),
            count,
        };
        let mut notes = Vec::new();
        let mut missed = |count: u32, why: &str| {
            if count > 0 {
                notes.push(format!(
                    "At {count} closed bar(s) a scanner was not judged: {why}."
                ));
            }
        };
        missed(self.no_strike, "no strike was inside its limits");
        missed(self.no_data, "the market data for it were missing");
        let (counts, samples, conditions) = match id {
            DefinitionId::Scanner(_) => {
                let counts = vec![
                    step(PreviewStep::Moments, self.moments),
                    step(PreviewStep::Passed, self.passed),
                    step(PreviewStep::Cooled, self.cooled),
                    step(PreviewStep::Fired, self.fired),
                ];
                (counts, vec![&self.signals], &self.of_scanner)
            }
            DefinitionId::Strategy(_) => {
                let limits = "The limit on open trades and the risk limits are not judged: a \
                              preview places no order, and each entry counts as a trade.";
                notes.push(limits.to_owned());
                let heard = self
                    .ended
                    .iter()
                    .fold(0, |sum: u32, it| sum.saturating_add(*it));
                let mut counts = vec![step(PreviewStep::Heard, heard)];
                counts.extend(OUTCOMES.iter().zip(self.ended).map(|(outcome, count)| {
                    let key = PreviewCountKey::Outcome(*outcome);
                    PreviewCount { key, count }
                }));
                (counts, vec![&self.entries, &self.others], &self.of_strategy)
            }
        };
        let total = samples
            .iter()
            .fold(0, |sum: u32, it| sum.saturating_add(it.1));
        let shown = samples.iter().flat_map(|it| &it.0).take(SHOWN);
        let mut skipped: Vec<_> = self.skipped.values().collect();
        skipped.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        let skipped = skipped.into_iter().map(|(why, count)| PreviewSkipped {
            code: Word(*why),
            count: *count,
        });
        Told {
            counts,
            samples: shown.map(|sample| sample.told(at)).collect(),
            samples_total: total,
            skipped: skipped.collect(),
            conditions: conditions.values().cloned().collect(),
            notes,
        }
    }
}

impl Sample {
    fn told(&self, at: &dyn Fn(TsNs) -> String) -> PreviewSample {
        let mut gates = vec![PreviewGate {
            name: PreviewGateName::Signal,
            verdict: GateVerdict::Pass,
            recorded: condition_results(&self.signal.conditions),
            note: None,
        }];
        gates.extend(self.gates.iter().map(|(name, record)| PreviewGate {
            name: *name,
            verdict: match record.verdict {
                Verdict::Pass => GateVerdict::Pass,
                Verdict::Fail => GateVerdict::Fail,
                Verdict::Skip(_) => GateVerdict::Skip,
            },
            recorded: condition_results(&record.conditions),
            note: match record.values.get("data_rule") {
                Some(EvidenceValue::Text(rule)) => Some(rule.clone()),
                _ => None,
            },
        }));
        PreviewSample {
            at: at(self.at),
            outcome: self.outcome,
            scanner: Text(self.signal.scanner.id.clone()),
            contract: self.contract.clone().map(Text),
            strike: self.contract.as_ref().map(|it| Text(it.strike())),
            premium: self.premium.map(Text),
            gates,
        }
    }
}

/// The strike that the scanner chose, when it looks at option strikes.
fn named(signal: &Signal) -> Option<&ContractId> {
    match &signal.on {
        SignalOn::Contract(contract) => Some(contract),
        SignalOn::Instrument { .. } => None,
    }
}

fn side(on: &SignalOn) -> Right {
    match on {
        SignalOn::Contract(contract) => contract.right(),
        SignalOn::Instrument { right, .. } => *right,
    }
}

/// The gate that ended it says which one it is.
fn outcome(decision: &Decision) -> Option<PreviewOutcome> {
    if decision.outcome == Outcome::Approved {
        let is_bypassed = decision.vog == Some(VogOutcome::Bypassed);
        return Some(match is_bypassed {
            true => PreviewOutcome::Bypassed,
            false => PreviewOutcome::Entry,
        });
    }
    let last = decision.gates.last()?;
    match (last.gate, last.verdict) {
        (Gate::SessionWindow, _) => Some(PreviewOutcome::OutsideWindow),
        (Gate::SignalCooling, _) => Some(PreviewOutcome::Cooling),
        (Gate::StrategyRules, Verdict::Skip(_)) => Some(PreviewOutcome::OnlyIfSkipped),
        (Gate::StrategyRules, _) => Some(PreviewOutcome::OnlyIfFailed),
        (Gate::StrikeSelection, _) => Some(PreviewOutcome::NoStrike),
        (Gate::Vog, _) => Some(match decision.vog {
            Some(VogOutcome::NoGo) => PreviewOutcome::NoGo,
            Some(VogOutcome::InsufficientData) => PreviewOutcome::InsufficientData,
            _ => PreviewOutcome::NoGoWait,
        }),
        _ => None,
    }
}

fn tally(
    into: &mut BTreeMap<Place, ConditionTally>,
    (gate, side): (PreviewGateName, Option<bool>),
    conditions: &[NodeResult],
) {
    for one in condition_results(conditions) {
        let ConditionResult {
            path,
            on,
            frame,
            rule_type,
            result,
            ..
        } = one;
        let row = into.entry((gate, side, path.clone()));
        let row = row.or_insert(ConditionTally {
            gate,
            path,
            rule_type,
            on,
            frame,
            pass: 0,
            fail: 0,
            skip: 0,
            not_evaluated: 0,
        });
        one_more(match result {
            ConditionOutcome::Pass => &mut row.pass,
            ConditionOutcome::Fail => &mut row.fail,
            ConditionOutcome::Skip => &mut row.skip,
            ConditionOutcome::NotEvaluated => &mut row.not_evaluated,
        });
    }
}
