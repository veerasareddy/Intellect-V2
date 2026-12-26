use super::*;
use crate::config_authority::{self, ConfigAuthority};
use api::ops::config::{ConfigApply, ConfigSaveDraft, SettingValue};
use intellect_core::enums::DefinitionState::{Active, Draft, Paused};
use intellect_core::id::SeededIds;
use serde_json::to_value;
use std::collections::BTreeSet;

fn is_archived(id: &str, name: &str) -> Value {
    json!(["DEFINITION_ARCHIVED", {"archived": [{"id": id, "name": name}]}])
}

fn no_name(problem: &str) -> Value {
    json!(["INVALID_SHAPE", {"field": "name", "problem": problem}])
}

fn read(saved: &SavedDefinition) -> Value {
    serde_json::from_str(&saved.body).unwrap()
}

#[test]
fn t_fsm_192_a_new_one_is_a_draft_with_an_id_of_its_own() {
    let created = ["DefinitionCreated", "DefinitionDraftSaved"];
    let mut desk = Desk::new("create");
    let mut ids = Vec::new();
    for kind in [DefinitionKind::Scanner, DefinitionKind::Strategy] {
        ids.push(desk.made(blank_one(kind, "  Mine ")));
        assert_eq!(desk.left(), created);
    }
    // The first one that is made from a template has its name.
    for _ in 0..2 {
        ids.push(desk.made(template(CALL)));
        assert_eq!(desk.left(), created);
    }
    ids.push(desk.duplicate(CALL).unwrap().id.to_string());
    assert_eq!(desk.left(), created);

    let shown = ids.iter().map(|id| {
        assert_eq!(desk.stands(id), (Draft, vec![1], None));
        let one = desk.one(id);
        let first = one.current().unwrap();
        assert_eq!(first.author, DefinitionAuthor::Engine);
        assert_eq!((first.catalogue_version, first.derived_from), (1, None));
        // The body says the same name and the same catalogue as the records beside it.
        let body = read(first);
        assert_eq!(body["name"], one.name);
        assert_eq!(body["catalogue_version"], 1);
        let made = (one.origin, one.template.as_deref(), first.cause);
        (&id[..3], one.name.clone(), made)
    });
    let shown: Vec<_> = shown.collect();
    let of_the_owner = (DefinitionOrigin::User, None, DefinitionCause::OwnerEdit);
    let template_made = (
        DefinitionOrigin::Template,
        Some(CALL),
        DefinitionCause::Template,
    );
    let name = desk.own.templates().remove(0).name;
    let expected = [
        ("sc_", "Mine".to_owned(), of_the_owner),
        ("st_", "Mine".to_owned(), of_the_owner),
        ("spx", name.clone(), template_made),
        ("sc_", name.clone(), template_made),
        ("sc_", format!("{name} (copy)"), of_the_owner),
    ];
    assert_eq!(shown, expected);
    assert_eq!(ids[2], CALL);
    assert_eq!(BTreeSet::from_iter(&ids).len(), 5);
    assert_eq!(desk.own.registry().plan(), None);

    let all = desk.records();
    let refused = desk.create(template("spx_sr_zone_call"));
    assert_eq!(refusal(refused), no_such("template", "spx_sr_zone_call"));
    let refused = desk.duplicate("sc_00000000");
    assert_eq!(refusal(refused), no_such(ANY, "sc_00000000"));
    assert_eq!(desk.records(), all);
}

#[test]
fn t_fsm_192_a_strategy_of_a_template_names_the_scanners_that_were_made_last() {
    let mut desk = Desk::new("template");
    let scanners = |desk: &Desk, id: &str| match desk.body(id) {
        DefinitionBody::Strategy(body) => body.scanner_ids,
        DefinitionBody::Scanner(_) => panic!("{id} is a scanner"),
    };
    let [call, put] = ["calls", "puts"]
        .map(|side| format!("\"SPX {side} when the option's price turns up (2 minutes)\""));
    let kind = format!("strategy template before its scanners {call} and {put} are made");
    let ids = format!("{CALL}, {PUT}");
    let all = desk.records();
    assert_eq!(refusal(desk.create(template(BOTH))), no_such(&kind, &ids));
    assert_eq!(desk.records(), all);
    desk.made(template(CALL));
    let kind = format!("strategy template before its scanner {put} is made");
    let no_put = no_such(&kind, PUT);
    assert_eq!(refusal(desk.create(template(BOTH))), no_put);
    desk.made(template(PUT));
    let first = desk.made(template(BOTH));
    assert_eq!(scanners(&desk, &first), [CALL, PUT]);

    let second_put = desk.made(template(PUT));
    let second = desk.made(template(BOTH));
    assert_eq!(scanners(&desk, &second), [CALL, &second_put]);
    // One that is archived counts as not made.
    desk.archive(&second_put).unwrap();
    let third = desk.made(template(BOTH));
    assert_eq!(scanners(&desk, &third), [CALL, PUT]);
    desk.archive(PUT).unwrap();
    assert_eq!(refusal(desk.create(template(BOTH))), no_put);

    // The page shows the one that was made last, whatever became of it.
    let shown = to_value(desk.own.templates()).unwrap();
    let shown = shown.as_array().unwrap().iter().map(|one| {
        let shown = ["template", "kind", "reads", "listens_to", "definition"];
        Value::from(shown.map(|field| one[field].clone()).to_vec())
    });
    let expected = json!([
        [CALL, "SCANNER", ["SPX"], [], CALL],
        [PUT, "SCANNER", ["SPX"], [], second_put],
        ["spy_move_call_5m", "SCANNER", ["SPY"], [], null],
        ["spy_move_put_5m", "SCANNER", ["SPY"], [], null],
        [BOTH, "STRATEGY", ["SPX"], [CALL, PUT], third],
    ]);
    assert_eq!(shown.collect::<Value>(), expected);
}

