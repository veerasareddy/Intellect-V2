//! What the owner does at the broker while the link is away, and what of it the engine hears only
//! after the return (08 §Venue connection, scenario 115). The review of M1-35 found these.

use super::ladder::Leaving;
use super::ledger::{heard_of, key, told_of};
use super::owner_exit::flattens;
use super::protection::Guarded;
use super::sync::{asks, connection};
use super::trade::{Cycle, NOTHING, fill, history, holds};
use super::*;

const SECOND: i64 = 1_000 * MS;
const DAY: i64 = 24 * 3_600 * SECOND;
const WAITS: &str = "HELD RUNG0 VENUE_NOT_READY";

/// Holds 10, and their target works. The link was lost for a minute, and the stop was hit
/// meanwhile.
fn back() -> Leaving {
    let mut trade = Leaving::covered(10, 10);
    trade.bids(50);
    trade.desk.syncs = true;
    trade.connection(ConnectionChange::Lost);
    trade.stops();
    trade.desk.now += 60 * SECOND;
    trade.connection(ConnectionChange::SignedIn);
    trade.bids(50);
    trade.desk.now += MS;
    assert_eq!(trade.stood(), WAITS);
    trade
}

/// The word on the target: it works, for so many and with so many filled.
fn works(trade: &Leaving, source: ReportSource, qty: u32, filled: i64) -> OrderReport {
    let terms = terms(Side::Sell, qty, 150);
    shown(trade.orders[1], source, terms, filled)
}

/// The list after the return shows the target so.
fn is_listed(trade: &mut Leaving, qty: u32, filled: i64) {
    let word = works(trade, ReportSource::Query, qty, filled);
    assert_eq!(trade.does(listed(vec![word])), NOTHING);
}

/// The owner has cancelled the target in the gap and sold all 10. Nobody hears of the sale before
/// the position comes. Whatever says that the target has ended, and whoever has asked for it, a new
/// sell would sell them once more.
#[test]
fn an_end_that_can_be_from_the_gap_lets_no_sell_go() {
    let cancelled = |trade: &Leaving| report(trade.orders[1], ReportedStatus::Cancelled, 0);
    let mut words: Vec<(&str, Leaving)> = Vec::new();

    let mut trade = back();
    trade.does(told_of(cancelled(&trade)));
    words.push(("by itself", trade));

    let mut trade = back();
    trade.does(listed(vec![]));
    trade.does(answered(trade.orders[1], ReportedStatus::Cancelled, 0));
    words.push(("as the answer", trade));

    let mut trade = back();
    trade.does(listed(vec![cancelled(&trade)]));
    words.push(("in the list", trade));

    let mut trade = back();
    trade.does(told_of(works(&trade, ReportSource::Stream, 10, 0)));
    trade.does(told_of(cancelled(&trade)));
    words.push(("after a word that answers nothing", trade));

    // The owner cancels it in the app after the return, and then flattens.
    let mut trade = Leaving::covered(10, 10);
    trade.desk.syncs = true;
    trade.connection(ConnectionChange::Lost);
    trade.desk.now += 60 * SECOND;
    trade.connection(ConnectionChange::SignedIn);
    trade.bids(50);
    let (order_id, cause) = (trade.orders[1], CancelCause::Owner);
    trade.does(What::Cancel { order_id, cause });
    trade.leaves();
    assert_eq!(trade.order(2).state(), OrderState::CancelPending);
    trade.does(told_of(cancelled(&trade)));
    flattens(&mut trade);
    words.push(("after a cancel of the engine", trade));

    let mut trade = back();
    let at = TsNs(START + trade.desk.now + SECOND);
    let later = OrderReport {
        venue_ts: Some(at),
        ..cancelled(&trade)
    };
    trade.does(told_of(later));
    words.push(("with a time after the return", trade));

    for (how, mut trade) in words {
        assert_eq!(trade.order(2).state(), OrderState::Cancelled, "{how}");
        assert_eq!(trade.orders.len(), 2, "{how}");
        assert_eq!(trade.stood(), WAITS, "{how}");
        let mut holds_all = trade.copy();
        while trade.desk.is_asking_for_positions() {
            trade.does(holds(0));
        }
        trade.does(listed(vec![]));
        trade.waits(ACK_TIMEOUT);
        assert_eq!(trade.orders.len(), 2, "{how}");
        // Nothing was sold, and the position says so.
        while holds_all.desk.is_asking_for_positions() {
            holds_all.does(holds(10));
        }
        holds_all.does(listed(vec![]));
        assert_eq!(holds_all.order(3).created().terms.qty.get(), 10, "{how}");
    }
}

