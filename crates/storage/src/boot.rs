//! The integrity checks of a start (10 §4, "Boot integrity"). No backup exists yet, so the
//! checksum of every journal row is checked.

pub mod definitions;
pub mod log;
pub mod update;

use crate::copy::log_of;
use crate::journal::{STORED_ROWS, checked_row};
use crate::open::{OpenError, with_settings};
use crate::paths::DataDir;
use crate::read::ReadError;
use rusqlite::config::DbConfig;
use rusqlite::{Connection, OpenFlags};
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

/// Checks `intellect.db` and changes nothing in it. Any error is a failure of `database_integrity`
/// (20).
pub fn check(dir: &DataDir) -> Result<(), IntegrityError> {
    check_file(&dir.intellect_db())
}

/// The same check for a copy of `intellect.db`.
fn check_file(path: &Path) -> Result<(), IntegrityError> {
    let db = sound(path, "integrity_check")?;
    let mut seq = 1;
    match first_fault(&db, &mut seq) {
        Ok(None) => Ok(()),
        Ok(Some(fault)) => Err(fault),
        Err(error) => Err(IntegrityError::NotRead { seq, error }),
    }
}

/// Runs this check of SQLite, `integrity_check` or `quick_check`, and gives the connection on which
/// it found nothing.
pub(crate) fn sound(path: &Path, check: &str) -> Result<Connection, IntegrityError> {
    let db = connection(path).map_err(IntegrityError::Open)?;
    let result: String = db
        .pragma_query_value(None, check, |row| row.get(0))
        .map_err(IntegrityError::NotChecked)?;
    if result == "ok" {
        Ok(db)
    } else {
        tracing::error!("\"{}\" is damaged: {result}", path.display());
        Err(IntegrityError::Damaged(result))
    }
}

/// Not `read_connection`: on a file opened read-only SQLite leaves the `CHECK` constraints out of
/// the schema it loads, so `integrity_check` would not test them. `query_only` refuses every change
/// of a table. A missing file is not created.
fn connection(path: &Path) -> Result<Connection, OpenError> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    // When the last connection is closed, SQLite would move the log into the file and delete it,
    // also that of a file which it cannot read. The settings read the file already. Without a log
    // it would leave an empty one.
    let has_log = !is_surely_empty(&log_of(path, "-wal"));
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, has_log)?;
    let db = with_settings(db)?;
    db.pragma_update(None, "query_only", true)?;
    if !db.pragma_query_value(None, "query_only", |row| row.get(0))? {
        return Err(OpenError::SettingNotTaken("query_only"));
    }
    Ok(db)
}

/// Whether nothing has this name, or a file in which there is nothing. SQLite takes a file of one
/// byte for an empty one. A link that leads nowhere and a folder that nobody may look into do not
/// say so.
fn is_surely_empty(path: &Path) -> bool {
    match fs::metadata(path) {
        Ok(file) => file.len() <= 1,
        Err(_) => {
            let named = fs::symlink_metadata(path);
            named.is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
        }
    }
}

/// Reads the journal row by row and never holds more than one. `seq` is the row that must come
/// next, so after an error it names the row that was not read.
fn first_fault(db: &Connection, seq: &mut u64) -> rusqlite::Result<Option<IntegrityError>> {
    let mut query = db.prepare(STORED_ROWS)?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let expected = *seq;
        let found: i64 = row.get(0)?;
        if u64::try_from(found) != Ok(expected) {
            return Ok(Some(IntegrityError::Gap { expected, found }));
        }
        if checked_row(row, |_| ())?.is_none() {
            return Ok(Some(IntegrityError::Checksum { seq: expected }));
        }
        *seq += 1;
    }
    Ok(None)
}

#[derive(Debug)]
pub enum IntegrityError {
    Open(OpenError),
    /// SQLite's `integrity_check` did not finish. Damage can be the cause.
    NotChecked(rusqlite::Error),
    /// What `integrity_check` found. It is for the log, and the text leaves it out.
    Damaged(String),
    /// The row that follows `expected - 1` has another `seq`.
    Gap {
        expected: u64,
        found: i64,
    },
    /// The fields of the row do not give the checksum that is stored with them.
    Checksum {
        seq: u64,
    },
    /// SQLite cannot read the row, or a field holds a value that the writer never stores.
    NotRead {
        seq: u64,
        error: rusqlite::Error,
    },
    /// The records of the scanners and the strategies cannot be read.
    NotAJournal(ReadError),
    /// The rows of this scanner or strategy are not those that the journal makes.
    Definition {
        id: String,
    },
    /// The log of the database or the data directory cannot be read, so nobody knows whether the
    /// log holds more than SQLite reads (10 §4, ADR-0057).
    Log(io::Error),
}

