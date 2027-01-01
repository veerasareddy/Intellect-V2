//! The ModeController inside the engine: its operations, and what makes the platform halt.

use super::*;
use crate::config_authority::tests::read_from;
use crate::mode_controller::tests::hold_the_modes;
use intellect_core::trading_types::HaltCause;
use storage::sql_for_tests::hold;

const PASSWORD: &str = "correct horse battery";
const LEDGER: HaltCause = HaltCause::LedgerUnbalancedEntries;

fn safety(engine: &Engine) -> Value {
    send(engine, &call("safety.state", json!({})))
}

fn kill_switch(engine: &Engine, n: u32, body: Value) -> Value {
    send(engine, &command(n, "mode.set_kill_switch", body))
}

fn resume(engine: &Engine, n: u32, body: Value) -> Value {
    send(engine, &command(n, "safety.resume", body))
}

fn with(password: &str) -> Value {
    json!({"reauth": {"password": password}})
}

fn done(n: u32) -> Value {
    json!({"command_id": id(n)})
}

fn code(answer: &Value) -> &str {
    answer["reason_code"].as_str().unwrap()
}

/// The conditions of the halt, each with whether it is healthy.
fn conditions(engine: &Engine) -> Value {
    safety(engine)["halt"]["conditions"].clone()
}

#[test]
fn t_saf_002_only_the_owners_password_ends_a_halt() {
    let temp = Temp::new("t-saf-002");
    let engine = temp.start();
    create_owner(&engine, 0);
    engine.modes.halt(LEDGER);
    // While the cause is there the password is not looked at, so a wrong one costs no try.
    for n in 1..=6 {
        let found = resume(&engine, n, with("wrong"));
        assert_eq!(code(&found), "HALT_CONDITION_UNHEALTHY");
    }
    engine.modes.healthy(LEDGER);
    let missing = resume(&engine, 7, json!({}));
    assert_eq!(code(&missing), "REAUTH_REQUIRED");
    assert_eq!(missing["evidence"], json!({"operation": "safety.resume"}));
    for n in 1..=5 {
        let wrong = resume(&engine, 10 + n, with("wrong"));
        assert_eq!(code(&wrong), "SIGN_IN_REFUSED");
        assert_eq!(wrong["evidence"], json!({"wrong_in_a_row": n}));
    }
    // One count for every place where the password is asked.
    assert_eq!(code(&resume(&engine, 20, with(PASSWORD))), "SIGN_IN_WAIT");
    let login = json!({"password": PASSWORD});
    let login = send(&engine, &command(21, "session.login", login));
    assert_eq!(code(&login), "SIGN_IN_WAIT");
    assert_eq!(safety(&engine)["state"], "HALTED");
    engine.shutdown().unwrap();
}

#[test]
fn t_fsm_097_the_right_password_ends_it_once_and_a_restart_agrees() {
    let temp = Temp::new("t-fsm-097");
    let store = Arc::new(MemoryStore::default());
    let start = || {
        let ids = Box::new(SeededIds::new(7));
        let store = Arc::clone(&store);
        let engine = Engine::start_as(None, &temp.0, clock(), ids, store).unwrap();
        engine.core.ask(Core::open_session).unwrap();
        engine
    };
    let engine = start();
    create_owner(&engine, 0);
    engine.modes.halt(LEDGER);
    engine.shutdown().unwrap();

    let engine = start();
    assert_eq!(safety(&engine)["state"], "HALTED");
    assert_eq!(resume(&engine, 1, with(PASSWORD)), done(1));
    assert_eq!(safety(&engine)["state"], "DEGRADED");
    // The command again is no second Resume and no try.
    engine.modes.halt(LEDGER);
    engine.modes.healthy(LEDGER);
    assert_eq!(resume(&engine, 1, with("wrong")), done(1));
    assert_eq!(safety(&engine)["state"], "HALTED");
    assert_eq!(resume(&engine, 2, with(PASSWORD)), done(2));
    engine.shutdown().unwrap();
    assert_eq!(safety(&start())["halt"], Value::Null);
}

