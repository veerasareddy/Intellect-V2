//! What the ModeController holds: what the durable records say, and the changes that wait.

use super::failing::Failing;
use super::gate::automated_book;
use super::stopping::Stopping;
use super::{text, topics};
use crate::publisher::Publisher;
use api::types::system::{
    Halt, HaltCondition, Mode, PerEnvironment, Safety, SafetyBlock, SafetyScope,
};
use api::types::text::Word;
use intellect_core::enums::{Environment, SafetyState};
use intellect_core::event::{Event, ModeChanged, Record, Stream};
use intellect_core::id::{CommandId, EventId, IdError, IdSource, IdempotencyKey};
use intellect_core::reason::{Reason, ReasonCode};
use intellect_core::scope::InstrumentId;
use intellect_core::time::{Clock, MonoNs, TsNs};
use intellect_core::trading_types::{HaltCause, ManualRoute, PlatformMode};
use market::registry::Registry;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use storage::journal::{JournalError, JournalWriter};
use storage::read::StoredModes;

/// The modes of 16 §1 at one point of the journal.
#[derive(Clone)]
pub(super) struct Modes {
    pub environment: Environment,
    pub dry_run: Each<bool>,
    pub manual_route: Each<ManualRoute>,
    pub kill_switch: bool,
    /// Every cause since the last Resume, the first one first.
    pub halts: Vec<(HaltCause, TsNs)>,
}

#[derive(Clone)]
pub(super) struct Each<T> {
    pub paper: T,
    pub live: T,
}

impl<T> Each<T> {
    pub fn of(&self, environment: Environment) -> &T {
        match environment {
            Environment::Paper => &self.paper,
            Environment::Live => &self.live,
        }
    }
}

impl Modes {
    /// What no record has set yet has the value that ships (16 §1). For paper that is the simulator
    /// once the first run has ended: a session that is loaded ends it with a record of its own,
    /// which names no mode, and this build can link no paper account (25 §2).
    pub fn of(stored: StoredModes, first_run_ended: bool) -> Self {
        let paper_route = match first_run_ended {
            true => ManualRoute::Sim,
            false => ManualRoute::Account,
        };
        Self {
            environment: stored.environment.unwrap_or(Environment::Paper),
            // Live starts so every time, whatever was recorded.
            dry_run: Each {
                paper: stored.paper_dry_run.unwrap_or(first_run_ended),
                live: true,
            },
            manual_route: Each {
                paper: stored.paper_manual_route.unwrap_or(paper_route),
                live: ManualRoute::Sim,
            },
            kill_switch: stored.kill_switch.unwrap_or(false),
            halts: stored.halts,
        }
    }

    /// What a session is played with, whatever its records and the copied settings say (33 §5,
    /// point 3): paper with Dry Run on and the simulator, as after a first run.
    pub fn of_a_played_session() -> Self {
        Self::of(StoredModes::default(), true)
    }

    /// The same as the projection does with the record.
    fn apply(&mut self, change: &ModeChanged, at: TsNs) {
        match change {
            ModeChanged::NoPaperAccount => {
                self.dry_run.paper = true;
                self.manual_route.paper = ManualRoute::Sim;
            }
            ModeChanged::DryRun { environment, on } => match environment {
                Environment::Paper => self.dry_run.paper = *on,
                Environment::Live => self.dry_run.live = *on,
            },
            ModeChanged::KillSwitch { engaged } => self.kill_switch = *engaged,
            ModeChanged::Halted(cause) => self.halts.push((*cause, at)),
            ModeChanged::Resume => self.halts.clear(),
            // No command of this build makes one of these.
            ModeChanged::StartSafe
            | ModeChanged::GoLive { .. }
            | ModeChanged::ManualRoute { .. }
            | ModeChanged::Environment(_)
            | ModeChanged::PlannedStop { .. }
            | ModeChanged::UnplannedStopFound { .. } => {}
        }
    }
}

/// What the change does, in words, when it lowers what can happen. Such a change counts before it
/// is durable.
fn tight(event: &Event) -> Option<String> {
    let Event::ModeChanged(change) = event else {
        return None;
    };
    match change {
        ModeChanged::NoPaperAccount => Some("paper orders go to the simulator".to_owned()),
        ModeChanged::DryRun {
            environment,
            on: true,
        } => Some(format!("{environment} Dry Run is on")),
        ModeChanged::KillSwitch { engaged: true } => Some("the kill switch is on".to_owned()),
        ModeChanged::Halted(cause) => Some(format!("the platform is halted by {cause}")),
        _ => None,
    }
}

