//! The alerts of the app (17 §1, §1a): the inbox, the topic `alerts` and the acknowledgement.
//!
//! Notify has a thread of its own and reads the records that are durable, after everybody else. So
//! nobody ever waits for it, and it loses nothing: what it has not read is still in the journal.
//! After a crash it reads on behind the newest record that an alert was made from.
//!
//! Two things reach it without a record, and the trading core leaves both in its inbox for it: what
//! an exit waits for, which no record holds (17 §3), and, once the journal has failed, the records
//! that it could not write. The alert of those is shown from memory, and it is written when the
//! journal commits again.
//!
//! A played session has an inbox of its own in the folder of the run, beside its journal: that
//! journal is the same in every run, and Notify works whenever it gets the time.

mod book;
mod inbox;
#[cfg(test)]
mod tests;

pub(crate) use inbox::Inbox;

use crate::engine::{EngineError, Job, Owned, SubscriberId, Subscription, ToThread};
use crate::mode_controller::ModeController;
use crate::owner::session::SharedSession;
use crate::publisher::Publisher;
use crate::trading_core::ToCore;
use api::envelope::{Accepted, CommandEnvelope, Refusal, canonical_text as in_full};
use api::ops::transport::Topic;
use api::types::system::{AckAlert, Alerts, AlertsRequest};
use intellect_core::event::{Event, ModeChanged, Record};
use intellect_core::id::{EventId, IdSource, OrderId, canonical_text};
use intellect_core::reason::Reason;
use intellect_core::scope::InstrumentId;
use intellect_core::time::{Clock, TsNs};
use intellect_core::trading_types::{AlertSeverity, HaltCause};
use market::registry::Registry;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::io;
use std::mem;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use storage::journal::{JournalError, JournalWriter};
use storage::read::{ReadError, Reader, StoredAlert};
use trading::alert_policy::{
    AlertPolicy, Known, Lane, OrderFacts, Raise, halted_by, is_checked, is_named, of_a_stranger,
    of_exits,
};

/// How many requests can wait for the thread.
const REQUESTS: usize = 64;

/// How long it sleeps when nobody wakes it. What has no record is seen no later than this.
const LOOKS: Duration = Duration::from_secs(1);

const SECOND: i64 = 1_000_000_000;

/// The pace of 17 §3.
const REPEATS: i64 = 60 * SECOND;

/// A cause that comes back so soon after its alert first opened opens the same one again. It is a
/// fixed value and no setting (ADR-0047).
const COMES_BACK: i64 = 5 * 60 * SECOND;

/// `alerts.in_app.retention_days`. It is not in the manifest yet, so this is its shipped value.
const RETENTION: i64 = 90 * 24 * 3_600 * SECOND;

/// How many finished alerts one page of the inbox has.
const PAGE: usize = 50;

/// Stands in the place of the count once the thread has ended.
const NOBODY_COUNTS: u32 = u32::MAX;

/// What Notify is made of.
pub(crate) struct Parts {
    pub(crate) inbox: Inbox,
    /// The journal that it reads, and its own connection to it.
    pub(crate) journal: Arc<JournalWriter>,
    pub(crate) facts: Reader,
    /// The clock of these records.
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) ids: Box<dyn IdSource>,
    pub(crate) registry: Arc<Registry>,
    pub(crate) modes: ModeController,
    pub(crate) session: SharedSession,
    /// `None` while no trading core runs.
    pub(crate) core: Option<ToCore>,
}

/// The way to the thread for all others.
#[derive(Clone)]
pub(crate) struct ToNotify {
    thread: ToThread<Notify>,
    waiting: Arc<AtomicU32>,
    /// How many critical alerts are not in the journal's hands yet.
    backlog: Arc<AtomicU32>,
    /// What the checks of the engine name now. `None`: nothing new since the last look.
    checked: Arc<Mutex<Option<Vec<Raise>>>>,
}

impl ToNotify {
    pub(crate) fn new() -> (Self, Queue) {
        let (jobs, queue) = sync_channel(REQUESTS);
        let to_notify = Self {
            thread: ToThread::new(jobs),
            waiting: Arc::default(),
            backlog: Arc::default(),
            checked: Arc::default(),
        };
        (to_notify, queue)
    }

