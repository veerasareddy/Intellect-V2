//! What the owner is told of a found order while the journal takes nothing: the alerts come from
//! memory, and the Resume or the next start brings the records of the same facts (10 §2, 17 §1).

use super::super::alerts::Told as Inbox;
use super::*;
use serde_json::Value;

const ORPHAN: &str = "order.orphan_intellect.v1";
const HALTED: &str = "safety.halted.v1";

fn acknowledges(inbox: &Inbox, n: u32, alert: &Value) {
    let command = command(n, json!({ "alert_id": alert["alert_id"] }));
    let asked = inbox.to_notify.ask(|notify| notify.acknowledges(command));
    asked.unwrap().unwrap();
}

/// The only alert of this key, and whether it waits for the owner.
#[track_caller]
fn only(inbox: &Inbox, key: &str) -> (Value, bool) {
    let mut alerts = inbox.of(key);
    assert_eq!(alerts.len(), 1, "{alerts:?}");
    let alert = alerts.remove(0);
    assert_eq!(alert["times"], 1, "{alert}");
    let waits = alert["waits_for_owner"] == true;
    (alert, waits)
}

/// How often the journal has an alert of this key, and how many acknowledgements it has.
fn stored(both: &Both, key: &str) -> (usize, usize) {
    let records = both.records_of_the_core();
    let count = |is_it: &dyn Fn(&Event) -> bool| {
        let events = records.iter().map(|it| &it.event);
        events.filter(|it| is_it(it)).count()
    };
    (
        count(&|it| matches!(it, Event::AlertIntentCreated(alert) if alert.key == key)),
        count(&|it| matches!(it, Event::AlertAcknowledged(_))),
    )
}

/// The journal has failed, and the broker names a sell within the long that no record has.
fn with_a_found_sell() -> (Both, Inbox, OrderId) {
    let (mut both, target) = without_a_target();
    let inbox = Inbox::start(&both.bench);
    both.fails();
    let found = finds_a_sell(&mut both, &target, 5);
    (both, inbox, found)
}

#[test]
fn scenario_85_a_found_order_is_told_from_memory_and_not_again_by_its_record() {
    let (mut both, inbox, found) = with_a_found_sell();
    let (alert, waits) = only(&inbox, ORPHAN);
    assert!(waits, "{alert}");
    let (_, waits) = only(&inbox, HALTED);
    assert!(waits);
    owner_cancels(&mut both, found);
    both.goes_on(12);
    assert_eq!(both.bench.state(found), Some(OrderState::Cancelled));
    // The end of the order does not answer for the owner.
    assert!(only(&inbox, ORPHAN).1);
    acknowledges(&inbox, 900, &alert);
    assert!(!only(&inbox, ORPHAN).1);
    assert_eq!(stored(&both, ORPHAN), (0, 0));

    assert_eq!(both.resumes(), Ok(()));
    both.goes_on(20);
    assert!(!only(&inbox, ORPHAN).1);
    only(&inbox, HALTED);
    both.settles();
    assert_eq!(stored(&both, ORPHAN), (1, 1));
    assert_eq!(stored(&both, HALTED).0, 1);
    is_cancelled_once(&both, found);
    // What Health reads: the found order has left nothing in the books that is wrong.
    let faults = Reader::open(&both.bench.temp.0).unwrap().faults().unwrap();
    assert_eq!(faults, []);
    inbox.end();
}

/// The journal has taken the record of the found order before it fails. It is told all the same, and
/// after the Resume the pages wait for no number that the failed commit has given out.
#[test]
fn a_record_of_the_failed_commit_is_told_and_the_pages_go_on_after_the_resume() {
    let (mut both, target) = without_a_target();
    let inbox = Inbox::start(&both.bench);
    both.fails_behind(|both| {
        let lost: Vec<_> = (0..20).map(|_| both.poison()).collect();
        both.bench.journal.hand_over(lost).unwrap();
        places_without_a_record(both, &target, (Side::Sell, 5), "4.70");
        for _ in 0..5 {
            both.bench.lap();
        }
        assert!(both.bench.core.taken_seq > both.bench.journal.durable_seq() + 20);
    });
    assert!(only(&inbox, ORPHAN).1);
    assert_eq!(both.resumes(), Ok(()));
    both.goes_on(12);
    only(&inbox, ORPHAN);
    let view = both.bench.to_core.view().get().unwrap();
    let stored = both.bench.journal.durable_seq();
    assert!(view.seq <= stored, "{} {stored}", view.seq);
    inbox.end();
}

