//! The update by hand: what a start does with the `intellect.db` that another build left (08
//! §Update by hand; 10 §5, §10; 25 §5).
//!
//! Until this build's version is journaled, `intellect.db` is either the file that the earlier
//! build left or the migrated one, and a copy of the first lies in `backups/`. The file has no
//! write-ahead log while it is migrated or replaced, so its name alone stands for all of it.

#[cfg(test)]
mod tests;

use super::{IntegrityError, check, check_file, connection, is_surely_empty};
use crate::copy::{CopyError, Partial, copy_pages, log_of, replace, sync_name};
use crate::instance::InstanceLock;
use crate::open::{MAIN, OpenError, migrate, without_log};
use crate::paths::DataDir;
use crate::read::Reader;
use crate::rebuild::{self, RebuildError, rebuild};
use intellect_core::event::{EventType, Stream, UpdateStateChanged};
use intellect_core::id::canonical_text;
use rusqlite::{OptionalExtension, params};
use rusqlite_migration::M;
use std::error::Error;
use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// How many copies stay when none is needed any more (10 §5).
const KEPT: usize = 2;

/// Stands in the name of a copy for a build without a name.
const UNKNOWN: &str = "unknown";

/// Brings `intellect.db` to this build, or leaves the data as it was. Whoever holds the lock calls
/// it before anything else opens the file.
///
/// `build` is `None` when this build does not know its name. It is then checked at every start.
/// `settings` tries whether the stored settings can be brought over to this build. `updates` hears
/// that the data is copied and migrated from now on, which only an older schema needs.
///
/// `true` says that the build is new to this database: its version has to be journaled, at its
/// place in the order of 04 §6 step 1. Until that is durable, the next start comes here again.
pub fn open<E: Error + Send + Sync + 'static>(
    dir: &DataDir,
    _lock: &InstanceLock,
    build: Option<&str>,
    settings: impl FnOnce(&mut Reader) -> Result<(), E>,
    updates: &dyn Fn(),
) -> Result<bool, UpdateError> {
    let update = Update {
        dir,
        build,
        migrations: &MAIN,
        before: &|step| {
            // The first step of the copy.
            if step == Step::MakeFolder {
                updates();
            }
            Ok(())
        },
    };
    update.run(settings)
}

/// What is about to happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    MakeFolder,
    Copy,
    /// The next pages, or the end of the copy.
    CopyMore,
    CheckCopy,
    NameCopy,
    Migrate,
    Check,
    Rebuild,
    TrySettings,
    EndLog,
    CopyBack,
    CheckBack,
    PutBack,
    RemoveOld,
}

struct Update<'a> {
    dir: &'a DataDir,
    build: Option<&'a str>,
    migrations: &'a [M<'a>],
    /// Asked before each step. A test ends the process here, or gives the error of a full disk.
    before: &'a dyn Fn(Step) -> io::Result<()>,
}

/// What `intellect.db` says about itself.
struct Found {
    /// The version of its schema.
    version: usize,
    /// The `seq` of the last record of a build that was new here, 0 without one.
    last_build_seq: u64,
    /// The journal holds the record of this build.
    is_known: bool,
    /// The last build that was new here.
    installed: Option<String>,
}

/// A copy from before a migration. Its name says all of this, so nobody has to open it.
struct Copy {
    path: PathBuf,
    /// The version of its schema.
    version: usize,
    /// Its last record.
    seq: u64,
    /// The build that made it.
    build: String,
}

