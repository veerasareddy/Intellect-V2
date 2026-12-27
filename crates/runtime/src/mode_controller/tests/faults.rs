//! What holds when the journal, the clock, a read or the engine itself fails.

use super::*;
use crate::trading_core::ToCore;
use intellect_core::id::IdError;
use std::sync::atomic::AtomicU32;
use uuid::Uuid;

const NO_JOURNAL: &str = "journal_append_failures";

/// No start gets as far as the controller when its check of the data finds damage.
#[test]
fn t_fsm_097_a_halt_for_damaged_data_can_be_ended_after_a_start_that_found_it_sound() {
    let temp = Temp::new("sound-again");
    let run = temp.start();
    run.modes.halt(HaltCause::DatabaseIntegrity);
    run.stop();
    for _ in 0..3 {
        let run = temp.start();
        assert_eq!(run.state(), "HALTED");
        assert_eq!(run.conditions(), [("database_integrity".into(), true)]);
        run.stop();
    }
    let run = temp.start();
    accepted(run.resume(1), 1);
    run.stop();
    assert_eq!(temp.start().conditions(), []);
}

#[test]
fn t_api_178_without_a_journal_the_first_run_does_not_end() {
    // The commit gives up after five seconds, so the command was taken before the fault. The refusal
    // names what holds the command up, also when something else halted before.
    let temp = Temp::new("first-run-lost");
    let run = first_run(&temp);
    run.modes.halt(HaltCause::LedgerUnbalancedEntries);
    run.wait();
    let held = temp.hold();
    let halted = halted_by(NO_JOURNAL);
    assert_eq!(refused(finish_setup(&run, 1, false)), halted);
    drop(held);
    assert_eq!(run.state(), "HALTED");
    // The journal had taken it, and nobody knows what of it is stored. Paper stays on the safe side.
    assert_eq!(paper(&run), SIMULATED);
    // The command again, and a new one.
    assert_eq!(refused(finish_setup(&run, 1, false)), halted);
    assert_eq!(refused(finish_setup(&run, 2, false)), halted);
    let after = temp.killed();
    let reader = Reader::open(&after.0).unwrap();
    assert!(!reader.first_run_ended().unwrap());

    let temp = Temp::new("first-run-no-journal");
    let run = first_run(&temp);
    run.modes.halt(HaltCause::LedgerUnbalancedEntries);
    accepted(finish_setup(&run, 1, true), 1);
    run.journal.shutdown().unwrap();
    assert_eq!(refused(finish_setup(&run, 2, false)), halted);
}

/// A command that was refused is not done later.
#[test]
fn t_api_178_without_an_id_the_first_run_does_not_end_later_either() {
    let temp = Temp::new("first-run-no-id");
    let run = first_run(&temp);
    run.wait();
    run.clock.set(TsNs(-1), MonoNs(5));
    let halted = halted_by(NO_JOURNAL);
    assert_eq!(refused(finish_setup(&run, 1, false)), halted);
    run.clock.set(TsNs(NOW), MonoNs(6));
    accepted(run.engage(2), 2);
    assert_eq!(refused(finish_setup(&run, 1, false)), halted);
    run.stop();
    let reader = Reader::open(&temp.0).unwrap();
    assert!(!reader.first_run_ended().unwrap());
    assert!(temp.start().is_engaged());
}

/// The list can be left while the journal has no room: the answer waits for it.
#[test]
fn t_api_178_a_first_run_that_ends_without_room_in_the_journal_waits_for_it() {
    let temp = Temp::new("first-run-no-room");
    let run = first_run(&temp);
    run.wait();
    let held = temp.hold();
    fill(&run);
    let other = clone_of(&run);
    let done = beside(move || finish_setup(&other, 1, false));
    wait_until(|| paper(&run) == SIMULATED);
    run.clock.set(TsNs(NOW + 7), MonoNs(6));
    assert!(done.recv_timeout(QUIET).is_err());
    drop(held);
    accepted(done.recv_timeout(LIMIT).unwrap(), 1);
    // The record has the time of the command, not that of the room.
    let reader = Reader::open(&temp.0).unwrap();
    let (_, record) = reader.record_by_key(&key(1)).unwrap().unwrap();
    assert_eq!(record.ts_ns, TsNs(NOW));
    assert_eq!(paper(&temp.killed().start()), SIMULATED);
}

