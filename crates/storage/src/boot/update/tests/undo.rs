//! What goes back when an update fails after its migration, and what never does.

use super::*;
use crate::boot::{first_fault, sound};
use intellect_core::event::OwnerProfileChanged;

/// A start whose check fails, because the stored settings do not fit.
fn failing(build: Option<&str>) -> Start<'_> {
    Start {
        build,
        fits: false,
        ..Start::of(BUILD)
    }
}

const UNNAMED: Start = Start {
    build: None,
    fits: true,
    migrations: MAIN,
    before: &|_| Ok(()),
};

/// Migrated and checked, but the process ended before the version was journaled.
fn migrated(test: &str) -> (Temp, Contents) {
    let temp = Temp::first_build(test);
    let before = temp.live();
    assert!(Start::of(BUILD).open(&temp).0.unwrap());
    (temp, before)
}

/// Journals this many records more, as an engine on the migrated file does.
fn journal_more(temp: &Temp, count: u64) {
    let writer = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
    let first = writer.durable_seq() + 1;
    for number in first..first + count {
        let mut key = [7; 32];
        key[..8].copy_from_slice(&number.to_be_bytes());
        let key = IdempotencyKey::from_bytes(key);
        let event = Event::OwnerProfileChanged(OwnerProfileChanged::PasswordChanged);
        let more = record(50_000 + number, Stream::System, key, event);
        writer.append(more).unwrap();
    }
    writer.shutdown().unwrap();
}

/// Two pages in the middle of the many.
fn damage(path: &Path) {
    let mut bytes = fs::read(path).unwrap();
    let middle = bytes.len() / 2 / 4096 * 4096;
    bytes[middle..middle + 8192].fill(0xff);
    fs::write(path, bytes).unwrap();
}

/// One byte of a value in the journal, which `integrity_check` does not see.
fn damage_a_value(path: &Path) {
    let whole = fs::read(path).unwrap();
    let is_found = (1..whole.len() / 4096).any(|page| {
        let mut bytes = whole.clone();
        let at = page * 4096 + 2_000;
        if bytes[at - 32..at + 32] != [b'x'; 64] {
            return false;
        }
        bytes[at] = b'y';
        fs::write(path, bytes).unwrap();
        let db = sound(path, "integrity_check").unwrap();
        // The same text lies in the table of the versions too.
        first_fault(&db, &mut 1).unwrap().is_some()
    });
    assert!(is_found);
}

fn no_header(path: &Path) -> io::Result<()> {
    let mut bytes = fs::read(path)?;
    bytes[..16].fill(0);
    fs::write(path, bytes)
}

/// The migrated file and its copy are as they were. The message names both and does not say that
/// free space helps.
fn assert_both_stay(temp: &Temp, opened: Result<bool, UpdateError>, copy: &Path) -> String {
    let error = opened.unwrap_err();
    assert!(matches!(error, UpdateError::NotPutBack { .. }), "{error:?}");
    let text = error.to_string();
    let live = temp.0.intellect_db();
    let both = format!(
        "No stop runs now. Both files stay: \"{}\" and the copy \"{}\".",
        live.display(),
        copy.display()
    );
    assert!(text.contains(&both), "{text}");
    assert!(!text.contains("disk"), "{text}");
    assert!(!temp.entries().contains(&"intellect.db.partial".to_owned()));
    text
}

/// What a start leaves on which a build ran and then ended.
type Use<'a> = &'a dyn Fn(&Temp);

/// A later try left the copy of a newer schema with the same records. This start found the older one.
#[test]
fn t_fsm_337_what_goes_back_is_what_this_start_found() {
    let (temp, _) = migrated("undo-as-found");
    let migrations = one_more();
    let later = Start {
        migrations: &migrations,
        fits: false,
        ..Start::of(LATER)
    };
    // The later build fails on the schema of this one, and then this build fails too.
    let schema = |temp: &Temp| temp.live().0;
    later.open(&temp).0.unwrap_err();
    assert_eq!((schema(&temp), temp.copies().len()), (2, 2));
    failing(Some(BUILD)).open(&temp).0.unwrap_err();
    assert_eq!((schema(&temp), temp.copies().len()), (1, 2));

    let before = temp.live();
    let opened = later.open(&temp).0;
    assert_not_updated(&temp, opened, &before);
}

