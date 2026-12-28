//! The planned stop as every other part of the engine meets it (08 §Platform mode): no new exposure
//! from its acceptance on, the topic `system`, and its mark in the journal. `crate::stop` runs it.

use super::ModeController;
use super::state::{Start, State};
use crate::sessions::{market_sessions, shown};
use crate::stop::Asked;
use api::types::system::{Halt, HaltCondition, MarketSessions, RunningStop, SystemState};
use api::types::text::Word;
use intellect_core::event::{Event, ModeChanged, Record};
use intellect_core::id::{CommandId, EventId, IdempotencyKey};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::time::TsNs;
use intellect_core::trading_types::{HaltCause, OpenOrderAtStop, PositionAtStop};
use market::registry::Registry;
use std::mem;
use std::sync::PoisonError;

/// A stop between its acceptance and its end.
pub(super) struct Stopping {
    began: TsNs,
    restarts: bool,
    asked: Option<Asked>,
}

/// What became of the mark that was made last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    Waits,
    Durable,
    /// The journal does not take it.
    Lost,
}

impl ModeController {
    /// The stop is accepted (T-FSM-100). From here on no entry is taken, whatever else holds.
    pub(crate) fn begin_stop(&self, restarts: bool) {
        let mut state = self.lock();
        let began = self.0.clock.ts_ns();
        state.stop = Some(Stopping {
            began,
            restarts,
            asked: None,
        });
        state.system_changes += 1;
        self.settle(&mut state);
    }

    pub(crate) fn is_stopping(&self) -> bool {
        self.lock().stop.is_some()
    }

    /// The refusal of everything that has to wait for the end of a stop, while one runs.
    pub(crate) fn stopping(&self) -> Option<Reason> {
        self.lock().stopping()
    }

    /// What the owner is asked about, or `None` while the stop goes on by itself.
    pub(crate) fn asks(&self, asked: Option<Asked>) {
        let mut state = self.lock();
        let Some(stop) = &mut state.stop else {
            return;
        };
        stop.asked = asked;
        state.system_changes += 1;
        self.settle(&mut state);
    }

    /// "Keep running". The latch, Dry Run, the route and the kill switch are as they were
    /// (T-FSM-321, T-FSM-322). Nothing is entered before the boot gate has passed once more. A state
    /// that was not loaded yet begins from the first step (T-FSM-323).
    pub(crate) fn keep_running(&self, is_loaded: bool) {
        let clock = &*self.0.clock;
        let mut state = self.settled();
        state.stop = None;
        let has_left_a_mark = state.has_left_a_mark();
        state.take_the_mark_back();
        if has_left_a_mark {
            // As its last record that mark would hide a crash of this run from the next start (10
            // §2). So one follows it, and it changes nothing.
            let engaged = state.effective().kill_switch;
            let key = format!("KEPT RUNNING {} {}", state.changes(), clock.ts_ns().0);
            let key = IdempotencyKey::of(key.as_bytes());
            let still = Event::ModeChanged(ModeChanged::KillSwitch { engaged });
            state.add(None, vec![(key, still)], clock);
        }
        state.start = match is_loaded {
            true => Start::NotReady,
            false => Start::Booting,
        };
        state.system_changes += 1;
        self.settle(&mut state);
    }

    /// Every cause since the last Resume, each with its time.
    pub(crate) fn latched(&self) -> Vec<(HaltCause, TsNs)> {
        self.settled().effective().halts
    }

    /// The `seq` that is durable, when a record waits for its commit behind it. A journal that has
    /// failed is a halt, and nothing waits for it.
    pub(crate) fn waits_behind(&self) -> Option<u64> {
        let state = self.settled();
        let journal = state.journal.as_ref()?;
        let durable = journal.durable_seq();
        let last = journal.hand_over(Vec::new()).ok()?.start.saturating_sub(1);
        (last > durable || !state.pending.is_empty()).then_some(durable)
    }

    /// Hands the mark of the planned stop over: what is open when the run ends (10 §2).
    pub(crate) fn mark(
        &self,
        (cause, key): (CommandId, IdempotencyKey),
        positions: Vec<PositionAtStop>,
        orders: Vec<OpenOrderAtStop>,
    ) {
        let mut state = self.lock();
        state.take_the_mark_back();
        let mark = Event::ModeChanged(ModeChanged::PlannedStop { positions, orders });
        let ticket = state.add(Some(cause), vec![(key, mark)], &*self.0.clock);
        state.mark = Some(ticket);
        self.settle(&mut state);
    }

    /// The last mark is no longer meant, whatever becomes of it.
    pub(crate) fn takes_the_mark_back(&self) {
        self.lock().take_the_mark_back();
    }

