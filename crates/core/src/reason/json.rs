//! The form of the evidence in JSON: each value as itself, and an amount as its two texts (05 §2).
//! The journal keeps the position of the kind instead.
use super::EvidenceValue;
use crate::num::CurrencyCode;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
impl Serialize for EvidenceValue {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        /// The two texts of an amount (05 §2).
        #[derive(Serialize)]
        struct Amount {
            amount: String,
            currency: CurrencyCode,
        }

        if !to.is_human_readable() {
            return Self::serialize(self, to);
        }
        match self {
            Self::Text(text) => to.serialize_str(text),
            Self::Integer(number) => to.serialize_i64(*number),
            Self::Money(money) => Amount {
                amount: money.amount_text(),
                currency: money.currency(),
            }
            .serialize(to),
            Self::Price(price) => to.collect_str(price),
            Self::Percent(percent) => to.collect_str(percent),
            Self::Reading(reading) => to.collect_str(reading),
            Self::At(time) => time.serialize(to),
            Self::Flag(flag) => to.serialize_bool(*flag),
            Self::Absent => to.serialize_none(),
            Self::Texts(texts) => texts.serialize(to),
            Self::Items(items) => items.serialize(to),
        }
    }
}

impl<'de> Deserialize<'de> for EvidenceValue {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        if from.is_human_readable() {
            // The text "4.25" can be a price or a word.
            return Err(D::Error::custom("evidence in JSON does not say its kinds"));
        }
        Self::deserialize(from)
    }
}
