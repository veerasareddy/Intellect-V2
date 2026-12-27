//! What is wanted while the venue is away (08 §Order, "A wanted cancel" and T-FSM-252): it waits for
//! the reconnect, and does not write a record at every step of the ladder until then.

use super::raise::an_entry;
use super::timeout::that_waits;
use super::*;

const SECOND: i64 = 1_000 * MS;
const HOUR: usize = 3_600;

fn connection(change: ConnectionChange) -> What {
    let venue = VenueId::Ibkr;
    heard(VenueReport::Connection { venue, change })
}

/// The trading core takes a command back that it cannot hand over. Gives what was recorded.
fn is_taken_back(desk: &mut Desk, step: &Step) -> Vec<Event> {
    let mut all = events(step);
    for record in &step.records {
        let holds_a_command = match &record.event {
            Event::OrderCreated(_) | Event::OrderReplaceRequested(_) => true,
            Event::OrderCancelRequested(asked) => !asked.is_wish,
            _ => false,
        };
        if holds_a_command {
            let (record, reason) = (record.event_id, reason());
            all.extend(events(&desk.step(What::Withdraw { record, reason })));
        }
    }
    all
}

/// So many seconds pass while the venue is away.
fn away(desk: &mut Desk, seconds: usize) -> Vec<Event> {
    let mut all = Vec::new();
    for _ in 0..seconds {
        let step = desk.wait(SECOND);
        assert_eq!(step.commands, []);
        all.extend(is_taken_back(desk, &step));
    }
    all
}

/// An entry that works at the venue, of which nothing is wanted yet, and then the venue is away.
/// It waits `seconds` for its fills.
fn cut_off(seconds: u32) -> (Desk, OrderId) {
    let mut desk = Desk::new();
    let (order_id, record) = desk.enter(that_waits(10, seconds));
    desk.step(What::Release(record));
    desk.step(said(order_id, ReportedStatus::Working, 0));
    let step = desk.step(connection(ConnectionChange::Lost));
    assert_eq!(step, Step::default());
    // Reading everything back after each second takes long. `restart` still does it.
    desk.reads_back = false;
    (desk, order_id)
}

/// The venue is back, and the cancel leaves.
fn goes_at_the_return(desk: &mut Desk, order_id: OrderId, cause: CancelCause) {
    let step = desk.step(connection(ConnectionChange::SignedIn));
    let cancel = wanted(order_id, cause, false);
    assert_eq!(events(&step), [cancel]);
    let step = desk.step(What::Release(record_of(&step)));
    assert!(matches!(step.commands[..], [VenueCommand::Cancel { .. }]));
    assert_eq!(desk.state(order_id), OrderState::CancelPending);
}

#[test]
fn a_cancel_that_is_wanted_while_the_venue_is_away_is_recorded_once_and_goes_at_its_return() {
    let (mut desk, order_id) = cut_off(86_400);
    let step = desk.wants_dead(order_id, CancelCause::Owner);
    let mut all = is_taken_back(&mut desk, &step);
    all.extend(away(&mut desk, HOUR));
    assert_eq!(all, [wanted(order_id, CancelCause::Owner, true)]);
    assert_eq!(desk.state(order_id), OrderState::Acked);
    goes_at_the_return(&mut desk, order_id, CancelCause::Owner);
}

/// The cancel was decided, and the venue went away before it could leave.
#[test]
fn a_cancel_that_is_withdrawn_because_the_venue_went_away_waits_for_its_return() {
    let (mut desk, order_id) = cut_off(86_400);
    desk.step(connection(ConnectionChange::SignedIn));
    let step = desk.wants_dead(order_id, CancelCause::Owner);
    desk.step(connection(ConnectionChange::Lost));
    let mut all = is_taken_back(&mut desk, &step);
    all.extend(away(&mut desk, HOUR));
    // The record of the cancel says already what is wanted.
    assert_eq!(all, [wanted(order_id, CancelCause::Owner, false)]);
    goes_at_the_return(&mut desk, order_id, CancelCause::Owner);
}

