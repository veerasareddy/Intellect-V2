//! What the venue says about an order, and what its silence means.

use super::*;
use intellect_core::event::{OrderCancelled, OrderExpired, OrderRejected};
use intellect_core::trading_types::VenueText;

const CLASSES: [RejectClass; 3] = [
    RejectClass::Temporary,
    RejectClass::Permanent,
    RejectClass::Unclassified,
];

/// The states of an order that the venue may have.
const LIVE: [OrderState; 5] = [
    OrderState::Submitting,
    OrderState::Acked,
    OrderState::Partial,
    OrderState::CancelPending,
    OrderState::ReplacePending,
];

/// The states that wait for an answer of the venue.
fn waits(state: OrderState) -> bool {
    !matches!(state, OrderState::Acked | OrderState::Partial)
}

#[test]
fn t_fsm_024_an_ack_says_that_the_order_works_and_never_that_it_filled() {
    // An ack by itself, and what the order sync finds.
    for source in [ReportSource::Stream, ReportSource::Query] {
        let (mut desk, order_id) = Desk::with_order(OrderState::Submitting);
        let ack = OrderReport {
            source,
            ..report(order_id, ReportedStatus::Working, 6)
        };
        let step = desk.step(with_host_ids(ack, &["H1", "H2"]));
        let expected = OrderAcked {
            order_id,
            outcome: AckOutcome::Works(WorkingState::Acked),
            terms: terms(Side::Buy, 10, 120),
            host_ids: vec![native("H1"), native("H2")],
            reservation: usd(240),
        };
        assert_eq!(only_records(&step), [Event::OrderAcked(expected)]);
        assert_eq!(desk.state(order_id), OrderState::Acked);
        assert_eq!(desk.sums(order_id), (0, 10, 240));

        // The deadline of the submit is over with it.
        desk.now += ACK_TIMEOUT;
        assert_eq!(desk.step(What::Tick), Step::default());

        // An id stands in one record.
        let end = report(order_id, ReportedStatus::Cancelled, 0);
        let step = desk.step(with_host_ids(end, &["H1", "H3"]));
        let cancelled = OrderCancelled {
            order_id,
            venue_code: None,
            venue_text: None,
            host_ids: vec![native("H3")],
        };
        let cancelled = Event::OrderCancelled(cancelled);
        assert_eq!(only_records(&step), [cancelled, released(order_id)]);
    }
}

#[test]
fn t_fsm_024_the_answer_to_a_query_for_all_orders_is_read_for_each() {
    let mut desk = Desk::new();
    let orders = [10, 10].map(|qty| {
        let (order_id, record) = desk.enter(intent(qty));
        desk.step(What::Release(record));
        order_id
    });
    let step = desk.step(heard(VenueReport::Orders {
        account: ACCOUNT.parse().unwrap(),
        orders: orders
            .map(|order_id| report(order_id, ReportedStatus::Working, 0))
            .to_vec(),
    }));
    assert_eq!(step.records.len(), 2);
    assert_eq!(orders.map(|id| desk.state(id)), [OrderState::Acked; 2]);
}

/// The order can come from the ids alone, and a report of another account is about no order here.
#[test]
fn a_report_is_applied_to_the_order_that_its_ids_name() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Submitting);
    let by_its_number = || OrderReport {
        order_id: None,
        ids: ReportedIds {
            native_order_id: Some(native("1")),
            ..ReportedIds::default()
        },
        ..report(order_id, ReportedStatus::Working, 0)
    };
    let elsewhere = OrderReport {
        account: "ibkr:paper:DU7654321".parse().unwrap(),
        ..by_its_number()
    };
    let unknown = OrderReport {
        ids: ReportedIds::default(),
        ..by_its_number()
    };
    for other in [elsewhere, unknown] {
        let step = desk.step(heard(VenueReport::Order(other)));
        assert_eq!(step, Step::default());
        assert_eq!(desk.state(order_id), OrderState::Submitting);
    }
    desk.step(heard(VenueReport::Order(by_its_number())));
    assert_eq!(desk.state(order_id), OrderState::Acked);
}

