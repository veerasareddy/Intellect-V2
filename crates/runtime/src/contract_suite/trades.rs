//! The operations on the trades (19 §4, §5), on an engine that has none: a normal start has no broker
//! in this build. What they say of a trade is tested on a played day in `player/tests/trades`.

use super::{
    EXPIRY, Failure, Page, Transport, is_event, is_invalid_shape, is_not_logged_in, same,
    subscribe, unknown,
};
use serde_json::{Value, json};

/// No trade and no receipt has it.
pub(super) const NOBODY: &str = "019b76da-a87b-7f5a-875c-0000000000ff";

/// The answer without a trade, and nothing for a locked app.
pub(super) fn is_empty<T: Transport>(
    test: &str,
    operation: &str,
    expected: Value,
) -> Result<(), Failure> {
    let mut page = Page::<T>::open(test)?;
    same(&page.request(operation, json!({}))?, expected)?;
    is_invalid_shape(&page.request(operation, json!({"more": 1}))?, "request")?;
    page.logout(1)?;
    is_not_logged_in(&page.request(operation, json!({}))?, operation)
}

/// It is asked with an id that nothing has.
pub(super) fn is_not_there<T: Transport>(
    test: &str,
    operation: &str,
    [field, kind]: [&str; 2],
) -> Result<(), Failure> {
    let mut page = Page::<T>::open(test)?;
    same(
        &page.request(operation, json!({field: NOBODY}))?,
        unknown(kind, NOBODY),
    )?;
    for wrong in [json!({}), json!({field: "1"})] {
        is_invalid_shape(&page.request(operation, wrong)?, "request")?;
    }
    page.logout(1)?;
    is_not_logged_in(&page.request(operation, json!({field: NOBODY}))?, operation)
}

pub(super) fn is_silent<T: Transport>(
    test: &str,
    topic: &str,
    expected: Value,
) -> Result<(), Failure> {
    let mut page = Page::<T>::open(test)?;
    page.done(subscribe(&[topic]))?;
    is_event(&page.next_event()?, topic, "snapshot", 0, expected.clone())?;
    page.done(json!({"op": "resync", "topic": topic}))?;
    is_event(&page.next_event()?, topic, "snapshot", 0, expected)?;
    page.done(json!({"op": "unsubscribe", "topics": [topic]}))?;
    page.is_not_subscribed(topic)?;
    page.logout(1)?;
    is_not_logged_in(&page.call(subscribe(&[topic]))?, "subscribe")
}

fn no_positions() -> Value {
    let zero = json!({"amount": "0.00", "currency": "USD"});
    let totals = json!({
        "positions": 0,
        "working_orders": 0,
        "contracts": 0,
        "covered": 0,
        "cost": zero,
        "value": zero,
        "net_pnl": zero,
        "if_targets_fill": zero,
        "max_loss": zero,
        "reward_to_risk": null,
    });
    json!({
        "positions": [],
        "totals": {"real": totals, "dry_run": totals},
        "unassigned": [],
    })
}

pub fn t_api_037_positions_list<T: Transport>() -> Result<(), Failure> {
    is_empty::<T>("t-api-037", "positions.list", no_positions())
}

pub fn t_api_042_trades_list<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-042")?;
    let every = json!({
        "day": EXPIRY,
        "book": "DRY",
        "side": "CALL",
        "strategy": "spx_oss_2m",
        "scanner": "spx_oss_call_2m",
        "result": "WIN",
        "before": NOBODY,
    });
    for request in [json!({}), every] {
        same(
            &page.request("trades.list", request)?,
            json!({"trades": [], "more": false}),
        )?;
    }
    for wrong in [
        json!({"day": "20270230"}),
        json!({"day": "2027-03-10"}),
        json!({"book": "REAL"}),
        json!({"result": "GOOD"}),
        json!({"before": 7}),
        json!({"more": 1}),
    ] {
        is_invalid_shape(&page.request("trades.list", wrong)?, "request")?;
    }
    page.logout(1)?;
    is_not_logged_in(&page.request("trades.list", json!({}))?, "trades.list")
}

pub fn t_api_043_trades_get<T: Transport>() -> Result<(), Failure> {
    is_not_there::<T>("t-api-043", "trades.get", ["trade_id", "trade"])
}

pub fn t_api_044_trades_timeline<T: Transport>() -> Result<(), Failure> {
    is_not_there::<T>("t-api-044", "trades.timeline", ["trade_id", "trade"])
}

pub fn t_api_115_trades_study<T: Transport>() -> Result<(), Failure> {
    is_not_there::<T>("t-api-115", "trades.study", ["trade_id", "trade"])
}

pub fn t_api_045_receipts_get<T: Transport>() -> Result<(), Failure> {
    is_not_there::<T>("t-api-045", "receipts.get", ["receipt_id", "receipt"])
}

pub fn t_api_046_portfolio_summary<T: Transport>() -> Result<(), Failure> {
    let card = |venue: &str| json!({"venue": venue, "account": null});
    let cards = json!({"cards": [card("ibkr"), card("tastytrade")]});
    is_empty::<T>("t-api-046", "portfolio.summary", cards)
}

pub fn t_api_150_topic_orders<T: Transport>() -> Result<(), Failure> {
    is_silent::<T>("t-api-150", "orders", json!({"orders": []}))
}

pub fn t_api_151_topic_positions<T: Transport>() -> Result<(), Failure> {
    is_silent::<T>("t-api-151", "positions", no_positions())
}

pub fn t_api_153_topic_protection<T: Transport>() -> Result<(), Failure> {
    is_silent::<T>("t-api-153", "protection", json!({"protections": []}))
}

pub fn t_api_154_topic_trades<T: Transport>() -> Result<(), Failure> {
    is_silent::<T>("t-api-154", "trades", json!({"trades": [], "more": false}))
}

pub fn t_api_155_topic_receipts<T: Transport>() -> Result<(), Failure> {
    is_silent::<T>("t-api-155", "receipts", json!({"receipts": []}))
}
