//! The owner and their session (19 §4, 21 §5): `COMMAND owner.create`, `COMMAND session.login`,
//! `COMMAND session.logout`, `COMMAND owner.confirm_recovery_code` and `COMMAND owner.finish_setup`.

use crate::envelope::Accepted;
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use std::fmt;
use std::hint::black_box;
use std::mem;
use ts_rs::TS;

/// A password or a recovery code on its way through the engine. It is in no `Debug` text and in no
/// error, and only `secret_text` writes it.
pub struct Secret(String);

impl Secret {
    pub fn new(text: String) -> Self {
        Self(text)
    }

    pub fn text(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

impl<'de> Deserialize<'de> for Secret {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        // Read as a `String`, a value of another kind would be repeated in the error of serde. What
        // is left for `?` is a field that is missing, and that error names the field.
        match Value::deserialize(from)? {
            Value::String(text) => Ok(Self(text)),
            _ => Err(D::Error::custom("not a text")),
        }
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        wiped(mem::take(&mut self.0));
    }
}

/// The memory of the text with a zero in each of its bytes.
fn wiped(text: String) -> Vec<u8> {
    let mut bytes = text.into_bytes();
    bytes.fill(0);
    // The compiler must take it that somebody reads the zeros, or it could leave them out.
    black_box(bytes)
}

mod secret_text {
    use super::{Secret, Serializer};

    pub fn serialize<S: Serializer>(secret: &Option<Secret>, to: S) -> Result<S::Ok, S::Error> {
        match secret {
            Some(secret) => to.serialize_str(secret.text()),
            None => to.serialize_none(),
        }
    }
}

/// The body of `owner.create`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct OwnerCreate {
    #[ts(type = "string")]
    pub password: Secret,
    #[ts(type = "string")]
    pub password_again: Secret,
}

/// The body of `session.login`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct SessionLogin {
    #[ts(type = "string")]
    pub password: Secret,
}

/// The answer to an accepted `owner.create` or `session.login`: the session is open.
///
/// The code is there while none is confirmed. The answer to a resend has none, so a page that did
/// not see it gets another one at the next sign-in.
#[derive(Debug, Serialize, TS)]
pub struct SignedIn {
    #[serde(flatten)]
    pub accepted: Accepted,
    #[serde(with = "secret_text", skip_serializing_if = "Option::is_none")]
    #[ts(as = "Option<String>", optional)]
    pub recovery_code: Option<Secret>,
}

/// The body of `session.logout`. Its accepted answer is `Accepted`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct SessionLogout {}

/// The body of `owner.confirm_recovery_code`: the code that was offered last, sent back by the page.
/// Its accepted answer is `Accepted`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct OwnerConfirmRecoveryCode {
    #[ts(type = "string")]
    pub recovery_code: Secret,
}

/// The body of `owner.finish_setup`: whether the set-up list comes back at the next start. Its
/// accepted answer is `Accepted`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct OwnerFinishSetup {
    pub show_again: bool,
}

