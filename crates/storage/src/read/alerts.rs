//! What the alerts of the app read (17 §1a): their own table, where the last one stopped in the
//! journal, and the orders that they speak of.

use super::{Cause, ReadError, Reader};
use crate::journal::STORED_ROWS;
use crate::projection::alerts::{bytes_of, exposure_of, scope_of};
use intellect_core::contract::ExposureKey;
use intellect_core::enums::Side;
use intellect_core::event::{AlertIntentCreated, Event, EventType};
use intellect_core::id::{EventId, OrderId, TradeId, canonical_text};
use intellect_core::time::TsNs;
use rusqlite::types::Type;
use rusqlite::{OptionalExtension, Params, Row, params};
use std::collections::HashSet;
use std::fmt;

/// A row of `alert_inbox`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredAlert {
    pub alert: AlertIntentCreated,
    /// Since when its cause has gone. An event has none.
    pub closed_ts: Option<TsNs>,
}

/// What an alert says of an order. Only a change of the order changes its quantity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlertedOrder {
    pub trade_id: TradeId,
    pub is_entry: bool,
    pub side: Side,
    pub qty: u32,
    /// `None` for an order on a whole spread.
    pub exposure: Option<ExposureKey>,
}

/// An event has its own record as its cause, and nothing raises it again. A state has a word.
const IS_OPEN: &str = "(closed_ts IS NULL AND cause <> last_event_id \
                       OR severity = 'CRITICAL' AND acknowledged_ts IS NULL)";

const COLUMNS: &str = "alert_id, key, cause, scope, severity, text, first_ts, last_ts, times, \
                       last_event_id, closed_ts, acknowledged_ts";

impl Reader {
    /// Every alert that is not finished, whatever its age, and each that has first opened since.
    pub fn open_alerts(&self, since: TsNs) -> Result<Vec<StoredAlert>, ReadError> {
        let sql = format!("SELECT {COLUMNS} FROM alert_inbox WHERE {IS_OPEN} OR first_ts > ?1");
        self.alerts(&sql, [since.0])
    }

    /// So many of the finished alerts that were last raised at `since` or later, the newest first.
    /// `before` is the last one that the reader has.
    pub fn finished_alerts(
        &self,
        since: TsNs,
        before: Option<EventId>,
        count: u32,
    ) -> Result<Vec<StoredAlert>, ReadError> {
        // The id of an alert begins with the time at which it first opened.
        let before = before.map(|id| canonical_text(id.as_bytes()));
        let sql = format!(
            "SELECT {COLUMNS} FROM alert_inbox WHERE NOT {IS_OPEN} AND last_ts >= ?1 \
             AND (?2 IS NULL OR alert_id < ?2) ORDER BY alert_id DESC LIMIT ?3"
        );
        self.alerts(&sql, params![since.0, before, count])
    }

    /// The `seq` of the newest record that an alert was made from or closed by. The recovery of the
    /// password writes its alert itself (21 §5), so that one says nothing about the others.
    ///
    /// It is asked once in each start and reads the whole journal, whose alerts have no index.
    pub fn last_alerted(&self) -> Result<Option<u64>, ReadError> {
        // The alerts of one look stand in the order of their lanes and not in that of the facts.
        let sql = "SELECT max(fact.seq) FROM journal AS alert JOIN journal AS fact \
                   ON fact.event_id = alert.causation_id \
                   WHERE alert.type IN (?1, ?2) AND fact.type <> ?3";
        let (raised, closed) = (EventType::AlertIntentCreated, EventType::AlertClosed);
        let own = EventType::OwnerProfileChanged;
        let kinds = [raised.number(), closed.number(), own.number()];
        let found = self.0.query_row(sql, kinds, |row| row.get(0));
        found.map_err(not_read)
    }

    /// The orders that the owner had settled with the broker and that had not worked again by this
    /// `seq` (08 T-FSM-255). Few trades have one, and only the records of those are read. Each start
    /// asks it once.
    pub fn settled_orders(&self, up_to: u64) -> Result<HashSet<OrderId>, ReadError> {
        let sql = format!(
            "SELECT * FROM ({STORED_ROWS}) WHERE type IN (?1, ?2) AND seq <= ?3 AND correlation_id \
             IN (SELECT correlation_id FROM journal WHERE type = ?1) ORDER BY seq"
        );
        let settled = EventType::OrderResolvedOffPlatform.number();
        let kinds = params![settled, EventType::OrderAcked.number(), up_to];
        let mut orders = HashSet::new();
        for (_, record) in self.records(&sql, kinds)? {
            match record.event {
                Event::OrderResolvedOffPlatform(it) => orders.insert(it.order_id),
                Event::OrderAcked(it) => orders.remove(&it.order_id),
                _ => false,
            };
        }
        Ok(orders)
    }

