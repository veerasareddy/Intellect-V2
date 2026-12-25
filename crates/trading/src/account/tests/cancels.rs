//! A cancel: what it meets on its way, and that it is not forgotten while the order can fill.

use super::*;
use intellect_core::event::{OrderCancelRequested, OrderCancelled, OrderNotSent};

fn requested(order_id: OrderId, cause: CancelCause) -> Event {
    Event::OrderCancelRequested(OrderCancelRequested { order_id, cause })
}

fn works(desk: &Desk, order_id: OrderId, state: WorkingState) -> Event {
    let terms = terms(Side::Buy, 10, 120);
    acked(desk, order_id, AckOutcome::Works(state), terms)
}

/// Takes a cancel from the decision to the venue.
fn send_a_cancel(from: OrderState) {
    let (mut desk, order_id) = Desk::with_order(from);
    let sums = desk.sums(order_id);
    let step = desk.wants_dead(order_id, CancelCause::Owner);
    let record = record_of(&step);
    assert_eq!(
        only_records(&step),
        [requested(order_id, CancelCause::Owner)]
    );
    // A cancel is sent when it is released, and not before (08 §Order, Release).
    assert_eq!(desk.state(order_id), from);

    let step = desk.step(What::Release(record));
    let VenueQuery::Order(order) = asked_for(order_id, 1, &[]) else {
        panic!("no order");
    };
    let sent = Step {
        commands: vec![VenueCommand::Cancel { order }],
        ..Step::default()
    };
    assert_eq!(step, sent);
    assert_eq!(desk.state(order_id), OrderState::CancelPending);
    assert_eq!(desk.sums(order_id), sums);
    let again = desk.step(What::Release(record));
    assert_eq!(again.refused, Some(Refusal::NothingHeld(record)));
    assert_eq!(again.commands, []);
}

#[test]
fn t_fsm_032_a_cancel_of_a_working_order_waits_for_the_venue_and_frees_nothing() {
    send_a_cancel(OrderState::Acked);
}

#[test]
fn t_fsm_033_a_cancel_of_a_partly_filled_order_waits_in_the_same_way() {
    send_a_cancel(OrderState::Partial);
}

#[test]
fn t_fsm_034_only_the_word_of_the_venue_ends_a_cancelled_order() {
    let (mut desk, order_id) = Desk::with_order(OrderState::CancelPending);
    let step = desk.step(said(order_id, ReportedStatus::Cancelled, 0));
    let cancelled = Event::OrderCancelled(OrderCancelled {
        order_id,
        venue_code: None,
        venue_text: None,
        host_ids: vec![],
    });
    assert_eq!(only_records(&step), [cancelled, released(order_id)]);
    assert_eq!(desk.state(order_id), OrderState::Cancelled);
    assert_eq!(desk.sums(order_id), (0, 0, 0));
    // Nothing is left to cancel.
    assert_eq!(desk.wait(100 * ACK_TIMEOUT), Step::default());
}

#[test]
fn t_fsm_035_a_fill_can_come_before_the_cancel() {
    let (mut desk, order_id) = Desk::with_order(OrderState::CancelPending);
    let step = desk.step(filled("a", 4));
    assert_eq!(events(&step).len(), 1);
    assert_eq!(desk.state(order_id), OrderState::CancelPending);
    assert_eq!(desk.sums(order_id), (4, 6, 144));

    // The time of the cancel runs on.
    let mut silent = desk.copy();
    assert_eq!(silent.wait(ACK_TIMEOUT).queries.len(), 1);

    let step = desk.step(filled("b", 6));
    assert_eq!(events(&step).last(), Some(&released(order_id)));
    assert_eq!(desk.state(order_id), OrderState::Filled);
    assert_eq!(desk.sums(order_id), (10, 0, 0));
}

