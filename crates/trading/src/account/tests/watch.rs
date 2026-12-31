//! The late-fill watch of an order that the owner has settled with the broker: what ends it, what
//! does not, and what counts after its end (08 §Order).

use super::hold::{among_all, lost_entry, under};
use super::unknown::settled_with_the_broker;
use super::*;

fn resolves(desk: &mut Desk, order_id: OrderId) {
    let resolved = settled_with_the_broker(order_id, "T-1");
    desk.step(What::ResolvedOffPlatform(resolved));
    assert_eq!(desk.state(order_id), OrderState::OffPlatformResolved);
}

/// An entry of 10 whose submit has no answer, under a watch.
fn a_watch() -> (Desk, OrderId) {
    let cause = UnknownCause::SubmitUnanswered;
    let (mut desk, order_id) = Desk::with_order(OrderState::Unknown(cause));
    resolves(&mut desk, order_id);
    (desk, order_id)
}

/// The question for the only order of the desk, which the venue has not named.
fn asks(step: &Step, order_id: OrderId) -> bool {
    step.queries.contains(&asked_for(order_id, 1, &[]))
}

/// T-FSM-140 starts from UNKNOWN alone. Here the last of its proofs comes after the owner has
/// settled the order. It can be the only protection, so shown working it is not cancelled.
#[test]
fn t_fsm_169_a_watch_does_not_end_because_the_order_was_never_accepted() {
    let mut desk = Desk::new();
    let (stop, record) = desk.protect(5);
    desk.step(What::Release(record));
    almost_never_accepted(&mut desk, stop);
    resolves(&mut desk, stop);
    for _ in 0..100 {
        assert_eq!(events(&desk.broker_holds_nothing()), []);
        assert_eq!(events(&desk.wait(ACK_TIMEOUT)), []);
        desk.step(answered(stop, ReportedStatus::NotAccepted, 0));
        desk.step(the_history(vec![]));
    }
    assert_eq!(desk.state(stop), OrderState::OffPlatformResolved);
    assert_eq!(desk.sums(stop), (0, 5, 0));
    let step = desk.step(said(stop, ReportedStatus::Working, 0));
    let works = AckOutcome::Works(WorkingState::Acked);
    let sold = terms(Side::Sell, 5, 160);
    assert_eq!(events(&step), [acked(&desk, stop, works, sold)]);
    assert!(!desk.account.order(stop).unwrap().came_back());
}

/// The order ended with 5 and was corrected to 4. Its watch ends with these 4, so the next
/// execution says that this end was wrong as well.
#[test]
fn t_fsm_312_an_execution_after_the_end_of_a_watch_brings_the_order_back() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    desk.step(filled("a", 5));
    desk.step(said(order_id, ReportedStatus::Cancelled, 5));
    let less = corrected(&execution("a", 5), 2, 4);
    desk.step(heard(VenueReport::Execution(less)));
    resolves(&mut desk, order_id);
    desk.wait(ACK_TIMEOUT);
    desk.step(named_answer(order_id, ReportedStatus::Cancelled, 4));
    assert_eq!(desk.state(order_id), OrderState::Cancelled);
    assert_eq!(desk.sums(order_id), (4, 0, 0));

    let step = desk.step(filled("b", 1));
    assert_eq!(desk.state(order_id), OrderState::Partial);
    assert_eq!(desk.sums(order_id), (5, 5, 120));
    let expected = wanted(order_id, CancelCause::CameBack, false);
    assert_eq!(events(&step).last(), Some(&expected));
}

/// The number that the engine gave is no id of the venue. The watch of an order that never got one
/// stands until its contract has expired (T-FSM-168).
#[test]
fn t_fsm_162_an_answer_with_the_number_of_the_engine_alone_ends_no_watch() {
    let (mut desk, order_id) = a_watch();
    for _ in 0..3 {
        desk.wait(ACK_TIMEOUT);
        let answer = OrderReport {
            answer_to: Some(NO),
            ids: numbered("1"),
            ..report(order_id, ReportedStatus::Cancelled, 0)
        };
        desk.step(told(answer));
        assert_eq!(desk.state(order_id), OrderState::OffPlatformResolved);
        assert_eq!(desk.sums(order_id), (0, 10, 240));
    }
}

