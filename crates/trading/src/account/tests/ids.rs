//! An order that the venue names by more than one id of its own (05 §1a, `native_host_ids`).

use super::unknown::settled_with_the_broker;
use super::*;

/// The venues that can say what became of an order that had an answer.
const LOOKUPS: [OrderLookup; 3] = [
    OrderLookup::ByNativeId,
    OrderLookup::ByClientRef,
    OrderLookup::ByHostId,
];

/// An entry of 10 that works under these ids.
fn working_as(lookup: OrderLookup, host_ids: &[&str]) -> (Desk, OrderId) {
    let mut desk = Desk::new();
    desk.capabilities.lookup = lookup;
    let (order_id, record) = desk.enter(intent(10));
    desk.step(What::Release(record));
    let ack = report(order_id, ReportedStatus::Working, 0);
    desk.step(with_host_ids(ack, host_ids));
    assert_eq!(desk.state(order_id), OrderState::Acked);
    (desk, order_id)
}

fn ended(order_id: OrderId, source: ReportSource, host_ids: &[&str]) -> What {
    let answer_to = answer_to(source);
    let report = OrderReport {
        answer_to,
        ..report(order_id, ReportedStatus::Cancelled, 0)
    };
    with_host_ids(report, host_ids)
}

const STREAM: ReportSource = ReportSource::Stream;
const ANSWER: ReportSource = ReportSource::Query;

/// The same order after a change to a lower price, which put Y in the place of X.
fn renamed(lookup: OrderLookup) -> (Desk, OrderId) {
    let (mut desk, order_id) = working_as(lookup, &["X"]);
    desk.change(order_id, 10, 110);
    let new = shown(order_id, STREAM, terms(Side::Buy, 10, 110), 0);
    desk.step(with_host_ids(new, &["Y"]));
    assert_eq!(desk.state(order_id), OrderState::Acked);
    (desk, order_id)
}

/// T-FSM-162: an id that another one has replaced can end while the order works. The end of the one
/// that works is that of the order. One that names no id, or a new one, can be that of the old one.
#[test]
fn t_fsm_162_the_end_of_an_older_id_is_not_the_end_of_the_order() {
    for lookup in LOOKUPS {
        let (mut works, order_id) = renamed(lookup);
        let question = asked_for(order_id, 1, &["X", "Y"]);
        // What the order is has to be asked then, until an answer has come.
        let step = works.step(ended(order_id, STREAM, &["X"]));
        assert_eq!(step, only_asks(vec![question.clone()]));
        let again = works.step(ended(order_id, STREAM, &["X"]));
        assert_eq!(again, Step::default());
        assert_eq!(works.wait(ACK_TIMEOUT), only_asks(vec![question.clone()]));
        let step = works.step(ended(order_id, ANSWER, &["X"]));
        assert_eq!(step, Step::default());
        assert_eq!(works.wait(ACK_TIMEOUT - 1), Step::default());
        assert_eq!(works.wait(1), only_asks(vec![question.clone()]));
        assert_eq!(works.state(order_id), OrderState::Acked);
        assert_eq!(works.sums(order_id), (0, 10, 240));
        // Nothing more fills under an id that has ended, so its terms count for nothing. More that
        // has filled than the ledger has counts at once (ADR-0055, point 4).
        for (filled, sums) in [(0, (0, 10, 240)), (11, (0, 11, 264))] {
            let mut more = works.copy();
            let old = shown(order_id, STREAM, terms(Side::Buy, 12, 120), filled);
            let status = ReportedStatus::Cancelled;
            more.step(with_host_ids(OrderReport { status, ..old }, &["X"]));
            assert_eq!(more.sums(order_id), sums);
        }
        for (host_ids, names_the_order) in [
            (&["Y"][..], true),
            (&["X", "Y"], true),
            (&["X", "Z"], false),
            (&["Z"], false),
            (&[], false),
        ] {
            let mut desk = works.copy();
            desk.step(ended(order_id, STREAM, host_ids));
            let has_ended = desk.state(order_id) == OrderState::Cancelled;
            let keeps_its_id = lookup == OrderLookup::ByNativeId;
            assert_eq!(has_ended, names_the_order || keeps_its_id, "{host_ids:?}");
        }

        let mut watched = works;
        watched.restart();
        let resolved = settled_with_the_broker(order_id, "T-1");
        watched.step(What::ResolvedOffPlatform(resolved));
        assert_eq!(
            watched.step(ended(order_id, ANSWER, &["X"])),
            Step::default()
        );
        assert_eq!(watched.state(order_id), OrderState::OffPlatformResolved);
        assert_eq!(watched.sums(order_id), (0, 10, 240));
        assert_eq!(watched.wait(ACK_TIMEOUT), only_asks(vec![question]));
        for host_ids in [&["Y"][..], &["X", "Y"]] {
            let mut desk = watched.copy();
            desk.step(ended(order_id, ANSWER, host_ids));
            assert_eq!(desk.state(order_id), OrderState::Cancelled);
            assert_eq!(desk.sums(order_id), (0, 0, 0));
        }
    }
}