#[test]
fn t_stu_001_an_id_is_used_once_also_after_an_archive_a_restart_and_a_repeated_command() {
    let mut desk = Desk::new("ids");
    let first = desk.made(template(CALL));
    desk.archive(&first).unwrap();
    let second = desk.made(template(CALL));
    let mut desk = desk.restarted();
    let third = desk.made(template(CALL));
    assert_eq!(BTreeSet::from([&first, &second, &third]).len(), 3);

    // The page sends the third command again after a restart, once with another content. It has
    // started again itself, so the id of the command is a new one, and the key is the same.
    let all = desk.records();
    let created = Done {
        command_id: command_id(3),
        id: desk.one(&second).id.clone(),
    };
    let mut desk = desk.restarted();
    for body in [template(CALL), template(CALL), template(PUT)] {
        let mut again = command(3, body);
        again.command_id = command_id(200);
        assert_eq!(desk.own.create(again), Ok(created.clone()));
    }
    assert_eq!(desk.records(), all);
}

/// 40 bits can come twice in the life of an install. An id that is taken is drawn again.
#[test]
fn t_stu_001_an_id_that_is_taken_is_drawn_again() {
    /// The next draws have the same last 40 bits, and only the later ones have their own.
    struct Repeated {
        ids: SeededIds,
        times: u32,
    }

    impl IdSource for Repeated {
        fn draw(&mut self, at: TsNs) -> Result<Uuid, IdError> {
            let mut bytes = *self.ids.draw(at)?.as_bytes();
            if self.times > 0 {
                self.times -= 1;
                bytes[11..].copy_from_slice(&[7; 5]);
            }
            Ok(Uuid::from_bytes(bytes))
        }

        fn continue_at(&mut self, _: u64) {}
    }

    let mut desk = Desk::new("taken");
    // The first scanner uses two of them, and the second one meets the same bits twice.
    let ids = Repeated {
        ids: SeededIds::new(1),
        times: 4,
    };
    desk.own.ids = Box::new(RunsOut(100, ids));
    let ids = ["One", "Two"].map(|name| desk.made(blank_one(DefinitionKind::Scanner, name)));
    let records = desk.records();
    assert_eq!(records.len(), 4);
    assert_ne!(ids[0], ids[1]);
    assert_eq!(ids, [0, 2].map(|at| new_id(true, &records[at].event_id)));
}

#[test]
fn an_id_shows_the_last_40_bits_of_its_first_record() {
    let id = |end: u64| {
        let bits = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000 + u128::from(end);
        EventId::from_bytes(bits.to_be_bytes()).unwrap()
    };
    // What lies above them does not count.
    assert_eq!(new_id(true, &id(0xab00_0000_0000)), "sc_00000000");
    assert_eq!(new_id(true, &id(0xff_ffff_ffff)), "sc_zzzzzzzz");
    assert_eq!(new_id(false, &id(0x01_2345_6789)), "st_04hmasw9");
}

#[test]
fn t_fsm_193_a_saved_edit_is_the_next_version_and_leaves_the_state_and_the_plan() {
    let mut desk = Desk::new("edit");
    desk.made(template(CALL));
    let name = desk.one(CALL).name.clone();
    let mut body = desk.body(CALL);
    for (stands, base) in [
        ((Draft, vec![1, 2], None), None),
        ((Active, vec![1, 2, 3, 4], Some(3)), Some(3)),
        ((Paused, vec![1, 2, 3, 4, 5], Some(3)), Some(3)),
    ] {
        match stands.0 {
            Active => desk.put_in_force(CALL),
            Paused => drop(desk.pause(CALL).unwrap()),
            _ => {}
        }
        let before = desk.one(CALL).clone();
        let plan = desk.own.registry().plan().cloned();
        // The page has not seen the version that is in force.
        for (other, shown) in [(Some(1), "1"), (Some(9), "9"), (None, "none")] {
            if other != base {
                let refused = desk.save(CALL, other, body.clone());
                assert_eq!(refusal(refused), no_such("version", shown));
            }
        }
        let seconds = 100 + i64::from(stands.1[stands.1.len() - 1]);
        if let DefinitionBody::Scanner(scanner) = &mut body {
            scanner.cooldown_seconds = Some(seconds);
            // What the page sends here has no effect: only a rename changes the name.
            scanner.name = "Another".to_owned();
            scanner.catalogue_version = 77;
        }
        desk.save(CALL, base, body.clone()).unwrap();
        assert_eq!(desk.left(), ["DefinitionDraftSaved"]);
        assert_eq!(desk.stands(CALL), stands);
        assert_eq!(desk.own.registry().plan(), plan.as_ref());

        let one = desk.one(CALL);
        let (new, old) = one.versions().split_last().unwrap();
        assert_eq!(old, before.versions());
        assert_eq!(new.author, DefinitionAuthor::Owner);
        assert_eq!(new.cause, DefinitionCause::OwnerEdit);
        assert_eq!(new.derived_from, before.current().map(|it| it.version));
        assert_eq!(new.catalogue_version, 1);
        assert_eq!(one.draft(), Some(new));
        let new = read(new);
        let shown = ["cooldown_seconds", "name", "catalogue_version"].map(|field| &new[field]);
        assert_eq!(shown, [&json!(seconds), &json!(name), &json!(1)]);
    }

    let presets = &desk.own.rules.presets;
    let strategy = blank(DefinitionKind::Strategy, String::new(), presets);
    let refused = refusal(desk.save(CALL, Some(3), strategy));
    let problem = "A scanner never becomes a strategy, and a strategy never a scanner";
    let expected = json!(["INVALID_SHAPE", {"field": "body.kind", "problem": problem}]);
    assert_eq!(refused, expected);
}

