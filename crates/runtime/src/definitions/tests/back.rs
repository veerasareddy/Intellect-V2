//! What a rollback and an import bring back of the scanners and strategies (12 §9.7, 19 §4).

use super::*;
use crate::config_authority::tests::foreign;
use intellect_core::config::SettingValue;
use intellect_core::enums::DefinitionState::Draft;

const SHARE: &str = "lane.{lane}.per_trade_risk_pct";

/// What the tests look at of a strategy: its id, the version and why it stays out.
fn listed(back: &Back) -> Value {
    assert!(back.refused.is_none(), "{back:?}");
    let strategies = back.strategies.iter().map(|own| {
        let stays_out = own.stays_out.map(|code| code.to_string());
        json!([own.id.to_string(), own.version.get(), stays_out])
    });
    strategies.collect()
}

fn types(back: &Back) -> Vec<String> {
    let events = back.events.iter();
    events
        .map(|event| format!("{:?}", event.event_type()))
        .collect()
}

/// Why nothing comes back. Then no record is asked for either.
fn refused(back: Back) -> Value {
    assert_eq!(back.events, []);
    refusal(back.refused.map_or(Ok(()), Err))
}

fn problem_of(refused: &Value) -> (&Value, &Value) {
    assert_eq!(refused[0], "CONFIG_VALIDATION_FAILED");
    let problem = &refused[1]["problems"][0];
    (&problem["field"], &problem["problem"])
}

impl Desk {
    /// Version `number` of the settings, as the ConfigAuthority stores it: with these records after
    /// it in one item.
    fn version(&mut self, number: u64, back: &Back) {
        self.sent += 1;
        let version = Record {
            idempotency_key: key(self.sent),
            causation_id: Some(command_id(self.sent).into()),
            ..foreign(number, "{}", Vec::new())
        };
        let more = back.events.iter().map(|event| Record {
            event_id: EventId::draw(&mut RandomIds, NOW).unwrap(),
            event: event.clone(),
            ..version.clone()
        });
        let records = [version.clone()].into_iter().chain(more).collect();
        let seqs = self.journal.hand_over(records).unwrap();
        self.journal.wait_durable(seqs.end - 1).unwrap();
        self.own.came_back(NOW, &back.events).unwrap();
    }

    fn of_version(&mut self, version: u64, next: u64) -> Back {
        self.own.of_version(version, next, Capacity::NoLimit, &[])
    }

    fn of_bundle(&mut self, carried: Vec<Carried>, next: u64) -> Back {
        self.own.of_bundle(carried, next, Capacity::NoLimit, &[])
    }

    /// Everything that the records say is the same after a restart.
    fn restarted_as_it_was(self) -> Self {
        let shown = self.own.registry().clone();
        let desk = self.restarted();
        assert_eq!(desk.own.registry(), &shown);
        desk
    }

    fn cooldown(&mut self, id: &str, field: &str, value: i64) {
        self.change(id, |body| body[field] = json!(value));
        self.put_in_force(id);
    }
}

/// All three run at version 1 of the settings. Version 2 is stored, and after it the scanner of the
/// calls and the strategy got a new version each, both 4.
fn at_version_2(test: &str) -> Desk {
    let mut desk = with_a_strategy(test);
    desk.version(1, &Back::default());
    desk.version(2, &Back::default());
    desk.cooldown(CALL, "cooldown_seconds", 91);
    desk.change(BOTH, |body| {
        body["per_trade_risk_pct"] = json!("0.10");
        body["max_concurrent"] = json!(1);
    });
    desk.put_in_force(BOTH);
    desk
}

fn share_of(saved: &SavedDefinition) -> SettingValue {
    let body: Value = serde_json::from_str(&saved.body).unwrap();
    let share = body["per_trade_risk_pct"].as_str();
    share.map_or(SettingValue::Unset, |share| {
        SettingValue::Pct(share.parse().unwrap())
    })
}

/// The body of now, under this id.
fn carried(desk: &Desk, id: &str) -> Carried {
    Carried {
        id: desk.one(id).id.clone(),
        body: desk.body(id),
    }
}

