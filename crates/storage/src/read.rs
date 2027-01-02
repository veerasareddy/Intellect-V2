//! The read side: read-only connections (10 §1) and what other crates read through them. Under the
//! write-ahead log a reader never blocks the writer.

mod alerts;
mod faults;
mod streams;

pub use alerts::{AlertedOrder, StoredAlert};
pub use faults::{Broken, Fault};

use crate::journal::{RecordError, STORED_ROWS, checked_row};
use crate::open::OpenError;
use crate::paths::DataDir;
use intellect_core::enums::Environment;
use intellect_core::event::{
    ConfigVersionApplied, Event, EventError, EventType, OwnerProfileChanged, Record, Stream,
};
use intellect_core::id::{ConfigVersion, IdempotencyKey, InstallId, canonical_text};
use intellect_core::time::TsNs;
use intellect_core::trading_types::{HaltCause, ManualRoute};
use rusqlite::types::Type;
use rusqlite::{Connection, OpenFlags, OptionalExtension, Params, Row, Transaction, params};
use std::fmt;
use std::path::Path;
use std::str::FromStr;

pub mod trading;

/// A connection that cannot change the file. A missing file is an error and is not created.
pub(crate) fn read_connection(path: &Path) -> Result<Connection, OpenError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY;
    Ok(Connection::open_with_flags(path, flags)?)
}

/// Reads the projections of `intellect.db`. It hands out values, never its connection.
#[derive(Debug)]
pub struct Reader(Connection);

/// The latest configuration version and every value that waits, as they are stored (10 §3a).
#[derive(Debug, PartialEq, Eq)]
pub struct Configuration {
    pub version: u64,
    pub body: String,
    /// In the order of the field ids.
    pub waiting: Vec<WaitingRow>,
}

/// A row of `config_effective`.
#[derive(Debug, PartialEq, Eq)]
pub struct WaitingRow {
    pub field: String,
    pub in_force: String,
    pub waiting: String,
    pub version: u64,
    pub waits_for: String,
}

/// What of the row of `mode_state` (10 §3a) holds after a start: Dry Run and the route of live do not
/// (16 §1). `None` is what no record has set yet.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct StoredModes {
    pub environment: Option<Environment>,
    pub paper_dry_run: Option<bool>,
    pub paper_manual_route: Option<ManualRoute>,
    pub kill_switch: Option<bool>,
    /// Every cause since the last Resume with its time, the first one first.
    pub halts: Vec<(HaltCause, TsNs)>,
}

impl Reader {
    /// Open it when the journal writer has started: a missing file is an error.
    pub fn open(dir: &DataDir) -> Result<Self, OpenError> {
        read_connection(&dir.intellect_db()).map(Self)
    }

    /// The configuration of one moment, `None` when there is no version yet.
    pub fn configuration(&mut self) -> Result<Option<Configuration>, ReadError> {
        let read = self.configuration_with(|| ());
        read.map_err(|error| ReadError(Cause::Configuration(error)))
    }

    /// The hash that is stored beside the body of this version. Whether it fits is not checked.
    pub fn stored_hash(&self, version: u64) -> Result<String, ReadError> {
        let sql = "SELECT hash FROM config_versions WHERE version = ?1";
        let hash = self.0.query_row(sql, [version], |row| row.get(0));
        hash.map_err(|error| ReadError(Cause::Configuration(error)))
    }

    /// The newest configuration version of the journal, `None` when it holds none.
    pub fn journaled_version(&self) -> Result<Option<ConfigVersion>, ReadError> {
        let stream = Stream::Config.full_text();
        let kind = EventType::ConfigVersionApplied.number();
        let newest = self.record(&newest_of(), params![stream, kind])?;
        Ok(newest.and_then(|(_, record)| match record.event {
            Event::ConfigVersionApplied(applied) => Some(applied.version()),
            // The query asks for that type alone.
            _ => None,
        }))
    }

    /// Every configuration version of the journal, the oldest first.
    pub fn journaled_versions(&self) -> Result<Vec<ConfigVersionApplied>, ReadError> {
        let stream = Stream::Config.full_text();
        let kind = EventType::ConfigVersionApplied.number();
        let records = self.records(&all_of(), params![stream, kind])?;
        let versions = records
            .into_iter()
            .filter_map(|(_, record)| match record.event {
                Event::ConfigVersionApplied(applied) => Some(applied),
                // The query asks for that type alone.
                _ => None,
            });
        Ok(versions.collect())
    }

    /// Every record of the stream `config` with its `seq`, the oldest first. It holds everything
    /// that the journal says about the scanners, the strategies and the plan (10 §3b).
    pub fn config_records(&self) -> Result<Vec<(u64, Record)>, ReadError> {
        self.records(&whole_stream(), [Stream::Config.full_text()])
    }

    /// The first record that carries this key, with its `seq`.
    pub fn record_by_key(&self, key: &IdempotencyKey) -> Result<Option<(u64, Record)>, ReadError> {
        self.record(&by_key(), [key.as_bytes()])
    }

    /// Every record that carries this key, the oldest first.
    pub fn records_by_key(&self, key: &IdempotencyKey) -> Result<Vec<Record>, ReadError> {
        let records = self.records(&all_by_key(), [key.as_bytes()])?;
        Ok(records.into_iter().map(|(_, record)| record).collect())
    }

    /// So many of the newest records up to this `seq`, the newest first.
    pub fn newest_records(&self, up_to: u64, count: u32) -> Result<Vec<Record>, ReadError> {
        let records = self.records(&newest(), params![up_to, count])?;
        Ok(records.into_iter().map(|(_, record)| record).collect())
    }

    /// Every record after this `seq`, the oldest first, each with its own.
    pub fn records_after(&self, seq: u64) -> Result<Vec<(u64, Record)>, ReadError> {
        self.records(&after(), [seq])
    }

    /// The install id of the owner, `None` before they are created. A table that names another one
    /// than the record that created them, or none, is an error: it is no first start, and no loss
    /// of the sign-in that the keychain has under this id.
    pub fn owner(&self) -> Result<Option<InstallId>, ReadError> {
        let sql = "SELECT install_id FROM owner_profile";
        let stored: rusqlite::Result<String> = self.0.query_row(sql, [], |row| row.get(0));
        let stored = stored.optional();
        let stored = stored.map_err(|error| ReadError(Cause::Owner(error)))?;
        let stream = Stream::System.full_text();
        let kind = EventType::OwnerProfileChanged.number();
        let first = self.record(&first_of(), params![stream, kind])?;
        let created = first.map(|(_, record)| record.event);
        match (created, stored) {
            (None, None) => Ok(None),
            (
                Some(Event::OwnerProfileChanged(OwnerProfileChanged::Created { install_id })),
                Some(stored),
            ) if stored == canonical_text(install_id.as_bytes()) => Ok(Some(install_id)),
            _ => Err(ReadError(Cause::NotTheOwnerOfTheJournal)),
        }
    }

