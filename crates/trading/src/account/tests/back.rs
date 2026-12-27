//! An end that was wrong: a correction takes it back, or the order comes back by itself.

use super::hold::under;
use super::ledger::heard_of;
use super::trade::{Cycle, NOTHING, ends, fill, holds};
use super::unknown::{acknowledged, settled_with_the_broker};
use super::*;
use intellect_core::event::{OrderCancelled, ReceiptIssued};

fn rejected() -> ReportedStatus {
    ReportedStatus::Rejected {
        class: RejectClass::Permanent,
        reason: reason(),
    }
}

/// A sell at 1.60 that works.
fn working_sell(qty: u32) -> (Desk, OrderId) {
    let mut desk = Desk::new();
    let (order_id, record) = desk.protect(qty);
    desk.step(What::Release(record));
    desk.step(said(order_id, ReportedStatus::Working, 0));
    (desk, order_id)
}

/// The ends that the venue names, for sells that have filled 3: of 5, or of 3 when it is filled.
fn ended_sells() -> impl Iterator<Item = (Desk, OrderId, OrderState, ReportedStatus)> {
    let class = RejectClass::Permanent;
    let ends = [
        (ReportedStatus::Cancelled, OrderState::Cancelled),
        (rejected(), OrderState::Rejected(class)),
        (ReportedStatus::Expired, OrderState::Expired),
        (ReportedStatus::Filled, OrderState::Filled),
    ];
    ends.into_iter().map(|(status, state)| {
        let (mut desk, order_id) = working_sell(whole(state));
        desk.step(sold("a", 3));
        desk.step(said(order_id, status.clone(), 3));
        assert_eq!(desk.state(order_id), state);
        assert_eq!(desk.sums(order_id), (3, 0, 0));
        (desk, order_id, state, status)
    })
}

const fn whole(state: OrderState) -> u32 {
    if matches!(state, OrderState::Filled) {
        3
    } else {
        5
    }
}

/// The execution of 3 as the venue corrects it.
fn a_sold(number: u32, qty: i64) -> What {
    let first = ExecutionReport {
        side: Side::Sell,
        ..execution("a", 3)
    };
    heard(VenueReport::Execution(corrected(&first, number, qty)))
}

const MISSING: OrderState = OrderState::Unknown(UnknownCause::ExecutionsMissing);
/// It was made larger at the broker, and nobody knows by how much.
const LARGER: OrderState = OrderState::Unknown(UnknownCause::ChangeUnanswered);

fn missing(desk: &Desk, order_id: OrderId, counted_qty: u32) -> Event {
    let cause = UnknownCause::ExecutionsMissing;
    Event::OrderUnknown(lost(desk, order_id, cause, counted_qty))
}

/// ADR-0051, point 3.
#[test]
fn t_fsm_362_only_what_a_correction_takes_back_counts_again_and_the_venue_is_asked() {
    for (mut desk, order_id, _, _) in ended_sells() {
        let step = desk.step(a_sold(2, 1));
        assert_eq!(desk.sums(order_id), (1, 2, 0));
        assert_eq!(desk.state(order_id), MISSING);
        let events = events(&step);
        assert!(matches!(events[0], Event::ExecutionCorrected(_)));
        assert_eq!(events[1..], [missing(&desk, order_id, 3)]);
        assert!(step.queries.contains(&history()));
        assert!(step.queries.contains(&asked_for(order_id, 1, &[])));
        assert_eq!(step.commands, []);

        // The restart gives the same again.
        desk.restart();
        assert_eq!(desk.state(order_id), MISSING);
        assert_eq!(desk.sums(order_id), (1, 2, 0));
    }
}

/// The reservation of an entry that a correction opens again is held again (30 §5).
#[test]
fn t_fsm_362_an_entry_holds_its_reservation_again() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    desk.step(filled("a", 10));
    assert_eq!(desk.sums(order_id), (10, 0, 0));
    let less = corrected(&execution("a", 10), 2, 6);
    let step = desk.step(heard(VenueReport::Execution(less)));
    assert_eq!(desk.sums(order_id), (6, 4, 96));
    assert_eq!(events(&step)[1..], [missing(&desk, order_id, 10)]);
}

/// Only the answer to a question that was asked after the correction is later than it, and the
/// history has to be there as well.
#[test]
fn t_fsm_362_only_a_later_answer_ends_the_order_again() {
    for (mut desk, order_id, state, status) in ended_sells() {
        desk.step(a_sold(2, 1));
        // Nobody asked for this one.
        desk.step(said(order_id, status.clone(), 3));
        assert_eq!(desk.state(order_id), MISSING);
        // The history alone ends nothing.
        desk.step(the_history(vec![]));
        assert_eq!(desk.state(order_id), MISSING);

        // The venue's total can still name what the correction took back, or an execution that
        // came after the history. So the history is asked for again, now that the order has ended.
        let step = desk.step(answered(order_id, status.clone(), 3));
        assert_eq!(step, only_asks(vec![history()]));
        assert_eq!(desk.sums(order_id), (1, 2, 0));
        desk.wait(ACK_TIMEOUT);
        desk.step(answered(order_id, status.clone(), 3));
        assert_eq!(desk.state(order_id), MISSING);

        // Both questions were asked twice by now, and any of the answers can be the older one.
        for _ in 0..2 {
            desk.step(the_history(vec![]));
        }
        desk.wait(ACK_TIMEOUT);
        let step = desk.step(answered(order_id, status, 3));
        assert_eq!(desk.state(order_id), state);
        assert_eq!(desk.sums(order_id), (1, 0, 0));
        assert_eq!(events(&step).last(), Some(&released(order_id)));
    }
}

/// When the total of the venue is what the ledger has now, nothing can be missing.
#[test]
fn t_fsm_362_a_later_answer_with_the_corrected_total_ends_the_order_at_once() {
    for (mut desk, order_id, state, status) in ended_sells() {
        desk.step(a_sold(2, 1));
        desk.step(said(order_id, status.clone(), 1));
        assert_eq!(desk.state(order_id), MISSING);
        desk.step(answered(order_id, status, 1));
        assert_eq!(desk.state(order_id), state);
        assert_eq!(desk.sums(order_id), (1, 0, 0));
    }
}

/// What the correction gave back has worked again and has filled before the order ended. The
/// history from before that does not have it.
#[test]
fn t_fsm_362_an_execution_after_the_correction_is_not_lost() {
    let (mut desk, order_id, state, status) = ended_sells().next().unwrap();
    desk.step(a_sold(2, 1));
    desk.step(the_history(vec![]));
    desk.step(answered(order_id, status.clone(), 2));
    assert_eq!(desk.state(order_id), MISSING);
    assert_eq!(desk.sums(order_id), (1, 2, 0));
    let late = ExecutionReport {
        side: Side::Sell,
        ..execution("b", 1)
    };
    desk.step(the_history(vec![late]));
    assert_eq!(desk.sums(order_id), (2, 1, 0));
    desk.wait(ACK_TIMEOUT);
    desk.step(answered(order_id, status, 2));
    assert_eq!(desk.state(order_id), state);
    assert_eq!(desk.sums(order_id), (2, 0, 0));
}

