//! Which end is the end of the order, at a venue that gives an order a new id with a change (08
//! §Order, ADR-0055, points 1, 2, 4 and 17). Scenario 114, `END_OF_ONE_ID`.

use super::protection::Guarded;
use super::*;

const STREAM: ReportSource = ReportSource::Stream;
const ANSWER: ReportSource = ReportSource::Query;
const LOST: OrderState = OrderState::Unknown(UnknownCause::ChangeUnanswered);
const WORKING: ReportedStatus = ReportedStatus::Working;
const ENDED: ReportedStatus = ReportedStatus::Cancelled;
const REFUSED: ReportedStatus = ReportedStatus::ChangeRefused;

/// A sell of 8 at 1.60.
struct Sold {
    desk: Desk,
    order_id: OrderId,
}

impl Sold {
    fn working(host_ids: &[&str]) -> Self {
        let mut desk = Desk::new();
        desk.capabilities.lookup = OrderLookup::ByClientRef;
        let (order_id, record) = desk.protect(8);
        desk.step(What::Release(record));
        let mut it = Self { desk, order_id };
        it.says(WORKING, 8, STREAM, host_ids);
        assert_eq!(it.state(), OrderState::Acked);
        it
    }

    /// A change to 5 contracts has left.
    fn changing(host_ids: &[&str]) -> Self {
        let mut it = Self::working(host_ids);
        it.desk.change(it.order_id, 5, 160);
        it
    }

    /// Nobody has answered the change, and the old terms are shown.
    fn unsettled() -> Self {
        let mut it = Self::changing(&["X"]);
        it.desk.wait(ACK_TIMEOUT);
        it.says(WORKING, 8, ANSWER, &["X"]);
        assert_eq!(it.state(), OrderState::Acked);
        it
    }

    /// The change was confirmed with these ids.
    fn changed(host_ids: &[&str]) -> Self {
        let mut it = Self::changing(&["X"]);
        it.says(WORKING, 5, STREAM, host_ids);
        assert_eq!(it.state(), OrderState::Acked);
        it
    }

    fn copy(&self) -> Self {
        let (desk, order_id) = (self.desk.copy(), self.order_id);
        Self { desk, order_id }
    }

    fn says(
        &mut self,
        status: ReportedStatus,
        qty: u32,
        source: ReportSource,
        host_ids: &[&str],
    ) -> Step {
        let terms = terms(Side::Sell, qty, 160);
        let word = shown(self.order_id, source, terms, 0);
        self.desk
            .step(with_host_ids(OrderReport { status, ..word }, host_ids))
    }

    /// The stream says that it has ended. The venue is asked at once.
    fn ends(&mut self, host_ids: &[&str]) {
        let step = self.says(ENDED, 8, STREAM, host_ids);
        assert_eq!(step.queries.len(), 1, "{host_ids:?}");
        assert_ne!(self.state(), ENDED_STATE);
    }

    fn state(&self) -> OrderState {
        self.desk.state(self.order_id)
    }

    /// What it covers and what can still fill.
    fn counts(&self) -> (u32, u32) {
        let order = self.desk.account.order(self.order_id).unwrap();
        (order.working_qty(), order.open_qty())
    }

    /// T-FSM-366: it goes on as cover for the time of the venue, and no longer.
    fn is_lost_in_time(&mut self, covers: u32, can_fill: u32) {
        assert_eq!(self.counts(), (covers, can_fill));
        self.desk.wait(ACK_TIMEOUT - 1);
        assert_eq!(self.state(), OrderState::Acked);
        self.desk.wait(1);
        assert_eq!(self.state(), LOST);
        assert_eq!(self.counts(), (0, can_fill));
        // Only an answer settles it, or a word that shows an id working that has not ended.
        for (status, host_ids) in [(WORKING, &[][..]), (REFUSED, &["X"])] {
            let mut later = self.copy();
            later.says(status, 8, STREAM, host_ids);
            assert_eq!(later.state(), LOST);
        }
        let mut works = self.copy();
        works.says(WORKING, 5, ANSWER, &["Y"]);
        assert_eq!(works.state(), OrderState::Acked);
        assert_eq!(works.counts().0, 5);
        self.says(ENDED, 5, ANSWER, &["Y"]);
        assert_eq!(self.state(), ENDED_STATE);
    }
}

const ENDED_STATE: OrderState = OrderState::Cancelled;