/// The end of a watch is no answer to an increase either, so that counts again when a correction
/// takes the end back.
#[test]
fn t_fsm_362_an_increase_counts_again_after_the_end_of_a_watch_too() {
    let mut desk = Desk::new();
    let (order_id, record) = desk.protect(10);
    desk.step(What::Release(record));
    desk.step(said(order_id, ReportedStatus::Working, 0));
    desk.change(order_id, 15, 150);
    desk.step(sold("a", 6));
    // Nobody knows after it what became of the change.
    desk.restart();
    resolves(&mut desk, order_id);
    desk.wait(ACK_TIMEOUT);
    desk.step(named_answer(order_id, ReportedStatus::Cancelled, 6));
    assert_eq!(desk.state(order_id), OrderState::Cancelled);
    assert_eq!(desk.sums(order_id), (6, 0, 0));
    let mut restarted = desk.copy();
    restarted.restart();
    for mut desk in [desk, restarted] {
        let less = ExecutionReport {
            side: Side::Sell,
            ..corrected(&execution("a", 6), 2, 5)
        };
        desk.step(heard(VenueReport::Execution(less)));
        assert_eq!(desk.sums(order_id), (5, 10, 0));
    }
}

/// A correction can be on its way that takes a part of the end back. Until the watch has ended, all
/// that the venue has ever shown can fill.
#[test]
fn t_fsm_362_a_watch_counts_the_most_that_the_venue_has_shown() {
    let cause = UnknownCause::SubmitUnanswered;
    let (mut desk, order_id) = Desk::with_order(OrderState::Unknown(cause));
    let twelve = shown(order_id, ReportSource::Stream, terms(Side::Buy, 12, 120), 0);
    let status = ReportedStatus::Unlisted;
    desk.step(told(OrderReport { status, ..twelve }));
    desk.step(filled("a", 5));
    desk.step(said(order_id, ReportedStatus::Cancelled, 5));
    let less = corrected(&execution("a", 5), 2, 4);
    desk.step(heard(VenueReport::Execution(less)));
    assert_eq!(desk.sums(order_id), (4, 1, 24));
    resolves(&mut desk, order_id);
    assert_eq!(desk.sums(order_id), (4, 8, 192));
    // The record of the watch names no amount, so the one before it does (30 §5).
    let last: Vec<_> = desk.journal.iter().rev().map(|it| &it.event).collect();
    let [
        Event::OrderResolvedOffPlatform(_),
        Event::OrderUnknown(raised),
        ..,
    ] = last[..]
    else {
        panic!("{last:?}");
    };
    let holds = desk.account.order(order_id).unwrap().reservation();
    assert_eq!((raised.counted_qty, raised.reservation), (12, holds));
    desk.restart();
    assert_eq!(desk.sums(order_id), (4, 8, 192));
}

/// The watch stands beside an order that works after all, and beside its end too when the word of
/// that is no answer. All that the venue has ever shown counts until the watch is over.
#[test]
fn t_fsm_255_an_end_beside_a_watch_frees_nothing() {
    let cause = UnknownCause::SubmitUnanswered;
    let (mut desk, order_id) = Desk::with_order(OrderState::Unknown(cause));
    let twelve = shown(order_id, ReportSource::Stream, terms(Side::Buy, 12, 120), 0);
    let status = ReportedStatus::Unlisted;
    desk.step(told(OrderReport { status, ..twelve }));
    resolves(&mut desk, order_id);
    desk.step(said(order_id, ReportedStatus::Working, 0));
    assert_eq!(desk.state(order_id), OrderState::Acked);
    desk.step(filled("a", 5));
    desk.step(said(order_id, ReportedStatus::Cancelled, 5));
    assert_eq!(desk.state(order_id), OrderState::Cancelled);
    assert_eq!(desk.sums(order_id), (5, 7, 168));
}

