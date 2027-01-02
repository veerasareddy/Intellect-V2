//! Scenario 107, `SAMPLE_DAY_LEFT_OR_CLOSED` (26 §3), whole and in one test, on the engine as its host
//! runs it. What needs a broker, the banner "Your broker is not watched." beside a linked one, comes
//! with the first broker (M2, task list §8); the journal of M1 links none.
use crate::install::{Install, PASSWORD, Store, code, content, offered, refused, the_load, until};
use api::ops::transport::Topic;
use intellect_core::event::{Event, Record, Stream, UpdateStateChanged};
use intellect_core::id::{EventId, IdempotencyKey, SeededIds};
use intellect_core::time::{Clock, MonoNs, TsNs};
use runtime::player::Restart;
use serde_json::{Value, json};
use std::fs::{self, File};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use storage::journal::{CHECKPOINT_THRESHOLD, JournalWriter};
use storage::paths::DataDir;
use storage::read::Reader;
use storage::sql_for_tests::{emergency_records, hold};
/// It falls all afternoon: bought at 12:01 for 7.40, it is far below its entry by 12:15.
const CALL: &str = "SPXW:SPX:20270310:6015:C";
/// An account at a broker, and how a page shows it.
const ACCOUNT: &str = "ibkr:paper:DU1234567";
const SHOWN: &str = "ibkr:paper:••••4567";
const LIMIT: Duration = Duration::from_secs(60);
/// How a process with a simulated position ends.
#[derive(Clone, Copy, Debug)]
enum Ending {
    Left,
    Quit,
    /// The process is killed, after a commit of the run has failed.
    Killed,
}
fn records(dir: &DataDir) -> Vec<Record> {
    let records = Reader::open(dir).unwrap().records_after(0).unwrap();
    records.into_iter().map(|(_, record)| record).collect()
}
/// The files of the owner's folder but the database, whose records are compared one by one.
fn files(install: &Install) -> Vec<(PathBuf, Vec<u8>)> {
    let all = content(install.folder.0.path()).into_iter();
    let is_db = |path: &PathBuf| path.to_string_lossy().contains("intellect.db");
    all.filter(|(path, _)| !is_db(path)).collect()
}
/// A commit of the run fails: SQLite tries for five seconds, and the owner flattens meanwhile. The
/// platform of the run halts, and the exit goes through the emergency log of the run.
fn a_commit_fails(install: &mut Install, run: &DataDir, trade_id: Value) {
    let held = hold(run).unwrap();
    let flatten = install.send("positions.flatten", json!({"trade_id": trade_id}));
    assert_eq!(flatten, install.accepted());
    until(|| install.ask("safety.state", json!({}))["state"] == "HALTED");
    until(|| !emergency_records(run).unwrap().is_empty());
    drop(held);
}
/// What would change the owner's data is refused while the day plays, and so is another day.
fn is_played(install: &mut Install) {
    let loaded = |operation: &str| json!({"operation": operation, "session": "sample-day"});
    let draft = install.send("config.save_draft", json!({"values": {"backups.keep": 15}}));
    refused(&draft, "SESSION_LOADED", loaded("config.save_draft"));
    let another = install.send("player.control", the_load());
    refused(&another, "SESSION_LOADED", loaded("player.control"));
}
/// From now on the journal of this folder, on which no engine runs, knows an account at a broker.
/// Nobody knows yet what it holds: that comes with the links to the brokers (M2).
fn an_account_is_known(dir: &DataDir, now: TsNs) {
    let journal = JournalWriter::start(dir, CHECKPOINT_THRESHOLD).unwrap();
    let build = "a build of the owner".to_owned();
    let seq = journal.append(Record {
        event_id: EventId::draw(&mut SeededIds::new(107), now).unwrap(),
        stream: Stream::Account(ACCOUNT.parse().unwrap()),
        ts_ns: now,
        mono_ns: MonoNs(0),
        causation_id: None,
        correlation_id: None,
        idempotency_key: IdempotencyKey::from_bytes([107; 32]),
        event: Event::UpdateStateChanged(UpdateStateChanged::Installed { build }),
    });
    journal.wait_durable(seq.unwrap()).unwrap();
    journal.shutdown().unwrap();
}
/// The process of the run ends so. Gives what comes next.
fn ends(install: &mut Install, ending: Ending, (run, trade_id): (DataDir, Value)) -> Restart {
    match ending {
        Ending::Left => {
            install.confirmed("player.control", json!({"action": "LEAVE", "token": null}));
            install.engine.shutdown_for_restart()
        }
        Ending::Quit => {
            install.confirmed("system.shutdown", json!({"token": null}));
            install.engine.shutdown().unwrap();
            Restart::Normal
        }
        Ending::Killed => {
            a_commit_fails(install, &run, trade_id);
            // What the process leaves when it is killed at this moment.
            let left = content(run.path());
            let lock = File::open(run.instance_lock()).unwrap();
            let _ = install.engine.shutdown();
            // Nothing of a killed process runs on. The writer of the run, which has given up on
            // its commit, ends after the shutdown, and it holds the lock of the run to its end.
            until(|| lock.try_lock().is_ok());
            drop(lock);
            for (file, bytes) in left {
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, bytes).unwrap();
            }
            Restart::Normal
        }
    }
}
#[test]
fn scenario_107_a_sample_day_that_is_left_quit_or_killed_leaves_the_data_of_the_owner_as_it_was() {
    let mut install = Install::new("scenario-107", Arc::new(Store::default()));
    let code_of_paper = offered(&install.create(PASSWORD));
    assert_eq!(install.confirm(&code_of_paper), install.accepted());
    // No run may even read these, so what they hold makes no difference to it.
    let backups = install.folder.0.backups();
    fs::create_dir_all(&backups).unwrap();
    fs::write(backups.join("intellect-backup.db"), "a backup of the owner").unwrap();
    for ending in [Ending::Left, Ending::Quit, Ending::Killed] {
        install.loads();
        // The owner's engine has made the records of its stop.
        let (before, owners) = (files(&install), records(&install.folder.0));
        let held = install.holds(CALL, "7.40");
        is_played(&mut install);
        let restart = ends(&mut install, ending, held);
        assert_eq!(restart, Restart::Normal, "{ending:?}");
        assert!(files(&install) == before, "{ending:?}");
        assert_eq!(records(&install.folder.0), owners, "{ending:?}");
        install.follow(restart);
        // A normal start: the owner's own engine, which plays nothing, and the run is gone.
        assert_eq!(install.status()["session"], Value::Null, "{ending:?}");
        until(|| install.run().is_none());
        assert!(files(&install) == before, "{ending:?}");
        let now = records(&install.folder.0);
        assert_eq!(now[..owners.len()], owners[..], "{ending:?}");
        assert_eq!(
            code(&install.control("PLAY")),
            "NOT_LOGGED_IN",
            "{ending:?}"
        );
        assert_eq!(install.login(PASSWORD), install.accepted(), "{ending:?}");
    }
    // The account is no longer flat when the new process starts: a normal start says why.
    let restart = install.asks_to_load();
    an_account_is_known(&install.folder.0, install.clock.ts_ns());
    install.follow(restart);
    assert_eq!(install.login(PASSWORD), install.accepted());
    let player = install.engine.subscribe(Topic::Player).unwrap();
    let said: Value = serde_json::from_str(&player.messages.recv_timeout(LIMIT).unwrap()).unwrap();
    let blocking = json!({"blocking": [format!("{SHOWN}: what is open there is not known")]});
    assert_eq!(said["data"]["loaded"], Value::Null, "{said}");
    refused(
        &said["data"]["not_loaded"],
        "REPLAY_NOT_FLAT",
        blocking.clone(),
    );
    assert!(install.run().is_none());
    // And a LOAD beside it is refused.
    refused(
        &install.send("player.control", the_load()),
        "REPLAY_NOT_FLAT",
        blocking,
    );
    assert!(!install.engine.restart_asked());
}
