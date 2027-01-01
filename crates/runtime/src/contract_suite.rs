//! The contract test suite: one function per operation of this build, one for the refusals and one
//! for the list of operations, over any transport (REQ-API-002, REQ-API-010).
//!
//! It checks the wire. What is sent and what must come back is written out here and never made with
//! the types of `api`, so a shape that changes on both sides fails. It follows 19, and the contract
//! as it was built where 19 fixes no name: the two build fields of `system.version`, the field that
//! a refusal names, the kinds of an unknown id, and the `null` that answers a transport call. Every
//! function starts an engine of its own, so they run in any order and at the same time.

// With the path, because three test programs include this file by its own path.
#[path = "contract_suite/decisions.rs"]
pub mod decisions;
#[path = "contract_suite/manual_orders.rs"]
pub mod manual_orders;
#[path = "contract_suite/owner_commands.rs"]
pub mod owner_commands;
#[path = "contract_suite/stop.rs"]
pub mod stop;
#[path = "contract_suite/studio.rs"]
pub mod studio;
#[path = "contract_suite/summary.rs"]
pub mod summary;
#[path = "contract_suite/trades.rs"]
pub mod trades;

use api::ops::{Kind as OperationKind, OPERATIONS};
use intellect_core::reason::{Field, Kind, ReasonCode};
use serde_json::{Value, json};
use std::error::Error;
use std::fmt;
use std::thread;
use std::time::Duration;

/// How the page reaches the engine. Dropping it ends the engine and removes its data directory.
pub trait Transport: Sized {
    /// Starts an engine on a new, empty data directory. `test` is another text in every call.
    fn start(test: &str) -> Result<Self, Box<dyn Error>>;

    /// Sends the request of an operation, one line of JSON, and gives its answer as JSON. A refusal
    /// is an answer. After a LOAD or a LEAVE of the player the next engine answers, as in the app
    /// the next process does.
    fn request(&mut self, operation: &str, request: &str) -> Result<String, Box<dyn Error>>;

    /// Makes one of the three transport calls of 19 §5, one line of JSON. The answer is `null`, or
    /// the refusal.
    fn call(&mut self, call: &str) -> Result<String, Box<dyn Error>>;

    /// The next event, as JSON. A wait that is too long is an error.
    fn event(&mut self) -> Result<String, Box<dyn Error>>;
}

/// Why a function of the suite failed.
pub enum Failure {
    /// The transport brought no message.
    Transport(Box<dyn Error>),
    /// This message is not JSON.
    NotJson(String),
    /// A message or a part of it is not what 19 says.
    Different { expected: Value, found: Value },
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport(error) => write!(f, "the transport failed: {error}"),
            Self::NotJson(message) => write!(f, "not JSON: {message}"),
            Self::Different { expected, found } => write!(f, "expected {expected}, found {found}"),
        }
    }
}

/// The text above: a test that returns the failure prints this one.
impl fmt::Debug for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl Error for Failure {}

/// The request that creates the owner and opens their session. The tests of the hosts send it too.
pub const OWNER: &str = r#"{"op":"owner.create","request":{
    "command_id":"019b76da-a87b-7f5a-875c-000000000000",
    "idempotency_key":"0000000000000000000000000000000000000000000000000000000000000000",
    "body":{"password":"correct horse battery","password_again":"correct horse battery"}
}}"#;

/// The password in `OWNER`.
const PASSWORD: &str = "correct horse battery";

/// The one that a test puts in its place.
const NEW: &str = "staple the battery twice";

/// The operations that a locked app answers (19 §1), and the Quit of one without an owner (19 §4).
const WHILE_LOCKED: [&str; 6] = [
    "system.version",
    "system.status",
    "owner.create",
    "owner.recover",
    "session.login",
    "system.shutdown",
];

/// The file that the page compares the answer of `system.version` with.
const VERSION_OF_THE_PAGE: &str = include_str!("../../../ui/src/contract/version.ts");

/// The one home of the words of the settings.
const WORDS: &str = include_str!("../../../content/config/words.json");

/// SHA-256 of `1 {"backups.keep":15}`, computed outside this program.
const DRAFT_15: &str = "b6bc3bfc36ef8eccf95294926e77af8e8c7215be84ddc8b7da83964b0fd0a635";
/// SHA-256 of `1 {"backups.keep":16}`, computed outside this program.
const DRAFT_16: &str = "263655c15687bdbba2a2988f499086dbcd03c16bc119353a71fe5661bb124b6e";

/// 2026-01-01 in nanoseconds. A time in another unit is far below it.
const START_OF_2026: i64 = 1_767_225_600_000_000_000;

/// Ten minutes in milliseconds. An age in a smaller unit is far above it.
const OLD: u64 = 600_000;

/// The name of the sample day, its date, and the strikes that it has on both sides (33 §5).
const SAMPLE_DAY: &str = "sample-day";
const EXPIRY: &str = "20270310";
const STRIKES: [&str; 11] = [
    "5970", "5975", "5980", "5985", "5990", "5995", "6000", "6005", "6010", "6015", "6020",
];

/// More events than can wait for a page. So a wait among events that go on ends too.
const EVENTS: usize = 200;

pub fn t_api_001_owner_create<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::start("t-api-001")?;
    let new = |password: &str, again: &str| json!({"password": password, "password_again": again});
    for (n, password, again, problem) in [
        (1, "short", "short", "it has fewer than 12 characters"),
        (2, PASSWORD, "short", "the two entries differ"),
    ] {
        let refused = page.request("owner.create", command(n, new(password, again)))?;
        let message = format!("The new password was not accepted: {problem}. Enter it again");
        let evidence = json!({"problem": problem});
        is_refusal(&refused, "PASSWORD_NOT_ACCEPTED", &message, evidence)?;
    }
    page.is_locked()?;
    page.create_owner()?;
    page.section_is(1, 14)?;
    // The same command again: accepted, and without the code.
    same(&page.request("owner.create", owner())?, accepted(0))?;
    let second = page.request("owner.create", command(3, new(PASSWORD, PASSWORD)))?;
    let message =
        "Intellect already has an owner on this computer. Sign in, or use the recovery code";
    let evidence = json!({"operation": "owner.create"});
    is_refusal(&second, "OWNER_EXISTS", message, evidence)
}

pub fn t_api_002_session_login<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-002")?;
    page.logout(1)?;
    page.is_wrong(2, 1)?;
    page.is_locked()?;
    // No recovery code is confirmed yet, so the sign-in offers a new one.
    let code = is_offered(&page.login(3, PASSWORD)?, 3)?;
    page.section_is(1, 14)?;
    let confirm = command(4, json!({"recovery_code": code}));
    same(
        &page.request("owner.confirm_recovery_code", confirm)?,
        accepted(4),
    )?;
    page.logout(5)?;
    same(&page.login(6, PASSWORD)?, accepted(6))?;
    // From the fifth wrong entry in a row on, the right one is not read either.
    for in_a_row in 1..=5 {
        page.is_wrong(10 + in_a_row, in_a_row)?;
    }
    let found = page.login(20, PASSWORD)?;
    let seconds_left = part(&found, "/evidence/seconds_left");
    let left = seconds_left.as_i64().filter(|left| (1..=30).contains(left));
    let left = left.ok_or_else(|| different("1 to 30 seconds", seconds_left))?;
    let message = format!("Too many wrong entries. Try again in {left} seconds");
    let evidence = json!({"seconds_left": left});
    is_refusal(&found, "SIGN_IN_WAIT", &message, evidence)?;
    // The session that is open goes on.
    page.section_is(1, 14)
}

pub fn t_api_003_session_logout<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-003")?;
    page.done(json!({"op": "subscribe", "topics": ["config"]}))?;
    page.next_event()?;
    page.logout(1)?;
    // Neither a new subscription nor more of the one that was open.
    page.is_locked()?;
    page.done(json!({"op": "unsubscribe", "topics": ["config"]}))?;
    is_offered(&page.login(2, PASSWORD)?, 2)?;
    page.section_is(1, 14)
}

pub fn t_api_005_system_status<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::start("t-api-005")?;
    let status = |state: &str| {
        let due = state == "PRESENT";
        let owner = json!({"state": state, "earlier_install": false, "setup_due": due});
        json!({"data_state": "READY", "owner": owner, "alerts_waiting": 0})
    };
    same(&page.status()?, status("NONE"))?;
    page.create_owner()?;
    same(&page.status()?, status("PRESENT"))?;
    page.logout(1)?;
    same(&page.status()?, status("PRESENT"))
}

pub fn t_api_180_owner_confirm_recovery_code<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::start("t-api-180")?;
    let first = page.create_owner()?;
    let second = is_offered(&page.login(1, PASSWORD)?, 1)?;
    let confirm = |n: u32, code: &str| command(n, json!({"recovery_code": code}));
    // Only the code that was offered last can be confirmed, and only once.
    for (n, code, is_right) in [(2, &first, false), (3, &second, true), (4, &second, false)] {
        let found = page.request("owner.confirm_recovery_code", confirm(n, code))?;
        if is_right {
            same(&found, accepted(n))?;
        } else {
            is_invalid_shape(&found, "recovery_code")?;
        }
    }
    same(&page.login(5, PASSWORD)?, accepted(5))
}

pub fn t_api_175_owner_set_password<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-175")?;
    let set = |n: u32, new: &str, reauth: Value| {
        let body = json!({"password": new, "password_again": new, "reauth": reauth});
        command(n, body)
    };
    let with = |password: &str| json!({"password": password});
    let operation = "owner.set_password";
    needs_password(
        &page.request(operation, set(1, NEW, Value::Null))?,
        operation,
    )?;
    let short = page.request(operation, set(2, "short", with(PASSWORD)))?;
    is_text(part(&short, "/evidence/problem"))?;
    same(part(&short, "/reason_code"), json!("PASSWORD_NOT_ACCEPTED"))?;
    is_wrong_entry(&page.request(operation, set(3, NEW, with("wrong")))?, 1)?;
    let found = page.request(operation, set(4, NEW, with(PASSWORD)))?;
    same(&found, accepted(4))?;
    page.section_is(1, 14)?;
    page.logout(5)?;
    is_wrong_entry(&page.login(6, PASSWORD)?, 1)?;
    is_offered(&page.login(7, NEW)?, 7).map(drop)
}

pub fn t_api_176_owner_recover<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::start("t-api-176")?;
    let code = page.create_owner()?;
    let recover = |n: u32, code: &str| {
        let body = json!({"recovery_code": code, "password": NEW, "password_again": NEW});
        command(n, body)
    };
    let confirm = command(1, json!({"recovery_code": code}));
    let confirmed = page.request("owner.confirm_recovery_code", confirm)?;
    same(&confirmed, accepted(1))?;
    page.logout(2)?;
    is_wrong_entry(&page.request("owner.recover", recover(3, "wrong"))?, 1)?;
    // From the Login page, and it stays there.
    let found = page.request("owner.recover", recover(4, &code))?;
    same(&found, accepted(4))?;
    page.is_locked()?;
    is_wrong_entry(&page.request("owner.recover", recover(5, &code))?, 1)?;
    is_wrong_entry(&page.login(6, PASSWORD)?, 2)?;
    let next = is_offered(&page.login(7, NEW)?, 7)?;
    match next == code {
        true => Err(different("a new code", &json!("the used one"))),
        false => page.section_is(1, 14),
    }
}

pub fn t_api_177_owner_new_recovery_code<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-177")?;
    let operation = "owner.new_recovery_code";
    let with = |password: &str| json!({"reauth": {"password": password}});
    needs_password(&page.request(operation, command(1, json!({})))?, operation)?;
    is_wrong_entry(&page.request(operation, command(2, with("wrong")))?, 1)?;
    let code = is_offered(&page.request(operation, command(3, with(PASSWORD)))?, 3)?;
    let again = page.request(operation, command(3, with(PASSWORD)))?;
    same(&again, accepted(3))?;
    let confirm = command(4, json!({"recovery_code": code}));
    let confirmed = page.request("owner.confirm_recovery_code", confirm)?;
    same(&confirmed, accepted(4))
}

pub fn t_api_006_system_version<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::start("t-api-006")?;
    let found = page.request("system.version", json!({}))?;
    // This build does not know what the one that made the engine was told.
    let expected = json!({
        "build_version": is_text(part(&found, "/build_version"))?,
        "build_commit": is_text(part(&found, "/build_commit"))?,
        "contract_version": VERSION_OF_THE_PAGE.split('"').nth(1),
    });
    same(&found, expected)
}

pub fn t_api_065_config_section<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-065")?;
    page.section_is(1, 14)?;
    page.change(1, 15)?;
    page.section_is(2, 15)
}

