//! The orders, how the venue knows each of them, and what each still holds of the quantity and of
//! the risk: `orders`, `order_contract_refs`, `native_order_ids`, `native_host_ids` and
//! `exposure_reservations` (10 §3, 30 §5).
//!
//! Every record names its order. One that is not in the table is a fault, so the commit fails.

use super::trades::{manage, open_allocation, text_of};
use super::{change_row, contradiction, json, micros};
use crate::journal::{RecordError, decoded};
use intellect_core::contract::{AllocationId, ExposureKey, Holding};
use intellect_core::enums::{OrderRole, OrderType, Side};
use intellect_core::event::{
    Event, EventType, LateFillWatchReleased, OrderAcked, OrderCancelRequested, OrderCreated,
    OrderFill, OrderRejected, OrderReplaceRequested, OrderReplaced, OrderResolvedOffPlatform,
    OrderUnknown, Record, WatchEvidence,
};
use intellect_core::id::{OrderId, canonical_text};
use intellect_core::num::Money;
use intellect_core::signal_types::OrderPrice;
use intellect_core::trading_types::{
    AckOutcome, CancelCause, Management, NativeId, OrderContract, OrderPurpose, OrderState,
    OrderTerms,
};
use rusqlite::types::Type;
use rusqlite::{Error, OptionalExtension, Transaction, params};
use std::mem;

/// The key of an order in every table, and of its reservation, because an order has one.
pub(super) fn text_of_order(order_id: &OrderId) -> String {
    canonical_text(order_id.as_bytes())
}

pub(super) fn create(
    tx: &Transaction,
    record: &Record,
    created: &OrderCreated,
) -> rusqlite::Result<()> {
    let OrderCreated {
        order_id,
        trade_id,
        account,
        contract,
        purpose,
        terms,
        identity,
        wealth_plan,
        reservation,
        without_list: _,
    } = created;
    let OrderContract {
        contract_id,
        // It is one of the `facts`, like all that is not named here of the other records.
        series_version: _,
        reference,
    } = contract;
    let allocation = AllocationId {
        exposure: ExposureKey {
            account: account.clone(),
            holding: Holding::Contract(contract_id.clone()),
        },
        trade_id: *trade_id,
    };
    open_allocation(tx, &allocation)?;
    let (role, kind) = words_of(*purpose, terms.side);
    let (order_type, limit_px) = price_of(terms);
    let (order, allocation_id) = (text_of_order(order_id), allocation.full_text());
    let values = params![
        order,
        text_of(trade_id),
        allocation.exposure.full_text(),
        allocation_id,
        role.to_string(),
        terms.side.to_string(),
        order_type,
        terms.qty.get(),
        limit_px,
        OrderState::Created.to_string(),
        record.ts_ns.0,
        wealth_plan.map(|plan| plan.to_string()),
    ];
    let sql = "INSERT INTO orders (order_id, trade_id, exposure_key, allocation_id, role, side, \
               type, qty, limit_px, state, created_ts, updated_ts, wealth_plan) \
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11, ?12)";
    tx.execute(sql, values)?;
    let values = params![
        order,
        contract_id.to_string(),
        reference.native_id(),
        reference.mapping_version().get(),
    ];
    let sql = "INSERT INTO order_contract_refs VALUES (?1, ?2, ?3, ?4, NULL)";
    tx.execute(sql, values)?;
    let values = params![
        order,
        account.venue().to_string(),
        account.environment().to_string(),
        account.number(),
        identity.connection.to_string(),
        identity.native_order_id.as_ref().map(ToString::to_string),
        identity.client_ref.as_ref().map(ToString::to_string),
    ];
    let sql = "INSERT INTO native_order_ids VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)";
    tx.execute(sql, values)?;
    let values = params![
        order,
        allocation_id,
        kind,
        terms.qty.get(),
        micros(*reservation)?,
    ];
    let sql = "INSERT INTO exposure_reservations VALUES (?1, ?2, ?1, ?3, ?4, ?5, 'HELD')";
    tx.execute(sql, values).map(drop)
}

/// The role of an order, and the kind of its reservation: an exit by its side (10 §3, ADR-0060).
const fn words_of(purpose: OrderPurpose, side: Side) -> (OrderRole, &'static str) {
    match (purpose, side) {
        (OrderPurpose::Entry, _) => (OrderRole::Entry, "ENTRY_BUY"),
        (OrderPurpose::Protect(_), _) => (OrderRole::Protect, "PROTECT_SELL"),
        (OrderPurpose::Exit(_), Side::Sell) => (OrderRole::Exit, "EXIT_SELL"),
        (OrderPurpose::Exit(_), Side::Buy) => (OrderRole::Exit, "EXIT_BUY"),
        (OrderPurpose::Unknown, _) => (OrderRole::Unknown, "UNKNOWN"),
    }
}
/// The columns `type` and `limit_px`.
fn price_of(terms: &OrderTerms) -> (String, Option<String>) {
    let (order_type, limit) = match terms.price {
        OrderPrice::Limit(px) => (OrderType::Lmt, Some(px.to_string())),
        OrderPrice::Market => (OrderType::Mkt, None),
    };
    (order_type.to_string(), limit)
}

fn no_order(order_id: &OrderId) -> String {
    format!("there is no order {}", text_of_order(order_id))
}

/// The order stands there from this record on.
pub(super) fn stand(
    tx: &Transaction,
    record: &Record,
    order_id: &OrderId,
    state: OrderState,
) -> rusqlite::Result<()> {
    let values = params![text_of_order(order_id), state.to_string(), record.ts_ns.0];
    let sql = "UPDATE orders SET state = ?2, updated_ts = ?3 WHERE order_id = ?1";
    change_row(tx, &no_order(order_id), sql, values)
}

/// No command of the order was released. When its own record failed with its commit, there is no
/// order here, and the refusal changes no row (10 §2, "Emergency log").
pub(super) fn refuse(
    tx: &Transaction,
    record: &Record,
    order_id: &OrderId,
) -> rusqlite::Result<()> {
    if is_there(tx, order_id)? {
        stand(tx, record, order_id, OrderState::NotSent)
    } else {
        Ok(())
    }
}

fn is_there(tx: &Transaction, order_id: &OrderId) -> rusqlite::Result<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM orders WHERE order_id = ?1)";
    tx.query_row(sql, [text_of_order(order_id)], |row| row.get(0))
}

/// The order ended, or it is in doubt, and the record brings new ids of the venue.
pub(super) fn report(
    tx: &Transaction,
    record: &Record,
    order_id: &OrderId,
    state: OrderState,
    host_ids: &[NativeId],
) -> rusqlite::Result<()> {
    stand(tx, record, order_id, state)?;
    learn(tx, record, order_id, host_ids)
}

/// Adds the ids that this order does not have yet, oldest first. The same id can stand at another
/// order too: then it matches neither (10 §3).
pub(super) fn learn(
    tx: &Transaction,
    record: &Record,
    order_id: &OrderId,
    host_ids: &[NativeId],
) -> rusqlite::Result<()> {
    let order = text_of_order(order_id);
    let sql = "INSERT INTO native_host_ids \
               SELECT order_id, \
               (SELECT coalesce(max(seq), 0) + 1 FROM native_host_ids WHERE order_id = ?1), \
               venue, environment, account, ?2, ?3 \
               FROM native_order_ids WHERE order_id = ?1 AND NOT EXISTS \
               (SELECT 1 FROM native_host_ids WHERE order_id = ?1 AND native_host_id = ?2)";
    for id in host_ids {
        tx.execute(sql, params![order, id.to_string(), record.ts_ns.0])?;
    }
    Ok(())
}

fn set_terms(tx: &Transaction, order_id: &OrderId, terms: &OrderTerms) -> rusqlite::Result<()> {
    let (order_type, limit_px) = price_of(terms);
    let values = params![
        text_of_order(order_id),
        terms.side.to_string(),
        order_type,
        terms.qty.get(),
        limit_px,
    ];
    let sql = "UPDATE orders SET side = ?2, type = ?3, qty = ?4, limit_px = ?5 WHERE order_id = ?1";
    change_row(tx, &no_order(order_id), sql, values)
}

/// The records of the trade that the order was created for, the oldest first. Every record in
/// `Named` names that trade.
const OF_ITS_TRADE: &str = "SELECT type, schema_version, payload FROM journal \
     WHERE correlation_id = (SELECT unhex(replace(trade_id, '-', '')) FROM orders \
     WHERE order_id = ?1) ORDER BY seq";

