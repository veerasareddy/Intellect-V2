//! A damaged log of the database (10 §4, ADR-0056). The newest records lie in the write-ahead log
//! alone. SQLite reads it up to the first piece that is damaged, drops the rest without an error
//! and overwrites it with the next commit. So a start looks at the log before SQLite does.
//!
//! The form of the log is documented: <https://www.sqlite.org/fileformat2.html#walformat>. A head
//! of 32 bytes, then frames of 24 bytes and one page. The mark of a log, its two salts, is in its
//! head and in each of its frames, and changes when SQLite begins again at the start of the file:
//! the first salt then grows by one. Every checksum goes on from the one before it.

#[cfg(test)]
mod tests;

use super::{IntegrityError, is_surely_empty};
use crate::copy::{Partial, log_of, publish, sync_name};
use crate::instance::InstanceLock;
use crate::paths::DataDir;
use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// The time follows, and while the file is written `PART`.
const NAME: &str = "intellect-log_set-aside_";
const PART: &str = ".partial";

/// With checksums in the byte order of every processor that this app is built for. The other order
/// has another last bit, and SQLite cannot read such a head here either: its checksum is wrong.
const MAGIC: [u8; 4] = [0x37, 0x7f, 0x06, 0x82];
const HEAD: u64 = 32;
const FRAME_HEAD: u64 = 24;

/// Neither a file nor an error says that no log was damaged.
#[derive(Debug, Default)]
pub struct SetAside {
    /// The names of all logs that this start and earlier ones put aside, in any order. One that no
    /// record names is news.
    pub files: Vec<String>,
    /// The log of this start is damaged and could not be put aside.
    pub not_kept: Option<io::Error>,
}

/// Looks at the log of `intellect.db`, and copies it to a file of its own when it holds more than
/// SQLite will read. The log itself stays as it is. Whoever holds the lock calls this before
/// anything opens the database.
///
/// An error says that the log or the data directory cannot be read.
pub fn set_aside(dir: &DataDir, lock: &InstanceLock) -> Result<SetAside, IntegrityError> {
    looks(dir, lock).map_err(IntegrityError::Log)
}
fn looks(dir: &DataDir, _lock: &InstanceLock) -> io::Result<SetAside> {
    let live = dir.intellect_db();
    // This is a first start, or one that is refused and leaves every file as it was.
    if is_surely_empty(&live) {
        return Ok(SetAside::default());
    }
    for name in names(dir)?.iter().filter(|name| name.ends_with(PART)) {
        // One that stays is in nobody's way: only a log of the same time would have its name.
        let _ = fs::remove_file(dir.path().join(name));
    }
    let log = log_of(&live, "-wal");
    let is_damaged = match File::open(&log) {
        Ok(log) => holds_more(&mut BufReader::new(log))?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(error),
    };
    let not_kept = if is_damaged {
        keep(dir, &log).err()
    } else {
        None
    };
    let mut files = names(dir)?;
    files.retain(|name| !name.ends_with(PART));
    Ok(SetAside { files, not_kept })
}

fn names(dir: &DataDir) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir.path())? {
        names.extend(entry?.file_name().into_string());
    }
    names.retain(|name| name.starts_with(NAME));
    Ok(names)
}

/// Copies the log. Its name says when the log was last written. So a start that ended before it
/// wrote anything has left the file of the same log, and there is no second one.
fn keep(dir: &DataDir, log: &Path) -> io::Result<()> {
    let mut log = File::open(log)?;
    let of_log = log.metadata()?;
    let name = format!("{NAME}{}", utc(of_log.modified()?));
    let to = dir.path().join(name);
    if fs::metadata(&to).is_ok_and(|kept| kept.len() == of_log.len()) {
        // That start can have ended before the name was on the disk.
        return sync_name(&to);
    }
    let partial = Partial::of(&to);
    io::copy(&mut log, &mut File::create_new(&partial.0)?)?;
    publish(partial, &to)
}

