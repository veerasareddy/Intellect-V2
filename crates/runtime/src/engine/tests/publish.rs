//! From a draft to what runs, through the calls of the page (M1-20). The days of these tests are
//! short: what a preview finds on a whole one is tested where it is counted.

use super::*;
use crate::definitions::tests::applied;
use crate::market_loop::tests::{folders, logged};
use crate::player::Session;
use crate::player::tests::trades::short::{a_day_with_a_trade, with_a_trade};
use api::types::market::SessionKind;
use intellect_core::event::{DefinitionArchived, DefinitionId, PlanActivated, PlanMember};
use intellect_core::signal_types::{Judged, Node, Outcome, Verdict};
use std::collections::HashSet;
use std::sync::Barrier;
use trading::signal::plan::{Derived, Plan};

const PASSWORD: &str = "correct horse battery";
const CALL: &str = "spx_oss_call_2m";
const PUT: &str = "spx_oss_put_2m";
const BOTH: &str = "spx_oss_2m";
const SPY: &str = "spy_move_put_5m";

fn short() -> Session {
    Session {
        name: "short",
        kind: SessionKind::Synthetic,
        text: a_day_with_a_trade(),
    }
}

/// An engine without an owner, whose only stored session is a short one.
fn started(temp: &Temp) -> Engine {
    let mut engine = temp.start();
    engine.previews.sessions = vec![short()];
    engine
}

fn does(engine: &Engine, n: u32, operation: &str, body: Value) {
    let done = send(engine, &command(n, operation, body));
    assert_eq!(done, json!({"command_id": id(n)}), "{operation}");
}

fn makes(engine: &Engine, n: u32, body: Value) -> String {
    let made = send(engine, &command(n, "studio.create", body));
    assert_eq!(made["command_id"], id(n), "{made}");
    made["id"].as_str().unwrap().to_owned()
}

fn row(engine: &Engine, id: &str) -> Value {
    send(engine, &call("studio.definition", json!({"id": id})))
}

fn preview(engine: &Engine, n: u32, id: &str) -> Value {
    send(engine, &command(n, "studio.preview", json!({"id": id})))
}

/// The apply that a page sends after this preview.
fn apply_of(engine: &Engine, id: &str, shown: &Value) -> Value {
    let one = row(engine, id);
    let base = match one["state"].as_str().unwrap() {
        "DRAFT" => Value::Null,
        _ => one["version"].clone(),
    };
    json!({"id": id, "draft_hash": shown["draft_hash"], "base_version": base})
}

fn code(answer: &Value) -> &str {
    answer["reason_code"].as_str().unwrap_or("accepted")
}

fn plan_of(engine: &Engine) -> Arc<Plan> {
    on_the_definitions(engine, |own| Arc::clone(own.plan()))
}

fn records(engine: &Engine) -> Vec<Record> {
    let records = engine.core.ask(|core| core.reader.config_records());
    let records = records.unwrap().unwrap().into_iter();
    records.map(|(_, record)| record).collect()
}

fn is_durable(engine: &Engine) -> u64 {
    engine.core.ask(|core| core.journal.durable_seq()).unwrap()
}

