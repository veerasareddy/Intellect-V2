//! What must not get lost: an alert while the journal fails, over a restart, beside a run, and the
//! news that the facts have got worse.

use super::*;
use crate::owner::recovery;
use crate::trading_core::tests::bench::simulated;
use intellect_core::event::OwnerProfileChanged;
use intellect_core::id::InstallId;
use trading::alert_policy::{Key, Raise, Wish};

const RECOVERED: &str = "security.owner_password.recovered.v1";
const DRY_RUN: &str = "engine.mode.dry_run_changed.v1";
const STALE: &str = "marketdata.stale.v1";
const HALTED: &str = "safety.halted.v1";

const fn refused() -> Event {
    venue(VenueState::Disconnected {
        sign_in_refused: true,
    })
}

fn says(alert: &Value, words: &str) -> bool {
    alert["text"].as_str().unwrap().contains(words)
}

fn is_closed(alert: &Value) -> bool {
    alert["closed"].is_string()
}

impl Run {
    /// Hands it over and expects no more of the journal.
    fn hands_over(&mut self, event: Event) -> u64 {
        let record = self.made(event);
        self.journal.hand_over(vec![record]).unwrap().end - 1
    }

    /// An owner is made and sets the password again with the code. That item has its own alert.
    fn recovers(&mut self) {
        let install_id = InstallId::draw(&mut self.ids, TsNs(NOW)).unwrap();
        let created = OwnerProfileChanged::Created { install_id };
        self.commits(Event::OwnerProfileChanged(created));
        let key = IdempotencyKey::of(b"recovery");
        let when = recovery::When::Earlier(TsNs(NOW));
        let local = |_| "2027-03-10T10:30:00-05:00".to_owned();
        let item = recovery::records(&mut self.ids, &*self.clock, when, key, local).unwrap();
        self.journal.hand_over(item).unwrap();
        self.is_durable();
    }

    /// The journal goes on, with these records in the place of those that were lost.
    fn replays(&self, records: Vec<Record>) {
        let (done, told) = std::sync::mpsc::channel();
        self.journal
            .replay(records, move |it| drop(done.send(it)))
            .unwrap();
        told.recv().unwrap();
    }

    /// The rows of this key that are in the file, whatever the thread remembers.
    fn stored(&self, key: &str) -> usize {
        let rows = self.notify.inbox.reader.open_alerts(TsNs(0)).unwrap();
        rows.iter().filter(|row| row.alert.key == key).count()
    }

    /// Notify of a run: its inbox has a journal of its own.
    fn of_a_run(&mut self, temp: &Temp) {
        self.notify.inbox = Inbox::of_run(&temp.0, &self.journal).unwrap();
        self.notify.read = self.notify.inbox.from;
    }

    fn ends(self) {
        self.modes.close();
        let _ = self.journal.shutdown();
    }
}

/// Every text follows the newest facts, and the owner is asked again when more is left to them.
#[test]
fn a_refused_sign_in_after_a_lost_link_asks_again_and_says_so() {
    let temp = Temp::new("sign-in");
    let mut run = Run::start(&temp, NOW);
    run.says(lost());
    let alert = run.of(LOST).remove(0);
    run.acknowledges(1, &alert).unwrap();
    run.says(venue(VenueState::Connecting));
    run.says(refused());
    let alert = run.of(LOST).remove(0);
    assert!(says(&alert, "refused the sign-in"), "{alert}");
    assert_eq!(field(&alert, "waits_for_owner"), true);

    // Now it is as it was before. That is said, and nobody is asked a second time.
    run.acknowledges(2, &alert).unwrap();
    run.says(lost());
    let alert = run.of(LOST).remove(0);
    assert!(says(&alert, "connects again by itself"), "{alert}");
    assert_eq!(field(&alert, "waits_for_owner"), false);
    run.says(refused());
    let alert = run.of(LOST).remove(0);
    assert!(says(&alert, "refused the sign-in"), "{alert}");
    assert_eq!(field(&alert, "waits_for_owner"), false);
    run.stop();
}

