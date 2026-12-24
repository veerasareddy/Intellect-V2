//! `intellect-headless measure-commit` (M0-52): how long a commit of the journal takes under the
//! declared day of `testdata/perf/m0-load.json`. It drives the journal writer of production and
//! waits for `durable_seq` as the callers of production do.
//!
//! It exists only with the feature `measure`.

use hdrhistogram::Histogram;
use hdrhistogram::serialization::{Serializer, V2Serializer};
use intellect_core::id::{IdError, PayloadHash, SeededIds};
use intellect_core::time::{Clock, SystemClock};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::panic::resume_unwind;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, ScopedJoinHandle};
use std::time::Duration;
use storage::boot::IntegrityError;
use storage::copy::{CopyError, copy};
use storage::journal::JournalError;
use storage::measure::{
    CHECKS, Checkpoint, RowSizes, Seen, StandIn, StandInJournal, Stored, check, sqlite_version,
    stored,
};
use storage::open::OpenError;
use storage::paths::{DataDir, PathsError};

/// The declared load (M0-51). The code here and in `storage::measure` follows its rules in words.
const LOAD: &str = include_str!("../../../testdata/perf/m0-load.json");

/// Copies made after the day while commits go on: one alone overlaps only a few commits.
const COPIES: usize = 20;

/// No more commits than this are made during one copy, so the lists never grow.
const COMMITS_PER_COPY: u64 = 10_000;

const NS_PER_MS: i64 = 1_000_000;

/// What each figure of a run is. It is stored with the results.
const MEASURES: [(&str, &str); 19] = [
    (
        "histograms",
        "Times in nanoseconds of the monotonic system clock. Each .hdr file is one histogram in \
         the V2 encoding of HdrHistogram with 3 significant digits. The percentiles and the \
         maximum are read from it, so each is rounded up by at most 0.1 %. null: no value.",
    ),
    (
        "commits",
        "The declared day, one value per commit: from the moment before its records are handed to \
         the journal writer until the waiting caller has seen that durable_seq covers them. Of \
         several records in one commit the longest time counts.",
    ),
    (
        "around_checkpoints",
        "The declared day, one value per record, measured as in commits: every record handed over \
         while a checkpoint ran, and every record of the first commit after a checkpoint.",
    ),
    (
        "checkpoint_durations",
        "The declared day, one value per checkpoint: how long the PASSIVE checkpoint ran.",
    ),
    (
        "fills",
        "The declared day, one value per fill: from the moment before its records are handed over \
         until the caller has seen all of them durable, in however many commits they fell.",
    ),
    (
        "commits_during_copy",
        "After the declared day, one value per commit, measured as in commits: every commit that \
         overlaps a consistent copy. The records are those of the unpaced part, from its first \
         on, at most 10,000 for one copy.",
    ),
    (
        "commits_by_records",
        "The declared day: how many commits had this number of records.",
    ),
    (
        "fills_by_commits",
        "The declared day: how many fills had their records in this number of commits. The \
         journal writer has no hand-over of several records, so they are handed over by calls \
         that follow one another at once, and the first can be committed without the others.",
    ),
    (
        "longest_wait_for_a_checkpoint_ns",
        "The declared day: the longest time from the hand-over of a record, or from the start of \
         the checkpoint if that was later, to the end of the checkpoint that the record waited \
         behind.",
    ),
    (
        "largest_delay_ns",
        "The declared day: the longest time that a record of a burst was handed over after the \
         moment the load sets for it.",
    ),
    (
        "database_bytes_before",
        "The pages of the database with its empty tables.",
    ),
    (
        "growth_bytes",
        "The pages that the declared day added to the database, those still in the write-ahead \
         log with them.",
    ),
    ("stored", "What the database held after the declared day."),
    (
        "largest_wal_bytes",
        "The size of the write-ahead file at the end of the declared day. SQLite does not cut the \
         file while the writer runs, so this is its largest size.",
    ),
    (
        "checks_ns",
        "How long quick_check and then integrity_check took on the database of the declared day, \
         each on a new connection. The pages were just written, so the memory of the system can \
         hold them.",
    ),
    (
        "copy",
        "The consistent copy of the database of the declared day, with no commit beside it: its \
         duration until it was on stable storage, its size, and the size of the write-ahead file \
         after it.",
    ),
    (
        "copies_with_commits",
        "The same for each copy that ran while records were committed one after another. These \
         copies follow one another at once. A running copy holds the checkpoint back, so in the \
         write-ahead file the commits of several copies can add up.",
    ),
    (
        "checkpoints",
        "Every checkpoint of the declared day in its order: the last record that was durable when \
         it started, its duration, the frames in the write-ahead log at its end, and how many of \
         them were checkpointed. null: it failed.",
    ),
    (
        "settings",
        "The settings of the connection that commits, read back from SQLite.",
    ),
];

/// The figures of the load file.
struct Load {
    commits: u64,
    ordinary: usize,
    decision: usize,
    decision_every: u64,
    sizes: RowSizes,
    burst_starts: Vec<u64>,
    fills: u32,
    fill_interval_ms: i64,
    records_with_fill: u64,
    delays_ms: Vec<i64>,
    thresholds: Vec<u32>,
}

fn figure<T: DeserializeOwned>(file: &Value, name: &'static str) -> Result<T, MeasureError> {
    let value = file.pointer(name).and_then(|figure| figure.get("value"));
    let value = serde_json::from_value(value.cloned().unwrap_or_default());
    value.map_err(|error| MeasureError::Load(name, error))
}

impl Load {
    fn read(text: &str) -> Result<Self, MeasureError> {
        let file = &serde_json::from_str(text).map_err(|error| MeasureError::Load("/", error))?;
        for (name, driven) in [
            ("/unpaced/records_per_commit", 1),
            ("/unpaced/idle_between_commits", 0),
            ("/stand_in_rows_per_record/orders/count", 1),
            ("/stand_in_rows_per_record/executions/count", 1),
            ("/stand_in_rows_per_record/ledger_entries/count", 1),
        ] {
            if figure::<u64>(file, name)? != driven {
                return Err(MeasureError::NotDriven(name));
            }
        }
        Ok(Self {
            commits: figure(file, "/unpaced/commits")?,
            ordinary: figure(file, "/payload/ordinary")?,
            decision: figure(file, "/payload/decision")?,
            decision_every: figure(file, "/payload/decision_every")?,
            sizes: RowSizes {
                orders: figure(file, "/stand_in_rows_per_record/orders/size")?,
                executions: figure(file, "/stand_in_rows_per_record/executions/size")?,
                ledger_entries: figure(file, "/stand_in_rows_per_record/ledger_entries/size")?,
                ledger_lines: figure(file, "/stand_in_rows_per_record/ledger_lines/size")?,
                lines: figure(file, "/stand_in_rows_per_record/ledger_lines/count")?,
            },
            burst_starts: figure(file, "/bursts/starts_after_unpaced_commits")?,
            fills: figure(file, "/bursts/fills")?,
            fill_interval_ms: figure(file, "/bursts/fill_interval")?,
            records_with_fill: figure(file, "/bursts/records_with_fill")?,
            delays_ms: figure(file, "/bursts/protective_order_record_delays")?,
            thresholds: figure(file, "/checkpoint_thresholds")?,
        })
    }

    /// The most records between two calls of `Caller::take`.
    fn room(&self) -> usize {
        let burst = u64::from(self.fills) * (self.records_with_fill + self.delays_ms.len() as u64);
        let day = self.commits + self.burst_starts.len() as u64 * burst;
        usize::try_from(day.max(COMMITS_PER_COPY)).unwrap_or(usize::MAX)
    }
}

/// One record, with the times of its caller in `mono_ns`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sample {
    seq: u64,
    /// The first `seq` of its hand-over.
    first: u64,
    /// Read before the first call of its hand-over.
    handed: i64,
    /// Read when the caller had seen that `durable_seq` covers the record.
    durable: i64,
    /// How long after its moment it was handed over. 0 when the load sets no moment.
    late: i64,
}

impl Sample {
    fn time(&self) -> u64 {
        self.durable.abs_diff(self.handed)
    }
}

struct Next {
    seq: u64,
    ids: SeededIds,
}

/// Hands over the records of the load and notes their times.
struct Caller<'a> {
    load: &'a Load,
    dir: &'a DataDir,
    journal: &'a StandInJournal,
    clock: &'a dyn Clock,
    /// Locked during one whole hand-over, so its records follow one another.
    next: Mutex<Next>,
    /// It has room for every record from the start.
    samples: Mutex<Vec<Sample>>,
}

impl<'a> Caller<'a> {
    fn new(
        load: &'a Load,
        dir: &'a DataDir,
        journal: &'a StandInJournal,
        clock: &'a dyn Clock,
    ) -> Self {
        let ids = SeededIds::new(1);
        Self {
            load,
            dir,
            journal,
            clock,
            next: Mutex::new(Next { seq: 1, ids }),
            samples: Mutex::new(Vec::with_capacity(load.room())),
        }
    }

    fn now(&self) -> i64 {
        self.clock.mono_ns().0
    }

