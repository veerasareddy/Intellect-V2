//! The stand-in journal of the commit measurement (10 §2a, M0-52). It drives the journal writer of
//! production with the record and the tables that `testdata/perf/m0-load.json` declares, and it
//! hears when the writer commits and checkpoints.
//!
//! It exists only with the feature `measure`, which no other build has: this writer skips the
//! projections of production, and its record type is in no registry.

use crate::boot::{IntegrityError, sound};
use crate::instance::InstanceLock;
use crate::journal::{
    CAPACITY, JournalError, JournalWriter, Project, Row, encoded, next_stream_seq,
};
use crate::open::{OpenError, write_connection};
use crate::paths::DataDir;
use crate::read::read_connection;
use intellect_core::id::{IdError, IdSource, IdempotencyKey};
use intellect_core::time::{Clock, MonoNs, TsNs};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, Transaction, params};
use serde::ser::{Serialize, SerializeTuple, Serializer};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
pub mod year;

/// The stream of every record. Its parts are the scope of a row in `stand_in_executions`.
const STREAM: &str = "acct:ibkr:DU1234567:paper";
const VENUE: &str = "ibkr";
const ENVIRONMENT: &str = "paper";
const ACCOUNT: &str = "DU1234567";

/// In no registry. It takes one byte in a row, as the types of a real day do.
const EVENT_TYPE: u16 = 127;

/// The bytes that the load counts for an id as text, a `native_exec_id` and an `INTEGER`.
const ID: usize = 36;
const EXEC_ID: usize = 20;
const INTEGER: usize = 8;