/// The first answer to a key.
#[derive(Clone)]
pub(super) enum Given {
    Refused(Reason),
    /// An earlier run took this command.
    Recorded(CommandId),
    Taken {
        command_id: CommandId,
        ticket: u64,
    },
}

/// A change that is not durable, or not known to be.
pub(super) struct Pending {
    pub ticket: u64,
    events: Vec<(IdempotencyKey, Event)>,
    /// The same ones in the journal and in the emergency log. `None` until they are needed.
    pub records: Option<Vec<Record>>,
    cause: Option<CommandId>,
    at: (TsNs, MonoNs),
    /// That of its last record, `None` until the journal has taken it.
    seq: Option<u64>,
    /// The log says that it has no record.
    is_told: bool,
}

/// Why a change got no record.
struct NoRecord {
    text: String,
    /// The journal has ended. Otherwise it is an id that is missing, and a later try can get one.
    for_good: bool,
}

/// Whether the boot gate has passed. After the end nothing leads back to `Ready`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Start {
    /// Every step of the start has still to run.
    Booting,
    NotReady,
    Ready,
    Ended,
}

pub(super) struct State {
    /// `None` once the engine ends.
    pub journal: Option<Arc<JournalWriter>>,
    ids: Box<dyn IdSource>,
    durable: Modes,
    /// In the order in which they were made, which is that of their records.
    pub pending: VecDeque<Pending>,
    next_ticket: u64,
    /// Why the last try to hand over what waits got no further. A journal without room is no fault.
    fault: Option<NoRecord>,
    /// `None` while the journal commits, and for a core without an emergency log.
    pub failing: Option<Failing>,
    /// How many commands engage the kill switch whose keys are being looked up.
    pub engaging: u32,
    /// The HALT conditions that are wrong now.
    pub unhealthy: Vec<HaltCause>,
    /// Those of them that nobody has found: their check could not be done.
    pub unchecked: Vec<HaltCause>,
    /// How many halts this run has had.
    pub halts: u64,
    pub start: Start,
    pub answers: HashMap<IdempotencyKey, Given>,
    /// The planned stop that runs.
    pub stop: Option<Stopping>,
    /// The change that holds its mark, and the `seq` of the last mark that is durable.
    pub mark: Option<u64>,
    pub last_mark: Option<u64>,
    pub mode_topic: Publisher,
    pub safety_topic: Publisher,
    pub system_topic: Publisher,
    pub next_subscriber: u64,
    /// The session of the subscribers.
    session: Option<u64>,
    /// The last state of the first two topics.
    pub shown: [String; 2],
    /// What the topic `system` said last: the mode, and how often the rest had changed.
    pub shown_system: (PlatformMode, u64),
    pub system_changes: u64,
    /// The sessions of today without the time.
    pub sessions: String,
}

impl State {
    pub fn new(durable: Modes, journal: Arc<JournalWriter>, ids: Box<dyn IdSource>) -> Self {
        let [mode_topic, safety_topic, system_topic] = topics();
        Self {
            journal: Some(journal),
            ids,
            durable,
            pending: VecDeque::new(),
            next_ticket: 0,
            fault: None,
            failing: None,
            engaging: 0,
            // The causes end with the process that had them, and a start that finds the data
            // damaged does not get this far (`storage::boot::update`).
            unhealthy: Vec::new(),
            unchecked: Vec::new(),
            halts: 0,
            start: Start::NotReady,
            answers: HashMap::new(),
            stop: None,
            mark: None,
            last_mark: None,
            mode_topic,
            safety_topic,
            system_topic,
            next_subscriber: 0,
            session: None,
            shown: Default::default(),
            shown_system: (PlatformMode::Reconciling, 0),
            system_changes: 0,
            sessions: String::new(),
        }
    }

    /// What holds now.
    pub fn effective(&self) -> Modes {
        let mut modes = self.durable.clone();
        for pending in &self.pending {
            for (_, event) in &pending.events {
                match event {
                    Event::ModeChanged(change) if tight(event).is_some() => {
                        modes.apply(change, pending.at.0);
                    }
                    _ => {}
                }
            }
        }
        modes.kill_switch |= self.engaging > 0;
        modes
    }

