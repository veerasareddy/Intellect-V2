//! An exit that is decided gets out, whatever becomes of the sells before it (M1-31, M1-102). The
//! shields that decide it come with M1-32.
//!
//! `Harness::watch` sees after every step that the sells at the broker never pass what is held.

use crate::harness::{Buy, CALL, Crash, End, Harness, SECOND};
use adapters::sim::{Act, Call, Fault, Withheld};
use intellect_core::enums::Side;
use intellect_core::id::OrderId;
use intellect_core::trading_types::{OrderEnd, OrderState, RejectClass};
use std::thread;
use std::time::Duration;

/// 10 contracts at 4.00. Their target is 25 % above that, at 5.00.
const ENTRY: Buy = Buy {
    of: CALL,
    qty: 10,
    limit: "4.00",
    target: Some(25),
};
const HELD: &str = "HELD RUNG0 MARKET_SELL_REFUSED_LIVE_SELL";
const TICK: Duration = Duration::from_millis(100);

fn one(qty: i64, limit: &str) -> Vec<(i64, String)> {
    vec![(qty, limit.to_owned())]
}

/// Holds all 10. Gives the entry and the target sell, which works.
fn covered(run: &mut Harness) -> (OrderId, OrderId) {
    let entry = run.buy(&ENTRY);
    run.fill(entry, 10, "4.00");
    run.settle();
    assert_eq!(run.resting(Side::Sell), one(10, "5.00"));
    run.bids("2.50");
    (entry, run.newest(Side::Sell))
}

/// Waits until this order works as the only sell there is.
fn until_it_rests(run: &mut Harness, entry: OrderId, at: &str, qty: i64, limit: &str) {
    for _ in 0..100 {
        if run.exit(entry) == at && run.resting(Side::Sell) == one(qty, limit) {
            return;
        }
        run.wait(TICK);
    }
    panic!("{} with {:?}", run.exit(entry), run.resting(Side::Sell));
}

/// The same while the feed shows the bid at every tick, as a live one does: a rung is priced only
/// from a bid of now (REQ-MD-015, ADR-0060).
fn until_it_rests_beside(run: &mut Harness, entry: OrderId, bid: &str, limit: &str) {
    for _ in 0..100 {
        if run.exit(entry) == "RUNG0" && run.resting(Side::Sell) == one(10, limit) {
            return;
        }
        run.bids(bid);
        run.wait(TICK);
    }
    panic!("{} with {:?}", run.exit(entry), run.resting(Side::Sell));
}
/// The end of every one of these runs: the market order sells what is left, and nothing works any
/// more.
fn sells_at_the_market(run: &mut Harness, entry: OrderId, qty: i64) {
    until_it_rests(run, entry, "MKT", qty, "MKT");
    run.fill(run.newest(Side::Sell), qty, "2.00");
    run.settle();
    assert_eq!(run.held_at_broker(), Some(0));
    assert_eq!(run.resting(Side::Sell), []);
    // It is done, and so it is forgotten.
    assert_eq!(run.exit(entry), "—");
}

/// The ladder of scenario 4: from the target to the market order, while the bid falls.
#[test]
fn t_prt_011_an_exit_steps_down_from_the_target_to_the_market() {
    let mut run = Harness::new(1);
    let (entry, target) = covered(&mut run);
    run.stops(entry);
    assert_eq!(run.exit(entry), "CLEARING RUNG0");
    until_it_rests(&mut run, entry, "RUNG0", 10, "2.40");
    assert_eq!(run.state(target), Some(OrderState::Cancelled));
    for (bid, limit, step) in [
        ("2.40", "2.30", "RUNG1"),
        ("2.45", "2.30", "RUNG2"),
        ("2.20", "2.10", "RUNG3"),
    ] {
        run.bids(bid);
        until_it_rests(&mut run, entry, step, 10, limit);
    }
    run.fill(run.newest(Side::Sell), 3, "2.10");
    sells_at_the_market(&mut run, entry, 7);
}