pub fn t_api_064_config_schema<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-064")?;
    let words = read(Ok(WORDS.to_owned()))?;
    let field = |id: &str, section: &str, kind: &str, numbers: [Value; 3], more: [&str; 3]| {
        let ([min, max, default], [factor, scope, activation]) = (numbers, more);
        let word = |key: &str| part(&words, &format!("/fields/{id}/{key}"));
        json!({
            "id": id, "entry": id, "items": [], "section": section, "type": kind,
            "label": word("label"), "help": word("help"), "level": word("level"),
            "unit": word("unit"), "ui_widget": word("ui_widget"),
            "factor": (!factor.is_empty()).then_some(factor),
            "min": min, "max": max, "default": default, "choices": [], "zone": null,
            "scope": scope, "activation": activation,
        })
    };
    let hot = ["1.00", "global", "HOT"];
    let count = |min: i64, max: i64, default: i64| [min, max, default].map(Value::from);
    let feed = "Instruments";
    let texts = |texts: [&str; 3]| texts.map(Value::from);
    // One for all scanners and one for all strategies: each keeps its own value in its versions.
    let strike = "Option Strike Scanners";
    let (lanes, lane) = ("Strategies (lanes)", ["1.00", "strategy", "HOT"]);
    let share = ["100.00", "strategy", "NEXT_TRADE"];
    let (shields, next_trade) = ("Shields", ["1.00", "global", "NEXT_TRADE"]);
    let (rails, next) = ("Risk Rails", ["1.00", "global", "NEXT_TRADE"]);
    // The name of the item stands in the id, and the words are those of the entry.
    let of_venue = |venue: &str, default: i64| {
        let entry = "venue.{venue}.account_summary_max_age_s";
        let numbers = count(1, 600, default);
        let mut field = field(entry, rails, "seconds", numbers, ["1.00", "venue", "HOT"]);
        let id = json!(entry.replace("{venue}", venue));
        if let Some(field) = field.as_object_mut() {
            field.extend([("id".to_owned(), id), ("items".to_owned(), json!([venue]))]);
        }
        field
    };
    // In the order of 18, with the limits and the defaults of its tables.
    let mut expected = vec![
        field(
            "journal.hang_limit_ms",
            "Brokers & Routing",
            "ms",
            [json!(1), Value::Null, json!(1_000)],
            ["0.001", "global", "HOT"],
        ),
        field(
            "md.exec_quote_max_age_ms",
            feed,
            "ms",
            count(250, 15_000, 2_000),
            ["0.001", "global", "HOT"],
        ),
        field(
            "md.history.entry_gate_coverage_pct",
            feed,
            "pct",
            ["90.00", "100.00", "100.00"].map(Value::from),
            hot,
        ),
        field(
            "market.feed_stale_s",
            feed,
            "seconds",
            count(5, 60, 15),
            hot,
        ),
        field(
            "market.feed_down_s",
            feed,
            "seconds",
            count(15, 300, 60),
            hot,
        ),
        field(
            "market.option_bar_sessions",
            feed,
            "int",
            count(1, 10, 10),
            ["1.00", "global", "RESTART"],
        ),
        field(
            "scanner.{scanner}.cooldown_seconds",
            "Scanners",
            "seconds",
            count(10, 3_600, 60),
            ["1.00", "scanner", "HOT"],
        ),
        field(
            "oss.{scanner}.price_min",
            strike,
            "px",
            texts(["0.05", "100.00", "2.50"]),
            ["1.00", "scanner", "HOT"],
        ),
        field(
            "oss.{scanner}.delta_min",
            strike,
            "pct",
            texts(["0.05", "0.95", "0.10"]),
            ["100.00", "scanner", "HOT"],
        ),
        field(
            "lane.{lane}.vog.bypass",
            lanes,
            "bool",
            [Value::Null, Value::Null, json!(false)],
            ["", "strategy", "HOT"],
        ),
        field(
            "lane.{lane}.vog.min_bars",
            lanes,
            "int",
            count(50, 2_500, 200),
            lane,
        ),
        field(
            "lane.{lane}.vog.max_last_bar_age_min",
            lanes,
            "minutes",
            count(1, 60, 10),
            lane,
        ),
        field(
            "lane.{lane}.vog.fresh_bars",
            lanes,
            "int",
            count(0, 50, 8),
            lane,
        ),
        field(
            "lane.{lane}.vog.no_go_cooldown_s",
            lanes,
            "seconds",
            count(30, 3_600, 300),
            lane,
        ),
        field(
            "lane.{lane}.target_delta",
            lanes,
            "pct",
            texts(["0.05", "0.70", "0.30"]),
            share,
        ),
        field(
            "lane.{lane}.entry_discount_pct",
            lanes,
            "pct",
            texts(["0.00", "0.30", "0.00"]),
            share,
        ),
        field(
            "lane.{lane}.order_timeout_s",
            lanes,
            "seconds",
            count(30, 1_800, 300),
            ["1.00", "strategy", "NEXT_TRADE"],
        ),
        field(
            "lane.{lane}.target_pct",
            lanes,
            "pct",
            texts(["0.01", "5.00", "0.25"]),
            share,
        ),
        field(
            "lane.{lane}.cooldown_minutes",
            lanes,
            "minutes",
            count(0, 240, 15),
            lane,
        ),
        field(
            "lane.{lane}.max_concurrent",
            lanes,
            "int",
            count(1, 10, 1),
            lane,
        ),
        field(
            "studio.max_conditions_per_scanner",
            lanes,
            "int",
            count(1, 40, 12),
            hot,
        ),
        field("studio.max_group_depth", lanes, "int", count(1, 5, 3), hot),
    ];
    // Each shield has its own value of these: the bounds, then the default of rapid and of day.
    let up_to = |max: &'static str| ["0.00", max].map(Value::from);
    let time = |min: i64, max: i64| [min, max].map(Value::from);
    let none = || [Value::Null, Value::Null];
    let of_a_shield = [
        (
            "hard_stop_pct",
            "pct",
            ["0.01", "0.99"].map(Value::from),
            json!(["0.20", "0.60"]),
        ),
        ("time_stop_minutes", "minutes", time(1, 240), json!([6, 15])),
        (
            "time_stop_trail_pct",
            "pct",
            up_to("1.00"),
            json!(["0.03", "0.05"]),
        ),
        (
            "time_stop_negative_trail_pct",
            "pct",
            up_to("1.00"),
            json!(["0.01", "0.02"]),
        ),
        (
            "time_stop_extension_minutes",
            "minutes",
            time(0, 120),
            json!([2, 5]),
        ),
        (
            "extension_loss_enabled",
            "bool",
            none(),
            json!([false, false]),
        ),
        (
            "extension_loss_pct",
            "pct",
            up_to("1.00"),
            json!(["0.06", "0.08"]),
        ),
        ("soft_stop_enabled", "bool", none(), json!([false, true])),
        (
            "soft_stop_pct",
            "pct",
            up_to("1.00"),
            json!(["0.25", "0.30"]),
        ),
        (
            "soft_stop_modify_pct",
            "pct",
            up_to("1.00"),
            json!(["0.20", "0.25"]),
        ),
        ("max_hold_minutes", "minutes", time(1, 390), json!([10, 60])),
        (
            "max_hold_action",
            "enum",
            none(),
            json!(["market_sell", "market_sell"]),
        ),
        (
            "max_hold_custom_pct",
            "pct",
            ["-1.00", "1.00"].map(Value::from),
            json!(["0.00", "0.00"]),
        ),
        ("stale_sell_enabled", "bool", none(), json!([false, true])),
        (
            "stale_sell_gap_pct",
            "pct",
            up_to("1.00"),
            json!(["0.20", "0.20"]),
        ),
    ];
    for (name, kind, [min, max], defaults) in of_a_shield {
        let entry = format!("shield.{{shield}}.{name}");
        for (number, item) in ["rapid", "day"].into_iter().enumerate() {
            let default = part(&defaults, &format!("/{number}")).clone();
            let numbers = [min.clone(), max.clone(), default];
            let mut found = field(&entry, shields, kind, numbers, next_trade);
            let factor = match kind {
                "pct" => json!("100.00"),
                "minutes" => json!("1.00"),
                _ => Value::Null,
            };
            let choice = |value: &str| {
                let label = part(&words, &format!("/fields/{entry}/choices/{value}"));
                json!({"value": value, "label": label})
            };
            let choices = match kind {
                "enum" => json!(["market_sell", "breakeven_plus", "custom_pct"].map(choice)),
                _ => json!([]),
            };
            if let Some(found) = found.as_object_mut() {
                let id = format!("shield.{item}.{name}");
                found.extend([
                    ("id".to_owned(), json!(id)),
                    ("items".to_owned(), json!([item])),
                    ("factor".to_owned(), factor),
                    ("choices".to_owned(), choices),
                ]);
            }
            expected.push(found);
        }
    }
    expected.extend([
        field(
            "shield.fresh_bid_max_age_s",
            shields,
            "seconds",
            count(1, 60, 15),
            next_trade,
        ),
        field(
            "ladder.ticks_below_bid",
            shields,
            "int",
            count(0, 10, 2),
            next_trade,
        ),
        field(
            "ladder.rung_interval_ms",
            shields,
            "int",
            count(200, 5_000, 1_000),
            ["0.001", "global", "NEXT_TRADE"],
        ),
        field(
            "ladder.reprices",
            shields,
            "int",
            count(0, 10, 3),
            next_trade,
        ),
        field(
            "expiry.liquidation_offset_min",
            "Spreads",
            "minutes",
            count(1, 120, 15),
            next_trade,
        ),
        field(
            "risk.per_trade_risk_pct",
            rails,
            "pct",
            texts(["0.10", "5.00", "1.00"]),
            next,
        ),
        // Without a value and without a greatest one.
        field(
            "risk.capital_cap",
            rails,
            "money",
            [json!("0.01"), Value::Null, Value::Null],
            next,
        ),
        field(
            "risk.size_on_full_premium",
            rails,
            "bool",
            [Value::Null, Value::Null, json!(true)],
            ["", "global", "NEXT_TRADE"],
        ),
        field(
            "risk.max_position_cost_pct",
            rails,
            "pct",
            texts(["1.00", "100.00", "20.00"]),
            next,
        ),
        field(
            "risk.intent_ttl_ms",
            rails,
            "ms",
            [json!(1), Value::Null, json!(2_000)],
            ["0.001", "global", "HOT"],
        ),
        field(
            "risk.max_daily_loss_owner",
            rails,
            "money",
            texts(["0.00", "1000000.00", "1000.00"]),
            hot,
        ),
        field(
            "risk.max_daily_loss_account",
            rails,
            "money",
            texts(["0.00", "1000000.00", "0.00"]),
            hot,
        ),
        field(
            "risk.max_open_positions",
            rails,
            "int",
            count(1, 100, 5),
            hot,
        ),
        field(
            "risk.max_qty_per_contract",
            rails,
            "int",
            count(1, 10_000, 50),
            hot,
        ),
        field(
            "risk.max_orders_per_second",
            rails,
            "int",
            count(1, 100, 5),
            hot,
        ),
        field(
            "risk.fat_finger_pct",
            rails,
            "pct",
            texts(["0.01", "1.00", "0.20"]),
            ["100.00", "global", "HOT"],
        ),
        of_venue("ibkr", 200),
        of_venue("tastytrade", 30),
        field(
            "trade.cancel_entry_remainder_on_flat",
            rails,
            "bool",
            [Value::Null, Value::Null, json!(true)],
            ["", "global", "NEXT_TRADE"],
        ),
        // Neither has a greatest value.
        field(
            "sim.slippage_ticks",
            "Mode",
            "int",
            [json!(0), Value::Null, json!(1)],
            next,
        ),
        field(
            "sim.latency_ms",
            "Mode",
            "ms",
            [json!(0), Value::Null, json!(250)],
            ["0.001", "global", "NEXT_TRADE"],
        ),
        field(
            "backups.keep",
            "Updates & Backups",
            "int",
            count(3, 90, 14),
            hot,
        ),
        field(
            "owner.session_hours",
            "Owner Profile",
            "int",
            count(1, 24, 12),
            hot,
        ),
        field(
            "manual.preflight_token_ttl_s",
            "Owner Profile",
            "seconds",
            count(2, 60, 10),
            hot,
        ),
    ]);
    let found = page.request("config.schema", json!({}))?;
    let labels = part(&words, "/labels");
    same(&found, json!({"fields": expected, "labels": labels}))?;
    page.logout(1)?;
    let found = page.request("config.schema", json!({}))?;
    is_not_logged_in(&found, "config.schema")
}

pub fn t_api_066_config_save_draft<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-066")?;
    let saved = |n: u32, hash: &str| json!({"command_id": id(n), "draft_hash": hash});
    let keep = |keep: i64| json!({"backups.keep": keep});
    same(&page.save(1, keep(15))?, saved(1, DRAFT_15))?;
    // An equal draft has the equal name.
    same(&page.save(2, keep(15))?, saved(2, DRAFT_15))?;
    same(&page.save(3, keep(16))?, saved(3, DRAFT_16))?;
    // The first command again: its first answer, and the held draft stays.
    same(&page.save(1, keep(15))?, saved(1, DRAFT_15))?;
    // A draft that is held changes nothing.
    page.section_is(1, 14)?;
    same(&page.apply(4, DRAFT_15)?, no_draft(DRAFT_15))?;
    same(&page.apply(5, DRAFT_16)?, accepted(5))?;
    page.section_is(2, 16)
}

pub fn t_api_068_config_apply<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-068")?;
    page.save(1, json!({"backups.keep": 15}))?;
    // An apply that is refused leaves the draft held.
    same(&page.apply(2, "none")?, no_draft("none"))?;
    same(&page.apply(3, DRAFT_15)?, accepted(3))?;
    page.section_is(2, 15)?;
    // The same command again has the first answer; a new one finds no draft any more.
    same(&page.apply(3, DRAFT_15)?, accepted(3))?;
    same(&page.apply(4, DRAFT_15)?, no_draft(DRAFT_15))?;
    page.section_is(2, 15)?;
    // One value of the draft is refused, so no value is applied. That ends the draft too.
    let saved = page.save(5, json!({"backups.keep": 16, "no.such_field": 1}))?;
    let hash = is_text(part(&saved, "/draft_hash"))?;
    same(&page.apply(6, hash)?, accepted(6))?;
    page.section_is(2, 15)?;
    same(&page.apply(7, hash)?, no_draft(hash))
}

/// What the check says of a change of `backups.keep`, in answer to command `n`.
fn checked(n: u32, hash: Option<&str>, [old, new]: [i64; 2], problem: Option<&str>) -> Value {
    let takes_effect = problem.is_none().then_some("NOW");
    json!({
        "command_id": id(n), "base": 1, "draft_hash": hash, "valid": problem.is_none(),
        "fields": [{
            "field": "backups.keep", "old": old, "new": new, "problem": problem,
            "takes_effect": takes_effect, "reauth": null,
        }],
        "left_out": [], "strategies": [],
    })
}

pub fn t_api_067_config_validate<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-067")?;
    let check =
        |page: &mut Page<T>, n: u32, body: Value| page.request("config.validate", command(n, body));
    let of_15 = json!({"draft_hash": DRAFT_15});
    same(&check(&mut page, 1, of_15.clone())?, no_draft(DRAFT_15))?;
    page.save(2, json!({"backups.keep": 15}))?;
    let found = check(&mut page, 3, of_15.clone())?;
    same(&found, checked(3, Some(DRAFT_15), [14, 15], None))?;
    // Nothing has changed, and the draft is held still.
    page.section_is(1, 14)?;
    // The way back to a version is checked before it is taken, with what the owner has corrected.
    let back = json!({"rollback_to": 1, "values": {"backups.keep": 16}});
    same(
        &check(&mut page, 4, back)?,
        checked(4, None, [14, 16], None),
    )?;
    let missing = json!({"rollback_to": 7, "values": {}});
    same(
        &check(&mut page, 5, missing)?,
        unknown("settings version", "7"),
    )?;
    same(&page.apply(6, DRAFT_15)?, accepted(6))?;

    let mut page = Page::<T>::open("t-api-067-refused")?;
    let saved = page.save(1, json!({"backups.keep": 2}))?;
    let hash = is_text(part(&saved, "/draft_hash"))?;
    let found = check(&mut page, 2, json!({"draft_hash": hash}))?;
    let problem = "2 is outside the bounds 3 to 90";
    same(&found, checked(2, Some(hash), [14, 2], Some(problem)))?;
    // A draft that failed the check is held no longer.
    same(&page.apply(3, hash)?, no_draft(hash))
}

