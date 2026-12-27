//! An order with the engine's own mark and no record (13 §1, ADR-0011 §6): it gets its records, and
//! what may be done with it then.

use super::hold::OTHER_CONTRACT;
use super::ladder::Leaving;
use super::ledger::{heard_of, key, told_of};
use super::others::owners;
use super::protection::Guarded;
use super::trade::{NOTHING, fill, holds, in_contract};
use super::*;
use intellect_core::event::TradePlanned;
use intellect_core::trading_types::{Management, TradeSource, TradeState};

/// Such an order with the number that it has at the broker.
pub(super) fn lost(number: u32, side: Side, qty: u32) -> OrderReport {
    let report = owners(&number.to_string(), terms(side, qty, 160));
    let client_ref = marked(900 + number).client_ref;
    let ids = ReportedIds {
        client_ref,
        host_ids: vec![native(&format!("H-{number}"))],
        ..report.ids
    };
    OrderReport { ids, ..report }
}

fn ends(report: OrderReport, status: ReportedStatus, filled: i64) -> What {
    told_of(OrderReport {
        status,
        filled: Some(Qty::new(filled)),
        ..report
    })
}

/// The one that was imported.
fn it(desk: &Desk) -> &Order {
    let orders = &desk.account.orders;
    let mut all = orders
        .all()
        .filter(|it| it.created().purpose == OrderPurpose::Unknown);
    let found = all.next().expect("nothing was imported");
    assert!(all.next().is_none());
    found
}

fn state_of(desk: &Desk, trade_id: TradeId) -> TradeState {
    let mut newest = desk.journal.iter().rev();
    let state = newest.find_map(|it| match &it.event {
        Event::TradeStateChanged(it) if it.trade_id == trade_id => Some(it.state.clone()),
        _ => None,
    });
    state.unwrap()
}

/// It works beside 4 contracts and their target of 4.
fn beside(side: Side, qty: u32) -> Guarded {
    let mut trade = Guarded::covered();
    trade.does(told_of(lost(77, side, qty)));
    trade
}

#[test]
fn one_with_our_mark_gets_its_records() {
    let mut trade = Guarded::covered();
    let step = trade.desk.step(told_of(lost(77, Side::Buy, 3)));
    let events: Vec<&Event> = step.records.iter().map(|it| &it.event).collect();
    let [
        Event::TradePlanned(planned),
        Event::OrderCreated(created),
        Event::OrderAcked(acked),
        Event::TradeStateChanged(state),
    ] = &events[..]
    else {
        panic!("{events:?}");
    };
    let expected = TradePlanned {
        trade_id: planned.trade_id,
        source: TradeSource::External,
        management: Management::Unresolved,
        continuation_of: None,
        vix_at_entry: None,
        ..planned.clone()
    };
    assert_eq!(*planned, expected);
    assert_eq!(created.trade_id, planned.trade_id);
    assert_eq!(created.purpose, OrderPurpose::Unknown);
    assert_eq!(created.terms, terms(Side::Buy, 3, 160));
    assert_eq!(created.reservation, usd(480));
    assert_eq!(created.identity.client_ref, marked(977).client_ref);
    assert_eq!(acked.host_ids, [native("H-77")]);
    assert_eq!(state.state, TradeState::EntryWorking);
    // It is imported once, and it is nobody's any more.
    let again = trade.desk.step(told_of(lost(77, Side::Buy, 3)));
    assert_eq!(again.records, []);
    assert_eq!(trade.desk.account.orders.others().count(), 0);
}

/// A buy counts with its limit against the risk of the account until it can fill no more. Without a
/// limit nobody knows what it can cost, and only its contract is blocked.
#[test]
fn a_buy_reserves_what_its_terms_can_cost() {
    let reserved = |trade: &Guarded| trade.desk.account.at_risk(&|_| None).reserved();
    let of_the_entry = reserved(&Guarded::covered()).unwrap();
    let with = |more| Some(of_the_entry.checked_add(usd(more)).unwrap());
    let mut trade = beside(Side::Buy, 3);
    assert_eq!(reserved(&trade), with(480));
    trade.desk.restart();
    assert_eq!(reserved(&trade), with(480));
    trade.does(ends(lost(77, Side::Buy, 3), ReportedStatus::Cancelled, 0));
    assert_eq!(reserved(&trade), with(0));

    assert_eq!(reserved(&beside(Side::Sell, 3)), with(0));
    let mut at_the_market = lost(77, Side::Buy, 3);
    at_the_market.terms.as_mut().unwrap().price = Some(OrderPrice::Market);
    let mut trade = Guarded::covered();
    trade.desk.step(told_of(at_the_market));
    assert_eq!(it(&trade.desk).created().reservation, usd(0));
    assert_eq!(reserved(&trade), with(0));
    let refused = trade.desk.step(entry(intent(10))).refused;
    assert!(matches!(refused, Some(Refusal::Because(_))));
}