#[test]
fn t_fsm_366_an_end_that_can_be_that_of_the_order_leaves_no_cover_for_ever() {
    // A change is unsettled. An end that names no id can be that of any.
    for host_ids in [&["X"][..], &[]] {
        let mut it = Sold::unsettled();
        it.ends(host_ids);
        it.is_lost_in_time(5, 8);
    }
    // A confirmed change has named no new id.
    for host_ids in [&["X"][..], &[]] {
        let mut it = Sold::changed(&[]);
        it.ends(host_ids);
        it.is_lost_in_time(5, 5);
    }
    // The new id is known, and the end names none.
    let mut it = Sold::changed(&["Y"]);
    it.ends(&[]);
    it.is_lost_in_time(5, 5);
}

/// A word that comes twice does not give the venue its time again.
#[test]
fn t_fsm_366_the_time_runs_from_the_first_end() {
    let mut it = Sold::unsettled();
    it.ends(&["X"]);
    it.desk.wait(ACK_TIMEOUT - 1);
    it.says(ENDED, 8, STREAM, &["X"]);
    it.desk.wait(1);
    assert_eq!(it.state(), LOST);
}

/// The answer to an earlier question can be from before the end.
#[test]
fn t_fsm_366_only_the_answer_to_a_later_question_counts() {
    let mut it = Sold::unsettled();
    it.desk.asks_for(it.order_id);
    it.ends(&["X"]);
    // The desk answers the oldest question.
    it.says(WORKING, 8, ANSWER, &["X"]);
    it.desk.wait(ACK_TIMEOUT);
    assert_eq!(it.state(), LOST);
}

/// The change was settled after the end, so the end can be that of the order from then on.
#[test]
fn t_fsm_366_a_late_answer_to_a_change_makes_an_earlier_end_one_of_the_order() {
    let mut it = Sold::changing(&["X"]);
    // Two ids are shown working, and the old one ends.
    it.says(WORKING, 8, STREAM, &["X"]);
    it.says(WORKING, 8, STREAM, &["Y"]);
    it.desk.wait(ACK_TIMEOUT);
    it.says(WORKING, 8, ANSWER, &["X", "Y"]);
    assert_eq!(it.state(), OrderState::Acked);
    it.ends(&["X"]);
    // The new one counts, so nothing runs out.
    it.desk.wait(2 * ACK_TIMEOUT);
    assert_eq!(it.state(), OrderState::Acked);
    assert_eq!(it.counts().0, 5);
    // Now that one is of a refused change, and none is left.
    it.says(REFUSED, 8, STREAM, &[]);
    assert_eq!(it.state(), OrderState::Acked);
    it.desk.wait(ACK_TIMEOUT - 1);
    assert_eq!(it.state(), OrderState::Acked);
    it.desk.wait(1);
    assert_eq!(it.state(), LOST);
    it.says(ENDED, 8, ANSWER, &["X"]);
    assert_eq!(it.state(), ENDED_STATE);
}

/// T-FSM-037 and T-FSM-038 after such an end: the order stays REPLACE_PENDING and is asked for.
#[test]
fn t_fsm_038_a_word_about_the_change_does_not_show_that_the_order_works() {
    for (status, qty, first, of_the_word) in [
        (REFUSED, 8, "X", &[][..]),
        (REFUSED, 8, "X", &["Y"]),
        // The confirmation names the id that has ended.
        (WORKING, 5, "Y", &["Y"]),
        // It names none, so the end can be that of the new one.
        (WORKING, 5, "X", &[]),
    ] {
        let mut it = Sold::changing(&["X"]);
        it.ends(&[first]);
        it.desk.wait(1);
        let last = if status == REFUSED { "X" } else { "Y" };
        let step = it.says(status, qty, STREAM, of_the_word);
        let says_why = |event: &Event| matches!(event, Event::OrderAcked(_));
        assert!(!events(&step).iter().any(says_why));
        assert_eq!(it.state(), OrderState::ReplacePending);
        let mut lost = it.copy();
        lost.desk.wait(ACK_TIMEOUT);
        lost.desk.wait(ACK_TIMEOUT);
        assert_eq!(lost.state(), LOST);
        assert_eq!(lost.counts(), (0, 8));
        it.desk.asks_for(it.order_id);
        while it.state() == OrderState::ReplacePending {
            it.says(ENDED, 5, ANSWER, &[last]);
        }
        assert_eq!(it.state(), ENDED_STATE);
    }
}

/// The refused change is settled by the answer that shows the order working as it was.
#[test]
fn t_fsm_038_the_answer_after_the_refusal_says_that_the_order_goes_on() {
    let mut it = Sold::changing(&["X"]);
    it.ends(&["Y"]);
    it.says(REFUSED, 8, STREAM, &[]);
    assert_eq!(it.state(), OrderState::Acked, "X counts");

    let mut it = Sold::changing(&["X"]);
    it.ends(&[]);
    it.says(REFUSED, 8, STREAM, &[]);
    assert_eq!(it.state(), OrderState::ReplacePending);
    // The first question left before the refusal.
    it.says(WORKING, 8, ANSWER, &["X"]);
    assert_eq!(it.state(), OrderState::ReplacePending);
    let step = it.says(WORKING, 8, ANSWER, &["X"]);
    let is_refused = |event: &Event| {
        matches!(event, Event::OrderAcked(it)
            if matches!(it.outcome, AckOutcome::ChangeRefused { .. }))
    };
    assert!(events(&step).iter().any(is_refused));
    assert_eq!(it.counts(), (8, 8));
}