/// The answer names more than the end rested on: then something is missing after all.
#[test]
fn t_fsm_362_an_answer_with_more_than_the_end_rested_on_ends_nothing() {
    let (mut desk, order_id, _, status) = ended_sells().next().unwrap();
    desk.step(a_sold(2, 1));
    desk.step(the_history(vec![]));
    desk.step(answered(order_id, status, 4));
    assert_eq!(desk.state(order_id), MISSING);
    assert_eq!(desk.sums(order_id), (1, 3, 0));
}

/// An answer to a question that had left before the correction can be from before it too.
#[test]
fn t_fsm_362_an_answer_from_before_the_correction_counts_for_nothing() {
    let mut desk = Desk::new();
    let (order_id, record) = desk.protect(3);
    desk.step(What::Release(record));
    // The first question.
    desk.wait(ACK_TIMEOUT);
    desk.step(sold("a", 3));
    assert_eq!(desk.state(order_id), OrderState::Filled);
    let step = desk.step(a_sold(2, 2));
    assert!(step.queries.contains(&history()));
    desk.step(the_history(vec![]));
    // Nobody knows which of the two answers is the later one, so neither counts.
    for _ in 0..2 {
        desk.step(answered(order_id, ReportedStatus::Filled, 3));
        assert_eq!(desk.state(order_id), MISSING);
        assert_eq!(desk.sums(order_id), (2, 1, 0));
    }
    for _ in 0..2 {
        desk.wait(ACK_TIMEOUT);
        desk.step(answered(order_id, ReportedStatus::Filled, 3));
        desk.step(the_history(vec![]));
    }
    assert_eq!(desk.state(order_id), OrderState::Filled);
    assert_eq!(desk.sums(order_id), (2, 0, 0));
}

/// A second correction makes the answers before it worthless as well.
#[test]
fn t_fsm_362_every_correction_asks_anew() {
    let (mut desk, order_id, _, status) = ended_sells().next().unwrap();
    desk.step(a_sold(2, 2));
    desk.step(the_history(vec![]));
    let step = desk.step(a_sold(3, 1));
    assert!(step.queries.contains(&history()));
    assert!(step.queries.contains(&asked_for(order_id, 1, &[])));
    assert_eq!(desk.sums(order_id), (1, 2, 0));
    desk.step(answered(order_id, status, 3));
    assert_eq!(desk.state(order_id), MISSING);
}

/// The venue had called it ended before, without a count. After the correction it can have worked
/// again, so the history is needed from after the word that it has ended now.
#[test]
fn t_fsm_362_a_word_from_before_the_correction_is_no_end_after_it() {
    let mut desk = Desk::new();
    let (order_id, record) = desk.protect(5);
    desk.step(What::Release(record));
    desk.step(said(order_id, ReportedStatus::Working, 0));
    desk.step(sold("a", 3));
    let ended = |source| {
        told(OrderReport {
            answer_to: answer_to(source),
            filled: None,
            ..report(order_id, ReportedStatus::Cancelled, 0)
        })
    };
    desk.step(ended(ReportSource::Stream));
    assert_eq!(desk.state(order_id), MISSING);
    desk.step(a_sold(2, 2));
    // The answers to the questions from before the correction, and to those from after it.
    for _ in 0..2 {
        desk.step(the_history(vec![]));
    }
    desk.step(answered(order_id, ReportedStatus::NotFound, 0));
    let step = desk.step(ended(ReportSource::Query));
    assert!(matches!(desk.state(order_id), OrderState::Unknown(_)));
    assert!(step.queries.contains(&history()));
    desk.step(the_history(vec![]));
    desk.wait(ACK_TIMEOUT);
    desk.step(ended(ReportSource::Query));
    assert_eq!(desk.state(order_id), OrderState::Cancelled);
    assert_eq!(desk.sums(order_id), (2, 0, 0));
}

/// The same answer brings what completes the order, so nothing is left to be asked.
#[test]
fn t_fsm_362_a_history_that_completes_the_order_leaves_no_question() {
    let (mut desk, order_id, _, _) = ended_sells().next().unwrap();
    let first = ExecutionReport {
        side: Side::Sell,
        ..execution("a", 3)
    };
    let second = ExecutionReport {
        side: Side::Sell,
        ..execution("b", 3)
    };
    let step = desk.step(the_history(vec![corrected(&first, 2, 2), second]));
    assert_eq!(desk.state(order_id), OrderState::Filled);
    assert_eq!(desk.sums(order_id), (5, 0, 0));
    assert!(!step.queries.contains(&history()));
}

/// A sell of 3 or of 5, as in `ended_sells`, that has filled 3 and ended while its change to `qty`
/// had no answer.
fn ended_with_a_change(qty: u32) -> Vec<(Desk, OrderId, OrderState)> {
    let ends = ended_sells().map(|(_, _, state, status)| {
        let (mut desk, order_id) = working_sell(whole(state));
        desk.change(order_id, qty, 150);
        desk.step(sold("a", 3));
        desk.step(said(order_id, status, 3));
        assert_eq!(desk.state(order_id), state);
        assert_eq!(desk.sums(order_id), (3, 0, 0));
        (desk, order_id, state)
    });
    ends.collect()
}

/// The venue never answered the increase, so it can still take effect (ADR-0053, point 16). A
/// change to fewer contracts or to another price alone adds nothing.
#[test]
fn t_fsm_362_an_increase_that_was_open_at_the_end_counts_again() {
    for qty in [8, 5, 4] {
        for (desk, order_id, state) in ended_with_a_change(qty) {
            let counts = if qty > whole(state) { qty } else { 3 };
            let mut early = desk.copy();
            early.restart();
            for mut desk in [desk, early] {
                assert_eq!(desk.sums(order_id), (3, 0, 0));
                let step = desk.step(a_sold(2, 2));
                assert_eq!(events(&step).last(), Some(&missing(&desk, order_id, 3)));
                assert_eq!(desk.state(order_id), MISSING);
                assert_eq!(desk.sums(order_id), (2, counts - 2, 0), "{state}");
                desk.restart();
                assert_eq!(desk.sums(order_id), (2, counts - 2, 0));
                // Shown ended once more, it has ended.
                desk.step(answered(order_id, ReportedStatus::Cancelled, 2));
                assert_eq!(desk.state(order_id), OrderState::Cancelled);
                assert_eq!(desk.sums(order_id), (2, 0, 0));
            }
        }
    }
}

/// The venue can have shown more before the end, by an old word or with the quantity of the increase
/// at another price. That is no answer to the increase, so it counts again all the same.
#[test]
fn t_fsm_362_an_increase_counts_again_also_when_the_venue_had_shown_more() {
    for (at_first, shows) in [(10, 15), (10, 20), (20, 20)] {
        let (mut desk, order_id) = working_sell(at_first);
        let word = |qty| {
            let terms = terms(Side::Sell, qty, 160);
            told(shown(order_id, ReportSource::Stream, terms, 0))
        };
        if at_first > 10 {
            desk.change(order_id, 10, 160);
            desk.step(word(10));
        }
        desk.change(order_id, 15, 150);
        desk.step(word(shows));
        desk.step(sold("a", 6));
        desk.step(said(order_id, ReportedStatus::Cancelled, 6));
        assert_eq!(desk.state(order_id), OrderState::Cancelled);
        assert_eq!(desk.sums(order_id), (6, 0, 0));
        let mut restarted = desk.copy();
        restarted.restart();
        for mut desk in [desk, restarted] {
            let less = ExecutionReport {
                side: Side::Sell,
                ..corrected(&execution("a", 6), 2, 5)
            };
            desk.open.clear();
            desk.step(heard(VenueReport::Execution(less)));
            assert_eq!(desk.state(order_id), MISSING);
            assert_eq!(desk.sums(order_id), (5, 10, 0), "{at_first} {shows}");
            let mut again = desk.copy();
            again.restart();
            assert_eq!(again.sums(order_id), (5, 10, 0));
            desk.step(answered(order_id, ReportedStatus::Cancelled, 5));
            assert_eq!(desk.state(order_id), OrderState::Cancelled);
            assert_eq!(desk.sums(order_id), (5, 0, 0));
        }
    }
}

