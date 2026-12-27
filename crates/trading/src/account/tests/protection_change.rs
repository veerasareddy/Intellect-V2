//! A protective sell that is lost or has to change (13 §3, §3a): a test for each row of 08
//! §Protection. Every trade is that of `protection`: 10 contracts at 1.20, with a target of 1.50.

use super::ladder::{MINUTE, no_record};
use super::ledger::{SECOND, heard_of, is_correction, told_of};
use super::others::sale;
use super::protection::{Guarded, manual_of, rejection_of};
use super::trade::{NOTHING, fill, holds};
use super::*;
use intellect_core::trading_types::ProtectionState;

const PLACED: [&str; 2] = ["sell 4 at 1.50", "OBLIGATED 4 0 4"];
const REPAIRED: [&str; 2] = ["sell 4 at 1.50", "GAP 4 0 4"];
const REJECTED: [&str; 1] = ["OBLIGATED 4 0 0: VENUE_REJECTED 201"];
const ENDED: [&str; 1] = ["OBLIGATED 4 0 0: VENUE_REJECTED none"];
const GIVEN_UP: [&str; 1] = ["SLOW_RETRY 4 0 0"];
const PAUSES: [i64; 3] = [100 * MS, 400 * MS, 1_600 * MS];

impl Guarded {
    fn rejects(&mut self, number: usize, class: RejectClass) -> Vec<String> {
        self.stands(number, rejection_of(class), 0)
    }

    /// The venue confirms the change of the order to these terms.
    fn is_changed(&mut self, number: usize, qty: u32, cents: i64) -> Vec<String> {
        let order_id = self.orders[number - 1];
        let changed = terms(Side::Sell, qty, cents);
        self.does(told_of(shown(order_id, ReportSource::Stream, changed, 0)))
    }

    /// The three quick tries of 4 contracts are used, and the last one was order number 5.
    fn slow() -> Self {
        let mut trade = Self::placing();
        for (number, pause) in [2, 3, 4].into_iter().zip(PAUSES) {
            assert_eq!(trade.rejects(number, RejectClass::Temporary), REJECTED);
            assert_eq!(trade.waits(pause), PLACED);
            trade.leaves();
        }
        assert_eq!(trade.rejects(5, RejectClass::Temporary), GIVEN_UP);
        trade
    }

    /// The venue has rejected the terms for good.
    fn impossible() -> Self {
        let mut trade = Self::placing();
        let refused = trade.rejects(2, RejectClass::Permanent);
        assert_eq!(refused, ["CANNOT_PLACE 4 0 0"]);
        trade
    }

    fn goes_dearer(&mut self, cents: i64) -> Vec<String> {
        self.does(heard_of(is_correction(2, fill(1, "A", 4, cents, 1))))
    }

    /// Every question for the position gets this answer.
    pub(super) fn hears_what_is_held(&mut self, qty: i64) -> Vec<String> {
        let mut said = Vec::new();
        while self.desk.is_asking_for_positions() {
            said.extend(self.does(holds(qty)));
        }
        said
    }

    /// The connection was lost, and the venue has answered nothing yet since it is there again.
    fn is_back_without_an_answer(&mut self, after: i64) -> Vec<String> {
        self.desk.syncs = true;
        let mut said = self.connection(ConnectionChange::Lost);
        said.extend(self.waits(after));
        said.extend(self.connection(ConnectionChange::SignedIn));
        said
    }

    fn session(&mut self, is_open: bool) {
        self.desk.closed = (!is_open).then_some(Closed {
            ended: None,
            next_open: None,
        });
    }
}

#[test]
fn t_fsm_047_a_rejected_sell_has_three_quick_tries_after_growing_pauses() {
    for class in [RejectClass::Temporary, RejectClass::Unclassified] {
        // The reply to the submit rejects one, and the others work before they are rejected.
        for works_first in [false, true] {
            let mut trade = Guarded::placing();
            for (number, pause) in [2, 3, 4].into_iter().zip(PAUSES) {
                if works_first {
                    trade.works(number, 0);
                }
                assert_eq!(trade.rejects(number, class), REJECTED);
                assert_eq!(trade.waits(pause - 1), NOTHING, "{pause}");
                assert_eq!(trade.waits(1), PLACED);
                trade.leaves();
            }
        }
    }
}

