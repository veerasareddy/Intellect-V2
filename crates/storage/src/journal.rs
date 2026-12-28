//! The journal writer: one thread owns the only write connection of `intellect.db` and commits
//! every record together with its projection rows (10 §2, §6).
//!
//! All records of one event are one item. An item lies in one commit or in none (ADR-0046).
//!
//! No hand-over waits for the writer, whatever the writer does. The writer is in one of three
//! states:
//!
//! - **Running.** A record gets its `seq` when it is handed over. When the queue is full, the whole
//!   item is refused.
//! - **Failed.** A commit returned an error, or the thread panicked. Nothing is committed after
//!   that, so no record passes the gap. Every caller that waits for a record and every later
//!   hand-over gets the error. Only `replay` and a new start leave this state. One that hangs is
//!   treated as failed (`hang`).
//! - **Stopped.** `shutdown` was called. Everything handed over before it is committed, and every
//!   later hand-over is refused.
//!
//! `replay` stores the records that could not be stored in time: those of `emergency.log`, and at the
//! owner's Resume those that waited in memory (10 §2, "Emergency log").

mod hang;

use crate::instance::{InstanceError, InstanceLock};
use crate::open::{OpenError, write_connection};
use crate::paths::DataDir;
use crate::projection::project;
use intellect_core::contract::AllocationId;
use intellect_core::event::{Event, EventError, EventType, LinkedId, Record};
use intellect_core::id::{EventId, IdError, IdempotencyKey, OrderId};
use intellect_core::time::{MonoNs, TsNs};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, ffi, params};
use serde::Serialize;
use std::fmt;
use std::io;
use std::iter;
use std::mem;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// The checkpoint threshold of production, in frames of the write-ahead log: the value the owner
/// confirmed on the measurement of M0 (ADR-0031 step 7, D-62).
pub const CHECKPOINT_THRESHOLD: u32 = 1000;

/// How many items can wait for the writer.
pub(crate) const CAPACITY: usize = 1024;

/// A commit that holds so many records takes no further item. So the length of a commit does not
/// grow with what waits, and the first records of a full queue are durable long before the last.
const COMMIT_RECORDS: usize = 1024;

/// The records of one event and the `seq` of the first. Each next one has the next number.
type Item<R> = (u64, Vec<R>);

/// What waits for the thread.
enum Handed<R> {
    Item(Item<R>),
    Replay(Replay<R>),
}

struct Replay<R> {
    records: Vec<R>,
    done: Box<dyn FnOnce(Replayed) + Send>,
}

/// The proof that a replay is committed. Only the writer makes one.
#[derive(Debug, PartialEq, Eq)]
pub struct Replayed {
    seqs: Vec<u64>,
}

impl Replayed {
    /// The `seq` of each record of the replay, in their order. One that the journal held already has
    /// the `seq` that it had there.
    pub fn seqs(&self) -> &[u64] {
        &self.seqs
    }
}

/// The hand-over side of the journal, shared by every thread that writes records. Its records are
/// always those of `core`; only the measurement of M0-52 has another kind, and only in this crate.
pub struct JournalWriter<R = Record> {
    /// `None` after a shutdown. The lock is held over a hand-over, so the items enter the queue in
    /// the order of their `seq`. Nobody waits for anything while holding it.
    handover: Mutex<Option<Handover<R>>>,
    /// `None` after a shutdown, which holds this lock until the thread has ended.
    thread: Mutex<Option<JoinHandle<()>>>,
    progress: Arc<Progress>,
    /// Held as long as this value or the thread lives: `drop` leaves one that hangs behind.
    _instance: Arc<InstanceLock>,
}

struct Handover<R> {
    /// `None` when it is the one after the last durable record: at the start and after a replay.
    next_seq: Option<u64>,
    queue: SyncSender<Handed<R>>,
    /// It has had its last record.
    is_closed: bool,
}

/// What the writer tells the trading core (04 §4).
#[derive(Debug)]
pub enum Answer {
    /// Every record up to this `seq` is durable.
    Durable(u64),
    /// No record after `durable_seq` counts as durable, and none will: this writer commits nothing
    /// more. After `Commit` a restart shows whether one of them is in the file.
    Failed {
        durable_seq: u64,
        error: JournalError,
    },
}

impl JournalWriter {
    /// Takes the lock of the data directory, opens `intellect.db` and starts the thread. The lock
    /// makes a second writer impossible, in this process and in any other (T-A-008).
    ///
    /// A checkpoint runs only when more than `checkpoint_threshold` frames wait for it.
    pub fn start(dir: &DataDir, checkpoint_threshold: u32) -> Result<Self, JournalError> {
        Self::start_with(dir, checkpoint_threshold, CAPACITY, project)
    }

    /// The same as `start_telling` for a caller that already holds the lock, because it looked at the
    /// file first.
    pub fn start_locked(
        instance: InstanceLock,
        dir: &DataDir,
        checkpoint_threshold: u32,
        tell: impl Fn(Answer) + Send + 'static,
    ) -> Result<Self, JournalError> {
        let db = write_connection(&dir.intellect_db()).map_err(JournalError::Open)?;
        let project = Telling(tell);
        Self::start_on(instance, db, checkpoint_threshold, CAPACITY, project)
    }

    /// The same as `start`, and `tell` gets every answer of the writer, on the thread of the writer
    /// and in their order.
    ///
    /// `tell` never waits for anything, because the next commit and `shutdown` wait for it. It puts
    /// the answer into the queue of the trading core with a call that returns at once: if it waited
    /// for room there while the core waits for the journal, both would stand still for ever.
    pub fn start_telling(
        dir: &DataDir,
        checkpoint_threshold: u32,
        tell: impl Fn(Answer) + Send + 'static,
    ) -> Result<Self, JournalError> {
        Self::start_with(dir, checkpoint_threshold, CAPACITY, Telling(tell))
    }
}

impl<R: Send + 'static> JournalWriter<R> {
    fn start_with(
        dir: &DataDir,
        threshold: u32,
        capacity: usize,
        project: impl Project<Record = R>,
    ) -> Result<Self, JournalError> {
        let instance = InstanceLock::take(dir).map_err(JournalError::Instance)?;
        let db = write_connection(&dir.intellect_db()).map_err(JournalError::Open)?;
        Self::start_on(instance, db, threshold, capacity, project)
    }

    /// `db` comes from `write_connection` and is in the directory of the lock.
    pub(crate) fn start_on(
        instance: InstanceLock,
        db: Connection,
        threshold: u32,
        capacity: usize,
        project: impl Project<Record = R>,
    ) -> Result<Self, JournalError> {
        let durable_seq = last_seq(&db).map_err(|error| JournalError::Open(error.into()))?;
        let progress = Arc::new(Progress::new(durable_seq));
        let writer = Writer {
            db,
            project,
            threshold,
            limit: COMMIT_RECORDS,
            replays: false,
            progress: Arc::clone(&progress),
        };
        let (queue, receiver) = sync_channel(capacity);
        let instance = Arc::new(instance);
        let held = Arc::clone(&instance);
        let thread = thread::Builder::new()
            .name("journal-writer".to_owned())
            .spawn(move || {
                let _held = held;
                writer.work(&receiver);
            })
            .map_err(JournalError::Thread)?;
        Ok(Self {
            handover: Mutex::new(Some(Handover {
                next_seq: None,
                queue,
                is_closed: false,
            })),
            thread: Mutex::new(Some(thread)),
            progress,
            _instance: instance,
        })
    }
}

impl<R> JournalWriter<R> {
    /// Hands all records of one event over as one item and gives their `seq`, in their order. They
    /// are not durable yet. The call never waits for the writer: a full queue refuses the item.
    /// After any error nothing of the item was taken and no number is used. An item without a
    /// record needs no room.
    pub fn hand_over(&self, records: Vec<R>) -> Result<Range<u64>, JournalError> {
        self.hand_over_if(|_| true, records)
    }

    /// The same for one who has to look at what a replay has left out, before anything new follows.
    /// `replayed` is what they have seen, and with more replays than that it is refused.
    pub fn hand_over_since(
        &self,
        replayed: u64,
        records: Vec<R>,
    ) -> Result<Range<u64>, JournalError> {
        self.hand_over_if(|done| done == replayed, records)
    }

    fn hand_over_if(
        &self,
        is_seen: impl FnOnce(u64) -> bool,
        records: Vec<R>,
    ) -> Result<Range<u64>, JournalError> {
        let mut handover = locked(&self.handover);
        let open = self.open(&mut handover)?;
        // None can begin or end from here on.
        if !is_seen(self.replayed()) {
            return Err(JournalError::Replaying);
        }
        let first = open.next_seq.unwrap_or_else(|| self.durable_seq() + 1);
        let seqs = first..first + records.len() as u64;
        if !records.is_empty() {
            self.send(&open.queue, Handed::Item((first, records)))?;
        }
        open.next_seq = Some(seqs.end);
        Ok(seqs)
    }

    /// Stores these records in their order, all in one commit, however many they are, behind the
    /// last row that the journal really holds. A record whose `event_id` is there already is skipped
    /// with its projection changes, so it takes effect no second time.
    ///
    /// It is the only call that a failed writer takes, and after it that writer goes on. After a
    /// commit that hangs it comes behind that commit. No `seq` that was given out before and is not
    /// durable counts any more. Until the replay is done every hand-over is refused.
    ///
    /// The call never waits. `done` runs on the thread of the writer and never waits either. When
    /// the replay fails, nothing of it is stored, `done` is dropped without a call, and the error is
    /// told like that of every commit.
    pub fn replay(
        &self,
        records: Vec<R>,
        done: impl FnOnce(Replayed) + Send + 'static,
    ) -> Result<(), JournalError> {
        let mut handover = locked(&self.handover);
        // Nothing follows the last record of a planned stop, and a replay does not either.
        let Some(open) = handover.as_mut().filter(|it| !it.is_closed) else {
            return Err(self.progress.refusal());
        };
        if locked(&self.progress.state).replays {
            return Err(JournalError::Replaying);
        }
        // Before the thread can be done with it.
        self.progress.change(|state| state.replays = true);
        let done = Box::new(done);
        let sent = self.send(&open.queue, Handed::Replay(Replay { records, done }));
        if sent.is_err() {
            self.progress.change(|state| state.replays = false);
        } else {
            open.next_seq = None;
            self.progress.change(|state| state.has_given_up = false);
        }
        sent
    }

    fn send(&self, queue: &SyncSender<Handed<R>>, handed: Handed<R>) -> Result<(), JournalError> {
        queue.try_send(handed).map_err(|error| match error {
            TrySendError::Full(_) => JournalError::Full,
            TrySendError::Disconnected(_) => self.progress.refusal(),
        })
    }

    /// Hands the only record of an event over and gives its `seq`.
    pub fn append(&self, record: R) -> Result<u64, JournalError> {
        self.hand_over(vec![record]).map(|seqs| seqs.start)
    }

    /// The highest `seq` whose transaction has committed, 0 for an empty journal.
    pub fn durable_seq(&self) -> u64 {
        locked(&self.progress.state).durable_seq
    }

    /// How many replays are done. A `seq` that was given out before the last one and was not durable
    /// then can be that of another record now.
    pub fn replayed(&self) -> u64 {
        locked(&self.progress.state).replayed
    }

    /// Waits until the record with this `seq` is durable. An error says that it is not and that
    /// this writer will not commit it. After `Commit` a restart shows whether it is in the file.
    ///
    /// Ask before a replay: that one uses the numbers of the lost records again.
    pub fn wait_durable(&self, seq: u64) -> Result<(), JournalError> {
        self.progress.wait_for(|state| state.stored(seq))
    }

    /// The same, but it waits no longer than `at_most`. `None`: it is not known yet, because the
    /// commit is slow or hangs.
    pub fn wait_durable_for(
        &self,
        seq: u64,
        at_most: Duration,
    ) -> Option<Result<(), JournalError>> {
        let state = locked(&self.progress.state);
        let waits = |state: &mut State| state.stored(seq).is_none();
        let changed = &self.progress.changed;
        let waited = changed.wait_timeout_while(state, at_most, waits);
        let (state, _) = waited.unwrap_or_else(PoisonError::into_inner);
        state.stored(seq)
    }

    /// Refuses new records from now on when `seq` is the last record that was handed over: then no
    /// other will ever follow it. Otherwise nothing changes, and it gives the `seq` of the last one.
    /// It waits for nothing. What was handed over is still committed, and `shutdown` ends the
    /// thread as always.
    pub fn close_behind(&self, seq: u64) -> Result<Option<u64>, JournalError> {
        let mut handover = locked(&self.handover);
        let handover = self.open(&mut handover)?;
        let last = handover
            .next_seq
            .map_or_else(|| self.durable_seq(), |next| next - 1);
        // The queue stays, and with it the thread and its connection: the last connection to the
        // database that closes brings the write-ahead log into the file, and no reader can do that.
        handover.is_closed = last == seq;
        Ok((last != seq).then_some(last))
    }

    /// `Err` once no record is taken any more.
    fn open<'a>(
        &self,
        handover: &'a mut Option<Handover<R>>,
    ) -> Result<&'a mut Handover<R>, JournalError> {
        let open = handover.as_mut().filter(|it| !it.is_closed);
        let open = open.filter(|_| self.progress.is_running());
        open.ok_or_else(|| self.progress.refusal())
    }

    /// Refuses new records, commits those already handed over and ends the thread. The error is
    /// the one that ended the writer before.
    pub fn shutdown(&self) -> Result<(), JournalError> {
        // This closes the queue, and its lock is free again before the wait begins.
        let last = locked(&self.handover).take().map(|open| open.next_seq);
        if let Some(next_seq) = last {
            self.progress.change(|state| state.next_at_end = next_seq);
        }
        let mut thread = locked(&self.thread);
        if self.progress.ends_in_a_hang() {
            return Err(JournalError::Hangs);
        }
        if let Some(thread) = thread.take() {
            // A panic of the thread is in `end`.
            let _ = thread.join();
        }
        match self.progress.refusal() {
            JournalError::Stopped => Ok(()),
            error => Err(error),
        }
    }
}

impl<R> Drop for JournalWriter<R> {
    fn drop(&mut self) {
        if let Err(error) = self.shutdown() {
            tracing::error!("the journal writer had failed: {error}");
        }
    }
}

/// What the thread has reached, for every other thread to read.
struct Progress {
    state: Mutex<State>,
    changed: Condvar,
}