/// The time of the next question runs from the last one, and not from its answer.
#[test]
fn t_fsm_162_an_answer_does_not_put_the_next_question_off() {
    let (mut desk, order_id) = renamed(OrderLookup::ByHostId);
    let question = asked_for(order_id, 1, &["X", "Y"]);
    let step = desk.step(ended(order_id, STREAM, &["X"]));
    assert_eq!(step, only_asks(vec![question.clone()]));
    desk.wait(1);
    let step = desk.step(ended(order_id, ANSWER, &["X"]));
    assert_eq!(step, Step::default());
    assert_eq!(desk.wait(ACK_TIMEOUT - 2), Step::default());
    assert_eq!(desk.wait(1), only_asks(vec![question]));
}

/// The end of the old id can come before the new one is known, so as long as the change is open it
/// says nothing about the order. An end that names no id can be that of the old one too.
#[test]
fn t_fsm_037_the_old_id_can_end_before_the_new_one_is_known() {
    for (lookup, of_the_old) in [
        (OrderLookup::ByClientRef, &["X"][..]),
        (OrderLookup::ByClientRef, &[]),
        (OrderLookup::ByHostId, &["X"]),
        (OrderLookup::ByHostId, &[]),
    ] {
        let changing = || {
            let (mut desk, order_id) = working_as(lookup, &["X"]);
            desk.change(order_id, 5, 110);
            desk.step(ended(order_id, STREAM, of_the_old));
            assert_eq!(desk.state(order_id), OrderState::ReplacePending);
            assert_eq!(desk.sums(order_id), (0, 10, 240));
            (desk, order_id)
        };
        let new = |order_id| shown(order_id, STREAM, terms(Side::Buy, 5, 110), 0);

        let (mut changed, order_id) = changing();
        changed.step(with_host_ids(new(order_id), &["X", "Y"]));
        assert_eq!(changed.state(order_id), OrderState::Acked);
        assert_eq!(changed.sums(order_id), (0, 5, 120));
        changed.step(ended(order_id, STREAM, &["X"]));
        assert_eq!(changed.state(order_id), OrderState::Acked);
        changed.step(ended(order_id, STREAM, &["Y"]));
        assert_eq!(changed.state(order_id), OrderState::Cancelled);

        // It was refused, and the end before it can be that of the order (T-FSM-038). So the
        // refusal does not show that the order works, and the venue is asked again.
        let (mut refused, order_id) = changing();
        let question = asked_for(order_id, 1, &["X"]);
        let step = refused.step(said(order_id, ReportedStatus::ChangeRefused, 0));
        assert_eq!(step, only_asks(vec![question]));
        assert_eq!(refused.state(order_id), OrderState::ReplacePending);
        refused.step(ended(order_id, ANSWER, &["X"]));
        assert_eq!(refused.state(order_id), OrderState::Cancelled);

        // Nobody knows whether it took effect, also after a restart.
        let (mut unsettled, order_id) = changing();
        unsettled.wait(2 * ACK_TIMEOUT);
        unsettled.wait(ACK_TIMEOUT);
        let mut restarted = unsettled.copy();
        restarted.restart();
        for mut desk in [unsettled, restarted] {
            desk.step(ended(order_id, STREAM, of_the_old));
            assert!(matches!(desk.state(order_id), OrderState::Unknown(_)));
            assert_eq!(desk.sums(order_id), (0, 10, 240));
            // The answer to a question for the order is about the order itself (T-FSM-232), unless
            // a newer id is known.
            let mut renamed = desk.copy();
            desk.step(ended(order_id, ANSWER, &["X"]));
            assert_eq!(desk.state(order_id), OrderState::Cancelled);
            let word = report(order_id, ReportedStatus::CancelRefused, 0);
            renamed.step(with_host_ids(word, &["Y"]));
            renamed.step(ended(order_id, ANSWER, &["X"]));
            assert!(matches!(renamed.state(order_id), OrderState::Unknown(_)));
            renamed.asks_for(order_id);
            renamed.step(ended(order_id, ANSWER, &["Y"]));
            assert_eq!(renamed.state(order_id), OrderState::Cancelled);
        }
    }
}

