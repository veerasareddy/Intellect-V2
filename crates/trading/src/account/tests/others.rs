//! The orders on the account that the engine did not send (13 §1), through the one entry of the
//! account.

use super::hold::{OTHER_CONTRACT, among_all, every_order, under};
use super::ledger::{heard_of, told_of};
use super::protection::Guarded;
use super::sell_bound::refused;
use super::trade::{NOTHING, fill, in_contract, unknown_contract};
use super::*;

const ENDS_THE_TARGET: [&str; 2] = ["OVERLAP_DETECTED 4 4 4", "cancel 2 EXCESS_RULE"];

/// An order that the owner has placed at the broker, with the number that it has there.
pub(super) fn owners(number: &str, terms: OrderTerms) -> OrderReport {
    OrderReport {
        ids: numbered(number),
        answer_to: None,
        ..among_all("H", terms, 0)
    }
}

/// Such a sell, at another price than any of the engine.
pub(super) fn sell(number: &str, qty: u32) -> OrderReport {
    owners(number, terms(Side::Sell, qty, 160))
}

pub(super) fn owners_sell(number: &str, qty: u32) -> What {
    told_of(sell(number, qty))
}

/// It has ended, with so many filled. Such a report names no terms.
pub(super) fn owners_end(number: &str, status: ReportedStatus, filled: i64) -> What {
    told_of(OrderReport {
        status,
        filled: Some(Qty::new(filled)),
        ..without_terms(sell(number, 1))
    })
}

fn without_terms(report: OrderReport) -> OrderReport {
    OrderReport {
        terms: None,
        ..report
    }
}

/// So many were sold at the broker by the order with this number.
pub(super) fn sale(number: u32, id: &str, qty: i64) -> What {
    heard_of(fill(number, id, -qty, 150, 1))
}

/// The underlying and the ids of each that keeps the account from being flat.
fn named(trade: &Guarded) -> Vec<(String, ReportedIds)> {
    let all = trade.desk.account.not_flat().into_iter();
    let all = all.filter_map(|it| match it.why {
        Why::NotOurs(ids) => Some((
            it.underlying.map_or("—".to_owned(), |on| on.to_string()),
            ids,
        )),
        _ => None,
    });
    all.collect()
}

fn is_named(trade: &Guarded, ids: ReportedIds) {
    assert_eq!(named(trade), [("SPY".to_owned(), ids)]);
}

#[test]
fn each_is_named_and_only_a_sell_takes_room() {
    let mut trade = Guarded::covered();
    let buy = owners("77", terms(Side::Buy, 3, 100));
    assert_eq!(trade.does(told_of(buy)), NOTHING);
    is_named(&trade, numbered("77"));
    let step = trade.desk.step(entry(intent(10)));
    assert_eq!(step.refused, None);
    // One in a contract that the mapping does not know is in the way of nothing else.
    let mut trade = Guarded::covered();
    let mut other = sell("77", 4);
    other.terms.as_mut().unwrap().contract = unknown_contract();
    assert_eq!(trade.does(told_of(other)), NOTHING);
    assert_eq!(named(&trade), [("—".to_owned(), numbered("77"))]);
}

/// Such an order cannot be imported.
fn without_a_price(mut report: OrderReport) -> OrderReport {
    report.terms.as_mut().unwrap().price = None;
    report
}

