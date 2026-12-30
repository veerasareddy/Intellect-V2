use super::*;
use crate::read::trades::tests::{account, check, json, paper, usd, usd_text};
use crate::types::market::InstrumentFeed;
use crate::types::system::VenueAccount;
use intellect_core::trading_types::VenueState;
use serde_json::{Value, json};

const OWNER: LossLimits = LossLimits {
    owner: Money::from_micros(1_000_000_000, CurrencyCode::Usd),
    account: Money::from_micros(0, CurrencyCode::Usd),
};

fn loss(is_dry: bool, cents: Option<i128>) -> CountedLoss {
    CountedLoss {
        environment: Environment::Paper,
        is_dry,
        loss: cents.map(usd),
        accounts: vec![(paper(), cents.map(usd))],
    }
}

/// 30 §4: the figure of the RiskAuthority beside the limits, for each book by itself.
#[test]
fn t_api_185_the_loss_of_each_book_stands_beside_the_limits() {
    let mut live = loss(false, Some(99_900));
    live.environment = Environment::Live;
    let losses = [live, loss(false, Some(25_050)), loss(true, None)];
    let found = json(risk(&losses, Environment::Paper, OWNER));
    check(
        &found,
        &[
            ("/real/loss", usd_text("250.50")),
            ("/real/limit", usd_text("1000.00")),
            ("/real/used_pct", json!("0.2505")),
            ("/real/accounts/0/account", json(Masked(paper()))),
            ("/real/accounts/0/loss", usd_text("250.50")),
            // Zero is no limit.
            ("/real/accounts/0/limit", Value::Null),
            ("/dry_run/loss", Value::Null),
            ("/dry_run/used_pct", Value::Null),
            ("/dry_run/accounts/0/loss", Value::Null),
        ],
    );
    let other = LossLimits {
        owner: usd(0),
        account: usd(40_000),
    };
    let found = json(risk(&losses, Environment::Paper, other));
    check(
        &found,
        &[
            ("/real/used_pct", Value::Null),
            ("/real/limit", usd_text("0.00")),
            ("/real/accounts/0/limit", usd_text("400.00")),
        ],
    );
    let found = json(risk(&[], Environment::Paper, OWNER));
    check(
        &found,
        &[
            ("/real/loss", usd_text("0.00")),
            ("/real/accounts", json!([])),
        ],
    );
}

#[test]
fn t_api_130_a_capital_that_nobody_knows_says_why() {
    let reason = Reason::new(ReasonCode::NoEquity, []);
    let tasty = account("tastytrade:paper:5WT00001");
    let view = AccountView {
        capitals: vec![
            (account("ibkr:live:U1234567"), Ok(usd(100))),
            (paper(), Ok(usd(500_000))),
            (tasty.clone(), Err(reason)),
        ],
        ..AccountView::default()
    };
    let values = BTreeMap::from([("risk.max_open_positions".to_owned(), SettingValue::Int(5))]);
    let settings = json(risk_settings(
        values.clone(),
        Some(&view),
        Environment::Paper,
    ));
    check(
        &settings,
        &[
            ("/values/risk.max_open_positions", json!(5)),
            ("/accounts/0/account", json(Masked(paper()))),
            ("/accounts/0/risk_capital/value", usd_text("5000.00")),
            ("/accounts/1/account", json(Masked(tasty))),
            (
                "/accounts/1/risk_capital/unknown/reason_code",
                json!("NO_EQUITY"),
            ),
        ],
    );
    assert_eq!(settings["accounts"].as_array().unwrap().len(), 2);
    let settings = json(risk_settings(values, None, Environment::Paper));
    assert_eq!(settings["accounts"], json!([]));
}

/// REQ-UI-060: a broker that is not linked is a fact and no fault.
#[test]
fn t_api_013_no_broker_is_linked() {
    let venue = |id: &str| json!({"id": id, "state": null, "accounts": []});
    let expected = json!({"venues": [venue("ibkr"), venue("tastytrade")]});
    assert_eq!(json(venues(None)), expected);
}