impl Update<'_> {
    fn run<E: Error + Send + Sync + 'static>(
        &self,
        settings: impl FnOnce(&mut Reader) -> Result<(), E>,
    ) -> Result<bool, UpdateError> {
        let Some(found) = self.look().map_err(|error| self.not_opened(error))? else {
            return match self.missing() {
                Some(error) => Err(error),
                None => Ok(self.build.is_some()),
            };
        };
        let latest = self.migrations.len();
        if found.version > latest {
            let needed = self.build_needed_by(&found);
            return Err(UpdateError::Refused { needed });
        }
        self.clear();
        let sound = check(self.dir);
        if found.is_known && found.version == latest {
            sound.map_err(UpdateError::Integrity)?;
            self.remove_old_copies(&found);
            return Ok(false);
        }
        let positions = self.open_positions();
        let sound = sound.map_err(Cause::Integrity);
        let (checked, is_migrated) = if found.version < latest {
            self.bring_over(&found, sound, settings)
        } else {
            (sound.and_then(|()| self.accept(settings)), true)
        };
        let Err(cause) = checked else {
            return Ok(self.build.is_some() && !found.is_known);
        };
        let cause = Box::new(cause);
        let undone = if is_migrated {
            self.undo(&found)
        } else {
            Ok(())
        };
        Err(match undone {
            Ok(()) => UpdateError::NotUpdated {
                cause,
                earlier: found.installed,
                positions,
            },
            Err((copy, why)) => UpdateError::NotPutBack {
                cause,
                copy,
                why,
                positions,
            },
        })
    }

    /// What the trades hold of each contract and what the broker reported last. Both numbers when
    /// they differ, because nothing here says which is right. `None` when the file does not tell.
    fn open_positions(&self) -> Option<Vec<String>> {
        let db = connection(&self.dir.intellect_db()).ok()?;
        // No build before the one that made this table could trade.
        let sql = "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE name = 'allocations')";
        if !db.query_row(sql, [], |row| row.get(0)).ok()? {
            return Some(Vec::new());
        }
        let sql = "WITH shares AS (SELECT exposure_key, sum(open_qty) AS held FROM allocations \
                                   GROUP BY exposure_key) \
                   SELECT exposure_key, held, broker_qty \
                   FROM shares FULL JOIN broker_positions USING (exposure_key) \
                   WHERE held <> 0 OR broker_qty <> 0 ORDER BY exposure_key";
        let mut query = db.prepare(sql).ok()?;
        let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)));
        let positions = rows.ok()?.map(|row| {
            let (exposure, held, reported): (String, Option<i64>, Option<i64>) = row.ok()?;
            // The third part is the number of the account, which is not for a message.
            let mut parts = exposure.splitn(4, ':');
            let (venue, environment) = (parts.next()?, parts.next()?);
            let contract = format!("{} at {venue} ({environment})", parts.nth(1)?);
            Some(match (held, reported) {
                (Some(held), Some(reported)) if held != reported => format!(
                    "{contract}: {held} in your trades, {reported} in the broker's last report"
                ),
                (held, reported) => format!("{} of {contract}", held.or(reported)?),
            })
        });
        positions.collect()
    }

    /// A file of an older schema: COPYING, MIGRATING and CHECKING. With the result comes whether
    /// the file may be another one than before.
    fn bring_over<E: Error + Send + Sync + 'static>(
        &self,
        found: &Found,
        sound: Result<(), Cause>,
        settings: impl FnOnce(&mut Reader) -> Result<(), E>,
    ) -> (Result<(), Cause>, bool) {
        if let Err(cause) = sound.and_then(|()| self.copy(found)) {
            return (Err(cause), false);
        }
        let checked = self.migrate().and_then(|()| self.accept(settings));
        // A transaction that failed changed nothing, and a full disk may have no room to put the
        // same data back.
        let now = self.look().ok().flatten();
        let is_as_it_was = now.is_some_and(|now| now.version == found.version);
        (checked, !is_as_it_was)
    }

    fn not_opened(&self, error: OpenError) -> UpdateError {
        let newest = self.copies().ok().and_then(|mut copies| copies.pop());
        UpdateError::NotOpened {
            live: self.dir.intellect_db(),
            error: Box::new(error),
            copy: newest.map(|copy| copy.path),
        }
    }

    /// Without a database this is a first start only when it is sure that there is no copy of one
    /// and that it has left no log.
    fn missing(&self) -> Option<UpdateError> {
        let live = self.dir.intellect_db();
        let journal = Some(log_of(&live, "-journal"));
        let journal = journal.filter(|journal| !is_of_a_first_start(journal));
        let logs = [Some(log_of(&live, "-wal")), journal];
        // The log of a file with something in it was read together with it.
        let is_left = |log: &PathBuf| is_surely_empty(&live) && !is_surely_empty(log);
        let log = logs.into_iter().flatten().find(is_left);
        let copies = self.copies();
        let copy = copies.map(|mut copies| copies.pop().map(|copy| Newest::of(copy.path)));
        if log.is_none() && matches!(copy, Ok(None)) {
            return None;
        }
        Some(UpdateError::Missing {
            live,
            log,
            copy: Box::new(copy),
        })
    }

    fn at(&self, step: Step, path: &Path) -> Result<(), Cause> {
        (self.before)(step).map_err(|error| not_written(path, error))
    }

    /// `None` when there is no file, or one in which nothing was ever made. It changes nothing:
    /// only a migration that was cut short is taken back, by SQLite itself.
    fn look(&self) -> Result<Option<Found>, OpenError> {
        let path = self.dir.intellect_db();
        // SQLite deletes the log of an empty file when it opens it.
        if is_surely_empty(&path) {
            return Ok(None);
        }
        let db = connection(&path)?;
        let version = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        let sql = "SELECT EXISTS (SELECT 1 FROM sqlite_schema)";
        if version == 0 && !db.query_row(sql, [], |row| row.get(0))? {
            return Ok(None);
        }
        // Every version of the schema has these columns of the journal (10 §10).
        let sql = "SELECT seq FROM journal WHERE stream = ?1 AND type = ?2 \
                   ORDER BY stream_seq DESC LIMIT 1";
        let kind = EventType::UpdateStateChanged.number();
        let last = db.query_row(sql, params![Stream::System.full_text(), kind], |row| {
            row.get(0)
        });
        let sql = "SELECT EXISTS (SELECT 1 FROM journal WHERE idempotency_key = ?1)";
        let is_known = |build: &str| {
            let key = UpdateStateChanged::installed_key(build);
            db.query_row(sql, [key.as_bytes()], |row| row.get(0))
        };
        // The first schema has no such table.
        let installed = "SELECT installed_build FROM update_state";
        Ok(Some(Found {
            version,
            last_build_seq: last.optional()?.unwrap_or(0),
            is_known: self.build.map_or(Ok(false), is_known)?,
            installed: db.query_row(installed, [], |row| row.get(0)).ok(),
        }))
    }

    /// `None` when nothing says it. A build that migrated the file and has not journaled its
    /// version yet is named by its copy alone.
    fn build_needed_by(&self, found: &Found) -> Option<String> {
        let copies = self.copies_before(found.version, found.last_build_seq);
        let needed = match copies.ok().and_then(|mut copies| copies.pop()) {
            Some(copy) => Some(copy.build),
            None => found.installed.clone(),
        };
        needed.filter(|build| build != UNKNOWN && Some(build.as_str()) != self.build)
    }

    /// Removes what a start that did not come to its end left half written.
    fn clear(&self) {
        drop(self.partial_copy());
        drop(Partial::of(&self.dir.intellect_db()));
        drop(self.rebuilt());
    }

    fn partial_copy(&self) -> Partial {
        Partial::of(&self.dir.backups().join("before-update"))
    }

    fn rebuilt(&self) -> Partial {
        Partial(self.dir.path().join(rebuild::FILE))
    }

    /// COPYING. The copy gets its name when it is on the disk and has passed its check. It takes
    /// the place of one of the same name, which holds the same records.
    fn copy(&self, found: &Found) -> Result<(), Cause> {
        let folder = self.dir.backups();
        self.at(Step::MakeFolder, &folder)?;
        fs::create_dir_all(&folder)
            .and_then(|()| sync_name(&folder))
            .map_err(|error| not_written(&folder, error))?;

        let partial = self.partial_copy();
        self.at(Step::Copy, &partial.0)?;
        let more = |_| drop((self.before)(Step::CopyMore));
        let seq = copy_pages(&self.dir.intellect_db(), &partial.0, more)
            .map_err(|error| Cause::Copy(CopyError::Sqlite(error)))?;
        self.at(Step::CheckCopy, &partial.0)?;
        check_file(&partial.0).map_err(Cause::CopyDamaged)?;

        let (version, build) = (found.version, self.build.unwrap_or(UNKNOWN));
        let name = format!("before-update_schema-{version}_seq-{seq}_by-{build}.db");
        let copy = folder.join(name);
        self.at(Step::NameCopy, &copy)?;
        replace(&partial.0, &copy).map_err(|error| not_written(&copy, error))
    }

    /// MIGRATING, and the first half of CHECKING.
    fn migrate(&self) -> Result<(), Cause> {
        let live = self.dir.intellect_db();
        self.at(Step::Migrate, &live)?;
        migrate(&live, self.migrations).map_err(Cause::Database)?;
        self.at(Step::Check, &live)?;
        check(self.dir).map_err(Cause::Integrity)
    }

    /// CHECKING, on a file that passed its integrity check: the journal is read to its end, every
    /// projection is what the journal gives, and the settings fit.
    fn accept<E: Error + Send + Sync + 'static>(
        &self,
        settings: impl FnOnce(&mut Reader) -> Result<(), E>,
    ) -> Result<(), Cause> {
        let file = self.rebuilt();
        self.at(Step::Rebuild, &file.0)?;
        let rebuilt = rebuild(self.dir, self.dir.path()).map_err(Cause::Rebuild)?;
        let mut tables = rebuilt.tables.into_iter();
        if let Some(other) = tables.find(|table| !table.are_equal()) {
            return Err(Cause::OtherRows(other.table));
        }
        drop(file);
        self.at(Step::TrySettings, &self.dir.intellect_db())?;
        let mut reader = Reader::open(self.dir).map_err(Cause::Database)?;
        settings(&mut reader).map_err(|error| Cause::Settings(Box::new(error)))
    }

    /// Puts the data from before the last migration back, if no build has journaled its version
    /// since. It is of the schema that this start found, or of an older one: a later build can have
    /// left a copy of a newer schema. Only a copy that ends at the last record of the file goes back:
    /// any other file can hold records that the copy lacks. With an error comes the copy that stays.
    fn undo(&self, found: &Found) -> Result<(), (PathBuf, Box<NotBack>)> {
        let newer = self.migrations.len().min(found.version + 1);
        let copies = self.copies_before(newer, found.last_build_seq);
        let copies =
            copies.map_err(|error| (self.dir.backups(), Box::new(NotBack::Failed(error))))?;
        let Some(newest) = copies.last() else {
            return Ok(());
        };
        let live = self.dir.intellect_db();
        let last = match LastRecord::of(&live) {
            Ok(last) => last,
            Err(error) => {
                let why = NotBack::NotRead { live, error };
                return Err((newest.path.clone(), Box::new(why)));
            }
        };
        let mut failed = None;
        for copy in copies.iter().rev().filter(|copy| copy.seq == last.seq) {
            let back = match LastRecord::of(&copy.path) {
                Ok(copied) if copied == last => self.put_back(&copy.path),
                Ok(_) => continue,
                Err(error) => Err(Cause::CopyDamaged(IntegrityError::Open(error))),
            };
            match back {
                Ok(()) => return Ok(()),
                // The first one is the data from before this update.
                Err(error) => {
                    failed.get_or_insert((copy.path.clone(), NotBack::Failed(error)));
                }
            }
        }
        // One that failed can go back later, so it is named before one that never may.
        let (copy, why) = failed.unwrap_or_else(|| {
            let copied = LastRecord::of(&newest.path).unwrap_or(LastRecord {
                seq: newest.seq,
                event_id: None,
            });
            let why = NotBack::OtherRecords { live, last, copied };
            (newest.path.clone(), why)
        });
        Err((copy, Box::new(why)))
    }

    /// The copies from before a schema of this version that no build has journaled its version
    /// after.
    fn copies_before(&self, version: usize, last_build_seq: u64) -> Result<Vec<Copy>, Cause> {
        let mut copies = self.copies()?;
        copies.retain(|copy| copy.version < version && copy.seq >= last_build_seq);
        Ok(copies)
    }

    /// In the order of their records, the newest last.
    fn copies(&self) -> Result<Vec<Copy>, Cause> {
        let folder = self.dir.backups();
        let entries = match fs::read_dir(&folder) {
            // Not a link that leads nowhere: the folder can lie on a disk that is away.
            Err(error) if error.kind() == io::ErrorKind::NotFound && !folder.is_symlink() => {
                return Ok(Vec::new());
            }
            entries => entries,
        };
        let paths = entries.and_then(|entries| {
            let paths = entries.map(|entry| {
                let path = entry?.path();
                // A link counts as what it leads to, and as a copy when it leads nowhere.
                let is_none = fs::metadata(&path).is_ok_and(|file| !file.is_file());
                Ok((!is_none).then_some(path))
            });
            paths.collect::<io::Result<Vec<Option<PathBuf>>>>()
        });
        let paths = paths.map_err(|error| Cause::NotRead(folder, error))?;
        let files = paths.into_iter().flatten();
        let mut copies: Vec<Copy> = files.filter_map(Copy::read).collect();
        copies.sort_by_key(|copy| (copy.seq, copy.version));
        Ok(copies)
    }

    /// The copy itself stays, also after an error.
    fn put_back(&self, copy: &Path) -> Result<(), Cause> {
        let live = self.dir.intellect_db();
        self.at(Step::EndLog, &live)?;
        // SQLite would take a log that stays for one of the copy.
        drop(without_log(&live).map_err(Cause::Database)?);

        let partial = Partial::of(&live);
        self.at(Step::CopyBack, &partial.0)?;
        fs::copy(copy, &partial.0).map_err(|error| not_written(&partial.0, error))?;
        self.at(Step::CheckBack, &partial.0)?;
        check_file(&partial.0).map_err(Cause::CopyDamaged)?;
        self.at(Step::PutBack, &live)?;
        replace(&partial.0, &live).map_err(|error| not_written(&live, error))
    }

    /// Only copies that a build has journaled its version after, and never the newest two. What
    /// fails here is tried again by the next start.
    fn remove_old_copies(&self, found: &Found) {
        let copies = self.copies().unwrap_or_else(|error| {
            tracing::warn!("{error}");
            Vec::new()
        });
        let more = copies.len().saturating_sub(KEPT);
        for copy in copies.iter().take(more) {
            if copy.seq >= found.last_build_seq {
                continue;
            }
            let removed = (self.before)(Step::RemoveOld).and_then(|()| fs::remove_file(&copy.path));
            if let Err(error) = removed {
                tracing::warn!("cannot remove \"{}\": {error}", copy.path.display());
            }
        }
    }
}