/// ADR-0011: it can be anything that this engine has forgotten. Nothing new goes out on its
/// contract, also when it buys, while it cannot be imported.
#[test]
fn one_with_the_mark_of_the_engine_sets_its_contract_apart() {
    let mut nobodys = Guarded::covered();
    let order_id = Some(OrderId::draw(&mut nobodys.desk.ids, TsNs(START)).unwrap());
    let buy = without_a_price(owners("77", terms(Side::Buy, 3, 100)));
    let by_mark = OrderReport {
        ids: marked(900),
        ..buy.clone()
    };
    let by_id = OrderReport { order_id, ..buy };
    for report in [by_mark, by_id] {
        let mut trade = Guarded::covered();
        assert_eq!(trade.does(told_of(report.clone())), NOTHING);
        is_named(&trade, report.ids.clone());
        // The end of it changes nothing in that.
        let mut ended = trade.copy();
        ended.does(told_of(OrderReport {
            status: ReportedStatus::Cancelled,
            ..without_terms(report)
        }));
        assert_eq!(named(&ended), []);
        for trade in [&mut trade, &mut ended] {
            let step = trade.desk.step(entry(intent(10)));
            assert_eq!(refused(&step).code, ReasonCode::SellOverlap);
            assert_eq!(trade.fills(1, "B", 1), ["GAP 5 4 4: SELL_OVERLAP"]);
            assert_eq!(trade.waits(RUNG_INTERVAL), NOTHING);
        }
    }
    // On another contract it changes nothing here.
    let mut elsewhere = sell("77", 9);
    elsewhere.ids = marked(900);
    elsewhere.terms.as_mut().unwrap().contract = in_contract(OTHER_CONTRACT);
    let mut trade = Guarded::covered();
    trade.does(told_of(elsewhere));
    let bought = trade.fills(1, "B", 1);
    assert_eq!(bought, ["GAP 5 4 4", "cancel 2 REPLACEMENT"]);
    // As a sell it counts like every other one.
    let mut trade = Guarded::covered();
    let marked = OrderReport {
        ids: marked(900),
        ..sell("77", 1)
    };
    assert_eq!(trade.does(told_of(marked)), ENDS_THE_TARGET);
}

/// The sell of the engine has left and has no answer yet. What the venue shows then can be that
/// one, or another one.
#[test]
fn one_that_can_be_an_order_of_the_engine_counts_once_until_that_is_known() {
    let shown = |qty| OrderReport {
        answer_to: None,
        ..among_all("H", terms(Side::Sell, qty, 150), 0)
    };
    let mut trade = Guarded::placing();
    assert_eq!(trade.does(told_of(shown(4))), NOTHING);
    // Nothing goes out on a doubt: the room counts both.
    assert_eq!(trade.fills(1, "B", 1), ["PLACING 5 0 4"]);
    let step = trade.desk.wants_changed(trade.orders[1], 5, 150);
    assert!(step.refused.is_some());
    let mut other = trade.copy();
    // It was that one.
    trade.does(told_of(OrderReport {
        ids: under("H"),
        ..report(trade.orders[1], ReportedStatus::Working, 0)
    }));
    assert_eq!(named(&trade), []);
    assert_eq!(trade.last().executable_sell_qty, 4);
    assert_eq!(trade.last().state.to_string(), "GAP");
    // It was another one.
    let ends = ["OVERLAP_DETECTED 5 4 4", "cancel 2 EXCESS_RULE"];
    assert_eq!(other.works(2, 0), ends);

    // What it has more than that one is surely too much.
    let mut trade = Guarded::placing();
    assert_eq!(trade.does(told_of(shown(5))), ["OVERLAP_DETECTED 4 0 4"]);
    // One that shows less takes nothing from the count.
    let mut trade = Guarded::buying();
    trade.fills(1, "A", 3);
    trade.leaves();
    trade.fills(1, "B", 1);
    assert_eq!(trade.does(told_of(shown(1))), NOTHING);
    assert_eq!(trade.takes_back("A", 3), ["OVERLAP_DETECTED 1 0 3"]);

    // Its mark on a sale is a hint, also when nobody doubts the order itself.
    let mut trade = Guarded::covered();
    let hinted = |number| {
        heard_of(ExecutionReport {
            ids: marked(number),
            ..fill(2, "S", -1, 150, 1)
        })
    };
    let mut other = trade.copy();
    assert_eq!(trade.does(hinted(2)), NOTHING);
    let ends = ["OVERLAP_DETECTED 3 4 4", "cancel 2 EXCESS_RULE"];
    assert_eq!(other.does(hinted(900)), ends);

    // After a restart nobody knows for a while.
    let mut trade = Guarded::covered();
    trade.restarts();
    assert_eq!(trade.does(told_of(shown(4))), NOTHING);
    let order_id = trade.orders[1];
    let found = trade.does(answered(order_id, ReportedStatus::Working, 0));
    assert_eq!(found, ENDS_THE_TARGET);
}

