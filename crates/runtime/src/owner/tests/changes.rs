//! A new password, the way back with the recovery code, and a new code, each also with a stop at
//! every place between its steps (21 §5, ADR-0045).

use super::*;
use crate::engine::tests::{fail_the_next_commit, journaled, without_the_cuts};
use crate::owner::recovery::When;
use intellect_core::event::{AlertIntentCreated, Record};
use intellect_core::id::IdempotencyKey;

pub(super) const NEW: &str = "staple the battery twice";
pub(super) const OTHER: &str = "a third password of theirs";

impl Install {
    /// One whose owner has confirmed the code that is given.
    pub(super) fn with_code(test: &str) -> (Self, String) {
        let (mut install, code) = Self::with_owner(test);
        assert_eq!(install.confirm(&code), install.accepted());
        (install, code)
    }

    pub(super) fn set_password(&mut self, old: &str, new: &str) -> Value {
        self.send("owner.set_password", new_password(old, new))
    }

    pub(super) fn recover(&mut self, code: &str, new: &str) -> Value {
        self.send("owner.recover", recovery(code, new))
    }

    pub(super) fn new_code(&mut self, password: &str) -> Value {
        let body = json!({"reauth": {"password": password}});
        self.send("owner.new_recovery_code", body)
    }

    /// Whether this password opens a session. A wrong one counts, so a test tries few of them.
    pub(super) fn opens(&mut self, password: &str) -> bool {
        let answer = self.login(password);
        let code = &answer["reason_code"];
        assert!(code.is_null() || code == "SIGN_IN_REFUSED", "{answer}");
        code.is_null()
    }

    pub(super) fn record(&self, key: &IdempotencyKey) -> Option<Record> {
        let reader = Reader::open(&self.temp.0).unwrap();
        reader.record_by_key(key).unwrap().map(|(_, record)| record)
    }

    /// The alert that belongs to the record of a recovery with this key.
    pub(super) fn alert(&self, key: &IdempotencyKey) -> Option<AlertIntentCreated> {
        let recovered = Event::OwnerProfileChanged(OwnerProfileChanged::Recovered);
        assert_eq!(self.record(key)?.event, recovered);
        let of_alert = format!("security.owner_password.recovered.v1 {key}");
        let alert = self.record(&IdempotencyKey::of(of_alert.as_bytes()));
        match alert.expect("a recovery has its alert").event {
            Event::AlertIntentCreated(alert) => Some(alert),
            other => panic!("{other:?}"),
        }
    }

    /// The state of the platform, as an open app sees it.
    pub(super) fn safety(&self) -> Value {
        open_session(&self.engine);
        send(&self.engine, &call("safety.state", json!({})))["state"].take()
    }

    pub(super) fn last_key(&self) -> IdempotencyKey {
        format!("{:064x}", self.last).parse().unwrap()
    }
}

pub(super) fn new_password(old: &str, new: &str) -> Value {
    json!({"password": new, "password_again": new, "reauth": {"password": old}})
}

pub(super) fn recovery(code: &str, new: &str) -> Value {
    json!({"recovery_code": code, "password": new, "password_again": new})
}

fn assert_reauth(answer: &Value, operation: &str) {
    assert_refused(answer, "REAUTH_REQUIRED", json!({"operation": operation}));
}

fn assert_locked_out(answer: &Value, operation: &str) {
    assert_refused(answer, "NOT_LOGGED_IN", json!({"operation": operation}));
}

/// Where a stop comes between the steps of a change.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cut {
    BeforeTheItem,
    /// The journal takes no more records.
    BeforeTheRecord,
    /// The record is handed over, and its commit fails.
    AtTheCommit,
    AfterTheRecord,
}

const CUTS: [Cut; 4] = [
    Cut::BeforeTheItem,
    Cut::BeforeTheRecord,
    Cut::AtTheCommit,
    Cut::AfterTheRecord,
];

impl Cut {
    fn prepare(self, install: &Install) {
        match self {
            Self::BeforeTheItem => install.store.writes_end(Ends::Fails(StoreError::Refused)),
            Self::BeforeTheRecord => stop_journal(&install.engine),
            Self::AtTheCommit => {
                fail_the_next_commit(&install.engine, install.clock.ts_ns());
            }
            Self::AfterTheRecord => {}
        }
    }

    /// The stop, and the start after it.
    fn restart(self, install: &mut Install) {
        install.store.writes_end(Ends::Well);
        install.restart();
    }

    fn is_in_force(self) -> bool {
        self != Self::BeforeTheItem
    }

    fn is_recorded(self) -> bool {
        self == Self::AfterTheRecord
    }
}