/// A draft may be half done. Only an apply asks whether it is whole.
#[test]
fn t_fsm_193_an_edit_that_is_not_finished_is_kept() {
    let mut desk = Desk::new("half-done");
    let id = desk.made(blank_one(DefinitionKind::Scanner, "Mine"));
    let body = desk.body(&id);
    desk.save(&id, None, body).unwrap();
    let reason = desk.check(&id, 2).unwrap_err();
    assert_eq!(reason.code, ReasonCode::ConfigValidationFailed);
}

#[test]
fn t_stu_009_a_new_name_changes_no_version_no_list_and_no_plan() {
    let mut desk = with_a_strategy("rename");
    let before = desk.own.registry().clone();
    desk.rename(CALL, " Calls in the morning ").unwrap();
    assert_eq!(desk.left(), ["DefinitionRenamed"]);
    assert_eq!(desk.one(CALL).name, "Calls in the morning");
    assert_eq!(desk.own.registry().plan(), before.plan());
    for id in [CALL, PUT, BOTH] {
        let (old, new) = (before.get(id).unwrap(), desk.one(id));
        assert_eq!(new.versions(), old.versions());
        assert_eq!((new.state, new.in_force()), (old.state, old.in_force()));
    }

    // A draft stays one, and the next version has the new name in it.
    let id = desk.made(blank_one(DefinitionKind::Scanner, "Mine"));
    desk.rename(&id, "Yours").unwrap();
    assert_eq!(desk.stands(&id), (Draft, vec![1], None));
    let body = desk.body(&id);
    desk.save(&id, None, body).unwrap();
    assert_eq!(read(desk.one(&id).current().unwrap())["name"], "Yours");
}

/// Two that look alike on every page cannot be told apart, so a name shows something and has an end.
#[test]
fn a_name_has_a_letter_or_a_digit_and_80_characters_at_most() {
    let mut desk = Desk::new("names");
    let id = desk.made(blank_one(DefinitionKind::Scanner, "é"));
    // 80 characters, which are more bytes, beside spaces that do not count.
    let longest = "é".repeat(80);
    desk.rename(&id, &format!("  {longest} ")).unwrap();
    assert_eq!(desk.one(&id).name, longest);
    desk.rename(&id, "5").unwrap();
    let all = desk.records();
    let nothing = no_name("It needs a letter or a digit");
    // The last one is there and shows nothing.
    for name in ["", "  ", "–", "\u{200b}"] {
        assert_eq!(refusal(desk.rename(&id, name)), nothing, "{name:?}");
        let made = desk.create(blank_one(DefinitionKind::Strategy, name));
        assert_eq!(refusal(made), nothing, "{name:?}");
    }
    let longer = format!("{longest}a");
    let refused = refusal(desk.rename(&id, &longer));
    assert_eq!(refused, no_name("It has more than 80 characters"));
    assert_eq!(desk.records(), all);

    // The name of a copy keeps to it too, and says at its end that it is one.
    for (name, copied) in [
        ("a".repeat(73), format!("{} (copy)", "a".repeat(73))),
        ("b".repeat(74), format!("{} (copy)", "b".repeat(73))),
        (
            format!("{} {}", "c".repeat(72), "c".repeat(7)),
            format!("{} (copy)", "c".repeat(72)),
        ),
    ] {
        desk.rename(&id, &name).unwrap();
        let copy = desk.duplicate(&id).unwrap().id.to_string();
        assert_eq!(desk.one(&copy).name, copied);
        assert!(copied.chars().count() <= 80);
    }
}

#[test]
fn t_stu_008_a_strategy_hears_only_the_scanners_that_it_names() {
    let mut desk = with_a_strategy("explicit");
    let before = desk.own.registry().clone();
    let name = desk.one(CALL).name.clone();
    desk.made(template(CALL));
    desk.duplicate(PUT).unwrap();
    desk.made(blank_one(DefinitionKind::Scanner, "SPX"));
    desk.rename(PUT, &name).unwrap();
    assert_eq!(desk.own.registry().get(BOTH), before.get(BOTH));
    assert_eq!(desk.own.registry().plan(), before.plan());
    // Its rows for the tables name the same scanners as its body.
    let targets = &desk.one(BOTH).in_force().unwrap().targets;
    let scanners = targets.iter().filter_map(|target| match target {
        DefinitionTarget::Scanner(id) => Some(id.to_string()),
        _ => None,
    });
    assert_eq!(scanners.collect::<Vec<_>>(), [CALL, PUT]);
}

