use super::*;
use crate::market_loop::books::tests::{Held, contract, history};
use crate::market_loop::chart::tests::{self as charts, before};
use crate::market_loop::tests::at;
use intellect_core::market_types::{FeedEvent, QuoteSide, SideChange};
use serde_json::{Value, json};

const EXPIRY: &str = "20270310";

/// The topics of the prices do not depend on it.
const NORMAL: PlayerState = PlayerState {
    loaded: None,
    not_loaded: None,
};

fn spx() -> Topic {
    Topic::Quotes("SPX".to_owned())
}

fn chain() -> Topic {
    Topic::Chain("SPX".to_owned(), EXPIRY.parse().unwrap())
}

fn subscribed(topics: &mut Topics, topic: Topic, held: &Held, now: TsNs) -> Subscription {
    let (registry, books) = (&held.books.registry, Some(&held.books));
    let subscription = topics.subscribe(topic, registry, books, &NORMAL, now);
    subscription.unwrap()
}

/// The messages that wait for a subscriber.
fn taken(subscription: &Subscription) -> Vec<Value> {
    let messages = subscription.messages.try_iter();
    messages
        .map(|message| serde_json::from_str(&message).unwrap())
        .collect()
}

/// The data of the only message that waits.
fn only(subscription: &Subscription) -> Value {
    let mut messages = taken(subscription);
    assert_eq!(messages.len(), 1, "{messages:?}");
    messages.remove(0)["data"].take()
}

/// The day before closed at 5940, SPX is 5990 since 09:29:00 and the options quote since then.
#[test]
fn t_api_147_a_quote_has_the_change_of_the_day_and_what_its_options_say_of_it() {
    let mut held = Held::new();
    held.takes("@09:29\n00 bars SPX 1d TRADE -1/09:30 0/09:29\n- -1/09:30 5900/5950/5890/5940");
    held.takes("@09:29\n03 5990C 4.10x1 4.30x1\n03 5990P 3.00x1 3.20x1");
    let mut topics = Topics::default();
    let now = at(9, 29, 4);
    held.waits(now);
    let subscription = subscribed(&mut topics, spx(), &held, now);
    let quote = |age_ms: u64, implied: Value| {
        json!({
            "symbol": "SPX",
            "last": "5990.00",
            "change": "50.00",
            // 50 of 5940, as a share of 1.
            "change_pct": "0.008418",
            "quality": "LIVE",
            "age_ms": age_ms,
            "implied": implied,
        })
    };
    // SPX is three seconds behind: 5990 + 4.20 − 3.10.
    let snapshot = taken(&subscription).remove(0);
    assert_eq!(snapshot["topic"], "quotes:SPX");
    assert_eq!(
        (&snapshot["kind"], &snapshot["seq"]),
        (&json!("snapshot"), &json!(0))
    );
    assert_eq!(snapshot["ts_ns"], now.0);
    assert_eq!(snapshot["data"], quote(4_000, json!("5991.10")));
    // Its age alone is no news.
    let limit = at(9, 29, 5);
    held.waits(limit);
    topics.publish(Some(&held.books), &NORMAL, limit);
    assert_eq!(taken(&subscription), [] as [Value; 0]);
    // Now the two quotes are too old to stand in for a price, and that is news.
    let past = TsNs(limit.0 + 1);
    held.waits(past);
    topics.publish(Some(&held.books), &NORMAL, past);
    let delta = taken(&subscription).remove(0);
    assert_eq!(
        (&delta["kind"], &delta["seq"]),
        (&json!("delta"), &json!(1))
    );
    assert_eq!(delta["data"], quote(5_000, Value::Null));
}

/// Nothing is made up for what has not come.
#[test]
fn t_api_147_a_quote_without_the_day_before_has_no_change() {
    let held = Held::new();
    let quote = QuoteShown::of(Some(&held.books), InstrumentId::Vix);
    let nothing = json!({
        "symbol": "VIX",
        "last": "16.00",
        "change": null,
        "change_pct": null,
        "quality": "LIVE",
        "age_ms": 0,
        "implied": null,
    });
    assert_eq!(json!(quote.message(at(9, 29, 0))), nothing);
    let down = json!({
        "symbol": "SPY",
        "last": null,
        "change": null,
        "change_pct": null,
        "quality": "DOWN",
        "age_ms": null,
        "implied": null,
    });
    for books in [None, Some(&held.books)] {
        let quote = QuoteShown::of(books, InstrumentId::Spy);
        assert_eq!(json!(quote.message(at(9, 29, 0))), down);
    }
}