#[test]
fn t_fsm_360_a_copy_never_takes_the_place_of_newer_records() {
    let modified: Use = &|temp| {
        // The build of a changed tree has the name of a known one and brings a migration.
        Start::of(BUILD).run(temp).unwrap();
        temp.edit("DROP TABLE update_state; PRAGMA user_version = 1");
        let table = format!(
            "CREATE TABLE update_state (id INTEGER PRIMARY KEY, installed_build TEXT NOT NULL);
             INSERT INTO update_state VALUES (1, '{BUILD}')"
        );
        let migrations = [MAIN[0].clone(), M::up(&table)];
        let start = Start {
            migrations: &migrations,
            ..Start::of(BUILD)
        };
        assert!(!start.run(temp).unwrap());
        journal_more(temp, 50);
    };
    let cases: [(Use, Option<&str>, u64, u64); 5] = [
        // A build without a name never journals its version.
        (
            &|temp| {
                for _ in 0..2 {
                    UNNAMED.run(temp).unwrap();
                    journal_more(temp, 50);
                }
            },
            None,
            220,
            120,
        ),
        (
            &|temp| {
                UNNAMED.run(temp).unwrap();
                journal_more(temp, 50);
            },
            Some(LATER),
            170,
            120,
        ),
        // `emergency.log` is replayed before the version is journaled (04 §6).
        (
            &|temp| {
                Start::of(BUILD).open(temp).0.unwrap();
                journal_more(temp, 5);
            },
            Some(BUILD),
            125,
            120,
        ),
        (
            &|temp| {
                Start::of(BUILD).open(temp).0.unwrap();
                journal_more(temp, 1);
            },
            Some(BUILD),
            121,
            120,
        ),
        (modified, Some(LATER), 171, 121),
    ];
    for (number, (used, build, last, copied)) in cases.into_iter().enumerate() {
        let temp = Temp::first_build(&format!("newer-records-{number}"));
        used(&temp);
        // The message names the newest copy, and this is none.
        let older = temp
            .0
            .backups()
            .join("before-update_schema-1_seq-9_by-x.db");
        fs::write(older, "older").unwrap();
        let (before, copies) = (temp.live(), temp.copies());
        assert_eq!(last_seq(&temp.0), last);
        // The next start finds the same.
        for _ in 0..2 {
            let (opened, steps) = failing(build).open(&temp);
            assert_eq!(steps, CHECKING);
            let copy = copies
                .iter()
                .find(|name| name.contains(&copied.to_string()));
            let copy = temp.0.backups().join(copy.unwrap());
            let text = assert_both_stay(&temp, opened, &copy);
            let why = format!(
                "Your data from before the update was not put back: your data ends at record \
                 {last} and the copy at record {copied}, so your data holds records that the \
                 copy lacks. "
            );
            assert!(text.contains(&why), "{text}");
            assert_eq!(last_seq(&temp.0), last);
            assert!(temp.live() == before);
            assert_eq!(temp.copies(), copies);
        }
        // The data is whole, so it goes on once the check passes.
        let start = Start { build, ..UNNAMED };
        assert_eq!(start.run(&temp).unwrap(), build.is_some());
    }
}

#[test]
fn t_fsm_360_a_copy_never_takes_the_place_of_fewer_records_either() {
    let (temp, _) = migrated("fewer-records");
    temp.edit("DROP TRIGGER journal_no_delete; DELETE FROM journal WHERE seq = 120");
    let opened = failing(Some(BUILD)).open(&temp).0;
    let text = assert_both_stay(&temp, opened, &temp.copy());
    let why = "your data ends at record 119 and the copy at record 120. No stop";
    assert!(text.contains(why), "{text}");
    assert_eq!(last_seq(&temp.0), 119);
}