/// Where a journal ends. Two that end at the same record hold the same records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LastRecord {
    /// 0 for an empty journal.
    seq: u64,
    /// `None` for an empty journal, and for a file that cannot say it.
    event_id: Option<[u8; 16]>,
}

impl LastRecord {
    fn of(path: &Path) -> Result<Self, OpenError> {
        let sql = "SELECT seq, event_id FROM journal ORDER BY seq DESC LIMIT 1";
        let last = connection(path)?.query_row(sql, [], |row| {
            Ok(Self {
                seq: row.get(0)?,
                event_id: Some(row.get(1)?),
            })
        });
        Ok(last.optional()?.unwrap_or(Self {
            seq: 0,
            event_id: None,
        }))
    }
}

/// The newest copy, for the owner who has to look for the records.
#[derive(Debug)]
pub struct Newest {
    copy: PathBuf,
    /// The time of its last record, or why the copy cannot be read.
    is_from: Result<String, OpenError>,
}

impl Newest {
    fn of(copy: PathBuf) -> Self {
        let sql = "SELECT strftime('%Y-%m-%d %H:%M UTC', ts_ns / 1000000000, 'unixepoch') \
                   FROM journal ORDER BY seq DESC LIMIT 1";
        let time = connection(&copy).and_then(|db| Ok(db.query_row(sql, [], |row| row.get(0))?));
        Self {
            copy,
            is_from: time,
        }
    }
}

