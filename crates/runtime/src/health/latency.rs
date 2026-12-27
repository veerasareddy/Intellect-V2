//! How long the orders take from stage to stage (03 §3), worked out from the traces of the trading
//! core. Only the newest ones count, so a slow hour does not hide in the good ones before it.

use crate::trading_core::OrderTrace;
use api::types::system::{Latency, Percentiles, StageLatency};
use api::types::text::Word;
use intellect_core::scope::VenueId;
use intellect_core::signal_types::Stage;
use intellect_core::time::MonoNs;
use intellect_core::trading_types::OrderPurpose;
use std::collections::VecDeque;

/// How many of the newest times of each stage count.
const KEPT: usize = 10_000;

/// Times in microseconds, each rounded up.
#[derive(Default)]
struct Times {
    kept: VecDeque<u64>,
    /// How many there have been since the start.
    count: u64,
}

impl Times {
    fn add(&mut self, micros: u64) {
        if self.kept.len() >= KEPT {
            self.kept.pop_front();
        }
        self.kept.push_back(micros);
        self.count = self.count.saturating_add(1);
    }

    /// The lowest time that covers so many of a thousand.
    fn covering<const N: usize>(&self, shares: [usize; N]) -> Option<[u64; N]> {
        let mut sorted: Vec<_> = self.kept.iter().copied().collect();
        sorted.sort_unstable();
        let last = sorted.last().copied()?;
        let at = |share: usize| {
            let rank = (sorted.len() * share).div_ceil(1_000);
            sorted.get(rank.saturating_sub(1)).copied()
        };
        Some(shares.map(|share| at(share).unwrap_or(last)))
    }

    fn p999(&self) -> Option<u64> {
        self.covering([999]).map(|[found]| found)
    }

    fn percentiles(&self) -> Option<Percentiles> {
        let [p50_us, p95_us, p99_us, p999_us] = self.covering([500, 950, 990, 999])?;
        Some(Percentiles {
            p50_us,
            p95_us,
            p99_us,
            p999_us,
        })
    }
}

#[derive(Default)]
struct OfStage {
    took: Times,
    queued: Times,
}

#[derive(Default)]
pub(super) struct Latencies {
    /// Each stage at each venue once, in the order in which they first came.
    stages: Vec<((Stage, Option<VenueId>), OfStage)>,
    fill_to_protection: Times,
    signal_to_handoff: Times,
}

fn micros_between(from: MonoNs, to: MonoNs) -> u64 {
    // A clock that went back counts as no time.
    let nanos = u64::try_from(to.0.saturating_sub(from.0)).unwrap_or(0);
    nanos.div_ceil(1_000)
}

/// Whether the stage is one of the way to or from a venue.
const fn has_a_venue(stage: Stage) -> bool {
    matches!(
        stage,
        Stage::SocketWritten
            | Stage::VenueAck
            | Stage::FirstFill
            | Stage::ProtectWritten
            | Stage::ProtectAck
    )
}

impl Latencies {
    pub(super) fn follow(&mut self, trace: &OrderTrace) {
        let mut before = trace.caused_at;
        for stamp in &trace.stamps {
            let venue = has_a_venue(stamp.stage).then_some(trace.venue);
            let took = micros_between(before, stamp.at);
            self.add((stamp.stage, venue), took, stamp.queued_ns);
            before = stamp.at;
        }
        let at = |stage| trace.stamps.iter().find(|it| it.stage == stage);
        if let Some((fill, sent)) = at(Stage::FirstFill).zip(at(Stage::ProtectWritten)) {
            let took = micros_between(fill.at, sent.at);
            self.fill_to_protection.add(took);
        }
        if let (OrderPurpose::Entry, Some(sent)) = (trace.purpose, at(Stage::SocketWritten)) {
            // The first stage is the price that the signal came from.
            let begins = trace.stamps.first().map_or(sent.at, |first| first.at);
            let begins = MonoNs(begins.0.min(trace.caused_at.0));
            self.signal_to_handoff.add(micros_between(begins, sent.at));
        }
    }

    fn add(&mut self, at: (Stage, Option<VenueId>), took: u64, queued_ns: Option<u64>) {
        let known = self.stages.iter_mut().find(|(of, _)| *of == at);
        let mut new = OfStage::default();
        let is_new = known.is_none();
        let of_stage = known.map_or(&mut new, |(_, of_stage)| of_stage);
        of_stage.took.add(took);
        if let Some(queued) = queued_ns {
            of_stage.queued.add(queued.div_ceil(1_000));
        }
        if is_new {
            self.stages.push((at, new));
        }
    }

