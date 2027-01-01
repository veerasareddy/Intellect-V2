//! What the invariants of 20 ask of the tables. It only counts: it repairs nothing, and it reads
//! beside the writer, so no commit waits for it.

use super::{Cause, ReadError, Reader};
use crate::projection::alerts::exposure_of;
use intellect_core::contract::ExposureKey;
use rusqlite::types::Type;
use rusqlite::{Error, Row};
use std::fmt;

/// A rule that the tables break.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Broken {
    /// The two sides of an entry are not the same.
    UnbalancedEntry,
    /// The sells of a trade, or all of one contract, can fill more than is held.
    SellOverLong,
    /// More protects a trade than it holds.
    OverCoverage,
    UnknownOrder,
    /// Less than nothing is held of a contract that is only ever bought.
    Oversold,
    /// The broker names another quantity.
    NotReconciled,
    /// What a trade holds is not the sum of its lots, or the net of a receipt is not its gross less
    /// its fees.
    AllocationMismatch,
    /// An execution has more than one entry in a trade that no reversal took back.
    BookedTwice,
}

/// How often a rule is broken in one contract. `None`: in no contract that the tables name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub broken: Broken,
    pub exposure: Option<ExposureKey>,
    pub count: u64,
}

/// Each gives a contract and a count for every contract in which the rule is broken.
const RULES: [(Broken, &str); 8] = [
    (
        Broken::UnbalancedEntry,
        "SELECT NULL, count(*) FROM (SELECT 1 FROM ledger_lines GROUP BY entry_id \
         HAVING sum(debit) <> sum(credit)) HAVING count(*) > 0",
    ),
    (
        Broken::SellOverLong,
        // An imported sell counts against each trade of its contract, so the second sum is over the
        // orders and has each of them once.
        "SELECT exposure_key, max(broken) FROM (\
           SELECT exposure_key, count(*) AS broken FROM allocations \
           WHERE executable_sell_qty > max(open_qty, 0) GROUP BY exposure_key \
           UNION ALL \
           SELECT exposure_key, 1 FROM orders WHERE side = 'SELL' AND state NOT IN \
             ('NOT_SENT', 'FILLED', 'REJECTED', 'CANCELLED', 'EXPIRED', 'OFF_PLATFORM_RESOLVED', \
              'NOT_ACCEPTED') \
           GROUP BY exposure_key HAVING sum(qty - filled_qty) > max(0, ifnull((\
             SELECT sum(open_qty) FROM allocations \
             WHERE allocations.exposure_key = orders.exposure_key), 0))) \
         GROUP BY exposure_key",
    ),
    (
        Broken::OverCoverage,
        "SELECT exposure_key, count(*) FROM allocations WHERE working_qty > max(open_qty, 0) \
         GROUP BY exposure_key",
    ),
    (
        Broken::UnknownOrder,
        "SELECT exposure_key, count(*) FROM orders \
         WHERE state IN ('UNKNOWN', 'UNKNOWN_OWNER_ACKNOWLEDGED') GROUP BY exposure_key",
    ),
    (
        Broken::Oversold,
        "SELECT exposure_key, 1 FROM allocations WHERE structure = 'SINGLE' \
         GROUP BY exposure_key HAVING sum(open_qty) < 0",
    ),
    (
        Broken::NotReconciled,
        "SELECT exposure_key, 1 FROM broker_positions WHERE reconciling",
    ),
    (
        Broken::AllocationMismatch,
        // The sums are made once and joined. No index leads from an allocation to its lots or from a
        // trade to its allocations, so asking for each one alone would read a whole table each time.
        "SELECT exposure_key, count(*) FROM (\
           SELECT exposure_key FROM allocations LEFT JOIN (\
             SELECT allocation_id AS id, sum(qty_remaining) AS held FROM lots \
             GROUP BY allocation_id) ON id = allocation_id \
           WHERE open_qty <> ifnull(held, 0) \
           UNION ALL \
           SELECT exposure_key FROM receipts LEFT JOIN (\
             SELECT trade_id AS id, min(exposure_key) AS exposure_key FROM allocations \
             GROUP BY trade_id) ON id = receipts.trade_id \
           WHERE round((net - gross + fees) * 1000000) <> 0) \
         GROUP BY exposure_key",
    ),
    (
        Broken::BookedTwice,
        "SELECT exposure_key, count(*) FROM (\
           SELECT (SELECT min(exposure_key) FROM allocations \
                   WHERE allocations.trade_id = ledger_entries.trade_id) AS exposure_key \
           FROM ledger_entries WHERE kind IN ('FILL', 'REVERSAL') GROUP BY trade_id, exec_key \
           HAVING sum(iif(kind = 'FILL', 1, -1)) > 1) \
         GROUP BY exposure_key",
    ),
];