/// Without a contract, a price or an id nobody can say what its records are. It stays named.
#[test]
fn one_that_nobody_can_describe_is_not_imported() {
    let mut elsewhere = lost(77, Side::Sell, 1);
    elsewhere.terms.as_mut().unwrap().contract = in_contract(OTHER_CONTRACT);
    let mut without_price = lost(77, Side::Sell, 1);
    without_price.terms.as_mut().unwrap().price = None;
    let mut nameless = lost(77, Side::Sell, 1);
    nameless.ids = marked(977);
    let owners = owners("77", terms(Side::Buy, 1, 160));
    let ended = OrderReport {
        status: ReportedStatus::Cancelled,
        ..lost(77, Side::Sell, 1)
    };
    for report in [elsewhere, without_price, nameless, owners, ended] {
        let mut trade = Guarded::covered();
        trade.does(told_of(report));
        assert_eq!(trade.desk.account.orders.others().count(), 1);
        assert_eq!(trade.desk.account.orders.all().count(), 2);
    }
}

/// A buy blocks the contract for new entries until it has ended. The engine never cancels it, and
/// what is held is protected and sold as before.
#[test]
fn a_buy_blocks_its_contract_and_only_the_owner_cancels_it() {
    let mut trade = beside(Side::Buy, 3);
    let blocks = |trade: &mut Guarded| trade.desk.step(entry(intent(10))).refused;
    let Some(Refusal::Because(reason)) = blocks(&mut trade) else {
        panic!("it does not block");
    };
    assert!(reason.fits_schema());
    assert_eq!(reason.code, ReasonCode::ExposureReconciling);
    let mut elsewhere = intent(10);
    if let Entry::Manual { ticket, .. } = &mut elsewhere.entry {
        ticket.contract = OTHER_CONTRACT.parse().unwrap();
    }
    assert_eq!(trade.copy().desk.step(entry(elsewhere)).refused, None);
    assert_eq!(
        trade.fills(1, "B", 1),
        ["GAP 5 4 4", "cancel 2 REPLACEMENT"]
    );

    let mut trade = beside(Side::Buy, 3);
    let order_id = it(&trade.desk).created().order_id;
    // Its terms stay.
    let change = What::Change {
        order_id,
        qty: 1.try_into().unwrap(),
        price: OrderPrice::Limit(px(160)),
    };
    let step = trade.desk.step(change);
    let Some(Refusal::Because(reason)) = step.refused else {
        panic!("{step:?}");
    };
    assert_eq!(reason.code, ReasonCode::ExposureReconciling);
    trade.desk.wait(1_000 * MS);
    assert!(!it(&trade.desk).is_being_ended());
    trade.desk.step(What::Cancel {
        order_id,
        cause: CancelCause::Owner,
    });
    assert!(it(&trade.desk).is_being_ended());
    // The owner's policy for the other trade is not touched by that.
    let ends = ends(lost(77, Side::Buy, 3), ReportedStatus::Cancelled, 0);
    trade.desk.step(ends);
    assert_eq!(blocks(&mut trade), None);
}

/// What it buys is of its own trade, which nobody manages. The contract stays set apart.
#[test]
fn what_an_imported_buy_fills_is_of_nobody() {
    let mut trade = beside(Side::Buy, 3);
    let trade_id = it(&trade.desk).created().trade_id;
    let bought = ExecutionReport {
        ids: lost(77, Side::Buy, 3).ids,
        ..fill(77, "X", 3, 160, 1)
    };
    trade.desk.step(heard_of(bought));
    let ledger = &trade.desk.account.trades.ledger;
    assert_eq!(ledger.get(trade_id).unwrap().held(), 3);
    assert_eq!(state_of(&trade.desk, trade_id), TradeState::Open);
    trade
        .desk
        .step(ends(lost(77, Side::Buy, 3), ReportedStatus::Filled, 3));
    let step = trade.desk.step(entry(intent(10)));
    assert!(step.refused.is_some());
    // It comes back from the records as it was.
    trade.desk.restart();
    let ledger = &trade.desk.account.trades.ledger;
    assert_eq!(ledger.get(trade_id).unwrap().held(), 3);

    // The execution can be here before anybody knows of the order.
    let mut trade = Guarded::covered();
    trade.desk.step(heard_of(ExecutionReport {
        ids: lost(77, Side::Buy, 3).ids,
        ..fill(77, "X", 1, 160, 1)
    }));
    trade.does(told_of(lost(77, Side::Buy, 3)));
    let trade_id = it(&trade.desk).created().trade_id;
    let ledger = &trade.desk.account.trades.ledger;
    assert_eq!(ledger.get(trade_id).unwrap().held(), 1);
}