#[test]
fn a_draft_is_discarded_only_beside_an_applied_version() {
    let mut desk = Desk::new("discard");
    desk.made(template(CALL));
    let one = json!({"id": CALL});
    assert_eq!(refusal(desk.discard(CALL)), json!(["NEVER_APPLIED", one]));
    desk.put_in_force(CALL);
    assert_eq!(refusal(desk.discard(CALL)), json!(["NO_DRAFT", one]));
    let body = desk.body(CALL);
    desk.save(CALL, Some(2), body.clone()).unwrap();
    let plan = desk.own.registry().plan().cloned();
    desk.discard(CALL).unwrap();
    assert_eq!(desk.left(), ["DefinitionDraftDiscarded"]);
    assert_eq!(desk.one(CALL).draft(), None);
    // The number of the draft is used up, and it stays readable.
    assert_eq!(desk.stands(CALL), (Active, vec![1, 2, 3], Some(2)));
    desk.save(CALL, Some(2), body).unwrap();
    assert_eq!(desk.stands(CALL), (Active, vec![1, 2, 3, 4], Some(2)));
    assert_eq!(desk.own.registry().plan(), plan.as_ref());
    let versions = desk.one(CALL).versions();
    assert_eq!(versions[3].derived_from, Some(versions[1].version));

    // After a restore the version that was applied before is still there to go back to. It is not
    // in force: only a new apply runs it.
    desk.archive(CALL).unwrap();
    desk.restore(CALL, Ok(())).unwrap();
    desk.discard(CALL).unwrap();
    assert_eq!(desk.left(), ["DefinitionDraftDiscarded"]);
    let numbers = (1..=5).collect();
    assert_eq!(desk.stands(CALL), (Draft, numbers, None));
    let current = desk.one(CALL).current().map(|saved| saved.version.get());
    assert_eq!(current, Some(2));
}

#[test]
fn t_fsm_201_a_draft_is_archived_and_no_plan_is_made() {
    let mut desk = Desk::new("archive-draft");
    let id = desk.made(blank_one(DefinitionKind::Strategy, "Mine"));
    desk.archive(&id).unwrap();
    assert_eq!(desk.left(), ["DefinitionArchived"]);
    assert_eq!(desk.stands(&id), (Archived, vec![1], None));
    assert_eq!(desk.own.registry().plan(), None);
}

#[test]
fn t_stu_022_what_is_archived_stays_readable_and_takes_no_command_but_restore() {
    let mut desk = Desk::new("archived");
    desk.made(template(CALL));
    desk.put_in_force(CALL);
    let body = desk.body(CALL);
    desk.save(CALL, Some(2), body.clone()).unwrap();
    let before = desk.one(CALL).clone();
    desk.archive(CALL).unwrap();
    assert_eq!(desk.left(), ["DefinitionArchived", "PlanActivated"]);
    assert_eq!(desk.members(), json!([]));

    let gone = is_archived(CALL, &before.name);
    let all = desk.records();
    assert_eq!(refusal(desk.save(CALL, None, body)), gone);
    assert_eq!(refusal(desk.rename(CALL, "Mine")), gone);
    assert_eq!(refusal(desk.discard(CALL)), gone);
    assert_eq!(refusal(desk.duplicate(CALL)), gone);
    assert_eq!(refusal(desk.check(CALL, 3)), gone);
    assert_eq!(desk.records(), all);
    assert_eq!(refusal(desk.archive(CALL)), gone);
    assert_eq!(desk.left(), ["DefinitionRefused"]);

    let desk = desk.restarted();
    assert_eq!(desk.one(CALL).versions(), before.versions());
    assert_eq!(desk.stands(CALL), (Archived, vec![1, 2, 3], None));
}

/// Each entry that is asked for in vain could cost the owner a try.
#[test]
fn the_password_is_asked_for_only_when_it_decides() {
    let mut desk = Desk::new("asks");
    desk.made(template(CALL));
    desk.made(template(PUT));
    desk.archive(CALL).unwrap();
    let archive = desk.sent;
    // This one leaves no record, so only the memory knows its key.
    desk.check(PUT, 1).unwrap();
    let check = desk.sent;
    let asks = |desk: &Desk, n: u32, id: &str| desk.own.asks_for_password(&key(n), id);
    assert!(asks(&desk, 900, CALL));
    assert!(!asks(&desk, 900, PUT));
    assert!(!asks(&desk, 900, "none"));
    assert!(!asks(&desk, archive, CALL));
    assert!(!asks(&desk, check, CALL));

    let mut desk = desk.restarted();
    assert!(asks(&desk, 900, CALL));
    assert!(!asks(&desk, archive, CALL));
    desk.own.stop(Fault::OutOfPlace(OutOfPlace::Plan(1)));
    assert!(!asks(&desk, 900, CALL));
}

