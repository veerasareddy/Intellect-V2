//! A commit that hangs under a played day (04 §7a). The market waits for the records of each moment,
//! and it stops waiting when nothing can come of it. SQLite tries for 5 s, so all that is asked here
//! happens before the commit has failed.

use super::*;
use crate::engine::tests::modes_of;
use intellect_core::trading_types::HaltCause;

/// 10:21:59. A second later the day has its first Decision, and no order comes of it.
const JUDGES: i64 = (52 * 60 + 59) * 1_000;

/// The day a second before its first Decision, with all that was decided before.
fn begun(temp: &Temp, clock: &Arc<VirtualClock>) -> Engine {
    let engine = loaded_with(temp, &SAMPLE, clock);
    goes_on(&engine, clock, How::AtOnce, JUDGES);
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

/// The latch is set by hand here: what watches the commits comes with M1-89.
#[test]
fn a_day_goes_on_behind_a_hung_commit_once_the_journal_is_latched_for_it() {
    let (temp, clock) = (Temp::new("hung-latched"), clock());
    let engine = begun(&temp, &clock);
    let run = run_of(&temp);
    let held = hold(&run).unwrap();
    thread::scope(|scope| {
        let asked = scope.spawn(|| asks(&engine, &clock, 2));
        thread::sleep(Duration::from_millis(400));
        assert!(!asked.is_finished());
        modes_of(&engine).halt(HaltCause::JournalAppendFailures);
        assert_eq!(asked.join().unwrap(), "10:22:01.000");
    });
    // It waits for none of the next moments either.
    assert_eq!(asks(&engine, &clock, 9), "10:22:10.000");
    assert_eq!(stored_decisions(&run), 0);
    drop(held);
    stop_journal(&engine);
    assert_eq!(stored_decisions(&run), 1);
    engine.shutdown().unwrap();
}

/// Nobody has latched anything. Whoever asks the market during the end has an answer too.
#[test]
fn the_end_of_the_engine_ends_the_wait_of_the_market_for_a_hung_commit() {
    let (temp, clock) = (Temp::new("hung-ends"), clock());
    let engine = begun(&temp, &clock);
    let run = run_of(&temp);
    let held = hold(&run).unwrap();
    thread::scope(|scope| {
        let asked = scope.spawn(|| asks(&engine, &clock, 2));
        thread::sleep(Duration::from_millis(400));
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
