//! Each test changes the tables behind the writer's back, as a tampered or damaged file would be.

use super::*;
use crate::boot::update;
use crate::instance::InstanceLock;
use crate::journal::{CHECKPOINT_THRESHOLD, JournalWriter};
use crate::open::OpenError;
use intellect_core::definition::DefinitionVersion;
use intellect_core::event::{
    DefinitionApplied, DefinitionArchived, DefinitionAuthor, DefinitionCause, DefinitionCreated,
    DefinitionDraftSaved, DefinitionId, DefinitionOrigin, DefinitionPaused, DefinitionRestored,
    DefinitionResumed, Stream,
};
use intellect_core::id::{EventId, IdempotencyKey};
use intellect_core::time::{MonoNs, TsNs};
use std::fs;

/// A fresh data directory under the system's temporary folder, removed at the end of the test.
struct Temp(DataDir);

impl Temp {
    /// The writer has made the tables from these events. The time of each is ten times its `seq`.
    fn new(test: &str, events: Vec<Event>) -> Self {
        let name = format!("intellect-boot-definitions-{}-{test}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        let temp = Self(DataDir::open(Some(&dir)).unwrap());
        let writer = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
        for (seq, event) in (1..).zip(events) {
            let id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000 + u128::from(seq as u64);
            let record = Record {
                event_id: EventId::from_bytes(id.to_be_bytes()).unwrap(),
                stream: Stream::Config,
                ts_ns: TsNs(seq * 10),
                mono_ns: MonoNs(-5),
                causation_id: None,
                correlation_id: None,
                idempotency_key: IdempotencyKey::from_bytes([9; 32]),
                event,
            };
            let seq = writer.append(record).unwrap();
            writer.wait_durable(seq).unwrap();
        }
        writer.shutdown().unwrap();
        temp
    }

    fn tamper(&self, sql: &str) {
        let db = Connection::open(self.0.intellect_db()).unwrap();
        let triggers = "SELECT group_concat('DROP TRIGGER ' || name || ';', '') \
                        FROM sqlite_schema WHERE type = 'trigger' AND tbl_name LIKE 'definition%'";
        let triggers: Option<String> = db.query_row(triggers, [], |row| row.get(0)).unwrap();
        db.execute_batch(&triggers.unwrap_or_default()).unwrap();
        db.pragma_update(None, "foreign_keys", 0).unwrap();
        db.execute_batch(sql).unwrap();
    }

    /// Each row of the table without its text columns that nobody corrects.
    fn rows(&self) -> Vec<String> {
        let db = Connection::open(self.0.intellect_db()).unwrap();
        let sql = "SELECT id || ' ' || state || ' ' || coalesce(applied_version, '-') || ' ' \
                   || current_version || ' ' || created_ts || ' ' || state_ts || ' ' \
                   || state_seq || ' ' || coalesce(archived_ts, '-') FROM definitions ORDER BY id";
        rows(&db, sql, |row| row.get(0)).unwrap()
    }

    fn check(&self) -> Result<Vec<Corrected>, String> {
        check(&self.0).map_err(|error| error.to_string())
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.path());
    }
}

fn scanner(id: &str) -> DefinitionId {
    DefinitionId::Scanner(id.parse().unwrap())
}

fn saved(id: &DefinitionId, version: u32) -> SavedDefinition {
    SavedDefinition {
        id: id.clone(),
        version: DefinitionVersion::new(version).unwrap(),
        body: format!("{{\"n\":{version}}}"),
        catalogue_version: 1,
        cause: DefinitionCause::OwnerEdit,
        author: DefinitionAuthor::Owner,
        derived_from: None,
        targets: vec![],
    }
}

fn draft(id: &DefinitionId, version: u32) -> Event {
    Event::DefinitionDraftSaved(DefinitionDraftSaved(saved(id, version)))
}

fn applied(id: &DefinitionId, version: u32) -> Event {
    Event::DefinitionApplied(DefinitionApplied {
        saved: saved(id, version),
        config_version: 1,
        plan_epoch: 1,
    })
}

/// Four scanners: a draft, an active one that was paused, a paused one that was edited, and an
/// archived one that was active and was restored once.
fn day() -> Vec<Event> {
    let mut events = Vec::new();
    for id in ["sc_draft", "sc_active", "sc_paused", "sc_archived"].map(scanner) {
        events.push(Event::DefinitionCreated(DefinitionCreated {
            id: id.clone(),
            origin: DefinitionOrigin::User,
            name: "A".to_owned(),
            template: None,
        }));
        events.push(draft(&id, 1));
        if id != scanner("sc_draft") {
            events.push(applied(&id, 2));
        }
    }
    let pause = |id| Event::DefinitionPaused(DefinitionPaused { id });
    let archive = |id| Event::DefinitionArchived(DefinitionArchived { id });
    let [active, paused, archived] = ["sc_active", "sc_paused", "sc_archived"].map(scanner);
    events.extend([
        pause(active.clone()),
        Event::DefinitionResumed(DefinitionResumed { id: active }),
        pause(paused.clone()),
        draft(&paused, 3),
        applied(&paused, 4),
        archive(archived.clone()),
        Event::DefinitionRestored(DefinitionRestored {
            id: archived.clone(),
        }),
        draft(&archived, 3),
        archive(archived),
    ]);
    events
}

