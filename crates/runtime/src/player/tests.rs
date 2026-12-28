//! What the owner gets of a played day and what is left of it, on the engine as a host runs it.

mod own;
pub(crate) mod trades;

use super::*;
use crate::engine::tests::{
    LIMIT, NOW, Temp, call, clock, command, end_session, hand_a_record_over, id, in_the_market,
    load, loaded, modes_of, open_session, panic_in_the_market, record_an_account, record_an_owner,
    refused, send, start, stop_journal,
};
use crate::engine::{Engine, Starting, Subscription};
use crate::market_loop::day;
use crate::market_loop::tests::{FIRST, content, day, folders, logged, until};
use crate::memory_store::MemoryStore;
use crate::mode_controller::tests::next_seq;
use api::ops::player::is_served_while_played;
use api::ops::transport::Topic;
use api::ops::{Kind, OPERATIONS};
use intellect_core::event::{ConfigCause, EventType, Stream};
use intellect_core::id::SeededIds;
use intellect_core::time::{Clock, MonoNs, TsNs, VirtualClock};
use serde_json::{Value, json};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};
use storage::sql_for_tests::hold;

const SECOND: i64 = 1_000_000_000;
const HOUR: i64 = 3_600 * SECOND;
const IBKR: &str = "ibkr:paper:DU1234567";
const LEDGER: HaltCause = HaltCause::LedgerUnbalancedEntries;
const PASSWORD: &str = "correct horse battery";

fn control(engine: &Engine, n: u32, body: Value) -> Value {
    send(engine, &command(n, "player.control", body))
}

/// A LOAD or a LEAVE that the owner confirms (19 §4): the list is shown, and the second call has its
/// token and the number `n`.
fn confirmed(engine: &Engine, n: u32, body: Value) {
    let asked = control(engine, 500 + n, body.clone());
    assert_eq!(code(&asked), "STOP_NEEDS_CONFIRMATION", "{asked}");
    let mut body = body;
    body["token"] = asked["evidence"]["token"].clone();
    assert_eq!(control(engine, n, body), accepted(n));
}

/// The same, up to the end of the planned stop.
fn leaves(engine: &Engine, n: u32, body: Value) {
    confirmed(engine, n, body);
    assert!(engine.waits_for_stop());
    assert!(engine.restart_asked());
}

/// The same when this happens between the owner's word and the mark: the journal is slow, so the
/// stop still waits for a record.
fn leaves_while(
    engine: &Engine,
    temp: &Temp,
    (n, body): (u32, Value),
    meanwhile: impl FnOnce() + Send,
) {
    let held = hold(&temp.0).unwrap();
    hand_a_record_over(engine);
    confirmed(engine, n, body);
    let before = next_seq(modes_of(engine));
    thread::scope(|scope| {
        scope.spawn(meanwhile);
        until(|| next_seq(modes_of(engine)) != before);
        drop(held);
    });
}

/// The owner answers the question of a stop that does not finish. What still changes asks anew, and
/// then the owner answers the newer question.
fn quits_anyway(engine: &Engine, n: u32) {
    assert!(!engine.waits_for_stop());
    let answers = (n..n + 5).map(|n| {
        let system = next(&engine.subscribe(Topic::System).unwrap());
        let token = &system["data"]["stop"]["asked"]["token"];
        let body = json!({"answer": "QUIT_ANYWAY", "token": token});
        let answer = send(engine, &command(n, "system.answer_stop", body));
        (answer == accepted(n), answer)
    });
    let answers: Vec<_> = answers
        .take_while(|(is_accepted, _)| !is_accepted)
        .collect();
    assert!(answers.len() < 5, "{answers:?}");
    assert!(engine.waits_for_stop());
}

fn action(action: &str) -> Value {
    json!({"action": action})
}

/// The body of the LOAD that `engine::tests::load` is.
fn load_with(changed: &str, value: Value) -> Value {
    let mut body = json!({"action": "LOAD", "session": "sample-day", "start_capital": "25000",
        "runs": "SHIPPED"});
    body[changed] = value;
    body
}

fn the_load() -> Value {
    load_with("action", json!("LOAD"))
}

fn accepted(n: u32) -> Value {
    json!({"command_id": id(n)})
}

fn code(refusal: &Value) -> &str {
    refusal["reason_code"].as_str().unwrap_or_default()
}

/// An engine with an owner that plays nothing.
fn normal(temp: &Temp) -> Engine {
    record_an_owner(&temp.0);
    start(temp, 7, clock()).unwrap()
}

/// The next process, as its host starts it. Nobody is signed in.
fn begin(temp: &Temp, restart: Restart) -> Engine {
    begin_with(temp, restart, Arc::new(MemoryStore::default()))
}

/// The same with the keychain of the process before.
fn begin_with(temp: &Temp, restart: Restart, store: Arc<MemoryStore>) -> Engine {
    let lock = InstanceLock::take(&temp.0).unwrap();
    let (starting, ids) = (Starting::of(None), Box::new(SeededIds::new(7)));
    Engine::start_locked(lock, &starting, &temp.0, clock(), ids, store, restart).unwrap()
}

/// What the topic `player` says first.
fn player_of(engine: &Engine) -> Value {
    next(&engine.subscribe(Topic::Player).unwrap())["data"].take()
}

/// The next message, which has to come.
fn next(subscription: &Subscription) -> Value {
    let message = subscription.messages.recv_timeout(LIMIT).unwrap();
    serde_json::from_str(&message).unwrap()
}

/// A record is lost, which halts the platform.
fn halt(engine: &Engine) {
    stop_journal(engine);
    let draft = json!({"values": {"backups.keep": 15}});
    let draft = send(engine, &command(90, "config.save_draft", draft));
    let body = json!({"draft_hash": draft["draft_hash"]});
    let applied = send(engine, &command(91, "config.apply", body));
    assert_eq!(code(&applied), "HALTED_RESUME_REQUIRED");
}

/// The data directory of the only run on this one, while it is played.
fn run_of(temp: &Temp) -> DataDir {
    let folders = folders(temp.0.path());
    let [folder] = &folders[..] else {
        panic!("not one run: {folders:?}");
    };
    DataDir::open(Some(folder)).unwrap()
}

