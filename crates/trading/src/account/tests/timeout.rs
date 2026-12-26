//! The time that a strategy gives its entries (12 §4, `order_timeout_s`; 13 §5a): what has not
//! filled by then is cancelled, and what has filled stays and is protected.

use super::create::of_a_strategy;
use super::ledger::{heard_of, is_correction};
use super::protection::Guarded;
use super::*;
use intellect_core::definition::DefinitionVersion;

const SECOND: i64 = 1_000 * MS;
const TIMEOUT: i64 = 300 * SECOND;

/// The entry of a strategy that waits so many seconds for its fills.
pub(super) fn that_waits(qty: u32, seconds: u32) -> Intent {
    let mut entry = of_a_strategy();
    let Entry::Strategy {
        proposal, qty: own, ..
    } = &mut entry
    else {
        panic!("{entry:?}");
    };
    proposal.entry.timeout_s = seconds;
    *own = NonZeroU32::new(qty).unwrap();
    Intent {
        entry,
        reservation: usd(120 * i128::from(qty)),
        ..intent(qty)
    }
}

/// An order of a strategy for 10 contracts. It was created one second before it left, and it works
/// when the venue `says` so.
fn sent(says: Option<ReportedStatus>) -> (Desk, OrderId) {
    let mut desk = Desk::new();
    let (order_id, record) = desk.enter(that_waits(10, 300));
    desk.now += SECOND;
    let step = desk.step(What::Release(record));
    assert_eq!(step.commands.len(), 1);
    if let Some(status) = says {
        desk.step(said(order_id, status, 0));
    }
    (desk, order_id)
}

fn working() -> (Desk, OrderId) {
    sent(Some(ReportedStatus::Working))
}

fn too_late(order_id: OrderId, is_wish: bool) -> Event {
    wanted(order_id, CancelCause::EntryTimeout, is_wish)
}

/// The cancel that is decided when so much time has passed, and nothing a moment before.
fn is_cancelled_after(desk: &mut Desk, order_id: OrderId, time: i64) {
    assert_eq!(desk.wait(time - 1), Step::default(), "too early");
    let step = desk.wait(1);
    assert_eq!(only_records(&step), [too_late(order_id, false)]);
    // The time ran out by itself, whatever the owner does then.
    assert_eq!(records(&step)[0].causation_id, None);
    let step = desk.step(What::Release(record_of(&step)));
    assert!(matches!(step.commands[..], [VenueCommand::Cancel { .. }]));
    assert_eq!(desk.state(order_id), OrderState::CancelPending);
}

#[test]
fn t_fsm_371_an_entry_of_a_strategy_is_cancelled_when_its_time_is_over() {
    let (mut desk, order_id) = working();
    desk.command = Some(of_the_owner());
    is_cancelled_after(&mut desk, order_id, TIMEOUT);
    // It is decided once.
    assert_eq!(desk.wait(1), Step::default());
}

#[test]
fn an_entry_of_the_owner_works_for_the_whole_day() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    assert_eq!(desk.wait(3 * 3_600 * SECOND), Step::default());
    desk.restart();
    desk.step(answered(order_id, ReportedStatus::Working, 0));
    assert_eq!(desk.wait(1_800 * SECOND), Step::default());
}

#[test]
fn what_has_filled_stays_protected_and_only_the_rest_is_cancelled() {
    let mut trade = Guarded::entering(that_waits(10, 300));
    trade.fills(1, "A", 4);
    trade.leaves();
    trade.works(2, 0);
    let entry = trade.orders[0];

    let step = trade.desk.wait(TIMEOUT);
    assert_eq!(only_records(&step), [too_late(entry, false)]);
    trade.desk.step(What::Release(record_of(&step)));
    // One more fill comes before the cancel. It is booked, and the sell follows it.
    let after = trade.fills(1, "B", 2);
    assert!(
        after.iter().any(|it| it.starts_with("GAP 6 4")),
        "{after:?}"
    );
    assert!(trade.is_cancelled(1, 6).is_empty());
    assert_eq!(trade.desk.sums(entry), (6, 0, 0));
    assert_eq!(trade.desk.sums(trade.orders[1]).1, 4);
    trade.leaves();
    trade.is_cancelled(2, 0);
    let next = *trade.orders.last().unwrap();
    assert_eq!(trade.desk.sums(next).1, 6);
}

/// An order that has no answer takes no cancel. The wish waits, with a record of its own.
#[test]
fn before_the_answer_of_the_venue_the_cancel_waits_for_it() {
    let mut desk = Desk::new();
    let (order_id, record) = desk.enter(that_waits(10, 2));
    desk.step(What::Release(record));
    let step = desk.wait(2 * SECOND);
    assert_eq!(only_records(&step), [too_late(order_id, true)]);
    assert_eq!(desk.state(order_id), OrderState::Submitting);
    let step = desk.step(said(order_id, ReportedStatus::Working, 0));
    assert_eq!(events(&step).last(), Some(&too_late(order_id, false)));
}