#[test]
fn t_fsm_205_a_restore_with_the_password_gives_a_draft_and_never_what_ran() {
    let mut desk = Desk::new("restore");
    desk.made(template(CALL));
    desk.put_in_force(CALL);
    desk.rename(CALL, "Calls").unwrap();
    let operation = EvidenceValue::Text("studio.restore".to_owned());
    let without = Reason::new(ReasonCode::ReauthRequired, [("operation", operation)]);
    // The request comes before the password.
    let not_archived = no_such("archived scanner or strategy", CALL);
    for password in [Ok(()), Err(without.clone())] {
        assert_eq!(refusal(desk.restore(CALL, password)), not_archived);
        assert_eq!(desk.left(), ["DefinitionRefused"]);
    }
    // An edit that was never applied is part of what comes back.
    let mut body = desk.body(CALL);
    if let DefinitionBody::Scanner(scanner) = &mut body {
        scanner.cooldown_seconds = Some(90);
    }
    desk.save(CALL, Some(2), body).unwrap();
    desk.archive(CALL).unwrap();

    let refused = refusal(desk.restore(CALL, Err(without)));
    let expected = json!(["REAUTH_REQUIRED", {"operation": "studio.restore"}]);
    assert_eq!(refused, expected);
    assert_eq!(desk.left(), ["DefinitionRefused"]);
    assert_eq!(desk.stands(CALL), (Archived, vec![1, 2, 3], None));

    let plan = desk.own.registry().plan().cloned();
    desk.restore(CALL, Ok(())).unwrap();
    assert_eq!(desk.left(), ["DefinitionRestored", "DefinitionDraftSaved"]);
    assert_eq!(desk.stands(CALL), (Draft, vec![1, 2, 3, 4], None));
    assert_eq!(desk.own.registry().plan(), plan.as_ref());
    let versions = desk.one(CALL).versions();
    let restored = read(&versions[3]);
    assert_eq!(restored, read(&versions[2]));
    assert_eq!(
        (&restored["name"], &restored["cooldown_seconds"]),
        (&json!("Calls"), &json!(90))
    );
    assert_eq!(versions[3].cause, DefinitionCause::Restore);
    assert_eq!(versions[3].author, DefinitionAuthor::Engine);
    assert_eq!(versions[3].derived_from, Some(versions[2].version));
}

#[test]
fn t_fsm_231_t_stu_050_a_scanner_that_a_strategy_listens_to_is_not_archived() {
    let mut desk = with_a_strategy("referenced");
    // A second strategy names it too, but only in a draft.
    let copy = desk.duplicate(BOTH).unwrap().id.to_string();
    let name = desk.one(BOTH).name.clone();
    let referenced = |state: &str| {
        let strategy = json!({"id": BOTH, "name": name, "state": state, "version": 2});
        let evidence = json!({"scanner": CALL, "strategies": [strategy]});
        json!(["DEFINITION_REFERENCED", evidence])
    };
    assert_eq!(refusal(desk.archive(CALL)), referenced("ACTIVE"));
    assert_eq!(desk.left(), ["DefinitionRefused"]);
    desk.pause(BOTH).unwrap();
    assert_eq!(refusal(desk.archive(CALL)), referenced("PAUSED"));
    assert_eq!(desk.left(), ["DefinitionRefused"]);
    let paused = json!([[BOTH, 2, true], [CALL, 2, false], [PUT, 2, false]]);
    assert_eq!(desk.members(), paused);

    let Event::DefinitionRefused(refused) = desk.records().pop().unwrap().event else {
        panic!("not a refusal");
    };
    assert_eq!(refused.id.to_string(), CALL);
    assert_eq!(refused.command, LifecycleCommand::Archive);
    assert_eq!(refusal(Err::<(), _>(refused.reason)), referenced("PAUSED"));

    // Each one that holds it is named.
    desk.put_in_force(&copy);
    let refused = desk.archive(CALL).unwrap_err();
    let strategies = json!(refused.evidence["strategies"]);
    let named = strategies.as_array().unwrap().iter().map(|one| &one["id"]);
    assert_eq!(named.collect::<Vec<_>>(), [BOTH, &copy]);

    // Once no strategy in force names it, it goes, and no strategy gets a new version.
    desk.archive(BOTH).unwrap();
    desk.archive(&copy).unwrap();
    let versions = |desk: &Desk| [BOTH, &copy].map(|id| desk.one(id).versions().to_vec());
    let before = versions(&desk);
    desk.archive(CALL).unwrap();
    assert_eq!(desk.left(), ["DefinitionArchived", "PlanActivated"]);
    assert_eq!(desk.members(), json!([[PUT, 2, false]]));
    assert_eq!(versions(&desk), before);
}

/// 08: what holds at the moment of the command counts, so a list that is only in the draft of a
/// strategy neither holds a scanner nor lets it go.
#[test]
fn t_fsm_231_the_list_of_the_applied_version_counts_and_not_that_of_the_draft() {
    let mut desk = with_a_strategy("applied-list");
    let body = desk.body_with(BOTH, &[PUT]);
    desk.save(BOTH, Some(2), body).unwrap();
    let refused = desk.archive(CALL).unwrap_err();
    assert_eq!(refused.code, ReasonCode::DefinitionReferenced);
    desk.put_in_force(BOTH);
    let body = desk.body_with(BOTH, &[CALL, PUT]);
    desk.save(BOTH, Some(4), body).unwrap();
    desk.archive(CALL).unwrap();
}

#[test]
fn a_refusal_that_is_asked_for_again_leaves_one_record() {
    let mut desk = with_a_strategy("refused-again");
    let refused = refusal(desk.archive(CALL));
    let all = desk.records();
    let again = desk.sent;
    assert_eq!(refusal(desk.own.archive(command(again, of(CALL)))), refused);
    let mut desk = desk.restarted();
    assert_eq!(refusal(desk.own.archive(command(again, of(CALL)))), refused);
    assert_eq!(desk.records(), all);
    // An id that nobody has is refused without one: the record needs a definition.
    let unknown = refusal(desk.archive("sc_00000000"));
    assert_eq!(unknown, no_such(ANY, "sc_00000000"));
    assert_eq!(desk.records(), all);
}

