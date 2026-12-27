//! The ModeController (06 L5): the one authority for the environment, Dry Run, the manual route, the
//! kill switch and the safety state. Every other component asks it and keeps no copy.
//!
//! The state is what the durable records say, with the changes on top that wait for the journal. A
//! change that lowers what can happen counts at once, one that allows more only when it is durable.
//! So a slow or a failed journal never holds the kill switch or a halt up.
//!
//! While the journal cannot commit, the trading core writes what lowers what can happen into the
//! emergency log. Without a core a change that got no record is lost at a restart, which then finds
//! the freer state from before it. The log names each such change.
//!
//! It is called on the threads of the callers, never through the core, which can wait for the
//! journal. Nobody waits while the state is locked.

mod failing;
mod gate;
mod permits;
mod state;
mod stopping;
#[cfg(test)]
pub(crate) mod tests;

pub(crate) use failing::does_not_commit;
pub use permits::Action;

use crate::engine::{EngineError, SubscriberId, Subscription};
use crate::owner::session::SharedSession;
use crate::publisher::Publisher;
use api::envelope::{Accepted, CommandEnvelope};
use api::ops::session::OwnerFinishSetup;
use api::ops::transport::Topic;
use api::types::system::{Mode, Safety, SetDryRun, SetKillSwitch};
use intellect_core::enums::Environment;
use intellect_core::event::{Event, ModeChanged, OwnerProfileChanged, Record};
use intellect_core::id::{CommandId, IdSource, IdempotencyKey};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::time::Clock;
use intellect_core::trading_types::{HaltCause, PlatformMode};
use market::registry::Registry;
pub(crate) use state::halted_by;
use state::{Given, Modes, Start, State};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
pub(crate) use stopping::Mark;
use storage::journal::JournalWriter;
use storage::read::{ReadError, Reader};

/// Every clone is the same one.
#[derive(Clone)]
pub struct ModeController(Arc<Shared>);

struct Shared {
    clock: Arc<dyn Clock>,
    session: SharedSession,
    /// For the time of a halt as a page shows it.
    registry: Registry,
    /// `None` once the engine ends.
    reader: Mutex<Option<Reader>>,
    state: Mutex<State>,
}

/// What a command does once nothing speaks against it.
struct Change {
    operation: &'static str,
    /// Each record with its key. The first one has that of the command.
    events: Vec<(IdempotencyKey, Event)>,
    unrecorded: Unrecorded,
}

/// What a command is worth that gets no record.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Unrecorded {
    /// It lowers what can happen, so it is in force and accepted all the same.
    Counts,
    /// It is refused. While the journal only has no room, it waits.
    Refused,
    /// It allows more, so it is refused, also when the journal has no room at this moment.
    NotTaken,
}

impl Unrecorded {
    fn when_tight(is_tight: bool) -> Self {
        match is_tight {
            true => Self::Counts,
            false => Self::NotTaken,
        }
    }
}

/// What the journal says about the key of a command.
pub(crate) enum KeyInJournal {
    New,
    /// A record has it, and the command that caused the record, when it names one.
    Recorded(Option<CommandId>),
    /// A record has it that cannot be read.
    Damaged,
    /// It cannot be looked up.
    Unknown,
}

/// A cause to halt (20), as the parts of the engine find one.
pub(crate) trait Halting {
    /// `None` when the platform goes on.
    fn halts(&self) -> Option<HaltCause>;
}

impl ModeController {
    /// Reads what the journal left. Every halt before a restart holds after it. While a session is
    /// played it reads nothing of that: every run begins with the same modes.
    pub(crate) fn start(
        reader: Reader,
        journal: Arc<JournalWriter>,
        clock: Arc<dyn Clock>,
        ids: Box<dyn IdSource>,
        session: SharedSession,
        registry: Registry,
        is_played: bool,
    ) -> Result<Self, ReadError> {
        let modes = match is_played {
            true => Modes::of_a_played_session(),
            false => Modes::of(reader.modes()?, reader.first_run_ended()?),
        };
        let mut state = State::new(modes, journal, ids);
        state.shown = state.in_words(&registry);
        Ok(Self(Arc::new(Shared {
            clock,
            session,
            registry,
            reader: Mutex::new(Some(reader)),
            state: Mutex::new(state),
        })))
    }