/// Whether a change is to more is measured by the terms in force when it was asked for: not by an
/// increase that was taken before it, nor by the most that the venue had ever shown.
#[test]
fn t_fsm_362_an_increase_is_more_than_was_in_force_when_it_was_asked_for() {
    let (mut taken, first) = working_sell(10);
    taken.change(first, 15, 160);
    let fifteen = terms(Side::Sell, 15, 160);
    taken.step(told(shown(first, ReportSource::Stream, fifteen, 0)));
    taken.change(first, 8, 160);

    let mut shown_more = Desk::new();
    let (second, record) = shown_more.protect(10);
    shown_more.step(What::Release(record));
    shown_more.wait(ACK_TIMEOUT);
    let twenty = shown(second, ReportSource::Stream, terms(Side::Sell, 20, 160), 0);
    let status = ReportedStatus::Unlisted;
    shown_more.step(told(OrderReport { status, ..twenty }));
    shown_more.step(answered(second, ReportedStatus::Working, 0));
    assert_eq!(shown_more.sums(second), (0, 20, 0));
    shown_more.change(second, 15, 150);

    for (mut desk, order_id, open) in [(taken, first, 1), (shown_more, second, 10)] {
        desk.step(sold("a", 6));
        desk.step(said(order_id, ReportedStatus::Cancelled, 6));
        assert_eq!(desk.sums(order_id), (6, 0, 0));
        let less = ExecutionReport {
            side: Side::Sell,
            ..corrected(&execution("a", 6), 2, 5)
        };
        desk.step(heard(VenueReport::Execution(less)));
        assert_eq!(desk.sums(order_id), (5, open, 0));
        desk.restart();
        assert_eq!(desk.sums(order_id), (5, open, 0));
    }
}

/// An entry of 10 ends with 5, which the venue names as the whole of it, while its change to 8 has
/// no answer. That is more than it ended with, so it counts again (ADR-0053, point 16). An entry
/// can ask for no more than its terms in force, so it has no other increase.
#[test]
fn t_fsm_362_a_change_to_more_than_an_entry_ended_with_counts_again() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    desk.change(order_id, 8, 110);
    desk.step(filled("a", 5));
    let five = shown(order_id, ReportSource::Query, terms(Side::Buy, 5, 120), 5);
    desk.open.clear();
    desk.asks_for(order_id);
    let status = ReportedStatus::Filled;
    desk.step(told(OrderReport { status, ..five }));
    assert_eq!(desk.state(order_id), OrderState::Filled);
    assert_eq!(desk.sums(order_id), (5, 0, 0));
    let mut restarted = desk.copy();
    restarted.restart();
    for mut desk in [desk, restarted] {
        let less = corrected(&execution("a", 5), 2, 4);
        desk.step(heard(VenueReport::Execution(less)));
        assert_eq!(desk.sums(order_id), (4, 4, 96));
        desk.restart();
        assert_eq!(desk.sums(order_id), (4, 4, 96));
    }
}

/// A filled order can work again in two cases: when only a smaller total had filled, and when an
/// increase had no answer. The first is an entry of 10 with 5 filled, the second a sell of 5.
fn filled_too_early() -> [(Desk, OrderId, OrderTerms); 2] {
    let (mut smaller, first) = Desk::with_order(OrderState::ReplacePending);
    smaller.step(filled("a", 5));
    let (mut increase, second) = working_sell(5);
    increase.change(second, 10, 160);
    increase.step(sold("a", 5));
    let all = [
        (smaller, first, terms(Side::Buy, 10, 120)),
        (increase, second, terms(Side::Sell, 10, 160)),
    ];
    all.map(|(mut desk, order_id, larger)| {
        desk.step(said(order_id, ReportedStatus::Filled, 5));
        assert_eq!(desk.state(order_id), OrderState::Filled);
        assert_eq!(desk.sums(order_id), (5, 0, 0));
        (desk, order_id, larger)
    })
}

/// What an open quantity of these holds, in dollars.
const fn held(larger: &OrderTerms, open: u32) -> i128 {
    match larger.side {
        Side::Buy => 24 * open as i128,
        Side::Sell => 0,
    }
}

/// ADR-0053, points 15 and 16: with the larger quantity, also after a restart.
#[test]
fn t_fsm_312_a_filled_order_that_the_venue_shows_working_comes_back() {
    for (desk, order_id, larger) in filled_too_early() {
        let mut restarted = desk.copy();
        restarted.restart();
        let of_five = OrderTerms {
            qty: NonZeroU32::new(5).unwrap(),
            ..larger
        };
        let word = |named: Option<OrderTerms>, filled: Option<i64>| {
            let mut word = shown(order_id, ReportSource::Stream, larger, 0);
            word.filled = filled.map(Qty::new);
            word.terms = named.and_then(|named| {
                let named = shown(order_id, ReportSource::Stream, named, 0);
                named.terms
            });
            word
        };
        for (word, comes_back) in [
            (word(Some(larger), Some(5)), true),
            (word(None, Some(5)), true),
            (word(None, None), true),
            // An old one, and one that shows nothing open.
            (word(Some(larger), Some(4)), false),
            (word(None, Some(4)), false),
            (word(Some(of_five), Some(5)), false),
        ] {
            for desk in [&desk, &restarted] {
                let mut desk = desk.copy();
                let step = desk.step(told(word.clone()));
                let order = desk.account.order(order_id).unwrap();
                assert_eq!(order.came_back(), comes_back, "{word:?}");
                if !comes_back {
                    assert_eq!(step, Step::default());
                    continue;
                }
                let cancel = wanted(order_id, CancelCause::CameBack, false);
                assert_eq!(events(&step).last(), Some(&cancel));
                // The smaller total was settled, and the increase still has no answer.
                let Event::OrderAcked(back) = &events(&step)[0] else {
                    panic!("{step:?}");
                };
                let is_settled = matches!(back.outcome, AckOutcome::Works(_));
                assert_eq!(is_settled, larger.side == Side::Buy);
                assert_eq!(desk.state(order_id), OrderState::Partial);
                let sums = (5, 5, held(&larger, 5));
                assert_eq!(desk.sums(order_id), sums);
                desk.restart();
                assert_eq!(desk.sums(order_id), sums);
            }
        }
    }
}

