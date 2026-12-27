//! What the pages are told of the signals of the sample day and of what became of them (19 §4, §5).

use super::shown::{ask, at_last};
use super::*;
use crate::engine::tests::in_the_trades;
use intellect_core::num::Px;
use serde_json::Map;

const MINUTE_MS: i64 = 60_000;

/// A page that listens to one topic.
struct Follower {
    heard: Subscription,
    seq: u64,
    /// By id, what it has been told last.
    items: Map<String, Value>,
    signals: Vec<Value>,
}

impl Follower {
    fn of(engine: &Engine, topic: Topic) -> Self {
        let heard = engine.subscribe(topic).unwrap();
        let first = heard.messages.recv_timeout(Duration::from_secs(10));
        let first: Value = serde_json::from_str(&first.unwrap()).unwrap();
        assert_eq!(first["kind"], "snapshot");
        let seq = first["seq"].as_u64().unwrap();
        let mut follower = Self {
            heard,
            seq,
            items: Map::new(),
            signals: vec![],
        };
        follower.begins(&first["data"]);
        follower
    }

    fn begins(&mut self, data: &Value) {
        self.items.clear();
        for item in data
            .as_object()
            .unwrap()
            .values()
            .next()
            .unwrap()
            .as_array()
            .unwrap()
        {
            self.takes(item);
        }
    }

    fn takes(&mut self, item: &Value) {
        let id = item.get("decision_id").unwrap_or(&item["id"]);
        let before = self
            .items
            .insert(id.as_str().unwrap().to_owned(), item.clone());
        assert_ne!(before.as_ref(), Some(item), "twice");
    }

    fn hears(&mut self) {
        while let Ok(message) = self.heard.messages.try_recv() {
            let message: Value = serde_json::from_str(&message).unwrap();
            assert_eq!(message["kind"], "delta");
            self.seq += 1;
            assert_eq!(message["seq"], self.seq);
            let data = &message["data"];
            match (
                data.get("scanner").filter(|_| data.get("at").is_none()),
                data.get("signal"),
            ) {
                (Some(row), _) => self.takes(row),
                (_, Some(signal)) => self.signals.push(signal.clone()),
                _ => self.takes(data),
            }
        }
    }

    /// As the list has them, the newest first.
    fn newest_first(&self) -> Vec<Value> {
        self.items.values().rev().cloned().collect()
    }
}

fn lists(engine: &Engine) -> [Value; 3] {
    [
        ("scanners.list", json!({})),
        ("signals.tape", json!({"limit": 200})),
        ("decisions.list", json!({"limit": 200})),
    ]
    .map(|(op, request)| ask(engine, op, request))
}

/// The ids are drawn anew in each run.
fn without_ids(mut of: Value) -> Value {
    let one = |it: &mut Map<String, Value>| {
        it.remove("decision_id");
        it.remove("trade_id");
    };
    for list in of.as_object_mut().unwrap().values_mut() {
        for item in list.as_array_mut().into_iter().flatten() {
            let item = item.as_object_mut().unwrap();
            one(item);
            if let Some(decision) = item.get_mut("decision").and_then(Value::as_object_mut) {
                one(decision);
            }
        }
    }
    of
}