/// 4 are held, a sell of the owner takes 2 of them and the target of the engine the other 2.
fn beside_the_target() -> Guarded {
    let mut trade = Guarded::buying();
    trade.does(owners_sell("77", 2));
    trade.fills(1, "A", 4);
    trade.leaves();
    let works = trade.works(2, 0);
    assert_eq!(works, ["GAP 4 2 2: SELL_WOULD_EXCEED_LONG"]);
    trade
}

/// Until then another sell would take its place, and both could fill.
#[test]
fn it_counts_until_its_end_is_known_and_every_execution_is_here() {
    let sum = |trade: &Guarded| {
        let share = trade.desk.account.trades.ledger.all().next().unwrap();
        let bound = trade.desk.account.bound();
        bound.room(share, super::hold::PROTECTION, Some(trade.orders[1]))
    };
    let filled = ReportedStatus::Filled;
    // The word of its end comes before the executions, with their number or without.
    for count in [Some(Qty::new(2)), None] {
        let mut trade = beside_the_target();
        let step = trade.desk.step(told_of(OrderReport {
            filled: count,
            status: filled.clone(),
            ..without_terms(sell("77", 2))
        }));
        // All of it has filled, so there is nothing to ask.
        assert_eq!(step.queries, []);
        trade.reads(&step);
        assert_eq!((sum(&trade), named(&trade).len()), (2, 1));
        trade.does(sale(77, "O", 1));
        assert_eq!((sum(&trade), named(&trade).len()), (2, 1));
        trade.does(sale(77, "P", 1));
        assert_eq!((sum(&trade), named(&trade).len()), (2, 0));
    }
    // One has filled, and then it was cancelled.
    let mut trade = beside_the_target();
    trade.does(sale(77, "O", 1));
    assert_eq!(sum(&trade), 2);
    trade.does(owners_end("77", ReportedStatus::Cancelled, 1));
    assert_eq!((sum(&trade), named(&trade).len()), (3, 0));
    // The venue does not say how much had filled: all of it counts, and the list can say it.
    for status in [ReportedStatus::Cancelled, ReportedStatus::Expired] {
        let mut trade = beside_the_target();
        let step = trade.desk.step(told_of(OrderReport {
            filled: None,
            status: status.clone(),
            ..without_terms(sell("77", 2))
        }));
        assert_eq!(step.queries, [every_order()]);
        assert_eq!((sum(&trade), named(&trade).len()), (2, 1));
        trade.does(owners_end("77", status, 0));
        assert_eq!((sum(&trade), named(&trade).len()), (4, 0));
    }
}

#[test]
fn it_is_one_order_under_every_id_that_it_gets() {
    let mut trade = Guarded::buying();
    // Two names, and nobody knows yet that both are of one order.
    trade.does(owners_sell("77", 1));
    let by_host = |ids: ReportedIds, qty| OrderReport {
        ids,
        ..sell("77", qty)
    };
    trade.does(told_of(by_host(under("H1"), 1)));
    assert_eq!(named(&trade).len(), 2);
    let both = ReportedIds {
        host_ids: vec![native("H1")],
        ..numbered("77")
    };
    trade.does(told_of(by_host(both.clone(), 1)));
    is_named(&trade, both);
    // The owner changes it, and it has a new id by that.
    let changed = ReportedIds {
        host_ids: vec![native("H1"), native("H2")],
        ..ReportedIds::default()
    };
    trade.does(told_of(by_host(changed, 2)));
    let bought = trade.fills(1, "A", 4);
    assert_eq!(bought, ["sell 2 at 1.50", "OBLIGATED 4 0 2"]);
    trade.leaves();
    trade.works(2, 0);
    // Each name still means that one, and a word without terms leaves them as they are.
    trade.does(told_of(without_terms(by_host(under("H2"), 1))));
    assert_eq!(named(&trade).len(), 1);
    assert_eq!(trade.waits(0), NOTHING);
    trade.does(told_of(OrderReport {
        status: ReportedStatus::Cancelled,
        ..without_terms(by_host(under("H1"), 1))
    }));
    assert_eq!(named(&trade), []);
    // A number of another connection is another order.
    let later = ReportedIds {
        connection: Some(native("8")),
        ..numbered("77")
    };
    trade.does(told_of(by_host(later.clone(), 1)));
    is_named(&trade, later);
}