/// A body under an id that this install never had.
fn under(id: &str, like: Carried) -> Carried {
    let id = match like.id {
        DefinitionId::Scanner(_) => DefinitionId::Scanner(id.parse().unwrap()),
        DefinitionId::Strategy(_) => DefinitionId::Strategy(id.parse().unwrap()),
    };
    Carried { id, ..like }
}

#[test]
fn t_fsm_105_t_fsm_106_a_rollback_brings_the_versions_of_then_back_as_new_ones() {
    let mut desk = at_version_2("back");
    let of_then = [CALL, BOTH].map(|id| desk.one(id).versions().to_vec());
    let back = desk.of_version(1, 3);
    assert_eq!(listed(&back), json!([[BOTH, 2, null]]));
    let share = [&of_then[1][3], &of_then[1][1]].map(share_of);
    assert_eq!(back.strategies[0].changes, [(SHARE, share)]);
    // The scanner stands before the strategy that names it.
    let expected = ["DefinitionApplied", "DefinitionApplied", "PlanActivated"];
    assert_eq!(types(&back), expected);
    for (event, id) in back.events.iter().zip([CALL, BOTH]) {
        let Event::DefinitionApplied(applied) = event else {
            panic!("{event:?}");
        };
        assert_eq!(applied.saved.id.to_string(), id);
        assert_eq!(applied.saved.cause, DefinitionCause::Rollback);
        assert_eq!(applied.saved.derived_from.map(|from| from.get()), Some(2));
        assert_eq!((applied.config_version, applied.plan_epoch), (3, 6));
    }
    let Some(Event::PlanActivated(plan)) = back.events.last() else {
        panic!("{back:?}");
    };
    assert_eq!((plan.config_version, plan.plan_epoch), (3, 6));
    // Until its records are durable it is only said.
    assert_eq!(desk.stands(CALL).2, Some(4));

    desk.version(3, &back);
    let members = json!([[BOTH, 5, false], [CALL, 5, false], [PUT, 2, false]]);
    assert_eq!(desk.members(), members);
    for (id, of_then) in [CALL, BOTH].into_iter().zip(&of_then) {
        assert_eq!(desk.stands(id), (Active, vec![1, 2, 3, 4, 5], Some(5)));
        let versions = desk.one(id).versions();
        assert_eq!(versions[4].body, of_then[1].body);
        // No stored version was edited.
        assert_eq!(versions[..4], of_then[..]);
    }
    let records = desk.records().len();
    let mut desk = desk.restarted_as_it_was();
    assert_eq!(desk.records().len(), records);
    // It is there now, so a second rollback brings nothing. That of version 2 is the one before.
    let again = desk.of_version(1, 4);
    assert_eq!((listed(&again), types(&again)), (json!([]), vec![]));
    let forth = desk.of_version(2, 4);
    assert_eq!(listed(&forth), json!([[BOTH, 4, null]]));
    assert_eq!(desk.of_version(3, 4).events, []);

    // An import names the last of the versions with its body.
    let of_then = carried(&desk, BOTH);
    desk.version(4, &forth);
    let back = desk.of_bundle(vec![of_then], 5);
    assert_eq!(listed(&back), json!([[BOTH, 5, null]]));
}

#[test]
fn t_fsm_104_every_setting_of_a_strategy_that_can_raise_a_limit_is_compared() {
    let mut desk = at_version_2("back-lane");
    desk.change(BOTH, |body| {
        body["max_concurrent"] = json!(3);
        body["shield"] = json!("RAPID");
    });
    desk.put_in_force(BOTH);
    let text = |shield: &str| SettingValue::Text(shield.to_owned());
    let (share, back) = (
        share_of(&desk.one(BOTH).versions()[4]),
        desk.of_version(1, 3),
    );
    let expected = [
        (SHARE, [share, SettingValue::Unset]),
        (
            "lane.{lane}.max_concurrent",
            [SettingValue::Int(3), SettingValue::Int(1)],
        ),
        ("lane.{lane}.shield", [text("RAPID"), text("DAY")]),
    ];
    assert_eq!(back.strategies[0].changes, expected);
}

