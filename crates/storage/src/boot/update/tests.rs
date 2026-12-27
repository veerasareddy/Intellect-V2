//! The rows of 08 §Update by hand, on files of the first schema that the journal writer wrote.

mod missing;
mod positions;
mod undo;

use super::*;
use crate::copy::beside;
use crate::journal::{CAPACITY, CHECKPOINT_THRESHOLD, JournalWriter};
use crate::projection::{project, testing::rows};
use crate::read::{Configuration, ReadError};
use crate::sql_for_tests;
use intellect_core::event::{
    ConfigCause, ConfigChange, ConfigVersionApplied, Event, Record, WaitsFor,
};
use intellect_core::id::{EventId, IdempotencyKey};
use intellect_core::time::{MonoNs, TsNs};
use rusqlite::Connection;
use rusqlite::config::DbConfig;
use rusqlite::types::Value;
use rusqlite_migration::Migrations;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::process::{Command, exit};

const EARLIER: &str = "2.0.0 9876fed";
const BUILD: &str = "2.1.0 0123abc";
const LATER: &str = "2.2.0 4567cba";

/// The records of the database that the first build left.
const RECORDS: u64 = 120;

const COPYING: [Step; 5] = [
    Step::MakeFolder,
    Step::Copy,
    Step::CopyMore,
    Step::CheckCopy,
    Step::NameCopy,
];
const CHECKING: [Step; 2] = [Step::Rebuild, Step::TrySettings];
const PUTTING_BACK: [Step; 4] = [Step::EndLog, Step::CopyBack, Step::CheckBack, Step::PutBack];

/// Every step of an update, in order.
fn updated() -> Vec<Step> {
    [&COPYING[..], &[Step::Migrate, Step::Check], &CHECKING].concat()
}

/// A data directory under the system's temporary folder, removed at the end of the test.
struct Temp(DataDir);

impl Temp {
    fn new(test: &str) -> Self {
        let name = format!("intellect-update-{}-{test}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        Self(DataDir::open(Some(&dir)).unwrap())
    }

    /// With the database of the first build in it. As after the end of its process, a part of the
    /// records is only in the write-ahead log.
    fn first_build(test: &str) -> Self {
        let temp = Self::new(test);
        temp.write(&MAIN[..1], 1..=RECORDS / 2, false);
        temp.write(&MAIN[..1], RECORDS / 2 + 1..=RECORDS, true);
        temp
    }

    /// Adds these versions of the configuration to a file that has these migrations.
    fn write(&self, migrations: &[M], numbers: impl Iterator<Item = u64>, leaves_log: bool) {
        let lock = InstanceLock::take(&self.0).unwrap();
        let mut db = Connection::open(self.0.intellect_db()).unwrap();
        Migrations::from_slice(migrations)
            .to_latest(&mut db)
            .unwrap();
        db.pragma_update(None, "journal_mode", "wal").unwrap();
        db.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, leaves_log)
            .unwrap();
        let writer = JournalWriter::start_on(lock, db, u32::MAX, CAPACITY, project).unwrap();
        for number in numbers {
            writer.append(version(number)).unwrap();
        }
        writer.shutdown().unwrap();
    }

    fn entries(&self) -> Vec<String> {
        entries(self.0.path())
    }

    fn copies(&self) -> Vec<String> {
        if self.0.backups().exists() {
            entries(&self.0.backups())
        } else {
            Vec::new()
        }
    }

    /// The path of the one copy.
    fn copy(&self) -> PathBuf {
        let [name] = &self.copies()[..] else {
            panic!("{:?}", self.copies());
        };
        self.0.backups().join(name)
    }

    fn live(&self) -> Contents {
        let live = contents(&self.0.intellect_db());
        assert_eq!(live.1[0].len() as u64, RECORDS);
        live
    }

    fn edit(&self, sql: &str) {
        let db = Connection::open(self.0.intellect_db()).unwrap();
        db.execute_batch(sql).unwrap();
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.path());
    }
}

fn entries(dir: &Path) -> Vec<String> {
    let entries = fs::read_dir(dir).unwrap();
    let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = names.collect();
    names.sort();
    names
}

fn record(number: u64, stream: Stream, key: IdempotencyKey, event: Event) -> Record {
    let id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000 + u128::from(number);
    Record {
        event_id: EventId::from_bytes(id.to_be_bytes()).unwrap(),
        stream,
        ts_ns: TsNs(1_000),
        mono_ns: MonoNs(-5),
        causation_id: None,
        correlation_id: None,
        idempotency_key: key,
        event,
    }
}

/// Larger than four pages, so the file has many.
fn version(number: u64) -> Record {
    let applied = ConfigVersionApplied {
        number,
        body: format!("{{\"a\":\"{}\"}}", "x".repeat(20_000)),
        cause: ConfigCause::OwnerEdit,
        changes: vec![ConfigChange {
            field: "a".to_owned(),
            old: (number - 1).to_string(),
            new: number.to_string(),
            reason: None,
            waits_for: WaitsFor::Restart,
            old_was_waiting: number > 1,
        }],
    };
    let key = IdempotencyKey::from_bytes([9; 32]);
    let event = Event::ConfigVersionApplied(applied);
    record(number, Stream::Config, key, event)
}

/// What a file holds: the version of its schema and the rows of the tables that the first build
/// made. It has passed `integrity_check`.
type Contents = (usize, Vec<Vec<Vec<Value>>>);

/// Reads a second copy, so that the file and its logs stay as they are.
fn contents(path: &Path) -> Contents {
    let folder = path.with_file_name(format!("read-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    let file = folder.join("read.db");
    for end in ["", "-wal", "-journal"] {
        if beside(path, end).exists() {
            fs::copy(beside(path, end), beside(&file, end)).unwrap();
        }
    }
    let db = Connection::open(&file).unwrap();
    let pragma = |name| db.pragma_query_value(None, name, |row| row.get::<_, Value>(0));
    assert_eq!(pragma("integrity_check"), Ok(Value::Text("ok".to_owned())));
    let Ok(Value::Integer(version)) = pragma("user_version") else {
        panic!("no version");
    };
    let tables = [
        "journal WHERE type = 1",
        "config_versions",
        "config_audit",
        "config_effective",
    ];
    let rows = tables.map(|table| {
        let mut query = db.prepare(&format!("SELECT * FROM {table}")).unwrap();
        let columns = query.column_count();
        let rows = query.query_map([], |row| (0..columns).map(|i| row.get(i)).collect());
        rows.unwrap().map(Result::unwrap).collect::<Vec<_>>()
    });
    drop(db);
    fs::remove_dir_all(folder).unwrap();
    (version.try_into().unwrap(), rows.into())
}

/// The migrations of this build and one that only a later one has. The rebuild does not know it, so
/// the check of such an update fails there.
fn one_more() -> Vec<M<'static>> {
    let mut migrations = MAIN.to_vec();
    migrations.push(M::up("CREATE INDEX more ON config_versions (hash)"));
    migrations
}

/// Those of the build of a changed tree, which has the name and the number of migrations of this
/// one. The file lacks its last one.
fn changed_tree(temp: &Temp) -> Vec<M<'static>> {
    let (_, earlier) = MAIN.split_last().unwrap();
    temp.edit(&format!("PRAGMA user_version = {}", earlier.len()));
    let own = M::up("CREATE INDEX more ON config_versions (hash)");
    [earlier, &[own]].concat()
}

