//! The planned stop: `system.shutdown`, `system.restart`, `system.answer_stop` and the topic `system`.
//! The suite runs at any time of the day, and while the market is open the engine asks first (19 §4).
//! So every case that ends the engine takes both answers.

use super::{
    Failure, PASSWORD, Page, Transport, accepted, command, different, is_event, is_invalid_shape,
    is_not_logged_in, is_one_of, is_text, list, numbered, part, same, subscribe, unknown,
};
use intellect_core::time::TsNs;
use market::registry::{self, Registry};
use serde_json::{Value, json};

const RESTART: &str = "system.restart";
const SHUTDOWN: &str = "system.shutdown";
const ANSWER: &str = "system.answer_stop";
const SECOND_NS: i64 = 1_000_000_000;
const MINUTE_NS: i64 = 60 * SECOND_NS;

/// Whether a stop at `now` lies in its window (REQ-API-007, 19 §4): from 45 minutes before the
/// earliest regular open of the day to 15 minutes after the latest close, on the shipped calendars.
/// A day that a calendar does not hold counts as inside. The suite reads it on its own, from the
/// calendars and the time that the engine shows.
fn is_in_window(registry: &Registry, now: TsNs) -> bool {
    let mut hours: Option<(i64, i64)> = None;
    for id in Registry::INSTRUMENTS {
        let date = registry::date(registry.zone(id), now);
        match registry.sessions(id).find(|it| Some(it.date) == date) {
            Some(session) => {
                let (open, close) = (session.regular.open.0, session.regular.close.0);
                let (first, last) = hours.unwrap_or((open, close));
                hours = Some((first.min(open), last.max(close)));
            }
            None if registry.session(id, now).is_ok() => {}
            None => return true,
        }
    }
    hours.is_some_and(|(open, close)| {
        open.saturating_sub(45 * MINUTE_NS) <= now.0 && now.0 < close.saturating_add(15 * MINUTE_NS)
    })
}

/// The token of the list, `None` when the engine does not ask. Nothing is open in this build. A Quit
/// or a restart on an engine that has played no session comes before the end of the start, so its
/// list says that the state is not known (19 §4); a LOAD does not wait for the start. So the engine
/// asks outside the window of a stop too, and its list says where the time of the day stands.
fn token(found: &Value, is_known: bool, window: Window) -> Result<Option<String>, Failure> {
    if part(found, "/reason_code").is_null() {
        return Ok(None);
    }
    let token = is_text(part(found, "/evidence/token"))?;
    let (before, after) = window;
    let in_window = if *part(found, "/evidence/in_session_window") == after {
        after
    } else {
        before
    };
    let message = "When Intellect closes, it no longer watches your positions, and only what rests \
                   at the broker stays. Check the list of what is open, then confirm, or let \
                   Intellect run on";
    let evidence = json!({
        "token": token, "in_session_window": in_window, "state_known": is_known, "positions": [],
        "orders": [], "venues_not_ready": [], "halt": null, "fees_not_final": 0,
    });
    // Its lists can be empty, which the check of the other refusals takes for a fault. That these
    // are the fields of its schema is a test of `reason.rs`.
    let code = "STOP_NEEDS_CONFIRMATION";
    let expected = json!({"reason_code": code, "message": message, "evidence": evidence});
    same(found, expected)?;
    Ok(Some(token.to_owned()))
}

/// Whether the time of the engine lies in the window of a stop (19 §4) just before and just after
/// an answer, on the shipped calendars. The suite runs at any time of the day, and while a session is
/// played the engine reads its clock instead of the computer's; at the edge of the window the answer
/// may say either.
type Window = (bool, bool);

/// The moment of a time as the engine shows it, on the clocks of New York in whole seconds with
/// their offset: `2027-03-10T08:30:15-05:00`.
fn moment(shown: &str) -> Option<TsNs> {
    let (date, time) = shown.split_once('T')?;
    let date = date.replace('-', "").parse().ok()?;
    let utc = "Etc/UTC".parse().ok()?;
    let at = registry::instant(&utc, date, time.get(..5)?.parse().ok()?)?;
    let number = |from: usize| time.get(from..from + 2)?.parse::<i64>().ok();
    let offset = (number(9)? * 60 + number(12)?) * MINUTE_NS;
    let offset = match time.get(8..9)? {
        "+" => offset,
        "-" => -offset,
        _ => return None,
    };
    Some(TsNs(at.0 + number(6)? * SECOND_NS - offset))
}

impl<T: Transport> Page<T> {
    /// The time of the engine, from its status: while a session is played, that of the session.
    fn engine_time(&mut self) -> Result<TsNs, Failure> {
        let status = self.request("system.status", json!({}))?;
        let now = part(&status, "/sessions/now");
        let at = now.as_str().and_then(moment);
        at.ok_or_else(|| different("a time in New York", now))
    }

    /// The answer to a command that ends the engine, and the window around it. Only an engine that
    /// asks is still there to show its time after the answer.
    fn timed(&mut self, operation: &str, request: Value) -> Result<(Value, Window), Failure> {
        let registry = Registry::shipped()
            .map_err(|error| different("the shipped calendars", &error.to_string().into()))?;
        let before = is_in_window(&registry, self.engine_time()?);
        let found = self.request(operation, request)?;
        let after = if part(&found, "/reason_code").is_null() {
            before
        } else {
            is_in_window(&registry, self.engine_time()?)
        };
        Ok((found, (before, after)))
    }