    /// A HALT-tier invariant fired (20). The state holds from here on, whether or not the journal
    /// can take the record. It never waits. While the cause is not healthy again, a second call for
    /// it adds nothing.
    pub fn halt(&self, cause: HaltCause) {
        let mut state = self.lock();
        state.unchecked.retain(|one| *one != cause);
        state.halt(cause, &*self.0.clock);
        self.settle(&mut state);
    }

    /// The check of this cause could not be done, which halts like the cause itself (20).
    pub(crate) fn halt_unchecked(&self, cause: HaltCause) {
        let mut state = self.lock();
        if !state.unhealthy.contains(&cause) {
            state.halt(cause, &*self.0.clock);
            state.unchecked.push(cause);
        }
        self.settle(&mut state);
    }

    /// The check of this cause was done and found nothing. That makes it healthy only when nobody
    /// has found the cause itself. The halt stays until the owner's Resume.
    pub(crate) fn passes(&self, cause: HaltCause) {
        let mut state = self.lock();
        let unchecked = state.unchecked.iter().position(|one| *one == cause);
        if let Some(at) = unchecked {
            state.unchecked.remove(at);
            state.unhealthy.retain(|one| *one != cause);
            self.settle(&mut state);
        }
    }

    /// Halts when a record could not be made or read. A part of the engine that stops for good says
    /// so here, or no page shows a halt.
    pub(crate) fn report(&self, fault: &impl Halting) {
        if let Some(cause) = fault.halts() {
            self.halt(cause);
        }
    }

    /// The cause is gone. The halt stays until the owner's Resume.
    pub fn healthy(&self, cause: HaltCause) {
        let mut state = self.lock();
        state.unhealthy.retain(|one| *one != cause);
        // It finds a journal that has ended again, so in this run that is never healthy.
        self.settle(&mut state);
    }

    /// Something else than `owner.finish_setup` has recorded the end of the first run. That record
    /// is durable, and paper is on the simulator from here on, as after every other end.
    pub(crate) fn first_run_has_ended(&self) {
        let mut state = self.lock();
        state.first_run_has_ended(&*self.0.clock);
        self.settle(&mut state);
    }

    /// The boot gate has passed (04 §6). Until then no entry is allowed, and none after the end.
    pub fn ready(&self) {
        let mut state = self.lock();
        if state.start == Start::NotReady {
            state.start = Start::Ready;
        }
        self.settle(&mut state);
    }

    pub fn platform_mode(&self) -> PlatformMode {
        self.settled().platform_mode()
    }

    /// What the table of 16 §7 says now, or the reason for its "Refused".
    pub fn permits(&self, action: Action) -> Result<(), Reason> {
        permits::judge(action, &self.settled())
    }

    /// The one in force.
    pub(crate) fn environment(&self) -> Environment {
        self.lock().effective().environment
    }

    pub(crate) fn mode(&self) -> Mode {
        self.settled().mode()
    }

    pub(crate) fn safety(&self) -> Safety {
        self.settled().safety(&self.0.registry)
    }

    /// Every cause since the last Resume, also one that has no record yet.
    pub(crate) fn halt_causes(&self) -> Vec<HaltCause> {
        let halts = self.settled().effective().halts;
        halts.into_iter().map(|(cause, _)| cause).collect()
    }

    /// `mode.set_kill_switch`. It is engaged in every state and without a question; a release asks.
    /// The look for the key can take long, so it is engaged before that. When the key has its
    /// answer already, nothing of this is left.
    pub(crate) fn set_kill_switch(
        &self,
        command: CommandEnvelope<SetKillSwitch>,
    ) -> Result<Accepted, EngineError> {
        let (id, key) = (command.command_id, command.idempotency_key);
        let SetKillSwitch { engaged, confirm } = command.body;
        let change = Change {
            operation: "mode.set_kill_switch",
            events: vec![(key, Event::ModeChanged(ModeChanged::KillSwitch { engaged }))],
            unrecorded: Unrecorded::when_tight(engaged),
        };
        // Read before the state is locked. A table that cannot be read halts, and that is said.
        let strategies = match engaged || confirm {
            true => None,
            false => self.read(Reader::active_strategies)?,
        };
        self.command(id, key, change, |state| {
            if engaged {
                return Ok(());
            }
            permits::judge(Action::ReleaseKillSwitch, state)?;
            if confirm {
                return Ok(());
            }
            let modes = state.effective();
            let environment = modes.environment;
            let auto_orders = auto_orders(environment, *modes.dry_run.of(environment));
            let action = "Releasing the kill switch";
            Err(confirmation(action, environment, auto_orders, strategies))
        })
    }

