//! How the engine serves the Studio: its topic beside that of the settings, what cannot be read, and
//! a key that comes again.

use crate::definitions::{self, OutOfPlace};
use crate::engine::tests::{
    NO_DAY, NOW, Temp, break_reader, call, clock, command, id, on_the_definitions, send, start_on,
    stop_journal,
};
use crate::engine::{Engine, EngineError, StartError, Subscription};
use api::ops::transport::Topic;
use intellect_core::time::{MonoNs, TsNs};
use serde_json::{Value, json};
use std::sync::mpsc::TryRecvError;

const SPY: &str = "spy_move_put_5m";

fn started(test: &str) -> (Engine, Temp) {
    let temp = Temp::new(test);
    (start_on(NO_DAY, &temp, 7, clock()).unwrap(), temp)
}

fn from_template(n: u32, template: &str) -> String {
    command(n, "studio.create", json!({"template": template}))
}

/// The next message, which is there already: its number and its data.
fn next(of: &Subscription) -> (u64, Value) {
    let mut message: Value = serde_json::from_str(&of.messages.try_recv().unwrap()).unwrap();
    (message["seq"].as_u64().unwrap(), message["data"].take())
}

fn assert_quiet(of: &Subscription) {
    assert_eq!(of.messages.try_recv().unwrap_err(), TryRecvError::Empty);
}

fn assert_ended(of: &Subscription) {
    let error = of.messages.try_recv().unwrap_err();
    assert_eq!(error, TryRecvError::Disconnected);
}

fn change_the_settings(engine: &Engine, n: u32, keep: i64) {
    let draft = command(
        n,
        "config.save_draft",
        json!({"values": {"backups.keep": keep}}),
    );
    let apply = json!({"draft_hash": send(engine, &draft)["draft_hash"]});
    let applied = send(engine, &command(n + 1, "config.apply", apply));
    assert_eq!(applied, json!({"command_id": id(n + 1)}));
}

#[test]
fn the_topics_of_the_settings_and_of_the_studio_have_nothing_of_each_other() {
    let (engine, _temp) = started("studio-topics");
    let [config, studio] = [Topic::Config, Topic::Studio].map(|it| engine.subscribe(it).unwrap());
    assert_eq!(next(&config).1["version"], 1);
    let (first, snapshot) = next(&studio);
    assert_eq!(snapshot, json!({"definitions": []}));

    let made = send(&engine, &from_template(1, SPY));
    assert_eq!(made, json!({"command_id": id(1), "id": SPY}));
    let (seq, change) = next(&studio);
    assert_eq!(seq, first + 1);
    assert_eq!(
        (&change["id"], &change["state"]),
        (&json!(SPY), &json!("DRAFT"))
    );
    assert_quiet(&config);
    change_the_settings(&engine, 2, 15);
    assert_eq!(next(&config).1["state"], "APPLIED");
    assert_quiet(&studio);

    // A new snapshot is that of the page that asked for it, and it is what the list shows.
    engine.resync(Some(studio.id)).unwrap();
    let list = send(&engine, &call("studio.definitions", json!({})));
    assert_eq!(list["definitions"][0]["id"], SPY);
    assert_eq!(next(&studio), (first + 1, list));
    engine.resync(Some(config.id)).unwrap();
    assert_eq!(next(&config).1["version"], 2);
    assert_quiet(&studio);

    engine.unsubscribe(config.id).unwrap();
    assert_ended(&config);
    let gone = engine.resync(Some(config.id)).unwrap_err();
    assert!(matches!(gone, EngineError::NotSubscribed), "{gone:?}");
    let again = engine.subscribe(Topic::Studio).unwrap();
    engine.unsubscribe(studio.id).unwrap();
    assert_ended(&studio);
    assert_eq!(next(&again).0, first + 1);

    send(&engine, &command(4, "session.logout", json!({})));
    assert_ended(&again);
    let refused = engine.subscribe(Topic::Studio).unwrap_err();
    assert!(matches!(refused, EngineError::Refused(_)), "{refused:?}");
}

/// Nobody hears of a definition once the session is over, also when only the time has ended it.
#[test]
fn a_session_that_is_over_hears_no_change() {
    let temp = Temp::new("studio-over");
    let clock = clock();
    let engine = start_on(NO_DAY, &temp, 7, clock.clone()).unwrap();
    let studio = engine.subscribe(Topic::Studio).unwrap();
    next(&studio);
    let after = 13 * 3_600 * 1_000_000_000;
    clock.set(TsNs(NOW + after), MonoNs(5 + after));
    on_the_definitions(&engine, |_| ());
    assert_ended(&studio);
}