/// 13 §3a: each further cancel counts as a temporary rejection, and an answer to a question says
/// the same as a message.
#[test]
fn t_fsm_047_the_second_cancel_of_the_venue_is_a_rejection() {
    let mut trade = Guarded::covered();
    assert_eq!(trade.is_cancelled(2, 0), REPAIRED);
    trade.leaves();
    trade.works(3, 0);
    // The code of the venue is a part of the reason.
    let mut named = trade.copy();
    let ended = OrderReport {
        venue_code: Some("202".into()),
        ..report(named.orders[2], ReportedStatus::Cancelled, 0)
    };
    let with_its_code = ["OBLIGATED 4 0 0: VENUE_REJECTED 202"];
    assert_eq!(named.does(told_of(ended)), with_its_code);
    assert_eq!(trade.is_cancelled(3, 0), ENDED);
    assert_eq!(trade.waits(PAUSES[0]), PLACED);
    // The tries of both kinds are one count.
    trade.leaves();
    assert_eq!(trade.rejects(4, RejectClass::Temporary), REJECTED);
    assert_eq!(trade.waits(PAUSES[1] - 1), NOTHING);
    assert_eq!(trade.waits(1), PLACED);
    trade.leaves();
    trade.waits(ACK_TIMEOUT);
    let answer = answered(trade.orders[4], rejection_of(RejectClass::Unclassified), 0);
    assert_eq!(trade.does(answer), REJECTED);
    assert_eq!(trade.waits(PAUSES[2] - 1), NOTHING);
    assert_eq!(trade.waits(1), PLACED);
    trade.leaves();
    assert_eq!(trade.is_cancelled(6, 0), GIVEN_UP);
}

/// 13 §2: a version is a quantity at a price. What another one has used counts no more.
#[test]
fn t_fsm_047_the_tries_are_counted_for_each_version() {
    let mut trade = Guarded::placing();
    trade.rejects(2, RejectClass::Temporary);
    trade.waits(PAUSES[0]);
    trade.leaves();
    trade.rejects(3, RejectClass::Temporary);
    // More is held, so the sell goes at once, and its first try comes after the first pause.
    let larger = ["sell 6 at 1.50", "OBLIGATED 6 0 6"];
    assert_eq!(trade.fills(1, "B", 2), larger);
    trade.leaves();
    let refused = ["OBLIGATED 6 0 0: VENUE_REJECTED 201"];
    assert_eq!(trade.rejects(4, RejectClass::Temporary), refused);
    assert_eq!(trade.waits(PAUSES[0]), larger);
}

/// A try that is held up by something else is not used up by it, and does not come sooner.
#[test]
fn t_fsm_047_a_try_that_never_left_is_not_used() {
    let mut trade = Guarded::placing();
    trade.rejects(2, RejectClass::Temporary);
    trade.waits(PAUSES[0]);
    assert_eq!(trade.withdraws(no_record()), ["sell 4 at 1.50"]);
    trade.leaves();
    trade.rejects(4, RejectClass::Temporary);
    assert_eq!(trade.waits(PAUSES[1] - 1), NOTHING);
    assert_eq!(trade.waits(1), PLACED);
}

#[test]
fn t_fsm_260_after_the_quick_tries_the_sell_waits_and_no_time_is_invented() {
    let mut trade = Guarded::slow();
    let after = trade.orders[4];
    let next_try = None;
    let slow = ProtectionState::SlowRetry { after, next_try };
    assert_eq!(trade.last().state, slow);
    assert_eq!(trade.waits(60 * MINUTE), NOTHING);
    assert_eq!(trade.orders.len(), 5);
}

#[test]
fn t_fsm_261_a_permanent_rejection_ends_the_tries() {
    let mut by_the_reply = Guarded::impossible();
    let after = by_the_reply.orders[1];
    assert_eq!(
        by_the_reply.last().state,
        ProtectionState::CannotPlace { after }
    );
    let mut after_its_ack = Guarded::covered();
    after_its_ack.rejects(2, RejectClass::Permanent);
    for trade in [&mut by_the_reply, &mut after_its_ack] {
        assert_eq!(trade.last().state.to_string(), "CANNOT_PLACE");
        assert_eq!(trade.waits(60 * MINUTE), NOTHING);
        assert_eq!(trade.orders.len(), 2);
    }
}

#[test]
fn t_fsm_056_the_first_cancel_of_the_venue_is_repaired_at_once() {
    let mut trade = Guarded::covered();
    assert_eq!(trade.is_cancelled(2, 0), REPAIRED);
    assert_eq!(trade.leaves(), ["PLACING 4 0 4"]);
    // Another version has one repair of its own.
    trade.works(3, 0);
    trade.fills(1, "B", 2);
    trade.leaves();
    trade.is_cancelled(3, 0);
    trade.leaves();
    trade.works(4, 0);
    let repaired = ["sell 6 at 1.50", "GAP 6 0 6"];
    assert_eq!(trade.is_cancelled(4, 0), repaired);

    // One that has sold a part leaves the rest.
    let mut trade = Guarded::covered();
    trade.fills(2, "S", 1);
    let repaired = ["sell 3 at 1.50", "GAP 3 0 3"];
    assert_eq!(trade.is_cancelled(2, 1), repaired);
    // That rest is the version now, and it has been repaired once.
    let mut again = trade.copy();
    again.leaves();
    again.works(3, 0);
    let ended = ["OBLIGATED 3 0 0: VENUE_REJECTED none"];
    assert_eq!(again.is_cancelled(3, 0), ended);
    // So does one that was repaired before: fewer contracts are another version.
    trade.leaves();
    trade.works(3, 0);
    trade.fills(3, "T", 1);
    let repaired = ["sell 2 at 1.50", "GAP 2 0 2"];
    assert_eq!(trade.is_cancelled(3, 1), repaired);
}

