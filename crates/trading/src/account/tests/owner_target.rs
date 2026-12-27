//! The price that the owner gives a target (13 §5c, point 8): what it survives and what ends it.
//!
//! Every trade here buys at 1.20 and wants 1.50 for it. Its target is order number 2.

use super::super::shield::Shields;
use super::ladder::{Leaving, MINUTE};
use super::ledger::{SECOND, heard_of};
use super::owner_exit::{flattens, limits, sets};
use super::protection::Guarded;
use super::shield::{day, guarded, is_at};
use super::trade::{NOTHING, fill};
use super::*;
use intellect_core::enums::Shield as Kind;
use intellect_core::num::Pct;
use intellect_core::trading_types::TradeState;

fn moves_to(trade: &mut Leaving, number: usize, price: OrderPrice) -> Step {
    let order_id = trade.orders[number - 1];
    let qty = NonZeroU32::new(trade.order(number).open_qty()).unwrap();
    trade.desk.step(What::Change {
        order_id,
        qty,
        price,
    })
}

fn limit(cents: i64) -> OrderPrice {
    OrderPrice::Limit(px(cents))
}

fn own(trade: &Leaving) -> Option<Px> {
    let account = &trade.desk.account;
    account.trades.owner_targets.of(trade.trade())
}

/// The target of 10 is at 1.70 by the owner's word. It is order number 3, and the first one ended.
fn moved(mut trade: Leaving) -> Leaving {
    let step = moves_to(&mut trade, 2, limit(170));
    assert_eq!(step.refused, None);
    assert_eq!(trade.reads(&step), ["cancel 2 REPLACEMENT"]);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at 1.70"]);
    trade.arrives(3);
    trade
}

fn purpose(trade: &Leaving, number: usize) -> OrderPurpose {
    trade.order(number).created().purpose
}

const BY_THE_OWNER: OrderPurpose = OrderPurpose::Protect(OrderMark::OwnerModify);

#[test]
fn t_fsm_147_the_owner_moves_a_target_in_place_and_by_a_new_order() {
    let trade = moved(guarded(day));
    assert_eq!(purpose(&trade, 3), BY_THE_OWNER);
    assert_eq!(trade.trade_state(), TradeState::Open);

    let mut trade = guarded(day);
    trade.desk.capabilities.replace_mode = ReplaceMode::AtomicAmend;
    let step = moves_to(&mut trade, 2, limit(170));
    assert_eq!(trade.reads(&step), ["lower 2 to 10 at 1.70"]);
    assert_eq!(trade.lowered[0].mark, Some(OrderMark::OwnerModify));
    assert_eq!(trade.lowered[0].adds_exposure, Some(false));
    trade.leaves();
    assert_eq!(trade.has_changed(2, 10, 170), NOTHING);
    assert_eq!(trade.waits(MINUTE), NOTHING);
    trade.restarts();
    assert_eq!(own(&trade), Some(px(170)));
}

/// Never worse than what the owner asked for (ADR-0057).
#[test]
fn a_target_of_the_owner_is_put_on_the_next_step_above() {
    for (micros, cents) in [(1_700_000, 170), (1_700_001, 171)] {
        let mut trade = guarded(day);
        moves_to(&mut trade, 2, OrderPrice::Limit(Px::from_micros(micros)));
        assert_eq!(own(&trade), Some(px(cents)));
    }
}

/// The venue refuses the change, so the order still has the old price. The new one is still wanted.
#[test]
fn a_target_of_the_owner_survives_a_refused_change() {
    let mut trade = guarded(day);
    trade.desk.capabilities.replace_mode = ReplaceMode::AtomicAmend;
    let step = moves_to(&mut trade, 2, limit(170));
    trade.reads(&step);
    trade.leaves();
    let again = trade.is_said(2, ReportedStatus::ChangeRefused, 0);
    assert_eq!(again, ["cancel 2 REPLACEMENT"]);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at 1.70"]);
}

#[test]
fn a_target_of_the_owner_survives_the_end_of_its_order() {
    for status in [
        ReportedStatus::Cancelled,
        ReportedStatus::Expired,
        ReportedStatus::Rejected {
            class: RejectClass::Temporary,
            reason: reason(),
        },
    ] {
        let mut trade = moved(guarded(day));
        let mut placed = trade.is_said(3, status.clone(), 0);
        placed.extend(trade.waits(5 * SECOND));
        assert_eq!(placed, ["sell 10 at 1.70"], "{status:?}");
        assert_eq!(purpose(&trade, 4), BY_THE_OWNER);
    }
}

