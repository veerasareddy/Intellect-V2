//! What holds an exit, and the evidence that lets it go on (13 §5, "Held"): a test for each row of
//! 08 §Stop ladder that M1-102 builds. `Leaving` sees after every step that an exit that is held
//! sends nothing.

use super::super::sell_bound::in_full;
use super::hold::nameless;
use super::ladder::{Leaving, MINUTE, no_record};
use super::ledger::{SECOND, key, told_of};
use super::others::{owners_end, owners_sell, sell};
use super::owner_exit::limits;
use super::protection::manual_of;
use super::shield::{day, guarded, is_at};
use super::trade::{NOTHING, holds};
use super::unknown::settled_with_the_broker;
use super::*;
use intellect_core::trading_types::{ProtectionState, StandingExits};

const RUNG: &str = "sell 10 at 0.48";
const CLEARS: &str = "cancel 2 STOP_LADDER";

fn held(step: &str, cause: ReasonCode) -> String {
    format!("HELD {step} {cause}")
}

fn live_sell(step: &str) -> String {
    held(step, ReasonCode::MarketSellRefusedLiveSell)
}

/// The re-check finds the venue away, or another submit without a reply.
fn refusals() -> [Reason; 2] {
    let text = |text: &str| EvidenceValue::Text(text.to_owned());
    let evidence = [("venue", text("IBKR")), ("state", text("not connected"))];
    [
        Reason::new(ReasonCode::VenueNotReady, evidence),
        Reason::new(ReasonCode::AccountSubmitHold, [("venue", text("IBKR"))]),
    ]
}

/// It refuses the order for good, with the only reason here that has no other cause.
fn refused() -> Reason {
    let late = EvidenceValue::Integer(1);
    Reason::new(ReasonCode::IntentExpired, [("late_ms", late)])
}

/// An exit whose order number 2 has not left, at each of its steps, with that order in short.
fn before_the_order_leaves() -> Vec<(Leaving, &'static str, String)> {
    let mut all = Vec::new();
    let mut rung = Leaving::holding(10, 10);
    rung.bids(50);
    assert_eq!(rung.stops(), [RUNG, "RUNG0"]);
    all.push((rung, "RUNG0", RUNG.to_owned()));
    let mut market = Leaving::holding(10, 10);
    let order = "sell 10 at the market";
    assert_eq!(market.stops(), [order, "MKT"]);
    all.push((market, "MKT", order.to_owned()));
    // The later rungs, each with an order of its own: a refused change is not what is tested here.
    for number in 1..=3 {
        let mut trade = Leaving::at_the_first_rung();
        trade.desk.capabilities.replace_mode = ReplaceMode::CancelThenPlace;
        for step in 1..=number {
            trade.bids(50 - step);
            trade.waits(RUNG_INTERVAL);
            trade.leaves();
            let last = trade.orders.len();
            trade.is_cancelled(last, 0);
            if step < number {
                trade.arrives(last + 1);
            }
        }
        let step = ["", "RUNG1", "RUNG2", "RUNG3"][usize::try_from(number).unwrap()];
        all.push((trade, step, format!("sell 10 at 0.{}", 48 - number)));
    }
    all
}

/// An exit whose cancel of the target has left.
fn clearing() -> Leaving {
    let mut trade = Leaving::covered(10, 10);
    trade.bids(50);
    assert_eq!(trade.stops(), [CLEARS, "CLEARING RUNG0"]);
    trade.leaves();
    trade
}

/// The same, and nobody has answered it.
fn beside_an_unknown_target() -> Leaving {
    let mut trade = clearing();
    assert_eq!(trade.waits(ACK_TIMEOUT), [live_sell("RUNG0")]);
    // A bid of now, so that the rung after the clearing has one (REQ-MD-015).
    assert_eq!(trade.bids(50), NOTHING);
    trade
}

/// What the exit says of the cause that holds it.
fn evidence(trade: &Leaving, name: &str) -> String {
    let Some(NotClosed::Held(cause)) = trade.exit().not_closed() else {
        panic!("{:?}", trade.exit());
    };
    match &cause.evidence[name] {
        EvidenceValue::Text(text) => text.clone(),
        EvidenceValue::Integer(number) => number.to_string(),
        other => panic!("{other:?}"),
    }
}

fn closed() -> Closed {
    Closed {
        ended: None,
        next_open: None,
    }
}

#[test]
fn t_fsm_278_an_order_without_a_durable_record_waits_until_one_can_be_written() {
    for (mut trade, step, order) in before_the_order_leaves() {
        let number = trade.orders.len();
        trade.desk.can_record = false;
        let held = held(step, ReasonCode::NoDurableRecord);
        let not_sent = format!("not sent {number} NO_DURABLE_RECORD");
        assert_eq!(trade.withdraws(no_record()), [not_sent, held.clone()]);
        let cause = NotClosed::Held(no_record());
        assert_eq!(trade.exit().not_closed(), Some(cause));
        trade.bids(50);
        assert_eq!(trade.waits(100 * MS), NOTHING);

        // A writer answers, and the step that was held begins anew.
        trade.desk.can_record = true;
        assert_eq!(trade.waits(100 * MS), [order, step.to_owned()]);
    }
}

/// The same before anything was decided, and while a sell has to be ended first.
#[test]
fn t_fsm_278_nothing_is_decided_that_cannot_be_recorded() {
    let mut trade = Leaving::holding(10, 10);
    trade.bids(50);
    trade.desk.can_record = false;
    let cause = ReasonCode::NoDurableRecord;
    assert_eq!(trade.stops(), [held("RUNG0", cause)]);
    trade.desk.can_record = true;
    assert_eq!(trade.waits(100 * MS), [RUNG, "RUNG0"]);

    let mut trade = Leaving::covered(10, 10);
    trade.bids(50);
    trade.desk.can_record = false;
    assert_eq!(trade.stops(), [held("RUNG0", cause)]);
    trade.desk.can_record = true;
    assert_eq!(trade.waits(100 * MS), [CLEARS, "CLEARING RUNG0"]);
}

/// 13 §5: while no record can be written, a rung is not lowered. Its order works on, and it is
/// ended when a writer answers.
#[test]
fn t_fsm_278_a_rung_that_cannot_be_lowered_waits_for_a_record() {
    let mut trade = Leaving::at_the_first_rung();
    trade.desk.can_record = false;
    trade.bids(49);
    let held = held("RUNG1", ReasonCode::NoDurableRecord);
    assert_eq!(trade.waits(RUNG_INTERVAL), [held]);
    trade.desk.can_record = true;
    assert_eq!(trade.waits(100 * MS), [CLEARS, "CLEARING RUNG1"]);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at 0.47", "RUNG1"]);
}