    fn wait_until(&self, moment: i64) {
        while let Ok(left @ 1..) = u64::try_from(moment - self.now()) {
            thread::sleep(Duration::from_nanos(left));
        }
    }

    /// Hands over `records` records at the moment `due`, or now, and waits until they are durable
    /// and the writer has looked for a due checkpoint. Gives the time at which the last one was
    /// durable.
    fn commit(&self, due: Option<i64>, records: u64, payload: usize) -> Result<i64, MeasureError> {
        if let Some(due) = due {
            self.wait_until(due);
        }
        let (first, handed) = self.hand_over(records, payload)?;
        let mut durable = handed;
        for seq in first..first + records {
            let waited = self.journal.wait_durable(seq);
            durable = self.now();
            waited.map_err(MeasureError::Journal)?;
            locked(&self.samples).push(Sample {
                seq,
                first,
                handed,
                durable,
                late: due.map_or(0, |due| handed - due),
            });
        }
        self.journal.wait_looked(first + records - 1);
        Ok(durable)
    }

    /// Gives the first `seq` and the time before the first call.
    fn hand_over(&self, records: u64, payload: usize) -> Result<(u64, i64), MeasureError> {
        let mut next = locked(&self.next);
        let Next { seq, ids } = &mut *next;
        let first = *seq;
        *seq += records;
        let drawn = (first..*seq).map(|seq| StandIn::draw(seq, payload, ids, self.clock));
        let drawn: Result<Vec<StandIn>, IdError> = drawn.collect();
        let drawn = drawn.map_err(MeasureError::Id)?;
        let handed = self.now();
        for record in drawn {
            self.journal.append(record).map_err(MeasureError::Journal)?;
        }
        Ok((first, handed))
    }

    fn day(&self) -> Result<(), MeasureError> {
        for number in 1..=self.load.commits {
            self.unpaced(number)?;
            if self.load.burst_starts.contains(&number) {
                self.burst()?;
            }
        }
        Ok(())
    }

    fn unpaced(&self, number: u64) -> Result<(), MeasureError> {
        let is_decision = number.is_multiple_of(self.load.decision_every);
        let payload = if is_decision {
            self.load.decision
        } else {
            self.load.ordinary
        };
        self.commit(None, 1, payload).map(drop)
    }

    fn burst(&self) -> Result<(), MeasureError> {
        let interval = self.load.fill_interval_ms * NS_PER_MS;
        let start = self.now();
        thread::scope(|scope| {
            // The threads of all the fills are there from the start.
            let fills = (0..self.load.fills).map(|number| {
                let due = start + i64::from(number) * interval;
                scope.spawn(move || self.fill(due))
            });
            all(fills.collect())
        })
    }

    /// A fill, and the later records of its protective order.
    fn fill(&self, due: i64) -> Result<(), MeasureError> {
        let load = self.load;
        let durable = self.commit(Some(due), load.records_with_fill, load.ordinary)?;
        thread::scope(|scope| {
            let later = load.delays_ms.iter().map(|delay| {
                let due = durable + delay * NS_PER_MS;
                scope.spawn(move || self.commit(Some(due), 1, load.ordinary).map(drop))
            });
            all(later.collect())
        })
    }

    /// Copies the database into a new file beside it, which is removed again.
    fn copy(&self) -> Result<Copied, MeasureError> {
        let file = self.dir.path().join("copy.db");
        let started = self.now();
        copy(self.dir, &file).map_err(MeasureError::Copy)?;
        let ended = self.now();
        let bytes = size(&file)?;
        fs::remove_file(&file).map_err(|error| MeasureError::File(file, error))?;
        Ok(Copied {
            started,
            ended,
            bytes,
        })
    }

    /// The same, while the records of the unpaced part are committed. The last one is handed over
    /// after the end of the copy.
    fn copy_with_commits(&self) -> Result<Copied, MeasureError> {
        let ended = AtomicBool::new(false);
        thread::scope(|scope| {
            let commits = scope.spawn(|| {
                for number in 1..=COMMITS_PER_COPY {
                    let is_last = ended.load(Ordering::SeqCst);
                    self.unpaced(number)?;
                    if is_last {
                        break;
                    }
                }
                Ok(())
            });
            let copied = self.copy();
            ended.store(true, Ordering::SeqCst);
            all(vec![commits])?;
            copied
        })
    }

    /// The records since the last call in the order of their `seq`, and what the writer did.
    fn take(&self) -> (Vec<Sample>, Seen) {
        let mut samples = locked(&self.samples);
        let mut taken = samples.clone();
        // The list keeps its room.
        samples.clear();
        taken.sort_unstable_by_key(|record| record.seq);
        (taken, self.journal.take_seen())
    }

    fn time<E>(&self, work: impl FnOnce() -> Result<(), E>) -> Result<u64, E> {
        let started = self.now();
        work()?;
        Ok(self.now().abs_diff(started))
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Waits for all the threads. The first error counts, and a panic goes on in the caller.
fn all(threads: Vec<ScopedJoinHandle<Result<(), MeasureError>>>) -> Result<(), MeasureError> {
    let ended = threads.into_iter().map(ScopedJoinHandle::join);
    let ended: Vec<_> = ended
        .map(|end| end.unwrap_or_else(|panic| resume_unwind(panic)))
        .collect();
    ended.into_iter().collect()
}

fn size(file: &Path) -> Result<u64, MeasureError> {
    let data = fs::metadata(file).map_err(|error| MeasureError::File(file.to_owned(), error))?;
    Ok(data.len())
}

fn wal_size(dir: &DataDir) -> Result<u64, MeasureError> {
    size(&dir.intellect_db().with_extension("db-wal"))
}

/// A consistent copy, with its times in `mono_ns`.
struct Copied {
    started: i64,
    ended: i64,
    bytes: u64,
}

/// Divides the records, in the order of their `seq`, among the commits. `last` has the last `seq`
/// of each commit.
fn by_commit<'a>(mut records: &'a [Sample], last: &[u64]) -> Vec<&'a [Sample]> {
    let next = |last: &u64| {
        let (commit, later) = records.split_at(records.partition_point(|one| one.seq <= *last));
        records = later;
        commit
    };
    last.iter().map(next).collect()
}

/// The time of a commit, or of a fill, is the longest of its records.
fn longest(records: &[Sample]) -> Option<u64> {
    records.iter().map(Sample::time).max()
}

/// The times by `seq` of the records handed over while a checkpoint ran and of those in the first
/// commit after one, and the longest time that one of them waited for the end of its checkpoint.
fn around(checkpoints: &[Checkpoint], commits: &[&[Sample]]) -> (BTreeMap<u64, u64>, u64) {
    let (mut times, mut longest) = (BTreeMap::new(), 0);
    for checkpoint in checkpoints {
        let (started, ended) = (checkpoint.started, checkpoint.ended);
        let after = |one: &Sample| one.seq > checkpoint.after;
        let next = commits
            .iter()
            .find(|commit| commit.first().is_some_and(after));
        let records = commits.iter().copied().flatten();
        let during = records.filter(|one| (started..=ended).contains(&one.handed));
        for record in next.copied().unwrap_or_default().iter().chain(during) {
            times.insert(record.seq, record.time());
            longest = longest.max(ended - record.handed.max(started));
        }
    }
    (times, longest.unsigned_abs())
}

/// How often each number comes.
fn count(numbers: impl Iterator<Item = usize>) -> BTreeMap<usize, u64> {
    let mut counts = BTreeMap::new();
    for number in numbers {
        *counts.entry(number).or_default() += 1;
    }
    counts
}

/// The time of each hand-over of more than one record, and in how many commits its records fell.
fn fills(records: &[Sample], commits: &[&[Sample]]) -> Vec<(u64, usize)> {
    let hand_overs = records.chunk_by(|a, b| a.first == b.first);
    let fills = hand_overs.filter(|records| records.len() > 1);
    let fill = |records: &[Sample]| {
        let first = records.first()?.first;
        let has_part = |commit: &&&[Sample]| commit.iter().any(|one| one.first == first);
        Some((longest(records)?, commits.iter().filter(has_part).count()))
    };
    fills.filter_map(fill).collect()
}

fn histogram(times: impl IntoIterator<Item = u64>) -> Result<Times, MeasureError> {
    let mut histogram = Histogram::new(3).map_err(encoding)?;
    for time in times {
        histogram.record(time).map_err(encoding)?;
    }
    Ok(Times(histogram))
}

/// A histogram has a file of its own. In `result.json` stands its summary.
struct Times(Histogram<u64>);

impl Serialize for Times {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Summary::of(self).serialize(serializer)
    }
}

#[derive(Debug, PartialEq, Serialize)]
struct Summary {
    count: u64,
    p50: Option<u64>,
    p95: Option<u64>,
    p99: Option<u64>,
    p99_9: Option<u64>,
    max: Option<u64>,
}

