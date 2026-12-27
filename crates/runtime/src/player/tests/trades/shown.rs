//! What the pages are told of the trade of the sample day (19 §4, §5), from its first order to its
//! final receipt. The figures are those of the story in `trades.rs`.

use super::*;
use crate::engine::tests::in_the_trades;
use crate::market_loop::tests::until;
use crate::trades::Newest;
use crate::trades::tests::{forget_the_view, sources};
use api::read::trades::AccountView;
use api::types::identity::Id;
use intellect_core::config::SettingValue;
use intellect_core::id::TradeId;
use intellect_core::num::Px;
use std::collections::BTreeSet;
use storage::read::Reader as Tables;

const MINUTE_MS: i64 = 60_000;
/// 11:45:00. The order to buy works.
const ENTERS: i64 = 136 * MINUTE_MS;
/// 11:47:00. It is filled.
const FILLED: i64 = 138 * MINUTE_MS;
/// 11:50:00. The trade holds its contract.
const HOLDS: i64 = 141 * MINUTE_MS;
/// 14:00:00, in nanoseconds. The trade has all bars of its study.
const WHOLE: i64 = 271 * MINUTE_MS * 1_000_000;
const TOPICS: [(Topic, &str, &str); 5] = [
    (Topic::Orders, "orders", "order_id"),
    (Topic::Positions, "positions", "trade_id"),
    (Topic::Protection, "protections", "trade_id"),
    (Topic::Trades, "trades", "trade_id"),
    (Topic::Receipts, "receipts", "trade_id"),
];

pub(super) fn ask(engine: &Engine, op: &str, request: Value) -> Value {
    send(engine, &call(op, request))
}

/// A page that listens to the five topics and puts each change into what it has.
struct Page {
    heard: Vec<(Subscription, u64, Value)>,
}

impl Page {
    fn open(engine: &Engine) -> Self {
        let heard = TOPICS.map(|(topic, ..)| {
            let heard = engine.subscribe(topic).unwrap();
            let first = heard.messages.recv_timeout(Duration::from_secs(10));
            let mut first: Value = serde_json::from_str(&first.unwrap()).unwrap();
            assert_eq!(first["kind"], "snapshot");
            (heard, first["seq"].as_u64().unwrap(), first["data"].take())
        });
        Self {
            heard: heard.into(),
        }
    }

    fn leaves(&self, engine: &Engine) {
        for (heard, ..) in &self.heard {
            engine.unsubscribe(heard.id).unwrap();
        }
    }

    /// Takes all that has come. How many messages that were.
    fn hears(&mut self) -> usize {
        let mut count = 0;
        for ((heard, seq, state), (_, list, key)) in self.heard.iter_mut().zip(TOPICS) {
            while let Ok(message) = heard.messages.try_recv() {
                let mut message: Value = serde_json::from_str(&message).unwrap();
                assert_eq!(message["kind"], "delta");
                *seq += 1;
                assert_eq!(message["seq"], *seq);
                count += 1;
                let mut data = message["data"].take();
                let all = state[list].as_array_mut().unwrap();
                let mut items = vec![data.clone()];
                if list == "positions" {
                    items = data["upsert"].as_array().unwrap().clone();
                    let gone = data["remove"].as_array().unwrap();
                    all.retain(|it| !gone.contains(&it[key]));
                }
                for item in items {
                    assert!(!all.contains(&item), "twice: {item}");
                    all.retain(|it| it[key] != item[key]);
                    all.push(item);
                }
                if list == "positions" {
                    state["totals"] = data["totals"].take();
                    state["unassigned"] = data["unassigned"].take();
                }
            }
        }
        count
    }

    /// The same without the order of the lists and the ages of the quotes.
    fn state(&self) -> Vec<Value> {
        let states = self.heard.iter().zip(TOPICS);
        let states = states.map(|((_, _, state), (_, list, key))| {
            let mut state = state.clone();
            let all = state[list].as_array_mut().unwrap();
            all.sort_by_key(|it| it[key].to_string());
            for item in all {
                if let Some(quote) = item.get_mut("quote") {
                    quote["age_ms"] = Value::Null;
                }
            }
            state
        });
        states.collect()
    }
}