/// Nothing is assumed about an unknown order. When it works after all, it is cancelled.
#[test]
fn an_order_of_unknown_fate_is_cancelled_when_it_is_found() {
    let (mut desk, order_id) = sent(None);
    desk.wait(ACK_TIMEOUT);
    let unknown = OrderState::Unknown(UnknownCause::SubmitUnanswered);
    assert_eq!(desk.state(order_id), unknown);
    let sums = desk.sums(order_id);
    let step = desk.wait(TIMEOUT - ACK_TIMEOUT);
    assert_eq!(events(&step), [too_late(order_id, true)]);
    assert_eq!(step.commands, []);
    assert_eq!(desk.state(order_id), unknown);
    assert_eq!(desk.sums(order_id), sums);
    let step = desk.step(answered(order_id, ReportedStatus::Working, 0));
    assert_eq!(events(&step).last(), Some(&too_late(order_id, false)));
}

#[test]
fn a_cancel_that_is_refused_or_withdrawn_is_decided_again() {
    for is_refused in [true, false] {
        let (mut desk, order_id) = working();
        let record = record_of(&desk.wait(TIMEOUT));
        if is_refused {
            desk.step(What::Release(record));
            desk.step(said(order_id, ReportedStatus::CancelRefused, 0));
        } else {
            let reason = reason();
            desk.step(What::Withdraw { record, reason });
        }
        desk.step(answered(order_id, ReportedStatus::Working, 0));
        assert_eq!(desk.state(order_id), OrderState::Acked);
        is_cancelled_after(&mut desk, order_id, RUNG_INTERVAL);
    }
}

/// The change waits for its record when the time ends. The cancel takes its place.
#[test]
fn a_change_that_has_not_left_when_the_time_ends_never_leaves() {
    let (mut desk, order_id) = working();
    desk.wait(TIMEOUT - 1);
    let change = record_of(&desk.wants_changed(order_id, 5, 110));
    let step = desk.wait(1);
    assert_eq!(events(&step), [too_late(order_id, false)]);
    let late = desk.step(What::Release(change));
    assert_eq!(late.commands, []);
    assert_eq!(late.refused, Some(Refusal::NothingHeld(change)));
    let step = desk.step(What::Release(record_of(&step)));
    assert!(matches!(step.commands[..], [VenueCommand::Cancel { .. }]));
}

/// The time runs from the record of the release. A restart neither forgets it nor begins it anew.
#[test]
fn a_restart_changes_nothing_of_the_time() {
    let (mut desk, order_id) = working();
    for _ in 0..2 {
        desk.wait(100 * SECOND);
        desk.restart();
        desk.step(answered(order_id, ReportedStatus::Working, 0));
    }
    is_cancelled_after(&mut desk, order_id, 100 * SECOND);
}

/// Only a record of a time that has not come yet says that the clock was set back.
#[test]
fn a_restart_at_the_moment_of_the_release_leaves_all_of_the_time() {
    let (mut desk, order_id) = working();
    desk.restart();
    desk.step(answered(order_id, ReportedStatus::Working, 0));
    is_cancelled_after(&mut desk, order_id, TIMEOUT);
}

#[test]
fn a_time_that_ran_out_while_the_app_was_closed_leads_to_a_cancel_at_once() {
    let (mut desk, order_id) = working();
    desk.now += TIMEOUT;
    let step = desk.restart();
    assert_eq!(events(&step).last(), Some(&too_late(order_id, true)));
    assert_eq!(step.commands, []);
    let step = desk.step(answered(order_id, ReportedStatus::Working, 0));
    assert_eq!(events(&step).last(), Some(&too_late(order_id, false)));
}

/// It is possible that it was sent, and then not before it was created.
#[test]
fn an_order_without_the_record_of_its_release_counts_from_its_creation() {
    let mut desk = Desk::new();
    let (order_id, _) = desk.enter(that_waits(10, 300));
    // Without a restart nothing has left, so no time runs.
    let mut runs = desk.copy();
    assert_eq!(runs.wait(TIMEOUT), Step::default());
    assert_eq!(runs.state(order_id), OrderState::Created);

    desk.now += 200 * SECOND;
    desk.restart();
    desk.step(answered(order_id, ReportedStatus::Working, 0));
    is_cancelled_after(&mut desk, order_id, 100 * SECOND);
}

/// Another version that is in force by now has another time. The trade goes by its own.
#[test]
fn the_version_of_the_trade_gives_the_time_and_not_the_one_in_force() {
    for (own, time) in [(1, 300), (2, 40)] {
        let mut desk = Desk::new();
        let mut entered = that_waits(10, time);
        if let Entry::Strategy { proposal, .. } = &mut entered.entry {
            proposal.strategy.version = DefinitionVersion::new(own).unwrap();
        }
        let (order_id, record) = desk.enter(entered);
        desk.step(What::Release(record));
        desk.step(said(order_id, ReportedStatus::Working, 0));
        desk.timeouts = vec![(1, 300), (2, 40), (3, 30)];
        desk.wait(35 * SECOND);
        desk.restart();
        desk.step(answered(order_id, ReportedStatus::Working, 0));
        let left = i64::from(time) - 35;
        is_cancelled_after(&mut desk, order_id, left * SECOND);
    }
}

