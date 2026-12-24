//! The contract test suite of M0-35 through the bridge of the shell: the real handlers and the
//! real capability check, on the mock runtime of Tauri (T-APIREQ-010). And what only the bridge
//! does: the refusals before the engine, the thread it works on and the end of a subscription.

#![cfg(test)]
#![forbid(unsafe_code)]

use api::ops::transport::Topic;
use desktop::bridge::{Backend, Bridge};
use runtime::contract_suite::{self, Failure, Transport};
use runtime::engine::{
    DataDir, Engine, EngineError, RandomIds, SubscriberId, Subscription, SystemClock,
};
use serde_json::{Value, json};
use std::error::Error;
use std::fs;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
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

const COMMANDS: [&str; 7] = [
    "system_version",
    "config_section",
    "config_save_draft",
    "config_apply",
    "subscribe",
    "unsubscribe",
    "resync",
];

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

    fn engine(&self) -> Arc<Engine> {
        let clock = Arc::new(SystemClock::start());
        Arc::new(Engine::start(&self.0, clock, Box::new(RandomIds)).unwrap())
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.path());
    }
}

/// The app without its screens: the bridge, the capability and the window `main`.
struct Page {
    window: WebviewWindow<MockRuntime>,
    app: App<MockRuntime>,
    bridge: Bridge,
    events: Receiver<String>,
}

impl Page {
    fn new(bridge: Bridge) -> Self {
        Self::with(bridge, || {})
    }

    /// `before` runs on the thread that sends a message, before the message is taken.
    fn with(bridge: Bridge, before: impl Fn() + Send + Sync + 'static) -> Self {
        let (sent, events) = channel();
        let sent = Mutex::new(sent);
        let builder = mock_builder().channel_interceptor(move |_, _, _, body| {
            before();
            if let InvokeResponseBody::Json(message) = body {
                let _ = sent.lock().unwrap().send(message.clone());
            }
            true
        });
        let app = bridge.attach(builder).build(desktop::context()).unwrap();
        let window = window(&app, "main");
        Self {
            window,
            app,
            bridge,
            events,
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
    /// After the engine, so that its files are closed when they are removed.
    _dir: Temp,
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.engine.shutdown().unwrap();
    }
}

impl Transport for Shell {
    fn start(test: &str) -> Result<Self, Box<dyn Error>> {
        let dir = Temp::new(test);
        let engine = dir.engine();
        Ok(Self {
            page: Page::new(Bridge::new(engine.clone())),
            engine,
            _dir: dir,
        })
    }