/// The same with the cancel that the protection had asked for before the stop came: otherwise the
/// target would end, and nothing would rest while the exit is held.
#[test]
fn t_fsm_278_a_replacement_that_waits_is_taken_back_with_the_hold() {
    let mut trade = Leaving::covered(5, 15);
    trade.desk.capabilities.replace_mode = ReplaceMode::CancelThenPlace;
    assert_eq!(trade.fills(1, "B", 5), ["cancel 2 REPLACEMENT"]);
    trade.bids(50);
    trade.desk.can_record = false;
    let held_there = held("RUNG0", ReasonCode::NoDurableRecord);
    assert_eq!(trade.stops(), [held_there]);
    assert_eq!(trade.order(2).wanted_dead_by(), None);
    let cancel = trade.held.remove(0);
    let step = trade.desk.step(What::Release(cancel));
    assert_eq!(step.commands, []);
    assert_eq!(trade.order(2).state(), OrderState::Acked);
    trade.desk.can_record = true;
    assert_eq!(trade.waits(100 * MS), [CLEARS, "CLEARING RUNG0"]);
}

/// The same with a target that has nothing left to fill. Its cancel got no answer, the owner
/// recorded it as resolved, and then all of it turned out to be sold. An old message shows it
/// working once more (T-FSM-255), and the exit still sends nothing. Run 18452 of the deep search
/// came here.
#[test]
fn t_fsm_280_the_cancel_of_a_sell_with_nothing_left_does_not_leave_while_the_exit_is_held() {
    let mut trade = Leaving::covered(5, 15);
    trade.desk.capabilities.replace_mode = ReplaceMode::CancelThenPlace;
    assert_eq!(trade.fills(1, "B", 5), ["cancel 2 REPLACEMENT"]);
    trade.leaves();
    trade.waits(ACK_TIMEOUT);
    let resolved = settled_with_the_broker(trade.orders[1], "T-1");
    trade.does(What::ResolvedOffPlatform(resolved));
    trade.fills(2, "S", 5);
    trade.leaves();
    assert_eq!(trade.waits(ACK_TIMEOUT), NOTHING);
    // The sell for the rest got no answer either.
    assert!(matches!(trade.order(3).state(), OrderState::Unknown(_)));
    assert_eq!(trade.stops(), [live_sell("RUNG0")]);
    assert_eq!(trade.is_there(2, 1), NOTHING);
    assert_eq!(trade.order(2).state(), OrderState::Partial);
    assert_eq!(trade.order(2).wanted_dead_by(), None);
}

/// A cancel that has not left is taken back when the exit is held, and it is asked for again.
#[test]
fn t_fsm_278_a_cancel_that_waits_is_taken_back_with_the_hold() {
    let mut trade = Leaving::covered(10, 10);
    trade.bids(50);
    trade.stops();
    trade.desk.can_record = false;
    let held_there = held("RUNG0", ReasonCode::NoDurableRecord);
    assert_eq!(trade.withdraws(no_record()), [held_there]);
    assert_eq!(trade.order(2).wanted_dead_by(), None);
    assert_eq!(trade.waits(MINUTE), NOTHING);
    trade.bids(50);
    trade.desk.can_record = true;
    assert_eq!(trade.waits(100 * MS), [CLEARS, "CLEARING RUNG0"]);
}

/// A sell that nobody knows holds the exit. Which step is next depends on whose it is.
#[test]
fn t_fsm_280_a_sell_that_nobody_knows_holds_the_exit() {
    // The target, whose cancel has no answer.
    let trade = beside_an_unknown_target();
    assert_eq!(evidence(&trade, "state"), "UNKNOWN");
    assert_eq!(evidence(&trade, "order_id"), in_full(trade.orders[1]));

    // A rung that was sent.
    let mut trade = Leaving::holding(10, 10);
    trade.bids(50);
    trade.stops();
    trade.leaves();
    assert_eq!(trade.waits(ACK_TIMEOUT), [live_sell("MKT")]);

    // The change of a rung.
    let mut trade = Leaving::at_the_first_rung();
    trade.bids(49);
    trade.waits(RUNG_INTERVAL);
    trade.leaves();
    let mut all = Vec::new();
    for _ in 0..10 {
        trade.bids(49);
        all.extend(trade.waits(SECOND));
    }
    // Its answer has more time than the rungs, so the exit is already waiting for it.
    let last = live_sell("MKT");
    assert_eq!(all, ["RUNG2", "RUNG3", "CLEARING MKT", &last]);

    // The market order.
    let mut trade = Leaving::unsure_of_the_market_order();
    assert_eq!(trade.waits(100 * MS), NOTHING);

    // The order of the exit, and the target before it has come back after its end.
    let mut trade = clearing();
    trade.is_cancelled(2, 0);
    trade.leaves();
    assert_eq!(trade.waits(ACK_TIMEOUT), [live_sell("MKT")]);
    trade.works(2, 0);
    assert_eq!(trade.stood(), live_sell("MKT"));
    assert_eq!(evidence(&trade, "order_id"), in_full(trade.orders[2]));
}

/// 13 §1: a sell of the owner at the broker takes the room, and the engine never cancels it.
#[test]
fn t_fsm_280_an_exit_waits_for_the_room_that_a_sell_of_the_owner_takes() {
    let mut trade = Leaving::holding(10, 10);
    trade.bids(50);
    trade.does(owners_sell("501", 10));
    assert_eq!(
        trade.stops(),
        [held("RUNG0", ReasonCode::SellWouldExceedLong)]
    );
    let figures = ["asked_qty", "room_qty"].map(|name| evidence(&trade, name));
    assert_eq!(figures, ["10", "0"]);
    assert_eq!(trade.waits(SECOND), NOTHING);
    // A part of it is enough.
    trade.does(owners_end("501", ReportedStatus::Cancelled, 0));
    trade.does(owners_sell("502", 6));
    assert_eq!(trade.exit().state().to_string(), "RUNG0");
    assert_eq!(trade.order(2).created().terms.qty.get(), 10);
}

/// REQ-PRT-018: the sells of the contract were too many, and the one of another trade that is ended
/// for that is not dead yet.
#[test]
fn t_fsm_280_an_exit_waits_while_the_contract_is_set_apart() {
    let mut trade = Leaving::holding(4, 4);
    trade.enters(4, Some(250_000));
    trade.fills(2, "B", 4);
    trade.leaves();
    trade.works(3, 0);
    let ended = trade.does(owners_sell("501", 5));
    assert_eq!(ended, ["cancel 3 EXCESS_RULE"]);
    trade.leaves();
    trade.does(owners_end("501", ReportedStatus::Cancelled, 0));
    trade.bids(50);
    assert_eq!(trade.stops(), [held("RUNG0", ReasonCode::SellOverlap)]);
    assert_eq!(trade.waits(SECOND), NOTHING);
    // The exit stands meanwhile, and the contract comes free all the same.
    let its = trade.trade();
    let mut newest = trade.desk.journal.iter().rev();
    let state = newest.find_map(|it| match &it.event {
        Event::ProtectionChanged(it) if it.allocation.trade_id == its => Some(&it.state),
        _ => None,
    });
    assert_eq!(state, Some(&ProtectionState::ExitMode));
    trade.is_cancelled(3, 0);
    assert_eq!(trade.stood(), "RUNG0");
}