/// The same for what the core names. A text alone is no new time of the same thing.
#[test]
fn a_named_state_follows_the_facts_without_a_new_count() {
    let temp = Temp::new("named-text");
    let mut run = Run::start(&temp, NOW);
    run.names(open_exit(9, NotClosed::Rejected));
    run.looks();
    let count = run.records().len();
    run.names(open_exit(9, NotClosed::Rejected));
    run.looks();
    assert_eq!(run.records().len(), count, "nothing has changed");
    run.names(open_exit(4, NotClosed::Rejected));
    run.looks();
    let alert = run.of(EXIT).remove(0);
    assert!(says(&alert, "4 SPY"), "{alert}");
    assert_eq!(field(&alert, "times"), 1);
    assert_eq!(run.records().len(), count + 1);

    run.acknowledges(1, &alert).unwrap();
    run.names(open_exit(4, NotClosed::TakenOver { can_end: false }));
    run.looks();
    let alert = run.of(EXIT).remove(0);
    run.acknowledges(2, &alert).unwrap();
    run.names(open_exit(4, NotClosed::TakenOver { can_end: true }));
    run.looks();
    let alert = run.of(EXIT).remove(0);
    assert!(says(&alert, "can still be ended by a cancel"), "{alert}");
    assert_eq!(field(&alert, "waits_for_owner"), true);
    run.stop();
}

/// 17 §1a: committed before a crash and read only after it. No start finds them again.
#[test]
fn a_state_that_only_the_start_has_read_is_closed_by_it() {
    let temp = Temp::new("unread");
    let mut run = Run::start(&temp, NOW);
    run.commits(lost());
    run.commits(prices(FeedQuality::Stale));
    let killed = temp.killed("unread-killed");
    run.stop();
    let mut next = Run::start(&killed, NOW + MINUTE);
    for key in [LOST, STALE] {
        let alert = next.of(key).remove(0);
        assert!(is_closed(&alert), "{alert}");
    }
    assert_eq!(next.waiting(), 1);
    // What this run itself says stands.
    next.says(lost());
    assert!(!is_closed(&next.of(LOST)[0]));
    next.stop();
}

/// The halt of that record stands, and the ModeController says so.
#[test]
fn a_halt_that_only_the_start_has_read_stands() {
    let temp = Temp::new("unread-halt");
    let run = Run::start(&temp, NOW);
    run.modes.halt(HaltCause::DatabaseIntegrity);
    run.is_durable();
    let killed = temp.killed("unread-halt-killed");
    run.stop();
    let next = Run::start(&killed, NOW + MINUTE);
    let halted = next.of(HALTED);
    assert_eq!(halted.len(), 1);
    assert!(!is_closed(&halted[0]), "{}", halted[0]);
    next.stop();
}

/// After a start only the text says what the owner had been told.
#[test]
fn a_state_that_comes_back_worse_after_a_restart_asks_again() {
    for (now, asks) in [(lost(), false), (refused(), true)] {
        let temp = Temp::new(&format!("restart-worse-{asks}"));
        let mut run = Run::start(&temp, NOW);
        run.says(lost());
        let alert = run.of(LOST).remove(0);
        run.acknowledges(1, &alert).unwrap();
        run.looks();
        // As it was before any start had closed it.
        run.notify
            .book
            .values_mut()
            .for_each(|entry| entry.worst = None);
        run.says(now);
        let alert = run.of(LOST).remove(0);
        assert_eq!(field(&alert, "waits_for_owner"), asks);
        run.stop();
    }
}

/// A start reads on behind the newest record that has an alert. So what is long over and finished is
/// told by no second alert.
#[test]
fn a_start_reads_on_where_the_last_run_has_stopped() {
    let temp = Temp::new("reads-on");
    let mut run = Run::start(&temp, NOW);
    run.says(dry_run(true));
    run.says(dry_run(false));
    let count = run.records().len();
    run.stop();
    let mut next = Run::start(&temp, NOW + 10 * MINUTE);
    assert_eq!(next.of(DRY_RUN).len(), 2);
    assert_eq!(next.records().len(), count);
    next.says(dry_run(true));
    assert_eq!(next.of(DRY_RUN).len(), 3);
    next.stop();
}