/// What has filled is sold, and the rest of the entry ended beside its watch. It counts, so the
/// trade is not over before the watch is, and has no receipt, not even a provisional one.
#[test]
fn t_fsm_255_a_trade_has_no_receipt_before_its_watch_has_ended() {
    let (mut desk, entry) = a_watch();
    desk.step(said(entry, ReportedStatus::Working, 0));
    desk.step(filled("a", 5));
    desk.step(said(entry, ReportedStatus::Cancelled, 5));
    let trade_id = desk.journal.iter().find_map(|record| match &record.event {
        Event::OrderCreated(it) => Some(it.trade_id),
        _ => None,
    });
    let hard_stop = OrderPurpose::Exit(OrderMark::HardStop);
    let (_, record) = created(&desk.sell_of(trade_id.unwrap(), hard_stop, 5));
    desk.step(What::Release(record));
    let sold = ExecutionReport {
        side: Side::Sell,
        ids: numbered("2"),
        ..execution("b", 5)
    };
    desk.step(heard(VenueReport::Execution(sold)));
    let is_receipt = |record: &Record| matches!(record.event, Event::ReceiptIssued(_));
    for _ in 0..3 {
        desk.broker_holds_nothing();
        desk.wait(ACK_TIMEOUT);
    }
    assert_eq!(desk.sums(entry), (5, 5, 120));
    assert!(!desk.journal.iter().any(is_receipt));

    desk.step(named_answer(entry, ReportedStatus::Cancelled, 5));
    assert_eq!(desk.sums(entry), (5, 0, 0));
    desk.broker_holds_nothing();
    assert!(desk.journal.iter().any(is_receipt));
}

/// The end of a watch names no total. A smaller one can have ended the order, and that is wrong
/// when more fills (T-FSM-312).
#[test]
fn t_fsm_312_a_filled_order_comes_back_after_the_end_of_its_watch_too() {
    let ended = |qty| -> (Desk, OrderId) {
        let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
        if qty < 10 {
            desk.change(order_id, qty, 110);
        }
        let cause = UnknownCause::SubmitUnanswered;
        desk.account.orders.put_into(OrderState::Unknown(cause));
        resolves(&mut desk, order_id);
        desk.step(filled("a", qty.into()));
        desk.step(named_answer(order_id, ReportedStatus::Filled, qty.into()));
        assert_eq!(desk.state(order_id), OrderState::Filled);
        assert_eq!(desk.sums(order_id).1, 0);
        (desk, order_id)
    };
    let (mut desk, order_id) = ended(5);
    desk.step(filled("b", 1));
    assert_eq!(desk.state(order_id), OrderState::Partial);
    assert_eq!(desk.sums(order_id), (6, 4, 96));
    for (qty, open, held) in [(5, 5, 120), (9, 1, 24)] {
        let (mut shown, order_id) = ended(qty);
        shown.step(said(order_id, ReportedStatus::Working, qty.into()));
        assert_eq!(shown.sums(order_id), (qty, open, held));
    }

    let (mut whole, order_id) = ended(10);
    whole.step(said(order_id, ReportedStatus::Working, 10));
    assert_eq!(whole.state(order_id), OrderState::Filled);
    // It was made larger, and not by the engine (T-FSM-369).
    whole.step(filled("b", 1));
    let larger = OrderState::Unknown(UnknownCause::ChangeUnanswered);
    assert_eq!(whole.state(order_id), larger);
}

/// The questions about a watched order keep the pace of every other one, whatever their answers
/// say. Only a word that is no answer leads to one at once, and to no second one before that is
/// answered.
#[test]
fn t_fsm_162_an_answer_that_ends_no_watch_leads_to_no_question_before_its_time() {
    let (mut desk, order_id) = a_watch();
    desk.step(filled("a", 5));
    desk.wait(ACK_TIMEOUT);
    for status in [
        ReportedStatus::Filled,
        ReportedStatus::NotFound,
        ReportedStatus::Cancelled,
    ] {
        // Neither the whole order nor the 6 of the last one have filled.
        let counted = if status == ReportedStatus::Filled {
            5
        } else {
            6
        };
        assert!(!asks(
            &desk.step(answered(order_id, status, counted)),
            order_id
        ));
        desk.step(the_history(vec![execution("a", 5)]));
        for time in [1, ACK_TIMEOUT / 3, ACK_TIMEOUT - ACK_TIMEOUT / 3 - 2] {
            assert!(!asks(&desk.wait(time), order_id));
        }
        assert!(asks(&desk.wait(1), order_id));
    }
    let word = || said(order_id, ReportedStatus::Cancelled, 5);
    desk.step(answered(order_id, ReportedStatus::NotFound, 0));
    assert!(asks(&desk.step(word()), order_id));
    assert_eq!(desk.step(word()), Step::default());
    assert_eq!(desk.state(order_id), OrderState::OffPlatformResolved);
}

