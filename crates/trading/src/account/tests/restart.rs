//! The account that comes back from its records, and the wish that a restart must not forget.

use super::*;

/// The questions about orders of a step.
fn asked(step: &Step) -> Vec<OrderId> {
    let queries = step.queries.iter();
    queries
        .filter_map(|query| match query {
            VenueQuery::Order { order, .. } => Some(order.order_id),
            _ => None,
        })
        .collect()
}

#[test]
fn t_fsm_145_an_order_that_may_have_left_is_never_sent_again() {
    for state in [OrderState::Created, OrderState::Submitting] {
        let (mut desk, order_id) = Desk::with_order(state);
        let sums = desk.sums(order_id);
        let placed = desk.journal.iter().find_map(|record| match &record.event {
            Event::OrderCreated(OrderCreated { .. }) => Some(record.event_id),
            _ => None,
        });
        let step = desk.restart();
        let cause = UnknownCause::PossiblySent;
        assert_eq!(events(&step), [unknown(&desk, order_id, cause)]);
        assert_eq!(asked(&step), [order_id]);
        assert_eq!(step.commands, []);
        assert_eq!(desk.state(order_id), OrderState::Unknown(cause));
        assert_eq!(desk.sums(order_id), sums);

        // The record becomes durable, or the old release comes late.
        let record = placed.unwrap();
        let step = desk.step(What::Release(record));
        assert_eq!(step, not_done(Refusal::NothingHeld(record)));
        desk.step(said(order_id, ReportedStatus::Working, 0));
        assert_eq!(desk.state(order_id), OrderState::Acked);
        assert_eq!(desk.wait(ACK_TIMEOUT).commands, []);
    }
}

#[test]
fn t_fsm_251_an_order_that_worked_is_unknown_until_the_venue_answers() {
    for state in [
        OrderState::Acked,
        OrderState::Partial,
        OrderState::CancelPending,
        OrderState::ReplacePending,
    ] {
        let (mut desk, order_id) = Desk::with_order(state);
        let sums = desk.sums(order_id);
        let step = desk.restart();
        let cause = UnknownCause::Restarted;
        assert_eq!(events(&step), [unknown(&desk, order_id, cause)]);
        assert_eq!(asked(&step), [order_id]);
        assert_eq!(desk.state(order_id), OrderState::Unknown(cause));
        assert_eq!(desk.sums(order_id), sums);

        let step = desk.step(answered(
            order_id,
            ReportedStatus::Working,
            i64::from(sums.0),
        ));
        assert_eq!(desk.sums(order_id), sums);
        let decided = events(&step).into_iter().skip(1).collect::<Vec<_>>();
        // Only the owner's cancel has a reason that still stands. The change is not sent again.
        if state == OrderState::CancelPending {
            assert_eq!(decided, [wanted(order_id, CancelCause::Owner, false)]);
        } else {
            assert_eq!(decided, []);
        }
        assert_eq!(step.commands, []);
    }
}

/// 08 §Order, "What the venue shows": a change can still take effect after a restart, also one that
/// was decided and of which nobody knows whether it has left.
#[test]
fn a_change_that_was_open_counts_after_a_restart() {
    let decided = |desk: &mut Desk, order_id| {
        desk.wants_changed(order_id, 8, 160);
    };
    let sent = |desk: &mut Desk, order_id| desk.change(order_id, 8, 160);
    let unsettled = |desk: &mut Desk, order_id| {
        desk.change(order_id, 8, 160);
        desk.wait(ACK_TIMEOUT);
        desk.step(answered(order_id, ReportedStatus::Working, 0));
        assert_eq!(desk.state(order_id), OrderState::Acked);
    };
    for change in [decided, sent, unsettled] {
        let mut desk = Desk::new();
        let (order_id, record) = desk.protect(5);
        desk.step(What::Release(record));
        desk.step(said(order_id, ReportedStatus::Working, 0));
        change(&mut desk, order_id);
        assert_eq!(desk.sums(order_id), (0, 8, 0));
        desk.restart();
        assert_eq!(desk.sums(order_id), (0, 8, 0));

        // The old terms prove nothing about it, and the new ones settle it.
        let mut old = desk.copy();
        let terms = |qty| {
            shown(
                order_id,
                ReportSource::Query,
                terms(Side::Sell, qty, 160),
                0,
            )
        };
        old.step(told(terms(5)));
        assert_eq!(old.state(order_id), OrderState::Acked);
        assert_eq!(old.sums(order_id), (0, 8, 0));
        desk.step(told(terms(8)));
        assert_eq!(desk.state(order_id), OrderState::Acked);
        desk.step(sold("a", 8));
        assert_eq!(desk.state(order_id), OrderState::Filled);
    }
}