/// More than it ended with says the same, unless the larger quantity is complete.
#[test]
fn t_fsm_312_an_execution_above_its_end_brings_a_filled_order_back() {
    for (desk, order_id, larger) in filled_too_early() {
        let mut restarted = desk.copy();
        restarted.restart();
        for desk in [desk, restarted] {
            let late = |qty| {
                heard(VenueReport::Execution(ExecutionReport {
                    side: larger.side,
                    ..execution("late", qty)
                }))
            };
            let mut whole = desk.copy();
            whole.step(late(5));
            assert_eq!(whole.state(order_id), OrderState::Filled);
            assert_eq!(whole.sums(order_id), (10, 0, 0));
            let more = told(shown(order_id, ReportSource::Stream, larger, 10));
            assert_eq!(whole.step(more), Step::default());

            let mut part = desk;
            let step = part.step(late(1));
            assert_eq!(part.state(order_id), OrderState::Partial);
            assert_eq!(part.sums(order_id), (6, 4, held(&larger, 4)));
            let cancel = wanted(order_id, CancelCause::CameBack, false);
            assert!(events(&step).contains(&cancel));
            assert!(part.account.order(order_id).unwrap().came_back());
        }
    }
}

/// A correction takes the end back. Only what it took counts then, and the larger quantity once an
/// execution or the venue shows that the smaller one was not the whole order.
#[test]
fn t_fsm_362_a_smaller_total_counts_as_the_larger_one_only_when_the_order_comes_back() {
    let [(mut desk, order_id, larger), _] = filled_too_early();
    let less = corrected(&execution("a", 5), 2, 4);
    desk.step(heard(VenueReport::Execution(less)));
    assert_eq!(desk.state(order_id), MISSING);
    assert_eq!(desk.sums(order_id), (4, 1, 24));
    desk.restart();
    assert_eq!(desk.sums(order_id), (4, 1, 24));

    let mut works = desk.copy();
    works.step(answered(order_id, ReportedStatus::Working, 4));
    assert_eq!(works.sums(order_id), (4, 6, 144));
    let mut filled_more = desk.copy();
    filled_more.step(filled("late", 2));
    assert_eq!(filled_more.state(order_id), MISSING);
    assert_eq!(filled_more.sums(order_id), (6, 4, 96));

    // The smaller total has filled after all, and only the venue can say that it is all.
    desk.step(filled("late", 1));
    assert_eq!(desk.state(order_id), MISSING);
    assert_eq!(desk.sums(order_id), (5, 0, 0));
    desk.step(answered(order_id, ReportedStatus::Filled, 5));
    assert_eq!(desk.state(order_id), OrderState::Filled);
    desk.step(told(shown(order_id, ReportSource::Stream, larger, 5)));
    assert_eq!(desk.sums(order_id), (5, 5, 120));
}

/// An entry of 10 that had ended with 5, of which a correction has taken one back. Then the venue
/// says in the stream that it works.
fn back_in_doubt() -> impl Iterator<Item = (Desk, OrderId)> {
    let [(mut desk, order_id, larger), _] = filled_too_early();
    let less = corrected(&execution("a", 5), 2, 4);
    desk.open.clear();
    desk.step(heard(VenueReport::Execution(less)));
    let word = report(order_id, ReportedStatus::Working, 4);
    let uncounted = OrderReport {
        filled: None,
        ..word.clone()
    };
    let named = shown(order_id, ReportSource::Stream, larger, 4);
    [word, uncounted, named].into_iter().map(move |word| {
        let mut desk = desk.copy();
        desk.step(told(word));
        (desk, order_id)
    })
}

/// That word can be an old one. Too much counts then until the venue has answered: the total from
/// before the smaller one, or what the word shows when that is more.
#[test]
fn t_fsm_362_a_word_in_doubt_brings_the_total_from_before_a_smaller_one() {
    for (mut desk, order_id) in back_in_doubt() {
        assert_eq!(desk.state(order_id), MISSING);
        assert_eq!(desk.sums(order_id), (4, 6, 144));
        desk.restart();
        assert_eq!(desk.sums(order_id), (4, 6, 144));
        let twelve = terms(Side::Buy, 12, 120);
        desk.step(told(shown(order_id, ReportSource::Stream, twelve, 4)));
        assert_eq!(desk.state(order_id), MISSING);
        assert_eq!(desk.sums(order_id), (4, 8, 192));
    }
}

/// What the correction took back is not missing, also when the venue still names it (08 §Order). So
/// every quantity from the 4 that are left to the 5 that had filled is the whole order.
#[test]
fn t_fsm_362_a_filled_order_ends_with_the_total_that_the_venue_names_after_a_correction() {
    for (counted, named, ends) in [
        (4, 4, true),
        (4, 5, true),
        (5, 5, true),
        (4, 3, false),
        (5, 6, false),
    ] {
        for (mut desk, order_id) in back_in_doubt() {
            for _ in 0..3 {
                let terms = terms(Side::Buy, named, 110);
                let whole = shown(order_id, ReportSource::Query, terms, counted);
                let status = ReportedStatus::Filled;
                desk.step(told(OrderReport { status, ..whole }));
                desk.step(the_history(vec![]));
                desk.wait(ACK_TIMEOUT);
            }
            let has_ended = desk.state(order_id) == OrderState::Filled;
            assert_eq!(has_ended, ends, "{counted} {named}");
            if !ends {
                assert_eq!(desk.sums(order_id), (4, 6, 144));
                continue;
            }
            assert_eq!(desk.sums(order_id), (4, 0, 0));
            let total = desk.journal.iter().rev().find_map(|it| match &it.event {
                Event::OrderAcked(acked) => Some(acked.terms.qty.get()),
                _ => None,
            });
            assert_eq!(total, Some(named));
            // Shown working after that, this end was wrong too.
            desk.step(said(order_id, ReportedStatus::Working, 4));
            assert_eq!(desk.sums(order_id), (4, 6, 144));
        }
    }
}

/// The venue names 5 of 5, and a correction has left 4. Either the correction took one back, or
/// another execution is on its way. Only the history from after this end says which.
#[test]
fn t_fsm_362_a_total_above_what_is_left_needs_the_history_first() {
    for brings in [vec![], vec![execution("late", 1)]] {
        let (mut desk, order_id) = Desk::with_order(OrderState::ReplacePending);
        desk.step(filled("a", 5));
        desk.step(said(order_id, ReportedStatus::Filled, 5));
        assert_eq!(desk.state(order_id), OrderState::Filled);
        desk.open.clear();
        let less = corrected(&execution("a", 5), 2, 4);
        desk.step(heard(VenueReport::Execution(less)));
        let five = || {
            let status = ReportedStatus::Filled;
            let word = shown(order_id, ReportSource::Query, terms(Side::Buy, 5, 120), 5);
            told(OrderReport { status, ..word })
        };
        desk.open.clear();
        desk.asks_for(order_id);
        desk.step(five());
        assert!(matches!(desk.state(order_id), OrderState::Unknown(_)));
        assert_eq!(desk.sums(order_id).0, 4);
        let late = u32::try_from(brings.len()).unwrap();
        desk.step(the_history(brings));
        desk.wait(ACK_TIMEOUT);
        desk.asks_for(order_id);
        for _ in 0..3 {
            desk.step(five());
        }
        assert_eq!(desk.state(order_id), OrderState::Filled);
        assert_eq!(desk.sums(order_id), (4 + late, 0, 0));
    }
}