/// The whole life of a scanner by nothing but calls of the contract, on one engine.
#[test]
fn t_stu_002_t_stu_021_a_scanner_goes_through_its_life_by_the_contract_alone() {
    let temp = Temp::new("life");
    let engine = started(&temp);
    create_owner(&engine, 0);
    makes(&engine, 1, json!({"template": CALL}));
    let copy = send(
        &engine,
        &command(2, "studio.duplicate", json!({"id": CALL})),
    );
    let copy = copy["id"].as_str().unwrap().to_owned();
    does(
        &engine,
        3,
        "studio.rename",
        json!({"id": copy, "name": "Mine"}),
    );
    let save = |n, base: Value, seconds: u32| {
        let mut body = row(&engine, &copy)["body"].take();
        body["cooldown_seconds"] = json!(seconds);
        let draft = json!({"id": copy, "base_version": base, "body": body});
        does(&engine, n, "studio.save_draft", draft);
    };
    save(4, Value::Null, 90);
    let check = json!({"id": copy, "draft_version": 2});
    does(&engine, 5, "studio.validate", check);
    let shown = preview(&engine, 6, &copy);
    assert_eq!(shown["command_id"], id(6), "{shown}");
    does(&engine, 7, "studio.apply", apply_of(&engine, &copy, &shown));
    let stands = |state: &str, version: u32| {
        let one = row(&engine, &copy);
        assert_eq!(
            (&one["state"], &one["version"]),
            (&json!(state), &json!(version))
        );
    };
    stands("ACTIVE", 3);
    let version = json!({"id": copy, "version": 3});
    does(&engine, 8, "studio.pause", version.clone());
    stands("PAUSED", 3);
    // T-FSM-365: an edit of a paused one is applied and stays paused.
    save(9, json!(3), 120);
    let shown = preview(&engine, 10, &copy);
    does(
        &engine,
        11,
        "studio.apply",
        apply_of(&engine, &copy, &shown),
    );
    stands("PAUSED", 5);
    assert!(plan_of(&engine).scanners().is_empty());
    does(
        &engine,
        12,
        "studio.resume",
        json!({"id": copy, "version": 5}),
    );
    assert_eq!(plan_of(&engine).scanners().len(), 1);
    does(&engine, 13, "studio.archive", json!({"id": copy}));
    assert!(plan_of(&engine).scanners().is_empty());

    // One that is archived comes back by a restore alone, as a draft that has everything before it.
    let apply = json!({"id": copy, "draft_hash": shown["draft_hash"], "base_version": 5});
    for (n, operation, body) in [
        (14, "studio.apply", apply),
        (15, "studio.resume", json!({"id": copy, "version": 5})),
        (16, "studio.preview", json!({"id": copy})),
    ] {
        let refused = send(&engine, &command(n, operation, body));
        assert_ne!(code(&refused), "accepted", "{operation}: {refused}");
        stands("ARCHIVED", 5);
    }
    let restore = json!({"id": copy, "reauth": {"password": PASSWORD}});
    does(&engine, 17, "studio.restore", restore);
    stands("DRAFT", 6);
    // It has the body that was previewed before the archive, and that preview counts no more.
    let apply = apply_of(&engine, &copy, &shown);
    let refused = send(&engine, &command(18, "studio.apply", apply.clone()));
    assert_eq!(code(&refused), "PREVIEW_REQUIRED");
    assert_eq!(
        preview(&engine, 19, &copy)["draft_hash"],
        shown["draft_hash"]
    );
    does(&engine, 20, "studio.apply", apply);
    stands("ACTIVE", 7);
}

#[test]
fn t_stu_011_t_fsm_208_an_apply_takes_exactly_the_draft_that_was_previewed() {
    let temp = Temp::new("previewed");
    let mut engine = started(&temp);
    makes(&engine, 1, json!({"template": CALL}));
    let first = preview(&engine, 2, CALL);
    let mut body = row(&engine, CALL)["body"].take();
    body["cooldown_seconds"] = json!(90);
    let draft = json!({"id": CALL, "base_version": null, "body": body});
    does(&engine, 3, "studio.save_draft", draft);
    let before = is_durable(&engine);
    let refused = |engine: &Engine, n, shown: &Value| {
        let apply = apply_of(engine, CALL, shown);
        let refused = send(engine, &command(n, "studio.apply", apply));
        assert_eq!(code(&refused), "PREVIEW_REQUIRED", "{refused}");
        assert_eq!(row(engine, CALL)["state"], "DRAFT");
    };
    // The page shows the draft of before the edit.
    refused(&engine, 4, &first);
    // It shows the new one, and only the old one was previewed.
    let saved = on_the_definitions(&engine, |own| {
        own.find(CALL).unwrap().draft().unwrap().body_hash()
    });
    let hash = json!({"draft_hash": crate::definitions::hex(&saved)});
    refused(&engine, 5, &hash);
    // Each refusal is a record, and nothing else is.
    assert_eq!(is_durable(&engine), before + 2);
    let second = preview(&engine, 6, CALL);
    assert_eq!(second["draft_hash"], hash["draft_hash"]);
    refused(&engine, 7, &first);

    // Without a session a preview is refused, and what was previewed before stays so.
    engine.previews.sessions.clear();
    let none = preview(&engine, 8, CALL);
    assert_eq!(code(&none), "NO_SESSION_TO_REPLAY");
    assert_eq!(none["evidence"], json!({"missing": ["SPX"]}));
    makes(&engine, 9, json!({"template": SPY}));
    let none = preview(&engine, 10, SPY);
    assert_eq!(none["evidence"], json!({"missing": ["SPY"]}));
    let saved = on_the_definitions(&engine, |own| {
        own.find(SPY).unwrap().draft().unwrap().body_hash()
    });
    let spy = json!({"draft_hash": crate::definitions::hex(&saved)});
    let apply = apply_of(&engine, SPY, &spy);
    let not_seen = send(&engine, &command(11, "studio.apply", apply));
    assert_eq!(code(&not_seen), "PREVIEW_REQUIRED");
    does(
        &engine,
        12,
        "studio.apply",
        apply_of(&engine, CALL, &second),
    );
    assert_eq!(row(&engine, CALL)["state"], "ACTIVE");
}

