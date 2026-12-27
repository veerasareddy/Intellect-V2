//! Apply, pause, resume and archive, each with the plan that follows (12 §9.5; 08, Scanner or
//! strategy definition).

use super::*;
use intellect_core::enums::DefinitionState::Draft;
use intellect_core::signal_types::{ScannerRef, StrategyRef};
use trading::signal::plan::Job;

/// What is evaluated now, as `spx_oss_call_2m 2` for a scanner and `spx_oss_2m 2 hears …`.
fn jobs(desk: &Desk) -> Vec<String> {
    let jobs = desk.own.plan().derived([]).jobs.into_iter();
    let mut jobs: Vec<_> = jobs
        .map(|job| match job {
            Job::Judge {
                scanner, version, ..
            } => format!("{scanner} {}", version.get()),
            Job::Hear {
                strategy,
                version,
                scanner,
            } => format!("{strategy} {} hears {scanner}", version.get()),
        })
        .collect();
    jobs.sort();
    jobs
}

/// Saves the draft with another cooldown, so that its body is another one.
fn edited(desk: &mut Desk, id: &str, cooldown: i64) {
    desk.change(id, |body| {
        let field = ["cooldown_seconds", "cooldown_minutes"];
        let field = field.into_iter().find(|field| body.get(*field).is_some());
        body[field.unwrap()] = json!(cooldown);
    });
}

/// The command is refused with this, the journal says so, and nothing else happened.
fn unchanged_by(
    desk: &mut Desk,
    command: LifecycleCommand,
    id: &str,
    send: impl FnOnce(&mut Desk) -> Answer,
) -> Value {
    let (registry, count) = (desk.own.registry().clone(), desk.records().len());
    let plan = Arc::clone(desk.own.plan());
    let refused = refusal(send(desk));
    assert_eq!(desk.own.registry(), &registry);
    assert_eq!(desk.own.plan().activated(), plan.activated());
    assert_eq!(desk.own.plan().derived([]), plan.derived([]));
    let records = desk.records();
    assert_eq!(records.len(), count + 1);
    let Event::DefinitionRefused(record) = &records[count].event else {
        panic!("{:?}", records[count].event);
    };
    assert_eq!(
        (record.command, record.id.to_string().as_str()),
        (command, id)
    );
    let of_it = Err::<(), _>(record.reason.clone());
    assert_eq!(refusal(of_it), refused);
    refused
}

#[test]
fn t_fsm_194_t_fsm_195_an_apply_puts_the_previewed_body_in_force_as_the_next_version() {
    let mut desk = Desk::new("apply");
    desk.made(template(CALL));
    assert_eq!(desk.own.plan().activated(), None);
    for (epoch, versions) in [(1, vec![1, 2]), (2, vec![1, 2, 3, 4])] {
        if epoch == 2 {
            edited(&mut desk, CALL, 90);
            // An edit alone runs nothing new.
            assert_eq!(jobs(&desk), [format!("{CALL} 2")]);
        }
        let draft = desk.one(CALL).draft().unwrap().clone();
        desk.apply(CALL).unwrap();
        assert_eq!(desk.left(), ["DefinitionApplied", "PlanActivated"]);
        let last = *versions.last().unwrap();
        assert_eq!(desk.stands(CALL), (Active, versions, Some(last)));
        let applied = desk.one(CALL).applied().unwrap().clone();
        let expected = SavedDefinition {
            version: applied.version,
            derived_from: Some(draft.version),
            ..draft
        };
        assert_eq!(applied, expected);
        let records = desk.records();
        let [.., first, second] = &records[..] else {
            panic!("{records:?}");
        };
        let expected = DefinitionApplied {
            saved: applied,
            config_version: 1,
            plan_epoch: epoch,
        };
        assert_eq!(first.event, Event::DefinitionApplied(expected));
        let plan = desk.own.plan();
        assert_eq!(plan.activated().map(|plan| plan.plan_epoch), Some(epoch));
        let activated = plan.activated().unwrap().clone();
        assert_eq!(second.event, Event::PlanActivated(activated));
        assert_eq!(desk.members(), json!([[CALL, last, false]]));
        assert_eq!(jobs(&desk), [format!("{CALL} {last}")]);
    }
    // No draft waits any more.
    let hash = hex(&desk.one(CALL).applied().unwrap().body_hash());
    let asked = StudioApply {
        id: CALL.to_owned(),
        draft_hash: hash.clone(),
        base_version: Some(4),
    };
    let apply = LifecycleCommand::Apply;
    let refused = unchanged_by(&mut desk, apply, CALL, |desk| desk.sent_apply(asked));
    assert_eq!(refused, no_such("draft", &hash));
}

