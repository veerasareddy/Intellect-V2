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
use runtime::engine::{
    DataDir, Engine, EngineError, InstanceLock, RandomIds, Starting, SubscriberId, Subscription,
    SystemClock,
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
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
    subscriptions: BTreeMap<Topic, SubscriberId>,
    /// Of every subscription there was, so an event that comes too late is seen.
    events: Receiver<String>,
    to_events: Sender<String>,
    clock: Arc<SystemClock>,
    store: Arc<MemoryStore>,
    /// After the engine, so that its files are closed when they are removed.
    dir: Temp,
}

impl InProcess {
    /// What the host does after a Restart, a LOAD and a LEAVE. The subscriptions end with their engine.
    fn restart(&mut self) -> Result<(), Box<dyn Error>> {
        let restart = self.engine.shutdown_for_restart();
        self.subscriptions.clear();
        let data = DataDir::open(Some(&self.dir.0))?;
        let lock = InstanceLock::take(&data)?;
        let (clock, store) = (self.clock.clone(), self.store.clone());
        let (starting, ids) = (Starting::default(), Box::new(RandomIds));
        self.engine = Engine::start_locked(lock, &starting, &data, clock, ids, store, restart)?;
        Ok(())
    }

    fn transport(&mut self, call: Value) -> Result<(), EngineError> {
        let read = read_request(call.clone());
        let name = call["op"].as_str().unwrap();
        match read.map_err(|refusal| self.engine.refuse(name, refusal))? {
            TopicCall::Subscribe(TopicList { topics }) => {
                let subscribe = |topic| self.engine.subscribe(topic);
                let unsubscribe = |id| self.engine.unsubscribe(id);
                for (topic, new) in Subscription::to_each(topics, subscribe, unsubscribe)? {
                    if let Some(old) = self.subscriptions.insert(topic, new.id) {
                        unsubscribe(old)?;
                    }
                    let to_events = self.to_events.clone();
                    let messages = new.messages.into_iter();
                    thread::spawn(move || messages.for_each(|it| drop(to_events.send(it))));
                }
                Ok(())
            }
            TopicCall::Unsubscribe(TopicList { topics }) => {
                let mut ended = topics.iter().filter_map(|it| self.subscriptions.remove(it));
                ended.try_for_each(|id| self.engine.unsubscribe(id))
            }
            TopicCall::Resync(OneTopic { topic }) => {
                let current = self.subscriptions.get(&topic);
                self.engine.resync(current.copied())
            }
            TopicCall::Heartbeat(_) => Ok(()),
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
        let (to_events, events) = channel();
        let engine = Engine::start(&data, clock.clone(), Box::new(RandomIds), store.clone())?;
        Ok(Self {
            engine,
            subscriptions: BTreeMap::new(),
            events,
            to_events,
            clock,
            store,
            dir,
        })
    }

    fn request(&mut self, operation: &str, request: &str) -> Result<String, Box<dyn Error>> {
        let request = format!(r#"{{"op":"{operation}","request":{request}}}"#);
        let answer = self.engine.dispatch(&request)?;
        if self.engine.waits_for_stop() && self.engine.restart_asked() {
            self.restart()?;
        }
        Ok(answer)
    }

    fn call(&mut self, call: &str) -> Result<String, Box<dyn Error>> {
        match self.transport(serde_json::from_str(call)?) {
            Err(EngineError::Refused(refusal)) => Ok(serde_json::to_string(&refusal)?),
            done => Ok(done.map(|()| "null".to_owned())?),
        }
    }

    fn event(&mut self) -> Result<String, Box<dyn Error>> {
        Ok(self.events.recv_timeout(Duration::from_secs(60))?)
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
fn t_api_175_owner_set_password_in_process() -> Result<(), Failure> {
    contract_suite::t_api_175_owner_set_password::<InProcess>()
}

#[test]
fn t_api_176_owner_recover_in_process() -> Result<(), Failure> {
    contract_suite::t_api_176_owner_recover::<InProcess>()
}

#[test]
fn t_api_177_owner_new_recovery_code_in_process() -> Result<(), Failure> {
    contract_suite::t_api_177_owner_new_recovery_code::<InProcess>()
}

#[test]
fn t_api_006_system_version_in_process() -> Result<(), Failure> {
    contract_suite::t_api_006_system_version::<InProcess>()
}

#[test]
fn t_api_064_config_schema_in_process() -> Result<(), Failure> {
    contract_suite::t_api_064_config_schema::<InProcess>()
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
fn t_api_067_config_validate_in_process() -> Result<(), Failure> {
    contract_suite::t_api_067_config_validate::<InProcess>()
}

#[test]
fn t_api_068_config_apply_in_process() -> Result<(), Failure> {
    contract_suite::t_api_068_config_apply::<InProcess>()
}

#[test]
fn t_api_069_config_rollback_in_process() -> Result<(), Failure> {
    contract_suite::t_api_069_config_rollback::<InProcess>()
}

#[test]
fn t_api_070_config_versions_in_process() -> Result<(), Failure> {
    contract_suite::t_api_070_config_versions::<InProcess>()
}

#[test]
fn t_api_071_config_export_in_process() -> Result<(), Failure> {
    contract_suite::t_api_071_config_export::<InProcess>()
}

#[test]
fn t_api_072_config_import_in_process() -> Result<(), Failure> {
    contract_suite::t_api_072_config_import::<InProcess>()
}

#[test]
fn t_api_165_topic_config_in_process() -> Result<(), Failure> {
    contract_suite::t_api_165_topic_config::<InProcess>()
}

#[test]
fn t_api_178_owner_finish_setup_in_process() -> Result<(), Failure> {
    contract_suite::t_api_178_owner_finish_setup::<InProcess>()
}

#[test]
fn t_api_009_mode_get_in_process() -> Result<(), Failure> {
    contract_suite::t_api_009_mode_get::<InProcess>()
}

#[test]
fn t_api_011_mode_set_dry_run_in_process() -> Result<(), Failure> {
    contract_suite::t_api_011_mode_set_dry_run::<InProcess>()
}

#[test]
fn t_api_012_mode_set_kill_switch_in_process() -> Result<(), Failure> {
    contract_suite::t_api_012_mode_set_kill_switch::<InProcess>()
}

#[test]
fn t_api_144_topic_mode_in_process() -> Result<(), Failure> {
    contract_suite::t_api_144_topic_mode::<InProcess>()
}

#[test]
fn t_api_121_safety_state_in_process() -> Result<(), Failure> {
    contract_suite::t_api_121_safety_state::<InProcess>()
}

#[test]
fn t_api_122_safety_resume_in_process() -> Result<(), Failure> {
    contract_suite::t_api_122_safety_resume::<InProcess>()
}

#[test]
fn t_api_145_topic_safety_in_process() -> Result<(), Failure> {
    contract_suite::t_api_145_topic_safety::<InProcess>()
}

#[test]
fn t_api_073_alerts_inbox_in_process() -> Result<(), Failure> {
    contract_suite::t_api_073_alerts_inbox::<InProcess>()
}

#[test]
fn t_api_074_alerts_ack_in_process() -> Result<(), Failure> {
    contract_suite::t_api_074_alerts_ack::<InProcess>()
}

#[test]
fn t_api_162_topic_alerts_in_process() -> Result<(), Failure> {
    contract_suite::t_api_162_topic_alerts::<InProcess>()
}

#[test]
fn t_api_079_health_summary_in_process() -> Result<(), Failure> {
    contract_suite::t_api_079_health_summary::<InProcess>()
}

#[test]
fn t_api_080_health_invariants_in_process() -> Result<(), Failure> {
    contract_suite::t_api_080_health_invariants::<InProcess>()
}

#[test]
fn t_api_081_health_latency_in_process() -> Result<(), Failure> {
    contract_suite::t_api_081_health_latency::<InProcess>()
}

#[test]
fn t_api_082_doctor_run_in_process() -> Result<(), Failure> {
    contract_suite::t_api_082_doctor_run::<InProcess>()
}

#[test]
fn t_api_083_doctor_report_in_process() -> Result<(), Failure> {
    contract_suite::t_api_083_doctor_report::<InProcess>()
}

#[test]
fn t_api_163_topic_health_in_process() -> Result<(), Failure> {
    contract_suite::t_api_163_topic_health::<InProcess>()
}

#[test]
fn t_api_164_topic_latency_in_process() -> Result<(), Failure> {
    contract_suite::t_api_164_topic_latency::<InProcess>()
}

#[test]
fn t_api_007_system_restart_in_process() -> Result<(), Failure> {
    contract_suite::stop::t_api_007_system_restart::<InProcess>()
}

#[test]
fn t_api_008_system_shutdown_in_process() -> Result<(), Failure> {
    contract_suite::stop::t_api_008_system_shutdown::<InProcess>()
}

#[test]
fn t_api_008_a_quit_before_the_owner_exists_in_process() -> Result<(), Failure> {
    contract_suite::stop::t_api_008_a_quit_before_the_owner_exists::<InProcess>()
}

#[test]
fn t_api_169_system_answer_stop_in_process() -> Result<(), Failure> {
    contract_suite::stop::t_api_169_system_answer_stop::<InProcess>()
}

#[test]
fn t_api_143_topic_system_in_process() -> Result<(), Failure> {
    contract_suite::stop::t_api_143_topic_system::<InProcess>()
}

#[test]
fn t_api_020_market_quotes_in_process() -> Result<(), Failure> {
    contract_suite::t_api_020_market_quotes::<InProcess>()
}

#[test]
fn t_api_021_market_expiries_in_process() -> Result<(), Failure> {
    contract_suite::t_api_021_market_expiries::<InProcess>()
}

#[test]
fn t_api_022_market_chain_in_process() -> Result<(), Failure> {
    contract_suite::t_api_022_market_chain::<InProcess>()
}

#[test]
fn t_api_023_market_bars_in_process() -> Result<(), Failure> {
    contract_suite::t_api_023_market_bars::<InProcess>()
}

#[test]
fn t_api_024_market_feed_health_in_process() -> Result<(), Failure> {
    contract_suite::t_api_024_market_feed_health::<InProcess>()
}

#[test]
fn t_api_123_market_history_readiness_in_process() -> Result<(), Failure> {
    contract_suite::t_api_123_market_history_readiness::<InProcess>()
}

#[test]
fn t_api_116_market_intelligence_in_process() -> Result<(), Failure> {
    contract_suite::t_api_116_market_intelligence::<InProcess>()
}

#[test]
fn t_api_117_market_strikes_in_process() -> Result<(), Failure> {
    contract_suite::t_api_117_market_strikes::<InProcess>()
}

#[test]
fn t_api_118_market_context_in_process() -> Result<(), Failure> {
    contract_suite::t_api_118_market_context::<InProcess>()
}

#[test]
fn t_api_026_tracking_market_context_in_process() -> Result<(), Failure> {
    contract_suite::t_api_026_tracking_market_context::<InProcess>()
}

#[test]
fn t_api_147_topic_quotes_in_process() -> Result<(), Failure> {
    contract_suite::t_api_147_topic_quotes::<InProcess>()
}

#[test]
fn t_api_148_topic_chain_in_process() -> Result<(), Failure> {
    contract_suite::t_api_148_topic_chain::<InProcess>()
}

#[test]
fn t_api_149_topic_bars_in_process() -> Result<(), Failure> {
    contract_suite::t_api_149_topic_bars::<InProcess>()
}

#[test]
fn t_api_037_positions_list_in_process() -> Result<(), Failure> {
    contract_suite::trades::t_api_037_positions_list::<InProcess>()
}

#[test]
fn t_api_038_positions_limit_exit_in_process() -> Result<(), Failure> {
    contract_suite::owner_commands::t_api_038_positions_limit_exit::<InProcess>()
}

#[test]
fn t_api_039_positions_flatten_in_process() -> Result<(), Failure> {
    contract_suite::owner_commands::t_api_039_positions_flatten::<InProcess>()
}

#[test]
fn t_api_040_positions_flatten_all_in_process() -> Result<(), Failure> {
    contract_suite::owner_commands::t_api_040_positions_flatten_all::<InProcess>()
}

#[test]
fn t_api_041_positions_set_policy_in_process() -> Result<(), Failure> {
    contract_suite::owner_commands::t_api_041_positions_set_policy::<InProcess>()
}

#[test]
fn t_api_168_positions_assign_execution_in_process() -> Result<(), Failure> {
    contract_suite::owner_commands::t_api_168_positions_assign_execution::<InProcess>()
}

#[test]
fn t_api_029_orders_preflight_in_process() -> Result<(), Failure> {
    contract_suite::manual_orders::t_api_029_orders_preflight::<InProcess>()
}

#[test]
fn t_api_030_orders_place_in_process() -> Result<(), Failure> {
    contract_suite::manual_orders::t_api_030_orders_place::<InProcess>()
}

#[test]
fn t_api_031_orders_modify_in_process() -> Result<(), Failure> {
    contract_suite::manual_orders::t_api_031_orders_modify::<InProcess>()
}

#[test]
fn t_api_032_orders_cancel_in_process() -> Result<(), Failure> {
    contract_suite::manual_orders::t_api_032_orders_cancel::<InProcess>()
}

#[test]
fn t_api_033_orders_cancel_all_in_process() -> Result<(), Failure> {
    contract_suite::manual_orders::t_api_033_orders_cancel_all::<InProcess>()
}

#[test]
fn t_api_095_orders_trace_in_process() -> Result<(), Failure> {
    contract_suite::manual_orders::t_api_095_orders_trace::<InProcess>()
}

#[test]
fn t_api_094_orders_owner_resolution_in_process() -> Result<(), Failure> {
    contract_suite::owner_commands::t_api_094_orders_owner_resolution::<InProcess>()
}

#[test]
fn t_api_042_trades_list_in_process() -> Result<(), Failure> {
    contract_suite::trades::t_api_042_trades_list::<InProcess>()
}

#[test]
fn t_api_043_trades_get_in_process() -> Result<(), Failure> {
    contract_suite::trades::t_api_043_trades_get::<InProcess>()
}

#[test]
fn t_api_044_trades_timeline_in_process() -> Result<(), Failure> {
    contract_suite::trades::t_api_044_trades_timeline::<InProcess>()
}

#[test]
fn t_api_115_trades_study_in_process() -> Result<(), Failure> {
    contract_suite::trades::t_api_115_trades_study::<InProcess>()
}

#[test]
fn t_api_045_receipts_get_in_process() -> Result<(), Failure> {
    contract_suite::trades::t_api_045_receipts_get::<InProcess>()
}

#[test]
fn t_api_046_portfolio_summary_in_process() -> Result<(), Failure> {
    contract_suite::trades::t_api_046_portfolio_summary::<InProcess>()
}

#[test]
fn t_api_150_topic_orders_in_process() -> Result<(), Failure> {
    contract_suite::trades::t_api_150_topic_orders::<InProcess>()
}

#[test]
fn t_api_151_topic_positions_in_process() -> Result<(), Failure> {
    contract_suite::trades::t_api_151_topic_positions::<InProcess>()
}

#[test]
fn t_api_153_topic_protection_in_process() -> Result<(), Failure> {
    contract_suite::trades::t_api_153_topic_protection::<InProcess>()
}

#[test]
fn t_api_154_topic_trades_in_process() -> Result<(), Failure> {
    contract_suite::trades::t_api_154_topic_trades::<InProcess>()
}

#[test]
fn t_api_155_topic_receipts_in_process() -> Result<(), Failure> {
    contract_suite::trades::t_api_155_topic_receipts::<InProcess>()
}

#[test]
fn t_api_098_studio_catalogue_in_process() -> Result<(), Failure> {
    contract_suite::studio::t_api_098_studio_catalogue::<InProcess>()
}

#[test]
fn t_api_099_studio_definitions_in_process() -> Result<(), Failure> {
    contract_suite::studio::t_api_099_studio_definitions::<InProcess>()
}

#[test]
fn t_api_179_studio_templates_in_process() -> Result<(), Failure> {
    contract_suite::studio::t_api_179_studio_templates::<InProcess>()
}

#[test]
fn t_api_100_studio_definition_in_process() -> Result<(), Failure> {
    contract_suite::studio::t_api_100_studio_definition::<InProcess>()
}

#[test]
fn t_api_101_studio_create_in_process() -> Result<(), Failure> {
    contract_suite::studio::t_api_101_studio_create::<InProcess>()
}

#[test]
fn t_api_102_studio_duplicate_in_process() -> Result<(), Failure> {
    contract_suite::studio::t_api_102_studio_duplicate::<InProcess>()
}

#[test]
fn t_api_103_studio_save_draft_in_process() -> Result<(), Failure> {
    contract_suite::studio::t_api_103_studio_save_draft::<InProcess>()
}

#[test]
fn t_api_104_studio_rename_in_process() -> Result<(), Failure> {
    contract_suite::studio::t_api_104_studio_rename::<InProcess>()
}

#[test]
fn t_api_119_studio_discard_draft_in_process() -> Result<(), Failure> {
    contract_suite::studio::t_api_119_studio_discard_draft::<InProcess>()
}

#[test]
fn t_api_105_studio_validate_in_process() -> Result<(), Failure> {
    contract_suite::studio::t_api_105_studio_validate::<InProcess>()
}

#[test]
fn t_api_106_studio_preview_in_process() -> Result<(), Failure> {
    contract_suite::studio::t_api_106_studio_preview::<InProcess>()
}

#[test]
fn t_api_107_studio_apply_in_process() -> Result<(), Failure> {
    contract_suite::studio::t_api_107_studio_apply::<InProcess>()
}

#[test]
fn t_api_108_studio_pause_in_process() -> Result<(), Failure> {
    contract_suite::studio::t_api_108_studio_pause::<InProcess>()
}

#[test]
fn t_api_109_studio_resume_in_process() -> Result<(), Failure> {
    contract_suite::studio::t_api_109_studio_resume::<InProcess>()
}

#[test]
fn t_api_110_studio_archive_impact_in_process() -> Result<(), Failure> {
    contract_suite::studio::t_api_110_studio_archive_impact::<InProcess>()
}

#[test]
fn t_api_111_studio_archive_in_process() -> Result<(), Failure> {
    contract_suite::studio::t_api_111_studio_archive::<InProcess>()
}

#[test]
fn t_api_112_studio_restore_in_process() -> Result<(), Failure> {
    contract_suite::studio::t_api_112_studio_restore::<InProcess>()
}

#[test]
fn t_api_160_topic_studio_in_process() -> Result<(), Failure> {
    contract_suite::studio::t_api_160_topic_studio::<InProcess>()
}

#[test]
fn t_api_139_player_sessions_in_process() -> Result<(), Failure> {
    contract_suite::t_api_139_player_sessions::<InProcess>()
}

#[test]
fn t_api_140_player_control_in_process() -> Result<(), Failure> {
    contract_suite::t_api_140_player_control::<InProcess>()
}

#[test]
fn t_api_167_topic_player_in_process() -> Result<(), Failure> {
    contract_suite::t_api_167_topic_player::<InProcess>()
}

#[test]
fn t_api_157_topic_events_in_process() -> Result<(), Failure> {
    contract_suite::t_api_157_topic_events::<InProcess>()
}

#[test]
fn t_apireq_010_every_operation_in_process() -> Result<(), Failure> {
    contract_suite::t_apireq_010_every_operation::<InProcess>()
}

#[test]
fn t_a_018_refusals_in_process() -> Result<(), Failure> {
    contract_suite::t_a_018_refusals::<InProcess>()
}

#[test]
fn t_api_054_scanners_list_in_process() -> Result<(), Failure> {
    contract_suite::decisions::t_api_054_scanners_list::<InProcess>()
}

#[test]
fn t_api_129_signals_tape_in_process() -> Result<(), Failure> {
    contract_suite::decisions::t_api_129_signals_tape::<InProcess>()
}

#[test]
fn t_api_055_decisions_list_in_process() -> Result<(), Failure> {
    contract_suite::decisions::t_api_055_decisions_list::<InProcess>()
}

#[test]
fn t_api_056_decisions_get_in_process() -> Result<(), Failure> {
    contract_suite::decisions::t_api_056_decisions_get::<InProcess>()
}

#[test]
fn t_api_158_topic_decisions_in_process() -> Result<(), Failure> {
    contract_suite::decisions::t_api_158_topic_decisions::<InProcess>()
}

#[test]
fn t_api_159_topic_scanners_in_process() -> Result<(), Failure> {
    contract_suite::decisions::t_api_159_topic_scanners::<InProcess>()
}

#[test]
fn t_api_057_stats_single_in_process() -> Result<(), Failure> {
    contract_suite::summary::t_api_057_stats_single::<InProcess>()
}

#[test]
fn t_api_047_portfolio_growth_in_process() -> Result<(), Failure> {
    contract_suite::summary::t_api_047_portfolio_growth::<InProcess>()
}

#[test]
fn t_api_061_dashboard_summary_in_process() -> Result<(), Failure> {
    contract_suite::summary::t_api_061_dashboard_summary::<InProcess>()
}

#[test]
fn t_api_130_risk_settings_in_process() -> Result<(), Failure> {
    contract_suite::summary::t_api_130_risk_settings::<InProcess>()
}

#[test]
fn t_api_013_venues_list_in_process() -> Result<(), Failure> {
    contract_suite::summary::t_api_013_venues_list::<InProcess>()
}

#[test]
fn t_api_185_topic_risk_in_process() -> Result<(), Failure> {
    contract_suite::summary::t_api_185_topic_risk::<InProcess>()
}
