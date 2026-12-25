//! The journal writer: one thread owns the only write connection of `intellect.db` and commits
//! every record together with its projection rows (10 §2, §6).
//!
//! The writer is in one of three states:
//!
//! - **Running.** A record gets its `seq` when it is handed over. When the channel is full, the
//!   caller waits for room; nothing is dropped.
//! - **Failed.** A commit returned an error, or the thread panicked. Nothing is committed after
//!   that, so no record passes the gap. Every record that is not durable, every caller that waits
//!   and every later hand-over gets the error. Only a new start leaves this state.
//! - **Stopped.** `shutdown` was called. Everything handed over before it is committed, and every
//!   later hand-over is refused.

use crate::instance::{InstanceError, InstanceLock};
use crate::open::{OpenError, write_connection};
use crate::paths::DataDir;
use crate::projection::project;
use intellect_core::event::{Event, EventError, EventType, LinkedId, Record};
use intellect_core::id::{EventId, IdError, IdempotencyKey};
use intellect_core::time::{MonoNs, TsNs};
use rusqlite::{Connection, Transaction, TransactionBehavior, ffi, params};
use serde::Serialize;
use std::fmt;
use std::io;
use std::iter;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

/// The checkpoint threshold of production, in frames of the write-ahead log: the value the owner
/// confirmed on the measurement of M0 (ADR-0031 step 7, D-62).
pub const CHECKPOINT_THRESHOLD: u32 = 1000;

/// How many records can wait for the writer.
pub(crate) const CAPACITY: usize = 1024;

/// A record with its `seq`.
type Handed<R> = (u64, R);

/// The hand-over side of the journal, shared by every thread that writes records. Its records are
/// always those of `core`; only the measurement of M0-52 has another kind, and only in this crate.
pub struct JournalWriter<R = Record> {
    /// `None` after a shutdown. The lock is held over a hand-over, so the records enter the
    /// channel in the order of their `seq`.
    handover: Mutex<Option<Handover<R>>>,
    progress: Arc<Progress>,
    /// Held as long as this value lives. `drop` ends the thread first.
    _instance: InstanceLock,
}

struct Handover<R> {
    next_seq: u64,
    sender: SyncSender<Handed<R>>,
    thread: JoinHandle<()>,
}

impl JournalWriter {
    /// Takes the lock of the data directory, opens `intellect.db` and starts the thread. The lock
    /// makes a second writer impossible, in this process and in any other (T-A-008).
    ///
    /// A checkpoint runs only when more than `checkpoint_threshold` frames wait for it.
    pub fn start(dir: &DataDir, checkpoint_threshold: u32) -> Result<Self, JournalError> {
        Self::start_with(dir, checkpoint_threshold, CAPACITY, project)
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
            capacity,
            progress: Arc::clone(&progress),
        };
        let (sender, receiver) = sync_channel(capacity);
        let thread = thread::Builder::new()
            .name("journal-writer".to_owned())
            .spawn(move || writer.work(&receiver))
            .map_err(JournalError::Thread)?;
        Ok(Self {
            handover: Mutex::new(Some(Handover {
                next_seq: durable_seq + 1,
                sender,
                thread,
            })),
            progress,
            _instance: instance,
        })
    }
}

impl<R> JournalWriter<R> {
    /// Hands a record over and returns its `seq`. The record is not durable yet. While the channel
    /// is full, the call waits for room.
    pub fn append(&self, record: R) -> Result<u64, JournalError> {
        let mut handover = locked(&self.handover);
        if let Some(open) = handover.as_mut()
            && self.progress.is_running()
            && open.sender.send((open.next_seq, record)).is_ok()
        {
            let seq = open.next_seq;
            open.next_seq += 1;
            return Ok(seq);
        }
        Err(self.progress.end().error())
    }

    /// The highest `seq` whose transaction has committed, 0 for an empty journal.
    pub fn durable_seq(&self) -> u64 {
        locked(&self.progress.state).durable_seq
    }

    /// Waits until the record with this `seq` is durable. An error says that it is not and that
    /// this writer will not commit it. After `Commit` a restart shows whether it is in the file.
    pub fn wait_durable(&self, seq: u64) -> Result<(), JournalError> {
        self.progress.wait_for(|state| {
            if state.durable_seq >= seq {
                return Some(Ok(()));
            }
            state.end.as_ref().map(|end| Err(end.error()))
        })
    }

