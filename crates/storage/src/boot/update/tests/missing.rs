//! No database beside a copy of one, and a database that nobody can read (25 §7).

use super::*;
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};

/// What both screens say about the positions, and in the end about the folder.
const POSITIONS: &str = "Check your open positions in the broker's own app now. To close one \
                         there, first cancel its resting orders.";

fn start_again(temp: &Temp) -> String {
    format!(
        "move the whole folder \"{}\" away and start again with a new one.",
        temp.0.path().display()
    )
}

/// A folder in which a build updated the database once and which then lost it.
fn without_database(test: &str) -> Temp {
    let temp = Temp::first_build(test);
    Start::of(BUILD).run(&temp).unwrap();
    fs::remove_file(temp.0.intellect_db()).unwrap();
    assert_eq!(temp.entries(), ["backups", "instance.lock"]);
    temp
}

/// The bytes of everything in the folder and in `backups/`.
fn everything(temp: &Temp) -> [BTreeMap<String, Vec<u8>>; 2] {
    let copies = temp.copies().into_iter();
    let copies = copies.map(|name| {
        let bytes = fs::read(temp.0.backups().join(&name)).unwrap();
        (name, bytes)
    });
    [files(temp), copies.collect()]
}

/// The path of a copy of the first schema with this last record.
fn named(temp: &Temp, seq: u64) -> PathBuf {
    let name = format!("before-update_schema-1_seq-{seq}_by-{EARLIER}.db");
    temp.0.backups().join(name)
}

#[test]
fn t_fsm_364_a_missing_database_beside_a_copy_is_refused_and_the_newest_is_named() {
    let temp = without_database("missing");
    let newest = temp.copy();
    // 2026-11-12 14:30:59.999 UTC, computed outside this program.
    let copy = Connection::open(&newest).unwrap();
    copy.execute_batch(
        "DROP TRIGGER journal_no_update; \
         UPDATE journal SET ts_ns = 1794493859999000000 WHERE seq = 120",
    )
    .unwrap();
    drop(copy);
    // Older by its records, whatever the names and the times of the files say.
    fs::copy(&newest, named(&temp, 9)).unwrap();
    // The first start of a run that ended while SQLite made the file left an empty one.
    for has_file in [false, true] {
        if has_file {
            fs::write(temp.0.intellect_db(), "").unwrap();
        }
        let before = everything(&temp);
        for build in [Some(BUILD), Some(LATER), None] {
            let start = Start {
                build,
                ..Start::of(BUILD)
            };
            let (opened, steps) = start.open(&temp);
            assert_eq!(steps, []);
            let error = opened.unwrap_err();
            assert!(matches!(error, UpdateError::Missing { .. }), "{error:?}");
            let text = format!(
                "your records are missing: \"{}\" is not there or empty. Nothing was changed, \
                 and no stop runs now. {POSITIONS} The newest copy of the records is \"{}\", from \
                 2026-11-12 14:30 UTC. It can lack the newest ones. If you moved intellect.db, \
                 put it back. If not, {}",
                temp.0.intellect_db().display(),
                newest.display(),
                start_again(&temp)
            );
            assert_eq!(error.to_string(), text);
            assert!(everything(&temp) == before);
        }
    }
}

#[test]
fn t_fsm_364_a_copy_that_cannot_be_read_is_named_too() {
    let temp = without_database("missing-damaged");
    let newest = named(&temp, 999);
    fs::write(&newest, "no database").unwrap();
    let error = Start::of(BUILD).open(&temp).0.unwrap_err();
    let named = format!(
        "is \"{}\", but it cannot be read: cannot open the database: ",
        newest.display()
    );
    assert!(error.to_string().contains(&named), "{error}");
}

/// Then nobody knows whether this is a first start.
#[test]
fn t_fsm_364_a_folder_of_copies_that_cannot_be_read_is_no_first_start() {
    let temp = Temp::new("missing-not-read");
    fs::write(temp.0.backups(), "a file in its place").unwrap();
    let (opened, steps) = Start::of(BUILD).open(&temp);
    assert_eq!(steps, []);
    let error = opened.unwrap_err();
    assert!(matches!(error, UpdateError::Missing { .. }), "{error:?}");
    let text = format!(
        "Nobody can tell whether there is a copy of the records: cannot read \"{}\": ",
        temp.0.backups().display()
    );
    assert!(error.to_string().contains(&text), "{error}");
    assert_eq!(temp.entries(), ["backups", "instance.lock"]);
}

