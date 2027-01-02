//! What the start screen needs from the shell where no engine runs (25 §7): the next step for a folder that
//! cannot be used, and the end of the process when the person quits there (ADR-0044, R12).
use api::ops::system::StartFailure;
use runtime::engine::{InstanceError, PathsError};
use serde_json::{Value, json};
use std::sync::{Arc, OnceLock};

/// The way on after a folder or its lock file could not be made or opened.
pub(crate) const ACCESS: &str =
    "Give Intellect access to this folder, or free disk space, and then open Intellect again.";

/// Why the data folder cannot be used, with what to do. Only a folder that cannot be made is that:
/// the other faults name their own remedy.
pub(crate) fn folder(error: &PathsError) -> String {
    match error {
        PathsError::NotCreated(..) => format!("{error}. {ACCESS}"),
        _ => error.to_string(),
    }
}

/// The same for the lock file.
pub(crate) fn lock(error: &InstanceError) -> String {
    match error {
        InstanceError::LockNotTaken(..) | InstanceError::RequestNotRemoved(..) => {
            format!("{error}. {ACCESS}")
        }
        _ => error.to_string(),
    }
}

/// What ends the app. It is set once the app exists, and it is used only where the engine did not start.
#[derive(Clone, Default)]
pub(crate) struct Quit(Arc<OnceLock<Box<dyn Fn() + Send + Sync>>>);

impl Quit {
    pub(crate) fn set(&self, end: impl Fn() + Send + Sync + 'static) {
        let _ = self.0.set(Box::new(end));
    }

    /// How a call is rejected once the start has failed: with the reason, which the page shows whole. A Quit
    /// asks nobody there and ends the process at once, because nothing can be asked and the page has said
    /// what to check at the broker.
    pub(crate) fn rejects(&self, call: &str, why: &str) -> Value {
        if let Some(end) = self.0.get().filter(|_| call == "system.shutdown") {
            end();
        }
        json!(StartFailure {
            start_failed: why.to_owned()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn denied() -> io::Error {
        io::Error::from(io::ErrorKind::PermissionDenied)
    }

    #[test]
    fn only_a_folder_or_lock_file_that_cannot_be_used_gets_the_way_on() {
        let path = PathBuf::from("/data/IntellectV2");
        let said = folder(&PathsError::NotCreated(path.clone(), denied()));
        assert!(said.starts_with("cannot create the data directory \"/data/IntellectV2\": "));
        assert!(said.ends_with(ACCESS), "{said}");
        for error in [
            InstanceError::LockNotTaken(path.clone(), denied()),
            InstanceError::RequestNotRemoved(path.clone(), denied()),
        ] {
            let said = lock(&error);
            assert!(
                said.starts_with(&error.to_string()) && said.ends_with(ACCESS),
                "{said}"
            );
        }
        for error in [
            PathsError::NotGiven,
            PathsError::GivenNotAbsolute(path.clone()),
        ] {
            assert_eq!(folder(&error), error.to_string());
        }
        for error in [
            InstanceError::AlreadyRunning,
            InstanceError::StillRunning,
            InstanceError::RequestNotWritten(path, denied()),
        ] {
            assert_eq!(lock(&error), error.to_string());
        }
    }

    #[test]
    fn only_a_shutdown_ends_the_app_where_the_start_has_failed() {
        let (quit, ended) = (Quit::default(), Arc::new(AtomicU32::new(0)));
        let rejected = json!({"start_failed": "why"});
        // Before the app exists there is nothing to end.
        assert_eq!(quit.rejects("system.shutdown", "why"), rejected);
        let count = Arc::clone(&ended);
        quit.set(move || {
            count.fetch_add(1, Ordering::SeqCst);
        });
        for call in ["system.status", "system.restart", "owner.recover"] {
            assert_eq!(quit.rejects(call, "why"), rejected);
        }
        assert_eq!(ended.load(Ordering::SeqCst), 0);
        assert_eq!(quit.rejects("system.shutdown", "why"), rejected);
        assert_eq!(ended.load(Ordering::SeqCst), 1);
    }
}