/// What a test does before a step, or the error that it gives there.
type Before<'a> = &'a dyn Fn(Step) -> io::Result<()>;

/// A start of a build, up to the point where the engine goes on.
struct Start<'a> {
    build: Option<&'a str>,
    /// The stored settings can be brought over to it.
    fits: bool,
    migrations: &'a [M<'a>],
    before: Before<'a>,
}

impl<'a> Start<'a> {
    fn of(build: &'a str) -> Self {
        Self {
            build: Some(build),
            fits: true,
            migrations: &MAIN,
            before: &|_| Ok(()),
        }
    }

    /// The answer, and the steps that were taken for it.
    fn open(&self, temp: &Temp) -> (Result<bool, UpdateError>, Vec<Step>) {
        let _lock = InstanceLock::take(&temp.0).unwrap();
        self.open_locked(&temp.0)
    }

    fn open_locked(&self, dir: &DataDir) -> (Result<bool, UpdateError>, Vec<Step>) {
        let steps = RefCell::new(Vec::new());
        let update = Update {
            dir,
            build: self.build,
            migrations: self.migrations,
            before: &|step| {
                // Each part of the copy is one.
                if steps.borrow().last() != Some(&step) {
                    steps.borrow_mut().push(step);
                }
                (self.before)(step)
            },
        };
        let opened = update.run(|reader| {
            assert_eq!(reader.configuration().unwrap().unwrap().version, RECORDS);
            if self.fits {
                Ok(())
            } else {
                Err(io::Error::other("no value is named for a"))
            }
        });
        (opened, steps.into_inner())
    }

    /// The same, and then what the engine does: the journal writer starts, and a build that is new
    /// journals its version. `at` hears how far it came.
    fn whole(&self, dir: &DataDir, at: &dyn Fn(&str)) -> Result<bool, UpdateError> {
        let lock = InstanceLock::take(dir).unwrap();
        let is_new = self.open_locked(dir).0?;
        at("Opened");
        let writer = JournalWriter::start_locked(lock, dir, CHECKPOINT_THRESHOLD, |_| ()).unwrap();
        at("WriterStarted");
        if is_new {
            let build = self.build.unwrap().to_owned();
            let key = UpdateStateChanged::installed_key(&build);
            let event = Event::UpdateStateChanged(UpdateStateChanged::Installed { build });
            let last = 10_000 + last_seq(dir);
            let seq = writer.append(record(last, Stream::System, key, event));
            writer.wait_durable(seq.unwrap()).unwrap();
            at("VersionJournaled");
        }
        writer.shutdown().unwrap();
        Ok(is_new)
    }

    fn run(&self, temp: &Temp) -> Result<bool, UpdateError> {
        self.whole(&temp.0, &|_| ())
    }
}

fn last_seq(dir: &DataDir) -> u64 {
    let db = Connection::open(dir.intellect_db()).unwrap();
    db.query_row("SELECT max(seq) FROM journal", [], |row| row.get(0))
        .unwrap()
}

/// The builds that journaled their version, in their order, and the one that the table names.
fn builds(temp: &Temp) -> (Vec<String>, Option<String>) {
    let db = Connection::open(temp.0.intellect_db()).unwrap();
    let sql = "SELECT payload FROM journal WHERE type = 41 ORDER BY seq";
    let mut query = db.prepare(sql).unwrap();
    let payloads = query.query_map([], |row| row.get::<_, Vec<u8>>(0)).unwrap();
    // One byte for the case and one for the length.
    let builds = payloads.map(|payload| String::from_utf8(payload.unwrap()[2..].to_vec()).unwrap());
    let sql = "SELECT installed_build FROM update_state";
    let installed = db.query_row(sql, [], |row| row.get(0)).optional();
    (builds.collect(), installed.unwrap())
}

fn full(at: Step) -> impl Fn(Step) -> io::Result<()> {
    move |step| {
        if step == at {
            Err(ErrorKind::StorageFull.into())
        } else {
            Ok(())
        }
    }
}

/// The data is as the first build left it, and the message says so.
fn assert_not_updated(temp: &Temp, opened: Result<bool, UpdateError>, before: &Contents) {
    let error = opened.unwrap_err();
    assert!(matches!(error, UpdateError::NotUpdated { .. }), "{error:?}");
    assert!(temp.live() == *before, "{error:?}");
    assert!(!temp.entries().contains(&"intellect.db.partial".to_owned()));
    assert!(!temp.copies().contains(&"before-update.partial".to_owned()));
}

#[test]
fn t_fsm_330_without_a_database_a_start_is_normal_and_makes_nothing() {
    let temp = Temp::new("none");
    // The first start of a run that ended while SQLite made the file left an empty one.
    for has_file in [false, true] {
        if has_file {
            fs::write(temp.0.intellect_db(), "").unwrap();
        }
        let before = temp.entries();
        for build in [Some(BUILD), None] {
            let start = Start {
                build,
                ..Start::of(BUILD)
            };
            let (opened, steps) = start.open(&temp);
            assert_eq!(opened.unwrap(), build.is_some());
            assert_eq!(steps, []);
        }
        if has_file {
            assert_eq!(temp.entries(), before);
            assert_eq!(fs::read(temp.0.intellect_db()).unwrap(), b"");
        }
    }
}

#[test]
fn a_file_that_does_not_say_what_it_is_is_no_empty_one_and_stays_as_it_is() {
    let temp = Temp::new("not-ours");
    // A start makes the file of the lock.
    drop(InstanceLock::take(&temp.0).unwrap());
    let other: [&dyn Fn(); 4] = [
        &|| temp.edit("CREATE TABLE other (a)"),
        &|| temp.edit("PRAGMA user_version = 2"),
        &|| temp.edit("PRAGMA user_version = -1"),
        &|| fs::write(temp.0.intellect_db(), "text and no database".repeat(9)).unwrap(),
    ];
    for write in other {
        write();
        let before = files(&temp);
        let (opened, steps) = Start::of(BUILD).open(&temp);
        assert!(
            matches!(opened, Err(UpdateError::NotOpened { copy: None, .. })),
            "{opened:?}"
        );
        assert_eq!(steps, []);
        assert!(files(&temp) == before);
        fs::remove_file(temp.0.intellect_db()).unwrap();
    }
}