struct State {
    durable_seq: u64,
    /// `None` while the thread commits.
    end: Option<End>,
    /// A replay waits or runs.
    replays: bool,
    /// How many are done.
    replayed: u64,
    /// What was handed over does not come back in time (`hang`).
    has_given_up: bool,
    /// The `next_seq` that a shutdown has found.
    next_at_end: Option<u64>,
}

impl State {
    /// Whether the record with this `seq` is durable. `None` while that can still change.
    fn stored(&self, seq: u64) -> Option<Result<(), JournalError>> {
        if self.durable_seq >= seq {
            return Some(Ok(()));
        }
        self.over().map(Err)
    }
}

#[derive(Clone)]
enum End {
    Stopped,
    Failed(Arc<rusqlite::Error>),
    Panicked,
}

impl End {
    fn error(&self) -> JournalError {
        match self {
            Self::Stopped => JournalError::Stopped,
            Self::Failed(error) => JournalError::Commit(Arc::clone(error)),
            Self::Panicked => JournalError::Panicked,
        }
    }
}

impl Progress {
    fn new(durable_seq: u64) -> Self {
        let state = State {
            durable_seq,
            end: None,
            replays: false,
            replayed: 0,
            has_given_up: false,
            next_at_end: None,
        };
        Self {
            state: Mutex::new(state),
            changed: Condvar::new(),
        }
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        change(&mut locked(&self.state));
        self.changed.notify_all();
    }

    fn wait_for<T>(&self, ready: impl Fn(&State) -> Option<T>) -> T {
        let mut state = locked(&self.state);
        loop {
            if let Some(value) = ready(&state) {
                return value;
            }
            let changed = self.changed.wait(state);
            state = changed.unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn is_running(&self) -> bool {
        let state = locked(&self.state);
        state.over().is_none() && !state.replays
    }

    /// Why nothing more is taken. While the thread still commits and replays nothing, only a
    /// shutdown is a reason.
    fn refusal(&self) -> JournalError {
        let state = locked(&self.state);
        if state.replays && !state.has_given_up {
            return JournalError::Replaying;
        }
        state.over().unwrap_or(JournalError::Stopped)
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the thread stores for a record. The other calls tell what the thread does beside that: the
/// trading core hears the first two, and only the measurement of M0-52 the rest.
pub(crate) trait Project: Send + 'static {
    type Record: Send + 'static;

    /// Inserts one record and applies it to the projection tables, inside the transaction of its
    /// commit.
    fn store(&mut self, tx: &Transaction, seq: u64, record: &Self::Record) -> rusqlite::Result<()>;

    /// The `seq` that a record of a replay has in the journal already. The stand-ins of the
    /// measurement are never replayed.
    fn stored(&self, _tx: &Transaction, _record: &Self::Record) -> rusqlite::Result<Option<u64>> {
        Ok(None)
    }

    /// The records up to `seq` are durable, and those who wait for them were told.
    fn committed(&self, _seq: u64) {}

    /// The thread commits nothing more after this error, and those who wait were told. The last
    /// durable record is `durable_seq`.
    fn failed(&self, _durable_seq: u64, _error: JournalError) {}

    /// A checkpoint is due and starts now.
    fn checkpoint_starts(&self) {}

    /// It has ended without an error: `checkpointed` of the `frames` in the log are done.
    fn checkpoint_ends(&self, _frames: i64, _checkpointed: i64) {}

    /// No record waited after a commit, and the look for a due checkpoint is over.
    fn rests(&self) {}
}

/// Production: the row of the journal, then the projection.
impl<T: FnMut(&Transaction, &Record) -> rusqlite::Result<()> + Send + 'static> Project for T {
    type Record = Record;

    fn store(&mut self, tx: &Transaction, seq: u64, record: &Record) -> rusqlite::Result<()> {
        insert(tx, seq, record)?;
        self(tx, record)
    }

    fn stored(&self, tx: &Transaction, record: &Record) -> rusqlite::Result<Option<u64>> {
        seq_of(tx, record)
    }
}

/// Production with a trading core that hears the answers.
struct Telling<T>(T);

impl<T: Fn(Answer) + Send + 'static> Project for Telling<T> {
    type Record = Record;

    fn store(&mut self, tx: &Transaction, seq: u64, record: &Record) -> rusqlite::Result<()> {
        insert(tx, seq, record)?;
        project(tx, record)
    }

    fn stored(&self, tx: &Transaction, record: &Record) -> rusqlite::Result<Option<u64>> {
        seq_of(tx, record)
    }

    fn committed(&self, seq: u64) {
        self.0(Answer::Durable(seq));
    }

    fn failed(&self, durable_seq: u64, error: JournalError) {
        self.0(Answer::Failed { durable_seq, error });
    }
}

/// What the thread owns.
struct Writer<P> {
    db: Connection,
    project: P,
    threshold: u32,
    /// `COMMIT_RECORDS`, or less in a test.
    limit: usize,
    /// A replay runs.
    replays: bool,
    progress: Arc<Progress>,
}

impl<P: Project> Writer<P> {
    /// The body of the thread. The end is published in every case, so no caller waits for ever.
    fn work(mut self, receiver: &Receiver<Handed<P::Record>>) {
        // It lives here, so that no failed commit takes a replay with it that waits behind it.
        let mut replay = None;
        loop {
            let end = match catch_unwind(AssertUnwindSafe(|| self.run(receiver, &mut replay))) {
                Ok(Ok(())) => End::Stopped,
                Ok(Err(error)) => End::Failed(Arc::new(error)),
                Err(_) => End::Panicked,
            };
            // One that still waits behind the failure stays.
            let was_replay = mem::take(&mut self.replays);
            self.progress.change(|state| {
                state.end = Some(end.clone());
                state.replays &= !was_replay;
            });
            if matches!(end, End::Stopped) {
                return;
            }
            let durable_seq = locked(&self.progress.state).durable_seq;
            self.project.failed(durable_seq, end.error());
            // Every item that waited behind the failure is lost to this writer.
            replay = replay.or_else(|| {
                receiver.iter().find_map(|handed| match handed {
                    Handed::Replay(replay) => Some(replay),
                    Handed::Item(_) => None,
                })
            });
            if replay.is_none() {
                return;
            }
        }
    }

    /// Commits until the queue is closed and empty, or a commit fails. `replay` comes first, and one
    /// that is found behind an item waits there.
    fn run(
        &mut self,
        receiver: &Receiver<Handed<P::Record>>,
        replay: &mut Option<Replay<P::Record>>,
    ) -> rusqlite::Result<()> {
        let mut next = replay.take().map(Handed::Replay);
        next = next.or_else(|| receiver.recv().ok());
        while let Some(handed) = next {
            match handed {
                Handed::Item(first) => self.commit_waiting(first, receiver, replay)?,
                Handed::Replay(replay) => self.replay(replay)?,
            }
            next = replay.take().map(Handed::Replay);
            next = next.or_else(|| receiver.try_recv().ok());
            if next.is_none() {
                self.checkpoint_when_due();
                next = receiver.recv().ok();
            }
        }
        Ok(())
    }

    /// Commits this item and those that wait behind it, up to the limit or to a replay, which is a
    /// commit of its own.
    fn commit_waiting(
        &mut self,
        first: Item<P::Record>,
        receiver: &Receiver<Handed<P::Record>>,
        replay: &mut Option<Replay<P::Record>>,
    ) -> rusqlite::Result<()> {
        // Without the limit a steady stream of items could keep the transaction open. An item
        // leaves the queue only when it goes into this commit.
        let (limit, mut held) = (self.limit, first.1.len());
        let waiting = iter::from_fn(|| {
            if held >= limit {
                return None;
            }
            match receiver.try_recv().ok()? {
                Handed::Item(item) => {
                    held += item.1.len();
                    Some(item)
                }
                Handed::Replay(found) => {
                    *replay = Some(found);
                    None
                }
            }
        });
        self.commit(iter::once(first).chain(waiting))
    }

    /// One transaction for all of them, behind the last row that is really there: a commit can be
    /// stored although it returned an error, so `durable_seq` does not say it.
    fn replay(&mut self, Replay { records, done }: Replay<P::Record>) -> rusqlite::Result<()> {
        self.replays = true;
        let immediate = TransactionBehavior::Immediate;
        let tx = self.db.transaction_with_behavior(immediate)?;
        let mut last = last_seq(&tx)?;
        let mut seqs = Vec::with_capacity(records.len());
        for record in &records {
            // Inside this transaction, so a record that stands twice in the replay is found too.
            let seq = match self.project.stored(&tx, record)? {
                Some(seq) => seq,
                None => {
                    last += 1;
                    self.project.store(&tx, last, record)?;
                    last
                }
            };
            seqs.push(seq);
        }
        tx.commit()?;
        self.progress.change(|state| {
            *state = State {
                durable_seq: last,
                end: None,
                replays: false,
                replayed: state.replayed + 1,
                ..*state
            }
        });
        self.replays = false;
        done(Replayed { seqs });
        Ok(())
    }

    /// One transaction for all records of these items and their projection rows. An error rolls it
    /// back, so an item is never split.
    fn commit(&mut self, batch: impl Iterator<Item = Item<P::Record>>) -> rusqlite::Result<()> {
        // A reader can hold the write lock for a moment while it checks the index of the log. SQLite
        // waits for that lock only when the transaction asks for it first, before any read.
        let immediate = TransactionBehavior::Immediate;
        let tx = self.db.transaction_with_behavior(immediate)?;
        let mut last = None;
        for (first, records) in batch {
            for (seq, record) in (first..).zip(&records) {
                self.project.store(&tx, seq, record)?;
                last = Some(seq);
            }
        }
        tx.commit()?;
        if let Some(seq) = last {
            self.progress.change(|state| state.durable_seq = seq);
            self.project.committed(seq);
        }
        Ok(())
    }

    /// No commit depends on it, so an error is only logged. The next idle moment tries again.
    fn checkpoint_when_due(&self) {
        if let Err(error) = self.checkpoint() {
            tracing::warn!("the checkpoint failed: {error}");
        }
        self.project.rests();
    }

    fn checkpoint(&self) -> rusqlite::Result<()> {
        let (frames, checkpointed) = wal_checkpoint(&self.db, "NOOP")?;
        if frames - checkpointed <= i64::from(self.threshold) {
            return Ok(());
        }
        self.project.checkpoint_starts();
        // Does not wait for a reader. It moves what no reader still needs in the log.
        let (frames, checkpointed) = wal_checkpoint(&self.db, "PASSIVE")?;
        self.project.checkpoint_ends(frames, checkpointed);
        if checkpointed < frames {
            tracing::warn!(
                "the checkpoint is not complete: {checkpointed} of {frames} frames are done"
            );
        }
        Ok(())
    }
}

/// The frames in the write-ahead log and how many of them are checkpointed, after a checkpoint in
/// this mode. `NOOP` only counts.
pub(crate) fn wal_checkpoint(db: &Connection, mode: &str) -> rusqlite::Result<(i64, i64)> {
    let sql = format!("PRAGMA wal_checkpoint({mode})");
    db.query_row(&sql, [], |row| {
        // SQLite reports in a column, not as an error, that another connection blocked it.
        if row.get(0)? {
            let busy = ffi::Error::new(ffi::SQLITE_BUSY);
            return Err(rusqlite::Error::SqliteFailure(busy, None));
        }
        Ok((row.get(1)?, row.get(2)?))
    })
}

fn last_seq(db: &Connection) -> rusqlite::Result<u64> {
    let sql = "SELECT coalesce(max(seq), 0) FROM journal";
    db.query_row(sql, [], |row| row.get(0))
}

fn seq_of(tx: &Transaction, record: &Record) -> rusqlite::Result<Option<u64>> {
    let sql = "SELECT seq FROM journal WHERE event_id = ?1";
    tx.query_row(sql, [record.event_id.as_bytes()], |row| row.get(0))
        .optional()
}

pub(crate) fn next_stream_seq(tx: &Transaction, stream: &str) -> rusqlite::Result<u64> {
    let next = "SELECT coalesce(max(stream_seq), 0) + 1 FROM journal WHERE stream = ?1";
    tx.query_row(next, [stream], |row| row.get(0))
}

pub(crate) fn insert(tx: &Transaction, seq: u64, record: &Record) -> rusqlite::Result<()> {
    let stream = record.stream.full_text();
    let stream_seq = next_stream_seq(tx, &stream)?;
    let event_type = record.event.event_type();
    let payload = encoded(&record.event)?;
    Row {
        seq,
        event_id: record.event_id.as_bytes(),
        stream: &stream,
        stream_seq,
        event_type: event_type.number(),
        schema_version: event_type.schema_version(),
        ts_ns: record.ts_ns.0,
        mono_ns: record.mono_ns.0,
        causation_id: record.causation_id.as_ref().map(LinkedId::as_bytes),
        correlation_id: record.correlation_id.as_ref().map(LinkedId::as_bytes),
        idempotency_key: record.idempotency_key.as_bytes(),
        payload: &payload,
    }
    .insert(tx)
}

pub(crate) fn encoded(value: &impl Serialize) -> rusqlite::Result<Vec<u8>> {
    postcard::to_allocvec(value)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))
}

