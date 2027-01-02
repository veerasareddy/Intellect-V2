//! One sell covers what is held, and it follows every fill (M1-29).

use crate::harness::{Buy, CALL, Crash, End, Harness, SECOND};
use adapters::sim::{Act, Call, Fault};
use intellect_core::enums::Side;
use intellect_core::id::OrderId;
use intellect_core::trading_types::{CancelCause, OrderEnd, OrderState, RejectClass};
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
    let mut run = Harness::keeping_the_rest(1, None);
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
    flat_with_entry_working(&mut Harness::keeping_the_rest(1, None));
}

/// T-FSM-137 in the core (D-85): `trade.cancel_entry_remainder_on_flat` ships on, so once the
/// target has sold all that was bought, the rest of the entry is cancelled. What fills before the
/// broker confirms the cancel still counts and gets its own sell.
#[test]
fn t_fsm_137_once_the_trade_is_flat_the_rest_of_its_entry_is_cancelled() {
    let mut run = Harness::new(1);
    let entry = run.buy(&ENTRY);
    run.fill(entry, 200, "4.00");
    run.settle();
    run.fault(Call::Cancel, Fault::Delayed(2 * SECOND));
    run.fill(run.newest(Side::Sell), 200, "5.00");
    run.wait(SECOND);
    assert_eq!(run.state(entry), Some(OrderState::CancelPending));
    run.fill(entry, 100, "4.00");
    run.settle();
    assert_eq!(run.state(entry), Some(OrderState::Cancelled));
    assert_eq!(run.resting(Side::Buy), []);
    assert_eq!(run.resting(Side::Sell), at_target(100));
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
            let mut run = Harness::keeping_the_rest(seed, None);
            scenario(&mut run);
            run.file()
        };
        let first = file(1);
        assert!(first == file(1), "the files differ");
        assert!(first != file(2), "the seed changes nothing");
    }
}

/// 200 contracts are held, and a sell for them works.
fn covered(run: &mut Harness) -> (OrderId, OrderId) {
    let entry = run.buy(&ENTRY);
    run.fill(entry, 200, "4.00");
    run.settle();
    assert_eq!(run.resting(Side::Sell), at_target(200));
    (entry, run.newest(Side::Sell))
}

/// The next change arrives late, in whichever way the venue makes it.
fn is_slow(run: &mut Harness) {
    for call in [Call::Cancel, Call::Replace] {
        run.fault(call, Fault::Delayed(2 * SECOND));
    }
}

/// Scenario 8, `CANCEL_REPLACE_FILL_RACE`. The old sell fills in part and then as a whole.
fn cancel_replace_fill_race(run: &mut Harness) {
    let (entry, old) = covered(run);
    is_slow(run);
    run.fill(entry, 300, "4.00");
    run.fill(old, 150, "5.00");
    run.settle();
    assert_eq!(run.resting(Side::Sell), at_target(350));

    let old = run.newest(Side::Sell);
    is_slow(run);
    run.fill(entry, 100, "4.00");
    run.fill(old, 350, "5.00");
    run.settle();
    assert_eq!(run.resting(Side::Sell), at_target(100));
}

#[test]
fn scenario_8_cancel_replace_fill_race() {
    cancel_replace_fill_race(&mut Harness::new(1));
    cancel_replace_fill_race(&mut Harness::replacing_in_place(1));
}

/// Scenario 26, `REPRICE_RACES`: "new ack before old cancel confirm". There is no new sell before
/// that, so nothing can confirm it.
#[test]
fn scenario_26_no_new_sell_exists_before_the_old_one_is_dead() {
    let mut run = Harness::new(1);
    let (entry, old) = covered(&mut run);
    is_slow(&mut run);
    run.fill(entry, 300, "4.00");
    run.wait(SECOND);
    assert_eq!(run.state(old), Some(OrderState::CancelPending));
    assert_eq!(run.newest(Side::Sell), old);
    assert_eq!(run.resting(Side::Sell), at_target(200));
    run.settle();
    assert_eq!(run.state(old), Some(OrderState::Cancelled));
    assert_eq!(run.resting(Side::Sell), at_target(500));
}