    pub(super) fn fill_to_protection(&self) -> Option<u64> {
        self.fill_to_protection.p999()
    }

    pub(super) fn signal_to_handoff(&self) -> Option<u64> {
        self.signal_to_handoff.p999()
    }

    pub(super) fn commit(&self) -> Option<u64> {
        let mut stages = self.stages.iter();
        let (_, commits) = stages.find(|((of, _), _)| *of == Stage::JournalCommitted)?;
        commits.took.p999()
    }

    pub(super) fn shown(&self) -> Latency {
        let stages = self.stages.iter().filter_map(|((stage, venue), of)| {
            Some(StageLatency {
                stage: Word(*stage),
                venue: venue.map(Word),
                samples: of.took.count,
                took: of.took.percentiles()?,
                queued: of.queued.percentiles(),
            })
        });
        Latency {
            stages: stages.collect(),
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::trading_core::stamp;
    use intellect_core::id::{OrderId, SeededIds};
    use intellect_core::time::TsNs;
    use intellect_core::trading_types::OrderMark;
    use serde_json::{json, to_value};

    const MILLI: i64 = 1_000_000;

    pub fn trace(purpose: OrderPurpose, stages: &[(Stage, i64)]) -> OrderTrace {
        let mut ids = SeededIds::new(1);
        let at = TsNs(1_800_000_000_000_000_000);
        OrderTrace {
            order_id: OrderId::draw(&mut ids, at).unwrap(),
            purpose,
            venue: VenueId::Sim,
            caused_at: MonoNs(0),
            stamps: stages
                .iter()
                .map(|(it, at)| stamp(*it, MonoNs(*at)))
                .collect(),
            bound: None,
        }
    }

    #[test]
    fn each_stage_counts_from_the_one_before_it() {
        let mut found = Latencies::default();
        assert_eq!(to_value(found.shown()).unwrap(), json!({"stages": []}));
        assert_eq!((found.commit(), found.signal_to_handoff()), (None, None));
        let way = [
            (Stage::OrderBuilt, 2 * MILLI),
            (Stage::JournalCommitted, 7 * MILLI),
            (Stage::SocketWritten, 8 * MILLI + 1),
        ];
        found.follow(&trace(OrderPurpose::Entry, &way));
        let shown = to_value(found.shown()).unwrap();
        let of = |n: usize| {
            let stage = &shown["stages"][n];
            json!([stage["stage"], stage["venue"], stage["took"]["p999_us"]])
        };
        assert_eq!(of(0), json!(["order_built", null, 2_000]));
        assert_eq!(of(1), json!(["journal_committed", null, 5_000]));
        // A part of a microsecond counts as a whole one.
        assert_eq!(of(2), json!(["socket_written", "sim", 1_001]));
        assert_eq!(found.commit(), Some(5_000));
        assert_eq!(found.signal_to_handoff(), Some(8_001));
        assert_eq!(found.fill_to_protection(), None);
    }

    #[test]
    fn the_protection_of_a_fill_counts_from_its_receipt() {
        let mut found = Latencies::default();
        let way = [
            (Stage::FirstFill, MILLI),
            (Stage::OrderBuilt, 3 * MILLI),
            (Stage::ProtectWritten, 41 * MILLI),
        ];
        found.follow(&trace(
            OrderPurpose::Protect(OrderMark::FillProtection),
            &way,
        ));
        assert_eq!(found.fill_to_protection(), Some(40_000));
        assert_eq!(found.signal_to_handoff(), None);
    }

    #[test]
    fn one_slow_time_of_a_thousand_is_covered_and_two_are_not() {
        let mut times = Times::default();
        (0..999).for_each(|_| times.add(1));
        times.add(90);
        assert_eq!(times.p999(), Some(1));
        times.add(90);
        assert_eq!(times.p999(), Some(90));
        // Only the newest count, and the number of all of them stays.
        (0..KEPT).for_each(|_| times.add(3));
        assert_eq!(times.p999(), Some(3));
        assert_eq!(times.count, 1_001 + KEPT as u64);
    }
}