impl Summary {
    fn of(Times(histogram): &Times) -> Self {
        let count = histogram.len();
        // The lowest time that covers this many of a thousand. The library asks for a float.
        let at = |permille: u64| {
            let rank = (count * permille).div_ceil(1000);
            let mut covered = 0;
            histogram.iter_recorded().find_map(|step| {
                covered += step.count_since_last_iteration();
                (covered >= rank).then(|| step.value_iterated_to())
            })
        };
        Self {
            count,
            p50: at(500),
            p95: at(950),
            p99: at(990),
            p99_9: at(999),
            max: at(1000),
        }
    }
}

#[derive(Serialize)]
struct CheckpointResult {
    after_seq: u64,
    duration_ns: u64,
    frames: Option<i64>,
    checkpointed: Option<i64>,
}

impl From<&Checkpoint> for CheckpointResult {
    fn from(checkpoint: &Checkpoint) -> Self {
        Self {
            after_seq: checkpoint.after,
            duration_ns: checkpoint.ended.abs_diff(checkpoint.started),
            frames: checkpoint.frames.map(|(frames, _)| frames),
            checkpointed: checkpoint.frames.map(|(_, checkpointed)| checkpointed),
        }
    }
}

#[derive(Serialize)]
struct CopyResult {
    duration_ns: u64,
    bytes: u64,
    wal_bytes: u64,
}

impl CopyResult {
    fn of(copied: &Copied, wal_bytes: u64) -> Self {
        Self {
            duration_ns: copied.ended.abs_diff(copied.started),
            bytes: copied.bytes,
            wal_bytes,
        }
    }
}

/// What the times of the declared day show.
#[derive(Serialize)]
struct Day {
    histograms: BTreeMap<&'static str, Times>,
    commits_by_records: BTreeMap<usize, u64>,
    fills_by_commits: BTreeMap<usize, u64>,
    longest_wait_for_a_checkpoint_ns: u64,
    largest_delay_ns: i64,
    checkpoints: Vec<CheckpointResult>,
}

impl Day {
    fn of(records: &[Sample], seen: &Seen) -> Result<Self, MeasureError> {
        let commits = by_commit(records, &seen.commits);
        let times = commits.iter().filter_map(|commit| longest(commit));
        let (around, longest_wait) = around(&seen.checkpoints, &commits);
        let checkpoints = seen.checkpoints.iter().map(CheckpointResult::from);
        let checkpoints: Vec<_> = checkpoints.collect();
        let durations = checkpoints.iter().map(|one| one.duration_ns);
        let fills = fills(records, &commits);
        let histograms = [
            ("commits", histogram(times)?),
            ("around_checkpoints", histogram(around.into_values())?),
            ("checkpoint_durations", histogram(durations)?),
            ("fills", histogram(fills.iter().map(|(time, _)| *time))?),
        ];
        Ok(Self {
            histograms: histograms.into(),
            commits_by_records: count(commits.iter().map(|commit| commit.len())),
            fills_by_commits: count(fills.iter().map(|(_, commits)| *commits)),
            longest_wait_for_a_checkpoint_ns: longest_wait,
            largest_delay_ns: records.iter().map(|one| one.late).max().unwrap_or(0),
            checkpoints,
        })
    }
}

/// The figures of `MEASURES` for one threshold.
#[derive(Serialize)]
struct Run {
    checkpoint_threshold: u32,
    settings: BTreeMap<&'static str, String>,
    /// Its histograms also have the one of the commits during a copy.
    #[serde(flatten)]
    day: Day,
    database_bytes_before: u64,
    growth_bytes: u64,
    stored: Stored,
    largest_wal_bytes: u64,
    checks_ns: BTreeMap<&'static str, u64>,
    copy: CopyResult,
    copies_with_commits: Vec<CopyResult>,
}

/// One run of the whole day on a new database in `folder`, which is removed at its end.
fn run(
    load: &Load,
    checkpoint_threshold: u32,
    folder: &Path,
    clock: &Arc<dyn Clock>,
) -> Result<Run, MeasureError> {
    let dir = &DataDir::open(Some(&folder.join("database"))).map_err(MeasureError::Paths)?;
    let (sizes, room) = (load.sizes, load.room());
    let journal = StandInJournal::start(dir, checkpoint_threshold, sizes, room, clock.clone());
    let journal = journal.map_err(MeasureError::Journal)?;
    let caller = Caller::new(load, dir, &journal, &**clock);
    let before = stored(dir).map_err(MeasureError::Read)?.database_bytes;
    caller.day()?;

    let (records, seen) = caller.take();
    let largest_wal_bytes = wal_size(dir)?;
    let stored = stored(dir).map_err(MeasureError::Read)?;
    let mut checks_ns = BTreeMap::new();
    for name in CHECKS {
        let time = caller.time(|| check(dir, name));
        checks_ns.insert(name, time.map_err(MeasureError::Check)?);
    }
    let copy = CopyResult::of(&caller.copy()?, wal_size(dir)?);
    let (mut during_copy, mut copies_with_commits) = (vec![], vec![]);
    for _ in 0..COPIES {
        let copied = caller.copy_with_commits()?;
        let (records, seen) = caller.take();
        during_copy.extend(during(&copied, &by_commit(&records, &seen.commits)));
        copies_with_commits.push(CopyResult::of(&copied, wal_size(dir)?));
    }
    journal.shutdown().map_err(MeasureError::Journal)?;
    let settings = journal.settings().iter().cloned().collect();
    // Windows removes no file that is open.
    drop(journal);
    let removed = fs::remove_dir_all(dir.path());
    removed.map_err(|error| MeasureError::File(dir.path().to_owned(), error))?;

    let mut day = Day::of(&records, &seen)?;
    let during_copy = histogram(during_copy)?;
    day.histograms.insert("commits_during_copy", during_copy);
    Ok(Run {
        checkpoint_threshold,
        settings,
        day,
        database_bytes_before: before,
        growth_bytes: stored.database_bytes.abs_diff(before),
        stored,
        largest_wal_bytes,
        checks_ns,
        copy,
        copies_with_commits,
    })
}

/// The times of the commits that overlap the copy.
fn during(copied: &Copied, commits: &[&[Sample]]) -> Vec<u64> {
    let overlaps = |one: &Sample| one.handed <= copied.ended && one.durable >= copied.started;
    let commits = commits.iter().filter(|commit| commit.iter().any(overlaps));
    commits.filter_map(|commit| longest(commit)).collect()
}

/// Where the measurement ran. It holds no name of a user or a host.
#[derive(Debug, Serialize)]
struct Environment {
    /// Of the folder that the program was built in, read when it runs.
    source_commit: String,
    build: &'static str,
    sqlite: &'static str,
    architecture: &'static str,
    model: String,
    processor: String,
    memory: String,
    system: String,
    kernel: String,
    file_system: String,
}

impl Environment {
    fn read(folder: &Path) -> Self {
        let source = env!("CARGO_MANIFEST_DIR");
        let describe = [
            "describe",
            "--always",
            "--abbrev=40",
            "--dirty",
            "--exclude=*",
        ];
        let commit = output("git", &[&["-C", source][..], &describe].concat());
        let machine = match env::consts::OS {
            "macos" => macos(folder),
            "linux" => linux(folder),
            "windows" => windows(folder),
            _ => Default::default(),
        };
        let known = |value: Option<String>| value.unwrap_or_else(|| "unknown".to_owned());
        let [model, processor, memory, system, kernel, file_system] = machine.map(known);
        let is_debug = cfg!(debug_assertions);
        Self {
            source_commit: known(commit),
            build: if is_debug { "debug" } else { "release" },
            sqlite: sqlite_version(),
            architecture: env::consts::ARCH,
            model,
            processor,
            memory,
            system,
            kernel,
            file_system,
        }
    }
}

/// Model, processor, memory, system, kernel and file system. `None` cannot be read.
type Machine = [Option<String>; 6];

/// What a program prints. It is started by itself, never through a shell.
fn output(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    output.status.success().then_some(())?;
    trimmed(&String::from_utf8(output.stdout).ok()?)
}

fn trimmed(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// The value of the first line `<name><separator><value>`.
fn field(text: &str, name: &str, separator: &str) -> Option<String> {
    let mut fields = text.lines().filter_map(|line| line.split_once(separator));
    let (_, value) = fields.find(|(key, _)| key.trim() == name)?;
    trimmed(value.trim().trim_matches('"'))
}

/// The file system of the folder: of the mounts that hold it, that of the longest path.
fn mounted<'a>(mounts: impl Iterator<Item = (String, &'a str)>, folder: &Path) -> Option<String> {
    let holding = mounts.filter(|(point, _)| folder.starts_with(point));
    let (_, kind) = holding.max_by_key(|(point, _)| point.len())?;
    Some(kind.to_owned())
}

/// `<device> on <path> (<file system>, <options>)`
fn macos_mount(line: &str) -> Option<(String, &str)> {
    let (_, mount) = line.split_once(" on ")?;
    let (point, options) = mount.rsplit_once(" (")?;
    Some((point.to_owned(), options.split([',', ')']).next()?))
}

/// `<device> <path> <file system> <options>`, with a space in the path as `\040`
fn linux_mount(line: &str) -> Option<(String, &str)> {
    let mut words = line.split(' ').skip(1);
    Some((words.next()?.replace("\\040", " "), words.next()?))
}