    /// `mode.set_dry_run`. On is always allowed. This build can link no account, so no environment
    /// has one that orders could go to, and off is refused (REQ-REL-005).
    pub(crate) fn set_dry_run(
        &self,
        command: CommandEnvelope<SetDryRun>,
    ) -> Result<Accepted, EngineError> {
        let (id, key) = (command.command_id, command.idempotency_key);
        let SetDryRun {
            environment,
            enabled,
            confirm,
        } = command.body;
        let (environment, on) = (environment.0, enabled);
        let dry_run = ModeChanged::DryRun { environment, on };
        let change = Change {
            operation: "mode.set_dry_run",
            events: vec![(key, Event::ModeChanged(dry_run))],
            unrecorded: Unrecorded::when_tight(on),
        };
        let asks = !on && !confirm && environment == Environment::Live;
        let strategies = match asks {
            true => self.read(Reader::active_strategies)?,
            false => None,
        };
        self.command(id, key, change, |state| {
            if on {
                return Ok(());
            }
            permits::judge(Action::ConfigApply, state)?;
            if asks {
                let auto_orders = auto_orders(environment, false);
                let action = "Turning live Dry Run off";
                return Err(confirmation(action, environment, auto_orders, strategies));
            }
            let account = match environment {
                Environment::Paper => "The paper account",
                Environment::Live => "The live account",
            };
            let evidence = [("venue", text(account)), ("state", text("not linked"))];
            Err(Reason::new(ReasonCode::VenueNotReady, evidence))
        })
    }

    /// `owner.finish_setup`. The first one ends the first run. This build can link no account, so
    /// paper orders then stay on the simulator (25 §2). Both records are one item of the journal.
    /// Without them the next start would be a first run again, so nothing else is said to be done.
    pub(crate) fn finish_setup(
        &self,
        command: CommandEnvelope<OwnerFinishSetup>,
    ) -> Result<Accepted, EngineError> {
        let (id, key) = (command.command_id, command.idempotency_key);
        let OwnerFinishSetup { show_again } = command.body;
        let left = OwnerProfileChanged::SetupLeft { show_again };
        let mut events = vec![(key, Event::OwnerProfileChanged(left))];
        // When this cannot be read, the simulator is the side that allows less.
        if self.read(Reader::first_run_ended)? != Some(true) {
            let own_key = IdempotencyKey::of(format!("NO_PAPER_ACCOUNT {key}").as_bytes());
            events.push((own_key, Event::ModeChanged(ModeChanged::NoPaperAccount)));
        }
        let change = Change {
            operation: "owner.finish_setup",
            events,
            unrecorded: Unrecorded::Refused,
        };
        self.command(id, key, change, |state| {
            match state.will_not_be_durable(None) {
                true => Err(halted_by(HaltCause::JournalAppendFailures)),
                false => Ok(()),
            }
        })
    }

    /// Whether this Resume gets as far as the password: it has no answer yet, and nothing else
    /// speaks against it.
    pub(crate) fn asks_password(&self, key: IdempotencyKey) -> Result<bool, EngineError> {
        let is_known = self.recorded(key, None)?.is_some();
        let state = self.settled();
        Ok(!is_known && !state.answers.contains_key(&key) && permits::resume(&state).is_ok())
    }

    /// How many halts this run has had. A Resume names those that were there when it was asked for.
    pub(crate) fn halts(&self) -> u64 {
        self.lock().halts
    }

