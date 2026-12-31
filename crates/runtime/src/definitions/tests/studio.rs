//! What the pages see of the definitions, and what the topic tells of a command (19 §4).

use super::start::rewritten;
use super::*;
use crate::config_authority::ConfigAuthority;
use crate::definitions::check::tests::logged;
use crate::studio::Studio;
use api::types::studio::DefinitionsRequest;
use api::types::text::Word;
use intellect_core::enums::DefinitionState::Draft;
use intellect_core::rule::{ParamType, Primitive};
use serde_json::to_value;

const SPY_PUT: &str = "spy_move_put_5m";
/// `NOW` in New York.
const AT: &str = "2025-12-31T19:00:00-05:00";
const CANNOT: &str = "This version was written by another version of the app";

/// Looks at the definitions of this desk as the core does.
fn seen<A>(desk: Desk, look: impl FnOnce(&mut Studio, &Reader) -> A) -> (Desk, A) {
    let Desk {
        own,
        modes,
        journal,
        clock,
        folder,
        sent,
    } = desk;
    let registry = market::registry::Registry::shipped().unwrap();
    let mut studio = Studio::new(own, Arc::new(registry));
    let found = look(&mut studio, &Reader::open(&folder.dir()).unwrap());
    let desk = Desk {
        own: studio.definitions,
        modes,
        journal,
        clock,
        folder,
        sent,
    };
    (desk, found)
}

fn asked(kind: Option<DefinitionKind>, state: Option<DefinitionState>) -> DefinitionsRequest {
    DefinitionsRequest {
        kind,
        state: state.map(Word),
    }
}

fn rows(desk: Desk) -> (Desk, Value) {
    seen(desk, |studio, reader| {
        let mut list = to_value(studio.list(reader, &asked(None, None)).unwrap()).unwrap();
        list["definitions"].take()
    })
}

fn detail(desk: Desk, id: &str) -> (Desk, Value) {
    seen(desk, |studio, reader| {
        let one = studio.definitions.find(id).unwrap();
        to_value(studio.detail(reader, &one).unwrap()).unwrap()
    })
}

/// The deltas that this command leaves.
fn told<B>(
    mut desk: Desk,
    body: B,
    work: impl FnOnce(&mut Definitions, CommandEnvelope<B>) -> Answer,
) -> (Desk, Answer, Value) {
    let command = desk.send(body);
    let (desk, (answer, changes)) = seen(desk, |studio, reader| {
        studio.watch(reader, |own| work(own, command))
    });
    (desk, answer, to_value(changes).unwrap())
}

#[test]
fn t_api_099_the_list_shows_every_definition_in_every_state() {
    let mut desk = with_a_strategy("rows");
    desk.change(CALL, |body| body["cooldown_seconds"] = json!(90));
    desk.pause(PUT).unwrap();
    let blank = desk.made(blank_one(DefinitionKind::Strategy, "Mine"));
    desk.archive(&blank).unwrap();
    desk.made(template(SPY_PUT));
    desk.put_in_force(SPY_PUT);
    desk.archive(SPY_PUT).unwrap();
    let names = [CALL, PUT, SPY_PUT].map(|id| desk.one(id).name.clone());

    let (desk, all) = rows(desk);
    let scanner = |id: &str, name: &str, state: &str, draft: Value, sentence: &str| {
        json!({
            "id": id, "kind": "SCANNER", "name": name, "state": state, "version": 2,
            "draft_version": draft, "live_approved": null, "open_trades": null,
            "sentence": sentence, "problem": null,
        })
    };
    let mine = json!({
        "id": blank, "kind": "STRATEGY", "name": "Mine", "state": "ARCHIVED", "version": 1,
        "draft_version": null, "live_approved": false, "open_trades": 0,
        "sentence": "Empty draft: nothing to run yet", "problem": null,
    });
    let both = json!({
        "id": BOTH, "kind": "STRATEGY", "name": desk.one(BOTH).name, "state": "ACTIVE",
        "version": 2, "draft_version": null, "live_approved": false, "open_trades": 0,
        "sentence": "listens to 2 scanners · calls and puts · DAY shield · target 25%",
        "problem": null,
    });
    let on_strikes = |side: &str| format!("{side} on SPX · 1 condition · looks at option strikes");
    let null = || Value::Null;
    let call = scanner(CALL, &names[0], "ACTIVE", json!(3), &on_strikes("calls"));
    let put = scanner(PUT, &names[1], "PAUSED", null(), &on_strikes("puts"));
    let spy = "puts on SPY · 1 condition";
    let spy = scanner(SPY_PUT, &names[2], "ARCHIVED", null(), spy);
    let expected = json!([both, call, put, spy, mine]);
    assert_eq!(all, expected);

    // One that comes back starts again as a draft, and its old version is not in force.
    let mut desk = desk;
    desk.restore(SPY_PUT, Ok(())).unwrap();
    let (desk, all) = rows(desk);
    let row = &all[3];
    assert_eq!(
        (&row["state"], &row["version"]),
        (&json!("DRAFT"), &json!(3))
    );
    assert_eq!(row["draft_version"], 3);

    let ids = |desk: Desk, kind, state| {
        seen(desk, |studio, reader| {
            let list = studio.list(reader, &asked(kind, state)).unwrap();
            let ids = list.definitions.into_iter().map(|row| row.id);
            ids.collect::<Vec<_>>()
        })
    };
    let strategies = Some(DefinitionKind::Strategy);
    let (desk, found) = ids(desk, strategies, None);
    assert_eq!(found, [BOTH, &blank]);
    let (desk, found) = ids(desk, None, Some(Draft));
    assert_eq!(found, [SPY_PUT]);
    let (_, found) = ids(desk, strategies, Some(Archived));
    assert_eq!(found, [blank]);
}

