//! The engine asks the store by itself after a change whose outcome nobody knows, so what the store
//! shows counts also when nobody signs in (21 §5, ADR-0056).

use super::changes::{NEW, OTHER, new_password, recovery};
use super::unknown::assert_unknown;
use super::*;
use crate::engine::tests::{halt_for_a_moment, journaled};
use crate::owner::watch::SHORT;
use api::ops::transport::Topic;
use intellect_core::id::IdempotencyKey;
use std::sync::mpsc::RecvTimeoutError;

impl Install {
    /// Waits for the record of a change without any entry.
    pub(super) fn sees(&self, key: &IdempotencyKey) {
        for _ in 0..6_000 {
            if self.record(key).is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(5));
        }
        panic!("the engine did not ask the store by itself");
    }

    pub(super) fn reads(&self) -> usize {
        self.store.reads.load(Ordering::SeqCst)
    }

    /// Waits until the store was read this often.
    pub(super) fn is_read(&self, times: usize) {
        for _ in 0..6_000 {
            if self.reads() >= times {
                return;
            }
            thread::sleep(Duration::from_millis(5));
        }
        panic!("{} reads, not {times}", self.reads());
    }

    /// Whether the engine leaves the store alone for several of its pauses.
    fn is_quiet(&self) -> bool {
        // What has begun may still go on for a pause.
        thread::sleep(SHORT * 2);
        let reads = self.reads();
        thread::sleep(SHORT * 5);
        self.reads() == reads
    }
}

/// An owner whose recovery the store has taken and does not show yet, and the used code.
fn recovery_under_way(test: &str) -> (Install, String, IdempotencyKey) {
    let (mut install, code) = Install::with_code(test);
    install.store.writes_end(Ends::StoresLater);
    assert_unknown(&install.recover(&code, NEW));
    install.store.writes_end(Ends::Well);
    let key = install.last_key();
    (install, code, key)
}

/// The first entry after the item arrived finds the old sign-in at its end, whatever it is.
#[test]
fn t_api_176_a_recovery_that_arrives_later_is_seen_while_nobody_signs_in() {
    // So 300 ms after the item it is seen.
    assert!(SHORT <= Duration::from_millis(200));
    for op in ["session.login", "owner.recover", "safety.resume"] {
        let (mut install, code, key) = recovery_under_way("seen-alone");
        let count = journaled(&install.engine);
        thread::sleep(SHORT * 2);
        assert_eq!(journaled(&install.engine), count);
        install.store.arrives();
        install.sees(&key);
        assert_eq!(journaled(&install.engine), count + 2);
        let alert = install.alert(&key).unwrap();
        assert!(alert.text.starts_with("Intellect found on "));

        open_session(&install.engine);
        halt_for_a_moment(&install.engine);
        let body = match op {
            "session.login" => json!({"password": PASSWORD}),
            "owner.recover" => recovery(&code, OTHER),
            _ => json!({"reauth": {"password": PASSWORD}}),
        };
        assert_wrong(&install.send(op, body), 1);
        for _ in 0..2 {
            assert!(install.opens(NEW), "{op}");
            assert!(!install.opens(OTHER));
            install.restart();
        }
    }
}

#[test]
fn t_api_176_a_recovery_that_is_seen_alone_ends_the_session_of_the_old_password() {
    let (mut install, _, key) = recovery_under_way("seen-alone-session");
    assert!(install.opens(PASSWORD));
    assert!(install.is_open());
    install.store.arrives();
    install.sees(&key);
    // The session ends before the record is made.
    assert!(!install.is_open());
}

/// Whoever signed in with the old password while both counted is out when the new one is seen. The
/// session in which the owner changed it goes on, and so does one of the new password.
#[test]
fn t_api_175_a_password_that_is_seen_later_ends_the_session_of_the_old_one_and_no_other() {
    for (signs_in, goes_on) in [
        (&[][..], true),
        (&[PASSWORD], false),
        (&[NEW], true),
        (&[PASSWORD, NEW], true),
        (&[NEW, PASSWORD], false),
    ] {
        let (mut install, _) = Install::with_code("password-seen-alone");
        install.store.writes_end(Ends::StoresLater);
        assert_unknown(&install.set_password(PASSWORD, NEW));
        let key = install.last_key();
        for password in signs_in {
            assert!(install.opens(password));
        }
        assert!(install.is_open());
        let messages = install.engine.subscribe(Topic::Config).unwrap().messages;
        messages.recv().unwrap();
        install.store.arrives();
        install.sees(&key);
        // What the page hears: the app is locked, and to sign in. It names no other cause.
        assert_eq!(install.is_open(), goes_on, "{signs_in:?}");
        let topic = messages.recv_timeout(Duration::from_millis(100));
        let ended = topic == Err(RecvTimeoutError::Disconnected);
        assert_eq!(ended, !goes_on, "{signs_in:?}");
        assert!(!install.opens(PASSWORD) && install.opens(NEW));
    }
}

