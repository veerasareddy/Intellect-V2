//! `QUERY system.version` and `QUERY system.status`.

use crate::types::market::SessionKind;
use crate::types::system::MarketSessions;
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
    // Left out until the data is `READY`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub owner: Option<OwnerStatus>,
    // How many alerts wait for the owner. Left out like `owner`, and once nobody makes alerts any
    // more: that is no zero.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub alerts_waiting: Option<u32>,
    // The one that is loaded. It is left out otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub session: Option<PlayedSession>,
    // Left out until the data is `READY`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub sessions: Option<MarketSessions>,
    // True from a Quit that was asked before the data was `READY`: it follows the end of the check, and the
    // start page says so (19 §4, ADR-0056). It is left out otherwise, and always once the data is `READY`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub quit_waits: Option<bool>,
}

impl SystemStatus {
    /// Nothing but the state of the data: every other field is left out until it is known.
    pub fn new(data_state: DataState) -> Self {
        Self {
            data_state,
            owner: None,
            alerts_waiting: None,
            session: None,
            sessions: None,
            quit_waits: None,
        }
    }
}
/// What a locked page has to know of a session, to show its banner and "Leave" (33 §5, point 4).
#[derive(Debug, Serialize, TS)]
pub struct PlayedSession {
    // As in `player.sessions`.
    pub session: String,
    pub kind: SessionKind,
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
/// before. `setup_due` says that the set-up list of 25 §2 comes after the sign-in (ADR-0063).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub struct OwnerStatus {
    pub state: OwnerState,
    pub earlier_install: bool,
    pub setup_due: bool,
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

/// How the shell rejects each call once the start has failed: with the reason, which the page shows
/// whole. Every other rejection is a text, also one that Tauri makes, so the page can tell them
/// apart.
#[derive(Debug, Serialize, TS)]
pub struct StartFailure {
    pub start_failed: String,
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
    fn a_failed_start_is_an_object_with_its_reason() {
        let failure = StartFailure {
            start_failed: "why\nso".to_owned(),
        };
        assert_eq!(
            to_string(&failure).unwrap(),
            r#"{"start_failed":"why\nso"}"#
        );
        assert_eq!(
            StartFailure::decl(&typescript_config()),
            "type StartFailure = { start_failed: string, };"
        );
    }

    #[test]
    fn the_status_has_the_words_of_19() {
        const SPEC: &str = include_str!("../../../../docs/spec/interface/19-ui-contract.md");
        let (_, after) = SPEC.split_once("`QUERY system.status` adds these").unwrap();
        let (_, block) = after.split_once("```json\n").unwrap();
        let block = block.split_once("```").unwrap().0;
        let status = |data_state, state| {
            let owner = OwnerStatus {
                state,
                earlier_install: false,
                setup_due: true,
            };
            let status = SystemStatus {
                owner: Some(owner),
                alerts_waiting: Some(2),
                ..SystemStatus::new(data_state)
            };
            to_value(status).unwrap()
        };
        // The three words of each state, in the order of 19.
        let states = [
            status(DataState::Checking, OwnerState::None),
            status(DataState::Updating, OwnerState::Present),
            status(DataState::Ready, OwnerState::SecretMissing),
        ];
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
        assert!(block.contains(r#""setup_due": true"#));
        let owner = json!({"state": "SECRET_MISSING", "earlier_install": false, "setup_due": true});
        assert!(block.contains(r#""alerts_waiting": 2,"#));
        assert_eq!(
            states[2],
            json!({"data_state": "READY", "owner": owner, "alerts_waiting": 2})
        );
        // Absent, and never `null`, while the data is checked.
        let mut checking = SystemStatus::new(DataState::Checking);
        assert_eq!(
            to_string(&checking).unwrap(),
            r#"{"data_state":"CHECKING"}"#
        );
        // A Quit that waits for the end of the check is the one more word (ADR-0056).
        checking.quit_waits = Some(true);
        assert_eq!(
            to_string(&checking).unwrap(),
            r#"{"data_state":"CHECKING","quit_waits":true}"#
        );
        let played = PlayedSession {
            session: "sample-day".to_owned(),
            kind: SessionKind::Synthetic,
        };
        assert_eq!(
            to_string(&played).unwrap(),
            r#"{"session":"sample-day","kind":"SYNTHETIC"}"#
        );
        let cfg = &typescript_config();
        assert_eq!(
            SystemStatus::decl(cfg),
            "type SystemStatus = \
             { data_state: DataState, owner?: OwnerStatus, alerts_waiting?: number, \
             session?: PlayedSession, sessions?: MarketSessions, quit_waits?: boolean, };"
        );
        assert_eq!(
            PlayedSession::decl(cfg),
            "type PlayedSession = { session: string, kind: SessionKind, };"
        );
        assert_eq!(
            DataState::decl(cfg),
            "type DataState = \"CHECKING\" | \"UPDATING\" | \"READY\";"
        );
        assert_eq!(
            OwnerStatus::decl(cfg),
            "type OwnerStatus = { state: OwnerState, earlier_install: boolean, setup_due: boolean, };"
        );
        assert_eq!(
            OwnerState::decl(cfg),
            "type OwnerState = \"NONE\" | \"PRESENT\" | \"SECRET_MISSING\";"
        );
    }
}
