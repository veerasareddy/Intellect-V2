//! A secret store that is slow or that never answers. It holds up the entry that needs it and
//! nothing else, and it never looks like a first run (21 §2).

use super::*;
use crate::engine::tests::halt_for_a_moment;
use std::sync::mpsc::channel;

/// Time for a request to reach the store.
const MOMENT: Duration = Duration::from_millis(100);

fn assert_no_answer(answer: &Value) {
    let evidence = json!({"problem": "it does not answer",
        "next_step": "Answer the question of your computer if there is one, or wait a moment"});
    assert_refused(answer, "SECRET_STORE_UNAVAILABLE", evidence);
}

/// What the app must answer at once.
fn assert_answers(engine: &Engine, n: u32) {
    let status = send(engine, &call("system.status", json!({})));
    assert_eq!(status["owner"], state("PRESENT"));
    let engage = command(n, "mode.set_kill_switch", json!({"engaged": true}));
    assert_eq!(send(engine, &engage), json!({"command_id": id(n)}));
    let mode = send(engine, &call("mode.get", json!({})));
    assert_eq!(mode["kill_switch"], true);
    let logout = command(n + 1, "session.logout", json!({}));
    assert_eq!(send(engine, &logout), json!({"command_id": id(n + 1)}));
}

#[test]
fn t_sec_001_a_store_that_hangs_holds_up_neither_the_kill_switch_nor_the_sign_out() {
    let (mut install, _) = Install::with_owner("slow-read");
    let store = Arc::clone(&install.store);
    let turn = store.turn.lock().unwrap();
    // The start does not wait for the item either.
    install.restart();
    open_session(&install.engine);
    let engine = &install.engine;
    thread::scope(|scope| {
        let login = command(100, "session.login", json!({"password": PASSWORD}));
        let entry = scope.spawn(move || send(engine, &login));
        thread::sleep(MOMENT);
        assert_answers(engine, 101);
        assert!(!entry.is_finished());
        drop(turn);
        offered(&entry.join().unwrap());
    });
}

/// The same in a write, which has no limit: only the store can say what became of it.
#[test]
fn t_api_175_a_write_that_hangs_holds_up_only_its_own_command() {
    let (install, _) = Install::with_owner("slow-write");
    let before = install.store.writes.load(Ordering::SeqCst);
    let turn = install.store.turn.lock().unwrap();
    let engine = &install.engine;
    thread::scope(|scope| {
        let body = json!({
            "password": "staple the battery twice",
            "password_again": "staple the battery twice",
            "reauth": {"password": PASSWORD},
        });
        let change = command(100, "owner.set_password", body);
        let change = scope.spawn(move || send(engine, &change));
        // The hashes take their time too.
        while install.store.writes.load(Ordering::SeqCst) == before {
            thread::sleep(Duration::from_millis(1));
        }
        assert_answers(engine, 101);
        assert!(!change.is_finished());
        drop(turn);
        assert_eq!(change.join().unwrap(), json!({"command_id": id(100)}));
    });
}

