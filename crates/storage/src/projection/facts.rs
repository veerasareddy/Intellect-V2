//! The columns of migration 0006: what the records say of an order, a trade, an execution and a share
//! besides what the first tables held (10 §3, ADR-0054, ADR-0057).
//!
//! They stand apart from the other columns because the migration fills them too. It runs the same
//! function over the journal, on rows that are there already. So none of these columns may depend on
//! a value that a later record changes.

use super::json;
use super::orders::text_of_order;
use super::trades::text_of;
use crate::journal::{RecordError, decoded};
use intellect_core::event::{
    BrokerFact, Event, EventType, ExecutionCorrected, OrderCreated, ProtectionChanged,
};
use intellect_core::id::{OrderId, TradeId};
use intellect_core::num::Px;
use intellect_core::reason::Reason;
use intellect_core::scope::ExecKey;
use intellect_core::signal_types::Adjustment;
use intellect_core::time::TsNs;
use intellect_core::trading_types::{
    EntryKind, ExpiryOutcome, ExpiryReport, OrderPurpose, ProtectionState, SettlementSource,
    TradeState,
};
use rusqlite::types::Type;
use rusqlite::{Error, Transaction, params};

/// The records that `keep` takes something from.
const KINDS: [EventType; 14] = [
    EventType::OrderCreated,
    EventType::OrderAcked,
    EventType::OrderReplaceRequested,
    EventType::OrderNotSent,
    EventType::OrderUnknown,
    EventType::OrderRejected,
    EventType::OrderCancelled,
    EventType::OrderResolvedOffPlatform,
    EventType::TradeStateChanged,
    EventType::ProtectionChanged,
    EventType::ShieldStateChanged,
    EventType::ExecutionConfirmed,
    EventType::ExecutionCorrected,
    EventType::LedgerEntryPosted,
];

/// Fills the columns from the whole journal: the second half of migration 0006.
pub(crate) fn fill(tx: &Transaction) -> rusqlite::Result<()> {
    let sql = "SELECT type, schema_version, payload, ts_ns FROM journal ORDER BY seq";
    let mut query = tx.prepare(sql)?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let not_read = |error| Error::FromSqlConversionFailure(2, Type::Blob, Box::new(error));
        let kind = EventType::from_row(row.get(0)?, row.get(1)?)
            .map_err(|error| not_read(RecordError::from(error)))?;
        if !KINDS.contains(&kind) {
            continue;
        }
        let event = decoded(kind, &row.get::<_, Vec<u8>>(2)?).map_err(not_read)?;
        keep(tx, TsNs(row.get(3)?), &event)?;
    }
    Ok(())
}

