//! The projection of the journal into the other tables of `intellect.db` (10 §3).
//!
//! One function for each event. The journal writer calls it in the transaction of the record, and a
//! rebuild calls the same one after it has copied the row.

pub(crate) mod alerts;
mod config;
mod decisions;
mod definitions;
pub(crate) mod facts;
mod ledger;
mod mode;
mod orders;
mod owner;
#[cfg(test)]
pub(crate) mod testing;
mod trades;

use crate::journal::encoded;
use intellect_core::event::{
    Event, ExecutionCorrected, Record, TradeWindowCaptured, UpdateStateChanged,
};
use intellect_core::id::canonical_text;
use intellect_core::num::Money;
use intellect_core::time::TsNs;
use intellect_core::trading_types::OrderState;
use rusqlite::{Error, Params, Transaction, ffi, params};
use serde::Serialize;

/// Applies one record, whose row is in the journal already, to the projection tables. It reads the
/// record, the journal up to it and the rows of the tables and nothing else, so a replay of the
/// journal gives the same tables. On an error the caller rolls the transaction back.
pub(crate) fn project(tx: &Transaction, record: &Record) -> rusqlite::Result<()> {
    change_rows(tx, record)?;
    facts::keep(tx, record.ts_ns, &record.event)
}

fn change_rows(tx: &Transaction, record: &Record) -> rusqlite::Result<()> {
    let ts_ns = record.ts_ns;
    match &record.event {
        Event::ConfigVersionApplied(applied) => config::apply_version(tx, ts_ns, applied),
        Event::UpdateStateChanged(UpdateStateChanged::Installed { build }) => {
            let sql = "INSERT INTO update_state VALUES (1, ?1) \
                       ON CONFLICT (id) DO UPDATE SET installed_build = excluded.installed_build";
            tx.execute(sql, [build]).map(drop)
        }
        Event::OwnerProfileChanged(change) => owner::change(tx, ts_ns, change),
        Event::ModeChanged(change) => mode::change(tx, ts_ns, change),
        Event::AlertIntentCreated(alert) => alerts::raise(tx, alert),
        Event::AlertClosed(closed) => alerts::close(tx, ts_ns, closed),
        Event::AlertAcknowledged(seen) => alerts::acknowledge(tx, ts_ns, seen),
        Event::DecisionRecorded(decision) => decisions::record(tx, ts_ns, decision),
        Event::TradeWindowCaptured(window) => keep_window(tx, ts_ns, window),
        Event::DefinitionCreated(created) => definitions::create(tx, record, created),
        Event::DefinitionDraftSaved(draft) => definitions::save_draft(tx, record, &draft.0),
        Event::DefinitionDraftDiscarded(draft) => definitions::discard_draft(tx, draft),
        Event::DefinitionRenamed(renamed) => definitions::rename(tx, renamed),
        Event::DefinitionApplied(applied) => definitions::apply(tx, record, applied),
        Event::DefinitionPaused(paused) => definitions::pause(tx, record, &paused.id),
        Event::DefinitionResumed(resumed) => definitions::resume(tx, record, &resumed.id),
        Event::DefinitionArchived(archived) => definitions::archive(tx, record, &archived.id),
        Event::DefinitionRestored(restored) => definitions::restore(tx, record, &restored.id),
        Event::PlanActivated(plan) => definitions::activate_plan(tx, record, plan),
        Event::ConfigFieldsActivated(activated) => config::activate(tx, activated),
        Event::TradePlanned(planned) => trades::plan(tx, record, planned),
        Event::TradeStateChanged(changed) => trades::change_state(tx, record, changed),
        Event::AllocationChanged(changed) => trades::change_allocation(tx, record, changed),
        Event::ProtectionChanged(changed) => trades::protect(tx, changed),
        Event::ShieldStateChanged(changed) => trades::change_shield(tx, record, changed),
        Event::ExecutionConfirmed(now) => ledger::confirm(tx, record, now, None),
        Event::ExecutionCorrected(ExecutionCorrected { now, corrects }) => {
            ledger::confirm(tx, record, now, Some(*corrects))
        }
        Event::LedgerEntryPosted(posted) => ledger::post(tx, record, posted),
        Event::BrokerPositionObserved(observed) => ledger::observe(tx, record, observed),
        Event::ReconcileMismatch(differs) => ledger::mark(tx, &differs.exposure, true),
        Event::ReconcileResolved(agrees) => ledger::mark(tx, &agrees.exposure, false),
        Event::ReceiptIssued(issued) => ledger::issue(tx, record, issued),
        Event::OrderCreated(created) => orders::create(tx, record, created),
        Event::OrderAcked(acked) => orders::acknowledge(tx, record, acked),
        Event::OrderReplaceRequested(change) => orders::ask_to_replace(tx, record, change),
        Event::OrderReplaced(replaced) => orders::replace(tx, record, replaced),
        Event::OrderCancelRequested(cancel) => orders::ask_to_cancel(tx, record, cancel),
        Event::OrderRejected(rejected) => orders::reject(tx, record, rejected),
        Event::OrderUnknown(unknown) => orders::doubt(tx, record, unknown),
        Event::LateFillWatchReleased(released) => orders::end_watch(tx, record, released),
        Event::OrderCancelled(it) => orders::report(
            tx,
            record,
            &it.order_id,
            OrderState::Cancelled,
            &it.host_ids,
        ),
        Event::OrderExpired(it) => {
            orders::report(tx, record, &it.order_id, OrderState::Expired, &it.host_ids)
        }
        Event::OrderSubmitted(it) => {
            orders::stand(tx, record, &it.order_id, OrderState::Submitting)
        }
        Event::OrderNotSent(it) => orders::refuse(tx, record, &it.order_id),
        Event::OrderNotAccepted(it) => {
            orders::stand(tx, record, &it.order_id, OrderState::NotAccepted)
        }
        Event::OrderOwnerAcknowledged(it) => {
            let state = OrderState::UnknownOwnerAcknowledged;
            orders::stand(tx, record, &it.order_id, state)
        }
        Event::OrderResolvedOffPlatform(resolved) => orders::resolve(tx, record, resolved),
        Event::RiskReservationReleased(it) => orders::release(tx, &it.order_id),
        // These leave no row: the fees of an execution are booked by an entry of the ledger, what a
        // comparison of orders changes is in the records of the orders, a command that was refused
        // changed no definition, and the state of a venue and of a feed is never read back. They are
        // named one by one and never by a wildcard, so that no new event is forgotten here.
        Event::CommissionReported(_)
        | Event::VenueOrdersCompared(_)
        | Event::DefinitionRefused(_)
        | Event::VenueStateChanged(_)
        | Event::FeedQualityChanged(_) => Ok(()),
    }
}