/// The core can wait for the journal for seconds. The kill switch never waits for the core.
#[test]
fn t_api_012_the_kill_switch_needs_no_core() {
    let temp = Temp::new("busy-core");
    let engine = temp.start();
    let (go_on, wait) = channel::<()>();
    let (started, is_busy) = channel();
    thread::scope(|threads| {
        let core = &engine.core;
        threads.spawn(move || {
            let work = move |_: &mut Core| {
                started.send(()).unwrap();
                let _ = wait.recv_timeout(LIMIT);
            };
            core.ask(work).unwrap();
        });
        is_busy.recv_timeout(LIMIT).unwrap();
        let subscription = engine.subscribe(Topic::Safety).unwrap();
        assert_eq!(kill_switch(&engine, 1, json!({"engaged": true})), done(1));
        let mode = send(&engine, &call("mode.get", json!({})));
        assert_eq!(mode["kill_switch"], json!(true));
        engine.resync(Some(subscription.id)).unwrap();
        engine.unsubscribe(subscription.id).unwrap();
        let again = engine.resync(Some(subscription.id));
        assert!(
            matches!(again, Err(EngineError::NotSubscribed)),
            "{again:?}"
        );
        go_on.send(()).unwrap();
    });
}

#[test]
fn t_fsm_096_in_a_halt_the_settings_wait_and_the_draft_stays() {
    let temp = Temp::new("halted-settings");
    let engine = temp.start();
    create_owner(&engine, 0);
    engine.modes.halt(LEDGER);
    let hash = save(&engine, 1, 15)["draft_hash"].clone();
    let refused = apply(&engine, 2, &hash);
    assert_eq!(code(&refused), "HALTED_RESUME_REQUIRED");
    let evidence = json!({"halt_reason": "ledger_unbalanced_entries"});
    assert_eq!(refused["evidence"], evidence);
    assert_eq!(section(&engine), section_with(1, 14));
    // The halt hides nothing from somebody who asks for it, and Dry Run can go on.
    let on = json!({"environment": "paper", "enabled": true});
    assert_eq!(send(&engine, &command(3, "mode.set_dry_run", on)), done(3));
    for (n, environment) in [(6, "paper"), (7, "live")] {
        let off = json!({"environment": environment, "enabled": false});
        let refused = send(&engine, &command(n, "mode.set_dry_run", off));
        assert_eq!(code(&refused), "HALTED_RESUME_REQUIRED");
    }

    engine.modes.healthy(LEDGER);
    assert_eq!(resume(&engine, 4, with(PASSWORD)), done(4));
    assert_eq!(apply(&engine, 2, &hash), refused);
    assert_eq!(apply(&engine, 5, &hash), done(5));
    assert_eq!(section(&engine), section_with(2, 15));
    // An apply that was done keeps its answer in a halt too.
    engine.modes.halt(LEDGER);
    assert_eq!(apply(&engine, 5, &hash), done(5));
}