#[test]
fn t_fsm_263_only_really_other_terms_go_out_after_the_tries() {
    for start in [Guarded::slow, Guarded::impossible] {
        // More to sell.
        let mut trade = start();
        let larger = ["sell 6 at 1.50", "OBLIGATED 6 0 6"];
        assert_eq!(trade.fills(1, "B", 2), larger);
        // Fewer.
        let mut trade = start();
        trade.does(sale(77, "O", 1));
        assert_eq!(trade.orders.len(), start().orders.len() + 1);
        // Another price for the same quantity.
        let mut trade = start();
        let dearer = ["sell 4 at 1.55", "OBLIGATED 4 0 4"];
        assert_eq!(trade.goes_dearer(124), dearer);
        // The mean moves, and the price of the sell does not.
        let mut trade = start();
        let mut within = is_correction(2, fill(1, "A", 4, 120, 1));
        within.px = Px::from_micros(1_199_999);
        let before = trade.last().state.clone();
        trade.does(heard_of(within));
        assert_eq!(trade.last().state, before);
        assert_eq!(trade.orders.len(), start().orders.len());
    }
}

/// Other terms that cannot go now wait like any obligation, and nobody calls them refused.
#[test]
fn t_fsm_263_other_terms_wait_under_a_name_of_their_own() {
    for start in [Guarded::slow, Guarded::impossible] {
        let mut trade = start();
        trade.session(false);
        let waits = ["OBLIGATED 4 0 0: SESSION_CLOSED"];
        assert_eq!(trade.goes_dearer(124), waits);
        trade.session(true);
        let dearer = ["sell 4 at 1.55", "OBLIGATED 4 0 4"];
        assert_eq!(trade.waits(100 * MS), dearer);
    }
}

#[test]
fn t_fsm_263_after_a_permanent_rejection_each_version_goes_once() {
    let mut trade = Guarded::impossible();
    trade.fills(1, "B", 2);
    trade.leaves();
    let refused = ["CANNOT_PLACE 6 0 0"];
    assert_eq!(trade.rejects(3, RejectClass::Permanent), refused);
    assert_eq!(trade.waits(60 * MINUTE), NOTHING);
}

/// It is decided again at once, with a new identifier, because nobody has refused it.
#[test]
fn t_fsm_258_a_sell_without_its_record_is_decided_again_at_once() {
    let mut trade = Guarded::obligated();
    assert_eq!(trade.withdraws(no_record()), ["sell 4 at 1.50"]);
    assert_eq!(trade.orders.len(), 3);
    assert_ne!(trade.orders[1], trade.orders[2]);
    assert_eq!(trade.desk.state(trade.orders[1]), OrderState::NotSent);
    assert_eq!(trade.leaves(), ["PLACING 4 0 4"]);
    // The state is that of before, so a gap stays one.
    let mut trade = Guarded::covered();
    trade.is_cancelled(2, 0);
    assert_eq!(trade.withdraws(no_record()), ["sell 4 at 1.50"]);
}

/// While nothing takes a record, a new order would only be withdrawn again.
#[test]
fn t_fsm_258_while_nothing_takes_a_record_the_sell_waits_and_says_so() {
    let waits = ["OBLIGATED 4 0 0: NO_DURABLE_RECORD"];
    let mut trade = Guarded::obligated();
    trade.desk.can_record = false;
    assert_eq!(trade.withdraws(no_record()), waits);
    assert_eq!(trade.waits(MINUTE), NOTHING);
    assert_eq!(trade.orders.len(), 2);
    trade.desk.can_record = true;
    assert_eq!(trade.waits(100 * MS), PLACED);

    // Nor is a sell that works given up for one that could not be placed (08 §Protection).
    for mode in [ReplaceMode::CancelThenPlace, ReplaceMode::AtomicAmend] {
        let mut trade = Guarded::covered();
        trade.desk.capabilities.replace_mode = mode;
        trade.desk.can_record = false;
        let waits = ["GAP 8 4 4: NO_DURABLE_RECORD"];
        assert_eq!(trade.fills(1, "B", 4), waits);
        trade.desk.can_record = true;
        assert_eq!(trade.waits(100 * MS).len(), 2);
    }
}

fn too_much() -> Reason {
    let evidence = [
        ("contract", EvidenceValue::Text(CONTRACT.to_owned())),
        ("asked_qty", EvidenceValue::Integer(4)),
        ("room_qty", EvidenceValue::Integer(0)),
        ("sells", EvidenceValue::Items(vec![])),
    ];
    Reason::new(ReasonCode::SellWouldExceedLong, evidence)
}

