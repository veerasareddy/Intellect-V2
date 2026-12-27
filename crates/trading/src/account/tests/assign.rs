//! Whose a sale at the broker is that no order of the engine has made (13 §1, 10 §7, 19 §4).

use super::super::ledger::Allocation;
use super::hold::under;
use super::ledger::{heard_of, is_correction, key};
use super::others::sale;
use super::sell_bound::refused;
use super::trade::{Cycle, exposure, fill, holds};
use super::*;
use intellect_core::contract::ExposureKey;

/// Two trades on one contract, the first with 5 and the second with 2.
fn two() -> Cycle {
    let mut cycle = Cycle::holding(5);
    cycle.enters(2);
    cycle.fills(2, "B2", 2, 400, 1);
    cycle
}

/// What each trade holds.
fn held(cycle: &Cycle) -> Vec<i64> {
    let ledger = &cycle.desk.account.trades.ledger;
    ledger.all().map(Allocation::held).collect()
}

fn long(cycle: &Cycle) -> i64 {
    cycle.desk.account.trades.ledger.long(&exposure())
}

/// The broker answers every open question about what it holds.
fn shows(cycle: &mut Cycle, qty: i64) -> Vec<String> {
    let mut said = Vec::new();
    while cycle.desk.is_asking_for_positions() {
        said.extend(cycle.does(holds(qty)));
    }
    said
}

fn says(cycle: &Cycle, id: &str, trade: usize) -> What {
    What::AssignSale {
        exec_key: key(id, 1),
        trade_id: cycle.trades[trade],
    }
}

fn sold(id: &str, qty: i64, at: i64) -> What {
    heard_of(fill(77, id, -qty, 420, at))
}

fn is_set_apart(cycle: &Cycle) -> bool {
    let positions = &cycle.desk.account.trades.positions;
    positions.differ_in(&exposure()).is_some()
}

/// 13 §1: with one allocation open the sale is posted to it, with its money.
#[test]
fn a_sale_at_the_broker_is_of_the_only_trade() {
    let mut cycle = Cycle::holding(5);
    let said = cycle.does(sold("O", 2, 2));
    assert_eq!(said, ["O.1 nobody", "T1 EXITING"]);
    assert_eq!(
        cycle.posts(),
        ["FILL O.1: Dr CASH 840, Cr POS 800, Cr PNL:REALIZED 40"]
    );
    assert_eq!((held(&cycle), long(&cycle)), (vec![3], 3));
    assert!(!is_set_apart(&cycle));
    // The rest closes it, and more than it holds is not of it.
    cycle.does(sold("P", 4, 3));
    assert_eq!((held(&cycle), long(&cycle)), (vec![0], 0));
}

/// What was sold beyond that is of nobody here, so it is no short of the trades.
#[test]
fn a_sale_that_nobody_has_taken_yet_leaves_no_less_than_nothing() {
    let mut cycle = Cycle::holding(5);
    let execution = fill(77, "O", -7, 420, 2);
    let trades = &mut cycle.desk.account.trades;
    trades.keep_unmatched(&execution, TsNs(START)).unwrap();
    assert_eq!((held(&cycle), long(&cycle)), (vec![5], 0));
}

/// Its fee can be there first, and it can be corrected.
#[test]
fn a_sale_of_the_only_trade_has_its_fee_and_follows_its_corrections() {
    let mut cycle = Cycle::holding(5);
    cycle.pays("O", 130);
    cycle.does(sold("O", 2, 2));
    let posts = cycle.posts();
    assert_eq!(posts.len(), 2, "{posts:?}");
    assert!(posts[1].starts_with("FEE O.1"), "{posts:?}");
    for (seq, qty, left) in [(2, 3, 2), (3, 1, 4), (4, 6, 0), (5, 0, 5)] {
        let now = fill(77, "O", -qty, 430, 2);
        cycle.desk.step(heard_of(is_correction(seq, now)));
        assert_eq!((held(&cycle), long(&cycle)), (vec![left], left), "{seq}");
    }
}

