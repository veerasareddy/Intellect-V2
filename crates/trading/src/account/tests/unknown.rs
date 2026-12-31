//! An order of which nobody knows what became: what still counts, what is asked, what settles it.

use super::hold::under;
use super::trade::holds;
use super::*;
use intellect_core::event::{LateFillWatchReleased, OrderNotAccepted, WatchEvidence};
use intellect_core::trading_types::OrderEnd;

const BOTH_WAYS: [ReportSource; 2] = [ReportSource::Stream, ReportSource::Query];

/// A sell of 5 at 1.60 in each way that leads to UNKNOWN while the order can work at the venue.
fn unknown_sells() -> [(Desk, OrderId); 3] {
    let sell = |works: bool| {
        let mut desk = Desk::new();
        let (order_id, record) = desk.protect(5);
        desk.step(What::Release(record));
        if works {
            desk.step(said(order_id, ReportedStatus::Working, 0));
        }
        (desk, order_id)
    };
    let (mut unanswered, first) = sell(false);
    unanswered.wait(ACK_TIMEOUT);
    let (mut not_found, second) = sell(true);
    not_found.asks_for_all();
    not_found.step(listed(vec![]));
    let (mut not_cancelled, third) = sell(true);
    not_cancelled.cancel(third);
    not_cancelled.wait(ACK_TIMEOUT);
    let attempt = NonZeroU32::MIN;
    let all = [
        (unanswered, first, UnknownCause::SubmitUnanswered),
        (not_found, second, UnknownCause::NotFound { attempt }),
        (not_cancelled, third, UnknownCause::CancelUnanswered),
    ];
    all.map(|(desk, order_id, cause)| {
        assert_eq!(desk.state(order_id), OrderState::Unknown(cause));
        assert_eq!(desk.sums(order_id), (0, 5, 0));
        (desk, order_id)
    })
}

fn sells(qty: u32) -> OrderTerms {
    terms(Side::Sell, qty, 160)
}

/// ADR-0051, point 4: the larger quantity counts at once, and has a record.
#[test]
fn t_fsm_039_an_unknown_order_takes_over_the_larger_quantity_that_the_venue_shows() {
    for (desk, order_id) in unknown_sells() {
        for source in BOTH_WAYS {
            let mut desk = desk.copy();
            let step = desk.step(told(shown(order_id, source, sells(8), 0)));
            assert_eq!(desk.sums(order_id), (0, 8, 0));
            let works = AckOutcome::Works(WorkingState::Acked);
            assert_eq!(events(&step)[0], acked(&desk, order_id, works, sells(8)));

            desk.step(sold("a", 5));
            assert_ne!(desk.state(order_id), OrderState::Filled);
            assert_eq!(desk.sums(order_id), (5, 3, 0));
            desk.step(sold("b", 3));
            assert_eq!(desk.state(order_id), OrderState::Filled);
            assert_eq!(desk.sums(order_id), (8, 0, 0));
        }
    }
}

/// A word that settles nothing can be the only one that shows them.
#[test]
fn an_unknown_order_takes_them_over_from_a_word_that_settles_nothing() {
    for status in [
        ReportedStatus::CancelRefused,
        ReportedStatus::ChangeRefused,
        ReportedStatus::Unlisted,
        ReportedStatus::NotFound,
        ReportedStatus::NotAccepted,
    ] {
        for (desk, order_id) in unknown_sells() {
            for source in BOTH_WAYS {
                let mut desk = desk.copy();
                let more = OrderReport {
                    status: status.clone(),
                    ..shown(order_id, source, sells(8), 0)
                };
                let step = desk.step(told(more));
                assert_eq!(desk.sums(order_id), (0, 8, 0), "{status:?}");
                let Event::OrderUnknown(unknown) = &events(&step)[0] else {
                    panic!("{step:?}");
                };
                assert_eq!(unknown.counted_qty, 8);
                assert!(matches!(desk.state(order_id), OrderState::Unknown(_)));
            }
        }
    }
}

pub(super) fn acknowledged(order_id: OrderId, dollars: i128) -> OrderOwnerAcknowledged {
    OrderOwnerAcknowledged {
        order_id,
        worst_case: usd(dollars),
    }
}

pub(super) fn settled_with_the_broker(
    order_id: OrderId,
    broker_reference: &str,
) -> OrderResolvedOffPlatform {
    OrderResolvedOffPlatform {
        order_id,
        broker_reference: broker_reference.to_owned(),
        note: String::new(),
    }
}

/// An entry of `qty` contracts whose submit has no answer.
fn unanswered(qty: u32) -> (Desk, OrderId) {
    let mut desk = Desk::new();
    let (order_id, record) = desk.enter(intent(qty));
    desk.step(What::Release(record));
    desk.wait(ACK_TIMEOUT);
    let cause = UnknownCause::SubmitUnanswered;
    assert_eq!(desk.state(order_id), OrderState::Unknown(cause));
    (desk, order_id)
}

/// An entry of 10 of which nobody knows what became, before and after the owner knows the risk.
fn unknown_entries() -> [(Desk, OrderId); 2] {
    let (mut known, order_id) = unanswered(10);
    known.step(What::Acknowledge(acknowledged(order_id, 240)));
    let state = known.state(order_id);
    assert_eq!(state, OrderState::UnknownOwnerAcknowledged);
    [unanswered(10), (known, order_id)]
}

/// Such an entry after the owner has settled it with the broker.
fn a_watch(qty: u32) -> (Desk, OrderId) {
    let (mut desk, order_id) = unanswered(qty);
    let resolved = settled_with_the_broker(order_id, "T-1");
    desk.step(What::ResolvedOffPlatform(resolved));
    assert_eq!(desk.state(order_id), OrderState::OffPlatformResolved);
    (desk, order_id)
}

/// Asks for an entry of 10 that is approved now.
pub(super) fn enters(desk: &mut Desk, contract: &str) -> Step {
    let mut intent = Intent {
        expires_at: TsNs(START + desk.now + APPROVED_FOR),
        ..intent(10)
    };
    let Entry::Manual { ticket, .. } = &mut intent.entry else {
        panic!("{intent:?}");
    };
    ticket.contract = contract.parse().unwrap();
    desk.step(entry(intent))
}

