//! Opens `intellect.db` for its one writer: the settings of 10 §1 and the migrations of 10 §10.

use crate::journal::wal_checkpoint;
use crate::projection::facts;
use rusqlite::types::{FromSql, ToSql};
use rusqlite::{Connection, OpenFlags, Transaction};
use rusqlite_migration::{M, Migrations, SchemaVersion};
use std::env::consts::OS;
use std::fmt;
use std::path::Path;
use std::sync::LazyLock;

const MAIN_0001: &str = include_str!("../migrations/main/0001_journal_and_config.sql");
const MAIN_0002: &str = include_str!("../migrations/main/0002_update_state.sql");
const MAIN_0003: &str = include_str!("../migrations/main/0003_decisions_definitions_and_state.sql");
const MAIN_0004: &str = include_str!("../migrations/main/0004_trades_orders_and_ledger.sql");
const MAIN_0005: &str = include_str!("../migrations/main/0005_orders_of_unknown_purpose.sql");
const MAIN_0006: &str = include_str!("../migrations/main/0006_facts_of_orders_and_trades.sql");
const MAIN_0007: &str = include_str!("../migrations/main/0007_an_exit_that_buys.sql");

/// In the order of their numbers. The file holds in `user_version` how many it has.
pub(crate) static MAIN: LazyLock<Vec<M<'static>>> = LazyLock::new(|| {
    vec![
        M::up(MAIN_0001),
        M::up(MAIN_0002),
        M::up(MAIN_0003),
        M::up(MAIN_0004),
        M::up(MAIN_0005),
        M::up_with_hook(MAIN_0006, |tx: &Transaction| Ok(facts::fill(tx)?)),
        M::up(MAIN_0007),
    ]
});

/// The connection of the journal writer, on a file that has every migration of this build. The
/// file is created if it is missing. One that lacks a migration is refused: only the update by hand
/// migrates it, because a copy comes first (REQ-REL-012).
pub(crate) fn write_connection(path: &Path) -> Result<Connection, OpenError> {
    let mut db = writable(Connection::open(path)?)?;
    let migrations = Migrations::from_slice(&MAIN);
    let version = migrations.current_version(&db)?;
    if matches!(version, SchemaVersion::Inside(version) if version.get() < MAIN.len()) {
        return Err(OpenError::OlderVersion);
    }
    migrations.to_latest(&mut db)?;
    // Last, because the mode is written into the file, and a file of an unknown version is
    // refused before that.
    set(&db, "journal_mode", "wal".to_owned())?;
    // What SQLite has dropped from the log lies behind its end until the file begins again. The
    // next start would find it there and take it for new damage (10 §4, "A damaged log").
    if let Err(error) = wal_checkpoint(&db, "TRUNCATE") {
        tracing::warn!("the log of the database was not emptied: {error}");
    }
    Ok(db)
}

/// Applies the migrations that this file lacks, all in one transaction.
pub(crate) fn migrate(path: &Path, migrations: &[M]) -> Result<(), OpenError> {
    let mut db = without_log(path)?;
    Migrations::from_slice(migrations).to_latest(&mut db)?;
    db.close().map_err(|(_, error)| error.into())
}

/// Opens a file that is there and moves its write-ahead log into it for good. Once the connection
/// is closed, no other file belongs to it.
pub(crate) fn without_log(path: &Path) -> Result<Connection, OpenError> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    let db = writable(db)?;
    set(&db, "journal_mode", "delete".to_owned())?;
    Ok(db)
}

fn writable(db: Connection) -> Result<Connection, OpenError> {
    // SQLite opens a file that it may not write for reading, without an error.
    if db.is_readonly("main")? {
        return Err(OpenError::ReadOnly);
    }
    with_settings(db)
}

/// The settings of 10 §1 for every connection that can write into the file. One that only reads can
/// do so too: the last one that is closed moves the write-ahead log into the file.
pub(crate) fn with_settings(db: Connection) -> Result<Connection, OpenError> {
    configured(db, OS)
}

/// The settings that hold for the connection only. `system` is a name of `std::env::consts::OS`.
fn configured(db: Connection, system: &str) -> Result<Connection, OpenError> {
    const FULL: i64 = 2;
    set(&db, "synchronous", FULL)?;
    // Only macOS has `F_FULLFSYNC`.
    set(&db, "fullfsync", i64::from(system == "macos"))?;
    set(&db, "foreign_keys", 1)?;
    // With it the triggers of a table that only grows also stop an insert that replaces a row.
    set(&db, "recursive_triggers", 1)?;
    set(&db, "wal_autocheckpoint", 0)?;
    Ok(db)
}