/// The quantities that the records of an order have named (10 §3, "What
/// `exposure_reservations.qty` counts"). The tables do not have them: `orders` has the terms in
/// force, and the reservation loses at an end what counts again when that end was wrong.
///
/// A change that was withdrawn before it left has no record, so it counts here until a record
/// settles it. The table then shows more than the account, never less.
#[derive(Default)]
struct Named {
    in_force: u32,
    /// The largest one since the last record that settled it.
    total: u32,
    /// What `total` was before a smaller total ended the order. It counts again when the order
    /// comes back (T-FSM-312).
    before: u32,
    /// Of a change that is not settled, 0 without one (08 §Order, "An unsettled change").
    change: u32,
    /// The change is to more than was in force when it was asked for, or than a smaller total.
    is_increase: bool,
    /// The one of the last doubt. After an end it is what that end rested on (T-FSM-362).
    in_doubt: u32,
}

impl Named {
    /// The record that is being projected is among those that are read.
    fn read(tx: &Transaction, order_id: &OrderId) -> rusqlite::Result<Self> {
        let kinds = [
            EventType::OrderCreated,
            EventType::OrderAcked,
            EventType::OrderReplaceRequested,
            EventType::OrderReplaced,
            EventType::OrderUnknown,
        ];
        let mut named = Self::default();
        let mut query = tx.prepare(OF_ITS_TRADE)?;
        let mut rows = query.query([text_of_order(order_id)])?;
        while let Some(row) = rows.next()? {
            let not_read = |error| Error::FromSqlConversionFailure(2, Type::Blob, Box::new(error));
            let kind = EventType::from_row(row.get(0)?, row.get(1)?)
                .map_err(|error| not_read(RecordError::from(error)))?;
            if kinds.contains(&kind) {
                let event = decoded(kind, &row.get::<_, Vec<u8>>(2)?).map_err(not_read)?;
                named.take(order_id, &event);
            }
        }
        Ok(named)
    }

    fn take(&mut self, order_id: &OrderId, event: &Event) {
        match event {
            Event::OrderCreated(it) if it.order_id == *order_id => {
                self.in_force = it.terms.qty.get();
                self.total = self.in_force;
            }
            Event::OrderReplaceRequested(it) if it.order_id == *order_id => {
                self.change = it.terms.qty.get();
                self.is_increase = self.change > self.in_force;
            }
            Event::OrderReplaced(it) if it.order_id == *order_id => {
                self.in_force = it.terms.qty.get();
                self.total = self.in_force.max(mem::take(&mut self.before));
                self.change = 0;
            }
            Event::OrderAcked(it) if it.order_id == *order_id => {
                self.in_force = it.terms.qty.get();
                self.total = self.in_force.max(self.all_in_force());
                self.before = 0;
                match it.outcome {
                    AckOutcome::Works(_) | AckOutcome::ChangeRefused { .. } => self.change = 0,
                    AckOutcome::ChangeUnsettled { .. } | AckOutcome::IncreaseNeverTookEffect => {}
                    AckOutcome::SmallerTotalFilled => {
                        self.before = mem::replace(&mut self.total, self.in_force);
                        self.is_increase = self.change > self.in_force;
                    }
                }
            }
            Event::OrderUnknown(it) if it.order_id == *order_id => {
                self.in_doubt = it.counted_qty;
                self.total = self.total.max(it.counted_qty);
            }
            _ => {}
        }
    }

    fn all_in_force(&self) -> u32 {
        self.total.max(self.before)
    }

    /// One to fewer contracts leaves the count to the terms that it would change.
    const fn increase(&self) -> u32 {
        if self.is_increase { self.change } else { 0 }
    }

    /// What counts of an order that works, also of one that came back after its end.
    fn all(&self) -> u32 {
        self.all_in_force().max(self.increase())
    }
}

/// The order holds what can still fill of `counted` contracts.
fn hold(
    tx: &Transaction,
    order_id: &OrderId,
    counted: u32,
    reservation: Money,
) -> rusqlite::Result<()> {
    let values = params![text_of_order(order_id), counted, micros(reservation)?];
    let sql = "UPDATE exposure_reservations SET state = 'HELD', risk_amount = ?3, \
               qty = (SELECT max(0, ?2 - filled_qty) FROM orders WHERE order_id = ?1) \
               WHERE order_id = ?1";
    change_row(tx, &no_order(order_id), sql, values)
}

pub(super) fn acknowledge(
    tx: &Transaction,
    record: &Record,
    acked: &OrderAcked,
) -> rusqlite::Result<()> {
    let OrderAcked {
        order_id,
        outcome,
        terms,
        host_ids,
        reservation,
    } = acked;
    set_terms(tx, order_id, terms)?;
    let counted = match outcome {
        // It has ended with that.
        AckOutcome::SmallerTotalFilled => terms.qty.get(),
        _ => Named::read(tx, order_id)?.all(),
    };
    hold(tx, order_id, counted, *reservation)?;
    report(tx, record, order_id, outcome.state(), host_ids)
}

pub(super) fn ask_to_replace(
    tx: &Transaction,
    record: &Record,
    requested: &OrderReplaceRequested,
) -> rusqlite::Result<()> {
    let OrderReplaceRequested {
        order_id,
        // The terms in force stay in `orders` until the venue has the new ones.
        terms: _,
        mark: _,
        reservation,
        adds_exposure: _,
    } = requested;
    let counted = Named::read(tx, order_id)?.all();
    hold(tx, order_id, counted, *reservation)?;
    stand(tx, record, order_id, OrderState::ReplacePending)
}

pub(super) fn replace(
    tx: &Transaction,
    record: &Record,
    replaced: &OrderReplaced,
) -> rusqlite::Result<()> {
    let OrderReplaced {
        order_id,
        state,
        terms,
        host_ids,
        reservation,
    } = replaced;
    set_terms(tx, order_id, terms)?;
    let counted = Named::read(tx, order_id)?.all();
    hold(tx, order_id, counted, *reservation)?;
    report(tx, record, order_id, OrderState::from(*state), host_ids)
}

pub(super) fn reject(
    tx: &Transaction,
    record: &Record,
    rejected: &OrderRejected,
) -> rusqlite::Result<()> {
    let OrderRejected {
        order_id,
        class,
        reason,
        venue_text,
        host_ids,
    } = rejected;
    let values = params![
        text_of_order(order_id),
        reason.code.to_string(),
        json(&reason.evidence)?,
        venue_text.as_ref().map(|text| &text.0),
    ];
    let sql = "UPDATE orders SET reject_reason = ?2, reject_evidence_json = ?3, \
               reject_venue_text = ?4 WHERE order_id = ?1";
    change_row(tx, &no_order(order_id), sql, values)?;
    report(tx, record, order_id, OrderState::Rejected(*class), host_ids)
}

/// What it held counts on. After an end nothing was held, and until the venue has answered what that
/// end rested on counts, and an increase that had no answer (T-FSM-362).
pub(super) fn doubt(
    tx: &Transaction,
    record: &Record,
    unknown: &OrderUnknown,
) -> rusqlite::Result<()> {
    let OrderUnknown {
        order_id,
        cause,
        owner_acknowledged,
        host_ids,
        counted_qty,
        reservation,
    } = unknown;
    let counted = Named::read(tx, order_id)?.increase().max(*counted_qty);
    let values = params![text_of_order(order_id), counted, micros(*reservation)?];
    let sql = "UPDATE exposure_reservations SET state = 'HELD', risk_amount = ?3, \
               qty = max(0, iif(state = 'RELEASED', 0, qty), \
               ?2 - (SELECT filled_qty FROM orders WHERE order_id = ?1)) WHERE order_id = ?1";
    change_row(tx, &no_order(order_id), sql, values)?;
    let state = if *owner_acknowledged {
        OrderState::UnknownOwnerAcknowledged
    } else {
        OrderState::Unknown(*cause)
    };
    // What the owner has settled with the broker stays so (T-FSM-160).
    let sql = "UPDATE orders SET updated_ts = ?3, \
               state = iif(state = 'OFF_PLATFORM_RESOLVED', state, ?2) WHERE order_id = ?1";
    let values = params![text_of_order(order_id), state.to_string(), record.ts_ns.0];
    change_row(tx, &no_order(order_id), sql, values)?;
    learn(tx, record, order_id, host_ids)
}

/// Under the watch that begins everything counts, also when only what an end rested on did before
/// (T-FSM-255). A smaller total that ended the order still stands. The amount is in the
/// `OrderUnknown` that goes before this record.
pub(super) fn resolve(
    tx: &Transaction,
    record: &Record,
    resolved: &OrderResolvedOffPlatform,
) -> rusqlite::Result<()> {
    let order_id = &resolved.order_id;
    // An increase that is open is in what it holds already.
    let total = Named::read(tx, order_id)?.total;
    let values = params![text_of_order(order_id), total];
    let sql = "UPDATE exposure_reservations SET \
               qty = max(qty, ?2 - (SELECT filled_qty FROM orders WHERE order_id = ?1)) \
               WHERE order_id = ?1";
    change_row(tx, &no_order(order_id), sql, values)?;
    stand(tx, record, order_id, OrderState::OffPlatformResolved)
}