    /// A command that ends the engine, confirmed when the engine asks. A token that is none of its
    /// own makes it ask again, and only the new one holds then.
    pub(super) fn confirmed(
        &mut self,
        operation: &str,
        n: u32,
        body: Value,
    ) -> Result<(), Failure> {
        let with = |token: &str| {
            let mut body = body.clone();
            if let Some(body) = body.as_object_mut() {
                body.insert("token".to_owned(), token.into());
            }
            body
        };
        let is_known = operation == "player.control";
        let (found, window) = self.timed(operation, command(n, body.clone()))?;
        let Some(first) = token(&found, is_known, window)? else {
            return same(&found, accepted(n));
        };
        let (found, window) = self.timed(operation, command(n + 1_000, with("none")))?;
        let second = token(&found, is_known, window)?.filter(|second| *second != first);
        let second = second.ok_or_else(|| different("a new token", &found))?;
        let found = self.request(operation, command(n + 2_000, with(&second)))?;
        same(&found, accepted(n + 2_000))
    }
}

pub fn t_api_007_system_restart<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-007")?;
    for body in [json!({"token": 1}), json!({"more": 1})] {
        is_invalid_shape(&page.request(RESTART, command(1, body))?, "body")?;
    }
    page.change(2, 15)?;
    page.confirmed(RESTART, 4, json!({}))?;

    // The engine that answers now is another one, and it has what the owner had.
    page.is_locked()?;
    let restart = page.request(RESTART, command(5, json!({})))?;
    is_not_logged_in(&restart, RESTART)?;
    page.login(6, PASSWORD)?;
    page.section_is(2, 15)
}

pub fn t_api_008_system_shutdown<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-008")?;
    for body in [json!({"token": 1}), json!({"more": 1})] {
        is_invalid_shape(&page.request(SHUTDOWN, command(1, body))?, "body")?;
    }
    page.logout(2)?;
    let shutdown = page.request(SHUTDOWN, command(3, json!({})))?;
    is_not_logged_in(&shutdown, SHUTDOWN)?;
    page.login(4, PASSWORD)?;
    page.confirmed(SHUTDOWN, 5, json!({}))?;
    match page.request("system.version", json!({})) {
        Err(Failure::Transport(_)) => Ok(()),
        answer => Err(different("no answer", &answer?)),
    }
}

/// Before there is an owner nothing can be open, so nobody has to sign in for it, and nobody is
/// asked (19 §4).
pub fn t_api_008_a_quit_before_the_owner_exists<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::start("t-api-008-first")?;
    let restart = page.request(RESTART, command(1, json!({})))?;
    is_not_logged_in(&restart, RESTART)?;
    let shutdown = page.request(SHUTDOWN, command(2, json!({})))?;
    same(&shutdown, accepted(2))?;
    match page.request("system.version", json!({})) {
        Err(Failure::Transport(_)) => Ok(()),
        answer => Err(different("no answer", &answer?)),
    }
}

pub fn t_api_169_system_answer_stop<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-169")?;
    for body in [
        json!({}),
        json!({"answer": "QUIT"}),
        json!({"answer": "QUIT_ANYWAY"}),
        json!({"answer": "KEEP_RUNNING", "token": "none"}),
    ] {
        is_invalid_shape(&page.request(ANSWER, command(1, body))?, "body")?;
    }
    // No stop runs.
    for (n, body) in (2..).zip([
        json!({"answer": "KEEP_RUNNING"}),
        json!({"answer": "QUIT_ANYWAY", "token": "none"}),
    ]) {
        let found = page.request(ANSWER, command(n, body))?;
        same(&found, unknown("stop", "PLANNED_STOP"))?;
    }
    Ok(())
}

pub fn t_api_143_topic_system<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-143")?;
    page.done(subscribe(&["system"]))?;
    let (seq, data) = numbered(&page.next_event()?, "system", "snapshot")?;
    let sessions = part(&data, "/sessions");
    let expected = json!({"platform_mode": "RECONCILING", "sessions": sessions, "stop": null});
    same(&data, expected)?;
    // The time of the computer, on the clocks of New York.
    let now = part(sessions, "/now");
    if !["-05:00", "-04:00"]
        .iter()
        .any(|zone| now.as_str().is_some_and(|it| it.ends_with(zone)))
    {
        return Err(different("a time in New York", now));
    }
    for session in list(part(sessions, "/instruments"))? {
        is_one_of(part(session, "/id"), &["SPX", "SPY", "QQQ", "VIX"])?;
        is_one_of(part(session, "/state"), &["OPEN", "CLOSED", "UNKNOWN"])?;
    }
    page.done(json!({"op": "resync", "topic": "system"}))?;
    let again = page.next_event()?;
    let sessions = part(&again, "/data/sessions");
    let expected = json!({"platform_mode": "RECONCILING", "sessions": sessions, "stop": null});
    is_event(&again, "system", "snapshot", seq, expected)?;
    page.done(json!({"op": "unsubscribe", "topics": ["system"]}))?;
    page.is_not_subscribed("system")
}
