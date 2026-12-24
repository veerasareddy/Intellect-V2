//! `QUERY config.section`, `COMMAND config.save_draft`, `COMMAND config.apply` and the topic
//! `config`.
//!
//! A setting is named by its id in the manifest.

use crate::envelope::Accepted;
use intellect_core::reason::ReasonCode;
use intellect_core::time::TsNs;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use ts_rs::TS;

/// The value of a setting: one variant for each `ValueType` of the manifest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(untagged)]
pub enum SettingValue {
    Int(i64),
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ConfigSectionRequest {
    pub section: String,
}

/// The effective values of a section and the version they belong to.
#[derive(Debug, Serialize, TS)]
pub struct ConfigSection {
    pub section: String,
    pub version: u64,
    pub values: BTreeMap<String, SettingValue>,
}

/// The body of `config.save_draft`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ConfigSaveDraft {
    pub section: String,
    pub values: BTreeMap<String, SettingValue>,
}

/// The answer to an accepted `config.save_draft`. `config.apply` names the draft by its version.
#[derive(Debug, Serialize, TS)]
pub struct ConfigDraftSaved {
    #[serde(flatten)]
    pub accepted: Accepted,
    pub draft_version: u64,
}

/// The body of `config.apply`. Its accepted answer is `Accepted`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ConfigApply {
    pub section: String,
    pub draft_version: u64,
}

/// The snapshot of the topic: the effective version of each section.
#[derive(Debug, Serialize, TS)]
pub struct ConfigSnapshot {
    pub versions: BTreeMap<String, u64>,
}

