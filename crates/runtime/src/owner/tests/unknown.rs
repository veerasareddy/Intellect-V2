//! A write whose outcome nobody knows. The state before it and the state after it both count until
//! the store shows the newest one, so at no moment the owner is left with only one that is not
//! stored (21 §2 and §5, ADR-0056, scenario 104).

use super::changes::{NEW, OTHER, new_password};
use super::*;
use crate::engine::tests::journaled;
use std::sync::mpsc::channel;

/// A change of the sign-in, each made to an owner with a confirmed code.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Password,
    Code,
    Recovery,
}

const KINDS: [Kind; 3] = [Kind::Password, Kind::Code, Kind::Recovery];

/// An owner, and the two codes that they have on paper: the one in force and one that is offered.
struct Trial {
    install: Install,
    code: String,
    new_code: String,
}

impl Trial {
    fn new(test: &str, kind: Kind) -> Self {
        let (mut install, code) = Install::with_code(test);
        let new_code = offered(&install.new_code(PASSWORD));
        if kind == Kind::Recovery {
            install.wait(SECOND);
        }
        Self {
            install,
            code,
            new_code,
        }
    }

    fn change(&mut self, kind: Kind) -> Value {
        match kind {
            Kind::Password => self.install.set_password(PASSWORD, NEW),
            Kind::Code => self.install.confirm(&self.new_code),
            Kind::Recovery => self.install.recover(&self.code, NEW),
        }
    }

    /// What the change leaves behind when it is in force.
    fn event(kind: Kind) -> OwnerProfileChanged {
        match kind {
            Kind::Password => OwnerProfileChanged::PasswordChanged,
            Kind::Code => OwnerProfileChanged::RecoveryCodeConfirmed,
            Kind::Recovery => OwnerProfileChanged::Recovered,
        }
    }

    /// Whether the state before the change counts, and whether the one after it does. The last
    /// question changes the sign-in, so it comes at the end of a test.
    fn counts(&mut self, kind: Kind) -> (bool, bool) {
        if kind != Kind::Code {
            return (self.install.opens(PASSWORD), self.install.opens(NEW));
        }
        let old = self.install.recover(&self.code, OTHER);
        let new = self.install.recover(&self.new_code, OTHER);
        (old["reason_code"].is_null(), new["reason_code"].is_null())
    }
}

/// A change that may be stored.
pub(super) fn assert_unknown(answer: &Value) {
    let evidence = json!({
        "problem": "it did not answer, so nobody knows yet whether the change was stored",
        "next_step": "Keep the old and the new sign-in at hand",
    });
    assert_refused(answer, "SECRET_STORE_UNAVAILABLE", evidence);
}

/// A change of which nothing was written.
fn assert_no_answer(answer: &Value) {
    let evidence = json!({"problem": "it does not answer",
        "next_step": "Answer the question of your computer if there is one, or wait a moment"});
    assert_refused(answer, "SECRET_STORE_UNAVAILABLE", evidence);
}