#[test]
fn t_api_100_a_definition_is_shown_with_its_applied_versions_and_every_step() {
    let mut desk = Desk::new("detail");
    desk.made(template(CALL));
    desk.put_in_force(CALL);
    let first = desk.body(CALL);
    let after = |desk: &Desk, days: i64| {
        let time = days * 24 * 3_600 * 1_000_000_000;
        desk.clock.set(TsNs(NOW.0 + time), MonoNs(5 + time));
    };
    after(&desk, 1);
    desk.pause(CALL).unwrap();
    desk.resume(CALL).unwrap();
    desk.change(CALL, |body| body["cooldown_seconds"] = json!(90));
    desk.put_in_force(CALL);
    let second = desk.body(CALL);
    desk.change(CALL, |body| body["cooldown_seconds"] = json!(120));
    let waits = desk.body(CALL);
    after(&desk, 2);
    desk.archive(CALL).unwrap();
    desk.restore(CALL, Ok(())).unwrap();

    let (desk, shown) = detail(desk, CALL);
    let next_day = "2026-01-01T19:00:00-05:00";
    let last_day = "2026-01-02T19:00:00-05:00";
    let expected = json!([
        {"version": 4, "cause": "OWNER_EDIT", "applied": next_day, "live_approved": null,
         "body": second, "problem": null},
        {"version": 2, "cause": "TEMPLATE", "applied": AT, "live_approved": null,
         "body": first, "problem": null},
    ]);
    assert_eq!(shown["versions"], expected);
    let steps = [
        (AT, "CREATED"),
        (AT, "APPLIED"),
        (next_day, "PAUSED"),
        (next_day, "RESUMED"),
        (next_day, "APPLIED"),
        (last_day, "ARCHIVED"),
        (last_day, "RESTORED"),
    ];
    let steps = steps.map(|(at, event)| json!({"at": at, "event": event}));
    assert_eq!(shown["history"], json!(steps));
    assert_eq!(shown["body"], to_value(waits).unwrap());
    let (desk, all) = rows(desk);
    for (field, value) in all[0].as_object().unwrap() {
        assert_eq!(&shown[field], value, "{field}");
    }
    // The records say the same after a start.
    assert_eq!(detail(desk.restarted(), CALL).1, shown);
    let strategy = with_a_strategy("detail-strategy");
    let (_, shown) = detail(strategy, BOTH);
    assert_eq!(shown["versions"][0]["live_approved"], false);
}

