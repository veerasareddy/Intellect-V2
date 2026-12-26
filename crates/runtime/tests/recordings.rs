//! Records what this engine answers, for the browser tests of the UI: they replay the files and
//! never an answer that somebody wrote (REQ-UI-057). Time and ids are fixed, so every run gives the
//! same bytes on every system.

#![cfg(test)]
#![forbid(unsafe_code)]

mod in_force;
#[path = "../src/memory_store.rs"]
mod memory_store;

use api::envelope::read_request;
use api::ops::transport::{OneTopic, Topic, TopicCall, TopicList};
use in_force::put_in_force;
use intellect_core::id::SeededIds;
use intellect_core::time::{MonoNs, TsNs, VirtualClock};
use memory_store::MemoryStore;
use runtime::engine::{DataDir, Engine, SubscriberId, Subscription};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use std::{fs, thread};

/// From the folder of this crate, in which `cargo test` runs.
const FOLDER: &str = "../../ui/tests/fixtures";

const WRITE: &str = "cargo test -p runtime --test recordings -- --ignored";

/// 2026-01-01.
const NOW: TsNs = TsNs(1_767_225_600_000_000_000);

const SECTION: &str = r#"{"op":"config.section","request":{"section":"Updates & Backups"}}"#;

/// The test values that are sent. A file has `NOT_STORED` where one of them stood.
const PASSWORD: &str = "correct horse battery";
const WRONG: &str = "correct horse staple";
const SHORT: &str = "short";
const NOT_STORED: &str = "not stored";
/// The keys of a request or an answer whose values are never written.
const SECRETS: [&str; 3] = ["password", "password_again", "recovery_code"];

/// Twelve hours and one second: a session that nobody used is over (21 §5).
const AFTER_A_SESSION_NS: i64 = 43_201 * 1_000_000_000;

/// The number of the first command that only sets the engine up.
const SETUP: u64 = 1000;