/// No entry goes out on the contract of the order.
fn blocks_its_contract(desk: &Desk) -> bool {
    let mut desk = desk.copy();
    let step = enters(&mut desk, CONTRACT);
    let evidence = [
        ("venue", EvidenceValue::Text("IBKR".to_owned())),
        ("contract", EvidenceValue::Text(CONTRACT.to_owned())),
    ];
    let reason = Reason::new(ReasonCode::OrderUnknown, evidence);
    assert!(reason.fits_schema());
    let is_blocked = step == not_done(Refusal::Because(reason));
    assert!(is_blocked || step.refused.is_none(), "{step:?}");
    is_blocked
}

fn rejected() -> ReportedStatus {
    ReportedStatus::Rejected {
        class: RejectClass::Permanent,
        reason: reason(),
    }
}

/// The ends that the venue names of an order that has not filled as a whole.
fn ends() -> [(ReportedStatus, OrderEnd); 3] {
    let class = RejectClass::Permanent;
    [
        (ReportedStatus::Cancelled, OrderEnd::Cancelled),
        (rejected(), OrderEnd::Rejected(class)),
        (ReportedStatus::Expired, OrderEnd::Expired),
    ]
}

/// The record of the end of a watch, with the ids that came with it.
fn watch_released(order_id: OrderId, end: OrderEnd, host_ids: &[&str]) -> Event {
    let host_ids = host_ids.iter().map(|id| native(id)).collect();
    Event::LateFillWatchReleased(LateFillWatchReleased {
        order_id,
        evidence: WatchEvidence::OrderEnded { end, host_ids },
    })
}

/// Time leads to the next question and to nothing else, also long after the contract has expired
/// and the time of the broker for its reports is over.
#[test]
fn t_a_026_no_time_ends_an_order_of_unknown_fate() {
    let all = unknown_entries().into_iter().chain(unknown_sells());
    for (mut desk, order_id) in all.chain([a_watch(10)]) {
        let (state, sums) = (desk.state(order_id), desk.sums(order_id));
        let end = CLOSE + SETTLEMENT_REPORT;
        for time in [1, ACK_TIMEOUT, MIN_SETTLE, CLOSE, end, end] {
            let step = desk.wait(time);
            // The trade of a sell holds contracts, and says that they have expired.
            assert_eq!((events(&step), &step.commands), (vec![], &vec![]));
            assert_eq!(step.queries.is_empty(), time == 1);
            assert_eq!((desk.state(order_id), desk.sums(order_id)), (state, sums));
        }
    }
}

/// Stops and exits go on, and so does every other contract.
#[test]
fn an_order_of_unknown_fate_keeps_new_entries_off_its_contract_alone() {
    let all = unknown_entries().into_iter().chain([a_watch(10)]);
    for (mut desk, _) in all {
        assert!(blocks_its_contract(&desk));
        let purpose = OrderPurpose::Protect(OrderMark::FillProtection);
        assert_eq!(desk.sell(purpose, 5).refused, None);
        let step = enters(&mut desk, "SPY:SPY:20261112:591:C");
        assert_eq!(step.refused, None);
    }
    let (desk, _) = Desk::with_order(OrderState::Submitting);
    assert!(!blocks_its_contract(&desk));
}

/// The word that it has filled is no execution. The history brings them.
#[test]
fn t_fsm_040_an_unknown_order_that_has_filled_ends_with_its_executions() {
    for source in BOTH_WAYS {
        for (mut desk, order_id) in unknown_entries() {
            let word = OrderReport {
                answer_to: answer_to(source),
                ..report(order_id, ReportedStatus::Filled, 10)
            };
            let step = desk.step(told(word));
            assert_eq!(desk.sums(order_id), (0, 10, 240));
            assert!(step.queries.contains(&history()));
            assert!(blocks_its_contract(&desk));
            desk.step(the_history(vec![execution("a", 4), execution("b", 6)]));
            assert_eq!(desk.state(order_id), OrderState::Filled);
            assert_eq!(desk.sums(order_id), (10, 0, 0));
            assert!(!blocks_its_contract(&desk));
        }
    }
}

#[test]
fn t_fsm_254_an_execution_that_does_not_complete_it_leaves_an_order_unknown() {
    for (mut desk, order_id) in unknown_entries() {
        let state = desk.state(order_id);
        desk.step(filled("a", 4));
        assert_eq!(desk.state(order_id), state);
        assert_eq!(desk.sums(order_id), (4, 6, 144));
        desk.step(filled("b", 6));
        assert_eq!(desk.state(order_id), OrderState::Filled);
        assert_eq!(desk.sums(order_id), (10, 0, 0));
    }
}

#[test]
fn t_fsm_041_an_order_that_the_venue_does_not_find_goes_on_counting() {
    for (mut desk, order_id) in unknown_entries() {
        let owner_acknowledged = desk.state(order_id) == OrderState::UnknownOwnerAcknowledged;
        for attempt in 1..=3 {
            let step = desk.step(answered(order_id, ReportedStatus::NotFound, 0));
            let attempt = NonZeroU32::new(attempt).unwrap();
            let cause = UnknownCause::NotFound { attempt };
            let not_found = OrderUnknown {
                owner_acknowledged,
                ..lost(&desk, order_id, cause, 10)
            };
            assert_eq!(events(&step), [Event::OrderUnknown(not_found)]);
            assert_eq!(desk.sums(order_id), (0, 10, 240));
            assert!(blocks_its_contract(&desk));
            let step = desk.wait(ACK_TIMEOUT);
            assert!(step.queries.contains(&asked_for(order_id, 1, &[])));
        }
    }
}

/// What T-FSM-140 names, each left out once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lacks {
    Nothing,
    /// The question left before the lookup of the venue had to have the order.
    SettleTime,
    /// The answer says only that nothing was found.
    Denial,
    /// The word is no answer to a question.
    Question,
    /// The venue is certified for no lookup.
    Lookup,
    History,
    Position,
}