#[test]
fn t_fsm_330_a_build_whose_version_is_journaled_starts_normally() {
    let temp = Temp::first_build("known");
    assert!(Start::of(EARLIER).run(&temp).unwrap());
    // No migration lies between these two.
    assert!(Start::of(BUILD).run(&temp).unwrap());
    let journaled = (
        vec![EARLIER.to_owned(), BUILD.to_owned()],
        Some(BUILD.to_owned()),
    );
    assert_eq!(builds(&temp), journaled);
    let entries = temp.entries();
    // The earlier one again: it is known here, whatever the table names.
    for build in [EARLIER, BUILD, EARLIER] {
        let start = Start {
            fits: false,
            ..Start::of(build)
        };
        let (opened, steps) = start.open(&temp);
        assert!(!opened.unwrap());
        assert_eq!(steps, []);
        assert!(!start.run(&temp).unwrap());
        assert_eq!(builds(&temp), journaled);
        assert_eq!(temp.entries(), entries);
    }

    // Its integrity check is that of every start and undoes nothing.
    temp.edit("DROP TRIGGER journal_no_update; UPDATE journal SET crc32c = 1 WHERE seq = 7");
    let (opened, steps) = Start::of(BUILD).open(&temp);
    let error = opened.unwrap_err();
    let is_damage = matches!(
        error,
        UpdateError::Integrity(IntegrityError::Checksum { seq: 7 })
    );
    assert!(is_damage, "{error:?}");
    assert_eq!(steps, []);
}

#[test]
fn t_fsm_339_a_new_build_with_the_same_schema_is_checked_without_a_copy() {
    let temp = Temp::first_build("same-schema");
    Start::of(EARLIER).run(&temp).unwrap();
    let copies = temp.copies();
    let (opened, steps) = Start::of(BUILD).open(&temp);
    assert!(opened.unwrap());
    assert_eq!(steps, CHECKING);
    // It has not journaled its version, so the next start checks again.
    assert_eq!(Start::of(BUILD).open(&temp).1, CHECKING);
    assert_eq!(temp.copies(), copies);

    // A build without a name is checked at every start and has no version to journal.
    let unknown = Start {
        build: None,
        ..Start::of(BUILD)
    };
    for _ in 0..2 {
        assert!(!unknown.run(&temp).unwrap());
        assert_eq!(unknown.open(&temp).1, CHECKING);
    }
    assert_eq!(builds(&temp).0, [EARLIER]);
}

#[test]
fn t_fsm_331_an_older_schema_is_copied_migrated_and_checked_in_this_order() {
    let temp = Temp::first_build("older");
    let (opened, steps) = Start::of(BUILD).open(&temp);
    assert!(opened.unwrap());
    assert_eq!(steps, updated());
}

#[test]
fn t_fsm_331_a_known_build_that_got_a_migration_goes_the_same_way() {
    let temp = Temp::first_build("older-known");
    Start::of(BUILD).run(&temp).unwrap();
    let before = temp.live();
    // As the build of a changed tree, which keeps its name.
    let migrations = one_more();
    let start = Start {
        migrations: &migrations,
        ..Start::of(BUILD)
    };
    let (opened, steps) = start.open(&temp);
    let checked = [Step::Migrate, Step::Check, Step::Rebuild];
    assert_eq!(steps, [&COPYING[..], &checked, &PUTTING_BACK].concat());
    assert_not_updated(&temp, opened, &before);

    // One that passes the check. The journal holds the version already and takes it only once.
    let migrations = changed_tree(&temp);
    let start = Start {
        migrations: &migrations,
        ..Start::of(BUILD)
    };
    let (opened, steps) = start.open(&temp);
    assert!(!opened.unwrap());
    assert_eq!(steps, updated());
}

#[test]
fn t_fsm_332_a_newer_schema_is_refused_and_not_one_byte_is_written() {
    let temp = Temp::first_build("newer");
    Start::of(LATER).run(&temp).unwrap();
    // A start of the newer build ended in the middle of something.
    for half in ["intellect.db.partial", "backups/before-update.partial"] {
        fs::write(temp.0.path().join(half), "not mine").unwrap();
    }
    let refused = |temp: &Temp, build: &str| {
        let before = (files(temp), temp.copies());
        let (opened, steps) = Start::of(build).open(temp);
        assert_eq!(steps, []);
        assert!((files(temp), temp.copies()) == before, "{build}");
        let UpdateError::Refused { needed } = opened.unwrap_err() else {
            panic!("not refused");
        };
        needed
    };
    temp.edit("PRAGMA user_version = 9");
    assert_eq!(refused(&temp, BUILD).as_deref(), Some(LATER));
    // It cannot be this build itself that made what this build does not know.
    assert_eq!(refused(&temp, LATER), None);
    temp.edit("ALTER TABLE update_state RENAME COLUMN installed_build TO other");
    assert_eq!(refused(&temp, BUILD), None);

    // With records that are only in the log, as after the end of its process.
    let temp = Temp::first_build("newer-log");
    let db = Connection::open(temp.0.intellect_db()).unwrap();
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)
        .unwrap();
    db.pragma_update(None, "user_version", 9).unwrap();
    drop(db);
    assert!(temp.entries().contains(&"intellect.db-wal".to_owned()));
    assert_eq!(refused(&temp, BUILD), None);
}

/// The bytes of every file but the index of the log, which SQLite makes again for each reader.
fn files(temp: &Temp) -> BTreeMap<String, Vec<u8>> {
    let names = temp.entries().into_iter();
    let names = names.filter(|name| name != "intellect.db-shm" && name != "backups");
    names
        .map(|name| {
            let bytes = fs::read(temp.0.path().join(&name)).unwrap();
            (name, bytes)
        })
        .collect()
}

