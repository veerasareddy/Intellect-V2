//! The contract test suite through the program `intellect-headless`, over its pipes. It is not in
//! `contract.rs` because a child holds copies of the open files of its parent for a moment, also of
//! the lock of a data directory: no process both runs an engine and starts children.

#![cfg(test)]
#![forbid(unsafe_code)]

// As in `contract.rs`.
#[path = "../src/contract_suite.rs"]
mod contract_suite;

use contract_suite::{Failure, Transport};
use serde_json::Value;
use std::error::Error;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

/// The limit only turns a wait for ever into a failed test.
const LIMIT: Duration = Duration::from_secs(60);

/// A fresh folder under the system's temporary folder, removed at the end of the test.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The program, which ends with the test.
struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        // Its own end is tested in `headless.rs`. This one cannot take for ever.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Headless {
    _process: Process,
    input: ChildStdin,
    answers: Receiver<Value>,
    events: Receiver<Value>,
    /// After the program, so that its files are closed when they are removed.
    _dir: Temp,
}

impl Headless {
    fn answer(&mut self, line: &str) -> Result<String, Box<dyn Error>> {
        writeln!(self.input, "{line}")?;
        let line = self.answers.recv_timeout(LIMIT)?;
        // Without an answer the line has an `error`.
        let answer = line.get("answer").ok_or_else(|| line.to_string())?;
        Ok(answer.to_string())
    }
}