impl Copy {
    /// `None` for a file that is no such copy.
    fn read(path: PathBuf) -> Option<Self> {
        let name = path.file_name()?.to_str()?;
        let rest = name.strip_prefix("before-update_schema-")?;
        let (version, rest) = rest.split_once("_seq-")?;
        let (seq, build) = rest.strip_suffix(".db")?.split_once("_by-")?;
        Some(Self {
            version: version.parse().ok()?,
            seq: seq.parse().ok()?,
            build: build.to_owned(),
            path,
        })
    }
}

fn not_written(path: &Path, error: io::Error) -> Cause {
    Cause::Copy(CopyError::File(path.to_owned(), error))
}

/// Whether this rollback journal takes back the first transaction of a first start that was killed.
/// It holds nothing else then. Its bytes 16 to 19 are the pages that the database had before.
fn is_of_a_first_start(journal: &Path) -> bool {
    let mut header = [0; 20];
    let read = fs::File::open(journal).and_then(|mut file| file.read_exact(&mut header));
    read.is_ok() && header.ends_with(&[0; 4])
}

/// Why no engine starts on this data.
#[derive(Debug)]
pub enum UpdateError {
    /// The file does not say what it is: the damaged database of 25 §7, and no failed update.
    /// Nothing was changed. `copy` is the newest one, when there is one.
    NotOpened {
        live: PathBuf,
        error: Box<OpenError>,
        copy: Option<PathBuf>,
    },
    /// REFUSED: `live` is not there or empty, and this is no first start. Nothing was changed.
    /// `log` is what it left, and can hold records that no copy has. The error says why nobody can
    /// tell whether there is a copy.
    Missing {
        live: PathBuf,
        log: Option<PathBuf>,
        copy: Box<Result<Option<Newest>, Cause>>,
    },
    /// The integrity check failed on a database that this build has journaled its version in.
    Integrity(IntegrityError),
    /// REFUSED: a newer build made the schema. `needed` is that build, when something names it.
    Refused { needed: Option<String> },
    /// NOT_UPDATED: the data is as the earlier build left it. `earlier` is the last build that was
    /// new to it, when it says so.
    NotUpdated {
        cause: Box<Cause>,
        earlier: Option<String>,
        positions: Option<Vec<String>>,
    },
    /// NOT_PUT_BACK: `copy` holds the data from before the update. It is the folder of the copies
    /// when that cannot be read.
    NotPutBack {
        cause: Box<Cause>,
        copy: PathBuf,
        why: Box<NotBack>,
        positions: Option<Vec<String>>,
    },
}