/// REQ-STU-018: nothing hides what this build cannot read. It has its name, and why.
#[test]
fn what_this_build_cannot_read_is_shown_with_its_name_and_the_reason() {
    let mut before = with_a_strategy("unread-shown-1");
    before.rename(CALL, "My calls").unwrap();
    let good = before.body(CALL);
    let written = serde_json::to_string(&good).unwrap();
    let written = written.replace(r#""kind":"SCANNER""#, r#""kind":"SCANNER","urgent":true"#);
    let desk = Desk::with("unread-shown", &rewritten(&before, CALL, &written));
    let (desk, all) = rows(desk);
    let [both, call, put] = [0, 1, 2].map(|place| &all[place]);
    assert_eq!(
        (&call["name"], &call["state"]),
        (&json!("My calls"), &json!("ACTIVE"))
    );
    let problem = json!({"reason_code": "CONFIG_VALIDATION_FAILED", "message": CANNOT});
    assert_eq!(call["problem"], problem);
    assert_eq!(
        call["sentence"],
        "This version of the app cannot read what it does"
    );
    let message = "The scanner My calls was written by another version of the app";
    assert_eq!(both["problem"]["message"], message);
    assert_eq!(put["problem"], Value::Null);

    let (desk, shown) = detail(desk, CALL);
    assert_eq!(
        (&shown["body"], &shown["problem"]),
        (&Value::Null, &problem)
    );
    let version = &shown["versions"][0];
    assert_eq!(
        (&version["body"], &version["problem"]),
        (&Value::Null, &problem)
    );

    // The state has the code alone. A command that brings the strategy back tells it too.
    let (desk, answer, changes) = told(desk, edit(CALL, Some(2), good), Definitions::save_draft);
    answer.unwrap();
    assert_eq!(changes.as_array().unwrap().len(), 1);
    assert_eq!(changes[0]["reason_code"], "CONFIG_VALIDATION_FAILED");
    let mut desk = desk;
    let asked = desk.previewed(CALL);
    let (_, answer, changes) = told(desk, asked, |own, command| {
        own.apply(command, Ok(()), Capacity::NoLimit, &[])
    });
    answer.unwrap();
    let ids = changes.as_array().unwrap().iter();
    let ids: Vec<_> = ids.map(|it| (&it["id"], &it["reason_code"])).collect();
    let null = &Value::Null;
    assert_eq!(ids, [(&json!(CALL), null), (&json!(BOTH), null)]);
    // An archived one is no longer set aside, and is still not readable.
    let mut desk = Desk::with("unread-2", &rewritten(&before, BOTH, "{"));
    assert_eq!(desk.own.set_aside().len(), 1);
    desk.archive(BOTH).unwrap();
    assert_eq!(desk.own.set_aside().len(), 0);
    let (_, all) = rows(desk);
    assert_eq!(all[0]["problem"], problem);
}

/// Today the row has the same problem for a draft that cannot be read beside what runs as for one
/// that does not run. Only the applied version of the detail tells the two apart.
#[test]
fn a_draft_that_cannot_be_read_stands_beside_what_runs() {
    let mut before = with_a_strategy("draft-unread-1");
    before.change(CALL, |body| body["cooldown_seconds"] = json!(90));
    let mut records = before.records();
    let drafts = records.iter_mut().filter_map(|it| match &mut it.event {
        Event::DefinitionDraftSaved(DefinitionDraftSaved(saved)) => Some(saved),
        _ => None,
    });
    drafts.last().unwrap().body = "{".to_owned();
    let runs = Desk::with("draft-unread", &records);
    assert_eq!(runs.own.set_aside().len(), 0);
    assert_eq!(runs.own.plan().scanners().len(), 2);
    let waits = Desk::with("applied-unread", &rewritten(&before, CALL, "{"));
    assert_eq!(waits.own.set_aside().len(), 2);
    assert_eq!(waits.own.plan().scanners().len(), 1);

    let problem = json!({"reason_code": "CONFIG_VALIDATION_FAILED", "message": CANNOT});
    let [runs, waits] = [runs, waits].map(|desk| detail(desk, CALL).1);
    for shown in [&runs, &waits] {
        let row = ["state", "version", "draft_version", "problem"].map(|field| &shown[field]);
        assert_eq!(row, [&json!("ACTIVE"), &json!(2), &json!(3), &problem]);
    }
    assert_eq!(runs["body"], Value::Null);
    assert_eq!(runs["versions"][0]["problem"], Value::Null);
    assert_eq!(waits["body"]["cooldown_seconds"], 90);
    assert_eq!(waits["versions"][0]["problem"], problem);
}

/// A condition that this build cannot judge is a SKIP for ever (12 §6). It runs all the same, and
/// the page and the log of the start say which one it is.
#[test]
fn what_runs_and_can_give_no_result_says_so() {
    let before = with_a_strategy("silent-1");
    let of = |id: &str| serde_json::to_string(&before.body(id)).unwrap();
    let (call, both) = (of(CALL), of(BOTH));
    let custom = both.replace(r#""preset":"STANDARD""#, r#""preset":"CUSTOM""#);
    // A change of one tree of the body, whose first member is a condition.
    let changed = |id: &str, tree: &str, change: &dyn Fn(&mut Value)| {
        let mut body = to_value(before.body(id)).unwrap();
        change(body.pointer_mut(tree).unwrap());
        body.to_string()
    };
    let one_minute = |tree: &mut Value| tree["members"][0]["time_frame"] = json!("1m");
    let last = |tree: &mut Value, of_it: &dyn Fn(&mut Value)| {
        let mut member = tree["members"][0].clone();
        of_it(&mut member);
        tree["members"].as_array_mut().unwrap().push(member);
    };
    let not_known = |member: &mut Value| member["type"] = json!("no_such");
    let no_group = |member: &mut Value| *member = json!({"group": "ANY", "members": []});
    let gate = |preset: &str, rule: &str| {
        let condition = json!({"type": rule, "look_at": "SPX", "time_frame": "2m",
                               "fast": 8, "slow": 21, "direction": "above"});
        json!({"preset": preset, "condition": {"group": "ALL", "members": [condition]}})
    };
    let of_scanner = "/condition";
    for (id, written, code, words) in [
        // No rule of the strike reads one-minute bars.
        (
            CALL,
            changed(CALL, of_scanner, &one_minute),
            "CONFIG_VALIDATION_FAILED",
            "condition.members[0]",
        ),
        // The first one in written order is told, whichever it is.
        (
            CALL,
            changed(CALL, of_scanner, &|tree| {
                one_minute(tree);
                last(tree, &not_known);
            }),
            "CONFIG_VALIDATION_FAILED",
            "This condition cannot use this time frame",
        ),
        (
            CALL,
            changed(CALL, of_scanner, &|tree| {
                last(tree, &not_known);
                last(tree, &no_group);
            }),
            "RULE_UNSUPPORTED",
            "does not have the condition \"no_such\"",
        ),
        (
            CALL,
            changed(CALL, of_scanner, &|tree| last(tree, &no_group)),
            "CONFIG_VALIDATION_FAILED",
            "This group has no condition in it",
        ),
        (
            BOTH,
            changed(BOTH, "/confirm/condition", &|tree| {
                tree["members"][0]["time_frame"] = json!("1m");
            }),
            "CONFIG_VALIDATION_FAILED",
            "confirm.condition.members[0]",
        ),
        (
            BOTH,
            changed(BOTH, "/only_if/call", &|own| {
                *own = gate("CUSTOM", "no_such")
            }),
            "RULE_UNSUPPORTED",
            "only_if.call.condition.members[0]",
        ),
        (
            BOTH,
            changed(BOTH, "/only_if/put", &|own| {
                *own = gate("CUSTOM", "ema_cross");
                last(&mut own["condition"], &no_group);
            }),
            "CONFIG_VALIDATION_FAILED",
            "only_if.put.condition.members[1]",
        ),
        // A gate that is off is not asked, whatever stands in it.
        (
            BOTH,
            changed(BOTH, "/only_if/call", &|own| *own = gate("OFF", "no_such")),
            "",
            "",
        ),
        (
            CALL,
            call.replace("ema_cross", "no_such"),
            "RULE_UNSUPPORTED",
            "does not have the condition \"no_such\"",
        ),
        (
            CALL,
            call.replace(r#""fast":8"#, r#""fast":90000"#),
            "RULE_PARAMETER_INVALID",
            "cannot use the value 90000 for \"fast\"",
        ),
        (
            BOTH,
            custom.replace("moxy_accel", "no_such"),
            "RULE_UNSUPPORTED",
            "does not have the condition \"no_such\"",
        ),
        // It is no longer that preset, and each of its conditions has a result.
        (BOTH, both.replace(r#""slow":50"#, r#""slow":60"#), "", ""),
    ] {
        assert!(written != call && written != both, "{id} {code}");
        let records = rewritten(&before, id, &written);
        let mut desk = None;
        let log = logged(|| desk = Some(Desk::with("silent", &records)));
        let desk = desk.unwrap();
        assert_eq!(desk.own.set_aside().len(), 0);
        let plan = desk.own.plan();
        assert_eq!((plan.scanners().len(), plan.strategies().len()), (2, 1));

        let (desk, all) = rows(desk);
        let silent = log.matches("never gives a result").count();
        if code.is_empty() {
            assert_eq!((silent, &all[0]["problem"]), (0, &Value::Null));
            continue;
        }
        let line = format!("{id} runs, and a condition of it never gives a result: {code}");
        assert!(silent == 1 && log.contains(&line), "{log}");
        for row in all.as_array().unwrap() {
            let problem = &row["problem"];
            if row["id"] == id {
                assert_eq!(problem["reason_code"], code);
                let message = problem["message"].as_str().unwrap();
                // The place of it stands in the log alone.
                let is_place = words.contains(".members[");
                let said = if is_place { &log } else { message };
                assert!(said.contains(words), "{said}");
            } else {
                assert_eq!(problem, &Value::Null);
            }
        }
        let name = StudioRename {
            id: id.to_owned(),
            name: "Mine".to_owned(),
        };
        let (mut desk, answer, changes) = told(desk, name, Definitions::rename);
        answer.unwrap();
        assert_eq!(changes[0]["reason_code"], code);
        // What is paused gives no result anyway, and a resume is refused with the same code.
        desk.pause(id).unwrap();
        let (mut desk, shown) = detail(desk, id);
        assert_eq!(shown["problem"], Value::Null);
        assert_eq!(refusal(desk.resume(id))[0], code);
    }
}

#[test]
fn t_stu_025_an_archive_names_what_it_would_affect() {
    let mut desk = with_a_strategy("impact");
    // A second one names the scanner in a draft alone.
    desk.duplicate(BOTH).unwrap();
    let folder = Folder::new("impact-trades");
    let trades = "CREATE TABLE decisions (strategy_id, scanner_id);
        CREATE TABLE trades (trade_id, strategy_id, scanner_id, opened_ts, closed_ts);
        CREATE TABLE orders (order_id, trade_id, state);
        INSERT INTO decisions VALUES ('spx_oss_2m', 'spx_oss_call_2m'), ('x', 'spx_oss_call_2m'),
          ('y', 'spx_oss_call_2m'), ('z', 'spx_oss_call_2m');
        INSERT INTO trades VALUES (1, 'spx_oss_2m', 'spx_oss_call_2m', 1, NULL),
          (2, 'x', 'spx_oss_call_2m', 1, 2), (3, 'x', 'spx_oss_call_2m', NULL, NULL);
        INSERT INTO orders VALUES (1, 1, 'ACKED'), (2, 3, 'ACKED');";
    storage::sql_for_tests::build(&folder.dir(), trades).unwrap();
    let trades = Reader::open(&folder.dir()).unwrap();
    let impact = |desk: Desk, id: &str| {
        seen(desk, |studio, _| {
            let one = studio.definitions.find(id).unwrap();
            to_value(studio.impact(&trades, &one).unwrap()).unwrap()
        })
    };
    let (mut desk, shown) = impact(desk, CALL);
    let name = desk.one(BOTH).name.clone();
    let strategy = |state: &str, version: u32| json!([{"id": BOTH, "name": name, "state": state, "in_force_version": version}]);
    let expected = json!({
        "id": CALL, "kind": "SCANNER", "state": "ACTIVE", "version": 2,
        "referenced_by": strategy("ACTIVE", 2), "alert_routes": [],
        "open": {"open_trades": 1, "working_orders": 2},
        "history_kept": {"decisions": 4, "trades": 3, "versions": 2},
    });
    assert_eq!(shown, expected);
    // It is asked anew each time: the strategy is another version, and paused.
    desk.change(BOTH, |body| body["cooldown_minutes"] = json!(20));
    desk.put_in_force(BOTH);
    desk.pause(BOTH).unwrap();
    let (desk, shown) = impact(desk, CALL);
    assert_eq!(shown["referenced_by"], strategy("PAUSED", 4));
    let (mut desk, shown) = impact(desk, BOTH);
    assert_eq!(shown["referenced_by"], json!([]));
    assert_eq!(
        shown["open"],
        json!({"open_trades": 1, "working_orders": 1})
    );
    let kept = json!({"decisions": 1, "trades": 1, "versions": 4});
    assert_eq!(shown["history_kept"], kept);
    let row = seen(desk, |studio, _| studio.list(&trades, &asked(None, None)));
    desk = row.0;
    assert_eq!(row.1.unwrap().definitions[0].open_trades, Some(1));

    // What cannot be read is no count.
    let broken = Folder::new("impact-broken");
    storage::sql_for_tests::build(&broken.dir(), "CREATE TABLE a (b)").unwrap();
    let broken = Reader::open(&broken.dir()).unwrap();
    let (desk, found) = seen(desk, |studio, _| {
        let one = studio.definitions.find(BOTH).unwrap();
        let list = studio.list(&broken, &asked(None, None)).is_err();
        [
            list,
            studio.impact(&broken, &one).is_err(),
            studio.detail(&broken, &one).is_err(),
        ]
    });
    assert_eq!(found, [true; 3]);
    // A delta is told all the same.
    let mut desk = desk;
    let command = desk.send(of(BOTH));
    let (_, (answer, changes)) = seen(desk, |studio, _| {
        studio.watch(&broken, |own| own.archive(command))
    });
    answer.unwrap();
    let change = to_value(&changes[0]).unwrap();
    assert_eq!(
        (&change["state"], &change["open_trades"]),
        (&json!("ARCHIVED"), &Value::Null)
    );
}

#[test]
fn t_stu_026_an_archive_is_judged_on_what_holds_when_it_comes() {
    let mut desk = Desk::new("judged-later");
    for id in [CALL, PUT, BOTH] {
        desk.made(template(id));
    }
    desk.put_in_force(CALL);
    desk.put_in_force(PUT);
    let impact = |desk: Desk| {
        seen(desk, |studio, reader| {
            let one = studio.definitions.find(CALL).unwrap();
            studio.impact(reader, &one).unwrap().referenced_by.len()
        })
    };
    let (mut desk, shown) = impact(desk);
    assert_eq!(shown, 0);
    // The strategy starts to use it while the page is open.
    desk.put_in_force(BOTH);
    let refused = refusal(desk.archive(CALL));
    assert_eq!(refused[0], "DEFINITION_REFERENCED");
    assert_eq!(refused[1]["strategies"][0]["id"], BOTH);
    assert_eq!(desk.stands(CALL).0, Active);
    assert_eq!(impact(desk).1, 1);
}

#[test]
fn t_api_160_the_topic_tells_what_became_of_each_command() {
    let desk = Desk::new("told");
    let change = |id: &str, name: &str, version: u32, more: Value| {
        let mut all = json!({"id": id, "kind": "SCANNER", "name": name, "version": version});
        for (field, value) in more.as_object().unwrap() {
            all[field] = value.clone();
        }
        json!([all])
    };
    let stands = |state: &str, draft: Value| {
        json!({"state": state, "draft_version": draft, "live_approved": null, "open_trades": null,
               "reason_code": null})
    };
    let (desk, answer, changes) = told(desk, template(CALL), Definitions::create);
    answer.unwrap();
    let name = desk.one(CALL).name.clone();
    assert_eq!(changes, change(CALL, &name, 1, stands("DRAFT", json!(1))));
    let body = desk.body(CALL);
    let (desk, answer, changes) = told(
        desk,
        edit(CALL, None, body.clone()),
        Definitions::save_draft,
    );
    answer.unwrap();
    assert_eq!(changes, change(CALL, &name, 2, stands("DRAFT", json!(2))));

    let check = |own: &mut Definitions, command| {
        let of_a_chain = 80;
        let capacity = Capacity::Certified {
            subscriptions: 81,
            of_a_chain,
        };
        own.validate(command, capacity, &[])
    };
    let (mut desk, answer, changes) = told(desk, draft_of(CALL, 2), check);
    answer.unwrap();
    let hash = hex(&desk.one(CALL).draft().unwrap().body_hash());
    let expected = json!({
        "state": "VALIDATED", "draft_version": 2, "warmup_bars": {CALL: 22},
        "slot_use": {"current": 0, "adds": 81, "limit": 81}, "draft_hash": hash,
    });
    assert_eq!(changes, change(CALL, &name, 2, expected));
    // The same command again tells nothing.
    desk.sent -= 1;
    let (desk, answer, changes) = told(desk, draft_of(CALL, 2), check);
    answer.unwrap();
    assert_eq!(changes, json!([]));

    let small = |own: &mut Definitions, command| {
        let of_a_chain = 80;
        let capacity = Capacity::Certified {
            subscriptions: 80,
            of_a_chain,
        };
        own.validate(command, capacity, &[])
    };
    let (mut desk, answer, changes) = told(desk, draft_of(CALL, 2), small);
    answer.unwrap();
    let evidence = json!({"capacity": 80, "in_use": 0, "added": 81});
    let expected = json!({
        "state": "REJECTED", "reason_code": "SLOT_CAPACITY_EXCEEDED", "evidence": evidence,
    });
    assert_eq!(changes, change(CALL, &name, 2, expected));

    desk.put_in_force(CALL);
    let shown = desk.shown(CALL);
    let (desk, answer, changes) = told(desk, shown, Definitions::pause);
    answer.unwrap();
    assert_eq!(
        changes,
        change(CALL, &name, 3, stands("PAUSED", Value::Null))
    );
    let shown = desk.shown(CALL);
    let (desk, answer, changes) = told(desk, shown, Definitions::pause);
    let refused = answer.unwrap_err();
    let expected = json!({
        "state": "REJECTED", "reason_code": "UNKNOWN_ID", "evidence": refused.evidence,
    });
    assert_eq!(changes, change(CALL, &name, 3, expected));
    let shown = desk.shown(CALL);
    let (desk, answer, changes) = told(desk, shown, |own, command| {
        own.resume(command, Ok(()), Capacity::NoLimit, &[])
    });
    answer.unwrap();
    assert_eq!(
        changes,
        change(CALL, &name, 3, stands("ACTIVE", Value::Null))
    );

    let (desk, answer, _) = told(desk, edit(CALL, Some(3), body), Definitions::save_draft);
    answer.unwrap();
    let new_name = StudioRename {
        id: CALL.to_owned(),
        name: "Mine".to_owned(),
    };
    let (desk, answer, changes) = told(desk, new_name, Definitions::rename);
    answer.unwrap();
    assert_eq!(
        changes,
        change(CALL, "Mine", 3, stands("RENAMED", json!(4)))
    );
    let (desk, answer, changes) = told(desk, of(CALL), Definitions::discard_draft);
    answer.unwrap();
    assert_eq!(
        changes,
        change(CALL, "Mine", 3, stands("ACTIVE", Value::Null))
    );
    // One that asked for no other state has its refusal in the answer alone.
    let (desk, answer, changes) = told(desk, of(CALL), Definitions::discard_draft);
    answer.unwrap_err();
    assert_eq!(changes, json!([]));
    let (desk, answer, changes) = told(desk, of(CALL), Definitions::duplicate);
    let copy = answer.unwrap().id.to_string();
    let of_the_copy = stands("DRAFT", json!(1));
    assert_eq!(changes, change(&copy, "Mine (copy)", 1, of_the_copy));

    let (desk, answer, changes) = told(desk, of(CALL), Definitions::archive);
    answer.unwrap();
    assert_eq!(
        changes,
        change(CALL, "Mine", 3, stands("ARCHIVED", Value::Null))
    );
    let restore = || StudioRestore {
        id: CALL.to_owned(),
        reauth: None,
    };
    let (_, answer, changes) = told(desk, restore(), |own, command| own.restore(command, Ok(())));
    answer.unwrap();
    assert_eq!(changes, change(CALL, "Mine", 5, stands("DRAFT", json!(5))));
}

#[test]
fn t_api_098_the_catalogue_is_the_shipped_one_with_its_presets() {
    let desk = Desk::new("catalogue");
    let catalogue = Catalogue::shipped().unwrap();
    let presets = Presets::shipped(&catalogue).unwrap();
    let shown = desk.own.catalogue();
    assert_eq!(shown.version, catalogue.version().get());
    assert_eq!(shown.rules, catalogue.rules());
    let own = &shown.presets;
    let pairs = [
        (&own.only_if.call, &presets.only_if.call),
        (&own.only_if.put, &presets.only_if.put),
        (&own.confirm, &presets.confirm),
    ];
    for (own, shipped) in pairs {
        assert_eq!(own.standard, as_sent(&shipped.standard));
        assert_eq!(own.strict, as_sent(&shipped.strict));
        assert_ne!(own.standard, own.strict);
    }
}

/// What the page writes for a condition: the sentence of its rule with the gaps filled (12 §9.2).
fn read_out(rules: &[Primitive], condition: &Value) -> String {
    let rule = rules.iter().find(|it| condition["type"] == *it.rule_type);
    let rule = rule.unwrap();
    rule.params.iter().fold(rule.sentence.clone(), |text, own| {
        let value = match &condition[&own.name] {
            Value::String(value) => value.clone(),
            value => value.to_string(),
        };
        let shown = match &own.value_type {
            ParamType::Choice { options, .. } => {
                let chosen = options.iter().find(|option| option.key == value);
                chosen.unwrap().text.clone()
            }
            _ => value,
        };
        text.replace(&format!("{{{}}}", own.name), &shown)
    })
}

/// A change of the catalogue raises its number. What was stored under the one before runs on as it
/// is: no new version, no other hash and no refusal, also when an export brings it (12 §9.1, §9.7).
#[test]
fn what_was_stored_under_the_catalogue_before_runs_on_as_it_is() {
    let mut now = with_a_strategy("catalogue-now");
    let trend = json!({"type": "adx_threshold", "look_at": "OPTION_STRIKE", "time_frame": "5m",
        "length": 14, "min": "20", "di": "any"});
    now.change(CALL, |body| {
        let members = body["condition"]["members"].as_array_mut();
        members.unwrap().push(trend);
    });
    now.put_in_force(CALL);
    let mut stored = now.records();
    let mut hashes = Vec::new();
    for record in &mut stored {
        let saved = match &mut record.event {
            Event::DefinitionDraftSaved(DefinitionDraftSaved(saved)) => saved,
            Event::DefinitionApplied(applied) => &mut applied.saved,
            _ => continue,
        };
        let body = &mut saved.body;
        let older = body.replace(r#""catalogue_version":2"#, r#""catalogue_version":1"#);
        assert_ne!(*body, older);
        (*body, saved.catalogue_version) = (older, 1);
        hashes.push(saved.body_hash());
    }
    let mut desk = Desk::with("catalogue-before", &stored);
    // The start writes nothing and sets nothing aside.
    assert_eq!(desk.records(), stored);
    assert_eq!(desk.own.set_aside(), []);
    let mut found = Vec::new();
    for (id, versions) in [
        (CALL, vec![1, 2, 3, 4]),
        (PUT, vec![1, 2]),
        (BOTH, vec![1, 2]),
    ] {
        let newest = versions.last().copied();
        assert_eq!(desk.stands(id), (Active, versions, newest));
        let versions = desk.one(id).versions().iter();
        found.extend(versions.map(|saved| (saved.catalogue_version, saved.body_hash())));
    }
    assert_eq!(found.len(), hashes.len());
    assert!(
        found
            .iter()
            .all(|(number, hash)| *number == 1 && hashes.contains(hash))
    );
    let jobs = |desk: &Desk| desk.own.plan().derived([]).jobs;
    assert_eq!((jobs(&desk), jobs(&desk).len()), (jobs(&now), 4));

    let catalogue = desk.own.catalogue();
    let body = serde_json::to_value(desk.body(CALL)).unwrap();
    let shown = read_out(&catalogue.rules, &body["condition"]["members"][1]);
    assert_eq!(catalogue.version, 2);
    assert_eq!(shown, "ADX 14 is at least 20, with either direction");

    // An export of then: here, where the same runs under the new number, and where nothing is.
    let carried = desk.own.carried();
    let bodies = carried.iter().map(|one| to_value(&one.body).unwrap());
    let numbers: Vec<_> = bodies
        .map(|body| body["catalogue_version"].clone())
        .collect();
    assert_eq!(numbers, [1, 1, 1]);
    for desk in [&mut desk, &mut now] {
        let back = desk
            .own
            .of_bundle(carried.clone(), 2, Capacity::NoLimit, &[]);
        assert_eq!((back.refused, back.events), (None, vec![]));
    }
    let mut new = Desk::new("catalogue-new");
    let back = new.own.of_bundle(carried, 2, Capacity::NoLimit, &[]);
    assert_eq!((back.refused, back.events.len()), (None, 6));
    // A pause and a resume judge it again, and it passes.
    desk.pause(BOTH).unwrap();
    desk.resume(BOTH).unwrap();
    assert_eq!(desk.stands(BOTH), (Active, vec![1, 2], Some(2)));

    // The start of an update also brings the settings up to date, on the same records (T-CFG-010).
    let (journal, clock) = (Arc::clone(&desk.journal), Arc::clone(&desk.clock) as _);
    let settings = ConfigAuthority::start(&desk.folder.dir(), journal, clock, Box::new(RandomIds));
    settings.unwrap();
    let desk = desk.restarted();
    assert_eq!(desk.own.set_aside(), []);
    for (id, newest) in [(CALL, 4), (PUT, 2), (BOTH, 2)] {
        let stands = (Active, (1..=newest).collect(), Some(newest));
        assert_eq!(desk.stands(id), stands);
        assert_eq!(desk.one(id).current().unwrap().catalogue_version, 1);
    }
}

/// An update offers what is new and leaves alone what the owner has (25 §2). No definition carries
/// the content of its template on: this one was made from an older one.
#[test]
fn an_update_changes_none_of_the_owners_definitions() {
    let mut before = Desk::new("update-1");
    before.made(template(CALL));
    let mut stored = before.records();
    let Event::DefinitionDraftSaved(DefinitionDraftSaved(saved)) = &mut stored[1].event else {
        panic!("not a draft");
    };
    let older = saved
        .body
        .replace(r#""cooldown_seconds":"#, r#""cooldown_seconds":1"#);
    assert_ne!(older, saved.body);
    older.clone_into(&mut saved.body);
    let desk = Desk::with("update", &stored);
    assert_eq!(desk.records(), stored);
    assert_eq!(desk.one(CALL).current().unwrap().body, older);
    // The one of this build is offered beside it, and a new one has its content.
    let templates = desk.own.templates();
    assert_eq!(templates.len(), 5);
    assert_eq!(templates[0].definition.as_deref(), Some(CALL));
    let mut desk = desk;
    let new = desk.made(template(CALL));
    assert_ne!(new, CALL);
    assert_eq!(desk.body(&new), before.body(CALL));
    assert_eq!(desk.one(CALL).current().unwrap().body, older);
}
