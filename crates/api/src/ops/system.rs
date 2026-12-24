//! `QUERY system.version`.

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::typescript_config;
    use serde_json::{from_str, to_string};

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
}