    /// `safety.resume`. `password` is what the check of the owner's password said, and `halts` is
    /// the number from before that check: it can wait for the secret store, and a halt that came in
    /// the meantime is one that the owner has not seen.
    pub(crate) fn resume(
        &self,
        id: CommandId,
        key: IdempotencyKey,
        password: Result<(), Reason>,
        halts: u64,
    ) -> Result<Accepted, EngineError> {
        if let Some(accepted) = self.resume_through_the_core(id, key, &password, halts)? {
            return Ok(accepted);
        }
        let change = Change {
            operation: "safety.resume",
            events: vec![(key, Event::ModeChanged(ModeChanged::Resume))],
            unrecorded: Unrecorded::NotTaken,
        };
        self.command(id, key, change, |state| {
            permits::resume(state)?;
            password?;
            match state.effective().halts.last() {
                Some((newest, _)) if state.halts != halts => Err(halted_by(*newest)),
                _ => Ok(()),
            }
        })
    }

    /// Runs a command once (REQ-A-017): its key gets its first answer again, whatever the command
    /// holds this time. A change that lowers what can happen is in force before this waits for the
    /// journal, and it stays so when the journal has failed.
    fn command(
        &self,
        id: CommandId,
        key: IdempotencyKey,
        change: Change,
        judge: impl FnOnce(&State) -> Result<(), Reason>,
    ) -> Result<Accepted, EngineError> {
        let kill_switch = Event::ModeChanged(ModeChanged::KillSwitch { engaged: true });
        let engages = change.events.iter().any(|(_, event)| *event == kill_switch);
        if engages {
            let mut state = self.lock();
            state.engaging += 1;
            self.settle(&mut state);
        }
        let recorded = self.recorded(key, Some(id));
        let unrecorded = change.unrecorded;
        let given = {
            let mut state = self.lock();
            let given = match recorded {
                Ok(None) => self.given(&mut state, id, key, change, judge),
                Ok(Some(command_id)) => Ok(Given::Recorded(command_id)),
                Err(error) => Err(error),
            };
            if engages {
                state.engaging -= 1;
                self.settle(&mut state);
            }
            given?
        };
        let command_id = match given {
            Given::Refused(reason) => return Err(reason.into()),
            Given::Recorded(command_id) => command_id,
            Given::Taken { command_id, ticket } => {
                self.finish(key, ticket, unrecorded)?;
                command_id
            }
        };
        Ok(Accepted { command_id })
    }

    /// The answer that this key has, or the one that it gets now.
    fn given(
        &self,
        state: &mut State,
        id: CommandId,
        key: IdempotencyKey,
        change: Change,
        judge: impl FnOnce(&State) -> Result<(), Reason>,
    ) -> Result<Given, EngineError> {
        if state.journal.is_none() {
            return Err(EngineError::Stopped);
        }
        self.settle(state);
        if let Some(given) = state.answers.get(&key) {
            return Ok(given.clone());
        }
        let taken = judge(state).and_then(|()| {
            let ticket = state.add(Some(id), change.events, &*self.0.clock);
            self.settle(state);
            if change.unrecorded == Unrecorded::NotTaken {
                state.keep_handed_over(ticket, change.operation)?;
            }
            Ok(ticket)
        });
        let given = match taken {
            Ok(ticket) => Given::Taken {
                command_id: id,
                ticket,
            },
            Err(reason) => Given::Refused(reason),
        };
        state.answers.insert(key, given.clone());
        Ok(given)
    }

    /// Returns when the change is durable, or when it cannot become so.
    fn finish(
        &self,
        key: IdempotencyKey,
        ticket: u64,
        unrecorded: Unrecorded,
    ) -> Result<(), EngineError> {
        loop {
            let (journal, seq) = {
                let mut state = self.lock();
                let journal = state.journal.clone().ok_or(EngineError::Stopped)?;
                // Before the hand-over: a full queue holds a record after this one.
                let next = journal.durable_seq() + 1;
                self.settle(&mut state);
                let Some(waiting) = state.waiting(ticket) else {
                    // It is durable, or another caller of the same command has taken it back.
                    return match state.answers.get(&key) {
                        Some(Given::Refused(reason)) => Err(reason.clone().into()),
                        _ => Ok(()),
                    };
                };
                if state.will_not_be_durable(waiting) {
                    let refused = match unrecorded {
                        Unrecorded::Counts => return Ok(()),
                        Unrecorded::Refused => halted_by(HaltCause::JournalAppendFailures),
                        Unrecorded::NotTaken => state.halted(),
                    };
                    // What was refused is not recorded later either.
                    state.withdraw(ticket);
                    self.settle(&mut state);
                    let given = Given::Refused(refused.clone());
                    state.answers.insert(key, given);
                    return Err(refused.into());
                }
                (journal, waiting.unwrap_or(next))
            };
            // The next round finds an error in the journal itself, and the log then names it.
            let _ = journal.wait_durable(seq);
        }
    }

