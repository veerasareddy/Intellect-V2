//! The planned stop of a whole engine, as a host runs it: its thread goes on by itself, and the
//! limits are those of the test's clock.

use super::*;
use crate::mode_controller::tests::read_from;
use crate::owner::store::{SecretStore, StoreError};
use api::ops::session::Secret;
use intellect_core::event::ModeChanged;
use std::sync::mpsc::Sender;
use storage::sql_for_tests::hold;

const SECOND: i64 = 1_000_000_000;
/// The seconds from `NOW` to 20:00 in New York on 2026-01-02, a Friday.
const TO_A_QUIET_EVENING: i64 = 49 * 3_600;
const PASSWORD: &str = "correct horse battery";
/// Far more than an end takes that leaves behind what hangs.
const SOON: Duration = Duration::from_secs(20);

fn stop(engine: &Engine, n: u32, operation: &str, token: &Value) -> Value {
    send(engine, &command(n, operation, json!({"token": token})))
}

/// The owner is asked, and confirms.
fn ends(engine: &Engine, n: u32, operation: &str) {
    let asked = stop(engine, 100 + n, operation, &Value::Null);
    assert_eq!(asked["reason_code"], "STOP_NEEDS_CONFIRMATION", "{asked}");
    let done = stop(engine, n, operation, &asked["evidence"]["token"]);
    assert_eq!(done, json!({"command_id": id(n)}));
}

/// The list that a running stop asks about, once it does.
fn asked(engine: &Engine) -> Value {
    assert!(!engine.waits_for_stop());
    let system = engine.subscribe(Topic::System).unwrap();
    let message = system.messages.recv_timeout(LIMIT).unwrap();
    serde_json::from_str::<Value>(&message).unwrap()["data"]["stop"]["asked"].take()
}

fn quits_anyway(engine: &Engine, n: u32, list: &Value) {
    let body = json!({"answer": "QUIT_ANYWAY", "token": list["token"]});
    let answer = send(engine, &command(n, "system.answer_stop", body));
    assert_eq!(answer, json!({"command_id": id(n)}));
}

/// The end of the engine, which leaves behind what hangs.
fn ends_soon(engine: &Arc<Engine>) -> Result<(), ShutdownError> {
    let (done, is_done) = channel();
    let engine = Arc::clone(engine);
    thread::spawn(move || done.send(engine.shutdown()));
    is_done.recv_timeout(SOON).unwrap()
}

/// Whether the last record is the mark of a stop.
fn is_marked(temp: &Temp) -> bool {
    let records = Reader::open(&temp.0).unwrap().records_after(0).unwrap();
    let last = &records.last().unwrap().1;
    matches!(
        last.event,
        Event::ModeChanged(ModeChanged::PlannedStop { .. })
    )
}

fn pass(clock: &VirtualClock, seconds: i64) {
    let (ts, mono) = (clock.ts_ns().0, clock.mono_ns().0);
    let more = seconds * SECOND;
    clock.set(TsNs(ts + more), MonoNs(mono + more));
}

#[test]
fn t_fsm_318_an_engine_ends_with_the_mark_as_its_last_record() {
    let temp = Temp::new("stop-ends");
    record_an_owner(&temp.0);
    for (n, operation, restarts) in [(1, "system.shutdown", false), (2, "system.restart", true)] {
        let engine = temp.start();
        // Nothing but a planned stop leaves it.
        ends(&engine, n, operation);
        assert!(engine.waits_for_stop());
        assert_eq!(engine.restart_asked(), restarts);
        let late = engine.dispatch(&call("system.version", json!({})));
        assert!(matches!(late, Err(EngineError::Stopped)), "{late:?}");
        engine.shutdown().unwrap();
        assert!(is_marked(&temp));

        // The same command in the next run has been done, and it ends nothing.
        let next = temp.start();
        let again = stop(&next, n, operation, &Value::Null);
        assert_eq!(again, json!({"command_id": id(n)}));
        assert!(!next.waits_for_stop());
        next.shutdown().unwrap();
    }
}

/// Outside the session window, with nothing open.
#[test]
fn t_rel_004_a_quit_asks_nothing_when_the_start_has_finished_nothing_is_open_and_no_market_is_near()
{
    let temp = Temp::new("stop-asks-nothing");
    record_an_owner(&temp.0);
    let clock = clock();
    pass(&clock, TO_A_QUIET_EVENING);
    let engine = start(&temp, 7, clock).unwrap();
    engine.modes.ready();
    let done = stop(&engine, 1, "system.shutdown", &Value::Null);
    assert_eq!(done, json!({"command_id": id(1)}));
    assert!(engine.waits_for_stop());
    engine.shutdown().unwrap();
}

