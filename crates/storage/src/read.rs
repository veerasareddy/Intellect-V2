//! Read-only connections (10 §1). Under the write-ahead log a reader never blocks the writer.

use crate::open::OpenError;
use rusqlite::{Connection, OpenFlags};
use std::path::Path;

/// A connection that cannot change the file. A missing file is an error and is not created.
pub fn read_connection(path: &Path) -> Result<Connection, OpenError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY;
    Ok(Connection::open_with_flags(path, flags)?)
}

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
        let error = read_connection(&temp.file()).unwrap_err().to_string();
        let start = "cannot open the database: unable to open database file";
        assert!(error.starts_with(start), "{error}");
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
    }
}