fn macos(folder: &Path) -> Machine {
    let read = |name| output("/usr/sbin/sysctl", &["-n", name]);
    let mounts = output("/sbin/mount", &[]).unwrap_or_default();
    let mounts = mounts.lines().filter_map(macos_mount);
    let folder = folder.canonicalize().ok();
    [
        read("hw.model"),
        read("machdep.cpu.brand_string"),
        read("hw.memsize").map(|bytes| bytes + " bytes"),
        read("kern.osproductversion").map(|version| format!("macOS {version}")),
        read("kern.osrelease"),
        folder.and_then(|folder| mounted(mounts, &folder)),
    ]
}

fn linux(folder: &Path) -> Machine {
    let read = |file| trimmed(&fs::read_to_string(file).ok()?);
    let mounts = read("/proc/mounts").unwrap_or_default();
    let mounts = mounts.lines().filter_map(linux_mount);
    let folder = folder.canonicalize().ok();
    [
        read("/sys/devices/virtual/dmi/id/product_name"),
        read("/proc/cpuinfo").and_then(|text| field(&text, "model name", ":")),
        read("/proc/meminfo").and_then(|text| field(&text, "MemTotal", ":")),
        read("/etc/os-release").and_then(|text| field(&text, "PRETTY_NAME", "=")),
        read("/proc/sys/kernel/osrelease"),
        folder.and_then(|folder| mounted(mounts, &folder)),
    ]
}

/// One question to PowerShell. The registry calls Windows 11 "Windows 10", and the words of `fsutil`
/// change with the language of the system.
fn windows(folder: &Path) -> Machine {
    let drive = folder.ancestors().last().unwrap_or(folder).display();
    let script = format!(
        "[Console]::OutputEncoding = [Text.UTF8Encoding]::new(); \
         $machine = Get-CimInstance Win32_ComputerSystem; \
         $processor = Get-CimInstance Win32_Processor | Select-Object -First 1; \
         $system = Get-CimInstance Win32_OperatingSystem; \
         'model=' + $machine.Model; \
         'processor=' + $processor.Name; \
         'memory=' + $machine.TotalPhysicalMemory + ' bytes'; \
         'system=' + $system.Caption; \
         'kernel=' + $system.Version; \
         'file system=' + [IO.DriveInfo]::new('{drive}').DriveFormat; \
         exit 0"
    );
    let program = "C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe";
    let printed = output(
        program,
        &["-NoProfile", "-NonInteractive", "-Command", &script],
    );
    let printed = printed.unwrap_or_default();
    [
        "model",
        "processor",
        "memory",
        "system",
        "kernel",
        "file system",
    ]
    .map(|name| field(&printed, name, "="))
}

#[derive(Serialize)]
struct Results<'a> {
    load_file: &'static str,
    load_sha256: String,
    environment: &'a Environment,
    measures: BTreeMap<&'static str, &'static str>,
    runs: &'a [Run],
}

/// The short text for a person. Times are in milliseconds, cut after three decimals.
fn summary(environment: &Environment, runs: &[Run]) -> String {
    let ms = |ns: u64| format!("{}.{:03}", ns / 1_000_000, ns / 1_000 % 1_000);
    let e = environment;
    let mut lines = vec![
        "Commit time of the journal (M0-52). result.json says what each figure is.".to_owned(),
        format!(
            "source commit {}, {} build, SQLite {}",
            e.source_commit, e.build, e.sqlite
        ),
        format!(
            "{}, {}, {}, memory {}",
            e.model, e.processor, e.architecture, e.memory
        ),
        format!(
            "{}, kernel {}, file system {}",
            e.system, e.kernel, e.file_system
        ),
    ];
    for run in runs {
        lines.push(format!(
            "\ncheckpoint threshold {}",
            run.checkpoint_threshold
        ));
        let row = |name: &str, columns: [String; 6]| {
            let columns = columns.map(|column| format!("{column:>10}"));
            format!("  {name:<22}{}", columns.concat())
        };
        let names = ["count", "p50", "p95", "p99", "p99.9", "max"];
        lines.push(row("in ms", names.map(str::to_owned)));
        for (name, times) in &run.day.histograms {
            let times = Summary::of(times);
            let time = |ns: Option<u64>| ns.map_or("-".to_owned(), ms);
            let columns = [
                times.count.to_string(),
                time(times.p50),
                time(times.p95),
                time(times.p99),
                time(times.p99_9),
                time(times.max),
            ];
            lines.push(row(name, columns));
        }
        for (records, commits) in &run.day.commits_by_records {
            lines.push(format!("  commits with {records} records: {commits}"));
        }
        for (commits, fills) in &run.day.fills_by_commits {
            lines.push(format!("  fills in {commits} commits: {fills}"));
        }
        let wait = ms(run.day.longest_wait_for_a_checkpoint_ns);
        let (copied, bytes) = (ms(run.copy.duration_ns), run.copy.bytes);
        lines.extend([
            format!("  longest wait for a checkpoint: {wait} ms"),
            format!(
                "  largest write-ahead file: {} bytes",
                run.largest_wal_bytes
            ),
            format!("  growth of the database: {} bytes", run.growth_bytes),
            format!("  consistent copy: {copied} ms, {bytes} bytes"),
        ]);
        for (name, time) in &run.checks_ns {
            lines.push(format!("  {name}: {} ms", ms(*time)));
        }
    }
    lines.join("\n") + "\n"
}

/// Runs the declared day once per declared checkpoint threshold in the new folder `folder` and
/// writes the result files into the folder `results` in it. The databases are removed. Gives the
/// short text of the results.
///
/// After an error the folder is gone. After a kill it has no `results`.
pub fn measure(folder: &Path) -> Result<String, MeasureError> {
    let clock: Arc<dyn Clock> = Arc::new(SystemClock::start());
    measure_load(LOAD, folder, &clock)
}

fn measure_load(text: &str, folder: &Path, clock: &Arc<dyn Clock>) -> Result<String, MeasureError> {
    let load = Load::read(text)?;
    fs::create_dir(folder).map_err(|error| MeasureError::File(folder.to_owned(), error))?;
    let made = Made(folder);
    let environment = Environment::read(folder);
    let runs = load.thresholds.iter();
    let runs = runs.map(|threshold| run(&load, *threshold, folder, clock));
    let runs: Vec<Run> = runs.collect::<Result<_, _>>()?;
    let summary = write_results(folder, text, &environment, &runs)?;
    // Only a folder without results is removed.
    std::mem::forget(made);
    Ok(summary)
}

/// The folder that this run has created. Dropping it removes the folder.
struct Made<'a>(&'a Path);

impl Drop for Made<'_> {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0);
    }
}

/// The folder of the files gets its name `results` only when all of them are in it.
fn write_results(
    folder: &Path,
    load: &str,
    environment: &Environment,
    runs: &[Run],
) -> Result<String, MeasureError> {
    let results = serde_json::to_vec(&Results {
        load_file: "load.json",
        load_sha256: sha256(load),
        environment,
        measures: MEASURES.into_iter().collect(),
        runs,
    });
    let summary = summary(environment, runs);
    let mut files = vec![
        ("load.json".to_owned(), load.as_bytes().to_vec()),
        ("result.json".to_owned(), results.map_err(encoding)?),
        ("summary.txt".to_owned(), summary.clone().into_bytes()),
    ];
    for run in runs {
        for (name, Times(histogram)) in &run.day.histograms {
            let mut bytes = Vec::new();
            let written = V2Serializer::new().serialize(histogram, &mut bytes);
            written.map_err(encoding)?;
            files.push((format!("{}-{name}.hdr", run.checkpoint_threshold), bytes));
        }
    }
    let file = |path: &Path, done: io::Result<()>| {
        done.map_err(|error| MeasureError::File(path.to_owned(), error))
    };
    let partial = folder.join("results.partial");
    file(&partial, fs::create_dir(&partial))?;
    for (name, bytes) in files {
        let path = partial.join(name);
        file(&path, fs::write(&path, bytes))?;
    }
    let complete = folder.join("results");
    file(&complete, fs::rename(&partial, &complete))?;
    Ok(summary)
}

fn sha256(text: &str) -> String {
    let hash = PayloadHash::of(text.as_bytes());
    let digits = hash.as_bytes().iter().map(|byte| format!("{byte:02x}"));
    digits.collect()
}

fn encoding(error: impl Error + Send + Sync + 'static) -> MeasureError {
    MeasureError::Encoding(Box::new(error))
}