/// An order with the engine's own mark that cannot be imported stands in the way whatever becomes
/// of the sells (ADR-0011). So none of them is ended for an exit that cannot go. The engine sends no
/// order without a price that it knows, so nobody can say what this one is.
#[test]
fn t_fsm_280_nothing_is_ended_beside_an_order_that_has_no_record() {
    let is_there = |side, status| {
        let mut report = sell("501", 3);
        report.ids.client_ref = Some("I20000000099".parse().unwrap());
        let terms = report.terms.as_mut().unwrap();
        (terms.side, terms.price) = (side, None);
        told_of(OrderReport { status, ..report })
    };
    for (side, status) in [
        (Side::Buy, ReportedStatus::Working),
        (Side::Sell, ReportedStatus::Cancelled),
    ] {
        let mut target = Leaving::covered(10, 10);
        target.bids(50);
        assert_eq!(target.does(is_there(side, status.clone())), NOTHING);
        assert_eq!(target.stops(), [held("RUNG0", ReasonCode::SellOverlap)]);

        // At a venue where the next rung is a new order.
        let mut rung = Leaving::at_the_first_rung();
        rung.desk.capabilities.replace_mode = ReplaceMode::CancelThenPlace;
        assert_eq!(rung.does(is_there(side, status)), NOTHING);
        rung.bids(49);
        let next = held("RUNG1", ReasonCode::SellOverlap);
        assert_eq!(rung.waits(RUNG_INTERVAL), [next]);

        for mut trade in [target, rung] {
            assert_eq!(trade.waits(MINUTE), NOTHING);
            assert_eq!(trade.order(2).state(), OrderState::Acked);
            assert_eq!(trade.order(2).wanted_dead_by(), None);
        }
    }
}

#[test]
fn t_fsm_280_a_lost_connection_holds_every_step_that_has_something_to_send() {
    let not_ready = |step| held(step, ReasonCode::VenueNotReady);
    // Before anything was decided.
    let mut trade = Leaving::holding(10, 10);
    trade.connection(ConnectionChange::Lost);
    assert_eq!(trade.stops(), [not_ready("RUNG0")]);

    // While it clears.
    let mut trade = Leaving::covered(10, 10);
    trade.stops();
    let lost = trade.connection(ConnectionChange::Lost);
    assert_eq!(lost, [not_ready("RUNG0")]);

    // At a rung that was sent, and at one that never left.
    let mut trade = Leaving::at_the_first_rung();
    let lost = trade.connection(ConnectionChange::Lost);
    assert_eq!(lost, [not_ready("MKT")]);
    let mut trade = Leaving::holding(10, 10);
    trade.bids(50);
    trade.stops();
    let lost = trade.connection(ConnectionChange::Lost);
    assert_eq!(
        lost,
        ["not sent 2 CANCELLED_BEFORE_SEND", &not_ready("RUNG0")]
    );

    // The market order needs nothing more from the engine.
    let mut trade = Leaving::at_the_market();
    assert_eq!(trade.connection(ConnectionChange::Lost), NOTHING);
    assert_eq!(trade.exit().state().to_string(), "MKT");

    // It is connected, but it cannot name a new order yet.
    let mut trade = Leaving::holding(10, 10);
    trade.desk.connected = false;
    assert_eq!(trade.stops(), [not_ready("RUNG0")]);
    trade.desk.connected = true;
    assert_eq!(trade.waits(100 * MS), ["sell 10 at the market", "MKT"]);
}

/// The re-check before dispatch finds the same causes. The order never left, so its step is next.
#[test]
fn t_fsm_280_a_refusal_for_the_venue_or_the_hold_keeps_the_step() {
    for reason in refusals() {
        for (mut trade, step, order) in before_the_order_leaves() {
            let code = reason.code;
            let number = trade.orders.len();
            let not_sent = format!("not sent {number} {code}");
            assert_eq!(
                trade.withdraws(reason.clone()),
                [not_sent, held(step, code)]
            );
            trade.bids(50);
            // Nothing else holds it by now (T-FSM-281).
            assert_eq!(trade.stood(), step);
            assert_eq!(trade.orders.len(), number + 1);
            let last = trade.order(number + 1).created().terms;
            assert_eq!(order.contains("market"), last.price == OrderPrice::Market);
        }
    }
}

/// 05 §1a: at a venue that names an order only in its answer, no order follows one whose answer was
/// lost before the lists of the venue were compared.
#[test]
fn t_fsm_280_the_submit_hold_of_the_account_holds_the_exit() {
    let clears = ["cancel 2 STOP_LADDER", "CLEARING RUNG0"];
    for (mut trade, next) in [
        (Leaving::holding(10, 10), [RUNG, "RUNG0"]),
        // The target rests on: nothing is ended for an order that cannot go.
        (Leaving::covered(10, 10), clears),
    ] {
        let desk = nameless();
        trade.desk.capabilities = desk.capabilities.clone();
        trade.desk.identity = desk.identity;
        trade.does(entry(manual_of(5, None)));
        trade.leaves();
        trade.waits(ACK_TIMEOUT);
        trade.bids(50);
        let hold = held("RUNG0", ReasonCode::AccountSubmitHold);
        assert_eq!(trade.stops(), [hold]);
        assert_eq!(trade.waits(SECOND), NOTHING);
        // The comparison ends the hold for an exit (T-FSM-281).
        let orders = 1..=trade.orders.len();
        let orders = orders.map(|number| {
            let order = trade.order(number).created();
            let ids = ReportedIds {
                host_ids: vec![native(&format!("H{number}"))],
                ..ReportedIds::default()
            };
            OrderReport {
                ids,
                ..shown(order.order_id, ReportSource::Stream, order.terms, 0)
            }
        });
        let orders = orders.collect();
        trade.desk.asks_for_all();
        assert_eq!(trade.does(listed(orders)), next);
    }
}

#[test]
fn t_fsm_281_an_exit_goes_on_when_the_sell_has_ended_or_works() {
    // It has ended.
    let mut trade = beside_an_unknown_target();
    assert_eq!(trade.is_cancelled(2, 0), [RUNG, "RUNG0"]);
    // Some of it had filled. The exit goes on when the ledger has that and the venue has said once
    // more that no more of it did.
    let mut trade = beside_an_unknown_target();
    assert_eq!(trade.is_cancelled(2, 1), NOTHING);
    trade.bids(50);
    assert_eq!(trade.fills(2, "S", 1), NOTHING);
    let answer = answered(trade.orders[1], ReportedStatus::Cancelled, 1);
    assert_eq!(trade.does(answer), ["sell 9 at 0.48", "RUNG0"]);
    // It works, so it is cancelled again.
    let mut trade = beside_an_unknown_target();
    trade.bids(50);
    assert_eq!(trade.is_there(2, 0), [CLEARS, "CLEARING RUNG0"]);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), [RUNG, "RUNG0"]);
    // It has sold everything.
    let mut trade = beside_an_unknown_target();
    assert_eq!(trade.fills(2, "S", 10), ["DONE"]);
}

/// The step that the hold kept is the one that comes next.
#[test]
fn t_fsm_281_an_exit_goes_on_at_the_step_it_held() {
    let mut trade = Leaving::holding(10, 10);
    trade.bids(50);
    trade.stops();
    trade.leaves();
    trade.waits(ACK_TIMEOUT);
    let mut ended = trade.copy();
    let next = ["sell 10 at the market", "MKT"];
    assert_eq!(ended.is_cancelled(2, 0), next);
    assert_eq!(trade.is_there(2, 0), [CLEARS, "CLEARING MKT"]);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), next);

    let mut trade = Leaving::unsure_of_the_market_order();
    let mut ended = trade.copy();
    assert_eq!(ended.is_cancelled(2, 0), ["ROUND_PAUSE"]);
    assert_eq!(trade.is_there(2, 0), [CLEARS, "CLEARING ROUND_PAUSE"]);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["ROUND_PAUSE"]);
}