/// A preview of the strategy that runs, with a draft that changes it.
#[test]
fn t_stu_012_a_preview_changes_nothing_and_leaves_one_line_in_the_log() {
    let temp = Temp::new("read-only");
    let mut engine = started(&temp);
    for (n, template) in [(1, CALL), (3, PUT), (5, BOTH)] {
        makes(&engine, n, json!({"template": template}));
        applied(&engine, n + 1, template).unwrap();
    }
    let version = json!({"id": PUT, "version": 2});
    does(&engine, 7, "studio.pause", version);
    let topic = engine.subscribe(Topic::Studio).unwrap();
    topic.messages.recv_timeout(LIMIT).unwrap();
    let state = |engine: &Engine| {
        let files = fs::read_dir(temp.0.path()).unwrap();
        let mut files: Vec<_> = files.map(|file| file.unwrap().file_name()).collect();
        files.sort();
        let asks = json!({});
        let rows = send(engine, &call("studio.definitions", asks.clone()));
        let status = send(engine, &call("safety.state", asks));
        (is_durable(engine), files, rows, status)
    };
    let (before, plan) = (state(&engine), plan_of(&engine));
    let mut shown = Value::Null;
    let lines = logged(|| shown = preview(&engine, 10, BOTH));
    assert_eq!(shown["kind"], "STRATEGY", "{shown}");
    // Why the result has signals that the owner does not get.
    let paused = shown["notes"][0].as_str().unwrap();
    assert!(paused.contains("is paused"), "{shown}");
    assert_eq!(state(&engine), before);
    assert!(Arc::ptr_eq(&plan_of(&engine), &plan));
    assert!(topic.messages.try_recv().is_err());
    assert!(folders(temp.0.path()).is_empty());
    let audit = |lines: &[String]| {
        let of_it = lines.iter().filter(|line| line.contains("preview"));
        of_it.cloned().collect::<Vec<_>>()
    };
    let hash = shown["draft_hash"].as_str().unwrap();
    let line = format!("previewed {BOTH}, draft {hash}, over 1 session(s), 1 of them synthetic");
    let lines = audit(&lines);
    assert!(lines.len() == 1 && lines[0].contains(&line), "{lines:?}");

    // The same command again is not done a second time: no session is there any more.
    engine.previews.sessions.clear();
    let lines = logged(|| assert_eq!(preview(&engine, 10, BOTH), shown));
    assert!(audit(&lines).is_empty(), "{lines:?}");
    let lines = logged(|| assert_eq!(code(&preview(&engine, 11, BOTH)), "NO_SESSION_TO_REPLAY"));
    let lines = audit(&lines);
    let line = format!("the preview of {BOTH} was refused");
    assert!(lines.len() == 1 && lines[0].contains(&line), "{lines:?}");
    // A refusal is an answer too, and it stays the one of its key.
    engine.previews.sessions = vec![short()];
    assert_eq!(code(&preview(&engine, 11, BOTH)), "NO_SESSION_TO_REPLAY");
    assert_eq!(state(&engine), before);
}