/// Why there are no results.
#[derive(Debug)]
pub enum MeasureError {
    /// This figure of the load file cannot be read, or with `/` the whole file.
    Load(&'static str, serde_json::Error),
    /// The load file asks here for something that this program does not do.
    NotDriven(&'static str),
    File(PathBuf, io::Error),
    Paths(PathsError),
    Journal(JournalError),
    Id(IdError),
    Read(OpenError),
    Check(IntegrityError),
    Copy(CopyError),
    /// A histogram or the results cannot be brought into their form.
    Encoding(Box<dyn Error + Send + Sync>),
}

impl fmt::Display for MeasureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Load(name, error) => write!(f, "cannot read {name} of the load file: {error}"),
            Self::NotDriven(name) => {
                write!(
                    f,
                    "the program cannot do what {name} of the load file asks for"
                )
            }
            Self::File(path, error) => write!(f, "\"{}\": {error}", path.display()),
            Self::Paths(error) => error.fmt(f),
            Self::Journal(error) => error.fmt(f),
            Self::Id(error) => error.fmt(f),
            Self::Read(error) => error.fmt(f),
            Self::Check(error) => error.fmt(f),
            Self::Copy(error) => error.fmt(f),
            Self::Encoding(error) => write!(f, "cannot encode the results: {error}"),
        }
    }
}

impl Error for MeasureError {}

#[cfg(test)]
mod tests {
    use super::*;
    use hdrhistogram::serialization::Deserializer;
    use intellect_core::time::{MonoNs, TsNs};
    use serde_json::json;
    use std::collections::BTreeSet;
    use std::sync::atomic::AtomicI64;

    /// A name for a new folder under the system's temporary folder. What is there is removed at
    /// the end of the test.
    struct Temp(PathBuf);

    impl Temp {
        fn new(test: &str) -> Self {
            let name = format!("intellect-measure-{}-{test}", std::process::id());
            Self(env::temp_dir().join(name))
        }

        fn data(&self) -> DataDir {
            fs::create_dir(&self.0).unwrap();
            self.again()
        }