/// Signs in until this holds. No entry waits for the store, so a later one sees what it has.
fn until(install: &mut Install, password: &str, holds: impl Fn(&Install) -> bool) {
    for _ in 0..500 {
        assert!(install.opens(password));
        if holds(install) {
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("the store was not asked again");
}

/// Enough entries for one of them to see what the store has.
fn look_at_the_store(install: &mut Install, password: &str) {
    for _ in 0..4 {
        assert!(install.opens(password));
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn t_api_175_a_change_that_is_stored_with_an_error_is_made_like_any_other() {
    for kind in KINDS {
        for error in [
            StoreError::NoAnswer,
            StoreError::Refused,
            StoreError::Missing,
        ] {
            let mut trial = Trial::new("stored-with-an-error", kind);
            trial.install.store.writes_end(Ends::StoresAndFails(error));
            assert_eq!(trial.change(kind), trial.install.accepted(), "{kind:?}");
            assert_eq!(trial.install.changes()[2..], [Trial::event(kind)]);
            trial.install.store.writes_end(Ends::Well);
            assert_eq!(trial.counts(kind), (false, true), "{kind:?}");
        }
    }
}

/// A store that says that it is locked has stored nothing, and so has one that failed and still
/// shows the item from before.
#[test]
fn t_api_175_after_an_error_that_says_it_nothing_is_changed() {
    for kind in KINDS {
        for error in [StoreError::Locked, StoreError::Refused, StoreError::Missing] {
            let mut trial = Trial::new("says-nothing-stored", kind);
            trial.install.store.writes_end(Ends::Fails(error));
            let refused = trial.change(kind);
            assert_eq!(refused["reason_code"], "SECRET_STORE_UNAVAILABLE");
            assert!(trial.install.is_open(), "{kind:?}");
            trial.install.store.writes_end(Ends::Well);
            assert_eq!(trial.counts(kind), (true, false), "{kind:?} {error}");
        }
    }
}

/// The store answers neither the write nor the question what it has.
#[test]
fn t_api_176_while_nobody_knows_what_is_stored_both_states_count_and_after_a_start_the_stored_one()
{
    for kind in KINDS {
        for is_stored in [false, true] {
            for restarts in [false, true] {
                let mut trial = Trial::new("both-count", kind);
                let store = Arc::clone(&trial.install.store);
                store.is_impatient.store(true, Ordering::SeqCst);
                store.fail(Some((".owner", StoreError::NoAnswer)));
                store.writes_end(match is_stored {
                    true => Ends::StoresAndFails(StoreError::NoAnswer),
                    false => Ends::Fails(StoreError::NoAnswer),
                });
                let count = journaled(&trial.install.engine);
                assert_unknown(&trial.change(kind));
                assert_eq!(journaled(&trial.install.engine), count);
                // Whoever is signed in may not be the one with the code.
                assert_eq!(trial.install.is_open(), kind != Kind::Recovery);
                if restarts {
                    store.fail(None);
                    store.writes_end(Ends::Well);
                    trial.install.restart();
                }
                let expected = match restarts {
                    true => (!is_stored, is_stored),
                    false => (true, true),
                };
                if kind == Kind::Code && !restarts {
                    // Each of the two in a run of its own, because a recovery changes the item.
                    let old = trial.code.clone();
                    let code = if is_stored { &old } else { &trial.new_code };
                    let used = trial.install.recover(code, OTHER);
                    assert_unknown(&used);
                    assert!(trial.install.opens(OTHER));
                    continue;
                }
                let found = trial.counts(kind);
                assert_eq!(found, expected, "{kind:?} {is_stored} {restarts}");
            }
        }
    }
}

/// The item shows the old state first and the new one later.
#[test]
fn t_api_176_an_item_that_still_shows_the_old_state_ends_nothing() {
    for kind in KINDS {
        let mut trial = Trial::new("old-state-shown", kind);
        trial.install.store.writes_end(Ends::StoresLater);
        assert_unknown(&trial.change(kind));
        let command = trial.install.last;
        let key = trial.install.last_key();
        look_at_the_store(&mut trial.install, PASSWORD);
        assert_eq!(trial.install.changes().len(), 2, "{kind:?}");
        if kind != Kind::Code {
            assert!(trial.install.opens(NEW));
        }
        trial.install.store.arrives();
        trial.install.store.writes_end(Ends::Well);
        let password = if kind == Kind::Code { PASSWORD } else { NEW };
        until(&mut trial.install, password, |install| {
            install.record(&key).is_some()
        });
        assert_eq!(trial.install.changes()[2..], [Trial::event(kind)]);
        if kind == Kind::Recovery {
            // The moment of the use is not known any more.
            let alert = trial.install.alert(&key).unwrap();
            assert!(alert.text.starts_with("Intellect found on "));
        }
        // The command that was refused has its real answer now.
        let last = std::mem::replace(&mut trial.install.last, command);
        let again = new_password("wrong", OTHER);
        open_session(&trial.install.engine);
        let op = match kind {
            Kind::Password => ("owner.set_password", again),
            Kind::Code => (
                "owner.confirm_recovery_code",
                json!({"recovery_code": trial.new_code}),
            ),
            Kind::Recovery => (
                "owner.recover",
                super::changes::recovery(&trial.code, OTHER),
            ),
        };
        assert_eq!(trial.install.resend(op.0, op.1), trial.install.accepted());
        trial.install.last = last;
        assert_eq!(trial.counts(kind), (false, true), "{kind:?}");
    }
}

/// A locked wallet of Linux can say that there is no such item, so after an error that is no sign
/// that the write has not happened.
#[test]
fn t_api_175_a_store_that_refuses_and_then_shows_no_item_leaves_the_outcome_unknown() {
    for error in [StoreError::Refused, StoreError::Missing] {
        let (mut install, _) = Install::with_code("shows-no-item");
        let store = Arc::clone(&install.store);
        let items = std::mem::take(&mut *store.items.lock().unwrap());
        store.writes_end(Ends::Fails(error));
        assert_unknown(&install.set_password(PASSWORD, NEW));
        assert!(install.opens(PASSWORD) && install.opens(NEW), "{error}");
        store.items.lock().unwrap().extend(items);
        install.restart();
        assert!(install.opens(PASSWORD) && !install.opens(NEW), "{error}");
    }
}

/// The offer stays, so the owner can send the same confirmation once more.
#[test]
fn t_api_180_a_confirmation_that_nobody_knows_about_can_be_sent_again() {
    let mut trial = Trial::new("sent-again", Kind::Code);
    let store = Arc::clone(&trial.install.store);
    store.writes_end(Ends::StoresLater);
    assert_unknown(&trial.change(Kind::Code));
    assert_eq!(trial.install.login(PASSWORD), trial.install.accepted());
    store.writes_end(Ends::Well);
    assert_eq!(trial.change(Kind::Code), trial.install.accepted());
    assert_eq!(trial.counts(Kind::Code), (false, true));
}

#[test]
fn t_api_175_three_states_count_at_most_and_one_in_between_ends_only_those_before_it() {
    let (mut install, _) = Install::with_code("three");
    let store = Arc::clone(&install.store);
    store.writes_end(Ends::StoresLater);
    assert_unknown(&install.set_password(PASSWORD, NEW));
    let second = install.last_key();
    // The entry of an older state is right too, and the change is made to the newest one.
    assert_unknown(&install.set_password(PASSWORD, OTHER));
    let third = install.last_key();
    for password in [PASSWORD, NEW, OTHER] {
        assert!(install.opens(password));
    }
    let writes = store.writes.load(Ordering::SeqCst);
    assert_no_answer(&install.set_password(OTHER, "a fourth password of theirs"));
    assert_eq!(store.writes.load(Ordering::SeqCst), writes);

    store.arrives();
    until(&mut install, OTHER, |install| {
        install.record(&second).is_some()
    });
    assert!(install.record(&third).is_none());
    assert!(!install.opens(PASSWORD) && install.opens(NEW) && install.opens(OTHER));
    store.arrives();
    until(&mut install, OTHER, |install| {
        install.record(&third).is_some()
    });
    assert!(!install.opens(NEW) && install.opens(OTHER));
    assert_eq!(install.changes().len(), 4);
}

/// Nothing that the owner has changed comes back.
#[test]
fn t_api_177_a_new_code_that_is_asked_for_with_the_old_password_keeps_the_new_one() {
    let (mut install, _) = Install::with_code("newest");
    let store = Arc::clone(&install.store);
    store.writes_end(Ends::StoresLater);
    assert_unknown(&install.set_password(PASSWORD, NEW));
    store.writes_end(Ends::Well);
    let code = offered(&install.new_code(PASSWORD));
    assert_eq!(install.confirm(&code), install.accepted());
    assert!(!install.opens(PASSWORD) && install.opens(NEW));
    // The confirmation has stored the password too, so both have their record, in their order.
    let expected = [
        OwnerProfileChanged::PasswordChanged,
        OwnerProfileChanged::RecoveryCodeConfirmed,
    ];
    assert_eq!(install.changes()[2..], expected);
    install.restart();
    assert!(!install.opens(PASSWORD) && install.opens(NEW));
}

/// The other way round: a password that is changed with the old state's entry keeps the new code.
#[test]
fn t_api_175_a_password_that_is_changed_after_an_unknown_confirmation_keeps_the_new_code() {
    let mut trial = Trial::new("newest-code", Kind::Code);
    let store = Arc::clone(&trial.install.store);
    store.writes_end(Ends::StoresLater);
    assert_unknown(&trial.change(Kind::Code));
    store.writes_end(Ends::Well);
    let changed = trial.install.set_password(PASSWORD, NEW);
    assert_eq!(changed, trial.install.accepted());
    assert_eq!(trial.counts(Kind::Code), (false, true));
}

/// The password from before still counts, so somebody can sign in with it after the recovery. That
/// session ends when the recovery is seen, and one with the new password goes on.
#[test]
fn t_api_176_a_recovery_that_is_seen_later_ends_a_session_of_the_old_password() {
    for (password, goes_on) in [(PASSWORD, false), (NEW, true)] {
        let mut trial = Trial::new("seen-later", Kind::Recovery);
        trial.install.store.writes_end(Ends::StoresLater);
        assert_unknown(&trial.change(Kind::Recovery));
        let key = trial.install.last_key();
        look_at_the_store(&mut trial.install, password);
        trial.install.store.arrives();
        for _ in 0..500 {
            // It is no entry that is right, so it opens nothing.
            trial.install.confirm("wrong");
            if trial.install.record(&key).is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert!(trial.install.alert(&key).is_some());
        assert_eq!(trial.install.is_open(), goes_on);
    }
}

/// The last sign-in says whose session it is.
#[test]
fn t_api_176_a_sign_in_with_the_new_password_keeps_its_session_when_the_recovery_is_seen() {
    let mut trial = Trial::new("signs-in-again", Kind::Recovery);
    trial.install.store.writes_end(Ends::StoresLater);
    assert_unknown(&trial.change(Kind::Recovery));
    let key = trial.install.last_key();
    assert!(trial.install.opens(PASSWORD) && trial.install.opens(NEW));
    trial.install.store.arrives();
    trial.install.sees(&key);
    assert!(trial.install.is_open());
}

/// The recovery is in one of the states that count, so it is no lost one that has to be found.
#[test]
fn t_api_176_a_code_that_is_confirmed_over_an_unknown_recovery_gives_one_alert() {
    let mut trial = Trial::new("one-alert", Kind::Recovery);
    let install = &mut trial.install;
    install.store.writes_end(Ends::StoresLater);
    let count = journaled(&install.engine);
    assert_unknown(&install.recover(&trial.code, NEW));
    let key = install.last_key();
    let code = offered(&install.login(NEW));
    install.store.writes_end(Ends::Well);
    assert_eq!(install.confirm(&code), install.accepted());
    assert!(install.alert(&key).is_some());
    // The recovery, its alert and the new code.
    assert_eq!(journaled(&install.engine), count + 3);
}

/// What the owner does while a confirmation is being written.
#[test]
fn t_api_180_an_offer_outlives_what_happens_during_the_write_of_a_confirmation() {
    let during = |test: &str, ends: Ends, work: &dyn Fn(&Engine) -> Value| {
        let trial = Trial::new(test, Kind::Code);
        let store = Arc::clone(&trial.install.store);
        store.writes_end(ends);
        let before = store.writes.load(Ordering::SeqCst);
        let turn = store.turn.lock().unwrap();
        let engine = &trial.install.engine;
        let body = json!({"recovery_code": trial.new_code});
        let (first, answer) = thread::scope(|scope| {
            let confirm = command(50, "owner.confirm_recovery_code", body);
            let confirm = scope.spawn(move || send(engine, &confirm));
            while store.writes.load(Ordering::SeqCst) == before {
                thread::sleep(Duration::from_millis(1));
            }
            let answer = work(engine);
            drop(turn);
            (confirm.join().unwrap(), answer)
        });
        store.writes_end(Ends::Well);
        (trial, first, answer)
    };

    // A newer code that was asked for meanwhile is still offered.
    let reauth = json!({"reauth": {"password": PASSWORD}});
    let ask = command(51, "owner.new_recovery_code", reauth);
    let (mut trial, first, answer) =
        during("newer-offer", Ends::Well, &|engine| send(engine, &ask));
    assert_eq!(first, json!({"command_id": id(50)}));
    let newer = offered(&answer);
    assert_eq!(trial.install.confirm(&newer), trial.install.accepted());
    let used = trial.install.recover(&trial.new_code, OTHER);
    assert_wrong(&used, 1);

    // A sign-in ends no offer that may be in force, so the same code can be sent again.
    let login = command(51, "session.login", json!({"password": PASSWORD}));
    let (mut trial, first, answer) = during("offer-stays", Ends::StoresLater, &|engine| {
        send(engine, &login)
    });
    assert_unknown(&first);
    assert_eq!(answer, json!({"command_id": id(51)}));
    assert_eq!(trial.change(Kind::Code), trial.install.accepted());
}

#[test]
fn t_api_173_a_creation_without_an_answer_is_still_a_first_run() {
    for ends in [
        Ends::StoresLater,
        Ends::Fails(StoreError::NoAnswer),
        Ends::Fails(StoreError::Refused),
    ] {
        let mut install = Install::new("unknown-create");
        install.store.writes_end(ends);
        let refused = install.create(PASSWORD);
        assert_eq!(refused["reason_code"], "SECRET_STORE_UNAVAILABLE");
        assert_eq!(install.owner(), state("NONE"));
        assert!(!install.is_open());
        install.store.writes_end(Ends::Well);
        offered(&install.create(NEW));
        assert!(!install.opens(PASSWORD) && install.opens(NEW));
    }
}

/// A write that hangs holds up no entry: it is judged by what is in memory (21 §2).
#[test]
fn t_sec_001_during_a_write_that_hangs_entries_are_judged_and_no_second_write_begins() {
    let (install, _) = Install::with_code("write-hangs");
    let engine = &install.engine;
    let before = install.store.writes.load(Ordering::SeqCst);
    let turn = install.store.turn.lock().unwrap();
    let change = command(50, "owner.set_password", new_password(PASSWORD, NEW));
    thread::scope(|scope| {
        let first = scope.spawn(|| send(engine, &change));
        while install.store.writes.load(Ordering::SeqCst) == before {
            thread::sleep(Duration::from_millis(1));
        }
        let (done, answers) = channel();
        scope.spawn(move || {
            let reauth = json!({"reauth": {"password": PASSWORD}});
            for (n, op, body) in [
                (51, "session.login", json!({"password": PASSWORD})),
                (52, "safety.resume", reauth),
                (53, "owner.set_password", new_password(PASSWORD, OTHER)),
                (54, "session.login", json!({"password": NEW})),
            ] {
                let _ = done.send(send(engine, &command(n, op, body)));
            }
        });
        let next = || answers.recv_timeout(Duration::from_secs(30)).ok();
        let found: Vec<_> = (0..4).map_while(|_| next()).collect();
        // The same command once more is no second one, and it has to wait for the first.
        let again = scope.spawn(|| send(engine, &change));
        thread::sleep(Duration::from_millis(50));
        let both_wait = !first.is_finished() && !again.is_finished();
        // Before the checks: a thread that waits for the store would keep a failed test open.
        drop(turn);
        assert_eq!(found.len(), 4, "one of them waited: {found:?}");
        assert_eq!(found[0], json!({"command_id": id(51)}));
        assert_ne!(found[1]["reason_code"], "SECRET_STORE_UNAVAILABLE");
        assert_no_answer(&found[2]);
        assert_wrong(&found[3], 1);
        assert!(both_wait);
        for answer in [first, again] {
            assert_eq!(answer.join().unwrap(), json!({"command_id": id(50)}));
        }
    });
    assert_eq!(install.store.writes.load(Ordering::SeqCst), before + 1);
    assert_eq!(install.changes().len(), 3);
}

/// Nobody waits for ever. The write goes on, there is no other one until it has ended, and its end
/// settles what counts.
#[test]
fn t_api_175_a_write_that_ends_after_its_command_settles_what_counts() {
    let (mut install, _) = Install::with_code("write-ends-later");
    let store = Arc::clone(&install.store);
    store.is_impatient.store(true, Ordering::SeqCst);
    let turn = store.turn.lock().unwrap();
    assert_unknown(&install.set_password(PASSWORD, NEW));
    let key = install.last_key();
    // The item cannot be read either, for as long as a minute. No entry waits for that.
    store.is_impatient.store(false, Ordering::SeqCst);
    let writes = store.writes.load(Ordering::SeqCst);
    let engine = &install.engine;
    let found: Vec<_> = thread::scope(|scope| {
        let (done, answers) = channel();
        scope.spawn(move || {
            for (n, op, body) in [
                (50, "session.login", json!({"password": PASSWORD})),
                (51, "session.login", json!({"password": NEW})),
                (52, "owner.set_password", new_password(NEW, OTHER)),
            ] {
                let _ = done.send(send(engine, &command(n, op, body)));
            }
        });
        let next = || answers.recv_timeout(Duration::from_secs(30)).ok();
        let found = (0..3).map_while(|_| next()).collect();
        // Before the checks: a thread that waits for the store would keep a failed test open.
        drop(turn);
        found
    });
    assert_eq!(found.len(), 3, "one of them waited: {found:?}");
    assert_eq!(found[0], json!({"command_id": id(50)}));
    assert_eq!(found[1], json!({"command_id": id(51)}));
    assert_no_answer(&found[2]);
    assert_eq!(store.writes.load(Ordering::SeqCst), writes);
    until(&mut install, NEW, |install| install.record(&key).is_some());
    assert!(!install.opens(PASSWORD));
    assert_eq!(install.set_password(NEW, OTHER), install.accepted());
}
