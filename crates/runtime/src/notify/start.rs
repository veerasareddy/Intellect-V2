//! What the owner is told of a start (04 §6): how the run before it ended, and that it did not
//! finish.

use super::{Fact, Notify};
use crate::boot::{self, Untold};
use crate::sessions::shown;
use crate::trading_core::OpenAtStop;
use intellect_core::trading_types::HaltCause;
use std::sync::mpsc::{Receiver, TryRecvError};
use storage::read::{ReadError, Reader, StoredAlert};
use trading::account::AtStop;
use trading::alert_policy::{AlertPolicy, did_not_finish, halted_by, unplanned_stop};

/// What is known of this start.
pub(super) struct AtStart {
    /// Why it did not finish, with its fault in words.
    failed: Option<(HaltCause, String)>,
    /// Notify knows that it has finished.
    has_finished: bool,
    /// How the run before this one ended, until the owner is told.
    untold: Option<Untold>,
    /// The answer of the core about what is open, for that.
    open: Option<Receiver<OpenAtStop>>,
}

/// How the run before ended, and what its records up to the last one that was told and the alerts
/// that stand say to this one.
pub(super) fn known_before(
    facts: &Reader,
    last_told: u64,
    open: &[StoredAlert],
) -> Result<(AtStart, AlertPolicy), ReadError> {
    let at_start = AtStart {
        failed: None,
        has_finished: false,
        untold: boot::untold(facts)?,
        open: None,
    };
    let settled = facts.settled_orders(last_told)?;
    let standing = open.iter().filter(|it| it.closed_ts.is_none());
    let standing = standing.map(|it| &it.alert);
    Ok((at_start, AlertPolicy::behind(settled, standing)))
}

impl Notify {
    /// The start that this one stands in for did not finish, with its fault in words.
    pub(crate) fn has_failed(&mut self, cause: HaltCause, fault: String) {
        self.at_start.failed = Some((cause, fault));
    }

    /// The first look. The halt of an earlier run stands, and no new record says so.
    pub(super) fn looks_first(&mut self) {
        let failed = self.at_start.failed.take();
        // Before it reads the record of that halt, which has a text of its own.
        self.halts.extend(failed.iter().map(|(cause, _)| *cause));
        self.read_records();
        match failed {
            Some((cause, fault)) => self.stands(did_not_finish(cause, &fault)),
            None => {
                for cause in self.modes.halt_causes() {
                    self.stands(halted_by(cause));
                }
            }
        }
        self.look();
    }

    /// What the owner is told once the start has finished. How the run before ended is told before
    /// the mark of this one at the latest, and otherwise by the next start.
    pub(super) fn follow_the_start(&mut self) {
        let has_finished = self.modes.has_finished_its_start();
        // After the core has named its states, because the others of the run before are over then.
        if has_finished && !self.at_start.has_finished {
            self.at_start.has_finished = true;
            self.start_has_finished();
        }
        let Some(untold) = self.at_start.untold else {
            return;
        };
        if !has_finished && self.modes.stopping().is_none() {
            return;
        }
        let open = match &self.core {
            None => AtStop::default(),
            Some(core) => {
                let asked = self.at_start.open.get_or_insert_with(|| core.at_stop());
                match asked.try_recv() {
                    Ok(seen) => seen.open,
                    Err(TryRecvError::Empty) => return,
                    // The core has ended. The next start tells it.
                    Err(TryRecvError::Disconnected) => {
                        self.at_start.untold = None;
                        return;
                    }
                }
            }
        };
        self.at_start.untold = None;
        let last = shown(&self.registry, untold.last_record);
        let fact = Fact {
            id: Some(untold.found),
            at: self.clock.ts_ns(),
        };
        self.raise(unplanned_stop(&last, &open), fact);
    }
}
