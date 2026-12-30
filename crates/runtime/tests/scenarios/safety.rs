//! Scenario 17, `STALE_FEED_BLOCKS_ENTRY` (M1-48): the block of a feed in the running core. The
//! market thread calls a feed STALE after 15 s without data (T-FSM-087 in `market/src/quotes`);
//! here it says so, and the core judges by it. Scenario 102 stands in
//! `src/mode_controller/tests/blocks.rs`, beside the ModeController.
use crate::harness::Harness;
use intellect_core::enums::{FeedQuality, Side};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::signal_types::{Gate, Outcome, Verdict};
use intellect_core::trading_types::OrderState;
use std::time::Duration;

/// The feed of SPY is STALE: a signal on SPY ends SUPPRESSED `FEED_STALE` in its strategy, and a
/// proposal that the strategy made while the feed was live ends at the gate of the mode in the core
/// with the same reason. The exit of what is held goes on. A live feed lets entries through again.
#[test]
fn scenario_17_a_stale_feed_blocks_the_entries_on_its_instrument_and_exits_go_on() {
    let mut run = Harness::sized_by_the_stop(5_000, 17);
    run.settle();
    let entry = run.propose("1.20", "1.20").order_id.unwrap();
    run.settle();
    run.fill(entry, 2, "1.20");
    run.settle();
    run.feed_is(FeedQuality::Stale);
    let judged = run.judges().err().unwrap();
    assert_eq!(stale(&judged.outcome).code, ReasonCode::FeedStale);
    let refused = run.propose("1.20", "1.20");
    assert_eq!(refused.order_id, None);
    let last = refused.gates.last().unwrap();
    assert_eq!((last.gate, last.verdict), (Gate::Mode, Verdict::Fail));
    let reason = stale(&refused.outcome);
    assert_eq!(reason.code, ReasonCode::FeedStale);
    let named = reason.evidence.get("instrument");
    assert_eq!(named, Some(&EvidenceValue::Text("SPY".to_owned())));
    run.flattens(entry);
    for _ in 0..100 {
        if run.exit(entry).starts_with("RUNG") && !run.resting(Side::Sell).is_empty() {
            break;
        }
        run.wait(Duration::from_millis(100));
    }
    let sell = run.newest(Side::Sell);
    assert_eq!(
        run.purposes(Side::Sell),
        ["FILL_PROTECTION", "OWNER_FLATTEN"]
    );
    run.fill(sell, 2, "1.10");
    run.settle();
    assert_eq!(run.state(sell), Some(OrderState::Filled));
    assert_eq!(run.held_at_broker(), Some(0));
    run.feed_is(FeedQuality::Live);
    assert!(run.propose("1.20", "1.20").order_id.is_some());
}

fn stale(outcome: &Outcome) -> &Reason {
    match outcome {
        Outcome::Suppressed(reason) | Outcome::NoTrade(reason) => reason,
        Outcome::Approved => panic!("approved"),
    }
}
