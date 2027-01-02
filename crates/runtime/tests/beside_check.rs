//! Commits beside the hourly `quick_check` on a file of the size of a year (M0 storage report §6,
//! point 2; 10 §4). It commits the unpaced day of `testdata/perf/m0-load.json` through the journal
//! writer of production, grows the file to the size asked for (`storage::measure::year`), and then
//! commits one record after another while `quick_check` runs on its own connection, as the hourly
//! check does beside the trading core. It has no limit: what it finds goes to the owner.
//!
//! `INTELLECT_MEASURE_FOLDER=<new folder> [INTELLECT_MEASURE_BYTES=<bytes>] cargo test --release
//! -p runtime --features measure --test beside_check -- --ignored --nocapture`
//!
//! Without `INTELLECT_MEASURE_BYTES` the file grows to 7.5 GB, the year that the M0 report worked
//! out. While it grows the folder needs room for the file and for its largest copy in the log, about
//! 12 GB. The database is removed at the end; the results stay in the folder.
#![cfg(test)]
#![forbid(unsafe_code)]
use hdrhistogram::Histogram;
use hdrhistogram::serialization::{Serializer, V2Serializer};
use intellect_core::id::SeededIds;
use intellect_core::time::{Clock, SystemClock};
use runtime::measure::Environment;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use storage::checks;
use storage::journal::CHECKPOINT_THRESHOLD;
use storage::measure::year::grow;
use storage::measure::{RowSizes, StandIn, StandInJournal, stored};
use storage::paths::DataDir;
const LOAD: &str = include_str!("../../../testdata/perf/m0-load.json");
/// The year of the M0 report: 29.9 MB a day, about 250 days.
const YEAR: u64 = 7_500_000_000;
/// Commits with nothing beside them, to compare with.
const ALONE: usize = 2_000;
/// How many checks run, one after another.
const CHECKS: usize = 5;
const MEASURES: [(&str, &str); 4] = [
    (
        "file",
        "The unpaced day of the load file, committed by the journal writer of production with the \
         stand-in tables, then copied with new keys until the file had database_bytes. The writer \
         is started again on it, at the shipped checkpoint threshold.",
    ),
    (
        "alone",
        "One value per commit of one record, one after another with nothing beside them: from the \
         moment before the hand-over until the caller has seen it durable.",
    ),
    (
        "beside_quick_check",
        "The same for every commit that overlaps one of the quick_check runs. Each run has a \
         connection of its own, as storage::checks::hourly in production.",
    ),
    (
        "histograms",
        "Times in nanoseconds of the monotonic system clock. Each .hdr file is one histogram in \
         the V2 encoding of HdrHistogram with 3 significant digits. The figures in result.json \
         are read from the times themselves. The pages of the file can be in memory from its \
         growth: a check on a cold disk takes longer.",
    ),
];
fn figure(load: &Value, name: &str) -> u64 {
    let value = load.pointer(name).and_then(|figure| figure.get("value"));
    value.and_then(Value::as_u64).expect(name)
}
fn sizes(load: &Value) -> RowSizes {
    let size = |table: &str| {
        let name = format!("/stand_in_rows_per_record/{table}/size");
        usize::try_from(figure(load, &name)).unwrap()
    };
    RowSizes {
        orders: size("orders"),
        executions: size("executions"),
        ledger_entries: size("ledger_entries"),
        ledger_lines: size("ledger_lines"),
        lines: u32::try_from(figure(load, "/stand_in_rows_per_record/ledger_lines/count")).unwrap(),
    }
}
/// Commits one record after another, each with its time from the hand-over until it is durable.
struct Caller {
    journal: StandInJournal,
    clock: Arc<dyn Clock>,
    ids: SeededIds,
    next: u64,
    payload: usize,
}
impl Caller {
    fn start(dir: &DataDir, load: &Value, clock: &Arc<dyn Clock>, next: u64) -> Self {
        let journal =
            StandInJournal::start(dir, CHECKPOINT_THRESHOLD, sizes(load), 1, clock.clone());
        Self {
            journal: journal.unwrap(),
            clock: clock.clone(),
            ids: SeededIds::new(next),
            next,
            payload: usize::try_from(figure(load, "/payload/ordinary")).unwrap(),
        }
    }
    /// The moment before the hand-over and the one when it was durable.
    fn commit(&mut self) -> (i64, i64) {
        let record = StandIn::draw(self.next, self.payload, &mut self.ids, &*self.clock).unwrap();
        let handed = self.clock.mono_ns().0;
        let seq = self.journal.append(record).unwrap();
        self.journal.wait_durable(seq).unwrap();
        self.next = seq + 1;
        // What the writer has seen is not kept, so its lists never grow.
        drop(self.journal.take_seen());
        (handed, self.clock.mono_ns().0)
    }
    fn end(self) {
        self.journal.shutdown().unwrap();
    }
}
/// The figures of these times, and the file of their histogram.
fn figures(name: &str, mut times: Vec<u64>, folder: &Path) -> Value {
    times.sort_unstable();
    let mut histogram = Histogram::<u64>::new(3).unwrap();
    times
        .iter()
        .for_each(|time| histogram.record(*time).unwrap());
    let mut bytes = Vec::new();
    V2Serializer::new()
        .serialize(&histogram, &mut bytes)
        .unwrap();
    let file = format!("{name}.hdr");
    fs::write(folder.join(&file), bytes).unwrap();
    let at = |per_mille: usize| times[(times.len() * per_mille).div_ceil(1_000) - 1];
    json!({
        "file": file,
        "count": times.len(),
        "p50": at(500),
        "p99": at(990),
        "p99_9": at(999),
        "max": at(1_000),
    })
}
/// One check, and the times of the commits that overlap it. The last one starts after its end.
fn beside_one_check(caller: &mut Caller, dir: &DataDir) -> (u64, Vec<u64>) {
    let ended = AtomicBool::new(false);
    let clock = caller.clock.clone();
    let (took, commits) = thread::scope(|scope| {
        let check = scope.spawn(|| {
            let started = clock.mono_ns().0;
            checks::hourly(dir).unwrap();
            let done = clock.mono_ns().0;
            ended.store(true, Ordering::SeqCst);
            (started, done)
        });
        let mut commits = Vec::new();
        loop {
            let is_last = ended.load(Ordering::SeqCst);
            commits.push(caller.commit());
            if is_last {
                break;
            }
        }
        (check.join().unwrap(), commits)
    });
    let (started, done) = took;
    let overlaps = commits
        .into_iter()
        .filter(|(handed, durable)| *handed <= done && *durable >= started);
    let times = overlaps
        .map(|(handed, durable)| durable.abs_diff(handed))
        .collect();
    (done.abs_diff(started), times)
}
#[test]
#[ignore = "it measures, and is started by hand on a quiet computer with room on its disk"]
fn commits_beside_the_hourly_quick_check_on_a_file_of_a_year() {
    let folder = env::var_os("INTELLECT_MEASURE_FOLDER");
    let folder = PathBuf::from(folder.expect("INTELLECT_MEASURE_FOLDER names a new folder"));
    let bytes = env::var("INTELLECT_MEASURE_BYTES").map_or(YEAR, |it| it.parse().unwrap());
    fs::create_dir(&folder).unwrap();
    let dir = DataDir::open(Some(&folder.join("database"))).unwrap();
    let load: Value = serde_json::from_str(LOAD).unwrap();
    let clock: Arc<dyn Clock> = Arc::new(SystemClock::start());
    let mut day = Caller::start(&dir, &load, &clock, 1);
    for _ in 0..figure(&load, "/unpaced/commits") {
        day.commit();
    }
    day.end();
    let started = clock.mono_ns().0;
    let database_bytes = grow(&dir, bytes).unwrap();
    let grow_ns = clock.mono_ns().0.abs_diff(started);
    println!(
        "the file has {database_bytes} bytes after {} s",
        grow_ns / 1_000_000_000
    );
    let records = stored(&dir).unwrap().records;
    let mut caller = Caller::start(&dir, &load, &clock, records + 1);
    let alone = (0..ALONE).map(|_| caller.commit());
    let alone: Vec<_> = alone
        .map(|(handed, durable)| durable.abs_diff(handed))
        .collect();
    let (mut checks_ns, mut beside) = (Vec::new(), Vec::new());
    for _ in 0..CHECKS {
        let (took, times) = beside_one_check(&mut caller, &dir);
        println!(
            "quick_check took {} ms beside {} commits",
            took / 1_000_000,
            times.len()
        );
        checks_ns.push(took);
        beside.extend(times);
    }
    caller.end();
    fs::remove_dir_all(dir.path()).unwrap();
    let result = json!({
        "environment": Environment::read(&folder),
        "measures": MEASURES.into_iter().collect::<BTreeMap<_, _>>(),
        "database_bytes": database_bytes,
        "records": records,
        "grow_ns": grow_ns,
        "quick_check_ns": checks_ns,
        "alone": figures("alone", alone, &folder),
        "beside_quick_check": figures("beside_quick_check", beside, &folder),
    });
    let text = serde_json::to_string_pretty(&result).unwrap();
    println!("{text}");
    fs::write(folder.join("result.json"), text).unwrap();
}