#[test]
fn t_api_139_the_sample_day_is_the_only_session_that_can_be_played() {
    let temp = Temp::new("player-sessions");
    let engine = normal(&temp);
    let found = send(&engine, &call("player.sessions", json!({})));
    let sample_day = json!({"session": "sample-day", "kind": "SYNTHETIC", "date": "20270310"});
    assert_eq!(found, json!({"sessions": [sample_day]}));
}

/// Each refusal has what the owner needs to go on, and none of them ends the engine.
#[test]
fn t_api_140_a_session_that_cannot_be_played_is_refused() {
    let temp = Temp::new("player-refused");
    let engine = normal(&temp);
    let mut number = 0;
    let mut refused = |body: Value| {
        number += 1;
        let refusal = control(&engine, number, body.clone());
        // The key keeps its answer.
        assert_eq!(control(&engine, number, body), refusal);
        assert!(!engine.restart_asked());
        (code(&refusal).to_owned(), refusal["evidence"].clone())
    };
    let unknown = refused(load_with("session", json!("sample-day-2")));
    let evidence = json!({"kind": "session", "id": "sample-day-2"});
    assert_eq!(unknown, ("UNKNOWN_ID".to_owned(), evidence));
    let (code_of_own, evidence) = refused(load_with("runs", json!("OWN")));
    assert_eq!(
        (&*code_of_own, &evidence["field"]),
        ("INVALID_SHAPE", &json!("runs"))
    );
    // So much would leave the arithmetic of a day no room.
    let too_much = json!("9".repeat(29));
    for capital in [json!("0"), json!("-1"), too_much, Value::Null] {
        let (code, _) = refused(load_with("start_capital", capital));
        assert_eq!(code, "INVALID_SHAPE");
    }
    record_an_account(&engine, IBKR);
    let (code, evidence) = refused(the_load());
    let blocking = "ibkr:paper:••••4567: what is open there is not known";
    assert_eq!(code, "REPLAY_NOT_FLAT");
    assert_eq!(evidence, json!({"blocking": [blocking]}));
    halt(&engine);
    let (code, evidence) = refused(the_load());
    assert_eq!(code, "HALTED_RESUME_REQUIRED");
    assert_eq!(evidence, json!({"halt_reason": "journal_append_failures"}));
}

/// Only a LOAD is possible without a session, and a locked app may not even do that.
#[test]
fn t_api_140_without_a_session_there_is_nothing_to_play_or_to_leave() {
    let temp = Temp::new("player-nothing");
    let engine = normal(&temp);
    for (number, name) in (1..).zip(["PLAY", "PAUSE", "STEP", "LEAVE"]) {
        let refusal = control(&engine, number, action(name));
        assert_eq!(code(&refusal), "NOT_SIMULATOR_MODE");
        assert_eq!(refusal["evidence"], json!({"action": name}));
    }
    end_session(&engine);
    for (number, body) in (5..).zip([the_load(), action("LEAVE")]) {
        assert_eq!(code(&control(&engine, number, body)), "NOT_LOGGED_IN");
    }
    assert!(!engine.restart_asked());
    assert_eq!(engine.shutdown_for_restart(), Restart::Normal);
}

#[test]
fn t_api_140_a_load_is_accepted_once_and_asks_for_a_restart() {
    let temp = Temp::new("player-accepted");
    let engine = normal(&temp);
    // A record is on its way, so the stop waits a little.
    let held = hold(&temp.0).unwrap();
    hand_a_record_over(&engine);
    confirmed(&engine, 1, the_load());
    // The same key in another envelope.
    let again = json!({"command_id": id(2), "idempotency_key": format!("{:064x}", 1),
        "body": the_load()});
    assert_eq!(send(&engine, &call("player.control", again)), accepted(1));
    // Another one would come too late: this process ends for the first.
    let another = control(&engine, 3, the_load());
    assert_eq!(code(&another), "PLATFORM_STOPPING");
    assert!(!engine.restart_asked());
    drop(held);
    assert!(engine.waits_for_stop() && engine.restart_asked());
    assert_eq!(engine.shutdown_for_restart(), Restart::Load(load()));
}

/// 33 §5, point 1, and 25 §2: the first session that is loaded ends the first run.
#[test]
fn whether_a_session_is_loaded_is_decided_when_the_old_process_ends() {
    for (name, why) in [
        ("flat", None),
        ("linked", are_flat(&[IBKR.parse().unwrap()]).err()),
        (
            "no-journal",
            Some(halted_by(HaltCause::JournalAppendFailures)),
        ),
        ("halted", Some(halted_by(LEDGER))),
    ] {
        let temp = Temp::new(&format!("player-second-{name}"));
        record_an_owner(&temp.0);
        let clock = clock();
        let engine = start(&temp, 7, clock.clone()).unwrap();
        let load = (1, the_load());
        match name {
            "linked" => leaves_while(&engine, &temp, load, || record_an_account(&engine, IBKR)),
            "no-journal" => leaves_while(&engine, &temp, load, || stop_journal(&engine)),
            "halted" => leaves_while(&engine, &temp, load, || modes_of(&engine).halt(LEDGER)),
            _ => leaves(&engine, 1, the_load()),
        }
        if ["no-journal", "halted"].contains(&name) {
            // A halt that is new does not let the stop finish by itself.
            clock.set(TsNs(NOW + 30 * SECOND), MonoNs(5 + 30 * SECOND));
            quits_anyway(&engine, 2);
        }
        let mut restart = None;
        let lines = logged(|| restart = Some(engine.shutdown_for_restart()));
        let warnings = lines.iter().filter(|line| line.starts_with("WARN"));
        let warnings: Vec<_> = warnings.collect();
        let restart = restart.unwrap();
        let reader = Reader::open(&temp.0).unwrap();
        assert_eq!(reader.first_run_ended().unwrap(), why.is_none(), "{name}");
        drop(reader);
        let Some(why) = why else {
            let expected = Restart::Load(crate::engine::tests::load());
            assert_eq!((restart, warnings.len()), (expected, 0));
            continue;
        };
        let why = Refusal::from(why);
        let start = "WARN the session sample-day is not loaded, and the app starts normally: ";
        assert_eq!(warnings, [&format!("{start}{why}")], "{name}");
        // The next process starts normally and says why, for as long as it runs.
        assert!(matches!(restart, Restart::NotLoaded(_)), "{restart:?}");
        let engine = begin(&temp, restart);
        open_session(&engine);
        let says = json!({"loaded": null, "not_loaded": why});
        assert_eq!(player_of(&engine), says, "{name}");
        engine.shutdown().unwrap();
        // One that was not told says nothing: it is stored nowhere.
        let engine = begin(&temp, Restart::Normal);
        open_session(&engine);
        assert_eq!(player_of(&engine), json!({"loaded": null}), "{name}");
    }
}

