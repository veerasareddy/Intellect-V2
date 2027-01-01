//! The clock of a played day stands while the core still has something to do or waits for a commit
//! (33 §5, ADR-0057): the same stretch gives the same journal, whatever the speed of a commit.
use super::bench::*;
use super::*;
use intellect_core::time::VirtualClock;
use std::sync::Mutex;
use storage::paths::DataDir;

fn now_of(clock: &VirtualClock) -> Now {
    Now {
        ts_ns: clock.ts_ns(),
        mono_ns: clock.mono_ns(),
    }
}

/// The owner cancels between two turns, and the commit of the cancel comes late. The next turn
/// waits for it, so the cancel leaves at the moment of the command, as with a fast commit.
#[test]
fn a_command_between_turns_leaves_at_its_moment_however_slow_its_commit() {
    leaves_at_its_moment(|to_core, _, entry| {
        let cancelled = to_core.cancel(owner_command(1), entry, CancelCause::Owner);
        assert_eq!(cancelled, Ok(Ok(())));
    });
}
/// The same when the core itself cancels while it rests: the kill switch is engaged between two
/// turns (16 §4).
#[test]
fn a_cancel_of_the_kill_switch_between_turns_leaves_at_its_moment_however_slow_its_commit() {
    leaves_at_its_moment(|to_core, modes, _| {
        press(modes, true);
        // A lap that began after the press answers the second question: it has cancelled.
        for _ in 0..2 {
            assert!(to_core.at_stop().recv_timeout(LIMIT).is_ok());
        }
    });
}
/// The same when a plan without the strategy of the entry is activated between two turns
/// (12 §9.5).
#[test]
fn a_cancel_of_an_activation_between_turns_leaves_at_its_moment_however_slow_its_commit() {
    leaves_at_its_moment(|to_core, _, _| {
        assert_eq!(to_core.activate(Arc::new(plan(2, &[]))), Ok(()));
    });
}
/// Between two turns `cancels` makes a cancel of the working entry, whose commit comes late.
fn leaves_at_its_moment(cancels: fn(&ToCore, &ModeController, OrderId)) {
    // Whether the journal's word is held back, and the last word while it is.
    let held = Arc::new(Mutex::new((false, None)));
    let to_core = ToCore::default();
    let tell = {
        let (to_core, held) = (to_core.clone(), Arc::clone(&held));
        move |answer| match &mut *held.lock().unwrap() {
            (true, last) => *last = Some(answer),
            (false, _) => to_core.answered(answer),
        }
    };
    let clock = Setup::clock();
    let venue = venue_of(&clock);
    let is_open = |_: &DataDir, _: &JournalWriter, _: &ToCore| ();
    let on = (Temp::new(), clock.clone(), venue.clone());
    let setup = Setup::on(on, 7, to_core.clone(), (tell, is_open));
    setup.parts.modes.ready();
    let modes = setup.parts.modes.clone();
    let first = now_of(&clock);
    let market = Some(Arc::new(snapshot(&*clock, &MARKET)));
    let offer = offer_of(&*clock, &mut SeededIds::new(9), OWN, CALL);
    let (core, mut turns) = start_played(&to_core, setup.parts, clock.clone()).unwrap();
    turns.turn(first, market).unwrap();
    let decided = to_core.propose(offer).unwrap();
    turns.turn(first, None).unwrap();
    assert_eq!(
        decided.recv_timeout(LIMIT).unwrap().outcome,
        Outcome::Approved
    );
    turns.turn(first, None).unwrap();
    let entry = venue.lock().sent.last().map(|sent| sent.order).unwrap();

    let left_at = Arc::new(Mutex::new(Vec::new()));
    let (at_send, of_core) = (Arc::clone(&left_at), clock.clone());
    let at_send = move || at_send.lock().unwrap().push(of_core.mono_ns());
    venue.lock().at_send = Some(Box::new(at_send));
    held.lock().unwrap().0 = true;
    cancels(&to_core, &modes, entry);
    let later = Now {
        ts_ns: TsNs(first.ts_ns.0 + 1_000_000_000),
        mono_ns: MonoNs(first.mono_ns.0 + 1_000_000_000),
    };
    let turn = thread::spawn(move || turns.turn(later, None));
    // Long enough for a core that may take the turn to have taken it.
    thread::sleep(QUIET);
    assert_eq!(
        clock.mono_ns(),
        first.mono_ns,
        "the clock went on before the commit"
    );
    let mut commit = held.lock().unwrap();
    commit.0 = false;
    if let Some(last) = commit.1.take() {
        to_core.answered(last);
    }
    drop(commit);
    assert_eq!(turn.join().unwrap(), Ok(()));
    assert_eq!(*left_at.lock().unwrap(), [first.mono_ns]);
    assert_eq!(clock.mono_ns(), later.mono_ns);
    to_core.stop();
    core.join().unwrap();
}

/// What waits for the commit of a request is a played day alone. In a normal start the core takes
/// the word of the journal and a proposal after a request as before; in a played day the proposal
/// still waits for its turn.
#[test]
fn a_request_holds_the_turn_of_a_played_day_alone() {
    for is_played in [false, true] {
        let setup = Setup::new();
        let inbox = Arc::clone(&setup.to_core.0);
        let at = now_of(&setup.clock);
        if is_played {
            inbox.is_played();
            setup.to_core.wake();
            inbox.wait(LIMIT);
            inbox.rests();
        }
        let to_core = setup.to_core.clone();
        let order_id = OrderId::draw(&mut SeededIds::new(3), TsNs(1)).unwrap();
        let asks = move || to_core.cancel(owner_command(1), order_id, CancelCause::Owner);
        let asked = thread::spawn(asks);
        inbox.wait(LIMIT);
        drop(inbox.request());
        // A command that the core makes itself at rest changes a normal start no more.
        inbox.owes();
        assert_eq!(asked.join().unwrap(), Err(Stopped));
        setup.to_core.answered(Answer::Durable(3));
        assert_eq!(inbox.answer().is_some(), !is_played);
        let offer = offer_of(&*setup.clock, &mut SeededIds::new(9), OWN, CALL);
        let _decided = setup.to_core.propose(offer).unwrap();
        inbox.wait(LIMIT);
        assert_eq!(inbox.planned(None).is_some(), !is_played);
        if is_played {
            let (begun, has_begun) = channel();
            let turns = Arc::clone(&inbox);
            let turn = thread::spawn(move || begun.send(turns.begins(at, None)));
            assert_eq!(
                has_begun.recv_timeout(QUIET),
                Err(RecvTimeoutError::Timeout)
            );
            inbox.rests();
            assert_eq!(has_begun.recv_timeout(LIMIT), Ok(Ok(())));
            turn.join().unwrap().unwrap();
        }
    }
}