#[test]
fn t_fsm_249_a_refused_cancel_is_settled_by_the_answer_to_a_question() {
    for (part, state) in [(0, WorkingState::Acked), (4, WorkingState::Partial)] {
        let (mut desk, order_id) = Desk::with_order(OrderState::CancelPending);
        if part > 0 {
            desk.step(filled("a", part));
        }
        let sums = desk.sums(order_id);
        let step = desk.step(said(order_id, ReportedStatus::CancelRefused, part));
        let question = Step {
            queries: vec![asked_for(order_id, 1, &[])],
            ..Step::default()
        };
        assert_eq!(step, question);
        assert_eq!(desk.state(order_id), OrderState::CancelPending);

        // A message by itself can be older than the refusal, and the refusal can come twice.
        for status in [ReportedStatus::Working, ReportedStatus::CancelRefused] {
            assert_eq!(desk.step(said(order_id, status, part)), Step::default());
        }
        let mut silent = desk.copy();
        let step = desk.step(answered(order_id, ReportedStatus::Working, part));
        assert_eq!(only_records(&step), [works(&desk, order_id, state)]);
        assert_eq!(desk.state(order_id), OrderState::from(state));
        assert_eq!(desk.sums(order_id), sums);

        // The time of the cancel ran on.
        silent.wait(ACK_TIMEOUT);
        let cause = UnknownCause::CancelUnanswered;
        assert_eq!(silent.state(order_id), OrderState::Unknown(cause));
    }
}

#[test]
fn t_fsm_249_the_answer_can_be_that_the_order_has_ended() {
    let ends = [
        (ReportedStatus::Cancelled, OrderState::Cancelled),
        (ReportedStatus::Expired, OrderState::Expired),
    ];
    for (status, state) in ends {
        let (mut desk, order_id) = Desk::with_order(OrderState::CancelPending);
        desk.step(said(order_id, ReportedStatus::CancelRefused, 0));
        desk.step(answered(order_id, status, 0));
        assert_eq!(desk.state(order_id), state);
    }
}

/// A list is an answer to a question, as the answer about one order is.
#[test]
fn t_fsm_249_the_answer_can_come_with_the_list_of_all_orders() {
    let (mut desk, order_id) = Desk::with_order(OrderState::CancelPending);
    desk.step(said(order_id, ReportedStatus::CancelRefused, 0));
    let found = OrderReport {
        source: ReportSource::Query,
        ..report(order_id, ReportedStatus::Working, 0)
    };
    let step = desk.step(listed(vec![found]));
    let expected = works(&desk, order_id, WorkingState::Acked);
    assert_eq!(only_records(&step), [expected]);
    assert_eq!(desk.state(order_id), OrderState::Acked);
}

#[test]
fn an_order_with_a_cancel_on_its_way_is_not_settled_by_an_order_sync() {
    let (mut desk, order_id) = Desk::with_order(OrderState::CancelPending);
    for status in [
        ReportedStatus::Working,
        ReportedStatus::NotFound,
        ReportedStatus::NotAccepted,
    ] {
        assert_eq!(desk.step(answered(order_id, status, 0)), Step::default());
        assert_eq!(desk.state(order_id), OrderState::CancelPending);
    }
}

#[test]
fn t_fsm_248_a_cancel_without_an_answer_leaves_the_order_unknown_and_is_not_repeated() {
    let (mut desk, order_id) = Desk::with_order(OrderState::CancelPending);
    assert_eq!(desk.wait(ACK_TIMEOUT - 1), Step::default());
    let step = desk.wait(1);
    let expected = Step {
        records: step.records.clone(),
        queries: vec![asked_for(order_id, 1, &[])],
        ..Step::default()
    };
    assert_eq!(step, expected);
    let cause = UnknownCause::CancelUnanswered;
    assert_eq!(events(&step), [unknown(order_id, cause)]);
    assert_eq!(desk.state(order_id), OrderState::Unknown(cause));
    assert_eq!(desk.sums(order_id), (0, 10, 240));

    // It can still fill, and no second cancel leaves.
    assert_eq!(desk.wait(100 * ACK_TIMEOUT), Step::default());
    let again = desk.wants_dead(order_id, CancelCause::KillSwitch);
    assert_eq!(again, Step::default());
    desk.step(filled("a", 4));
    assert_eq!(desk.state(order_id), OrderState::Unknown(cause));
    assert_eq!(desk.sums(order_id), (4, 6, 144));
}

