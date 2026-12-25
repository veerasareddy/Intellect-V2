//! How a value of `core` stands on the wire (19 §1). Its serde form in `core` is that of the
//! journal, where a price is an integer in units that no page knows.

use intellect_core::contract::Right;
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt::Display;
use std::str::FromStr;
use ts_rs::{Config, TS};

/// A value as the text that it prints and parses: a price, a quantity, a reading, a share, a code.
///
/// It is written only when `core` can also read it, because some values print a text for people
/// that a command could not send back. `Masked` and the types of `identity` are for those.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Text<T>(pub T);

impl<T: Display + FromStr> Serialize for Text<T> {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.collect_str(&self.0)
    }
}

impl<'de, T: FromStr<Err: Display>> Deserialize<'de> for Text<T> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        text.parse().map(Self).map_err(D::Error::custom)
    }
}

/// An account, or what one holds, as a page shows it: with the last characters of its number only.
/// No command can send it back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Masked<T>(pub T);

impl<T: Display> Serialize for Masked<T> {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.collect_str(&self.0)
    }
}

macro_rules! text_in_typescript {
    ($($name:ident),+) => {$(
        impl<T> TS for $name<T> {
            type WithoutGenerics = Self;
            type OptionInnerType = Self;

            fn name(cfg: &Config) -> String {
                String::name(cfg)
            }

            fn inline(cfg: &Config) -> String {
                Self::name(cfg)
            }
        }
    )+};
}

text_in_typescript!(Text, Masked);

/// A value of a closed list of `core`. The page gets the whole list as a union, once `words!` names
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Word<T>(pub T);

/// Names the closed lists of `core` that the topics of a file use. The `match` lets none be written
/// with a value missing, and the texts are the ones that serde writes.
macro_rules! words {
    ($($name:ident { $($variant:ident),+ $(,)? })+) => {$(
        const _: fn($name) = |value| match value {
            $($name::$variant)|+ => {}
        };

        impl ts_rs::TS for $crate::types::text::Word<$name> {
            type WithoutGenerics = Self;
            type OptionInnerType = Self;

            fn name(_: &ts_rs::Config) -> String {
                let values = [$($name::$variant),+];
                values.map(|value| serde_json::json!(value).to_string()).join(" | ")
            }

            fn inline(cfg: &ts_rs::Config) -> String {
                Self::name(cfg)
            }
        }
    )+};
}
pub(crate) use words;

/// The right of an option in the words of the pages. A contract id and the journal have `C` and `P`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum OptionSide {
    Call,
    Put,
}

impl From<Right> for OptionSide {
    fn from(right: Right) -> Self {
        match right {
            Right::Call => Self::Call,
            Right::Put => Self::Put,
        }
    }
}

/// The request of a query that names nothing, and the body of a command that says all by its name.
#[derive(Debug, PartialEq, Eq, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct NoFields {}