/// A plan is stored only when its members change, so that of a version can be an older one.
#[test]
fn t_fsm_106_a_version_without_a_plan_of_its_own_has_the_one_before_it() {
    let mut desk = with_a_strategy("back-older-plan");
    for number in 1..=3 {
        desk.version(number, &Back::default());
    }
    desk.cooldown(CALL, "cooldown_seconds", 91);
    let expected = ["DefinitionApplied", "PlanActivated"];
    assert_eq!(types(&desk.of_version(2, 4)), expected);
    // The last one before the version after it counts, and not the last one of all.
    assert_eq!(types(&desk.of_version(3, 4)), Vec::<String>::new());
}

#[test]
fn t_fsm_106_a_rollback_starts_nothing_and_stops_nothing() {
    let mut desk = at_version_2("back-paused");
    let copy = desk.duplicate(BOTH).unwrap().id.to_string();
    desk.put_in_force(&copy);
    desk.pause(BOTH).unwrap();
    let back = desk.of_version(1, 3);
    assert_eq!(listed(&back), json!([[BOTH, 2, null]]));
    desk.version(3, &back);
    assert_eq!(desk.stands(BOTH), (Paused, vec![1, 2, 3, 4, 5], Some(5)));
    // This one is younger than version 1, and runs on.
    assert_eq!(desk.stands(&copy).0, Active);
    desk.restarted_as_it_was();
}

/// Scenario 64, first part.
#[test]
fn t_stu_036_t_stu_020_a_rollback_leaves_what_is_archived_out_and_names_the_strategies() {
    let mut desk = at_version_2("back-archived");
    // The strategy hears only the puts now, so the scanner of the calls can go.
    desk.change(BOTH, |body| {
        body["scanner_ids"] = json!([PUT]);
        body["direction"] = json!("PUT");
        body["only_if"]["call"] = Value::Null;
    });
    desk.put_in_force(BOTH);
    desk.archive(CALL).unwrap();
    let before = desk.own.registry().clone();
    let back = desk.of_version(1, 3);
    assert_eq!(listed(&back), json!([[BOTH, 2, "DEFINITION_ARCHIVED"]]));
    assert_eq!(back.strategies[0].changes, []);
    assert_eq!(back.events, []);
    desk.version(3, &back);
    assert_eq!(desk.own.registry(), &before);

    desk.archive(BOTH).unwrap();
    let back = desk.of_version(2, 4);
    assert_eq!(listed(&back), json!([[BOTH, 6, "DEFINITION_ARCHIVED"]]));
    assert_eq!(back.events, []);
    desk.version(4, &back);
    let mut desk = desk.restarted_as_it_was();
    assert_eq!([CALL, BOTH].map(|id| desk.stands(id).0), [Archived; 2]);

    // A Restore makes a draft of it, and a rollback puts no draft in force.
    for id in [CALL, BOTH] {
        desk.restore(id, Ok(())).unwrap();
    }
    let back = desk.of_version(1, 5);
    assert_eq!(listed(&back), json!([[BOTH, 2, null]]));
    assert_eq!(back.strategies[0].changes, []);
    let drafts = ["DefinitionDraftSaved", "DefinitionDraftSaved"];
    assert_eq!(types(&back), drafts);
    desk.version(5, &back);
    assert_eq!([CALL, BOTH].map(|id| desk.stands(id).0), [Draft; 2]);
    desk.restarted_as_it_was();
}

#[test]
fn t_fsm_106_a_draft_that_waits_is_never_pushed_aside() {
    let mut desk = at_version_2("back-draft");
    desk.rename(CALL, "Mine").unwrap();
    desk.change(CALL, |body| body["cooldown_seconds"] = json!(92));
    let waits = |again: &str| {
        format!("Mine has a draft that waits. Apply or discard it first, then {again} again")
    };
    let of_it = refused(desk.of_version(1, 3));
    assert_eq!(of_it[1]["target"], CALL);
    assert_eq!(
        problem_of(&of_it),
        (&json!("draft"), &waits("restore").into())
    );
    let imported = Carried {
        body: body_of(&desk.one(CALL).versions()[1]).unwrap(),
        ..carried(&desk, CALL)
    };
    let of_it = refused(desk.of_bundle(vec![imported], 3));
    assert_eq!(
        problem_of(&of_it),
        (&json!("draft"), &waits("import").into())
    );
    desk.discard(CALL).unwrap();
    assert_eq!(listed(&desk.of_version(1, 3)), json!([[BOTH, 2, null]]));
    // A draft that says what is in force already is no work of the owner.
    desk.change(CALL, |_| ());
    assert!(desk.of_version(1, 3).refused.is_none());
    // A definition that does not come back may have one.
    desk.change(PUT, |body| body["cooldown_seconds"] = json!(92));
    assert!(desk.of_version(1, 3).refused.is_none());
}