#[test]
fn t_fsm_332_the_newer_build_that_did_not_finish_is_named_by_its_copy() {
    let temp = Temp::first_build("newer-unfinished");
    // It migrated, and its process ended before it journaled its version.
    assert!(Start::of(BUILD).open(&temp).0.unwrap());
    let first = Start {
        migrations: &MAIN[..1],
        ..Start::of(EARLIER)
    };
    let before = files(&temp);
    let error = first.open(&temp).0.unwrap_err();
    assert!(files(&temp) == before);
    let text = "a newer build has changed this data, and this build cannot use it. Nothing was \
                changed and nothing is connected. Install this build again: 2.1.0 0123abc.";
    assert_eq!(error.to_string(), text);

    // Other builds did the same after it, each without a record. The last one is needed, and it is
    // not the last one by its name.
    for version in 2..=12 {
        let name = format!("before-update_schema-{version}_seq-{RECORDS}_by-{version}.0.db");
        fs::write(temp.0.backups().join(name), "a copy").unwrap();
    }
    temp.edit("PRAGMA user_version = 13");
    let error = first.open(&temp).0.unwrap_err();
    assert!(error.to_string().ends_with(" again: 12.0."), "{error}");

    // A build without a name made it.
    let temp = Temp::first_build("newer-unknown");
    let unknown = Start {
        build: None,
        ..Start::of(BUILD)
    };
    unknown.open(&temp).0.unwrap();
    let error = first.open(&temp).0.unwrap_err();
    assert!(error.to_string().ends_with(" Install a newer build."));
}

#[test]
fn t_fsm_333_the_copy_is_whole_and_named_before_the_file_is_migrated() {
    let temp = Temp::first_build("copy");
    let before = temp.live();
    assert_eq!(before.0, 1);
    let is_checked = RefCell::new(false);
    let start = Start {
        before: &|step| {
            if step == Step::NameCopy {
                // Until now it is no copy.
                assert_eq!(temp.copies(), ["before-update.partial"]);
            }
            if step == Step::Migrate {
                let name = "before-update_schema-1_seq-120_by-2.1.0 0123abc.db";
                assert_eq!(temp.copies(), [name]);
                assert!(contents(&temp.copy()) == before);
                assert!(temp.live() == before);
                *is_checked.borrow_mut() = true;
            }
            Ok(())
        },
        ..Start::of(BUILD)
    };
    start.run(&temp).unwrap();
    assert!(is_checked.into_inner());
    // It stays, needs no other file, and a build that knows only the first schema opens it.
    assert_eq!(temp.copies().len(), 1);
    assert!(contents(&temp.copy()) == before);
    let mut copy = Connection::open(temp.copy()).unwrap();
    Migrations::from_slice(&MAIN[..1])
        .to_latest(&mut copy)
        .unwrap();
}

#[test]
fn t_fsm_335_all_migrations_are_one_transaction_and_the_file_is_whole_in_itself() {
    let temp = Temp::first_build("migrated");
    let before = temp.live();
    let start = Start {
        before: &|step| {
            if step == Step::Check {
                assert_eq!(temp.entries(), ["backups", "instance.lock", "intellect.db"]);
                let now = temp.live();
                assert_eq!(now.0, MAIN.len());
                assert!(now.1 == before.1);
            }
            Ok(())
        },
        ..Start::of(BUILD)
    };
    assert_eq!(start.open(&temp).1, updated());
}

#[test]
fn t_fsm_336_after_the_checks_the_engine_starts_and_the_build_is_journaled_once() {
    let temp = Temp::first_build("checked");
    let before = temp.live();
    // Neither the bars nor the recordings are part of an update.
    fs::write(temp.0.market_db(), "bars").unwrap();
    fs::create_dir(temp.0.recordings()).unwrap();
    fs::write(temp.0.recordings().join("day.db"), "ticks").unwrap();
    for is_first in [true, false, false] {
        assert_eq!(Start::of(BUILD).run(&temp).unwrap(), is_first);
        let journaled = (vec![BUILD.to_owned()], Some(BUILD.to_owned()));
        assert_eq!(builds(&temp), journaled);
        assert!(temp.live().1 == before.1);
    }
    let entries = temp.entries();
    let expected = [
        "backups",
        "instance.lock",
        "intellect.db",
        "market.db",
        "recordings",
    ];
    assert_eq!(entries, expected);
    assert_eq!(fs::read(temp.0.market_db()).unwrap(), b"bars");
    let recording = fs::read(temp.0.recordings().join("day.db"));
    assert_eq!(recording.unwrap(), b"ticks");
}

#[test]
fn t_fsm_334_a_copy_that_fails_leaves_the_file_as_it_was() {
    let temp = Temp::first_build("copy-fails");
    let before = temp.live();
    for step in [
        Step::MakeFolder,
        Step::Copy,
        Step::CheckCopy,
        Step::NameCopy,
        Step::Migrate,
    ] {
        let start = Start {
            before: &full(step),
            ..Start::of(BUILD)
        };
        let (opened, steps) = start.open(&temp);
        assert_eq!(steps.last(), Some(&step));
        assert_not_updated(&temp, opened, &before);
        // Only a copy that is whole has its name.
        assert_eq!(temp.copies().len(), usize::from(step == Step::Migrate));
    }

    let partial = temp.0.backups().join("before-update.partial");
    let start = Start {
        before: &|step| {
            if step == Step::CheckCopy {
                let mut bytes = fs::read(&partial)?;
                // Two pages of the many.
                let middle = bytes.len() / 2 / 4096 * 4096;
                bytes[middle..middle + 8192].fill(0xff);
                fs::write(&partial, bytes)?;
            }
            Ok(())
        },
        ..Start::of(BUILD)
    };
    let opened = start.open(&temp).0;
    let text = opened.as_ref().unwrap_err().to_string();
    let damaged = "the update did not work: the copy of your data is damaged: ";
    assert!(text.starts_with(damaged), "{text}");
    assert_not_updated(&temp, opened, &before);

    // SQLite itself cannot write the copy.
    fs::create_dir(&partial).unwrap();
    let error = Start::of(BUILD).open(&temp).0.unwrap_err();
    let not_copied = "the update did not work: cannot copy the database: ";
    assert!(error.to_string().starts_with(not_copied), "{error}");
    assert!(temp.live() == before);

    fs::remove_dir_all(temp.0.backups()).unwrap();
    fs::write(temp.0.backups(), "a file in its place").unwrap();
    let (opened, steps) = Start::of(BUILD).open(&temp);
    assert_eq!(steps, [Step::MakeFolder]);
    let error = opened.unwrap_err();
    assert!(matches!(error, UpdateError::NotUpdated { .. }), "{error:?}");
    fs::remove_file(temp.0.backups()).unwrap();
    assert!(temp.live() == before);
    assert!(Start::of(BUILD).run(&temp).unwrap());
}

#[test]
fn t_fsm_334_a_damaged_file_of_an_earlier_build_is_not_copied() {
    let temp = Temp::first_build("older-damaged");
    temp.edit("DROP TRIGGER journal_no_update; UPDATE journal SET crc32c = 1 WHERE seq = 7");
    let before = temp.live();
    let (opened, steps) = Start::of(BUILD).open(&temp);
    assert_eq!(steps, []);
    let text = opened.as_ref().unwrap_err().to_string();
    assert!(text.contains("journal row 7 is wrong"), "{text}");
    assert_not_updated(&temp, opened, &before);
    assert!(temp.copies().is_empty());
}