/// REQ-A-017. The same key does its work once, and the page may send it again after a restart.
#[test]
fn a_command_that_comes_again_does_nothing_and_has_its_first_answer() {
    let (engine, temp) = started("studio-again");
    let blank = json!({"kind": "SCANNER", "name": "Mine"});
    let commands = |engine: &Engine| {
        let made = send(engine, &command(1, "studio.create", blank.clone()));
        let one = made["id"].as_str().unwrap().to_owned();
        let copied = command(2, "studio.duplicate", json!({"id": one}));
        let copied = send(engine, &copied);
        let renamed = command(3, "studio.rename", json!({"id": one, "name": "Other"}));
        [made, copied, send(engine, &renamed)]
    };
    let list = |engine: &Engine| send(engine, &call("studio.definitions", json!({})));
    let answers = commands(&engine);
    let shown = list(&engine);
    assert_eq!(shown["definitions"].as_array().unwrap().len(), 2);
    let studio = engine.subscribe(Topic::Studio).unwrap();
    next(&studio);
    assert_eq!(commands(&engine), answers);
    assert_eq!(list(&engine), shown);
    assert_quiet(&studio);
    engine.shutdown().unwrap();
    let engine = start_on(NO_DAY, &temp, 8, clock()).unwrap();
    assert_eq!(list(&engine), shown);
    assert_eq!(commands(&engine), answers);
    assert_eq!(list(&engine), shown);
}

/// A number of open trades that nobody read is no number. So these say that they have no answer.
#[test]
fn what_cannot_be_read_is_an_error_without_a_value() {
    let (engine, _temp) = started("studio-not-read");
    let strategy = json!({"kind": "STRATEGY", "name": "Mine"});
    let made = send(&engine, &command(1, "studio.create", strategy));
    let one = json!({"id": made["id"]});
    let studio = engine.subscribe(Topic::Studio).unwrap();
    next(&studio);
    let _other = break_reader(&engine, "studio-not-read-other");
    for (operation, request) in [
        ("studio.definitions", json!({})),
        ("studio.definition", one.clone()),
        ("studio.archive_impact", one.clone()),
    ] {
        let error = engine.dispatch(&call(operation, request)).unwrap_err();
        assert!(
            matches!(error, EngineError::DataNotRead(_)),
            "{operation}: {error:?}"
        );
        assert!(error.to_string().contains("no such table"), "{error}");
    }
    let error = engine.subscribe(Topic::Studio).unwrap_err();
    assert!(matches!(error, EngineError::DataNotRead(_)), "{error:?}");
    // One that nobody has made is refused all the same.
    let unknown = send(&engine, &call("studio.definition", json!({"id": "none"})));
    assert_eq!(unknown["reason_code"], "UNKNOWN_ID");
    // The definitions are in memory, and what an archive needs is there.
    let archived = send(&engine, &command(2, "studio.archive", one));
    assert_eq!(archived, json!({"command_id": id(2)}));
    let (_, told) = next(&studio);
    assert_eq!(
        (&told["state"], &told["open_trades"]),
        (&json!("ARCHIVED"), &Value::Null)
    );
}

#[test]
fn a_start_that_cannot_read_the_definitions_says_so() {
    let wrong = definitions::StartError::OutOfPlace(OutOfPlace::Plan(1));
    let expected = format!("the scanners and strategies cannot be read: {wrong}");
    assert_eq!(StartError::Definitions(wrong).to_string(), expected);
}

#[test]
fn a_change_that_is_not_durable_is_refused_and_told_to_nobody() {
    let (engine, _temp) = started("studio-not-stored");
    let studio = engine.subscribe(Topic::Studio).unwrap();
    next(&studio);
    stop_journal(&engine);
    let refused = send(&engine, &from_template(1, SPY));
    assert_eq!(refused["reason_code"], "HALTED_RESUME_REQUIRED");
    assert_eq!(
        refused["evidence"],
        json!({"halt_reason": "journal_append_failures"})
    );
    assert_quiet(&studio);
    let list = send(&engine, &call("studio.definitions", json!({})));
    assert_eq!(list, json!({"definitions": []}));
}