    pub fn alert(&self, id: EventId) -> Result<Option<StoredAlert>, ReadError> {
        let sql = format!("SELECT {COLUMNS} FROM alert_inbox WHERE alert_id = ?1");
        let found = self.alerts(&sql, [canonical_text(id.as_bytes())])?;
        Ok(found.into_iter().next())
    }

    /// When an alert of this key was raised last. `None`: never.
    pub fn last_raised(&self, key: &str) -> Result<Option<TsNs>, ReadError> {
        let sql = "SELECT max(last_ts) FROM alert_inbox WHERE key = ?1";
        let found = self.0.query_row(sql, [key], |row| row.get(0));
        let found: Option<i64> = found.map_err(not_read)?;
        Ok(found.map(TsNs))
    }

    /// Whether the journal has this record.
    pub fn holds(&self, id: EventId) -> Result<bool, ReadError> {
        let sql = "SELECT count(*) FROM journal WHERE event_id = ?1";
        let found = self.0.query_row(sql, [id.as_bytes()], |row| row.get(0));
        found.map(|count: u32| count > 0).map_err(not_read)
    }

    pub fn alerted_order(&self, order_id: OrderId) -> Result<Option<AlertedOrder>, ReadError> {
        let sql = "SELECT trade_id, role = 'ENTRY', side, exposure_key, qty FROM orders \
                   WHERE order_id = ?1";
        let id = canonical_text(order_id.as_bytes());
        let found = self.0.query_row(sql, [id], |row| {
            let exposure: Option<String> = row.get(3)?;
            let exposure = exposure.map(|key| exposure_of(&key).ok_or_else(|| unreadable(3)));
            Ok(AlertedOrder {
                trade_id: id_of(row, 0, TradeId::from_bytes)?,
                is_entry: row.get(1)?,
                side: word(row, 2)?,
                qty: row.get(4)?,
                exposure: exposure.transpose()?,
            })
        });
        found.optional().map_err(not_read)
    }

    fn alerts(&self, sql: &str, values: impl Params) -> Result<Vec<StoredAlert>, ReadError> {
        let mut query = self.0.prepare(sql).map_err(not_read)?;
        let rows = query.query_map(values, |row| {
            let scope: String = row.get(3)?;
            Ok(StoredAlert {
                alert: AlertIntentCreated {
                    alert_id: id_of(row, 0, EventId::from_bytes)?,
                    key: row.get(1)?,
                    cause: row.get(2)?,
                    scope: scope_of(&scope).ok_or_else(|| unreadable(3))?,
                    severity: word(row, 4)?,
                    text: row.get(5)?,
                    first_ts: TsNs(row.get(6)?),
                    last_ts: TsNs(row.get(7)?),
                    times: row.get(8)?,
                    last_event_id: id_of(row, 9, EventId::from_bytes)?,
                    acknowledged_ts: row.get::<_, Option<i64>>(11)?.map(TsNs),
                },
                closed_ts: row.get::<_, Option<i64>>(10)?.map(TsNs),
            })
        });
        let rows = rows.map_err(not_read)?;
        rows.collect::<rusqlite::Result<_>>().map_err(not_read)
    }
}

fn not_read(error: rusqlite::Error) -> ReadError {
    ReadError(Cause::Alerts(error))
}

fn id_of<T, E>(
    row: &Row<'_>,
    column: usize,
    read: fn([u8; 16]) -> Result<T, E>,
) -> rusqlite::Result<T> {
    let text: String = row.get(column)?;
    let id = bytes_of(&text).and_then(|bytes| read(bytes).ok());
    id.ok_or_else(|| unreadable(column))
}

fn word<T>(row: &Row<'_>, column: usize) -> rusqlite::Result<T>
where
    T: std::str::FromStr<Err: std::error::Error + Send + Sync + 'static>,
{
    super::word(row, column)?.ok_or_else(|| unreadable(column))
}

/// The column holds what no projection writes.
#[derive(Debug)]
struct Unreadable;

impl fmt::Display for Unreadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the value is none that is stored here")
    }
}