/// One preview has one set of settings from its first session to its last.
#[test]
fn a_setting_that_changes_during_a_preview_waits_for_the_next_one() {
    let temp = Temp::new("settings");
    let engine = started(&temp);
    makes(&engine, 1, json!({"template": CALL}));
    let version = || {
        let draft = on_the_definitions(&engine, |own| own.to_preview(CALL)).unwrap();
        move || draft.in_force.now().version().number
    };
    let begun = version();
    let draft = json!({"values": {"market.feed_stale_s": 20}});
    let draft = send(&engine, &command(2, "config.save_draft", draft));
    let hash = json!({"draft_hash": draft["draft_hash"]});
    does(&engine, 3, "config.apply", hash);
    assert_eq!((begun(), version()()), (1, 2));
}

/// What is not an answer keeps the key free, and the draft counts as not previewed.
#[test]
fn a_preview_that_fails_can_be_asked_for_again() {
    let temp = Temp::new("failed-preview");
    let mut engine = started(&temp);
    makes(&engine, 1, json!({"template": CALL}));
    let broken = Session {
        text: "intellect-session 9\n",
        ..short()
    };
    let good = std::mem::replace(&mut engine.previews.sessions, vec![broken]);
    let ask = command(2, "studio.preview", json!({"id": CALL}));
    let error = engine.dispatch(&ask).unwrap_err();
    assert!(matches!(error, EngineError::NotReplayed(_)), "{error:?}");
    let text = error.to_string();
    assert!(text.starts_with("the preview has no result: "), "{text}");
    let is_seen = |engine: &Engine| {
        let saved = on_the_definitions(engine, |own| {
            own.find(CALL).unwrap().draft().unwrap().body_hash()
        });
        let hash = json!({"draft_hash": crate::definitions::hex(&saved)});
        apply_of(engine, CALL, &hash)
    };
    let refused = send(&engine, &command(3, "studio.apply", is_seen(&engine)));
    assert_eq!(code(&refused), "PREVIEW_REQUIRED");
    engine.previews.sessions = good;
    assert_eq!(send(&engine, &ask)["command_id"], id(2));
    does(&engine, 4, "studio.apply", is_seen(&engine));
}

/// The clock of this engine stands still, so all of them come within one second.
#[test]
fn t_stu_033_scenario_61_studio_rapid_config_changes() {
    let temp = Temp::new("rapid");
    let engine = started(&temp);
    for (n, template) in [(1, CALL), (3, PUT), (5, BOTH)] {
        makes(&engine, n, json!({"template": template}));
        applied(&engine, n + 1, template).unwrap();
    }
    let epoch = || {
        let plan = plan_of(&engine);
        plan.activated().map(|plan| plan.plan_epoch).unwrap()
    };
    let version = |id: &str, version: u32| json!({"id": id, "version": version});
    let edit = |n, base: u32, seconds: u32| {
        let mut body = row(&engine, CALL)["body"].take();
        body["cooldown_seconds"] = json!(seconds);
        let draft = json!({"id": CALL, "base_version": base, "body": body});
        let saved = send(&engine, &command(n, "studio.save_draft", draft));
        code(&saved).to_owned()
    };
    let (mut swaps, mut at) = (0, epoch());
    let mut swapped = |by: u64| {
        swaps += by;
        assert_eq!(epoch(), at + by);
        at = epoch();
    };
    let mut n = 100;
    for (base, seconds) in [(2, 90), (4, 120), (6, 150)] {
        assert_eq!(edit(n, base, seconds), "accepted");
        swapped(0);
        // A page that is behind.
        assert_eq!(edit(n + 1, base - 1, 30), "UNKNOWN_ID");
        let shown = preview(&engine, n + 2, CALL);
        does(
            &engine,
            n + 3,
            "studio.apply",
            apply_of(&engine, CALL, &shown),
        );
        swapped(1);
        does(&engine, n + 4, "studio.pause", version(CALL, base + 2));
        swapped(1);
        does(&engine, n + 5, "studio.resume", version(CALL, base + 2));
        swapped(1);
        n += 6;
    }
    let stale = command(n, "studio.pause", version(CALL, 2));
    assert_eq!(code(&send(&engine, &stale)), "UNKNOWN_ID");
    swapped(0);
    does(&engine, n + 1, "studio.archive", json!({"id": BOTH}));
    swapped(1);
    assert_eq!((n + 2 - 100, swaps), (20, 10));

    // Twenty at once, each from a thread of its own: one after the other is still what happens.
    let start = Barrier::new(20);
    let accepted = thread::scope(|scope| {
        let (engine, start) = (&engine, &start);
        let send_one = |n: u32| {
            move || {
                let operation = ["studio.pause", "studio.resume"][n as usize % 2];
                let body = json!({"id": PUT, "version": 2});
                start.wait();
                let answer = send(engine, &command(200 + n, operation, body));
                code(&answer) == "accepted"
            }
        };
        let threads: Vec<_> = (0..20).map(|n| scope.spawn(send_one(n))).collect();
        let done = threads.into_iter().map(|it| it.join().unwrap());
        done.filter(|is_done| *is_done).count()
    });
    let all = records(&engine);
    let put = DefinitionId::Scanner(PUT.parse().unwrap());
    let changes = all.iter().filter_map(|record| match &record.event {
        Event::DefinitionPaused(paused) if paused.id == put => Some(true),
        Event::DefinitionResumed(resumed) if resumed.id == put => Some(false),
        _ => None,
    });
    let changes: Vec<_> = changes.collect();
    assert_eq!(changes.len(), accepted);
    let expected: Vec<_> = (0..accepted).map(|n| n % 2 == 0).collect();
    assert_eq!(changes, expected);
    let plans: Vec<&PlanActivated> = all
        .iter()
        .filter_map(|record| match &record.event {
            Event::PlanActivated(plan) => Some(plan),
            _ => None,
        })
        .collect();
    let epochs: Vec<_> = plans.iter().map(|plan| plan.plan_epoch).collect();
    assert_eq!(epochs, (1..=epochs.len() as u64).collect::<Vec<_>>());
    let last = *plans.last().unwrap();
    assert_eq!(plan_of(&engine).activated(), Some(last));
    let of_put = last.members.iter().find(|it| it.id == put).unwrap();
    assert_eq!(of_put.paused, changes.last() == Some(&true));
    // Every version of the edits is there.
    assert_eq!(row(&engine, CALL)["version"], 8);
    let versions = on_the_definitions(&engine, |own| {
        let one = own.find(CALL).unwrap();
        one.versions().len()
    });
    assert_eq!(versions, 8);
}