impl Row<'_> {
    /// Over the `postcard` bytes of the fields, so every field and its length count.
    pub(crate) fn crc32c(&self) -> rusqlite::Result<u32> {
        Ok(crc32c::crc32c(&encoded(self)?))
    }

    /// The record that was stored, the counterpart of the function `insert`. When a type gets a
    /// second schema version, each of the two is read in its own way here.
    pub(crate) fn record(&self) -> Result<Record, RecordError> {
        let kind = EventType::from_row(self.event_type, self.schema_version)?;
        let event = match (kind, self.schema_version) {
            // It ends before the sells that are too many, so it is read as one that names none.
            (EventType::ProtectionChanged, 1) => {
                let payload = with_a_time_that_can_lack(self.payload)?;
                decoded(kind, &[&payload[..], &[0]].concat())?
            }
            (EventType::ProtectionChanged, 2) => {
                decoded(kind, &with_a_time_that_can_lack(self.payload)?)?
            }
            // The one of a shield ends before the word that its excursion is whole, so it is not.
            // The one of an order ends before the word on the list, and the one of a change before
            // the way it goes, so nobody recorded that.
            (
                EventType::ShieldStateChanged
                | EventType::OrderCreated
                | EventType::OrderReplaceRequested,
                1,
            ) => decoded(kind, &[self.payload, &[0]].concat())?,
            _ => decoded(kind, self.payload)?,
        };
        let linked = |id: Option<&[u8; 16]>| id.map(|id| LinkedId::from_bytes(*id)).transpose();
        Ok(Record {
            event_id: EventId::from_bytes(*self.event_id)?,
            stream: self.stream.parse()?,
            ts_ns: TsNs(self.ts_ns),
            mono_ns: MonoNs(self.mono_ns),
            causation_id: linked(self.causation_id)?,
            correlation_id: linked(self.correlation_id)?,
            idempotency_key: IdempotencyKey::from_bytes(*self.idempotency_key),
            event,
        })
    }

    /// Never `INSERT OR REPLACE`: it would overwrite a row in spite of the triggers.
    pub(crate) fn insert(&self, tx: &Transaction) -> rusqlite::Result<()> {
        let values = params![
            self.seq,
            self.event_id,
            self.stream,
            self.stream_seq,
            self.event_type,
            self.schema_version,
            self.ts_ns,
            self.mono_ns,
            self.causation_id,
            self.correlation_id,
            self.idempotency_key,
            self.payload,
            self.crc32c()?,
        ];
        let sql =
            "INSERT INTO journal VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)";
        tx.execute(sql, values)?;
        Ok(())
    }
}

/// The fields of a row before its checksum, in the order of 10 §2. The order is permanent.
#[derive(Serialize)]
pub(crate) struct Row<'a> {
    pub seq: u64,
    pub event_id: &'a [u8; 16],
    pub stream: &'a str,
    pub stream_seq: u64,
    pub event_type: u16,
    pub schema_version: u16,
    pub ts_ns: i64,
    pub mono_ns: i64,
    pub causation_id: Option<&'a [u8; 16]>,
    pub correlation_id: Option<&'a [u8; 16]>,
    pub idempotency_key: &'a [u8; 32],
    pub payload: &'a [u8],
}

/// The whole journal in its order, for `checked_row`.
pub(crate) const STORED_ROWS: &str = "SELECT seq, event_id, stream, stream_seq, type, \
     schema_version, ts_ns, mono_ns, causation_id, correlation_id, idempotency_key, payload, \
     crc32c FROM journal ORDER BY seq";

/// Reads one of `STORED_ROWS` and hands it to `then`. `None` says that its checksum is wrong.
pub(crate) fn checked_row<T>(
    row: &rusqlite::Row,
    then: impl FnOnce(&Row) -> T,
) -> rusqlite::Result<Option<T>> {
    let (causation_id, correlation_id): (Option<_>, Option<_>) = (row.get(8)?, row.get(9)?);
    let stored = Row {
        seq: row.get(0)?,
        event_id: &row.get(1)?,
        stream: &row.get::<_, String>(2)?,
        stream_seq: row.get(3)?,
        event_type: row.get(4)?,
        schema_version: row.get(5)?,
        ts_ns: row.get(6)?,
        mono_ns: row.get(7)?,
        causation_id: causation_id.as_ref(),
        correlation_id: correlation_id.as_ref(),
        idempotency_key: &row.get(10)?,
        payload: &row.get::<_, Vec<u8>>(11)?,
    };
    let right = stored.crc32c()? == row.get::<_, u32>(12)?;
    Ok(right.then(|| then(&stored)))
}

/// A record of protection as version 3 writes it. Before that the time of the next slow try was
/// always there, so nothing said whether it is.
fn with_a_time_that_can_lack(payload: &[u8]) -> Result<Vec<u8>, postcard::Error> {
    const SLOW_RETRY: u8 = 7;
    let (_, state) = postcard::take_from_bytes::<AllocationId>(payload)?;
    let Some(after) = state.strip_prefix(&[SLOW_RETRY]) else {
        return Ok(payload.to_vec());
    };
    let (_, time) = postcard::take_from_bytes::<OrderId>(after)?;
    let before = payload.strip_suffix(time).unwrap_or(payload);
    Ok([before, &[1], time].concat())
}

/// Reads a whole payload. Bytes that are left over are an error.
pub(crate) fn decoded(kind: EventType, payload: &[u8]) -> Result<Event, RecordError> {
    let mut from = postcard::Deserializer::from_bytes(payload);
    let event = Event::read(kind, &mut from)?;
    match from.finalize()? {
        [] => Ok(event),
        rest => Err(RecordError::LeftOver(rest.len())),
    }
}

/// Why a stored row with a right checksum is not a record of this build.
#[derive(Debug, PartialEq)]
pub enum RecordError {
    /// The type, its schema version or the stream is not known.
    Event(EventError),
    Id(IdError),
    Payload(postcard::Error),
    /// The payload goes on for this many bytes after its event.
    LeftOver(usize),
}

impl From<EventError> for RecordError {
    fn from(error: EventError) -> Self {
        Self::Event(error)
    }
}

impl From<IdError> for RecordError {
    fn from(error: IdError) -> Self {
        Self::Id(error)
    }
}

impl From<postcard::Error> for RecordError {
    fn from(error: postcard::Error) -> Self {
        Self::Payload(error)
    }
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Event(error) => error.fmt(f),
            Self::Id(error) => error.fmt(f),
            Self::Payload(error) => write!(f, "the payload cannot be decoded: {error}"),
            Self::LeftOver(count) => write!(f, "the payload has {count} bytes left over"),
        }
    }
}

impl std::error::Error for RecordError {}

#[derive(Debug)]
pub enum JournalError {
    /// The lock of the data directory was not taken. No database was opened.
    Instance(InstanceError),
    Open(OpenError),
    /// The system did not start the thread.
    Thread(io::Error),
    /// A commit failed. The writer takes nothing more but a replay.
    Commit(Arc<rusqlite::Error>),
    /// The thread panicked. The writer takes nothing more but a replay.
    Panicked,
    /// A commit or a replay has not come back in time. The writer takes nothing more but a replay.
    Hangs,
    /// A replay waits or runs, and until it is done nothing else is taken.
    Replaying,
    /// The writer was shut down.
    Stopped,
    /// So many items wait that this one was not taken. The writer goes on.
    Full,
}

impl fmt::Display for JournalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Instance(error) => error.fmt(f),
            Self::Open(error) => error.fmt(f),
            Self::Thread(error) => write!(f, "cannot start the journal writer: {error}"),
            Self::Commit(error) => write!(f, "the journal commit failed: {error}"),
            Self::Panicked => f.write_str("the journal writer panicked"),
            Self::Hangs => f.write_str("the journal writer does not come back"),
            Self::Replaying => f.write_str("the journal writer has a replay to finish first"),
            Self::Stopped => f.write_str("the journal writer is stopped"),
            Self::Full => {
                f.write_str("the queue of the journal writer is full, and it took nothing of this")
            }
        }
    }
}