impl Transport for Headless {
    fn start(test: &str) -> Result<Self, Box<dyn Error>> {
        let name = format!("intellect-contract-suite-{}-{test}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir)?;
        let dir = Temp(dir);
        let mut program = Command::new(env!("CARGO_BIN_EXE_intellect-headless"));
        program.arg("serve").arg(dir.0.join("data"));
        program.stdin(Stdio::piped()).stdout(Stdio::piped());
        // It is killed, so what it keeps in the temporary folder must go with that of the test.
        for name in ["TMPDIR", "TMP", "TEMP"] {
            program.env(name, &dir.0);
        }
        let mut process = Process(program.spawn()?);
        let input = process.0.stdin.take().ok_or("no input")?;
        let output = process.0.stdout.take().ok_or("no output")?;
        let (to_answers, answers) = channel();
        let (to_events, events) = channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let line: Value = serde_json::from_str(&line.unwrap()).unwrap();
                let is_event = line.get("topic").is_some();
                let to = if is_event { &to_events } else { &to_answers };
                let _ = to.send(line);
            }
        });
        Ok(Self {
            _process: process,
            input,
            answers,
            events,
            _dir: dir,
        })
    }

    fn request(&mut self, operation: &str, request: &str) -> Result<String, Box<dyn Error>> {
        self.answer(&format!(r#"{{"op":"{operation}","request":{request}}}"#))
    }

    fn call(&mut self, call: &str) -> Result<String, Box<dyn Error>> {
        self.answer(call)
    }

    fn event(&mut self) -> Result<String, Box<dyn Error>> {
        Ok(self.events.recv_timeout(LIMIT)?.to_string())
    }
}

#[test]
fn t_api_001_owner_create_headless() -> Result<(), Failure> {
    contract_suite::t_api_001_owner_create::<Headless>()
}

#[test]
fn t_api_002_session_login_headless() -> Result<(), Failure> {
    contract_suite::t_api_002_session_login::<Headless>()
}

#[test]
fn t_api_003_session_logout_headless() -> Result<(), Failure> {
    contract_suite::t_api_003_session_logout::<Headless>()
}

#[test]
fn t_api_005_system_status_headless() -> Result<(), Failure> {
    contract_suite::t_api_005_system_status::<Headless>()
}

#[test]
fn t_api_180_owner_confirm_recovery_code_headless() -> Result<(), Failure> {
    contract_suite::t_api_180_owner_confirm_recovery_code::<Headless>()
}

#[test]
fn t_api_175_owner_set_password_headless() -> Result<(), Failure> {
    contract_suite::t_api_175_owner_set_password::<Headless>()
}

#[test]
fn t_api_176_owner_recover_headless() -> Result<(), Failure> {
    contract_suite::t_api_176_owner_recover::<Headless>()
}

#[test]
fn t_api_177_owner_new_recovery_code_headless() -> Result<(), Failure> {
    contract_suite::t_api_177_owner_new_recovery_code::<Headless>()
}

#[test]
fn t_api_006_system_version_headless() -> Result<(), Failure> {
    contract_suite::t_api_006_system_version::<Headless>()
}

#[test]
fn t_api_064_config_schema_headless() -> Result<(), Failure> {
    contract_suite::t_api_064_config_schema::<Headless>()
}

#[test]
fn t_api_065_config_section_headless() -> Result<(), Failure> {
    contract_suite::t_api_065_config_section::<Headless>()
}

#[test]
fn t_api_066_config_save_draft_headless() -> Result<(), Failure> {
    contract_suite::t_api_066_config_save_draft::<Headless>()
}

#[test]
fn t_api_067_config_validate_headless() -> Result<(), Failure> {
    contract_suite::t_api_067_config_validate::<Headless>()
}

#[test]
fn t_api_068_config_apply_headless() -> Result<(), Failure> {
    contract_suite::t_api_068_config_apply::<Headless>()
}

#[test]
fn t_api_069_config_rollback_headless() -> Result<(), Failure> {
    contract_suite::t_api_069_config_rollback::<Headless>()
}

#[test]
fn t_api_070_config_versions_headless() -> Result<(), Failure> {
    contract_suite::t_api_070_config_versions::<Headless>()
}

#[test]
fn t_api_071_config_export_headless() -> Result<(), Failure> {
    contract_suite::t_api_071_config_export::<Headless>()
}

#[test]
fn t_api_072_config_import_headless() -> Result<(), Failure> {
    contract_suite::t_api_072_config_import::<Headless>()
}

#[test]
fn t_api_165_topic_config_headless() -> Result<(), Failure> {
    contract_suite::t_api_165_topic_config::<Headless>()
}

#[test]
fn t_api_178_owner_finish_setup_headless() -> Result<(), Failure> {
    contract_suite::t_api_178_owner_finish_setup::<Headless>()
}

#[test]
fn t_api_009_mode_get_headless() -> Result<(), Failure> {
    contract_suite::t_api_009_mode_get::<Headless>()
}

#[test]
fn t_api_011_mode_set_dry_run_headless() -> Result<(), Failure> {
    contract_suite::t_api_011_mode_set_dry_run::<Headless>()
}

#[test]
fn t_api_012_mode_set_kill_switch_headless() -> Result<(), Failure> {
    contract_suite::t_api_012_mode_set_kill_switch::<Headless>()
}

#[test]
fn t_api_144_topic_mode_headless() -> Result<(), Failure> {
    contract_suite::t_api_144_topic_mode::<Headless>()
}

#[test]
fn t_api_121_safety_state_headless() -> Result<(), Failure> {
    contract_suite::t_api_121_safety_state::<Headless>()
}

#[test]
fn t_api_122_safety_resume_headless() -> Result<(), Failure> {
    contract_suite::t_api_122_safety_resume::<Headless>()
}

#[test]
fn t_api_145_topic_safety_headless() -> Result<(), Failure> {
    contract_suite::t_api_145_topic_safety::<Headless>()
}

#[test]
fn t_api_073_alerts_inbox_headless() -> Result<(), Failure> {
    contract_suite::t_api_073_alerts_inbox::<Headless>()
}

#[test]
fn t_api_074_alerts_ack_headless() -> Result<(), Failure> {
    contract_suite::t_api_074_alerts_ack::<Headless>()
}

#[test]
fn t_api_162_topic_alerts_headless() -> Result<(), Failure> {
    contract_suite::t_api_162_topic_alerts::<Headless>()
}

#[test]
fn t_api_079_health_summary_headless() -> Result<(), Failure> {
    contract_suite::t_api_079_health_summary::<Headless>()
}

#[test]
fn t_api_080_health_invariants_headless() -> Result<(), Failure> {
    contract_suite::t_api_080_health_invariants::<Headless>()
}

#[test]
fn t_api_081_health_latency_headless() -> Result<(), Failure> {
    contract_suite::t_api_081_health_latency::<Headless>()
}

#[test]
fn t_api_082_doctor_run_headless() -> Result<(), Failure> {
    contract_suite::t_api_082_doctor_run::<Headless>()
}

#[test]
fn t_api_083_doctor_report_headless() -> Result<(), Failure> {
    contract_suite::t_api_083_doctor_report::<Headless>()
}

#[test]
fn t_api_163_topic_health_headless() -> Result<(), Failure> {
    contract_suite::t_api_163_topic_health::<Headless>()
}

#[test]
fn t_api_164_topic_latency_headless() -> Result<(), Failure> {
    contract_suite::t_api_164_topic_latency::<Headless>()
}

#[test]
fn t_api_007_system_restart_headless() -> Result<(), Failure> {
    contract_suite::stop::t_api_007_system_restart::<Headless>()
}

#[test]
fn t_api_008_system_shutdown_headless() -> Result<(), Failure> {
    contract_suite::stop::t_api_008_system_shutdown::<Headless>()
}

#[test]
fn t_api_008_a_quit_before_the_owner_exists_headless() -> Result<(), Failure> {
    contract_suite::stop::t_api_008_a_quit_before_the_owner_exists::<Headless>()
}

#[test]
fn t_api_169_system_answer_stop_headless() -> Result<(), Failure> {
    contract_suite::stop::t_api_169_system_answer_stop::<Headless>()
}

#[test]
fn t_api_143_topic_system_headless() -> Result<(), Failure> {
    contract_suite::stop::t_api_143_topic_system::<Headless>()
}

#[test]
fn t_api_020_market_quotes_headless() -> Result<(), Failure> {
    contract_suite::t_api_020_market_quotes::<Headless>()
}

#[test]
fn t_api_021_market_expiries_headless() -> Result<(), Failure> {
    contract_suite::t_api_021_market_expiries::<Headless>()
}

#[test]
fn t_api_022_market_chain_headless() -> Result<(), Failure> {
    contract_suite::t_api_022_market_chain::<Headless>()
}

#[test]
fn t_api_023_market_bars_headless() -> Result<(), Failure> {
    contract_suite::t_api_023_market_bars::<Headless>()
}

#[test]
fn t_api_024_market_feed_health_headless() -> Result<(), Failure> {
    contract_suite::t_api_024_market_feed_health::<Headless>()
}

#[test]
fn t_api_123_market_history_readiness_headless() -> Result<(), Failure> {
    contract_suite::t_api_123_market_history_readiness::<Headless>()
}

#[test]
fn t_api_116_market_intelligence_headless() -> Result<(), Failure> {
    contract_suite::t_api_116_market_intelligence::<Headless>()
}

#[test]
fn t_api_117_market_strikes_headless() -> Result<(), Failure> {
    contract_suite::t_api_117_market_strikes::<Headless>()
}

#[test]
fn t_api_118_market_context_headless() -> Result<(), Failure> {
    contract_suite::t_api_118_market_context::<Headless>()
}

#[test]
fn t_api_026_tracking_market_context_headless() -> Result<(), Failure> {
    contract_suite::t_api_026_tracking_market_context::<Headless>()
}

#[test]
fn t_api_147_topic_quotes_headless() -> Result<(), Failure> {
    contract_suite::t_api_147_topic_quotes::<Headless>()
}

#[test]
fn t_api_148_topic_chain_headless() -> Result<(), Failure> {
    contract_suite::t_api_148_topic_chain::<Headless>()
}

#[test]
fn t_api_149_topic_bars_headless() -> Result<(), Failure> {
    contract_suite::t_api_149_topic_bars::<Headless>()
}

#[test]
fn t_api_037_positions_list_headless() -> Result<(), Failure> {
    contract_suite::trades::t_api_037_positions_list::<Headless>()
}

#[test]
fn t_api_038_positions_limit_exit_headless() -> Result<(), Failure> {
    contract_suite::owner_commands::t_api_038_positions_limit_exit::<Headless>()
}

#[test]
fn t_api_039_positions_flatten_headless() -> Result<(), Failure> {
    contract_suite::owner_commands::t_api_039_positions_flatten::<Headless>()
}

#[test]
fn t_api_040_positions_flatten_all_headless() -> Result<(), Failure> {
    contract_suite::owner_commands::t_api_040_positions_flatten_all::<Headless>()
}

#[test]
fn t_api_041_positions_set_policy_headless() -> Result<(), Failure> {
    contract_suite::owner_commands::t_api_041_positions_set_policy::<Headless>()
}

#[test]
fn t_api_168_positions_assign_execution_headless() -> Result<(), Failure> {
    contract_suite::owner_commands::t_api_168_positions_assign_execution::<Headless>()
}

#[test]
fn t_api_029_orders_preflight_headless() -> Result<(), Failure> {
    contract_suite::manual_orders::t_api_029_orders_preflight::<Headless>()
}

#[test]
fn t_api_030_orders_place_headless() -> Result<(), Failure> {
    contract_suite::manual_orders::t_api_030_orders_place::<Headless>()
}

#[test]
fn t_api_031_orders_modify_headless() -> Result<(), Failure> {
    contract_suite::manual_orders::t_api_031_orders_modify::<Headless>()
}

#[test]
fn t_api_032_orders_cancel_headless() -> Result<(), Failure> {
    contract_suite::manual_orders::t_api_032_orders_cancel::<Headless>()
}

#[test]
fn t_api_033_orders_cancel_all_headless() -> Result<(), Failure> {
    contract_suite::manual_orders::t_api_033_orders_cancel_all::<Headless>()
}

#[test]
fn t_api_095_orders_trace_headless() -> Result<(), Failure> {
    contract_suite::manual_orders::t_api_095_orders_trace::<Headless>()
}

#[test]
fn t_api_094_orders_owner_resolution_headless() -> Result<(), Failure> {
    contract_suite::owner_commands::t_api_094_orders_owner_resolution::<Headless>()
}

#[test]
fn t_api_042_trades_list_headless() -> Result<(), Failure> {
    contract_suite::trades::t_api_042_trades_list::<Headless>()
}

#[test]
fn t_api_043_trades_get_headless() -> Result<(), Failure> {
    contract_suite::trades::t_api_043_trades_get::<Headless>()
}

#[test]
fn t_api_044_trades_timeline_headless() -> Result<(), Failure> {
    contract_suite::trades::t_api_044_trades_timeline::<Headless>()
}

#[test]
fn t_api_115_trades_study_headless() -> Result<(), Failure> {
    contract_suite::trades::t_api_115_trades_study::<Headless>()
}

#[test]
fn t_api_045_receipts_get_headless() -> Result<(), Failure> {
    contract_suite::trades::t_api_045_receipts_get::<Headless>()
}

#[test]
fn t_api_046_portfolio_summary_headless() -> Result<(), Failure> {
    contract_suite::trades::t_api_046_portfolio_summary::<Headless>()
}

#[test]
fn t_api_150_topic_orders_headless() -> Result<(), Failure> {
    contract_suite::trades::t_api_150_topic_orders::<Headless>()
}

#[test]
fn t_api_151_topic_positions_headless() -> Result<(), Failure> {
    contract_suite::trades::t_api_151_topic_positions::<Headless>()
}

#[test]
fn t_api_153_topic_protection_headless() -> Result<(), Failure> {
    contract_suite::trades::t_api_153_topic_protection::<Headless>()
}

#[test]
fn t_api_154_topic_trades_headless() -> Result<(), Failure> {
    contract_suite::trades::t_api_154_topic_trades::<Headless>()
}

#[test]
fn t_api_155_topic_receipts_headless() -> Result<(), Failure> {
    contract_suite::trades::t_api_155_topic_receipts::<Headless>()
}

#[test]
fn t_api_098_studio_catalogue_headless() -> Result<(), Failure> {
    contract_suite::studio::t_api_098_studio_catalogue::<Headless>()
}

#[test]
fn t_api_099_studio_definitions_headless() -> Result<(), Failure> {
    contract_suite::studio::t_api_099_studio_definitions::<Headless>()
}

#[test]
fn t_api_179_studio_templates_headless() -> Result<(), Failure> {
    contract_suite::studio::t_api_179_studio_templates::<Headless>()
}

#[test]
fn t_api_100_studio_definition_headless() -> Result<(), Failure> {
    contract_suite::studio::t_api_100_studio_definition::<Headless>()
}

#[test]
fn t_api_101_studio_create_headless() -> Result<(), Failure> {
    contract_suite::studio::t_api_101_studio_create::<Headless>()
}

#[test]
fn t_api_102_studio_duplicate_headless() -> Result<(), Failure> {
    contract_suite::studio::t_api_102_studio_duplicate::<Headless>()
}

#[test]
fn t_api_103_studio_save_draft_headless() -> Result<(), Failure> {
    contract_suite::studio::t_api_103_studio_save_draft::<Headless>()
}

#[test]
fn t_api_104_studio_rename_headless() -> Result<(), Failure> {
    contract_suite::studio::t_api_104_studio_rename::<Headless>()
}

#[test]
fn t_api_119_studio_discard_draft_headless() -> Result<(), Failure> {
    contract_suite::studio::t_api_119_studio_discard_draft::<Headless>()
}

#[test]
fn t_api_105_studio_validate_headless() -> Result<(), Failure> {
    contract_suite::studio::t_api_105_studio_validate::<Headless>()
}

/// A preview replays a whole session in the program, which in a debug build takes about 14 s of
/// CPU. Two or three at once on a 4-core runner beside the other tests keep an answer past
/// `LIMIT`, so the tests that preview run one after the other, as in `desktop/tests/contract.rs`.
fn one_replay_at_a_time(test: fn() -> Result<(), Failure>) -> Result<(), Failure> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    test()
}
#[test]
fn t_api_106_studio_preview_headless() -> Result<(), Failure> {
    one_replay_at_a_time(contract_suite::studio::t_api_106_studio_preview::<Headless>)
}