    /// Whether the first run has ended (25 §2). `false` before there is an owner.
    pub fn first_run_ended(&self) -> Result<bool, ReadError> {
        let sql = "SELECT first_run_ended FROM owner_profile";
        let ended = self.0.query_row(sql, [], |row| row.get(0)).optional();
        let ended = ended.map_err(|error| ReadError(Cause::Owner(error)))?;
        Ok(ended.unwrap_or(false))
    }
    /// Whether the set-up list comes back at a start (25 §2): no `owner.finish_setup` has said that it
    /// does not. `false` before there is an owner.
    pub fn setup_list_shown(&self) -> Result<bool, ReadError> {
        let sql = "SELECT setup_list_shown FROM owner_profile";
        let shown = self.0.query_row(sql, [], |row| row.get(0)).optional();
        let shown = shown.map_err(|error| ReadError(Cause::Owner(error)))?;
        Ok(shown.unwrap_or(false))
    }

    /// What the ModeController held at its last record.
    pub fn modes(&self) -> Result<StoredModes, ReadError> {
        self.stored_modes()
            .map_err(|error| ReadError(Cause::Modes(error)))
    }

    fn stored_modes(&self) -> rusqlite::Result<StoredModes> {
        let sql = "SELECT environment, paper_dry_run, paper_manual_route, kill_switch \
                   FROM mode_state";
        let stored = self.0.query_row(sql, [], |row| {
            Ok(StoredModes {
                environment: word(row, 0)?,
                paper_dry_run: row.get(1)?,
                paper_manual_route: word(row, 2)?,
                kill_switch: row.get(3)?,
                halts: Vec::new(),
            })
        });
        let mut stored = stored.optional()?.unwrap_or_default();
        let mut causes = self.0.prepare(
            "SELECT value ->> 'cause', value ->> 'ts_ns' \
             FROM mode_state, json_each(halt_causes_json) ORDER BY key",
        )?;
        let causes = causes.query_map([], |row| {
            let cause = word(row, 0)?;
            let cause = cause.ok_or(rusqlite::Error::InvalidQuery)?;
            Ok((cause, TsNs(row.get(1)?)))
        })?;
        stored.halts = causes.collect::<rusqlite::Result<_>>()?;
        Ok(stored)
    }

    /// How many strategies are ACTIVE.
    pub fn active_strategies(&self) -> Result<i64, ReadError> {
        let sql = "SELECT count(*) FROM definitions WHERE kind = 'STRATEGY' AND state = 'ACTIVE'";
        let count = self.0.query_row(sql, [], |row| row.get(0));
        count.map_err(|error| ReadError(Cause::Definitions(error)))
    }

    /// The record that this query for one of `STORED_ROWS` finds, with its `seq`.
    fn record(&self, sql: &str, values: impl Params) -> Result<Option<(u64, Record)>, ReadError> {
        Ok(self.records(sql, values)?.pop())
    }

    /// The records that this query for some of `STORED_ROWS` finds, each with its `seq`.
    fn records(&self, sql: &str, values: impl Params) -> Result<Vec<(u64, Record)>, ReadError> {
        records(&self.0, sql, values)
    }

    /// Both reads are in one transaction, so what is committed between them is in neither.
    /// `between` runs there; only a test gives it something to do.
    fn configuration_with(
        &mut self,
        between: impl FnOnce(),
    ) -> rusqlite::Result<Option<Configuration>> {
        let tx = self.0.transaction()?;
        let sql = "SELECT version, body FROM config_versions ORDER BY version DESC";
        // Reads the first row only.
        let latest = tx.query_row(sql, [], |row| Ok((row.get(0)?, row.get(1)?)));
        let Some((version, body)) = latest.optional()? else {
            return Ok(None);
        };
        between();
        Ok(Some(Configuration {
            version,
            body,
            waiting: waiting_rows(&tx)?,
        }))
    }
}

/// One of a closed list of words, as its table holds it.
fn word<T>(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<T>>
where
    T: FromStr<Err: std::error::Error + Send + Sync + 'static>,
{
    let text: Option<String> = row.get(column)?;
    let word = text.map(|text| text.parse()).transpose();
    word.map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(column, Type::Text, Box::new(error))
    })
}

fn waiting_rows(tx: &Transaction) -> rusqlite::Result<Vec<WaitingRow>> {
    let mut query = tx.prepare(
        "SELECT field, in_force, waiting, version, waits_for FROM config_effective ORDER BY field",
    )?;
    let rows = query.query_map([], |row| {
        Ok(WaitingRow {
            field: row.get(0)?,
            in_force: row.get(1)?,
            waiting: row.get(2)?,
            version: row.get(3)?,
            waits_for: row.get(4)?,
        })
    })?;
    rows.collect()
}

fn records(
    db: &Connection,
    sql: &str,
    values: impl Params,
) -> Result<Vec<(u64, Record)>, ReadError> {
    let not_read = |error| ReadError(Cause::Journal(error));
    let mut query = db.prepare(sql).map_err(not_read)?;
    let rows = query.query_map(values, |row| {
        Ok((row.get(0)?, checked_row(row, |stored| stored.record())?))
    });
    let mut records = Vec::new();
    for row in rows.map_err(not_read)? {
        let (seq, record) = row.map_err(not_read)?;
        let record = record.ok_or(ReadError(Cause::Checksum { seq }))?;
        let record = record.map_err(|error| ReadError(Cause::NotARecord { seq, error }))?;
        records.push((seq, record));
    }
    Ok(records)
}

/// The last of `STORED_ROWS` up to a `seq`.
fn newest() -> String {
    format!("SELECT * FROM ({STORED_ROWS}) WHERE seq <= ?1 ORDER BY seq DESC LIMIT ?2")
}

/// All of `STORED_ROWS` after a `seq`.
fn after() -> String {
    format!("SELECT * FROM ({STORED_ROWS}) WHERE seq > ?1 ORDER BY seq")
}

/// The newest of `STORED_ROWS` with a stream and a type, found through the index of the streams.
fn newest_of() -> String {
    format!(
        "SELECT * FROM ({STORED_ROWS}) WHERE stream = ?1 AND type = ?2 \
         ORDER BY stream_seq DESC LIMIT 1"
    )
}

/// The first of `STORED_ROWS` with a stream and a type, found as the newest one is.
fn first_of() -> String {
    format!(
        "SELECT * FROM ({STORED_ROWS}) WHERE stream = ?1 AND type = ?2 \
         ORDER BY stream_seq LIMIT 1"
    )
}

/// All of `STORED_ROWS` with a stream and a type, found in their order through the index of the
/// streams.
fn all_of() -> String {
    format!("SELECT * FROM ({STORED_ROWS}) WHERE stream = ?1 AND type = ?2 ORDER BY stream_seq")
}

