//! The contract test suite: one function per operation of this build, one for the refusals and one
//! for the list of operations, over any transport (REQ-API-002, REQ-API-010).
//!
//! It checks the wire. What is sent and what must come back is written out here and never made with
//! the types of `api`, so a shape that changes on both sides fails. It follows 19, and the contract
//! as it was built where 19 fixes no name: the two build fields of `system.version`, the field that
//! a refusal names, the kinds of an unknown id, and the `null` that answers a transport call. Every
//! function starts an engine of its own, so they run in any order and at the same time.

use api::ops::{Kind as OperationKind, OPERATIONS};
use intellect_core::reason::{Field, Kind, ReasonCode};
use serde_json::{Value, json};
use std::error::Error;
use std::fmt;

/// How the page reaches the engine. Dropping it ends the engine and removes its data directory.
pub trait Transport: Sized {
    /// Starts an engine on a new, empty data directory. `test` is another text in every call.
    fn start(test: &str) -> Result<Self, Box<dyn Error>>;

    /// Sends the request of an operation, one line of JSON, and gives its answer as JSON. A refusal
    /// is an answer.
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

/// The operations that a locked app answers (19 §1).
const WHILE_LOCKED: [&str; 4] = [
    "system.version",
    "system.status",
    "owner.create",
    "session.login",
];

/// The file that the page compares the answer of `system.version` with.
const VERSION_OF_THE_PAGE: &str = include_str!("../../../ui/src/contract/version.ts");

/// SHA-256 of `1 {"backups.keep":15}`, computed outside this program.
const DRAFT_15: &str = "b6bc3bfc36ef8eccf95294926e77af8e8c7215be84ddc8b7da83964b0fd0a635";
/// SHA-256 of `1 {"backups.keep":16}`, computed outside this program.
const DRAFT_16: &str = "263655c15687bdbba2a2988f499086dbcd03c16bc119353a71fe5661bb124b6e";

/// 2026-01-01 in nanoseconds. A time in another unit is far below it.
const START_OF_2026: i64 = 1_767_225_600_000_000_000;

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
        let owner = json!({"state": state, "earlier_install": false});
        json!({"data_state": "READY", "owner": owner})
    };
    same(&page.request("system.status", json!({}))?, status("NONE"))?;
    page.create_owner()?;
    same(
        &page.request("system.status", json!({}))?,
        status("PRESENT"),
    )?;
    page.logout(1)?;
    same(
        &page.request("system.status", json!({}))?,
        status("PRESENT"),
    )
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

pub fn t_api_165_topic_config<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::open("t-api-165")?;
    let snapshot = |version: u64| json!({"version": version, "waiting": []});
    let rejected = |problem: &str| {
        json!({
            "state": "REJECTED",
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
    is_event(&first, "snapshot", seq, snapshot(1))?;

    page.change(1, 15)?;
    let event = page.next_event()?;
    let applied_ts_ns = is_time(part(&event, "/data/applied_ts_ns"))?;
    let applied = json!({
        "state": "APPLIED", "version": 2, "applied_ts_ns": applied_ts_ns, "waiting": [],
    });
    is_event(&event, "delta", seq + 1, applied)?;

    // The same apply again and an apply that is refused have no outcome: the next number is that of
    // the next outcome.
    same(&page.apply(2, DRAFT_15)?, accepted(2))?;
    same(&page.apply(3, "none")?, no_draft("none"))?;
    page.change(4, 2)?;
    let outside = rejected("2 is outside the bounds 3 to 90");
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
        let other_type = rejected("the setting does not take such a value");
        is_event(&page.next_event()?, "delta", seq, other_type)?;
        page.section_is(3, 16)?;
    }
    Ok(())
}

pub fn t_apireq_010_every_operation<T: Transport>() -> Result<(), Failure> {
    let mut page = Page::<T>::start("t-apireq-010")?;
    // The functions above.
    let tested = json!([
        "T-API-006",
        "T-API-005",
        "T-API-001",
        "T-API-180",
        "T-API-002",
        "T-API-003",
        "T-API-065",
        "T-API-066",
        "T-API-068",
        "T-API-165"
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
        for call in ["subscribe", "resync", "unsubscribe"] {
            let found = page.call(json!({"op": call}))?;
            if is_locked && call != "unsubscribe" {
                is_not_logged_in(&found, call)?;
            } else {
                is_invalid_shape(&found, "request")?;
            }
        }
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
    ] {
        let found = page.request(operation, request)?;
        is_invalid_shape(&found, field)?;
        is_registered(&found)?;
    }
    for call in [
        json!({"op": "subscribe", "topics": ["orders"]}),
        json!({"op": "unsubscribe", "topics": ["orders"]}),
        json!({"op": "resync", "topic": "orders"}),
        json!({"op": "subscribe", "topics": ["config"], "more": 1}),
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
        let found = self.login(n, "a wrong password")?;
        let message = "That entry is not right. Check it and try again. If the password or the \
                       authenticator is lost, use your recovery code";
        let evidence = json!({"wrong_in_a_row": in_a_row});
        is_refusal(&found, "SIGN_IN_REFUSED", message, evidence)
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

fn is_event(found: &Value, kind: &str, seq: u64, data: Value) -> Result<(), Failure> {
    let ts_ns = is_time(part(found, "/ts_ns"))?;
    let expected = json!({
        "v": 1, "topic": "config", "kind": kind, "seq": seq, "ts_ns": ts_ns, "data": data,
    });
    same(found, expected)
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
            Kind::Items(schema) => {
                let items = value.as_array().filter(|items| !items.is_empty());
                for item in items.ok_or_else(|| different("a list with items", value))? {
                    matches_schema(item, schema)?;
                }
            }
            // The operation that first refuses with another kind brings its check.
            _ => return Err(different("a text, an integer or a list with items", value)),
        }
    }
    Ok(())
}
