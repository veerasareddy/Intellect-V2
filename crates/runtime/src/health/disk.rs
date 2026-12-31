//! The free space of the disk that holds the data folder (25 §9, ADR-0058), for `disk_free_mb` of 20,
//! the block `DISK_SPACE_LOW` and the row of Doctor. A thread of its own asks the system, so that
//! nobody waits for its answer: neither the trading core nor the looks of `health`. Each answer goes
//! to the ModeController at once. A measurement that has not answered when the next one is due has
//! failed, from then until its late answer, and it is not started a second time beside itself.
use super::SECOND;
use crate::invariants::{DISK, Found, Level};
use crate::mode_controller::ModeController;
use crate::mode_controller::blocks::{DISK_CRITICAL_MB, Disk, disk_space_low};
use api::types::system::DoctorResult;
use intellect_core::time::MonoNs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;
use trading::alert_policy::{Checked, Raise, of_a_check};
/// How the system is asked: `storage::disk::free_bytes`, or what a test plants.
pub(crate) type Measure = Box<dyn Fn(&Path) -> io::Result<u64> + Send>;
/// How often the free space is measured.
pub(crate) const PACE: i64 = 5 * SECOND;
/// How long the start waits for the first answer, so that a healthy disk shows no block. Then it
/// goes on without one.
const FIRST: Duration = Duration::from_millis(500);
/// The warning limit of `disk_free_mb` (20). It alerts and blocks nothing.
const WARNING_MB: u64 = 2_048;
const MB: u64 = 1 << 20;
/// What is known of the free space now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Free {
    /// No answer since the start, and none was due yet.
    NotYet,
    /// In MB, rounded down.
    Mb(u64),
    /// What the system answered in the place of a number.
    Error(String),
    /// The last measurement had not answered when the next one was due. An older value does not
    /// count on.
    NoAnswer,
}
#[derive(Default)]
struct Known {
    /// A measurement was asked for and has not answered.
    asked: bool,
    /// And it had not answered when the next one was due.
    hangs: bool,
    /// The free bytes, or what the system said instead.
    answer: Option<Result<u64, String>>,
}
impl Known {
    fn free(&self) -> Free {
        match &self.answer {
            _ if self.hangs => Free::NoAnswer,
            None => Free::NotYet,
            Some(Ok(bytes)) => Free::Mb(bytes / MB),
            Some(Err(error)) => Free::Error(error.clone()),
        }
    }
}
/// The side of `health`: it says when a measurement is due, and reads what is known.
pub(crate) struct FreeSpace {
    folder: PathBuf,
    asks: SyncSender<()>,
    known: Arc<Mutex<Known>>,
    modes: ModeController,
    /// When the next measurement is due. `None` before the first look.
    due: Option<MonoNs>,
}
/// The thread that asks the system. It ends when `FreeSpace` is gone, or after the answer that it
/// waits for then. Nobody joins it, so a system that never answers holds nobody up.
struct Asking {
    measure: Measure,
    folder: PathBuf,
    known: Arc<Mutex<Known>>,
    modes: ModeController,
    answered: SyncSender<()>,
}
fn lock(known: &Mutex<Known>) -> MutexGuard<'_, Known> {
    known.lock().unwrap_or_else(PoisonError::into_inner)
}
impl FreeSpace {
    /// Measures at once, and waits a little for that first answer.
    pub(crate) fn start(
        measure: Measure,
        folder: PathBuf,
        modes: ModeController,
    ) -> io::Result<Self> {
        let (asks, asked) = sync_channel(1);
        let (answered, first) = sync_channel(1);
        let known = Arc::new(Mutex::new(Known::default()));
        modes.disk(blocks(&folder, &Free::NotYet));
        let asking = Asking {
            measure,
            folder: folder.clone(),
            known: Arc::clone(&known),
            modes: modes.clone(),
            answered,
        };
        let thread = thread::Builder::new().name("disk".to_owned());
        thread.spawn(move || asking.work(&asked))?;
        let free_space = Self {
            folder,
            asks,
            known,
            modes,
            due: None,
        };
        free_space.ask(&mut lock(&free_space.known));
        // No answer in time is no fault yet: the looks find it.
        let _ = first.recv_timeout(FIRST);
        Ok(free_space)
    }
    fn ask(&self, known: &mut Known) {
        known.asked = true;
        // There is room: nothing is asked while a measurement has not answered.
        let _ = self.asks.try_send(());
    }
    /// At each look. One that is due is asked for, unless the one before has not answered: then that
    /// one has failed.
    pub(crate) fn look(&mut self, now: MonoNs) {
        let next = Some(MonoNs(now.0.saturating_add(PACE)));
        match self.due {
            // The start has asked, so the first look only sets the pace.
            None => self.due = next,
            Some(due) if now.0 < due.0 => {}
            Some(_) => {
                self.due = next;
                let mut known = lock(&self.known);
                if !known.asked {
                    self.ask(&mut known);
                } else if !known.hangs {
                    known.hangs = true;
                    self.modes.disk(blocks(&self.folder, &known.free()));
                }
            }
        }
    }
    /// "Check again" (`doctor.run`): measures anew, unless a measurement has not answered yet.
    pub(crate) fn anew(&mut self, now: MonoNs) {
        let mut known = lock(&self.known);
        if !known.asked {
            self.ask(&mut known);
            self.due = Some(MonoNs(now.0.saturating_add(PACE)));
        }
    }
    pub(crate) fn free(&self) -> Free {
        lock(&self.known).free()
    }
    /// The value of `disk_free_mb`. The less is free, the worse.
    pub(crate) fn found(&self) -> Found {
        match self.free() {
            Free::NotYet => DISK.without_value(Level::NotYet),
            Free::Error(_) | Free::NoAnswer => DISK.without_value(Level::Failed),
            Free::Mb(mb) if mb <= DISK_CRITICAL_MB => DISK.found_at(Level::Critical, mb),
            Free::Mb(mb) if mb <= WARNING_MB => DISK.found_at(Level::Warning, mb),
            Free::Mb(mb) => DISK.found_at(Level::OnTarget, mb),
        }
    }
    /// The row of 25 §9, and what it found in words.
    pub(crate) fn check(&self) -> (DoctorResult, String) {
        checked(&self.folder, &self.free())
    }
    /// The state for the inbox. The FAIL is a cause of its own beside the WARN, so the block begins
    /// with an alert that says so (17 §3). Before the first measurement was due there is none.
    pub(crate) fn alert(&self) -> Option<Raise> {
        if self.free() == Free::NotYet {
            return None;
        }
        let (checked, name, weight, found) = match self.check() {
            (DoctorResult::Pass, _) => return None,
            (DoctorResult::Warn, found) => (Checked::Doctor, "disk_free_low", 1, found),
            (DoctorResult::Fail, found) => (Checked::DiskFails, "disk_free", 2, found),
        };
        let found = format!("A check of Doctor did not pass. {found}");
        Some(of_a_check(checked, name, None, &found, weight))
    }
}
impl Asking {
    fn work(self, asked: &Receiver<()>) {
        while asked.recv().is_ok() {
            let answer = (self.measure)(&self.folder);
            let mut known = lock(&self.known);
            known.answer = Some(answer.map_err(|error| error.to_string()));
            (known.asked, known.hangs) = (false, false);
            self.modes.disk(blocks(&self.folder, &known.free()));
            drop(known);
            let _ = self.answered.try_send(());
        }
    }
}
/// The row of 25 §9 of what is known, and what it found in words. These words are the answer of
/// `DISK_SPACE_LOW` too.
fn checked(folder: &Path, free: &Free) -> (DoctorResult, String) {
    let folder = folder.display();
    let not_measured = |why: &str| {
        let found = format!("The free space on the disk of {folder} {why}");
        (DoctorResult::Fail, found)
    };
    match free {
        Free::NotYet => not_measured("has not been measured since Intellect started"),
        Free::Error(error) => not_measured(&format!(
            "cannot be measured: the system answered \"{error}\""
        )),
        Free::NoAnswer => not_measured("cannot be measured: the system does not answer"),
        Free::Mb(mb) if *mb <= DISK_CRITICAL_MB => (
            DoctorResult::Fail,
            format!("Only {mb} MB are free on the disk of {folder}"),
        ),
        Free::Mb(mb) if *mb <= WARNING_MB => (
            DoctorResult::Warn,
            format!(
                "Only {mb} MB are free on the disk of {folder}; at {DISK_CRITICAL_MB} MB or less no \
                 new trade is opened"
            ),
        ),
        Free::Mb(mb) => (
            DoctorResult::Pass,
            format!("{mb} MB are free on the disk of {folder}"),
        ),
    }
}
/// What the ModeController makes of it: above the critical limit it passes, and everything else
/// blocks the entries with `DISK_SPACE_LOW`, the folder and the words of the check.
fn blocks(folder: &Path, free: &Free) -> Disk {
    let free_mb = match free {
        Free::Mb(mb) if *mb > DISK_CRITICAL_MB => return Disk::Passes,
        Free::Mb(mb) => Some(*mb),
        Free::Error(_) | Free::NoAnswer | Free::NotYet => None,
    };
    let (_, answer) = checked(folder, free);
    Disk::Blocks(disk_space_low(Some(folder), free_mb, &answer))
}
