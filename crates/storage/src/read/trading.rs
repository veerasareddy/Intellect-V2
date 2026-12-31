//! What the pages read of the trades (19 §4): each row with what stands beside it in other tables.
//!
//! An answer reads several tables, so it reads them at one `Moment`. A row holds the values of
//! `core`; a state stands there by its name, because the tables have no more of it.

pub mod decisions;
pub mod summary;

use super::{Cause, ReadError, Reader, records};
use decisions::read_json;
use intellect_core::contract::{ContractId, ExposureKey, Holding};
use intellect_core::definition::DefinitionVersion;
use intellect_core::enums::{
    Book, ManagementPolicy, OrderRole, Shield, Side, TradeOrigin, VogOutcome,
};
use intellect_core::event::{Event, EventType, ReceiptIssued, Record, StudyBars};
use intellect_core::id::{
    DecisionId, IdError, IdempotencyKey, OrderId, ReceiptId, TradeId, canonical_text,
};
use intellect_core::num::{CurrencyCode, Money, Pct, Px, Qty};
use intellect_core::reason::ReasonCode;
use intellect_core::scope::{AccountRef, ExecKey};
use intellect_core::signal_types::{Decision, ScannerRef, StrategyRef};
use intellect_core::time::TsNs;
use intellect_core::trading_types::{OrderMark, RejectClass, ShieldState, VenueText};
use rusqlite::types::Type;
use rusqlite::{Error, Params, Row, Transaction, params};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::str::FromStr;

/// The tables as they are at one moment. A commit that comes meanwhile is in none of its answers.
/// While it is there the write-ahead log cannot shrink, so it lives for one answer only.
pub struct Moment<'a>(Transaction<'a>);

/// Which trades a list asks for. `None` asks for all.
#[derive(Clone, Debug, Default)]
pub struct TradesAsked {
    /// Those before this one in the list.
    pub before: Option<TradeId>,
    pub book: Option<Book>,
    pub strategy: Option<String>,
    pub scanner: Option<String>,
    /// Opened from the first time on and before the second one.
    pub opened: Option<[TsNs; 2]>,
}

/// A reason as it stands in two columns: its evidence in JSON does not say its kinds (05 §5).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReasonRow {
    pub code: ReasonCode,
    pub evidence: Map<String, Value>,
}