    /// How many changes there were since the start. One that was taken back counts too.
    pub const fn changes(&self) -> u64 {
        self.next_ticket
    }

    /// It waits from now on. `settle` hands it over.
    pub fn add(
        &mut self,
        cause: Option<CommandId>,
        events: Vec<(IdempotencyKey, Event)>,
        clock: &dyn Clock,
    ) -> u64 {
        let ticket = self.next_ticket;
        self.next_ticket += 1;
        self.pending.push_back(Pending {
            ticket,
            events,
            records: None,
            cause,
            at: (clock.ts_ns(), clock.mono_ns()),
            seq: None,
            is_told: false,
        });
        ticket
    }

    /// The same as `Modes::of` finds at the next start.
    pub fn first_run_has_ended(&mut self, clock: &dyn Clock) {
        let on_the_simulator = ModeChanged::NoPaperAccount;
        self.durable.apply(&on_the_simulator, clock.ts_ns());
    }

    pub fn halt(&mut self, cause: HaltCause, clock: &dyn Clock) {
        // Whoever finds the same failed journal once more says nothing new.
        let is_known = cause == HaltCause::JournalAppendFailures && self.failing.is_some();
        if is_known || self.unhealthy.contains(&cause) {
            return;
        }
        tracing::error!("the platform halts: {cause}");
        self.unhealthy.push(cause);
        self.halts += 1;
        // In one run no two have the same ticket. A later run starts after every record of this one,
        // whatever its clock says.
        let journal = self.journal.as_ref();
        let after = journal.map_or(0, |journal| journal.durable_seq());
        let key = format!("HALTED {cause} {after} {}", self.next_ticket);
        let key = IdempotencyKey::of(key.as_bytes());
        let halted = Event::ModeChanged(ModeChanged::Halted(cause));
        self.add(None, vec![(key, halted)], clock);
    }

    /// Hands over what waits for that, and takes into `durable` what is durable.
    pub fn settle(&mut self, clock: &dyn Clock) {
        let Some(journal) = self.journal.clone() else {
            return;
        };
        if let Some(failing) = &self.failing {
            let mut has_new = false;
            for pending in &mut self.pending {
                has_new |= pending.records.is_none();
                if let Err(error) = pending.records(&mut *self.ids, clock) {
                    tracing::error!("a change has no record: {error}");
                }
            }
            if has_new {
                failing.wakes_the_core();
            }
            self.fault = Some(NoRecord {
                text: "the journal cannot commit".to_owned(),
                for_good: true,
            });
            return;
        }
        self.fault = self.hand_over(&journal, clock).err().map(|text| NoRecord {
            text,
            for_good: journal.hand_over(Vec::new()).is_err(),
        });
        if self.fault.is_some() {
            self.halt(HaltCause::JournalAppendFailures, clock);
        }
        // After that look: a journal that had ended makes no more records durable.
        let durable = journal.durable_seq();
        let is_durable = |first: &mut Pending| first.seq.is_some_and(|seq| seq <= durable);
        while let Some(first) = self.pending.pop_front_if(is_durable) {
            for (_, event) in &first.events {
                if let Event::ModeChanged(change) = event {
                    self.durable.apply(change, first.at.0);
                }
                if let Event::ModeChanged(ModeChanged::PlannedStop { .. }) = event {
                    self.last_mark = first.seq;
                }
            }
        }
        self.tell_what_has_no_record();
    }

    /// One line for each change that is in force without a record. It is the only trace of it when no
    /// core has an emergency log.
    fn tell_what_has_no_record(&mut self) {
        let Some(fault) = &self.fault else {
            return;
        };
        let NoRecord { text, for_good } = fault;
        for pending in &mut self.pending {
            if pending.is_told || (pending.seq.is_some() && !for_good) {
                continue;
            }
            pending.is_told = true;
            for change in pending.events.iter().filter_map(|(_, event)| tight(event)) {
                tracing::error!(
                    "a change has no record, and without one a restart loses it: {change}: {text}"
                );
            }
        }
    }