#[test]
fn t_fsm_365_an_edit_of_a_paused_one_is_applied_and_waits_for_the_resume() {
    let mut desk = with_a_strategy("edit-paused");
    desk.pause(CALL).unwrap();
    edited(&mut desk, CALL, 90);
    // The same checks as for any apply: this very draft was previewed.
    let never = StudioApply {
        id: CALL.to_owned(),
        draft_hash: hex(&desk.one(CALL).draft().unwrap().body_hash()),
        base_version: Some(2),
    };
    let apply = LifecycleCommand::Apply;
    let refused = unchanged_by(&mut desk, apply, CALL, |desk| desk.sent_apply(never));
    assert_eq!(refused, json!(["PREVIEW_REQUIRED", {"id": CALL}]));
    let another = StudioApply {
        draft_hash: "0".repeat(64),
        ..desk.previewed(CALL)
    };
    let refused = unchanged_by(&mut desk, apply, CALL, |desk| desk.sent_apply(another));
    assert_eq!(refused, json!(["PREVIEW_REQUIRED", {"id": CALL}]));
    desk.apply(CALL).unwrap();
    assert_eq!(desk.left(), ["DefinitionApplied", "PlanActivated"]);
    assert_eq!(desk.stands(CALL), (Paused, vec![1, 2, 3, 4], Some(4)));
    let members = json!([[BOTH, 2, false], [CALL, 4, true], [PUT, 2, false]]);
    assert_eq!(desk.members(), members);
    let without = [format!("{BOTH} 2 hears {PUT}"), format!("{PUT} 2")];
    assert_eq!(jobs(&desk), without);
    assert_eq!(jobs(&desk.restarted()), without);
}

#[test]
fn t_fsm_196_t_fsm_197_a_pause_ends_the_evaluation_and_a_resume_begins_it_again() {
    let mut desk = with_a_strategy("pause");
    let all = [
        format!("{BOTH} 2 hears {CALL}"),
        format!("{BOTH} 2 hears {PUT}"),
        format!("{CALL} 2"),
        format!("{PUT} 2"),
    ];
    assert_eq!(jobs(&desk), all);
    desk.pause(CALL).unwrap();
    assert_eq!(desk.left(), ["DefinitionPaused", "PlanActivated"]);
    assert_eq!(desk.stands(CALL), (Paused, vec![1, 2], Some(2)));
    assert_eq!(jobs(&desk), [&all[1][..], &all[3]]);
    desk.pause(BOTH).unwrap();
    assert_eq!(jobs(&desk), [&all[3][..]]);
    // A strategy that listens to a paused scanner can run, and hears it again after its resume.
    desk.resume(BOTH).unwrap();
    assert_eq!(desk.left(), ["DefinitionResumed", "PlanActivated"]);
    assert_eq!(desk.stands(BOTH), (Active, vec![1, 2], Some(2)));
    assert_eq!(jobs(&desk), [&all[1][..], &all[3]]);
    desk.resume(CALL).unwrap();
    assert_eq!(jobs(&desk), all);
    // What runs again is the version in force. A draft beside it can be as wrong as it likes.
    desk.pause(CALL).unwrap();
    edited(&mut desk, CALL, 9);
    desk.resume(CALL).unwrap();
    assert_eq!(jobs(&desk), all);
}