/// What the configuration said when a trade was decided, and what was changed since (REQ-CFG-009,
/// -010). A value in it does not say its kind.
#[derive(Clone, Debug)]
pub struct ConfigReceiptRow {
    pub config_version: u64,
    pub config_hash: String,
    pub resolved: BTreeMap<String, ResolvedRow>,
    /// The fields whose new value was not in force yet.
    pub waiting: Vec<String>,
    /// The oldest first.
    pub adjustments: Vec<AdjustmentRow>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ResolvedRow {
    pub value: Value,
    pub source: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AdjustmentRow {
    pub field: String,
    pub configured: Value,
    pub applied: Value,
    pub reason_code: ReasonCode,
}

/// A trade with its share, its shield, its current receipt and the time of its decision.
#[derive(Clone, Debug)]
pub struct TradeRow {
    pub trade_id: TradeId,
    pub book: Book,
    pub account: AccountRef,
    pub continues: Option<TradeId>,
    pub origin: TradeOrigin,
    pub policy: ManagementPolicy,
    pub strategy: Option<StrategyRef>,
    pub scanner: Option<ScannerRef>,
    pub decision_id: Option<DecisionId>,
    pub decided: Option<TsNs>,
    pub state: String,
    pub abandoned: Option<ReasonRow>,
    pub shield: Option<Shield>,
    pub shield_state: Option<ShieldState>,
    pub target_pct: Option<Pct>,
    pub config_version: u64,
    pub vix_at_entry: Option<Px>,
    pub opened: Option<TsNs>,
    pub closed: Option<TsNs>,
    /// `None` before the first order.
    pub share: Option<ShareRow>,
    pub receipt: Option<ReceiptIssued>,
}

/// What a trade holds in an account, and what protects it.
#[derive(Clone, Debug)]
pub struct ShareRow {
    pub exposure: ExposureKey,
    /// Plus is long, minus is short.
    pub open_qty: Qty,
    pub avg_cost: Option<Px>,
    pub protection: String,
    pub required: u32,
    pub working: u32,
    pub waits_for: Option<ReasonRow>,
    /// The order that the venue rejected, in SLOW_RETRY and CANNOT_PLACE.
    pub failed: Option<OrderId>,
    pub next_try: Option<TsNs>,
    pub target: Option<Px>,
    /// The broker and the trades differ on this contract.
    pub reconciling: bool,
}

/// An order with the contract that it was sent for.
#[derive(Clone, Debug)]
pub struct OrderRow {
    pub order_id: OrderId,
    pub trade_id: TradeId,
    pub book: Book,
    pub account: AccountRef,
    pub contract: ContractId,
    /// That of its trade (19 §4, ADR-0060).
    pub origin: TradeOrigin,
    pub role: OrderRole,
    pub mark: Option<OrderMark>,
    pub side: Side,
    pub qty: NonZeroU32,
    pub filled_qty: u32,
    pub limit_px: Option<Px>,
    pub avg_px: Option<Px>,
    pub created: TsNs,
    pub state: String,
    pub not_sent: Option<ReasonRow>,
    pub reject: Option<RejectRow>,
    /// What the venue wrote when it was cancelled.
    pub cancel_code: Option<String>,
    pub cancel_text: Option<VenueText>,
    /// What it still holds of its reservation. `None` once that is given back.
    pub held: Option<Money>,
    /// It can still fill (08 §Order).
    pub is_live: bool,
}

#[derive(Clone, Debug)]
pub struct RejectRow {
    pub reason: ReasonRow,
    pub class: Option<RejectClass>,
    pub venue_text: Option<VenueText>,
}

/// What one execution opened for one trade, as the ledger has it (09 §3).
#[derive(Clone, Debug)]
pub struct LotRow {
    pub trade_id: TradeId,
    /// Plus is long, minus is short, and so is what remains.
    pub qty_open: Qty,
    pub qty_remaining: Qty,
    /// `None` while its money cannot be booked.
    pub cost: Option<Px>,
}

/// What a trade has of an execution as its last correction says, or the end of a position at its
/// expiry.
#[derive(Clone, Debug)]
pub struct ExecutionRow {
    pub key: ExecKey,
    pub order_id: Option<OrderId>,
    pub trade_id: Option<TradeId>,
    pub native_contract: String,
    pub contract: Option<ContractId>,
    pub side: Side,
    pub qty: Qty,
    pub px: Option<Px>,
    /// The venue's time of its first report, or that of the record (09 §3). A correction keeps it.
    pub at: TsNs,
    pub is_expiry: bool,
}

/// The bars that were kept for the study of a trade (10 §3c).
#[derive(Debug)]
pub struct WindowRow {
    pub instrument: StudyBars,
    pub option: StudyBars,
}

impl Reader {
    pub fn moment(&mut self) -> Result<Moment<'_>, ReadError> {
        self.0.transaction().map(Moment).map_err(not_read)
    }
}

fn not_read(error: Error) -> ReadError {
    ReadError(Cause::Trading(error))
}

const TRADES: &str = "SELECT t.trade_id, t.book, t.venue, t.environment, t.account, \
     t.continuation_of, t.origin, t.policy, t.strategy_id, t.strategy_version, t.scanner_id, \
     t.scanner_version, t.decision_id, d.ts_ns, t.state, t.abandon_reason, \
     t.abandon_evidence_json, t.shield, h.shield, t.target_pct, t.config_version, t.vix_at_entry, \
     t.opened_ts, t.closed_ts, r.payload, a.exposure_key, a.open_qty, a.avg_cost, \
     a.protection_state, a.required_qty, a.working_qty, a.wait_reason, a.wait_evidence_json, \
     a.failed_order_id, a.next_try_ts, a.target_px, coalesce(b.reconciling, 0) \
     FROM trades AS t \
     LEFT JOIN decisions AS d ON d.decision_id = t.decision_id \
     LEFT JOIN shield_state AS h ON h.trade_id = t.trade_id \
     LEFT JOIN receipts AS r ON r.receipt_id = t.receipt_id AND r.revision = \
     (SELECT max(revision) FROM receipts WHERE receipt_id = t.receipt_id) \
     LEFT JOIN allocations AS a ON a.trade_id = t.trade_id \
     LEFT JOIN broker_positions AS b ON b.exposure_key = a.exposure_key \
     WHERE t.structure = 'SINGLE'";

/// An order that has ended cannot fill any more (08 §Order). One that the owner settled with the
/// broker still can, while its watch holds what it held.
const ORDERS: &str = "SELECT * FROM (SELECT o.order_id, o.trade_id, n.venue, n.environment, \
     n.account, c.contract_id, t.book, o.role, o.mark, o.side, o.qty, o.filled_qty, o.limit_px, \
     o.avg_px, o.created_ts, o.state, o.not_sent_reason, o.not_sent_evidence_json, \
     o.reject_reason, o.reject_evidence_json, o.reject_class, o.reject_venue_text, \
     iif(e.state = 'HELD', e.risk_amount, NULL), \
     o.state NOT IN ('NOT_SENT', 'FILLED', 'REJECTED', 'CANCELLED', 'EXPIRED', 'NOT_ACCEPTED') \
     AND (o.state <> 'OFF_PLATFORM_RESOLVED' OR e.state = 'HELD') AS is_live, o.updated_ts, \
     o.cancel_code, o.cancel_text, t.origin \
     FROM orders AS o \
     JOIN trades AS t ON t.trade_id = o.trade_id \
     JOIN order_contract_refs AS c ON c.order_id = o.order_id \
     JOIN native_order_ids AS n ON n.order_id = o.order_id \
     JOIN exposure_reservations AS e ON e.reservation_id = o.order_id \
     WHERE t.structure = 'SINGLE')";

/// The reports of one execution. The venue's time of the first one stays, and so does its place
/// among those of the same second (09 §3).
fn executions(qty: &str, px: &str) -> String {
    format!(
        "SELECT venue, environment, account, native_exec_id, correction_seq, order_id, trade_id, \
         native_contract, contract_id, side, {qty}, {px}, \
         (SELECT coalesce(venue_ts_ns, ts_ns) {REPORTS} ORDER BY y.correction_seq LIMIT 1) AS at, \
         expiry_outcome IS NOT NULL, \
         (SELECT ts_ns {REPORTS} ORDER BY y.correction_seq LIMIT 1) AS heard FROM executions AS x"
    )
}

/// All reports of the execution of `x`.
const REPORTS: &str = "FROM executions AS y WHERE y.venue = x.venue \
     AND y.environment = x.environment AND y.account = x.account \
     AND y.native_exec_id = x.native_exec_id";

const IN_ORDER: &str = "ORDER BY at, heard, native_exec_id";

impl Moment<'_> {
    /// The `seq` of the newest record that the tables hold, 0 for an empty journal.
    pub fn seq(&self) -> Result<u64, ReadError> {
        let sql = "SELECT coalesce(max(seq), 0) FROM journal";
        let seq = self.0.query_row(sql, [], |row| row.get(0));
        seq.map_err(not_read)
    }