/// 21 §5: the item with the new password has its alert already. It is taken over as it is, and it
/// says nothing about the records before it.
#[test]
fn the_alert_of_a_recovered_password_waits_and_hides_no_other() {
    let temp = Temp::new("recovery");
    let mut run = Run::start(&temp, NOW);
    // Nobody has read this one when the recovery is stored.
    run.commits(dry_run(true));
    run.recovers();
    let killed = temp.killed("recovery-killed");
    let listener = run.notify.subscribe().unwrap();
    assert!(listener.messages.try_recv().is_ok());
    run.looks();
    assert_eq!((run.of(RECOVERED).len(), run.waiting()), (1, 1));
    let told = serde_json::from_str::<Value>(&listener.messages.try_recv().unwrap()).unwrap();
    assert_eq!(told["data"]["key"], RECOVERED);
    run.stop();

    let next = Run::start(&killed, NOW + MINUTE);
    assert_eq!((next.of(RECOVERED).len(), next.waiting()), (1, 1));
    assert_eq!(next.of(DRY_RUN).len(), 1);
    next.stop();
}

/// It says since when it is over, and it is not repeated.
#[test]
fn what_is_over_is_not_repeated() {
    let temp = Temp::new("over");
    let mut run = Run::start(&temp, NOW);
    run.names(open_exit(5, NotClosed::Rejected));
    run.looks();
    run.names(Vec::new());
    run.pass(10 * MINUTE);
    run.looks();
    let alert = run.of(EXIT).remove(0);
    assert!(
        is_closed(&alert) && alert["waits_for_owner"] == true,
        "{alert}"
    );
    assert_eq!(field(&alert, "times"), 1);
    run.stop();
}

/// The key is that of a difference of the ledger, which only a record ends.
#[test]
fn a_strange_account_is_over_when_the_core_does_not_name_it_any_more() {
    let temp = Temp::new("stranger");
    let mut run = Run::start(&temp, NOW);
    let account = simulated("RUN2");
    let key = "engine.reconciliation.incomplete.v1";
    run.names(vec![of_a_stranger(&account)]);
    run.looks();
    assert!(!is_closed(&run.of(key)[0]));
    run.names(Vec::new());
    run.looks();
    assert!(is_closed(&run.of(key)[0]));
    run.stop();
}

/// 17 §2: of what one look has read, the critical ones are stored first.
#[test]
fn a_critical_alert_is_stored_before_the_others() {
    let temp = Temp::new("lanes");
    let mut run = Run::start(&temp, NOW);
    run.commits(dry_run(true));
    run.commits(prices(FeedQuality::Stale));
    run.commits(lost());
    run.looks();
    let keys = run.records().into_iter().filter_map(|event| match event {
        Event::AlertIntentCreated(alert) => Some(alert.key),
        _ => None,
    });
    assert_eq!(keys.collect::<Vec<_>>(), [LOST, DRY_RUN, STALE]);
    run.stop();
}

/// The journal fails over an alert that it has taken already. It is written when the journal goes
/// on, once.
#[test]
fn an_alert_that_the_journal_loses_is_written_when_it_goes_on() {
    for looks_between in [true, false] {
        let temp = Temp::new(&format!("lost-item-{looks_between}"));
        let mut run = Run::start(&temp, NOW);
        run.commits(lost());
        let held = sql_for_tests::hold(&temp.0).unwrap();
        run.notify.look();
        let last = run.notify.handed.back().unwrap().0;
        assert!(run.journal.wait_durable(last).is_err());
        drop(held);
        if looks_between {
            run.notify.look();
            assert!(run.notify.handed.is_empty() && !run.notify.unwritten.is_empty());
        }
        // The records that come in its place get its number.
        let others = [dry_run(true), dry_run(false)].map(|event| run.made(event));
        run.replays(others.into());
        assert!(run.journal.durable_seq() >= last);
        run.looks();
        run.looks();
        assert_eq!(run.stored(LOST), 1, "looked between: {looks_between}");
        assert_eq!(run.of(LOST).len(), 1);
        assert_eq!(run.stored(DRY_RUN), 2);
        assert!(run.notify.handed.is_empty() && run.notify.unwritten.is_empty());
        run.ends();
    }
}