#[test]
fn a_pause_and_a_resume_are_refused_in_any_other_state_and_for_any_other_version() {
    use LifecycleCommand::{Pause, Resume};
    let mut desk = Desk::new("wrong-state");
    desk.made(template(CALL));
    let active = no_such("active scanner or strategy", CALL);
    let paused = no_such("paused scanner or strategy", CALL);
    // A draft.
    let refused = unchanged_by(&mut desk, Pause, CALL, |desk| desk.pause(CALL));
    assert_eq!(refused, active);
    let refused = unchanged_by(&mut desk, Resume, CALL, |desk| desk.resume(CALL));
    assert_eq!(refused, paused);
    desk.put_in_force(CALL);
    let refused = unchanged_by(&mut desk, Resume, CALL, |desk| desk.resume(CALL));
    assert_eq!(refused, paused);
    let stale = |version| StudioSwitch {
        id: CALL.to_owned(),
        version,
    };
    // The page shows version 1, and version 2 is in force.
    let refused = unchanged_by(&mut desk, Pause, CALL, |desk| {
        let command = desk.send(stale(1));
        desk.own.pause(command)
    });
    assert_eq!(refused, no_such("version", "1"));
    desk.pause(CALL).unwrap();
    let refused = unchanged_by(&mut desk, Pause, CALL, |desk| desk.pause(CALL));
    assert_eq!(refused, active);
    let refused = unchanged_by(&mut desk, Resume, CALL, |desk| {
        let command = desk.send(stale(3));
        desk.own.resume(command, Ok(()), Capacity::NoLimit, &[])
    });
    assert_eq!(refused, no_such("version", "3"));
    // "The second sees the state that the first produced" (12 §9.5).
    desk.archive(CALL).unwrap();
    let gone = json!(["DEFINITION_ARCHIVED", {"archived": [
        {"id": CALL, "name": desk.one(CALL).name}
    ]}]);
    let refused = unchanged_by(&mut desk, Pause, CALL, |desk| desk.pause(CALL));
    assert_eq!(refused, gone);
    let refused = unchanged_by(&mut desk, Resume, CALL, |desk| desk.resume(CALL));
    assert_eq!(refused, gone);
    let asked = StudioApply {
        id: CALL.to_owned(),
        draft_hash: String::new(),
        base_version: None,
    };
    let apply = LifecycleCommand::Apply;
    let refused = unchanged_by(&mut desk, apply, CALL, |desk| desk.sent_apply(asked));
    assert_eq!(refused, gone);
    // One that nobody made has no record to stand beside.
    let count = desk.records().len();
    let command = desk.send(StudioSwitch {
        id: "sc_unknown".to_owned(),
        version: 1,
    });
    let refused = refusal(desk.own.pause(command));
    assert_eq!(refused, no_such("scanner or strategy", "sc_unknown"));
    assert_eq!(desk.records().len(), count);
}

/// The resend of a command gets the first answer, and no second plan follows.
#[test]
fn a_command_that_is_sent_again_changes_the_plan_once() {
    let mut desk = with_a_strategy("sent-again");
    let first = desk.pause(CALL).unwrap();
    let sent = desk.sent;
    desk.resume(CALL).unwrap();
    let all = desk.records();
    let again = |desk: &mut Desk| {
        let asked = desk.shown(CALL);
        desk.own.pause(command(sent, asked)).unwrap()
    };
    assert_eq!(again(&mut desk), first);
    let mut desk = desk.restarted();
    assert_eq!(again(&mut desk), first);
    assert_eq!(desk.stands(CALL).0, Active);
    assert_eq!(desk.records(), all);
}

/// REQ-STU-006: only the draft that the last preview replayed can be applied.
#[test]
fn an_apply_needs_the_preview_of_this_very_draft() {
    let mut desk = Desk::new("preview");
    for id in [CALL, PUT] {
        desk.made(template(id));
    }
    let required = |id: &str| json!(["PREVIEW_REQUIRED", {"id": id}]);
    let refused = |desk: &mut Desk, asked: StudioApply| {
        let apply = LifecycleCommand::Apply;
        unchanged_by(desk, apply, CALL, |desk| desk.sent_apply(asked))
    };
    let of_the_draft = |desk: &Desk| StudioApply {
        id: CALL.to_owned(),
        draft_hash: hex(&desk.one(CALL).draft().unwrap().body_hash()),
        base_version: None,
    };
    // None at all, and one of another scanner.
    desk.previewed(PUT);
    let asked = of_the_draft(&desk);
    assert_eq!(refused(&mut desk, asked), required(CALL));
    // The page names another draft than the one that waits.
    let asked = StudioApply {
        draft_hash: hex(&PayloadHash::of(b"another")),
        ..desk.previewed(CALL)
    };
    assert_eq!(refused(&mut desk, asked), required(CALL));
    // It was edited after the preview, and the page names the old one or the new one.
    let old = desk.previewed(CALL);
    edited(&mut desk, CALL, 90);
    assert_eq!(refused(&mut desk, old), required(CALL));
    let asked = of_the_draft(&desk);
    assert_eq!(refused(&mut desk, asked), required(CALL));
    // A restart has seen no preview.
    desk.previewed(CALL);
    let mut desk = desk.restarted();
    let asked = of_the_draft(&desk);
    assert_eq!(refused(&mut desk, asked), required(CALL));
    // The base of the page is asked before, and so is whether the draft can run.
    let asked = StudioApply {
        base_version: Some(1),
        ..of_the_draft(&desk)
    };
    assert_eq!(refused(&mut desk, asked), no_such("version", "1"));
    edited(&mut desk, CALL, 1);
    let asked = of_the_draft(&desk);
    assert_eq!(refused(&mut desk, asked)[0], "CONFIG_VALIDATION_FAILED");
    edited(&mut desk, CALL, 90);
    desk.apply(CALL).unwrap();
}