    /// The first `limit` trades that `fits` takes, the newest first.
    pub fn trades(
        &self,
        asked: &TradesAsked,
        limit: usize,
        fits: impl Fn(&TradeRow) -> bool,
    ) -> Result<Vec<TradeRow>, ReadError> {
        let sql = format!(
            "{TRADES} AND (?1 IS NULL OR t.trade_id < ?1) AND (?2 IS NULL OR t.book = ?2) \
             AND (?3 IS NULL OR t.strategy_id = ?3) AND (?4 IS NULL OR t.scanner_id = ?4) \
             AND (?5 IS NULL OR (t.opened_ts >= ?5 AND t.opened_ts < ?6)) \
             ORDER BY t.trade_id DESC"
        );
        let values = params![
            asked
                .before
                .as_ref()
                .map(|id| canonical_text(id.as_bytes())),
            asked.book.map(|book| book.to_string()),
            asked.strategy,
            asked.scanner,
            asked.opened.map(|[from, _]| from.0),
            asked.opened.map(|[_, to]| to.0),
        ];
        let read = || {
            let mut query = self.0.prepare(&sql)?;
            let mut rows = query.query(values)?;
            let mut trades = Vec::new();
            while trades.len() < limit
                && let Some(row) = rows.next()?
            {
                let trade = trade(row)?;
                if fits(&trade) {
                    trades.push(trade);
                }
            }
            Ok(trades)
        };
        read().map_err(not_read)
    }