impl Reader {
    /// Every rule that is broken now, and where.
    pub fn faults(&self) -> Result<Vec<Fault>, ReadError> {
        let mut found = Vec::new();
        for (broken, sql) in RULES {
            let mut query = self.0.prepare(sql).map_err(not_read)?;
            let rows = query.query_map([], |row| fault(broken, row));
            for row in rows.map_err(not_read)? {
                found.push(row.map_err(not_read)?);
            }
        }
        Ok(found)
    }
}

fn fault(broken: Broken, row: &Row<'_>) -> rusqlite::Result<Fault> {
    let exposure: Option<String> = row.get(0)?;
    let exposure = exposure.map(|key| exposure_of(&key).ok_or_else(|| unreadable(key)));
    Ok(Fault {
        broken,
        exposure: exposure.transpose()?,
        count: row.get(1)?,
    })
}

fn not_read(error: Error) -> ReadError {
    ReadError(Cause::Books(error))
}

#[derive(Debug)]
struct NoContract(String);

impl fmt::Display for NoContract {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} names no contract in an account", self.0)
    }
}

impl std::error::Error for NoContract {}

fn unreadable(key: String) -> Error {
    Error::FromSqlConversionFailure(0, Type::Text, Box::new(NoContract(key)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projection::testing::{Db, trading};
    use intellect_core::event::Event;
    use intellect_core::trading_types::{EntryKind, LedgerAccount, ReceiptStatus};
    use rusqlite::StatementStatus;

    /// A trade that holds 4 of the 10 that it wants, with everything that belongs to it.
    fn healthy() -> Db {
        let mut db = Db::with_decision();
        for event in trading::examples() {
            db.apply(event).unwrap();
        }
        db
    }

    fn fault(broken: Broken, count: u64) -> Fault {
        let exposure = Some(trading::exposure());
        Fault {
            broken,
            exposure,
            count,
        }
    }

    fn found(db: Db) -> Vec<Fault> {
        Reader(db.db).faults().unwrap()
    }

    #[test]
    fn tables_that_agree_break_no_rule() {
        assert_eq!(found(healthy()), []);
        assert_eq!(found(Db::new()), []);
    }

    /// No record can do this: each row is what a defect of the engine would leave.
    #[test]
    fn t_a_022_each_rule_finds_what_breaks_it_and_nothing_else() {
        let entry = "(SELECT entry_id FROM ledger_entries)";
        let unbalanced = format!("INSERT INTO ledger_lines VALUES ({entry}, 3, 'CASH', 7, 0)");
        let sell = "UPDATE orders SET side = 'SELL', state = 'CANCEL_PENDING', filled_qty = 5";
        for (planted, broken) in [
            (
                "UPDATE allocations SET executable_sell_qty = 5",
                Broken::SellOverLong,
            ),
            // The 5 that this one can still sell are more than the 4 that are held.
            (sell, Broken::SellOverLong),
            (
                "UPDATE allocations SET working_qty = 5",
                Broken::OverCoverage,
            ),
            ("UPDATE orders SET state = 'UNKNOWN'", Broken::UnknownOrder),
            (
                "UPDATE orders SET state = 'UNKNOWN_OWNER_ACKNOWLEDGED'",
                Broken::UnknownOrder,
            ),
            (
                "UPDATE broker_positions SET reconciling = 1",
                Broken::NotReconciled,
            ),
            (
                "UPDATE allocations SET open_qty = 5",
                Broken::AllocationMismatch,
            ),
            ("DELETE FROM lots", Broken::AllocationMismatch),
            (&unbalanced, Broken::UnbalancedEntry),
        ] {
            let db = healthy();
            db.db.execute(planted, []).unwrap();
            let mut expected = fault(broken, 1);
            if broken == Broken::UnbalancedEntry {
                expected.exposure = None;
            }
            assert_eq!(found(db), [expected], "{planted}");
        }
    }

    #[test]
    fn sells_that_fill_no_more_than_is_held_and_ended_ones_break_no_rule() {
        for allowed in [
            "UPDATE allocations SET executable_sell_qty = 4, working_qty = 4",
            "UPDATE orders SET side = 'SELL', filled_qty = 6",
            "UPDATE orders SET side = 'SELL', state = 'CANCELLED', filled_qty = 0",
        ] {
            let db = healthy();
            db.db.execute(allowed, []).unwrap();
            assert_eq!(found(db), [], "{allowed}");
        }
    }

    /// None of these can fill any more, so the 10 that each would sell are more than nothing.
    #[test]
    fn a_sell_that_has_ended_in_any_way_counts_for_nothing() {
        for state in [
            "NOT_SENT",
            "FILLED",
            "REJECTED",
            "CANCELLED",
            "EXPIRED",
            "OFF_PLATFORM_RESOLVED",
            "NOT_ACCEPTED",
        ] {
            let db = healthy();
            let sql = "UPDATE orders SET side = 'SELL', filled_qty = 0, state = ?1";
            db.db.execute(sql, [state]).unwrap();
            assert_eq!(found(db), [], "{state}");
        }
    }

    /// One order can be shared by two trades, and then each has its part of the execution.
    #[test]
    fn one_execution_in_two_trades_is_booked_once_in_each() {
        let db = healthy();
        db.db
            .execute_batch(
                "PRAGMA foreign_keys = 0; \
                 INSERT INTO ledger_entries (entry_id, event_id, book, venue, environment, \
                   account, ts_ns, kind, trade_id, exec_key) \
                 VALUES ('a', 'a', 'b', 'sim', 'paper', 'x', 0, 'FILL', 'one', 'x'), \
                        ('b', 'b', 'b', 'sim', 'paper', 'x', 0, 'FILL', 'two', 'x')",
            )
            .unwrap();
        assert_eq!(found(db), []);
    }

    /// The tables of years. What a rule costs grows with them and not with their square.
    #[test]
    fn the_rules_read_long_tables_in_few_steps() {
        let db = healthy();
        let key = trading::exposure().to_string();
        let sql = format!(
            "PRAGMA foreign_keys = 0; \
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 5000) \
             INSERT INTO allocations (allocation_id, exposure_key, trade_id, leg_id, structure, \
               policy, open_qty, avg_cost, protection_state, required_qty, working_qty, \
               executable_sell_qty) SELECT 'a' || i, '{key}', 't' || i, NULL, 'SINGLE', 'P', 2, \
               NULL, 'NONE', 0, 0, 0 FROM n; \
             WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < 9999) \
             INSERT INTO lots SELECT 'l' || i, 'a' || (i / 2 + 1), 't', NULL, 'x', 1, 1, '1', 0 \
               FROM n"
        );
        db.db.execute_batch(&sql).unwrap();
        let steps = |sql: &str| {
            let mut query = db.db.prepare(sql).unwrap();
            let mut rows = query.query([]).unwrap();
            assert!(rows.next().unwrap().is_none(), "{sql}");
            drop(rows);
            query.get_status(StatementStatus::VmStep)
        };
        for (broken, sql) in RULES {
            let steps = steps(sql);
            // About 50 for each of the 15,000 rows. The square would be more than 100 million.
            assert!(steps < 750_000, "{broken:?} takes {steps} steps");
        }
    }

    #[test]
    fn a_short_where_only_a_long_can_be_is_oversold() {
        let db = healthy();
        let short = "UPDATE lots SET qty_remaining = -1; UPDATE allocations SET open_qty = -1";
        db.db.execute_batch(short).unwrap();
        assert_eq!(found(db), [fault(Broken::Oversold, 1)]);
    }

    #[test]
    fn the_net_of_a_receipt_is_its_gross_less_its_fees() {
        let mut db = healthy();
        let mut wrong = trading::receipt(ReceiptStatus::Final);
        wrong.figures.net = trading::usd(182);
        db.apply(Event::ReceiptIssued(wrong)).unwrap();
        assert_eq!(found(db), [fault(Broken::AllocationMismatch, 1)]);
    }

    #[test]
    fn an_execution_counts_once_in_its_trade_until_a_reversal_takes_it_back() {
        let mut db = healthy();
        let entry = |kind| {
            let accounts = [LedgerAccount::Cash, LedgerAccount::RealizedPnl];
            trading::entry(kind, accounts, [trading::usd(1_600); 2])
        };
        let key = || trading::exec("E1", 1);
        db.apply(entry(EntryKind::Fill(key()))).unwrap();
        let reader = Reader(db.db);
        assert_eq!(reader.faults().unwrap(), [fault(Broken::BookedTwice, 1)]);
        db.db = reader.0;
        db.apply(entry(EntryKind::Reversal(key()))).unwrap();
        // The correction of an execution has a key of its own.
        db.apply(entry(EntryKind::Fill(trading::exec("E1", 2))))
            .unwrap();
        assert_eq!(found(db), []);
    }

    #[test]
    fn what_cannot_be_counted_is_an_error_and_never_healthy() {
        let db = healthy();
        db.db
            .execute_batch("PRAGMA foreign_keys = 0; DROP TABLE lots")
            .unwrap();
        Reader(db.db).faults().unwrap_err();
    }
}

#[cfg(test)]
mod model;