/// Nobody knows which trade was sold: what is held falls at once, no trade gets less, and the
/// contract is set apart also before the broker has said what it holds.
#[test]
fn a_sale_beside_two_trades_waits_for_the_owner() {
    let mut cycle = two();
    let said = cycle.does(sale(77, "O", 1));
    let differs = "broker says nothing, 6 of 7";
    assert_eq!(said, ["O.1 nobody", differs, "asks"]);
    assert_eq!((held(&cycle), long(&cycle)), (vec![5, 2], 6));
    assert_eq!(shows(&mut cycle, 6), ["broker says 6, 6 of 7"]);
    let step = cycle.desk.step(entry(intent(10)));
    assert_eq!(refused(&step).code, ReasonCode::ExposureReconciling);

    // The owner says so, and only the trade changes.
    let said = cycle.does(says(&cycle, "O", 1));
    assert_eq!(said, ["broker agrees", "T2 EXITING"]);
    assert_eq!((held(&cycle), long(&cycle)), (vec![5, 1], 6));
    // It is said once.
    let step = cycle.desk.step(says(&cycle, "O", 0));
    assert_eq!(refused(&step).code, ReasonCode::UnknownId);
}

/// It takes no more than the trade holds. The rest can then only be of the other one.
#[test]
fn the_owner_gives_a_trade_no_more_than_it_holds() {
    let mut cycle = two();
    cycle.does(sale(77, "O", 4));
    cycle.does(says(&cycle, "O", 1));
    assert_eq!((held(&cycle), long(&cycle)), (vec![3, 0], 3));

    // With three trades the question stays open.
    let mut cycle = two();
    cycle.enters(3);
    cycle.fills(3, "B3", 3, 400, 1);
    cycle.does(sale(77, "O", 4));
    cycle.does(says(&cycle, "O", 1));
    assert_eq!((held(&cycle), long(&cycle)), (vec![5, 0, 3], 6));
    assert!(is_set_apart(&cycle));
    cycle.does(says(&cycle, "O", 2));
    assert_eq!((held(&cycle), long(&cycle)), (vec![5, 0, 1], 6));
}

/// The second of two trades has sold 2 more than it held: a sell that nobody waited for any more
/// has filled beside its exit.
fn sold_too_much() -> Cycle {
    let mut cycle = two();
    cycle.exits(2);
    cycle.exits(2);
    cycle.fills(3, "S", -2, 420, 2);
    cycle.fills(4, "L", -2, 430, 3);
    assert_eq!((held(&cycle), long(&cycle)), (vec![5, -2], 3));
    cycle
}

/// What a trade sold beyond what it held is of no trade: the owner is asked, and until then the
/// contract is set apart (13 §1, ADR-0057).
#[test]
fn what_a_trade_sold_too_much_waits_for_the_owner() {
    let mut cycle = sold_too_much();
    assert!(is_set_apart(&cycle));
    assert_eq!(shows(&mut cycle, 3), ["broker says 3, 3 of 5"]);
    let step = cycle.desk.step(entry(intent(10)));
    assert_eq!(refused(&step).code, ReasonCode::ExposureReconciling);

    // It is not said of the trade that has sold it, and not of an execution that is right.
    for (id, trade) in [("L", 1), ("B2", 0), ("X", 0)] {
        let step = cycle.desk.step(says(&cycle, id, trade));
        assert_eq!(refused(&step).code, ReasonCode::UnknownId, "{id}");
    }
    cycle.does(says(&cycle, "L", 0));
    assert_eq!((held(&cycle), long(&cycle)), (vec![3, 0], 3));
    shows(&mut cycle, 3);
    assert!(!is_set_apart(&cycle));
    // It is said once, and a second report of it changes nothing.
    let step = cycle.desk.step(says(&cycle, "L", 0));
    assert_eq!(refused(&step).code, ReasonCode::UnknownId);
    cycle.fills(4, "L", -2, 430, 3);
    assert_eq!((held(&cycle), long(&cycle)), (vec![3, 0], 3));
}

