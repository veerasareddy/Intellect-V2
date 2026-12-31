//! The ModeController on a real journal, without the rest of the engine.

mod blocks;
mod faults;
mod one_place;
mod stopping;
mod table;

use super::blocks::Disk;
use super::*;
use crate::config_authority::InForce;
use intellect_core::enums::FeedQuality;
use intellect_core::event::{Record, Stream};
use intellect_core::id::{EventId, InstallId, SeededIds};
use intellect_core::scope::InstrumentId;
use intellect_core::time::{MonoNs, TsNs, VirtualClock};
use intellect_core::trading_types::ManualRoute;
use serde_json::{Value, from_value, json, to_value};
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::Duration;
use storage::journal::CHECKPOINT_THRESHOLD;
use storage::paths::DataDir;
use storage::sql_for_tests::{self, Held};

/// 2027-03-10, 10:30 in New York.
const NOW: i64 = 1_804_692_600_000_000_000;
const NOW_TEXT: &str = "2027-03-10T10:30:00-05:00";
/// It only turns a test that waits for ever into one that fails.
const LIMIT: Duration = Duration::from_secs(60);
/// How long nothing must happen.
const QUIET: Duration = Duration::from_millis(200);
const LIVE: Environment = Environment::Live;
const PAPER: Environment = Environment::Paper;

/// SPX, SPY and QQQ, each with this feed.
fn feeds(feed: FeedQuality) -> [(InstrumentId, FeedQuality); 3] {
    [InstrumentId::Spx, InstrumentId::Spy, InstrumentId::Qqq].map(|it| (it, feed))
}
/// A fresh folder under the system's temporary folder, removed at the end of the test.
struct Temp(DataDir);

impl Temp {
    fn new(test: &str) -> Self {
        let name = format!("intellect-modes-{}-{test}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        Self(DataDir::open(Some(&dir)).unwrap())
    }

    /// The files as they are at this moment: what a computer has that loses its power now.
    fn killed(&self) -> Self {
        static COPIES: AtomicU64 = AtomicU64::new(0);
        let copy = Self::new(&format!("copy-{}", COPIES.fetch_add(1, Ordering::SeqCst)));
        for name in ["intellect.db", "intellect.db-wal"] {
            fs::copy(self.0.path().join(name), copy.0.path().join(name)).unwrap();
        }
        copy
    }

    fn start(&self) -> Run {
        self.start_with(Box::new(SeededIds::new(7)))
    }

    fn start_with(&self, mut ids: Box<dyn IdSource>) -> Run {
        let journal = JournalWriter::start(&self.0, CHECKPOINT_THRESHOLD).unwrap();
        let journal = Arc::new(journal);
        let clock = Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5)));
        ids.continue_at(1_000 * journal.durable_seq());
        let session = SharedSession::new(clock.clone(), InForce::shipped());
        session.renew();
        let modes = ModeController::start(
            Reader::open(&self.0).unwrap(),
            Arc::clone(&journal),
            clock.clone(),
            ids,
            session.clone(),
            Registry::shipped().unwrap(),
            false,
        );
        let modes = modes.unwrap();
        // Every feed is live and the disk has room, unless a test says otherwise.
        modes.feeds(feeds(FeedQuality::Live));
        modes.disk(Disk::Passes);
        Run {
            modes,
            journal,
            clock,
            session,
        }
    }

    /// Makes the journal wait until the value is dropped.
    fn hold(&self) -> Held {
        sql_for_tests::hold(&self.0).unwrap()
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.path());
    }
}

struct Run {
    modes: ModeController,
    journal: Arc<JournalWriter>,
    clock: Arc<VirtualClock>,
    session: SharedSession,
}

type Done = Result<Accepted, EngineError>;

impl Run {
    /// A clean end, as that of the engine.
    fn stop(self) {
        self.modes.close();
        self.journal.shutdown().unwrap();
    }

    /// Everything handed over so far is durable.
    fn wait(&self) {
        let seqs = self.journal.hand_over(Vec::new()).unwrap();
        self.journal.wait_durable(seqs.end - 1).unwrap();
    }

    fn engage(&self, n: u32) -> Done {
        self.kill_switch(n, json!({"engaged": true}))
    }

    fn release(&self, n: u32) -> Done {
        self.kill_switch(n, json!({"engaged": false, "confirm": true}))
    }

    fn kill_switch(&self, n: u32, body: Value) -> Done {
        self.modes.set_kill_switch(command(n, body))
    }

    fn dry_run(&self, n: u32, environment: Environment, enabled: bool, confirm: bool) -> Done {
        let body = json!({"environment": environment, "enabled": enabled, "confirm": confirm});
        self.modes.set_dry_run(command(n, body))
    }

    /// With the right password.
    fn resume(&self, n: u32) -> Done {
        self.modes.resume(id(n), key(n), Ok(()), self.modes.halts())
    }

    fn mode(&self) -> Value {
        to_value(self.modes.mode()).unwrap()
    }

    fn safety(&self) -> Value {
        to_value(self.modes.safety()).unwrap()
    }

    fn state(&self) -> String {
        self.safety()["state"].as_str().unwrap().to_owned()
    }

    fn is_engaged(&self) -> bool {
        self.modes.mode().kill_switch
    }

    /// The causes of the halt, each with whether it is healthy.
    fn conditions(&self) -> Vec<(String, bool)> {
        let halt = self.modes.safety().halt;
        let conditions = halt.map(|halt| halt.conditions).unwrap_or_default();
        let conditions = conditions.into_iter();
        conditions
            .map(|one| (one.invariant.0.to_string(), one.healthy))
            .collect()
    }

    fn move_clock(&self, seconds: i64) {
        let now = self.clock.ts_ns().0 + seconds * 1_000_000_000;
        self.clock.set(TsNs(now), MonoNs(5));
    }
}

fn id(n: u32) -> CommandId {
    let id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000_u128 + u128::from(n);
    CommandId::from_bytes(id.to_be_bytes()).unwrap()
}

fn key(n: u32) -> IdempotencyKey {
    IdempotencyKey::of(&n.to_be_bytes())
}