pub(crate) fn declarations(cfg: &Config) -> Vec<String> {
    vec![OptionSide::decl(cfg), NoFields::decl(cfg)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::typescript_config;
    use intellect_core::contract::{AllocationId, ExposureKey};
    use intellect_core::id::TradeId;
    use intellect_core::num::{NumError, Pct, Px, Qty, Reading};
    use intellect_core::scope::AccountRef;
    use serde_json::{Value, from_value, json, to_value};
    use std::marker::PhantomData;

    /// A closed list of this test, so that no other file names it too.
    #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
    enum Lamp {
        #[serde(rename = "ON")]
        Lit,
        #[serde(rename = "not lit")]
        Dark,
    }

    words! { Lamp { Lit, Dark } }

    #[test]
    fn t_a_016_a_number_is_the_decimal_text_that_it_prints() {
        assert_eq!(to_value(Text(Px::from_micros(4_250_000))).unwrap(), "4.25");
        assert_eq!(to_value(Text(Qty::new(-3))).unwrap(), "-3");
        assert_eq!(
            to_value(Text(Reading::from_millionths(-1))).unwrap(),
            "-0.000001"
        );
        assert_eq!(to_value(None::<Text<Px>>).unwrap(), json!(null));

        let read = |value: Value| from_value::<Text<Pct>>(value).map_err(|error| error.to_string());
        assert_eq!(read(json!("0.3")), Ok(Text(Pct::from_micros(300_000))));
        for (value, problem) in [
            (json!("0.3000000"), NumError::TooManyDecimals.to_string()),
            (json!(0.3), "invalid type: floating point".to_owned()),
            (json!(null), "invalid type: null".to_owned()),
        ] {
            let refused = read(value).unwrap_err();
            assert!(refused.starts_with(&problem), "{refused}");
        }
    }

    #[test]
    fn a_value_that_prints_a_text_for_people_is_no_text_of_the_wire() {
        /// The method of the type goes before the one of the trait, and is there only for a type
        /// that can be written.
        struct Asked<T>(PhantomData<T>);
        impl<T: Serialize> Asked<T> {
            fn is_written(&self) -> bool {
                true
            }
        }
        trait Otherwise {
            fn is_written(&self) -> bool {
                false
            }
        }
        impl<T> Otherwise for Asked<T> {}

        assert!(Asked::<Text<Px>>(PhantomData).is_written());
        assert!(!Asked::<Text<TradeId>>(PhantomData).is_written());
        assert!(!Asked::<Text<ExposureKey>>(PhantomData).is_written());
        assert!(!Asked::<Text<AllocationId>>(PhantomData).is_written());

        let account: AccountRef = "ibkr:paper:DU1234567".parse().unwrap();
        assert_eq!(to_value(Masked(account)).unwrap(), "ibkr:paper:••••4567");
    }

    #[test]
    fn a_word_is_the_text_that_serde_writes_and_the_page_gets_the_whole_list() {
        for (lamp, text) in [(Lamp::Lit, "ON"), (Lamp::Dark, "not lit")] {
            assert_eq!(to_value(Word(lamp)).unwrap(), text);
            assert_eq!(from_value::<Word<Lamp>>(json!(text)).unwrap(), Word(lamp));
        }
        assert!(from_value::<Word<Lamp>>(json!("Lit")).is_err());
        let list = Word::<Lamp>::name(&typescript_config());
        assert_eq!(list, r#""ON" | "not lit""#);
    }

    #[test]
    fn a_side_is_call_or_put_and_not_the_letter_of_the_contract() {
        for (right, word) in [(Right::Call, "CALL"), (Right::Put, "PUT")] {
            assert_eq!(to_value(OptionSide::from(right)).unwrap(), word);
            assert_eq!(from_value::<OptionSide>(json!(word)).unwrap(), right.into());
            assert!(from_value::<OptionSide>(json!(right)).is_err());
        }
    }

    #[test]
    fn a_request_without_fields_is_an_empty_object() {
        assert_eq!(from_value::<NoFields>(json!({})).unwrap(), NoFields {});
        let refused = from_value::<NoFields>(json!({"symbol": "SPX"})).unwrap_err();
        assert!(refused.to_string().starts_with("unknown field `symbol`"));
    }

    #[test]
    fn in_typescript_a_value_is_a_text_a_union_or_null() {
        let cfg = &typescript_config();
        assert_eq!(Text::<Px>::name(cfg), "string");
        assert_eq!(Masked::<AccountRef>::name(cfg), "string");
        assert_eq!(Option::<Text<Px>>::name(cfg), "string | null");
        assert_eq!(Vec::<Option<Text<Px>>>::name(cfg), "Array<string | null>");
        let list = Vec::<Option<Word<Lamp>>>::name(cfg);
        assert_eq!(list, r#"Array<"ON" | "not lit" | null>"#);
        assert_eq!(
            declarations(cfg),
            [
                r#"type OptionSide = "CALL" | "PUT";"#,
                "type NoFields = Record<symbol, never>;",
            ]
        );
    }
}