/// All of `STORED_ROWS` with a stream, found as those with a type are.
fn whole_stream() -> String {
    format!("SELECT * FROM ({STORED_ROWS}) WHERE stream = ?1 ORDER BY stream_seq")
}

/// All of `STORED_ROWS` that belong to one trade or decision, found through the index of those ids.
fn of_correlation() -> String {
    format!("SELECT * FROM ({STORED_ROWS}) WHERE correlation_id = ?1 ORDER BY seq")
}

/// The first of `STORED_ROWS` with a key, found through the index of the keys.
fn by_key() -> String {
    format!("{} LIMIT 1", all_by_key())
}

fn all_by_key() -> String {
    format!("SELECT * FROM ({STORED_ROWS}) WHERE idempotency_key = ?1 ORDER BY seq")
}

/// SQLite could not read a row, or the row holds what the writer never stores.
/// The cause is only shown.
#[derive(Debug)]
pub struct ReadError(Cause);

#[derive(Debug)]
enum Cause {
    Configuration(rusqlite::Error),
    Owner(rusqlite::Error),
    /// Or only one of the two has an owner.
    NotTheOwnerOfTheJournal,
    Modes(rusqlite::Error),
    Definitions(rusqlite::Error),
    Journal(rusqlite::Error),
    Trading(rusqlite::Error),
    Alerts(rusqlite::Error),
    Books(rusqlite::Error),
    /// The fields of the row do not give the checksum that is stored with them.
    Checksum {
        seq: u64,
    },
    NotARecord {
        seq: u64,
        error: RecordError,
    },
    NotAStream(EventError),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Cause::Configuration(error) => write!(f, "cannot read the configuration: {error}"),
            Cause::Owner(error) => write!(f, "cannot read the table of the owner: {error}"),
            Cause::NotTheOwnerOfTheJournal => {
                f.write_str("the table of the owner does not name the owner of the journal")
            }
            Cause::Modes(error) => write!(f, "cannot read the table of the modes: {error}"),
            Cause::Definitions(error) => {
                write!(f, "cannot read the table of the definitions: {error}")
            }
            Cause::Journal(error) => write!(f, "cannot read the journal: {error}"),
            Cause::Trading(error) => write!(f, "cannot read the decisions and trades: {error}"),
            Cause::Alerts(error) => write!(f, "cannot read the alerts: {error}"),
            Cause::Books(error) => write!(f, "cannot check the books: {error}"),
            Cause::Checksum { seq } => write!(f, "the checksum of journal row {seq} is wrong"),
            Cause::NotARecord { seq, error } => write!(
                f,
                "journal row {seq} is not a record of this build: {error}"
            ),
            Cause::NotAStream(error) => write!(f, "cannot read a stream of the journal: {error}"),
        }
    }
}

impl std::error::Error for ReadError {}

impl ReadError {
    /// Whether the row was found and does not hold what was stored in it. Any other error leaves
    /// open whether it is there.
    pub const fn is_of_a_damaged_row(&self) -> bool {
        matches!(self.0, Cause::Checksum { .. } | Cause::NotARecord { .. })
    }
}

/// What names a scanner or a strategy, at any version.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NamedBy {
    pub decisions: u64,
    pub trades: u64,
    pub open_trades: u32,
    /// Those that can still fill (08), also one whose state is unknown.
    pub working_orders: u32,
}

/// The trades of a strategy that are open. It reads the trades alone: the decisions grow with every
/// signal, and the Studio asks this for every strategy at every change.
const OPEN_TRADES: &str = "SELECT count(*) FROM trades WHERE strategy_id = ?1 \
                           AND opened_ts IS NOT NULL AND closed_ts IS NULL";

impl Reader {
    pub fn open_trades(&self, strategy: &str) -> Result<u32, ReadError> {
        let counted = self.0.query_row(OPEN_TRADES, [strategy], |row| row.get(0));
        counted.map_err(|error| ReadError(Cause::Trading(error)))
    }

    /// For the question what an archive affects, which is asked once before each. It reads every
    /// decision, because `history_kept` of 19 §4 has their number (12 §9.9). No scanner and strategy
    /// share an id.
    pub fn named_by(&self, definition: &str) -> Result<NamedBy, ReadError> {
        let sql = "WITH own AS (SELECT trade_id, opened_ts IS NOT NULL AND closed_ts IS NULL AS open \
                   FROM trades WHERE ?1 IN (strategy_id, scanner_id)) SELECT \
                   (SELECT count(*) FROM decisions WHERE ?1 IN (strategy_id, scanner_id)), \
                   (SELECT count(*) FROM own), (SELECT count(*) FROM own WHERE open), \
                   (SELECT count(*) FROM orders JOIN own USING (trade_id) WHERE state NOT IN \
                   ('NOT_SENT', 'FILLED', 'REJECTED', 'CANCELLED', 'EXPIRED', 'OFF_PLATFORM_RESOLVED', \
                   'NOT_ACCEPTED'))";
        let counted = self.0.query_row(sql, [definition], |row| {
            Ok(NamedBy {
                decisions: row.get(0)?,
                trades: row.get(1)?,
                open_trades: row.get(2)?,
                working_orders: row.get(3)?,
            })
        });
        counted.map_err(|error| ReadError(Cause::Trading(error)))
    }
}

/// The table has one row (10 §3a).
const RECOVERY_CODE: &str = "SELECT recovery_code_ts_ns FROM owner_profile";

impl Reader {
    /// Since when the recovery code is in force that the journal knows. `None` says that none is.
    pub fn recovery_code_since(&self) -> Result<Option<TsNs>, ReadError> {
        let since = self.0.query_row(RECOVERY_CODE, [], |row| row.get(0));
        let since: Option<Option<i64>> = since
            .optional()
            .map_err(|error| ReadError(Cause::Owner(error)))?;
        Ok(since.flatten().map(TsNs))
    }
}

#[cfg(test)]
mod tests {
    use super::streams::{ACCOUNT_STREAMS, part_of_stream};
    use super::*;
    use crate::journal::{CHECKPOINT_THRESHOLD, JournalWriter, Row};
    use crate::open::write_connection;
    use intellect_core::event::{
        ConfigCause, ConfigVersionApplied, DefinitionId, DefinitionRefused, LifecycleCommand,
        UpdateStateChanged,
    };
    use intellect_core::id::EventId;
    use intellect_core::reason::{Reason, ReasonCode};
    use intellect_core::scope::AccountRef;
    use intellect_core::time::{MonoNs, TsNs};
    use std::fs;
    use std::path::PathBuf;

    /// A fresh folder under the system's temporary folder, removed at the end of the test.
    struct Temp(PathBuf);

