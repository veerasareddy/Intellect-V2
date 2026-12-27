//! A change of an order that works: until the venue has settled it, both quantities count.

use super::back::ended_orders;
use super::*;
use intellect_core::event::{OrderReplaceRequested, OrderReplaced};
use intellect_core::trading_types::VenueText;

/// An entry of 10 at 1.20 whose change to 5 at 1.10 is on its way.
fn a_decrease() -> (Desk, OrderId) {
    Desk::with_order(OrderState::ReplacePending)
}

const fn smaller() -> (Side, u32, i64) {
    (Side::Buy, 5, 110)
}

/// A sell of 5 at 1.60 that works. An entry gets no more contracts, but a sell can.
fn a_sell() -> (Desk, OrderId) {
    let mut desk = Desk::new();
    let (order_id, record) = desk.protect(5);
    desk.step(What::Release(record));
    desk.step(said(order_id, ReportedStatus::Working, 0));
    (desk, order_id)
}

/// The same sell, whose change to 8 at 1.60 is on its way.
fn an_increase() -> (Desk, OrderId) {
    let (mut desk, order_id) = a_sell();
    desk.change(order_id, 8, 160);
    (desk, order_id)
}

/// Lets the time of the change run out, and the venue show the order with its old terms.
fn leave_unsettled(desk: &mut Desk, order_id: OrderId) {
    desk.wait(ACK_TIMEOUT);
    desk.step(answered(order_id, ReportedStatus::Working, 0));
    let state = desk.state(order_id);
    assert!(
        matches!(state, OrderState::Acked | OrderState::Partial),
        "{state:?}"
    );
}

/// The states in which a change can be open: on its way, unsettled, and with a cancel after it.
fn in_every_state(start: fn() -> (Desk, OrderId), check: impl Fn(Desk, OrderId, OrderState)) {
    let (desk, order_id) = start();
    check(desk, order_id, OrderState::ReplacePending);
    let (mut desk, order_id) = start();
    leave_unsettled(&mut desk, order_id);
    check(desk, order_id, OrderState::Acked);
    let (mut desk, order_id) = start();
    leave_unsettled(&mut desk, order_id);
    desk.cancel(order_id);
    check(desk, order_id, OrderState::CancelPending);
}

fn working(state: OrderState) -> WorkingState {
    match state {
        OrderState::CancelPending => WorkingState::CancelPending,
        _ => WorkingState::Acked,
    }
}

fn unanswered() -> Reason {
    let venue = EvidenceValue::Text("IBKR".to_owned());
    Reason::new(ReasonCode::ChangeUnanswered, [("venue", venue)])
}

fn send_a_change(from: OrderState) {
    let (mut desk, order_id) = Desk::with_order(from);
    let sums = desk.sums(order_id);
    let step = desk.wants_changed(order_id, 5, 110);
    let record = record_of(&step);
    let new = terms(Side::Buy, 5, 110);
    let requested = Event::OrderReplaceRequested(OrderReplaceRequested {
        order_id,
        terms: new,
        mark: None,
        reservation: usd(sums.2),
        adds_exposure: Some(false),
    });
    assert_eq!(only_records(&step), [requested]);
    assert_eq!(desk.state(order_id), from);

    let step = desk.step(What::Release(record));
    assert_eq!((&step.records, &step.queries), (&vec![], &vec![]));
    let [
        VenueCommand::Replace {
            order,
            contract,
            terms,
        },
    ] = step.commands.as_slice()
    else {
        panic!("{step:?}");
    };
    let order = order.clone();
    let asked = VenueQuery::Order { no: NO, order };
    assert_eq!(asked_for(order_id, 1, &[]), asked);
    assert_eq!(contract.contract_id, CONTRACT.parse().unwrap());
    assert_eq!(*terms, new);
    assert_eq!(desk.state(order_id), OrderState::ReplacePending);
    // Both quantities can still fill, so the larger one counts.
    assert_eq!(desk.sums(order_id), sums);
    let again = desk.step(What::Release(record));
    assert_eq!(again.commands, []);
}

#[test]
fn t_fsm_036_a_change_of_a_working_order_waits_for_the_venue() {
    send_a_change(OrderState::Acked);
}

#[test]
fn t_fsm_245_a_change_of_a_partly_filled_order_keeps_what_has_filled() {
    send_a_change(OrderState::Partial);
}

#[test]
fn a_change_of_a_sell_has_its_mark_and_counts_from_its_record_on() {
    let (mut desk, order_id) = a_sell();
    let step = desk.wants_changed(order_id, 8, 160);
    let requested = Event::OrderReplaceRequested(OrderReplaceRequested {
        order_id,
        terms: terms(Side::Sell, 8, 160),
        mark: Some(OrderMark::FillProtection),
        reservation: usd(0),
        adds_exposure: Some(false),
    });
    assert_eq!(only_records(&step), [requested]);
    assert_eq!(desk.sums(order_id), (0, 8, 0));
    // What has not left is not at the venue: the order is complete with its old quantity.
    let step_of_fill = desk.step(sold("a", 5));
    assert_eq!(step_of_fill.queries, []);
    assert_eq!(desk.state(order_id), OrderState::Filled);
    let late = desk.step(What::Release(record_of(&step)));
    assert_eq!(late.commands, []);
}

#[test]
fn a_change_to_the_terms_in_force_is_none_and_takes_back_one_that_has_not_left() {
    let (mut desk, order_id) = a_sell();
    let nothing = || not_done(Refusal::NothingToChange(order_id));
    assert_eq!(desk.wants_changed(order_id, 5, 160), nothing());
    // Also where the venue could not change the order in place.
    desk.capabilities.replace_mode = ReplaceMode::CancelThenPlace;
    assert_eq!(desk.wants_changed(order_id, 5, 160), nothing());
    desk.capabilities.replace_mode = ReplaceMode::AtomicAmend;

    let record = record_of(&desk.wants_changed(order_id, 10, 160));
    let step = desk.wants_changed(order_id, 5, 160);
    assert_eq!(step, only_asks(vec![asked_for(order_id, 1, &[])]));
    assert_eq!(desk.sums(order_id), (0, 5, 0));
    assert_eq!(desk.step(What::Release(record)).commands, []);

    // While a change is open these are the old terms, and a way back to them.
    let (mut desk, order_id) = an_increase();
    leave_unsettled(&mut desk, order_id);
    let step = desk.wants_changed(order_id, 5, 160);
    assert_eq!(step, not_done(Refusal::NotInPlace(order_id)));
}

