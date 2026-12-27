//! `orders.cancel_all` (13 §5c, point 7) while an order gives way to the next one. Whatever ends the
//! old one, the next one must not begin to work after the owner has cancelled everything.
//!
//! Every trade here buys at 1.20 and wants 1.50 for it. Its target is order number 2.

use super::ladder::{Leaving, MINUTE};
use super::owner_exit::{flattens, limits, over_a_stop, sets, with_the_owners};
use super::shield::{day, guarded};
use super::trade::NOTHING;
use super::*;

/// What the core does with the list: a cancel for each order of it.
fn cancels_all(trade: &mut Leaving) -> Vec<String> {
    let open: Vec<_> = trade.desk.account.can_be_cancelled().collect();
    let cancels = open.into_iter().map(|order_id| What::Cancel {
        order_id,
        cause: CancelCause::Owner,
    });
    cancels.flat_map(|cancel| trade.does(cancel)).collect()
}

fn asks_for(trade: &mut Leaving, number: usize, cents: i64) -> Vec<String> {
    let order_id = trade.orders[number - 1];
    let step = trade.desk.step(What::Change {
        order_id,
        qty: NonZeroU32::new(trade.order(number).open_qty()).unwrap(),
        price: OrderPrice::Limit(px(cents)),
    });
    assert_eq!(step.refused, None);
    trade.reads(&step)
}

fn is_the_owners_now(trade: &Leaving) -> bool {
    let share = trade.desk.account.trades.ledger.get(trade.trade());
    let of_the_owner = Management::UserManaged { target_pct: None };
    share.unwrap().management == of_the_owner
}

fn nothing_can_sell(trade: &Leaving) {
    let sells = trade.desk.account.orders.sells();
    assert_eq!(sells.map(Order::open_qty).sum::<u32>(), 0);
}

/// The owner has given the target another price, or the entry has filled further, and its cancel is
/// on its way.
fn gives_way(is_the_owners: bool) -> Leaving {
    let mut trade = if is_the_owners {
        guarded(day)
    } else {
        Leaving::covered(4, 10)
    };
    let gives_way = if is_the_owners {
        asks_for(&mut trade, 2, 170)
    } else {
        trade.desk.capabilities.replace_mode = ReplaceMode::CancelThenPlace;
        trade.fills(1, "B", 6)
    };
    assert_eq!(gives_way, ["cancel 2 REPLACEMENT"]);
    trade.leaves();
    trade
}

#[test]
fn t_fsm_270_no_target_follows_one_that_gave_way_when_all_was_cancelled() {
    for is_the_owners in [true, false] {
        for restarts in [false, true] {
            let mut trade = gives_way(is_the_owners);
            if restarts {
                trade.restarts();
            }
            cancels_all(&mut trade);
            assert!(is_the_owners_now(&trade), "{is_the_owners} {restarts}");
            let after = trade.is_cancelled(2, 0);
            assert_eq!(after, NOTHING, "{is_the_owners} {restarts}");
            assert_eq!(trade.waits(MINUTE), NOTHING);
            nothing_can_sell(&trade);
            trade.restarts();
            assert_eq!(trade.waits(MINUTE), NOTHING);
            nothing_can_sell(&trade);
        }
    }
}

/// The order of the ladder can still fill until its end, so it is one that is cancelled.
#[test]
fn t_fsm_270_no_rung_follows_one_that_gave_way_when_all_was_cancelled() {
    let mut trade = Leaving::at_the_first_rung();
    trade.desk.capabilities.replace_mode = ReplaceMode::CancelThenPlace;
    trade.bids(49);
    let clears = ["cancel 2 STOP_LADDER", "CLEARING RUNG1"];
    assert_eq!(trade.waits(RUNG_INTERVAL), clears);
    trade.leaves();
    cancels_all(&mut trade);
    assert!(is_the_owners_now(&trade));
    assert_eq!(trade.stood(), "DONE");
    assert_eq!(trade.is_cancelled(2, 0), NOTHING);
    assert_eq!(trade.waits(MINUTE), NOTHING);
    nothing_can_sell(&trade);
}

/// The position was taken over and given back while the cancel was on its way.
#[test]
fn t_fsm_257_no_target_follows_a_hand_back_when_all_was_cancelled_after_it() {
    let mut trade = guarded(day);
    cancels_all(&mut trade);
    trade.leaves();
    sets(&mut trade, Policy::SystemManaged);
    assert!(!is_the_owners_now(&trade));
    cancels_all(&mut trade);
    assert!(is_the_owners_now(&trade));
    assert_eq!(trade.is_cancelled(2, 0), NOTHING);
    nothing_can_sell(&trade);
}

/// The new price of the owner's own order goes with the order. What follows is what follows every
/// end of it (point 3): here the target of the policy, which stays.
#[test]
fn t_fsm_293_and_314_a_new_price_that_waits_goes_with_the_cancelled_order() {
    let ends: fn(&mut Leaving) -> Vec<String> = |trade| {
        let order_id = trade.orders[2];
        trade.does(What::Cancel {
            order_id,
            cause: CancelCause::Owner,
        })
    };
    for cancels in [ends, cancels_all] {
        // Cancelled first and changed then: the wish of the owner stands already.
        for was_cancelled in [false, true] {
            let mut trade = with_the_owners(guarded(day));
            if was_cancelled {
                cancels(&mut trade);
            }
            asks_for(&mut trade, 3, 125);
            assert_eq!(trade.stood(), "CLEARING OWNER_ORDER");
            trade.last_leaves();
            cancels(&mut trade);
            assert_eq!(trade.stood(), "OWNER_ORDER");
            let limit_exit = trade.protection().exits.limit_exit;
            assert_eq!(limit_exit, Some(px(130)));
            let after = trade.is_cancelled(3, 0);
            assert_eq!(after, ["sell 10 at 1.50", "DONE"], "{was_cancelled}");
            assert!(!is_the_owners_now(&trade));
        }
    }
}

/// A stop that stood before the owner's order goes on when that order ends, and it does not wait for
/// the next one.
#[test]
fn t_fsm_292_and_314_a_stop_goes_on_when_the_owners_order_and_its_new_price_go() {
    let mut trade = over_a_stop();
    asks_for(&mut trade, 4, 70);
    trade.leaves();
    cancels_all(&mut trade);
    trade.bids(50);
    assert_eq!(trade.stood(), "OWNER_ORDER");
    assert_eq!(trade.is_cancelled(4, 0), ["sell 10 at 0.48", "RUNG0"]);
}

/// A flatten that was ordered between the two stands: the order that would have replaced it never
/// works.
#[test]
fn t_fsm_291_a_flatten_goes_on_when_the_newer_limit_exit_goes() {
    let mut trade = with_the_owners(guarded(day));
    trade.bids(100);
    flattens(&mut trade);
    limits(&mut trade, 140);
    trade.last_leaves();
    assert_eq!(trade.stood(), "CLEARING OWNER_ORDER");
    cancels_all(&mut trade);
    assert_eq!(trade.stood(), "CLEARING RUNG0");
    assert_eq!(trade.is_cancelled(3, 0), ["sell 10 at 0.98", "RUNG0"]);
}
