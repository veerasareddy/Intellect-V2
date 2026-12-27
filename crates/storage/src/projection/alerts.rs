//! The table `alert_inbox`: one row for each alert and not for each repeat (17 §1a).

use super::contradiction;
use intellect_core::contract::{ExposureKey, Holding};
use intellect_core::event::{AlertAcknowledged, AlertClosed, AlertIntentCreated};
use intellect_core::id::{EventId, OrderId, TradeId, canonical_text};
use intellect_core::time::TsNs;
use intellect_core::trading_types::AlertScope;
use rusqlite::{Transaction, params};

/// The record holds the whole row as it is now. An alert that is raised is open.
pub(super) fn raise(tx: &Transaction, alert: &AlertIntentCreated) -> rusqlite::Result<()> {
    let values = params![
        canonical_text(alert.alert_id.as_bytes()),
        alert.key,
        alert.cause,
        scope_text(&alert.scope),
        alert.severity.to_string(),
        alert.text,
        alert.first_ts.0,
        alert.last_ts.0,
        alert.times,
        canonical_text(alert.last_event_id.as_bytes()),
        alert.acknowledged_ts.map(|at| at.0),
    ];
    let sql = "INSERT OR REPLACE INTO alert_inbox \
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, NULL, ?11)";
    tx.execute(sql, values)?;
    Ok(())
}

pub(super) fn close(tx: &Transaction, ts_ns: TsNs, closed: &AlertClosed) -> rusqlite::Result<()> {
    set_time(tx, "closed_ts", ts_ns, &closed.alert_id)
}

pub(super) fn acknowledge(
    tx: &Transaction,
    ts_ns: TsNs,
    seen: &AlertAcknowledged,
) -> rusqlite::Result<()> {
    set_time(tx, "acknowledged_ts", ts_ns, &seen.alert_id)
}

/// A second record of the same kind changes nothing: the first time stands.
fn set_time(
    tx: &Transaction,
    column: &str,
    ts_ns: TsNs,
    alert_id: &EventId,
) -> rusqlite::Result<()> {
    let id = canonical_text(alert_id.as_bytes());
    let sql =
        format!("UPDATE alert_inbox SET {column} = coalesce({column}, ?2) WHERE alert_id = ?1");
    if tx.execute(&sql, params![id, ts_ns.0])? == 0 {
        return Err(contradiction(format!("there is no alert {id}")));
    }
    Ok(())
}

/// The kind of the scope and, where it has one, its id. Each scope has one text.
fn scope_text(scope: &AlertScope) -> String {
    match scope {
        AlertScope::Platform => "platform".to_owned(),
        AlertScope::Trade(id) => format!("trade:{}", canonical_text(id.as_bytes())),
        AlertScope::Order(id) => format!("order:{}", canonical_text(id.as_bytes())),
        AlertScope::Exposure(exposure) => format!("exposure:{}", exposure.full_text()),
        AlertScope::Instrument(instrument) => format!("instrument:{instrument}"),
        AlertScope::Venue(venue) => format!("venue:{venue}"),
        AlertScope::Account(account) => format!("account:{}", account.full_text()),
        AlertScope::Plan(plan, environment) => format!("plan:{plan}:{environment}"),
    }
}

/// The scope of a text that `scope_text` has written.
pub(crate) fn scope_of(text: &str) -> Option<AlertScope> {
    let Some((kind, id)) = text.split_once(':') else {
        return (text == "platform").then_some(AlertScope::Platform);
    };
    Some(match kind {
        "trade" => AlertScope::Trade(TradeId::from_bytes(bytes_of(id)?).ok()?),
        "order" => AlertScope::Order(OrderId::from_bytes(bytes_of(id)?).ok()?),
        "exposure" => AlertScope::Exposure(exposure_of(id)?),
        "instrument" => AlertScope::Instrument(id.parse().ok()?),
        "venue" => AlertScope::Venue(id.parse().ok()?),
        "account" => AlertScope::Account(id.parse().ok()?),
        "plan" => {
            let (plan, environment) = id.split_once(':')?;
            AlertScope::Plan(plan.parse().ok()?, environment.parse().ok()?)
        }
        _ => return None,
    })
}