/// 13 §3a, "A protective sell the engine itself refuses". No slow try has a time yet.
#[test]
fn t_fsm_307_a_sell_that_the_recheck_refuses_waits_for_its_slow_try() {
    let mut trade = Guarded::obligated();
    assert_eq!(trade.withdraws(too_much()), GIVEN_UP);
    let after = trade.orders[1];
    let next_try = None;
    let slow = ProtectionState::SlowRetry { after, next_try };
    assert_eq!(trade.last().state, slow);
    assert_eq!(trade.waits(60 * MINUTE), NOTHING);

    // The re-check itself: the broker holds none any more, and that goes on after a lost connection
    // (ADR-0056). When it holds enough again, another quantity goes at once, and the refused one
    // waits.
    let refused = || {
        let mut trade = Guarded::covered();
        trade.fills(2, "S", 4);
        trade.does(holds(3));
        trade.fills(1, "B", 4);
        trade.does(holds(0));
        assert_eq!(trade.leaves(), GIVEN_UP);
        trade.connection(ConnectionChange::Lost);
        assert_eq!(trade.connection(ConnectionChange::SignedIn), NOTHING);
        trade
    };
    let mut larger = refused();
    assert_eq!(larger.fills(1, "C", 1), ["SLOW_RETRY 5 0 0"]);
    let went = larger.hears_what_is_held(5);
    assert_eq!(went, ["sell 5 at 1.50", "OBLIGATED 5 0 5"]);
    let mut same = refused();
    assert_eq!(same.hears_what_is_held(4), NOTHING);
    assert_eq!(same.waits(60 * MINUTE), NOTHING);
    // A restart begins anew (T-FSM-272).
    assert_eq!(refused().restarts(), PLACED);
}

/// A smaller room is another quantity (T-FSM-263), so there the sell goes at once.
#[test]
fn t_fsm_307_what_there_is_room_for_goes_at_once() {
    let mut trade = Guarded::covered();
    trade.fills(2, "S", 4);
    trade.does(holds(3));
    trade.fills(1, "B", 4);
    trade.does(holds(3));
    assert_eq!(trade.leaves(), ["sell 3 at 1.50", "OBLIGATED 4 0 3"]);
}

/// 13 §3, "Session guard", and ADR-0057: that the session has closed is no refusal.
#[test]
fn t_fsm_045_a_sell_that_meets_the_end_of_its_session_goes_at_the_open() {
    let mut trade = Guarded::obligated();
    trade.session(false);
    let closed = ["OBLIGATED 4 0 0: SESSION_CLOSED"];
    assert_eq!(
        trade.withdraws(Reason::new(ReasonCode::SessionClosed, [])),
        closed
    );
    assert_eq!(trade.waits(60 * MINUTE), NOTHING);
    trade.session(true);
    assert_eq!(trade.waits(100 * MS), PLACED);
}

/// A cancel that is heard of after the session of its order is the end of that session, and uses no
/// repair.
#[test]
fn t_fsm_267_a_cancel_from_the_last_session_is_no_loss() {
    let mut trade = Guarded::covered();
    trade.connection(ConnectionChange::Lost);
    trade.desk.next_session = Some(TsNs(START + SECOND));
    trade.waits(SECOND);
    trade.connection(ConnectionChange::SignedIn);
    for number in [2, 3] {
        assert_eq!(trade.is_cancelled(number, 0), REPAIRED);
        trade.leaves();
        trade.works(number + 1, 0);
    }
    assert_eq!(trade.is_cancelled(4, 0), ENDED);
}

/// ADR-0057: the end of a session ends neither state. The close of the last day does (T-FSM-271).
#[test]
fn t_fsm_271_a_sell_that_was_given_up_stays_so_until_the_last_close() {
    for start in [Guarded::slow, Guarded::impossible] {
        let mut trade = start();
        trade.session(false);
        assert_eq!(trade.waits(60 * MINUTE), NOTHING);
        trade.session(true);
        assert_eq!(trade.waits(60 * MINUTE), NOTHING);
        // The connection says nothing about the terms either.
        trade.connection(ConnectionChange::Lost);
        assert_eq!(trade.connection(ConnectionChange::SignedIn), NOTHING);
        let left = CLOSE - trade.desk.now;
        assert_eq!(trade.waits(left), ["NONE 0 0 0"]);
    }
}

#[test]
fn t_fsm_266_a_sell_that_was_given_up_is_over_with_its_position() {
    for start in [Guarded::slow, Guarded::impossible] {
        assert_eq!(start().takes_back("A", 4), ["NONE 0 0 0"]);
    }
}

/// An exit takes over from both, and what is wanted after it begins anew.
#[test]
fn t_fsm_053_an_exit_takes_over_from_a_sell_that_was_given_up() {
    for start in [Guarded::slow, Guarded::impossible] {
        let mut trade = start();
        let exit = trade.orders.len() + 1;
        trade.sells(super::protection::EXIT, 4);
        assert_eq!(trade.waits(0), ["EXIT_MODE 4 0 4"]);
        trade.leaves();
        trade.works(exit, 0);
        assert_eq!(trade.is_cancelled(exit, 0), PLACED);
    }
}

#[test]
fn t_fsm_272_the_quick_tries_start_again() {
    for start in [Guarded::slow, Guarded::impossible] {
        let mut trade = start();
        assert_eq!(trade.restarts(), PLACED);
        let last = trade.orders.len();
        trade.leaves();
        assert_eq!(trade.rejects(last, RejectClass::Temporary), REJECTED);
        assert_eq!(trade.waits(PAUSES[0]), PLACED);
    }
}

