//! The tables of the scanners, the strategies and the plans that run them (10 §3b, 08 §Scanner or
//! strategy definition). The ConfigAuthority has decided each change. A record that the machine of
//! 08 does not allow is an error of the engine and fails its commit.

use super::{change_row, contradiction, hex, seq_of};
use intellect_core::definition::DefinitionVersion;
use intellect_core::enums::DefinitionState;
use intellect_core::event::{
    DefinitionApplied, DefinitionCreated, DefinitionDraftDiscarded, DefinitionId,
    DefinitionRenamed, DefinitionTarget, PlanActivated, PlanMember, Record, SavedDefinition,
};
use intellect_core::id::canonical_text;
use rusqlite::{OptionalExtension, Transaction, params};

use DefinitionState::{Active, Archived, Draft, Paused};

/// The first version comes with the next record, so its number stands here already.
pub(super) fn create(
    tx: &Transaction,
    record: &Record,
    created: &DefinitionCreated,
) -> rusqlite::Result<()> {
    let values = params![
        created.id.to_string(),
        kind(&created.id),
        created.origin.to_string(),
        created.name,
        record.ts_ns.0,
        seq_of(tx, record)?,
    ];
    let sql = "INSERT INTO definitions \
               VALUES (?1, ?2, ?3, ?4, 'DRAFT', NULL, 1, NULL, ?5, ?5, ?6, NULL)";
    tx.execute(sql, values)?;
    Ok(())
}

/// A draft beside an applied version leaves the state as it is.
pub(super) fn save_draft(
    tx: &Transaction,
    record: &Record,
    saved: &SavedDefinition,
) -> rusqlite::Result<()> {
    expect_state(tx, &saved.id, &[Draft, Active, Paused])?;
    add_version(tx, record, saved, None)
}

/// The version of the draft stays, like every version (10 §3b).
pub(super) fn discard_draft(
    tx: &Transaction,
    draft: &DefinitionDraftDiscarded,
) -> rusqlite::Result<()> {
    let DefinitionDraftDiscarded { id, version } = draft;
    expect_state(tx, id, &[Draft, Active, Paused])?;
    let version = version.get();
    let no_draft =
        format!("version {version} of definition {id} is no draft beside an applied version");
    let sql = "UPDATE definitions SET current_version = applied_version \
               WHERE id = ?1 AND current_version = ?2 AND applied_version < ?2";
    change_row(tx, &no_draft, sql, params![id.to_string(), version])
}

pub(super) fn rename(tx: &Transaction, renamed: &DefinitionRenamed) -> rusqlite::Result<()> {
    expect_state(tx, &renamed.id, &[Draft, Active, Paused])?;
    let sql = "UPDATE definitions SET name = ?2 WHERE id = ?1";
    tx.execute(sql, [renamed.id.to_string(), renamed.name.clone()])?;
    Ok(())
}

pub(super) fn apply(
    tx: &Transaction,
    record: &Record,
    applied: &DefinitionApplied,
) -> rusqlite::Result<()> {
    let saved = &applied.saved;
    let state = expect_state(tx, &saved.id, &[Draft, Active, Paused])?;
    let in_force = (applied.config_version, applied.plan_epoch);
    add_version(tx, record, saved, Some(in_force))?;
    let sql = "UPDATE definitions SET applied_version = ?2 WHERE id = ?1";
    tx.execute(sql, params![saved.id.to_string(), saved.version.get()])?;
    // What the owner has paused starts only when they resume it (08 T-FSM-365).
    if state == Paused {
        return Ok(());
    }
    enter(tx, record, &saved.id, Active)
}

pub(super) fn pause(tx: &Transaction, record: &Record, id: &DefinitionId) -> rusqlite::Result<()> {
    expect_state(tx, id, &[Active])?;
    enter(tx, record, id, Paused)
}

pub(super) fn resume(tx: &Transaction, record: &Record, id: &DefinitionId) -> rusqlite::Result<()> {
    expect_state(tx, id, &[Paused])?;
    enter(tx, record, id, Active)
}

pub(super) fn archive(
    tx: &Transaction,
    record: &Record,
    id: &DefinitionId,
) -> rusqlite::Result<()> {
    expect_state(tx, id, &[Draft, Active, Paused])?;
    enter(tx, record, id, Archived)
}