/// The first name came with the terms and with the mark of the engine, and the later ones with
/// neither.
#[test]
fn what_is_known_under_one_name_holds_under_every_one() {
    let mut trade = Guarded::covered();
    let by = |ids: ReportedIds| OrderReport {
        ids,
        ..without_a_price(owners("77", terms(Side::Buy, 3, 100)))
    };
    let marked = ReportedIds {
        client_ref: marked(900).client_ref,
        ..numbered("77")
    };
    trade.does(told_of(by(marked.clone())));
    trade.does(told_of(without_terms(by(under("H1")))));
    let both = |ids| ReportedIds {
        host_ids: vec![native("H1")],
        ..ids
    };
    trade.does(told_of(without_terms(by(both(numbered("77"))))));
    is_named(&trade, both(marked));
    let step = trade.desk.step(entry(intent(10)));
    assert_eq!(refused(&step).code, ReasonCode::SellOverlap);
}

#[test]
fn one_whose_terms_nobody_knows_counts_nothing_and_the_list_is_asked_for() {
    let mut trade = Guarded::covered();
    let first = told_of(without_terms(sell("77", 1)));
    let step = trade.desk.step(first);
    assert_eq!(step.queries, [every_order()]);
    assert_eq!(trade.reads(&step), NOTHING);
    assert_eq!(named(&trade), [("—".to_owned(), numbered("77"))]);
    // Once is enough.
    let again = trade.desk.step(told_of(without_terms(sell("77", 1))));
    assert_eq!(again, Step::default());
    let known = [
        sell("77", 1),
        shown(
            trade.orders[1],
            ReportSource::Query,
            terms(Side::Sell, 4, 150),
            0,
        ),
    ];
    assert_eq!(trade.does(listed(known.to_vec())), ENDS_THE_TARGET);
    is_named(&trade, numbered("77"));

    // One that ended without a fill is nothing at all.
    let mut trade = Guarded::covered();
    let ended = owners_end("77", ReportedStatus::Cancelled, 0);
    assert_eq!(trade.desk.step(ended), Step::default());
    assert_eq!(named(&trade), []);
    // And that there is none is no order.
    for status in [ReportedStatus::NotFound, ReportedStatus::NotAccepted] {
        let step = trade.desk.step(told_of(OrderReport {
            status,
            ..without_terms(sell("78", 1))
        }));
        assert_eq!((step, named(&trade)), (Step::default(), vec![]));
    }
}

/// Nobody but the engine knows of it yet, so such a word is about no order at the venue.
#[test]
fn a_word_about_an_order_that_has_not_left_is_about_no_other_one() {
    let mut trade = Guarded::obligated();
    let sell = trade.orders[1];
    let word = answered(sell, ReportedStatus::Working, 0);
    assert_eq!(trade.does(word), NOTHING);
    assert_eq!(named(&trade), []);
}

/// Another contract or the other side says that a number of the engine is none of its order. Then
/// it is one of somebody else, also in the answer to a question for the order of the engine, and
/// the number is no mark.
#[test]
fn one_that_has_only_a_number_of_the_engine_is_no_order_of_the_engine() {
    let mut elsewhere = sell("2", 3);
    elsewhere.terms.as_mut().unwrap().contract = in_contract(OTHER_CONTRACT);
    let buy = owners("2", terms(Side::Buy, 3, 100));
    for (report, is_answer) in [elsewhere, buy]
        .into_iter()
        .flat_map(|it| [(it.clone(), false), (it, true)])
    {
        let mut trade = Guarded::covered();
        let order_id = is_answer.then_some(trade.orders[1]);
        let word = OrderReport { order_id, ..report };
        assert_eq!(trade.does(told_of(word)), NOTHING);
        is_named(&trade, numbered("2"));
        assert_eq!(trade.order(2).state(), OrderState::Acked);
        let bought = trade.fills(1, "B", 1);
        assert_eq!(bought, ["GAP 5 4 4", "cancel 2 REPLACEMENT"]);
    }
    // Number 1 is the entry. A sell takes its quantity out of the room.
    let mut trade = Guarded::covered();
    assert_eq!(trade.does(told_of(sell("1", 3))), ENDS_THE_TARGET);
}