/// The keys of 10 §3, and one more column that fills a row to its declared size. A file that has
/// them already keeps its rows (`year`).
const TABLES: &str = "
CREATE TABLE IF NOT EXISTS stand_in_orders (order_id TEXT PRIMARY KEY, filler BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS stand_in_executions (
  venue TEXT NOT NULL, environment TEXT NOT NULL, account TEXT NOT NULL,
  native_exec_id TEXT NOT NULL, correction_seq INTEGER NOT NULL, filler BLOB NOT NULL,
  PRIMARY KEY (venue, environment, account, native_exec_id, correction_seq));
CREATE TABLE IF NOT EXISTS stand_in_ledger_entries (
  entry_id TEXT PRIMARY KEY, event_id TEXT NOT NULL UNIQUE, filler BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS stand_in_ledger_lines (
  entry_id TEXT NOT NULL, line_no INTEGER NOT NULL, filler BLOB NOT NULL,
  PRIMARY KEY (entry_id, line_no));
";

/// The settings that decide what a commit and a checkpoint do on the disk.
const SETTINGS: [&str; 7] = [
    "journal_mode",
    "synchronous",
    "fullfsync",
    "foreign_keys",
    "wal_autocheckpoint",
    "journal_size_limit",
    "page_size",
];

/// The declared size of one stand-in row of each table, in bytes and with its keys.
#[derive(Clone, Copy)]
pub struct RowSizes {
    pub orders: usize,
    pub executions: usize,
    pub ledger_entries: usize,
    pub ledger_lines: usize,
    /// How many ledger lines a record has. Of every other row it has one.
    pub lines: u32,
}

/// `seq` as 8 bytes, lowest byte first, repeated and cut to length.
fn filler(seq: u64, len: usize) -> Vec<u8> {
    seq.to_le_bytes().into_iter().cycle().take(len).collect()
}

/// Encoded as its bytes alone, without their number, so the column has the declared size.
struct Payload(Vec<u8>);

impl Serialize for Payload {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut bytes = serializer.serialize_tuple(self.0.len())?;
        for byte in &self.0 {
            bytes.serialize_element(byte)?;
        }
        bytes.end()
    }
}

/// One stand-in record, ready to be handed over.
pub struct StandIn {
    event_id: [u8; 16],
    /// The same id, as `stand_in_ledger_entries` stores it.
    event_id_text: String,
    causation_id: [u8; 16],
    correlation_id: [u8; 16],
    order_id: String,
    entry_id: String,
    ts_ns: TsNs,
    mono_ns: MonoNs,
    idempotency_key: IdempotencyKey,
    payload: Payload,
}

impl StandIn {
    /// The record that will get this `seq`. `payload` is the size of its column in bytes.
    pub fn draw(
        seq: u64,
        payload: usize,
        ids: &mut dyn IdSource,
        clock: &dyn Clock,
    ) -> Result<Self, IdError> {
        let mut draw = || ids.draw(clock.ts_ns());
        let (event_id, causation_id, correlation_id) = (draw()?, draw()?, draw()?);
        let (order_id, entry_id) = (draw()?, draw()?);
        Ok(Self {
            event_id: event_id.into_bytes(),
            event_id_text: event_id.to_string(),
            causation_id: causation_id.into_bytes(),
            correlation_id: correlation_id.into_bytes(),
            order_id: order_id.to_string(),
            entry_id: entry_id.to_string(),
            ts_ns: clock.ts_ns(),
            mono_ns: clock.mono_ns(),
            idempotency_key: IdempotencyKey::of(&seq.to_le_bytes()),
            payload: Payload(filler(seq, payload)),
        })
    }

    /// The row of the journal by the code of production, then the stand-in rows.
    fn insert(&self, tx: &Transaction, seq: u64, sizes: &RowSizes) -> rusqlite::Result<()> {
        Row {
            seq,
            event_id: &self.event_id,
            stream: STREAM,
            stream_seq: next_stream_seq(tx, STREAM)?,
            event_type: EVENT_TYPE,
            schema_version: 1,
            ts_ns: self.ts_ns.0,
            mono_ns: self.mono_ns.0,
            causation_id: Some(&self.causation_id),
            correlation_id: Some(&self.correlation_id),
            idempotency_key: self.idempotency_key.as_bytes(),
            payload: &encoded(&self.payload)?,
        }
        .insert(tx)?;

        let rest = |size: usize, keys: usize| filler(seq, size.saturating_sub(keys));
        tx.execute(
            "INSERT INTO stand_in_orders VALUES (?1, ?2)",
            params![self.order_id, rest(sizes.orders, ID)],
        )?;
        let scope = VENUE.len() + ENVIRONMENT.len() + ACCOUNT.len();
        tx.execute(
            "INSERT INTO stand_in_executions VALUES (?1, ?2, ?3, ?4, 1, ?5)",
            params![
                VENUE,
                ENVIRONMENT,
                ACCOUNT,
                format!("{seq:0EXEC_ID$}"),
                rest(sizes.executions, scope + EXEC_ID + INTEGER),
            ],
        )?;
        tx.execute(
            "INSERT INTO stand_in_ledger_entries VALUES (?1, ?2, ?3)",
            params![
                self.entry_id,
                self.event_id_text,
                rest(sizes.ledger_entries, ID + ID)
            ],
        )?;
        for line_no in 1..=sizes.lines {
            tx.execute(
                "INSERT INTO stand_in_ledger_lines VALUES (?1, ?2, ?3)",
                params![
                    self.entry_id,
                    line_no,
                    rest(sizes.ledger_lines, ID + INTEGER)
                ],
            )?;
        }
        Ok(())
    }
}

/// A checkpoint that the writer ran. The times are the `mono_ns` of the clock of the measurement.
#[derive(Clone, Debug, PartialEq)]
pub struct Checkpoint {
    /// The last `seq` that was durable when it started.
    pub after: u64,
    pub started: i64,
    pub ended: i64,
    /// The frames in the log, and how many of them were done at the end. `None` says that it
    /// failed.
    pub frames: Option<(i64, i64)>,
}

/// What the writer did, in its order.
#[derive(Clone)]
pub struct Seen {
    /// The last `seq` of each commit.
    pub commits: Vec<u64>,
    pub checkpoints: Vec<Checkpoint>,
}

struct State {
    seen: Seen,
    /// The last `seq` that is durable.
    durable: u64,
    /// After the commit of every `seq` up to this one the writer has looked for a due checkpoint,
    /// or it went on at once because another record waited.
    looked: u64,
    /// Nothing waits, and no checkpoint runs.
    rests: bool,
    /// The thread commits nothing more, or it is gone.
    ended: bool,
}

struct Ear {
    state: Mutex<State>,
    changed: Condvar,
}

impl Ear {
    /// The lists have room for `records` commits from the start, so they never grow while the
    /// writer works.
    fn new(records: usize) -> Self {
        let state = State {
            seen: Seen {
                commits: Vec::with_capacity(records),
                checkpoints: Vec::with_capacity(records),
            },
            durable: 0,
            looked: 0,
            rests: true,
            ended: false,
        };
        Self {
            state: Mutex::new(state),
            changed: Condvar::new(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.state());
        self.changed.notify_all();
    }

    /// Waits until this holds, or until the thread has ended.
    fn wait_until(&self, holds: impl Fn(&State) -> bool) -> MutexGuard<'_, State> {
        let waiting = |state: &mut State| !holds(state) && !state.ended;
        let state = self.changed.wait_while(self.state(), waiting);
        state.unwrap_or_else(PoisonError::into_inner)
    }
}

/// What the thread of the writer owns in place of the projections of production.
struct Load {
    sizes: RowSizes,
    ear: Arc<Ear>,
    clock: Arc<dyn Clock>,
}

impl Load {
    fn now(&self) -> i64 {
        self.clock.mono_ns().0
    }
}

impl Project for Load {
    type Record = StandIn;

    fn store(&mut self, tx: &Transaction, seq: u64, record: &StandIn) -> rusqlite::Result<()> {
        self.ear.change(|state| {
            state.looked = state.durable;
            state.rests = false;
        });
        record.insert(tx, seq, &self.sizes)
    }

    fn committed(&self, seq: u64) {
        self.ear.change(|state| {
            state.durable = seq;
            state.seen.commits.push(seq);
        });
    }

    fn failed(&self, _durable_seq: u64, _error: JournalError) {
        self.ear.change(|state| state.ended = true);
    }

    fn checkpoint_starts(&self) {
        let now = self.now();
        self.ear.change(|state| {
            state.looked = state.durable;
            state.seen.checkpoints.push(Checkpoint {
                after: state.durable,
                started: now,
                ended: now,
                frames: None,
            });
        });
    }

    fn checkpoint_ends(&self, frames: i64, checkpointed: i64) {
        let now = self.now();
        self.ear.change(|state| {
            if let Some(checkpoint) = state.seen.checkpoints.last_mut() {
                checkpoint.ended = now;
                checkpoint.frames = Some((frames, checkpointed));
            }
        });
    }

    fn rests(&self) {
        let now = self.now();
        self.ear.change(|state| {
            state.looked = state.durable;
            state.rests = true;
            // One that failed has not told its end.
            if let Some(checkpoint) = state.seen.checkpoints.last_mut()
                && checkpoint.after == state.durable
                && checkpoint.frames.is_none()
            {
                checkpoint.ended = now;
            }
        });
    }
}

impl Drop for Load {
    fn drop(&mut self) {
        self.ear.change(|state| state.ended = true);
    }
}

/// The journal writer of production on a database with the stand-in tables.
pub struct StandInJournal {
    writer: JournalWriter<StandIn>,
    ear: Arc<Ear>,
    /// The settings of the write connection, read back from SQLite.
    settings: Vec<(&'static str, String)>,
}

impl StandInJournal {
    /// Starts it on the directory `dir`, a new one or one that it has written. No more than
    /// `records` records are handed over between two calls of `take_seen`.
    pub fn start(
        dir: &DataDir,
        checkpoint_threshold: u32,
        sizes: RowSizes,
        records: usize,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, JournalError> {
        let instance = InstanceLock::take(dir).map_err(JournalError::Instance)?;
        let db = write_connection(&dir.intellect_db()).map_err(JournalError::Open)?;
        let settings = db.execute_batch(TABLES).and_then(|()| settings(&db));
        let settings = settings.map_err(|error| JournalError::Open(error.into()))?;
        let ear = Arc::new(Ear::new(records));
        let load = Load {
            sizes,
            ear: Arc::clone(&ear),
            clock,
        };
        let writer = JournalWriter::start_on(instance, db, checkpoint_threshold, CAPACITY, load)?;
        Ok(Self {
            writer,
            ear,
            settings,
        })
    }

    /// The hand-over of production.
    pub fn append(&self, record: StandIn) -> Result<u64, JournalError> {
        self.writer.append(record)
    }

    /// The wait of production.
    pub fn wait_durable(&self, seq: u64) -> Result<(), JournalError> {
        self.writer.wait_durable(seq)
    }

    /// Waits until the writer has looked for a due checkpoint after the commit of `seq`: one that
    /// is due has started. When another record waited, the writer does not look, and the wait ends
    /// when it takes that record. It also ends when the writer fails.
    pub fn wait_looked(&self, seq: u64) {
        drop(self.ear.wait_until(|state| state.looked >= seq));
    }

    /// Waits until the writer has nothing to do, and gives what it did since the last call.
    pub fn take_seen(&self) -> Seen {
        let mut state = self.ear.wait_until(|state| state.rests);
        let seen = state.seen.clone();
        // The lists keep their room.
        state.seen.commits.clear();
        state.seen.checkpoints.clear();
        seen
    }

    pub fn settings(&self) -> &[(&'static str, String)] {
        &self.settings
    }

    pub fn shutdown(&self) -> Result<(), JournalError> {
        self.writer.shutdown()
    }
}

fn settings(db: &Connection) -> rusqlite::Result<Vec<(&'static str, String)>> {
    let read = |name| {
        let text = |row: &rusqlite::Row| {
            Ok(match row.get_ref(0)? {
                ValueRef::Integer(number) => number.to_string(),
                other => other.as_str()?.to_owned(),
            })
        };
        Ok((name, db.pragma_query_value(None, name, text)?))
    };
    SETTINGS.into_iter().map(read).collect()
}

/// The version of the SQLite in this program.
pub fn sqlite_version() -> &'static str {
    rusqlite::version()
}

/// What the database holds.
#[derive(Debug, PartialEq, serde::Serialize)]
pub struct Stored {
    /// All its pages, those that are still in the write-ahead log with them.
    pub database_bytes: u64,
    pub records: u64,
    pub payload_bytes: u64,
    pub orders: u64,
    pub executions: u64,
    pub ledger_entries: u64,
    pub ledger_lines: u64,
}

pub fn stored(dir: &DataDir) -> Result<Stored, OpenError> {
    let db = read_connection(&dir.intellect_db())?;
    let sql = "SELECT (SELECT page_count * page_size FROM pragma_page_count, pragma_page_size), \
               (SELECT count(*) FROM journal), \
               (SELECT coalesce(sum(length(payload)), 0) FROM journal), \
               (SELECT count(*) FROM stand_in_orders), \
               (SELECT count(*) FROM stand_in_executions), \
               (SELECT count(*) FROM stand_in_ledger_entries), \
               (SELECT count(*) FROM stand_in_ledger_lines)";
    let stored = db.query_row(sql, [], |row| {
        Ok(Stored {
            database_bytes: row.get(0)?,
            records: row.get(1)?,
            payload_bytes: row.get(2)?,
            orders: row.get(3)?,
            executions: row.get(4)?,
            ledger_entries: row.get(5)?,
            ledger_lines: row.get(6)?,
        })
    });
    Ok(stored?)
}

/// The checks of 10 §4.
pub const CHECKS: [&str; 2] = ["quick_check", "integrity_check"];

/// Runs one of the `CHECKS` as the start does, on a connection of its own.
pub fn check(dir: &DataDir, name: &str) -> Result<(), IntegrityError> {
    sound(&dir.intellect_db(), name).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::id::SeededIds;
    use rusqlite::types::Value;
    use std::fs;
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::thread;
    use std::time::Duration;

    const SPEC: &str = include_str!("../../../docs/spec/data/10-storage.md");

    /// The declared sizes.
    const SIZES: RowSizes = RowSizes {
        orders: 247,
        executions: 195,
        ledger_entries: 195,
        ledger_lines: 88,
        lines: 3,
    };

    /// Every reading is one millisecond later than the one before.
    struct Ticks(AtomicI64);

    impl Ticks {
        fn start() -> Arc<Self> {
            Arc::new(Self(AtomicI64::new(0)))
        }

        fn next(&self) -> i64 {
            self.0.fetch_add(1_000_000, Ordering::SeqCst)
        }
    }

    impl Clock for Ticks {
        fn ts_ns(&self) -> TsNs {
            TsNs(self.next())
        }
        fn mono_ns(&self) -> MonoNs {
            MonoNs(self.next())
        }
    }

    /// A fresh data directory under the system's temporary folder, removed at the end of the test.
    struct Temp(DataDir);

    impl Temp {
        fn new(test: &str) -> Self {
            let name = format!("intellect-measure-{}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir(&dir).unwrap();
            Self(DataDir::open(Some(&dir)).unwrap())
        }

        fn journal(&self, threshold: u32) -> StandInJournal {
            StandInJournal::start(&self.0, threshold, SIZES, 100, Ticks::start()).unwrap()
        }

        fn db(&self) -> Connection {
            Connection::open(self.0.intellect_db()).unwrap()
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.0.path());
        }
    }

    fn rows(db: &Connection, sql: &str) -> Vec<Vec<Value>> {
        let mut query = db.prepare(sql).unwrap();
        let columns = query.column_count();
        let row = query.query_map([], |row| (0..columns).map(|i| row.get(i)).collect());
        row.unwrap().map(Result::unwrap).collect()
    }

    /// Hands over the records `first` to `last`, each after the look that follows the one before.
    fn append(journal: &StandInJournal, first: u64, last: u64) {
        let (mut ids, clock) = (SeededIds::new(first), Ticks::start());
        for seq in first..=last {
            let record = StandIn::draw(seq, 560, &mut ids, &*clock).unwrap();
            assert_eq!(journal.append(record).unwrap(), seq);
            journal.wait_durable(seq).unwrap();
            journal.wait_looked(seq);
        }
    }

    /// The columns of every primary and unique key of a table.
    fn keys(db: &Connection, table: &str) -> Vec<Vec<Value>> {
        let sql = format!(
            "SELECT origin, (SELECT group_concat(name) FROM pragma_index_info(list.name)) \
             FROM pragma_index_list('{table}') AS list WHERE \"unique\" ORDER BY 1, 2"
        );
        rows(db, &sql)
    }

    #[test]
    fn the_stand_in_tables_have_the_primary_and_unique_keys_of_10() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(TABLES).unwrap();
        for (table, count) in [
            ("orders", 1),
            ("executions", 1),
            ("ledger_entries", 2),
            ("ledger_lines", 1),
        ] {
            let start = format!("CREATE TABLE {table} (");
            let (_, statement) = SPEC.split_once(&start).unwrap();
            let (statement, _) = statement.split_once("\n\n").unwrap();
            db.execute_batch(&format!("{start}{statement}")).unwrap();
            let expected = keys(&db, table);
            assert_eq!(expected.len(), count, "{table}");
            assert_eq!(keys(&db, &format!("stand_in_{table}")), expected);
        }
    }

    /// The bytes of a value as the load counts them.
    fn size(value: &Value) -> usize {
        match value {
            Value::Integer(_) => 8,
            Value::Text(text) => text.len(),
            Value::Blob(bytes) => bytes.len(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_record_has_the_declared_ids_keys_sizes_and_filler() {
        let temp = Temp::new("record");
        let mut db = write_connection(&temp.0.intellect_db()).unwrap();
        db.execute_batch(TABLES).unwrap();
        // The lowest byte first: 258 is 2, 1.
        const SEQ: u64 = 258;
        let filler = |len: usize| -> Vec<u8> {
            let repeated = [2, 1, 0, 0, 0, 0, 0, 0].repeat(len);
            repeated[..len].to_vec()
        };
        let mut ids = SeededIds::new(1);
        let record = StandIn::draw(SEQ, 10_700, &mut ids, &*Ticks::start()).unwrap();
        let tx = db.transaction().unwrap();
        record.insert(&tx, SEQ, &SIZES).unwrap();
        tx.commit().unwrap();

        // Five draws in the declared order, each with the time of its own reading of the clock.
        let mut twin = SeededIds::new(1);
        let mut draw = |n: i64| twin.draw(TsNs(n * 1_000_000)).unwrap();
        let [event, causation, correlation, order, entry] =
            [draw(0), draw(1), draw(2), draw(3), draw(4)];
        let text = |text: &str| Value::Text(text.to_owned());
        let blob = |bytes: &[u8]| Value::Blob(bytes.to_vec());
        // The SHA-256 of the 8 bytes, computed outside this program.
        let key = "fb59317b8103f19f3850f0be3fe62db1aa481a9a7b31c590e6d243e98eacd375";
        let sql = "SELECT seq, event_id, stream, stream_seq, type, schema_version, ts_ns, \
                   mono_ns, causation_id, correlation_id, lower(hex(idempotency_key)), payload \
                   FROM journal";
        let expected = [
            Value::Integer(258),
            blob(event.as_bytes()),
            text("acct:ibkr:DU1234567:paper"),
            Value::Integer(1),
            Value::Integer(127),
            Value::Integer(1),
            Value::Integer(5_000_000),
            Value::Integer(6_000_000),
            blob(causation.as_bytes()),
            blob(correlation.as_bytes()),
            text(key),
            Value::Blob(filler(10_700)),
        ];
        assert_eq!(rows(&db, sql), [expected]);

        let [event, order, entry] = [event, order, entry].map(|id| text(&id.to_string()));
        let line = |n| [entry.clone(), Value::Integer(n), Value::Blob(filler(44))];
        let expected: [(&str, usize, Vec<Vec<Value>>); 4] = [
            ("orders", 247, vec![vec![order, Value::Blob(filler(211))]]),
            (
                "executions",
                195,
                vec![vec![
                    text("ibkr"),
                    text("paper"),
                    text("DU1234567"),
                    text("00000000000000000258"),
                    Value::Integer(1),
                    Value::Blob(filler(149)),
                ]],
            ),
            (
                "ledger_entries",
                195,
                vec![vec![entry.clone(), event, Value::Blob(filler(123))]],
            ),
            (
                "ledger_lines",
                88,
                vec![line(1).to_vec(), line(2).to_vec(), line(3).to_vec()],
            ),
        ];
        for (table, bytes, expected) in expected {
            let found = rows(&db, &format!("SELECT * FROM stand_in_{table}"));
            assert_eq!(found, expected, "{table}");
            for row in found {
                assert_eq!(row.iter().map(size).sum::<usize>(), bytes, "{table}");
            }
        }
    }

    #[test]
    fn every_commit_and_checkpoint_is_seen_once_and_a_due_one_has_started_after_the_look() {
        let temp = Temp::new("seen");
        let journal = temp.journal(0);
        for (first, last) in [(1, 3), (4, 8)] {
            append(&journal, first, last);
            let seen = journal.take_seen();
            assert_eq!(seen.commits, (first..=last).collect::<Vec<_>>());
            // With the threshold 0 one is due after every commit.
            let after: Vec<u64> = seen.checkpoints.iter().map(|one| one.after).collect();
            assert_eq!(after, seen.commits);
            for checkpoint in seen.checkpoints {
                assert!(checkpoint.started < checkpoint.ended);
                let (frames, checkpointed) = checkpoint.frames.unwrap();
                assert!(frames > 0);
                assert_eq!(checkpointed, frames);
            }
        }
        journal.shutdown().unwrap();
        let stored = stored(&temp.0).unwrap();
        assert_eq!((stored.records, stored.payload_bytes), (8, 8 * 560));

        let temp = Temp::new("seen-none");
        let journal = temp.journal(u32::MAX);
        // It rests from the start.
        assert_eq!(journal.take_seen().commits, [0_u64; 0]);
        append(&journal, 1, 3);
        let seen = journal.take_seen();
        assert_eq!((seen.commits.len(), seen.checkpoints), (3, vec![]));
    }

    /// The clock of the writer. Before each reading a moment passes, in which a caller that does
    /// not wait goes on.
    struct Slow(Arc<Ticks>);

    impl Clock for Slow {
        fn ts_ns(&self) -> TsNs {
            self.0.ts_ns()
        }
        fn mono_ns(&self) -> MonoNs {
            thread::sleep(Duration::from_millis(20));
            self.0.mono_ns()
        }
    }

    #[test]
    fn the_wait_for_the_look_ends_after_the_start_of_a_due_checkpoint() {
        let temp = Temp::new("look");
        let ticks = Ticks::start();
        let clock = Arc::new(Slow(Arc::clone(&ticks)));
        let journal = StandInJournal::start(&temp.0, 0, SIZES, 100, clock).unwrap();
        for seq in 1..=3 {
            append(&journal, seq, seq);
            let looked = ticks.next();
            assert!(journal.take_seen().checkpoints[0].started < looked);
        }
    }

    #[test]
    fn a_checkpoint_is_due_with_one_frame_more_than_the_threshold_given() {
        let checkpoints = |test: &str, threshold: u32| {
            let temp = Temp::new(test);
            let journal = temp.journal(threshold);
            append(&journal, 1, 1);
            let log = temp.0.intellect_db().with_extension("db-wal");
            // A header of 32 bytes, then each page with a header of 24 bytes.
            let frames = (fs::metadata(log).unwrap().len() - 32) / (4096 + 24);
            (
                u32::try_from(frames).unwrap(),
                journal.take_seen().checkpoints.len(),
            )
        };
        let (frames, none) = checkpoints("frames", u32::MAX);
        assert_eq!(none, 0);
        assert_eq!(checkpoints("not-due", frames), (frames, 0));
        assert_eq!(checkpoints("due", frames - 1), (frames, 1));
    }

    #[test]
    fn a_checkpoint_that_a_reader_holds_back_is_seen_as_not_complete() {
        let temp = Temp::new("held");
        let journal = temp.journal(0);
        append(&journal, 1, 1);
        let mut reader = temp.db();
        let snapshot = reader.transaction().unwrap();
        assert_eq!(rows(&snapshot, "SELECT max(seq) FROM journal").len(), 1);
        append(&journal, 2, 3);
        let last = journal.take_seen().checkpoints.pop().unwrap();
        let (frames, checkpointed) = last.frames.unwrap();
        assert!(checkpointed < frames, "{checkpointed} of {frames}");
    }

    #[test]
    fn what_the_writer_tells_decides_what_was_looked_at_and_how_a_checkpoint_ended() {
        let temp = Temp::new("told");
        let mut db = write_connection(&temp.0.intellect_db()).unwrap();
        db.execute_batch(TABLES).unwrap();
        let clock = Ticks::start();
        let mut load = Load {
            sizes: SIZES,
            ear: Arc::new(Ear::new(9)),
            clock: Arc::clone(&clock) as _,
        };
        let ear = Arc::clone(&load.ear);
        let state = |ear: &Ear| {
            let state = ear.state();
            (state.looked, state.rests)
        };
        let mut ids = SeededIds::new(1);
        let mut store = |load: &mut Load, seq| {
            let record = StandIn::draw(seq, 1, &mut ids, &*Ticks::start()).unwrap();
            let tx = db.transaction().unwrap();
            load.store(&tx, seq, &record).unwrap();
            tx.commit().unwrap();
        };
        store(&mut load, 1);
        store(&mut load, 2);
        load.committed(2);
        // Not yet, also for record 1: the writer can still look.
        assert_eq!(state(&ear), (0, false));
        // It took record 3 instead.
        store(&mut load, 3);
        assert_eq!(state(&ear), (2, false));
        load.committed(3);
        load.checkpoint_starts();
        assert_eq!(state(&ear), (3, false));
        // It failed.
        load.rests();
        assert_eq!(state(&ear), (3, true));
        // None is due after record 4, and the end of the failed one stays.
        store(&mut load, 4);
        load.committed(4);
        load.rests();
        store(&mut load, 5);
        load.committed(5);
        load.checkpoint_starts();
        load.checkpoint_ends(9, 7);
        load.rests();
        store(&mut load, 6);
        load.committed(6);
        load.rests();
        assert_eq!(state(&ear), (6, true));
        let checkpoints = std::mem::take(&mut ear.state().seen.checkpoints);
        let ms = |n: i64| n * 1_000_000;
        let expected = [(3, ms(0), ms(1), None), (5, ms(3), ms(4), Some((9, 7)))];
        let expected = expected.map(|(after, started, ended, frames)| Checkpoint {
            after,
            started,
            ended,
            frames,
        });
        assert_eq!(checkpoints, expected);
        assert_eq!(ear.state().seen.commits, [2, 3, 4, 5, 6]);
        assert!(!ear.state().ended);
        drop(load);
        assert!(ear.state().ended);
    }

    #[test]
    fn nobody_waits_for_ever_when_the_writer_fails() {
        let temp = Temp::new("fails");
        let journal = temp.journal(u32::MAX);
        append(&journal, 1, 1);
        // The ids of record 1 again.
        let mut ids = SeededIds::new(1);
        let record = StandIn::draw(2, 560, &mut ids, &*Ticks::start()).unwrap();
        journal.append(record).unwrap();
        assert!(journal.wait_durable(2).is_err());
        journal.wait_looked(2);
        assert_eq!(journal.take_seen().commits, [1]);
        assert!(journal.shutdown().is_err());
    }

    #[test]
    fn the_settings_are_those_of_the_write_connection() {
        let temp = Temp::new("settings");
        let journal = temp.journal(0);
        let full = if cfg!(target_os = "macos") { "1" } else { "0" };
        let expected = [
            ("journal_mode", "wal"),
            ("synchronous", "2"),
            ("fullfsync", full),
            ("foreign_keys", "1"),
            ("wal_autocheckpoint", "0"),
            // Without a limit SQLite never cuts the log, so its size at the end is its largest.
            ("journal_size_limit", "-1"),
            ("page_size", "4096"),
        ];
        let expected = expected.map(|(name, value)| (name, value.to_owned()));
        assert_eq!(journal.settings(), expected);
        assert_eq!(sqlite_version().split('.').count(), 3);
    }

    #[test]
    fn what_is_stored_is_counted_table_by_table() {
        let temp = Temp::new("stored");
        let journal = temp.journal(u32::MAX);
        let empty = stored(&temp.0).unwrap();
        assert_eq!((empty.records, empty.payload_bytes), (0, 0));
        append(&journal, 1, 2);
        // No two tables have the same number of rows.
        temp.db()
            .execute_batch(
                "DELETE FROM stand_in_orders; \
                 DELETE FROM stand_in_executions WHERE native_exec_id LIKE '%1'",
            )
            .unwrap();
        let found = stored(&temp.0).unwrap();
        let pages = rows(&temp.db(), "PRAGMA page_count");
        let expected = Stored {
            database_bytes: found.database_bytes,
            records: 2,
            payload_bytes: 1_120,
            orders: 0,
            executions: 1,
            ledger_entries: 2,
            ledger_lines: 6,
        };
        assert_eq!(found, expected);
        let bytes = i64::try_from(found.database_bytes).unwrap();
        assert_eq!(pages, [[Value::Integer(bytes / 4096)]]);
    }

    #[test]
    fn each_check_finds_what_it_is_made_for() {
        let temp = Temp::new("checks");
        let journal = temp.journal(u32::MAX);
        append(&journal, 1, 2);
        journal.shutdown().unwrap();
        assert_eq!(CHECKS, ["quick_check", "integrity_check"]);
        for name in CHECKS {
            check(&temp.0, name).unwrap();
        }
        // The entries of the index are no longer those that its definition asks for.
        let change = |from: &str, to: &str, name: &str| {
            let sql = format!(
                "PRAGMA writable_schema = ON; UPDATE sqlite_schema \
                 SET sql = replace(sql, '{from}', '{to}') WHERE name = '{name}'"
            );
            temp.db().execute_batch(&sql).unwrap();
        };
        change("(idempotency_key)", "(event_id)", "journal_idempotency");
        check(&temp.0, "quick_check").unwrap();
        let error = check(&temp.0, "integrity_check").unwrap_err();
        assert!(matches!(error, IntegrityError::Damaged(_)), "{error:?}");

        temp.db()
            .execute_batch("CREATE TABLE odd (value); INSERT INTO odd VALUES (NULL)")
            .unwrap();
        change("(value)", "(value NOT NULL)", "odd");
        assert_damaged(&temp, "quick_check", "NULL value in odd.value");
    }

    fn assert_damaged(temp: &Temp, name: &str, expected: &str) {
        let error = check(&temp.0, name).unwrap_err();
        let is_so = matches!(&error, IntegrityError::Damaged(found) if found == expected);
        assert!(is_so, "{name}: {error:?}");
    }

    #[test]
    fn each_check_finds_a_value_that_a_check_of_the_schema_forbids() {
        let temp = Temp::new("forbidden");
        temp.journal(0).shutdown().unwrap();
        let sql = "PRAGMA ignore_check_constraints = ON; \
                   INSERT INTO config_effective VALUES ('a', '1', '2', 2, 'HOT')";
        temp.db().execute_batch(sql).unwrap();
        for name in CHECKS {
            assert_damaged(&temp, name, "CHECK constraint failed in config_effective");
        }
    }
}