#[test]
fn t_fsm_140_only_everything_together_proves_that_an_order_was_never_accepted() {
    for lacks in [
        Lacks::Nothing,
        Lacks::SettleTime,
        Lacks::Denial,
        Lacks::Question,
        Lacks::Lookup,
        Lacks::History,
        Lacks::Position,
    ] {
        for (mut desk, order_id) in unknown_entries() {
            if lacks == Lacks::Lookup {
                desk.capabilities.lookup = OrderLookup::ByNothing;
            }
            desk.step(answered(order_id, ReportedStatus::NotFound, 0));
            let missing = i64::from(lacks == Lacks::SettleTime);
            let step = desk.wait(MIN_SETTLE - ACK_TIMEOUT - missing);
            assert_eq!(step.queries, [asked_for(order_id, 1, &[])]);
            // The answer comes after that time either way.
            desk.now += 1;
            let step = desk.step(match lacks {
                Lacks::Denial => answered(order_id, ReportedStatus::NotFound, 0),
                Lacks::Question => said(order_id, ReportedStatus::NotAccepted, 0),
                _ => answered(order_id, ReportedStatus::NotAccepted, 0),
            });
            let is_denied = matches!(lacks, Lacks::Nothing | Lacks::History | Lacks::Position);
            assert_eq!(step.queries.contains(&history()), is_denied, "{lacks:?}");
            if lacks != Lacks::History {
                desk.step(the_history(vec![]));
            }
            let step = if lacks == Lacks::Position {
                desk.wait(1)
            } else {
                desk.broker_holds_nothing()
            };
            if lacks == Lacks::Nothing {
                let not_accepted = Event::OrderNotAccepted(OrderNotAccepted { order_id });
                assert_eq!(only_records(&step), [not_accepted, released(order_id)]);
                assert_eq!(desk.state(order_id), OrderState::NotAccepted);
                assert_eq!(desk.sums(order_id), (0, 0, 0));
                assert!(!blocks_its_contract(&desk));
            } else {
                assert_eq!(events(&step), [], "{lacks:?}");
                assert_eq!(desk.sums(order_id), (0, 10, 240));
                assert!(blocks_its_contract(&desk));
            }
        }
    }
}

/// The venue has shown it before, or an execution can be one of it. One word is enough, whatever
/// else it says, and also when it came before a restart.
#[test]
fn t_fsm_140_an_order_that_the_venue_has_shown_was_accepted() {
    let nothing: fn(OrderId) -> Vec<What> = |_| vec![];
    let words: [fn(OrderId) -> Vec<What>; 6] = [
        |order_id| {
            let works = said(order_id, ReportedStatus::Working, 0);
            vec![works, listed(vec![])]
        },
        |_| vec![filled("a", 4)],
        |_| {
            vec![heard(VenueReport::Execution(ExecutionReport {
                ids: numbered("77"),
                ..execution("a", 4)
            }))]
        },
        // It has ended, and three contracts of it are missing.
        |order_id| vec![said(order_id, ReportedStatus::Cancelled, 3)],
        // The two settle nothing, but one shows more contracts and the other a name.
        |order_id| {
            let more = shown(order_id, ReportSource::Stream, terms(Side::Buy, 12, 120), 0);
            let status = ReportedStatus::Unlisted;
            vec![told(OrderReport { status, ..more })]
        },
        |order_id| {
            let word = report(order_id, ReportedStatus::Unlisted, 0);
            vec![with_host_ids(word, &["H1"])]
        },
    ];
    for word in words.into_iter().chain([nothing]) {
        for restarts in [false, true] {
            let (mut desk, order_id) = unanswered(10);
            for what in word(order_id) {
                desk.step(what);
            }
            if restarts {
                desk.restart();
            }
            let sums = desk.sums(order_id);
            // More answers than there are questions, so that none of before is open.
            for _ in 0..4 {
                desk.step(answered(order_id, ReportedStatus::NotFound, 0));
            }
            desk.wait(MIN_SETTLE);
            desk.step(answered(order_id, ReportedStatus::NotAccepted, 0));
            for _ in 0..4 {
                desk.step(the_history(vec![]));
            }
            desk.broker_holds_nothing();
            if word(order_id).is_empty() {
                assert_eq!(desk.state(order_id), OrderState::NotAccepted);
            } else {
                assert!(matches!(desk.state(order_id), OrderState::Unknown(_)));
                assert_eq!(desk.sums(order_id), sums);
            }
        }
    }
}

#[test]
fn t_fsm_141_an_unknown_order_ends_as_the_venue_says_once_every_execution_is_there() {
    for source in BOTH_WAYS {
        for (status, end) in ends() {
            for (mut desk, order_id) in unknown_entries() {
                let word = || {
                    let word = report(order_id, status.clone(), 4);
                    let answer_to = answer_to(source);
                    told(OrderReport { answer_to, ..word })
                };
                let step = desk.step(word());
                assert!(step.queries.contains(&history()));
                assert_eq!(desk.sums(order_id), (0, 10, 240));
                desk.step(the_history(vec![execution("a", 4)]));
                assert_eq!(desk.sums(order_id), (4, 6, 144));
                assert!(blocks_its_contract(&desk));

                let step = desk.step(word());
                assert_eq!(desk.state(order_id), OrderState::from(end));
                assert_eq!(events(&step).last(), Some(&released(order_id)));
                assert_eq!(desk.sums(order_id), (4, 0, 0));
                assert!(!blocks_its_contract(&desk));
            }
        }
    }
}

#[test]
fn t_fsm_143_the_owner_repeats_the_risk_and_nothing_is_released() {
    let (mut desk, order_id) = unanswered(10);
    desk.step(filled("a", 4));
    let wrong = What::Acknowledge(acknowledged(order_id, 240));
    let refused = not_done(Refusal::NotRepeated(usd(144)));
    assert_eq!(desk.step(wrong), refused);
    let known = acknowledged(order_id, 144);
    let step = desk.step(What::Acknowledge(known));
    assert_eq!(only_records(&step), [Event::OrderOwnerAcknowledged(known)]);
    let state = OrderState::UnknownOwnerAcknowledged;
    assert_eq!(desk.state(order_id), state);
    assert_eq!(desk.sums(order_id), (4, 6, 144));
    assert!(blocks_its_contract(&desk));
    // The venue is asked as before, and what it says counts as before.
    let step = desk.wait(ACK_TIMEOUT);
    assert_eq!(step.queries, [asked_for(order_id, 1, &[])]);
    let again = desk.step(What::Acknowledge(known));
    assert_eq!(again, not_done(Refusal::NotUnknown(order_id)));
    desk.step(answered(order_id, ReportedStatus::Working, 4));
    assert_eq!(desk.state(order_id), OrderState::Partial);
    assert_eq!(desk.sums(order_id), (4, 6, 144));
}

#[test]
fn the_owner_says_nothing_about_an_order_that_is_known() {
    for state in [
        OrderState::Created,
        OrderState::Submitting,
        OrderState::Acked,
        OrderState::CancelPending,
    ] {
        let (mut desk, order_id) = Desk::with_order(state);
        let refused = not_done(Refusal::NotUnknown(order_id));
        let known = What::Acknowledge(acknowledged(order_id, 240));
        assert_eq!(desk.step(known), refused);
        let resolved = settled_with_the_broker(order_id, "T-1");
        assert_eq!(desk.step(What::ResolvedOffPlatform(resolved)), refused);
        assert_eq!(desk.state(order_id), state);
    }
}

