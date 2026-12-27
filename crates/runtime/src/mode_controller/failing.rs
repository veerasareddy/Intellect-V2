//! The modes while the journal cannot commit and the trading core has the emergency log (10 §2). What
//! lowers what can happen is recorded there, and only the owner's Resume leads back.

use super::state::{Given, Start, State, halted_by};
use super::{ModeController, permits};
use crate::engine::EngineError;
use crate::trading_core::ToCore;
use api::envelope::Accepted;
use intellect_core::event::{Event, ModeChanged, Record, Stream};
use intellect_core::id::{CommandId, EventId, IdempotencyKey};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::trading_types::HaltCause;
use std::collections::HashSet;
use storage::emergency::{Admitted, Ground};

pub(super) struct Failing {
    /// It hands the records over, and it has to hear of each new one.
    core: ToCore,
    /// What the file has.
    stored: HashSet<EventId>,
    /// An append with the mark of the planned stop has failed.
    has_lost_the_mark: bool,
    /// The ticket of the Resume that is on its way. A later change does not go with it.
    resume: Option<u64>,
}

impl Failing {
    pub const fn is_replaying(&self) -> bool {
        self.resume.is_some()
    }

    pub fn wakes_the_core(&self) {
        self.core.wake();
    }

    pub const fn has_lost_the_mark(&self) -> bool {
        self.has_lost_the_mark
    }

    pub fn has(&self, records: Option<&Vec<Record>>) -> bool {
        records.is_some_and(|all| all.iter().all(|it| self.stored.contains(&it.event_id)))
    }
}

/// Why the emergency log takes a record of the modes. Every other change waits for the journal, and
/// one that allows more is refused.
fn ground(record: &Record) -> Option<Ground> {
    let Event::ModeChanged(change) = &record.event else {
        return None;
    };
    match change {
        ModeChanged::Halted(_) => Some(Ground::Latches),
        ModeChanged::KillSwitch { engaged: true } => Some(Ground::EngagesKillSwitch),
        ModeChanged::PlannedStop { .. } => Some(Ground::MarksPlannedStop),
        _ => None,
    }
}

impl ModeController {
    /// The journal has failed, and from here on the core records in the emergency log. The halt
    /// itself is there already. The Resume asks whether the journal commits again.
    pub(crate) fn goes_on_in_the_file(&self, core: ToCore) {
        // What was committed before the failure is durable, and none of it is brought once more.
        let mut state = self.settled();
        let is_other = |cause: &HaltCause| *cause != HaltCause::JournalAppendFailures;
        state.unhealthy.retain(is_other);
        state.failing = Some(Failing {
            core,
            stored: HashSet::new(),
            has_lost_the_mark: false,
            resume: None,
        });
        self.settle(&mut state);
    }

    /// What the emergency log does not have yet, in the order in which it was made. `None`: the
    /// platform is halted and no record says so, so nothing may go in front of that.
    pub(crate) fn for_the_file(&self) -> Option<Vec<Admitted>> {
        let state = self.settled();
        // What a Resume does not bring into the journal follows behind it.
        let failing = state.failing.as_ref().filter(|it| !it.is_replaying())?;
        let mut is_latched = state.is_latched_in_the_journal();
        let mut missing = Vec::new();
        for record in state.unrecorded(u64::MAX) {
            let Some(ground) = ground(record) else {
                continue;
            };
            is_latched |= ground == Ground::Latches;
            if !failing.stored.contains(&record.event_id) {
                missing.extend(Admitted::new(record.clone(), ground));
            }
        }
        is_latched.then_some(missing)
    }

    /// The answer to an append with these records, those of others among them.
    pub(crate) fn were_appended(&self, records: &[EventId], is_stored: bool) {
        let mut state = self.lock();
        let has_the_mark = state.has_the_mark(records);
        if let Some(failing) = &mut state.failing {
            if is_stored {
                failing.stored.extend(records);
            }
            if has_the_mark {
                failing.has_lost_the_mark = !is_stored;
            }
        }
        self.settle(&mut state);
    }

    /// What a Resume brings into the journal beside the records of the core: every change that was in
    /// force when the owner asked for it.
    pub(crate) fn unrecorded(&self) -> Vec<Record> {
        let state = self.settled();
        let resume = state.failing.as_ref().and_then(|failing| failing.resume);
        let records = state.unrecorded(resume.unwrap_or_default());
        records.cloned().collect()
    }