/// The migrated file with another record in the place of the last one of its copy, as when both
/// went on for themselves after a folder was copied.
fn with_another_last_record(test: &str) -> (Temp, PathBuf) {
    let (temp, _) = migrated(test);
    let copy = temp.copy();
    temp.edit("DROP TRIGGER journal_no_delete; DELETE FROM journal WHERE seq = 120");
    journal_more(&temp, 1);
    assert_eq!(last_seq(&temp.0), RECORDS);
    (temp, copy)
}

fn event_id(number: u64) -> String {
    let record = version(number);
    intellect_core::id::canonical_text(record.event_id.as_bytes())
}

#[test]
fn t_fsm_360_a_copy_never_takes_the_place_of_another_record_with_the_same_number() {
    let (temp, copy) = with_another_last_record("other-record");
    let before = fs::read(temp.0.intellect_db()).unwrap();
    for _ in 0..2 {
        let (opened, steps) = failing(Some(BUILD)).open(&temp);
        assert_eq!(steps, [Step::Rebuild]);
        let text = assert_both_stay(&temp, opened, &copy);
        let why = format!(
            "Your data from before the update was not put back: your data and the copy both end \
             at record 120, but it is not the same one: {} and {}. ",
            event_id(50_000 + RECORDS),
            event_id(RECORDS)
        );
        assert!(text.contains(&why), "{text}");
        assert!(fs::read(temp.0.intellect_db()).unwrap() == before);
    }
}

/// The name of a copy says how far it goes, and the file itself decides.
#[test]
fn t_fsm_360_a_copy_that_ends_before_its_name_says_does_not_go_back() {
    let (temp, _) = migrated("other-name");
    let db = Connection::open(temp.copy()).unwrap();
    db.execute_batch("DROP TRIGGER journal_no_delete; DELETE FROM journal WHERE seq = 120")
        .unwrap();
    drop(db);
    let text = assert_both_stay(&temp, failing(Some(BUILD)).open(&temp).0, &temp.copy());
    let why = "your data ends at record 120 and the copy at record 119, so your data holds";
    assert!(text.contains(why), "{text}");
}

/// The newest copy has a last record of its own, and the one before it that of the file.
#[test]
fn t_fsm_337_the_copy_with_the_same_last_record_goes_back_also_beside_another_one() {
    let (temp, before) = migrated("one-of-two");
    let (other, _) = with_another_last_record("one-of-two-other");
    let name = format!("before-update_schema-2_seq-120_by-{LATER}.db");
    let newest = temp.0.backups().join(name);
    fs::copy(other.0.intellect_db(), &newest).unwrap();
    // While the right one cannot go back, the message names it and says that free space helps.
    let start = Start {
        before: &full(Step::EndLog),
        ..failing(Some(BUILD))
    };
    let error = start.open(&temp).0.unwrap_err();
    let UpdateError::NotPutBack { copy, why, .. } = &error else {
        panic!("{error:?}");
    };
    assert!(copy.ends_with(format!("before-update_schema-1_seq-120_by-{BUILD}.db")));
    assert!(matches!(**why, NotBack::Failed(_)), "{why:?}");

    let opened = failing(Some(BUILD)).open(&temp).0;
    assert_not_updated(&temp, opened, &before);
    assert_eq!(temp.copies().len(), 2);
}

#[test]
fn t_fsm_360_a_copy_that_could_go_back_is_named_before_one_that_must_not() {
    let (temp, _) = migrated("failed-first");
    let (other, _) = with_another_last_record("failed-first-other");
    let older = temp
        .0
        .backups()
        .join("before-update_schema-0_seq-120_by-x.db");
    fs::copy(other.0.intellect_db(), older).unwrap();
    let start = Start {
        before: &full(Step::EndLog),
        ..failing(Some(BUILD))
    };
    let error = start.open(&temp).0.unwrap_err();
    let named = format!("before-update_schema-1_seq-120_by-{BUILD}.db\". Keep it, free disk");
    assert!(error.to_string().contains(&named), "{error}");
}

