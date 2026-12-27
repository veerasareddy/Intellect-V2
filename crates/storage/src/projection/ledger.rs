//! What the broker reported, and the money that follows from it: `executions`, `broker_positions`,
//! `ledger_entries`, `ledger_lines` and `receipts` (10 §3, 09).
//!
//! A broker fact is stored as it came. Nothing about it can fail the commit but a key that the
//! engine should have known.

use super::orders::{fill, text_of_order};
use super::trades::{contract_of, no_trade, text_of};
use super::{change_row, contradiction, micros, seq_of};
use crate::journal::encoded;
use intellect_core::contract::ExposureKey;
use intellect_core::enums::Side;
use intellect_core::event::{
    BrokerFact, BrokerPositionObserved, EventType, ExecutionConfirmed, LedgerEntryPosted,
    ReceiptIssued, Record,
};
use intellect_core::id::canonical_text;
use intellect_core::num::{Money, Px, Qty};
use intellect_core::scope::ExecKey;
use intellect_core::time::TsNs;
use intellect_core::trading_types::{
    EntryKind, ExecutionReport, ExpiryReport, LedgerLine, PositionReport, Posting, ReceiptReturn,
    ReportedContract,
};
use rusqlite::{OptionalExtension, Transaction, params};
use std::num::NonZeroU32;

/// What an execution and an outcome at expiry have in common: a row of `executions`.
struct Executed<'a> {
    key: &'a ExecKey,
    order_id: Option<String>,
    contract: &'a ReportedContract,
    side: Side,
    qty: i64,
    px: Option<Px>,
    venue_ts: Option<TsNs>,
}

impl<'a> Executed<'a> {
    fn by_a_trade(execution: &'a ExecutionReport, order_id: Option<String>) -> Self {
        let ExecutionReport {
            key,
            ids: _,
            contract,
            side,
            qty,
            px,
            venue_ts,
        } = execution;
        Self {
            key,
            order_id,
            contract,
            side: *side,
            qty: qty.get(),
            px: Some(*px),
            venue_ts: *venue_ts,
        }
    }

    /// The end of a position closes it: a long one like a sale, a short one like a purchase.
    fn by_expiry(report: &'a ExpiryReport, px: Option<Px>) -> Self {
        let ExpiryReport {
            key,
            contract,
            qty,
            outcome: _,
            venue_ts,
        } = report;
        let was_short = *qty < Qty::new(0);
        Self {
            key,
            order_id: None,
            contract,
            side: if was_short { Side::Buy } else { Side::Sell },
            // A venue's number never fails the commit, not even the one that has no opposite.
            qty: qty.get().saturating_abs(),
            px,
            venue_ts: *venue_ts,
        }
    }
}

/// `corrects` is the `correction_seq` that this report replaces.
pub(super) fn confirm(
    tx: &Transaction,
    record: &Record,
    confirmed: &ExecutionConfirmed,
    corrects: Option<NonZeroU32>,
) -> rusqlite::Result<()> {
    let ExecutionConfirmed { fact, trade_id } = confirmed;
    let row = match fact {
        BrokerFact::Fill { execution, order } => {
            fill(tx, record, order, &execution.ids.host_ids)?;
            Executed::by_a_trade(execution, Some(text_of_order(&order.order_id)))
        }
        BrokerFact::Unmatched(execution) => Executed::by_a_trade(execution, None),
        BrokerFact::Expiry { report, closed_at } => {
            Executed::by_expiry(report, closed_at.map(|closed| closed.price))
        }
    };
    // What nobody owns says nothing about an execution or an end that a trade has booked already.
    let of_nobody = row.order_id.is_none() && trade_id.is_none();
    if of_nobody && owner_of(tx, row.key)?.flatten().is_some() {
        return Ok(());
    }
    let account = row.key.account();
    let values = params![
        account.venue().to_string(),
        account.environment().to_string(),
        account.number(),
        row.key.native_exec_id(),
        row.key.correction_seq().get(),
        corrects.map(NonZeroU32::get),
        row.order_id,
        trade_id.as_ref().map(text_of),
        row.contract.native,
        row.contract.holding.as_ref().and_then(contract_of),
        row.side.to_string(),
        row.qty,
        row.px.map(|px| px.to_string()),
        record.ts_ns.0,
        row.venue_ts.map(|ts| ts.0),
    ];
    // The venue can report an execution before the engine knows its order. The ledger books what
    // the record with the order says, at the time of the first one (08 T-FSM-243).
    let sql = "INSERT INTO executions \
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, \
               NULL, NULL, NULL) \
               ON CONFLICT (venue, environment, account, native_exec_id, correction_seq) \
               DO UPDATE SET corrects_seq = excluded.corrects_seq, order_id = excluded.order_id, \
               trade_id = excluded.trade_id, native_contract = excluded.native_contract, \
               contract_id = excluded.contract_id, side = excluded.side, qty = excluded.qty, \
               px = excluded.px WHERE executions.order_id IS NULL";
    let has_order = format!(
        "the order of execution {}, correction {}, is known already",
        row.key.native_exec_id(),
        row.key.correction_seq()
    );
    change_row(tx, &has_order, sql, values)
}