/// The total from before the smaller one is the one that was in force, and not that of the
/// creation: a sell of 20 changed to 10, and one of 10 changed to 15.
#[test]
fn t_fsm_312_the_total_that_counts_again_is_the_one_that_was_in_force() {
    for (at_first, in_force) in [(20, 10), (10, 15)] {
        let (mut desk, order_id) = working_sell(at_first);
        desk.change(order_id, in_force, 160);
        let confirmed = terms(Side::Sell, in_force, 160);
        desk.step(told(shown(order_id, ReportSource::Stream, confirmed, 0)));
        desk.change(order_id, 5, 160);
        desk.step(sold("a", 5));
        desk.step(said(order_id, ReportedStatus::Filled, 5));
        assert_eq!(desk.state(order_id), OrderState::Filled);
        desk.step(said(order_id, ReportedStatus::Working, 5));
        assert_eq!(desk.sums(order_id), (5, in_force - 5, 0));
    }
}

/// The order has ended with a smaller total, and once more after a correction. When it works after
/// that, the first end was wrong as well.
#[test]
fn t_fsm_312_a_second_end_keeps_the_total_from_before_the_smaller_one() {
    let [(mut desk, order_id, _), _] = filled_too_early();
    let less = corrected(&execution("a", 5), 2, 4);
    desk.open.clear();
    desk.step(heard(VenueReport::Execution(less)));
    desk.step(answered(order_id, ReportedStatus::Cancelled, 4));
    assert_eq!(desk.state(order_id), OrderState::Cancelled);
    desk.step(said(order_id, ReportedStatus::Working, 4));
    assert_eq!(desk.sums(order_id), (4, 6, 144));
}

/// A sell of 10 with an open change to 15 ends with 6, which the venue names as the whole of it.
/// Both larger quantities count again: the 15 at once, and the 10 when the venue has refused those.
#[test]
fn t_fsm_312_an_order_that_ended_with_a_smaller_total_has_its_increase_and_its_total_back() {
    let (mut desk, order_id) = working_sell(10);
    desk.change(order_id, 15, 150);
    desk.step(sold("a", 6));
    desk.open.clear();
    let whole = || {
        let six = shown(order_id, ReportSource::Query, terms(Side::Sell, 6, 160), 6);
        told(OrderReport {
            status: ReportedStatus::Filled,
            ..six
        })
    };
    desk.step(whole());
    assert_eq!(desk.state(order_id), OrderState::Filled);
    let less = ExecutionReport {
        side: Side::Sell,
        ..corrected(&execution("a", 6), 2, 5)
    };
    desk.step(heard(VenueReport::Execution(less)));
    assert_eq!(desk.sums(order_id), (5, 10, 0));
    // It ends once more with the same total.
    desk.step(sold("b", 1));
    desk.step(whole());
    assert_eq!(desk.state(order_id), OrderState::Filled);
    desk.step(said(order_id, ReportedStatus::Working, 6));
    assert_eq!(desk.sums(order_id), (6, 9, 0));
    desk.step(said(order_id, ReportedStatus::ChangeRefused, 6));
    assert_eq!(desk.sums(order_id), (6, 4, 0));
}

/// A change that never left can take no effect. No record says that it was withdrawn, but the
/// executions that complete the order do.
#[test]
fn t_fsm_362_a_change_that_never_left_does_not_count_again_after_a_restart() {
    let (mut desk, order_id) = working_sell(5);
    desk.wants_changed(order_id, 8, 150);
    desk.step(sold("a", 5));
    assert_eq!(desk.state(order_id), OrderState::Filled);
    for restarts in [false, true] {
        let mut desk = desk.copy();
        if restarts {
            desk.restart();
        }
        let nothing_new = desk.step(said(order_id, ReportedStatus::Working, 5));
        assert_eq!(nothing_new, Step::default());
        let less = ExecutionReport {
            side: Side::Sell,
            ..corrected(&execution("a", 5), 2, 4)
        };
        desk.step(heard(VenueReport::Execution(less)));
        assert_eq!(desk.sums(order_id), (4, 1, 0));
    }
}

/// It has come back, and then the larger quantity has filled. Corrections take a part of that back
/// and the venue calls it filled with the rest: this end is not that of a smaller total.
#[test]
fn a_filled_order_does_not_come_back_twice_for_one_smaller_total() {
    let [(mut desk, order_id, _), _] = filled_too_early();
    desk.step(filled("b", 1));
    assert_eq!(desk.sums(order_id), (6, 4, 96));
    desk.step(filled("c", 4));
    assert_eq!(desk.state(order_id), OrderState::Filled);
    let less = corrected(&execution("c", 4), 2, 1);
    // Only the answer to a later question than these counts.
    desk.open.clear();
    desk.step(heard(VenueReport::Execution(less)));
    desk.step(answered(order_id, ReportedStatus::Filled, 7));
    assert_eq!(desk.state(order_id), OrderState::Filled);
    // More than it ended with says only that somebody made it larger (T-FSM-369).
    desk.step(filled("d", 1));
    assert_eq!(desk.state(order_id), LARGER);
    assert_eq!(desk.sums(order_id), (8, 0, 0));
}

/// A word that nobody asked for can be from before the correction, also after a restart.
#[test]
fn t_fsm_362_after_a_restart_too_only_an_answer_ends_the_order_again() {
    for (mut desk, order_id, state, status) in ended_sells() {
        desk.step(a_sold(2, 2));
        desk.restart();
        desk.step(said(order_id, status.clone(), 2));
        assert_eq!(desk.state(order_id), MISSING);
        assert_eq!(desk.sums(order_id), (2, 1, 0));
        desk.step(answered(order_id, status, 2));
        assert_eq!(desk.state(order_id), state);
        assert_eq!(desk.sums(order_id), (2, 0, 0));
    }
}

#[test]
fn t_fsm_362_an_order_that_works_again_comes_back() {
    for (mut desk, order_id, state, _) in ended_sells() {
        desk.step(a_sold(2, 1));
        // It can be from before the correction. The whole quantity counts, and the order stays
        // unknown.
        desk.step(said(order_id, ReportedStatus::Working, 1));
        assert_eq!(desk.state(order_id), MISSING);
        assert_eq!(desk.sums(order_id), (1, whole(state) - 1, 0));

        let step = desk.step(answered(order_id, ReportedStatus::Working, 1));
        assert_eq!(desk.state(order_id), OrderState::Partial);
        assert_eq!(desk.sums(order_id), (1, whole(state) - 1, 0));
        let cancel = wanted(order_id, CancelCause::CameBack, false);
        assert_eq!(events(&step).last(), Some(&cancel));
        assert!(desk.account.order(order_id).unwrap().came_back());
    }
}

/// Until the answer comes it is no coverage, like one that came back.
#[test]
fn t_fsm_362_an_order_whose_end_was_taken_back_counts_as_come_back() {
    let (mut desk, order_id, _, _) = ended_sells().next().unwrap();
    assert!(!desk.account.order(order_id).unwrap().came_back());
    desk.step(a_sold(2, 1));
    assert!(desk.account.order(order_id).unwrap().came_back());
}

/// Nothing can fill after the last trade of the contract.
#[test]
fn t_fsm_362_after_the_last_trade_a_correction_changes_the_ledger_alone() {
    for (desk, order_id, state, _) in ended_sells() {
        for (now, ends) in [(CLOSE - 1, false), (CLOSE, true)] {
            let mut desk = desk.copy();
            desk.now = now;
            let step = desk.step(a_sold(2, 1));
            assert_eq!(desk.state(order_id) == state, ends);
            assert_eq!(desk.sums(order_id), (1, if ends { 0 } else { 2 }, 0));
            assert_eq!(events(&step).len(), if ends { 1 } else { 2 });
        }
    }
}

