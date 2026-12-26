//! The day of a run and its folder among the temporary files of the system (33 §5, point 2).
//! Nothing of a run stands in the data directory of the owner.

use adapters::replay::text::{self, TextError};
use intellect_core::id::PayloadHash;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::{env, fmt, fs, io, process};
use storage::market_db::{MarketDb, MarketDbError};
use storage::paths::BUILD;
use storage::recording::{RecordedDay, RecordingError, read_day, write_day};
use trading::signal::eval::CatalogueError;

/// The folder of a run. It is gone when this is dropped.
#[derive(Debug)]
pub(super) struct Scratch(PathBuf);

impl Scratch {
    /// Makes the `folder` that `place` gave for this data directory. What earlier runs on it left
    /// behind goes first.
    ///
    /// The lock on the directory is free as soon as the core has ended, so a thread of an earlier
    /// run may still write in its folder. A second start is safe all the same: the new run has a
    /// folder of its own, and nobody reads the old one. The old thread fails then, or it writes to
    /// files that have no name any more.
    pub(super) fn new(data: &Path, folder: PathBuf) -> io::Result<Self> {
        if let Err(error) = remove_all(&name(data)) {
            tracing::warn!("the folder of an earlier run stays: {error}");
        }
        fs::create_dir(&folder)?;
        Ok(Self(folder))
    }

    pub(super) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(error) = remove(&self.0) {
            // The next start removes it.
            tracing::warn!("the folder of the run is left behind: {error}");
        }
    }
}

/// Where a new run on this data directory has its folder. No two have the same one, because a run
/// that did not end in time still writes in its own.
pub(super) fn place(data: &Path) -> PathBuf {
    static RUNS: AtomicU64 = AtomicU64::new(0);
    let (process, run) = (process::id(), RUNS.fetch_add(1, Ordering::Relaxed));
    env::temp_dir().join(format!("{}-{process}-{run}", name(data)))
}

/// What the folders of all runs on this data directory begin with.
pub(super) fn name(data: &Path) -> String {
    let hash = PayloadHash::of(data.as_os_str().as_encoded_bytes());
    let hash = hash.as_bytes().iter().map(|byte| format!("{byte:02x}"));
    format!("intellect-run-{}", hash.collect::<String>())
}

/// One that cannot be removed keeps none of the others. The error is the first one.
fn remove_all(name: &str) -> io::Result<()> {
    let mut removed = Ok(());
    for entry in fs::read_dir(env::temp_dir())? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with(name) {
            removed = removed.and(remove(&entry.path()));
        }
    }
    removed
}

fn remove(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}

/// Writes the day of a session file as the recorder does, and gives it as it is read from there,
/// with the empty bar store of the run. So the day that is played is one that a replay can read.
/// `None`: `is_over` said before a long step that nobody needs the day any more.
pub(super) fn open(
    scratch: &Scratch,
    text: &str,
    is_over: impl Fn() -> bool,
) -> Result<Option<(RecordedDay, MarketDb)>, DayError> {
    let session = text::read(text).map_err(DayError::Text)?;
    let day = RecordedDay {
        date: session.date,
        declared: session.declared,
        app_version: BUILD.unwrap_or("unknown").to_owned(),
        messages: session.messages,
    };
    let recordings = scratch.path().join("recordings");
    if is_over() {
        return Ok(None);
    }
    write_day(&recordings, &day).map_err(DayError::Recording)?;
    if is_over() {
        return Ok(None);
    }
    let day = read_day(&recordings, day.date).map_err(DayError::Recording)?;
    let store = MarketDb::open_scratch(&scratch.path().join("market.db"));
    Ok(Some((day, store.map_err(DayError::Store)?)))
}

/// Why there is no market data in this run.
#[derive(Debug)]
pub(super) enum DayError {
    /// The folder of the run could not be made.
    Folder(io::Error),
    Text(TextError),
    Recording(RecordingError),
    Store(MarketDbError),
    /// How many bars the conditions need is not known.
    Catalogue(CatalogueError),
}

impl fmt::Display for DayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Folder(error) => write!(f, "the folder of the run cannot be made: {error}"),
            Self::Text(error) => write!(f, "the session file cannot be read: {error}"),
            Self::Recording(error) => write!(f, "the recording of the day failed: {error}"),
            Self::Store(error) => write!(f, "the bar store of the run cannot be opened: {error}"),
            Self::Catalogue(error) => write!(f, "the conditions cannot be read: {error}"),
        }
    }
}

impl std::error::Error for DayError {}