/// A delta of the topic: how an apply ended.
#[derive(Debug, Serialize, TS)]
#[serde(tag = "state", rename_all = "UPPERCASE")]
pub enum ConfigOutcome {
    Applied {
        section: String,
        version: u64,
        #[serde(with = "crate::envelope::ts_ns_integer")]
        #[ts(as = "i64")]
        effective_ts_ns: TsNs,
    },
    Rejected {
        #[serde(with = "crate::envelope::code_text")]
        #[ts(type = "string")]
        reason_code: ReasonCode,
        #[ts(type = "Record<string, unknown>")]
        evidence: Map<String, Value>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::{CommandEnvelope, typescript_config};
    use intellect_core::config::{MANIFEST, ValueType};
    use intellect_core::id::CommandId;
    use serde::de::DeserializeOwned;
    use serde_json::{from_value, json, to_string, to_value};

    const SPEC: &str = include_str!("../../../../docs/spec/interface/19-ui-contract.md");
    const SECTION: &str = "Updates & Backups";

    /// The code spans of 19 §4 "Config apply" that are JSON objects, without the ellipses.
    fn examples() -> Vec<Value> {
        let (_, after) = SPEC.split_once("\n### Config apply\n").unwrap();
        let section = after.split("\n### ").next().unwrap();
        let spans = section.split('`').skip(1).step_by(2);
        let objects = spans.filter(|span| span.starts_with('{'));
        objects
            .map(|text| {
                let text = text.replace("{ … }", "{}").replace('…', "7");
                serde_json::from_str(&text).unwrap()
            })
            .collect()
    }

    fn values(keep: i64) -> BTreeMap<String, SettingValue> {
        [("backups.keep".to_owned(), SettingValue::Int(keep))].into()
    }

    fn refuses_an_unknown_field<T: DeserializeOwned + std::fmt::Debug>(mut body: Value) {
        from_value::<T>(body.clone()).unwrap();
        body["reauth"] = json!({});
        let problem = from_value::<T>(body).unwrap_err().to_string();
        assert!(problem.starts_with("unknown field `reauth`"), "{problem}");
    }

    #[test]
    fn a_section_is_asked_for_and_answered_with_its_version_and_values() {
        let request = json!({"section": SECTION});
        let read: ConfigSectionRequest = from_value(request.clone()).unwrap();
        assert_eq!(read.section, SECTION);
        refuses_an_unknown_field::<ConfigSectionRequest>(request);

        let answer = ConfigSection {
            section: SECTION.to_owned(),
            version: 3,
            values: values(14),
        };
        assert_eq!(
            to_string(&answer).unwrap(),
            r#"{"section":"Updates & Backups","version":3,"values":{"backups.keep":14}}"#
        );
    }

    #[test]
    fn a_draft_is_saved_with_its_values_and_answered_with_its_version() {
        let body = json!({"section": SECTION, "values": {"backups.keep": 15}});
        let read: ConfigSaveDraft = from_value(body.clone()).unwrap();
        assert_eq!((read.section.as_str(), read.values), (SECTION, values(15)));
        refuses_an_unknown_field::<ConfigSaveDraft>(body);

        let bytes = 0x019b_76da_a87b_7f5a_875c_a9ea_93f1_edc5_u128.to_be_bytes();
        let command_id = CommandId::from_bytes(bytes).unwrap();
        let answer = ConfigDraftSaved {
            accepted: Accepted { command_id },
            draft_version: 43,
        };
        assert_eq!(
            to_string(&answer).unwrap(),
            r#"{"command_id":"019b76da-a87b-7f5a-875c-a9ea93f1edc5","draft_version":43}"#
        );
    }

    #[test]
    fn an_apply_and_its_outcomes_have_the_shapes_of_19() {
        let [apply, _accepted, applied, rejected] = &examples()[..] else {
            panic!("19 §4 has other examples");
        };
        let read: ConfigApply = from_value(apply.clone()).unwrap();
        assert_eq!((read.section.as_str(), read.draft_version), ("shields", 43));
        refuses_an_unknown_field::<ConfigApply>(apply.clone());

        let outcome = ConfigOutcome::Applied {
            section: "shields".to_owned(),
            version: 43,
            effective_ts_ns: TsNs(7),
        };
        assert_eq!(&to_value(outcome).unwrap(), applied);
        let outcome = ConfigOutcome::Rejected {
            reason_code: ReasonCode::ConfigValidationFailed,
            evidence: Map::new(),
        };
        assert_eq!(&to_value(outcome).unwrap(), rejected);
    }

    #[test]
    fn the_snapshot_has_the_effective_version_of_each_section() {
        let versions = [(SECTION.to_owned(), 3)].into();
        assert_eq!(
            to_string(&ConfigSnapshot { versions }).unwrap(),
            r#"{"versions":{"Updates & Backups":3}}"#
        );
    }

    #[test]
    fn every_type_of_the_manifest_has_its_value_on_the_wire() {
        // No wildcard: a new `ValueType` does not compile here until the wire has it too.
        let written = |value_type: &ValueType| match value_type {
            ValueType::Int { default, .. } => (SettingValue::Int(*default), json!(default)),
        };
        for entry in MANIFEST {
            let (value, on_the_wire) = written(&entry.value_type);
            assert_eq!(to_value(value).unwrap(), on_the_wire);
            assert_eq!(from_value::<SettingValue>(on_the_wire).unwrap(), value);
        }
        for other in [json!("14"), json!(14.0), json!(true), json!(null)] {
            assert!(from_value::<SettingValue>(other).is_err());
        }
    }

    #[test]
    fn the_typescript_types_are_what_the_page_sends_and_receives() {
        let cfg = &typescript_config();
        for (written, expected) in [
            (SettingValue::decl(cfg), "type SettingValue = number;"),
            (
                ConfigSectionRequest::decl(cfg),
                "type ConfigSectionRequest = { section: string, };",
            ),
            (
                ConfigSection::decl(cfg),
                "type ConfigSection = { section: string, version: number, \
                 values: { [key in string]: SettingValue }, };",
            ),
            (
                ConfigSaveDraft::decl(cfg),
                "type ConfigSaveDraft = { section: string, \
                 values: { [key in string]: SettingValue }, };",
            ),
            (
                ConfigDraftSaved::decl(cfg),
                "type ConfigDraftSaved = { draft_version: number, command_id: string, };",
            ),
            (
                ConfigApply::decl(cfg),
                "type ConfigApply = { section: string, draft_version: number, };",
            ),
            (
                ConfigSnapshot::decl(cfg),
                "type ConfigSnapshot = { versions: { [key in string]: number }, };",
            ),
            (
                ConfigOutcome::decl(cfg),
                "type ConfigOutcome = { \"state\": \"APPLIED\", section: string, \
                 version: number, effective_ts_ns: number, } | { \"state\": \"REJECTED\", \
                 reason_code: string, evidence: Record<string, unknown>, };",
            ),
        ] {
            assert_eq!(written, expected);
        }
    }

    #[test]
    fn the_bodies_are_read_through_the_command_envelope() {
        let command = |body: Value| {
            json!({
                "command_id": "019b76da-a87b-7f5a-875c-a9ea93f1edc5",
                "idempotency_key": "0123456789abcdef".repeat(4),
                "body": body,
            })
        };
        let apply = command(json!({"section": SECTION, "draft_version": 2}));
        let read = CommandEnvelope::<ConfigApply>::read(apply).unwrap();
        assert_eq!(read.body.draft_version, 2);
        let draft = command(json!({"section": SECTION, "values": {"backups.keep": "15"}}));
        let refusal = CommandEnvelope::<ConfigSaveDraft>::read(draft).unwrap_err();
        assert_eq!(to_value(refusal).unwrap()["evidence"]["field"], "body");
    }
}