/// Without an id there is no record. The change holds, and it gets its record with the time of the
/// next try, together with those that came after it.
#[test]
fn t_fsm_096_a_change_without_an_id_halts_and_holds_and_is_recorded_later() {
    let temp = Temp::new("no-id");
    let run = temp.start();
    run.modes.ready();
    accepted(run.engage(1), 1);
    // No id can name a time before 1970.
    run.clock.set(TsNs(-1), MonoNs(5));
    assert_eq!(refused(run.release(2)), halted_by(NO_JOURNAL));
    assert!(run.is_engaged());
    accepted(run.dry_run(3, PAPER, true, false), 3);
    assert_eq!(run.mode()["dry_run"]["paper"], json!(true));
    assert_eq!(run.state(), "HALTED");
    assert_eq!(run.journal.durable_seq(), 1);

    run.clock.set(TsNs(NOW + 7), MonoNs(6));
    accepted(run.engage(4), 4);
    // The halt, Dry Run and the second switch.
    assert_eq!(run.journal.durable_seq(), 4);
    let shown = (run.mode(), run.safety()["halt"]["since_ts_ns"].clone());
    assert_eq!(shown.1, json!(NOW + 7));
    let after = temp.killed().start();
    assert_eq!((after.mode(), after.conditions().len()), (shown.0, 1));
    let halt = after.safety()["halt"].clone();
    assert_eq!(
        (&halt["cause"], &halt["since_ts_ns"]),
        (&json!(NO_JOURNAL), &shown.1)
    );
}

fn has_waiting(run: &Run) -> bool {
    !run.modes.lock().pending.is_empty()
}

/// The end of the engine is the last try, and it waits for room also after such a fault.
#[test]
fn t_fsm_096_a_change_that_had_no_id_is_not_lost_at_the_end() {
    for is_full in [false, true] {
        let temp = Temp::new(&format!("no-id-at-the-end-{is_full}"));
        let run = temp.start();
        run.clock.set(TsNs(-1), MonoNs(5));
        accepted(run.engage(1), 1);
        let held = is_full.then(|| temp.hold());
        if is_full {
            fill(&run);
        }
        run.clock.set(TsNs(NOW), MonoNs(6));
        let stopped = beside(move || run.stop());
        if is_full {
            assert!(stopped.recv_timeout(QUIET).is_err());
        }
        drop(held);
        stopped.recv_timeout(LIMIT).unwrap();
        let after = temp.start();
        assert!(after.is_engaged());
        assert_eq!(after.conditions(), [(NO_JOURNAL.into(), true)]);
    }
}

#[test]
fn t_a_005_after_the_end_no_entry_is_allowed() {
    let temp = Temp::new("closed-not-ready");
    let run = temp.start();
    run.modes.ready();
    assert!(run.modes.permits(Action::AutomatedEntry).is_ok());
    let modes = run.modes.clone();
    run.stop();
    for _ in 0..2 {
        let safety = to_value(modes.safety()).unwrap();
        assert_eq!(safety["state"], "DEGRADED");
        for action in [Action::AutomatedEntry, Action::ManualEntry] {
            let refused = modes.permits(action).unwrap_err();
            assert_eq!(refused.code, ReasonCode::PlatformNotReady);
        }
        // Nobody can call it ready again.
        modes.ready();
    }
}

/// 16 §1: live starts in Dry Run and on the simulator every time, whatever a record says.
#[test]
fn t_api_009_live_is_on_the_simulator_at_every_start() {
    let temp = Temp::new("live-start");
    temp.start().stop();
    let row = "INSERT INTO mode_state VALUES (1, 'live', 0, 0, 'ACCOUNT', 'ACCOUNT', 0, NULL)";
    temp.hold().write(row).unwrap();
    let mode = temp.start().mode();
    assert_eq!(mode["dry_run"], json!({"paper": false, "live": true}));
    let routes = json!({"paper": "ACCOUNT", "live": "SIM"});
    assert_eq!(mode["manual_route"], routes);
    temp.hold()
        .write("UPDATE mode_state SET paper_manual_route = 'SIM', live_manual_route = 'SIM'")
        .unwrap();
    let mode = temp.start().mode();
    assert_eq!(mode["manual_route"]["paper"], "SIM");
}