/// The venue names the end of an order that the engine wanted dead in any of these ways, before a
/// restart or after it.
#[test]
fn t_fsm_148_the_end_that_was_wanted_is_no_refusal_however_it_is_named() {
    let ends = [
        ReportedStatus::Cancelled,
        ReportedStatus::Expired,
        rejection_of(RejectClass::Temporary),
        rejection_of(RejectClass::Permanent),
    ];
    for end in ends {
        for restarts in [false, true] {
            let mut trade = Guarded::replacing();
            // So that what is wanted has the terms of the old order again.
            trade.takes_back("B", 4);
            if restarts {
                trade.restarts();
            }
            assert_eq!(trade.stands(2, end.clone(), 0), PLACED, "{end:?}");
        }
    }
}

#[test]
fn t_fsm_149_a_sell_that_does_not_die_in_time_holds_the_next_one_back() {
    let unknown = ["OBLIGATED 8 0 4: PROTECTION_STATE_UNKNOWN:order_unknown"];
    let mut trade = Guarded::replacing();
    assert_eq!(trade.waits(2_000 * MS - 1), NOTHING);
    assert_eq!(trade.waits(1), unknown);
    assert_eq!(trade.waits(MINUTE), NOTHING);
    assert_eq!(trade.orders.len(), 2);
    // T-FSM-265: the evidence comes.
    let mut works = trade.copy();
    let answer = answered(works.orders[1], ReportedStatus::Working, 0);
    let found = works.does(answer);
    assert_eq!(found[0], "GAP 8 4 4");
    let answer = answered(trade.orders[1], ReportedStatus::Cancelled, 0);
    let placed = ["sell 8 at 1.50", "OBLIGATED 8 0 8"];
    assert_eq!(trade.does(answer), placed);
}

#[test]
fn t_fsm_265_the_end_of_an_unknown_sell_is_judged_like_any_other() {
    let unknown = || {
        let mut trade = Guarded::placing();
        trade.waits(ACK_TIMEOUT);
        trade
    };
    let mut trade = unknown();
    let order_id = trade.orders[1];
    let rejected = answered(order_id, rejection_of(RejectClass::Permanent), 0);
    assert_eq!(trade.does(rejected), ["CANNOT_PLACE 4 0 0"]);
    let mut trade = unknown();
    let ended = answered(order_id, ReportedStatus::Cancelled, 0);
    assert_eq!(trade.does(ended), PLACED);
    let mut trade = unknown();
    assert_eq!(trade.fills(2, "S", 4), ["NONE 0 0 0"]);
}

/// One native order throughout, and the larger of both quantities can fill until the venue has
/// answered.
#[test]
fn t_fsm_150_a_sell_is_changed_in_place() {
    let mut trade = Guarded::covered().in_place();
    let asked = ["change 2 to 8 at 1.50", "GAP 8 4 8"];
    assert_eq!(trade.fills(1, "B", 4), asked);
    assert_eq!(trade.leaves(), NOTHING);
    assert_eq!(trade.order(2).state(), OrderState::ReplacePending);
    assert_eq!(trade.waits(SECOND), NOTHING);
    assert_eq!(trade.is_changed(2, 8, 150), ["COVERED 8 8 8"]);
    assert_eq!(trade.orders.len(), 2);

    // Another price alone leaves the sell in force, and it covers all the while.
    let mut trade = Guarded::covered().in_place();
    let asked = ["change 2 to 4 at 1.55", "COVERED 4 4 4"];
    assert_eq!(trade.goes_dearer(124), asked);
    let created = trade.order(2).created().purpose;
    assert_eq!(created, OrderPurpose::Protect(OrderMark::FillProtection));
    trade.leaves();
    assert_eq!(trade.is_changed(2, 4, 155), NOTHING);
    assert_eq!(trade.waits(SECOND), NOTHING);
    // After a restart it is still what the engine wanted.
    trade.restarts();
    let answer = answered(trade.orders[1], ReportedStatus::Working, 0);
    assert_eq!(trade.does(answer), ["COVERED 4 4 4"]);

    // What has filled is a part of the whole quantity that the venue is told.
    let mut trade = Guarded::covered().in_place();
    trade.fills(2, "S", 1);
    let asked = ["change 2 to 6 at 1.50", "GAP 5 3 5"];
    assert_eq!(trade.fills(1, "B", 2), asked);
}

/// The engine makes a change in the step of a command that is refused. The command keeps its answer.
#[test]
fn a_change_leaves_the_answer_to_a_command_alone() {
    let mut trade = Guarded::covered().in_place();
    trade.desk.can_record = false;
    trade.fills(1, "B", 4);
    trade.desk.can_record = true;
    let order_id = trade.orders[0];
    let step = trade.desk.step(What::Change {
        order_id,
        qty: NonZeroU32::new(10).unwrap(),
        price: OrderPrice::Limit(px(120)),
    });
    assert_eq!(step.refused, Some(Refusal::NothingToChange(order_id)));
    let is_change = |it: &Record| matches!(it.event, Event::OrderReplaceRequested(_));
    assert!(step.records.iter().any(is_change), "{step:?}");
}

