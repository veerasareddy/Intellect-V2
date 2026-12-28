//! A consistent copy of `intellect.db` while the journal writer keeps committing (10 §5).

use crate::instance::InstanceLock;
use crate::paths::DataDir;
use rusqlite::backup::Progress;
use rusqlite::{Connection, MAIN_DB, OpenFlags};
use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

/// Copies `intellect.db` to the new file `to` and returns the highest `seq` in the copy, 0 for an
/// empty journal. The copy holds every record up to it and needs no other file beside it. Its
/// integrity is not checked.
///
/// On macOS and Linux the copy and its name are on stable storage when the call returns. On
/// Windows only its bytes are: after a power cut the name can be missing.
///
/// It is built as `<to>.partial`, so a file that this call names `to` is always whole. Only when
/// the folder cannot be synced does it exist after an error. A partial file that a crash left
/// behind is not overwritten either, and a `<to>-wal` or `<to>-journal` is refused: until they are
/// removed, `to` cannot be written.
pub fn copy(dir: &DataDir, to: &Path) -> Result<u64, CopyError> {
    copy_with(dir, to, |_| ())
}

/// Copies `intellect.db` as it lies on the disk into the empty directory `to`, with the write-ahead
/// log that a killed process left beside it. SQLite opens no file of `dir`: a reader alone would
/// already make files there. Whoever holds the lock calls it, so nothing writes meanwhile.
pub fn copy_files(dir: &DataDir, _lock: &InstanceLock, to: &DataDir) -> io::Result<()> {
    let (from, to) = (dir.intellect_db(), to.intellect_db());
    fs::copy(&from, &to)?;
    for end in ["-wal", "-shm"] {
        match fs::copy(log_of(&from, end), beside(&to, end)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            done => drop(done?),
        }
    }
    Ok(())
}

/// Calls `after_step` each time some pages are copied.
fn copy_with(dir: &DataDir, to: &Path, after_step: impl Fn(Progress)) -> Result<u64, CopyError> {
    // Left by another database of this name. SQLite would take them for the copy's own.
    for end in ["-wal", "-journal"] {
        refuse_existing(beside(to, end))?;
    }
    let partial = Partial::create(to)?;
    let seq = copy_pages(&dir.intellect_db(), &partial.0, after_step).map_err(CopyError::Sqlite)?;
    publish(partial, to).map_err(|error| CopyError::File(to.to_owned(), error))?;
    Ok(seq)
}

/// The path with `end` added to its name.
pub(crate) fn beside(path: &Path, end: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(end);
    name.into()
}

/// The log of this database whose name ends so. SQLite keeps it beside the file that a link leads
/// to.
pub(crate) fn log_of(database: &Path, end: &str) -> PathBuf {
    let target = fs::canonicalize(database).ok();
    let target = target.filter(|_| database.is_symlink());
    beside(target.as_deref().unwrap_or(database), end)
}

fn refuse_existing(path: PathBuf) -> Result<(), CopyError> {
    match path.try_exists() {
        Ok(false) => Ok(()),
        Ok(true) => Err(CopyError::File(path, io::ErrorKind::AlreadyExists.into())),
        Err(error) => Err(CopyError::File(path, error)),
    }
}

