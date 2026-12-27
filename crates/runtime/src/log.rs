//! The log file `logs/intellect.log` in the data directory (10 §1). It goes nowhere else
//! (REQ-SEC-007).
//!
//! The journal is the record. Nothing reads the log to decide or to recover, and a line that cannot
//! be written is lost, or cut short, without an error.

use intellect_core::time::{Clock, TsNs};
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::panic::{self, PanicHookInfo};
use std::path::PathBuf;
use std::sync::mpsc::sync_channel;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;
use storage::paths::DataDir;
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::time::FormatTime;

/// Sends the log lines of the whole process, from `INFO` up, to the file of this data directory.
///
/// The binary or the shell calls it once, before it starts the engine. The engine itself never
/// does. Each line is in the file when the call that logs it returns, so nothing has to end the
/// log.
///
/// The caller also logs a start of the engine that failed: only it knows whether it tries again.
pub fn start(dir: &DataDir, clock: Arc<dyn Clock>) -> Result<(), LogError> {
    let folder = dir.logs();
    fs::create_dir_all(&folder).map_err(|error| LogError::NotOpened(folder.clone(), error))?;
    let path = folder.join("intellect.log");
    let file = OpenOptions::new().append(true).create(true).open(&path);
    install(
        file.map_err(|error| LogError::NotOpened(path, error))?,
        clock,
    )
}

fn install(file: File, clock: Arc<dyn Clock>) -> Result<(), LogError> {
    let lines = tracing_subscriber::fmt()
        .with_timer(Time(clock))
        .with_writer(Arc::new(Lines(file)))
        // Else a failed write prints to standard error, and that panics when it fails too.
        .log_internal_errors(false)
        .finish();
    tracing::subscriber::set_global_default(lines).map_err(|_| LogError::AlreadyStarted)
}

/// The thread that writes the line of a crash.
const WRITER: &str = "crash-log";
/// How long a crash waits for its line. Without the wait the process could end before it is there.
const PATIENCE: Duration = Duration::from_secs(2);

/// From now on a crash of any thread is one line in the log and on standard error, in place of what
/// Rust writes by itself: the text of a panic can repeat any value, also a secret (REQ-SEC-003).
///
/// The binary or the shell calls it first. A crash before `start` is on standard error alone.
pub fn crashes() {
    panic::set_hook(Box::new(|crash| {
        let thread = thread::current();
        // The log itself has crashed, and it would do so again.
        if thread.name() == Some(WRITER) {
            return;
        }
        let line = described(thread.name(), crash);
        aside(thread::Builder::new().name(WRITER.to_owned()), move || {
            tracing::error!("{line}");
            // `eprintln` panics when nobody can read it.
            let _ = writeln!(io::stderr(), "{line}");
        });
    }));
}

/// The thread, the place in the source, and the text only when it stands in the source itself. One
/// that was put together when the program ran is left out.
fn described(thread: Option<&str>, crash: &PanicHookInfo<'_>) -> String {
    let thread = thread.map_or("a thread without a name".to_owned(), |name| {
        format!("the thread {name:?}")
    });
    let place = crash.location().map(ToString::to_string);
    let place = place.unwrap_or("an unknown place".to_owned());
    // Rust gives such a text this type. One with a value in it is a `String`.
    let text = crash.payload().downcast_ref::<&'static str>();
    let text = text.unwrap_or(&"its text is left out, because it can hold a secret");
    format!("a crash in {thread} at {place}: {text}")
}

/// Does the work on a thread of its own and waits for it, but not for ever: the log can be stuck,
/// and a second crash on the thread that crashes would end the process.
fn aside(thread: thread::Builder, work: impl Fn() + Clone + Send + 'static) {
    let (done, ended) = sync_channel::<()>(1);
    let there = work.clone();
    let begun = thread.spawn(move || {
        let _done = done;
        there();
    });
    match begun {
        // It sends nothing: its end closes the channel, also when it crashes.
        Ok(_) => drop(ended.recv_timeout(PATIENCE)),
        // The computer has no thread left, which can be the reason of the crash.
        Err(_) => work(),
    }
}

/// Writes each event as one line, in one write and without a buffer of its own.
struct Lines(File);

