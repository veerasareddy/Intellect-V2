//! The watchdog beside the core (04 §7a). The test makes its rounds and the laps of the core, so it
//! says who stands still and for how long.

use super::super::alerts::Told as Inbox;
use super::*;
use crate::market_loop::tests::until;
use crate::trading_core::inbox::watch::STILL;
use crate::watchdog::{Rounds, Watchdog, Watched};
use std::cell::Cell;
use storage::sql_for_tests::Held as Lock;

/// The rounds in which the owner's limit of 1 s goes by (decision D-83): the first one sees what was
/// asked, and ten more of 100 ms are the second.
const PAST_THE_LIMIT: u32 = 11;

fn watched(parts: &Parts, to_core: &ToCore) -> Watched {
    Watched {
        to_core: to_core.clone(),
        journal: Arc::clone(&parts.journal),
        modes: parts.modes.clone(),
        in_force: parts.in_force.clone(),
        clock: Arc::clone(&parts.clock),
        ids: Box::new(SeededIds::new(77)),
    }
}

pub(super) fn beside() -> (Both, Rounds) {
    Both::with(|setup| Rounds::new(watched(&setup.parts, &setup.to_core)))
}

/// The limit goes by, and the core hears of it.
pub(super) fn waits_too_long(both: &mut Both, rounds: &mut Rounds) {
    for _ in 0..PAST_THE_LIMIT {
        rounds.next();
    }
    for _ in 0..3 {
        both.bench.lap();
    }
}

/// The owner's Resume while the journal commits.
fn resumes(modes: &ModeController, n: u32) -> bool {
    let own = owner_command(n);
    let halts = modes.halts();
    modes.resume(own.id, own.key, Ok(()), halts).is_ok()
}

/// The commit with the record of a new entry hangs.
pub(super) fn hung(both: &mut Both) -> (Lock, OrderId) {
    let lock = hold(&both.bench.temp.0).unwrap();
    assert_eq!(both.bench.propose(OTHER).outcome, Outcome::Approved);
    (lock, both.bench.core.waiting[0].creates.unwrap())
}

pub(super) fn comes_back(both: &Both, lock: Lock) {
    drop(lock);
    until(|| !both.bench.journal.is_outstanding());
}

/// The core stands while it has the state of the modes, which is the worst place for that.
#[test]
fn scenario_91_a_core_that_stands_still_is_halted_and_finds_the_latch_before_anything_else() {
    let (mut both, mut rounds) = beside();
    let target = both.buys();
    let alerts = Inbox::start(&both.bench);
    let modes = both.bench.modes.clone();
    both.bench.core.inbox.beats();
    rounds.next();

    // Its stop is breached, and an entry waits to be judged.
    let quote = bench::option((CALL, "0.10", "0.20"));
    both.bench.to_core.quote(Arc::new(quote));
    let offer = both.bench.offer(OTHER);
    let decided = both.bench.hands_over(offer).unwrap();
    let before = both.bench.sent().len();
    let gate = modes.gate(Action::AutomatedEntry, None).unwrap();
    for _ in 1..STILL {
        rounds.next();
    }
    assert_eq!(both.file(), []);
    rounds.next();
    drop(gate);
    let file = both.file();
    assert_eq!(file.len(), 1);
    let halted = Event::ModeChanged(ModeChanged::Halted(HaltCause::EngineHeartbeatAge));
    assert_eq!(file[0].event, halted);
    assert_eq!(modes.platform_mode(), PlatformMode::Halted);
    both.bench.written();
    let told = alerts.of("safety.halted.v1").remove(0).to_string();
    assert!(told.contains("stops may not run"), "{told}");
    alerts.end();
    assert_eq!(both.bench.sent().len(), before);
    assert!(!resumes(&modes, 1), "it still stands");

    both.bench.core.inbox.beats();
    rounds.next();
    both.settles();
    let decision = decided.try_recv().unwrap();
    assert_eq!(code(&decision), ReasonCode::HaltedResumeRequired);
    both.goes_on(3);
    let sent = both.bench.sent().split_off(before);
    assert_eq!(sent, ["cancel", "place"], "the exit goes on");
    assert_eq!(both.last_sell().trade_id, target.trade_id);

    // Both logs have the same record, so the next start does not halt by it again.
    assert_eq!(both.resumes(), Ok(()));
    assert_eq!(times(&both.records_of_the_core(), &file), [1]);
    drop((modes, rounds));
    let both = both.restarts();
    assert_eq!(both.bench.modes.platform_mode(), PlatformMode::Ready);
}

