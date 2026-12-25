//! Records what this engine answers, for the browser tests of the UI: they replay the files and
//! never an answer that somebody wrote (REQ-UI-057). Time and ids are fixed, so every run gives the
//! same bytes on every system.

#![cfg(test)]
#![forbid(unsafe_code)]

#[path = "../src/memory_store.rs"]
mod memory_store;

use api::envelope::read_request;
use api::ops::transport::{Topic, TopicCall};
use intellect_core::id::SeededIds;
use intellect_core::time::{MonoNs, TsNs, VirtualClock};
use memory_store::MemoryStore;
use runtime::engine::{DataDir, Engine, SubscriberId, Subscription};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// From the folder of this crate, in which `cargo test` runs.
const FOLDER: &str = "../../ui/tests/fixtures";

const WRITE: &str = "cargo test -p runtime --test recordings -- --ignored";

/// 2026-01-01.
const NOW: TsNs = TsNs(1_767_225_600_000_000_000);

const SECTION: &str = r#"{"op":"config.section","request":{"section":"Updates & Backups"}}"#;

/// Creates the owner and opens their session, before the recording starts.
const OWNER: &str = r#"{"op":"owner.create","request":{
    "command_id":"019b76da-a87b-7f5a-875c-000000000000",
    "idempotency_key":"0000000000000000000000000000000000000000000000000000000000000000",
    "body":{"password":"correct horse battery","password_again":"correct horse battery"}
}}"#;

/// What the page sends when it opens.
const OPENED: [&str; 3] = [
    r#"{"op":"system.version","request":{}}"#,
    r#"{"op":"subscribe","topics":["config"]}"#,
    SECTION,
];

/// Sends the lines of one recording.
type Script = fn(&mut Recorder);

/// Every file, and what is sent to a fresh engine for it.
const RECORDINGS: [(&str, Script); 3] = [
    ("config-apply.json", |engine| {
        engine.send_all(&OPENED);
        for keep in [15, 16] {
            engine.save_and_apply(keep);
            engine.send(SECTION);
        }
        engine.send(r#"{"op":"resync","topic":"config"}"#);
        engine.send(r#"{"op":"unsubscribe","topics":["config"]}"#);
    }),
    ("config-refused.json", |engine| {
        engine.send_all(&OPENED);
        engine.send(r#"{"op":"config.section","request":{"section":"No such section"}}"#);
        engine.command("config.apply", r#"{"draft_hash":"none"}"#);
    }),
    ("config-rejected.json", |engine| {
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
    subscription: Option<Subscription>,
    commands: u64,
    exchanges: Vec<String>,
}

impl Recorder {
    fn send_all(&mut self, lines: &[&str]) {
        for line in lines {
            self.send(line);
        }
    }

    fn save_and_apply(&mut self, keep: u32) {
        let body = format!(r#"{{"values":{{"backups.keep":{keep}}}}}"#);
        let saved = self.command("config.save_draft", &body);
        let body = format!(r#"{{"draft_hash":{}}}"#, saved["draft_hash"]);
        self.command("config.apply", &body);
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
        // The core sends a message before the call that caused it returns, so none comes later.
        let messages = self.subscription.iter();
        let messages: Vec<_> = messages.flat_map(|open| open.messages.try_iter()).collect();
        let events = messages.join(",\n  ");
        self.exchanges.push(format!(
            "{{\"line\":{line},\n \"answer\":{answer},\n \"events\":[{events}]}}"
        ));
        serde_json::from_str(&answer).unwrap()
    }

    fn answer(&mut self, line: &str) -> String {
        match read_request(serde_json::from_str(line).unwrap()) {
            Ok(TopicCall::Subscribe(_)) => {
                self.subscription = Some(self.engine.subscribe(Topic::Config).unwrap());
            }
            Ok(TopicCall::Unsubscribe(_)) => self.engine.unsubscribe(self.subscriber()).unwrap(),
            Ok(TopicCall::Resync(_)) => self.engine.resync(Some(self.subscriber())).unwrap(),
            Err(_) => return self.engine.dispatch(line).unwrap(),
        }
        "null".to_owned()
    }

    fn subscriber(&self) -> SubscriberId {
        self.subscription.as_ref().unwrap().id
    }
}

/// The text of every file, by its name. `test` keeps two tests out of the same data directory.
fn recorded(test: &str) -> BTreeMap<String, String> {
    let texts = RECORDINGS.map(|(file, send)| {
        let name = format!("intellect-{test}-{}-{file}", std::process::id());
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path).unwrap();
        let dir = Temp(path);
        let data = DataDir::open(Some(&dir.0)).unwrap();
        let clock = Arc::new(VirtualClock::new(NOW, MonoNs(0)));
        let (ids, store) = (Box::new(SeededIds::new(1)), MemoryStore::default());
        let engine = Engine::start(&data, clock, ids, Arc::new(store)).unwrap();
        // Not in the file: a recovery code is another one in every run, and no secret is stored.
        assert!(engine.dispatch(OWNER).unwrap().contains("recovery_code"));
        let mut recorder = Recorder {
            engine,
            subscription: None,
            commands: 0,
            exchanges: Vec::new(),
        };
        send(&mut recorder);
        recorder.engine.shutdown().unwrap();
        let exchanges = recorder.exchanges.join(",\n");
        let text = format!("{{\"exchanges\":[\n{exchanges}\n]}}\n");
        (file.to_owned(), text)
    });
    BTreeMap::from(texts)
}

#[test]
fn t_ui_057_the_browser_tests_replay_what_this_engine_answers() {
    let recorded = recorded("recordings");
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
    for (file, text) in recorded("write-recordings") {
        fs::write(Path::new(FOLDER).join(file), text).unwrap();
    }
}
