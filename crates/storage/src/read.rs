//! The read side: read-only connections (10 §1) and what other crates read through them. Under the
//! write-ahead log a reader never blocks the writer.

use crate::open::OpenError;
use crate::paths::DataDir;
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction};
use std::fmt;
use std::path::Path;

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

impl Reader {
    /// Open it when the journal writer has started: a missing file is an error.
    pub fn open(dir: &DataDir) -> Result<Self, OpenError> {
        read_connection(&dir.intellect_db()).map(Self)
    }

    /// The configuration of one moment, `None` when there is no version yet.
    pub fn configuration(&mut self) -> Result<Option<Configuration>, ReadError> {
        self.configuration_with(|| ()).map_err(ReadError)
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

/// SQLite could not read the tables, or a column holds a value that the projection never stores.
/// The cause is only shown.
#[derive(Debug)]
pub struct ReadError(rusqlite::Error);

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot read the configuration: {}", self.0)
    }
}

impl std::error::Error for ReadError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open::write_connection;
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
}