pub(crate) fn copy_pages(
    from: &Path,
    to: &Path,
    after_step: impl Fn(Progress),
) -> rusqlite::Result<u64> {
    let mut source = Connection::open_with_flags(from, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    // SQLite starts a copy again when it finds a commit at the start of a read transaction, and
    // without this one every step has its own. Until it ends, the write-ahead log only grows.
    let snapshot = source.transaction()?;
    let seq = last_seq(&snapshot)?;
    snapshot.backup(MAIN_DB, to, Some(after_step))?;
    // The header came with the pages and asks for a write-ahead log, which even a reader has to
    // create beside the file.
    Connection::open(to)?.pragma_update(None, "journal_mode", "delete")?;
    Ok(seq)
}

/// The highest `seq` of the journal, 0 for an empty one.
pub(crate) fn last_seq(db: &Connection) -> rusqlite::Result<u64> {
    let sql = "SELECT coalesce(max(seq), 0) FROM journal";
    db.query_row(sql, [], |row| row.get(0))
}

/// Makes the copy durable and gives it its name.
pub(crate) fn publish(partial: Partial, to: &Path) -> io::Result<()> {
    sync_file(&partial.0)?;
    // Unlike a rename, a link never replaces a file.
    fs::hard_link(&partial.0, to)?;
    drop(partial);
    sync_name(to)
}

/// Makes `from` durable and gives it the name `to`, in one step, also when a file has that name.
pub(crate) fn replace(from: &Path, to: &Path) -> io::Result<()> {
    sync_file(from)?;
    fs::rename(from, to)?;
    sync_name(to)
}

/// On macOS this is `F_FULLFSYNC`. Windows syncs only a file that is open for writing.
fn sync_file(path: &Path) -> io::Result<()> {
    File::options().write(true).open(path)?.sync_all()
}

/// The name of a file is in its folder. On Windows `File::open` cannot open a folder.
pub(crate) fn sync_name(path: &Path) -> io::Result<()> {
    if cfg!(unix) {
        File::open(path.with_file_name("."))?.sync_all()?;
    }
    Ok(())
}

/// The copy under its first name. The name is removed when this value is dropped, and with it the
/// files that SQLite leaves beside the copy when it fails, on a full disk for example.
pub(crate) struct Partial(pub(crate) PathBuf);

impl Partial {
    /// The first name of `to`. A file can have it already.
    pub(crate) fn of(to: &Path) -> Self {
        Self(beside(to, ".partial"))
    }

    fn create(to: &Path) -> Result<Self, CopyError> {
        let path = beside(to, ".partial");
        match File::create_new(&path) {
            Ok(_) => Ok(Self(path)),
            Err(error) => Err(CopyError::File(path, error)),
        }
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        // One that stays does not touch `to`.
        for end in ["", "-journal", "-wal", "-shm"] {
            let _ = fs::remove_file(beside(&self.0, end));
        }
    }
}

#[derive(Debug)]
pub enum CopyError {
    /// SQLite failed on the source or on the copy.
    Sqlite(rusqlite::Error),
    /// The file system refused this file of the copy. The kind is `AlreadyExists` when it exists.
    File(PathBuf, io::Error),
}

impl fmt::Display for CopyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sqlite(error) => write!(f, "cannot copy the database: {error}"),
            Self::File(path, error) => {
                write!(f, "cannot write the copy \"{}\": {error}", path.display())
            }
        }
    }
}

