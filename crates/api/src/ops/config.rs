//! `QUERY config.section`, `COMMAND config.save_draft`, `COMMAND config.apply` and the topic
//! `config`. The check of a change, the history and the bundle are in `types::studio`.
//!
//! A setting is named by its id in the manifest.

use crate::envelope::Accepted;
use crate::ops::session::Reauth;
use intellect_core::config::{self, ConfigError, Field};
use intellect_core::id::{CommandId, canonical_text};
use intellect_core::reason::ReasonCode;
use intellect_core::time::TsNs;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use ts_rs::TS;

/// The value of a setting as JSON has it. What it stands for, only the type of the setting says.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(untagged)]
pub enum SettingValue {
    Flag(bool),
    Int(i64),
    /// Also a percentage, a price, an amount and a time of day.
    Text(String),
    List(Vec<String>),
    Unset,
}

impl From<&config::SettingValue> for SettingValue {
    fn from(value: &config::SettingValue) -> Self {
        match value {
            config::SettingValue::Flag(flag) => Self::Flag(*flag),
            config::SettingValue::Int(number) => Self::Int(*number),
            config::SettingValue::List(items) => Self::List(items.clone()),
            config::SettingValue::Unset => Self::Unset,
            text => Self::Text(text.to_string()),
        }
    }
}

impl SettingValue {
    /// Reads it by the type of the setting and refuses a value outside the bounds.
    pub fn read(&self, field: &Field<'_>) -> Result<config::SettingValue, ConfigError> {
        let value = self.typed(field)?;
        field.check(&value)?;
        Ok(value)
    }

    /// The same of a value that this build may have no more: one outside its bounds is read too.
    pub(crate) fn read_earlier(
        &self,
        field: &Field<'_>,
    ) -> Result<config::SettingValue, ConfigError> {
        let value = self.typed(field)?;
        match field.check(&value) {
            Ok(()) | Err(ConfigError::OutOfBounds { .. } | ConfigError::NotAChoice { .. }) => {
                Ok(value)
            }
            Err(error) => Err(error),
        }
    }

    fn typed(&self, field: &Field<'_>) -> Result<config::SettingValue, ConfigError> {
        Ok(match self {
            Self::Flag(flag) => config::SettingValue::Flag(*flag),
            Self::Int(number) => config::SettingValue::Int(*number),
            Self::Text(text) => field.entry.value_type.read(text)?,
            Self::List(items) => config::SettingValue::List(items.clone()),
            Self::Unset => config::SettingValue::Unset,
        })
    }
}

/// A field with an applied value that is not yet in force (18 §Activation). The engine uses
/// `in_force`, and `value` waits: the version `version` has set it, and the latest one still holds
/// it.
#[derive(Clone, Debug, Serialize, TS)]
pub struct ConfigWaitingItem {
    pub field: String,
    #[ts(as = "SettingValue")]
    pub in_force: config::SettingValue,
    #[ts(as = "SettingValue")]
    pub value: config::SettingValue,
    pub version: u64,
    pub waits_for: WaitsFor,
}

/// The moment at which a waiting value takes effect: once its scope is flat, or at the next start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum WaitsFor {
    NextFlat,
    Restart,
}

/// A field whose waiting value took effect. The version `version` holds the value.
#[derive(Debug, Serialize, TS)]
pub struct ConfigInForceItem {
    pub field: String,
    #[ts(as = "SettingValue")]
    pub value: config::SettingValue,
    pub version: u64,
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ConfigSectionRequest {
    pub section: String,
}

/// The values in force of a section, its waiting items and the latest version of the
/// configuration.
#[derive(Debug, Serialize, TS)]
pub struct ConfigSection {
    pub version: u64,
    #[ts(as = "BTreeMap<String, SettingValue>")]
    pub values: BTreeMap<String, config::SettingValue>,
    pub waiting: Vec<ConfigWaitingItem>,
}

/// The body of `config.save_draft`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ConfigSaveDraft {
    pub values: BTreeMap<String, SettingValue>,
}