/// Plays on to this moment in laps of a minute, and the page hears what each brought.
fn plays(
    engine: &Engine,
    clock: &VirtualClock,
    laps: std::ops::RangeInclusive<i64>,
    page: &mut Page,
) {
    in_the_market(engine, |market| market.drive(Drive::Play));
    for _ in laps {
        let (now, mono) = (clock.ts_ns().0, clock.mono_ns().0);
        let lap = MINUTE_MS * 1_000_000;
        clock.set(TsNs(now + lap), MonoNs(mono + lap));
        in_the_market(engine, |_| ());
        ask(engine, "positions.list", json!({}));
        page.hears();
    }
}

/// Waits until the commits have brought this.
pub(super) fn at_last(engine: &Engine, op: &str, is_there: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..1_000 {
        let found = ask(engine, op, json!({}));
        if is_there(&found) {
            return found;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("{op} never said it: {}", ask(engine, op, json!({})));
}

fn only<'a>(found: &'a Value, list: &str) -> &'a Value {
    let [one] = found[list].as_array().unwrap().as_slice() else {
        panic!("not one: {found}");
    };
    one
}

#[test]
fn t_api_151_the_trade_of_a_day_is_in_every_answer_and_every_topic() {
    let (temp, clock) = (Temp::new("trades-shown"), clock());
    let engine = loaded_with(&temp, &SAMPLE, &clock);
    let mut page = Page::open(&engine);
    assert_eq!(
        ask(&engine, "trades.list", json!({})),
        json!({"trades": [], "more": false})
    );
    let studio = engine.subscribe(Topic::Studio).unwrap();

    // The page leaves while the entry works. The next one comes after the fill, and hears nothing twice.
    plays(&engine, &clock, 1..=ENTERS / MINUTE_MS, &mut page);
    at_last(&engine, "trades.list", |it| it["trades"] != json!([]));
    page.hears();
    let entering = page.state();
    assert_eq!(only(&entering[3], "trades")["opened"], Value::Null);
    page.leaves(&engine);
    let nobody = ENTERS / MINUTE_MS + 1..=FILLED / MINUTE_MS;
    plays(&engine, &clock, nobody, &mut page);
    no_position_is_shown_before_the_core_knows_it(&engine);
    page = Page::open(&engine);

    // While it holds its contract.
    let laps = FILLED / MINUTE_MS + 1..=HOLDS / MINUTE_MS;
    plays(&engine, &clock, laps, &mut page);
    let held = at_last(&engine, "positions.list", |it| {
        it["positions"].as_array().is_some_and(|all| all.len() == 1)
    });
    let position = only(&held, "positions");
    assert_eq!(position["book"], "DRY");
    assert_eq!(position["side"], "LONG");
    assert_eq!(position["qty"], "1");
    assert_eq!(position["avg_cost"], "4.70");
    assert_eq!(position["cost"]["amount"], "470.00");
    assert_eq!(position["protection"]["state"], "COVERED");
    // What only the core knows is there too. By hand: the hard stop of the day shield is at 60 %,
    // 4.70 * 0.40 = 1.88, and its time stop comes 15 minutes after the fill at 11:45:57.
    let shield = &position["shield"];
    assert_eq!(
        (&shield["shield"], &shield["state"]),
        (&json!("DAY"), &json!("ARMED"))
    );
    assert_eq!(shield["hard_stop_px"], "1.88");
    assert_eq!(shield["next"]["due_in_s"], 657);
    let totals = &held["totals"];
    assert_eq!(totals["dry_run"]["positions"], 1);
    assert_eq!(totals["dry_run"]["cost"]["amount"], "470.00");
    assert_eq!(totals["real"]["positions"], 0);
    let open = ask(&engine, "trades.list", json!({}));
    assert_eq!(only(&open, "trades")["receipt"], Value::Null);
    the_dashboard_and_the_rail_count_the_same_loss(&engine);
    a_quote_grows_old_before_the_page(&engine, &mut page);
    page.leaves(&engine);
    a_new_day_begins_with_what_is_still_open(&engine);
    page = Page::open(&engine);

    // After its receipt.
    plays(
        &engine,
        &clock,
        HOLDS / MINUTE_MS + 1..=SETTLED / MINUTE_MS,
        &mut page,
    );
    let is_final = |it: &Value| it["trades"][0]["receipt"]["status"] == "FINAL";
    let trades = at_last(&engine, "trades.list", is_final);
    let trade = only(&trades, "trades");
    assert_eq!(
        (&trade["entry_px"], &trade["exit_px"]),
        (&json!("4.70"), &json!("5.90"))
    );
    assert_eq!(trade["net"]["amount"], "116.70211");
    assert_eq!(trade["return_on_premium_pct"], "0.2483");
    assert_eq!(
        (&trade["qty"], &trade["hold_s"]),
        (&json!("1"), &json!(585))
    );
    // From the signal at 11:44:00 to the fill at 11:45:57.
    let ms = trade["signal_to_fill_ms"].as_u64().unwrap();
    assert!((117_000..118_000).contains(&ms), "{ms}");
    assert_eq!(trade["origin"], "STRATEGY");

    // The page has heard every change once, and has what a new page gets.
    ask(&engine, "positions.list", json!({}));
    page.hears();
    let mut new = Page::open(&engine);
    assert_eq!(page.state(), new.state());
    assert_eq!((page.hears(), new.hears()), (0, 0));
    let [orders, positions, protections, ..] = &page.state()[..] else {
        panic!("not five");
    };
    assert_eq!(orders["orders"].as_array().unwrap().len(), 2);
    assert_eq!(positions["positions"], json!([]));
    let protection = only(protections, "protections");
    assert_eq!(
        (&protection["required"], &protection["state"]),
        (&json!("0"), &json!("NONE"))
    );

    // The Studio hears of its beginning and of its end.
    let mut counts = Vec::new();
    while let Ok(message) = studio.messages.recv_timeout(Duration::from_secs(3)) {
        let message: Value = serde_json::from_str(&message).unwrap();
        if message["kind"] == "delta" {
            counts.push(message["data"]["open_trades"].clone());
        }
    }
    assert_eq!(counts, [1, 0]);

    // The other answers about it, and the same again after a new start of the reader.
    let id = json!({"trade_id": trade["trade_id"]});
    assert_eq!(ask(&engine, "trades.get", id.clone()), *trade);
    let events = ask(&engine, "trades.timeline", id.clone());
    is_as_configured(trade, &events["config_receipt"]);
    let events = events["events"].as_array().unwrap();
    let mut times: Vec<_> = events.iter().map(|it| it["at"].as_str().unwrap()).collect();
    assert!(times.len() > 5);
    assert!(events.iter().any(|it| it["event"] == "ReceiptIssued"));
    let told = times.clone();
    times.sort_unstable();
    assert_eq!(times, told);
    let receipt = json!({"receipt_id": trade["receipt"]["receipt_id"]});
    let history = ask(&engine, "receipts.get", receipt);
    let revisions = history["revisions"].as_array().unwrap();
    let status = |it: &Value| (it["revision"].clone(), it["status"].clone());
    let two = [(json!(0), json!("PROVISIONAL")), (json!(1), json!("FINAL"))];
    assert_eq!(revisions.iter().map(status).collect::<Vec<_>>(), two);
    assert_eq!(revisions[1]["figures"]["net"]["amount"], "116.70211");
    for (request, count) in [
        (json!({"book": "DRY"}), 1),
        (json!({"book": "LIVE"}), 0),
        (json!({"day": "20270310"}), 1),
        (json!({"day": "20270309"}), 0),
        (json!({"result": "WIN"}), 1),
        (json!({"result": "LOSS"}), 0),
        (json!({"side": "CALL"}), 1),
        (json!({"side": "PUT"}), 0),
        (json!({"before": trade["trade_id"]}), 0),
    ] {
        let found = ask(&engine, "trades.list", request.clone());
        assert_eq!(
            found["trades"].as_array().map(Vec::len),
            Some(count),
            "{request}"
        );
    }
    is_studied(&engine, &clock, &temp, trade);
    // It names the panic of the market that the study needed.
    assert!(engine.shutdown().is_err());
}

