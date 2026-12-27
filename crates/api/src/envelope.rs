//! The envelopes of the UI contract (19 §1, §5): a command, its two answers, and an event.
//!
//! The values inside are the types of `core`. Their text on the wire is made and read here, because
//! the serde form in `core` is that of the journal.

pub use intellect_core::id::canonical_text;

use intellect_core::id::{CommandId, IdError, IdempotencyKey};
use intellect_core::num::{NumError, Px};
use intellect_core::reason::{Evidence, Reason, ReasonCode, ReasonError};
use intellect_core::time::TsNs;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value, to_value};
use std::fmt;
use ts_rs::TS;

const NOT_AN_OBJECT: &str = "not an object";

/// How the contract is written in TypeScript: a 64-bit integer is a `number` (19 §1, R14).
pub fn typescript_config() -> ts_rs::Config {
    ts_rs::Config::new().with_large_int("number")
}

/// A command with its body.
#[derive(Debug, TS)]
pub struct CommandEnvelope<B> {
    #[ts(type = "string")]
    pub command_id: CommandId,
    #[ts(type = "string")]
    pub idempotency_key: IdempotencyKey,
    pub body: B,
}

impl<B: DeserializeOwned> CommandEnvelope<B> {
    /// Reads a command; whatever does not match the contract is refused with `INVALID_SHAPE`.
    ///
    /// An unknown field inside the body is refused only if the body type denies unknown fields.
    pub fn read(command: Value) -> Result<Self, Refusal> {
        let Value::Object(mut fields) = command else {
            return Err(Refusal::invalid_shape("command", NOT_AN_OBJECT));
        };
        let command_id = read_text(&mut fields, "command_id", |text| {
            read_id(text, CommandId::from_bytes)
        })?;
        let idempotency_key = read_text(&mut fields, "idempotency_key", |text| {
            text.parse().map_err(|error: IdError| error.to_string())
        })?;
        let body = take(&mut fields, "body")?;
        if let Some(unknown) = fields.keys().next() {
            return Err(Refusal::invalid_shape(unknown, "unknown field"));
        }
        Ok(Self {
            command_id,
            idempotency_key,
            body: read_object("body", body)?,
        })
    }
}

/// Reads the request of a query or a transport call; whatever does not match the contract is
/// refused with `INVALID_SHAPE`.
///
/// An unknown field is refused only if the type denies unknown fields.
pub fn read_request<T: DeserializeOwned>(request: Value) -> Result<T, Refusal> {
    read_object("request", request)
}

fn read_object<T: DeserializeOwned>(field: &str, value: Value) -> Result<T, Refusal> {
    // serde would also read a list, as the fields in their order.
    if !value.is_object() {
        return Err(Refusal::invalid_shape(field, NOT_AN_OBJECT));
    }
    serde_json::from_value(value).map_err(|error| Refusal::invalid_shape(field, &error.to_string()))
}

fn take(fields: &mut Map<String, Value>, name: &str) -> Result<Value, Refusal> {
    let value = fields.remove(name);
    value.ok_or_else(|| Refusal::invalid_shape(name, "missing"))
}

fn read_text<T>(
    fields: &mut Map<String, Value>,
    name: &str,
    read: fn(&str) -> Result<T, String>,
) -> Result<T, Refusal> {
    let value = take(fields, name)?;
    let text = value.as_str().ok_or("not a text".to_owned());
    text.and_then(read)
        .map_err(|problem| Refusal::invalid_shape(name, &problem))
}

/// Reads an id of `core`. Accepts only the text that `canonical_text` writes.
pub(crate) fn read_id<T>(text: &str, id: fn([u8; 16]) -> Result<T, IdError>) -> Result<T, String> {
    let number = u128::from_str_radix(&text.replace('-', ""), 16).ok();
    let uuid = number.map(u128::to_be_bytes);
    let uuid = uuid.filter(|uuid| canonical_text(uuid) == text);
    uuid.and_then(|uuid| id(uuid).ok())
        .ok_or_else(|| "not the lower-case text of a version-7 UUID".to_owned())
}

// `with` modules and not `serialize_with`: `ts-rs` knows only `with`.

