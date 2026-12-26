//! Together the sells never pass what is held, whichever trade they are of (M1-101).

use crate::harness::{Buy, CALL, Harness};
use adapters::sim::Act;
use intellect_core::enums::Side;
use intellect_core::trading_types::{CancelCause, OrderEnd};

const FIRST: Buy = Buy {
    of: CALL,
    qty: 1_000,
    limit: "4.00",
    target: Some(25),
};
/// On the same contract, with a target of its own at 6.00.
const SECOND: Buy = Buy {
    qty: 500,
    target: Some(50),
    ..FIRST
};

fn sells(all: &[(i64, &str)]) -> Vec<(i64, String)> {
    let all = all.iter().map(|(qty, limit)| (*qty, (*limit).to_owned()));
    all.collect()
}

/// Scenario 28, `FILL_AFTER_FINAL`: an entry fills once more after its cancel.
#[test]
fn scenario_28_fill_after_final() {
    let mut run = Harness::new(1);
    let entry = run.buy(&FIRST);
    run.fill(entry, 600, "4.00");
    run.settle();
    run.cancel(entry, CancelCause::Owner);
    run.settle();
    run.fill(run.newest(Side::Sell), 600, "5.00");
    run.settle();
    assert_eq!(run.statuses(), ["PROVISIONAL", "FINAL"]);
    let last = run.receipts()[1].clone();

    run.fill(entry, 100, "4.00");
    run.settle();
    // Another trade goes on with it, and has a sell for it under the policy of the first one.
    assert_eq!(run.resting(Side::Sell), sells(&[(100, "5.00")]));

    run.fill(run.newest(Side::Sell), 100, "5.00");
    run.settle();
    assert_eq!(run.held_at_broker(), Some(0));
    let all = ["PROVISIONAL", "FINAL", "PROVISIONAL", "FINAL"];
    assert_eq!(run.statuses(), all);
    let receipts = run.receipts();
    assert_eq!(receipts[1], &last);
    assert_ne!(receipts[2].receipt_id, last.receipt_id);
}

/// Scenario 30, `SHARED_CONTRACT_ALLOCATIONS`. Its spreads come with the entries of spreads.
#[test]
fn scenario_30_shared_contract_allocations() {
    let mut run = Harness::new(1);
    let first = run.buy(&FIRST);
    run.fill(first, 1_000, "4.00");
    run.settle();
    let target = run.newest(Side::Sell);
    // The owner buys more of it while the target of the first trade works.
    let second = run.buy(&SECOND);
    run.fill(second, 500, "4.00");
    run.settle();
    let both = sells(&[(500, "6.00"), (1_000, "5.00")]);
    assert_eq!(run.resting(Side::Sell), both);

    // What the first one sells leaves the second one as it is.
    run.fill(target, 1_000, "5.00");
    run.settle();
    assert_eq!(run.held_at_broker(), Some(500));
    assert_eq!(run.resting(Side::Sell), sells(&[(500, "6.00")]));
}

/// 13 §1: a sell of the owner at the broker can be for either trade, so both leave it its room.
#[test]
fn a_sell_of_the_owner_takes_its_room_from_every_trade() {
    let mut run = Harness::new(1);
    for (buy, qty) in [(&FIRST, 1_000), (&SECOND, 500)] {
        let entry = run.buy(buy);
        run.fill(entry, qty, "4.00");
        run.settle();
    }
    let order = run.owner_sells(200, "9.00");
    run.settle();
    let beside = sells(&[(200, "9.00"), (300, "6.00"), (800, "5.00")]);
    assert_eq!(run.resting(Side::Sell), beside);
    let end = OrderEnd::Cancelled;
    run.happens(Act::OrderEnded { order, end });
    run.settle();
    let both = sells(&[(500, "6.00"), (1_000, "5.00")]);
    assert_eq!(run.resting(Side::Sell), both);
}