        fn again(&self) -> DataDir {
            DataDir::open(Some(&self.0)).unwrap()
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn system_clock() -> Arc<dyn Clock> {
        Arc::new(SystemClock::start())
    }

    /// The declared file with these values instead of its own.
    fn load_with(values: &[(&str, Value)]) -> String {
        let mut file: Value = serde_json::from_str(LOAD).unwrap();
        for (figure, value) in values {
            *file.pointer_mut(&format!("{figure}/value")).unwrap() = value.clone();
        }
        file.to_string()
    }

    /// A day of 41 commits and two bursts of 3 fills: 77 records, 5 of them decisions.
    fn small_load() -> String {
        load_with(&[
            ("/unpaced/commits", json!(41)),
            ("/payload/decision_every", json!(7)),
            ("/bursts/starts_after_unpaced_commits", json!([10, 30])),
            ("/bursts/fills", json!(3)),
            ("/bursts/fill_interval", json!(2)),
            ("/bursts/protective_order_record_delays", json!([0, 1])),
            ("/checkpoint_thresholds", json!([0, 100, 1_000_000])),
        ])
    }

    fn start(dir: &DataDir, threshold: u32, load: &Load, clock: &Arc<dyn Clock>) -> StandInJournal {
        StandInJournal::start(dir, threshold, load.sizes, load.room(), clock.clone()).unwrap()
    }

    #[test]
    fn the_load_is_the_declared_file_with_every_figure() {
        // Its rules in words are code: another file needs another program.
        let declared = "e9cc43ae68d038757dbc599bf807f7df3b335681ae27ac813361e831729df451";
        assert_eq!(sha256(LOAD), declared);
        let load = Load::read(LOAD).unwrap();
        assert_eq!(
            (load.commits, load.ordinary, load.decision),
            (10_000, 560, 10_700)
        );
        assert_eq!(load.decision_every, 18);
        let sizes = load.sizes;
        assert_eq!((sizes.orders, sizes.executions), (247, 195));
        assert_eq!(
            (sizes.ledger_entries, sizes.ledger_lines, sizes.lines),
            (195, 88, 3)
        );
        assert_eq!(load.burst_starts, [3_000, 7_000]);
        assert_eq!((load.fills, load.fill_interval_ms), (50, 200));
        assert_eq!((load.records_with_fill, load.delays_ms), (4, vec![0, 10]));
        assert_eq!(load.thresholds, [250, 1_000, 4_000]);
    }

    #[test]
    fn the_lists_have_room_for_the_day_and_for_the_commits_of_a_copy() {
        assert_eq!(Load::read(LOAD).unwrap().room(), 10_600);
        assert_eq!(Load::read(&small_load()).unwrap().room(), 10_000);
    }

    #[test]
    fn a_load_that_cannot_be_read_or_driven_is_an_error_that_names_its_place() {
        let error = |text: &str| Load::read(text).err().unwrap().to_string();
        let start = "cannot read / of the load file: ";
        assert!(error("{").starts_with(start), "{}", error("{"));
        let missing = error(&load_with(&[("/bursts/fills", Value::Null)]));
        let start = "cannot read /bursts/fills of the load file: ";
        assert!(missing.starts_with(start), "{missing}");
        for (name, value) in [
            ("/unpaced/records_per_commit", 2),
            ("/unpaced/idle_between_commits", 1),
            ("/stand_in_rows_per_record/orders/count", 2),
            ("/stand_in_rows_per_record/executions/count", 0),
            ("/stand_in_rows_per_record/ledger_entries/count", 2),
        ] {
            let message = format!("the program cannot do what {name} of the load file asks for");
            assert_eq!(error(&load_with(&[(name, json!(value))])), message);
        }
    }

    #[test]
    fn the_day_hands_over_the_declared_records_in_their_order_and_at_their_moments() {
        let (temp, clock) = (Temp::new("day"), system_clock());
        let (dir, load) = (temp.data(), Load::read(&small_load()).unwrap());
        // With the threshold 0 a checkpoint is due after every commit.
        let journal = start(&dir, 0, &load, &clock);
        let caller = Caller::new(&load, &dir, &journal, &*clock);
        caller.day().unwrap();
        let (records, seen) = caller.take();
        let expected = Stored {
            database_bytes: stored(&dir).unwrap().database_bytes,
            records: 77,
            payload_bytes: 72 * 560 + 5 * 10_700,
            orders: 77,
            executions: 77,
            ledger_entries: 77,
            ledger_lines: 3 * 77,
        };
        assert_eq!(stored(&dir).unwrap(), expected);

        let seqs: Vec<u64> = records.iter().map(|one| one.seq).collect();
        assert_eq!(seqs, (1..=77).collect::<Vec<_>>());
        assert!(
            records
                .iter()
                .all(|one| one.handed < one.durable && one.late >= 0)
        );
        // Records 11 to 28 and 49 to 66 are the bursts.
        let (one, two) = (records.split_at(10), records.split_at(48));
        for (before, rest) in [one, two] {
            let (burst, after) = rest.split_at(18);
            let durable = before.last().unwrap().durable;
            assert!(burst.iter().all(|one| one.handed >= durable));
            assert!(burst.iter().all(|one| after[0].handed >= one.durable));

            let due = |one: &Sample| one.handed - one.late;
            let hand_overs: Vec<&[Sample]> = burst.chunk_by(|a, b| a.first == b.first).collect();
            let (fills, later): (Vec<&[Sample]>, Vec<&[Sample]>) =
                hand_overs.into_iter().partition(|one| one.len() > 1);
            assert!(fills.iter().all(|fill| fill.len() == 4));
            // On a busy machine a fill can overtake the one before.
            let moments: BTreeSet<i64> = fills.iter().map(|fill| due(&fill[0])).collect();
            let start = *moments.first().unwrap();
            assert!(start >= durable);
            let expected = [0, 2, 4].map(|ms| start + ms * NS_PER_MS);
            assert_eq!(moments, expected.into());
            let moments: BTreeSet<i64> = later.iter().map(|one| due(&one[0])).collect();
            let durable = fills.iter().map(|fill| fill[3].durable);
            let expected = durable.flat_map(|durable| [durable, durable + NS_PER_MS]);
            assert_eq!(moments, expected.collect());
        }
        // One after another, and behind the checkpoint that was due.
        let unpaced = |seq: u64| !(11..=28).contains(&seq) && !(49..=66).contains(&seq);
        for pair in records.windows(2).filter(|pair| unpaced(pair[1].seq)) {
            assert_eq!((pair[1].first, pair[1].late), (pair[1].seq, 0));
            let after = |one: &&Checkpoint| one.after == pair[0].seq;
            let checkpoint = seen.checkpoints.iter().find(after).unwrap();
            assert!(pair[1].handed >= pair[0].durable.max(checkpoint.started));
        }
        // Nothing is given twice.
        assert_eq!(caller.take().0, []);
    }

    /// Its monotonic time is the number of records that are committed. It counts its readings.
    struct Committed(DataDir, AtomicI64);

    impl Clock for Committed {
        fn ts_ns(&self) -> TsNs {
            TsNs(0)
        }
        fn mono_ns(&self) -> MonoNs {
            self.1.fetch_add(1, Ordering::SeqCst);
            MonoNs(stored(&self.0).unwrap().records.try_into().unwrap())
        }
    }

    #[test]
    fn a_time_starts_before_the_hand_over_and_ends_when_the_record_is_durable() {
        let temp = Temp::new("time");
        let (dir, load) = (temp.data(), Load::read(&small_load()).unwrap());
        let clock = Arc::new(Committed(temp.again(), AtomicI64::new(0)));
        let shared: Arc<dyn Clock> = clock.clone();
        let journal = start(&dir, 1_000_000, &load, &shared);
        let caller = Caller::new(&load, &dir, &journal, &*shared);
        for committed in 1..=5 {
            assert_eq!(caller.commit(None, 1, 560).unwrap(), committed);
            let (records, _) = caller.take();
            assert_eq!(
                (records[0].handed, records[0].durable),
                (committed - 1, committed)
            );
        }
        journal.shutdown().unwrap();
        // One reading for the record itself, and one before the call that is refused.
        let before = clock.1.load(Ordering::SeqCst);
        assert!(caller.commit(None, 1, 560).is_err());
        assert_eq!(clock.1.load(Ordering::SeqCst), before + 2);
    }

    #[test]
    fn the_ids_come_from_one_source_with_the_seed_1() {
        let temp = Temp::new("seed");
        let (dir, load) = (temp.data(), Load::read(&small_load()).unwrap());
        // Its time of day stands still, so only the seed decides the ids.
        let clock: Arc<dyn Clock> = Arc::new(Committed(temp.again(), AtomicI64::new(0)));
        let journal = start(&dir, 1_000_000, &load, &clock);
        let caller = Caller::new(&load, &dir, &journal, &*clock);
        caller.commit(None, 1, 560).unwrap();
        caller.commit(None, 1, 560).unwrap();
        // No id is stored twice, so those of the second record must be there already.
        let mut ids = SeededIds::new(1);
        let mut draw = |seq| StandIn::draw(seq, 560, &mut ids, &*clock).unwrap();
        drop(draw(1));
        journal.append(draw(3)).unwrap();
        let error = journal.wait_durable(3).unwrap_err().to_string();
        assert!(error.contains("event_id"), "{error}");
    }

    /// The clock of the writer. Before each reading a moment passes, in which a caller that does
    /// not wait goes on.
    struct Slow(Arc<dyn Clock>);

    impl Clock for Slow {
        fn ts_ns(&self) -> TsNs {
            self.0.ts_ns()
        }
        fn mono_ns(&self) -> MonoNs {
            thread::sleep(Duration::from_millis(50));
            self.0.mono_ns()
        }
    }

    #[test]
    fn a_hand_over_ends_after_the_look_that_follows_its_last_record() {
        let (temp, clock) = (Temp::new("look"), system_clock());
        let (dir, load) = (temp.data(), Load::read(&small_load()).unwrap());
        let slow: Arc<dyn Clock> = Arc::new(Slow(clock.clone()));
        let journal = start(&dir, 0, &load, &slow);
        let caller = Caller::new(&load, &dir, &journal, &*clock);
        // More than the channel of the writer holds, so they never fall in one commit.
        caller.commit(None, 1_100, 1).unwrap();
        let ended = clock.mono_ns().0;
        let seen = caller.take().1;
        assert!(seen.commits.len() > 1);
        let last = seen.checkpoints.last().unwrap();
        assert_eq!(last.after, 1_100);
        assert!(last.started <= ended);
    }

    #[test]
    fn a_copy_runs_beside_commits_and_its_file_is_removed() {
        let (temp, clock) = (Temp::new("copy"), system_clock());
        let (dir, load) = (temp.data(), Load::read(&small_load()).unwrap());
        let journal = start(&dir, 0, &load, &clock);
        let caller = Caller::new(&load, &dir, &journal, &*clock);
        let before = entries(dir.path());
        let copied = caller.copy_with_commits().unwrap();
        assert!(copied.started < copied.ended);
        assert_eq!(copied.bytes % 4096, 0);
        assert!(copied.bytes > 0);
        let (records, seen) = caller.take();
        assert_eq!(seen.commits.len(), records.len());
        // The commits go on until the copy is there, and no longer.
        assert!(records.last().unwrap().handed >= copied.ended);
        assert!((records.len() as u64) < COMMITS_PER_COPY);
        assert_eq!(entries(dir.path()), before);

        // Not the error of the commits: the copy failed first.
        fs::write(dir.path().join("copy.db"), "in the way").unwrap();
        let failed = caller.copy_with_commits();
        assert!(matches!(failed, Err(MeasureError::Copy(_))));
        journal.shutdown().unwrap();
        fs::remove_file(dir.path().join("copy.db")).unwrap();
        let failed = caller.copy_with_commits();
        assert!(matches!(failed, Err(MeasureError::Journal(_))));
        assert!(matches!(caller.burst(), Err(MeasureError::Journal(_))));
        assert!(matches!(caller.day(), Err(MeasureError::Journal(_))));
    }

    /// Record `seq` of the hand-over `first`.
    fn sample(seq: u64, first: u64, handed: i64, durable: i64) -> Sample {
        Sample {
            seq,
            first,
            handed,
            durable,
            late: 0,
        }
    }

    /// Records 5 to 11 in four commits. Records 6 to 9 are one fill, in two commits.
    const RECORDS: [(u64, u64, i64, i64); 7] = [
        (5, 5, 100, 110),
        (6, 6, 120, 135),
        (7, 6, 120, 170),
        (8, 6, 120, 171),
        (9, 6, 120, 172),
        (10, 10, 160, 180),
        (11, 11, 300, 340),
    ];
    const COMMITS: [u64; 4] = [5, 6, 10, 11];

    fn records() -> Vec<Sample> {
        let sample = |(seq, first, handed, durable)| sample(seq, first, handed, durable);
        RECORDS.into_iter().map(sample).collect()
    }

    fn checkpoint(after: u64, started: i64, ended: i64) -> Checkpoint {
        Checkpoint {
            after,
            started,
            ended,
            frames: Some((3, 2)),
        }
    }

    #[test]
    fn records_belong_to_their_commit_and_the_longest_wait_is_its_time() {
        let records = records();
        let commits = by_commit(&records, &COMMITS);
        let seqs = |commit: &&[Sample]| commit.iter().map(|one| one.seq).collect::<Vec<_>>();
        let seqs: Vec<_> = commits.iter().map(seqs).collect();
        assert_eq!(seqs, [vec![5], vec![6], vec![7, 8, 9, 10], vec![11]]);
        let times: Vec<_> = commits.iter().map(|commit| longest(commit)).collect();
        assert_eq!(times, [Some(10), Some(15), Some(52), Some(40)]);
        let by_records = count(commits.iter().map(|commit| commit.len()));
        assert_eq!(by_records, BTreeMap::from([(1, 3), (4, 1)]));
        assert_eq!(fills(&records, &commits), [(52, 2)]);
    }

    #[test]
    fn the_records_around_a_checkpoint_are_those_handed_over_in_it_and_the_next_commit() {
        let records = records();
        let commits = by_commit(&records, &COMMITS);
        let around = |checkpoints: &[Checkpoint]| {
            let (times, wait) = around(checkpoints, &commits);
            (times.into_iter().collect::<Vec<_>>(), wait)
        };
        assert_eq!(around(&[]), (vec![], 0));
        // Record 11 came long after its end, so it waited for nothing.
        assert_eq!(around(&[checkpoint(10, 185, 200)]), (vec![(11, 40)], 0));
        // Records 7 to 9 were handed over before its start and waited from there on.
        let next = vec![(7, 50), (8, 51), (9, 52), (10, 20)];
        assert_eq!(around(&[checkpoint(6, 140, 150)]), (next.clone(), 10));
        // Record 10 came in it, and less of it was left.
        assert_eq!(
            around(&[checkpoint(9, 155, 165)]),
            (vec![(10, 20), (11, 40)], 5)
        );
        // Both ends of the time count, and no record counts twice.
        for (started, ended) in [(160, 163), (150, 160)] {
            let twice = [checkpoint(6, started, ended), checkpoint(6, started, ended)];
            assert_eq!(around(&twice).0, next);
            assert_eq!(around(&[checkpoint(11, started, ended)]).0, [(10, 20)]);
        }
        for (started, ended) in [(161, 163), (150, 159)] {
            assert_eq!(around(&[checkpoint(11, started, ended)]).0, []);
        }
    }

    #[test]
    fn the_commits_during_a_copy_are_those_that_overlap_it() {
        let records = records();
        let commits = by_commit(&records, &COMMITS);
        let during = |started, ended| {
            let bytes = 0;
            during(
                &Copied {
                    started,
                    ended,
                    bytes,
                },
                &commits,
            )
        };
        assert_eq!(during(111, 119), [0; 0]);
        assert_eq!(during(110, 119), [10]);
        assert_eq!(during(111, 120), [15, 52]);
        assert_eq!(during(136, 299), [52]);
        assert_eq!(during(0, 1_000), [10, 15, 52, 40]);
    }

    fn summary_of(times: impl IntoIterator<Item = u64>) -> [Option<u64>; 5] {
        let summary = Summary::of(&histogram(times).unwrap());
        let Summary {
            p50,
            p95,
            p99,
            p99_9,
            max,
            ..
        } = summary;
        [p50, p95, p99, p99_9, max]
    }

    #[test]
    fn a_percentile_is_the_lowest_time_that_covers_its_share() {
        assert_eq!(summary_of([]), [None; 5]);
        assert_eq!(summary_of([7]), [Some(7); 5]);
        assert_eq!(summary_of([9, 0]), [0, 9, 9, 9, 9].map(Some));
        assert_eq!(summary_of([30, 10, 20]), [20, 30, 30, 30, 30].map(Some));
        assert_eq!(summary_of(1..=1_000), [500, 950, 990, 999, 1_000].map(Some));
        assert_eq!(
            summary_of(1..=1_001),
            [501, 951, 991, 1_000, 1_001].map(Some)
        );
        assert_eq!(Summary::of(&histogram(1..=1_001).unwrap()).count, 1_001);
    }

    #[test]
    fn the_percentiles_of_long_times_are_those_of_the_library() {
        let times = (1..=5_000_u64).map(|n| n * n * 1_009);
        let histogram = histogram(times.clone()).unwrap();
        let quantiles = [0.5, 0.95, 0.99, 0.999, 1.0];
        let library = quantiles.map(|quantile| Some(histogram.0.value_at_quantile(quantile)));
        assert_eq!(summary_of(times.clone()), library);
        let (longest, max) = (times.max().unwrap(), histogram.0.max());
        assert!((longest..=longest + longest / 1_000).contains(&max));
    }

    /// The records above, record 10 of them 4 ns after its moment, and two checkpoints. The second
    /// one failed.
    fn day() -> Day {
        let mut records = records();
        records[5].late = 4;
        let failed = Checkpoint {
            frames: None,
            ..checkpoint(10, 185, 200)
        };
        let seen = Seen {
            commits: COMMITS.to_vec(),
            checkpoints: vec![checkpoint(6, 140, 150), failed],
        };
        Day::of(&records, &seen).unwrap()
    }

    #[test]
    fn every_figure_of_the_day_comes_from_its_own_times() {
        let times = |count: u64, p50: u64, rest: u64| {
            let (p95, p99, p99_9, max) = (rest, rest, rest, rest);
            json!({"count": count, "p50": p50, "p95": p95, "p99": p99, "p99_9": p99_9, "max": max})
        };
        let expected = json!({
            "histograms": {
                "commits": times(4, 15, 52),
                "around_checkpoints": times(5, 50, 52),
                "checkpoint_durations": times(2, 10, 15),
                "fills": times(1, 52, 52),
            },
            "commits_by_records": {"1": 3, "4": 1},
            "fills_by_commits": {"2": 1},
            "longest_wait_for_a_checkpoint_ns": 10,
            "largest_delay_ns": 4,
            "checkpoints": [
                {"after_seq": 6, "duration_ns": 10, "frames": 3, "checkpointed": 2},
                {"after_seq": 10, "duration_ns": 15, "frames": null, "checkpointed": null},
            ],
        });
        assert_eq!(serde_json::to_value(day()).unwrap(), expected);
    }

    #[test]
    fn the_short_text_has_each_number_at_its_name() {
        let text = |text: &str| text.to_owned();
        let environment = Environment {
            source_commit: text("abc"),
            build: "release",
            sqlite: "3.1",
            architecture: "arch",
            model: text("model"),
            processor: text("processor"),
            memory: text("7 bytes"),
            system: text("system"),
            kernel: text("4.5"),
            file_system: text("fs"),
        };
        let mut day = day();
        day.longest_wait_for_a_checkpoint_ns = 12_345_678;
        let commits = histogram((1..=1_000).map(|n| n * 1_000)).unwrap();
        let fills = histogram([]).unwrap();
        day.histograms = [("commits", commits), ("fills", fills)].into();
        let run = Run {
            checkpoint_threshold: 250,
            settings: BTreeMap::new(),
            day,
            database_bytes_before: 1,
            growth_bytes: 2,
            stored: Stored {
                database_bytes: 3,
                records: 4,
                payload_bytes: 5,
                orders: 6,
                executions: 7,
                ledger_entries: 8,
                ledger_lines: 9,
            },
            largest_wal_bytes: 10,
            checks_ns: [("integrity_check", 12_000), ("quick_check", 13_000)].into(),
            copy: CopyResult {
                duration_ns: 14_000,
                bytes: 15,
                wal_bytes: 16,
            },
            copies_with_commits: vec![],
        };
        let expected = "\
Commit time of the journal (M0-52). result.json says what each figure is.
source commit abc, release build, SQLite 3.1
model, processor, arch, memory 7 bytes
system, kernel 4.5, file system fs

checkpoint threshold 250
  in ms                      count       p50       p95       p99     p99.9       max
  commits                     1000     0.500     0.950     0.990     0.999     1.000
  fills                          0         -         -         -         -         -
  commits with 1 records: 3
  commits with 4 records: 1
  fills in 2 commits: 1
  longest wait for a checkpoint: 12.345 ms
  largest write-ahead file: 10 bytes
  growth of the database: 2 bytes
  consistent copy: 0.014 ms, 15 bytes
  integrity_check: 0.012 ms
  quick_check: 0.013 ms
";
        assert_eq!(summary(&environment, &[run]), expected);
    }

    fn entries(folder: &Path) -> Vec<String> {
        let entries = fs::read_dir(folder).unwrap();
        let name = |entry: io::Result<fs::DirEntry>| entry.unwrap().file_name();
        let names = entries.map(|entry| name(entry).into_string().unwrap());
        names.collect::<BTreeSet<_>>().into_iter().collect()
    }

    #[test]
    fn a_run_writes_its_result_files_and_leaves_nothing_else() {
        let temp = Temp::new("run");
        let load = small_load();
        let text = measure_load(&load, &temp.0, &system_clock()).unwrap();
        assert_eq!(entries(&temp.0), ["results"]);

        let results = temp.0.join("results");
        let read = |name: &str| fs::read(results.join(name)).unwrap();
        assert_eq!(read("load.json"), load.as_bytes());
        assert_eq!(read("summary.txt"), text.as_bytes());
        let result: Value = serde_json::from_slice(&read("result.json")).unwrap();
        assert_eq!(result["load_file"], "load.json");
        assert_eq!(result["load_sha256"], sha256(&load));

        let runs = result["runs"].as_array().unwrap();
        assert_eq!(runs.len(), 3);
        let mut files =
            BTreeSet::from(["load.json", "result.json", "summary.txt"].map(String::from));
        for (run, threshold) in runs.iter().zip([0, 100, 1_000_000]) {
            assert_eq!(run["checkpoint_threshold"], threshold);
            for (name, summary) in run["histograms"].as_object().unwrap() {
                let file = format!("{threshold}-{name}.hdr");
                let raw: Histogram<u64> = Deserializer::new()
                    .deserialize(&mut read(&file).as_slice())
                    .unwrap();
                let expected = serde_json::to_value(Times(raw)).unwrap();
                assert_eq!(*summary, expected, "{file}");
                files.insert(file);
            }
            let figure = |name: &str| run.pointer(name).unwrap().as_u64().unwrap();
            let sum = |name: &str| -> (u64, u64) {
                let counts = run[name].as_object().unwrap().iter();
                let counts = counts.map(|(n, count)| {
                    let (n, count) = (n.parse::<u64>().unwrap(), count.as_u64().unwrap());
                    (count, n * count)
                });
                counts.fold((0, 0), |sum, one| (sum.0 + one.0, sum.1 + one.1))
            };
            // 77 records in the commits of the day, and 6 fills.
            assert_eq!(
                sum("commits_by_records"),
                (figure("/histograms/commits/count"), 77)
            );
            assert_eq!(sum("fills_by_commits").0, 6);
            assert_eq!(figure("/histograms/fills/count"), 6);
            assert_eq!(figure("/stored/records"), 77);

            let checkpoints = run["checkpoints"].as_array().unwrap();
            let durations = figure("/histograms/checkpoint_durations/count");
            assert_eq!(checkpoints.len() as u64, durations);
            let copies = run["copies_with_commits"].as_array().unwrap();
            assert_eq!(copies.len(), COPIES);
            if threshold == 0 {
                // One is due after every unpaced commit, and only the last one has none after it.
                assert!(durations >= 41);
                assert!(figure("/histograms/around_checkpoints/count") >= 40);
                assert!(checkpoints[0]["frames"].as_u64().unwrap() > 0);
                assert_eq!(checkpoints[0]["frames"], checkpoints[0]["checkpointed"]);
                assert!(checkpoints[0]["duration_ns"].as_u64().unwrap() > 0);
                assert_eq!(checkpoints[0]["after_seq"], 1);
            } else if threshold == 100 {
                // The first one is before the bursts, so it comes at once after the commit that
                // passes the threshold.
                assert!(checkpoints[0]["after_seq"].as_u64().unwrap() <= 10);
                let frames = checkpoints[0]["frames"].as_u64().unwrap();
                assert!((101..=130).contains(&frames), "{frames}");
            } else {
                assert_eq!(durations, 0);
                assert_eq!(figure("/histograms/around_checkpoints/count"), 0);
                assert_eq!(figure("/longest_wait_for_a_checkpoint_ns"), 0);
                assert_eq!(
                    run["histograms"]["checkpoint_durations"]["max"],
                    Value::Null
                );
                // Nothing is moved into the database, so each commit adds to the file.
                let sizes = copies
                    .iter()
                    .map(|copy| copy["wal_bytes"].as_u64().unwrap());
                let sizes: Vec<u64> = [figure("/copy/wal_bytes")]
                    .into_iter()
                    .chain(sizes)
                    .collect();
                assert_eq!(sizes[0], figure("/largest_wal_bytes"));
                assert!(sizes.is_sorted_by(|before, after| before < after));
            }
            assert!(figure("/largest_wal_bytes") > 0);
            assert!(figure("/largest_delay_ns") > 0);
            let before = figure("/database_bytes_before");
            assert_eq!(
                figure("/stored/database_bytes"),
                before + figure("/growth_bytes")
            );
            assert!(before > 0 && figure("/growth_bytes") > 77 * 560);
            for name in CHECKS {
                assert!(run["checks_ns"][name].as_u64().unwrap() > 0);
            }
            assert!(figure("/histograms/commits_during_copy/count") > 0);
            assert_eq!(figure("/copy/bytes"), figure("/stored/database_bytes"));
            assert!(figure("/copy/duration_ns") > 0);
            assert_eq!(run["settings"]["journal_mode"], "wal");

            // Every figure says what it is.
            let measures = result["measures"].as_object().unwrap();
            let explained: BTreeSet<&str> = measures.keys().map(String::as_str).collect();
            let names = run.as_object().unwrap().keys();
            let names = names.chain(run["histograms"].as_object().unwrap().keys());
            let mut names: BTreeSet<&str> = names.map(String::as_str).collect();
            assert!(names.remove("checkpoint_threshold"));
            assert_eq!(names, explained);
        }
        assert_eq!(entries(&results), files.into_iter().collect::<Vec<_>>());

        // Neither the folder nor the user of this machine is named.
        let all = [read("result.json"), read("summary.txt")].concat();
        let all = String::from_utf8(all).unwrap();
        let folder = temp.0.file_name().unwrap().to_str().unwrap();
        for name in [
            Some(folder.to_owned()),
            env::home_dir().map(|dir| dir.display().to_string()),
        ] {
            assert!(!all.contains(&name.unwrap()));
        }
    }

    /// Its time of day is before 1970, so no id can be drawn.
    struct TooEarly;

    impl Clock for TooEarly {
        fn ts_ns(&self) -> TsNs {
            TsNs(-1_000_000_000)
        }
        fn mono_ns(&self) -> MonoNs {
            MonoNs(0)
        }
    }

    #[test]
    fn an_error_leaves_nothing_and_changes_no_folder_that_was_there() {
        let temp = Temp::new("error");
        let load = small_load();
        let clock: Arc<dyn Clock> = Arc::new(TooEarly);
        let failed = measure_load(&load, &temp.0, &clock);
        assert!(matches!(failed, Err(MeasureError::Id(_))));
        assert!(!temp.0.exists());

        fs::create_dir(&temp.0).unwrap();
        fs::write(temp.0.join("intellect.db"), "somebody's").unwrap();
        let message = measure_load(&load, &temp.0, &clock)
            .unwrap_err()
            .to_string();
        assert!(
            message.starts_with(&format!("\"{}\": ", temp.0.display())),
            "{message}"
        );
        assert_eq!(entries(&temp.0), ["intellect.db"]);
        assert_eq!(
            fs::read(temp.0.join("intellect.db")).unwrap(),
            b"somebody's"
        );
        // Nothing is created before the load is read.
        let other = Temp::new("error-load");
        assert!(measure_load("{", &other.0, &clock).is_err());
        assert!(!other.0.exists());
    }

    #[test]
    fn results_that_cannot_be_written_are_not_there() {
        let temp = Temp::new("not-written");
        fs::create_dir(&temp.0).unwrap();
        let environment = Environment::read(&temp.0);
        let write = || write_results(&temp.0, "{}", &environment, &[]);
        // A file has the name of the folder.
        fs::write(temp.0.join("results.partial"), "").unwrap();
        assert!(matches!(write(), Err(MeasureError::File(..))));
        assert_eq!(entries(&temp.0), ["results.partial"]);
        fs::remove_file(temp.0.join("results.partial")).unwrap();
        write().unwrap();
        assert_eq!(entries(&temp.0), ["results"]);
        assert_eq!(
            entries(&temp.0.join("results")),
            ["load.json", "result.json", "summary.txt"]
        );
    }

    #[test]
    fn a_program_that_fails_or_prints_nothing_gives_no_value() {
        let version = output("cargo", &["--version"]).unwrap();
        assert!(version.starts_with("cargo "), "{version}");
        assert_eq!(version, version.trim());
        // It prints the difference and fails, because there is one.
        let differ = ["diff", "--no-index", "Cargo.toml", "src/lib.rs"];
        assert_eq!(output("git", &differ), None);
        assert_eq!(output("cargo", &["no-such-command"]), None);
        assert_eq!(output("no-such-program", &[]), None);
        assert_eq!(trimmed(" \n"), None);
    }

    #[test]
    fn a_field_is_the_value_of_the_first_line_with_its_whole_name() {
        let cpu = "processor\t: 0\nmodel name\t: AMD: EPYC\nmodel name\t: other\nmodel\t: 1\n";
        assert_eq!(field(cpu, "model name", ":").unwrap(), "AMD: EPYC");
        assert_eq!(field(cpu, "model", ":").unwrap(), "1");
        assert_eq!(field(cpu, "name", ":"), None);
        let release = "NAME=\"Ubuntu\"\nPRETTY_NAME=\"Ubuntu 26.04 LTS\"\nEMPTY=\"\"\n";
        assert_eq!(
            field(release, "PRETTY_NAME", "=").unwrap(),
            "Ubuntu 26.04 LTS"
        );
        assert_eq!(field(release, "EMPTY", "="), None);
        let windows = "model=\r\nmemory=17179869184 bytes\r\nfile system=NTFS\r\n";
        assert_eq!(field(windows, "model", "="), None);
        assert_eq!(field(windows, "file system", "=").unwrap(), "NTFS");
    }

    #[test]
    fn the_file_system_is_that_of_the_nearest_mount() {
        let macos = "/dev/disk3s1s1 on / (apfs, sealed, local)\n\
                     map auto_home on /System/Volumes/Data/home (autofs, automounted)\n\
                     /dev/disk5s1 on /Volumes/My (old) disk (hfs)\n";
        let linux = "/dev/root / ext4 rw,relatime 0 0\n\
                     proc /proc proc rw 0 0\n\
                     tmpfs /mnt/a\\040b tmpfs rw 0 0\n\
                     /dev/sdb1 /mnt/a\\040b xfs rw 0 0\n";
        for (folder, kind) in [
            ("/Users/me", "apfs"),
            ("/Volumes/My (old) disk/new", "hfs"),
            ("/Volumes/My (old) disks", "apfs"),
        ] {
            let mounts = macos.lines().filter_map(macos_mount);
            assert_eq!(
                mounted(mounts, Path::new(folder)).unwrap(),
                kind,
                "{folder}"
            );
        }
        for (folder, kind) in [
            ("/home/me", "ext4"),
            // The later mount hides the one before.
            ("/mnt/a b/new", "xfs"),
            ("/mnt/a", "ext4"),
        ] {
            let mounts = linux.lines().filter_map(linux_mount);
            assert_eq!(
                mounted(mounts, Path::new(folder)).unwrap(),
                kind,
                "{folder}"
            );
        }
        assert_eq!(mounted([].into_iter(), Path::new("/")), None);
    }

    #[test]
    fn the_environment_has_a_word_for_every_value() {
        let environment = Environment::read(&env::temp_dir());
        let values = serde_json::to_value(&environment).unwrap();
        let mut unknown = Vec::new();
        for (name, value) in values.as_object().unwrap() {
            let value = value.as_str().unwrap();
            assert!(!value.is_empty() && value == value.trim(), "{name}");
            if value == "unknown" {
                unknown.push(name.as_str());
            }
        }
        // A copy of the source tree need not be a Git repository, and a virtual machine need not
        // have a model.
        let may_be = |name: &str| match name {
            "source_commit" => true,
            "model" => cfg!(target_os = "linux"),
            _ => false,
        };
        unknown.retain(|name| !may_be(name));
        assert_eq!(unknown, [""; 0], "{environment:?}");
        // Each value is in its place.
        if cfg!(target_os = "macos") {
            assert!(environment.model.contains("Mac"), "{environment:?}");
            assert!(environment.system.starts_with("macOS "));
        }
        if cfg!(windows) {
            assert!(environment.system.contains("Windows"), "{environment:?}");
        }
        if !cfg!(target_os = "linux") {
            assert!(environment.memory.ends_with(" bytes"), "{environment:?}");
        }
        if cfg!(unix) {
            assert_eq!(environment.kernel, output("uname", &["-r"]).unwrap());
        }
        // The readers of the other systems give nothing here, and fail nothing.
        if !cfg!(target_os = "linux") {
            assert_eq!(linux(Path::new("/")), Machine::default());
        }
        if !cfg!(windows) {
            assert_eq!(windows(Path::new("/")), Machine::default());
        }
    }
}