/// Two items are lost, and the replay is one record long. Nobody looks before the owner acknowledges
/// the second one: the lost ones come first all the same, each once and in their order.
#[test]
fn everything_that_is_lost_comes_before_anything_new() {
    let temp = Temp::new("order");
    let mut run = Run::start(&temp, NOW);
    run.commits(dry_run(true));
    let held = sql_for_tests::hold(&temp.0).unwrap();
    run.notify.look();
    for event in [prices(FeedQuality::Stale), lost()] {
        let record = run.made(event);
        run.notify.judge(&record);
        run.notify.write();
    }
    assert_eq!(run.notify.handed.len(), 3);
    let last = run.notify.handed[2].0;
    assert!(run.journal.wait_durable(last).is_err());
    drop(held);
    let one = run.made(dry_run(false));
    run.replays(vec![one]);
    let alert = run.of(LOST).remove(0);
    run.acknowledges(1, &alert).unwrap();
    // The numbers of the replay are not theirs, and the acknowledgement does not overtake them.
    run.notify.write();
    assert_eq!(run.notify.handed.len(), 3);
    run.looks();
    run.looks();
    let records = run.notify.inbox.reader.records_after(0).unwrap();
    let of_alerts = records
        .iter()
        .filter_map(|(_, record)| match &record.event {
            Event::AlertIntentCreated(alert) => Some(alert.key.as_str()),
            Event::AlertAcknowledged(_) => Some("acknowledged"),
            _ => None,
        });
    let of_alerts: Vec<_> = of_alerts.collect();
    let expected = [DRY_RUN, STALE, LOST];
    assert_eq!(of_alerts[..3], expected, "{of_alerts:?}");
    let seen = of_alerts.iter().filter(|it| **it == "acknowledged");
    assert_eq!(seen.count(), 1, "{of_alerts:?}");
    assert_eq!((run.stored(STALE), run.stored(LOST)), (1, 1));
    run.ends();
}

/// A replay waits behind a commit that hangs, and that commit still stores what was handed over. A
/// second one of the same id would fail the journal.
#[test]
fn what_a_commit_before_the_replay_stores_is_written_once() {
    let temp = Temp::new("hangs");
    let mut run = Run::start(&temp, NOW);
    let held = sql_for_tests::hold(&temp.0).unwrap();
    let record = run.made(lost());
    run.notify.judge(&record);
    run.notify.write();
    let (done, told) = std::sync::mpsc::channel();
    run.journal
        .replay(Vec::new(), move |it| drop(done.send(it)))
        .unwrap();
    run.notify.look();
    assert_eq!(run.notify.handed.len(), 1);
    drop(held);
    told.recv().unwrap();
    run.looks();
    run.looks();
    assert_eq!(run.stored(LOST), 1);
    assert!(run.notify.handed.is_empty() && run.notify.unwritten.is_empty());
    run.ends();
}

/// The alert of the first fact stands behind the second one, and the crash comes before the alert of
/// that. The place of an alert says nothing about the facts before it.
#[test]
fn a_start_tells_the_fact_whose_alert_the_crash_has_cut_off() {
    let temp = Temp::new("cut-off");
    let mut run = Run::start(&temp, NOW);
    let first = run.commits(lost());
    run.commits(prices(FeedQuality::Stale));
    run.notify.judge(&first);
    run.notify.write();
    run.is_durable();
    assert_eq!((run.stored(LOST), run.stored(STALE)), (1, 0));
    let killed = temp.killed("cut-off-killed");
    run.stop();
    let next = Run::start(&killed, NOW + MINUTE);
    assert_eq!((next.of(LOST).len(), next.of(STALE).len()), (1, 1));
    next.stop();
}

/// No commit takes them, and none of them goes: neither one that waits for room nor one whose
/// commit has worked although it returned an error.
#[test]
fn an_alert_that_the_journal_does_not_take_waits() {
    let temp = Temp::new("not-taken");
    let mut run = Run::start(&temp, NOW);
    run.says(prices(FeedQuality::Stale));
    let stored = run.made(dry_run(true));
    let last = run.journal.hand_over(vec![stored.clone()]).unwrap().end - 1;
    run.journal.wait_durable(last).unwrap();
    run.commits(lost());
    let held = sql_for_tests::hold(&temp.0).unwrap();
    let last = run.hands_over(dry_run(false));
    assert!(run.journal.wait_durable(last).is_err());
    drop(held);
    let twice = stored.event_id;
    run.notify.handed.push_back((u64::MAX, vec![stored]));
    run.notify.look();
    assert_eq!((run.of(LOST).len(), run.stored(LOST)), (1, 0));
    let waits = run.notify.unwritten.iter().flatten();
    // A second record of one id would fail the journal again.
    assert!(waits.clone().all(|record| record.event_id != twice) && waits.count() > 0);
    run.replays(Vec::new());
    run.looks();
    assert_eq!(run.stored(LOST), 1);
    run.ends();
}

