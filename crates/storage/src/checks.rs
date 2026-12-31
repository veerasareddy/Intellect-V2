//! The check of `intellect.db` while the engine runs (10 §4, "Integrity while running").

use crate::boot::{IntegrityError, sound};
use crate::paths::DataDir;

/// SQLite's `quick_check` of `intellect.db`, the check of every hour. Its connection refuses every
/// change, so the journal writer keeps committing beside it, and it tests the `CHECK` constraints,
/// which a connection that opened the file read-only would leave out. Any error is a failure of
/// `database_integrity` (20).
pub fn hourly(dir: &DataDir) -> Result<(), IntegrityError> {
    sound(&dir.intellect_db(), "quick_check").map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::{CHECKPOINT_THRESHOLD, JournalWriter};
    use intellect_core::event::{ConfigCause, ConfigVersionApplied, Event, Record, Stream};
    use intellect_core::id::{EventId, IdempotencyKey};
    use intellect_core::time::{MonoNs, TsNs};
    use rusqlite::{Connection, OpenFlags};
    use std::fs;

    /// A fresh data directory under the system's temporary folder, removed at the end of the test.
    struct Temp(DataDir);

    impl Temp {
        fn new(test: &str) -> Self {
            let name = format!("intellect-checks-{}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir(&dir).unwrap();
            Self(DataDir::open(Some(&dir)).unwrap())
        }

        fn writer(&self) -> JournalWriter {
            JournalWriter::start(&self.0, CHECKPOINT_THRESHOLD).unwrap()
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.0.path());
        }
    }

    /// The record of configuration version `number`.
    fn record(number: u8) -> Record {
        let mut id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000_u128.to_be_bytes();
        id[15] = number;
        Record {
            event_id: EventId::from_bytes(id).unwrap(),
            stream: Stream::Config,
            ts_ns: TsNs(1_000),
            mono_ns: MonoNs(-5),
            causation_id: None,
            correlation_id: None,
            idempotency_key: IdempotencyKey::from_bytes([number; 32]),
            event: Event::ConfigVersionApplied(ConfigVersionApplied {
                number: number.into(),
                body: r#"{"a":1}"#.to_owned(),
                cause: ConfigCause::OwnerEdit,
                changes: Vec::new(),
            }),
        }
    }

    fn commit(writer: &JournalWriter, number: u8) {
        let seq = writer.append(record(number)).unwrap();
        writer.wait_durable(seq).unwrap();
    }

    fn count(db: &Connection) -> i64 {
        let sql = "SELECT count(*) FROM journal";
        db.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    #[test]
    fn the_hourly_check_finds_nothing_in_a_sound_file_and_the_writer_commits_beside_it() {
        let temp = Temp::new("beside");
        let writer = temp.writer();
        hourly(&temp.0).unwrap();
        commit(&writer, 1);
        // The connection of the check, in the middle of its read of the file.
        let db = sound(&temp.0.intellect_db(), "quick_check").unwrap();
        db.execute_batch("BEGIN").unwrap();
        assert_eq!(count(&db), 1);
        commit(&writer, 2);
        assert_eq!(count(&db), 1, "it reads the file as it was when it began");
        db.execute_batch("COMMIT").unwrap();
        assert_eq!(count(&db), 2);
        let error = db.execute("DELETE FROM config_versions", []).unwrap_err();
        assert_eq!(error.to_string(), "attempt to write a readonly database");
        drop(db);
        hourly(&temp.0).unwrap();
        commit(&writer, 3);
    }

    #[test]
    fn the_hourly_check_finds_a_value_that_a_check_of_the_schema_forbids() {
        let temp = Temp::new("forbidden");
        let writer = temp.writer();
        commit(&writer, 1);
        let db = Connection::open(temp.0.intellect_db()).unwrap();
        db.execute_batch(
            "PRAGMA ignore_check_constraints = ON; \
             INSERT INTO config_effective VALUES ('a', '1', '2', 2, 'HOT')",
        )
        .unwrap();
        let error = hourly(&temp.0).unwrap_err();
        assert_eq!(
            error.to_string(),
            "the integrity check of the database failed"
        );
        let IntegrityError::Damaged(found) = error else {
            panic!("{error:?}");
        };
        assert_eq!(found, "CHECK constraint failed in config_effective");
        // A connection that opened the file read-only does not see it.
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY;
        let read_only = Connection::open_with_flags(temp.0.intellect_db(), flags).unwrap();
        let quick: String = read_only
            .query_row("PRAGMA quick_check", [], |row| row.get(0))
            .unwrap();
        assert_eq!(quick, "ok");
    }

    #[test]
    fn a_file_that_cannot_be_checked_is_an_error() {
        let temp = Temp::new("not-checked");
        fs::write(temp.0.intellect_db(), "not a database\n".repeat(100)).unwrap();
        let error = hourly(&temp.0).unwrap_err();
        assert_eq!(
            error.to_string(),
            "cannot open the database: file is not a database"
        );
    }
}