/// The trade of an execution, `Some(None)` when nobody owns it and `None` when there is no such
/// execution.
pub(super) fn owner_of(
    tx: &Transaction,
    key: &ExecKey,
) -> rusqlite::Result<Option<Option<String>>> {
    let account = key.account();
    let values = params![
        account.venue().to_string(),
        account.environment().to_string(),
        account.number(),
        key.native_exec_id(),
        key.correction_seq().get(),
    ];
    let sql = "SELECT trade_id FROM executions WHERE venue = ?1 AND environment = ?2 \
               AND account = ?3 AND native_exec_id = ?4 AND correction_seq = ?5";
    tx.query_row(sql, values, |row| row.get(0)).optional()
}

/// The id of an entry is that of its record.
pub(super) fn post(
    tx: &Transaction,
    record: &Record,
    posted: &LedgerEntryPosted,
) -> rusqlite::Result<()> {
    let LedgerEntryPosted {
        account,
        book,
        trade_id,
        kind,
        lines,
    } = posted;
    let id = canonical_text(record.event_id.as_bytes());
    // Nothing balances nothing, and an entry that moves no money says nothing.
    if lines.is_empty() {
        return Err(contradiction(format!("ledger entry {id} has no lines")));
    }
    if !is_balanced(lines) {
        let message = format!("the debits of ledger entry {id} are not its credits");
        return Err(contradiction(message));
    }
    let key = match kind {
        EntryKind::Fill(key)
        | EntryKind::Reversal(key)
        | EntryKind::Fee(key)
        | EntryKind::FeeEstimate(key)
        | EntryKind::FeeCorrection(key)
        // The settlement price stands at its execution.
        | EntryKind::Settlement { key, underlying: _ } => Some(key.full_text()),
        EntryKind::Deposit | EntryKind::Withdrawal => None,
    };
    let values = params![
        id,
        book.to_string(),
        account.venue().to_string(),
        account.environment().to_string(),
        account.number(),
        record.ts_ns.0,
        kind.to_string(),
        trade_id.as_ref().map(text_of),
        key,
    ];
    let sql = "INSERT INTO ledger_entries VALUES (?1, ?1, ?2, ?3, ?4, ?5, 'USD', ?6, ?7, ?8, ?9)";
    tx.execute(sql, values)?;
    let sql = "INSERT INTO ledger_lines VALUES (?1, ?2, ?3, ?4, ?5)";
    for (line_no, line) in (1_i64..).zip(lines) {
        let (debit, credit) = match line.amount {
            Posting::Debit(amount) => (micros(amount)?, 0),
            Posting::Credit(amount) => (0, micros(amount)?),
        };
        let values = params![id, line_no, line.account.to_string(), debit, credit];
        tx.execute(sql, values)?;
    }
    Ok(())
}

/// The account has checked this before it wrote the record. It is checked once more here, where a
/// mistake still keeps the entry out of the books (10 §4, REQ-ACC-002).
fn is_balanced(lines: &[LedgerLine]) -> bool {
    let sum = lines
        .iter()
        .try_fold(0_i128, |sum, line| match line.amount {
            Posting::Debit(amount) => sum.checked_add(amount.micros()),
            Posting::Credit(amount) => sum.checked_sub(amount.micros()),
        });
    sum == Some(0)
}

/// The newest report of a contract replaces the one before it.
pub(super) fn observe(
    tx: &Transaction,
    record: &Record,
    observed: &BrokerPositionObserved,
) -> rusqlite::Result<()> {
    let BrokerPositionObserved {
        account,
        position,
        source,
        after_exec_seq,
    } = observed;
    let PositionReport {
        contract,
        qty,
        avg_cost,
    } = position;
    let account_text = account.full_text();
    // What V2 cannot trade has no other name than the one that the venue gives it.
    let exposure = match &contract.holding {
        Some(holding) => format!("{account_text}:{holding}"),
        None => format!("{account_text}:{}", contract.native),
    };
    let sql = "SELECT EXISTS (SELECT 1 FROM broker_positions WHERE exposure_key = ?1)";
    let is_known: bool = tx.query_row(sql, [&exposure], |row| row.get(0))?;
    // The engine can miss the shares of a trade before the broker names the contract at all. A row
    // that is there keeps its mark.
    let reconciling = match &contract.holding {
        Some(holding) if !is_known => {
            let account = account.clone();
            let holding = holding.clone();
            is_reconciling(tx, &ExposureKey { account, holding })?
        }
        _ => false,
    };
    let values = params![
        exposure,
        account.venue().to_string(),
        account.environment().to_string(),
        account.number(),
        contract.native,
        contract.holding.as_ref().and_then(contract_of),
        qty.get(),
        avg_cost.map(|px| px.to_string()),
        after_exec_seq,
        record.ts_ns.0,
        source.to_string(),
        reconciling,
    ];
    let sql = "INSERT INTO broker_positions \
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12) \
               ON CONFLICT (exposure_key) DO UPDATE SET \
               native_contract = excluded.native_contract, contract_id = excluded.contract_id, \
               broker_qty = excluded.broker_qty, broker_avg_cost = excluded.broker_avg_cost, \
               after_exec_seq = excluded.after_exec_seq, observed_ts = excluded.observed_ts, \
               source = excluded.source";
    tx.execute(sql, values).map(drop)
}

/// What the last record of a difference in this contract says. The rebuild has written the same
/// rows of the journal by then.
fn is_reconciling(tx: &Transaction, exposure: &ExposureKey) -> rusqlite::Result<bool> {
    let differs = tx
        .query_row(&last_difference(), [encoded(exposure)?], |row| row.get(0))
        .optional()?;
    Ok(differs.unwrap_or(false))
}