/// A price that is corrected changes no quantity.
#[test]
fn a_correction_of_the_price_leaves_the_end_as_it_is() {
    for (mut desk, order_id, state, _) in ended_sells() {
        let step = desk.step(a_sold(2, 3));
        assert_eq!(events(&step).len(), 1);
        assert_eq!(desk.state(order_id), state);
        assert_eq!(desk.sums(order_id), (3, 0, 0));
    }
}

/// An order that was never sent, one that was never accepted, and those that the venue ended.
pub(super) fn ended_orders() -> Vec<(Desk, OrderId, OrderState)> {
    let ended = ended_sells().filter(|(_, _, state, _)| *state != OrderState::Filled);
    let ended = ended.map(|(desk, order_id, state, _)| (desk, order_id, state));
    let mut all: Vec<_> = ended.collect();
    let mut desk = Desk::new();
    let (order_id, record) = desk.protect(5);
    desk.step(What::Withdraw {
        record,
        reason: reason(),
    });
    all.push((desk, order_id, OrderState::NotSent));
    let mut desk = Desk::new();
    let (order_id, record) = desk.protect(5);
    desk.step(What::Release(record));
    never_accepted(&mut desk, order_id);
    all.push((desk, order_id, OrderState::NotAccepted));
    all
}

#[test]
fn t_fsm_312_an_order_that_is_shown_working_after_its_end_counts_again_and_is_cancelled() {
    for (desk, order_id, state) in ended_orders() {
        assert_eq!(desk.state(order_id), state);
        assert!(!desk.account.order(order_id).unwrap().came_back());
        let filled = desk.sums(order_id).0;
        for source in [ReportSource::Stream, ReportSource::Query] {
            let mut desk = desk.copy();
            let of_five = terms(Side::Sell, 5, 160);
            let step = desk.step(told(shown(order_id, source, of_five, filled.into())));
            let works = if filled > 0 {
                WorkingState::Partial
            } else {
                WorkingState::Acked
            };
            let ack = acked(&desk, order_id, AckOutcome::Works(works), of_five);
            let cancel = wanted(order_id, CancelCause::CameBack, false);
            assert_eq!(events(&step), [ack, cancel.clone()], "{state}");
            assert_eq!(desk.state(order_id), works.into());
            assert_eq!(desk.sums(order_id), (filled, 5 - filled, 0));
            assert!(desk.account.order(order_id).unwrap().came_back());

            // It is followed until it is dead, also through a restart.
            desk.restart();
            assert!(desk.account.order(order_id).unwrap().came_back());
            let step = desk.step(answered(order_id, ReportedStatus::Working, filled.into()));
            let record = records(&step)[1];
            assert_eq!(record.event, cancel);
            let step = desk.step(What::Release(record.event_id));
            assert_eq!(step.commands.len(), 1);
            desk.step(said(order_id, ReportedStatus::Cancelled, filled.into()));
            assert_eq!(desk.state(order_id), OrderState::Cancelled);
            assert_eq!(desk.sums(order_id), (filled, 0, 0));
        }
    }
}

#[test]
fn t_fsm_312_a_late_execution_that_does_not_complete_the_order_brings_it_back() {
    for (desk, order_id, state) in ended_orders() {
        let filled = desk.sums(order_id).0;
        for (qty, comes_back) in [(1, true), (5 - filled, false)] {
            let mut desk = desk.copy();
            let step = desk.step(sold("late", qty.into()));
            let cancel = wanted(order_id, CancelCause::CameBack, false);
            let is_cancelled = events(&step).contains(&cancel);
            assert_eq!(is_cancelled, comes_back, "{state} {qty}");
            let (now, open) = if comes_back {
                (OrderState::Partial, 4 - filled)
            } else {
                (state, 0)
            };
            assert_eq!(desk.state(order_id), now);
            assert_eq!(desk.sums(order_id), (filled + qty, open, 0));
        }
    }
}

/// A correction to more contracts is the same as an execution that comes late.
#[test]
fn t_fsm_312_a_correction_to_more_contracts_brings_the_order_back() {
    let (mut desk, order_id, _, _) = ended_sells().next().unwrap();
    desk.step(a_sold(2, 4));
    assert_eq!(desk.state(order_id), OrderState::Partial);
    assert_eq!(desk.sums(order_id), (4, 1, 0));
}

/// The end rested on 3. While the order is unknown again, a fourth contract proves that end wrong.
#[test]
fn t_fsm_312_more_than_the_end_rested_on_counts_the_whole_order_again() {
    let (mut desk, order_id, _, _) = ended_sells().next().unwrap();
    desk.step(a_sold(2, 2));
    desk.step(sold("b", 1));
    assert_eq!(desk.state(order_id), MISSING);
    assert_eq!(desk.sums(order_id), (3, 0, 0));
    let step = desk.step(sold("c", 1));
    assert_eq!(desk.sums(order_id), (4, 1, 0));
    let cancel = wanted(order_id, CancelCause::CameBack, true);
    assert_eq!(events(&step).last(), Some(&cancel));
}

/// 08 §Order: a message that the venue made before the end changes nothing, and when nobody can
/// tell which is the newer, the order counts as working.
#[test]
fn t_fsm_312_a_message_from_before_the_end_brings_nothing_back() {
    let at = |ts| Some(TsNs(START + ts));
    for (ended, works, comes_back) in [
        (at(5), at(4), false),
        (at(5), at(5), true),
        (at(5), at(6), true),
        (at(5), None, true),
        (None, at(4), true),
    ] {
        let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
        let said_at = |status, venue_ts| {
            told(OrderReport {
                venue_ts,
                ..report(order_id, status, 0)
            })
        };
        desk.step(said_at(ReportedStatus::Cancelled, ended));
        assert_eq!(desk.state(order_id), OrderState::Cancelled);
        let step = desk.step(said_at(ReportedStatus::Working, works));
        assert_eq!(desk.state(order_id) == OrderState::Acked, comes_back);
        assert_eq!(step == Step::default(), !comes_back);
    }
}

/// Somebody can have made it larger at the broker.
#[test]
fn t_fsm_312_an_order_that_comes_back_with_more_contracts_counts_them() {
    for (mut desk, order_id, _) in ended_orders() {
        let filled = desk.sums(order_id).0;
        let more = terms(Side::Sell, 8, 160);
        desk.step(told(shown(
            order_id,
            ReportSource::Stream,
            more,
            filled.into(),
        )));
        assert_eq!(desk.sums(order_id), (filled, 8 - filled, 0));
    }
}

/// Its cancel does not wait, also when the venue has refused another one just before.
#[test]
fn t_fsm_312_the_cancel_of_an_order_that_comes_back_leaves_at_once() {
    let (mut desk, order_id) = Desk::with_order(OrderState::CancelPending);
    desk.step(said(order_id, ReportedStatus::CancelRefused, 0));
    desk.step(said(order_id, ReportedStatus::Cancelled, 0));
    assert_eq!(desk.state(order_id), OrderState::Cancelled);
    let step = desk.step(said(order_id, ReportedStatus::Working, 0));
    let cancel = wanted(order_id, CancelCause::Owner, false);
    assert_eq!(events(&step).last(), Some(&cancel));
}