/// The end of a watch has the time of the venue too, so an older word brings no order back.
#[test]
fn t_fsm_312_a_message_from_before_the_end_of_a_watch_brings_nothing_back() {
    let at = |report: OrderReport, time| {
        let venue_ts = Some(TsNs(START + time));
        told(OrderReport { venue_ts, ..report })
    };
    for (time, comes_back) in [(99, false), (100, true)] {
        let (mut desk, order_id) = a_watch();
        let answer_to = Some(NO);
        let ended = OrderReport {
            answer_to,
            ids: under("H1"),
            ..report(order_id, ReportedStatus::Cancelled, 0)
        };
        desk.step(at(ended, 100));
        assert_eq!(desk.state(order_id), OrderState::Cancelled);
        let works = report(order_id, ReportedStatus::Working, 0);
        let step = desk.step(at(works, time));
        assert_eq!(step == Step::default(), !comes_back);
        assert_eq!(
            desk.account.order(order_id).unwrap().came_back(),
            comes_back
        );
    }
}

/// A lost order under a watch, to which the list has given its name H2. That list found it by the
/// comparison, so its end does not end the watch.
fn named_by_the_list() -> (Desk, OrderId, OrderReport) {
    let (mut desk, order_id) = lost_entry();
    resolves(&mut desk, order_id);
    let ended = OrderReport {
        status: ReportedStatus::Cancelled,
        ..among_all("H2", terms(Side::Buy, 10, 120), 0)
    };
    let step = desk.step(listed(vec![ended.clone()]));
    assert_eq!(desk.state(order_id), OrderState::OffPlatformResolved);
    assert_eq!(desk.sums(order_id), (0, 10, 240));
    let by_id = |query: &VenueQuery| matches!(query, VenueQuery::Order { .. });
    assert!(!step.queries.iter().any(by_id));
    (desk, order_id, ended)
}
/// Without a lookup by id the order sync is the lookup of T-FSM-162 (ADR-0061): the list that
/// shows the order itself by its id, ended, with every execution in the ledger ends the watch.
#[test]
fn t_fsm_162_without_a_lookup_by_id_the_list_that_shows_the_end_ends_the_watch() {
    let (mut desk, order_id, ended) = named_by_the_list();
    let step = desk.wait(ACK_TIMEOUT);
    assert!(step.queries.contains(&super::hold::every_order()));
    desk.step(listed(vec![ended]));
    assert_eq!(desk.state(order_id), OrderState::Cancelled);
    assert_eq!(desk.sums(order_id), (0, 0, 0));
}
/// The same list with another count keeps the watch and the quarantine.
fn keeps_the_watch(filled: Option<Qty>) -> Step {
    let (mut desk, order_id, ended) = named_by_the_list();
    desk.wait(ACK_TIMEOUT);
    let step = desk.step(listed(vec![OrderReport { filled, ..ended }]));
    assert_eq!(desk.state(order_id), OrderState::OffPlatformResolved);
    assert_eq!(desk.sums(order_id), (0, 10, 240));
    step
}
/// The venue counts 4 filled, and the ledger has none of them: the history is asked for them.
#[test]
fn t_fsm_162_a_list_whose_executions_are_not_in_the_ledger_keeps_the_watch() {
    let step = keeps_the_watch(Some(Qty::new(4)));
    let is_history = |query: &VenueQuery| matches!(query, VenueQuery::Executions { .. });
    assert!(step.queries.iter().any(is_history));
}
/// Without a filled quantity nothing shows that the ledger has every execution.
#[test]
fn t_fsm_162_a_list_without_the_filled_quantity_keeps_the_watch() {
    keeps_the_watch(None);
}