/// No rung comes before the first one, so after a hold its limit comes from the bid of then, also
/// when an order for it was asked for before the hold.
#[test]
fn t_fsm_281_the_first_rung_goes_by_the_bid_after_the_hold() {
    let waits = held("RUNG0", ReasonCode::VenueNotReady);
    let not_sent = "not sent 2 CANCELLED_BEFORE_SEND";
    let mut trade = Leaving::holding(10, 10);
    trade.bids(10);
    assert_eq!(trade.stops(), ["sell 10 at 0.08", "RUNG0"]);
    let lost = trade.connection(ConnectionChange::Lost);
    assert_eq!(lost, [not_sent, &waits]);
    trade.held.clear();
    let mut at_once = trade.copy();
    trade.waits(60 * MINUTE);
    trade.bids(300);
    let back = trade.connection(ConnectionChange::SignedIn);
    assert_eq!(back, ["sell 10 at 2.98", "RUNG0"]);

    // After a moment the bid is the same, and so is the limit.
    let back = at_once.connection(ConnectionChange::SignedIn);
    assert_eq!(back, ["sell 10 at 0.08", "RUNG0"]);
    // From there on it counts again.
    at_once.desk.capabilities.replace_mode = ReplaceMode::CancelThenPlace;
    at_once.arrives(3);
    at_once.bids(9);
    at_once.waits(RUNG_INTERVAL);
    at_once.leaves();
    at_once.bids(300);
    assert_eq!(at_once.is_cancelled(3, 0), ["sell 10 at 0.08", "RUNG1"]);
}

/// The first rung has left, and what became of it is not known for a time. Nothing new goes beside
/// it, whatever the bid is. Only when it has ended does the rung go out again, by the bid of then.
#[test]
fn t_fsm_281_nothing_goes_beside_a_first_rung_that_has_not_ended() {
    let mut trade = Leaving::holding(10, 10);
    trade.bids(10);
    trade.stops();
    trade.arrives(2);
    trade.does(owners_sell("501", 4));
    trade.leaves();
    assert_eq!(trade.waits(ACK_TIMEOUT), [live_sell("RUNG0")]);
    trade.bids(300);
    let again = "cancel 2 EXCESS_RULE";
    assert_eq!(trade.is_there(2, 0), [again, "CLEARING RUNG0"]);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 6 at 2.98", "RUNG0"]);
}

/// A later rung has one before it, and a hold takes nothing from that (T-FSM-068).
#[test]
fn t_fsm_281_a_later_rung_stays_below_the_one_before_the_hold() {
    let mut trade = Leaving::at_the_first_rung();
    trade.desk.capabilities.replace_mode = ReplaceMode::CancelThenPlace;
    trade.bids(49);
    trade.waits(RUNG_INTERVAL);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at 0.47", "RUNG1"]);
    trade.desk.can_record = false;
    trade.withdraws(no_record());
    assert_eq!(trade.stood(), held("RUNG1", ReasonCode::NoDurableRecord));
    trade.waits(60 * MINUTE);
    trade.bids(300);
    trade.desk.can_record = true;
    assert_eq!(trade.waits(100 * MS), ["sell 10 at 0.47", "RUNG1"]);
}

#[test]
fn t_fsm_281_an_exit_goes_on_when_the_venue_is_there_again() {
    let mut trade = Leaving::at_the_first_rung();
    trade.connection(ConnectionChange::Lost);
    assert_eq!(trade.waits(MINUTE), NOTHING);
    // What still works is ended, and the market order follows.
    let back = trade.connection(ConnectionChange::SignedIn);
    assert_eq!(back, [CLEARS, "CLEARING MKT"]);
    trade.leaves();
    let next = ["sell 10 at the market", "MKT"];
    assert_eq!(trade.is_cancelled(2, 0), next);
}

/// Of two causes the end of one is not enough.
#[test]
fn t_fsm_281_an_exit_goes_on_only_when_no_cause_is_left() {
    let not_ready = held("RUNG0", ReasonCode::VenueNotReady);
    let mut trade = beside_an_unknown_target();
    // Another cause, and the exit names the one that it has found first.
    assert_eq!(trade.connection(ConnectionChange::Lost), NOTHING);
    let mut back = trade.copy();
    assert_eq!(trade.is_cancelled(2, 0), [not_ready]);
    trade.bids(50);
    let next = [RUNG, "RUNG0"];
    assert_eq!(trade.connection(ConnectionChange::SignedIn), next);

    assert_eq!(back.connection(ConnectionChange::SignedIn), NOTHING);
    back.bids(50);
    assert_eq!(back.is_cancelled(2, 0), next);

    // The same with a record that cannot be written.
    let mut trade = beside_an_unknown_target();
    trade.desk.can_record = false;
    let no_record = held("RUNG0", ReasonCode::NoDurableRecord);
    assert_eq!(trade.is_cancelled(2, 0), [no_record]);
    trade.desk.can_record = true;
    trade.bids(50);
    assert_eq!(trade.stood(), "RUNG0");
}

/// The venue said that a target of another trade had ended, and it filled all the same. So that
/// trade has sold 4 more than it held, and the contract is flat at the broker and in the ledger.
/// There is nothing to sell for this trade, whatever number it still counts as its own, and the
/// owner is asked which trade was sold (13 §1). Run 1016951 of the deep search came here.
#[test]
fn t_fsm_280_nothing_is_sold_when_another_trade_has_sold_it_all() {
    let mut trade = Leaving::holding(4, 4);
    trade.enters(5, Some(250_000));
    trade.fills(2, "B", 5);
    trade.arrives(3);
    trade.stops_the_other();
    trade.leaves();
    trade.is_cancelled(3, 0);
    trade.arrives(4);
    trade.fills(4, "S", 5);
    trade.fills(3, "L", 4);
    trade.leaves();
    trade.is_cancelled(3, 4);
    trade.does(holds(0));
    trade.bids(50);
    let waits = held("RUNG0", ReasonCode::SellWouldExceedLong);
    assert_eq!(trade.stops(), std::slice::from_ref(&waits));
    assert_eq!(evidence(&trade, "room_qty"), "0");
    trade.bids(50);
    assert_eq!(trade.waits(MINUTE), NOTHING);
    assert_eq!(trade.stood(), waits);
    let ledger = &trade.desk.account.trades.ledger;
    let share = ledger.get(trade.trade()).unwrap();
    assert_eq!(share.held(), 4);
    assert_eq!(ledger.held(&share.id.exposure).unwrap(), 0);
    // The owner says that this trade was sold: there is nothing left to do for its exit.
    let says = What::AssignSale {
        exec_key: key("L", 1),
        trade_id: trade.trade(),
    };
    assert_eq!(trade.does(says), ["DONE"]);
}