/// The answer to an accepted `config.save_draft`. `config.apply` names the draft by its hash.
#[derive(Debug, Serialize, TS)]
pub struct ConfigDraftSaved {
    #[serde(flatten)]
    pub accepted: Accepted,
    pub draft_hash: String,
}

/// The body of `config.apply`. Its accepted answer is `Accepted`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ConfigApply {
    pub draft_hash: String,
    // Where the check asks for it.
    pub reauth: Option<Reauth>,
}

/// The snapshot of the topic: the latest version of the configuration and every waiting item.
#[derive(Debug, Serialize, TS)]
pub struct ConfigSnapshot {
    pub version: u64,
    pub waiting: Vec<ConfigWaitingItem>,
}

/// A delta of the topic: how an apply or a rollback ended, or that waiting values took effect.
/// `command_id` is that of the command it answers, and `null` when the engine made the version
/// itself.
#[derive(Debug, Serialize, TS)]
#[serde(tag = "state", rename_all = "UPPERCASE")]
pub enum ConfigOutcome {
    Applied {
        #[serde(with = "id_or_null")]
        #[ts(type = "string | null")]
        command_id: Option<CommandId>,
        version: u64,
        #[serde(with = "crate::envelope::ts_ns_integer")]
        #[ts(as = "i64")]
        applied_ts_ns: TsNs,
        waiting: Vec<ConfigWaitingItem>,
    },
    Rejected {
        #[serde(with = "id_or_null")]
        #[ts(type = "string | null")]
        command_id: Option<CommandId>,
        #[serde(with = "crate::envelope::code_text")]
        #[ts(type = "string")]
        reason_code: ReasonCode,
        #[ts(type = "Record<string, unknown>")]
        evidence: Map<String, Value>,
    },
    /// The listed fields wait no more.
    #[serde(rename = "IN_FORCE")]
    InForce { fields: Vec<ConfigInForceItem> },
}

mod id_or_null {
    use super::{CommandId, Serializer, canonical_text};