#[test]
fn a_target_of_the_owner_survives_a_restart_at_every_moment() {
    // Before anything has left, while the old one is cancelled, and when the new one works.
    for moment in 0..3 {
        let mut trade = guarded(day);
        let step = moves_to(&mut trade, 2, limit(170));
        trade.reads(&step);
        if moment >= 1 {
            trade.leaves();
        }
        if moment == 2 {
            trade.is_cancelled(2, 0);
            trade.arrives(3);
        }
        trade.restarts();
        assert_eq!(own(&trade), Some(px(170)), "{moment}");
    }
}

/// Its own percentage would give another price for each of these means.
#[test]
fn a_target_of_the_owner_survives_a_further_fill_and_its_new_mean_price() {
    let mut trade = Guarded::covered();
    let order_id = trade.orders[1];
    let asked = What::Change {
        order_id,
        qty: NonZeroU32::new(4).unwrap(),
        price: limit(170),
    };
    // The first record says which price the owner wants.
    assert_eq!(trade.does(asked), ["COVERED 4 4 4", "cancel 2 REPLACEMENT"]);
    trade.leaves();
    let placed = trade.is_cancelled(2, 0);
    assert!(placed.contains(&"sell 4 at 1.70".to_owned()), "{placed:?}");
    trade.leaves();
    trade.works(3, 0);
    let more = trade.fills_at(1, "B", 4, 110);
    assert!(
        more.contains(&"cancel 3 REPLACEMENT".to_owned()),
        "{more:?}"
    );
    trade.leaves();
    let placed = trade.is_cancelled(3, 0);
    assert!(placed.contains(&"sell 8 at 1.70".to_owned()), "{placed:?}");
    assert_eq!(trade.order(4).created().purpose, BY_THE_OWNER);
}

/// 13 §5c: the newer decision wins. A restart ends it at the same record.
#[test]
fn a_rule_that_moves_the_target_ends_the_owners() {
    let mut trade = moved(guarded(day));
    // The time stop is due, and the result is a gain: the target goes to 5 % above cost.
    is_at(&mut trade, 15 * MINUTE - 1);
    assert_eq!(trade.bids(121), NOTHING);
    assert_eq!(own(&trade), Some(px(170)));
    assert_eq!(trade.waits(1), ["cancel 3 REPLACEMENT"]);
    assert_eq!(own(&trade), None);
    trade.leaves();
    assert_eq!(trade.is_cancelled(3, 0), ["sell 10 at 1.26"]);
    trade.arrives(4);

    // The owner moves it once more, and the extension that begins now says nothing of the target.
    let step = moves_to(&mut trade, 4, limit(180));
    assert_eq!(trade.reads(&step), ["cancel 4 REPLACEMENT"]);
    trade.waits(1);
    assert_eq!(own(&trade), Some(px(180)));
    trade.restarts();
    assert_eq!(own(&trade), Some(px(180)));
}

/// A start reads the record that moves the target, and then one that says the same state again. Only
/// the first of the two ends what the owner had said by then.
#[test]
fn a_record_of_the_shield_ends_the_owners_only_when_it_moves_the_target() {
    let mut trade = moved(guarded(day));
    is_at(&mut trade, 15 * MINUTE - 1);
    trade.bids(121);
    trade.waits(1);
    let is_state = |it: &&Record| matches!(it.event, Event::ShieldStateChanged(_));
    let moves = trade.desk.journal.iter().rfind(is_state).unwrap();
    let mut shields = Shields::default();
    assert_eq!(shields.replay(moves), Some(trade.trade()));
    assert_eq!(shields.replay(moves), None);
}

/// It sells everything when the longest hold is over. That is the newer decision too, whatever
/// becomes of the exit.
#[test]
fn the_longest_hold_that_sells_ends_a_target_of_the_owner() {
    let mut trade = moved(guarded(day));
    is_at(&mut trade, 60 * MINUTE);
    trade.waits(0);
    assert_eq!(trade.trade_state(), TradeState::Exiting);
    assert_eq!(own(&trade), None);
}

/// The longest hold moves the target instead of selling.
#[test]
fn the_longest_hold_ends_a_target_of_the_owner() {
    fn with_breakeven(version: u64, kind: Kind) -> ShieldSettings {
        ShieldSettings {
            max_hold_action: MaxHoldAction::CustomPct(Pct::from_micros(100_000)),
            ..day(version, kind)
        }
    }
    let mut trade = moved(guarded(with_breakeven));
    is_at(&mut trade, 60 * MINUTE);
    trade.waits(0);
    assert_eq!(own(&trade), None);
    trade.restarts();
    assert_eq!(own(&trade), None);
}

