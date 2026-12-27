use super::*;
use crate::projection::testing::trading::{examples, external, trade_id};
use crate::projection::testing::{self, Db};
use crate::read::Reader;
use intellect_core::event::{Event, TradePlanned};
use intellect_core::id::TradeId;
use intellect_core::reason::ReasonCode;

fn read<T>(db: Db, of: impl Fn(&Moment<'_>) -> Result<T, ReadError>) -> T {
    of(&Reader(db.db).moment().unwrap()).unwrap()
}

fn trade_of(number: u64) -> TradeId {
    TradeId::from_bytes(testing::id(number)).unwrap()
}

/// The one trade of the examples with its provisional receipt, a second one without any, and two
/// that ended at 900 and at 700.
fn four() -> Db {
    let mut db = Db::with_decision();
    for event in examples() {
        db.apply(event).unwrap();
    }
    for (number, book) in [(0x12, Book::Paper), (0x13, Book::Paper), (0x14, Book::Dry)] {
        let planned = TradePlanned {
            book,
            ..external(trade_of(number))
        };
        db.apply(Event::TradePlanned(planned)).unwrap();
    }
    let trade = |number| canonical(trade_of(number));
    db.db
        .execute_batch(&format!(
            "INSERT INTO receipts SELECT 'a' || t.trade_id, 1, t.trade_id, 'FINAL', gross, fees, \
             fees_estimated, net, r.currency, return_metric, return_pct, return_denominator, \
             credit_captured_pct, hold_s, payload FROM receipts AS r, trades AS t \
             WHERE t.trade_id IN ('{0}', '{1}'); \
             UPDATE trades SET closed_ts = 900, receipt_id = 'a' || trade_id \
             WHERE trade_id = '{0}'; \
             UPDATE trades SET closed_ts = 700, receipt_id = 'a' || trade_id \
             WHERE trade_id = '{1}';",
            trade(0x13),
            trade(0x14),
        ))
        .unwrap();
    db
}

fn canonical(trade_id: TradeId) -> String {
    intellect_core::id::canonical_text(trade_id.as_bytes())
}

#[test]
fn the_ended_trades_come_in_the_order_of_their_ends_and_those_that_wait_come_last() {
    let ended = |book, since: Option<i64>| {
        let found = read(four(), |it| it.ended(book, since.map(TsNs)));
        found.iter().map(|it| it.trade_id).collect::<Vec<_>>()
    };
    let (waits, late, early) = (trade_id(), trade_of(0x13), trade_of(0x14));
    assert_eq!(ended(None, None), [early, late, waits]);
    assert_eq!(ended(Some(Book::Paper), None), [late, waits]);
    assert_eq!(ended(Some(Book::Dry), None), [early]);
    // The first moment belongs to the time that is asked for.
    assert_eq!(ended(None, Some(900)), [late, waits]);
    assert_eq!(ended(None, Some(901)), [waits]);
    assert!(read(Db::new(), |it| it.ended(None, None)).is_empty());
}

/// 5 is an order of the owner that was suppressed, so no signal was blocked. The others are.
#[test]
fn the_blocked_signals_are_counted_by_their_reasons() {
    let blocked = |change: &str, since: Option<i64>| {
        let mut db = Db::new();
        for event in testing::decisions() {
            db.apply(event).unwrap();
        }
        db.db.execute_batch(change).unwrap();
        read(db, |it| it.blocked(Book::Paper, since.map(TsNs)))
    };
    assert!(blocked("", None).is_empty());
    let all = "UPDATE decisions SET outcome = 'SUPPRESSED', reason_code = 'OUT_OF_SCOPE', \
               book = 'PAPER', scanner_id = 'spx_oss_call_2m', gates_json = \
               json_set('{}', '$.reason.evidence', json_object('kind', ts_ns))";
    let found = blocked(all, None);
    let [(reason, 3)] = found.as_slice() else {
        panic!("{found:?}");
    };
    assert_eq!(reason.code, ReasonCode::OutOfScope);
    assert_eq!(reason.evidence["kind"], 30);
    let since = |since| {
        blocked(all, Some(since))
            .iter()
            .map(|(_, count)| *count)
            .sum::<u32>()
    };
    assert_eq!([since(10), since(11), since(31)], [3, 2, 0]);

    // An order of the owner is no signal.
    let own = format!("{all}; UPDATE decisions SET scanner_id = NULL WHERE ts_ns = 10");
    assert!(matches!(blocked(&own, None).as_slice(), [(_, 2)]));

    // The most frequent one first, and none of another book.
    let one = format!("{all}; UPDATE decisions SET reason_code = 'FEED_STALE' WHERE ts_ns = 10");
    let codes = blocked(&one, None);
    let codes: Vec<_> = codes.iter().map(|(it, count)| (it.code, *count)).collect();
    let expected = [(ReasonCode::OutOfScope, 2), (ReasonCode::FeedStale, 1)];
    assert_eq!(codes, expected);
    assert!(blocked(&format!("{all}; UPDATE decisions SET book = 'DRY'"), None).is_empty());
}

#[test]
fn a_version_of_a_strategy_has_its_own_time_zone() {
    let db = Db::new();
    db.db
        .execute_batch(
            "INSERT INTO definitions (id, kind, origin, name, state, current_version, created_ts, \
             state_ts, state_seq) VALUES ('s', 'STRATEGY', 'USER', 'S', 'ACTIVE', 2, 1, 1, 1), \
             ('c', 'SCANNER', 'USER', 'C', 'ACTIVE', 1, 1, 1, 1); \
             INSERT INTO definition_versions (id, version, body_json, body_hash, \
             catalogue_version, cause, author, ts_ns) VALUES \
             ('s', 1, '{\"time_zone\":\"America/Chicago\"}', '', 1, 'OWNER_EDIT', '', 1), \
             ('s', 2, '{\"time_zone\":\"America/New_York\"}', '', 1, 'OWNER_EDIT', '', 1), \
             ('s', 3, '{}', '', 1, 'OWNER_EDIT', '', 1), \
             ('c', 1, '{\"time_zone\":\"America/Chicago\"}', '', 1, 'OWNER_EDIT', '', 1);",
        )
        .unwrap();
    let zones = read(db, |it| it.time_zones());
    let zones: Vec<_> = zones
        .into_iter()
        .map(|(of, zone)| (of, zone.to_string()))
        .collect();
    let of = |version| ("s".to_owned(), version);
    let expected = [(of(1), "America/Chicago"), (of(2), "America/New_York")];
    assert_eq!(zones, expected.map(|(of, zone)| (of, zone.to_owned())));
}