    /// A full queue is no error: what finds no room there waits for the next time.
    fn hand_over(&mut self, journal: &JournalWriter, clock: &dyn Clock) -> Result<(), String> {
        let ids = &mut *self.ids;
        for pending in self.pending.iter_mut().filter(|one| one.seq.is_none()) {
            let records = pending.records(ids, clock);
            let records = records.map_err(|error| error.to_string())?;
            match journal.hand_over(records.clone()) {
                // An item has a record, so its range is not empty.
                Ok(seqs) => pending.seq = Some(seqs.end.saturating_sub(1)),
                Err(JournalError::Full) => return Ok(()),
                Err(error) => return Err(error.to_string()),
            }
        }
        // With nothing to write it still says whether the journal has ended.
        let is_running = journal.hand_over(Vec::new());
        is_running.map(drop).map_err(|error| error.to_string())
    }

    /// A change that allows more is taken only when the journal has it. If not, it is as if it was
    /// never asked.
    pub fn keep_handed_over(&mut self, ticket: u64, operation: &str) -> Result<(), Reason> {
        if self.waiting(ticket) != Some(None) {
            return Ok(());
        }
        self.withdraw(ticket);
        let has_failed = self.unhealthy.contains(&HaltCause::JournalAppendFailures);
        if has_failed || self.failing.is_some() {
            return Err(self.halted());
        }
        let evidence = [("operation", text(operation))];
        Err(Reason::new(ReasonCode::JournalBusy, evidence))
    }

    /// `None` once it is durable. The `seq` is `None` until the journal has taken it.
    pub fn waiting(&self, ticket: u64) -> Option<Option<u64>> {
        let mut pending = self.pending.iter();
        let found = pending.find(|pending| pending.ticket == ticket);
        found.map(|pending| pending.seq)
    }

    /// Not as things are now: a later try may still get an id.
    pub fn will_not_be_durable(&self, seq: Option<u64>) -> bool {
        let fault = self.fault.as_ref();
        fault.is_some_and(|fault| fault.for_good || seq.is_none())
    }

    /// Takes a change back that the journal has not taken.
    pub fn withdraw(&mut self, ticket: u64) {
        let is_it = |one: &Pending| one.ticket == ticket && one.seq.is_none();
        self.pending.retain(|one| !is_it(one));
    }

    /// The ticket of a change that is not one of these.
    pub const fn next_ticket(&mut self) -> u64 {
        let ticket = self.next_ticket;
        self.next_ticket += 1;
        ticket
    }

    pub fn draw(&mut self, at: TsNs) -> Result<EventId, IdError> {
        EventId::draw(&mut *self.ids, at)
    }

    pub const fn is_latched_in_the_journal(&self) -> bool {
        !self.durable.halts.is_empty()
    }

    /// A Resume with this ticket is in the journal, and every change before it that counted. One that
    /// was refused is gone.
    pub fn resumes(&mut self, ticket: u64) {
        while let Some(one) = self.pending.pop_front_if(|one| one.ticket < ticket) {
            for (_, event) in one.events.iter().filter(|_| one.counts_unrecorded()) {
                if let Event::ModeChanged(change) = event {
                    self.durable.apply(change, one.at.0);
                }
            }
        }
        self.durable.halts.clear();
    }

    /// Whether a change still waits for room in a journal that runs.
    pub fn waits_for_room(&self) -> bool {
        let mut pending = self.pending.iter();
        pending.any(|one| one.seq.is_none() && !self.will_not_be_durable(None))
    }

    /// Ends every subscriber of another session.
    pub fn only_for(&mut self, session: Option<u64>) {
        if session.is_none() || self.session != session {
            self.mode_topic.remove_all();
            self.safety_topic.remove_all();
            self.system_topic.remove_all();
        }
        self.session = session;
    }

    /// The refusal of 16 §7 in HALTED. It names what halted first.
    pub fn halted(&self) -> Reason {
        let cause = self.effective().halts.first().map(|(cause, _)| *cause);
        halted_by(cause.unwrap_or(HaltCause::JournalAppendFailures))
    }

    pub fn platform_mode(&self) -> PlatformMode {
        let modes = self.effective();
        if self.stop.is_some() {
            PlatformMode::ShuttingDown
        } else if self.failing.as_ref().is_some_and(Failing::is_replaying) {
            PlatformMode::Replaying
        } else if !modes.halts.is_empty() {
            PlatformMode::Halted
        } else if self.start == Start::Booting {
            PlatformMode::Booting
        } else if self.start != Start::Ready {
            PlatformMode::Reconciling
        } else if modes.kill_switch {
            PlatformMode::ExitOnly
        } else {
            PlatformMode::Ready
        }
    }