impl std::error::Error for CopyError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::JournalWriter;
    use crate::open::write_connection;
    use intellect_core::event::{ConfigCause, ConfigVersionApplied, Event, Record, Stream};
    use intellect_core::id::{EventId, IdempotencyKey};
    use intellect_core::time::{MonoNs, TsNs};
    use rusqlite::config::DbConfig;
    use std::cell::{Cell, RefCell};
    use std::ffi::OsStr;
    use std::io::ErrorKind;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    /// A data directory and beside it a folder for copies, removed at the end of the test.
    struct Temp {
        root: PathBuf,
        data: DataDir,
    }

    impl Temp {
        fn new(test: &str) -> Self {
            let name = format!("intellect-copy-{}-{test}", std::process::id());
            let root = std::env::temp_dir().join(name);
            fs::create_dir(&root).unwrap();
            fs::create_dir(root.join("copies")).unwrap();
            let data = DataDir::open(Some(&root.join("data"))).unwrap();
            Self { root, data }
        }

        fn to(&self) -> PathBuf {
            self.root.join("copies").join("copy.db")
        }

        fn partial(&self) -> PathBuf {
            self.root.join("copies").join("copy.db.partial")
        }

        fn copies(&self) -> Vec<OsString> {
            entries(&self.root.join("copies"))
        }

        /// A journal of `count` records. The writer has ended.
        fn journal(&self, count: u64) {
            let writer = JournalWriter::start(&self.data, u32::MAX).unwrap();
            append(&writer, 1, count);
            writer.shutdown().unwrap();
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn entries(dir: &Path) -> Vec<OsString> {
        let entries = fs::read_dir(dir).unwrap();
        let mut names: Vec<_> = entries.map(|entry| entry.unwrap().file_name()).collect();
        names.sort();
        names
    }

    /// Hands over the configuration versions `first` to `last`, each larger than four pages.
    fn append(writer: &JournalWriter, first: u64, last: u64) {
        for number in first..=last {
            let id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000 + u128::from(number);
            let record = Record {
                event_id: EventId::from_bytes(id.to_be_bytes()).unwrap(),
                stream: Stream::Config,
                ts_ns: TsNs(1_000),
                mono_ns: MonoNs(-5),
                causation_id: None,
                correlation_id: None,
                idempotency_key: IdempotencyKey::from_bytes([9; 32]),
                event: Event::ConfigVersionApplied(ConfigVersionApplied {
                    number,
                    body: format!("{{\"a\":\"{}\"}}", "x".repeat(20_000)),
                    cause: ConfigCause::OwnerEdit,
                    changes: Vec::new(),
                }),
            };
            assert_eq!(writer.append(record).unwrap(), number);
        }
    }

    /// Adds the row with `seq` 3. As after a crash, the log stays beside the file.
    fn add_a_row_and_leave_the_log(path: &Path) {
        let db = write_connection(path).unwrap();
        db.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)
            .unwrap();
        let sql = "INSERT INTO journal VALUES (3, x'01', 'mode', 1, 1, 1, 5, 6, NULL, NULL, \
                   x'03', x'04', 7)";
        assert_eq!(db.execute(sql, []).unwrap(), 1);
    }

    fn read_only(path: &Path) -> Connection {
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap()
    }

    fn seqs(db: &Connection) -> Vec<u64> {
        let mut query = db.prepare("SELECT seq FROM journal ORDER BY seq").unwrap();
        let seqs = query.query_map([], |row| row.get(0)).unwrap();
        seqs.map(Result::unwrap).collect()
    }

    fn integrity(db: &Connection) -> String {
        db.pragma_query_value(None, "integrity_check", |row| row.get(0))
            .unwrap()
    }

    /// Moves what it can of the write-ahead log into the file: the frames in the log, and how many
    /// of them are moved. While the writer counts its frames the answer is "busy".
    fn checkpoint(db: &Connection) -> (i64, i64) {
        loop {
            let row = db.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            });
            if let (false, frames, moved) = row.unwrap() {
                return (frames, moved);
            }
        }
    }

    #[test]
    fn a_copy_holds_every_record_up_to_its_seq_and_none_that_is_committed_meanwhile() {
        const BEFORE: u64 = 80;
        let temp = Temp::new("meanwhile");
        let writer = JournalWriter::start(&temp.data, u32::MAX).unwrap();
        append(&writer, 1, BEFORE);
        writer.wait_durable(BEFORE).unwrap();
        let other = Connection::open(temp.data.intellect_db()).unwrap();

        let last = Cell::new(BEFORE);
        let steps = RefCell::new(Vec::new());
        let commit_after_each_step = |progress: Progress| {
            // A copy that starts again would do so after every commit, for ever.
            let mut steps = steps.borrow_mut();
            let before = steps.last().copied().unwrap_or(progress.pagecount);
            assert!(progress.remaining < before, "started again: {steps:?}");
            steps.push(progress.remaining);

            assert!(!temp.to().exists());
            last.set(last.get() + 1);
            append(&writer, last.get(), last.get());
            writer.wait_durable(last.get()).unwrap();
            let (frames, moved) = checkpoint(&other);
            assert!(moved < frames, "the copy does not hold its snapshot");
        };
        let seq = copy_with(&temp.data, &temp.to(), commit_after_each_step).unwrap();

        // So at least two commits and two checkpoints lie between the first page and the last.
        let steps = steps.into_inner();
        assert!(steps.len() >= 3, "{steps:?}");
        assert_eq!(seq, BEFORE);
        let copied = read_only(&temp.to());
        assert_eq!(integrity(&copied), "ok");
        assert_eq!(seqs(&copied), (1..=BEFORE).collect::<Vec<_>>());

        // The writer lost nothing, and the log can be moved as a whole again.
        assert_eq!(seqs(&other), (1..=last.get()).collect::<Vec<_>>());
        let (frames, moved) = checkpoint(&other);
        assert_eq!(moved, frames);
    }

    /// Every file of a folder with its bytes, but the lock: on Windows nobody reads it while it is
    /// held.
    fn content(folder: &Path) -> Vec<(OsString, Vec<u8>)> {
        let names = entries(folder).into_iter();
        let names = names.filter(|name| name != "instance.lock");
        names
            .map(|name| (name.clone(), fs::read(folder.join(name)).unwrap()))
            .collect()
    }

    #[test]
    fn the_files_that_a_killed_process_left_are_copied_and_none_of_them_changes() {
        let temp = Temp::new("files");
        let lock = InstanceLock::take(&temp.data).unwrap();
        let to = |name: &str| DataDir::open(Some(&temp.root.join(name))).unwrap();
        // The error is that of the database itself, and nothing is there afterwards.
        let missing = copy_files(&temp.data, &lock, &to("none")).unwrap_err();
        assert_eq!(missing.kind(), ErrorKind::NotFound);
        assert!(entries(to("none").path()).is_empty());
        drop(lock);

        temp.journal(2);
        let lock = InstanceLock::take(&temp.data).unwrap();
        copy_files(&temp.data, &lock, &to("whole")).unwrap();
        assert_eq!(entries(to("whole").path()), ["intellect.db"]);
        assert_eq!(seqs(&read_only(&to("whole").intellect_db())), [1, 2]);

        add_a_row_and_leave_the_log(&temp.data.intellect_db());
        let before = content(temp.data.path());
        let log = OsStr::new("intellect.db-wal");
        assert!(
            before
                .iter()
                .any(|(name, bytes)| name == log && !bytes.is_empty())
        );
        copy_files(&temp.data, &lock, &to("log")).unwrap();
        // The last record is in the log alone.
        assert_eq!(seqs(&read_only(&to("log").intellect_db())), [1, 2, 3]);
        assert_eq!(content(temp.data.path()), before);

        // SQLite keeps the log of a linked database beside the file that the link leads to.
        #[cfg(unix)]
        {
            let linked = to("linked");
            let link = std::os::unix::fs::symlink(temp.data.intellect_db(), linked.intellect_db());
            link.unwrap();
            let lock = InstanceLock::take(&linked).unwrap();
            copy_files(&linked, &lock, &to("of-link")).unwrap();
            assert_eq!(seqs(&read_only(&to("of-link").intellect_db())), [1, 2, 3]);
        }
    }

    #[test]
    fn a_copy_is_one_file_that_opens_read_only_and_takes_the_place_of_the_database() {
        let temp = Temp::new("alone");
        temp.journal(3);
        assert_eq!(copy(&temp.data, &temp.to()).unwrap(), 3);

        // 1 is a rollback journal, 2 a write-ahead log, which needs two more files to be read.
        assert_eq!(fs::read(temp.to()).unwrap()[18..20], [1, 1]);
        let copied = read_only(&temp.to());
        assert_eq!(seqs(&copied), [1, 2, 3]);
        assert_eq!(temp.copies(), ["copy.db"]);
        drop(copied);

        let restored = write_connection(&temp.to()).unwrap();
        assert_eq!(seqs(&restored), [1, 2, 3]);
    }

    #[test]
    fn a_journal_without_a_record_gives_a_copy_with_seq_0() {
        let temp = Temp::new("empty");
        temp.journal(0);
        assert_eq!(copy(&temp.data, &temp.to()).unwrap(), 0);
        assert!(seqs(&read_only(&temp.to())).is_empty());
    }

    #[test]
    fn the_source_is_not_written_and_what_only_its_log_holds_is_copied() {
        let temp = Temp::new("source");
        temp.journal(2);
        add_a_row_and_leave_the_log(&temp.data.intellect_db());
        let source = || {
            let files = ["intellect.db", "intellect.db-wal"];
            files.map(|name| fs::read(temp.data.path().join(name)).unwrap())
        };
        let before = source();
        assert!(!before[1].is_empty());

        assert_eq!(copy(&temp.data, &temp.to()).unwrap(), 3);
        assert!(source() == before);
        assert_eq!(seqs(&read_only(&temp.to())), [1, 2, 3]);
    }

    #[test]
    fn a_file_that_exists_is_never_overwritten() {
        let temp = Temp::new("exists");
        temp.journal(1);
        let named = |name| temp.to().with_file_name(name);
        let (log, journal) = (named("copy.db-wal"), named("copy.db-journal"));
        for path in [temp.to(), temp.partial(), log, journal] {
            fs::write(&path, "kept").unwrap();
            let error = copy(&temp.data, &temp.to()).unwrap_err();
            let CopyError::File(named, cause) = &error else {
                panic!("{error}");
            };
            assert_eq!((named, cause.kind()), (&path, ErrorKind::AlreadyExists));
            let start = format!("cannot write the copy \"{}\": ", path.display());
            assert!(error.to_string().starts_with(&start), "{error}");
            assert!(error.to_string().len() > start.len(), "no cause: {error}");

            assert_eq!(fs::read(&path).unwrap(), b"kept");
            assert_eq!(temp.copies(), [path.file_name().unwrap()]);
            fs::remove_file(&path).unwrap();
        }
    }

    #[test]
    fn a_log_left_by_a_deleted_database_of_the_same_name_is_not_taken_for_the_log_of_the_copy() {
        let temp = Temp::new("old-log");
        temp.journal(3);
        add_a_row_and_leave_the_log(&temp.to());
        fs::remove_file(temp.to()).unwrap();
        let log = temp.to().with_file_name("copy.db-wal");
        assert!(fs::metadata(&log).unwrap().len() > 0);

        // SQLite would read this log as part of the copy and find a damaged database.
        let error = copy(&temp.data, &temp.to()).unwrap_err();
        let CopyError::File(named, cause) = error else {
            panic!("{error}");
        };
        assert_eq!((&named, cause.kind()), (&log, ErrorKind::AlreadyExists));

        fs::remove_file(&log).unwrap();
        assert_eq!(copy(&temp.data, &temp.to()).unwrap(), 3);
        assert_eq!(integrity(&read_only(&temp.to())), "ok");
    }

    #[test]
    fn a_check_for_a_left_file_that_fails_is_an_error() {
        let temp = Temp::new("check");
        // No system can look for a name with a zero byte.
        let error = copy(&temp.data, &temp.to().with_file_name("copy\0")).unwrap_err();
        let CopyError::File(named, cause) = error else {
            panic!("{error}");
        };
        let log = temp.to().with_file_name("copy\0-wal");
        assert_eq!((named, cause.kind()), (log, ErrorKind::InvalidInput));
    }

    #[test]
    fn a_copy_that_fails_also_removes_the_files_of_sqlite_beside_it() {
        let temp = Temp::new("beside");
        temp.journal(1);
        let names = ["-journal", "-wal", "-shm"].map(|end| format!("copy.db.partial{end}"));
        // After the last step SQLite has ended its own journal and removes none of these.
        let leave_files = |progress: Progress| {
            assert_eq!(progress.remaining, 0);
            for name in &names {
                fs::write(temp.to().with_file_name(name), "left").unwrap();
            }
            panic!("left");
        };
        let run = || copy_with(&temp.data, &temp.to(), leave_files);
        let panic = catch_unwind(AssertUnwindSafe(run)).unwrap_err();
        assert_eq!(panic.downcast_ref(), Some(&"left"));
        assert!(temp.copies().is_empty(), "{:?}", temp.copies());
    }

    #[test]
    fn a_copy_that_ends_half_way_leaves_nothing() {
        let temp = Temp::new("half-way");
        temp.journal(80);
        let half_way = |progress: Progress| {
            assert!(progress.remaining > 0);
            assert!(temp.copies().contains(&OsString::from("copy.db.partial")));
            assert!(!temp.to().exists());
            panic!("half-way");
        };
        let run = || copy_with(&temp.data, &temp.to(), half_way);
        let panic = catch_unwind(AssertUnwindSafe(run)).unwrap_err();
        assert_eq!(panic.downcast_ref(), Some(&"half-way"));
        assert!(temp.copies().is_empty());
    }

    #[test]
    fn an_error_of_sqlite_is_returned_and_leaves_nothing() {
        let temp = Temp::new("error");
        let failed = |after_step: &dyn Fn(Progress), cause: &str| {
            let error = copy_with(&temp.data, &temp.to(), after_step).unwrap_err();
            assert!(matches!(error, CopyError::Sqlite(_)), "{error}");
            let start = format!("cannot copy the database: {cause}");
            assert!(error.to_string().starts_with(&start), "{error}");
            assert!(temp.copies().is_empty());
        };
        failed(&|_| (), "unable to open database file");
        assert!(entries(temp.data.path()).is_empty(), "a source was created");

        temp.journal(1);
        let destroy = |_| fs::write(temp.partial(), "x".repeat(1_000)).unwrap();
        failed(&destroy, "file is not a database");
        assert_eq!(copy(&temp.data, &temp.to()).unwrap(), 1);
    }

    #[test]
    fn a_folder_that_does_not_exist_is_an_error() {
        let temp = Temp::new("folder");
        temp.journal(1);
        let to = temp.root.join("missing").join("copy.db");
        let error = copy(&temp.data, &to).unwrap_err();
        assert!(matches!(error, CopyError::File(..)), "{error}");
        assert_eq!(entries(&temp.root), ["copies", "data"].map(OsStr::new));
    }
}