/// The record in which an id comes first gives it to the order, whatever else that record says.
#[test]
fn t_fsm_312_an_execution_finds_its_order_by_an_id_that_came_with_the_last_word() {
    let mut words: Vec<(Desk, OrderId, What)> = Vec::new();
    for status in [
        ReportedStatus::Cancelled,
        rejected(),
        ReportedStatus::Expired,
    ] {
        let (desk, order_id) = Desk::with_order(OrderState::Acked);
        let word = with_host_ids(report(order_id, status.clone(), 0), &["H9"]);
        words.push((desk, order_id, word));

        let unanswered = OrderState::Unknown(UnknownCause::SubmitUnanswered);
        let (mut watch, order_id) = Desk::with_order(unanswered);
        let resolved = settled_with_the_broker(order_id, "T-1");
        watch.step(What::ResolvedOffPlatform(resolved));
        let answer = OrderReport {
            answer_to: Some(NO),
            ..report(order_id, status, 0)
        };
        words.push((watch, order_id, with_host_ids(answer, &["H9"])));
    }
    let (changed, order_id) = Desk::with_order(OrderState::ReplacePending);
    let new = shown(order_id, ReportSource::Stream, terms(Side::Buy, 5, 110), 0);
    words.push((changed, order_id, with_host_ids(new, &["H9"])));

    for (mut desk, order_id, word) in words {
        desk.step(word);
        let mut restarted = desk.copy();
        restarted.restart();
        for mut desk in [desk, restarted] {
            let execution = ExecutionReport {
                ids: under("H9"),
                ..execution("late", 2)
            };
            desk.step(heard(VenueReport::Execution(execution)));
            assert_eq!(desk.sums(order_id).0, 2);
        }
    }
}

/// Corrections have taken a part of it back, and the venue calls it filled with the rest. What
/// comes after that is counted, and it shows that somebody has made the order larger.
#[test]
fn t_fsm_369_an_execution_above_the_end_that_the_venue_named_asks_again() {
    let (mut desk, order_id, _, status) = ended_sells().last().unwrap();
    desk.step(a_sold(2, 1));
    desk.step(answered(order_id, status, 1));
    assert_eq!(desk.state(order_id), OrderState::Filled);
    assert_eq!(desk.sums(order_id), (1, 0, 0));
    let step = desk.step(sold("late", 1));
    let [Event::ExecutionConfirmed(_), Event::OrderUnknown(_)] = events(&step)[..] else {
        panic!("{step:?}");
    };
    assert_eq!(desk.state(order_id), LARGER);
    assert_eq!(desk.sums(order_id), (2, 0, 0));
}

fn more(qty: u32) -> OrderTerms {
    terms(Side::Sell, qty, 160)
}

/// The engine's sell of 4 of the 7 that are held has filled.
fn sold_four_of_seven() -> (Desk, OrderId) {
    let mut cycle = Cycle::holding(7);
    cycle.protects(4);
    let order_id = cycle.orders[1];
    cycle.desk.step(said(order_id, ReportedStatus::Working, 0));
    cycle.fills(2, "S1", -4, 160, 2);
    assert_eq!(cycle.desk.state(order_id), OrderState::Filled);
    (cycle.desk, order_id)
}

/// Why the engine has asked the venue to cancel the order.
fn cancels(desk: &Desk, order_id: OrderId) -> Vec<CancelCause> {
    let events = desk.journal.iter().map(|record| &record.event);
    let causes = events.filter_map(|event| match event {
        Event::OrderCancelRequested(it) if it.order_id == order_id => Some(it.cause),
        _ => None,
    });
    causes.collect()
}

fn has_room(desk: &Desk, order_id: OrderId) -> i64 {
    let bound = desk.account.bound();
    let trade_id = desk.account.order(order_id).unwrap().created().trade_id;
    let share = desk.account.trades.ledger.get(trade_id).unwrap();
    bound.room(share, OrderPurpose::Exit(OrderMark::OwnerFlatten), None)
}

/// Scenario 115: the venue shows it working for 7, with 4 filled or without a count. The rest
/// counts at once and is cancelled, also after a restart.
#[test]
fn t_fsm_367_a_filled_sell_that_was_made_larger_counts_again_and_is_cancelled() {
    for filled in [Some(4), None] {
        for restarts in [false, true] {
            let (mut desk, order_id) = sold_four_of_seven();
            assert_eq!(has_room(&desk, order_id), 3);
            if restarts {
                desk.restart();
            }
            let word = OrderReport {
                filled: filled.map(Qty::new),
                ..shown(order_id, ReportSource::Stream, more(7), 0)
            };
            desk.step(told(word));
            assert_eq!(cancels(&desk, order_id), [CancelCause::CameBack]);
            assert_eq!(desk.sums(order_id), (4, 3, 0));
            let order = desk.account.order(order_id).unwrap();
            assert!(order.came_back());
            assert_eq!(order.terms().qty.get(), 7);
            assert_eq!(has_room(&desk, order_id), 0);
        }
    }
}

/// Fewer filled than the ledger has is an old word, and so is one that shows nothing open.
#[test]
fn t_fsm_367_an_old_word_brings_no_filled_order_back() {
    let (mut desk, order_id) = sold_four_of_seven();
    for (qty, filled) in [(7, 3), (7, 0), (4, 4), (4, 3), (7, 7)] {
        let word = shown(order_id, ReportSource::Stream, more(qty), filled);
        assert_eq!(desk.step(told(word)), Step::default(), "{qty} {filled}");
    }
    assert_eq!(desk.state(order_id), OrderState::Filled);
}

/// Scenario 115: an execution above the 4 comes first. Nobody knows how much more can fill, so no
/// second sell goes out and the trade does not end before the answer.
#[test]
fn t_fsm_369_an_execution_above_the_order_asks_the_venue_and_leaves_no_room() {
    for (restarts, is_known) in [(false, false), (true, false), (false, true), (true, true)] {
        let (mut desk, order_id) = sold_four_of_seven();
        let step = desk.step(heard_of(fill(2, "S2", -1, 160, 3)));
        let is_unknown = |it: &&Event| matches!(it, Event::OrderUnknown(_));
        assert_eq!(events(&step).iter().filter(is_unknown).count(), 1);
        assert_eq!(step.queries.len(), 1, "it is asked for at once");
        assert_eq!(desk.state(order_id), LARGER);
        if is_known {
            desk.step(What::Acknowledge(acknowledged(order_id, 0)));
            assert_eq!(desk.state(order_id), OrderState::UnknownOwnerAcknowledged);
        }
        if restarts {
            desk.restart();
        }
        assert!(has_room(&desk, order_id) <= 0);
        // A reason that lists the sells names it with all that is still held.
        let reason = desk.account.bound().sell_overlap(&super::trade::exposure());
        let EvidenceValue::Items(sells) = &reason.evidence["sells"] else {
            panic!("{reason:?}");
        };
        let name = super::super::sell_bound::in_full(order_id);
        assert_eq!(sells.len(), 1);
        assert_eq!(sells[0]["order"], EvidenceValue::Text(name));
        assert_eq!(sells[0]["qty"], EvidenceValue::Integer(2));

        let mut works = desk.copy();
        let word = shown(order_id, ReportSource::Query, more(7), 5);
        works.step(told(word));
        assert_eq!(cancels(&works, order_id), [CancelCause::CameBack]);
        assert_eq!(works.sums(order_id), (5, 2, 0));
        assert_eq!(has_room(&works, order_id), 0);

        desk.step(named_answer(order_id, ReportedStatus::Filled, 5));
        assert_eq!(desk.sums(order_id), (5, 0, 0));
        assert_eq!(has_room(&desk, order_id), 2);
    }
}