/// What the entry fills while a change is on its way is asked for when that is settled.
#[test]
fn t_fsm_150_the_next_change_waits_for_the_answer_to_the_last_one() {
    let mut trade = Guarded::covered().in_place();
    trade.fills(1, "B", 2);
    trade.leaves();
    let waits = ["GAP 8 4 6: SELL_WOULD_EXCEED_LONG"];
    assert_eq!(trade.fills(1, "C", 2), waits);
    let asked = ["change 2 to 8 at 1.50", "GAP 8 6 8"];
    assert_eq!(trade.is_changed(2, 6, 150), asked);
}

/// The three reasons for cancel and place at a venue that changes an order in place (08 §Order).
#[test]
fn t_fsm_147_a_change_whose_answer_could_be_mistaken_is_not_made_in_place() {
    let replaced = ["GAP 8 4 4", "cancel 2 REPLACEMENT"];
    // One was refused.
    let mut trade = Guarded::covered().in_place();
    trade.fills(1, "B", 4);
    trade.leaves();
    assert_eq!(trade.stands(2, ReportedStatus::ChangeRefused, 0), replaced);
    // One has no clear answer.
    let mut trade = Guarded::covered().in_place();
    trade.fills(1, "B", 4);
    trade.leaves();
    trade.waits(ACK_TIMEOUT);
    let old = shown(
        trade.orders[1],
        ReportSource::Query,
        terms(Side::Sell, 4, 150),
        0,
    );
    let settled = trade.does(told_of(old));
    // The change can still take effect, so the larger quantity counts on.
    assert_eq!(settled, ["cancel 2 REPLACEMENT"]);
    assert_eq!(trade.order(2).open_qty(), 8);
    // It had these terms before.
    let mut trade = Guarded::covered().in_place();
    trade.goes_dearer(124);
    trade.leaves();
    trade.is_changed(2, 4, 155);
    let back = is_correction(3, fill(1, "A", 4, 120, 1));
    let asked = trade.does(heard_of(back));
    assert_eq!(asked, ["COVERED 4 4 4", "cancel 2 REPLACEMENT"]);
}

/// REQ-A-031: no way that is not declared is emulated, and one that makes two orders is not used
/// for the whole quantity (13 §3).
#[test]
fn t_fsm_147_a_venue_that_does_not_change_in_place_is_never_asked_to() {
    for mode in [
        ReplaceMode::CancelThenPlace,
        ReplaceMode::BrokerCancelReplace,
    ] {
        let mut trade = Guarded::covered();
        trade.desk.capabilities.replace_mode = mode;
        let ended = ["GAP 8 4 4", "cancel 2 REPLACEMENT"];
        assert_eq!(trade.fills(1, "B", 4), ended);
        let record = trade.desk.journal.last().unwrap().event_id;
        let step = trade.desk.step(What::Release(record));
        assert!(
            matches!(*step.commands, [VenueCommand::Cancel { .. }]),
            "{step:?}"
        );
    }
}

/// 13 §3, `CANCEL_THEN_PLACE`: "place for the remaining open qty".
#[test]
fn t_prt_019_the_old_sell_fills_while_its_cancel_is_on_its_way() {
    let mut trade = Guarded::replacing();
    assert_eq!(trade.fills(2, "S", 3), ["REPLACING 5 1 1"]);
    let placed = ["sell 5 at 1.50", "OBLIGATED 5 0 5"];
    assert_eq!(trade.is_cancelled(2, 3), placed);
    // All of it, and then the entry fills no more.
    let mut trade = Guarded::replacing();
    assert_eq!(trade.fills(2, "S", 4), PLACED);
    // The late word on the cancel changes nothing.
    assert_eq!(trade.stands(2, ReportedStatus::CancelRefused, 4), NOTHING);
    assert_eq!(trade.orders.len(), 3);
}

/// 13 §3, `ATOMIC_AMEND`: "on reject the old order stays".
#[test]
fn t_prt_020_the_old_sell_stays_when_its_change_is_refused() {
    let mut trade = Guarded::covered().in_place();
    trade.fills(1, "B", 4);
    trade.leaves();
    let refused = trade.stands(2, ReportedStatus::ChangeRefused, 0);
    assert_eq!(refused, ["GAP 8 4 4", "cancel 2 REPLACEMENT"]);
    assert_eq!(trade.order(2).open_qty(), 4);
    // Only the proof of its end brings the next one.
    assert_eq!(trade.leaves(), ["REPLACING 8 4 4"]);
    assert_eq!(trade.orders.len(), 2);
    let placed = ["sell 8 at 1.50", "OBLIGATED 8 0 8"];
    assert_eq!(trade.is_cancelled(2, 0), placed);
}