#[test]
fn t_fsm_248_the_old_order_of_a_replacement_has_the_shorter_of_the_two_waits() {
    for (gap, wait) in [(1_000 * MS, 1_000 * MS), (9_000 * MS, ACK_TIMEOUT)] {
        for (cause, wait) in [
            (CancelCause::Replacement, wait),
            (CancelCause::StopLadder, ACK_TIMEOUT),
        ] {
            let mut desk = Desk::new();
            desk.replace_gap = gap;
            let (order_id, record) = desk.protect(5);
            desk.step(What::Release(record));
            desk.step(said(order_id, ReportedStatus::Working, 0));
            let step = desk.wants_dead(order_id, cause);
            desk.step(What::Release(record_of(&step)));
            assert_eq!(desk.wait(wait - 1), Step::default());
            assert_eq!(desk.wait(1).queries.len(), 1);
        }
    }
}

fn withdrawn(desk: &mut Desk, step: &Step) -> Step {
    desk.step(What::Withdraw {
        record: record_of(step),
        reason: reason(),
    })
}

#[test]
fn t_fsm_252_a_cancel_that_never_left_leaves_the_order_live_and_is_decided_again() {
    let cases = [
        (OrderState::Acked, WorkingState::Acked),
        (OrderState::Partial, WorkingState::Partial),
    ];
    for (state, working) in cases {
        let (mut desk, order_id) = Desk::with_order(state);
        let sums = desk.sums(order_id);
        let first = desk.wants_dead(order_id, CancelCause::Owner);
        let step = withdrawn(&mut desk, &first);
        // It is looked up once, and what the venue has is journaled as its state.
        let question = Step {
            queries: vec![asked_for(order_id, 1, &[])],
            ..Step::default()
        };
        assert_eq!(step, question);
        assert_eq!(desk.state(order_id), state);
        assert_eq!(desk.sums(order_id), sums);
        let late_ack = said(order_id, ReportedStatus::Working, 0);
        assert_eq!(desk.step(late_ack), Step::default());
        for expected in [vec![works(&desk, order_id, working)], vec![]] {
            let step = desk.step(answered(order_id, ReportedStatus::Working, 0));
            assert_eq!(only_records(&step), expected);
        }

        // Its reason still stands, so it comes again, under a new record.
        assert_eq!(desk.wait(RUNG_INTERVAL - 1), Step::default());
        let second = desk.wait(1);
        assert_eq!(
            only_records(&second),
            [requested(order_id, CancelCause::Owner)]
        );
        assert_ne!(record_of(&second), record_of(&first));
        let old = desk.step(What::Release(record_of(&first)));
        assert_eq!(old.commands, []);
        desk.step(What::Release(record_of(&second)));
        assert_eq!(desk.state(order_id), OrderState::CancelPending);
    }
}

#[test]
fn t_fsm_252_the_answer_is_journaled_also_when_a_part_fills_before_it() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    let step = desk.wants_dead(order_id, CancelCause::Owner);
    withdrawn(&mut desk, &step);
    desk.step(filled("a", 4));
    let step = desk.step(answered(order_id, ReportedStatus::Working, 4));
    let expected = works(&desk, order_id, WorkingState::Partial);
    assert_eq!(only_records(&step), [expected]);
}

#[test]
fn t_fsm_250_an_order_that_the_sync_does_not_find_is_unknown_and_keeps_counting() {
    let elsewhere = || {
        heard(VenueReport::Orders {
            account: "ibkr:paper:DU7654321".parse().unwrap(),
            orders: vec![],
        })
    };
    let nothing = || listed(vec![]);
    for state in [OrderState::Acked, OrderState::Partial] {
        let (desk, order_id) = Desk::with_order(state);
        let sums = desk.sums(order_id);
        for what in [
            answered(order_id, ReportedStatus::NotFound, 0),
            answered(order_id, ReportedStatus::NotAccepted, 0),
            nothing(),
        ] {
            let mut desk = desk.copy();
            assert_eq!(desk.step(elsewhere()), Step::default());
            let step = desk.step(what);
            let attempt = NonZeroU32::MIN;
            let cause = UnknownCause::NotFound { attempt };
            assert_eq!(only_records(&step), [unknown(order_id, cause)]);
            assert_eq!(desk.state(order_id), OrderState::Unknown(cause));
            assert_eq!(desk.sums(order_id), sums);
        }
    }
    // One that may still be on its way has its own time (08 §Order).
    for state in [
        OrderState::Submitting,
        OrderState::CancelPending,
        OrderState::ReplacePending,
    ] {
        let (mut desk, _) = Desk::with_order(state);
        assert_eq!(desk.step(nothing()), Step::default());
    }
}