/// The first halt has its record when the journal fails, so the Resume brings none of it. A halt of
/// the same cause after that is a new one, and so is the next failure of the journal.
#[test]
fn a_halt_after_the_resume_asks_the_owner_again_also_for_the_same_cause() {
    let mut both = Both::new();
    let inbox = Inbox::start(&both.bench);
    // It is over at once, and its latch stays.
    let halt = |both: &Both| {
        both.bench.modes.halt(HaltCause::EngineHeartbeatAge);
        both.bench.modes.healthy(HaltCause::EngineHeartbeatAge);
    };
    let asks = |both: &mut Both, n| {
        both.settles();
        let newest = inbox.of(HALTED).remove(0);
        let waits = newest["waits_for_owner"] == true;
        acknowledges(&inbox, n, &newest);
        assert_eq!(inbox.of(HALTED)[0]["waits_for_owner"], false);
        waits
    };
    halt(&both);
    assert!(asks(&mut both, 900));
    both.fails();
    assert!(asks(&mut both, 901), "the journal has failed too");
    assert_eq!(both.resumes(), Ok(()));
    both.goes_on(20);
    assert_eq!(inbox.of(HALTED)[0]["waits_for_owner"], false);

    halt(&both);
    assert!(asks(&mut both, 902), "it stands still again");
    assert_eq!(both.resumes(), Ok(()));
    both.goes_on(20);
    both.fails();
    assert!(asks(&mut both, 903), "the journal fails again");
    inbox.end();
}

/// The acknowledgement had no record, so it is lost with the process and the owner is asked again,
/// once. One from before the failure stays.
#[test]
fn an_acknowledgement_without_a_journal_ends_with_the_process_and_the_alert_asks_again() {
    for cancels in [true, false] {
        let (mut both, target) = without_a_target();
        let inbox = Inbox::start(&both.bench);
        places_without_a_record(&both, &target, (Side::Sell, 5), "4.70");
        both.settles();
        let before = found_one(&both);
        let (early, _) = only(&inbox, ORPHAN);
        acknowledges(&inbox, 900, &early);
        owner_cancels(&mut both, before);
        both.goes_on(12);
        inbox.of(ORPHAN);
        both.settles();
        assert_eq!(stored(&both, ORPHAN), (1, 1));

        both.fails();
        let one = (Side::Sell, 5);
        places_as(&both, &target, one, "4.70", (ALSO_FOUND, "78"));
        both.settles();
        let found = found_one(&both);
        assert_ne!(found, before);
        let alerts = inbox.of(ORPHAN);
        let [late, first] = &alerts[..] else {
            panic!("not two: {alerts:?}");
        };
        assert_eq!(first["alert_id"], early["alert_id"]);
        assert_eq!(late["waits_for_owner"], true);
        acknowledges(&inbox, 901, late);
        assert_eq!(inbox.of(ORPHAN)[0]["waits_for_owner"], false);
        if cancels {
            owner_cancels(&mut both, found);
            both.goes_on(12);
        }
        inbox.end();

        let mut both = both.restarts();
        assert_eq!(both.bench.modes.platform_mode(), PlatformMode::Halted);
        let inbox = Inbox::start(&both.bench);
        let alerts = inbox.of(ORPHAN);
        let waits: Vec<_> = alerts.iter().map(|it| &it["waits_for_owner"]).collect();
        assert_eq!(waits, [&json!(true), &json!(false)], "{cancels} {alerts:?}");
        assert_eq!(alerts[1]["alert_id"], early["alert_id"]);
        both.settles();
        assert_eq!(stored(&both, ORPHAN), (2, 1));
        inbox.end();
    }
}
