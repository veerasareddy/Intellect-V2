//! How much of the option history is there (11 §4a, §6b).

use super::{OptionNow, Watched, share};
use intellect_core::calendar::Span;
use intellect_core::contract::ContractId;
use intellect_core::market_types::HistoryState;
use intellect_core::num::{Carried, Pct};
use intellect_core::time::TsNs;

const TWO_MINUTES: i64 = 120_000_000_000;
/// A stretch longer than this is reported (11 §4, Gaps).
const QUIET: i64 = 5 * TWO_MINUTES;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Readiness {
    pub complete: usize,
    pub fillable: usize,
    /// The one as a share of the other. `None` when nothing can be filled.
    pub share: Option<Pct>,
    pub entries_open: bool,
    /// Those of today. They are no holes: the feed was there, and the mark did not change.
    pub quiet: Vec<Quiet>,
}

/// A part of the regular session in which the mark of a contract did not change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quiet {
    pub contract: ContractId,
    pub stretch: Span,
}

/// Whether a history can be filled: that of every contract but those that are listed late or that
/// the vendor does not have.
pub fn is_fillable(state: HistoryState) -> bool {
    !matches!(
        state,
        HistoryState::ListedLate | HistoryState::VendorUnavailable
    )
}

/// The share that opens the entries, of `md.history.entry_gate_coverage_pct`, which is in percent:
/// 1 is all of them. A share that has no six decimals is rounded up: the gate never asks for less
/// than the owner did.
pub fn entry_gate(percent: Pct) -> Pct {
    let percent = percent.micros();
    Pct::from_micros(percent / 100 + i64::from(percent % 100 > 0))
}

/// What the gate of REQ-MD-022 says of the histories of the contracts that expire in a session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gated {
    pub complete: usize,
    pub fillable: usize,
    /// The one as a share of the other. `None` when nothing can be filled.
    pub share: Option<Pct>,
    pub entries_open: bool,
}

/// `gate`: the share that opens the entries, as `entry_gate` gives it. The trading core asks it of
/// the contracts of a snapshot, the Options page of those that it watches.
pub fn gated(histories: impl Iterator<Item = HistoryState>, gate: Pct) -> Gated {
    let fillable: Vec<_> = histories.filter(|state| is_fillable(*state)).collect();
    let complete = fillable
        .iter()
        .filter(|state| **state == HistoryState::Complete);
    let (complete, fillable) = (complete.count(), fillable.len());
    let count = |count: usize| u32::try_from(count).unwrap_or(u32::MAX).into();
    let [part, whole]: [i128; 2] = [complete, fillable].map(count);
    let carried = |count| Carried::from_trillionths(count * Carried::SCALE);
    // The counts are compared, because a share that is rounded up would open the gate.
    let reached = i128::from(gate.micros()) * whole <= part * 1_000_000;
    Gated {
        complete,
        fillable,
        share: share(carried(part), carried(whole)).ok(),
        entries_open: fillable > 0 && reached,
    }
}

impl Watched<'_> {
    /// `gate`: the share that opens the entries, `md.history.entry_gate_coverage_pct`. Only the
    /// contracts that expire in this session count: those of another day, which may all be
    /// complete, say nothing of what can be traded now.
    pub fn readiness(&self, gate: Pct) -> Readiness {
        let session = self.registry.session(self.instrument(), self.now).ok();
        let expiry = session.map(|session| session.date);
        let options = self.options.iter();
        let ours = options
            .clone()
            .filter(|it| Some(it.contract.expiry()) == expiry);
        let Gated {
            complete,
            fillable,
            share,
            entries_open,
        } = gated(ours.map(|it| it.history), gate);
        let open = session.map(|session| session.regular.open);
        let quiet = open.map(|open| options.flat_map(move |it| self.quiet(it, open)).collect());
        Readiness {
            complete,
            fillable,
            share,
            entries_open,
            quiet: quiet.unwrap_or_default(),
        }
    }

    /// The quiet stretches since `open`. Only a history without a hole can say it: in a hole nobody
    /// knows what the mark did, and before the first bar neither. One that is listed late has no
    /// hole and is only short.
    fn quiet(&self, option: &OptionNow, open: TsNs) -> Vec<Quiet> {
        let has_no_hole = matches!(
            option.history,
            HistoryState::Complete | HistoryState::ListedLate
        );
        let Some(first) = option.bars.first().filter(|_| has_no_hole) else {
            return Vec::new();
        };
        let begins = option.bars.partition_point(|bar| bar.ts.0 < open.0);
        let (before, today) = option.bars.split_at(begins);
        let mut mark = before.last().map(|bar| bar.close);
        let mut since = open.0.max(first.ts.0);
        let mut stretches = Vec::new();
        let mut unchanged_until = |until: i64| {
            if until - since > QUIET {
                stretches.push(Quiet {
                    contract: option.contract.clone(),
                    stretch: Span {
                        open: TsNs(since),
                        close: TsNs(until),
                    },
                });
            }
            since = until + TWO_MINUTES;
        };
        for bar in today {
            let same = bar.low == bar.high && mark == Some(bar.close);
            mark = Some(bar.close);
            if !same {
                unchanged_until(bar.ts.0);
            }
        }
        // The bucket that runs may still bring a change.
        unchanged_until(open.0 + (self.now.0 - open.0) / TWO_MINUTES * TWO_MINUTES);
        stretches
    }
}