/// The table `trade_windows` (10 §3c). The bars stand there as in the journal.
fn keep_window(
    tx: &Transaction,
    ts_ns: TsNs,
    window: &TradeWindowCaptured,
) -> rusqlite::Result<()> {
    let trade_id = canonical_text(window.trade_id.as_bytes());
    let instrument_bars = encoded(&window.instrument_bars)?;
    let option_bars = encoded(&window.option_bars)?;
    tx.execute(
        "INSERT INTO trade_windows VALUES (?1, ?2, ?3, ?4)",
        params![trade_id, ts_ns.0, instrument_bars, option_bars],
    )?;
    Ok(())
}

/// The `seq` of this record. Its row is in the journal before it is projected.
fn seq_of(tx: &Transaction, record: &Record) -> rusqlite::Result<i64> {
    let sql = "SELECT seq FROM journal WHERE event_id = ?1";
    tx.query_row(sql, [record.event_id.as_bytes()], |row| row.get(0))
}

/// The text of a JSON column. The same value always gives the same bytes: the fields come in the
/// order of their type and a map in the order of its keys, and no number is a float (REQ-A-016).
fn json(value: &impl Serialize) -> rusqlite::Result<String> {
    serde_json::to_string(value).map_err(|error| Error::ToSqlConversionFailure(Box::new(error)))
}

pub(crate) fn hex(hash: &[u8; 32]) -> String {
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The column of an amount. One that does not fit 64 bits is refused and never cut (10 §3).
fn micros(money: Money) -> rusqlite::Result<i64> {
    i64::try_from(money.micros())
        .map_err(|_| contradiction("an amount does not fit 64 bits".to_owned()))
}

/// Writes the one row that the record is about. When it is `missing`, an earlier record is.
fn change_row(
    tx: &Transaction,
    missing: &str,
    sql: &str,
    values: impl Params,
) -> rusqlite::Result<()> {
    if tx.execute(sql, values)? == 0 {
        return Err(contradiction(missing.to_owned()));
    }
    Ok(())
}

/// The record contradicts the tables, so the engine built it wrongly. It fails the commit like a
/// constraint of a table (10 §3).
fn contradiction(message: String) -> Error {
    Error::SqliteFailure(ffi::Error::new(ffi::SQLITE_CONSTRAINT), Some(message))
}

#[cfg(test)]
mod tests {
    use super::testing::Db;
    use super::testing::trading::external;
    use intellect_core::enums::BarOrigin;
    use intellect_core::event::{Event, StudyBars, TradeWindowCaptured};
    use intellect_core::id::TradeId;
    use intellect_core::market_types::Bar;
    use intellect_core::num::{Px, Qty};
    use intellect_core::time::TsNs;

    fn bar(minute: i64, close: i64) -> Bar {
        Bar {
            ts: TsNs(minute * 60_000_000_000),
            open: Px::from_micros(4_000_000),
            high: Px::from_micros(4_200_000),
            low: Px::from_micros(3_950_000),
            close: Px::from_micros(close),
            volume: (minute > 0).then_some(Qty::new(70)),
            origin: BarOrigin::Live,
            partial: false,
        }
    }

    #[test]
    fn t_study_002_the_bars_of_a_trade_come_back_from_their_row_and_a_second_row_is_refused() {
        let mut db = Db::new();
        let id = 0x019b_76da_a87b_7f5a_875c_a9ea_93f1_ed01_u128.to_be_bytes();
        let trade_id = TradeId::from_bytes(id).unwrap();
        db.apply(Event::TradePlanned(external(trade_id))).unwrap();
        let [instrument, option] = [vec![bar(0, 4_100_000)], vec![bar(2, 4_050_000), bar(4, 1)]];
        let window = Event::TradeWindowCaptured(TradeWindowCaptured {
            trade_id,
            instrument_bars: StudyBars::of(&instrument),
            option_bars: StudyBars::of(&option),
        });
        db.apply(window.clone()).unwrap();
        let read = |bytes: Vec<u8>| postcard::from_bytes::<StudyBars>(&bytes).unwrap().bars();
        let sql = "SELECT trade_id, taken_ns, instrument_bars, option_bars FROM trade_windows";
        let row = db.db.query_row(sql, [], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                read(row.get(2)?),
                read(row.get(3)?),
            ))
        });
        let id = "019b76da-a87b-7f5a-875c-a9ea93f1ed01".to_owned();
        assert_eq!(row.unwrap(), (id, 20, instrument, option));
        let refused = db.apply(window).unwrap_err();
        assert_eq!(refused, "UNIQUE constraint failed: trade_windows.trade_id");
    }
}