    /// The journal has committed them, the Resume last. The latch is released (T-FSM-300), and what
    /// has come since then is handed over. `true`: the boot gate had passed, so it has to pass again.
    pub(crate) fn journal_is_back(&self) -> bool {
        let mut state = self.lock();
        let Some(resume) = state.failing.take().and_then(|failing| failing.resume) else {
            return false;
        };
        state.resumes(resume);
        let was_ready = state.start == Start::Ready;
        if was_ready {
            state.start = Start::NotReady;
        }
        self.settle(&mut state);
        was_ready
    }

    /// `safety.resume` after a failed commit (T-FSM-299). `None`: this is no such time, and the
    /// journal takes the record like every other one.
    pub(super) fn resume_through_the_core(
        &self,
        id: CommandId,
        key: IdempotencyKey,
        password: &Result<(), Reason>,
        halts: u64,
    ) -> Result<Option<Accepted>, EngineError> {
        if self.lock().failing.is_none() {
            return Ok(None);
        }
        let recorded = self.recorded(key, Some(id))?;
        let (core, record) = {
            let mut state = self.settled();
            let Some(failing) = &state.failing else {
                return Ok(None);
            };
            // The one that runs has its own answer, and this one may be asked again after it.
            if failing.is_replaying() {
                return Err(does_not_commit().into());
            }
            let core = failing.core.clone();
            let given = state.answers.get(&key).cloned();
            match given.or(recorded.map(Given::Recorded)) {
                Some(Given::Refused(reason)) => return Err(reason.into()),
                Some(Given::Recorded(command_id) | Given::Taken { command_id, .. }) => {
                    return Ok(Some(Accepted { command_id }));
                }
                None => {}
            }
            let judged = permits::resume(&state).and_then(|()| password.clone());
            let judged = judged.and_then(|()| match state.effective().halts.last() {
                Some((newest, _)) if state.halts != halts => Err(halted_by(*newest)),
                _ => Ok(()),
            });
            if let Err(reason) = judged {
                let given = Given::Refused(reason.clone());
                state.answers.insert(key, given);
                return Err(reason.into());
            }
            let ts_ns = self.0.clock.ts_ns();
            let Ok(event_id) = state.draw(ts_ns) else {
                return Err(does_not_commit().into());
            };
            let record = Record {
                event_id,
                stream: Stream::System,
                ts_ns,
                mono_ns: self.0.clock.mono_ns(),
                causation_id: Some(id.into()),
                correlation_id: None,
                idempotency_key: key,
                event: Event::ModeChanged(ModeChanged::Resume),
            };
            let ticket = state.next_ticket();
            if let Some(failing) = &mut state.failing {
                failing.resume = Some(ticket);
            }
            self.settle(&mut state);
            (core, record)
        };
        let resumed = core.resume(record);
        let mut state = self.lock();
        let given = match &resumed {
            Ok(Ok(())) => Given::Recorded(id),
            Ok(Err(reason)) => Given::Refused(reason.clone()),
            // The core has ended, and nobody knows whether the journal has it. The next start does.
            Err(_) => Given::Refused(does_not_commit()),
        };
        // Only when it has failed there is still something of it.
        if let (Given::Refused(_), Some(failing)) = (&given, &mut state.failing) {
            failing.resume = None;
        }
        self.settle(&mut state);
        state.answers.insert(key, given.clone());
        match given {
            Given::Refused(reason) => Err(reason.into()),
            _ => Ok(Some(Accepted { command_id: id })),
        }
    }
}

/// The refusal of a Resume while the journal does not commit.
pub(crate) fn does_not_commit() -> Reason {
    let conditions = vec![HaltCause::JournalAppendFailures.to_string()];
    let evidence = [("conditions", EvidenceValue::Texts(conditions))];
    Reason::new(ReasonCode::HaltConditionUnhealthy, evidence)
}

impl State {
    /// The records of the changes that the journal does not have, up to this ticket. Without one of
    /// its own a change that allows more is not among them, because it was refused.
    fn unrecorded(&self, before: u64) -> impl Iterator<Item = &Record> {
        let pending = self.pending.iter();
        let pending = pending.filter(move |one| one.ticket < before && one.counts_unrecorded());
        pending.filter_map(|one| one.records.as_ref()).flatten()
    }
}