/// It is finished and too old to come back, but no table has it. So it stays in memory, and the owner
/// sees it.
#[test]
fn an_old_alert_stays_until_the_journal_has_it() {
    let temp = Temp::new("old");
    let mut run = Run::start(&temp, NOW);
    run.commits(dry_run(true));
    let held = sql_for_tests::hold(&temp.0).unwrap();
    let last = run.hands_over(dry_run(false));
    assert!(run.journal.wait_durable(last).is_err());
    run.notify.look();
    run.pass(6 * MINUTE);
    run.notify.look();
    assert_eq!((run.of(DRY_RUN).len(), run.stored(DRY_RUN)), (1, 0));
    drop(held);
    run.ends();
}

/// The journal of the run fails, and the one of its inbox does not (10 §2, 17 §1a).
#[test]
fn a_halt_of_a_run_is_shown_while_its_journal_cannot_commit() {
    let temp = Temp::new("run-halt");
    let mut run = Run::start(&temp, NOW);
    run.of_a_run(&temp);
    let held = sql_for_tests::hold(&temp.0).unwrap();
    let last = run.hands_over(lost());
    assert!(run.journal.wait_durable(last).is_err());
    run.modes.halt(HaltCause::JournalAppendFailures);
    run.notify.look();
    assert_eq!((run.of(HALTED).len(), run.waiting()), (1, 1));
    drop(held);
    run.ends();
}

/// What stands in the journal of a run at its begin was copied from the owner, and its alerts are
/// theirs. What comes then is of the run.
#[test]
fn the_inbox_of_a_run_begins_empty_and_has_all_of_the_run() {
    let temp = Temp::new("run-begins");
    let mut run = Run::start(&temp, NOW);
    run.commits(dry_run(true));
    run.of_a_run(&temp);
    run.notify.look();
    assert_eq!(run.page().len(), 0);
    run.commits(lost());
    run.recovers();
    run.notify.look();
    // Both are in the file of the inbox, also the one that another thread wrote.
    let inbox = &run.notify.inbox;
    let last = inbox.journal.hand_over(Vec::new()).unwrap().end - 1;
    inbox.journal.wait_durable(last).unwrap();
    let rows = inbox.reader.open_alerts(TsNs(0)).unwrap();
    let mut keys: Vec<_> = rows.into_iter().map(|row| row.alert.key).collect();
    keys.sort_unstable();
    assert_eq!(keys, [LOST, RECOVERED]);
    let _ = run.notify.inbox.journal.shutdown();
    run.stop();
}

/// The start of a journal without any alert reads all of it.
#[test]
fn the_first_alert_of_all_needs_none_before_it() {
    let temp = Temp::new("first");
    let mut run = Run::start(&temp, NOW);
    run.commits(Event::ModeChanged(ModeChanged::StartSafe));
    let killed = temp.killed("first-killed");
    run.stop();
    let next = Run::start(&killed, NOW + MINUTE);
    assert_eq!(next.of("engine.mode.started_safe.v1").len(), 1);
    next.stop();
}

/// T-FSM-270: the two causes of a gap end by themselves, and neither ends the other.
#[test]
fn a_take_over_stands_when_the_protection_has_nothing_to_do_any_more() {
    let temp = Temp::new("taken-over");
    let mut run = Run::start(&temp, NOW);
    let key = Key {
        name: "risk.protection.coverage_gap.v1",
        severity: AlertSeverity::Critical,
        lane: Lane::Critical,
    };
    let now = run.notify.now();
    let found = open_exit(5, NotClosed::Rejected).remove(0);
    for cause in ["uncovered", "taken_over"] {
        let raise = Raise {
            key,
            state: Some(cause.to_owned()),
            ..found.clone()
        };
        run.notify.apply(Wish::Raise(raise), now);
    }
    let over = Wish::End {
        key,
        cause: Some("uncovered"),
        scope: found.scope,
        then: None,
    };
    run.notify.apply(over, now);
    run.looks();
    let closed: Vec<_> = run.of(key.name).iter().map(is_closed).collect();
    assert_eq!(closed, [false, true]);
    run.stop();
}

/// Nobody counts any more, and that is no zero.
#[test]
fn a_thread_that_has_ended_counts_nothing() {
    let temp = Temp::new("dead");
    let mut run = Run::start(&temp, NOW);
    run.says(lost());
    assert_eq!(run.to_notify.waiting(), Some(1));
    let to_notify = run.to_notify.clone();
    run.stop();
    assert_eq!(to_notify.waiting(), None);
}