/// Nobody would have allowed the strategy where the scanner takes it.
#[test]
fn t_fsm_106_a_scanner_comes_not_back_to_another_side_under_a_strategy() {
    let mut desk = Desk::new("back-moved");
    desk.made(template(CALL));
    desk.put_in_force(CALL);
    desk.version(1, &Back::default());
    desk.version(2, &Back::default());
    desk.change(CALL, |body| body["direction"] = json!("PUT"));
    desk.put_in_force(CALL);
    assert!(desk.of_version(1, 3).refused.is_none());

    desk.made(template(PUT));
    desk.made(template(BOTH));
    desk.change(BOTH, |body| {
        body["scanner_ids"] = json!([CALL]);
        body["direction"] = json!("PUT");
        body["only_if"]["call"] = Value::Null;
    });
    desk.put_in_force(BOTH);
    let of_it = refused(desk.of_version(1, 3));
    let (field, problem) = problem_of(&of_it);
    assert_eq!(field, "direction");
    let problem = problem.as_str().unwrap();
    assert!(problem.contains("listens to this scanner"), "{problem}");
}

/// The strategies count as they stand afterwards: this one hears the scanner no longer then.
#[test]
fn t_fsm_106_a_scanner_goes_back_when_the_strategy_that_hears_it_leaves_it() {
    let mut desk = with_a_strategy("back-left");
    let puts_of = |scanner: &'static str| {
        move |body: &mut Value| {
            body["scanner_ids"] = json!([scanner]);
            body["direction"] = json!("PUT");
            body["only_if"]["call"] = Value::Null;
        }
    };
    desk.change(BOTH, puts_of(PUT));
    desk.put_in_force(BOTH);
    desk.version(1, &Back::default());
    desk.version(2, &Back::default());
    desk.change(CALL, |body| body["direction"] = json!("PUT"));
    desk.put_in_force(CALL);
    desk.change(BOTH, puts_of(CALL));
    desk.put_in_force(BOTH);
    let back = desk.of_version(1, 3);
    assert_eq!(listed(&back), json!([[BOTH, 4, null]]));
    desk.version(3, &back);
    assert_eq!(
        (desk.stands(CALL).2, desk.stands(BOTH).2),
        (Some(5), Some(7))
    );
}

/// REQ-STU-014, asked once and of everything together.
#[test]
fn t_fsm_106_what_the_provider_cannot_carry_comes_not_back() {
    let mut desk = Desk::new("back-capacity");
    desk.made(template("spy_move_put_5m"));
    let id = desk.own.registry().all().next().unwrap().id.to_string();
    desk.put_in_force(&id);
    desk.version(1, &Back::default());
    desk.version(2, &Back::default());
    desk.change(&id, |body| body["instrument"] = json!("QQQ"));
    desk.put_in_force(&id);
    let none = Capacity::Certified {
        subscriptions: 0,
        of_a_chain: 2,
    };
    let of_it = refused(desk.own.of_version(1, 3, none, &[]));
    assert_eq!(of_it[0], "SLOT_CAPACITY_EXCEEDED");
    assert!(desk.of_version(1, 3).refused.is_none());
}

