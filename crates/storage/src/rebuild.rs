//! Rebuilds `intellect.db` from its journal alone and compares every table (10 §4, T-A-007).

use crate::journal::{RecordError, STORED_ROWS, checked_row, wal_checkpoint};
use crate::open::{OpenError, write_connection};
use crate::paths::DataDir;
use crate::projection::project;
use crate::read::read_connection;
use intellect_core::event::Record;
use intellect_core::id::PayloadHash;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, Transaction};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

/// The engine opens no file of this name, so it cannot be taken for a live one.
pub(crate) const FILE: &str = "intellect-rebuilt.db";

/// What a rebuild that came to its end has found.
#[derive(Debug)]
pub struct Rebuilt {
    /// The new file. It stays, and the caller decides what becomes of it.
    pub file: PathBuf,
    /// Every table of the two files, the journal among them, in the order of the names.
    pub tables: Vec<TableHashes>,
}

/// The hash of one table in each file, `None` where the file does not have the table.
#[derive(Debug)]
pub struct TableHashes {
    pub table: String,
    pub live: Option<PayloadHash>,
    pub rebuilt: Option<PayloadHash>,
}

impl TableHashes {
    pub fn are_equal(&self) -> bool {
        self.live == self.rebuilt
    }
}

/// Copies the journal of `intellect.db` into a new file in `folder`, replays it there through the
/// projection of the writer and compares the tables. The live file is only read, as it is at one
/// moment, while the writer can go on. After an error the file it made is gone.
///
/// The folder needs about twice the size of the database for a time: every row is in the
/// write-ahead log of the new file before it is in the file itself.
pub fn rebuild(dir: &DataDir, folder: &Path) -> Result<Rebuilt, RebuildError> {
    rebuild_with(dir, folder, project)
}

fn rebuild_with(
    dir: &DataDir,
    folder: &Path,
    project: impl FnMut(&Transaction, &Record) -> rusqlite::Result<()>,
) -> Result<Rebuilt, RebuildError> {
    let mut live = read_connection(&dir.intellect_db()).map_err(RebuildError::LiveNotOpened)?;
    // Its first read fixes what every later one sees.
    let live = live.transaction().map_err(RebuildError::Live)?;
    let version = schema_version(&live).map_err(RebuildError::Live)?;

    let file = folder.join(FILE);
    if let Err(error) = File::create_new(&file) {
        return Err(RebuildError::NotCreated(file, error));
    }
    match rebuild_into(&file, &live, version, project) {
        Ok(tables) => Ok(Rebuilt { file, tables }),
        Err(error) => {
            // The connection is closed. The caller gets the first error: if the file stays, the
            // next rebuild refuses it.
            for suffix in ["", "-wal", "-shm", "-journal"] {
                let mut path = file.clone().into_os_string();
                path.push(suffix);
                let _ = fs::remove_file(path);
            }
            Err(error)
        }
    }
}

fn rebuild_into(
    file: &Path,
    live: &Transaction,
    live_version: i64,
    mut project: impl FnMut(&Transaction, &Record) -> rusqlite::Result<()>,
) -> Result<Vec<TableHashes>, RebuildError> {
    let mut new = write_connection(file).map_err(RebuildError::NewNotOpened)?;
    let build = schema_version(&new).map_err(RebuildError::New)?;
    if live_version != build {
        return Err(RebuildError::OtherSchema {
            live: live_version,
            build,
        });
    }
    let tx = new.transaction().map_err(RebuildError::New)?;
    replay(live, &tx, &mut project)?;
    tx.commit().map_err(RebuildError::New)?;
    // Until here the rows are only in the write-ahead log. The close would move them into the file
    // too, but it does not report an error.
    wal_checkpoint(&new, "TRUNCATE").map_err(RebuildError::New)?;

    let live = table_hashes(live).map_err(RebuildError::Live)?;
    let new = table_hashes(&new).map_err(RebuildError::New)?;
    let names: BTreeSet<&String> = live.keys().chain(new.keys()).collect();
    let compared = names.into_iter().map(|table| TableHashes {
        table: table.clone(),
        live: live.get(table).copied(),
        rebuilt: new.get(table).copied(),
    });
    Ok(compared.collect())
}

/// Copies the journal row by row and never holds more than one. Each row is applied before the
/// next is read, as in the writer.
fn replay(
    live: &Transaction,
    new: &Transaction,
    mut project: impl FnMut(&Transaction, &Record) -> rusqlite::Result<()>,
) -> Result<(), RebuildError> {
    let mut query = live.prepare(STORED_ROWS).map_err(RebuildError::Live)?;
    let mut rows = query.query([]).map_err(RebuildError::Live)?;
    while let Some(row) = rows.next().map_err(RebuildError::Live)? {
        let seq = row.get(0).map_err(RebuildError::Live)?;
        let replayed = checked_row(row, |stored| {
            let record = stored
                .record()
                .map_err(|error| RebuildError::NotARecord { seq, error })?;
            stored
                .insert(new)
                .and_then(|()| project(new, &record))
                .map_err(|error| RebuildError::NotReplayed { seq, error })
        });
        replayed
            .map_err(|error| RebuildError::RowNotRead { seq, error })?
            .ok_or(RebuildError::Checksum { seq })??;
    }
    Ok(())
}