/// No record says that it was withdrawn (10 §2). So it counts after a restart, until the answer
/// that every withdrawal asks for has its record.
#[test]
fn a_change_that_was_withdrawn_counts_after_a_restart_until_the_answer_has_come() {
    let mut desk = Desk::new();
    let (order_id, record) = desk.protect(5);
    desk.step(What::Release(record));
    desk.step(said(order_id, ReportedStatus::Working, 0));
    let record = record_of(&desk.wants_changed(order_id, 8, 160));
    desk.step(What::Withdraw {
        record,
        reason: reason(),
    });
    assert_eq!(desk.sums(order_id), (0, 5, 0));
    let mut early = desk.copy();
    early.restart();
    assert_eq!(early.sums(order_id), (0, 8, 0));
    desk.step(answered(order_id, ReportedStatus::Working, 0));
    desk.restart();
    assert_eq!(desk.sums(order_id), (0, 5, 0));
}

/// The records of the running engine lead to the same order, whatever has become of it.
#[test]
fn a_restart_keeps_what_the_records_say() {
    let mut desk = Desk::new();
    let (order_id, record) = desk.protect(5);
    desk.step(What::Release(record));
    let ids = with_host_ids(report(order_id, ReportedStatus::Working, 0), &["H1"]);
    desk.step(ids);
    // The change to 1.70 took effect, and the one to 1.80 was refused.
    desk.change(order_id, 5, 170);
    let new = terms(Side::Sell, 5, 170);
    desk.step(told(shown(order_id, ReportSource::Stream, new, 0)));
    let mut taken = desk.copy();
    desk.change(order_id, 5, 180);
    desk.step(said(order_id, ReportedStatus::ChangeRefused, 0));
    desk.step(sold("a", 2));

    let step = desk.restart();
    assert_eq!(step.queries[0], asked_for(order_id, 1, &["H1"]));
    assert_eq!(desk.sums(order_id), (2, 3, 0));
    desk.step(answered(order_id, ReportedStatus::Working, 2));
    assert_eq!(desk.state(order_id), OrderState::Partial);
    let not_in_place = not_done(Refusal::NotInPlace(order_id));
    assert_eq!(desk.wants_changed(order_id, 5, 190), not_in_place);

    // Back to terms of the past, an old message could be taken for the answer.
    taken.restart();
    taken.step(answered(order_id, ReportedStatus::Working, 0));
    assert_eq!(taken.wants_changed(order_id, 5, 160), not_in_place);
    let step = taken.wants_changed(order_id, 5, 190);
    assert_eq!(step.refused, None);
}

#[test]
fn a_restart_asks_nothing_about_an_order_that_has_ended() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Partial);
    desk.step(said(order_id, ReportedStatus::Cancelled, 4));
    assert_eq!(desk.state(order_id), OrderState::Cancelled);
    let step = desk.restart();
    assert_eq!((events(&step), asked(&step)), (vec![], vec![]));
    assert_eq!(desk.state(order_id), OrderState::Cancelled);
    assert_eq!(desk.sums(order_id), (4, 0, 0));
}

