//! `emergency.log`: the few records that reduce risk while the journal cannot commit (10 §2,
//! "Emergency log"). A thread of its own writes it, so a journal that hangs does not block it.
//!
//! A start, and in the same way the owner's Resume:
//!
//! 1. `EmergencyWriter::start` tells what the file holds; at a Resume `read` does. A file that is
//!    missing is laid out at once.
//! 2. The caller hands the records to `JournalWriter::replay`, at a Resume through `at_resume`. It
//!    does so also when there are none.
//! 3. When the replay is committed, `reset` lays the file out anew. Nothing waits for that. After a
//!    crash before it the next start finds the same records again, and the journal skips them.

mod admitted;
mod file;
#[cfg(test)]
mod tests;

pub use admitted::{Admitted, Ground, NotAdmitted};
pub use file::{AppendError, FileState, Found, LayoutError};

use crate::journal::Replayed;
use crate::paths::DataDir;
use file::{Disk, Log, OnDisk};
use intellect_core::event::{Event, Record};
use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

/// The hand-over side of the emergency log. No call waits for the file. A directory has one of
/// these, for as long as its `JournalWriter` lives, because that one holds the lock.
///
/// When it is dropped, the thread still writes what it was handed over, and nobody waits for it.
pub struct EmergencyWriter {
    jobs: Mutex<Sender<Job>>,
    state: Arc<Mutex<State>>,
}

enum Job {
    Append(u64, Vec<Record>),
    Read,
    Reset,
}

#[derive(Default)]
struct State {
    /// Appends and reads so far, and how many of them have an answer. The first is also the number of
    /// the last one.
    asked: u64,
    answered: u64,
    /// The caller waits no longer for one of them.
    is_overdue: bool,
    holds_records: bool,
}

/// What the emergency writer tells the trading core.
#[derive(Debug)]
pub enum Told {
    /// The answer to the start and to `read`.
    Found(Found),
    /// The answer to the append with this number. `Ok` says that all its records are durable.
    Appended(u64, Result<(), AppendError>),
    /// The file was laid out: at a start without one, and after `reset`.
    LaidOut(Result<(), LayoutError>),
}

impl EmergencyWriter {
    /// Starts the thread, which reads the file first. `tell` gets every answer on that thread, in
    /// their order. It never waits for anything.
    ///
    /// The file is that of this directory alone: a sample day has a directory of its own (33 §5).
    pub fn start(dir: &DataDir, tell: impl Fn(Told) + Send + 'static) -> io::Result<Self> {
        Self::start_on(OnDisk::new(dir.emergency_log()), tell)
    }

    fn start_on(disk: impl Disk, tell: impl Fn(Told) + Send + 'static) -> io::Result<Self> {
        let state = Arc::new(Mutex::new(State::default()));
        let writer = Writer {
            log: Log::new(disk),
            tell,
            state: Arc::clone(&state),
        };
        let (jobs, waiting) = channel();
        thread::Builder::new()
            .name("emergency-writer".to_owned())
            .spawn(move || writer.work(&waiting))?;
        Ok(Self {
            jobs: Mutex::new(jobs),
            state,
        })
    }

    /// Hands these records over as one append and gives its number. They are written in their order
    /// and are durable when the answer says so. After a crash the file can hold the first ones of an
    /// append that was never answered, but never one without those before it.
    ///
    /// The latch of a failure is the first record of its append, so no crash loses it and keeps the
    /// rest.
    pub fn append(&self, records: Vec<Admitted>) -> Result<u64, NotTaken> {
        if records.iter().skip(1).any(Admitted::is_latch) {
            return Err(NotTaken::LatchNotFirst);
        }
        let records = records.into_iter().map(Admitted::into_record).collect();
        let mut state = locked(&self.state);
        if state.is_overdue {
            return Err(NotTaken::Overdue);
        }
        let number = state.asked + 1;
        self.send(Job::Append(number, records))?;
        state.asked = number;
        Ok(number)
    }

    /// Somebody has waited too long for an answer (`journal.hang_limit_ms`), and what depends on it
    /// is withdrawn. No append is taken until every answer is there. `false`: nothing is new.
    pub fn give_up(&self) -> bool {
        let mut state = locked(&self.state);
        let is_new = !state.is_overdue && state.asked > state.answered;
        state.is_overdue |= is_new;
        is_new
    }

    /// How many appends and reads were asked for, and how many have an answer.
    pub fn awaited(&self) -> (u64, u64) {
        let state = locked(&self.state);
        (state.asked, state.answered)
    }

    /// Whether an append or a read has no answer yet. Then there is no Resume (08 T-FSM-299).
    pub fn is_outstanding(&self) -> bool {
        let (asked, answered) = self.awaited();
        asked > answered
    }

    /// Whether the file holds a record, or an append that failed may have left one. Then a Resume
    /// needs the replay (08 T-FSM-299).
    pub fn holds_records(&self) -> bool {
        locked(&self.state).holds_records
    }

    /// Reads the file again, for the owner's Resume.
    pub fn read(&self) -> Result<(), NotTaken> {
        let mut state = locked(&self.state);
        self.send(Job::Read)?;
        state.asked += 1;
        Ok(())
    }

