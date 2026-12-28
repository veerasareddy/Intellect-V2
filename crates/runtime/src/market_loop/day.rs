//! The day of a run and its folder among the temporary files of the system (33 §5, point 2).
//! Nothing of a run stands in the data directory of the owner.

use crate::player::Load;
use adapters::replay::text::{self, TextError};
use intellect_core::id::{CommandId, IdempotencyKey, PayloadHash, canonical_text};
use intellect_core::time::{MonoNs, TsNs, VirtualClock};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, UNIX_EPOCH};
use std::{env, fmt, fs, io, process};
use storage::market_db::{MarketDb, MarketDbError};
use storage::paths::BUILD;
use storage::recording::{RecordedDay, RecordingError, read_day, write_day};
use trading::signal::eval::{Catalogue, CatalogueError};
use uuid::Uuid;

/// How long the word of a LOAD is good. The new process waits 30 s at most for the old one.
const WORD: Duration = Duration::from_secs(300);

/// The folder of a run. It is gone when this is dropped.
#[derive(Debug)]
pub(crate) struct Scratch(PathBuf);

impl Scratch {
    /// Makes the folder of a new run on this data directory. Nobody else on this computer can look
    /// into it: the owner's database is copied there for a moment. No two runs have the same one,
    /// because one that did not end in time still writes in its own.
    pub(crate) fn new(data: &Path) -> io::Result<Self> {
        static RUNS: AtomicU64 = AtomicU64::new(0);
        let (process, run) = (process::id(), RUNS.fetch_add(1, Ordering::Relaxed));
        let folder = env::temp_dir().join(format!("{}-{process}-{run}", name(data)));
        make_own(&folder)?;
        Ok(Self(folder))
    }

