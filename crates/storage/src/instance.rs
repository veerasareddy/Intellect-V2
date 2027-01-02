//! One instance per data directory: the lock on `instance.lock` and the request that a second
//! start leaves for the running app (21 §3).

use crate::paths::DataDir;
use intellect_core::time::{Clock, MonoNs};
use std::fmt;
use std::fs::{self, File, TryLockError};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

/// How long the new process of a Restart waits for the old one (08 T-FSM-325).
const RESTART: Duration = Duration::from_secs(30);
/// How long a second start waits for its answer (21 §3).
const ANSWER: Duration = Duration::from_secs(10);
/// The pause between two looks of a wait.
const LOOK: Duration = Duration::from_millis(100);

/// The lock of the running instance. It is held while this value lives, and the operating system
/// frees it when the process ends, also after a crash.
#[derive(Debug)]
pub struct InstanceLock {
    file: File,
}

impl InstanceLock {
    /// Called before any database is opened. It does not wait for a lock that is held.
    pub fn take(dir: &DataDir) -> Result<Self, InstanceError> {
        if let Some(lock) = Self::try_take(dir)? {
            return Ok(lock);
        }
        let request = dir.raise_request();
        match fs::write(&request, "") {
            Ok(()) => Err(InstanceError::AlreadyRunning),
            Err(error) => Err(InstanceError::RequestNotWritten(request, error)),
        }
    }

    /// For the new process of a Restart: waits until the old one has ended, and leaves no request
    /// (08 T-FSM-325, T-FSM-326).
    pub fn wait(dir: &DataDir, clock: &dyn Clock) -> Result<Self, InstanceError> {
        let start = clock.mono_ns();
        loop {
            if let Some(lock) = Self::try_take(dir)? {
                return Ok(lock);
            }
            if has_passed(clock, start, RESTART) {
                return Err(InstanceError::StillRunning);
            }
            thread::sleep(LOOK);
        }
    }

    /// `None` when another instance holds the lock.
    fn try_take(dir: &DataDir) -> Result<Option<Self>, InstanceError> {
        let (lock, request) = (dir.instance_lock(), dir.raise_request());
        let file = match open_locked(&lock) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::WouldBlock => return Ok(None),
            Err(error) => return Err(InstanceError::LockNotTaken(lock, error)),
        };
        let lock = Self { file };
        match fs::remove_file(&request) {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                Err(InstanceError::RequestNotRemoved(request, error))
            }
            _ => Ok(Some(lock)),
        }
    }
}

/// What became of the request that a second start has left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RaiseAnswer {
    /// The running app has raised its window.
    Raised,
    /// It holds the lock and does not answer.
    None,
    /// It has ended without an answer.
    Ended,
}

/// Waits for the answer to the request that `take` has left. The request stays when there is none.
pub fn wait_for_answer(dir: &DataDir, clock: &dyn Clock) -> RaiseAnswer {
    let (request, start) = (dir.raise_request(), clock.mono_ns());
    loop {
        if matches!(request.try_exists(), Ok(false)) {
            return RaiseAnswer::Raised;
        }
        if has_passed(clock, start, ANSWER) {
            // A look and no start: the lock is free again at once.
            return match open_locked(&dir.instance_lock()) {
                Ok(_) => RaiseAnswer::Ended,
                Err(_) => RaiseAnswer::None,
            };
        }
        thread::sleep(LOOK);
    }
}

/// The look at the lock file while the app runs (21 §3, ADR-0056): is the file under its name still
/// the one that this process locked? Somebody can delete or replace it by hand, and then a second
/// Intellect could start on the same data.
///
/// The time at which a file was made does not tell: Windows gives a file that takes the name of a
/// deleted one within seconds the time of the old one. So the look marks the time of the last
/// change of the held file with a moment of its own, which a new file does not have, and that of
/// another Intellect has another one.
#[derive(Debug)]
pub struct LockLook {
    path: PathBuf,
    /// The mark as the file system has stored it. `None` when it could not be set.
    mark: Option<SystemTime>,
}