/// A provider also lists what expires later. The nearest expiry says what the instrument is worth.
#[test]
fn t_api_022_each_expiry_has_a_chain_of_its_own() {
    let mut held = Held::new();
    let expiries = [EXPIRY, "20270311"];
    let contracts = |expiry: &str| {
        let sides = ["C", "P"].map(|right| format!("SPXW:SPX:{expiry}:5990:{right}"));
        sides.map(|it| it.parse::<ContractId>().unwrap())
    };
    let listed = FeedEvent::Chain {
        underlying: UnderlyingId::Spx,
        contracts: expiries.iter().flat_map(|it| contracts(it)).collect(),
    };
    held.takes_event(listed, at(9, 29, 1));
    held.takes("@09:29\n03 5990C 4.10x1 4.30x1\n03 5990P 3.00x1 3.20x1");
    let books = Some(&held.books);
    let of_spx = super::expiries(books, UnderlyingId::Spx);
    assert!(of_spx.iter().map(ExpiryDate::to_string).eq(expiries));
    for expiry in expiries {
        let chain = ChainShown::asked(books, UnderlyingId::Spx, expiry.parse().unwrap());
        let strikes = json!(chain.unwrap().message(at(9, 29, 3)))["strikes"].take();
        assert_eq!(strikes.as_array().unwrap().len(), 1, "{strikes}");
        let [call, put] = contracts(expiry).map(|it| it.to_string());
        assert_eq!(strikes[0]["call"]["contract_id"], call);
        assert_eq!(strikes[0]["put"]["contract_id"], put);
    }
    let quote = QuoteShown::of(books, InstrumentId::Spx);
    assert_eq!(quote.implied, Some("5991.10".parse().unwrap()));
}

fn nothing_of(contract_id: &ContractId) -> Value {
    json!({
        "contract_id": contract_id.to_string(),
        "bid": null,
        "ask": null,
        "mid": null,
        "delta": null,
        "gamma": null,
        "theta": null,
        "vega": null,
        "iv": null,
        "age_ms": null,
        "moxy": null,
    })
}

#[test]
fn t_api_148_a_chain_has_what_came_for_each_option_and_a_delta_what_changed() {
    let mut held = Held::new();
    held.takes(&history());
    held.takes("@09:29\n01 5990C greeks 0.5012 0.0101 -4.20 0.91 0.1520\n02 SPX 5992");
    let mut topics = Topics::default();
    let now = at(9, 29, 3);
    held.waits(now);
    let subscription = subscribed(&mut topics, chain(), &held, now);
    let call = json!({
        "contract_id": "SPXW:SPX:20270310:5990:C",
        "bid": "4.00",
        "ask": "4.20",
        "mid": "4.10",
        "delta": "0.5012",
        "gamma": "0.0101",
        "theta": "-4.20",
        "vega": "0.91",
        "iv": "0.152",
        "age_ms": 3_000,
        "moxy": "BULL",
    });
    let put = nothing_of(&contract("5990:P"));
    let shown = |greeks_age_ms: u64, strikes: Value| {
        json!({
            "symbol": "SPX",
            "expiry": EXPIRY,
            "spot": "5992.00",
            "atm_strike": "5990.00",
            "quality": "LIVE",
            "greeks_age_ms": greeks_age_ms,
            "strikes": strikes,
        })
    };
    let strikes = json!([{"strike": "5990.00", "call": call, "put": put}]);
    assert_eq!(only(&subscription), shown(2_000, strikes));

    // A strike more, and the first one stays as it was.
    let options = ["5990:C", "5990:P", "5995:C"].map(contract);
    let list = |contracts: &[ContractId]| FeedEvent::Chain {
        underlying: UnderlyingId::Spx,
        contracts: contracts.to_vec(),
    };
    held.takes_event(list(&options), now);
    topics.publish(Some(&held.books), &NORMAL, now);
    let more = nothing_of(&options[2]);
    let strikes = json!([{"strike": "5995.00", "call": more, "put": null}]);
    assert_eq!(only(&subscription), shown(2_000, strikes));

    // A strike that is not listed any more says so by having neither side.
    held.takes_event(list(&options[..2]), now);
    topics.publish(Some(&held.books), &NORMAL, now);
    let strikes = json!([{"strike": "5995.00", "call": null, "put": null}]);
    assert_eq!(only(&subscription), shown(2_000, strikes));

    // A quote is as old as its older side.
    held.takes("@09:29\n03 5990P 3.00x1 3.20x1");
    let side = QuoteSide {
        price: "3.10".parse().unwrap(),
        size: None,
    };
    let new_bid = FeedEvent::Quote {
        key: SeriesKey::Contract(options[1].clone()),
        bid: SideChange::Now {
            side,
            source_ts: None,
        },
        ask: SideChange::Unchanged,
    };
    held.takes_event(new_bid, at(9, 29, 4));
    let now = at(9, 29, 5);
    held.waits(now);
    topics.publish(Some(&held.books), &NORMAL, now);
    let data = only(&subscription);
    let strikes = data["strikes"].as_array().unwrap();
    assert_eq!(strikes.len(), 1);
    assert_eq!(strikes[0]["put"]["mid"], "3.15");
    assert_eq!(strikes[0]["put"]["age_ms"], 2_000);
    assert_eq!(strikes[0]["call"]["age_ms"], 5_000);
    topics.publish(Some(&held.books), &NORMAL, now);
    assert_eq!(taken(&subscription), [] as [Value; 0]);
}

