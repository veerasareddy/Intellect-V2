//! What the signal thread judges and hands on. What a whole day gives stands in `player::tests`.

use super::*;
use crate::market_loop::tests::logged;
use crate::trading_core::start_played as start_core;
use crate::trading_core::tests::bench::{self, Bench, CALL, OWN, Setup, strategy_of};
use intellect_core::id::SeededIds;
use intellect_core::rule::TimeFrame;
use intellect_core::scope::UnderlyingId;
use intellect_core::time::TsNs;
use trading::signal::decision::Strategy;
use trading::signal::scan::BarOf;

/// That of the bench.
const NOW: TsNs = TsNs(1_804_692_600_000_000_000);

fn plan(strategies: Vec<Strategy>) -> Arc<Plan> {
    let activated = bench::plan(2, &[(OWN, false)]).activated().cloned();
    Arc::new(Plan::new(activated, Vec::new(), strategies))
}

fn signals(in_force: InForce, strategies: Vec<Strategy>) -> Signals {
    Signals {
        plan: plan(strategies),
        in_force,
        memory: Memory::since(NOW, &[]).unwrap(),
        ids: Box::new(SeededIds::new(5)),
        account: ("sim:paper:RUN1".parse().unwrap(), PlanStep::NoPlanRead),
        waits: Waits::default(),
    }
}

fn nothing() -> MarketSnapshot {
    MarketSnapshot {
        at: NOW,
        instruments: Vec::new(),
        is_day_over: false,
    }
}

/// The plan names a version that is not in force. The bars wait until both are of one version, and
/// the log says once that nothing is judged.
#[test]
fn bars_wait_while_the_plan_and_the_configuration_are_not_of_one_version() {
    let in_force = InForce::shipped();
    let mut signals = signals(in_force.clone(), vec![strategy_of(OWN)]);
    let bar = |minutes: i64| BarClosed {
        of: BarOf::StrikesOf(UnderlyingId::Spx),
        time_frame: TimeFrame::Min2,
        ts: TsNs(NOW.0 + (minutes - 2) * 60 * SECOND),
        close: TsNs(NOW.0 + minutes * 60 * SECOND),
    };
    let goes_on = |signals: &mut Signals, second: i64, closed| {
        let judged = signals.judge(&nothing(), closed, Book::Dry, MonoNs(second * SECOND));
        assert_eq!(judged.unwrap().len(), 0);
    };
    let lines = logged(|| {
        goes_on(&mut signals, 10, vec![bar(2)]);
        goes_on(&mut signals, 15, Vec::new());
    });
    assert_eq!(lines, [""; 0]);
    let lines = logged(|| {
        goes_on(&mut signals, 16, vec![bar(4)]);
        goes_on(&mut signals, 17, Vec::new());
    });
    let why = "WARN no bar is judged: the plan does not name the configuration that is in force";
    assert_eq!(lines, [why]);
    assert_eq!(signals.waits.bars, [bar(2), bar(4)]);

    let mut own = strategy_of(OWN);
    own.receipt.config = in_force.now().version();
    signals.plan = plan(vec![own]);
    goes_on(&mut signals, 18, Vec::new());
    assert!(signals.waits.bars.is_empty() && signals.waits.since.is_none());
}

/// Without room the core gets a turn, and everything has its record in the order of the signals.
#[test]
fn what_finds_no_room_at_the_core_goes_again_after_a_turn() {
    let mut other = Bench::new();
    other.press(true);
    let ended = other.propose(CALL);
    let setup = Setup::wired();
    let (to_core, clock) = (setup.to_core.clone(), setup.clock.clone());
    let (journal, modes) = (Arc::clone(&setup.parts.journal), setup.parts.modes.clone());
    let at = Now {
        ts_ns: clock.ts_ns(),
        mono_ns: clock.mono_ns(),
    };
    let (core, turns) = start_core(&to_core, setup.parts, clock).unwrap();
    let mut played = Played {
        signals: signals(InForce::shipped(), Vec::new()),
        core: to_core.clone(),
        turns,
        modes,
        is_ready: true,
        traced: 0,
    };
    played.turns.turn(at, None).unwrap();
    let last = || journal.hand_over(Vec::new()).unwrap().end;
    let before = last();
    let mut ids = SeededIds::new(31);
    for _ in 0..200 {
        let mut one = Box::new(ended.clone());
        one.decision_id = DecisionId::draw(&mut ids, NOW).unwrap();
        assert!(played.hand_over(Judged::Ended(one), at).unwrap().is_none());
    }
    played.turns.turn(at, None).unwrap();
    assert_eq!(last(), before + 200);
    to_core.stop();
    core.join().unwrap();
}

/// The market waits for a slow commit as long as it takes. The log says it at the first one alone.
#[test]
fn a_long_wait_is_said_once() {
    let (moments, taken) = sync_channel::<Moment>(1);
    let (tell, done) = sync_channel(1);
    let thread = thread::spawn(move || {
        while taken.recv().is_ok() {
            // The one who waits can begin long after this, on a slow machine.
            thread::sleep(LATE * 3);
            tell.send(Ok(())).unwrap();
        }
    });
    let mut signals = ToSignals {
        plan: Arc::default(),
        time: Arc::new(VirtualClock::new(NOW, MonoNs(5))),
        moments: Some(moments),
        done,
        thread: Some(thread),
        is_late: false,
    };
    let lines = logged(|| {
        for _ in 0..2 {
            assert!(signals.take(Arc::new(nothing()), Vec::new()).is_ok());
        }
    });
    let why = "WARN the day stands still, because its trades are not stored yet";
    assert_eq!(lines, [why]);
}

/// REQ-MD-011: the boot gate asks for a live price of the underlying that is not older than five
/// seconds, and for a chain with contracts.
#[test]
fn there_is_a_market_with_a_fresh_price_and_a_chain() {
    let of = |change: &dyn Fn(&mut InstrumentState)| {
        let clock = VirtualClock::new(NOW, MonoNs(5));
        let mut market = bench::snapshot(&clock, &bench::MARKET);
        change(Arc::make_mut(&mut market.instruments[0]));
        signals(InForce::shipped(), vec![strategy_of(OWN)]).has_a_market(&market)
    };
    let aged = |by: i64| {
        move |state: &mut InstrumentState| {
            let mut last = state.last.unwrap();
            last.recv_ts = TsNs(NOW.0 - by);
            state.last = Some(last);
        }
    };
    assert!(of(&aged(FRESH)));
    assert!(!of(&aged(FRESH + 1)));
    assert!(!of(&|state| state.last = None));
    assert!(!of(&|state| state.feed = FeedQuality::Stale));
    assert!(!of(&|state| {
        let chain = state.chain.as_mut().unwrap();
        chain.contracts.clear();
    }));
}
