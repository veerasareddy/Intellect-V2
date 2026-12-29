//! What a host answers from the moment it has the lock until the engine runs (19 §4): the build, and
//! that the data is checked or brought over from an earlier build. Nothing here needs that data, and
//! nobody can be signed in yet.

use super::{EngineError, Request, version, written};
use api::envelope::{Refusal, read_request};
use api::ops::system::{DataState, SystemStatus, SystemStatusRequest, SystemVersionRequest};
use intellect_core::id::EventId;
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::trading_types::PlatformMode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use storage::paths::{BUILD, COMMIT, build_name};

/// One start of the engine. Each clone tells of the same one.
#[derive(Clone)]
pub struct Starting {
    /// The name of the build that starts.
    pub(super) build: Option<String>,
    is_updating: Arc<AtomicBool>,
    /// The owner has asked to quit; the quit follows the end of the start (19 §4).
    quit_asked: Arc<AtomicBool>,
    /// The newest record from before it.
    last_before: Arc<OnceLock<EventId>>,
}

impl Default for Starting {
    fn default() -> Self {
        Self::of(build_name(BUILD, COMMIT))
    }
}

impl Starting {
    /// The start of the build of this name.
    pub(crate) fn of(build: Option<String>) -> Self {
        Self {
            build,
            is_updating: Arc::default(),
            quit_asked: Arc::default(),
            last_before: Arc::default(),
        }
    }

    /// From here on the start writes records of its own.
    pub(super) fn begins_behind(&self, last: Option<EventId>) {
        if let Some(last) = last {
            self.last_before.get_or_init(|| last);
        }
    }

    pub(super) fn last_before(&self) -> Option<EventId> {
        self.last_before.get().copied()
    }

    /// The data is that of an earlier build, and this one begins to copy it.
    pub(super) fn updates(&self) {
        self.is_updating.store(true, Ordering::SeqCst);
    }

    /// A Quit comes before the data is `READY`. It is kept, and `system.status` says so from now on.
    pub fn quit_follows(&self) {
        self.quit_asked.store(true, Ordering::SeqCst);
    }
    /// Answers a request as `Engine::dispatch` takes it.
    pub fn dispatch(&self, request: &str) -> Result<String, EngineError> {
        let request = serde_json::from_str(request)
            .map_err(|error| Refusal::invalid_shape("request", &error.to_string()))?;
        let Request { op, request } = read_request(request)?;
        match &*op {
            "system.version" => {
                let SystemVersionRequest {} = read_request(request)?;
                written(&version(BUILD, COMMIT))
            }
            "system.status" => {
                let SystemStatusRequest {} = read_request(request)?;
                let data_state = match self.is_updating.load(Ordering::SeqCst) {
                    true => DataState::Updating,
                    false => DataState::Checking,
                };
                written(&SystemStatus {
                    quit_waits: self.quit_asked.load(Ordering::SeqCst).then_some(true),
                    ..SystemStatus::new(data_state)
                })
            }
            _ => Err(Self::not_ready()),
        }
    }

    /// The answer to a call whose shape the host found wrong, as `Engine::refuse` gives it.
    pub fn refuse(call: &str, refusal: Refusal) -> EngineError {
        match call {
            "system.version" | "system.status" => refusal.into(),
            _ => Self::not_ready(),
        }
    }

    /// The answer to every other call.
    pub fn not_ready() -> EngineError {
        let mode = PlatformMode::Booting.to_string();
        let evidence = [("platform_mode", EvidenceValue::Text(mode))];
        Reason::new(ReasonCode::PlatformNotReady, evidence).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::{Temp, call, clock};
    use crate::engine::{Engine, InstanceLock, RandomIds};
    use crate::memory_store::MemoryStore;
    use crate::player::Begin;
    use api::ops::OPERATIONS;
    use serde_json::{Value, json};

    fn answer(starting: &Starting, op: &str, request: Value) -> Value {
        let answer = starting.dispatch(&call(op, request)).unwrap();
        serde_json::from_str(&answer).unwrap()
    }

    fn refusal(starting: &Starting, op: &str, request: Value) -> Value {
        match starting.dispatch(&call(op, request)) {
            Err(EngineError::Refused(refusal)) => json!(refusal),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_start_tells_the_build_and_what_happens_to_the_data_and_refuses_all_else() {
        let starting = Starting::default();
        let seen = starting.clone();
        let versions = json!(version(BUILD, COMMIT));
        for data_state in ["CHECKING", "UPDATING"] {
            assert_eq!(answer(&seen, "system.version", json!({})), versions);
            let status = answer(&seen, "system.status", json!({}));
            // No `owner`: nobody has read yet whether there is one.
            assert_eq!(status, json!({"data_state": data_state}));
            for one in OPERATIONS {
                if ["system.version", "system.status"].contains(&one.name) {
                    let refused = refusal(&seen, one.name, json!({"more": 1}));
                    assert_eq!(refused["reason_code"], "INVALID_SHAPE");
                    continue;
                }
                let expected = json!({
                    "reason_code": "PLATFORM_NOT_READY",
                    "message": "Intellect is still getting ready, so this is not possible yet. \
                                Nothing to do: it goes on by itself as soon as its start has \
                                finished",
                    "evidence": {"platform_mode": "BOOTING"},
                });
                assert_eq!(refusal(&seen, one.name, json!({"more": 1})), expected);
            }
            starting.updates();
        }
    }

    #[test]
    fn a_quit_that_comes_before_the_end_of_the_start_is_told_from_then_on() {
        let starting = Starting::default();
        let seen = starting.clone();
        let status = || answer(&seen, "system.status", json!({}));
        assert_eq!(status(), json!({"data_state": "CHECKING"}));
        starting.quit_follows();
        assert_eq!(
            status(),
            json!({"data_state": "CHECKING", "quit_waits": true})
        );
        // Asked twice, it is still one Quit, and an update that begins does not take it back.
        starting.quit_follows();
        starting.updates();
        assert_eq!(
            status(),
            json!({"data_state": "UPDATING", "quit_waits": true})
        );
    }
    #[test]
    fn a_start_tells_that_it_updates_only_when_the_data_is_that_of_an_older_schema() {
        let temp = Temp::new("tells-the-update");
        let sql = include_str!("../../../../testdata/databases/m1-schema-2.sql");
        storage::sql_for_tests::build(&temp.0, sql).unwrap();
        for data_state in ["UPDATING", "CHECKING"] {
            let starting = Starting::of(Some("2.1.0 0123abc".to_owned()));
            let status = || answer(&starting, "system.status", json!({}));
            assert_eq!(status(), json!({"data_state": "CHECKING"}));
            let lock = InstanceLock::take(&temp.0).unwrap();
            let (ids, store) = (Box::new(RandomIds), Arc::new(MemoryStore::default()));
            let begin = Begin::Normal(None);
            let engine =
                Engine::start_with(lock, &starting, begin, &temp.0, clock(), ids, store).unwrap();
            assert_eq!(status(), json!({"data_state": data_state}));
            engine.shutdown().unwrap();
        }
    }
}