/// REQ-A-017: the first answer stays the answer of its key, also when the command would go through
/// by now.
#[test]
fn a_command_that_was_refused_is_not_run_when_it_comes_again() {
    let mut desk = Desk::new("refused-first");
    let refused = desk.create(template(BOTH));
    let first = desk.sent;
    desk.made(template(CALL));
    desk.made(template(PUT));
    assert_eq!(desk.own.create(command(first, template(BOTH))), refused);
    desk.made(template(BOTH));
}

#[test]
fn t_stu_030_a_duplicate_copies_what_the_editor_shows_and_nothing_else() {
    let mut desk = Desk::new("duplicate");
    desk.made(template(CALL));
    desk.put_in_force(CALL);
    let mut body = desk.body(CALL);
    if let DefinitionBody::Scanner(scanner) = &mut body {
        scanner.cooldown_seconds = Some(90);
    }
    desk.save(CALL, Some(2), body).unwrap();
    let before = desk.one(CALL).clone();
    let copy = desk.duplicate(CALL).unwrap().id.to_string();
    assert_eq!(*desk.one(CALL), before);
    assert_eq!(desk.stands(&copy), (Draft, vec![1], None));
    let copy = desk.one(&copy);
    assert_eq!(copy.template, None);
    let mut expected = read(before.current().unwrap());
    assert_eq!(expected["cooldown_seconds"], 90);
    expected["name"] = json!(format!("{} (copy)", before.name));
    assert_eq!(read(copy.current().unwrap()), expected);
}

/// The versions with their hashes are the same after a restart and in tables that are made again
/// from the journal alone.
#[test]
fn t_stu_035_a_restart_and_a_replay_give_the_same_versions_with_the_same_hashes() {
    let mut desk = with_a_strategy("replay");
    let body = desk.body(CALL);
    desk.save(CALL, Some(2), body).unwrap();
    desk.discard(CALL).unwrap();
    desk.pause(PUT).unwrap();
    desk.duplicate(PUT).unwrap();
    desk.archive(BOTH).unwrap();
    desk.restore(BOTH, Ok(())).unwrap();
    desk.archive(PUT).unwrap();
    desk.rename(CALL, "Calls").unwrap();
    let before = desk.own.registry().clone();
    let hashes = |registry: &Registry| {
        let all = registry.all().flat_map(|one| one.versions().to_vec());
        all.map(|saved| saved.body_hash()).collect::<Vec<_>>()
    };
    let desk = desk.restarted();
    assert_eq!(desk.own.registry(), &before);
    assert_eq!(hashes(desk.own.registry()), hashes(&before));
    assert_eq!(hashes(&before).len(), 9);

    let new = Folder::new("replayed");
    let rebuilt = storage::rebuild::rebuild(&desk.folder.dir(), &new.0).unwrap();
    let different: Vec<_> = rebuilt.tables.iter().filter(|it| !it.are_equal()).collect();
    assert!(different.is_empty(), "{different:?}");
    let checked = storage::boot::definitions::check(&desk.folder.dir()).unwrap();
    assert_eq!(checked, []);
}

/// Whoever compares two installs, or a replay with the day itself, compares these two.
#[test]
fn a_plan_has_the_hash_of_its_members_in_the_order_of_their_ids() {
    let mut desk = with_a_strategy("plan-hash");
    desk.pause(BOTH).unwrap();
    let hash = |id: &str| hex(&desk.one(id).in_force().unwrap().body_hash());
    let content = format!(
        "{BOTH} 2 true {}\n{CALL} 2 false {}\n{PUT} 2 false {}\n",
        hash(BOTH),
        hash(CALL),
        hash(PUT)
    );
    let plan = desk.own.registry().plan().unwrap();
    assert_eq!(plan.plan_hash, PayloadHash::of(content.as_bytes()));
    assert_eq!((plan.plan_epoch, plan.config_version), (4, 1));
}