    /// The command that a record of an earlier run with this key names, or `id` when the record
    /// names none.
    pub(crate) fn recorded(
        &self,
        key: IdempotencyKey,
        id: Option<CommandId>,
    ) -> Result<Option<CommandId>, EngineError> {
        if self.lock().answers.contains_key(&key) {
            return Ok(None);
        }
        let found = self.read(|reader| reader.record_by_key(&key))?.flatten();
        Ok(found.and_then(|(_, record)| {
            let caused_by = record.causation_id;
            let caused_by = caused_by.and_then(|id| CommandId::from_bytes(*id.as_bytes()).ok());
            caused_by.or(id)
        }))
    }

    /// What the journal says about the key of a command of another component. A database that cannot
    /// be read halts (10 §8a).
    pub(crate) fn look_up(&self, key: &IdempotencyKey) -> Result<KeyInJournal, EngineError> {
        Ok(
            match self.read_or_halt(|reader| reader.record_by_key(key))? {
                Ok(None) => KeyInJournal::New,
                Ok(Some((_, record))) => {
                    let caused_by = record.causation_id;
                    let id = caused_by.and_then(|id| CommandId::from_bytes(*id.as_bytes()).ok());
                    KeyInJournal::Recorded(id)
                }
                Err(error) if error.is_of_a_damaged_row() => KeyInJournal::Damaged,
                Err(_) => KeyInJournal::Unknown,
            },
        )
    }

