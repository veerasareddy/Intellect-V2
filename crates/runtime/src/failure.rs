//! What goes on when the journal cannot commit (10 §2, "When a commit fails or hangs").
//!
//! From the failed commit on the trading core keeps every record in memory, in the order in which
//! all were made, and hands the few that reduce risk to `emergency.log`. The owner's Resume brings
//! all of them into the journal, and so does the next start with those of the file. Nothing here
//! decides about a trade, and nothing here waits but the start.

use crate::engine::StartError;
use intellect_core::contract::AllocationId;
use intellect_core::event::{Event, ModeChanged, Record};
use intellect_core::id::{EventId, OrderId, TradeId};
use intellect_core::reason::Reason;
use intellect_core::time::MonoNs;
use intellect_core::trading_types::OrderPurpose;
use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::mem;
use std::sync::mpsc::{SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use storage::emergency::{
    Admitted, AppendError, EmergencyWriter, FileState, Found, Ground, Told, at_resume,
};
use storage::journal::{JournalError, JournalWriter, Replayed};
use storage::paths::DataDir;

/// How long nothing is handed over after an append that failed. It is the shipped time of a rung.
/// The slow tries of the protection get a setting of their own with M1-91.
const PAUSE: Duration = Duration::from_secs(1);

/// Starts the emergency log of this directory, which the journal has just been opened for, and
/// brings what it holds into the journal before anything else is written (10 §2 step 4). A record
/// that contradicts the tables ends the start, and the file stays as it is.
///
/// What the file holds is for this start, and `tell` gets every answer after it.
pub(crate) fn open(
    dir: &DataDir,
    journal: &JournalWriter,
    tell: impl Fn(Told) + Send + 'static,
) -> Result<EmergencyWriter, StartError> {
    let (first, found) = sync_channel(1);
    let first = Mutex::new(Some(first));
    let writer = EmergencyWriter::start(dir, move |told| {
        let first = first.lock().unwrap_or_else(PoisonError::into_inner).take();
        match first {
            Some(first) => drop(first.send(told)),
            None => tell(told),
        }
    });
    let writer = writer.map_err(StartError::Thread)?;
    // The thread reads the file before anything else, and it says so whatever it finds.
    let Ok(Told::Found(Found { records, state })) = found.recv() else {
        return Err(StartError::Journal(JournalError::Panicked));
    };
    let is_new = matches!(
        state,
        FileState::Whole | FileState::Missing | FileState::NotLaidOut
    );
    if !(is_new && records.is_empty()) {
        tracing::warn!(
            "{} records of the emergency log go into the journal: {state}",
            records.len()
        );
        let (done, replayed) = channel();
        let handed = journal.replay(records, move |it| drop(done.send(it)));
        handed.map_err(StartError::of)?;
        // Without a word the commit has failed, and the error of the journal names the record. The
        // journal says it a moment later, so this waits for it.
        let replayed = replayed.recv().map_err(|_| {
            let failed = journal.wait_durable(u64::MAX).err();
            StartError::of(failed.unwrap_or(JournalError::Panicked))
        })?;
        let laid_out = writer.reset(replayed);
        laid_out.map_err(|_| StartError::Journal(JournalError::Panicked))?;
    }
    Ok(writer)
}

/// What the trading core has beside its accounts for the time without a journal.
pub(crate) struct Failure {
    /// `None`: this core has no emergency log. Then nothing is recorded after a failure.
    writer: Option<Arc<EmergencyWriter>>,
    /// The items that the journal has and has not committed, each with the `seq` of its last record.
    handed: VecDeque<(u64, Vec<Record>)>,
    /// Every record from the failed commit on, in the order in which they were made.
    memory: Vec<Record>,
    /// What an append has to bring. A command goes once. Everything else goes along until an append
    /// with it was answered "yes".
    items: Vec<Item>,
    /// The appends without an answer, and what each of them brings.
    open: BTreeMap<u64, Vec<EventId>>,
    /// The end of the pause after an append that failed.
    pause: Option<MonoNs>,
    /// The shares for which a flatten stands, and the records by which one begins or ends.
    flattening: HashSet<AllocationId>,
    flattened: HashSet<EventId>,
    resume: Option<Resume>,
    /// The latch was released, and entries wait until the broker was compared (T-FSM-300).
    pub makes_ready: bool,
}

struct Item {
    admitted: Admitted,
    is_command: bool,
}

/// What the owner's Resume gets for an answer.
pub(crate) type Resumed = Result<(), Reason>;

/// A Resume that has not come to its end.
enum Resume {
    /// The file is read once more.
    Reads(Box<Record>, SyncSender<Resumed>),
    /// The journal commits these.
    Commits(HashSet<EventId>, SyncSender<Resumed>),
}

/// What became of an append: what it brings, and its number when the writer has taken it.
pub(crate) type Appended = (Vec<EventId>, Option<u64>);

impl Failure {
    pub fn new(writer: Option<Arc<EmergencyWriter>>) -> Self {
        Self {
            writer,
            handed: VecDeque::new(),
            memory: Vec::new(),
            items: Vec::new(),
            open: BTreeMap::new(),
            pause: None,
            flattening: HashSet::new(),
            flattened: HashSet::new(),
            resume: None,
            makes_ready: false,
        }
    }

    pub const fn has_a_file(&self) -> bool {
        self.writer.is_some()
    }

    pub const fn is_resuming(&self) -> bool {
        self.resume.is_some()
    }

    /// Whether the journal commits what a Resume has brought it. What is made now goes behind that.
    pub const fn commits(&self) -> bool {
        matches!(self.resume, Some(Resume::Commits(..)))
    }

    /// Whether a record that is made now goes into the file. While a Resume runs nothing is decided.
    pub fn can_record(&self, now: MonoNs) -> bool {
        let is_over = self.pause.is_none_or(|end| end.0 <= now.0);
        self.has_a_file() && !self.is_resuming() && is_over
    }

    /// Whether an answer is on its way that changes what is to be done.
    pub fn waits(&self) -> bool {
        self.is_resuming() || !self.open.is_empty()
    }

    // While the journal commits.

    /// Follows the flattens of the owner. The record of one says only that it stands, and not that
    /// it begins.
    pub fn sees(&mut self, records: &[Record]) {
        for record in records {
            let Event::ProtectionChanged(said) = &record.event else {
                continue;
            };
            let share = &said.allocation;
            let has_changed = match said.exits.flatten {
                true => self.flattening.insert(share.clone()),
                false => self.flattening.remove(share),
            };
            if has_changed {
                self.flattened.insert(record.event_id);
            }
        }
    }

    /// The flattens of an account that comes back.
    pub fn stand<'a>(&mut self, shares: impl Iterator<Item = &'a AllocationId>) {
        self.flattening.extend(shares.cloned());
    }

    pub fn is_of_a_flatten(&self, record: EventId) -> bool {
        self.flattened.contains(&record)
    }

    /// The journal has taken this item, and it is not durable yet.
    pub fn handed_over(&mut self, last: u64, item: Vec<Record>) {
        if self.has_a_file() {
            self.handed.push_back((last, item));
        }
    }

    pub fn is_durable(&mut self, durable_seq: u64) {
        while self
            .handed
            .pop_front_if(|(last, _)| *last <= durable_seq)
            .is_some()
        {}
    }

    // Without the journal.

    /// What the journal has not stored, the oldest first.
    pub fn take_handed(&mut self) -> Vec<Record> {
        let handed = self.handed.drain(..);
        handed.flat_map(|(_, item)| item).collect()
    }

    /// Keeps a record. `true`: it is a command, and the next append brings it. One that the file does
    /// not take gets no record.
    pub fn keep(&mut self, record: Record, ground: Option<Ground>, is_command: bool) -> bool {
        let admitted = ground.map(|ground| Admitted::new(record.clone(), ground));
        self.memory.push(record);
        match admitted {
            None => false,
            Some(Ok(admitted)) => {
                self.items.push(Item {
                    admitted,
                    is_command,
                });
                is_command
            }
            Some(Err(error)) => {
                tracing::error!("{error}");
                false
            }
        }
    }

    /// The command of this record was withdrawn, so the record is dropped.
    pub fn drop_record(&mut self, record: EventId) {
        // It is among the last ones.
        let at = self.memory.iter().rposition(|it| it.event_id == record);
        if let Some(at) = at {
            self.memory.remove(at);
        }
        self.items
            .retain(|item| item.admitted.record().event_id != record);
    }

    /// Hands over what has not been, `of_the_modes` with it. Every append begins with a latch as long
    /// as one has no "yes", so no record can stand in the file without it (10 §2). Each latch more
    /// begins an append of its own.
    ///
    /// `None` for the modes says that no latch has a record yet, and then nothing is handed over.
    pub fn append(&mut self, of_the_modes: Option<Vec<Admitted>>, now: MonoNs) -> Vec<Appended> {
        let Some(of_the_modes) = of_the_modes else {
            return Vec::new();
        };
        let Some(writer) = self.writer.clone().filter(|_| self.can_record(now)) else {
            return Vec::new();
        };
        let under_way: HashSet<EventId> = self.open.values().flatten().copied().collect();
        let is_new = |it: &Admitted| !under_way.contains(&it.record().event_id);
        let mut all = self.items.iter().map(|item| &item.admitted);
        // Neither a trade nor an order that was found needs a record alone.
        let has_new = all.any(|it| {
            let record = it.record();
            is_new(it) && planned(record).is_none() && found_order(record).is_none()
        });
        if !has_new && !of_the_modes.iter().any(is_new) {
            return Vec::new();
        }
        self.pause = None;
        let is_the_mark = |it: &Admitted| {
            matches!(
                it.record().event,
                Event::ModeChanged(ModeChanged::PlannedStop { .. })
            )
        };
        let (latches, others) = of_the_modes
            .into_iter()
            .partition::<Vec<_>, _>(Admitted::is_latch);
        // Nothing of the run comes after its mark.
        let (marks, others) = others.into_iter().partition::<Vec<_>, _>(is_the_mark);
        let mut latches = latches.into_iter();
        let first = latches.next().into_iter().chain(others);
        let first = first.chain(self.take_items()).chain(marks);
        let mut appends = vec![first.collect::<Vec<_>>()];
        appends.extend(latches.filter(is_new).map(|latch| vec![latch]));
        let handed = appends.into_iter().map(|append| {
            let ids: Vec<_> = append.iter().map(|it| it.record().event_id).collect();
            let number = writer.append(append);
            let number = number.inspect_err(|error| tracing::error!("no record is taken: {error}"));
            (ids, number.ok())
        });
        let handed: Vec<_> = handed.collect();
        for (ids, number) in &handed {
            match number {
                Some(number) => drop(self.open.insert(*number, ids.clone())),
                None => self.pauses(now),
            }
        }
        handed
    }

    /// The items for one append, in the order in which they were made. A trade goes only with a
    /// record that needs it, and with the trades that it continues. An order that was found goes only
    /// with its cancel.
    fn take_items(&mut self) -> Vec<Admitted> {
        let mut needed: BTreeSet<TradeId> = BTreeSet::new();
        let mut cancelled: BTreeSet<OrderId> = BTreeSet::new();
        let mut taken = Vec::new();
        for item in self.items.iter().rev() {
            let record = item.admitted.record();
            if let Event::OrderCancelRequested(asked) = &record.event {
                cancelled.insert(asked.order_id);
            }
            if found_order(record).is_some_and(|order_id| !cancelled.contains(&order_id)) {
                continue;
            }
            match planned(record) {
                Some((trade_id, continues)) if needed.contains(&trade_id) => {
                    needed.extend(continues);
                }
                Some(_) => continue,
                None => needed.extend(needs(record)),
            }
            taken.push(item.admitted.clone());
        }
        taken.reverse();
        // It leaves with this append or never.
        self.items.retain(|item| !item.is_command);
        taken
    }

    fn pauses(&mut self, now: MonoNs) {
        let pause = i64::try_from(PAUSE.as_nanos()).unwrap_or(i64::MAX);
        self.pause = Some(MonoNs(now.0.saturating_add(pause)));
    }

    /// The answer to an append. Gives what it brought.
    pub fn answered(
        &mut self,
        number: u64,
        result: &Result<(), AppendError>,
        now: MonoNs,
    ) -> Vec<EventId> {
        let ids = self.open.remove(&number).unwrap_or_default();
        match result {
            Ok(()) => {
                let is_there = |item: &Item| ids.contains(&item.admitted.record().event_id);
                self.items.retain(|item| !is_there(item));
            }
            Err(_) => self.pauses(now),
        }
        ids
    }

    /// The emergency log does not answer in time, so every open append counts as failed. Gives what
    /// they bring. A Resume that waits for the file ends with `no`.
    pub fn gives_up(&mut self, no: Reason) -> Vec<EventId> {
        if !self.commits() {
            self.goes_on(no);
        }
        mem::take(&mut self.open).into_values().flatten().collect()
    }

    // The owner's Resume (08 T-FSM-299, T-FSM-300).

    /// It begins with a look into the file. While an answer is outstanding it does not begin: those
    /// records would come into the file behind that look. Then the owner gets `no`.
    pub fn resumes(&mut self, record: Box<Record>, answer: SyncSender<Resumed>, no: Reason) {
        let writer = self.writer.as_ref().filter(|_| !self.waits());
        if writer.is_some_and(|writer| !writer.is_outstanding() && writer.read().is_ok()) {
            self.resume = Some(Resume::Reads(record, answer));
        } else {
            // Whoever has asked can have gone.
            let _ = answer.send(Err(no));
        }
    }

    /// The file was read for a Resume. Gives everything that goes into the journal, in the order in
    /// which it was made.
    pub fn found(&mut self, found: Found, of_the_modes: Vec<Record>) -> Option<Vec<Record>> {
        let (resume, answer) = match self.resume.take()? {
            Resume::Reads(resume, answer) => (resume, answer),
            other @ Resume::Commits(..) => {
                self.resume = Some(other);
                return None;
            }
        };
        // Memory stays as it is until the commit is there. Each append until the first "yes" brought
        // the same records, and the journal takes each of them once.
        let file = found.records;
        let in_the_file: HashSet<_> = file.iter().map(|record| record.event_id).collect();
        let mut memory = self.memory.clone();
        // One that is in the file has its place by that.
        let of_the_modes = of_the_modes.into_iter();
        for record in of_the_modes.filter(|record| !in_the_file.contains(&record.event_id)) {
            let later = |it: &Record| it.mono_ns.0 > record.mono_ns.0;
            let at = memory.iter().position(later).unwrap_or(memory.len());
            memory.insert(at, record);
        }
        let all = at_resume(file, memory, *resume);
        let ids = all.iter().map(|record| record.event_id).collect();
        self.resume = Some(Resume::Commits(ids, answer));
        Some(all)
    }

    /// The journal has all that the Resume brought, and goes on. Gives these records and the way
    /// back to the owner.
    pub fn is_over(&mut self) -> Option<(HashSet<EventId>, SyncSender<Resumed>)> {
        let Some(Resume::Commits(ids, answer)) = self.resume.take() else {
            return None;
        };
        self.memory.clear();
        self.items.clear();
        self.pause = None;
        Some((ids, answer))
    }

    /// The file is laid out anew. Nothing waits for that.
    pub fn resets(&self, replayed: Replayed) {
        let Some(writer) = &self.writer else {
            return;
        };
        if let Err(error) = writer.reset(replayed) {
            tracing::error!("the emergency log keeps its records: {error}");
        }
    }

    /// The Resume has failed, and everything is kept as before it.
    pub fn goes_on(&mut self, reason: Reason) {
        if let Some(Resume::Reads(_, answer) | Resume::Commits(_, answer)) = self.resume.take() {
            let _ = answer.send(Err(reason));
        }
    }
}

/// The trade that this record plans, and the one that it continues.
fn planned(record: &Record) -> Option<(TradeId, Option<TradeId>)> {
    match &record.event {
        Event::TradePlanned(planned) => Some((planned.trade_id, planned.continuation_of)),
        _ => None,
    }
}

/// The order that this record is the first one of, although the engine did not send it now: it was
/// found at the broker.
fn found_order(record: &Record) -> Option<OrderId> {
    match &record.event {
        Event::OrderCreated(created) if created.purpose == OrderPurpose::Unknown => {
            Some(created.order_id)
        }
        _ => None,
    }
}

/// The trade that a table has to have before it can take this record.
fn needs(record: &Record) -> Option<TradeId> {
    match &record.event {
        Event::OrderCreated(created) => Some(created.trade_id),
        Event::AllocationChanged(changed) => Some(changed.allocation.trade_id),
        Event::ProtectionChanged(changed) => Some(changed.allocation.trade_id),
        _ => None,
    }
}