    pub(crate) fn path(&self) -> &Path {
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

#[cfg(unix)]
fn make_own(folder: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(folder)
}

/// On Windows the temporary files of a person are theirs alone.
#[cfg(not(unix))]
fn make_own(folder: &Path) -> io::Result<()> {
    fs::create_dir(folder)
}

/// Removes what earlier runs on this data directory left behind. Every start calls it, because a
/// process that was killed could not.
///
/// The lock on the directory is free as soon as the core has ended, so a thread of an earlier run
/// may still write in its folder. That is safe all the same: nobody reads it any more, and a new
/// run has a folder of its own. The old thread fails then, or it writes to files that have no name.
pub(crate) fn clear(data: &Path) {
    if let Err(error) = remove_all(&name(data)) {
        tracing::warn!("the folder of an earlier run stays: {error}");
    }
}

/// Leaves word for the next process that the owner has asked for this: an empty folder. Its name
/// has only the hash, because what was loaded is stored nowhere (33 §5, point 1).
pub(crate) fn ask(data: &Path, load: &Load) -> io::Result<()> {
    make_own(&asked(data, load))
}

/// Takes the word back. The folder of a run stays, because one may be under way.
pub(crate) fn takes_back(data: &Path) {
    if let Err(error) = remove_all(&format!("{}-asked-", name(data))) {
        tracing::warn!("the word of a LOAD stays: {error}");
    }
}

/// Whether the process before this one has just left that word. It is good for one start, because
/// this takes it away, and so does `clear`. A folder with something in it is none.
pub(crate) fn was_asked(data: &Path, load: &Load, now: TsNs) -> bool {
    takes(&asked(data, load), now)
}

/// Leaves word for the next process that the owner has ended the halt of a start that failed. The
/// name of the folder has the command and its key, for the record of it.
pub(crate) fn ask_to_resume(
    data: &Path,
    command: CommandId,
    key: IdempotencyKey,
) -> io::Result<()> {
    let command = canonical_text(command.as_bytes());
    let folder = format!("{}{command}_{key}", resumes(data));
    match make_own(&env::temp_dir().join(folder)) {
        // The same command once more.
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        made => made,
    }
}

/// That word, when the process before this one has just left it. It is good for one start, as that
/// of a LOAD is.
pub(crate) fn was_asked_to_resume(data: &Path, now: TsNs) -> Option<(CommandId, IdempotencyKey)> {
    let begins = resumes(data);
    let folders = fs::read_dir(env::temp_dir()).ok()?.flatten();
    let mut words = folders.filter_map(|entry| {
        let name = entry.file_name();
        let (command, key) = name.to_str()?.strip_prefix(&begins)?.split_once('_')?;
        let command = Uuid::try_parse(command).ok()?;
        let command = CommandId::from_bytes(*command.as_bytes()).ok()?;
        Some((entry.path(), (command, key.parse().ok()?)))
    });
    let (folder, word) = words.next()?;
    takes(&folder, now).then_some(word)
}

fn resumes(data: &Path) -> String {
    format!("{}-resumes-", name(data))
}

/// Takes a word away. Whether it was there, and not older than it may be.
fn takes(folder: &Path, now: TsNs) -> bool {
    let made = fs::metadata(folder).and_then(|folder| folder.modified());
    let made = made.map(|made| made.duration_since(UNIX_EPOCH).unwrap_or_default());
    // As numbers, because the time of Windows has steps of 100 ns. A clock that was set back makes
    // no word old.
    let now = Duration::from_nanos(now.0.try_into().unwrap_or(0));
    let is_new = made.is_ok_and(|made| now.saturating_sub(made) <= WORD);
    fs::remove_dir(folder).is_ok() && is_new
}

/// Another build can write the values in another way. It plays nothing then.
fn asked(data: &Path, load: &Load) -> PathBuf {
    let load = hash(format!("{load:?}").as_bytes());
    env::temp_dir().join(format!("{}-asked-{load}", name(data)))
}

/// What the folders of all runs on this data directory begin with.
pub(crate) fn name(data: &Path) -> String {
    format!(
        "intellect-run-{}",
        hash(data.as_os_str().as_encoded_bytes())
    )
}

fn hash(bytes: &[u8]) -> String {
    let hash = PayloadHash::of(bytes);
    let hash = hash.as_bytes().iter().map(|byte| format!("{byte:02x}"));
    hash.collect()
}

/// One that cannot be removed keeps none of the others. The error is the first one.
fn remove_all(name: &str) -> io::Result<()> {
    let mut removed = Ok(());
    for entry in fs::read_dir(env::temp_dir())? {
        let entry = entry?;
        let is_named_so = entry.file_name().to_string_lossy().starts_with(name);
        // Every run and every word is a folder, so a file of such a name is somebody else's.
        if is_named_so && !entry.file_type()?.is_file() {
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

/// The bar store of a run. It closes before the folder goes, whoever drops what first: Windows
/// removes no folder in which a database is open.
pub(crate) struct Bars {
    pub(crate) db: MarketDb,
    pub(crate) folder: Arc<Scratch>,
}

/// Writes the day of a session file as the recorder does, and gives it as it is read from there,
/// with the empty bar store of the run. So the day that is played is one that a replay can read.
pub(crate) fn open(scratch: &Arc<Scratch>, text: &str) -> Result<(RecordedDay, Bars), DayError> {
    let session = text::read(text).map_err(DayError::Text)?;
    let day = RecordedDay {
        date: session.date,
        declared: session.declared,
        app_version: BUILD.unwrap_or("unknown").to_owned(),
        messages: session.messages,
    };
    let recordings = scratch.path().join("recordings");
    write_day(&recordings, &day).map_err(DayError::Recording)?;
    let day = read_day(&recordings, day.date).map_err(DayError::Recording)?;
    let db = MarketDb::open_scratch(&scratch.path().join("market.db"));
    let bars = Bars {
        db: db.map_err(DayError::Store)?,
        folder: Arc::clone(scratch),
    };
    Ok((day, bars))
}

/// A day before its first moment, with what it is played with.
pub(crate) struct ToPlay {
    pub(crate) folder: Arc<Scratch>,
    /// It stands at the first moment of the day.
    pub(crate) time: Arc<VirtualClock>,
    pub(crate) day: RecordedDay,
    /// Its conditions say how many bars are kept.
    pub(crate) catalogue: Catalogue,
}

impl ToPlay {
    pub(crate) fn open(folder: Arc<Scratch>, text: &str) -> Result<(Self, Bars), DayError> {
        let (day, bars) = open(&folder, text)?;
        let begin = day.messages.first().map(|message| message.recv_ts);
        let day = Self {
            folder,
            time: Arc::new(VirtualClock::new(begin.unwrap_or(TsNs(0)), MonoNs(0))),
            day,
            catalogue: Catalogue::shipped().map_err(DayError::Catalogue)?,
        };
        Ok((day, bars))
    }
}

/// Why a day cannot be played.
#[derive(Debug)]
pub(crate) enum DayError {
    Text(TextError),
    Recording(RecordingError),
    Store(MarketDbError),
    /// How many bars the conditions need is not known.
    Catalogue(CatalogueError),
}

impl fmt::Display for DayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(error) => write!(f, "the session file cannot be read: {error}"),
            Self::Recording(error) => write!(f, "the recording of the day failed: {error}"),
            Self::Store(error) => write!(f, "the bar store of the run cannot be opened: {error}"),
            Self::Catalogue(error) => write!(f, "the conditions cannot be read: {error}"),
        }
    }
}

impl std::error::Error for DayError {}
