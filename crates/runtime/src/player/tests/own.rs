//! A day that is played with a copy of the owner's settings and of what they have ACTIVE (33 §5,
//! point 3).

use super::*;
use crate::definitions::tests::applied;
use intellect_core::event::{DefinitionId, DefinitionRenamed, Event};
use intellect_core::id::{EventId, IdSource};
use storage::journal::{CHECKPOINT_THRESHOLD, JournalWriter};

const CALL: &str = "spx_oss_call_2m";
const PUT: &str = "spx_oss_put_2m";
const BOTH: &str = "spx_oss_2m";
const SPY: &str = "spy_move_put_5m";
const SPY_CALL: &str = "spy_move_call_5m";

fn own_load() -> Value {
    load_with("runs", json!("OWN"))
}

fn does(engine: &Engine, n: u32, operation: &str, body: Value) {
    assert_eq!(
        send(engine, &command(n, operation, body)),
        accepted(n),
        "{operation}"
    );
}

/// Made from the template of this id, and ACTIVE.
fn active(engine: &Engine, n: u32, id: &str) {
    let made = send(
        engine,
        &command(n, "studio.create", json!({"template": id})),
    );
    assert_eq!(made["id"], id, "{made}");
    applied(engine, n + 1, id).unwrap();
}

fn definitions(engine: &Engine) -> Value {
    send(engine, &call("studio.definitions", json!({})))["definitions"].take()
}

fn states(engine: &Engine) -> Vec<(String, String)> {
    let shown = definitions(engine);
    let text = |one: &Value, field: &str| one[field].as_str().unwrap().to_owned();
    let all = shown.as_array().unwrap().iter();
    let mut all: Vec<_> = all
        .map(|one| (text(one, "id"), text(one, "state")))
        .collect();
    all.sort();
    all
}

/// An owner who has a strategy ACTIVE that listens to a paused scanner, a scanner with a newer
/// draft, and some that do not run. Their feed counts as stale later than the shipped one.
fn with_a_strategy(temp: &Temp) -> Engine {
    let engine = normal(temp);
    let draft = json!({"values": {"market.feed_stale_s": 20}});
    let draft = send(&engine, &command(1, "config.save_draft", draft));
    let hash = json!({"draft_hash": draft["draft_hash"]});
    does(&engine, 2, "config.apply", hash);
    for (n, id) in [(10, CALL), (20, PUT), (30, BOTH), (40, SPY), (50, SPY_CALL)] {
        active(&engine, n, id);
    }
    does(
        &engine,
        60,
        "studio.pause",
        json!({"id": PUT, "version": 2}),
    );
    does(&engine, 61, "studio.archive", json!({"id": SPY_CALL}));
    let body = send(&engine, &call("studio.definition", json!({"id": SPY})))["body"].take();
    let draft = json!({"id": SPY, "base_version": 2, "body": body});
    does(&engine, 62, "studio.save_draft", draft);
    let blank = json!({"kind": "SCANNER", "name": "Not finished"});
    let made = send(&engine, &command(63, "studio.create", blank));
    assert_eq!(made["command_id"], id(63), "{made}");
    engine
}

fn shown(id: &str, state: &str) -> (String, String) {
    (id.to_owned(), state.to_owned())
}

/// Through both processes, with what the page of the Studio shows in the run.
#[test]
fn t_api_140_the_owner_plays_a_day_with_what_they_have_active() {
    let temp = Temp::new("own-copied");
    let engine = with_a_strategy(&temp);
    let of_owner = definitions(&engine);
    // Read before the stop: a reader leaves files of its own beside the database.
    let copied = Reader::open(&temp.0).unwrap().config_records().unwrap();
    let copied: Vec<_> = copied.into_iter().map(|(_, record)| record).collect();
    leaves(&engine, 70, own_load());
    let restart = engine.shutdown_for_restart();
    let before = content(temp.0.path());

    let engine = begin(&temp, restart);
    open_session(&engine);
    let says = player_of(&engine);
    assert_eq!(says["not_loaded"], Value::Null, "{says}");
    assert_eq!(says["loaded"]["runs"], "OWN", "{says}");
    // The scanner that is paused is not lost, because the strategy names it.
    let expected = [
        shown(BOTH, "ACTIVE"),
        shown(CALL, "ACTIVE"),
        shown(PUT, "PAUSED"),
        shown(SPY, "ACTIVE"),
    ];
    assert_eq!(states(&engine), expected);
    // Each is what the owner had, version by version.
    for one in definitions(&engine).as_array().unwrap() {
        assert!(of_owner.as_array().unwrap().contains(one), "{one}");
    }
    let section = json!({"section": "Instruments"});
    let settings = send(&engine, &call("config.section", section));
    assert_eq!(settings["values"]["market.feed_stale_s"], 20);

    // The run has no more of the owner than that, and activates a plan of its own.
    let run = run_of(&temp);
    let records = Reader::open(&run).unwrap().config_records().unwrap();
    let plans = records
        .iter()
        .filter_map(|(_, record)| match &record.event {
            Event::PlanActivated(plan) => Some((plan.plan_epoch, plan.members.len())),
            _ => None,
        });
    assert_eq!(plans.collect::<Vec<_>>(), [(1, 4)]);
    let (last, record) = records.last().unwrap();
    assert_eq!(record.event.event_type(), EventType::PlanActivated);
    for (seq, record) in &records {
        assert!(seq == last || copied.contains(record), "{record:?}");
    }

    let pause = json!({"id": CALL, "version": 2});
    let refused = send(&engine, &command(71, "studio.pause", pause));
    assert_eq!(code(&refused), "SESSION_LOADED");
    leaves(&engine, 72, action("LEAVE"));
    assert_eq!(engine.shutdown_for_restart(), Restart::Normal);
    assert_eq!(content(temp.0.path()), before);

    let engine = begin(&temp, Restart::Normal);
    open_session(&engine);
    assert_eq!(definitions(&engine), of_owner);
}