/// The Greeks of the chain are as old as the oldest of them.
#[test]
fn t_api_022_the_age_of_the_greeks_is_that_of_the_oldest() {
    let mut held = Held::new();
    let greeks = "greeks 0.5 0.01 -4 0.9 0.15";
    held.takes(&format!("@09:29\n01 5990C {greeks}\n03 5990P {greeks}"));
    let expiry = EXPIRY.parse().unwrap();
    let chain = ChainShown::asked(Some(&held.books), UnderlyingId::Spx, expiry).unwrap();
    assert_eq!(chain.message(at(9, 29, 4)).greeks_age_ms, Some(3_000));
}

/// A topic that nobody listens to costs nothing: no message is made of it, so none is counted. Who
/// comes then gets what is true at that moment, and the count goes on.
#[test]
fn t_api_147_a_topic_without_a_subscriber_stands_still() {
    let mut held = Held::new();
    let mut topics = Topics::default();
    let price = |held: &mut Held, topics: &mut Topics, second: i64, price: u32| {
        held.takes(&format!("@09:29\n{second:02} SPX {price}"));
        topics.publish_quote(InstrumentId::Spx, &held.books, at(9, 29, second));
    };
    let subscribe = |held: &Held, topics: &mut Topics, second| {
        subscribed(topics, spx(), held, at(9, 29, second))
    };
    let seen = |subscription: &Subscription| {
        let steps = taken(subscription).into_iter().map(|message| {
            let price = message["data"]["last"].as_str().unwrap().to_owned();
            (message["seq"].as_u64().unwrap(), price)
        });
        steps.collect::<Vec<_>>()
    };
    let step = |seq, price: &str| (seq, price.to_owned());
    price(&mut held, &mut topics, 1, 5991);
    let first = subscribe(&held, &mut topics, 1);
    price(&mut held, &mut topics, 2, 5992);
    assert_eq!(seen(&first), [step(0, "5991.00"), step(1, "5992.00")]);
    topics.unsubscribe(0);
    price(&mut held, &mut topics, 3, 5993);
    price(&mut held, &mut topics, 4, 5994);
    let second = subscribe(&held, &mut topics, 4);
    price(&mut held, &mut topics, 5, 5995);
    assert_eq!(seen(&second), [step(1, "5994.00"), step(2, "5995.00")]);
    assert!(seen(&first).is_empty());
    // A new snapshot repeats what the last message showed, and nobody else gets it.
    assert!(topics.resync(1, at(9, 29, 5)) && !topics.resync(0, at(9, 29, 5)));
    assert_eq!(seen(&second), [step(2, "5995.00")]);
    // The price of another instrument is none of its business.
    held.takes("@09:29\n06 SPX 5996");
    topics.publish_quote(InstrumentId::Vix, &held.books, at(9, 29, 6));
    assert!(seen(&second).is_empty());
}