/// A message about them can be an old one, and it would be taken for the answer to the change.
#[test]
fn t_fsm_147_terms_that_the_order_had_before_are_not_reached_in_place() {
    let (mut desk, order_id) = a_sell();
    for (qty, cents) in [(10, 160), (10, 150)] {
        desk.change(order_id, qty, cents);
        let new = terms(Side::Sell, qty, cents);
        desk.step(told(shown(order_id, ReportSource::Stream, new, 0)));
        assert_eq!(desk.sums(order_id), (0, 10, 0));
    }
    for (qty, cents) in [(5, 160), (10, 160)] {
        let step = desk.wants_changed(order_id, qty, cents);
        assert_eq!(step, not_done(Refusal::NotInPlace(order_id)));
        // Nor does such a message lower the count.
        for source in [ReportSource::Stream, ReportSource::Query] {
            let old = shown(order_id, source, terms(Side::Sell, qty, cents), 0);
            assert_eq!(desk.step(told(old)), Step::default());
        }
    }
    // Each half alone was there before, and together they are new.
    assert_eq!(desk.wants_changed(order_id, 5, 150).refused, None);
}

/// The refusal can come twice, and it would be taken for that of the next change.
#[test]
fn t_fsm_147_after_a_refused_change_no_other_is_made_in_place() {
    let (mut desk, order_id) = a_sell();
    desk.change(order_id, 10, 150);
    desk.step(refused(order_id, None, 0));
    for (qty, cents) in [(10, 160), (10, 150), (4, 160)] {
        let step = desk.wants_changed(order_id, qty, cents);
        assert_eq!(step, not_done(Refusal::NotInPlace(order_id)));
    }
    let step = desk.wants_changed(order_id, 5, 160);
    assert_eq!(step, not_done(Refusal::NothingToChange(order_id)));
    assert_eq!(desk.step(refused(order_id, None, 0)), Step::default());
}

/// The owner can change an order at the broker itself, and a report can be older than the last
/// change. Either way too much may count and never too little.
#[test]
fn a_report_with_more_contracts_than_count_raises_the_count_at_once() {
    let more = terms(Side::Buy, 20, 130);
    for state in [
        OrderState::Submitting,
        OrderState::Acked,
        OrderState::Partial,
        OrderState::CancelPending,
        OrderState::ReplacePending,
    ] {
        for source in [ReportSource::Stream, ReportSource::Query] {
            let (mut desk, order_id) = Desk::with_order(state);
            let filled = desk.sums(order_id).0;
            let step = desk.step(told(shown(order_id, source, more, 0)));
            let outcome = match state {
                OrderState::Partial => AckOutcome::Works(WorkingState::Partial),
                OrderState::ReplacePending => AckOutcome::ChangeUnsettled {
                    state: WorkingState::Acked,
                    reason: unanswered(),
                },
                _ => AckOutcome::Works(working(state)),
            };
            let expected = [acked(&desk, order_id, outcome, more)];
            assert_eq!(only_records(&step), expected);
            let open = 20 - filled;
            let sums = (filled, open, 24 * i128::from(open));
            assert_eq!(desk.sums(order_id), sums);

            // No report lowers it again, and one is enough.
            for (qty, cents) in [(20, 130), (10, 120), (19, 130)] {
                let shown = shown(order_id, source, terms(Side::Buy, qty, cents), 0);
                assert_eq!(desk.step(told(shown)), Step::default());
            }
            // The terms that it had before are old ones from then on.
            if matches!(state, OrderState::Acked) {
                let step = desk.wants_changed(order_id, 10, 120);
                assert_eq!(step, not_done(Refusal::NotInPlace(order_id)));
            }
            // A cancel on its way keeps its time.
            let is_cancel = state == OrderState::CancelPending;
            let asked = desk.wait(ACK_TIMEOUT).queries.len();
            assert_eq!(asked, usize::from(is_cancel), "{state:?}");
        }
    }
}

#[test]
fn a_report_with_more_contracts_and_no_price_raises_the_count_too() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    let mut report = shown(order_id, ReportSource::Stream, terms(Side::Buy, 11, 1), 0);
    report.terms.iter_mut().for_each(|terms| terms.price = None);
    let step = desk.step(told(report));
    let works = AckOutcome::Works(WorkingState::Acked);
    let raised = terms(Side::Buy, 11, 120);
    let expected = [acked(&desk, order_id, works, raised)];
    assert_eq!(only_records(&step), expected);
    assert_eq!(desk.sums(order_id), (0, 11, 264));
}

/// Its refusal can be the only word that shows them.
#[test]
fn t_fsm_249_a_refused_cancel_that_shows_more_contracts_raises_the_count() {
    let refused = |order_id, qty| {
        told(OrderReport {
            status: ReportedStatus::CancelRefused,
            ..shown(
                order_id,
                ReportSource::Stream,
                terms(Side::Sell, qty, 160),
                0,
            )
        })
    };
    let (mut desk, order_id) = a_sell();
    desk.cancel(order_id);
    let step = desk.step(refused(order_id, 8));
    let outcome = AckOutcome::Works(WorkingState::CancelPending);
    let more = terms(Side::Sell, 8, 160);
    assert_eq!(events(&step), [acked(&desk, order_id, outcome, more)]);
    assert_eq!(step.queries, [asked_for(order_id, 1, &[])]);
    assert_eq!(desk.sums(order_id), (0, 8, 0));
    assert_eq!(desk.step(refused(order_id, 8)), Step::default());
    desk.step(sold("a", 5));
    assert_eq!(desk.state(order_id), OrderState::CancelPending);
    assert_eq!(desk.sums(order_id), (5, 3, 0));

    // It says nothing about a change that is open.
    in_every_state(an_increase, |mut desk, order_id, state| {
        let step = desk.step(refused(order_id, 10));
        let outcome = AckOutcome::ChangeUnsettled {
            state: working(state),
            reason: unanswered(),
        };
        let more = terms(Side::Sell, 10, 160);
        assert_eq!(events(&step), [acked(&desk, order_id, outcome, more)]);
        assert_eq!(desk.sums(order_id), (0, 10, 0));
    });
}

/// A refused change, and the sell of `qty` contracts at 1.60 that works all the same.
fn refused_and_shown(order_id: OrderId, qty: u32, filled: i64) -> What {
    let shown = shown(
        order_id,
        ReportSource::Stream,
        terms(Side::Sell, qty, 160),
        filled,
    );
    told(OrderReport {
        status: ReportedStatus::ChangeRefused,
        ..shown
    })
}