    /// Every state that the checks name. It takes the place of the list before, and it waits for
    /// nobody: the next look, within a second, reads it.
    pub(crate) fn checked(&self, states: Vec<Raise>) {
        *self.checked.lock().unwrap_or_else(PoisonError::into_inner) = Some(states);
    }

    pub(crate) fn backlog(&self) -> u32 {
        self.backlog.load(Ordering::Relaxed)
    }

    #[cfg(test)]
    pub(crate) fn has_backlog(&self, count: u32) {
        self.backlog.store(count, Ordering::Relaxed);
    }

    #[cfg(test)]
    pub(crate) fn has_died(&self) {
        self.waiting.store(NOBODY_COUNTS, Ordering::Relaxed);
    }

    #[cfg(test)]
    pub(crate) fn last_checked(&self) -> Option<Vec<Raise>> {
        self.checked.lock().unwrap().clone()
    }

    /// Something may have become durable. It never waits: without room the thread is at work, and it
    /// looks after each job.
    pub(crate) fn wake(&self) {
        self.thread.wake();
    }

    /// How many alerts wait for the owner, `None` once the thread has ended. It asks nobody, because
    /// a locked page asks it again and again.
    pub(crate) fn waiting(&self) -> Option<u32> {
        let waiting = self.waiting.load(Ordering::Relaxed);
        (waiting != NOBODY_COUNTS).then_some(waiting)
    }

    pub(crate) fn ask<A: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Notify) -> A + Send + 'static,
    ) -> Result<A, EngineError> {
        self.thread.ask(work)
    }

    /// The last look comes before the end of the thread.
    pub(crate) fn end(&self) {
        self.thread.end();
    }
}

/// An alert that is not finished, or whose cause could come back.
struct Entry {
    row: StoredAlert,
    /// The most that the owner was asked for, as weight and need. `None` after a start: no record
    /// says it.
    worst: Option<(u64, u8)>,
    /// This run has found its state itself.
    is_found: bool,
}

impl Entry {
    fn new(row: StoredAlert, is_found: bool) -> Self {
        let worst = None;
        Self {
            row,
            worst,
            is_found,
        }
    }

    fn waits(&self) -> bool {
        let alert = &self.row.alert;
        alert.severity == AlertSeverity::Critical && alert.acknowledged_ts.is_none()
    }

    /// It names a state that is not over. An event has its own record as its cause.
    fn stands(&self) -> bool {
        let alert = &self.row.alert;
        let is_event = alert.cause == canonical_text(alert.last_event_id.as_bytes());
        self.row.closed_ts.is_none() && !is_event
    }

    fn is_finished(&self) -> bool {
        !self.waits() && !self.stands()
    }
}

/// What raises or ends an alert: a record with its time, or the engine itself now.
#[derive(Clone, Copy)]
struct Fact {
    id: Option<EventId>,
    at: TsNs,
}

/// What the thread owns.
pub(crate) struct Notify {
    policy: AlertPolicy,
    inbox: Inbox,
    journal: Arc<JournalWriter>,
    facts: Reader,
    clock: Arc<dyn Clock>,
    ids: Box<dyn IdSource>,
    registry: Arc<Registry>,
    modes: ModeController,
    session: SharedSession,
    core: Option<ToCore>,
    /// The `seq` of the last record that it has read.
    read: u64,
    book: BTreeMap<EventId, Entry>,
    /// Records whose alert came from memory, before they had a `seq`.
    told: HashSet<EventId>,
    /// The causes of a halt that the owner was told of in the place of its record.
    halts: HashSet<HaltCause>,
    /// What this look has made, each with its lane (17 §2).
    made: Vec<(Lane, Record)>,
    /// Items that the journal has not taken.
    unwritten: VecDeque<Vec<Record>>,
    /// Items that it has taken and that are not durable, each with its last `seq`.
    handed: VecDeque<(u64, Vec<Record>)>,
    /// The replays of the journal after which it has looked at them.
    replayed: u64,
    /// What the topic has to say of this look.
    changed: Vec<EventId>,
    topic: Publisher,
    /// The session of those who listen.
    listens: Option<u64>,
    next_subscriber: u64,
    waiting: Arc<AtomicU32>,
    backlog: Arc<AtomicU32>,
    checked: Arc<Mutex<Option<Vec<Raise>>>>,
}