fn schema_version(db: &Connection) -> rusqlite::Result<i64> {
    db.pragma_query_value(None, "user_version", |row| row.get(0))
}

/// The list of the tables comes from the file, so a table of a later migration is in it. Only the
/// tables that SQLite keeps for itself are left out.
fn table_hashes(db: &Connection) -> rusqlite::Result<BTreeMap<String, PayloadHash>> {
    let sql = "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT GLOB 'sqlite_*'";
    let mut query = db.prepare(sql)?;
    let names = query.query_map([], |row| row.get::<_, String>(0))?;
    names
        .map(|name| {
            let name = name?;
            let hash = table_hash(db, &name)?;
            Ok((name, hash))
        })
        .collect()
}

/// Each row is hashed together with the hash of the rows before it, so only one is in memory. The
/// rows are in the order of their values, first column first: where they lie in the file does not
/// count.
fn table_hash(db: &Connection, table: &str) -> rusqlite::Result<PayloadHash> {
    let all = format!("SELECT * FROM \"{}\"", table.replace('"', "\"\""));
    let columns = db.prepare(&all)?.column_count();
    let order: Vec<String> = (1..=columns).map(|column| column.to_string()).collect();
    let mut query = db.prepare(&format!("{all} ORDER BY {}", order.join(", ")))?;
    let mut rows = query.query([])?;
    let mut hash = PayloadHash::of(&[]);
    while let Some(row) = rows.next()? {
        let mut bytes = hash.as_bytes().to_vec();
        for column in 0..columns {
            add_value(&mut bytes, row.get_ref(column)?);
        }
        hash = PayloadHash::of(&bytes);
    }
    Ok(hash)
}

/// The type of the value, its length where that can differ, and the value. So two different
/// rows never have the same bytes.
fn add_value(bytes: &mut Vec<u8>, value: ValueRef) {
    let (kind, length, value): (u8, Option<usize>, &[u8]) = match value {
        ValueRef::Null => (0, None, &[]),
        ValueRef::Integer(value) => (1, None, &value.to_be_bytes()),
        ValueRef::Real(value) => (2, None, &value.to_be_bytes()),
        ValueRef::Text(value) => (3, Some(value.len()), value),
        ValueRef::Blob(value) => (4, Some(value.len()), value),
    };
    bytes.push(kind);
    bytes.extend(length.iter().flat_map(|length| length.to_be_bytes()));
    bytes.extend(value);
}

#[derive(Debug)]
pub enum RebuildError {
    LiveNotOpened(OpenError),
    /// A read of the live file failed.
    Live(rusqlite::Error),
    /// The new file exists already, or the system did not create it.
    NotCreated(PathBuf, io::Error),
    NewNotOpened(OpenError),
    New(rusqlite::Error),
    /// The live file does not have the schema of this build, so the tables cannot be compared.
    OtherSchema {
        live: i64,
        build: i64,
    },
    /// A field of the journal row holds a value that the writer never stores.
    RowNotRead {
        seq: i64,
        error: rusqlite::Error,
    },
    /// The fields of the row do not give the checksum that is stored with them.
    Checksum {
        seq: i64,
    },
    /// The row is not a record of this build.
    NotARecord {
        seq: i64,
        error: RecordError,
    },
    /// The new file did not take the row or its projection.
    NotReplayed {
        seq: i64,
        error: rusqlite::Error,
    },
}

impl fmt::Display for RebuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LiveNotOpened(error) => write!(f, "the live file: {error}"),
            Self::Live(error) => write!(f, "cannot read the live file: {error}"),
            Self::NotCreated(file, error) => {
                write!(f, "cannot create \"{}\": {error}", file.display())
            }
            Self::NewNotOpened(error) => write!(f, "the new file: {error}"),
            Self::New(error) => write!(f, "the new file failed: {error}"),
            Self::OtherSchema { live, build } => write!(
                f,
                "the live file has schema version {live}, and this build has {build}"
            ),
            Self::RowNotRead { seq, error } => {
                write!(f, "journal row {seq} cannot be read: {error}")
            }
            Self::Checksum { seq } => write!(f, "the checksum of journal row {seq} is wrong"),
            Self::NotARecord { seq, error } => {
                write!(f, "journal row {seq} is not a record: {error}")
            }
            Self::NotReplayed { seq, error } => {
                write!(f, "journal row {seq} cannot be replayed: {error}")
            }
        }
    }
}