/// SQLite can leave a setting as it was without an error, so each one is read back.
fn set<T>(db: &Connection, name: &'static str, value: T) -> Result<(), OpenError>
where
    T: ToSql + FromSql + PartialEq,
{
    db.pragma_update(None, name, &value)?;
    let taken: T = db.pragma_query_value(None, name, |row| row.get(0))?;
    if taken == value {
        Ok(())
    } else {
        Err(OpenError::SettingNotTaken(name))
    }
}

#[derive(Debug)]
pub enum OpenError {
    /// SQLite failed. A migration that did not finish left nothing in the file.
    Sqlite(rusqlite::Error),
    /// The file can be read but not written.
    ReadOnly,
    /// SQLite reported no error, but this setting does not read back as it was set.
    SettingNotTaken(&'static str),
    /// The file lacks a migration of this build. It was not changed.
    OlderVersion,
    /// The file has a schema version that this build does not know. No migration was applied and
    /// no schema or row was changed. SQLite may have moved a write-ahead log into the file.
    UnknownVersion(rusqlite_migration::Error),
}

impl From<rusqlite::Error> for OpenError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

impl From<rusqlite_migration::Error> for OpenError {
    fn from(error: rusqlite_migration::Error) -> Self {
        match error {
            rusqlite_migration::Error::RusqliteError { err, .. } => Self::Sqlite(err),
            other => Self::UnknownVersion(other),
        }
    }
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sqlite(error) => write!(f, "cannot open the database: {error}"),
            Self::ReadOnly => f.write_str("the database file is read-only"),
            Self::SettingNotTaken(name) => {
                write!(f, "the database did not take the setting `{name}`")
            }
            Self::OlderVersion => f.write_str("the database is that of an earlier build"),
            Self::UnknownVersion(error) => write!(
                f,
                "this build does not know the schema version of the database: {error}"
            ),
        }
    }
}