/// The word for the next process is there before the mark, and the mark does not become durable.
#[test]
fn t_fsm_322_a_load_that_the_owner_takes_back_leaves_no_word_for_the_next_start() {
    let temp = Temp::new("player-stays");
    let (engine, clock) = second(&temp);
    let held = hold(&temp.0).unwrap();
    asks_behind_the_mark(&engine, &temp, &clock);
    let keep = json!({"answer": "KEEP_RUNNING"});
    let kept = send(&engine, &command(3, "system.answer_stop", keep));
    assert_eq!(kept, accepted(3));
    assert!(folders(temp.0.path()).is_empty());
    assert!(!engine.restart_asked());
    drop(held);
}

/// The word is good for a short time only, and the owner can let the question wait.
#[test]
fn t_fsm_320_a_load_that_the_owner_ends_later_leaves_its_word_anew() {
    let temp = Temp::new("player-late");
    let (engine, clock) = second(&temp);
    let held = hold(&temp.0).unwrap();
    asks_behind_the_mark(&engine, &temp, &clock);
    // The mark becomes durable while nobody answers, and the word gets old.
    drop(held);
    let modes = modes_of(&engine);
    until(|| modes.waits_behind().is_none());
    fs::remove_dir(&folders(temp.0.path())[0]).unwrap();
    quits_anyway(&engine, 3);
    assert_eq!(folders(temp.0.path()).len(), 1);
    let restart = engine.shutdown_for_restart();
    assert!(matches!(restart, Restart::Load(_)), "{restart:?}");
}

/// An engine whose first run has ended, so that a LOAD has no record to wait for.
fn second(temp: &Temp) -> (Engine, Arc<VirtualClock>) {
    record_an_owner(&temp.0);
    let engine = start(temp, 7, clock()).unwrap();
    leaves(&engine, 1, the_load());
    engine.shutdown_for_restart();
    drop(engine);
    let clock = clock();
    let engine = start(temp, 8, Arc::clone(&clock)).unwrap();
    assert!(folders(temp.0.path()).is_empty());
    (engine, clock)
}

/// A LOAD whose mark waits for the journal, until the owner is asked.
fn asks_behind_the_mark(engine: &Engine, temp: &Temp, clock: &VirtualClock) {
    confirmed(engine, 2, the_load());
    until(|| folders(temp.0.path()).len() == 1);
    for seconds in [6, 40] {
        clock.set(TsNs(NOW + seconds * SECOND), MonoNs(5 + seconds * SECOND));
        thread::sleep(Duration::from_millis(300));
    }
    assert!(!engine.waits_for_stop());
}

/// 19 §4: it stands until the next LOAD.
#[test]
fn t_api_167_why_a_session_is_not_loaded_stands_until_the_next_load() {
    let temp = Temp::new("player-not-loaded");
    record_an_owner(&temp.0);
    let why = Refusal::unknown_id("session", "a \"day\" — 日本".to_owned());
    let engine = begin(&temp, Restart::NotLoaded(json!(why).to_string()));
    open_session(&engine);
    let player = engine.subscribe(Topic::Player).unwrap();
    let says = json!({"loaded": null, "not_loaded": why});
    assert_eq!(next(&player)["data"], says);
    // What is no LOAD changes nothing.
    assert_eq!(
        code(&control(&engine, 1, action("PLAY"))),
        "NOT_SIMULATOR_MODE"
    );
    assert!(player.messages.try_recv().is_err());
    // The answer of this one says itself why.
    let another = load_with("session", json!("another"));
    assert_eq!(code(&control(&engine, 2, another)), "UNKNOWN_ID");
    assert_eq!(next(&player)["data"], json!({"loaded": null}));
}

/// A file stands where the folder should be.
#[test]
fn a_folder_that_cannot_be_made_is_named_as_that_of_the_run() {
    let temp = Temp::new("player-place");
    let file = temp.0.path().join("a-file");
    fs::write(&file, "").unwrap();
    let error = DataDir::open(Some(&file)).unwrap_err();
    let shown = NotLoaded::Place(error).shown("sample-day");
    let problem = json!(shown)["evidence"]["problem"].clone();
    let start = "the folder of the run cannot be used: cannot create the data directory \"";
    assert!(problem.as_str().unwrap().starts_with(start), "{problem}");
}

/// The text came through the arguments of the process, and any program can give them.
#[test]
fn a_reason_that_cannot_be_read_is_a_normal_start_with_a_line_in_the_log() {
    let temp = Temp::new("player-unreadable");
    record_an_owner(&temp.0);
    for wrong in [
        "",
        "why",
        r#"{"reason_code":"MADE_UP","message":"","evidence":{}}"#,
    ] {
        let mut engine = None;
        let not_loaded = Restart::NotLoaded(wrong.to_owned());
        let lines = logged(|| engine = Some(begin(&temp, not_loaded)));
        let start = "WARN why the session is not loaded cannot be read: ";
        assert!(lines.iter().any(|line| line.starts_with(start)), "{wrong}");
        let engine = engine.unwrap();
        open_session(&engine);
        assert_eq!(player_of(&engine), json!({"loaded": null}), "{wrong}");
    }
}

