//! The trades, what each of them holds of a contract, what protects it and what the configuration
//! said when it was decided: `trades`, `allocations`, `lots`, `shield_state` and `config_receipts`
//! (10 §3, §7).

use super::ledger::owner_of;
use super::{change_row, contradiction, json, seq_of};
use intellect_core::contract::{AllocationId, Holding};
use intellect_core::event::{
    AllocationChanged, ProtectionChanged, Record, ShieldStateChanged, TradePlanned,
    TradeStateChanged,
};
use intellect_core::id::{DecisionId, TradeId, canonical_text};
use intellect_core::signal_types::Adjustment;
use intellect_core::trading_types::{
    Lot, Management, ProtectionState, ShieldState, TradeSource, TradeState,
};
use rusqlite::{Transaction, params};

pub(super) fn text_of(trade_id: &TradeId) -> String {
    canonical_text(trade_id.as_bytes())
}

pub(super) fn plan(
    tx: &Transaction,
    record: &Record,
    planned: &TradePlanned,
) -> rusqlite::Result<()> {
    let TradePlanned {
        trade_id,
        account,
        book,
        continuation_of,
        source,
        management,
        instrument,
        structure,
        config_version,
        vix_at_entry,
    } = planned;
    let (strategy, scanner, plan_epoch, decision_id) = match source {
        TradeSource::Strategy {
            strategy,
            scanner,
            plan_epoch,
            decision_id,
            wealth_plan: _,
        } => (
            Some(strategy),
            Some(scanner),
            Some(plan_epoch),
            Some(decision_id),
        ),
        TradeSource::Manual {
            decision_id,
            wealth_plan: _,
        } => (None, None, None, Some(decision_id)),
        TradeSource::External => (None, None, None, None),
    };
    let managed = Managed::from(management);
    let values = params![
        text_of(trade_id),
        book.to_string(),
        account.venue().to_string(),
        account.environment().to_string(),
        account.number(),
        continuation_of.as_ref().map(text_of),
        source.origin().to_string(),
        managed.policy,
        strategy.map(|strategy| strategy.id.to_string()),
        strategy.map(|strategy| strategy.version.get()),
        scanner.map(|scanner| scanner.id.to_string()),
        scanner.map(|scanner| scanner.version.get()),
        plan_epoch,
        decision_id.map(|id| canonical_text(id.as_bytes())),
        instrument.to_string(),
        structure.to_string(),
        TradeState::Planned.to_string(),
        managed.shield,
        managed.target_pct,
        config_version,
        vix_at_entry.map(|vix| vix.to_string()),
        source.wealth_plan().map(|plan| plan.to_string()),
        seq_of(tx, record)?,
    ];
    let sql = "INSERT INTO trades VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, \
               ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, NULL, NULL, NULL, ?23, \
               NULL, NULL, NULL)";
    tx.execute(sql, values)?;
    decision_id.map_or(Ok(()), |id| keep_receipt(tx, trade_id, id))
}

/// What the configuration said stands in the row of the decision (REQ-CFG-009). A trade whose
/// decision has none was built wrongly.
fn keep_receipt(
    tx: &Transaction,
    trade_id: &TradeId,
    decision_id: &DecisionId,
) -> rusqlite::Result<()> {
    let trade = text_of(trade_id);
    let decision = canonical_text(decision_id.as_bytes());
    let missing = format!("trade {trade} names decision {decision}, which has no row");
    let sql = "INSERT INTO config_receipts SELECT ?1, decision_id, \
               gates_json ->> '$.receipt.config_version', gates_json ->> '$.receipt.config_hash', \
               gates_json -> '$.receipt.resolved', gates_json -> '$.receipt.waiting', \
               gates_json -> '$.gates', gates_json -> '$.receipt.adjustments' \
               FROM decisions WHERE decision_id = ?2";
    change_row(tx, &missing, sql, params![trade, decision])
}

/// The trade is opened by its first state OPEN and closed by CLOSED_FINAL. One that was abandoned
/// has neither time.
pub(super) fn change_state(
    tx: &Transaction,
    record: &Record,
    changed: &TradeStateChanged,
) -> rusqlite::Result<()> {
    let TradeStateChanged { trade_id, state } = changed;
    let trade = text_of(trade_id);
    let ts = record.ts_ns.0;
    let values = params![
        trade,
        state.to_string(),
        (*state == TradeState::Open).then_some(ts),
        (*state == TradeState::ClosedFinal).then_some(ts),
        seq_of(tx, record)?,
    ];
    let sql = "UPDATE trades SET state = ?2, opened_ts = coalesce(opened_ts, ?3), \
               closed_ts = coalesce(closed_ts, ?4), last_seq = ?5 WHERE trade_id = ?1";
    change_row(tx, &no_trade(&trade), sql, values)
}