#[test]
fn t_api_158_and_159_the_sample_day_gives_the_same_tape_and_the_same_decisions_twice() {
    let (temp, clock) = (Temp::new("trades-logged"), clock());
    let engine = loaded_with(&temp, &SAMPLE, &clock);
    let mut log = Follower::of(&engine, Topic::Decisions);
    let mut board = Follower::of(&engine, Topic::Scanners);
    assert!(log.items.is_empty() && board.items.len() > 1);
    in_the_market(&engine, |market| market.drive(Drive::Play));
    for _ in 1..=SETTLED / MINUTE_MS {
        let (now, mono) = (clock.ts_ns().0, clock.mono_ns().0);
        let lap = MINUTE_MS * 1_000_000;
        clock.set(TsNs(now + lap), MonoNs(mono + lap));
        in_the_market(&engine, |_| ());
        ask(&engine, "positions.list", json!({}));
        log.hears();
        board.hears();
    }
    at_last(&engine, "trades.list", |it| {
        let trades = it["trades"].as_array().unwrap();
        trades.len() == 1 && trades.iter().all(|it| it["receipt"]["status"] == "FINAL")
    });
    log.hears();
    board.hears();

    let first = lists(&engine);
    let [scanners, tape, decisions] = &first;
    // What the topics have said is what the lists say.
    let decisions = decisions["decisions"].as_array().unwrap();
    assert_eq!(&log.newest_first(), decisions);
    let signals = tape["signals"].as_array().unwrap();
    assert_eq!(
        board.signals.iter().rev().collect::<Vec<_>>(),
        signals.iter().collect::<Vec<_>>()
    );
    for scanner in scanners["scanners"].as_array().unwrap() {
        let id = scanner["id"].as_str().unwrap();
        assert_eq!(&board.items[id], scanner);
        let of_it = |it: &&Value| it["scanner"]["id"] == id;
        let its: Vec<_> = signals.iter().filter(of_it).collect();
        assert_eq!(
            scanner["last_signal"],
            its.first().map_or(Value::Null, |it| it["at"].clone())
        );
        // In the words of the catalogue, not by its type.
        let trigger = scanner["trigger"].as_str().unwrap();
        assert!(["EMA crosses EMA", "Price move in points"].contains(&trigger));
        // Nobody records what a scanner says that no strategy listens to.
        let today = scanner["signals_today"].as_u64();
        assert!(today.is_some() || its.is_empty(), "{id}");
        assert_eq!(today.unwrap_or(0), its.len() as u64, "{id}");
    }

    // The same as the records of the day.
    let records = up_to(&run_of(&temp), SETTLED);
    let ended = |of: &Value| match of["ended_by"]["reason_code"].as_str() {
        Some(code) => format!("{} {code}", of["outcome"].as_str().unwrap()),
        None => of["outcome"].as_str().unwrap().to_owned(),
    };
    let told: Vec<_> = decisions.iter().rev().map(ended).collect();
    let table = table(&records);
    assert!(told.len() > 2 && told.len() == table.len());
    for (told, row) in told.iter().zip(&table) {
        assert!(row.contains(&format!(" {told} at ")), "{told} is not {row}");
    }
    let approved: Vec<_> = decisions
        .iter()
        .filter(|it| it["outcome"] == "APPROVED")
        .collect();
    assert_eq!(approved.len(), 1);
    assert!(
        approved
            .iter()
            .all(|it| it["trade_id"].is_string() && it["book"] == "DRY")
    );
    is_filtered(&engine, decisions);
    is_told_whole(&engine, decisions, &records);
    let statistics = the_statistics_are_those_of_the_receipts(&engine);

    // A page that comes now begins with all of it and hears nothing of it again.
    let mut late = Follower::of(&engine, Topic::Decisions);
    in_the_trades(&engine, |_| ());
    ask(&engine, "positions.list", json!({}));
    late.hears();
    assert_eq!(late.items, log.items);

    // Once more, and all at once.
    let (temp, clock) = (Temp::new("trades-logged-again"), self::clock());
    let again = loaded_with(&temp, &SAMPLE, &clock);
    goes_on(&again, &clock, How::AtOnce, SETTLED);
    at_last(&again, "trades.list", |it| {
        let trades = it["trades"].as_array().unwrap();
        trades.len() == 1 && trades.iter().all(|it| it["receipt"]["status"] == "FINAL")
    });
    assert_eq!(lists(&again).map(without_ids), first.map(without_ids));
    assert_eq!(the_statistics_are_those_of_the_receipts(&again), statistics);
    again.shutdown().unwrap();
    engine.shutdown().unwrap();
}

/// They are given back without the ids of the trades.
fn the_statistics_are_those_of_the_receipts(engine: &Engine) -> Value {
    let of = |book: &str, days: Value| {
        let request = json!({"book": book, "days": days});
        ask(engine, "stats.single", request)
    };
    let today = of("DRY", json!(1));
    assert_eq!(of("DRY", json!(1)).to_string(), today.to_string());
    assert_eq!(of("DRY", Value::Null), today);
    assert_eq!(of("PAPER", Value::Null)["summary"], Value::Null);
    let growth = ask(engine, "portfolio.growth", json!({}));
    assert_eq!(growth, json!({"curves": []}));

    let trades = ask(engine, "trades.list", json!({}));
    let [trade] = trades["trades"].as_array().unwrap().as_slice() else {
        panic!("not one: {trades}");
    };
    let net = &trade["net"];
    let summary = &today["summary"];
    assert_eq!(
        (&summary["trades"], &summary["wins"]),
        (&json!(1), &json!(1))
    );
    assert_eq!((&summary["net"], &summary["expectancy"]), (net, net));
    let curve = today["curve"].as_array().unwrap();
    assert_eq!(curve.len(), 1);
    assert_eq!(curve[0]["total"], net["amount"]);
    assert_eq!(curve[0]["trade_id"], trade["trade_id"]);
    assert_eq!(today["strategies"][0]["trades"], 1);
    assert_eq!(today["strategies"][0]["definition"], trade["strategy"]);
    assert_eq!(today["entry_times"][0]["time_zone"], "America/New_York");
    assert_eq!(today["execution"]["brokers"][0]["slippage"]["entries"], 1);
    let decisions = ask(
        engine,
        "decisions.list",
        json!({"outcome": "SUPPRESSED", "limit": 200}),
    );
    let suppressed = decisions["decisions"].as_array().unwrap().iter();
    let of_signals = suppressed.filter(|it| !it["scanner"].is_null()).count();
    assert_eq!(today["blocked"]["total"], json!(of_signals));

    let mut shown = today.clone();
    for point in shown["curve"].as_array_mut().unwrap() {
        point.as_object_mut().unwrap().remove("trade_id");
    }
    shown
}