    impl Temp {
        fn new(test: &str) -> Self {
            let name = format!("intellect-read-{}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }

        fn file(&self) -> PathBuf {
            self.0.join("intellect.db")
        }

        fn reader(&self) -> Result<Reader, OpenError> {
            Reader::open(&DataDir::open(Some(&self.0)).unwrap())
        }

        /// The bytes of the database and of its write-ahead log.
        fn bytes(&self) -> [Vec<u8>; 2] {
            ["intellect.db", "intellect.db-wal"].map(|name| fs::read(self.0.join(name)).unwrap())
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn add_version(db: &Connection, version: i64) {
        let sql = "INSERT INTO config_versions VALUES (?1, 'h', '{}', 'OWNER_EDIT', 5)";
        assert_eq!(db.execute(sql, [version]).unwrap(), 1);
    }

    fn versions(db: &Connection) -> i64 {
        let sql = "SELECT count(*) FROM config_versions";
        db.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    #[test]
    fn a_read_connection_cannot_write_whatever_is_asked_of_it() {
        let temp = Temp::new("cannot-write");
        let writer = write_connection(&temp.file()).unwrap();
        writer
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
            .unwrap();
        // The log holds frames, so a checkpoint would have something to move.
        add_version(&writer, 1);
        let before = temp.bytes();
        assert!(before.iter().all(|bytes| !bytes.is_empty()));

        let reader = read_connection(&temp.file()).unwrap();
        // The setting that could forbid writes can be switched off by any statement.
        reader.execute_batch("PRAGMA query_only = OFF").unwrap();
        // The file under a second name of the same connection is no way round.
        let attach = format!("ATTACH '{}' AS again", temp.file().display());
        reader.execute_batch(&attach).unwrap();
        for sql in [
            "INSERT INTO config_versions VALUES (2, 'h', '{}', 'c', 5)",
            "UPDATE config_versions SET body = 'x'",
            "DELETE FROM config_versions",
            "CREATE TABLE other (value)",
            "DROP TABLE config_audit",
            "PRAGMA user_version = 9",
            "VACUUM",
            "DELETE FROM again.config_versions",
        ] {
            let error = reader.execute_batch(sql).unwrap_err().to_string();
            assert_eq!(error, "attempt to write a readonly database", "{sql}");
        }
        // The error of these depends on the locks and on the system. Only the files count.
        for sql in [
            "PRAGMA wal_checkpoint(TRUNCATE)",
            "PRAGMA journal_mode = DELETE",
        ] {
            let _ = reader.execute_batch(sql);
        }
        assert!(temp.bytes() == before);
        drop(reader);
        assert!(temp.bytes() == before);
        // The writer is not disturbed.
        add_version(&writer, 2);
    }

    #[test]
    fn a_read_connection_sees_what_is_committed_after_it_was_opened() {
        let temp = Temp::new("sees");
        let mut writer = write_connection(&temp.file()).unwrap();
        let reader = read_connection(&temp.file()).unwrap();
        assert_eq!(versions(&reader), 0);
        let tx = writer.transaction().unwrap();
        add_version(&tx, 1);
        assert_eq!(versions(&reader), 0);
        tx.commit().unwrap();
        assert_eq!(versions(&reader), 1);
    }

    #[test]
    fn a_missing_file_is_an_error_and_is_not_created() {
        let temp = Temp::new("missing");
        for error in [
            read_connection(&temp.file()).unwrap_err().to_string(),
            temp.reader().unwrap_err().to_string(),
        ] {
            let start = "cannot open the database: unable to open database file";
            assert!(error.starts_with(start), "{error}");
        }
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
    }

    /// Commits a version and, in place of what waited before, one field that waits for it.
    fn commit(writer: &mut Connection, version: i64) {
        let tx = writer.transaction().unwrap();
        let sql = "INSERT INTO config_versions VALUES (?1, 'h', 'body ' || ?1, 'OWNER_EDIT', 5)";
        tx.execute(sql, [version]).unwrap();
        tx.execute("DELETE FROM config_effective", []).unwrap();
        let sql = "INSERT INTO config_effective VALUES ('f', '1', '2', ?1, 'RESTART')";
        tx.execute(sql, [version]).unwrap();
        tx.commit().unwrap();
    }

    /// What `commit` leaves in the tables.
    fn committed(version: u64) -> Configuration {
        Configuration {
            version,
            body: format!("body {version}"),
            waiting: vec![WaitingRow {
                field: "f".to_owned(),
                in_force: "1".to_owned(),
                waiting: "2".to_owned(),
                version,
                waits_for: "RESTART".to_owned(),
            }],
        }
    }

    #[test]
    fn the_configuration_is_the_highest_version_and_every_waiting_row_by_field() {
        let temp = Temp::new("configuration");
        let writer = write_connection(&temp.file()).unwrap();
        let mut reader = temp.reader().unwrap();
        assert_eq!(reader.configuration().unwrap(), None);

        for (version, body) in [(10, "ten"), (9, "nine"), (2, "two")] {
            let sql = "INSERT INTO config_versions VALUES (?1, 'h', ?2, 'OWNER_EDIT', 5)";
            writer.execute(sql, (version, body)).unwrap();
        }
        let latest = |waiting| Configuration {
            version: 10,
            body: "ten".to_owned(),
            waiting,
        };
        assert_eq!(reader.configuration().unwrap(), Some(latest(vec![])));

        let sql = "INSERT INTO config_effective VALUES ('b', '3', '4', 9, 'RESTART'), \
                   ('a', '1', '2', 10, 'NEXT_FLAT')";
        writer.execute(sql, []).unwrap();
        let row = |[field, in_force, waiting, waits_for]: [&str; 4], version| WaitingRow {
            field: field.to_owned(),
            in_force: in_force.to_owned(),
            waiting: waiting.to_owned(),
            version,
            waits_for: waits_for.to_owned(),
        };
        let waiting = vec![
            row(["a", "1", "2", "NEXT_FLAT"], 10),
            row(["b", "3", "4", "RESTART"], 9),
        ];
        assert_eq!(reader.configuration().unwrap(), Some(latest(waiting)));
    }

    #[test]
    fn a_version_committed_between_the_two_reads_is_not_in_the_answer() {
        let temp = Temp::new("between");
        let mut writer = write_connection(&temp.file()).unwrap();
        commit(&mut writer, 1);
        let mut reader = temp.reader().unwrap();
        // The commit has returned before the second read begins.
        let read = reader.configuration_with(|| commit(&mut writer, 2));
        assert_eq!(read.unwrap(), Some(committed(1)));
        // The read has ended, so the next one sees the new version.
        assert_eq!(reader.configuration().unwrap(), Some(committed(2)));
    }

    #[test]
    fn the_stored_hash_is_that_of_the_asked_version() {
        let temp = Temp::new("hash");
        let writer = write_connection(&temp.file()).unwrap();
        let sql = "INSERT INTO config_versions VALUES (1, 'one', '{}', 'DEFAULTS', 5), \
                   (2, 'two', '{}', 'OWNER_EDIT', 6), (4, 'four', '{}', 'OWNER_EDIT', 7)";
        writer.execute(sql, []).unwrap();
        let reader = temp.reader().unwrap();
        assert_eq!(reader.stored_hash(2).unwrap(), "two");
        let error = reader.stored_hash(3).unwrap_err().to_string();
        let message = "cannot read the configuration: Query returned no rows";
        assert_eq!(error, message);
    }

    /// The steps of SQLite's plan for a query.
    fn plan(reader: &Reader, sql: &str, values: impl Params) -> Vec<String> {
        let plan = format!("EXPLAIN QUERY PLAN {sql}");
        let mut query = reader.0.prepare(&plan).unwrap();
        let steps = query.query_map(values, |row| row.get(3)).unwrap();
        steps.map(Result::unwrap).collect()
    }

    /// M0 has no other event and no other stream, so the rows of these are written by hand.
    #[test]
    fn the_newest_version_of_the_journal_is_that_of_the_last_record_of_a_version() {
        let temp = Temp::new("newest");
        let dir = DataDir::open(Some(&temp.0)).unwrap();
        let journal = JournalWriter::start(&dir, CHECKPOINT_THRESHOLD).unwrap();
        let reader = temp.reader().unwrap();
        let newest = || reader.journaled_version().unwrap();
        assert_eq!(newest(), None);
        for number in 1..=10 {
            journal.append(record(number, 7)).unwrap();
        }
        journal.shutdown().unwrap();
        let last = Some(ConfigVersion::of(10, b"{}"));
        assert_eq!(newest(), last);
        let every: Vec<Event> = (1..=10).map(|number| record(number, 7).event).collect();
        let versions = || {
            let versions = reader.journaled_versions().unwrap().into_iter();
            versions
                .map(Event::ConfigVersionApplied)
                .collect::<Vec<_>>()
        };
        assert_eq!(versions(), every);

        let mut writer = write_connection(&temp.file()).unwrap();
        for (seq, stream, stream_seq, event_type) in [
            (11, "config", 11, 9),
            (12, "mode", 1, 1),
            (13, "config2", 12, 1),
        ] {
            let tx = writer.transaction().unwrap();
            let row = Row {
                seq,
                event_id: &[u8::try_from(seq).unwrap(); 16],
                stream,
                stream_seq,
                event_type,
                schema_version: 1,
                ts_ns: 5,
                mono_ns: 6,
                causation_id: None,
                correlation_id: None,
                idempotency_key: &[8; 32],
                payload: &[],
            };
            row.insert(&tx).unwrap();
            tx.commit().unwrap();
            assert_eq!(newest(), last, "{stream}");
            assert_eq!(versions(), every, "{stream}");
        }

        // The index of `UNIQUE (stream, stream_seq)`, which also gives the order.
        let index = "SEARCH journal USING INDEX sqlite_autoindex_journal_2 (stream=?)";
        assert_eq!(plan(&reader, &newest_of(), params!["config", 1]), [index]);

        writer.execute_batch("DROP TABLE journal").unwrap();
        let error = reader.journaled_version().unwrap_err();
        let start = "cannot read the journal: no such table: journal";
        assert!(error.to_string().starts_with(start), "{error}");
    }

    #[test]
    fn the_owner_is_that_of_the_table_and_a_table_that_lost_them_is_no_first_start() {
        let temp = Temp::new("owner");
        let dir = DataDir::open(Some(&temp.0)).unwrap();
        let writer = JournalWriter::start(&dir, CHECKPOINT_THRESHOLD).unwrap();
        let reader = temp.reader().unwrap();
        writer.append(record(1, 7)).unwrap();
        let last = writer.append(record(2, 7)).unwrap();
        writer.wait_durable(last).unwrap();
        assert_eq!(reader.owner().unwrap(), None);
        let install_id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0099_u128.to_be_bytes();
        let install_id = InstallId::from_bytes(install_id).unwrap();
        let created = OwnerProfileChanged::Created { install_id };
        let confirmed = OwnerProfileChanged::RecoveryCodeConfirmed;
        // The first start writes its build into the same stream before there is an owner.
        let build = "7".to_owned();
        for (number, event) in [
            (
                3,
                Event::UpdateStateChanged(UpdateStateChanged::Installed { build }),
            ),
            (4, Event::OwnerProfileChanged(created)),
            (5, Event::OwnerProfileChanged(confirmed)),
        ] {
            let system = Record {
                stream: Stream::System,
                event,
                ..record(number, 8)
            };
            writer.append(system).unwrap();
        }
        writer.shutdown().unwrap();
        assert_eq!(reader.owner().unwrap(), Some(install_id));

        let index = "SEARCH journal USING INDEX sqlite_autoindex_journal_2 (stream=?)";
        assert_eq!(plan(&reader, &first_of(), params!["system", 2]), [index]);
        let writer = write_connection(&temp.file()).unwrap();
        let other = "the table of the owner does not name the owner of the journal";
        for (change, message) in [
            ("UPDATE owner_profile SET install_id = 'x'", other),
            // A whole id, but not theirs: the last digit is another one.
            (
                "UPDATE owner_profile SET install_id = '019b76da-a87b-7f5a-875c-000000000098'",
                other,
            ),
            ("DELETE FROM owner_profile", other),
            (
                "DROP TRIGGER journal_no_delete; DELETE FROM journal WHERE type = 2; \
                 INSERT INTO owner_profile \
                 VALUES (1, '019b76da-a87b-7f5a-875c-000000000099', 1, 1, NULL, 0, 1)",
                other,
            ),
            (
                "DROP TABLE owner_profile",
                "cannot read the table of the owner: ",
            ),
        ] {
            writer.execute_batch(change).unwrap();
            let error = reader.owner().unwrap_err().to_string();
            assert!(error.starts_with(message), "{change}: {error}");
        }
    }

    /// The record of configuration version `number`, with a key of this byte.
    fn record(number: u64, key: u8) -> Record {
        let id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000 + u128::from(number);
        Record {
            event_id: EventId::from_bytes(id.to_be_bytes()).unwrap(),
            stream: Stream::Config,
            ts_ns: TsNs(1_000),
            mono_ns: MonoNs(-5),
            causation_id: None,
            correlation_id: None,
            idempotency_key: IdempotencyKey::from_bytes([key; 32]),
            event: Event::ConfigVersionApplied(ConfigVersionApplied {
                number,
                body: "{}".to_owned(),
                cause: ConfigCause::OwnerEdit,
                changes: Vec::new(),
            }),
        }
    }

    #[test]
    fn the_stream_config_is_read_whole_in_its_order_and_no_other_one() {
        let temp = Temp::new("config-stream");
        let dir = DataDir::open(Some(&temp.0)).unwrap();
        let writer = JournalWriter::start(&dir, CHECKPOINT_THRESHOLD).unwrap();
        let reader = temp.reader().unwrap();
        assert_eq!(reader.config_records().unwrap(), []);
        let refused = Event::DefinitionRefused(DefinitionRefused {
            id: DefinitionId::Scanner("sc_one".parse().unwrap()),
            command: LifecycleCommand::Pause,
            reason: Reason::new(ReasonCode::NoDraft, []),
        });
        let of_the_system = Record {
            stream: Stream::System,
            ..record(2, 7)
        };
        let of_a_definition = Record {
            event: refused,
            ..record(3, 7)
        };
        for record in [record(1, 7), of_the_system, of_a_definition.clone()] {
            writer.append(record).unwrap();
        }
        writer.shutdown().unwrap();
        let all = reader.records_after(0).unwrap();
        let of = |(seq, it): &(u64, Record)| (*seq, it.stream.clone(), it.event.event_type());
        let (config, system) = (Stream::Config, Stream::System);
        let applied = record(1, 7).event.event_type();
        let expected = [
            (1, config.clone(), applied),
            (2, system, applied),
            (3, config, of_a_definition.event.event_type()),
        ];
        assert_eq!(all.iter().map(of).collect::<Vec<_>>(), expected);
        assert_eq!(reader.records_after(1).unwrap(), all[1..]);
        assert_eq!(reader.records_after(3).unwrap(), []);
        let read = reader.config_records().unwrap();
        assert_eq!(read, [(1, record(1, 7)), (3, of_a_definition)]);

        let index = "SEARCH journal USING INDEX sqlite_autoindex_journal_2 (stream=?)";
        assert_eq!(plan(&reader, &whole_stream(), ["config"]), [index]);
    }

    #[test]
    fn one_stream_is_read_in_parts_behind_a_record_of_it() {
        let temp = Temp::new("parts");
        let dir = DataDir::open(Some(&temp.0)).unwrap();
        let writer = JournalWriter::start(&dir, CHECKPOINT_THRESHOLD).unwrap();
        let reader = temp.reader().unwrap();
        for number in 1..=8 {
            let stream = match number % 2 {
                0 => Stream::Config,
                _ => Stream::System,
            };
            let of_one = Record {
                stream,
                ..record(number, 7)
            };
            writer.append(of_one).unwrap();
        }
        writer.shutdown().unwrap();
        let part = |seq, count| {
            let part = reader.stream_after(&Stream::Config, seq, count).unwrap();
            part.into_iter().map(|(seq, _)| seq).collect::<Vec<_>>()
        };
        assert_eq!(part(0, 3), [2, 4, 6]);
        assert_eq!(part(6, 3), [8]);
        assert!(part(8, 3).is_empty());
        let plan = plan(&reader, &part_of_stream(), params!["config", 2, 3]);
        let index = "SEARCH journal USING INDEX sqlite_autoindex_journal_2 \
                     (stream=? AND stream_seq>?)";
        assert_eq!(plan[0], index);
    }

    #[test]
    fn a_key_finds_the_first_record_that_carries_it_and_its_seq() {
        let temp = Temp::new("key");
        let dir = DataDir::open(Some(&temp.0)).unwrap();
        let writer = JournalWriter::start(&dir, CHECKPOINT_THRESHOLD).unwrap();
        for (number, key) in [(1, 7), (2, 8), (3, 9), (4, 8)] {
            writer.append(record(number, key)).unwrap();
        }
        writer.shutdown().unwrap();
        let reader = temp.reader().unwrap();
        let find = |key| {
            let key = IdempotencyKey::from_bytes([key; 32]);
            reader.record_by_key(&key).unwrap()
        };
        assert_eq!(find(8), Some((2, record(2, 8))));
        assert_eq!(find(9), Some((3, record(3, 9))));
        assert_eq!(find(6), None);
        let all = reader.records_by_key(&IdempotencyKey::from_bytes([8; 32]));
        assert_eq!(all.unwrap(), [record(2, 8), record(4, 8)]);

        // Every command asks, and the journal only grows.
        let index = "SEARCH journal USING INDEX journal_idempotency (idempotency_key=?)";
        assert_eq!(plan(&reader, &by_key(), [[8; 32]]), [index]);
    }

    #[test]
    fn the_newest_records_end_at_a_seq_and_the_later_ones_follow_it() {
        let temp = Temp::new("newest-records");
        let dir = DataDir::open(Some(&temp.0)).unwrap();
        let writer = JournalWriter::start(&dir, CHECKPOINT_THRESHOLD).unwrap();
        let reader = temp.reader().unwrap();
        assert_eq!(reader.newest_records(9, 5).unwrap(), []);
        for number in 1..=9 {
            writer.append(record(number, 7)).unwrap();
        }
        writer.shutdown().unwrap();
        let last = |up_to, count| reader.newest_records(up_to, count).unwrap();
        assert_eq!(last(7, 3), [7, 6, 5].map(|number| record(number, 7)));
        assert_eq!(last(2, 3), [2, 1].map(|number| record(number, 7)));
        let later = |seq| reader.records_after(seq).unwrap();
        assert_eq!(later(7), [8, 9].map(|number| (number, record(number, 7))));
        assert_eq!(later(9), []);
        // Both are asked after each record, and the journal only grows.
        let index = "SEARCH journal USING INTEGER PRIMARY KEY";
        let plans = [
            plan(&reader, &newest(), params![7, 3]),
            plan(&reader, &after(), [7]),
        ];
        assert_eq!(plans[0], [format!("{index} (rowid<?)")]);
        assert_eq!(plans[1], [format!("{index} (rowid>?)")]);
    }

    #[test]
    fn an_account_at_a_broker_is_known_from_its_first_record_on() {
        let temp = Temp::new("accounts");
        let dir = DataDir::open(Some(&temp.0)).unwrap();
        let writer = JournalWriter::start(&dir, CHECKPOINT_THRESHOLD).unwrap();
        let reader = temp.reader().unwrap();
        let accounts = [
            "ibkr:paper:DU1234567",
            "sim:paper:SIM1",
            "tastytrade:live:5WX00001",
        ];
        let accounts = accounts.map(|account| account.parse::<AccountRef>().unwrap());
        writer.append(record(1, 7)).unwrap();
        for (number, account) in (2..).zip(accounts.iter().chain(&accounts)) {
            let of_account = Record {
                stream: Stream::Account(account.clone()),
                ..record(number, 7)
            };
            writer.append(of_account).unwrap();
        }
        writer.shutdown().unwrap();
        let [ibkr, _, tastytrade] = accounts;
        assert_eq!(reader.broker_accounts().unwrap(), [ibkr, tastytrade]);
        let index = "SEARCH journal USING COVERING INDEX sqlite_autoindex_journal_2";
        let steps = plan(&reader, ACCOUNT_STREAMS, []);
        assert_eq!(steps, [format!("{index} (stream>? AND stream<?)")]);
    }

    #[test]
    fn a_record_that_is_damaged_or_unknown_is_an_error_and_not_a_missing_one() {
        let temp = Temp::new("key-error");
        let mut writer = write_connection(&temp.file()).unwrap();
        let reader = temp.reader().unwrap();
        let find = || {
            let found = reader.record_by_key(&IdempotencyKey::from_bytes([8; 32]));
            found.unwrap_err().to_string()
        };
        let tx = writer.transaction().unwrap();
        let row = Row {
            seq: 3,
            event_id: &[1; 16],
            stream: "config",
            stream_seq: 1,
            event_type: 0,
            schema_version: 1,
            ts_ns: 5,
            mono_ns: 6,
            causation_id: None,
            correlation_id: None,
            idempotency_key: &[8; 32],
            payload: &[],
        };
        row.insert(&tx).unwrap();
        tx.commit().unwrap();
        let unknown = "journal row 3 is not a record of this build: no event type has the number 0";
        assert_eq!(find(), unknown);

        let sql = "DROP TRIGGER journal_no_update; UPDATE journal SET mono_ns = 7";
        writer.execute_batch(sql).unwrap();
        assert_eq!(find(), "the checksum of journal row 3 is wrong");

        writer
            .execute("UPDATE journal SET mono_ns = 'x'", [])
            .unwrap();
        let error = find();
        let start = "cannot read the journal: Invalid column type Text";
        assert!(error.starts_with(start), "{error}");
    }

    #[test]
    fn t_fsm_096_the_modes_are_read_as_the_last_record_left_them() {
        let temp = Temp::new("modes");
        let writer = write_connection(&temp.file()).unwrap();
        let reader = temp.reader().unwrap();
        // No record has set any of them.
        assert_eq!(reader.modes().unwrap(), StoredModes::default());
        let write = |values: &str| {
            let sql = format!("INSERT OR REPLACE INTO mode_state VALUES (1, {values})");
            writer.execute(&sql, []).unwrap();
        };
        write("NULL, NULL, NULL, NULL, NULL, 1, NULL");
        let engaged = StoredModes {
            kill_switch: Some(true),
            ..StoredModes::default()
        };
        assert_eq!(reader.modes().unwrap(), engaged);

        write(
            "'live', 1, 0, 'SIM', 'ACCOUNT', 0, \
             '[{\"cause\":\"engine_heartbeat_age\",\"ts_ns\":9}, \
               {\"cause\":\"database_integrity\",\"ts_ns\":7}]'",
        );
        let all = StoredModes {
            environment: Some(Environment::Live),
            paper_dry_run: Some(true),
            paper_manual_route: Some(ManualRoute::Sim),
            kill_switch: Some(false),
            // In the order of the list, not of the times.
            halts: vec![
                (HaltCause::EngineHeartbeatAge, TsNs(9)),
                (HaltCause::DatabaseIntegrity, TsNs(7)),
            ],
        };
        assert_eq!(reader.modes().unwrap(), all);

        // A cause that this build does not know is never taken for no cause.
        for causes in [
            r#"[{"cause":"other","ts_ns":9}]"#,
            r#"[{"ts_ns":9}]"#,
            r#"[{"cause":"database_integrity"}]"#,
        ] {
            write(&format!("NULL, NULL, NULL, NULL, NULL, NULL, '{causes}'"));
            let error = reader.modes().unwrap_err().to_string();
            let start = "cannot read the table of the modes: ";
            assert!(error.starts_with(start), "{causes}: {error}");
        }
    }

    #[test]
    fn t_api_012_only_the_strategies_that_are_active_are_counted() {
        let temp = Temp::new("active");
        let writer = write_connection(&temp.file()).unwrap();
        let reader = temp.reader().unwrap();
        assert_eq!(reader.active_strategies().unwrap(), 0);
        for (id, kind, state) in [
            ("a", "STRATEGY", "ACTIVE"),
            ("b", "STRATEGY", "ACTIVE"),
            ("c", "STRATEGY", "DRAFT"),
            ("d", "STRATEGY", "PAUSED"),
            ("e", "STRATEGY", "ARCHIVED"),
            ("f", "SCANNER", "ACTIVE"),
        ] {
            let sql = "INSERT INTO definitions VALUES \
                       (?1, ?2, 'USER', 'n', ?3, NULL, 1, NULL, 1, 1, 1, NULL)";
            writer.execute(sql, [id, kind, state]).unwrap();
        }
        assert_eq!(reader.active_strategies().unwrap(), 2);
        writer.execute("DROP TABLE definitions", []).unwrap();
        let error = reader.active_strategies().unwrap_err().to_string();
        let start = "cannot read the table of the definitions: ";
        assert!(error.starts_with(start), "{error}");
    }

    #[test]
    fn t_api_178_the_first_run_has_ended_only_when_its_row_says_so() {
        let temp = Temp::new("first-run");
        let writer = write_connection(&temp.file()).unwrap();
        let reader = temp.reader().unwrap();
        assert!(!reader.first_run_ended().unwrap());
        let sql = "INSERT INTO owner_profile VALUES (1, 'x', 1, 1, NULL, 0, 1)";
        writer.execute(sql, []).unwrap();
        assert!(!reader.first_run_ended().unwrap());
        let sql = "UPDATE owner_profile SET first_run_ended = 1";
        writer.execute(sql, []).unwrap();
        assert!(reader.first_run_ended().unwrap());
        writer.execute("DROP TABLE owner_profile", []).unwrap();
        let error = reader.first_run_ended().unwrap_err().to_string();
        let start = "cannot read the table of the owner: ";
        assert!(error.starts_with(start), "{error}");
    }

    #[test]
    fn t_api_178_the_set_up_list_comes_back_until_its_row_says_otherwise() {
        let temp = Temp::new("setup-list");
        let writer = write_connection(&temp.file()).unwrap();
        let reader = temp.reader().unwrap();
        assert!(!reader.setup_list_shown().unwrap());
        let sql = "INSERT INTO owner_profile VALUES (1, 'x', 1, 1, NULL, 0, 1)";
        writer.execute(sql, []).unwrap();
        assert!(reader.setup_list_shown().unwrap());
        let sql = "UPDATE owner_profile SET setup_list_shown = 0";
        writer.execute(sql, []).unwrap();
        assert!(!reader.setup_list_shown().unwrap());
        writer.execute("DROP TABLE owner_profile", []).unwrap();
        let error = reader.setup_list_shown().unwrap_err().to_string();
        let start = "cannot read the table of the owner: ";
        assert!(error.starts_with(start), "{error}");
    }
    #[test]
    fn a_row_that_cannot_be_read_is_an_error_with_its_cause() {
        let temp = Temp::new("not-read");
        let mut writer = write_connection(&temp.file()).unwrap();
        let mut reader = temp.reader().unwrap();
        commit(&mut writer, 1);
        for (break_it, repair) in [
            (
                "UPDATE config_effective SET version = -1",
                "UPDATE config_effective SET version = 1",
            ),
            (
                "UPDATE config_versions SET body = x'00'",
                "UPDATE config_versions SET body = 'body 1'",
            ),
        ] {
            writer.execute(break_it, []).unwrap();
            let error = reader.configuration().unwrap_err().to_string();
            let start = "cannot read the configuration: ";
            assert!(error.starts_with(start), "{error}");
            assert!(error.len() > start.len(), "no cause: {error}");
            writer.execute(repair, []).unwrap();
            assert_eq!(reader.configuration().unwrap(), Some(committed(1)));
        }
    }

    #[test]
    fn t_stu_025_what_names_a_definition_is_counted_for_it_alone() {
        const ENDED: [&str; 7] = [
            "NOT_SENT",
            "FILLED",
            "REJECTED",
            "CANCELLED",
            "EXPIRED",
            "OFF_PLATFORM_RESOLVED",
            "NOT_ACCEPTED",
        ];
        const CAN_FILL: [&str; 8] = [
            "CREATED",
            "SUBMITTING",
            "ACKED",
            "PARTIAL",
            "CANCEL_PENDING",
            "REPLACE_PENDING",
            "UNKNOWN",
            "UNKNOWN_OWNER_ACKNOWLEDGED",
        ];
        let temp = Temp::new("named-by");
        let writer = write_connection(&temp.file()).unwrap();
        let reader = temp.reader().unwrap();
        let counts = |id: &str| reader.named_by(id).unwrap();
        assert_eq!(counts("st_a"), NamedBy::default());

        let decide = |id: &str, strategy: Option<&str>, scanner: Option<&str>| {
            let sql = "INSERT INTO decisions (decision_id, ts_ns, source, strategy_id, scanner_id, \
                       instrument, outcome, gates_json, trace_json, book) \
                       VALUES (?1, 1, 's', ?2, ?3, 'SPX', 'o', '[]', '[]', 'DRY')";
            writer.execute(sql, params![id, strategy, scanner]).unwrap();
        };
        decide("d1", Some("st_a"), Some("sc_a"));
        decide("d2", Some("st_a"), Some("sc_b"));
        decide("d3", None, Some("sc_a"));
        decide("d4", None, None);
        let trade = |id: &str, by: [Option<&str>; 2], opened: Option<i64>, closed: Option<i64>| {
            let sql = "INSERT INTO trades (trade_id, book, venue, environment, account, origin, \
                       policy, strategy_id, scanner_id, instrument, structure, state, \
                       config_version, opened_ts, closed_ts, last_seq) VALUES (?1, 'DRY', 'v', \
                       'paper', 'a', 'o', 'p', ?2, ?3, 'SPX', 's', 'x', 1, ?4, ?5, 1)";
            let values = params![id, by[0], by[1], opened, closed];
            writer.execute(sql, values).unwrap();
        };
        let both = [Some("st_a"), Some("sc_a")];
        trade("waits", both, None, None);
        trade("open", both, Some(1), None);
        trade("open too", [Some("st_a"), Some("sc_b")], Some(1), None);
        trade("closed", both, Some(1), Some(2));
        trade("by hand", [None, None], Some(1), None);
        let order = |id: &str, trade: &str, state: &str| {
            let sql = "INSERT INTO orders (order_id, trade_id, role, side, type, qty, state, \
                       created_ts, updated_ts) VALUES (?1, ?2, 'ENTRY', 'b', 'l', 1, ?3, 1, 1)";
            writer.execute(sql, [id, trade, state]).unwrap();
        };
        for state in ENDED.iter().chain(&CAN_FILL) {
            order(state, "waits", state);
        }
        order("second", "open too", "ACKED");
        order("other", "by hand", "ACKED");

        let named = |decisions, trades, open_trades, working_orders| NamedBy {
            decisions,
            trades,
            open_trades,
            working_orders,
        };
        assert_eq!(counts("st_a"), named(2, 4, 2, 9));
        assert_eq!(counts("sc_a"), named(2, 3, 1, 8));
        assert_eq!(counts("sc_b"), named(1, 1, 1, 1));
        assert_eq!(counts("st_b"), NamedBy::default());

        let open = |id: &str| reader.open_trades(id).unwrap();
        // A scanner has no trades of its own.
        assert_eq!(["st_a", "st_b", "sc_a"].map(open), [2, 0, 0]);
        let mut plan = reader
            .0
            .prepare(&format!("EXPLAIN QUERY PLAN {OPEN_TRADES}"))
            .unwrap();
        let steps = plan.query_map(["st_a"], |row| row.get::<_, String>("detail"));
        let steps: Vec<_> = steps.unwrap().map(Result::unwrap).collect();
        assert_eq!(steps, ["SCAN trades"]);
        drop(plan);

        writer.execute_batch("DROP TABLE decisions").unwrap();
        assert_eq!(open("st_a"), 2);
        let start = "cannot read the decisions and trades: ";
        let error = reader.named_by("st_a").unwrap_err().to_string();
        assert!(error.starts_with(start) && error.len() > start.len());
        writer
            .execute_batch("DROP TABLE orders; DROP TABLE trades")
            .unwrap();
        let error = reader.open_trades("st_a").unwrap_err().to_string();
        assert!(error.starts_with(start) && error.len() > start.len());
    }

    #[test]
    fn t_api_176_the_recovery_code_is_in_force_since_its_confirmation() {
        let temp = Temp::new("recovery-code");
        let writer = write_connection(&temp.file()).unwrap();
        let reader = temp.reader().unwrap();
        assert_eq!(reader.recovery_code_since().unwrap(), None);
        let sql = "INSERT INTO owner_profile VALUES (1, 'x', 1, 1, NULL, 0, 1)";
        writer.execute(sql, []).unwrap();
        assert_eq!(reader.recovery_code_since().unwrap(), None);
        let sql = "UPDATE owner_profile SET recovery_code_ts_ns = 7";
        writer.execute(sql, []).unwrap();
        assert_eq!(reader.recovery_code_since().unwrap(), Some(TsNs(7)));
        // The table never has a second row, so nothing is searched.
        assert_eq!(plan(&reader, RECOVERY_CODE, []), ["SCAN owner_profile"]);
        writer.execute("DROP TABLE owner_profile", []).unwrap();
        let error = reader.recovery_code_since().unwrap_err().to_string();
        let start = "cannot read the table of the owner: ";
        assert!(error.starts_with(start), "{error}");
    }
}