    pub fn safety_state(&self) -> SafetyState {
        if !self.effective().halts.is_empty() {
            SafetyState::Halted
        } else if self.blocks().is_empty() {
            SafetyState::Normal
        } else {
            SafetyState::Degraded
        }
    }

    /// Why no new entry is taken on the whole platform.
    pub fn blocks(&self) -> Vec<Reason> {
        let code_if = |blocks: bool, code| blocks.then_some(code);
        let codes = [
            code_if(self.effective().kill_switch, ReasonCode::KillSwitch),
            code_if(self.start != Start::Ready, ReasonCode::PlatformNotReady),
        ];
        let mode = self.platform_mode().to_string();
        let reason = |code| Reason::new(code, [("platform_mode", text(&mode))]);
        let others = codes.into_iter().flatten().map(reason);
        self.stopping().into_iter().chain(others).collect()
    }

    pub fn mode(&self) -> Mode {
        let modes = self.effective();
        Mode {
            environment: Word(modes.environment),
            dry_run: PerEnvironment {
                paper: modes.dry_run.paper,
                live: modes.dry_run.live,
            },
            manual_route: PerEnvironment {
                paper: Word(modes.manual_route.paper),
                live: Word(modes.manual_route.live),
            },
            kill_switch: modes.kill_switch,
            automated_book: Word(automated_book(&modes)),
        }
    }

    pub fn safety(&self, registry: &Registry) -> Safety {
        let blocks = self.blocks().into_iter().map(|reason| SafetyBlock {
            scope: SafetyScope::Platform,
            reason: reason.into(),
        });
        Safety {
            state: Word(self.safety_state()),
            blocks: blocks.collect(),
            halt: self.shown_halt(registry),
        }
    }

    /// The state of each topic as it is sent.
    pub fn in_words(&self, registry: &Registry) -> [String; 2] {
        let words = [
            serde_json::to_string(&self.mode()),
            serde_json::to_string(&self.safety(registry)),
        ];
        // Both are plain data, so both can be written.
        words.map(Result::unwrap_or_default)
    }

    pub fn shown_halt(&self, registry: &Registry) -> Option<Halt> {
        let halts = self.effective().halts;
        let (cause, since) = *halts.first()?;
        let mut causes: Vec<HaltCause> = Vec::new();
        for (cause, _) in halts {
            if !causes.contains(&cause) {
                causes.push(cause);
            }
        }
        let conditions = causes.into_iter().map(|cause| HaltCondition {
            invariant: Word(cause),
            healthy: !self.unhealthy.contains(&cause),
        });
        Some(Halt {
            cause: Word(cause),
            since_ts_ns: since,
            // On the clocks of New York, as every time of the platform itself.
            since: registry.local_time(InstrumentId::Spy, since),
            conditions: conditions.collect(),
        })
    }
}

/// The refusal that names this cause.
pub(crate) fn halted_by(cause: HaltCause) -> Reason {
    let evidence = [("halt_reason", text(&cause.to_string()))];
    Reason::new(ReasonCode::HaltedResumeRequired, evidence)
}

impl Pending {
    /// Whether it is meant also when the journal does not take it: it lowers what can happen, or it
    /// is the mark of a planned stop.
    pub fn counts_unrecorded(&self) -> bool {
        self.events.iter().all(|(_, event)| {
            let is_mark = matches!(event, Event::ModeChanged(ModeChanged::PlannedStop { .. }));
            is_mark || tight(event).is_some()
        })
    }

    fn records(
        &mut self,
        ids: &mut dyn IdSource,
        clock: &dyn Clock,
    ) -> Result<&Vec<Record>, IdError> {
        let records = match self.records.take() {
            Some(records) => records,
            None => self.draw(ids).or_else(|_| {
                // The clock may have been wrong when it was made, and be right now.
                self.at = (clock.ts_ns(), clock.mono_ns());
                self.draw(ids)
            })?,
        };
        Ok(self.records.insert(records))
    }

    fn draw(&self, ids: &mut dyn IdSource) -> Result<Vec<Record>, IdError> {
        let (ts_ns, mono_ns) = self.at;
        let events = self.events.iter();
        events
            .map(|(key, event)| {
                Ok(Record {
                    event_id: EventId::draw(ids, ts_ns)?,
                    stream: Stream::System,
                    ts_ns,
                    mono_ns,
                    causation_id: self.cause.map(Into::into),
                    correlation_id: None,
                    idempotency_key: *key,
                    event: event.clone(),
                })
            })
            .collect()
    }
}