/// The first run ends once.
#[test]
fn a_later_load_makes_no_other_record() {
    let temp = Temp::new("player-later");
    let mut engine = normal(&temp);
    for number in 1..=2 {
        leaves(&engine, number, the_load());
        assert!(matches!(engine.shutdown_for_restart(), Restart::Load(_)));
        engine = start(&temp, 7, clock()).unwrap();
    }
    let mut records = Reader::open(&temp.0).unwrap().records_after(0).unwrap();
    // An alert is written beside the other records, so its place is not fixed.
    records.retain(|(_, record)| record.event.event_type() != EventType::AlertIntentCreated);
    let kinds = records.iter().map(|(_, record)| record.event.event_type());
    // What wrote the owner ended without a mark, and the first start says so. The mark of each
    // planned stop is its last record.
    let expected = [
        EventType::OwnerProfileChanged,
        EventType::ModeChanged,
        EventType::ConfigVersionApplied,
        EventType::OwnerProfileChanged,
        EventType::ModeChanged,
        EventType::ModeChanged,
    ];
    assert_eq!(kinds.collect::<Vec<_>>(), expected);
    // It is found under the key of the first LOAD.
    let mut key = [0; 32];
    key[31] = 1;
    assert_eq!(
        records[3].1.idempotency_key,
        IdempotencyKey::from_bytes(key)
    );
}

/// Every operation that this build serves is decided about. The session comes before all that.
#[test]
fn what_would_change_the_data_of_the_owner_is_refused_while_a_day_is_played() {
    let temp = Temp::new("player-operations");
    let engine = loaded(day(FIRST), &temp, clock());
    let session_loaded = |operation: &str| {
        let evidence = [("operation", operation), ("session", "sample-day")];
        let text = |(name, value): (_, &str)| (name, EvidenceValue::Text(value.to_owned()));
        json!(Refusal::from(Reason::new(
            ReasonCode::SessionLoaded,
            evidence.map(text)
        )))
    };
    let wrong = || Refusal::invalid_shape("request", "why");
    let mut count = 0;
    for operation in OPERATIONS {
        let name = operation.name;
        let answer = send(&engine, &call(name, json!([])));
        // The host found the shape wrong before it called the engine.
        let from_host = refused(engine.refuse(name, wrong()));
        if is_served_while_played(operation, None) {
            assert_eq!(code(&answer), "INVALID_SHAPE", "{name}");
            assert_eq!(from_host, json!(wrong()), "{name}");
        } else {
            assert_eq!(operation.kind, Kind::Command, "{name}");
            assert_eq!([&answer, &from_host], [&session_loaded(name); 2], "{name}");
            count += 1;
        }
    }
    // The settings, what makes an owner and ends their first run, Dry Run and Resume, what changes
    // the sign-in of an owner, and what changes, previews or applies a scanner or a strategy in the
    // Studio. The app can be ended.
    assert_eq!(count, 10 + 3 + 12);
    // The accounts and the safety state are read only by a normal start, so the owner leaves first.
    let another = control(&engine, 1, the_load());
    assert_eq!(another, session_loaded("player.control"));
    assert!(!engine.restart_asked());
    end_session(&engine);
    for operation in OPERATIONS {
        let name = operation.name;
        let expected = if operation.while_locked && name != "player.control" {
            if is_served_while_played(operation, None) {
                "INVALID_SHAPE"
            } else {
                "SESSION_LOADED"
            }
        } else {
            "NOT_LOGGED_IN"
        };
        assert_eq!(
            code(&send(&engine, &call(name, json!([])))),
            expected,
            "{name}"
        );
    }
}

/// 33 §5, point 4: an owner who has forgotten the password gets out of a session.
#[test]
fn t_api_140_a_locked_app_can_leave_a_session_and_do_nothing_else_with_it() {
    let temp = Temp::new("player-locked");
    let engine = loaded(day(FIRST), &temp, clock());
    end_session(&engine);
    for (number, name) in (1..).zip(["PLAY", "PAUSE", "STEP"]) {
        assert_eq!(
            code(&control(&engine, number, action(name))),
            "NOT_LOGGED_IN"
        );
    }
    assert_eq!(code(&control(&engine, 4, the_load())), "NOT_LOGGED_IN");
    assert!(!engine.restart_asked());
    leaves(&engine, 5, action("LEAVE"));
    assert_eq!(engine.shutdown_for_restart(), Restart::Normal);
}

/// The day stands still until the owner plays it, and once they leave it.
#[test]
fn t_api_167_the_player_says_where_the_day_is_and_whether_it_goes_on() {
    let text = format!("{FIRST}\n01 SPX 5991\n03 SPX 5992\n03 VIX 17");
    let temp = Temp::new("player-state");
    let clock = clock();
    let engine = loaded(day(&text), &temp, clock.clone());
    let wait = |ms: i64| {
        let (now, mono) = (clock.ts_ns().0, clock.mono_ns().0);
        let gone = ms * 1_000_000;
        clock.set(TsNs(now + gone), MonoNs(mono + gone));
        in_the_market(&engine, |_| ());
    };
    let player = engine.subscribe(Topic::Player).unwrap();
    // The last message is that of 09:29:03.
    let over = |time: &str| time >= "09:29:03";
    let state = |time: &str, playing: bool| {
        json!({"loaded": {
            "session": "sample-day",
            "kind": "SYNTHETIC",
            "date": "20270310",
            "start_capital": "25000.00",
            "runs": "SHIPPED",
            "position": format!("2027-03-10T{time}-05:00"),
            "playing": playing,
            "over": over(time),
            "broker_unwatched": false,
        }})
    };
    let mut seq = 0;
    let mut says = |time: &str, playing: bool| {
        let kind = if seq == 0 { "snapshot" } else { "delta" };
        let message = next(&player);
        assert_eq!(
            (&message["kind"], &message["seq"]),
            (&json!(kind), &json!(seq))
        );
        assert_eq!(message["data"], state(time, playing));
        seq += 1;
    };
    let nothing_more = || assert!(player.messages.try_recv().is_err());
    says("09:29:00.000", false);
    wait(60_000);
    nothing_more();
    assert_eq!(control(&engine, 1, action("PLAY")), accepted(1));
    says("09:29:00.000", true);
    // It says each second and not each tick.
    wait(900);
    nothing_more();
    wait(600);
    says("09:29:01.000", true);
    // A second PLAY does not begin anew.
    assert_eq!(control(&engine, 2, action("PLAY")), accepted(2));
    nothing_more();
    assert_eq!(control(&engine, 3, action("PAUSE")), accepted(3));
    says("09:29:01.500", false);
    wait(60_000);
    nothing_more();
    // To the next moment that has a message, with all that it has.
    assert_eq!(control(&engine, 4, action("STEP")), accepted(4));
    says("09:29:03.000", false);
    let quotes = json!({"symbols": ["SPX", "VIX"]});
    let quotes = send(&engine, &call("market.quotes", quotes));
    let last = |at: usize| quotes["quotes"][at]["last"].clone();
    assert_eq!([last(0), last(1)], ["5992.00", "17.00"]);
    // Behind the last one its time goes on by a second.
    assert_eq!(control(&engine, 5, action("STEP")), accepted(5));
    says("09:29:04.000", false);
    // A step of a day that plays also stops it.
    assert_eq!(control(&engine, 6, action("PLAY")), accepted(6));
    says("09:29:04.000", true);
    assert_eq!(control(&engine, 7, action("STEP")), accepted(7));
    says("09:29:05.000", false);
    // The key was used, so the day does not move.
    assert_eq!(control(&engine, 7, action("STEP")), accepted(7));
    nothing_more();
    assert_eq!(control(&engine, 8, action("PLAY")), accepted(8));
    says("09:29:05.000", true);
    leaves(&engine, 9, action("LEAVE"));
    says("09:29:05.000", false);
    wait(60_000);
    nothing_more();
}