fn command<B: serde::de::DeserializeOwned>(n: u32, body: Value) -> CommandEnvelope<B> {
    CommandEnvelope {
        command_id: id(n),
        idempotency_key: key(n),
        body: from_value(body).unwrap(),
    }
}

/// The refusal as a page gets it, without its text.
#[track_caller]
fn refused(done: Done) -> Value {
    let Err(EngineError::Refused(refusal)) = done else {
        panic!("not refused: {done:?}");
    };
    let mut refusal = to_value(refusal).unwrap();
    let message = refusal["message"].take();
    assert!(!message.as_str().unwrap().contains('—'), "{message}");
    refusal.as_object_mut().unwrap().remove("message");
    refusal
}

#[track_caller]
fn accepted(done: Done, n: u32) {
    assert_eq!(done.unwrap().command_id, id(n));
}

fn halted_by(cause: &str) -> Value {
    json!({"reason_code": "HALTED_RESUME_REQUIRED", "evidence": {"halt_reason": cause}})
}

fn unhealthy(causes: &[&str]) -> Value {
    json!({"reason_code": "HALT_CONDITION_UNHEALTHY", "evidence": {"conditions": causes}})
}

/// Nobody reads or changes the modes until the value is dropped.
pub(crate) fn hold_the_modes(modes: &ModeController) -> impl Sized + '_ {
    modes.lock()
}

/// The controller reads another journal from now on.
pub(crate) fn read_from(modes: &ModeController, reader: Reader) {
    *modes.0.reader.lock().unwrap() = Some(reader);
}

/// The number that the next record gets, `None` once the journal takes none.
pub(crate) fn next_seq(modes: &ModeController) -> Option<u64> {
    let state = modes.lock();
    let seqs = state.journal.as_ref()?.hand_over(Vec::new());
    seqs.ok().map(|seqs| seqs.start)
}

/// Runs it on a thread of its own and gives what it returns.
fn beside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (to, from) = channel();
    thread::spawn(move || to.send(work()));
    from
}

#[track_caller]
fn wait_until(is_so: impl Fn() -> bool) {
    for _ in 0..6_000 {
        if is_so() {
            return;
        }
        thread::sleep(Duration::from_millis(1));
    }
    panic!("it did not come about");
}

fn clone_of(run: &Run) -> Run {
    Run {
        modes: run.modes.clone(),
        journal: Arc::clone(&run.journal),
        clock: Arc::clone(&run.clock),
        session: run.session.clone(),
    }
}

#[test]
fn t_api_009_a_new_install_has_the_modes_that_ship() {
    let temp = Temp::new("t-api-009");
    let run = temp.start();
    let expected = json!({
        "environment": "paper",
        "dry_run": {"paper": false, "live": true},
        "manual_route": {"paper": "ACCOUNT", "live": "SIM"},
        "kill_switch": false,
        "automated_book": "PAPER",
    });
    assert_eq!(run.mode(), expected);
    // Nothing was said about a mode, so there is no record of one.
    assert_eq!(run.journal.durable_seq(), 0);
}

#[test]
fn t_fsm_098_the_kill_switch_is_engaged_and_a_restart_keeps_it() {
    let temp = Temp::new("t-fsm-098");
    let run = temp.start();
    run.modes.ready();
    assert_eq!(run.modes.platform_mode(), PlatformMode::Ready);
    accepted(run.engage(1), 1);
    assert!(run.is_engaged());
    assert_eq!(run.modes.platform_mode(), PlatformMode::ExitOnly);
    assert_eq!(run.journal.durable_seq(), 1);
    // Again is another command, and it is recorded too.
    accepted(run.engage(2), 2);
    assert_eq!(run.journal.durable_seq(), 2);
    run.stop();

    let run = temp.start();
    assert!(run.is_engaged());
    assert_eq!(run.modes.platform_mode(), PlatformMode::Reconciling);
    run.modes.ready();
    assert_eq!(run.modes.platform_mode(), PlatformMode::ExitOnly);
}

#[test]
fn t_fsm_099_only_a_confirmed_release_leads_back_to_ready() {
    let temp = Temp::new("t-fsm-099");
    let run = temp.start();
    run.modes.ready();
    accepted(run.engage(1), 1);
    let asks = |environment: &str, auto: &str| {
        json!({"reason_code": "CONFIRMATION_REQUIRED", "evidence": {
            "action": "Releasing the kill switch",
            "environment": environment,
            "auto_orders": auto,
            "active_strategies": 0,
        }})
    };
    let found = refused(run.kill_switch(2, json!({"engaged": false})));
    assert_eq!(found, asks("PAPER", "AUTO: PAPER ORDERS"));
    let found = refused(run.kill_switch(3, json!({"engaged": false, "confirm": false})));
    assert_eq!(found, asks("PAPER", "AUTO: PAPER ORDERS"));
    assert!(run.is_engaged());
    assert_eq!(run.journal.durable_seq(), 1);

    accepted(run.dry_run(4, PAPER, true, false), 4);
    let found = refused(run.kill_switch(5, json!({"engaged": false})));
    assert_eq!(found, asks("PAPER", "AUTO: DRY RUN"));

    accepted(run.release(6), 6);
    assert!(!run.is_engaged());
    assert_eq!(run.modes.platform_mode(), PlatformMode::Ready);
    assert_eq!(run.state(), "NORMAL");
    run.stop();
    assert!(!temp.start().is_engaged());
}

#[test]
fn t_api_012_the_release_says_how_many_strategies_start_again() {
    let temp = Temp::new("t-api-012");
    temp.start().stop();
    let row = |id: &str, state: &str| {
        format!(
            "INSERT INTO definitions VALUES \
             ('{id}', 'STRATEGY', 'USER', 'n', '{state}', NULL, 1, NULL, 1, 1, 1, NULL);"
        )
    };
    let rows = [row("a", "ACTIVE"), row("b", "PAUSED"), row("c", "ACTIVE")].concat();
    let modes = "INSERT INTO mode_state VALUES (1, 'live', 1, 0, 'SIM', 'SIM', 1, NULL)";
    temp.hold().write(&format!("{rows}{modes}")).unwrap();
    let run = temp.start();
    let found = refused(run.kill_switch(1, json!({"engaged": false})));
    let mut evidence = json!({
        "action": "Releasing the kill switch",
        "environment": "LIVE",
        "auto_orders": "AUTO: DRY RUN",
        "active_strategies": 2,
    });
    assert_eq!(found["evidence"], evidence);
    // Off is said as what it would be.
    let found = refused(run.dry_run(2, LIVE, false, false));
    evidence["action"] = json!("Turning live Dry Run off");
    evidence["auto_orders"] = json!("AUTO: REAL ORDERS");
    assert_eq!(found["evidence"], evidence);
}