/// 16 §4: it acts at once, also when the look for its key takes long.
#[test]
fn t_api_012_the_kill_switch_acts_before_its_key_is_looked_up() {
    let temp = Temp::new("slow-read");
    let run = temp.start();
    run.modes.ready();
    let engage = |n: u32, engaged_after: bool| {
        let shared = Arc::clone(&run.modes.0);
        let reader = shared.reader.lock().unwrap();
        let other = clone_of(&run);
        let answer = beside(move || other.engage(n));
        wait_until(|| run.is_engaged());
        assert!(answer.recv_timeout(QUIET).is_err());
        assert!(run.modes.permits(Action::AutomatedEntry).is_err());
        drop(reader);
        accepted(answer.recv_timeout(LIMIT).unwrap(), n);
        assert_eq!(run.is_engaged(), engaged_after);
    };
    engage(1, true);
    accepted(run.release(2), 2);
    let recorded = run.journal.durable_seq();
    // As a new run has it, which knows the key only from the journal: it does nothing twice.
    run.modes.lock().answers.clear();
    engage(1, false);
    assert_eq!(run.journal.durable_seq(), recorded);
}

/// Frees the journal at the draw that `at` counts down to, and waits until it has room.
struct FreesRoom {
    at: Arc<AtomicU32>,
    held: Arc<Mutex<Option<Held>>>,
    journal: Arc<Mutex<Option<Arc<JournalWriter>>>>,
    ids: SeededIds,
}

impl IdSource for FreesRoom {
    fn draw(&mut self, at: TsNs) -> Result<Uuid, IdError> {
        let counts = |left: u32| left.checked_sub(1);
        if self
            .at
            .try_update(Ordering::SeqCst, Ordering::SeqCst, counts)
            == Ok(1)
        {
            let journal = self.journal.lock().unwrap().clone().unwrap();
            let before = journal.durable_seq();
            if self.held.lock().unwrap().take().is_some() {
                wait_until(|| journal.durable_seq() > before + 1);
            }
        }
        self.ids.draw(at)
    }

    fn continue_at(&mut self, _: u64) {}
}

/// The room comes in the middle of a try. What waits behind does not go first.
#[test]
fn t_api_012_what_waits_for_room_is_recorded_in_its_order() {
    let temp = Temp::new("order");
    let (at, held, journal) = (Arc::default(), Arc::default(), Arc::default());
    let ids = FreesRoom {
        at: Arc::clone(&at),
        held: Arc::clone(&held),
        journal: Arc::clone(&journal),
        ids: SeededIds::new(7),
    };
    let run = temp.start_with(Box::new(ids));
    *journal.lock().unwrap() = Some(Arc::clone(&run.journal));
    *held.lock().unwrap() = Some(temp.hold());
    fill(&run);
    let other = clone_of(&run);
    let engaged = beside(move || other.engage(1));
    wait_until(|| run.modes.lock().answers.contains_key(&key(1)));
    // The switch draws first, then what comes behind it.
    at.store(2, Ordering::SeqCst);
    run.modes.halt(HaltCause::EngineHeartbeatAge);
    held.lock().unwrap().take();
    accepted(engaged.recv_timeout(LIMIT).unwrap(), 1);
    wait_until(|| run.modes.platform_mode() == PlatformMode::Halted && !has_waiting(&run));
    run.wait();
    // The halt is the last record.
    let reader = Reader::open(&temp.0).unwrap();
    let (seq, _) = reader.record_by_key(&key(1)).unwrap().unwrap();
    assert_eq!(seq, run.journal.durable_seq() - 1);
}

/// Takes a command as far as its place in what waits, and gives its ticket.
fn taken(run: &Run, n: u32, event: Event, unrecorded: Unrecorded) -> u64 {
    let change = Change {
        operation: "a command of this test",
        events: vec![(key(n), event)],
        unrecorded,
    };
    let mut state = run.modes.lock();
    let given = run
        .modes
        .given(&mut state, id(n), key(n), change, |_| Ok(()));
    match given.unwrap() {
        Given::Taken { ticket, .. } => ticket,
        _ => panic!("not taken"),
    }
}

