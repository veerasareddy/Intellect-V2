//! What every other part of the engine meets while a planned stop runs, and behind its mark.

use super::table::ROWS;
use super::*;
use crate::stop::{Asked, Seen};

/// The next message of the topic `system`.
fn system(messages: &Receiver<String>) -> Value {
    let message = messages.recv_timeout(LIMIT).unwrap();
    serde_json::from_str::<Value>(&message).unwrap()["data"].take()
}

/// The new exposure, and what 16 §7 refuses with it.
const NOT_WHILE_STOPPING: [Action; 5] = [
    Action::AutomatedEntry,
    Action::ManualEntry,
    Action::AddToEntry,
    Action::GoLive,
    Action::InstallUpdate,
];

#[test]
fn t_fsm_100_a_stop_refuses_new_exposure_and_nothing_that_lowers_it() {
    let temps = ["stops", "stops-halted"].map(Temp::new);
    let [normal, halted] = temps.each_ref().map(Temp::start);
    for run in [&normal, &halted] {
        run.modes.ready();
    }
    halted.modes.halt(HaltCause::LedgerUnbalancedEntries);
    for run in [&normal, &halted] {
        let before: Vec<_> = ROWS.iter().map(|(_, it)| run.modes.permits(*it)).collect();
        run.modes.begin_stop(false);
        for ((name, action), before) in ROWS.iter().zip(before) {
            let found = run.modes.permits(*action);
            if NOT_WHILE_STOPPING.contains(action) || *action == Action::Resume {
                assert_eq!(found, Err(run.modes.stopping().unwrap()), "{name}");
            } else {
                assert_eq!(found, before, "{name}");
            }
        }
        let resumed = refused(run.resume(1));
        assert_eq!(resumed["reason_code"], "PLATFORM_STOPPING");
        assert_eq!(resumed["evidence"], json!({"began_ts_ns": NOW}));
        accepted(run.engage(2), 2);
        assert!(run.is_engaged());
    }
    assert_eq!(halted.state(), "HALTED");
    // The next run finds the latch and the switch. The kill switch is the owner's, as the latch is.
    halted.wait();
    halted.stop();
    let next = temps[1].start();
    assert_eq!(next.state(), "HALTED");
    assert!(next.is_engaged());
}

#[test]
fn t_fsm_323_keep_running_before_the_state_is_loaded_begins_from_the_first_step() {
    let temp = Temp::new("not-loaded");
    let run = temp.start();
    for (is_loaded, mode) in [
        (false, PlatformMode::Booting),
        (true, PlatformMode::Reconciling),
    ] {
        run.modes.begin_stop(false);
        assert_eq!(run.modes.platform_mode(), PlatformMode::ShuttingDown);
        run.modes.keep_running(is_loaded);
        assert_eq!(run.modes.platform_mode(), mode);
        let entry = run.modes.permits(Action::ManualEntry).unwrap_err();
        assert_eq!(entry.code, ReasonCode::PlatformNotReady);
    }
    run.modes.ready();
    assert_eq!(run.modes.platform_mode(), PlatformMode::Ready);
}

#[test]
fn t_api_143_the_topic_shows_each_change_of_the_mode_and_of_a_session() {
    let temp = Temp::new("t-api-143");
    let run = temp.start();
    run.modes.sees_the_sessions();
    let messages = run.modes.subscribe(&Topic::System).unwrap().messages;
    let first = system(&messages);
    assert_eq!(first["stop"], Value::Null);
    let spx = &first["sessions"]["instruments"][0];
    assert_eq!([&spx["id"], &spx["state"]], ["SPX", "OPEN"]);
    assert_eq!(first["sessions"]["now"], NOW_TEXT);

    // Nothing opens or closes in this hour, and nobody is told of it.
    run.move_clock(3_600);
    run.modes.sees_the_sessions();
    assert_eq!(messages.recv_timeout(QUIET), Err(RecvTimeoutError::Timeout));
    run.move_clock(6 * 3_600);
    run.modes.sees_the_sessions();
    let closed = system(&messages);
    assert_eq!(
        closed["sessions"]["instruments"][0]["state"], "CLOSED",
        "{closed}"
    );

    run.modes.begin_stop(true);
    let stops = system(&messages);
    assert_eq!(stops["platform_mode"], "SHUTTING_DOWN");
    let began = "2027-03-10T17:30:00-05:00";
    let expected = json!({"began": began, "restarts": true, "asked": null});
    assert_eq!(stops["stop"], expected);
    let token = "st_1".to_owned();
    let seen = Seen::default();
    run.modes.asks(Some(Asked { token, seen }));
    assert_eq!(system(&messages)["stop"]["asked"]["token"], "st_1");
    run.modes.keep_running(true);
    let goes_on = system(&messages);
    assert_eq!(goes_on["stop"], Value::Null);
    assert_eq!(goes_on["platform_mode"], "RECONCILING");
}

/// Something is handed over between the mark and the end, so the mark is not the last record.
#[test]
fn the_journal_is_closed_behind_its_last_mark_and_behind_nothing_else() {
    let temp = Temp::new("seal");
    let run = temp.start();
    run.modes.begin_stop(false);
    // Without a mark there is nothing to close it behind.
    assert!(!run.modes.seal());
    let mark = |n: u32| run.modes.mark((id(n), key(n)), Vec::new(), Vec::new());
    let is_durable = || run.modes.mark_is() == Mark::Durable;
    mark(1);
    wait_until(is_durable);
    accepted(run.engage(2), 2);
    assert!(!run.modes.seal());
    mark(3);
    wait_until(is_durable);
    // The owner is pressing the kill switch at this moment, and its record comes next.
    run.modes.lock().engaging = 1;
    assert!(!run.modes.seal());
    run.modes.lock().engaging = 0;
    assert!(run.modes.seal());

    // A switch and a halt have no record any more, and they are no fault of the journal.
    assert_eq!(next_seq(&run.modes), None);
    let _ = run.release(4);
    let latched = run.modes.latched();
    assert!(latched.is_empty(), "{latched:?}");
    run.stop();
    let records = Reader::open(&temp.0).unwrap().records_after(0).unwrap();
    let is_mark = |record: &Record| {
        matches!(
            record.event,
            Event::ModeChanged(ModeChanged::PlannedStop { .. })
        )
    };
    assert!(is_mark(&records.last().unwrap().1));
    // The next run has the modes that stood before the mark.
    assert!(temp.start().is_engaged());
}

/// 19 §4: only a journal that can be read says that nobody owns the app.
#[test]
fn a_journal_that_cannot_be_read_does_not_say_that_there_is_no_owner() {
    let temp = Temp::new("no-owner");
    let run = temp.start();
    assert!(!run.modes.has_owner());
    let other = Temp::new("no-owner-other");
    other.start().stop();
    let reader = Reader::open(&other.0).unwrap();
    fs::write(other.0.intellect_db(), "").unwrap();
    read_from(&run.modes, reader);
    assert!(run.modes.has_owner());
}