/// The page says so, because the clock of the day goes on behind its last message.
#[test]
fn t_api_167_a_day_that_plays_is_over_with_its_last_message() {
    let temp = Temp::new("player-over");
    let clock = clock();
    let engine = loaded(day(&format!("{FIRST}\n02 SPX 5991")), &temp, clock.clone());
    let player = engine.subscribe(Topic::Player).unwrap();
    let play_for = |ms: i64| {
        let gone = ms * 1_000_000;
        let (now, mono) = (clock.ts_ns().0 + gone, clock.mono_ns().0 + gone);
        clock.set(TsNs(now), MonoNs(mono));
        in_the_market(&engine, |_| ());
        player.messages.try_iter().last().map(|message| {
            let message: Value = serde_json::from_str(&message).unwrap();
            message["data"]["loaded"]["over"].clone()
        })
    };
    assert_eq!(play_for(0), Some(json!(false)));
    assert_eq!(control(&engine, 1, action("PLAY")), accepted(1));
    assert_eq!(play_for(1_999), Some(json!(false)));
    assert_eq!(play_for(1), Some(json!(true)));
    assert_eq!(play_for(60_000), Some(json!(true)));
    // Nobody knows after a fault whether it was over, and it does not go on.
    let of_loaded = |field: &str| player_of(&engine)["loaded"][field].clone();
    assert_eq!(of_loaded("playing"), true);
    panic_in_the_market(&engine);
    assert_eq!([of_loaded("playing"), of_loaded("over")], [false, false]);
}

/// Any program can leave the word of a LOAD, and the accounts can change after the last look of the
/// old process. So the new one looks for itself.
#[test]
fn a_session_is_not_played_beside_an_account_that_may_hold_something() {
    let temp = Temp::new("player-forged");
    let engine = normal(&temp);
    record_an_account(&engine, IBKR);
    engine.shutdown().unwrap();
    day::ask(temp.0.path(), &load()).unwrap();
    let engine = begin(&temp, Restart::Load(load()));
    open_session(&engine);
    let why = are_flat(&[IBKR.parse().unwrap()]).unwrap_err();
    let says = json!({"loaded": null, "not_loaded": Refusal::from(why)});
    assert_eq!(player_of(&engine), says);
    assert!(folders(temp.0.path()).is_empty());
}

/// 33 §5, point 1. The halt is older than both processes, and only the journal knows it.
#[test]
fn t_fsm_096_no_session_is_loaded_under_a_halt_from_before_the_restart() {
    let temp = Temp::new("player-halted");
    let store = Arc::new(MemoryStore::default());
    let next_one = |restart| {
        let engine = begin_with(&temp, restart, store.clone());
        open_session(&engine);
        engine
    };
    let engine = next_one(Restart::Normal);
    let new = json!({"password": PASSWORD, "password_again": PASSWORD});
    send(&engine, &command(1, "owner.create", new));
    // The first of the two is named.
    for cause in [LEDGER, HaltCause::DatabaseIntegrity] {
        modes_of(&engine).halt(cause);
    }
    engine.shutdown().unwrap();

    let why = json!(Refusal::from(halted_by(LEDGER)));
    let engine = next_one(Restart::Normal);
    assert_eq!(control(&engine, 2, the_load()), why);
    assert!(!engine.restart_asked());
    engine.shutdown().unwrap();

    day::ask(temp.0.path(), &load()).unwrap();
    let engine = next_one(Restart::Load(load()));
    assert_eq!(
        player_of(&engine),
        json!({"loaded": null, "not_loaded": why})
    );
    assert!(folders(temp.0.path()).is_empty());

    let resume = json!({"reauth": {"password": PASSWORD}});
    let resumed = send(&engine, &command(3, "safety.resume", resume));
    assert_eq!(resumed, accepted(3));
    leaves(&engine, 4, the_load());
    let engine = next_one(engine.shutdown_for_restart());
    assert!(player_of(&engine)["loaded"].is_object());
}

