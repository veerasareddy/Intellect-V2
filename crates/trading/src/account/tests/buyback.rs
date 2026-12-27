//! The owner's buy that closes a short (13 §5c, 14 §7): one order for no more than the short.

use super::super::sell_bound::in_full;
use super::hold::OTHER_CONTRACT;
use super::ladder::Leaving;
use super::ledger::{SECOND, heard_of, told_of};
use super::others::owners;
use super::owner_exit::{flatten_of, refused};
use super::trade::{NOTHING, fill, holds, in_contract};
use super::*;

/// The second sell has ended with its 2, so 2 are sold too many and no order of the engine works.
fn short() -> Leaving {
    let mut trade = Leaving::short();
    trade.is_cancelled(3, 2);
    trade.held.clear();
    trade
}

/// The broker is asked, and says that it holds so many.
fn says(trade: &mut Leaving, qty: i64) -> Vec<String> {
    let exposure = exposure_of(trade);
    trade.desk.account.trades.ask_positions(&exposure);
    trade.does(What::Tick);
    // An answer to an older question, when there is one, says nothing.
    trade.does(holds(qty));
    trade.does(holds(qty))
}

/// The broker confirms the short.
fn confirmed() -> Leaving {
    let mut trade = short();
    says(&mut trade, -2);
    trade
}

fn at(trade: &Leaving, cents: i64) -> What {
    What::LimitExit {
        trade_id: trade.trade(),
        at: LimitAt::Price(px(cents)),
    }
}

/// The buy is order number 4, and its record waits to be durable.
fn ordered() -> Leaving {
    let mut trade = confirmed();
    let step = trade.desk.step(at(&trade, 50));
    assert_eq!(step.refused, None);
    trade.reads(&step);
    assert_eq!((trade.orders.len(), trade.held.len()), (4, 1));
    trade
}

fn works() -> Leaving {
    let mut trade = ordered();
    trade.arrives(4);
    trade
}

#[test]
fn the_owner_closes_a_short_with_one_buy_for_all_of_it() {
    let mut trade = ordered();
    let created = trade.order(4).created().clone();
    assert_eq!(created.terms, terms(Side::Buy, 2, 50));
    assert_eq!(
        created.purpose,
        OrderPurpose::Exit(OrderMark::OwnerLimitExit)
    );
    assert_eq!(created.trade_id, trade.trade());
    assert_eq!(created.reservation, usd(0));
    // It is no step of the ladder, and no protection.
    assert!(trade.desk.account.exit(trade.trade()).is_none());
    trade.arrives(4);
    assert_eq!(trade.waits(RUNG_TIME), NOTHING);
    trade.does(heard_of(fill(4, "B", 2, 50, 1)));
    let held = trade.desk.account.trades.ledger.held(&exposure_of(&trade));
    assert_eq!(held, Some(0));
}

/// What a flatten of all has left out is what was short then, whatever has become of it.
#[test]
fn a_short_that_was_bought_back_was_still_left_out_before() {
    let mut trade = ordered();
    trade.arrives(4);
    let left_out = |trade: &Leaving, at: i64| {
        let account = &trade.desk.account;
        let open = |_, _| Ok("20261112".parse().unwrap());
        account.left_out_at(TsNs(START + at), &open)
    };
    trade.desk.now = 5 * SECOND;
    let before = trade.desk.now;
    let now = left_out(&trade, before);
    let [(trade_id, Refusal::Because(reason))] = now.as_slice() else {
        panic!("{now:?}");
    };
    assert_eq!(*trade_id, trade.trade());
    assert_eq!(reason.code, ReasonCode::SellWouldExceedLong);
    assert_eq!(reason.evidence["asked_qty"], EvidenceValue::Integer(2));

    trade.desk.now += SECOND;
    trade.does(heard_of(fill(4, "B", 2, 50, trade.desk.now / SECOND)));
    assert_eq!(left_out(&trade, before).len(), 1);
    assert_eq!(left_out(&trade, trade.desk.now), []);
    // After the close there was nothing to sell.
    let closed = left_out(&ordered(), CLOSE);
    assert!(
        matches!(closed.as_slice(), [(_, Refusal::NoTrade(_))]),
        "{closed:?}"
    );
}

