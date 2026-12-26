//! What a rollback and an import bring back of the scanners and strategies, asked of a running
//! engine as the page asks it (12 §9.7, 19 §4).

use super::*;
use intellect_core::enums::DefinitionState;

const CALL: &str = "spx_oss_call_2m";
const PUT: &str = "spx_oss_put_2m";
const BOTH: &str = "spx_oss_2m";

/// Two scanners and the strategy that listens to them run. It takes the commands 1 to 6.
fn running(temp: &Temp) -> Engine {
    let engine = started(temp);
    for (n, template) in (1..).step_by(2).zip([CALL, PUT, BOTH]) {
        let create = json!({"template": template});
        send(&engine, &command(n, "studio.create", create));
        applied(&engine, n + 1, template).unwrap();
    }
    engine
}

/// It has this value from now on. It takes two commands.
fn edited(engine: &Engine, n: u32, id: &str, field: &str, value: Value) {
    let detail = send(engine, &call("studio.definition", json!({"id": id})));
    let mut body = detail["body"].clone();
    body[field] = value;
    let draft = json!({"id": id, "base_version": detail["version"], "body": body});
    let saved = send(engine, &command(n, "studio.save_draft", draft));
    assert_eq!(saved, done(n));
    applied(engine, n + 1, id).unwrap();
}

/// The strategy risks this share of the account from now on.
fn risks(engine: &Engine, n: u32, share: &str) {
    edited(engine, n, BOTH, "per_trade_risk_pct", json!(share));
}

/// The state of each definition with the version in force.
fn standing(engine: &Engine) -> Vec<(String, DefinitionState, Option<u32>)> {
    on_the_definitions(engine, |own| {
        let all = own.registry().all();
        let all = all.map(|one| {
            let version = one.in_force().map(|saved| saved.version.get());
            (one.id.to_string(), one.state, version)
        });
        all.collect()
    })
}

fn checked(engine: &Engine, n: u32, body: Value) -> Value {
    send(engine, &command(n, "config.validate", body))
}

/// Scenario 111, its last part, and what M1-54 is done by.
#[test]
fn t_fsm_106_a_restore_names_the_strategies_and_brings_them_back_with_the_settings() {
    let temp = Temp::new("restore-strategies");
    let engine = running(&temp);
    change(&engine, 10, 15);
    risks(&engine, 12, "0.10");
    let studio = engine.subscribe(Topic::Studio).unwrap();
    next(&studio);

    let asked = json!({"rollback_to": 1, "values": {}});
    let found = checked(&engine, 20, asked);
    assert_eq!((&found["valid"], &found["base"]), (&json!(true), &json!(2)));
    let expected = json!([{
        "id": BOTH, "version": 2, "refused": null, "reauth": "RAISES_RISK_LIMIT",
    }]);
    assert_eq!(found["strategies"], expected);
    let back = |base: u64| json!({"version": 1, "values": {}, "base": base});
    let refused = send(&engine, &command(21, "config.rollback", back(2)));
    let operation = json!({"operation": "config.rollback"});
    assert_refused(&refused, "REAUTH_REQUIRED", operation);
    // The owner has compared an older version than the one in force.
    let old = send(
        &engine,
        &command(22, "config.rollback", with(PASSWORD, back(1))),
    );
    let evidence = json!({"kind": "settings version", "id": "1"});
    assert_refused(&old, "UNKNOWN_ID", evidence);
    assert_eq!(version(&engine), 2);
    nothing_more(&studio);

    let body = with(PASSWORD, back(2));
    let restored = send(&engine, &command(23, "config.rollback", body));
    assert_eq!((restored, version(&engine)), (done(23), 3));
    let told = next(&studio);
    assert_eq!(told["data"]["id"], BOTH);
    nothing_more(&studio);
    let active = DefinitionState::Active;
    let after = [(BOTH, 5), (CALL, 2), (PUT, 2)];
    let expected_after = after.map(|(id, version)| (id.to_owned(), active, Some(version)));
    assert_eq!(standing(&engine), expected_after);
    assert_eq!(in_the_plan(&engine), [3]);

    // The records of the one command, in the order in which a restart reads them.
    let records = engine.core.ask(|core| core.reader.config_records());
    let records = records.unwrap().unwrap();
    let key = records.last().unwrap().1.idempotency_key;
    let of_it = records
        .iter()
        .filter(|(_, record)| record.idempotency_key == key);
    let types: Vec<_> = of_it
        .map(|(_, record)| format!("{:?}", record.event.event_type()))
        .collect();
    let expected = ["ConfigVersionApplied", "DefinitionApplied", "PlanActivated"];
    assert_eq!(types, expected);
    engine.shutdown().unwrap();
    let engine = temp.start();
    assert_eq!(standing(&engine), expected_after);
    assert_eq!((version(&engine), in_the_plan(&engine)), (3, vec![3]));
}

