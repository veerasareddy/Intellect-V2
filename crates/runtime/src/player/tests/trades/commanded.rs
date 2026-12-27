//! The commands of the owner on the position of a played day (19 §4), from the page to the venue and
//! back to the page. The day stands still while the owner presses, and each one is answered all the
//! same. What comes of it is in the lists after the next moments of the day.

use super::shown::{ask, at_last};
use super::*;
use intellect_core::trading_types::HaltCause;

const MINUTE_MS: i64 = 60_000;
/// 11:50:00. The trade holds its contract since 11:45:57.
const HOLDS: i64 = 141 * MINUTE_MS;

struct Desk {
    engine: Engine,
    clock: Arc<VirtualClock>,
    temp: Temp,
    at: i64,
    trade_id: Value,
}

impl Desk {
    fn of(name: &str) -> Self {
        let (temp, clock) = (Temp::new(name), clock());
        let engine = loaded_with(&temp, &SAMPLE, &clock);
        goes_on(&engine, &clock, How::Stepped, HOLDS);
        let mut desk = Self {
            engine,
            clock,
            temp,
            at: HOLDS,
            trade_id: Value::Null,
        };
        desk.trade_id = desk.position()["trade_id"].take();
        desk
    }

    fn position(&self) -> Value {
        let is_held = |it: &Value| it["positions"].as_array().is_some_and(|all| all.len() == 1);
        at_last(&self.engine, "positions.list", is_held)["positions"][0].take()
    }

    fn says(&self, n: u32, operation: &str, mut body: Value) -> Value {
        body["trade_id"] = self.trade_id.clone();
        send(&self.engine, &command(n, operation, body))
    }

    fn plays(&mut self, seconds: i64) {
        self.at += seconds * 1_000;
        goes_on(&self.engine, &self.clock, How::Stepped, self.at);
    }

    /// Each sell that was made so far.
    fn sells(&self) -> Vec<String> {
        let told = story(&up_to(&run_of(&self.temp), self.at)).into_iter();
        told.filter(|row| row.contains("OrderCreated Sell"))
            .collect()
    }
}

#[test]
fn t_api_039_a_flatten_of_the_page_sells_the_position_of_the_day() {
    let mut desk = Desk::of("commanded-flatten");
    let before = desk.sells().len();
    assert_eq!(desk.says(1, "positions.flatten", json!({})), accepted(1));
    // The day has not gone on, and it is asked again: nothing runs twice.
    assert_eq!(desk.says(1, "positions.flatten", json!({})), accepted(1));
    desk.plays(30);
    let trades = at_last(&desk.engine, "trades.list", |it| {
        !it["trades"][0]["receipt"].is_null()
    });
    assert_eq!(trades["trades"][0]["trade_id"], desk.trade_id);
    assert_eq!(desk.sells().len(), before + 1);
    assert_eq!(
        ask(&desk.engine, "positions.list", json!({}))["positions"],
        json!([])
    );
}

#[test]
fn t_api_041_the_page_shows_a_takeover_and_what_a_hand_back_would_do() {
    let mut desk = Desk::of("commanded-policy");
    assert_eq!(desk.position()["hand_back"], Value::Null);
    let takes = json!({"policy": "USER_MANAGED", "target_on": false});
    assert_eq!(desk.says(1, "positions.set_policy", takes), accepted(1));
    desk.plays(5);
    let taken = at_last(&desk.engine, "positions.list", |it| {
        it["positions"][0]["policy"] == "USER_MANAGED"
    });
    let taken = &taken["positions"][0];
    assert_eq!(taken["target"], Value::Null);
    assert_eq!(taken["hand_back"], json!({"due": null}));

    // Once a rule of the shield is due, giving it back is selling it.
    let mut minutes = 0;
    while desk.position()["hand_back"]["due"].is_null() {
        minutes += 1;
        assert!(minutes < 180, "no rule is ever due: {}", desk.position());
        desk.plays(60);
    }
    let back = json!({"policy": "SYSTEM_MANAGED"});
    assert_eq!(desk.says(2, "positions.set_policy", back), accepted(2));
    desk.plays(30);
    let has_ended = |it: &Value| !it["trades"][0]["receipt"].is_null();
    at_last(&desk.engine, "trades.list", has_ended);
}

/// HALTED stops what opens a position. The exits go on (16 §7).
#[test]
fn t_api_038_a_limit_exit_is_taken_while_the_platform_is_halted() {
    let mut desk = Desk::of("commanded-halted");
    modes_of(&desk.engine).halt(HaltCause::EngineHeartbeatAge);
    let price = json!({"price": {"limit_px": "5.00"}});
    assert_eq!(desk.says(1, "positions.limit_exit", price), accepted(1));
    desk.plays(10);
    let sells = desk.sells();
    assert!(
        sells.last().unwrap().contains("Limit(Px(5000000))"),
        "{sells:?}"
    );
}