/// The word of the owner releases nothing, and a sell that is found working under its watch is
/// ended like any other (T-FSM-255).
#[test]
fn t_fsm_282_an_exit_waits_for_the_end_of_the_watch() {
    let mut trade = beside_an_unknown_target();
    let resolved = settled_with_the_broker(trade.orders[1], "T-1");
    assert_eq!(trade.does(What::ResolvedOffPlatform(resolved)), NOTHING);
    assert_eq!(evidence(&trade, "state"), "LATE_FILL_WATCH");
    trade.bids(50);
    assert_eq!(trade.waits(SECOND), NOTHING);

    let mut works = trade.copy();
    assert_eq!(works.works(2, 0), [CLEARS, "CLEARING RUNG0"]);
    works.leaves();
    // Its watch stands beside its end.
    assert_eq!(works.is_cancelled(2, 0), [live_sell("RUNG0")]);

    // Also when some of it has filled.
    let mut partial = trade.copy();
    partial.fills(2, "S", 3);
    assert_eq!(partial.works(2, 3), [CLEARS, "CLEARING RUNG0"]);

    for mut trade in [trade, works] {
        trade.waits(ACK_TIMEOUT);
        trade.bids(50);
        let answer = named_answer(trade.orders[1], ReportedStatus::Cancelled, 0);
        assert_eq!(trade.does(answer), [RUNG, "RUNG0"]);
    }

    // And when the owner is just changing it.
    let mut trade = Leaving::new();
    trade.enters(10, Some(250_000));
    trade.fills(1, "A", 10);
    trade.leaves();
    trade.waits(ACK_TIMEOUT);
    let resolved = settled_with_the_broker(trade.orders[1], "T-1");
    trade.does(What::ResolvedOffPlatform(resolved));
    trade.works(2, 0);
    trade.does(What::Change {
        order_id: trade.orders[1],
        qty: NonZeroU32::new(10).unwrap(),
        price: OrderPrice::Limit(px(160)),
    });
    trade.leaves();
    assert_eq!(trade.order(2).state(), OrderState::ReplacePending);
    assert_eq!(trade.stops(), ["CLEARING RUNG0"]);
}

/// From every state, with contracts left.
#[test]
fn t_fsm_297_nothing_more_is_sent_when_the_session_closes() {
    let mut paused = Leaving::at_the_market();
    paused.is_cancelled(2, 0);
    let mut ended = Leaving::at_the_market();
    ended.is_rejected(2, RejectClass::Permanent);
    let mut waits = Leaving::covered(10, 10);
    waits.stops();
    // Its cancel is due again after a second.
    let mut refused = clearing();
    refused.is_said(2, ReportedStatus::CancelRefused, 0);
    refused.is_there(2, 0);
    let all = [
        waits,
        refused,
        clearing(),
        Leaving::at_the_first_rung(),
        Leaving::at_rung(3),
        Leaving::at_the_market(),
        beside_an_unknown_target(),
        paused,
        ended,
    ];
    for mut trade in all {
        let mut last_day = trade.copy();
        trade.desk.closed = Some(closed());
        assert_eq!(trade.waits(100 * MS), ["DONE"]);
        // The last trade of the contract ends its session too, whatever the calendar says.
        let left = CLOSE - last_day.desk.now;
        last_day.waits(left);
        assert_eq!(last_day.stood(), "DONE");
        for mut trade in [trade, last_day] {
            assert_eq!(trade.exit().not_closed(), Some(NotClosed::SessionClosed));
            assert_eq!(trade.protection().exits, StandingExits::default());
            // What has not left does not leave any more.
            let orders = trade.orders.len();
            trade.held.clear();
            assert_eq!(trade.waits(MINUTE), NOTHING);
            assert_eq!((trade.orders.len(), trade.held.len()), (orders, 0));
        }
    }

    // Everything is sold, and nobody knows what became of the target that had come back.
    let mut trade = clearing();
    trade.is_cancelled(2, 0);
    trade.arrives(3);
    trade.works(2, 0);
    trade.leaves();
    trade.waits(ACK_TIMEOUT);
    trade.fills(3, "S", 10);
    assert_eq!(trade.stood(), live_sell("RUNG0"));
    trade.desk.closed = Some(closed());
    assert_eq!(trade.waits(SECOND), ["DONE"]);
    assert_eq!(trade.exit().not_closed(), None);

    // More is sold than was held, so nothing is left to close.
    let mut trade = Leaving::short();
    trade.desk.closed = Some(closed());
    assert_eq!(trade.waits(SECOND), ["DONE"]);
    assert_eq!(trade.exit().not_closed(), None);

    // What was left is sold after the close, and nobody has to know of it any more.
    let mut trade = Leaving::at_the_market();
    trade.desk.closed = Some(closed());
    trade.waits(SECOND);
    trade.fills(2, "S", 10);
    assert!(trade.desk.account.exit(trade.trade()).is_none());

    // An exit that had closed its position has nothing to say of what was bought after it.
    let mut trade = Leaving::holding(4, 10);
    trade.stops();
    trade.arrives(2);
    assert_eq!(trade.fills(2, "S", 4), ["DONE"]);
    trade.fills(1, "B", 2);
    trade.desk.closed = Some(closed());
    trade.waits(SECOND);
    assert_eq!(trade.exit().not_closed(), None);
}

/// An order that has not left ends with the session.
#[test]
fn t_fsm_297_an_order_that_waits_never_leaves_after_the_close() {
    let mut trade = Leaving::holding(10, 10);
    trade.bids(50);
    trade.stops();
    trade.desk.closed = Some(closed());
    let end = ["not sent 2 CANCELLED_BEFORE_SEND", "DONE"];
    assert_eq!(trade.waits(100 * MS), end);
    let step = trade.desk.step(What::Release(trade.held[0]));
    assert_eq!(step.commands, []);
}

/// In the next session the stops are judged anew, and one that is breached is decided again.
#[test]
fn t_fsm_297_the_next_session_begins_with_no_exit() {
    let mut trade = Leaving::at_the_market();
    trade.desk.closed = Some(closed());
    trade.is_said(2, ReportedStatus::Expired, 0);
    assert_eq!(trade.stops(), NOTHING);
    trade.desk.closed = None;
    assert_eq!(trade.waits(SECOND), NOTHING);
    trade.bids(50);
    assert_eq!(trade.stops(), [RUNG, "RUNG0"]);
}

#[test]
fn t_fsm_298_nothing_of_an_exit_is_restored() {
    for mut trade in [
        clearing(),
        Leaving::at_the_first_rung(),
        Leaving::at_rung(2),
        Leaving::at_the_market(),
        beside_an_unknown_target(),
    ] {
        trade.restarts();
        assert!(trade.desk.account.exit(trade.trade()).is_none());
        // Whether its sell is there nobody knows until the venue has said so.
        assert_eq!(trade.stops(), [live_sell("RUNG0")]);
        trade.bids(50);
        trade.is_there(2, 0);
        assert_eq!(trade.stood(), "CLEARING RUNG0");
        trade.leaves();
        // The limit of an earlier exit says nothing about this one.
        assert_eq!(trade.is_cancelled(2, 0), [RUNG, "RUNG0"]);
    }
}