#[test]
fn t_fsm_360_a_file_that_cannot_be_read_is_not_replaced() {
    let temp = Temp::first_build("not-read");
    let before = temp.live();
    fs::create_dir(temp.0.backups()).unwrap();
    let older = format!("before-update_schema-1_seq-9_by-{EARLIER}.db");
    fs::write(temp.0.backups().join(older), "older").unwrap();
    let newest = format!("before-update_schema-1_seq-{RECORDS}_by-{BUILD}.db");
    let newest = temp.0.backups().join(newest);
    let start = Start {
        before: &|step| {
            if step == Step::Check {
                no_header(&temp.0.intellect_db())?;
            }
            Ok(())
        },
        ..Start::of(BUILD)
    };
    let (opened, steps) = start.open(&temp);
    assert_eq!(steps.last(), Some(&Step::Check));
    let text = assert_both_stay(&temp, opened, &newest);
    let why = "nobody can tell which records your data holds: cannot open the database: ";
    assert!(text.contains(why), "{text}");
    // No build helps here, so it offers what it offers for a damaged database (25 §5).
    assert!(!text.contains("build"), "{text}");
    let end = format!(
        " The copy can lack the newest records. To close a position in the broker's own app, \
         first cancel its resting orders. Keep the data folder as it is. To go on without these \
         records, move the whole folder \"{}\" away and start again with a new one.",
        temp.0.path().display()
    );
    assert!(text.ends_with(&end), "{text}");

    // The next start does not know the build of the file.
    let live = fs::read(temp.0.intellect_db()).unwrap();
    let (opened, steps) = Start::of(BUILD).open(&temp);
    assert_eq!(steps, []);
    let error = opened.unwrap_err();
    assert!(matches!(error, UpdateError::NotOpened { .. }), "{error:?}");
    assert!(fs::read(temp.0.intellect_db()).unwrap() == live);
    assert!(contents(&newest) == before);
}

#[test]
fn t_fsm_360_a_file_that_is_gone_is_not_replaced() {
    let temp = Temp::first_build("gone");
    let start = Start {
        before: &|step| {
            if step == Step::Check {
                fs::remove_file(temp.0.intellect_db())?;
            }
            Ok(())
        },
        ..Start::of(BUILD)
    };
    let text = assert_both_stay(&temp, start.open(&temp).0, &temp.copy());
    let why = "nobody can tell which records your data holds: cannot open the database: ";
    assert!(text.contains(why), "{text}");
    assert!(!temp.0.intellect_db().exists());
    // The next start takes the folder for no new one.
    let error = Start::of(BUILD).open(&temp).0.unwrap_err();
    assert!(matches!(error, UpdateError::Missing { .. }), "{error:?}");
}

/// `integrity_check` finds nothing in such a copy, the checksums of the journal do.
#[test]
fn t_fsm_360_a_copy_with_one_wrong_value_does_not_go_back() {
    let (temp, before) = migrated("wrong-value");
    damage_a_value(&temp.copy());
    let error = failing(Some(BUILD)).open(&temp).0.unwrap_err();
    assert!(matches!(error, UpdateError::NotPutBack { .. }), "{error}");
    let damaged = "could not be put back: the copy of your data is damaged: the checksum of ";
    assert!(error.to_string().contains(damaged), "{error}");
    check(&temp.0).unwrap();
    assert!(temp.live().1 == before.1);
}

#[test]
fn t_fsm_360_the_file_that_goes_back_is_the_one_that_is_checked() {
    for damage in [damage, damage_a_value] {
        let (temp, before) = migrated("second-copy");
        let partial = beside(&temp.0.intellect_db(), ".partial");
        let start = Start {
            before: &|step| {
                if step == Step::CheckBack {
                    damage(&partial);
                }
                Ok(())
            },
            ..failing(Some(BUILD))
        };
        let error = start.open(&temp).0.unwrap_err();
        assert!(matches!(error, UpdateError::NotPutBack { .. }), "{error}");
        assert_eq!(temp.live().0, MAIN.len());
        assert!(contents(&temp.copy()) == before);
    }
}