/// The replay takes a while, and the owner can go on meanwhile. What they do to the draft counts more
/// than the preview that ends after it, also when the body is the one of before.
#[test]
fn a_draft_that_changes_while_its_preview_runs_needs_another_one() {
    let archived_and_restored = |desk: &mut Desk| {
        desk.archive(CALL).unwrap();
        desk.restore(CALL, Ok(())).unwrap();
    };
    let edited_and_back = |desk: &mut Desk| {
        let before = desk.body(CALL);
        edited(desk, CALL, 90);
        desk.change(CALL, |body| *body = json!(before));
    };
    let another_one = |desk: &mut Desk| edited(desk, PUT, 90);
    for (meanwhile, counts) in [
        (&archived_and_restored as &dyn Fn(&mut Desk), false),
        (&edited_and_back, false),
        (&another_one, true),
    ] {
        let mut desk = Desk::new("meanwhile");
        for id in [CALL, PUT] {
            desk.made(template(id));
        }
        let draft = desk.own.to_preview(CALL).unwrap();
        let hash = draft.hash;
        meanwhile(&mut desk);
        assert_eq!(desk.one(CALL).draft().unwrap().body_hash(), hash);
        desk.own.was_previewed(draft);
        let asked = || StudioApply {
            id: CALL.to_owned(),
            draft_hash: hex(&hash),
            base_version: None,
        };
        let answer = desk.sent_apply(asked());
        assert_eq!(answer.is_ok(), counts, "{answer:?}");
        if !counts {
            assert_eq!(refusal(answer)[0], "PREVIEW_REQUIRED");
            let again = desk.own.to_preview(CALL).unwrap();
            desk.own.was_previewed(again);
            desk.sent_apply(asked()).unwrap();
        }
    }
}

/// Only a preview shows the owner what the draft would do (12 §9.5).
#[test]
fn a_check_of_the_draft_is_no_preview() {
    let mut desk = Desk::new("check-no-preview");
    desk.made(template(CALL));
    desk.check(CALL, 1).unwrap();
    let asked = StudioApply {
        id: CALL.to_owned(),
        draft_hash: hex(&desk.one(CALL).draft().unwrap().body_hash()),
        base_version: None,
    };
    let refused = refusal(desk.sent_apply(asked));
    assert_eq!(refused, json!(["PREVIEW_REQUIRED", {"id": CALL}]));
    assert_eq!(desk.stands(CALL).0, Draft);
}

/// 16 §7: in a halt nothing new comes into the plan. A pause and an archive only take from it.
#[test]
fn an_apply_and_a_resume_need_what_the_table_permits() {
    let halted = || {
        let cause = EvidenceValue::Text("ledger_unbalanced_entries".to_owned());
        let evidence = [("halt_reason", cause)];
        Err(Reason::new(ReasonCode::HaltedResumeRequired, evidence))
    };
    let expected = json!(["HALTED_RESUME_REQUIRED", {"halt_reason": "ledger_unbalanced_entries"}]);
    let mut desk = with_a_strategy("not-permitted");
    desk.pause(CALL).unwrap();
    edited(&mut desk, PUT, 90);
    let resume = |desk: &mut Desk| {
        let asked = desk.shown(CALL);
        let command = desk.send(asked);
        desk.own.resume(command, halted(), Capacity::NoLimit, &[])
    };
    let apply = |desk: &mut Desk| {
        let asked = desk.previewed(PUT);
        let command = desk.send(asked);
        desk.own.apply(command, halted(), Capacity::NoLimit, &[])
    };
    let refused = unchanged_by(&mut desk, LifecycleCommand::Resume, CALL, resume);
    assert_eq!(refused, expected);
    let refused = unchanged_by(&mut desk, LifecycleCommand::Apply, PUT, apply);
    assert_eq!(refused, expected);
}

/// T-FSM-208: a scanner that is a draft, or archived, runs in no strategy.
#[test]
fn a_strategy_is_applied_only_with_scanners_that_are_in_force() {
    let mut desk = Desk::new("order");
    for id in [CALL, PUT, BOTH] {
        desk.made(template(id));
    }
    desk.put_in_force(CALL);
    let apply = LifecycleCommand::Apply;
    let refused = unchanged_by(&mut desk, apply, BOTH, |desk| desk.apply(BOTH));
    assert_eq!(refused[1]["problems"][0]["field"], "scanner_ids[1]");
    desk.archive(PUT).unwrap();
    let refused = unchanged_by(&mut desk, apply, BOTH, |desk| desk.apply(BOTH));
    let gone = json!([{"id": PUT, "name": desk.one(PUT).name}]);
    assert_eq!(refused, json!(["DEFINITION_ARCHIVED", {"archived": gone}]));
}