#[test]
fn a_time_that_runs_out_while_the_venue_is_away_is_recorded_once() {
    let (mut desk, order_id) = cut_off(300);
    let all = away(&mut desk, HOUR);
    assert_eq!(all, [wanted(order_id, CancelCause::EntryTimeout, true)]);
    goes_at_the_return(&mut desk, order_id, CancelCause::EntryTimeout);
}

/// Nobody knows after a restart what the order is, so the cancel waits until the venue has said it.
#[test]
fn a_restart_while_the_venue_is_away_forgets_no_cancel() {
    for (cause, seconds) in [
        (CancelCause::Owner, 86_400),
        (CancelCause::EntryTimeout, 300),
    ] {
        let (mut desk, order_id) = cut_off(seconds);
        if cause == CancelCause::Owner {
            desk.wants_dead(order_id, cause);
        }
        away(&mut desk, HOUR / 2);
        let step = desk.restart();
        let unknown = OrderState::Unknown(UnknownCause::Restarted);
        assert_eq!(desk.state(order_id), unknown);
        assert_eq!(events(&step).len(), 1, "{step:?}");
        desk.reads_back = false;
        assert_eq!(away(&mut desk, HOUR / 2), []);
        desk.step(connection(ConnectionChange::SignedIn));
        let step = desk.step(answered(order_id, ReportedStatus::Working, 0));
        assert_eq!(events(&step).last(), Some(&wanted(order_id, cause, false)));
    }
}

/// Whoever wants a change asks again when the venue is back, with the terms of then.
#[test]
fn no_change_is_decided_while_the_venue_is_away() {
    let (mut desk, order_id) = cut_off(86_400);
    for _ in 0..3 {
        let step = desk.wants_changed(order_id, 5, 110);
        assert_eq!(step.records, []);
        assert_eq!(step.refused, Some(Refusal::NotNow(order_id)));
        desk.wait(SECOND);
    }
    assert_eq!(desk.wait(SECOND), Step::default());
    desk.step(connection(ConnectionChange::SignedIn));
    desk.change(order_id, 5, 110);
}

/// An approved raise is a change too.
#[test]
fn no_raise_is_decided_while_the_venue_is_away() {
    let (mut desk, order_id) = an_entry();
    desk.step(connection(ConnectionChange::Lost));
    let step = desk.wants_raised(order_id, 5, 130);
    assert_eq!(step.records, []);
    assert_eq!(step.refused, Some(Refusal::NotNow(order_id)));
    assert_eq!(desk.sums(order_id), (0, 3, 360));
}

/// To ask again would never help.
#[test]
fn a_change_of_an_order_that_has_ended_is_refused_for_good_while_the_venue_is_away() {
    let (mut desk, order_id) = cut_off(86_400);
    desk.step(connection(ConnectionChange::SignedIn));
    desk.step(said(order_id, ReportedStatus::Cancelled, 0));
    desk.step(connection(ConnectionChange::Lost));
    let step = desk.wants_changed(order_id, 5, 110);
    assert_eq!(step.refused, Some(Refusal::NoOpenOrder(order_id)));
}

/// T-FSM-252: a raise waits for its record, the venue goes away, and the owner wants fewer. The
/// raise must not leave when the venue is back, because nobody wants it any more.
#[test]
fn a_change_that_waited_gives_way_to_a_later_one_while_the_venue_is_away() {
    // The later one can also ask for what is in force.
    for (qty, cents) in [(2, 120), (3, 120)] {
        let (mut desk, order_id) = an_entry();
        let raise = record_of(&desk.wants_raised(order_id, 5, 130));
        desk.step(connection(ConnectionChange::Lost));
        // No record says that the raise was withdrawn.
        desk.reads_back = false;
        let step = desk.wants_changed(order_id, qty, cents);
        assert_eq!(step.records, []);
        assert_eq!(step.refused, Some(Refusal::NotNow(order_id)));
        assert_eq!(desk.sums(order_id), (0, 3, 360));
        desk.step(connection(ConnectionChange::SignedIn));
        let step = desk.step(What::Release(raise));
        assert_eq!(step.commands, []);
        assert_eq!(step.refused, Some(Refusal::NothingHeld(raise)));
    }
}