#[test]
fn t_fsm_101_an_import_brings_back_what_ran_here_and_the_rest_as_drafts() {
    let mut desk = at_version_2("import");
    let of_then = body_of(&desk.one(BOTH).versions()[1]).unwrap();
    let mut foreign_body = serde_json::to_value(desk.body(CALL)).unwrap();
    foreign_body["cooldown_seconds"] = json!(93);
    let bundle = vec![
        Carried {
            body: of_then,
            ..carried(&desk, BOTH)
        },
        Carried {
            body: serde_json::from_value(foreign_body).unwrap(),
            ..carried(&desk, CALL)
        },
        carried(&desk, PUT),
        under("st_00000001", carried(&desk, BOTH)),
        under("sc_00000001", carried(&desk, PUT)),
    ];
    let back = desk.of_bundle(bundle.clone(), 3);
    let expected = json!([[BOTH, 2, null], ["st_00000001", 1, null]]);
    assert_eq!(listed(&back), expected);
    assert_eq!(back.strategies[1].changes, []);
    let expected = [
        "DefinitionDraftSaved",
        "DefinitionCreated",
        "DefinitionDraftSaved",
        "DefinitionApplied",
        "DefinitionCreated",
        "DefinitionDraftSaved",
        "PlanActivated",
    ];
    assert_eq!(types(&back), expected);
    desk.version(3, &back);

    // Nothing runs that did not run here before.
    assert_eq!(desk.stands(BOTH), (Active, vec![1, 2, 3, 4, 5], Some(5)));
    assert_eq!(desk.stands(CALL), (Active, vec![1, 2, 3, 4, 5], Some(4)));
    let draft = desk.one(CALL).draft().unwrap();
    assert_eq!(draft.cause, DefinitionCause::Import);
    assert_eq!(draft.derived_from, None);
    assert_eq!(desk.stands(PUT), (Active, vec![1, 2], Some(2)));
    for id in ["st_00000001", "sc_00000001"] {
        assert_eq!(desk.stands(id), (Draft, vec![1], None));
        let one = desk.one(id);
        assert_eq!(
            (one.origin, &one.template),
            (DefinitionOrigin::Import, &None)
        );
    }
    let mut desk = desk.restarted_as_it_was();
    // Without the draft that waits now, the same file again changes nothing.
    let rest = bundle.into_iter();
    let rest = rest.filter(|one| one.id.to_string() != CALL).collect();
    let again = desk.of_bundle(rest, 4);
    assert_eq!((listed(&again), types(&again)), (json!([]), vec![]));
}

/// Scenario 64, second part.
#[test]
fn t_stu_036_t_stu_020_an_import_leaves_what_is_archived_archived() {
    let mut desk = at_version_2("import-archived");
    let bundle = [CALL, PUT, BOTH].map(|id| carried(&desk, id)).to_vec();
    for id in [BOTH, CALL] {
        desk.archive(id).unwrap();
    }
    let mut more = bundle.clone();
    more.push(under("st_00000001", carried(&desk, BOTH)));
    let back = desk.of_bundle(more, 3);
    let out = "DEFINITION_ARCHIVED";
    let expected = json!([[BOTH, 4, out], ["st_00000001", 1, out]]);
    assert_eq!(listed(&back), expected);
    assert_eq!(back.events, []);
    // One that was never applied here is listed as well.
    let mut other = bundle[2].clone();
    let DefinitionBody::Strategy(body) = &mut other.body else {
        panic!("not a strategy");
    };
    body.max_concurrent = Some(3);
    let back = desk.of_bundle(vec![other], 3);
    assert_eq!(listed(&back)[0][2], out);
    assert_eq!(back.events, []);
}

#[test]
fn t_fsm_103_an_import_trusts_no_name_and_no_id() {
    let mut desk = at_version_2("import-wrong");
    let mut nameless = under("st_00000001", carried(&desk, BOTH));
    let DefinitionBody::Strategy(body) = &mut nameless.body else {
        panic!("not a strategy");
    };
    body.name = " ".to_owned();
    let of_it = refused(desk.of_bundle(vec![carried(&desk, PUT), nameless], 3));
    assert!(of_it.to_string().contains("It needs a letter or a digit"));

    // The id of a scanner of this install, on a strategy.
    let swapped = under(CALL, carried(&desk, BOTH));
    let of_it = refused(desk.of_bundle(vec![swapped], 3));
    assert_eq!(of_it[1]["target"], CALL);
    assert_eq!(problem_of(&of_it).0, "id");
}