/// REQ-A-026: an order that is missing in a list can still be there.
#[test]
fn a_list_adds_what_it_shows_and_takes_nothing_away() {
    let mut trade = Guarded::buying();
    trade.does(owners_sell("77", 1));
    let entry_works = shown(
        trade.orders[0],
        ReportSource::Query,
        terms(Side::Buy, 10, 120),
        0,
    );
    trade.does(listed(vec![entry_works.clone(), sell("78", 2)]));
    assert_eq!(named(&trade).len(), 2);
    trade.does(listed(vec![entry_works.clone()]));
    assert_eq!(named(&trade).len(), 2);
    let bought = trade.fills(1, "A", 4);
    assert_eq!(bought, ["sell 1 at 1.50", "OBLIGATED 4 0 1"]);

    // One without any name is known by its terms alone.
    let nameless = |qty| OrderReport {
        ids: ReportedIds::default(),
        ..sell("79", qty)
    };
    for (qty, all) in [(1, 3), (1, 3), (2, 4)] {
        trade.does(listed(vec![entry_works.clone(), nameless(qty)]));
        assert_eq!(named(&trade).len(), all);
    }
}

/// Until the venue has sent its list again, the account knows of its own orders alone.
#[test]
fn after_a_restart_they_are_not_known_before_the_list_is_here() {
    let mut trade = beside_the_target();
    trade.restarts();
    assert_eq!(named(&trade), []);
    let known = |number: usize, side, qty, cents, filled| {
        let terms = terms(side, qty, cents);
        shown(trade.orders[number - 1], ReportSource::Query, terms, filled)
    };
    let orders = vec![
        known(1, Side::Buy, 10, 120, 4),
        known(2, Side::Sell, 2, 150, 0),
        sell("77", 2),
    ];
    trade.does(listed(orders));
    is_named(&trade, numbered("77"));
}

/// Nobody can tell which of the two is newer when a word came after the question for the list. The
/// word counts, and a list that was asked for after it settles it.
#[test]
fn a_list_from_before_the_last_word_changes_nothing() {
    let mut trade = Guarded::covered();
    trade.desk.asks_for_all();
    assert_eq!(trade.does(owners_sell("77", 1)), ENDS_THE_TARGET);
    let step = trade.desk.step(listed(vec![sell("77", 1)]));
    assert!(!step.queries.contains(&every_order()));

    let mut trade = Guarded::covered();
    trade.desk.asks_for_all();
    let of_three = OrderReport {
        filled: Some(Qty::new(3)),
        ..sell("77", 3)
    };
    trade.does(owners_sell("77", 3));
    trade.does(owners_end("77", ReportedStatus::Filled, 3));
    let number = trade.desk.oldest();
    let still_works = |no| {
        let mut list = listed(vec![sell("77", 3)]);
        let What::Report(report) = &mut list else {
            panic!("{list:?}");
        };
        *number_to(report).unwrap().0 = no;
        list
    };
    let step = trade.desk.step(still_works(number));
    assert!(step.queries.contains(&every_order()));
    trade.does(sale(77, "O", 3));
    assert_eq!(named(&trade), []);
    // The next one was asked for after that. The older one comes once more, and changes nothing.
    let ended = OrderReport {
        status: ReportedStatus::Filled,
        ..of_three
    };
    trade.does(listed(vec![ended]));
    assert_eq!(named(&trade), []);
    trade.desk.step(still_works(number));
    assert_eq!(named(&trade), []);

    // It is over and has sold nothing, or 3 in all. An older list says that it works, or less.
    for (filled, older) in [(0, sell("77", 3)), (3, ended_after(0))] {
        let mut trade = Guarded::covered();
        trade.desk.asks_for_all();
        trade.does(told_of(ended_after(filled)));
        let step = trade.desk.step(listed(vec![older]));
        assert_eq!(open(&trade), filled);
        assert!(step.queries.contains(&every_order()));
    }
}