/// The jobs of the thread, and `None` for its end.
pub(crate) type Queue = Receiver<Option<Job<Notify>>>;

impl Owned for Notify {}

impl Notify {
    /// It has read everything that is there when this returns, so the first page that asks sees the
    /// alerts of the run before.
    pub(crate) fn begin(parts: Parts, to_notify: &ToNotify) -> Result<Self, ReadError> {
        let mut notify = Self::new(parts)?;
        notify.waiting = Arc::clone(&to_notify.waiting);
        notify.backlog = Arc::clone(&to_notify.backlog);
        notify.checked = Arc::clone(&to_notify.checked);
        notify.look();
        // The halt of an earlier run stands, and no new record says so.
        for cause in notify.modes.halt_causes() {
            notify.stands(halted_by(cause));
        }
        // No start recovers a trade yet, so it has finished here (M1-50).
        notify.start_has_finished();
        notify.look();
        Ok(notify)
    }

    pub(crate) fn start(self, queue: Queue) -> io::Result<JoinHandle<()>> {
        let thread = thread::Builder::new().name("notify".to_owned());
        thread.spawn(move || self.work(&queue))
    }

    fn new(parts: Parts) -> Result<Self, ReadError> {
        let since = TsNs(parts.clock.ts_ns().0.saturating_sub(COMES_BACK));
        let open = parts.inbox.reader.open_alerts(since)?;
        let entry = |row: StoredAlert| (row.alert.alert_id, Entry::new(row, false));
        Ok(Self {
            policy: AlertPolicy::default(),
            read: parts.inbox.from,
            inbox: parts.inbox,
            journal: parts.journal,
            facts: parts.facts,
            clock: parts.clock,
            ids: parts.ids,
            registry: parts.registry,
            modes: parts.modes,
            session: parts.session,
            core: parts.core,
            book: open.into_iter().map(entry).collect(),
            told: HashSet::new(),
            halts: HashSet::new(),
            made: Vec::new(),
            unwritten: VecDeque::new(),
            handed: VecDeque::new(),
            replayed: 0,
            changed: Vec::new(),
            topic: Publisher::new(Topic::Alerts.to_string()),
            listens: None,
            next_subscriber: 0,
            waiting: Arc::default(),
            backlog: Arc::default(),
            checked: Arc::default(),
        })
    }

    fn work(mut self, queue: &Queue) {
        loop {
            match queue.recv_timeout(LOOKS) {
                Ok(Some(job)) => job(&mut self),
                Err(RecvTimeoutError::Timeout) => {}
                Ok(None) | Err(RecvTimeoutError::Disconnected) => break,
            }
            self.look();
        }
        self.look();
        self.topic.remove_all();
    }

    /// Reads what has become durable and what the core has left for it, and writes and says what
    /// came of it. One look is one item of the journal, so a crash cuts none in half.
    fn look(&mut self) {
        self.settle();
        self.read_records();
        self.read_the_core();
        self.read_the_checks();
        self.repeat();
        self.write();
        self.say();
    }

    /// The settled ones leave the book: they are finished, too old to come back, and stored.
    fn settle(&mut self) {
        // Before the count, so that this number is not from after a replay that nobody has seen.
        let durable = self.inbox.journal.durable_seq();
        let replayed = self.inbox.journal.replayed();
        // While a replay waits, a commit before it can still store them.
        let has_ended = match self.inbox.journal.hand_over(Vec::new()) {
            Ok(_) | Err(JournalError::Replaying) => false,
            Err(_) => true,
        };
        if replayed != self.replayed || has_ended {
            match self.take_back() {
                Ok(()) => self.replayed = replayed,
                // Nothing new is taken before the next look has asked again.
                Err(error) => {
                    tracing::error!("whether an alert is stored cannot be read: {error}");
                }
            }
        } else {
            self.handed.retain(|(last, _)| *last > durable);
        }
        if self.handed.is_empty() && self.unwritten.is_empty() {
            let now = self.clock.ts_ns().0;
            self.book.retain(|_, entry| {
                let first = entry.row.alert.first_ts.0;
                !entry.is_finished() || now.saturating_sub(first) < COMES_BACK
            });
        }
    }