impl io::Write for &Lines {
    /// Takes a whole event, as `tracing-subscriber` hands it over: its text and a line break. No
    /// text can start a second line, because every control character in it is escaped.
    fn write(&mut self, event: &[u8]) -> io::Result<usize> {
        let text = String::from_utf8_lossy(event);
        let mut line = String::with_capacity(text.len());
        for char in text.strip_suffix('\n').unwrap_or(&text).chars() {
            // The last two are the line breaks of Unicode that are no control characters.
            if char.is_control() || matches!(char, '\u{2028}' | '\u{2029}') {
                line.extend(char.escape_default());
            } else {
                line.push(char);
            }
        }
        line.push('\n');
        (&self.0).write_all(line.as_bytes())?;
        Ok(event.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        (&self.0).flush()
    }
}

/// The session that is played. The log and the engine both belong to the whole process.
static PLAYED: Mutex<Option<&'static str>> = Mutex::new(None);

/// From now on each line says that it is of a played session, or none does. So nobody takes what an
/// invented day did for something that happened (33 §5).
pub(crate) fn mark(session: Option<&'static str>) {
    *PLAYED.lock().unwrap_or_else(PoisonError::into_inner) = session;
}

/// Writes the time of the injected clock in front of each line, and the mark behind it.
struct Time(Arc<dyn Clock>);

impl FormatTime for Time {
    fn format_time(&self, line: &mut Writer<'_>) -> fmt::Result {
        line.write_str(&utc(self.0.ts_ns()))?;
        let played = *PLAYED.lock().unwrap_or_else(PoisonError::into_inner);
        match played {
            Some(session) => write!(line, " [plays {session}]"),
            None => Ok(()),
        }
    }
}

/// ISO 8601 in UTC, which the `Z` says, with the nanoseconds of the journal.
fn utc(ts: TsNs) -> String {
    const SECOND: i64 = 1_000_000_000;
    let (seconds, ns) = (ts.0.div_euclid(SECOND), ts.0.rem_euclid(SECOND));
    let (days, second) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Years that start in March have the leap day at their end. The days count from 0000-03-01,
    // and the calendar repeats every 400 years, which are 146,097 days.
    let days = days + 719_468;
    let (era, day) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    // Five months from March on have 153 days, and so have the next five.
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let (next_year, month) = if month < 10 {
        (0, month + 3)
    } else {
        (1, month - 9)
    };
    let year = 400 * era + year + next_year;
    let (hour, minute, second) = (second / 3_600, second / 60 % 60, second % 60);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{ns:09}Z")
}

/// Why there is no log. The engine runs without one.
#[derive(Debug)]
pub enum LogError {
    /// The folder or the file cannot be created or opened.
    NotOpened(PathBuf, io::Error),
    /// The lines of this process go somewhere already.
    AlreadyStarted,
}

impl fmt::Display for LogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOpened(path, error) => {
                write!(f, "cannot open the log \"{}\": {error}", path.display())
            }
            Self::AlreadyStarted => f.write_str("this process has a log already"),
        }
    }
}

impl std::error::Error for LogError {}

/// The tests that need a log are in `tests/log.rs`: it belongs to a whole process.
#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::time::{MonoNs, VirtualClock};
    use std::path::Path;

    /// A fresh data directory under the system's temporary folder, removed at the end of the test.
    struct Temp(DataDir);

    impl Temp {
        fn new(test: &str) -> Self {
            let name = format!("intellect-log-{}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir(&dir).unwrap();
            Self(DataDir::open(Some(&dir)).unwrap())
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.0.path());
        }
    }

    #[test]
    fn a_log_that_cannot_be_opened_is_an_error_with_its_path() {
        let temp = Temp::new("closed");
        let logs = temp.0.logs();
        let not_opened = |expected: &Path| {
            let clock = VirtualClock::new(TsNs(0), MonoNs(0));
            let error = start(&temp.0, Arc::new(clock)).unwrap_err();
            let text = error.to_string();
            let LogError::NotOpened(path, cause) = error else {
                panic!("{error:?}");
            };
            assert_eq!(path, expected);
            let expected = format!("cannot open the log \"{}\": {cause}", path.display());
            assert_eq!(text, expected);
        };
        fs::write(&logs, "a file").unwrap();
        not_opened(&logs);
        fs::remove_file(&logs).unwrap();
        let file = logs.join("intellect.log");
        fs::create_dir_all(&file).unwrap();
        not_opened(&file);
        let text = "this process has a log already";
        assert_eq!(LogError::AlreadyStarted.to_string(), text);
    }

    #[test]
    fn a_crash_waits_for_its_line_and_has_one_also_when_no_thread_is_left() {
        let (told, lines) = sync_channel(1);
        let work = move || {
            thread::sleep(Duration::from_millis(100));
            told.send(thread::current().id()).unwrap();
        };
        // No computer has the memory for this one.
        aside(thread::Builder::new().stack_size(1 << 60), work.clone());
        assert_eq!(lines.try_recv(), Ok(thread::current().id()));
        aside(thread::Builder::new(), work);
        assert_ne!(lines.try_recv().unwrap(), thread::current().id());
    }

    #[test]
    fn a_time_is_written_in_utc_to_the_nanosecond() {
        // Computed outside this program.
        for (ts_ns, text) in [
            (-1, "1969-12-31T23:59:59.999999999Z"),
            (-2_203_891_200_000_000_000, "1900-03-01T00:00:00.000000000Z"),
            (1_735_689_599_123_456_789, "2024-12-31T23:59:59.123456789Z"),
            (i64::MIN, "1677-09-21T00:12:43.145224192Z"),
            (i64::MAX, "2262-04-11T23:47:16.854775807Z"),
        ] {
            assert_eq!(utc(TsNs(ts_ns)), text);
        }
        // Every day until the end of 2261, counted on by the lengths of the months.
        let mut midnight = 0;
        for year in 1970..2262 {
            let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
            let february = if leap { 29 } else { 28 };
            let lengths = [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
            for (month, length) in (1..).zip(lengths) {
                for day in 1..=length {
                    let text = format!("{year}-{month:02}-{day:02}T00:00:00.000000000Z");
                    assert_eq!(utc(TsNs(midnight)), text);
                    midnight += 86_400_000_000_000;
                }
            }
        }
    }
}