/// Why the data from before the update did not go back.
#[derive(Debug)]
pub enum NotBack {
    Failed(Cause),
    /// The journal of the file ends at record `last` and that of the newest copy at record
    /// `copied`. Nothing was replaced.
    OtherRecords {
        live: PathBuf,
        last: LastRecord,
        copied: LastRecord,
    },
    /// Nobody can tell how far the journal of the file goes. Nothing was replaced.
    NotRead {
        live: PathBuf,
        error: OpenError,
    },
}

/// What failed.
#[derive(Debug)]
pub enum Cause {
    Copy(CopyError),
    CopyDamaged(IntegrityError),
    /// The folder of the copies.
    NotRead(PathBuf, io::Error),
    Database(OpenError),
    Integrity(IntegrityError),
    Rebuild(RebuildError),
    /// This table does not hold what the journal gives.
    OtherRows(String),
    Settings(Box<dyn Error + Send + Sync>),
}

/// Each open position with the advice of 25 §5. It ends with a space, and says nothing when none is
/// open.
fn advice(positions: Option<&[String]>) -> String {
    match positions {
        Some([]) => String::new(),
        Some(open) => format!(
            "Open positions: {}. Watch them in the broker's own app. ",
            open.join("; ")
        ),
        None => "Your data does not say which positions are open. Look in the broker's own app. "
            .to_owned(),
    }
}

