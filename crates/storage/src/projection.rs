//! The projection of the journal into the other tables of `intellect.db` (10 §3).

mod config;

use intellect_core::event::{Event, Record, UpdateStateChanged};
use rusqlite::Transaction;

/// Applies one record to the projection tables. It reads the record and the rows of the tables and
/// nothing else, so a replay of the journal gives the same tables. On an error the caller rolls the
/// transaction back.
pub(crate) fn project(tx: &Transaction, record: &Record) -> rusqlite::Result<()> {
    match &record.event {
        Event::ConfigVersionApplied(applied) => config::apply_version(tx, record.ts_ns, applied),
        Event::ConfigFieldsActivated(activated) => config::activate(tx, activated),
        Event::UpdateStateChanged(UpdateStateChanged::Installed { build }) => {
            let sql = "INSERT INTO update_state VALUES (1, ?1) \
                       ON CONFLICT (id) DO UPDATE SET installed_build = excluded.installed_build";
            tx.execute(sql, [build]).map(drop)
        }
        // These have no table yet. Whoever builds one gives its event an arm of its own. They are
        // named one by one and never by a wildcard, so that no new event is forgotten here.
        Event::OwnerProfileChanged(_)
        | Event::TradePlanned(_)
        | Event::OrderCreated(_)
        | Event::OrderSubmitted(_)
        | Event::OrderAcked(_)
        | Event::OrderRejected(_)
        | Event::OrderUnknown(_)
        | Event::OrderNotSent(_)
        | Event::OrderNotAccepted(_)
        | Event::OrderOwnerAcknowledged(_)
        | Event::OrderResolvedOffPlatform(_)
        | Event::LateFillWatchReleased(_)
        | Event::VenueOrdersCompared(_)
        | Event::OrderCancelRequested(_)
        | Event::OrderCancelled(_)
        | Event::OrderReplaceRequested(_)
        | Event::OrderReplaced(_)
        | Event::OrderExpired(_)
        | Event::ExecutionConfirmed(_)
        | Event::CommissionReported(_)
        | Event::ExecutionCorrected(_)
        | Event::LedgerEntryPosted(_)
        | Event::ProtectionChanged(_)
        | Event::ShieldStateChanged(_)
        | Event::TradeStateChanged(_)
        | Event::AllocationChanged(_)
        | Event::BrokerPositionObserved(_)
        | Event::RiskReservationReleased(_)
        | Event::ReceiptIssued(_)
        | Event::DecisionRecorded(_)
        | Event::ReconcileMismatch(_)
        | Event::ReconcileResolved(_)
        | Event::ModeChanged(_)
        | Event::VenueStateChanged(_)
        | Event::FeedQualityChanged(_)
        | Event::AlertIntentCreated(_)
        | Event::AlertClosed(_)
        | Event::AlertAcknowledged(_) => Ok(()),
    }
}
