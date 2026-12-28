//! The rows of the crash matrix of 04 §5 that need a commit that hangs or fails (M1-61). The other
//! rows stand in `tests/scenarios/crash.rs`.
use super::watched::{LIMIT_OF_THE_TEST, beside, comes_back, hung, waits_too_long};
use super::*;
/// Whether the record says that the order was not sent.
fn is_not_sent(record: &Record, order_id: OrderId) -> bool {
    matches!(&record.event, Event::OrderNotSent(it) if it.order_id == order_id)
}
/// T-A-032: the core withdraws a create while its commit hangs, and the commit completes after that.
/// The record and its refusal are both written, so after each of two starts the order is NOT_SENT,
/// and nothing of it ever leaves. Without the refusal the journal holds what T-A-031 holds, a
/// committed order that never left, and it is POSSIBLY_SENT as there.
#[test]
fn t_a_032_a_create_withdrawn_before_its_late_commit_is_not_sent_after_two_starts() {
    let (mut both, mut rounds) = beside(Some(LIMIT_OF_THE_TEST));
    let (lock, entry) = hung(&mut both);
    waits_too_long(&mut both, &mut rounds);
    both.settles();
    assert_eq!(both.bench.state(entry), Some(OrderState::NotSent));
    comes_back(&both, lock);
    rounds.next();
    both.goes_on(3);
    let journal = both.records_of_the_core();
    assert!(
        journal
            .iter()
            .any(|it| created(it).is_some_and(|it| it.order_id == entry))
    );
    assert!(both.file().iter().any(|it| is_not_sent(it, entry)));
    drop(rounds);
    let mut both = both.restarts();
    for _ in 0..2 {
        assert_eq!(both.bench.state(entry), Some(OrderState::NotSent));
        let journal = both.records_of_the_core();
        assert!(journal.iter().any(|it| is_not_sent(it, entry)));
        both = both.restarts();
    }
    {
        let sent = &both.bench.venue.lock().sent;
        assert!(sent.iter().all(|it| it.order != entry), "{sent:?}");
    }
    both.nothing_left_without_a_record();
}
/// Scenario 77, `HALT_LATCHED_RESUME` (T-SAF-002): a commit fails with a position open, and the
/// journal is healthy again. Over two starts the platform stays HALTED, entries are refused
/// `HALTED_RESUME_REQUIRED`, and the hard stop sells. A Resume with every condition healthy ends it.
/// That a Resume needs the password, and is refused while a condition is unhealthy, is
/// T-SAF-002 in `engine/tests/modes.rs` and scenario 85 in `watched.rs`.
#[test]
fn scenario_77_a_halt_outlives_the_recovery_and_two_starts_and_stops_still_sell() {
    let (mut both, target) = Both::with_a_position();
    both.fails();
    both.goes_on(3);
    assert_eq!(both.bench.modes.platform_mode(), PlatformMode::Halted);
    let mut both = both.restarts();
    for _ in 0..2 {
        assert_eq!(both.bench.modes.platform_mode(), PlatformMode::Halted);
        let refused = both.bench.may_enter().unwrap_err();
        assert_eq!(refused.code, ReasonCode::HaltedResumeRequired);
        both = both.restarts();
    }
    let before = both.bench.sent().len();
    both.does(What::StopExit {
        trade_id: target.trade_id,
        stop: StopExit::HardStop,
        record: None,
    });
    both.goes_on(3);
    assert_eq!(both.bench.sent().split_off(before), ["cancel", "place"]);
    assert_eq!(both.bench.modes.platform_mode(), PlatformMode::Halted);
    assert_eq!(both.resumes(), Ok(()));
    both.goes_on(3);
    assert_eq!(both.bench.modes.platform_mode(), PlatformMode::Ready);
    both.nothing_left_without_a_record();
}