/// With the threads as they are in the engine.
#[test]
fn scenario_91_the_core_and_the_watchdog_each_find_that_the_other_one_stands_still() {
    let setup = Setup::wired();
    let (to_core, venue, clock) = (setup.to_core, setup.venue, setup.clock);
    let modes = setup.parts.modes.clone();
    let is_halted = || modes.platform_mode() == PlatformMode::Halted;
    let tries = Cell::new(0);
    let is_resumed = || {
        tries.set(tries.get() + 1);
        resumes(&modes, tries.get())
    };
    let watchdog = Watchdog::start(watched(&setup.parts, &to_core)).unwrap();
    let core = start(&to_core, setup.parts).unwrap();
    until(|| matches!(to_core.observed(), Ok(Some(_))));
    let held = venue.lock();
    until(is_halted);
    drop(held);
    until(is_resumed);

    // One that was ended is missed by nobody. One that has ended by itself is.
    let goes_by = || {
        let (ts, mono) = (clock.ts_ns(), clock.mono_ns());
        let tick = i64::try_from(TICK.as_nanos()).unwrap();
        clock.set(TsNs(ts.0 + tick), MonoNs(mono.0 + tick));
        thread::sleep(Duration::from_millis(2));
    };
    drop(watchdog);
    (0..2 * STILL).for_each(|_| goes_by());
    assert!(!is_halted());
    to_core.watches();
    until(|| {
        goes_by();
        is_halted()
    });
    to_core.watches();
    until(|| {
        goes_by();
        is_resumed()
    });
    to_core.stop();
    core.join().unwrap();
}

/// 10 §2, 04 §7a: the latch of a hung commit is set by nobody but the watchdog.
#[test]
fn scenario_85_with_a_write_that_hangs_the_hard_stop_leaves_and_the_late_commit_frees_nothing() {
    let (mut both, mut rounds) = beside();
    let target = both.buys();
    let (lock, entry) = hung(&mut both);
    let before = both.bench.sent().len();
    waits_too_long(&mut both, &mut rounds);
    both.settles();
    assert_eq!(both.bench.modes.platform_mode(), PlatformMode::Halted);
    assert_eq!(both.bench.state(entry), Some(OrderState::NotSent));
    both.does(What::StopExit {
        trade_id: target.trade_id,
        stop: StopExit::HardStop,
        record: None,
    });
    both.goes_on(3);
    assert_eq!(both.bench.sent().split_off(before), ["cancel", "place"]);
    both.nothing_left_without_a_record();
    assert_eq!(both.resumes().unwrap_err(), "HALT_CONDITION_UNHEALTHY");
    let [_, replays] = both.bench.journal.awaited();
    assert_eq!(replays, (0, 0), "nothing was brought behind the commit");

    comes_back(&both, lock);
    rounds.next();
    both.goes_on(3);
    assert!(both.bench.core.has_failed);
    assert_eq!(both.bench.sent().len(), before + 2);
    assert_eq!(both.resumes(), Ok(()));
    both.is_what_the_journal_says();
    both.goes_on(3);
    assert_eq!(both.bench.modes.platform_mode(), PlatformMode::Ready);
}

/// 10 §2: an append without an answer counts as failed. No command leaves by it, the core goes on,
/// and once the log answers again the exit is decided again.
#[test]
fn scenario_85_an_emergency_log_that_hangs_too_holds_nobody_and_lets_nothing_leave() {
    let (mut both, mut rounds) = beside();
    let target = both.buys();
    let (lock, _) = hung(&mut both);
    let answers = Arc::clone(&both.answers);
    // Its thread cannot get rid of its first answer, so it does not come to the next append.
    let silent = answers.lock().unwrap();
    waits_too_long(&mut both, &mut rounds);
    let before = both.bench.sent().len();
    both.decides(flatten(target.trade_id));
    both.bench.lap();
    assert!(both.writer.is_outstanding());
    waits_too_long(&mut both, &mut rounds);
    assert!(!both.bench.core.failure.waits(), "a turn would come back");
    for _ in 0..20 {
        both.bench.advance(TICK);
        both.bench.lap();
    }
    assert_eq!(both.bench.sent().len(), before);

    drop(silent);
    until(|| !both.writer.is_outstanding());
    both.goes_on(20);
    assert_eq!(both.bench.sent().split_off(before), ["cancel", "place"]);
    both.nothing_left_without_a_record();
    comes_back(&both, lock);
    assert_eq!(both.resumes(), Ok(()));
    both.is_what_the_journal_says();
}