impl std::error::Error for RebuildError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::{CHECKPOINT_THRESHOLD, JournalError, JournalWriter, Row};
    use crate::open::MAIN;
    use crate::projection::testing::trading::{
        acked, bought, created, exec, exposure, external, filled, order_fill, order_id, planned,
        position, px, terms, usd,
    };
    use crate::projection::testing::{examples, id, record};
    use intellect_core::event::{
        BrokerFact, ConfigCause, ConfigChange, ConfigVersionApplied, Event, ExecutionConfirmed,
        ExecutionCorrected, OrderCancelled, OrderReplaceRequested, OrderUnknown, ReconcileMismatch,
        ReconcileResolved, RiskReservationReleased, Stream, UpdateStateChanged, WaitsFor,
    };
    use intellect_core::id::{EventId, IdempotencyKey, TradeId};
    use intellect_core::num::Qty;
    use intellect_core::time::{MonoNs, TsNs};
    use intellect_core::trading_types::{AckOutcome, OrderState, UnknownCause, WorkingState};
    use rusqlite::config::DbConfig;
    use std::num::NonZeroU32;
    use std::time::Duration;

    /// A fresh data directory under the system's temporary folder, removed at the end of the test.
    struct Temp(DataDir);

    impl Temp {
        fn new(test: &str) -> Self {
            let name = format!("intellect-rebuild-{}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir(&dir).unwrap();
            let temp = Self(DataDir::open(Some(&dir)).unwrap());
            fs::create_dir(temp.folder()).unwrap();
            temp
        }

        /// Where the new files go.
        fn folder(&self) -> PathBuf {
            self.0.path().join("new")
        }

        /// A directory whose journal has the versions 1 to `last`. No connection is open.
        fn with_versions(test: &str, last: u64) -> Self {
            let temp = Self::new(test);
            let writer = temp.writer();
            for record in versions(last) {
                writer.append(record).unwrap();
            }
            writer.shutdown().unwrap();
            temp
        }

        fn writer(&self) -> JournalWriter {
            JournalWriter::start(&self.0, CHECKPOINT_THRESHOLD).unwrap()
        }

        /// Appends the events from this record on and ends the writer.
        fn write(&self, first: u64, events: Vec<Event>) -> Result<(), JournalError> {
            let writer = self.writer();
            for (seq, event) in (first..).zip(events) {
                writer.append(record(seq, event)).unwrap();
            }
            writer.shutdown()
        }

        fn new_file(&self) -> PathBuf {
            self.folder().join("intellect-rebuilt.db")
        }

        /// Changes the live file behind the writer's back.
        fn tamper(&self, sql: &str) {
            let db = Connection::open(self.0.intellect_db()).unwrap();
            db.execute_batch(sql).unwrap();
        }

        /// The names of all tables and of those that differ. The new file is removed.
        fn compare(&self) -> [Vec<String>; 2] {
            let rebuilt = rebuild(&self.0, &self.folder()).unwrap();
            fs::remove_file(self.new_file()).unwrap();
            names(&rebuilt)
        }

        /// The message of a rebuild that fails and leaves no file.
        fn error(&self) -> String {
            let error = rebuild(&self.0, &self.folder()).unwrap_err();
            assert_eq!(self.new_files(), 0);
            error.to_string()
        }

        fn new_files(&self) -> usize {
            fs::read_dir(self.folder()).unwrap().count()
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.0.path());
        }
    }

    const TABLES: [&str; 30] = [
        "alert_inbox",
        "allocations",
        "broker_positions",
        "config_audit",
        "config_effective",
        "config_receipts",
        "config_versions",
        "decisions",
        "definition_refs",
        "definition_versions",
        "definitions",
        "evaluation_plans",
        "executions",
        "exposure_reservations",
        "journal",
        "ledger_entries",
        "ledger_lines",
        "lots",
        "mode_state",
        "native_host_ids",
        "native_order_ids",
        "order_contract_refs",
        "orders",
        "owner_profile",
        "plan_members",
        "receipts",
        "shield_state",
        "trade_windows",
        "trades",
        "update_state",
    ];
    const NONE: [&str; 0] = [];

    fn names(rebuilt: &Rebuilt) -> [Vec<String>; 2] {
        let all = rebuilt.tables.iter();
        let different = all.clone().filter(|table| !table.are_equal());
        [
            all.map(|table| table.table.clone()).collect(),
            different.map(|table| table.table.clone()).collect(),
        ]
    }

    /// The records of the versions 1 to `last`. `backups.keep` never waits. `window` waits, then
    /// another value replaces the one that waits, then a value takes effect, and so on; `port`
    /// waits from its first line on, and each later one replaces the value that waits.
    fn versions(last: u64) -> Vec<Record> {
        let mut waiting = BTreeSet::new();
        let mut record = |number: u64| {
            let (field, waits_for) = match number % 5 {
                0 => ("window", WaitsFor::NextFlat),
                1 => ("window", WaitsFor::Restart),
                2 => ("window", WaitsFor::Nothing),
                3 => ("port", WaitsFor::Restart),
                _ => ("backups.keep", WaitsFor::Nothing),
            };
            let old_was_waiting = waiting.contains(field);
            if waits_for == WaitsFor::Nothing {
                waiting.remove(field);
            } else {
                waiting.insert(field);
            }
            let id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000 + u128::from(number);
            Record {
                event_id: EventId::from_bytes(id.to_be_bytes()).unwrap(),
                stream: Stream::Config,
                ts_ns: TsNs(i64::try_from(number).unwrap() * 10),
                mono_ns: MonoNs(-5),
                causation_id: None,
                correlation_id: None,
                idempotency_key: IdempotencyKey::of(&number.to_be_bytes()),
                event: Event::ConfigVersionApplied(ConfigVersionApplied {
                    number,
                    body: format!(r#"{{"value":{number}}}"#),
                    cause: ConfigCause::OwnerEdit,
                    changes: vec![ConfigChange {
                        field: field.to_owned(),
                        old: (number - 1).to_string(),
                        new: number.to_string(),
                        reason: number.is_multiple_of(7).then(|| "why".to_owned()),
                        waits_for,
                        old_was_waiting,
                    }],
                }),
            }
        };
        (1..=last).map(&mut record).collect()
    }

    /// The record that this build is installed. Its id has bytes of the key in it.
    fn installed(build: &str) -> Record {
        let key = UpdateStateChanged::installed_key(build);
        let mut id = [0x80; 16];
        id[..6].copy_from_slice(&key.as_bytes()[..6]);
        id[6] = 0x70;
        let build = build.to_owned();
        Record {
            event_id: EventId::from_bytes(id).unwrap(),
            stream: Stream::System,
            idempotency_key: key,
            event: Event::UpdateStateChanged(UpdateStateChanged::Installed { build }),
            ..versions(1).remove(0)
        }
    }

    fn texts(db: &Connection, sql: &str) -> Vec<String> {
        let mut query = db.prepare(sql).unwrap();
        let texts = query.query_map([], |row| row.get(0)).unwrap();
        texts.map(Result::unwrap).collect()
    }

    #[test]
    fn t_a_007_the_journal_alone_restores_every_table_and_one_changed_value_is_found() {
        let temp = Temp::with_versions("fixture", 1000);
        let writer = temp.writer();
        // Numbers, so that the loop below can change one like every other value.
        for build in ["7", "8"] {
            writer.append(installed(build)).unwrap();
        }
        writer.shutdown().unwrap();
        let before = fs::read(temp.0.intellect_db()).unwrap();
        let rebuilt = rebuild(&temp.0, &temp.folder()).unwrap();
        assert_eq!(names(&rebuilt), [TABLES.to_vec(), NONE.to_vec()]);
        assert!(fs::read(temp.0.intellect_db()).unwrap() == before);

        // The new file is complete by itself, and no compared table is empty.
        assert_eq!(rebuilt.file, temp.new_file());
        assert_eq!(temp.new_files(), 1);
        let new = Connection::open(&rebuilt.file).unwrap();
        let sql = "SELECT concat_ws(' ', field, in_force, waiting, version, waits_for) \
                   FROM config_effective ORDER BY field";
        let waiting = ["port 2 998 998 RESTART", "window 999 1000 1000 NEXT_FLAT"];
        assert_eq!(texts(&new, sql), waiting);
        for (table, count) in [
            ("config_audit", "1000"),
            ("config_versions", "1000"),
            ("journal", "1002"),
        ] {
            let rows = texts(&new, &format!("SELECT format('%d', count(*)) FROM {table}"));
            assert_eq!(rows, [count], "{table}");
        }
        let sql = "SELECT installed_build FROM update_state";
        assert_eq!(texts(&new, sql), ["8"]);
        drop(new);
        fs::remove_file(rebuilt.file).unwrap();

        for (table, column, row) in [
            ("config_versions", "ts_ns", "version = 500"),
            ("config_audit", "old_value", "version = 500"),
            ("config_effective", "in_force", "field = 'port'"),
            ("update_state", "installed_build", "id = 1"),
        ] {
            let change = |by| {
                temp.tamper(&format!(
                    "UPDATE {table} SET {column} = {column} + {by} WHERE {row}"
                ));
            };
            change(1);
            assert_eq!(temp.compare()[1], [table]);
            change(-1);
        }
        assert_eq!(temp.compare()[1], NONE);
        temp.tamper("DROP TRIGGER journal_no_update; UPDATE journal SET ts_ns = 1 WHERE seq = 500");
        assert_eq!(temp.error(), "the checksum of journal row 500 is wrong");
    }

    #[test]
    fn t_a_007_every_table_has_a_row_that_comes_back_and_a_change_in_each_is_found() {
        let temp = Temp::with_versions("all-tables", 5);
        let writer = temp.writer();
        writer.append(installed("7")).unwrap();
        for (seq, event) in (7..).zip(examples()) {
            writer.append(record(seq, event)).unwrap();
        }
        writer.shutdown().unwrap();
        assert_eq!(temp.compare(), [TABLES.to_vec(), NONE.to_vec()]);

        let whole = fs::read(temp.0.intellect_db()).unwrap();
        for table in TABLES {
            let db = Connection::open(temp.0.intellect_db()).unwrap();
            let mut changes = texts(
                &db,
                "SELECT format('DROP TRIGGER %s', name) FROM sqlite_schema WHERE type = 'trigger'",
            );
            changes.push("PRAGMA ignore_check_constraints = 1".to_owned());
            db.execute_batch(&changes.join(";")).unwrap();
            let last_column = format!(
                "SELECT format('UPDATE {table} SET %s = 99', name) \
                 FROM pragma_table_info('{table}') ORDER BY cid DESC LIMIT 1"
            );
            let changed = db.execute(&texts(&db, &last_column)[0], []).unwrap();
            assert!(changed > 0, "{table} is empty");
            drop(db);
            if table == "journal" {
                assert_eq!(temp.error(), "the checksum of journal row 1 is wrong");
            } else {
                assert_eq!(temp.compare()[1], [table]);
            }
            fs::write(temp.0.intellect_db(), &whole).unwrap();
        }
    }

    /// The venue can report an execution before the engine knows its order. No commit fails for
    /// that, and the journal gives the same row again.
    #[test]
    fn t_fsm_243_an_execution_that_waited_for_its_order_is_one_row_live_and_rebuilt() {
        let waits = |correction| {
            Event::ExecutionConfirmed(ExecutionConfirmed {
                fact: BrokerFact::Unmatched(bought(exec("E1", correction), 4, 400)),
                trade_id: None,
            })
        };
        let taken = |correction, qty: u32| {
            let order = order_fill(OrderState::Partial, qty, Some(px(400)), 0);
            filled(bought(exec("E1", correction), qty.into(), 400), order)
        };
        let known = Event::ExecutionConfirmed(taken(1, 4));
        let corrected = Event::ExecutionCorrected(ExecutionCorrected {
            now: taken(2, 3),
            corrects: NonZeroU32::MIN,
        });
        let outside = TradeId::from_bytes(id(0x12)).unwrap();
        let outside = Event::TradePlanned(external(outside));
        let is_decision = |event: &Event| matches!(event, Event::DecisionRecorded(_));
        let decision = examples().into_iter().find(is_decision).unwrap();
        let first = "1 4 21 11 40";
        let second = "2 3 21 11 50 corrects 1";
        for (test, events, rows) in [
            ("one", vec![waits(1), known.clone()], vec![first]),
            (
                "corrected",
                vec![waits(1), waits(2), known.clone(), corrected.clone()],
                vec![first, second],
            ),
            (
                "external",
                vec![waits(1), outside, known.clone()],
                vec![first],
            ),
            // Only the correction waited, because it came with another id of the order.
            (
                "only-corrected",
                vec![known.clone(), waits(2), corrected],
                vec![first, second],
            ),
        ] {
            let temp = Temp::new(&format!("waited-{test}"));
            let order = vec![
                decision.clone(),
                Event::TradePlanned(planned()),
                Event::OrderCreated(created()),
            ];
            temp.write(1, [order, events].concat()).unwrap();
            let found = || {
                let db = Connection::open(temp.0.intellect_db()).unwrap();
                let sql = "SELECT concat_ws(' ', correction_seq, qty, substr(order_id, -2), \
                           substr(trade_id, -2), ts_ns, 'corrects ' || corrects_seq) \
                           FROM executions ORDER BY correction_seq";
                texts(&db, sql)
            };
            assert_eq!(found(), rows, "{test}");
            assert_eq!(temp.compare(), [TABLES.to_vec(), NONE.to_vec()], "{test}");

            // A second order for it is a mistake of the engine.
            let error = temp.write(20, vec![known.clone()]).unwrap_err().to_string();
            let expected = "the journal commit failed: the order of execution E1, correction 1, \
                            is known already";
            assert_eq!(error, expected);
            assert_eq!(found(), rows, "{test}");
            assert_eq!(temp.compare()[1], NONE, "{test}");
        }
    }

    /// What an order holds comes from its earlier records too. They count after every restart, and
    /// the rebuild finds the same: an open change, an end that a correction takes back, and a fill
    /// that proves it wrong.
    #[test]
    fn t_a_007_what_an_order_in_doubt_holds_is_the_same_after_a_restart_and_rebuilt() {
        let in_doubt = |counted_qty, left: i128| {
            Event::OrderUnknown(OrderUnknown {
                order_id: order_id(),
                cause: UnknownCause::Restarted,
                owner_acknowledged: false,
                host_ids: vec![],
                counted_qty,
                reservation: usd(left * 400),
            })
        };
        let fills = |state, native, qty: u32, all, left| {
            let order = order_fill(state, all, Some(px(400)), left);
            Event::ExecutionConfirmed(filled(bought(exec(native, 1), qty.into(), 400), order))
        };
        let unknown = OrderState::Unknown(UnknownCause::Restarted);
        let is_decision = |event: &Event| matches!(event, Event::DecisionRecorded(_));
        let decision = examples().into_iter().find(is_decision).unwrap();
        let begin = vec![
            decision,
            Event::TradePlanned(planned()),
            Event::OrderCreated(created()),
            acked(
                AckOutcome::Works(WorkingState::Acked),
                terms(10, 400),
                "",
                4_000,
            ),
        ];
        let change = Event::OrderReplaceRequested(OrderReplaceRequested {
            order_id: order_id(),
            terms: terms(12, 400),
            mark: None,
            reservation: usd(4_800),
            adds_exposure: Some(true),
        });
        let corrected = Event::ExecutionCorrected(ExecutionCorrected {
            now: filled(
                bought(exec("E1", 2), 2, 400),
                order_fill(OrderState::Cancelled, 2, Some(px(400)), 0),
            ),
            corrects: NonZeroU32::MIN,
        });
        let cancelled = Event::OrderCancelled(OrderCancelled {
            order_id: order_id(),
            venue_code: None,
            venue_text: None,
            host_ids: vec![],
        });
        let released = RiskReservationReleased {
            order_id: order_id(),
        };
        let temp = Temp::new("in-doubt");
        let mut next = 1;
        // Each line is a start of the engine of its own.
        for (events, expected) in [
            (begin, "10 HELD"),
            (vec![change], "12 HELD"),
            (vec![in_doubt(10, 12)], "12 HELD"),
            (vec![fills(unknown, "E1", 4, 4, 8)], "8 HELD"),
            (
                vec![cancelled, Event::RiskReservationReleased(released)],
                "8 RELEASED",
            ),
            (vec![corrected], "10 RELEASED"),
            (vec![in_doubt(4, 10)], "10 HELD"),
            (vec![fills(unknown, "E2", 3, 5, 7)], "7 HELD"),
        ] {
            let count = u64::try_from(events.len()).unwrap();
            temp.write(next, events).unwrap();
            next += count;
            let db = Connection::open(temp.0.intellect_db()).unwrap();
            let sql = "SELECT concat_ws(' ', qty, state) FROM exposure_reservations";
            assert_eq!(texts(&db, sql), [expected]);
            drop(db);
            assert_eq!(
                temp.compare(),
                [TABLES.to_vec(), NONE.to_vec()],
                "{expected}"
            );
        }
    }

    /// The row of a position can begin with what the journal says of it, so the rebuild has to find
    /// the same.
    #[test]
    fn a_mismatch_before_the_first_position_is_marked_live_and_rebuilt() {
        let differs = Event::ReconcileMismatch(ReconcileMismatch {
            exposure: exposure(),
            broker_qty: None,
            ledger_qty: Qty::new(4),
            allocated_qty: Qty::new(4),
        });
        let agrees = Event::ReconcileResolved(ReconcileResolved {
            exposure: exposure(),
        });
        let holding = Some(exposure().holding);
        let named = Event::BrokerPositionObserved(position(holding, "735184421", 4));
        for (test, events, reconciling) in [
            ("differs", vec![differs.clone(), named.clone()], "1"),
            ("agrees", vec![differs, agrees, named], "0"),
        ] {
            let temp = Temp::new(&format!("mismatch-{test}"));
            temp.write(1, events).unwrap();
            let db = Connection::open(temp.0.intellect_db()).unwrap();
            let sql = "SELECT CAST(reconciling AS TEXT) FROM broker_positions";
            assert_eq!(texts(&db, sql), [reconciling]);
            assert_eq!(temp.compare(), [TABLES.to_vec(), NONE.to_vec()], "{test}");
        }
    }

    /// The rows and the tables are the literal ones of the first released build, so this fails when
    /// a later build reads them in another way.
    #[test]
    fn a_journal_of_the_first_build_still_gives_the_same_tables() {
        let temp = Temp::new("first-build");
        // Opening it makes the tables.
        temp.writer().shutdown().unwrap();
        let payloads: [&[u8]; 3] = [
            b"\x01\x07{\"a\":1}\x00\x00",
            b"\x02\x07{\"a\":2}\x01\x02\x01a\x011\x012\x00\x00\x00\
              \x01b\x013\x014\x01\x03why\x01\x00",
            b"\x03\x07{\"a\":3}\x01\x01\x01b\x014\x015\x00\x02\x01",
        ];
        let mut live = Connection::open(temp.0.intellect_db()).unwrap();
        let tx = live.transaction().unwrap();
        for (seq, payload) in (1..).zip(payloads) {
            let id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000 + u128::from(seq);
            let row = Row {
                seq,
                event_id: &id.to_be_bytes(),
                stream: "config",
                stream_seq: seq,
                event_type: 1,
                schema_version: 1,
                ts_ns: 7,
                mono_ns: -5,
                causation_id: None,
                correlation_id: None,
                idempotency_key: &[9; 32],
                payload,
            };
            row.insert(&tx).unwrap();
        }
        tx.commit().unwrap();
        // The hashes were computed outside this program with `shasum -a 256`.
        temp.tamper(
            r#"INSERT INTO config_versions VALUES
                 (1, '015abd7f5cc57a2dd94b7590f04ad8084273905ee33ec5cebeae62276a97f862',
                  '{"a":1}', 'DEFAULTS', 7),
                 (2, '7e8059f495589fcd981232cc11d00b00da3802c01d688fa1cf1f6bed6e5bb33c',
                  '{"a":2}', 'OWNER_EDIT', 7),
                 (3, '70778ce01ad8d1a82c80a3500bee476f34651238edeb936c4a7b0161b1395169',
                  '{"a":3}', 'OWNER_EDIT', 7);
               INSERT INTO config_audit VALUES
                 (2, 'a', '1', '2', 7, NULL, NULL, 0),
                 (2, 'b', '3', '4', 7, 'why', 'NEXT_FLAT', 0),
                 (3, 'b', '4', '5', 7, NULL, 'RESTART', 1);
               INSERT INTO config_effective VALUES ('b', '3', '5', 3, 'RESTART')"#,
        );
        assert_eq!(temp.compare()[1], NONE);
    }

    #[test]
    fn the_live_file_is_read_as_it_was_at_one_moment_while_the_writer_commits() {
        let temp = Temp::with_versions("moment", 3);
        let writer = temp.writer();
        let mut later = versions(5).into_iter().skip(3);
        let rebuilt = rebuild_with(&temp.0, &temp.folder(), |tx, record| {
            // The live file gets a version while the new one gets its first and its second.
            if let Some(record) = later.next() {
                let seq = writer.append(record).unwrap();
                writer.wait_durable(seq).unwrap();
            }
            project(tx, record)
        });
        assert_eq!(names(&rebuilt.unwrap())[1], NONE);
        assert_eq!(writer.durable_seq(), 5);
        let new = Connection::open(temp.new_file()).unwrap();
        let sql = "SELECT format('%d', version) FROM config_versions";
        assert_eq!(texts(&new, sql), ["1", "2", "3"]);
    }

    #[test]
    fn every_table_of_either_file_is_compared_and_none_of_sqlite_itself() {
        let temp = Temp::with_versions("tables", 3);
        temp.tamper("ANALYZE");
        assert_eq!(temp.compare(), [TABLES.to_vec(), NONE.to_vec()]);
        // As if a later migration had added it, here on one side only. It has no row.
        temp.tamper("CREATE TABLE \"a \"\"later\"\" one\" (value)");
        let [all, different] = temp.compare();
        assert_eq!(all.len(), TABLES.len() + 1);
        assert_eq!(different, ["a \"later\" one"]);
        temp.tamper("DROP TABLE \"a \"\"later\"\" one\"; DROP TABLE config_effective");
        assert_eq!(temp.compare()[1], ["config_effective"]);
    }

    #[test]
    fn a_new_file_whose_journal_is_not_the_live_one_is_found() {
        let temp = Temp::with_versions("journal", 1);
        let rebuilt = rebuild_with(&temp.0, &temp.folder(), |tx, record| {
            project(tx, record)?;
            let sql = "INSERT INTO journal SELECT 2, x'01', stream, 2, type, schema_version, \
                       ts_ns, mono_ns, NULL, NULL, idempotency_key, payload, crc32c FROM journal";
            tx.execute(sql, []).map(|_| ())
        });
        assert_eq!(names(&rebuilt.unwrap())[1], ["journal"]);
    }

    #[test]
    fn a_row_that_cannot_be_replayed_is_an_error_that_names_its_seq() {
        let key = [9; 32];
        let id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0009_u128.to_be_bytes();
        let row = Row {
            seq: 4,
            event_id: &id,
            stream: "config",
            stream_seq: 4,
            event_type: 1,
            schema_version: 1,
            ts_ns: 5,
            mono_ns: 6,
            causation_id: None,
            correlation_id: None,
            idempotency_key: &key,
            // Version 9, an empty body, DEFAULTS and no change line.
            payload: &[9, 0, 0, 0],
        };
        for (name, row, message) in [
            (
                "type",
                Row {
                    event_type: 0,
                    ..row
                },
                "is not a record: no event type has the number 0",
            ),
            (
                "version",
                Row {
                    schema_version: 2,
                    ..row
                },
                "is not a record: ConfigVersionApplied has no schema version 2",
            ),
            (
                "left-over",
                Row {
                    payload: &[4, 0, 0, 0, 7],
                    ..row
                },
                "is not a record: the payload has 1 bytes left over",
            ),
            (
                "contradiction",
                row,
                "cannot be replayed: configuration version 9 does not follow 3",
            ),
        ] {
            let temp = Temp::with_versions(&format!("row-{name}"), 3);
            let mut live = Connection::open(temp.0.intellect_db()).unwrap();
            let tx = live.transaction().unwrap();
            row.insert(&tx).unwrap();
            tx.commit().unwrap();
            assert_eq!(temp.error(), format!("journal row 4 {message}"));
        }

        let temp = Temp::with_versions("row-value", 3);
        temp.tamper(
            "DROP TRIGGER journal_no_update; UPDATE journal SET seq = -1, type = 70000 \
             WHERE seq = 2",
        );
        let error = temp.error();
        let start = "journal row -1 cannot be read: ";
        assert!(error.starts_with(start), "{error}");
        assert!(error.len() > start.len(), "no cause: {error}");
    }

    #[test]
    fn a_file_that_exists_is_never_touched() {
        let temp = Temp::with_versions("exists", 1);
        fs::write(temp.new_file(), "").unwrap();
        let error = rebuild(&temp.0, &temp.folder()).unwrap_err();
        let RebuildError::NotCreated(file, cause) = &error else {
            panic!("{error}");
        };
        assert_eq!(cause.kind(), io::ErrorKind::AlreadyExists);
        let message = format!("cannot create \"{}\": {cause}", file.display());
        assert_eq!(error.to_string(), message);
        assert_eq!(file, &temp.new_file());
        assert_eq!(fs::read(temp.new_file()).unwrap(), b"");
    }

    #[test]
    fn a_write_ahead_log_that_an_earlier_new_file_left_behind_does_not_count() {
        let temp = Temp::with_versions("log", 3);
        let writer = temp.writer();
        let seq = writer.append(versions(4).remove(3)).unwrap();
        writer.wait_durable(seq).unwrap();
        // A log that SQLite would read, as after a crash whose file was then removed by hand.
        let log = temp.0.path().join("intellect.db-wal");
        assert!(fs::metadata(&log).unwrap().len() > 0);
        fs::copy(log, temp.folder().join("intellect-rebuilt.db-wal")).unwrap();
        assert_eq!(temp.compare(), [TABLES.to_vec(), NONE.to_vec()]);
        assert_eq!(temp.new_files(), 0);
    }

    #[test]
    fn a_live_file_that_is_missing_or_not_of_this_schema_is_an_error() {
        let temp = Temp::new("live");
        let start = "the live file: cannot open the database: unable to open database file";
        let error = temp.error();
        assert!(error.starts_with(start), "{error}");
        assert!(!temp.0.intellect_db().exists());

        fs::write(temp.0.intellect_db(), "not a database\n".repeat(100)).unwrap();
        let message = "cannot read the live file: file is not a database";
        assert_eq!(temp.error(), message);

        fs::remove_file(temp.0.intellect_db()).unwrap();
        drop(temp.writer());
        assert_eq!(temp.compare()[1], NONE);
        let build = MAIN.len();
        for version in [0, build - 1, build + 1] {
            temp.tamper(&format!("PRAGMA user_version = {version}"));
            let message =
                format!("the live file has schema version {version}, and this build has {build}");
            assert_eq!(temp.error(), message);
        }
    }

    #[test]
    fn a_commit_of_the_new_file_that_fails_is_an_error() {
        let temp = Temp::with_versions("commit", 1);
        let error = rebuild_with(&temp.0, &temp.folder(), |tx, _| {
            // An audit line without its version. SQLite looks at it only at the COMMIT.
            tx.execute_batch(
                "PRAGMA defer_foreign_keys = ON; \
                 INSERT INTO config_audit VALUES (8, 'a', '1', '2', 5, NULL, NULL, 0)",
            )
        });
        let message = "the new file failed: FOREIGN KEY constraint failed";
        assert_eq!(error.unwrap_err().to_string(), message);
        assert_eq!(temp.new_files(), 0);
    }

    /// Leaves the write-ahead log to the rebuild: the close no longer moves it into the file.
    fn no_checkpoint_on_close(db: &Connection) {
        let setting = DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE;
        db.set_db_config(setting, true).unwrap();
    }

    #[test]
    fn the_new_file_is_complete_without_its_write_ahead_log() {
        let temp = Temp::with_versions("alone", 6);
        let rebuilt = rebuild_with(&temp.0, &temp.folder(), |tx, record| {
            no_checkpoint_on_close(tx);
            project(tx, record)
        });
        let rebuilt = rebuilt.unwrap();
        let log = temp.folder().join("intellect-rebuilt.db-wal");
        assert_eq!(fs::metadata(log).unwrap().len(), 0);
        let alone = temp.0.path().join("alone.db");
        fs::copy(&rebuilt.file, &alone).unwrap();
        let alone = Connection::open(alone).unwrap();
        assert_eq!(texts(&alone, "PRAGMA integrity_check"), ["ok"]);
        let hashes = rebuilt.tables.into_iter().map(|table| {
            assert_eq!(table.live, table.rebuilt);
            (table.table, table.rebuilt.unwrap())
        });
        assert_eq!(table_hashes(&alone).unwrap(), hashes.collect());
    }

    #[test]
    fn a_checkpoint_that_fails_is_an_error_and_leaves_no_file_of_any_kind() {
        let temp = Temp::with_versions("checkpoint", 1);
        let (file, folder) = (temp.new_file(), temp.folder());
        // The rebuild owns the closure, and so the reader, until its own connection is closed. It
        // removes the files after that, as Windows asks.
        let mut reader = None;
        let rebuilt = rebuild_with(&temp.0, &temp.folder(), move |tx, record| {
            // Its snapshot is older than the commit, so the checkpoint cannot empty the log.
            let blocking = reader.insert(Connection::open(&file)?);
            blocking.execute_batch("BEGIN; SELECT count(*) FROM journal")?;
            tx.busy_timeout(Duration::ZERO)?;
            // The log and its index stay after the last close, and a journal lies beside them.
            no_checkpoint_on_close(blocking);
            no_checkpoint_on_close(tx);
            fs::write(folder.join("intellect-rebuilt.db-journal"), "").unwrap();
            project(tx, record)
        });
        let message = "the new file failed: Error code 5: database is locked";
        assert_eq!(rebuilt.unwrap_err().to_string(), message);
        assert_eq!(temp.new_files(), 0);
    }

    fn hash_of(rows: &str) -> String {
        let db = Connection::open_in_memory().unwrap();
        let sql = format!("CREATE TABLE t (a, b); INSERT INTO t VALUES {rows}");
        db.execute_batch(&sql).unwrap();
        let hash = table_hash(&db, "t").unwrap();
        hash.as_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    #[test]
    fn a_hash_tells_types_columns_and_rows_apart_and_not_where_a_row_lies() {
        // Computed outside this program.
        let known = "540cce443ddb523cacbf326110405a449b0db8edabc9786d3e2224da74dce011";
        assert_eq!(hash_of("('ab', x'01'), (2.5, -1), (NULL, 5)"), known);

        let different = [
            "(NULL, 1)",
            "(0, 1)",
            "('', 1)",
            "(x'', 1)",
            "('0', 1)",
            "(0.0, 1)",
            "(1, 0)",
            "('ab', 'c')",
            "('a', 'bc')",
            "(x'6162', 'c')",
            "(1, 1)",
            "(1, 1), (1, 1)",
            "(1, 1), (1, 2)",
            "(1, 2), (2, 1)",
        ];
        let hashes: BTreeSet<String> = different.iter().map(|rows| hash_of(rows)).collect();
        assert_eq!(hashes.len(), different.len());
        // The second column decides, then the first.
        assert_eq!(
            hash_of("(1, 2), (1, 1), (0, 3)"),
            hash_of("(0, 3), (1, 1), (1, 2)")
        );
    }
}