/// A trade that ends by its settlement ends for every reader as one that was sold does: the pages
/// hear of it, its alerts name it by the id under which the pages know it, and the bars of its study
/// are kept.
#[test]
fn a_settled_trade_is_the_same_one_for_the_pages_the_alerts_and_its_window() {
    let temp = short::holds_to_settlement("settled");
    let clock = clock();
    let of_the_day = Day {
        text: short::held_day(&[(0, "5995.00"), (30, "6007.25")]),
        runs: PlayedWith::Own,
        ..SAMPLE
    };
    let engine = loaded_with(&temp, &of_the_day, &clock);
    let mut page = Page::open(&engine);
    let run = run_of(&temp);
    plays(&engine, &clock, 1..=20, &mut page);
    let is_final = |it: &Value| it["trades"][0]["receipt"]["status"] == "FINAL";
    let trades = at_last(&engine, "trades.list", is_final);
    let trade = only(&trades, "trades");
    page.hears();
    let [orders, positions, _, told, receipts] = &page.state()[..] else {
        panic!("not five");
    };
    assert_eq!(only(told, "trades"), trade);
    assert_eq!(positions["positions"], json!([]));
    assert_eq!(only(receipts, "receipts")["status"], "FINAL");
    // Bought at 3.50 and worth 7.25 a share at the end, less the fees of the entry.
    assert_eq!(trade["net"]["amount"].as_str().unwrap()[..3], *"373");
    let mut all = orders["orders"].as_array().unwrap().iter();
    let order = all.find(|it| it["role"] == "ENTRY").unwrap();

    alerts_are_written(&engine);
    let inbox = ask(&engine, "alerts.inbox", json!({"before": null}));
    let scope = |key: &str| {
        let mut all = inbox["alerts"].as_array().unwrap().iter();
        let found = all.find(|alert| alert["key"] == key);
        found.unwrap_or_else(|| panic!("no {key}: {inbox:#}"))["scope"].clone()
    };
    let of_the_trade = json!({"kind": "trade", "id": trade["trade_id"]});
    assert_eq!(scope("trade.cycle.provisional_close.v1"), of_the_trade);
    assert_eq!(scope("trade.cycle.finalized.v1"), of_the_trade);
    let of_the_order = json!({"kind": "order", "id": order["order_id"]});
    assert_eq!(scope("order.entry.filled.v1"), of_the_order);
    assert_eq!(order["trade_id"], trade["trade_id"]);

    let trade_id: Id<TradeId> = serde_json::from_value(trade["trade_id"].clone()).unwrap();
    until(|| {
        let mut tables = Tables::open(&run).unwrap();
        let moment = tables.moment().unwrap();
        moment.window(&trade_id.0).unwrap().is_some()
    });
    let study = ask(
        &engine,
        "trades.study",
        json!({"trade_id": trade["trade_id"]}),
    );
    assert_eq!(study["trade"], *trade);
    assert_eq!(study["fills"].as_array().unwrap().len(), 1);
    assert_ne!(study["charts"], Value::Null);
    engine.shutdown().unwrap();
}

