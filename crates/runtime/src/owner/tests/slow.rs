//! A secret store that is slow or that never answers. It holds up the entry that needs it and
//! nothing else, and it never looks like a first run (21 §2).

use super::*;
use crate::engine::tests::halt_for_a_moment;
use std::sync::mpsc::channel;

/// Time for a request to reach the store.
const MOMENT: Duration = Duration::from_millis(100);

fn assert_no_answer(answer: &Value) {
    let evidence = json!({"problem": "it is locked", "next_step": "Unlock it"});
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

#[test]
fn t_sec_001_a_store_without_an_answer_is_said_to_be_locked_and_never_a_first_run() {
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