/// The load of a session records the end of the first run before its last steps, so also when the
/// session then does not begin and this engine goes on. The page has said nothing (25 §2).
#[test]
fn t_rel_005_a_first_run_that_a_load_has_ended_is_on_the_simulator_too() {
    for goes_on in [true, false] {
        let temp = Temp::new("first-run-load");
        let mut engine = temp.start();
        create_owner(&engine, 0);
        let subscription = engine.subscribe(Topic::Mode).unwrap();
        assert_eq!(
            next(&subscription)["data"]["dry_run"]["paper"],
            json!(false)
        );
        let key = IdempotencyKey::of(b"load");
        let load = move |core: &mut Core| {
            let command = 0x019b_76da_a87b_7f5a_875c_0000_0000_0001_u128.to_be_bytes();
            let command = CommandId::from_bytes(command).unwrap();
            core.record_owner(command, key, OwnerProfileChanged::FirstRunEnded)
        };
        engine.core.ask(load).unwrap().unwrap();
        assert_eq!(next(&subscription)["data"]["dry_run"]["paper"], json!(true));
        let recorded = without_the_cuts(&engine);
        if !goes_on {
            engine.shutdown().unwrap();
            engine = temp.start();
        }
        let is_on_the_simulator = |engine: &Engine| {
            let mode = send(engine, &call("mode.get", json!({})));
            assert_eq!(mode["dry_run"], json!({"paper": true, "live": true}));
            assert_eq!(mode["manual_route"], json!({"paper": "SIM", "live": "SIM"}));
        };
        is_on_the_simulator(&engine);
        assert_eq!(without_the_cuts(&engine), recorded);
        let off = json!({"environment": "paper", "enabled": false, "confirm": true});
        let refused = send(&engine, &command(2, "mode.set_dry_run", off));
        assert_eq!(code(&refused), "VENUE_NOT_READY");
        // The list comes after that session, and it ends no first run any more.
        let finish = command(3, "owner.finish_setup", json!({"show_again": false}));
        assert_eq!(send(&engine, &finish), done(3));
        assert_eq!(without_the_cuts(&engine), recorded + 1);
        is_on_the_simulator(&engine);
        engine.shutdown().unwrap();
        is_on_the_simulator(&temp.start());
    }
}

/// Without the word nothing is guessed, in either direction.
#[test]
fn t_l_018_a_dry_run_command_that_does_not_say_on_or_off_is_refused() {
    let temp = Temp::new("on-or-off");
    let engine = temp.start();
    let set = |n, body| send(&engine, &command(n, "mode.set_dry_run", body));
    let before = send(&engine, &call("mode.get", json!({})));
    for body in [
        json!({"environment": "live", "confirm": true}),
        json!({"environment": "live", "enabled": null}),
        json!({"environment": "live", "enabled": "false"}),
        json!({"enabled": false}),
    ] {
        assert_eq!(code(&set(1, body)), "INVALID_SHAPE");
    }
    assert_eq!(send(&engine, &call("mode.get", json!({}))), before);
    assert_eq!(before["dry_run"]["live"], json!(true));
}

