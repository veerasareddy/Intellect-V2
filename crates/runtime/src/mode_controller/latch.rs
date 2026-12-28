//! The record of a halt, and the latch that the watchdog sets (04 §7a).
//!
//! A trading core that stands still can hold the state of the modes: it does so while an entry leaves
//! ([`super::gate::Gate`]). So the watchdog does not wait for the state. It leaves its record, and
//! whoever takes the state next halts by it before anything else.

use super::state::State;
use super::{ModeController, Shared};
use intellect_core::event::{Event, ModeChanged, Record};
use intellect_core::id::IdempotencyKey;
use intellect_core::time::Clock;
use intellect_core::trading_types::HaltCause;
use std::sync::{MutexGuard, PoisonError, TryLockError};

/// The trading core stands still, or its watchdog does (20).
pub(crate) const STANDS_STILL: HaltCause = HaltCause::EngineHeartbeatAge;

impl ModeController {
    pub(super) fn lock(&self) -> MutexGuard<'_, State> {
        let Shared {
            clock, state, left, ..
        } = &*self.0;
        let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
        let left = left.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(record) = left.filter(|_| !state.unhealthy.contains(&STANDS_STILL)) {
            state.unhealthy.push(STANDS_STILL);
            state.latches(STANDS_STILL, Some(record), &**clock);
        }
        state
    }

    /// Halts by this record of [`STANDS_STILL`], which the emergency log has too. It waits for
    /// nobody.
    pub(crate) fn halts_by(&self, record: Record) {
        let left = self.0.left.lock();
        *left.unwrap_or_else(PoisonError::into_inner) = Some(record);
        if !matches!(self.0.state.try_lock(), Err(TryLockError::WouldBlock)) {
            drop(self.settled());
        }
    }

    /// The journal may have the Resume that has just failed, so another halt has to follow it
    /// (T-FSM-096).
    pub(crate) fn halts_behind_the_resume(&self) {
        let mut state = self.lock();
        state.latches(HaltCause::JournalAppendFailures, None, &*self.0.clock);
        self.settle(&mut state);
    }
}

impl State {
    /// Every halt has a record of its own. `record` is there when another log has it already.
    pub(super) fn latches(&mut self, cause: HaltCause, record: Option<Record>, clock: &dyn Clock) {
        tracing::error!("the platform halts: {cause}");
        self.halts += 1;
        let key = match &record {
            Some(record) => record.idempotency_key,
            None => {
                // In one run no two have the same ticket. A later run starts after every record of
                // this one, whatever its clock says.
                let journal = self.journal.as_ref();
                let after = journal.map_or(0, |journal| journal.durable_seq());
                let key = format!("HALTED {cause} {after} {}", self.changes());
                IdempotencyKey::of(key.as_bytes())
            }
        };
        let halted = Event::ModeChanged(ModeChanged::Halted(cause));
        self.add(None, vec![(key, halted)], clock);
        if let Some((record, pending)) = record.zip(self.pending.back_mut()) {
            pending.records = Some(vec![record]);
        }
    }
}