#[test]
fn t_fsm_160_an_order_that_the_owner_has_settled_goes_over_to_a_watch() {
    for (mut desk, order_id) in unknown_entries() {
        let state = desk.state(order_id);
        for nothing in ["", " \t"] {
            let resolved = settled_with_the_broker(order_id, nothing);
            let step = desk.step(What::ResolvedOffPlatform(resolved));
            assert_eq!(step, not_done(Refusal::NoReference(order_id)));
            assert_eq!(desk.state(order_id), state);
        }
        let resolved = settled_with_the_broker(order_id, "T-1");
        let step = desk.step(What::ResolvedOffPlatform(resolved.clone()));
        let expected = Event::OrderResolvedOffPlatform(resolved.clone());
        assert_eq!(only_records(&step), [expected]);
        assert_eq!(desk.state(order_id), OrderState::OffPlatformResolved);
        assert_eq!(desk.sums(order_id), (0, 10, 240));
        assert!(blocks_its_contract(&desk));
        for again in [
            What::ResolvedOffPlatform(resolved),
            What::Acknowledge(acknowledged(order_id, 240)),
        ] {
            let refused = not_done(Refusal::NotUnknown(order_id));
            assert_eq!(desk.step(again), refused);
        }
    }
}

/// An execution counts whenever it comes, and also the last one ends no watch: only the venue says
/// what the order is.
#[test]
fn t_fsm_161_an_execution_of_a_watched_order_counts_and_the_watch_goes_on() {
    let (mut desk, order_id) = a_watch(10);
    for (id, qty, sums) in [("a", 4, (4, 6, 144)), ("b", 6, (10, 0, 0))] {
        let step = desk.step(filled(id, qty));
        assert!(matches!(events(&step)[..], [Event::ExecutionConfirmed(_)]));
        assert_eq!(desk.state(order_id), OrderState::OffPlatformResolved);
        assert_eq!(desk.sums(order_id), sums);
        assert!(blocks_its_contract(&desk));
    }
    let held = desk.account.trades.ledger.held(&ExposureKey {
        account: ACCOUNT.parse().unwrap(),
        holding: Holding::Contract(CONTRACT.parse().unwrap()),
    });
    assert_eq!(held, Some(10));
    let step = desk.step(named_answer(order_id, ReportedStatus::Filled, 10));
    let expected = watch_released(order_id, OrderEnd::Filled, &["H1"]);
    assert_eq!(events(&step), [expected, released(order_id)]);
    assert_eq!(desk.state(order_id), OrderState::Filled);
    assert!(!blocks_its_contract(&desk));
}

/// The ledger has 20 of the 30 that the venue names.
#[test]
fn r3_watch_terminal_status_the_watch_ends_when_the_history_has_brought_the_rest() {
    let (mut desk, order_id) = a_watch(40);
    desk.step(filled("a", 20));
    let sums = desk.sums(order_id);
    let step = desk.step(answered(order_id, ReportedStatus::Cancelled, 30));
    assert_eq!(events(&step), []);
    assert!(step.queries.contains(&history()));
    assert_eq!(desk.state(order_id), OrderState::OffPlatformResolved);
    assert_eq!(desk.sums(order_id), sums);

    desk.step(the_history(vec![execution("a", 20), execution("b", 10)]));
    assert_eq!(desk.state(order_id), OrderState::OffPlatformResolved);
    assert_eq!(desk.sums(order_id).0, 30);
    let step = desk.wait(ACK_TIMEOUT);
    assert!(step.queries.contains(&asked_for(order_id, 1, &[])));
    let step = desk.step(named_answer(order_id, ReportedStatus::Cancelled, 30));
    let expected = watch_released(order_id, OrderEnd::Cancelled, &["H1"]);
    assert_eq!(events(&step), [expected, released(order_id)]);
    assert_eq!(desk.state(order_id), OrderState::Cancelled);
    assert_eq!(desk.sums(order_id), (30, 0, 0));
}

#[test]
fn t_fsm_162_only_the_certified_answer_about_the_order_itself_ends_its_watch() {
    let word = |order_id, status: &ReportedStatus| OrderReport {
        answer_to: Some(NO),
        ids: under("H1"),
        ..report(order_id, status.clone(), 4)
    };
    for (status, end) in ends() {
        let watch = || {
            let (mut desk, order_id) = a_watch(10);
            desk.step(filled("a", 4));
            let its_id = report(order_id, ReportedStatus::Unlisted, 4);
            desk.step(with_host_ids(its_id, &["H1"]));
            (desk, order_id, word(order_id, &status))
        };
        let (mut desk, order_id, answer) = watch();
        let step = desk.step(told(answer));
        assert_eq!(
            events(&step),
            [watch_released(order_id, end, &[]), released(order_id)]
        );
        assert_eq!(desk.state(order_id), OrderState::from(end));
        assert_eq!(desk.sums(order_id), (4, 0, 0));

        let (streamed, first, answer) = watch();
        let answer_to = None;
        let first = (
            streamed,
            first,
            OrderReport {
                answer_to,
                ..answer
            },
        );
        let (uncounted, second, answer) = watch();
        let filled = None;
        let second = (uncounted, second, OrderReport { filled, ..answer });
        let (mut uncertified, third, answer) = watch();
        uncertified.capabilities.lookup = OrderLookup::ByNothing;
        // Less than the whole order has filled, and the venue names no smaller whole.
        let (called_filled, fourth, _) = watch();
        let filled = word(fourth, &ReportedStatus::Filled);
        // The venue names the order in an answer to another question.
        let (elsewhere, fifth, answer_elsewhere) = watch();
        let by_number = OrderReport {
            order_id: None,
            ids: ReportedIds {
                host_ids: vec![native("H1")],
                ..numbered("1")
            },
            ..answer_elsewhere
        };
        // The one question that was open has its answer.
        let (mut unasked, sixth, word) = watch();
        unasked.step(answered(sixth, ReportedStatus::NotFound, 4));
        // The venue does not say under which of its ids the order ended.
        let (without_an_id, seventh, answer_without) = watch();
        let ids = ReportedIds::default();
        let answer_without = OrderReport {
            ids,
            ..answer_without
        };
        let others = [
            first,
            second,
            (uncertified, third, answer),
            (called_filled, fourth, filled),
            (elsewhere, fifth, by_number),
            (unasked, sixth, word),
            (without_an_id, seventh, answer_without),
        ];
        for (mut desk, order_id, answer) in others {
            let is_streamed = answer.answer_to.is_none();
            let step = desk.step(told(answer));
            assert_eq!(events(&step), []);
            if is_streamed {
                // Only the answer to a question is missing, so that one leaves at once.
                assert_eq!(step.queries, [asked_for(order_id, 1, &["H1"])]);
            }
            assert_eq!(desk.state(order_id), OrderState::OffPlatformResolved);
            assert_eq!(desk.sums(order_id), (4, 6, 144));
            assert!(blocks_its_contract(&desk));
        }

        // Nor does the history stand in for the count.
        let (mut uncounted, order_id, answer) = watch();
        for _ in 0..4 {
            let filled = None;
            uncounted.step(told(OrderReport {
                filled,
                ..answer.clone()
            }));
            uncounted.step(the_history(vec![]));
            uncounted.wait(ACK_TIMEOUT);
            assert_eq!(uncounted.state(order_id), OrderState::OffPlatformResolved);
        }
    }
}