/// Nobody knows then whether the platform is halted.
#[test]
fn t_fsm_096_no_session_is_loaded_when_the_modes_cannot_be_read() {
    let temp = Temp::new("player-no-modes");
    record_an_owner(&temp.0);
    let session = Session::named("sample-day").unwrap();
    let prepare = || {
        let lock = InstanceLock::take(&temp.0).unwrap();
        Prepared::new(load(), session, &temp.0, &lock)
    };
    // The folder stays as long as the bar store is open in it, whatever else has gone before.
    let (prepared, bars) = prepare().unwrap();
    let folder = folders(temp.0.path());
    assert_eq!(folder, [prepared.folder.path()]);
    drop(prepared);
    assert_eq!(folders(temp.0.path()), folder);
    drop(bars);
    assert!(folders(temp.0.path()).is_empty());
    let held = hold(&temp.0).unwrap();
    held.write("DROP TABLE mode_state").unwrap();
    let found = prepare().err().unwrap();
    assert!(matches!(found, NotLoaded::NotRead(_)), "{found}");
    assert!(folders(temp.0.path()).is_empty());
}

/// 33 §5, point 3: what the owner has set is not what a run begins with, and what happens in the
/// run is not what the owner finds afterwards.
#[test]
fn t_api_140_a_run_is_on_paper_and_the_simulator_and_the_modes_of_the_owner_come_back() {
    let temp = Temp::new("player-modes");
    let mode_of = |engine: &Engine| send(engine, &call("mode.get", json!({})));
    let of_a_run = json!({
        "environment": "paper",
        "dry_run": {"paper": true, "live": true},
        "manual_route": {"paper": "SIM", "live": "SIM"},
        "kill_switch": false,
        "automated_book": "DRY",
    });
    let kill_switch = |engine: &Engine, n, engaged| {
        let body = json!({"engaged": engaged, "confirm": true});
        let answer = send(engine, &command(n, "mode.set_kill_switch", body));
        assert_eq!(answer, accepted(n));
    };
    let engine = normal(&temp);
    // Paper goes to the account until the first run ends, which the LOAD does.
    assert_eq!(mode_of(&engine)["dry_run"]["paper"], false);
    kill_switch(&engine, 1, true);
    leaves(&engine, 2, the_load());
    let restart = engine.shutdown_for_restart();
    // The first run ended there, so this is what the owner's journal says from now on.
    let mut of_the_owner = of_a_run.clone();
    of_the_owner["kill_switch"] = json!(true);

    let engine = begin(&temp, restart);
    open_session(&engine);
    assert_eq!(mode_of(&engine), of_a_run);
    kill_switch(&engine, 3, true);
    kill_switch(&engine, 4, false);
    modes_of(&engine).halt(LEDGER);
    leaves(&engine, 5, action("LEAVE"));
    let restart = engine.shutdown_for_restart();
    assert_eq!(restart, Restart::Normal);

    let engine = begin(&temp, restart);
    open_session(&engine);
    assert_eq!(mode_of(&engine), of_the_owner);
    let safety = send(&engine, &call("safety.state", json!({})));
    assert_eq!(safety["halt"], Value::Null);
}

/// The new process does not play a day on data of which nobody knows how it was left.
#[test]
fn a_process_that_did_not_end_well_loads_no_session() {
    let temp = Temp::new("player-not-ended");
    let engine = normal(&temp);
    panic_in_the_market(&engine);
    leaves(&engine, 1, the_load());
    let Restart::NotLoaded(why) = engine.shutdown_for_restart() else {
        panic!("it is loaded");
    };
    let why: Value = serde_json::from_str(&why).unwrap();
    let problem = why["evidence"]["problem"].as_str().unwrap();
    let start = "Intellect did not end well: ";
    assert!(problem.starts_with(start), "{problem}");
}

/// 33 §3 and §5: what the owner typed stands beside the records, and the day runs on paper with the
/// shipped settings, whatever the owner has set.
#[test]
fn a_run_has_its_own_records_and_the_shipped_settings() {
    let temp = Temp::new("player-run");
    let engine = normal(&temp);
    let draft = json!({"values": {"market.feed_stale_s": 20}});
    let draft = send(&engine, &command(1, "config.save_draft", draft));
    let body = json!({"draft_hash": draft["draft_hash"]});
    assert_eq!(
        send(&engine, &command(2, "config.apply", body)),
        accepted(2)
    );
    engine.shutdown().unwrap();

    let engine = loaded(SAMPLE_DAY, &temp, clock());
    let run = run_of(&temp);
    let names = fs::read_dir(run.path()).unwrap();
    let names = names.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = names.filter(|name| !name.contains("-wal")).collect();
    names.retain(|name| !name.contains("-shm"));
    names.sort();
    // The copy of the owner's database is gone.
    let expected = [
        "alerts",
        "emergency.log",
        "instance.lock",
        "intellect.db",
        "market.db",
        "recordings",
        "run.json",
    ];
    assert_eq!(names, expected);
    let noted = fs::read(run.path().join("run.json")).unwrap();
    let noted: Value = serde_json::from_slice(&noted).unwrap();
    let sum = SAMPLE_DAY.trim_end().rsplit_once("sha256 ").unwrap().1;
    let expected = json!({
        "session": "sample-day", "sha256": sum, "start_capital": "25000.00", "currency": "USD",
        "runs": "SHIPPED", "seed": SEED, "build": null, "simulates": "ibkr", "is_measured": false,
    });
    assert_eq!(noted, expected);
    let section = json!({"section": "Instruments"});
    let shipped = send(&engine, &call("config.section", section));
    assert_eq!(shipped["values"]["market.feed_stale_s"], 15);
    // No record names a mode, so nothing of the owner's is taken over.
    let records = the_first_records(&run);
    let (first, others) = records.split_first().unwrap();
    let intellect_core::event::Event::ConfigVersionApplied(applied) = &first.event else {
        panic!("no settings: {first:?}");
    };
    assert_eq!((applied.number, applied.cause), (1, ConfigCause::Defaults));
    let is_of = |stream| others.iter().filter(move |record| record.stream == stream);
    assert_eq!(is_of(Stream::Market).count(), 4);
    // The venue is signed in and has answered nothing yet.
    let states = is_of(Stream::System).map(|record| match &record.event {
        intellect_core::event::Event::VenueStateChanged(it) => it.state.to_string(),
        other => panic!("{other:?}"),
    });
    let states: Vec<_> = states.collect();
    assert_eq!(states, ["CONNECTING", "AUTHENTICATED", "SYNCING"]);
    // What the shipped strategies make when they are put into use.
    assert_eq!(is_of(Stream::Config).count(), others.len() - 7);
}

