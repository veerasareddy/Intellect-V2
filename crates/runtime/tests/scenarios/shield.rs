//! Scenarios 4 to 7: a rule of the Day Shield decides, and protection or the ladder acts (M1-32).
//!
//! The values are those that ship (18 §Shields). Only the rescue is off, which would end a trade at
//! the time stop before the rules that these scenarios are about.

use crate::harness::{Buy, CALL, Harness, SECOND};
use intellect_core::enums::Side;
use intellect_core::id::OrderId;
use intellect_core::num::Pct;
use std::time::Duration;
use trading::account::{MaxHoldAction, ShieldSettings, SoftStop};

const MINUTE: Duration = Duration::from_secs(60);
/// 10 contracts at 4.00. Their target is 25 % above that, at 5.00.
const ENTRY: Buy = Buy {
    of: CALL,
    qty: 10,
    limit: "4.00",
    target: Some(25),
};

const fn percent(percent: i64) -> Pct {
    Pct::from_micros(percent * 10_000)
}

pub const fn day() -> ShieldSettings {
    ShieldSettings {
        hard_stop: percent(60),
        last_valid_hard_stop: None,
        time_stop: Duration::from_secs(15 * 60),
        time_stop_trail: percent(5),
        time_stop_negative_trail: percent(2),
        extension: Duration::from_secs(5 * 60),
        extension_loss: None,
        soft_stop: Some(SoftStop {
            loss: percent(30),
            modify: percent(25),
        }),
        max_hold: Duration::from_secs(60 * 60),
        max_hold_action: MaxHoldAction::MarketSell,
        stale_sell_gap: None,
    }
}

/// Holds all 10 with their target, a moment after the fill.
fn covered(seed: u64) -> (Harness, OrderId) {
    let mut run = Harness::new(seed);
    run.shield = Some(day());
    let entry = run.buy(&ENTRY);
    run.fill(entry, 10, "4.00");
    run.settle();
    rests(&run, "5.00");
    (run, entry)
}

fn rests(run: &Harness, limit: &str) {
    assert_eq!(run.resting(Side::Sell), [(10, limit.to_owned())]);
}

/// The bids fall below each rung until the market order goes, which sells everything.
fn leaves_down_the_ladder(run: &mut Harness, entry: OrderId, rungs: [(&str, &str); 4]) {
    for (number, (bid, limit)) in rungs.into_iter().enumerate() {
        run.bids(bid);
        let rung = format!("RUNG{number}");
        let is_there = |run: &Harness| {
            run.exit(entry) == rung && run.resting(Side::Sell) == [(10, limit.to_owned())]
        };
        waits_until(run, is_there);
    }
    waits_until(run, |run| {
        run.exit(entry) == "MKT" && run.resting(Side::Sell) == [(10, "MKT".to_owned())]
    });
    run.fill(run.newest(Side::Sell), 10, "1.00");
    run.settle();
    assert_eq!(run.held_at_broker(), Some(0));
    assert_eq!(run.resting(Side::Sell), []);
    // It is done, and so it is forgotten.
    assert_eq!(run.exit(entry), "—");
}

fn waits_until(run: &mut Harness, is_there: impl Fn(&Harness) -> bool) {
    for _ in 0..100 {
        if is_there(run) {
            return;
        }
        run.wait(SECOND / 10);
    }
    panic!("it never comes, with {:?}", run.resting(Side::Sell));
}

/// Scenario 4, `SHIELD_HARD_STOP_LADDER_TO_MKT`: no rung is above the one before it, also when the
/// bid is.
#[test]
fn scenario_04_shield_hard_stop_ladder_to_mkt() {
    let (mut run, entry) = covered(4);
    // A tick above the loss of 60 %.
    run.bids("1.65");
    run.settle();
    rests(&run, "5.00");
    let rungs = [
        ("1.60", "1.50"),
        ("1.50", "1.40"),
        ("1.60", "1.40"),
        ("1.30", "1.20"),
    ];
    leaves_down_the_ladder(&mut run, entry, rungs);
}

/// Scenario 5, `TIME_STOP_PROFIT_LOCK`: 5 % above the entry, and a later dip lowers it no more.
#[test]
fn scenario_05_time_stop_profit_lock() {
    let (mut run, _) = covered(5);
    run.wait(14 * MINUTE);
    run.bids("4.10");
    run.settle();
    rests(&run, "5.00");
    run.wait(MINUTE);
    run.bids("4.10");
    run.settle();
    rests(&run, "4.20");
    for bid in ["3.90", "2.70"] {
        run.bids(bid);
        run.wait(6 * MINUTE);
        run.bids(bid);
        run.settle();
        rests(&run, "4.20");
    }
}

/// Scenario 6, `SOFT_STOP_REPRICE`: at a loss of 30 % after the time stop the target goes to 25 %
/// below the entry. Before it such a loss changes nothing.
#[test]
fn scenario_06_soft_stop_reprice() {
    let (mut run, _) = covered(6);
    run.wait(14 * MINUTE);
    run.bids("2.80");
    run.settle();
    rests(&run, "5.00");
    run.wait(MINUTE);
    run.bids("2.80");
    run.settle();
    rests(&run, "3.00");
}

/// Scenario 7, `MAX_HOLD_EXIT`: the longest hold sells through the ladder, whatever the price is.
#[test]
fn scenario_07_max_hold_exit() {
    let (mut run, entry) = covered(7);
    run.wait(59 * MINUTE);
    run.bids("4.10");
    run.settle();
    assert_eq!(run.exit(entry), "—");
    // The bid stays fresh until the hour is over, or the exit would go to the market at once.
    for _ in 0..600 {
        if run.exit(entry) == "—" {
            run.bids("4.10");
            run.wait(SECOND / 10);
        }
    }
    // A tick is 0.10 from 3.00 up, so two of them are 0.20.
    let rungs = [
        ("4.10", "3.90"),
        ("4.00", "3.80"),
        ("3.90", "3.70"),
        ("3.80", "3.60"),
    ];
    leaves_down_the_ladder(&mut run, entry, rungs);
}
