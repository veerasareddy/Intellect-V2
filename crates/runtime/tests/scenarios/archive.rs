//! What an open trade keeps when its strategy is archived (M1-106): scenarios 59 and 70, T-STU-018
//! and T-STU-042. The entries are those of the strategy of the plan, with the Day Shield.
//!
//! The archive reaches the core as the plan that follows it (12 §9.5). What the Studio shows of the
//! strategy, ARCHIVED with its open trades, is not in the core and stands in the tests of the Studio.
use crate::harness::{Buy, CALL, Harness, SECOND};
use crate::line::Answers;
use crate::market::STRATEGY;
use adapters::sim::{Call, Fault};
use intellect_core::definition::DefinitionVersion;
use intellect_core::enums::Side;
use intellect_core::event::{Event, Record};
use intellect_core::id::OrderId;
use intellect_core::signal_types::{Gate, StrategyRef, Verdict};
use intellect_core::trading_types::{CancelCause, OrderState};
use std::time::Duration;

const MINUTE: Duration = Duration::from_secs(60);
const TICK: Duration = Duration::from_millis(100);
/// 200 contracts at 4.00. Their target is 25 % above that, at 5.00, and the hard stop of the Day
/// Shield 60 % below it, at 1.60.
const HELD: Buy = Buy {
    of: CALL,
    qty: 200,
    limit: "4.00",
    target: Some(25),
};

fn one(qty: i64, limit: &str) -> Vec<(i64, String)> {
    vec![(qty, limit.to_owned())]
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

/// The bid falls to the hard stop: the target makes room for the first rung, which sells all, and
/// the trade ends with its final receipt.
fn to_its_receipt(run: &mut Harness, entry: OrderId, qty: i64) {
    run.bids("1.60");
    until_it_rests(run, entry, "RUNG0", qty, "1.50");
    run.fill(run.newest(Side::Sell), qty, "1.50");
    run.settle();
    assert_eq!(run.held_at_broker(), Some(0));
    assert_eq!(run.resting(Side::Sell), []);
    assert_eq!(run.statuses(), ["PROVISIONAL", "FINAL"]);
}

/// Each cancel that was decided, with its order and its cause.
fn cancels(records: &[Record]) -> Vec<(OrderId, CancelCause)> {
    let decided = records.iter().filter_map(|it| match &it.event {
        Event::OrderCancelRequested(it) if !it.is_wish => Some((it.order_id, it.cause)),
        _ => None,
    });
    decided.collect()
}

/// T-STU-018: the archive changes nothing of what the trade does, record for record: neither its
/// protection, nor its target, nor its stop ladder, nor what the ledger books, nor its receipt.
#[test]
fn t_stu_018_an_open_trade_of_200_ends_as_it_would_without_the_archive() {
    let runs = [false, true].map(|is_archived| {
        let mut run = Harness::with_the_day_shield(18);
        let entry = run.buy(&HELD);
        run.fill(entry, 200, "4.00");
        run.settle();
        assert_eq!(run.resting(Side::Sell), one(200, "5.00"));
        if is_archived {
            run.archives();
        }
        to_its_receipt(&mut run, entry, 200);
        run.records
    });
    assert_eq!(runs[0], runs[1]);
}

/// Scenario 59, `STUDIO_ARCHIVE_WITH_OPEN_TRADE`. The entry of 300 has filled 200, and the rest of it
/// is the unfilled entry.
#[test]
fn scenario_59_studio_archive_with_open_trade() {
    let mut run = Harness::with_the_day_shield(59);
    let entry = run.buy(&Buy { qty: 300, ..HELD });
    run.fill(entry, 200, "4.00");
    run.settle();
    assert_eq!(run.resting(Side::Buy), one(100, "4.00"));
    assert_eq!(run.resting(Side::Sell), one(200, "5.00"));
    run.archives();
    // New entries stop at once.
    let refused = run.propose("1.20", "1.20");
    assert_eq!(refused.order_id, None);
    let last = refused.gates.last().unwrap();
    assert_eq!(
        (last.gate, last.verdict),
        (Gate::PlanVersion, Verdict::Fail)
    );
    run.settle();
    assert_eq!(run.state(entry), Some(OrderState::Cancelled));
    let cause = CancelCause::StrategyNotActive;
    assert_eq!(cancels(&run.records), [(entry, cause)]);
    assert_eq!(run.resting(Side::Buy), []);
    assert_eq!(run.resting(Side::Sell), one(200, "5.00"));
    to_its_receipt(&mut run, entry, 200);
    let receipt = run.receipts().pop().unwrap();
    let strategy = StrategyRef {
        id: STRATEGY.parse().unwrap(),
        version: DefinitionVersion::FIRST,
    };
    assert_eq!(receipt.strategy, Some(strategy));
    assert_eq!(receipt.config_version, 1);
    let lots = receipt.figures.lots.iter().map(|lot| lot.qty.get());
    assert_eq!(lots.sum::<i64>(), 200);
}

/// Scenario 70, `STUDIO_LATE_FILL_AFTER_ARCHIVE`, and T-STU-042. Neither cancel of the archive
/// reaches the broker, and no question for an order arrives there until the end.
#[test]
fn scenario_70_studio_late_fill_after_archive() {
    let mut run = Harness::with_the_day_shield(70);
    let late = run.buy(&Buy { qty: 10, ..HELD });
    let lost = run.buy(&Buy {
        qty: 10,
        limit: "3.90",
        ..HELD
    });
    for _ in 0..2 {
        run.fault(Call::Cancel, Fault::NeverArrives);
    }
    run.answers(Answers::NotForAnOrder);
    run.archives();
    let pending = Some(OrderState::CancelPending);
    assert_eq!([run.state(late), run.state(lost)], [pending, pending]);
    // The first one fills while its cancel is pending. It is booked, and protected by the target of
    // its own decision.
    run.fill(late, 10, "4.00");
    run.wait(3 * SECOND);
    assert_eq!(run.state(late), Some(OrderState::Filled));
    assert_eq!(run.resting(Side::Sell), one(10, "5.00"));
    assert!(matches!(run.state(lost), Some(OrderState::Unknown(_))));
    // No time ends what nobody knows, nor the protection of the trade.
    run.wait(10 * MINUTE);
    assert!(matches!(run.state(lost), Some(OrderState::Unknown(_))));
    assert_eq!(run.resting(Side::Sell), one(10, "5.00"));
    // The broker answers. The order works there, so the cancel that the archive wants leaves again.
    run.answers(Answers::All);
    run.settle();
    assert_eq!(run.state(lost), Some(OrderState::Cancelled));
    assert_eq!(run.resting(Side::Buy), []);
    assert_eq!(run.resting(Side::Sell), one(10, "5.00"));
    let cancelled = cancels(&run.records).into_iter().find(|it| it.0 == lost);
    assert_eq!(cancelled, Some((lost, CancelCause::StrategyNotActive)));
}