/// The password asked again, in the body of a re-authenticated command (19 §1). It is checked
/// afresh, whatever the age of the session.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct Reauth {
    #[ts(type = "string")]
    pub password: Secret,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::{CommandEnvelope, typescript_config};
    use intellect_core::id::CommandId;
    use serde::de::DeserializeOwned;
    use serde_json::{json, to_string};

    const ID: &str = "019b76da-a87b-7f5a-875c-a9ea93f1edc5";
    const PASSWORD: &str = "correct horse battery";

    fn read<B: DeserializeOwned>(body: Value) -> Result<CommandEnvelope<B>, String> {
        let key = "0".repeat(64);
        let command = json!({"command_id": ID, "idempotency_key": key, "body": body});
        CommandEnvelope::read(command).map_err(|refusal| to_string(&refusal).unwrap())
    }

    #[test]
    fn the_bodies_are_read_as_19_writes_them() {
        let create = json!({"password": PASSWORD, "password_again": "other"});
        let create = read::<OwnerCreate>(create).unwrap().body;
        assert_eq!(create.password.text(), PASSWORD);
        assert_eq!(create.password_again.text(), "other");
        let login = read::<SessionLogin>(json!({"password": PASSWORD}));
        assert_eq!(login.unwrap().body.password.text(), PASSWORD);
        let confirm = read::<OwnerConfirmRecoveryCode>(json!({"recovery_code": "ABCD"}));
        assert_eq!(confirm.unwrap().body.recovery_code.text(), "ABCD");
        read::<SessionLogout>(json!({})).unwrap();
        let more = json!({"password": "", "password_again": "", "more": 1});
        for (refused, problem) in [
            (read::<OwnerCreate>(more).err(), "unknown field `more`"),
            (
                read::<SessionLogin>(json!({"password": "", "more": 1})).err(),
                "unknown field `more`",
            ),
            (
                read::<SessionLogout>(json!({"more": 1})).err(),
                "unknown field `more`",
            ),
            (
                read::<OwnerConfirmRecoveryCode>(json!({"recovery_code": "", "more": 1})).err(),
                "unknown field `more`",
            ),
            (
                read::<OwnerCreate>(json!({"password": ""})).err(),
                "missing field `password_again`",
            ),
            (
                read::<OwnerCreate>(json!({"password_again": ""})).err(),
                "missing field `password`",
            ),
            (
                read::<SessionLogin>(json!({})).err(),
                "missing field `password`",
            ),
            (
                read::<OwnerConfirmRecoveryCode>(json!({})).err(),
                "missing field `recovery_code`",
            ),
        ] {
            let refused = refused.unwrap();
            assert!(refused.contains(r#""field":"body""#), "{refused}");
            assert!(refused.contains(problem), "{refused}");
        }
    }

    #[test]
    fn no_refusal_and_no_debug_text_repeats_a_secret() {
        // As a number, in a list and in an object serde would name what it found.
        for value in [json!(8_675_309), json!(["8675309"]), json!({"8675309": 1})] {
            let refused = [
                read::<SessionLogin>(json!({"password": value})).err(),
                read::<OwnerCreate>(json!({"password": value, "password_again": ""})).err(),
                read::<OwnerCreate>(json!({"password": "", "password_again": value})).err(),
                read::<OwnerConfirmRecoveryCode>(json!({"recovery_code": value})).err(),
            ];
            for refused in refused {
                let refused = refused.unwrap();
                assert!(refused.contains(r#""problem":"not a text""#), "{refused}");
                assert!(!refused.contains("8675309"), "{refused}");
            }
        }
        let secret = || Secret::new(PASSWORD.to_owned());
        let create = OwnerCreate {
            password: secret(),
            password_again: secret(),
        };
        let login = SessionLogin { password: secret() };
        let confirm = OwnerConfirmRecoveryCode {
            recovery_code: secret(),
        };
        let texts = [
            format!("{:?}", secret()),
            format!("{create:?}"),
            format!("{login:?}"),
            format!("{confirm:?}"),
            format!("{:?}", signed_in(Some(PASSWORD))),
        ];
        for text in texts {
            assert!(text.contains("Secret"), "{text}");
            assert!(!text.contains("horse"), "{text}");
        }
    }

    fn signed_in(code: Option<&str>) -> SignedIn {
        let id = 0x019b_76da_a87b_7f5a_875c_a9ea_93f1_edc5_u128;
        SignedIn {
            accepted: Accepted {
                command_id: CommandId::from_bytes(id.to_be_bytes()).unwrap(),
            },
            recovery_code: code.map(|code| Secret::new(code.to_owned())),
        }
    }

    #[test]
    fn the_answer_has_the_code_only_when_there_is_one() {
        let with = format!(r#"{{"command_id":"{ID}","recovery_code":"ABCD"}}"#);
        assert_eq!(to_string(&signed_in(Some("ABCD"))).unwrap(), with);
        let without = format!(r#"{{"command_id":"{ID}"}}"#);
        assert_eq!(to_string(&signed_in(None)).unwrap(), without);
    }

    #[test]
    fn the_memory_of_a_secret_is_filled_with_zeros() {
        let text = PASSWORD.to_owned();
        let (at, length) = (text.as_ptr(), text.len());
        let bytes = wiped(text);
        assert_eq!(bytes.as_ptr(), at);
        assert_eq!(bytes, vec![0; length]);
        // Memory that was given back cannot be looked at, so this reads that each secret ends so.
        let end = "fn drop(&mut self) {\n        wiped(mem::take(&mut self.0));\n    }";
        assert!(include_str!("session.rs").contains(end));
    }

    #[test]
    fn the_typescript_types_are_what_the_page_sends_and_gets() {
        let cfg = &typescript_config();
        assert_eq!(
            OwnerCreate::decl(cfg),
            "type OwnerCreate = { password: string, password_again: string, };"
        );
        assert_eq!(
            SessionLogin::decl(cfg),
            "type SessionLogin = { password: string, };"
        );
        assert_eq!(
            SignedIn::decl(cfg),
            "type SignedIn = { recovery_code?: string, command_id: string, };"
        );
        assert_eq!(
            SessionLogout::decl(cfg),
            "type SessionLogout = Record<symbol, never>;"
        );
        assert_eq!(
            OwnerConfirmRecoveryCode::decl(cfg),
            "type OwnerConfirmRecoveryCode = { recovery_code: string, };"
        );
        assert_eq!(
            OwnerFinishSetup::decl(cfg),
            "type OwnerFinishSetup = { show_again: boolean, };"
        );
    }

    #[test]
    fn t_api_178_the_end_of_the_set_up_says_whether_the_list_comes_back() {
        for show_again in [true, false] {
            let finish = read::<OwnerFinishSetup>(json!({"show_again": show_again}));
            assert_eq!(finish.unwrap().body.show_again, show_again);
        }
        for body in [
            json!({}),
            json!({"show_again": null}),
            json!({"show_again": true, "more": 1}),
        ] {
            assert!(read::<OwnerFinishSetup>(body).is_err());
        }
    }

    #[test]
    fn a_password_asked_again_stands_alone_and_is_never_repeated() {
        let reauth = read::<Reauth>(json!({"password": PASSWORD})).unwrap().body;
        assert_eq!(reauth.password.text(), PASSWORD);
        assert_eq!(format!("{reauth:?}"), "Reauth { password: Secret }");
        for (body, problem) in [
            (
                json!({"password": "", "totp": "123456"}),
                "unknown field `totp`",
            ),
            (json!({}), "missing field `password`"),
            (json!({"password": 8_675_309}), "not a text"),
        ] {
            let refused = read::<Reauth>(body).unwrap_err();
            assert!(refused.contains(problem), "{refused}");
            assert!(!refused.contains("8675309"), "{refused}");
        }
        assert_eq!(
            Reauth::decl(&typescript_config()),
            "type Reauth = { password: string, };"
        );
    }
}