/// Case 1b of the review of M1-23: the engine starts between a change and its refusal.
#[test]
fn t_fsm_038_a_refusal_after_a_restart_keeps_the_id_of_the_change_from_ending_the_order() {
    for ids_of_the_refusal in [&["Y"][..], &[]] {
        let mut it = Sold::changing(&["X"]);
        it.desk.restart();
        it.says(REFUSED, 8, STREAM, ids_of_the_refusal);
        assert!(matches!(it.state(), OrderState::Unknown(_)));
        for source in [STREAM, ANSWER] {
            it.says(ENDED, 8, source, &["Y"]);
            assert!(matches!(it.state(), OrderState::Unknown(_)));
            assert_eq!(it.counts(), (0, 8));
        }
        it.desk.wait(ACK_TIMEOUT);
        let mut works = it.copy();
        works.says(WORKING, 8, ANSWER, &["X"]);
        assert_eq!(works.counts(), (8, 8));
        it.says(ENDED, 8, ANSWER, &["X"]);
        assert_eq!(it.state(), ENDED_STATE);
    }
}

/// Case 1c: the venue had named the order by nothing before the change. The one id that is known
/// can be that of the refused change.
#[test]
fn t_fsm_038_without_an_id_from_before_the_change_the_stream_ends_nothing() {
    let mut it = Sold::changing(&[]);
    it.says(REFUSED, 8, STREAM, &["Y"]);
    assert_eq!(it.state(), OrderState::Acked);
    it.ends(&["Y"]);
    it.desk.wait(ACK_TIMEOUT);
    assert_eq!(it.state(), LOST);
    it.says(ENDED, 8, ANSWER, &["Y"]);
    assert_eq!(it.state(), ENDED_STATE);

    // With two of them the answer has to name both.
    let mut it = Sold::changing(&[]);
    it.says(REFUSED, 8, STREAM, &["Y"]);
    it.says(WORKING, 8, STREAM, &["X"]);
    it.ends(&["Y"]);
    it.says(ENDED, 8, ANSWER, &["Y"]);
    assert_eq!(it.state(), OrderState::Acked);
    it.desk.wait(ACK_TIMEOUT);
    it.says(ENDED, 8, ANSWER, &["X", "Y"]);
    assert_eq!(it.state(), ENDED_STATE);
}

/// After a restart only what the venue has shown since then counts. The id of the refused change
/// was learnt late, and the old one ends.
#[test]
fn t_fsm_366_after_a_restart_only_an_id_that_was_shown_since_then_counts() {
    let mut it = Sold::changing(&["X"]);
    it.says(REFUSED, 8, STREAM, &[]);
    it.says(WORKING, 8, STREAM, &["Y"]);
    it.desk.restart();
    it.desk.wait(ACK_TIMEOUT);
    let mut named = it.copy();
    it.says(WORKING, 8, ANSWER, &[]);
    assert_eq!(it.state(), OrderState::Acked);
    it.says(ENDED, 8, STREAM, &["X"]);
    assert_eq!(it.state(), OrderState::Acked);
    it.desk.wait(ACK_TIMEOUT);
    assert_eq!(it.state(), LOST);
    // The records say that Y is that of the refused change, so nothing is left.
    named.says(WORKING, 8, ANSWER, &["X"]);
    named.says(ENDED, 8, STREAM, &["X"]);
    assert_eq!(named.state(), ENDED_STATE);
}

/// The first id was never named, and a change was confirmed without one.
#[test]
fn an_end_with_an_id_that_nobody_knows_ends_nothing_after_a_change() {
    for host_ids in [&["Z"][..], &[]] {
        let mut it = Sold::changing(&[]);
        it.says(WORKING, 5, STREAM, &[]);
        assert_eq!(it.state(), OrderState::Acked);
        it.ends(host_ids);
        assert_eq!(it.state(), OrderState::Acked);
    }
    // Before the first change such an end is that of the order.
    for host_ids in [&["Z"][..], &[]] {
        let mut it = Sold::working(&[]);
        it.says(ENDED, 8, STREAM, host_ids);
        assert_eq!(it.state(), ENDED_STATE);
    }
    // A change that was withdrawn has not left.
    let mut it = Sold::working(&["X"]);
    let record = record_of(&it.desk.wants_changed(it.order_id, 5, 160));
    let reason = Reason::new(ReasonCode::NoDurableRecord, []);
    it.desk.step(What::Withdraw { record, reason });
    it.says(ENDED, 8, STREAM, &[]);
    assert_eq!(it.state(), ENDED_STATE);
}