/// 19 §4: before there is an owner a locked app can be quit. A journal that cannot be read does not
/// say that there is none.
#[test]
fn t_api_008_a_locked_app_is_quit_only_when_the_journal_says_that_nobody_owns_it() {
    let temp = Temp::new("stop-locked");
    let engine = temp.start();
    end_session(&engine);
    let broken = Temp::new("stop-locked-other");
    drop(JournalWriter::start(&broken.0, CHECKPOINT_THRESHOLD).unwrap());
    let reader = Reader::open(&broken.0).unwrap();
    fs::write(broken.0.intellect_db(), "").unwrap();
    read_from(&engine.modes, reader);
    let refused = stop(&engine, 1, "system.shutdown", &Value::Null);
    assert_eq!(refused["reason_code"], "NOT_LOGGED_IN");
    assert!(!engine.waits_for_stop());

    read_from(&engine.modes, Reader::open(&temp.0).unwrap());
    let restart = stop(&engine, 2, "system.restart", &Value::Null);
    assert_eq!(restart["reason_code"], "NOT_LOGGED_IN");
    let done = stop(&engine, 3, "system.shutdown", &Value::Null);
    assert_eq!(done, json!({"command_id": id(3)}));
    assert!(engine.waits_for_stop());
    engine.shutdown().unwrap();
}

/// It tells when it is asked, and never answers.
struct Hanging(Mutex<Sender<()>>);

impl SecretStore for Hanging {
    fn read(&self, _: &str) -> Result<Option<Secret>, StoreError> {
        let _ = self.0.lock().unwrap().send(());
        loop {
            thread::park();
        }
    }

    fn write(&self, _: &str, _: &Secret) -> Result<(), StoreError> {
        Ok(())
    }
}

#[test]
fn a_store_that_hangs_holds_up_no_stop() {
    let temp = Temp::new("stop-store");
    record_an_owner(&temp.0);
    let (tells, is_asked) = channel();
    let (ids, store) = (
        Box::new(SeededIds::new(7)),
        Arc::new(Hanging(Mutex::new(tells))),
    );
    let engine = Arc::new(Engine::start(&temp.0, clock(), ids, store).unwrap());
    open_session(&engine);
    is_asked.recv_timeout(LIMIT).unwrap();
    // A sign-in waits for it too.
    let signs_in = Arc::clone(&engine);
    thread::spawn(move || {
        let login = command(1, "session.login", json!({"password": PASSWORD}));
        signs_in.dispatch(&login).map(drop)
    });
    ends(&engine, 2, "system.shutdown");
    assert!(engine.waits_for_stop());
    ends_soon(&engine).unwrap();
    assert!(is_marked(&temp));
}

/// The journal waits for somebody who has the file. The core waits for the journal.
#[test]
fn t_fsm_320_quit_anyway_ends_the_process_while_the_journal_and_the_core_hang() {
    let temp = Temp::new("stop-hangs");
    record_an_owner(&temp.0);
    let clock = clock();
    let engine = Arc::new(start(&temp, 7, Arc::clone(&clock)).unwrap());
    let held = hold(&temp.0).unwrap();
    let (stays, goes) = channel::<()>();
    thread::scope(|scope| {
        let core = &engine.core;
        let hanging = scope.spawn(move || core.ask(move |_| goes.recv().is_ok()));
        ends(&engine, 1, "system.shutdown");
        // A second in every hundredth of one, so all this takes less than the wait of the journal.
        scope.spawn(|| {
            while !engine.stop_is_over() {
                pass(&clock, 1);
                thread::sleep(Duration::from_millis(10));
            }
        });
        let list = asked(&engine);
        assert_eq!(list["halt"]["cause"], "journal_append_failures", "{list}");
        quits_anyway(&engine, 2, &list);
        assert!(engine.waits_for_stop());
        let ended = ends_soon(&engine);
        assert!(matches!(ended, Err(ShutdownError::Hangs)), "{ended:?}");
        assert!(!engine.restart_asked());
        // Here the process would be gone. The writer can still wait for the file when it is let go.
        assert!(!is_marked(&temp));
        drop(stays);
        let _ = hanging.join();
    });
    drop(held);
    drop(engine);
}
