//! The contract test suite of M0-35 through the bridge of the shell: the real handlers and the
//! real capability check, on the mock runtime of Tauri (T-APIREQ-010). And what only the bridge
//! does: the refusals before the engine, the thread it works on and the end of a subscription.

#![cfg(test)]
#![forbid(unsafe_code)]

use api::envelope::Refusal;
use api::ops::Kind;
use api::ops::session::Secret;
use api::ops::transport::Topic;
use desktop::bridge::{Backend, Bridge};
use runtime::contract_suite::{self, Failure, OWNER, Transport};
use runtime::engine::{
    Clock, DataDir, Engine, EngineError, InstanceLock, MonoNs, RandomIds, Starting, SubscriberId,
    Subscription, SystemClock, TsNs,
};
use runtime::memory_store::MemoryStore;
use runtime::owner::store::{SecretStore, StoreError};
use serde_json::{Value, json};
use std::error::Error;
use std::fs;
use std::sync::atomic::{AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, ThreadId};
use std::time::Duration;
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponse, InvokeResponseBody};
use tauri::test::{INVOKE_KEY, MockRuntime, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{App, WebviewWindow, WebviewWindowBuilder};

/// The limit only turns a wait for ever into a failed test.
const LIMIT: Duration = Duration::from_secs(60);

/// How long a message that must not come is waited for.
const QUIET: Duration = Duration::from_millis(300);

/// The commands of the operations, each with the name of its operation.
const OPERATIONS: [(&str, &str); 46] = [
    ("system_version", "system.version"),
    ("system_status", "system.status"),
    ("system_restart", "system.restart"),
    ("system_shutdown", "system.shutdown"),
    ("system_answer_stop", "system.answer_stop"),
    ("owner_create", "owner.create"),
    ("owner_confirm_recovery_code", "owner.confirm_recovery_code"),
    ("owner_set_password", "owner.set_password"),
    ("owner_recover", "owner.recover"),
    ("owner_new_recovery_code", "owner.new_recovery_code"),
    ("owner_finish_setup", "owner.finish_setup"),
    ("session_login", "session.login"),
    ("session_logout", "session.logout"),
    ("config_schema", "config.schema"),
    ("config_section", "config.section"),
    ("config_save_draft", "config.save_draft"),
    ("config_validate", "config.validate"),
    ("config_apply", "config.apply"),
    ("config_rollback", "config.rollback"),
    ("config_versions", "config.versions"),
    ("config_export", "config.export"),
    ("config_import", "config.import"),
    ("mode_get", "mode.get"),
    ("mode_set_dry_run", "mode.set_dry_run"),
    ("mode_set_kill_switch", "mode.set_kill_switch"),
    ("safety_state", "safety.state"),
    ("safety_resume", "safety.resume"),
    ("alerts_inbox", "alerts.inbox"),
    ("alerts_ack", "alerts.ack"),
    ("health_summary", "health.summary"),
    ("health_invariants", "health.invariants"),
    ("health_latency", "health.latency"),
    ("doctor_run", "doctor.run"),
    ("doctor_report", "doctor.report"),
    ("market_quotes", "market.quotes"),
    ("market_expiries", "market.expiries"),
    ("market_chain", "market.chain"),
    ("market_bars", "market.bars"),
    ("market_feed_health", "market.feed_health"),
    ("market_history_readiness", "market.history_readiness"),
    ("market_intelligence", "market.intelligence"),
    ("market_strikes", "market.strikes"),
    ("market_context", "market.context"),
    ("tracking_market_context", "tracking.market_context"),
    ("player_sessions", "player.sessions"),
    ("player_control", "player.control"),
];

const TRANSPORT: [&str; 4] = ["subscribe", "unsubscribe", "resync", "heartbeat"];

/// Every command, with the name that the engine knows it by.
fn commands() -> impl Iterator<Item = (&'static str, &'static str)> {
    let transport = TRANSPORT.into_iter().map(|call| (call, call));
    OPERATIONS.into_iter().chain(transport)
}

/// A fresh folder under the system's temporary folder, removed at the end of the test.
struct Temp(DataDir);

impl Temp {
    fn new(test: &str) -> Self {
        static FOLDERS: AtomicU32 = AtomicU32::new(0);
        let number = FOLDERS.fetch_add(1, Ordering::Relaxed);
        let name = format!("intellect-bridge-{}-{number}-{test}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        Self(DataDir::open(Some(&dir)).unwrap())
    }

    /// On a first run, so the app is locked. Each test ends its engine itself: the mock app is
    /// never dropped, and it would keep the engine and the folder of its run.
    fn start(&self, store: Arc<MemoryStore>) -> Arc<Engine> {
        let clock = Arc::new(SystemClock::start());
        let engine = Engine::start(&self.0, clock, Box::new(RandomIds), store);
        Arc::new(engine.unwrap())
    }

    /// With an owner whose session is open.
    fn engine(&self) -> Arc<Engine> {
        let engine = self.start(Arc::default());
        assert!(engine.dispatch(OWNER).unwrap().contains("recovery_code"));
        engine
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.path());
    }
}

/// The clock of the bridge. It stands until the test sets it, in seconds, so no page of a slow test
/// falls silent.
#[derive(Default)]
struct ByHand(AtomicI64);

impl Clock for ByHand {
    fn ts_ns(&self) -> TsNs {
        TsNs(self.mono_ns().0)
    }

    fn mono_ns(&self) -> MonoNs {
        MonoNs(self.0.load(Ordering::SeqCst) * 1_000_000_000)
    }
}

fn bridge(engine: Arc<dyn Backend>) -> Bridge {
    Bridge::new(engine, Arc::new(ByHand::default()))
}

/// The app without its screens: the bridge, the capability and the window `main`.
struct Page {
    window: WebviewWindow<MockRuntime>,
    _app: App<MockRuntime>,
    bridge: Bridge,
    /// The messages of the topics.
    events: Receiver<String>,
    heartbeats: Receiver<String>,
}

impl Page {
    fn new(bridge: Bridge) -> Self {
        Self::with(bridge, || {})
    }

    /// `before` runs on the thread that sends a message, before the message is taken.
    fn with(bridge: Bridge, before: impl Fn() + Send + Sync + 'static) -> Self {
        let ((sent, events), (beat, heartbeats)) = (channel(), channel());
        let sent = Mutex::new((sent, beat));
        let builder = mock_builder().channel_interceptor(move |_, _, _, body| {
            before();
            if let InvokeResponseBody::Json(message) = body {
                let (event, heartbeat) = &*sent.lock().unwrap();
                let is_heartbeat = message.contains(r#""kind":"heartbeat""#);
                let to = if is_heartbeat { heartbeat } else { event };
                let _ = to.send(message.clone());
            }
            true
        });
        let app = bridge.attach(builder).build(desktop::context()).unwrap();
        let window = window(&app, "main");
        Self {
            window,
            _app: app,
            bridge,
            events,
            heartbeats,
        }
    }

    /// Calls a command and gives where its answer arrives.
    fn send(&self, command: &str, body: InvokeBody) -> Receiver<InvokeResponse> {
        send(&self.window, command, body)
    }

    /// The text of the answer, or of the rejection.
    fn invoke(&self, command: &str, body: Value) -> Result<String, String> {
        answer(&self.send(command, InvokeBody::Json(body)))
    }

    /// An answer that is JSON.
    fn ask(&self, command: &str, request: Value) -> Value {
        let answer = self.invoke(command, json!({"request": request})).unwrap();
        serde_json::from_str(&answer).unwrap()
    }

    fn subscribe(&self) {
        let answer = self.invoke("subscribe", subscribe_body());
        assert_eq!(answer.as_deref(), Ok("null"));
    }

    fn unsubscribe(&self) {
        let call = json!({"op": "unsubscribe", "topics": ["config"]});
        assert_eq!(self.ask("unsubscribe", call), Value::Null);
    }

    fn resync(&self) -> Result<String, String> {
        let request = json!({"request": {"op": "resync", "topic": "config"}});
        self.invoke("resync", request)
    }

    /// The kind and the `seq` of the next event.
    fn next_step(&self) -> (String, u64) {
        let event: Value = serde_json::from_str(&self.events.recv_timeout(LIMIT).unwrap()).unwrap();
        let kind = event["kind"].as_str().unwrap().to_owned();
        (kind, event["seq"].as_u64().unwrap())
    }

    fn nothing_more(&self) {
        self.events.recv_timeout(QUIET).unwrap_err();
    }

    /// One comes every 2 s.
    fn no_heartbeat(&self, seconds: u64) {
        let came = self.heartbeats.recv_timeout(Duration::from_secs(seconds));
        assert!(came.is_err(), "{came:?}");
    }

    /// An apply of a value outside the bounds: one delta and no commit.
    fn reject(&self, n: u32) {
        let body = json!({"values": {"backups.keep": 2}});
        let saved = self.ask("config_save_draft", envelope(2 * n, body));
        let body = json!({"draft_hash": saved["draft_hash"]});
        self.ask("config_apply", envelope(2 * n + 1, body));
    }
}

fn window(app: &App<MockRuntime>, label: &str) -> WebviewWindow<MockRuntime> {
    let builder = WebviewWindowBuilder::new(app, label, Default::default());
    builder.build().unwrap()
}

fn send(
    window: &WebviewWindow<MockRuntime>,
    command: &str,
    body: InvokeBody,
) -> Receiver<InvokeResponse> {
    let url = if cfg!(windows) {
        "http://tauri.localhost"
    } else {
        "tauri://localhost"
    };
    let request = InvokeRequest {
        cmd: command.to_owned(),
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: url.parse().unwrap(),
        body,
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_owned(),
    };
    let (answered, answers) = channel();
    let respond = Box::new(move |_, _, response, _, _| {
        let _ = answered.send(response);
    });
    window.as_ref().clone().on_message(request, respond);
    answers
}

fn answer(answers: &Receiver<InvokeResponse>) -> Result<String, String> {
    match answers.recv_timeout(LIMIT).unwrap() {
        InvokeResponse::Ok(InvokeResponseBody::Json(answer)) => Ok(answer),
        InvokeResponse::Ok(InvokeResponseBody::Raw(bytes)) => panic!("{bytes:?}"),
        InvokeResponse::Err(error) => Err(error.0.to_string()),
    }
}

fn subscribe_body() -> Value {
    let request = json!({"op": "subscribe", "topics": ["config"]});
    json!({"request": request, "channel": "__CHANNEL__:7"})
}

/// Command `n` has an id and a key of its own.
fn envelope(n: u32, body: Value) -> Value {
    let id = format!("019b76da-a87b-7f5a-875c-{n:012x}");
    let key = format!("{n:064x}");
    json!({"command_id": id, "idempotency_key": key, "body": body})
}

/// The bridge on a real engine, as the suite sees it.
struct Shell {
    page: Page,
    engine: Arc<Engine>,
    store: Arc<MemoryStore>,
    /// After the engine, so that its files are closed when they are removed.
    dir: Temp,
}

impl Shell {
    /// After a Restart, a LOAD and a LEAVE the next process answers, with a page of its own.
    fn restart(&mut self) -> Result<(), Box<dyn Error>> {
        let restart = self.engine.shutdown_for_restart();
        let (lock, clock) = (InstanceLock::take(&self.dir.0)?, SystemClock::start());
        let (clock, ids, store) = (Arc::new(clock), Box::new(RandomIds), self.store.clone());
        let (starting, dir) = (Starting::default(), &self.dir.0);
        let next = Engine::start_locked(lock, &starting, dir, clock, ids, store, restart)?;
        self.engine = Arc::new(next);
        self.page = Page::new(bridge(self.engine.clone()));
        Ok(())
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.engine.shutdown().unwrap();
    }
}

impl Transport for Shell {
    fn start(test: &str) -> Result<Self, Box<dyn Error>> {
        let (dir, store) = (Temp::new(test), Arc::new(MemoryStore::default()));
        let engine = dir.start(store.clone());
        Ok(Self {
            page: Page::new(bridge(engine.clone())),
            engine,
            store,
            dir,
        })
    }

    fn request(&mut self, operation: &str, request: &str) -> Result<String, Box<dyn Error>> {
        let request: Value = serde_json::from_str(request)?;
        let command = operation.replace('.', "_");
        let answer = self.page.invoke(&command, json!({"request": request}))?;
        if self.engine.waits_for_stop() && self.engine.restart_asked() {
            self.restart()?;
        }
        Ok(answer)
    }

    fn call(&mut self, call: &str) -> Result<String, Box<dyn Error>> {
        let request: Value = serde_json::from_str(call)?;
        let command = request["op"].as_str().ok_or("no op")?.to_owned();
        let mut body = json!({"request": request});
        if command == "subscribe" {
            body["channel"] = "__CHANNEL__:7".into();
        }
        Ok(self.page.invoke(&command, body)?)
    }

    fn event(&mut self) -> Result<String, Box<dyn Error>> {
        Ok(self.page.events.recv_timeout(LIMIT)?)
    }
}

#[test]
fn t_apireq_010_system_version_shell() -> Result<(), Failure> {
    contract_suite::t_api_006_system_version::<Shell>()
}

#[test]
fn t_apireq_010_system_status_shell() -> Result<(), Failure> {
    contract_suite::t_api_005_system_status::<Shell>()
}

#[test]
fn t_apireq_010_owner_create_shell() -> Result<(), Failure> {
    contract_suite::t_api_001_owner_create::<Shell>()
}

#[test]
fn t_apireq_010_owner_confirm_recovery_code_shell() -> Result<(), Failure> {
    contract_suite::t_api_180_owner_confirm_recovery_code::<Shell>()
}

#[test]
fn t_apireq_010_owner_set_password_shell() -> Result<(), Failure> {
    contract_suite::t_api_175_owner_set_password::<Shell>()
}

#[test]
fn t_apireq_010_owner_recover_shell() -> Result<(), Failure> {
    contract_suite::t_api_176_owner_recover::<Shell>()
}

#[test]
fn t_apireq_010_owner_new_recovery_code_shell() -> Result<(), Failure> {
    contract_suite::t_api_177_owner_new_recovery_code::<Shell>()
}

#[test]
fn t_apireq_010_owner_finish_setup_shell() -> Result<(), Failure> {
    contract_suite::t_api_178_owner_finish_setup::<Shell>()
}

#[test]
fn t_apireq_010_session_login_shell() -> Result<(), Failure> {
    contract_suite::t_api_002_session_login::<Shell>()
}

#[test]
fn t_apireq_010_session_logout_shell() -> Result<(), Failure> {
    contract_suite::t_api_003_session_logout::<Shell>()
}

#[test]
fn t_apireq_010_config_schema_shell() -> Result<(), Failure> {
    contract_suite::t_api_064_config_schema::<Shell>()
}

#[test]
fn t_apireq_010_config_section_shell() -> Result<(), Failure> {
    contract_suite::t_api_065_config_section::<Shell>()
}

#[test]
fn t_apireq_010_config_save_draft_shell() -> Result<(), Failure> {
    contract_suite::t_api_066_config_save_draft::<Shell>()
}

#[test]
fn t_apireq_010_config_validate_shell() -> Result<(), Failure> {
    contract_suite::t_api_067_config_validate::<Shell>()
}

#[test]
fn t_apireq_010_config_apply_shell() -> Result<(), Failure> {
    contract_suite::t_api_068_config_apply::<Shell>()
}

#[test]
fn t_apireq_010_config_rollback_shell() -> Result<(), Failure> {
    contract_suite::t_api_069_config_rollback::<Shell>()
}

#[test]
fn t_apireq_010_config_versions_shell() -> Result<(), Failure> {
    contract_suite::t_api_070_config_versions::<Shell>()
}

#[test]
fn t_apireq_010_config_export_shell() -> Result<(), Failure> {
    contract_suite::t_api_071_config_export::<Shell>()
}

#[test]
fn t_apireq_010_config_import_shell() -> Result<(), Failure> {
    contract_suite::t_api_072_config_import::<Shell>()
}

#[test]
fn t_apireq_010_topic_config_shell() -> Result<(), Failure> {
    contract_suite::t_api_165_topic_config::<Shell>()
}

#[test]
fn t_apireq_010_mode_get_shell() -> Result<(), Failure> {
    contract_suite::t_api_009_mode_get::<Shell>()
}

#[test]
fn t_apireq_010_mode_set_dry_run_shell() -> Result<(), Failure> {
    contract_suite::t_api_011_mode_set_dry_run::<Shell>()
}

#[test]
fn t_apireq_010_system_restart_shell() -> Result<(), Failure> {
    contract_suite::stop::t_api_007_system_restart::<Shell>()
}

#[test]
fn t_apireq_010_system_shutdown_shell() -> Result<(), Failure> {
    contract_suite::stop::t_api_008_system_shutdown::<Shell>()
}

#[test]
fn t_apireq_010_system_shutdown_before_the_owner_exists_shell() -> Result<(), Failure> {
    contract_suite::stop::t_api_008_a_quit_before_the_owner_exists::<Shell>()
}

#[test]
fn t_apireq_010_system_answer_stop_shell() -> Result<(), Failure> {
    contract_suite::stop::t_api_169_system_answer_stop::<Shell>()
}

#[test]
fn t_apireq_010_topic_system_shell() -> Result<(), Failure> {
    contract_suite::stop::t_api_143_topic_system::<Shell>()
}

#[test]
fn t_apireq_010_mode_set_kill_switch_shell() -> Result<(), Failure> {
    contract_suite::t_api_012_mode_set_kill_switch::<Shell>()
}

#[test]
fn t_apireq_010_topic_mode_shell() -> Result<(), Failure> {
    contract_suite::t_api_144_topic_mode::<Shell>()
}

#[test]
fn t_apireq_010_safety_state_shell() -> Result<(), Failure> {
    contract_suite::t_api_121_safety_state::<Shell>()
}

#[test]
fn t_apireq_010_safety_resume_shell() -> Result<(), Failure> {
    contract_suite::t_api_122_safety_resume::<Shell>()
}

#[test]
fn t_apireq_010_topic_safety_shell() -> Result<(), Failure> {
    contract_suite::t_api_145_topic_safety::<Shell>()
}

#[test]
fn t_apireq_010_alerts_inbox_shell() -> Result<(), Failure> {
    contract_suite::t_api_073_alerts_inbox::<Shell>()
}

#[test]
fn t_apireq_010_alerts_ack_shell() -> Result<(), Failure> {
    contract_suite::t_api_074_alerts_ack::<Shell>()
}

#[test]
fn t_apireq_010_topic_alerts_shell() -> Result<(), Failure> {
    contract_suite::t_api_162_topic_alerts::<Shell>()
}

#[test]
fn t_apireq_010_health_summary_shell() -> Result<(), Failure> {
    contract_suite::t_api_079_health_summary::<Shell>()
}

#[test]
fn t_apireq_010_health_invariants_shell() -> Result<(), Failure> {
    contract_suite::t_api_080_health_invariants::<Shell>()
}

#[test]
fn t_apireq_010_health_latency_shell() -> Result<(), Failure> {
    contract_suite::t_api_081_health_latency::<Shell>()
}

#[test]
fn t_apireq_010_doctor_run_shell() -> Result<(), Failure> {
    contract_suite::t_api_082_doctor_run::<Shell>()
}

#[test]
fn t_apireq_010_doctor_report_shell() -> Result<(), Failure> {
    contract_suite::t_api_083_doctor_report::<Shell>()
}

#[test]
fn t_apireq_010_topic_health_shell() -> Result<(), Failure> {
    contract_suite::t_api_163_topic_health::<Shell>()
}

#[test]
fn t_apireq_010_topic_latency_shell() -> Result<(), Failure> {
    contract_suite::t_api_164_topic_latency::<Shell>()
}

#[test]
fn t_apireq_010_market_quotes_shell() -> Result<(), Failure> {
    contract_suite::t_api_020_market_quotes::<Shell>()
}

#[test]
fn t_apireq_010_market_expiries_shell() -> Result<(), Failure> {
    contract_suite::t_api_021_market_expiries::<Shell>()
}

#[test]
fn t_apireq_010_market_chain_shell() -> Result<(), Failure> {
    contract_suite::t_api_022_market_chain::<Shell>()
}

#[test]
fn t_apireq_010_market_bars_shell() -> Result<(), Failure> {
    contract_suite::t_api_023_market_bars::<Shell>()
}

#[test]
fn t_apireq_010_market_feed_health_shell() -> Result<(), Failure> {
    contract_suite::t_api_024_market_feed_health::<Shell>()
}

#[test]
fn t_apireq_010_market_history_readiness_shell() -> Result<(), Failure> {
    contract_suite::t_api_123_market_history_readiness::<Shell>()
}

#[test]
fn t_apireq_010_market_intelligence_shell() -> Result<(), Failure> {
    contract_suite::t_api_116_market_intelligence::<Shell>()
}

#[test]
fn t_apireq_010_market_strikes_shell() -> Result<(), Failure> {
    contract_suite::t_api_117_market_strikes::<Shell>()
}

#[test]
fn t_apireq_010_market_context_shell() -> Result<(), Failure> {
    contract_suite::t_api_118_market_context::<Shell>()
}

#[test]
fn t_apireq_010_tracking_market_context_shell() -> Result<(), Failure> {
    contract_suite::t_api_026_tracking_market_context::<Shell>()
}

#[test]
fn t_apireq_010_topic_quotes_shell() -> Result<(), Failure> {
    contract_suite::t_api_147_topic_quotes::<Shell>()
}

#[test]
fn t_apireq_010_topic_chain_shell() -> Result<(), Failure> {
    contract_suite::t_api_148_topic_chain::<Shell>()
}

#[test]
fn t_apireq_010_topic_bars_shell() -> Result<(), Failure> {
    contract_suite::t_api_149_topic_bars::<Shell>()
}

#[test]
fn t_apireq_010_positions_list_shell() -> Result<(), Failure> {
    contract_suite::trades::t_api_037_positions_list::<Shell>()
}

#[test]
fn t_apireq_010_positions_limit_exit_shell() -> Result<(), Failure> {
    contract_suite::owner_commands::t_api_038_positions_limit_exit::<Shell>()
}

#[test]
fn t_apireq_010_positions_flatten_shell() -> Result<(), Failure> {
    contract_suite::owner_commands::t_api_039_positions_flatten::<Shell>()
}

#[test]
fn t_apireq_010_positions_flatten_all_shell() -> Result<(), Failure> {
    contract_suite::owner_commands::t_api_040_positions_flatten_all::<Shell>()
}

#[test]
fn t_apireq_010_positions_set_policy_shell() -> Result<(), Failure> {
    contract_suite::owner_commands::t_api_041_positions_set_policy::<Shell>()
}

#[test]
fn t_apireq_010_positions_assign_execution_shell() -> Result<(), Failure> {
    contract_suite::owner_commands::t_api_168_positions_assign_execution::<Shell>()
}

#[test]
fn t_apireq_010_orders_preflight_shell() -> Result<(), Failure> {
    contract_suite::manual_orders::t_api_029_orders_preflight::<Shell>()
}

#[test]
fn t_apireq_010_orders_place_shell() -> Result<(), Failure> {
    contract_suite::manual_orders::t_api_030_orders_place::<Shell>()
}

#[test]
fn t_apireq_010_orders_modify_shell() -> Result<(), Failure> {
    contract_suite::manual_orders::t_api_031_orders_modify::<Shell>()
}

#[test]
fn t_apireq_010_orders_cancel_shell() -> Result<(), Failure> {
    contract_suite::manual_orders::t_api_032_orders_cancel::<Shell>()
}

#[test]
fn t_apireq_010_orders_cancel_all_shell() -> Result<(), Failure> {
    contract_suite::manual_orders::t_api_033_orders_cancel_all::<Shell>()
}

#[test]
fn t_apireq_010_orders_trace_shell() -> Result<(), Failure> {
    contract_suite::manual_orders::t_api_095_orders_trace::<Shell>()
}

#[test]
fn t_apireq_010_orders_owner_resolution_shell() -> Result<(), Failure> {
    contract_suite::owner_commands::t_api_094_orders_owner_resolution::<Shell>()
}

#[test]
fn t_apireq_010_trades_list_shell() -> Result<(), Failure> {
    contract_suite::trades::t_api_042_trades_list::<Shell>()
}

#[test]
fn t_apireq_010_trades_get_shell() -> Result<(), Failure> {
    contract_suite::trades::t_api_043_trades_get::<Shell>()
}

#[test]
fn t_apireq_010_trades_timeline_shell() -> Result<(), Failure> {
    contract_suite::trades::t_api_044_trades_timeline::<Shell>()
}

#[test]
fn t_apireq_010_trades_study_shell() -> Result<(), Failure> {
    contract_suite::trades::t_api_115_trades_study::<Shell>()
}

#[test]
fn t_apireq_010_receipts_get_shell() -> Result<(), Failure> {
    contract_suite::trades::t_api_045_receipts_get::<Shell>()
}

#[test]
fn t_apireq_010_portfolio_summary_shell() -> Result<(), Failure> {
    contract_suite::trades::t_api_046_portfolio_summary::<Shell>()
}

#[test]
fn t_apireq_010_topic_orders_shell() -> Result<(), Failure> {
    contract_suite::trades::t_api_150_topic_orders::<Shell>()
}

#[test]
fn t_apireq_010_topic_positions_shell() -> Result<(), Failure> {
    contract_suite::trades::t_api_151_topic_positions::<Shell>()
}

#[test]
fn t_apireq_010_topic_protection_shell() -> Result<(), Failure> {
    contract_suite::trades::t_api_153_topic_protection::<Shell>()
}

#[test]
fn t_apireq_010_topic_trades_shell() -> Result<(), Failure> {
    contract_suite::trades::t_api_154_topic_trades::<Shell>()
}

#[test]
fn t_apireq_010_topic_receipts_shell() -> Result<(), Failure> {
    contract_suite::trades::t_api_155_topic_receipts::<Shell>()
}

#[test]
fn t_apireq_010_studio_catalogue_shell() -> Result<(), Failure> {
    contract_suite::studio::t_api_098_studio_catalogue::<Shell>()
}

#[test]
fn t_apireq_010_studio_definitions_shell() -> Result<(), Failure> {
    contract_suite::studio::t_api_099_studio_definitions::<Shell>()
}

#[test]
fn t_apireq_010_studio_templates_shell() -> Result<(), Failure> {
    contract_suite::studio::t_api_179_studio_templates::<Shell>()
}

#[test]
fn t_apireq_010_studio_definition_shell() -> Result<(), Failure> {
    contract_suite::studio::t_api_100_studio_definition::<Shell>()
}

#[test]
fn t_apireq_010_studio_create_shell() -> Result<(), Failure> {
    contract_suite::studio::t_api_101_studio_create::<Shell>()
}

#[test]
fn t_apireq_010_studio_duplicate_shell() -> Result<(), Failure> {
    contract_suite::studio::t_api_102_studio_duplicate::<Shell>()
}

#[test]
fn t_apireq_010_studio_save_draft_shell() -> Result<(), Failure> {
    contract_suite::studio::t_api_103_studio_save_draft::<Shell>()
}

#[test]
fn t_apireq_010_studio_rename_shell() -> Result<(), Failure> {
    contract_suite::studio::t_api_104_studio_rename::<Shell>()
}

#[test]
fn t_apireq_010_studio_discard_draft_shell() -> Result<(), Failure> {
    contract_suite::studio::t_api_119_studio_discard_draft::<Shell>()
}

#[test]
fn t_apireq_010_studio_validate_shell() -> Result<(), Failure> {
    contract_suite::studio::t_api_105_studio_validate::<Shell>()
}

/// A preview replays a whole session on the caller's thread, which in a debug build takes about
/// 40 s of a 4-core runner beside the other tests. Two or three at once would share those cores
/// and keep an answer past `LIMIT`, so the tests that preview run one after the other.
fn one_replay_at_a_time(test: fn() -> Result<(), Failure>) -> Result<(), Failure> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    test()
}
#[test]
fn t_apireq_010_studio_preview_shell() -> Result<(), Failure> {
    one_replay_at_a_time(contract_suite::studio::t_api_106_studio_preview::<Shell>)
}

#[test]
fn t_apireq_010_studio_apply_shell() -> Result<(), Failure> {
    one_replay_at_a_time(contract_suite::studio::t_api_107_studio_apply::<Shell>)
}

#[test]
fn t_apireq_010_studio_pause_shell() -> Result<(), Failure> {
    contract_suite::studio::t_api_108_studio_pause::<Shell>()
}

#[test]
fn t_apireq_010_studio_resume_shell() -> Result<(), Failure> {
    one_replay_at_a_time(contract_suite::studio::t_api_109_studio_resume::<Shell>)
}

#[test]
fn t_apireq_010_studio_archive_impact_shell() -> Result<(), Failure> {
    contract_suite::studio::t_api_110_studio_archive_impact::<Shell>()
}

#[test]
fn t_apireq_010_studio_archive_shell() -> Result<(), Failure> {
    contract_suite::studio::t_api_111_studio_archive::<Shell>()
}

#[test]
fn t_apireq_010_studio_restore_shell() -> Result<(), Failure> {
    contract_suite::studio::t_api_112_studio_restore::<Shell>()
}

#[test]
fn t_apireq_010_topic_studio_shell() -> Result<(), Failure> {
    contract_suite::studio::t_api_160_topic_studio::<Shell>()
}

#[test]
fn t_apireq_010_player_sessions_shell() -> Result<(), Failure> {
    contract_suite::t_api_139_player_sessions::<Shell>()
}

#[test]
fn t_apireq_010_player_control_shell() -> Result<(), Failure> {
    contract_suite::t_api_140_player_control::<Shell>()
}

#[test]
fn t_apireq_010_topic_player_shell() -> Result<(), Failure> {
    contract_suite::t_api_167_topic_player::<Shell>()
}

#[test]
fn t_apireq_010_topic_events_shell() -> Result<(), Failure> {
    contract_suite::t_api_157_topic_events::<Shell>()
}

#[test]
fn t_apireq_010_every_operation_shell() -> Result<(), Failure> {
    contract_suite::t_apireq_010_every_operation::<Shell>()
}

#[test]
fn t_apireq_010_refusals_shell() -> Result<(), Failure> {
    contract_suite::t_a_018_refusals::<Shell>()
}

/// Stands where the engine stands and writes down what reaches it. A request waits for the gate.
struct Spy {
    calls: Mutex<Vec<(String, ThreadId)>>,
    reached: Mutex<Sender<()>>,
    gate: Mutex<Receiver<()>>,
    halts: AtomicU64,
    /// How many halts there had been when each entry came.
    since: Mutex<Vec<u64>>,
}

impl Spy {
    /// The spy, where each of its requests is announced, and what lets one request go on. A request
    /// goes on by itself when the last is dropped.
    fn new() -> (Arc<Self>, Receiver<()>, Sender<()>) {
        let (reached, arrivals) = channel();
        let (open, gate) = channel();
        let spy = Self {
            calls: Mutex::new(Vec::new()),
            reached: Mutex::new(reached),
            gate: Mutex::new(gate),
            halts: AtomicU64::new(0),
            since: Mutex::new(Vec::new()),
        };
        (Arc::new(spy), arrivals, open)
    }

    fn note(&self, call: &str) {
        let call = (call.to_owned(), thread::current().id());
        self.calls.lock().unwrap().push(call);
    }

    fn calls(&self) -> Vec<String> {
        let calls = self.calls.lock().unwrap();
        calls.iter().map(|(call, _)| call.clone()).collect()
    }
}

impl Backend for Spy {
    fn dispatch(&self, request: &str) -> Result<String, EngineError> {
        self.note(request);
        let _ = self.reached.lock().unwrap().send(());
        let _ = self.gate.lock().unwrap().recv_timeout(LIMIT);
        Ok("{}".to_owned())
    }

    fn halts(&self) -> u64 {
        self.halts.load(Ordering::SeqCst)
    }

    fn dispatch_since(&self, request: &str, halts: u64) -> Result<String, EngineError> {
        self.since.lock().unwrap().push(halts);
        self.dispatch(request)
    }

    fn subscribe(&self, _: Topic) -> Result<Subscription, EngineError> {
        self.note("subscribe");
        Err(EngineError::Stopped)
    }

    fn unsubscribe(&self, _: SubscriberId) -> Result<(), EngineError> {
        self.note("unsubscribe");
        Ok(())
    }

    fn resync(&self, _: Option<SubscriberId>) -> Result<(), EngineError> {
        self.note("resync");
        Ok(())
    }

    fn refuse(&self, call: &str, refusal: Refusal) -> EngineError {
        self.note(&format!("refuse {call}"));
        refusal.into()
    }
}

/// The arguments of this command with this request. `subscribe` is the one with a second argument.
fn arguments(command: &str, request: Value) -> Value {
    let mut body = json!({"request": request});
    if command == "subscribe" {
        body["channel"] = "__CHANNEL__:7".into();
    }
    body
}

/// Arguments that are none of this command, with the field that the refusal names.
fn wrong_arguments(command: &str) -> Vec<(InvokeBody, &'static str)> {
    let good = good(command);
    let mut more = arguments(command, good.clone());
    more["op"] = "config.apply".into();
    let mut bodies = vec![
        (json!(null), "request"),
        (json!(5), "request"),
        (json!("request"), "request"),
        (json!([good]), "request"),
        (json!({}), "request"),
        (json!({"other": good}), "request"),
        (more, "op"),
    ];
    if command == "subscribe" {
        bodies.push((json!({"request": good}), "channel"));
        for wrong in [json!(7), json!("__CHANNEL__:x")] {
            bodies.push((json!({"request": good, "channel": wrong}), "channel"));
        }
    } else {
        let wrong = json!({"request": good, "channel": "__CHANNEL__:7"});
        bodies.push((wrong, "channel"));
    }
    let bodies = bodies.into_iter();
    let bodies = bodies.map(|(body, field)| (InvokeBody::Json(body), field));
    bodies
        .chain([(InvokeBody::Raw(b"{}".to_vec()), "request")])
        .collect()
}

/// Requests that are none of this command, with the field that the refusal names.
fn wrong_requests(command: &str) -> Vec<(Value, &'static str)> {
    let (wrong, field) = match command {
        "system_version"
        | "system_status"
        | "config_schema"
        | "config_versions"
        | "config_export"
        | "mode_get"
        | "safety_state"
        | "alerts_inbox"
        | "health_summary"
        | "health_invariants"
        | "health_latency"
        | "doctor_report"
        | "market_feed_health"
        | "market_history_readiness"
        | "player_sessions" => (json!({"more": 1}), "request"),
        "alerts_ack" => (envelope(1, json!({"alert_id": 1})), "body"),
        "doctor_run" => (envelope(1, json!({"more": 1})), "body"),
        "market_quotes" => (json!({"symbols": "SPX"}), "request"),
        "market_expiries"
        | "market_intelligence"
        | "market_strikes"
        | "market_context"
        | "tracking_market_context" => (json!({"symbol": 1}), "request"),
        "market_chain" => (json!({"symbol": "SPX"}), "request"),
        "market_bars" => (json!({"symbol": "SPX", "tf": "5m"}), "request"),
        "owner_create" => (envelope(1, json!({"password": "none"})), "body"),
        "owner_confirm_recovery_code" => (envelope(1, json!({"recovery_code": 1})), "body"),
        "owner_set_password" | "owner_recover" => (envelope(1, json!({"password": "a"})), "body"),
        "owner_new_recovery_code" => (envelope(1, json!({"more": 1})), "body"),
        "owner_finish_setup" => (envelope(1, json!({})), "body"),
        "session_login" => (envelope(1, json!({"password": 1})), "body"),
        "session_logout" => (envelope(1, json!({"more": 1})), "body"),
        "config_section" => (json!({"section": 1}), "request"),
        "config_save_draft" => (
            envelope(1, json!({"values": {"backups.keep": 15.5}})),
            "body",
        ),
        "config_validate" | "config_apply" => (envelope(1, json!({"draft_hash": 1})), "body"),
        "config_rollback" => (envelope(1, json!({"version": 1, "values": {}})), "body"),
        "config_import" => (envelope(1, json!({"values": {}})), "body"),
        "player_control" => (envelope(1, json!({"action": "LOAD"})), "body"),
        "system_restart" | "system_shutdown" => (envelope(1, json!({"token": 1})), "body"),
        "system_answer_stop" => (envelope(1, json!({"answer": "QUIT_ANYWAY"})), "body"),
        "mode_set_dry_run" => (envelope(1, json!({"environment": "live"})), "body"),
        "mode_set_kill_switch" => (envelope(1, json!({"engaged": 1})), "body"),
        "safety_resume" => (envelope(1, json!({"reauth": {}})), "body"),
        "subscribe" => (json!({"op": "subscribe", "topics": "config"}), "request"),
        "unsubscribe" => (
            json!({"op": "unsubscribe", "topics": ["wealth"]}),
            "request",
        ),
        "heartbeat" => (json!({"op": "heartbeat", "more": 1}), "request"),
        _ => (json!({"op": "resync", "topics": ["config"]}), "request"),
    };
    let is_command = field == "body";
    let envelope_name = if is_command { "command" } else { "request" };
    let none = [json!(null), json!(5), json!("{}"), json!([])];
    let none = none.into_iter().map(|wrong| (wrong, envelope_name));
    let mut requests: Vec<_> = none.chain([(wrong, field)]).collect();
    if is_command {
        for (field, wrong) in [
            ("more", json!(1)),
            ("command_id", json!("none")),
            ("idempotency_key", json!("none")),
        ] {
            let mut envelope = good(command);
            envelope[field] = wrong;
            requests.push((envelope, field));
        }
    }
    requests
}

/// A request that has the shape of this command.
fn good(command: &str) -> Value {
    match command {
        "system_version"
        | "system_status"
        | "config_schema"
        | "config_versions"
        | "config_export"
        | "mode_get"
        | "safety_state"
        | "market_feed_health"
        | "market_history_readiness"
        | "player_sessions" => json!({}),
        "market_quotes" => json!({"symbols": ["SPX"]}),
        "market_expiries"
        | "market_intelligence"
        | "market_strikes"
        | "market_context"
        | "tracking_market_context" => json!({"symbol": "SPX"}),
        "market_chain" => json!({"symbol": "SPX", "expiry": "20270310"}),
        "market_bars" => json!({"symbol": "SPX", "tf": "5m", "sessions": 1}),
        "owner_create" => envelope(1, json!({"password": "a", "password_again": "b"})),
        "owner_confirm_recovery_code" => envelope(1, json!({"recovery_code": "none"})),
        "owner_set_password" => envelope(1, json!({"password": "a", "password_again": "b"})),
        "owner_recover" => {
            let body = json!({"recovery_code": "a", "password": "b", "password_again": "c"});
            envelope(1, body)
        }
        "owner_new_recovery_code" => envelope(1, json!({})),
        "owner_finish_setup" => envelope(1, json!({"show_again": true})),
        "session_login" => envelope(1, json!({"password": "none"})),
        "session_logout" => envelope(1, json!({})),
        "config_section" => json!({"section": "Updates & Backups"}),
        "config_save_draft" => envelope(1, json!({"values": {}})),
        "config_validate" | "config_apply" => envelope(1, json!({"draft_hash": "none"})),
        "config_rollback" => envelope(1, json!({"version": 9, "values": {}, "base": 9})),
        "config_import" => envelope(1, json!({"bundle": "", "values": {}})),
        "player_control" => envelope(1, json!({"action": "PLAY"})),
        "system_restart" | "system_shutdown" => envelope(1, json!({"token": null})),
        "system_answer_stop" => envelope(1, json!({"answer": "KEEP_RUNNING"})),
        "mode_set_dry_run" => envelope(1, json!({"environment": "paper", "enabled": true})),
        "mode_set_kill_switch" => envelope(1, json!({"engaged": true})),
        "safety_resume" | "doctor_run" => envelope(1, json!({})),
        "alerts_inbox" => json!({"before": null}),
        "alerts_ack" => envelope(
            1,
            json!({"alert_id": "019b76da-a87b-7f5a-875c-0000000000ff"}),
        ),
        "resync" => json!({"op": "resync", "topic": "config"}),
        "heartbeat" => json!({"op": "heartbeat"}),
        op => json!({"op": op, "topics": ["config"]}),
    }
}

/// The refusal has this code, and this text in this field of its evidence.
fn assert_refused(answer: &Result<String, String>, refusal: (&str, &str, &str), case: &str) {
    let (code, field, text) = refusal;
    let answer: Value = serde_json::from_str(answer.as_deref().unwrap()).unwrap();
    assert_eq!(answer["reason_code"], code, "{case}: {answer}");
    assert_eq!(answer["evidence"][field], text, "{case}: {answer}");
}

/// A locked app says only that it is locked, whatever is wrong. An open one names the field.
#[test]
fn a_call_that_is_malformed_is_refused_after_the_check_of_the_session() {
    let dir = Temp::new("malformed");
    let engine = dir.start(Arc::default());
    let page = Page::new(bridge(engine.clone()));
    let free = [
        "system_version",
        "system_status",
        "owner_create",
        "owner_recover",
        "session_login",
        // Nobody owns the app yet.
        "system_shutdown",
        "unsubscribe",
        "heartbeat",
    ];
    for is_locked in [true, false] {
        if !is_locked {
            engine.dispatch(OWNER).unwrap();
        }
        for (command, name) in commands() {
            let requests = wrong_requests(command).into_iter().map(|(request, field)| {
                let body = arguments(command, request);
                (InvokeBody::Json(body), field)
            });
            for (body, field) in wrong_arguments(command).into_iter().chain(requests) {
                let case = format!("{command} {body:?}");
                let expected = if is_locked && !free.contains(&command) {
                    ("NOT_LOGGED_IN", "operation", name)
                } else {
                    ("INVALID_SHAPE", "field", field)
                };
                assert_refused(&answer(&page.send(command, body)), expected, &case);
            }
        }
    }
    engine.shutdown().unwrap();
}

#[test]
fn a_command_reaches_the_engine_as_its_own_operation_with_the_request_as_it_came() {
    let (spy, _, open) = Spy::new();
    drop(open);
    let page = Page::new(bridge(spy.clone()));
    for (command, operation) in OPERATIONS {
        // The last one names another operation: it stays inside `request`, where `api` refuses it.
        for request in [good(command), json!(null), json!({"op": "config.apply"})] {
            page.ask(command, request.clone());
            let reached: Value = serde_json::from_str(spy.calls().last().unwrap()).unwrap();
            assert_eq!(reached, json!({"op": operation, "request": request}));
        }
    }
    assert_eq!(spy.calls().len(), 3 * OPERATIONS.len());
}

/// What the bridge finds wrong never reaches the engine as a request.
#[test]
fn a_call_with_wrong_arguments_or_the_command_of_another_one_is_not_made() {
    let (spy, _, open) = Spy::new();
    drop(open);
    let page = Page::new(bridge(spy.clone()));
    let mut asked = Vec::new();
    for (command, name) in commands() {
        for (body, field) in wrong_arguments(command) {
            let case = format!("{command} {body:?}");
            let refusal = ("INVALID_SHAPE", "field", field);
            assert_refused(&answer(&page.send(command, body)), refusal, &case);
            asked.push(format!("refuse {name}"));
        }
    }
    for command in TRANSPORT {
        for other in TRANSPORT.into_iter().filter(|other| *other != command) {
            let refused = page.invoke(command, arguments(command, good(other)));
            assert_refused(&refused, ("INVALID_SHAPE", "field", "op"), other);
            asked.push(format!("refuse {command}"));
        }
    }
    assert_eq!(spy.calls(), asked);
}

/// A handler that asked the engine where Tauri calls it would hold the window until the answer.
#[test]
fn a_slow_answer_holds_neither_the_window_nor_the_order_of_the_requests() {
    let (spy, arrivals, open) = Spy::new();
    let page = Page::new(bridge(spy.clone()));
    let (returned, calls) = channel();
    // The thread on which Tauri calls the handlers: the one of the window.
    let window = &page.window;
    thread::scope(|scope| {
        scope.spawn(move || {
            let answers: Vec<_> = (0..4)
                .map(|n| {
                    let body = json!({"request": {"section": n.to_string()}});
                    send(window, "config_section", InvokeBody::Json(body))
                })
                .collect();
            returned.send((answers, thread::current().id())).unwrap();
        });
        // All four calls return although the first still waits for its answer.
        let back = calls.recv_timeout(Duration::from_secs(10));
        arrivals.recv_timeout(LIMIT).unwrap();
        // One at a time: the others have not reached the engine.
        assert!(arrivals.recv_timeout(QUIET).is_err());
        assert_eq!(spy.calls().len(), 1);
        drop(open);
        let (answers, thread) = back.expect("a call waited for the engine");
        for answers in answers {
            assert_eq!(answer(&answers).as_deref(), Ok("{}"));
        }
        let handled = spy.calls.lock().unwrap();
        let sections: Vec<_> = handled
            .iter()
            .map(|(call, _)| serde_json::from_str::<Value>(call).unwrap())
            .map(|call| call["request"]["section"].clone())
            .collect();
        assert_eq!(sections, [json!("0"), json!("1"), json!("2"), json!("3")]);
        assert!(handled.iter().all(|(_, on)| *on != thread));
    });
}

#[test]
fn a_call_without_an_answer_is_rejected_with_its_reason() {
    let dir = Temp::new("stopped");
    let engine = dir.engine();
    let page = Page::new(bridge(engine.clone()));
    engine.shutdown().unwrap();
    let stopped = json!("the engine has stopped, and the request is not confirmed").to_string();
    let version = page.invoke("system_version", json!({"request": {}}));
    assert_eq!(version, Err(stopped.clone()));
    assert_eq!(page.invoke("subscribe", subscribe_body()), Err(stopped));

    let clock = Arc::new(ByHand::default());
    let page = Page::new(Bridge::unavailable("why".to_owned(), clock));
    for (command, _) in commands() {
        let body = json!({"request": good(command)});
        assert_eq!(page.invoke(command, body), Err(START_FAILED.to_owned()));
    }
}

/// Quit where no engine runs ends the process at once, and the page still gets the reason (ADR-0044, R12).
#[test]
fn where_the_engine_did_not_start_a_shutdown_ends_the_app() {
    let clock = Arc::new(ByHand::default());
    let (bridge, ended) = (
        Bridge::unavailable("why".to_owned(), clock),
        Arc::new(AtomicU32::new(0)),
    );
    let count = Arc::clone(&ended);
    bridge.ends_with(move || {
        count.fetch_add(1, Ordering::SeqCst);
    });
    let page = Page::new(bridge);
    for (command, _) in commands() {
        let before = ended.load(Ordering::SeqCst);
        let body = json!({"request": good(command)});
        assert_eq!(page.invoke(command, body), Err(START_FAILED.to_owned()));
        let ends = u32::from(command == "system_shutdown");
        assert_eq!(ended.load(Ordering::SeqCst) - before, ends, "{command}");
    }
}
/// What tells a failed start from every other rejection, which is a text.
const START_FAILED: &str = r#"{"start_failed":"why"}"#;

/// The window opens before the data is checked, which can take minutes (04 §6, 19 §4).
#[test]
fn t_api_005_until_the_engine_runs_the_page_hears_what_happens_to_the_data_and_no_more() {
    for has_failed in [false, true] {
        let dir = Temp::new("starting");
        let (end, ends) = channel::<Result<Arc<dyn Backend>, String>>();
        let (clock, early) = (Arc::new(ByHand::default()), Arc::new(Starting::default()));
        let start = move || ends.recv().unwrap();
        let page = Page::new(Bridge::starting(clock, early, start));
        let version = page.ask("system_version", json!({}));
        let checking = json!({"data_state": "CHECKING"});
        assert_eq!(page.ask("system_status", json!({})), checking);
        for (command, _) in commands() {
            let good = page.invoke(command, arguments(command, good(command)));
            let wrong = answer(&page.send(command, InvokeBody::Json(json!({}))));
            let not_ready = ("PLATFORM_NOT_READY", "platform_mode", "BOOTING");
            match command {
                "system_version" | "system_status" => {
                    let shape = ("INVALID_SHAPE", "field", "request");
                    assert_refused(&wrong, shape, command);
                }
                // The page follows nothing yet, so there is nothing to refuse.
                "unsubscribe" | "heartbeat" => assert_eq!(good.as_deref(), Ok("null")),
                _ => {
                    assert_refused(&good, not_ready, command);
                    assert_refused(&wrong, not_ready, command);
                }
            }
        }
        page.nothing_more();

        let engine = (!has_failed).then(|| dir.engine());
        let started = engine.clone().map(|engine| engine as Arc<dyn Backend>);
        end.send(started.ok_or("why".to_owned())).unwrap();
        let status = || page.invoke("system_status", json!({"request": {}}));
        let still = Ok(checking.to_string());
        let ended = (0..1_000).map(|_| status()).find(|status| {
            thread::sleep(Duration::from_millis(1));
            *status != still
        });
        let ended = ended.unwrap();
        let Some(engine) = engine else {
            // Only this says why, because the version was answered before.
            assert_eq!(ended, Err(START_FAILED.to_owned()));
            continue;
        };
        let owner = json!({"state": "PRESENT", "earlier_install": false, "setup_due": true});
        let ready = json!({"data_state": "READY", "owner": owner, "alerts_waiting": 0});
        let mut ended: Value = serde_json::from_str(&ended.unwrap()).unwrap();
        // Those of the calendar now.
        let sessions = ended.as_object_mut().unwrap().remove("sessions").unwrap();
        assert_eq!(sessions["instruments"].as_array().unwrap().len(), 4);
        assert_eq!(ended, ready);
        assert_eq!(page.ask("system_version", json!({})), version);
        page.subscribe();
        assert_eq!(page.next_step(), ("snapshot".to_owned(), 0));
        engine.shutdown().unwrap();
    }
}

/// A store in memory. While `turn` is held, a write waits, and it says that it does.
#[derive(Default)]
struct HeldStore {
    items: MemoryStore,
    turn: Mutex<()>,
    writes: Mutex<Option<Sender<()>>>,
}

impl SecretStore for HeldStore {
    fn read(&self, name: &str) -> Result<Option<Secret>, StoreError> {
        self.items.read(name)
    }

    fn write(&self, name: &str, item: &Secret) -> Result<(), StoreError> {
        if let Some(writes) = &*self.writes.lock().unwrap() {
            let _ = writes.send(());
        }
        let _turn = self.turn.lock().unwrap();
        self.items.write(name, item)
    }
}

/// The password in `OWNER`, and the one that a test puts in its place.
const OLD: &str = "correct horse battery";
const NEW: &str = "staple the battery twice";

fn login(page: &Page, n: u32, password: &str) -> Receiver<InvokeResponse> {
    let request = envelope(n, json!({"password": password}));
    page.send(
        "session_login",
        InvokeBody::Json(json!({"request": request})),
    )
}

/// The answer names its command. A refusal has no such field.
fn assert_done(answer: &Value, n: u32) {
    assert_eq!(answer["command_id"], envelope(n, json!({}))["command_id"]);
}

/// The store holds one change of the password for as long as the test likes. The page gets every
/// other answer at once, that of a sign-in too. A few changes wait, the next one is refused, and
/// the engine stops.
#[test]
fn t_sec_001_a_store_that_hangs_holds_neither_the_bridge_nor_the_kill_switch_nor_the_end() {
    let dir = Temp::new("held-store");
    let store = Arc::new(HeldStore::default());
    let start = || {
        let clock = Arc::new(SystemClock::start());
        Arc::new(Engine::start(&dir.0, clock, Box::new(RandomIds), store.clone()).unwrap())
    };
    let change = |old: &str, new: &str, n: u32| {
        let reauth = json!({"password": old});
        let body = json!({"password": new, "password_again": new, "reauth": reauth});
        InvokeBody::Json(json!({"request": envelope(n, body)}))
    };
    let engine = start();
    engine.dispatch(OWNER).unwrap();
    let page = Page::new(bridge(engine.clone()));
    let (sent, writes) = channel();
    *store.writes.lock().unwrap() = Some(sent);

    let turn = store.turn.lock().unwrap();
    let held = page.send("owner_set_password", change(OLD, NEW, 1));
    writes.recv_timeout(LIMIT).unwrap();
    let engage = envelope(2, json!({"engaged": true}));
    assert_done(&page.ask("mode_set_kill_switch", engage), 2);
    assert_eq!(page.ask("mode_get", json!({}))["kill_switch"], true);
    assert_done(&page.ask("session_logout", envelope(3, json!({}))), 3);
    let entry = answer(&login(&page, 10, OLD)).unwrap();
    assert_done(&serde_json::from_str(&entry).unwrap(), 10);
    let again = |n| page.send("owner_set_password", change(NEW, NEW, n));
    let waiting: Vec<_> = (4..8).map(|n| (n, again(n))).collect();
    let evidence = ("SECRET_STORE_UNAVAILABLE", "problem", "it does not answer");
    assert_refused(&answer(&again(8)), evidence, "a fifth one");
    assert!(held.try_recv().is_err(), "the store still holds it");
    drop(turn);
    for (n, answers) in [(1, held)].into_iter().chain(waiting) {
        let answer = answer(&answers).unwrap();
        assert_done(&serde_json::from_str(&answer).unwrap(), n);
    }

    // Those of the changes that waited.
    while writes.try_recv().is_ok() {}
    let turn = store.turn.lock().unwrap();
    let held = page.send("owner_set_password", change(NEW, OLD, 9));
    writes.recv_timeout(LIMIT).unwrap();
    let (stopped, end) = channel();
    let stopping = engine.clone();
    thread::spawn(move || stopped.send(stopping.shutdown().is_ok()));
    assert_eq!(end.recv_timeout(Duration::from_secs(10)), Ok(true));
    assert!(held.try_recv().is_err(), "the store still holds it");
    drop(turn);
    answer(&held).unwrap_err();
}

/// A preview replays whole days, and the owner can want the kill switch meanwhile.
#[test]
fn t_api_106_no_other_call_waits_for_a_preview() {
    let (spy, arrivals, open) = Spy::new();
    let page = Page::new(bridge(spy.clone()));
    let send = |command: &str, request: Value| {
        page.send(command, InvokeBody::Json(json!({"request": request})))
    };
    let preview = send("studio_preview", envelope(1, json!({"id": "x"})));
    arrivals.recv_timeout(LIMIT).unwrap();
    let kill = send("mode_set_kill_switch", good("mode_set_kill_switch"));
    arrivals.recv_timeout(LIMIT).unwrap();
    let call = spy.calls().last().cloned().unwrap();
    assert!(call.contains("mode.set_kill_switch"), "{call}");
    drop(open);
    for answers in [&preview, &kill] {
        assert_eq!(answer(answers).as_deref(), Ok("{}"));
    }
}

/// The call before them waits for a journal that hangs, for example. "Quit anyway" has to get past it.
#[test]
fn t_fsm_320_the_calls_of_a_stop_wait_behind_no_other_call() {
    let (spy, arrivals, open) = Spy::new();
    let page = Page::new(bridge(spy.clone()));
    let send = |command: &str| {
        let request = json!({"request": good(command)});
        page.send(command, InvokeBody::Json(request))
    };
    let held = send("config_save_draft");
    arrivals.recv_timeout(LIMIT).unwrap();
    let mut stops = Vec::new();
    for command in ["system_shutdown", "system_restart", "system_answer_stop"] {
        stops.push(send(command));
        arrivals.recv_timeout(LIMIT).unwrap();
        let call = spy.calls().last().cloned().unwrap();
        assert!(call.contains(&command.replacen('_', ".", 1)), "{call}");
    }
    // Every other call keeps its place.
    let behind = send("mode_get");
    assert!(arrivals.recv_timeout(QUIET).is_err());
    drop(open);
    for answers in stops.iter().chain([&held, &behind]) {
        assert_eq!(answer(answers).as_deref(), Ok("{}"));
    }
}

/// The third thread waits in the store. The engine writes its mark and ends all the same.
#[test]
fn t_fsm_318_a_planned_stop_waits_for_no_store() {
    let dir = Temp::new("held-stop");
    let store = Arc::new(HeldStore::default());
    let clock = Arc::new(SystemClock::start());
    let engine = Engine::start(&dir.0, clock, Box::new(RandomIds), store.clone());
    let engine = Arc::new(engine.unwrap());
    engine.dispatch(OWNER).unwrap();
    let page = Page::new(bridge(engine.clone()));
    let (sent, writes) = channel();
    *store.writes.lock().unwrap() = Some(sent);
    let turn = store.turn.lock().unwrap();
    let change = json!({"password": NEW, "password_again": NEW, "reauth": {"password": OLD}});
    let request = json!({"request": envelope(1, change)});
    let held = page.send("owner_set_password", InvokeBody::Json(request));
    writes.recv_timeout(LIMIT).unwrap();

    let stop = |n, token: Value| page.ask("system_shutdown", envelope(n, json!({"token": token})));
    let mut done = stop(2, Value::Null);
    // The engine has the time of the computer, so it asks first while the market is open.
    if done["reason_code"] == "STOP_NEEDS_CONFIRMATION" {
        done = stop(3, done["evidence"]["token"].take());
    }
    assert!(done["command_id"].is_string(), "{done}");
    assert!(engine.waits_for_stop());
    engine.shutdown().unwrap();
    assert!(held.try_recv().is_err(), "the store still holds it");
    drop(turn);
    answer(&held).unwrap_err();
}

/// A change of the settings can need the password. While the store holds a new one, the old one
/// counts, and neither the settings nor the kill switch waits.
#[test]
fn t_sec_001_settings_with_a_password_and_the_kill_switch_wait_for_no_store() {
    let raises = json!({"risk.size_on_full_premium": false});
    for command in ["config_apply", "config_rollback", "config_import"] {
        let dir = Temp::new("held-settings");
        let store = Arc::new(HeldStore::default());
        let clock = Arc::new(SystemClock::start());
        let engine = Engine::start(&dir.0, clock, Box::new(RandomIds), store.clone());
        let engine = Arc::new(engine.unwrap());
        engine.dispatch(OWNER).unwrap();
        let page = Page::new(bridge(engine.clone()));
        let reauth = json!({"password": OLD});
        let body = match command {
            "config_apply" => {
                let draft = envelope(1, json!({"values": raises}));
                let hash = page.ask("config_save_draft", draft)["draft_hash"].take();
                json!({"draft_hash": hash, "reauth": reauth})
            }
            "config_rollback" => {
                json!({"version": 1, "values": raises, "base": 1, "reauth": reauth})
            }
            _ => {
                let bundle = page.ask("config_export", json!({}))["bundle"].take();
                json!({"bundle": bundle, "values": raises})
            }
        };
        let send = |command: &str, n: u32, body: Value| {
            let request = json!({"request": envelope(n, body)});
            page.send(command, InvokeBody::Json(request))
        };
        let (sent, writes) = channel();
        *store.writes.lock().unwrap() = Some(sent);
        let turn = store.turn.lock().unwrap();
        let change = json!({"password": NEW, "password_again": NEW, "reauth": {"password": OLD}});
        let held = send("owner_set_password", 2, change);
        writes.recv_timeout(LIMIT).unwrap();
        let settings = send(command, 3, body);
        let engage = envelope(4, json!({"engaged": true}));
        assert_done(&page.ask("mode_set_kill_switch", engage), 4);
        assert_eq!(page.ask("mode_get", json!({}))["kill_switch"], true);
        let read = |answers| serde_json::from_str::<Value>(&answer(answers).unwrap()).unwrap();
        assert_done(&read(&settings), 3);
        assert!(held.try_recv().is_err(), "the store still holds it");
        drop(turn);
        assert_done(&read(&held), 2);
        engine.shutdown().unwrap();
    }
}

/// What a body calls a password or a code. A command with one of these is an entry.
const SECRETS: [&str; 3] = ["`password`", "`recovery_code`", "`reauth`"];

/// The engine names the fields that a request can have when it refuses one that it does not know.
/// A body of several forms names what tells them apart, a field or the word in one, and then the
/// fields of each are asked for.
fn fields(refuse: impl Fn(Value) -> Value) -> String {
    let problem = |request| {
        let refused = refuse(request);
        let problem = refused["evidence"]["problem"].as_str();
        problem.unwrap_or_else(|| panic!("{refused}")).to_owned()
    };
    let quoted = |text: &str, from: usize| -> Vec<String> {
        let words = text.split('`').skip(from).step_by(2);
        words.map(str::to_owned).collect()
    };
    let of_forms = |name: String| {
        let found = problem(json!({"!": 1, name.as_str(): 1}));
        if !found.ends_with("expected variant identifier") {
            return vec![found];
        }
        // This word is none of them, so the refusal names them all.
        let known = quoted(&problem(json!({name.as_str(): "!"})), 3);
        let form = |word| problem(json!({"!": 1, name.as_str(): word}));
        known.into_iter().map(form).collect()
    };
    // It comes before every name, so it is refused before the value beside it is read.
    let first = problem(json!({"!": 1}));
    let found: Vec<_> = match first.starts_with("missing field") {
        true => quoted(&first, 1).into_iter().flat_map(of_forms).collect(),
        false => vec![first],
    };
    for problem in &found {
        assert!(problem.starts_with("unknown field `!`"), "{problem}");
    }
    found.concat()
}

/// So an operation that takes a password one day cannot be left on the first thread.
#[test]
fn t_sec_001_every_operation_that_can_ask_for_a_password_never_goes_to_the_first_thread() {
    let dir = Temp::new("entries");
    let engine = dir.engine();
    let (spy, _arrivals, open) = Spy::new();
    drop(open);
    let page = Page::new(bridge(spy.clone()));
    let mut entries = Vec::new();
    for operation in api::ops::OPERATIONS {
        let name = operation.name;
        let request = |body| match operation.kind {
            Kind::Command => envelope(1, body),
            _ => body,
        };
        if operation.kind == Kind::Event {
            continue;
        }
        page.ask(&name.replace('.', "_"), request(json!({})));
        let is_entry = !std::mem::take(&mut *spy.since.lock().unwrap()).is_empty();
        let fields = fields(|body| {
            let call = json!({"op": name, "request": request(body)}).to_string();
            serde_json::from_str(&engine.dispatch(&call).unwrap()).unwrap()
        });
        let takes_one = SECRETS.iter().any(|field| fields.contains(field));
        assert_eq!(is_entry, takes_one, "{name}: {fields}");
        entries.extend(takes_one.then_some(name));
    }
    assert!(entries.contains(&"config.apply") && entries.contains(&"session.login"));
    // The way out of a played day waits for no sign-in and for no store.
    assert!(!entries.contains(&"player.control"));
    engine.shutdown().unwrap();
}

/// A resume that waited is judged by the halts there were when the owner asked for it.
#[test]
fn t_api_122_an_entry_that_waits_keeps_the_number_of_halts_of_its_arrival() {
    let (spy, arrivals, open) = Spy::new();
    let page = Page::new(bridge(spy.clone()));
    let ask = |command| {
        let request = json!({"request": good(command)});
        page.send(command, InvokeBody::Json(request))
    };
    let first = ask("session_login");
    arrivals.recv_timeout(LIMIT).unwrap();
    let resume = ask("safety_resume");
    // Its turn on the first thread has passed when this one is answered.
    page.unsubscribe();
    spy.halts.store(1, Ordering::SeqCst);
    let later = ask("studio_restore");
    page.unsubscribe();
    // A halt that comes while the first thread is busy is newer than the call behind that.
    let busy = ask("config_schema");
    arrivals.recv_timeout(LIMIT).unwrap();
    let behind = ask("safety_resume");
    spy.halts.store(2, Ordering::SeqCst);
    drop(open);
    for answers in [first, resume, later, busy, behind] {
        assert_eq!(answer(&answers).as_deref(), Ok("{}"));
    }
    assert_eq!(*spy.since.lock().unwrap(), [0, 0, 1, 1]);
}

/// Stands where the engine stands and panics when it is asked for its version.
struct Panics;

impl Backend for Panics {
    fn dispatch(&self, request: &str) -> Result<String, EngineError> {
        assert!(!request.contains("system.version"), "a job panics");
        Ok("{}".to_owned())
    }

    fn halts(&self) -> u64 {
        0
    }

    fn dispatch_since(&self, request: &str, _: u64) -> Result<String, EngineError> {
        self.dispatch(request)
    }

    fn subscribe(&self, _: Topic) -> Result<Subscription, EngineError> {
        Err(EngineError::Stopped)
    }

    fn unsubscribe(&self, _: SubscriberId) -> Result<(), EngineError> {
        Ok(())
    }

    fn resync(&self, _: Option<SubscriberId>) -> Result<(), EngineError> {
        Ok(())
    }

    fn refuse(&self, _: &str, refusal: Refusal) -> EngineError {
        refusal.into()
    }
}

/// The call that panicked, one that may have waited behind it and one that came later.
#[test]
fn after_a_panic_every_call_is_rejected() {
    let page = Page::new(bridge(Arc::new(Panics)));
    let section = || InvokeBody::Json(json!({"request": good("config_section")}));
    let version = InvokeBody::Json(json!({"request": {}}));
    let waiting = [
        page.send("system_version", version),
        page.send("config_section", section()),
    ];
    let stopped = json!("the bridge has stopped, and the request is not confirmed").to_string();
    for answers in waiting {
        assert_eq!(answer(&answers), Err(stopped.clone()));
    }
    let later = page.send("config_section", section());
    assert_eq!(answer(&later), Err(stopped));
}

#[test]
fn a_subscription_is_followed_until_it_ends_and_leaves_no_thread_behind() {
    let dir = Temp::new("follows");
    let engine = dir.engine();
    let page = Page::new(bridge(engine.clone()));
    // This test and the bridge. A thread that forwards a topic holds one more.
    let without = 2;
    let not_subscribed = Err(json!("the subscription has ended").to_string());

    assert_eq!(page.resync(), not_subscribed);
    page.unsubscribe();
    // A topic that is named twice is one subscription.
    let mut twice = subscribe_body();
    twice["request"]["topics"] = json!(["config", "config"]);
    assert_eq!(page.invoke("subscribe", twice).as_deref(), Ok("null"));
    assert_eq!(page.next_step(), ("snapshot".to_owned(), 0));
    page.nothing_more();
    page.subscribe();
    assert_eq!(page.next_step(), ("snapshot".to_owned(), 0));
    assert_eq!(Arc::strong_count(&engine), without + 1);
    assert_eq!(page.resync().as_deref(), Ok("null"));
    assert_eq!(page.next_step(), ("snapshot".to_owned(), 0));
    // The second subscription takes the place of the first: each delta comes once.
    page.subscribe();
    assert_eq!(page.next_step(), ("snapshot".to_owned(), 0));
    assert_eq!(Arc::strong_count(&engine), without + 1);
    page.reject(1);
    assert_eq!(page.next_step(), ("delta".to_owned(), 1));
    page.nothing_more();
    page.reject(2);
    // What happened before the answer is sent, and nothing follows it.
    page.unsubscribe();
    assert_eq!(Arc::strong_count(&engine), without);
    assert_eq!(page.events.try_iter().count(), 1);
    page.reject(3);
    page.nothing_more();
    assert_eq!(page.resync(), not_subscribed);
    engine.shutdown().unwrap();
}

#[test]
fn every_topic_of_a_page_begins_and_ends_by_itself() {
    let dir = Temp::new("topics");
    let engine = dir.engine();
    let page = Page::new(bridge(engine.clone()));
    let (config, spx, vix) = ("config", "quotes:SPX", "quotes:VIX");
    let call = |op: &str, topics: &[&str]| {
        let request = json!({"op": op, "topics": topics});
        page.invoke(op, arguments(op, request))
    };
    let resync = |topic: &str| {
        let request = json!({"op": "resync", "topic": topic});
        page.invoke("resync", json!({"request": request}))
    };
    // One for each topic: the test and the bridge hold the other two.
    let threads = || Arc::strong_count(&engine) - 2;
    let done = Ok("null".to_owned());

    // One that is refused lets none of its call begin.
    let refused = call("subscribe", &[config, spx, "quotes:XSP"]);
    assert_refused(&refused, ("OUT_OF_SCOPE", "value", "XSP"), "XSP");
    assert_eq!(threads(), 0);
    assert_eq!(call("subscribe", &[config, spx]), done);
    assert_eq!(threads(), 2);
    // A later call adds its topics and ends only the subscription that it replaces.
    assert_eq!(call("subscribe", &[spx, vix]), done);
    assert_eq!(threads(), 3);
    // One that was not subscribed is no error.
    assert_eq!(call("unsubscribe", &[spx, "quotes:QQQ"]), done);
    assert_eq!(threads(), 2);
    assert!(resync(spx).is_err());
    assert_eq!([resync(config), resync(vix)], [done.clone(), done]);
    page.bridge.end("main");
    for topic in [config, vix] {
        assert!(resync(topic).is_err());
    }
    assert_eq!(threads(), 0);
    engine.shutdown().unwrap();
}

#[test]
fn the_answer_to_unsubscribe_comes_after_the_last_message() {
    let dir = Temp::new("last-message");
    let engine = dir.engine();
    let (open, gate) = channel::<()>();
    let gate = Mutex::new(gate);
    let page = Page::with(bridge(engine.clone()), move || {
        let _ = gate.lock().unwrap().recv_timeout(LIMIT);
    });
    page.subscribe();
    let call = json!({"request": good("unsubscribe")});
    let answers = page.send("unsubscribe", InvokeBody::Json(call));
    assert!(answers.recv_timeout(QUIET).is_err());
    drop(open);
    assert_eq!(answer(&answers).as_deref(), Ok("null"));
    assert_eq!(page.events.try_iter().count(), 1);
    engine.shutdown().unwrap();
}

/// A reload ends the subscription of its window, and of no other.
#[test]
fn the_end_of_a_page_ends_its_subscription() {
    let dir = Temp::new("page-end");
    let engine = dir.engine();
    let page = Page::new(bridge(engine.clone()));
    page.subscribe();
    assert_eq!(page.next_step(), ("snapshot".to_owned(), 0));
    page.bridge.end("other");
    assert_eq!(page.resync().as_deref(), Ok("null"));
    assert_eq!(Arc::strong_count(&engine), 3);
    page.bridge.end("main");
    // The bridge works in order, so this answer comes after the end.
    assert!(page.resync().is_err());
    assert_eq!(Arc::strong_count(&engine), 2);
    engine.shutdown().unwrap();
}

#[test]
fn a_subscription_that_fell_behind_goes_on_with_a_new_snapshot() {
    const MANY: u32 = 100;
    let dir = Temp::new("behind");
    let engine = dir.engine();
    let (open, gate) = channel::<()>();
    let gate = Mutex::new(gate);
    // The page takes nothing until the gate opens.
    let page = Page::with(bridge(engine.clone()), move || {
        let _ = gate.lock().unwrap().recv_timeout(LIMIT);
    });
    page.subscribe();
    for n in 1..=MANY {
        page.reject(n);
    }
    // The subscription has ended, and the call for a snapshot is no error.
    assert_eq!(page.resync().as_deref(), Ok("null"));
    drop(open);
    assert_eq!(page.next_step(), ("snapshot".to_owned(), 0));
    let mut seq = 0;
    let again = loop {
        let next = page.next_step();
        if next.0 == "snapshot" {
            break next;
        }
        seq += 1;
        assert_eq!(next, ("delta".to_owned(), seq));
    };
    assert!(seq < u64::from(MANY));
    assert_eq!(again, ("snapshot".to_owned(), u64::from(MANY)));
    // The new subscription is the one that the calls name.
    assert_eq!(page.resync().as_deref(), Ok("null"));
    assert_eq!(page.next_step(), ("snapshot".to_owned(), u64::from(MANY)));
    page.reject(MANY + 1);
    assert_eq!(page.next_step(), ("delta".to_owned(), u64::from(MANY) + 1));
    page.unsubscribe();
    assert_eq!(Arc::strong_count(&engine), 2);
    engine.shutdown().unwrap();
}

/// The answer of the page to a heartbeat.
fn heartbeat(page: &Page) -> Receiver<InvokeResponse> {
    let call = json!({"request": good("heartbeat")});
    page.send("heartbeat", InvokeBody::Json(call))
}

/// The topic, the kind and the `seq` of each message that waits. The deltas of the market are left
/// out, because they come when its data does; those of `config` are made by the test.
fn waiting(page: &Page) -> Vec<(String, String, u64)> {
    let read = |event: String| {
        let event: Value = serde_json::from_str(&event).unwrap();
        let text = |field: &str| event[field].as_str().unwrap().to_owned();
        (text("topic"), text("kind"), event["seq"].as_u64().unwrap())
    };
    let events = std::iter::from_fn(|| page.events.recv_timeout(QUIET).ok()).map(read);
    events
        .filter(|(topic, kind, _)| topic == "config" || kind != "delta")
        .collect()
}

/// 19 §5, ADR-0053. A page can fall silent and still run: its window sleeps, or a script holds it.
#[test]
fn a_silent_page_gets_nothing_and_its_next_call_begins_each_topic_with_a_snapshot() {
    let dir = Temp::new("silent");
    let engine = dir.engine();
    let clock = Arc::new(ByHand::default());
    let page = Page::new(Bridge::new(engine.clone(), clock.clone()));
    let set = |seconds| clock.0.store(seconds, Ordering::SeqCst);
    let step = |topic: &str, kind: &str, seq| (topic.to_owned(), kind.to_owned(), seq);
    let answered = |answers| assert_eq!(answer(&answers).as_deref(), Ok("null"));
    // Without a subscription there is nothing to begin.
    answered(heartbeat(&page));
    let topics = ["quotes:SPX", "config"];
    let mut call = subscribe_body();
    call["request"]["topics"] = json!(topics);
    assert_eq!(page.invoke("subscribe", call).as_deref(), Ok("null"));
    let mut begun = waiting(&page);
    begun.sort();
    assert_eq!(
        begun,
        [
            step("config", "snapshot", 0),
            step("quotes:SPX", "snapshot", 0)
        ]
    );
    let heartbeat_came = page.heartbeats.recv_timeout(LIMIT).unwrap();
    assert_eq!(heartbeat_came, r#"{"v":1,"kind":"heartbeat","ts_ns":0}"#);

    // As long as it answers, nothing begins again.
    for seconds in [4, 8] {
        set(seconds);
        answered(heartbeat(&page));
    }
    page.reject(1);
    assert_eq!(waiting(&page), [step("config", "delta", 1)]);

    // Any other call is answered, and is no answer to a heartbeat.
    set(12);
    assert_eq!(page.resync().as_deref(), Ok("null"));
    assert_eq!(waiting(&page), [step("config", "snapshot", 1)]);
    for (request, field) in wrong_requests("heartbeat") {
        let wrong = page.invoke("heartbeat", json!({"request": request}));
        assert_refused(&wrong, ("INVALID_SHAPE", "field", field), "malformed");
    }
    set(13);
    page.reject(2);
    assert_eq!(page.resync().as_deref(), Ok("null"));
    assert_eq!(waiting(&page), []);
    answered(heartbeat(&page));
    let mut again = waiting(&page);
    again.sort();
    let config = step("config", "snapshot", 2);
    assert_eq!(again[0], config);
    assert_eq!(
        (again[1].0.as_str(), again[1].1.as_str()),
        (topics[0], "snapshot")
    );
    assert_eq!(again.len(), 2);
    page.reject(3);
    assert_eq!(waiting(&page), [step("config", "delta", 3)]);

    // A locked app begins nothing, and says why.
    page.ask("session_logout", envelope(901, json!({})));
    set(18);
    let refusal = ("NOT_LOGGED_IN", "operation", "heartbeat");
    assert_refused(&answer(&heartbeat(&page)), refusal, "locked");
    answered(heartbeat(&page));
    assert_eq!(waiting(&page), []);
    engine.shutdown().unwrap();
}

/// The host and the page are judged by the same exchange. Here the host gives these answers and
/// messages to these calls, and in `ui/src/data/host.test.ts` the page makes these calls.
#[test]
fn the_host_keeps_its_part_of_the_exchange_that_the_page_is_tested_with() {
    let steps = include_str!("../../ui/tests/host/heartbeat.json");
    let steps: Vec<Value> = serde_json::from_str(steps).unwrap();
    let dir = Temp::new("exchange");
    let engine = dir.engine();
    let clock = Arc::new(ByHand::default());
    let page = Page::new(Bridge::new(engine.clone(), clock.clone()));
    for step in &steps {
        if let Some(call) = step.get("page") {
            let command = call["command"].as_str().unwrap();
            let body = arguments(command, call["args"]["request"].clone());
            let answer = page.invoke(command, body).unwrap();
            let answer: Value = serde_json::from_str(&answer).unwrap();
            assert_eq!(answer, step["answer"], "{step}");
        } else if let Some(message) = step.get("host") {
            let is_heartbeat = message["kind"] == "heartbeat";
            let from = if is_heartbeat {
                &page.heartbeats
            } else {
                &page.events
            };
            let came = from.recv_timeout(LIMIT).unwrap();
            let mut came: Value = serde_json::from_str(&came).unwrap();
            // The time of the engine is that of the computer.
            assert!(came["ts_ns"].is_i64());
            came["ts_ns"] = 0.into();
            assert_eq!(came, *message);
        } else if let Some(seconds) = step["silent_seconds"].as_i64() {
            clock.0.fetch_add(seconds, Ordering::SeqCst);
            // One can have come before the silence, and none comes in it.
            page.heartbeats.try_iter().for_each(drop);
            page.no_heartbeat(3);
        } else if let Some(seconds) = step["no_heartbeat_seconds"].as_u64() {
            // The clock of the bridge stands, so by the time alone the page is not silent.
            page.no_heartbeat(seconds);
        } else {
            assert_eq!(*step, json!({"signed_out": true}));
            page.ask("session_logout", envelope(901, json!({})));
            // As long as the topic lives, a heartbeat can come.
            no_topic_is_followed(&engine);
            page.heartbeats.try_iter().for_each(drop);
        }
    }
    page.nothing_more();
    engine.shutdown().unwrap();
}

/// The threads of the topics have ended: only the test and the bridge hold the engine.
fn no_topic_is_followed(engine: &Arc<Engine>) {
    let is_so = (0..6_000).any(|_| {
        thread::sleep(Duration::from_millis(10));
        Arc::strong_count(engine) == 2
    });
    assert!(is_so, "a topic is still followed");
}

/// Nobody clicks, so only the end of the heartbeats and the answer to its call tell the page that
/// its figures are old: the hours of the session are over, or the engine has ended.
#[test]
fn a_page_whose_topics_have_ended_gets_no_heartbeat_and_its_call_says_why() {
    for is_stopped in [false, true] {
        let dir = Temp::new("topics-ended");
        let time = Arc::new(ByHand::default());
        let store = Arc::new(MemoryStore::default());
        let engine = Engine::start(&dir.0, time.clone(), Box::new(RandomIds), store);
        let engine = Arc::new(engine.unwrap());
        engine.dispatch(OWNER).unwrap();
        let page = Page::new(bridge(engine.clone()));
        let mut call = subscribe_body();
        call["request"]["topics"] = json!(["config", "quotes:SPX"]);
        assert_eq!(page.invoke("subscribe", call).as_deref(), Ok("null"));
        page.heartbeats.recv_timeout(LIMIT).unwrap();
        assert_eq!(waiting(&page).len(), 2);
        if is_stopped {
            engine.shutdown().unwrap();
            no_topic_is_followed(&engine);
        } else {
            // It is the market that sees it, and `config` has no reason to end.
            time.0.store(13 * 3_600, Ordering::SeqCst);
            while Arc::strong_count(&engine) == 4 {
                thread::sleep(Duration::from_millis(10));
            }
        }
        // What came before the end.
        page.heartbeats
            .try_iter()
            .chain(page.events.try_iter())
            .for_each(drop);
        page.no_heartbeat(5);
        let said = answer(&heartbeat(&page));
        if is_stopped {
            assert!(said.unwrap_err().contains("stopped"));
        } else {
            assert_refused(&said, ("NOT_LOGGED_IN", "operation", "heartbeat"), "over");
            engine.shutdown().unwrap();
        }
        page.nothing_more();
    }
}

/// The page makes no second call while the first one waits for its answer. So the time that the
/// bridge needs for something else must not hold the answer back: it would count as silence.
#[test]
fn a_page_that_answers_does_not_fall_silent_while_the_bridge_is_busy() {
    let dir = Temp::new("heartbeat-busy");
    let engine = dir.engine();
    let clock = Arc::new(ByHand::default());
    let (open, gate) = channel::<()>();
    let gate = Mutex::new(gate);
    let page = Page::with(Bridge::new(engine.clone(), clock.clone()), move || {
        let _ = gate.lock().unwrap().recv_timeout(LIMIT);
    });
    let mut call = subscribe_body();
    call["request"]["topics"] = json!(["config", "quotes:SPX"]);
    assert_eq!(page.invoke("subscribe", call).as_deref(), Ok("null"));
    // It waits for the message that the page has not taken.
    let body = json!({"request": good("unsubscribe")});
    let ended = page.send("unsubscribe", InvokeBody::Json(body));
    for seconds in [4, 8, 12] {
        clock.0.store(seconds, Ordering::SeqCst);
        let answered = heartbeat(&page).recv_timeout(Duration::from_secs(10));
        assert!(matches!(answered, Ok(InvokeResponse::Ok(_))), "{seconds}");
    }
    assert!(ended.recv_timeout(QUIET).is_err());
    drop(open);
    assert_eq!(answer(&ended).as_deref(), Ok("null"));
    // Nothing began again: of `quotes:SPX` only the first one.
    assert_eq!(waiting(&page).len(), 2);
    engine.shutdown().unwrap();
}

/// The page signs out and in again without a reload.
#[test]
fn a_sign_out_ends_the_subscription_and_a_resync_says_so() {
    let dir = Temp::new("sign-out");
    let engine = dir.engine();
    let page = Page::new(bridge(engine.clone()));
    page.subscribe();
    assert_eq!(page.next_step(), ("snapshot".to_owned(), 0));
    page.ask("session_logout", envelope(901, json!({})));
    // The thread that forwards the topic has given up.
    while Arc::strong_count(&engine) > 2 {
        thread::sleep(Duration::from_millis(5));
    }
    let password = json!({"password": "correct horse battery"});
    let signed_in = page.ask("session_login", envelope(902, password));
    assert!(signed_in["reason_code"].is_null(), "{signed_in}");
    assert!(page.resync().is_err());
    // A new subscription goes on as before.
    page.subscribe();
    assert_eq!(page.next_step(), ("snapshot".to_owned(), 0));
    page.unsubscribe();
    engine.shutdown().unwrap();
}

/// The page follows its topics again one after the other. The first one begins while the bridge
/// still knows that the second one has ended.
#[test]
fn each_topic_that_a_page_follows_again_after_a_new_sign_in_begins_at_once() {
    let dir = Temp::new("sign-in-topics");
    let engine = dir.engine();
    let clock = Arc::new(ByHand::default());
    let page = Page::new(Bridge::new(engine.clone(), clock.clone()));
    let topics = ["config", "quotes:SPX"];
    let follow = || {
        for topic in topics {
            let mut call = subscribe_body();
            call["request"]["topics"] = json!([topic]);
            assert_eq!(page.invoke("subscribe", call).as_deref(), Ok("null"));
        }
        // Each topic has a thread of its own, so which one is first is open.
        let mut begun = waiting(&page);
        begun.sort();
        let begun: Vec<_> = begun
            .iter()
            .map(|(topic, kind, _)| (topic.as_str(), kind.as_str()))
            .collect();
        assert_eq!(begun, topics.map(|topic| (topic, "snapshot")));
    };
    follow();
    for (n, away) in [(901, 0), (903, 60)] {
        page.ask("session_logout", envelope(n, json!({})));
        no_topic_is_followed(&engine);
        clock.0.fetch_add(away, Ordering::SeqCst);
        let password = json!({"password": "correct horse battery"});
        page.ask("session_login", envelope(n + 1, password));
        follow();
    }
    page.heartbeats.try_iter().for_each(drop);
    page.heartbeats.recv_timeout(LIMIT).unwrap();
    assert_eq!(answer(&heartbeat(&page)).as_deref(), Ok("null"));
    // Nothing begins a second time.
    assert_eq!(waiting(&page), []);
    engine.shutdown().unwrap();
}

#[test]
fn t_apireq_010_scanners_list_shell() -> Result<(), Failure> {
    contract_suite::decisions::t_api_054_scanners_list::<Shell>()
}

#[test]
fn t_apireq_010_signals_tape_shell() -> Result<(), Failure> {
    contract_suite::decisions::t_api_129_signals_tape::<Shell>()
}

#[test]
fn t_apireq_010_decisions_list_shell() -> Result<(), Failure> {
    contract_suite::decisions::t_api_055_decisions_list::<Shell>()
}

#[test]
fn t_apireq_010_decisions_get_shell() -> Result<(), Failure> {
    contract_suite::decisions::t_api_056_decisions_get::<Shell>()
}

#[test]
fn t_apireq_010_topic_decisions_shell() -> Result<(), Failure> {
    contract_suite::decisions::t_api_158_topic_decisions::<Shell>()
}

#[test]
fn t_apireq_010_topic_scanners_shell() -> Result<(), Failure> {
    contract_suite::decisions::t_api_159_topic_scanners::<Shell>()
}

#[test]
fn t_apireq_010_stats_single_shell() -> Result<(), Failure> {
    contract_suite::summary::t_api_057_stats_single::<Shell>()
}

#[test]
fn t_apireq_010_portfolio_growth_shell() -> Result<(), Failure> {
    contract_suite::summary::t_api_047_portfolio_growth::<Shell>()
}

#[test]
fn t_apireq_010_dashboard_summary_shell() -> Result<(), Failure> {
    contract_suite::summary::t_api_061_dashboard_summary::<Shell>()
}

#[test]
fn t_apireq_010_risk_settings_shell() -> Result<(), Failure> {
    contract_suite::summary::t_api_130_risk_settings::<Shell>()
}

#[test]
fn t_apireq_010_venues_list_shell() -> Result<(), Failure> {
    contract_suite::summary::t_api_013_venues_list::<Shell>()
}

#[test]
fn t_apireq_010_topic_risk_shell() -> Result<(), Failure> {
    contract_suite::summary::t_api_185_topic_risk::<Shell>()
}