/// Who manages a position, in the words of the tables.
struct Managed {
    policy: String,
    shield: Option<String>,
    target_pct: Option<String>,
}

impl From<&Management> for Managed {
    fn from(management: &Management) -> Self {
        let (shield, target_pct) = match management {
            Management::SystemManaged { shield, target_pct }
            | Management::ProtectionOnly { shield, target_pct } => (Some(shield), *target_pct),
            Management::UserManaged { target_pct } => (None, *target_pct),
            Management::Unresolved => (None, None),
        };
        Self {
            policy: management.policy().to_string(),
            shield: shield.map(ToString::to_string),
            target_pct: target_pct.map(|pct| pct.to_string()),
        }
    }
}

/// The management of a trade and of all that it holds.
pub(super) fn manage(
    tx: &Transaction,
    record: &Record,
    trade: &str,
    management: &Management,
) -> rusqlite::Result<()> {
    let Managed {
        policy,
        shield,
        target_pct,
    } = Managed::from(management);
    let sql = "UPDATE allocations SET policy = ?2 WHERE trade_id = ?1";
    tx.execute(sql, params![trade, policy])?;
    let sql = "UPDATE trades SET policy = ?2, shield = ?3, target_pct = ?4, last_seq = ?5 \
               WHERE trade_id = ?1";
    let values = params![trade, policy, shield, target_pct, seq_of(tx, record)?];
    change_row(tx, &no_trade(trade), sql, values)
}

/// The share of a trade in a contract, before it holds anything: its first order names it already.
/// One that is there stays as it is.
pub(super) fn open_allocation(tx: &Transaction, allocation: &AllocationId) -> rusqlite::Result<()> {
    let AllocationId { exposure, trade_id } = allocation;
    let values = params![
        allocation.full_text(),
        exposure.full_text(),
        text_of(trade_id),
        ProtectionState::None.to_string(),
    ];
    let sql = "INSERT INTO allocations \
               SELECT ?1, ?2, trade_id, NULL, structure, policy, 0, NULL, ?4, 0, 0, 0, \
               NULL, NULL, NULL, 0, NULL, NULL, NULL, NULL, NULL \
               FROM trades WHERE trade_id = ?3 ON CONFLICT (allocation_id) DO NOTHING";
    tx.execute(sql, values).map(drop)
}

pub(super) fn change_allocation(
    tx: &Transaction,
    record: &Record,
    changed: &AllocationChanged,
) -> rusqlite::Result<()> {
    let AllocationChanged {
        allocation,
        management,
        open_qty,
        avg_cost,
        lots,
        execution,
    } = changed;
    open_allocation(tx, allocation)?;
    manage(tx, record, &text_of(&allocation.trade_id), management)?;
    // The owner's word alone changes no quantity. Out of `emergency.log` it can name fills that no
    // table has yet, and those bring their quantities themselves (10 §2, ADR-0057).
    if execution.is_none() && matches!(management, Management::UserManaged { .. }) {
        return Ok(());
    }
    let values = params![
        allocation.full_text(),
        open_qty.get(),
        avg_cost.map(|px| px.to_string()),
    ];
    let sql = "UPDATE allocations SET open_qty = ?2, avg_cost = ?3 WHERE allocation_id = ?1";
    change_row(tx, &no_allocation(allocation), sql, values)?;
    lots.iter()
        .try_for_each(|lot| keep_lot(tx, allocation, lot))
}

fn keep_lot(tx: &Transaction, allocation: &AllocationId, lot: &Lot) -> rusqlite::Result<()> {
    let Lot {
        opened_by,
        qty_open,
        qty_remaining,
        cost,
        opened_ts,
    } = lot;
    let trade = text_of(&allocation.trade_id);
    if owner_of(tx, opened_by)?.is_none() {
        let message = format!("a lot of trade {trade} was opened by an execution without a row");
        return Err(contradiction(message));
    }
    let key = opened_by.full_text();
    let values = params![
        // The execution and the trade are the identity of a lot.
        format!("{key}#{trade}"),
        allocation.full_text(),
        trade,
        contract_of(&allocation.exposure.holding),
        key,
        qty_open.get(),
        qty_remaining.get(),
        cost.map(|px| px.to_string()),
        opened_ts.0,
    ];
    let sql = "INSERT INTO lots VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) \
               ON CONFLICT (lot_id) DO UPDATE SET qty_open = excluded.qty_open, \
               qty_remaining = excluded.qty_remaining, cost_px = excluded.cost_px, \
               opened_ts = excluded.opened_ts";
    tx.execute(sql, values).map(drop)
}