/// The settings, the strategies, the connection to the venue, and that each of the two feeds has
/// begun and is live. The day stands still then.
fn the_first_records(run: &DataDir) -> Vec<intellect_core::event::Record> {
    let found = || Reader::open(run).unwrap().records_after(0).unwrap();
    until(|| {
        let of_a_feed = |record: &intellect_core::event::Record| record.stream == Stream::Market;
        found().iter().filter(|(_, it)| of_a_feed(it)).count() == 4
    });
    found().into_iter().map(|(_, record)| record).collect()
}

/// 33 §3: the same session gives the same journal, whatever the computer's own clock says.
#[test]
fn two_runs_of_a_day_begin_with_the_same_records() {
    let records = |name: &str, clock| {
        let temp = Temp::new(name);
        let _engine = loaded(SAMPLE_DAY, &temp, clock);
        the_first_records(&run_of(&temp))
    };
    let later = VirtualClock::new(TsNs(NOW + 24 * HOUR), MonoNs(9));
    let again = records("player-again", Arc::new(later));
    assert_eq!(records("player-once", clock()), again);
}

/// 33 §5, point 2, on the files, with a real sign-in. The whole folder is compared.
#[test]
fn a_played_day_leaves_every_file_of_the_owner_as_it_was() {
    let temp = Temp::new("player-files");
    let (clock, store) = (clock(), Arc::new(MemoryStore::default()));
    let begin = |restart| {
        let lock = InstanceLock::take(&temp.0).unwrap();
        let (starting, ids) = (Starting::of(None), Box::new(SeededIds::new(7)));
        let (clock, store) = (clock.clone(), store.clone());
        Engine::start_locked(lock, &starting, &temp.0, clock, ids, store, restart).unwrap()
    };
    let password = "correct horse battery";
    let engine = begin(Restart::Normal);
    let new = json!({"password": password, "password_again": password});
    let created = send(&engine, &command(1, "owner.create", new));
    assert!(created["recovery_code"].is_string(), "{created}");
    // No run may even read these, so what they hold makes no difference to it.
    fs::write(temp.0.market_db(), "the bars of the owner").unwrap();
    leaves(&engine, 2, the_load());
    let restart = engine.shutdown_for_restart();
    let emergency = temp.0.path().join("emergency.log");
    let laid_out = fs::read(&emergency).unwrap();
    fs::write(&emergency, "the last words").unwrap();
    let before = content(temp.0.path());

    let engine = begin(restart);
    let status = send(&engine, &call("system.status", json!({})));
    assert_eq!(status["owner"]["state"], "PRESENT", "{status}");
    // The run has its own folder, and the owner is asked for their password like at every start.
    let folder = run_of(&temp);
    assert_eq!(code(&control(&engine, 3, action("PLAY"))), "NOT_LOGGED_IN");
    let login = |n, password: &str| {
        send(
            &engine,
            &command(n, "session.login", json!({"password": password})),
        )
    };
    assert_eq!(code(&login(4, "another one")), "SIGN_IN_REFUSED");
    let signed_in = login(5, password);
    assert_eq!(signed_in["command_id"], id(5), "{signed_in}");
    assert_eq!(signed_in["recovery_code"], Value::Null);
    let events = engine.subscribe(Topic::Events).unwrap();
    assert_eq!(control(&engine, 6, action("PLAY")), accepted(6));
    let draft = json!({"values": {"backups.keep": 15}});
    let refused = send(&engine, &command(7, "config.save_draft", draft));
    assert_eq!(code(&refused), "SESSION_LOADED");
    // To the end of the day and beyond, when every feed is lost.
    clock.set(TsNs(NOW + 7 * HOUR), MonoNs(5 + 7 * HOUR));
    let health = send(&engine, &call("market.feed_health", json!({})));
    assert_eq!(health["instruments"][0]["quality"], "DOWN");
    let mut last = next(&events);
    while last["data"]["facts"][3]["value"]["value"] != "DOWN" {
        last = next(&events);
    }
    // Nothing asks for a confirmation at that time of the run.
    assert_eq!(control(&engine, 8, action("LEAVE")), accepted(8));
    assert_eq!(engine.shutdown_for_restart(), Restart::Normal);
    assert_eq!(content(temp.0.path()), before);
    until(|| !folder.path().exists());

    // The next start goes on where the owner was. It is not the sign-in of the run. It reads the
    // emergency log, so that has to be a whole one again.
    fs::write(&emergency, laid_out).unwrap();
    let before = content(temp.0.path());
    let engine = begin(Restart::Normal);
    let normal = send(&engine, &command(9, "player.control", action("PLAY")));
    assert_eq!(code(&normal), "NOT_LOGGED_IN");
    engine.shutdown().unwrap();
    assert_eq!(content(temp.0.path()), before);
}