/// No trade gets less than it holds, and the rest stays with the one that has sold it.
#[test]
fn of_what_was_sold_too_much_a_trade_takes_what_it_holds() {
    let mut cycle = Cycle::holding(1);
    cycle.enters(2);
    cycle.fills(2, "B2", 2, 400, 1);
    cycle.exits(2);
    cycle.exits(2);
    cycle.fills(3, "S", -2, 420, 2);
    cycle.fills(4, "L", -2, 430, 3);
    cycle.does(says(&cycle, "L", 0));
    // One is short now, and no trade holds any. That is no question of whose it was.
    assert_eq!((held(&cycle), long(&cycle)), (vec![0, -1], -1));
    shows(&mut cycle, -1);
    assert!(!is_set_apart(&cycle));
}

/// A correction of the sale takes it back from the trade that was given it, and asks again.
#[test]
fn a_correction_of_what_was_sold_too_much_asks_again() {
    let mut cycle = sold_too_much();
    cycle.does(says(&cycle, "L", 0));
    let fewer = fill(4, "L", -1, 430, 3);
    cycle.corrects(2, fewer);
    assert_eq!((held(&cycle), long(&cycle)), (vec![5, -1], 4));
    assert!(is_set_apart(&cycle));
}

#[test]
fn a_restart_keeps_what_was_sold_too_much() {
    let mut cycle = sold_too_much();
    cycle.desk.restart();
    assert_eq!(held(&cycle), [5, -2]);
    cycle.does(says(&cycle, "L", 0));
    cycle.desk.restart();
    assert_eq!(held(&cycle), [3, 0]);
}

#[test]
fn arithmetic_answers_when_everything_is_sold_or_one_trade_is_left() {
    let mut cycle = two();
    cycle.does(sale(77, "O", 3));
    cycle.does(sale(78, "P", 4));
    assert_eq!((held(&cycle), long(&cycle)), (vec![0, 0], 0));
    shows(&mut cycle, 0);
    assert!(!is_set_apart(&cycle));

    // The engine has sold all of the second one.
    let mut cycle = two();
    cycle.does(sale(77, "O", 1));
    cycle.sells(super::protection::EXIT, 2);
    cycle.fills(3, "S", -2, 420, 2);
    assert_eq!((held(&cycle), long(&cycle)), (vec![4, 0], 4));
}

/// A trade that bought after a sale did not sell it.
#[test]
fn an_older_sale_is_not_of_a_later_trade() {
    let mut cycle = Cycle::new();
    // The owner has sold what V2 never had.
    cycle.does(sold("O", 3, 1));
    cycle.enters(5);
    cycle.fills(1, "B1", 5, 400, 2);
    assert_eq!((held(&cycle), long(&cycle)), (vec![5], 5));
    // One in the same second can be of it, in whatever order they are told.
    let mut cycle = Cycle::new();
    cycle.does(sold("O", 3, 1));
    cycle.enters(5);
    cycle.fills(1, "B1", 5, 400, 1);
    assert_eq!((held(&cycle), long(&cycle)), (vec![2], 2));
}

#[test]
fn the_owner_can_only_name_an_open_sale_and_an_open_trade() {
    // One of the engine's own orders that sold no more than its trade held is right as it is.
    let mut cycle = two();
    cycle.exits(2);
    cycle.fills(3, "S1", -2, 420, 2);
    let step = cycle.desk.step(says(&cycle, "S1", 0));
    assert_eq!(refused(&step).code, ReasonCode::UnknownId);
    assert_eq!(held(&cycle), [5, 0]);

    let mut cycle = two();
    cycle.does(sale(77, "O", 1));
    let bought = says(&cycle, "B1", 0);
    let unknown = says(&cycle, "Q", 0);
    let no_trade = What::AssignSale {
        exec_key: key("O", 1),
        trade_id: TradeId::draw(&mut cycle.desk.ids, TsNs(START)).unwrap(),
    };
    for what in [bought, unknown, no_trade] {
        let step = cycle.desk.step(what);
        assert_eq!(refused(&step).code, ReasonCode::UnknownId);
    }
    assert_eq!(held(&cycle), [5, 2]);
}

