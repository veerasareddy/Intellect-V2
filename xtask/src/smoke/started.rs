//! A program that the smoke test has started. None can hold the test up: each has a limit, all of
//! them together have one, and one that does not even die when it is killed is left behind. When
//! the test is stopped, the app and the watch are ended at once.

use std::cell::Cell;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::thread;
use std::time::Duration;

/// The pause between two looks.
pub(super) const LOOK: Duration = Duration::from_millis(100);
/// How many looks a killed program has to be gone, and then its files.
pub(super) const ENDING: u32 = 50;

/// Whether the test was stopped.
pub(super) type Stop = Arc<AtomicBool>;

/// A program that runs. It is killed at the latest with this value.
pub(super) struct Started {
    name: String,
    child: Child,
    /// What it prints.
    log: PathBuf,
    limit: Duration,
    /// What the whole test has left, for this program and all others.
    left: Rc<Cell<Duration>>,
    /// What ends it before its limit.
    stop: Stop,
}

impl Started {
    /// Starts `command`, which prints into `<name>.log` in the folder `logs`.
    pub(super) fn new(
        name: &str,
        mut command: Command,
        logs: &Path,
        limit: Duration,
        left: &Rc<Cell<Duration>>,
    ) -> Result<Self, String> {
        let log = logs.join(format!("{name}.log"));
        let file = File::create(&log).map_err(|error| super::failed("create", &log, &error))?;
        let errors = file.try_clone();
        let errors = errors.map_err(|error| super::failed("open", &log, &error))?;
        // One that asks a question ends then, and does not wait for an answer.
        command.stdin(Stdio::null());
        let child = command.stdout(file).stderr(errors).spawn();
        let child = child.map_err(|error| {
            let program = command.get_program().display();
            format!("{program} could not be started: {error}")
        })?;
        Ok(Self {
            name: name.to_owned(),
            child,
            log,
            limit,
            left: Rc::clone(left),
            stop: Stop::default(),
        })
    }

    /// Without this a program goes on when the test is stopped. What installs or unpacks has to:
    /// half of its work could not be undone.
    pub(super) fn ends_with(mut self, stop: &Stop) -> Self {
        self.stop = Arc::clone(stop);
        self
    }

    pub(super) fn id(&self) -> u32 {
        self.child.id()
    }

    /// How it ended, or `None` while it runs.
    pub(super) fn ended(&mut self) -> Option<ExitStatus> {
        self.child.try_wait().ok().flatten()
    }

    /// Waits for its end.
    pub(super) fn wait(&mut self) -> Result<ExitStatus, String> {
        let status = self.until(|started| started.child.try_wait().transpose())?;
        status.map_err(|error| format!("`{}` was lost: {error}", self.name))
    }

    /// Waits for its end, and gives what it printed.
    pub(super) fn end(mut self) -> Result<String, String> {
        let status = self.wait()?;
        let text = self.printed();
        if status.success() {
            return Ok(text);
        }
        let last = text.lines().last().unwrap_or("it printed nothing");
        Err(format!("`{}` ended with {status}: {last}", self.name))
    }

    /// Waits until what it has printed passes `test`. `false` when it has ended without.
    pub(super) fn prints(&mut self, test: impl Fn(&str) -> bool) -> Result<bool, String> {
        self.until(|started| {
            // Asked first: what it printed before its end counts.
            let ended = !matches!(started.child.try_wait(), Ok(None));
            let printed = test(&started.printed());
            (printed || ended).then_some(printed)
        })
    }

    pub(super) fn printed(&self) -> String {
        let mut text = Vec::new();
        let _ = File::open(&self.log).and_then(|mut log| log.read_to_end(&mut text));
        String::from_utf8_lossy(&text).into_owned()
    }

    fn until<T>(&mut self, mut look: impl FnMut(&mut Self) -> Option<T>) -> Result<T, String> {
        // The clock is not read here, so only the pauses count.
        let mut left = self.limit;
        while !left.is_zero() && !self.left.get().is_zero() && !self.stop.load(SeqCst) {
            if let Some(found) = look(self) {
                return Ok(found);
            }
            thread::sleep(LOOK);
            left = left.saturating_sub(LOOK);
            self.left.set(self.left.get().saturating_sub(LOOK));
        }
        kill(&mut self.child);
        let gone = gone(&mut self.child, ENDING);
        let name = &self.name;
        let why = if self.stop.load(SeqCst) {
            format!("the test was stopped, and `{name}`")
        } else if self.left.get().is_zero() {
            format!("the whole test passed its limit, and `{name}`")
        } else {
            format!("`{name}` passed the limit of {:?} and", self.limit)
        };
        Err(broken_off(&why, self.id(), gone))
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        // Neither does anything once it has ended.
        kill(&mut self.child);
        gone(&mut self.child, ENDING);
    }
}