    /// `Durable` also while there is none, and then nothing can be closed behind it.
    pub(crate) fn mark_is(&self) -> Mark {
        let state = self.settled();
        let Some(waiting) = state.mark.and_then(|ticket| state.waiting(ticket)) else {
            return Mark::Durable;
        };
        if let Some(failing) = &state.failing {
            return match failing.has(state.marked()) {
                true => Mark::Durable,
                false if failing.has_lost_the_mark() => Mark::Lost,
                false => Mark::Waits,
            };
        }
        match state.journal.is_none() || state.will_not_be_durable(waiting) {
            true => Mark::Lost,
            false => Mark::Waits,
        }
    }

    /// Closes the journal behind the durable mark. `false`: something was handed over after it, or
    /// is about to be, so the mark is not the last record.
    pub(crate) fn seal(&self) -> bool {
        let mut state = self.settled();
        if let Some(failing) = &state.failing {
            // The run ends behind the mark in the emergency log, and nothing goes to the journal.
            let mut pending = state.pending.iter().filter(|one| one.counts_unrecorded());
            let has_all = pending.all(|one| failing.has(one.records.as_ref()));
            let is_closed = state.engaging == 0 && has_all && failing.has(state.marked());
            if is_closed {
                state.journal = None;
            }
            return is_closed;
        }
        let is_quiet = state.engaging == 0 && state.pending.is_empty();
        let (Some(journal), Some(seq), true) = (&state.journal, state.last_mark, is_quiet) else {
            return false;
        };
        let is_closed = matches!(journal.close_behind(seq), Ok(None));
        if is_closed {
            // Nothing that happens from here on has a record, and none of it is a fault.
            state.journal = None;
        }
        is_closed
    }

    /// Whether the journal holds an owner. Only a journal that can be read says that it holds none
    /// (19 §4).
    pub(crate) fn has_owner(&self) -> bool {
        let reader = self.0.reader.lock();
        let reader = reader.unwrap_or_else(PoisonError::into_inner);
        let owner = reader.as_ref().map(|reader| reader.owner());
        match owner {
            Some(Ok(owner)) => owner.is_some(),
            Some(Err(error)) => {
                tracing::error!("whether there is an owner cannot be read: {error}");
                true
            }
            None => true,
        }
    }

    /// Publishes the sessions when one has opened or closed since the last look.
    pub(crate) fn sees_the_sessions(&self) {
        let sessions = self.sessions();
        let sessions = serde_json::to_string(&sessions.instruments).unwrap_or_default();
        let mut state = self.lock();
        if mem::replace(&mut state.sessions, sessions.clone()) != sessions {
            state.system_changes += 1;
        }
        self.settle(&mut state);
    }

    /// Those of now, for a page that has no topic.
    pub(crate) fn sessions(&self) -> MarketSessions {
        market_sessions(&self.0.registry, self.0.clock.ts_ns())
    }

    pub(super) fn system(&self, state: &State) -> SystemState {
        let registry = &self.0.registry;
        SystemState {
            platform_mode: Word(state.platform_mode()),
            sessions: self.sessions(),
            stop: state.stop.as_ref().map(|stop| RunningStop {
                began: shown(registry, stop.began),
                restarts: stop.restarts,
                asked: stop.asked.as_ref().map(|asked| {
                    let halt = asked.seen.halt();
                    asked.list(halt.map(|halt| state.halt_of(halt, registry)))
                }),
            }),
        }
    }
}

impl State {
    pub(super) fn stopping(&self) -> Option<Reason> {
        let began = self.stop.as_ref()?.began.0;
        let evidence = [("began_ts_ns", EvidenceValue::Integer(began))];
        Some(Reason::new(ReasonCode::PlatformStopping, evidence))
    }

    /// The halt that is latched. A commit or a core without an answer is shown in the same form,
    /// though nothing has latched it.
    fn halt_of(&self, (cause, since): (HaltCause, TsNs), registry: &Registry) -> Halt {
        self.shown_halt(registry).unwrap_or_else(|| Halt {
            cause: Word(cause),
            since_ts_ns: since,
            since: shown(registry, since),
            conditions: vec![HaltCondition {
                invariant: Word(cause),
                healthy: false,
            }],
        })
    }

    /// The record of the mark that waits.
    fn marked(&self) -> Option<&Vec<Record>> {
        let ticket = self.mark?;
        let mut pending = self.pending.iter();
        pending.find(|one| one.ticket == ticket)?.records.as_ref()
    }

    pub(super) fn has_the_mark(&self, records: &[EventId]) -> bool {
        let mut marked = self.marked().into_iter().flatten();
        marked.any(|mark| records.contains(&mark.event_id))
    }

    /// Whether the last mark is in the journal, or on its way there.
    fn has_left_a_mark(&self) -> bool {
        let taken = self.mark.and_then(|ticket| self.waiting(ticket)?);
        taken.is_some() || self.last_mark.is_some()
    }

    /// A mark that the journal has not taken never gets there: the run goes on, or another mark
    /// follows.
    fn take_the_mark_back(&mut self) {
        self.last_mark = None;
        if let Some(ticket) = self.mark.take() {
            self.withdraw(ticket);
        }
    }
}
