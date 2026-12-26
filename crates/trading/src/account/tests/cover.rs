//! What an order covers (13 §1), and what the protection reads of it.

use super::unknown::settled_with_the_broker;
use super::*;

impl Desk {
    /// What the order covers, and what can still fill.
    fn cover(&self, order_id: OrderId) -> (u32, u32) {
        let order = self.account.order(order_id).unwrap();
        (order.working_qty(), order.open_qty())
    }

    fn is_being_ended(&self, order_id: OrderId) -> bool {
        self.account.order(order_id).unwrap().is_being_ended()
    }
}

/// The venue shows the order working with this many contracts in all.
fn works_with(order_id: OrderId, qty: u32, filled: i64) -> What {
    let terms = terms(Side::Buy, qty, 120);
    told(shown(order_id, ReportSource::Stream, terms, filled))
}

/// 08 §Order, "What the venue shows": a smaller quantity frees nothing, and it covers no more.
#[test]
fn an_order_covers_no_more_than_the_venue_showed_last() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    assert_eq!(desk.cover(order_id), (10, 10));
    desk.step(works_with(order_id, 6, 0));
    assert_eq!(desk.cover(order_id), (6, 10));
    desk.step(filled("a", 4));
    assert_eq!(desk.cover(order_id), (2, 6));
    // Its words without a quantity change nothing.
    desk.step(said(order_id, ReportedStatus::Working, 4));
    assert_eq!(desk.cover(order_id), (2, 6));
    desk.step(filled("b", 3));
    assert_eq!(desk.cover(order_id), (0, 3));
    desk.step(works_with(order_id, 10, 7));
    assert_eq!(desk.cover(order_id), (3, 3));
}

/// An id that another one has replaced ends with the quantity of before.
#[test]
fn the_end_of_an_older_id_does_not_say_what_the_order_covers() {
    let mut desk = Desk::new();
    desk.capabilities.lookup = OrderLookup::ByHostId;
    let (order_id, record) = desk.enter(intent(10));
    desk.step(What::Release(record));
    let says = |status, qty, host_ids: &[&str]| {
        let terms = terms(Side::Buy, qty, 120);
        let word = shown(order_id, ReportSource::Stream, terms, 0);
        with_host_ids(OrderReport { status, ..word }, host_ids)
    };
    desk.step(says(ReportedStatus::Working, 10, &["X", "Y"]));
    desk.step(says(ReportedStatus::Cancelled, 6, &["X"]));
    assert_eq!(desk.cover(order_id), (10, 10));
}

/// Only an order that the venue has and that nobody has lost covers something.
#[test]
fn an_order_covers_nothing_before_and_after_the_venue_has_it() {
    let lost = OrderState::Unknown(UnknownCause::SubmitUnanswered);
    for (state, covers) in [
        (OrderState::Created, 0),
        (OrderState::Submitting, 0),
        (lost, 0),
        (OrderState::Acked, 10),
        (OrderState::Partial, 6),
        (OrderState::CancelPending, 10),
        // To 5 contracts.
        (OrderState::ReplacePending, 5),
    ] {
        let (desk, order_id) = Desk::with_order(state);
        assert_eq!(desk.cover(order_id).0, covers, "{state:?}");
    }
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    desk.step(said(order_id, ReportedStatus::Cancelled, 0));
    assert_eq!(desk.cover(order_id), (0, 0));
}

/// While a change is open, either quantity can be in force. The smaller one covers, and the larger
/// one can fill.
#[test]
fn of_an_open_change_the_smaller_quantity_covers() {
    let works_with = |order_id, qty| {
        let terms = terms(Side::Sell, qty, 160);
        told(shown(order_id, ReportSource::Stream, terms, 0))
    };
    for (qty, covers, can_fill) in [(15, 10, 15), (7, 7, 10)] {
        let mut desk = Desk::new();
        let (order_id, record) = desk.protect(10);
        desk.step(What::Release(record));
        desk.step(works_with(order_id, 10));
        let record = record_of(&desk.wants_changed(order_id, qty, 160));
        // The change has not left.
        assert_eq!(desk.cover(order_id).0, 10);
        desk.step(What::Release(record));
        assert_eq!(desk.cover(order_id), (covers, can_fill));
        // The old terms settle nothing.
        desk.step(works_with(order_id, 10));
        assert_eq!(desk.cover(order_id), (covers, can_fill));
        let mut refused = desk.copy();
        desk.step(works_with(order_id, qty));
        assert_eq!(desk.cover(order_id), (qty, qty));
        let in_force = desk.account.order(order_id).unwrap().terms();
        assert_eq!(in_force.qty.get(), qty);
        refused.step(said(order_id, ReportedStatus::ChangeRefused, 0));
        assert_eq!(refused.cover(order_id), (10, 10));
    }
}

/// T-FSM-311: a cancel that is wanted, that waits or that is on its way.
#[test]
fn an_order_is_being_ended_from_the_wish_to_the_last_word_about_the_cancel() {
    let cause = CancelCause::TradeWindowClosed;
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    assert!(!desk.is_being_ended(order_id));
    let record = record_of(&desk.wants_dead(order_id, cause));
    assert!(desk.is_being_ended(order_id));
    desk.step(What::Release(record));
    // It has left, so it runs on when nobody wants it any more.
    desk.in_a_turn(|account, turn| {
        account.orders.no_longer_wanted(order_id, cause, turn);
        Ok(())
    });
    assert!(desk.is_being_ended(order_id));
    desk.step(said(order_id, ReportedStatus::CancelRefused, 0));
    desk.step(answered(order_id, ReportedStatus::Working, 0));
    assert!(!desk.is_being_ended(order_id));
}

/// Under a watch no cancel leaves, and the wish waits.
#[test]
fn an_order_under_a_watch_can_be_wanted_dead() {
    let lost = OrderState::Unknown(UnknownCause::SubmitUnanswered);
    let (mut desk, order_id) = Desk::with_order(lost);
    let resolved = settled_with_the_broker(order_id, "T-1");
    desk.step(What::ResolvedOffPlatform(resolved));
    assert!(!desk.is_being_ended(order_id));
    desk.wants_dead(order_id, CancelCause::Owner);
    assert_eq!(desk.state(order_id), OrderState::OffPlatformResolved);
    assert!(desk.is_being_ended(order_id));
    assert_eq!(desk.cover(order_id), (0, 10));
}

#[test]
fn the_sells_are_all_the_orders_that_sell() {
    let mut desk = Desk::new();
    let (entry, _) = desk.enter(intent(10));
    let (sell, record) = desk.protect(5);
    let sells = |desk: &Desk| -> Vec<OrderId> {
        let sells = desk.account.orders.sells();
        sells.map(|order| order.created().order_id).collect()
    };
    assert_eq!(sells(&desk), [sell]);
    let order = desk.account.order(entry).unwrap();
    assert_eq!(order.created().order_id, entry);
    assert_eq!(order.terms(), order.created().terms);
    // One that has ended is still one of them.
    let reason = reason();
    desk.step(What::Withdraw { record, reason });
    assert_eq!(desk.state(sell), OrderState::NotSent);
    assert_eq!(sells(&desk), [sell]);
}
