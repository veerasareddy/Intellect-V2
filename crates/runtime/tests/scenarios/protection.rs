//! One sell covers what is held, and it follows every fill (M1-29).

use crate::harness::{Buy, CALL, Crash, End, Harness, SECOND};
use adapters::sim::{Call, Fault};
use intellect_core::enums::Side;
use intellect_core::trading_types::CancelCause;
use std::thread;

/// 1,000 contracts at 4.00. Their target is 25 % above that, at 5.00.
const ENTRY: Buy = Buy {
    of: CALL,
    qty: 1_000,
    limit: "4.00",
    target: Some(25),
};

fn at_target(qty: i64) -> Vec<(i64, String)> {
    vec![(qty, "5.00".to_owned())]
}

/// Scenario 2, `BUY_PARTIAL_FILL_PROTECT`.
fn buy_partial_fill_protect(run: &mut Harness) {
    let entry = run.buy(&ENTRY);
    run.fill(entry, 200, "4.00");
    run.settle();
    assert_eq!(run.resting(Side::Sell), at_target(200));

    run.fill(run.newest(Side::Sell), 200, "5.00");
    run.settle();
    assert_eq!(run.resting(Side::Sell), []);

    run.fill(entry, 300, "4.00");
    run.settle();
    assert_eq!(run.resting(Side::Sell), at_target(300));
    // What is left of the entry works on.
    assert_eq!(run.resting(Side::Buy), [(500, "4.00".to_owned())]);
}

/// Scenario 27, `FLAT_WITH_ENTRY_WORKING`. The posting to a wealth plan comes with its projector.
fn flat_with_entry_working(run: &mut Harness) {
    let entry = run.buy(&ENTRY);
    for qty in [200, 300] {
        run.fill(entry, qty, "4.00");
        run.settle();
        assert_eq!(run.resting(Side::Sell), at_target(qty));
        run.fill(run.newest(Side::Sell), qty, "5.00");
        run.settle();
        assert_eq!(run.held_at_broker(), Some(0));
    }
    run.fault(Call::Cancel, Fault::Delayed(2 * SECOND));
    run.cancel(entry, CancelCause::Owner);
    run.wait(SECOND);
    assert!(run.receipts().is_empty());
    run.settle();
    assert_eq!(run.resting(Side::Buy), []);
    assert_eq!(run.statuses(), ["PROVISIONAL", "FINAL"]);
    let [first, last] = run.receipts()[..] else {
        panic!("{:?}", run.receipts());
    };
    assert_eq!(first.receipt_id, last.receipt_id);
    let qty = last.figures.lots.iter().map(|lot| lot.qty.get());
    assert_eq!(qty.sum::<i64>(), 500);
}

#[test]
fn scenario_2_buy_partial_fill_protect() {
    let mut run = Harness::new(1);
    buy_partial_fill_protect(&mut run);
    // Every fill leads to its protection in the same step: their records are one item.
    let fills = run.items_with("ExecutionConfirmed");
    assert_eq!(fills.len(), 3);
    for item in fills {
        let state = |it: &String| it == "OBLIGATED" || it == "NONE";
        assert!(item.iter().any(state), "{item:?}");
    }
}

/// Scenario 3, `TARGET_HIT`.
#[test]
fn scenario_3_target_hit() {
    let mut run = Harness::new(1);
    let entry = run.buy(&ENTRY);
    run.fill(entry, 1_000, "4.00");
    run.settle();
    assert_eq!(run.resting(Side::Sell), at_target(1_000));

    run.fill(run.newest(Side::Sell), 1_000, "5.00");
    // The broker has not said yet that it holds none.
    assert!(run.receipts().is_empty());
    run.settle();
    assert_eq!(run.held_at_broker(), Some(0));
    assert_eq!(run.statuses(), ["PROVISIONAL", "FINAL"]);
}

#[test]
fn scenario_27_flat_with_entry_working() {
    flat_with_entry_working(&mut Harness::new(1));
}

/// T-FSM-147 and T-FSM-148: the entry goes on filling while the sell of the first part works, so
/// each fill leads to a larger sell in its place. `Harness::watch` sees that none ever works beside
/// it.
fn filled_while_the_sell_works(run: &mut Harness) {
    let entry = run.buy(&ENTRY);
    for (qty, held) in [(200, 200), (300, 500)] {
        run.fill(entry, qty, "4.00");
        run.settle();
        assert_eq!(run.resting(Side::Sell), at_target(held));
    }
    run.fill(run.newest(Side::Sell), 100, "5.00");
    run.settle();
    assert_eq!(run.resting(Side::Sell), at_target(400));
    run.fault(Call::Cancel, Fault::Delayed(2 * SECOND));
    run.fill(entry, 500, "4.00");
    run.settle();
    assert_eq!(run.resting(Side::Sell), at_target(900));
}

#[test]
fn t_fsm_147_a_larger_sell_takes_the_place_of_the_one_that_works() {
    filled_while_the_sell_works(&mut Harness::new(1));
}

#[test]
fn the_same_seed_gives_the_same_journal() {
    for scenario in [buy_partial_fill_protect, flat_with_entry_working] {
        let file = |seed| {
            let mut run = Harness::new(seed);
            scenario(&mut run);
            run.file()
        };
        let first = file(1);
        assert!(first == file(1), "the files differ");
        assert!(first != file(2), "the seed changes nothing");
    }
}

/// Wherever the engine ends, what is held has one sell in the end, and none works beside it.
fn holds_after_an_end_at_any_record(scenario: fn(&mut Harness)) {
    let mut run = Harness::new(1);
    scenario(&mut run);
    let last = run.records.len() as u64;
    let ends_at_any = |how| {
        for at in 1..=last {
            // Only a failed test shows it.
            println!("{how:?} {at}");
            scenario(&mut Harness::with_crash(1, Some(Crash { at, how })));
        }
    };
    thread::scope(|all| {
        for how in [End::Before, End::Sent, End::After] {
            all.spawn(move || ends_at_any(how));
        }
    });
}

#[test]
fn scenario_2_holds_after_an_end_at_any_record() {
    holds_after_an_end_at_any_record(buy_partial_fill_protect);
}

#[test]
fn t_fsm_147_holds_after_an_end_at_any_record() {
    holds_after_an_end_at_any_record(filled_while_the_sell_works);
}
