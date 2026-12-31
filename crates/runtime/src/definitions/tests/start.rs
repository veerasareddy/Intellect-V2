//! What a start makes of its journal. A stored version that this build cannot read never runs in
//! part, it stops nothing else, and the owner learns which one it is and why.

use super::*;
use crate::engine::{Engine, StartError};
use crate::memory_store::MemoryStore;

const SPY_PUT: &str = "spy_move_put_5m";

/// The records, with another body in the applied versions of this one: another build wrote it.
pub(super) fn rewritten(desk: &Desk, id: &str, body: &str) -> Vec<Record> {
    let mut records = desk.records();
    let mut places = 0;
    for record in &mut records {
        if let Event::DefinitionApplied(applied) = &mut record.event
            && applied.saved.id.to_string() == id
        {
            body.clone_into(&mut applied.saved.body);
            places += 1;
        }
    }
    assert_eq!(places, 1);
    records
}

/// Id, version and reason, as the page can show them.
fn set_aside(desk: &Desk) -> Vec<(String, u32, Value)> {
    let all = desk.own.set_aside().iter();
    let all = all.map(|it| {
        let reason = refusal(Err::<(), _>(it.reason.clone()));
        (it.id.to_string(), it.version.get(), reason)
    });
    all.collect()
}

#[test]
fn what_this_build_cannot_read_waits_and_the_owner_learns_which_and_why() {
    let mut before = with_a_strategy("set-aside");
    before.made(template(SPY_PUT));
    before.put_in_force(SPY_PUT);
    let good = before.body(SPY_PUT);
    let written = serde_json::to_string(&good).unwrap();
    let others = [(BOTH, 2, false), (CALL, 2, false), (PUT, 2, false)];
    for (case, body) in [
        "{".to_owned(),
        written.replace(r#""SPY""#, r#""IWM""#),
        written.replace(r#""cooldown_seconds":60"#, r#""cooldown_seconds":0"#),
        written.replace(r#""kind":"SCANNER""#, r#""kind":"SCANNER","urgent":true"#),
    ]
    .into_iter()
    .enumerate()
    {
        assert_ne!(body, written);
        let stored = rewritten(&before, SPY_PUT, &body);
        let mut desk = Desk::with(&format!("set-aside-{case}"), &stored);
        // Its state is the owner's word and stays. The plan does not run it.
        assert_eq!(desk.stands(SPY_PUT), (Active, vec![1, 2], Some(2)));
        let with = |paused| json!([others[0], others[1], others[2], (SPY_PUT, 2, paused)]);
        assert_eq!(desk.members(), with(true));
        let jobs = desk.own.plan().derived([]).jobs;
        let mut expected = before.own.plan().derived([]).jobs;
        assert_eq!(expected.len(), 5);
        expected.retain(|job| !format!("{job:?}").contains(SPY_PUT));
        assert_eq!((jobs.len(), &jobs), (4, &expected));

        let named = set_aside(&desk);
        let [(id, version, reason)] = &named[..] else {
            panic!("{named:?}");
        };
        assert_eq!((id.as_str(), *version), (SPY_PUT, 2));
        let records = desk.records();
        let new = records[stored.len()..].iter().map(|it| &it.event);
        let new: Vec<_> = new.collect();
        let [Event::DefinitionRefused(refused), Event::PlanActivated(_)] = &new[..] else {
            panic!("{new:?}");
        };
        assert_eq!(refused.command, LifecycleCommand::Engine);
        assert_eq!(refused.id.to_string(), SPY_PUT);
        assert_eq!(&refusal(Err::<(), _>(refused.reason.clone())), reason);

        // The next start says it again and writes nothing.
        desk = desk.restarted();
        assert_eq!((set_aside(&desk), desk.records()), (named.clone(), records));
        // It stops no command for another one.
        desk.pause(CALL).unwrap();
        desk.resume(CALL).unwrap();
        assert_eq!(set_aside(&desk), named);

        // The owner pauses it: no other plan follows. A resume tells them the same again.
        desk.pause(SPY_PUT).unwrap();
        assert_eq!(desk.left(), ["DefinitionPaused"]);
        assert_eq!((desk.members(), set_aside(&desk)), (with(true), vec![]));
        assert_eq!(&refusal(desk.resume(SPY_PUT)), reason);
        assert_eq!(desk.stands(SPY_PUT).0, Paused);
        // A body that can be read runs again.
        desk.save(SPY_PUT, Some(2), good.clone()).unwrap();
        desk.put_in_force(SPY_PUT);
        desk.resume(SPY_PUT).unwrap();
        assert_eq!(desk.stands(SPY_PUT), (Active, vec![1, 2, 3, 4], Some(4)));
        assert_eq!(desk.own.plan().derived([]).jobs.len(), 5);
    }
}

/// Nobody knows then which options the strategy would trade, so it does not trade the rest either.
#[test]
fn a_strategy_that_hears_a_scanner_that_cannot_be_read_waits_with_it() {
    let mut before = with_a_strategy("both-set-aside");
    let mut desk = Desk::with("both-wait", &rewritten(&before, CALL, "{"));
    let words = "This version was written by another version of the app";
    let of_it = format!(
        "The scanner {} was written by another version of the app",
        desk.one(CALL).name
    );
    let named = [
        (BOTH, "scanner_ids[0]", of_it.as_str()),
        (CALL, "body", words),
    ];
    let named = named.map(|(id, field, problem)| {
        let problems = json!([{"field": field, "problem": problem}]);
        let reason = json!(["CONFIG_VALIDATION_FAILED", {"target": id, "problems": problems}]);
        (id.to_owned(), 2, reason)
    });
    assert_eq!(set_aside(&desk), named);
    let members = json!([[BOTH, 2, true], [CALL, 2, true], [PUT, 2, false]]);
    assert_eq!(desk.members(), members);
    assert_eq!(desk.own.plan().strategies().len(), 0);
    // Both can be archived.
    desk.archive(BOTH).unwrap();
    assert_eq!(desk.left(), ["DefinitionArchived", "PlanActivated"]);
    desk.archive(CALL).unwrap();
    assert_eq!(
        (desk.members(), set_aside(&desk)),
        (json!([[PUT, 2, false]]), vec![])
    );

    // The strategy waits also when the scanner is paused: the owner's word about it stands already.
    before.pause(CALL).unwrap();
    let desk = Desk::with("both-wait-1", &rewritten(&before, CALL, "{"));
    assert_eq!(set_aside(&desk), named[..1]);
    assert_eq!(desk.members(), members);
    assert_eq!(desk.own.plan().strategies().len(), 0);
}

/// Each page of the file stays sound, so only the comparison with the journal can find it.
#[test]
fn t_stu_027_the_engine_corrects_a_state_and_does_not_start_on_another_version() {
    let desk = with_a_strategy("engine");
    let hash = hex(&desk.one(CALL).in_force().unwrap().body_hash());
    let name = desk.one(CALL).name.clone();
    let clock = Arc::clone(&desk.clock);
    let (folder, _) = desk.stopped();
    let dir = folder.dir();
    let start = || {
        // A build that is new here compares every table with the journal, so it is always this one.
        let build = Some("2.1.0 0123abc".to_owned());
        let (clock, store) = (Arc::clone(&clock), Arc::new(MemoryStore::default()));
        Engine::start_as(build, &dir, clock, Box::new(RandomIds), store)
    };
    start().unwrap().shutdown().unwrap();
    // Every place, because a page keeps old bytes that no row uses any more.
    let edit = |from: &str, to: &str| {
        let mut content = fs::read(dir.intellect_db()).unwrap();
        let mut places = 0;
        for at in 0..content.len() - from.len() {
            if content[at..].starts_with(from.as_bytes()) {
                content[at..at + from.len()].copy_from_slice(to.as_bytes());
                places += 1;
            }
        }
        assert!(places > 0);
        fs::write(dir.intellect_db(), content).unwrap();
    };
    // The state stands behind the name, in the table alone. After the first edit no place says
    // ACTIVE, so one that does was written by the start.
    let stored = |state: &str| format!("{name}{state}");
    edit(&stored("ACTIVE"), &stored("PAUSED"));
    start().unwrap().shutdown().unwrap();
    edit(&stored("ACTIVE"), &stored("ACTIVE"));

    // The hash too stands only there.
    edit(&hash, &"0".repeat(hash.len()));
    let error = start().err().unwrap();
    assert!(matches!(error, StartError::Integrity(_)), "{error:?}");
    let text = "the tables of the scanners and strategies are not those of the journal, at \
                spx_oss_call_2m";
    assert!(error.to_string().starts_with(text), "{error}");
}

/// T-STU-020 (M1-106): what is archived stays out of the plan after a restart, a start on the journal
/// alone in another folder, a start after a crash that lost the plan of the archive, and the start of
/// a new build. The rollback and the import stand in `back.rs`.
#[test]
fn t_stu_020_an_archived_strategy_runs_after_no_start() {
    let mut desk = with_a_strategy("t-stu-020");
    desk.archive(BOTH).unwrap();
    let is_out = |desk: &Desk| {
        assert_eq!(desk.stands(BOTH).0, Archived);
        let members = json!([[CALL, 2, false], [PUT, 2, false]]);
        assert_eq!(desk.members(), members);
        assert_eq!(desk.own.plan().strategies().len(), 0);
    };
    is_out(&desk);
    let desk = desk.restarted();
    is_out(&desk);
    let mut records = desk.records();
    is_out(&Desk::with("t-stu-020-replayed", &records));
    let plan = records.pop().unwrap();
    assert!(matches!(plan.event, Event::PlanActivated(_)));
    is_out(&Desk::with("t-stu-020-crashed", &records));

    let clock = Arc::clone(&desk.clock);
    let (folder, _) = desk.stopped();
    let dir = folder.dir();
    let build = Some("2.1.0 0123abc".to_owned());
    let store = Arc::new(MemoryStore::default());
    let engine = Engine::start_as(build, &dir, clock, Box::new(RandomIds), store).unwrap();
    let runs = on_the_definitions(&engine, |own| {
        let state = own.registry().get(BOTH).map(|one| one.state);
        (state, own.plan().strategies().len())
    });
    assert_eq!(runs, (Some(Archived), 0));
    engine.shutdown().unwrap();
}
/// Each time the last record of the journal is missing: that of the plan.
#[test]
fn an_install_can_repair_its_plan_more_than_once() {
    let cut = |desk: &Desk| {
        let mut records = desk.records();
        let plan = records.pop().unwrap();
        assert!(matches!(plan.event, Event::PlanActivated(_)));
        records
    };
    let mut desk = Desk::new("repair");
    desk.made(template(CALL));
    desk.put_in_force(CALL);
    let mut desk = Desk::with("repair-1", &cut(&desk));
    assert_eq!(desk.members(), json!([[CALL, 2, false]]));
    desk.pause(CALL).unwrap();
    let desk = Desk::with("repair-2", &cut(&desk));
    assert_eq!(desk.members(), json!([[CALL, 2, true]]));
    let records = desk.records().into_iter();
    let own = records.filter(|it| it.causation_id.is_none());
    let keys: Vec<_> = own.map(|it| it.idempotency_key).collect();
    assert_eq!(keys.len(), 2);
    assert_ne!(keys[0], keys[1]);
}
