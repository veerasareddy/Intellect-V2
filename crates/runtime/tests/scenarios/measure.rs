//! T-PERF-001 and T-PERF-002 (03 §1, §3): how long it takes from a proposal to the hand-over of its
//! order, and from a fill to the hand-over of the sell that protects it, on a journal in a file and
//! the simulated broker. It has no limit: a missed target goes to the owner, and nothing is
//! optimised before that. With the feature `measure` a run also stores what it measured.
//!
//! `INTELLECT_MEASURE_FOLDER=<new folder> cargo test --release -p runtime --features
//! contract-suite,measure --test scenarios measure -- --ignored --nocapture`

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
/// The stages of 03 §3 that each time ends at, in their order.
const STAGES: [&str; 3] = ["built", "durable", "handed over"];

/// Until it is built, durable and handed over, for each time, in nanoseconds.
type Took = Vec<[i64; 3]>;
/// What one way gave under one load.
struct Way {
    trades: usize,
    what: &'static str,
    took: Took,
}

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

/// The times of one stage, the shortest first.
fn sorted(took: &Took, stage: usize) -> Vec<i64> {
    let mut all: Vec<_> = took.iter().map(|one| one[stage]).collect();
    all.sort_unstable();
    all
}

/// The lowest time that covers this many of a thousand.
fn at(times: &[i64], per_mille: usize) -> i64 {
    times[(times.len() * per_mille).div_ceil(1_000) - 1]
}

/// One line for each stage.
fn says(way: &Way) -> Vec<String> {
    let lines = STAGES.into_iter().enumerate().map(|(stage, until)| {
        let all = sorted(&way.took, stage);
        let [middle, most, longest] =
            [500, 999, 1_000].map(|per_mille| at(&all, per_mille) / 1_000);
        format!(
            "{} open, {}, {until}: middle {middle} µs, p99.9 {most} µs, longest {longest} µs",
            way.trades, way.what
        )
    });
    lines.collect()
}

#[test]
#[ignore = "it measures, and is started by hand on a quiet computer"]
fn t_perf_001_002_the_time_to_the_hand_over_of_an_entry_and_of_a_sell() {
    let (mut ways, mut lines) = (Vec::new(), Vec::new());
    // Five is the shipped limit of trades that are open at once, and 100 the highest one.
    for trades in [1, 5, 50, 100] {
        let (mut entered, mut protected) = (Took::new(), Took::new());
        for seed in 1..=RUNS {
            measured(trades, seed, &mut entered, &mut protected);
        }
        for (what, took) in [("entered", entered), ("protected", protected)] {
            let way = Way { trades, what, took };
            // At once: a load takes long.
            let said = says(&way);
            println!("{}", said.join("\n"));
            lines.extend(said);
            ways.push(way);
        }
    }
    #[cfg(feature = "measure")]
    stored::store(&ways, &lines);
}

/// Each run stores its histograms with the commit, the machine and the system (03 §3).
#[cfg(feature = "measure")]
mod stored {
    use super::{STAGES, Way, at, sorted};
    use hdrhistogram::Histogram;
    use hdrhistogram::serialization::{Serializer, V2Serializer};
    use runtime::measure::Environment;
    use serde_json::{Value, json};
    use std::collections::BTreeMap;
    use std::env;
    use std::fs;
    use std::path::{Path, PathBuf};

    const MEASURES: [(&str, &str); 4] = [
        (
            "ways",
            "entered: from the moment in which the trading core has a strategy's proposal until \
             the bytes of its order are handed to the simulated broker (T-PERF-001). protected: \
             from the moment in which the core has the fill until the bytes of the protective \
             sell are handed over (T-PERF-002). Each time also says when the order was built and \
             when its record was durable.",
        ),
        (
            "load",
            "One contract of SPY on the simulated broker, with 1, 5, 50 and 100 trades open in \
             it. For each, 5 runs of 200 entries and of 200 protective sells, one after another, \
             with no quotes beside them. Not the load cases of 03 §1a: their rate comes from \
             recorded live sessions.",
        ),
        (
            "commit",
            "The journal of each run is a file in the temporary folder, whose file system the \
             environment names. It commits with synchronous FULL, on macOS with fullfsync (10 §1).",
        ),
        (
            "histograms",
            "Times in nanoseconds of the monotonic system clock. Each .hdr file is one histogram \
             in the V2 encoding of HdrHistogram with 3 significant digits. The figures in \
             result.json are read from the times themselves.",
        ),
    ];

    /// The figures of one way, stage and load, and the file of its histogram.
    fn run(way: &Way, stage: usize, folder: &Path) -> Value {
        let all = sorted(&way.took, stage);
        let mut histogram = Histogram::<u64>::new(3).unwrap();
        for time in &all {
            histogram.record(u64::try_from(*time).unwrap()).unwrap();
        }
        let until = STAGES[stage];
        let file = format!(
            "{}-{}-{}.hdr",
            way.trades,
            way.what,
            until.replace(' ', "_")
        );
        let mut bytes = Vec::new();
        V2Serializer::new()
            .serialize(&histogram, &mut bytes)
            .unwrap();
        fs::write(folder.join(&file), bytes).unwrap();
        let [p50, p95, p99, p99_9, max] =
            [500, 950, 990, 999, 1_000].map(|per_mille| at(&all, per_mille));
        json!({
            "open_trades": way.trades,
            "way": way.what,
            "until": until,
            "file": file,
            "count": all.len(),
            "p50": p50,
            "p95": p95,
            "p99": p99,
            "p99_9": p99_9,
            "max": max,
        })
    }

    pub fn store(ways: &[Way], lines: &[String]) {
        let folder = env::var_os("INTELLECT_MEASURE_FOLDER");
        let folder = PathBuf::from(folder.expect("INTELLECT_MEASURE_FOLDER names a new folder"));
        fs::create_dir(&folder).unwrap();
        let mut runs = Vec::new();
        for way in ways {
            runs.extend((0..STAGES.len()).map(|stage| run(way, stage, &folder)));
        }
        let result = json!({
            "environment": Environment::read(&env::temp_dir()),
            "measures": MEASURES.into_iter().collect::<BTreeMap<_, _>>(),
            "runs": runs,
        });
        let result = serde_json::to_vec_pretty(&result).unwrap();
        fs::write(folder.join("result.json"), result).unwrap();
        fs::write(folder.join("summary.txt"), lines.join("\n") + "\n").unwrap();
    }
}
