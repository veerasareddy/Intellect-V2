//! The bound on the sells (13 §1): the room for a new one, and the excess rule.

use super::super::ledger::Allocation;
use super::hold::{PROTECTION, under};
use super::ledger::{SECOND, charged, fees, heard_of, told_of};
use super::others::{owners, owners_end, owners_sell, sale, sell};
use super::protection::{EXIT, Guarded, manual_of};
use super::trade::{Cycle, NOTHING, ends, fill, holds, leaves_out};
use super::unknown::settled_with_the_broker;
use super::*;
use intellect_core::trading_types::ProtectionState;

/// One of the 4 contracts of the only trade is sold, and that is a sale of this trade.
const ENDS_THE_TARGET: [&str; 2] = ["OVERLAP_DETECTED 3 4 4", "cancel 2 EXCESS_RULE"];

/// Two trades on one contract: 4 held and a sell of 4, 3 held and a sell of 5. No rule lets that
/// sell of 5 out, but it could be there.
struct TwoTrades {
    cycle: Cycle,
    /// The sell of each.
    sells: [OrderId; 2],
}

impl TwoTrades {
    fn new() -> Self {
        let mut cycle = Cycle::sold(2);
        cycle.enters(4);
        cycle.fills(3, "B2", 4, 400, 3);
        cycle.protects(4);
        cycle.enters(3);
        cycle.fills(5, "B3", 3, 400, 4);
        cycle.protects(5);
        let sells = [cycle.orders[3], cycle.orders[5]];
        Self { cycle, sells }
    }

    /// The broker answers every question about what it holds.
    fn shows(&mut self, qty: i64) {
        while self.cycle.desk.is_asking_for_positions() {
            self.cycle.does(holds(qty));
        }
    }

    fn share(&self, number: usize) -> &Allocation {
        let ledger = &self.cycle.desk.account.trades.ledger;
        ledger.get(self.cycle.trades[number]).unwrap()
    }

    fn room(&self, number: usize, without: Option<OrderId>) -> i64 {
        let bound = self.cycle.desk.account.bound();
        bound.room(self.share(number), PROTECTION, without)
    }
}

/// The quantity of each sell that a reason names, and the name of each.
pub(super) fn named(reason: &Reason) -> Vec<(i64, String)> {
    assert!(reason.fits_schema(), "{reason:?}");
    let EvidenceValue::Items(sells) = &reason.evidence["sells"] else {
        panic!("{reason:?}");
    };
    let sells = sells
        .iter()
        .map(|sell| match (&sell["qty"], &sell["order"]) {
            (EvidenceValue::Integer(qty), EvidenceValue::Text(name)) => (*qty, name.clone()),
            _ => panic!("{reason:?}"),
        });
    sells.collect()
}

fn quantities(reason: &Reason) -> Vec<i64> {
    named(reason).into_iter().map(|(qty, _)| qty).collect()
}

/// Why the input was refused. Nothing else came of it.
pub(super) fn refused(step: &Step) -> &Reason {
    assert!(step.records.is_empty());
    kept_back(step)
}

/// Why the command of the input does not leave.
fn kept_back(step: &Step) -> &Reason {
    let Some(Refusal::Because(reason)) = &step.refused else {
        panic!("{step:?}");
    };
    assert_eq!(step.commands, []);
    reason
}

#[test]
fn the_room_is_what_the_smaller_of_the_two_bounds_leaves() {
    let mut both = TwoTrades::new();
    let [first, second] = both.sells.map(Some);
    assert_eq!(both.room(1, None), -2);
    assert_eq!(both.room(1, first), 2);
    assert_eq!(both.room(2, None), -2);
    assert_eq!(both.room(2, second), 3);
    // What the broker shows counts only where it is less.
    for (shown, left) in [(9, 2), (6, 1)] {
        let mut both = TwoTrades::new();
        both.shows(shown);
        assert_eq!(both.room(1, Some(both.sells[0])), left);
    }
    // Then it goes on limiting, whatever is bought.
    both.shows(6);
    both.cycle.fills(5, "B4", 1, 400, 5);
    assert_eq!(both.room(1, first), 1);
    // A lost connection and the next one do not end that either.
    let mut both = TwoTrades::new();
    both.shows(6);
    let venue = VenueId::Ibkr;
    for change in [ConnectionChange::Lost, ConnectionChange::SignedIn] {
        both.cycle
            .does(heard(VenueReport::Connection { venue, change }));
        assert_eq!(both.room(1, first), 1);
    }
    // Two answers in a row without the contract are the word that it holds none.
    let mut both = TwoTrades::new();
    while both.cycle.desk.is_asking_for_positions() {
        assert_eq!(both.room(1, first), 2);
        both.cycle.does(leaves_out());
    }
    assert_eq!(both.room(1, first), -5);
}

/// The refusal names each sell that takes the room, and never a room below nothing.
#[test]
fn the_reason_names_what_takes_the_room() {
    let both = TwoTrades::new();
    for (without, room, sells) in [(None, 0, vec![4, 5]), (Some(both.sells[0]), 2, vec![5])] {
        let bound = both.cycle.desk.account.bound();
        let reason = bound.no_room(both.share(1), PROTECTION, 8, without);
        assert_eq!(reason.evidence["asked_qty"], EvidenceValue::Integer(8));
        assert_eq!(reason.evidence["room_qty"], EvidenceValue::Integer(room));
        assert_eq!(quantities(&reason), sells);
    }
}