/// REQ-PRT-004: "placing the new sell only after the old one is terminal with evidence".
#[test]
fn t_prt_021_the_connection_is_lost_in_the_middle_of_a_change() {
    // The old sell was cancelled at the venue, and nobody has heard of it.
    let mut trade = Guarded::replacing();
    trade.connection(ConnectionChange::Lost);
    trade.waits(MINUTE);
    assert_eq!(trade.orders.len(), 2);
    trade.connection(ConnectionChange::SignedIn);
    assert_eq!(trade.orders.len(), 2);
    let answer = answered(trade.orders[1], ReportedStatus::Cancelled, 0);
    let placed = ["sell 8 at 1.50", "OBLIGATED 8 0 8"];
    assert_eq!(trade.does(answer), placed);

    // A change in place was on its way. The larger quantity counts until the venue has answered.
    let mut trade = Guarded::covered().in_place();
    trade.fills(1, "B", 4);
    trade.leaves();
    trade.connection(ConnectionChange::Lost);
    trade.waits(MINUTE);
    trade.connection(ConnectionChange::SignedIn);
    assert_eq!(trade.order(2).open_qty(), 8);
    assert_eq!(trade.orders.len(), 2);
    let changed = shown(
        trade.orders[1],
        ReportSource::Query,
        terms(Side::Sell, 8, 150),
        0,
    );
    trade.does(told_of(changed));
    assert_eq!(trade.last().state, ProtectionState::Covered);

    // One that had not left is taken back, and asked for again when the venue is there.
    let mut trade = Guarded::covered().in_place();
    trade.fills(1, "B", 4);
    trade.connection(ConnectionChange::Lost);
    trade.withdraws(Reason::new(ReasonCode::VenueNotReady, []));
    assert_eq!(trade.order(2).open_qty(), 4);
    let asked = ["change 2 to 8 at 1.50", "GAP 8 4 8"];
    assert_eq!(trade.connection(ConnectionChange::SignedIn), asked);
}

const NOT_SYNCED: [&str; 1] = ["OBLIGATED 4 0 0: PROTECTION_STATE_UNKNOWN:venue_not_syncing"];

/// The pause of a try passes while the venue is away. The try waits for the list and the position
/// (T-FSM-045), and the count goes on where it was.
#[test]
fn t_fsm_047_a_try_whose_time_comes_during_a_lost_link_goes_after_the_first_answers() {
    let mut trade = Guarded::placing();
    trade.rejects(2, RejectClass::Temporary);
    assert_eq!(trade.is_back_without_an_answer(MINUTE), NOT_SYNCED);
    assert_eq!(trade.does(listed(vec![])), NOTHING);
    assert_eq!(trade.hears_what_is_held(4), PLACED);
    trade.leaves();
    assert_eq!(trade.rejects(3, RejectClass::Temporary), REJECTED);
    assert_eq!(trade.waits(PAUSES[1] - 1), NOTHING);
    assert_eq!(trade.waits(1), PLACED);
}

/// The venue has ended the sell while nobody could hear it. That is its one repair (T-FSM-056).
#[test]
fn t_fsm_056_a_sell_that_ended_during_a_lost_link_is_repaired_after_the_first_answers() {
    let mut trade = Guarded::covered();
    trade.is_back_without_an_answer(MINUTE);
    let ended = report(trade.orders[1], ReportedStatus::Cancelled, 0);
    trade.does(listed(vec![ended]));
    trade.hears_what_is_held(4);
    assert_eq!(trade.orders.len(), 3);
    trade.leaves();
    trade.works(3, 0);
    assert_eq!(trade.is_cancelled(3, 0), ENDED);
}

/// A lost link says nothing about the terms, and a restart begins the tries anew (T-FSM-272). Both
/// wait for the first answers.
#[test]
fn t_fsm_260_a_sell_that_was_given_up_stays_so_over_a_lost_link_and_not_over_a_restart() {
    for start in [Guarded::slow, Guarded::impossible] {
        let mut trade = start();
        let orders = trade.orders.len();
        assert_eq!(trade.is_back_without_an_answer(MINUTE), NOTHING);
        assert_eq!(trade.does(listed(vec![])), NOTHING);
        assert_eq!(trade.hears_what_is_held(4), NOTHING);
        assert_eq!(trade.orders.len(), orders);

        trade.desk.connected = false;
        trade.restarts();
        assert_eq!(trade.orders.len(), orders);
        trade.desk.connected = true;
        trade.connection(ConnectionChange::SignedIn);
        trade.does(listed(vec![]));
        assert_eq!(trade.orders.len(), orders);
        assert_eq!(trade.hears_what_is_held(4), PLACED);
    }
}