    pub fn serialize<S: Serializer>(id: &Option<CommandId>, to: S) -> Result<S::Ok, S::Error> {
        match id {
            Some(id) => to.serialize_str(&canonical_text(id.as_bytes())),
            None => to.serialize_none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::{CommandEnvelope, typescript_config};
    use intellect_core::id::CommandId;
    use serde::de::DeserializeOwned;
    use serde_json::{from_str, from_value, json, to_string, to_value};
    use std::fmt::Debug;

    const SPEC: &str = include_str!("../../../../docs/spec/interface/19-ui-contract.md");
    const SECTION: &str = "Updates & Backups";
    const ID: &str = "019b76da-a87b-7f5a-875c-a9ea93f1edc5";

    /// The code spans of 19 §4 "Config apply" that are JSON objects, as serde writes them: without
    /// the spaces between their parts. A 7 stands for each ellipsis.
    fn examples() -> Vec<String> {
        let (_, after) = SPEC.split_once("\n### Config apply\n").unwrap();
        let section = after.split("\n### ").next().unwrap();
        assert!(!section.contains("```"), "an example that is not a span");
        let spans = section.split('`').skip(1).step_by(2);
        let objects = spans.filter(|span| span.starts_with('{'));
        objects
            .map(|span| {
                let mut example = span.replace('…', "7");
                let mut in_text = false;
                example.retain(|symbol| {
                    in_text ^= symbol == '"';
                    in_text || !symbol.is_whitespace()
                });
                example
            })
            .collect()
    }

    fn values<const N: usize>(values: [(&str, i64); N]) -> BTreeMap<String, config::SettingValue> {
        let number = config::SettingValue::Int;
        let values = values.map(|(field, value)| (field.to_owned(), number(value)));
        values.into()
    }

    /// The same as the page sends it.
    fn sent<const N: usize>(values: [(&str, i64); N]) -> BTreeMap<String, SettingValue> {
        let values = values.map(|(field, value)| (field.to_owned(), SettingValue::Int(value)));
        values.into()
    }

    fn accepted_answer() -> Accepted {
        let bytes = 0x019b_76da_a87b_7f5a_875c_a9ea_93f1_edc5_u128.to_be_bytes();
        let command_id = CommandId::from_bytes(bytes).unwrap();
        Accepted { command_id }
    }

    /// `body` is read as it is, and refused once it also carries `field`.
    fn refuses_an_unknown_field<T: DeserializeOwned + Debug>(mut body: Value, field: &str) {
        from_value::<T>(body.clone()).unwrap();
        body[field] = json!(7);
        let problem = from_value::<T>(body).unwrap_err().to_string();
        let expected = format!("unknown field `{field}`");
        assert!(problem.starts_with(&expected), "{problem}");
    }

    #[test]
    fn a_section_is_asked_for_and_answered_with_its_version_and_values() {
        let request = json!({"section": SECTION});
        let read: ConfigSectionRequest = from_value(request.clone()).unwrap();
        assert_eq!(read.section, SECTION);
        refuses_an_unknown_field::<ConfigSectionRequest>(request, "reauth");

        let answer = ConfigSection {
            version: 3,
            values: values([("backups.keep", 14)]),
            waiting: vec![],
        };
        assert_eq!(
            to_string(&answer).unwrap(),
            r#"{"version":3,"values":{"backups.keep":14},"waiting":[]}"#
        );
    }

    #[test]
    fn a_draft_is_saved_with_its_values_and_answered_with_its_hash() {
        let body = json!({"values": {"backups.keep": 15}});
        let read: ConfigSaveDraft = from_value(body.clone()).unwrap();
        assert_eq!(read.values, sent([("backups.keep", 15)]));
        refuses_an_unknown_field::<ConfigSaveDraft>(body, "reauth");

        let answer = ConfigDraftSaved {
            accepted: accepted_answer(),
            draft_hash: "9f1c".to_owned(),
        };
        assert_eq!(
            to_string(&answer).unwrap(),
            r#"{"command_id":"019b76da-a87b-7f5a-875c-a9ea93f1edc5","draft_hash":"9f1c"}"#
        );
    }

    #[test]
    fn an_apply_and_its_outcomes_have_the_shapes_of_19() {
        let examples = examples();
        let [
            draft,
            saved,
            apply,
            accepted,
            item,
            snapshot,
            applied,
            rejected,
            in_force,
            request,
            answer,
        ] = &examples[..]
        else {
            panic!("19 §4 has other examples");
        };
        let [keep, sessions] = ["backups.keep", "market.option_bar_sessions"];
        let read: ConfigSaveDraft = from_str(draft).unwrap();
        assert_eq!(read.values, sent([(keep, 15), (sessions, 7)]));
        let read: ConfigApply = from_str(apply).unwrap();
        assert_eq!(read.draft_hash, "9f1c7");
        let read: ConfigSectionRequest = from_str(request).unwrap();
        assert_eq!(read.section, "Instruments");

        // The examples cut the command id short.
        let with_id = |example: &str| example.replace("01JD7", ID);
        let written = to_string(&ConfigDraftSaved {
            accepted: accepted_answer(),
            draft_hash: "9f1c7".to_owned(),
        });
        assert_eq!(written.unwrap(), with_id(saved));
        assert_eq!(to_string(&accepted_answer()).unwrap(), with_id(accepted));

        let version: u64 = 44;
        let waits = || {
            let [in_force, value] = [5, 7].map(config::SettingValue::Int);
            ConfigWaitingItem {
                field: sessions.to_owned(),
                in_force,
                value,
                version,
                waits_for: WaitsFor::Restart,
            }
        };
        assert_eq!(&to_string(&waits()).unwrap(), item);
        let written = to_string(&ConfigSnapshot {
            version: version - 1,
            waiting: vec![],
        });
        assert_eq!(&written.unwrap(), snapshot);
        let command_id = Some(accepted_answer().command_id);
        let written = to_string(&ConfigOutcome::Applied {
            command_id,
            version,
            applied_ts_ns: TsNs(7),
            waiting: vec![waits()],
        });
        assert_eq!(written.unwrap(), with_id(applied));
        let written = to_string(&ConfigSection {
            version,
            values: values([("instrument.SPX.strike_window", 20), (sessions, 5)]),
            waiting: vec![waits()],
        });
        assert_eq!(&written.unwrap(), answer);

        // Compared as values: the evidence is a map, which has an order of its own.
        let rejected: Value = from_str(&with_id(rejected)).unwrap();
        let written = to_value(ConfigOutcome::Rejected {
            command_id,
            reason_code: ReasonCode::ConfigValidationFailed,
            evidence: rejected["evidence"].as_object().unwrap().clone(),
        });
        assert_eq!(written.unwrap(), rejected);

        let written = to_string(&ConfigOutcome::InForce {
            fields: vec![ConfigInForceItem {
                field: sessions.to_owned(),
                value: config::SettingValue::Int(7),
                version,
            }],
        });
        assert_eq!(&written.unwrap(), in_force);
    }

    #[test]
    fn an_outcome_has_all_its_fields_when_its_list_or_its_evidence_is_empty() {
        let applied = ConfigOutcome::Applied {
            command_id: None,
            version: 2,
            applied_ts_ns: TsNs(7),
            waiting: vec![],
        };
        assert_eq!(
            to_string(&applied).unwrap(),
            r#"{"state":"APPLIED","command_id":null,"version":2,"applied_ts_ns":7,"waiting":[]}"#
        );
        let rejected = ConfigOutcome::Rejected {
            command_id: None,
            reason_code: ReasonCode::ConfigValidationFailed,
            evidence: Map::new(),
        };
        let written = to_string(&rejected).unwrap();
        let expected = concat!(
            r#"{"state":"REJECTED","command_id":null,"#,
            r#""reason_code":"CONFIG_VALIDATION_FAILED","evidence":{}}"#,
        );
        assert_eq!(written, expected);
    }

    #[test]
    fn an_apply_carries_the_password_only_where_it_is_asked_for() {
        let apply = json!({"draft_hash": "9f1c", "reauth": {"password": "a word"}});
        assert!(from_value::<ConfigApply>(apply).unwrap().reauth.is_some());
        for without in [
            json!({"draft_hash": "9f1c"}),
            json!({"draft_hash": "9f1c", "reauth": null}),
        ] {
            assert!(from_value::<ConfigApply>(without).unwrap().reauth.is_none());
        }
    }

    #[test]
    fn a_request_without_its_field_is_refused() {
        fn refuses_an_empty_body<T: DeserializeOwned + Debug>(field: &str) {
            let problem = from_value::<T>(json!({})).unwrap_err().to_string();
            assert_eq!(problem, format!("missing field `{field}`"));
        }
        refuses_an_empty_body::<ConfigSectionRequest>("section");
        refuses_an_empty_body::<ConfigSaveDraft>("values");
        refuses_an_empty_body::<ConfigApply>("draft_hash");
    }

    #[test]
    fn a_draft_that_still_names_a_section_is_refused() {
        let body = json!({"values": {"backups.keep": 15}});
        refuses_an_unknown_field::<ConfigSaveDraft>(body, "section");
    }

    #[test]
    fn an_apply_that_still_names_a_section_is_refused() {
        refuses_an_unknown_field::<ConfigApply>(json!({"draft_hash": "9f1c"}), "section");
    }

    #[test]
    fn an_apply_that_still_names_a_draft_version_is_refused() {
        refuses_an_unknown_field::<ConfigApply>(json!({"draft_hash": "9f1c"}), "draft_version");
    }

    #[test]
    fn the_snapshot_has_the_latest_version_and_every_waiting_item() {
        let item = |field: &str, [in_force, value]: [i64; 2], version, waits_for| {
            let [in_force, value] = [in_force, value].map(config::SettingValue::Int);
            ConfigWaitingItem {
                field: field.to_owned(),
                in_force,
                value,
                version,
                waits_for,
            }
        };
        let snapshot = ConfigSnapshot {
            version: 4,
            waiting: vec![
                item("a", [5, 7], 3, WaitsFor::Restart),
                item("b", [7, 5], 2, WaitsFor::NextFlat),
            ],
        };
        let expected = json!({"version": 4, "waiting": [
            {"field": "a", "in_force": 5, "value": 7, "version": 3, "waits_for": "RESTART"},
            {"field": "b", "in_force": 7, "value": 5, "version": 2, "waits_for": "NEXT_FLAT"},
        ]});
        assert_eq!(to_value(snapshot).unwrap(), expected);
    }

    /// How a value of each type is read, `ConfigAuthority` proves on the whole way of a setting.
    #[test]
    fn a_value_is_true_or_false_a_whole_number_a_text_a_list_of_texts_or_null() {
        for (value, on_the_wire) in [
            (SettingValue::Flag(false), json!(false)),
            (SettingValue::Int(i64::MIN), json!(i64::MIN)),
            (SettingValue::Text("0.25".to_owned()), json!("0.25")),
            (SettingValue::List(vec!["a".to_owned()]), json!(["a"])),
            (SettingValue::Unset, json!(null)),
        ] {
            assert_eq!(to_value(&value).unwrap(), on_the_wire);
            assert_eq!(from_value::<SettingValue>(on_the_wire).unwrap(), value);
        }
        // A number with a decimal point has no exact value, so a share or an amount is a text.
        for other in [
            json!(14.0),
            json!(0.25),
            json!([1]),
            json!([["a"]]),
            json!({"a": 1}),
        ] {
            assert!(from_value::<SettingValue>(other).is_err());
        }
    }

    #[test]
    fn the_typescript_types_are_what_the_page_sends_and_receives() {
        let cfg = &typescript_config();
        for (written, expected) in [
            (
                SettingValue::decl(cfg),
                "type SettingValue = boolean | number | string | Array<string> | null;",
            ),
            (
                ConfigWaitingItem::decl(cfg),
                "type ConfigWaitingItem = { field: string, in_force: SettingValue, \
                 value: SettingValue, version: number, waits_for: WaitsFor, };",
            ),
            (
                WaitsFor::decl(cfg),
                "type WaitsFor = \"NEXT_FLAT\" | \"RESTART\";",
            ),
            (
                ConfigSectionRequest::decl(cfg),
                "type ConfigSectionRequest = { section: string, };",
            ),
            (
                ConfigSection::decl(cfg),
                "type ConfigSection = { version: number, \
                 values: { [key in string]: SettingValue }, waiting: Array<ConfigWaitingItem>, };",
            ),
            (
                ConfigSaveDraft::decl(cfg),
                "type ConfigSaveDraft = { values: { [key in string]: SettingValue }, };",
            ),
            (
                ConfigDraftSaved::decl(cfg),
                "type ConfigDraftSaved = { draft_hash: string, command_id: string, };",
            ),
            (
                ConfigApply::decl(cfg),
                "type ConfigApply = { draft_hash: string, reauth: Reauth | null, };",
            ),
            (
                ConfigSnapshot::decl(cfg),
                "type ConfigSnapshot = { version: number, waiting: Array<ConfigWaitingItem>, };",
            ),
            (
                ConfigOutcome::decl(cfg),
                "type ConfigOutcome = { \"state\": \"APPLIED\", command_id: string | null, \
                 version: number, applied_ts_ns: number, waiting: Array<ConfigWaitingItem>, } | \
                 { \"state\": \"REJECTED\", command_id: string | null, reason_code: string, \
                 evidence: Record<string, unknown>, } | \
                 { \"state\": \"IN_FORCE\", fields: Array<ConfigInForceItem>, };",
            ),
            (
                ConfigInForceItem::decl(cfg),
                "type ConfigInForceItem = { field: string, value: SettingValue, version: number, };",
            ),
        ] {
            assert_eq!(written, expected);
        }
    }

    #[test]
    fn the_bodies_are_read_through_the_command_envelope() {
        let command = |body: Value| {
            json!({
                "command_id": ID,
                "idempotency_key": "0123456789abcdef".repeat(4),
                "body": body,
            })
        };
        let apply = command(json!({"draft_hash": "9f1c"}));
        let read = CommandEnvelope::<ConfigApply>::read(apply).unwrap();
        assert_eq!(read.body.draft_hash, "9f1c");
        let draft = command(json!({"values": {"backups.keep": 15.0}}));
        let refusal = CommandEnvelope::<ConfigSaveDraft>::read(draft).unwrap_err();
        assert_eq!(to_value(refusal).unwrap()["evidence"]["field"], "body");
    }
}