/// 06 L16: every sell that can still fill is counted before another one is built.
#[test]
fn t_prt_015_a_sell_goes_out_only_for_the_room_that_is_left() {
    let mut trade = Guarded::buying();
    trade.does(owners_sell("77", 3));
    let bought = trade.fills(1, "A", 4);
    assert_eq!(bought, ["sell 1 at 1.50", "OBLIGATED 4 0 1"]);
    trade.leaves();
    let works = trade.works(2, 0);
    assert_eq!(works, ["GAP 4 1 1: SELL_WOULD_EXCEED_LONG"]);
    let ProtectionState::Gap { waits_for } = &trade.last().state else {
        panic!("{:?}", trade.last());
    };
    // Without the one that a larger one would replace.
    let sells = named(waits_for.as_ref().unwrap());
    assert_eq!(sells, [(3, "77".to_owned())]);
    // The room is there again only at the evidence of its end.
    assert_eq!(trade.waits(RUNG_INTERVAL), NOTHING);
    let ends = trade.does(owners_end("77", ReportedStatus::Cancelled, 0));
    assert_eq!(ends, ["GAP 4 1 1", "cancel 2 REPLACEMENT"]);
}

#[test]
fn t_fsm_151_a_new_sell_without_room_is_not_made_and_the_reason_is_named() {
    let mut trade = Guarded::buying();
    trade.does(owners_sell("77", 4));
    let bought = trade.fills(1, "A", 4);
    assert_eq!(bought, ["OBLIGATED 4 0 0: SELL_WOULD_EXCEED_LONG"]);
    assert_eq!(trade.waits(RUNG_INTERVAL), NOTHING);
    assert_eq!(trade.orders.len(), 1);
}

#[test]
fn t_fsm_151_a_larger_sell_without_room_is_refused_and_nothing_is_sent() {
    let trade = Guarded::covered().in_place();
    let target = trade.orders[1];
    let change = |filled: i64, qty: u32| {
        let mut trade = trade.copy();
        if filled > 0 {
            trade.fills(2, "S", filled);
        }
        trade.desk.wants_changed(target, qty, 160)
    };
    let step = change(0, 5);
    let reason = refused(&step);
    assert_eq!(reason.code, ReasonCode::SellWouldExceedLong);
    assert_eq!(reason.evidence["asked_qty"], EvidenceValue::Integer(5));
    assert_eq!(reason.evidence["room_qty"], EvidenceValue::Integer(4));
    assert!(quantities(reason).is_empty());
    // A change names the whole quantity, and what has filled needs no room any more.
    let step = change(1, 5);
    let reason = refused(&step);
    assert_eq!(reason.evidence["asked_qty"], EvidenceValue::Integer(4));
    assert_eq!(reason.evidence["room_qty"], EvidenceValue::Integer(3));
    assert_eq!(change(1, 4).refused, None);
    // Another price needs none, and neither do fewer contracts.
    assert_eq!(change(0, 4).refused, None);
    assert_eq!(change(0, 3).refused, None);
}

/// 08 §Order, the row of CREATED: what there is to sell can be less when the sell leaves than when
/// it was made.
#[test]
fn t_fsm_233_every_sell_is_judged_once_more_when_it_leaves() {
    // The broker shows less than the ledger has. That alone ends nothing.
    let mut trade = Guarded::covered();
    trade.fills(2, "S", 4);
    trade.does(holds(3));
    trade.fills(1, "B", 4);
    assert_eq!(trade.does(holds(3)), NOTHING);
    assert_eq!(trade.leaves(), ["sell 3 at 1.50", "OBLIGATED 4 0 3"]);
    assert_eq!(trade.desk.state(trade.orders[2]), OrderState::NotSent);
    assert_eq!(trade.leaves(), ["PLACING 4 0 3"]);
    // Nothing is left of the room.
    let mut trade = Guarded::covered();
    trade.fills(2, "S", 4);
    trade.does(holds(3));
    trade.fills(1, "B", 4);
    trade.does(holds(0));
    assert_eq!(trade.leaves(), ["SLOW_RETRY 4 0 0"]);
    // Neither a new connection nor enough at the broker ends that: the same sell waits for its slow
    // try (T-FSM-307).
    trade.connection(ConnectionChange::Lost);
    assert_eq!(trade.connection(ConnectionChange::SignedIn), NOTHING);
    let mut larger = trade.copy();
    assert_eq!(trade.hears_what_is_held(4), NOTHING);
    // Another one goes at once, as soon as the broker names enough for it.
    assert_eq!(larger.fills(1, "C", 2), ["SLOW_RETRY 6 0 0"]);
    let other = ["sell 6 at 1.50", "OBLIGATED 6 0 6"];
    assert_eq!(larger.hears_what_is_held(6), other);

    // The execution is taken back before the sell has left.
    let mut trade = Guarded::obligated();
    assert_eq!(trade.takes_back("A", 4), ["OVERLAP_DETECTED 0 0 0"]);
    assert_eq!(trade.desk.state(trade.orders[1]), OrderState::NotSent);
    assert_eq!(trade.waits(0), ["NONE 0 0 0"]);
}

/// The same for a change of the owner, and only for one that could fill more than now.
#[test]
fn t_fsm_233_a_larger_sell_is_judged_once_more_when_it_leaves() {
    let mut trade = Guarded::covered().in_place();
    trade.fills(2, "S", 4);
    trade.does(holds(3));
    trade.fills(1, "B", 4);
    trade.leaves();
    trade.works(3, 0);
    // Outside the session the engine places nothing itself.
    trade.desk.closed = Some(Closed {
        ended: None,
        next_open: None,
    });
    trade.fills(1, "C", 4);
    let target = trade.orders[2];
    let cases = [
        (8, 7, false),
        (8, 8, true),
        (7, 7, true),
        (4, 0, true),
        (3, 0, true),
    ];
    for (qty, shown, leaves) in cases {
        let mut trade = trade.copy();
        let step = trade.desk.wants_changed(target, qty, 160);
        assert_eq!(step.refused, None);
        let record = record_of(&step);
        while trade.desk.is_asking_for_positions() {
            trade.does(holds(shown));
        }
        let step = trade.desk.step(What::Release(record));
        assert_eq!(!step.commands.is_empty(), leaves, "{qty} of {shown}");
        if !leaves {
            let reason = kept_back(&step);
            assert_eq!(reason.code, ReasonCode::SellWouldExceedLong);
            assert_eq!(reason.evidence["asked_qty"], EvidenceValue::Integer(8));
            assert_eq!(reason.evidence["room_qty"], EvidenceValue::Integer(7));
            // It works on as it was, and the change never leaves.
            assert_eq!(trade.order(3).open_qty(), 4);
            let step = trade.desk.step(What::Release(record));
            assert_eq!(step.refused, Some(Refusal::NothingHeld(record)));
        }
    }
}