#[test]
fn a_late_ack_changes_nothing_and_its_new_id_waits_for_the_next_record() {
    for state in [OrderState::Acked, OrderState::Partial] {
        let (mut desk, order_id) = Desk::with_order(state);
        for host_ids in [&["H1"][..], &["H1", "H2"], &["H2"]] {
            let ack = report(order_id, ReportedStatus::Working, 0);
            assert_eq!(desk.step(with_host_ids(ack, host_ids)), Step::default());
            assert_eq!(desk.state(order_id), state);
        }
        let end = report(order_id, ReportedStatus::Expired, 0);
        let step = desk.step(with_host_ids(end, &["H1", "H3"]));
        let expired = Event::OrderExpired(OrderExpired {
            order_id,
            host_ids: vec![native("H1"), native("H2"), native("H3")],
        });
        assert_eq!(events(&step), [expired, released(order_id)]);
    }
}

#[test]
fn t_fsm_025_a_submit_without_an_answer_is_unknown_and_is_asked_for_and_not_sent_again() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Submitting);
    desk.now += ACK_TIMEOUT - 1;
    assert_eq!(desk.step(What::Tick), Step::default());
    desk.now += 1;
    let step = desk.step(What::Tick);
    let unknown = Event::OrderUnknown(OrderUnknown {
        order_id,
        cause: UnknownCause::SubmitUnanswered,
        owner_acknowledged: false,
        host_ids: vec![],
    });
    assert_eq!(events(&step), [unknown]);
    assert_eq!(step.queries, [asked_for(order_id, 1, &[])]);
    assert_eq!(step.commands, []);
    let state = OrderState::Unknown(UnknownCause::SubmitUnanswered);
    assert_eq!(desk.state(order_id), state);
    assert_eq!(desk.sums(order_id), (0, 10, 240));

    // Silence is no refusal, however long it lasts.
    desk.now += 86_400_000 * MS;
    assert_eq!(desk.step(What::Tick), Step::default());
    assert_eq!(desk.sums(order_id), (0, 10, 240));
}

/// The comparison of 05 §1a finds such an order, and no query can.
#[test]
fn t_fsm_025_a_venue_that_never_got_a_name_for_the_order_is_not_asked_by_one() {
    let nameless = NativeOrderIdentity {
        native_order_id: None,
        client_ref: None,
        ..identity(1)
    };
    let by_mark = NativeOrderIdentity {
        native_order_id: None,
        ..identity(1)
    };
    for (identity, host_ids, asked) in [
        (nameless.clone(), vec![], false),
        (by_mark, vec![], true),
        (nameless, vec!["H1"], true),
    ] {
        let mut desk = Desk::new();
        desk.identity = Some(identity);
        let (order_id, record) = desk.enter(intent(10));
        desk.step(What::Release(record));
        let unlisted = report(order_id, ReportedStatus::Unlisted, 0);
        desk.step(with_host_ids(unlisted, &host_ids));
        desk.now += ACK_TIMEOUT;
        let step = desk.step(What::Tick);
        assert_eq!(step.queries.len(), usize::from(asked), "{step:?}");
        let state = OrderState::Unknown(UnknownCause::SubmitUnanswered);
        assert_eq!(desk.state(order_id), state);
    }
}

fn rejected(class: RejectClass) -> ReportedStatus {
    ReportedStatus::Rejected {
        class,
        reason: reason(),
    }
}

fn reject(from: OrderState, class: RejectClass) {
    let (mut desk, order_id) = Desk::with_order(from);
    let (filled, ..) = desk.sums(order_id);
    let text = VenueText("Order rejected".to_owned());
    let refusal = OrderReport {
        venue_text: Some(text.clone()),
        ..report(order_id, rejected(class), i64::from(filled))
    };
    let step = desk.step(with_host_ids(refusal, &["H1"]));
    let record = Event::OrderRejected(OrderRejected {
        order_id,
        class,
        reason: reason(),
        venue_text: Some(text),
        host_ids: vec![native("H1")],
    });
    assert_eq!(only_records(&step), [record, released(order_id)]);
    assert_eq!(desk.state(order_id), OrderState::Rejected(class));
    assert_eq!(desk.sums(order_id), (filled, 0, 0));
    // Nothing starts again by itself.
    desk.now += ACK_TIMEOUT;
    assert_eq!(desk.step(What::Tick), Step::default());
}

#[test]
fn t_fsm_026_a_rejected_submit_ends_with_the_class_of_its_code() {
    for class in CLASSES {
        reject(OrderState::Submitting, class);
    }
}

#[test]
fn t_fsm_027_a_rejection_after_the_ack_ends_the_order_and_what_filled_stands() {
    for class in CLASSES {
        reject(OrderState::Acked, class);
        reject(OrderState::Partial, class);
        reject(OrderState::CancelPending, class);
        reject(OrderState::ReplacePending, class);
    }
}

