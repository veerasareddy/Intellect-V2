//! The contract test suite in process: over the engine handle, as a caller in this program uses it.
//! No test of this file starts a process.

#![cfg(test)]
#![forbid(unsafe_code)]

// Not over the feature: a crate cannot switch on a feature of its own for its tests. A function of
// the suite that no test here calls is dead code, and the gate refuses it.
#[path = "../src/contract_suite.rs"]
mod contract_suite;

use api::envelope::read_request;
use api::ops::transport::{OneTopic, Topic, TopicCall, TopicList};
use contract_suite::{Failure, Transport};
use runtime::engine::{DataDir, Engine, RandomIds, Subscription, SystemClock};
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
    fn current(&self) -> Result<&Subscription, &'static str> {
        self.subscriptions.last().ok_or("no subscription")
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
        Ok(Self {
            engine: Engine::start(&data, clock, Box::new(RandomIds))?,
            subscriptions: Vec::new(),
            _dir: dir,
        })
    }

    fn request(&mut self, operation: &str, request: &str) -> Result<String, Box<dyn Error>> {
        let request = format!(r#"{{"op":"{operation}","request":{request}}}"#);
        Ok(self.engine.dispatch(&request)?)
    }

    fn call(&mut self, call: &str) -> Result<String, Box<dyn Error>> {
        match read_request(serde_json::from_str(call)?) {
            Err(refusal) => return Ok(serde_json::to_string(&refusal)?),
            Ok(TopicCall::Subscribe(TopicList { topics })) => {
                for topic in topics {
                    self.subscriptions.push(self.engine.subscribe(topic)?);
                }
            }
            Ok(TopicCall::Unsubscribe(_)) => self.engine.unsubscribe(self.current()?.id)?,
            Ok(TopicCall::Resync(OneTopic {
                topic: Topic::Config,
            })) => self.engine.resync(self.current()?.id)?,
        }
        Ok("null".to_owned())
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