/// Scenario 26, "amend rejected". The old sell stays until its cancel is confirmed.
#[test]
fn scenario_26_a_refused_change_is_made_by_cancel_and_place() {
    let mut run = Harness::replacing_in_place(1);
    let (entry, old) = covered(&mut run);
    let (class, code) = (RejectClass::Temporary, "BUSY");
    run.fault(Call::Replace, Fault::Refused { class, code });
    run.fill(entry, 300, "4.00");
    run.settle();
    assert_eq!(run.state(old), Some(OrderState::Cancelled));
    assert_eq!(run.resting(Side::Sell), at_target(500));
}

/// Scenario 26, "disconnect mid-replace": the change is lost on its way, or its answer is.
#[test]
fn scenario_26_the_connection_breaks_in_the_middle_of_a_change() {
    let ways = [
        Fault::NeverArrives,
        Fault::Unanswered,
        Fault::Delayed(2 * SECOND),
    ];
    for begins in [Harness::new, Harness::replacing_in_place] {
        for way in ways {
            let mut run = begins(1);
            let (entry, _) = covered(&mut run);
            for call in [Call::Cancel, Call::Replace] {
                run.fault(call, way);
            }
            run.fill(entry, 300, "4.00");
            run.is_cut_off_for(10 * SECOND, |_| {});
            run.settle();
            assert_eq!(run.resting(Side::Sell), at_target(500), "{way:?}");
        }
    }
}

/// The venue refuses the sell so many times, and takes the next one.
fn refused(times: usize, class: RejectClass) -> Harness {
    let mut run = Harness::new(1);
    let entry = run.buy(&ENTRY);
    for _ in 0..times {
        let code = "REFUSED";
        run.fault(Call::Place, Fault::Refused { class, code });
    }
    run.fill(entry, 200, "4.00");
    run.wait(10 * SECOND);
    run.settle();
    run
}

#[test]
fn t_fsm_047_a_refused_sell_has_three_quick_tries_in_the_running_core() {
    for times in 1..=3 {
        let run = refused(times, RejectClass::Temporary);
        assert_eq!(run.resting(Side::Sell), at_target(200), "{times}");
    }
    for (times, class, state) in [
        (4, RejectClass::Temporary, "SLOW_RETRY"),
        (1, RejectClass::Permanent, "CANNOT_PLACE"),
    ] {
        let run = refused(times, class);
        assert_eq!(run.resting(Side::Sell), []);
        assert_eq!(run.items_with(state).len(), 1);
        assert_eq!(run.items_with("OrderRejected").len(), times);
    }
}

#[test]
fn t_fsm_056_a_sell_that_the_venue_cancels_is_repaired_in_the_running_core() {
    let mut run = Harness::new(1);
    let (_, order) = covered(&mut run);
    let end = OrderEnd::Cancelled;
    run.happens(Act::OrderEnded { order, end });
    // In the same step.
    let [item] = &run.items_with("OrderCancelled")[..] else {
        panic!("one cancel");
    };
    assert!(item.iter().any(|it| it == "OrderCreated"), "{item:?}");
    assert!(item.iter().any(|it| it == "GAP"), "{item:?}");
    run.settle();
    assert_eq!(run.resting(Side::Sell), at_target(200));
}

type Begins = fn(u64, Option<Crash>) -> Harness;

/// Wherever the engine ends, what is held has one sell in the end, and none works beside it.
fn holds_after_an_end_at_any_record(begins: Begins, scenario: fn(&mut Harness)) {
    let mut run = begins(1, None);
    scenario(&mut run);
    let last = run.records.len() as u64;
    let ends_at_any = |how| {
        for at in 1..=last {
            // Only a failed test shows it.
            println!("{how:?} {at}");
            scenario(&mut begins(1, Some(Crash { at, how })));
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
    holds_after_an_end_at_any_record(Harness::keeping_the_rest, buy_partial_fill_protect);
}

#[test]
fn scenario_8_holds_after_an_end_at_any_record() {
    for begins in [Harness::with_crash, Harness::in_place_with_crash] {
        holds_after_an_end_at_any_record(begins, cancel_replace_fill_race);
    }
}

#[test]
fn t_fsm_147_holds_after_an_end_at_any_record() {
    holds_after_an_end_at_any_record(Harness::with_crash, filled_while_the_sell_works);
}