#[test]
fn t_fsm_334_a_migration_that_fails_takes_every_other_with_it_and_nothing_is_put_back() {
    let temp = Temp::first_build("migration-fails");
    let before = temp.live();
    // SQLite's own error for a full disk, without filling one: the file may not grow.
    let is_full = "PRAGMA max_page_count = 1; CREATE TABLE more (a);
                   INSERT INTO more VALUES (zeroblob(100000));";
    let is_wrong = "CREATE TABLE more (a); SELECT nothing FROM nowhere;";
    for last in [is_wrong, is_full] {
        let mut migrations = MAIN.to_vec();
        migrations.push(M::up(last));
        let start = Start {
            migrations: &migrations,
            ..Start::of(BUILD)
        };
        let (opened, steps) = start.open(&temp);
        assert_eq!(steps, [&COPYING[..], &[Step::Migrate]].concat());
        if last == is_full {
            let text = opened.as_ref().unwrap_err().to_string();
            assert!(text.contains("database or disk is full"), "{text}");
        }
        assert_not_updated(&temp, opened, &before);
        // The next try writes the same copy again.
        assert!(contents(&temp.copy()) == before);
    }
    let sql = "SELECT count(*) FROM sqlite_schema WHERE name IN ('update_state', 'more')";
    let db = Connection::open(temp.0.intellect_db()).unwrap();
    let count: u64 = db.query_row(sql, [], |row| row.get(0)).unwrap();
    assert_eq!(count, 0);
}

#[test]
fn t_fsm_337_after_a_failed_check_the_copy_is_back_and_stays_a_copy_too() {
    let temp = Temp::first_build("check-fails");
    let before = temp.live();
    let damage = |sql: &'static str| {
        let temp = &temp;
        move |step| {
            if step == Step::Check {
                temp.edit(sql);
            }
            Ok(())
        }
    };
    let unsound =
        damage("DROP TRIGGER journal_no_update; UPDATE journal SET crc32c = 1 WHERE seq = 7");
    let other_rows = damage("UPDATE config_audit SET new_value = 'x' WHERE version = 7");
    let tries: [(Before, bool, Step, &str); 5] = [
        (&full(Step::Check), true, Step::Check, "cannot write"),
        (&unsound, true, Step::Check, "journal row 7 is wrong"),
        (&full(Step::Rebuild), true, Step::Rebuild, "cannot write"),
        (&other_rows, true, Step::Rebuild, "the table `config_audit`"),
        (
            &|_| Ok(()),
            false,
            Step::TrySettings,
            "your settings do not fit this build: no value is named for a",
        ),
    ];
    for (fails, fits, last, cause) in tries {
        let start = Start {
            fits,
            before: fails,
            ..Start::of(BUILD)
        };
        let (opened, steps) = start.open(&temp);
        let taken = updated().into_iter().take_while(|step| *step != last);
        let expected: Vec<Step> = taken.chain([last]).chain(PUTTING_BACK).collect();
        assert_eq!(steps, expected);
        let text = opened.as_ref().unwrap_err().to_string();
        assert!(text.contains(cause), "{text}");
        assert_not_updated(&temp, opened, &before);
        assert_eq!(temp.entries(), ["backups", "instance.lock", "intellect.db"]);
        assert!(contents(&temp.copy()) == before);
    }
    assert!(Start::of(BUILD).run(&temp).unwrap());
}

#[test]
fn t_fsm_337_without_a_migration_since_the_last_version_nothing_is_put_back() {
    let temp = Temp::first_build("check-fails-at-once");
    // Its copy is there, and it is from before this version.
    Start::of(EARLIER).run(&temp).unwrap();
    let before = temp.live();
    let start = Start {
        fits: false,
        ..Start::of(BUILD)
    };
    for _ in 0..2 {
        let (opened, steps) = start.open(&temp);
        assert_eq!(steps, CHECKING);
        let text = opened.as_ref().unwrap_err().to_string();
        let end = " or install the earlier build again: 2.0.0 9876fed.";
        assert!(text.ends_with(end), "{text}");
        assert_not_updated(&temp, opened, &before);
        assert_eq!(builds(&temp).0, [EARLIER]);
    }
    // The earlier build goes on.
    assert!(!Start::of(EARLIER).run(&temp).unwrap());

    // The last version counts and not the first: this copy lies between the two.
    let name = format!("before-update_schema-1_seq-{}_by-{BUILD}.db", RECORDS + 1);
    fs::copy(temp.copy(), temp.0.backups().join(name)).unwrap();
    Start::of(BUILD).run(&temp).unwrap();
    let start = Start {
        fits: false,
        ..Start::of(LATER)
    };
    let (opened, steps) = start.open(&temp);
    assert_eq!(steps, CHECKING);
    assert_not_updated(&temp, opened, &before);
    assert_eq!(builds(&temp).0, [EARLIER, BUILD]);
}

#[test]
fn t_fsm_337_no_log_of_the_migrated_file_stays_beside_the_copy_that_went_back() {
    let temp = Temp::first_build("undone-with-log");
    let before = temp.live();
    assert!(Start::of(BUILD).open(&temp).0.unwrap());
    // Its process wrote something, which is only in the log, and ended before the version.
    let db = Connection::open(temp.0.intellect_db()).unwrap();
    db.pragma_update(None, "journal_mode", "wal").unwrap();
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)
        .unwrap();
    db.execute_batch("CREATE INDEX more ON config_versions (hash)")
        .unwrap();
    drop(db);
    assert!(temp.entries().contains(&"intellect.db-wal".to_owned()));
    let start = Start {
        fits: false,
        ..Start::of(BUILD)
    };
    assert_not_updated(&temp, start.open(&temp).0, &before);
    assert_eq!(temp.entries(), ["backups", "instance.lock", "intellect.db"]);
}

#[test]
fn t_fsm_337_the_copy_of_a_later_build_that_was_undone_does_not_go_back() {
    let temp = Temp::first_build("later-undone");
    Start::of(EARLIER).run(&temp).unwrap();
    let before = temp.live();
    let migrations = one_more();
    let later = Start {
        migrations: &migrations,
        ..Start::of(LATER)
    };
    assert_not_updated(&temp, later.open(&temp).0, &before);
    assert_eq!(temp.copies().len(), 2);
    // The earlier build can have written more since that copy, which has this schema.
    let start = Start {
        fits: false,
        ..Start::of(BUILD)
    };
    let (opened, steps) = start.open(&temp);
    assert_eq!(steps, CHECKING);
    assert_not_updated(&temp, opened, &before);
}