/// The state that nobody knows is the same after it, and the question goes on.
#[test]
fn a_restart_takes_nothing_from_an_order_that_was_unknown() {
    let unknown = OrderState::Unknown(UnknownCause::SubmitUnanswered);
    let (desk, order_id) = Desk::with_order(unknown);
    let worst_case = usd(240);
    for owner in 0..3 {
        let mut desk = desk.copy();
        if owner > 0 {
            let known = OrderOwnerAcknowledged {
                order_id,
                worst_case,
            };
            assert_eq!(desk.step(What::Acknowledge(known)).refused, None);
        }
        if owner > 1 {
            let resolved = OrderResolvedOffPlatform {
                order_id,
                broker_reference: "ticket 7".to_owned(),
                note: "no such order".to_owned(),
            };
            let step = desk.step(What::ResolvedOffPlatform(resolved));
            assert_eq!(step.refused, None);
        }
        let state = desk.state(order_id);
        let step = desk.restart();
        assert_eq!((events(&step), asked(&step)), (vec![], vec![order_id]));
        assert_eq!(desk.state(order_id), state);
        assert_eq!(desk.sums(order_id), (0, 10, 240));
        assert_eq!(asked(&desk.wait(ACK_TIMEOUT)), [order_id]);
    }
}

#[test]
fn records_without_the_beginning_of_an_order_are_no_account() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    let is_beginning = |record: &Record| matches!(record.event, Event::OrderCreated(_));
    desk.journal.retain(|record| !is_beginning(record));
    let mut records = desk.journal.iter();
    let first = records.find(|record| matches!(record.event, Event::OrderSubmitted(_)));
    let expected = RestoreError::NoSuchOrder(first.unwrap().event_id, order_id);
    let error = desk.read_back().unwrap_err();
    assert_eq!(error, expected);
    assert!(error.to_string().starts_with("no record before"));
}

/// Every reason for a cancel, and whether it lasts until a sell has ended (08 §Order, "A wanted
/// cancel"). On an entry each does. The first one is for no sell: when the owner cancels one, that is
/// the second one (T-FSM-270).
pub(super) const CAUSES: [(CancelCause, bool); 12] = [
    (CancelCause::Owner, true),
    (CancelCause::OwnerTakesOver { target_pct: None }, true),
    (CancelCause::KillSwitch, true),
    (CancelCause::PlatformStopping, true),
    (CancelCause::ExcessRule, true),
    (CancelCause::CameBack, true),
    (CancelCause::EntryTimeout, false),
    (CancelCause::TradeWindowClosed, false),
    (CancelCause::StrategyNotActive, false),
    (CancelCause::EntryRemainder, false),
    (CancelCause::Replacement, false),
    (CancelCause::StopLadder, false),
];

/// An order without an answer for each cause, first entries and then sells.
fn waiting_orders() -> impl Iterator<Item = (Desk, OrderId, CancelCause, bool)> {
    let entries = CAUSES.into_iter().map(|(cause, _)| {
        let (desk, order_id) = Desk::with_order(OrderState::Submitting);
        (desk, order_id, cause, true)
    });
    let sells = CAUSES.into_iter().skip(1).map(|(cause, lasts)| {
        let mut desk = Desk::new();
        let (order_id, record) = desk.protect(5);
        desk.step(What::Release(record));
        (desk, order_id, cause, lasts)
    });
    entries.chain(sells)
}

/// ADR-0051, point 2.
#[test]
fn a_wish_that_has_to_wait_has_its_record_when_it_is_taken() {
    for (mut desk, order_id, cause, lasts) in waiting_orders() {
        let sums = desk.sums(order_id);
        let step = desk.wants_dead(order_id, cause);
        let wish = lasts.then(|| wanted(order_id, cause, true));
        assert_eq!(only_records(&step), Vec::from_iter(wish), "{cause}");
        assert_eq!(desk.wants_dead(order_id, cause), Step::default());
        assert_eq!(desk.wait(1), Step::default());
        assert_eq!(desk.state(order_id), OrderState::Submitting);
        assert_eq!(desk.sums(order_id), sums);

        // Nothing waits for that record.
        for record in desk.journal.clone() {
            let step = desk.step(What::Release(record.event_id));
            assert_eq!(step.commands, []);
        }
        let step = desk.step(said(order_id, ReportedStatus::Working, 0));
        assert_eq!(
            events(&step).last(),
            Some(&wanted(order_id, cause, false)),
            "the cancel that is decided"
        );
    }
}