/// The column `contract_id`. Shares that were delivered are no contract.
pub(super) fn contract_of(holding: &Holding) -> Option<String> {
    match holding {
        Holding::Contract(contract) => Some(contract.to_string()),
        Holding::DeliveredStock(_) => None,
    }
}

pub(super) fn protect(tx: &Transaction, changed: &ProtectionChanged) -> rusqlite::Result<()> {
    let ProtectionChanged {
        allocation,
        state,
        required_qty,
        working_qty,
        executable_sell_qty,
        // Two of the `facts`.
        desired: _,
        exits,
        // The tables have no place for the sells that are too many.
        overlap: _,
        adjustments,
    } = changed;
    // Out of `emergency.log` a flatten can be the first record of a share (10 §2, ADR-0057).
    if exits.flatten {
        open_allocation(tx, allocation)?;
    }
    let values = params![
        allocation.full_text(),
        state.to_string(),
        required_qty,
        working_qty,
        executable_sell_qty,
    ];
    let sql = "UPDATE allocations SET protection_state = ?2, required_qty = ?3, working_qty = ?4, \
               executable_sell_qty = ?5 WHERE allocation_id = ?1";
    change_row(tx, &no_allocation(allocation), sql, values)?;
    adjust(tx, &allocation.trade_id, adjustments)
}

/// Each rule that has fired keeps its time.
pub(super) fn change_shield(
    tx: &Transaction,
    record: &Record,
    changed: &ShieldStateChanged,
) -> rusqlite::Result<()> {
    let ShieldStateChanged {
        trade_id,
        state,
        judged_at: _,
        excursion,
        adjustments,
        // The table has no column for it (10 §3).
        excursion_is_whole: _,
    } = changed;
    let branch = match state {
        ShieldState::TimeStopGreen => Some("GREEN"),
        ShieldState::TimeStopRed => Some("RED"),
        _ => None,
    };
    let fired = |rule: ShieldState| (*state == rule).then_some(record.ts_ns.0);
    let trade = text_of(trade_id);
    if *state == ShieldState::Armed {
        // A trade that is given back to the engine starts its shield again.
        tx.execute("DELETE FROM shield_state WHERE trade_id = ?1", [&trade])?;
    }
    let values = params![
        trade,
        state.to_string(),
        branch.map(|_| record.ts_ns.0),
        branch,
        fired(ShieldState::TimeStopGreen),
        fired(ShieldState::SoftStopDone),
        fired(ShieldState::ExtensionLossDone),
        excursion.map(|excursion| excursion.max.to_string()),
        excursion.map(|excursion| excursion.min.to_string()),
    ];
    let sql = "INSERT INTO shield_state \
               SELECT trade_id, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9 FROM trades WHERE trade_id = ?1 \
               ON CONFLICT (trade_id) DO UPDATE SET shield = excluded.shield, \
               time_stop_done_ts = coalesce(time_stop_done_ts, excluded.time_stop_done_ts), \
               branch = coalesce(branch, excluded.branch), \
               profit_locked_ts = coalesce(profit_locked_ts, excluded.profit_locked_ts), \
               soft_stop_done_ts = coalesce(soft_stop_done_ts, excluded.soft_stop_done_ts), \
               extension_done_ts = coalesce(extension_done_ts, excluded.extension_done_ts), \
               excursion_max = excluded.excursion_max, excursion_min = excluded.excursion_min";
    change_row(tx, &no_trade(&trade), sql, values)?;
    adjust(tx, trade_id, adjustments)
}

/// Adds what was worked out other than configured to what the decision already names
/// (REQ-CFG-010). A trade that nobody decided, such as an adopted position, has no such receipt:
/// its adjustments stand in its own row.
fn adjust(
    tx: &Transaction,
    trade_id: &TradeId,
    adjustments: &[Adjustment],
) -> rusqlite::Result<()> {
    let trade = text_of(trade_id);
    let sql = "UPDATE config_receipts \
               SET adjustments_json = json_insert(adjustments_json, '$[#]', json(?2)) \
               WHERE trade_id = ?1";
    for adjustment in adjustments {
        tx.execute(sql, params![trade, json(adjustment)?])?;
    }
    Ok(())
}

pub(super) fn no_trade(trade: &str) -> String {
    format!("there is no trade {trade}")
}