/// A change can have an id of its own before the venue refuses it. The end of that one comes in the
/// stream while the order works on under the older id. An end that names no id can be the same.
#[test]
fn t_fsm_038_the_end_of_the_id_of_a_refused_change_is_not_the_end_of_the_order() {
    for lookup in [OrderLookup::ByClientRef, OrderLookup::ByHostId] {
        let (mut desk, order_id) = working_as(lookup, &["X"]);
        desk.change(order_id, 5, 110);
        let refusal = report(order_id, ReportedStatus::ChangeRefused, 0);
        desk.step(with_host_ids(refusal, &["Y"]));
        assert_eq!(desk.state(order_id), OrderState::Acked);
        let question = asked_for(order_id, 1, &["X", "Y"]);
        for of_the_change in [&["Y"][..], &[]] {
            let mut desk = desk.copy();
            let mut restarted = desk.copy();
            let step = desk.step(ended(order_id, STREAM, of_the_change));
            assert_eq!(step, only_asks(vec![question.clone()]));
            let works = OrderReport {
                answer_to: Some(NO),
                ..report(order_id, ReportedStatus::Working, 0)
            };
            // This answer does not say which of the two has ended.
            let mut unnamed = desk.copy();
            unnamed.step(ended(order_id, ANSWER, &[]));
            assert_eq!(unnamed.state(order_id), OrderState::Acked);

            desk.step(with_host_ids(works, &["X"]));
            assert_eq!(desk.wait(ACK_TIMEOUT), Step::default());
            assert_eq!(desk.state(order_id), OrderState::Acked);
            assert_eq!(desk.sums(order_id), (0, 10, 240));

            restarted.restart();
            restarted.step(ended(order_id, STREAM, of_the_change));
            assert!(matches!(restarted.state(order_id), OrderState::Unknown(_)));
            assert_eq!(restarted.sums(order_id), (0, 10, 240));
        }
        // No other id can work any more.
        desk.step(ended(order_id, STREAM, &["X", "Y"]));
        assert_eq!(desk.state(order_id), OrderState::Cancelled);
    }
    // With one id nothing else can work, and the number of the engine names the order itself.
    // An end that names none can be that of the change all the same.
    for (lookup, host_ids, ends_without) in [
        (OrderLookup::ByHostId, &["X"][..], false),
        (OrderLookup::ByNativeId, &["Y"], true),
    ] {
        for (of_the_end, is_over) in [(host_ids, true), (&[], ends_without)] {
            let (mut desk, order_id) = working_as(lookup, &["X"]);
            desk.change(order_id, 5, 110);
            let refusal = report(order_id, ReportedStatus::ChangeRefused, 0);
            desk.step(with_host_ids(refusal, host_ids));
            desk.step(ended(order_id, STREAM, of_the_end));
            let has_ended = desk.state(order_id) == OrderState::Cancelled;
            assert_eq!(has_ended, is_over, "{lookup:?} {of_the_end:?}");
        }
    }
}