#[test]
fn t_api_107_studio_apply_headless() -> Result<(), Failure> {
    one_replay_at_a_time(contract_suite::studio::t_api_107_studio_apply::<Headless>)
}

#[test]
fn t_api_108_studio_pause_headless() -> Result<(), Failure> {
    contract_suite::studio::t_api_108_studio_pause::<Headless>()
}

#[test]
fn t_api_109_studio_resume_headless() -> Result<(), Failure> {
    one_replay_at_a_time(contract_suite::studio::t_api_109_studio_resume::<Headless>)
}

#[test]
fn t_api_110_studio_archive_impact_headless() -> Result<(), Failure> {
    contract_suite::studio::t_api_110_studio_archive_impact::<Headless>()
}

#[test]
fn t_api_111_studio_archive_headless() -> Result<(), Failure> {
    contract_suite::studio::t_api_111_studio_archive::<Headless>()
}

#[test]
fn t_api_112_studio_restore_headless() -> Result<(), Failure> {
    contract_suite::studio::t_api_112_studio_restore::<Headless>()
}

#[test]
fn t_api_160_topic_studio_headless() -> Result<(), Failure> {
    contract_suite::studio::t_api_160_topic_studio::<Headless>()
}

#[test]
fn t_api_139_player_sessions_headless() -> Result<(), Failure> {
    contract_suite::t_api_139_player_sessions::<Headless>()
}

