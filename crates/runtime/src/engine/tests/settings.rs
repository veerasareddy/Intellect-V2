//! The owner's password before a change that raises a limit (19 §4, 21 §5).

mod back;

use super::*;
use crate::config_authority::tests::changes::FULL_PREMIUM;
use crate::config_authority::tests::foreign;
use crate::definitions::tests::applied;
use intellect_core::trading_types::HaltCause;

const PASSWORD: &str = "correct horse battery";
const LEDGER: HaltCause = HaltCause::LedgerUnbalancedEntries;

fn started(temp: &Temp) -> Engine {
    let engine = temp.start();
    create_owner(&engine, 0);
    engine
}

fn draft(engine: &Engine, n: u32, values: Value) -> Value {
    let saved = send(
        engine,
        &command(n, "config.save_draft", json!({"values": values})),
    );
    saved["draft_hash"].clone()
}

/// The body with this password beside it.
fn with(password: &str, mut body: Value) -> Value {
    body["reauth"] = json!({"password": password});
    body
}

fn done(n: u32) -> Value {
    json!({"command_id": id(n)})
}

fn assert_refused(answer: &Value, code: &str, evidence: Value) {
    assert_eq!(answer["reason_code"], code, "{answer}");
    assert_eq!(answer["evidence"], evidence);
}

fn version(engine: &Engine) -> u64 {
    let number = engine.core.ask(|core| core.authority.snapshot().version);
    number.unwrap()
}

/// Scenario 111.
#[test]
fn t_fsm_104_what_raises_a_limit_goes_on_only_with_the_right_password() {
    let temp = Temp::new("raise");
    let engine = started(&temp);
    let hash = draft(&engine, 1, json!({FULL_PREMIUM: false}));
    let apply = || json!({"draft_hash": hash});
    let send = |n: u32, op: &str, body: Value| send(&engine, &command(n, op, body));

    let missing = send(2, "config.apply", apply());
    let operation = json!({"operation": "config.apply"});
    assert_refused(&missing, "REAUTH_REQUIRED", operation);
    let wrong = send(3, "config.apply", with("wrong", apply()));
    assert_refused(&wrong, "SIGN_IN_REFUSED", json!({"wrong_in_a_row": 1}));
    assert_eq!(version(&engine), 1);
    // The same command again has its answer and is no second try.
    let again = send(3, "config.apply", with("wrong", apply()));
    assert_refused(&again, "SIGN_IN_REFUSED", json!({"wrong_in_a_row": 1}));
    let wrong = send(4, "config.apply", with("wrong", apply()));
    assert_refused(&wrong, "SIGN_IN_REFUSED", json!({"wrong_in_a_row": 2}));
    let right = send(5, "config.apply", with(PASSWORD, apply()));
    assert_eq!((right, version(&engine)), (done(5), 2));

    // To switch it on lowers the risk. That needs no password, so nobody looks at a wrong one.
    let hash = draft(&engine, 6, json!({FULL_PREMIUM: true}));
    let lower = json!({"draft_hash": hash});
    assert_eq!(send(7, "config.apply", with("wrong", lower)), done(7));
    let back = || json!({"version": 2, "values": {}, "base": 3});
    let missing = send(8, "config.rollback", back());
    let operation = json!({"operation": "config.rollback"});
    assert_refused(&missing, "REAUTH_REQUIRED", operation);
    let wrong = send(9, "config.rollback", with("wrong", back()));
    assert_refused(&wrong, "SIGN_IN_REFUSED", json!({"wrong_in_a_row": 1}));
    let right = send(10, "config.rollback", with(PASSWORD, back()));
    assert_eq!((right, version(&engine)), (done(10), 4));
}

