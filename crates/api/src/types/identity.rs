//! The identities of `core` as a page gets them and sends them back (05 §1).

use crate::envelope::{canonical_text, read_id};
use intellect_core::id::{DecisionId, EventId, OrderId, ReceiptId, TradeId};
use intellect_core::scope::{AccountRef, ExecKey, ScopeError};
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use ts_rs::{Config, TS};

/// A value by its identity, the canonical text of 05 §1.
///
/// It is not a `Text`: `Display` prints a text for people, which masks an account and shortens the
/// id of a trade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Id<T>(pub T);

/// An account with its whole number, only for a page that has to send it back. What shows an account
/// has it `Masked`.
pub type Account = Id<AccountRef>;

trait Identity: Sized {
    fn text(&self) -> String;

    /// Reads only what `text` writes. A refusal does not repeat it, because it can hold the number
    /// of an account.
    fn read(text: &str) -> Result<Self, String>;
}

impl<T: Identity> Serialize for Id<T> {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&self.0.text())
    }
}

impl<'de, T: Identity> Deserialize<'de> for Id<T> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        T::read(&text).map(Self).map_err(D::Error::custom)
    }
}

impl<T> TS for Id<T> {
    type WithoutGenerics = Self;
    type OptionInnerType = Self;

    fn name(cfg: &Config) -> String {
        String::name(cfg)
    }

    fn inline(cfg: &Config) -> String {
        Self::name(cfg)
    }
}

macro_rules! uuids {
    ($($name:ident),+) => {$(
        impl Identity for $name {
            fn text(&self) -> String {
                canonical_text(self.as_bytes())
            }

            fn read(text: &str) -> Result<Self, String> {
                read_id(text, Self::from_bytes)
            }
        }
    )+};
}

uuids!(DecisionId, EventId, OrderId, ReceiptId, TradeId);

impl Identity for AccountRef {
    fn text(&self) -> String {
        self.full_text()
    }

    fn read(text: &str) -> Result<Self, String> {
        text.parse().map_err(|error: ScopeError| error.to_string())
    }
}

/// `venue:environment:account_number:native_exec_id:correction_seq`. The id of the venue can hold a
/// colon.
impl Identity for ExecKey {
    fn text(&self) -> String {
        let account = self.account().full_text();
        let (native_id, correction) = (self.native_exec_id(), self.correction_seq());
        format!("{account}:{native_id}:{correction}")
    }

    fn read(text: &str) -> Result<Self, String> {
        let key = || {
            let (rest, correction) = text.rsplit_once(':')?;
            let (at, _) = rest.match_indices(':').nth(2)?;
            let (account, native_id) = rest.split_at(at);
            let native_id = native_id.strip_prefix(':')?;
            Self::new(account.parse().ok()?, native_id, correction.parse().ok()?).ok()
        };
        let key = key().filter(|key| key.text() == text);
        key.ok_or_else(|| "not the key of an execution".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::typescript_config;
    use serde_json::{Value, from_value, json, to_value};
    use std::num::NonZeroU32;

    const UUID: &str = "019b76da-a87b-7f5a-875c-a9ea93f1edc5";
    const UUID_BYTES: [u8; 16] = 0x019b_76da_a87b_7f5a_875c_a9ea_93f1_edc5_u128.to_be_bytes();

    fn problem<T: Identity + std::fmt::Debug>(value: Value) -> String {
        from_value::<Id<T>>(value).unwrap_err().to_string()
    }

    #[test]
    fn every_id_is_the_canonical_text_of_its_uuid_in_both_directions() {
        macro_rules! check {
            ($($name:ident),+) => {$(
                let id = Id($name::from_bytes(UUID_BYTES).unwrap());
                assert_eq!(to_value(id).unwrap(), UUID);
                assert_eq!(from_value::<Id<$name>>(json!(UUID)).unwrap(), id);
            )+};
        }
        check!(DecisionId, EventId, OrderId, ReceiptId, TradeId);

        let shown = TradeId::from_bytes(UUID_BYTES).unwrap().to_string();
        let version_4 = UUID.replace("-7f5a-", "-4f5a-");
        for text in [&shown, &version_4, &UUID.to_uppercase(), ""] {
            let refused = problem::<TradeId>(json!(text));
            assert_eq!(refused, "not the lower-case text of a version-7 UUID");
        }
        let number = problem::<TradeId>(json!(7));
        assert!(number.starts_with("invalid type: integer `7`"), "{number}");
    }

    #[test]
    fn t_a_029_an_account_goes_out_whole_and_comes_back_and_no_message_has_its_number() {
        let text = "ibkr:paper:DU1234567";
        let account: Account = from_value(json!(text)).unwrap();
        assert_eq!(account.0.number(), "DU1234567");
        assert_eq!(to_value(&account).unwrap(), text);
        let shown = format!("{account:?}");
        assert_eq!(shown, "Id(AccountRef(ibkr:paper:••••4567))");
        for text in ["ibkr:paper:du1234567", "ibkr:1234567", "DU1234567", ""] {
            let refused = problem::<AccountRef>(json!(text));
            assert!(refused.starts_with("an account "), "{refused}");
            assert!(!refused.contains("1234567"), "{refused}");
        }
    }

    #[test]
    fn t_acc_001_an_execution_is_named_by_all_its_five_parts() {
        let account: AccountRef = "ibkr:paper:DU1234567".parse().unwrap();
        for (native_id, correction, text) in [
            ("0000e0d5.01", 1, "ibkr:paper:DU1234567:0000e0d5.01:1"),
            ("a:b:", 12, "ibkr:paper:DU1234567:a:b::12"),
        ] {
            let correction = NonZeroU32::new(correction).unwrap();
            let key = Id(ExecKey::new(account.clone(), native_id, correction).unwrap());
            assert_eq!(to_value(&key).unwrap(), text);
            assert_eq!(from_value::<Id<ExecKey>>(json!(text)).unwrap(), key);
        }
        for text in [
            "ibkr:paper:DU1234567:E1",
            "ibkr:paper:DU1234567::1",
            "ibkr:paper:DU1234567:E1:0",
            "ibkr:paper:DU1234567:E1:01",
            "ibkr:paper:DU1234567:E1:+1",
            "ibkr:other:DU1234567:E1:1",
            "DU1234567",
            "",
        ] {
            let refused = problem::<ExecKey>(json!(text));
            assert_eq!(refused, "not the key of an execution", "{text}");
        }
    }

    #[test]
    fn in_typescript_an_identity_is_a_text() {
        let cfg = &typescript_config();
        assert_eq!(Id::<TradeId>::name(cfg), "string");
        assert_eq!(Option::<Account>::name(cfg), "string | null");
        assert_eq!(Vec::<Id<ExecKey>>::name(cfg), "Array<string>");
    }
}