/// The refusal did not name the id of the change. When the end of that one brings it, it is another
/// one than the id under which the order works on.
#[test]
fn t_fsm_038_an_end_that_brings_the_id_of_the_refused_change_ends_nothing() {
    for lookup in [OrderLookup::ByClientRef, OrderLookup::ByHostId] {
        let (mut desk, order_id) = working_as(lookup, &["X"]);
        desk.change(order_id, 5, 110);
        desk.step(said(order_id, ReportedStatus::ChangeRefused, 0));
        desk.step(ended(order_id, STREAM, &["Y"]));
        assert_eq!(desk.state(order_id), OrderState::Acked);
        assert_eq!(desk.sums(order_id), (0, 10, 240));
    }
}

/// The answer to a question ends the order by its newest id, but not by one that can be that of the
/// refused change. It came with the refusal, after it, or with the end itself.
#[test]
fn t_fsm_038_an_answer_with_the_id_of_the_refused_change_alone_does_not_end_the_order() {
    for lookup in [OrderLookup::ByClientRef, OrderLookup::ByHostId] {
        for came in ["with the refusal", "after it", "with the end"] {
            for restarts in [false, true] {
                let (mut desk, order_id) = working_as(lookup, &["X"]);
                desk.change(order_id, 5, 110);
                let refusal = report(order_id, ReportedStatus::ChangeRefused, 0);
                let of_refusal = if came == "with the refusal" {
                    &["Y"][..]
                } else {
                    &[]
                };
                desk.step(with_host_ids(refusal, of_refusal));
                if came == "after it" {
                    let works = report(order_id, ReportedStatus::Working, 0);
                    desk.step(with_host_ids(works, &["Y"]));
                }
                if restarts {
                    desk.restart();
                }
                // Only after a question is there an answer.
                desk.step(ended(order_id, STREAM, &["Y"]));
                desk.step(ended(order_id, ANSWER, &["Y"]));
                let state = desk.state(order_id);
                let case = format!("{lookup:?}, the id came {came}, restart {restarts}");
                assert_ne!(state, OrderState::Cancelled, "{case}");
                assert_eq!(desk.sums(order_id), (0, 10, 240));
                desk.wait(ACK_TIMEOUT);
                desk.step(ended(order_id, ANSWER, &["X", "Y"]));
                assert_eq!(desk.state(order_id), OrderState::Cancelled);
            }
        }
        // Both ids are from before the refusal, so the newest is the one that the order has.
        let (mut desk, order_id) = working_as(lookup, &["X", "Y"]);
        desk.change(order_id, 5, 110);
        desk.step(said(order_id, ReportedStatus::ChangeRefused, 0));
        desk.step(ended(order_id, STREAM, &["Y"]));
        assert_eq!(desk.state(order_id), OrderState::Acked);
        desk.step(ended(order_id, ANSWER, &["Y"]));
        assert_eq!(desk.state(order_id), OrderState::Cancelled);
    }
}

/// The answer itself can be the first word with the id of the refused change.
#[test]
fn t_fsm_038_an_answer_that_brings_the_id_of_the_refused_change_does_not_end_the_order() {
    for lookup in [OrderLookup::ByClientRef, OrderLookup::ByHostId] {
        let (mut desk, order_id) = working_as(lookup, &["X"]);
        desk.change(order_id, 5, 110);
        desk.step(said(order_id, ReportedStatus::ChangeRefused, 0));
        desk.asks_for(order_id);
        desk.step(ended(order_id, ANSWER, &["Y"]));
        assert_eq!(desk.state(order_id), OrderState::Acked);
        assert_eq!(desk.sums(order_id), (0, 10, 240));
    }
}

/// The id of the change can be known before the venue refuses it.
#[test]
fn t_fsm_038_an_id_from_between_the_change_and_its_refusal_does_not_end_the_order_alone() {
    for lookup in [OrderLookup::ByClientRef, OrderLookup::ByHostId] {
        for restarts in [false, true] {
            let (mut desk, order_id) = working_as(lookup, &["X"]);
            desk.change(order_id, 5, 110);
            desk.wait(ACK_TIMEOUT);
            let old = shown(order_id, ANSWER, terms(Side::Buy, 10, 120), 0);
            desk.step(with_host_ids(old, &["X", "Y"]));
            desk.step(said(order_id, ReportedStatus::ChangeRefused, 0));
            if restarts {
                desk.restart();
            }
            desk.asks_for(order_id);
            desk.step(ended(order_id, ANSWER, &["Y"]));
            assert_ne!(desk.state(order_id), OrderState::Cancelled);
            assert_eq!(desk.sums(order_id), (0, 10, 240));
        }
    }
}