/// The answer waits for the record, and the state does not.
#[test]
fn t_api_012_the_kill_switch_acts_at_once_while_the_journal_is_slow() {
    let temp = Temp::new("slow");
    let run = temp.start();
    run.modes.ready();
    let messages = run.modes.subscribe(&Topic::Mode).unwrap().messages;
    messages.recv_timeout(LIMIT).unwrap();

    let held = temp.hold();
    let other = clone_of(&run);
    let answer = beside(move || other.engage(1));
    // Everybody who asks gets it, and those who listen are told.
    let told: Value = serde_json::from_str(&messages.recv_timeout(LIMIT).unwrap()).unwrap();
    assert_eq!(told["data"]["kill_switch"], json!(true));
    assert!(run.is_engaged());
    let entry = run.modes.permits(Action::AutomatedEntry).unwrap_err();
    assert_eq!(entry.code, ReasonCode::KillSwitch);
    assert!(
        answer.recv_timeout(QUIET).is_err(),
        "said before it is durable"
    );
    // What a stop at this moment leaves is the state from before the command, which has no answer.
    assert!(!temp.killed().start().is_engaged());

    drop(held);
    accepted(answer.recv_timeout(LIMIT).unwrap(), 1);
    assert!(temp.killed().start().is_engaged());
}

/// The other direction: nothing is free before the record is there.
#[test]
fn t_api_012_a_release_counts_only_once_it_is_durable() {
    let temp = Temp::new("slow-release");
    let run = temp.start();
    run.modes.ready();
    accepted(run.engage(1), 1);

    let held = temp.hold();
    let other = clone_of(&run);
    let answer = beside(move || other.release(2));
    wait_until(|| run.modes.lock().answers.contains_key(&key(2)));
    assert!(answer.recv_timeout(QUIET).is_err());
    assert!(run.is_engaged());
    assert!(run.modes.permits(Action::ManualEntry).is_err());
    assert!(temp.killed().start().is_engaged());
    // Engaged while the release waits: that is the newer word, and it holds.
    let other = clone_of(&run);
    let again = beside(move || other.engage(3));
    wait_until(|| run.modes.lock().answers.contains_key(&key(3)));

    drop(held);
    accepted(answer.recv_timeout(LIMIT).unwrap(), 2);
    accepted(again.recv_timeout(LIMIT).unwrap(), 3);
    assert!(run.is_engaged());
    assert!(temp.killed().start().is_engaged());
}

/// Two senders of one command: both get the one answer, when it is true.
#[test]
fn t_api_012_a_command_that_comes_twice_is_done_once() {
    let temp = Temp::new("twice");
    let run = temp.start();
    let held = temp.hold();
    let answers = [1, 2].map(|_| {
        let other = clone_of(&run);
        beside(move || other.engage(1))
    });
    for answer in &answers {
        assert!(answer.recv_timeout(QUIET).is_err());
    }
    drop(held);
    for answer in answers {
        accepted(answer.recv_timeout(LIMIT).unwrap(), 1);
    }
    assert_eq!(run.journal.durable_seq(), 1);

    accepted(run.release(2), 2);
    // The key of the first one engages nothing again, whatever comes with it.
    let again = CommandEnvelope {
        command_id: id(9),
        idempotency_key: key(1),
        body: from_value(json!({"engaged": true})).unwrap(),
    };
    accepted(run.modes.set_kill_switch(again), 1);
    assert!(!run.is_engaged());
    // A refusal is an answer too.
    let asks = refused(run.kill_switch(3, json!({"engaged": false})));
    assert_eq!(refused(run.release(3)), asks);
    run.stop();

    let run = temp.start();
    accepted(run.engage(1), 1);
    assert!(!run.is_engaged());
    assert_eq!(run.journal.durable_seq(), 2);
}

/// Known limit until M1-49 writes `emergency.log`: with a failed journal the switch and the halt
/// hold in this run, the answer is "accepted", and a restart finds neither.
#[test]
fn t_api_012_with_a_failed_journal_the_kill_switch_holds_until_a_restart_and_no_longer() {
    let temp = Temp::new("failed");
    let run = temp.start();
    run.modes.ready();
    let held = temp.hold();
    // The commit gives up after five seconds.
    accepted(run.engage(1), 1);
    drop(held);
    assert!(run.is_engaged());
    assert_eq!(run.state(), "HALTED");
    assert_eq!(
        run.conditions(),
        [("journal_append_failures".into(), false)]
    );
    // It still acts, and nothing is released.
    accepted(run.engage(2), 2);
    let halted = halted_by("journal_append_failures");
    assert_eq!(refused(run.release(3)), halted);
    let wrong = unhealthy(&["journal_append_failures"]);
    assert_eq!(refused(run.resume(4)), wrong);
    // Nobody can call a writer healthy that has ended.
    run.modes.healthy(HaltCause::JournalAppendFailures);
    assert_eq!(refused(run.resume(5)), wrong);

    let after = temp.killed().start();
    assert!(!after.is_engaged());
    assert_eq!(after.conditions(), []);
}

#[test]
fn t_api_012_a_release_that_the_journal_loses_is_refused_and_changes_nothing() {
    let temp = Temp::new("lost-release");
    let run = temp.start();
    run.modes.ready();
    accepted(run.engage(1), 1);
    let held = temp.hold();
    let halted = halted_by("journal_append_failures");
    assert_eq!(refused(run.release(2)), halted);
    drop(held);
    assert!(run.is_engaged());
    assert_eq!(run.state(), "HALTED");
    assert!(temp.killed().start().is_engaged());
}