impl std::error::Error for OpenError {}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Params;
    use rusqlite::config::DbConfig;
    use rusqlite::types::Value;
    use std::fs;
    use std::path::PathBuf;

    const SPEC: &str = include_str!("../../../docs/spec/data/10-storage.md");

    /// A fresh folder under the system's temporary folder, removed at the end of the test.
    struct Temp(PathBuf);

    impl Temp {
        fn new(test: &str) -> Self {
            let name = format!("intellect-open-{}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }

        fn file(&self) -> PathBuf {
            self.0.join("intellect.db")
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn pragma<T: FromSql>(db: &Connection, name: &str) -> T {
        db.pragma_query_value(None, name, |row| row.get(0)).unwrap()
    }

    /// `synchronous` (2 is FULL), `fullfsync`, `foreign_keys`, `recursive_triggers` and
    /// `wal_autocheckpoint`.
    fn settings(db: &Connection) -> [i64; 5] {
        let names = [
            "synchronous",
            "fullfsync",
            "foreign_keys",
            "recursive_triggers",
            "wal_autocheckpoint",
        ];
        names.map(|name| pragma(db, name))
    }

    /// Every table, index and trigger, without the indexes SQLite makes for a key.
    fn objects(db: &Connection) -> Vec<String> {
        let sql = "SELECT type || ' ' || name FROM sqlite_schema WHERE sql NOT NULL ORDER BY 1";
        let mut query = db.prepare(sql).unwrap();
        let names = query.query_map([], |row| row.get(0)).unwrap();
        names.map(Result::unwrap).collect()
    }

    fn rows(db: &Connection, table: &str) -> Vec<Vec<Value>> {
        let mut query = db.prepare(&format!("SELECT * FROM {table}")).unwrap();
        let columns = query.column_count();
        let row = query.query_map([], |row| (0..columns).map(|i| row.get(i)).collect());
        row.unwrap().map(Result::unwrap).collect()
    }

    /// The message with which SQLite refuses the statement.
    fn refused(db: &Connection, sql: &str, values: impl Params) -> String {
        db.execute(sql, values).unwrap_err().to_string()
    }

    fn add_journal_row(db: &Connection) {
        let sql = "INSERT INTO journal VALUES (1, x'01', 'config', 1, 1, 1, 5, 6, x'02', NULL, \
                   x'03', x'04', 7)";
        assert_eq!(db.execute(sql, []).unwrap(), 1);
    }

    #[test]
    fn the_bundled_sqlite_has_the_fix_of_the_write_ahead_reset() {
        let version = rusqlite::version_number();
        assert!(version >= 3_051_003, "{version}");
    }

    #[test]
    fn every_setting_reads_back_as_set() {
        let temp = Temp::new("settings");
        let db = write_connection(&temp.file()).unwrap();
        assert_eq!(pragma::<String>(&db, "journal_mode"), "wal");
        let full_fsync = i64::from(cfg!(target_os = "macos"));
        assert_eq!(settings(&db), [2, full_fsync, 1, 1, 0]);
    }

    #[test]
    fn no_setting_rests_on_a_default_and_only_macos_asks_for_fullfsync() {
        let temp = Temp::new("defaults");
        for (system, full_fsync) in [("macos", 1), ("windows", 0), ("linux", 0)] {
            let db = Connection::open(temp.file()).unwrap();
            let opposite = [
                ("synchronous", 1),
                ("fullfsync", 1 - full_fsync),
                ("foreign_keys", 0),
                ("recursive_triggers", 0),
                ("wal_autocheckpoint", 1000),
            ];
            for (name, value) in opposite {
                db.pragma_update(None, name, value).unwrap();
            }
            assert_eq!(settings(&db), opposite.map(|(_, value)| value));
            let db = configured(db, system).unwrap();
            assert_eq!(settings(&db), [2, full_fsync, 1, 1, 0], "{system}");
        }
    }

    #[test]
    fn a_setting_that_sqlite_does_not_take_is_an_error() {
        // A database in memory has no write-ahead log, and SQLite does not call that an error.
        let error = write_connection(Path::new(":memory:")).unwrap_err();
        let message = "the database did not take the setting `journal_mode`";
        assert_eq!(error.to_string(), message);
    }

    /// A statement of 10, with the comment above it and the one behind its end.
    fn statement(start: &str) -> String {
        let (before, after) = SPEC.split_once(&format!("\n{start}")).unwrap();
        // A comment can hold the same characters as the end.
        let is_end = |line: &str| line.split("--").next().unwrap().trim_end().ends_with(");");
        let mut statement = String::new();
        for line in after.lines() {
            statement.push_str(line);
            if is_end(line) {
                break;
            }
            statement.push('\n');
        }
        let above = before.lines().rev();
        let mut above: Vec<&str> = above.take_while(|line| line.starts_with("--")).collect();
        above.reverse();
        above.push(start);
        format!("\n{}{statement}\n", above.join("\n"))
    }

    #[test]
    fn the_schema_holds_the_statements_of_10_word_for_word_and_nothing_unnamed() {
        for start in ["CREATE TABLE journal (", "CREATE TABLE config_effective ("] {
            let (_, statements) = SPEC.split_once(start).unwrap();
            let (statements, _) = statements.split_once("```").unwrap();
            assert!(MAIN_0001.contains(&format!("\n{start}{statements}")));
        }
        let of_0003 = "decisions trade_windows alert_inbox definitions definition_versions \
                       definition_refs evaluation_plans plan_members";
        let of_0004 = "trades order_contract_refs native_order_ids native_host_ids executions \
                       lots broker_positions allocations ledger_entries ledger_lines receipts \
                       shield_state config_receipts";
        let all = [
            (MAIN_0003, of_0003),
            (MAIN_0004, of_0004),
            (MAIN_0005, "orders"),
            (MAIN_0007, "exposure_reservations"),
        ];
        let added = MAIN_0006.lines().filter(|line| line.starts_with("ALTER"));
        let mut added: Vec<_> = added.collect();
        for (migration, tables) in all {
            for table in tables.split(' ') {
                let mut statement = statement(&format!("CREATE TABLE {table} ("));
                let start = format!("ALTER TABLE {table} ADD COLUMN ");
                added.retain(|line| {
                    let Some(column) = line.strip_prefix(&start) else {
                        return true;
                    };
                    // The line of 10 with this column, and its comment.
                    let column = format!("\n  {}, ", column.strip_suffix(';').unwrap());
                    let (before, after) = statement.split_once(&column).expect(&column);
                    let (comment, after) = after.split_once('\n').unwrap();
                    assert!(comment.trim_start().starts_with("-- "), "{comment}");
                    statement = format!("{before}\n{after}");
                    false
                });
                assert!(migration.contains(&statement), "{statement}");
            }
        }
        assert_eq!(added, [""; 0]);
        for index in ["native_host_ids_lookup", "journal_differences"] {
            let statement = statement(&format!("CREATE INDEX {index} ON "));
            assert!(MAIN_0004.contains(&statement), "{statement}");
        }
        let temp = Temp::new("schema");
        let db = write_connection(&temp.file()).unwrap();
        let expected = [
            "index definition_refs_target",
            "index journal_correlation",
            "index journal_differences",
            "index journal_idempotency",
            "index native_host_ids_lookup",
            "table alert_inbox",
            "table allocations",
            "table broker_positions",
            "table config_audit",
            "table config_effective",
            "table config_receipts",
            "table config_versions",
            "table decisions",
            "table definition_refs",
            "table definition_versions",
            "table definitions",
            "table evaluation_plans",
            "table executions",
            "table exposure_reservations",
            "table journal",
            "table ledger_entries",
            "table ledger_lines",
            "table lots",
            "table mode_state",
            "table native_host_ids",
            "table native_order_ids",
            "table order_contract_refs",
            "table orders",
            "table owner_profile",
            "table plan_members",
            "table receipts",
            "table shield_state",
            "table trade_windows",
            "table trades",
            "table update_state",
            "trigger definition_refs_no_delete",
            "trigger definition_refs_no_update",
            "trigger definition_versions_no_delete",
            "trigger definition_versions_no_update",
            "trigger definitions_no_delete",
            "trigger evaluation_plans_no_delete",
            "trigger evaluation_plans_no_update",
            "trigger journal_no_delete",
            "trigger journal_no_update",
            "trigger ledger_entries_no_delete",
            "trigger ledger_entries_no_update",
            "trigger ledger_lines_no_delete",
            "trigger ledger_lines_no_update",
            "trigger plan_members_no_delete",
            "trigger plan_members_no_update",
            "trigger receipts_no_delete",
            "trigger receipts_no_update",
        ];
        assert_eq!(objects(&db), expected);
    }

    #[test]
    fn a_journal_row_cannot_be_changed_or_deleted() {
        let temp = Temp::new("journal");
        let db = write_connection(&temp.file()).unwrap();
        add_journal_row(&db);
        let before = rows(&db, "journal");
        let replace = "INSERT OR REPLACE INTO journal SELECT seq, event_id, stream, stream_seq, \
                       type, schema_version, ts_ns, mono_ns, NULL, NULL, idempotency_key, \
                       payload, 8 FROM journal";
        for sql in [
            "UPDATE journal SET crc32c = 8",
            "DELETE FROM journal",
            replace,
        ] {
            assert_eq!(refused(&db, sql, []), "journal is append-only", "{sql}");
            assert_eq!(rows(&db, "journal"), before, "{sql}");
        }
    }

    /// T-A-007, 10 §1: each insert shares one key alone with the row.
    #[test]
    fn t_a_007_no_insert_replaces_a_journal_row_through_any_of_its_unique_keys() {
        let temp = Temp::new("replace");
        let db = write_connection(&temp.file()).unwrap();
        add_journal_row(&db);
        let before = rows(&db, "journal");
        let replace = |key: &str| {
            format!(
                "INSERT OR REPLACE INTO journal VALUES ({key}, 1, 1, 5, 6, NULL, NULL, x'03', \
                 x'04', 7)"
            )
        };
        // The row has the seq 1, the event_id x'01' and the place 1 in the stream config.
        for (key, values) in [
            ("seq", "1, x'11', 'mode', 2"),
            ("event_id", "2, x'01', 'mode', 2"),
            ("stream and stream_seq", "2, x'11', 'config', 1"),
        ] {
            let message = refused(&db, &replace(values), []);
            assert_eq!(message, "journal is append-only", "{key}");
            assert_eq!(rows(&db, "journal"), before, "{key}");
        }
        // Without the setting of 10 §1 no trigger fires, and the row is gone.
        db.pragma_update(None, "recursive_triggers", 0).unwrap();
        let replaced = db.execute(&replace("2, x'01', 'mode', 2"), []).unwrap();
        assert_eq!(replaced, 1);
        assert_ne!(rows(&db, "journal"), before);
    }

    /// Neither by an update nor by a delete, nor by an insert that replaces the row.
    #[test]
    fn t_stu_035_no_version_reference_or_plan_is_changed_and_no_definition_deleted() {
        let temp = Temp::new("definitions");
        let db = write_connection(&temp.file()).unwrap();
        db.execute_batch(
            "INSERT INTO definitions VALUES
               ('abc', 'SCANNER', 'USER', 'n', 'DRAFT', NULL, 1, NULL, 5, 5, 1, NULL);
             INSERT INTO definition_versions VALUES
               ('abc', 1, '{}', 'h', 1, 'OWNER_EDIT', NULL, NULL, NULL, NULL, 'OWNER', 5);
             INSERT INTO definition_refs VALUES ('abc', 1, 'INSTRUMENT', 'SPX');
             INSERT INTO evaluation_plans VALUES (1, 1, 'h', NULL, 5);
             INSERT INTO plan_members VALUES (1, 'abc', 1, 0);",
        )
        .unwrap();
        for (table, column) in [
            ("definition_versions", "body_json"),
            ("definition_refs", "target_id"),
            ("evaluation_plans", "plan_hash"),
            ("plan_members", "paused"),
        ] {
            let before = rows(&db, table);
            for sql in [
                format!("UPDATE {table} SET {column} = 7"),
                format!("DELETE FROM {table}"),
                format!("INSERT OR REPLACE INTO {table} SELECT * FROM {table}"),
            ] {
                let message = refused(&db, &sql, []);
                assert!(message.contains(" is never "), "{sql}: {message}");
                assert_eq!(rows(&db, table), before, "{sql}");
            }
        }
        let message = refused(&db, "DELETE FROM definitions", []);
        assert_eq!(message, "a definition is never deleted");
        db.execute("UPDATE definitions SET name = 'other'", [])
            .unwrap();
    }

    /// REQ-ACC-002, REQ-ACC-005: also by the engine itself. A mistake is put right by a later row.
    #[test]
    fn t_acc_005_no_entry_line_or_receipt_is_changed_or_deleted() {
        let temp = Temp::new("ledger");
        let db = write_connection(&temp.file()).unwrap();
        db.execute_batch(
            "INSERT INTO ledger_entries VALUES
               ('e', 'e', 'PAPER', 'ibkr', 'paper', 'A', 'USD', 5, 'DEPOSIT', NULL, NULL);
             INSERT INTO ledger_lines VALUES ('e', 1, 'CASH', 5, 0);
             INSERT INTO receipts VALUES ('r', 0, 't', 'PROVISIONAL', '1.00', '0.00', '0.00',
               '1.00', 'USD', 'RETURN_ON_PREMIUM', NULL, '1.00', NULL, 5, x'00');",
        )
        .unwrap();
        for (table, column, row) in [
            ("ledger_entries", "trade_id", "a ledger entry"),
            ("ledger_lines", "debit", "a ledger line"),
            ("receipts", "net", "a revision of a receipt"),
        ] {
            let before = rows(&db, table);
            for (sql, never) in [
                (format!("UPDATE {table} SET {column} = 7"), "changed"),
                (format!("DELETE FROM {table}"), "deleted"),
                (
                    format!("INSERT OR REPLACE INTO {table} SELECT * FROM {table}"),
                    "deleted",
                ),
            ] {
                let message = refused(&db, &sql, []);
                assert_eq!(message, format!("{row} is never {never}"), "{sql}");
                assert_eq!(rows(&db, table), before, "{sql}");
            }
        }
    }

    #[test]
    fn a_waiting_field_has_one_row_and_waits_for_one_of_two_things() {
        let temp = Temp::new("effective");
        let db = write_connection(&temp.file()).unwrap();
        let sql = "INSERT INTO config_effective VALUES (?1, '1', '2', 2, ?2)";
        for (field, waits_for) in [("a", "NEXT_FLAT"), ("b", "RESTART")] {
            assert_eq!(db.execute(sql, [field, waits_for]).unwrap(), 1);
        }
        let before = rows(&db, "config_effective");
        for waits_for in ["HOT", "NEXT_TRADE", "next_flat", ""] {
            let message = refused(&db, sql, ["c", waits_for]);
            assert!(message.starts_with("CHECK constraint failed"), "{message}");
        }
        let message = refused(&db, sql, ["a", "RESTART"]);
        assert_eq!(message, "UNIQUE constraint failed: config_effective.field");
        assert_eq!(rows(&db, "config_effective"), before);
    }

    #[test]
    fn the_version_and_audit_tables_have_the_columns_that_10_describes() {
        let temp = Temp::new("columns");
        let db = write_connection(&temp.file()).unwrap();
        let columns = |table: &str| -> Vec<String> {
            let sql = "SELECT concat_ws(' ', name, type, iif(\"notnull\", 'NOT NULL', NULL), \
                       'DEFAULT ' || dflt_value, iif(pk, 'KEY ' || pk, NULL)) \
                       FROM pragma_table_info(?1)";
            let mut query = db.prepare(sql).unwrap();
            let columns = query.query_map([table], |row| row.get(0)).unwrap();
            columns.map(Result::unwrap).collect()
        };
        let versions = [
            "version INTEGER KEY 1",
            "hash TEXT NOT NULL",
            "body TEXT NOT NULL",
            "cause TEXT NOT NULL",
            "ts_ns INTEGER NOT NULL",
        ];
        assert_eq!(columns("config_versions"), versions);
        let audit = [
            "version INTEGER NOT NULL KEY 1",
            "field TEXT NOT NULL KEY 2",
            "old_value TEXT NOT NULL",
            "new_value TEXT NOT NULL",
            "ts_ns INTEGER NOT NULL",
            "reason TEXT",
            "waits_for TEXT",
            "old_waiting INTEGER NOT NULL",
        ];
        assert_eq!(columns("config_audit"), audit);
    }

    #[test]
    fn an_audit_line_belongs_to_a_version_and_says_what_waits() {
        let temp = Temp::new("audit");
        let db = write_connection(&temp.file()).unwrap();
        let version = "INSERT INTO config_versions VALUES (1, 'h', '{}', 'OWNER_EDIT', 5)";
        assert_eq!(db.execute(version, []).unwrap(), 1);

        let sql = "INSERT INTO config_audit VALUES (?1, ?2, '1', '2', 5, NULL, ?3, ?4)";
        for line in [
            (1, "a", None, 0),
            (1, "b", Some("NEXT_FLAT"), 1),
            (1, "c", Some("RESTART"), 0),
        ] {
            assert_eq!(db.execute(sql, line).unwrap(), 1);
        }
        let before = rows(&db, "config_audit");
        for (line, message) in [
            ((1, "a", None, 0), "UNIQUE constraint failed"),
            ((2, "d", None, 0), "FOREIGN KEY constraint failed"),
            (
                (1, "d", Some("HOT"), 0),
                "CHECK constraint failed: waits_for",
            ),
            ((1, "d", Some(""), 0), "CHECK constraint failed: waits_for"),
            ((1, "d", None, 2), "CHECK constraint failed: old_waiting"),
            ((1, "d", None, -1), "CHECK constraint failed: old_waiting"),
        ] {
            let refusal = refused(&db, sql, line);
            assert!(refusal.starts_with(message), "{refusal}");
        }
        assert_eq!(rows(&db, "config_audit"), before);
    }

    #[test]
    fn t_rel_012_the_writer_refuses_every_older_schema_and_changes_nothing() {
        let temp = Temp::new("older");
        for version in 1..MAIN.len() {
            let mut db = Connection::open(temp.file()).unwrap();
            let migrations = Migrations::from_slice(&MAIN);
            migrations.to_version(&mut db, version).unwrap();
            drop(db);
            let before = fs::read(temp.file()).unwrap();

            let error = write_connection(&temp.file()).unwrap_err();
            assert!(matches!(error, OpenError::OlderVersion), "{error}");
            let message = "the database is that of an earlier build";
            assert_eq!(error.to_string(), message);
            assert!(fs::read(temp.file()).unwrap() == before, "{version}");
            assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
        }
    }

    #[test]
    fn a_migrated_file_has_every_version_and_no_log_beside_it() {
        let temp = Temp::new("migrated");
        let mut db = Connection::open(temp.file()).unwrap();
        let migrations = Migrations::from_slice(&MAIN);
        migrations.to_version(&mut db, 1).unwrap();
        db.pragma_update(None, "journal_mode", "wal").unwrap();
        add_journal_row(&db);
        drop(db);

        migrate(&temp.file(), &MAIN).unwrap();
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
        let db = Connection::open(temp.file()).unwrap();
        assert_eq!(pragma::<String>(&db, "journal_mode"), "delete");
        assert_eq!(pragma::<usize>(&db, "user_version"), MAIN.len());
        assert_eq!(rows(&db, "journal").len(), 1);
        drop(db);

        // Unlike the writer, it makes no file.
        fs::remove_file(temp.file()).unwrap();
        let error = migrate(&temp.file(), &MAIN).unwrap_err();
        assert!(matches!(error, OpenError::Sqlite(_)), "{error}");
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
    }

    /// A trade and its allocation in a file of the fourth schema version.
    const A_TRADE: &str = "\
        INSERT INTO trades VALUES ('t', 'PAPER', 'ibkr', 'paper', 'D', NULL, 'o', 'p', NULL, NULL, \
            NULL, NULL, NULL, NULL, 'SPX', 'SINGLE', 's', NULL, NULL, 1, NULL, NULL, NULL, NULL, \
            NULL, 1); \
        INSERT INTO allocations VALUES ('a', 'k', 't', NULL, 'SINGLE', 'p', 0, NULL, 'n', 0, 0, 0);";
    /// The fifth migration builds two tables again. Every row of them, and every row that refers to
    /// one, stands afterwards, and the references are still checked.
    #[test]
    fn the_orders_of_a_file_are_kept_when_their_table_is_built_again() {
        let temp = Temp::new("orders");
        let mut db = writable(Connection::open(temp.file()).unwrap()).unwrap();
        let migrations = Migrations::from_slice(&MAIN);
        migrations.to_version(&mut db, 4).unwrap();
        db.execute_batch(A_TRADE).unwrap();
        let fill = "\
            INSERT INTO orders VALUES ('1', 't', 'k', 'a', 'ENTRY', 'BUY', 'LMT', 3, '1.5', 's', \
                1, '1.4', 5, 6, 'r', 'e', 'v', 'w'); \
            INSERT INTO orders VALUES ('2', 't', 'k', 'a', 'EXIT', 'SELL', 'MKT', 2, NULL, 's', \
                0, NULL, 7, 8, NULL, NULL, NULL, NULL); \
            INSERT INTO order_contract_refs VALUES ('1', 'c', 'n', 1); \
            INSERT INTO native_order_ids VALUES ('2', 'ibkr', 'paper', 'D', '7', '1', 'I'); \
            INSERT INTO exposure_reservations VALUES ('1', 'a', '1', 'ENTRY_BUY', 3, 9, 'HELD');";
        db.execute_batch(fill).unwrap();
        let tables = [
            "orders",
            "order_contract_refs",
            "native_order_ids",
            "exposure_reservations",
        ];
        let all = |db: &Connection| tables.map(|table| rows(db, table));
        let before = all(&db);

        migrations.to_version(&mut db, 5).unwrap();
        assert_eq!(all(&db), before);
        assert_eq!(rows(&db, "pragma_foreign_key_check"), [[]; 0]);
        for table in tables.iter().skip(1) {
            let sql = format!("UPDATE {table} SET order_id = '3'");
            let message = refused(&db, &sql, []);
            assert!(message.starts_with("FOREIGN KEY"), "{table}: {message}");
        }
        for (table, column) in [("orders", "role"), ("exposure_reservations", "kind")] {
            let set = |value| format!("UPDATE {table} SET {column} = '{value}'");
            assert!(db.execute(&set("UNKNOWN"), []).unwrap() > 0);
            let message = refused(&db, &set("OTHER"), []);
            assert!(message.starts_with("CHECK"), "{table}: {message}");
        }
    }

    /// The seventh migration builds `exposure_reservations` again, so that an exit that buys has its
    /// own word (10 §3, ADR-0060). The rows are those that a rebuild from the journal gives (10 §10).
    #[test]
    fn an_exit_that_buys_is_exit_buy_after_the_migration_and_nothing_else_changes() {
        let temp = Temp::new("exit-buy");
        let mut db = writable(Connection::open(temp.file()).unwrap()).unwrap();
        let migrations = Migrations::from_slice(&MAIN);
        migrations.to_version(&mut db, 4).unwrap();
        db.execute_batch(A_TRADE).unwrap();
        let fill = "\
            INSERT INTO orders VALUES ('1', 't', 'k', 'a', 'ENTRY', 'BUY', 'LMT', 3, '1.5', 's', \
                1, '1.4', 5, 6, NULL, NULL, NULL, NULL); \
            INSERT INTO orders VALUES ('2', 't', 'k', 'a', 'EXIT', 'SELL', 'MKT', 2, NULL, 's', \
                0, NULL, 7, 8, NULL, NULL, NULL, NULL); \
            INSERT INTO orders VALUES ('3', 't', 'k', 'a', 'EXIT', 'BUY', 'LMT', 1, '0.5', 's', \
                0, NULL, 7, 8, NULL, NULL, NULL, NULL); \
            INSERT INTO exposure_reservations VALUES ('1', 'a', '1', 'ENTRY_BUY', 3, 9, 'HELD'); \
            INSERT INTO exposure_reservations VALUES ('2', 'a', '2', 'EXIT_SELL', 2, 0, 'HELD'); \
            INSERT INTO exposure_reservations VALUES ('3', 'a', '3', 'EXIT_SELL', 1, 0, \
                'RELEASED');";
        db.execute_batch(fill).unwrap();
        migrations.to_version(&mut db, 6).unwrap();
        let before = rows(&db, "exposure_reservations");
        migrations.to_version(&mut db, 7).unwrap();
        let mut expected = before;
        expected[2][3] = Value::Text("EXIT_BUY".to_owned());
        assert_eq!(rows(&db, "exposure_reservations"), expected);
        assert_eq!(rows(&db, "pragma_foreign_key_check"), [[]; 0]);
        let sql = "UPDATE exposure_reservations SET order_id = '4'";
        assert!(refused(&db, sql, []).starts_with("FOREIGN KEY"));
        let message = refused(&db, "UPDATE exposure_reservations SET kind = 'OTHER'", []);
        assert!(message.starts_with("CHECK"), "{message}");
    }
    #[test]
    fn there_is_one_installed_build_or_none() {
        let temp = Temp::new("installed");
        let db = write_connection(&temp.file()).unwrap();
        assert_eq!(rows(&db, "update_state").len(), 0);
        let sql = "INSERT INTO update_state VALUES (?1, ?2)";
        assert_eq!(db.execute(sql, (1, "a")).unwrap(), 1);
        let message = refused(&db, sql, (2, "b"));
        assert!(message.starts_with("CHECK constraint failed"), "{message}");
        let message = refused(&db, "UPDATE update_state SET installed_build = NULL", []);
        assert!(
            message.starts_with("NOT NULL constraint failed"),
            "{message}"
        );
        assert_eq!(rows(&db, "update_state").len(), 1);
    }

    #[test]
    fn a_second_open_applies_nothing_and_keeps_every_row() {
        let temp = Temp::new("twice");
        let db = write_connection(&temp.file()).unwrap();
        add_journal_row(&db);
        let before = (objects(&db), rows(&db, "journal"));
        assert_eq!(pragma::<usize>(&db, "user_version"), MAIN.len());
        drop(db);

        let db = write_connection(&temp.file()).unwrap();
        assert_eq!((objects(&db), rows(&db, "journal")), before);
        assert_eq!(pragma::<usize>(&db, "user_version"), MAIN.len());
    }

    #[test]
    fn a_file_of_an_unknown_version_is_refused_and_not_written() {
        let temp = Temp::new("unknown");
        for version in [MAIN.len() as i32 + 1, i32::MAX, -1] {
            let db = Connection::open(temp.file()).unwrap();
            db.pragma_update(None, "user_version", version).unwrap();
            drop(db);
            let before = fs::read(temp.file()).unwrap();

            let error = write_connection(&temp.file()).unwrap_err();
            assert!(matches!(error, OpenError::UnknownVersion(_)), "{error}");
            let start = "this build does not know the schema version of the database: ";
            let message = error.to_string();
            assert!(message.starts_with(start), "{message}");
            assert!(message.len() > start.len(), "no cause: {message}");

            assert!(fs::read(temp.file()).unwrap() == before, "{version}");
            assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
        }
    }

    #[test]
    fn a_refused_file_keeps_what_its_write_ahead_log_holds() {
        let temp = Temp::new("log");
        let db = Connection::open(temp.file()).unwrap();
        // As after a crash: the log stays beside the file when the connection closes.
        db.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)
            .unwrap();
        let sql = "PRAGMA journal_mode = wal; CREATE TABLE newer (value); \
                   PRAGMA user_version = 99; INSERT INTO newer VALUES (7)";
        db.execute_batch(sql).unwrap();
        drop(db);
        let log = temp.0.join("intellect.db-wal");
        assert!(fs::metadata(log).unwrap().len() > 0);

        let error = write_connection(&temp.file()).unwrap_err();
        assert!(matches!(error, OpenError::UnknownVersion(_)), "{error}");

        let db = Connection::open(temp.file()).unwrap();
        assert_eq!(pragma::<i64>(&db, "user_version"), 99);
        assert_eq!(objects(&db), ["table newer"]);
        assert_eq!(rows(&db, "newer"), [[Value::Integer(7)]]);
    }

    #[test]
    fn a_read_only_file_is_refused() {
        let temp = Temp::new("read-only");
        drop(write_connection(&temp.file()).unwrap());
        let writable = fs::metadata(temp.file()).unwrap().permissions();
        let mut read_only = writable.clone();
        read_only.set_readonly(true);
        fs::set_permissions(temp.file(), read_only).unwrap();
        let result = write_connection(&temp.file());
        // Before any check, because Windows does not remove a read-only file.
        fs::set_permissions(temp.file(), writable).unwrap();

        let error = result.unwrap_err();
        assert!(matches!(error, OpenError::ReadOnly), "{error}");
        assert_eq!(error.to_string(), "the database file is read-only");
        write_connection(&temp.file()).unwrap();
    }

    #[test]
    fn two_versions_can_have_one_body_and_a_cause_can_be_new() {
        let temp = Temp::new("versions");
        let db = write_connection(&temp.file()).unwrap();
        // An owner who sets a value back, and a cause that only a later build writes.
        let sql = "INSERT INTO config_versions VALUES (?1, 'h', '{}', ?2, 5)";
        for (version, cause) in [(2, "OWNER_EDIT"), (4, "OWNER_EDIT"), (5, "ROLLBACK")] {
            assert_eq!(db.execute(sql, (version, cause)).unwrap(), 1);
        }
    }

    #[test]
    fn a_migration_that_fails_leaves_nothing_in_the_file() {
        let temp = Temp::new("fails");
        let db = Connection::open(temp.file()).unwrap();
        // The last table of the migration, so the statements before it have already run.
        db.execute("CREATE TABLE config_audit (other)", []).unwrap();
        drop(db);

        let error = write_connection(&temp.file()).unwrap_err();
        assert!(matches!(error, OpenError::Sqlite(_)), "{error}");
        let start = "cannot open the database: table config_audit already exists";
        assert!(error.to_string().starts_with(start), "{error}");

        let db = Connection::open(temp.file()).unwrap();
        assert_eq!(objects(&db), ["table config_audit"]);
        assert_eq!(pragma::<i64>(&db, "user_version"), 0);
    }

    #[test]
    fn a_file_that_cannot_be_opened_is_an_error() {
        let temp = Temp::new("not-opened");
        let other = "not a database\n".repeat(100);
        fs::write(temp.file(), &other).unwrap();
        for (path, cause) in [
            (temp.0.clone(), "unable to open database file"),
            (temp.file(), "file is not a database"),
        ] {
            let error = write_connection(&path).unwrap_err();
            assert!(matches!(error, OpenError::Sqlite(_)), "{error}");
            let start = format!("cannot open the database: {cause}");
            assert!(error.to_string().starts_with(&start), "{error}");
        }
        assert_eq!(fs::read(temp.file()).unwrap(), other.as_bytes());
    }
}
