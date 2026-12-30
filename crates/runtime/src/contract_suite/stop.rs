//! The planned stop: `system.shutdown`, `system.restart`, `system.answer_stop` and the topic `system`.
//! The suite runs at any time of the day, and while the market is open the engine asks first (19 §4).
//! So every case that ends the engine takes both answers.

use super::{
    Failure, PASSWORD, Page, Transport, accepted, command, different, is_event, is_invalid_shape,
    is_not_logged_in, is_one_of, is_text, list, numbered, part, same, subscribe, unknown,
};
use serde_json::{Value, json};

const RESTART: &str = "system.restart";
const SHUTDOWN: &str = "system.shutdown";
const ANSWER: &str = "system.answer_stop";

/// The token of the list, `None` when the engine does not ask. Nothing is open in this build. A Quit
/// or a restart on an engine that has played no session comes before the end of the start, so its
/// list says that the state is not known (19 §4); a LOAD does not wait for the start.
fn token(found: &Value, is_known: bool) -> Result<Option<String>, Failure> {
    if part(found, "/reason_code").is_null() {
        return Ok(None);
    }
    let token = is_text(part(found, "/evidence/token"))?;
    let message = "When Intellect closes, it no longer watches your positions, and only what rests \
                   at the broker stays. Check the list of what is open, then confirm, or let \
                   Intellect run on";
    let evidence = json!({
        "token": token, "in_session_window": true, "state_known": is_known, "positions": [],
        "orders": [], "venues_not_ready": [], "halt": null, "fees_not_final": 0,
    });
    // Its lists can be empty, which the check of the other refusals takes for a fault. That these
    // are the fields of its schema is a test of `reason.rs`.
    let code = "STOP_NEEDS_CONFIRMATION";
    let expected = json!({"reason_code": code, "message": message, "evidence": evidence});
    same(found, expected)?;
    Ok(Some(token.to_owned()))
}

impl<T: Transport> Page<T> {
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
        let found = self.request(operation, command(n, body.clone()))?;
        let Some(first) = token(&found, is_known)? else {
            return same(&found, accepted(n));
        };
        let found = self.request(operation, command(n + 1_000, with("none")))?;
        let second = token(&found, is_known)?.filter(|second| *second != first);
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