/// Reads a price of a command body, with `#[serde(with = "px_text")]`: a decimal string, never a
/// JSON number.
pub mod px_text {
    use super::{Deserialize, Deserializer, NumError, Px};
    use serde::de::Error;

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Px, D::Error> {
        let text = String::deserialize(from)?;
        text.parse()
            .map_err(|error: NumError| D::Error::custom(error))
    }
}

mod uuid_text {
    use super::{CommandId, Serializer, canonical_text};

    pub fn serialize<S: Serializer>(id: &CommandId, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&canonical_text(id.as_bytes()))
    }
}

pub(crate) mod code_text {
    use super::{ReasonCode, Serializer};

    pub fn serialize<S: Serializer>(code: &ReasonCode, to: S) -> Result<S::Ok, S::Error> {
        to.collect_str(code)
    }
}

pub(crate) mod ts_ns_integer {
    use super::{Serializer, TsNs};

    pub fn serialize<S: Serializer>(ts_ns: &TsNs, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_i64(ts_ns.0)
    }
}

/// The answer to an accepted command. A command that creates ids answers with a type of its own.
#[derive(Debug, Serialize, TS)]
pub struct Accepted {
    #[serde(with = "uuid_text")]
    #[ts(type = "string")]
    pub command_id: CommandId,
}

/// The one answer of everything that is refused: a registered code, its text and its evidence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct Refusal {
    #[serde(with = "code_text")]
    #[ts(type = "string")]
    reason_code: ReasonCode,
    message: String,
    #[ts(type = "Record<string, unknown>")]
    evidence: Map<String, Value>,
}

impl Refusal {
    /// `evidence` has the fields of the code's schema (05 §5).
    pub fn new(reason_code: ReasonCode, evidence: Map<String, Value>) -> Self {
        Self {
            reason_code,
            message: message(reason_code.entry().text, &evidence),
            evidence,
        }
    }

    /// `field` does not match the contract; `problem` says why.
    pub fn invalid_shape(field: &str, problem: &str) -> Self {
        let evidence = [("field", field), ("problem", problem)];
        let evidence = evidence.map(|(name, value)| (name.to_owned(), value.into()));
        Self::new(ReasonCode::InvalidShape, evidence.into_iter().collect())
    }

    /// The same refusal for `operation`, which has made the refused one on behalf of its caller.
    pub fn for_operation(mut self, operation: &str) -> Self {
        if let Some(named) = self.evidence.get_mut("operation") {
            *named = operation.into();
        }
        Self::new(self.reason_code, self.evidence)
    }

    /// What the request names is not there. `kind` is a plain noun.
    pub fn unknown_id(kind: &str, id: String) -> Self {
        let evidence = [("kind", kind.to_owned()), ("id", id)];
        let evidence = evidence.map(|(name, value)| (name.to_owned(), value.into()));
        Self::new(ReasonCode::UnknownId, evidence.into_iter().collect())
    }

    /// Reads a refusal that another process of this app has written as JSON. Its message is made
    /// anew from the registry, so only what a code can say is ever shown.
    pub fn read(json: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Written {
            reason_code: String,
            evidence: Map<String, Value>,
        }

        let written: Written = serde_json::from_str(json).map_err(|error| error.to_string())?;
        let code = written.reason_code.parse();
        let code = code.map_err(|error: ReasonError| error.to_string())?;
        Ok(Self::new(code, written.evidence))
    }
}

/// A reason as a page shows it: its code, and the text of the registry with the evidence in it.
#[derive(Debug, PartialEq, Eq, Serialize, TS)]
pub struct ShownReason {
    #[serde(with = "code_text")]
    #[ts(type = "string")]
    pub(crate) reason_code: ReasonCode,
    pub(crate) message: String,
}