/// The same for the sell that protects: it waits for the list and the position.
#[test]
fn an_end_that_can_be_from_the_gap_is_not_repaired_before_the_position() {
    let back = || {
        let mut trade = Guarded::covered();
        trade.desk.syncs = true;
        trade.connection(ConnectionChange::Lost);
        trade.waits(60 * SECOND);
        trade.connection(ConnectionChange::SignedIn);
        trade
    };
    let mut trade = back();
    trade.is_cancelled(2, 0);
    trade.does(listed(vec![]));
    assert_eq!(trade.orders.len(), 2);
    let mut sold = trade.copy();
    sold.hears_what_is_held(0);
    assert_eq!(sold.orders.len(), 2);
    trade.hears_what_is_held(4);
    assert_eq!(trade.orders.len(), 3);

    // It was shown working, so it has ended since.
    let mut trade = back();
    let terms = terms(Side::Sell, 4, 150);
    let word = shown(trade.orders[1], ReportSource::Query, terms, 0);
    trade.does(listed(vec![word]));
    trade.is_cancelled(2, 0);
    assert_eq!(trade.orders.len(), 3);
}

/// The venue has shown it working since the return, so its end is no older. What takes its place is
/// for no more than was shown as open, in the first answer or later, less what has filled.
#[test]
fn an_end_after_the_order_was_shown_working_lets_as_much_go() {
    let goes = |trade: &Leaving| {
        let is_new = trade.orders.len() == 3;
        is_new.then(|| trade.order(3).created().terms.qty.get())
    };
    let shown_as = |qty: u32, filled: i64| {
        let mut trade = back();
        is_listed(&mut trade, qty, filled);
        trade
    };
    let mut trade = shown_as(10, 0);
    trade.is_cancelled(2, 0);
    assert_eq!(goes(&trade), Some(10));

    // The answer to the question for the order says it as well.
    let mut trade = back();
    trade.does(listed(vec![]));
    trade.does(told_of(works(&trade, ReportSource::Query, 10, 0)));
    trade.is_cancelled(2, 0);
    assert_eq!(goes(&trade), Some(10));

    // The owner has lowered it to 4 in the gap and sold 6.
    let mut trade = shown_as(4, 0);
    trade.is_cancelled(2, 0);
    assert_eq!(goes(&trade), Some(4));

    // Some of it has filled in the gap, so its execution and the next answer have to be here too.
    let mut trade = shown_as(10, 3);
    trade.is_cancelled(2, 3);
    trade.fills(2, "S", 3);
    assert_eq!(goes(&trade), None);
    trade.does(answered(trade.orders[1], ReportedStatus::Cancelled, 3));
    assert_eq!(goes(&trade), Some(7));

    // The same after it was shown with 10.
    let mut trade = shown_as(10, 0);
    trade.does(told_of(works(&trade, ReportSource::Stream, 4, 0)));
    trade.is_cancelled(2, 0);
    assert_eq!(goes(&trade), Some(4));

    // No later word makes it more.
    let mut trade = shown_as(4, 0);
    trade.does(told_of(works(&trade, ReportSource::Stream, 10, 0)));
    trade.is_cancelled(2, 0);
    assert_eq!(goes(&trade), Some(4));

    // Some of it has filled since.
    let mut trade = shown_as(10, 0);
    trade.fills(2, "S", 3);
    trade.is_cancelled(2, 3);
    assert_eq!(goes(&trade), Some(7));

    // It was shown before the last return only.
    let mut trade = shown_as(10, 0);
    trade.connection(ConnectionChange::Lost);
    trade.connection(ConnectionChange::SignedIn);
    trade.bids(50);
    trade.is_cancelled(2, 0);
    assert_eq!(goes(&trade), None);
    assert_eq!(trade.stood(), WAITS);
}

/// Nobody has said how many of it are open, so nothing takes its place before the position.
#[test]
fn an_answer_without_its_quantity_shows_nothing_as_open() {
    let mut trade = back();
    trade.does(listed(vec![]));
    trade.does(answered(trade.orders[1], ReportedStatus::Working, 0));
    trade.is_cancelled(2, 0);
    assert_eq!(trade.orders.len(), 2);
}

/// The questions for the executions of a step, with the time from which on they ask.
fn asked_from(step: &Step) -> Vec<(QuestionNo, TsNs)> {
    let queries = step.queries.iter();
    let of_it = queries.filter_map(|query| match query {
        VenueQuery::Executions { no, since, .. } => Some((*no, *since)),
        _ => None,
    });
    of_it.collect()
}