pub(super) fn ask_to_cancel(
    tx: &Transaction,
    record: &Record,
    requested: &OrderCancelRequested,
) -> rusqlite::Result<()> {
    let OrderCancelRequested {
        order_id,
        cause,
        is_wish,
    } = requested;
    let order = text_of_order(order_id);
    // In every other state the record is the wish alone, and the order stays where it is (08
    // §Order, "A wanted cancel").
    let sql = "UPDATE orders SET updated_ts = ?2, \
               state = iif(NOT ?3 AND state IN ('ACKED','PARTIAL'), 'CANCEL_PENDING', state) \
               WHERE order_id = ?1";
    let values = params![order, record.ts_ns.0, is_wish];
    change_row(tx, &no_order(order_id), sql, values)?;
    if let &CancelCause::OwnerTakesOver { target_pct } = cause {
        let sql = "SELECT trade_id FROM orders WHERE order_id = ?1";
        let trade: String = tx.query_row(sql, [order], |row| row.get(0))?;
        manage(tx, record, &trade, &Management::UserManaged { target_pct })?;
    }
    Ok(())
}

/// The watch has ended. With the evidence of the contract alone nothing new is known of the order.
pub(super) fn end_watch(
    tx: &Transaction,
    record: &Record,
    released: &LateFillWatchReleased,
) -> rusqlite::Result<()> {
    let LateFillWatchReleased { order_id, evidence } = released;
    match evidence {
        WatchEvidence::OrderEnded { end, host_ids } => {
            report(tx, record, order_id, OrderState::from(*end), host_ids)
        }
        WatchEvidence::ContractExpired => {
            let values = params![text_of_order(order_id), record.ts_ns.0];
            let sql = "UPDATE orders SET updated_ts = ?2 WHERE order_id = ?1";
            change_row(tx, &no_order(order_id), sql, values)
        }
    }
}