/// A journal without room takes nothing. The safe direction waits for room, and the other one is
/// refused as if it was never asked.
#[test]
fn t_api_012_without_room_in_the_journal_it_engages_and_does_not_release() {
    let temp = Temp::new("no-room");
    let run = temp.start();
    run.modes.ready();
    accepted(run.engage(1), 1);
    let held = temp.hold();
    fill(&run);
    let busy = |operation: &str| json!({"reason_code": "JOURNAL_BUSY", "evidence": {"operation": operation}});
    assert_eq!(refused(run.release(2)), busy("mode.set_kill_switch"));
    run.modes.halt(HaltCause::LedgerUnbalancedEntries);
    run.modes.healthy(HaltCause::LedgerUnbalancedEntries);
    assert_eq!(run.state(), "HALTED");
    assert_eq!(refused(run.resume(3)), busy("safety.resume"));
    let other = clone_of(&run);
    let answer = beside(move || other.engage(4));
    wait_until(|| run.modes.lock().answers.contains_key(&key(4)));
    drop(held);
    accepted(answer.recv_timeout(LIMIT).unwrap(), 4);

    // Each of them has its record, and the two refused ones have none.
    let after = temp.killed().start();
    assert!(after.is_engaged());
    let ledger = [("ledger_unbalanced_entries".to_owned(), true)];
    assert_eq!(after.conditions(), ledger);
    // The room is there again.
    accepted(run.resume(5), 5);
    accepted(run.release(6), 6);
    assert_eq!(run.state(), "NORMAL");
}

/// Hands records over until one is refused.
fn fill(run: &Run) {
    let mut ids = SeededIds::new(9);
    let record = |ids: &mut SeededIds| intellect_core::event::Record {
        event_id: intellect_core::id::EventId::draw(ids, TsNs(NOW)).unwrap(),
        stream: intellect_core::event::Stream::System,
        ts_ns: TsNs(NOW),
        mono_ns: MonoNs(5),
        causation_id: None,
        correlation_id: None,
        idempotency_key: key(1_000_000),
        event: Event::ModeChanged(ModeChanged::PlannedStop {
            positions: Vec::new(),
            orders: Vec::new(),
        }),
    };
    while run.journal.append(record(&mut ids)).is_ok() {}
}

/// What still waits for room when the engine ends is written before it ends.
#[test]
fn t_fsm_096_a_halt_that_waits_for_room_is_not_lost_at_the_end() {
    let temp = Temp::new("close");
    let run = temp.start();
    let held = temp.hold();
    fill(&run);
    run.modes.halt(HaltCause::EngineHeartbeatAge);
    let stopped = beside(move || run.stop());
    assert!(stopped.recv_timeout(QUIET).is_err());
    drop(held);
    stopped.recv_timeout(LIMIT).unwrap();
    let after = temp.start();
    assert_eq!(after.conditions(), [("engine_heartbeat_age".into(), true)]);
}

#[test]
fn t_fsm_096_a_halt_holds_at_once_and_after_a_restart_with_every_cause_in_order() {
    let temp = Temp::new("t-fsm-096");
    let run = temp.start();
    for is_ready in [false, true] {
        if is_ready {
            run.modes.ready();
        }
        assert_ne!(run.modes.platform_mode(), PlatformMode::Halted);
    }
    run.modes.halt(HaltCause::LedgerUnbalancedEntries);
    assert_eq!(run.modes.platform_mode(), PlatformMode::Halted);
    run.move_clock(60);
    // The same cause again, and another one, which came later.
    run.modes.halt(HaltCause::LedgerUnbalancedEntries);
    run.modes.halt(HaltCause::DatabaseIntegrity);
    run.wait();
    assert_eq!(run.journal.durable_seq(), 2);
    let halt = |healthy: bool| {
        json!({
            "cause": "ledger_unbalanced_entries",
            "since_ts_ns": NOW,
            "since": NOW_TEXT,
            "conditions": [
                {"invariant": "ledger_unbalanced_entries", "healthy": healthy},
                {"invariant": "database_integrity", "healthy": healthy},
            ],
        })
    };
    assert_eq!(
        run.safety(),
        json!({"state": "HALTED", "blocks": [], "halt": halt(false)})
    );
    run.stop();

    // Whoever checks a cause says anew when it is wrong.
    let run = temp.start();
    assert_eq!(run.safety()["halt"], halt(true));
    assert_eq!(run.state(), "HALTED");
}

#[test]
fn t_fsm_097_the_owners_resume_ends_a_halt_whose_causes_are_gone() {
    let temp = Temp::new("t-fsm-097");
    let run = temp.start();
    // Halted before the start has finished: it leads back to where the start was.
    run.modes.halt(HaltCause::LedgerUnbalancedEntries);
    run.modes.healthy(HaltCause::LedgerUnbalancedEntries);
    accepted(run.resume(1), 1);
    assert_eq!(run.modes.platform_mode(), PlatformMode::Reconciling);
    run.modes.ready();
    for (n, switch, mode) in [
        (10, false, PlatformMode::Ready),
        (20, true, PlatformMode::ExitOnly),
    ] {
        if switch {
            accepted(run.engage(n), n);
        }
        run.modes.halt(HaltCause::EngineHeartbeatAge);
        run.modes.halt(HaltCause::LedgerUnbalancedEntries);
        run.modes.healthy(HaltCause::EngineHeartbeatAge);
        run.modes.healthy(HaltCause::LedgerUnbalancedEntries);
        accepted(run.resume(n + 1), n + 1);
        assert_eq!(run.modes.platform_mode(), mode);
        assert_eq!(run.safety()["halt"], Value::Null);
    }
    run.stop();
    let run = temp.start();
    assert_eq!(run.conditions(), []);
    // There is nothing to resume from.
    let nothing =
        json!({"reason_code": "UNKNOWN_ID", "evidence": {"kind": "halt", "id": "HALTED"}});
    assert_eq!(refused(run.resume(30)), nothing);
}