pub fn t_api_069_config_rollback<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-069")?;
    page.change(1, 15)?;
    let back = |page: &mut Page<T>, n: u32, version: u64, base: u64| {
        let body = json!({"version": version, "values": {}, "base": base});
        page.request("config.rollback", command(n, body))
    };
    // The owner has seen the check of another latest version.
    let other = unknown("settings version", "1");
    same(&back(&mut page, 3, 1, 1)?, other)?;
    let missing = unknown("settings version", "9");
    same(&back(&mut page, 4, 9, 2)?, missing)?;
    page.section_is(2, 15)?;
    same(&back(&mut page, 5, 1, 2)?, accepted(5))?;
    // It is a new version with the values of the first.
    page.section_is(3, 14)?;
    same(&back(&mut page, 5, 1, 2)?, accepted(5))?;
    page.section_is(3, 14)
}

pub fn t_api_070_config_versions<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-070")?;
    page.change(1, 15)?;
    let found = page.request("config.versions", json!({}))?;
    let part_of = |index: usize, name: &str| part(&found, &format!("/versions/{index}/{name}"));
    let version = |index: usize, number: u64, cause: &str, changes: Value| {
        let applied = is_text(part_of(index, "applied"))?;
        // In New York. The text of the moment itself is checked where the time is given.
        let has_zone = ["-05:00", "-04:00"]
            .iter()
            .any(|zone| applied.ends_with(zone));
        if applied.len() != 25 || !has_zone {
            return Err(different("a time of New York", &applied.into()));
        }
        Ok(json!({
            "version": number, "cause": cause,
            "applied_ts_ns": is_time(part_of(index, "applied_ts_ns"))?,
            "applied": applied,
            "changes": changes,
        }))
    };
    let change = json!([{"field": "backups.keep", "old": 14, "new": 15, "reason": null}]);
    let expected = [
        version(0, 2, "OWNER_EDIT", change)?,
        version(1, 1, "DEFAULTS", json!([]))?,
    ];
    same(&found, json!({"versions": expected}))
}

pub fn t_api_071_config_export<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-071")?;
    page.change(1, 15)?;
    let found = page.request("config.export", json!({}))?;
    let bundle = is_text(part(&found, "/bundle"))?;
    same(&found, json!({"bundle": bundle}))?;
    let bundle = read(Ok(bundle.to_owned()))?;
    same(part(&bundle, "/format"), "intellect-settings".into())?;
    same(part(&bundle, "/format_version"), 1.into())?;
    is_text(part(&bundle, "/build"))?;
    is_text(part(&bundle, "/sha256"))?;
    same(part(&bundle, "/values/backups.keep"), 15.into())
}

pub fn t_api_072_config_import<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-072")?;
    page.change(1, 15)?;
    let exported = page.request("config.export", json!({}))?;
    let bundle = is_text(part(&exported, "/bundle"))?;
    page.change(3, 16)?;
    let import = |page: &mut Page<T>, n: u32, bundle: &str| {
        page.request(
            "config.import",
            command(n, json!({"bundle": bundle, "values": {}})),
        )
    };
    let found = import(&mut page, 5, bundle)?;
    let hash = is_text(part(&found, "/draft_hash"))?;
    same(&found, json!({"command_id": id(5), "draft_hash": hash}))?;
    // It is a draft and nothing more until it is applied.
    page.section_is(3, 16)?;
    let damaged = import(&mut page, 6, &bundle.replace(":15", ":17"))?;
    let problem = "the file was changed after Intellect wrote it. Use the one that was exported, \
                   or export again";
    let message = "This file is not a complete settings export of Intellect, or it was damaged. \
                   Nothing was changed. Choose another file, or export the settings again";
    let evidence = json!({"problem": problem});
    is_refusal(&damaged, "BUNDLE_NOT_READABLE", message, evidence)?;
    same(&page.apply(7, hash)?, accepted(7))?;
    page.section_is(4, 15)
}

pub fn t_api_165_topic_config<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-165")?;
    let snapshot = |version: u64| json!({"version": version, "waiting": []});
    // Each outcome names the command that it answers.
    let rejected = |n: u32, problem: &str| {
        json!({
            "state": "REJECTED",
            "command_id": id(n),
            "reason_code": "CONFIG_VALIDATION_FAILED",
            "evidence": {
                "target": "config",
                "problems": [{"field": "backups.keep", "problem": problem}],
            },
        })
    };
    page.done(json!({"op": "subscribe", "topics": ["config"]}))?;
    let first = page.next_event()?;
    // 19 does not say where the numbers start.
    let seq = part(&first, "/seq");
    let seq = seq.as_u64().ok_or_else(|| different("a number", seq))?;
    let is_event = |found: &Value, kind: &str, seq: u64, data: Value| {
        is_event(found, "config", kind, seq, data)
    };
    is_event(&first, "snapshot", seq, snapshot(1))?;

    page.change(1, 15)?;
    let is_applied = |event: &Value, seq: u64, n: u32, version: u64, waiting: &Value| {
        let applied_ts_ns = is_time(part(event, "/data/applied_ts_ns"))?;
        let applied = json!({
            "state": "APPLIED", "command_id": id(n), "version": version,
            "applied_ts_ns": applied_ts_ns, "waiting": waiting,
        });
        is_event(event, "delta", seq, applied)
    };
    is_applied(&page.next_event()?, seq + 1, 2, 2, &json!([]))?;

    // The same apply again and an apply that is refused have no outcome: the next number is that of
    // the next outcome.
    same(&page.apply(2, DRAFT_15)?, accepted(2))?;
    same(&page.apply(3, "none")?, no_draft("none"))?;
    page.change(4, 2)?;
    let outside = rejected(5, "2 is outside the bounds 3 to 90");
    is_event(&page.next_event()?, "delta", seq + 2, outside)?;

    page.done(json!({"op": "resync", "topic": "config"}))?;
    is_event(&page.next_event()?, "snapshot", seq + 2, snapshot(2))?;

    // The outcome in between is not sent, and the next snapshot counts it.
    page.done(json!({"op": "unsubscribe", "topics": ["config"]}))?;
    page.change(6, 16)?;
    page.done(json!({"op": "subscribe", "topics": ["config"]}))?;
    is_event(&page.next_event()?, "snapshot", seq + 3, snapshot(3))?;

    // A draft can hold a value of any type. The check refuses it for a setting of another type.
    for (n, seq, wrong) in [(8, seq + 4, json!("15")), (10, seq + 5, json!([]))] {
        page.change(n, wrong)?;
        let other_type = rejected(n + 1, "the setting does not take such a value");
        is_event(&page.next_event()?, "delta", seq, other_type)?;
        page.section_is(3, 16)?;
    }

    // A value that takes effect at the next start waits beside the one in force.
    let id = "market.option_bar_sessions";
    let saved = page.save(12, json!({id: 5}))?;
    let found = page.apply(13, is_text(part(&saved, "/draft_hash"))?)?;
    same(&found, accepted(13))?;
    let waiting = json!([{
        "field": id, "in_force": 10, "value": 5, "version": 4, "waits_for": "RESTART",
    }]);
    is_applied(&page.next_event()?, seq + 6, 13, 4, &waiting)?;
    page.done(json!({"op": "resync", "topic": "config"}))?;
    let state = json!({"version": 4, "waiting": waiting});
    is_event(&page.next_event()?, "snapshot", seq + 6, state)?;
    let found = page.request("config.section", json!({"section": "Instruments"}))?;
    same(part(&found, "/waiting"), waiting)?;
    same(part(&found, &format!("/values/{id}")), 10.into())
}

pub fn t_api_178_owner_finish_setup<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::start("t-api-178")?;
    page.create_owner()?;
    page.done(subscribe(&["mode"]))?;
    let (seq, data) = numbered(&page.next_event()?, "mode", "snapshot")?;
    same(&data, modes(false, false))?;
    let finish = |n: u32, show_again: bool| command(n, json!({"show_again": show_again}));
    let name = "owner.finish_setup";
    // The list is due until it is left in this start (ADR-0063).
    same(part(&page.status()?, "/owner/setup_due"), true.into())?;
    same(&page.request(name, finish(11, true))?, accepted(11))?;
    same(part(&page.status()?, "/owner/setup_due"), false.into())?;
    // No paper account is linked, so paper goes on without one.
    let mut on_the_simulator = modes(true, false);
    if let Some(route) = on_the_simulator.pointer_mut("/manual_route/paper") {
        *route = json!("SIM");
    }
    let found = page.next_event()?;
    is_event(&found, "mode", "delta", seq + 1, on_the_simulator.clone())?;
    // The list can come back at every start, and leaving it again changes no mode.
    same(&page.request(name, finish(12, false))?, accepted(12))?;
    same(part(&page.status()?, "/owner/setup_due"), false.into())?;
    same(&page.request("mode.get", json!({}))?, on_the_simulator)?;
    let found = page.request("safety.state", json!({}))?;
    same(&found, degraded(&[ReasonCode::PlatformNotReady]))
}

pub fn t_api_009_mode_get<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-009")?;
    let get = json!({});
    same(&page.request("mode.get", get.clone())?, modes(false, false))?;
    page.logout(1)?;
    is_not_logged_in(&page.request("mode.get", get)?, "mode.get")
}

pub fn t_api_011_mode_set_dry_run<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-011")?;
    let set = "mode.set_dry_run";
    let body = |environment: &str, enabled: bool, confirm: bool| json!({"environment": environment, "enabled": enabled, "confirm": confirm});
    // On asks nothing.
    let on = json!({"environment": "paper", "enabled": true});
    same(&page.request(set, command(1, on))?, accepted(1))?;
    same(
        &page.request(set, command(2, body("live", true, false)))?,
        accepted(2),
    )?;
    same(&page.request("mode.get", json!({}))?, modes(true, false))?;

    // No account is linked, so no order could go anywhere else.
    let entry = ReasonCode::VenueNotReady.entry().text;
    for (n, environment, account) in [
        (3, "paper", "The paper account"),
        (4, "live", "The live account"),
    ] {
        let found = page.request(set, command(n, body(environment, false, true)))?;
        let message = entry
            .replace("{venue}", account)
            .replace("{state}", "not linked");
        let evidence = json!({"venue": account, "state": "not linked"});
        is_refusal(&found, "VENUE_NOT_READY", &message, evidence)?;
        is_registered(&found)?;
    }
    // Live asks first.
    let found = page.request(set, command(5, body("live", false, false)))?;
    asks_first(
        &found,
        "Turning live Dry Run off",
        "LIVE",
        "AUTO: REAL ORDERS",
    )?;
    same(&page.request("mode.get", json!({}))?, modes(true, false))
}

pub fn t_api_012_mode_set_kill_switch<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-012")?;
    let set = "mode.set_kill_switch";
    let engage = json!({"engaged": true});
    same(&page.request(set, command(1, engage))?, accepted(1))?;
    same(&page.request("mode.get", json!({}))?, modes(false, true))?;
    let found = page.request(set, command(2, json!({"engaged": false})))?;
    let action = "Releasing the kill switch";
    asks_first(&found, action, "PAPER", "AUTO: PAPER ORDERS")?;
    same(&page.request("mode.get", json!({}))?, modes(false, true))?;
    let release = json!({"engaged": false, "confirm": true});
    same(&page.request(set, command(3, release))?, accepted(3))?;
    same(&page.request("mode.get", json!({}))?, modes(false, false))
}

pub fn t_api_144_topic_mode<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-144")?;
    page.done(subscribe(&["mode"]))?;
    let (seq, data) = numbered(&page.next_event()?, "mode", "snapshot")?;
    same(&data, modes(false, false))?;
    let engage = command(1, json!({"engaged": true}));
    same(&page.request("mode.set_kill_switch", engage)?, accepted(1))?;
    let found = page.next_event()?;
    is_event(&found, "mode", "delta", seq + 1, modes(false, true))?;
    page.done(json!({"op": "resync", "topic": "mode"}))?;
    let found = page.next_event()?;
    is_event(&found, "mode", "snapshot", seq + 1, modes(false, true))?;
    page.done(json!({"op": "unsubscribe", "topics": ["mode"]}))?;
    page.is_not_subscribed("mode")?;
    page.logout(2)?;
    is_not_logged_in(&page.call(subscribe(&["mode"]))?, "subscribe")
}

pub fn t_api_121_safety_state<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-121")?;
    let found = page.request("safety.state", json!({}))?;
    same(&found, degraded(&[ReasonCode::PlatformNotReady]))?;
    let engage = command(1, json!({"engaged": true}));
    same(&page.request("mode.set_kill_switch", engage)?, accepted(1))?;
    let both = [ReasonCode::KillSwitch, ReasonCode::PlatformNotReady];
    let found = page.request("safety.state", json!({}))?;
    same(&found, degraded(&both))
}

pub fn t_api_122_safety_resume<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-122")?;
    // Nothing has halted, so there is nothing to end, with a password or without one.
    let password = json!({"reauth": {"password": PASSWORD}});
    for (n, body) in [(1, password), (2, json!({}))] {
        let found = page.request("safety.resume", command(n, body))?;
        same(&found, unknown("halt", "HALTED"))?;
        is_registered(&found)?;
    }
    let found = page.request("safety.state", json!({}))?;
    same(&found, degraded(&[ReasonCode::PlatformNotReady]))
}

pub fn t_api_145_topic_safety<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-145")?;
    page.done(subscribe(&["safety"]))?;
    let (seq, data) = numbered(&page.next_event()?, "safety", "snapshot")?;
    same(&data, degraded(&[ReasonCode::PlatformNotReady]))?;
    let engage = command(1, json!({"engaged": true}));
    same(&page.request("mode.set_kill_switch", engage)?, accepted(1))?;
    let both = || degraded(&[ReasonCode::KillSwitch, ReasonCode::PlatformNotReady]);
    is_event(&page.next_event()?, "safety", "delta", seq + 1, both())?;
    page.done(json!({"op": "resync", "topic": "safety"}))?;
    is_event(&page.next_event()?, "safety", "snapshot", seq + 1, both())?;
    page.done(json!({"op": "unsubscribe", "topics": ["safety"]}))?;
    page.is_not_subscribed("safety")
}

