//! What is open when the app is about to end (19 §4), and what a planned stop waits for (08 §Platform
//! mode): a test for each word of the list.

use super::imported::lost;
use super::ladder::Leaving;
use super::ledger::{heard_of, key, told_of};
use super::others::{owners_sell, sale};
use super::protection::Guarded;
use super::trade::{Cycle, NOTHING, unknown_contract};
use super::unknown::settled_with_the_broker;
use super::*;
use intellect_core::trading_types::{OpenOrderAtStop, OrderAtStop, PositionAtStop, StopProtection};

/// The list in short: each position and order with its words, and `!` for what the stop always waits
/// for, `?` for what it waits for until the owner knows of it.
fn at_stop(desk: &Desk) -> Vec<String> {
    at_stop_at(desk, TsNs(START + desk.now))
}

fn at_stop_at(desk: &Desk, now: TsNs) -> Vec<String> {
    let mark = |waits| match waits {
        WaitsAtStop::No => "",
        WaitsAtStop::UntilKnown => "?",
        WaitsAtStop::Always => "!",
    };
    let list = desk.account.at_stop(now);
    let positions = list.positions.iter().map(|it| {
        let PositionAtStop {
            qty, protection, ..
        } = &it.shown;
        assert_eq!(it.shown.position.account, desk.account.account);
        format!("holds {} {protection}{}", qty.get(), mark(it.waits))
    });
    let orders = list.orders.iter().map(|it| {
        let OpenOrderAtStop {
            side,
            open_qty,
            state,
            at_stop,
            ..
        } = &it.shown;
        assert_eq!(it.shown.account, desk.account.account);
        format!("{side} {open_qty} {state} {at_stop}{}", mark(it.waits))
    });
    let mut all: Vec<_> = positions.chain(orders).collect();
    if !list.is_all_named {
        all.push("something without a name".to_owned());
    }
    if list.fees_not_final > 0 {
        all.push(format!("{} without final fees", list.fees_not_final));
    }
    all
}

#[test]
fn an_entry_is_cancelled_and_the_stop_waits_for_its_end() {
    let mut desk = Desk::new();
    assert_eq!(at_stop(&desk), NOTHING);
    let (order_id, record) = desk.enter(intent(10));
    assert_eq!(at_stop(&desk), ["BUY 10 CREATED CANCELLED!"]);
    desk.step(What::Release(record));
    assert_eq!(at_stop(&desk), ["BUY 10 SUBMITTING CANCELLED!"]);
    desk.step(told(report(order_id, ReportedStatus::Working, 0)));
    assert_eq!(at_stop(&desk), ["BUY 10 ACKED CANCELLED!"]);
    let asks = desk.wants_dead(order_id, CancelCause::PlatformStopping);
    desk.step(What::Release(record_of(&asks)));
    assert_eq!(at_stop(&desk), ["BUY 10 CANCEL_PENDING CANCELLED!"]);
    desk.step(told(report(order_id, ReportedStatus::Cancelled, 0)));
    assert_eq!(at_stop(&desk), NOTHING);
}

/// Asked for in every lap, and wanted dead once. A refused cancel is decided again by the order itself
/// (08 §Order, "A wanted cancel").
#[test]
fn t_fsm_100_only_an_entry_that_works_is_cancelled_and_only_once() {
    let mut desk = Desk::new();
    let none: [OrderId; 0] = [];
    let (order_id, record) = desk.enter(intent(10));
    assert_eq!(desk.account.entries_to_end(), none, "it is withdrawn");
    desk.step(What::Release(record));
    assert_eq!(desk.account.entries_to_end(), [order_id]);
    // This wish can end with the window, and the stop's does not.
    desk.wants_dead(order_id, CancelCause::TradeWindowClosed);
    assert_eq!(desk.account.entries_to_end(), [order_id]);
    desk.wants_dead(order_id, CancelCause::PlatformStopping);
    assert_eq!(desk.account.entries_to_end(), none);
    desk.step(told(report(order_id, ReportedStatus::Cancelled, 0)));
    assert_eq!(desk.account.entries_to_end(), none);

    let mut desk = Desk::new();
    let (order_id, record) = desk.enter(intent(10));
    desk.step(What::Release(record));
    desk.wait(ACK_TIMEOUT);
    assert_eq!(desk.account.entries_to_end(), none, "nobody knows of it");
    desk.step(told(report(order_id, ReportedStatus::Working, 0)));
    assert_eq!(desk.account.entries_to_end(), [order_id]);

    // No sell is one: what protects and what runs goes on.
    for trade in [
        Leaving::covered(10, 10),
        Leaving::at_the_first_rung(),
        Leaving::at_the_market(),
    ] {
        assert_eq!(trade.desk.account.entries_to_end(), none);
    }
}