/// An entry is no sell, and it does not go out either where the sells are too many (REQ-PRT-018).
#[test]
fn t_fsm_233_no_entry_leaves_while_its_contract_is_set_apart() {
    let mut trade = Guarded::covered();
    let step = trade.desk.step(entry(intent(10)));
    let (order_id, record) = created(&step);
    let mut other = trade.copy();
    trade.does(sale(77, "O", 1));
    let step = trade.desk.step(What::Release(record));
    assert_eq!(kept_back(&step).code, ReasonCode::SellOverlap);
    assert_eq!(trade.desk.state(order_id), OrderState::NotSent);
    // It needs no room to sell.
    let step = other.desk.step(What::Release(record));
    assert_eq!((step.refused, step.commands.len()), (None, 1));
}

/// Of two trades that wait for the same room the older one gets it.
#[test]
fn the_older_trade_gets_the_room_first() {
    let mut both = Guarded::buying();
    both.enters(manual_of(10, Some(250_000)));
    both.desk.closed = Some(Closed {
        ended: None,
        next_open: None,
    });
    both.fills(1, "A", 4);
    both.fills(2, "C", 3);
    // Of the 7 two are sold, and nobody knows whose they were.
    both.does(sale(77, "O", 2));
    both.desk.closed = None;
    let placed = [
        "sell 4 at 1.50",
        "sell 1 at 1.50",
        "OBLIGATED 4 0 4",
        "OBLIGATED 3 0 1",
    ];
    assert_eq!(both.waits(0), placed);
}

/// The usual cause: the owner sells at the broker while the target works there.
#[test]
fn t_fsm_158_a_sale_of_the_owner_ends_the_target_at_once() {
    let mut trade = Guarded::covered();
    assert_eq!(trade.does(sale(77, "O", 1)), ENDS_THE_TARGET);
    assert_eq!(trade.leaves(), NOTHING);
    assert_eq!(trade.waits(RUNG_INTERVAL), NOTHING);
    // It is followed until it is dead. Then a sell goes out for what is left.
    let placed = ["sell 3 at 1.50", "OBLIGATED 3 0 3"];
    assert_eq!(trade.is_cancelled(2, 0), placed);
}

#[test]
fn t_fsm_158_an_order_of_the_owner_ends_the_target_only_when_both_are_too_much() {
    let mut trade = covered_beside_one();
    assert_eq!(trade.waits(RUNG_INTERVAL), NOTHING);
    let ends = ["OVERLAP_DETECTED 5 4 4", "cancel 2 EXCESS_RULE"];
    assert_eq!(trade.does(owners_sell("78", 1)), ends);
    // That one is gone, and the target is still on the way to its end (T-FSM-159).
    let gone = owners_end("78", ReportedStatus::Cancelled, 0);
    assert_eq!(trade.does(gone), ["OVERLAP_DETECTED 5 4 4"]);
    let placed = ["sell 4 at 1.50", "OBLIGATED 5 0 4"];
    assert_eq!(trade.is_cancelled(2, 0), placed);
}

/// Zero included: an entry would only buy what that sell takes.
#[test]
fn t_fsm_158_nothing_goes_out_where_the_owner_sells_and_nothing_is_held() {
    let mut desk = Desk::new();
    desk.step(owners_sell("77", 1));
    let step = desk.step(entry(intent(10)));
    assert_eq!(refused(&step).code, ReasonCode::SellOverlap);
}

/// 5 contracts are held. A sell of the owner takes 1 of them, and the target of the engine 4.
fn covered_beside_one() -> Guarded {
    let mut trade = Guarded::buying();
    trade.does(owners_sell("77", 1));
    let bought = trade.fills(1, "A", 5);
    assert_eq!(bought, ["sell 4 at 1.50", "OBLIGATED 5 0 4"]);
    trade.leaves();
    let works = trade.works(2, 0);
    assert_eq!(works, ["GAP 5 4 4: SELL_WOULD_EXCEED_LONG"]);
    trade
}