/// Both callers of one command wait for it, and the first one takes it back.
#[test]
fn t_api_178_a_command_that_is_taken_back_is_refused_to_every_caller() {
    let temp = Temp::new("first-run-twice");
    let run = first_run(&temp);
    run.wait();
    run.clock.set(TsNs(-1), MonoNs(5));
    let left = OwnerProfileChanged::SetupLeft { show_again: false };
    let ticket = || {
        taken(
            &run,
            1,
            Event::OwnerProfileChanged(left),
            Unrecorded::Refused,
        )
    };
    let tickets = [ticket(), ticket()];
    assert_eq!(tickets[0], tickets[1]);
    for ticket in tickets {
        let done = run.modes.finish(key(1), ticket, Unrecorded::Refused);
        let done = done.map(|()| Accepted { command_id: id(1) });
        assert_eq!(refused(done), halted_by(NO_JOURNAL));
    }
}

/// Another change gets no id. What the journal has taken before goes on.
#[test]
fn t_api_012_a_missing_id_refuses_nothing_that_the_journal_has() {
    let temp = Temp::new("no-id-behind");
    let run = temp.start();
    accepted(run.engage(1), 1);
    let held = temp.hold();
    let release = Event::ModeChanged(ModeChanged::KillSwitch { engaged: false });
    let ticket = taken(&run, 2, release, Unrecorded::NotTaken);
    run.clock.set(TsNs(-1), MonoNs(5));
    accepted(run.dry_run(3, PAPER, true, false), 3);
    let other = clone_of(&run);
    let done = beside(move || other.modes.finish(key(2), ticket, Unrecorded::NotTaken));
    assert!(done.recv_timeout(QUIET).is_err());
    drop(held);
    assert!(done.recv_timeout(LIMIT).unwrap().is_ok());
    assert!(!run.is_engaged());
}

/// Gives no id for as many draws as are left.
struct Misses {
    left: u32,
    ids: SeededIds,
}

impl IdSource for Misses {
    fn draw(&mut self, at: TsNs) -> Result<Uuid, IdError> {
        match self.left.checked_sub(1) {
            Some(left) => {
                self.left = left;
                Err(IdError::PositionsUsedUp)
            }
            None => self.ids.draw(at),
        }
    }

    fn continue_at(&mut self, _: u64) {}
}

/// The halt for the missing id waits behind the change that has none.
#[test]
fn t_fsm_096_nothing_goes_before_a_change_without_an_id() {
    for left in 1..=6 {
        let temp = Temp::new(&format!("no-id-order-{left}"));
        let ids = SeededIds::new(7);
        let run = temp.start_with(Box::new(Misses { left, ids }));
        accepted(run.engage(1), 1);
        for _ in 0..3 {
            assert!(run.is_engaged());
        }
        run.wait();
        let reader = Reader::open(&temp.0).unwrap();
        let (seq, _) = reader.record_by_key(&key(1)).unwrap().unwrap();
        assert_eq!(seq, 1, "{left}");
    }
}

/// 10 §2: no record can stand in the emergency log without the latch in front of it. So as long as
/// the latch has no id, the core hears that nothing may go.
#[test]
fn t_fsm_299_nothing_goes_into_the_emergency_log_before_the_latch_has_a_record() {
    let temp = Temp::new("latch-without-id");
    let ids = SeededIds::new(7);
    let run = temp.start_with(Box::new(Misses { left: 8, ids }));
    run.modes.halt(HaltCause::JournalAppendFailures);
    run.modes.goes_on_in_the_file(ToCore::default());
    let mut asked = (0..20).map(|_| run.modes.for_the_file());
    assert!(asked.next().unwrap().is_none());
    let first = asked.flatten().next().unwrap();
    assert!(first[0].is_latch(), "{first:?}");
}

/// From the begin of the end on, also while it waits for room.
#[test]
fn t_a_005_no_entry_is_allowed_while_the_end_waits() {
    let temp = Temp::new("slow-end");
    let run = temp.start();
    run.modes.ready();
    let modes = run.modes.clone();
    let held = temp.hold();
    fill(&run);
    // Paper Dry Run speaks against no entry.
    let other = clone_of(&run);
    let done = beside(move || other.dry_run(1, PAPER, true, false));
    wait_until(|| modes.mode().dry_run.paper);
    assert!(modes.permits(Action::AutomatedEntry).is_ok());
    let stopped = beside(move || run.stop());
    assert!(stopped.recv_timeout(QUIET).is_err());
    let entry = modes.permits(Action::AutomatedEntry);
    assert_eq!(entry.unwrap_err().code, ReasonCode::PlatformNotReady);
    drop(held);
    stopped.recv_timeout(LIMIT).unwrap();
    drop(done);
}