    pub fn trade(&self, trade_id: &TradeId) -> Result<Option<TradeRow>, ReadError> {
        let sql = format!("{TRADES} AND t.trade_id = ?1");
        let id = canonical_text(trade_id.as_bytes());
        Ok(self.all(&sql, [id], trade)?.pop())
    }

    /// The trades that have not ended, all that hold something, and those that began or ended at
    /// this time or later. The newest first.
    pub fn trades_since(&self, since: TsNs) -> Result<Vec<TradeRow>, ReadError> {
        let sql = format!(
            "{TRADES} AND (t.state NOT IN ('CLOSED_FINAL', 'ABANDONED') OR a.open_qty <> 0 \
             OR t.closed_ts >= ?1 OR t.trade_id >= ?2) ORDER BY t.trade_id DESC"
        );
        self.all(&sql, params![since.0, first_id(since)], trade)
    }

    /// The trades that a record after this one changed, whatever day they are of. The newest first.
    pub fn trades_after(&self, seq: u64) -> Result<Vec<TradeRow>, ReadError> {
        let sql = format!(
            "{TRADES} AND unhex(replace(t.trade_id, '-', '')) IN (SELECT correlation_id \
             FROM journal WHERE seq > ?1 AND type <> ?2) ORDER BY t.trade_id DESC"
        );
        // It keeps bars and changes nothing of the trade.
        let window = EventType::TradeWindowCaptured.number();
        self.all(&sql, params![seq, window], trade)
    }

    /// From the record of the Decision to that of the first execution of the trade, on the clock
    /// for latency. It begins anew with each start of the engine, so beside the clock of the day it
    /// is wrong then by all the time that the earlier run had lasted, and there is no value.
    pub fn signal_to_fill_ms(&self, trade: &TradeRow) -> Result<Option<u64>, ReadError> {
        let Some(decision_id) = &trade.decision_id else {
            return Ok(None);
        };
        let clocks = |row: &Row<'_>| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?));
        let sql = "SELECT ts_ns, mono_ns FROM journal WHERE idempotency_key = ?1 AND type = ?2";
        let key = IdempotencyKey::of(decision_id.as_bytes());
        let kind = EventType::DecisionRecorded.number();
        let decided = self.all(sql, params![key.as_bytes(), kind], clocks)?.pop();
        let sql = "SELECT ts_ns, mono_ns FROM journal WHERE correlation_id = ?1 AND type = ?2 \
                   ORDER BY seq LIMIT 1";
        let kind = EventType::ExecutionConfirmed.number();
        let filled = self.all(sql, params![trade.trade_id.as_bytes(), kind], clocks)?;
        let (Some(decided), Some(filled)) = (decided, filled.first()) else {
            return Ok(None);
        };
        let (day, latency) = (filled.0 - decided.0, filled.1 - decided.1);
        let is_one_run = (day - latency).abs() < 1_000_000_000;
        let ms = u64::try_from(latency / 1_000_000).ok();
        Ok(ms.filter(|_| is_one_run && latency >= 0))
    }

    /// The orders that can still fill, and those that changed at this time or later. The newest
    /// first.
    pub fn orders_since(&self, since: TsNs) -> Result<Vec<OrderRow>, ReadError> {
        let sql = format!("{ORDERS} WHERE is_live OR updated_ts >= ?1 ORDER BY order_id DESC");
        self.all(&sql, [since.0], order)
    }

    /// Every order of these trades, the oldest first.
    pub fn orders_of(&self, trades: &[TradeId]) -> Result<Vec<OrderRow>, ReadError> {
        let sql = format!(
            "{ORDERS} WHERE trade_id IN (SELECT value FROM json_each(?1)) ORDER BY order_id"
        );
        self.all(&sql, [list(trades)], order)
    }