/// Also `R3-WATCH-HISTORY-ONLY`: that nothing is found proves nothing, and the fill that comes
/// later counts once.
#[test]
fn t_fsm_169_nothing_that_is_missing_ends_a_watch() {
    let (mut desk, order_id) = a_watch(10);
    for _ in 0..3 {
        desk.wait(MIN_SETTLE);
        for nothing in [
            answered(order_id, ReportedStatus::NotFound, 0),
            answered(order_id, ReportedStatus::NotAccepted, 0),
            the_history(vec![]),
            listed(vec![]),
        ] {
            assert_eq!(events(&desk.step(nothing)), []);
        }
        for answer in [holds_nothing(), holds(0)] {
            assert_eq!(events(&desk.step(answer)), []);
        }
        assert_eq!(desk.state(order_id), OrderState::OffPlatformResolved);
        assert_eq!(desk.sums(order_id), (0, 10, 240));
        assert!(blocks_its_contract(&desk));
    }
    for _ in 0..2 {
        desk.step(filled("a", 4));
        assert_eq!(desk.sums(order_id), (4, 6, 144));
    }
}

/// The two ends in part: what became of a contract that was held at its expiry comes with M1-26.
#[test]
fn r3_watch_expiry_the_broker_names_the_contract_after_its_time_for_late_reports() {
    let end = CLOSE + SETTLEMENT_REPORT - ACK_TIMEOUT;
    let watch = |time: i64| {
        let (mut desk, order_id) = a_watch(10);
        desk.wait(time);
        (desk, order_id)
    };
    let (mut early, order_id) = watch(end - 1);
    assert_eq!(events(&early.step(holds(0))), []);
    // Nor does that answer count later: the broker is asked again after the time is over.
    assert_eq!(events(&early.wait(1)), []);
    assert_eq!(early.sums(order_id), (0, 10, 240));

    let (mut desk, order_id) = watch(end);
    assert_eq!(events(&desk.broker_holds_nothing()), []);
    assert_eq!(desk.sums(order_id), (0, 10, 240));
    // The next question leaves with the next one for the order.
    desk.wait(ACK_TIMEOUT);
    let evidence = WatchEvidence::ContractExpired;
    let expired = LateFillWatchReleased { order_id, evidence };
    let expected = [Event::LateFillWatchReleased(expired), released(order_id)];
    assert_eq!(events(&desk.step(holds(0))), expected);
    assert_eq!(desk.state(order_id), OrderState::OffPlatformResolved);
    assert_eq!(desk.sums(order_id), (0, 0, 0));
    assert!(!blocks_its_contract(&desk));
    assert_eq!(desk.wait(ACK_TIMEOUT), Step::default());
    // Nothing of an expired contract can work.
    let late = said(order_id, ReportedStatus::Working, 0);
    assert_eq!(desk.step(late), Step::default());
}

/// What has filled is still held, and an execution without an order can be one of this order.
#[test]
fn t_fsm_168_a_contract_that_is_held_or_in_doubt_keeps_its_watch() {
    for ids in [numbered("1"), numbered("77")] {
        let (mut desk, order_id) = a_watch(10);
        let execution = ExecutionReport {
            ids,
            ..execution("a", 4)
        };
        desk.step(heard(VenueReport::Execution(execution)));
        let sums = desk.sums(order_id);
        desk.wait(CLOSE + SETTLEMENT_REPORT);
        for _ in 0..2 {
            assert_eq!(events(&desk.step(holds(4))), []);
        }
        assert_eq!(desk.sums(order_id), sums);
    }
}

#[test]
fn t_fsm_255_a_watched_order_that_works_counts_once_and_the_watch_stands_beside_it() {
    for source in BOTH_WAYS {
        for filled_qty in [0, 4] {
            let (mut desk, order_id) = a_watch(10);
            if filled_qty > 0 {
                desk.step(filled("a", filled_qty));
            }
            let sums = desk.sums(order_id);
            let works = OrderReport {
                answer_to: answer_to(source),
                ..report(order_id, ReportedStatus::Working, filled_qty)
            };
            // The last question has just left, and the next one has its time.
            assert_eq!(desk.step(told(works)).queries, []);
            let state = if filled_qty > 0 {
                OrderState::Partial
            } else {
                OrderState::Acked
            };
            assert_eq!(desk.state(order_id), state);
            assert_eq!(desk.sums(order_id), sums);
            assert!(blocks_its_contract(&desk));

            // The order ends, and the watch waits for the answer to a question of its own.
            desk.step(said(order_id, ReportedStatus::Cancelled, filled_qty));
            assert_eq!(desk.state(order_id), OrderState::Cancelled);
            assert_eq!(desk.sums(order_id), sums);
            assert!(blocks_its_contract(&desk));
            let step = desk.wait(ACK_TIMEOUT);
            assert!(step.queries.contains(&asked_for(order_id, 1, &[])));
            // Any question that was open before is answered as well.
            desk.step(named_answer(
                order_id,
                ReportedStatus::Cancelled,
                filled_qty,
            ));
            assert_eq!(desk.state(order_id), OrderState::Cancelled);
            assert_eq!(desk.sums(order_id).1, 0);
            assert!(!blocks_its_contract(&desk));
        }
    }
}