/// Nothing but the password that was found right lets a Resume through.
#[test]
fn t_fsm_097_a_resume_without_the_right_password_changes_nothing() {
    let temp = Temp::new("no-password");
    let run = temp.start();
    run.modes.halt(HaltCause::LedgerUnbalancedEntries);
    assert!(!run.modes.asks_password(key(1)).unwrap());
    run.modes.healthy(HaltCause::LedgerUnbalancedEntries);
    assert!(run.modes.asks_password(key(1)).unwrap());
    let evidence = [("operation", text("safety.resume"))];
    let missing = Reason::new(ReasonCode::ReauthRequired, evidence);
    let found = refused(run.modes.resume(id(1), key(1), Err(missing), 1));
    assert_eq!(found["reason_code"], "REAUTH_REQUIRED");
    assert_eq!(run.state(), "HALTED");
    // This key has its answer.
    assert!(!run.modes.asks_password(key(1)).unwrap());
    assert_eq!(refused(run.resume(1)), found);
    accepted(run.resume(2), 2);
    assert!(!run.modes.asks_password(key(2)).unwrap());
    run.stop();
    let run = temp.start();
    run.modes.halt(HaltCause::LedgerUnbalancedEntries);
    run.modes.healthy(HaltCause::LedgerUnbalancedEntries);
    // Also that of an earlier run.
    assert!(!run.modes.asks_password(key(2)).unwrap());
    accepted(run.resume(2), 2);
    assert_eq!(run.state(), "HALTED");
}

#[test]
fn t_fsm_228_a_resume_is_refused_while_a_cause_is_there_and_names_it() {
    let temp = Temp::new("t-fsm-228");
    let run = temp.start();
    run.modes.halt(HaltCause::EngineHeartbeatAge);
    run.modes.halt(HaltCause::DatabaseIntegrity);
    let both = unhealthy(&["engine_heartbeat_age", "database_integrity"]);
    assert_eq!(refused(run.resume(1)), both);
    run.modes.healthy(HaltCause::EngineHeartbeatAge);
    let one = unhealthy(&["database_integrity"]);
    assert_eq!(refused(run.resume(2)), one);
    assert_eq!(run.state(), "HALTED");
    run.modes.healthy(HaltCause::DatabaseIntegrity);
    // The key keeps its refusal, and the next one does it.
    assert_eq!(refused(run.resume(2)), one);
    accepted(run.resume(3), 3);
}

#[test]
fn t_fsm_229_the_halt_outlives_its_cause() {
    let temp = Temp::new("t-fsm-229");
    let run = temp.start();
    run.modes.ready();
    run.modes.halt(HaltCause::DatabaseIntegrity);
    run.modes.healthy(HaltCause::DatabaseIntegrity);
    let halted = [("database_integrity".to_owned(), true)];
    assert_eq!(
        (run.state().as_str(), run.conditions()),
        ("HALTED", halted.into())
    );
    // The cause comes back: it is wrong again, and is named once.
    run.modes.halt(HaltCause::DatabaseIntegrity);
    assert_eq!(run.conditions(), [("database_integrity".into(), false)]);
    assert_eq!(refused(run.release(1)), halted_by("database_integrity"));
}

/// The check of the password can take as long as the secret store does.
#[test]
fn t_fsm_229_a_halt_during_the_check_of_the_password_is_not_ended_by_that_resume() {
    let temp = Temp::new("password-waits");
    let run = temp.start();
    run.modes.halt(HaltCause::EngineHeartbeatAge);
    run.modes.healthy(HaltCause::EngineHeartbeatAge);
    let seen = run.modes.halts();
    run.modes.halt(HaltCause::LedgerUnbalancedEntries);
    run.modes.healthy(HaltCause::LedgerUnbalancedEntries);
    let done = run.modes.resume(id(1), key(1), Ok(()), seen);
    assert_eq!(refused(done), halted_by("ledger_unbalanced_entries"));
    assert_eq!(run.state(), "HALTED");
    assert_eq!(run.conditions().len(), 2);
    // Also when it is the same cause once more.
    let seen = run.modes.halts();
    run.modes.halt(HaltCause::LedgerUnbalancedEntries);
    run.modes.healthy(HaltCause::LedgerUnbalancedEntries);
    let done = run.modes.resume(id(2), key(2), Ok(()), seen);
    assert_eq!(refused(done), halted_by("ledger_unbalanced_entries"));
    // The kill switch is no halt, and a Resume leaves it as it is.
    let seen = run.modes.halts();
    accepted(run.engage(3), 3);
    accepted(run.modes.resume(id(4), key(4), Ok(()), seen), 4);
    assert_eq!(run.mode()["kill_switch"], true);
}

/// A halt that comes while a Resume is on its way is a new one.
#[test]
fn t_fsm_229_a_halt_after_the_resume_was_asked_is_not_ended_by_it() {
    let temp = Temp::new("crossing");
    let run = temp.start();
    run.modes.halt(HaltCause::EngineHeartbeatAge);
    run.modes.healthy(HaltCause::EngineHeartbeatAge);
    run.wait();
    let held = temp.hold();
    let other = clone_of(&run);
    let answer = beside(move || other.resume(1));
    wait_until(|| run.modes.lock().answers.contains_key(&key(1)));
    assert_eq!(run.state(), "HALTED");
    run.modes.halt(HaltCause::LedgerUnbalancedEntries);
    drop(held);
    accepted(answer.recv_timeout(LIMIT).unwrap(), 1);
    run.wait();
    let ledger = |healthy| [("ledger_unbalanced_entries".to_owned(), healthy)];
    assert_eq!(run.conditions(), ledger(false));
    assert_eq!(temp.killed().start().conditions(), ledger(true));
}

