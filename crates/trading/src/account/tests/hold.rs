//! A venue that gives an order its id only in the answer to the submit gets one submit at a time
//! (05 §1a, "The account's submit hold").

use super::*;
use intellect_core::event::{OrderNotSent, VenueOrdersCompared};

/// The orders of this venue have no name until it has answered.
pub(super) fn nameless() -> Desk {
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

/// The question for the live orders of the venue and its history.
pub(super) fn every_order() -> VenueQuery {
    let account = ACCOUNT.parse().unwrap();
    VenueQuery::Orders { no: NO, account }
}

pub(super) const PROTECTION: OrderPurpose = OrderPurpose::Protect(OrderMark::FillProtection);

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
    let mut expected = vec![unknown(&desk, submitted, cause)];
    for (order_id, _) in behind {
        let reason = hold();
        expected.push(Event::OrderNotSent(OrderNotSent { order_id, reason }));
        expected.push(released(order_id));
    }
    assert_eq!(events(&step), expected);
    // The order has no name that a question could be about: the comparison finds it.
    assert_eq!(step.queries, [every_order()]);
    assert_eq!(step.commands, []);
    for (order_id, record) in behind {
        assert_eq!(desk.sums(order_id), (0, 0, 0));
        let late = desk.step(What::Release(record));
        assert_eq!(late, not_done(Refusal::NothingHeld(record)));
    }

    let refused = || not_done(Refusal::Because(hold()));
    let nothing_new = |desk: &mut Desk| {
        let trade_id = desk.has_bought(5);
        desk.wait(0);
        let before = format!("{:?}", desk.account);
        let approved = new_entry(desk);
        assert_eq!(desk.step(approved), refused());
        assert_eq!(desk.sell_of(trade_id, PROTECTION, 5), refused());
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

/// Nobody could ask for such an order or cancel it, so an answer without an id is none: its time
/// runs on, and then the comparison looks for the order. What waits behind it comes to an end
/// either way.
#[test]
fn t_fsm_025_an_answer_without_an_id_is_no_reply() {
    let missing = OrderState::Unknown(UnknownCause::ExecutionsMissing);
    let works = OrderState::Acked;
    for (answer, filled, at_once, lost, listed_as) in [
        (
            ReportedStatus::Working,
            0,
            OrderState::Submitting,
            LOST,
            works,
        ),
        // An execution is missing, so this is no end. The list can be older than it.
        (ReportedStatus::Cancelled, 4, missing, missing, missing),
    ] {
        let Line {
            mut desk,
            submitted,
            behind: [_, (protection, record)],
            ..
        } = in_line(nameless());
        desk.step(said(submitted, answer, filled));
        assert_eq!(desk.state(submitted), at_once);
        let waits = not_done(Refusal::NotNow(protection));
        assert_eq!(desk.step(What::Release(record)), waits);

        // The id can still come in time.
        let mut named = desk.copy();
        let word = report(submitted, ReportedStatus::Working, 0);
        named.step(with_host_ids(word, &["H2"]));
        let goes = named.step(What::Release(record)) != waits;
        assert_eq!(goes, at_once == OrderState::Submitting);

        let step = desk.wait(ACK_TIMEOUT);
        assert_eq!(step.queries.last(), Some(&every_order()));
        assert_eq!(desk.state(submitted), lost);
        assert_eq!(desk.state(protection), OrderState::NotSent);
        assert_eq!(held_back(&desk), [true; 3]);
        // Said again it is no reply either, and the list has the name.
        let again = said(submitted, ReportedStatus::Working, 0);
        assert_eq!(desk.step(again), Step::default());
        assert_eq!(desk.state(submitted), lost);
        desk.step(listed(vec![among_all("H2", bought(10, 120), 0)]));
        assert_eq!(desk.state(submitted), listed_as);
        assert_eq!(held_back(&desk), [false; 3]);
    }

    // More contracts count at once all the same.
    let mut desk = nameless();
    let (order_id, record) = desk.enter(intent(10));
    desk.step(What::Release(record));
    let more = shown(order_id, ReportSource::Stream, bought(12, 120), 0);
    let step = desk.step(told(more));
    let cause = UnknownCause::SubmitUnanswered;
    assert_eq!(events(&step), [unknown(&desk, order_id, cause)]);
    assert_eq!(desk.sums(order_id), (0, 12, 288));
}

/// A venue that finds an order by its own id alone has to name it too.
#[test]
fn t_fsm_025_an_answer_without_the_id_that_finds_the_order_is_no_reply() {
    let mut desk = Desk::new();
    desk.capabilities.lookup = OrderLookup::ByHostId;
    let (order_id, record) = desk.enter(intent(10));
    desk.step(What::Release(record));
    desk.step(said(order_id, ReportedStatus::Working, 0));
    assert_eq!(desk.state(order_id), OrderState::Submitting);
    let mut named = desk.copy();
    let word = report(order_id, ReportedStatus::Working, 0);
    named.step(with_host_ids(word, &["H1"]));
    assert_eq!(named.state(order_id), OrderState::Acked);
    desk.wait(ACK_TIMEOUT);
    assert_eq!(desk.state(order_id), LOST);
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
    assert_eq!(desk.sell(PROTECTION, 5).refused, None);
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
        let expected = [submitted, first].map(|id| unknown(&desk, id, cause));
        assert_eq!(events(&step), expected);
        assert_eq!(desk.state(second), OrderState::Created);
        assert_eq!(desk.sell(PROTECTION, 5).refused, None);
    }
}

pub(super) const OTHER_CONTRACT: &str = "SPY:SPY:20261112:591:C";
const LOST: OrderState = OrderState::Unknown(UnknownCause::SubmitUnanswered);

fn bought(qty: u32, cents: i64) -> OrderTerms {
    terms(Side::Buy, qty, cents)
}

/// An entry of 10 whose reply is lost.
pub(super) fn lost_entry() -> (Desk, OrderId) {
    let mut desk = nameless();
    let (order_id, record) = desk.enter(intent(10));
    desk.step(What::Release(record));
    let step = desk.wait(ACK_TIMEOUT);
    assert_eq!(step.queries, [every_order()]);
    assert_eq!(desk.state(order_id), LOST);
    (desk, order_id)
}

/// An order as the list of all orders shows it. The venue says that it created it at this time
/// after the start.
pub(super) fn among_all(host_id: &str, terms: OrderTerms, placed: i64) -> OrderReport {
    OrderReport {
        account: ACCOUNT.parse().unwrap(),
        order_id: None,
        ids: under(host_id),
        answer_to: Some(NO),
        terms: Some(ReportedTerms {
            contract: execution("a", 1).contract,
            side: terms.side,
            qty: Qty::new(i64::from(terms.qty.get())),
            price: Some(terms.price),
            placed_ts: Some(TsNs(START + placed)),
        }),
        filled: Some(Qty::new(0)),
        status: ReportedStatus::Working,
        venue_ts: None,
        venue_code: None,
        venue_text: None,
    }
}

pub(super) fn under(host_id: &str) -> ReportedIds {
    ReportedIds {
        host_ids: vec![native(host_id)],
        ..ReportedIds::default()
    }
}

/// The same report with a part of its terms changed.
fn with(mut report: OrderReport, change: impl FnOnce(&mut ReportedTerms)) -> OrderReport {
    change(report.terms.as_mut().unwrap());
    report
}

fn compared(host_ids: &[&str]) -> Event {
    Event::VenueOrdersCompared(VenueOrdersCompared {
        account: ACCOUNT.parse().unwrap(),
        host_ids: host_ids.iter().map(|id| native(id)).collect(),
    })
}

fn not_found(desk: &Desk, order_id: OrderId, attempt: u32) -> Event {
    let attempt = NonZeroU32::new(attempt).unwrap();
    unknown(desk, order_id, UnknownCause::NotFound { attempt })
}

fn not_found_for_the(time: u32) -> OrderState {
    let attempt = NonZeroU32::new(time).unwrap();
    OrderState::Unknown(UnknownCause::NotFound { attempt })
}

/// Whether the hold keeps back an entry, a sell of the same contract and a sell of another one.
fn held_back(desk: &Desk) -> [bool; 3] {
    let is_held = |step: Step| step == not_done(Refusal::Because(hold()));
    let sells = |contract| {
        let mut desk = desk.copy();
        desk.contract = contract;
        is_held(desk.sell(PROTECTION, 5))
    };
    let mut entering = desk.copy();
    let approved = new_entry(&entering);
    let enters = is_held(entering.step(approved));
    [enters, sells(CONTRACT), sells(OTHER_CONTRACT)]
}

/// Rule 3 of 05 §1a: exactly one order that the journal does not know, with everything the same.
#[test]
fn t_fsm_039_the_only_order_that_it_can_be_gives_a_lost_one_its_name() {
    let (mut desk, order_id) = lost_entry();
    assert_eq!(held_back(&desk), [true; 3]);
    let named = |outcome| {
        Event::OrderAcked(OrderAcked {
            order_id,
            outcome,
            terms: bought(10, 120),
            host_ids: vec![native("H2")],
            reservation: usd(240),
        })
    };
    let mut filled = desk.copy();
    let found = among_all("H2", bought(10, 120), 0);
    let step = desk.step(listed(vec![found.clone()]));
    let works = named(AckOutcome::Works(WorkingState::Acked));
    assert_eq!(only_records(&step), [works, compared(&[])]);
    assert_eq!(held_back(&desk), [false; 3]);
    // What comes under that name is about it.
    let cancelled = OrderReport {
        answer_to: None,
        status: ReportedStatus::Cancelled,
        ..found.clone()
    };
    desk.step(told(cancelled));
    assert_eq!(desk.state(order_id), OrderState::Cancelled);

    // The venue can say more than that it works. Its executions come under the same name.
    let word = OrderReport {
        filled: Some(Qty::new(10)),
        status: ReportedStatus::Filled,
        ..found
    };
    let step = filled.step(listed(vec![word]));
    let cause = UnknownCause::ExecutionsMissing;
    let missing = OrderUnknown {
        host_ids: vec![native("H2")],
        ..lost(&filled, order_id, cause, 10)
    };
    assert_eq!(events(&step), [Event::OrderUnknown(missing), compared(&[])]);
    assert!(step.queries.contains(&history()));
    assert_eq!(held_back(&filled), [false; 3]);
    let execution = ExecutionReport {
        ids: under("H2"),
        ..execution("a", 10)
    };
    filled.step(the_history(vec![execution]));
    assert_eq!(filled.state(order_id), OrderState::Filled);
}

/// The restarted engine must know the order by every name, also when a word brings only that.
#[test]
fn t_fsm_145_every_name_of_an_order_has_a_record_at_once() {
    let mut acked = nameless();
    let (order_id, record) = acked.enter(intent(10));
    acked.step(What::Release(record));
    let word = report(order_id, ReportedStatus::Working, 0);
    acked.step(with_host_ids(word, &["H1"]));
    // A cancel can be on its way.
    let mut cancelled = acked.copy();
    cancelled.cancel(order_id);
    let cases = [
        (acked, OrderState::Acked, WorkingState::Acked),
        (
            cancelled,
            OrderState::CancelPending,
            WorkingState::CancelPending,
        ),
    ];
    for (mut desk, state, works) in cases {
        let word = || {
            let word = report(order_id, ReportedStatus::Working, 0);
            with_host_ids(word, &["H2"])
        };
        let step = desk.step(word());
        assert_eq!(desk.state(order_id), state);
        let named = Event::OrderAcked(OrderAcked {
            order_id,
            outcome: AckOutcome::Works(works),
            terms: bought(10, 120),
            host_ids: vec![native("H2")],
            reservation: usd(240),
        });
        assert_eq!(events(&step), [named]);
        assert_eq!(desk.step(word()), Step::default());
        desk.restart();
        assert_eq!(held_back(&desk), [false; 3]);
        let execution = ExecutionReport {
            ids: under("H2"),
            ..execution("a", 4)
        };
        desk.step(heard(VenueReport::Execution(execution)));
        assert_eq!(desk.sums(order_id).0, 4);
    }
}

/// The answer that names an order can find its executions waiting. Then their records have the
/// name, and no other one says it. No other order gets it after a restart.
#[test]
fn t_fsm_145_the_name_that_came_with_an_execution_is_known_after_a_restart() {
    let [mut partly, mut desk] = [4, 10].map(|qty| {
        let mut desk = nameless();
        let (order_id, record) = desk.enter(intent(10));
        desk.step(What::Release(record));
        let execution = ExecutionReport {
            ids: under("H1"),
            ..execution("a", qty)
        };
        desk.step(heard(VenueReport::Execution(execution)));
        let word = report(order_id, ReportedStatus::Working, 0);
        let step = desk.step(with_host_ids(word, &["H1"]));
        let last = events(&step).pop();
        assert!(!matches!(last, Some(Event::OrderAcked(_))));
        desk
    });
    // Nor does a later record repeat it.
    let mut ended = partly.copy();
    let cancelled = OrderReport {
        order_id: None,
        ids: under("H1"),
        status: ReportedStatus::Cancelled,
        filled: Some(Qty::new(4)),
        ..among_all("H1", bought(10, 120), 0)
    };
    let step = ended.step(told(cancelled));
    let is_repeated =
        |event: &Event| matches!(event, Event::OrderCancelled(it) if !it.host_ids.is_empty());
    assert_eq!(events(&step).len(), 2);
    assert!(!events(&step).iter().any(is_repeated));
    partly.restart();
    assert_eq!(held_back(&partly), [false; 3]);
    desk.restart();

    let approved = new_entry(&desk);
    let (order_id, record) = created(&desk.step(approved));
    desk.step(What::Release(record));
    let same_moment = desk.now;
    desk.wait(ACK_TIMEOUT);
    let of_the_first = OrderReport {
        filled: Some(Qty::new(10)),
        status: ReportedStatus::Filled,
        ..among_all("H1", bought(10, 120), same_moment)
    };
    desk.step(listed(vec![of_the_first]));
    let attempt = NonZeroU32::MIN;
    let not_found = OrderState::Unknown(UnknownCause::NotFound { attempt });
    assert_eq!(desk.state(order_id), not_found);
}

/// Then only the owner can say which it is, or that it is none, and no later list guesses again.
/// The hold has done its work all the same.
#[test]
fn a_list_with_two_that_it_can_be_or_with_a_partial_match_names_nothing() {
    let exact = || among_all("H2", bought(10, 120), 0);
    let unnamed = OrderReport {
        ids: ReportedIds::default(),
        ..exact()
    };
    let nothing_but_the_name = OrderReport {
        terms: None,
        ..exact()
    };
    let unclear = [
        vec![exact(), among_all("H3", bought(10, 120), 0)],
        vec![among_all("H2", bought(9, 120), 0)],
        vec![among_all("H2", bought(10, 121), 0)],
        vec![among_all("H2", bought(10, 120), -1)],
        vec![with(exact(), |terms| terms.price = None)],
        vec![with(exact(), |terms| terms.placed_ts = None)],
        vec![with(exact(), |terms| terms.contract.holding = None)],
        vec![unnamed],
        vec![nothing_but_the_name],
    ];
    for reports in unclear {
        let (mut desk, order_id) = lost_entry();
        let ids: Vec<_> = reports.iter().flat_map(|it| &it.ids.host_ids).collect();
        let ids: Vec<_> = ids.into_iter().map(NativeId::to_string).collect();
        let ids: Vec<_> = ids.iter().map(String::as_str).collect();
        let step = desk.step(listed(reports.clone()));
        assert_eq!(events(&step), [compared(&ids)], "{reports:?}");
        assert_eq!(held_back(&desk), [false; 3]);

        let mut restarted = desk.copy();
        restarted.restart();
        for mut desk in [desk, restarted] {
            assert_eq!(held_back(&desk), [false; 3]);
            for later in [reports.clone(), vec![among_all("H4", bought(10, 120), 0)]] {
                desk.step(listed(later));
                desk.wait(MIN_SETTLE);
                assert!(matches!(desk.state(order_id), OrderState::Unknown(_)));
                assert_eq!(desk.sums(order_id), (0, 10, 240));
            }
        }
    }
}

/// The venue can be late with it. An order of another contract or of the other side can be taken
/// for none that is lost, so it does not wait for that.
#[test]
fn t_fsm_025_an_early_list_without_the_order_lets_only_what_is_apart_go() {
    let (mut desk, order_id) = lost_entry();
    let elsewhere = with(among_all("H8", bought(10, 120), 0), |terms| {
        let contract = OTHER_CONTRACT.parse().unwrap();
        terms.contract.holding = Some(Holding::Contract(contract));
    });
    // A sell of the owner, of what is held.
    desk.has_bought(10);
    let other_side = among_all("H9", terms(Side::Sell, 10, 120), 0);
    let step = desk.step(listed(vec![elsewhere, other_side]));
    let expected = [not_found(&desk, order_id, 1), compared(&["H8", "H9"])];
    assert_eq!(only_records(&step), expected);
    assert_eq!(held_back(&desk), [true, false, false]);

    // The last question leaves just before the time is over, and its answer comes after it.
    let left = MIN_SETTLE - ACK_TIMEOUT - 1;
    for (attempt, time) in [(2, ACK_TIMEOUT), (3, left - ACK_TIMEOUT)] {
        assert_eq!(desk.wait(time).queries, [every_order()]);
        desk.now += 1;
        let step = desk.step(listed(vec![]));
        assert_eq!(events(&step), [not_found(&desk, order_id, attempt)]);
        assert_eq!(held_back(&desk), [true, false, false]);
        desk.now -= 1;
    }
    assert_eq!(desk.wait(ACK_TIMEOUT).queries, [every_order()]);
    let step = desk.step(listed(vec![]));
    let expected = [not_found(&desk, order_id, 4), compared(&[])];
    assert_eq!(events(&step), expected);
    assert_eq!(held_back(&desk), [false; 3]);
}

/// The other sells of its contract could be taken for it.
#[test]
fn t_fsm_025_a_lost_sell_holds_back_every_sell_of_its_contract() {
    let mut desk = nameless();
    let (order_id, record) = desk.protect(5);
    desk.step(What::Release(record));
    desk.wait(ACK_TIMEOUT);
    assert_eq!(held_back(&desk), [true; 3]);
    let step = desk.step(listed(vec![]));
    assert_eq!(events(&step), [not_found(&desk, order_id, 1)]);
    assert_eq!(held_back(&desk), [true, true, false]);
    let exit = desk.sell(OrderPurpose::Exit(OrderMark::SoftStop), 5);
    assert_eq!(exit, not_done(Refusal::Because(hold())));
}

/// Nothing can be taken for an order that has its name or has ended. An entry waits for the
/// comparison all the same.
#[test]
fn t_fsm_025_after_an_early_list_an_order_that_is_known_keeps_no_exit_waiting() {
    let mut desk = nameless();
    let (order_id, record) = desk.protect(5);
    desk.step(What::Release(record));
    desk.wait(ACK_TIMEOUT);
    desk.step(listed(vec![]));
    assert_eq!(held_back(&desk), [true, true, false]);
    let named = with_host_ids(report(order_id, ReportedStatus::Unlisted, 0), &["H2"]);
    for word in [named, said(order_id, ReportedStatus::Cancelled, 0)] {
        let mut desk = desk.copy();
        desk.step(word);
        assert_eq!(held_back(&desk), [true, false, false]);
    }
}

/// The comparison has run for an order that only the owner can tell. A sell that could be taken for
/// it goes on waiting while another order is lost: it differs from every lost one or it waits.
#[test]
fn t_fsm_025_an_exit_goes_early_only_when_it_differs_from_every_lost_order() {
    let mut desk = nameless();
    let (unclear, record) = desk.protect(5);
    desk.step(What::Release(record));
    desk.wait(ACK_TIMEOUT);
    let sold = |id| among_all(id, terms(Side::Sell, 5, 160), 0);
    desk.step(listed(vec![sold("H2"), sold("H3")]));
    assert_eq!(desk.state(unclear), LOST);
    assert!(!held_back(&desk)[1]);

    desk.contract = OTHER_CONTRACT;
    let (lost, record) = desk.protect(5);
    desk.step(What::Release(record));
    desk.wait(ACK_TIMEOUT);
    assert_eq!(desk.state(lost), LOST);
    desk.step(listed(vec![]));
    assert_eq!(held_back(&desk), [true; 3]);
}

/// The first of two sells was never named, so an order that looks like the second can be the first.
#[test]
fn t_fsm_039_an_order_that_could_be_another_one_without_a_name_is_nobodys() {
    let sold = |id, placed| among_all(id, terms(Side::Sell, 5, 160), placed);
    for (unclear, ends) in [(true, false), (false, true), (false, false)] {
        let mut desk = nameless();
        let (first, record) = desk.protect(5);
        desk.step(What::Release(record));
        desk.wait(ACK_TIMEOUT);
        if unclear {
            desk.step(listed(vec![sold("H2", 0), sold("H3", 0)]));
        } else {
            desk.step(listed(vec![]));
            desk.wait(MIN_SETTLE);
            desk.step(listed(vec![]));
        }
        assert_eq!(held_back(&desk), [false; 3]);

        let (second, record) = desk.protect(5);
        desk.step(What::Release(record));
        let written_at = desk.now;
        desk.wait(ACK_TIMEOUT);
        if ends {
            desk.step(said(first, ReportedStatus::Cancelled, 0));
            assert_eq!(desk.state(first), OrderState::Cancelled);
        }
        // Both questions that can be open have their answer.
        for _ in 0..2 {
            desk.step(listed(vec![sold("H4", written_at)]));
            assert_eq!(desk.state(second), LOST);
        }
    }
}

/// 05 §1a, rule 3: exactly one order with all that the lost one says is that one. Another lost
/// order that differs in its quantity cannot be meant, and for that one it is a partial match.
#[test]
fn t_fsm_039_a_lost_order_with_other_terms_makes_a_match_no_less_sure() {
    let sold = |id, qty| among_all(id, terms(Side::Sell, qty, 160), 0);
    let mut desk = nameless();
    let (first, record) = desk.protect(3);
    desk.step(What::Release(record));
    desk.wait(ACK_TIMEOUT);
    desk.step(listed(vec![]));
    desk.wait(MIN_SETTLE);
    desk.step(listed(vec![]));
    let (second, record) = desk.protect(5);
    desk.step(What::Release(record));
    let written_at = desk.now;
    desk.wait(ACK_TIMEOUT);
    let shown = with(sold("H4", 5), |terms| {
        terms.placed_ts = Some(TsNs(START + written_at));
    });
    // Both questions that can be open have their answer.
    for _ in 0..2 {
        desk.step(listed(vec![shown.clone()]));
    }
    assert_eq!(desk.state(second), OrderState::Acked);
    assert!(matches!(desk.state(first), OrderState::Unknown(_)));
    assert_eq!(desk.sums(first).1, 3);
}

/// An order that ended without a name is not looked for, so no other one is taken for it.
#[test]
fn t_fsm_039_an_order_that_has_ended_takes_no_name() {
    let mut desk = nameless();
    let (ended, record) = desk.protect(5);
    desk.step(What::Release(record));
    desk.step(said(ended, ReportedStatus::Cancelled, 0));
    desk.contract = OTHER_CONTRACT;
    let (lost, record) = desk.protect(5);
    desk.step(What::Release(record));
    let step = desk.wait(ACK_TIMEOUT);
    assert_eq!(step.queries, [every_order()]);
    let like_the_ended = among_all("H2", terms(Side::Sell, 5, 160), 0);
    let step = desk.step(listed(vec![like_the_ended]));
    assert_eq!(
        events(&step),
        [not_found(&desk, lost, 1), compared(&["H2"])]
    );
    assert_eq!(desk.state(ended), OrderState::Cancelled);
}

/// The ids that a comparison has seen belong to other orders. They are recorded once, and no order
/// that is lost later can have them, also after a restart.
#[test]
fn t_fsm_145_an_id_that_a_comparison_has_seen_is_never_a_lost_order() {
    let elsewhere = |id| {
        with(
            among_all(id, terms(Side::Sell, 5, 160), 2 * ACK_TIMEOUT),
            |terms| {
                let contract = OTHER_CONTRACT.parse().unwrap();
                terms.contract.holding = Some(Holding::Contract(contract));
            },
        )
    };
    let (mut desk, first) = lost_entry();
    let step = desk.step(listed(vec![elsewhere("H8")]));
    assert_eq!(events(&step).last(), Some(&compared(&["H8"])));
    desk.wait(ACK_TIMEOUT);
    let step = desk.step(listed(vec![elsewhere("H8")]));
    assert_eq!(events(&step), [not_found(&desk, first, 2)]);

    desk.contract = OTHER_CONTRACT;
    let (second, record) = desk.protect(5);
    desk.step(What::Release(record));
    let mut restarted = desk.copy();
    restarted.restart();
    desk.wait(ACK_TIMEOUT);
    for mut desk in [desk, restarted] {
        // The last answer is to the last question, and that one left after the submit.
        for _ in 0..3 {
            desk.step(listed(vec![]));
        }
        desk.wait(ACK_TIMEOUT);
        desk.step(listed(vec![elsewhere("H8"), elsewhere("H2")]));
        assert_eq!(desk.state(second), OrderState::Acked);
    }
}

/// The venue finds it and does not say what it does. The name has a record all the same.
#[test]
fn t_fsm_145_the_name_of_a_found_order_has_a_record_whatever_the_venue_says_of_it() {
    let (mut desk, order_id) = lost_entry();
    let found = OrderReport {
        status: ReportedStatus::Unlisted,
        ..among_all("H2", bought(10, 120), 0)
    };
    let step = desk.step(listed(vec![found]));
    let named = OrderUnknown {
        host_ids: vec![native("H2")],
        ..lost(&desk, order_id, UnknownCause::SubmitUnanswered, 10)
    };
    assert_eq!(events(&step), [Event::OrderUnknown(named), compared(&[])]);
    desk.restart();
    assert_eq!(held_back(&desk), [false; 3]);
    let execution = ExecutionReport {
        ids: under("H2"),
        ..execution("a", 4)
    };
    desk.step(heard(VenueReport::Execution(execution)));
    assert_eq!(desk.sums(order_id).0, 4);
}

/// The answer to a change has a new name for the order, and shows more filled than the records
/// have. So the state waits for the history, and the name does not.
#[test]
fn t_fsm_145_the_name_that_comes_with_an_open_change_has_a_record() {
    let mut desk = nameless();
    let (order_id, record) = desk.protect(5);
    desk.step(What::Release(record));
    let ack = report(order_id, ReportedStatus::Working, 0);
    desk.step(with_host_ids(ack, &["H1"]));
    desk.change(order_id, 2, 160);
    // The change has its time, and the question for it as well.
    desk.wait(ACK_TIMEOUT);
    desk.wait(ACK_TIMEOUT);
    let cause = UnknownCause::ChangeUnanswered;
    assert_eq!(desk.state(order_id), OrderState::Unknown(cause));
    let new = terms(Side::Sell, 2, 160);
    let word = shown(order_id, ReportSource::Stream, new, 3);
    let step = desk.step(with_host_ids(word, &["H2"]));
    let named = OrderUnknown {
        host_ids: vec![native("H2")],
        reservation: usd(0),
        ..lost(&desk, order_id, cause, 5)
    };
    assert_eq!(events(&step), [Event::OrderUnknown(named)]);
    assert_eq!(desk.sums(order_id), (0, 5, 0));
}

/// A complete list has left the order out, and then a late one shows what can be it. So the word
/// that it was never there counts no more.
#[test]
fn t_fsm_140_a_candidate_takes_the_proof_back_that_the_order_was_never_accepted() {
    for shows_some in [false, true] {
        let (mut desk, order_id) = lost_entry();
        desk.step(listed(vec![]));
        desk.wait(MIN_SETTLE);
        let step = desk.step(listed(vec![]));
        assert!(step.queries.contains(&history()));
        desk.wait(ACK_TIMEOUT);
        let two = || ["H2", "H3"].map(|id| among_all(id, bought(10, 120), 0));
        desk.step(listed(if shows_some { two().into() } else { vec![] }));
        for _ in 0..2 {
            desk.step(the_history(vec![]));
        }
        desk.broker_holds_nothing();
        let is_over = desk.state(order_id) == OrderState::NotAccepted;
        assert_eq!(is_over, !shows_some);
    }
}

/// The venue shows an order without an id. It can be the lost one, so no later list guesses.
#[test]
fn t_fsm_039_a_candidate_without_an_id_is_for_the_owner_too() {
    let (mut desk, order_id) = lost_entry();
    desk.step(listed(vec![]));
    desk.wait(MIN_SETTLE);
    desk.step(listed(vec![]));
    assert_eq!(held_back(&desk), [false; 3]);
    desk.wait(ACK_TIMEOUT);
    let nameless = OrderReport {
        ids: ReportedIds::default(),
        ..among_all("H2", bought(10, 120), 0)
    };
    let step = desk.step(listed(vec![nameless]));
    let cause = UnknownCause::SubmitUnanswered;
    let expected = [unknown(&desk, order_id, cause), compared(&[])];
    assert_eq!(events(&step), expected);
    let mut restarted = desk.copy();
    restarted.restart();
    for mut desk in [desk, restarted] {
        desk.wait(ACK_TIMEOUT);
        let step = desk.step(listed(vec![among_all("H2", bought(10, 120), 0)]));
        assert_eq!(events(&step), []);
        assert!(matches!(desk.state(order_id), OrderState::Unknown(_)));
    }
}

/// A list that nobody waits for any more can be older than the submit. One that comes when no order
/// is sought any more is compared with nothing, so no record says that its ids are known.
#[test]
fn t_fsm_025_a_list_is_compared_only_when_it_was_asked_for_and_an_order_is_sought() {
    let (mut desk, order_id) = lost_entry();
    desk.step(listed(vec![]));
    let found = || vec![among_all("H2", bought(10, 120), 0)];
    assert_eq!(events(&desk.step(listed(found()))), []);
    assert_eq!(desk.state(order_id), not_found_for_the(1));

    desk.wait(MIN_SETTLE);
    desk.step(listed(vec![]));
    assert_eq!(held_back(&desk), [false; 3]);
    let step = desk.wait(ACK_TIMEOUT);
    assert!(step.queries.contains(&every_order()));
    desk.step(said(order_id, ReportedStatus::Cancelled, 0));
    assert_eq!(desk.state(order_id), OrderState::Cancelled);
    assert_eq!(events(&desk.step(listed(found()))), []);
}

/// A venue that leaves out what has ended says nothing by leaving it out.
#[test]
fn t_fsm_140_a_late_list_without_the_order_proves_it_only_with_all_that_has_ended() {
    for knows_ended_orders in [true, false] {
        let (mut desk, order_id) = lost_entry();
        desk.capabilities.knows_ended_orders = knows_ended_orders;
        desk.step(listed(vec![]));
        desk.wait(MIN_SETTLE);
        let step = desk.step(listed(vec![]));
        assert_eq!(held_back(&desk), [false; 3]);
        assert_eq!(step.queries.contains(&history()), knows_ended_orders);
        desk.step(the_history(vec![]));
        desk.broker_holds_nothing();
        let is_over = desk.state(order_id) == OrderState::NotAccepted;
        assert_eq!(is_over, knows_ended_orders);
        let open = if is_over { (0, 0, 0) } else { (0, 10, 240) };
        assert_eq!(desk.sums(order_id), open);
    }
}

/// An exit goes early, and its reply is lost as well.
fn two_lost() -> (Desk, OrderId, OrderId) {
    let (mut desk, entry) = lost_entry();
    desk.step(listed(vec![]));
    let (exit, record) = desk.protect(5);
    desk.step(What::Release(record));
    desk.now += 1;
    assert_eq!(desk.state(exit), OrderState::Submitting);
    (desk, entry, exit)
}

/// Such a list can show an order that had not left, or whose reply is on its way. Its id would
/// count as known, and nothing would find that order again.
#[test]
fn a_list_from_before_the_last_submit_is_compared_with_nothing() {
    let found = || among_all("H2", bought(10, 120), 0);
    let sold = |placed| among_all("H3", terms(Side::Sell, 5, 160), placed);
    let both = |placed| vec![found(), sold(placed)];

    // The exit has no answer yet, whenever the list was asked for.
    let (mut desk, entry, exit) = two_lost();
    let step = desk.wait(ACK_TIMEOUT - 1);
    assert_eq!(step.queries, [every_order()]);
    assert_eq!(desk.state(exit), LOST);
    let mut named = desk.copy();
    let step = desk.step(listed(both(ACK_TIMEOUT)));
    assert_eq!(events(&step).len(), 3);
    assert_eq!(desk.state(entry), OrderState::Acked);
    assert_eq!(desk.state(exit), OrderState::Acked);
    assert_eq!(held_back(&desk), [false; 3]);
    let by_name = |id| {
        told(OrderReport {
            status: ReportedStatus::Cancelled,
            ..among_all(id, bought(1, 1), 0)
        })
    };
    desk.step(by_name("H2"));
    assert_eq!(desk.state(entry), OrderState::Cancelled);
    assert_eq!(desk.state(exit), OrderState::Acked);

    // One of them alone: the other goes on holding what can be taken for it.
    named.step(listed(vec![found()]));
    assert_eq!(named.state(entry), OrderState::Acked);
    assert_eq!(held_back(&named), [true, true, false]);

    // The list was asked for before the exit left, and comes before or after its time is over.
    let (mut desk, entry) = lost_entry();
    desk.step(listed(vec![]));
    let (exit, record) = desk.protect(5);
    assert_eq!(desk.wait(ACK_TIMEOUT).queries, [every_order()]);
    desk.step(What::Release(record));
    let mut late = desk.copy();
    assert_eq!(events(&desk.step(listed(both(2 * ACK_TIMEOUT)))), []);
    assert_eq!(desk.state(exit), OrderState::Submitting);
    late.wait(ACK_TIMEOUT);
    assert_eq!(late.state(exit), LOST);
    assert_eq!(events(&late.step(listed(both(2 * ACK_TIMEOUT)))), []);
    // The list of the next question finds both.
    assert_eq!(desk.wait(ACK_TIMEOUT).queries, [every_order()]);
    for mut desk in [desk, late] {
        desk.step(listed(both(2 * ACK_TIMEOUT)));
        assert_eq!(desk.state(entry), OrderState::Acked);
        assert_eq!(desk.state(exit), OrderState::Acked);
    }
}

/// The name can come in a word that settles nothing. The answer to the submit is still awaited.
#[test]
fn t_fsm_025_a_name_alone_is_no_answer_to_the_submit() {
    let Line {
        mut desk,
        submitted,
        behind: [_, (protection, record)],
        ..
    } = in_line(nameless());
    let word = report(submitted, ReportedStatus::Unlisted, 0);
    desk.step(with_host_ids(word, &["H2"]));
    assert_eq!(desk.state(submitted), OrderState::Submitting);
    let step = desk.step(What::Release(record));
    assert_eq!(step, not_done(Refusal::NotNow(protection)));
}

/// An order that the venue created before the submit was written is another one, also when it is
/// newer than the plan of this one.
#[test]
fn t_fsm_039_an_order_from_before_the_submit_is_not_the_lost_one() {
    for (placed, is_it) in [(9, false), (10, true)] {
        let mut desk = nameless();
        let (order_id, record) = desk.enter(intent(10));
        desk.now += 10;
        desk.step(What::Release(record));
        desk.wait(ACK_TIMEOUT);
        desk.step(listed(vec![among_all("H2", bought(10, 120), placed)]));
        assert_eq!(desk.state(order_id) == OrderState::Acked, is_it);
    }
}

/// A step does not say what of it leaves first. A list of the step in which a submit leaves could
/// be from before that, and then an exit would leave early on it.
#[test]
fn t_fsm_025_no_list_is_asked_for_in_the_step_in_which_a_submit_leaves() {
    let (mut desk, entry) = lost_entry();
    desk.step(listed(vec![]));
    let word = report(entry, ReportedStatus::Working, 0);
    desk.step(with_host_ids(word, &["H1"]));
    assert_eq!(desk.state(entry), OrderState::Acked);
    // The entry has its name, so an exit goes early, and the next list for the entry is due.
    let (_, record) = desk.protect(5);
    desk.now += ACK_TIMEOUT;
    let step = desk.step(What::Release(record));
    assert_eq!(step.commands.len(), 1);
    assert_eq!(step.queries, []);
    assert_eq!(desk.wait(0).queries, [every_order()]);
}

/// Only the lists wait for the submit. The question for an order itself leaves in the same step.
#[test]
fn a_submit_keeps_no_question_for_another_order_waiting() {
    let (mut desk, order_id) = Desk::with_order(LOST);
    desk.step(answered(order_id, ReportedStatus::NotFound, 0));
    let (_, record) = desk.protect(5);
    desk.now += ACK_TIMEOUT;
    let step = desk.step(What::Release(record));
    assert_eq!(step.commands.len(), 1);
    assert_eq!(step.queries, [asked_for(order_id, 1, &[])]);
}

/// A question for one order says nothing about the lists, which have numbers of their own.
#[test]
fn t_fsm_025_a_question_for_one_order_makes_no_early_list_a_late_one() {
    let mut desk = nameless();
    let (first, record) = desk.enter(intent(10));
    desk.step(What::Release(record));
    desk.wait(ACK_TIMEOUT);
    desk.step(listed(vec![]));
    desk.wait(ACK_TIMEOUT);
    desk.step(listed(vec![among_all("H1", bought(10, 120), 0)]));
    assert_eq!(desk.state(first), OrderState::Acked);

    // The venue shows the mark that went with the second one, and is not certified to find it so.
    desk.identity = Some(NativeOrderIdentity {
        native_order_id: None,
        ..identity(2)
    });
    let approved = new_entry(&desk);
    let (second, record) = created(&desk.step(approved));
    desk.step(What::Release(record));
    let step = desk.wait(ACK_TIMEOUT);
    assert!(step.queries.contains(&every_order()));
    let word = OrderReport {
        order_id: None,
        ids: marked(2),
        ..report(second, ReportedStatus::Working, 0)
    };
    assert_eq!(desk.step(told(word)).queries, []);
    desk.step(listed(vec![]));
    assert_eq!(held_back(&desk), [true, false, false]);
}

/// The reply had come before the restart and did not name the order. No other one comes.
#[test]
fn t_fsm_251_an_order_without_a_name_holds_the_next_submit_after_a_restart() {
    let mut desk = nameless();
    let (order_id, record) = desk.enter(intent(10));
    desk.step(What::Release(record));
    desk.step(said(order_id, ReportedStatus::Working, 0));
    assert_eq!(held_back(&desk), [false; 3]);
    let step = desk.restart();
    assert_eq!(step.queries, [every_order()]);
    assert_eq!(held_back(&desk), [true; 3]);
}

/// Once the comparison has run for an order, it holds nothing any more, whatever comes after that.
#[test]
fn t_fsm_145_a_comparison_that_has_run_is_not_forgotten() {
    // Only the owner can say which of the two it is, and then the venue answers after all.
    let (mut unclear, order_id) = lost_entry();
    let two = ["H2", "H3"].map(|id| among_all(id, bought(10, 120), 0));
    unclear.step(listed(two.into()));
    let word = report(order_id, ReportedStatus::Working, 0);
    unclear.step(with_host_ids(word, &["H2"]));
    assert_eq!(unclear.state(order_id), OrderState::Acked);

    // It was not found, and gets its name before the next list comes.
    let (mut named, order_id) = lost_entry();
    named.step(listed(vec![]));
    let word = report(order_id, ReportedStatus::Unlisted, 0);
    named.step(with_host_ids(word, &["H2"]));
    named.wait(ACK_TIMEOUT);
    let step = named.step(listed(vec![]));
    assert!(events(&step).contains(&compared(&[])));

    for mut desk in [unclear, named] {
        assert_eq!(held_back(&desk), [false; 3]);
        desk.restart();
        assert_eq!(held_back(&desk), [false; 3]);
    }
}

/// The comparison is about what had left before it. An order that waited meanwhile holds the next
/// one back when its own answer is lost.
#[test]
fn t_fsm_025_a_comparison_says_nothing_about_a_submit_that_comes_after_it() {
    let (mut desk, _) = lost_entry();
    desk.step(listed(vec![]));
    let waits = desk.protect(5);
    let next = desk.protect(5);
    desk.step(listed(vec![]));
    desk.wait(ACK_TIMEOUT);
    let step = desk.step(listed(vec![among_all("H2", bought(10, 120), 0)]));
    assert_eq!(events(&step).last(), Some(&compared(&[])));
    assert_eq!(held_back(&desk), [false; 3]);

    desk.step(What::Release(waits.1));
    let step = desk.wait(ACK_TIMEOUT);
    assert_eq!(desk.state(waits.0), LOST);
    assert_eq!(desk.state(next.0), OrderState::NotSent);
    assert_eq!(step.queries, [every_order()]);
    assert_eq!(held_back(&desk), [true; 3]);
}

/// The hold is read from the records, and the record of the comparison ends it. Without that one
/// the comparison runs again.
#[test]
fn t_fsm_145_the_hold_stands_again_after_a_restart_until_the_comparison_has_run() {
    // No reply had come, and none can come any more.
    let mut sent = nameless();
    let (_, record) = sent.enter(intent(10));
    sent.step(What::Release(record));
    let (lost, order_id) = lost_entry();
    let mut early = lost.copy();
    early.step(listed(vec![]));
    let mut unwritten = lost.copy();
    unwritten.step(listed(vec![among_all("H2", bought(10, 120), 0)]));
    let mut found = unwritten.copy();
    let record = unwritten.journal.pop().unwrap();
    assert_eq!(record.event, compared(&[]));
    for mut desk in [sent, lost, early] {
        let step = desk.restart();
        assert_eq!(step.queries, [every_order()]);
        assert_eq!(held_back(&desk), [true; 3]);
        desk.step(listed(vec![among_all("H2", bought(10, 120), 0)]));
        assert_eq!(held_back(&desk), [false; 3]);
    }
    let step = unwritten.restart();
    assert!(step.queries.contains(&every_order()));
    assert_eq!(held_back(&unwritten), [true; 3]);
    let step = unwritten.step(listed(vec![among_all("H2", bought(10, 120), 0)]));
    assert_eq!(unwritten.state(order_id), OrderState::Acked);
    assert_eq!(events(&step).last(), Some(&compared(&[])));
    assert_eq!(held_back(&unwritten), [false; 3]);

    found.restart();
    assert_eq!(held_back(&found), [false; 3]);
    // The order sync settles the UNKNOWN order (ADR-0061), and the hold does not stand again.
    let asked = found.wait(ACK_TIMEOUT).queries;
    assert!(asked.contains(&every_order()));
    assert!(matches!(found.state(order_id), OrderState::Unknown(_)));
    assert_eq!(held_back(&found), [false; 3]);
}

/// A list as the answer to this question.
fn listed_for(no: QuestionNo, orders: Vec<OrderReport>) -> What {
    heard(VenueReport::Orders {
        answer_to: no,
        account: ACCOUNT.parse().unwrap(),
        orders,
    })
}

/// A lost answer costs nothing but time, because the next question has a number of its own.
#[test]
fn t_fsm_025_a_lost_list_keeps_no_hold() {
    let (mut desk, order_id) = lost_entry();
    desk.open.clear();
    assert_eq!(desk.wait(ACK_TIMEOUT).queries, [every_order()]);
    desk.step(listed(vec![]));
    assert_eq!(desk.state(order_id), not_found_for_the(1));
    assert_eq!(held_back(&desk), [true, false, false]);
    desk.open.clear();
    desk.wait(MIN_SETTLE);
    let mut found = desk.copy();
    desk.step(listed(vec![]));
    assert_eq!(held_back(&desk), [false; 3]);
    found.step(listed(vec![among_all("H2", bought(10, 120), 0)]));
    assert_eq!(found.state(order_id), OrderState::Acked);
}

/// It would else be taken for the answer to a question that was asked in time.
#[test]
fn t_fsm_025_a_list_that_comes_twice_or_too_late_says_nothing_new() {
    let (mut desk, order_id) = lost_entry();
    let first = desk.oldest();
    let found = || vec![among_all("H2", bought(10, 120), 0)];
    let mut overtaken = desk.copy();
    desk.step(listed(vec![]));
    desk.wait(MIN_SETTLE);
    for orders in [vec![], found()] {
        assert_eq!(desk.step(listed_for(first, orders)), Step::default());
        assert_eq!(held_back(&desk), [true, false, false]);
    }
    desk.step(listed(found()));
    assert_eq!(desk.state(order_id), OrderState::Acked);

    // The answer to the second question comes before the one to the first.
    overtaken.wait(MIN_SETTLE);
    overtaken.open.remove(0);
    overtaken.step(listed(vec![]));
    assert_eq!(held_back(&overtaken), [false; 3]);
    let step = overtaken.step(listed_for(first, vec![]));
    assert_eq!(step, Step::default());
    assert_eq!(overtaken.state(order_id), not_found_for_the(1));
}

/// The exit goes early and has its answer. The list was asked for before it left.
#[test]
fn t_fsm_250_a_list_from_before_an_order_left_does_not_say_that_it_is_missing() {
    let (mut desk, _) = lost_entry();
    desk.step(listed(vec![]));
    assert_eq!(desk.wait(ACK_TIMEOUT).queries, [every_order()]);
    desk.contract = OTHER_CONTRACT;
    let (exit, record) = desk.protect(5);
    desk.step(What::Release(record));
    let ack = report(exit, ReportedStatus::Working, 0);
    desk.step(with_host_ids(ack, &["H5"]));
    desk.step(listed(vec![]));
    assert_eq!(desk.state(exit), OrderState::Acked);
    desk.wait(ACK_TIMEOUT);
    desk.step(listed(vec![]));
    assert_eq!(desk.state(exit), not_found_for_the(1));
}

/// The live orders and the history can both have it.
#[test]
fn t_fsm_039_an_order_that_a_list_names_twice_is_one_candidate() {
    let works = || among_all("H2", bought(10, 120), 0);
    let ended = || OrderReport {
        status: ReportedStatus::Cancelled,
        ..works()
    };
    let renamed = || {
        let mut report = works();
        report.ids.host_ids.push(native("H3"));
        report
    };
    for (reports, state) in [
        (vec![works(), works()], OrderState::Acked),
        (vec![works(), ended()], OrderState::Acked),
        (vec![ended(), works()], OrderState::Acked),
        (vec![ended(), ended()], OrderState::Cancelled),
        // One id of two is the same.
        (vec![renamed(), ended()], OrderState::Acked),
    ] {
        let (mut desk, order_id) = lost_entry();
        desk.step(listed(reports));
        assert_eq!(desk.state(order_id), state);
        assert_eq!(held_back(&desk), [false; 3]);
    }
}

/// The mapping does not know the contract of an execution, so it can be one of the lost order.
#[test]
fn t_fsm_140_an_execution_in_an_unknown_contract_keeps_a_lost_order_open() {
    let mut strange = execution("z", 1);
    strange.ids = under("H9");
    strange.contract.holding = None;
    for executions in [vec![], vec![strange]] {
        let (mut desk, order_id) = lost_entry();
        let is_there = !executions.is_empty();
        desk.step(listed(vec![]));
        desk.wait(MIN_SETTLE);
        desk.step(listed(vec![]));
        desk.step(the_history(executions));
        desk.broker_holds_nothing();
        assert_eq!(desk.state(order_id) != OrderState::NotAccepted, is_there);
        assert_eq!(desk.sums(order_id).1, if is_there { 10 } else { 0 });
    }
}