/// Whatever is wrong with a session, the owner gets their app. They read why in the log, and
/// nothing of the run is left.
#[test]
fn a_session_that_cannot_begin_is_a_normal_start() {
    let changed = SAMPLE_DAY.replacen("SPX 5989.82", "SPX 5989.83", 1);
    let session = |text: &str| Session {
        text: Box::leak(text.to_owned().into_boxed_str()),
        ..Session::named("sample-day").unwrap()
    };
    let of_file = "the session file cannot be read: ";
    let no_file = format!("{of_file}the file is no session file of version 1");
    let wrong_sum = format!("{of_file}the checksum of the session file is wrong");
    for (name, has_owner, text, why) in [
        (
            "no-owner",
            false,
            SAMPLE_DAY,
            "there is no owner who could sign in",
        ),
        ("no-file", true, "", &no_file),
        ("changed", true, &changed, &wrong_sum),
    ] {
        let temp = Temp::new(&format!("player-{name}"));
        if has_owner {
            record_an_owner(&temp.0);
        } else {
            start(&temp, 7, clock()).unwrap().shutdown().unwrap();
        }
        let mut engine = None;
        let lines = logged(|| {
            let (ids, store) = (
                Box::new(SeededIds::new(7)),
                Arc::new(MemoryStore::default()),
            );
            let (lock, starting) = (InstanceLock::take(&temp.0).unwrap(), Starting::of(None));
            let begin = Begin::Play(load(), session(text));
            let started = Engine::start_with(lock, &starting, begin, &temp.0, clock(), ids, store);
            engine = Some(started.unwrap());
        });
        let engine = engine.unwrap();
        let start = "WARN the session sample-day is not loaded, and the app starts normally: ";
        assert_eq!(lines[0], format!("{start}{why}"), "{name}");
        assert!(folders(temp.0.path()).is_empty(), "{name}");
        open_session(&engine);
        let says = player_of(&engine);
        assert_eq!(says["loaded"], Value::Null, "{name}");
        assert_eq!(code(&says["not_loaded"]), "SESSION_NOT_LOADED", "{name}");
        let evidence = json!({"session": "sample-day", "problem": why});
        assert_eq!(says["not_loaded"]["evidence"], evidence, "{name}");
        // It has the lock, so it is the only one.
        assert!(InstanceLock::take(&temp.0).is_err(), "{name}");
        engine.shutdown().unwrap();
    }
}

/// Any program of this computer can give the arguments of a Restart. They start a session only
/// once, and only as the owner has asked for it in the process that ended before.
#[test]
fn a_session_is_played_only_when_the_process_before_was_asked_for_it() {
    let temp = Temp::new("player-asked");
    record_an_owner(&temp.0);
    let begin = |load: Load| {
        let mut engine = None;
        let lines = logged(|| engine = Some(begin(&temp, Restart::Load(load))));
        let engine = engine.unwrap();
        open_session(&engine);
        let player = player_of(&engine);
        let is_played = player["loaded"].is_object();
        // The owner asked for nothing, so the page says nothing.
        assert_eq!(player.get("not_loaded"), None);
        let why = "WARN the session sample-day is not loaded, and the app starts normally: \
                   no Intellect that has just ended was asked for it";
        assert_eq!(lines.iter().any(|line| line == why), !is_played);
        assert!(!lines.iter().any(|line| line.starts_with("ERROR")));
        (engine, is_played)
    };
    // Nobody asked.
    let (mut engine, is_played) = begin(load());
    assert!(!is_played);
    let another = Load {
        command_id: id(2),
        ..load()
    };
    let more = Load {
        start_capital: "25000000".parse().unwrap(),
        ..load()
    };
    for (given, expected) in [(another, false), (more, false), (load(), true)] {
        // The first command of this process.
        leaves(&engine, 1, the_load());
        assert_eq!(engine.shutdown_for_restart(), Restart::Load(load()));
        let is_played;
        (engine, is_played) = begin(given.clone());
        assert_eq!(is_played, expected, "{given:?}");
    }
    // A second time, also when the run did not end by itself.
    drop(engine);
    assert!(!begin(load()).1);
}

/// The word that the old process leaves. Nobody else on this computer can put something into it.
#[test]
fn the_word_of_a_load_counts_once_and_only_while_it_is_new_and_empty() {
    const MINUTES_5: i64 = 300 * 1_000_000_000;
    let temp = Temp::new("player-word");
    let data = temp.0.path();
    let cases = [
        ("new", 0, true),
        ("at the limit", MINUTES_5, true),
        ("old", MINUTES_5 + 1, false),
        ("full", 0, false),
        // The clock was set back.
        ("from later on", -MINUTES_5, true),
    ];
    for (name, later, counts) in cases {
        day::ask(data, &load()).unwrap();
        let [word] = &folders(data)[..] else {
            panic!("not one word");
        };
        let made = fs::metadata(word).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(made.permissions().mode() & 0o777, 0o700);
        }
        let made = made.modified().unwrap().duration_since(UNIX_EPOCH).unwrap();
        let now = TsNs(i64::try_from(made.as_nanos()).unwrap() + later);
        if name == "full" {
            fs::write(word.join("more"), "").unwrap();
        }
        assert_eq!(day::was_asked(data, &load(), now), counts, "{name}");
        assert!(!day::was_asked(data, &load(), now), "{name}");
        day::clear(data);
        assert!(folders(data).is_empty(), "{name}");
    }
}

/// The process before was another build, or somebody started this one by hand.
#[test]
fn a_session_that_this_build_does_not_play_is_a_normal_start() {
    let temp = Temp::new("player-other");
    record_an_owner(&temp.0);
    let other = Load {
        session: "other".to_owned(),
        ..load()
    };
    assert!(check(&load()).is_ok());
    let refused = json!(check(&other).unwrap_err());
    assert_eq!(code(&refused), "UNKNOWN_ID");
    day::ask(temp.0.path(), &other).unwrap();
    let mut engine = None;
    let lines = logged(|| engine = Some(begin(&temp, Restart::Load(other))));
    let start = "WARN the session other is not loaded, and the app starts normally: ";
    assert!(lines[0].starts_with(start), "{lines:?}");
    assert!(folders(temp.0.path()).is_empty());
    let engine = engine.unwrap();
    open_session(&engine);
    let why = Refusal::unknown_id("session", "other".to_owned());
    let says = json!({"loaded": null, "not_loaded": why});
    assert_eq!(player_of(&engine), says);
}

/// 33 §5, point 1: no data is brought to the schema of this build for the sake of a session. The
/// normal start does that.
#[test]
fn data_of_an_older_schema_is_no_data_for_a_session() {
    let temp = Temp::new("player-schema");
    let sql = include_str!("../../../../testdata/databases/m1-schema-2.sql");
    storage::sql_for_tests::build(&temp.0, sql).unwrap();
    day::ask(temp.0.path(), &load()).unwrap();
    let engine = begin(&temp, Restart::Load(load()));
    open_session(&engine);
    let says = player_of(&engine);
    let problem = &says["not_loaded"]["evidence"]["problem"];
    let start = "the copy of your database cannot be read: ";
    assert!(problem.as_str().unwrap().starts_with(start), "{says}");
    assert!(folders(temp.0.path()).is_empty());
}