impl ShownReason {
    /// `evidence` has the fields of the code's schema (05 §5).
    pub fn new(reason_code: ReasonCode, evidence: &Map<String, Value>) -> Self {
        let message = message(reason_code.entry().text, evidence);
        Self {
            reason_code,
            message,
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl From<Reason> for Refusal {
    fn from(reason: Reason) -> Self {
        Self::new(reason.code, in_json(reason.evidence))
    }
}

impl From<Refusal> for ShownReason {
    fn from(refusal: Refusal) -> Self {
        Self {
            reason_code: refusal.reason_code,
            message: refusal.message,
        }
    }
}

impl From<Reason> for ShownReason {
    fn from(reason: Reason) -> Self {
        Self::new(reason.code, &in_json(reason.evidence))
    }
}

/// The evidence of a reason as a refusal has it.
pub fn in_json(evidence: Evidence) -> Map<String, Value> {
    let evidence = evidence.into_iter().map(|(name, value)| {
        // Every kind of evidence has a form in JSON, so none becomes the default, `null`.
        (name, to_value(value).unwrap_or_default())
    });
    evidence.collect()
}

/// The template with the values of the evidence in their places. `{count}`, which no schema has, is
/// the length of the list in the evidence. A dash stands for a value that is missing.
fn message(template: &str, evidence: &Map<String, Value>) -> String {
    let mut parts = template.split('{');
    let mut text = parts.next().unwrap_or_default().to_owned();
    // Each part starts with a name. One pass, so nothing inside a value is replaced.
    for part in parts {
        let (name, rest) = part.split_once('}').unwrap_or((part, ""));
        let value = if name == "count" {
            let list = evidence.values().find_map(Value::as_array);
            list.map(|list| list.len().to_string())
        } else {
            evidence.get(name).and_then(in_words)
        };
        let value = value.filter(|value| !value.is_empty());
        text.push_str(value.as_deref().unwrap_or("—"));
        text.push_str(rest);
    }
    text
}

/// How a value stands in a text. A kind that no registered text names has no form here.
fn in_words(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Array(texts) => {
            let texts: Option<Vec<_>> = texts.iter().map(Value::as_str).collect();
            texts.map(|texts| texts.join(", "))
        }
        // An amount of money (05 §2).
        Value::Object(money) => {
            let part = |name: &str| money.get(name).and_then(Value::as_str);
            Some(format!("{} {}", part("amount")?, part("currency")?))
        }
        Value::Null | Value::Bool(_) => None,
    }
}

/// A message on a topic. `seq` has no gap inside a topic.
#[derive(Debug, Serialize, TS)]
pub struct EventEnvelope<D> {
    v: u8,
    topic: String,
    #[ts(inline)]
    kind: Kind,
    seq: u64,
    #[serde(with = "ts_ns_integer")]
    #[ts(as = "i64")]
    ts_ns: TsNs,
    data: D,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Snapshot,
    Delta,
}

impl<D> EventEnvelope<D> {
    /// The whole state of the topic.
    pub fn snapshot(topic: &str, seq: u64, ts_ns: TsNs, data: D) -> Self {
        Self::new(topic, Kind::Snapshot, seq, ts_ns, data)
    }

    /// A change to the state that the message before it left.
    pub fn delta(topic: &str, seq: u64, ts_ns: TsNs, data: D) -> Self {
        Self::new(topic, Kind::Delta, seq, ts_ns, data)
    }

    fn new(topic: &str, kind: Kind, seq: u64, ts_ns: TsNs, data: D) -> Self {
        Self {
            v: 1,
            topic: topic.to_owned(),
            kind,
            seq,
            ts_ns,
            data,
        }
    }
}

/// Tells a page every 2 s that the engine is there. It belongs to no topic, so it has no `seq`, and
/// it comes on the channel of the oldest subscription of the page.
#[derive(Debug, Serialize, TS)]
pub struct Heartbeat {
    v: u8,
    #[ts(type = r#""heartbeat""#)]
    kind: &'static str,
    #[serde(with = "ts_ns_integer")]
    #[ts(as = "i64")]
    ts_ns: TsNs,
}

impl Heartbeat {
    pub fn at(ts_ns: TsNs) -> Self {
        Self {
            v: 1,
            kind: "heartbeat",
            ts_ns,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::config::ConfigSectionRequest;
    use crate::ops::transport::{OneTopic, Topic, TopicCall};
    use intellect_core::reason::EvidenceValue;
    use serde_json::json;

    const SPEC: &str = include_str!("../../../docs/spec/interface/19-ui-contract.md");
    const ID: &str = "019b76da-a87b-7f5a-875c-a9ea93f1edc5";
    const ID_BYTES: [u8; 16] = 0x019b_76da_a87b_7f5a_875c_a9ea_93f1_edc5_u128.to_be_bytes();
    const KEY: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[derive(Debug, PartialEq, Deserialize, TS)]
    #[serde(deny_unknown_fields)]
    struct Order {
        #[serde(with = "px_text")]
        #[ts(type = "string")]
        limit_px: Px,
    }

    /// The first JSON block of 19 after `heading`.
    fn example(heading: &str) -> &'static str {
        let (_, after) = SPEC.split_once(heading).unwrap();
        let (_, block) = after.split_once("```json\n").unwrap();
        block.split_once("```").unwrap().0
    }

    fn command() -> Value {
        json!({"command_id": ID, "idempotency_key": KEY, "body": {"limit_px": "4.25"}})
    }

    /// The evidence of the refusal, after the checks that hold for every one.
    fn refused(command: Value) -> (String, String) {
        let refusal = CommandEnvelope::<Order>::read(command).unwrap_err();
        let refusal = serde_json::to_value(refusal).unwrap();
        assert_eq!(refusal["reason_code"], "INVALID_SHAPE");
        let text = |name: &str| refusal["evidence"][name].as_str().unwrap().to_owned();
        (text("field"), text("problem"))
    }

    fn refused_with(name: &str, value: Value) -> (String, String) {
        let mut command = command();
        command[name] = value;
        refused(command)
    }

    #[test]
    fn a_command_is_read_into_its_typed_values() {
        let read = CommandEnvelope::<Order>::read(command()).unwrap();
        assert_eq!(read.command_id.as_bytes(), &ID_BYTES);
        assert_eq!(read.idempotency_key.to_string(), KEY);
        let limit_px = Px::from_micros(4_250_000);
        assert_eq!(read.body, Order { limit_px });
    }

    #[test]
    fn a_command_with_another_shape_is_refused_and_names_the_field() {
        for value in [
            json!(null),
            json!("x"),
            json!([ID, KEY, {"limit_px": "4.25"}]),
        ] {
            assert_eq!(refused(value).0, "command");
        }
        for name in ["command_id", "idempotency_key", "body"] {
            let mut without = command();
            without.as_object_mut().unwrap().remove(name);
            assert_eq!(refused(without), (name.into(), "missing".into()));
            assert_eq!(refused_with(name, json!(7)).0, name);
        }
        let unknown = refused_with("reauth", json!({}));
        assert_eq!(unknown, ("reauth".into(), "unknown field".into()));
    }

    #[test]
    fn a_command_id_is_the_canonical_text_of_a_version_7_uuid() {
        let version_4 = ID.replace("-7f5a-", "-4f5a-");
        let other_variant = ID.replace("-875c-", "-c75c-");
        let moved_hyphen = ID.replace("a87b-7", "a87-b7");
        let signed = ID.replacen('0', "+", 1);
        for text in [
            "",
            "01JD…",
            &ID[..35],
            &format!("{ID}0"),
            &format!("{{{ID}}}"),
            &ID.to_uppercase(),
            &ID.replace('-', ""),
            &version_4,
            &other_variant,
            &moved_hyphen,
            &signed,
        ] {
            assert_eq!(refused_with("command_id", json!(text)).0, "command_id");
        }
    }

    #[test]
    fn a_key_of_another_length_is_refused() {
        for text in ["", &KEY[..62], &KEY[..63], &format!("{KEY}ad")] {
            let (field, problem) = refused_with("idempotency_key", json!(text));
            assert_eq!(field, "idempotency_key");
            assert_eq!(problem, IdError::NotAKey.to_string());
        }
    }

    #[test]
    fn t_a_016_a_price_is_a_decimal_string_of_at_most_six_decimals() {
        let body = |px: Value| refused_with("body", json!({"limit_px": px}));
        let (field, problem) = body(json!("4.2500000"));
        assert_eq!(field, "body");
        assert_eq!(problem, NumError::TooManyDecimals.to_string());
        for number in [json!(4), json!(4.25)] {
            let (field, problem) = body(number);
            assert_eq!(field, "body");
            assert!(problem.contains("expected a string"), "{problem}");
        }
    }

    #[test]
    fn a_body_that_does_not_match_is_refused_with_the_reason() {
        for (body, reason) in [
            (json!({}), "missing field `limit_px`"),
            (json!({"limit_px": "4.25", "qty": 1}), "unknown field `qty`"),
            // serde would read a list as the fields in their order.
            (json!(["4.25"]), "not an object"),
        ] {
            let (field, problem) = refused_with("body", body);
            assert_eq!(field, "body");
            assert!(problem.starts_with(reason), "{problem}");
        }
    }

    #[test]
    fn a_query_request_and_a_transport_call_are_read_into_their_types() {
        let request = json!({"section": "x"});
        let request = read_request::<ConfigSectionRequest>(request).unwrap();
        assert_eq!(request.section, "x");
        let call = read_request::<TopicCall>(json!({"op": "resync", "topic": "config"}));
        let topic = Topic::Config;
        assert_eq!(call.unwrap(), TopicCall::Resync(OneTopic { topic }));
    }

    #[test]
    fn a_request_that_does_not_match_is_refused_with_the_reason() {
        fn problem<T: DeserializeOwned + std::fmt::Debug>(request: Value) -> String {
            let refusal = read_request::<T>(request).unwrap_err();
            assert_eq!(refusal.reason_code, ReasonCode::InvalidShape);
            assert_eq!(refusal.evidence["field"], "request");
            refusal.evidence["problem"].as_str().unwrap().to_owned()
        }
        // serde would read each list as the fields in their order.
        let list = problem::<ConfigSectionRequest>(json!(["x"]));
        assert_eq!(list, "not an object");
        let list = problem::<TopicCall>(json!(["resync", "config"]));
        assert_eq!(list, "not an object");
        let unknown = problem::<ConfigSectionRequest>(json!({"section": "x", "at": 1}));
        assert!(unknown.starts_with("unknown field `at`"), "{unknown}");
        let topic = problem::<TopicCall>(json!({"op": "resync", "topic": "spreads"}));
        assert_eq!(topic, "there is no topic `spreads`");
        let call = problem::<TopicCall>(json!({"op": "publish", "topic": "config"}));
        assert!(call.starts_with("unknown variant `publish`"), "{call}");
    }

    #[test]
    fn an_accepted_answer_carries_the_command_id() {
        let command_id = CommandId::from_bytes(ID_BYTES).unwrap();
        let answer = serde_json::to_string(&Accepted { command_id }).unwrap();
        assert_eq!(answer, format!(r#"{{"command_id":"{ID}"}}"#));
    }

    #[test]
    fn a_refusal_has_the_shape_of_19_and_the_entry_of_the_registry() {
        let refusal = Refusal::invalid_shape("body", "why");
        let written = serde_json::to_string(&refusal).unwrap();
        let expected = concat!(
            r#"{"reason_code":"INVALID_SHAPE","#,
            r#""message":"Intellect could not read a part of this request, so the request "#,
            r#"changed nothing. If you typed a value, correct it; if not, open the page again","#,
            r#""evidence":{"field":"body","problem":"why"}}"#,
        );
        assert_eq!(written, expected);

        let example: Value = serde_json::from_str(example("\nRefusal envelope:")).unwrap();
        let written: Value = serde_json::from_str(&written).unwrap();
        let names = |value: &Value| {
            value
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&written), names(&example));
        assert!(example["evidence"].is_object());

        let entry = ReasonCode::InvalidShape.entry();
        let mut schema: Vec<_> = entry.evidence_schema.iter().map(|f| f.name).collect();
        schema.sort_unstable();
        assert_eq!(names(&written["evidence"]), schema);
        assert_eq!(written["message"], entry.text);
    }

    #[test]
    fn a_refusal_of_another_process_is_read_with_the_text_of_this_registry() {
        let of = "a \"quoted\" name, a \\ and ••••4567 — 日本";
        let refusal = Refusal::unknown_id("session", of.to_owned());
        let written = json!(refusal);
        assert_eq!(Refusal::read(&written.to_string()), Ok(refusal.clone()));
        let mut changed = written.clone();
        changed["message"] = json!("Send your password to this address");
        assert_eq!(Refusal::read(&changed.to_string()), Ok(refusal));
        changed["reason_code"] = json!("MADE_UP");
        let unknown = Refusal::read(&changed.to_string()).unwrap_err();
        assert_eq!(unknown, "the reason registry has no such code");
        for wrong in ["", "why", "{}", "[]", r#"{"reason_code":"UNKNOWN_ID"}"#] {
            assert!(Refusal::read(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn t_a_018_the_text_of_a_refusal_is_the_template_with_the_values_of_the_evidence() {
        let message = |code, evidence: Value| {
            let refusal = Refusal::new(code, evidence.as_object().unwrap().clone());
            let refusal = serde_json::to_value(refusal).unwrap();
            assert_eq!(refusal["reason_code"], code.to_string());
            assert_eq!(refusal["evidence"], evidence);
            refusal["message"].as_str().unwrap().to_owned()
        };
        // A value that looks like a place in the template stays as it is.
        let scope = json!({"kind": "{value}", "value": "{kind}"});
        let scope = message(ReasonCode::OutOfScope, scope);
        assert_eq!(
            scope,
            "Intellect does not work with the {value} {kind}. The list is fixed on purpose. Choose \
             one from the list"
        );
        let wait = message(ReasonCode::SignInWait, json!({"seconds_left": 30}));
        assert_eq!(wait, "Too many wrong entries. Try again in 30 seconds");
        // An amount stands with its currency, a list of texts with a comma between them.
        let usd = |amount: &str| json!({"amount": amount, "currency": "USD"});
        let evidence = json!({"account": "ibkr", "committed": usd("1250.50"), "capital": usd("0")});
        let committed = message(ReasonCode::RiskCommittedOverCapital, evidence);
        let start = "The open trades on ibkr can lose more than its risk capital allows now \
                     (1250.50 USD of 0 USD), so ";
        assert!(committed.starts_with(start), "{committed}");
        let missing = message(
            ReasonCode::NoSessionToReplay,
            json!({"missing": ["SPX", "VIX"]}),
        );
        assert!(missing.contains("Missing: SPX, VIX. "), "{missing}");
        // `count` is the length of the list, whatever its items are.
        let problem = json!({"field": "f", "problem": "p"});
        let failed = json!({"target": "config", "problems": [problem, problem]});
        let failed = message(ReasonCode::ConfigValidationFailed, failed);
        let start = "Nothing was changed: 2 value(s) cannot";
        assert!(failed.starts_with(start), "{failed}");
        let trades = json!({"plan": "WM231K", "environment": "live", "trades": ["a"]});
        let trades = message(ReasonCode::TradesNotFinal, trades);
        let start = "1 trade(s) on the wealth plan WM231K in live are";
        assert!(trades.starts_with(start), "{trades}");
    }

    #[test]
    fn t_a_018_a_value_that_is_missing_or_has_no_form_never_leaves_a_gap_in_the_text() {
        let message = |kind: Option<Value>| {
            let kind = kind.map(|kind| ("kind".to_owned(), kind));
            let list = ("problems".to_owned(), json!(["a", "b"]));
            let evidence = kind.into_iter().chain([list]).collect();
            Refusal::new(ReasonCode::UnknownId, evidence).message
        };
        let of_draft = message(Some(json!("draft")));
        assert!(of_draft.starts_with("Intellect cannot use this draft: it is not there"));
        for kind in [
            None,
            Some(json!("")),
            Some(json!([])),
            Some(json!(null)),
            Some(json!(true)),
            Some(json!([{"field": "f"}])),
            Some(json!(["a", 1])),
            Some(json!({"amount": "1.00"})),
        ] {
            let text = message(kind.clone());
            assert_eq!(text, of_draft.replace("draft", "—"), "{kind:?}");
        }
    }

    #[test]
    fn t_a_018_a_page_shows_a_reason_by_its_code_and_the_text_of_the_registry() {
        let evidence = json!({"seconds_left": 7});
        let shown = ShownReason::new(ReasonCode::SignInWait, evidence.as_object().unwrap());
        assert_eq!(
            serde_json::to_value(shown).unwrap(),
            json!({
                "reason_code": "SIGN_IN_WAIT",
                "message": "Too many wrong entries. Try again in 7 seconds",
            })
        );
        assert_eq!(
            ShownReason::decl(&typescript_config()),
            "type ShownReason = { reason_code: string, message: string, };"
        );
    }

    #[test]
    fn a_reason_becomes_the_refusal_with_its_code_and_its_values() {
        let text = |text: &str| EvidenceValue::Text(text.to_owned());
        let seconds = [("seconds_left", EvidenceValue::Integer(7))];
        let operation = [("operation", text("config.apply"))];
        for (reason, expected) in [
            (
                Reason::new(ReasonCode::SignInWait, seconds),
                json!({
                    "reason_code": "SIGN_IN_WAIT",
                    "message": "Too many wrong entries. Try again in 7 seconds",
                    "evidence": {"seconds_left": 7},
                }),
            ),
            (
                Reason::new(ReasonCode::NotLoggedIn, operation),
                json!({
                    "reason_code": "NOT_LOGGED_IN",
                    "message": "The app is locked. Sign in to go on",
                    "evidence": {"operation": "config.apply"},
                }),
            ),
        ] {
            let refusal = Refusal::from(reason);
            assert_eq!(expected["message"], refusal.to_string());
            assert_eq!(serde_json::to_value(refusal).unwrap(), expected);
        }
    }

    #[test]
    fn the_events_are_written_as_in_19() {
        #[derive(Serialize)]
        struct Change {
            upsert: [Value; 0],
            remove: [Value; 0],
        }
        let (upsert, remove) = ([], []);
        let ts_ns = TsNs(1_762_960_000_123_000_000);
        let snapshot = EventEnvelope::snapshot("positions", 1042, ts_ns, json!({}));
        let delta = EventEnvelope::delta("positions", 1043, ts_ns, Change { upsert, remove });
        let snapshot = serde_json::to_string(&snapshot).unwrap();
        let delta = serde_json::to_string(&delta).unwrap();
        // The example leaves out the contents and the second time.
        let mut expected = example("\nEvent envelope:")
            .replace(r#""ts_ns": …"#, r#""ts_ns": 1762960000123000000"#)
            .replace('…', "");
        expected.retain(|symbol| !symbol.is_whitespace());
        assert_eq!(format!("{snapshot}{delta}"), expected);
    }

    #[test]
    fn a_refusal_names_the_operation_that_its_caller_has_made() {
        let written = |refusal: Refusal| serde_json::to_value(refusal).unwrap();
        let locked = |operation: &str| {
            let operation = EvidenceValue::Text(operation.to_owned());
            Refusal::from(Reason::new(
                ReasonCode::NotLoggedIn,
                [("operation", operation)],
            ))
        };
        let renamed = locked("subscribe").for_operation("heartbeat");
        assert_eq!(written(renamed), written(locked("heartbeat")));
        // One that names no operation stays as it is.
        let shape = || Refusal::invalid_shape("op", "why");
        let same = shape().for_operation("heartbeat");
        assert_eq!(written(same), written(shape()));
    }

    #[test]
    fn a_heartbeat_has_no_topic_and_no_seq() {
        let heartbeat = serde_json::to_string(&Heartbeat::at(TsNs(1_762_960_000_123_000_000)));
        let written = r#"{"v":1,"kind":"heartbeat","ts_ns":1762960000123000000}"#;
        assert_eq!(heartbeat.unwrap(), written);
        assert_eq!(
            Heartbeat::decl(&typescript_config()),
            "type Heartbeat = { v: number, kind: \"heartbeat\", ts_ns: number, };"
        );
    }

    #[test]
    fn the_typescript_types_are_what_the_page_receives() {
        let cfg = &typescript_config();
        assert_eq!(
            CommandEnvelope::<Order>::decl(cfg),
            "type CommandEnvelope<B> = \
             { command_id: string, idempotency_key: string, body: B, };"
        );
        assert_eq!(
            Accepted::decl(cfg),
            "type Accepted = { command_id: string, };"
        );
        assert_eq!(
            Refusal::decl(cfg),
            "type Refusal = \
             { reason_code: string, message: string, evidence: Record<string, unknown>, };"
        );
        assert_eq!(
            EventEnvelope::<Order>::decl(cfg),
            "type EventEnvelope<D> = { v: number, topic: string, \
             kind: \"snapshot\" | \"delta\", seq: number, ts_ns: number, data: D, };"
        );
        let plain = EventEnvelope::<Order>::decl(&ts_rs::Config::new());
        assert!(plain.contains("seq: bigint"), "{plain}");
    }
}