pub fn t_api_073_alerts_inbox<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-073")?;
    let found = page.request("alerts.inbox", json!({"before": null}))?;
    same(&found, json!({"alerts": []}))?;
    page.change(1, 15)?;
    let found = page.first_alert()?;
    let (first, last) = (part(&found, "/first"), part(&found, "/last"));
    for time in [first, last] {
        // On the clocks of New York.
        let is_there = time.as_str().is_some_and(|time| {
            time.len() == 25 && (time.ends_with("-05:00") || time.ends_with("-04:00"))
        });
        if !is_there {
            return Err(different("a time in New York", time));
        }
    }
    let id = part(&found, "/alert_id");
    let text = "Your changed settings are stored as version 2. A value that waits for something \
                takes effect later, and the Config page says for what. Nothing to do";
    let expected = json!({
        "alert_id": id, "key": "config.version.activated.v1", "severity": "INFO", "text": text,
        "scope": {"kind": "platform"}, "first": first, "last": last, "times": 1,
        "closed": null, "acknowledged": null, "waits_for_owner": false,
    });
    same(&found, expected)?;
    // It is the only one, so the page behind it is empty.
    let found = page.request("alerts.inbox", json!({"before": id}))?;
    same(&found, json!({"alerts": []}))
}

pub fn t_api_074_alerts_ack<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::start("t-api-074")?;
    let id = page.recovers()?;
    for n in [10, 11] {
        let acknowledge = command(n, json!({"alert_id": id}));
        same(&page.request("alerts.ack", acknowledge)?, accepted(n))?;
    }
    let found = page.first_alert()?;
    same(part(&found, "/waits_for_owner"), json!(false))?;
    is_text(part(&found, "/acknowledged"))?;
    let status = page.request("system.status", json!({}))?;
    same(part(&status, "/alerts_waiting"), json!(0))?;
    let nobody = "019b76da-a87b-7f5a-875c-0000000000ff";
    let acknowledge = command(12, json!({"alert_id": nobody}));
    let found = page.request("alerts.ack", acknowledge)?;
    same(&found, unknown("alert", nobody))
}

pub fn t_api_162_topic_alerts<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::start("t-api-162")?;
    let id = page.recovers()?;
    page.done(subscribe(&["alerts"]))?;
    let (seq, data) = numbered(&page.next_event()?, "alerts", "snapshot")?;
    let mut alert = page.first_alert()?;
    same(&data, json!({"alerts": [alert]}))?;
    let acknowledge = command(10, json!({"alert_id": id}));
    same(&page.request("alerts.ack", acknowledge)?, accepted(10))?;
    let (_, told) = numbered(&page.next_event()?, "alerts", "delta")?;
    // It leaves the list by saying that it does not wait any more.
    if let Some(alert) = alert.as_object_mut() {
        let acknowledged = part(&told, "/acknowledged").clone();
        alert.insert("acknowledged".to_owned(), acknowledged);
        alert.insert("waits_for_owner".to_owned(), json!(false));
    }
    same(&told, alert)?;
    page.done(json!({"op": "resync", "topic": "alerts"}))?;
    let nothing = json!({"alerts": []});
    is_event(&page.next_event()?, "alerts", "snapshot", seq + 1, nothing)?;
    page.done(json!({"op": "unsubscribe", "topics": ["alerts"]}))?;
    page.is_not_subscribed("alerts")
}

pub fn t_api_079_health_summary<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-079")?;
    is_summary(&page.request("health.summary", json!({}))?)
}

/// Of a new install: nothing is linked, so nothing is ready and no price has an age.
fn is_summary(found: &Value) -> Result<(), Failure> {
    let needed = [
        ("ENGINE", None),
        ("FEED", Some("SPX")),
        ("FEED", Some("SPY")),
        ("FEED", Some("QQQ")),
    ];
    let (readiness, mut expected) = (part(found, "/readiness"), Vec::new());
    for (n, (item, id)) in needed.into_iter().enumerate() {
        let missing = part(readiness, &format!("/{n}/missing"));
        is_text(part(missing, "/reason_code"))?;
        let mut row = json!({"item": item, "missing": missing});
        if let (Some(id), Some(row)) = (id, row.as_object_mut()) {
            row.insert("id".to_owned(), json!(id));
        }
        expected.push(row);
    }
    same(readiness, json!(expected))?;
    same(part(found, "/doctor"), Value::Null)?;
    are_invariants(part(found, "/invariants"))
}

/// Each has its limits, and one that nothing measures says so and has no value. The free disk space
/// is that of the computer that runs the test, so only its form is known (25 §9).
fn are_invariants(found: &Value) -> Result<(), Failure> {
    let rows = found.as_array().filter(|rows| !rows.is_empty());
    let rows = rows.ok_or_else(|| different("the invariants", found))?;
    for row in rows {
        for field in ["/invariant", "/scope", "/tier", "/target", "/critical"] {
            is_text(part(row, field))?;
        }
    }
    let unmeasured = |name: &str| {
        let row = rows.iter().find(|row| part(row, "/invariant") == name);
        let reading = row.map_or(&Value::Null, |row| part(row, "/reading"));
        same(reading, json!({"level": "NOT_MEASURED"}))
    };
    let disk = rows
        .iter()
        .find(|row| part(row, "/invariant") == "disk_free_mb");
    let disk = disk.map_or(&Value::Null, |row| part(row, "/reading"));
    if part(disk, "/level") != "NOT_MEASURED" {
        let levels = ["ON_TARGET", "WARNING", "CRITICAL"];
        let level = is_text(part(disk, "/level"))?;
        is_text(part(disk, "/value"))?;
        levels
            .contains(&level)
            .then_some(())
            .ok_or_else(|| different("the level of the free disk space", disk))?;
    }
    unmeasured("clock_drift_ms")
}

pub fn t_api_080_health_invariants<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-080")?;
    let found = page.request("health.invariants", json!({}))?;
    let invariants = part(&found, "/invariants");
    are_invariants(invariants)?;
    same(&found, json!({ "invariants": invariants }))
}

pub fn t_api_081_health_latency<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-081")?;
    // No order has gone its way.
    same(
        &page.request("health.latency", json!({}))?,
        json!({"stages": []}),
    )
}

pub fn t_api_082_doctor_run<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-082")?;
    // The same command again is the same run.
    for _ in 0..2 {
        same(
            &page.request("doctor.run", command(1, json!({})))?,
            accepted(1),
        )?;
    }
    page.doctor_has_run().map(|_| ())
}

pub fn t_api_083_doctor_report<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-083")?;
    same(&page.request("doctor.report", json!({}))?, Value::Null)?;
    let run = page.request("doctor.run", command(1, json!({})))?;
    same(&run, accepted(1))?;
    is_report(&page.doctor_has_run()?)
}

/// The rows of 25 §9 that need no broker. What this build cannot measure has not passed. The free
/// disk space is that of the computer that runs the test, which has room for it.
fn is_report(found: &Value) -> Result<(), Failure> {
    is_text(part(found, "/ran"))?;
    let disk = part(found, "/checks/1/result");
    let room = if disk == "WARN" { "WARN" } else { "PASS" };
    let rows = [
        ("CLOCK_DRIFT", "FAIL"),
        ("DISK_FREE", room),
        ("SECRET_STORE", "PASS"),
        ("POWER", "FAIL"),
    ];
    for (n, (check, result)) in rows.into_iter().enumerate() {
        let row = part(found, &format!("/checks/{n}")).clone();
        let text = is_text(part(&row, "/found"))?;
        same(
            &row,
            json!({"check": check, "result": result, "found": text}),
        )?;
    }
    Ok(())
}

pub fn t_api_163_topic_health<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-163")?;
    page.done(subscribe(&["health"]))?;
    let (_, data) = numbered(&page.next_event()?, "health", "snapshot")?;
    is_summary(&data)?;
    let run = page.request("doctor.run", command(1, json!({})))?;
    same(&run, accepted(1))?;
    let told = page.find(|event| !part(event, "/data/doctor").is_null())?;
    let (_, data) = numbered(&told, "health", "delta")?;
    is_report(part(&data, "/doctor"))?;
    page.done(json!({"op": "resync", "topic": "health"}))?;
    let again = page.find(|event| part(event, "/kind") == "snapshot")?;
    let (_, again) = numbered(&again, "health", "snapshot")?;
    same(part(&again, "/doctor"), part(&data, "/doctor").clone())?;
    page.done(json!({"op": "unsubscribe", "topics": ["health"]}))?;
    page.is_not_subscribed("health")
}

pub fn t_api_164_topic_latency<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-164")?;
    page.done(subscribe(&["latency"]))?;
    let nothing = json!({"stages": []});
    let (_, data) = numbered(&page.next_event()?, "latency", "snapshot")?;
    same(&data, nothing.clone())?;
    page.done(json!({"op": "resync", "topic": "latency"}))?;
    let again = page.find(|event| part(event, "/kind") == "snapshot")?;
    let (_, data) = numbered(&again, "latency", "snapshot")?;
    same(&data, nothing)?;
    page.done(json!({"op": "unsubscribe", "topics": ["latency"]}))?;
    page.is_not_subscribed("latency")
}

/// The modes of a new install, with the two that can change in it.
fn modes(paper_dry_run: bool, kill_switch: bool) -> Value {
    json!({
        "environment": "paper",
        "dry_run": {"paper": paper_dry_run, "live": true},
        "manual_route": {"paper": "ACCOUNT", "live": "SIM"},
        "kill_switch": kill_switch,
        "automated_book": if paper_dry_run { "DRY" } else { "PAPER" },
    })
}

/// The safety state while these block the whole platform. No feed is live while no day is played,
/// so the entries on each traded instrument are blocked too (16 §7).
fn degraded(codes: &[ReasonCode]) -> Value {
    let blocks = codes.iter().map(|code| {
        let message = code.entry().text;
        json!({"scope": "PLATFORM", "reason_code": code.to_string(), "message": message})
    });
    let feeds = ["SPX", "SPY", "QQQ"].map(|key| {
        let message = ReasonCode::FeedStale.entry().text;
        let message = message.replace("{instrument}", key);
        let message = message.replace("{feed}", "DOWN");
        let code = ReasonCode::FeedStale.to_string();
        json!({"scope": "INSTRUMENT", "key": key, "reason_code": code, "message": message})
    });
    let blocks: Vec<_> = blocks.chain(feeds).collect();
    json!({"state": "DEGRADED", "blocks": blocks, "halt": null})
}

fn asks_first(
    found: &Value,
    action: &str,
    environment: &str,
    auto_orders: &str,
) -> Result<(), Failure> {
    let message = format!(
        "{action} lets new entries start again ({environment}, {auto_orders}, 0 active \
         strategies). Confirm it, or leave it as it is"
    );
    let evidence = json!({
        "action": action, "environment": environment, "auto_orders": auto_orders,
        "active_strategies": 0,
    });
    is_refusal(found, "CONFIRMATION_REQUIRED", &message, evidence)?;
    is_registered(found)
}

/// The sample day is the only market of this build. It has nothing of SPY and QQQ (33 §5).
pub fn t_api_020_market_quotes<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open_market("t-api-020")?;
    // In the order in which they are asked for.
    let request = json!({"symbols": ["VIX", "SPY", "SPX"]});
    let found = page.request("market.quotes", request)?;
    let vix = quote(part(&found, "/quotes/0"), "VIX")?;
    let spx = quote(part(&found, "/quotes/2"), "SPX")?;
    same(&found, json!({"quotes": [vix, no_quote("SPY"), spx]}))?;
    let none = page.request("market.quotes", json!({"symbols": []}))?;
    same(&none, json!({"quotes": []}))?;
    // One that this build does not know, and the others are not answered either.
    let found = page.request("market.quotes", json!({"symbols": ["SPX", "ES"]}))?;
    is_out_of_scope(&found, "instrument", "ES")
}

pub fn t_api_021_market_expiries<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open_market("t-api-021")?;
    for (symbol, expiries) in [("SPX", json!([EXPIRY])), ("SPY", json!([]))] {
        let found = page.request("market.expiries", json!({"symbol": symbol}))?;
        same(&found, json!({"symbol": symbol, "expiries": expiries}))?;
    }
    for (symbol, kind) in [("VIX", "underlying"), ("ES", "instrument")] {
        let found = page.request("market.expiries", json!({"symbol": symbol}))?;
        is_out_of_scope(&found, kind, symbol)?;
    }
    Ok(())
}

pub fn t_api_022_market_chain<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open_market("t-api-022")?;
    let of = |symbol: &str, expiry: &str| json!({"symbol": symbol, "expiry": expiry});
    let found = page.request("market.chain", of("SPX", EXPIRY))?;
    is_whole_chain(&found)?;
    let found = page.request("market.chain", of("SPX", "20270311"))?;
    same(&found, unknown("expiry", "20270311"))?;
    // Nobody says what is listed of an instrument without a feed.
    let found = page.request("market.chain", of("SPY", EXPIRY))?;
    let nothing = json!({
        "symbol": "SPY", "expiry": EXPIRY, "spot": null, "atm_strike": null, "quality": "DOWN",
        "greeks_age_ms": null, "strikes": [],
    });
    same(&found, nothing)?;
    let found = page.request("market.chain", of("VIX", EXPIRY))?;
    is_out_of_scope(&found, "underlying", "VIX")
}

pub fn t_api_023_market_bars<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open_market("t-api-023")?;
    let of = |symbol: &str, tf: &str| json!({"symbol": symbol, "tf": tf, "sessions": 2});
    for symbol in ["SPX", "VIX"] {
        let found = page.request("market.bars", of(symbol, "1d"))?;
        // The day begins shortly before the open, and the session of the day before is the newest.
        let count = chart(&found, symbol, &Value::Null, "1d")?;
        let newest = part(&found, &format!("/bars/{}/start", count.saturating_sub(1)));
        same(newest, json!("2027-03-09T08:30:00-06:00"))?;
    }
    // Without a feed there are no bars.
    let found = page.request("market.bars", of("SPY", "5m"))?;
    same(&chart(&found, "SPY", &Value::Null, "5m")?.into(), 0.into())?;
    let id = format!("SPXW:SPX:{EXPIRY}:5990:C");
    let of_contract = |id: &str, tf: &str| json!({"contract_id": id, "tf": tf, "sessions": 2});
    let found = page.request("market.bars", of_contract(&id, "2m"))?;
    // A session has 195 bars of two minutes.
    if chart(&found, "SPX", &json!(id), "2m")? < 195 {
        return Err(different("the bars of a session", part(&found, "/bars")));
    }

    is_invalid_shape(&page.request("market.bars", of_contract(&id, "1m"))?, "tf")?;
    let found = page.request("market.bars", of_contract("5990C", "2m"))?;
    is_invalid_shape(&found, "contract_id")?;
    let other = "SPXW:SPX:20270311:5990:C";
    let found = page.request("market.bars", of_contract(other, "2m"))?;
    same(&found, unknown("contract", other))?;
    is_out_of_scope(
        &page.request("market.bars", of("ES", "5m"))?,
        "instrument",
        "ES",
    )?;
    let found = page.request("market.bars", of_contract("ES:ES:20270310:5990:C", "2m"))?;
    is_out_of_scope(&found, "underlying", "ES")
}