/// "None" of a stop or an exit means that none is decided (19 §4), and never that nobody has said it.
fn no_position_is_shown_before_the_core_knows_it(engine: &Engine) {
    let is_held = |it: &Value| it["positions"].as_array().is_some_and(|all| all.len() == 1);
    let stop = |it: &Value| only(it, "positions")["shield"]["hard_stop_px"].clone();
    assert_eq!(stop(&at_last(engine, "positions.list", is_held)), "1.88");

    // The core is ahead of the tables: what it said last still counts.
    let ahead = AccountView {
        seq: u64::MAX,
        ..AccountView::default()
    };
    let said = Newest::default();
    said.put(Some(Arc::new(ahead)));
    let of_core = in_the_trades(engine, {
        let said = said.clone();
        move |trades| sources(trades).view.replace(said)
    });
    assert_eq!(stop(&ask(engine, "positions.list", json!({}))), "1.88");

    // The core has not said anything yet: the page is loading.
    said.put(None);
    in_the_trades(engine, forget_the_view);
    let refused = ask(engine, "positions.list", json!({}));
    assert_eq!(code(&refused), "PLATFORM_NOT_READY");
    let heard = engine.subscribe(Topic::Positions).unwrap();
    assert!(engine.resync(Some(heard.id)).is_ok());
    assert!(heard.messages.try_recv().is_err());
    let trades = ask(engine, "trades.list", json!({}));
    assert_eq!(only(&trades, "trades")["state"], "OPEN");

    in_the_trades(engine, |trades| sources(trades).view = of_core);
    assert_eq!(stop(&at_last(engine, "positions.list", is_held)), "1.88");
    let first: Value = serde_json::from_str(&heard.messages.try_recv().unwrap()).unwrap();
    assert_eq!(first["kind"], "snapshot");
    assert_eq!(stop(&first["data"]), "1.88");
    ask(engine, "positions.list", json!({}));
    assert!(heard.messages.try_recv().is_err());
    engine.unsubscribe(heard.id).unwrap();
}