/// A change of the settings that asks for no password is no entry. It does not wait for the one
/// that the store holds, and neither does one that comes without the password that it needs.
#[test]
fn t_sec_001_settings_without_a_password_wait_for_no_store() {
    let (install, _) = Install::with_owner("slow-settings");
    let engine = &install.engine;
    let settings = |keep: i64, full: bool| {
        let values = json!({"backups.keep": keep, "risk.size_on_full_premium": full});
        json!({"values": values})
    };
    let bundle = send(engine, &call("config.export", json!({})))["bundle"].take();
    let before = install.store.writes.load(Ordering::SeqCst);
    let turn = install.store.turn.lock().unwrap();
    thread::scope(|scope| {
        let new = "staple the battery twice";
        let reauth = json!({"password": PASSWORD});
        let body = json!({"password": new, "password_again": new, "reauth": reauth});
        let change = command(100, "owner.set_password", body);
        let change = scope.spawn(move || send(engine, &change));
        while install.store.writes.load(Ordering::SeqCst) == before {
            thread::sleep(Duration::from_millis(1));
        }
        let (done, answers) = channel();
        scope.spawn(move || {
            let ask = |n, op, body| send(engine, &command(n, op, body));
            // The first draft raises a limit, and the second one does not.
            for (n, draft) in [(101, settings(16, false)), (103, settings(15, true))] {
                let mut draft = ask(n, "config.save_draft", draft);
                let apply = json!({"draft_hash": draft["draft_hash"].take()});
                let _ = done.send(ask(n + 1, "config.apply", apply));
            }
            let back = json!({"version": 1, "values": {}, "base": 2});
            let _ = done.send(ask(105, "config.rollback", back));
            let import = json!({"bundle": bundle, "values": {}});
            let _ = done.send(ask(106, "config.import", import));
        });
        let next = || answers.recv_timeout(Duration::from_secs(30)).ok();
        let found: Vec<_> = (0..4).map_while(|_| next()).collect();
        let still_holds = !change.is_finished();
        // Before the checks: a thread that waits for the store would keep a failed test open.
        drop(turn);
        assert_eq!(
            found.len(),
            4,
            "one of them waited for the store: {found:?}"
        );
        let operation = json!({"operation": "config.apply"});
        assert_refused(&found[0], "REAUTH_REQUIRED", operation);
        assert_eq!(found[1], json!({"command_id": id(104)}));
        assert_eq!(found[2], json!({"command_id": id(105)}));
        assert_eq!(found[3]["command_id"], id(106));
        assert!(still_holds);
    });
}

/// Both came before the first had its answer. The second is no second try (REQ-A-017).
#[test]
fn t_sec_001_a_key_that_comes_twice_during_a_slow_check_is_one_try() {
    let (mut install, _) = Install::with_owner("slow-twice");
    let store = Arc::clone(&install.store);
    let turn = store.turn.lock().unwrap();
    install.restart();
    let engine = &install.engine;
    open_session(engine);
    let values = json!({"values": {"risk.size_on_full_premium": false}});
    let saved = send(engine, &command(99, "config.save_draft", values));
    let body = json!({"draft_hash": saved["draft_hash"], "reauth": {"password": "wrong"}});
    let apply = command(100, "config.apply", body);
    let answers = thread::scope(|scope| {
        let both = [(); 2].map(|()| scope.spawn(|| send(engine, &apply)));
        thread::sleep(MOMENT);
        drop(turn);
        both.map(|one| one.join().unwrap())
    });
    for answer in &answers {
        assert_wrong(answer, 1);
    }
    assert_wrong(&install.login("wrong"), 2);
}

#[test]
fn t_sec_001_a_store_without_an_answer_is_said_to_give_none_and_never_a_first_run() {
    let (mut install, _) = Install::with_owner("no-answer");
    let store = Arc::clone(&install.store);
    store.is_impatient.store(true, Ordering::SeqCst);
    let turn = store.turn.lock().unwrap();
    install.restart();
    for password in [PASSWORD, "wrong", PASSWORD] {
        assert_no_answer(&install.login(password));
        assert_eq!(install.owner(), state("PRESENT"));
        // Nobody may make a second owner of the folder.
        let refused = install.create("another good password");
        assert_eq!(refused["reason_code"], "OWNER_EXISTS");
    }
    drop(turn);
    store.is_impatient.store(false, Ordering::SeqCst);
    // Nothing was compared, so nothing was counted.
    assert_wrong(&install.login("wrong"), 1);
    offered(&install.login(PASSWORD));
}