/// The state is the one the core has heard. An account of another venue is not one of it.
#[test]
fn t_api_013_the_venue_of_a_played_session_has_its_own_accounts() {
    let sim = account("sim:paper:RUN1");
    let view = AccountView {
        venue: Some((VenueId::Sim, VenueState::Down)),
        accounts: vec![paper(), sim.clone()],
        ..AccountView::default()
    };
    let shown = json(venues(Some(&view)));
    assert_eq!(shown["venues"].as_array().unwrap().len(), 3);
    let accounts = [VenueAccount::from(sim)];
    assert_eq!(
        shown["venues"][2],
        json!({"id": "sim", "state": "DOWN", "accounts": accounts})
    );
}

fn history(symbol: InstrumentId, ready: Option<&str>, entries_open: bool) -> InstrumentReadiness {
    InstrumentReadiness {
        symbol: Text(symbol),
        ready_pct: ready.map(|pct| Text(pct.parse().unwrap())),
        gate_pct: Text("1".parse().unwrap()),
        entries_open,
        complete: 0,
        fillable: 0,
        filling: Vec::new(),
        gapped: Vec::new(),
        listed_late: Vec::new(),
        vendor_unavailable: Vec::new(),
        unfilled: Vec::new(),
        quiet: Vec::new(),
        oldest_incomplete: None,
        source: None,
        last_topup: None,
        next_topup: None,
        vog_ready: 0,
        vog_min_bars: 0,
        moxy_ready: 0,
        moxy_min_bars: 0,
        full_history: 0,
        window_sessions: 0,
    }
}

/// What a new trade needs. VIX is no part of it, because nothing is traded on it.
#[test]
fn t_api_061_each_light_is_ready_or_says_what_is_missing() {
    use FeedQuality::{Live, Stale, Warming};
    use InstrumentId::{Qqq, Spx, Spy, Vix};
    let feed = |(instrument, quality)| InstrumentFeed {
        symbol: Text(instrument),
        quality: Word(quality),
    };
    let feeds = [(Spx, Live), (Spy, Stale), (Qqq, Warming), (Vix, Stale)].map(feed);
    let feeds = FeedHealth {
        instruments: feeds.into(),
    };
    let history = HistoryReadiness {
        instruments: vec![
            history(Spx, Some("1"), true),
            history(Spy, Some("0.95"), false),
            history(Qqq, None, false),
        ],
    };
    let lights = json(readiness(&feeds, &history));
    let of = |light: &Value| {
        let missing = &light["missing"];
        let words = missing["message"]
            .as_str()
            .map(|it| it.split('.').next().unwrap());
        let code = missing["reason_code"].clone();
        (
            light["item"].clone(),
            light["id"].clone(),
            code,
            json!(words),
        )
    };
    let found: Vec<_> = lights.as_array().unwrap().iter().map(of).collect();
    let ready = |item: &str, id: Value| (json!(item), id, Value::Null, Value::Null);
    let stale = |id: &str, feed: &str| {
        let words = format!("The market data of {id} is not live: it is {feed}");
        (json!("FEED"), json!(id), json!("FEED_STALE"), json!(words))
    };
    let short = |id: &str| {
        let words = format!(
            "The price history of the options of {id} is not complete enough for a new trade"
        );
        (
            json!("OPTION_HISTORY"),
            json!(id),
            json!("HISTORY_NOT_READY"),
            json!(words),
        )
    };
    let expected = [
        ready("ENGINE", Value::Null),
        ready("FEED", json!("SPX")),
        stale("SPY", "STALE"),
        stale("QQQ", "WARMING"),
        ready("OPTION_HISTORY", json!("SPX")),
        short("SPY"),
        short("QQQ"),
    ];
    assert_eq!(found, expected);
}

/// T-A-018: every refusal has all the evidence of its code.
#[test]
fn t_a_018_the_history_that_is_not_ready_fits_its_schema() {
    for ready in [
        EvidenceValue::Absent,
        EvidenceValue::Percent(Pct::from_micros(5)),
    ] {
        let evidence = [
            ("instrument", EvidenceValue::Text("SPX".to_owned())),
            ("ready_pct", ready),
            ("gate_pct", EvidenceValue::Percent(Pct::from_micros(9))),
        ];
        assert!(Reason::new(ReasonCode::HistoryNotReady, evidence).fits_schema());
    }
}
