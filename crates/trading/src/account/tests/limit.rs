//! A position of the broker below the long goes on limiting every sell (13 §1, ADR-0056).

use super::super::ledger::Allocation;
use super::others::sale;
use super::protection::EXIT;
use super::sync::asks;
use super::trade::{Cycle, exposure, fill, holds, positions};
use super::*;

fn share(cycle: &Cycle) -> &Allocation {
    let ledger = &cycle.desk.account.trades.ledger;
    ledger.get(cycle.trades[0]).unwrap()
}

/// How much may be sold now, and which figures limit it.
fn room(cycle: &Cycle) -> i64 {
    cycle.desk.account.bound().room(share(cycle), EXIT, None)
}

fn sent(qty: i64) -> What {
    positions(ReportSource::Stream, &[(CONTRACT, qty)])
}

/// The account asks what is held.
fn asked(cycle: &mut Cycle) {
    cycle.desk.account.trades.ask_positions(&exposure());
    cycle.desk.step(What::Tick);
}

/// 11 are held by the executions, and the broker names 10.
fn limited() -> Cycle {
    let mut cycle = Cycle::holding(11);
    asked(&mut cycle);
    cycle.desk.step(holds(10));
    assert_eq!(room(&cycle), 10);
    cycle
}

/// The example of 13 §1: after these 10 are sold, nothing more is sold until a newer position is
/// here.
#[test]
fn t_l_006_a_position_below_the_ledger_goes_on_limiting_after_a_sale() {
    let mut cycle = limited();
    asked(&mut cycle);
    cycle.exits(10);
    cycle.fills(2, "S1", -10, 420, 2);
    assert_eq!(cycle.desk.account.trades.ledger.held(&exposure()), Some(1));
    assert_eq!(room(&cycle), 0);
    // The question that was open left before the sale: its answer ends nothing.
    cycle.desk.step(holds(11));
    assert_eq!(room(&cycle), 0);
    cycle.desk.step(holds(1));
    assert_eq!(room(&cycle), 1);
}

/// The limit is no word against a short of the ledger.
#[test]
fn a_limit_hides_no_short() {
    let mut cycle = limited();
    cycle.exits(10);
    cycle.fills(2, "S1", -10, 420, 2);
    cycle.fills(2, "S2", -3, 420, 2);
    assert_eq!(cycle.desk.account.trades.ledger.held(&exposure()), Some(-2));
    assert_eq!(room(&cycle), -2);
}

/// It is asked for at once when the limit begins, and after each execution while it lasts.
#[test]
fn a_limit_asks_for_a_newer_position() {
    let mut cycle = Cycle::holding(11);
    assert_eq!(asks(&cycle.desk.step(sent(11))), [""; 0]);
    assert_eq!(asks(&cycle.desk.step(sent(10))), ["positions"]);
    let more = cycle.desk.step(heard_as_bought(2));
    // The entry has filled for more than it was for (T-FSM-369).
    assert_eq!(asks(&more), ["order", "positions"]);
    assert_eq!(room(&cycle), 10);
    cycle.desk.step(holds(13));
    assert_eq!(room(&cycle), 10, "it left before the execution");
    cycle.desk.step(holds(13));
    assert_eq!(room(&cycle), 13);
}

fn heard_as_bought(qty: i64) -> What {
    super::ledger::heard_of(fill(1, "B2", qty, 400, 3))
}

/// ADR-0057 point 69: only the venue's own time could say that the answer does not hold the buy
/// yet, and a slow clock of ours would then count it twice. So that time is never read.
#[test]
fn what_is_bought_is_never_added_whatever_the_clocks_say() {
    for at in [-86_400, -1, 0, 1, 2, 60, 86_400] {
        let mut cycle = limited();
        // Ours runs an hour slow.
        cycle.desk.set_by = -3_600_000 * MS;
        let bought = fill(1, "B2", 5, 400, at);
        cycle.desk.step(super::ledger::heard_of(bought));
        assert_eq!(room(&cycle), 10, "{at}");
    }
}

/// Nobody knows whether the position holds a sale already, so it counts as one that it does not.
#[test]
fn every_sale_after_the_position_is_taken_off() {
    let mut cycle = limited();
    // One of nobody counts too.
    cycle.desk.step(sale(77, "X1", 3));
    assert_eq!(room(&cycle), 7);
    // A correction that lowers the long is a sale.
    cycle.corrects(2, fill(1, "B1", 9, 400, 1));
    assert_eq!(room(&cycle), 5);
    // One that raises it is not added, not even when it is the same execution.
    cycle.corrects(3, fill(1, "B1", 14, 400, 1));
    assert_eq!(room(&cycle), 7, "only what was taken off comes back");
    while cycle.desk.is_asking_for_positions() {
        cycle.desk.step(holds(9));
    }
    assert_eq!(room(&cycle), 9);
}

#[test]
fn a_sale_that_was_a_mistake_is_taken_off_no_more() {
    let mut cycle = limited();
    let left = |cycle: &Cycle| {
        let positions = &cycle.desk.account.trades.positions;
        positions.limit(&exposure()).unwrap().left()
    };
    cycle.exits(4);
    cycle.fills(2, "S1", -4, 420, 2);
    assert_eq!(left(&cycle), 6);
    cycle.corrects(2, fill(2, "S1", -1, 420, 2));
    assert_eq!(left(&cycle), 9);
}

/// The answer to an older question, and a position that comes unasked, can only lower it.
#[test]
fn what_is_no_new_answer_lowers_the_limit_and_never_raises_it() {
    let mut cycle = limited();
    for (qty, left) in [(11, 10), (8, 8), (9, 8), (0, 0), (11, 0)] {
        cycle.desk.step(sent(qty));
        assert_eq!(room(&cycle), left, "{qty}");
    }

    // One that begins a limit is asked about, because nobody knows from when it is.
    let mut cycle = Cycle::holding(11);
    asked(&mut cycle);
    cycle.desk.step(holds(11));
    assert_eq!(asks(&cycle.desk.step(sent(11))), [""; 0]);
    assert_eq!(asks(&cycle.desk.step(sent(8))), ["positions"]);

    let mut cycle = limited();
    asked(&mut cycle);
    cycle.exits(2);
    cycle.fills(2, "S1", -2, 420, 2);
    assert_eq!(room(&cycle), 8);
    // This answer was asked for before the sale, and it may not hold it.
    cycle.desk.step(holds(9));
    assert_eq!(room(&cycle), 7);
}

/// An answer from before the last execution begins no limit (REQ-PRT-017).
#[test]
fn an_older_answer_begins_no_limit() {
    let mut cycle = Cycle::holding(4);
    asked(&mut cycle);
    cycle.desk.step(heard_as_bought(6));
    cycle.desk.step(holds(4));
    assert_eq!(room(&cycle), 10);
}

/// A short at the broker leaves no room, and never one below nothing.
#[test]
fn a_limit_is_never_below_zero() {
    let mut cycle = limited();
    cycle.desk.step(sent(-3));
    assert_eq!(room(&cycle), 0);
}

/// When the limit alone takes the room, the reason names no sell (REQ-PRT-015).
#[test]
fn the_reason_names_no_sell_when_the_limit_alone_takes_the_room() {
    let cycle = limited();
    let bound = cycle.desk.account.bound();
    let reason = bound.no_room(share(&cycle), EXIT, 11, None);
    assert_eq!(reason.code, ReasonCode::SellWouldExceedLong);
    assert_eq!(reason.evidence["room_qty"], EvidenceValue::Integer(10));
    assert_eq!(super::sell_bound::named(&reason), []);
}