#[test]
fn t_api_175_a_new_password_takes_the_place_of_the_old_one_and_of_nothing_else() {
    let (mut install, code) = Install::with_code("set-password");
    let before = install.item();
    assert_eq!(install.set_password(PASSWORD, NEW), install.accepted());
    let changed = install.last;
    // The session of the owner who did it goes on.
    assert!(install.is_open());
    assert_eq!(install.item()["recovery_code"], before["recovery_code"]);
    assert_ne!(install.item()["password"], before["password"]);
    assert_eq!(
        install.changes()[2..],
        [OwnerProfileChanged::PasswordChanged]
    );
    let record = install.record(&install.last_key()).unwrap();
    let caused_by = record.causation_id.unwrap();
    assert_eq!(u32::from(caused_by.as_bytes()[15]), changed);
    for _ in 0..2 {
        assert!(!install.opens(PASSWORD));
        assert!(install.opens(NEW));
        install.restart();
    }
    // Its key has its answer, now and from the record, whatever comes with it.
    install.last = changed;
    let again = install.resend("owner.set_password", new_password("wrong", OTHER));
    assert_locked_out(&again, "owner.set_password");
    open_session(&install.engine);
    let again = install.resend("owner.set_password", new_password("wrong", OTHER));
    assert_eq!(again, install.accepted());
    install.last = 50;
    assert!(install.opens(NEW));
    assert_eq!(install.changes().len(), 3);
    // The code is still the way back.
    assert_eq!(install.recover(&code, OTHER), install.accepted());
}

#[test]
fn t_api_175_the_old_password_comes_first_and_a_wrong_one_counts_with_all_others() {
    let (mut install, _) = Install::with_code("set-password-order");
    let item = install.item();
    let without = install.send("owner.set_password", twice(NEW));
    assert_reauth(&without, "owner.set_password");
    // One that would be refused anyway costs no try, and says nothing about the old one.
    for old in [PASSWORD, "wrong"] {
        let refused = install.set_password(old, "short");
        let evidence = json!({"problem": "it has fewer than 12 characters"});
        assert_refused(&refused, "PASSWORD_NOT_ACCEPTED", evidence);
    }
    let differ =
        json!({"password": NEW, "password_again": OTHER, "reauth": {"password": PASSWORD}});
    let refused = install.send("owner.set_password", differ);
    let evidence = json!({"problem": "the two entries differ"});
    assert_refused(&refused, "PASSWORD_NOT_ACCEPTED", evidence);

    assert_wrong(&install.set_password("wrong", NEW), 1);
    assert_wrong(&install.login("wrong"), 2);
    assert_wrong(&install.new_code("wrong"), 3);
    assert_wrong(&install.recover("wrong", NEW), 4);
    assert_wrong(&install.set_password("wrong", NEW), 5);
    // In the wait each door refuses the right entry too, unread.
    let waits = json!({"seconds_left": 30});
    for refused in [
        install.set_password(PASSWORD, NEW),
        install.set_password(PASSWORD, "short"),
        install.new_code(PASSWORD),
        install.login(PASSWORD),
    ] {
        assert_refused(&refused, "SIGN_IN_WAIT", waits.clone());
    }
    assert_eq!(install.item(), item);
    install.wait(30 * SECOND);
    assert_eq!(install.set_password(PASSWORD, NEW), install.accepted());
    // The right one has ended the count.
    assert_wrong(&install.login(PASSWORD), 1);
}

#[test]
fn t_api_175_a_locked_app_changes_no_password_and_makes_no_code() {
    let (mut install, _) = Install::with_code("set-password-locked");
    let item = install.item();
    install.logout();
    let refused = install.set_password(PASSWORD, NEW);
    assert_locked_out(&refused, "owner.set_password");
    let refused = install.new_code(PASSWORD);
    assert_locked_out(&refused, "owner.new_recovery_code");
    assert_eq!(install.item(), item);
}

/// At no moment is there neither of the two.
#[test]
fn t_api_175_after_a_stop_at_any_place_one_of_the_two_passwords_works() {
    for cut in CUTS {
        let (mut install, code) = Install::with_code("set-password-cut");
        cut.prepare(&install);
        let answer = install.set_password(PASSWORD, NEW);
        match cut.is_in_force() {
            // Without its record too: the item is what counts.
            true => assert_eq!(answer, install.accepted(), "{cut:?}"),
            false => assert_eq!(answer["reason_code"], "SECRET_STORE_UNAVAILABLE"),
        }
        let (works, does_not) = match cut.is_in_force() {
            true => (NEW, PASSWORD),
            false => (PASSWORD, NEW),
        };
        assert!(install.opens(works) && !install.opens(does_not), "{cut:?}");
        cut.restart(&mut install);
        assert!(install.opens(works) && !install.opens(does_not), "{cut:?}");
        let recorded = install.changes().len() == 3;
        assert_eq!(recorded, cut.is_recorded(), "{cut:?}");
        // A lost record of a password is missing from the history, and no recovery is made of it.
        let since = install.clock.ts_ns();
        let found = install.record(&When::key_of_what_was_found(since));
        assert!(found.is_none(), "{cut:?}");
        assert_eq!(install.recover(&code, OTHER), install.accepted());
    }
}