/// The venue is back and has not said yet what became of the entry.
fn is_back_without_a_word(desk: &mut Desk) {
    desk.syncs = true;
    desk.now += SECOND;
    desk.step(connection(ConnectionChange::SignedIn));
}

/// The list of the venue comes, and the entry works as before.
fn names(desk: &mut Desk, order_id: OrderId) {
    let terms = desk.account.order(order_id).unwrap().terms();
    desk.step(listed(vec![shown(order_id, ReportSource::Query, terms, 0)]));
}

/// It can have filled or ended meanwhile, and then the change would be one of nothing (ADR-0057).
#[test]
fn an_entry_is_changed_only_after_the_venue_has_named_it_again() {
    let (mut desk, order_id) = cut_off(3_600);
    desk.capabilities.replace_mode = ReplaceMode::AtomicAmend;
    is_back_without_a_word(&mut desk);
    let step = desk.wants_changed(order_id, 5, 120);
    assert_eq!(step.refused, Some(Refusal::NotNow(order_id)));
    assert_eq!(step.records, []);
    names(&mut desk, order_id);
    let step = desk.wants_changed(order_id, 5, 120);
    assert_eq!(step.refused, None);
    let step = desk.step(What::Release(record_of(&step)));
    assert!(matches!(step.commands[..], [VenueCommand::Replace { .. }]));
}

/// The same for a change that was decided before the venue went away.
#[test]
fn a_change_from_before_the_outage_leaves_only_when_the_venue_has_named_the_entry() {
    for is_named in [false, true] {
        let (mut desk, order_id) = cut_off(3_600);
        desk.capabilities.replace_mode = ReplaceMode::AtomicAmend;
        desk.step(connection(ConnectionChange::SignedIn));
        let change = record_of(&desk.wants_changed(order_id, 5, 120));
        desk.step(connection(ConnectionChange::Lost));
        is_back_without_a_word(&mut desk);
        if is_named {
            names(&mut desk, order_id);
        }
        let step = desk.step(What::Release(change));
        let is_sent = matches!(step.commands[..], [VenueCommand::Replace { .. }]);
        assert_eq!(is_sent, is_named, "{step:?}");
        if !is_named {
            let Some(Refusal::Because(reason)) = step.refused else {
                panic!("{:?}", step.refused);
            };
            assert_eq!(reason.code, ReasonCode::VenueNotReady);
            assert_eq!(step.commands, []);
        }
    }
}

/// The cancel that waits is still wanted, so it does not give way.
#[test]
fn a_cancel_that_waited_does_not_give_way_to_a_change_while_the_venue_is_away() {
    let (mut desk, order_id) = cut_off(86_400);
    desk.step(connection(ConnectionChange::SignedIn));
    let cancel = record_of(&desk.wants_dead(order_id, CancelCause::Owner));
    desk.step(connection(ConnectionChange::Lost));
    let step = desk.wants_changed(order_id, 5, 110);
    assert_eq!(step.refused, Some(Refusal::NotNow(order_id)));
    desk.step(connection(ConnectionChange::SignedIn));
    let step = desk.step(What::Release(cancel));
    assert!(matches!(step.commands[..], [VenueCommand::Cancel { .. }]));
}

/// A lost connection of another venue is none of this account.
#[test]
fn a_cancel_goes_while_another_venue_is_away() {
    let (mut desk, order_id) = cut_off(86_400);
    desk.step(connection(ConnectionChange::SignedIn));
    let (venue, change) = (VenueId::Tastytrade, ConnectionChange::Lost);
    desk.step(heard(VenueReport::Connection { venue, change }));
    desk.cancel(order_id);
}