/// Writes what the record says into its rows, which the projection of the record has made or found.
pub(super) fn keep(tx: &Transaction, ts_ns: TsNs, event: &Event) -> rusqlite::Result<()> {
    match event {
        Event::OrderCreated(created) => create(tx, created),
        // A change that was refused is acknowledged too, and the first time stays.
        Event::OrderAcked(it) => {
            let sql = "UPDATE orders SET acked_ts = coalesce(acked_ts, ?2) WHERE order_id = ?1";
            let order = text_of_order(&it.order_id);
            tx.execute(sql, params![order, ts_ns.0]).map(drop)
        }
        Event::OrderReplaceRequested(it) => {
            let sql = "UPDATE orders SET mark = ?2 WHERE order_id = ?1";
            let mark = it.mark.map(|mark| mark.to_string());
            of_order(tx, &it.order_id, sql, &[mark])
        }
        Event::OrderNotSent(it) => {
            let sql = "UPDATE orders SET not_sent_reason = ?2, not_sent_evidence_json = ?3 \
                       WHERE order_id = ?1";
            of_order(tx, &it.order_id, sql, &in_columns(Some(&it.reason))?)
        }
        Event::OrderUnknown(it) => {
            let sql = "UPDATE orders SET unknown_cause = ?2 WHERE order_id = ?1";
            of_order(tx, &it.order_id, sql, &[Some(it.cause.to_string())])
        }
        Event::OrderRejected(it) => {
            let sql = "UPDATE orders SET reject_class = ?2 WHERE order_id = ?1";
            of_order(tx, &it.order_id, sql, &[Some(it.class.to_string())])
        }
        Event::OrderCancelled(it) => {
            let sql = "UPDATE orders SET cancel_code = ?2, cancel_text = ?3 WHERE order_id = ?1";
            let text = it.venue_text.as_ref().map(|text| text.0.clone());
            of_order(tx, &it.order_id, sql, &[it.venue_code.clone(), text])
        }
        Event::OrderResolvedOffPlatform(it) => {
            let sql = "UPDATE orders SET owner_reference = ?2, owner_note = ?3 WHERE order_id = ?1";
            let words = [Some(it.broker_reference.clone()), Some(it.note.clone())];
            of_order(tx, &it.order_id, sql, &words)
        }
        Event::TradeStateChanged(it) => {
            let TradeState::Abandoned(Some(reason)) = &it.state else {
                return Ok(());
            };
            let [code, evidence] = in_columns(Some(reason))?;
            let sql = "UPDATE trades SET abandon_reason = ?2, abandon_evidence_json = ?3 \
                       WHERE trade_id = ?1";
            tx.execute(sql, params![text_of(&it.trade_id), code, evidence])
                .map(drop)
        }
        Event::ProtectionChanged(it) => {
            protect(tx, it)?;
            adjust(tx, &it.allocation.trade_id, &it.adjustments)
        }
        Event::ShieldStateChanged(it) => adjust(tx, &it.trade_id, &it.adjustments),
        Event::ExecutionConfirmed(now)
        | Event::ExecutionCorrected(ExecutionCorrected { now, .. }) => match &now.fact {
            BrokerFact::Expiry { report, closed_at } => {
                expire(tx, report, closed_at.map(|price| price.source))
            }
            BrokerFact::Fill { .. } | BrokerFact::Unmatched(_) => Ok(()),
        },
        Event::LedgerEntryPosted(it) => match &it.kind {
            EntryKind::Settlement {
                key,
                underlying: Some(settled),
            } => {
                let set = "settlement_px = ?6, settlement_source = ?7";
                let price = settled.price.to_string();
                of_execution(tx, key, set, &[price, settled.source.to_string()])
            }
            _ => Ok(()),
        },
        // Every other record has a column for all that a page asks for, or none reads it back.
        _ => Ok(()),
    }
}

fn create(tx: &Transaction, created: &OrderCreated) -> rusqlite::Result<()> {
    let mark = match created.purpose {
        OrderPurpose::Entry | OrderPurpose::Unknown => None,
        OrderPurpose::Protect(mark) | OrderPurpose::Exit(mark) => Some(mark.to_string()),
    };
    let sql = "UPDATE orders SET mark = ?2 WHERE order_id = ?1";
    of_order(tx, &created.order_id, sql, &[mark])?;
    let sql = "UPDATE order_contract_refs SET series_version = ?2 WHERE order_id = ?1";
    let version = created.contract.series_version.get();
    tx.execute(sql, params![text_of_order(&created.order_id), version])
        .map(drop)
}

/// `values` are the parameters from the second one on.
fn of_order(
    tx: &Transaction,
    order_id: &OrderId,
    sql: &str,
    values: &[Option<String>],
) -> rusqlite::Result<()> {
    let order = Some(text_of_order(order_id));
    let values = std::iter::once(&order).chain(values);
    tx.execute(sql, rusqlite::params_from_iter(values))
        .map(drop)
}

/// A reason in its two columns.
fn in_columns(reason: Option<&Reason>) -> rusqlite::Result<[Option<String>; 2]> {
    let Some(reason) = reason else {
        return Ok([None, None]);
    };
    Ok([Some(reason.code.to_string()), Some(json(&reason.evidence)?)])
}

fn protect(tx: &Transaction, changed: &ProtectionChanged) -> rusqlite::Result<()> {
    let waits_for = match &changed.state {
        ProtectionState::Obligated { waits_for } | ProtectionState::Gap { waits_for } => {
            waits_for.as_ref()
        }
        _ => None,
    };
    let (failed, next_try) = match &changed.state {
        ProtectionState::SlowRetry { after, next_try } => (Some(after), next_try.map(|it| it.0)),
        ProtectionState::CannotPlace { after } => (Some(after), None),
        _ => (None, None),
    };
    let [wait_reason, wait_evidence] = in_columns(waits_for)?;
    let px = |px: Px| px.to_string();
    let values = params![
        changed.allocation.full_text(),
        changed.desired.map(|target| px(target.price)),
        changed.desired.map(|target| target.mark.to_string()),
        changed.exits.stop.map(|stop| stop.to_string()),
        changed.exits.flatten,
        changed.exits.limit_exit.map(px),
        wait_reason,
        wait_evidence,
        failed.map(text_of_order),
        next_try,
    ];
    let sql = "UPDATE allocations SET target_px = ?2, target_mark = ?3, stop_exit = ?4, \
               flatten_stands = ?5, limit_exit_px = ?6, wait_reason = ?7, wait_evidence_json = ?8, \
               failed_order_id = ?9, next_try_ts = ?10 WHERE allocation_id = ?1";
    tx.execute(sql, values).map(drop)
}