/// 33 §5, point 3: each of the shipped ones is ACTIVE, also what the owner has paused or archived,
/// and nothing of the owner is there.
#[test]
fn a_day_with_the_shipped_ones_has_nothing_of_the_owner() {
    let temp = Temp::new("own-shipped");
    let owner = with_a_strategy(&temp);
    let of_owner = states(&owner);
    owner.shutdown().unwrap();
    let engine = loaded(SAMPLE_DAY, &temp, clock());
    let every = [BOTH, CALL, PUT, SPY_CALL, SPY].map(|id| shown(id, "ACTIVE"));
    assert_eq!(states(&engine), every);
    engine.shutdown().unwrap();
    let owner = begin(&temp, Restart::Normal);
    open_session(&owner);
    assert_eq!(states(&owner), of_owner);
    owner.shutdown().unwrap();
    let engine = loaded(SAMPLE_DAY, &temp, clock());
    let section = json!({"section": "Instruments"});
    let settings = send(&engine, &call("config.section", section));
    assert_eq!(settings["values"]["market.feed_stale_s"], 15);
}

/// A scanner alone trades nothing, and a strategy that is paused does not run.
#[test]
fn t_api_140_without_a_strategy_that_is_active_only_the_shipped_ones_play() {
    let temp = Temp::new("own-none");
    let engine = normal(&temp);
    let is_refused = |n| {
        let refused = control(&engine, n, own_load());
        assert_eq!(code(&refused), "INVALID_SHAPE", "{refused}");
        assert_eq!(refused["evidence"]["field"], "runs");
        assert!(!engine.restart_asked());
    };
    is_refused(1);
    active(&engine, 10, CALL);
    active(&engine, 20, PUT);
    is_refused(2);
    active(&engine, 30, BOTH);
    let version = json!({"id": BOTH, "version": 2});
    does(&engine, 40, "studio.pause", version.clone());
    is_refused(3);
    does(&engine, 41, "studio.resume", version);
    leaves(&engine, 4, own_load());
}

/// It is decided once more when the old process ends, and by the new one on the owner's records.
#[test]
fn a_strategy_that_ends_before_its_day_begins_keeps_the_session_out() {
    let why = can_play(PlayedWith::Own, &Registry::default()).unwrap_err();
    let says = json!({"loaded": null, "not_loaded": why});
    let is_not_loaded = |temp: &Temp, restart| {
        let engine = begin(temp, restart);
        open_session(&engine);
        assert_eq!(player_of(&engine), says);
        assert!(folders(temp.0.path()).is_empty());
        engine.shutdown().unwrap();
    };
    let temp = Temp::new("own-ended");
    let engine = with_a_strategy(&temp);
    let archive = || does(&engine, 71, "studio.archive", json!({"id": BOTH}));
    leaves_while(&engine, &temp, (70, own_load()), archive);
    let restart = engine.shutdown_for_restart();
    assert!(matches!(restart, Restart::NotLoaded(_)), "{restart:?}");
    is_not_loaded(&temp, restart);

    let own = Load {
        runs: PlayedWith::Own,
        ..load()
    };
    day::ask(temp.0.path(), &own).unwrap();
    is_not_loaded(&temp, Restart::Load(own));
}