/// It can come late or twice, and what it shows counts all the same.
#[test]
fn a_refusal_that_no_change_waits_for_raises_the_count_too() {
    for cancelled in [false, true] {
        let (mut desk, order_id) = a_sell();
        if cancelled {
            desk.cancel(order_id);
        }
        let state = desk.state(order_id);
        let step = desk.step(refused_and_shown(order_id, 8, 0));
        let outcome = AckOutcome::Works(working(state));
        let more = terms(Side::Sell, 8, 160);
        assert_eq!(only_records(&step), [acked(&desk, order_id, outcome, more)]);
        assert_eq!(desk.state(order_id), state);
        assert_eq!(desk.sums(order_id), (0, 8, 0));
        for qty in [8, 5] {
            let again = refused_and_shown(order_id, qty, 0);
            assert_eq!(desk.step(again), Step::default());
        }
        desk.step(sold("a", 5));
        assert_eq!(desk.sums(order_id), (5, 3, 0));
    }
}

/// When more is in force than has filled, that was not all, and the refusal is the answer.
#[test]
fn t_fsm_306_a_refusal_after_the_old_quantity_has_filled_raises_the_count_first() {
    in_every_state(an_increase, |mut desk, order_id, state| {
        desk.step(sold("a", 5));
        assert_eq!(desk.sums(order_id), (5, 3, 0));
        let part = match state {
            OrderState::CancelPending => WorkingState::CancelPending,
            _ => WorkingState::Partial,
        };
        let mut more = desk.copy();
        let step = more.step(refused_and_shown(order_id, 10, 5));
        let text = |text: &str| EvidenceValue::Text(text.to_owned());
        let evidence = [("venue", text("IBKR")), ("venue_code", text("none"))];
        let outcome = AckOutcome::ChangeRefused {
            state: part,
            reason: Reason::new(ReasonCode::ChangeRefused, evidence),
            venue_text: None,
        };
        let in_force = terms(Side::Sell, 10, 160);
        let expected = [acked(&more, order_id, outcome, in_force)];
        assert_eq!(only_records(&step), expected);
        assert_eq!(more.state(order_id), OrderState::from(part));
        assert_eq!(more.sums(order_id), (5, 5, 0));

        // More than was in force, and it has filled too: the question stays.
        desk.step(sold("b", 2));
        let step = desk.step(refused_and_shown(order_id, 6, 7));
        let outcome = AckOutcome::ChangeUnsettled {
            state: part,
            reason: unanswered(),
        };
        let in_force = terms(Side::Sell, 6, 160);
        let expected = [acked(&desk, order_id, outcome, in_force)];
        assert_eq!(events(&step), expected);
        assert_eq!(step.queries, [asked_for(order_id, 1, &[])]);
        assert_eq!(desk.sums(order_id), (7, 1, 0));
    });
}

/// The old quantity, the one that was asked for and the one that the venue shows.
#[test]
fn the_largest_of_three_quantities_counts_until_the_change_is_settled() {
    for (qty, counts) in [(6, 8), (8, 8), (9, 9)] {
        in_every_state(an_increase, |mut desk, order_id, state| {
            let more = terms(Side::Sell, qty, 170);
            let step = desk.step(told(shown(order_id, ReportSource::Stream, more, 0)));
            let outcome = AckOutcome::ChangeUnsettled {
                state: working(state),
                reason: unanswered(),
            };
            let expected = [acked(&desk, order_id, outcome, more)];
            assert_eq!(only_records(&step), expected);
            assert_eq!(desk.sums(order_id), (0, counts, 0));

            // What was refused no longer counts, and what was shown does.
            desk.step(refused(order_id, None, 0));
            assert_eq!(desk.sums(order_id), (0, qty, 0));
        });
    }
}

/// The change can still be confirmed, and that lowers the count.
#[test]
fn a_raised_count_ends_with_the_confirmation_of_the_change_and_not_with_its_refusal() {
    let more = terms(Side::Buy, 20, 120);
    in_every_state(a_decrease, |mut desk, order_id, _| {
        desk.step(told(shown(order_id, ReportSource::Stream, more, 0)));
        let mut confirmed = desk.copy();
        let (side, qty, cents) = smaller();
        let new = shown(order_id, ReportSource::Stream, terms(side, qty, cents), 0);
        confirmed.step(told(new));
        assert_eq!(confirmed.sums(order_id), (0, 5, 120));

        desk.step(refused(order_id, None, 0));
        assert_eq!(desk.sums(order_id), (0, 20, 480));
    });
    // The refusal itself can name them.
    in_every_state(a_decrease, |mut desk, order_id, state| {
        let named = OrderReport {
            status: ReportedStatus::ChangeRefused,
            ..shown(order_id, ReportSource::Stream, more, 0)
        };
        let step = desk.step(told(named));
        let [Event::OrderAcked(acked)] = &only_records(&step)[..] else {
            panic!("{step:?}");
        };
        assert_eq!((acked.terms, acked.reservation), (more, usd(480)));
        assert_eq!(desk.sums(order_id), (0, 20, 480));
        assert_eq!(desk.state(order_id), OrderState::from(working(state)));
    });
}

#[test]
fn t_fsm_037_a_confirmed_change_brings_the_new_terms_and_the_new_id() {
    for (part, state) in [(0, WorkingState::Acked), (4, WorkingState::Partial)] {
        let (mut desk, order_id) = a_decrease();
        if part > 0 {
            desk.step(filled("a", part));
        }
        let (side, qty, cents) = smaller();
        let new = terms(side, qty, cents);
        let confirmed = shown(order_id, ReportSource::Stream, new, part);
        let step = desk.step(with_host_ids(confirmed, &["H2"]));
        let left = 5 - u32::try_from(part).unwrap();
        let replaced = Event::OrderReplaced(OrderReplaced {
            order_id,
            state,
            terms: new,
            host_ids: vec![native("H2")],
            reservation: usd(24 * i128::from(left)),
        });
        assert_eq!(only_records(&step), [replaced]);
        assert_eq!(desk.state(order_id), OrderState::from(state));
        let sums = (5 - left, left, 24 * i128::from(left));
        assert_eq!(desk.sums(order_id), sums);

        // It is the same order: the next change is one of these terms.
        let step = desk.wants_changed(order_id, 6, 110);
        assert!(matches!(step.refused, Some(Refusal::Because(_))));
        // The time of the change is over.
        assert_eq!(desk.wait(100 * ACK_TIMEOUT), Step::default());
        desk.step(filled("b", i64::from(left)));
        assert_eq!(desk.state(order_id), OrderState::Filled);
    }
}

