//! The thread of the trades on an engine without a trade. What it says of one is in
//! `player/tests/trades/shown.rs`, where a whole day is played.

use super::*;
use crate::engine::Engine;
use crate::engine::tests::{
    NOW, Temp, call, clock, end_session, in_the_trades, open_session, record_an_owner, send, start,
};
use intellect_core::time::MonoNs;
use serde_json::json;
use std::num::NonZeroU32;
use std::sync::mpsc::TryRecvError;

const TOPICS: [Topic; 5] = [
    Topic::Orders,
    Topic::Positions,
    Topic::Protection,
    Topic::Trades,
    Topic::Receipts,
];

const ALL: [Topic; 8] = [
    Topic::Orders,
    Topic::Positions,
    Topic::Protection,
    Topic::Trades,
    Topic::Receipts,
    Topic::Decisions,
    Topic::Scanners,
    Topic::Risk,
];

/// Where the thread gets what it shows, for a test that puts something else there.
pub(crate) fn sources(trades: &mut Trades) -> &mut Sources {
    &mut trades.from
}

/// As before the first view of the core.
pub(crate) fn forget_the_view(trades: &mut Trades) {
    trades.now.view = None;
}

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

/// That after `NOW`, in New York.
fn midnight() -> TsNs {
    let registry = Registry::shipped().unwrap();
    let zone = registry.zone(InstrumentId::Spy);
    let today = registry::date(zone, TsNs(NOW)).unwrap();
    let [_, midnight] = registry::day_of(zone, today).unwrap();
    midnight
}

/// Whoever trades on the market hears of it and does nothing.
struct Idle;

impl MarketReader for Idle {
    fn plan(&self) -> Arc<Plan> {
        unreachable!("nobody asks for it")
    }

    fn take(&mut self, _: Arc<MarketSnapshot>, _: Vec<BarClosed>) -> Result<(), RunEnded> {
        Ok(())
    }
}

/// A price that nobody keeps up to date is none.
#[test]
fn nobody_knows_the_market_when_its_reader_has_ended() {
    let market = Newest::default();
    let mut shown = Shown::to(Box::new(Idle), &market);
    let snapshot = Arc::new(MarketSnapshot {
        at: TsNs(NOW),
        instruments: Vec::new(),
        is_day_over: false,
    });
    assert!(shown.take(Arc::clone(&snapshot), Vec::new()).is_ok());
    assert!(Arc::ptr_eq(&market.get().unwrap(), &snapshot));
    drop(shown);
    assert!(market.get().is_none());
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
fn on_a_new_day_in_new_york_every_topic_of_a_day_begins_anew() {
    let temp = Temp::new("trades-new-day");
    let (clock, midnight) = (clock(), midnight());
    clock.set(TsNs(midnight.0 - 1), MonoNs(6));
    let engine = start(&temp, 7, Arc::clone(&clock)).unwrap();
    let heard = ALL.map(|topic| engine.subscribe(topic).unwrap());
    heard.iter().for_each(|it| drop(message(it)));
    query(&engine, "positions.list", json!({}));
    heard.iter().for_each(is_silent);
    clock.set(midnight, MonoNs(7));
    query(&engine, "positions.list", json!({}));
    // The last 200 Decisions and the scanners belong to no day.
    let (without_a_day, of_the_day) = ([5, 6], [0, 1, 2, 3, 4, 7]);
    without_a_day.iter().for_each(|it| is_silent(&heard[*it]));
    for it in of_the_day.map(|it| &heard[it]) {
        let again = message(it);
        assert_eq!(
            (&again["kind"], &again["seq"]),
            (&json!("snapshot"), &json!(0))
        );
    }
    engine.shutdown().unwrap();
}

/// Nobody could see that something is missing, so the topics end. They begin anew with the next
/// answer that can be read.
/// Without that, a page would read that there is no account.
#[test]
fn the_risk_settings_wait_for_the_first_word_of_the_core() {
    let temp = Temp::new("trades-no-view");
    let engine = start(&temp, 7, clock()).unwrap();
    let silent = Newest::default();
    let shown = silent.clone();
    let core = in_the_trades(&engine, |trades| {
        forget_the_view(trades);
        sources(trades).view.replace(silent)
    });
    let early = query(&engine, "risk.settings", json!({}));
    assert_eq!(early["reason_code"], "PLATFORM_NOT_READY");
    shown.put(Some(Arc::new(AccountView::default())));
    assert_eq!(
        query(&engine, "risk.settings", json!({}))["accounts"],
        json!([])
    );
    in_the_trades(&engine, |trades| sources(trades).view = core);
    engine.shutdown().unwrap();
}

/// The clocks of New York go forward on 14 March 2027, so that date has 23 hours.
#[test]
fn the_days_of_the_statistics_begin_at_midnight_in_new_york() {
    let temp = Temp::new("trades-days");
    let engine = start(&temp, 7, clock()).unwrap();
    let at = |seconds: i64| TsNs(seconds * 1_000_000_000);
    // 15 March, 12:00.
    let now = at(1_805_126_400);
    let first = |days: u32| {
        let days = NonZeroU32::new(days).unwrap();
        in_the_trades(&engine, move |trades| trades.first_of(days, now))
    };
    let today = at(1_805_083_200);
    assert_eq!(first(1), Some(today));
    assert_eq!(first(2), Some(TsNs(today.0 - 23 * 3_600_000_000_000)));
    assert_eq!(first(3), Some(TsNs(today.0 - 47 * 3_600_000_000_000)));
    assert_eq!(first(u32::MAX), None);
    engine.shutdown().unwrap();
}

#[test]
fn a_read_that_fails_ends_every_topic() {
    let temp = Temp::new("trades-not-read");
    let (clock, midnight) = (clock(), midnight());
    clock.set(TsNs(midnight.0 - 1), MonoNs(6));
    let engine = start(&temp, 7, Arc::clone(&clock)).unwrap();
    let heard = ALL.map(|topic| engine.subscribe(topic).unwrap());
    heard.iter().for_each(|it| drop(message(it)));

    // A file without a table, and a day that has to be read.
    let other = Temp::new("trades-without-tables");
    std::fs::write(other.0.intellect_db(), []).unwrap();
    let empty = Reader::open(&other.0).unwrap();
    let whole = in_the_trades(&engine, |trades| {
        mem::replace(&mut sources(trades).reader, empty)
    });
    clock.set(midnight, MonoNs(7));
    let failed = engine.dispatch(&call("positions.list", json!({})));
    assert!(
        matches!(failed, Err(EngineError::TradesNotRead(_))),
        "{failed:?}"
    );
    for it in &heard {
        let end = it.messages.recv_timeout(Duration::from_secs(10));
        assert_eq!(end, Err(RecvTimeoutError::Disconnected));
    }
    assert!(engine.subscribe(Topic::Trades).is_err());

    in_the_trades(&engine, |trades| sources(trades).reader = whole);
    let heard = engine.subscribe(Topic::Trades).unwrap();
    assert_eq!(message(&heard)["data"]["trades"], json!([]));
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
