//! What the statistics are worked out from (28 §5): the ended trades of a book, and the signals that
//! became none.

use super::{Moment, ReadError, ReasonRow, TRADES, TradeRow, reason, trade, word};
use intellect_core::calendar::ZoneName;
use intellect_core::enums::Book;
use intellect_core::time::TsNs;
use rusqlite::params;
use std::collections::BTreeMap;

const BLOCKED: &str = "SELECT reason_code, gates_json -> '$.reason.evidence', count(*), \
     max(decision_id) FROM decisions WHERE outcome = 'SUPPRESSED' AND scanner_id IS NOT NULL \
     AND book = ?1 AND (?2 IS NULL OR ts_ns >= ?2) GROUP BY reason_code ORDER BY 3 DESC, 1";

impl Moment<'_> {
    /// The trades with a receipt that have not ended before this time, in the order in which they
    /// ended and then by their ids. Those that wait for their final receipt come last. No book asks
    /// for all of them.
    pub fn ended(
        &self,
        book: Option<Book>,
        since: Option<TsNs>,
    ) -> Result<Vec<TradeRow>, ReadError> {
        let sql = format!(
            "{TRADES} AND r.receipt_id IS NOT NULL AND (?1 IS NULL OR t.book = ?1) \
             AND (?2 IS NULL OR t.closed_ts IS NULL OR t.closed_ts >= ?2) \
             ORDER BY t.closed_ts IS NULL, t.closed_ts, t.trade_id"
        );
        let values = params![book.map(|book| book.to_string()), since.map(|at| at.0)];
        self.all(&sql, values, trade)
    }

    /// How many signals of a book each reason has kept from an order since this time, the most
    /// frequent one first. The evidence is that of its newest signal: beside `max` SQLite gives the
    /// other columns of that row.
    pub fn blocked(
        &self,
        book: Book,
        since: Option<TsNs>,
    ) -> Result<Vec<(ReasonRow, u32)>, ReadError> {
        let values = params![book.to_string(), since.map(|at| at.0)];
        let found = self.all(BLOCKED, values, |row| Ok((reason(row, 0)?, row.get(2)?)))?;
        // A suppressed Decision always names its reason.
        let named = found.into_iter();
        Ok(named
            .filter_map(|(reason, count)| Some((reason?, count)))
            .collect())
    }

    /// The `time_zone` of each version of each strategy.
    pub fn time_zones(&self) -> Result<BTreeMap<(String, u32), ZoneName>, ReadError> {
        let sql = "SELECT v.id, v.version, v.body_json ->> '$.time_zone' \
                   FROM definition_versions AS v JOIN definitions AS d ON d.id = v.id \
                   WHERE d.kind = 'STRATEGY' AND v.body_json ->> '$.time_zone' IS NOT NULL";
        let zones = self.all(sql, [], |row| {
            Ok(((row.get(0)?, row.get(1)?), word(row, 2)?))
        });
        Ok(zones?.into_iter().collect())
    }
}

#[cfg(test)]
mod tests;