#[test]
fn a_table_that_cannot_be_read_halts_and_does_not_hold_the_kill_switch_up() {
    let temp = Temp::new("not-read");
    let run = temp.start();
    run.modes.ready();
    temp.hold().write("DROP TABLE definitions").unwrap();
    let database = halted_by("database_integrity");
    assert_eq!(
        refused(run.kill_switch(1, json!({"engaged": false}))),
        database
    );
    assert_eq!(run.state(), "HALTED");
    accepted(run.engage(2), 2);
    // Now not even the keys of the journal can be read.
    let other = Temp::new("not-read-other");
    drop(JournalWriter::start(&other.0, CHECKPOINT_THRESHOLD).unwrap());
    let reader = Reader::open(&other.0).unwrap();
    fs::write(other.0.intellect_db(), "").unwrap();
    *run.modes.0.reader.lock().unwrap() = Some(reader);
    accepted(run.engage(3), 3);
    assert_eq!(refused(run.release(4)), database);
    let damaged = unhealthy(&["database_integrity"]);
    assert_eq!(refused(run.resume(5)), damaged);
}

#[test]
fn a_controller_that_was_closed_answers_no_command() {
    let temp = Temp::new("closed");
    let run = temp.start();
    let journal = Arc::downgrade(&run.journal);
    let modes = run.modes.clone();
    run.stop();
    // Nothing of it holds the data directory.
    assert!(journal.upgrade().is_none());
    let body = json!({"engaged": true});
    let done = modes.set_kill_switch(command(1, body));
    assert!(matches!(done, Err(EngineError::Stopped)), "{done:?}");
    modes.halt(HaltCause::EngineHeartbeatAge);
    assert_eq!(modes.platform_mode(), PlatformMode::Halted);
    temp.start().stop();
}

#[test]
fn t_api_121_every_block_is_named_with_its_scope_and_its_words() {
    let temp = Temp::new("t-api-121");
    let run = temp.start();
    let block = |code: ReasonCode| json!({"scope": "PLATFORM", "reason_code": code.to_string(), "message": code.entry().text});
    let kill_switch = block(ReasonCode::KillSwitch);
    let not_ready = block(ReasonCode::PlatformNotReady);
    let safety =
        |state: &str, blocks: &[&Value]| json!({"state": state, "blocks": blocks, "halt": null});
    assert_eq!(run.safety(), safety("DEGRADED", &[&not_ready]));
    accepted(run.engage(1), 1);
    assert_eq!(
        run.safety(),
        safety("DEGRADED", &[&kill_switch, &not_ready])
    );
    run.modes.ready();
    assert_eq!(run.safety(), safety("DEGRADED", &[&kill_switch]));
    accepted(run.release(2), 2);
    assert_eq!(run.safety(), safety("NORMAL", &[]));
    // A halt hides no block.
    accepted(run.engage(3), 3);
    run.modes.halt(HaltCause::EngineHeartbeatAge);
    let halted = run.safety();
    assert_eq!(halted["state"], "HALTED");
    assert_eq!(halted["blocks"], json!([kill_switch]));
    let evidence = |action| run.modes.permits(action).unwrap_err();
    assert!(evidence(Action::ManualEntry).fits_schema());
}

/// Each reason that this module gives has the evidence of its entry.
#[test]
fn t_a_018_every_reason_of_the_modes_fits_its_schema() {
    let temp = Temp::new("t-a-018");
    let run = temp.start();
    let reasons = |run: &Run| {
        let state = run.modes.settled();
        let mut found = state.blocks();
        found.push(state.halted());
        found.extend(permits::resume(&state).err());
        found
    };
    let mut found = reasons(&run);
    accepted(run.engage(1), 1);
    run.modes.halt(HaltCause::EngineHeartbeatAge);
    found.extend(reasons(&run));
    found.push(confirmation("a", LIVE, "b", Some(1)));
    let mut state = run.modes.lock();
    let ticket = state.add(None, Vec::new(), &*run.clock);
    found.push(state.keep_handed_over(ticket, "a").unwrap_err());
    let codes: Vec<_> = found.iter().map(|reason| reason.code).collect();
    for code in [
        ReasonCode::KillSwitch,
        ReasonCode::PlatformNotReady,
        ReasonCode::HaltedResumeRequired,
        ReasonCode::HaltConditionUnhealthy,
        ReasonCode::UnknownId,
        ReasonCode::ConfirmationRequired,
        ReasonCode::JournalBusy,
    ] {
        assert!(codes.contains(&code), "{code}");
    }
    for reason in found {
        assert!(reason.fits_schema(), "{reason:?}");
    }
}

fn message(messages: &Receiver<String>) -> Value {
    serde_json::from_str(&messages.recv_timeout(LIMIT).unwrap()).unwrap()
}

#[test]
fn t_api_144_145_each_topic_tells_its_own_changes_once() {
    let temp = Temp::new("t-api-144");
    let run = temp.start();
    let mode = run.modes.subscribe(&Topic::Mode).unwrap();
    let safety = run.modes.subscribe(&Topic::Safety).unwrap();
    assert_ne!(mode.id, safety.id);
    let first = message(&mode.messages);
    assert_eq!(
        (&first["topic"], &first["kind"]),
        (&json!("mode"), &json!("snapshot"))
    );
    assert_eq!(first["data"], run.mode());
    let first = message(&safety.messages);
    assert_eq!(
        (&first["topic"], &first["kind"]),
        (&json!("safety"), &json!("snapshot"))
    );
    assert_eq!(first["data"], run.safety());
    // The feeds that the start of this test sets are a change of its own.
    let seq = first["seq"].as_u64().unwrap();

    accepted(run.dry_run(1, PAPER, true, false), 1);
    let told = message(&mode.messages);
    assert_eq!((&told["kind"], &told["seq"]), (&json!("delta"), &json!(1)));
    assert_eq!(told["data"], run.mode());
    // It is no change of the safety state, and the same again is none at all.
    accepted(run.dry_run(2, PAPER, true, false), 2);
    run.modes.halt(HaltCause::EngineHeartbeatAge);
    let told = message(&safety.messages);
    let next = json!(seq + 1);
    assert_eq!((&told["kind"], &told["seq"]), (&json!("delta"), &next));
    assert_eq!(told["data"], run.safety());
    run.modes.healthy(HaltCause::EngineHeartbeatAge);
    assert_eq!(message(&safety.messages)["data"], run.safety());
    assert!(mode.messages.try_recv().is_err());
    assert!(safety.messages.try_recv().is_err());

    // A new snapshot goes to the one that asks.
    assert!(run.modes.resync(0).unwrap());
    let again = message(&mode.messages);
    assert_eq!(
        (&again["kind"], &again["seq"]),
        (&json!("snapshot"), &json!(1))
    );
    assert!(safety.messages.try_recv().is_err());
    run.modes.unsubscribe(0);
    assert!(!run.modes.resync(0).unwrap());
    assert!(run.modes.resync(1).unwrap());
    assert_eq!(message(&safety.messages)["kind"], json!("snapshot"));
}