/// After an update macOS asks the owner first. The start gives up, and the sign-in that they sent
/// waits for them: once they have answered it goes on by itself.
#[test]
fn t_sec_001_a_sign_in_waits_for_a_person_longer_than_the_start_does() {
    let (mut install, _) = Install::with_owner("a-person");
    let store = Arc::clone(&install.store);
    store.is_impatient.store(true, Ordering::SeqCst);
    store.has_a_person.store(true, Ordering::SeqCst);
    let turn = store.turn.lock().unwrap();
    install.restart();
    let engine = &install.engine;
    thread::scope(|scope| {
        let login = command(100, "session.login", json!({"password": PASSWORD}));
        let entry = scope.spawn(move || send(engine, &login));
        thread::sleep(Duration::from_secs(1));
        let waits = !entry.is_finished();
        drop(turn);
        offered(&entry.join().unwrap());
        assert!(waits);
    });
}

/// The three problems of a store are three answers, and none of them is that of a missing item.
#[test]
fn t_sec_001_each_problem_at_a_later_start_has_its_own_answer_and_none_is_a_first_run() {
    let (mut install, _) = Install::with_owner("problems");
    let mut answers = Vec::new();
    for error in [StoreError::Locked, StoreError::Missing, StoreError::Refused] {
        install.store.fail(Some(("", error)));
        install.restart();
        let refused = install.login(PASSWORD);
        assert_eq!(refused["reason_code"], "SECRET_STORE_UNAVAILABLE");
        assert_eq!(install.owner(), state("PRESENT"));
        answers.push(refused["evidence"].clone());
    }
    install.store.fail(None);
    let items = install.store.items();
    install.store.items.lock().unwrap().clear();
    install.restart();
    let missing = install.login(PASSWORD);
    assert_eq!(missing["reason_code"], "OWNER_SECRET_MISSING");
    assert_eq!(install.owner(), state("SECRET_MISSING"));
    answers.push(missing["evidence"].clone());
    install.store.items.lock().unwrap().extend(items);
    offered(&install.login(PASSWORD));
    for (at, answer) in answers.iter().enumerate() {
        assert!(!answers[..at].contains(answer), "{answer}");
    }
}

/// A person who does not answer the system's question must not keep the app open.
#[test]
fn t_sec_001_the_engine_ends_while_the_store_hangs() {
    let (mut install, _) = Install::with_owner("slow-end");
    let store = Arc::clone(&install.store);
    let turn = store.turn.lock().unwrap();
    install.restart();
    let engine = &install.engine;
    thread::scope(|scope| {
        let login = command(100, "session.login", json!({"password": PASSWORD}));
        let entry = scope.spawn(move || engine.dispatch(&login).map_err(|error| error.to_string()));
        thread::sleep(MOMENT);
        let (done, ended) = channel();
        scope.spawn(move || done.send(engine.shutdown().is_ok()).unwrap());
        assert_eq!(ended.recv_timeout(Duration::from_secs(30)), Ok(true));
        assert!(!entry.is_finished());
        drop(turn);
        // The engine is gone, so nobody is signed in.
        entry.join().unwrap().unwrap_err();
    });
}

/// 21 §5. The check of a password can take as long as the store does, and an hour can pass in it.
#[test]
fn t_api_175_a_session_that_ended_during_the_check_changes_no_password() {
    for (op, body) in [
        (
            "owner.set_password",
            json!({"password": "staple the battery twice",
                "password_again": "staple the battery twice"}),
        ),
        ("owner.new_recovery_code", json!({})),
    ] {
        let (mut install, _) = Install::with_owner("ended-in-the-check");
        let store = Arc::clone(&install.store);
        let items = store.items();
        let turn = store.turn.lock().unwrap();
        install.restart();
        open_session(&install.engine);
        let mut body = body.clone();
        body["reauth"] = json!({"password": PASSWORD});
        let engine = &install.engine;
        let answer = thread::scope(|scope| {
            let change = scope.spawn(move || send(engine, &command(100, op, body)));
            thread::sleep(MOMENT);
            install.wait(12 * HOUR);
            drop(turn);
            change.join().unwrap()
        });
        assert_refused(&answer, "NOT_LOGGED_IN", json!({"operation": op}));
        assert_eq!(store.items(), items);
    }
}