#[test]
fn only_a_report_that_names_the_new_terms_confirms_a_change() {
    let (side, qty, cents) = smaller();
    let new = terms(side, qty, cents);
    let named = |change: fn(&mut ReportedTerms)| {
        move |order_id| {
            let mut report = shown(order_id, ReportSource::Stream, new, 0);
            report.terms.iter_mut().for_each(change);
            report
        }
    };
    let reports: [&dyn Fn(OrderId) -> OrderReport; 5] = [
        &|order_id| report(order_id, ReportedStatus::Working, 0),
        &named(|terms| terms.qty = Qty::new(10)),
        &named(|terms| terms.price = Some(OrderPrice::Limit(px(120)))),
        &named(|terms| terms.price = None),
        &named(|terms| terms.price = Some(OrderPrice::Market)),
    ];
    for report in reports {
        let (mut desk, order_id) = a_decrease();
        assert_eq!(desk.step(told(report(order_id))), Step::default());
        assert_eq!(desk.state(order_id), OrderState::ReplacePending);
        assert_eq!(desk.sums(order_id), (0, 10, 240));
    }
}

#[test]
fn t_fsm_232_a_change_without_an_answer_is_asked_for() {
    let (mut desk, order_id) = a_decrease();
    // An order sync decides nothing before that.
    for status in [ReportedStatus::Working, ReportedStatus::NotFound] {
        assert_eq!(desk.step(answered(order_id, status, 0)), Step::default());
    }
    assert_eq!(desk.wait(ACK_TIMEOUT - 1), Step::default());
    let question = Step {
        queries: vec![asked_for(order_id, 1, &[])],
        ..Step::default()
    };
    assert_eq!(desk.wait(1), question);
    assert_eq!(desk.state(order_id), OrderState::ReplacePending);
    assert_eq!(desk.sums(order_id), (0, 10, 240));

    // The new terms work.
    let (side, qty, cents) = smaller();
    let new = shown(order_id, ReportSource::Query, terms(side, qty, cents), 0);
    let mut asked = desk.copy();
    let step = asked.step(told(new));
    assert!(matches!(
        only_records(&step).as_slice(),
        [Event::OrderReplaced(_)]
    ));
    assert_eq!(asked.sums(order_id), (0, 5, 120));

    // It has ended.
    let mut asked = desk.copy();
    asked.step(answered(order_id, ReportedStatus::Cancelled, 0));
    assert_eq!(asked.state(order_id), OrderState::Cancelled);

    // The answer does not name it, or there is none.
    let cause = UnknownCause::ChangeUnanswered;
    let mut asked = desk.copy();
    let step = asked.step(answered(order_id, ReportedStatus::NotFound, 0));
    assert_eq!(events(&step), [unknown(&asked, order_id, cause)]);
    let mut asked = desk.copy();
    assert_eq!(asked.wait(ACK_TIMEOUT - 1), Step::default());
    let step = asked.wait(1);
    assert_eq!(events(&step), [unknown(&asked, order_id, cause)]);
    assert_eq!(asked.state(order_id), OrderState::Unknown(cause));
    assert_eq!(asked.sums(order_id), (0, 10, 240));
    let asks = only_asks(vec![asked_for(order_id, 1, &[])]);
    assert_eq!(asked.wait(100 * ACK_TIMEOUT), asks);
}

#[test]
fn t_fsm_232_the_old_terms_do_not_prove_that_the_change_failed() {
    let (mut desk, order_id) = a_decrease();
    desk.wait(ACK_TIMEOUT);
    let old = terms(Side::Buy, 10, 120);
    let step = desk.step(told(shown(order_id, ReportSource::Query, old, 0)));
    let outcome = AckOutcome::ChangeUnsettled {
        state: WorkingState::Acked,
        reason: unanswered(),
    };
    assert_eq!(only_records(&step), [acked(&desk, order_id, outcome, old)]);
    assert_eq!(desk.state(order_id), OrderState::Acked);
    assert_eq!(desk.sums(order_id), (0, 10, 240));
    // It is not changed in place again (08 §Order).
    let step = desk.wants_changed(order_id, 4, 110);
    let expected = Step {
        refused: Some(Refusal::NotInPlace(order_id)),
        ..Step::default()
    };
    assert_eq!(step, expected);

    let (mut desk, order_id) = an_increase();
    leave_unsettled(&mut desk, order_id);
    assert_eq!(desk.sums(order_id), (0, 8, 0));
}

/// 08 "Two kinds of refusal while a change is pending".
#[test]
fn t_fsm_232_a_message_on_no_list_is_a_reason_to_ask_about_the_change_once() {
    let (mut desk, order_id) = a_decrease();
    desk.now += 1_000 * MS;
    let unlisted = || said(order_id, ReportedStatus::Unlisted, 0);
    let step = desk.step(unlisted());
    let question = Step {
        queries: vec![asked_for(order_id, 1, &[])],
        ..Step::default()
    };
    assert_eq!(step, question);
    assert_eq!(desk.state(order_id), OrderState::ReplacePending);
    assert_eq!(desk.step(unlisted()), Step::default());
    // The time of the venue runs on, as after the question about a refused cancel (T-FSM-249).
    assert_eq!(desk.wait(ACK_TIMEOUT - 1_000 * MS - 1), Step::default());
    let step = desk.wait(1);
    let cause = UnknownCause::ChangeUnanswered;
    assert_eq!(events(&step), [unknown(&desk, order_id, cause)]);
}

fn refused(order_id: OrderId, code: Option<&str>, filled: i64) -> What {
    told(OrderReport {
        venue_code: code.map(str::to_owned),
        venue_text: Some(VenueText("cannot modify".to_owned())),
        ..report(order_id, ReportedStatus::ChangeRefused, filled)
    })
}

#[test]
fn t_fsm_038_a_refused_change_leaves_the_old_terms_and_says_why() {
    in_every_state(a_decrease, |mut desk, order_id, state| {
        for (code, named) in [(Some("201"), "201"), (None, "none")] {
            let mut desk = desk.copy();
            let step = desk.step(refused(order_id, code, 0));
            let text = |text: &str| EvidenceValue::Text(text.to_owned());
            let evidence = [("venue", text("IBKR")), ("venue_code", text(named))];
            let outcome = AckOutcome::ChangeRefused {
                state: working(state),
                reason: Reason::new(ReasonCode::ChangeRefused, evidence),
                venue_text: Some(VenueText("cannot modify".to_owned())),
            };
            let old = terms(Side::Buy, 10, 120);
            assert_eq!(only_records(&step), [acked(&desk, order_id, outcome, old)]);
            assert_eq!(desk.state(order_id), OrderState::from(working(state)));
            assert_eq!(desk.sums(order_id), (0, 10, 240));
            // It can never take effect, so the old quantity completes the order.
            assert_eq!(desk.step(refused(order_id, code, 0)), Step::default());
            desk.step(filled("a", 10));
            assert_eq!(desk.state(order_id), OrderState::Filled);
        }
        // A part had filled, more than the smaller total.
        desk.step(filled("a", 6));
        desk.step(refused(order_id, None, 6));
        let expected = match state {
            OrderState::CancelPending => state,
            _ => OrderState::Partial,
        };
        assert_eq!(desk.state(order_id), expected);
        assert_eq!(desk.sums(order_id), (6, 4, 96));
    });
}