/// What the Config page sends when it is shown.
const OPENED: [&str; 2] = [r#"{"op":"subscribe","topics":["config"]}"#, SECTION];

/// What the sign-in card asks. It asks for the state every few seconds until the pages open, so an
/// answer stands after each of its commands, also after the last one.
const STATUS: &str = r#"{"op":"system.status","request":{}}"#;
const VERSION: &str = r#"{"op":"system.version","request":{}}"#;

/// What has happened to the engine before the recording starts.
#[derive(Clone, Copy, PartialEq)]
enum Before {
    NoOwner,
    /// The owner exists, their code is confirmed and nobody is signed in.
    SignedOut,
    /// The same, and the scanners and the strategy of SPX are ACTIVE. This test wrote the records
    /// that applied them, because no command of this build does (M1-20).
    InForce,
    /// The same, and another build wrote the version of a scanner that is ACTIVE.
    NotReadable,
}

/// Sends the lines of one recording.
type Script = fn(&mut Recorder);

const FEEDS: &str = r#"{"op":"market.feed_health","request":{}}"#;

/// Every query of the market, for the sample day (33 §5) that the engine plays from its start on.
const MARKET: [&str; 12] = [
    r#"{"op":"market.quotes","request":{"symbols":["SPX","SPY","QQQ","VIX"]}}"#,
    r#"{"op":"market.expiries","request":{"symbol":"SPX"}}"#,
    r#"{"op":"market.chain","request":{"symbol":"SPX","expiry":"20270310"}}"#,
    r#"{"op":"market.bars","request":{"symbol":"SPX","tf":"5m","sessions":1}}"#,
    r#"{"op":"market.bars","request":{"symbol":"SPX","tf":"1m","sessions":1}}"#,
    concat!(
        r#"{"op":"market.bars","request":{"contract_id":"SPXW:SPX:20270310:5990:C","#,
        r#""tf":"2m","sessions":1}}"#,
    ),
    FEEDS,
    r#"{"op":"market.history_readiness","request":{}}"#,
    r#"{"op":"market.intelligence","request":{"symbol":"SPX"}}"#,
    r#"{"op":"market.strikes","request":{"symbol":"SPX"}}"#,
    r#"{"op":"market.context","request":{"symbol":"SPX"}}"#,
    r#"{"op":"tracking.market_context","request":{"symbol":"SPX"}}"#,
];

/// What the Manual page asks when its tab of an instrument without options is chosen.
const WITHOUT_OPTIONS: [&str; 2] = [
    r#"{"op":"market.expiries","request":{"symbol":"SPY"}}"#,
    r#"{"op":"market.bars","request":{"symbol":"SPY","tf":"1m","sessions":1}}"#,
];

/// The pages follow each price on its own topic, and let it go when they are left.
const PRICE_TOPICS: [&str; 8] = [
    r#"{"op":"subscribe","topics":["quotes:VIX"]}"#,
    r#"{"op":"unsubscribe","topics":["quotes:VIX"]}"#,
    r#"{"op":"subscribe","topics":["quotes:SPX"]}"#,
    r#"{"op":"unsubscribe","topics":["quotes:SPX"]}"#,
    r#"{"op":"subscribe","topics":["quotes:SPY"]}"#,
    r#"{"op":"unsubscribe","topics":["quotes:SPY"]}"#,
    r#"{"op":"subscribe","topics":["quotes:QQQ"]}"#,
    r#"{"op":"unsubscribe","topics":["quotes:QQQ"]}"#,
];

const MARKET_TOPICS: &str = concat!(
    r#"{"op":"subscribe","topics":["quotes:SPX","quotes:SPY","quotes:VIX","#,
    r#""chain:SPX:20270310","bars:SPX:5m"]}"#,
);

const CALL: &str = "spx_oss_call_2m";
const PUT: &str = "spx_oss_put_2m";
const BOTH: &str = "spx_oss_2m";

/// What the pages of the Studio ask when they are shown.
const STUDIO: [&str; 4] = [
    r#"{"op":"subscribe","topics":["studio"]}"#,
    r#"{"op":"studio.definitions","request":{}}"#,
    r#"{"op":"studio.templates","request":{}}"#,
    r#"{"op":"studio.catalogue","request":{}}"#,
];

/// The day begins at 09:29:00 in New York.
const fn at_ns(hour: i64, minute: i64, second: i64) -> i64 {
    ((hour * 60 + minute - (9 * 60 + 29)) * 60 + second) * 1_000_000_000
}

/// Every file, what came before it, and what is sent to a fresh engine for it.
const RECORDINGS: [(&str, Before, Script); 13] = [
    // From nothing to a draft that is good and one that is not, and what is refused on the way.
    ("studio-drafts.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.send_all(&STUDIO);
        engine.make(BOTH);
        engine.make(CALL);
        engine.make(PUT);
        engine.make(BOTH);
        engine.about("studio.definition", BOTH);
        engine.command("studio.create", r#"{"kind":"SCANNER","name":"My scanner"}"#);
        // Nobody has made this one.
        engine.of_it("studio.duplicate", "spy_move_put_5m");
        let copy = engine.of_it("studio.duplicate", CALL)["id"].clone();
        let copy = copy.as_str().unwrap();
        let rename = format!(r#"{{"id":"{copy}","name":"SPX calls, slower"}}"#);
        engine.command("studio.rename", &rename);
        engine.validate(copy, 1);
        // Two values that cannot be used, named at once.
        let mut body = engine.about("studio.definition", copy)["body"].clone();
        body["cooldown_seconds"] = Value::from(0);
        body["direction"] = Value::Null;
        let draft = format!(r#"{{"id":"{copy}","base_version":null,"body":{body}}}"#);
        engine.command("studio.save_draft", &draft);
        engine.validate(copy, 2);
        engine.validate(copy, 1);
        engine.of_it("studio.discard_draft", copy);
        engine.about("studio.archive_impact", copy);
        engine.of_it("studio.archive", copy);
        engine.about("studio.definition", copy);
        engine.send_all(&STUDIO[1..3]);
    }),
    // What runs is edited, paused, resumed, archived and brought back.
    (
        "studio-in-force-first-records-by-the-test.json",
        Before::InForce,
        |engine| {
            engine.sign_in();
            engine.send_all(&STUDIO);
            engine.about("studio.definition", CALL);
            engine.about("studio.archive_impact", CALL);
            engine.of_it("studio.archive", CALL);
            let mut body = engine.about("studio.definition", BOTH)["body"].clone();
            body["cooldown_minutes"] = Value::from(30);
            let save =
                |base: u32| format!(r#"{{"id":"{BOTH}","base_version":{base},"body":{body}}}"#);
            engine.command("studio.save_draft", &save(1));
            engine.command("studio.save_draft", &save(2));
            engine.validate(BOTH, 3);
            engine.of_it("studio.discard_draft", BOTH);
            let shown = format!(r#"{{"id":"{BOTH}","version":2}}"#);
            engine.command("studio.pause", &shown);
            engine.command("studio.pause", &shown);
            engine.command("studio.resume", &shown);
            engine.about("studio.archive_impact", BOTH);
            engine.of_it("studio.archive", BOTH);
            engine.of_it("studio.archive", CALL);
            engine.send(STUDIO[1]);
            let restore = |reauth: &str| format!(r#"{{"id":"{CALL}","reauth":{reauth}}}"#);
            engine.command("studio.restore", &restore("null"));
            for password in [WRONG, PASSWORD] {
                let reauth = format!(r#"{{"password":"{password}"}}"#);
                engine.command("studio.restore", &restore(&reauth));
            }
            engine.about("studio.definition", CALL);
            engine.send(r#"{"op":"resync","topic":"studio"}"#);
        },
    ),
    // A version that another build wrote does not run. The pages say which one, and why.
    (
        "studio-not-readable-first-records-by-the-test.json",
        Before::NotReadable,
        |engine| {
            engine.sign_in();
            engine.send_all(&STUDIO);
            engine.about("studio.definition", CALL);
            engine.about("studio.definition", BOTH);
            // The change has the code of the problem and no text.
            let rename = format!(r#"{{"id":"{CALL}","name":"SPX calls"}}"#);
            engine.command("studio.rename", &rename);
            engine.send(STUDIO[1]);
        },
    ),
    // Nothing of today is there but the prices.
    (
        "sample-day-before-the-open.json",
        Before::SignedOut,
        |engine| {
            engine.sign_in();
            engine.later(at_ns(9, 29, 7));
            engine.send_all(&MARKET);
            engine.send_all(&PRICE_TOPICS);
            engine.send(MARKET_TOPICS);
        },
    ),
    // Every figure that this build has. The last answer comes a minute later, and with it what the
    // topics said in between: each price, and a new bar.
    ("sample-day-afternoon.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.later(at_ns(12, 59, 32));
        engine.send_all(&MARKET);
        engine.send_all(&WITHOUT_OPTIONS);
        engine.send_all(&PRICE_TOPICS);
        engine.send(MARKET_TOPICS);
        engine.later(at_ns(13, 0, 32));
        engine.send(r#"{"op":"market.quotes","request":{"symbols":["SPX"]}}"#);
    }),
    // The feed has been silent for more than a minute.
    ("sample-day-over.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.later(at_ns(16, 2, 30));
        engine.send_all(&MARKET);
        engine.send_all(&PRICE_TOPICS);
        engine.send(MARKET_TOPICS);
    }),
    ("sign-in-first.json", Before::NoOwner, |engine| {
        engine.send(VERSION);
        engine.send(STATUS);
        engine.create(SHORT, SHORT);
        engine.send(STATUS);
        let code = engine.create(PASSWORD, PASSWORD)["recovery_code"].clone();
        engine.send(STATUS);
        let body = format!(r#"{{"recovery_code":{code}}}"#);
        engine.command("owner.confirm_recovery_code", &body);
        engine.send(STATUS);
    }),
    ("sign-in-wrong-and-wait.json", Before::SignedOut, |engine| {
        engine.send(VERSION);
        engine.send(STATUS);
        for _ in 0..5 {
            engine.login(WRONG);
            engine.send(STATUS);
        }
        engine.login(PASSWORD);
        engine.send(STATUS);
        engine.later(31_000_000_000);
        engine.login(PASSWORD);
        engine.send(STATUS);
    }),
    ("sign-in-and-out.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.send_all(&OPENED);
        engine.command("session.logout", "{}");
        engine.send(r#"{"op":"unsubscribe","topics":["config"]}"#);
        engine.sign_in();
        engine.send_all(&OPENED);
        engine.save_and_apply(15);
        engine.send(SECTION);
    }),
    ("sign-in-session-over.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.send_all(&OPENED);
        engine.later(AFTER_A_SESSION_NS);
        engine.command("config.save_draft", r#"{"values":{"backups.keep":15}}"#);
        engine.send(r#"{"op":"unsubscribe","topics":["config"]}"#);
        engine.send(VERSION);
        engine.send(STATUS);
    }),
    ("config-apply.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.send_all(&OPENED);
        for keep in [15, 16] {
            engine.save_and_apply(keep);
            engine.send(SECTION);
        }
        engine.send(r#"{"op":"resync","topic":"config"}"#);
        engine.send(r#"{"op":"unsubscribe","topics":["config"]}"#);
    }),
    ("config-refused.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.send_all(&OPENED);
        engine.send(r#"{"op":"config.section","request":{"section":"No such section"}}"#);
        engine.command("config.apply", r#"{"draft_hash":"none"}"#);
    }),
    ("config-rejected.json", Before::SignedOut, |engine| {
        engine.sign_in();
        engine.send_all(&OPENED);
        // Fewer backups than the least that is allowed.
        engine.save_and_apply(2);
        engine.send(SECTION);
    }),
];

/// A fresh folder under the system's temporary folder, removed at the end of the recording.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Recorder {
    engine: Engine,
    clock: Arc<VirtualClock>,
    /// The newest of each topic, also when it has ended.
    subscriptions: BTreeMap<Topic, Subscription>,
    commands: u64,
    exchanges: Vec<String>,
    /// Every recovery code the engine gave, to check that none is in a file.
    codes: Vec<String>,
}

/// The text without the value of a secret key, or unchanged where it holds none.
fn stored(text: &str) -> String {
    fn hide(value: &mut Value) -> bool {
        let mut hidden = false;
        match value {
            Value::Object(fields) => {
                for (key, inner) in fields {
                    if SECRETS.contains(&key.as_str()) {
                        *inner = Value::from(NOT_STORED);
                        hidden = true;
                    } else {
                        hidden |= hide(inner);
                    }
                }
            }
            Value::Array(items) => {
                for item in items {
                    hidden |= hide(item);
                }
            }
            _ => {}
        }
        hidden
    }
    let Ok(mut value) = serde_json::from_str::<Value>(text) else {
        return text.to_owned();
    };
    if hide(&mut value) {
        value.to_string()
    } else {
        text.to_owned()
    }
}

impl Recorder {
    fn send_all(&mut self, lines: &[&str]) {
        for line in lines {
            self.send(line);
        }
    }

    /// What the page sends from its start until it is signed in.
    fn sign_in(&mut self) {
        self.send(VERSION);
        self.send(STATUS);
        self.login(PASSWORD);
        self.send(STATUS);
    }

    fn create(&mut self, password: &str, again: &str) -> Value {
        let body = format!(r#"{{"password":"{password}","password_again":"{again}"}}"#);
        self.command("owner.create", &body)
    }

    fn login(&mut self, password: &str) -> Value {
        self.command("session.login", &format!(r#"{{"password":"{password}"}}"#))
    }

    fn later(&self, ns: i64) {
        self.clock.set(TsNs(NOW.0 + ns), MonoNs(ns));
    }

    fn save_and_apply(&mut self, keep: u32) {
        let body = format!(r#"{{"values":{{"backups.keep":{keep}}}}}"#);
        let saved = self.command("config.save_draft", &body);
        let hash = &saved["draft_hash"];
        let body = format!(r#"{{"draft_hash":{hash},"reauth":null}}"#);
        self.command("config.apply", &body);
    }

    /// A draft from this template.
    fn make(&mut self, template: &str) {
        self.command("studio.create", &format!(r#"{{"template":"{template}"}}"#));
    }

    /// A command that names one definition and nothing else.
    fn of_it(&mut self, op: &str, id: &str) -> Value {
        self.command(op, &format!(r#"{{"id":"{id}"}}"#))
    }

    /// A query about one definition.
    fn about(&mut self, op: &str, id: &str) -> Value {
        self.send(&format!(r#"{{"op":"{op}","request":{{"id":"{id}"}}}}"#))
    }

    fn validate(&mut self, id: &str, draft: u32) {
        let body = format!(r#"{{"id":"{id}","draft_version":{draft}}}"#);
        self.command("studio.validate", &body);
    }

    fn command(&mut self, op: &str, body: &str) -> Value {
        self.commands += 1;
        let n = self.commands;
        let id = format!("019b76da-a87b-7f5a-875c-{n:012x}");
        let envelope =
            format!(r#"{{"command_id":"{id}","idempotency_key":"{n:064x}","body":{body}}}"#);
        self.send(&format!(r#"{{"op":"{op}","request":{envelope}}}"#))
    }

    /// Takes the line as the headless engine reads it. The texts go into the file as they are.
    fn send(&mut self, line: &str) -> Value {
        let answer = self.answer(line);
        // Each thread sends the messages of a call before the call returns, and a call to the
        // market thread plays the day up to now first. So none comes later.
        let messages = self.subscriptions.values();
        let messages: Vec<_> = messages.flat_map(|open| open.messages.try_iter()).collect();
        let events = messages.join(",\n  ");
        let (line, written) = (stored(line), stored(&answer));
        self.exchanges.push(format!(
            "{{\"line\":{line},\n \"answer\":{written},\n \"events\":[{events}]}}"
        ));
        let answer: Value = serde_json::from_str(&answer).unwrap();
        if let Some(code) = answer["recovery_code"].as_str() {
            self.codes.push(code.to_owned());
        }
        answer
    }

    fn answer(&mut self, line: &str) -> String {
        match read_request(serde_json::from_str(line).unwrap()) {
            Ok(TopicCall::Subscribe(TopicList { topics })) => {
                for topic in topics {
                    let new = self.engine.subscribe(topic.clone()).unwrap();
                    self.subscriptions.insert(topic, new);
                }
            }
            Ok(TopicCall::Unsubscribe(TopicList { topics })) => {
                for topic in topics {
                    self.engine.unsubscribe(self.subscriber(&topic)).unwrap();
                }
            }
            Ok(TopicCall::Resync(OneTopic { topic })) => {
                self.engine.resync(Some(self.subscriber(&topic))).unwrap();
            }
            Ok(TopicCall::Heartbeat(_)) => {}
            Err(_) => return self.engine.dispatch(line).unwrap(),
        }
        "null".to_owned()
    }

    fn subscriber(&self, topic: &Topic) -> SubscriberId {
        self.subscriptions[topic].id
    }
}

/// The text of every file, by its name, and every recovery code that was given out while they
/// were recorded. `test` keeps two tests out of the same data directory.
fn recorded(test: &str) -> (BTreeMap<String, String>, Vec<String>) {
    let mut codes = Vec::new();
    let texts = RECORDINGS.map(|(file, before, send)| {
        let name = format!("intellect-{test}-{}-{file}", std::process::id());
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path).unwrap();
        let dir = Temp(path);
        let data = DataDir::open(Some(&dir.0)).unwrap();
        let clock = Arc::new(VirtualClock::new(NOW, MonoNs(0)));
        let store = Arc::new(MemoryStore::default());
        let start = || {
            let ids = Box::new(SeededIds::new(1));
            Engine::start(&data, clock.clone(), ids, store.clone()).unwrap()
        };
        let mut recorder = Recorder {
            engine: start(),
            clock: clock.clone(),
            subscriptions: BTreeMap::new(),
            commands: 0,
            exchanges: Vec::new(),
            codes: Vec::new(),
        };
        if before != Before::NoOwner {
            // Numbers that the recording never reaches, so that it counts from 1.
            recorder.commands = SETUP;
            let created = recorder.create(PASSWORD, PASSWORD);
            let code = created["recovery_code"].clone();
            assert!(code.is_string(), "{created}");
            let body = format!(r#"{{"recovery_code":{code}}}"#);
            recorder.command("owner.confirm_recovery_code", &body);
            if before != Before::SignedOut {
                for template in [CALL, PUT, BOTH] {
                    recorder.make(template);
                }
                recorder.engine.shutdown().unwrap();
                let mut ids = SeededIds::new(2);
                let of_a_later_build = |body: &str| body.replacen('{', r#"{"later":true,"#, 1);
                let is_later = before == Before::NotReadable;
                put_in_force(&data, &mut ids, &[CALL], |body| {
                    if is_later {
                        of_a_later_build(body)
                    } else {
                        body.to_owned()
                    }
                });
                put_in_force(&data, &mut ids, &[PUT, BOTH], str::to_owned);
                recorder.engine = start();
                recorder.login(PASSWORD);
            }
            // The sample day begins once it is open. The clock must not move before.
            while recorder.send(FEEDS)["instruments"][0]["quality"] == "DOWN" {
                thread::sleep(Duration::from_millis(5));
            }
            recorder.command("session.logout", "{}");
            // What came before the recording is not in the file.
            recorder.exchanges.clear();
            recorder.commands = 0;
        }
        send(&mut recorder);
        recorder.engine.shutdown().unwrap();
        codes.append(&mut recorder.codes);
        let exchanges = recorder.exchanges.join(",\n");
        let text = format!("{{\"exchanges\":[\n{exchanges}\n]}}\n");
        (file.to_owned(), text)
    });
    (BTreeMap::from(texts), codes)
}

#[test]
fn no_password_and_no_recovery_code_is_in_a_recording() {
    let (files, codes) = recorded("secrets");
    assert!(!codes.is_empty());
    for (name, text) in &files {
        for secret in [PASSWORD, WRONG, SHORT]
            .into_iter()
            .chain(codes.iter().map(String::as_str))
        {
            // As a value: the engine's own words may hold a word such as "short".
            let value = format!("\"{secret}\"");
            assert!(!text.contains(&value), "{name} holds a secret");
        }
    }
    let first = &files["sign-in-first.json"];
    assert!(first.contains(r#""password":"not stored""#));
    assert!(first.contains(r#""password_again":"not stored""#));
    assert!(first.contains(r#""recovery_code":"not stored""#));
}

#[test]
fn t_ui_057_the_browser_tests_replay_what_this_engine_answers() {
    let (recorded, _) = recorded("recordings");
    // Without the folder every file is missing.
    let files = fs::read_dir(FOLDER).into_iter().flatten();
    let committed: BTreeMap<_, _> = files
        .map(|file| {
            let file = file.unwrap();
            let name = file.file_name().into_string().unwrap();
            (name, fs::read(file.path()).unwrap())
        })
        .collect();
    let names: BTreeSet<_> = recorded.keys().chain(committed.keys()).collect();
    let is_stale = |name: &&String| {
        recorded.get(*name).map(String::as_bytes) != committed.get(*name).map(Vec::as_slice)
    };
    let stale: Vec<_> = names.into_iter().filter(is_stale).collect();
    assert!(
        stale.is_empty(),
        "in `ui/tests/fixtures`, not what this engine answers: {stale:?}. `{WRITE}` writes every \
         file of this test anew; read what changed, and remove a file that is not one of them."
    );
}

#[test]
#[ignore = "writes the files"]
fn write_the_recordings() {
    fs::create_dir_all(FOLDER).unwrap();
    for (file, text) in recorded("write-recordings").0 {
        fs::write(Path::new(FOLDER).join(file), text).unwrap();
    }
}