/// Without the account, whose number is not for a message.
fn no_allocation(allocation: &AllocationId) -> String {
    let trade = text_of(&allocation.trade_id);
    format!(
        "trade {trade} has no share in {}",
        allocation.exposure.holding
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projection::testing::trading::{
        allocation, bought, exec, external, holds, lot, order_fill, planned, px, state, trade_id,
        usd, with_order,
    };
    use crate::projection::testing::{Db, id};
    use intellect_core::config::SettingValue;
    use intellect_core::contract::ExposureKey;
    use intellect_core::enums::{Book, Shield};
    use intellect_core::event::{BrokerFact, Event, ExecutionConfirmed};
    use intellect_core::num::{Pct, Px, Qty};
    use intellect_core::reason::ReasonCode;
    use intellect_core::scope::UnderlyingId;
    use intellect_core::trading_types::{
        Delivery, Excursion, ExpiryOutcome, ExpiryReport, OrderState, ReportedContract,
        StandingExits, StopPrice, StopPriceSource,
    };

    const KEY: &str = "ibkr:paper:DU1234567:SPXW:SPX:20261112:5900:C";

    fn other_trade() -> TradeId {
        TradeId::from_bytes(id(0x12)).unwrap()
    }

    fn adjusted(field: &str, cents: i64) -> Adjustment {
        Adjustment {
            field: field.to_owned(),
            configured: SettingValue::Px(px(412)),
            applied: SettingValue::Px(px(cents)),
            reason_code: ReasonCode::OutOfScope,
        }
    }

    #[test]
    fn t_a_007_a_trade_is_one_row_and_what_its_plan_does_not_name_is_null() {
        let mut db = Db::with_decision();
        db.apply(Event::TradePlanned(planned())).unwrap();
        let manual = TradePlanned {
            trade_id: other_trade(),
            book: Book::Live,
            continuation_of: Some(trade_id()),
            source: TradeSource::Manual {
                decision_id: DecisionId::from_bytes(id(3)).unwrap(),
                wealth_plan: None,
            },
            management: Management::UserManaged { target_pct: None },
            instrument: UnderlyingId::Qqq,
            vix_at_entry: None,
            ..planned()
        };
        db.apply(Event::TradePlanned(manual)).unwrap();
        let unowned = external(TradeId::from_bytes(id(0x13)).unwrap());
        db.apply(Event::TradePlanned(unowned)).unwrap();
        let rows = [
            "'#11' 'PAPER' 'ibkr' 'paper' 'DU1234567' NULL 'STRATEGY' 'SYSTEM_MANAGED' \
             'spx_oss_2m' 3 'spx_oss_call_2m' 1 7 '#03' 'SPX' 'SINGLE' 'PLANNED' 'RAPID' '0.03' 43 \
             '16.25' 'WM235K' NULL NULL NULL 2",
            "'#12' 'LIVE' 'ibkr' 'paper' 'DU1234567' '#11' 'MANUAL' 'USER_MANAGED' NULL NULL NULL \
             NULL NULL '#03' 'QQQ' 'SINGLE' 'PLANNED' NULL NULL 43 NULL NULL NULL NULL NULL 3",
            "'#13' 'PAPER' 'ibkr' 'paper' 'DU1234567' NULL 'EXTERNAL' 'UNRESOLVED' NULL NULL NULL \
             NULL NULL NULL 'SPX' 'SINGLE' 'PLANNED' NULL NULL 43 NULL NULL NULL NULL NULL 4",
        ];
        assert_eq!(db.short("trades"), rows);
        let message = db.refused(Event::TradePlanned(planned()), &["trades", "journal"]);
        assert_eq!(message, "UNIQUE constraint failed: trades.trade_id");
    }

    /// REQ-CFG-009: the receipt of the decision becomes that of its trade, byte for byte.
    #[test]
    fn a_trade_has_what_the_configuration_said_when_it_was_decided() {
        let mut db = Db::with_decision();
        db.apply(Event::TradePlanned(planned())).unwrap();
        let row = concat!(
            r##"'#11' '#03' 43 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad' "##,
            r#"'{"risk_capital":{"value":"5000.00","source":"account equity"}}' "#,
            r#"'["instrument.SPX.strike_window"]' "#,
            r#"'[{"gate":"quote_qualified","verdict":"PASS","values":{"spread":"0.05"},"#,
            r#""conditions":[]}]' "#,
            r#"'[{"field":"target_pct","configured":"0.25","applied":"0.20","#,
            r#""reason_code":"OUT_OF_SCOPE"}]'"#,
        );
        assert_eq!(db.short("config_receipts"), [row]);
        // Nobody decided it.
        db.apply(Event::TradePlanned(external(other_trade())))
            .unwrap();
        assert_eq!(db.rows("config_receipts").len(), 1);
    }

    #[test]
    fn a_trade_whose_decision_has_no_receipt_is_refused() {
        let mut db = Db::with_decision();
        let without = crate::projection::decisions::tests::examples().swap_remove(1);
        db.apply(without).unwrap();
        let by = |number| TradePlanned {
            source: TradeSource::Manual {
                decision_id: DecisionId::from_bytes(id(number)).unwrap(),
                wealth_plan: None,
            },
            ..planned()
        };
        let tables = ["trades", "config_receipts", "journal"];
        let message = db.refused(Event::TradePlanned(by(9)), &tables);
        let ids = [0x11, 9].map(|number| canonical_text(&id(number)));
        let expected = format!(
            "trade {} names decision {}, which has no row",
            ids[0], ids[1]
        );
        assert_eq!(message, expected);
        let message = db.refused(Event::TradePlanned(by(4)), &tables);
        let expected = "NOT NULL constraint failed: config_receipts.config_version";
        assert_eq!(message, expected);
    }

    #[test]
    fn t_a_007_a_trade_keeps_when_it_opened_first_and_when_it_closed() {
        let mut db = Db::with_decision();
        db.apply(Event::TradePlanned(planned())).unwrap();
        let sql = "SELECT concat_ws(' ', state, ifnull(opened_ts, '-'), ifnull(closed_ts, '-'), \
                   last_seq) FROM trades";
        for (to, row) in [
            (TradeState::EntryWorking, "ENTRY_WORKING - - 3"),
            (TradeState::Open, "OPEN 40 - 4"),
            (TradeState::FlatPendingFinal, "FLAT_PENDING_FINAL 40 - 5"),
            (TradeState::Open, "OPEN 40 - 6"),
            (TradeState::Exiting, "EXITING 40 - 7"),
            (TradeState::ClosedFinal, "CLOSED_FINAL 40 80 8"),
        ] {
            db.apply(state(to)).unwrap();
            let found: String = db.db.query_row(sql, [], |row| row.get(0)).unwrap();
            assert_eq!(found, row);
        }
        let mut db = Db::new();
        let message = db.refused(state(TradeState::Abandoned(None)), &["trades"]);
        assert_eq!(message, no_trade(&text_of(&trade_id())));
        db.apply(Event::TradePlanned(external(trade_id()))).unwrap();
        db.apply(state(TradeState::Abandoned(None))).unwrap();
        let found: String = db.db.query_row(sql, [], |row| row.get(0)).unwrap();
        assert_eq!(found, "ABANDONED - - 2");
    }

    /// The database of `with_order`, and an execution of 4 contracts as its record 4.
    fn with_execution() -> Db {
        let mut db = with_order();
        let fact = BrokerFact::Fill {
            execution: bought(exec("E1", 1), 4, 400),
            order: order_fill(OrderState::Partial, 4, Some(px(400)), 6),
        };
        let trade_id = Some(trade_id());
        db.apply(Event::ExecutionConfirmed(ExecutionConfirmed {
            fact,
            trade_id,
        }))
        .unwrap();
        db
    }

    #[test]
    fn t_a_007_the_share_of_a_trade_is_there_with_its_first_order_and_follows_its_lots() {
        let mut db = with_execution();
        let row = |rest: &str| format!("'{KEY}##11' '{KEY}' '#11' NULL 'SINGLE' {rest} 0 0 0");
        let empty = row("'SYSTEM_MANAGED' 0 NULL 'NONE'");
        assert_eq!(db.short("allocations"), [empty]);
        assert!(db.rows("lots").is_empty());

        let first = || exec("E1", 1);
        let of_the_lot = |rest: &str| {
            let key = "ibkr:paper:DU1234567:E1:1";
            let contract = "SPXW:SPX:20261112:5900:C";
            format!("'{key}##11' '{KEY}##11' '#11' '{contract}' '{key}' {rest} 77")
        };
        let opened = holds(4, Some(px(400)), vec![lot(first(), [4, 4], Some(px(400)))]);
        db.apply(Event::AllocationChanged(opened)).unwrap();
        let held = row("'SYSTEM_MANAGED' 4 '4.00' 'NONE'");
        assert_eq!(db.short("allocations"), [held]);
        assert_eq!(db.short("lots"), [of_the_lot("4 4 '4.00'")]);

        // The venue corrected its price to one that cannot be booked. It is not zero.
        let unpriced = holds(3, None, vec![lot(first(), [4, 3], None)]);
        db.apply(Event::AllocationChanged(unpriced)).unwrap();
        let held = row("'SYSTEM_MANAGED' 3 NULL 'NONE'");
        assert_eq!(db.short("allocations"), [held]);
        assert_eq!(db.short("lots"), [of_the_lot("4 3 NULL")]);

        // A lot that is closed keeps its row. One that did not change is not named.
        let closed = holds(0, None, vec![lot(first(), [4, 0], Some(px(405)))]);
        db.apply(Event::AllocationChanged(closed)).unwrap();
        let nothing = holds(0, None, vec![]);
        db.apply(Event::AllocationChanged(nothing)).unwrap();
        assert_eq!(db.short("lots"), [of_the_lot("4 0 '4.05'")]);
    }

    /// Every one is a mistake of the engine, and nothing of it stays.
    #[test]
    fn a_share_without_its_trade_and_a_lot_without_its_execution_are_refused() {
        let tables = ["allocations", "lots", "trades", "journal"];
        let changed = |lots| Event::AllocationChanged(holds(4, Some(px(400)), lots));
        let mut db = Db::new();
        let message = db.refused(changed(vec![]), &tables);
        assert_eq!(message, no_trade(&text_of(&trade_id())));
        let mut db = with_execution();
        for key in [exec("E1", 2), exec("E2", 1)] {
            let message = db.refused(changed(vec![lot(key, [4, 4], None)]), &tables);
            let trade = text_of(&trade_id());
            let expected =
                format!("a lot of trade {trade} was opened by an execution without a row");
            assert_eq!(message, expected);
        }
    }

    /// Shares that were delivered are no contract, and one execution can open lots of two trades.
    #[test]
    fn delivered_stock_has_a_share_and_a_lot_without_a_contract() {
        let mut db = with_execution();
        db.apply(Event::TradePlanned(external(other_trade())))
            .unwrap();
        let exposure = ExposureKey {
            holding: Holding::DeliveredStock(UnderlyingId::Spy),
            ..allocation().exposure
        };
        let delivered = AllocationChanged {
            allocation: AllocationId {
                exposure,
                trade_id: other_trade(),
            },
            management: Management::Unresolved,
            ..holds(100, Some(px(50_300)), vec![])
        };
        let delivered = AllocationChanged {
            lots: vec![lot(exec("E1", 1), [100, 100], Some(px(50_300)))],
            ..delivered
        };
        db.apply(Event::AllocationChanged(delivered)).unwrap();
        let stock = "ibkr:paper:DU1234567:STK:SPY";
        let share =
            format!("'{stock}##12' '{stock}' '#12' NULL 'SINGLE' 'UNRESOLVED' 100 '503.00' 'NONE'");
        assert_eq!(db.short("allocations")[1], format!("{share} 0 0 0"));
        let key = "ibkr:paper:DU1234567:E1:1";
        let lot = format!("'{key}##12' '{stock}##12' '#12' NULL '{key}' 100 100 '503.00' 77");
        assert_eq!(db.short("lots"), [lot]);
    }

    /// An outcome at expiry that two trades share names no trade, and it opens a lot in each.
    #[test]
    fn a_lot_can_be_opened_by_an_execution_that_names_no_trade() {
        let mut db = with_order();
        db.apply(Event::TradePlanned(external(other_trade())))
            .unwrap();
        let report = ExpiryReport {
            key: exec("X1", 1),
            contract: ReportedContract {
                native: "735184421".to_owned(),
                holding: Some(allocation().exposure.holding),
            },
            qty: Qty::new(2),
            outcome: ExpiryOutcome::Exercised(Delivery {
                cash: usd(5),
                settlement_px: None,
            }),
            venue_ts: None,
        };
        let closed_at = None;
        db.apply(Event::ExecutionConfirmed(ExecutionConfirmed {
            fact: BrokerFact::Expiry { report, closed_at },
            trade_id: None,
        }))
        .unwrap();
        for trade_id in [trade_id(), other_trade()] {
            let opened = AllocationChanged {
                allocation: AllocationId {
                    trade_id,
                    ..allocation()
                },
                ..holds(100, None, vec![lot(exec("X1", 1), [100, 100], None)])
            };
            db.apply(Event::AllocationChanged(opened)).unwrap();
        }
        let key = "ibkr:paper:DU1234567:X1:1";
        let sql = "SELECT group_concat(lot_id, ' ') FROM lots";
        let lots: String = db.db.query_row(sql, [], |row| row.get(0)).unwrap();
        let [first, second] = [trade_id(), other_trade()].map(|id| text_of(&id));
        assert_eq!(lots, format!("{key}#{first} {key}#{second}"));
    }

    #[test]
    fn who_manages_a_trade_follows_the_share_that_says_it() {
        let mut db = with_execution();
        let sql = "SELECT concat_ws(' ', trades.policy, ifnull(shield, '-'), \
                   ifnull(target_pct, '-'), allocations.policy, last_seq) \
                   FROM trades JOIN allocations USING (trade_id)";
        let target_pct = Some(Pct::from_micros(25_000));
        let shield = Shield::Day;
        for (management, row) in [
            (
                Management::ProtectionOnly { shield, target_pct },
                "PROTECTION_ONLY DAY 0.025 PROTECTION_ONLY 5",
            ),
            (
                Management::UserManaged { target_pct },
                "USER_MANAGED - 0.025 USER_MANAGED 6",
            ),
            (
                Management::UserManaged { target_pct: None },
                "USER_MANAGED - - USER_MANAGED 7",
            ),
        ] {
            let changed = AllocationChanged {
                management,
                ..holds(4, Some(px(400)), vec![])
            };
            db.apply(Event::AllocationChanged(changed)).unwrap();
            let found: String = db.db.query_row(sql, [], |row| row.get(0)).unwrap();
            assert_eq!(found, row);
        }
    }

    #[test]
    fn t_a_007_the_protection_of_a_share_is_its_state_and_three_quantities() {
        let mut db = with_order();
        let changed = |state, [required_qty, working_qty, executable_sell_qty]: [u32; 3]| {
            Event::ProtectionChanged(ProtectionChanged {
                allocation: allocation(),
                state,
                required_qty,
                working_qty,
                executable_sell_qty,
                desired: None,
                exits: StandingExits::default(),
                adjustments: vec![],
                overlap: None,
            })
        };
        let columns = |db: &Db| db.short("allocations")[0].clone();
        db.apply(changed(ProtectionState::Covered, [5, 4, 3]))
            .unwrap();
        assert!(columns(&db).ends_with(" 'SYSTEM_MANAGED' 0 NULL 'COVERED' 5 4 3"));
        let waits = ProtectionState::Gap { waits_for: None };
        db.apply(changed(waits, [2, 0, 1])).unwrap();
        assert!(columns(&db).ends_with(" 'SYSTEM_MANAGED' 0 NULL 'GAP' 2 0 1"));
        // A change of its lots leaves them alone.
        db.apply(Event::AllocationChanged(holds(4, None, vec![])))
            .unwrap();
        assert!(columns(&db).ends_with(" 'SYSTEM_MANAGED' 4 NULL 'GAP' 2 0 1"));

        let mut db = Db::with_decision();
        db.apply(Event::TradePlanned(planned())).unwrap();
        let none = changed(ProtectionState::None, [0; 3]);
        let message = db.refused(none, &["allocations", "journal"]);
        let trade = text_of(&trade_id());
        let expected = format!("trade {trade} has no share in SPXW:SPX:20261112:5900:C");
        assert_eq!(message, expected);
        // The owner's flatten makes it, as an order does: `emergency.log` can bring it first.
        let Event::ProtectionChanged(mut flatten) = changed(ProtectionState::ExitMode, [0; 3])
        else {
            unreachable!();
        };
        flatten.exits.flatten = true;
        db.apply(Event::ProtectionChanged(flatten)).unwrap();
        assert!(columns(&db).ends_with(" 'SYSTEM_MANAGED' 0 NULL 'EXIT_MODE' 0 0 0"));
    }

    #[test]
    fn the_takeover_out_of_the_emergency_log_brings_the_policy_and_no_quantity() {
        let mut db = Db::with_decision();
        db.apply(Event::TradePlanned(planned())).unwrap();
        let bought_since = lot(exec("E9", 1), [4, 4], Some(px(400)));
        let taken_over = |lots| {
            Event::AllocationChanged(AllocationChanged {
                management: Management::UserManaged { target_pct: None },
                ..holds(4, Some(px(400)), lots)
            })
        };
        // No table has the execution of this lot: only memory knew it.
        db.apply(taken_over(vec![bought_since])).unwrap();
        let row = db.short("allocations")[0].clone();
        assert!(row.contains(" 'USER_MANAGED' 0 NULL "), "{row}");
        assert_eq!(db.short("lots").len(), 0);
    }

    #[test]
    fn t_fsm_067_each_rule_of_a_shield_keeps_the_time_at_which_it_fired() {
        let changed = |state, excursion: Option<[Px; 2]>| {
            Event::ShieldStateChanged(ShieldStateChanged {
                trade_id: trade_id(),
                state,
                judged_at: Some(StopPrice {
                    price: px(1),
                    source: StopPriceSource::Mark,
                }),
                excursion: excursion.map(|[max, min]| Excursion { max, min }),
                adjustments: vec![],
                excursion_is_whole: true,
            })
        };
        let seen = |cents: [i64; 2]| Some(cents.map(px));
        let mut db = with_order();
        for (state, excursion, row) in [
            (
                ShieldState::Armed,
                None,
                "'ARMED' NULL NULL NULL NULL NULL NULL NULL",
            ),
            (
                ShieldState::TimeStopGreen,
                seen([412, 390]),
                "'TIME_STOP_GREEN' 50 'GREEN' 50 NULL NULL '4.12' '3.90'",
            ),
            (
                ShieldState::Extended,
                seen([415, 390]),
                "'EXTENDED' 50 'GREEN' 50 NULL NULL '4.15' '3.90'",
            ),
            (
                ShieldState::ExtensionLossDone,
                seen([415, 380]),
                "'EXTENSION_LOSS_DONE' 50 'GREEN' 50 NULL 70 '4.15' '3.80'",
            ),
            (
                ShieldState::Exiting,
                seen([415, 320]),
                "'EXITING' 50 'GREEN' 50 NULL 70 '4.15' '3.20'",
            ),
        ] {
            db.apply(changed(state, excursion)).unwrap();
            assert_eq!(db.short("shield_state"), [format!("'#11' {row}")]);
        }
        let mut db = with_order();
        db.apply(changed(ShieldState::TimeStopRed, None)).unwrap();
        db.apply(changed(ShieldState::SoftStopDone, None)).unwrap();
        let row = "'#11' 'SOFT_STOP_DONE' 40 'RED' NULL 50 NULL NULL NULL";
        assert_eq!(db.short("shield_state"), [row]);
    }

    /// REQ-CFG-010: what the decision, the protection and the shield worked out, in their order.
    #[test]
    fn what_was_changed_to_a_legal_value_is_added_to_the_receipt_of_the_configuration() {
        let mut db = with_order();
        let protected = |allocation, adjustments| {
            Event::ProtectionChanged(ProtectionChanged {
                allocation,
                state: ProtectionState::Placing,
                required_qty: 0,
                working_qty: 0,
                executable_sell_qty: 0,
                desired: None,
                exits: StandingExits::default(),
                adjustments,
                overlap: None,
            })
        };
        let two = vec![adjusted("target_px", 420), adjusted("a \"b\" é/\\", 421)];
        db.apply(protected(allocation(), two)).unwrap();
        let shield = |trade_id| {
            Event::ShieldStateChanged(ShieldStateChanged {
                trade_id,
                state: ShieldState::Armed,
                judged_at: None,
                excursion: None,
                adjustments: vec![adjusted("hard_stop_pct", 422)],
                excursion_is_whole: true,
            })
        };
        db.apply(shield(trade_id())).unwrap();
        let sql = "SELECT adjustments_json FROM config_receipts";
        let found: String = db.db.query_row(sql, [], |row| row.get(0)).unwrap();
        let expected = concat!(
            r#"[{"field":"target_pct","configured":"0.25","applied":"0.20","#,
            r#""reason_code":"OUT_OF_SCOPE"},"#,
            r#"{"field":"target_px","configured":"4.12","applied":"4.20","#,
            r#""reason_code":"OUT_OF_SCOPE"},"#,
            r#"{"field":"a \"b\" é/\\","configured":"4.12","applied":"4.21","#,
            r#""reason_code":"OUT_OF_SCOPE"},"#,
            r#"{"field":"hard_stop_pct","configured":"4.12","applied":"4.22","#,
            r#""reason_code":"OUT_OF_SCOPE"}]"#,
        );
        assert_eq!(found, expected);
        // A position that was adopted has a shield and no decision. Its protection must not fail
        // because the adjustment has no receipt to stand in.
        db.apply(Event::TradePlanned(external(other_trade())))
            .unwrap();
        db.apply(shield(other_trade())).unwrap();
        assert_eq!(db.rows("shield_state").len(), 2);
        assert_eq!(db.rows("config_receipts").len(), 1);
    }

    #[test]
    fn a_shield_that_is_armed_again_starts_without_a_time_and_one_without_a_trade_is_refused() {
        let changed = |state| {
            Event::ShieldStateChanged(ShieldStateChanged {
                trade_id: trade_id(),
                state,
                judged_at: None,
                excursion: None,
                adjustments: vec![],
                excursion_is_whole: true,
            })
        };
        let mut db = with_order();
        db.apply(changed(ShieldState::TimeStopGreen)).unwrap();
        db.apply(changed(ShieldState::Armed)).unwrap();
        let row = "'#11' 'ARMED' NULL NULL NULL NULL NULL NULL NULL";
        assert_eq!(db.short("shield_state"), [row]);
        db.apply(changed(ShieldState::TimeStopRed)).unwrap();
        let row = "'#11' 'TIME_STOP_RED' 60 'RED' NULL NULL NULL NULL NULL";
        assert_eq!(db.short("shield_state"), [row]);

        let mut db = Db::new();
        let message = db.refused(changed(ShieldState::Exiting), &["shield_state", "journal"]);
        assert_eq!(message, no_trade(&text_of(&trade_id())));
    }
}