/// In both events the contract comes first, so the bytes of its key begin the payload.
fn last_difference() -> String {
    let [differs, agrees] =
        [EventType::ReconcileMismatch, EventType::ReconcileResolved].map(EventType::number);
    format!(
        "SELECT type = {differs} FROM journal WHERE type IN ({differs}, {agrees}) \
         AND substr(payload, 1, length(?1)) = ?1 ORDER BY seq DESC LIMIT 1"
    )
}

/// Whether the broker and the trades differ in this contract. The mark stands at what the broker
/// reported. Before it names the contract there is no such row, and none is made up: `observe`
/// finds the difference in the journal then.
pub(super) fn mark(
    tx: &Transaction,
    exposure: &ExposureKey,
    reconciling: bool,
) -> rusqlite::Result<()> {
    let sql = "UPDATE broker_positions SET reconciling = ?2 WHERE exposure_key = ?1";
    tx.execute(sql, params![exposure.full_text(), reconciling])
        .map(drop)
}

/// One more revision. The table has what a list shows; everything else is in the payload.
pub(super) fn issue(
    tx: &Transaction,
    record: &Record,
    issued: &ReceiptIssued,
) -> rusqlite::Result<()> {
    let revision = issued.revision();
    let id = canonical_text(revision.receipt_id.as_bytes());
    let trade = text_of(&issued.trade_id);
    let figures = &issued.figures;
    let (denominator, return_pct, credit_captured_pct) = match figures.returns {
        ReceiptReturn::OnPremium {
            premium, net_pct, ..
        } => (premium, net_pct, None),
        ReceiptReturn::OnRisk {
            max_loss,
            net_pct,
            credit_captured_pct,
            ..
        } => (max_loss, net_pct, credit_captured_pct),
    };
    let amount = |money: Money| micros(money).map(|_| money.amount_text());
    let values = params![
        id,
        revision.revision,
        trade,
        issued.status.to_string(),
        amount(figures.gross)?,
        amount(figures.fees)?,
        amount(figures.fees_estimated)?,
        amount(figures.net)?,
        figures.returns.to_string(),
        return_pct.map(|pct| pct.to_string()),
        amount(denominator)?,
        credit_captured_pct.map(|pct| pct.to_string()),
        figures.cycle_hold_s,
        encoded(issued)?,
    ];
    let sql = "INSERT INTO receipts VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'USD', ?9, ?10, ?11, \
               ?12, ?13, ?14)";
    tx.execute(sql, values)?;
    let sql = "UPDATE trades SET receipt_id = ?2, last_seq = ?3 WHERE trade_id = ?1";
    let values = params![trade, id, seq_of(tx, record)?];
    change_row(tx, &no_trade(&trade), sql, values)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projection::testing::trading::{
        bought, contract, entry, exec, exposure, external, figures, filled, order_fill, position,
        px, receipt, trade_id, usd, with_order,
    };
    use crate::projection::testing::{Db, id, record};
    use intellect_core::contract::Holding;
    use intellect_core::event::{Event, ExecutionCorrected, ReconcileMismatch, ReconcileResolved};
    use intellect_core::id::TradeId;
    use intellect_core::num::Pct;
    use intellect_core::scope::UnderlyingId;
    use intellect_core::trading_types::{
        Delivery, ExpiryOutcome, LedgerAccount, OrderState, ReceiptFigures, ReceiptStatus,
        ReportSource, SettlementPrice, SettlementSource,
    };

    const ACCOUNT: &str = "'ibkr' 'paper' 'DU1234567'";

    fn option(holding: bool) -> ReportedContract {
        ReportedContract {
            native: "735184421".to_owned(),
            holding: holding.then(|| Holding::Contract(contract())),
        }
    }

    fn unmatched(execution: ExecutionReport) -> Event {
        Event::ExecutionConfirmed(ExecutionConfirmed {
            fact: BrokerFact::Unmatched(execution),
            trade_id: Some(trade_id()),
        })
    }

    fn expired(native: &str, qty: i64, closed_at: Option<Px>) -> Event {
        let report = ExpiryReport {
            key: exec(native, 1),
            contract: option(true),
            qty: Qty::new(qty),
            outcome: ExpiryOutcome::Exercised(Delivery {
                cash: usd(5),
                settlement_px: None,
            }),
            venue_ts: Some(TsNs(78)),
        };
        let closed_at = closed_at.map(|price| SettlementPrice {
            price,
            source: SettlementSource::OfficialClose,
        });
        Event::ExecutionConfirmed(ExecutionConfirmed {
            fact: BrokerFact::Expiry { report, closed_at },
            trade_id: None,
        })
    }

    #[test]
    fn t_a_007_every_execution_is_a_row_and_what_nobody_knows_is_null() {
        let mut db = with_order();
        let partial = order_fill(OrderState::Partial, 4, Some(px(400)), 6);
        let first = filled(bought(exec("E1", 1), 4, 400), partial);
        db.apply(Event::ExecutionConfirmed(first)).unwrap();
        let foreign = ExecutionReport {
            contract: option(false),
            side: Side::Sell,
            venue_ts: None,
            ..bought(exec("E2", 1), 3, 0)
        };
        db.apply(unmatched(foreign)).unwrap();
        // A long position ends like a sale, a short one like a purchase. A price that is not known
        // is not zero, and a price of zero is one.
        db.apply(expired("E3", 2, None)).unwrap();
        db.apply(expired("E4", -2, Some(px(0)))).unwrap();
        db.apply(expired("E5", i64::MIN, Some(px(125)))).unwrap();
        let contract = "'SPXW:SPX:20261112:5900:C'";
        let of = |rest: &str| format!("{ACCOUNT} {rest}");
        let rows = [
            of(&format!(
                "'E1' 1 NULL '#21' '#11' '735184421' {contract} 'BUY' 4 '4.00' 40 77"
            )),
            of("'E2' 1 NULL NULL '#11' '735184421' NULL 'SELL' 3 '0.00' 50 NULL"),
            of(&format!(
                "'E3' 1 NULL NULL NULL '735184421' {contract} 'SELL' 2 NULL 60 78"
            )),
            of(&format!(
                "'E4' 1 NULL NULL NULL '735184421' {contract} 'BUY' 2 '0.00' 70 78"
            )),
            of(&format!(
                "'E5' 1 NULL NULL NULL '735184421' {contract} 'BUY' {} '1.25' 80 78",
                i64::MAX
            )),
        ];
        assert_eq!(db.short("executions"), rows);
    }

    /// REQ-A-023: both rows stay, and the later one names the one that it replaces.
    #[test]
    fn a_corrected_execution_is_a_second_row_and_the_same_one_twice_is_refused() {
        let mut db = with_order();
        let fill = |seq, qty: u32, state| {
            let order = order_fill(state, qty, Some(px(400)), 0);
            filled(bought(exec("E1", seq), i64::from(qty), 400), order)
        };
        let first = Event::ExecutionConfirmed(fill(1, 10, OrderState::Filled));
        db.apply(first.clone()).unwrap();
        let corrected = ExecutionCorrected {
            now: fill(4, 9, OrderState::Filled),
            corrects: NonZeroU32::MIN,
        };
        db.apply(Event::ExecutionCorrected(corrected)).unwrap();
        let rows = db.short("executions");
        assert!(rows[0].starts_with(&format!("{ACCOUNT} 'E1' 1 NULL '#21' '#11' ")));
        assert!(rows[1].starts_with(&format!("{ACCOUNT} 'E1' 4 1 '#21' '#11' ")));
        assert_eq!(rows.len(), 2);

        // What the order counted for the second report goes too.
        let tables = ["executions", "orders", "exposure_reservations", "journal"];
        let message = db.refused(first, &tables);
        assert_eq!(
            message,
            "the order of execution E1, correction 1, is known already"
        );
    }

    /// The venue can report an execution before the engine knows its order. The account books what
    /// the record with the order says, and at the time of the first one.
    #[test]
    fn t_fsm_243_the_order_of_an_execution_completes_its_row_once() {
        let outside = TradeId::from_bytes(id(0x12)).unwrap();
        let heard = ExecutionReport {
            contract: option(false),
            side: Side::Sell,
            ..bought(exec("E1", 2), 9, 500)
        };
        let known = ExecutionReport {
            contract: ReportedContract {
                native: "735184422".to_owned(),
                ..option(true)
            },
            venue_ts: Some(TsNs(79)),
            ..bought(exec("E1", 2), 4, 400)
        };
        let now = filled(known, order_fill(OrderState::Partial, 4, Some(px(400)), 6));
        let corrects = NonZeroU32::MIN;
        let corrected = ExecutionCorrected {
            now: now.clone(),
            corrects,
        };
        for (completes, corrects) in [
            (Event::ExecutionConfirmed(now), "NULL"),
            (Event::ExecutionCorrected(corrected), "1"),
        ] {
            let mut db = with_order();
            let of_nobody = BrokerFact::Unmatched(heard.clone());
            for (fact, trade_id, trade) in [
                (of_nobody.clone(), None, "NULL"),
                // The same report, of the trade that was opened for it.
                (of_nobody.clone(), Some(outside), "'#12'"),
            ] {
                let event = Event::ExecutionConfirmed(ExecutionConfirmed { fact, trade_id });
                db.apply(event).unwrap();
                let row =
                    format!("'E1' 2 NULL NULL {trade} '735184421' NULL 'SELL' 9 '5.00' 40 77");
                assert_eq!(db.short("executions"), [format!("{ACCOUNT} {row}")]);
            }
            db.apply(completes.clone()).unwrap();
            let contract = "'735184422' 'SPXW:SPX:20261112:5900:C'";
            let row = format!("'E1' 2 {corrects} '#21' '#11' {contract} 'BUY' 4 '4.00' 40 77");
            assert_eq!(db.short("executions"), [format!("{ACCOUNT} {row}")]);

            let message = db.refused(completes, &["executions", "orders", "journal"]);
            let expected = "the order of execution E1, correction 2, is known already";
            assert_eq!(message, expected);
            // The report of nobody once more is nothing new.
            let again = ExecutionConfirmed {
                fact: of_nobody,
                trade_id: None,
            };
            db.apply(Event::ExecutionConfirmed(again)).unwrap();
            assert_eq!(db.short("executions"), [format!("{ACCOUNT} {row}")]);
        }
    }

    /// The account keeps the outcomes at expiry and the executions apart, so it can take both with
    /// one number of the venue. The row stays what the trade booked.
    #[test]
    fn an_execution_of_nobody_changes_nothing_in_the_row_of_a_trade() {
        let of_nobody = Event::ExecutionConfirmed(ExecutionConfirmed {
            fact: BrokerFact::Unmatched(bought(exec("E1", 1), 3, 250)),
            trade_id: None,
        });
        let outcome = |closed_at, trade_id| {
            let Event::ExecutionConfirmed(mut confirmed) = expired("E1", 2, closed_at) else {
                unreachable!()
            };
            confirmed.trade_id = trade_id;
            Event::ExecutionConfirmed(confirmed)
        };
        let (price, trade) = (Some(px(125)), Some(trade_id()));
        for events in [
            vec![
                (outcome(price, trade), "'#11'", "'SELL' 2 '1.25'"),
                (of_nobody.clone(), "'#11'", "'SELL' 2 '1.25'"),
                // The trade itself can still say that the price is not known.
                (outcome(None, trade), "'#11'", "'SELL' 2 NULL"),
                (of_nobody.clone(), "'#11'", "'SELL' 2 NULL"),
            ],
            // A row without a trade takes what comes later.
            vec![
                (outcome(price, None), "NULL", "'SELL' 2 '1.25'"),
                (of_nobody, "NULL", "'BUY' 3 '2.50'"),
            ],
        ] {
            let mut db = with_order();
            for (event, trade, booked) in events {
                db.apply(event).unwrap();
                let contract = "'735184421' 'SPXW:SPX:20261112:5900:C'";
                let row = format!("{ACCOUNT} 'E1' 1 NULL NULL {trade} {contract} {booked} 40 78");
                assert_eq!(db.short("executions"), [row]);
            }
        }
    }

    /// REQ-A-029: the number of an execution is one of its account, its environment and its venue.
    #[test]
    fn an_execution_of_another_account_with_the_same_number_has_a_row_of_its_own() {
        for other in [
            "ibkr:paper:DU7654321",
            "ibkr:live:DU1234567",
            "tastytrade:paper:DU1234567",
        ] {
            let mut db = with_order();
            db.apply(unmatched(bought(exec("E1", 1), 3, 250))).unwrap();
            let key = ExecKey::new(other.parse().unwrap(), "E1", NonZeroU32::MIN).unwrap();
            db.apply(Event::ExecutionConfirmed(ExecutionConfirmed {
                fact: BrokerFact::Unmatched(bought(key, 5, 250)),
                trade_id: None,
            }))
            .unwrap();
            let sql = "SELECT group_concat(concat_ws(':', venue, environment, account) || ' ' || qty) \
                       FROM (SELECT * FROM executions ORDER BY qty)";
            let found: String = db.db.query_row(sql, [], |row| row.get(0)).unwrap();
            assert_eq!(found, format!("ibkr:paper:DU1234567 3,{other} 5"));
        }
    }

    #[test]
    fn t_a_007_an_entry_of_the_ledger_keeps_its_lines_in_their_order() {
        let mut db = Db::new();
        let cent = Money::from_micros(10_001, usd(0).currency());
        let fee = EntryKind::Fee(exec("E1", 2));
        let accounts = [LedgerAccount::Commission, LedgerAccount::Cash];
        let Event::LedgerEntryPosted(one) = entry(fee, accounts, [cent; 2]) else {
            unreachable!()
        };
        let line = |account, amount| LedgerLine { account, amount };
        let three = LedgerEntryPosted {
            trade_id: None,
            kind: EntryKind::Deposit,
            lines: vec![
                line(LedgerAccount::Cash, Posting::Debit(usd(7))),
                line(LedgerAccount::Deposits, Posting::Credit(usd(5))),
                line(LedgerAccount::Withdrawals, Posting::Credit(usd(2))),
            ],
            ..one.clone()
        };
        db.apply(Event::LedgerEntryPosted(one)).unwrap();
        db.apply(Event::LedgerEntryPosted(three)).unwrap();
        let entries = [
            format!(
                "'#01' '#01' 'PAPER' {ACCOUNT} 'USD' 10 'FEE' '#11' 'ibkr:paper:DU1234567:E1:2'"
            ),
            format!("'#02' '#02' 'PAPER' {ACCOUNT} 'USD' 20 'DEPOSIT' NULL NULL"),
        ];
        assert_eq!(db.short("ledger_entries"), entries);
        let lines = [
            "'#01' 1 'FEES:COMMISSION' 10001 0",
            "'#01' 2 'CASH' 0 10001",
            "'#02' 1 'CASH' 7000000 0",
            "'#02' 2 'EQUITY:DEPOSITS' 0 5000000",
            "'#02' 3 'EQUITY:WITHDRAWALS' 0 2000000",
        ];
        assert_eq!(db.short("ledger_lines"), lines);
    }

    #[test]
    fn every_entry_that_an_execution_caused_names_it() {
        let key = || exec("E1", 1);
        let settlement = EntryKind::Settlement {
            key: key(),
            underlying: Some(SettlementPrice {
                price: px(590_000),
                source: SettlementSource::BrokerReport,
            }),
        };
        let mut db = Db::new();
        for (kind, name) in [
            (EntryKind::Fill(key()), "FILL"),
            (EntryKind::Reversal(key()), "REVERSAL"),
            (EntryKind::Fee(key()), "FEE"),
            (EntryKind::FeeEstimate(key()), "FEE_ESTIMATE"),
            (EntryKind::FeeCorrection(key()), "FEE_CORRECTION"),
            (settlement, "SETTLEMENT"),
            (EntryKind::Withdrawal, "WITHDRAWAL"),
        ] {
            let named = !matches!(kind, EntryKind::Withdrawal);
            let accounts = [LedgerAccount::Cash, LedgerAccount::Withdrawals];
            db.apply(entry(kind, accounts, [usd(1); 2])).unwrap();
            let sql = "SELECT concat_ws(' ', kind, ifnull(exec_key, 'NULL')) \
                       FROM ledger_entries ORDER BY ts_ns DESC LIMIT 1";
            let found: String = db.db.query_row(sql, [], |row| row.get(0)).unwrap();
            let exec_key = if named {
                "ibkr:paper:DU1234567:E1:1"
            } else {
                "NULL"
            };
            assert_eq!(found, format!("{name} {exec_key}"));
        }
    }

    /// 10 §4: the entry, its lines and its record are rolled back together.
    #[test]
    fn t_acc_002_an_entry_whose_debits_are_not_its_credits_is_refused() {
        let mut db = Db::new();
        let of = |amounts| {
            let accounts = [LedgerAccount::Cash, LedgerAccount::RealizedPnl];
            entry(EntryKind::Fill(exec("E1", 1)), accounts, amounts)
        };
        let tables = ["ledger_entries", "ledger_lines", "journal"];
        let micro = Money::from_micros(1, usd(0).currency());
        let largest = Money::from_micros(i128::MAX, usd(0).currency());
        for amounts in [
            [usd(1), usd(2)],
            [usd(2), usd(1)],
            [usd(0), micro],
            [largest, largest.checked_neg().unwrap()],
        ] {
            let message = db.refused(of(amounts), &tables);
            let expected = "the debits of ledger entry 019b76da-a87b-7f5a-875c-000000000001 are \
                            not its credits";
            assert_eq!(message, expected);
        }
        let Event::LedgerEntryPosted(nothing) = of([usd(1); 2]) else {
            unreachable!()
        };
        let nothing = LedgerEntryPosted {
            lines: vec![],
            ..nothing
        };
        let message = db.refused(Event::LedgerEntryPosted(nothing), &tables);
        let expected = "ledger entry 019b76da-a87b-7f5a-875c-000000000001 has no lines";
        assert_eq!(message, expected);
        // They are equal, and the table still has no place for them.
        let too_much = usd(i128::from(i64::MAX));
        let message = db.refused(of([too_much; 2]), &tables);
        assert_eq!(message, "an amount does not fit 64 bits");
        let message = db.refused(of([usd(-1); 2]), &tables);
        assert!(
            message.starts_with("CHECK constraint failed: debit >= 0"),
            "{message}"
        );
    }

    #[test]
    fn t_a_007_the_newest_report_of_a_position_replaces_the_one_before_it() {
        let mut db = Db::new();
        let holding = Holding::Contract(contract());
        let known = position(Some(holding), "735184421", 4);
        db.apply(Event::BrokerPositionObserved(known.clone()))
            .unwrap();
        let unknown = BrokerPositionObserved {
            position: PositionReport {
                avg_cost: None,
                ..position(None, "987654", -3).position
            },
            source: ReportSource::Stream,
            after_exec_seq: None,
            ..known.clone()
        };
        db.apply(Event::BrokerPositionObserved(unknown)).unwrap();
        let key = "ibkr:paper:DU1234567:SPXW:SPX:20261112:5900:C";
        let row = |rest: &str| format!("'{key}' {ACCOUNT} {rest}");
        let contract_id = "'SPXW:SPX:20261112:5900:C'";
        let first = row(&format!(
            "'735184421' {contract_id} 4 '4.01' 6 10 'QUERY' 0"
        ));
        let other = format!(
            "'ibkr:paper:DU1234567:987654' {ACCOUNT} '987654' NULL -3 NULL NULL 20 'STREAM' 0"
        );
        assert_eq!(db.rows("broker_positions"), [other.clone(), first]);

        // Every column but the key and the account is that of the later report.
        let later = BrokerPositionObserved {
            position: PositionReport {
                qty: Qty::new(0),
                avg_cost: None,
                ..position(Some(Holding::Contract(contract())), "735184422", 0).position
            },
            source: ReportSource::Stream,
            after_exec_seq: Some(9),
            ..known
        };
        db.apply(Event::BrokerPositionObserved(later)).unwrap();
        let second = row(&format!("'735184422' {contract_id} 0 NULL 9 30 'STREAM' 0"));
        assert_eq!(db.rows("broker_positions"), [other, second]);
    }

    /// Delivered shares are a position of the account that is no contract (09 §5a).
    #[test]
    fn delivered_stock_is_a_position_without_a_contract() {
        let mut db = Db::new();
        let stock = Holding::DeliveredStock(UnderlyingId::Spy);
        let delivered = position(Some(stock), "756733", 100);
        db.apply(Event::BrokerPositionObserved(delivered)).unwrap();
        let row = format!(
            "'ibkr:paper:DU1234567:STK:SPY' {ACCOUNT} '756733' NULL 100 '4.01' 6 10 'QUERY' 0"
        );
        assert_eq!(db.rows("broker_positions"), [row]);
    }

    #[test]
    fn a_mismatch_marks_the_position_until_it_is_resolved() {
        let mut db = Db::new();
        let option = exposure();
        let shares = ExposureKey {
            holding: Holding::DeliveredStock(UnderlyingId::Spy),
            ..exposure()
        };
        let observed = |of: &ExposureKey| {
            Event::BrokerPositionObserved(position(Some(of.holding.clone()), "735184421", 4))
        };
        let mismatch = |of: &ExposureKey| {
            Event::ReconcileMismatch(ReconcileMismatch {
                exposure: of.clone(),
                broker_qty: Some(Qty::new(4)),
                ledger_qty: Qty::new(3),
                allocated_qty: Qty::new(3),
            })
        };
        let resolved = Event::ReconcileResolved(ReconcileResolved {
            exposure: option.clone(),
        });
        db.apply(observed(&shares)).unwrap();
        // The option and the shares. A record is about one of them.
        for (event, marked) in [
            (observed(&option), "0 0"),
            (mismatch(&option), "1 0"),
            // Another report alone says nothing about the difference.
            (observed(&option), "1 0"),
            (mismatch(&shares), "1 1"),
            (resolved, "0 1"),
        ] {
            db.apply(event).unwrap();
            let sql = "SELECT group_concat(reconciling, ' ' ORDER BY exposure_key) \
                       FROM broker_positions";
            let found: String = db.db.query_row(sql, [], |row| row.get(0)).unwrap();
            assert_eq!(found, marked);
        }
    }

    /// The engine can miss the shares of a trade before the broker has named the contract once.
    #[test]
    fn a_mismatch_marks_the_position_that_the_broker_names_after_it() {
        let option = Holding::Contract(contract());
        let shares = Holding::DeliveredStock(UnderlyingId::Spy);
        marks_what_is_named_after_it(&option, &shares);
        marks_what_is_named_after_it(&shares, &option);

        // The search reads the few records of a difference and not the whole journal.
        let db = Db::new();
        let sql = format!("EXPLAIN QUERY PLAN {}", last_difference());
        let plan: String = db
            .db
            .query_row(&sql, [vec![0_u8]], |row| row.get(3))
            .unwrap();
        assert!(plan.contains("INDEX journal_differences"), "{plan}");
    }

    fn of(holding: &Holding) -> ExposureKey {
        ExposureKey {
            holding: holding.clone(),
            ..exposure()
        }
    }

    fn differs(holding: &Holding) -> Event {
        Event::ReconcileMismatch(ReconcileMismatch {
            exposure: of(holding),
            broker_qty: None,
            ledger_qty: Qty::new(3),
            allocated_qty: Qty::new(3),
        })
    }

    fn agrees(holding: &Holding) -> Event {
        let exposure = of(holding);
        Event::ReconcileResolved(ReconcileResolved { exposure })
    }

    fn marks_what_is_named_after_it(holding: &Holding, other: &Holding) {
        let named = |holding: Option<&Holding>| {
            Event::BrokerPositionObserved(position(holding.cloned(), "735184421", 4))
        };
        for (before, expected) in [
            (vec![], false),
            (vec![differs(holding)], true),
            (vec![differs(holding), differs(holding)], true),
            (vec![differs(holding), agrees(holding)], false),
            (
                vec![differs(holding), agrees(holding), differs(holding)],
                true,
            ),
            // Of the other contract, before and after.
            (vec![differs(other), agrees(holding), differs(other)], false),
            (vec![differs(holding), agrees(other)], true),
        ] {
            let mut db = Db::new();
            for event in &before {
                db.apply(event.clone()).unwrap();
            }
            assert!(db.rows("broker_positions").is_empty());
            // What V2 cannot trade is in no difference.
            for named in [named(Some(holding)), named(None)] {
                db.apply(named).unwrap();
            }
            let marked = |db: &Db| -> String {
                let sql = "SELECT group_concat(reconciling, ' ' ORDER BY observed_ts) \
                           FROM broker_positions";
                db.db.query_row(sql, [], |row| row.get(0)).unwrap()
            };
            assert_eq!(
                marked(&db),
                format!("{} 0", u8::from(expected)),
                "{before:?}"
            );
            db.apply(named(Some(holding))).unwrap();
            assert_eq!(
                marked(&db),
                format!("0 {}", u8::from(expected)),
                "{before:?}"
            );
            db.apply(agrees(holding)).unwrap();
            assert_eq!(marked(&db), "0 0");
        }
    }

    /// The mark of a row follows from the later records, so a further report of the position does
    /// not search the journal. Reports come all day, and the search costs more with each
    /// difference that there was.
    #[test]
    fn only_a_position_that_is_new_asks_the_journal() {
        let mut db = Db::new();
        let holding = Holding::Contract(contract());
        let shares = Holding::DeliveredStock(UnderlyingId::Spy);
        let named = |holding: &Holding| position(Some(holding.clone()), "735184421", 4);
        db.apply(Event::BrokerPositionObserved(named(&holding)))
            .unwrap();
        db.db.execute_batch("DROP TABLE journal").unwrap();
        let tx = db.db.transaction().unwrap();
        let report = |holding| {
            let observed = named(holding);
            let record = record(2, Event::BrokerPositionObserved(observed.clone()));
            observe(&tx, &record, &observed)
        };
        report(&holding).unwrap();
        let error = report(&shares).unwrap_err().to_string();
        assert!(error.starts_with("no such table: journal"), "{error}");
    }

    /// The bytes with which version 1 of both payloads begins. A later version that begins in
    /// another way needs a second search: with this one alone the rows of an old journal are not
    /// found, and a position that differs says that it agrees.
    #[test]
    fn a_difference_that_begins_with_other_bytes_is_not_found_and_its_position_would_agree() {
        for (holding, first) in [
            (
                Holding::Contract(contract()),
                &b"\x14ibkr:paper:DU1234567\x00\x18SPXW:SPX:20261112:5900:C"[..],
            ),
            (
                Holding::DeliveredStock(UnderlyingId::Spy),
                &b"\x14ibkr:paper:DU1234567\x01\x01"[..],
            ),
        ] {
            assert_eq!(encoded(&of(&holding)).unwrap(), first);
            for event in [differs(&holding), agrees(&holding)] {
                assert_eq!(event.event_type().schema_version(), 1);
                assert!(encoded(&event).unwrap().starts_with(first), "{event:?}");
            }
        }
    }

    /// REQ-ACC-005: a revision is a new row, and the trade names its receipt.
    #[test]
    fn t_acc_005_every_revision_of_a_receipt_stays() {
        let mut db = Db::new();
        let planned = Event::TradePlanned(external(trade_id()));
        db.apply(planned).unwrap();
        let revised = ReceiptIssued {
            figures: ReceiptFigures {
                net: usd(-3),
                returns: ReceiptReturn::OnRisk {
                    max_loss: usd(900),
                    net_pct: None,
                    credit_captured_pct: Some(Pct::from_micros(812_500)),
                    on_credit_pct: Some(Pct::from_micros(1)),
                },
                entry_vwap: None,
                exit_vwap: None,
                ..figures()
            },
            ..receipt(ReceiptStatus::Revised {
                correction: NonZeroU32::MIN,
                before: Box::new(figures()),
            })
        };
        let unknown = ReceiptIssued {
            figures: ReceiptFigures {
                returns: ReceiptReturn::OnPremium {
                    premium: usd(0),
                    net_pct: None,
                    gross_pct: Some(Pct::from_micros(1)),
                },
                ..figures()
            },
            ..receipt(ReceiptStatus::Final)
        };
        let all = [receipt(ReceiptStatus::Provisional), unknown, revised];
        for issued in &all {
            db.apply(Event::ReceiptIssued(issued.clone())).unwrap();
        }
        let sql = "SELECT concat_ws(' ', revision, trade_id, status, gross, fees, fees_estimated, \
                   net, currency, return_metric, ifnull(return_pct, '-'), return_denominator, \
                   ifnull(credit_captured_pct, '-'), hold_s), payload \
                   FROM receipts WHERE receipt_id = ?1 ORDER BY revision";
        let receipt_id = canonical_text(all[0].receipt_id.as_bytes());
        let mut query = db.db.prepare(sql).unwrap();
        let rows = query.query_map([&receipt_id], |row| Ok((row.get(0)?, row.get(1)?)));
        let rows: Vec<(String, Vec<u8>)> = rows.unwrap().map(Result::unwrap).collect();
        let trade = text_of(&trade_id());
        let texts = [
            format!(
                "0 {trade} PROVISIONAL 200.00 19.00 9.00 181.00 USD RETURN_ON_PREMIUM 0.0453 \
                 4000.00 - 128"
            ),
            format!("1 {trade} FINAL 200.00 19.00 9.00 181.00 USD RETURN_ON_PREMIUM - 0.00 - 128"),
            format!(
                "2 {trade} REVISED 200.00 19.00 9.00 -3.00 USD RETURN_ON_RISK - 900.00 0.8125 128"
            ),
        ];
        let found: Vec<_> = rows.iter().map(|(text, _)| text.as_str()).collect();
        assert_eq!(found, texts);
        for ((_, payload), issued) in rows.iter().zip(&all) {
            let read: ReceiptIssued = postcard::from_bytes(payload).unwrap();
            assert_eq!(&read, issued);
        }
        drop(query);
        let sql = "SELECT concat_ws(' ', receipt_id, last_seq) FROM trades";
        let of_the_trade: String = db.db.query_row(sql, [], |row| row.get(0)).unwrap();
        assert_eq!(of_the_trade, format!("{receipt_id} 4"));

        // The first revision and the one that would take the place of the second.
        for again in [ReceiptStatus::Provisional, ReceiptStatus::Void] {
            let again = Event::ReceiptIssued(receipt(again));
            let message = db.refused(again, &["receipts", "trades", "journal"]);
            let expected = "UNIQUE constraint failed: receipts.receipt_id, receipts.revision";
            assert_eq!(message, expected);
        }
    }

    #[test]
    fn a_receipt_without_its_trade_or_with_an_amount_outside_64_bits_is_refused() {
        let tables = ["receipts", "trades", "journal"];
        let mut db = Db::new();
        let lost = Event::ReceiptIssued(receipt(ReceiptStatus::Final));
        assert_eq!(db.refused(lost, &tables), no_trade(&text_of(&trade_id())));
        db.apply(Event::TradePlanned(external(trade_id()))).unwrap();
        let too_much = usd(i128::from(i64::MAX));
        for figures in [
            ReceiptFigures {
                gross: too_much,
                ..figures()
            },
            ReceiptFigures {
                fees: too_much,
                ..figures()
            },
            ReceiptFigures {
                fees_estimated: too_much,
                ..figures()
            },
            ReceiptFigures {
                net: too_much,
                ..figures()
            },
        ] {
            let issued = ReceiptIssued {
                figures,
                ..receipt(ReceiptStatus::Final)
            };
            let message = db.refused(Event::ReceiptIssued(issued), &tables);
            assert_eq!(message, "an amount does not fit 64 bits");
        }
    }
}
