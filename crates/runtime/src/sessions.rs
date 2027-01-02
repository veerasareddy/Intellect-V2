//! The regular sessions as the pages see them (19 §4), and the window around them in which a stop
//! asks for a confirmation (REQ-API-007). Both come from the calendar of each instrument alone, so an
//! early close moves them.

use api::types::system::{InstrumentSession, MarketSessions, SessionReason, SessionState};
use api::types::text::Text;
use intellect_core::calendar::Session;
use intellect_core::scope::InstrumentId;
use intellect_core::time::TsNs;
use market::registry::{self, Registry};

const MINUTE_NS: i64 = 60 * 1_000_000_000;
const BEFORE_THE_OPEN: i64 = 45 * MINUTE_NS;
const AFTER_THE_CLOSE: i64 = 15 * MINUTE_NS;

/// Whether a stop at this moment lies between 45 minutes before the earliest open and 15 minutes
/// after the latest close. A day that a calendar does not hold can have a session, so it counts as
/// inside.
pub(crate) fn is_in_window(registry: &Registry, now: TsNs) -> bool {
    let of_today = Registry::INSTRUMENTS.map(|id| today(registry, id, now));
    let mut hours: Option<(i64, i64)> = None;
    for day in of_today {
        match day {
            Day::Unknown => return true,
            Day::Without => {}
            Day::With(session) => {
                let (open, close) = (session.regular.open.0, session.regular.close.0);
                let (first, last) = hours.unwrap_or((open, close));
                hours = Some((first.min(open), last.max(close)));
            }
        }
    }
    hours.is_some_and(|(open, close)| {
        open.saturating_sub(BEFORE_THE_OPEN) <= now.0
            && now.0 < close.saturating_add(AFTER_THE_CLOSE)
    })
}

pub(crate) fn market_sessions(registry: &Registry, now: TsNs) -> MarketSessions {
    let session = |id| instrument_session(registry, id, now);
    MarketSessions {
        now: shown(registry, now),
        instruments: Registry::INSTRUMENTS.map(session).into(),
    }
}

/// On the clocks of New York, as every time of the platform itself.
pub(crate) fn shown(registry: &Registry, at: TsNs) -> String {
    registry.local_time(InstrumentId::Spy, at)
}

/// What the calendar of an instrument has on the date that its market has now.
enum Day<'a> {
    /// It does not hold this date.
    Unknown,
    Without,
    With(&'a Session),
}

fn today(registry: &Registry, id: InstrumentId, now: TsNs) -> Day<'_> {
    let date = registry::date(registry.zone(id), now);
    let session = registry.sessions(id).find(|it| Some(it.date) == date);
    match session {
        Some(session) => Day::With(session),
        // It knows a next one, so it holds this date and says that there is none.
        None if registry.session(id, now).is_ok() => Day::Without,
        None => Day::Unknown,
    }
}

fn instrument_session(registry: &Registry, id: InstrumentId, now: TsNs) -> InstrumentSession {
    let mut session = InstrumentSession {
        id: Text(id),
        state: SessionState::Closed,
        reason: None,
        open: None,
        close: None,
        next_open: None,
    };
    let mut later = registry.sessions(id);
    let next = later.find(|it| now.0 < it.regular.open.0);
    session.next_open = next.map(|it| shown(registry, it.regular.open));
    match today(registry, id, now) {
        Day::Unknown => session.state = SessionState::Unknown,
        Day::Without => {
            let is_weekend = registry::is_weekend(registry.zone(id), now);
            session.reason = Some(match is_weekend {
                Some(true) => SessionReason::Weekend,
                _ => SessionReason::Holiday,
            });
        }
        Day::With(today) => {
            let hours = today.regular;
            session.open = Some(shown(registry, hours.open));
            session.close = Some(shown(registry, hours.close));
            let (has_begun, is_over) = (hours.open.0 <= now.0, hours.close.0 <= now.0);
            if has_begun && !is_over {
                session.state = SessionState::Open;
            }
            session.reason = if has_begun && closes_early(registry, id, today) {
                Some(SessionReason::EarlyClose)
            } else if has_begun && !is_over {
                None
            } else {
                Some(SessionReason::OutsideHours)
            };
        }
    }
    session
}