#[test]
fn t_fsm_337_the_copy_goes_back_also_when_the_last_version_is_its_last_record() {
    let temp = Temp::first_build("nothing-since");
    Start::of(EARLIER).run(&temp).unwrap();
    let before = temp.live();
    let migrations = one_more();
    let later = Start {
        migrations: &migrations,
        ..Start::of(LATER)
    };
    let fails = Start {
        before: &full(Step::EndLog),
        ..later
    };
    let opened = fails.open(&temp).0;
    assert!(matches!(opened, Err(UpdateError::NotPutBack { .. })));
    assert_eq!(temp.live().0, migrations.len());
    let (opened, steps) = later.open(&temp);
    assert_eq!(steps, [&[Step::Rebuild][..], &PUTTING_BACK].concat());
    assert_not_updated(&temp, opened, &before);
}

#[test]
fn t_fsm_337_a_new_build_does_not_start_on_a_damaged_file_of_its_schema() {
    let temp = Temp::first_build("same-schema-damaged");
    Start::of(EARLIER).run(&temp).unwrap();
    let mut content = fs::read(temp.0.intellect_db()).unwrap();
    // The last byte of the count of free pages. Only `integrity_check` looks at it.
    content[39] ^= 1;
    fs::write(temp.0.intellect_db(), content).unwrap();
    let before = files(&temp);
    let (opened, steps) = Start::of(BUILD).open(&temp);
    assert_eq!(steps, []);
    let error = opened.unwrap_err();
    assert!(matches!(error, UpdateError::NotUpdated { .. }), "{error:?}");
    assert!(format!("{error:?}").contains("Freelist: size is "));
    // That is for the log, and tells the owner nothing.
    assert!(!error.to_string().contains("Freelist"), "{error}");
    assert!(files(&temp) == before);
}

#[test]
fn t_fsm_337_a_migration_that_another_start_or_build_made_is_undone_too() {
    let temp = Temp::first_build("check-fails-later");
    let before = temp.live();
    for build in [BUILD, LATER] {
        // Migrated and checked, but its version was never journaled.
        assert!(Start::of(BUILD).open(&temp).0.unwrap());
        let start = Start {
            fits: false,
            ..Start::of(build)
        };
        let (opened, steps) = start.open(&temp);
        assert_eq!(steps, [&CHECKING[..], &PUTTING_BACK].concat());
        assert_not_updated(&temp, opened, &before);
    }
}

#[test]
fn t_fsm_360_when_the_copy_cannot_go_back_it_stays_and_the_message_names_it() {
    for step in PUTTING_BACK {
        let temp = Temp::first_build(&format!("not-put-back-{step:?}"));
        let before = temp.live();
        let start = Start {
            fits: false,
            before: &full(step),
            ..Start::of(BUILD)
        };
        let error = start.open(&temp).0.unwrap_err();
        let UpdateError::NotPutBack { copy, .. } = &error else {
            panic!("{error:?}");
        };
        assert_eq!(*copy, temp.copy());
        let name = format!("That data is in \"{}\".", copy.display());
        assert!(error.to_string().contains(&name), "{error}");
        assert!(contents(copy) == before);
        // The name of the database still points at a whole file.
        let live = temp.live();
        assert_eq!(live.0, MAIN.len());
        assert!(live.1 == before.1);
        assert_eq!(temp.entries(), ["backups", "instance.lock", "intellect.db"]);

        // With space again the same build tries again: it puts the copy back, or it goes on.
        let start = Start {
            fits: step == Step::PutBack,
            ..Start::of(BUILD)
        };
        if start.fits {
            assert!(start.run(&temp).unwrap());
        } else {
            assert_not_updated(&temp, start.open(&temp).0, &before);
        }
    }
}

#[test]
fn t_fsm_360_a_copy_that_was_damaged_since_is_not_put_back() {
    let temp = Temp::first_build("copy-damaged");
    let start = Start {
        fits: false,
        before: &|step| {
            if step == Step::EndLog {
                let mut bytes = fs::read(temp.copy())?;
                let middle = bytes.len() / 2 / 4096 * 4096;
                bytes[middle..middle + 8192].fill(0xff);
                fs::write(temp.copy(), bytes)?;
            }
            Ok(())
        },
        ..Start::of(BUILD)
    };
    let error = start.open(&temp).0.unwrap_err();
    assert!(matches!(error, UpdateError::NotPutBack { .. }), "{error:?}");
    let damaged = "could not be put back: the copy of your data is damaged: ";
    assert!(error.to_string().contains(damaged), "{error}");
    assert_eq!(temp.live().0, MAIN.len());
}

#[test]
fn t_fsm_360_a_folder_of_copies_that_cannot_be_read_is_named() {
    let temp = Temp::first_build("copies-not-read");
    Start::of(BUILD).open(&temp).0.unwrap();
    let start = Start {
        fits: false,
        ..Start::of(BUILD)
    };
    fs::remove_dir_all(temp.0.backups()).unwrap();
    fs::write(temp.0.backups(), "a file in its place").unwrap();
    let error = start.open(&temp).0.unwrap_err();
    let UpdateError::NotPutBack { copy, .. } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(*copy, temp.0.backups());
    let text = format!("put back: cannot read \"{}\": ", copy.display());
    assert!(error.to_string().contains(&text), "{error}");

    // Without the folder no copy was ever made.
    fs::remove_file(temp.0.backups()).unwrap();
    let before = temp.live();
    assert_not_updated(&temp, start.open(&temp).0, &before);
}

/// The process of the kills. It is this test program again, and ends itself at the step that the
/// variable names. Without the variable it does nothing.
#[test]
fn the_process_that_ends_at_its_step() {
    let Ok(task) = std::env::var(CHILD) else {
        return;
    };
    let [dir, last, fits] = &task.split('|').collect::<Vec<_>>()[..] else {
        panic!("{task}");
    };
    // No destructor runs, so nothing is closed or removed.
    let end_at = |at: &str| {
        if at == *last {
            exit(ENDED);
        }
    };
    let mut migrations = MAIN.to_vec();
    if *last == "Transaction" {
        // Pages of the migration are in the file already, over those of the earlier build.
        let more = "CREATE TABLE more (a);
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 400)
             INSERT INTO more SELECT randomblob(9000) FROM n;
             UPDATE config_versions SET body = 'half'";
        migrations.push(M::up_with_hook(more, |tx: &rusqlite::Transaction| {
            tx.cache_flush().unwrap();
            exit(ENDED)
        }));
    }
    let start = Start {
        fits: *fits == "true",
        migrations: &migrations,
        before: &|step| {
            end_at(&format!("{step:?}"));
            Ok(())
        },
        ..Start::of(BUILD)
    };
    let dir = DataDir::open(Some(Path::new(dir))).unwrap();
    let _ = start.whole(&dir, &end_at);
}

const CHILD: &str = "INTELLECT_TEST_ENDS_AT";
const ENDED: i32 = 42;