    /// The journal has failed over these, so they are written again, all of them and in their order:
    /// a later one that is stored alone would hide from the next start that an earlier one is
    /// missing. One of them can be stored all the same, and a second one of the same id would fail
    /// the journal again. After a replay their numbers belong to others and prove nothing.
    fn take_back(&mut self) -> Result<(), ReadError> {
        while let Some((_, item)) = self.handed.back() {
            let mut lost = Vec::new();
            for record in item {
                if !self.inbox.reader.holds(record.event_id)? {
                    lost.push(record.clone());
                }
            }
            self.handed.pop_back();
            if !lost.is_empty() {
                self.unwritten.push_front(lost);
            }
        }
        Ok(())
    }

    fn read_records(&mut self) {
        if self.journal.durable_seq() <= self.read {
            return;
        }
        let records = match self.facts.records_after(self.read) {
            Ok(records) => records,
            Err(error) => {
                // The next look tries it again. The authorities halt for it, and not this thread.
                tracing::error!("the new records cannot be read for their alerts: {error}");
                return;
            }
        };
        for (seq, record) in records {
            self.read = seq;
            // A mark ends a run only as its last record. In this one the owner can still keep
            // Intellect running, and an alert behind the mark would be the last record itself. So
            // the next start tells it.
            let is_mark = matches!(
                record.event,
                Event::ModeChanged(ModeChanged::PlannedStop { .. })
            );
            // One whose alert came from memory has it already.
            let is_told = self.told.remove(&record.event_id);
            if !is_told && (!is_mark || seq == self.inbox.found) {
                self.judge(&record);
            }
        }
    }

    fn judge(&mut self, record: &Record) {
        // The recovery of the password writes its own alert, together with its record (21 §5).
        if let Event::AlertIntentCreated(alert) = &record.event {
            return self.take_over(alert.alert_id);
        }
        match &record.event {
            // The Resume brings its record, and the owner knows of it since it began.
            Event::ModeChanged(ModeChanged::Halted(cause)) if self.halts.remove(cause) => return,
            // It stands behind all of them.
            Event::ModeChanged(ModeChanged::Resume) => self.halts.clear(),
            _ => {}
        }
        let (facts, registry) = (&self.facts, &self.registry);
        let known = Known {
            order: &|id| order(facts, id),
            say: &say,
            at: &|moment| registry.local_time(InstrumentId::Spy, moment),
        };
        let wishes = self.policy.wishes(record, &known);
        let fact = Fact {
            id: Some(record.event_id),
            at: record.ts_ns,
        };
        for wish in wishes {
            self.apply(wish, fact);
        }
    }

    /// An alert that somebody else wrote. Those of its own are in the book, or finished and stored.
    fn take_over(&mut self, id: EventId) {
        if self.book.contains_key(&id) {
            return;
        }
        let row = self.facts.alert(id).unwrap_or_else(|error| {
            tracing::error!("an alert cannot be read: {error}");
            None
        });
        let entry = row.map(|row| Entry::new(row, true));
        let Some(entry) = entry.filter(Entry::waits) else {
            return;
        };
        self.book.insert(id, entry);
        if Arc::ptr_eq(&self.journal, &self.inbox.journal) {
            self.changed.push(id);
        } else {
            // The inbox of a run does not have it yet.
            let fact = self.book.get(&id).map(|entry| Fact {
                id: Some(entry.row.alert.last_event_id),
                at: entry.row.alert.last_ts,
            });
            fact.into_iter().for_each(|fact| self.record_row(id, fact));
        }
    }

