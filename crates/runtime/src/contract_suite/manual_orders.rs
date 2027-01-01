//! The commands of the owner's own orders (19 §4), on an engine that plays no day. No account has a
//! capital then, so nothing can be bought. What they do on a played day is tested in
//! `player/tests/trades/manual.rs`.

use super::owner_commands::is_not_there;
use super::trades::NOBODY;
use super::{
    Failure, Page, Transport, command, id, is_invalid_shape, is_not_logged_in, is_registered, part,
    same, unknown,
};
use serde_json::{Value, json};

/// The ticket of one contract, with these fields in place of its own.
fn ticket(other: Value) -> Value {
    let mut ticket = json!({
        "account": "sim:paper:RUN1", "contract": "SPXW:SPX:20270310:5900:C", "side": "BUY",
        "qty": "1", "type": "LMT", "limit_px": "3.80", "target": {"enabled": true, "pct": "0.25"},
    });
    if let (Some(fields), Value::Object(other)) = (ticket.as_object_mut(), other) {
        fields.extend(other);
        fields.retain(|_, value| !value.is_null());
    }
    ticket
}

/// Bodies that no order can be made of, each with the field that it is told by.
fn wrong_tickets() -> Vec<(Value, &'static str)> {
    vec![
        (json!({"side": "SELL"}), "side"),
        (json!({"limit_px": null}), "limit_px"),
        (json!({"type": "MKT"}), "limit_px"),
        (
            json!({"target": {"enabled": true, "pct": "0"}}),
            "target.pct",
        ),
        (
            json!({"target": {"enabled": true, "pct": "-0.10"}}),
            "target.pct",
        ),
        (json!({"qty": "0"}), "body"),
        (json!({"qty": 1}), "body"),
        (json!({"limit_px": 3.8}), "body"),
        (json!({"account": "RUN1"}), "body"),
        (json!({"contract": "SPX 5900 C"}), "body"),
        (json!({"target": null}), "body"),
        (json!({"note": "now"}), "body"),
    ]
}

fn has_no_capital(found: &Value) -> Result<(), Failure> {
    same(part(found, "/reason_code"), json!("NO_EQUITY"))?;
    let evidence = json!({"instrument": "SPX", "environment": "paper"});
    same(part(found, "/evidence"), evidence)?;
    is_registered(found)
}

pub fn t_api_029_orders_preflight<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-029")?;
    let operation = "orders.preflight";
    for (n, right) in (1..).zip([json!({}), json!({"type": "MKT", "limit_px": null})]) {
        has_no_capital(&page.request(operation, command(n, ticket(right)))?)?;
    }
    for (n, (wrong, field)) in (10..).zip(wrong_tickets()) {
        let found = page.request(operation, command(n, ticket(wrong)))?;
        is_invalid_shape(&found, field)?;
    }
    page.logout(100)?;
    let found = page.request(operation, command(101, ticket(json!({}))))?;
    is_not_logged_in(&found, operation)
}

pub fn t_api_030_orders_place<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-030")?;
    let operation = "orders.place";
    let token = json!({"preflight_token": "1"});
    let quick = json!({"quick": true});
    for (n, right) in (1..).zip([token, quick.clone()]) {
        for _ in 0..2 {
            has_no_capital(&page.request(operation, command(n, ticket(right.clone())))?)?;
        }
    }
    // By which right it is sent has to be said, and only one of them.
    for (n, wrong) in (5..).zip([
        json!({}),
        json!({"quick": false}),
        json!({"quick": true, "preflight_token": "1"}),
    ]) {
        let found = page.request(operation, command(n, ticket(wrong)))?;
        is_invalid_shape(&found, "preflight_token")?;
    }
    for (n, (mut wrong, field)) in (10..).zip(wrong_tickets()) {
        if let Some(fields) = wrong.as_object_mut() {
            fields.insert("quick".to_owned(), json!(true));
        }
        let found = page.request(operation, command(n, ticket(wrong)))?;
        is_invalid_shape(&found, field)?;
    }
    page.logout(100)?;
    let found = page.request(operation, command(101, ticket(quick)))?;
    is_not_logged_in(&found, operation)
}

pub fn t_api_031_orders_modify<T: Transport>() -> Result<(), Failure> {
    is_not_there::<T>(
        ["t-api-031", "orders.modify"],
        &[
            json!({"order_id": NOBODY, "limit_px": "4.10"}),
            json!({"order_id": NOBODY, "qty": "2"}),
            json!({"order_id": NOBODY, "limit_px": "4.10", "qty": "2"}),
        ],
        ["order", NOBODY],
        &[
            (json!({"order_id": NOBODY}), "limit_px"),
            (json!({"order_id": NOBODY, "qty": "0"}), "body"),
            (json!({"limit_px": "4.10"}), "body"),
            (json!({"order_id": NOBODY, "side": "SELL"}), "body"),
        ],
    )
}

pub fn t_api_032_orders_cancel<T: Transport>() -> Result<(), Failure> {
    is_not_there::<T>(
        ["t-api-032", "orders.cancel"],
        &[json!({"order_id": NOBODY})],
        ["order", NOBODY],
        &[
            (json!({}), "body"),
            (json!({"order_id": "1"}), "body"),
            (json!({"order_id": NOBODY, "qty": "1"}), "body"),
        ],
    )
}

/// Nothing works, so nothing is left to cancel, and nothing is left out (ADR-0060).
pub fn t_api_033_orders_cancel_all<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-033")?;
    let operation = "orders.cancel_all";
    let expected = json!({"command_id": id(1), "left_out": []});
    for _ in 0..2 {
        same(
            &page.request(operation, command(1, json!({})))?,
            expected.clone(),
        )?;
    }
    let wrong = command(2, json!({"order_id": NOBODY}));
    is_invalid_shape(&page.request(operation, wrong)?, "body")?;
    page.logout(3)?;
    let found = page.request(operation, command(4, json!({})))?;
    is_not_logged_in(&found, operation)
}

pub fn t_api_095_orders_trace<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-095")?;
    let operation = "orders.trace";
    let found = page.request(operation, json!({"order_id": NOBODY}))?;
    same(&found, unknown("order", NOBODY))?;
    for wrong in [json!({}), json!({"order_id": "1"}), json!({"id": NOBODY})] {
        is_invalid_shape(&page.request(operation, wrong)?, "request")?;
    }
    page.logout(1)?;
    let found = page.request(operation, json!({"order_id": NOBODY}))?;
    is_not_logged_in(&found, operation)
}
