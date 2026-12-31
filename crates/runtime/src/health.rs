//! What Diagnostics shows (19 §5): the invariants of 20, the age of each feed, how long the orders
//! take, the free disk space, and Doctor.
//!
//! It has a thread of its own and looks once a second. It only observes: it repairs nothing, and
//! nobody waits for it. The one thing that it does itself is the halt of 20, when the books do not
//! balance or cannot be checked.

pub(crate) mod disk;
mod doctor;
mod latency;
#[cfg(test)]
mod tests;

use crate::engine::{Job, Owned, SubscriberId, Subscription, ToThread};
use crate::invariants::{
    self, BACKLOG, CLOCK, COMMIT, DATABASE, FILL_TO_PROTECTION, Found, Invariant, JOURNAL,
    LATE_FILLS, Level, OVER_CAPITAL, REPLACE_GAP, SIGNAL_TO_HANDOFF, STALE_FEEDS, WITHOUT_COVER,
};
use crate::market_loop::Market;
use crate::mode_controller::{Action, ModeController};
use crate::notify::ToNotify;
use crate::owner::session::SharedSession;
use crate::owner::store::StoreError;
use crate::publisher::Publisher;
use crate::trading_core::ToCore;
use api::envelope::Refusal;
use api::ops::transport::Topic;
use api::types::system::{
    DoctorReport, FeedAge, Health as Summary, Invariants, Latency, Needed, ReadinessItem,
};
use api::types::text::Text;
use disk::FreeSpace;
use intellect_core::contract::{AllocationId, ExposureKey};
use intellect_core::enums::FeedQuality;
use intellect_core::event::{Event, Record};
use intellect_core::id::IdempotencyKey;
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::{InstrumentId, UnderlyingId};
use intellect_core::time::{Clock, MonoNs, TsNs};
use intellect_core::trading_types::{HaltCause, ProtectionState};
use latency::Latencies;
use market::registry::Registry;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use storage::instance::LockLook;
use storage::journal::JournalWriter;
use storage::read::{Fault, Reader};
use trading::alert_policy::{Raise, lock_lost, quote_at_stake};

/// How many requests can wait for the thread.
const REQUESTS: usize = 64;

/// The pace of 20.
const LOOKS: Duration = Duration::from_secs(1);

const SECOND: i64 = 1_000_000_000;

/// The pace of the topic `latency` (19 §5).
const TELLS_LATENCY: i64 = 5 * SECOND;

/// A breach is over once the value has been on its target for so long without a break. So a value
/// that flickers is one state and not many.
const CALM: i64 = 60 * SECOND;

/// How long a pause in the protection of a position still counts after its end.
const GAP_COUNTS: i64 = 3_600 * SECOND;

/// How old the last word of the core can be. 20 calls a core critical that has been silent for so
/// long (`engine_heartbeat_age`).
const SILENCE: i64 = 5 * SECOND;

/// How long it waits for the market data. A thread that does not answer has not been measured.
const PATIENCE: Duration = Duration::from_millis(500);

/// What the thread is made of.
pub(crate) struct Parts {
    pub(crate) journal: Arc<JournalWriter>,
    pub(crate) reader: Reader,
    pub(crate) modes: ModeController,
    /// `None` while no trading core runs.
    pub(crate) core: Option<ToCore>,
    /// Where the start has found records that contradict each other. No table shows it.
    pub(crate) in_doubt: Vec<Fault>,
    pub(crate) market: ToThread<Market>,
    pub(crate) notify: ToNotify,
    pub(crate) session: SharedSession,
    /// The clock of the computer, by which it works.
    pub(crate) clock: Arc<dyn Clock>,
    /// The clock of the records. In a played session it stands still while the engine works, so
    /// nothing that the engine takes can be measured on it.
    pub(crate) time: Arc<dyn Clock>,
    pub(crate) is_played: bool,
    pub(crate) registry: Arc<Registry>,
    /// The folder of the owner's data, for its size.
    pub(crate) data: PathBuf,
    /// The look at its lock file. `None` when nobody held one at the start.
    pub(crate) lock: Option<LockLook>,
    /// The free space of the disk of `data`.
    pub(crate) free_space: FreeSpace,
}

/// The way to the thread for all others.
pub(crate) type ToHealth = ToThread<Health>;

/// The jobs of the thread, and `None` for its end.
pub(crate) type Queue = Receiver<Option<Job<Health>>>;