#[test]
fn t_api_176_the_code_sets_a_password_opens_no_session_and_never_works_again() {
    let (mut install, code) = Install::with_code("recover");
    install.logout();
    install.wait(HOUR);
    let typed = format!(" {}-{} ", code[..5].to_lowercase(), &code[5..]);
    assert_eq!(install.recover(&typed, NEW), install.accepted());
    let (used, key) = (install.last, install.last_key());
    assert!(!install.is_open());
    assert_eq!(install.item()["recovery_code"], Value::Null);
    assert_eq!(install.changes()[2..], [OwnerProfileChanged::Recovered]);

    let alert = install.alert(&key).unwrap();
    assert_eq!(alert.severity.to_string(), "CRITICAL");
    assert_eq!((alert.times, alert.acknowledged_ts), (1, None));
    // `NOW` is the 31st of December at 19:00 in New York, and an hour has passed.
    let when = "with the recovery code on 2025-12-31 at 20:00, New York time.";
    assert!(alert.text.contains(when), "{}", alert.text);
    for secret in [NEW, PASSWORD, &code, &code[..5], &typed] {
        assert!(!alert.text.contains(secret));
    }

    for restarts in [false, true] {
        if restarts {
            install.restart();
        }
        assert_wrong(&install.recover(&code, OTHER), 1);
        assert_wrong(&install.login(PASSWORD), 2);
        // No code is in force, so each sign-in offers a new one.
        let offered = offered(&install.login(NEW));
        assert_ne!(offered, code);
        assert_wrong(&install.recover(&offered, OTHER), 1);
        assert!(install.opens(NEW));
    }
    // The key has its answer from the record, also while the app is locked, and does nothing more.
    install.logout();
    let (item, count) = (install.item(), journaled(&install.engine));
    install.last = used;
    let again = install.resend("owner.recover", recovery(&code, OTHER));
    assert_eq!(again, install.accepted());
    assert_eq!(install.item(), item);
    assert_eq!(journaled(&install.engine), count);
}

#[test]
fn t_api_176_a_recovery_ends_a_session_that_is_open_and_an_offer_from_before() {
    let (mut install, code) = Install::with_code("recover-open");
    let new = offered(&install.new_code(PASSWORD));
    assert!(install.is_open());
    assert_eq!(install.recover(&code, NEW), install.accepted());
    assert!(!install.is_open());
    // What was offered to the session before is not confirmed after it.
    open_session(&install.engine);
    assert_eq!(install.confirm(&new)["reason_code"], "INVALID_SHAPE");
    assert_eq!(install.item()["recovery_code"], Value::Null);
}

/// Also when the journal takes no record: whoever is signed in may be somebody else.
#[test]
fn t_api_176_a_recovery_without_its_record_ends_the_session_and_halts() {
    for cut in [Cut::BeforeTheRecord, Cut::AtTheCommit] {
        let (mut install, code) = Install::with_code("recover-halts");
        assert_ne!(install.safety(), "HALTED");
        cut.prepare(&install);
        assert_eq!(install.recover(&code, NEW), install.accepted());
        // At once, and before a question could find it: the answer came after the journal had said
        // that the record is lost.
        assert_eq!(install.engine.halts(), 1, "{cut:?}");
        assert!(!install.is_open(), "{cut:?}");
        assert_eq!(install.safety(), "HALTED", "{cut:?}");
    }
}

/// Then nobody knows whether a recovery is missing from the history.
#[test]
fn t_api_176_a_journal_that_cannot_be_read_when_a_code_is_gone_halts() {
    let (mut install, _) = Install::with_owner("recover-unread");
    // The start reads the item ahead, so the fault comes before it.
    install.store.fail(Some((".owner", StoreError::Locked)));
    let reads = install.reads();
    install.restart();
    let locked = install.login(PASSWORD);
    assert_eq!(locked["reason_code"], "SECRET_STORE_UNAVAILABLE");
    // The start has had its answer too, in whichever order the two came.
    install.is_read(reads + 2);
    while install.store.open.load(Ordering::SeqCst) > 0 {
        thread::sleep(Duration::from_millis(1));
    }
    install.store.fail(None);
    let _other = break_reader(&install.engine, "recover-unread-other");
    assert_ne!(install.safety(), "HALTED");
    install.login(PASSWORD);
    assert_eq!(install.safety(), "HALTED");
}