/// A change that was confirmed without its new id waits for a later answer to name it.
#[test]
fn the_new_id_that_an_answer_names_ends_the_order_from_then_on() {
    for by_an_answer in [false, true] {
        let mut it = Sold::changed(&[]);
        if by_an_answer {
            it.desk.asks_for(it.order_id);
        }
        let source = if by_an_answer { ANSWER } else { STREAM };
        it.says(WORKING, 5, source, &["Y"]);
        it.says(ENDED, 5, STREAM, &["Y"]);
        assert_eq!(it.state() == ENDED_STATE, by_an_answer);
    }
}

/// The new id was confirmed: the end of the old one changes neither the state nor the cover, and
/// the quantity that it names raises none (ADR-0055, point 4).
#[test]
fn the_end_of_a_replaced_id_changes_neither_the_state_nor_the_cover() {
    let mut it = Sold::changed(&["Y"]);
    assert_eq!(it.counts(), (5, 5));
    it.ends(&["X"]);
    it.desk.wait(3 * ACK_TIMEOUT);
    assert_eq!(it.state(), OrderState::Acked);
    assert_eq!(it.counts(), (5, 5));
    it.says(ENDED, 5, STREAM, &["Y"]);
    assert_eq!(it.state(), ENDED_STATE);
}

/// 08 §Order, "What the venue shows": of two ids that work the smaller quantity covers, and one
/// that has ended says nothing.
#[test]
fn of_two_ids_that_work_the_smaller_quantity_covers() {
    let mut it = Sold::working(&["X"]);
    it.says(WORKING, 6, STREAM, &["X"]);
    it.says(WORKING, 8, STREAM, &["Y"]);
    assert_eq!(it.counts(), (6, 8));
    it.ends(&["X"]);
    assert_eq!(it.counts(), (8, 8));
    // Late words about it are about nothing that works.
    it.says(WORKING, 6, STREAM, &["X"]);
    assert_eq!(it.counts(), (8, 8));
}

/// The number that the engine gave stays with the order, and nothing else is asked for.
#[test]
fn where_the_order_keeps_its_id_its_end_ends_it_at_once() {
    for changed in [false, true] {
        let mut it = Sold::working(&["X"]);
        it.desk.capabilities.lookup = OrderLookup::ByNativeId;
        it.desk.change(it.order_id, 5, 160);
        if changed {
            it.says(WORKING, 5, STREAM, &["X"]);
        }
        it.says(ENDED, 5, STREAM, &["X"]);
        assert_eq!(it.state(), ENDED_STATE);
    }
}

/// Scenario 114 from the side of the trade: nothing is placed beside a sell that may have ended.
#[test]
fn scenario_114_no_second_sell_goes_before_an_answer_shows_the_end() {
    let mut trade = Guarded::covered().in_place();
    trade.desk.capabilities.lookup = OrderLookup::ByClientRef;
    let target = trade.orders[1];
    let says = |trade: &mut Guarded, status, qty, source, host_ids: &[&str]| {
        let word = shown(target, source, terms(Side::Sell, qty, 150), 0);
        trade.does(with_host_ids(OrderReport { status, ..word }, host_ids))
    };
    says(&mut trade, WORKING, 4, STREAM, &["X"]);
    trade.desk.change(target, 3, 150);
    trade.waits(ACK_TIMEOUT);
    says(&mut trade, WORKING, 4, ANSWER, &["X"]);
    let ended = says(&mut trade, ENDED, 4, STREAM, &["X"]);
    assert!(!ended.iter().any(|it| it.starts_with("sell")), "{ended:?}");
    let lost = trade.waits(ACK_TIMEOUT);
    let waits = "OBLIGATED 4 0 4: PROTECTION_STATE_UNKNOWN:order_unknown";
    assert_eq!(lost, [waits]);
    let quiet: [String; 0] = [];
    assert_eq!(trade.waits(10 * ACK_TIMEOUT), quiet);
    let mut works = trade.copy();
    let shown = says(&mut works, WORKING, 3, ANSWER, &["Y"]);
    assert!(
        !shown.iter().any(|it| it.starts_with("sell 4")),
        "{shown:?}"
    );
    let ended = says(&mut trade, ENDED, 3, ANSWER, &["Y"]);
    assert_eq!(ended, ["sell 4 at 1.50", "OBLIGATED 4 0 4"]);
}
