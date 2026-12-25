//! `QUERY system.version` and `QUERY system.status`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, PartialEq, Eq, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct SystemVersionRequest {}

/// The page compares the contract version with its own when it starts (19 §1).
#[derive(Debug, Serialize, TS)]
pub struct SystemVersion {
    pub build_version: String,
    pub build_commit: String,
    pub contract_version: String,
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct SystemStatusRequest {}

/// What a locked app may know (19 §4). A field of 19 that is not here is not known yet: it comes
/// with the task that fills it.
#[derive(Debug, Serialize, TS)]
pub struct SystemStatus {
    pub data_state: DataState,
    pub owner: OwnerStatus,
}

/// `Ready` once the check of the data at the start has ended.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum DataState {
    Checking,
    Updating,
    Ready,
}

/// `earlier_install` says that this is a first run on a computer where Intellect had an owner
/// before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub struct OwnerStatus {
    pub state: OwnerState,
    pub earlier_install: bool,
}

/// The journal says whether there is an owner. `SecretMissing` says that the secret store no longer
/// holds their sign-in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OwnerState {
    None,
    Present,
    SecretMissing,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::typescript_config;
    use serde_json::{Value, from_str, json, to_string, to_value};

    #[test]
    fn the_request_is_an_empty_object() {
        assert_eq!(
            from_str::<SystemVersionRequest>("{}").unwrap(),
            SystemVersionRequest {}
        );
        let refused = from_str::<SystemVersionRequest>(r#"{"section":"x"}"#).unwrap_err();
        assert!(refused.to_string().starts_with("unknown field `section`"));
        assert_eq!(
            SystemVersionRequest::decl(&typescript_config()),
            "type SystemVersionRequest = Record<symbol, never>;"
        );
        from_str::<SystemStatusRequest>("{}").unwrap();
        let refused = from_str::<SystemStatusRequest>(r#"{"section":"x"}"#).unwrap_err();
        assert!(refused.to_string().starts_with("unknown field `section`"));
        assert_eq!(
            SystemStatusRequest::decl(&typescript_config()),
            "type SystemStatusRequest = Record<symbol, never>;"
        );
    }

    #[test]
    fn the_answer_has_the_build_and_the_contract_version() {
        let answer = SystemVersion {
            build_version: "2.0.0".to_owned(),
            build_commit: "15767d9".to_owned(),
            contract_version: "ba78".to_owned(),
        };
        assert_eq!(
            to_string(&answer).unwrap(),
            r#"{"build_version":"2.0.0","build_commit":"15767d9","contract_version":"ba78"}"#
        );
        assert_eq!(
            SystemVersion::decl(&typescript_config()),
            "type SystemVersion = \
             { build_version: string, build_commit: string, contract_version: string, };"
        );
    }

    #[test]
    fn the_status_has_the_words_of_19() {
        const SPEC: &str = include_str!("../../../../docs/spec/interface/19-ui-contract.md");
        let (_, after) = SPEC.split_once("`QUERY system.status` adds these").unwrap();
        let (_, block) = after.split_once("```json\n").unwrap();
        let block = block.split_once("```").unwrap().0;
        let status = |data_state, state| SystemStatus {
            data_state,
            owner: OwnerStatus {
                state,
                earlier_install: false,
            },
        };
        // The three words of each state, in the order of 19.
        let states = [
            status(DataState::Checking, OwnerState::None),
            status(DataState::Updating, OwnerState::Present),
            status(DataState::Ready, OwnerState::SecretMissing),
        ];
        let states = states.map(|status| to_value(status).unwrap());
        let words = |pointer: &str| -> Vec<Value> {
            let word = |status: &Value| status.pointer(pointer).unwrap().clone();
            states.iter().map(word).collect()
        };
        let listed = |words: Vec<Value>| {
            let words: Vec<String> = words.iter().map(Value::to_string).collect();
            words.join(" | ")
        };
        for line in [
            format!(r#""data_state": {}"#, listed(words("/data_state"))),
            format!(r#""owner": {{ "state": {}"#, listed(words("/owner/state"))),
        ] {
            assert!(block.contains(&line), "{line}");
        }
        assert!(block.contains(r#""earlier_install": false"#));
        let owner = json!({"state": "NONE", "earlier_install": false});
        assert_eq!(states[0], json!({"data_state": "CHECKING", "owner": owner}));
        let cfg = &typescript_config();
        assert_eq!(
            SystemStatus::decl(cfg),
            "type SystemStatus = { data_state: DataState, owner: OwnerStatus, };"
        );
        assert_eq!(
            DataState::decl(cfg),
            "type DataState = \"CHECKING\" | \"UPDATING\" | \"READY\";"
        );
        assert_eq!(
            OwnerStatus::decl(cfg),
            "type OwnerStatus = { state: OwnerState, earlier_install: boolean, };"
        );
        assert_eq!(
            OwnerState::decl(cfg),
            "type OwnerState = \"NONE\" | \"PRESENT\" | \"SECRET_MISSING\";"
        );
    }
}