/// Ends the program of `SMOKE_PROCESS` and all that it has started, but not this script, which that
/// program can have started too. Windows knows a child only by the number of its parent, and gives
/// such a number again. So one that is older than its parent is none, and could be a program of the
/// user. Nor is one whose age nobody knows.
pub(super) const KILL: &str = "$query = \
    'SELECT ProcessId, ParentProcessId, CreationDate FROM Win32_Process'; \
    $all = @(Get-CimInstance -Query $query); \
    $found = @($all | Where-Object { $_.ProcessId -eq $env:SMOKE_PROCESS }); \
    for ($n = 0; $n -lt $found.Count; $n++) { $one = $found[$n]; \
    $found += @($all | Where-Object { $_.ParentProcessId -eq $one.ProcessId -and \
    $_.ProcessId -ne $PID -and $one.CreationDate -and $_.CreationDate -and \
    $_.CreationDate -ge $one.CreationDate }) }; \
    $found | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }";
/// How many looks that has: 30 seconds, since a busy machine is slow to start PowerShell.
pub(super) const KILLING: u32 = 300;

/// Kills a program that still runs, and on Windows all that it has started too: a web view or an
/// installer would go on there and hold the output of the CI step.
fn kill(child: &mut Child) {
    if cfg!(windows) && matches!(child.try_wait(), Ok(None)) {
        kill_tree(child.id());
    }
    let _ = child.kill();
}

/// On Windows only: `KILL` for the program with this id.
pub(super) fn kill_tree(id: u32) {
    let mut all = Command::new("powershell.exe");
    all.args(["-NoProfile", "-NonInteractive", "-Command", KILL]);
    all.env("SMOKE_PROCESS", id.to_string());
    // PowerShell 7 leaves its own modules here, which this one cannot load.
    all.env_remove("PSModulePath").stdin(Stdio::null());
    if let Ok(mut all) = all.stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        gone(&mut all, KILLING);
        let _ = all.kill();
    }
}

/// Whether the program has ended within so many looks. A killed one can live on: one that belongs
/// to another user, as `sudo` does, or one that waits for a disk that does not answer.
pub(super) fn gone(child: &mut Child, looks: u32) -> bool {
    comes_true(looks, || !matches!(child.try_wait(), Ok(None)))
}

/// Looks at most so many times, with the pause after each look that was in vain.
pub(super) fn comes_true(looks: u32, mut look: impl FnMut() -> bool) -> bool {
    (0..looks).any(|_| {
        let found = look();
        if !found {
            thread::sleep(LOOK);
        }
        found
    })
}

pub(super) fn broken_off(why: &str, id: u32, gone: bool) -> String {
    if gone {
        format!("{why} was ended as process {id}")
    } else {
        format!("{why} cannot be ended: process {id} still runs")
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::tests::Temp;

    #[test]
    fn a_program_that_does_not_die_is_not_waited_for_without_end() {
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        assert!(!gone(&mut child, 2));
        child.kill().unwrap();
        assert!(gone(&mut child, ENDING));
        assert!(gone(&mut child, 1));
    }

    #[test]
    fn a_program_does_not_outlive_its_value() {
        let temp = Temp::new("outlive");
        let limit = Duration::from_secs(60);
        let mut sleep = Command::new("sleep");
        sleep.arg("30");
        let left = Rc::new(Cell::new(limit));
        let mut started = Started::new("sleep", sleep, &temp.0, limit, &left).unwrap();
        assert_eq!(started.ended(), None);
        let id = started.id().to_string();
        let alive = || Command::new("kill").args(["-0", &id]).output().unwrap();
        assert!(alive().status.success());
        drop(started);
        assert!(!alive().status.success());
    }

    #[test]
    fn what_was_broken_off_is_said_with_what_became_of_it() {
        let why = "`x` passed the limit of 3s and";
        for (gone, said) in [
            (true, "was ended as process 7"),
            (false, "cannot be ended: process 7 still runs"),
        ] {
            assert_eq!(broken_off(why, 7, gone), format!("{why} {said}"));
        }
    }

    #[test]
    fn a_look_is_taken_again_until_it_finds_something_or_there_were_enough() {
        for (finds_at, looks, found) in [(1, 1, true), (3, 3, true), (4, 3, false)] {
            let mut taken = 0;
            let came = comes_true(3, || {
                taken += 1;
                taken == finds_at
            });
            assert_eq!((came, taken), (found, looks));
        }
    }
}