/// By hand: it cost 470.00 and its fee, and a sale at the bid of 4.40 would bring 440.00. The
/// Dashboard has the result from the ledger, and the RiskAuthority the loss from its account.
fn the_dashboard_and_the_rail_count_the_same_loss(engine: &Engine) {
    let heard = engine.subscribe(Topic::Risk).unwrap();
    let risk: Value = serde_json::from_str(&heard.messages.try_recv().unwrap()).unwrap();
    assert_eq!(risk["kind"], "snapshot");
    let dry = &risk["data"]["dry_run"];
    let today = &ask(engine, "dashboard.summary", json!({}))["today"];
    let amount = |of: &Value| {
        of["amount"]
            .as_str()
            .unwrap()
            .parse::<Px>()
            .unwrap()
            .micros()
    };
    let lost = amount(&dry["loss"]);
    assert!(lost > 30_000_000, "{dry}");
    assert_eq!(amount(&today["dry_run"]["net_pnl"]), -lost);
    assert_eq!(dry["accounts"][0]["loss"], dry["loss"]);
    assert_eq!(risk["data"]["real"]["loss"]["amount"], "0.00");
    let of_day = |book: &str| {
        ["open_positions", "protected_positions", "working_orders"]
            .map(|field| today[book][field].as_u64().unwrap())
    };
    assert_eq!((of_day("dry_run"), of_day("real")), ([1, 1, 1], [0, 0, 0]));

    // Another limit is told at once, and the same one only once.
    let limit_is = |micros: i64| {
        let limit = Money::from_micros(micros.into(), CurrencyCode::Usd);
        in_the_trades(engine, move |trades| {
            let in_force = &sources(trades).in_force;
            in_force.set("risk.max_daily_loss_owner", SettingValue::Money(limit));
        });
    };
    limit_is(2 * lost);
    ask(engine, "positions.list", json!({}));
    let risk: Value = serde_json::from_str(&heard.messages.try_recv().unwrap()).unwrap();
    assert_eq!(risk["kind"], "delta");
    assert_eq!(risk["data"]["dry_run"]["used_pct"], "0.50");
    ask(engine, "positions.list", json!({}));
    assert!(heard.messages.try_recv().is_err());
    engine.unsubscribe(heard.id).unwrap();
    limit_is(amount(&dry["limit"]));
}