/// The one way on without the records, until a restore has its text (25 §8).
fn start_again(live: &Path) -> String {
    let folder = live.parent().unwrap_or(live).display();
    format!("move the whole folder \"{folder}\" away and start again with a new one.")
}

/// The sentences of 25 §5 and §7.
impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const POSITIONS: &str = "Nothing was changed, and no stop runs now. Check your open \
                                 positions in the broker's own app now. To close one there, first \
                                 cancel its resting orders.";
        match self {
            Self::NotOpened { live, error, copy } => {
                write!(f, "your records cannot be read: {error}. {POSITIONS} ")?;
                if let Some(copy) = copy {
                    let copy = copy.display();
                    write!(f, "The newest copy of the records is \"{copy}\". ")?;
                    f.write_str("It can lack the newest ones. ")?;
                }
                let again = start_again(live);
                write!(
                    f,
                    "Keep the data folder as it is. To go on without these records, {again}"
                )
            }
            Self::Missing { live, log, copy } => {
                let (file, again) = (live.display(), start_again(live));
                write!(
                    f,
                    "your records are missing: \"{file}\" is not there or empty. {POSITIONS} "
                )?;
                if let Some(log) = log {
                    let log = log.display();
                    write!(
                        f,
                        "Its log \"{log}\" is still there and can hold the newest "
                    )?;
                    f.write_str("records, so keep it. ")?;
                }
                match copy.as_ref() {
                    Ok(None) => {}
                    Ok(Some(Newest { copy, is_from })) => {
                        let copy = copy.display();
                        write!(f, "The newest copy of the records is \"{copy}\", ")?;
                        match is_from {
                            Ok(time) => write!(f, "from {time}. It can lack the newest ones. "),
                            Err(error) => write!(f, "but it cannot be read: {error}. "),
                        }?;
                    }
                    Err(error) => write!(
                        f,
                        "Nobody can tell whether there is a copy of the records: {error}. "
                    )?,
                }
                write!(f, "If you moved intellect.db, put it back. If not, {again}")
            }
            Self::Integrity(error) => error.fmt(f),
            Self::Refused { needed } => {
                f.write_str(
                    "a newer build has changed this data, and this build cannot use it. Nothing \
                     was changed and nothing is connected. ",
                )?;
                match needed {
                    Some(build) => write!(f, "Install this build again: {build}."),
                    None => f.write_str("Install a newer build."),
                }
            }
            Self::NotUpdated {
                cause,
                earlier,
                positions,
            } => {
                let earlier = earlier.as_deref().unwrap_or("the one you used before");
                let advice = advice(positions.as_deref());
                write!(
                    f,
                    "the update did not work: {cause}. Your data is as it was before, and nothing \
                     was sent. No stop runs now. {advice}Free disk space and open the app again, \
                     or install the earlier build again: {earlier}."
                )
            }
            Self::NotPutBack {
                cause,
                copy,
                why,
                positions,
            } => {
                let advice = advice(positions.as_deref());
                write!(
                    f,
                    "the update did not work: {cause}. Your data from before the update {why} \
                     {advice}"
                )?;
                let copy = copy.display();
                match &**why {
                    // Neither space nor the same build helps here.
                    NotBack::Failed(Cause::CopyDamaged(_)) => write!(
                        f,
                        "That copy is \"{copy}\". Keep it and the rest of the data folder as they \
                         are. The earlier build does not help; a corrected build is needed."
                    ),
                    NotBack::Failed(_) => write!(
                        f,
                        "That data is in \"{copy}\". Keep it, free disk space and open this same \
                         build again. The earlier build does not help yet."
                    ),
                    NotBack::OtherRecords { live, .. } => write!(
                        f,
                        "Both files stay: \"{}\" and the copy \"{copy}\". Keep both. The earlier \
                         build does not help; a corrected build is needed.",
                        live.display()
                    ),
                    // No build helps here.
                    NotBack::NotRead { live, .. } => write!(
                        f,
                        "Both files stay: \"{}\" and the copy \"{copy}\". The copy can lack the \
                         newest records. To close a position in the broker's own app, first \
                         cancel its resting orders. Keep the data folder as it is. To go on \
                         without these records, {}",
                        live.display(),
                        start_again(live)
                    ),
                }
            }
        }
    }
}