pub fn t_api_123_market_history_readiness<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open_market("t-api-123")?;
    let readiness = |symbol: &str, ready_pct: Value, contracts: u32, source: Value| {
        json!({
            "symbol": symbol,
            "ready_pct": ready_pct,
            "gate_pct": "1.00",
            "entries_open": contracts > 0,
            "complete": contracts,
            "fillable": contracts,
            "filling": [],
            "gapped": [],
            "listed_late": [],
            "vendor_unavailable": [],
            "unfilled": [],
            "quiet": [],
            "oldest_incomplete": null,
            "source": source,
            "last_topup": null,
            "next_topup": null,
            "vog_ready": contracts,
            "vog_min_bars": 200,
            "moxy_ready": contracts,
            "moxy_min_bars": 35,
            "full_history": contracts,
            "window_sessions": 10,
        })
    };
    // The call and the put of each strike, and the sample day is invented.
    let instruments = [
        readiness("SPX", json!("1.00"), 22, json!("synthetic")),
        readiness("SPY", Value::Null, 0, Value::Null),
        readiness("QQQ", Value::Null, 0, Value::Null),
    ];
    let found = page.request("market.history_readiness", json!({}))?;
    same(&found, json!({"instruments": instruments}))
}

pub fn t_api_116_market_intelligence<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open_market("t-api-116")?;
    let found = page.request("market.intelligence", json!({"symbol": "SPX"}))?;
    let of = |at: &str| part(&found, at);
    let value = |at: &str| -> Result<Value, Failure> {
        let value = of(&format!("{at}/value"));
        Ok(json!({"value": is_decimal(value)?}))
    };
    let one_of = |at: &str, words: &[&str]| is_one_of(of(at), words).cloned();
    let lean = |at: &str| one_of(at, &["BULL", "BEAR", "NEUTRAL"]);
    let vote = |at: &str| is_count(of(at)).map(Value::from);
    let strikes = |at: &str, field: &str| -> Result<Value, Failure> {
        let mut strikes = Vec::new();
        for found in list(of(at))? {
            let strike = is_decimal(part(found, "/strike"))?;
            let figure = is_decimal(part(found, &format!("/{field}")))?;
            strikes.push(json!({"strike": strike, field: figure}));
        }
        Ok(strikes.into())
    };
    let expected = json!({
        "symbol": "SPX",
        "instruments": ["SPX"],
        "now": is_local_time(of("/now"))?,
        "expiry": EXPIRY,
        "spot": is_decimal(of("/spot"))?,
        "currency": "USD",
        "signal": {
            "lean": lean("/signal/lean")?,
            "enough": false,
            "voted": vote("/signal/voted")?,
            "up": vote("/signal/up")?,
            "neither": vote("/signal/neither")?,
            "down": vote("/signal/down")?,
        },
        "iv": {
            "call_iv": value("/iv/call_iv")?,
            "put_iv": value("/iv/put_iv")?,
            "atm_iv": value("/iv/atm_iv")?,
            "realised": {"value": {
                "value": is_decimal(of("/iv/realised/value/value"))?,
                "sessions": 20,
            }},
            "iv_to_realised": value("/iv/iv_to_realised")?,
            "favours": {
                "value": one_of("/iv/favours/value", &["BUYERS", "SELLERS", "FAIR"])?,
            },
            "iv_rank": is_unknown(of("/iv/iv_rank"))?,
            "spread": value("/iv/spread")?,
            "gamma": value("/iv/gamma")?,
            "theta": value("/iv/theta")?,
            "vega": value("/iv/vega")?,
        },
        "expected_move": {"value": {
            "amount": is_decimal(of("/expected_move/value/amount"))?,
            "low": is_decimal(of("/expected_move/value/low"))?,
            "high": is_decimal(of("/expected_move/value/high"))?,
            "pct": is_decimal(of("/expected_move/value/pct"))?,
            "prior_close": value("/expected_move/value/prior_close")?,
            "lean": {"value": lean("/expected_move/value/lean/value")?},
        }},
        // The day has no trades of options.
        "put_call": is_unknown(of("/put_call"))?,
        "gamma": {"value": {
            "currency": "USD",
            "net_gex": is_decimal(of("/gamma/value/net_gex"))?,
            "regime": {"value": one_of("/gamma/value/regime/value", &["SHORT", "LONG"])?},
            "call_wall": is_decimal(of("/gamma/value/call_wall"))?,
            "put_wall": is_decimal(of("/gamma/value/put_wall"))?,
            "top_calls": strikes("/gamma/value/top_calls", "gex")?,
        }},
        "zones": {
            "max_pain": value("/zones/max_pain")?,
            "atm_gamma": value("/zones/atm_gamma")?,
            "resistance": {"value": strikes("/zones/resistance/value", "gamma")?},
            "support": {"value": strikes("/zones/support/value", "gamma")?},
            "lean": {"value": lean("/zones/lean/value")?},
        },
        // It needs more than an hour of the session.
        "moxy": {
            "calls": is_unknown(of("/moxy/calls"))?,
            "puts": is_unknown(of("/moxy/puts"))?,
            "lean": is_unknown(of("/moxy/lean"))?,
        },
    });
    same(&found, expected)?;
    page.needs_an_underlying("market.intelligence")
}

pub fn t_api_117_market_strikes<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open_market("t-api-117")?;
    let found = page.request("market.strikes", json!({"symbol": "SPX"}))?;
    let strikes = |symbol: &str, zone: &str, atm_strike: Value, strikes: Vec<Value>| {
        json!({
            "symbol": symbol,
            "currency": "USD",
            "zone": zone,
            "atm_strike": atm_strike,
            "min_bars": 200,
            "instruments": ["SPX"],
            "strikes": strikes,
        })
    };
    let sides = STRIKES
        .iter()
        .flat_map(|strike| [("CALL", "C"), ("PUT", "P")].map(|side| (strike, side)));
    let mut histories = Vec::new();
    for (at, (strike, (side, right))) in sides.enumerate() {
        histories.push(json!({
            "contract_id": format!("SPXW:SPX:{EXPIRY}:{strike}:{right}"),
            "side": side,
            "strike": format!("{strike}.00"),
            "state": "COMPLETE",
            "bars": is_count(part(&found, &format!("/strikes/{at}/bars")))?,
        }));
    }
    let atm_strike = is_decimal(part(&found, "/atm_strike"))?.into();
    same(
        &found,
        strikes("SPX", "America/Chicago", atm_strike, histories),
    )?;
    let found = page.request("market.strikes", json!({"symbol": "SPY"}))?;
    same(
        &found,
        strikes("SPY", "America/New_York", Value::Null, Vec::new()),
    )?;
    page.needs_an_underlying("market.strikes")
}

pub fn t_api_118_market_context<T: Transport>() -> Result<(), Failure> {
    is_market_context::<T>("t-api-118", "market.context")
}

pub fn t_api_026_tracking_market_context<T: Transport>() -> Result<(), Failure> {
    is_market_context::<T>("t-api-026", "tracking.market_context")
}

/// Two pages ask for the same thing under the names of their own.
fn is_market_context<T: Transport>(test: &str, operation: &str) -> Result<(), Failure> {
    let mut page = Page::<T>::open_market(test)?;
    let found = page.request(operation, json!({"symbol": "SPX"}))?;
    let decimal = |at: &str| is_decimal(part(&found, at));
    let buckets = ["under_15", "15_to_20", "20_to_25", "from_25"];
    let expected = json!({
        "symbol": "SPX",
        "vix": {
            "value": decimal("/vix/value")?,
            "regime": is_one_of(part(&found, "/vix/regime"), &buckets)?,
        },
        "expected_move": {
            "amount": decimal("/expected_move/amount")?,
            "low": decimal("/expected_move/low")?,
            "high": decimal("/expected_move/high")?,
        },
        // They need more than an hour of the session.
        "moxy_calls": null,
        "moxy_puts": null,
        "strikes_ready": 22,
        "strikes_total": 22,
    });
    same(&found, expected)?;
    page.needs_an_underlying(operation)
}

pub fn t_api_024_market_feed_health<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open_market("t-api-024")?;
    let feed = |symbol: &str, quality: &str| json!({"symbol": symbol, "quality": quality});
    let feeds = [
        feed("SPX", "LIVE"),
        feed("SPY", "DOWN"),
        feed("QQQ", "DOWN"),
        feed("VIX", "LIVE"),
    ];
    let found = page.request("market.feed_health", json!({}))?;
    same(&found, json!({"instruments": feeds}))
}

pub fn t_api_147_topic_quotes<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open_market("t-api-147")?;
    let (spx, vix) = ("quotes:SPX", "quotes:VIX");
    page.done(subscribe(&[spx]))?;
    let (seq, data) = page.snapshot_of(spx)?;
    same(&data, quote(&data, "SPX")?)?;
    let (_, data) = page.delta_of(spx, seq)?;
    same(&data, quote(&data, "SPX")?)?;

    // Several topics in one call, and one of them is open already. Each begins with its snapshot.
    page.done(subscribe(&[vix, spx]))?;
    let first = page.find(|event| part(event, "/kind") == "snapshot")?;
    let (one, other) = match part(&first, "/topic") == spx {
        true => ("SPX", vix),
        false => ("VIX", spx),
    };
    let (_, data) = numbered(&first, &format!("quotes:{one}"), "snapshot")?;
    same(&data, quote(&data, one)?)?;
    page.snapshot_of(other)?;
    // Neither of the two has ended the other.
    for topic in [spx, vix] {
        page.done(json!({"op": "resync", "topic": topic}))?;
        page.snapshot_of(topic)?;
    }

    // Each one ends by itself, and one that is refused changes none of them.
    page.done(json!({"op": "unsubscribe", "topics": [spx]}))?;
    page.is_not_subscribed(spx)?;
    let found = page.call(subscribe(&["quotes:SPX", "quotes:ES"]))?;
    is_out_of_scope(&found, "instrument", "ES")?;
    page.is_not_subscribed(spx)?;
    page.done(json!({"op": "resync", "topic": vix}))?;
    page.snapshot_of(vix)?;
    // One that has no feed is shown as `market.quotes` shows it, and the other one with it.
    page.done(subscribe(&["quotes:QQQ", spx]))?;
    same(&page.snapshot_of("quotes:QQQ")?.1, no_quote("QQQ"))?;
    page.done(json!({"op": "resync", "topic": spx}))?;
    page.snapshot_of(spx)?;

    // The end of the session ends them, as it does every topic.
    page.logout(1)?;
    is_not_logged_in(&page.call(subscribe(&[vix]))?, "subscribe")?;
    let resync = json!({"op": "resync", "topic": vix});
    is_not_logged_in(&page.call(resync)?, "resync")
}

pub fn t_api_148_topic_chain<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open_market("t-api-148")?;
    let topic = format!("chain:SPX:{EXPIRY}");
    page.done(subscribe(&[&topic]))?;
    let (seq, data) = page.snapshot_of(&topic)?;
    is_whole_chain(&data)?;
    let (_, data) = page.delta_of(&topic, seq)?;
    let strikes = chain(&data)?;
    // Only what changed, and something did.
    if strikes.is_empty() || strikes.len() == STRIKES.len() {
        return Err(different("some strikes", part(&data, "/strikes")));
    }
    // A second subscription ends the first one, so no number comes twice.
    page.done(subscribe(&[&topic]))?;
    let (seq, _) = page.snapshot_of(&topic)?;
    let (seq, _) = page.delta_of(&topic, seq)?;
    page.delta_of(&topic, seq)?;
    let found = page.call(subscribe(&["chain:SPX:20270311"]))?;
    same(&found, unknown("expiry", "20270311"))?;
    let found = page.call(subscribe(&[&format!("chain:VIX:{EXPIRY}")]))?;
    is_out_of_scope(&found, "underlying", "VIX")?;
    page.done(json!({"op": "resync", "topic": topic}))?;
    is_whole_chain(&page.snapshot_of(&topic)?.1)
}

/// A new bar comes minutes later, so a delta is a matter of the engine's own tests.
pub fn t_api_149_topic_bars<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open_market("t-api-149")?;
    let id = format!("SPXW:SPX:{EXPIRY}:5990:P");
    let (of_day, of_put) = ("bars:SPX:1d", format!("bars:{id}:2m"));
    page.done(subscribe(&[of_day, &of_put, "bars:SPY:5m"]))?;
    let (_, data) = page.snapshot_of(of_day)?;
    let days = chart(&data, "SPX", &Value::Null, "1d")?;
    if days < 20 {
        return Err(different("more days", part(&data, "/bars")));
    }
    page.done(json!({"op": "resync", "topic": of_put}))?;
    let (_, data) = page.snapshot_of(&of_put)?;
    // More than those of one session.
    if chart(&data, "SPX", &json!(id), "2m")? <= 195 {
        return Err(different("more bars", part(&data, "/bars")));
    }
    page.done(json!({"op": "resync", "topic": "bars:SPY:5m"}))?;
    let (_, data) = page.snapshot_of("bars:SPY:5m")?;
    same(&chart(&data, "SPY", &Value::Null, "5m")?.into(), 0.into())?;

    // Another time frame is another topic, and a refusal ends none of them.
    page.done(json!({"op": "unsubscribe", "topics": [of_day]}))?;
    page.is_not_subscribed(of_day)?;
    let other = "SPXW:SPX:20270311:5990:C";
    let found = page.call(subscribe(&[&format!("bars:{other}:2m")]))?;
    same(&found, unknown("contract", other))?;
    is_invalid_shape(&page.call(subscribe(&[&format!("bars:{id}:1m")]))?, "tf")?;
    is_out_of_scope(&page.call(subscribe(&["bars:ES:1m"]))?, "instrument", "ES")?;
    page.done(json!({"op": "resync", "topic": of_put}))?;
    page.snapshot_of(&of_put)?;

    page.logout(1)?;
    is_not_logged_in(&page.call(subscribe(&[of_day]))?, "subscribe")
}