/// It ended with more than its smaller total. What a correction takes back of that counts beside a
/// watch as well.
#[test]
fn t_fsm_362_a_correction_of_a_watched_order_counts_what_its_end_rested_on() {
    let (mut desk, order_id) = a_watch(10);
    desk.step(said(order_id, ReportedStatus::Working, 0));
    desk.step(filled("a", 6));
    desk.change(order_id, 4, 120);
    desk.step(said(order_id, ReportedStatus::Filled, 6));
    assert_eq!(desk.state(order_id), OrderState::Filled);
    assert_eq!(desk.sums(order_id), (6, 0, 0));
    assert!(blocks_its_contract(&desk));

    let less = corrected(&execution("a", 6), 2, 5);
    desk.step(heard(VenueReport::Execution(less)));
    let cause = UnknownCause::ExecutionsMissing;
    assert_eq!(desk.state(order_id), OrderState::Unknown(cause));
    assert_eq!(desk.sums(order_id), (5, 1, 24));
    desk.restart();
    assert_eq!(desk.sums(order_id), (5, 1, 24));
}

/// A change that was never settled can still take effect while the watch lasts, also after the
/// order has ended beside it. A refusal from before that end is no word that it works.
#[test]
fn t_fsm_255_a_change_that_is_open_counts_until_the_watch_ends() {
    let mut desk = Desk::new();
    let (order_id, record) = desk.protect(5);
    desk.step(What::Release(record));
    desk.step(said(order_id, ReportedStatus::Working, 0));
    desk.change(order_id, 8, 160);
    desk.wait(ACK_TIMEOUT);
    desk.step(answered(order_id, ReportedStatus::NotFound, 0));
    let cause = UnknownCause::ChangeUnanswered;
    assert_eq!(desk.state(order_id), OrderState::Unknown(cause));
    let resolved = settled_with_the_broker(order_id, "T-1");
    desk.step(What::ResolvedOffPlatform(resolved));
    assert_eq!(desk.sums(order_id), (0, 8, 0));

    let mut refused = desk.copy();
    refused.step(said(order_id, ReportedStatus::Cancelled, 2));
    refused.step(said(order_id, ReportedStatus::ChangeRefused, 0));
    assert_eq!(refused.state(order_id), OrderState::OffPlatformResolved);
    assert_eq!(refused.sums(order_id), (0, 8, 0));

    desk.step(said(order_id, ReportedStatus::Working, 0));
    assert_eq!(desk.state(order_id), OrderState::Acked);
    assert_eq!(desk.sums(order_id), (0, 8, 0));
    desk.step(said(order_id, ReportedStatus::Cancelled, 0));
    assert_eq!(desk.state(order_id), OrderState::Cancelled);
    assert_eq!(desk.sums(order_id), (0, 8, 0));
    desk.restart();
    assert_eq!(desk.sums(order_id), (0, 8, 0));
}

/// The venue calls it filled with less than the order has. Only when it names that quantity as the
/// whole one has somebody made the order smaller, and nothing of it is left.
#[test]
fn t_fsm_040_an_order_that_is_called_filled_with_less_ends_only_at_the_total_that_the_venue_names()
{
    let bought = |qty, cents| terms(Side::Buy, qty, cents);
    let nothing_named = OrderPrice::Limit(px(120));
    for (qty, price, in_force) in [
        (6, Some(px(110)), Some(bought(6, 110))),
        (6, None, Some(bought(6, 120))),
        (10, Some(px(120)), None),
        (5, Some(px(120)), None),
    ] {
        let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
        desk.step(filled("a", 6));
        let mut word = shown(order_id, ReportSource::Stream, bought(qty, 120), 6);
        word.status = ReportedStatus::Filled;
        let named = word.terms.as_mut().unwrap();
        assert_eq!(named.price, Some(nothing_named));
        named.price = price.map(OrderPrice::Limit);
        let step = desk.step(told(word));
        let Some(terms) = in_force else {
            let cause = UnknownCause::ExecutionsMissing;
            assert_eq!(desk.state(order_id), OrderState::Unknown(cause));
            assert_eq!(desk.sums(order_id), (6, 4, 96));
            assert!(step.queries.contains(&history()));
            continue;
        };
        let outcome = AckOutcome::SmallerTotalFilled;
        let expected = [acked(&desk, order_id, outcome, terms), released(order_id)];
        assert_eq!(only_records(&step), expected);
        assert_eq!(desk.state(order_id), OrderState::Filled);
        assert_eq!(desk.sums(order_id), (6, 0, 0));
    }
}

/// What spoke against the order while it was unknown is settled when it is known to work.
#[test]
fn t_fsm_039_an_order_that_is_known_again_begins_anew_when_it_is_lost_again() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    desk.step(said(order_id, ReportedStatus::Cancelled, 3));
    let cause = UnknownCause::ExecutionsMissing;
    assert_eq!(desk.state(order_id), OrderState::Unknown(cause));
    // An older word can be on its way, and the answer to a later question is none.
    desk.step(said(order_id, ReportedStatus::Working, 0));
    assert_eq!(desk.state(order_id), OrderState::Unknown(cause));
    desk.step(answered(order_id, ReportedStatus::Working, 0));
    assert_eq!(desk.state(order_id), OrderState::Acked);

    desk.asks_for_all();
    let step = desk.step(listed(vec![]));
    assert!(matches!(desk.state(order_id), OrderState::Unknown(_)));
    assert!(step.queries.contains(&asked_for(order_id, 1, &[])));
    desk.step(said(order_id, ReportedStatus::Working, 0));
    assert_eq!(desk.state(order_id), OrderState::Acked);
}

/// A question is on its way, and then the venue says that the order has ended, with more than the
/// ledger has. The answer that it works is from before that.
#[test]
fn t_fsm_256_an_answer_from_before_the_end_does_not_show_the_order_working() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    desk.asks_for(order_id);
    let before = desk.oldest();
    desk.step(said(order_id, ReportedStatus::Cancelled, 5));
    let works = OrderReport {
        answer_to: Some(before),
        ..report(order_id, ReportedStatus::Working, 0)
    };
    desk.step(told(works));
    let cause = UnknownCause::ExecutionsMissing;
    assert_eq!(desk.state(order_id), OrderState::Unknown(cause));
    desk.step(answered(order_id, ReportedStatus::Working, 0));
    assert_eq!(desk.state(order_id), OrderState::Acked);
}

/// Also what a word without a count has led to. The end of now needs a history of its own.
#[test]
fn t_fsm_256_every_end_without_a_count_asks_for_the_history_anew() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    let ended = || {
        told(OrderReport {
            filled: None,
            ..report(order_id, ReportedStatus::Cancelled, 0)
        })
    };
    for _ in 0..2 {
        let step = desk.step(ended());
        let cause = UnknownCause::ExecutionsMissing;
        assert_eq!(desk.state(order_id), OrderState::Unknown(cause));
        assert!(step.queries.contains(&history()));
        desk.step(the_history(vec![]));
        desk.step(answered(order_id, ReportedStatus::Working, 0));
        assert_eq!(desk.state(order_id), OrderState::Acked);
    }
}