/// A list names an order by the ids of the venue, and an order that ended is no matter of it.
#[test]
fn t_fsm_250_an_order_is_found_by_any_of_its_ids_and_only_the_missing_one_is_unknown() {
    let mut desk = Desk::new();
    let orders = [10, 10, 10].map(|qty| {
        let (order_id, record) = desk.enter(intent(qty));
        desk.step(What::Release(record));
        desk.step(said(order_id, ReportedStatus::Working, 0));
        order_id
    });
    desk.step(said(orders[2], ReportedStatus::Cancelled, 0));
    let by_number = OrderReport {
        order_id: None,
        ids: numbered("1"),
        ..report(orders[0], ReportedStatus::Working, 0)
    };
    let step = desk.step(listed(vec![by_number]));
    let attempt = NonZeroU32::MIN;
    let cause = UnknownCause::NotFound { attempt };
    assert_eq!(only_records(&step), [unknown(orders[1], cause)]);
    assert_eq!(desk.state(orders[0]), OrderState::Acked);
}

/// 08 T-FSM-233: nothing asks for the order any more. An order that somebody wants dead already
/// may never be sent.
#[test]
fn t_fsm_233_a_cancel_that_comes_before_the_record_is_durable_stops_the_order() {
    for cause in [
        CancelCause::Owner,
        CancelCause::KillSwitch,
        CancelCause::PlatformStopping,
        CancelCause::EntryTimeout,
    ] {
        let mut desk = Desk::new();
        let (order_id, record) = desk.enter(intent(10));
        let step = desk.wants_dead(order_id, cause);
        let not_wanted = EvidenceValue::Text("NOT_WANTED".to_owned());
        let not_sent = Event::OrderNotSent(OrderNotSent {
            order_id,
            reason: Reason::new(ReasonCode::IntentVoid, [("cause", not_wanted)]),
        });
        assert_eq!(only_records(&step), [not_sent, released(order_id)]);
        assert_eq!(desk.state(order_id), OrderState::NotSent);
        assert_eq!(desk.sums(order_id), (0, 0, 0));

        // The record becomes durable afterwards.
        let step = desk.step(What::Release(record));
        assert_eq!(step, not_done(Refusal::NothingHeld(record)));
        assert_eq!(desk.state(order_id), OrderState::NotSent);
    }
}

/// The states that take no cancel. It is taken up as soon as the order is known to work.
#[test]
fn a_cancel_waits_for_a_state_that_takes_one_and_is_not_lost() {
    for cause in [
        CancelCause::Owner,
        CancelCause::KillSwitch,
        CancelCause::PlatformStopping,
    ] {
        let (mut desk, order_id) = Desk::with_order(OrderState::Submitting);
        assert_eq!(desk.wants_dead(order_id, cause), Step::default());
        let step = desk.step(said(order_id, ReportedStatus::Working, 0));
        let ack = works(&desk, order_id, WorkingState::Acked);
        assert_eq!(only_records(&step), [ack, requested(order_id, cause)]);

        let (mut desk, order_id) = Desk::with_order(OrderState::ReplacePending);
        assert_eq!(desk.wants_dead(order_id, cause), Step::default());
        let smaller = terms(Side::Buy, 5, 110);
        let confirmed = shown(order_id, ReportSource::Stream, smaller, 0);
        let step = desk.step(heard(VenueReport::Order(confirmed)));
        assert_eq!(events(&step).last(), Some(&requested(order_id, cause)));
    }
}

#[test]
fn a_waiting_cancel_goes_to_the_journal_under_the_command_that_asked_for_it() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Submitting);
    desk.wants_dead(order_id, CancelCause::PlatformStopping);
    let command = of_the_owner();
    desk.command = Some(command);
    desk.wants_dead(order_id, CancelCause::Owner);
    desk.command = None;
    let step = desk.step(said(order_id, ReportedStatus::Working, 0));
    let [ack, request] = step.records.as_slice() else {
        panic!("{step:?}");
    };
    assert_eq!(ack.causation_id, None);
    assert_eq!(request.causation_id, Some(command.id.into()));
    assert_eq!(request.idempotency_key, command.key);
}