#[test]
fn t_api_144_145_a_locked_app_is_told_nothing() {
    let temp = Temp::new("locked");
    let run = temp.start();
    let mut n = 1;
    for topic in [Topic::Mode, Topic::Safety] {
        for ends_by_itself in [true, false] {
            run.session.renew();
            let messages = run.modes.subscribe(&topic).unwrap().messages;
            messages.recv_timeout(LIMIT).unwrap();
            if ends_by_itself {
                // The hours of the session are over, and nobody has noticed.
                run.move_clock(100 * 3_600);
            } else {
                run.session.end();
                // The next owner's session is another one.
                run.session.renew();
            }
            // Each of the two topics has something to tell.
            accepted(run.engage(n), n);
            let end = messages.recv_timeout(LIMIT);
            assert_eq!(end, Err(RecvTimeoutError::Disconnected));
            accepted(run.release(n + 1), n + 1);
            n += 2;
        }
        run.session.end();
        let Err(EngineError::Refused(refused)) = run.modes.subscribe(&topic) else {
            panic!("a locked app has no subscription");
        };
        assert_eq!(json!(refused)["reason_code"], "NOT_LOGGED_IN");
        assert_eq!(
            run.modes.resync(0).unwrap_err().code,
            ReasonCode::NotLoggedIn
        );
    }
}

/// Whoever follows a topic waits for its end, and asks for a new one then.
#[test]
fn the_end_of_the_engine_ends_the_subscriptions_and_gives_no_new_one() {
    let temp = Temp::new("topics-end");
    let run = temp.start();
    run.session.renew();
    let topics = [Topic::Mode, Topic::Safety, Topic::System];
    let open = topics.clone().map(|topic| run.modes.subscribe(&topic));
    run.modes.close();
    for one in open {
        let messages = one.unwrap().messages;
        messages.recv_timeout(LIMIT).unwrap();
        let end = messages.recv_timeout(LIMIT);
        assert_eq!(end, Err(RecvTimeoutError::Disconnected));
    }
    for topic in topics {
        let again = run.modes.subscribe(&topic);
        assert!(matches!(again, Err(EngineError::Stopped)));
    }
}

/// What the random run expects, written without the code of the controller.
#[derive(Clone, Debug, Default, PartialEq)]
struct Model {
    engaged: bool,
    paper_dry_run: bool,
    halts: Vec<HaltCause>,
    wrong: Vec<HaltCause>,
    ready: bool,
}

impl Model {
    fn state(&self) -> &str {
        match (self.halts.is_empty(), self.ready && !self.engaged) {
            (false, _) => "HALTED",
            (true, true) => "NORMAL",
            (true, false) => "DEGRADED",
        }
    }

    #[track_caller]
    fn is_that_of(&self, run: &Run, step: &str) {
        assert_eq!(run.state(), self.state(), "{step}");
        assert_eq!(run.is_engaged(), self.engaged, "{step}");
        assert_eq!(run.mode()["dry_run"]["paper"], self.paper_dry_run, "{step}");
        assert_eq!(run.mode()["dry_run"]["live"], true, "{step}");
        let mut named: Vec<HaltCause> = Vec::new();
        for cause in &self.halts {
            if !named.contains(cause) {
                named.push(*cause);
            }
        }
        let named = named.iter();
        let named = named.map(|cause| (cause.to_string(), !self.wrong.contains(cause)));
        assert_eq!(run.conditions(), named.collect::<Vec<_>>(), "{step}");
        let entry = run.modes.permits(Action::AutomatedEntry).is_ok();
        assert_eq!(entry, self.state() == "NORMAL", "{step}");
    }
}

fn finish_setup(run: &Run, n: u32, show_again: bool) -> Done {
    let body = json!({"show_again": show_again});
    run.modes.finish_setup(command(n, body))
}

/// The modes of paper: whether Dry Run is on, and the manual route.
fn paper(run: &Run) -> (bool, ManualRoute) {
    let mode = run.modes.mode();
    (mode.dry_run.paper, mode.manual_route.paper.0)
}

const SIMULATED: (bool, ManualRoute) = (true, ManualRoute::Sim);

/// A run of a new install, whose only record is that of its owner.
fn first_run(temp: &Temp) -> Run {
    let run = temp.start();
    let install_id = InstallId::from_bytes(*id(99).as_bytes()).unwrap();
    let created = OwnerProfileChanged::Created { install_id };
    let record = Record {
        event_id: EventId::from_bytes(*id(99).as_bytes()).unwrap(),
        stream: Stream::System,
        ts_ns: TsNs(NOW),
        mono_ns: MonoNs(5),
        causation_id: None,
        correlation_id: None,
        idempotency_key: key(99),
        event: Event::OwnerProfileChanged(created),
    };
    run.journal.append(record).unwrap();
    run
}

/// What the record of this command says about the list.
fn is_shown_again(temp: &Temp, n: u32) -> bool {
    let record = Reader::open(&temp.0).unwrap().record_by_key(&key(n));
    match record.unwrap().unwrap().1.event {
        Event::OwnerProfileChanged(OwnerProfileChanged::SetupLeft { show_again }) => show_again,
        other => panic!("{other:?}"),
    }
}