const RUNG_TIME: i64 = 10 * SECOND;

fn exposure_of(trade: &Leaving) -> ExposureKey {
    let share = trade.desk.account.trades.ledger.get(trade.trade());
    share.unwrap().id.exposure.clone()
}

/// The price is on the grid, and never above what the owner has said.
#[test]
fn the_price_of_the_buy_goes_down_to_the_grid() {
    let mut trade = confirmed();
    let what = What::LimitExit {
        trade_id: trade.trade(),
        at: LimitAt::Price(Px::from_micros(505_000)),
    };
    let step = trade.desk.step(what);
    trade.reads(&step);
    assert_eq!(trade.order(4).terms(), terms(Side::Buy, 2, 50));
    // Below the first step there is no price.
    let mut trade = confirmed();
    let what = What::LimitExit {
        trade_id: trade.trade(),
        at: LimitAt::Price(Px::from_micros(5_000)),
    };
    let reason = refused(&mut trade, what);
    assert_eq!(reason.code, ReasonCode::ProtectionStateUnknown);
}

/// The broker's word must be from after the last execution, and it must be a short.
#[test]
fn a_short_that_the_broker_does_not_confirm_is_not_bought_back() {
    let not_confirmed = |trade: &mut Leaving, broker: EvidenceValue| {
        let what = at(trade, 50);
        let reason = refused(trade, what);
        assert!(reason.fits_schema(), "{reason:?}");
        assert_eq!(reason.code, ReasonCode::BuybackShortNotConfirmed);
        assert_eq!(reason.evidence["short_qty"], EvidenceValue::Integer(2));
        assert_eq!(reason.evidence["broker_qty"], broker);
    };
    let mut trade = short();
    not_confirmed(&mut trade, EvidenceValue::Absent);
    says(&mut trade, 0);
    not_confirmed(&mut trade, EvidenceValue::Integer(0));

    // Fewer at the broker: no more than those.
    let mut fewer = short();
    says(&mut fewer, -1);
    let what = at(&fewer, 50);
    fewer.does(what);
    assert_eq!(fewer.order(4).terms().qty.get(), 1);
    // More at the broker: no more than the trade is short of.
    let mut more = short();
    says(&mut more, -5);
    let what = at(&more, 50);
    more.does(what);
    assert_eq!(more.order(4).terms().qty.get(), 2);
}

/// Nothing leaves while the venue is away.
#[test]
fn without_the_venue_nothing_is_bought_back() {
    let mut trade = confirmed();
    trade.connection(ConnectionChange::Lost);
    let what = at(&trade, 50);
    assert_eq!(refused(&mut trade, what).code, ReasonCode::VenueNotReady);
}