#[test]
fn t_api_177_a_sign_in_drops_a_new_code_that_was_not_confirmed() {
    let (mut install, code) = Install::with_code("offer-dropped");
    let new = offered(&install.new_code(PASSWORD));
    assert_eq!(install.login(PASSWORD), install.accepted());
    assert_eq!(install.confirm(&new)["reason_code"], "INVALID_SHAPE");
    assert_eq!(install.recover(&code, NEW), install.accepted());
}

#[test]
fn t_api_176_a_wrong_code_is_counted_and_slowed_like_a_wrong_password() {
    let (mut install, code) = Install::with_code("recover-wrong");
    install.logout();
    let item = install.item();
    for body in [
        recovery("wrong", "short"),
        recovery(&code, "short"),
        json!({"recovery_code": code, "password": NEW, "password_again": OTHER}),
    ] {
        let refused = install.send("owner.recover", body);
        assert_eq!(refused["reason_code"], "PASSWORD_NOT_ACCEPTED");
    }
    // The password is no code, and one that is nearly right is as wrong as any other.
    let nearly = format!("{}{}", &code[1..], "A");
    assert_wrong(&install.recover(PASSWORD, NEW), 1);
    assert_wrong(&install.recover(&nearly, NEW), 2);
    assert_wrong(&install.login("wrong"), 3);
    assert_wrong(&install.recover("", NEW), 4);
    for in_a_row in [5, 6] {
        assert_wrong(&install.recover(&code[..23], NEW), in_a_row);
        let waits = json!({"seconds_left": 30});
        assert_refused(&install.recover(&code, NEW), "SIGN_IN_WAIT", waits.clone());
        assert_refused(&install.login(PASSWORD), "SIGN_IN_WAIT", waits);
        install.wait(30 * SECOND);
    }
    assert_eq!(install.item(), item);
    assert_eq!(install.recover(&code, NEW), install.accepted());
}

#[test]
fn t_api_176_without_a_code_or_an_owner_no_entry_is_right() {
    let mut install = Install::new("recover-none");
    assert_wrong(&install.recover("wrong", NEW), 1);
    assert_eq!(install.owner(), state("NONE"));
    let code = offered(&install.create(PASSWORD));
    // It is shown and not confirmed yet, so it opens nothing.
    assert_wrong(&install.recover(&code, NEW), 2);
    assert_wrong(&install.recover("", NEW), 3);
    assert!(install.opens(PASSWORD));
}

/// A stop between the use and its record: the code is used up all the same, and the next start
/// makes up for the record and its alert, once.
#[test]
fn t_api_176_a_used_code_never_works_again_wherever_the_stop_comes() {
    for cut in CUTS {
        let (mut install, code) = Install::with_code("recover-cut");
        let since = install.clock.ts_ns();
        install.logout();
        install.wait(SECOND);
        cut.prepare(&install);
        let answer = install.recover(&code, NEW);
        let key = install.last_key();
        if !cut.is_in_force() {
            assert_eq!(answer["reason_code"], "SECRET_STORE_UNAVAILABLE");
            // The history names no recovery that there was not.
            assert!(install.record(&key).is_none() && install.alert(&key).is_none());
            cut.restart(&mut install);
            assert!(install.opens(PASSWORD) && !install.opens(NEW));
            assert!(
                install
                    .record(&When::key_of_what_was_found(since))
                    .is_none()
            );
            // It was not used, so it works.
            assert_eq!(install.recover(&code, NEW), install.accepted());
            continue;
        }
        assert_eq!(answer, install.accepted(), "{cut:?}");
        assert_wrong(&install.recover(&code, OTHER), 1);
        cut.restart(&mut install);
        assert_wrong(&install.recover(&code, OTHER), 1);
        assert!(install.opens(NEW) && !install.opens(PASSWORD), "{cut:?}");

        let found = install.alert(&When::key_of_what_was_found(since));
        assert_eq!(found.is_none(), cut.is_recorded(), "{cut:?}");
        assert_eq!(install.alert(&key).is_some(), cut.is_recorded(), "{cut:?}");
        if let Some(found) = found {
            let text = "that the password had been set again with the recovery code.";
            assert!(found.text.contains(text), "{}", found.text);
        }
        let count = without_the_cuts(&install.engine);
        install.restart();
        assert!(install.opens(NEW));
        assert_eq!(without_the_cuts(&install.engine), count, "{cut:?}");
    }
}