/// Whether the log holds more than SQLite reads of it: its head cannot be read, a frame with its
/// mark is at or behind the first one that does not count for SQLite, or a frame is of the round
/// after the head, whose own head the disk has lost (ADR-0057). A frame with another mark is a rest
/// of an earlier log.
///
/// Whole frames at the end without their commit are no damage. They were never confirmed.
fn holds_more(log: &mut impl Read) -> io::Result<bool> {
    let mut bytes = Vec::new();
    log.by_ref().take(HEAD).read_to_end(&mut bytes)?;
    let Some(head) = Head::of(&bytes) else {
        // A log that ends with its head, or earlier, has never held anything.
        return Ok(log.read(&mut [0])? > 0);
    };
    let (mut sum, mut counts) = (head.sum, true);
    loop {
        bytes.clear();
        let frame = FRAME_HEAD + head.page;
        let is_whole = log.by_ref().take(frame).read_to_end(&mut bytes)? as u64 == frame;
        let has_mark = bytes.get(8..16) == Some(&head.mark[..]);
        let is_of_the_next_round = bytes.get(8..12) == Some(&head.next[..]);
        if counts {
            sum = checksum(sum, bytes.get(..8).unwrap_or_default());
            sum = checksum(sum, bytes.get(24..).unwrap_or_default());
            let has_page = bytes.get(..4) != Some(&[0; 4]);
            counts = is_whole && has_mark && has_page && is_stored(sum, bytes.get(16..24));
        }
        if !counts && has_mark || is_of_the_next_round {
            return Ok(true);
        }
        if !is_whole {
            return Ok(false);
        }
    }
}

struct Head {
    /// The size of a page.
    page: u64,
    mark: [u8; 8],
    /// The first salt of the round after this one.
    next: [u8; 4],
    sum: [u32; 2],
}

impl Head {
    /// `None` when SQLite would take the log for an empty one.
    fn of(bytes: &[u8]) -> Option<Self> {
        let sum = checksum([0; 2], bytes.get(..24)?);
        if !bytes.starts_with(&MAGIC) || !is_stored(sum, bytes.get(24..)) {
            return None;
        }
        let page = u32::from_be_bytes(bytes.get(8..12)?.try_into().ok()?);
        let mark: [u8; 8] = bytes.get(16..24)?.try_into().ok()?;
        let salt = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
        let next = salt.wrapping_add(1).to_be_bytes();
        let page = page.into();
        Some(Self {
            page,
            mark,
            next,
            sum,
        })
    }
}

/// Goes on from `sum` over these bytes, eight at a time.
fn checksum([mut first, mut second]: [u32; 2], bytes: &[u8]) -> [u32; 2] {
    let (words, _) = bytes.as_chunks::<4>();
    let (pairs, _) = words.as_chunks::<2>();
    for [one, two] in pairs {
        let (one, two) = (u32::from_le_bytes(*one), u32::from_le_bytes(*two));
        first = first.wrapping_add(one).wrapping_add(second);
        second = second.wrapping_add(two).wrapping_add(first);
    }
    [first, second]
}

fn is_stored(sum: [u32; 2], bytes: Option<&[u8]>) -> bool {
    bytes == Some(sum.map(u32::to_be_bytes).as_flattened())
}

/// `2026-12-26T14-54-03.123456789Z`. A name on Windows has no colon.
fn utc(time: SystemTime) -> String {
    let since = time.duration_since(UNIX_EPOCH);
    let ns = since.map_or_else(
        |before| 0_i128.saturating_sub_unsigned(before.duration().as_nanos()),
        |after| 0_i128.saturating_add_unsigned(after.as_nanos()),
    );
    let (seconds, ns) = (ns.div_euclid(1_000_000_000), ns.rem_euclid(1_000_000_000));
    let (days, second) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Counted from 1 March of the year 0, so a leap day is the last day of its year.
    let days = days + 719_468;
    let (era, day) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let (month, next) = if month < 10 {
        (month + 3, 0)
    } else {
        (month - 9, 1)
    };
    let year = era * 400 + year + next;
    let (hour, minute, second) = (second / 3_600, second / 60 % 60, second % 60);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}-{minute:02}-{second:02}.{ns:09}Z")
}