/// Until the boot gate is built, no start is ready (`PLATFORM_NOT_READY`). Everything that this
/// build can do is allowed then all the same.
#[test]
fn t_a_005_every_command_of_this_build_works_while_the_platform_is_not_ready() {
    let temp = Temp::new("not-ready");
    let engine = temp.start();
    let commands = OPERATIONS
        .iter()
        .filter(|one| one.kind == api::ops::Kind::Command);
    for (n, operation) in (1..).zip(commands) {
        assert_eq!(safety(&engine)["state"], "DEGRADED");
        let send = |body| send(&engine, &command(n, operation.name, body));
        let found = match operation.name {
            "owner.create" => {
                let created = send(json!({"password": PASSWORD, "password_again": PASSWORD}));
                json!({"command_id": created["command_id"]})
            }
            "owner.confirm_recovery_code" => {
                // Only the code of the last sign-in counts, and that is another call.
                let login = json!({"password": PASSWORD});
                let login = super::send(&engine, &command(100, "session.login", login));
                send(json!({"recovery_code": login["recovery_code"]}))
            }
            "owner.set_password" => send(json!({
                "password": PASSWORD, "password_again": PASSWORD, "reauth": {"password": PASSWORD}
            })),
            "owner.recover" => {
                // The code that counts is known to the one who asks for a new one.
                let new = command(105, "owner.new_recovery_code", with(PASSWORD));
                let code = super::send(&engine, &new)["recovery_code"].take();
                let confirm = json!({"recovery_code": code});
                super::send(
                    &engine,
                    &command(106, "owner.confirm_recovery_code", confirm),
                );
                let found = send(json!({
                    "recovery_code": code, "password": PASSWORD, "password_again": PASSWORD
                }));
                engine.core.ask(Core::open_session).unwrap();
                found
            }
            "owner.new_recovery_code" => {
                let mut offered = send(with(PASSWORD));
                assert!(offered["recovery_code"].is_string());
                json!({"command_id": offered["command_id"].take()})
            }
            "owner.finish_setup" => send(json!({"show_again": true})),
            "session.login" => {
                // The recovery has used the code, so there is a new one.
                let mut opened = send(json!({"password": PASSWORD}));
                assert!(opened["recovery_code"].is_string());
                json!({"command_id": opened["command_id"].take()})
            }
            "session.logout" => {
                let found = send(json!({}));
                engine.core.ask(Core::open_session).unwrap();
                found
            }
            "config.save_draft" => {
                let mut saved = send(json!({"values": {KEEP: 15}}));
                assert!(saved["draft_hash"].take().is_string());
                json!({"command_id": saved["command_id"]})
            }
            "config.apply" => {
                let hash = &save(&engine, 101, 15)["draft_hash"];
                send(json!({"draft_hash": hash}))
            }
            "config.validate" => {
                let hash = &save(&engine, 103, 16)["draft_hash"];
                let found = send(json!({"draft_hash": hash}));
                assert_eq!(found["valid"], true);
                json!({"command_id": found["command_id"]})
            }
            // It goes back to 14, and the import takes 15 again.
            "config.rollback" => send(json!({"version": 1, "values": {}, "base": 2})),
            "config.import" => {
                let exported = super::send(&engine, &call("config.export", json!({})));
                let bundle = json!({"bundle": exported["bundle"], "values": {KEEP: 15}});
                let found = send(bundle);
                assert_eq!(apply(&engine, 104, &found["draft_hash"]), done(104));
                json!({"command_id": found["command_id"]})
            }
            // The changes of the settings have made some.
            "alerts.ack" => {
                alerts_are_written(&engine);
                let inbox = super::send(&engine, &call("alerts.inbox", json!({"before": null})));
                send(json!({"alert_id": inbox["alerts"][0]["alert_id"]}))
            }
            "doctor.run" => send(json!({})),
            "mode.set_dry_run" => send(json!({"environment": "paper", "enabled": true})),
            "mode.set_kill_switch" => {
                assert_eq!(
                    kill_switch(&engine, 102, json!({"engaged": true})),
                    done(102)
                );
                send(json!({"engaged": false, "confirm": true}))
            }
            "player.control" => {
                // Without a session there is only this one of its actions. It would end this engine,
                // as the three of the planned stop do.
                let asks = send(json!({"action": "LOAD", "session": "sample-day",
                    "start_capital": "25000", "runs": "SHIPPED"}));
                assert_eq!(code(&asks), "STOP_NEEDS_CONFIRMATION");
                continue;
            }
            // There is no owner yet, so nobody would be asked.
            "system.restart" | "system.shutdown" => continue,
            // Only a stop has one.
            "system.answer_stop" => {
                let answer = json!({"answer": "KEEP_RUNNING"});
                assert_eq!(code(&send(answer)), "UNKNOWN_ID");
                continue;
            }
            // Only a halt has one.
            "safety.resume" => {
                assert_eq!(code(&send(with(PASSWORD))), "UNKNOWN_ID");
                continue;
            }
            "positions.flatten_all" => {
                let found = send(json!({}));
                assert_eq!(found["left_out"], json!([]));
                json!({"command_id": found["command_id"]})
            }
            // Without a session no account has a capital (30 §3).
            "orders.preflight" | "orders.place" => {
                let mut ticket = json!({
                    "account": "sim:paper:RUN1", "contract": "SPXW:SPX:20270310:5900:C",
                    "side": "BUY", "qty": "1", "type": "LMT", "limit_px": "1.00",
                    "target": {"enabled": false, "pct": "0"},
                });
                if operation.name == "orders.place" {
                    ticket["quick"] = json!(true);
                }
                assert_eq!(code(&send(ticket)), "NO_EQUITY", "{}", operation.name);
                continue;
            }
            "orders.cancel_all" => {
                let found = send(json!({}));
                assert_eq!(found["left_out"], json!([]));
                json!({"command_id": found["command_id"]})
            }
            // There is no position and no order. Each is looked for, so it is not held up.
            "orders.modify"
            | "orders.cancel"
            | "positions.limit_exit"
            | "positions.flatten"
            | "positions.set_policy"
            | "positions.assign_execution"
            | "orders.owner_resolution" => {
                let id = "019b76da-a87b-7f5a-875c-0000000000ff";
                let body = match operation.name {
                    "orders.modify" => json!({"order_id": id, "limit_px": "1.00"}),
                    "orders.cancel" => json!({"order_id": id}),
                    "positions.limit_exit" => {
                        json!({"trade_id": id, "price": {"limit_px": "1.00"}})
                    }
                    "positions.set_policy" => json!({"trade_id": id, "policy": "SYSTEM_MANAGED"}),
                    "positions.assign_execution" => {
                        json!({"trade_id": id, "exec_key": "sim:paper:RUN1:E1:1"})
                    }
                    "orders.owner_resolution" => json!({
                        "kind": "ACKNOWLEDGE_RISK", "ack_text": "1", "order_id": id,
                        "reauth": {"password": PASSWORD},
                    }),
                    _ => json!({"trade_id": id}),
                };
                assert_eq!(code(&send(body)), "UNKNOWN_ID", "{}", operation.name);
                continue;
            }
            other if other.starts_with("studio.") => {
                let mut answer = send(studio::ready(&engine, n, other));
                json!({"command_id": answer["command_id"].take()})
            }
            other => panic!("`{other}` is not tried here"),
        };
        assert_eq!(found, done(n), "{}", operation.name);
    }
    assert_eq!(section(&engine), section_with(4, 15));
}