/// An answer about the executions of one order comes, and the one about all of them was lost.
#[test]
fn t_fsm_080_only_the_answer_to_the_whole_question_ends_the_wait_for_the_executions() {
    let mut trade = Leaving::new();
    trade.enters(10, Some(250_000));
    trade.desk.now += SECOND;
    trade.fills(1, "A", 4);
    trade.desk.now += 30 * SECOND;
    trade.leaves();
    trade.works(2, 0);
    trade.desk.syncs = true;
    trade.connection(ConnectionChange::Lost);
    trade.desk.now += 60 * SECOND;
    trade.connection(ConnectionChange::SignedIn);
    // It has filled by the word of the venue, and no execution of it is here.
    trade.is_said(2, ReportedStatus::Filled, 4);
    let open = trade.desk.open.iter().rev();
    let mut of_the_order = open.filter_map(|query| match query {
        VenueQuery::Executions { no, since, .. } => Some((*no, *since)),
        _ => None,
    });
    let (answer_to, since) = of_the_order.next().unwrap();
    let asks_for_all = of_the_order.any(|(_, from)| from.0 < since.0);
    assert!(asks_for_all, "the last question is only for the order");
    trade.does(heard(VenueReport::Executions {
        answer_to,
        account: ACCOUNT.parse().unwrap(),
        since,
        executions: vec![],
    }));
    trade.does(listed(vec![]));
    while trade.desk.is_asking_for_positions() {
        trade.does(holds(4));
    }
    assert!(!trade.desk.account.is_synced());
    let again = trade.desk.wait(ACK_TIMEOUT);
    assert!(asks(&again).contains(&"executions"));
    trade.does(history(vec![fill(2, "S", -4, 150, 60)]));
    assert!(trade.desk.account.is_synced());
}

/// The link stands and swallows a purchase and a sale of as many, so the position agrees. A later
/// sale is heard. It is no proof that everything before it has come.
#[test]
fn the_executions_are_asked_for_from_the_last_question_that_has_its_answer() {
    let mut trade = Leaving::holding(10, 10);
    trade.desk.syncs = true;
    trade.connection(ConnectionChange::SignedIn);
    let asked = TsNs(START + trade.desk.now);
    trade.does(history(vec![]));
    trade.desk.now += 600 * SECOND;
    trade.does(heard_of(fill(77, "LATER", -1, 48, 500)));
    trade.connection(ConnectionChange::Lost);
    let back = trade.desk.step(connection(ConnectionChange::SignedIn));
    let last = trade.desk.account.trades.ledger.last_execution().unwrap();
    let since = asked_from(&back)[0].1;
    assert!(since.0 < last.0, "asks only from the sale that came");
    assert_eq!(since, asked);
}

/// A real venue names the terms also of an order that has ended. That shows nothing working.
#[test]
fn an_end_with_its_terms_does_not_show_the_order_working() {
    let mut trade = back();
    trade.does(listed(vec![]));
    let word = OrderReport {
        status: ReportedStatus::Cancelled,
        ..works(&trade, ReportSource::Query, 10, 0)
    };
    trade.does(told_of(word));
    assert_eq!((trade.orders.len(), trade.stood()), (2, WAITS));
}

/// The question about the target was asked before the last return, and its answer comes after that.
#[test]
fn an_answer_from_before_the_return_does_not_show_the_order_working() {
    let mut trade = back();
    trade.does(listed(vec![]));
    let mut open = trade.desk.open.iter();
    let old = open.find_map(|query| match query {
        VenueQuery::Order { no, .. } => Some(*no),
        _ => None,
    });
    assert!(old.is_some());
    trade.connection(ConnectionChange::Lost);
    trade.connection(ConnectionChange::SignedIn);
    trade.bids(50);
    let word = OrderReport {
        answer_to: old,
        ..works(&trade, ReportSource::Query, 10, 0)
    };
    trade.does(told_of(word));
    trade.is_cancelled(2, 0);
    assert_eq!((trade.orders.len(), trade.stood()), (2, WAITS));
}

/// The last execution can have come ahead of missed ones, just before the engine ended. However long
/// it was away, a start asks from a day before that one.
#[test]
fn a_start_after_days_asks_from_a_day_before_the_last_execution() {
    let mut trade = Leaving::holding(10, 10);
    trade.desk.syncs = true;
    trade.desk.now += 3 * DAY;
    trade.restarts();
    let there = trade.desk.step(connection(ConnectionChange::SignedIn));
    let last = trade.desk.account.trades.ledger.last_execution().unwrap();
    let since = asked_from(&there)[0].1;
    assert_eq!(since, TsNs(last.0 - DAY));
}

/// An order that has ended can have sold nothing any more, also when a change of it was never
/// answered. One that works can have, when the change on its way gives it a new id.
#[test]
fn a_sale_of_the_owner_is_kept_open_only_for_an_order_that_can_have_made_it() {
    for (changes, ends, held) in [
        (false, true, 3),
        (true, true, 3),
        (false, false, 3),
        (true, false, 5),
    ] {
        let mut cycle = Cycle::holding(5);
        cycle.protects(2);
        let order_id = cycle.orders[1];
        cycle.does(said(order_id, ReportedStatus::Working, 0));
        if changes {
            cycle.desk.change(order_id, 2, 300);
        }
        if ends {
            cycle.does(said(order_id, ReportedStatus::Cancelled, 0));
        }
        cycle.does(heard_of(fill(77, "O", -2, 420, 2)));
        let ledger = &cycle.desk.account.trades.ledger;
        let is_open = ledger.unassigned(&key("O", 1)).is_some();
        let all: Vec<i64> = ledger.all().map(|share| share.held()).collect();
        assert_eq!((all, is_open), (vec![held], held == 5), "{changes} {ends}");
    }
}