/// The end of the write says it, so this needs no question at all.
#[test]
fn t_api_175_a_write_that_ends_late_is_seen_while_nobody_signs_in() {
    let (mut install, _) = Install::with_code("late-write-alone");
    let store = Arc::clone(&install.store);
    store.asks_each_time.store(true, Ordering::SeqCst);
    store.is_impatient.store(true, Ordering::SeqCst);
    let turn = store.turn.lock().unwrap();
    assert_unknown(&install.set_password(PASSWORD, NEW));
    let (key, reads) = (install.last_key(), install.reads());
    // Not during the write either: the question of the write can be on the screen.
    assert!(install.opens(PASSWORD));
    assert!(install.is_quiet());
    drop(turn);
    install.sees(&key);
    assert!(!install.opens(PASSWORD) && install.opens(NEW));
    assert_eq!(install.reads(), reads);
}

/// macOS can ask the person at each read. So nobody asks while nobody is at the screen, an entry
/// asks once, and nothing asks while a question is open.
#[test]
fn t_sec_001_a_store_that_asks_a_person_each_time_is_asked_once_for_an_entry() {
    let (mut install, code) = Install::with_code("asks-each-time");
    let store = Arc::clone(&install.store);
    store.asks_each_time.store(true, Ordering::SeqCst);
    store.writes_end(Ends::StoresLater);
    assert_unknown(&install.recover(&code, NEW));
    let key = install.last_key();
    // The one read is that of the change itself.
    let mut reads = install.reads();
    assert!(install.is_quiet());
    assert_eq!(install.reads(), reads);
    let resume = json!({"reauth": {"password": PASSWORD}});
    for op in ["session.login", "safety.resume"] {
        let turn = store.turn.lock().unwrap();
        for _ in 0..3 {
            let answer = match op {
                "session.login" => install.login(PASSWORD),
                _ => {
                    halt_for_a_moment(&install.engine);
                    install.send(op, resume.clone())
                }
            };
            assert_ne!(answer["reason_code"], "SECRET_STORE_UNAVAILABLE");
            assert_ne!(answer["reason_code"], "SIGN_IN_REFUSED");
        }
        reads += 1;
        install.is_read(reads);
        assert!(install.is_quiet());
        drop(turn);
        assert!(install.is_quiet());
        assert_eq!(install.reads(), reads, "{op}");
    }
    store.arrives();
    assert!(install.is_quiet());
    assert!(install.record(&key).is_none());
    // An entry asks, also a wrong one, and is itself judged by all states.
    assert_wrong(&install.login("wrong"), 1);
    install.sees(&key);
    assert_eq!(install.reads(), reads + 1);
}

/// A person who has said no is not asked again until they do something. A store that is only slow
/// is.
#[test]
fn t_sec_001_a_store_that_refuses_or_is_locked_is_left_alone_until_the_next_entry() {
    for (error, goes_on) in [
        (StoreError::Locked, false),
        (StoreError::Refused, false),
        (StoreError::NoAnswer, true),
        (StoreError::Missing, true),
    ] {
        let (mut install, _, key) = recovery_under_way("left-alone");
        install.store.fail(Some((".owner", error)));
        assert_eq!(install.is_quiet(), !goes_on, "{error}");
        install.store.fail(None);
        install.store.arrives();
        if !goes_on {
            assert!(install.is_quiet());
            assert!(install.opens(PASSWORD));
        }
        install.sees(&key);
    }
}

/// So there is never a second question while one is open, and the questions do not pile up.
#[test]
fn t_sec_001_no_call_to_the_store_begins_before_the_last_one_has_ended() {
    let (mut install, _, key) = recovery_under_way("one-call");
    let store = Arc::clone(&install.store);
    let writes = store.writes.load(Ordering::SeqCst);
    let turn = store.turn.lock().unwrap();
    // The engine asks, and the answer does not come.
    let reads = install.reads();
    install.is_read(reads + 1);
    let engine = &install.engine;
    open_session(engine);
    thread::scope(|scope| {
        let change = command(60, "owner.set_password", new_password(NEW, OTHER));
        let change = scope.spawn(move || send(engine, &change));
        thread::sleep(SHORT * 5);
        assert_eq!(install.reads(), reads + 1);
        assert_eq!(store.writes.load(Ordering::SeqCst), writes);
        assert!(!change.is_finished());
        drop(turn);
        assert_eq!(change.join().unwrap(), json!({"command_id": id(60)}));
    });
    assert_eq!(store.most.load(Ordering::SeqCst), 1);
    // The later change ended it, so the engine asks no more.
    assert!(install.record(&key).is_some());
    assert!(install.is_quiet());
    assert!(!install.opens(PASSWORD) && !install.opens(NEW) && install.opens(OTHER));
}

#[test]
fn t_sec_001_the_engine_asks_only_while_something_is_unknown_and_never_after_its_end() {
    let (mut install, _) = Install::with_code("asks-no-more");
    assert_eq!(install.set_password(PASSWORD, NEW), install.accepted());
    assert!(install.is_quiet());
    install.store.writes_end(Ends::StoresLater);
    assert_unknown(&install.set_password(NEW, OTHER));
    let key = install.last_key();
    assert!(!install.is_quiet());
    install.store.arrives();
    install.sees(&key);
    assert!(install.is_quiet());

    assert_unknown(&install.set_password(OTHER, PASSWORD));
    assert!(!install.is_quiet());
    // The engine is still there, and only its threads have ended.
    install.engine.shutdown().unwrap();
    assert!(install.is_quiet());
}