/// A new name makes no version, so it does not come back, and a body differs not by it.
#[test]
fn t_fsm_106_the_name_of_today_stays() {
    let mut desk = at_version_2("back-renamed");
    let exported = desk.own.carried();
    for id in [CALL, PUT, BOTH] {
        desk.rename(id, &format!("New {id}")).unwrap();
    }
    assert_eq!(desk.of_bundle(exported, 3).events, []);
    let back = desk.of_version(1, 3);
    desk.version(3, &back);
    assert_eq!(desk.one(CALL).name, format!("New {CALL}"));
    let body = body_of(desk.one(CALL).applied().unwrap()).unwrap();
    let DefinitionBody::Scanner(body) = body else {
        panic!("not a scanner");
    };
    assert_eq!(body.name, format!("New {CALL}"));
    assert_eq!(desk.of_version(1, 4).events, []);
}

#[test]
fn t_fsm_101_an_export_holds_what_is_in_force_and_no_draft() {
    let mut desk = at_version_2("export");
    desk.made(template("spy_move_put_5m"));
    desk.pause(BOTH).unwrap();
    let in_force = desk.body(CALL);
    desk.change(CALL, |body| body["cooldown_seconds"] = json!(92));
    let carried = desk.own.carried();
    let ids: Vec<_> = carried.iter().map(|one| one.id.to_string()).collect();
    assert_eq!(ids, [BOTH, CALL, PUT]);
    assert_eq!(carried[1].body, in_force);
    desk.archive(BOTH).unwrap();
    assert_eq!(desk.own.carried().len(), 2);
}

/// The desk after a restart in a build that cannot read this version of the strategy.
fn unread(test: &str, version: u32) -> Desk {
    let mut before = at_version_2(&format!("{test}-1"));
    before.version(3, &Back::default());
    let mut records = before.records();
    let applied = records.iter_mut().filter_map(|it| match &mut it.event {
        Event::DefinitionApplied(applied) => Some(&mut applied.saved),
        _ => None,
    });
    let mut of_it =
        applied.filter(|saved| saved.id.to_string() == BOTH && saved.version.get() == version);
    of_it.next().unwrap().body = "{".to_owned();
    assert!(of_it.next().is_none());
    Desk::with(test, &records)
}

#[test]
fn t_fsm_106_a_version_that_cannot_be_read_comes_not_back() {
    let mut desk = unread("back-unread", 2);
    let of_it = refused(desk.of_version(1, 4));
    let problem = json!("This version was written by another version of the app");
    assert_eq!(problem_of(&of_it), (&json!("body"), &problem));
    assert_eq!(listed(&desk.of_version(2, 4)), json!([]));
}

/// Nobody can say what it risks, so whatever takes its place counts as more.
#[test]
fn t_fsm_106_what_runs_and_cannot_be_read_is_left_alone_or_replaced() {
    let mut desk = unread("runs-unread", 4);
    let same = desk.of_version(2, 4);
    assert_eq!((listed(&same), same.events), (json!([]), vec![]));
    let older = desk.of_version(1, 4);
    assert_eq!(listed(&older), json!([[BOTH, 2, null]]));
    let no_value = SettingValue::Text(String::new());
    let olds: Vec<_> = older.strategies[0].changes.iter().collect();
    assert_eq!(olds.len(), 3);
    assert!(olds.iter().all(|(_, [old, _])| *old == no_value));
    // It would make the whole file unreadable.
    let carried = desk.own.carried();
    let ids: Vec<_> = carried.iter().map(|one| one.id.to_string()).collect();
    assert_eq!(ids, [CALL, PUT]);
}

/// The settings go on when the definitions have stopped, but none of these come back.
#[test]
fn t_fsm_106_nothing_comes_back_once_the_definitions_have_stopped() {
    let mut desk = at_version_2("back-halted");
    desk.own.halt = Some(Fault::Id(IdError::PositionsUsedUp));
    let of_it = refused(desk.of_version(1, 3));
    assert_eq!(of_it[0], "HALTED_RESUME_REQUIRED");
    assert!(desk.of_bundle(Vec::new(), 3).refused.is_none());
}
