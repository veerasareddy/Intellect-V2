//! A venue that gives an order its id only in the answer to the submit gets one submit at a time
//! (05 §1a, "The account's submit hold").

use super::*;
use intellect_core::event::OrderNotSent;

/// The orders of this venue have no name until it has answered.
fn nameless() -> Desk {
    let mut desk = Desk::new();
    desk.capabilities.lookup = OrderLookup::HistoryOnly;
    desk.identity = Some(NativeOrderIdentity {
        native_order_id: None,
        client_ref: None,
        ..identity(1)
    });
    desk
}

/// An order that works, a submit without an answer yet and two orders behind it.
struct Line {
    desk: Desk,
    works: OrderId,
    submitted: OrderId,
    behind: [(OrderId, EventId); 2],
}

fn in_line(mut desk: Desk) -> Line {
    let (works, record) = desk.enter(intent(10));
    desk.step(What::Release(record));
    let ack = report(works, ReportedStatus::Working, 0);
    desk.step(with_host_ids(ack, &["H1"]));
    let (submitted, record) = desk.enter(intent(10));
    let behind = [desk.enter(intent(10)), desk.protect(5)];
    desk.step(What::Release(record));
    Line {
        desk,
        works,
        submitted,
        behind,
    }
}

fn hold() -> Reason {
    let venue = EvidenceValue::Text("IBKR".to_owned());
    let reason = Reason::new(ReasonCode::AccountSubmitHold, [("venue", venue)]);
    assert!(reason.fits_schema());
    reason
}

/// An entry that is approved now.
fn new_entry(desk: &Desk) -> What {
    entry(Intent {
        expires_at: TsNs(START + desk.now + 1),
        ..intent(10)
    })
}

#[test]
fn t_fsm_025_the_next_submit_waits_for_the_answer_to_the_one_before_it() {
    let rejected = ReportedStatus::Rejected {
        class: RejectClass::Permanent,
        reason: reason(),
    };
    for answer in [
        ReportedStatus::Working,
        rejected,
        ReportedStatus::Cancelled,
        ReportedStatus::Expired,
    ] {
        // An order that has ended needs no name.
        let host_ids: &[&str] = match answer {
            ReportedStatus::Working => &["H2"],
            _ => &[],
        };
        let Line {
            mut desk,
            works,
            submitted,
            behind,
        } = in_line(nameless());
        for (order_id, record) in behind {
            let step = desk.step(What::Release(record));
            assert_eq!(step, not_done(Refusal::NotNow(order_id)));
            assert_eq!(desk.state(order_id), OrderState::Created);
        }
        // A cancel is never held back.
        let step = desk.wants_dead(works, CancelCause::Owner);
        let step = desk.step(What::Release(record_of(&step)));
        assert!(matches!(step.commands[..], [VenueCommand::Cancel { .. }]));
        // What waits can be taken back.
        let mut withdrawn = desk.copy();
        let (record, reason) = (behind[0].1, reason());
        withdrawn.step(What::Withdraw { record, reason });
        assert_eq!(withdrawn.state(behind[0].0), OrderState::NotSent);

        desk.step(with_host_ids(report(submitted, answer, 0), host_ids));
        let [(first, record), (second, _)] = behind;
        let step = desk.step(What::Release(record));
        assert_eq!(step.commands.len(), 1);
        assert_eq!(desk.state(first), OrderState::Submitting);
        // And it is the one that the next waits for.
        let step = desk.step(What::Release(behind[1].1));
        assert_eq!(step, not_done(Refusal::NotNow(second)));
    }
}