pub(super) fn restore(
    tx: &Transaction,
    record: &Record,
    id: &DefinitionId,
) -> rusqlite::Result<()> {
    expect_state(tx, id, &[Archived])?;
    enter(tx, record, id, Draft)
}

pub(super) fn activate_plan(
    tx: &Transaction,
    record: &Record,
    plan: &PlanActivated,
) -> rusqlite::Result<()> {
    let epoch = plan.plan_epoch;
    let sql = "SELECT coalesce(max(plan_epoch), 0) FROM evaluation_plans";
    let latest: u64 = tx.query_row(sql, [], |row| row.get(0))?;
    // The highest epoch is the plan in force, so a lower one would never be.
    if epoch <= latest {
        let message = format!("plan epoch {epoch} does not come after {latest}");
        return Err(contradiction(message));
    }
    tx.execute(
        "INSERT INTO evaluation_plans VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            epoch,
            plan.config_version,
            hex(plan.plan_hash.as_bytes()),
            command(tx, record)?,
            record.ts_ns.0,
        ],
    )?;
    for PlanMember {
        id,
        version,
        paused,
    } in &plan.members
    {
        // A plan can name an active definition as paused, and never a paused one as running.
        let allowed: &[_] = if *paused {
            &[Active, Paused]
        } else {
            &[Active]
        };
        expect_state(tx, id, allowed)?;
        let missing = format!(
            "plan {epoch} runs version {} of definition {id}, which was never applied",
            version.get()
        );
        // Only an apply gives a version the number of its config.
        let sql = "INSERT INTO plan_members SELECT ?1, id, version, ?4 FROM definition_versions \
                   WHERE id = ?2 AND version = ?3 AND config_version IS NOT NULL";
        let values = params![epoch, id.to_string(), version.get(), paused];
        change_row(tx, &missing, sql, values)?;
    }
    Ok(())
}

/// `in_force` is the configuration version and the plan epoch of a version that is applied.
fn add_version(
    tx: &Transaction,
    record: &Record,
    saved: &SavedDefinition,
    in_force: Option<(u64, u64)>,
) -> rusqlite::Result<()> {
    let (id, version) = (saved.id.to_string(), saved.version.get());
    let sql = "SELECT coalesce(max(version), 0) FROM definition_versions WHERE id = ?1";
    let latest: u32 = tx.query_row(sql, [&id], |row| row.get(0))?;
    if Some(version) != latest.checked_add(1) {
        let message = format!("version {version} of definition {id} does not follow {latest}");
        return Err(contradiction(message));
    }
    let derived_from = saved.derived_from.map(DefinitionVersion::get);
    // Every version up to the latest one is there.
    if let Some(from) = derived_from.filter(|from| *from > latest) {
        let message =
            format!("version {version} of definition {id} comes from {from}, which is not there");
        return Err(contradiction(message));
    }
    tx.execute(
        "INSERT INTO definition_versions \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            id,
            version,
            saved.body,
            hex(saved.body_hash().as_bytes()),
            saved.catalogue_version,
            saved.cause.to_string(),
            derived_from,
            command(tx, record)?,
            in_force.map(|(config_version, _)| config_version),
            in_force.map(|(_, plan_epoch)| plan_epoch),
            saved.author.to_string(),
            record.ts_ns.0,
        ],
    )?;
    for target in &saved.targets {
        let (kind, target) = match target {
            DefinitionTarget::Scanner(id) => ("SCANNER", id.to_string()),
            DefinitionTarget::AlertRoute(id) => ("ALERT_ROUTE", id.clone()),
            DefinitionTarget::Instrument(id) => ("INSTRUMENT", id.to_string()),
        };
        let sql = "INSERT INTO definition_refs VALUES (?1, ?2, ?3, ?4)";
        tx.execute(sql, params![id, version, kind, target])?;
    }
    let sql = "UPDATE definitions SET current_version = ?2 WHERE id = ?1";
    tx.execute(sql, params![id, version])?;
    Ok(())
}

/// The boot check compares the state with the last record that named one, whose `seq` stands beside
/// it. That record can name the state that was there already.
fn enter(
    tx: &Transaction,
    record: &Record,
    id: &DefinitionId,
    state: DefinitionState,
) -> rusqlite::Result<()> {
    let at = record.ts_ns.0;
    let archived_at = (state == Archived).then_some(at);
    let sql = "UPDATE definitions SET state = ?2, state_ts = ?3, state_seq = ?4, archived_ts = ?5 \
               WHERE id = ?1";
    let seq = seq_of(tx, record)?;
    tx.execute(
        sql,
        params![id.to_string(), state.to_string(), at, seq, archived_at],
    )?;
    Ok(())
}