#[test]
fn t_fsm_042_the_venue_ends_the_order_with_its_day() {
    for state in LIVE {
        let (mut desk, order_id) = Desk::with_order(state);
        let (filled, ..) = desk.sums(order_id);
        let end = report(order_id, ReportedStatus::Expired, i64::from(filled));
        let step = desk.step(with_host_ids(end, &["H1"]));
        let expired = Event::OrderExpired(OrderExpired {
            order_id,
            host_ids: vec![native("H1")],
        });
        assert_eq!(only_records(&step), [expired, released(order_id)]);
        assert_eq!(desk.state(order_id), OrderState::Expired);
        assert_eq!(desk.sums(order_id), (filled, 0, 0));
    }
}

#[test]
fn t_fsm_247_the_venue_can_cancel_an_order_that_nobody_asked_it_to() {
    for state in LIVE {
        let (mut desk, order_id) = Desk::with_order(state);
        let (filled, ..) = desk.sums(order_id);
        let text = VenueText("Order cancelled by the exchange".to_owned());
        let end = OrderReport {
            venue_code: Some("202".to_owned()),
            venue_text: Some(text.clone()),
            ..report(order_id, ReportedStatus::Cancelled, i64::from(filled))
        };
        let step = desk.step(with_host_ids(end, &["H1"]));
        let cancelled = Event::OrderCancelled(OrderCancelled {
            order_id,
            venue_code: Some("202".to_owned()),
            venue_text: Some(text),
            host_ids: vec![native("H1")],
        });
        assert_eq!(only_records(&step), [cancelled, released(order_id)]);
        assert_eq!(desk.state(order_id), OrderState::Cancelled);
        assert_eq!(desk.sums(order_id), (filled, 0, 0));
    }
}

#[test]
fn t_fsm_253_a_message_on_none_of_the_lists_decides_nothing_and_every_timer_runs_on() {
    // While a change is pending it is a reason to ask (T-FSM-232).
    let others = LIVE
        .into_iter()
        .filter(|state| *state != OrderState::ReplacePending);
    for state in others {
        let (mut desk, order_id) = Desk::with_order(state);
        let sums = desk.sums(order_id);
        desk.now += ACK_TIMEOUT - 1;
        let unlisted = said(order_id, ReportedStatus::Unlisted, 0);
        assert_eq!(desk.step(unlisted), Step::default());
        assert_eq!(desk.state(order_id), state);
        assert_eq!(desk.sums(order_id), sums);
        let step = desk.wait(1);
        assert_eq!(step.queries.len(), usize::from(waits(state)));
    }
}

/// The order can be on its way still, so its deadline asks again.
#[test]
fn a_submitted_order_that_the_sync_does_not_find_goes_on_waiting() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Submitting);
    for status in [
        ReportedStatus::NotFound,
        ReportedStatus::NotAccepted,
        ReportedStatus::CancelRefused,
        ReportedStatus::ChangeRefused,
    ] {
        let step = desk.step(said(order_id, status, 0));
        assert_eq!(step, Step::default());
        assert_eq!(desk.state(order_id), OrderState::Submitting);
    }
    desk.now += ACK_TIMEOUT;
    assert_eq!(desk.step(What::Tick).queries.len(), 1);
}

/// Each way in which a venue says that an order is over.
fn ends() -> [ReportedStatus; 4] {
    [
        ReportedStatus::Filled,
        ReportedStatus::Cancelled,
        rejected(RejectClass::Permanent),
        ReportedStatus::Expired,
    ]
}

#[test]
fn t_fsm_256_an_end_with_more_filled_than_the_ledger_holds_frees_nothing() {
    let unanswered = OrderState::Unknown(UnknownCause::SubmitUnanswered);
    for state in LIVE.into_iter().chain([unanswered]) {
        for end in ends() {
            let (mut desk, order_id) = Desk::with_order(state);
            let sums = desk.sums(order_id);
            desk.now += MS;
            let count = i64::from(sums.0) + 1;
            // A venue that names no count has not said how much is missing (08 §Order).
            for filled in [Some(Qty::new(count)), None] {
                let mut desk_of_case = desk.copy();
                let end = OrderReport {
                    filled,
                    ..report(order_id, end.clone(), 0)
                };
                let step = desk_of_case.step(with_host_ids(end, &["H1"]));
                let unknown = Event::OrderUnknown(OrderUnknown {
                    order_id,
                    cause: UnknownCause::ExecutionsMissing,
                    owner_acknowledged: false,
                    host_ids: vec![native("H1")],
                });
                assert_eq!(events(&step), [unknown]);
                assert_eq!(step.queries, [history()]);
                let missing = OrderState::Unknown(UnknownCause::ExecutionsMissing);
                assert_eq!(desk_of_case.state(order_id), missing);
                assert_eq!(desk_of_case.sums(order_id), sums);
            }
        }
    }
}