/// Both halves of the authority write into one stream. What the other one puts in force counts from
/// the next command on.
#[test]
fn a_changed_setting_counts_at_once_and_the_plan_names_its_version() {
    let mut desk = Desk::new("settings");
    let journal = Arc::clone(&desk.journal);
    let clock = Arc::clone(&desk.clock) as _;
    let settings = ConfigAuthority::start(&desk.folder.dir(), journal, clock, Box::new(RandomIds));
    let mut settings = settings.unwrap();
    desk.own.in_force = settings.in_force();
    for id in [CALL, PUT, BOTH] {
        desk.made(template(id));
    }
    desk.put_in_force(CALL);
    desk.put_in_force(PUT);
    desk.check(BOTH, 1).unwrap();

    let mut sent = 100;
    let mut set = |setting: &str, value: i64| {
        let values = [(setting.to_owned(), SettingValue::Int(value))].into();
        let answer = settings.save_draft(command(sent, ConfigSaveDraft { values }));
        let config_authority::Answer::DraftSaved(draft) = &*answer else {
            panic!("{answer:?}");
        };
        let apply = ConfigApply {
            draft_hash: draft.draft_hash.clone(),
            reauth: None,
        };
        let (apply, back) = (command(sent + 1, apply), Back::default());
        settings.apply(apply, &back, Ok(()), &mut Vec::new);
        sent += 2;
    };
    // This one waits for a restart, and every receipt says so until then.
    set("market.option_bar_sessions", 7);
    let checked = desk.check(BOTH, 1).unwrap();
    let Ready::Strategy(ready) = checked.ready else {
        panic!("not a strategy");
    };
    let receipt = &ready[0].receipt;
    assert_eq!(receipt.config.number, 2);
    assert_eq!(receipt.waiting, ["market.option_bar_sessions"]);
    let named = |desk: &Desk| {
        let plan = desk.own.plan();
        let config_version = plan.activated().unwrap().config_version;
        let receipts = plan.strategies().iter();
        let receipts = receipts.map(|own| own.receipt.config.number);
        (config_version, receipts.collect::<Vec<_>>())
    };
    assert_eq!(named(&desk), (1, vec![]));
    desk.put_in_force(BOTH);
    assert_eq!(named(&desk), (2, vec![2]));
    let records = desk.records();
    let applied = records.iter().filter_map(|record| match &record.event {
        Event::DefinitionApplied(applied) => Some(applied.config_version),
        _ => None,
    });
    assert_eq!(applied.collect::<Vec<_>>(), [1, 1, 2]);

    desk.change(BOTH, |_| ());
    set("studio.max_conditions_per_scanner", 1);
    let refused = desk.check(BOTH, 3).unwrap_err();
    assert_eq!(refused.code, ReasonCode::ConfigValidationFailed);
    // What was applied under the old limit runs on. Its receipts name the new version when the plan
    // was made again, and that is no other plan.
    let (count, derived) = (desk.records().len(), desk.own.plan().derived([]));
    assert_eq!(named(&desk), (2, vec![2]));
    desk.own.settings_changed().unwrap();
    assert_eq!(named(&desk), (2, vec![3]));
    assert_eq!(desk.own.plan().derived([]), derived);
    assert_eq!(desk.records().len(), count);
    // A resume is no check of a draft, so the limit does not count for it either (12 §9.10).
    desk.pause(BOTH).unwrap();
    assert_eq!(named(&desk), (3, vec![]));
    desk.resume(BOTH).unwrap();
    assert_eq!(named(&desk), (3, vec![3]));
    // An apply is one, also of a draft that was good before.
    assert_eq!(refusal(desk.apply(BOTH))[0], "CONFIG_VALIDATION_FAILED");
    assert_eq!(desk.stands(BOTH), (Active, vec![1, 2, 3], Some(2)));
    desk.discard(BOTH).unwrap();
    // A start reads the records of the settings too, and passes them over.
    drop(settings);
    let shown = desk.own.registry().clone();
    assert_eq!(desk.restarted().own.registry(), &shown);
}

#[test]
fn a_draft_is_checked_as_an_apply_would_and_nothing_changes() {
    let mut desk = Desk::new("validate");
    for name in [CALL, PUT, BOTH] {
        let id = desk.made(template(name));
        let all = desk.records();
        let checked = desk.check(&id, 1).unwrap();
        let draft = desk.one(&id).draft().unwrap();
        assert_eq!(checked.draft_version, draft.version);
        assert_eq!(checked.draft_hash, hex(&draft.body_hash()));
        assert_eq!(checked.draft_hash.len(), 64);
        assert_eq!(matches!(checked.ready, Ready::Strategy(_)), name == BOTH);
        let warmup = |id: &str| (id.to_owned(), 22);
        let expected = match name {
            BOTH => [CALL, PUT].map(warmup).into(),
            one => [one].map(warmup).into(),
        };
        assert_eq!(checked.warmup_bars, expected);
        // Nobody has said what a provider carries that is not linked.
        assert_eq!(checked.slot_use, None);
        assert_eq!(refusal(desk.check(&id, 2)), no_such("draft", "2"));
        assert_eq!(desk.records(), all);
        desk.put_in_force(&id);
        // Nothing waits any more.
        assert_eq!(refusal(desk.check(&id, 2)), no_such("draft", "2"));
    }
    assert_eq!(refusal(desk.check("sc_none", 1)), no_such(ANY, "sc_none"));

    // It waits for the chart that needs the most bars, and says that number.
    let spy = desk.made(template("spy_move_put_5m"));
    assert_eq!(desk.check(&spy, 1).unwrap().warmup_bars[&spy], 2);
    desk.change(&spy, |body| {
        let cross = json!({
            "type": "ema_cross", "look_at": "SPY", "time_frame": "2m", "direction": "below",
            "fast": 8, "slow": 21,
        });
        body["condition"]["members"]
            .as_array_mut()
            .unwrap()
            .push(cross);
    });
    assert_eq!(desk.check(&spy, 2).unwrap().warmup_bars[&spy], 22);
}

/// The strategy would run with the versions of its scanners in force, and not with their drafts.
#[test]
fn the_warmup_of_a_strategy_is_that_of_the_scanners_that_would_run() {
    let mut desk = with_a_strategy("warmup-in-force");
    desk.change(BOTH, |body| body["cooldown_minutes"] = json!(30));
    let slower = |body: &mut Value| body["condition"]["members"][0]["slow"] = json!(200);
    desk.change(CALL, slower);
    let warmup = |desk: &mut Desk| {
        let checked = desk.check(BOTH, 3).unwrap();
        [CALL, PUT].map(|id| checked.warmup_bars[id])
    };
    assert_eq!(warmup(&mut desk), [22, 22]);
    assert_eq!(desk.check(CALL, 3).unwrap().warmup_bars[CALL], 201);
    desk.put_in_force(CALL);
    assert_eq!(warmup(&mut desk), [201, 22]);
}