#[test]
fn t_rel_005_the_first_run_ends_on_the_simulator_and_nothing_turns_it_back() {
    let temp = Temp::new("first-run");
    let run = first_run(&temp);
    assert_eq!(paper(&run), (false, ManualRoute::Account));
    accepted(finish_setup(&run, 1, true), 1);
    let check = |run: &Run| {
        assert_eq!(paper(run), SIMULATED);
        assert_eq!(run.modes.mode().environment.0, PAPER);
        assert!(run.modes.mode().dry_run.live);
    };
    check(&run);
    for (n, confirm) in [(2, false), (3, true)] {
        let evidence = json!({"venue": "The paper account", "state": "not linked"});
        let expected = json!({"reason_code": "VENUE_NOT_READY", "evidence": evidence});
        assert_eq!(refused(run.dry_run(n, PAPER, false, confirm)), expected);
    }
    // A broker that was never linked blocks nothing.
    run.modes.ready();
    assert_eq!(
        run.safety(),
        json!({"state": "NORMAL", "blocks": [], "halt": null})
    );
    assert!(run.modes.permits(Action::ManualEntry).is_ok());
    // The list is left again, also after a restart. It is the first time that counts.
    // The owner, then the end of the list and the simulator, and from then on the list alone.
    assert_eq!(run.journal.durable_seq(), 3);
    accepted(finish_setup(&run, 4, false), 4);
    accepted(finish_setup(&run, 1, false), 1);
    assert_eq!(run.journal.durable_seq(), 4);
    run.stop();
    let run = temp.start();
    check(&run);
    accepted(finish_setup(&run, 5, true), 5);
    accepted(finish_setup(&run, 1, false), 1);
    assert_eq!(run.journal.durable_seq(), 5);
    let shown = [1, 4, 5].map(|n| is_shown_again(&temp, n));
    assert_eq!(shown, [true, false, true]);
}

#[test]
fn t_api_178_the_simulator_holds_before_the_record() {
    let temp = Temp::new("first-run-slow");
    let run = first_run(&temp);
    let held = temp.hold();
    let modes = run.modes.clone();
    let done = beside(move || {
        let body = json!({"show_again": false});
        modes.finish_setup(command(1, body))
    });
    wait_until(|| paper(&run) == SIMULATED);
    assert!(done.recv_timeout(QUIET).is_err());
    // Neither of the two is there without the other, so the next start is a first run again.
    let after = |files: &Temp| {
        let ended = Reader::open(&files.0).unwrap().first_run_ended().unwrap();
        (ended, paper(&files.start()))
    };
    assert_eq!(
        after(&temp.killed()),
        (false, (false, ManualRoute::Account))
    );
    drop(held);
    accepted(done.recv_timeout(LIMIT).unwrap(), 1);
    assert_eq!(after(&temp.killed()), (true, SIMULATED));
    // Each of the two records can be found by its own key.
    let own_keys = "CREATE UNIQUE INDEX own_keys ON journal (idempotency_key)";
    temp.hold().write(own_keys).unwrap();
    assert!(!is_shown_again(&temp, 1));
}

/// After every single step the files are started anew, as after a loss of power at that moment.
#[test]
fn t_fsm_096_a_restart_after_any_step_finds_the_state_and_never_a_freer_one() {
    let runs = [1, 2, 3, 4].map(|seed| thread::spawn(move || random_run(seed)));
    let mut reached: Vec<_> = runs
        .into_iter()
        .flat_map(|run| run.join().unwrap())
        .collect();
    reached.sort();
    reached.dedup();
    assert_eq!(reached, ["DEGRADED", "HALTED", "NORMAL"]);
}

/// Gives the state after each step.
fn random_run(seed: u64) -> Vec<String> {
    let causes = [
        HaltCause::DatabaseIntegrity,
        HaltCause::EngineHeartbeatAge,
        HaltCause::LedgerUnbalancedEntries,
    ];
    let mut reached = Vec::new();
    let temp = Temp::new(&format!("random-{seed}"));
    let mut run = temp.start();
    let mut model = Model::default();
    // xorshift: any fixed order that is not made by hand.
    let mut random = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    for n in 0..60_u32 {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        let cause = causes[(random >> 8) as usize % causes.len()];
        let step = (random >> 32) % 9;
        let name = format!("seed {seed}, step {n}: {step} {cause}");
        let is_halted = !model.halts.is_empty();
        match step {
            0 => {
                accepted(run.engage(n), n);
                model.engaged = true;
            }
            1 if is_halted => {
                let found = refused(run.release(n));
                assert_eq!(found, halted_by(&model.halts[0].to_string()), "{name}");
            }
            1 => {
                accepted(run.release(n), n);
                model.engaged = false;
            }
            2 | 3 => {
                run.modes.halt(cause);
                if !model.wrong.contains(&cause) {
                    model.wrong.push(cause);
                    model.halts.push(cause);
                }
            }
            4 | 5 => {
                run.modes.healthy(cause);
                model.wrong.retain(|one| *one != cause);
            }
            6 | 7 => {
                let done = run.resume(n);
                if is_halted && model.wrong.is_empty() {
                    accepted(done, n);
                    model.halts.clear();
                } else {
                    let code = refused(done)["reason_code"].clone();
                    let expected = match is_halted {
                        true => "HALT_CONDITION_UNHEALTHY",
                        false => "UNKNOWN_ID",
                    };
                    assert_eq!(code, expected, "{name}");
                }
            }
            _ if model.ready => {
                accepted(run.dry_run(n, PAPER, true, false), n);
                model.paper_dry_run = true;
            }
            _ => {
                run.modes.ready();
                model.ready = true;
            }
        }
        model.is_that_of(&run, &name);
        reached.push(model.state().to_owned());
        // A halt does not wait for its record, so here the test does.
        run.wait();

        let mut after = model.clone();
        after.ready = false;
        after.wrong.clear();
        let copy = temp.killed();
        let restarted = copy.start();
        after.is_that_of(&restarted, &name);
        restarted.stop();
        // From time to time the run goes on from there.
        if (random >> 24).is_multiple_of(16) {
            run.stop();
            run = temp.start();
            model = after;
            model.is_that_of(&run, &name);
        }
    }
    // Every record has a key of its own, also a second halt of one cause at the same moment.
    let own_keys = "CREATE UNIQUE INDEX own_keys ON journal (idempotency_key)";
    temp.hold().write(own_keys).unwrap();
    reached
}
