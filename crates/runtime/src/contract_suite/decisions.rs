//! The operations on the scanners, the signals and the decisions (19 §4, §5), on an engine that has
//! heard no signal. What they say of a signal is tested on a played day in `player/tests/trades`.

use super::trades::{NOBODY, is_not_there, is_silent};
use super::{Failure, Page, Transport, is_invalid_shape, is_not_logged_in, same, unknown};
use serde_json::{Value, json};

/// The answer without a signal, for each of these requests, and nothing for a locked app.
fn is_empty<T: Transport>(
    test: &str,
    operation: &str,
    list: &str,
    requests: &[Value],
) -> Result<(), Failure> {
    let mut page = Page::<T>::open(test)?;
    for request in requests {
        let answer = page.request(operation, request.clone())?;
        same(&answer, json!({list: [], "more": false}))?;
    }
    for (limit, field) in [
        (json!(0), "limit"),
        (json!(201), "limit"),
        (json!("7"), "request"),
        (json!(null), "request"),
    ] {
        let wrong = json!({"limit": limit});
        is_invalid_shape(&page.request(operation, wrong)?, field)?;
    }
    page.logout(1)?;
    let request = json!({"limit": 1});
    is_not_logged_in(&page.request(operation, request)?, operation)
}

pub fn t_api_054_scanners_list<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-054")?;
    let answer = page.request("scanners.list", json!({}))?;
    same(&answer, json!({"scanners": []}))?;
    let wrong = json!({"more": 1});
    is_invalid_shape(&page.request("scanners.list", wrong)?, "request")?;
    page.logout(1)?;
    is_not_logged_in(&page.request("scanners.list", json!({}))?, "scanners.list")
}

pub fn t_api_129_signals_tape<T: Transport>() -> Result<(), Failure> {
    let requests = [json!({"limit": 1}), json!({"limit": 200})];
    is_empty::<T>("t-api-129", "signals.tape", "signals", &requests)
}

pub fn t_api_055_decisions_list<T: Transport>() -> Result<(), Failure> {
    let every = json!({
        "instrument": "SPX", "outcome": "NO_TRADE", "before": NOBODY, "limit": 200,
    });
    let requests = [json!({"limit": 1}), every];
    is_empty::<T>("t-api-055", "decisions.list", "decisions", &requests)?;
    let mut page = Page::<T>::open("t-api-055-instrument")?;
    let request = json!({"instrument": "ES", "limit": 1});
    let answer = page.request("decisions.list", request)?;
    same(&answer, unknown("instrument", "ES"))
}

pub fn t_api_056_decisions_get<T: Transport>() -> Result<(), Failure> {
    is_not_there::<T>("t-api-056", "decisions.get", ["decision_id", "decision"])
}

pub fn t_api_158_topic_decisions<T: Transport>() -> Result<(), Failure> {
    is_silent::<T>(
        "t-api-158",
        "decisions",
        json!({"decisions": [], "more": false}),
    )
}

pub fn t_api_159_topic_scanners<T: Transport>() -> Result<(), Failure> {
    is_silent::<T>("t-api-159", "scanners", json!({"scanners": []}))
}