    fn read_the_core(&mut self) {
        if let Some(core) = self.core.clone() {
            let (named, unwritten) = core.left_for_notify();
            for record in unwritten {
                self.judge(&record);
                self.told.insert(record.event_id);
            }
            if let Some(named) = named {
                let (facts, registry) = (&self.facts, &self.registry);
                let known = Known {
                    order: &|id| order(facts, id),
                    say: &say,
                    at: &|moment| registry.local_time(InstrumentId::Spy, moment),
                };
                let mut states = of_exits(&named.exits, &known);
                states.extend(named.strangers.iter().map(of_a_stranger));
                self.named(states, is_named);
            }
        }
        // No record of this halt can become durable before the Resume. The inbox of a run has a
        // journal of its own, and that one can go on.
        if has_failed(&self.journal) || has_failed(&self.inbox.journal) {
            for cause in self.modes.halt_causes() {
                self.halts.insert(cause);
                self.stands(halted_by(cause));
            }
        }
    }

    fn read_the_checks(&mut self) {
        let checked = self.checked.lock();
        let states = checked.unwrap_or_else(PoisonError::into_inner).take();
        if let Some(states) = states {
            self.named(states, |key, _| is_checked(key));
        }
    }

    /// The critical ones first (17 §2).
    fn write(&mut self) {
        self.made.sort_by_key(|(lane, _)| *lane);
        let item: Vec<_> = mem::take(&mut self.made)
            .into_iter()
            .map(|(_, record)| record)
            .collect();
        if !item.is_empty() {
            self.unwritten.push_back(item);
        }
        while let Some(item) = self.unwritten.front() {
            // Without room, after a failure and after a replay that it has not looked at yet, they
            // wait for the next look.
            let journal = &self.inbox.journal;
            let Ok(seqs) = journal.hand_over_since(self.replayed, item.clone()) else {
                break;
            };
            if let Some(item) = self.unwritten.pop_front() {
                self.handed.push_back((seqs.end.saturating_sub(1), item));
            }
        }
        let waiting = self.book.values().filter(|entry| entry.waits()).count();
        let waiting = u32::try_from(waiting).unwrap_or(NOBODY_COUNTS);
        self.waiting
            .store(waiting.min(NOBODY_COUNTS - 1), Ordering::Relaxed);
        let is_critical = |record: &&Record| {
            matches!(&record.event, Event::AlertIntentCreated(alert)
                if alert.severity == AlertSeverity::Critical)
        };
        let backlog = self.unwritten.iter().flatten().filter(is_critical).count();
        let backlog = u32::try_from(backlog).unwrap_or(u32::MAX);
        self.backlog.store(backlog, Ordering::Relaxed);
    }

    fn say(&mut self) {
        let mut changed = mem::take(&mut self.changed);
        changed.dedup();
        if self.topic.has_nobody() {
            return;
        }
        let session = self.session.clone();
        session.with(|open| {
            self.belong_to(open);
            for id in changed {
                if let Some(entry) = self.book.get(&id) {
                    let alert = inbox::shown(&self.registry, entry);
                    self.topic.delta(self.clock.ts_ns(), alert);
                }
            }
        });
    }

    /// Those of a session that is over get nothing more (19 §1).
    fn belong_to(&mut self, session: Option<u64>) {
        if self.listens != session {
            self.listens = session;
            self.topic.remove_all();
        }
    }

    /// The messages of the topic from now on, the snapshot first.
    pub(crate) fn subscribe(&mut self) -> Result<Subscription, Reason> {
        let session = self.session.clone();
        session.while_open("subscribe", |open| {
            self.belong_to(Some(open));
            let number = self.next_subscriber;
            self.next_subscriber += 1;
            let messages = self.topic.add(number);
            self.send_snapshot(number);
            let id = SubscriberId::of_notify(number);
            Subscription { id, messages }
        })
    }

    pub(crate) fn unsubscribe(&mut self, number: u64) {
        self.topic.remove(number);
    }

    /// `false` says that there is no such subscriber, or none any more.
    pub(crate) fn resync(&mut self, number: u64) -> Result<bool, Reason> {
        let session = self.session.clone();
        session.while_open("resync", |open| {
            self.belong_to(Some(open));
            self.send_snapshot(number)
        })
    }