#[test]
fn t_fsm_303_a_refused_cancel_is_decided_again_every_second() {
    // The venue refuses it, and shows that the target works.
    let refuses = |trade: &mut Leaving| {
        trade.is_said(2, ReportedStatus::CancelRefused, 0);
        trade.is_there(2, 0);
        assert_eq!(trade.stood(), "CLEARING RUNG0");
    };
    let mut trade = clearing();
    trade.is_said(2, ReportedStatus::CancelRefused, 0);
    // Only the answer to the question says whether it works.
    assert_eq!(trade.exit().not_closed(), None);
    trade.is_there(2, 0);
    assert_eq!(trade.stood(), "CLEARING RUNG0");
    for _ in 0..3 {
        let refused = NotClosed::NotCancelled(trade.orders[1]);
        assert_eq!(trade.exit().not_closed(), Some(refused.clone()));
        trade.bids(50);
        assert_eq!(trade.waits(RUNG_INTERVAL - 100 * MS), NOTHING);
        assert_eq!(trade.waits(100 * MS), [CLEARS]);
        // It works on, so the owner still has to know of it.
        assert_eq!(trade.exit().not_closed(), Some(refused));
        trade.leaves();
        refuses(&mut trade);
    }
    trade.waits(RUNG_INTERVAL);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), [RUNG, "RUNG0"]);
    assert_eq!(trade.exit().not_closed(), None);
}

const TOO_MUCH: &str = "not sent 3 SELL_WOULD_EXCEED_LONG";

/// The broker sends its position without being asked.
fn sent(qty: i64) -> What {
    trade::positions(ReportSource::Stream, &[(CONTRACT, qty)])
}

/// Order number 3 of the exit waits for its record. It sells the 11 that the ledger has, and an
/// answer of the broker about its positions can bound it.
fn of_eleven() -> Leaving {
    let mut trade = Leaving::holding(4, 20);
    trade.bids(50);
    trade.stops();
    trade.arrives(2);
    trade.fills(2, "S", 4);
    // All is sold, and the broker still shows 3. So it is asked again after the next fill.
    trade.does(holds(3));
    trade.fills(1, "B", 11);
    assert_eq!(trade.stops(), ["sell 11 at 0.48", "RUNG0"]);
    trade
}

/// The broker shows fewer contracts than the ledger has, just before the order leaves. The ones
/// that have room go at once. Run 2735 of the deep search came here.
#[test]
fn t_fsm_370_an_order_that_became_too_large_goes_once_more_for_the_room() {
    let mut trade = of_eleven();
    assert_eq!(trade.does(holds(10)), NOTHING);
    assert_eq!(trade.leaves(), [TOO_MUCH, RUNG]);
    assert_eq!(trade.stood(), "RUNG0");
    // One order that leaves starts the count anew.
    trade.arrives(4);
    trade.desk.capabilities.replace_mode = ReplaceMode::CancelThenPlace;
    trade.bids(49);
    trade.waits(RUNG_INTERVAL);
    trade.leaves();
    trade.fills(4, "T", 1);
    // The position of 10 goes on limiting, less the sale (13 §1).
    assert_eq!(trade.is_cancelled(4, 1), ["sell 9 at 0.47", "RUNG1"]);
    trade.does(holds(8));
    // The bid rises, and the next one is still not above the one that was refused (T-FSM-068).
    trade.bids(60);
    let again = ["not sent 5 SELL_WOULD_EXCEED_LONG", "sell 8 at 0.47"];
    assert_eq!(trade.leaves(), again);

    // Room for one is room.
    let mut trade = of_eleven();
    trade.does(holds(1));
    assert_eq!(trade.leaves(), [TOO_MUCH, "sell 1 at 0.48"]);
}

/// A cancel by somebody else says nothing about a bound, so it uses up no try. The owner's own cancel
/// is a takeover and ends the exit (T-FSM-296).
#[test]
fn t_fsm_370_a_cancel_of_another_cause_does_not_count() {
    let mut trade = of_eleven();
    for order in [3, 4, 5] {
        let is_cancelled = What::Cancel {
            order_id: trade.orders[order - 1],
            cause: CancelCause::KillSwitch,
        };
        let goes_on = [
            &format!("not sent {order} CANCELLED_BEFORE_SEND"),
            "sell 11 at 0.48",
        ];
        assert_eq!(trade.does(is_cancelled), goes_on);
    }
}

/// While a sell of somebody else takes all the room, the exit waits for it and then goes on.
#[test]
fn t_fsm_308_a_contract_set_apart_can_take_all_the_room_for_a_time() {
    let mut trade = Leaving::holding(4, 4);
    trade.enters(4, Some(250_000));
    trade.fills(2, "B", 4);
    trade.leaves();
    trade.works(3, 0);
    trade.bids(50);
    assert_eq!(trade.stops(), ["sell 4 at 0.48", "RUNG0"]);
    let ended = trade.does(owners_sell("501", 4));
    let withdrawn = "not sent 4 CANCELLED_BEFORE_SEND";
    assert_eq!(ended, [withdrawn, "cancel 3 EXCESS_RULE"]);
    trade.waits(100 * MS);
    let waits = held("RUNG0", ReasonCode::SellWouldExceedLong);
    assert_eq!(trade.stood(), waits);
    trade.leaves();
    trade.is_cancelled(3, 0);
    assert_eq!(trade.stood(), waits);
    let goes_on = trade.does(owners_end("501", ReportedStatus::Cancelled, 0));
    // The other trade has its target again.
    assert_eq!(goes_on, ["sell 4 at 0.48", "sell 4 at 1.50", "RUNG0"]);
}

/// Without any room the one try waits for some and then goes at once. It is still the one: the next
/// refusal waits for the pause of M1-90, also when there is room again.
#[test]
fn t_fsm_281_an_order_without_any_room_goes_as_soon_as_there_is_some() {
    let mut trade = of_eleven();
    trade.does(holds(0));
    let waits = held("RUNG0", ReasonCode::SellWouldExceedLong);
    assert_eq!(trade.leaves(), [TOO_MUCH, &waits]);
    assert_eq!(evidence(&trade, "room_qty"), "0");
    assert_eq!(trade.waits(MINUTE), NOTHING);
    assert_eq!(trade.bids(50), NOTHING);
    // That goes on limiting until the next answer is here (13 §1).
    assert_eq!(trade.fills(1, "C", 1), NOTHING);
    assert_eq!(trade.does(holds(12)), ["sell 12 at 0.48", "RUNG0"]);
    trade.does(sent(5));
    let second = ["not sent 4 SELL_WOULD_EXCEED_LONG", &waits];
    assert_eq!(trade.leaves(), second);
    trade.fills(1, "D", 1);
    trade.does(holds(13));
    assert_eq!(trade.waits(MINUTE), NOTHING);
    assert_eq!(trade.stood(), waits);
}