impl std::error::Error for JournalError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projection::testing::trading::created;
    use intellect_core::event::{
        ConfigCause, ConfigChange, ConfigVersionApplied, OrderCreated, OrderReplaceRequested,
        OwnerProfileChanged, Stream, WaitsFor,
    };
    use intellect_core::id::CommandId;
    use intellect_core::trading_types::ProtectionState;
    use proptest::collection::vec;
    use proptest::prelude::*;
    use rusqlite::types::Value;
    use std::fs;
    use std::path::Path;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{Sender, channel};
    use std::thread::ThreadId;
    use std::time::Duration;
    use tracing::field::{Field, Visit};
    use tracing::span::{Attributes, Id};

    /// A fresh data directory under the system's temporary folder, removed at the end of the test.
    struct Temp(DataDir);

    impl Temp {
        fn new(test: &str) -> Self {
            log();
            let name = format!("intellect-journal-{}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir(&dir).unwrap();
            Self(DataDir::open(Some(&dir)).unwrap())
        }

        /// A connection beside the writer's own.
        fn reader(&self) -> Connection {
            Connection::open(self.0.intellect_db()).unwrap()
        }

        /// The thread's part alone, to run it on the thread of the test.
        fn writer<P: Project>(&self, limit: usize, project: P) -> Writer<P> {
            Writer {
                db: write_connection(&self.0.intellect_db()).unwrap(),
                project,
                threshold: u32::MAX,
                limit,
                replays: false,
                progress: Arc::new(Progress::new(0)),
            }
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.0.path());
        }
    }

    /// Every log line with its thread. It is the default of the whole test program and is set
    /// before any writer exists, because `tracing` remembers for every line whether someone reads
    /// it.
    struct Log(Mutex<Vec<(ThreadId, String)>>);

    fn log() -> &'static Arc<Log> {
        static LOG: OnceLock<Arc<Log>> = OnceLock::new();
        LOG.get_or_init(|| {
            let log = Arc::new(Log(Mutex::new(Vec::new())));
            tracing::subscriber::set_global_default(Arc::clone(&log)).unwrap();
            log
        })
    }

    /// The lines of this thread since the last call.
    fn logged() -> Vec<String> {
        let mut lines = log().0.lock().unwrap();
        let own = |(thread, _): &mut (ThreadId, String)| *thread == thread::current().id();
        lines.extract_if(.., own).map(|(_, line)| line).collect()
    }

    struct Message(String);

    impl Visit for Message {
        fn record_debug(&mut self, _: &Field, value: &dyn fmt::Debug) {
            self.0 = format!("{} {value:?}", self.0);
        }
    }

    impl tracing::Subscriber for Log {
        fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
            true
        }
        fn new_span(&self, _: &Attributes<'_>) -> Id {
            Id::from_u64(1)
        }
        fn record(&self, _: &Id, _: &tracing::span::Record<'_>) {}
        fn record_follows_from(&self, _: &Id, _: &Id) {}
        fn event(&self, event: &tracing::Event<'_>) {
            let mut line = Message(event.metadata().level().to_string());
            event.record(&mut line);
            let mut lines = self.0.lock().unwrap();
            lines.push((thread::current().id(), line.0));
        }
        fn enter(&self, _: &Id) {}
        fn exit(&self, _: &Id) {}
    }

    fn uuid(n: u64) -> [u8; 16] {
        (0x019b_76da_a87b_7f5a_875c_0000_0000_0000 + u128::from(n)).to_be_bytes()
    }

    fn linked(n: u64) -> LinkedId {
        LinkedId::from(CommandId::from_bytes(uuid(n)).unwrap())
    }

    /// The record of configuration version `number`.
    fn record(number: u64) -> Record {
        Record {
            event_id: EventId::from_bytes(uuid(number)).unwrap(),
            stream: Stream::Config,
            ts_ns: TsNs(1_000),
            mono_ns: MonoNs(-5),
            causation_id: None,
            correlation_id: None,
            idempotency_key: IdempotencyKey::from_bytes([9; 32]),
            event: Event::ConfigVersionApplied(ConfigVersionApplied {
                number,
                body: r#"{"a":1}"#.to_owned(),
                cause: ConfigCause::OwnerEdit,
                changes: Vec::new(),
            }),
        }
    }

    fn number(record: &Record) -> u64 {
        let Event::ConfigVersionApplied(applied) = &record.event else {
            panic!("not a version: {record:?}");
        };
        applied.number
    }

    /// A projection that leaves one row for each record.
    fn mark(tx: &Transaction, record: &Record) -> rusqlite::Result<()> {
        let sql = "INSERT INTO config_versions VALUES (?1, 'h', '{}', 'c', 5)";
        tx.execute(sql, [number(record)]).map(|_| ())
    }

    fn rows(db: &Connection, sql: &str) -> Vec<Vec<Value>> {
        let mut query = db.prepare(sql).unwrap();
        let columns = query.column_count();
        let row = query.query_map([], |row| (0..columns).map(|i| row.get(i)).collect());
        row.unwrap().map(Result::unwrap).collect()
    }

    fn numbers(db: &Connection, sql: &str) -> Vec<i64> {
        let mut query = db.prepare(sql).unwrap();
        let numbers = query.query_map([], |row| row.get(0)).unwrap();
        numbers.map(Result::unwrap).collect()
    }

    const SEQS: &str = "SELECT seq FROM journal ORDER BY seq";
    const VERSIONS: &str = "SELECT version FROM config_versions ORDER BY version";

    /// Every row that is committed: the `seq` of the journal, the versions of the projection.
    fn committed(temp: &Temp) -> [Vec<i64>; 2] {
        [SEQS, VERSIONS].map(|sql| numbers(&temp.reader(), sql))
    }

    /// The records with these numbers as one item, `seq` equal to their number.
    fn item(numbers: Range<u64>) -> Item<Record> {
        (numbers.start, numbers.map(record).collect())
    }

    /// Runs the writer on items that all wait when it starts.
    fn run_items<P: Project<Record = Record>>(
        writer: &mut Writer<P>,
        items: &[Range<u64>],
    ) -> rusqlite::Result<()> {
        let (sender, receiver) = sync_channel(items.len());
        for numbers in items {
            sender.send(Handed::Item(item(numbers.clone()))).unwrap();
        }
        drop(sender);
        writer.run(&receiver, &mut None)
    }

    /// The same with items of one record.
    fn run<P: Project<Record = Record>>(
        writer: &mut Writer<P>,
        numbers: &[u64],
    ) -> rusqlite::Result<()> {
        let items: Vec<_> = numbers.iter().map(|number| *number..number + 1).collect();
        run_items(writer, &items)
    }

    fn durable<P>(writer: &Writer<P>) -> u64 {
        locked(&writer.progress.state).durable_seq
    }

    /// Frames in the write-ahead log, and how many of them are checkpointed.
    fn wal(db: &Connection) -> (i64, i64) {
        let sql = "PRAGMA wal_checkpoint(NOOP)";
        db.query_row(sql, [], |row| Ok((row.get(1)?, row.get(2)?)))
            .unwrap()
    }

    /// A writer whose projection reports each record and, at record `stop`, waits for a word:
    /// `true` lets the record through, `false` fails it. Dropping the sender fails it too.
    fn gated(
        temp: &Temp,
        capacity: usize,
        stop: u64,
    ) -> (JournalWriter, Receiver<u64>, Sender<bool>) {
        let (reached, at) = channel();
        let (word, wait) = channel();
        let gate = move |tx: &Transaction, record: &Record| {
            mark(tx, record)?;
            let _ = reached.send(number(record));
            if number(record) == stop && !wait.recv().unwrap_or(false) {
                return Err(rusqlite::Error::InvalidQuery);
            }
            Ok(())
        };
        let writer = JournalWriter::start_with(&temp.0, u32::MAX, capacity, gate).unwrap();
        (writer, at, word)
    }

    /// The next record that the projection reached. The limit only turns a hang into a failure.
    fn next(at: &Receiver<u64>) -> u64 {
        at.recv_timeout(Duration::from_secs(60)).unwrap()
    }

    const REFUSED: &str = "the journal commit failed: Query is not read-only";

    fn assert_error(result: Result<impl fmt::Debug, JournalError>, message: &str) {
        assert_eq!(result.unwrap_err().to_string(), message);
    }

    #[test]
    fn t_a_008_a_second_writer_cannot_be_created() {
        let temp = Temp::new("second");
        let first = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
        let refused = || {
            let second = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD);
            let error = second.err().unwrap();
            let running = JournalError::Instance(InstanceError::AlreadyRunning);
            assert_eq!(format!("{error:?}"), format!("{running:?}"));
            assert_eq!(error.to_string(), "already running");
        };
        refused();
        // Not even when the first has ended: the lock is held until the value is gone.
        first.shutdown().unwrap();
        refused();
        drop(first);
        drop(JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap());
    }

    #[test]
    fn seq_goes_on_without_a_gap_and_each_stream_counts_for_itself_also_after_a_restart() {
        let temp = Temp::new("restart");
        let sql = "INSERT INTO journal VALUES (1, x'01', 'mode', 4, 1, 1, 5, 6, NULL, NULL, \
                   x'03', x'04', 7)";
        let db = write_connection(&temp.0.intellect_db()).unwrap();
        assert_eq!(db.execute(sql, []).unwrap(), 1);
        drop(db);

        for (start, end) in [(1, 3), (3, 5)] {
            let writer = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
            assert_eq!(writer.durable_seq(), start);
            for seq in start + 1..=end {
                assert_eq!(writer.append(record(seq - 1)).unwrap(), seq);
            }
            writer.shutdown().unwrap();
            assert_eq!(writer.durable_seq(), end);
        }
        // The writer of production has the projection.
        assert_eq!(numbers(&temp.reader(), VERSIONS), [1, 2, 3, 4]);
        let sql = "SELECT format('%d %s %d', seq, stream, stream_seq) FROM journal ORDER BY seq";
        let found = rows(&temp.reader(), sql).concat();
        let expected = [
            "1 mode 4",
            "2 config 1",
            "3 config 2",
            "4 config 3",
            "5 config 4",
        ];
        assert_eq!(found, expected.map(|text| Value::Text(text.to_owned())));
    }

    #[test]
    fn the_journal_closes_behind_its_last_record_and_behind_no_other() {
        let temp = Temp::new("close-behind");
        let writer = JournalWriter::start_with(&temp.0, u32::MAX, 4, mark).unwrap();
        assert_eq!(writer.append(record(1)).unwrap(), 1);
        assert_eq!(writer.append(record(2)).unwrap(), 2);
        // The other one came between: the caller hears of it, and nothing has changed.
        assert_eq!(writer.close_behind(1).unwrap(), Some(2));
        assert_eq!(writer.append(record(3)).unwrap(), 3);
        assert_eq!(writer.close_behind(3).unwrap(), None);
        let stopped = "the journal writer is stopped";
        assert_error(writer.append(record(4)), stopped);
        assert_error(writer.hand_over(Vec::new()), stopped);
        assert_error(writer.close_behind(3), stopped);
        // What was handed over before is stored all the same.
        writer.shutdown().unwrap();
        assert_eq!(committed(&temp), [vec![1, 2, 3], vec![1, 2, 3]]);
    }

    /// A journal that has had its last record takes no replay, and one that replays is not closed.
    #[test]
    fn no_replay_follows_the_last_record_and_the_end_of_a_replay_can_be_the_last() {
        let temp = Temp::new("close-replay");
        let writer = JournalWriter::start_with(&temp.0, u32::MAX, 4, mark).unwrap();
        let (done, replayed) = channel();
        let done = move |it: Replayed| done.send(it.seqs().to_vec()).unwrap();
        writer.replay(vec![record(1), record(2)], done).unwrap();
        assert_eq!(replayed.recv().unwrap(), [1, 2]);
        while matches!(writer.close_behind(1), Err(JournalError::Replaying)) {}
        // Nobody was given a number since. The last record is that of the replay.
        assert_eq!(writer.close_behind(1).unwrap(), Some(2));
        assert_eq!(writer.close_behind(2).unwrap(), None);
        let stopped = "the journal writer is stopped";
        assert_error(writer.replay(vec![record(3)], |_| ()), stopped);
        writer.shutdown().unwrap();
        assert_eq!(committed(&temp), [vec![1, 2], vec![1, 2]]);
    }

    /// The disk hangs: whoever asks for the end is answered at once.
    #[test]
    fn closing_waits_for_no_commit() {
        let temp = Temp::new("close-hangs");
        let (writer, at, word) = gated(&temp, 4, 1);
        writer.append(record(1)).unwrap();
        assert_eq!(next(&at), 1);
        writer.append(record(2)).unwrap();
        assert_eq!(writer.close_behind(2).unwrap(), None);
        assert_eq!(writer.durable_seq(), 0);
        word.send(false).unwrap();
        assert_error(writer.shutdown(), REFUSED);
        assert_error(writer.close_behind(2), REFUSED);
        assert_eq!(committed(&temp).concat(), [0_i64; 0]);
    }

    #[test]
    fn items_of_several_threads_have_the_order_of_their_seq_and_durable_ones_can_be_read() {
        const THREADS: usize = 4;
        const EACH: u64 = 20;
        let temp = Temp::new("threads");
        // Each thread waits for its item, so there is always room.
        let writer = JournalWriter::start_with(&temp.0, 0, THREADS, mark).unwrap();
        let hand_over = |thread: u64| {
            let reader = temp.reader();
            let mut handed = Vec::new();
            for n in 0..EACH / 2 {
                let first = thread * EACH + 2 * n + 1;
                let seqs = writer
                    .hand_over(vec![record(first), record(first + 1)])
                    .unwrap();
                writer.wait_durable(seqs.end - 1).unwrap();
                let durable = writer.durable_seq();
                assert!(durable >= seqs.end - 1);
                let last = numbers(&reader, "SELECT max(seq) FROM journal");
                assert!(last[0] >= i64::try_from(durable).unwrap());
                assert_eq!(seqs.end - seqs.start, 2);
                handed.extend(seqs.zip([uuid(first), uuid(first + 1)]));
            }
            handed
        };
        let mut handed = thread::scope(|scope| {
            let hand_over = &hand_over;
            let threads: Vec<_> = (0..THREADS as u64)
                .map(|thread| scope.spawn(move || hand_over(thread)))
                .collect();
            let handed = threads.into_iter().map(|thread| thread.join().unwrap());
            handed.collect::<Vec<_>>().concat()
        });
        handed.sort_unstable();
        let seqs: Vec<u64> = handed.iter().map(|(seq, _)| *seq).collect();
        assert_eq!(seqs, (1..=THREADS as u64 * EACH).collect::<Vec<_>>());

        let reader = temp.reader();
        let sql = "SELECT seq, event_id FROM journal ORDER BY seq";
        let mut query = reader.prepare(sql).unwrap();
        let stored = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
        let stored: Vec<(u64, [u8; 16])> = stored.unwrap().map(Result::unwrap).collect();
        assert_eq!(stored, handed);
    }

    #[test]
    fn items_of_several_threads_reach_the_writer_in_the_order_of_their_seq() {
        const THREADS: u64 = 4;
        const EACH: u64 = 250;
        let temp = Temp::new("order");
        let (heard, at) = channel();
        let listener = Listener(Arc::new(Progress::new(0)), heard);
        let writer = JournalWriter::start_with(&temp.0, u32::MAX, CAPACITY, listener).unwrap();
        // Nobody waits here, so the calls meet each other as often as they can.
        thread::scope(|scope| {
            for thread in 0..THREADS {
                let numbers = thread * EACH + 1..=(thread + 1) * EACH;
                let mut items = numbers.map(|number| vec![number]);
                let writer = &writer;
                scope.spawn(move || items.all(|item| writer.hand_over(item).is_ok()));
            }
        });
        writer.shutdown().unwrap();
        let seq = |what: String| {
            let (seq, _) = what.strip_prefix("store ")?.split_once(',')?;
            seq.parse().ok()
        };
        let seqs: Vec<u64> = at.try_iter().filter_map(seq).collect();
        assert_eq!(seqs, (1..=THREADS * EACH).collect::<Vec<_>>());
    }

    #[test]
    fn a_row_holds_the_fields_of_its_record_and_the_literal_bytes_of_its_payload() {
        let temp = Temp::new("row");
        let mut first = record(5_000_000_000);
        first.causation_id = Some(linked(7));
        let Event::ConfigVersionApplied(applied) = &mut first.event else {
            panic!("not a version: {first:?}");
        };
        let line = |field: &str, old: &str, new: &str| ConfigChange {
            field: field.to_owned(),
            old: old.to_owned(),
            new: new.to_owned(),
            reason: None,
            waits_for: WaitsFor::Nothing,
            old_was_waiting: false,
        };
        applied.changes = vec![
            line("a", "1", "2"),
            ConfigChange {
                reason: Some("why".to_owned()),
                waits_for: WaitsFor::NextFlat,
                old_was_waiting: true,
                ..line("b", "3", "4")
            },
        ];
        let mut second = record(2);
        second.correlation_id = Some(linked(8));

        // No projection: these two do not follow each other as versions.
        let mut writer = temp.writer(1, |_: &Transaction, _: &Record| Ok(()));
        let batch = [(1, vec![first, second])];
        writer.commit(batch.into_iter()).unwrap();

        // Written by hand from the wire format of `postcard`. It stores no name: a changed order
        // of fields or variants, or another integer type, reads old records wrongly.
        let payload = [
            &b"\x80\xe4\x97\xd0\x12"[..],          // number: 5,000,000,000
            b"\x07{\"a\":1}",                      // body
            b"\x01",                               // cause: OwnerEdit
            b"\x02",                               // two change lines
            b"\x01a\x011\x012\x00\x00\x00", // no reason, waits for nothing, the old did not wait
            b"\x01b\x013\x014\x01\x03why\x01\x01", // a reason, NextFlat, the old value waited
        ]
        .concat();
        let expect = |seq: u64, event: u64, linked: [Option<[u8; 16]>; 2], payload: &[u8]| {
            let row = Row {
                seq,
                event_id: &uuid(event),
                stream: "config",
                stream_seq: seq,
                event_type: 1,
                schema_version: 1,
                ts_ns: 1_000,
                mono_ns: -5,
                causation_id: linked[0].as_ref(),
                correlation_id: linked[1].as_ref(),
                idempotency_key: &[9; 32],
                payload,
            };
            let integer = |n: u64| Value::Integer(n.try_into().unwrap());
            let id = |id: Option<[u8; 16]>| id.map_or(Value::Null, |id| Value::Blob(id.to_vec()));
            vec![
                integer(seq),
                id(Some(uuid(event))),
                Value::Text("config".to_owned()),
                integer(seq),
                integer(1),
                integer(1),
                integer(1_000),
                Value::Integer(-5),
                id(linked[0]),
                id(linked[1]),
                Value::Blob(vec![9; 32]),
                Value::Blob(payload.to_vec()),
                integer(row.crc32c().unwrap().into()),
            ]
        };
        let expected = [
            expect(1, 5_000_000_000, [Some(uuid(7)), None], &payload),
            expect(2, 2, [None, Some(uuid(8))], b"\x02\x07{\"a\":1}\x01\x00"),
        ];
        assert_eq!(rows(&writer.db, "SELECT * FROM journal"), expected);
    }

    #[test]
    fn every_field_of_a_row_is_stored_in_the_column_of_its_name() {
        let temp = Temp::new("columns");
        let mut db = write_connection(&temp.0.intellect_db()).unwrap();
        // No two columns have the same value.
        let row = Row {
            seq: 300,
            event_id: &uuid(1),
            stream: "config",
            stream_seq: 7,
            event_type: 2,
            schema_version: 3,
            ts_ns: 1_000,
            mono_ns: -5,
            causation_id: Some(&uuid(4)),
            correlation_id: Some(&uuid(5)),
            idempotency_key: &[9; 32],
            payload: &[10, 11],
        };
        let tx = db.transaction().unwrap();
        row.insert(&tx).unwrap();
        for (column, value) in [
            ("seq", Value::Integer(300)),
            ("event_id", Value::Blob(uuid(1).to_vec())),
            ("stream", Value::Text("config".to_owned())),
            ("stream_seq", Value::Integer(7)),
            ("type", Value::Integer(2)),
            ("schema_version", Value::Integer(3)),
            ("ts_ns", Value::Integer(1_000)),
            ("mono_ns", Value::Integer(-5)),
            ("causation_id", Value::Blob(uuid(4).to_vec())),
            ("correlation_id", Value::Blob(uuid(5).to_vec())),
            ("idempotency_key", Value::Blob(vec![9; 32])),
            ("payload", Value::Blob(vec![10, 11])),
            ("crc32c", Value::Integer(row.crc32c().unwrap().into())),
        ] {
            let stored = rows(&tx, &format!("SELECT {column} FROM journal"));
            assert_eq!(stored, [[value]], "{column}");
        }
    }

    #[test]
    fn the_checksum_covers_the_postcard_bytes_of_every_field_in_the_order_of_10() {
        let id = uuid(2);
        let row = |causation_id, correlation_id| {
            Row {
                seq: 300,
                event_id: &uuid(1),
                stream: "config",
                stream_seq: 7,
                event_type: 2,
                schema_version: 3,
                ts_ns: 1_000,
                mono_ns: -5,
                causation_id,
                correlation_id,
                idempotency_key: &[9; 32],
                payload: &[10, 11],
            }
            .crc32c()
            .unwrap()
        };
        // Computed outside this program, from the wire format of `postcard` and the polynomial.
        assert_eq!(row(Some(&id), None), 0xbcc3_eb99);
        assert_eq!(row(None, Some(&id)), 0xe956_343d);
    }

    /// ADR-0057: an order from before the word on the list does not say that the list was there, and
    /// a change from before its word does not say that it adds nothing.
    #[test]
    fn a_record_of_the_first_version_says_nothing_of_what_came_later() {
        let id = uuid(1);
        let read = |event_type, schema_version, payload: &[u8]| {
            let row = Row {
                seq: 1,
                event_id: &id,
                stream: "acct:sim:SIM1:paper",
                stream_seq: 1,
                event_type,
                schema_version,
                ts_ns: 1_000,
                mono_ns: -5,
                causation_id: None,
                correlation_id: None,
                idempotency_key: &[9; 32],
                payload,
            };
            row.record().map(|record| record.event)
        };
        let of = |without_list| {
            Event::OrderCreated(OrderCreated {
                without_list,
                ..created()
            })
        };
        for (known, word) in [
            (None, &b"\x00"[..]),
            (Some(false), b"\x01\x00"),
            (Some(true), b"\x01\x01"),
        ] {
            let today = encoded(&of(known)).unwrap();
            let first = today.strip_suffix(word).unwrap();
            assert_eq!(read(4, 2, &today), Ok(of(known)));
            assert_eq!(read(4, 1, first), Ok(of(None)));
            assert!(matches!(read(4, 2, first), Err(RecordError::Payload(_))));
        }
        let change = |adds_exposure| {
            Event::OrderReplaceRequested(OrderReplaceRequested {
                order_id: created().order_id,
                terms: created().terms,
                mark: None,
                reservation: created().reservation,
                adds_exposure,
            })
        };
        for (known, word) in [
            (None, &b"\x00"[..]),
            (Some(false), b"\x01\x00"),
            (Some(true), b"\x01\x01"),
        ] {
            let today = encoded(&change(known)).unwrap();
            let first = today.strip_suffix(word).unwrap();
            assert_eq!(read(16, 2, &today), Ok(change(known)));
            assert_eq!(read(16, 1, first), Ok(change(None)));
            assert!(matches!(read(16, 2, first), Err(RecordError::Payload(_))));
        }
    }

    /// 10 §2: a record of a shield from before the word that its excursion is whole does not say
    /// that it is.
    #[test]
    fn a_record_of_a_shield_of_the_first_version_has_an_excursion_that_may_lack_a_price() {
        let first = [
            &uuid(5)[..],                            // the trade
            b"\x06",                                 // EXITING
            b"\x01\x80\xd0\x86\x03\x01",             // the price it was judged at, a mark
            b"\x01\xe0\xcb\xfa\x03\x80\xd0\x86\x03", // the highest and the lowest price
            b"\x00",                                 // no adjustment
        ]
        .concat();
        let id = uuid(1);
        let read = |schema_version, payload: &[u8]| {
            let row = Row {
                seq: 1,
                event_id: &id,
                stream: "acct:sim:SIM1:paper",
                stream_seq: 1,
                event_type: 24,
                schema_version,
                ts_ns: 1_000,
                mono_ns: -5,
                causation_id: None,
                correlation_id: None,
                idempotency_key: &[9; 32],
                payload,
            };
            row.record().map(|record| record.event)
        };
        let Ok(Event::ShieldStateChanged(changed)) = read(1, &first) else {
            panic!("version 1 is not read");
        };
        assert_eq!(changed.state.to_string(), "EXITING");
        assert!(changed.excursion.is_some() && !changed.excursion_is_whole);
        // The same words of today end with it, and never without it.
        let second = [&first[..], b"\x00"].concat();
        assert_eq!(read(2, &second), Ok(Event::ShieldStateChanged(changed)));
        assert!(matches!(read(2, &first), Err(RecordError::Payload(_))));
        assert_eq!(read(1, &second), Err(RecordError::LeftOver(1)));
    }

    /// 10 §2: a record of protection from before the sells that are too many were named names none
    /// of them.
    #[test]
    fn a_record_of_protection_of_the_first_version_is_read_with_no_overlap() {
        let first = protected(b"\x03"); // COVERED
        let read = protection_in;
        let Ok(Event::ProtectionChanged(changed)) = read(1, &first) else {
            panic!("version 1 is not read");
        };
        assert_eq!(changed.state.to_string(), "COVERED");
        assert_eq!((changed.required_qty, changed.working_qty), (4, 3));
        assert_eq!(changed.overlap, None);
        // The same words of today end with the empty field, and never without it.
        let second = [&first[..], b"\x00"].concat();
        assert_eq!(read(2, &second), Ok(Event::ProtectionChanged(changed)));
        assert!(matches!(read(2, &first), Err(RecordError::Payload(_))));
        assert_eq!(read(1, &second), Err(RecordError::LeftOver(1)));
    }

    /// 10 §3: a record from before the time of the next slow try could lack keeps its time.
    #[test]
    fn a_record_of_a_slow_retry_of_an_earlier_version_keeps_its_time() {
        let state = |time: &[u8]| [b"\x07", &uuid(6)[..], time].concat();
        let time = b"\x80\xd0\xac\xf3\x0e";
        let retried = |next_try| ProtectionState::SlowRetry {
            after: OrderId::from_bytes(uuid(6)).unwrap(),
            next_try,
        };
        let read = |version, payload: &[u8]| match protection_in(version, payload) {
            Ok(Event::ProtectionChanged(changed)) => Ok(changed.state),
            other => Err(format!("{other:?}")),
        };
        let first = protected(&state(time));
        let second = [&first[..], b"\x00"].concat();
        let at = Some(TsNs(2_000_000_000));
        assert_eq!(read(1, &first), Ok(retried(at)));
        assert_eq!(read(2, &second), Ok(retried(at)));
        // Today a byte before it says whether it is there.
        let named = [
            &protected(&state(&[b"\x01", &time[..]].concat()))[..],
            b"\x00",
        ]
        .concat();
        assert_eq!(read(3, &named), Ok(retried(at)));
        let without = [&protected(&state(b"\x00"))[..], b"\x00"].concat();
        assert_eq!(read(3, &without), Ok(retried(None)));
        assert!(read(2, &named).is_err());
    }

    /// The payload of a record of protection in this state, up to the adjustments.
    fn protected(state: &[u8]) -> Vec<u8> {
        [
            &b"\x0esim:paper:SIM1\x00\x18SPXW:SPX:20261112:5900:C"[..], // the contract
            &uuid(5),                                                   // the trade
            state,
            b"\x04\x03\x02",     // what counts
            b"\x00\x00\x00\x00", // no target and no exit
            b"\x00",             // no adjustment
        ]
        .concat()
    }

    fn protection_in(schema_version: u16, payload: &[u8]) -> Result<Event, RecordError> {
        let row = Row {
            seq: 1,
            event_id: &uuid(1),
            stream: "acct:sim:SIM1:paper",
            stream_seq: 1,
            event_type: 23,
            schema_version,
            ts_ns: 1_000,
            mono_ns: -5,
            causation_id: None,
            correlation_id: None,
            idempotency_key: &[9; 32],
            payload,
        };
        row.record().map(|record| record.event)
    }

    #[test]
    fn a_stored_row_gives_its_record_back_and_never_one_that_was_not_written() {
        let temp = Temp::new("record");
        let mut writer = temp.writer(1, |_: &Transaction, _: &Record| Ok(()));
        let mut records = [record(1), record(2), record(3)];
        records[0].causation_id = Some(linked(7));
        records[1].correlation_id = Some(linked(8));
        records[1].stream = "acct:ibkr:DU1234567:paper".parse().unwrap();
        // Another type in another stream.
        records[2].stream = Stream::System;
        records[2].event = Event::OwnerProfileChanged(OwnerProfileChanged::Recovered);
        let batch = [(1, records.to_vec())];
        writer.commit(batch.into_iter()).unwrap();
        let mut query = writer.db.prepare(STORED_ROWS).unwrap();
        let stored = query.query_map([], |row| checked_row(row, |stored| stored.record()));
        let stored: Vec<_> = stored.unwrap().map(Result::unwrap).collect();
        assert_eq!(stored, records.map(|record| Some(Ok(record))));

        let (id, zero) = (uuid(1), [0; 16]);
        let row = Row {
            seq: 1,
            event_id: &id,
            stream: "config",
            stream_seq: 1,
            event_type: 1,
            schema_version: 1,
            ts_ns: 1_000,
            mono_ns: -5,
            causation_id: None,
            correlation_id: None,
            idempotency_key: &[9; 32],
            payload: b"\x01\x07{\"a\":1}\x01\x00",
        };
        assert_eq!(row.record(), Ok(record(1)));
        let refused = |row: Row, message: &str| {
            assert_eq!(row.record().unwrap_err().to_string(), message);
        };
        let event_type = 0;
        let message = "no event type has the number 0";
        refused(Row { event_type, ..row }, message);
        let schema_version = 2;
        let message = "ConfigVersionApplied has no schema version 2";
        let version = Row {
            schema_version,
            ..row
        };
        refused(version, message);
        let stream = "modes";
        refused(
            Row { stream, ..row },
            "the text is not a stream of the journal",
        );
        let not_an_id = "the identifier is not a version-7 UUID";
        let event_id = &zero;
        refused(Row { event_id, ..row }, not_an_id);
        let causation_id = Some(&zero);
        let causation = Row {
            causation_id,
            ..row
        };
        refused(causation, not_an_id);
        let correlation_id = Some(&zero);
        let correlation = Row {
            correlation_id,
            ..row
        };
        refused(correlation, not_an_id);
        let longer = Row {
            payload: b"\x01\x07{\"a\":1}\x01\x00\x00\x00",
            ..row
        };
        refused(longer, "the payload has 2 bytes left over");
        // The last byte is missing, and a cause that no build has.
        for payload in [&b"\x01\x07{\"a\":1}\x01"[..], b"\x01\x07{\"a\":1}\x09\x00"] {
            let error = Row { payload, ..row }.record().unwrap_err();
            assert!(matches!(error, RecordError::Payload(_)), "{error}");
            let start = "the payload cannot be decoded: ";
            assert!(error.to_string().len() > start.len());
            assert!(error.to_string().starts_with(start), "{error}");
        }
    }

    #[test]
    fn a_value_that_cannot_be_encoded_is_an_error() {
        struct Refuses;
        impl Serialize for Refuses {
            fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
                Err(serde::ser::Error::custom("refused"))
            }
        }
        let error = encoded(&Refuses).unwrap_err();
        assert!(matches!(error, rusqlite::Error::ToSqlConversionFailure(_)));
    }

    #[test]
    fn the_records_of_one_commit_and_their_projection_rows_are_stored_together_or_not_at_all() {
        let temp = Temp::new("together");
        let mut fail = true;
        let mut writer = temp.writer(9, move |tx: &Transaction, record: &Record| {
            mark(tx, record)?;
            if number(record) == 3 && std::mem::take(&mut fail) {
                return Err(rusqlite::Error::InvalidQuery);
            }
            Ok(())
        });
        let error = run(&mut writer, &[1, 2, 3, 4]).unwrap_err();
        assert!(matches!(error, rusqlite::Error::InvalidQuery), "{error}");
        assert_eq!(committed(&temp), [const { Vec::<i64>::new() }; 2]);
        assert_eq!(durable(&writer), 0);

        run(&mut writer, &[1, 2, 3, 4]).unwrap();
        assert_eq!(committed(&temp), [[1, 2, 3, 4]; 2]);
        assert_eq!(durable(&writer), 4);
    }

    #[test]
    fn a_commit_takes_every_item_that_waits_until_it_holds_its_limit() {
        let temp = Temp::new("batch");
        let (seen, at) = channel();
        let reader = temp.reader();
        let mut writer = temp.writer(4, move |tx: &Transaction, record: &Record| {
            // The projection finds the row of its record, which no other connection sees yet.
            let last = numbers(tx, "SELECT max(seq) FROM journal")[0];
            assert_eq!(u64::try_from(last).unwrap(), number(record));
            let durable = numbers(&reader, "SELECT count(*) FROM journal")[0];
            seen.send((number(record), durable)).unwrap();
            Ok(())
        });
        run_items(&mut writer, &[1..2, 2..4, 4..5, 5..7]).unwrap();
        // Three items have the four records of the limit, then the rest.
        let seen: Vec<_> = at.try_iter().collect();
        assert_eq!(seen, [(1, 0), (2, 0), (3, 0), (4, 0), (5, 4), (6, 4)]);
    }

    #[test]
    fn a_commit_waits_while_another_connection_holds_the_write_lock_for_a_moment() {
        static OTHER: Mutex<Option<Connection>> = Mutex::new(None);
        let temp = Temp::new("busy");
        let mut writer = temp.writer(1, project);
        let other = temp.reader();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        *OTHER.lock().unwrap() = Some(other);
        // SQLite asks this whether to try again. The lock goes with the other connection.
        let free = |_| OTHER.lock().unwrap().take().is_some();
        writer.db.busy_handler(Some(free)).unwrap();
        writer.commit([item(1..2)].into_iter()).unwrap();
        assert_eq!(numbers(&writer.db, SEQS), [1]);
    }

    #[test]
    fn durable_seq_does_not_move_when_only_the_last_step_of_the_commit_fails() {
        let temp = Temp::new("last-step");
        let mut writer = temp.writer(1, |tx: &Transaction, record: &Record| {
            if number(record) == 2 {
                // An audit line without its version. SQLite looks at it only at the COMMIT.
                tx.execute_batch(
                    "PRAGMA defer_foreign_keys = ON; \
                     INSERT INTO config_audit VALUES (8, 'a', '1', '2', 5, NULL, NULL, 0)",
                )?;
            }
            Ok(())
        });
        writer.commit([item(1..2)].into_iter()).unwrap();
        assert_eq!(durable(&writer), 1);
        let error = writer.commit([item(2..3)].into_iter()).unwrap_err();
        assert_eq!(error.to_string(), "FOREIGN KEY constraint failed");
        assert_eq!(durable(&writer), 1);
        assert_eq!(numbers(&temp.reader(), SEQS), [1]);
    }

    #[test]
    fn a_record_with_a_known_event_id_or_seq_is_an_error_and_the_old_row_stays() {
        let temp = Temp::new("known");
        let mut writer = temp.writer(1, project);
        writer.commit([item(1..2)].into_iter()).unwrap();
        assert_eq!(committed(&temp), [[1]; 2]);
        let before = rows(&writer.db, "SELECT * FROM journal");
        for (seq, number, column) in [(2, 1, "event_id"), (1, 2, "seq")] {
            let batch = [(seq, vec![record(number)])];
            let error = writer.commit(batch.into_iter()).unwrap_err();
            let message = format!("UNIQUE constraint failed: journal.{column}");
            assert_eq!(error.to_string(), message);
            assert_eq!(rows(&writer.db, "SELECT * FROM journal"), before);
            assert_eq!(numbers(&writer.db, VERSIONS), [1]);
            assert_eq!(durable(&writer), 1);
        }
    }

    /// The disk hangs, and then the commit fails or is done.
    #[test]
    fn a_wait_with_a_limit_ends_while_the_commit_hangs() {
        let short = Duration::from_millis(1);
        let long = Duration::from_secs(60);
        for is_done in [true, false] {
            let temp = Temp::new(&format!("limit-{is_done}"));
            let (writer, at, word) = gated(&temp, 4, 2);
            writer.append(record(1)).unwrap();
            writer.wait_durable_for(1, long).unwrap().unwrap();
            writer.append(record(2)).unwrap();
            assert_eq!([next(&at), next(&at)], [1, 2]);
            assert!(writer.wait_durable_for(2, short).is_none());
            // What is known already needs no time.
            writer.wait_durable_for(1, Duration::ZERO).unwrap().unwrap();
            word.send(is_done).unwrap();
            let end = writer.wait_durable_for(2, long).unwrap();
            if is_done {
                end.unwrap();
            } else {
                assert_error(end, REFUSED);
            }
        }
    }

    #[test]
    fn a_failed_commit_reaches_every_caller_and_nothing_is_committed_after_it() {
        let temp = Temp::new("failed");
        let (writer, at, word) = gated(&temp, 9, 2);
        assert_eq!(writer.append(record(1)).unwrap(), 1);
        writer.wait_durable(1).unwrap();
        assert_eq!(writer.append(record(2)).unwrap(), 2);
        assert_eq!([next(&at), next(&at)], [1, 2]);
        // The writer stands in the commit of 2, so 3 is handed over and waits.
        assert_eq!(writer.append(record(3)).unwrap(), 3);
        assert_eq!(writer.durable_seq(), 1);
        assert_eq!(committed(&temp), [[1]; 2]);
        word.send(false).unwrap();

        for seq in [2, 3] {
            assert_error(writer.wait_durable(seq), REFUSED);
        }
        assert_error(writer.append(record(4)), REFUSED);
        writer.wait_durable(1).unwrap();
        for _ in 0..2 {
            assert_error(writer.shutdown(), REFUSED);
        }
        assert_error(writer.append(record(4)), REFUSED);
        assert_eq!(writer.durable_seq(), 1);
        assert_eq!(committed(&temp), [[1]; 2]);

        // The directory stays locked until the failed writer is gone, and the drop logs the error.
        let second = JournalWriter::start(&temp.0, 0).err().unwrap();
        assert_eq!(second.to_string(), "already running");
        assert_eq!(logged(), [""; 0]);
        drop(writer);
        assert_eq!(
            logged(),
            [format!("ERROR the journal writer had failed: {REFUSED}")]
        );
        let writer = JournalWriter::start(&temp.0, 0).unwrap();
        assert_eq!(writer.append(record(2)).unwrap(), 2);
        writer.wait_durable(2).unwrap();
    }

    /// Hands a replay over and gives what hears of its end.
    fn replay(writer: &JournalWriter, numbers: Range<u64>) -> Receiver<Vec<u64>> {
        let (done, seqs) = channel();
        let done = move |replayed: Replayed| done.send(replayed.seqs).unwrap();
        writer.replay(numbers.map(record).collect(), done).unwrap();
        seqs
    }

    const REPLAYING: &str = "the journal writer has a replay to finish first";

    #[test]
    fn a_replay_waits_for_the_commit_that_hangs_and_nothing_passes_it() {
        for returns in [true, false] {
            let temp = Temp::new(&format!("replay-hangs-{returns}"));
            let (writer, at, word) = gated(&temp, 9, 1);
            writer.append(record(1)).unwrap();
            assert_eq!(next(&at), 1);
            // Both are kept in memory too, so the replay brings them again.
            writer.append(record(2)).unwrap();
            let calls = || {
                let seqs = replay(&writer, 1..4);
                let refused = [
                    writer.append(record(9)).unwrap_err(),
                    writer.replay(vec![], drop).unwrap_err(),
                ];
                (seqs, refused.map(|error| error.to_string()))
            };
            let (seqs, refused) = while_it_stands_still(calls, || word.send(returns).unwrap());
            assert_eq!(refused, [REPLAYING; 2]);
            if !returns {
                // The commit failed, and with it all that waited but the replay.
                word.send(true).unwrap();
            }
            let seqs = seqs.recv_timeout(Duration::from_secs(60)).unwrap();
            assert_eq!(seqs, [1, 2, 3], "{returns}");
            assert_eq!(writer.append(record(4)).unwrap(), 4);
            writer.shutdown().unwrap();
            assert_eq!(committed(&temp), [[1, 2, 3, 4]; 2]);
        }
    }

    /// The commit takes what waits, finds the replay behind it, and fails at its last step.
    #[test]
    fn a_replay_outlives_the_commit_that_fails_before_it() {
        let temp = Temp::new("replay-outlives");
        let (reached, at) = channel();
        let (word, wait) = channel::<()>();
        let mut is_first = true;
        let project = move |tx: &Transaction, record: &Record| {
            if std::mem::take(&mut is_first) {
                reached.send(1).unwrap();
                let _ = wait.recv();
                // An audit line without its version. SQLite looks at it only at the COMMIT.
                tx.execute_batch(
                    "PRAGMA defer_foreign_keys = ON; \
                     INSERT INTO config_audit VALUES (8, 'a', '1', '2', 5, NULL, NULL, 0)",
                )?;
            }
            mark(tx, record)
        };
        let writer = JournalWriter::start_with(&temp.0, 0, 9, project).unwrap();
        writer.append(record(1)).unwrap();
        assert_eq!(next(&at), 1);
        let seqs = replay(&writer, 1..3);
        drop(word);
        assert_eq!(seqs.recv_timeout(Duration::from_secs(60)).unwrap(), [1, 2]);
        assert_eq!(writer.append(record(3)).unwrap(), 3);
        writer.shutdown().unwrap();
        assert_eq!(committed(&temp), [[1, 2, 3]; 2]);
    }

    /// A commit can return an error and be stored all the same (ADR-0040).
    #[test]
    fn a_replay_goes_behind_the_last_row_that_is_really_there() {
        let temp = Temp::new("replay-stored");
        let (writer, at, word) = gated(&temp, 9, 1);
        writer.append(record(1)).unwrap();
        assert_eq!(next(&at), 1);
        word.send(false).unwrap();
        assert_error(writer.wait_durable(1), REFUSED);
        let mut other = temp.reader();
        let tx = other.transaction().unwrap();
        insert(&tx, 1, &record(1)).unwrap();
        mark(&tx, &record(1)).unwrap();
        tx.commit().unwrap();

        assert_eq!((writer.durable_seq(), writer.replayed()), (0, 0));
        let seqs = replay(&writer, 1..3).recv().unwrap();
        assert_eq!(seqs, [1, 2]);
        assert_eq!((writer.durable_seq(), writer.replayed()), (2, 1));
        // Who has not seen the replay yet hands nothing over.
        let late = writer.hand_over_since(0, vec![record(3)]);
        assert_eq!(late.unwrap_err().to_string(), REPLAYING);
        assert_eq!(writer.hand_over_since(1, vec![]).unwrap(), 3..3);
        writer.shutdown().unwrap();
        assert_eq!(committed(&temp), [[1, 2]; 2]);
    }

    #[test]
    fn a_replay_is_one_commit_however_long_it_is() {
        let temp = Temp::new("replay-long");
        let (seen, durable) = channel();
        let reader = Mutex::new(None);
        let gate = move |tx: &Transaction, record: &Record| {
            mark(tx, record)?;
            let mut reader = reader.lock().unwrap();
            let path = tx.path().unwrap();
            let reader = reader.get_or_insert_with(|| Connection::open(path).unwrap());
            if number(record) == 1_500 {
                seen.send(numbers(reader, SEQS)).unwrap();
            }
            Ok(())
        };
        let writer = JournalWriter::start_with(&temp.0, u32::MAX, 9, gate).unwrap();
        let seqs = replay(&writer, 1..1_501).recv().unwrap();
        assert_eq!(seqs, (1..1_501).collect::<Vec<_>>());
        // At its last record none of them could be read.
        assert_eq!(durable.recv().unwrap(), [0; 0]);
        writer.shutdown().unwrap();
        assert_eq!(committed(&temp)[1].len(), 1_500);
    }

    #[test]
    fn a_writer_whose_projection_panicked_takes_a_replay() {
        let temp = Temp::new("replay-panic");
        let mut panics = true;
        let writer =
            JournalWriter::start_with(&temp.0, 0, 9, move |tx: &Transaction, record: &_| {
                if std::mem::take(&mut panics) {
                    panic!("a projection panics in this test");
                }
                mark(tx, record)
            })
            .unwrap();
        writer.append(record(1)).unwrap();
        assert_error(writer.wait_durable(1), "the journal writer panicked");
        assert_eq!(replay(&writer, 1..2).recv().unwrap(), [1]);
        writer.wait_durable(1).unwrap();
        writer.shutdown().unwrap();
        assert_eq!(committed(&temp), [[1]; 2]);
    }

    /// The text of the error leaves it out. The test is here because the log is.
    #[test]
    fn the_log_says_what_the_check_of_a_start_found() {
        let temp = Temp::new("check-found");
        let writer = JournalWriter::start(&temp.0, 0).unwrap();
        writer.append(record(1)).unwrap();
        writer.shutdown().unwrap();
        let sql = "PRAGMA writable_schema = ON; UPDATE sqlite_schema \
                   SET sql = replace(sql, '(idempotency_key)', '(event_id)') \
                   WHERE name = 'journal_idempotency'";
        temp.reader().execute_batch(sql).unwrap();
        logged();
        crate::boot::check(&temp.0).unwrap_err();
        let line = format!(
            "ERROR \"{}\" is damaged: row 1 missing from index journal_idempotency",
            temp.0.intellect_db().display()
        );
        assert_eq!(logged(), [line]);
    }

    /// Makes the call while the writer stands still, and only after that lets the writer go on with
    /// `free`. The limit turns a call that waits for the writer into a failure.
    fn while_it_stands_still<T: Send>(call: impl FnOnce() -> T + Send, free: impl FnOnce()) -> T {
        let (done, returned) = channel();
        let returned = thread::scope(|scope| {
            scope.spawn(move || done.send(call()));
            let returned = returned.recv_timeout(Duration::from_secs(10));
            free();
            returned
        });
        returned.expect("the call waited for the writer")
    }

    const FULL: &str = "the queue of the journal writer is full, and it took nothing of this";
    const STOPPED: &str = "the journal writer is stopped";

    #[test]
    fn a_full_queue_refuses_at_once_and_a_refused_item_takes_no_number() {
        let temp = Temp::new("full");
        let (writer, at, word) = gated(&temp, 1, 1);
        assert_eq!(writer.append(record(1)).unwrap(), 1);
        assert_eq!(next(&at), 1);
        // The writer stands in the commit of 1, and this item has the only place.
        let seqs = writer.hand_over(vec![record(2), record(3)]).unwrap();
        assert_eq!(seqs, 2..4);
        let refused = || {
            let item = writer.hand_over(vec![record(4), record(5)]);
            [item.err(), writer.append(record(4)).err()]
        };
        let refused = while_it_stands_still(refused, || word.send(true).unwrap());
        for error in refused.map(Option::unwrap) {
            assert!(matches!(error, JournalError::Full), "{error:?}");
            assert_eq!(error.to_string(), FULL);
        }

        // There is room again, and nothing of the refused items is there.
        writer.wait_durable(3).unwrap();
        let seqs = writer.hand_over(vec![record(4), record(5)]).unwrap();
        assert_eq!(seqs, 4..6);
        writer.shutdown().unwrap();
        assert_eq!(committed(&temp), [[1, 2, 3, 4, 5]; 2]);
    }

    #[test]
    fn a_shutdown_that_waits_for_the_writer_makes_no_caller_wait() {
        let temp = Temp::new("full-shutdown");
        let (writer, at, word) = gated(&temp, 1, 1);
        assert_eq!(writer.append(record(1)).unwrap(), 1);
        assert_eq!(next(&at), 1);
        assert_eq!(writer.append(record(2)).unwrap(), 2);
        thread::scope(|scope| {
            let shutdown = scope.spawn(|| writer.shutdown());
            let refused = || {
                while locked(&writer.handover).is_some() {
                    thread::yield_now();
                }
                (writer.append(record(3)), writer.durable_seq())
            };
            let free = || word.send(true).unwrap();
            let (refused, durable) = while_it_stands_still(refused, free);
            assert_error(refused, STOPPED);
            assert_eq!(durable, 0);
            shutdown.join().unwrap().unwrap();
        });
        assert_eq!(committed(&temp), [[1, 2]; 2]);
    }

    #[test]
    fn a_caller_that_waits_for_its_record_makes_no_other_caller_wait() {
        let temp = Temp::new("waits");
        let (writer, at, word) = gated(&temp, 1, 1);
        assert_eq!(writer.append(record(1)).unwrap(), 1);
        assert_eq!(next(&at), 1);
        let (begins, begun) = channel();
        thread::scope(|scope| {
            let waits = scope.spawn(|| {
                begins.send(()).unwrap();
                writer.wait_durable(1)
            });
            begun.recv().unwrap();
            // Nothing shows that it waits already. Too short a pause hides a fault and makes none.
            thread::sleep(Duration::from_millis(200));
            let calls = || (writer.append(record(2)).unwrap(), writer.durable_seq());
            let free = || word.send(true).unwrap();
            assert_eq!(while_it_stands_still(calls, free), (2, 0));
            waits.join().unwrap().unwrap();
        });
        writer.shutdown().unwrap();
        assert_eq!(committed(&temp), [[1, 2]; 2]);
    }

    #[test]
    fn an_item_without_a_record_takes_no_number_and_no_place() {
        let temp = Temp::new("empty");
        let (writer, at, word) = gated(&temp, 1, 1);
        assert_eq!(writer.append(record(1)).unwrap(), 1);
        assert_eq!(next(&at), 1);
        assert_eq!(writer.hand_over(Vec::new()).unwrap(), 2..2);
        assert_eq!(writer.append(record(2)).unwrap(), 2);
        // The queue is full now.
        assert_eq!(writer.hand_over(Vec::new()).unwrap(), 3..3);
        word.send(true).unwrap();
        writer.shutdown().unwrap();
        assert_eq!(committed(&temp), [[1, 2]; 2]);
        assert_error(writer.hand_over(Vec::new()), STOPPED);
    }

    #[test]
    fn a_queue_that_nobody_reads_any_more_refuses() {
        let temp = Temp::new("unread");
        let (queue, _) = sync_channel(1);
        let writer = JournalWriter {
            handover: Mutex::new(Some(Handover {
                next_seq: None,
                queue,
                is_closed: false,
            })),
            thread: Mutex::new(None),
            progress: Arc::new(Progress::new(0)),
            _instance: Arc::new(InstanceLock::take(&temp.0).unwrap()),
        };
        let refused = writer.append(record(1));
        // The drop waits for it.
        writer
            .progress
            .change(|state| state.end = Some(End::Stopped));
        assert_error(refused, STOPPED);
    }

    /// The writer of production with everything it tells. After each answer it stands still until a
    /// word comes or the sender of the words is dropped.
    fn telling(temp: &Temp) -> (JournalWriter, Receiver<Answer>, Sender<()>) {
        let ((tell, told), (word, wait)) = (channel(), channel());
        let tell = move |answer| {
            tell.send(answer).unwrap();
            let _ = wait.recv();
        };
        let writer = JournalWriter::start_telling(&temp.0, CHECKPOINT_THRESHOLD, tell).unwrap();
        (writer, told, word)
    }

    fn answer(told: &Receiver<Answer>) -> Answer {
        told.recv_timeout(Duration::from_secs(60)).unwrap()
    }

    #[test]
    fn the_core_is_told_what_is_durable_and_once_what_failed() {
        let temp = Temp::new("answers");
        let (writer, told, word) = telling(&temp);
        for numbers in [1..4, 4..5] {
            let last = numbers.end - 1;
            let seqs = writer.hand_over(numbers.clone().map(record).collect());
            assert_eq!(seqs.unwrap(), numbers);
            let answer = answer(&told);
            assert!(
                matches!(answer, Answer::Durable(seq) if seq == last),
                "{answer:?}"
            );
            // Whoever is told finds it so.
            assert_eq!(writer.durable_seq(), last);
            let stored = committed(&temp).map(|numbers| numbers.len() as u64);
            assert_eq!(stored, [last; 2]);
            word.send(()).unwrap();
        }

        // The second record of the item is there already, so the first one is not stored either.
        let seqs = writer.hand_over(vec![record(5), record(1)]).unwrap();
        assert_eq!(seqs, 5..7);
        let cause = "the journal commit failed: UNIQUE constraint failed: journal.event_id";
        let Answer::Failed { durable_seq, error } = answer(&told) else {
            panic!("it is durable");
        };
        assert_eq!((durable_seq, error.to_string().as_str()), (4, cause));
        // Whoever is told is refused.
        assert_error(writer.append(record(5)), cause);
        word.send(()).unwrap();
        assert_error(writer.shutdown(), cause);
        drop(writer);
        assert_eq!(told.iter().count(), 0);
        assert_eq!(committed(&temp), [[1, 2, 3, 4]; 2]);
        assert_eq!(logged().len(), 1);
    }

    #[test]
    fn a_shutdown_is_no_failure_and_a_panic_is_one() {
        let temp = Temp::new("answers-end");
        let (writer, told, _) = telling(&temp);
        writer.append(record(1)).unwrap();
        drop(writer);
        let answers: Vec<_> = told.iter().collect();
        assert!(matches!(answers[..], [Answer::Durable(1)]), "{answers:?}");

        let (tell, told) = channel();
        let tell = move |answer| match answer {
            Answer::Durable(_) => panic!("a listener panics in this test"),
            Answer::Failed { durable_seq, error } => {
                tell.send((durable_seq, error.to_string())).unwrap();
            }
        };
        let writer = JournalWriter::start_telling(&temp.0, CHECKPOINT_THRESHOLD, tell).unwrap();
        writer.append(record(2)).unwrap();
        let panicked = "the journal writer panicked";
        assert_error(writer.wait_durable(3), panicked);
        assert_error(writer.shutdown(), panicked);
        drop(writer);
        let answers: Vec<_> = told.iter().collect();
        assert_eq!(answers, [(2, panicked.to_owned())]);
        assert_eq!(logged().len(), 1);
    }

    #[test]
    fn a_listener_that_stands_still_makes_no_caller_wait() {
        let temp = Temp::new("answers-stand");
        let (writer, told, word) = telling(&temp);
        writer.append(record(1)).unwrap();
        answer(&told);
        let calls = || {
            writer.wait_durable(1).unwrap();
            (writer.append(record(2)).unwrap(), writer.durable_seq())
        };
        assert_eq!(while_it_stands_still(calls, || drop(word)), (2, 1));
        writer.shutdown().unwrap();
        assert_eq!(committed(&temp), [[1, 2]; 2]);
    }

    /// A record that fills more than two pages.
    fn long(number: u64) -> Record {
        let mut long = record(number);
        let Event::ConfigVersionApplied(applied) = &mut long.event else {
            panic!("not a version: {long:?}");
        };
        applied.body = format!("{{\"a\":\"{}\"}}", "x".repeat(9_000));
        long
    }

    #[test]
    fn a_disk_that_is_full_leaves_nothing_of_the_item() {
        let temp = Temp::new("disk-full");
        let stored = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&stored);
        let mut writer = temp.writer(9, move |tx: &Transaction, record: &Record| {
            seen.lock().unwrap().push(number(record));
            mark(tx, record)
        });
        run(&mut writer, &[1, 2]).unwrap();
        // SQLite's own limit gives the error of a full disk.
        let pages = numbers(&writer.db, "PRAGMA page_count")[0] + 7;
        assert_eq!(
            numbers(&writer.db, &format!("PRAGMA max_page_count = {pages}")),
            [pages]
        );
        let error = writer
            .commit([(3, (3..9).map(long).collect())].into_iter())
            .unwrap_err();
        assert_eq!(
            error.sqlite_error_code(),
            Some(rusqlite::ErrorCode::DiskFull),
            "{error}"
        );
        // It failed inside the item, not at its first record.
        let stored = stored.lock().unwrap();
        assert!(stored.len() > 3 && stored.len() < 8, "{stored:?}");
        assert_eq!(durable(&writer), 2);
        assert_eq!(committed(&temp), [[1, 2]; 2]);
    }

    #[test]
    fn a_process_that_dies_between_two_rows_leaves_nothing_of_the_item() {
        let temp = Temp::new("dies");
        let left = Temp::new("dies-left");
        let [from, to] = [&temp, &left].map(|temp| temp.0.intellect_db());
        let log = |path: &Path| path.with_file_name("intellect.db-wal");
        let sizes = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&sizes);
        let copied = to.clone();
        let mut writer = temp.writer(9, move |tx: &Transaction, record: &Record| {
            mark(tx, record)?;
            let mut seen = seen.lock().unwrap();
            seen.push(fs::metadata(log(&from)).unwrap().len());
            if number(record) == 7 {
                // What the system has of the files is what a process that is killed here leaves.
                fs::copy(&from, &copied).unwrap();
                fs::copy(log(&from), log(&copied)).unwrap();
            }
            Ok(())
        });
        // With a cache of one page the rows go to the log before their commit.
        writer.db.pragma_update(None, "cache_size", 1).unwrap();
        run(&mut writer, &[1, 2]).unwrap();
        let item = (3, (3..9).map(long).collect());
        writer.commit([item].into_iter()).unwrap();
        let sizes = sizes.lock().unwrap();
        assert!(
            sizes[2] < sizes[6],
            "no row was in the log before its commit: {sizes:?}"
        );
        assert_eq!(committed(&temp)[0], (1..9).collect::<Vec<_>>());
        assert_eq!(committed(&left), [[1, 2]; 2]);
    }

    /// Stores each record and writes down up to which one another connection sees the journal then.
    /// With every record that it stores, one more item arrives.
    struct Watch {
        reader: Connection,
        seen: Arc<Mutex<Vec<u64>>>,
        fails_at: u64,
        later: std::vec::IntoIter<Range<u64>>,
        queue: Option<SyncSender<Handed<Record>>>,
    }

    impl Watch {
        fn next_arrives(&mut self) {
            if let (Some(queue), Some(numbers)) = (&self.queue, self.later.next()) {
                queue.send(Handed::Item(item(numbers))).unwrap();
            } else {
                // The end of the items is the end of the queue.
                self.queue = None;
            }
        }
    }

    impl Project for Watch {
        type Record = Record;

        fn store(&mut self, tx: &Transaction, seq: u64, record: &Record) -> rusqlite::Result<()> {
            assert_eq!(seq, number(record));
            self.next_arrives();
            let sql = "SELECT coalesce(max(seq), 0) FROM journal";
            let last = numbers(&self.reader, sql)[0];
            self.seen.lock().unwrap().push(u64::try_from(last).unwrap());
            insert(tx, seq, record)?;
            mark(tx, record)?;
            if seq == self.fails_at {
                return Err(rusqlite::Error::InvalidQuery);
            }
            Ok(())
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(200))]

        /// Whatever waits at the start and arrives later, whatever a commit may take, and wherever
        /// it fails: another connection never sees a part of an item, and no commit takes an item
        /// more once it holds its limit.
        #[test]
        fn no_item_lies_in_two_commits(
            sizes in vec(1..=6_u64, 1..=12),
            waiting in 1..=12_usize,
            limit in 0..=15_usize,
            fails_at in 1..=60_u64,
        ) {
            let temp = Temp::new("items");
            let mut first = 1;
            let items: Vec<_> = sizes
                .iter()
                .map(|size| {
                    let numbers = first..first + size;
                    first = numbers.end;
                    numbers
                })
                .collect();
            let last = first - 1;
            let whole = |seq: u64| seq == 0 || items.iter().any(|item| item.end == seq + 1);

            let (queue, receiver) = sync_channel(items.len());
            let seen = Arc::new(Mutex::new(Vec::new()));
            drop(write_connection(&temp.0.intellect_db()).unwrap());
            let mut watch = Watch {
                reader: temp.reader(),
                seen: Arc::clone(&seen),
                fails_at,
                later: items.clone().into_iter(),
                queue: Some(queue),
            };
            (0..waiting).for_each(|_| watch.next_arrives());
            let mut writer = temp.writer(limit, watch);
            // A cut of the power is not tried here, and this saves the time of the syncs.
            writer.db.pragma_update(None, "synchronous", "OFF").unwrap();
            let result = writer.run(&receiver, &mut None);

            prop_assert_eq!(result.is_err(), fails_at <= last);
            let seen = seen.lock().unwrap();
            prop_assert!(seen.iter().all(|seq| whole(*seq)), "{:?} of {:?}", seen, items);
            // What was seen at the first record of an item is the end of the commit before.
            let firsts = items.iter().map(|item| item.start - 1);
            for (before, seen) in firsts.filter_map(|n| Some((n, seen.get(n as usize)?))) {
                let held = before - seen;
                prop_assert!(held == 0 || held < limit as u64, "{} in {:?}", held, items);
            }
            let durable = durable(&writer);
            prop_assert!(whole(durable), "{} of {:?}", durable, items);
            prop_assert!(durable < fails_at);
            prop_assert!(fails_at <= last || durable == last);
            let stored: Vec<_> = (1..=i64::try_from(durable).unwrap()).collect();
            prop_assert_eq!(committed(&temp), [stored.clone(), stored]);
        }
    }

    /// The last `seq` of each commit, when items of these sizes wait.
    fn commits_of(sizes: &[u64]) -> Vec<u64> {
        let temp = Temp::new("limit");
        let progress = Arc::new(Progress::new(0));
        let (heard, at) = channel();
        let writer = temp.writer(COMMIT_RECORDS, Listener(Arc::clone(&progress), heard));
        let mut writer = Writer { progress, ..writer };
        let (queue, receiver) = sync_channel(sizes.len());
        let mut first = 1;
        for size in sizes {
            let numbers = first..first + size;
            let item = (first, numbers.collect());
            queue.send(Handed::Item(item)).unwrap();
            first += size;
        }
        drop(queue);
        writer.run(&receiver, &mut None).unwrap();
        let end = |what: String| {
            let (end, _) = what.strip_prefix("committed ")?.split_once(',')?;
            end.parse().ok()
        };
        at.try_iter().filter_map(end).collect()
    }

    #[test]
    fn a_commit_that_holds_1024_records_takes_no_further_item() {
        // One record is missing, so the next item still goes in, whole.
        assert_eq!(commits_of(&[1023, 5, 1]), [1028, 1029]);
        assert_eq!(commits_of(&[1000, 23, 1, 1]), [1024, 1025]);
        assert_eq!(commits_of(&[1024, 1]), [1024, 1025]);
        // An item larger than the limit is one commit all the same.
        assert_eq!(commits_of(&[1500, 1, 1]), [1500, 1502]);
        assert_eq!(commits_of(&[1, 1500, 1]), [1501, 1502]);
    }

    #[test]
    fn a_core_hears_that_the_first_records_are_durable_before_the_whole_queue_is_done() {
        let temp = Temp::new("backlog");
        let (heard, at) = channel();
        let (word, wait) = channel::<()>();
        let writer = JournalWriter::start_telling(&temp.0, CHECKPOINT_THRESHOLD, move |answer| {
            heard.send(format!("{answer:?}")).unwrap();
            let _ = wait.recv();
        });
        let writer = writer.unwrap();
        writer.append(record(1)).unwrap();
        // The writer stands still, and four items wait.
        assert_eq!(at.recv().unwrap(), "Durable(1)");
        for numbers in [2..1001, 1001..1026, 1026..1027, 1027..1028] {
            writer.hand_over(numbers.map(record).collect()).unwrap();
        }
        drop(word);
        writer.shutdown().unwrap();
        let answers = at.try_iter().collect::<Vec<_>>();
        assert_eq!(answers, ["Durable(1025)", "Durable(1027)"]);
    }

    #[test]
    fn a_shutdown_commits_what_was_handed_over_and_refuses_the_rest() {
        let temp = Temp::new("shutdown");
        let writer = JournalWriter::start_with(&temp.0, 0, 50, mark).unwrap();
        for seq in 1..=50 {
            assert_eq!(writer.append(record(seq)).unwrap(), seq);
        }
        writer.shutdown().unwrap();
        assert_eq!(writer.durable_seq(), 50);
        assert_eq!(
            committed(&temp),
            [(); 2].map(|()| (1..=50).collect::<Vec<_>>())
        );

        writer.wait_durable(50).unwrap();
        let stopped = "the journal writer is stopped";
        assert_error(writer.wait_durable(51), stopped);
        assert_error(writer.append(record(51)), stopped);
        writer.shutdown().unwrap();
        drop(writer);
        assert_eq!(logged(), [""; 0]);
    }

    #[test]
    fn a_shutdown_returns_only_after_the_thread_has_let_go_of_what_it_owns() {
        struct Owned(Arc<AtomicBool>);
        impl Drop for Owned {
            fn drop(&mut self) {
                // Gives a shutdown that does not join the time to return too early.
                thread::sleep(Duration::from_millis(100));
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let temp = Temp::new("joined");
        let gone = Arc::new(AtomicBool::new(false));
        let owned = Owned(Arc::clone(&gone));
        let project = move |_: &Transaction, _: &Record| {
            let _ = &owned;
            Ok(())
        };
        let writer = JournalWriter::start_with(&temp.0, 0, 1, project).unwrap();
        // The second one too, while the first still waits.
        thread::scope(|scope| {
            for _ in 0..2 {
                scope.spawn(|| {
                    writer.shutdown().unwrap();
                    assert!(gone.load(Ordering::SeqCst));
                });
            }
        });
    }

    #[test]
    fn a_drop_commits_what_was_handed_over() {
        let temp = Temp::new("drop");
        let writer = JournalWriter::start_with(&temp.0, 0, 50, mark).unwrap();
        for seq in 1..=50 {
            writer.append(record(seq)).unwrap();
        }
        drop(writer);
        assert_eq!(
            committed(&temp),
            [(); 2].map(|()| (1..=50).collect::<Vec<_>>())
        );
    }

    #[test]
    fn a_panic_of_the_thread_is_an_error_and_leaves_no_caller_waiting() {
        let temp = Temp::new("panic");
        let broken = |_: &Transaction, _: &Record| panic!("a projection panics in this test");
        let writer = JournalWriter::start_with(&temp.0, 0, 9, broken).unwrap();
        assert_eq!(writer.append(record(1)).unwrap(), 1);
        let panicked = "the journal writer panicked";
        assert_error(writer.wait_durable(1), panicked);
        assert_error(writer.append(record(2)), panicked);
        assert_error(writer.shutdown(), panicked);
        assert_eq!(committed(&temp), [const { Vec::<i64>::new() }; 2]);
    }

    #[test]
    fn no_checkpoint_starts_while_a_record_waits() {
        let temp = Temp::new("idle");
        let (sender, receiver) = sync_channel(1);
        sender.send(Handed::Item(item(1..2))).unwrap();
        let mut sender = Some(sender);
        let (seen, at) = channel();
        let reader = temp.reader();
        // With the limit 0 each item has its own commit.
        let mut writer = temp.writer(0, move |_: &Transaction, _: &Record| {
            seen.send(wal(&reader)).unwrap();
            // The second record arrives during the first commit.
            if let Some(sender) = sender.take() {
                sender.send(Handed::Item(item(2..3))).unwrap();
            }
            Ok(())
        });
        writer.threshold = 0;
        writer.run(&receiver, &mut None).unwrap();

        // What the second commit found.
        let (frames, checkpointed) = at.try_iter().nth(1).unwrap();
        assert!(frames > 0);
        assert_eq!(checkpointed, 0);
        // After the second commit nothing waited. The log still has its frames, as `PASSIVE`
        // leaves them.
        let (frames, checkpointed) = wal(&writer.db);
        assert!(frames > 0);
        assert_eq!(checkpointed, frames);
        assert_eq!(logged(), [""; 0]);
    }

    /// Its record is a number. It writes down what the thread tells it, with the `durable_seq` of
    /// that moment.
    struct Listener(Arc<Progress>, Sender<String>);

    impl Listener {
        fn hears(&self, what: &str) {
            let durable = locked(&self.0.state).durable_seq;
            self.1.send(format!("{what}, durable {durable}")).unwrap();
        }
    }

    impl Project for Listener {
        type Record = u64;

        fn store(&mut self, tx: &Transaction, seq: u64, number: &u64) -> rusqlite::Result<()> {
            self.hears(&format!("store {seq}"));
            mark(tx, &record(*number))
        }
        fn committed(&self, seq: u64) {
            self.hears(&format!("committed {seq}"));
        }
        fn checkpoint_starts(&self) {
            self.hears("checkpoint starts");
        }
        fn checkpoint_ends(&self, frames: i64, checkpointed: i64) {
            let complete = 0 < frames && frames == checkpointed;
            self.hears(&format!("checkpoint ends {complete}"));
        }
        fn rests(&self) {
            self.hears("rests");
        }
    }

    #[test]
    fn the_thread_tells_its_commits_its_checkpoints_and_when_it_rests() {
        let temp = Temp::new("tells");
        let progress = Arc::new(Progress::new(0));
        let (heard, at) = channel();
        let listener = Listener(Arc::clone(&progress), heard);
        // With the limit 0 each item has its own commit.
        let writer = temp.writer(0, listener);
        let mut writer = Writer { progress, ..writer };
        let mut run = |threshold, numbers: &[u64]| -> Vec<String> {
            writer.threshold = threshold;
            let (sender, receiver) = sync_channel(numbers.len());
            let items = numbers.iter().map(|number| (*number, vec![*number]));
            items.for_each(|item| sender.send(Handed::Item(item)).unwrap());
            drop(sender);
            writer.run(&receiver, &mut None).unwrap();
            at.try_iter().collect()
        };
        let expected = [
            "store 1, durable 0",
            "committed 1, durable 1",
            // Record 2 waited, so the thread did not rest.
            "store 2, durable 1",
            "committed 2, durable 2",
            "checkpoint starts, durable 2",
            "checkpoint ends true, durable 2",
            "rests, durable 2",
        ];
        assert_eq!(run(0, &[1, 2]), expected);
        let expected = [
            "store 3, durable 2",
            "committed 3, durable 3",
            "rests, durable 3",
        ];
        assert_eq!(run(u32::MAX, &[3]), expected);

        // SQLite refuses a checkpoint inside a transaction of its own connection.
        let begin = "BEGIN; SELECT 1 FROM journal";
        writer.db.execute_batch(begin).unwrap();
        writer.checkpoint_when_due();
        assert_eq!(at.try_iter().collect::<Vec<_>>(), ["rests, durable 3"]);
        assert_eq!(logged().len(), 1);
    }

    type Start = fn(&DataDir, u32) -> Result<JournalWriter, JournalError>;

    /// Every way to start the writer of production.
    const STARTS: [Start; 3] = [
        JournalWriter::start,
        |dir, threshold| {
            let instance = InstanceLock::take(dir).unwrap();
            JournalWriter::start_locked(instance, dir, threshold, |_| ())
        },
        |dir, threshold| JournalWriter::start_telling(dir, threshold, |_| ()),
    ];

    #[test]
    fn every_start_passes_the_threshold_to_the_writer() {
        for (way, start) in STARTS.iter().enumerate() {
            let wal_of_one_record = |threshold: u32| {
                let temp = Temp::new(&format!("threshold-{way}-{threshold}"));
                drop(start(&temp.0, threshold).unwrap());
                // SQLite makes its own checkpoint when the last connection closes: this one stays
                // open.
                let reader = temp.reader();
                assert_eq!(numbers(&reader, SEQS), [0; 0]);
                let writer = start(&temp.0, threshold).unwrap();
                writer.append(record(1)).unwrap();
                writer.shutdown().unwrap();
                wal(&reader)
            };
            let (frames, checkpointed) = wal_of_one_record(u32::MAX);
            assert_eq!(checkpointed, 0);
            // One is due with more frames than the threshold.
            let threshold = u32::try_from(frames).unwrap();
            assert_eq!(wal_of_one_record(threshold), (frames, 0));
            assert_eq!(wal_of_one_record(threshold - 1), (frames, frames));
        }
    }

    #[test]
    fn every_start_has_room_for_1024_items() {
        for (way, start) in STARTS.iter().enumerate() {
            let temp = Temp::new(&format!("room-{way}"));
            let writer = start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
            // The writer has the first item and waits up to five seconds for this lock.
            let other = temp.reader();
            other.execute_batch("BEGIN IMMEDIATE").unwrap();
            for number in 1..=1025 {
                while let Err(error) = writer.append(record(number)) {
                    // It has not taken the first one yet.
                    assert!(matches!(error, JournalError::Full), "{error:?}");
                    assert_eq!(number, 1025);
                    thread::yield_now();
                }
            }
            assert_error(writer.append(record(1026)), FULL);
            drop(other);
            writer.shutdown().unwrap();
            assert_eq!(writer.durable_seq(), 1025);
        }
    }

    #[test]
    fn a_reader_delays_the_checkpoint_and_never_a_commit() {
        static BUSY: AtomicBool = AtomicBool::new(false);
        let temp = Temp::new("reader");
        let mut writer = temp.writer(0, mark);
        // SQLite asks this only in a mode that waits.
        let busy = |_| {
            BUSY.store(true, Ordering::SeqCst);
            false
        };
        writer.db.busy_handler(Some(busy)).unwrap();
        run(&mut writer, &[1]).unwrap();

        let mut reader = temp.reader();
        let snapshot = reader.transaction().unwrap();
        assert_eq!(numbers(&snapshot, SEQS), [1]);
        writer.threshold = 0;
        run(&mut writer, &[2, 3]).unwrap();
        assert_eq!(committed(&temp), [[1, 2, 3]; 2]);
        assert_eq!(numbers(&snapshot, SEQS), [1]);
        let (frames, checkpointed) = wal(&writer.db);
        assert!(0 < checkpointed && checkpointed < frames);
        let line = format!(
            "WARN the checkpoint is not complete: {checkpointed} of {frames} frames are done"
        );
        assert_eq!(logged(), [line]);
        assert!(!BUSY.load(Ordering::SeqCst));
        drop(snapshot);

        // Only frames that are not checkpointed count, and the threshold itself is not enough.
        let waiting = u32::try_from(frames - checkpointed).unwrap();
        writer.threshold = waiting;
        writer.checkpoint_when_due();
        assert_eq!(wal(&writer.db), (frames, checkpointed));
        writer.threshold = waiting - 1;
        writer.checkpoint_when_due();
        assert_eq!(wal(&writer.db), (frames, frames));
        assert_eq!(logged(), [""; 0]);
    }

    #[test]
    fn a_failed_checkpoint_is_logged_and_the_next_commit_succeeds() {
        let temp = Temp::new("checkpoint-fails");
        let mut writer = temp.writer(1, mark);
        run(&mut writer, &[1]).unwrap();
        // SQLite refuses a checkpoint inside a transaction of its own connection.
        writer
            .db
            .execute_batch("BEGIN; SELECT 1 FROM journal")
            .unwrap();
        writer.checkpoint_when_due();
        let line = "WARN the checkpoint failed: database table is locked";
        assert_eq!(logged(), [line]);
        writer.db.execute_batch("COMMIT").unwrap();
        run(&mut writer, &[2]).unwrap();
        assert_eq!(committed(&temp), [[1, 2]; 2]);
        assert_eq!(logged(), [""; 0]);
    }

    #[test]
    fn a_checkpoint_that_another_connection_blocks_is_logged() {
        type Marked = Writer<fn(&Transaction, &Record) -> rusqlite::Result<()>>;
        static WRITER: Mutex<Option<Marked>> = Mutex::new(None);
        let temp = Temp::new("checkpoint-blocked");
        let mut writer: Marked = temp.writer(1, mark);
        run(&mut writer, &[1]).unwrap();
        let mut reader = temp.reader();
        let snapshot = reader.transaction().unwrap();
        assert_eq!(numbers(&snapshot, SEQS), [1]);
        run(&mut writer, &[2]).unwrap();
        writer.threshold = 0;
        *WRITER.lock().unwrap() = Some(writer);

        // `FULL` takes the checkpoint lock and then asks this, because of the reader. So the
        // writer's own checkpoint runs while the lock is held, on this thread.
        let mut other = temp.reader();
        let meanwhile = |_| {
            let writer = WRITER.lock().unwrap();
            writer.as_ref().unwrap().checkpoint_when_due();
            false
        };
        other.busy_handler(Some(meanwhile)).unwrap();
        let sql = "PRAGMA wal_checkpoint(FULL)";
        let busy: i64 = other.query_row(sql, [], |row| row.get(0)).unwrap();
        assert_eq!(busy, 1);
        let line = "WARN the checkpoint failed: Error code 5: database is locked";
        assert_eq!(logged(), [line]);

        // The next idle moment completes it.
        drop(snapshot);
        let writer = WRITER.lock().unwrap().take().unwrap();
        writer.checkpoint_when_due();
        let (frames, checkpointed) = wal(&writer.db);
        assert!(frames > 0);
        assert_eq!(checkpointed, frames);
        assert_eq!(logged(), [""; 0]);
    }

    #[test]
    fn a_start_that_fails_says_why_and_frees_the_directory() {
        let temp = Temp::new("start");
        fs::create_dir(temp.0.intellect_db()).unwrap();
        let error = JournalWriter::start(&temp.0, 0).err().unwrap();
        let start = "cannot open the database: unable to open database file";
        assert!(error.to_string().starts_with(start), "{error}");
        fs::remove_dir(temp.0.intellect_db()).unwrap();

        // A `seq` that no writer gives.
        let db = write_connection(&temp.0.intellect_db()).unwrap();
        let sql = "INSERT INTO journal VALUES (-1, x'01', 'mode', 1, 1, 1, 5, 6, NULL, NULL, \
                   x'03', x'04', 7)";
        db.execute(sql, []).unwrap();
        drop(db);
        let error = JournalWriter::start(&temp.0, 0).err().unwrap();
        assert!(matches!(error, JournalError::Open(OpenError::Sqlite(_))));
        InstanceLock::take(&temp.0).unwrap();

        let error = JournalError::Thread(io::Error::other("cause"));
        let message = "cannot start the journal writer: cause";
        assert_eq!(error.to_string(), message);
    }
}