/// The plan of a run is its first own record. One of the owner's records has the id that it draws, so
/// it cannot be written. That is known before the owner's data is let go, so it is a normal start.
#[test]
fn a_run_whose_plan_cannot_be_written_is_a_normal_start() {
    let temp = Temp::new("own-no-plan");
    with_a_strategy(&temp).shutdown().unwrap();
    let records = Reader::open(&temp.0).unwrap().config_records().unwrap();
    let copied = Registry::of(&records).unwrap().copy_of_what_runs(records);
    let begin_of_day = text::read(SAMPLE_DAY).unwrap().messages[0].recv_ts;
    let mut ids = SeededIds::new(SEED);
    // The new record is copied too.
    ids.continue_at(copied.len() as u64 + 1);
    let journal = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
    let seq = journal.append(Record {
        event_id: EventId::draw(&mut ids, begin_of_day).unwrap(),
        idempotency_key: IdempotencyKey::of(b"another name"),
        event: Event::DefinitionRenamed(DefinitionRenamed {
            id: DefinitionId::Strategy(BOTH.parse().unwrap()),
            name: "Another name".to_owned(),
        }),
        ..copied.last().unwrap().clone()
    });
    journal.wait_durable(seq.unwrap()).unwrap();
    journal.shutdown().unwrap();
    drop(journal);

    let engine = start(&temp, 7, clock()).unwrap();
    leaves(&engine, 70, own_load());
    let restart = engine.shutdown_for_restart();
    assert!(matches!(restart, Restart::Load(_)), "{restart:?}");
    let before = content(temp.0.path());

    let engine = begin(&temp, restart);
    open_session(&engine);
    let says = player_of(&engine);
    assert_eq!(says["loaded"], Value::Null, "{says}");
    let problem = says["not_loaded"]["evidence"]["problem"].as_str().unwrap();
    let why = "the records of the run cannot begin: the scanners and strategies cannot be read: ";
    assert!(problem.starts_with(why), "{problem}");
    assert!(folders(temp.0.path()).is_empty());
    // It is the owner's own engine, with all that they have.
    assert_eq!(definitions(&engine).as_array().unwrap().len(), 6);
    engine.shutdown().unwrap();
    assert_eq!(content(temp.0.path()), before);
}

/// The versions of the settings come with all that a rollback brought back. The page of the owner
/// shows the history of the run, and an export is one of what the run has.
#[test]
fn a_day_is_played_with_the_settings_and_strategies_that_a_rollback_brought_back() {
    let temp = Temp::new("own-rolled-back");
    let engine = with_a_strategy(&temp);
    let draft = json!({"values": {"market.feed_stale_s": 25}});
    let draft = send(&engine, &command(64, "config.save_draft", draft));
    let hash = json!({"draft_hash": draft["draft_hash"]});
    does(&engine, 65, "config.apply", hash);
    applied(&engine, 66, SPY).unwrap();
    let back = json!({"version": 2, "values": {}, "base": 3});
    does(&engine, 67, "config.rollback", back);
    let queries = |engine: &Engine| {
        ["config.versions", "config.export"].map(|name| send(engine, &call(name, json!({}))))
    };
    let (of_owner, [versions, _]) = (definitions(&engine), queries(&engine));
    let causes = versions["versions"].as_array().unwrap().iter();
    let causes: Vec<_> = causes.map(|one| one["cause"].clone()).collect();
    assert_eq!(causes, ["ROLLBACK", "OWNER_EDIT", "OWNER_EDIT", "DEFAULTS"]);

    leaves(&engine, 70, own_load());
    let engine = begin(&temp, engine.shutdown_for_restart());
    open_session(&engine);
    assert_eq!(player_of(&engine)["loaded"]["runs"], "OWN");
    for one in definitions(&engine).as_array().unwrap() {
        assert!(of_owner.as_array().unwrap().contains(one), "{one}");
    }
    let section = json!({"section": "Instruments"});
    let settings = send(&engine, &call("config.section", section));
    assert_eq!(settings["values"]["market.feed_stale_s"], 20);
    let [of_run, exported] = queries(&engine);
    assert_eq!(of_run, versions);
    let bundle = exported["bundle"].as_str().unwrap();
    assert!(bundle.contains(BOTH), "{bundle}");
    // One that does not run was not copied, so the file does not name it.
    assert!(!bundle.contains(SPY_CALL), "{bundle}");
    let import = json!({"bundle": bundle, "values": {}});
    let refused = send(&engine, &command(71, "config.import", import));
    assert_eq!(code(&refused), "SESSION_LOADED");
}

/// 33 §3, also with what is copied.
#[test]
fn two_days_with_the_same_strategies_begin_with_the_same_records() {
    let temp = Temp::new("own-again");
    let mut engine = with_a_strategy(&temp);
    let mut runs = Vec::new();
    for n in [70, 80] {
        leaves(&engine, n, own_load());
        engine = begin(&temp, engine.shutdown_for_restart());
        open_session(&engine);
        let run = run_of(&temp);
        let records = || Reader::open(&run).unwrap().records_after(0).unwrap();
        // Both feeds have begun and are live, and the day stands still.
        let of_market = |it: &(u64, Record)| it.1.stream == Stream::Market;
        until(|| records().iter().filter(|it| of_market(it)).count() == 4);
        runs.push(records());
        leaves(&engine, n + 1, action("LEAVE"));
        engine = begin(&temp, engine.shutdown_for_restart());
        open_session(&engine);
    }
    assert_eq!(runs[0], runs[1]);
}