fn expect_state(
    tx: &Transaction,
    id: &DefinitionId,
    allowed: &[DefinitionState],
) -> rusqlite::Result<DefinitionState> {
    let sql = "SELECT state FROM definitions WHERE id = ?1 AND kind = ?2";
    let state: Option<String> = tx
        .query_row(sql, [&id.to_string(), kind(id)], |row| row.get(0))
        .optional()?;
    let Some(state) = state else {
        return Err(contradiction(format!("there is no definition {id}")));
    };
    let mut allowed = allowed.iter().copied();
    allowed
        .find(|allowed| allowed.to_string() == state)
        .ok_or_else(|| {
            let message = format!("definition {id} is {state}, which this change does not allow");
            contradiction(message)
        })
}

fn kind(id: &DefinitionId) -> &'static str {
    match id {
        DefinitionId::Scanner(_) => "SCANNER",
        DefinitionId::Strategy(_) => "STRATEGY",
    }
}

/// The id of the command that caused the record. The journal does not say of what kind the id of a
/// cause is, but a cause that is a record stands in it already.
fn command(tx: &Transaction, record: &Record) -> rusqlite::Result<Option<String>> {
    let Some(cause) = &record.causation_id else {
        return Ok(None);
    };
    let sql = "SELECT EXISTS (SELECT 1 FROM journal WHERE event_id = ?1)";
    let is_a_record: bool = tx.query_row(sql, [cause.as_bytes()], |row| row.get(0))?;
    Ok((!is_a_record).then(|| canonical_text(cause.as_bytes())))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::projection::testing::{Db, id};
    use intellect_core::event::{
        DefinitionArchived, DefinitionAuthor, DefinitionCause, DefinitionDraftSaved,
        DefinitionOrigin, DefinitionPaused, DefinitionRestored, DefinitionResumed, Event, LinkedId,
    };
    use intellect_core::id::{EventId, PayloadHash};
    use intellect_core::scope::InstrumentId;

    const TABLES: [&str; 5] = [
        "definitions",
        "definition_versions",
        "definition_refs",
        "evaluation_plans",
        "plan_members",
    ];

    fn scanner() -> DefinitionId {
        DefinitionId::Scanner("sc_calls".parse().unwrap())
    }

    fn strategy() -> DefinitionId {
        DefinitionId::Strategy("st_calls".parse().unwrap())
    }

    fn create(id: DefinitionId, origin: DefinitionOrigin) -> Event {
        Event::DefinitionCreated(DefinitionCreated {
            id,
            origin,
            name: "Calls".to_owned(),
            template: None,
        })
    }

    /// The body is `abc`, whose hash is known.
    fn saved(id: DefinitionId, version: u32) -> SavedDefinition {
        SavedDefinition {
            id,
            version: DefinitionVersion::new(version).unwrap(),
            body: "abc".to_owned(),
            catalogue_version: 4,
            cause: DefinitionCause::OwnerEdit,
            author: DefinitionAuthor::Owner,
            derived_from: DefinitionVersion::new(version - 1).ok(),
            targets: vec![],
        }
    }

    fn save(id: DefinitionId, version: u32) -> Event {
        Event::DefinitionDraftSaved(DefinitionDraftSaved(saved(id, version)))
    }

    fn discard(id: DefinitionId, version: u32) -> Event {
        let version = DefinitionVersion::new(version).unwrap();
        Event::DefinitionDraftDiscarded(DefinitionDraftDiscarded { id, version })
    }

    fn apply(id: DefinitionId, version: u32) -> Event {
        Event::DefinitionApplied(DefinitionApplied {
            saved: saved(id, version),
            config_version: 88,
            plan_epoch: 6,
        })
    }

    fn rename(id: DefinitionId) -> Event {
        let name = "Puts".to_owned();
        Event::DefinitionRenamed(DefinitionRenamed { id, name })
    }

    fn pause(id: DefinitionId) -> Event {
        Event::DefinitionPaused(DefinitionPaused { id })
    }

    fn resume(id: DefinitionId) -> Event {
        Event::DefinitionResumed(DefinitionResumed { id })
    }

    fn archive(id: DefinitionId) -> Event {
        Event::DefinitionArchived(DefinitionArchived { id })
    }

    fn restore(id: DefinitionId) -> Event {
        Event::DefinitionRestored(DefinitionRestored { id })
    }

    fn plan(epoch: u64, members: Vec<PlanMember>) -> Event {
        Event::PlanActivated(PlanActivated {
            plan_epoch: epoch,
            config_version: 88,
            plan_hash: PayloadHash::of(b"abc"),
            members,
        })
    }

    fn member(id: DefinitionId, version: u32, paused: bool) -> PlanMember {
        PlanMember {
            id,
            version: DefinitionVersion::new(version).unwrap(),
            paused,
        }
    }

    /// A scanner is applied (2), a strategy that hears it is applied (4) and paused (5), and then the
    /// scanner is paused (6) and archived (7).
    pub fn steps_of_a_scanner() -> Vec<Event> {
        let mut hears = DefinitionApplied {
            saved: saved(strategy(), 1),
            config_version: 88,
            plan_epoch: 6,
        };
        let DefinitionId::Scanner(heard) = scanner() else {
            panic!("not a scanner");
        };
        hears.saved.targets.push(DefinitionTarget::Scanner(heard));
        vec![
            create(scanner(), DefinitionOrigin::User),
            apply(scanner(), 1),
            create(strategy(), DefinitionOrigin::User),
            Event::DefinitionApplied(hears),
            pause(strategy()),
            pause(scanner()),
            archive(scanner()),
        ]
    }

    /// Records that leave a row in each of the tables.
    pub fn examples() -> Vec<Event> {
        let mut applied = DefinitionApplied {
            saved: saved(strategy(), 1),
            config_version: 88,
            plan_epoch: 6,
        };
        let on = DefinitionTarget::Instrument(InstrumentId::Spx);
        applied.saved.targets.push(on);
        vec![
            create(strategy(), DefinitionOrigin::User),
            Event::DefinitionApplied(applied),
            plan(6, vec![member(strategy(), 1, false)]),
            save(strategy(), 2),
            discard(strategy(), 2),
            pause(strategy()),
            apply(strategy(), 3),
            plan(7, vec![member(strategy(), 3, true)]),
        ]
    }

    const HASH: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    /// The id of the command of the record with this `seq`.
    fn command_of(seq: u64) -> String {
        format!("019b76da-a87b-7f5a-875c-{:012x}", 1_000 + seq)
    }

    /// The whole life of a definition: 08, T-FSM-192 to T-FSM-205.
    #[test]
    fn t_a_007_each_step_of_a_definition_is_in_its_row() {
        let mut db = Db::new();
        for (event, row) in [
            // The columns: the state and why it is paused; the current and the applied version;
            // when it was created; the time and the `seq` of its state; when it was archived.
            (
                create(strategy(), DefinitionOrigin::Template),
                "'Calls' 'DRAFT' NULL 1 NULL 10 10 1 NULL",
            ),
            (
                save(strategy(), 1),
                "'Calls' 'DRAFT' NULL 1 NULL 10 10 1 NULL",
            ),
            (
                save(strategy(), 2),
                "'Calls' 'DRAFT' NULL 2 NULL 10 10 1 NULL",
            ),
            (
                apply(strategy(), 3),
                "'Calls' 'ACTIVE' NULL 3 3 10 40 4 NULL",
            ),
            (
                save(strategy(), 4),
                "'Calls' 'ACTIVE' NULL 4 3 10 40 4 NULL",
            ),
            (
                apply(strategy(), 5),
                "'Calls' 'ACTIVE' NULL 5 5 10 60 6 NULL",
            ),
            (pause(strategy()), "'Calls' 'PAUSED' NULL 5 5 10 70 7 NULL"),
            (rename(strategy()), "'Puts' 'PAUSED' NULL 5 5 10 70 7 NULL"),
            (resume(strategy()), "'Puts' 'ACTIVE' NULL 5 5 10 90 9 NULL"),
            (
                archive(strategy()),
                "'Puts' 'ARCHIVED' NULL 5 5 10 100 10 100",
            ),
            (
                restore(strategy()),
                "'Puts' 'DRAFT' NULL 5 5 10 110 11 NULL",
            ),
            (
                save(strategy(), 6),
                "'Puts' 'DRAFT' NULL 6 5 10 110 11 NULL",
            ),
            (
                archive(strategy()),
                "'Puts' 'ARCHIVED' NULL 6 5 10 130 13 130",
            ),
        ] {
            db.apply(event.clone()).unwrap();
            let row = format!("'st_calls' 'STRATEGY' 'TEMPLATE' {row}");
            assert_eq!(db.rows("definitions"), [row], "{event:?}");
        }
        // Nothing of it is removed.
        assert_eq!(db.rows("definition_versions").len(), 6);
    }

    #[test]
    fn a_version_has_its_body_its_command_and_what_it_points_at() {
        let mut db = Db::new();
        db.apply(create(scanner(), DefinitionOrigin::User)).unwrap();
        db.apply(create(strategy(), DefinitionOrigin::Import))
            .unwrap();
        let draft = SavedDefinition {
            cause: DefinitionCause::Import,
            author: DefinitionAuthor::Engine,
            derived_from: None,
            targets: vec![
                DefinitionTarget::Scanner("sc_calls".parse().unwrap()),
                DefinitionTarget::AlertRoute("trade.signal".to_owned()),
                DefinitionTarget::Instrument(InstrumentId::Spx),
            ],
            ..saved(strategy(), 1)
        };
        db.apply(Event::DefinitionDraftSaved(DefinitionDraftSaved(draft)))
            .unwrap();
        db.apply(apply(strategy(), 2)).unwrap();
        let kinds: Vec<_> = db.rows("definitions");
        assert!(kinds[0].starts_with("'sc_calls' 'SCANNER' 'USER' "));
        assert!(kinds[1].starts_with("'st_calls' 'STRATEGY' 'IMPORT' "));
        let versions = [
            format!(
                "'st_calls' 1 'abc' '{HASH}' 4 'IMPORT' NULL '{}' NULL NULL 'ENGINE' 30",
                command_of(3)
            ),
            format!(
                "'st_calls' 2 'abc' '{HASH}' 4 'OWNER_EDIT' 1 '{}' 88 6 'OWNER' 40",
                command_of(4)
            ),
        ];
        assert_eq!(db.rows("definition_versions"), versions);
        // The second version points at nothing.
        let refs = [
            "'st_calls' 1 'ALERT_ROUTE' 'trade.signal'",
            "'st_calls' 1 'INSTRUMENT' 'SPX'",
            "'st_calls' 1 'SCANNER' 'sc_calls'",
        ];
        assert_eq!(db.rows("definition_refs"), refs);
    }

    /// What 08 does not list is refused, and so is a definition that is not there.
    #[test]
    fn a_step_that_the_machine_of_08_does_not_have_is_an_error() {
        let to = |state: &str| -> Vec<Event> {
            let mut steps = vec![
                create(strategy(), DefinitionOrigin::User),
                save(strategy(), 1),
            ];
            match state {
                "ACTIVE" => steps.push(apply(strategy(), 2)),
                "PAUSED" => steps.extend([apply(strategy(), 2), pause(strategy())]),
                "ARCHIVED" => steps.push(archive(strategy())),
                _ => {}
            }
            steps
        };
        for (state, next, allowed) in [
            ("DRAFT", 2, "save rename apply archive"),
            ("ACTIVE", 3, "save rename apply pause archive"),
            ("PAUSED", 3, "save rename apply resume archive"),
            ("ARCHIVED", 2, "restore"),
        ] {
            for (step, event) in [
                ("save", save(strategy(), next)),
                ("rename", rename(strategy())),
                ("apply", apply(strategy(), next)),
                ("pause", pause(strategy())),
                ("resume", resume(strategy())),
                ("archive", archive(strategy())),
                ("restore", restore(strategy())),
            ] {
                let mut db = Db::new();
                for before in to(state) {
                    db.apply(before).unwrap();
                }
                if allowed.split(' ').any(|allowed| allowed == step) {
                    db.apply(event).unwrap();
                    continue;
                }
                let expected =
                    format!("definition st_calls is {state}, which this change does not allow");
                assert_eq!(db.refused(event, &TABLES), expected, "{step}");
            }
        }
        let mut db = Db::new();
        db.apply(create(scanner(), DefinitionOrigin::User)).unwrap();
        // The id of a scanner is not that of a strategy.
        let other = DefinitionId::Strategy("sc_calls".parse().unwrap());
        for event in [save(other.clone(), 1), pause(other), restore(strategy())] {
            let message = db.refused(event, &TABLES);
            assert!(message.starts_with("there is no definition s"), "{message}");
        }
    }

    #[test]
    fn t_stu_001_an_id_is_used_once_and_its_versions_rise_by_one() {
        let mut db = Db::new();
        db.apply(create(strategy(), DefinitionOrigin::User))
            .unwrap();
        db.apply(save(strategy(), 1)).unwrap();
        for version in [1, 3] {
            let message = db.refused(save(strategy(), version), &TABLES);
            let expected = format!("version {version} of definition st_calls does not follow 1");
            assert_eq!(message, expected);
        }
        db.apply(archive(strategy())).unwrap();
        let again = create(strategy(), DefinitionOrigin::User);
        let message = db.refused(again, &TABLES);
        assert_eq!(message, "UNIQUE constraint failed: definitions.id");
    }

    #[test]
    fn a_plan_has_its_members_and_every_epoch_stays() {
        let mut db = Db::new();
        for event in [
            create(scanner(), DefinitionOrigin::User),
            create(strategy(), DefinitionOrigin::User),
            apply(scanner(), 1),
            apply(strategy(), 1),
            apply(strategy(), 2),
            pause(strategy()),
        ] {
            db.apply(event).unwrap();
        }
        let both = vec![member(scanner(), 1, false), member(strategy(), 2, true)];
        db.apply(plan(6, both)).unwrap();
        // An epoch can be left out: an Apply that failed used it up.
        db.apply(plan(9, vec![])).unwrap();
        let plans = [
            format!("6 88 '{HASH}' '{}' 70", command_of(7)),
            format!("9 88 '{HASH}' '{}' 80", command_of(8)),
        ];
        assert_eq!(db.rows("evaluation_plans"), plans);
        let members = ["6 'sc_calls' 1 0", "6 'st_calls' 2 1"];
        assert_eq!(db.rows("plan_members"), members);

        for epoch in [0, 6, 8, 9] {
            let message = db.refused(plan(epoch, vec![]), &TABLES);
            let expected = format!("plan epoch {epoch} does not come after 9");
            assert_eq!(message, expected);
        }
    }

    /// T-FSM-206: whatever names an archived definition as active is refused, and so is a member
    /// that was never applied.
    #[test]
    fn t_fsm_206_a_plan_runs_only_what_is_in_force_at_a_version_that_was_applied() {
        let mut db = Db::new();
        for event in [
            create(strategy(), DefinitionOrigin::User),
            apply(strategy(), 1),
            save(strategy(), 2),
        ] {
            db.apply(event).unwrap();
        }
        let runs = |id, version| plan(6, vec![member(id, version, false)]);
        // The draft of the owner, and a version that is not there.
        for version in [2, 3] {
            let message = db.refused(runs(strategy(), version), &TABLES);
            let expected = format!(
                "plan 6 runs version {version} of definition st_calls, which was never applied"
            );
            assert_eq!(message, expected);
        }
        let message = db.refused(runs(scanner(), 1), &TABLES);
        assert_eq!(message, "there is no definition sc_calls");
        // The id of a strategy is not that of a scanner.
        let other = DefinitionId::Scanner("st_calls".parse().unwrap());
        let message = db.refused(runs(other, 1), &TABLES);
        assert_eq!(message, "there is no definition st_calls");
        db.apply(archive(strategy())).unwrap();
        for state in ["ARCHIVED", "DRAFT"] {
            let message = db.refused(runs(strategy(), 1), &TABLES);
            let expected =
                format!("definition st_calls is {state}, which this change does not allow");
            assert_eq!(message, expected);
            if state == "ARCHIVED" {
                db.apply(restore(strategy())).unwrap();
            }
        }
    }

    #[test]
    fn a_plan_does_not_run_a_paused_definition() {
        let mut db = Db::new();
        for event in [
            create(strategy(), DefinitionOrigin::User),
            apply(strategy(), 1),
            pause(strategy()),
        ] {
            db.apply(event).unwrap();
        }
        let has = |epoch, paused| plan(epoch, vec![member(strategy(), 1, paused)]);
        let message = db.refused(has(6, false), &TABLES);
        let expected = "definition st_calls is PAUSED, which this change does not allow";
        assert_eq!(message, expected);
        db.apply(has(6, true)).unwrap();
        db.apply(resume(strategy())).unwrap();
        db.apply(has(7, false)).unwrap();
        // The other way round nothing runs that the owner has stopped.
        db.apply(has(8, true)).unwrap();
        let members = ["6 'st_calls' 1 1", "7 'st_calls' 1 0", "8 'st_calls' 1 1"];
        assert_eq!(db.rows("plan_members"), members);
    }

    /// ADR-0053: the owner can apply an edit of what they paused, and nothing starts by it.
    #[test]
    fn t_fsm_365_an_edit_of_a_paused_definition_is_applied_and_starts_nothing() {
        let mut db = Db::new();
        let row = |rest: &str| [format!("'st_calls' 'STRATEGY' 'USER' 'Calls' {rest}")];
        for (event, expected) in [
            (
                create(strategy(), DefinitionOrigin::User),
                "'DRAFT' NULL 1 NULL 10 10 1 NULL",
            ),
            (apply(strategy(), 1), "'ACTIVE' NULL 1 1 10 20 2 NULL"),
            (pause(strategy()), "'PAUSED' NULL 1 1 10 30 3 NULL"),
            (save(strategy(), 2), "'PAUSED' NULL 2 1 10 30 3 NULL"),
            // It is paused since the owner paused it.
            (apply(strategy(), 3), "'PAUSED' NULL 3 3 10 30 3 NULL"),
        ] {
            db.apply(event).unwrap();
            assert_eq!(db.rows("definitions"), row(expected));
        }
        let of = |epoch, paused| plan(epoch, vec![member(strategy(), 3, paused)]);
        let message = db.refused(of(6, false), &TABLES);
        let expected = "definition st_calls is PAUSED, which this change does not allow";
        assert_eq!(message, expected);
        db.apply(of(6, true)).unwrap();
        db.apply(resume(strategy())).unwrap();
        assert_eq!(
            db.rows("definitions"),
            row("'ACTIVE' NULL 3 3 10 70 7 NULL")
        );
        db.apply(of(7, false)).unwrap();
        let members = ["6 'st_calls' 3 1", "7 'st_calls' 3 0"];
        assert_eq!(db.rows("plan_members"), members);
    }

    /// 10 §3b: the version that is applied is the current one again, and no row goes.
    #[test]
    fn a_draft_that_is_discarded_gives_way_to_the_version_that_is_applied() {
        let mut db = Db::new();
        let versions = |db: &Db| -> String {
            let sql = "SELECT concat_ws(' ', state, state_seq, current_version, applied_version, \
                       (SELECT count(*) FROM definition_versions)) FROM definitions";
            db.db.query_row(sql, [], |row| row.get(0)).unwrap()
        };
        db.apply(create(strategy(), DefinitionOrigin::User))
            .unwrap();
        db.apply(save(strategy(), 1)).unwrap();
        // The state and the record it is from; the current and the applied version; all versions.
        for (event, expected) in [
            (apply(strategy(), 2), "ACTIVE 3 2 2 2"),
            (save(strategy(), 3), "ACTIVE 3 3 2 3"),
            (discard(strategy(), 3), "ACTIVE 3 2 2 3"),
            // Its number is used up.
            (save(strategy(), 4), "ACTIVE 3 4 2 4"),
            (save(strategy(), 5), "ACTIVE 3 5 2 5"),
            (pause(strategy()), "PAUSED 8 5 2 5"),
            // Not the draft before it either.
            (discard(strategy(), 5), "PAUSED 8 2 2 5"),
            (apply(strategy(), 6), "PAUSED 8 6 6 6"),
            (archive(strategy()), "ARCHIVED 11 6 6 6"),
            (restore(strategy()), "DRAFT 12 6 6 6"),
            (save(strategy(), 7), "DRAFT 12 7 6 7"),
            (discard(strategy(), 7), "DRAFT 12 6 6 7"),
        ] {
            db.apply(event.clone()).unwrap();
            assert_eq!(versions(&db), expected, "{event:?}");
        }
    }

    #[test]
    fn only_the_draft_that_waits_beside_an_applied_version_is_discarded() {
        let mut db = Db::new();
        db.apply(create(strategy(), DefinitionOrigin::User))
            .unwrap();
        let no_draft = |version| {
            format!(
                "version {version} of definition st_calls is no draft beside an applied version"
            )
        };
        for (event, wrong) in [
            // Never applied, so there is nothing to go back to.
            (save(strategy(), 1), vec![1]),
            // The applied version itself, an earlier one and one that is not there.
            (apply(strategy(), 2), vec![2, 1, 3]),
            (save(strategy(), 3), vec![1, 2, 4]),
            // An earlier draft, which the new one has replaced.
            (save(strategy(), 4), vec![3]),
            // It is discarded once.
            (discard(strategy(), 4), vec![4, 3]),
        ] {
            db.apply(event).unwrap();
            for version in wrong {
                let message = db.refused(discard(strategy(), version), &TABLES);
                assert_eq!(message, no_draft(version));
            }
        }
        db.apply(save(strategy(), 5)).unwrap();
        db.apply(archive(strategy())).unwrap();
        let message = db.refused(discard(strategy(), 5), &TABLES);
        let expected = "definition st_calls is ARCHIVED, which this change does not allow";
        assert_eq!(message, expected);
        let message = db.refused(discard(scanner(), 1), &TABLES);
        assert_eq!(message, "there is no definition sc_calls");
    }

    #[test]
    fn a_version_comes_from_an_earlier_one_of_its_definition_or_from_none() {
        let mut db = Db::new();
        db.apply(create(strategy(), DefinitionOrigin::User))
            .unwrap();
        let from = |version, derived_from| {
            let derived_from = DefinitionVersion::new(derived_from).ok();
            Event::DefinitionDraftSaved(DefinitionDraftSaved(SavedDefinition {
                derived_from,
                ..saved(strategy(), version)
            }))
        };
        // The version itself is not there yet.
        for (version, wrong) in [(1, 1), (1, 77), (2, 2)] {
            let message = db.refused(from(version, wrong), &TABLES);
            let expected = format!(
                "version {version} of definition st_calls comes from {wrong}, which is not there"
            );
            assert_eq!(message, expected);
            if wrong == 77 {
                db.apply(from(1, 0)).unwrap();
            }
        }
        db.apply(from(2, 1)).unwrap();
        db.apply(from(3, 1)).unwrap();
    }

    /// The journal keeps an id without its kind. That of an earlier record is no command's.
    #[test]
    fn what_another_record_caused_names_no_command() {
        let mut db = Db::new();
        db.apply(create(strategy(), DefinitionOrigin::User))
            .unwrap();
        db.apply(apply(strategy(), 1)).unwrap();
        for (number, causation_id) in [(2, None), (3, Some(EventId::from_bytes(id(2)).unwrap()))] {
            let applied = Record {
                causation_id: causation_id.map(LinkedId::from),
                ..db.next(apply(strategy(), number))
            };
            db.apply_record(applied).unwrap();
        }
        let caused = Record {
            causation_id: Some(EventId::from_bytes(id(4)).unwrap().into()),
            ..db.next(plan(6, vec![member(strategy(), 3, false)]))
        };
        db.apply_record(caused).unwrap();
        db.apply(plan(7, vec![])).unwrap();
        let commands = |table, order| -> Vec<Option<String>> {
            let sql = format!("SELECT caused_by_command FROM {table} ORDER BY {order}");
            let mut query = db.db.prepare(&sql).unwrap();
            let rows = query.query_map([], |row| row.get(0)).unwrap();
            rows.map(Result::unwrap).collect()
        };
        let versions = commands("definition_versions", "version");
        assert_eq!(versions, [Some(command_of(2)), None, None]);
        let plans = commands("evaluation_plans", "plan_epoch");
        assert_eq!(plans, [None, Some(command_of(6))]);
    }

    /// The archive of a scanner asks for its referrers (REQ-STU-008).
    #[test]
    fn the_referrers_of_a_scanner_are_found_through_the_index_of_the_targets() {
        let db = Db::new().db;
        let sql = "EXPLAIN QUERY PLAN SELECT referrer_id, referrer_version FROM definition_refs \
                   WHERE target_kind = 'SCANNER' AND target_id = ?1";
        let plan: String = db.query_row(sql, ["sc_calls"], |row| row.get(3)).unwrap();
        let index = "INDEX definition_refs_target (target_kind=? AND target_id=?)";
        assert!(plan.contains(index), "{plan}");
    }
}