/// The journal can have the Resume although it was refused, and the next start still halts.
#[test]
fn t_fsm_096_a_resume_whose_replay_hangs_is_refused_and_latched_anew() {
    let (mut both, mut rounds) = beside();
    both.fails();
    let modes = both.bench.modes.clone();
    let own = owner_command(both.next());
    let halts = modes.halts();
    let lock = hold(&both.bench.temp.0).unwrap();
    let resumed = thread::scope(|scope| {
        let resumed = scope.spawn(|| modes.resume(own.id, own.key, Ok(()), halts));
        while !both.bench.core.failure.commits() {
            both.bench.lap();
            thread::yield_now();
        }
        waits_too_long(&mut both, &mut rounds);
        resumed.join().unwrap()
    });
    assert!(resumed.is_err());
    comes_back(&both, lock);
    both.settles();
    let resume = Event::ModeChanged(ModeChanged::Resume);
    let records = both.records_of_the_core();
    assert!(records.iter().any(|it| it.event == resume), "it came late");
    assert_eq!(modes.platform_mode(), PlatformMode::Halted);
    drop((modes, rounds));
    let mut both = both.restarts();
    assert_eq!(both.bench.modes.platform_mode(), PlatformMode::Halted);
    assert_eq!(both.resumes(), Ok(()));
}

/// The owner's figure (decision D-83), and the next one without a restart.
#[test]
fn t_cfg_002_the_limit_of_a_hung_write_is_the_one_that_is_in_force() {
    let (mut both, mut rounds) = beside();
    let (lock, _) = hung(&mut both);
    let mut has_failed_after = |rounds_of: u32, both: &mut Both| {
        (0..rounds_of).for_each(|_| rounds.next());
        both.bench.lap();
        both.bench.core.has_failed
    };
    let not_yet = has_failed_after(PAST_THE_LIMIT - 1, &mut both);
    assert!(!not_yet, "a second has not gone by");
    let in_force = &both.bench.core.world.in_force;
    in_force.set("journal.hang_limit_ms", SettingValue::Int(1_500));
    assert!(
        !has_failed_after(5, &mut both),
        "the limit in force is 1.5 s"
    );
    assert!(has_failed_after(1, &mut both));
    comes_back(&both, lock);
}

/// 04 §7a: a day that is played waits for the record of an order no longer than that.
#[test]
fn a_turn_with_a_waiting_order_comes_back_from_a_commit_that_hangs() {
    let setup = Setup::wired();
    let (to_core, venue, clock) = (setup.to_core, setup.venue, setup.clock);
    let (modes, dir) = (setup.parts.modes.clone(), setup.temp);
    let _watchdog = Watchdog::start(watched(&setup.parts, &to_core)).unwrap();
    let at = Now {
        ts_ns: clock.ts_ns(),
        mono_ns: clock.mono_ns(),
    };
    let market = Some(Arc::new(snapshot(&*clock, &MARKET)));
    let offer = offer_of(&*clock, &mut SeededIds::new(9), OWN, CALL);
    let (core, mut turns) = start_played(&to_core, setup.parts, clock).unwrap();
    assert_eq!(turns.turn(at, market), Ok(()));
    let lock = hold(&dir.0).unwrap();
    let decided = to_core.propose(offer).unwrap();
    assert_eq!(turns.turn(at, None), Ok(()));
    assert_eq!(decided.try_recv().unwrap().outcome, Outcome::Approved);
    assert_eq!(modes.platform_mode(), PlatformMode::Halted);
    assert!(venue.lock().sent.is_empty());
    drop(lock);
    to_core.stop();
    core.join().unwrap();
}