/// The first fill of an order that works, and a correction that takes it back, change no command
/// that waits for its record.
#[test]
fn a_fill_and_its_correction_leave_a_decided_cancel_as_it_is() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    let step = desk.wants_dead(order_id, CancelCause::Owner);
    let none = ExecutionReport {
        key: ExecKey::new(ACCOUNT.parse().unwrap(), "a", NonZeroU32::new(2).unwrap()).unwrap(),
        qty: Qty::new(0),
        ..execution("a", 4)
    };
    for (what, state) in [
        (filled("a", 4), OrderState::Partial),
        (heard(VenueReport::Execution(none)), OrderState::Acked),
    ] {
        assert_eq!(events(&desk.step(what)).len(), 1);
        assert_eq!(desk.state(order_id), state);
    }
    let step = desk.step(What::Release(record_of(&step)));
    assert_eq!(step.commands.len(), 1);
}

/// A waiting cancel holds up nothing: the order fills, ends and is asked for as before.
#[test]
fn a_waiting_cancel_blocks_no_fill_and_no_question() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Submitting);
    desk.wants_dead(order_id, CancelCause::Owner);
    let mut silent = desk.copy();
    assert_eq!(silent.wait(ACK_TIMEOUT).queries.len(), 1);
    desk.step(filled("a", 10));
    assert_eq!(desk.state(order_id), OrderState::Filled);
    assert_eq!(desk.wait(100 * ACK_TIMEOUT), Step::default());
}

/// Refuses the cancel that is on its way, and lets the venue say that the order works.
fn refuse(desk: &mut Desk, order_id: OrderId) {
    assert_eq!(desk.state(order_id), OrderState::CancelPending);
    desk.step(said(order_id, ReportedStatus::CancelRefused, 0));
    let step = desk.step(answered(order_id, ReportedStatus::Working, 0));
    assert_eq!(events(&step), [works(desk, order_id, WorkingState::Acked)]);
}

#[test]
fn a_refused_cancel_comes_again_for_as_long_as_the_order_works() {
    let (mut desk, order_id) = Desk::with_order(OrderState::CancelPending);
    // The same wait from the first refusal on (13 §5c, point 7).
    for _ in 0..5 {
        refuse(&mut desk, order_id);
        assert_eq!(desk.wait(RUNG_INTERVAL - 1), Step::default());
        let step = desk.wait(1);
        assert_eq!(
            only_records(&step),
            [requested(order_id, CancelCause::Owner)]
        );
        // One at a time: while this one waits for its record, no other is decided.
        assert_eq!(desk.wait(0), Step::default());
        let step = desk.step(What::Release(record_of(&step)));
        assert_eq!(step.commands.len(), 1);
    }
}

#[test]
fn the_cause_that_stands_longest_is_the_one_that_is_kept() {
    let by_strength = [
        CancelCause::EntryTimeout,
        CancelCause::PlatformStopping,
        CancelCause::KillSwitch,
        CancelCause::Owner,
    ];
    for (place, first) in by_strength.into_iter().enumerate() {
        for (other, second) in by_strength.into_iter().enumerate() {
            let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
            let record = record_of(&desk.wants_dead(order_id, first));
            let step = desk.wants_dead(order_id, second);
            if other <= place {
                assert_eq!(step, Step::default());
                assert_eq!(desk.step(What::Release(record)).commands.len(), 1);
                continue;
            }
            // The one that has not left goes, and its order is looked up (T-FSM-252).
            assert_eq!(events(&step), [requested(order_id, second)]);
            assert_eq!(step.queries.len(), 1);
            assert_eq!(desk.step(What::Release(record)).commands, []);
            let step = desk.step(What::Release(record_of(&step)));
            assert_eq!(step.commands.len(), 1);
        }
    }
    let takes_over = CancelCause::OwnerTakesOver { target_pct: None };
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    desk.wants_dead(order_id, CancelCause::KillSwitch);
    let step = desk.wants_dead(order_id, takes_over);
    assert_eq!(events(&step), [requested(order_id, takes_over)]);
}