/// Without a template: a scanner of three conditions and a strategy that listens to it. The preview
/// lists the signals and entries, and the played day trades the same ones, however slow its disk.
/// So the owner allows a write a minute: at the shipped second a slow commit halts the day (10 §2).
#[test]
fn scenario_56_studio_create_activate() {
    let temp = Temp::new("from-the-catalogue");
    let engine = started(&temp);
    create_owner(&engine, 0);
    let minute = json!({"values": {"journal.hang_limit_ms": 60_000}});
    let draft = send(&engine, &command(3, "config.save_draft", minute));
    let hash = json!({"draft_hash": draft["draft_hash"]});
    does(&engine, 4, "config.apply", hash);
    let blank = |n, kind: &str| makes(&engine, n, json!({"kind": kind, "name": kind}));
    let scanner = blank(1, "SCANNER");
    let strategy = blank(2, "STRATEGY");
    let own = |file: &str| serde_json::from_str::<Value>(file).unwrap();
    let mut body = own(include_str!(
        "../../../../../content/templates/spx_oss_call_2m.json"
    ));
    let members = body["condition"]["members"].as_array_mut().unwrap();
    let on = |condition: Value| {
        let mut condition = condition;
        condition["look_at"] = json!("OPTION_STRIKE");
        condition["time_frame"] = json!("2m");
        condition
    };
    let rsi = json!({"type": "rsi_threshold", "length": 14, "relation": "above", "level": "50"});
    members.push(on(rsi));
    members.push(on(
        json!({"type": "adx_threshold", "length": 14, "min": "5", "di": "any"}),
    ));
    let mut hears = own(include_str!(
        "../../../../../content/templates/spx_oss_2m.json"
    ));
    hears["scanner_ids"] = json!([scanner]);
    hears["direction"] = json!("CALL");
    hears["trade_windows"] = json!(["09:31-15:30"]);
    hears["confirm"] = json!({"preset": "OFF", "condition": null});
    hears["vog"]["bypass"] = json!(true);
    let mut previews = Vec::new();
    for (n, id, body) in [(10, &scanner, body), (20, &strategy, hears)] {
        let draft = json!({"id": id, "base_version": null, "body": body});
        does(&engine, n, "studio.save_draft", draft);
        does(
            &engine,
            n + 1,
            "studio.validate",
            json!({"id": id, "draft_version": 2}),
        );
        let before = plan_of(&engine);
        let shown = preview(&engine, n + 2, id);
        assert_eq!(row(&engine, id)["state"], "DRAFT");
        assert!(Arc::ptr_eq(&plan_of(&engine), &before));
        does(
            &engine,
            n + 3,
            "studio.apply",
            apply_of(&engine, id, &shown),
        );
        assert_eq!(row(&engine, id)["state"], "ACTIVE");
        let epoch = |plan: &Plan| plan.activated().map_or(0, |plan| plan.plan_epoch);
        assert_eq!(epoch(&plan_of(&engine)), epoch(&before) + 1);
        previews.push(shown);
    }
    engine.shutdown().unwrap();

    let records = with_a_trade(&temp);
    let decisions = records.iter().filter_map(|record| match &record.event {
        Event::DecisionRecorded(decision) => Some(decision),
        _ => None,
    });
    let decisions: Vec<_> = decisions.collect();
    let entries = previews[1]["samples"].as_array().unwrap();
    assert!(
        !decisions.is_empty() && decisions.len() == entries.len(),
        "{previews:?}"
    );
    assert_eq!(
        previews[0]["samples"].as_array().unwrap().len(),
        decisions.len()
    );
    for (decision, entry) in decisions.into_iter().zip(entries) {
        assert_eq!(entry["outcome"], "ENTRY");
        assert_eq!(decision.outcome, Outcome::Approved);
        let Judged::Signal {
            signal, contract, ..
        } = &decision.judged
        else {
            panic!("{decision:?}");
        };
        assert_eq!(entry["contract"], contract.as_ref().unwrap().to_string());
        let conditions = signal.conditions.iter().filter_map(|it| match &it.node {
            Node::Condition { rule_type, .. } => Some((&**rule_type, it.verdict)),
            Node::Group(_) => None,
        });
        let pass = Some(Verdict::Pass);
        let expected = [
            ("ema_cross", pass),
            ("rsi_threshold", pass),
            ("adx_threshold", pass),
        ];
        assert_eq!(conditions.collect::<Vec<_>>(), expected);
        let recorded = entry["gates"][0]["recorded"].as_array().unwrap();
        assert_eq!(recorded.len(), 3);
    }
    let is_receipt = |record: &&Record| matches!(record.event, Event::ReceiptIssued(_));
    assert!(records.iter().any(|record| is_receipt(&record)));
}