/// The three parts of the account, and then what is held.
pub(crate) fn exposure_of(text: &str) -> Option<ExposureKey> {
    let (end, _) = text.match_indices(':').nth(2)?;
    let (account, holding) = text.split_at_checked(end)?;
    let holding = holding.strip_prefix(':')?;
    let holding = match holding.strip_prefix("STK:") {
        Some(underlying) => Holding::DeliveredStock(underlying.parse().ok()?),
        None => Holding::Contract(holding.parse().ok()?),
    };
    let account = account.parse().ok()?;
    Some(ExposureKey { account, holding })
}

/// The bytes of a text that `canonical_text` has written.
pub(crate) fn bytes_of(text: &str) -> Option<[u8; 16]> {
    let mut digits = text.bytes().filter(|byte| *byte != b'-');
    let mut digit = || char::from(digits.next()?).to_digit(16);
    let mut bytes = [0; 16];
    for byte in &mut bytes {
        *byte = u8::try_from(digit()? * 16 + digit()?).ok()?;
    }
    (canonical_text(&bytes) == text).then_some(bytes)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::projection::testing::{Db, id};
    use intellect_core::enums::{Environment, WealthPlan};
    use intellect_core::event::Event;
    use intellect_core::scope::{InstrumentId, UnderlyingId, VenueId};
    use intellect_core::trading_types::AlertSeverity;

    fn event_id(number: u64) -> EventId {
        EventId::from_bytes(id(number)).unwrap()
    }

    fn alert(number: u64) -> AlertIntentCreated {
        AlertIntentCreated {
            alert_id: event_id(number),
            key: format!("key-{number}"),
            cause: "price_stream_silent".to_owned(),
            scope: AlertScope::Venue(VenueId::Ibkr),
            severity: AlertSeverity::Warning,
            text: "No price for 10 s".to_owned(),
            first_ts: TsNs(7),
            last_ts: TsNs(8),
            times: 1,
            last_event_id: event_id(500 + number),
            acknowledged_ts: None,
        }
    }

    fn close(number: u64) -> Event {
        let alert_id = event_id(number);
        Event::AlertClosed(AlertClosed { alert_id })
    }

    fn acknowledge(number: u64) -> Event {
        let alert_id = event_id(number);
        Event::AlertAcknowledged(AlertAcknowledged { alert_id })
    }

    pub fn examples() -> Vec<Event> {
        vec![Event::AlertIntentCreated(alert(1)), close(1)]
    }

    #[test]
    fn an_alert_is_one_row_that_is_raised_closed_and_seen() {
        let mut db = Db::new();
        db.apply(Event::AlertIntentCreated(alert(1))).unwrap();
        db.apply(Event::AlertIntentCreated(alert(2))).unwrap();
        let row = |number: u64, more: &str| {
            let id = format!("019b76da-a87b-7f5a-875c-{number:012x}");
            format!("'{id}' 'key-{number}' 'price_stream_silent' 'venue:ibkr' {more}")
        };
        let other = row(
            2,
            "'WARNING' 'No price for 10 s' 7 8 1 '019b76da-a87b-7f5a-875c-0000000001f6' NULL NULL",
        );
        let first = "'WARNING' 'No price for 10 s' 7 8 1 '019b76da-a87b-7f5a-875c-0000000001f5'";
        let rows = |more: &str| [row(1, &format!("{first} {more}")), other.clone()];
        assert_eq!(db.rows("alert_inbox"), rows("NULL NULL"));

        // The times are those of the records, and the first one stands.
        db.apply(close(1)).unwrap();
        assert_eq!(db.rows("alert_inbox"), rows("30 NULL"));
        db.apply(acknowledge(1)).unwrap();
        db.apply(close(1)).unwrap();
        db.apply(acknowledge(1)).unwrap();
        assert_eq!(db.rows("alert_inbox"), rows("30 40"));

        // Raised again it is open, and it waits for the owner unless the record says otherwise.
        let again = |acknowledged_ts| AlertIntentCreated {
            key: "other".to_owned(),
            cause: "order_unknown".to_owned(),
            scope: AlertScope::Platform,
            severity: AlertSeverity::Critical,
            text: "Still none".to_owned(),
            first_ts: TsNs(70),
            last_ts: TsNs(80),
            times: 2,
            last_event_id: event_id(700),
            acknowledged_ts,
            ..alert(1)
        };
        for (acknowledged_ts, shown) in [(None, "NULL"), (Some(TsNs(75)), "75")] {
            let raised = Event::AlertIntentCreated(again(acknowledged_ts));
            db.apply(raised).unwrap();
            let id = "019b76da-a87b-7f5a-875c-000000000001";
            let last = "019b76da-a87b-7f5a-875c-0000000002bc";
            let row = format!(
                "'{id}' 'other' 'order_unknown' 'platform' 'CRITICAL' 'Still none' 70 80 2 \
                 '{last}' NULL {shown}"
            );
            assert_eq!(db.rows("alert_inbox"), [row, other.clone()]);
        }
    }

    #[test]
    fn a_record_of_an_alert_that_is_not_there_is_an_error() {
        let mut db = Db::new();
        db.apply(Event::AlertIntentCreated(alert(1))).unwrap();
        for event in [close(2), acknowledge(2)] {
            let message = db.refused(event, &["alert_inbox"]);
            assert_eq!(
                message,
                "there is no alert 019b76da-a87b-7f5a-875c-000000000002"
            );
        }
    }

    #[test]
    fn each_scope_has_a_text_of_its_own() {
        let account = "ibkr:paper:DU1234567";
        let exposure = |holding| {
            AlertScope::Exposure(ExposureKey {
                account: account.parse().unwrap(),
                holding,
            })
        };
        let contract = "SPXW:SPX:20261112:5900:C".parse().unwrap();
        let uuid = "019b76da-a87b-7f5a-875c-000000000003";
        for (scope, text) in [
            (AlertScope::Platform, "platform".to_owned()),
            (
                AlertScope::Trade(TradeId::from_bytes(id(3)).unwrap()),
                format!("trade:{uuid}"),
            ),
            (
                AlertScope::Order(OrderId::from_bytes(id(3)).unwrap()),
                format!("order:{uuid}"),
            ),
            (
                exposure(Holding::Contract(contract)),
                format!("exposure:{account}:SPXW:SPX:20261112:5900:C"),
            ),
            (
                exposure(Holding::DeliveredStock(UnderlyingId::Spy)),
                format!("exposure:{account}:STK:SPY"),
            ),
            (
                AlertScope::Instrument(InstrumentId::Vix),
                "instrument:VIX".to_owned(),
            ),
            (
                AlertScope::Venue(VenueId::Tastytrade),
                "venue:tastytrade".to_owned(),
            ),
            (
                AlertScope::Account(account.parse().unwrap()),
                format!("account:{account}"),
            ),
            (
                AlertScope::Plan(WealthPlan::Wm235k, Environment::Live),
                "plan:WM235K:live".to_owned(),
            ),
        ] {
            assert_eq!(scope_text(&scope), text);
            assert_eq!(scope_of(&text), Some(scope));
            for wrong in [format!("{text}:"), format!("x{text}")] {
                assert_eq!(scope_of(&wrong), None, "{wrong}");
            }
        }
        assert_eq!(scope_of("exposure:ibkr:paper:DU1234567"), None);
        assert_eq!(scope_of(&format!("trade:{}", uuid.to_uppercase())), None);
    }
}
