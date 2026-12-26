//! When an account is flat (18 §Activation): a test for each thing that keeps it from that.

use super::ledger::heard_of;
use super::trade::{Cycle, fill, holds, unknown_contract};
use super::unknown::settled_with_the_broker;
use super::*;
use intellect_core::trading_types::Management;

const FLAT: [&str; 0] = [];

/// What keeps it open, each with its underlying.
fn why(desk: &Desk) -> Vec<String> {
    let all = desk.account.not_flat().into_iter();
    let all = all.map(|it| {
        assert_eq!(it.account, ACCOUNT.parse().unwrap());
        let on = it.underlying.map_or("—".to_owned(), |on| on.to_string());
        let why = match it.why {
            Why::Open(_) => "open",
            Why::OfNobody(_) => "of nobody",
            Why::Working(_) => "working",
            Why::Unknown(_) => "unknown",
            Why::LateFill(_) => "late fill",
            Why::NotOurs(_) => "not ours",
        };
        format!("{on} {why}")
    });
    all.collect()
}

/// From its first record on, although nothing has left yet.
#[test]
fn an_order_that_can_still_fill_is_not_flat() {
    let mut desk = Desk::new();
    assert_eq!(why(&desk), FLAT);
    let (order_id, record) = desk.enter(intent(10));
    assert_eq!(why(&desk), ["SPY working"]);
    desk.step(What::Release(record));
    let ack = heard_of_order(order_id, ReportedStatus::Working);
    desk.step(ack);
    assert_eq!(desk.account.not_flat()[0].why, Why::Working(order_id));
    desk.step(heard_of_order(order_id, ReportedStatus::Cancelled));
    assert_eq!(why(&desk), FLAT);
}

fn heard_of_order(order_id: OrderId, status: ReportedStatus) -> What {
    heard(VenueReport::Order(report(order_id, status, 0)))
}

/// One order is one entry, under what is known of it now.
#[test]
fn an_order_of_unknown_fate_and_a_watch_are_not_flat() {
    let mut desk = Desk::new();
    let (order_id, record) = desk.enter(intent(10));
    desk.step(What::Release(record));
    desk.wait(ACK_TIMEOUT);
    assert_eq!(why(&desk), ["SPY unknown"]);
    assert_eq!(desk.account.not_flat()[0].why, Why::Unknown(order_id));
    let resolved = settled_with_the_broker(order_id, "T-1");
    desk.step(What::ResolvedOffPlatform(resolved));
    assert_eq!(why(&desk), ["SPY late fill"]);
    assert_eq!(desk.account.not_flat()[0].why, Why::LateFill(order_id));
}

/// Until the broker has said that it holds nothing either. That fees are missing is no position.
#[test]
fn a_trade_that_holds_something_is_not_flat_and_a_closed_one_is() {
    let mut cycle = Cycle::holding(4);
    cycle.exits(4);
    cycle.has_ended(1, 4);
    let account = &cycle.desk.account;
    let share = account.trades.ledger.get(cycle.trades[0]).unwrap();
    assert_eq!(account.not_flat()[0].why, Why::Open(share.id.clone()));
    // With the sell that can still fill for it.
    assert_eq!(why(&cycle.desk), ["SPY open", "SPY working"]);
    cycle.desk.step(heard_of(fill(2, "S", -4, 150, 2)));
    assert_eq!(why(&cycle.desk), ["SPY open"]);
    let mut differs = cycle.desk.copy();
    differs.step(holds(4));
    assert_eq!(why(&differs), ["SPY open"]);
    cycle.desk.step(holds(0));
    assert_eq!(why(&cycle.desk), FLAT);

    let mut cycle = Cycle::closed(4);
    assert_eq!(why(&cycle.desk), FLAT);
    // Another trade in that contract does not bring it back.
    cycle.enters(2);
    cycle.desk.step(heard_of(fill(3, "B2", 2, 120, 3)));
    let open = why(&cycle.desk).into_iter().filter(|it| it == "SPY open");
    assert_eq!(open.count(), 1);
}

#[test]
fn an_execution_of_nobody_is_not_flat() {
    let of_nobody = |contract: Option<ReportedContract>| {
        let execution = execution("a", 4);
        ExecutionReport {
            ids: ReportedIds::default(),
            contract: contract.unwrap_or(execution.contract.clone()),
            ..execution
        }
    };
    for (contract, expected) in [
        (None, "SPY of nobody"),
        (Some(unknown_contract()), "— of nobody"),
    ] {
        let mut desk = Desk::new();
        let report = of_nobody(contract);
        desk.step(heard_of(report.clone()));
        assert_eq!(why(&desk), [expected]);
        let reported = Why::OfNobody(report.contract.clone());
        assert_eq!(desk.account.not_flat()[0].why, reported);
        // It was a mistake of the venue.
        desk.step(heard_of(corrected(&report, 2, 0)));
        assert_eq!(why(&desk), FLAT);
    }
}

/// Each contract is named, because the owner has to look at each.
#[test]
fn every_contract_with_an_execution_of_nobody_is_named() {
    let mut desk = Desk::new();
    for (id, contract) in [("a", execution("a", 4).contract), ("b", unknown_contract())] {
        desk.step(heard_of(ExecutionReport {
            ids: ReportedIds::default(),
            contract,
            ..execution(id, 4)
        }));
    }
    assert_eq!(why(&desk), ["SPY of nobody", "— of nobody"]);
}

/// A position that the owner has not assigned counts (18 §Activation).
#[test]
fn a_position_of_unknown_origin_is_not_flat() {
    let mut cycle = Cycle::holding(4);
    cycle.has_ended(1, 4);
    let ledger = &mut cycle.desk.account.trades.ledger;
    let share = ledger.get_mut(cycle.trades[0]).unwrap();
    share.management = Management::Unresolved;
    assert_eq!(why(&cycle.desk), ["SPY open"]);
}
