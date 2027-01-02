//! A commit that hangs under a played day (04 §7a). The market waits for the records of each moment,
//! and it stops waiting when nothing can come of it. SQLite tries for 5 s, so all that is asked here
//! happens before the commit has failed. And a core that stands still.

use super::short::{END, TRADE, own_day, owner, unchanged};
use super::*;
use crate::engine::tests::modes_of;
use crate::mode_controller::Action;
use intellect_core::trading_types::HaltCause;
use storage::sql_for_tests::emergency_records;

/// 10:21:59. A second later the day has its first Decision, and no order comes of it.
const JUDGES: i64 = (52 * 60 + 59) * 1_000;

/// 09:31:59 of a day of the owner. A second later it has its first Decision and the entry.
const ENTERS: i64 = 179_000;

/// The day a second before its first Decision, with all that was decided before.
fn begun(temp: &Temp, day: &Day, clock: &Arc<VirtualClock>, until: i64) -> Engine {
    let engine = loaded_with(temp, day, clock);
    goes_on(&engine, clock, How::AtOnce, until);
    engine
}

/// So much time goes by, and somebody asks the market for the time of its day.
fn asks(engine: &Engine, clock: &VirtualClock, seconds: i64) -> String {
    let gone = seconds * SECOND;
    clock.set(
        TsNs(clock.ts_ns().0 + gone),
        MonoNs(clock.mono_ns().0 + gone),
    );
    time(in_the_market(engine, |market| time_of(market)))
}

fn stored_decisions(run: &DataDir) -> usize {
    decisions(&up_to(run, SETTLED)).len()
}

/// The watchdog of a run is there before its core, and writes into the emergency log of the run.
#[test]
fn a_played_day_has_a_watchdog_that_halts_a_core_which_stands_still() {
    let (temp, clock) = (Temp::new("hung-core"), clock());
    let engine = begun(&temp, &SAMPLE, &clock, JUDGES);
    let (run, modes) = (run_of(&temp), modes_of(&engine));
    // Each lap of the core asks for the modes.
    let gate = modes.gate(Action::Flatten, None).unwrap();
    until(|| !emergency_records(&run).unwrap().is_empty());
    drop(gate);
    assert_eq!(modes.halt_causes(), [HaltCause::EngineHeartbeatAge]);
    engine.shutdown().unwrap();
}

/// The watchdog of the run latches the journal after `journal.hang_limit_ms` (decision D-83).
#[test]
fn a_day_goes_on_behind_a_hung_commit_once_the_watchdog_has_latched_the_journal() {
    let (temp, clock) = (Temp::new("hung-latched"), clock());
    let engine = begun(&temp, &SAMPLE, &clock, JUDGES);
    let run = run_of(&temp);
    let held = hold(&run).unwrap();
    assert_eq!(asks(&engine, &clock, 2), "10:22:01.000");
    let halts = modes_of(&engine).halt_causes();
    assert_eq!(halts, [HaltCause::JournalAppendFailures]);
    // It waits for none of the next moments either.
    assert_eq!(asks(&engine, &clock, 9), "10:22:10.000");
    assert_eq!(stored_decisions(&run), 0);
    drop(held);
    // The late commit lands; the journal was given up, so nothing waits for it.
    until(|| stored_decisions(&run) == 1);
    stop_journal(&engine);
    engine.shutdown().unwrap();
}

/// The entry would fill at 09:33:00. Its record comes too late, and nothing leaves by it.
#[test]
fn scenario_85_a_played_day_takes_an_entry_back_whose_record_hangs() {
    let (temp, clock) = (owner("hung-order", &json!({}), unchanged), clock());
    let engine = begun(&temp, &own_day(&TRADE, END), &clock, ENTERS);
    let run = run_of(&temp);
    let held = hold(&run).unwrap();
    assert_eq!(asks(&engine, &clock, 2), "09:32:01.000");
    let halts = modes_of(&engine).halt_causes();
    assert_eq!(halts, [HaltCause::JournalAppendFailures]);
    assert_eq!(asks(&engine, &clock, 90), "09:33:31.000");
    let is_refused = |record: &Record| matches!(record.event, Event::OrderNotSent(_));
    until(|| emergency_records(&run).unwrap().iter().any(is_refused));
    drop(held);
    let is_created = |line: &String| line.contains("OrderCreated Buy");
    until(|| story(&up_to(&run, END)).iter().any(is_created));
    stop_journal(&engine);
    let story = story(&up_to(&run, END));
    assert!(
        story.last().unwrap().contains("OrderCreated Buy"),
        "{story:?}"
    );
    engine.shutdown().unwrap();
}

/// Nobody has latched anything: the limit in force is a minute. Whoever asks the market during the
/// end has an answer too.
#[test]
fn the_end_of_the_engine_ends_the_wait_of_the_market_for_a_hung_commit() {
    let settings = json!({"journal.hang_limit_ms": 60_000});
    let (temp, clock) = (owner("hung-ends", &settings, unchanged), clock());
    let engine = begun(&temp, &own_day(&TRADE, END), &clock, ENTERS);
    let run = run_of(&temp);
    let held = hold(&run).unwrap();
    thread::scope(|scope| {
        let asked = scope.spawn(|| asks(&engine, &clock, 2));
        // Longer than the shipped limit.
        thread::sleep(Duration::from_millis(1_500));
        assert!(!asked.is_finished());
        let ends = scope.spawn(|| engine.shutdown());
        // Which time it is told is open: the core can end before the market is at that moment.
        asked.join().unwrap();
        assert_eq!(stored_decisions(&run), 0);
        drop(held);
        // A commit that had failed in the meantime would be an error here.
        ends.join().unwrap().unwrap();
    });
}