/// It stands in the way of no other sell: that one gets what is left.
#[test]
fn the_sell_of_a_trade_goes_beside_an_imported_one() {
    let mut trade = Guarded::obligated();
    trade.desk.syncs = true;
    trade.connection(ConnectionChange::Lost);
    trade.connection(ConnectionChange::SignedIn);
    trade.leaves();
    trade.does(holds(4));
    // The first list after the return shows it.
    let sells = trade.does(listed(vec![lost(77, Side::Sell, 1)]));
    assert!(sells.contains(&"sell 3 at 1.50".to_owned()), "{sells:?}");
    assert!(!it(&trade.desk).is_being_ended());
}

/// A sell takes its quantity out of every trade in its contract. It is cancelled when the sells are
/// too many together, and nothing else cancels it.
#[test]
fn a_sell_is_ended_only_when_there_are_too_many() {
    // The target is the older one, and it alone is within the long.
    let trade = beside(Side::Sell, 1);
    assert!(it(&trade.desk).is_being_ended());
    assert!(!trade.order(2).is_being_ended());

    // Beside nothing that sells there is room for both.
    let mut trade = Leaving::holding(4, 4);
    assert_eq!(trade.does(told_of(lost(77, Side::Sell, 3))).len(), 1);
    assert!(!it(&trade.desk).is_being_ended());
    assert_eq!(trade.waits(10_000 * MS), NOTHING);
    assert!(!it(&trade.desk).is_being_ended());
    trade.desk.restart();
    assert!(!it(&trade.desk).is_being_ended());
}

/// An exit ends it first, and then it sells everything (13 §1).
#[test]
fn an_exit_ends_an_imported_sell_first() {
    let mut trade = Leaving::holding(4, 4);
    trade.bids(50);
    trade.does(told_of(lost(77, Side::Sell, 3)));
    assert_eq!(trade.stops(), ["cancel 2 STOP_LADDER", "CLEARING RUNG0"]);
    trade.leaves();
    let report = lost(77, Side::Sell, 3);
    let left = trade.does(ends(report, ReportedStatus::Cancelled, 0));
    assert_eq!(left, ["sell 4 at 0.48", "RUNG0"]);
}

/// What it has sold was of a trade that nobody can name, so the owner is asked (13 §1).
#[test]
fn what_an_imported_sell_fills_waits_for_the_owner() {
    let mut trade = Leaving::holding(4, 4);
    trade.does(told_of(lost(77, Side::Sell, 3)));
    let sold = ExecutionReport {
        ids: lost(77, Side::Sell, 3).ids,
        ..fill(77, "X", -3, 160, 1)
    };
    trade.does(heard_of(sold));
    let first = trade.trade();
    let held = |trade: &Leaving| {
        let ledger = &trade.desk.account.trades.ledger;
        (
            ledger.get(first).unwrap().held(),
            ledger.long(&key_of(trade)),
        )
    };
    assert_eq!(held(&trade), (4, 1));
    trade.does(What::AssignSale {
        exec_key: key("X", 1),
        trade_id: first,
    });
    assert_eq!(held(&trade), (1, 1));
    trade.restarts();
    assert_eq!(held(&trade), (1, 1));
}

fn key_of(trade: &Leaving) -> ExposureKey {
    let share = trade.desk.account.trades.ledger.get(trade.trade());
    share.unwrap().id.exposure.clone()
}

/// An order without the mark is the owner's, also when an exit has to wait for its room.
#[test]
fn an_order_of_the_owner_is_never_imported() {
    let mut trade = Leaving::holding(4, 4);
    trade.does(told_of(owners("77", terms(Side::Sell, 1, 160))));
    trade.stops();
    let all = trade.desk.account.orders.all();
    assert_eq!(all.filter(|it| it.is_imported()).count(), 0);
}