/// A word without a count leaves it to the history whether something is missing. It has to be the
/// one of this account, from the time of the order on, and asked for after that word.
#[test]
fn t_fsm_256_only_the_whole_history_from_after_the_end_closes_an_order() {
    let since = |account: &str, ts| {
        heard(VenueReport::Executions {
            answer_to: NO,
            account: account.parse().unwrap(),
            since: TsNs(ts),
            executions: vec![],
        })
    };
    let ended = |order_id| {
        let word = report(order_id, ReportedStatus::Cancelled, 0);
        told(OrderReport {
            filled: None,
            answer_to: Some(NO),
            ..word
        })
    };
    let cases = [
        (since(ACCOUNT, START), true),
        (since(ACCOUNT, START + 1), false),
        (since("ibkr:paper:DU7654321", START), false),
    ];
    for (history_of, is_known) in cases {
        let (mut desk, order_id) = unanswered(10);
        desk.step(ended(order_id));
        desk.step(history_of);
        desk.wait(ACK_TIMEOUT);
        desk.step(ended(order_id));
        assert_eq!(desk.state(order_id) == OrderState::Cancelled, is_known);
    }

    // The venue has said that it works, and that it has ended after all. The first history is late.
    let (mut desk, order_id) = unanswered(10);
    desk.step(ended(order_id));
    desk.wait(ACK_TIMEOUT);
    desk.step(answered(order_id, ReportedStatus::Working, 0));
    assert_eq!(desk.state(order_id), OrderState::Acked);
    let word = report(order_id, ReportedStatus::Cancelled, 0);
    let step = desk.step(told(OrderReport {
        filled: None,
        ..word
    }));
    assert!(step.queries.contains(&history()));
    // Three questions are open. The first two left before that end.
    for is_late in [true, true, false] {
        desk.step(the_history(vec![]));
        desk.step(ended(order_id));
        assert_eq!(desk.state(order_id) != OrderState::Cancelled, is_late);
    }
}

/// One question serves every order that needs the history, so it goes back to the oldest of them.
#[test]
fn t_fsm_256_the_question_for_the_history_goes_back_to_the_oldest_order() {
    let mut desk = Desk::new();
    let mut orders = Vec::new();
    for _ in 0..2 {
        let (order_id, record) = desk.protect(5);
        desk.step(What::Release(record));
        desk.step(said(order_id, ReportedStatus::Working, 0));
        orders.push(order_id);
        desk.now += 1;
    }
    let asks = |step: &Step| {
        let of_the_history = |query: &&VenueQuery| matches!(query, VenueQuery::Executions { .. });
        step.queries.iter().find(of_the_history).cloned()
    };
    let from = |ts| {
        Some(VenueQuery::Executions {
            no: NO,
            account: ACCOUNT.parse().unwrap(),
            since: TsNs(START + ts),
        })
    };
    // The younger one alone, and then both.
    for (order_id, since) in [(orders[1], 1), (orders[0], 0)] {
        let step = desk.step(said(order_id, ReportedStatus::Cancelled, 3));
        assert_eq!(asks(&step), from(since));
    }
    assert_eq!(asks(&desk.wait(ACK_TIMEOUT)), from(0));
}

/// The venue has to stand by its word until everything else has come, and what has come before it
/// says so again counts no more.
#[test]
fn t_fsm_140_a_later_answer_that_only_finds_nothing_takes_the_proof_back() {
    for status in [ReportedStatus::NotAccepted, ReportedStatus::NotFound] {
        let stands = status == ReportedStatus::NotAccepted;
        let (mut desk, order_id) = Desk::with_order(OrderState::Submitting);
        almost_never_accepted(&mut desk, order_id);
        desk.wait(ACK_TIMEOUT);
        desk.step(answered(order_id, status, 0));
        desk.broker_holds_nothing();
        assert_eq!(desk.state(order_id) == OrderState::NotAccepted, stands);
        if stands {
            continue;
        }
        desk.wait(ACK_TIMEOUT);
        desk.step(answered(order_id, ReportedStatus::NotAccepted, 0));
        desk.step(the_history(vec![]));
        assert!(matches!(desk.state(order_id), OrderState::Unknown(_)));
        desk.broker_holds_nothing();
        assert_eq!(desk.state(order_id), OrderState::NotAccepted);
    }
}

/// An execution that nobody can name can be one of it. Then its end without a count is not known.
#[test]
fn t_fsm_256_an_execution_without_an_order_keeps_an_end_without_a_count_open() {
    for is_there in [false, true] {
        let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
        if is_there {
            desk.step(heard(VenueReport::Execution(ExecutionReport {
                ids: numbered("77"),
                ..execution("a", 4)
            })));
        }
        for _ in 0..2 {
            let word = report(order_id, ReportedStatus::Cancelled, 0);
            desk.step(told(OrderReport {
                filled: None,
                ..word
            }));
            desk.step(the_history(vec![]));
        }
        assert_eq!(desk.state(order_id) != OrderState::Cancelled, is_there);
    }
}

/// The answer about the positions can be lost as well.
#[test]
fn t_fsm_140_what_the_broker_holds_is_asked_for_until_it_is_known() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Submitting);
    almost_never_accepted(&mut desk, order_id);
    assert!(desk.is_asking_for_positions());
    let asks = what_it_holds();
    assert!(desk.wait(ACK_TIMEOUT).queries.contains(&asks));
    assert_eq!(desk.wait(1), Step::default());
}

/// Where the venue names the times of its words, the newest one against the order decides.
#[test]
fn t_fsm_039_a_word_works_only_when_it_is_later_than_every_one_against_it() {
    let at = |order_id, status, filled, ts| {
        told(OrderReport {
            venue_ts: Some(TsNs(START + ts)),
            ..report(order_id, status, filled)
        })
    };
    for (works, is_later) in [(4, false), (5, false), (6, true)] {
        let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
        for ts in [5, 3] {
            desk.step(at(order_id, ReportedStatus::Cancelled, 3, ts));
        }
        let missing = OrderState::Unknown(UnknownCause::ExecutionsMissing);
        assert_eq!(desk.state(order_id), missing);
        desk.step(at(order_id, ReportedStatus::Working, 0, works));
        let state = if is_later { OrderState::Acked } else { missing };
        assert_eq!(desk.state(order_id), state);
    }
}