#[test]
fn t_fsm_330_what_is_no_finished_copy_does_not_stop_a_first_start() {
    let temp = Temp::new("no-copy");
    let folder = temp.0.backups();
    fs::create_dir(&folder).unwrap();
    for name in ["before-update.partial", "notes.txt", "x.db"] {
        fs::write(folder.join(name), "text").unwrap();
    }
    fs::create_dir(named(&temp, 7)).unwrap();
    // Nothing was ever in these.
    for end in ["-wal", "-journal"] {
        fs::write(beside(&temp.0.intellect_db(), end), "").unwrap();
    }
    let (opened, steps) = Start::of(BUILD).open(&temp);
    assert!(opened.unwrap());
    assert_eq!(steps, []);
    assert_eq!(temp.copies().len(), 4);
}

/// The engine goes on after the look, and there is no record.
fn begins(temp: &Temp) {
    let (opened, steps) = Start::of(BUILD).open(temp);
    assert!(opened.unwrap());
    assert_eq!(steps, []);
    let writer = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
    assert_eq!(writer.durable_seq(), 0);
    writer.shutdown().unwrap();
}

/// A first start that was killed in its first transaction leaves an empty file, and a journal that
/// says so. Every other log can hold records.
#[test]
fn t_fsm_330_a_first_start_that_was_killed_in_its_first_transaction_begins_again() {
    let killed = Temp::new("first-killed-from");
    let db = Connection::open(killed.0.intellect_db()).unwrap();
    db.execute_batch("BEGIN; CREATE TABLE made (text)").unwrap();
    assert_eq!(fs::metadata(killed.0.intellect_db()).unwrap().len(), 0);
    let journal = fs::read(beside(&killed.0.intellect_db(), "-journal")).unwrap();
    assert_eq!((journal.len(), &journal[16..20]), (512, &[0; 4][..]));
    let mut of_a_page = journal.clone();
    of_a_page[19] = 1;
    for (name, end, log, is_first) in [
        ("first", "-journal", &journal[..], true),
        ("page", "-journal", &of_a_page, false),
        ("cut", "-journal", &journal[..19], false),
        ("log", "-wal", &journal, false),
    ] {
        let temp = Temp::new(&format!("first-killed-{name}"));
        fs::write(temp.0.intellect_db(), "").unwrap();
        let file = beside(&temp.0.intellect_db(), end);
        fs::write(&file, log).unwrap();
        if is_first {
            begins(&temp);
            continue;
        }
        let opened = Start::of(BUILD).open(&temp).0;
        let is_missing = matches!(opened, Err(UpdateError::Missing { log: Some(_), .. }));
        assert!(is_missing, "{name}: {opened:?}");
        assert_eq!(fs::read(file).unwrap(), log, "{name}");
    }
}

/// A first start that was killed after that, and before its first commit in the write-ahead log.
/// The file has a page and no table, and nothing has committed the pages in the log.
#[test]
fn t_fsm_330_a_first_start_that_was_killed_before_its_first_commit_begins_again() {
    let (killed, temp) = (Temp::new("no-commit-from"), Temp::new("no-commit"));
    let db = Connection::open(killed.0.intellect_db()).unwrap();
    db.pragma_update(None, "journal_mode", "wal").unwrap();
    // So the pages go into the log before the end of the transaction.
    db.pragma_update(None, "cache_size", 5).unwrap();
    db.execute_batch(
        "BEGIN; CREATE TABLE made (text); \
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 200) \
         INSERT INTO made SELECT randomblob(3000) FROM n",
    )
    .unwrap();
    for end in ["", "-wal"] {
        let file = |temp: &Temp| beside(&temp.0.intellect_db(), end);
        fs::copy(file(&killed), file(&temp)).unwrap();
        assert!(fs::metadata(file(&temp)).unwrap().len() >= 4096);
    }
    begins(&temp);
}