#[test]
fn t_fsm_038_a_refused_increase_no_longer_counts() {
    in_every_state(an_increase, |mut desk, order_id, _| {
        assert_eq!(desk.sums(order_id), (0, 8, 0));
        desk.step(refused(order_id, None, 0));
        assert_eq!(desk.sums(order_id), (0, 5, 0));
        desk.step(sold("a", 5));
        assert_eq!(desk.state(order_id), OrderState::Filled);
    });
}

/// Its time was over, and it says the same as in time. After the venue has said that the order has
/// ended, it says nothing any more.
#[test]
fn t_fsm_038_a_refusal_that_comes_late_settles_the_change_too() {
    let (mut desk, order_id) = an_increase();
    for _ in 0..2 {
        desk.wait(ACK_TIMEOUT);
    }
    let cause = UnknownCause::ChangeUnanswered;
    assert_eq!(desk.state(order_id), OrderState::Unknown(cause));
    assert_eq!(desk.sums(order_id), (0, 8, 0));
    let mut ended = desk.copy();
    desk.step(refused(order_id, None, 0));
    assert_eq!(desk.state(order_id), OrderState::Acked);
    assert_eq!(desk.sums(order_id), (0, 5, 0));

    ended.step(said(order_id, ReportedStatus::Cancelled, 2));
    let missing = OrderState::Unknown(UnknownCause::ExecutionsMissing);
    assert_eq!(ended.state(order_id), missing);
    ended.step(refused(order_id, None, 0));
    assert_eq!(ended.state(order_id), missing);
    assert_eq!(ended.sums(order_id), (0, 8, 0));
}

#[test]
fn t_fsm_146_a_fill_before_the_answer_counts_against_the_larger_quantity() {
    let (mut desk, order_id) = a_decrease();
    let step = desk.step(filled("a", 4));
    assert_eq!((events(&step).len(), &step.queries), (1, &vec![]));
    assert_eq!(desk.state(order_id), OrderState::ReplacePending);
    assert_eq!(desk.sums(order_id), (4, 6, 144));
    // The time of the change runs on.
    assert_eq!(desk.wait(ACK_TIMEOUT).queries.len(), 1);

    let (mut desk, order_id) = an_increase();
    desk.step(sold("a", 4));
    assert_eq!(desk.state(order_id), OrderState::ReplacePending);
    assert_eq!(desk.sums(order_id), (4, 4, 0));
}

#[test]
fn t_fsm_246_an_order_can_fill_completely_before_the_answer() {
    in_every_state(a_decrease, |mut desk, order_id, _| {
        let step = desk.step(filled("a", 10));
        assert_eq!(step.queries, []);
        assert_eq!(events(&step).last(), Some(&released(order_id)));
        assert_eq!(desk.state(order_id), OrderState::Filled);
        assert_eq!(desk.sums(order_id), (10, 0, 0));
    });
    in_every_state(an_increase, |mut desk, order_id, _| {
        desk.step(sold("a", 8));
        assert_eq!(desk.state(order_id), OrderState::Filled);
    });
}

fn over(order_id: OrderId, counted: Option<i64>) -> What {
    told(OrderReport {
        filled: counted.map(Qty::new),
        ..report(order_id, ReportedStatus::Filled, 0)
    })
}

#[test]
fn t_fsm_306_an_open_increase_does_not_end_an_order_before_the_venue_says_so() {
    in_every_state(an_increase, |mut desk, order_id, state| {
        assert_eq!(desk.step(sold("a", 4)).queries, []);
        let step = desk.step(sold("b", 1));
        // The old quantity has filled: the order is asked for at once.
        assert_eq!(step.queries, [asked_for(order_id, 1, &[])]);
        assert_eq!(desk.sums(order_id), (5, 3, 0));
        assert!(desk.state(order_id) != OrderState::Filled);

        // An execution can be missing still.
        for counted in [Some(6), None] {
            let mut missing = desk.copy();
            let step = missing.step(over(order_id, counted));
            assert_eq!(step.queries, [history()]);
            let cause = UnknownCause::ExecutionsMissing;
            assert_eq!(missing.state(order_id), OrderState::Unknown(cause));
            assert_eq!(missing.sums(order_id), (5, 3, 0));
        }

        // A refusal asks the same question, because it does not end the order by itself.
        let step = desk.step(refused(order_id, None, 5));
        assert_eq!(events(&step), []);
        assert_eq!(step.queries, [asked_for(order_id, 1, &[])]);
        assert_eq!(desk.sums(order_id), (5, 3, 0), "{state:?}");

        let step = desk.step(over(order_id, Some(5)));
        let never = AckOutcome::IncreaseNeverTookEffect;
        let old = terms(Side::Sell, 5, 160);
        let expected = [acked(&desk, order_id, never, old), released(order_id)];
        assert_eq!(only_records(&step), expected);
        assert_eq!(desk.state(order_id), OrderState::Filled);
        assert_eq!(desk.sums(order_id), (5, 0, 0));
    });
}

/// More than the old quantity filled, so the increase did take effect, and what the venue says
/// has no explanation. The order goes on counting.
#[test]
fn an_increase_of_which_a_part_filled_is_not_said_never_to_have_been() {
    let (mut desk, order_id) = an_increase();
    desk.step(sold("a", 6));
    let step = desk.step(over(order_id, Some(6)));
    let cause = UnknownCause::ExecutionsMissing;
    let expected = lost(&desk, order_id, cause, 5);
    assert_eq!(events(&step), [Event::OrderUnknown(expected)]);
    assert_eq!(desk.sums(order_id), (6, 2, 0));
}

/// A correction can bring the ledger to the old quantity as an execution can.
#[test]
fn t_fsm_306_a_correction_up_to_the_old_quantity_leads_to_the_question_too() {
    let (mut desk, order_id) = an_increase();
    assert_eq!(desk.step(sold("a", 4)).queries, []);
    let seq = NonZeroU32::new(2).unwrap();
    let more = ExecutionReport {
        key: ExecKey::new(ACCOUNT.parse().unwrap(), "a", seq).unwrap(),
        side: Side::Sell,
        ..execution("a", 5)
    };
    let step = desk.step(heard(VenueReport::Execution(more)));
    assert_eq!(step.queries, [asked_for(order_id, 1, &[])]);
    assert_eq!(desk.sums(order_id), (5, 3, 0));
}