#[test]
fn a_wish_that_lasts_stands_again_after_a_restart_and_no_other() {
    for (mut desk, order_id, cause, lasts) in waiting_orders() {
        let command = of_the_owner();
        desk.command = Some(command);
        desk.wants_dead(order_id, cause);
        desk.command = None;
        for _ in 0..2 {
            desk.restart();
        }
        let step = desk.step(answered(order_id, ReportedStatus::Working, 0));
        let decided = events(&step).into_iter().skip(1).collect::<Vec<_>>();
        let expected = lasts.then(|| wanted(order_id, cause, false));
        assert_eq!(decided, Vec::from_iter(expected), "{cause}");
        if lasts {
            let record = records(&step)[1];
            assert_eq!(record.causation_id, Some(command.id.into()));
            assert_eq!(record.idempotency_key, command.key);
            let step = desk.step(What::Release(record.event_id));
            assert_eq!(step.commands.len(), 1);
        }
    }
}

/// A cancel that was decided says what the wish alone would say, and one of a passing reason does
/// not come back either.
#[test]
fn t_fsm_251_a_cancel_that_was_decided_is_decided_again_when_its_reason_lasts() {
    for (cause, lasts) in CAUSES.into_iter().skip(1) {
        for sent in [false, true] {
            let mut desk = Desk::new();
            let (order_id, record) = desk.protect(5);
            desk.step(What::Release(record));
            desk.step(said(order_id, ReportedStatus::Working, 0));
            let step = desk.wants_dead(order_id, cause);
            assert_eq!(events(&step), [wanted(order_id, cause, false)]);
            if sent {
                desk.step(What::Release(record_of(&step)));
            }
            desk.restart();
            let step = desk.step(answered(order_id, ReportedStatus::Working, 0));
            let decided = events(&step).into_iter().skip(1).collect::<Vec<_>>();
            let expected = lasts.then(|| wanted(order_id, cause, false));
            assert_eq!(decided, Vec::from_iter(expected), "{cause}");
        }
    }
}

#[test]
fn a_stronger_wish_takes_the_place_of_the_weaker_one_and_has_a_record() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Submitting);
    desk.wants_dead(order_id, CancelCause::PlatformStopping);
    let step = desk.wants_dead(order_id, CancelCause::KillSwitch);
    assert_eq!(
        only_records(&step),
        [wanted(order_id, CancelCause::KillSwitch, true)]
    );
    let weaker = desk.wants_dead(order_id, CancelCause::EntryTimeout);
    assert_eq!(weaker, Step::default());

    // Also while the cancel for the weaker one is on its way.
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    let step = desk.wants_dead(order_id, CancelCause::EntryTimeout);
    desk.step(What::Release(record_of(&step)));
    let step = desk.wants_dead(order_id, CancelCause::Owner);
    assert_eq!(
        only_records(&step),
        [wanted(order_id, CancelCause::Owner, true)]
    );
    desk.restart();
    let step = desk.step(answered(order_id, ReportedStatus::Working, 0));
    assert_eq!(
        events(&step)[1],
        wanted(order_id, CancelCause::Owner, false)
    );
}

/// After a refusal the wish waits for its time, and its last record says it already.
#[test]
fn a_cancel_that_is_decided_needs_no_second_record() {
    let (mut desk, order_id) = Desk::with_order(OrderState::CancelPending);
    desk.step(said(order_id, ReportedStatus::CancelRefused, 0));
    let step = desk.step(answered(order_id, ReportedStatus::Working, 0));
    assert_eq!(events(&step).len(), 1);
    assert_eq!(desk.wait(RUNG_INTERVAL - 1), Step::default());
    let step = desk.wait(1);
    assert_eq!(
        only_records(&step),
        [wanted(order_id, CancelCause::Owner, false)]
    );
}