pub(crate) fn way() -> (ToHealth, Queue) {
    let (jobs, queue) = sync_channel(REQUESTS);
    (ToThread::new(jobs), queue)
}

/// What the market thread knows of one instrument.
pub(crate) struct FeedNow {
    pub instrument: InstrumentId,
    pub quality: FeedQuality,
    pub age_ms: Option<u64>,
}

/// A breach that the owner is told of, until its value has been calm.
struct Breach {
    of: &'static str,
    exposure: Option<ExposureKey>,
    raise: Raise,
    last_seen: MonoNs,
}

/// The pauses in the protection of positions (REQ-PRT-016), by the times of the records.
#[derive(Default)]
struct Pauses {
    /// The last record that was read.
    read: u64,
    open: Vec<(AllocationId, TsNs)>,
    /// How long each lasted, and when it ended.
    over: Vec<(i64, TsNs)>,
}

pub(crate) struct Health {
    parts: Parts,
    started: TsNs,
    /// What the tables said, and up to which record.
    tables: Option<(u64, Vec<Found>)>,
    pauses: Pauses,
    latencies: Latencies,
    breaches: Vec<Breach>,
    of_doctor: Vec<Raise>,
    /// The lock file is not the one that this process holds, from that look until the next start.
    lock_lost: bool,
    found: Vec<Found>,
    /// The time of the word of the core that the last look has read.
    heard: Option<MonoNs>,
    feeds: Option<Vec<FeedNow>>,
    doctor: Option<DoctorReport>,
    /// Doctor is at work, and by which command, or was last.
    runs: bool,
    last_run: Option<IdempotencyKey>,
    summary: Publisher,
    /// What the topic has said last.
    said: Option<String>,
    latency: Publisher,
    told_latency: MonoNs,
    /// The session of those who listen.
    listens: Option<u64>,
    next_subscriber: u64,
}

impl Owned for Health {}

impl Health {
    pub(crate) fn new(parts: Parts) -> Self {
        Self {
            started: parts.clock.ts_ns(),
            told_latency: parts.clock.mono_ns(),
            tables: None,
            pauses: Pauses {
                read: parts.journal.durable_seq(),
                ..Pauses::default()
            },
            latencies: Latencies::default(),
            breaches: Vec::new(),
            of_doctor: Vec::new(),
            lock_lost: false,
            found: Vec::new(),
            heard: None,
            feeds: None,
            doctor: None,
            runs: false,
            last_run: None,
            summary: Publisher::new(Topic::Health.to_string()),
            said: None,
            latency: Publisher::new(Topic::Latency.to_string()),
            listens: None,
            next_subscriber: 0,
            parts,
        }
    }

    pub(crate) fn start(self, queue: Queue) -> io::Result<JoinHandle<()>> {
        let thread = thread::Builder::new().name("health".to_owned());
        thread.spawn(move || self.work(&queue))
    }