/// `all` is the newest first.
fn is_filtered(engine: &Engine, all: &[Value]) {
    let list = |request: Value| ask(engine, "decisions.list", request)["decisions"].take();
    // A full list says whether others follow.
    for (op, is_cut) in [("decisions.list", true), ("signals.tape", true)] {
        let more = |limit: usize| ask(engine, op, json!({"limit": limit}))["more"].take();
        assert_eq!(
            (more(all.len() - 1), more(all.len())),
            (json!(is_cut), json!(false))
        );
    }
    let approved = list(json!({"outcome": "APPROVED", "limit": 200}));
    let expected: Vec<_> = all
        .iter()
        .filter(|it| it["outcome"] == "APPROVED")
        .collect();
    assert_eq!(approved, json!(expected));
    assert_eq!(list(json!({"instrument": "SPX", "limit": 200})), json!(all));
    assert_eq!(list(json!({"instrument": "SPY", "limit": 200})), json!([]));
    let mut paged = vec![];
    loop {
        let before = paged.last().map(|it: &Value| it["decision_id"].clone());
        let page = list(json!({"before": before, "limit": 2}));
        let page = page.as_array().unwrap();
        if page.is_empty() {
            break;
        }
        paged.extend(page.iter().cloned());
    }
    assert_eq!(paged, all);
}

/// Each gate of the record, with its conditions, stands in the detail.
fn is_told_whole(engine: &Engine, all: &[Value], records: &[Record]) {
    for (row, (_, decision)) in all.iter().rev().zip(decisions(records)) {
        let request = json!({"decision_id": row["decision_id"]});
        let detail = ask(engine, "decisions.get", request);
        for (name, value) in row.as_object().unwrap() {
            assert_eq!(&detail[name], value, "{name}");
        }
        let gates = detail["gates"].as_array().unwrap();
        assert_eq!(gates.len(), decision.gates.len());
        for (told, gate) in gates.iter().zip(&decision.gates) {
            assert_eq!(told["values"], serde_json::to_value(&gate.values).unwrap());
            let conditions = told["conditions"].as_array().unwrap();
            assert_eq!(conditions.len(), gate.conditions.len());
        }
        let Judged::Signal { signal, .. } = &decision.judged else {
            panic!("not of a signal");
        };
        assert!(!signal.conditions.is_empty());
        let conditions = detail["signal"].as_array().unwrap();
        assert_eq!(conditions.len(), signal.conditions.len());
        assert_eq!(detail["bars"], signal.bar_count);
        is_the_market(&detail, decision);
        assert_eq!(
            detail["trace"].as_array().unwrap().len(),
            decision.trace.len()
        );
    }
}

/// What the page is told of the market and of the strike is what the record holds.
fn is_the_market(detail: &Value, decision: &Decision) {
    let Judged::Signal { proposal, .. } = &decision.judged else {
        panic!("not of a signal");
    };
    let Some(proposal) = proposal else {
        assert_eq!(detail["market"], Value::Null);
        return;
    };
    let (told, market) = (&detail["market"], proposal.market);
    let text = |px: Option<Px>| json!(px.map(|px| px.to_string()));
    assert_eq!(told["underlying"], text(market.underlying));
    assert_eq!(told["bid"], text(market.quote.bid.map(|it| it.value.price)));
    let delta = market.greeks.and_then(|it| it.value.delta).unwrap();
    assert_eq!(told["greeks"]["delta"], delta.to_string());
    let ema = decision.strike.and_then(|it| it.ema_21);
    assert_eq!(
        detail["readings"]["ema_21"],
        json!(ema.map(|it| it.to_string()))
    );
}