#[test]
fn t_fsm_025_what_waits_behind_a_lost_answer_is_not_sent_and_nothing_new_is_created() {
    let Line {
        mut desk,
        works,
        submitted,
        behind,
    } = in_line(nameless());
    assert_eq!(desk.wait(ACK_TIMEOUT - 1), Step::default());
    let step = desk.wait(1);
    let cause = UnknownCause::SubmitUnanswered;
    let mut expected = vec![unknown(submitted, cause)];
    for (order_id, _) in behind {
        let reason = hold();
        expected.push(Event::OrderNotSent(OrderNotSent { order_id, reason }));
        expected.push(released(order_id));
    }
    // The order has no name that a question could be about: the comparison finds it.
    assert_eq!(only_records(&step), expected);
    for (order_id, record) in behind {
        assert_eq!(desk.sums(order_id), (0, 0, 0));
        let late = desk.step(What::Release(record));
        assert_eq!(late, not_done(Refusal::NothingHeld(record)));
    }

    let refused = || not_done(Refusal::Because(hold()));
    let protect = OrderPurpose::Protect(OrderMark::FillProtection);
    let nothing_new = |desk: &mut Desk| {
        let before = format!("{:?}", desk.account);
        let approved = new_entry(desk);
        assert_eq!(desk.step(approved), refused());
        assert_eq!(desk.sell(protect, 5), refused());
        assert_eq!(format!("{:?}", desk.account), before);
    };
    nothing_new(&mut desk);
    // A cancel leaves all the same.
    let step = desk.wants_dead(works, CancelCause::Owner);
    let step = desk.step(What::Release(record_of(&step)));
    assert_eq!(step.commands.len(), 1);
    // Neither time nor a late word about the order is the comparison (05 §1a, rule 3).
    desk.wait(100 * ACK_TIMEOUT);
    nothing_new(&mut desk);
    desk.step(said(submitted, ReportedStatus::Cancelled, 0));
    assert_eq!(desk.state(submitted), OrderState::Cancelled);
    nothing_new(&mut desk);
}

/// The comparison could take such an order for the next one, whatever its state.
#[test]
fn t_fsm_025_an_answer_without_an_id_goes_on_holding_the_next_submit_back() {
    for (answer, filled) in [
        (ReportedStatus::Working, 0),
        // An execution is missing, so this is no end.
        (ReportedStatus::Cancelled, 4),
    ] {
        let Line {
            mut desk,
            submitted,
            behind: [_, (protection, record)],
            ..
        } = in_line(nameless());
        desk.step(said(submitted, answer, filled));
        assert_ne!(desk.state(submitted), OrderState::Submitting);
        let waits = not_done(Refusal::NotNow(protection));
        assert_eq!(desk.step(What::Release(record)), waits);
        desk.wait(100 * ACK_TIMEOUT);
        assert_eq!(desk.step(What::Release(record)), waits);
        assert_eq!(desk.state(protection), OrderState::Created);

        // The id can come later, or the order can end.
        let mut ended = desk.copy();
        ended.step(said(submitted, ReportedStatus::Cancelled, 0));
        assert_eq!(ended.state(submitted), OrderState::Cancelled);
        let named = report(submitted, ReportedStatus::Working, 0);
        desk.step(with_host_ids(named, &["H2"]));
        for mut desk in [ended, desk] {
            desk.step(What::Release(record));
            assert_eq!(desk.state(protection), OrderState::Submitting);
        }
    }
}

/// One had an answer and lacks an execution, and the cancel of the other has none. Each has its
/// name.
#[test]
fn t_fsm_025_an_unknown_order_that_the_venue_has_named_holds_nothing() {
    let Line {
        mut desk,
        works,
        submitted,
        behind: [_, (protection, record)],
    } = in_line(nameless());
    let ended = report(submitted, ReportedStatus::Cancelled, 4);
    desk.step(with_host_ids(ended, &["H2"]));
    let missing = OrderState::Unknown(UnknownCause::ExecutionsMissing);
    assert_eq!(desk.state(submitted), missing);
    desk.cancel(works);
    desk.wait(ACK_TIMEOUT);
    let unanswered = OrderState::Unknown(UnknownCause::CancelUnanswered);
    assert_eq!(desk.state(works), unanswered);
    desk.step(What::Release(record));
    assert_eq!(desk.state(protection), OrderState::Submitting);
    let approved = new_entry(&desk);
    assert_eq!(desk.step(approved).refused, None);
}

/// An answer that is lost can be asked for there by the name that went with the submit.
#[test]
fn t_fsm_025_a_venue_that_takes_a_name_with_the_submit_holds_nothing() {
    for lookup in [
        OrderLookup::ByHostId,
        OrderLookup::ByClientRef,
        OrderLookup::ByNativeId,
        OrderLookup::ByNothing,
    ] {
        let mut named = Desk::new();
        named.capabilities.lookup = lookup;
        let Line {
            mut desk,
            submitted,
            behind: [(first, record), (second, _)],
            ..
        } = in_line(named);
        desk.step(What::Release(record));
        assert_eq!(desk.state(first), OrderState::Submitting);
        let step = desk.wait(ACK_TIMEOUT);
        let cause = UnknownCause::SubmitUnanswered;
        let expected = [unknown(submitted, cause), unknown(first, cause)];
        assert_eq!(events(&step), expected);
        assert_eq!(desk.state(second), OrderState::Created);
        let approved = new_entry(&desk);
        assert_eq!(desk.step(approved).refused, None);
    }
}