#[test]
fn t_fsm_096_a_setting_that_the_journal_loses_halts_the_platform() {
    let temp = Temp::new("config-fault");
    let engine = temp.start();
    let subscription = engine.subscribe(Topic::Safety).unwrap();
    next(&subscription);
    // Somebody else takes the number 2, so the commit of the authority's own fails.
    commit(&engine, foreign());
    change(&engine, 1, 15);
    let told = next(&subscription);
    assert_eq!(told["data"]["state"], "HALTED");
    let journal = json!([{"invariant": "journal_append_failures", "healthy": false}]);
    assert_eq!(told["data"]["halt"]["conditions"], journal);
    // It is in no record, and still nothing is free.
    assert_eq!(kill_switch(&engine, 3, json!({"engaged": true})), done(3));
    let release = json!({"engaged": false, "confirm": true});
    let refused = kill_switch(&engine, 4, release);
    assert_eq!(code(&refused), "HALTED_RESUME_REQUIRED");
    let wrong = resume(&engine, 5, with(PASSWORD));
    assert_eq!(code(&wrong), "HALT_CONDITION_UNHEALTHY");
}

#[test]
fn t_fsm_096_an_owner_whose_record_is_lost_halts_the_platform() {
    let temp = Temp::new("owner-fault");
    let engine = temp.start();
    take_the_id_of_the_owner(&engine);
    let new = json!({"password": PASSWORD, "password_again": PASSWORD});
    let found = send(&engine, &command(1, "owner.create", new));
    assert_eq!(code(&found), "HALTED_RESUME_REQUIRED");
    let journal = json!([{"invariant": "journal_append_failures", "healthy": false}]);
    assert_eq!(conditions(&engine), journal);

    // The journal runs, but no id can hold a time before 1970, so the change has no record.
    let temp = Temp::new("owner-no-id");
    let clock = clock();
    let engine = start(&temp, 7, Arc::clone(&clock)).unwrap();
    let confirm = json!({"recovery_code": create_owner(&engine, 1)});
    clock.set(TsNs(-1), MonoNs(5));
    let confirmed = send(&engine, &command(2, "owner.confirm_recovery_code", confirm));
    assert_eq!(confirmed, done(2));
    assert_eq!(conditions(&engine), journal);
}