#[test]
fn t_api_140_player_control_headless() -> Result<(), Failure> {
    contract_suite::t_api_140_player_control::<Headless>()
}

#[test]
fn t_api_167_topic_player_headless() -> Result<(), Failure> {
    contract_suite::t_api_167_topic_player::<Headless>()
}

#[test]
fn t_api_157_topic_events_headless() -> Result<(), Failure> {
    contract_suite::t_api_157_topic_events::<Headless>()
}

#[test]
fn t_apireq_010_every_operation_headless() -> Result<(), Failure> {
    contract_suite::t_apireq_010_every_operation::<Headless>()
}

#[test]
fn t_a_018_refusals_headless() -> Result<(), Failure> {
    contract_suite::t_a_018_refusals::<Headless>()
}

#[test]
fn t_api_054_scanners_list_headless() -> Result<(), Failure> {
    contract_suite::decisions::t_api_054_scanners_list::<Headless>()
}

#[test]
fn t_api_129_signals_tape_headless() -> Result<(), Failure> {
    contract_suite::decisions::t_api_129_signals_tape::<Headless>()
}

#[test]
fn t_api_055_decisions_list_headless() -> Result<(), Failure> {
    contract_suite::decisions::t_api_055_decisions_list::<Headless>()
}

#[test]
fn t_api_056_decisions_get_headless() -> Result<(), Failure> {
    contract_suite::decisions::t_api_056_decisions_get::<Headless>()
}