fn ended_after(filled: i64) -> OrderReport {
    OrderReport {
        status: ReportedStatus::Cancelled,
        filled: Some(Qty::new(filled)),
        ..sell("77", 3)
    }
}

/// What the first of them can still sell.
fn open(trade: &Guarded) -> i64 {
    let account = &trade.desk.account;
    let mut others = account.orders.others();
    let other = others.next().unwrap();
    other.open_qty(&account.account, &account.trades.ledger)
}

/// A word without a time can be the older one. So less than was known is believed only from a list
/// that was asked for after it.
#[test]
fn less_than_was_known_waits_for_the_list() {
    let mut trade = Guarded::covered();
    trade.does(owners_sell("77", 3));
    let step = trade.desk.step(owners_sell("77", 2));
    assert_eq!((step.queries, open(&trade)), (vec![every_order()], 3));
    trade.does(listed(vec![sell("77", 2)]));
    assert_eq!(open(&trade), 2);
    // More counts at once.
    let step = trade.desk.step(owners_sell("77", 4));
    assert_eq!((step.queries, open(&trade)), (vec![], 4));
    // The venue names the time.
    let timed = OrderReport {
        venue_ts: Some(TsNs(START)),
        ..sell("77", 1)
    };
    let step = trade.desk.step(told_of(timed));
    assert_eq!((step.queries, open(&trade)), (vec![], 1));
    // Two lists overtake each other, and the later end counts whichever comes first.
    let mut trade = Guarded::covered();
    trade.desk.asks_for_all();
    trade.does(owners_sell("77", 3));
    let ended = OrderReport {
        status: ReportedStatus::Cancelled,
        filled: Some(Qty::new(0)),
        ..sell("77", 3)
    };
    trade.does(listed(vec![ended]));
    assert_eq!(open(&trade), 0);
}

/// The list said that it has sold 3 of 3, and none of its executions is here. Then a word comes
/// from before the owner had made it larger. Run 22401 of the deep search came here.
#[test]
fn a_word_makes_no_order_smaller_that_the_list_has_shown_ended() {
    let mut trade = Guarded::covered();
    let ended = OrderReport {
        status: ReportedStatus::Filled,
        filled: Some(Qty::new(3)),
        ..sell("77", 3)
    };
    trade.desk.asks_for_all();
    trade.does(listed(vec![ended]));
    assert_eq!(open(&trade), 3);
    let step = trade.desk.step(told_of(sell("77", 1)));
    assert_eq!(open(&trade), 3);
    // The list that is asked for now says which of the two is so.
    assert!(matches!(step.queries[..], [VenueQuery::Orders { .. }]));
    trade.does(listed(vec![sell("77", 1)]));
    assert_eq!(open(&trade), 1);
}

#[test]
fn an_older_word_that_comes_late_changes_nothing() {
    let at = |seconds: i64, report: OrderReport| {
        let venue_ts = Some(TsNs(START + seconds));
        told_of(OrderReport { venue_ts, ..report })
    };
    let ended = OrderReport {
        status: ReportedStatus::Cancelled,
        ..without_terms(sell("77", 1))
    };
    let mut trade = Guarded::covered();
    trade.does(at(5, ended.clone()));
    assert_eq!(trade.desk.step(at(4, sell("77", 1))), Step::default());
    assert_eq!(named(&trade), []);
    // Also after a word that names no time.
    trade.does(told_of(ended.clone()));
    assert_eq!(trade.desk.step(at(4, sell("77", 1))), Step::default());
    // A later one is sure, and needs no list.
    let step = trade.desk.step(at(6, sell("77", 1)));
    assert_eq!(step.queries, []);
    assert_eq!(trade.reads(&step), ENDS_THE_TARGET);
    // The venue names no time: it counts, and the list says whether it is so.
    let mut trade = Guarded::covered();
    trade.does(told_of(ended));
    let step = trade.desk.step(told_of(sell("77", 1)));
    assert_eq!(step.queries, [every_order()]);
    assert_eq!(trade.reads(&step), ENDS_THE_TARGET);
}