#[test]
fn a_takeover_with_a_target_keeps_the_owners_and_every_other_policy_ends_it() {
    let policies = [
        (Policy::UserManaged { with_target: true }, Some(px(170))),
        (Policy::UserManaged { with_target: false }, None),
        (Policy::ProtectionOnly, None),
        (Policy::SystemManaged, Some(px(170))),
    ];
    for (policy, kept) in policies {
        let mut trade = moved(guarded(day));
        sets(&mut trade, policy);
        assert_eq!(own(&trade), kept, "{policy:?}");
        trade.restarts();
        assert_eq!(own(&trade), kept, "{policy:?}");
    }
    // Given back after a takeover, the engine has its own target again.
    let mut trade = moved(guarded(day));
    sets(&mut trade, Policy::UserManaged { with_target: true });
    sets(&mut trade, Policy::SystemManaged);
    assert_eq!(own(&trade), None);
}

#[test]
fn a_target_is_not_moved_while_an_exit_stands_or_the_venue_is_away() {
    let not_now = |trade: &mut Leaving| {
        let order_id = trade.orders[1];
        let step = moves_to(trade, 2, limit(170));
        assert_eq!(step.refused, Some(Refusal::NotNow(order_id)));
        assert_eq!(own(trade), None);
    };
    let mut trade = guarded(day);
    trade.bids(100);
    flattens(&mut trade);
    not_now(&mut trade);
    let mut trade = guarded(day);
    limits(&mut trade, 130);
    not_now(&mut trade);
    let mut trade = guarded(day);
    trade.connection(ConnectionChange::Lost);
    not_now(&mut trade);
    // A target is never at the market.
    let mut trade = guarded(day);
    let order_id = trade.orders[1];
    let step = moves_to(&mut trade, 2, OrderPrice::Market);
    assert_eq!(step.refused, Some(Refusal::NotNow(order_id)));
}

#[test]
fn a_target_that_is_there_already_is_nothing_to_change() {
    let mut trade = moved(guarded(day));
    let order_id = trade.orders[2];
    let step = moves_to(&mut trade, 3, limit(170));
    assert_eq!(step.refused, Some(Refusal::NothingToChange(order_id)));
    assert_eq!(step.records, []);
}

/// The target of the ticket is there already. The word of the owner makes it the owner's price, which
/// no other mean price moves any more.
#[test]
fn the_owner_can_say_the_price_that_the_target_has() {
    let mut trade = guarded(day);
    let step = moves_to(&mut trade, 2, limit(150));
    assert_eq!(step.refused, None);
    assert_eq!(own(&trade), Some(px(150)));
}

/// The cancel of the old target is on its way, so nobody knows yet what a second price is for. The
/// first word stays, and one order comes of it.
#[test]
fn a_target_that_gives_way_takes_no_second_price() {
    let mut trade = guarded(day);
    let order_id = trade.orders[1];
    let step = moves_to(&mut trade, 2, limit(170));
    trade.reads(&step);
    let step = moves_to(&mut trade, 2, limit(180));
    assert_eq!(step.refused, Some(Refusal::NotNow(order_id)));
    assert_eq!(own(&trade), Some(px(170)));
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at 1.70"]);
}

/// The price stays while an exit sells a part, and it is no order of the owner's own.
#[test]
fn the_target_of_the_owner_sells_what_is_held_and_no_more() {
    let mut trade = moved(guarded(day));
    trade.does(heard_of(fill(3, "S", -4, 170, 2)));
    assert_eq!(trade.order(3).open_qty(), 6);
    let sells = trade.desk.account.orders.sells();
    assert_eq!(sells.map(Order::open_qty).sum::<u32>(), 6);
}

/// Some venues call the end of a day order a cancel. Then nothing covers the position, and a target
/// goes at the next open.
#[test]
fn t_fsm_267_a_cancel_after_the_session_leaves_the_obligation() {
    let mut trade = Guarded::covered();
    trade.desk.closed = Some(Closed {
        ended: None,
        next_open: None,
    });
    trade.desk.next_session = Some(TsNs(START + SECOND));
    trade.waits(SECOND);
    let ended = trade.is_cancelled(2, 0);
    assert_eq!(ended, ["OBLIGATED 4 0 0: SESSION_CLOSED"]);
    trade.desk.closed = None;
    let placed = trade.waits(SECOND);
    assert!(placed.contains(&"sell 4 at 1.50".to_owned()), "{placed:?}");
}