#[test]
fn t_fsm_361_a_smaller_total_that_has_filled_ends_the_order_when_the_venue_has_it() {
    let (side, qty, cents) = smaller();
    let new = terms(side, qty, cents);
    for filled_qty in [5, 6] {
        in_every_state(a_decrease, |mut desk, order_id, _| {
            let step = desk.step(filled("a", filled_qty));
            // By itself that proves nothing: 10 can still be in force. The order is asked for.
            assert_eq!(step.queries, [asked_for(order_id, 1, &[])]);
            assert!(desk.state(order_id) != OrderState::Filled);
            assert!(desk.sums(order_id).1 > 0);

            for says in [
                told(shown(order_id, ReportSource::Stream, new, filled_qty)),
                told(shown(order_id, ReportSource::Query, new, filled_qty)),
                over(order_id, Some(filled_qty)),
            ] {
                let mut desk = desk.copy();
                let step = desk.step(says);
                let outcome = AckOutcome::SmallerTotalFilled;
                let expected = [acked(&desk, order_id, outcome, new), released(order_id)];
                assert_eq!(only_records(&step), expected);
                assert_eq!(desk.state(order_id), OrderState::Filled);
                assert_eq!(desk.sums(order_id).1, 0);
            }
        });
    }
}

#[test]
fn t_fsm_361_nothing_ends_while_the_venue_counts_more_than_the_ledger() {
    let (side, qty, cents) = smaller();
    let new = terms(side, qty, cents);
    in_every_state(a_decrease, |mut desk, order_id, _| {
        desk.step(filled("a", 5));
        let (state, sums) = (desk.state(order_id), desk.sums(order_id));
        let more = shown(order_id, ReportSource::Stream, new, 6);
        let uncounted = OrderReport {
            filled: None,
            ..more.clone()
        };
        // One question is enough until its answer comes.
        for (report, asks) in [(more, vec![history()]), (uncounted, vec![])] {
            assert_eq!(desk.step(told(report)), only_asks(asks));
            assert_eq!(desk.state(order_id), state);
            assert_eq!(desk.sums(order_id), sums);
        }
        // The missing execution comes, the order is asked for again, and the answer ends it.
        let step = desk.step(filled("b", 1));
        assert_eq!(step.queries.len(), 1);
        desk.step(told(shown(order_id, ReportSource::Query, new, 6)));
        assert_eq!(desk.state(order_id), OrderState::Filled);
    });
}

/// The venue had filled more than the smaller total before it took the change, and the ledger does
/// not know that yet. All of it will still come, so the new total is less than what can come.
#[test]
fn t_fsm_361_a_confirmed_total_below_the_count_of_the_venue_does_not_lower_what_is_open() {
    let (side, qty, cents) = smaller();
    let new = terms(side, qty, cents);
    in_every_state(a_decrease, |mut desk, order_id, state| {
        let confirmed = |counted: Option<i64>| {
            told(OrderReport {
                filled: counted.map(Qty::new),
                ..shown(order_id, ReportSource::Stream, new, 0)
            })
        };
        for (counted, asks) in [(Some(6), vec![history()]), (None, vec![])] {
            assert_eq!(desk.step(confirmed(counted)), only_asks(asks));
            assert_eq!(desk.state(order_id), state);
            assert_eq!(desk.sums(order_id), (0, 10, 240));
        }
        // As many as the new total are no more than it.
        desk.step(confirmed(Some(5)));
        assert_eq!(desk.sums(order_id), (0, 5, 120));
    });
    // An increase leaves room for all that can come.
    let (mut desk, order_id) = an_increase();
    let new = terms(Side::Sell, 8, 160);
    desk.step(told(OrderReport {
        filled: None,
        ..shown(order_id, ReportSource::Stream, new, 0)
    }));
    assert_eq!(desk.state(order_id), OrderState::Acked);
}

/// Silence about a change whose smaller total has filled is a silence like any other.
#[test]
fn t_fsm_361_a_venue_that_answers_with_a_missing_execution_only_gets_no_endless_time() {
    let (mut desk, order_id) = a_decrease();
    desk.step(filled("a", 5));
    let (side, qty, cents) = smaller();
    let more = || shown(order_id, ReportSource::Query, terms(side, qty, cents), 6);
    desk.step(told(more()));
    assert_eq!(desk.wait(ACK_TIMEOUT - 1), Step::default());
    desk.step(told(more()));
    // A further fill is a reason to ask again, and no reason to wait longer.
    let step = desk.step(filled("b", 1));
    assert_eq!(step.queries, [asked_for(order_id, 1, &[])]);
    desk.wait(1);
    let cause = UnknownCause::ChangeUnanswered;
    assert_eq!(desk.state(order_id), OrderState::Unknown(cause));
}

/// 08 §Order: the terms that the venue names are taken over, and the state stands.
#[test]
fn a_late_confirmation_of_an_unsettled_change_brings_its_terms() {
    let (side, qty, cents) = smaller();
    let new = terms(side, qty, cents);
    for source in [ReportSource::Stream, ReportSource::Query] {
        in_every_state(a_decrease, |mut desk, order_id, state| {
            let step = desk.step(told(shown(order_id, source, new, 0)));
            let replaced = Event::OrderReplaced(OrderReplaced {
                order_id,
                state: working(state),
                terms: new,
                host_ids: vec![],
                reservation: usd(120),
            });
            assert_eq!(only_records(&step), [replaced]);
            assert_eq!(desk.state(order_id), OrderState::from(working(state)));
            assert_eq!(desk.sums(order_id), (0, 5, 120));
        });
    }
}

#[test]
fn t_fsm_249_a_refused_cancel_leaves_an_unsettled_change_unsettled() {
    let refused_cancel = || {
        let (mut desk, order_id) = a_decrease();
        leave_unsettled(&mut desk, order_id);
        desk.cancel(order_id);
        desk.step(said(order_id, ReportedStatus::CancelRefused, 0));
        (desk, order_id)
    };
    let (mut desk, order_id) = refused_cancel();
    let step = desk.step(answered(order_id, ReportedStatus::Working, 0));
    let outcome = AckOutcome::ChangeUnsettled {
        state: WorkingState::Acked,
        reason: unanswered(),
    };
    let old = terms(Side::Buy, 10, 120);
    assert_eq!(events(&step), [acked(&desk, order_id, outcome, old)]);
    assert_eq!(desk.sums(order_id), (0, 10, 240));

    // The same answer can show that the change took effect. It settles the cancel too.
    let (mut desk, order_id) = refused_cancel();
    let (side, qty, cents) = smaller();
    let new = terms(side, qty, cents);
    desk.step(told(shown(order_id, ReportSource::Query, new, 0)));
    assert_eq!(desk.state(order_id), OrderState::Acked);
    assert_eq!(desk.sums(order_id), (0, 5, 120));

    // A late refusal of the change does not answer the question about the cancel.
    let (mut desk, order_id) = refused_cancel();
    desk.step(refused(order_id, None, 0));
    assert_eq!(desk.state(order_id), OrderState::CancelPending);
    desk.step(answered(order_id, ReportedStatus::Working, 0));
    assert_eq!(desk.state(order_id), OrderState::Acked);
}