impl LockLook {
    /// Called while this process holds the lock. `None` when nobody holds a lock on the file under
    /// that name, as in a folder of a played session: then there is nothing to look at.
    pub fn of(dir: &DataDir) -> Option<Self> {
        let path = dir.instance_lock();
        let file = File::options().write(true).open(&path).ok()?;
        match file.try_lock() {
            Err(TryLockError::WouldBlock) => {}
            Ok(()) | Err(TryLockError::Error(_)) => return None,
        }
        // Long ago, and one for each process that runs.
        let seconds = 1_000_000_000 + u64::from(std::process::id());
        let mark = SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(seconds));
        let set = mark.and_then(|mark| file.set_modified(mark).ok());
        let mark = set.and_then(|()| file.metadata().and_then(|it| it.modified()).ok());
        Some(Self { path, mark })
    }

    /// `false` when there is no file under the name any more, or another one: it can be opened and
    /// locked, or it lacks the mark. A file that cannot be opened counts as gone.
    pub fn stands(&self) -> bool {
        let Ok(file) = File::open(&self.path) else {
            return false;
        };
        let changed = file.metadata().and_then(|it| it.modified()).ok();
        let is_other = self.mark.is_some_and(|mark| changed != Some(mark));
        // A lock that this one gets is freed again when the file is closed.
        let is_free = !matches!(file.try_lock(), Err(TryLockError::WouldBlock));
        !is_other && !is_free
    }
}

fn has_passed(clock: &dyn Clock, start: MonoNs, limit: Duration) -> bool {
    let passed = u128::try_from(clock.mono_ns().0.saturating_sub(start.0));
    passed.is_ok_and(|passed| passed >= limit.as_nanos())
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        // Closing the file is not enough: a child process that is being started holds a copy of it
        // for a moment, and the lock would stay until that copy is closed too.
        let _ = self.file.unlock();
    }
}

/// The error kind is `WouldBlock` when another open file holds the lock.
fn open_locked(path: &Path) -> io::Result<File> {
    let mut options = File::options();
    let file = options
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.try_lock()?;
    Ok(file)
}

#[derive(Debug)]
pub enum InstanceError {
    /// Another instance holds the lock, and `raise.request` has been written for it.
    AlreadyRunning,
    /// Another instance holds the lock, and `raise.request` could not be written.
    RequestNotWritten(PathBuf, io::Error),
    /// A Restart has waited for 30 seconds, and another instance still holds the lock. Nothing was
    /// touched.
    StillRunning,
    /// The file system failed. Whether another instance runs is not known.
    LockNotTaken(PathBuf, io::Error),
    /// The request of an earlier run could not be removed. The lock is free again.
    RequestNotRemoved(PathBuf, io::Error),
}

/// What the owner does then. Nothing here can tell an Intellect that works from one that hangs.
fn other_is_open() -> String {
    let monitor = match std::env::consts::OS {
        "macos" => "Activity Monitor",
        "windows" => "Task Manager",
        _ => "the system monitor",
    };
    format!(
        "If its window works, close this one and go on there. If not, its stops may not be running. \
         Check your open positions in the broker's own app now. To close one there, first cancel \
         its resting orders. Then end that process in {monitor} and open Intellect again."
    )
}

impl fmt::Display for InstanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyRunning => write!(f, "already running"),
            Self::RequestNotWritten(path, error) => write!(
                f,
                "Another Intellect is open on this data, and this one cannot ask it to show its \
                 window: cannot write \"{}\": {error}. Choose Show in the menu of its icon beside \
                 the clock. {}",
                path.display(),
                other_is_open()
            ),
            Self::StillRunning => write!(
                f,
                "Intellect did not start again, because the old Intellect still runs. {}",
                other_is_open()
            ),
            Self::LockNotTaken(path, error) => {
                write!(f, "cannot lock \"{}\": {error}", path.display())
            }
            Self::RequestNotRemoved(path, error) => {
                write!(f, "cannot remove \"{}\": {error}", path.display())
            }
        }
    }
}

impl std::error::Error for InstanceError {}