/// Two answers of the broker that take turns lead to one more order and not to one for each.
#[test]
fn t_fsm_308_a_second_refusal_in_a_row_stays_held() {
    let refused = held("RUNG0", ReasonCode::SellWouldExceedLong);
    let second = ["not sent 4 SELL_WOULD_EXCEED_LONG", &refused];
    let mut trade = of_eleven();
    trade.does(holds(4));
    assert_eq!(trade.leaves(), [TOO_MUCH, "sell 4 at 0.48"]);
    // Each further fill makes the engine ask again.
    trade.fills(1, "C", 1);
    trade.does(holds(2));
    assert_eq!(trade.leaves(), second);
    trade.fills(1, "D", 1);
    trade.does(holds(4));
    assert_eq!(trade.waits(MINUTE), NOTHING);

    // A wait for room between the two does not start the count anew.
    let mut trade = of_eleven();
    trade.does(holds(4));
    trade.desk.can_record = false;
    let waits = held("RUNG0", ReasonCode::NoDurableRecord);
    assert_eq!(trade.leaves(), [TOO_MUCH, &waits]);
    trade.fills(1, "C", 1);
    trade.does(holds(0));
    trade.desk.can_record = true;
    assert_eq!(trade.waits(SECOND), std::slice::from_ref(&refused));
    // That goes on limiting until the next answer is here (13 §1).
    assert_eq!(trade.fills(1, "D", 1), NOTHING);
    assert_eq!(trade.does(holds(13)), ["sell 13 at 0.48", "RUNG0"]);
    trade.does(sent(2));
    assert_eq!(trade.leaves(), second);
    trade.fills(1, "E", 1);
    trade.does(holds(4));
    assert_eq!(trade.waits(MINUTE), NOTHING);
    assert_eq!(trade.stood(), refused);
}

/// One count for both reasons, so they cannot take turns.
#[test]
fn t_fsm_308_the_two_reasons_of_a_sell_bound_have_one_count() {
    let mut trade = of_eleven();
    trade.does(holds(10));
    assert_eq!(trade.leaves(), [TOO_MUCH, RUNG]);
    let withdrawn = trade.does(owners_sell("501", 5));
    assert_eq!(withdrawn, ["not sent 4 CANCELLED_BEFORE_SEND"]);
    trade.waits(100 * MS);
    let refused = held("RUNG0", ReasonCode::SellOverlap);
    assert_eq!(trade.stood(), refused);
    trade.does(owners_end("501", ReportedStatus::Cancelled, 0));
    assert_eq!(trade.waits(MINUTE), NOTHING);
    assert_eq!(trade.stood(), refused);
}

/// Nobody sells but the engine: an answer from before the last fill comes late, and it counts as
/// the one to the newer question. The ones that have room go. Run 7015029 of the deep search came
/// here.
#[test]
fn t_fsm_370_a_late_answer_on_the_position_leaves_room_for_some() {
    let mut trade = Leaving::holding(4, 15);
    trade.enters(10, Some(250_000));
    trade.fills(2, "B", 10);
    trade.arrives(3);
    trade.bids(50);
    trade.stops();
    trade.arrives(4);
    // The first trade has sold all, so the broker is asked. It counts 2 that nobody has heard of
    // yet, and so it is asked again after each purchase.
    trade.fills(4, "S", 4);
    trade.does(holds(12));
    trade.fills(1, "C", 7);
    trade.fills(1, "D", 3);
    assert_eq!(trade.stops(), [RUNG, "RUNG0"]);
    // 20 are held. The answer to the question before the last purchase comes, and once more.
    assert_eq!(trade.does(holds(17)), NOTHING);
    assert_eq!(trade.does(holds(17)), NOTHING);
    let once_more = ["not sent 5 SELL_WOULD_EXCEED_LONG", "sell 7 at 0.48"];
    assert_eq!(trade.leaves(), once_more);
}

/// The same when the rung works already: it stays where it is, because no lower one has room. Run
/// 7000405 of the deep search came here. The comparison asks for the position again. Here
/// the test does it, and the true answer frees the exit.
#[test]
fn t_fsm_280_a_late_answer_on_the_position_holds_a_rung_until_the_next_one() {
    let mut trade = Leaving::holding(4, 5);
    trade.bids(50);
    trade.stops();
    trade.arrives(2);
    trade.fills(2, "S", 4);
    trade.does(holds(3));
    trade.fills(1, "C", 1);
    assert_eq!(trade.stops(), ["sell 1 at 0.48", "RUNG0"]);
    trade.arrives(3);
    // Nothing was held before the last purchase, and that answer comes only now.
    assert_eq!(trade.does(holds(0)), NOTHING);
    trade.bids(40);
    let waits = held("RUNG1", ReasonCode::SellWouldExceedLong);
    assert_eq!(trade.waits(RUNG_INTERVAL), std::slice::from_ref(&waits));
    // The owner hears of it.
    assert_eq!(evidence(&trade, "room_qty"), "0");
    // The broker says it as often as it likes: nobody has asked.
    trade.does(holds(1));
    trade.bids(40);
    assert_eq!(trade.waits(MINUTE), NOTHING);
    assert_eq!(trade.stood(), waits);

    let trades = &mut trade.desk.account.trades;
    let share = trades.ledger.all().next().unwrap();
    let exposure = share.id.exposure.clone();
    trades.ask_positions(&exposure);
    trade.bids(40);
    trade.waits(100 * MS);
    trade.does(holds(1));
    assert_eq!(trade.exit().not_closed(), None);
    assert_eq!(trade.stood(), "CLEARING RUNG1");
    trade.leaves();
    let next = ["sell 1 at 0.38", "RUNG1"];
    assert_eq!(trade.is_cancelled(3, 0), next);
}

/// The owner sells at the broker before the order leaves, so the contract is set apart until the
/// target of another trade is dead. Then the exit goes on, once. Run 4014 of the deep search came
/// here.
#[test]
fn t_fsm_308_an_order_that_meets_a_contract_set_apart_goes_on_once() {
    let mut trade = Leaving::holding(4, 9);
    trade.enters(4, Some(250_000));
    trade.fills(2, "B", 4);
    trade.leaves();
    trade.works(3, 0);
    trade.bids(50);
    assert_eq!(trade.stops(), ["sell 4 at 0.48", "RUNG0"]);
    trade.fills(1, "C", 5);
    let ended = trade.does(owners_sell("501", 4));
    assert_eq!(ended, ["cancel 3 EXCESS_RULE"]);
    let refused = held("RUNG0", ReasonCode::SellOverlap);
    assert_eq!(trade.leaves(), ["not sent 4 SELL_OVERLAP", &refused]);
    assert!(matches!(
        trade.exit().not_closed(),
        Some(NotClosed::Held(_))
    ));

    // The cancel of the other trade's target leaves. It is no command of the exit.
    let cancel = trade.held.remove(0);
    trade.desk.step(What::Release(cancel));
    trade.is_cancelled(3, 0);
    assert_eq!(trade.stood(), "RUNG0");
    // The owner's 4 can still fill.
    let room = trade.order(5).created().terms.qty.get();
    assert_eq!(room, 5);

    // The second refusal in a row has the other reason: the excess rule withdraws the new order.
    let withdrawn = trade.does(owners_sell("502", 8));
    assert_eq!(withdrawn, ["not sent 5 CANCELLED_BEFORE_SEND"]);
    trade.waits(100 * MS);
    assert_eq!(trade.stood(), refused);
    trade.does(owners_end("501", ReportedStatus::Cancelled, 0));
    trade.does(owners_end("502", ReportedStatus::Cancelled, 0));
    trade.waits(MINUTE);
    assert_eq!(trade.stood(), refused);
}