#[test]
fn t_fsm_096_a_journal_that_the_core_cannot_read_halts_the_platform() {
    let temp = Temp::new("read-fault");
    let engine = temp.start();
    let _other = break_reader(&engine, "read-fault-other");
    let new = json!({"password": PASSWORD, "password_again": PASSWORD});
    let found = send(&engine, &command(1, "owner.create", new));
    assert_eq!(
        found["evidence"],
        json!({"halt_reason": "database_integrity"})
    );
    let database = json!([{"invariant": "database_integrity", "healthy": false}]);
    assert_eq!(conditions(&engine), database);
    engine.shutdown().unwrap();
}

/// Each start checks the data before anything else, so it knows that this cause is gone.
#[test]
fn t_fsm_097_the_owner_can_end_a_halt_for_the_data_after_a_restart() {
    let temp = Temp::new("sound-data");
    let store = Arc::new(MemoryStore::default());
    let start = || {
        let ids = Box::new(SeededIds::new(7));
        let store = Arc::clone(&store);
        let engine = Engine::start_as(None, &temp.0, clock(), ids, store).unwrap();
        engine.core.ask(Core::open_session).unwrap();
        engine
    };
    let engine = start();
    create_owner(&engine, 0);
    engine.modes.halt(HaltCause::DatabaseIntegrity);
    engine.shutdown().unwrap();
    for _ in 0..2 {
        let engine = start();
        assert_eq!(safety(&engine)["state"], "HALTED");
        engine.shutdown().unwrap();
    }
    let engine = start();
    assert_eq!(resume(&engine, 1, with(PASSWORD)), done(1));
    assert_eq!(safety(&engine)["halt"], Value::Null);
}

/// The handle of the engine still answers when its core has ended, also by a panic.
#[test]
fn t_a_005_without_its_core_the_platform_is_not_ready() {
    let temp = Temp::new("no-core");
    let engine = temp.start();
    engine.modes.ready();
    // No feed is live in this build, so each instrument has the block of its feed (16 §7), and
    // nothing blocks the whole platform.
    assert_eq!(engine.modes.permits(Action::AutomatedEntry), Ok(()));
    let shown = safety(&engine);
    let blocks = shown["blocks"].as_array().unwrap().iter();
    let blocks = blocks.map(|it| format!("{} {}", it["key"], it["reason_code"]));
    let feeds = ["SPX", "SPY", "QQQ"].map(|key| format!("\"{key}\" \"FEED_STALE\""));
    assert_eq!(blocks.collect::<Vec<_>>(), feeds);
    let ended = engine.core.ask(|_| panic!("the core of this test ends"));
    assert!(matches!(ended, Err(EngineError::Stopped)), "{ended:?}");
    assert_eq!(safety(&engine)["state"], "DEGRADED");
    assert!(engine.modes.permits(Action::AutomatedEntry).is_err());
}

/// Whoever knows that the core has ended finds the platform not ready, however slowly the end is
/// noted: the unwinding notes it before the caller of the job gets its answer.
#[test]
fn t_a_005_nobody_knows_of_a_panic_before_it_is_noted() {
    let temp = Temp::new("panic-noted");
    let engine = temp.start();
    let modes = &engine.modes;
    modes.ready();
    let held = hold_the_modes(modes);
    let core = engine.core.clone();
    let (to, answer) = channel();
    let caller = thread::spawn(move || {
        let ended = core.ask(|_| panic!("the core of this test ends"));
        to.send(ended.is_err()).unwrap();
    });
    let early = answer.recv_timeout(Duration::from_millis(500));
    assert!(
        early.is_err(),
        "the caller knows, and an entry is still permitted"
    );
    drop(held);
    assert!(answer.recv_timeout(Duration::from_secs(60)).unwrap());
    let entry = modes.permits(Action::AutomatedEntry).unwrap_err();
    assert_eq!(entry.code, ReasonCode::PlatformNotReady);
    caller.join().unwrap();
}