#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::time::{TsNs, VirtualClock};
    use std::sync::Arc;
    use std::sync::mpsc::{Receiver, Sender, channel};

    /// A fresh data directory under the system's temporary folder, removed at the end of the test.
    struct Temp(DataDir);

    impl Temp {
        fn new(test: &str) -> Self {
            let name = format!("intellect-instance-{}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir(&dir).unwrap();
            Self(DataDir::open(Some(&dir)).unwrap())
        }

        fn entries(&self) -> Vec<String> {
            let entries = fs::read_dir(self.0.path()).unwrap();
            let name = |entry: io::Result<fs::DirEntry>| entry.unwrap().file_name();
            let mut names: Vec<_> = entries
                .map(|entry| name(entry).into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.0.path());
        }
    }

    /// The message starts with `start` and the path, and the cause follows.
    fn assert_message(error: &InstanceError, start: &str, path: &Path) {
        let message = error.to_string();
        let start = format!("{start} \"{}\": ", path.display());
        assert!(message.starts_with(&start), "{message}");
        assert!(message.len() > start.len(), "no cause: {message}");
    }

    #[test]
    fn t_rel_016_a_second_start_is_refused_and_leaves_only_its_request() {
        let temp = Temp::new("second");
        fs::write(temp.0.instance_lock(), "kept").unwrap();
        let first = InstanceLock::take(&temp.0).unwrap();
        assert_eq!(temp.entries(), ["instance.lock"]);

        // Twice, because the second one finds a request that is already there.
        for _ in 0..2 {
            let second = InstanceLock::take(&temp.0).unwrap_err();
            assert!(matches!(second, InstanceError::AlreadyRunning), "{second}");
            assert_eq!(second.to_string(), "already running");
            assert_eq!(temp.entries(), ["instance.lock", "raise.request"]);
            assert_eq!(fs::read(temp.0.raise_request()).unwrap(), b"");
        }

        // The lock file is read after the lock is free: on Windows a held lock blocks readers.
        drop(first);
        assert_eq!(fs::read(temp.0.instance_lock()).unwrap(), b"kept");
    }

    #[test]
    fn a_dropped_lock_is_free_although_a_copy_of_the_file_is_open() {
        let temp = Temp::new("copy");
        let lock = InstanceLock::take(&temp.0).unwrap();
        // What a child process that is being started holds for a moment.
        let _copy = lock.file.try_clone().unwrap();
        drop(lock);
        InstanceLock::take(&temp.0).unwrap();
    }

    #[test]
    fn t_rel_016_a_request_of_an_earlier_run_is_gone_after_a_start() {
        let temp = Temp::new("earlier");
        let earlier = InstanceLock::take(&temp.0).unwrap();
        InstanceLock::take(&temp.0).unwrap_err();
        drop(earlier);
        assert_eq!(temp.entries(), ["instance.lock", "raise.request"]);

        let _lock = InstanceLock::take(&temp.0).unwrap();
        assert_eq!(temp.entries(), ["instance.lock"]);
    }

    fn clock() -> Arc<VirtualClock> {
        Arc::new(VirtualClock::new(TsNs(0), MonoNs(7)))
    }

    /// Tells each time that it is read.
    struct Told(Arc<VirtualClock>, Sender<()>);

    impl Clock for Told {
        fn ts_ns(&self) -> TsNs {
            self.0.ts_ns()
        }

        fn mono_ns(&self) -> MonoNs {
            let now = self.0.mono_ns();
            let _ = self.1.send(());
            now
        }
    }

    /// `wait` on a thread of its own, which has read the time of its start when this returns. The
    /// channel gets what it returns.
    fn waiting<T: Send + 'static>(
        temp: &Temp,
        clock: &Arc<VirtualClock>,
        wait: fn(&DataDir, &dyn Clock) -> T,
    ) -> Receiver<T> {
        let dir = DataDir::open(Some(temp.0.path())).unwrap();
        let (told, reads) = channel();
        let clock = Told(Arc::clone(clock), told);
        let (send, result) = channel();
        thread::spawn(move || send.send(wait(&dir, &clock)));
        reads.recv_timeout(Duration::from_secs(60)).unwrap();
        result
    }

    /// Long enough for some looks, which are in real time.
    fn still_waits<T>(result: &Receiver<T>) -> bool {
        result.recv_timeout(LOOK * 3).is_err()
    }

    /// The limit only turns a wait that never ends into a failed test.
    fn ended<T>(result: &Receiver<T>) -> T {
        result.recv_timeout(Duration::from_secs(60)).unwrap()
    }

    fn after(clock: &VirtualClock, ms: i64) {
        clock.set(TsNs(0), MonoNs(7 + ms * 1_000_000));
    }

    #[test]
    fn t_fsm_325_a_restart_waits_for_the_lock_and_leaves_no_request() {
        let (temp, clock) = (Temp::new("restart"), clock());
        let old = InstanceLock::take(&temp.0).unwrap();
        let new = waiting(&temp, &clock, InstanceLock::wait);
        assert!(still_waits(&new));
        after(&clock, 29_999);
        assert!(still_waits(&new));
        assert_eq!(temp.entries(), ["instance.lock"]);
        // The request of a start by hand meanwhile is answered by the start itself.
        InstanceLock::take(&temp.0).unwrap_err();
        drop(old);
        // The time is over, and it looks once more before it says so.
        after(&clock, 30_000);
        let _new = ended(&new).unwrap();
        assert_eq!(temp.entries(), ["instance.lock"]);
        InstanceLock::take(&temp.0).unwrap_err();
    }

    /// The other one can be the healthy app that the owner has just opened, or one that hangs.
    fn what_to_do() -> String {
        let monitor = if cfg!(target_os = "macos") {
            "Activity Monitor"
        } else if cfg!(windows) {
            "Task Manager"
        } else {
            "the system monitor"
        };
        format!(
            "If its window works, close this one and go on there. If not, its stops may not be \
             running. Check your open positions in the broker's own app now. To close one there, \
             first cancel its resting orders. Then end that process in {monitor} and open \
             Intellect again."
        )
    }

    #[test]
    fn t_fsm_326_after_30_seconds_it_says_so_and_has_touched_nothing() {
        let (temp, clock) = (Temp::new("restart-late"), clock());
        fs::write(temp.0.instance_lock(), "kept").unwrap();
        let old = InstanceLock::take(&temp.0).unwrap();
        let new = waiting(&temp, &clock, InstanceLock::wait);
        assert!(still_waits(&new));
        after(&clock, 30_000);
        let error = ended(&new).unwrap_err();
        assert!(matches!(error, InstanceError::StillRunning), "{error}");
        let text = format!(
            "Intellect did not start again, because the old Intellect still runs. {}",
            what_to_do()
        );
        assert_eq!(error.to_string(), text);
        assert_eq!(temp.entries(), ["instance.lock"]);
        InstanceLock::take(&temp.0).unwrap_err();
        drop(old);
        assert_eq!(fs::read(temp.0.instance_lock()).unwrap(), b"kept");
    }

    #[test]
    fn a_restart_does_not_wait_for_a_failure_of_the_file_system() {
        let temp = Temp::new("restart-failure");
        fs::create_dir(temp.0.instance_lock()).unwrap();
        let error = InstanceLock::wait(&temp.0, &*clock()).unwrap_err();
        assert!(matches!(error, InstanceError::LockNotTaken(..)), "{error}");
    }

    #[test]
    fn t_rel_016_a_second_start_without_an_answer_says_so_after_10_seconds() {
        let (temp, clock) = (Temp::new("no-answer"), clock());
        let first = InstanceLock::take(&temp.0).unwrap();
        InstanceLock::take(&temp.0).unwrap_err();
        let second = waiting(&temp, &clock, wait_for_answer);
        after(&clock, 9_999);
        assert!(still_waits(&second));
        after(&clock, 10_000);
        assert_eq!(ended(&second), RaiseAnswer::None);
        // The first one can still answer, and it still has the lock.
        assert_eq!(temp.entries(), ["instance.lock", "raise.request"]);
        InstanceLock::take(&temp.0).unwrap_err();
        drop(first);
    }

    #[test]
    fn t_rel_016_a_second_start_that_is_answered_after_9_seconds_says_nothing() {
        let (temp, clock) = (Temp::new("late-answer"), clock());
        let _first = InstanceLock::take(&temp.0).unwrap();
        InstanceLock::take(&temp.0).unwrap_err();
        let second = waiting(&temp, &clock, wait_for_answer);
        after(&clock, 9_000);
        assert!(still_waits(&second));
        fs::remove_file(temp.0.raise_request()).unwrap();
        assert_eq!(ended(&second), RaiseAnswer::Raised);
    }

    #[test]
    fn t_rel_016_a_second_start_sees_that_the_first_one_has_ended() {
        let (temp, clock) = (Temp::new("ended"), clock());
        let first = InstanceLock::take(&temp.0).unwrap();
        InstanceLock::take(&temp.0).unwrap_err();
        let second = waiting(&temp, &clock, wait_for_answer);
        drop(first);
        assert!(still_waits(&second));
        after(&clock, 10_000);
        assert_eq!(ended(&second), RaiseAnswer::Ended);
        // It has not taken the place of the first one.
        assert_eq!(temp.entries(), ["instance.lock", "raise.request"]);
        InstanceLock::take(&temp.0).unwrap();
    }

    /// Nobody can look for the request or at the lock then, so nothing says that the first one has
    /// answered or ended.
    #[test]
    #[cfg(unix)]
    fn t_rel_016_a_folder_that_nobody_may_look_into_is_no_answer() {
        use std::os::unix::fs::PermissionsExt;
        let (temp, clock) = (Temp::new("no-look"), clock());
        let _first = InstanceLock::take(&temp.0).unwrap();
        InstanceLock::take(&temp.0).unwrap_err();
        let rights = |mode| fs::set_permissions(temp.0.path(), fs::Permissions::from_mode(mode));
        rights(0o000).unwrap();
        let second = waiting(&temp, &clock, wait_for_answer);
        after(&clock, 9_999);
        let waits = still_waits(&second);
        after(&clock, 10_000);
        let answer = second.recv_timeout(Duration::from_secs(60));
        rights(0o700).unwrap();
        assert!(waits);
        assert_eq!(answer, Ok(RaiseAnswer::None));
    }

    #[test]
    fn a_file_system_failure_is_not_already_running() {
        let temp = Temp::new("not-taken");
        fs::create_dir(temp.0.instance_lock()).unwrap();
        fs::write(temp.0.raise_request(), "").unwrap();
        let error = InstanceLock::take(&temp.0).unwrap_err();
        assert!(matches!(error, InstanceError::LockNotTaken(..)), "{error}");
        assert_message(&error, "cannot lock", &temp.0.instance_lock());
        // The request is removed only by a start that has the lock.
        assert_eq!(temp.entries(), ["instance.lock", "raise.request"]);
    }

    #[test]
    fn a_request_that_cannot_be_written_is_reported() {
        let temp = Temp::new("not-written");
        let _first = InstanceLock::take(&temp.0).unwrap();
        fs::create_dir(temp.0.raise_request()).unwrap();
        let error = InstanceLock::take(&temp.0).unwrap_err();
        assert!(
            matches!(error, InstanceError::RequestNotWritten(..)),
            "{error}"
        );
        let start = "Another Intellect is open on this data, and this one cannot ask it to show \
                     its window: cannot write";
        assert_message(&error, start, &temp.0.raise_request());
        let end = format!(
            ". Choose Show in the menu of its icon beside the clock. {}",
            what_to_do()
        );
        assert!(error.to_string().ends_with(&end), "{error}");
    }

    #[test]
    fn a_request_that_cannot_be_removed_stops_the_start_and_frees_the_lock() {
        let temp = Temp::new("not-removed");
        fs::create_dir(temp.0.raise_request()).unwrap();
        let error = InstanceLock::take(&temp.0).unwrap_err();
        assert!(
            matches!(error, InstanceError::RequestNotRemoved(..)),
            "{error}"
        );
        assert_message(&error, "cannot remove", &temp.0.raise_request());

        fs::remove_dir(temp.0.raise_request()).unwrap();
        InstanceLock::take(&temp.0).unwrap();
    }

    /// 21 §3 (ADR-0056): the look finds the file that this process holds as long as it is there, and
    /// none once it is deleted or replaced. A file that is put back is another one.
    #[test]
    fn t_rel_016_the_look_at_the_lock_file_finds_it_deleted_or_replaced() {
        for replaced in [false, true] {
            let temp = Temp::new(&format!("look-{replaced}"));
            assert!(LockLook::of(&temp.0).is_none(), "nobody holds it yet");
            let lock = InstanceLock::take(&temp.0).unwrap();
            let look = LockLook::of(&temp.0).unwrap();
            assert!(look.stands() && look.stands());
            fs::remove_file(temp.0.instance_lock()).unwrap();
            if replaced {
                fs::write(temp.0.instance_lock(), "").unwrap();
            }
            assert!(!look.stands());
            // The look took no lock of its own.
            drop(lock);
            let _again = InstanceLock::take(&temp.0).unwrap();
        }
    }
    /// A new file under the name that a second Intellect holds is not this one either, also when the
    /// system gives it the time at which the old one was made.
    #[test]
    fn t_rel_016_a_lock_file_that_a_second_intellect_holds_is_not_this_one() {
        let temp = Temp::new("look-other");
        let _lock = InstanceLock::take(&temp.0).unwrap();
        let look = LockLook::of(&temp.0).unwrap();
        fs::remove_file(temp.0.instance_lock()).unwrap();
        let _second = InstanceLock::take(&temp.0).unwrap();
        assert!(!look.stands());
    }
}