/// Of two sells of the engine the oldest one that works stays, when it is within the long.
#[test]
fn t_fsm_158_only_the_oldest_acked_sell_may_stay() {
    // One that has not left ends here.
    let mut trade = Guarded::covered();
    trade.sells(PROTECTION, 1);
    assert_eq!(trade.waits(0), ["OVERLAP_DETECTED 4 4 4"]);
    assert_eq!(trade.desk.state(trade.orders[2]), OrderState::NotSent);
    assert_eq!(trade.waits(0), ["COVERED 4 4 4"]);
    // One that has left ends when the venue has it.
    let mut trade = Guarded::covered();
    trade.sells(PROTECTION, 1);
    assert_eq!(trade.slips_out(), ["OVERLAP_DETECTED 4 4 5"]);
    let ends = ["OVERLAP_DETECTED 4 5 5", "cancel 3 EXCESS_RULE"];
    assert_eq!(trade.works(3, 0), ends);
    assert_eq!(trade.leaves(), NOTHING);
    assert_eq!(trade.is_cancelled(3, 0), ["COVERED 4 4 4"]);
    // When none works yet, there is no oldest one, and both go.
    let mut trade = Guarded::placing();
    trade.sells(PROTECTION, 4);
    assert_eq!(trade.slips_out(), ["OVERLAP_DETECTED 4 0 8"]);
    let ends = ["OVERLAP_DETECTED 4 4 8", "cancel 3 EXCESS_RULE"];
    assert_eq!(trade.works(3, 0), ends);
    let ends = ["OVERLAP_DETECTED 4 8 8", "cancel 2 EXCESS_RULE"];
    assert_eq!(trade.works(2, 0), ends);

    // It stays only with room for every sell of others beside it.
    let mut trade = covered_beside_one();
    trade.sells(PROTECTION, 1);
    let mut more = trade.copy();
    assert_eq!(trade.slips_out(), ["OVERLAP_DETECTED 5 4 5"]);
    let ends = ["OVERLAP_DETECTED 5 5 5", "cancel 3 EXCESS_RULE"];
    assert_eq!(trade.works(3, 0), ends);
    let both = ["OVERLAP_DETECTED 5 4 4", "cancel 2 EXCESS_RULE"];
    assert_eq!(more.does(owners_sell("78", 1)), both);
    assert_eq!(more.desk.state(more.orders[2]), OrderState::NotSent);
}

/// 13 §1: the one that stays is within the long together with every sell the engine did not send. A
/// sell of unknown fate can be one of those, but what it may be is sold all the same.
#[test]
fn t_fsm_158_a_doubt_about_another_sell_leaves_none_above_the_long() {
    // 4 and 3 are held. The sell of 4 works, and nobody knows what became of the one of 3.
    let mut both = Guarded::covered();
    both.enters(manual_of(10, Some(250_000)));
    both.fills(3, "C", 3);
    both.leaves();
    both.waits(ACK_TIMEOUT);
    for qty in 1..=7 {
        let ids = under("H");
        let sale = ExecutionReport {
            ids: ids.clone(),
            ..fill(77, "O", -i64::from(qty), 150, 1)
        };
        // It is sold already, or an order for it rests there.
        let rests = OrderReport {
            ids,
            ..sell("77", qty)
        };
        for of_others in [heard_of(sale), told_of(rests)] {
            let mut both = both.copy();
            both.does(of_others);
            assert_eq!(both.order(2).is_being_ended(), qty > 3, "{qty}");
        }
    }
    // The first trade alone has too many, and the contract has room for all of them.
    let mut both = two_covered();
    both.fills(3, "D", 2);
    both.withdraws(reason());
    both.sells(PROTECTION, 1);
    both.slips_out();
    both.waits(ACK_TIMEOUT);
    let is_excess =
        |both: &Guarded, it| both.order(it).wanted_dead_by() == Some(CancelCause::ExcessRule);
    assert!(!is_excess(&both, 2));
    both.does(told_of(OrderReport {
        ids: under("H"),
        ..sell("77", 1)
    }));
    assert!(is_excess(&both, 2) && !is_excess(&both, 4));
    // And the contract alone: 4 are left, the sell of 4 works, and one of the owner rests.
    let mut trade = covered_beside_one();
    trade.does(sale(78, "O", 1));
    assert!(is_excess(&trade, 2));
}

/// One that is being ended already is not the one that stays, although it works still.
#[test]
fn t_fsm_158_a_sell_that_is_being_ended_is_not_the_one_that_stays() {
    let mut trade = Guarded::buying();
    trade.fills(1, "A", 2);
    trade.leaves();
    trade.works(2, 0);
    // The engine makes no larger one itself.
    trade.desk.closed = Some(Closed {
        ended: None,
        next_open: None,
    });
    trade.fills(1, "B", 2);
    trade.sells(PROTECTION, 2);
    trade.slips_out();
    trade.works(3, 0);
    let (order_id, cause) = (trade.orders[1], CancelCause::CameBack);
    trade.does(What::Cancel { order_id, cause });
    trade.does(sale(77, "O", 1));
    assert!(trade.order(2).is_being_ended());
    assert!(!trade.order(3).is_being_ended());
}

/// Every sell goes while an exit runs, because no other one may work beside it.
#[test]
fn t_fsm_158_none_stays_while_an_exit_runs() {
    let mut trade = Guarded::covered();
    trade.sells(EXIT, 1);
    let ends = ["EXIT_MODE 4 4 5", "cancel 2 EXCESS_RULE"];
    assert_eq!(trade.slips_out(), ends);
    assert_eq!(trade.works(3, 0), ["cancel 3 EXCESS_RULE"]);
}

/// Another trade holds 3 contracts too, and its sell of 3 works at the venue. It is order number 4.
fn two_covered() -> Guarded {
    let mut both = Guarded::covered();
    both.enters(manual_of(10, Some(250_000)));
    let bought = both.fills(3, "C", 3);
    assert_eq!(bought, ["sell 3 at 1.50", "OBLIGATED 3 0 3"]);
    both.leaves();
    assert_eq!(both.works(4, 0), ["COVERED 3 3 3"]);
    both
}

/// REQ-PRT-018: an excess of one trade is no concern of the other, and one of the contract is one
/// of both.
#[test]
fn t_fsm_158_an_excess_ends_the_sells_of_whom_it_concerns() {
    let mut both = two_covered();
    // One more sell of the first trade, which the contract has room for.
    let mut one = both.copy();
    one.fills(3, "D", 2);
    one.withdraws(reason());
    one.sells(PROTECTION, 1);
    // The other one goes on, and its larger sell waits for that.
    let waits = "GAP 5 3 3: SELL_OVERLAP";
    assert_eq!(one.waits(0), ["OVERLAP_DETECTED 4 4 4", waits]);
    assert_eq!(one.desk.state(one.orders[4]), OrderState::NotSent);

    // The owner sells one, and the ledger does not say whose it was.
    let ends = [
        "OVERLAP_DETECTED 4 4 4",
        "OVERLAP_DETECTED 3 3 3",
        "cancel 4 EXCESS_RULE",
    ];
    // The oldest one of the contract stays.
    assert_eq!(both.does(sale(77, "O", 1)), ends);
}