/// The owner has to know of such an order, and nobody can wait for its end.
#[test]
fn an_order_of_unknown_fate_and_a_watched_one_may_fill() {
    let mut desk = Desk::new();
    let (order_id, record) = desk.enter(intent(10));
    desk.step(What::Release(record));
    desk.wait(ACK_TIMEOUT);
    assert_eq!(at_stop(&desk), ["BUY 10 UNKNOWN MAY_FILL?"]);
    let resolved = settled_with_the_broker(order_id, "T-1");
    desk.step(What::ResolvedOffPlatform(resolved));
    assert_eq!(at_stop(&desk), ["BUY 10 OFF_PLATFORM_RESOLVED MAY_FILL?"]);
}

#[test]
fn a_covered_position_can_be_left_and_its_sell_stays() {
    let mut trade = Leaving::covered(10, 10);
    assert_eq!(
        at_stop(&trade.desk),
        ["holds 10 AT_BROKER", "SELL 10 ACKED STAYS"]
    );
    // A part of it has sold, and the rest covers the rest.
    trade.fills(2, "S", 4);
    assert_eq!(
        at_stop(&trade.desk),
        ["holds 6 AT_BROKER", "SELL 6 PARTIAL STAYS"]
    );
}

/// The protection that is being placed is waited for through its order, also when the owner knows
/// that the position is not covered.
#[test]
fn a_position_whose_protection_is_on_its_way_is_not_covered_yet() {
    let mut trade = Guarded::obligated();
    // The entry of 10 has filled 4 of them.
    let list = |trade: &Guarded| at_stop(&trade.desk);
    let entry = "BUY 6 PARTIAL CANCELLED!";
    let holds = "holds 4 NONE?";
    assert_eq!(list(&trade), [holds, entry, "SELL 4 CREATED STAYS!"]);
    trade.leaves();
    assert_eq!(list(&trade), [holds, entry, "SELL 4 SUBMITTING STAYS!"]);
    trade.works(2, 0);
    let covered = ["holds 4 AT_BROKER", entry, "SELL 4 ACKED STAYS"];
    assert_eq!(list(&trade), covered);
    // More is bought, so the sell of 4 has to go for one of 8.
    trade.fills(1, "B", 4);
    let sell = "SELL 4 ACKED STAYS!";
    let entry = "BUY 2 PARTIAL CANCELLED!";
    assert_eq!(list(&trade), ["holds 8 NONE?", entry, sell]);
    trade.leaves();
    let sell = "SELL 4 CANCEL_PENDING STAYS!";
    assert_eq!(list(&trade), ["holds 8 NONE?", entry, sell]);
}

/// Its orders are not listed again: the exit places and ends them by itself.
#[test]
fn an_exit_runs_until_its_end_and_in_every_step_of_it() {
    let runs = ["holds 10 EXIT_RUNS!"];
    let mut trade = Leaving::covered(10, 10);
    trade.bids(50);
    trade.stops();
    assert_eq!(at_stop(&trade.desk), runs, "it clears");
    assert_eq!(at_stop(&Leaving::at_the_first_rung().desk), runs);
    assert_eq!(at_stop(&Leaving::at_rung(3).desk), runs);
    assert_eq!(at_stop(&Leaving::at_the_market().desk), runs);
    let held = Leaving::unsure_of_the_market_order();
    assert_eq!(at_stop(&held.desk), runs, "it is held");
    let mut trade = Leaving::at_the_market();
    trade.fills(2, "S", 10);
    // Until the broker has said that it holds nothing the trade is open, but nothing is held.
    assert_eq!(at_stop(&trade.desk), ["1 without final fees"]);
}