/// `market.quotes` and `market.feed_health` answer such an instrument too.
#[test]
fn t_api_147_an_instrument_without_a_feed_is_shown_as_down_and_goes_live_by_itself() {
    let mut held = Held::new();
    let mut topics = Topics::default();
    let topic = |of: &str| serde_json::from_value::<Topic>(json!(of)).unwrap();
    let now = at(9, 29, 0);
    let ids = ["SPY", "QQQ"];
    let open = ids.map(|id| subscribed(&mut topics, topic(&format!("quotes:{id}")), &held, now));
    let bars = subscribed(&mut topics, topic("bars:SPY:1m"), &held, now);
    for (id, subscription) in ids.iter().zip(&open) {
        let first = only(subscription);
        assert_eq!(
            (&first["symbol"], &first["quality"]),
            (&json!(id), &json!("DOWN"))
        );
        assert_eq!(
            (&first["last"], &first["age_ms"]),
            (&Value::Null, &Value::Null)
        );
    }
    assert_eq!(only(&bars)["bars"], json!([]));
    topics.publish(Some(&held.books), &NORMAL, now);
    assert!(open.iter().chain([&bars]).all(|it| taken(it).is_empty()));
    // The provider of a later run has SPY too.
    held = Held::of(vec![InstrumentId::Spy], at(9, 30, 0), false);
    held.takes("@09:30\n00 connected");
    let chain = FeedEvent::Chain {
        underlying: UnderlyingId::Spy,
        contracts: vec!["SPY:SPY:20270310:599:C".parse().unwrap()],
    };
    held.takes_event(chain, at(9, 30, 0));
    let price = FeedEvent::Last {
        key: SeriesKey::Instrument(InstrumentId::Spy),
        last: LastPrice {
            price: "599".parse().unwrap(),
            size: None,
            day_volume: None,
        },
        source_ts: None,
    };
    held.takes_event(price, at(9, 30, 1));
    topics.publish(Some(&held.books), &NORMAL, at(9, 30, 1));
    let delta = taken(&open[0]).remove(0);
    assert_eq!(
        (&delta["kind"], &delta["seq"]),
        (&json!("delta"), &json!(1))
    );
    assert_eq!(delta["data"]["quality"], "LIVE");
    assert_eq!(delta["data"]["last"], "599.00");
    assert!(taken(&open[1]).is_empty());
    // The first bars, and then the next one alone.
    for (minute, count) in [(30, 2), (32, 1)] {
        let (key, from) = (
            SeriesKey::Instrument(InstrumentId::Spy),
            before(1, 9, minute),
        );
        let new = charts::bars(from, 1, count, 599, None);
        held.answers(key, TimeFrame::Min1, from, new);
        topics.publish(Some(&held.books), &NORMAL, at(9, 30, 1));
        let delta = only(&bars);
        assert_eq!(
            delta["bars"].as_array().map(Vec::len),
            usize::try_from(count).ok()
        );
    }
}

