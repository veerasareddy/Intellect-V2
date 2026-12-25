//! A program that the smoke test has started. None can hold the test up: each has a limit, all of
//! them together have one, and one that does not even die when it is killed is left behind.

use std::cell::Cell;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::rc::Rc;
use std::thread;
use std::time::Duration;

/// The pause between two looks.
pub(super) const LOOK: Duration = Duration::from_millis(100);
/// How many looks a killed program has to be gone.
const DYING: u32 = 50;

/// A program that runs. It is killed at the latest with this value.
pub(super) struct Started {
    name: String,
    child: Child,
    /// What it prints.
    log: PathBuf,
    limit: Duration,
    /// What the whole test has left, for this program and all others.
    left: Rc<Cell<Duration>>,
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
        })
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
        while !left.is_zero() && !self.left.get().is_zero() {
            if let Some(found) = look(self) {
                return Ok(found);
            }
            thread::sleep(LOOK);
            left = left.saturating_sub(LOOK);
            self.left.set(self.left.get().saturating_sub(LOOK));
        }
        let _ = self.child.kill();
        let gone = gone(&mut self.child, DYING);
        let limit = (!self.left.get().is_zero()).then_some(self.limit);
        Err(passed(&self.name, self.id(), limit, gone))
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        // Neither does anything once it has ended.
        let _ = self.child.kill();
        gone(&mut self.child, DYING);
    }
}

/// Whether the program has ended within so many looks. A killed one can live on: one that belongs
/// to another user, as `sudo` does, or one that waits for a disk that does not answer.
fn gone(child: &mut Child, looks: u32) -> bool {
    (0..looks).any(|_| {
        let gone = !matches!(child.try_wait(), Ok(None));
        if !gone {
            thread::sleep(LOOK);
        }
        gone
    })
}

/// `limit` is that of the program, or `None` when the whole test has passed its own.
fn passed(name: &str, id: u32, limit: Option<Duration>, gone: bool) -> String {
    let passed = match limit {
        Some(limit) => format!("`{name}` passed the limit of {limit:?} and"),
        None => format!("the whole test passed its limit, and `{name}`"),
    };
    if gone {
        format!("{passed} was ended as process {id}")
    } else {
        format!("{passed} cannot be ended: process {id} still runs")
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
        assert!(gone(&mut child, DYING));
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
    fn what_passed_a_limit_is_said_with_what_became_of_it() {
        let limit = Some(Duration::from_secs(3));
        for (limit, gone, said) in [
            (
                limit,
                true,
                "`x` passed the limit of 3s and was ended as process 7",
            ),
            (
                limit,
                false,
                "`x` passed the limit of 3s and cannot be ended: process 7 still runs",
            ),
            (
                None,
                true,
                "the whole test passed its limit, and `x` was ended as process 7",
            ),
        ] {
            assert_eq!(passed("x", 7, limit, gone), said);
        }
    }
}
