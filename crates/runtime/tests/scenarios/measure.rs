//! How long it takes from a fill to the hand-over of the sell that protects it, and from a proposal
//! to the hand-over of its order, on a journal in a file (03 §3). It has no limit: the load cases and
//! the stored runs come with M1-63.
//!
//! `cargo test --release -p runtime --features contract-suite --test scenarios measure -- --ignored
//! --nocapture`

use crate::harness::{Buy, Harness, SECOND};
use crate::market::SPY;
use intellect_core::enums::Side;

const ENTRY: Buy = Buy {
    of: SPY,
    qty: 200,
    limit: "1.20",
    target: Some(25),
};
/// Each run starts anew, so that the orders which have ended do not pile up.
const RUNS: u64 = 5;
const TIMES: usize = 200;

/// Until it is built, durable and handed over, for each time.
type Took = Vec<[i64; 3]>;

/// All trades are in one contract. The last of so many enters, and then the last is protected.
fn measured(trades: usize, seed: u64, entered: &mut Took, protected: &mut Took) {
    let mut run = Harness::with_room_for_many(seed);
    // The money of the account is known then.
    run.settle();
    // All but the last hold one contract each.
    for _ in 1..trades {
        let entry = run.buy(&Buy { qty: 1, ..ENTRY });
        run.fill(entry, 1, "1.20");
        run.wait(SECOND);
    }
    entered.extend((0..TIMES).map(|_| run.enters()));
    let last = run.buy(&ENTRY);
    for _ in 0..TIMES {
        protected.push(run.protects(last, "1.20"));
        run.wait(SECOND);
        run.fill(run.newest(Side::Sell), 1, "1.50");
        run.wait(SECOND);
    }
}

fn says(trades: usize, what: &str, took: &Took) {
    for (stage, until) in ["built", "durable", "handed over"].into_iter().enumerate() {
        let mut all: Vec<_> = took.iter().map(|one| one[stage] / 1_000).collect();
        all.sort_unstable();
        let at = |per_mille: usize| all[(all.len() * per_mille).div_ceil(1_000) - 1];
        let [middle, most, longest] = [at(500), at(999), at(1_000)];
        println!(
            "{trades} open, {what}, {until}: middle {middle} µs, p99.9 {most} µs, longest \
             {longest} µs"
        );
    }
}

#[test]
#[ignore = "it measures, and is started by hand on a quiet computer"]
fn the_time_to_the_hand_over_of_a_sell_and_of_an_entry() {
    // Five is the shipped limit of trades that are open at once, and 100 the highest one.
    for trades in [1, 5, 50, 100] {
        let (mut entered, mut protected) = (Took::new(), Took::new());
        for seed in 1..=RUNS {
            measured(trades, seed, &mut entered, &mut protected);
        }
        says(trades, "entered", &entered);
        says(trades, "protected", &protected);
    }
}