/// A code that is in force without its record is the other way round: the item has one.
#[test]
fn t_api_180_a_confirmation_that_lost_its_record_is_not_taken_for_a_recovery() {
    for with_an_old_one in [false, true] {
        for cut in [Cut::BeforeTheRecord, Cut::AtTheCommit] {
            let (mut install, first) = Install::with_owner("confirm-cut");
            let mut code = first;
            if with_an_old_one {
                assert_eq!(install.confirm(&code), install.accepted());
                code = offered(&install.new_code(PASSWORD));
            }
            let since = install.clock.ts_ns();
            cut.prepare(&install);
            assert_eq!(install.confirm(&code), install.accepted());
            cut.restart(&mut install);
            let count = journaled(&install.engine);
            assert_eq!(install.login(PASSWORD), install.accepted());
            assert_eq!(journaled(&install.engine), count, "{cut:?}");
            assert!(
                install
                    .record(&When::key_of_what_was_found(since))
                    .is_none()
            );
            assert_eq!(install.recover(&code, NEW), install.accepted());
        }
    }
}

/// The next confirmation gives the item a code again, and then nothing would show it any more.
#[test]
fn t_api_176_a_recovery_without_a_record_is_made_up_for_before_a_new_code_counts() {
    let (mut install, code) = Install::with_code("recover-then-confirm");
    let since = install.clock.ts_ns();
    // An id cannot hold a time before 1970, so there is no record. The journal goes on.
    install.clock.set(TsNs(-1), MonoNs(6));
    assert_eq!(install.recover(&code, NEW), install.accepted());
    let key = install.last_key();
    install.clock.set(TsNs(NOW + SECOND), MonoNs(7));
    let next = offered(&install.login(NEW));
    assert!(
        install
            .record(&When::key_of_what_was_found(since))
            .is_none()
    );
    assert_eq!(install.confirm(&next), install.accepted());
    assert!(install.record(&key).is_none());
    assert!(install.alert(&When::key_of_what_was_found(since)).is_some());
    let confirmed = OwnerProfileChanged::RecoveryCodeConfirmed;
    assert_eq!(install.changes().last(), Some(&confirmed));
    // The code in force is the new one, for the journal too. The missing id has halted the platform,
    // and the record of that may come with the end of this run.
    install.restart();
    let count = journaled(&install.engine);
    assert_eq!(install.login(NEW), install.accepted());
    assert_eq!(journaled(&install.engine), count);
}

#[test]
fn t_api_177_the_code_before_works_until_the_new_one_is_confirmed() {
    for confirms in [false, true] {
        let (mut install, old) = Install::with_code("new-code");
        let item = install.item();
        let without = install.send("owner.new_recovery_code", json!({}));
        assert_reauth(&without, "owner.new_recovery_code");
        assert_wrong(&install.new_code("wrong"), 1);
        let new = offered(&install.new_code(PASSWORD));
        assert_ne!(new, old);
        // A resend cannot show it again.
        let body = json!({"reauth": {"password": PASSWORD}});
        let again = install.resend("owner.new_recovery_code", body);
        assert_eq!(again, install.accepted());
        assert_eq!(install.item(), item);
        assert_eq!(install.changes().len(), 2);

        let (works, does_not) = match confirms {
            true => (&new, &old),
            false => (&old, &new),
        };
        if confirms {
            assert_eq!(install.confirm(&new), install.accepted());
            assert_eq!(install.item()["password"], item["password"]);
            assert_eq!(install.changes().len(), 3);
        }
        assert_wrong(&install.recover(does_not, NEW), 1);
        install.restart();
        assert_wrong(&install.recover(does_not, NEW), 1);
        assert_eq!(install.recover(works, NEW), install.accepted());
    }
}

/// Every change of the sign-in works while the platform is halted (21 §5).
#[test]
fn t_api_176_the_sign_in_can_be_changed_while_the_journal_is_neither_read_nor_written() {
    let (mut install, _) = Install::with_code("changes-halted");
    stop_journal(&install.engine);
    let _other = break_reader(&install.engine, "changes-halted-other");
    assert_eq!(install.set_password(PASSWORD, NEW), install.accepted());
    let code = offered(&install.new_code(NEW));
    assert_eq!(install.confirm(&code), install.accepted());
    assert_eq!(install.recover(&code, OTHER), install.accepted());
    assert!(install.opens(OTHER));
    install.restart();
    assert!(install.opens(OTHER));
}