#[test]
fn t_fsm_334_a_first_copy_with_one_wrong_value_is_no_copy() {
    let temp = Temp::first_build("wrong-value-first");
    let before = temp.live();
    let partial = temp.0.backups().join("before-update.partial");
    // The number of free pages in the header: only `integrity_check` compares it.
    let free_pages = |path: &Path| {
        let mut bytes = fs::read(path).unwrap();
        bytes[39] ^= 1;
        fs::write(path, bytes).unwrap();
    };
    let damages: [&dyn Fn(&Path); 2] = [&damage_a_value, &free_pages];
    for damage in damages {
        let start = Start {
            before: &|step| {
                if step == Step::CheckCopy {
                    damage(&partial);
                }
                Ok(())
            },
            ..Start::of(BUILD)
        };
        let (opened, steps) = start.open(&temp);
        assert_eq!(steps, COPYING[..4]);
        assert_not_updated(&temp, opened, &before);
        assert_eq!(temp.copies(), [""; 0]);
    }
}

#[test]
fn t_fsm_337_the_next_copy_with_the_same_records_goes_back_for_a_damaged_one() {
    let first = format!("before-update_schema-1_seq-{RECORDS}_by-{EARLIER}.db");
    let second = format!("before-update_schema-1_seq-{RECORDS}_by-{BUILD}.db");
    for damaged in [vec![&first], vec![&second], vec![&first, &second]] {
        let (temp, before) = migrated("two-copies");
        let path = |name: &String| temp.0.backups().join(name);
        fs::copy(path(&second), path(&first)).unwrap();
        // It has other records and is not tried, whatever happens to the two.
        let other = path(&"before-update_schema-1_seq-7_by-x.db".to_owned());
        fs::copy(path(&second), &other).unwrap();
        damaged.iter().for_each(|name| damage(&path(name)));
        let (opened, steps) = failing(Some(BUILD)).open(&temp);
        if damaged.len() == 1 {
            assert_not_updated(&temp, opened, &before);
            continue;
        }
        let again = [&PUTTING_BACK[..3], &PUTTING_BACK[..3]].concat();
        assert_eq!(steps, [&CHECKING[..], &again].concat());
        let error = opened.unwrap_err();
        assert!(matches!(error, UpdateError::NotPutBack { .. }), "{error}");
        assert_eq!(temp.live().0, MAIN.len());
        // Nobody frees disk space for a damaged copy.
        assert!(!error.to_string().contains("disk"), "{error}");
    }
}

/// Its records are not other ones: nobody can say which it has.
#[test]
fn t_fsm_360_a_copy_that_cannot_be_opened_is_a_damaged_one() {
    let (temp, _) = migrated("copy-not-opened");
    fs::write(temp.copy(), "text and no database").unwrap();
    let error = failing(Some(BUILD)).open(&temp).0.unwrap_err();
    let damaged = "put back: the copy of your data is damaged: cannot open the database: ";
    assert!(error.to_string().contains(damaged), "{error}");
    assert_eq!(temp.live().0, MAIN.len());
}

/// The copy from before this update is the one that the owner has to keep.
#[test]
fn t_fsm_360_of_two_copies_that_cannot_go_back_the_newest_schema_is_named() {
    let (temp, _) = migrated("first-named");
    let newest = temp.copy();
    let older = format!("before-update_schema-0_seq-{RECORDS}_by-x.db");
    fs::copy(&newest, temp.0.backups().join(older)).unwrap();
    let start = Start {
        before: &full(Step::EndLog),
        ..failing(Some(BUILD))
    };
    let error = start.open(&temp).0.unwrap_err();
    let UpdateError::NotPutBack { copy, .. } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(*copy, newest);
}