/// Nothing new comes, and the page still learns that the quote counts for nothing any more.
fn a_quote_grows_old_before_the_page(engine: &Engine, page: &mut Page) {
    page.hears();
    let time = in_the_trades(engine, |trades| Arc::clone(&sources(trades).clock));
    let mut after = |seconds: i64| {
        let later = VirtualClock::new(TsNs(time.ts_ns().0 + seconds * SECOND), time.mono_ns());
        in_the_trades(engine, |trades| sources(trades).clock = Arc::new(later));
        ask(engine, "positions.list", json!({}));
        let count = page.hears();
        // An order has nothing else that goes by the time.
        let (.., orders) = &page.heard[0];
        let orders = orders["orders"].as_array().unwrap();
        let (.., positions) = &page.heard[1];
        let shown = orders.iter().chain([only(positions, "positions")]);
        let ages: BTreeSet<_> = shown.map(|it| it["quote"]["age_ms"].as_u64()).collect();
        (count, Vec::from_iter(ages.into_iter().flatten()))
    };
    // It is three seconds old now, and the limit is two. The clock goes over the limit once more.
    let (count, ages) = after(-2);
    assert!(count > 0 && ages == [1_000], "{count}, {ages:?}");
    assert_eq!(after(-1).0, 0);
    let (count, ages) = after(0);
    assert!(count > 0 && ages == [3_000], "{count}, {ages:?}");
    assert_eq!(after(1).0, 0);
    in_the_trades(engine, |trades| sources(trades).clock = time);
}

/// Everybody begins anew with the open trade, and a delta says what differs from that.
fn a_new_day_begins_with_what_is_still_open(engine: &Engine) {
    let page = Page::open(engine);
    let hear = |kind: &str| {
        let mut all = Vec::new();
        for (heard, ..) in &page.heard {
            while let Ok(message) = heard.messages.try_recv() {
                let message: Value = serde_json::from_str(&message).unwrap();
                assert_eq!(message["kind"], kind, "{message}");
                all.push(message);
            }
        }
        all
    };
    let time = in_the_trades(engine, |trades| Arc::clone(&sources(trades).clock));
    let tomorrow = TsNs(time.ts_ns().0 + 24 * 3_600 * SECOND);
    let later = Arc::new(VirtualClock::new(tomorrow, time.mono_ns()));
    in_the_trades(engine, |trades| sources(trades).clock = later);
    ask(engine, "positions.list", json!({}));
    let first = hear("snapshot");
    let [orders, positions, protections, trades, receipts] = &first[..] else {
        panic!("{first:?}");
    };
    // The order that protects it still works, and the one that bought it is of the day before.
    assert_eq!(only(&orders["data"], "orders")["role"], "PROTECT");
    let position = only(&positions["data"], "positions");
    assert_eq!(position["shield"]["next"]["due_in_s"], 0);
    only(&protections["data"], "protections");
    only(&trades["data"], "trades");
    assert_eq!(receipts["data"]["receipts"], json!([]));

    // The core says the same again, of an earlier record.
    let of_core = in_the_trades(engine, |trades| {
        let of_core = sources(trades).view.clone().unwrap();
        let mut again = AccountView::clone(&of_core.get().unwrap());
        again.seq -= 1;
        let said = Newest::default();
        said.put(Some(Arc::new(again)));
        sources(trades).view.replace(said)
    });
    ask(engine, "positions.list", json!({}));
    assert_eq!(hear("delta"), [Value::Null; 0]);
    in_the_trades(engine, |trades| {
        sources(trades).view = of_core;
        sources(trades).clock = time;
    });
    page.leaves(engine);
}