/// Scenario 90, `EXIT_HELD_BY_UNKNOWN_SELL`. Its alerts come with M1-55. The cancel of the target
/// never arrives, and nobody answers the first questions for it.
fn exit_held_by_unknown_sell(run: &mut Harness) {
    let (entry, target) = covered(run);
    run.fault(Call::Cancel, Fault::NeverArrives);
    for _ in 0..3 {
        run.fault(Call::Question, Fault::Unanswered);
    }
    run.stops(entry);
    run.wait(3 * SECOND);
    assert!(matches!(run.state(target), Some(OrderState::Unknown(_))));
    assert_eq!(run.exit(entry), HELD);
    run.resolves(target);
    assert_eq!(run.state(target), Some(OrderState::OffPlatformResolved));
    // The next answer of the venue shows it working.
    while run.exit(entry) == HELD {
        assert_eq!(run.resting(Side::Sell), one(10, "5.00"));
        run.wait(TICK);
    }
    assert_eq!(run.exit(entry), "CLEARING RUNG0");
    sells_at_the_market(run, entry, 10);
    assert_eq!(run.state(target), Some(OrderState::Cancelled));
}

#[test]
fn scenario_90_exit_held_by_unknown_sell() {
    exit_held_by_unknown_sell(&mut Harness::new(1));
}

/// The target ends with a fill whose execution is late.
#[test]
fn scenario_90_the_exit_waits_for_the_execution_of_a_fill() {
    let mut run = Harness::new(1);
    let (entry, target) = covered(&mut run);
    run.happens(Act::Withhold(Withheld::Executions));
    run.stops(entry);
    run.fill(target, 1, "5.00");
    while run.exit(entry) != HELD {
        assert_eq!(run.exit(entry), "CLEARING RUNG0");
        run.wait(TICK);
    }
    assert_eq!(run.resting(Side::Sell), []);
    // The broker named 9 before that execution was here, so it counts as sold after it until a newer
    // position has come (13 §1). The next order has the rest.
    until_it_rests(&mut run, entry, "RUNG0", 8, "2.40");
    sells_at_the_market(&mut run, entry, 9);
}

/// The venue refuses the cancel, and the target works on.
#[test]
fn scenario_90_a_refused_cancel_is_sent_again() {
    let mut run = Harness::new(1);
    let (entry, target) = covered(&mut run);
    let (class, code) = (RejectClass::Temporary, "TOO_BUSY");
    run.fault(Call::Cancel, Fault::Refused { class, code });
    run.stops(entry);
    run.wait(SECOND);
    assert_eq!(run.exit(entry), "CLEARING RUNG0");
    assert_eq!(run.state(target), Some(OrderState::Acked));
    until_it_rests(&mut run, entry, "RUNG0", 10, "2.40");
    sells_at_the_market(&mut run, entry, 10);
}

/// The first rung works in the place of a target that the venue calls cancelled.
fn after_the_end_of_the_target(run: &mut Harness) -> (OrderId, OrderId) {
    let (entry, target) = covered(run);
    let end = OrderEnd::Cancelled;
    run.happens(Act::OrderEnded { order: target, end });
    run.stops(entry);
    until_it_rests(run, entry, "RUNG0", 10, "2.40");
    run.forgives = SECOND;
    (entry, target)
}

/// The target works again beside the rung, so both are ended before the same step begins anew.
#[test]
fn scenario_90_a_target_that_comes_back_is_cancelled_again() {
    let mut run = Harness::new(1);
    let (entry, target) = after_the_end_of_the_target(&mut run);
    run.happens(Act::OrderBack(target));
    assert_eq!(run.exit(entry), "CLEARING RUNG0");
    assert_eq!(run.state(target), Some(OrderState::CancelPending));
    until_it_rests(&mut run, entry, "RUNG0", 10, "2.40");
    assert_eq!(run.state(target), Some(OrderState::Cancelled));
    sells_at_the_market(&mut run, entry, 10);
}