#[test]
fn t_fsm_337_a_folder_with_the_name_of_a_copy_is_none() {
    let temp = Temp::first_build("folder");
    Start::of(BUILD).run(&temp).unwrap();
    let before = temp.live();
    let copies = [998, 999].map(|seq| format!("before-update_schema-1_seq-{seq}_by-x.db"));
    for name in &copies {
        fs::create_dir(temp.0.backups().join(name)).unwrap();
    }
    // Nothing has to go back here, and the one real copy is among the newest two.
    assert_not_updated(&temp, failing(Some(LATER)).open(&temp).0, &before);
    assert!(!Start::of(BUILD).open(&temp).0.unwrap());
    assert_eq!(temp.copies().len(), 3);
}

#[test]
fn t_fsm_337_the_message_does_not_name_the_failed_build_as_the_earlier_one() {
    let temp = Temp::first_build("named");
    let error = failing(Some(BUILD)).open(&temp).0.unwrap_err();
    assert!(!error.to_string().contains(BUILD), "{error}");
}

#[test]
fn t_fsm_336_every_table_is_compared_with_the_journal() {
    for sql in [
        "UPDATE config_versions SET ts_ns = 5 WHERE version = 7",
        "UPDATE config_effective SET in_force = 'x'",
        "INSERT INTO update_state VALUES (1, 'x')",
    ] {
        let temp = Temp::first_build("tables");
        let before = temp.live();
        let start = Start {
            before: &|step| {
                if step == Step::Check {
                    temp.edit(sql);
                }
                Ok(())
            },
            ..Start::of(BUILD)
        };
        assert_not_updated(&temp, start.open(&temp).0, &before);
    }
}

#[test]
fn t_fsm_337_a_copy_two_schemas_older_goes_back() {
    let temp = Temp::first_build("two-older");
    let before = temp.live();
    let migrations = one_more();
    let later = Start {
        migrations: &migrations,
        ..Start::of(LATER)
    };
    let not_put_back = Start {
        before: &full(Step::EndLog),
        ..later
    };
    not_put_back.open(&temp).0.unwrap_err();
    assert_eq!(temp.live().0, 3);
    assert_not_updated(&temp, later.open(&temp).0, &before);
}

/// Then the data is as the last start found it.
#[test]
fn t_fsm_337_of_two_copies_with_the_same_records_the_newest_schema_goes_back() {
    let (temp, _) = migrated("newest-schema");
    let before = temp.live();
    assert_eq!(before.0, 2);
    let migrations = one_more();
    let later = Start {
        migrations: &migrations,
        ..Start::of(LATER)
    };
    assert_not_updated(&temp, later.open(&temp).0, &before);
    assert_eq!(temp.copies().len(), 2);
}

#[test]
fn t_fsm_337_the_copy_with_the_records_of_the_file_goes_back_and_not_the_newest_schema() {
    let (temp, before) = migrated("newest-records");
    // Another build left schema 3, and a copy of schema 2 is there with fewer records.
    temp.edit("PRAGMA user_version = 3");
    let old = Temp::new("newest-records-old");
    old.write(&MAIN[..2], 1..=60, false);
    let name = format!("before-update_schema-2_seq-60_by-{EARLIER}.db");
    fs::copy(old.0.intellect_db(), temp.0.backups().join(name)).unwrap();
    let migrations = one_more();
    let later = Start {
        migrations: &migrations,
        ..Start::of(LATER)
    };
    assert_not_updated(&temp, later.open(&temp).0, &before);
}

#[test]
fn t_fsm_337_the_copy_stays_as_it_is_while_the_earlier_build_goes_on() {
    let (temp, before) = migrated("earlier-goes-on");
    failing(Some(BUILD)).open(&temp).0.unwrap_err();
    temp.write(&MAIN[..1], RECORDS + 1..=RECORDS + 10, false);
    assert!(contents(&temp.copy()) == before);
}

#[test]
fn t_fsm_337_the_copy_of_a_build_without_a_name_goes_back_too() {
    let temp = Temp::first_build("unnamed-back");
    let before = temp.live();
    UNNAMED.open(&temp).0.unwrap();
    assert_not_updated(&temp, failing(None).open(&temp).0, &before);
}