/// While a sell of the engine has no answer the sale can be its own, and then it is counted for the
/// order. Without the engine's order it is of the trade.
#[test]
fn a_sale_that_can_be_of_an_order_of_the_engine_waits_for_that_order() {
    let mut cycle = Cycle::holding(5);
    cycle.desk.capabilities.lookup = OrderLookup::HistoryOnly;
    cycle.sells(super::protection::EXIT, 2);
    let nameless = ExecutionReport {
        ids: under("N9"),
        ..fill(77, "O", -2, 420, 2)
    };
    cycle.does(heard_of(nameless));
    assert_eq!((held(&cycle), long(&cycle)), (vec![5], 3));
}

/// The owner was wrong: the sale was of an order of the engine that was lost. The second is the
/// word that says so.
fn given_to_the_wrong_one() -> (Cycle, OrderReport) {
    let mut cycle = Cycle::holding(2);
    cycle.enters(5);
    cycle.fills(2, "B2", 5, 400, 1);
    cycle.sells(super::protection::EXIT, 2);
    let order_id = cycle.orders[2];
    let own = ExecutionReport {
        ids: under("H9"),
        ..fill(77, "O", -2, 420, 2)
    };
    cycle.does(heard_of(own));
    let order = cycle.desk.account.order(order_id).unwrap();
    assert_eq!(order.created().trade_id, cycle.trades[1]);
    cycle.does(says(&cycle, "O", 0));
    assert_eq!((held(&cycle), long(&cycle)), (vec![0, 5], 5));
    let known = OrderReport {
        ids: under("H9"),
        ..report(order_id, ReportedStatus::Filled, 2)
    };
    (cycle, known)
}

/// A trade that is over keeps it: its result has been told.
#[test]
fn a_trade_that_is_over_gives_no_sale_back() {
    let (mut cycle, known) = given_to_the_wrong_one();
    let order_id = known.order_id.unwrap();
    shows(&mut cycle, 5);
    cycle.pays("B1", 100);
    cycle.pays("O", 100);
    let trades = &cycle.desk.account.trades;
    assert!(trades.ledger.get(cycle.trades[0]).unwrap().is_over());
    cycle.does(super::ledger::told_of(known));
    assert_eq!(held(&cycle), [0, 5]);
    assert_eq!(cycle.desk.account.order(order_id).unwrap().filled_qty(), 0);
}

#[test]
fn an_order_takes_its_sale_back_from_the_trade_that_was_given_it() {
    let (mut cycle, known) = given_to_the_wrong_one();
    let order_id = known.order_id.unwrap();
    cycle.does(super::ledger::told_of(known));
    assert_eq!((held(&cycle), long(&cycle)), (vec![2, 3], 5));
    assert_eq!(cycle.desk.account.order(order_id).unwrap().filled_qty(), 2);
}

/// Every step of a desk reads its records back, so these say that a restart knows it all too: a
/// waiting sale is asked about again, and one that was assigned stays so.
#[test]
fn a_restart_keeps_what_was_assigned_and_what_waits() {
    let mut cycle = two();
    cycle.does(sale(77, "O", 1));
    cycle.does(sale(78, "P", 1));
    cycle.does(says(&cycle, "P", 0));
    let step = cycle.desk.restart();
    cycle.reads(&step);
    assert_eq!((held(&cycle), long(&cycle)), (vec![4, 2], 5));
    assert!(is_set_apart(&cycle));
    cycle.does(says(&cycle, "O", 0));
    assert_eq!((held(&cycle), long(&cycle)), (vec![3, 2], 5));
}

/// A sale in another contract or account is no matter of these.
#[test]
fn a_sale_elsewhere_moves_nothing_here() {
    let mut cycle = Cycle::holding(5);
    let elsewhere = ExecutionReport {
        contract: super::trade::in_contract("SPY:SPY:20261112:595:C"),
        ..fill(77, "O", -2, 420, 2)
    };
    cycle.does(heard_of(elsewhere));
    let here: ExposureKey = exposure();
    assert_eq!(cycle.desk.account.trades.ledger.long(&here), 5);
    // Not even when the owner says so.
    let step = cycle.desk.step(says(&cycle, "O", 0));
    assert_eq!(refused(&step).code, ReasonCode::UnknownId);
    assert_eq!(held(&cycle), [5]);
}