/// A check that did not finish. The one of the journal names its row instead.
impl From<rusqlite::Error> for IntegrityError {
    fn from(error: rusqlite::Error) -> Self {
        Self::NotChecked(error)
    }
}

impl fmt::Display for IntegrityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(error) => error.fmt(f),
            Self::NotChecked(error) => {
                write!(
                    f,
                    "the integrity check of the database did not finish: {error}"
                )
            }
            Self::Damaged(_) => f.write_str("the integrity check of the database failed"),
            Self::Gap { expected, found } => write!(
                f,
                "the journal has a gap: row {expected} is missing, and row {found} is in its place"
            ),
            Self::Checksum { seq } => write!(f, "the checksum of journal row {seq} is wrong"),
            Self::NotRead { seq, error } => {
                write!(f, "journal row {seq} cannot be read: {error}")
            }
            Self::NotAJournal(error) => error.fmt(f),
            Self::Definition { id } => write!(
                f,
                "the tables of the scanners and strategies are not those of the journal, at {id}"
            ),
            Self::Log(error) => write!(f, "the log of the database cannot be read: {error}"),
        }
    }
}

impl std::error::Error for IntegrityError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::{CHECKPOINT_THRESHOLD, JournalWriter, Row};
    use intellect_core::event::{ConfigCause, ConfigVersionApplied, Event, Record, Stream};
    use intellect_core::id::{CommandId, EventId, IdempotencyKey};
    use intellect_core::time::{MonoNs, TsNs};
    use rusqlite::params;

    /// A fresh data directory under the system's temporary folder, removed at the end of the test.
    struct Temp(DataDir);

    impl Temp {
        fn new(test: &str) -> Self {
            let name = format!("intellect-boot-{}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir(&dir).unwrap();
            Self(DataDir::open(Some(&dir)).unwrap())
        }

        /// A directory whose journal has the rows 1 to 3. No connection is open.
        fn with_rows(test: &str) -> Self {
            let temp = Self::new(test);
            let writer = temp.writer();
            append(&writer);
            writer.shutdown().unwrap();
            temp
        }

        fn writer(&self) -> JournalWriter {
            JournalWriter::start(&self.0, CHECKPOINT_THRESHOLD).unwrap()
        }

        /// Changes the database behind the writer's back, in spite of the triggers.
        fn tamper(&self, sql: &str) {
            let db = Connection::open(self.0.intellect_db()).unwrap();
            let triggers = "DROP TRIGGER IF EXISTS journal_no_update; \
                            DROP TRIGGER IF EXISTS journal_no_delete;";
            db.execute_batch(triggers).unwrap();
            db.execute_batch(sql).unwrap();
        }

        fn error(&self) -> String {
            check(&self.0).unwrap_err().to_string()
        }

        /// What `integrity_check` found, which the text leaves to the log.
        fn found(&self) -> String {
            let error = check(&self.0).unwrap_err();
            let text = "the integrity check of the database failed";
            assert_eq!(error.to_string(), text);
            let IntegrityError::Damaged(found) = error else {
                panic!("{error:?}");
            };
            found
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.0.path());
        }
    }

    const BODY: &str = r#"{"a":1}"#;

    /// The record of configuration version `number`. Only the second one names what caused it.
    fn record(number: u8) -> Record {
        let uuid = |last| {
            let mut bytes = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000_u128.to_be_bytes();
            bytes[15] = last;
            bytes
        };
        let linked = |last| CommandId::from_bytes(uuid(last)).unwrap().into();
        Record {
            event_id: EventId::from_bytes(uuid(number)).unwrap(),
            stream: Stream::Config,
            ts_ns: TsNs(1_000),
            mono_ns: MonoNs(-5),
            causation_id: (number == 2).then(|| linked(7)),
            correlation_id: (number == 2).then(|| linked(8)),
            idempotency_key: IdempotencyKey::from_bytes([number; 32]),
            event: Event::ConfigVersionApplied(ConfigVersionApplied {
                number: number.into(),
                body: BODY.to_owned(),
                cause: ConfigCause::OwnerEdit,
                changes: Vec::new(),
            }),
        }
    }

    fn append(writer: &JournalWriter) {
        for number in 1..=3 {
            let seq = writer.append(record(number)).unwrap();
            writer.wait_durable(seq).unwrap();
        }
    }

    #[test]
    fn a_sound_database_passes_empty_or_not_and_while_the_writer_runs() {
        let temp = Temp::new("sound");
        let writer = temp.writer();
        check(&temp.0).unwrap();
        append(&writer);
        check(&temp.0).unwrap();
        drop(writer);
        check(&temp.0).unwrap();
    }

    #[test]
    fn a_sound_row_passes_when_no_two_columns_hold_the_same_value() {
        let temp = Temp::new("columns");
        let _writer = temp.writer();
        let row = Row {
            seq: 1,
            event_id: &[2; 16],
            stream: "mode",
            stream_seq: 3,
            event_type: 4,
            schema_version: 5,
            ts_ns: 6,
            mono_ns: -7,
            causation_id: Some(&[8; 16]),
            correlation_id: Some(&[9; 16]),
            idempotency_key: &[10; 32],
            payload: &[11],
        };
        let values = params![
            row.seq,
            row.event_id,
            row.stream,
            row.stream_seq,
            row.event_type,
            row.schema_version,
            row.ts_ns,
            row.mono_ns,
            row.causation_id,
            row.correlation_id,
            row.idempotency_key,
            row.payload,
            row.crc32c().unwrap(),
        ];
        let db = Connection::open(temp.0.intellect_db()).unwrap();
        let sql =
            "INSERT INTO journal VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)";
        assert_eq!(db.execute(sql, values).unwrap(), 1);
        check(&temp.0).unwrap();
    }

    #[test]
    fn a_corrupted_byte_of_a_journal_row_in_the_file_is_found_at_the_next_start() {
        let temp = Temp::with_rows("byte");
        let file = temp.0.intellect_db();
        let mut bytes = fs::read(&file).unwrap();
        // The payload follows the key only in the row itself: the number, the length of the body
        // and the body.
        let row = [&[2; 32][..], &[2, 7], BODY.as_bytes()].concat();
        let found = bytes.windows(row.len()).enumerate();
        let places: Vec<usize> = found.filter(|(_, at)| *at == row).map(|(i, _)| i).collect();
        assert_eq!(places.len(), 1);
        let last = places[0] + row.len() - 1;
        bytes[last] ^= 1;
        fs::write(&file, bytes).unwrap();

        let _writer = temp.writer();
        assert_eq!(temp.error(), "the checksum of journal row 2 is wrong");
    }

    #[test]
    fn a_changed_value_in_any_column_is_found_by_the_checksum() {
        for change in [
            "event_id = zeroblob(16)",
            "stream = 'mode'",
            "stream_seq = 9",
            "type = 2",
            "schema_version = 2",
            "ts_ns = 1001",
            "mono_ns = 5",
            "causation_id = NULL",
            "correlation_id = NULL",
            "idempotency_key = zeroblob(32)",
            "payload = x''",
            "crc32c = crc32c - 1",
        ] {
            let column = change.split(' ').next().unwrap();
            let temp = Temp::with_rows(column);
            temp.tamper(&format!("UPDATE journal SET {change} WHERE seq = 2"));
            let message = "the checksum of journal row 2 is wrong";
            assert_eq!(temp.error(), message, "{change}");
        }
    }

    #[test]
    fn the_first_row_is_1_and_each_next_is_one_higher() {
        // After a DELETE every row that stays still has its right checksum.
        for (name, change, expected, found) in [
            ("first", "DELETE FROM journal WHERE seq = 1", 1, 2),
            ("middle", "DELETE FROM journal WHERE seq = 2", 2, 3),
            ("zero", "UPDATE journal SET seq = 0 WHERE seq = 1", 1, 0),
            ("minus", "UPDATE journal SET seq = -1 WHERE seq = 1", 1, -1),
        ] {
            let temp = Temp::with_rows(name);
            temp.tamper(change);
            let message = format!(
                "the journal has a gap: row {expected} is missing, and row {found} is in its place"
            );
            assert_eq!(temp.error(), message);
        }
    }

    #[test]
    fn a_row_with_a_value_that_no_writer_stores_is_an_error_that_names_the_row() {
        for change in [
            "event_id = x'01'",
            "stream_seq = -1",
            "payload = 'text'",
            // Its lower 32 bits are still right.
            "crc32c = crc32c + 4294967296",
        ] {
            let column = change.split(' ').next().unwrap();
            let temp = Temp::with_rows(&format!("value-{column}"));
            temp.tamper(&format!("UPDATE journal SET {change} WHERE seq = 2"));
            let error = temp.error();
            let start = "journal row 2 cannot be read: ";
            assert!(error.starts_with(start), "{change}: {error}");
            assert!(error.len() > start.len(), "no cause: {error}");
        }
    }

    #[test]
    fn a_damaged_index_is_found_by_the_integrity_check_before_any_row_is_read() {
        let temp = Temp::with_rows("index");
        // The entries of the index are no longer those that its definition asks for.
        temp.tamper(
            "PRAGMA writable_schema = ON; \
             UPDATE sqlite_schema SET sql = replace(sql, '(idempotency_key)', '(event_id)') \
             WHERE name = 'journal_idempotency'",
        );
        // The shorter check does not compare an index with its table.
        let db = Connection::open(temp.0.intellect_db()).unwrap();
        let quick: String = db
            .query_row("PRAGMA quick_check", [], |row| row.get(0))
            .unwrap();
        assert_eq!(quick, "ok");
        drop(db);

        let missing = "row 1 missing from index journal_idempotency";
        assert_eq!(temp.found(), missing);
        temp.tamper("UPDATE journal SET crc32c = 0 WHERE seq = 1");
        assert_eq!(temp.found(), missing);
    }

    #[test]
    fn a_value_that_a_check_of_the_schema_forbids_is_found() {
        let temp = Temp::with_rows("forbidden");
        temp.tamper(
            "PRAGMA ignore_check_constraints = ON; \
             INSERT INTO config_effective VALUES ('a', '1', '2', 2, 'HOT')",
        );
        let forbidden = "CHECK constraint failed in config_effective";
        assert_eq!(temp.found(), forbidden);
    }

    #[test]
    fn the_check_changes_neither_the_database_nor_its_log_and_its_connection_refuses_a_write() {
        let temp = Temp::new("unchanged");
        let writer = temp.writer();
        append(&writer);
        let bytes = || {
            let names = ["intellect.db", "intellect.db-wal"];
            names.map(|name| fs::read(temp.0.path().join(name)).unwrap())
        };
        let before = bytes();
        // The log holds frames, so a checkpoint would have something to move.
        assert!(!before[1].is_empty());
        check(&temp.0).unwrap();
        assert!(bytes() == before);

        let db = connection(&temp.0.intellect_db()).unwrap();
        let error = db.execute("DELETE FROM config_versions", []).unwrap_err();
        let message = "attempt to write a readonly database";
        assert_eq!(error.to_string(), message);
    }

    /// Its close can move the log into the file, and that has to be as durable as a commit.
    #[test]
    fn the_connection_of_the_check_has_the_settings_of_the_writer() {
        let temp = Temp::with_rows("settings");
        let db = connection(&temp.0.intellect_db()).unwrap();
        let settings = [
            ("synchronous", 2),
            ("fullfsync", i64::from(cfg!(target_os = "macos"))),
            ("foreign_keys", 1),
            ("wal_autocheckpoint", 0),
        ];
        for (name, value) in settings {
            let taken = db.pragma_query_value(None, name, |row| row.get::<_, i64>(0));
            assert_eq!(taken.unwrap(), value, "{name}");
        }
    }

    #[test]
    fn a_file_that_cannot_be_checked_is_an_error() {
        let temp = Temp::new("not-checked");
        let start = "cannot open the database: unable to open database file";
        assert!(temp.error().starts_with(start), "{}", temp.error());
        assert_eq!(fs::read_dir(temp.0.path()).unwrap().count(), 0);

        fs::write(temp.0.intellect_db(), "not a database\n".repeat(100)).unwrap();
        // Already the settings of the connection need the header of the file.
        let message = "cannot open the database: file is not a database";
        assert_eq!(temp.error(), message);

        let error = IntegrityError::NotChecked(rusqlite::Error::InvalidQuery);
        let message = "the integrity check of the database did not finish: Query is not read-only";
        assert_eq!(error.to_string(), message);
    }
}