/// NONE included: the position is gone, and a sell comes back that had ended.
#[test]
fn t_fsm_158_a_sell_of_a_position_that_is_gone_is_ended() {
    let mut trade = Guarded::exiting();
    assert_eq!(trade.fills(3, "S", 4), ["NONE 0 0 0"]);
    let back = ["OVERLAP_DETECTED 0 0 4", "cancel 2 CAME_BACK"];
    assert_eq!(trade.works(2, 0), back);
    // One that the engine finds working only now.
    let mut trade = Guarded::covered();
    trade.restarts();
    let sold = trade.does(sale(77, "O", 1));
    assert_eq!(sold, ["OVERLAP_DETECTED 3 0 4"]);
    let order_id = trade.orders[1];
    let found = trade.does(answered(order_id, ReportedStatus::Working, 0));
    assert_eq!(found, ENDS_THE_TARGET);
}

#[test]
fn t_fsm_158_a_cancel_that_came_to_nothing_is_decided_again() {
    let mut trade = Guarded::covered();
    trade.does(sale(77, "O", 1));
    let mut refused = trade.copy();
    let again = ["cancel 2 EXCESS_RULE"];
    for _ in 0..3 {
        assert_eq!(trade.withdraws(reason()), NOTHING);
        assert_eq!(trade.waits(RUNG_INTERVAL - 1), NOTHING);
        assert_eq!(trade.waits(1), again);

        refused.leaves();
        refused.stands(2, ReportedStatus::CancelRefused, 0);
        let order_id = refused.orders[1];
        let works = refused.does(answered(order_id, ReportedStatus::Working, 0));
        assert_eq!(works, NOTHING);
        assert_eq!(refused.waits(RUNG_INTERVAL - 1), NOTHING);
        assert_eq!(refused.waits(1), again);
    }
}

/// A contract that trades no more takes no cancel, and its sell fills nothing.
#[test]
fn t_fsm_158_the_rule_ends_with_the_last_trade() {
    let mut trade = Guarded::covered();
    trade.waits(CLOSE - trade.desk.now - 1);
    let mut later = trade.copy();
    assert_eq!(trade.does(sale(77, "O", 1)), ENDS_THE_TARGET);
    later.waits(1);
    assert_eq!(later.does(sale(77, "O", 1)), NOTHING);
}

/// What the last record of protection says of too many sells: how much is held of the contract, and
/// how much each sell can still fill.
fn overlap(trade: &Guarded) -> Option<(i64, Vec<i64>)> {
    let reason = trade.last().overlap.as_ref()?;
    assert_eq!(reason.code, ReasonCode::SellOverlap);
    let EvidenceValue::Integer(long) = reason.evidence["long_qty"] else {
        panic!("{reason:?}");
    };
    Some((long, quantities(reason)))
}

/// 10 §2: an alert is made from records alone, so the record names each sell.
#[test]
fn t_fsm_158_the_record_names_every_sell_while_they_are_too_many() {
    let mut trade = Guarded::covered();
    assert_eq!(overlap(&trade), None);
    trade.does(sale(77, "O", 1));
    assert_eq!(overlap(&trade), Some((3, vec![4])));
    // Another sell of the owner changes nothing else, and that is a record too.
    let more = trade.does(owners_sell("78", 2));
    assert_eq!(more, ["OVERLAP_DETECTED 3 4 4"]);
    assert_eq!(overlap(&trade), Some((3, vec![4, 2])));
    let names = named(trade.last().overlap.as_ref().unwrap());
    assert_eq!(names[1].1, "78");
    // They are within the long again. The one that the rule ends can still fill.
    trade.does(owners_end("78", ReportedStatus::Cancelled, 0));
    trade.fills(1, "B", 1);
    assert_eq!(overlap(&trade), Some((4, vec![4])));
    trade.is_cancelled(2, 0);
    assert_eq!(overlap(&trade), None);

    // It is said in every state of protection.
    let mut trade = Guarded::exiting();
    assert_eq!(overlap(&trade), None);
    let ends = ["EXIT_MODE 3 0 4", "cancel 3 EXCESS_RULE"];
    assert_eq!(trade.does(sale(77, "O", 1)), ends);
    assert_eq!(overlap(&trade), Some((3, vec![4])));
}

/// The rule finds nothing after the last trade. What it has found by then is followed to its end.
#[test]
fn t_fsm_159_the_record_names_a_sell_until_it_is_dead_also_after_the_last_trade() {
    let mut trade = Guarded::covered();
    trade.waits(CLOSE - trade.desk.now - 1);
    let mut later = trade.copy();
    trade.does(sale(77, "O", 1));
    assert_eq!(trade.waits(1), ["NONE 0 4 4"]);
    assert_eq!(overlap(&trade), Some((3, vec![4])));
    assert_eq!(trade.is_cancelled(2, 0), ["NONE 0 0 0"]);
    assert_eq!(overlap(&trade), None);
    later.waits(1);
    assert_eq!(later.does(sale(77, "O", 1)), NOTHING);
    assert_eq!(overlap(&later), None);
}

