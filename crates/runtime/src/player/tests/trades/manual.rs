//! The owner's own order on a played day (19 §4), from the ticket of the page to its receipt.

use super::shown::{ask, at_last};
use super::*;
use intellect_core::num::Px;

const MINUTE_MS: i64 = 60_000;
/// 11:50:00. The strategy holds its contract, so a page has one to order by hand.
const HOLDS: i64 = 141 * MINUTE_MS;

const RICH: Day = Day {
    capital: "200000",
    ..SAMPLE
};

/// 30 §6 and 17b L-26: the check, the order with its token, the target of the ticket, and what the
/// order has been through.
#[test]
fn t_api_030_and_095_an_order_of_the_page_is_checked_bought_traced_and_sold() {
    let (temp, clock) = (Temp::new("manual-day"), clock());
    let engine = loaded_with(&temp, &RICH, &clock);
    let mut at = HOLDS;
    goes_on(&engine, &clock, How::Stepped, at);
    let holds = |count: usize| {
        move |it: &Value| {
            it["positions"]
                .as_array()
                .is_some_and(|all| all.len() == count)
        }
    };
    let held = at_last(&engine, "positions.list", holds(1));
    let contract = held["positions"][0]["contract"]["contract_id"].clone();

    let ticket = |limit: &Value| {
        json!({
            "account": "sim:paper:RUN1", "contract": contract, "side": "BUY", "qty": "1",
            "type": "LMT", "limit_px": limit, "target": {"enabled": true, "pct": "0.05"},
        })
    };
    // The first check says where the market is, the second one is of the order.
    let seen = send(
        &engine,
        &command(1, "orders.preflight", ticket(&json!("1.00"))),
    );
    let ask_px = seen["quote"]["ask"].clone();
    let shown = send(&engine, &command(2, "orders.preflight", ticket(&ask_px)));
    assert_eq!(shown["can_submit"], true, "{shown}");
    let mut order = ticket(&ask_px);
    order["preflight_token"] = shown["token"].clone();
    let placed = send(&engine, &command(3, "orders.place", order.clone()));
    assert_eq!(placed["command_id"], accepted(3)["command_id"], "{placed}");
    let again = send(&engine, &command(4, "orders.place", order));
    assert_eq!(again["reason_code"], "PREFLIGHT_TOKEN_INVALID");

    at += 10_000;
    goes_on(&engine, &clock, How::Stepped, at);
    let held = at_last(&engine, "positions.list", holds(2));
    let own = held["positions"].as_array().unwrap().iter();
    let own = own
        .into_iter()
        .find(|it| it["trade_id"] == placed["trade_id"]);
    assert_eq!(own.unwrap()["origin"], "MANUAL");

    let request = json!({"order_id": placed["order_id"]});
    let trace = ask(&engine, "orders.trace", request);
    assert_eq!(trace["order"]["state"], "FILLED", "{trace}");
    assert_eq!(trace["shown"]["ask"], ask_px);
    assert_eq!(trace["checked"]["ask"], ask_px);
    assert_eq!(trace["marketable"], true);
    assert_eq!(trace["native_contract"], contract);
    let events = trace["events"].as_array().unwrap().iter();
    let events: Vec<_> = events.map(|it| it["event"].as_str().unwrap()).collect();
    assert_eq!(events.first(), Some(&"OrderCreated"));
    for event in ["OrderSubmitted", "OrderAcked", "ExecutionConfirmed"] {
        assert!(events.contains(&event), "{events:?}");
    }

    // It is a trade like every other one, so it is flat in the end.
    let flat = json!({"trade_id": placed["trade_id"]});
    let sold = send(&engine, &command(5, "positions.flatten", flat));
    assert_eq!(sold, accepted(5));
    at += 30_000;
    goes_on(&engine, &clock, How::Stepped, at);
    at_last(&engine, "positions.list", |it| {
        let mut held = it["positions"].as_array().unwrap().iter();
        held.all(|it| it["trade_id"] != placed["trade_id"])
    });
}

/// The day stands still while the owner presses. An entry that waits is gone after the cancel.
#[test]
fn t_api_032_an_entry_of_the_page_is_cancelled() {
    let (temp, clock) = (Temp::new("manual-cancel"), clock());
    let engine = loaded_with(&temp, &RICH, &clock);
    let mut at = HOLDS;
    goes_on(&engine, &clock, How::Stepped, at);
    let is_held = |it: &Value| it["positions"].as_array().is_some_and(|all| all.len() == 1);
    let held = at_last(&engine, "positions.list", is_held);
    let mut ticket = json!({
        "account": "sim:paper:RUN1", "contract": held["positions"][0]["contract"]["contract_id"],
        "side": "BUY", "qty": "1", "type": "LMT", "limit_px": "1.00",
        "target": {"enabled": false, "pct": "0"},
    });
    let seen = send(&engine, &command(5, "orders.preflight", ticket.clone()));
    // Four steps under the bid nobody sells to it at once.
    let bid: Px = seen["quote"]["bid"].as_str().unwrap().parse().unwrap();
    let limit = |steps: i64| Px::from_micros(bid.micros() - steps * 100_000).to_string();
    ticket["limit_px"] = json!(limit(4));
    ticket["quick"] = json!(true);
    let placed = send(&engine, &command(1, "orders.place", ticket));
    let order = json!({"order_id": placed["order_id"]});
    at += 2_000;
    goes_on(&engine, &clock, How::Stepped, at);
    let state = |of: &str| {
        let traces = (0..1_000).map(|_| {
            thread::sleep(Duration::from_millis(10));
            ask(&engine, "orders.trace", order.clone())
        });
        let mut traces = traces.skip_while(|it| it["order"]["state"] != of);
        traces.next().unwrap_or_else(|| panic!("it was never {of}"))
    };
    let trace = state("ACKED");
    assert_eq!(trace["marketable"], false);
    // It was a quick order, so no page has shown it a quote. The engine has checked one.
    assert_eq!(trace["shown"], Value::Null, "{trace}");
    assert_eq!(trace["checked"]["ask"], seen["quote"]["ask"], "{trace}");
    let modify = json!({"order_id": placed["order_id"], "limit_px": limit(5)});
    let refused = send(&engine, &command(2, "orders.modify", modify));
    assert_eq!(refused["evidence"]["field"], "order_id", "{refused}");
    assert_eq!(
        send(&engine, &command(3, "orders.cancel", order.clone())),
        accepted(3)
    );
    at += 2_000;
    goes_on(&engine, &clock, How::Stepped, at);
    state("CANCELLED");
    let told = send(&engine, &command(4, "orders.cancel", order.clone()));
    assert_eq!(told["reason_code"], "UNKNOWN_ID");
}