/// An exit of the owner that no rule of the engine has decided.
#[test]
fn a_flatten_of_the_owner_runs_and_a_limit_order_of_the_owner_covers() {
    let mut trade = Cycle::holding(4);
    trade.sells(OrderPurpose::Exit(OrderMark::OwnerFlatten), 4);
    assert_eq!(at_stop(&trade.desk), ["holds 4 EXIT_RUNS!"]);
    let mut trade = Cycle::holding(4);
    trade.sells(OrderPurpose::Exit(OrderMark::OwnerLimitExit), 4);
    let list = at_stop(&trade.desk);
    assert_eq!(list, ["holds 4 NONE", "SELL 4 SUBMITTING STAYS!"]);
    let order_id = trade.orders[1];
    trade.does(told(report(order_id, ReportedStatus::Working, 0)));
    let list = at_stop(&trade.desk);
    assert_eq!(list, ["holds 4 AT_BROKER", "SELL 4 ACKED STAYS"]);
}

/// The rule of the trade asks for no order, so nobody waits for one. It is not covered all the same.
#[test]
fn a_position_that_nothing_has_to_protect_is_not_waited_for() {
    let trade = Leaving::holding(10, 10);
    assert_eq!(at_stop(&trade.desk), ["holds 10 NONE"]);
}

#[test]
fn a_position_after_its_last_trade_only_waits_for_its_settlement() {
    let trade = Guarded::covered();
    let share = trade.desk.account.trades.ledger.all().next().unwrap();
    let last = share.series.times.last_trade();
    let first = |now| at_stop_at(&trade.desk, now).swap_remove(0);
    assert_eq!(first(TsNs(last.0 - 1)), "holds 4 AT_BROKER");
    assert_eq!(first(last), "holds 4 AWAITS_SETTLEMENT");
}

/// Two trades in one contract are one position, and it says what holds for the worse part.
#[test]
fn two_trades_in_a_contract_are_one_position() {
    let mut trade = Leaving::covered(10, 10);
    trade.enters(5, None);
    trade.fills(3, "B", 5);
    let list = at_stop(&trade.desk);
    assert_eq!(list, ["holds 15 NONE", "SELL 10 ACKED STAYS"]);
    // And the stop waits for the owner's word on that part.
    let mut trade = Leaving::covered(10, 10);
    trade.desk.step(heard_of(ExecutionReport {
        ids: ReportedIds::default(),
        ..execution("a", 4)
    }));
    let list = at_stop(&trade.desk);
    assert_eq!(list, ["holds 14 NONE?", "SELL 10 ACKED STAYS"]);
}

/// It comes off the position. Once nothing is held, only a sell that still works is left to tell,
/// also one of an exit, because it could sell what nobody has, and the fee of that sale.
#[test]
fn a_sale_of_the_owner_at_the_broker_comes_off_the_position() {
    let after = |mut trade: Leaving, qty| {
        trade.desk.step(sale(77, "own", qty));
        at_stop(&trade.desk)
    };
    let covered = || Leaving::covered(10, 10);
    // It is too large now, so it is being ended.
    let sell = "SELL 10 ACKED STAYS!";
    assert_eq!(after(covered(), 4), ["holds 6 NONE?", sell]);
    let fees = "1 without final fees";
    assert_eq!(after(covered(), 10), [sell, fees]);
    for exits in [Leaving::at_the_first_rung, Leaving::at_the_market] {
        assert_eq!(after(exits(), 4), ["holds 6 EXIT_RUNS!"]);
        assert_eq!(after(exits(), 10), [sell, fees]);
    }
}