/// After a start nobody knows the orders of others until the venue has sent its list. Until then
/// the record says what it said before: that they are gone would be a guess, and an alert that is
/// made from records alone would end with it (10 §2).
#[test]
fn t_fsm_159_after_a_restart_the_record_says_the_same_until_the_list_is_here() {
    let mut trade = Guarded::covered();
    trade.does(owners_sell("77", 1));
    let before = trade.last().overlap.clone();
    assert_eq!(overlap(&trade), Some((4, vec![4, 1])));
    trade.restarts();
    trade.does(answered(trade.orders[1], ReportedStatus::Working, 0));
    trade.leaves();
    // Also when its own one is dead: then the one of the owner alone would fit.
    let own_is_dead = trade.is_cancelled(2, 0);
    assert_eq!(own_is_dead, ["OVERLAP_DETECTED 4 0 0"]);
    assert_eq!(trade.last().overlap, before);
    // One order of the owner is not the list: it does not say that the sell from before is gone.
    let buy = told_of(owners("78", terms(Side::Buy, 1, 110)));
    assert_eq!(trade.does(buy), NOTHING);
    assert_eq!(trade.last().overlap, before);
    trade.desk.asks_for_all();
    let in_force = terms(Side::Buy, 10, 120);
    let entry = shown(trade.orders[0], ReportSource::Query, in_force, 4);
    let all = trade.does(listed(vec![entry, sell("77", 1)]));
    assert_eq!(all, ["sell 3 at 1.50", "OBLIGATED 4 0 3"]);
    assert_eq!(overlap(&trade), None);

    // One that holds nothing any more, and one that has ended.
    let mut gone = sold_out();
    gone.does(owners_sell("77", 1));
    let mut ended = gone.copy();
    pays_the_last_fee(&mut ended);
    for mut trade in [gone, ended] {
        let before = Some((0, vec![1]));
        assert_eq!(overlap(&trade), before);
        assert_eq!(trade.restarts(), NOTHING);
        assert_eq!(trade.waits(SECOND), NOTHING);
        // A list that the engine has not asked for can leave it out.
        assert_eq!(trade.does(listed(vec![])), NOTHING);
        assert_eq!(overlap(&trade), before);
        trade.desk.asks_for_all();
        let mut without = trade.copy();
        assert_eq!(trade.does(listed(vec![sell("77", 1)])), NOTHING);
        assert_eq!(overlap(&trade), before);
        assert_eq!(without.does(listed(vec![])), ["NONE 0 0 0"]);
        assert_eq!(overlap(&without), None);
        // From then on it is said again as soon as it is so.
        let end = owners_end("77", ReportedStatus::Cancelled, 0);
        assert_eq!(trade.does(end), ["NONE 0 0 0"]);
    }
}

/// Everything is sold, and all is paid but the last fee.
pub(super) fn sold_out() -> Guarded {
    let mut trade = Guarded::covered();
    trade.fills(2, "S", 4);
    trade.is_cancelled(1, 4);
    trade.desk.broker_holds_nothing();
    trade.does(charged(fees("A", 1, 100, None)));
    trade
}

/// The trade ends with that.
pub(super) fn pays_the_last_fee(trade: &mut Guarded) {
    trade.does(charged(fees("S", 1, 100, None)));
    let share = trade.desk.account.trades.ledger.all().next().unwrap();
    assert!(share.is_over());
}

/// A sell of the owner can outlive the trade that it was too many for. The record names it until it
/// is dead, or until enough is held again.
#[test]
fn t_fsm_159_the_record_names_a_sell_that_outlives_the_trade() {
    let mut trade = sold_out();
    let mut ended = trade.copy();
    let sells = trade.does(owners_sell("77", 1));
    assert_eq!(sells, ["OVERLAP_DETECTED 0 0 0"]);
    pays_the_last_fee(&mut trade);
    pays_the_last_fee(&mut ended);
    assert_eq!(overlap(&trade), Some((0, vec![1])));
    let mut continued = trade.copy();
    let gone = trade.does(owners_end("77", ReportedStatus::Cancelled, 0));
    assert_eq!(gone, ["NONE 0 0 0"]);
    assert_eq!(overlap(&trade), None);

    // The sell of the trade that goes on is none of the ended one.
    let bought = continued.fills(1, "B", 2);
    let states = ["sell 1 at 1.50", "NONE 0 0 0", "OBLIGATED 2 0 1"];
    assert_eq!(bought, [&states[..], &["cancel 1 CAME_BACK"]].concat());
    // What comes after the end is no matter of the trade.
    assert_eq!(ended.does(owners_sell("77", 1)), NOTHING);
}

/// Until then nothing new goes out on the contract, for no trade.
#[test]
fn t_fsm_159_the_quarantine_ends_when_every_ended_sell_is_dead() {
    let mut both = two_covered();
    both.does(sale(77, "O", 1));
    let step = both.desk.step(entry(intent(10)));
    let reason = refused(&step);
    assert_eq!(reason.code, ReasonCode::SellOverlap);
    assert_eq!(reason.evidence["long_qty"], EvidenceValue::Integer(6));
    assert_eq!(quantities(reason), [4, 3]);
    // Neither does the one that stays get larger.
    let step = both.desk.wants_changed(both.orders[1], 5, 150);
    assert_eq!(refused(&step).code, ReasonCode::SellOverlap);

    both.leaves();
    assert_eq!(both.stands(4, ReportedStatus::Working, 0), NOTHING);
    // One is sold, so the second trade has room for 2.
    let states = ["sell 2 at 1.50", "COVERED 4 4 4", "OBLIGATED 3 0 2"];
    assert_eq!(both.is_cancelled(4, 0), states);
    // Which trade has sold the one, only the owner knows. Until then nothing is bought here.
    let step = both.desk.step(entry(intent(10)));
    assert_eq!(refused(&step).code, ReasonCode::ExposureReconciling);
    let exec_key = super::ledger::key("O", 1);
    let trade_id = both.order(4).created().trade_id;
    both.does(What::AssignSale { exec_key, trade_id });
    both.does(holds(6));
    let step = both.desk.step(entry(intent(10)));
    assert_eq!(step.refused, None);
}