#[test]
fn a_change_that_the_halt_refuses_costs_no_try_of_the_password() {
    let temp = Temp::new("raise-halted");
    let engine = started(&temp);
    let hash = draft(&engine, 1, json!({FULL_PREMIUM: false}));
    engine.modes.halt(LEDGER);
    let apply = with("wrong", json!({"draft_hash": hash}));
    let back = json!({"version": 1, "values": {FULL_PREMIUM: false}, "base": 1});
    let halted = json!({"halt_reason": LEDGER.to_string()});
    for (n, op, body) in [
        (2, "config.apply", apply),
        (3, "config.rollback", with("wrong", back)),
    ] {
        let refused = send(&engine, &command(n, op, body));
        assert_refused(&refused, "HALTED_RESUME_REQUIRED", halted.clone());
    }
    assert_eq!(version(&engine), 1);
    // The first wrong password that anybody looks at is the first try. A right one ends the count.
    engine.modes.healthy(LEDGER);
    let resume = |n, password| {
        let body = with(password, json!({}));
        send(&engine, &command(n, "safety.resume", body))
    };
    let first = json!({"wrong_in_a_row": 1});
    assert_refused(&resume(4, "wrong"), "SIGN_IN_REFUSED", first);
    assert_eq!(resume(5, PASSWORD), done(5));
    // The draft is there still.
    let apply = with(PASSWORD, json!({"draft_hash": hash}));
    assert_eq!(send(&engine, &command(6, "config.apply", apply)), done(6));
}

/// 16 §7: a halt refuses what puts another version in force. A draft, an import and a check put
/// nothing in force, and an export only reads.
#[test]
fn t_saf_001_in_a_halt_no_command_of_the_settings_makes_a_version() {
    let temp = Temp::new("halted-commands");
    let engine = temp.start();
    change(&engine, 1, 15);
    engine.modes.halt(LEDGER);
    let commands = OPERATIONS
        .iter()
        .filter(|one| one.kind == api::ops::Kind::Command && one.name.starts_with("config."));
    let mut refused = Vec::new();
    for (n, operation) in (10..).zip(commands) {
        let held = || super::save(&engine, 100 + n, 16)["draft_hash"].clone();
        let body = match operation.name {
            "config.save_draft" => json!({"values": {KEEP: 16}}),
            "config.validate" | "config.apply" => json!({"draft_hash": held()}),
            "config.rollback" => json!({"version": 1, "values": {}, "base": 2}),
            "config.import" => {
                let exported = send(&engine, &call("config.export", json!({})));
                json!({"bundle": exported["bundle"], "values": {}})
            }
            other => panic!("`{other}` is not tried here"),
        };
        let answer = send(&engine, &command(n, operation.name, body));
        if answer["command_id"] != id(n) {
            let halted = json!({"halt_reason": LEDGER.to_string()});
            assert_refused(&answer, "HALTED_RESUME_REQUIRED", halted);
            refused.push(operation.name);
        }
        assert_eq!(version(&engine), 2, "{}", operation.name);
    }
    refused.sort_unstable();
    assert_eq!(refused, ["config.apply", "config.rollback"]);
}

/// The numbers of the settings that the strategies of the plan name.
fn in_the_plan(engine: &Engine) -> Vec<u64> {
    on_the_definitions(engine, |own| {
        let strategies = own.plan().strategies().iter();
        strategies.map(|own| own.receipt.config.number).collect()
    })
}

/// Each way to a new version of the settings: a plan that named an older one would say of every
/// decision that it was made under settings which are not in force.
#[test]
fn the_plan_names_every_new_version_whichever_way_it_came() {
    let temp = Temp::new("every-way");
    let engine = temp.start();
    let templates = ["spx_oss_call_2m", "spx_oss_put_2m", "spx_oss_2m"];
    for (n, template) in (1..).step_by(2).zip(templates) {
        let create = json!({"template": template});
        assert_eq!(
            send(&engine, &command(n, "studio.create", create))["id"],
            template
        );
        applied(&engine, n + 1, template).unwrap();
    }
    assert_eq!(in_the_plan(&engine), [1]);
    change(&engine, 10, 15);
    assert_eq!(in_the_plan(&engine), [2]);

    let back = json!({"version": 1, "values": {}, "base": 2});
    assert_eq!(
        send(&engine, &command(12, "config.rollback", back)),
        done(12)
    );
    assert_eq!(in_the_plan(&engine), [3]);

    let exported = send(&engine, &call("config.export", json!({})));
    let import = json!({"bundle": exported["bundle"], "values": {KEEP: 16}});
    let held = send(&engine, &command(13, "config.import", import));
    assert_eq!(in_the_plan(&engine), [3]);
    assert_eq!(super::apply(&engine, 14, &held["draft_hash"]), done(14));
    assert_eq!(in_the_plan(&engine), [4]);
    engine.shutdown().unwrap();

    // Another build stored a version without a setting of this one, so the next start adds it.
    let mut stored: Value = serde_json::from_str(&temp.stored().1).unwrap();
    stored.as_object_mut().unwrap().remove(KEEP).unwrap();
    let journal = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
    let seq = journal.append(foreign(5, &stored.to_string(), Vec::new()));
    journal.wait_durable(seq.unwrap()).unwrap();
    journal.shutdown().unwrap();
    drop(journal);
    let engine = temp.start();
    assert_eq!((version(&engine), in_the_plan(&engine)), (6, vec![6]));
}