/// The owner's own order gets no try at the owner's price, whether a stop stands or not
/// (T-FSM-292, T-FSM-293). It uses none either: the round after it still has its one.
#[test]
fn t_fsm_370_the_owners_own_order_has_no_try_and_uses_none() {
    let mut trade = of_eleven();
    let own = ["not sent 3 CANCELLED_BEFORE_SEND", "sell 11 at 1.30"];
    assert_eq!(limits(&mut trade, 130)[..2], own);
    trade.does(holds(10));
    let round = ["not sent 4 SELL_WOULD_EXCEED_LONG", RUNG, "RUNG0"];
    assert_eq!(trade.last_leaves(), round);
    trade.fills(1, "C", 1);
    trade.does(holds(5));
    let once_more = ["not sent 5 SELL_WOULD_EXCEED_LONG", "sell 5 at 0.48"];
    assert_eq!(trade.leaves(), once_more);
    trade.fills(1, "D", 1);
    trade.does(holds(4));
    let refused = held("RUNG0", ReasonCode::SellWouldExceedLong);
    let second = ["not sent 6 SELL_WOULD_EXCEED_LONG", &refused];
    assert_eq!(trade.leaves(), second);

    let mut trade = Leaving::holding(4, 20);
    trade.bids(50);
    trade.stops();
    trade.arrives(2);
    trade.fills(2, "S", 4);
    trade.does(holds(3));
    trade.fills(1, "B", 11);
    assert_eq!(limits(&mut trade, 130), ["sell 11 at 1.30", "OWNER_ORDER"]);
    trade.does(holds(10));
    assert_eq!(trade.leaves(), [TOO_MUCH, "DONE"]);
    assert_eq!(trade.exit().not_closed(), Some(NotClosed::OwnersEnded));
    assert_eq!(trade.waits(MINUTE), NOTHING);
}

/// Two orders in a row were too much, so the exit is held. The owner's own order comes over it. It
/// is order number 5 and waits for its record.
fn over_two_refusals() -> Leaving {
    let mut trade = of_eleven();
    trade.does(holds(4));
    trade.leaves();
    trade.fills(1, "C", 1);
    trade.does(holds(2));
    trade.leaves();
    let refused = held("RUNG0", ReasonCode::SellWouldExceedLong);
    assert_eq!(trade.stood(), refused);
    assert_eq!(limits(&mut trade, 130), ["sell 2 at 1.30", "OWNER_ORDER"]);
    trade
}

/// "Only a released order gives a new one": a new round alone does not, and the owner's own order
/// does, when it has left.
#[test]
fn t_fsm_370_a_new_round_has_a_try_only_after_an_order_that_left() {
    let refused = held("RUNG0", ReasonCode::SellWouldExceedLong);
    let mut trade = over_two_refusals();
    let round = [
        "not sent 5 CANCELLED_BEFORE_SEND",
        "sell 2 at 0.48",
        "RUNG0",
    ];
    assert_eq!(trade.exits_by(StopExit::MaxHold), round);
    trade.fills(1, "D", 1);
    trade.does(holds(1));
    let not_sent = "not sent 6 SELL_WOULD_EXCEED_LONG";
    assert_eq!(trade.last_leaves(), [not_sent, &refused]);

    let mut trade = over_two_refusals();
    trade.arrives(5);
    trade.exits_by(StopExit::MaxHold);
    trade.leaves();
    assert_eq!(trade.is_cancelled(5, 0), ["sell 2 at 0.48", "RUNG0"]);
    trade.fills(1, "D", 1);
    trade.does(holds(1));
    assert_eq!(trade.leaves(), [not_sent, "sell 1 at 0.48"]);
}

/// The same when the stop is decided in the very step in which the owner's order leaves.
#[test]
fn t_fsm_370_an_order_that_leaves_under_a_new_stop_counts() {
    let mut trade = guarded(day);
    trade.bids(48);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at 0.46", "RUNG0"]);
    for (number, qty) in [("501", 5), ("502", 3)] {
        trade.does(owners_sell(number, qty));
        trade.waits(100 * MS);
    }
    assert_eq!(trade.stood(), held("RUNG0", ReasonCode::SellOverlap));
    assert_eq!(limits(&mut trade, 60), ["sell 2 at 0.60", "OWNER_ORDER"]);
    is_at(&mut trade, 60 * MINUTE);
    assert_eq!(trade.last_leaves(), ["CLEARING RUNG0"]);
    assert_eq!(trade.works(5, 0), ["cancel 5 STOP_LADDER"]);
    trade.leaves();
    let market = ["sell 2 at the market", "MKT"];
    assert_eq!(trade.is_cancelled(5, 0), market);
    trade.does(owners_sell("503", 1));
    trade.waits(100 * MS);
    assert_eq!(trade.stood(), "MKT");
    assert_eq!(trade.order(7).created().terms.qty.get(), 1);
}

/// No event takes such a refusal back. The time after which the step is tried again is M1-90.
#[test]
fn t_fsm_308_an_order_that_is_refused_for_another_reason_stays_held() {
    for (mut trade, step, _) in before_the_order_leaves() {
        let number = trade.orders.len();
        let not_sent = format!("not sent {number} INTENT_EXPIRED");
        let held = held(step, ReasonCode::IntentExpired);
        assert_eq!(trade.withdraws(refused()), [not_sent, held]);
        let cause = NotClosed::Held(refused());
        assert_eq!(trade.exit().not_closed(), Some(cause));
        trade.bids(50);
        trade.connection(ConnectionChange::Lost);
        trade.connection(ConnectionChange::SignedIn);
        assert_eq!(trade.stops(), NOTHING);
        assert_eq!(trade.waits(MINUTE), NOTHING);
        assert_eq!(trade.orders.len(), number);
        // Only the end of the position ends it.
        let mut closed = trade.copy();
        closed.takes_back("A", 10);
        assert_eq!(closed.stood(), "DONE");
    }
}

/// 13 §5b: a round is one pass from the first rung. The owner's own order is of none, and what the
/// engine sells after it is the next one.
#[test]
fn each_pass_from_the_first_rung_is_a_round_of_its_own() {
    let round = |trade: &Leaving| {
        let exit = trade.desk.account.exit(trade.trade()).unwrap();
        (exit.round().get(), exit.mark())
    };
    let mut trade = guarded(day);
    trade.bids(48);
    trade.leaves();
    // Before its first order and with it.
    assert_eq!(round(&trade), (1, OrderMark::HardStop));
    trade.is_cancelled(2, 0);
    assert_eq!(round(&trade), (1, OrderMark::HardStop));
    limits(&mut trade, 60);
    assert_eq!(round(&trade), (1, OrderMark::OwnerLimitExit));
    trade.exits_by(StopExit::MaxHold);
    assert_eq!(round(&trade), (2, OrderMark::MaxHold));

    // The order of the owner came first and works, so no round was before.
    let mut trade = guarded(day);
    limits(&mut trade, 60);
    trade.leaves();
    trade.is_cancelled(2, 0);
    trade.leaves();
    assert_eq!(trade.stood(), "OWNER_ORDER");
    assert_eq!(round(&trade), (1, OrderMark::OwnerLimitExit));
    trade.exits_by(StopExit::MaxHold);
    assert_eq!(round(&trade), (1, OrderMark::MaxHold));
}