/// One trade has too many sells, and the other one buys. It has done nothing wrong, and it waits.
#[test]
fn t_fsm_159_the_other_trade_waits_with_the_reason() {
    let mut both = Guarded::covered();
    both.enters(manual_of(10, Some(250_000)));
    both.sells(PROTECTION, 1);
    both.slips_out();
    let bought = both.fills(3, "C", 3);
    // More is held now, and the record of the first one says so.
    let states = ["OVERLAP_DETECTED 4 4 5", "OBLIGATED 3 0 0: SELL_OVERLAP"];
    assert_eq!(bought, states);
    // The sells that are too many are none of its own.
    assert_eq!(overlap(&both), None);
    both.works(4, 0);
    let ends = both.is_cancelled(4, 0);
    assert_eq!(ends, ["sell 3 at 1.50", "COVERED 4 4 4", "OBLIGATED 3 0 3"]);
}

/// The same for a sell that was made before and has not left. The re-check refuses that one, so the
/// same sell waits for its slow try (T-FSM-307), and another one goes when the quarantine is over.
#[test]
fn t_fsm_159_a_sell_does_not_leave_while_its_contract_is_set_apart() {
    let mut trades = Guarded::covered();
    // One without a target, so that the contract has room for the sells of the other two.
    trades.enters(manual_of(10, None));
    trades.fills(3, "C", 4);
    trades.enters(manual_of(10, Some(250_000)));
    let bought = trades.fills(4, "B", 3);
    assert_eq!(bought, ["sell 3 at 1.50", "OBLIGATED 3 0 3"]);
    let ends = ["OVERLAP_DETECTED 0 4 4", "cancel 2 EXCESS_RULE"];
    assert_eq!(trades.takes_back("A", 4), ends);
    // The record of the first one names what can still fill, and that is one less now.
    let states = ["OVERLAP_DETECTED 0 4 4", "SLOW_RETRY 3 0 0"];
    assert_eq!(trades.leaves(), states);
    assert_eq!(trades.desk.state(trades.orders[4]), OrderState::NotSent);
    let mut larger = trades.copy();
    assert_eq!(trades.is_cancelled(2, 0), ["NONE 0 0 0"]);
    let states = ["OVERLAP_DETECTED 0 4 4", "OBLIGATED 4 0 0: SELL_OVERLAP"];
    assert_eq!(larger.fills(4, "D", 1), states);
    let placed = ["sell 4 at 1.50", "NONE 0 0 0", "OBLIGATED 4 0 4"];
    assert_eq!(larger.is_cancelled(2, 0), placed);
}

/// 13 §1: an order of the owner takes its quantity out of the room of every trade in the contract,
/// but it is no sell of theirs. One that has none itself has none too many.
#[test]
fn a_trade_without_a_sell_waits_for_room_and_is_not_overlapped() {
    let mut both = Guarded::buying();
    both.enters(manual_of(10, Some(250_000)));
    both.does(owners_sell("77", 4));
    let waits = ["4", "3"].map(|qty| format!("OBLIGATED {qty} 0 0: SELL_WOULD_EXCEED_LONG"));
    // While nothing is held, that sell alone is above the long for both.
    let bought = both.fills(1, "A", 4);
    assert_eq!(bought, [waits[0].as_str(), "NONE 0 0 0"]);
    assert_eq!(both.fills(2, "C", 3), waits[1..]);
    // The owner changes it to all that both of them hold.
    assert_eq!(both.does(owners_sell("77", 7)), waits);
    assert_eq!(both.copy().desk.step(entry(intent(10))).refused, None);
    let more = ["OVERLAP_DETECTED 4 0 0", "OVERLAP_DETECTED 3 0 0"];
    assert_eq!(both.does(owners_sell("77", 8)), more);
    let step = both.desk.step(entry(intent(10)));
    assert_eq!(refused(&step).code, ReasonCode::SellOverlap);
}

/// What the exit of one trade still has to sell is no room for the target of the other one.
#[test]
fn a_target_leaves_the_exit_of_another_trade_its_room() {
    let mut both = Guarded::entering(manual_of(10, None));
    both.enters(manual_of(10, None));
    both.fills(1, "A", 4);
    both.fills(2, "C", 3);
    // Of the 7 one is sold, and nobody knows whose it was.
    both.does(sale(77, "O", 1));
    let room = |both: &Guarded, purpose| {
        let trade_id = both.order(2).created().trade_id;
        let share = both.desk.account.trades.ledger.get(trade_id).unwrap();
        both.desk.account.bound().room(share, purpose, None)
    };
    assert_eq!(room(&both, PROTECTION), 3);
    both.sells(EXIT, 1);
    assert_eq!(room(&both, PROTECTION), 2);
    assert_eq!(room(&both, EXIT), 3);
    // Its own exit has the room that is its own already.
    let trade_id = both.order(1).created().trade_id;
    let share = both.desk.account.trades.ledger.get(trade_id).unwrap();
    assert_eq!(both.desk.account.bound().room(share, PROTECTION, None), 3);
    // A protective sell of the other trade is not in the way of more than itself.
    both.sells(EXIT, 3);
    assert_eq!(room(&both, PROTECTION), 2);
}