/// The right password at a Resume ends the count of the wrong ones, as at the sign-in.
#[test]
fn t_saf_002_the_right_password_begins_a_new_count() {
    let temp = Temp::new("new-count");
    let engine = temp.start();
    create_owner(&engine, 0);
    for round in [10, 20] {
        engine.modes.halt(LEDGER);
        engine.modes.healthy(LEDGER);
        for n in 1..=4 {
            let wrong = resume(&engine, round + n, with("wrong"));
            assert_eq!(wrong["evidence"], json!({"wrong_in_a_row": n}));
        }
        let n = round + 5;
        assert_eq!(resume(&engine, n, with(PASSWORD)), done(n));
    }
}

/// The authority stops for good after a fault. That is said once, so a Resume is not undone by the
/// next command.
#[test]
fn a_fault_of_the_settings_is_reported_once_and_a_full_journal_is_none() {
    let temp = Temp::new("reported-once");
    let engine = temp.start();
    let report = |fault: Fault| engine.modes.report(&fault);
    report(Fault::Journal(JournalError::Full));
    assert_eq!(safety(&engine)["state"], "DEGRADED");
    let empty = Temp::new("reported-once-empty");
    drop(JournalWriter::start(&empty.0, CHECKPOINT_THRESHOLD).unwrap());
    fs::write(empty.0.intellect_db(), "").unwrap();
    let reader = Reader::open(&empty.0).unwrap();
    let ask = |core: &mut Core| read_from(&mut core.authority, reader);
    engine.core.ask(ask).unwrap();
    create_owner(&engine, 0);
    assert_eq!(code(&save(&engine, 1, 15)), "HALTED_RESUME_REQUIRED");
    assert_eq!(safety(&engine)["state"], "HALTED");
    engine.modes.healthy(HaltCause::DatabaseIntegrity);
    assert_eq!(resume(&engine, 2, with(PASSWORD)), done(2));
    assert_eq!(code(&save(&engine, 3, 15)), "HALTED_RESUME_REQUIRED");
    assert_eq!(safety(&engine)["state"], "DEGRADED");
}

#[test]
fn a_sign_out_ends_both_topics_at_once() {
    let temp = Temp::new("sign-out");
    let engine = temp.start();
    let topics = [Topic::Mode, Topic::Safety].map(|topic| engine.subscribe(topic).unwrap());
    for subscription in &topics {
        next(subscription);
    }
    let logout = send(&engine, &command(1, "session.logout", json!({})));
    assert_eq!(logout, done(1));
    for subscription in &topics {
        assert_eq!(nothing_more(subscription), TryRecvError::Disconnected);
    }
    for name in ["mode.get", "mode.set_kill_switch", "safety.state"] {
        let found = send(&engine, &call(name, json!([])));
        assert_eq!(code(&found), "NOT_LOGGED_IN");
        assert_eq!(found["evidence"], json!({"operation": name}));
    }
}

#[test]
fn modes_that_cannot_be_read_stop_the_start() {
    let temp = Temp::new("modes-not-read");
    // A start of the same build does not compare the tables with the journal first.
    let start = || start_as(Some(THIS_BUILD), &temp, 7, clock());
    start().unwrap().shutdown().unwrap();
    let causes = r#"[{"cause":"other","ts_ns":9}]"#;
    let row = format!("INSERT INTO mode_state (id, halt_causes_json) VALUES (1, '{causes}')");
    hold(&temp.0).unwrap().write(&row).unwrap();
    let error = start().err().unwrap();
    assert!(matches!(error, StartError::Modes(_)), "{error:?}");
    let text = "the modes cannot be read: cannot read the table of the modes: ";
    assert!(error.to_string().starts_with(text), "{error}");
    // Nothing holds the data directory.
    hold(&temp.0)
        .unwrap()
        .write("DELETE FROM mode_state")
        .unwrap();
    start().unwrap().shutdown().unwrap();
}