/// While nobody knows what the provider lists, nothing is refused: a chain is down and has no rows.
/// As soon as the list is there, the topic goes on by itself, and one that has begun ends no more.
#[test]
fn a_chain_is_down_while_nobody_knows_its_list_and_goes_on_with_it() {
    let mut held = Held::new();
    let mut topics = Topics::default();
    let (now, down) = (at(9, 29, 0), json!("DOWN"));
    // There is no feed of SPY, and none of anything before the day is open.
    let registry = Arc::clone(&held.books.registry);
    let spy = Topic::Chain("SPY".to_owned(), EXPIRY.parse().unwrap());
    let spy = subscribed(&mut topics, spy, &held, now);
    let mut subscribe = |topic| topics.subscribe(topic, &registry, None, &NORMAL, now);
    let spx = subscribe(chain()).unwrap();
    let call = "SPXW:SPX:20270310:5990:C";
    let chart = Topic::Bars(call.to_owned(), TimeFrame::Min2);
    let chart = subscribe(chart).unwrap();
    for of in [&spy, &spx] {
        let data = only(of);
        assert_eq!((&data["quality"], &data["strikes"]), (&down, &json!([])));
        assert_eq!(data["spot"], Value::Null);
    }
    assert_eq!(only(&chart)["bars"], json!([]));
    held.takes(&history());
    topics.publish(Some(&held.books), &NORMAL, now);
    let data = only(&spx);
    assert_eq!(
        (&data["quality"], &data["spot"]),
        (&json!("LIVE"), &json!("5990.00"))
    );
    assert_eq!(data["strikes"].as_array().unwrap().len(), 1);
    assert!(!only(&chart)["bars"].as_array().unwrap().is_empty());
    assert!(taken(&spy).is_empty());

    // The gap takes the list. The strike leaves, and the price of the instrument with it.
    held.takes_event(FeedEvent::Gap, now);
    topics.publish(Some(&held.books), &NORMAL, now);
    let data = only(&spx);
    let left = json!([{"strike": "5990.00", "call": null, "put": null}]);
    assert_eq!((&data["quality"], &data["strikes"]), (&down, &left));
    assert_eq!(
        (&data["spot"], &data["atm_strike"]),
        (&Value::Null, &Value::Null)
    );
    for (topic, books) in [(chain(), Some(&held.books)), (chain(), None)] {
        let mut topics = Topics::default();
        let new = topics.subscribe(topic, &registry, books, &NORMAL, now);
        assert_eq!(only(&new.unwrap())["quality"], down);
    }

    // The new list has another day only. Who listened before can come back, and nobody else begins.
    let listed = FeedEvent::Chain {
        underlying: UnderlyingId::Spx,
        contracts: vec!["SPXW:SPX:20270311:5990:C".parse().unwrap()],
    };
    held.takes_event(listed, now);
    topics.unsubscribe(1);
    let again = subscribed(&mut topics, chain(), &held, now);
    assert_eq!(only(&again)["quality"], down);
    let books = Some(&held.books);
    let new = Topics::default().subscribe(chain(), &registry, books, &NORMAL, now);
    assert_eq!(json!(new.unwrap_err())["reason_code"], "UNKNOWN_ID");
}

#[test]
fn a_topic_is_only_for_what_this_run_serves() {
    let held = Held::new();
    let mut topics = Topics::default();
    let mut refused = |topic: &str| {
        let topic: Topic = serde_json::from_value(json!(topic)).unwrap();
        let (registry, books) = (&held.books.registry, Some(&held.books));
        let refusal = topics.subscribe(topic, registry, books, &NORMAL, at(9, 29, 0));
        let refusal = json!(refusal.err().unwrap());
        let evidence = &refusal["evidence"];
        let what = ["id", "value", "field"]
            .iter()
            .find_map(|it| evidence.get(it));
        let kind = evidence.get("kind").unwrap_or(&Value::Null);
        let parts = [&refusal["reason_code"], kind, what.unwrap()];
        parts.map(|it| it.as_str().unwrap_or_default().to_owned())
    };
    let (call, late) = ("SPXW:SPX:20270310:5990:C", "SPXW:SPX:20270311:5990:C");
    let cases = [
        ("config", ["UNKNOWN_ID", "topic", "config"]),
        ("events", ["UNKNOWN_ID", "topic", "events"]),
        ("quotes:ES", ["OUT_OF_SCOPE", "instrument", "ES"]),
        ("bars:ES:1m", ["OUT_OF_SCOPE", "instrument", "ES"]),
        (
            "bars:ES:ES:20270310:5990:C:2m",
            ["OUT_OF_SCOPE", "underlying", "ES"],
        ),
        ("bars:SPX:5990:2m", ["INVALID_SHAPE", "", "contract_id"]),
        (&format!("bars:{call}:1m"), ["INVALID_SHAPE", "", "tf"]),
        (&format!("bars:{late}:2m"), ["UNKNOWN_ID", "contract", late]),
        ("chain:SPX:20270311", ["UNKNOWN_ID", "expiry", "20270311"]),
        ("chain:VIX:20270310", ["OUT_OF_SCOPE", "underlying", "VIX"]),
    ];
    for (topic, expected) in cases {
        assert_eq!(refused(topic), expected, "{topic}");
    }
    // What was refused left nothing behind.
    assert!(topics.published.is_empty());
}