    /// Refuses new records, commits those already handed over and ends the thread. The error is
    /// the one that ended the writer before.
    pub fn shutdown(&self) -> Result<(), JournalError> {
        let mut handover = locked(&self.handover);
        if let Some(Handover { sender, thread, .. }) = handover.take() {
            drop(sender);
            // A panic of the thread is in `end`.
            let _ = thread.join();
        }
        match self.progress.end() {
            End::Stopped => Ok(()),
            end => Err(end.error()),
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
    /// `None` while the thread runs.
    end: Option<End>,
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
        locked(&self.state).end.is_none()
    }

    /// Waits until the thread has ended.
    fn end(&self) -> End {
        self.wait_for(|state| state.end.clone())
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the thread stores for a record. The other calls tell what the thread does beside that:
/// production does nothing with them, only the measurement of M0-52 listens.
pub(crate) trait Project: Send + 'static {
    type Record: Send + 'static;

    /// Inserts one record and applies it to the projection tables, inside the transaction of its
    /// commit.
    fn store(&mut self, tx: &Transaction, seq: u64, record: &Self::Record) -> rusqlite::Result<()>;

    /// The records up to `seq` are durable, and those who wait for them were told.
    fn committed(&self, _seq: u64) {}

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
}

/// What the thread owns.
struct Writer<P> {
    db: Connection,
    project: P,
    threshold: u32,
    /// The capacity of the channel.
    capacity: usize,
    progress: Arc<Progress>,
}

impl<P: Project> Writer<P> {
    /// The body of the thread. The end is published in every case, so no caller waits for ever.
    fn work(mut self, receiver: &Receiver<Handed<P::Record>>) {
        let end = match catch_unwind(AssertUnwindSafe(|| self.run(receiver))) {
            Ok(Ok(())) => End::Stopped,
            Ok(Err(error)) => End::Failed(Arc::new(error)),
            Err(_) => End::Panicked,
        };
        self.progress.change(|state| state.end = Some(end));
    }

    /// Commits until the channel is closed and empty, or a commit fails.
    fn run(&mut self, receiver: &Receiver<Handed<P::Record>>) -> rusqlite::Result<()> {
        let mut next = receiver.recv().ok();
        while let Some(first) = next {
            // At most a full channel can wait when the commit starts. Without the limit a steady
            // stream of records could keep the transaction open.
            let waiting = receiver.try_iter().take(self.capacity);
            self.commit(iter::once(first).chain(waiting))?;
            next = receiver.try_recv().ok();
            if next.is_none() {
                self.checkpoint_when_due();
                next = receiver.recv().ok();
            }
        }
        Ok(())
    }

    /// One transaction for all the records and their projection rows. An error rolls it back.
    fn commit(&mut self, batch: impl Iterator<Item = Handed<P::Record>>) -> rusqlite::Result<()> {
        // A reader can hold the write lock for a moment while it checks the index of the log. SQLite
        // waits for that lock only when the transaction asks for it first, before any read.
        let immediate = TransactionBehavior::Immediate;
        let tx = self.db.transaction_with_behavior(immediate)?;
        let mut last = None;
        for (seq, record) in batch {
            self.project.store(&tx, seq, &record)?;
            last = Some(seq);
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

pub(crate) fn next_stream_seq(tx: &Transaction, stream: &str) -> rusqlite::Result<u64> {
    let next = "SELECT coalesce(max(stream_seq), 0) + 1 FROM journal WHERE stream = ?1";
    tx.query_row(next, [stream], |row| row.get(0))
}

fn insert(tx: &Transaction, seq: u64, record: &Record) -> rusqlite::Result<()> {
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
        let event = decoded(kind, self.payload)?;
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

/// Reads a whole payload. Bytes that are left over are an error.
fn decoded(kind: EventType, payload: &[u8]) -> Result<Event, RecordError> {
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
    /// A commit failed, and the writer has ended.
    Commit(Arc<rusqlite::Error>),
    /// The thread panicked, and the writer has ended.
    Panicked,
    /// The writer was shut down.
    Stopped,
}

impl fmt::Display for JournalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Instance(error) => error.fmt(f),
            Self::Open(error) => error.fmt(f),
            Self::Thread(error) => write!(f, "cannot start the journal writer: {error}"),
            Self::Commit(error) => write!(f, "the journal commit failed: {error}"),
            Self::Panicked => f.write_str("the journal writer panicked"),
            Self::Stopped => f.write_str("the journal writer is stopped"),
        }
    }
}

impl std::error::Error for JournalError {}

#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::event::{
        ConfigCause, ConfigChange, ConfigVersionApplied, OwnerProfileChanged, Stream, WaitsFor,
    };
    use intellect_core::id::CommandId;
    use rusqlite::types::Value;
    use std::fs;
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
        fn writer<P: Project>(&self, capacity: usize, project: P) -> Writer<P> {
            Writer {
                db: write_connection(&self.0.intellect_db()).unwrap(),
                project,
                threshold: u32::MAX,
                capacity,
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

    /// Runs the writer on records that all wait when it starts, `seq` equal to their number.
    fn run<P: Project<Record = Record>>(
        writer: &mut Writer<P>,
        records: &[u64],
    ) -> rusqlite::Result<()> {
        let (sender, receiver) = sync_channel(records.len());
        for number in records {
            sender.send((*number, record(*number))).unwrap();
        }
        drop(sender);
        writer.run(&receiver)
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
    fn records_of_several_threads_have_the_order_of_their_seq_and_durable_ones_can_be_read() {
        const THREADS: u64 = 4;
        const EACH: u64 = 20;
        let temp = Temp::new("threads");
        let writer = JournalWriter::start_with(&temp.0, 0, 2, mark).unwrap();
        let hand_over = |thread: u64| {
            let reader = temp.reader();
            let mut handed = Vec::new();
            for n in 1..=EACH {
                let number = thread * EACH + n;
                let seq = writer.append(record(number)).unwrap();
                writer.wait_durable(seq).unwrap();
                let durable = writer.durable_seq();
                assert!(durable >= seq);
                let last = numbers(&reader, "SELECT max(seq) FROM journal");
                assert!(last[0] >= i64::try_from(durable).unwrap());
                handed.push((seq, uuid(number)));
            }
            handed
        };
        let mut handed = thread::scope(|scope| {
            let hand_over = &hand_over;
            let threads: Vec<_> = (0..THREADS)
                .map(|thread| scope.spawn(move || hand_over(thread)))
                .collect();
            let handed = threads.into_iter().map(|thread| thread.join().unwrap());
            handed.collect::<Vec<_>>().concat()
        });
        handed.sort_unstable();
        let seqs: Vec<u64> = handed.iter().map(|(seq, _)| *seq).collect();
        assert_eq!(seqs, (1..=THREADS * EACH).collect::<Vec<_>>());

        let reader = temp.reader();
        let sql = "SELECT seq, event_id FROM journal ORDER BY seq";
        let mut query = reader.prepare(sql).unwrap();
        let stored = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
        let stored: Vec<(u64, [u8; 16])> = stored.unwrap().map(Result::unwrap).collect();
        assert_eq!(stored, handed);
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
        let batch = [(1, first), (2, second)];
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
        let batch = (1..).zip(records.clone());
        writer.commit(batch).unwrap();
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
        assert_eq!(committed(&temp), [vec![], vec![]]);
        assert_eq!(durable(&writer), 0);

        run(&mut writer, &[1, 2, 3, 4]).unwrap();
        assert_eq!(committed(&temp), [[1, 2, 3, 4]; 2]);
        assert_eq!(durable(&writer), 4);
    }

    #[test]
    fn a_commit_takes_every_record_that_waits_and_no_more_than_the_channel_holds() {
        let temp = Temp::new("batch");
        let (seen, at) = channel();
        let reader = temp.reader();
        let mut writer = temp.writer(2, move |tx: &Transaction, record: &Record| {
            // The projection finds the row of its record, which no other connection sees yet.
            let last = numbers(tx, "SELECT max(seq) FROM journal")[0];
            assert_eq!(u64::try_from(last).unwrap(), number(record));
            let durable = numbers(&reader, "SELECT count(*) FROM journal")[0];
            seen.send((number(record), durable)).unwrap();
            Ok(())
        });
        run(&mut writer, &[1, 2, 3, 4, 5]).unwrap();
        // The first record and two more, then the rest.
        let seen: Vec<_> = at.try_iter().collect();
        assert_eq!(seen, [(1, 0), (2, 0), (3, 0), (4, 3), (5, 3)]);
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
        writer.commit([(1, record(1))].into_iter()).unwrap();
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
        writer.commit([(1, record(1))].into_iter()).unwrap();
        assert_eq!(durable(&writer), 1);
        let error = writer.commit([(2, record(2))].into_iter()).unwrap_err();
        assert_eq!(error.to_string(), "FOREIGN KEY constraint failed");
        assert_eq!(durable(&writer), 1);
        assert_eq!(numbers(&temp.reader(), SEQS), [1]);
    }

    #[test]
    fn a_record_with_a_known_event_id_or_seq_is_an_error_and_the_old_row_stays() {
        let temp = Temp::new("known");
        let mut writer = temp.writer(1, project);
        writer.commit([(1, record(1))].into_iter()).unwrap();
        assert_eq!(committed(&temp), [[1]; 2]);
        let before = rows(&writer.db, "SELECT * FROM journal");
        for (seq, number, column) in [(2, 1, "event_id"), (1, 2, "seq")] {
            let batch = [(seq, record(number))];
            let error = writer.commit(batch.into_iter()).unwrap_err();
            let message = format!("UNIQUE constraint failed: journal.{column}");
            assert_eq!(error.to_string(), message);
            assert_eq!(rows(&writer.db, "SELECT * FROM journal"), before);
            assert_eq!(numbers(&writer.db, VERSIONS), [1]);
            assert_eq!(durable(&writer), 1);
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

    /// Hands record 3 over while record 1 is inside its commit and record 2 fills the channel, and
    /// calls `then` once the caller is certain to be in the middle of the hand-over.
    fn hand_over_to_a_full_channel(
        writer: &JournalWriter,
        at: &Receiver<u64>,
        then: impl FnOnce(),
    ) -> Result<u64, JournalError> {
        assert_eq!(writer.append(record(1)).unwrap(), 1);
        assert_eq!(next(at), 1);
        assert_eq!(writer.append(record(2)).unwrap(), 2);
        thread::scope(|scope| {
            let caller = scope.spawn(|| writer.append(record(3)));
            // The caller holds the lock until its record is in the channel, and there is no room
            // before the word is given.
            while writer.handover.try_lock().is_ok() && !caller.is_finished() {
                thread::yield_now();
            }
            assert!(!caller.is_finished());
            then();
            caller.join().unwrap()
        })
    }

    #[test]
    fn a_caller_waits_while_the_channel_is_full_and_a_shutdown_waits_for_the_caller() {
        let temp = Temp::new("full");
        let (writer, at, word) = gated(&temp, 1, 1);
        thread::scope(|scope| {
            let mut shutdown = None;
            let seq = hand_over_to_a_full_channel(&writer, &at, || {
                shutdown = Some(scope.spawn(|| writer.shutdown()));
                word.send(true).unwrap();
            });
            assert_eq!(seq.unwrap(), 3);
            shutdown.unwrap().join().unwrap().unwrap();
        });
        assert_eq!(committed(&temp), [[1, 2, 3]; 2]);
    }

    #[test]
    fn a_caller_that_waits_for_room_gets_the_error_when_the_writer_fails() {
        let temp = Temp::new("full-fails");
        let (writer, at, word) = gated(&temp, 1, 1);
        let result = hand_over_to_a_full_channel(&writer, &at, || word.send(false).unwrap());
        assert_error(result, REFUSED);
        assert_error(writer.shutdown(), REFUSED);
        assert_eq!(committed(&temp), [vec![], vec![]]);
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
        writer.shutdown().unwrap();
        assert!(gone.load(Ordering::SeqCst));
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
        assert_eq!(committed(&temp), [vec![], vec![]]);
    }

    #[test]
    fn no_checkpoint_starts_while_a_record_waits() {
        let temp = Temp::new("idle");
        let (sender, receiver) = sync_channel(1);
        sender.send((1, record(1))).unwrap();
        let mut sender = Some(sender);
        let (seen, at) = channel();
        let reader = temp.reader();
        // With no capacity each record has its own commit.
        let mut writer = temp.writer(0, move |_: &Transaction, _: &Record| {
            seen.send(wal(&reader)).unwrap();
            // The second record arrives during the first commit.
            if let Some(sender) = sender.take() {
                sender.send((2, record(2))).unwrap();
            }
            Ok(())
        });
        writer.threshold = 0;
        writer.run(&receiver).unwrap();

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
        // With no capacity each record has its own commit.
        let writer = temp.writer(0, listener);
        let mut writer = Writer { progress, ..writer };
        let mut run = |threshold, batch: &[(u64, u64)]| -> Vec<String> {
            writer.threshold = threshold;
            let (sender, receiver) = sync_channel(batch.len());
            batch.iter().for_each(|one| sender.send(*one).unwrap());
            drop(sender);
            writer.run(&receiver).unwrap();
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
        assert_eq!(run(0, &[(1, 1), (2, 2)]), expected);
        let expected = [
            "store 3, durable 2",
            "committed 3, durable 3",
            "rests, durable 3",
        ];
        assert_eq!(run(u32::MAX, &[(3, 3)]), expected);

        // SQLite refuses a checkpoint inside a transaction of its own connection.
        let begin = "BEGIN; SELECT 1 FROM journal";
        writer.db.execute_batch(begin).unwrap();
        writer.checkpoint_when_due();
        assert_eq!(at.try_iter().collect::<Vec<_>>(), ["rests, durable 3"]);
        assert_eq!(logged().len(), 1);
    }

    #[test]
    fn a_start_passes_the_threshold_to_the_writer() {
        let wal_of_one_record = |threshold: u32| {
            let temp = Temp::new(&format!("threshold-{threshold}"));
            drop(JournalWriter::start(&temp.0, threshold).unwrap());
            // SQLite makes its own checkpoint when the last connection closes: this one stays open.
            let reader = temp.reader();
            assert_eq!(numbers(&reader, SEQS), [0; 0]);
            let writer = JournalWriter::start(&temp.0, threshold).unwrap();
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