/// One that the owner has settled with the broker takes no cancel any more, and it can still fill.
#[test]
fn a_sell_that_is_watched_counts_and_takes_no_cancel() {
    let mut trade = Guarded::covered();
    trade.restarts();
    let resolved = settled_with_the_broker(trade.orders[1], "T-1");
    trade.does(What::ResolvedOffPlatform(resolved));
    // It works after all and ends then. That does not end the watch.
    let mut ended = trade.copy();
    ended.works(2, 0);
    ended.is_cancelled(2, 0);
    assert!(ended.order(2).has_ended());
    for trade in [&mut trade, &mut ended] {
        let step = trade.desk.step(sale(77, "O", 1));
        assert_eq!((&step.refused, &step.commands), (&None, &vec![]));
        assert_eq!(trade.reads(&step), ["OVERLAP_DETECTED 3 0 4"]);
        assert_eq!(overlap(trade), Some((3, vec![4])));
    }
}

/// Nothing is held for it, and the record says so although the trade has ended.
#[test]
fn t_fsm_312_a_sell_that_works_again_after_the_end_of_its_trade_is_named() {
    let mut trade = Guarded::exiting();
    trade.fills(3, "S", 4);
    trade.is_cancelled(1, 4);
    trade.desk.broker_holds_nothing();
    for id in ["A", "S"] {
        trade.does(charged(fees(id, 1, 100, None)));
    }
    let share = trade.desk.account.trades.ledger.all().next().unwrap();
    assert!(share.is_over());
    let back = trade.works(2, 0);
    assert_eq!(back, ["OVERLAP_DETECTED 0 0 4", "cancel 2 CAME_BACK"]);
    assert_eq!(overlap(&trade), Some((0, vec![4])));
    assert_eq!(trade.is_cancelled(2, 0), ["NONE 0 0 0"]);
    assert_eq!(overlap(&trade), None);
}

/// A sell of a trade that has ended works again. That trade holds nothing for it to sell, so
/// nothing new goes out there, although another trade holds enough.
#[test]
fn t_fsm_159_a_sell_of_an_ended_trade_that_works_again_sets_its_contract_apart() {
    let mut cycle = Cycle::holding(10);
    cycle.protects(10);
    cycle.does(ends(2, 0));
    cycle.exits(10);
    cycle.fills(3, "S1", -10, 420, 2);
    cycle.pays("B1", 100);
    cycle.pays("S1", 100);
    assert_eq!(cycle.does(holds(0)).last().unwrap(), "T1 CLOSED_FINAL");
    cycle.enters(20);
    cycle.fills(4, "B2", 10, 400, 3);

    let enters = |cycle: &Cycle| {
        let mut desk = cycle.desk.copy();
        let expires_at = TsNs(START + desk.now + APPROVED_FOR);
        let approved = Intent {
            expires_at,
            ..intent(5)
        };
        desk.step(entry(approved)).refused
    };
    assert_eq!(enters(&cycle), None);
    let late = cycle.orders[1];
    cycle.does(answered(late, ReportedStatus::Working, 0));
    let Some(Refusal::Because(reason)) = enters(&cycle) else {
        panic!("it is refused");
    };
    assert_eq!(reason.code, ReasonCode::SellOverlap);
    assert_eq!(quantities(&reason), [10]);
    cycle.does(answered(late, ReportedStatus::Cancelled, 0));
    assert_eq!(enters(&cycle), None);
}

/// The incident S42246: a sweep sold the position directly, and the target had just sold it.
#[test]
fn t_l_002_nothing_sells_again_what_the_target_has_sold() {
    for heard_first in [true, false] {
        let mut trade = Guarded::obligated();
        trade.leaves();
        // No rule makes an exit when nothing is held, so nobody reads one back.
        trade.desk.reads_back = false;
        if heard_first {
            trade.fills(2, "S", 4);
        }
        let trade_id = trade.order(1).created().trade_id;
        let step = trade.desk.sell_of(trade_id, EXIT, 4);
        let (order_id, record) = created(&step);
        trade.reads(&step);
        if !heard_first {
            trade.fills(2, "S", 4);
        }
        let step = trade.desk.step(What::Release(record));
        assert_eq!((step.refused.is_some(), &step.commands), (true, &vec![]));
        assert_eq!(trade.desk.state(order_id), OrderState::NotSent);
    }
}

/// A sell that had filled in part was taken for ended, so a second one went out beside it.
#[test]
fn t_l_020_a_sell_that_has_filled_in_part_leaves_no_room_for_another() {
    let mut trade = Guarded::covered();
    assert_eq!(trade.fills(2, "S", 1), ["COVERED 3 3 3"]);
    assert_eq!(trade.desk.state(trade.orders[1]), OrderState::Partial);
    assert_eq!(trade.waits(RUNG_INTERVAL), NOTHING);
    trade.sells(PROTECTION, 3);
    assert_eq!(trade.leaves(), NOTHING);
    assert_eq!(trade.desk.state(trade.orders[2]), OrderState::NotSent);
    assert_eq!(trade.waits(0), NOTHING);
}

/// Two sells of 200 against 200 held. A venue that says it changes an order in one step gets no
/// other sum.
#[test]
fn r2_sell_sum_two_live_sells_count_twice() {
    for mode in [ReplaceMode::AtomicAmend, ReplaceMode::CancelThenPlace] {
        let mut trade = Guarded::entering(manual_of(300, Some(250_000)));
        trade.desk.capabilities.replace_mode = mode;
        trade.fills(1, "A", 200);
        trade.leaves();
        trade.works(2, 0);
        trade.sells(PROTECTION, 200);
        trade.slips_out();
        let ends = ["OVERLAP_DETECTED 200 400 400", "cancel 3 EXCESS_RULE"];
        assert_eq!(trade.works(3, 0), ends);
        let step = trade.desk.step(entry(intent(10)));
        assert_eq!(refused(&step).code, ReasonCode::SellOverlap);
        trade.fills(1, "B", 100);
        assert_eq!(trade.orders.len(), 3);
    }
}