/// The owner looked at the strategy where it trades now. No change of a scanner takes it to SPY, or
/// to the other side, with the version and the hash that they allowed.
#[test]
fn a_scanner_that_a_strategy_hears_keeps_its_instrument_and_its_side() {
    let mut desk = with_a_strategy("stays");
    // This one names no instrument of its own, so it would follow its scanner without a word.
    let other = desk.duplicate(BOTH).unwrap().id.to_string();
    desk.rename(&other, "Follows").unwrap();
    desk.change(&other, |body| body["instrument"] = Value::Null);
    desk.put_in_force(&other);
    let name = desk.one(BOTH).name.clone();
    let refusal_of = |[field, new]: [&str; 2], them: &[(&str, &str)]| {
        let problems = them.iter().map(|(name, id)| {
            let problem = format!(
                "The strategy {name} ({id}) listens to this scanner, so the scanner cannot move to \
                 {new}. Change that strategy first, or make a new scanner for {new}"
            );
            json!({"field": field, "problem": problem})
        });
        let problems = problems.collect::<Value>();
        json!(["CONFIG_VALIDATION_FAILED", {"target": CALL, "problems": problems}])
    };
    let both = [(&*name, BOTH), ("Follows", &*other)];
    let elsewhere = ["instrument", "another instrument"];
    let turned = ["direction", "the other side"];
    let apply = LifecycleCommand::Apply;
    for (what, value) in [(turned, "PUT"), (elsewhere, "SPY")] {
        desk.change(CALL, |body| body[what[0]] = json!(value));
        let expected = refusal_of(what, &both);
        let refused = unchanged_by(&mut desk, apply, CALL, |desk| desk.apply(CALL));
        assert_eq!(refused, expected);
        // The check of the draft says it before the preview.
        let draft = desk.one(CALL).draft().unwrap().version.get();
        assert_eq!(refusal(desk.check(CALL, draft)), expected);
        // Whether the scanner or the strategies are paused changes nothing.
        for paused in [CALL, BOTH, &other] {
            desk.pause(paused).unwrap();
            let refused = unchanged_by(&mut desk, apply, CALL, |desk| desk.apply(CALL));
            assert_eq!(refused, expected);
        }
        for paused in [CALL, BOTH, &other] {
            desk.resume(paused).unwrap();
        }
        desk.discard(CALL).unwrap();
    }
    // Every other change goes through.
    edited(&mut desk, CALL, 90);
    desk.put_in_force(CALL);

    // The owner takes it out of the one, and archives the other. Then it is free.
    desk.change(BOTH, |body| body["scanner_ids"] = json!([PUT]));
    desk.put_in_force(BOTH);
    // What else is wrong with the draft stands before it.
    let to_spy = |cooldown: i64| {
        move |body: &mut Value| {
            body["instrument"] = json!("SPY");
            body["cooldown_seconds"] = json!(cooldown);
        }
    };
    desk.change(CALL, to_spy(9));
    let mut expected = refusal_of(elsewhere, &[("Follows", &other)]);
    let refused = unchanged_by(&mut desk, apply, CALL, |desk| desk.apply(CALL));
    let rest =
        json!({"field": "cooldown_seconds", "problem": "9 is outside the bounds 10 to 3600"});
    let problems = expected[1]["problems"].as_array_mut().unwrap();
    problems.insert(0, rest);
    assert_eq!(refused, expected);
    // One without an instrument moves nowhere, and one with a code of its own comes alone.
    desk.change(CALL, |body| body["instrument"] = Value::Null);
    let refused = unchanged_by(&mut desk, apply, CALL, |desk| desk.apply(CALL));
    let problems = refused[1]["problems"].as_array().unwrap().iter();
    let problems: Vec<_> = problems.map(|it| it["problem"].as_str().unwrap()).collect();
    let nothing = "It has no value yet. Give it one";
    assert_eq!(problems, [nothing, "9 is outside the bounds 10 to 3600"]);
    desk.change(CALL, |body| body["instrument"] = json!("IWM"));
    let refused = unchanged_by(&mut desk, apply, CALL, |desk| desk.apply(CALL));
    assert_eq!(refused[0], "OUT_OF_SCOPE");
    desk.change(CALL, to_spy(90));
    desk.archive(&other).unwrap();
    desk.put_in_force(CALL);
}