#[test]
fn a_stronger_cause_does_not_shorten_the_wait_after_a_refusal() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    let step = desk.wants_dead(order_id, CancelCause::KillSwitch);
    desk.step(What::Release(record_of(&step)));
    refuse(&mut desk, order_id);
    let step = desk.wants_dead(order_id, CancelCause::Owner);
    assert_eq!(step, Step::default());
    assert_eq!(desk.wait(RUNG_INTERVAL - 1), Step::default());
    let step = desk.wait(1);
    assert_eq!(events(&step), [requested(order_id, CancelCause::Owner)]);
}

/// Three orders work, and the first two are wanted dead.
fn two_wanted_dead_of_three() -> (Desk, [OrderId; 3]) {
    let mut desk = Desk::new();
    let orders = [CancelCause::EntryTimeout, CancelCause::KillSwitch].map(|cause| {
        let (order_id, record) = desk.enter(intent(10));
        desk.step(What::Release(record));
        desk.wants_dead(order_id, cause);
        order_id
    });
    let (third, record) = desk.enter(intent(10));
    desk.step(What::Release(record));
    desk.step(said(third, ReportedStatus::Working, 0));
    (desk, [orders[0], orders[1], third])
}

#[test]
fn every_cancel_whose_time_has_come_is_decided_in_the_same_step() {
    let (mut desk, [first, second, _]) = two_wanted_dead_of_three();
    let step = desk.step(listed(vec![
        report(first, ReportedStatus::Working, 0),
        report(second, ReportedStatus::Working, 0),
    ]));
    let decided: Vec<_> = events(&step)
        .into_iter()
        .filter(|event| matches!(event, Event::OrderCancelRequested(_)))
        .collect();
    let expected = [
        requested(first, CancelCause::EntryTimeout),
        requested(second, CancelCause::KillSwitch),
    ];
    assert_eq!(decided, expected);
}

/// The owner gives a command while the engine decides cancels of its own. Only what the command
/// asked for has its id.
#[test]
fn a_cancel_that_the_owner_did_not_ask_for_does_not_carry_the_owners_command() {
    let (mut desk, [first, second, third]) = two_wanted_dead_of_three();
    for order_id in [first, second] {
        let step = desk.step(said(order_id, ReportedStatus::Working, 0));
        desk.step(What::Withdraw {
            record: step.records[1].event_id,
            reason: reason(),
        });
    }
    desk.now += RUNG_INTERVAL;
    let command = of_the_owner();
    desk.command = Some(command);
    let step = desk.wants_dead(third, CancelCause::Owner);
    let causes = step.records.iter().map(|record| record.causation_id);
    let causes: Vec<_> = causes.collect();
    assert_eq!(causes, [None, None, Some(command.id.into())]);
    let keys = step.records.iter().map(|record| record.idempotency_key);
    let of_the_command: Vec<_> = keys.map(|key| key == command.key).collect();
    assert_eq!(of_the_command, [false, false, true]);
}

#[test]
fn a_cancel_or_a_change_of_an_order_that_is_none_or_has_ended_says_so() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    desk.step(said(order_id, ReportedStatus::Cancelled, 0));
    let other = OrderId::draw(&mut desk.ids, TsNs(START)).unwrap();
    for order_id in [order_id, other] {
        let none = Step {
            refused: Some(Refusal::NoOpenOrder(order_id)),
            ..Step::default()
        };
        assert_eq!(desk.wants_dead(order_id, CancelCause::Owner), none);
        assert_eq!(desk.wants_changed(order_id, 5, 120), none);
    }
}

#[test]
fn a_late_refusal_of_a_cancel_says_nothing_about_the_order() {
    let unknown = OrderState::Unknown(UnknownCause::SubmitUnanswered);
    for state in [
        OrderState::Submitting,
        OrderState::Acked,
        OrderState::Partial,
        OrderState::ReplacePending,
        unknown,
    ] {
        let (mut desk, order_id) = Desk::with_order(state);
        let refused = said(order_id, ReportedStatus::CancelRefused, 0);
        assert_eq!(desk.step(refused), Step::default());
        assert_eq!(desk.state(order_id), state);
    }
}