#[test]
fn t_fsm_256_a_repeated_end_asks_for_the_history_again_without_a_new_record() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    let end = || said(order_id, ReportedStatus::Cancelled, 4);
    desk.step(end());
    let step = desk.step(end());
    assert_eq!(events(&step), []);
    assert_eq!(step.queries, [history()]);

    // A part of what is missing changes nothing, and the last of it lets the end count.
    desk.step(filled("a", 3));
    let state = OrderState::Unknown(UnknownCause::ExecutionsMissing);
    assert_eq!(desk.state(order_id), state);
    assert_eq!(desk.sums(order_id), (3, 7, 168));
    desk.step(end());
    assert_eq!(desk.state(order_id), state);
    desk.step(filled("b", 1));
    desk.step(end());
    assert_eq!(desk.state(order_id), OrderState::Cancelled);
    assert_eq!(desk.sums(order_id), (4, 0, 0));
}

/// The owner's acknowledgement stands beside the missing execution, and nothing is freed by it.
#[test]
fn t_fsm_256_an_acknowledged_order_stays_acknowledged() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Partial);
    desk.account
        .orders
        .put_into(OrderState::UnknownOwnerAcknowledged);
    let step = desk.step(said(order_id, ReportedStatus::Cancelled, 5));
    let unknown = Event::OrderUnknown(OrderUnknown {
        order_id,
        cause: UnknownCause::ExecutionsMissing,
        owner_acknowledged: true,
        host_ids: vec![],
    });
    assert_eq!(events(&step), [unknown]);
    assert_eq!(step.queries, [history()]);
    assert_eq!(desk.state(order_id), OrderState::UnknownOwnerAcknowledged);
    assert_eq!(desk.sums(order_id), (4, 6, 144));
}

/// The engine counts more than the venue, and nothing says why. So the order goes on counting, and
/// a message is checked with a question.
#[test]
fn a_filled_order_of_which_the_venue_names_less_than_the_terms_is_not_filled() {
    for state in LIVE {
        for (source, asked) in [(ReportSource::Stream, 1), (ReportSource::Query, 0)] {
            let (mut desk, order_id) = Desk::with_order(state);
            let sums = desk.sums(order_id);
            let status = OrderReport {
                source,
                ..report(order_id, ReportedStatus::Filled, i64::from(sums.0))
            };
            let step = desk.step(heard(VenueReport::Order(status)));
            assert_eq!(events(&step), []);
            assert_eq!(step.queries.len(), asked);
            assert_eq!(desk.state(order_id), state);
            assert_eq!(desk.sums(order_id), sums);
        }
    }
}

/// The owner can change an order at the broker itself. What the engine does then is the matter of
/// the reconciliation; the order goes on counting with the terms that the engine gave it.
#[test]
fn other_terms_in_a_report_change_nothing_when_no_change_is_open() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    let smaller = OrderReport {
        terms: Some(ReportedTerms {
            contract: execution("a", 1).contract,
            side: Side::Buy,
            qty: Qty::new(3),
            price: Some(OrderPrice::Limit(px(120))),
            placed_ts: None,
        }),
        ..report(order_id, ReportedStatus::Working, 0)
    };
    let step = desk.step(heard(VenueReport::Order(smaller)));
    assert_eq!(step, Step::default());
    assert_eq!(desk.sums(order_id), (0, 10, 240));
}

#[test]
fn a_lost_connection_changes_no_order_and_stops_no_timer() {
    for state in LIVE {
        let (mut desk, order_id) = Desk::with_order(state);
        for change in [ConnectionChange::Lost, ConnectionChange::SignedIn] {
            let venue = VenueId::Ibkr;
            let report = VenueReport::Connection { venue, change };
            assert_eq!(desk.step(heard(report)), Step::default());
            assert_eq!(desk.state(order_id), state);
        }
        desk.now += ACK_TIMEOUT;
        let timed = usize::from(waits(state));
        assert_eq!(desk.step(What::Tick).queries.len(), timed);
    }
}