#[test]
fn t_fsm_252_a_change_that_never_left_changes_nothing() {
    let (mut desk, order_id) = a_sell();
    let step = desk.wants_changed(order_id, 8, 160);
    let record = record_of(&step);
    let step = desk.step(What::Withdraw {
        record,
        reason: reason(),
    });
    let question = Step {
        queries: vec![asked_for(order_id, 1, &[])],
        ..Step::default()
    };
    assert_eq!(step, question);
    assert_eq!(desk.state(order_id), OrderState::Acked);
    assert_eq!(desk.sums(order_id), (0, 5, 0));
    let step = desk.step(answered(order_id, ReportedStatus::Working, 0));
    let works = AckOutcome::Works(WorkingState::Acked);
    let old = terms(Side::Sell, 5, 160);
    assert_eq!(only_records(&step), [acked(&desk, order_id, works, old)]);
    assert_eq!(desk.step(What::Release(record)).commands, []);
    // The venue has never heard of these terms, so they can be asked for again.
    assert_eq!(desk.wants_changed(order_id, 8, 160).refused, None);
}

/// The question after a withdrawal has one answer, whatever that answer shows.
#[test]
fn t_fsm_252_the_answer_can_show_an_earlier_change_and_is_the_only_one() {
    let (mut desk, order_id) = a_decrease();
    leave_unsettled(&mut desk, order_id);
    let record = record_of(&desk.wants_dead(order_id, CancelCause::Owner));
    desk.step(What::Withdraw {
        record,
        reason: reason(),
    });
    let (side, qty, cents) = smaller();
    let new = terms(side, qty, cents);
    let answer = || told(shown(order_id, ReportSource::Query, new, 0));
    let step = desk.step(answer());
    assert!(matches!(only_records(&step)[..], [Event::OrderReplaced(_)]));
    assert_eq!(desk.step(answer()), Step::default());
}

#[test]
fn t_fsm_252_a_newer_change_or_a_cancel_takes_the_place_of_one_that_has_not_left() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    let first = record_of(&desk.wants_changed(order_id, 9, 120));
    let step = desk.wants_changed(order_id, 7, 120);
    assert_eq!(step.queries.len(), 1);
    let second = record_of(&step);
    let step = desk.wants_dead(order_id, CancelCause::Owner);
    assert_eq!(step.queries.len(), 1);
    let cancel = record_of(&step);
    for record in [first, second] {
        assert_eq!(desk.step(What::Release(record)).commands, []);
    }
    let step = desk.step(What::Release(cancel));
    assert!(matches!(
        step.commands.as_slice(),
        [VenueCommand::Cancel { .. }]
    ));
}

/// It waits, which means that whoever wants it asks again when the state changes (08 §Order).
#[test]
fn a_change_is_not_taken_while_the_order_waits_or_somebody_wants_it_dead() {
    let not_now = |order_id| Step {
        refused: Some(Refusal::NotNow(order_id)),
        ..Step::default()
    };
    for state in [
        OrderState::Created,
        OrderState::Submitting,
        OrderState::CancelPending,
        OrderState::ReplacePending,
        OrderState::Unknown(UnknownCause::SubmitUnanswered),
    ] {
        let (mut desk, order_id) = Desk::with_order(state);
        let step = desk.wants_changed(order_id, 3, 110);
        assert_eq!(step, not_now(order_id));
        assert_eq!(desk.state(order_id), state);
    }
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    desk.wants_dead(order_id, CancelCause::Owner);
    let step = desk.wants_changed(order_id, 3, 110);
    assert_eq!(step, not_now(order_id));
}

#[test]
fn a_venue_that_cannot_change_an_order_in_place_is_not_asked_to() {
    for mode in [
        ReplaceMode::BrokerCancelReplace,
        ReplaceMode::CancelThenPlace,
    ] {
        let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
        desk.capabilities.replace_mode = mode;
        let step = desk.wants_changed(order_id, 5, 110);
        let expected = Step {
            refused: Some(Refusal::NotInPlace(order_id)),
            ..Step::default()
        };
        assert_eq!(step, expected);
    }
}

/// ADR-0056, point 2: the smaller quantity and the lower limit are confirmed, and then an old word
/// still names those from before. A change to anything between them asks for more.
#[test]
fn an_old_word_with_more_does_not_make_an_increase_a_decrease() {
    for restarts in [false, true] {
        let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
        desk.change(order_id, 5, 110);
        let new = terms(Side::Buy, 5, 110);
        desk.step(told(shown(order_id, ReportSource::Query, new, 0)));
        assert_eq!(desk.state(order_id), OrderState::Acked);
        let old = terms(Side::Buy, 10, 120);
        desk.step(told(shown(order_id, ReportSource::Stream, old, 0)));
        assert_eq!(desk.sums(order_id).1, 10);
        if restarts {
            desk.restart();
            desk.step(told(shown(order_id, ReportSource::Query, old, 0)));
        }
        for (qty, price) in [(8, 110), (5, 115)] {
            let step = desk.wants_changed(order_id, qty, price);
            let Some(Refusal::Because(reason)) = step.refused else {
                panic!("{qty} at {price}: {step:?}");
            };
            assert_eq!(reason.code, ReasonCode::IntentTermsChanged);
            let allowed = |name| reason.evidence.get(name).cloned();
            let least = (
                Some(EvidenceValue::Integer(5)),
                Some(EvidenceValue::Price(px(110))),
            );
            assert_eq!((allowed("allowed_qty"), allowed("allowed_limit")), least);
        }
        assert_eq!(desk.wants_changed(order_id, 4, 110).refused, None);
    }
}

/// The same for a quantity that only a word of the stream has named. No record has it, so nobody
/// knows it after a restart.
#[test]
fn a_smaller_quantity_that_the_venue_shows_is_the_measure_of_an_increase() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    let less = terms(Side::Buy, 4, 110);
    desk.step(told(shown(order_id, ReportSource::Stream, less, 0)));
    assert_eq!(desk.sums(order_id).1, 10);
    for (qty, price, is_more) in [(5, 110, true), (4, 111, true), (4, 109, false)] {
        let refused = desk.copy().wants_changed(order_id, qty, price).refused;
        let is_refused = matches!(refused, Some(Refusal::Because(_)));
        assert_eq!(is_refused, is_more, "{qty} at {price}");
    }
}