impl std::error::Error for Unreadable {}

fn unreadable(column: usize) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(column, Type::Text, Box::new(Unreadable))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projection::testing::{Db, id, trading};
    use intellect_core::event::{AlertAcknowledged, AlertClosed, Event};
    use intellect_core::scope::VenueId;
    use intellect_core::trading_types::{AlertScope, AlertSeverity};

    fn event_id(number: u64) -> EventId {
        EventId::from_bytes(id(number)).unwrap()
    }

    /// An event when `cause` is `None`.
    fn alert(number: u64, severity: AlertSeverity, cause: Option<&str>) -> AlertIntentCreated {
        let fact = event_id(500 + number);
        let at = TsNs(i64::try_from(number).unwrap());
        AlertIntentCreated {
            alert_id: event_id(number),
            key: "broker.disconnected.v1".to_owned(),
            cause: cause.map_or_else(|| canonical_text(fact.as_bytes()), str::to_owned),
            scope: AlertScope::Venue(VenueId::Ibkr),
            severity,
            text: "Words".to_owned(),
            first_ts: at,
            last_ts: at,
            times: 1,
            last_event_id: fact,
            acknowledged_ts: None,
        }
    }

    fn numbers(found: &[StoredAlert]) -> Vec<EventId> {
        found.iter().map(|it| it.alert.alert_id).collect()
    }

    #[test]
    fn an_alert_is_open_while_it_waits_or_its_state_stands() {
        use AlertSeverity::{Critical, Info, Warning};
        let mut db = Db::new();
        let raised = [
            alert(1, Info, None),
            alert(2, Warning, Some("stale")),
            alert(3, Warning, Some("stale")),
            alert(4, Critical, None),
            alert(5, Critical, Some("down")),
            alert(6, Critical, Some("down")),
            alert(7, Info, None),
        ];
        for one in &raised {
            db.apply(Event::AlertIntentCreated(one.clone())).unwrap();
        }
        let closed = |number| {
            let alert_id = event_id(number);
            Event::AlertClosed(AlertClosed { alert_id })
        };
        let seen = |number| {
            let alert_id = event_id(number);
            Event::AlertAcknowledged(AlertAcknowledged { alert_id })
        };
        // 3 is over. 5 is over too, and still waits. 6 is over and seen.
        for event in [closed(3), closed(5), closed(6), seen(6)] {
            db.apply(event).unwrap();
        }
        let reader = Reader(db.db);
        let all = TsNs(i64::MIN);
        let open = reader.open_alerts(TsNs(6)).unwrap();
        let ids = |of: &[u64]| of.iter().map(|it| event_id(*it)).collect::<Vec<_>>();
        assert_eq!(numbers(&open), ids(&[2, 4, 5, 7]));
        assert_eq!(open[0].alert, raised[1]);
        assert_eq!(
            (open[0].closed_ts, open[2].closed_ts),
            (None, Some(TsNs(90)))
        );

        let finished = |since, before, count| {
            let found = reader.finished_alerts(since, before, count).unwrap();
            numbers(&found)
        };
        assert_eq!(finished(all, None, 9), ids(&[7, 6, 3, 1]));
        assert_eq!(finished(all, None, 2), ids(&[7, 6]));
        assert_eq!(finished(all, Some(event_id(6)), 9), ids(&[3, 1]));
        assert_eq!(finished(TsNs(3), None, 9), ids(&[7, 6, 3]));
        assert_eq!(finished(all, Some(event_id(1)), 9), ids(&[]));
    }

    #[test]
    fn an_order_is_found_with_what_an_alert_says_of_it() {
        let reader = Reader(trading::with_order().db);
        let expected = AlertedOrder {
            trade_id: trading::trade_id(),
            is_entry: true,
            side: Side::Buy,
            qty: trading::created().terms.qty.get(),
            exposure: Some(trading::exposure()),
        };
        let found = reader.alerted_order(trading::order_id()).unwrap();
        assert_eq!(found, Some(expected));
        let other = OrderId::from_bytes(*event_id(9_999).as_bytes()).unwrap();
        assert_eq!(reader.alerted_order(other).unwrap(), None);
    }
}