/// No answer comes any more to what was asked before, so nobody waits for one.
#[test]
fn a_new_sign_in_asks_for_every_unknown_order_at_once() {
    let (mut desk, order_id) = unanswered(10);
    assert_eq!(desk.wait(1).queries, []);
    let mut becomes = |change| {
        let venue = VenueId::Ibkr;
        desk.step(heard(VenueReport::Connection { venue, change }))
    };
    // There is nobody to ask yet.
    assert_eq!(becomes(ConnectionChange::Lost), Step::default());
    let step = becomes(ConnectionChange::SignedIn);
    assert_eq!(step.queries, [asked_for(order_id, 1, &[])]);
}

/// Only an answer that was asked for after the new sign-in proves what the broker holds (09 §5).
#[test]
fn t_fsm_140_what_the_broker_held_before_a_new_sign_in_proves_nothing() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Submitting);
    almost_never_accepted(&mut desk, order_id);
    let unknown = desk.state(order_id);
    let asks = [what_it_holds()];
    // A contract that is left out needs a second answer.
    assert_eq!(desk.step(holds_nothing()).queries, asks);
    let change = ConnectionChange::SignedIn;
    let venue = VenueId::Ibkr;
    let step = desk.step(heard(VenueReport::Connection { venue, change }));
    assert!(step.queries.contains(&asks[0]));
    for _ in 0..2 {
        assert_eq!(desk.state(order_id), unknown);
        desk.step(holds_nothing());
    }
    assert_eq!(desk.state(order_id), OrderState::NotAccepted);
}

/// The venue counts more as filled than the order was known to have.
#[test]
fn t_fsm_256_the_count_of_an_order_that_has_ended_counts_at_once() {
    let rejected = ReportedStatus::Rejected {
        class: RejectClass::Permanent,
        reason: reason(),
    };
    for end in [
        ReportedStatus::Filled,
        ReportedStatus::Cancelled,
        rejected,
        ReportedStatus::Expired,
    ] {
        let mut desk = Desk::new();
        let (order_id, record) = desk.protect(4);
        desk.step(What::Release(record));
        desk.step(said(order_id, ReportedStatus::Working, 0));
        let step = desk.step(said(order_id, end, 6));
        assert_eq!(desk.sums(order_id), (0, 6, 0));
        let cause = UnknownCause::ExecutionsMissing;
        assert_eq!(events(&step), [unknown(&desk, order_id, cause)]);

        desk.step(sold("a", 4));
        assert_eq!(desk.state(order_id), OrderState::Unknown(cause));
        assert_eq!(desk.sums(order_id), (4, 2, 0));
        desk.step(sold("b", 2));
        assert_eq!(desk.state(order_id), OrderState::Filled);
        assert_eq!(desk.sums(order_id), (6, 0, 0));
    }
}

/// The question of now is on its way, and the answer to one that left too early comes again. It
/// says nothing that the account has not weighed.
#[test]
fn t_fsm_140_an_answer_that_comes_twice_proves_nothing() {
    let (mut desk, order_id) = unanswered(10);
    let first = desk.oldest();
    let denied = OrderReport {
        answer_to: Some(first),
        ..report(order_id, ReportedStatus::NotAccepted, 0)
    };
    desk.step(told(denied.clone()));
    let step = desk.wait(MIN_SETTLE);
    assert_eq!(step.queries, [asked_for(order_id, 1, &[])]);
    assert_eq!(desk.step(told(denied)), Step::default());
    assert_eq!(desk.wait(1), Step::default());
    let step = desk.step(answered(order_id, ReportedStatus::NotAccepted, 0));
    assert!(step.queries.contains(&history()));
}

/// Every kind of question that proves something goes out again, with a number of its own.
#[test]
fn t_fsm_140_a_lost_answer_costs_nothing_but_time() {
    let (mut desk, order_id) = unanswered(10);
    desk.open.clear();
    desk.wait(MIN_SETTLE);
    let step = desk.step(answered(order_id, ReportedStatus::NotAccepted, 0));
    assert!(step.queries.contains(&history()));
    desk.open.clear();
    let step = desk.wait(ACK_TIMEOUT);
    assert!(step.queries.contains(&history()));
    desk.step(the_history(vec![]));
    desk.broker_holds_nothing();
    assert_eq!(desk.state(order_id), OrderState::NotAccepted);
}

/// It names an order of ours, so the mapping is not needed to say whose it is.
#[test]
fn an_execution_in_an_unknown_contract_belongs_to_the_order_that_it_names() {
    let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
    let mut strange = execution("a", 4);
    strange.contract.holding = None;
    desk.step(heard(VenueReport::Execution(strange)));
    assert_eq!(desk.sums(order_id), (4, 6, 144));
}
/// ADR-0061: a venue whose lookup is HISTORY_ONLY has no lookup by id. Whatever leaves open what an
/// order is there, the engine never asks for that one order, and the order sync settles it.
#[test]
fn a_history_only_venue_is_never_asked_for_one_order() {
    let mut desk = Desk::new();
    desk.capabilities.lookup = OrderLookup::HistoryOnly;
    let (order_id, record) = desk.enter(intent(10));
    let mut steps = vec![desk.step(What::Release(record))];
    let ack = report(order_id, ReportedStatus::Working, 0);
    steps.push(desk.step(with_host_ids(ack, &["H1"])));
    let hint = OrderReport {
        order_id: None,
        ids: marked(1),
        ..report(order_id, ReportedStatus::Cancelled, 0)
    };
    steps.push(desk.step(told(hint)));
    let cancel = desk.wants_dead(order_id, CancelCause::Owner);
    steps.push(desk.step(What::Release(record_of(&cancel))));
    steps.push(desk.wait(ACK_TIMEOUT));
    let unknown = OrderState::Unknown(UnknownCause::CancelUnanswered);
    assert_eq!(desk.state(order_id), unknown);
    let sought = desk.wait(ACK_TIMEOUT);
    let is_list = |query: &VenueQuery| matches!(query, VenueQuery::Orders { .. });
    assert!(sought.queries.iter().any(is_list));
    steps.push(sought);
    steps.push(desk.restart());
    steps.push(desk.wait(ACK_TIMEOUT));
    let by_id = |query: &VenueQuery| matches!(query, VenueQuery::Order { .. });
    let queries = steps.iter().flat_map(|step| &step.queries);
    assert_eq!(queries.filter(|query| by_id(query)).count(), 0);
}