/// The engine ended between the change and its refusal, so it does not know whether the change
/// counts. And at a venue that finds an order by the mark, it can lack the id from before.
#[test]
fn t_fsm_038_the_id_of_a_refused_change_ends_nothing_after_a_restart_or_as_the_only_one() {
    for (lookup, before, restarts) in [
        (OrderLookup::ByClientRef, &["X"][..], true),
        (OrderLookup::ByHostId, &["X"], true),
        (OrderLookup::ByClientRef, &[], false),
        (OrderLookup::ByClientRef, &[], true),
    ] {
        for source in [STREAM, ANSWER] {
            let (mut desk, order_id) = working_as(lookup, before);
            desk.change(order_id, 5, 110);
            if restarts {
                desk.restart();
            }
            let refusal = report(order_id, ReportedStatus::ChangeRefused, 0);
            desk.step(with_host_ids(refusal, &["Y"]));
            desk.asks_for(order_id);
            desk.step(ended(order_id, source, &["Y"]));
            // The answer about the order itself that names every id there is says that it is over.
            let is_over = before.is_empty() && source == ANSWER;
            let case = format!("{lookup:?} {before:?} {restarts} {source:?}");
            let has_ended = desk.state(order_id) == OrderState::Cancelled;
            assert_eq!(has_ended, is_over, "{case}");
            if !is_over {
                assert_eq!(desk.sums(order_id), (0, 10, 240), "{case}");
            }
        }
    }
}

/// An id that an earlier change has replaced works no more, so nobody has to name it.
#[test]
fn t_fsm_038_the_newest_id_from_before_the_change_and_the_later_ones_end_the_order() {
    for lookup in [OrderLookup::ByClientRef, OrderLookup::ByHostId] {
        let (mut desk, order_id) = working_as(lookup, &["X"]);
        desk.change(order_id, 8, 115);
        let new = shown(order_id, STREAM, terms(Side::Buy, 8, 115), 0);
        desk.step(with_host_ids(new, &["Y"]));
        desk.change(order_id, 5, 110);
        let refusal = report(order_id, ReportedStatus::ChangeRefused, 0);
        desk.step(with_host_ids(refusal, &["Z"]));
        for (of_the_end, is_over) in [
            (&["Z"][..], false),
            (&["X", "Z"], false),
            (&["Y", "Z"], true),
        ] {
            let mut desk = desk.copy();
            desk.asks_for(order_id);
            desk.step(ended(order_id, ANSWER, of_the_end));
            let has_ended = desk.state(order_id) == OrderState::Cancelled;
            assert_eq!(has_ended, is_over, "{of_the_end:?}");
        }
    }
}

/// As long as a change is open, the answer has to show the newest id as ended. One that names none
/// can be about an older one.
#[test]
fn t_fsm_232_an_answer_without_an_id_ends_nothing_while_a_change_is_open() {
    for lookup in [OrderLookup::ByClientRef, OrderLookup::ByHostId] {
        let (mut desk, order_id) = working_as(lookup, &["X"]);
        desk.change(order_id, 5, 110);
        desk.step(ended(order_id, STREAM, &["X"]));
        desk.step(ended(order_id, ANSWER, &[]));
        assert_eq!(desk.state(order_id), OrderState::ReplacePending);
        assert_eq!(desk.sums(order_id), (0, 10, 240));
        let question = asked_for(order_id, 1, &["X"]);
        assert_eq!(desk.wait(ACK_TIMEOUT).queries, [question]);
        desk.step(ended(order_id, ANSWER, &["X"]));
        assert_eq!(desk.state(order_id), OrderState::Cancelled);
    }
    // The venue has never named the order, so there is no id that the answer could show.
    let (mut desk, order_id) = working_as(OrderLookup::ByClientRef, &[]);
    desk.change(order_id, 5, 110);
    desk.step(ended(order_id, STREAM, &[]));
    assert_eq!(desk.state(order_id), OrderState::ReplacePending);
    desk.step(ended(order_id, ANSWER, &[]));
    assert_eq!(desk.state(order_id), OrderState::Cancelled);
}