/// Two buys together could buy more than the short, whoever has sent the other one.
#[test]
fn another_buy_that_can_fill_holds_it_back() {
    let competes = |trade: &mut Leaving| {
        let what = at(trade, 60);
        let reason = refused(trade, what);
        assert!(reason.fits_schema(), "{reason:?}");
        assert_eq!(reason.code, ReasonCode::BuybackCompetingOrder);
        reason.evidence["order"].clone()
    };
    let mut trade = works();
    let own = trade.order(4).created().order_id;
    let name = competes(&mut trade);
    assert_eq!(name, EvidenceValue::Text(in_full(own)));
    // A new price is a cancel and then a new buy.
    let change = What::Change {
        order_id: own,
        qty: 2.try_into().unwrap(),
        price: OrderPrice::Limit(px(60)),
    };
    let reason = refused(&mut trade, change);
    assert_eq!(reason.code, ReasonCode::BuybackCompetingOrder);
    // The owner can cancel it. After its end the next one goes.
    let cancel = What::Cancel {
        order_id: own,
        cause: CancelCause::Owner,
    };
    assert_eq!(trade.does(cancel), ["cancel 4 OWNER"]);
    trade.leaves();
    trade.is_cancelled(4, 0);

    let mut foreign = confirmed();
    foreign.does(told_of(owners("77", terms(Side::Buy, 1, 40))));
    competes(&mut foreign);
    // One on another contract, and a sell, are no such buy.
    let mut apart = confirmed();
    let mut other = owners("77", terms(Side::Buy, 1, 40));
    other.terms.as_mut().unwrap().contract = in_contract(OTHER_CONTRACT);
    apart.does(told_of(other));
    let what = at(&apart, 50);
    apart.does(what);
    assert_eq!(apart.orders.len(), 4);
}

/// Sells beside it are too many already, and that does not hold it back (13 §5c).
#[test]
fn the_quarantine_of_the_sells_does_not_hold_it_back() {
    let mut trade = confirmed();
    trade.does(told_of(owners("77", terms(Side::Sell, 3, 160))));
    assert!(
        trade
            .desk
            .account
            .bound()
            .overlap(&exposure_of(&trade))
            .is_some()
    );
    let what = at(&trade, 50);
    trade.does(what);
    assert_eq!(trade.orders.len(), 4);
    trade.held.drain(..trade.held.len() - 1);
    assert_eq!(trade.leaves(), NOTHING);
}

/// The short has become smaller before it left.
#[test]
fn it_does_not_leave_for_more_than_the_short() {
    let mut trade = ordered();
    let record = trade.held[0];
    // The entry fills once more, late.
    trade.does(heard_of(fill(1, "L", 1, 120, 1)));
    let left = trade.desk.step(What::Release(record));
    assert!(left.commands.is_empty(), "{left:?}");
}

/// It is cancelled at once when it could buy more than the short.
#[test]
fn it_ends_at_once_when_the_short_becomes_smaller() {
    let mut trade = works();
    let late = trade.does(heard_of(fill(1, "L", 1, 120, 1)));
    assert_eq!(late, ["cancel 4 EXCESS_RULE"]);

    // The owner has bought one at the broker, and only the position says so.
    let mut trade = works();
    assert_eq!(says(&mut trade, -1), NOTHING);
    let wanted = trade.order(4).is_being_ended();
    assert!(wanted);

    // Its own fill makes both smaller.
    let mut trade = works();
    assert_eq!(trade.does(heard_of(fill(4, "B", 1, 50, 1))), NOTHING);
}

/// It fills although its cancel is on its way, and the account is long: that is protected.
#[test]
fn what_it_buys_too_many_is_protected() {
    let mut trade = works();
    trade.does(heard_of(fill(1, "L", 1, 120, 1)));
    trade.leaves();
    let bought = trade.does(heard_of(fill(4, "B", 2, 50, 1)));
    assert_eq!(bought.len(), 1, "{bought:?}");
    assert!(bought[0].starts_with("sell 1 at "), "{bought:?}");
}

/// After a restart one that works goes on, and one without an order is dropped.
#[test]
fn a_restart_takes_over_only_one_that_works() {
    let mut trade = works();
    trade.restarts();
    assert!(!trade.order(4).has_ended());
    // It is no exit that is taken up again.
    assert!(trade.desk.account.exit(trade.trade()).is_none());

    let mut trade = confirmed();
    trade.restarts();
    trade.waits(SECOND);
    assert_eq!(trade.orders.len(), 3);
}

#[test]
fn a_flatten_closes_no_short() {
    let mut trade = confirmed();
    let what = flatten_of(trade.trade());
    let reason = refused(&mut trade, what);
    assert_eq!(reason.code, ReasonCode::SellWouldExceedLong);
}
