//! The operations of the Dashboard, the statistics and the risk settings (19 §4, §5), on an engine
//! that has no trade, no broker and no market. What they say of a trade is tested on a played day in
//! `player/tests/trades`.

use super::trades::{is_empty, is_silent};
use super::{
    Failure, PASSWORD, Page, Transport, different, is_invalid_shape, is_not_logged_in, is_offered,
    list, part, same, subscribe,
};
use serde_json::{Value, json};
use std::thread;
use std::time::Duration;

const RISK: [&str; 11] = [
    "risk.capital_cap",
    "risk.fat_finger_pct",
    "risk.intent_ttl_ms",
    "risk.max_daily_loss_account",
    "risk.max_daily_loss_owner",
    "risk.max_open_positions",
    "risk.max_orders_per_second",
    "risk.max_position_cost_pct",
    "risk.max_qty_per_contract",
    "risk.per_trade_risk_pct",
    "risk.size_on_full_premium",
];

pub fn t_api_013_venues_list<T: Transport>() -> Result<(), Failure> {
    let venue = |id: &str| json!({"id": id, "state": null, "accounts": []});
    let brokers = json!({"venues": [venue("ibkr"), venue("tastytrade")]});
    is_empty::<T>("t-api-013", "venues.list", brokers.clone())?;

    // While a session is loaded the simulator is there too, and always `READY`.
    let mut page = Page::<T>::open("t-api-013-played")?;
    page.open_session()?;
    let account = json!({"account": "sim:paper:RUN1", "shown": "sim:paper:••••"});
    let sim = json!({"venues": [
        venue("ibkr"), venue("tastytrade"),
        {"id": "sim", "state": "READY", "accounts": [account]},
    ]});
    // The day stands still, and the simulator is `READY` all the same.
    let mut now = page.request("venues.list", json!({}))?;
    for _ in 0..1_000 {
        if part(&now, "/venues/2/id") == "sim" {
            break;
        }
        thread::sleep(Duration::from_millis(10));
        now = page.request("venues.list", json!({}))?;
    }
    same(&now, sim.clone())?;
    page.done(subscribe(&["events"]))?;
    page.control(1, json!({"action": "PLAY"}))?;
    same(&page.request("venues.list", json!({}))?, sim)?;
    // The way out asks first while the venue has not answered, and its record says when it has.
    let text =
        |name: &str, value: &str| json!({"name": name, "value": {"kind": "TEXT", "value": value}});
    let ready = json!([text("venue", "sim"), text("state", "READY")]);
    let is_ready = |event: &Value| {
        part(event, "/event") == "VenueStateChanged" && *part(event, "/facts") == ready
    };
    page.find(|event| {
        let data = part(event, "/data");
        is_ready(data) || list(part(data, "/events")).is_ok_and(|all| all.iter().any(is_ready))
    })?;
    page.done(json!({"op": "unsubscribe", "topics": ["events"]}))?;
    page.control(2, json!({"action": "LEAVE"}))?;
    is_offered(&page.login(3, PASSWORD)?, 3)?;
    same(&page.request("venues.list", json!({}))?, brokers)
}

pub fn t_api_047_portfolio_growth<T: Transport>() -> Result<(), Failure> {
    is_empty::<T>("t-api-047", "portfolio.growth", json!({"curves": []}))
}

pub fn t_api_057_stats_single<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-057")?;
    let bucket = |name: &str| json!({"bucket": name, "figures": null});
    let names = ["under_15", "15_to_20", "20_to_25", "from_25"];
    let nothing = json!({
        "provisional": 0, "other_currency": 0, "summary": null, "curve": [], "strategies": [],
        "scanners": [], "results": [], "exits": [], "sides": [], "entry_times": [],
        "vix": {"buckets": names.map(bucket), "without_reading": 0},
        "blocked": {"total": 0, "reasons": []},
        "execution": {"brokers": [], "fill_to_protection": null},
    });
    for request in [
        json!({"book": "PAPER", "days": null}),
        json!({"book": "LIVE", "days": 1}),
        json!({"book": "DRY", "days": 4_294_967_295_u32}),
    ] {
        same(&page.request("stats.single", request)?, nothing.clone())?;
    }
    for wrong in [
        json!({}),
        json!({"book": "ALL", "days": 1}),
        json!({"book": "DRY", "days": 0}),
        json!({"book": "DRY", "days": 1, "more": 1}),
    ] {
        is_invalid_shape(&page.request("stats.single", wrong)?, "request")?;
    }
    page.logout(1)?;
    let request = json!({"book": "DRY", "days": 1});
    is_not_logged_in(&page.request("stats.single", request)?, "stats.single")
}

/// Without a market every light but that of the engine says what is missing.
pub fn t_api_061_dashboard_summary<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-061")?;
    let found = page.request("dashboard.summary", json!({}))?;
    let zero = json!({"amount": "0.00", "currency": "USD"});
    let today = json!({
        "net_pnl": zero, "open_positions": 0, "protected_positions": 0, "working_orders": 0,
    });
    same(
        part(&found, "/today"),
        json!({"real": today, "dry_run": today}),
    )?;
    let mut lights = Vec::new();
    for light in list(part(&found, "/readiness"))? {
        let code = part(light, "/missing/reason_code").clone();
        lights.push(json!([part(light, "/item"), part(light, "/id"), code]));
    }
    let of = |item: &'static str, code: &'static str| {
        ["SPX", "SPY", "QQQ"].map(move |id| json!([item, id, code]))
    };
    let mut expected = vec![json!(["ENGINE", null, null])];
    expected.extend(of("FEED", "FEED_STALE"));
    expected.extend(of("OPTION_HISTORY", "HISTORY_NOT_READY"));
    same(&json!(lights), json!(expected))?;
    let wrong = json!({"more": 1});
    is_invalid_shape(&page.request("dashboard.summary", wrong)?, "request")?;
    page.logout(1)?;
    let found = page.request("dashboard.summary", json!({}))?;
    is_not_logged_in(&found, "dashboard.summary")
}

pub fn t_api_130_risk_settings<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-130")?;
    let found = page.request("risk.settings", json!({}))?;
    same(part(&found, "/accounts"), json!([]))?;
    let values = part(&found, "/values");
    let Some(values) = values.as_object() else {
        return Err(different("the values by their ids", values));
    };
    same(&json!(values.keys().collect::<Vec<_>>()), json!(RISK))?;
    let wrong = json!({"more": 1});
    is_invalid_shape(&page.request("risk.settings", wrong)?, "request")?;
    page.logout(1)?;
    is_not_logged_in(&page.request("risk.settings", json!({}))?, "risk.settings")
}

/// The limit is that of the settings.
pub fn t_api_185_topic_risk<T: Transport>() -> Result<(), Failure> {
    let limit = {
        let mut page = Page::<T>::open("t-api-185-limit")?;
        let found = page.request("risk.settings", json!({}))?;
        part(&found, "/values/risk.max_daily_loss_owner").clone()
    };
    let usd = |amount: Value| json!({"amount": amount, "currency": "USD"});
    let book = json!({
        "loss": usd(json!("0.00")), "limit": usd(limit), "used_pct": "0.00", "accounts": [],
    });
    let nothing = json!({"real": book, "dry_run": book});
    is_silent::<T>("t-api-185", "risk", nothing)
}
