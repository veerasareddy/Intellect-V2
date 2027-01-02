//! Scenario 104, `SIGN_IN_PROBLEMS` (26 §3), whole and in one test, on the engine as its host runs it.
//!
//! M1 has no feed outside a played day: until a broker is linked every feed is down (M2). So the
//! position and its near stop are those of the sample day, which plays with the owner's own sign-in.
//! What a played day refuses because it would change the owner's data (19 §4, 33 §5) runs on the
//! owner's own engine. The second factor and the secret of a broker, with the locked page that says
//! that no stop runs, come with M2 (task list §8).
use crate::install::{
    Ends, Install, PASSWORD, SECOND, Store, code, content, offered, refused, until, wrong,
};
use intellect_core::event::Event;
use runtime::owner::store::StoreError;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use storage::paths::DataDir;
use storage::read::Reader;
const NEW: &str = "staple the battery twice";
const OTHER: &str = "a third password of theirs";
const THIRD: &str = "the fourth password they chose";
const FOURTH: &str = "and a fifth one that is never kept";
/// It falls all afternoon. Bought at 12:01 and handed to the Day Shield, it is sold at 12:16:01.
const CALL: &str = "SPXW:SPX:20270310:6015:C";
const SOLD: &str = "2027-03-10T12:16:01-05:00";
const LOCKED: (&str, &str) = ("it is locked", "Unlock it");
const MISSING: (&str, &str) = (
    "there is none",
    "Install or switch on the password store of your system",
);
const REFUSED: (&str, &str) = ("it refused", "Allow Intellect to use it");
const NO_ANSWER: (&str, &str) = (
    "it does not answer",
    "Answer the question of your computer if there is one, or wait a moment",
);
const NOT_KNOWN: (&str, &str) = (
    "it did not answer, so nobody knows yet whether the change was stored",
    "Keep the old and the new sign-in at hand",
);
const FAULTS: [(StoreError, (&str, &str)); 3] = [
    (StoreError::Locked, LOCKED),
    (StoreError::Missing, MISSING),
    (StoreError::Refused, REFUSED),
];
#[track_caller]
fn store_says(answer: &Value, (problem, next_step): (&str, &str)) {
    let evidence = json!({"problem": problem, "next_step": next_step});
    refused(answer, "SECRET_STORE_UNAVAILABLE", evidence);
}
/// No owner here leaves the set-up list, so it is due wherever the owner is there (ADR-0063).
fn state(state: &str, earlier_install: bool) -> Value {
    let setup_due = state == "PRESENT";
    json!({"state": state, "earlier_install": earlier_install, "setup_due": setup_due})
}
/// Every recovery code that the engine gave.
struct Codes(Vec<String>);
impl Codes {
    fn of(&mut self, answer: &Value) -> String {
        let code = offered(answer);
        self.0.push(code.clone());
        code
    }
}
/// At first run the store is locked, missing, refuses, hangs and gives no answer to the write, and
/// each time it is still a first run. Then the owner is made, and a second one is refused.
fn first_run(store: &Arc<Store>, codes: &mut Codes) -> Install {
    let (fault, said) = FAULTS[0];
    store.fails(Some(fault));
    let mut install = Install::new("scenario-104", Arc::clone(store));
    store_says(&install.create(PASSWORD), said);
    for (fault, said) in &FAULTS[1..] {
        store.fails(Some(*fault));
        store_says(&install.create(PASSWORD), *said);
    }
    store.fails(None);
    for ends in [Ends::StoresLater, Ends::Fails(StoreError::NoAnswer)] {
        store.writes_end(ends);
        assert_eq!(code(&install.create(PASSWORD)), "SECRET_STORE_UNAVAILABLE");
    }
    store.writes_end(Ends::Well);
    store.is_impatient(true);
    let turn = store.turn.lock().unwrap();
    assert_eq!(code(&install.create(PASSWORD)), "SECRET_STORE_UNAVAILABLE");
    drop(turn);
    // The write that hung ends now, with an item that nobody can use.
    until(|| store.items().len() == 1);
    store.is_impatient(false);
    store.loses_what_it_took();
    assert_eq!(install.owner(), state("NONE", false));
    assert!(!install.is_open());
    // What the store took without an answer opens nothing.
    wrong(&install.login(PASSWORD), 1);
    codes.of(&install.create(PASSWORD));
    assert!(install.is_open());
    assert_eq!(install.owner(), state("PRESENT", false));
    let second = install.create(NEW);
    refused(
        &second,
        "OWNER_EXISTS",
        json!({"operation": "owner.create"}),
    );
    install
}
/// At a later start the store is locked, missing, refuses and does not answer: never a first run.
/// Read once, the item stays in memory. Then the item is gone from the store.
fn later_starts(install: &mut Install, store: &Store) {
    for (fault, said) in FAULTS {
        store.fails(Some(fault));
        install.restart();
        store_says(&install.login(PASSWORD), said);
        assert_eq!(install.owner(), state("PRESENT", false));
        assert_eq!(code(&install.create(NEW)), "OWNER_EXISTS");
    }
    store.fails(None);
    store.is_impatient(true);
    let turn = store.turn.lock().unwrap();
    install.restart();
    store_says(&install.login(PASSWORD), NO_ANSWER);
    assert_eq!(install.owner(), state("PRESENT", false));
    drop(turn);
    store.is_impatient(false);
    assert_eq!(install.login(PASSWORD), install.accepted());
    for (fault, _) in FAULTS {
        store.fails(Some(fault));
        install.logout();
        assert_eq!(install.login(PASSWORD), install.accepted());
    }
    store.fails(None);
    let items = store.items();
    let mut without = items.clone();
    without.remove(&install.item_name());
    store.keeps(without);
    install.restart();
    until(|| install.owner() == state("SECRET_MISSING", false));
    let folder = install.folder.0.path().display().to_string();
    let missing = install.login(PASSWORD);
    refused(
        &missing,
        "OWNER_SECRET_MISSING",
        json!({"data_folder": folder}),
    );
    store.keeps(items);
    assert_eq!(install.login(PASSWORD), install.accepted());
    assert_eq!(install.owner(), state("PRESENT", false));
}
/// From the fifth wrong entry in a row on, each one starts a wait of 30 s, and an open session goes
/// on. The next right one ends the count.
fn six_wrong_entries(install: &mut Install) {
    for in_a_row in 1..=6 {
        wrong(&install.login("wrong"), in_a_row);
        if in_a_row >= 5 {
            let waits = install.login(PASSWORD);
            refused(&waits, "SIGN_IN_WAIT", json!({"seconds_left": 30}));
            assert!(install.is_open());
            install.wait(30 * SECOND);
        }
    }
    assert_eq!(install.login(PASSWORD), install.accepted());
}
/// The password is forgotten. The code sets a new one, is used once, and a sign-in offers the next.
/// A code that replaces it counts only once it is confirmed, also when the app is killed between.
fn recovery(install: &mut Install, codes: &mut Codes, code: &str) -> String {
    install.logout();
    wrong(&install.recover("ABCDEFGHIJKLMNOPQRSTUVWX", NEW), 1);
    assert_eq!(install.recover(code, NEW), install.accepted());
    assert!(!install.is_open());
    // The right code has ended the count.
    wrong(&install.recover(code, OTHER), 1);
    wrong(&install.login(PASSWORD), 2);
    let second = codes.of(&install.login(NEW));
    assert_eq!(install.confirm(&second), install.accepted());
    let third = codes.of(&install.new_code(NEW));
    install.restart();
    wrong(&install.recover(&third, PASSWORD), 1);
    assert_eq!(install.recover(&second, PASSWORD), install.accepted());
    let fourth = codes.of(&install.login(PASSWORD));
    assert_eq!(install.confirm(&fourth), install.accepted());
    fourth
}
/// The store keeps a change and gives no answer (ADR-0056): read back, the change is made.
/// Otherwise the old and the new state count, each as a whole, and after a restart only what the
/// item holds: for a new password, a new code and a recovery.
fn changes_without_an_answer(install: &mut Install, store: &Store, codes: &mut Codes, code: &str) {
    store.writes_end(Ends::StoresAndFails(StoreError::NoAnswer));
    assert_eq!(install.set_password(PASSWORD, NEW), install.accepted());
    store.writes_end(Ends::Well);
    assert!(!install.opens(PASSWORD) && install.opens(NEW));
    let after_a_restart = |install: &mut Install| {
        store.writes_end(Ends::Well);
        store.loses_what_it_took();
        install.restart();
    };
    store.writes_end(Ends::StoresLater);
    store_says(&install.set_password(NEW, OTHER), NOT_KNOWN);
    assert!(install.opens(NEW) && install.opens(OTHER));
    after_a_restart(install);
    assert!(!install.opens(OTHER) && install.opens(NEW));
    let next = codes.of(&install.new_code(NEW));
    store.writes_end(Ends::StoresLater);
    store_says(&install.confirm(&next), NOT_KNOWN);
    after_a_restart(install);
    wrong(&install.recover(&next, OTHER), 1);
    assert!(install.opens(NEW));
    store.writes_end(Ends::StoresLater);
    store_says(&install.recover(code, OTHER), NOT_KNOWN);
    // A recovery whose outcome is not known ends the session at once.
    assert!(!install.is_open());
    assert!(install.opens(NEW) && install.opens(OTHER));
    after_a_restart(install);
    assert!(!install.opens(OTHER) && install.opens(NEW));
}
/// Signs in until command `n` has its record: the store is asked again at such entries, and none
/// waits for it.
fn until_seen(install: &mut Install, password: &str, n: u32) {
    for _ in 0..500 {
        assert!(install.opens(password));
        if install.record_of(n).is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the store was not asked again");
}
/// The item shows the old state first and the new one later. A second change gets no answer either,
/// the store hangs at the reading, a fourth change is refused, and the item shows each state in
/// turn. At no moment only one counts that is not stored.
fn three_states(install: &mut Install, store: &Store, codes: &mut Codes) {
    store.writes_end(Ends::StoresLater);
    store_says(&install.set_password(NEW, OTHER), NOT_KNOWN);
    let second = install.last;
    store_says(&install.set_password(NEW, THIRD), NOT_KNOWN);
    let third = install.last;
    store.is_impatient(true);
    let turn = store.turn.lock().unwrap();
    for password in [NEW, OTHER, THIRD] {
        assert!(install.opens(password), "{password}");
    }
    drop(turn);
    store.is_impatient(false);
    let writes = store.writes.load(Ordering::SeqCst);
    store_says(&install.set_password(THIRD, FOURTH), NO_ANSWER);
    assert_eq!(store.writes.load(Ordering::SeqCst), writes);
    store.arrives();
    until_seen(install, THIRD, second);
    assert!(install.record_of(third).is_none());
    assert!(!install.opens(NEW) && install.opens(OTHER) && install.opens(THIRD));
    store.arrives();
    until_seen(install, THIRD, third);
    assert!(!install.opens(OTHER) && install.opens(THIRD));
    // A new code asked for with the old password keeps the new one.
    store.writes_end(Ends::StoresLater);
    store_says(&install.set_password(THIRD, PASSWORD), NOT_KNOWN);
    store.writes_end(Ends::Well);
    let code = codes.of(&install.new_code(THIRD));
    assert_eq!(install.confirm(&code), install.accepted());
    store.loses_what_it_took();
    assert!(!install.opens(THIRD) && install.opens(PASSWORD));
}
/// The day plays with a position whose stop is near. The store is locked at the start of the run,
/// then fails in every way and hangs, six wrong entries follow each other, the item is gone and
/// nobody is signed in: the stop sells at its time all the same.
fn the_stop_fires(install: &mut Install, store: &Store, codes: &Codes) {
    store.fails(Some(StoreError::Locked));
    install.loads();
    store_says(&install.login(PASSWORD), LOCKED);
    store.fails(None);
    let (run, trade_id) = install.holds(CALL, "7.40");
    let managed = json!({"policy": "SYSTEM_MANAGED", "trade_id": trade_id});
    assert_eq!(
        install.send("positions.set_policy", managed),
        install.accepted()
    );
    for (fault, _) in FAULTS {
        store.fails(Some(fault));
        install.logout();
        assert_eq!(install.login(PASSWORD), install.accepted());
    }
    store.fails(None);
    store.is_impatient(true);
    let turn = store.turn.lock().unwrap();
    install.logout();
    assert_eq!(install.login(PASSWORD), install.accepted());
    six_wrong_entries(install);
    let items = store.items();
    store.keeps(Default::default());
    install.logout();
    let before = receipts(&run);
    install.plays_to((12, 17, 0));
    // Nobody is signed in, so nobody asks the market: it plays the day on by itself.
    until(|| receipts(&run) > before);
    drop(turn);
    store.is_impatient(false);
    store.keeps(items);
    assert_eq!(install.login(PASSWORD), install.accepted());
    assert_eq!(install.positions(), Vec::<Value>::new());
    let trades = install.ask("trades.list", json!({}));
    let sold = trades["trades"].as_array().unwrap().iter();
    let sold: Vec<_> = sold.filter(|it| it["trade_id"] == trade_id).collect();
    assert_eq!(sold.len(), 1, "{trades}");
    assert_eq!(sold[0]["closed"], SOLD, "{trades}");
    assert_eq!(sold[0]["exit_reason"], "STALE_SELL_RESCUE", "{trades}");
    no_secret_in(run.path(), codes);
    install.confirmed("player.control", json!({"action": "LEAVE", "token": null}));
    let restart = install.engine.shutdown_for_restart();
    install.follow(restart);
}
/// How many receipts the journal of the run has.
fn receipts(run: &DataDir) -> usize {
    let records = Reader::open(run).unwrap().records_after(0).unwrap();
    let receipts = records
        .iter()
        .filter(|(_, it)| matches!(it.event, Event::ReceiptIssued(_)));
    receipts.count()
}
/// No password and no recovery code is in a file of the data folder.
fn no_secret_in(folder: &std::path::Path, codes: &Codes) {
    let typed = [PASSWORD, NEW, OTHER, THIRD, FOURTH].map(str::to_owned);
    for (path, bytes) in content(folder) {
        let text = String::from_utf8_lossy(&bytes);
        for secret in typed.iter().chain(&codes.0) {
            assert!(
                !text.contains(secret.as_str()),
                "{} holds a secret",
                path.display()
            );
        }
    }
}
#[test]
fn scenario_104_no_problem_of_the_sign_in_opens_the_app_to_anybody_else_or_delays_a_stop() {
    let store = Arc::new(Store::default());
    let mut codes = Codes(Vec::new());
    let mut install = first_run(&store, &mut codes);
    // A new data folder on this computer finds the marker, and opens no old one.
    let mut other = Install::new("scenario-104-other", Arc::clone(&store));
    until(|| other.owner() == state("NONE", true));
    codes.of(&other.create(NEW));
    other.restart();
    wrong(&other.login(PASSWORD), 1);
    install.restart();
    wrong(&install.login(NEW), 1);
    let first = codes.0[0].clone();
    codes.of(&install.login(PASSWORD));
    let code = codes.0.last().unwrap().clone();
    assert_eq!(install.confirm(&code), install.accepted());
    assert_ne!(code, first);
    later_starts(&mut install, &store);
    six_wrong_entries(&mut install);
    let code = recovery(&mut install, &mut codes, &code);
    changes_without_an_answer(&mut install, &store, &mut codes, &code);
    three_states(&mut install, &store, &mut codes);
    the_stop_fires(&mut install, &store, &codes);
    no_secret_in(install.folder.0.path(), &codes);
    no_secret_in(other.folder.0.path(), &codes);
}
