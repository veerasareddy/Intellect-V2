//! The thread of the trades on an engine without a trade. What it says of one is in
//! `player/tests/trades/shown.rs`, where a whole day is played.

use super::*;
use crate::engine::Engine;
use crate::engine::tests::{
    NOW, Temp, call, clock, end_session, open_session, record_an_owner, send, start,
};
use intellect_core::time::MonoNs;
use serde_json::json;
use std::sync::mpsc::TryRecvError;

const TOPICS: [Topic; 5] = [
    Topic::Orders,
    Topic::Positions,
    Topic::Protection,
    Topic::Trades,
    Topic::Receipts,
];

fn message(heard: &Subscription) -> Value {
    serde_json::from_str(
        &heard
            .messages
            .recv_timeout(Duration::from_secs(10))
            .unwrap(),
    )
    .unwrap()
}

fn query(engine: &Engine, op: &str, request: Value) -> Value {
    send(engine, &call(op, request))
}

fn is_silent(heard: &Subscription) {
    assert_eq!(heard.messages.try_recv(), Err(TryRecvError::Empty));
}

#[test]
fn a_topic_begins_with_its_snapshot_and_says_nothing_while_nothing_changes() {
    let temp = Temp::new("trades-empty");
    let engine = start(&temp, 7, clock()).unwrap();
    let heard = TOPICS.map(|topic| engine.subscribe(topic).unwrap());
    let names = ["orders", "positions", "protections", "trades", "receipts"];
    for (it, name) in heard.iter().zip(names) {
        let first = message(it);
        assert_eq!(
            (&first["kind"], &first["seq"]),
            (&json!("snapshot"), &json!(0))
        );
        assert_eq!(first["data"][name], json!([]));
    }
    query(&engine, "positions.list", json!({}));
    heard.iter().for_each(is_silent);

    // The same state again, and only for the one that asks.
    engine.resync(Some(heard[1].id)).unwrap();
    assert_eq!(message(&heard[1])["kind"], "snapshot");
    engine.unsubscribe(heard[1].id).unwrap();
    assert!(engine.resync(Some(heard[1].id)).is_err());
    for other in [0, 2, 3, 4] {
        is_silent(&heard[other]);
    }
    engine.shutdown().unwrap();
}

#[test]
fn on_a_new_day_in_new_york_every_topic_begins_anew() {
    let temp = Temp::new("trades-new-day");
    let registry = Registry::shipped().unwrap();
    let zone = registry.zone(InstrumentId::Spy);
    let today = registry::date(zone, TsNs(NOW)).unwrap();
    let [_, midnight] = registry::day_of(zone, today).unwrap();
    let clock = clock();
    clock.set(TsNs(midnight.0 - 1), MonoNs(6));
    let engine = start(&temp, 7, Arc::clone(&clock)).unwrap();
    let heard = TOPICS.map(|topic| engine.subscribe(topic).unwrap());
    heard.iter().for_each(|it| drop(message(it)));
    query(&engine, "positions.list", json!({}));
    heard.iter().for_each(is_silent);
    clock.set(midnight, MonoNs(7));
    query(&engine, "positions.list", json!({}));
    for it in &heard {
        let again = message(it);
        assert_eq!(
            (&again["kind"], &again["seq"]),
            (&json!("snapshot"), &json!(0))
        );
    }
    engine.shutdown().unwrap();
}

#[test]
fn a_locked_app_hears_nothing_of_the_trades() {
    let temp = Temp::new("trades-locked");
    record_an_owner(&temp.0);
    let engine = start(&temp, 7, clock()).unwrap();
    let heard = engine.subscribe(Topic::Trades).unwrap();
    message(&heard);
    end_session(&engine);
    let end = heard.messages.recv_timeout(Duration::from_secs(10));
    assert_eq!(end, Err(RecvTimeoutError::Disconnected));
    assert!(engine.subscribe(Topic::Trades).is_err());

    // One of the session before is not one of the next.
    open_session(&engine);
    let heard = engine.subscribe(Topic::Trades).unwrap();
    end_session(&engine);
    open_session(&engine);
    message(&heard);
    let end = heard.messages.recv_timeout(Duration::from_secs(10));
    assert_eq!(end, Err(RecvTimeoutError::Disconnected));
    engine.shutdown().unwrap();
}