/// Starts the build in a process of its own that ends at this step.
fn end_at(temp: &Temp, step: &str, fits: bool) {
    let test = "boot::update::tests::the_process_that_ends_at_its_step";
    let task = format!("{}|{step}|{fits}", temp.0.path().display());
    let mut child = Command::new(std::env::current_exe().unwrap());
    let output = child
        .args(["--exact", test])
        .env(CHILD, task)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(ENDED), "{step}: {output:?}");
}

#[test]
fn t_fsm_338_an_update_that_ends_at_any_step_goes_on_at_the_next_start() {
    let steps = updated().into_iter().map(|step| format!("{step:?}"));
    let mut steps: Vec<String> = steps.collect();
    steps.insert(COPYING.len() + 1, "Transaction".to_owned());
    // The rest of the start. After the last one there is nothing left to do.
    steps.extend(["Opened", "WriterStarted", "VersionJournaled"].map(str::to_owned));
    for (number, step) in steps.iter().enumerate() {
        let temp = Temp::first_build(&format!("ends-{number}"));
        let before = temp.live();
        end_at(&temp, step, true);
        if step == "Transaction" {
            // Without its journal the file is neither the old nor the new one.
            let half = fs::metadata(temp.0.intellect_db()).unwrap().len();
            assert!(half > fs::metadata(temp.copy()).unwrap().len() + 400 * 9_000);
            assert!(temp.entries().contains(&"intellect.db-journal".to_owned()));
        }
        let (version, rows) = temp.live();
        assert!(rows == before.1, "{step}");
        let is_migrated = number > COPYING.len() + 1;
        assert_eq!(version, if is_migrated { MAIN.len() } else { 1 }, "{step}");
        if number >= COPYING.len() {
            assert!(contents(&temp.copy()) == before, "{step}");
        }

        let is_journaled = step == "VersionJournaled";
        let (opened, steps) = Start::of(BUILD).open(&temp);
        assert_eq!(opened.unwrap(), !is_journaled, "{step}");
        let expected = match (is_migrated, is_journaled) {
            (false, _) => updated(),
            (true, false) => CHECKING.to_vec(),
            (true, true) => Vec::new(),
        };
        assert_eq!(steps, expected, "{step}");
        assert_eq!(Start::of(BUILD).run(&temp).unwrap(), !is_journaled);
        assert_eq!(builds(&temp).0, [BUILD], "{step}");
        assert!(temp.live().1 == before.1, "{step}");
        assert!(contents(&temp.copy()) == before, "{step}");
        assert_eq!(temp.entries(), ["backups", "instance.lock", "intellect.db"]);
    }
}

#[test]
fn t_fsm_338_an_undo_that_ends_at_any_step_goes_on_at_the_next_start() {
    for step in PUTTING_BACK {
        let temp = Temp::first_build(&format!("undo-ends-{step:?}"));
        let before = temp.live();
        end_at(&temp, &format!("{step:?}"), false);
        let live = temp.live();
        assert_eq!(live.0, MAIN.len(), "{step:?}");
        assert!(live.1 == before.1, "{step:?}");
        assert!(contents(&temp.copy()) == before, "{step:?}");

        let start = Start {
            fits: false,
            ..Start::of(BUILD)
        };
        let (opened, steps) = start.open(&temp);
        assert_eq!(steps, [&CHECKING[..], &PUTTING_BACK].concat(), "{step:?}");
        assert_not_updated(&temp, opened, &before);
        assert_eq!(temp.entries(), ["backups", "instance.lock", "intellect.db"]);
    }
}

#[test]
fn t_fsm_338_what_a_start_left_half_written_blocks_no_later_one() {
    let temp = Temp::first_build("half");
    let before = temp.live();
    fs::create_dir(temp.0.backups()).unwrap();
    let halves = [
        temp.0.backups().join("before-update.partial"),
        temp.0.backups().join("before-update.partial-journal"),
        beside(&temp.0.intellect_db(), ".partial"),
        temp.0.path().join("intellect-rebuilt.db"),
        temp.0.path().join("intellect-rebuilt.db-wal"),
    ];
    for half in &halves {
        fs::write(half, "half").unwrap();
    }
    assert!(Start::of(BUILD).run(&temp).unwrap());
    assert!(halves.iter().all(|half| !half.exists()));
    assert!(temp.live().1 == before.1);
    // A start that has nothing to update clears them too.
    fs::write(&halves[2], "half").unwrap();
    assert!(!Start::of(BUILD).run(&temp).unwrap());
    assert!(!halves[2].exists());
}

#[test]
fn t_rel_012_the_newest_two_copies_stay_and_none_goes_before_its_build_is_journaled() {
    let temp = Temp::first_build("kept");
    Start::of(EARLIER).run(&temp).unwrap();
    let copy = |seq: u64| format!("before-update_schema-1_seq-{seq}_by-{EARLIER}.db");
    let after_the_version = copy(RECORDS + 1);
    let other_files = [
        "before-update_schema-1_seq-x_by-y.db",
        "before-update_schema-1_seq-5.db",
        "2026-12-25.backup",
    ];
    for name in [copy(5), copy(40), after_the_version.clone()]
        .iter()
        .map(String::as_str)
        .chain(other_files)
    {
        fs::write(temp.0.backups().join(name), "kept").unwrap();
    }
    // A build that is new here removes nothing before the start after its version.
    Start::of(BUILD).open(&temp).0.unwrap();
    assert_eq!(temp.copies().len(), 7);

    // A file that cannot be removed stops no start.
    let start = Start {
        before: &full(Step::RemoveOld),
        ..Start::of(EARLIER)
    };
    assert!(!start.open(&temp).0.unwrap());
    assert_eq!(temp.copies().len(), 7);
    let (opened, steps) = Start::of(EARLIER).open(&temp);
    assert!(!opened.unwrap());
    assert_eq!(steps, [Step::RemoveOld]);
    let kept = [copy(RECORDS), after_the_version];
    let mut left = [&other_files.map(str::to_owned)[..], &kept].concat();
    left.sort();
    assert_eq!(temp.copies(), left);

    // None of these is needed any more once a later version is journaled, and two stay. Before
    // that all of them stay, however many they are.
    let needed = [1, 2, 3, 4].map(|n| copy(RECORDS + n));
    for name in &needed {
        fs::write(temp.0.backups().join(name), "kept").unwrap();
    }
    Start::of(EARLIER).open(&temp).0.unwrap();
    assert!(needed.iter().all(|name| temp.copies().contains(name)));
    // That version is record 122, so the copy with 121 goes and the one with 122 stays.
    Start::of(BUILD).run(&temp).unwrap();
    let all = temp.copies();
    end_at(&temp, "RemoveOld", true);
    assert_eq!(temp.copies(), all);
    Start::of(BUILD).open(&temp).0.unwrap();
    let mut left = [&other_files.map(str::to_owned)[..], &needed[1..]].concat();
    left.sort();
    assert_eq!(temp.copies(), left);
}