/// The version in force is compared as it is stored. This build cannot read it whole, and knows all
/// the same where it looks for trades.
#[test]
fn a_scanner_that_cannot_be_read_is_repaired_on_its_own_instrument_only() {
    let before = with_a_strategy("unread");
    let written = serde_json::to_string(&before.body(CALL)).unwrap();
    let written = written.replace(r#""kind":"SCANNER""#, r#""kind":"SCANNER","urgent":true"#);
    let good = before.body(CALL);
    let mut desk = Desk::with("unread-1", &start::rewritten(&before, CALL, &written));
    let mut on_spy = serde_json::to_value(&good).unwrap();
    on_spy["instrument"] = json!("SPY");
    let on_spy = serde_json::from_value(on_spy).unwrap();
    desk.save(CALL, Some(2), on_spy).unwrap();
    let refused = refusal(desk.apply(CALL));
    assert_eq!(refused[1]["problems"][0]["field"], "instrument");
    desk.save(CALL, Some(2), good).unwrap();
    desk.put_in_force(CALL);
    assert_eq!(desk.own.set_aside(), []);
    assert_eq!(jobs(&desk).len(), 4);
}

/// REQ-STU-014: only what starts to run is asked, with what the open trades need too.
#[test]
fn t_stu_029_an_apply_and_a_resume_are_refused_when_the_provider_cannot_carry_the_plan() {
    let mut desk = with_a_strategy("capacity");
    let spy = "spy_move_put_5m";
    desk.made(template(spy));
    // SPX, its options, and the two of a trade that is open on QQQ.
    let held = ["QQQ:QQQ:20260102:600:C".parse().unwrap()];
    let of = |subscriptions| Capacity::Certified {
        subscriptions,
        of_a_chain: 80,
    };
    let exceeded = json!(["SLOT_CAPACITY_EXCEEDED", {"capacity": 83, "in_use": 83, "added": 1}]);
    let apply = LifecycleCommand::Apply;
    let refused = unchanged_by(&mut desk, apply, spy, |desk| {
        let asked = desk.previewed(spy);
        let command = desk.send(asked);
        desk.own.apply(command, Ok(()), of(83), &held)
    });
    assert_eq!(refused, exceeded);
    let asked = desk.previewed(spy);
    let command = desk.send(asked);
    desk.own.apply(command, Ok(()), of(84), &held).unwrap();

    // A pause is never refused, and an edit of what is paused starts nothing.
    desk.pause(spy).unwrap();
    edited(&mut desk, spy, 90);
    let asked = desk.previewed(spy);
    let command = desk.send(asked);
    desk.own.apply(command, Ok(()), of(1), &held).unwrap();
    let resume = LifecycleCommand::Resume;
    let refused = unchanged_by(&mut desk, resume, spy, |desk| {
        let asked = desk.shown(spy);
        let command = desk.send(asked);
        desk.own.resume(command, Ok(()), of(83), &held)
    });
    assert_eq!(refused, exceeded);
    let asked = desk.shown(spy);
    let command = desk.send(asked);
    desk.own.resume(command, Ok(()), of(84), &held).unwrap();
}

/// The provider carries SPX and its options and nothing more. What is archived needs no room.
#[test]
fn t_stu_029_scenario_66_studio_capacity_refusal() {
    let mut desk = with_a_strategy("capacity-archived");
    let room = Capacity::Certified {
        subscriptions: 82,
        of_a_chain: 80,
    };
    let [spy, second] = ["spy_move_put_5m", "spy_move_call_5m"];
    for id in [spy, second] {
        desk.made(template(id));
    }
    let apply = LifecycleCommand::Apply;
    let applied = |desk: &mut Desk, id: &str| {
        let asked = desk.previewed(id);
        let command = desk.send(asked);
        desk.own.apply(command, Ok(()), room, &[])
    };
    applied(&mut desk, spy).unwrap();
    // The first one keeps SPY, so a second one on it adds nothing.
    applied(&mut desk, second).unwrap();
    desk.change(second, |body| {
        body["condition"]["members"][0]["look_at"] = json!("QQQ");
        body["instrument"] = json!("QQQ");
    });
    let exceeded = json!(["SLOT_CAPACITY_EXCEEDED", {"capacity": 82, "in_use": 82, "added": 1}]);
    let refused = unchanged_by(&mut desk, apply, second, |desk| applied(desk, second));
    assert_eq!(refused, exceeded);
    desk.archive(spy).unwrap();
    applied(&mut desk, second).unwrap();

    // A tree that is deeper than the catalogue allows.
    desk.change(second, |body| {
        let mut tree = body["condition"].take();
        for _ in 0..9 {
            tree = json!({"group": "ALL", "members": [tree]});
        }
        body["condition"] = tree;
    });
    let refused = unchanged_by(&mut desk, apply, second, |desk| applied(desk, second));
    assert_eq!(refused[0], "CONFIG_VALIDATION_FAILED", "{refused}");
    let problem = refused[1]["problems"][0]["problem"].as_str().unwrap();
    assert!(problem.chars().any(|one| one.is_ascii_digit()), "{problem}");
}

/// A strategy is tried out with its scanners as they run, and not as their drafts would.
#[test]
fn t_stu_012_a_preview_takes_the_draft_and_the_versions_in_force_that_it_hears() {
    let mut desk = with_a_strategy("to-preview");
    let members = |found: &ToPreview| {
        let members = found.plan.activated().unwrap().members.iter();
        let mut members: Vec<_> = members
            .map(|it| (it.id.to_string(), it.version.get(), it.paused))
            .collect();
        members.sort();
        members
    };
    let of = |id: &str, version| (id.to_owned(), version, false);
    let taken = |desk: &Desk, id: &str| {
        desk.own
            .to_preview(id)
            .map_err(|it| refusal(Err::<(), _>(it)))
    };
    edited(&mut desk, CALL, 90);
    let found = taken(&desk, BOTH).unwrap();
    assert_eq!(members(&found), [of(BOTH, 2), of(CALL, 2), of(PUT, 2)]);
    assert_eq!(
        (found.plan.scanners().len(), found.plan.strategies().len()),
        (2, 1)
    );
    assert_eq!(found.hash, desk.one(BOTH).applied().unwrap().body_hash());
    assert!(found.notes.is_empty());
    // The draft of the scanner alone, and nothing that hears it.
    let found = taken(&desk, CALL).unwrap();
    assert_eq!(members(&found), [of(CALL, 3)]);
    assert_eq!(
        (found.plan.scanners().len(), found.plan.strategies().len()),
        (1, 0)
    );
    assert_eq!(found.hash, desk.one(CALL).draft().unwrap().body_hash());

    // A paused scanner is replayed all the same, and the owner is told.
    desk.pause(PUT).unwrap();
    desk.change(BOTH, |body| body["cooldown_minutes"] = json!(30));
    let found = taken(&desk, BOTH).unwrap();
    assert_eq!(members(&found), [of(BOTH, 3), of(CALL, 2), of(PUT, 2)]);
    assert_eq!(found.plan.scanners().len(), 2);
    let name = &desk.one(PUT).name;
    let [note] = &found.notes[..] else {
        panic!("{:?}", found.notes);
    };
    assert!(
        note.starts_with(&format!("The scanner \"{name}\" is paused.")),
        "{note}"
    );

    // What an apply would refuse is not tried out.
    desk.change(CALL, |body| body["cooldown_seconds"] = json!(0));
    let refused = taken(&desk, CALL).err().unwrap();
    assert_eq!(refused[0], "CONFIG_VALIDATION_FAILED");
    assert_eq!(refused[1]["problems"][0]["field"], "cooldown_seconds");
    assert_eq!(taken(&desk, "none").err().unwrap()[0], "UNKNOWN_ID");
    desk.archive(BOTH).unwrap();
    assert_eq!(taken(&desk, BOTH).err().unwrap()[0], "DEFINITION_ARCHIVED");
}

/// A strategy waits while this build cannot read a scanner that it hears. The repair of that scanner
/// brings it back, also when the scanner itself stays paused.
#[test]
fn a_repair_that_brings_a_strategy_back_is_refused_when_the_provider_cannot_carry_it() {
    let [call, put] = ["spy_move_call_5m", "spy_move_put_5m"];
    let mut before = with_a_strategy("brings-back");
    for id in [call, put] {
        before.made(template(id));
        before.put_in_force(id);
    }
    // The scanners look at SPY alone, and only the strategy needs its options.
    before.change(BOTH, |body| {
        body["instrument"] = Value::Null;
        body["scanner_ids"] = json!([call, put]);
    });
    before.put_in_force(BOTH);
    for id in [CALL, PUT, call] {
        before.pause(id).unwrap();
    }
    let good = before.body(call);
    let written = serde_json::to_string(&good).unwrap();
    let written = written.replace(r#""kind":"SCANNER""#, r#""kind":"SCANNER","urgent":true"#);
    let mut desk = Desk::with("brings-back-1", &start::rewritten(&before, call, &written));
    assert_eq!(desk.own.plan().strategies().len(), 0);
    desk.save(call, Some(2), good).unwrap();
    let applied = |desk: &mut Desk, subscriptions| {
        let asked = desk.previewed(call);
        let command = desk.send(asked);
        let capacity = Capacity::Certified {
            subscriptions,
            of_a_chain: 80,
        };
        desk.own.apply(command, Ok(()), capacity, &[])
    };
    let apply = LifecycleCommand::Apply;
    let refused = unchanged_by(&mut desk, apply, call, |desk| applied(desk, 80));
    let exceeded = json!(["SLOT_CAPACITY_EXCEEDED", {"capacity": 80, "in_use": 1, "added": 80}]);
    assert_eq!(refused, exceeded);
    applied(&mut desk, 81).unwrap();
    assert_eq!(desk.stands(call).0, Paused);
    assert_eq!(desk.own.plan().strategies().len(), 1);
}

/// The trading core asks this of the plan that it holds (12 §9.5): a proposal that waited while the
/// owner changed something is judged by what they changed it to.
#[test]
fn t_stu_015_a_proposal_that_waited_is_refused_after_an_archive_a_pause_or_an_edit() {
    let mut desk = with_a_strategy("queued");
    desk.made(template("spy_move_put_5m"));
    let version = |desk: &Desk, id: &str| desk.one(id).applied().unwrap().version;
    let of = |desk: &Desk| {
        let strategy = StrategyRef {
            id: BOTH.parse().unwrap(),
            version: version(desk, BOTH),
        };
        let scanner = ScannerRef {
            id: CALL.parse().unwrap(),
            version: version(desk, CALL),
        };
        (strategy, scanner)
    };
    let queued = of(&desk);
    let code = |desk: &Desk, (strategy, scanner): &(StrategyRef, ScannerRef)| {
        let answer = desk.own.plan().allows(strategy, scanner);
        answer.err().map(|reason| reason.code)
    };
    assert_eq!(code(&desk, &queued), None);
    // Another definition changes nothing for this one.
    desk.put_in_force("spy_move_put_5m");
    desk.pause(PUT).unwrap();
    assert_eq!(code(&desk, &queued), None);

    let (scanner, strategy) = (
        Some(ReasonCode::ScannerNotActive),
        Some(ReasonCode::StrategyNotActive),
    );
    desk.pause(CALL).unwrap();
    assert_eq!(code(&desk, &queued), scanner);
    desk.resume(CALL).unwrap();
    assert_eq!(code(&desk, &queued), None);
    edited(&mut desk, CALL, 90);
    assert_eq!(code(&desk, &queued), None);
    desk.apply(CALL).unwrap();
    assert_eq!(code(&desk, &queued), scanner);
    let queued = of(&desk);
    edited(&mut desk, BOTH, 20);
    desk.apply(BOTH).unwrap();
    assert_eq!(code(&desk, &queued), strategy);
    let queued = of(&desk);
    desk.pause(BOTH).unwrap();
    assert_eq!(code(&desk, &queued), strategy);
    desk.archive(BOTH).unwrap();
    assert_eq!(code(&desk, &queued), strategy);
    // The plan that the core held before still says what it said: it is another value.
    desk.archive(CALL).unwrap();
    assert_eq!(code(&desk, &queued), strategy);
    assert_eq!(jobs(&desk), ["spy_move_put_5m 2"]);
}

#[test]
fn t_stu_049_t_fsm_200_an_archive_is_one_step_from_every_state_and_keeps_every_version() {
    let mut desk = with_a_strategy("archive");
    let kept = |desk: &Desk, id: &str| desk.one(id).versions().to_vec();
    edited(&mut desk, BOTH, 20);
    let versions = kept(&desk, BOTH);
    desk.archive(BOTH).unwrap();
    assert_eq!(desk.left(), ["DefinitionArchived", "PlanActivated"]);
    let left = [format!("{CALL} 2"), format!("{PUT} 2")];
    assert_eq!(jobs(&desk), left);
    let members = json!([[CALL, 2, false], [PUT, 2, false]]);
    assert_eq!(desk.members(), members);

    desk.pause(CALL).unwrap();
    desk.archive(CALL).unwrap();
    assert_eq!(desk.left(), ["DefinitionArchived", "PlanActivated"]);
    assert_eq!(desk.members(), json!([[PUT, 2, false]]));
    let draft = desk.made(blank_one(DefinitionKind::Scanner, "Mine"));
    desk.archive(&draft).unwrap();
    assert_eq!(desk.left(), ["DefinitionArchived"]);

    let desk = desk.restarted();
    assert_eq!(kept(&desk, BOTH), versions);
    for (id, count) in [(BOTH, 3), (CALL, 2), (&draft, 1)] {
        let (state, versions, in_force) = desk.stands(id);
        assert_eq!((state, versions.len(), in_force), (Archived, count, None));
    }
    assert_eq!(desk.stands(PUT).0, Active);
    assert_ne!(desk.stands(PUT).0, Draft);
    assert_eq!(jobs(&desk), [format!("{PUT} 2")]);
}