/// All that was held is sold by it. The trade stays open until the venue has answered.
#[test]
fn t_fsm_369_a_trade_does_not_end_while_a_sell_of_it_can_be_larger() {
    let mut cycle = Cycle::holding(7);
    cycle.exits(4);
    cycle.fills(2, "S1", -4, 420, 2);
    cycle.fills(2, "S2", -3, 420, 3);
    let waits = cycle.does(holds(0));
    assert!(!waits.contains(&"T1 FLAT_PENDING_FINAL".to_owned()));
    cycle.is_whole(2, 7);
    let ends = cycle.does(holds(0));
    assert!(
        ends.contains(&"T1 FLAT_PENDING_FINAL".to_owned()),
        "{ends:?}"
    );
}

/// Every execution of a filled order is in the ledger, so no message says anything new.
#[test]
fn a_filled_order_does_not_come_back_by_a_message() {
    let (mut desk, order_id, _, _) = ended_sells().last().unwrap();
    for status in every_status() {
        for source in [ReportSource::Stream, ReportSource::Query] {
            let word = OrderReport {
                answer_to: answer_to(source),
                ..report(order_id, status.clone(), 3)
            };
            assert_eq!(desk.step(told(word)), Step::default());
        }
    }
    let filled = None;
    let works = report(order_id, ReportedStatus::Working, 3);
    let without_a_count = OrderReport { filled, ..works };
    assert_eq!(desk.step(told(without_a_count)), Step::default());
    assert_eq!(desk.state(order_id), OrderState::Filled);
}

/// The other words say nothing about an order that has ended either.
#[test]
fn an_order_that_has_ended_hears_only_that_it_works() {
    for (desk, order_id, state) in ended_orders() {
        for status in every_status() {
            if status == ReportedStatus::Working {
                continue;
            }
            let mut desk = desk.copy();
            let filled = desk.sums(order_id).0;
            let step = desk.step(said(order_id, status, filled.into()));
            assert_eq!(step, Step::default());
            assert_eq!(desk.state(order_id), state);
        }
    }
}

/// What an order of a trade that is over still fills goes to the trade that continues it. So that
/// one waits for the order too, here one that is unknown again.
#[test]
fn t_fsm_017_an_unknown_order_of_an_earlier_trade_keeps_the_next_one_from_its_end() {
    let mut cycle = Cycle::closed(10);
    let late = cycle.corrects(2, fill(2, "S1", -8, 420, 2));
    assert_eq!(late[..2], ["T2 PLANNED after T1", "S1.2 T2"]);
    assert_eq!(cycle.desk.state(cycle.orders[1]), MISSING);
    cycle.exits(2);
    cycle.fills(3, "S2", -2, 420, 3);
    cycle.has_ended(3, 2);
    cycle.pays("S2", 100);
    let receipts = cycle.issued.len();
    for _ in 0..2 {
        assert_eq!(cycle.does(holds(0)), NOTHING);
        assert_eq!(cycle.waits(86_400), NOTHING);
    }
    assert_eq!(cycle.issued.len(), receipts);

    cycle.has_ended(2, 8);
    let end = cycle.does(holds(0));
    assert_eq!(end.first().unwrap(), "T2 FLAT_PENDING_FINAL");
    assert_eq!(end.last().unwrap(), "T2 CLOSED_FINAL");
}

/// The same with an order that has come back and works.
#[test]
fn t_fsm_017_an_order_that_came_back_keeps_the_next_trade_from_its_end() {
    let mut cycle = Cycle::working(12);
    cycle.fills(1, "B1", 10, 400, 1);
    cycle.does(ends(1, 10));
    cycle.exits(10);
    cycle.fills(2, "S1", -10, 420, 2);
    cycle.pays("B1", 100);
    cycle.pays("S1", 100);
    assert_eq!(cycle.does(holds(0)).last().unwrap(), "T1 CLOSED_FINAL");

    let late = cycle.fills(1, "B2", 1, 400, 3);
    assert_eq!(late[..2], ["T2 PLANNED after T1", "B2.1 T2"]);
    assert_eq!(cycle.desk.state(cycle.orders[0]), OrderState::Partial);
    cycle.exits(1);
    cycle.fills(3, "S2", -1, 420, 4);
    cycle.pays("B2", 100);
    cycle.pays("S2", 100);
    assert_eq!(cycle.does(holds(0)), ["T2 FLAT_ENTRY_WORKING"]);
    assert_eq!(cycle.waits(86_400), NOTHING);

    assert_eq!(cycle.does(ends(1, 11)), ["asks"]);
    let end = cycle.does(holds(0));
    assert_eq!(end.first().unwrap(), "T2 FLAT_PENDING_FINAL");
    assert_eq!(end.last().unwrap(), "T2 CLOSED_FINAL");
}

/// A correction of a trade that is final: its contract takes no entry until the venue has answered,
/// whatever the answer is, and the final receipt stays as it was.
#[test]
fn t_fsm_362_a_final_trade_blocks_its_contract_until_the_venue_has_answered() {
    let enters = |cycle: &mut Cycle| {
        let expires_at = TsNs(START + cycle.desk.now + APPROVED_FOR);
        let approved = Intent {
            expires_at,
            ..intent(5)
        };
        cycle.desk.step(entry(approved)).refused
    };
    let blocked = || {
        let text = |value: &str| EvidenceValue::Text(value.to_owned());
        let evidence = [("venue", text("IBKR")), ("contract", text(CONTRACT))];
        Some(Refusal::Because(Reason::new(
            ReasonCode::OrderUnknown,
            evidence,
        )))
    };
    for (status, state) in [
        (ReportedStatus::Cancelled, OrderState::Cancelled),
        (ReportedStatus::Working, OrderState::Partial),
    ] {
        let mut cycle = Cycle::closed(10);
        let final_receipt = cycle.issued.last().unwrap().clone();
        cycle.corrects(2, fill(2, "S1", -8, 420, 2));
        let order_id = cycle.orders[1];
        assert_eq!(enters(&mut cycle), blocked());
        // No answer at all changes nothing about it.
        cycle.waits(86_400);
        assert_eq!(cycle.desk.state(order_id), MISSING);
        assert_eq!(enters(&mut cycle), blocked());

        // Every question that is open is answered.
        for _ in 0..2 {
            cycle.does(answered(order_id, status.clone(), 8));
        }
        assert_eq!(cycle.desk.state(order_id), state);
        assert_eq!(enters(&mut cycle), None);
        let of_the_trade = |it: &&ReceiptIssued| it.trade_id == final_receipt.trade_id;
        let last = cycle.issued.iter().rfind(of_the_trade);
        assert_eq!(last, Some(&final_receipt));
    }
}

#[test]
fn an_order_that_came_back_ends_like_any_other() {
    let (mut desk, order_id, _, _) = ended_sells().next().unwrap();
    desk.step(said(order_id, ReportedStatus::Working, 3));
    let step = desk.step(said(order_id, ReportedStatus::Cancelled, 3));
    let cancelled = Event::OrderCancelled(OrderCancelled {
        order_id,
        venue_code: None,
        venue_text: None,
        host_ids: vec![],
    });
    assert_eq!(events(&step), [cancelled, released(order_id)]);
}