pub fn t_api_139_player_sessions<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-139")?;
    let found = page.request("player.sessions", json!({}))?;
    let sample_day = json!({"session": SAMPLE_DAY, "kind": "SYNTHETIC", "date": EXPIRY});
    same(&found, json!({"sessions": [sample_day]}))?;
    page.logout(1)?;
    let found = page.request("player.sessions", json!({}))?;
    is_not_logged_in(&found, "player.sessions")
}

pub fn t_api_140_player_control<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-140")?;
    let needs_a_session = |found: &Value, action: &str| {
        let message = "No sample day or recorded session is open. Choose one first";
        is_refusal(
            found,
            "NOT_SIMULATOR_MODE",
            message,
            json!({"action": action}),
        )
    };
    for (n, action) in (1..).zip(["PLAY", "PAUSE", "STEP", "LEAVE"]) {
        let found = page.request("player.control", command(n, json!({"action": action})))?;
        needs_a_session(&found, action)?;
    }
    // What a LOAD lacks, or has in a way that cannot be played.
    let with = |field: &str, value: Value| {
        let mut load = load();
        if let Some(field) = load.get_mut(field) {
            *field = value;
        }
        load
    };
    let without = json!({"action": "LOAD", "session": SAMPLE_DAY, "runs": "SHIPPED"});
    for (n, body, field) in [
        (5, without, "body"),
        (6, with("start_capital", json!("0")), "body"),
        (7, with("start_capital", json!(25_000)), "body"),
        (8, with("runs", json!("OWN")), "runs"),
        (9, json!({"action": "PLAY", "session": SAMPLE_DAY}), "body"),
    ] {
        let found = page.request("player.control", command(n, body))?;
        is_invalid_shape(&found, field)?;
    }
    let other = command(10, with("session", json!("another")));
    let found = page.request("player.control", other)?;
    same(&found, unknown("session", "another"))?;
    page.change(11, 15)?;

    // The locked page shows the session and the way out of it (33 §5, point 4).
    let owner = |due: bool| json!({"state": "PRESENT", "earlier_install": false, "setup_due": due});
    let normal = json!({"data_state": "READY", "owner": owner(true), "alerts_waiting": 0});
    // While it is played the set-up list is not due (ADR-0063).
    let mut played = json!({"data_state": "READY", "owner": owner(false), "alerts_waiting": 0});
    if let Some(status) = played.as_object_mut() {
        let session = json!({"session": SAMPLE_DAY, "kind": "SYNTHETIC"});
        status.insert("session".to_owned(), session);
    }
    same(&page.status()?, normal.clone())?;
    page.control(13, load())?;
    // The engine that plays it is another one, and it asks for the sign-in.
    page.is_locked()?;
    same(&page.status()?, played.clone())?;
    same(&page.login(14, PASSWORD)?, accepted(14))?;
    page.section_is(1, 14)?;
    let save = page.save(15, json!({"backups.keep": 16}))?;
    let another = page.request("player.control", command(23, load()))?;
    for (refused, operation) in [(save, "config.save_draft"), (another, "player.control")] {
        let message = "This cannot be changed while a session is played. Leave the session first, \
                       or quit the app and open it again";
        let evidence = json!({"operation": operation, "session": SAMPLE_DAY});
        is_refusal(&refused, "SESSION_LOADED", message, evidence)?;
    }
    for (n, action) in (16..).zip(["PLAY", "PAUSE", "STEP"]) {
        page.control(n, json!({"action": action}))?;
    }

    // The way out needs no sign-in, and what the owner had is there again.
    same(&page.status()?, played.clone())?;
    page.logout(19)?;
    same(&page.status()?, played)?;
    page.control(20, json!({"action": "LEAVE"}))?;
    page.is_locked()?;
    same(&page.status()?, normal)?;
    is_offered(&page.login(21, PASSWORD)?, 21)?;
    page.section_is(2, 15)?;
    let play = command(22, json!({"action": "PLAY"}));
    needs_a_session(&page.request("player.control", play)?, "PLAY")
}

pub fn t_api_167_topic_player<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-167")?;
    page.done(subscribe(&["player"]))?;
    let nothing = json!({"loaded": null});
    is_event(&page.next_event()?, "player", "snapshot", 0, nothing)?;
    page.open_session()?;
    page.done(subscribe(&["player"]))?;
    let state = |playing: bool| {
        json!({"loaded": {
            "session": SAMPLE_DAY,
            "kind": "SYNTHETIC",
            "date": EXPIRY,
            "start_capital": "25000.00",
            "runs": "SHIPPED",
            "position": "2027-03-10T09:29:00.000-05:00",
            "playing": playing,
            "over": false,
            "broker_unwatched": false,
        }})
    };
    let (seq, data) = page.snapshot_of("player")?;
    same(&data, state(false))?;
    page.control(1, json!({"action": "PLAY"}))?;
    same(&page.delta_of("player", seq)?.1, state(true))?;
    page.logout(2)?;
    is_not_logged_in(&page.call(subscribe(&["player"]))?, "subscribe")
}

pub fn t_api_157_topic_events<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-157")?;
    // The name of the record and what it shows. Its id and its time are of this run.
    let shown = |found: &Value, event: &str, facts: Value| {
        let at = is_text(part(found, "/at"))?;
        let has_zone = ["-05:00", "-04:00"].iter().any(|zone| at.ends_with(zone));
        if at.len() != "2027-03-10T09:29:00.000-05:00".len() || !has_zone {
            return Err(different("a time in New York", part(found, "/at")));
        }
        let expected = json!({
            "event_id": is_text(part(found, "/event_id"))?,
            "at": at,
            "event": event,
            "trade_id": null,
            "order_id": null,
            "facts": facts,
            "reject": null,
        });
        same(found, expected)
    };
    let version = |number: u64, cause: &str| {
        json!([
            {"name": "number", "value": {"kind": "COUNT", "value": number}},
            {"name": "cause", "value": {"kind": "TEXT", "value": cause}},
        ])
    };
    page.done(subscribe(&["events"]))?;
    let (seq, data) = page.snapshot_of("events")?;
    // The newest one first: the owner, and before them the settings of the first start.
    let events = list(part(&data, "/events"))?;
    let [owner, .., first] = events.as_slice() else {
        return Err(different("the events of a first run", &data));
    };
    shown(owner, "OwnerProfileChanged", json!([]))?;
    shown(first, "ConfigVersionApplied", version(1, "DEFAULTS"))?;
    page.change(1, 15)?;
    let (_, data) = page.delta_of("events", seq)?;
    shown(&data, "ConfigVersionApplied", version(2, "OWNER_EDIT"))?;
    page.logout(3)?;
    is_not_logged_in(&page.call(subscribe(&["events"]))?, "subscribe")
}

pub fn t_apireq_010_every_operation<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::start("t-apireq-010")?;
    // The functions above.
    let tested = json!([
        "T-API-006",
        "T-API-005",
        "T-API-007",
        "T-API-008",
        "T-API-169",
        "T-API-143",
        "T-API-001",
        "T-API-180",
        "T-API-175",
        "T-API-176",
        "T-API-177",
        "T-API-178",
        "T-API-002",
        "T-API-003",
        "T-API-064",
        "T-API-065",
        "T-API-066",
        "T-API-067",
        "T-API-068",
        "T-API-069",
        "T-API-070",
        "T-API-071",
        "T-API-072",
        "T-API-165",
        "T-API-009",
        "T-API-011",
        "T-API-012",
        "T-API-144",
        "T-API-121",
        "T-API-122",
        "T-API-145",
        "T-API-073",
        "T-API-074",
        "T-API-162",
        "T-API-079",
        "T-API-080",
        "T-API-081",
        "T-API-082",
        "T-API-083",
        "T-API-163",
        "T-API-164",
        "T-API-020",
        "T-API-021",
        "T-API-022",
        "T-API-023",
        "T-API-024",
        "T-API-123",
        "T-API-116",
        "T-API-117",
        "T-API-118",
        "T-API-026",
        "T-API-147",
        "T-API-148",
        "T-API-149",
        "T-API-037",
        "T-API-038",
        "T-API-039",
        "T-API-040",
        "T-API-041",
        "T-API-168",
        "T-API-029",
        "T-API-030",
        "T-API-031",
        "T-API-032",
        "T-API-033",
        "T-API-095",
        "T-API-094",
        "T-API-042",
        "T-API-043",
        "T-API-044",
        "T-API-115",
        "T-API-045",
        "T-API-046",
        "T-API-150",
        "T-API-151",
        "T-API-153",
        "T-API-154",
        "T-API-155",
        "T-API-054",
        "T-API-129",
        "T-API-055",
        "T-API-056",
        "T-API-158",
        "T-API-159",
        "T-API-057",
        "T-API-047",
        "T-API-061",
        "T-API-130",
        "T-API-013",
        "T-API-185",
        "T-API-098",
        "T-API-099",
        "T-API-179",
        "T-API-100",
        "T-API-101",
        "T-API-102",
        "T-API-103",
        "T-API-104",
        "T-API-119",
        "T-API-105",
        "T-API-106",
        "T-API-107",
        "T-API-108",
        "T-API-109",
        "T-API-110",
        "T-API-111",
        "T-API-112",
        "T-API-160",
        "T-API-139",
        "T-API-140",
        "T-API-167",
        "T-API-157"
    ]);
    same(&OPERATIONS.iter().map(|o| o.test_id).collect(), tested)?;
    for is_locked in [true, false] {
        if !is_locked {
            page.create_owner()?;
        }
        for operation in OPERATIONS {
            // What is no object is refused with the name of the envelope that this kind has.
            let field = match operation.kind {
                OperationKind::Query => "request",
                OperationKind::Command => "command",
                OperationKind::Event => continue,
            };
            let found = page.request(operation.name, json!([]))?;
            // The session comes before the shape.
            if is_locked && !WHILE_LOCKED.contains(&operation.name) {
                is_not_logged_in(&found, operation.name)?;
            } else {
                is_invalid_shape(&found, field)?;
            }
        }
        for call in ["subscribe", "resync"] {
            let found = page.call(json!({"op": call}))?;
            if is_locked {
                is_not_logged_in(&found, call)?;
            } else {
                is_invalid_shape(&found, "request")?;
            }
        }
        for call in [
            json!({"op": "unsubscribe"}),
            json!({"op": "heartbeat", "more": 1}),
        ] {
            is_invalid_shape(&page.call(call)?, "request")?;
        }
        page.done(json!({"op": "heartbeat"}))?;
    }
    Ok(())
}