/// T-CFG-009 (M1-106): the receipt that every decision of a strategy begins with names the version
/// in force, and every field whose value in that version waits. A decision takes the values in force
/// and not those of the version: here one that waits for the next start.
#[test]
fn t_cfg_009_the_receipts_of_the_plan_name_the_fields_that_wait() {
    const SESSIONS: &str = "market.option_bar_sessions";
    let receipts = |engine: &Engine| {
        on_the_definitions(engine, |own| {
            let strategies = own.plan().strategies().iter();
            let receipts =
                strategies.map(|own| (own.receipt.config.number, own.receipt.waiting.clone()));
            receipts.collect::<Vec<_>>()
        })
    };
    let in_force = |engine: &Engine| {
        let sessions = engine.core.ask(|core| {
            let now = core.authority.in_force().now();
            now.settings().market_option_bar_sessions
        });
        sessions.unwrap()
    };
    let temp = Temp::new("receipt-waits");
    let engine = temp.start();
    let templates = ["spx_oss_call_2m", "spx_oss_put_2m", "spx_oss_2m"];
    for (n, template) in (1..).step_by(2).zip(templates) {
        let create = json!({"template": template});
        send(&engine, &command(n, "studio.create", create));
        applied(&engine, n + 1, template).unwrap();
    }
    let hash = draft(&engine, 10, json!({KEEP: 15, SESSIONS: 5}));
    assert_eq!(super::apply(&engine, 11, &hash), done(11));
    assert_eq!(receipts(&engine), [(2, vec![SESSIONS.to_owned()])]);
    assert_eq!(in_force(&engine), 10);
    engine.shutdown().unwrap();
    let engine = temp.start();
    assert_eq!(receipts(&engine), [(2, Vec::new())]);
    assert_eq!(in_force(&engine), 5);
}
/// 19 §4: a rollback tells the topic what an apply tells it, once and with its own command.
#[test]
fn t_fsm_105_the_topic_says_what_became_of_a_rollback() {
    let temp = Temp::new("rollback-topic");
    let engine = temp.start();
    change(&engine, 1, 15);
    let topic = subscribe(&engine);
    next(&topic);
    let back = |n, base, values: Value| {
        let body = json!({"version": 1, "values": values, "base": base});
        let command = command(n, "config.rollback", body);
        assert_eq!(send(&engine, &command), done(n));
    };
    back(3, 2, json!({}));
    let told = next(&topic);
    assert_eq!(told["kind"], "delta");
    let outcome = json!({
        "state": "APPLIED", "command_id": id(3), "version": 3, "applied_ts_ns": NOW, "waiting": [],
    });
    assert_eq!(told["data"], outcome);
    back(4, 3, json!({KEEP: 2}));
    let told = next(&topic);
    let of_it = ["state", "command_id", "reason_code"].map(|field| told["data"][field].clone());
    let expected = json!(["REJECTED", id(4), "CONFIG_VALIDATION_FAILED"]);
    assert_eq!(json!(of_it), expected);
    nothing_more(&topic);
}

/// What cannot be read is no list with a gap.
#[test]
fn the_export_and_the_versions_are_those_of_the_running_engine() {
    let temp = Temp::new("export-versions");
    let engine = started(&temp);
    change(&engine, 1, 15);
    let exported = send(&engine, &call("config.export", json!({})));
    let bundle: Value = serde_json::from_str(exported["bundle"].as_str().unwrap()).unwrap();
    let build = &send(&engine, &call("system.version", json!({})))["build_version"];
    assert_eq!(
        (&bundle["build"], &bundle["values"][KEEP]),
        (build, &json!(15))
    );
    let found = send(&engine, &call("config.versions", json!({})));
    let numbers = found["versions"].as_array().unwrap().iter();
    let numbers: Vec<_> = numbers.map(|one| one["version"].clone()).collect();
    assert_eq!(numbers, [2, 1]);
}