/// A trade with a decision has its adjustments in `config_receipts`.
fn adjust(
    tx: &Transaction,
    trade_id: &TradeId,
    adjustments: &[Adjustment],
) -> rusqlite::Result<()> {
    let sql = "UPDATE trades SET \
               adjustments_json = json_insert(coalesce(adjustments_json, '[]'), '$[#]', json(?2)) \
               WHERE trade_id = ?1 AND decision_id IS NULL";
    for adjustment in adjustments {
        tx.execute(sql, params![text_of(trade_id), json(adjustment)?])?;
    }
    Ok(())
}

/// A report that comes again for an end that is known already changes nothing that is known.
fn expire(
    tx: &Transaction,
    report: &ExpiryReport,
    source: Option<SettlementSource>,
) -> rusqlite::Result<()> {
    let (outcome, delivery) = match report.outcome {
        ExpiryOutcome::Worthless => ("WORTHLESS", None),
        ExpiryOutcome::CashSettled(delivery) => ("CASH_SETTLED", Some(delivery)),
        ExpiryOutcome::Exercised(delivery) => ("EXERCISED", Some(delivery)),
        ExpiryOutcome::Assigned(delivery) => ("ASSIGNED", Some(delivery)),
    };
    let price = delivery.and_then(|delivery| delivery.settlement_px);
    let set = "expiry_outcome = coalesce(expiry_outcome, ?6), \
               settlement_px = coalesce(settlement_px, ?7), \
               settlement_source = coalesce(settlement_source, ?8)";
    let values = [
        Some(outcome.to_owned()),
        price.map(|price| price.to_string()),
        source.map(|source| source.to_string()),
    ];
    of_execution(tx, &report.key, set, &values)
}