pub fn t_a_018_refusals<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-a-018")?;
    let create = "owner.create";
    let confirm = "owner.confirm_recovery_code";
    let login = "session.login";
    let logout = "session.logout";
    let save = "config.save_draft";
    let apply = "config.apply";
    let section = "Updates & Backups";
    for (operation, request, field) in [
        ("system.version", json!({"more": 1}), "request"),
        ("system.status", json!({"more": 1}), "request"),
        (create, command(1, json!({"password": PASSWORD})), "body"),
        (confirm, command(1, json!({"recovery_code": 1})), "body"),
        (login, command(1, json!({"password": null})), "body"),
        // The account has no name.
        (
            login,
            command(1, json!({"password": PASSWORD, "username": "owner"})),
            "body",
        ),
        (logout, command(1, json!({"more": 1})), "body"),
        ("config.section", json!({}), "request"),
        (
            "config.section",
            json!({"section": section, "more": 1}),
            "request",
        ),
        (save, json!({}), "command_id"),
        (
            save,
            json!({"command_id": id(1).to_uppercase()}),
            "command_id",
        ),
        (save, json!({"command_id": id(1)}), "idempotency_key"),
        (save, with_key("none"), "idempotency_key"),
        // Of the right length, but in capital letters or with a wrong character.
        (save, with_key(&"A".repeat(64)), "idempotency_key"),
        (apply, with_key(&"g".repeat(64)), "idempotency_key"),
        (save, with_more(json!({"values": {}})), "more"),
        (apply, with_more(json!({"draft_hash": DRAFT_15})), "more"),
        // A draft and an apply name no section.
        (
            save,
            command(1, json!({"section": section, "values": {}})),
            "body",
        ),
        (
            save,
            command(1, json!({"values": {"backups.keep": 15.5}})),
            "body",
        ),
        (apply, json!({}), "command_id"),
        (
            apply,
            command(1, json!({"section": section, "draft_hash": DRAFT_15})),
            "body",
        ),
        ("config.validate", command(1, json!({})), "body"),
        // A check is of a draft or of a rollback, and never of both.
        (
            "config.validate",
            command(
                1,
                json!({"draft_hash": DRAFT_15, "rollback_to": 1, "values": {}}),
            ),
            "body",
        ),
        // Without the version that the owner compared with.
        (
            "config.rollback",
            command(1, json!({"version": 1, "values": {}})),
            "body",
        ),
        ("config.versions", json!({"more": 1}), "request"),
        ("config.export", json!({"more": 1}), "request"),
        ("config.import", command(1, json!({"values": {}})), "body"),
        // One entry of the new password is not enough, and a code is no part of a change by it.
        (
            "owner.set_password",
            command(
                1,
                json!({"password": NEW, "reauth": {"password": PASSWORD}}),
            ),
            "body",
        ),
        (
            "owner.recover",
            command(1, json!({"password": NEW, "password_again": NEW})),
            "body",
        ),
        (
            "owner.new_recovery_code",
            command(1, json!({"password": PASSWORD})),
            "body",
        ),
        ("owner.finish_setup", command(1, json!({})), "body"),
        ("mode.get", json!({"environment": "paper"}), "request"),
        ("safety.state", json!({"more": 1}), "request"),
        ("alerts.inbox", json!({"after": null}), "request"),
        ("alerts.inbox", json!({"before": "x"}), "request"),
        ("alerts.ack", command(1, json!({})), "body"),
        ("health.summary", json!({"more": 1}), "request"),
        ("health.invariants", json!({"more": 1}), "request"),
        ("health.latency", json!({"more": 1}), "request"),
        ("doctor.run", command(1, json!({"more": 1})), "body"),
        ("doctor.report", json!({"more": 1}), "request"),
        // A Dry Run command that does not say on or off was once taken for "on" (L-18).
        (
            "mode.set_dry_run",
            command(1, json!({"environment": "live"})),
            "body",
        ),
        (
            "mode.set_dry_run",
            command(1, json!({"environment": "both", "enabled": true})),
            "body",
        ),
        ("mode.set_kill_switch", command(1, json!({})), "body"),
        ("safety.resume", command(1, json!({"reauth": {}})), "body"),
        ("player.sessions", json!({"more": 1}), "request"),
        ("player.control", json!({}), "command_id"),
        (
            "player.control",
            command(1, json!({"action": "GO"})),
            "body",
        ),
        ("market.quotes", json!({}), "request"),
        ("market.quotes", json!({"symbols": "SPX"}), "request"),
        ("market.expiries", json!({"symbols": ["SPX"]}), "request"),
        ("market.chain", json!({"symbol": "SPX"}), "request"),
        (
            "market.chain",
            json!({"symbol": "SPX", "expiry": "2027-03-10"}),
            "request",
        ),
        ("market.feed_health", json!({"symbol": "SPX"}), "request"),
        (
            "market.bars",
            json!({"symbol": "SPX", "tf": "5m"}),
            "request",
        ),
        (
            "market.bars",
            json!({"symbol": "SPX", "tf": "3m", "sessions": 1}),
            "request",
        ),
        (
            "market.bars",
            json!({"symbol": "SPX", "tf": "5m", "sessions": 0}),
            "request",
        ),
        (
            "market.history_readiness",
            json!({"symbol": "SPX"}),
            "request",
        ),
        ("market.intelligence", json!({}), "request"),
        ("market.strikes", json!({"symbol": 1}), "request"),
        ("market.context", json!({"symbol": null}), "request"),
        (
            "tracking.market_context",
            json!({"symbols": ["SPX"]}),
            "request",
        ),
        ("studio.catalogue", json!({"version": 1}), "request"),
        ("studio.templates", json!({"kind": "SCANNER"}), "request"),
        ("studio.definitions", json!({"state": "LIVE"}), "request"),
        ("studio.definition", json!({}), "request"),
        ("studio.archive_impact", json!({"id": 1}), "request"),
        (
            "studio.create",
            command(1, json!({"template": "x", "name": "Mine"})),
            "body",
        ),
        ("studio.duplicate", command(1, json!({})), "body"),
        (
            "studio.save_draft",
            command(1, json!({"id": "x", "base_version": null, "body": {}})),
            "body",
        ),
        ("studio.rename", command(1, json!({"id": "x"})), "body"),
        (
            "studio.discard_draft",
            command(1, json!({"id": "x", "version": 1})),
            "body",
        ),
        ("studio.validate", command(1, json!({"id": "x"})), "body"),
        (
            "studio.preview",
            command(1, json!({"id": "x", "draft_version": 1})),
            "body",
        ),
        (
            "studio.apply",
            command(1, json!({"id": "x", "base_version": 1})),
            "body",
        ),
        (
            "studio.pause",
            command(1, json!({"id": "x", "version": "1"})),
            "body",
        ),
        ("studio.resume", command(1, json!({"id": "x"})), "body"),
        ("studio.archive", command(1, json!({"ids": []})), "body"),
        (
            "studio.restore",
            command(1, json!({"id": "x", "password": PASSWORD})),
            "body",
        ),
    ] {
        let found = page.request(operation, request)?;
        is_invalid_shape(&found, field)?;
        is_registered(&found)?;
    }
    for call in [
        json!({"op": "subscribe", "topics": ["wealth"]}),
        json!({"op": "unsubscribe", "topics": ["wealth"]}),
        json!({"op": "resync", "topic": "wealth"}),
        json!({"op": "subscribe", "topics": ["config"], "more": 1}),
        // These have a key.
        json!({"op": "subscribe", "topics": ["config", "quotes"]}),
        json!({"op": "subscribe", "topics": ["chain:SPX"]}),
        json!({"op": "resync", "topic": "chain:SPX:2027-03-10"}),
        json!({"op": "subscribe", "topics": ["bars:SPX"]}),
        json!({"op": "subscribe", "topics": ["bars:SPX:3m"]}),
        // These have none.
        json!({"op": "subscribe", "topics": ["player:SPX"]}),
        json!({"op": "subscribe", "topics": ["events:SPX"]}),
    ] {
        let found = page.call(call)?;
        is_invalid_shape(&found, "request")?;
        is_registered(&found)?;
    }

    let found = page.request("config.section", json!({"section": "None"}))?;
    same(&found, unknown("section", "None"))?;
    is_registered(&found)?;
    let found = page.apply(1, "none")?;
    same(&found, no_draft("none"))?;
    is_registered(&found)?;

    // The one refusal that comes as an event.
    page.done(json!({"op": "subscribe", "topics": ["config"]}))?;
    page.next_event()?;
    page.change(2, 2)?;
    let event = page.next_event()?;
    let code = json!("CONFIG_VALIDATION_FAILED");
    same(part(&event, "/data/reason_code"), code)?;
    is_registered(part(&event, "/data"))
}

/// The page's side of a transport.
struct Page<T>(T);

impl<T: Transport> Page<T> {
    /// On a first run, so the app is locked.
    fn start(test: &str) -> Result<Self, Failure> {
        T::start(test).map(Self).map_err(Failure::Transport)
    }

    /// With an owner whose session is open.
    fn open(test: &str) -> Result<Self, Failure> {
        let mut page = Self::start(test)?;
        page.create_owner()?;
        Ok(page)
    }

    /// `system.status` without its sessions, which are those of the calendar now and are looked at here.
    fn status(&mut self) -> Result<Value, Failure> {
        let mut found = self.request("system.status", json!({}))?;
        let sessions = part(&found, "/sessions/instruments");
        let ids = list(sessions)?.iter().map(|it| part(it, "/id"));
        same(
            &json!(ids.collect::<Vec<_>>()),
            json!(["SPX", "SPY", "QQQ", "VIX"]),
        )?;
        if let Some(status) = found.as_object_mut() {
            status.remove("sessions");
        }
        Ok(found)
    }

    /// The same while the sample day is played, once its first prices are there.
    fn open_market(test: &str) -> Result<Self, Failure> {
        let mut page = Self::open(test)?;
        page.open_session()?;
        page.control(82, json!({"action": "PLAY"}))?;
        page.done(subscribe(&["quotes:SPX"]))?;
        page.find(|event| part(event, "/data/quality") == "LIVE")?;
        page.done(json!({"op": "unsubscribe", "topics": ["quotes:SPX"]}))?;
        Ok(page)
    }

    /// Loads the sample day, which then stands still, and signs in there. A run offers no recovery
    /// code: its confirmation would change what is the owner's.
    fn open_session(&mut self) -> Result<(), Failure> {
        self.control(80, load())?;
        same(&self.login(81, PASSWORD)?, accepted(81))
    }

    /// The newest alert, or the one that waits. An alert comes a moment after its record.
    fn first_alert(&mut self) -> Result<Value, Failure> {
        for _ in 0..1_000 {
            let mut inbox = self.request("alerts.inbox", json!({"before": null}))?;
            if let Some(alert) = inbox.pointer_mut("/alerts/0") {
                return Ok(alert.take());
            }
            thread::sleep(Duration::from_millis(10));
        }
        Err(different("an alert that never came", &Value::Null))
    }

    /// Its report. It comes a moment after the command.
    fn doctor_has_run(&mut self) -> Result<Value, Failure> {
        for _ in 0..1_000 {
            let report = self.request("doctor.report", json!({}))?;
            if !report.is_null() {
                return Ok(report);
            }
            thread::sleep(Duration::from_millis(10));
        }
        Err(different("a report that never came", &Value::Null))
    }

    /// The owner sets a new password with the recovery code and signs in with it. That alert is the
    /// one that waits, and this gives its id. A locked page sees only that there is one.
    fn recovers(&mut self) -> Result<Value, Failure> {
        let code = self.create_owner()?;
        let confirm = command(1, json!({"recovery_code": code}));
        let confirmed = self.request("owner.confirm_recovery_code", confirm)?;
        same(&confirmed, accepted(1))?;
        self.logout(2)?;
        let recover = json!({"recovery_code": code, "password": NEW, "password_again": NEW});
        same(
            &self.request("owner.recover", command(3, recover))?,
            accepted(3),
        )?;
        self.is_locked()?;
        is_offered(&self.login(4, NEW)?, 4)?;
        let alert = self.first_alert()?;
        same(
            part(&alert, "/key"),
            json!("security.owner_password.recovered.v1"),
        )?;
        same(part(&alert, "/waits_for_owner"), json!(true))?;
        self.logout(5)?;
        let locked = self.request("system.status", json!({}))?;
        same(part(&locked, "/alerts_waiting"), json!(1))?;
        is_offered(&self.login(6, NEW)?, 6)?;
        Ok(part(&alert, "/alert_id").clone())
    }

    /// One action of the player, which is accepted. A LOAD and a LEAVE can be asked about first.
    fn control(&mut self, n: u32, body: Value) -> Result<(), Failure> {
        self.confirmed("player.control", n, body)
    }

    /// The next event that is meant. Events of another topic, or of an earlier subscription, can
    /// have been on their way before it.
    fn find(&mut self, is_meant: impl Fn(&Value) -> bool) -> Result<Value, Failure> {
        for _ in 0..EVENTS {
            let event = self.next_event()?;
            if is_meant(&event) {
                return Ok(event);
            }
        }
        Err(different("an event that never came", &Value::Null))
    }

    /// The number and the state of the next snapshot of this topic.
    fn snapshot_of(&mut self, topic: &str) -> Result<(u64, Value), Failure> {
        let is_snapshot = |event: &Value| part(event, "/kind") == "snapshot";
        let event = self.find(|event| part(event, "/topic") == topic && is_snapshot(event))?;
        numbered(&event, topic, "snapshot")
    }

    /// The next event of this topic, which is the delta after `before`.
    fn delta_of(&mut self, topic: &str, before: u64) -> Result<(u64, Value), Failure> {
        let event = self.find(|event| part(event, "/topic") == topic)?;
        let (seq, data) = numbered(&event, topic, "delta")?;
        same(&seq.into(), (before + 1).into())?;
        Ok((seq, data))
    }

    fn is_not_subscribed(&mut self, topic: &str) -> Result<(), Failure> {
        let resync = json!({"op": "resync", "topic": topic});
        match self.0.call(&resync.to_string()) {
            Ok(answer) => Err(different("no answer", &answer.into())),
            Err(_) => Ok(()),
        }
    }

    /// The operation is for an instrument that has options.
    fn needs_an_underlying(&mut self, operation: &str) -> Result<(), Failure> {
        for (symbol, kind) in [("VIX", "underlying"), ("ES", "instrument")] {
            let found = self.request(operation, json!({"symbol": symbol}))?;
            is_out_of_scope(&found, kind, symbol)?;
        }
        Ok(())
    }

    /// Command 0. Gives the recovery code.
    fn create_owner(&mut self) -> Result<String, Failure> {
        is_offered(&self.request("owner.create", owner())?, 0)
    }

    fn login(&mut self, n: u32, password: &str) -> Result<Value, Failure> {
        self.request("session.login", command(n, json!({"password": password})))
    }

    fn logout(&mut self, n: u32) -> Result<(), Failure> {
        same(
            &self.request("session.logout", command(n, json!({})))?,
            accepted(n),
        )
    }

    /// Signs in with a wrong password.
    fn is_wrong(&mut self, n: u32, in_a_row: u32) -> Result<(), Failure> {
        is_wrong_entry(&self.login(n, "a wrong password")?, in_a_row)
    }

    /// Also to calls that are right.
    fn is_locked(&mut self) -> Result<(), Failure> {
        let request = json!({"section": "Updates & Backups"});
        is_not_logged_in(&self.request("config.section", request)?, "config.section")?;
        let subscribe = json!({"op": "subscribe", "topics": ["config"]});
        is_not_logged_in(&self.call(subscribe)?, "subscribe")?;
        is_not_logged_in(
            &self.call(json!({"op": "resync", "topic": "config"}))?,
            "resync",
        )
    }

    fn request(&mut self, operation: &str, request: Value) -> Result<Value, Failure> {
        read(self.0.request(operation, &request.to_string()))
    }

    fn call(&mut self, call: Value) -> Result<Value, Failure> {
        read(self.0.call(&call.to_string()))
    }

    fn done(&mut self, call: Value) -> Result<(), Failure> {
        same(&self.call(call)?, Value::Null)
    }

    fn next_event(&mut self) -> Result<Value, Failure> {
        read(self.0.event())
    }

    fn save(&mut self, n: u32, values: Value) -> Result<Value, Failure> {
        self.request("config.save_draft", command(n, json!({"values": values})))
    }

    fn apply(&mut self, n: u32, hash: &str) -> Result<Value, Failure> {
        self.request("config.apply", command(n, json!({"draft_hash": hash})))
    }

    /// Saves the value with command `n` and applies it with command `n + 1`.
    fn change(&mut self, n: u32, keep: impl Into<Value>) -> Result<(), Failure> {
        let saved = self.save(n, json!({"backups.keep": keep.into()}))?;
        let found = self.apply(n + 1, is_text(part(&saved, "/draft_hash"))?)?;
        same(&found, accepted(n + 1))
    }

    fn section_is(&mut self, version: u64, keep: i64) -> Result<(), Failure> {
        let request = json!({"section": "Updates & Backups"});
        let found = self.request("config.section", request)?;
        let expected = json!({"version": version, "values": {"backups.keep": keep}, "waiting": []});
        same(&found, expected)
    }
}

fn read(message: Result<String, Box<dyn Error>>) -> Result<Value, Failure> {
    let message = message.map_err(Failure::Transport)?;
    serde_json::from_str(&message).map_err(|_| Failure::NotJson(message))
}

fn id(n: u32) -> String {
    format!("019b76da-a87b-7f5a-875c-{n:012x}")
}

/// Command `n` has an id and a key of its own.
fn command(n: u32, body: Value) -> Value {
    json!({"command_id": id(n), "idempotency_key": format!("{n:064x}"), "body": body})
}

fn with_key(key: &str) -> Value {
    json!({"command_id": id(1), "idempotency_key": key})
}

/// A command with a field that no command has.
fn with_more(body: Value) -> Value {
    json!({"command_id": id(1), "idempotency_key": "0".repeat(64), "body": body, "more": 1})
}

fn accepted(n: u32) -> Value {
    json!({"command_id": id(n)})
}

/// The request in `OWNER`.
fn owner() -> Value {
    let line: Value = serde_json::from_str(OWNER).unwrap_or_default();
    part(&line, "/request").clone()
}

/// What loads the sample day.
fn load() -> Value {
    json!({
        "action": "LOAD", "session": SAMPLE_DAY, "start_capital": "25000.00", "runs": "SHIPPED",
    })
}

