//! Scenario 89, `OWNER_TAKES_OVER` (M1-33). Every row of it stands as a test of its own in
//! `trading/src/account/tests/owner_exit.rs`. Here the simulated broker says what becomes of the
//! orders, and the engine may end at any record. The alerts come with M1-55.
//!
//! `Harness::watch` sees after every step that the sells at the broker never pass what is held.

use crate::harness::{Buy, CALL, Crash, End, Harness, SECOND};
use adapters::sim::Act;
use intellect_core::enums::Side;
use intellect_core::id::OrderId;
use intellect_core::trading_types::{CancelCause, OrderEnd, OrderState};
use std::thread;
use std::time::Duration;
use trading::account::Policy;

/// 10 contracts at 4.00. Their target is 25 % above that, at 5.00.
const ENTRY: Buy = Buy {
    of: CALL,
    qty: 10,
    limit: "4.00",
    target: Some(25),
};
const TICK: Duration = Duration::from_millis(100);
const SYSTEM_MANAGED: Policy = Policy::SystemManaged;
const USER_MANAGED: Policy = Policy::UserManaged { with_target: false };

fn one(qty: i64, limit: &str) -> Vec<(i64, String)> {
    vec![(qty, limit.to_owned())]
}

/// Holds all 10 with their target.
fn covered(run: &mut Harness) -> OrderId {
    let entry = run.buy(&ENTRY);
    run.fill(entry, 10, "4.00");
    run.settle();
    assert_eq!(run.resting(Side::Sell), one(10, "5.00"));
    run.bids("3.50");
    entry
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

/// A flatten runs, and the owner names a price in the middle of it.
#[test]
fn scenario_89_the_owners_order_takes_the_place_of_the_rounds() {
    let mut run = Harness::new(89);
    let entry = covered(&mut run);
    run.flattens(entry);
    until_it_rests(&mut run, entry, "RUNG0", 10, "3.30");
    let rung = run.newest(Side::Sell);
    run.exits_at(entry, "3.60");
    // The order of the ladder is dead first, and only then is there another one.
    assert_eq!(run.newest(Side::Sell), rung);
    assert_eq!(run.state(rung), Some(OrderState::CancelPending));
    until_it_rests(&mut run, entry, "OWNER_ORDER", 10, "3.60");
    assert_eq!(run.state(rung), Some(OrderState::Cancelled));
    run.wait(30 * SECOND);
    until_it_rests(&mut run, entry, "OWNER_ORDER", 10, "3.60");

    // The venue ends it with some left. No stop stands, so there is a target again.
    let own = run.newest(Side::Sell);
    run.fill(own, 4, "3.60");
    let end = OrderEnd::Cancelled;
    run.happens(Act::OrderEnded { order: own, end });
    until_it_rests(&mut run, entry, "DONE", 6, "5.00");
    let marks = [
        "FILL_PROTECTION",
        "OWNER_FLATTEN",
        "OWNER_LIMIT_EXIT",
        "FILL_PROTECTION",
    ];
    assert_eq!(run.purposes(Side::Sell), marks);
}

/// A stop that comes while the owner's order rests replaces it. An order that the owner sends while
/// that stop stands rests, and gives way to the next round when it ends.
#[test]
fn scenario_89_a_stop_and_the_owners_order_take_turns() {
    let mut run = Harness::new(89);
    let entry = covered(&mut run);
    run.exits_at(entry, "3.60");
    until_it_rests(&mut run, entry, "OWNER_ORDER", 10, "3.60");
    run.bids("1.50");
    run.stops(entry);
    until_it_rests(&mut run, entry, "RUNG0", 10, "1.40");
    run.exits_at(entry, "1.80");
    until_it_rests(&mut run, entry, "OWNER_ORDER", 10, "1.80");
    // The same stop, which is judged again with every quote.
    for _ in 0..20 {
        run.bids("1.50");
        run.stops(entry);
        run.wait(TICK);
    }
    until_it_rests(&mut run, entry, "OWNER_ORDER", 10, "1.80");
    run.cancel(run.newest(Side::Sell), CancelCause::Owner);
    until_it_rests(&mut run, entry, "RUNG0", 10, "1.40");
}

/// The engine ends while the owner's order rests. It goes on, and nothing is sent beside it.
#[test]
fn scenario_89_the_owners_order_rests_on_after_a_restart() {
    let mut run = Harness::new(89);
    let entry = covered(&mut run);
    run.exits_at(entry, "3.60");
    until_it_rests(&mut run, entry, "OWNER_ORDER", 10, "3.60");
    let own = run.newest(Side::Sell);
    run.restart();
    run.settle();
    run.wait(10 * SECOND);
    until_it_rests(&mut run, entry, "OWNER_ORDER", 10, "3.60");
    assert_eq!(run.newest(Side::Sell), own);
    run.fill(own, 10, "3.60");
    run.settle();
    assert_eq!(run.held_at_broker(), Some(0));
    assert_eq!(run.resting(Side::Sell), []);
}

/// The owner takes the position over by a word, or by the cancel of the target or of a rung, and
/// gives it back.
#[test]
fn scenario_89_nothing_is_placed_after_a_takeover() {
    let by_a_word: fn(&mut Harness, OrderId) = |run, entry| run.sets(entry, USER_MANAGED);
    let by_a_cancel = |run: &mut Harness, _| run.cancel(run.newest(Side::Sell), CancelCause::Owner);
    for (takes_over, is_flattened) in [
        (by_a_word, false),
        (by_a_word, true),
        (by_a_cancel, false),
        (by_a_cancel, true),
    ] {
        let mut run = Harness::new(89);
        let entry = covered(&mut run);
        if is_flattened {
            run.flattens(entry);
            until_it_rests(&mut run, entry, "RUNG0", 10, "3.30");
        }
        let known = run.purposes(Side::Sell);
        takes_over(&mut run, entry);
        run.settle();
        run.wait(10 * SECOND);
        let ended = if is_flattened { "DONE" } else { "—" };
        assert_eq!(run.exit(entry), ended);
        assert_eq!(run.resting(Side::Sell), []);
        assert_eq!(run.purposes(Side::Sell), known);
        run.sets(entry, SYSTEM_MANAGED);
        until_it_rests(&mut run, entry, ended, 10, "5.00");
    }
}

/// The owner flattens until nothing is held, also again and after every end of the engine.
fn flattens_until_it_is_flat(run: &mut Harness) {
    let entry = covered(run);
    // An order that never left is proven only when the venue must have it by then.
    for _ in 0..1_500 {
        run.bids("3.50");
        run.flattens(entry);
        run.flattens(entry);
        run.wait(TICK);
        if run.resting(Side::Sell) == one(10, "MKT") {
            run.fill(run.newest(Side::Sell), 10, "3.40");
            run.settle();
            assert_eq!(run.held_at_broker(), Some(0));
            assert_eq!(run.resting(Side::Sell), []);
            return;
        }
    }
    panic!("{} with {:?}", run.exit(entry), run.resting(Side::Sell));
}

/// Wherever the engine ends, a flatten that is sent twice sells what is held and no more.
#[test]
fn scenario_89_a_flatten_gets_out_after_an_end_at_any_record() {
    let mut run = Harness::new(89);
    flattens_until_it_is_flat(&mut run);
    let last = run.records.len() as u64;
    let ends_at_any = |how| {
        for at in 1..=last {
            // Only a failed test shows it.
            println!("{how:?} {at}");
            flattens_until_it_is_flat(&mut Harness::with_crash(89, Some(Crash { at, how })));
        }
    };
    thread::scope(|all| {
        for how in [End::Before, End::Sent, End::After] {
            all.spawn(move || ends_at_any(how));
        }
    });
}