    fn send_snapshot(&mut self, number: u64) -> bool {
        let waiting = self.book.values().rev().filter(|entry| entry.waits());
        let alerts = waiting.map(|entry| inbox::shown(&self.registry, entry));
        let alerts = alerts.collect();
        let now = self.clock.ts_ns();
        self.topic.snapshot(number, now, Alerts { alerts })
    }

    /// `alerts.inbox`: every alert that is not finished, and then the finished ones, page by page.
    pub(crate) fn page(&self, asked: &AlertsRequest) -> Result<Alerts, ReadError> {
        let before = asked.before.as_ref().map(|id| id.0);
        let is_open = |entry: &&Entry| !entry.is_finished();
        let mut alerts = Vec::new();
        if before.is_none() {
            let open = self.book.values().rev().filter(is_open);
            alerts.extend(open.map(|entry| inbox::shown(&self.registry, entry)));
        }
        // Behind an alert that is not finished the finished ones begin.
        let before = before.filter(|id| self.book.get(id).is_none_or(Entry::is_finished));
        let since = TsNs(self.clock.ts_ns().0.saturating_sub(RETENTION));
        let finished = self.finished(since, before)?;
        alerts.extend(finished.iter().map(|it| inbox::shown(&self.registry, it)));
        Ok(Alerts { alerts })
    }

    /// The book knows better than the table, which can be behind it.
    fn finished(&self, since: TsNs, before: Option<EventId>) -> Result<Vec<Entry>, ReadError> {
        let count = u32::try_from(PAGE + self.book.len()).unwrap_or(u32::MAX);
        let stored = self.inbox.reader.finished_alerts(since, before, count)?;
        let stored = stored.into_iter();
        let mut rows: Vec<_> = stored
            .filter(|row| !self.book.contains_key(&row.alert.alert_id))
            .collect();
        let own = self.book.values().filter(|entry| entry.is_finished());
        // Those in the book ended minutes ago, so each is inside the window.
        let own = own.map(|entry| entry.row.clone());
        let own = own.filter(|row| before.is_none_or(|before| row.alert.alert_id < before));
        rows.extend(own);
        rows.sort_by_key(|row| std::cmp::Reverse(row.alert.alert_id));
        rows.truncate(PAGE);
        Ok(rows.into_iter().map(|row| Entry::new(row, true)).collect())
    }

    /// `alerts.ack`. A second one for the same alert changes nothing.
    pub(crate) fn acknowledges(
        &mut self,
        command: CommandEnvelope<AckAlert>,
    ) -> Result<Accepted, EngineError> {
        let id = command.body.alert_id.0;
        if !self.book.contains_key(&id) {
            let row = self
                .inbox
                .reader
                .alert(id)
                .map_err(EngineError::DataNotRead)?;
            let row = row.ok_or_else(|| Refusal::unknown_id("alert", in_full(id.as_bytes())))?;
            self.book.insert(id, Entry::new(row, true));
        }
        let is_new = self
            .book
            .get(&id)
            .is_some_and(|entry| entry.row.alert.acknowledged_ts.is_none());
        if is_new {
            let caused_by = command.command_id.into();
            self.acknowledge(id, caused_by, command.idempotency_key);
        }
        Ok(Accepted {
            command_id: command.command_id,
        })
    }
}

/// The thread has ended, by a panic too. From here on nobody counts what waits, and no number stands
/// for that.
impl Drop for Notify {
    fn drop(&mut self) {
        self.waiting.store(NOBODY_COUNTS, Ordering::Relaxed);
    }
}

/// The journal takes nothing more, until it is brought back.
fn has_failed(journal: &JournalWriter) -> bool {
    // An item without a record needs no room.
    journal.hand_over(Vec::new()).is_err()
}

/// The registered text of a reason, as a refusal has it.
fn say(reason: &Reason) -> String {
    Refusal::from(reason.clone()).to_string()
}

fn order(facts: &Reader, id: OrderId) -> Option<OrderFacts> {
    let found = facts.alerted_order(id).unwrap_or_else(|error| {
        tracing::error!("an order cannot be read for its alert: {error}");
        None
    });
    found.map(|found| OrderFacts {
        trade_id: found.trade_id,
        is_entry: found.is_entry,
        side: found.side,
        qty: found.qty,
        exposure: found.exposure,
    })
}
