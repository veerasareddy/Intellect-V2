//! The commands of the owner on positions and unclear orders (19 §4), on an engine that has neither.
//! What they do to a trade is tested on a played day in `player/tests/trades/commanded.rs`.

use super::trades::NOBODY;
use super::{
    Failure, PASSWORD, Page, Transport, accepted, command, is_invalid_shape, is_not_logged_in,
    is_wrong_entry, needs_password, part, same, unknown,
};
use serde_json::{Value, json};

/// It names something that is not there. The same key is told so again, and another shape is none.
pub(super) fn is_not_there<T: Transport>(
    [test, operation]: [&str; 2],
    right: &[Value],
    [kind, id]: [&str; 2],
    wrong: &[(Value, &str)],
) -> Result<(), Failure> {
    let mut page = Page::<T>::open(test)?;
    for (n, body) in (1..).zip(right) {
        for _ in 0..2 {
            let found = page.request(operation, command(n, body.clone()))?;
            same(&found, unknown(kind, id))?;
        }
    }
    for (n, (body, field)) in (100..).zip(wrong) {
        let found = page.request(operation, command(n, body.clone()))?;
        is_invalid_shape(&found, field)?;
    }
    page.logout(200)?;
    let right = right.first().cloned().unwrap_or_default();
    let found = page.request(operation, command(201, right))?;
    is_not_logged_in(&found, operation)
}

pub fn t_api_038_positions_limit_exit<T: Transport>() -> Result<(), Failure> {
    let at = |price: Value| json!({"trade_id": NOBODY, "price": price});
    is_not_there::<T>(
        ["t-api-038", "positions.limit_exit"],
        &[
            at(json!({"limit_px": "4.10"})),
            at(json!({"over_cost_pct": "0.25"})),
        ],
        ["position", NOBODY],
        &[
            (at(json!({"limit_px": 4.1})), "body"),
            (
                at(json!({"limit_px": "4.10", "over_cost_pct": "0.25"})),
                "body",
            ),
            (at(json!({})), "body"),
            (at(Value::Null), "body"),
            (
                json!({"trade_id": "1", "price": {"limit_px": "4.10"}}),
                "body",
            ),
        ],
    )
}

pub fn t_api_039_positions_flatten<T: Transport>() -> Result<(), Failure> {
    is_not_there::<T>(
        ["t-api-039", "positions.flatten"],
        &[
            json!({"trade_id": NOBODY}),
            json!({"trade_id": NOBODY, "position_unconfirmed": true}),
        ],
        ["position", NOBODY],
        &[
            (json!({}), "body"),
            (
                json!({"trade_id": NOBODY, "position_unconfirmed": 1}),
                "body",
            ),
            (json!({"trade_id": NOBODY, "qty": "1"}), "body"),
        ],
    )
}

/// Nothing is held, so there is nothing to sell and nothing that is left out.
pub fn t_api_040_positions_flatten_all<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-040")?;
    let operation = "positions.flatten_all";
    let mut nothing = accepted(1);
    if let Some(answer) = nothing.as_object_mut() {
        answer.insert("left_out".to_owned(), json!([]));
    }
    for _ in 0..2 {
        let found = page.request(operation, command(1, json!({})))?;
        same(&found, nothing.clone())?;
    }
    let named = json!({"position_unconfirmed": [NOBODY]});
    let found = page.request(operation, command(2, named))?;
    same(part(&found, "/left_out"), json!([]))?;
    for (n, wrong) in (3..).zip([
        json!({"position_unconfirmed": true}),
        json!({"trade_id": NOBODY}),
    ]) {
        is_invalid_shape(&page.request(operation, command(n, wrong))?, "body")?;
    }
    page.logout(5)?;
    let found = page.request(operation, command(6, json!({})))?;
    is_not_logged_in(&found, operation)
}

pub fn t_api_041_positions_set_policy<T: Transport>() -> Result<(), Failure> {
    let policy = |policy: &str| json!({"policy": policy, "trade_id": NOBODY});
    is_not_there::<T>(
        ["t-api-041", "positions.set_policy"],
        &[
            policy("SYSTEM_MANAGED"),
            policy("PROTECTION_ONLY"),
            json!({"policy": "USER_MANAGED", "trade_id": NOBODY, "target_on": true}),
        ],
        ["position", NOBODY],
        &[
            // Nobody but the engine sets it (13 §6).
            (policy("UNRESOLVED"), "body"),
            (policy("USER_MANAGED"), "body"),
            (json!({"trade_id": NOBODY}), "body"),
        ],
    )
}

pub fn t_api_168_positions_assign_execution<T: Transport>() -> Result<(), Failure> {
    let of = |key: &str| json!({"exec_key": key, "trade_id": NOBODY});
    is_not_there::<T>(
        ["t-api-168", "positions.assign_execution"],
        &[of("sim:paper:RUN1:E1:1")],
        ["sale", "E1"],
        &[(of("E1"), "body"), (json!({"trade_id": NOBODY}), "body")],
    )
}

/// It asks for the password anew, and for the worst case that the page shows.
pub fn t_api_094_orders_owner_resolution<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-094")?;
    let operation = "orders.owner_resolution";
    let body = |kind: &str, password: Option<&str>, text: &str| {
        let reauth = password.map(|password| json!({"password": password}));
        let mut body =
            json!({"kind": kind, "order_id": NOBODY, "reauth": reauth, "ack_text": text});
        if kind == "OFF_PLATFORM_RESOLVED"
            && let Some(fields) = body.as_object_mut()
        {
            fields.insert("broker_reference".to_owned(), json!("T-1"));
            fields.insert("note".to_owned(), json!(""));
        }
        body
    };
    for (n, kind) in (1_u32..)
        .step_by(10)
        .zip(["ACKNOWLEDGE_RISK", "OFF_PLATFORM_RESOLVED"])
    {
        let without = command(n, body(kind, None, "370.00"));
        needs_password(&page.request(operation, without)?, operation)?;
        let wrong = command(n + 1, body(kind, Some("wrong"), "370.00"));
        is_wrong_entry(&page.request(operation, wrong)?, 1)?;
        let right = command(n + 2, body(kind, Some(PASSWORD), "370.00"));
        same(&page.request(operation, right)?, unknown("order", NOBODY))?;
        // A key that has its answer costs no try: the next wrong entry is the first one again.
        let known = command(n + 2, body(kind, Some("wrong"), "370.00"));
        same(&page.request(operation, known)?, unknown("order", NOBODY))?;
        let wrong = command(n + 4, body(kind, Some("wrong"), "370.00"));
        is_wrong_entry(&page.request(operation, wrong)?, 1)?;
        let right = command(n + 5, body(kind, Some(PASSWORD), "370.00"));
        same(&page.request(operation, right)?, unknown("order", NOBODY))?;
        for text in ["", "yes", "370.00 USD more"] {
            let found = page.request(operation, command(n + 3, body(kind, None, text)))?;
            is_invalid_shape(&found, "ack_text")?;
        }
    }
    let other = json!({"kind": "FORGET", "order_id": NOBODY, "ack_text": "370.00"});
    is_invalid_shape(&page.request(operation, command(30, other))?, "body")?;
    page.logout(31)?;
    let again = command(32, body("ACKNOWLEDGE_RISK", Some(PASSWORD), "370.00"));
    is_not_logged_in(&page.request(operation, again)?, operation)
}