/// T-STUDY-001 to T-STUDY-003.
fn is_studied(engine: &Engine, clock: &VirtualClock, temp: &Temp, trade: &Value) {
    let id = json!({"trade_id": trade["trade_id"]});
    let run = run_of(temp);
    let count = || Tables::open(&run).unwrap().records_after(0).unwrap().len();
    let before = count();
    let study = ask(engine, "trades.study", id.clone());
    assert_eq!(study, ask(engine, "trades.study", id.clone()));
    assert_eq!(count(), before, "a study writes nothing");
    assert_eq!(study["trade"], *trade);
    let words = ["currency", "time_zone", "trigger"].map(|name| study[name].as_str().unwrap());
    assert_eq!(words, ["USD", "America/New_York", "EMA crosses EMA"]);
    let fills = study["fills"].as_array().unwrap();
    let shown = |it: &Value| [it["side"].clone(), it["px"].clone(), it["qty"].clone()];
    assert_eq!(shown(&fills[0]), ["BUY", "4.70", "1"]);
    assert_eq!(shown(&fills[1]), ["SELL", "5.90", "1"]);
    // Each fill lies in the bar of its time, and the two not in one.
    let bars = study["charts"]["option"]["bars"].as_array().unwrap();
    // The bars of SPX are in the time of Chicago. 30 of them come before that of the first fill.
    assert_eq!(fills[0]["at"], "2027-03-10T11:45:57.000-05:00");
    assert_eq!(bars[30]["start"], "2027-03-10T10:44:00-06:00");
    assert_eq!(fills[1]["at"], "2027-03-10T11:55:42.000-05:00");
    assert_eq!(bars[35]["start"], "2027-03-10T10:54:00-06:00");
    assert_eq!(bars.len(), 36);
    // A line comes from these bars alone: the mean of 18 closes, by hand.
    let number = |it: &Value| it.as_str().unwrap().parse::<f64>().unwrap();
    let line = study["charts"]["option"]["sma_18"].as_array().unwrap();
    assert_eq!((line.len(), &line[16]), (bars.len(), &Value::Null));
    for at in [17, bars.len() - 1] {
        let closes = bars[at - 17..=at].iter().map(|bar| number(&bar["close"]));
        let mean = closes.sum::<f64>() / 18.0;
        assert!((number(&line[at]) - mean).abs() < 0.000_01, "{at}");
    }

    // A second before 14:00 the eighth bar of SPX after the last fill has not ended.
    let trade_id: Id<TradeId> = serde_json::from_value(trade["trade_id"].clone()).unwrap();
    let kept = || {
        let mut tables = Tables::open(&run).unwrap();
        tables.moment().unwrap().window(&trade_id.0).unwrap()
    };
    in_the_market(engine, |market| market.drive(Drive::Play));
    goes_to(engine, clock, TsNs(BEGIN + WHOLE - SECOND));
    assert!(kept().is_none());
    let whole = ask(engine, "trades.study", id.clone());
    goes_to(engine, clock, TsNs(BEGIN + WHOLE + SECOND));
    until(|| kept().is_some());
    let study = ask(engine, "trades.study", id.clone());
    let bars = |of: &Value, chart: &str| of["charts"][chart]["bars"].as_array().unwrap().len();
    assert_eq!((bars(&whole, "option"), bars(&study, "option")), (56, 56));
    assert_eq!(
        (bars(&whole, "instrument"), bars(&study, "instrument")),
        (22, 23)
    );
    assert_eq!(study["fills"], whole["fills"]);

    // The market loses its data: from the window it is the same answer. Without one nothing is
    // drawn.
    panic_in_the_market(engine);
    assert_eq!(ask(engine, "trades.study", id.clone()), study);
    let held = hold(&run).unwrap();
    held.write("DELETE FROM trade_windows").unwrap();
    assert_eq!(ask(engine, "trades.study", id)["charts"], Value::Null);
}

fn goes_to(engine: &Engine, clock: &VirtualClock, end: TsNs) {
    let left = end.0 - in_the_market(engine, |market| time_of(market)).0;
    clock.set(
        TsNs(clock.ts_ns().0 + left),
        MonoNs(clock.mono_ns().0 + left),
    );
    in_the_market(engine, |_| ());
}

/// REQ-UI-052: what was in force at the entry, and what became of it.
fn is_as_configured(trade: &Value, receipt: &Value) {
    assert_eq!(receipt["config_version"], trade["config_version"]);
    let resolved = receipt["resolved"].as_object().unwrap();
    assert_eq!(resolved["risk_capital"]["value"], "50000.00");
    assert!(resolved.contains_key("target_pct") && resolved.len() > 10);
    let adjustments = receipt["adjustments"].as_array().unwrap();
    let qty = adjustments.iter().find(|it| it["field"] == "qty").unwrap();
    assert_eq!(qty["applied"].to_string(), trade["qty"].as_str().unwrap());
    assert_eq!(qty["reason"]["reason_code"], "QTY_ROUNDED_DOWN");
    assert_eq!(qty["configured"], "1.063829");
    // Changed after the decision.
    let target = adjustments.last().unwrap();
    let values = ["field", "configured", "applied"].map(|name| target[name].as_str().unwrap());
    assert_eq!(values, ["target_px", "5.875", "5.90"]);
}