impl Error for UpdateError {}

/// Goes on after "Your data from before the update".
impl fmt::Display for NotBack {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed(error) => write!(f, "could not be put back: {error}")?,
            Self::OtherRecords { last, copied, .. } => {
                let (seq, copied_seq) = (last.seq, copied.seq);
                f.write_str("was not put back: your data ")?;
                if let (true, Some(id), Some(copied)) =
                    (seq == copied_seq, last.event_id, copied.event_id)
                {
                    let [id, copied] = [id, copied].map(|id| canonical_text(&id));
                    write!(
                        f,
                        "and the copy both end at record {seq}, but it is not the same one: {id} \
                         and {copied}"
                    )?;
                } else {
                    write!(
                        f,
                        "ends at record {seq} and the copy at record {copied_seq}"
                    )?;
                }
                if seq > copied_seq {
                    f.write_str(", so your data holds records that the copy lacks")?;
                }
            }
            Self::NotRead { error, .. } => write!(
                f,
                "was not put back: nobody can tell which records your data holds: {error}"
            )?,
        }
        f.write_str(". No stop runs now.")
    }
}

impl fmt::Display for Cause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Copy(error) => error.fmt(f),
            Self::CopyDamaged(error) => write!(f, "the copy of your data is damaged: {error}"),
            Self::NotRead(folder, error) => {
                write!(f, "cannot read \"{}\": {error}", folder.display())
            }
            Self::Database(error) => error.fmt(f),
            Self::Integrity(error) => error.fmt(f),
            Self::Rebuild(error) => write!(f, "your data could not be checked: {error}"),
            Self::OtherRows(table) => {
                write!(f, "the table `{table}` does not hold what the journal says")
            }
            Self::Settings(error) => write!(f, "your settings do not fit this build: {error}"),
        }
    }
}