/// Their preview is left out here: it changes no plan, and two hundred of them take long.
#[test]
fn t_stu_024_scenario_65_studio_create_archive_cycles() {
    let temp = Temp::new("cycles");
    let engine = started(&temp);
    makes(&engine, 1, json!({"template": CALL}));
    applied(&engine, 2, CALL).unwrap();
    let sets = |engine: &Engine| -> Derived { plan_of(engine).derived([]) };
    let baseline = sets(&engine);
    let mut ids = HashSet::new();
    for round in 0..200 {
        let n = 10 + 4 * round;
        // The first strategy listens to the scanner that stays, so its template has what it needs.
        let template = [PUT, SPY, "spy_move_call_5m"][round as usize % 3];
        let id = makes(&engine, n, json!({"template": template}));
        applied(&engine, n + 1, &id).unwrap();
        assert_ne!(sets(&engine), baseline);
        let mut made = vec![id];
        if template == PUT {
            let strategy = makes(&engine, n + 2, json!({"template": BOTH}));
            applied(&engine, n + 3, &strategy).unwrap();
            made.insert(0, strategy);
        }
        for (place, id) in (0..).zip(made) {
            does(
                &engine,
                2_000 + 2 * round + place,
                "studio.archive",
                json!({"id": id}),
            );
            assert!(ids.insert(id));
        }
        assert_eq!(sets(&engine), baseline);
    }
    assert_eq!(ids.len(), 200 + 67);
}