#[test]
fn an_entry_whose_version_cannot_be_read_is_cancelled_and_named() {
    let (mut desk, order_id) = working();
    // One that has ended needs no time.
    let (ended, record) = desk.enter(that_waits(10, 300));
    desk.step(What::Release(record));
    desk.step(said(ended, ReportedStatus::Cancelled, 0));
    assert_eq!(desk.read_back().unwrap().without_a_timeout(), []);

    desk.timeouts.clear();
    let restored = desk.read_back().unwrap();
    assert_eq!(restored.without_a_timeout(), [order_id]);
    let step = desk.resume(restored);
    assert_eq!(events(&step).last(), Some(&too_late(order_id, true)));
}

/// A correction takes a contract back that had filled, so one can fill again. A restart in between
/// has not forgotten the time.
#[test]
fn an_end_that_is_taken_back_after_a_restart_leaves_the_time_as_it_was() {
    let mut trade = Guarded::entering(that_waits(4, 300));
    trade.fills(1, "A", 4);
    let entry = trade.orders[0];
    assert_eq!(trade.desk.state(entry), OrderState::Filled);
    trade.restarts();
    trade.desk.now += TIMEOUT;
    let mistake = ExecutionReport {
        qty: Qty::new(3),
        ..super::trade::fill(1, "A", 4, 120, 1)
    };
    let step = trade.desk.step(heard_of(is_correction(2, mistake)));
    assert!(matches!(trade.desk.state(entry), OrderState::Unknown(_)));
    assert!(events(&step).contains(&too_late(entry, true)), "{step:?}");
}

/// The clock of the wall can be set while the app runs, and the other one stands still while the
/// computer sleeps. The one that says more time counts.
#[test]
fn a_clock_that_is_set_back_makes_no_time_longer() {
    let hour = 3_600 * SECOND;
    let (mut desk, order_id) = working();
    desk.wait(100 * SECOND);
    desk.set_by = -hour;
    is_cancelled_after(&mut desk, order_id, 200 * SECOND);

    let (mut desk, order_id) = working();
    desk.set_by = TIMEOUT;
    let step = desk.step(What::Tick);
    assert_eq!(only_records(&step), [too_late(order_id, false)]);
}

#[test]
fn after_a_restart_nobody_waits_longer_than_the_time_that_was_left() {
    let (mut desk, order_id) = working();
    desk.wait(100 * SECOND);
    desk.restart();
    desk.step(answered(order_id, ReportedStatus::Working, 0));
    desk.set_by = -50 * SECOND;
    is_cancelled_after(&mut desk, order_id, 200 * SECOND);

    // The record is of a time that has not come yet, so nobody knows how much has passed.
    let (mut desk, order_id) = working();
    desk.set_by = -1;
    let step = desk.restart();
    assert_eq!(events(&step).last(), Some(&too_late(order_id, true)));
    let step = desk.step(answered(order_id, ReportedStatus::Working, 0));
    assert_eq!(events(&step).last(), Some(&too_late(order_id, false)));
}

/// The time ends while the owner has settled the order with the broker, and then it works after all
/// (T-FSM-255).
#[test]
fn an_order_that_comes_back_after_its_time_is_cancelled() {
    let (mut desk, order_id) = sent(None);
    desk.wait(ACK_TIMEOUT);
    let resolved = super::unknown::settled_with_the_broker(order_id, "ticket 7");
    desk.step(What::ResolvedOffPlatform(resolved));
    assert_eq!(desk.state(order_id), OrderState::OffPlatformResolved);
    desk.wait(TIMEOUT);
    let step = desk.step(answered(order_id, ReportedStatus::Working, 0));
    assert_eq!(desk.state(order_id), OrderState::Acked);
    assert_eq!(events(&step).last(), Some(&too_late(order_id, false)));
}

#[test]
fn a_stronger_wish_stays_and_a_weaker_one_gives_way() {
    let (mut desk, order_id) = working();
    desk.cancel(order_id);
    let before = desk.journal.len();
    desk.now += TIMEOUT;
    desk.step(What::Tick);
    let since = desk.journal[before..].iter();
    let wishes = since.filter(|it| matches!(it.event, Event::OrderCancelRequested(_)));
    assert_eq!(wishes.count(), 0);

    let (mut desk, order_id) = sent(None);
    desk.wants_dead(order_id, CancelCause::TradeWindowClosed);
    let step = desk.wait(TIMEOUT);
    assert!(events(&step).contains(&too_late(order_id, true)));
}