/// Counts an execution of the order. An order that comes back after its end holds again what can
/// still fill (T-FSM-312, T-FSM-362).
pub(super) fn fill(
    tx: &Transaction,
    record: &Record,
    filled: &OrderFill,
    host_ids: &[NativeId],
) -> rusqlite::Result<()> {
    let OrderFill {
        order_id,
        state,
        filled_qty,
        avg_px,
        reservation,
    } = filled;
    let order = text_of_order(order_id);
    let sql = "SELECT held.state = 'RELEASED', held.qty + orders.filled_qty \
               FROM exposure_reservations AS held JOIN orders USING (order_id) WHERE order_id = ?1";
    let found = tx
        .query_row(sql, [&order], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?;
    let (is_released, counted): (bool, i64) =
        found.ok_or_else(|| contradiction(no_order(order_id)))?;
    let named = Named::read(tx, order_id)?;
    // More than an end rested on proves that end wrong, and everything counts again.
    let all = i64::from(named.all());
    let counted = if is_released || *filled_qty > named.in_doubt {
        all
    } else {
        // An order that filled more than it counted holds 0, so its sum is what has filled.
        counted.min(all)
    };
    let left = counted.saturating_sub(i64::from(*filled_qty)).max(0);
    let values = params![order, left, can_fill(*state), micros(*reservation)?];
    let sql = "UPDATE exposure_reservations SET state = iif(?3, 'HELD', state), risk_amount = ?4, \
               qty = ?2 WHERE order_id = ?1";
    change_row(tx, &no_order(order_id), sql, values)?;
    let values = params![order, filled_qty, avg_px.map(|px| px.to_string())];
    let sql = "UPDATE orders SET filled_qty = ?2, avg_px = ?3 WHERE order_id = ?1";
    change_row(tx, &no_order(order_id), sql, values)?;
    report(tx, record, order_id, *state, host_ids)
}

/// Whether an order in this state holds what it has not filled. What one resolved off the platform
/// holds stays as it is: that is for its watch to end.
const fn can_fill(state: OrderState) -> bool {
    match state {
        OrderState::Created
        | OrderState::Submitting
        | OrderState::Acked
        | OrderState::Partial
        | OrderState::CancelPending
        | OrderState::ReplacePending
        | OrderState::Unknown(_)
        | OrderState::UnknownOwnerAcknowledged => true,
        OrderState::NotSent
        | OrderState::Filled
        | OrderState::Rejected(_)
        | OrderState::Cancelled
        | OrderState::Expired
        | OrderState::OffPlatformResolved
        | OrderState::NotAccepted => false,
    }
}

/// The reservation keeps the quantity and the amount that it gave back. An order that is not there
/// holds nothing: this record follows the refusal of an order whose own record failed (`refuse`).
pub(super) fn release(tx: &Transaction, order_id: &OrderId) -> rusqlite::Result<()> {
    let sql = "UPDATE exposure_reservations SET state = 'RELEASED' WHERE order_id = ?1";
    tx.execute(sql, [text_of_order(order_id)]).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projection::testing::trading::{
        acked, bought, created, exec, filled, host_ids, order_fill, order_id, planned, px, terms,
        usd, with_order,
    };
    use crate::projection::testing::{Db, id};
    use intellect_core::event::{
        ExecutionCorrected, OrderCancelled, OrderExpired, OrderNotAccepted, OrderNotSent,
        OrderOwnerAcknowledged, OrderSubmitted, RiskReservationReleased, VenueOrdersCompared,
    };
    use intellect_core::num::Pct;
    use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
    use intellect_core::trading_types::{
        NativeOrderIdentity, OrderEnd, OrderMark, RejectClass, UnknownCause, VenueText,
        WorkingState,
    };
    use std::num::NonZeroU32;

    const KEY: &str = "ibkr:paper:DU1234567:SPXW:SPX:20261112:5900:C";

    fn reason() -> Reason {
        let evidence = [("kind", EvidenceValue::Text("order".to_owned()))];
        Reason::new(ReasonCode::UnknownId, evidence)
    }

    /// Everything of the order that a later record can change.
    fn order(db: &Db) -> String {
        let sql = "SELECT concat_ws(' ', side, type, qty, ifnull(limit_px, '-'), state, \
                   filled_qty, ifnull(avg_px, '-'), created_ts, updated_ts) FROM orders";
        db.db.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    /// The quantity, the risk and the state of its reservation.
    fn held(db: &Db) -> String {
        let sql = "SELECT concat_ws(' ', qty, risk_amount / 1000000, state) \
                   FROM exposure_reservations";
        db.db.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    fn released() -> Event {
        let order_id = order_id();
        Event::RiskReservationReleased(RiskReservationReleased { order_id })
    }

    fn working(qty: u32, dollars: i128) -> Event {
        let outcome = AckOutcome::Works(WorkingState::Acked);
        acked(outcome, terms(qty, 400), "", dollars)
    }

    fn to_replace(qty: u32, cents: i64, dollars: i128) -> Event {
        Event::OrderReplaceRequested(OrderReplaceRequested {
            order_id: order_id(),
            terms: terms(qty, cents),
            mark: None,
            reservation: usd(dollars),
            adds_exposure: None,
        })
    }

    fn cancel(cause: CancelCause) -> Event {
        let order_id = order_id();
        Event::OrderCancelRequested(OrderCancelRequested {
            order_id,
            cause,
            is_wish: false,
        })
    }

    fn unknown(owner_acknowledged: bool) -> Event {
        Event::OrderUnknown(OrderUnknown {
            owner_acknowledged,
            ..lost(10, 10)
        })
    }

    /// `left` contracts of 400 dollars each are held then.
    fn lost(counted_qty: u32, left: i128) -> OrderUnknown {
        OrderUnknown {
            order_id: order_id(),
            cause: UnknownCause::Restarted,
            owner_acknowledged: false,
            host_ids: vec![],
            counted_qty,
            reservation: usd(left * 400),
        }
    }

    fn in_doubt(counted_qty: u32, left: i128) -> Event {
        Event::OrderUnknown(lost(counted_qty, left))
    }

    fn unknown_by_the_owner(left: i128) -> Event {
        Event::OrderUnknown(OrderUnknown {
            owner_acknowledged: true,
            ..lost(10, left)
        })
    }

    fn cancelled(ids: &str) -> Event {
        Event::OrderCancelled(OrderCancelled {
            order_id: order_id(),
            venue_code: None,
            venue_text: None,
            host_ids: host_ids(ids),
        })
    }

    fn rejected(venue_text: Option<&str>) -> Event {
        Event::OrderRejected(OrderRejected {
            order_id: order_id(),
            class: RejectClass::Permanent,
            reason: reason(),
            venue_text: venue_text.map(|text| VenueText(text.to_owned())),
            host_ids: vec![],
        })
    }

    fn watch_ended(evidence: WatchEvidence) -> Event {
        let order_id = order_id();
        Event::LateFillWatchReleased(LateFillWatchReleased { order_id, evidence })
    }

    fn replaced(qty: u32, left: i128) -> Event {
        Event::OrderReplaced(OrderReplaced {
            order_id: order_id(),
            state: WorkingState::Partial,
            terms: terms(qty, 400),
            host_ids: vec![],
            reservation: usd(left * 400),
        })
    }

    /// The venue has said something about a change, and these terms are in force.
    fn answered(outcome: AckOutcome, qty: u32, left: i128) -> Event {
        acked(outcome, terms(qty, 400), "", left * 400)
    }

    fn unsettled() -> AckOutcome {
        AckOutcome::ChangeUnsettled {
            state: WorkingState::Partial,
            reason: reason(),
        }
    }

    fn refused() -> AckOutcome {
        AckOutcome::ChangeRefused {
            state: WorkingState::Partial,
            reason: reason(),
            venue_text: None,
        }
    }

    fn resolved() -> Event {
        Event::OrderResolvedOffPlatform(OrderResolvedOffPlatform {
            order_id: order_id(),
            broker_reference: "T-1".to_owned(),
            note: "none".to_owned(),
        })
    }

    /// A correction makes `qty` contracts of the first execution, and the order stands so.
    fn corrected(state: OrderState, qty: u32, left: i128) -> Event {
        let order = order_fill(state, qty, Some(px(399)), left);
        Event::ExecutionCorrected(ExecutionCorrected {
            now: filled(bought(exec("E1", 2), qty.into(), 399), order),
            corrects: NonZeroU32::MIN,
        })
    }

    /// Each record, with what the order holds after it.
    fn holds(steps: Vec<(Event, &str)>) -> Db {
        let mut db = with_order();
        for (number, (event, expected)) in (1..).zip(steps) {
            db.apply(event.clone()).unwrap();
            assert_eq!(held(&db), expected, "step {number}: {event:?}");
        }
        db
    }

    /// The order stands in this state after `filled_qty` contracts of it have filled.
    fn has_filled(native: &str, state: OrderState, filled_qty: u32, left: i128) -> Event {
        let order = order_fill(state, filled_qty, Some(px(399)), left);
        Event::ExecutionConfirmed(filled(bought(exec(native, 1), 1, 399), order))
    }

    #[test]
    fn t_a_007_an_order_leaves_a_row_for_itself_its_contract_its_ids_and_what_it_holds() {
        let mut db = with_order();
        let exit = OrderCreated {
            order_id: OrderId::from_bytes(id(0x22)).unwrap(),
            purpose: OrderPurpose::Exit(OrderMark::HardStop),
            terms: OrderTerms {
                side: Side::Sell,
                price: OrderPrice::Market,
                ..terms(7, 400)
            },
            identity: NativeOrderIdentity {
                connection: "702".parse().unwrap(),
                native_order_id: None,
                client_ref: None,
            },
            wealth_plan: None,
            reservation: usd(0),
            ..created()
        };
        let protect = OrderCreated {
            order_id: OrderId::from_bytes(id(0x23)).unwrap(),
            purpose: OrderPurpose::Protect(OrderMark::FillProtection),
            ..exit.clone()
        };
        let imported = OrderCreated {
            order_id: OrderId::from_bytes(id(0x24)).unwrap(),
            purpose: OrderPurpose::Unknown,
            ..exit.clone()
        };
        // The owner's buy that closes a short (13 §5c, ADR-0060).
        let buys_back = OrderCreated {
            order_id: OrderId::from_bytes(id(0x25)).unwrap(),
            terms: OrderTerms {
                side: Side::Buy,
                ..exit.terms
            },
            ..exit.clone()
        };
        db.apply(Event::OrderCreated(exit)).unwrap();
        db.apply(Event::OrderCreated(protect)).unwrap();
        db.apply(Event::OrderCreated(imported)).unwrap();
        db.apply(Event::OrderCreated(buys_back)).unwrap();
        let of = |number: u32, rest: &str| format!("'#{number}' '#11' '{KEY}' '{KEY}##11' {rest}");
        let rows = [
            of(
                21,
                "'ENTRY' 'BUY' 'LMT' 10 '4.00' 'CREATED' 0 NULL 30 30 NULL NULL NULL 'WM235K'",
            ),
            of(
                22,
                "'EXIT' 'SELL' 'MKT' 7 NULL 'CREATED' 0 NULL 40 40 NULL NULL NULL NULL",
            ),
            of(
                23,
                "'PROTECT' 'SELL' 'MKT' 7 NULL 'CREATED' 0 NULL 50 50 NULL NULL NULL NULL",
            ),
            of(
                24,
                "'UNKNOWN' 'SELL' 'MKT' 7 NULL 'CREATED' 0 NULL 60 60 NULL NULL NULL NULL",
            ),
            of(
                25,
                "'EXIT' 'BUY' 'MKT' 7 NULL 'CREATED' 0 NULL 70 70 NULL NULL NULL NULL",
            ),
        ];
        assert_eq!(db.short("orders"), rows);
        let reference = "'SPXW:SPX:20261112:5900:C' '735184421' 1";
        let references = [21, 22, 23, 24, 25].map(|number| format!("'#{number}' {reference}"));
        assert_eq!(db.short("order_contract_refs"), references);
        let account = "'ibkr' 'paper' 'DU1234567'";
        let ids = [
            format!("'#21' {account} '701' '30412' 'I2K7Q3M9X1P0'"),
            format!("'#22' {account} '702' NULL NULL"),
            format!("'#23' {account} '702' NULL NULL"),
            format!("'#24' {account} '702' NULL NULL"),
            format!("'#25' {account} '702' NULL NULL"),
        ];
        assert_eq!(db.short("native_order_ids"), ids);
        let reservations = [
            format!("'#21' '{KEY}##11' '#21' 'ENTRY_BUY' 10 4000000000 'HELD'"),
            format!("'#22' '{KEY}##11' '#22' 'EXIT_SELL' 7 0 'HELD'"),
            format!("'#23' '{KEY}##11' '#23' 'PROTECT_SELL' 7 0 'HELD'"),
            format!("'#24' '{KEY}##11' '#24' 'UNKNOWN' 7 0 'HELD'"),
            format!("'#25' '{KEY}##11' '#25' 'EXIT_BUY' 7 0 'HELD'"),
        ];
        assert_eq!(db.short("exposure_reservations"), reservations);
        assert!(db.rows("native_host_ids").is_empty());
        assert_eq!(db.rows("allocations").len(), 1);

        let tables = ["orders", "exposure_reservations", "journal"];
        let message = db.refused(Event::OrderCreated(created()), &tables);
        assert_eq!(message, "UNIQUE constraint failed: orders.order_id");
        let mut db = Db::new();
        let message = db.refused(Event::OrderCreated(created()), &tables);
        assert_eq!(message, "FOREIGN KEY constraint failed");
    }

    /// Every record that names an order, with the state in which it leaves one that worked.
    #[test]
    fn t_a_007_each_record_puts_the_order_into_its_state() {
        let order_id = order_id();
        let refused = AckOutcome::ChangeRefused {
            state: WorkingState::Partial,
            reason: reason(),
            venue_text: None,
        };
        let replaced = OrderReplaced {
            order_id,
            state: WorkingState::CancelPending,
            terms: terms(10, 400),
            host_ids: vec![],
            reservation: usd(4_000),
        };
        let resolved = OrderResolvedOffPlatform {
            order_id,
            broker_reference: "T-1".to_owned(),
            note: "none".to_owned(),
        };
        let has_ended = |end| {
            watch_ended(WatchEvidence::OrderEnded {
                end,
                host_ids: vec![],
            })
        };
        let not_sent = OrderNotSent {
            order_id,
            reason: reason(),
        };
        let expired = OrderExpired {
            order_id,
            host_ids: vec![],
        };
        let acknowledged = OrderOwnerAcknowledged {
            order_id,
            worst_case: usd(1),
        };
        for (event, state) in [
            (
                Event::OrderSubmitted(OrderSubmitted { order_id }),
                "SUBMITTING",
            ),
            (Event::OrderNotSent(not_sent), "NOT_SENT"),
            (working(10, 4_000), "ACKED"),
            (acked(refused, terms(10, 400), "", 1), "PARTIAL"),
            (rejected(None), "REJECTED"),
            (unknown(false), "UNKNOWN"),
            (unknown(true), "UNKNOWN_OWNER_ACKNOWLEDGED"),
            (
                Event::OrderNotAccepted(OrderNotAccepted { order_id }),
                "NOT_ACCEPTED",
            ),
            (
                Event::OrderOwnerAcknowledged(acknowledged),
                "UNKNOWN_OWNER_ACKNOWLEDGED",
            ),
            (
                Event::OrderResolvedOffPlatform(resolved),
                "OFF_PLATFORM_RESOLVED",
            ),
            (has_ended(OrderEnd::Expired), "EXPIRED"),
            (cancel(CancelCause::Owner), "CANCEL_PENDING"),
            (cancelled(""), "CANCELLED"),
            (to_replace(12, 410, 4_920), "REPLACE_PENDING"),
            (Event::OrderReplaced(replaced), "CANCEL_PENDING"),
            (Event::OrderExpired(expired), "EXPIRED"),
            (has_filled("E1", OrderState::Filled, 10, 0), "FILLED"),
        ] {
            let mut db = with_order();
            db.apply(working(10, 4_000)).unwrap();
            db.apply(event.clone()).unwrap();
            let sql = "SELECT concat_ws(' ', state, created_ts, updated_ts) FROM orders";
            let found: String = db.db.query_row(sql, [], |row| row.get(0)).unwrap();
            assert_eq!(found, format!("{state} 30 50"), "{event:?}");

            // An order that is not there is a fault, whatever the record says of it. Only the refusal
            // and what follows it can come alone (10 §2).
            if state == "NOT_SENT" {
                continue;
            }
            let mut db = Db::with_decision();
            db.apply(Event::TradePlanned(planned())).unwrap();
            let message = db.refused(event, &["exposure_reservations", "journal"]);
            assert_eq!(message, no_order(&order_id));
        }
        let mut db = Db::new();
        let message = db.refused(watch_ended(WatchEvidence::ContractExpired), &["journal"]);
        assert_eq!(message, no_order(&order_id));
    }

    #[test]
    fn a_refusal_whose_order_never_reached_the_journal_changes_no_row() {
        let order_id = order_id();
        let reason = reason();
        let refusal = Event::OrderNotSent(OrderNotSent { order_id, reason });
        let mut db = Db::with_decision();
        db.apply(Event::TradePlanned(planned())).unwrap();
        let tables = ["orders", "exposure_reservations", "trades", "allocations"];
        let before = tables.map(|table| db.rows(table));
        db.apply(refusal.clone()).unwrap();
        db.apply(released()).unwrap();
        assert_eq!(tables.map(|table| db.rows(table)), before);
        assert_eq!(db.rows("journal").len(), 4);

        // With the order there it ends it.
        let mut db = with_order();
        db.apply(refusal).unwrap();
        db.apply(released()).unwrap();
        assert!(order(&db).contains(" NOT_SENT "), "{}", order(&db));
        assert_eq!(held(&db), "10 4000 RELEASED");
    }

    /// Only the contract has ended, and nothing new is known of the order (T-FSM-168).
    #[test]
    fn the_end_of_the_contract_ends_a_watch_and_leaves_the_order_as_it_is() {
        let mut db = with_order();
        db.apply(cancelled("")).unwrap();
        db.apply(watch_ended(WatchEvidence::ContractExpired))
            .unwrap();
        assert_eq!(order(&db), "BUY LMT 10 4.00 CANCELLED 0 - 30 50");
    }

    /// 08 §Order, "A wanted cancel": in a state that takes no cancel it is the wish alone.
    #[test]
    fn a_cancel_that_has_to_wait_leaves_the_order_in_its_state() {
        for (before, state) in [
            (unknown(false), "UNKNOWN"),
            (to_replace(12, 400, 4_800), "REPLACE_PENDING"),
            (cancelled(""), "CANCELLED"),
        ] {
            let mut db = with_order();
            db.apply(before).unwrap();
            db.apply(cancel(CancelCause::KillSwitch)).unwrap();
            assert_eq!(
                order(&db),
                format!("BUY LMT 10 4.00 {state} 0 - 30 50"),
                "{state}"
            );
        }
        let mut db = with_order();
        db.apply(has_filled("E1", OrderState::Partial, 1, 9))
            .unwrap();
        db.apply(cancel(CancelCause::KillSwitch)).unwrap();
        let expected = "BUY LMT 10 4.00 CANCEL_PENDING 1 3.99 30 50";
        assert_eq!(order(&db), expected);
    }

    #[test]
    fn with_the_cancel_that_takes_it_over_the_owner_manages_the_trade() {
        let mut db = with_order();
        let target_pct = Some(Pct::from_micros(50_000));
        db.apply(cancel(CancelCause::Owner)).unwrap();
        let sql = "SELECT concat_ws(' ', trades.policy, ifnull(shield, '-'), \
                   ifnull(target_pct, '-'), allocations.policy, last_seq) \
                   FROM trades JOIN allocations USING (trade_id)";
        let managed = |db: &Db| -> String { db.db.query_row(sql, [], |row| row.get(0)).unwrap() };
        assert_eq!(managed(&db), "SYSTEM_MANAGED RAPID 0.03 SYSTEM_MANAGED 2");
        db.apply(cancel(CancelCause::OwnerTakesOver { target_pct }))
            .unwrap();
        assert_eq!(managed(&db), "USER_MANAGED - 0.05 USER_MANAGED 5");
    }

    /// The cancel is not decided yet, also when the order could take one (08 §Order, "A wanted
    /// cancel"). The owner manages the trade from the wish on.
    #[test]
    fn a_wish_alone_leaves_a_working_order_as_it_is_and_hands_the_trade_over() {
        for (before, state) in [
            (working(10, 4_000), "ACKED 0 -"),
            (
                has_filled("E1", OrderState::Partial, 1, 9),
                "PARTIAL 1 3.99",
            ),
        ] {
            let mut db = with_order();
            db.apply(before).unwrap();
            let holds = held(&db);
            let wish = |is_wish| {
                Event::OrderCancelRequested(OrderCancelRequested {
                    order_id: order_id(),
                    cause: CancelCause::OwnerTakesOver { target_pct: None },
                    is_wish,
                })
            };
            db.apply(wish(true)).unwrap();
            assert_eq!(order(&db), format!("BUY LMT 10 4.00 {state} 30 50"));
            assert_eq!(held(&db), holds);
            let sql = "SELECT policy FROM trades";
            let policy: String = db.db.query_row(sql, [], |row| row.get(0)).unwrap();
            assert_eq!(policy, "USER_MANAGED");
            // The cancel that is decided later.
            db.apply(wish(false)).unwrap();
            assert!(order(&db).contains(" CANCEL_PENDING "), "{state}");
        }
    }

    /// 05 §1a: what the comparison saw stands in the journal. What it changes in an order is in the
    /// records of that order.
    #[test]
    fn a_comparison_of_the_orders_leaves_no_row() {
        let mut db = with_order();
        let tables = [
            "trades",
            "orders",
            "order_contract_refs",
            "native_order_ids",
            "native_host_ids",
            "allocations",
            "exposure_reservations",
            "executions",
            "broker_positions",
        ];
        let rows = |db: &Db| tables.map(|table| db.rows(table));
        let before = rows(&db);
        let compared = VenueOrdersCompared {
            account: created().account,
            host_ids: host_ids("1840023391 1840023392"),
        };
        db.apply(Event::VenueOrdersCompared(compared)).unwrap();
        assert_eq!(rows(&db), before);
    }

    #[test]
    fn a_rejection_keeps_its_reason_its_evidence_and_the_words_of_the_venue() {
        let sql = "SELECT concat_ws(' ', reject_reason, reject_evidence_json, \
                   ifnull(reject_venue_text, 'NULL')) FROM orders";
        for (text, stored) in [
            (Some("Order 'x' rejected"), "Order 'x' rejected"),
            (None, "NULL"),
        ] {
            let mut db = with_order();
            db.apply(rejected(text)).unwrap();
            let found: String = db.db.query_row(sql, [], |row| row.get(0)).unwrap();
            assert_eq!(found, format!(r#"UNKNOWN_ID {{"kind":"order"}} {stored}"#));
        }
    }

    /// 05 §1a: every id of the venue, oldest first, and each once.
    #[test]
    fn t_a_028_the_ids_of_the_venue_are_a_list_that_only_grows() {
        let mut db = with_order();
        let works = |ids| {
            let outcome = AckOutcome::Works(WorkingState::Acked);
            acked(outcome, terms(10, 400), ids, 4_000)
        };
        db.apply(works("B A")).unwrap();
        // The execution carries an id that no record of the order had before.
        db.apply(has_filled("E1", OrderState::Partial, 1, 9))
            .unwrap();
        db.apply(cancelled("A 1840023391 C")).unwrap();
        let row = |seq: u32, id: &str, ts: u32| {
            format!("'#21' {seq} 'ibkr' 'paper' 'DU1234567' '{id}' {ts}")
        };
        let rows = [
            row(1, "B", 40),
            row(2, "A", 40),
            row(3, "1840023391", 50),
            row(4, "C", 60),
        ];
        assert_eq!(db.short("native_host_ids"), rows);

        // A second order with the same id keeps it too.
        let other = OrderId::from_bytes(id(0x22)).unwrap();
        let second = OrderCreated {
            order_id: other,
            identity: NativeOrderIdentity {
                connection: "702".parse().unwrap(),
                native_order_id: None,
                client_ref: None,
            },
            ..created()
        };
        db.apply(Event::OrderCreated(second)).unwrap();
        db.apply(Event::OrderExpired(OrderExpired {
            order_id: other,
            host_ids: host_ids("A"),
        }))
        .unwrap();
        let row = "'#22' 1 'ibkr' 'paper' 'DU1234567' 'A' 80";
        assert_eq!(db.short("native_host_ids")[4], row);
        let sql = "EXPLAIN QUERY PLAN SELECT order_id FROM native_host_ids WHERE venue = 'ibkr' \
                   AND environment = 'paper' AND account = 'DU1234567' AND native_host_id = 'A'";
        let plan: String = db.db.query_row(sql, [], |row| row.get(3)).unwrap();
        assert!(plan.contains("INDEX native_host_ids_lookup"), "{plan}");
    }

    /// An id that no table has names no order after a restart, whichever answer brought it.
    #[test]
    fn t_a_028_every_answer_of_the_venue_can_bring_an_id() {
        let order_id = order_id();
        let ids = || host_ids("N");
        for event in [
            acked(
                AckOutcome::Works(WorkingState::Acked),
                terms(10, 400),
                "N",
                4_000,
            ),
            Event::OrderReplaced(OrderReplaced {
                order_id,
                state: WorkingState::Acked,
                terms: terms(10, 400),
                host_ids: ids(),
                reservation: usd(4_000),
            }),
            Event::OrderRejected(OrderRejected {
                order_id,
                class: RejectClass::Permanent,
                reason: reason(),
                venue_text: None,
                host_ids: ids(),
            }),
            Event::OrderUnknown(OrderUnknown {
                order_id,
                cause: UnknownCause::Restarted,
                owner_acknowledged: false,
                host_ids: ids(),
                counted_qty: 10,
                reservation: usd(4_000),
            }),
            cancelled("N"),
            Event::OrderExpired(OrderExpired {
                order_id,
                host_ids: ids(),
            }),
            watch_ended(WatchEvidence::OrderEnded {
                end: OrderEnd::Cancelled,
                host_ids: ids(),
            }),
        ] {
            let mut db = with_order();
            db.apply(event.clone()).unwrap();
            let row = "'#21' 1 'ibkr' 'paper' 'DU1234567' 'N' 40";
            assert_eq!(db.short("native_host_ids"), [row], "{event:?}");
        }
    }

    #[test]
    fn t_a_007_a_change_counts_with_the_larger_quantity_until_the_venue_settles_it() {
        let mut db = with_order();
        assert_eq!(held(&db), "10 4000 HELD");
        db.apply(to_replace(12, 410, 4_920)).unwrap();
        // The terms in force are still the old ones.
        let waits = "BUY LMT 10 4.00 REPLACE_PENDING 0 - 30 40";
        assert_eq!(order(&db), waits);
        assert_eq!(held(&db), "12 4920 HELD");
        db.apply(has_filled("E1", OrderState::ReplacePending, 3, 9))
            .unwrap();
        assert_eq!(held(&db), "9 3600 HELD");
        let unsettled = AckOutcome::ChangeUnsettled {
            state: WorkingState::Partial,
            reason: reason(),
        };
        db.apply(acked(unsettled, terms(10, 400), "", 3_600))
            .unwrap();
        assert_eq!(held(&db), "9 3600 HELD");
        let refused = AckOutcome::ChangeRefused {
            state: WorkingState::Partial,
            reason: reason(),
            venue_text: None,
        };
        db.apply(acked(refused, terms(10, 400), "", 2_800)).unwrap();
        assert_eq!(held(&db), "7 2800 HELD");

        db.apply(to_replace(5, 410, 2_870)).unwrap();
        assert_eq!(held(&db), "7 2870 HELD");
        let replaced = OrderReplaced {
            order_id: order_id(),
            state: WorkingState::Partial,
            terms: OrderTerms {
                price: OrderPrice::Market,
                ..terms(5, 410)
            },
            host_ids: vec![],
            reservation: usd(820),
        };
        db.apply(Event::OrderReplaced(replaced)).unwrap();
        assert_eq!(order(&db), "BUY MKT 5 - PARTIAL 3 3.99 30 90");
        assert_eq!(held(&db), "2 820 HELD");
        // The venue shows more than the order counted, and later less than has filled.
        db.apply(working(20, 6_800)).unwrap();
        assert_eq!(held(&db), "17 6800 HELD");
        db.apply(acked(AckOutcome::SmallerTotalFilled, terms(2, 400), "", 0))
            .unwrap();
        assert_eq!(order(&db), "BUY LMT 2 4.00 FILLED 3 3.99 30 110");
        assert_eq!(held(&db), "0 0 HELD");
        db.apply(released()).unwrap();
        assert_eq!(held(&db), "0 0 RELEASED");
    }

    /// Its end was wrong, so it holds again what can still fill (T-FSM-312, T-FSM-362, 30 §5).
    #[test]
    fn t_a_007_an_order_that_comes_back_holds_its_reservation_again() {
        let ended = || {
            let mut db = with_order();
            db.apply(has_filled("E1", OrderState::Partial, 4, 6))
                .unwrap();
            assert_eq!(held(&db), "6 2400 HELD");
            db.apply(cancelled("")).unwrap();
            assert_eq!(held(&db), "6 2400 HELD");
            db.apply(released()).unwrap();
            assert_eq!(held(&db), "6 2400 RELEASED");
            db
        };
        let mut db = ended();
        db.apply(working(10, 2_400)).unwrap();
        assert_eq!(held(&db), "6 2400 HELD");
        let mut db = ended();
        db.apply(has_filled("E2", OrderState::Partial, 5, 5))
            .unwrap();
        assert_eq!(held(&db), "5 2000 HELD");
        // This one completes it, so it stays ended.
        let mut db = ended();
        db.apply(has_filled("E2", OrderState::Cancelled, 10, 0))
            .unwrap();
        assert_eq!(order(&db), "BUY LMT 10 4.00 CANCELLED 10 3.99 30 70");
        assert_eq!(held(&db), "0 0 RELEASED");

        // A correction takes back two contracts of an order that was filled.
        let mut db = with_order();
        db.apply(has_filled("E1", OrderState::Filled, 10, 0))
            .unwrap();
        db.apply(released()).unwrap();
        let state = OrderState::Unknown(UnknownCause::ExecutionsMissing);
        let now = filled(bought(exec("E1", 2), 8, 400), order_fill(state, 8, None, 2));
        let corrects = NonZeroU32::MIN;
        db.apply(Event::ExecutionCorrected(ExecutionCorrected {
            now,
            corrects,
        }))
        .unwrap();
        assert_eq!(order(&db), "BUY LMT 10 4.00 UNKNOWN 8 - 30 60");
        assert_eq!(held(&db), "2 800 HELD");
    }

    /// The venue can show more than the terms in force.
    #[test]
    fn an_order_in_doubt_holds_what_the_venue_has_shown_of_it() {
        let in_doubt_still = OrderState::Unknown(UnknownCause::Restarted);
        holds(vec![
            (working(10, 4_000), "10 4000 HELD"),
            (has_filled("E1", OrderState::Partial, 3, 7), "7 2800 HELD"),
            (in_doubt(12, 9), "9 3600 HELD"),
            // The same again, and less than it has shown.
            (in_doubt(12, 9), "9 3600 HELD"),
            (has_filled("E2", in_doubt_still, 5, 7), "7 2800 HELD"),
        ]);
        // What has filled is never held, however little the venue has shown.
        holds(vec![
            (has_filled("E1", OrderState::Filled, 12, 0), "0 0 HELD"),
            (released(), "0 0 RELEASED"),
            (corrected(OrderState::Filled, 11, 0), "0 0 RELEASED"),
            (in_doubt(11, 0), "0 0 HELD"),
            (in_doubt(12, 1), "1 400 HELD"),
            (has_filled("E2", OrderState::Filled, 12, 0), "0 0 HELD"),
        ]);
    }

    /// 08 §Order, "An unsettled change": it counts through every doubt until the venue settles it.
    #[test]
    fn a_change_that_is_open_counts_also_while_the_order_is_in_doubt() {
        let in_doubt_still = OrderState::Unknown(UnknownCause::Restarted);
        for (answer, expected) in [
            (replaced(12, 9), "9 3600 HELD"),
            // The venue has the change with another quantity than the one asked for.
            (replaced(11, 8), "8 3200 HELD"),
            (answered(unsettled(), 10, 9), "9 3600 HELD"),
            (answered(refused(), 10, 7), "7 2800 HELD"),
            (
                answered(AckOutcome::IncreaseNeverTookEffect, 10, 9),
                "9 3600 HELD",
            ),
            (working(10, 2_800), "7 2800 HELD"),
            (resolved(), "9 3600 HELD"),
        ] {
            holds(vec![
                (working(10, 4_000), "10 4000 HELD"),
                (to_replace(12, 400, 4_800), "12 4800 HELD"),
                (in_doubt(10, 12), "12 4800 HELD"),
                (has_filled("E1", in_doubt_still, 3, 9), "9 3600 HELD"),
                (unknown_by_the_owner(9), "9 3600 HELD"),
                (answer, expected),
            ]);
        }
        // The larger of the two is the one in force here.
        holds(vec![
            (to_replace(5, 400, 4_000), "10 4000 HELD"),
            (in_doubt(10, 10), "10 4000 HELD"),
            (replaced(5, 5), "5 2000 HELD"),
        ]);
    }

    /// T-FSM-362: a correction has taken back what an end rested on. Until the venue has answered,
    /// that counts, and an increase that had no answer at the end.
    #[test]
    fn t_fsm_362_after_an_end_that_was_wrong_an_order_holds_what_that_end_rested_on() {
        let in_doubt_still = OrderState::Unknown(UnknownCause::Restarted);
        let steps = || {
            vec![
                (has_filled("E1", OrderState::Partial, 4, 6), "6 2400 HELD"),
                (to_replace(12, 400, 3_200), "8 3200 HELD"),
                (cancelled(""), "8 3200 HELD"),
                (released(), "8 3200 RELEASED"),
                (corrected(OrderState::Cancelled, 2, 0), "10 0 RELEASED"),
                (in_doubt(4, 10), "10 4000 HELD"),
                (in_doubt(4, 10), "10 4000 HELD"),
            ]
        };
        for then in [
            // It is complete, up to that end.
            vec![
                (has_filled("E2", in_doubt_still, 4, 8), "8 3200 HELD"),
                (in_doubt(4, 8), "8 3200 HELD"),
                // More than that proves the end wrong, and everything counts again.
                (has_filled("E3", in_doubt_still, 5, 7), "7 2800 HELD"),
            ],
            vec![(has_filled("E2", in_doubt_still, 5, 7), "7 2800 HELD")],
            vec![(in_doubt(6, 10), "10 4000 HELD")],
            // It works again, and the change has not been settled.
            vec![
                (answered(unsettled(), 10, 10), "10 4000 HELD"),
                (answered(refused(), 10, 8), "8 3200 HELD"),
            ],
            vec![(replaced(12, 10), "10 4000 HELD")],
            // It ends again with these 2, and the next fill says that this was wrong as well.
            vec![
                (cancelled(""), "10 4000 HELD"),
                (released(), "10 4000 RELEASED"),
                (has_filled("E2", OrderState::Partial, 3, 9), "9 3600 HELD"),
            ],
            vec![
                (in_doubt(10, 10), "10 4000 HELD"),
                (resolved(), "10 4000 HELD"),
            ],
        ] {
            holds([steps(), then].concat());
        }
        // It is shown working after an end that nobody has corrected.
        let mut steps = steps();
        steps.truncate(4);
        steps.push((answered(unsettled(), 10, 8), "8 3200 HELD"));
        holds(steps);
        // What that end rested on is no word of the venue about the whole order.
        let steps = || {
            vec![
                (has_filled("E1", OrderState::Partial, 4, 6), "6 2400 HELD"),
                (cancelled(""), "6 2400 HELD"),
                (released(), "6 2400 RELEASED"),
                (corrected(OrderState::Cancelled, 2, 0), "8 0 RELEASED"),
                (in_doubt(4, 2), "2 800 HELD"),
            ]
        };
        for then in [
            vec![(has_filled("E2", in_doubt_still, 5, 5), "5 2000 HELD")],
            vec![
                (has_filled("E2", in_doubt_still, 4, 0), "0 0 HELD"),
                (has_filled("E3", in_doubt_still, 5, 5), "5 2000 HELD"),
            ],
            // It ends again with fewer, so as many as the first end had prove this one wrong.
            vec![
                (cancelled(""), "2 800 HELD"),
                (released(), "2 800 RELEASED"),
                (has_filled("E2", OrderState::Partial, 4, 6), "6 2400 HELD"),
            ],
        ] {
            holds([steps(), then].concat());
        }
        // The venue had shown 12 before an end. A fill proves that end wrong, and they count again.
        let shown = vec![
            (in_doubt(12, 12), "12 4800 HELD"),
            (has_filled("E1", in_doubt_still, 4, 8), "8 3200 HELD"),
            (cancelled(""), "8 3200 HELD"),
            (released(), "8 3200 RELEASED"),
        ];
        let back = (has_filled("E2", OrderState::Partial, 5, 7), "7 2800 HELD");
        holds([shown, vec![back]].concat());
        // The watch counts them too (T-FSM-255).
        holds(vec![
            (in_doubt(12, 12), "12 4800 HELD"),
            (has_filled("E1", in_doubt_still, 4, 8), "8 3200 HELD"),
            (cancelled(""), "8 3200 HELD"),
            (released(), "8 3200 RELEASED"),
            (corrected(OrderState::Cancelled, 2, 0), "10 0 RELEASED"),
            (in_doubt(4, 2), "2 800 HELD"),
            (in_doubt(12, 10), "10 4000 HELD"),
            (resolved(), "10 4000 HELD"),
        ]);
    }

    /// ADR-0055, point 5. An `OrderAcked` and a fill after it name less than the venue has shown.
    #[test]
    fn what_the_venue_has_shown_counts_until_a_record_settles_it() {
        let in_doubt_still = OrderState::Unknown(UnknownCause::Restarted);
        for (answer, expected) in [
            (working(10, 5_600), "14 5600 HELD"),
            (answered(refused(), 10, 14), "14 5600 HELD"),
            (to_replace(12, 400, 5_600), "14 5600 HELD"),
            (has_filled("E1", in_doubt_still, 3, 11), "11 4400 HELD"),
            (replaced(12, 12), "12 4800 HELD"),
        ] {
            holds(vec![(in_doubt(14, 14), "14 5600 HELD"), (answer, expected)]);
        }
        holds(vec![
            (in_doubt(14, 14), "14 5600 HELD"),
            (working(10, 5_600), "14 5600 HELD"),
            (has_filled("E1", OrderState::Partial, 3, 11), "11 4400 HELD"),
            (cancelled(""), "11 4400 HELD"),
            (released(), "11 4400 RELEASED"),
            (corrected(OrderState::Cancelled, 2, 0), "12 0 RELEASED"),
            (in_doubt(3, 1), "1 400 HELD"),
            (has_filled("E2", in_doubt_still, 4, 10), "10 4000 HELD"),
        ]);
    }

    /// T-FSM-312: a smaller total had ended the order, and what it had before counts again.
    #[test]
    fn t_fsm_312_after_a_smaller_total_an_order_comes_back_with_the_larger_one() {
        let smaller = || answered(AckOutcome::SmallerTotalFilled, 8, 0);
        let ended = || {
            vec![
                (to_replace(8, 400, 4_000), "10 4000 HELD"),
                (has_filled("E1", OrderState::Partial, 8, 2), "2 800 HELD"),
                (smaller(), "0 0 HELD"),
                (released(), "0 0 RELEASED"),
            ]
        };
        let in_doubt_still = OrderState::Unknown(UnknownCause::Restarted);
        for then in [
            vec![(has_filled("E2", OrderState::Partial, 9, 1), "1 400 HELD")],
            vec![
                (working(8, 800), "2 800 HELD"),
                (has_filled("E2", OrderState::Partial, 9, 1), "1 400 HELD"),
                // It ends a second time with a smaller total, and comes back again.
                (smaller(), "0 0 HELD"),
                (working(8, 400), "1 400 HELD"),
            ],
            vec![(replaced(8, 2), "2 800 HELD")],
            // It works again, so the end no longer counts, and the change settles the rest.
            vec![
                (working(8, 800), "2 800 HELD"),
                (replaced(9, 1), "1 400 HELD"),
            ],
            // The end was wrong, but nothing shows yet that the smaller total was.
            vec![
                (corrected(OrderState::Filled, 7, 0), "3 0 RELEASED"),
                (in_doubt(8, 1), "1 400 HELD"),
                (resolved(), "1 400 HELD"),
                (
                    has_filled("E2", OrderState::OffPlatformResolved, 9, 1),
                    "1 400 HELD",
                ),
            ],
            vec![
                (corrected(OrderState::Filled, 7, 0), "3 0 RELEASED"),
                (in_doubt(8, 1), "1 400 HELD"),
                (has_filled("E2", in_doubt_still, 9, 1), "1 400 HELD"),
            ],
        ] {
            holds([ended(), then].concat());
        }
    }

    /// T-FSM-362: only an increase counts after an end that was wrong. It is one when it is to more
    /// than was in force when it was asked for, or than the smaller total that ended the order.
    #[test]
    fn t_fsm_362_a_change_to_fewer_contracts_does_not_count_after_an_end() {
        let ends = |mut steps: Vec<(Event, &'static str)>| {
            steps.extend([
                (cancelled(""), steps[steps.len() - 1].1),
                (corrected(OrderState::Cancelled, 3, 0), "7 0 HELD"),
            ]);
            steps
        };
        let filled = || (has_filled("E1", OrderState::Partial, 4, 6), "6 2400 HELD");
        for steps in [
            ends(vec![filled(), (to_replace(8, 400, 2_400), "6 2400 HELD")]),
            // Fewer are in force since.
            ends(vec![
                filled(),
                (to_replace(9, 400, 2_400), "6 2400 HELD"),
                (answered(unsettled(), 8, 6), "6 2400 HELD"),
            ]),
        ] {
            let mut db = holds(steps);
            for (event, expected) in [
                (released(), "7 0 RELEASED"),
                (in_doubt(4, 1), "1 400 HELD"),
                // Under a watch the terms in force count again.
                (resolved(), "7 400 HELD"),
            ] {
                db.apply(event).unwrap();
                assert_eq!(held(&db), expected);
            }
        }
        for (asked, left, expected) in [(8, 1, "1 400 HELD"), (9, 2, "2 800 HELD")] {
            holds(vec![
                (has_filled("E1", OrderState::Partial, 8, 2), "2 800 HELD"),
                (to_replace(asked, 400, 800), "2 800 HELD"),
                (answered(AckOutcome::SmallerTotalFilled, 8, 0), "0 0 HELD"),
                (released(), "0 0 RELEASED"),
                (corrected(OrderState::Filled, 7, 0), "3 0 RELEASED"),
                (in_doubt(8, left), expected),
            ]);
        }
        // The venue had shown more than the increase, and the last fill is one of more than the end
        // rested on.
        let in_doubt_still = OrderState::Unknown(UnknownCause::Restarted);
        holds(vec![
            (in_doubt(14, 14), "14 5600 HELD"),
            (to_replace(12, 400, 5_600), "14 5600 HELD"),
            (has_filled("E1", in_doubt_still, 4, 10), "10 4000 HELD"),
            (cancelled(""), "10 4000 HELD"),
            (released(), "10 4000 RELEASED"),
            (corrected(OrderState::Cancelled, 3, 0), "11 0 RELEASED"),
            (in_doubt(4, 9), "9 3600 HELD"),
            (has_filled("E2", in_doubt_still, 5, 9), "9 3600 HELD"),
        ]);
    }

    /// A second order of the trade, for 30 contracts.
    fn second(order_id: OrderId) -> Event {
        Event::OrderCreated(OrderCreated {
            order_id,
            terms: terms(30, 400),
            identity: NativeOrderIdentity {
                connection: "702".parse().unwrap(),
                native_order_id: None,
                client_ref: None,
            },
            ..created()
        })
    }

    #[test]
    fn the_answer_about_another_order_of_the_trade_settles_no_change() {
        let other = OrderId::from_bytes(id(0x22)).unwrap();
        for answer in [
            Event::OrderReplaced(OrderReplaced {
                order_id: other,
                state: WorkingState::Acked,
                terms: terms(30, 390),
                host_ids: vec![],
                reservation: usd(11_700),
            }),
            Event::OrderAcked(OrderAcked {
                order_id: other,
                outcome: AckOutcome::Works(WorkingState::Acked),
                terms: terms(30, 400),
                host_ids: vec![],
                reservation: usd(12_000),
            }),
        ] {
            let mut db = with_order();
            for event in [
                second(other),
                to_replace(12, 400, 4_800),
                answer,
                answered(unsettled(), 10, 12),
            ] {
                db.apply(event).unwrap();
            }
            let sql = "SELECT group_concat(qty, ' ') FROM exposure_reservations";
            let qtys: String = db.db.query_row(sql, [], |row| row.get(0)).unwrap();
            assert_eq!(qtys, "12 30");
        }
    }

    /// An order holds by its own records alone, and finding them reads those of its trade and not the
    /// whole journal.
    #[test]
    fn another_order_of_the_trade_changes_nothing_in_what_an_order_holds() {
        let other = OrderId::from_bytes(id(0x22)).unwrap();
        let mut db = with_order();
        for event in [
            second(other),
            Event::OrderReplaceRequested(OrderReplaceRequested {
                order_id: other,
                terms: terms(40, 400),
                mark: None,
                reservation: usd(16_000),
                adds_exposure: None,
            }),
            Event::OrderUnknown(OrderUnknown {
                order_id: other,
                ..lost(50, 50)
            }),
            answered(unsettled(), 10, 10),
        ] {
            db.apply(event).unwrap();
        }
        let sql = "SELECT group_concat(qty, ' ') FROM exposure_reservations ORDER BY order_id";
        let qtys: String = db.db.query_row(sql, [], |row| row.get(0)).unwrap();
        assert_eq!(qtys, "10 50");

        let sql = format!("EXPLAIN QUERY PLAN {OF_ITS_TRADE}");
        let order = text_of_order(&order_id());
        let plan: String = db.db.query_row(&sql, [order], |row| row.get(3)).unwrap();
        assert!(plan.contains("INDEX journal_correlation"), "{plan}");
    }

    /// What the owner has settled with the broker stays so until its watch ends (T-FSM-160). What the
    /// venue shows meanwhile is held, and its ids are kept.
    #[test]
    fn an_order_resolved_off_the_platform_stays_so_when_the_venue_shows_more_of_it() {
        let mut db = with_order();
        for (event, state, expected) in [
            (in_doubt(10, 10), "UNKNOWN", "10 4000 HELD"),
            (resolved(), "OFF_PLATFORM_RESOLVED", "10 4000 HELD"),
            (
                Event::OrderUnknown(OrderUnknown {
                    host_ids: host_ids("1840023399"),
                    ..lost(14, 14)
                }),
                "OFF_PLATFORM_RESOLVED",
                "14 5600 HELD",
            ),
        ] {
            db.apply(event).unwrap();
            let updated = db.seq * 10;
            let row = format!("BUY LMT 10 4.00 {state} 0 - 30 {updated}");
            assert_eq!(order(&db), row);
            assert_eq!(held(&db), expected);
        }
        assert_eq!(db.rows("native_host_ids").len(), 1);
    }

    /// The venue can fill more than the order counts. What is taken back of that was never held.
    #[test]
    fn a_correction_of_an_order_that_filled_too_much_holds_no_more_than_the_order_counts() {
        holds(vec![
            (in_doubt(10, 10), "10 4000 HELD"),
            (resolved(), "10 4000 HELD"),
            (
                has_filled("E1", OrderState::OffPlatformResolved, 12, 0),
                "0 0 HELD",
            ),
            (working(10, 0), "0 0 HELD"),
            (corrected(OrderState::Partial, 9, 1), "1 400 HELD"),
        ]);
    }

    /// What an order resolved off the platform holds is for its watch to end (T-FSM-160, 161).
    #[test]
    fn a_late_fill_of_a_watched_order_leaves_its_reservation_held() {
        let mut db = with_order();
        let resolved = OrderResolvedOffPlatform {
            order_id: order_id(),
            broker_reference: "T-1".to_owned(),
            note: "none".to_owned(),
        };
        db.apply(Event::OrderResolvedOffPlatform(resolved)).unwrap();
        assert_eq!(held(&db), "10 4000 HELD");
        db.apply(has_filled("E1", OrderState::OffPlatformResolved, 4, 6))
            .unwrap();
        assert_eq!(held(&db), "6 2400 HELD");
        db.apply(released()).unwrap();
        db.apply(has_filled("E2", OrderState::OffPlatformResolved, 5, 0))
            .unwrap();
        assert_eq!(held(&db), "5 0 RELEASED");
    }

    #[test]
    fn t_a_016_a_reservation_outside_64_bits_is_refused_and_never_cut() {
        let mut db = Db::with_decision();
        db.apply(Event::TradePlanned(planned())).unwrap();
        let too_much = OrderCreated {
            reservation: usd(i128::from(i64::MAX)),
            ..created()
        };
        let tables = ["orders", "allocations", "exposure_reservations", "journal"];
        let message = db.refused(Event::OrderCreated(too_much), &tables);
        assert_eq!(message, "an amount does not fit 64 bits");
    }
}
