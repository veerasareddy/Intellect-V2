//! What the thread of the journal has reached, for every other thread to read.

use super::JournalError;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

pub(super) struct Progress {
    pub state: Mutex<State>,
    pub changed: Condvar,
}

pub(super) struct State {
    pub durable_seq: u64,
    /// `None` while the thread commits.
    pub end: Option<End>,
    /// A replay waits or runs.
    pub replays: bool,
    /// How many are done.
    pub replayed: u64,
    /// What was handed over does not come back in time (`hang`).
    pub has_given_up: bool,
    /// The `next_seq` that a shutdown has found.
    pub next_at_end: Option<u64>,
}

impl State {
    /// Whether the record with this `seq` is durable. `None` while that can still change.
    pub fn stored(&self, seq: u64) -> Option<Result<(), JournalError>> {
        if self.durable_seq >= seq {
            return Some(Ok(()));
        }
        self.over().map(Err)
    }
}

#[derive(Clone)]
pub(super) enum End {
    Stopped,
    Failed(Arc<rusqlite::Error>),
    Panicked,
}

impl End {
    pub fn error(&self) -> JournalError {
        match self {
            Self::Stopped => JournalError::Stopped,
            Self::Failed(error) => JournalError::Commit(Arc::clone(error)),
            Self::Panicked => JournalError::Panicked,
        }
    }
}

impl Progress {
    pub fn new(durable_seq: u64) -> Self {
        let state = State {
            durable_seq,
            end: None,
            replays: false,
            replayed: 0,
            has_given_up: false,
            next_at_end: None,
        };
        Self {
            state: Mutex::new(state),
            changed: Condvar::new(),
        }
    }

    pub fn change(&self, change: impl FnOnce(&mut State)) {
        change(&mut locked(&self.state));
        self.changed.notify_all();
    }

    pub fn wait_for<T>(&self, ready: impl Fn(&State) -> Option<T>) -> T {
        let mut state = locked(&self.state);
        loop {
            if let Some(value) = ready(&state) {
                return value;
            }
            let changed = self.changed.wait(state);
            state = changed.unwrap_or_else(PoisonError::into_inner);
        }
    }

    pub fn is_running(&self) -> bool {
        let state = locked(&self.state);
        state.over().is_none() && !state.replays
    }

    /// Why nothing more is taken. While the thread still commits and replays nothing, only a
    /// shutdown is a reason.
    pub fn refusal(&self) -> JournalError {
        let state = locked(&self.state);
        if state.replays && !state.has_given_up {
            return JournalError::Replaying;
        }
        state.over().unwrap_or(JournalError::Stopped)
    }
}

pub(super) fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