#[test]
fn t_api_158_topic_decisions_headless() -> Result<(), Failure> {
    contract_suite::decisions::t_api_158_topic_decisions::<Headless>()
}

#[test]
fn t_api_159_topic_scanners_headless() -> Result<(), Failure> {
    contract_suite::decisions::t_api_159_topic_scanners::<Headless>()
}

#[test]
fn t_api_057_stats_single_headless() -> Result<(), Failure> {
    contract_suite::summary::t_api_057_stats_single::<Headless>()
}

#[test]
fn t_api_047_portfolio_growth_headless() -> Result<(), Failure> {
    contract_suite::summary::t_api_047_portfolio_growth::<Headless>()
}

#[test]
fn t_api_061_dashboard_summary_headless() -> Result<(), Failure> {
    contract_suite::summary::t_api_061_dashboard_summary::<Headless>()
}

#[test]
fn t_api_130_risk_settings_headless() -> Result<(), Failure> {
    contract_suite::summary::t_api_130_risk_settings::<Headless>()
}

#[test]
fn t_api_013_venues_list_headless() -> Result<(), Failure> {
    contract_suite::summary::t_api_013_venues_list::<Headless>()
}

#[test]
fn t_api_185_topic_risk_headless() -> Result<(), Failure> {
    contract_suite::summary::t_api_185_topic_risk::<Headless>()
}
