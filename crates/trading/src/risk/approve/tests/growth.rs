//! How long a judgement takes when the account has a history (03 §1). Only a release build says so:
//! `cargo test --release -p trading --lib -- --ignored --nocapture the_time_of_a_judgement`.

use super::*;
use intellect_core::time::{Clock, SystemClock};

const MILLISECOND: i64 = 1_000_000;

/// With 500 trades of the past it takes less than two milliseconds, and it grows with them and not
/// with their square: four times the trades take less than eight times as long.
#[test]
#[ignore = "a measurement, for a release build"]
fn the_time_of_a_judgement_grows_with_the_history_and_not_with_its_square() {
    let clock = SystemClock::start();
    let mut bench = Bench::new();
    let mut trades = 0;
    let mut took = Vec::new();
    for until in [125, 250, 500] {
        while trades < until {
            bench.hears(PAPER, "1000000", "1000000");
            let sell = bench.buys(with_target(manual("1.00", 1)), Book::Paper);
            bench.waits(Duration::from_secs(1));
            // No report names a fee, which is the longest way.
            bench.fills(sell.unwrap(), 1, "1.10");
            bench.waits(Duration::from_secs(1));
            trades += 1;
        }
        bench.hears(PAPER, "1000000", "1000000");
        let mut times: Vec<_> = (0..101)
            .map(|_| {
                let start = clock.mono_ns();
                let judged = bench.judge(manual("0.01", 1), Book::Paper);
                assert!(judged.approval.is_some());
                clock.mono_ns().0 - start.0
            })
            .collect();
        times.sort();
        println!("{trades} trades: {} microseconds", times[50] / 1_000);
        took.push(times[50]);
    }
    assert!(took[2] < 2 * MILLISECOND, "{took:?}");
    assert!(took[2] < took[0] * 8, "{took:?}");
}