/// The check of today decides, also about what was good once, and by the limits of today.
#[test]
fn t_fsm_106_a_scanner_that_today_refuses_holds_the_whole_rollback_up() {
    let temp = Temp::new("restore-refused");
    let engine = running(&temp);
    let condition = |fast: &[u32]| {
        let members = fast.iter().map(|fast| {
            json!({
                "type": "ema_cross", "look_at": "OPTION_STRIKE", "time_frame": "2m",
                "fast": fast, "slow": 21, "direction": "above",
            })
        });
        json!({"group": "ALL", "members": members.collect::<Vec<_>>()})
    };
    edited(&engine, 7, CALL, "condition", condition(&[8, 9]));
    change(&engine, 10, 15);
    edited(&engine, 12, CALL, "condition", condition(&[8]));
    risks(&engine, 14, "0.10");
    let few = json!({"studio.max_conditions_per_scanner": 1});
    let hash = draft(&engine, 20, few);
    assert_eq!(super::super::apply(&engine, 21, &hash), done(21));
    let topic = subscribe(&engine);
    next(&topic);
    let before = standing(&engine);

    let found = checked(&engine, 22, json!({"rollback_to": 1, "values": {}}));
    assert_eq!(found["valid"], false);
    let back = json!({"version": 1, "values": {}, "base": 3});
    let answer = send(&engine, &command(23, "config.rollback", back));
    assert_eq!(answer, done(23));
    let outcome = &next(&topic)["data"];
    assert_eq!(outcome["state"], "REJECTED");
    assert_eq!(outcome["reason_code"], "CONFIG_VALIDATION_FAILED");
    assert_eq!(outcome["evidence"]["target"], CALL);
    assert_eq!((version(&engine), standing(&engine)), (3, before));
}

/// Scenario 111, the import on another install.
#[test]
fn t_fsm_101_the_file_of_another_install_brings_drafts_and_runs_nothing() {
    let temp = Temp::new("export-strategies");
    let engine = running(&temp);
    let exported = send(&engine, &call("config.export", json!({})))["bundle"].clone();
    engine.shutdown().unwrap();
    let bundle: Value = serde_json::from_str(exported.as_str().unwrap()).unwrap();
    let ids = bundle["scanners_and_strategies"].as_array().unwrap().iter();
    let ids: Vec<_> = ids.map(|one| one["id"].clone()).collect();
    assert_eq!(ids, [BOTH, CALL, PUT]);

    let other = Temp::new("import-strategies");
    let engine = started(&other);
    let import = json!({"bundle": exported, "values": {KEEP: 16}});
    let held = send(&engine, &command(1, "config.import", import));
    let hash = &held["draft_hash"];
    let found = checked(&engine, 2, json!({"draft_hash": hash}));
    let expected = json!([{"id": BOTH, "version": 1, "refused": null, "reauth": null}]);
    assert_eq!(
        (&found["valid"], &found["strategies"]),
        (&json!(true), &expected)
    );
    assert_eq!(standing(&engine), []);
    assert_eq!(super::super::apply(&engine, 3, hash), done(3));
    let draft = DefinitionState::Draft;
    let expected = [BOTH, CALL, PUT].map(|id| (id.to_owned(), draft, None));
    assert_eq!(standing(&engine), expected);
    assert_eq!(in_the_plan(&engine), Vec::<u64>::new());
}