    /// What these trades have of each execution, the oldest first. A correction that no trade owns
    /// is none of the ledger, and a trade that has ended keeps its part (REQ-ACC-012): its last
    /// correction less what the trade before it has.
    pub fn executions_of(&self, trades: &[TradeId]) -> Result<Vec<ExecutionRow>, ReadError> {
        let before = format!(
            "qty - coalesce((SELECT y.qty {REPORTS} AND y.trade_id <> x.trade_id \
             AND y.correction_seq < x.correction_seq ORDER BY y.correction_seq DESC LIMIT 1), 0)"
        );
        let px = format!(
            "(SELECT y.px {REPORTS} AND y.trade_id IS NOT NULL ORDER BY y.correction_seq DESC LIMIT 1)"
        );
        let sql = format!(
            "{} WHERE trade_id IN (SELECT value FROM json_each(?1)) AND NOT EXISTS \
             (SELECT 1 {REPORTS} AND y.trade_id = x.trade_id \
             AND y.correction_seq > x.correction_seq) {IN_ORDER}",
            executions(&before, &px)
        );
        self.all(&sql, [list(trades)], execution)
    }

    /// What each execution opened for these trades, the oldest first.
    pub fn lots_of(&self, trades: &[TradeId]) -> Result<Vec<LotRow>, ReadError> {
        let sql = "SELECT trade_id, qty_open, qty_remaining, cost_px FROM lots \
                   WHERE trade_id IN (SELECT value FROM json_each(?1)) ORDER BY opened_ts, lot_id";
        self.all(sql, [list(trades)], |row| {
            Ok(LotRow {
                trade_id: id(row, 0, TradeId::from_bytes)?,
                qty_open: Qty::new(row.get(1)?),
                qty_remaining: Qty::new(row.get(2)?),
                cost: super::word(row, 3)?,
            })
        })
    }

    /// The executions that no trade owns, each by its last correction and the oldest first.
    pub fn unassigned(&self) -> Result<Vec<ExecutionRow>, ReadError> {
        let sql = format!(
            "{} WHERE trade_id IS NULL AND NOT EXISTS \
             (SELECT 1 {REPORTS} AND y.correction_seq > x.correction_seq) {IN_ORDER}",
            executions("qty", "px")
        );
        self.all(&sql, [], execution)
    }

    /// Every revision of a receipt, the oldest first.
    pub fn receipt(&self, receipt_id: &ReceiptId) -> Result<Vec<ReceiptIssued>, ReadError> {
        let sql = "SELECT payload FROM receipts WHERE receipt_id = ?1 ORDER BY revision";
        self.all(sql, [canonical_text(receipt_id.as_bytes())], |row| {
            unpacked(row, 0)
        })
    }