    fn work(mut self, queue: &Queue) {
        loop {
            // First, so that the first answer has something to say.
            self.look();
            match queue.recv_timeout(LOOKS) {
                Ok(Some(job)) => job(&mut self),
                Err(RecvTimeoutError::Timeout) => {}
                Ok(None) | Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        self.summary.remove_all();
        self.latency.remove_all();
    }

    pub(crate) fn look(&mut self) {
        self.feeds = self.parts.market.ask_for(PATIENCE, |market| market.feeds());
        self.look_at_the_lock();
        self.parts.free_space.look(self.parts.clock.mono_ns());
        self.found = self.measure();
        self.hold();
        self.tell();
        self.publish();
    }

    fn measure(&mut self) -> Vec<Found> {
        let halts = self.parts.modes.halt_causes();
        let halted = |of: &'static Invariant, cause| of.found(halts.contains(&cause).into());
        let mut found = vec![
            halted(&JOURNAL, HaltCause::JournalAppendFailures),
            halted(&DATABASE, HaltCause::DatabaseIntegrity),
        ];
        found.extend(self.read_tables());
        found.push(self.read_pauses());
        found.extend(self.hear_the_core());
        // On the clock of a played session nothing takes any time.
        if let Some(core) = self.parts.core.as_ref().filter(|_| !self.parts.is_played) {
            let (traces, _) = core.traces();
            traces.iter().for_each(|it| self.latencies.follow(it));
        }
        let is_stale = |it: &&FeedNow| matches!(it.quality, FeedQuality::Stale | FeedQuality::Down);
        let stale = self.feeds.as_ref().map(|feeds| {
            let stale = feeds.iter().filter(is_stale);
            u64::try_from(stale.count()).unwrap_or(u64::MAX)
        });
        found.push(or_level(&STALE_FEEDS, stale.ok_or(Level::Failed)));
        // Once nobody makes alerts any more, no alert can say so. This row does.
        let notify = &self.parts.notify;
        let backlog = notify.waiting().map(|_| notify.backlog().into());
        found.push(or_level(&BACKLOG, backlog.ok_or(Level::Failed)));
        for (of, p999) in [
            (&FILL_TO_PROTECTION, self.latencies.fill_to_protection()),
            (&SIGNAL_TO_HANDOFF, self.latencies.signal_to_handoff()),
            (&COMMIT, self.latencies.commit()),
        ] {
            found.push(or_level(of, p999.ok_or(Level::NotYet)));
        }
        found.push(self.parts.free_space.found());
        found.push(CLOCK.without_value(Level::NotYet));
        found
    }

    /// Without a core, and before its first word, nobody knows anything and nothing is wrong. One
    /// that has ended, or that is silent, is a fault.
    fn hear_the_core(&mut self) -> [Found; 3] {
        let observed = match self.parts.core.as_ref().map(ToCore::observed) {
            Some(Ok(Some(observed))) if !self.is_silent(observed.at) => Ok(observed),
            None | Some(Ok(None)) => Err(Level::NotYet),
            Some(_) => Err(Level::Failed),
        };
        let late = observed.map(|it| it.late_fills);
        let over = observed.and_then(|it| it.over_capital.ok_or(Level::Failed));
        let over = over.map(|by| u64::try_from(by.micros()).unwrap_or(u64::MAX));
        // A part of a microsecond counts as a whole one, so nothing above a limit looks like it.
        let bare = observed.map(|it| it.without_cover.as_nanos().div_ceil(1_000));
        let bare = bare.map(|micros| u64::try_from(micros).unwrap_or(u64::MAX));
        [
            or_level(&LATE_FILLS, late),
            or_level(&OVER_CAPITAL, over),
            or_level(&WITHOUT_COVER, bare),
        ]
    }

    /// Two looks have to find the same old word. The time of a played session can jump, and the core
    /// has its turn only after that.
    fn is_silent(&mut self, at: MonoNs) -> bool {
        let is_known = self.heard.replace(at) == Some(at);
        let now = self.parts.time.mono_ns();
        is_known && now.0.saturating_sub(at.0) >= SILENCE
    }

    /// Only a new record can change what the tables say. After an error they are read again.
    fn read_tables(&mut self) -> Vec<Found> {
        let seq = self.parts.journal.durable_seq();
        if let Some((_, found)) = self.tables.as_ref().filter(|(read, _)| *read == seq) {
            return found.clone();
        }
        let in_doubt = &self.parts.in_doubt;
        let faults = self.parts.reader.faults().map(|mut faults| {
            // The tables can name the same contract.
            let is_it =
                |one: &Fault, it: &Fault| one.broken == it.broken && one.exposure == it.exposure;
            faults.retain(|it| !in_doubt.iter().any(|one| is_it(one, it)));
            faults.extend_from_slice(in_doubt);
            faults
        });
        let is_read = faults.is_ok();
        let faults = faults
            .inspect_err(|error| tracing::error!("the books cannot be checked: {error}"))
            .ok();
        let found = invariants::of_the_tables(faults.as_deref());
        // A collector that fails for a halt is itself one (20), until it can read all of it again.
        // What it found is never over, because the books never lose a wrong entry.
        let mut books = found
            .iter()
            .filter(|it| it.of.name == invariants::UNBALANCED.name);
        let (modes, cause) = (&self.parts.modes, HaltCause::LedgerUnbalancedEntries);
        if !is_read {
            modes.halt_unchecked(cause);
        } else if books.any(Found::is_breached) {
            modes.halt(cause);
        } else {
            modes.passes(cause);
        }
        self.tables = is_read.then(|| (seq, found.clone()));
        found
    }

    fn read_pauses(&mut self) -> Found {
        if self.parts.journal.durable_seq() > self.pauses.read {
            match self.parts.reader.records_after(self.pauses.read) {
                Ok(records) => records
                    .iter()
                    .for_each(|(seq, record)| self.pauses.follow(*seq, record)),
                Err(error) => {
                    tracing::error!("the new records cannot be read for the invariants: {error}");
                    return REPLACE_GAP.without_value(Level::Failed);
                }
            }
        }
        let longest = self.pauses.longest(self.parts.time.ts_ns());
        REPLACE_GAP.found(u64::try_from(longest / 1_000).unwrap_or(0))
    }

    /// 21 §3: once the file under the name of the lock is not the one that this process holds, no
    /// new entry is taken until the next start, and the owner is told so.
    fn look_at_the_lock(&mut self) {
        let look = self.parts.lock.as_ref();
        if !self.lock_lost && look.is_some_and(|look| !look.stands()) {
            self.lock_lost = true;
            self.parts.modes.lock_is_lost(&self.parts.data);
        }
    }
    /// Takes over what is breached now, and lets go of what has been calm for long enough. A quote
    /// that blocks a contract at stake is held in the same way (17 §3).
    fn hold(&mut self) {
        let now = self.parts.clock.mono_ns();
        let of_values = self.found.iter().filter_map(|found| {
            let raise = found.alert()?;
            Some((found.of.name, found.exposure.clone(), raise))
        });
        let quotes = self.parts.modes.unqualified_quotes().into_iter();
        let quotes = quotes.map(|(exposure, reason)| {
            let why = Refusal::from(reason).to_string();
            let raise = quote_at_stake(&exposure, &why);
            ("quote_not_qualified", Some(exposure), raise)
        });
        for (of, exposure, raise) in of_values.chain(quotes).collect::<Vec<_>>() {
            let is_it = |it: &&mut Breach| it.of == of && it.exposure == exposure;
            match self.breaches.iter_mut().find(is_it) {
                Some(known) => {
                    known.last_seen = now;
                    // The worst one stays, so a value that goes up and down asks once. Of two that
                    // are as bad the newer one says what is wrong now.
                    if raise.weight >= known.raise.weight {
                        known.raise = raise;
                    }
                }
                None => self.breaches.push(Breach {
                    of,
                    exposure,
                    raise,
                    last_seen: now,
                }),
            }
        }
        self.breaches
            .retain(|it| now.0.saturating_sub(it.last_seen.0) < CALM);
    }

    fn tell(&self) {
        let of_values = self.breaches.iter().map(|it| it.raise.clone());
        let lost = self.lock_lost.then(lock_lost);
        let disk = self.parts.free_space.alert();
        let states = of_values.chain(self.of_doctor.iter().cloned()).chain(lost);
        let states = states.chain(disk);
        self.parts.notify.checked(states.collect());
    }

    fn publish(&mut self) {
        let (now, summary) = (self.parts.clock.ts_ns(), self.summary());
        let mono = self.parts.clock.mono_ns();
        let session = self.parts.session.clone();
        session.with(|open| {
            self.belong_to(open);
            // The age of a price is news too.
            let text = serde_json::to_string(&summary).ok();
            if text != self.said {
                self.said = text;
                self.summary.delta(now, summary);
            }
            let is_due = mono.0.saturating_sub(self.told_latency.0) >= TELLS_LATENCY;
            if is_due {
                self.told_latency = mono;
                if !self.latency.has_nobody() {
                    self.latency.delta(now, self.latencies.shown());
                }
            }
        });
    }

    pub(crate) fn summary(&self) -> Summary {
        let feeds = self.feeds.iter().flatten();
        let feeds = feeds.map(|it| FeedAge {
            instrument: Text(it.instrument),
            age_ms: it.age_ms,
        });
        Summary {
            readiness: self.readiness(),
            feeds: feeds.collect(),
            invariants: self.invariants().invariants,
            doctor: self.doctor.clone(),
        }
    }

    /// What an automated entry needs. No venue can be linked in this build.
    fn readiness(&self) -> Vec<ReadinessItem> {
        let blocked = self.parts.modes.permits(Action::AutomatedEntry).err();
        let engine = ReadinessItem {
            needed: Needed::Engine,
            missing: blocked.map(Into::into),
        };
        let traded = [UnderlyingId::Spx, UnderlyingId::Spy, UnderlyingId::Qqq];
        let feeds = traded.into_iter().map(|underlying| {
            let instrument = InstrumentId::from(underlying);
            let mut known = self.feeds.iter().flatten();
            let quality = known.find(|it| it.instrument == instrument);
            let quality = quality.map_or(FeedQuality::Down, |it| it.quality);
            let missing = (quality != FeedQuality::Live).then(|| {
                let evidence = [
                    ("instrument", EvidenceValue::Text(instrument.to_string())),
                    ("feed", EvidenceValue::Text(quality.to_string())),
                ];
                Reason::new(ReasonCode::FeedStale, evidence).into()
            });
            ReadinessItem {
                needed: Needed::Feed(Text(underlying)),
                missing,
            }
        });
        [engine].into_iter().chain(feeds).collect()
    }

    pub(crate) fn invariants(&self) -> Invariants {
        Invariants {
            invariants: self.found.iter().map(Found::reading).collect(),
        }
    }

    pub(crate) fn latency(&self) -> Latency {
        self.latencies.shown()
    }

    pub(crate) fn report(&self) -> Option<DoctorReport> {
        self.doctor.clone()
    }

    /// `doctor.run`. `false`: this key has had its run, or one is at work. Then there is no second.
    /// "Check again" measures the free disk space anew.
    pub(crate) fn may_run(&mut self, key: IdempotencyKey) -> bool {
        if self.runs || self.last_run == Some(key) {
            return false;
        }
        self.runs = true;
        self.last_run = Some(key);
        self.parts.free_space.anew(self.parts.clock.mono_ns());
        true
    }

    /// The secret store has answered, or it has not.
    pub(crate) fn doctor_has_found(&mut self, store: Result<(), StoreError>) {
        self.runs = false;
        let report = doctor::report(&doctor::Asked {
            store,
            kept: doctor::size_of(&self.parts.data).ok(),
            disk: self.parts.free_space.check(),
            started: self.started,
            now: self.parts.clock.ts_ns(),
            registry: &self.parts.registry,
        });
        self.of_doctor = doctor::alerts(&report);
        self.doctor = Some(report);
    }

    /// Those of a session that is over get nothing more (19 §1).
    fn belong_to(&mut self, session: Option<u64>) {
        if self.listens != session {
            self.listens = session;
            self.summary.remove_all();
            self.latency.remove_all();
        }
    }

    /// The messages of `health` or `latency` from now on, the snapshot first.
    pub(crate) fn subscribe(&mut self, topic: &Topic) -> Result<Subscription, Reason> {
        let session = self.parts.session.clone();
        session.while_open("subscribe", |open| {
            self.belong_to(Some(open));
            let number = self.next_subscriber;
            self.next_subscriber += 1;
            let messages = match topic {
                Topic::Latency => self.latency.add(number),
                _ => self.summary.add(number),
            };
            self.send_snapshot(number);
            let id = SubscriberId::of_health(number);
            Subscription { id, messages }
        })
    }

    pub(crate) fn unsubscribe(&mut self, number: u64) {
        self.summary.remove(number);
        self.latency.remove(number);
    }

    /// `false` says that there is no such subscriber, or none any more.
    pub(crate) fn resync(&mut self, number: u64) -> Result<bool, Reason> {
        let session = self.parts.session.clone();
        session.while_open("resync", |open| {
            self.belong_to(Some(open));
            self.send_snapshot(number)
        })
    }

    fn send_snapshot(&mut self, number: u64) -> bool {
        let now = self.parts.clock.ts_ns();
        if self.latency.has(number) {
            return self.latency.snapshot(number, now, self.latencies.shown());
        }
        let summary = self.summary();
        self.summary.snapshot(number, now, summary)
    }
}

fn or_level(of: &'static Invariant, value: Result<u64, Level>) -> Found {
    value.map_or_else(|level| of.without_value(level), |value| of.found(value))
}

impl Pauses {
    fn follow(&mut self, seq: u64, record: &Record) {
        self.read = seq;
        let Event::ProtectionChanged(changed) = &record.event else {
            return;
        };
        let known = self
            .open
            .iter()
            .position(|(of, _)| *of == changed.allocation);
        let is_open = matches!(changed.state, ProtectionState::Replacing);
        match (known, is_open) {
            (None, true) => self.open.push((changed.allocation.clone(), record.ts_ns)),
            (Some(at), false) => {
                let (_, since) = self.open.remove(at);
                let lasted = record.ts_ns.0.saturating_sub(since.0);
                self.over.push((lasted, record.ts_ns));
            }
            _ => {}
        }
    }

    /// In nanoseconds, of those that go on and those that ended not long ago.
    fn longest(&mut self, now: TsNs) -> i64 {
        self.over
            .retain(|(_, ended)| now.0.saturating_sub(ended.0) < GAP_COUNTS);
        let open = self
            .open
            .iter()
            .map(|(_, since)| now.0.saturating_sub(since.0));
        let over = self.over.iter().map(|(lasted, _)| *lasted);
        open.chain(over).max().unwrap_or(0)
    }
}