    /// Every record that carries this key, for a command whose answer names what it made.
    pub(crate) fn records_with(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Option<Vec<Record>>, EngineError> {
        self.read(|reader| reader.records_by_key(key))
    }

    /// `None` says that the database cannot be read. That halts.
    fn read<A>(
        &self,
        read: impl FnOnce(&Reader) -> Result<A, ReadError>,
    ) -> Result<Option<A>, EngineError> {
        Ok(self.read_or_halt(read)?.ok())
    }

    fn read_or_halt<A>(
        &self,
        read: impl FnOnce(&Reader) -> Result<A, ReadError>,
    ) -> Result<Result<A, ReadError>, EngineError> {
        let found = {
            let reader = self.0.reader.lock();
            let reader = reader.unwrap_or_else(PoisonError::into_inner);
            read(reader.as_ref().ok_or(EngineError::Stopped)?)
        };
        Ok(found.inspect_err(|error| {
            tracing::error!("the modes halt: {error}");
            self.halt(HaltCause::DatabaseIntegrity);
        }))
    }

    pub(crate) fn subscribe(&self, topic: &Topic) -> Result<Subscription, EngineError> {
        let mut state = self.settled();
        // Nobody would end it any more.
        if state.start == Start::Ended {
            return Err(EngineError::Stopped);
        }
        let subscription = self.0.session.while_open("subscribe", |session| {
            state.only_for(Some(session));
            let number = state.next_subscriber;
            state.next_subscriber += 1;
            let messages = match topic {
                Topic::Safety => state.safety_topic.add(number),
                Topic::System => state.system_topic.add(number),
                _ => state.mode_topic.add(number),
            };
            self.send_snapshot(&mut state, number);
            let id = SubscriberId::of_modes(number);
            Subscription { id, messages }
        });
        Ok(subscription?)
    }

    pub(crate) fn unsubscribe(&self, number: u64) {
        let mut state = self.lock();
        state.mode_topic.remove(number);
        state.safety_topic.remove(number);
        state.system_topic.remove(number);
    }

    pub(crate) fn resync(&self, number: u64) -> Result<bool, Reason> {
        let mut state = self.settled();
        self.0
            .session
            .while_open("resync", |_| self.send_snapshot(&mut state, number))
    }

    /// `false` says that there is no such subscriber, or none any more.
    fn send_snapshot(&self, state: &mut State, number: u64) -> bool {
        let (now, mode) = (self.0.clock.ts_ns(), state.mode());
        let safety = state.safety(&self.0.registry);
        if state.system_topic.has(number) {
            let system = self.system(state);
            return state.system_topic.snapshot(number, now, system);
        }
        state.mode_topic.snapshot(number, now, mode)
            || state.safety_topic.snapshot(number, now, safety)
    }

    /// A locked app gets no more messages.
    pub(crate) fn end_subscriptions(&self) {
        self.lock().only_for(None);
    }

    /// No entry is allowed from here on. It waits for nothing but the lock.
    pub(crate) fn ends(&self) {
        self.lock().start = Start::Ended;
    }

    /// The end of the engine: hands over what still waits for room and lets go of the data
    /// directory. From its begin on no entry is allowed, and after it no command is taken.
    pub(crate) fn close(&self) {
        self.ends();
        loop {
            let (journal, next) = {
                let mut state = self.lock();
                // The planned stop has closed it.
                let Some(journal) = state.journal.clone() else {
                    break;
                };
                let next = journal.durable_seq() + 1;
                self.settle(&mut state);
                if !state.waits_for_room() {
                    state.journal = None;
                    break;
                }
                (journal, next)
            };
            let _ = journal.wait_durable(next);
        }
        // Whoever follows them hears that nothing more comes.
        self.end_subscriptions();
        let reader = self.0.reader.lock();
        reader.unwrap_or_else(PoisonError::into_inner).take();
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn settled(&self) -> MutexGuard<'_, State> {
        let mut state = self.lock();
        self.settle(&mut state);
        state
    }

    /// Takes in what the journal has done since the last look, and publishes what that changed.
    fn settle(&self, state: &mut State) {
        state.settle(&*self.0.clock);
        let shown = state.in_words(&self.0.registry);
        let shown_system = (state.platform_mode(), state.system_changes);
        let new_system = shown_system != state.shown_system;
        if shown == state.shown && !new_system {
            return;
        }
        let [mode, safety] = &shown;
        let [old_mode, old_safety] = &state.shown;
        let (new_mode, new_safety) = (mode != old_mode, safety != old_safety);
        state.shown = shown;
        state.shown_system = shown_system;
        self.0.session.with(|session| {
            state.only_for(session);
            let now = self.0.clock.ts_ns();
            if new_mode {
                let mode = state.mode();
                state.mode_topic.delta(now, mode);
            }
            if new_safety {
                let safety = state.safety(&self.0.registry);
                state.safety_topic.delta(now, safety);
            }
            if new_system {
                let system = self.system(state);
                state.system_topic.delta(now, system);
            }
        });
    }
}

/// The text of the Auto chip (16 §6).
fn auto_orders(environment: Environment, dry_run: bool) -> &'static str {
    match (dry_run, environment) {
        (true, _) => "AUTO: DRY RUN",
        (false, Environment::Paper) => "AUTO: PAPER ORDERS",
        (false, Environment::Live) => "AUTO: REAL ORDERS",
    }
}

fn confirmation(
    action: &str,
    environment: Environment,
    auto_orders: &str,
    strategies: Option<i64>,
) -> Reason {
    let pill = match environment {
        Environment::Paper => "PAPER",
        Environment::Live => "LIVE",
    };
    // Without the number the platform is halted, and the refusal says that in place of this one.
    let strategies = EvidenceValue::Integer(strategies.unwrap_or_default());
    let evidence = [
        ("action", text(action)),
        ("environment", text(pill)),
        ("auto_orders", text(auto_orders)),
        ("active_strategies", strategies),
    ];
    Reason::new(ReasonCode::ConfirmationRequired, evidence)
}

fn text(text: &str) -> EvidenceValue {
    EvidenceValue::Text(text.to_owned())
}

fn topics() -> [Publisher; 3] {
    [Topic::Mode, Topic::Safety, Topic::System].map(|topic| Publisher::new(topic.to_string()))
}