/// Of two trades nobody knows which one has sold. Once the owner has said so, that trade has it,
/// and it is taken off once.
#[test]
fn a_sale_that_the_owner_assigns_comes_off_the_position_once() {
    let mut trade = Leaving::covered(10, 10);
    trade.enters(5, None);
    trade.fills(3, "B", 5);
    trade.desk.step(sale(77, "own", 7));
    let first = |trade: &Leaving| at_stop(&trade.desk).swap_remove(0);
    assert_eq!(first(&trade), "holds 8 NONE?");
    let exec_key = key("own", 1);
    let trade_id = trade.order(3).created().trade_id;
    // It holds 5 of them, so 2 are still of nobody.
    trade.desk.step(What::AssignSale { exec_key, trade_id });
    assert_eq!(first(&trade), "holds 8 NONE?");
}

/// Nobody knows what an imported sell is for, so it covers nothing (13 §1).
#[test]
fn an_imported_sell_is_listed_and_covers_nothing() {
    let mut trade = Cycle::holding(4);
    trade.does(told_of(lost(77, Side::Sell, 4)));
    let list = at_stop(&trade.desk);
    assert_eq!(list, ["holds 4 NONE", "SELL 4 ACKED STAYS"]);
}

#[test]
fn what_no_trade_has_taken_is_a_position_that_nothing_covers() {
    let of_nobody = |contract: Option<ReportedContract>| {
        let execution = execution("a", 4);
        let contract = contract.unwrap_or(execution.contract.clone());
        let mut desk = Desk::new();
        desk.step(heard_of(ExecutionReport {
            ids: ReportedIds::default(),
            contract,
            ..execution
        }));
        at_stop(&desk)
    };
    assert_eq!(of_nobody(None), ["holds 4 NONE?"]);
    let without_a_name = ["something without a name"];
    assert_eq!(of_nobody(Some(unknown_contract())), without_a_name);
    let mut desk = Desk::new();
    desk.step(owners_sell("77", 3));
    assert_eq!(at_stop(&desk), without_a_name);
}

/// Only the fees of what is closed are counted.
#[test]
fn the_receipts_without_their_final_fees_are_counted() {
    let trade = Cycle::holding(4);
    assert_eq!(at_stop(&trade.desk), ["holds 4 NONE"]);
    assert_eq!(at_stop(&Cycle::flat(4).desk), ["1 without final fees"]);
    assert_eq!(at_stop(&Cycle::closed(4).desk), NOTHING);
}

/// Whatever becomes of it, a simulated position ends with the app.
#[test]
fn everything_simulated_ends_with_the_app() {
    let simulated = |mut desk: Desk| {
        desk.account.account = "sim:paper:SIM".parse().unwrap();
        let list = desk.account.at_stop(TsNs(START));
        let positions = list.positions.iter();
        assert!(positions.clone().all(|it| it.shown.simulated));
        assert!(list.orders.iter().all(|it| it.shown.simulated));
        let positions = positions.map(|it| (it.shown.protection, it.waits));
        let orders = list.orders.iter().map(|it| (it.shown.at_stop, it.waits));
        (positions.collect::<Vec<_>>(), orders.collect::<Vec<_>>())
    };
    let (no, always) = (WaitsAtStop::No, WaitsAtStop::Always);
    let covered = simulated(Leaving::covered(10, 10).desk);
    let with_engine = StopProtection::WithEngine;
    assert_eq!(covered.0, [(with_engine, no)]);
    assert_eq!(covered.1, [(OrderAtStop::Ends, no)]);
    let runs = simulated(Leaving::at_the_first_rung().desk);
    assert_eq!(runs.0, [(StopProtection::ExitRuns, always)]);
    let mut desk = Desk::new();
    desk.enter(intent(10));
    assert_eq!(simulated(desk).1, [(OrderAtStop::Ends, always)]);
}

#[test]
fn the_lists_of_two_accounts_are_one() {
    let now = TsNs(START);
    let mut all = Leaving::covered(10, 10).desk.account.at_stop(now);
    let mut nameless = Desk::new();
    nameless.step(owners_sell("77", 3));
    all.add(nameless.account.at_stop(now));
    all.add(Cycle::flat(4).desk.account.at_stop(now));
    assert_eq!((all.positions.len(), all.orders.len()), (1, 1));
    assert!(!all.is_all_named);
    assert_eq!(all.fees_not_final, 1);
    assert_eq!(AtStop::default(), Desk::new().account.at_stop(now));
}