/// The recovery code in the answer to command `n`: 24 characters of base32 (21 §5).
fn is_offered(found: &Value, n: u32) -> Result<String, Failure> {
    let code = is_text(part(found, "/recovery_code"))?;
    same(found, json!({"command_id": id(n), "recovery_code": code}))?;
    let is_base32 = |character: char| matches!(character, 'A'..='Z' | '2'..='7');
    if code.len() != 24 || !code.chars().all(is_base32) {
        return Err(different("24 characters of base32", found));
    }
    Ok(code.to_owned())
}

fn no_draft(hash: &str) -> Value {
    unknown("draft", hash)
}

fn unknown(kind: &str, id: &str) -> Value {
    json!({
        "reason_code": "UNKNOWN_ID",
        "message": format!(
            "Intellect cannot use this {kind}: it is not there, or something newer has replaced \
             it. The request changed nothing. Open the page again and repeat the step"
        ),
        "evidence": {"kind": kind, "id": id},
    })
}

fn same(found: &Value, expected: Value) -> Result<(), Failure> {
    if *found == expected {
        return Ok(());
    }
    let found = found.clone();
    Err(Failure::Different { expected, found })
}

fn different(expected: &str, found: &Value) -> Failure {
    let (expected, found) = (expected.into(), found.clone());
    Failure::Different { expected, found }
}

/// The value at this JSON pointer, `null` when there is none.
fn part<'a>(message: &'a Value, pointer: &str) -> &'a Value {
    static NONE: Value = Value::Null;
    message.pointer(pointer).unwrap_or(&NONE)
}

/// The text, which is not empty.
fn is_text(found: &Value) -> Result<&str, Failure> {
    let text = found.as_str().filter(|text| !text.is_empty());
    text.ok_or_else(|| different("a text", found))
}

fn is_time(found: &Value) -> Result<i64, Failure> {
    let ts_ns = found.as_i64().filter(|ts_ns| *ts_ns > START_OF_2026);
    ts_ns.ok_or_else(|| different("a time in nanoseconds", found))
}

fn is_event(found: &Value, topic: &str, kind: &str, seq: u64, data: Value) -> Result<(), Failure> {
    let ts_ns = is_time(part(found, "/ts_ns"))?;
    let expected = json!({
        "v": 1, "topic": topic, "kind": kind, "seq": seq, "ts_ns": ts_ns, "data": data,
    });
    same(found, expected)
}

/// The number and the data of an event of this topic and kind.
fn numbered(found: &Value, topic: &str, kind: &str) -> Result<(u64, Value), Failure> {
    let seq = part(found, "/seq");
    let seq = seq.as_u64().ok_or_else(|| different("a number", seq))?;
    let data = part(found, "/data").clone();
    is_event(found, topic, kind, seq, data.clone())?;
    Ok((seq, data))
}

fn subscribe(topics: &[&str]) -> Value {
    json!({"op": "subscribe", "topics": topics})
}

/// A number as a text, as every price and figure is written.
fn is_decimal(found: &Value) -> Result<&str, Failure> {
    let text = is_text(found)?;
    let (whole, rest) = text.split_once('.').unwrap_or((text, "0"));
    let whole = whole.strip_prefix('-').unwrap_or(whole);
    let is_number = |text: &str| !text.is_empty() && text.chars().all(|it| it.is_ascii_digit());
    if is_number(whole) && is_number(rest) {
        return Ok(text);
    }
    Err(different("a decimal number", found))
}

fn is_age(found: &Value) -> Result<u64, Failure> {
    let age = found.as_u64().filter(|age| *age < OLD);
    age.ok_or_else(|| different("an age in milliseconds", found))
}

/// What a live quote of the instrument looks like, with the numbers of this one.
fn quote(found: &Value, symbol: &str) -> Result<Value, Failure> {
    let implied = match part(found, "/implied") {
        Value::Null => None,
        implied => Some(is_decimal(implied)?),
    };
    Ok(json!({
        "symbol": symbol,
        "last": is_decimal(part(found, "/last"))?,
        "change": is_decimal(part(found, "/change"))?,
        "change_pct": is_decimal(part(found, "/change_pct"))?,
        "quality": "LIVE",
        "age_ms": is_age(part(found, "/age_ms"))?,
        "implied": implied,
    }))
}

/// The quote of an instrument that has no feed.
fn no_quote(symbol: &str) -> Value {
    json!({
        "symbol": symbol, "last": null, "change": null, "change_pct": null, "quality": "DOWN",
        "age_ms": null, "implied": null,
    })
}

fn is_count(found: &Value) -> Result<u64, Failure> {
    found.as_u64().ok_or_else(|| different("a count", found))
}

fn is_one_of<'a>(found: &'a Value, words: &[&str]) -> Result<&'a Value, Failure> {
    let is_known = found.as_str().is_some_and(|found| words.contains(&found));
    is_known
        .then_some(found)
        .ok_or_else(|| different(&words.join(" or "), found))
}

/// A figure that nobody can work out yet, with the reason in words that 19 does not fix.
fn is_unknown(found: &Value) -> Result<Value, Failure> {
    Ok(json!({"unknown": is_text(part(found, "/unknown"))?}))
}

/// A moment around the sample day, in the zone of the exchange of SPX or of SPY.
fn is_local_time(found: &Value) -> Result<&str, Failure> {
    let text = is_text(found)?;
    let has_zone = ["-06:00", "-05:00"].iter().any(|zone| text.ends_with(zone));
    if text.starts_with("2027-0") && text.len() == 25 && has_zone {
        return Ok(text);
    }
    Err(different("a time with its distance to UTC", found))
}

fn list(found: &Value) -> Result<&Vec<Value>, Failure> {
    found.as_array().ok_or_else(|| different("a list", found))
}

/// Checks a chart of the sample day, where no instrument has a volume, and gives the number of its
/// bars. Each list has a value for each bar, and a line has none before its first one.
fn chart(found: &Value, symbol: &str, contract: &Value, tf: &str) -> Result<usize, Failure> {
    let of = |field: &str| part(found, &format!("/{field}"));
    let count = list(of("bars"))?.len();
    let each = |field: &str, form: &dyn Fn(&Value) -> Result<Value, Failure>| {
        let values = list(of(field))?;
        same(&values.len().into(), count.into())?;
        let values: Result<Vec<_>, Failure> = values.iter().map(form).collect();
        Ok(Value::from(values?))
    };
    let line = |field: &str| {
        each(field, &|found| match found {
            Value::Null => Ok(Value::Null),
            _ => Ok(is_decimal(found)?.into()),
        })
    };
    let bar = |found: &Value| {
        Ok(json!({
            "start": is_local_time(part(found, "/start"))?,
            "open": is_decimal(part(found, "/open"))?,
            "high": is_decimal(part(found, "/high"))?,
            "low": is_decimal(part(found, "/low"))?,
            "close": is_decimal(part(found, "/close"))?,
        }))
    };
    let candle = |found: &Value| {
        Ok(json!({
            "open": is_decimal(part(found, "/open"))?,
            "high": is_decimal(part(found, "/high"))?,
            "low": is_decimal(part(found, "/low"))?,
            "close": is_decimal(part(found, "/close"))?,
        }))
    };
    let point = |found: &Value| match found {
        Value::Null => Ok(Value::Null),
        _ => Ok(json!({
            "momentum": is_decimal(part(found, "/momentum"))?,
            "signal": is_decimal(part(found, "/signal"))?,
            "histogram": is_decimal(part(found, "/histogram"))?,
        })),
    };
    // It compares the last bar with the one before.
    let newest = list(of("moxy"))?.iter().rev().take(2);
    let state = match newest.filter(|point| point.is_object()).count() {
        2 => json!({
            "momentum": is_one_of(of("moxy_state/momentum"), &["BULL", "BEAR"])?,
            "acceleration": is_one_of(of("moxy_state/acceleration"), &["UP", "DOWN"])?,
            "zero_line": is_one_of(of("moxy_state/zero_line"), &["ABOVE", "BELOW"])?,
        }),
        _ => Value::Null,
    };
    let expected = json!({
        "symbol": symbol,
        "contract_id": contract,
        "tf": tf,
        "bars": each("bars", &bar)?,
        "origins": each("origins", &|it| is_one_of(it, &["live", "vendor_hist"]).cloned())?,
        "heikin_ashi": each("heikin_ashi", &candle)?,
        "ema_8": line("ema_8")?,
        "ema_21": line("ema_21")?,
        "ema_50": line("ema_50")?,
        "ema_100": line("ema_100")?,
        "sma_18": line("sma_18")?,
        "hma_21": line("hma_21")?,
        "vwap": null,
        "moxy": each("moxy", &point)?,
        "moxy_state": state,
    });
    same(found, expected)?;
    Ok(count)
}

/// Checks a chain of the sample day and gives its strikes.
fn chain(found: &Value) -> Result<Vec<&str>, Failure> {
    let (mut strikes, mut expected) = (Vec::new(), Vec::new());
    for found in list(part(found, "/strikes"))? {
        let price = is_decimal(part(found, "/strike"))?;
        let strike = price.trim_end_matches(".00");
        let call = option(part(found, "/call"), strike, "C")?;
        let put = option(part(found, "/put"), strike, "P")?;
        strikes.push(strike);
        expected.push(json!({"strike": price, "call": call, "put": put}));
    }
    let expected = json!({
        "symbol": "SPX",
        "expiry": EXPIRY,
        "spot": is_decimal(part(found, "/spot"))?,
        "atm_strike": is_decimal(part(found, "/atm_strike"))?,
        "quality": "LIVE",
        "greeks_age_ms": is_age(part(found, "/greeks_age_ms"))?,
        "strikes": expected,
    });
    same(found, expected)?;
    Ok(strikes)
}

fn is_whole_chain(found: &Value) -> Result<(), Failure> {
    let strikes = chain(found)?;
    same(&json!(strikes), json!(STRIKES))
}

/// What an option of the sample day looks like while it is quoted, with the numbers of this one.
fn option(found: &Value, strike: &str, right: &str) -> Result<Value, Failure> {
    let moxy = part(found, "/moxy");
    if moxy != "BULL" && moxy != "BEAR" {
        return Err(different("BULL or BEAR", moxy));
    }
    Ok(json!({
        "contract_id": format!("SPXW:SPX:{EXPIRY}:{strike}:{right}"),
        "bid": is_decimal(part(found, "/bid"))?,
        "ask": is_decimal(part(found, "/ask"))?,
        "mid": is_decimal(part(found, "/mid"))?,
        "delta": is_decimal(part(found, "/delta"))?,
        "gamma": is_decimal(part(found, "/gamma"))?,
        "theta": is_decimal(part(found, "/theta"))?,
        "vega": is_decimal(part(found, "/vega"))?,
        "iv": is_decimal(part(found, "/iv"))?,
        "age_ms": is_age(part(found, "/age_ms"))?,
        "moxy": moxy,
    }))
}

fn is_out_of_scope(found: &Value, kind: &str, value: &str) -> Result<(), Failure> {
    let message = format!(
        "Intellect does not work with the {kind} {value}. The list is fixed on purpose. Choose one \
         from the list"
    );
    let evidence = json!({"kind": kind, "value": value});
    is_refusal(found, "OUT_OF_SCOPE", &message, evidence)
}

/// The text of the problem is for a person, and 19 does not fix it.
fn is_invalid_shape(found: &Value, field: &str) -> Result<(), Failure> {
    let problem = is_text(part(found, "/evidence/problem")).unwrap_or("a text");
    let expected = json!({
        "reason_code": "INVALID_SHAPE",
        "message": "Intellect could not read a part of this request, so the request changed \
                    nothing. If you typed a value, correct it; if not, open the page again",
        "evidence": {"field": field, "problem": problem},
    });
    same(found, expected)
}

fn is_refusal(found: &Value, code: &str, message: &str, evidence: Value) -> Result<(), Failure> {
    let expected = json!({"reason_code": code, "message": message, "evidence": evidence});
    same(found, expected)?;
    is_registered(found)
}

/// The same words for every entry, so nobody learns which one was nearly right.
fn is_wrong_entry(found: &Value, in_a_row: u32) -> Result<(), Failure> {
    let message = "That entry is not right. Check it and try again. If the password or the \
                   authenticator is lost, use your recovery code";
    let evidence = json!({"wrong_in_a_row": in_a_row});
    is_refusal(found, "SIGN_IN_REFUSED", message, evidence)
}

fn needs_password(found: &Value, operation: &str) -> Result<(), Failure> {
    let message = "This step asks for your password again, and for the code of your authenticator \
                   app if you use one. Enter them to go on";
    let evidence = json!({"operation": operation});
    is_refusal(found, "REAUTH_REQUIRED", message, evidence)
}

fn is_not_logged_in(found: &Value, operation: &str) -> Result<(), Failure> {
    let message = "The app is locked. Sign in to go on";
    let evidence = json!({"operation": operation});
    is_refusal(found, "NOT_LOGGED_IN", message, evidence)
}

/// The code is in the registry, and the evidence has the fields of its schema and no other.
fn is_registered(refusal: &Value) -> Result<(), Failure> {
    let code = part(refusal, "/reason_code");
    let registered = is_text(code)?.parse::<ReasonCode>();
    let registered = registered.map_err(|_| different("a registered code", code))?;
    let schema = registered.entry().evidence_schema;
    matches_schema(part(refusal, "/evidence"), schema)
}

fn matches_schema(evidence: &Value, schema: &[Field]) -> Result<(), Failure> {
    let fields = evidence.as_object();
    if fields.is_none_or(|fields| fields.len() != schema.len()) {
        return Err(different(&format!("the fields {schema:?}"), evidence));
    }
    for field in schema {
        let value = part(evidence, &format!("/{}", field.name));
        match field.kind {
            Kind::Text(_) => {
                is_text(value)?;
            }
            Kind::Integer if value.is_i64() => {}
            Kind::Texts(_) => {
                let texts = value.as_array().filter(|texts| !texts.is_empty());
                for text in texts.ok_or_else(|| different("a list with texts", value))? {
                    is_text(text)?;
                }
            }
            Kind::Items(schema) => {
                let items = value.as_array().filter(|items| !items.is_empty());
                for item in items.ok_or_else(|| different("a list with items", value))? {
                    matches_schema(item, schema)?;
                }
            }
            // The operation that first refuses with another kind brings its check.
            _ => return Err(different("a text, an integer or a list", value)),
        }
    }
    Ok(())
}