/// It fills once more after its end, and nobody knows of the rest.
#[test]
fn scenario_90_a_late_fill_of_the_target_counts_at_once() {
    let mut run = Harness::new(1);
    let (entry, target) = after_the_end_of_the_target(&mut run);
    run.fill(target, 3, "5.00");
    assert_eq!(run.exit(entry), "CLEARING RUNG0");
    assert_eq!(run.state(target), Some(OrderState::CancelPending));
    until_it_rests(&mut run, entry, "RUNG0", 7, "2.40");
    assert_eq!(run.state(target), Some(OrderState::Cancelled));
    sells_at_the_market(&mut run, entry, 7);
}

/// The next change of an order in place has no answer, and neither have the first questions for it.
fn loses_a_change(run: &mut Harness) {
    run.fault(Call::Replace, Fault::Unanswered);
    for _ in 0..3 {
        run.fault(Call::Question, Fault::Unanswered);
    }
}

/// The owner has moved the target, and nobody knows whether the venue has done it.
#[test]
fn scenario_90_the_exit_waits_for_a_change_without_an_answer() {
    let mut run = Harness::replacing_in_place(1);
    let (entry, target) = covered(&mut run);
    loses_a_change(&mut run);
    run.change(target, 10, "5.50");
    while run.state(target) == Some(OrderState::ReplacePending) {
        run.wait(TICK);
    }
    assert!(matches!(run.state(target), Some(OrderState::Unknown(_))));
    run.stops(entry);
    assert_eq!(run.exit(entry), HELD);
    until_it_rests_beside(&mut run, entry, "2.50", "2.40");
    assert_eq!(run.state(target), Some(OrderState::Cancelled));
    sells_at_the_market(&mut run, entry, 10);
}

/// The same with the change of a rung. The market order is next then.
#[test]
fn scenario_90_the_exit_waits_for_a_rung_that_nobody_knows() {
    let mut run = Harness::replacing_in_place(1);
    let (entry, _) = covered(&mut run);
    run.stops(entry);
    until_it_rests(&mut run, entry, "RUNG0", 10, "2.40");
    let rung = run.newest(Side::Sell);
    loses_a_change(&mut run);
    // The feed stays live, so each step has a bid of now (REQ-MD-015): only the rung holds it up.
    while run.exit(entry) != "HELD MKT MARKET_SELL_REFUSED_LIVE_SELL" {
        run.bids("2.40");
        assert_ne!(run.exit(entry), "MKT");
        run.wait(TICK);
    }
    sells_at_the_market(&mut run, entry, 10);
    assert_eq!(run.state(rung), Some(OrderState::Cancelled));
}

/// As the shields will, it decides the exit at every quote, until nothing is held.
fn leaves_while_its_stop_stands(run: &mut Harness) {
    let (entry, _) = covered(run);
    run.fault(Call::Cancel, Fault::NeverArrives);
    // An order that never left is proven only when the venue must have it by then.
    for _ in 0..1_500 {
        run.bids("2.50");
        run.stops(entry);
        run.wait(TICK);
        if run.resting(Side::Sell) == one(10, "MKT") {
            run.fill(run.newest(Side::Sell), 10, "2.00");
            run.settle();
            assert_eq!(run.held_at_broker(), Some(0));
            assert_eq!(run.resting(Side::Sell), []);
            return;
        }
    }
    panic!("{} with {:?}", run.exit(entry), run.resting(Side::Sell));
}

/// Wherever the engine ends, the exit is decided once more after it, and nothing works beside it.
#[test]
fn t_fsm_298_an_exit_gets_out_after_an_end_at_any_record() {
    let mut run = Harness::new(1);
    leaves_while_its_stop_stands(&mut run);
    let last = run.records.len() as u64;
    let ends_at_any = |how| {
        for at in 1..=last {
            // Only a failed test shows it.
            println!("{how:?} {at}");
            leaves_while_its_stop_stands(&mut Harness::with_crash(1, Some(Crash { at, how })));
        }
    };
    thread::scope(|all| {
        for how in [End::Before, End::Sent, End::After] {
            all.spawn(move || ends_at_any(how));
        }
    });
}