/// A day that is shorter than the others.
fn closes_early(registry: &Registry, id: InstrumentId, session: &Session) -> bool {
    let length = |it: &Session| it.regular.close.0.saturating_sub(it.regular.open.0);
    let longest = registry.sessions(id).map(length).max();
    longest.is_some_and(|longest| length(session) < longest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json, to_value};

    /// The moment of a text such as `2026-11-27T13:05`, which is a time in New York in winter.
    fn at(text: &str) -> TsNs {
        let (date, time) = text.split_once('T').unwrap();
        let zone = "America/New_York".parse().unwrap();
        let date = date.replace('-', "").parse().unwrap();
        registry::instant(&zone, date, time.parse().unwrap()).unwrap()
    }

    fn is_inside(text: &str) -> bool {
        is_in_window(&Registry::shipped().unwrap(), at(text))
    }

    /// The word of each instrument, when all have the same.
    fn session(text: &str) -> Value {
        let sessions = market_sessions(&Registry::shipped().unwrap(), at(text));
        assert_eq!(sessions.now, format!("{text}:00-05:00"));
        let mut all = sessions.instruments.into_iter().map(|it| {
            let mut session = to_value(it).unwrap();
            let id = session.as_object_mut().unwrap().remove("id").unwrap();
            (id, session)
        });
        let (first, session) = all.next().unwrap();
        let mut ids = vec![first];
        for (id, other) in all {
            assert_eq!(other, session, "{id}");
            ids.push(id);
        }
        assert_eq!(ids, ["SPX", "SPY", "QQQ", "VIX"]);
        session
    }

    #[test]
    fn t_apireq_007_the_window_of_a_stop_follows_the_calendar() {
        for (moment, inside) in [
            ("2026-11-24T08:44", false),
            ("2026-11-24T08:45", true),
            ("2026-11-24T12:00", true),
            ("2026-11-24T16:14", true),
            ("2026-11-24T16:15", false),
            // The day after Thanksgiving ends at 13:00.
            ("2026-11-27T08:45", true),
            ("2026-11-27T13:14", true),
            ("2026-11-27T13:15", false),
            ("2026-11-27T16:00", false),
            // Thanksgiving and a Saturday.
            ("2026-11-26T12:00", false),
            ("2026-11-28T12:00", false),
            // No calendar holds these days, so nobody knows.
            ("2019-11-27T12:00", true),
            ("2040-01-07T03:00", true),
        ] {
            assert_eq!(is_inside(moment), inside, "{moment}");
        }
    }

    /// Scenario 40: on the day before Christmas, which ends at 13:00, the window of the stop
    /// confirmation ends 15 minutes after that, and not at the time of a normal day.
    #[test]
    fn scenario_40_the_window_of_a_stop_moves_with_an_early_close() {
        for (moment, inside) in [
            ("2026-12-24T08:44", false),
            ("2026-12-24T08:45", true),
            ("2026-12-24T13:14", true),
            ("2026-12-24T13:15", false),
            ("2026-12-24T16:14", false),
        ] {
            assert_eq!(is_inside(moment), inside, "{moment}");
        }
    }

    #[test]
    fn t_api_143_the_sessions_say_what_the_calendar_says() {
        let day = |state, reason, open, close, next: &str| {
            let hour = |time: Value, day: &str| match time.as_str() {
                Some(time) => json!(format!("{day}T{time}:00-05:00")),
                None => Value::Null,
            };
            let (date, next) = next.split_once(' ').unwrap();
            json!({
                "state": state, "reason": reason,
                "open": hour(open, date), "close": hour(close, date),
                "next_open": format!("{next}T09:30:00-05:00"),
            })
        };
        let (none, open, close) = (Value::Null, json!("09:30"), json!("16:00"));
        let whole = |state, reason, next| day(state, reason, open.clone(), close.clone(), next);
        let without = |reason, next| day("CLOSED", reason, none.clone(), none.clone(), next);
        let early = |state, reason, next| day(state, reason, open.clone(), json!("13:00"), next);

        let (outside, early_close) = (json!("OUTSIDE_HOURS"), json!("EARLY_CLOSE"));
        for (moment, expected) in [
            (
                "2026-11-24T09:29",
                whole("CLOSED", outside.clone(), "2026-11-24 2026-11-24"),
            ),
            (
                "2026-11-24T09:30",
                whole("OPEN", none.clone(), "2026-11-24 2026-11-25"),
            ),
            (
                "2026-11-24T16:00",
                whole("CLOSED", outside.clone(), "2026-11-24 2026-11-25"),
            ),
            (
                "2026-11-26T12:00",
                without(json!("HOLIDAY"), "2026-11-26 2026-11-27"),
            ),
            (
                "2026-11-28T12:00",
                without(json!("WEEKEND"), "2026-11-28 2026-11-30"),
            ),
            (
                "2026-11-27T09:29",
                early("CLOSED", outside.clone(), "2026-11-27 2026-11-27"),
            ),
            (
                "2026-11-27T09:30",
                early("OPEN", early_close.clone(), "2026-11-27 2026-11-30"),
            ),
            (
                "2026-11-27T13:05",
                early("CLOSED", early_close, "2026-11-27 2026-11-30"),
            ),
        ] {
            assert_eq!(session(moment), expected, "{moment}");
        }
        let unknown = json!({
            "state": "UNKNOWN", "reason": null, "open": null, "close": null, "next_open": null,
        });
        assert_eq!(session("2040-01-07T03:00"), unknown);
    }
}