    fn request(&mut self, operation: &str, request: &str) -> Result<String, Box<dyn Error>> {
        let request: Value = serde_json::from_str(request)?;
        let command = operation.replace('.', "_");
        Ok(self.page.invoke(&command, json!({"request": request}))?)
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
fn t_apireq_010_config_section_shell() -> Result<(), Failure> {
    contract_suite::t_api_065_config_section::<Shell>()
}

#[test]
fn t_apireq_010_config_save_draft_shell() -> Result<(), Failure> {
    contract_suite::t_api_066_config_save_draft::<Shell>()
}

#[test]
fn t_apireq_010_config_apply_shell() -> Result<(), Failure> {
    contract_suite::t_api_068_config_apply::<Shell>()
}

#[test]
fn t_apireq_010_topic_config_shell() -> Result<(), Failure> {
    contract_suite::t_api_165_topic_config::<Shell>()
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

    fn subscribe(&self, _: Topic) -> Result<Subscription, EngineError> {
        self.note("subscribe");
        Err(EngineError::Stopped)
    }

    fn unsubscribe(&self, _: SubscriberId) -> Result<(), EngineError> {
        self.note("unsubscribe");
        Ok(())
    }

    fn resync(&self, _: SubscriberId) -> Result<(), EngineError> {
        self.note("resync");
        Ok(())
    }
}

/// Every body that is refused, with the field that the refusal names.
fn malformed(command: &str) -> Vec<(Value, &'static str)> {
    let good = good(command);
    let subscribe = command == "subscribe";
    // `subscribe` is the one command with a second argument, and it needs it.
    let with_request = |request: Value| {
        let mut body = json!({"request": request});
        if subscribe {
            body["channel"] = "__CHANNEL__:7".into();
        }
        body
    };
    let mut more = with_request(good.clone());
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
    let envelope_name = match command {
        "config_save_draft" | "config_apply" => "command",
        _ => "request",
    };
    for wrong in [json!(null), json!(5), json!("{}"), json!([])] {
        bodies.push((with_request(wrong), envelope_name));
    }
    let (wrong, field) = match command {
        "system_version" => (json!({"more": 1}), "request"),
        "config_section" => (json!({"section": 1}), "request"),
        "config_save_draft" => (envelope(1, json!({"values": {"backups.keep": []}})), "body"),
        "config_apply" => (envelope(1, json!({"draft_hash": 1})), "body"),
        "subscribe" => (json!({"op": "subscribe", "topics": "config"}), "request"),
        "unsubscribe" => (
            json!({"op": "unsubscribe", "topics": ["orders"]}),
            "request",
        ),
        _ => (json!({"op": "resync", "topics": ["config"]}), "request"),
    };
    bodies.push((with_request(wrong), field));
    if subscribe {
        bodies.push((json!({"request": good}), "channel"));
        for wrong in [json!(7), json!("__CHANNEL__:x")] {
            bodies.push((json!({"request": good, "channel": wrong}), "channel"));
        }
    } else {
        let wrong = json!({"request": good, "channel": "__CHANNEL__:7"});
        bodies.push((wrong, "channel"));
    }
    bodies
}

/// A request of this command that the engine gets.
fn good(command: &str) -> Value {
    match command {
        "system_version" => json!({}),
        "config_section" => json!({"section": "Updates & Backups"}),
        "config_save_draft" => envelope(1, json!({"values": {}})),
        "config_apply" => envelope(1, json!({"draft_hash": "none"})),
        "resync" => json!({"op": "resync", "topic": "config"}),
        op => json!({"op": op, "topics": ["config"]}),
    }
}

fn assert_invalid_shape(answer: &Result<String, String>, field: &str, case: &str) {
    let answer: Value = serde_json::from_str(answer.as_deref().unwrap()).unwrap();
    assert_eq!(answer["reason_code"], "INVALID_SHAPE", "{case}: {answer}");
    assert_eq!(answer["evidence"]["field"], field, "{case}: {answer}");
}

#[test]
fn a_malformed_body_is_refused_by_each_command_and_the_engine_is_not_called() {
    let (spy, _, open) = Spy::new();
    drop(open);
    let page = Page::new(Bridge::new(spy.clone()));
    for command in COMMANDS {
        for (body, field) in malformed(command) {
            let case = format!("{command} {body}");
            assert_invalid_shape(&page.invoke(command, body), field, &case);
        }
        let raw = answer(&page.send(command, InvokeBody::Raw(b"{}".to_vec())));
        assert_invalid_shape(&raw, "request", command);
    }
    assert!(spy.calls().is_empty(), "{:?}", spy.calls());
    // The same spy does get what is well formed.
    for command in [
        "system_version",
        "config_section",
        "config_save_draft",
        "config_apply",
    ] {
        let answer = page.invoke(command, json!({"request": good(command)}));
        assert_eq!(answer.as_deref(), Ok("{}"));
    }
    assert_eq!(spy.calls().len(), 4);
}

#[test]
fn a_command_reaches_the_engine_as_its_own_operation_with_the_body_as_it_came() {
    let (spy, _, open) = Spy::new();
    drop(open);
    let page = Page::new(Bridge::new(spy.clone()));
    let operations = [
        ("system_version", "system.version"),
        ("config_section", "config.section"),
        ("config_save_draft", "config.save_draft"),
        ("config_apply", "config.apply"),
    ];
    for (command, operation) in operations {
        page.ask(command, good(command));
        let reached: Value = serde_json::from_str(spy.calls().last().unwrap()).unwrap();
        assert_eq!(reached, json!({"op": operation, "request": good(command)}));
    }
    // A request that names another operation stays inside `request`, where `api` refuses it.
    let request = json!({"section": "x", "op": "config.apply"});
    let refused = page.invoke("config_section", json!({"request": request}));
    assert_invalid_shape(&refused, "request", "a second name");
    // A transport call through the command of another one is refused too.
    for command in ["subscribe", "unsubscribe", "resync"] {
        for other in ["subscribe", "unsubscribe", "resync"] {
            if command != other {
                let mut body = json!({"request": good(other)});
                if command == "subscribe" {
                    body["channel"] = "__CHANNEL__:7".into();
                }
                assert_invalid_shape(&page.invoke(command, body), "op", other);
            }
        }
    }
    assert_eq!(spy.calls().len(), 4);
}

/// The capability file grants these seven to the window `main` and nothing else (21 §4).
#[test]
fn the_capability_grants_the_seven_commands_to_the_window_main_and_nothing_else() {
    let written: Value = serde_json::from_str(include_str!("../capabilities/main.json")).unwrap();
    let granted: Vec<String> = COMMANDS
        .iter()
        .map(|command| format!("allow-{}", command.replace('_', "-")))
        .collect();
    let mut expected = json!({"identifier": "main", "windows": ["main"], "permissions": granted});
    expected["description"] = written["description"].clone();
    assert_eq!(written, expected);
    // Without this list every file in the folder counts.
    let config: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    assert_eq!(config["app"]["security"]["capabilities"], json!(["main"]));

    let (spy, _, open) = Spy::new();
    drop(open);
    let page = Page::new(Bridge::new(spy.clone()));
    let refused = |answer: Result<String, String>, case: &str| {
        let message = answer.expect_err(case);
        assert!(message.contains("not allowed"), "{case}: {message}");
    };
    let listen = json!({"event": "x", "target": {"kind": "Any"}, "handler": 1});
    for command in [
        "plugin:event|listen",
        "plugin:event|emit",
        "plugin:window|close",
    ] {
        refused(page.invoke(command, listen.clone()), command);
    }
    refused(
        page.invoke("config_rollback", json!({"request": {}})),
        "unknown",
    );
    let other = window(&page.app, "other");
    for command in COMMANDS {
        let body = InvokeBody::Json(json!({"request": good(command)}));
        refused(answer(&send(&other, command, body)), command);
    }
    assert!(spy.calls().is_empty(), "{:?}", spy.calls());
}

/// A handler that asked the engine where Tauri calls it would hold the window until the answer.
#[test]
fn a_slow_answer_holds_neither_the_window_nor_the_order_of_the_requests() {
    let (spy, arrivals, open) = Spy::new();
    let page = Page::new(Bridge::new(spy.clone()));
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
    let page = Page::new(Bridge::new(engine.clone()));
    engine.shutdown().unwrap();
    let stopped = json!("the engine has stopped, and the request is not confirmed").to_string();
    let version = page.invoke("system_version", json!({"request": {}}));
    assert_eq!(version, Err(stopped.clone()));
    assert_eq!(page.invoke("subscribe", subscribe_body()), Err(stopped));

    let page = Page::new(Bridge::unavailable("why".to_owned()));
    for command in COMMANDS {
        let body = json!({"request": good(command)});
        assert_eq!(page.invoke(command, body), Err("\"why\"".to_owned()));
    }
}

/// Stands where the engine stands and panics when it is asked for its version.
struct Panics;

impl Backend for Panics {
    fn dispatch(&self, request: &str) -> Result<String, EngineError> {
        assert!(!request.contains("system.version"), "a job panics");
        Ok("{}".to_owned())
    }

    fn subscribe(&self, _: Topic) -> Result<Subscription, EngineError> {
        Err(EngineError::Stopped)
    }

    fn unsubscribe(&self, _: SubscriberId) -> Result<(), EngineError> {
        Ok(())
    }

    fn resync(&self, _: SubscriberId) -> Result<(), EngineError> {
        Ok(())
    }
}

/// The call that panicked, one that may have waited behind it and one that came later.
#[test]
fn after_a_panic_every_call_is_rejected() {
    let page = Page::new(Bridge::new(Arc::new(Panics)));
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
    let page = Page::new(Bridge::new(engine.clone()));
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
}

#[test]
fn the_answer_to_unsubscribe_comes_after_the_last_message() {
    let dir = Temp::new("last-message");
    let engine = dir.engine();
    let (open, gate) = channel::<()>();
    let gate = Mutex::new(gate);
    let page = Page::with(Bridge::new(engine.clone()), move || {
        let _ = gate.lock().unwrap().recv_timeout(LIMIT);
    });
    page.subscribe();
    let call = json!({"request": good("unsubscribe")});
    let answers = page.send("unsubscribe", InvokeBody::Json(call));
    assert!(answers.recv_timeout(QUIET).is_err());
    drop(open);
    assert_eq!(answer(&answers).as_deref(), Ok("null"));
    assert_eq!(page.events.try_iter().count(), 1);
}

/// A reload ends the subscription of its window, and of no other.
#[test]
fn the_end_of_a_page_ends_its_subscription() {
    let dir = Temp::new("page-end");
    let engine = dir.engine();
    let page = Page::new(Bridge::new(engine.clone()));
    page.subscribe();
    assert_eq!(page.next_step(), ("snapshot".to_owned(), 0));
    page.bridge.end("other");
    assert_eq!(page.resync().as_deref(), Ok("null"));
    assert_eq!(Arc::strong_count(&engine), 3);
    page.bridge.end("main");
    // The bridge works in order, so this answer comes after the end.
    assert!(page.resync().is_err());
    assert_eq!(Arc::strong_count(&engine), 2);
}

#[test]
fn a_subscription_that_fell_behind_goes_on_with_a_new_snapshot() {
    const MANY: u32 = 100;
    let dir = Temp::new("behind");
    let engine = dir.engine();
    let (open, gate) = channel::<()>();
    let gate = Mutex::new(gate);
    // The page takes nothing until the gate opens.
    let page = Page::with(Bridge::new(engine.clone()), move || {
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
}