/// The same for the commands that ask for the password again beside their own work (19 §1).
#[test]
fn t_api_122_a_command_whose_session_ended_during_the_check_is_refused() {
    let (mut install, _) = Install::with_owner("ended-before-its-work");
    let store = Arc::clone(&install.store);
    let reauth = json!({"password": PASSWORD});
    let draft = |engine: &Engine, n, full: bool| {
        let values = json!({"values": {"risk.size_on_full_premium": full}});
        send(engine, &command(n, "config.save_draft", values))["draft_hash"].take()
    };
    // Version 2 has the higher risk, and version 3 the lower one again.
    for (n, full) in [(80, false), (82, true)] {
        let body = json!({"draft_hash": draft(&install.engine, n, full), "reauth": reauth});
        let applied = send(&install.engine, &command(n + 1, "config.apply", body));
        assert_eq!(applied, json!({"command_id": id(n + 1)}));
    }
    for (n, op) in [
        (90, "config.apply"),
        (93, "config.rollback"),
        // The last one, because its halt outlives a restart.
        (96, "safety.resume"),
    ] {
        let turn = store.turn.lock().unwrap();
        install.restart();
        let engine = &install.engine;
        open_session(engine);
        let body = match op {
            "safety.resume" => {
                halt_for_a_moment(engine);
                json!({"reauth": reauth})
            }
            "config.apply" => json!({"draft_hash": draft(engine, n, false), "reauth": reauth}),
            _ => json!({"version": 2, "values": {}, "base": 3, "reauth": reauth}),
        };
        let answer = thread::scope(|scope| {
            let waits = scope.spawn(|| send(engine, &command(n + 1, op, body)));
            thread::sleep(MOMENT);
            let out = send(engine, &command(n + 2, "session.logout", json!({})));
            assert_eq!(out, json!({"command_id": id(n + 2)}));
            drop(turn);
            waits.join().unwrap()
        });
        assert_refused(&answer, "NOT_LOGGED_IN", json!({"operation": op}));
        open_session(engine);
        if op == "safety.resume" {
            assert_eq!(install.safety(), "HALTED");
        }
        let settings = send(
            engine,
            &call("config.section", json!({"section": "Updates & Backups"})),
        );
        assert_eq!(settings["version"], 3, "{settings}");
    }
}

/// The owner has not seen the second halt, so the password that they gave for the first does not
/// end it. The kill switch is no halt and stays as it is.
#[test]
fn t_api_122_a_resume_that_waited_for_the_store_ends_no_later_halt() {
    let (mut install, _) = Install::with_owner("slow-resume");
    let store = Arc::clone(&install.store);
    let turn = store.turn.lock().unwrap();
    install.restart();
    let engine = &install.engine;
    open_session(engine);
    halt_for_a_moment(engine);
    let resume = |n| {
        let body = json!({"reauth": {"password": PASSWORD}});
        command(n, "safety.resume", body)
    };
    let mode = || send(engine, &call("safety.state", json!({})))["state"].take();
    thread::scope(|scope| {
        let waits = scope.spawn(|| send(engine, &resume(100)));
        thread::sleep(MOMENT);
        halt_for_a_moment(engine);
        let engage = command(101, "mode.set_kill_switch", json!({"engaged": true}));
        assert_eq!(send(engine, &engage), json!({"command_id": id(101)}));
        drop(turn);
        let evidence = json!({"halt_reason": "ledger_unbalanced_entries"});
        assert_refused(&waits.join().unwrap(), "HALTED_RESUME_REQUIRED", evidence);
    });
    assert_eq!(mode(), "HALTED");
    // One that has seen it does.
    assert_eq!(send(engine, &resume(102)), json!({"command_id": id(102)}));
    assert_ne!(mode(), "HALTED");
    let modes = send(engine, &call("mode.get", json!({})));
    assert_eq!(modes["kill_switch"], true);
}
