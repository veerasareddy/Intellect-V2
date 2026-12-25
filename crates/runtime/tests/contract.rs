//! The contract test suite in process: over the engine handle, as a caller in this program uses it.
//! No test of this file starts a process.

#![cfg(test)]
#![forbid(unsafe_code)]

// Not over the feature: a crate cannot switch on a feature of its own for its tests. A function of
// the suite that no test here calls is dead code, and the gate refuses it.
#[path = "../src/contract_suite.rs"]
mod contract_suite;
#[path = "../src/memory_store.rs"]
mod memory_store;

use api::envelope::read_request;
use api::ops::transport::{OneTopic, Topic, TopicCall, TopicList};
use contract_suite::{Failure, Transport};
use memory_store::MemoryStore;
use runtime::engine::{DataDir, Engine, EngineError, RandomIds, Subscription, SystemClock};
use serde_json::Value;
use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// A fresh folder under the system's temporary folder, removed at the end of the test.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct InProcess {
    engine: Engine,
    /// The last one is the current one. The older ones stay, to show an event that comes too late.
    subscriptions: Vec<Subscription>,
    /// After the engine, so that its files are closed when they are removed.
    _dir: Temp,
}

impl InProcess {
    fn current(&self) -> Result<&Subscription, EngineError> {
        self.subscriptions.last().ok_or(EngineError::NotSubscribed)
    }

    fn transport(&mut self, call: Value) -> Result<(), EngineError> {
        let read = read_request(call.clone());
        let name = call["op"].as_str().unwrap();
        match read.map_err(|refusal| self.engine.refuse(name, refusal))? {
            TopicCall::Subscribe(TopicList { topics }) => {
                for topic in topics {
                    self.subscriptions.push(self.engine.subscribe(topic)?);
                }
                Ok(())
            }
            TopicCall::Unsubscribe(_) => self.engine.unsubscribe(self.current()?.id),
            TopicCall::Resync(OneTopic {
                topic: Topic::Config,
            }) => {
                let current = self.subscriptions.last();
                self.engine.resync(current.map(|current| current.id))
            }
        }
    }
}

impl Transport for InProcess {
    fn start(test: &str) -> Result<Self, Box<dyn Error>> {
        let name = format!("intellect-contract-suite-{}-{test}", std::process::id());
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path)?;
        let dir = Temp(path);
        let data = DataDir::open(Some(&dir.0))?;
        let clock = Arc::new(SystemClock::start());
        let store = Arc::new(MemoryStore::default());
        Ok(Self {
            engine: Engine::start(&data, clock, Box::new(RandomIds), store)?,
            subscriptions: Vec::new(),
            _dir: dir,
        })
    }

    fn request(&mut self, operation: &str, request: &str) -> Result<String, Box<dyn Error>> {
        let request = format!(r#"{{"op":"{operation}","request":{request}}}"#);
        Ok(self.engine.dispatch(&request)?)
    }

    fn call(&mut self, call: &str) -> Result<String, Box<dyn Error>> {
        match self.transport(serde_json::from_str(call)?) {
            Err(EngineError::Refused(refusal)) => Ok(serde_json::to_string(&refusal)?),
            done => Ok(done.map(|()| "null".to_owned())?),
        }
    }

    fn event(&mut self) -> Result<String, Box<dyn Error>> {
        let older = self.subscriptions.iter().rev().skip(1);
        if let Some(late) = older.flat_map(|old| old.messages.try_iter()).next() {
            return Ok(late);
        }
        let messages = &self.current()?.messages;
        Ok(messages.recv_timeout(Duration::from_secs(60))?)
    }
}

#[test]
fn t_api_001_owner_create_in_process() -> Result<(), Failure> {
    contract_suite::t_api_001_owner_create::<InProcess>()
}

#[test]
fn t_api_002_session_login_in_process() -> Result<(), Failure> {
    contract_suite::t_api_002_session_login::<InProcess>()
}

#[test]
fn t_api_003_session_logout_in_process() -> Result<(), Failure> {
    contract_suite::t_api_003_session_logout::<InProcess>()
}

#[test]
fn t_api_005_system_status_in_process() -> Result<(), Failure> {
    contract_suite::t_api_005_system_status::<InProcess>()
}

#[test]
fn t_api_180_owner_confirm_recovery_code_in_process() -> Result<(), Failure> {
    contract_suite::t_api_180_owner_confirm_recovery_code::<InProcess>()
}

#[test]
fn t_api_006_system_version_in_process() -> Result<(), Failure> {
    contract_suite::t_api_006_system_version::<InProcess>()
}

#[test]
fn t_api_065_config_section_in_process() -> Result<(), Failure> {
    contract_suite::t_api_065_config_section::<InProcess>()
}

#[test]
fn t_api_066_config_save_draft_in_process() -> Result<(), Failure> {
    contract_suite::t_api_066_config_save_draft::<InProcess>()
}

#[test]
fn t_api_068_config_apply_in_process() -> Result<(), Failure> {
    contract_suite::t_api_068_config_apply::<InProcess>()
}

#[test]
fn t_api_165_topic_config_in_process() -> Result<(), Failure> {
    contract_suite::t_api_165_topic_config::<InProcess>()
}

#[test]
fn t_apireq_010_every_operation_in_process() -> Result<(), Failure> {
    contract_suite::t_apireq_010_every_operation::<InProcess>()
}

#[test]
fn t_a_018_refusals_in_process() -> Result<(), Failure> {
    contract_suite::t_a_018_refusals::<InProcess>()
}