/// 30 §5: more contracts or a higher limit, each by itself.
#[test]
fn a_change_that_would_let_an_entry_cost_more_is_refused() {
    let limit = |cents| OrderPrice::Limit(px(cents));
    let cases = [
        (11, limit(120)),
        (10, limit(121)),
        (5, limit(121)),
        (11, limit(110)),
        (10, OrderPrice::Market),
    ];
    for (asked_qty, price) in cases {
        let (mut desk, order_id) = Desk::with_order(OrderState::Partial);
        let sums = desk.sums(order_id);
        let step = desk.step(What::Change {
            order_id,
            qty: NonZeroU32::new(asked_qty).unwrap(),
            price,
        });
        let asked_limit = match price {
            OrderPrice::Limit(px) => EvidenceValue::Price(px),
            OrderPrice::Market => EvidenceValue::Absent,
        };
        let evidence = [
            ("allowed_qty", EvidenceValue::Integer(10)),
            ("asked_qty", EvidenceValue::Integer(asked_qty.into())),
            ("allowed_limit", EvidenceValue::Price(px(120))),
            ("asked_limit", asked_limit),
        ];
        let reason = Reason::new(ReasonCode::IntentTermsChanged, evidence);
        let expected = Step {
            refused: Some(Refusal::Because(reason)),
            ..Step::default()
        };
        assert_eq!(step, expected);
        assert_eq!(desk.sums(order_id), sums);
    }
    for (qty, cents) in [(10, 119), (9, 120)] {
        let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
        assert_eq!(desk.wants_changed(order_id, qty, cents).refused, None);
    }

    // The cost of an entry at the market price has no bound that a limit could be under.
    let mut at_market = intent(10);
    if let Entry::Manual { ticket, .. } = &mut at_market.entry {
        ticket.price = OrderPrice::Market;
    }
    let mut desk = Desk::new();
    let (order_id, record) = desk.enter(at_market);
    desk.step(What::Release(record));
    desk.step(said(order_id, ReportedStatus::Working, 0));
    let step = desk.wants_changed(order_id, 10, 1);
    assert!(matches!(
        step.refused,
        Some(Refusal::Because(Reason {
            code: ReasonCode::IntentTermsChanged,
            ..
        }))
    ));
    assert_eq!(events(&step), []);
}

/// Nobody asks for an order that has ended, or for its executions, while the venue goes on
/// repeating that end.
fn is_left_alone(mut desk: Desk, order_id: OrderId) {
    let state = desk.state(order_id);
    let filled = desk.sums(order_id).0;
    assert_eq!(desk.sums(order_id).1, 0, "{state:?}");
    desk.open.clear();
    for _ in 0..20 {
        let status = match state {
            OrderState::Filled => ReportedStatus::Filled,
            OrderState::Expired => ReportedStatus::Expired,
            OrderState::NotAccepted => ReportedStatus::NotAccepted,
            _ => ReportedStatus::Cancelled,
        };
        desk.step(said(order_id, status.clone(), filled.into()));
        // The answer takes this question off the list, or an older one that should not be there.
        desk.asks_for(order_id);
        desk.step(answered(order_id, status, filled.into()));
        desk.wait(ACK_TIMEOUT);
    }
    let is_asked = |query: &VenueQuery| !matches!(query, VenueQuery::Positions { .. });
    assert!(!desk.open.iter().any(is_asked), "{state:?}");
    assert_eq!(desk.state(order_id), state);
}

/// Whatever ends the order, and whatever became of its change (T-FSM-306, T-FSM-361).
#[test]
fn nobody_asks_for_an_order_that_has_ended() {
    let ends = [
        ReportedStatus::Filled,
        ReportedStatus::Cancelled,
        ReportedStatus::Expired,
        ReportedStatus::Rejected {
            class: RejectClass::Permanent,
            reason: reason(),
        },
    ];
    for status in &ends {
        let ends_with_five = |mut desk: Desk, order_id: OrderId, side| {
            let five = ExecutionReport {
                side,
                ..execution("a", 5)
            };
            desk.step(heard(VenueReport::Execution(five)));
            desk.asks_for(order_id);
            desk.step(answered(order_id, status.clone(), 5));
            is_left_alone(desk, order_id);
        };
        in_every_state(a_decrease, |desk, order_id, _| {
            ends_with_five(desk, order_id, Side::Buy);
        });
        in_every_state(an_increase, |desk, order_id, _| {
            ends_with_five(desk, order_id, Side::Sell);
        });
        let (desk, order_id) = a_sell();
        ends_with_five(desk, order_id, Side::Sell);
    }
    for (desk, order_id, _) in ended_orders() {
        is_left_alone(desk, order_id);
    }
}

/// The old quantity has filled, and only the venue can say whether that was all. Its answer can be
/// lost, and no other event leads to the question again.
#[test]
fn t_fsm_306_a_change_that_is_open_is_asked_for_until_the_answer_has_come() {
    let question = |order_id| vec![asked_for(order_id, 1, &[])];
    let (mut desk, order_id) = an_increase();
    leave_unsettled(&mut desk, order_id);
    assert_eq!(desk.step(sold("a", 5)).queries, question(order_id));
    assert_eq!(desk.wait(ACK_TIMEOUT - 1), Step::default());
    assert_eq!(desk.wait(1), only_asks(question(order_id)));
    desk.step(over(order_id, Some(5)));
    assert_eq!(desk.state(order_id), OrderState::Filled);
    assert_eq!(desk.wait(ACK_TIMEOUT), Step::default());

    // An answer that shows the order working says neither, so the question goes on.
    let (mut desk, order_id) = an_increase();
    leave_unsettled(&mut desk, order_id);
    desk.step(sold("a", 5));
    for _ in 0..2 {
        desk.step(answered(order_id, ReportedStatus::Working, 5));
        assert_eq!(desk.sums(order_id), (5, 3, 0));
        assert_eq!(desk.wait(ACK_TIMEOUT), only_asks(question(order_id)));
    }

    // The venue has a smaller total in force, and counts an execution that the ledger lacks.
    let (mut desk, order_id) = a_decrease();
    leave_unsettled(&mut desk, order_id);
    let new = || shown(order_id, ReportSource::Query, terms(Side::Buy, 5, 110), 6);
    let both = [history(), asked_for(order_id, 1, &[])];
    desk.asks_for(order_id);
    assert_eq!(desk.step(told(new())), only_asks(vec![history()]));
    for _ in 0..2 {
        desk.open.clear();
        assert_eq!(desk.wait(ACK_TIMEOUT - 1), Step::default());
        assert_eq!(desk.wait(1), only_asks(both.to_vec()));
    }
    assert_eq!(desk.step(told(new())), Step::default());
    desk.step(the_history(vec![execution("a", 6)]));
    desk.step(told(new()));
    assert_eq!(desk.state(order_id), OrderState::Filled);
}