/// What the owner does with a template survives a restart, and no start brings one back.
#[test]
fn t_stu_032_a_template_is_a_draft_until_its_apply_and_belongs_to_the_owner_after() {
    let temp = Temp::new("templates");
    let engine = started(&temp);
    let topic = engine.subscribe(Topic::Studio).unwrap();
    topic.messages.recv_timeout(LIMIT).unwrap();
    let templates = send(&engine, &call("studio.templates", json!({})));
    let templates = templates["templates"].as_array().unwrap().iter();
    let mut names: Vec<_> = templates.clone().collect();
    names.sort_by_key(|it| it["kind"].as_str().unwrap().to_owned());
    for (n, template) in (0..).zip(names) {
        let id = makes(&engine, 10 * n, json!({"template": template["template"]}));
        let plan = plan_of(&engine);
        assert_eq!(row(&engine, &id)["state"], "DRAFT");
        let members = plan.activated().into_iter().flat_map(|plan| &plan.members);
        assert!(members.clone().all(|member| member.id.to_string() != id));
        assert_eq!(members.count(), n as usize);
        let check = json!({"id": id, "draft_version": 1});
        does(&engine, 10 * n + 1, "studio.validate", check);
        let told = || {
            let told = topic.messages.try_iter().last().unwrap();
            serde_json::from_str::<Value>(&told).unwrap()["data"]["state"].take()
        };
        assert_eq!(told(), "VALIDATED");
        applied(&engine, 10 * n + 2, &id).unwrap();
        assert_eq!(told(), "APPLIED");
    }
    does(
        &engine,
        100,
        "studio.pause",
        json!({"id": PUT, "version": 2}),
    );
    does(&engine, 101, "studio.archive", json!({"id": SPY}));
    let mut body = row(&engine, CALL)["body"].take();
    body["cooldown_seconds"] = json!(90);
    let draft = json!({"id": CALL, "base_version": 2, "body": body});
    does(&engine, 102, "studio.save_draft", draft);
    let rows = |engine: &Engine| send(engine, &call("studio.definitions", json!({})));
    let (before, plan) = (rows(&engine), plan_of(&engine));
    engine.shutdown().unwrap();
    for build in [THIS_BUILD, NEXT_BUILD] {
        let engine = start_as(Some(build), &temp, 8, clock()).unwrap();
        assert_eq!(rows(&engine), before);
        assert_eq!(plan_of(&engine).activated(), plan.activated());
        engine.shutdown().unwrap();
    }
}

/// The record of an archive is durable, and the engine ends before the plan is another one or
/// behind that. Both ways every start after it finds the strategy archived and out of the plan.
#[test]
fn t_stu_034_scenarios_62_and_63_an_archive_that_a_crash_cuts_off_stays_an_archive() {
    let members = |engine: &Engine| {
        let plan = plan_of(engine);
        plan.activated().map(|it| it.members.clone()).unwrap()
    };
    let ends = [false, true].map(|is_swapped| {
        let temp = Temp::new(&format!("t-stu-034-{is_swapped}"));
        let engine = temp.start();
        on_the_definitions(&engine, |own| own.run_the_shipped().unwrap());
        let of_a_strategy = |it: &&PlanMember| matches!(it.id, DefinitionId::Strategy(_));
        let runs = members(&engine);
        let own = runs.iter().find(of_a_strategy).unwrap().id.clone();
        let name = own.to_string();
        if is_swapped {
            does(&engine, 1, "studio.archive", json!({"id": name}));
        } else {
            let record = Record {
                event: Event::DefinitionArchived(DefinitionArchived { id: own.clone() }),
                ..foreign()
            };
            commit(&engine, record);
            assert_eq!(members(&engine), runs);
        }
        drop(engine);
        let ends = [8, 9].map(|ids| {
            let engine = start_as(Some(THIS_BUILD), &temp, ids, clock()).unwrap();
            assert_eq!(row(&engine, &name)["state"], "ARCHIVED");
            members(&engine)
        });
        assert_eq!(ends[0], ends[1]);
        assert_eq!(ends[0].len(), runs.len() - 1);
        assert!(ends[0].iter().all(|it| it.id != own));
        ends[1].clone()
    });
    assert_eq!(ends[0], ends[1]);
}