/// The one log of a database that is gone or empty can hold records that no other file has, and
/// SQLite deletes it when it opens or makes such a database.
#[test]
fn a_log_without_its_database_is_no_first_start_and_stays() {
    let cases = ["-wal", "-journal"].map(|end| [(end, false), (end, true)]);
    for (end, has_copy) in cases.concat() {
        let temp = Temp::first_build(&format!("log{end}-{has_copy}"));
        if has_copy {
            Start::of(BUILD).run(&temp).unwrap();
        }
        let log = beside(&temp.0.intellect_db(), end);
        match end {
            "-wal" if has_copy => temp.write(&MAIN, RECORDS + 1..=RECORDS + 10, true),
            "-journal" => {
                drop(without_log(&temp.0.intellect_db()).unwrap());
                fs::write(&log, "the pages as they were").unwrap();
            }
            _ => {}
        }
        assert!(fs::metadata(&log).unwrap().len() > 0);
        let away = temp.0.path().join("away.db");
        fs::rename(temp.0.intellect_db(), &away).unwrap();
        // SQLite takes one byte for nothing.
        for content in [None, Some(""), Some("S")] {
            if let Some(content) = content {
                fs::write(temp.0.intellect_db(), content).unwrap();
            }
            let (before, entries) = (everything(&temp), temp.entries());
            for build in [Some(BUILD), None] {
                let start = Start {
                    build,
                    ..Start::of(BUILD)
                };
                let (opened, steps) = start.open(&temp);
                assert_eq!(steps, []);
                let error = opened.unwrap_err();
                assert!(matches!(error, UpdateError::Missing { .. }), "{error:?}");
                let text = error.to_string();
                let start = format!(
                    "your records are missing: \"{}\" is not there or empty. Nothing was changed, \
                     and no stop runs now. {POSITIONS} Its log \"{}\" is still there and can hold \
                     the newest records, so keep it. ",
                    temp.0.intellect_db().display(),
                    log.display()
                );
                let ways = format!(
                    "If you moved intellect.db, put it back. If not, {}",
                    start_again(&temp)
                );
                let copy = text.strip_prefix(&start).unwrap();
                let copy = copy.strip_suffix(&ways).unwrap();
                assert_eq!(copy.starts_with("The newest copy "), has_copy, "{text}");
                assert_eq!(copy.is_empty(), !has_copy, "{text}");
                assert!(everything(&temp) == before);
                assert_eq!(temp.entries(), entries);
            }
        }
        // The first of the two ways that it names. A log of other pages is none of this file.
        if end == "-wal" {
            let last = if has_copy { RECORDS + 10 } else { RECORDS };
            fs::rename(&away, temp.0.intellect_db()).unwrap();
            let sql = "SELECT max(version) FROM config_versions";
            let db = Connection::open(temp.0.intellect_db()).unwrap();
            assert_eq!(db.query_row(sql, [], |row| row.get(0)), Ok(last));
        }
    }
}

/// SQLite follows a link, and keeps the log beside the file to which it leads.
#[test]
#[cfg(unix)]
fn the_log_beside_the_file_that_a_link_leads_to_stays() {
    let damaged = "text and no database".repeat(900);
    for (name, content, end) in [
        ("empty", Some(""), "-wal"),
        ("empty", Some(""), "-journal"),
        ("damaged", Some(&*damaged), "-wal"),
        ("gone", None, "-wal"),
    ] {
        let temp = Temp::first_build(&format!("link-{name}{end}"));
        let (live, folder) = (temp.0.intellect_db(), temp.0.path().join("other"));
        fs::create_dir(&folder).unwrap();
        let target = folder.join("records.db");
        fs::remove_file(&live).unwrap();
        if let Some(content) = content {
            fs::write(&target, content).unwrap();
        }
        // SQLite would find the first page in a log that is whole.
        let mut before = fs::read(beside(&live, "-wal")).unwrap();
        before[..20].fill(7);
        let log = beside(&target, end);
        fs::write(&log, &before).unwrap();
        fs::remove_file(beside(&live, "-wal")).unwrap();
        symlink(&target, &live).unwrap();
        let (opened, steps) = Start::of(BUILD).open(&temp);
        assert_eq!(steps, []);
        match (name, opened.unwrap_err()) {
            ("empty", UpdateError::Missing { log: named, .. }) => {
                let named = named.unwrap();
                assert_eq!(named.file_name(), log.file_name());
                assert_eq!(fs::read(named).unwrap(), before);
            }
            ("damaged" | "gone", UpdateError::NotOpened { .. }) => {}
            (_, error) => panic!("{name}: {error:?}"),
        }
        assert!(fs::read(&log).is_ok_and(|now| now == before), "{name}");
        assert!(live.is_symlink(), "{name}");
    }
}