#[test]
fn t_fsm_337_a_migrated_file_that_is_damaged_before_its_version_goes_back() {
    let (temp, before) = migrated("damaged-early");
    temp.edit("DROP TRIGGER journal_no_update; UPDATE journal SET crc32c = 1 WHERE seq = 7");
    assert_not_updated(&temp, Start::of(BUILD).open(&temp).0, &before);
}

#[test]
fn t_fsm_332_the_build_that_made_the_schema_is_needed_and_not_the_last_known_one() {
    let temp = Temp::first_build("needed");
    Start::of(EARLIER).run(&temp).unwrap();
    let migrations = one_more();
    let later = Start {
        migrations: &migrations,
        before: &full(Step::EndLog),
        ..Start::of(LATER)
    };
    later.open(&temp).0.unwrap_err();
    let error = Start::of(BUILD).open(&temp).0.unwrap_err();
    assert!(
        error.to_string().ends_with("again: 2.2.0 4567cba."),
        "{error}"
    );
}

/// A folder stands where the file has to go, so no system can give the name.
#[test]
fn t_fsm_360_a_copy_that_did_not_get_the_name_is_not_back() {
    let (temp, before) = migrated("no-name");
    let (live, aside) = (temp.0.intellect_db(), temp.0.path().join("aside.db"));
    let start = Start {
        before: &|step| {
            if step == Step::PutBack {
                fs::rename(&live, &aside)?;
                fs::create_dir(&live)?;
            }
            Ok(())
        },
        ..failing(Some(BUILD))
    };
    let error = start.open(&temp).0.unwrap_err();
    assert!(matches!(error, UpdateError::NotPutBack { .. }), "{error}");
    assert!(contents(&temp.copy()) == before);
}

#[test]
fn t_fsm_334_no_file_is_migrated_without_a_copy_that_has_its_name() {
    let temp = Temp::first_build("copy-no-name");
    let before = temp.live();
    let name = format!("before-update_schema-1_seq-{RECORDS}_by-{BUILD}.db");
    let start = Start {
        before: &|step| {
            if step == Step::NameCopy {
                fs::create_dir(temp.0.backups().join(&name))?;
            }
            Ok(())
        },
        ..Start::of(BUILD)
    };
    let (opened, steps) = start.open(&temp);
    assert_eq!(steps, COPYING);
    assert_not_updated(&temp, opened, &before);
}

#[test]
fn t_fsm_360_nothing_goes_back_while_the_log_of_the_file_stays() {
    let (temp, _) = migrated("log-stays");
    let other = RefCell::new(None);
    let start = Start {
        before: &|step| {
            if step == Step::EndLog {
                let db = Connection::open(temp.0.intellect_db()).unwrap();
                db.pragma_update(None, "journal_mode", "wal").unwrap();
                db.execute_batch("CREATE TABLE more (a); BEGIN; SELECT * FROM more;")
                    .unwrap();
                *other.borrow_mut() = Some(db);
            }
            Ok(())
        },
        ..failing(Some(BUILD))
    };
    let (opened, steps) = start.open(&temp);
    assert_eq!(steps.last(), Some(&Step::EndLog));
    let error = opened.unwrap_err();
    assert!(matches!(error, UpdateError::NotPutBack { .. }), "{error}");
}

#[test]
fn t_fsm_336_two_commits_of_one_version_are_two_builds() {
    let temp = Temp::first_build("two-commits");
    Start::of(EARLIER).run(&temp).unwrap();
    let other = "2.0.0 0123abc";
    assert!(Start::of(other).run(&temp).unwrap());
    assert_eq!(builds(&temp).0, [EARLIER, other]);
}

#[test]
fn t_fsm_330_the_lock_is_held_at_every_step() {
    for fits in [true, false] {
        let temp = Temp::first_build("lock");
        let start = Start {
            fits,
            before: &|step| {
                assert!(InstanceLock::take(&temp.0).is_err(), "{step:?}");
                Ok(())
            },
            ..Start::of(BUILD)
        };
        assert_eq!(start.open(&temp).0.is_ok(), fits);
    }
}