    /// The bars of a trade, `None` when none were kept.
    pub fn window(&self, trade_id: &TradeId) -> Result<Option<WindowRow>, ReadError> {
        let sql = "SELECT instrument_bars, option_bars FROM trade_windows WHERE trade_id = ?1";
        let row = |row: &Row<'_>| {
            Ok(WindowRow {
                instrument: unpacked(row, 0)?,
                option: unpacked(row, 1)?,
            })
        };
        let found = self.all(sql, [canonical_text(trade_id.as_bytes())], row);
        Ok(found?.pop())
    }

    /// The trades of one contract that are final and have no window yet, the oldest first (10 §3c).
    pub fn without_window(&self) -> Result<Vec<TradeId>, ReadError> {
        let sql = "SELECT trade_id FROM trades AS t \
                   WHERE state = 'CLOSED_FINAL' AND structure = 'SINGLE' AND NOT EXISTS \
                   (SELECT 1 FROM trade_windows AS w WHERE w.trade_id = t.trade_id) \
                   ORDER BY trade_id";
        self.all(sql, [], |row| id(row, 0, TradeId::from_bytes))
    }

    /// Every record of a trade with its `seq`, the oldest first (10 §2, `correlation_id`).
    pub fn records_of(&self, trade_id: &TradeId) -> Result<Vec<(u64, Record)>, ReadError> {
        records(&self.0, &super::of_correlation(), [trade_id.as_bytes()])
    }

    /// `None`: nobody decided the trade, or there is none.
    pub fn config_receipt(
        &self,
        trade_id: &TradeId,
    ) -> Result<Option<ConfigReceiptRow>, ReadError> {
        let sql = "SELECT config_version, config_hash, resolved_json, waiting_json, \
                   adjustments_json FROM config_receipts WHERE trade_id = ?1";
        let id = canonical_text(trade_id.as_bytes());
        let found = self.all(sql, [id], |row| {
            Ok(ConfigReceiptRow {
                config_version: row.get(0)?,
                config_hash: row.get(1)?,
                resolved: read_json(row, 2)?,
                waiting: read_json(row, 3)?,
                adjustments: read_json(row, 4)?,
            })
        });
        Ok(found?.pop())
    }

    pub fn order(&self, order_id: &OrderId) -> Result<Option<OrderRow>, ReadError> {
        let sql = format!("{ORDERS} WHERE order_id = ?1");
        let found = self.all(&sql, [canonical_text(order_id.as_bytes())], order);
        Ok(found?.pop())
    }

    /// A Decision as the journal has it, with the record's time. The table has no quote.
    pub fn recorded_decision(
        &self,
        decision_id: &DecisionId,
    ) -> Result<Option<(TsNs, Box<Decision>)>, ReadError> {
        let key = IdempotencyKey::of(decision_id.as_bytes());
        let found = records(&self.0, &super::by_key(), [key.as_bytes()])?;
        Ok(found
            .into_iter()
            .find_map(|(_, record)| match record.event {
                Event::DecisionRecorded(decision) => Some((record.ts_ns, Box::new(decision))),
                _ => None,
            }))
    }

    /// What the last check before the entry said of the strike (11). `None`: it was off or not
    /// reached, or there was no such Decision.
    pub fn vog(&self, decision_id: &DecisionId) -> Result<Option<VogOutcome>, ReadError> {
        let sql = "SELECT gates_json ->> '$.vog' FROM decisions WHERE decision_id = ?1";
        let id = canonical_text(decision_id.as_bytes());
        let found = self.all(sql, [id], |row| super::word(row, 0));
        Ok(found?.pop().flatten())
    }

    /// The name of every scanner and strategy, by its id.
    pub fn names(&self) -> Result<BTreeMap<String, String>, ReadError> {
        let named = self.all("SELECT id, name FROM definitions", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        });
        Ok(named?.into_iter().collect())
    }

    /// What the closed positions of each account have brought since this time, less all fees, as the
    /// ledger books it (09 §2), and whether in Dry Run.
    pub fn realized_since(&self, since: TsNs) -> Result<Vec<(AccountRef, bool, Money)>, ReadError> {
        let sql = "SELECT e.venue, e.environment, e.account, sum(l.credit - l.debit), \
                   e.book = 'DRY' \
                   FROM ledger_entries AS e JOIN ledger_lines AS l ON l.entry_id = e.entry_id \
                   WHERE e.ts_ns >= ?1 AND l.account_code IN \
                   ('PNL:REALIZED', 'FEES:COMMISSION', 'FEES:EXCHANGE') GROUP BY 1, 2, 3, 5";
        self.all(sql, [since.0], |row| {
            Ok((account(row, 0)?, row.get(4)?, usd(row.get(3)?)))
        })
    }

    fn all<T>(
        &self,
        sql: &str,
        values: impl Params,
        read: impl Fn(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<Vec<T>, ReadError> {
        let mut query = self.0.prepare(sql).map_err(not_read)?;
        let rows = query.query_map(values, |row| read(row)).map_err(not_read)?;
        rows.collect::<rusqlite::Result<_>>().map_err(not_read)
    }
}

/// The ids as a JSON list, for `json_each`.
fn list(trades: &[TradeId]) -> String {
    let ids = trades.iter().map(|id| canonical_text(id.as_bytes()));
    serde_json::json!(ids.collect::<Vec<_>>()).to_string()
}

/// The beginning of the text of every id that was drawn at this time or later: an id of version 7
/// starts with its milliseconds.
fn first_id(at: TsNs) -> String {
    let ms = at.0.max(0) / 1_000_000;
    format!("{:08x}-{:04x}", ms >> 16, ms & 0xffff)
}

fn trade(row: &Row<'_>) -> rusqlite::Result<TradeRow> {
    let strategy = definition(row, 8)?.map(|(id, version)| StrategyRef { id, version });
    let scanner = definition(row, 10)?.map(|(id, version)| ScannerRef { id, version });
    Ok(TradeRow {
        trade_id: id(row, 0, TradeId::from_bytes)?,
        book: word(row, 1)?,
        account: account(row, 2)?,
        continues: maybe_id(row, 5, TradeId::from_bytes)?,
        origin: word(row, 6)?,
        policy: word(row, 7)?,
        strategy,
        scanner,
        decision_id: maybe_id(row, 12, DecisionId::from_bytes)?,
        decided: ts(row, 13)?,
        state: row.get(14)?,
        abandoned: reason(row, 15)?,
        shield: super::word(row, 17)?,
        shield_state: super::word(row, 18)?,
        target_pct: super::word(row, 19)?,
        config_version: row.get(20)?,
        vix_at_entry: super::word(row, 21)?,
        opened: ts(row, 22)?,
        closed: ts(row, 23)?,
        receipt: match row.get_ref(24)? {
            rusqlite::types::ValueRef::Null => None,
            _ => Some(unpacked(row, 24)?),
        },
        share: match row.get::<_, Option<String>>(25)? {
            None => None,
            Some(exposure) => Some(share(row, &exposure)?),
        },
    })
}

fn share(row: &Row<'_>, exposure: &str) -> rusqlite::Result<ShareRow> {
    let exposure = exposure_of(exposure).ok_or_else(|| wrong(25, "not an exposure"))?;
    Ok(ShareRow {
        exposure,
        open_qty: Qty::new(row.get(26)?),
        avg_cost: super::word(row, 27)?,
        protection: row.get(28)?,
        required: row.get(29)?,
        working: row.get(30)?,
        waits_for: reason(row, 31)?,
        failed: maybe_id(row, 33, OrderId::from_bytes)?,
        next_try: ts(row, 34)?,
        target: super::word(row, 35)?,
        reconciling: row.get(36)?,
    })
}

/// The account and what it holds: a contract, or shares that were delivered.
fn exposure_of(text: &str) -> Option<ExposureKey> {
    let mut parts = text.match_indices(':');
    let (end, _) = parts.nth(2)?;
    let (account, holding) = (text.get(..end)?, text.get(end + 1..)?);
    let holding = match holding.strip_prefix("STK:") {
        Some(underlying) => Holding::DeliveredStock(underlying.parse().ok()?),
        None => Holding::Contract(holding.parse().ok()?),
    };
    let account = account.parse().ok()?;
    let exposure = ExposureKey { account, holding };
    (exposure.full_text() == text).then_some(exposure)
}

fn order(row: &Row<'_>) -> rusqlite::Result<OrderRow> {
    let (class, text) = (super::word(row, 20)?, row.get::<_, Option<String>>(21)?);
    Ok(OrderRow {
        order_id: id(row, 0, OrderId::from_bytes)?,
        trade_id: id(row, 1, TradeId::from_bytes)?,
        account: account(row, 2)?,
        contract: word(row, 5)?,
        book: word(row, 6)?,
        role: word(row, 7)?,
        mark: super::word(row, 8)?,
        side: word(row, 9)?,
        qty: row.get(10)?,
        filled_qty: row.get(11)?,
        limit_px: super::word(row, 12)?,
        avg_px: super::word(row, 13)?,
        created: TsNs(row.get(14)?),
        state: row.get(15)?,
        not_sent: reason(row, 16)?,
        reject: reason(row, 18)?.map(|reason| RejectRow {
            reason,
            class,
            venue_text: text.map(VenueText),
        }),
        cancel_code: row.get(25)?,
        cancel_text: row.get::<_, Option<String>>(26)?.map(VenueText),
        origin: word(row, 27)?,
        held: row.get::<_, Option<i64>>(22)?.map(usd),
        is_live: row.get(23)?,
    })
}

/// The tables hold no other currency (10 §3).
fn usd(micros: i64) -> Money {
    Money::from_micros(micros.into(), CurrencyCode::Usd)
}

fn execution(row: &Row<'_>) -> rusqlite::Result<ExecutionRow> {
    let (native, correction): (String, NonZeroU32) = (row.get(3)?, row.get(4)?);
    let key = ExecKey::new(account(row, 0)?, &native, correction);
    let (side, qty): (Side, i64) = (word(row, 9)?, row.get(10)?);
    // A correction can take back more than its trade had.
    let side = match side {
        Side::Buy if qty < 0 => Side::Sell,
        Side::Sell if qty < 0 => Side::Buy,
        side => side,
    };
    Ok(ExecutionRow {
        key: key.map_err(|error| wrong(3, error))?,
        order_id: maybe_id(row, 5, OrderId::from_bytes)?,
        trade_id: maybe_id(row, 6, TradeId::from_bytes)?,
        native_contract: row.get(7)?,
        contract: super::word(row, 8)?,
        side,
        qty: Qty::new(qty.saturating_abs()),
        px: super::word(row, 11)?,
        at: TsNs(row.get(12)?),
        is_expiry: row.get(13)?,
    })
}

fn ts(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<TsNs>> {
    Ok(row.get::<_, Option<i64>>(column)?.map(TsNs))
}

/// The three columns of an account from this one on.
fn account(row: &Row<'_>, column: usize) -> rusqlite::Result<AccountRef> {
    let part = |after| row.get::<_, String>(column + after);
    let text = format!("{}:{}:{}", part(0)?, part(1)?, part(2)?);
    text.parse().map_err(|error| wrong(column, error))
}

/// A definition in its two columns from this one on.
fn definition<T>(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<(T, DefinitionVersion)>>
where
    T: FromStr<Err: std::error::Error + Send + Sync + 'static>,
{
    let Some(id) = super::word(row, column)? else {
        return Ok(None);
    };
    let version = DefinitionVersion::new(row.get(column + 1)?);
    Ok(Some((
        id,
        version.map_err(|error| wrong(column + 1, error))?,
    )))
}

/// A reason in its two columns from this one on.
fn reason(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<ReasonRow>> {
    let Some(code) = super::word(row, column)? else {
        return Ok(None);
    };
    let text: String = row.get(column + 1)?;
    let evidence = serde_json::from_str(&text).map_err(|error| wrong(column + 1, error))?;
    Ok(Some(ReasonRow { code, evidence }))
}

fn unpacked<T: DeserializeOwned>(row: &Row<'_>, column: usize) -> rusqlite::Result<T> {
    let bytes: Vec<u8> = row.get(column)?;
    postcard::from_bytes(&bytes).map_err(|error| wrong(column, error))
}

/// One of a closed list of words, or another value by its text, where the table always has one.
fn word<T>(row: &Row<'_>, column: usize) -> rusqlite::Result<T>
where
    T: FromStr<Err: std::error::Error + Send + Sync + 'static>,
{
    super::word(row, column)?.ok_or_else(|| wrong(column, "no value"))
}

fn id<T>(
    row: &Row<'_>,
    column: usize,
    read: fn([u8; 16]) -> Result<T, IdError>,
) -> rusqlite::Result<T> {
    maybe_id(row, column, read)?.ok_or_else(|| wrong(column, "no id"))
}

fn maybe_id<T>(
    row: &Row<'_>,
    column: usize,
    read: fn([u8; 16]) -> Result<T, IdError>,
) -> rusqlite::Result<Option<T>> {
    let Some(text) = row.get::<_, Option<String>>(column)? else {
        return Ok(None);
    };
    let number = u128::from_str_radix(&text.replace('-', ""), 16);
    let number = number.map_err(|error| wrong(column, error))?;
    let read = read(number.to_be_bytes());
    read.map(Some).map_err(|error| wrong(column, error))
}

/// The engine never stores such a value, so the file was changed by another hand.
fn wrong(column: usize, error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Error {
    Error::FromSqlConversionFailure(column, Type::Text, error.into())
}

#[cfg(test)]
mod tests;