/// The answer to a change was lost with the link. The larger quantity counts until the venue has
/// shown which terms it has, and there is no second sell at any time.
#[test]
fn t_fsm_150_a_change_whose_answer_was_lost_with_the_link_is_settled_after_it() {
    for (qty, is_there) in [(8, true), (4, false)] {
        for restarts in [false, true] {
            let mut trade = Guarded::covered().in_place();
            trade.fills(1, "B", 4);
            trade.leaves();
            if restarts {
                trade.desk.syncs = true;
                trade.restarts();
                trade.connection(ConnectionChange::SignedIn);
            } else {
                trade.is_back_without_an_answer(MINUTE);
            }
            assert_eq!(trade.order(2).open_qty(), 8);
            let word = shown(
                trade.orders[1],
                ReportSource::Query,
                terms(Side::Sell, qty, 150),
                0,
            );
            trade.does(listed(vec![word.clone()]));
            trade.hears_what_is_held(8);
            assert_eq!(trade.orders.len(), 2);
            if is_there {
                let state = trade.last().state.to_string();
                assert_eq!(state, "COVERED", "{restarts}");
                continue;
            }
            // Old terms prove something only after the time for an answer (T-FSM-232). The change can
            // still take effect then, so the sell goes before the next one comes.
            trade.waits(ACK_TIMEOUT);
            trade.does(told_of(word));
            let state = trade.last().state.to_string();
            assert!(trade.order(2).is_being_ended(), "{state} {restarts}");
            assert_eq!(trade.order(2).open_qty(), 8);
            trade.leaves();
            trade.is_cancelled(2, 0);
            assert_eq!(trade.orders.len(), 3, "{restarts}");
            assert_eq!(trade.order(3).open_qty(), 8);
        }
    }
}

/// The exit clears the sell also while a change of it waits or is on its way.
#[test]
fn an_exit_ends_a_sell_that_is_being_changed() {
    let mut trade = Guarded::entering(manual_of(10, Some(250_000))).in_place();
    trade.fills(1, "A", 4);
    trade.leaves();
    trade.works(2, 0);
    trade.fills(1, "B", 4);
    let (order_id, cause) = (trade.orders[1], CancelCause::StopLadder);
    let wanted = trade.does(What::Cancel { order_id, cause });
    assert_eq!(wanted, ["GAP 8 4 4", "cancel 2 STOP_LADDER"]);
}

/// The owner has set 1.60 in place, and the venue has it.
fn owners() -> Guarded {
    let mut trade = Guarded::covered().in_place();
    let order_id = trade.orders[1];
    let step = trade.desk.wants_changed(order_id, 4, 160);
    trade.desk.step(What::Release(record_of(&step)));
    let changed = terms(Side::Sell, 4, 160);
    trade.does(told_of(shown(order_id, ReportSource::Stream, changed, 0)));
    trade
}

/// What is wanted after nothing was wanted is wanted anew (T-FSM-257).
#[test]
fn the_tries_end_with_the_position() {
    for class in [RejectClass::Permanent, RejectClass::Temporary] {
        let mut trade = Guarded::placing();
        trade.stands(2, rejection_of(class), 0);
        assert_eq!(trade.takes_back("A", 4), ["NONE 0 0 0"]);
        let placed = ["sell 4 at 1.50", "OBLIGATED 4 0 4"];
        assert_eq!(trade.fills(1, "B", 4), placed);
    }
}

/// A sell for the room alone that is given up is called so, though more is held.
#[test]
fn a_sell_for_the_room_is_given_up_too() {
    let mut trade = Guarded::covered();
    trade.fills(2, "S", 4);
    trade.does(holds(3));
    trade.fills(1, "B", 4);
    trade.does(holds(3));
    trade.leaves();
    trade.leaves();
    let number = trade.orders.len();
    let said = trade.stands(number, rejection_of(RejectClass::Permanent), 0);
    assert_eq!(said, ["CANNOT_PLACE 4 0 0"]);
}

/// After a price of the owner's, one of the engine's own is its own again.
#[test]
fn a_change_of_the_engine_after_one_of_the_owner() {
    let mut trade = owners();
    let asked = trade.does(heard_of(is_correction(2, fill(1, "A", 4, 124, 1))));
    assert_eq!(asked, ["change 2 to 4 at 1.55", "COVERED 4 4 4"]);
    trade.leaves();
    let changed = shown(
        trade.orders[1],
        ReportSource::Stream,
        terms(Side::Sell, 4, 155),
        0,
    );
    assert_eq!(trade.does(told_of(changed)), Vec::<String>::new());
    assert_eq!(trade.waits(SECOND), Vec::<String>::new());
}

/// A price that the venue refused is not in force, so it is had by cancel and place.
#[test]
fn a_refused_price_is_not_in_force() {
    let mut trade = Guarded::covered().in_place();
    trade.does(heard_of(is_correction(2, fill(1, "A", 4, 124, 1))));
    trade.leaves();
    let refused = trade.stands(2, ReportedStatus::ChangeRefused, 0);
    assert_eq!(refused, ["cancel 2 REPLACEMENT"]);
}

/// The owner's price is what the engine wants by now. The sell stays as it is.
#[test]
fn a_sell_that_has_the_wanted_price_stays() {
    let mut trade = owners();
    let moved = heard_of(is_correction(2, fill(1, "A", 4, 128, 1)));
    assert_eq!(trade.does(moved), ["COVERED 4 4 4"]);
    assert_eq!(trade.last().desired.as_ref().unwrap().price, px(160));
}