/// REQ-STU-014: the check counts as the apply does, says the same, and keeps nothing free.
#[test]
fn t_stu_014_a_check_says_whether_the_provider_would_carry_the_draft() {
    let mut desk = with_a_strategy("validate-capacity");
    let spy = "spy_move_put_5m";
    desk.made(template(spy));
    let held = ["QQQ:QQQ:20260102:600:C".parse().unwrap()];
    let of = |subscriptions| Capacity::Certified {
        subscriptions,
        of_a_chain: 80,
    };
    let (all, plan) = (desk.records(), Arc::clone(desk.own.plan()));
    let exceeded = json!(["SLOT_CAPACITY_EXCEEDED", {"capacity": 83, "in_use": 83, "added": 1}]);
    assert_eq!(refusal(desk.check_for(spy, 1, of(83), &held)), exceeded);
    let slots = |current, adds, limit| {
        Some(SlotUse {
            current,
            adds,
            limit,
        })
    };
    for _ in 0..2 {
        let checked = desk.check_for(spy, 1, of(84), &held).unwrap();
        assert_eq!(checked.slot_use, slots(83, 1, 84));
    }
    let checked = desk.check_for(spy, 1, of(82), &[]).unwrap();
    assert_eq!(checked.slot_use, slots(81, 1, 82));
    assert_eq!(desk.records(), all);
    assert!(Arc::ptr_eq(desk.own.plan(), &plan));

    // What is paused starts nothing with an edit, so a provider that carries less refuses nothing.
    desk.put_in_force(spy);
    desk.pause(spy).unwrap();
    desk.change(spy, |body| body["cooldown_seconds"] = json!(90));
    let checked = desk.check_for(spy, 3, of(1), &[]).unwrap();
    assert_eq!(checked.slot_use, slots(81, 0, 1));
    // The strategy stops to hear the options, so the draft needs less than what runs.
    desk.change(BOTH, |body| {
        body["instrument"] = json!(null);
        body["scanner_ids"] = json!([CALL]);
    });
    let checked = desk.check_for(BOTH, 3, of(81), &[]).unwrap();
    assert_eq!(checked.slot_use.unwrap().adds, 0);
}

#[test]
fn a_check_that_is_sent_again_has_its_answer_and_tells_nothing_more() {
    let mut desk = Desk::new("validate-again");
    desk.made(template(CALL));
    let ask = || command(50, draft_of(CALL, 1));
    let first = desk.own.validate(ask(), Capacity::NoLimit, &[]);
    assert!(first.is_ok());
    assert!(matches!(
        desk.own.take_outcome(),
        Some((_, Outcome::Checked(_)))
    ));
    assert!(desk.own.take_outcome().is_none());
    desk.change(CALL, |body| body["cooldown_seconds"] = json!(90));
    assert_eq!(desk.own.validate(ask(), Capacity::NoLimit, &[]), first);
    assert!(desk.own.take_outcome().is_none());
    // What nobody took is over with the next command.
    desk.rename(CALL, "Mine").unwrap();
    assert!(desk.own.validate(ask(), Capacity::NoLimit, &[]).is_ok());
    assert!(desk.own.take_outcome().is_none());
    desk.rename(CALL, "Mine too").unwrap();
    let Some((id, Outcome::Renamed)) = desk.own.take_outcome() else {
        panic!("nothing was told");
    };
    assert_eq!(id.to_string(), CALL);
    // One that asks for no other state has its refusal and nothing more.
    desk.rename(CALL, "").unwrap_err();
    assert!(desk.own.take_outcome().is_none());
    // A lifecycle command that was refused tells it, and only the first time.
    let ask = || command(51, of(CALL));
    desk.own.archive(ask()).unwrap();
    assert!(matches!(
        desk.own.take_outcome(),
        Some((_, Outcome::Changed))
    ));
    desk.own.archive(ask()).unwrap();
    assert!(desk.own.take_outcome().is_none());
    let ask = || command(52, of(CALL));
    let refused = desk.own.archive(ask()).unwrap_err();
    let Some((id, Outcome::Refused(told))) = desk.own.take_outcome() else {
        panic!("nothing was told");
    };
    assert_eq!((id.to_string().as_str(), &told), (CALL, &refused));
    assert_eq!(desk.own.archive(ask()), Err(refused));
    assert!(desk.own.take_outcome().is_none());
}

/// The draft that waits now, and no version before it: neither its hash nor what is wrong with it.
#[test]
fn a_later_draft_is_judged_by_what_it_says_itself() {
    let mut desk = Desk::new("later-draft");
    desk.made(template(CALL));
    let first = desk.one(CALL).current().unwrap().body_hash();
    desk.change(CALL, |body| body["cooldown_seconds"] = json!(90));
    let second = desk.one(CALL).current().unwrap().body_hash();
    assert_ne!(first, second);
    let checked = desk.check(CALL, 2).unwrap();
    assert_eq!(checked.draft_hash, hex(&second));
    desk.change(CALL, |body| body["cooldown_seconds"] = json!(9));
    let refused = refusal(desk.check(CALL, 3));
    let problem = json!({
        "field": "cooldown_seconds", "problem": "9 is outside the bounds 10 to 3600"
    });
    assert_eq!(refused[1], json!({"target": CALL, "problems": [problem]}));
}