/// The end of the new id can come while a question is on its way that left for the end of the old
/// one. Its answer can be from before that, so another question follows.
#[test]
fn t_fsm_037_an_end_after_the_question_needs_a_later_answer() {
    for lookup in [OrderLookup::ByClientRef, OrderLookup::ByHostId] {
        let (mut desk, order_id) = working_as(lookup, &["X"]);
        desk.change(order_id, 5, 110);
        assert_eq!(desk.step(ended(order_id, STREAM, &["X"])).queries.len(), 1);
        assert_eq!(desk.step(ended(order_id, STREAM, &["Y"])).queries, []);
        desk.step(answered(order_id, ReportedStatus::NotFound, 0));
        // The confirmation names an id that has ended, so it does not show that the order works.
        let working = shown(order_id, STREAM, terms(Side::Buy, 5, 110), 0);
        desk.step(with_host_ids(working, &["Y"]));
        assert_eq!(desk.state(order_id), OrderState::ReplacePending);
        assert_eq!(desk.wait(ACK_TIMEOUT).queries.len(), 1);
        desk.step(ended(order_id, ANSWER, &["Y"]));
        assert_eq!(desk.state(order_id), OrderState::Cancelled);
        assert_eq!(desk.wait(ACK_TIMEOUT).queries, []);
    }
}

/// A word that the order works is an old one when it is from before the last end of the order. The
/// end of an id that another one has replaced is none of these.
#[test]
fn t_fsm_312_only_the_ends_of_the_order_itself_say_which_word_is_an_old_one() {
    for (second, comes_back) in [("X", true), ("Y", false)] {
        let (mut desk, order_id) = renamed(OrderLookup::ByHostId);
        let mut says = |status, id, time| {
            let venue_ts = Some(TsNs(START + time));
            let word = OrderReport {
                venue_ts,
                ..report(order_id, status, 0)
            };
            desk.step(with_host_ids(word, &[id]))
        };
        says(ReportedStatus::Cancelled, "Y", 100);
        says(ReportedStatus::Cancelled, second, 200);
        says(ReportedStatus::Working, "Y", 150);
        let order = desk.account.order(order_id).unwrap();
        assert_eq!(order.came_back(), comes_back, "{second}");
    }
}

/// The number that the engine gave names the order before and after a change (05 §1a).
#[test]
fn t_fsm_247_a_venue_that_finds_an_order_by_its_number_ends_it_during_a_change() {
    let (mut desk, order_id) = working_as(OrderLookup::ByNativeId, &["X"]);
    desk.change(order_id, 5, 110);
    desk.step(ended(order_id, STREAM, &["X"]));
    assert_eq!(desk.state(order_id), OrderState::Cancelled);
}

/// 05 §1a: each id is recorded when the venue reports it. A repeated word brings it as well.
#[test]
fn t_fsm_145_an_id_that_comes_with_a_repeated_word_has_a_record() {
    let word = |order_id, filled, host_ids: &[&str]| {
        with_host_ids(report(order_id, ReportedStatus::Working, filled), host_ids)
    };
    for lookup in LOOKUPS {
        for part in [0, 4] {
            let (mut desk, order_id) = working_as(lookup, &["X"]);
            let mut state = WorkingState::Acked;
            if part > 0 {
                desk.step(filled("a", part));
                state = WorkingState::Partial;
            }
            assert_eq!(desk.step(word(order_id, part, &["X"])), Step::default());
            let step = desk.step(word(order_id, part, &["X", "Y"]));
            let works = AckOutcome::Works(state);
            let Event::OrderAcked(expected) =
                acked(&desk, order_id, works, terms(Side::Buy, 10, 120))
            else {
                panic!("an acknowledgement");
            };
            let host_ids = vec![native("Y")];
            let expected = Event::OrderAcked(OrderAcked {
                host_ids,
                ..expected
            });
            assert_eq!(only_records(&step), [expected]);
            assert_eq!(
                desk.step(word(order_id, part, &["X", "Y"])),
                Step::default()
            );
            let step = desk.restart();
            assert_eq!(step.queries, [asked_for(order_id, 1, &["X", "Y"])]);
        }
    }
}