/// The data that this build left has these rows in the tables that `contents` reads, and schema
/// version `schema`. An update keeps them all, and its copy is as that build left the file.
fn assert_data_is_kept(temp: &Temp, sql: &str, schema: usize, rows: [usize; 4]) {
    sql_for_tests::build(&temp.0, sql).unwrap();
    let before = contents(&temp.0.intellect_db());
    let found: Vec<_> = before.1.iter().map(Vec::len).collect();
    assert_eq!(found, rows);

    let lock = InstanceLock::take(&temp.0).unwrap();
    let mut stored = None;
    // Told once, while the file is still as it was.
    let told = Cell::new(0);
    let updates = || {
        told.set(told.get() + 1);
        assert!(contents(&temp.0.intellect_db()) == before && temp.copies().is_empty());
    };
    let settings = |reader: &mut Reader| {
        stored = reader.configuration()?;
        Ok::<_, ReadError>(())
    };
    assert!(open(&temp.0, &lock, Some(BUILD), settings, &updates).unwrap());
    assert_eq!(told.get(), 1);
    // A check of this schema is no update.
    let settings = |_: &mut Reader| Ok::<_, ReadError>(());
    assert!(open(&temp.0, &lock, Some(BUILD), settings, &updates).unwrap());
    assert_eq!(told.get(), 1);
    let kept = Configuration {
        version: rows[1].try_into().unwrap(),
        body: r#"{"backups.keep":30}"#.to_owned(),
        waiting: Vec::new(),
    };
    assert_eq!(stored, Some(kept));
    let after = contents(&temp.0.intellect_db());
    assert_eq!((before.0, after.0), (schema, MAIN.len()));
    assert!(after.1 == before.1);
    assert!(contents(&temp.copy()) == before);
}

#[test]
fn t_rel_012_the_data_of_m0_keeps_every_row_and_its_copy_is_as_m0_left_it() {
    let temp = Temp::new("m0");
    let m0 = include_str!("../../../../../testdata/databases/m0.sql");
    assert_data_is_kept(&temp, m0, 1, [4, 4, 3, 0]);
    // No build of M0 had an owner.
    let reader = Reader::open(&temp.0).unwrap();
    assert_eq!(reader.owner().unwrap(), None);
}

#[test]
fn t_rel_012_the_data_of_schema_2_gets_the_table_of_its_owner() {
    let temp = Temp::new("schema-2");
    let sql = include_str!("../../../../../testdata/databases/m1-schema-2.sql");
    assert_data_is_kept(&temp, sql, 2, [3, 3, 2, 0]);
    let db = Connection::open(temp.0.intellect_db()).unwrap();
    // Created at 15:01, and the code confirmed at 15:06. The set-up list is still shown.
    let expected = "1 '01a2adb8-33e0-7b27-8246-d25e750a80c3' 1798210860000000000 \
                    1798210860000000000 1798211160000000000 0 1";
    assert_eq!(rows(&db, "owner_profile"), [expected]);
}

#[test]
fn t_rel_012_no_other_way_migrates_a_file() {
    let temp = Temp::first_build("no-other-way");
    let before = temp.live();
    let error = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).err();
    let text = error.unwrap().to_string();
    assert!(text.contains("an earlier build"), "{text}");
    assert!(temp.live() == before);
}

#[test]
fn the_messages_say_what_25_says() {
    let cause = || {
        let error = CopyError::Sqlite(rusqlite::Error::InvalidQuery);
        Box::new(Cause::Copy(error))
    };
    let ends_at = |seq| LastRecord {
        seq,
        event_id: None,
    };
    let texts = [
        (
            UpdateError::Refused { needed: None },
            "a newer build has changed this data, and this build cannot use it. Nothing was \
             changed and nothing is connected. Install a newer build."
                .to_owned(),
        ),
        (
            UpdateError::NotUpdated {
                cause: cause(),
                earlier: None,
                positions: Some(vec![]),
            },
            format!(
                "the update did not work: {}. Your data is as it was before, and nothing was \
                 sent. No stop runs now. Free disk space and open the app again, or install the \
                 earlier build again: the one you used before.",
                cause()
            ),
        ),
        (
            UpdateError::NotPutBack {
                cause: cause(),
                copy: "/backups/copy.db".into(),
                why: Box::new(NotBack::Failed(not_written(
                    Path::new("/x"),
                    ErrorKind::StorageFull.into(),
                ))),
                positions: Some(vec!["4 of X at ibkr (live)".to_owned()]),
            },
            format!(
                "the update did not work: {}. Your data from before the update could not be put \
                 back: cannot write the copy \"/x\": no storage space. No stop runs now. Open \
                 positions: 4 of X at ibkr (live). Watch them in the broker's own app. That \
                 data is in \"/backups/copy.db\". Keep it, free disk space and open this same \
                 build again. The earlier build does not help yet.",
                cause()
            ),
        ),
        // Free space does not repair a copy.
        (
            UpdateError::NotPutBack {
                cause: cause(),
                copy: "/backups/copy.db".into(),
                why: Box::new(NotBack::Failed(Cause::CopyDamaged(
                    IntegrityError::Damaged("Tree 7 page 611 cell 0".to_owned()),
                ))),
                positions: Some(vec![]),
            },
            format!(
                "the update did not work: {}. Your data from before the update could not be put \
                 back: the copy of your data is damaged: the integrity check of the database \
                 failed. No stop runs now. That copy is \"/backups/copy.db\". Keep it and the \
                 rest of the data folder as they are. The earlier build does not help; a \
                 corrected build is needed.",
                cause()
            ),
        ),
        (
            UpdateError::NotPutBack {
                cause: cause(),
                copy: "/backups/copy.db".into(),
                why: Box::new(NotBack::OtherRecords {
                    live: "/intellect.db".into(),
                    last: ends_at(171),
                    copied: ends_at(120),
                }),
                positions: None,
            },
            format!(
                "the update did not work: {}. Your data from before the update was not put back: \
                 your data ends at record 171 and the copy at record 120, so your data holds \
                 records that the copy lacks. No stop runs now. Your data does not say which \
                 positions are open. Look in the broker's own app. Both files stay: \
                 \"/intellect.db\" and the copy \"/backups/copy.db\". Keep both. The earlier \
                 build does not help; a corrected build is needed.",
                cause()
            ),
        ),
    ];
    for (error, text) in texts {
        assert_eq!(error.to_string(), text);
    }
}