/// A folder of the copies that lies on another disk, and that disk is not there.
#[test]
#[cfg(unix)]
fn a_link_to_a_folder_of_copies_that_is_away_is_no_first_start() {
    let temp = Temp::new("link-folder");
    symlink(temp.0.path().join("nowhere"), temp.0.backups()).unwrap();
    let (opened, steps) = Start::of(BUILD).open(&temp);
    assert_eq!(steps, []);
    let error = opened.unwrap_err();
    assert!(matches!(error, UpdateError::Missing { .. }), "{error:?}");
    let text = format!(
        "Nobody can tell whether there is a copy of the records: cannot read \"{}\": ",
        temp.0.backups().display()
    );
    assert!(error.to_string().contains(&text), "{error}");
    assert_eq!(temp.entries(), ["backups", "instance.lock"]);
}

#[test]
#[cfg(unix)]
fn a_link_with_the_name_of_a_copy_is_one_wherever_it_leads() {
    let temp = without_database("link-copy");
    let (copy, moved) = (temp.copy(), temp.0.path().join("moved.db"));
    fs::rename(&copy, &moved).unwrap();
    symlink(&moved, &copy).unwrap();
    let named = |says: &str| {
        let (opened, steps) = Start::of(BUILD).open(&temp);
        assert_eq!(steps, []);
        let error = opened.unwrap_err();
        assert!(matches!(error, UpdateError::Missing { .. }), "{error:?}");
        let named = format!("records is \"{}\", {says}", copy.display());
        assert!(error.to_string().contains(&named), "{error}");
    };
    let before = everything(&temp);
    named("from ");
    assert!(everything(&temp) == before);
    fs::remove_file(&moved).unwrap();
    named("but it cannot be read: ");
    assert!(copy.is_symlink());
}

/// Neither is a first start: a name that leads nowhere, and a folder that nobody may look into.
#[test]
#[cfg(unix)]
fn a_database_that_nobody_can_look_for_is_none_that_is_missing() {
    let cannot = |temp: &Temp| {
        let (opened, steps) = Start::of(BUILD).open_locked(&temp.0);
        let rights = fs::Permissions::from_mode(0o700);
        fs::set_permissions(temp.0.path(), rights).unwrap();
        assert_eq!(steps, []);
        assert!(
            matches!(opened, Err(UpdateError::NotOpened { .. })),
            "{opened:?}"
        );
    };
    let temp = Temp::new("link-database");
    let away = temp.0.path().join("away.db");
    symlink(&away, temp.0.intellect_db()).unwrap();
    let log = beside(&temp.0.intellect_db(), "-wal");
    fs::write(&log, "records").unwrap();
    let _lock = InstanceLock::take(&temp.0).unwrap();
    cannot(&temp);
    assert!(temp.0.intellect_db().is_symlink() && !away.exists());
    assert_eq!(fs::read(&log).unwrap(), b"records");

    let temp = Temp::first_build("no-right");
    let _lock = InstanceLock::take(&temp.0).unwrap();
    let before = everything(&temp);
    fs::set_permissions(temp.0.path(), fs::Permissions::from_mode(0o000)).unwrap();
    cannot(&temp);
    assert!(everything(&temp) == before);
}

#[test]
fn a_database_that_cannot_be_read_is_damaged_and_no_failed_update() {
    for has_copy in [true, false] {
        let temp = Temp::new(&format!("damaged-{has_copy}"));
        temp.write(&MAIN[..1], 1..=RECORDS, false);
        let mut copy = String::new();
        if has_copy {
            Start::of(BUILD).run(&temp).unwrap();
            copy = format!(
                " The newest copy of the records is \"{}\". It can lack the newest ones.",
                temp.copy().display()
            );
        }
        fs::write(temp.0.intellect_db(), "text and no database".repeat(9)).unwrap();
        // It can hold records that nobody else has.
        fs::write(beside(&temp.0.intellect_db(), "-wal"), "a log").unwrap();
        let before = everything(&temp);
        let (opened, steps) = Start::of(BUILD).open(&temp);
        assert_eq!(steps, []);
        let error = opened.unwrap_err();
        assert!(matches!(error, UpdateError::NotOpened { .. }), "{error:?}");
        let text = error.to_string();
        let start = "your records cannot be read: cannot open the database: ";
        assert!(text.starts_with(start), "{text}");
        let end = format!(
            ". Nothing was changed, and no stop runs now. {POSITIONS}{copy} Keep the data folder \
             as it is. To go on without these records, {}",
            start_again(&temp)
        );
        assert!(text.ends_with(&end), "{text}");
        assert!(everything(&temp) == before);
    }
}
