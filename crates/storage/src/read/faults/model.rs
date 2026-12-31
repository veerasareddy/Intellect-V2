//! The cases of the position model (10 §7) in the tables, and what the rules of 20 find in each
//! (T-A-042, T-A-043, T-A-045, T-A-046). The broker names one position per account and contract,
//! and each trade has an allocation of its own.

use super::{Broken, Fault};
use crate::projection::testing::{Db, trading};
use crate::read::Reader;
use intellect_core::contract::Holding;
use intellect_core::event::{Event, ReconcileMismatch};
use intellect_core::num::Qty;

/// The allocation of the trade of the examples.
const FIRST: &str = "trade_id <> 'second'";

/// The allocation of the trade beside it.
const SECOND: &str = "trade_id = 'second'";

const AUTOMATED: &str = "policy = 'SYSTEM_MANAGED'";

/// The trade of the examples. It holds `held`, and the broker names as much.
fn one_trade(held: i64) -> Db {
    let mut db = Db::with_decision();
    for event in trading::examples() {
        db.apply(event).unwrap();
    }
    db.db
        .execute_batch(&format!(
            "UPDATE allocations SET open_qty = {held}; \
             UPDATE lots SET qty_open = {held}, qty_remaining = {held}; \
             UPDATE broker_positions SET broker_qty = {held}"
        ))
        .unwrap();
    db
}

/// The rows that `which` selects once more, with `changes`.
fn copy(db: &Db, table: &str, which: &str, changes: &str) {
    db.db
        .execute_batch(&format!(
            "CREATE TEMP TABLE copied AS SELECT * FROM {table} WHERE {which}; \
             UPDATE copied SET {changes}; \
             INSERT INTO {table} SELECT * FROM copied; \
             DROP TABLE copied"
        ))
        .unwrap();
}

/// A second trade on the contract of the first, which holds `held` on a lot of its own. The broker
/// names one position, of both together.
fn beside(db: &Db, held: i64, trade: &str, allocation: &str) {
    copy(db, "trades", "1", &format!("trade_id = 'second', {trade}"));
    copy(
        db,
        "allocations",
        "1",
        &format!("allocation_id = 'second', trade_id = 'second', open_qty = {held}, {allocation}"),
    );
    copy(
        db,
        "lots",
        "1",
        &format!(
            "lot_id = 'second', allocation_id = 'second', trade_id = 'second', \
             qty_open = {held}, qty_remaining = {held}"
        ),
    );
    let sql = format!("UPDATE broker_positions SET broker_qty = broker_qty + {held}");
    db.db.execute(&sql, []).unwrap();
}

/// A sell of `qty` that can still fill and protects the allocation that `which` selects.
fn protects(db: &Db, which: &str, qty: i64) {
    let of = |column: &str| format!("(SELECT {column} FROM allocations WHERE {which})");
    let changes = format!(
        "order_id = 'sell ' || {trade}, trade_id = {trade}, allocation_id = {allocation}, \
         role = 'PROTECT', side = 'SELL', qty = {qty}, filled_qty = 0",
        trade = of("trade_id"),
        allocation = of("allocation_id"),
    );
    copy(db, "orders", "role = 'ENTRY'", &changes);
    let sql = format!(
        "UPDATE allocations SET working_qty = {qty}, executable_sell_qty = {qty} WHERE {which}"
    );
    db.db.execute(&sql, []).unwrap();
}

/// What the broker names, and what each allocation holds, that of the first trade first.
fn positions(db: &Db) -> [Vec<i64>; 2] {
    [
        "SELECT broker_qty FROM broker_positions",
        "SELECT open_qty FROM allocations ORDER BY trade_id = 'second'",
    ]
    .map(|sql| {
        let mut query = db.db.prepare(sql).unwrap();
        let rows = query.query_map([], |row| row.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    })
}

fn fault(broken: Broken) -> Fault {
    Fault {
        broken,
        exposure: Some(trading::exposure()),
        count: 1,
    }
}

fn found(db: Db) -> Vec<Fault> {
    Reader(db.db).faults().unwrap()
}

/// A sell that covers more than its own allocation holds.
fn takes_from_another() -> Vec<Fault> {
    vec![fault(Broken::SellOverLong), fault(Broken::OverCoverage)]
}

/// Two protective sells, 5 and 2, each of its own trade.
#[test]
fn t_a_042_two_automated_trades_on_one_contract_are_protected_each_on_its_own() {
    for (second_sells, expected) in [(2, vec![]), (3, takes_from_another())] {
        let db = one_trade(5);
        beside(&db, 2, AUTOMATED, AUTOMATED);
        protects(&db, FIRST, 5);
        protects(&db, SECOND, second_sells);
        assert_eq!(positions(&db), [vec![7], vec![5, 2]]);
        assert_eq!(found(db), expected, "{second_sells}");
    }
}

/// The sell of the automated trade covers its 5 only. The 3 that the owner bought get nothing
/// automatic (REQ-PRT-013).
#[test]
fn t_a_043_a_manual_average_is_not_covered_by_the_automated_sell() {
    let managed = "policy = 'USER_MANAGED'";
    for (first_sells, expected) in [(5, vec![]), (8, takes_from_another())] {
        let db = one_trade(5);
        beside(&db, 3, &format!("origin = 'MANUAL', {managed}"), managed);
        protects(&db, FIRST, first_sells);
        assert_eq!(positions(&db), [vec![8], vec![5, 3]]);
        assert_eq!(found(db), expected, "{first_sells}");
    }
}

/// The protection of the single-leg trade covers its 5; the spread owns its 1 (REQ-SPR-008).
#[test]
fn t_a_045_a_spread_leg_and_a_single_leg_trade_long_on_one_contract_keep_their_own() {
    let spread = "structure = 'DEBIT_SPREAD'";
    for (single_sells, expected) in [(5, vec![]), (6, takes_from_another())] {
        let db = one_trade(5);
        beside(&db, 1, spread, &format!("{spread}, leg_id = 'long'"));
        protects(&db, FIRST, single_sells);
        assert_eq!(positions(&db), [vec![6], vec![5, 1]]);
        assert_eq!(found(db), expected, "{single_sells}");
    }
}

/// The broker names 6 after a reconnect, and no execution explains the one more. Nothing is
/// imported: the key is RECONCILING, and the trade keeps its 5 (09 §6, ADR-0057).
#[test]
fn t_a_046_an_external_fill_that_nothing_explains_leaves_the_contract_reconciling() {
    let mut db = one_trade(5);
    let holding = Holding::Contract(trading::contract());
    let observed = trading::position(Some(holding), "735184421", 6);
    db.apply(Event::BrokerPositionObserved(observed)).unwrap();
    let reader = Reader(db.db);
    assert_eq!(reader.faults().unwrap(), []);
    db.db = reader.0;
    let differs = ReconcileMismatch {
        exposure: trading::exposure(),
        broker_qty: Some(Qty::new(6)),
        ledger_qty: Qty::new(5),
        allocated_qty: Qty::new(5),
    };
    db.apply(Event::ReconcileMismatch(differs)).unwrap();
    assert_eq!(positions(&db), [vec![6], vec![5]]);
    assert_eq!(found(db), [fault(Broken::NotReconciled)]);
}
