//! One instance per data directory: the lock on `instance.lock` and the request that a second
//! start leaves for the running app (21 §3).

use crate::paths::DataDir;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

/// The lock of the running instance. It is held while this value lives, and the operating system
/// frees it when the process ends, also after a crash.
#[derive(Debug)]
pub struct InstanceLock {
    file: File,
}

impl InstanceLock {
    /// Called before any database is opened. It does not wait for a lock that is held.
    pub fn take(dir: &DataDir) -> Result<Self, InstanceError> {
        let (lock, request) = (dir.instance_lock(), dir.raise_request());
        match open_locked(&lock) {
            Ok(file) => {
                let lock = Self { file };
                match fs::remove_file(&request) {
                    Err(error) if error.kind() != ErrorKind::NotFound => {
                        Err(InstanceError::RequestNotRemoved(request, error))
                    }
                    _ => Ok(lock),
                }
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => match fs::write(&request, "") {
                Ok(()) => Err(InstanceError::AlreadyRunning),
                Err(error) => Err(InstanceError::RequestNotWritten(request, error)),
            },
            Err(error) => Err(InstanceError::LockNotTaken(lock, error)),
        }
    }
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
    /// The file system failed. Whether another instance runs is not known.
    LockNotTaken(PathBuf, io::Error),
    /// The request of an earlier run could not be removed. The lock is free again.
    RequestNotRemoved(PathBuf, io::Error),
}

impl fmt::Display for InstanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyRunning => write!(f, "already running"),
            Self::RequestNotWritten(path, error) => write!(
                f,
                "already running, and cannot write \"{}\": {error}",
                path.display()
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
        let start = "already running, and cannot write";
        assert_message(&error, start, &temp.0.raise_request());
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
}
