//! The update by hand: what a start does with the `intellect.db` that another build left (08
//! §Update by hand; 10 §5, §10; 25 §5).
//!
//! Until this build's version is journaled, `intellect.db` is either the file that the earlier
//! build left or the migrated one, and a copy of the first lies in `backups/`. The file has no
//! write-ahead log while it is migrated or replaced, so its name alone stands for all of it.

#[cfg(test)]
mod tests;

use super::{IntegrityError, check, check_file, connection};
use crate::copy::{CopyError, Partial, beside, copy_pages, last_seq, replace, sync_name};
use crate::instance::InstanceLock;
use crate::open::{MAIN, OpenError, migrate, without_log};
use crate::paths::DataDir;
use crate::read::Reader;
use crate::rebuild::{self, RebuildError, rebuild};
use intellect_core::event::{EventType, Stream, UpdateStateChanged};
use rusqlite::config::DbConfig;
use rusqlite::{OptionalExtension, params};
use rusqlite_migration::M;
use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// How many copies stay when none is needed any more (10 §5).
const KEPT: usize = 2;

/// Stands in the name of a copy for a build without a name.
const UNKNOWN: &str = "unknown";

/// Brings `intellect.db` to this build, or leaves the data as it was. Whoever holds the lock calls
/// it before anything else opens the file.
///
/// `build` is `None` when this build does not know its name. It is then checked at every start.
/// `settings` tries whether the stored settings can be brought over to this build.
///
/// `true` says that the build is new to this database: its version has to be journaled, at its
/// place in the order of 04 §6 step 1. Until that is durable, the next start comes here again.
pub fn open<E: Error + Send + Sync + 'static>(
    dir: &DataDir,
    _lock: &InstanceLock,
    build: Option<&str>,
    settings: impl FnOnce(&mut Reader) -> Result<(), E>,
) -> Result<bool, UpdateError> {
    let update = Update {
        dir,
        build,
        migrations: MAIN,
        before: &|_| Ok(()),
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
            return Ok(self.build.is_some());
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
            error,
            copy: newest.map(|copy| copy.path),
        }
    }

    fn at(&self, step: Step, path: &Path) -> Result<(), Cause> {
        (self.before)(step).map_err(|error| not_written(path, error))
    }

    /// `None` when there is no file, or one in which nothing was ever made. It changes nothing.
    fn look(&self) -> Result<Option<Found>, OpenError> {
        let path = self.dir.intellect_db();
        if matches!(path.try_exists(), Ok(false)) {
            return Ok(None);
        }
        // SQLite would move the log into the file when the last connection is closed.
        let log = fs::metadata(beside(&path, "-wal"));
        let has_log = log.is_ok_and(|log| log.len() > 0);
        let db = connection(&path)?;
        db.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, has_log)?;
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
    /// a file that goes on holds records that the copy lacks. With an error comes the copy that stays.
    fn undo(&self, found: &Found) -> Result<(), (PathBuf, Box<NotBack>)> {
        let newer = self.migrations.len().min(found.version + 1);
        let copies = self.copies_before(newer, found.last_build_seq);
        let copies =
            copies.map_err(|error| (self.dir.backups(), Box::new(NotBack::Failed(error))))?;
        let Some(newest) = copies.last() else {
            return Ok(());
        };
        let live = self.dir.intellect_db();
        let last = match connection(&live).and_then(|db| Ok(last_seq(&db)?)) {
            Ok(last) => last,
            Err(error) => {
                let why = NotBack::NotRead { live, error };
                return Err((newest.path.clone(), Box::new(why)));
            }
        };
        let copied = newest.seq;
        let mut why = (newest, NotBack::OtherRecords { live, last, copied });
        for copy in copies.iter().rev().filter(|copy| copy.seq == last) {
            match self.put_back(&copy.path) {
                Ok(()) => return Ok(()),
                Err(error) => why = (copy, NotBack::Failed(error)),
            }
        }
        Err((why.0.path.clone(), Box::new(why.1)))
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
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries,
        };
        let paths = entries.and_then(|entries| {
            let paths = entries.map(|entry| {
                let entry = entry?;
                Ok(entry.file_type()?.is_file().then(|| entry.path()))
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

/// Why no engine starts on this data.
#[derive(Debug)]
pub enum UpdateError {
    /// The file does not say what it is. Nothing was changed. `copy` is the newest one, when there
    /// is one.
    NotOpened {
        error: OpenError,
        copy: Option<PathBuf>,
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
        last: u64,
        copied: u64,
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

/// The sentences of 25 §5.
impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOpened { error, copy } => {
                error.fmt(f)?;
                let Some(copy) = copy else { return Ok(()) };
                write!(
                    f,
                    ". Nothing was changed, and no stop runs now. Keep the file. The newest copy \
                     from before an update is \"{}\". It can lack records.",
                    copy.display()
                )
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
                    NotBack::Failed(_) => write!(
                        f,
                        "That data is in \"{copy}\". Keep it, free disk space and open this same \
                         build again. The earlier build does not help yet."
                    ),
                    NotBack::OtherRecords { live, .. } | NotBack::NotRead { live, .. } => write!(
                        f,
                        "Both files stay: \"{}\" and the copy \"{copy}\". Keep both. The earlier \
                         build does not help; a corrected build is needed.",
                        live.display()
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
                write!(
                    f,
                    "was not put back: your data ends at record {last} and the copy at record \
                     {copied}"
                )?;
                if last > copied {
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
