//! Scenario 84, `LIQUIDATION_WINDOW`, and the part of scenario 109 that is about it (M1-34), on a
//! day that ends early. Its rows that need no broker stand in `trading/src/account/tests/window.rs`.
//!
//! The calendars are those that ship: on 2026-12-24 the options on SPX end at 12:00 in Chicago and
//! those on SPY and QQQ at 13:00 in New York, which is the same moment.

use crate::harness::{Buy, Harness, SECOND};
use intellect_core::enums::Side;
use intellect_core::id::OrderId;
use intellect_core::trading_types::OrderState;
use std::time::Duration;
use trading::account::Policy;

const SPX: &str = "SPXW:SPX:20261224:5900:C";
const SPY: &str = "SPY:SPY:20261224:590:C";
const QQQ: &str = "QQQ:QQQ:20261224:500:C";
const MINUTE: Duration = Duration::from_secs(60);
const TICK: Duration = Duration::from_millis(100);
/// 15 minutes before the end, in seconds since 1970: 2026-12-24 11:45 in Chicago.
const OPENS: i64 = 1_798_134_300;
const USER_MANAGED: Policy = Policy::UserManaged { with_target: false };

/// A strategy trade whose only rule by time is the window. Its entry waits for a fill all day.
fn on(contract: &'static str) -> (Harness, OrderId) {
    let mut run = Harness::until_the_window(contract, 84);
    // It begins four hours before the end, and the session half an hour later.
    run.wait(40 * MINUTE);
    let entry = run.buy(&Buy {
        of: contract,
        qty: 10,
        limit: "4.00",
        target: Some(25),
    });
    (run, entry)
}

fn one(qty: i64, limit: &str) -> Vec<(i64, String)> {
    vec![(qty, limit.to_owned())]
}

fn until(run: &mut Harness, moment: i64) {
    let left = u64::try_from(moment - run.second()).unwrap();
    run.wait(Duration::from_secs(left));
}

fn until_it_rests(run: &mut Harness, entry: OrderId, at: &str, qty: i64, limit: &str) {
    for _ in 0..100 {
        if run.exit(entry) == at && run.resting(Side::Sell) == one(qty, limit) {
            return;
        }
        run.wait(TICK);
    }
    panic!("{} with {:?}", run.exit(entry), run.resting(Side::Sell));
}

fn sells_the_rest(run: &mut Harness, entry: OrderId, qty: i64) {
    until_it_rests(run, entry, "MKT", qty, "MKT");
    run.fill(run.newest(Side::Sell), qty, "3.40");
    run.settle();
    assert_eq!(run.held_at_broker(), Some(0));
    assert_eq!(run.resting(Side::Sell), []);
}

/// The window opens a quarter of an hour before the early end, on all three, and not before.
#[test]
fn scenario_84_the_window_moves_with_an_early_close() {
    for (contract, limit) in [(SPX, "3.30"), (SPY, "3.48"), (QQQ, "3.48")] {
        let (mut run, entry) = on(contract);
        run.fill(entry, 10, "4.00");
        run.settle();
        until(&mut run, OPENS - 1);
        run.bids("3.50");
        assert_eq!(run.exit(entry), "—", "{contract}");
        assert_eq!(run.resting(Side::Sell), one(10, "5.00"), "{contract}");
        until(&mut run, OPENS);
        assert_ne!(run.exit(entry), "—", "{contract}");
        until_it_rests(&mut run, entry, "RUNG0", 10, limit);
        sells_the_rest(&mut run, entry, 10);
        let marks = run.purposes(Side::Sell);
        let after = marks.iter().skip(1);
        assert_eq!(marks.first().unwrap(), "FILL_PROTECTION");
        assert!(after.clone().count() > 0 && after.clone().all(|it| it == "LIQUIDATION_WINDOW"));
    }
}

/// After the early end nothing is sent any more, also not at the time of a normal day.
#[test]
fn scenario_84_nothing_is_sent_after_the_early_close() {
    let (mut run, entry) = on(SPX);
    run.fill(entry, 10, "4.00");
    run.settle();
    run.sets(entry, USER_MANAGED);
    run.settle();
    until(&mut run, OPENS + 15 * 60);
    run.settle();
    let known = run.purposes(Side::Sell);
    assert_eq!(known, ["FILL_PROTECTION"]);
    // 15 minutes before the end of a normal day, and that end.
    until(&mut run, OPENS + 3 * 3_600 - 1);
    run.wait(20 * MINUTE);
    assert_eq!(run.purposes(Side::Sell), known);
    assert_eq!(run.exit(entry), "—");
}

/// An engine that starts inside the window sells before any target is placed.
#[test]
fn scenario_84_an_engine_that_starts_inside_the_window_sells() {
    let (mut run, entry) = on(SPX);
    run.fill(entry, 10, "4.00");
    run.settle();
    until(&mut run, OPENS);
    run.restart();
    run.bids("3.50");
    run.settle();
    sells_the_rest(&mut run, entry, 10);
    let marks = run.purposes(Side::Sell);
    let targets = marks.iter().filter(|it| *it == "FILL_PROTECTION");
    assert_eq!(targets.count(), 1);
}

/// Scenario 109: an entry that is half filled. What is still to be bought is cancelled, and what is
/// held is sold, also what is bought before the cancel is confirmed.
#[test]
fn scenario_109_an_entry_half_filled_when_the_window_opens() {
    for restarts in [false, true] {
        let (mut run, entry) = on(SPX);
        run.fill(entry, 4, "4.00");
        run.settle();
        until(&mut run, OPENS);
        assert_eq!(run.state(entry), Some(OrderState::CancelPending));
        if restarts {
            run.restart();
        } else {
            run.fill(entry, 1, "4.00");
        }
        run.bids("3.50");
        run.settle();
        assert_eq!(run.state(entry), Some(OrderState::Cancelled));
        assert_eq!(run.resting(Side::Buy), []);
        sells_the_rest(&mut run, entry, if restarts { 4 } else { 5 });
        run.wait(10 * SECOND);
        assert_eq!(run.resting(Side::Sell), []);
    }
}

/// Scenario 109: under the owner an entry that rests works on. When the owner gives the position
/// back it is cancelled.
#[test]
fn scenario_109_the_owner_takes_over_and_gives_back_inside_the_window() {
    let (mut run, entry) = on(SPX);
    run.fill(entry, 4, "4.00");
    run.settle();
    run.sets(entry, USER_MANAGED);
    run.settle();
    until(&mut run, OPENS + 60);
    run.settle();
    assert_eq!(run.resting(Side::Buy), one(6, "4.00"));
    assert_eq!(run.resting(Side::Sell), []);
    run.bids("3.50");
    run.sets(entry, Policy::SystemManaged);
    run.settle();
    assert_eq!(run.state(entry), Some(OrderState::Cancelled));
    sells_the_rest(&mut run, entry, 4);
}