/// `values` are the parameters from the sixth one on.
fn of_execution(
    tx: &Transaction,
    key: &ExecKey,
    set: &str,
    values: &[impl rusqlite::ToSql],
) -> rusqlite::Result<()> {
    let sql = format!(
        "UPDATE executions SET {set} WHERE venue = ?1 AND environment = ?2 AND account = ?3 \
         AND native_exec_id = ?4 AND correction_seq = ?5"
    );
    let account = key.account();
    let (venue, environment) = (
        account.venue().to_string(),
        account.environment().to_string(),
    );
    let (number, correction) = (account.number(), key.correction_seq().get());
    let native = key.native_exec_id();
    let of_key: [&dyn rusqlite::ToSql; 5] = [&venue, &environment, &number, &native, &correction];
    let values = values.iter().map(|value| value as &dyn rusqlite::ToSql);
    let all = of_key.into_iter().chain(values);
    tx.execute(&sql, rusqlite::params_from_iter(all)).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open::MAIN;
    use crate::projection::testing::trading::{
        acked, allocation, contract, created, entry, exec, external, holds, order_id, planned, px,
        state, trade_id, usd, with_order,
    };
    use crate::projection::testing::{Db, id, rows};
    use intellect_core::config::SettingValue;
    use intellect_core::contract::Holding;
    use intellect_core::event::{
        ExecutionConfirmed, OrderCancelled, OrderNotSent, OrderRejected, OrderReplaceRequested,
        OrderResolvedOffPlatform, OrderUnknown, ShieldStateChanged,
    };
    use intellect_core::num::{CurrencyCode, Money, Qty};
    use intellect_core::reason::ReasonCode;
    use intellect_core::trading_types::{
        AckOutcome, Delivery, DesiredTarget, LedgerAccount, NativeOrderIdentity, OrderMark,
        RejectClass, ReportedContract, SettlementPrice, ShieldState, StandingExits, StopExit,
        UnknownCause, VenueText, WorkingState,
    };
    use rusqlite::types::Value;
    use rusqlite::{Connection, params_from_iter};
    use rusqlite_migration::Migrations;
    use std::num::NonZeroU32;

    fn reason(code: ReasonCode) -> Reason {
        Reason::new(code, [])
    }

    /// The columns of the one row of a table, `NULL` for what is missing.
    fn one(db: &Db, columns: &str, table: &str) -> String {
        let columns: Vec<String> = columns
            .split(' ')
            .map(|column| format!("coalesce({column}, 'NULL')"))
            .collect();
        let sql = format!("SELECT concat_ws(' ', {}) FROM {table}", columns.join(", "));
        db.db.query_row(&sql, [], |row| row.get(0)).unwrap()
    }

    fn protection(state: ProtectionState) -> ProtectionChanged {
        ProtectionChanged {
            allocation: allocation(),
            state,
            required_qty: 10,
            working_qty: 0,
            executable_sell_qty: 0,
            desired: None,
            exits: StandingExits::default(),
            adjustments: vec![],
            overlap: None,
        }
    }

    fn adjustment(cents: i64) -> Adjustment {
        Adjustment {
            field: "shield.rapid.target".to_owned(),
            configured: SettingValue::Px(px(412)),
            applied: SettingValue::Px(px(cents)),
            reason_code: ReasonCode::OutOfScope,
        }
    }

    fn expiry(price: Option<Px>, closed_at: Option<SettlementPrice>) -> Event {
        let cash = Money::from_micros(0, CurrencyCode::Usd);
        Event::ExecutionConfirmed(ExecutionConfirmed {
            fact: BrokerFact::Expiry {
                report: ExpiryReport {
                    key: exec("X1", 1),
                    contract: ReportedContract {
                        native: "735184421".to_owned(),
                        holding: Some(Holding::Contract(contract())),
                    },
                    qty: Qty::new(4),
                    outcome: ExpiryOutcome::CashSettled(Delivery {
                        cash,
                        settlement_px: price,
                    }),
                    venue_ts: None,
                },
                closed_at,
            },
            trade_id: Some(trade_id()),
        })
    }

    fn settled(cents: i64, source: SettlementSource) -> SettlementPrice {
        SettlementPrice {
            price: px(cents),
            source,
        }
    }

    fn settlement(underlying: Option<SettlementPrice>) -> Event {
        let kind = EntryKind::Settlement {
            key: exec("X1", 1),
            underlying,
        };
        let at_cost = LedgerAccount::Position(Holding::Contract(contract()));
        entry(kind, [LedgerAccount::Cash, at_cost], [usd(5); 2])
    }

    fn asked(mark: Option<OrderMark>) -> Event {
        Event::OrderReplaceRequested(OrderReplaceRequested {
            order_id: order_id(),
            terms: created().terms,
            mark,
            reservation: usd(4_000),
            adds_exposure: None,
        })
    }

    fn works() -> Event {
        let outcome = AckOutcome::Works(WorkingState::Acked);
        acked(outcome, created().terms, "", 4_000)
    }

    fn not_sent() -> Event {
        Event::OrderNotSent(OrderNotSent {
            order_id: order_id(),
            reason: reason(ReasonCode::VenueRejected),
        })
    }

    fn rejected() -> Event {
        Event::OrderRejected(OrderRejected {
            order_id: order_id(),
            class: RejectClass::Permanent,
            reason: reason(ReasonCode::VenueRejected),
            venue_text: None,
            host_ids: vec![],
        })
    }

    fn cancelled() -> Event {
        Event::OrderCancelled(OrderCancelled {
            order_id: order_id(),
            venue_code: Some("202".to_owned()),
            venue_text: Some(VenueText("Order Canceled".to_owned())),
            host_ids: vec![],
        })
    }

    fn shield() -> Event {
        Event::ShieldStateChanged(ShieldStateChanged {
            trade_id: trade_id(),
            state: ShieldState::Armed,
            judged_at: None,
            excursion: None,
            adjustments: vec![adjustment(415)],
            excursion_is_whole: true,
        })
    }

    /// The same end as the first correction of it.
    fn corrected(first: Event) -> Event {
        let Event::ExecutionConfirmed(mut now) = first else {
            panic!("{first:?}");
        };
        if let BrokerFact::Expiry { report, .. } = &mut now.fact {
            report.key = exec("X1", 2);
        }
        let corrects = NonZeroU32::MIN;
        Event::ExecutionCorrected(ExecutionCorrected { now, corrects })
    }

    /// Every record that fills a column of this migration, on the trade of the examples.
    fn events() -> Vec<Event> {
        let order_id = order_id();
        let mut waits = protection(ProtectionState::Obligated {
            waits_for: Some(reason(ReasonCode::HaltedResumeRequired)),
        });
        waits.adjustments = vec![adjustment(410)];
        waits.desired = Some(DesiredTarget {
            price: px(412),
            mark: OrderMark::ShieldReprice,
        });
        vec![
            Event::AllocationChanged(holds(0, None, vec![])),
            Event::ProtectionChanged(waits),
            Event::OrderUnknown(OrderUnknown {
                order_id,
                cause: UnknownCause::Restarted,
                owner_acknowledged: false,
                host_ids: vec![],
                counted_qty: 10,
                reservation: usd(4_000),
            }),
            Event::OrderResolvedOffPlatform(OrderResolvedOffPlatform {
                order_id,
                broker_reference: "T-1".to_owned(),
                note: "by phone".to_owned(),
            }),
            works(),
            asked(Some(OrderMark::StaleSellRescue)),
            works(),
            not_sent(),
            rejected(),
            cancelled(),
            state(TradeState::Abandoned(Some(reason(
                ReasonCode::VenueRejected,
            )))),
            shield(),
            expiry(None, None),
            corrected(expiry(Some(px(590_020)), None)),
            settlement(Some(settled(590_010, SettlementSource::OfficialClose))),
        ]
    }

    #[test]
    fn an_order_keeps_its_last_mark_and_the_version_of_its_series() {
        let mut db = Db::with_decision();
        db.apply(Event::TradePlanned(planned())).unwrap();
        let purpose = OrderPurpose::Exit(OrderMark::HardStop);
        let order = OrderCreated {
            purpose,
            ..created()
        };
        db.apply(Event::OrderCreated(order)).unwrap();
        assert_eq!(one(&db, "mark", "orders"), "HARD_STOP");
        assert_eq!(one(&db, "series_version", "order_contract_refs"), "5");
        db.apply(asked(Some(OrderMark::OwnerFlatten))).unwrap();
        assert_eq!(one(&db, "mark", "orders"), "OWNER_FLATTEN");
        assert_eq!(one(&with_order(), "mark", "orders"), "NULL");
    }

    /// It is the time of the record, and an order that the venue never acknowledged has none.
    #[test]
    fn an_order_keeps_the_time_of_its_first_acknowledgement() {
        let mut db = with_order();
        assert_eq!(one(&db, "acked_ts", "orders"), "NULL");
        db.apply(works()).unwrap();
        let of_the_record = "journal WHERE seq = (SELECT max(seq) FROM journal)";
        let first = one(&db, "ts_ns", of_the_record);
        assert_eq!(one(&db, "acked_ts", "orders"), first);
        db.apply(asked(None)).unwrap();
        db.apply(works()).unwrap();
        assert_ne!(one(&db, "ts_ns", of_the_record), first);
        assert_eq!(one(&db, "acked_ts", "orders"), first);
    }

    #[test]
    fn an_order_says_why_it_was_not_sent_and_its_trade_why_it_was_abandoned() {
        let mut db = with_order();
        let why = reason(ReasonCode::VenueRejected);
        db.apply(not_sent()).unwrap();
        let columns = "not_sent_reason not_sent_evidence_json";
        assert_eq!(one(&db, columns, "orders"), "VENUE_REJECTED {}");
        db.apply(state(TradeState::Abandoned(Some(why)))).unwrap();
        let columns = "abandon_reason abandon_evidence_json";
        assert_eq!(one(&db, columns, "trades"), "VENUE_REJECTED {}");
        let mut db = with_order();
        db.apply(state(TradeState::Abandoned(None))).unwrap();
        assert_eq!(one(&db, columns, "trades"), "NULL NULL");
    }

    #[test]
    fn an_order_keeps_the_class_of_its_rejection_and_the_words_of_its_cancel_apart() {
        let mut db = with_order();
        db.apply(rejected()).unwrap();
        let columns = "reject_class cancel_code cancel_text";
        assert_eq!(one(&db, columns, "orders"), "PERMANENT NULL NULL");
        let mut db = with_order();
        db.apply(cancelled()).unwrap();
        assert_eq!(one(&db, columns, "orders"), "NULL 202 Order Canceled");
    }

    #[test]
    fn an_order_settled_at_the_broker_keeps_the_doubt_and_the_owners_words() {
        let mut db = with_order();
        for event in &events()[2..4] {
            db.apply(event.clone()).unwrap();
        }
        let columns = "unknown_cause owner_reference owner_note";
        assert_eq!(one(&db, columns, "orders"), "RESTARTED T-1 by phone");
    }

    #[test]
    fn a_share_keeps_what_is_wanted_what_stands_and_what_is_in_the_way_until_the_next_record() {
        let mut db = with_order();
        let columns = "target_px target_mark stop_exit flatten_stands limit_exit_px wait_reason \
                       failed_order_id next_try_ts";
        let mut changed = protection(ProtectionState::SlowRetry {
            after: order_id(),
            next_try: Some(TsNs(99)),
        });
        changed.desired = Some(DesiredTarget {
            price: px(412),
            mark: OrderMark::FillProtection,
        });
        changed.exits = StandingExits {
            stop: Some(StopExit::MaxHold),
            flatten: true,
            limit_exit: Some(px(450)),
        };
        db.apply(Event::ProtectionChanged(changed)).unwrap();
        let order = text_of_order(&order_id());
        assert_eq!(
            one(&db, columns, "allocations"),
            format!("4.12 FILL_PROTECTION MAX_HOLD 1 4.50 NULL {order} 99")
        );
        let after = order_id();
        // While no pause between slow tries is set, no time of the next one is known (ADR-0057).
        let next_try = None;
        for state in [
            ProtectionState::CannotPlace { after },
            ProtectionState::SlowRetry { after, next_try },
        ] {
            db.apply(Event::ProtectionChanged(protection(state)))
                .unwrap();
            assert_eq!(
                one(&db, columns, "allocations"),
                format!("NULL NULL NULL 0 NULL NULL {order} NULL")
            );
        }
        let waits_for = Some(reason(ReasonCode::HaltedResumeRequired));
        for state in [
            ProtectionState::Obligated {
                waits_for: waits_for.clone(),
            },
            ProtectionState::Gap { waits_for },
        ] {
            db.apply(Event::ProtectionChanged(protection(state)))
                .unwrap();
            assert_eq!(
                one(&db, columns, "allocations"),
                "NULL NULL NULL 0 NULL HALTED_RESUME_REQUIRED NULL NULL"
            );
        }
        db.apply(Event::ProtectionChanged(protection(ProtectionState::None)))
            .unwrap();
        let nothing = "NULL NULL NULL 0 NULL NULL NULL NULL";
        assert_eq!(one(&db, columns, "allocations"), nothing);
    }

    #[test]
    fn t_cfg_010_a_trade_without_a_decision_keeps_its_own_adjustments() {
        let mut changed = protection(ProtectionState::Covered);
        changed.adjustments = vec![adjustment(410), adjustment(411)];
        let count = |db: &Db| {
            let sql = "SELECT json_array_length(adjustments_json) FROM trades";
            let count = db.db.query_row(sql, [], |row| row.get::<_, Option<i64>>(0));
            count.unwrap()
        };
        let mut db = Db::new();
        db.apply(Event::TradePlanned(external(trade_id()))).unwrap();
        assert_eq!(count(&db), None);
        db.apply(Event::AllocationChanged(holds(0, None, vec![])))
            .unwrap();
        db.apply(Event::ProtectionChanged(changed.clone())).unwrap();
        db.apply(shield()).unwrap();
        assert_eq!(count(&db), Some(3));

        let mut db = with_order();
        db.apply(Event::ProtectionChanged(changed)).unwrap();
        db.apply(shield()).unwrap();
        assert_eq!(count(&db), None);
    }

    fn report_again(db: &mut Db, event: &Event) {
        let tx = db.db.transaction().unwrap();
        keep(&tx, TsNs(99), event).unwrap();
        tx.commit().unwrap();
    }

    #[test]
    fn an_end_at_expiry_keeps_its_outcome_and_the_price_that_the_ledger_books() {
        let columns = "expiry_outcome settlement_px settlement_source";
        let mut db = with_order();
        db.apply(expiry(None, None)).unwrap();
        let known = |db: &Db| one(db, columns, "executions");
        assert_eq!(known(&db), "CASH_SETTLED NULL NULL");
        db.apply(settlement(None)).unwrap();
        assert_eq!(known(&db), "CASH_SETTLED NULL NULL");
        let close = settled(590_010, SettlementSource::OfficialClose);
        db.apply(settlement(Some(close))).unwrap();
        assert_eq!(known(&db), "CASH_SETTLED 5900.10 OFFICIAL_CLOSE");

        // The value per share at which it is closed is no price of the underlying.
        let mut db = with_order();
        let closed = settled(1_234, SettlementSource::BrokerReport);
        db.apply(expiry(Some(px(591_234)), Some(closed))).unwrap();
        assert_eq!(known(&db), "CASH_SETTLED 5912.34 BROKER_REPORT");
        // A second report without a price takes nothing away.
        report_again(&mut db, &expiry(None, None));
        assert_eq!(known(&db), "CASH_SETTLED 5912.34 BROKER_REPORT");
        // The price that the ledger books takes the place of a reported one, and keeps it.
        db.apply(settlement(Some(close))).unwrap();
        assert_eq!(known(&db), "CASH_SETTLED 5900.10 OFFICIAL_CLOSE");
        let again = expiry(Some(px(591_234)), Some(closed));
        report_again(&mut db, &again);
        assert_eq!(known(&db), "CASH_SETTLED 5900.10 OFFICIAL_CLOSE");
    }

    /// The database that this schema left, made by its own migrations: the same rows, without what
    /// later ones hold. Before the seventh an exit that buys reserved as `EXIT_SELL` (ADR-0060).
    fn as_schema(version: usize, db: &Db) -> Connection {
        let mut old = Connection::open_in_memory().unwrap();
        let migrations = Migrations::from_slice(&MAIN);
        migrations.to_version(&mut old, version).unwrap();
        // The tables come in the order of their names, so a row can come before what it names.
        old.pragma_update(None, "foreign_keys", 0).unwrap();
        for table in tables(&old) {
            let empty = old.prepare(&format!("SELECT * FROM {table}")).unwrap();
            let columns: Vec<_> = empty.column_names().collect();
            let places = vec!["?"; columns.len()].join(", ");
            let (count, columns) = (columns.len(), columns.join(", "));
            let sql = format!("SELECT {columns} FROM {table}");
            let mut query = db.db.prepare(&sql).unwrap();
            let mut rows = query.query([]).unwrap();
            while let Some(row) = rows.next().unwrap() {
                let values = (0..count).map(|it| match row.get::<_, Value>(it).unwrap() {
                    Value::Text(kind) if kind == "EXIT_BUY" && version < 7 => {
                        Value::Text("EXIT_SELL".to_owned())
                    }
                    value => value,
                });
                let sql = format!("INSERT INTO {table} ({columns}) VALUES ({places})");
                old.execute(&sql, params_from_iter(values)).unwrap();
            }
        }
        old.pragma_update(None, "foreign_keys", 1).unwrap();
        old
    }

    fn tables(db: &Connection) -> Vec<String> {
        let sql = "SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY 1";
        let mut query = db.prepare(sql).unwrap();
        let tables = query.query_map([], |row| row.get(0)).unwrap();
        tables.map(Result::unwrap).collect()
    }

    fn all(db: &Connection) -> Vec<Vec<String>> {
        let tables = tables(db).into_iter();
        tables.map(|table| rows(db, &table)).collect()
    }

    #[test]
    fn t_a_007_the_migration_gives_an_old_database_what_a_rebuild_gives() {
        let written = events();
        let mut written: Vec<_> = written.iter().map(Event::event_type).collect();
        written.push(EventType::OrderCreated);
        for kind in KINDS {
            assert!(written.contains(&kind), "{kind:?}");
        }
        for with_a_decision in [true, false] {
            let mut db = if with_a_decision {
                with_order()
            } else {
                let mut db = Db::new();
                db.apply(Event::TradePlanned(external(trade_id()))).unwrap();
                let order = OrderCreated {
                    purpose: OrderPurpose::Exit(OrderMark::MaxHold),
                    ..created()
                };
                db.apply(Event::OrderCreated(order)).unwrap();
                db
            };
            for event in events() {
                db.apply(event).unwrap();
            }
            let expected = all(&db.db);
            // The fifth one builds the orders again, and their new columns come after it. The
            // seventh builds the reservations again.
            for version in [4, 5, 6] {
                let mut old = as_schema(version, &db);
                // The seventh changes only the reservation of the exit above, which buys: it has the
                // terms of an entry.
                if version < 6 || !with_a_decision {
                    assert!(all(&old) != expected, "{version}, {with_a_decision}");
                }
                Migrations::from_slice(&MAIN).to_latest(&mut old).unwrap();
                assert_eq!(all(&old), expected, "{version}, {with_a_decision}");
                assert_eq!(rows(&old, "pragma_foreign_key_check"), [""; 0]);
            }
        }
    }

    /// No earlier schema than 4 has trades. Whichever one was left, the tables come out alike.
    #[test]
    fn t_a_007_a_database_of_every_earlier_schema_comes_to_this_one() {
        let schema = |db: &Connection| {
            let sql = "SELECT name, sql FROM sqlite_schema ORDER BY 1";
            let mut query = db.prepare(sql).unwrap();
            let rows = query.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
            });
            rows.unwrap().map(Result::unwrap).collect::<Vec<_>>()
        };
        let expected = Db::new();
        for version in 1..MAIN.len() {
            let migrations = Migrations::from_slice(&MAIN);
            let mut db = Connection::open_in_memory().unwrap();
            migrations.to_version(&mut db, version).unwrap();
            let sql = "INSERT INTO config_versions VALUES (1, 'h', '{}', 'OWNER_EDIT', 5)";
            assert_eq!(db.execute(sql, []).unwrap(), 1);
            migrations.to_latest(&mut db).unwrap();
            assert_eq!(schema(&db), schema(&expected.db), "{version}");
            assert_eq!(rows(&db, "config_versions").len(), 1, "{version}");
        }
    }

    /// A payload that this build cannot read stops the migration, and nothing has changed.
    #[test]
    fn t_rel_012_a_journal_that_cannot_be_read_leaves_the_old_schema() {
        for version in [4, 5] {
            let mut db = as_schema(version, &with_order());
            let before = all(&db);
            let sql = "DROP TRIGGER journal_no_update; \
                       UPDATE journal SET payload = x'00FF' WHERE seq = 3";
            db.execute_batch(sql).unwrap();
            let after_the_damage = all(&db);
            assert!(after_the_damage != before);
            assert!(Migrations::from_slice(&MAIN).to_latest(&mut db).is_err());
            assert_eq!(all(&db), after_the_damage);
            let stands = db.pragma_query_value(None, "user_version", |row| row.get(0));
            assert_eq!(stands, Ok(version));
        }
    }

    /// Nobody knows for what an imported order is there, so no reason stands in its row (ADR-0057).
    #[test]
    fn an_order_of_unknown_purpose_has_no_mark() {
        let mut db = with_order();
        let imported = OrderCreated {
            order_id: OrderId::from_bytes(id(0x24)).unwrap(),
            purpose: OrderPurpose::Unknown,
            identity: NativeOrderIdentity {
                connection: "702".parse().unwrap(),
                native_order_id: None,
                client_ref: None,
            },
            ..created()
        };
        db.apply(Event::OrderCreated(imported)).unwrap();
        let of_it = "orders WHERE role = 'UNKNOWN'";
        assert_eq!(one(&db, "role mark", of_it), "UNKNOWN NULL");
    }

    /// Its own record failed with its commit, and only the refusal came through (10 §2). There is no
    /// row that the reason could stand in, now and in a migration.
    #[test]
    fn a_refusal_without_its_order_leaves_no_fact_and_stops_no_migration() {
        let mut db = Db::with_decision();
        db.apply(Event::TradePlanned(planned())).unwrap();
        let refusal = OrderNotSent {
            order_id: order_id(),
            reason: reason(ReasonCode::HaltedResumeRequired),
        };
        db.apply(Event::OrderNotSent(refusal)).unwrap();
        assert_eq!(rows(&db.db, "orders"), [""; 0]);
        let mut old = as_schema(5, &db);
        Migrations::from_slice(&MAIN).to_latest(&mut old).unwrap();
        assert_eq!(all(&old), all(&db.db));
    }
}
