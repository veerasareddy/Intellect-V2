//! The rows of the crash matrix of 04 §5 that need a commit that hangs or fails (M1-61). The other
//! rows stand in `tests/scenarios/crash.rs`.
use super::by_hand::ticket;
use super::watched::{LIMIT_OF_THE_TEST, beside, comes_back, hung, waits_too_long};
use super::*;
use crate::trading_core::manual::Consent;
use intellect_core::trading_types::ReplaceMode;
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
/// What a record says of the order, if it is about it.
fn of_the_order(record: &Record, order: OrderId) -> Option<String> {
    let said = match &record.event {
        Event::OrderUnknown(it) if it.order_id == order => format!("UNKNOWN {:?}", it.cause),
        Event::OrderAcked(it) if it.order_id == order => "ACKED".to_owned(),
        Event::OrderCancelRequested(it) if it.order_id == order => {
            (if it.is_wish { "wish" } else { "cancel" }).to_owned()
        }
        Event::OrderReplaceRequested(it) if it.order_id == order => "change".to_owned(),
        Event::OrderCancelled(it) if it.order_id == order => "CANCELLED".to_owned(),
        _ => return None,
    };
    Some(said)
}
/// Row 3 of 04 §5 for a cancel or a change: the owner asks for it while the commit hangs, the core
/// withdraws it, and the commit completes after that. No refusal record names it, so the next start
/// makes its order UNKNOWN(`RESTARTED`) like every order that worked, and only the order sync says
/// what it is (T-FSM-251, 10 §2). Gives the run after that start, the order, the commands that had
/// left before the ask, and what the records of that run say of the order.
fn is_withdrawn_before_its_late_commit(
    asks: fn(&mut Both, OrderId),
    is_its_record: fn(&Record, OrderId) -> bool,
) -> (Both, OrderId, Vec<&'static str>, Vec<String>) {
    let (mut both, mut rounds) = beside(Some(LIMIT_OF_THE_TEST));
    both.bench.core.world.capabilities.replace_mode = ReplaceMode::AtomicAmend;
    both.goes_on(1);
    let own = owner_command(both.next());
    let place = |core: &ToCore| core.place(own, ticket(), Consent::Quick);
    let order = both.bench.answer(place).unwrap().unwrap().order_id;
    both.goes_on(3);
    assert_eq!(both.bench.state(order), Some(OrderState::Acked));
    let sent = both.bench.sent();
    let lock = hold(&both.bench.temp.0).unwrap();
    asks(&mut both, order);
    assert!(both.bench.journal.is_outstanding(), "its commit hangs");
    waits_too_long(&mut both, &mut rounds);
    both.settles();
    comes_back(&both, lock);
    rounds.next();
    both.goes_on(3);
    assert_eq!(both.bench.sent(), sent, "it was withdrawn");
    let journal = both.records_of_the_core();
    assert!(journal.iter().any(|it| is_its_record(it, order)));
    drop(rounds);
    let both = both.restarts();
    let records = both.records_of_the_core().split_off(journal.len());
    let said = records.iter().filter_map(|it| of_the_order(it, order));
    (both, order, sent, said.collect())
}
/// The wish of the cancel was in the emergency log. Its reason lasts, so once the order sync shows
/// the order working the cancel is decided again, with a record of its own (T-FSM-251).
#[test]
fn t_a_032_a_cancel_withdrawn_before_its_late_commit_is_unknown_restarted_until_the_order_sync() {
    let cancels = |both: &mut Both, order| {
        let own = owner_command(both.next());
        let done = both
            .bench
            .answer(|core| core.cancel(own, order, CancelCause::Owner));
        assert_eq!(done, Ok(Ok(())));
    };
    let is_cancel =
        |record: &Record, order| of_the_order(record, order).as_deref() == Some("cancel");
    let (both, order, mut sent, said) = is_withdrawn_before_its_late_commit(cancels, is_cancel);
    let expected = ["wish", "UNKNOWN Restarted", "ACKED", "cancel", "CANCELLED"];
    assert_eq!(said, expected);
    assert_eq!(both.bench.state(order), Some(OrderState::Cancelled));
    sent.push("cancel");
    assert_eq!(both.bench.sent(), sent);
    both.nothing_left_without_a_record();
}
/// The emergency log takes no change of an entry (10 §2), so nothing of it is decided again: the
/// order sync shows the order as the venue has it.
#[test]
fn t_a_032_a_change_withdrawn_before_its_late_commit_is_unknown_restarted_until_the_order_sync() {
    let changes = |both: &mut Both, order| {
        let own = owner_command(both.next());
        let terms = (Some(px("3.60")), None);
        let done = both.bench.answer(|core| core.modify(own, order, terms));
        assert_eq!(done, Ok(Ok(())));
    };
    let is_change =
        |record: &Record, order| of_the_order(record, order).as_deref() == Some("change");
    let (both, order, sent, said) = is_withdrawn_before_its_late_commit(changes, is_change);
    assert_eq!(said, ["UNKNOWN Restarted", "ACKED"]);
    assert_eq!(both.bench.state(order), Some(OrderState::Acked));
    let price = both.bench.order(order).unwrap().terms().price;
    assert_eq!(price, OrderPrice::Limit(px("3.70")));
    assert_eq!(both.bench.sent(), sent);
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