const RIGHT: [&str; 4] = [
    "sc_active ACTIVE 2 2 30 130 13 -",
    "sc_archived ARCHIVED 2 3 90 200 20 200",
    "sc_draft DRAFT - 1 10 10 1 -",
    "sc_paused PAUSED 4 4 60 140 14 -",
];

#[test]
fn t_stu_027_a_state_that_is_not_that_of_the_last_record_is_corrected_and_named() {
    let temp = Temp::new("states", day());
    let right = RIGHT.map(str::to_owned);
    assert_eq!(temp.rows(), right);
    assert_eq!(temp.check(), Ok(vec![]));

    let corrected = |id: &str, stored: &str, journal| Corrected {
        id: id.to_owned(),
        stored: stored.to_owned(),
        journal,
    };
    use DefinitionState::{Active, Archived, Draft, Paused};
    for (id, stored, expected) in [
        ("sc_archived", "ACTIVE", Archived),
        ("sc_archived", "DRAFT", Archived),
        ("sc_paused", "ACTIVE", Paused),
        ("sc_draft", "ACTIVE", Draft),
        ("sc_active", "ARCHIVED", Active),
    ] {
        temp.tamper(&format!(
            "UPDATE definitions SET state = '{stored}', state_ts = 1, state_seq = 2, \
             archived_ts = 3 WHERE id = '{id}'"
        ));
        let found = temp.check();
        assert_eq!(found, Ok(vec![corrected(id, stored, expected)]), "{id}");
        assert_eq!(temp.rows(), right, "{id} {stored}");
        assert_eq!(temp.check(), Ok(vec![]));
    }

    temp.tamper("UPDATE definitions SET state = 'ACTIVE', archived_ts = NULL");
    let found = temp.check().unwrap();
    let found: Vec<_> = found.iter().map(|it| (&it.id[..], it.journal)).collect();
    let all = [
        ("sc_archived", Archived),
        ("sc_draft", Draft),
        ("sc_paused", Paused),
    ];
    assert_eq!(found, all);
    assert_eq!(temp.rows(), right);
}

/// The check of an update compares every table with its rebuild, and this one is put right first.
#[test]
fn t_stu_027_a_wrong_state_keeps_no_new_build_from_starting() {
    let temp = Temp::new("update", day());
    let starts = || {
        let lock = InstanceLock::take(&temp.0).unwrap();
        let fits = |_: &mut Reader| Ok::<(), OpenError>(());
        update::open(&temp.0, &lock, Some("2.2.0 0a1b2c3"), fits, &|| {})
    };
    temp.tamper("UPDATE definitions SET state = 'ACTIVE' WHERE id = 'sc_archived'");
    assert!(starts().unwrap());
    assert_eq!(temp.rows(), RIGHT.map(str::to_owned));

    // Any other difference still does.
    temp.tamper("UPDATE definitions SET created_ts = 1 WHERE id = 'sc_archived'");
    let error = starts().unwrap_err();
    assert!(format!("{error:?}").contains("OtherRows"), "{error:?}");
}

#[test]
fn t_stu_027_a_version_that_is_not_that_of_the_journal_is_damage_and_nothing_is_corrected() {
    let hash = |body: &str| hex(PayloadHash::of(body.as_bytes()).as_bytes());
    let own = hash(r#"{"n":7}"#);
    let changes = [
        // Only the body, only the hash, and both so that they fit each other.
        "UPDATE definition_versions SET body_json = '{\"n\":7}' WHERE id = 'sc_active' AND \
         version = 1"
            .to_owned(),
        format!(
            "UPDATE definition_versions SET body_hash = '{own}' WHERE id = 'sc_active' AND \
             version = 2"
        ),
        format!(
            "UPDATE definition_versions SET body_json = '{{\"n\":7}}', body_hash = '{own}' \
             WHERE id = 'sc_active' AND version = 2"
        ),
        "DELETE FROM definition_versions WHERE id = 'sc_active' AND version = 1".to_owned(),
        "INSERT INTO definition_versions SELECT id, 9, body_json, body_hash, 1, 'OWNER_EDIT', \
         NULL, NULL, NULL, NULL, 'OWNER', 1 FROM definition_versions WHERE id = 'sc_active' AND \
         version = 1"
            .to_owned(),
        "DELETE FROM definitions WHERE id = 'sc_active'".to_owned(),
        "UPDATE definitions SET id = 'sc_active2' WHERE id = 'sc_active'".to_owned(),
    ];
    for (number, change) in changes.into_iter().enumerate() {
        let temp = Temp::new(&format!("version-{number}"), day());
        temp.tamper("UPDATE definitions SET state = 'ACTIVE' WHERE id = 'sc_archived'");
        temp.tamper(&change);
        let rows = temp.rows();
        let error = temp.check().unwrap_err();
        let start = "the tables of the scanners and strategies are not those of the journal, at \
                     sc_active";
        assert!(error.starts_with(start), "{change}: {error}");
        assert_eq!(temp.rows(), rows, "{change}");
    }
}

#[test]
fn without_a_file_there_is_nothing_to_compare_and_none_is_made() {
    let temp = Temp::new("no-file", vec![]);
    assert_eq!(temp.check(), Ok(vec![]));
    fs::remove_file(temp.0.intellect_db()).unwrap();
    assert_eq!(temp.check(), Ok(vec![]));
    assert!(!temp.0.intellect_db().exists());

    fs::write(temp.0.intellect_db(), "no database").unwrap();
    assert!(temp.check().is_err());
}