    /// Lays the file out anew. The proof says that its records are in the journal. A file with a
    /// record that this build could not read gets another name instead.
    pub fn reset(&self, _committed: Replayed) -> Result<(), NotTaken> {
        self.send(Job::Reset)
    }

    fn send(&self, job: Job) -> Result<(), NotTaken> {
        locked(&self.jobs).send(job).map_err(|_| NotTaken::Stopped)
    }
}

/// What the thread owns.
struct Writer<D, T> {
    log: Log<D>,
    tell: T,
    state: Arc<Mutex<State>>,
}

impl<D: Disk, T: Fn(Told)> Writer<D, T> {
    fn work(mut self, jobs: &Receiver<Job>) {
        let found = self.read();
        // Records without a file that is laid out: `reset` lays it out, once the journal has them.
        let is_new = matches!(found.state, FileState::Missing | FileState::NotLaidOut)
            && found.records.is_empty();
        self.tell(Told::Found(found));
        if is_new {
            self.lay_out();
        }
        for job in jobs {
            match job {
                Job::Append(number, records) => {
                    let result = self.log.append(&records);
                    if let Err(error) = &result {
                        tracing::error!("append {number}: {error}");
                    }
                    self.answered();
                    self.tell(Told::Appended(number, result));
                }
                Job::Read => {
                    let found = self.read();
                    self.answered();
                    self.tell(Told::Found(found));
                }
                Job::Reset => self.lay_out(),
            }
        }
    }

    fn read(&mut self) -> Found {
        let found = self.log.read();
        if !matches!(found.state, FileState::Whole | FileState::Missing) {
            tracing::error!("{}", found.state);
        }
        found
    }

    fn lay_out(&mut self) {
        let result = self.log.lay_out();
        if let Err(error) = &result {
            tracing::error!("{error}");
        }
        self.tell(Told::LaidOut(result));
    }

    /// Before the answer is told, so that whoever hears it can hand over again.
    fn answered(&self) {
        let mut state = locked(&self.state);
        state.answered += 1;
        state.is_overdue &= state.asked > state.answered;
    }

    fn tell(&self, told: Told) {
        locked(&self.state).holds_records = self.log.holds_records();
        (self.tell)(told);
    }
}

/// The records in the bytes of such a file.
#[cfg(any(test, feature = "sql-for-tests"))]
pub(crate) fn records_in(bytes: &[u8]) -> Vec<Record> {
    file::read(bytes, bytes.len() as u64).0.records
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The records of a replay at the owner's Resume, in the order in which they were made, and the
/// Resume last (10 §2 step 5).
///
/// `memory` is what the trading core kept, in its order: also what it handed to the emergency log.
/// The file can have more: the latch that the watchdog wrote, and the record of a command that was
/// withdrawn although its append reached the file. Each of these stands where its time and its place
/// in the file put it, so before every record that followed it in the file. All records of one step
/// have one time, and the order that a step makes is its last. So at the same time it stands behind
/// what the core kept, and only before the word that it was not sent.
pub fn at_resume(file: Vec<Record>, memory: Vec<Record>, resume: Record) -> Vec<Record> {
    let ids = memory.iter().map(|record| record.event_id);
    let places: BTreeMap<_, _> = ids.zip(0..).collect();
    // For each record of the file the place of the next one, itself included, that the core kept, or
    // of the word that takes such a one back. What stands before it in the file comes before that too.
    let mut limit = usize::MAX;
    let mut limits = Vec::with_capacity(file.len());
    for record in file.iter().rev() {
        limit = places.get(&record.event_id).copied().unwrap_or_else(|| {
            let back = memory.iter().position(|kept| takes_back(kept, record));
            back.map_or(limit, |place| place.min(limit))
        });
        limits.push(limit);
    }
    let mut all = Vec::with_capacity(file.len() + memory.len() + 1);
    let mut memory = memory.into_iter().zip(0..).peekable();
    for (record, limit) in file.into_iter().zip(limits.into_iter().rev()) {
        let is_kept = places.contains_key(&record.event_id);
        let comes_first = |(kept, place): &(Record, usize)| {
            if is_kept {
                *place <= limit
            } else {
                *place < limit && kept.mono_ns.0 <= record.mono_ns.0
            }
        };
        while let Some((kept, _)) = memory.next_if(comes_first) {
            all.push(kept);
        }
        if !is_kept {
            all.push(record);
        }
    }
    all.extend(memory.map(|(kept, _)| kept));
    all.push(resume);
    all
}

/// Whether this record says that the order of the other one was not sent.
fn takes_back(record: &Record, of: &Record) -> bool {
    match (&record.event, &of.event) {
        (Event::OrderNotSent(it), Event::OrderCreated(order)) => it.order_id == order.order_id,
        _ => false,
    }
}

/// Why nothing of an append, a read or a reset was handed over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotTaken {
    /// The latch is in the append and is not its first record.
    LatchNotFirst,
    /// What was given up has no answer yet.
    Overdue,
    /// The thread has ended.
    Stopped,
}

impl fmt::Display for NotTaken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::LatchNotFirst => "the latch is not the first record of its append",
            Self::Overdue => "the emergency writer still owes an answer",
            Self::Stopped => "the emergency writer has ended",
        })
    }
}

impl std::error::Error for NotTaken {}
