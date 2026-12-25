//! The identity and the version of a scanner or a strategy (05 §1, 12 §9.1).

use crate::stored::stored_as_text;
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt;
use std::num::NonZeroU32;
use std::str::FromStr;

/// Why an id or a version was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefinitionError {
    /// The text does not have the format of an id.
    NotAnId,
    /// The first version is 1.
    VersionZero,
}

impl fmt::Display for DefinitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotAnId => {
                "the id is not 3 to 40 characters of a-z, 0-9 and _ that start with a letter"
            }
            Self::VersionZero => "a definition version starts at 1",
        })
    }
}

impl Error for DefinitionError {}

/// The format of 05 §1: `[a-z][a-z0-9_]{2,39}`.
fn has_id_format(text: &str) -> bool {
    let [b'a'..=b'z', rest @ ..] = text.as_bytes() else {
        return false;
    };
    let allowed = |symbol: &u8| matches!(symbol, b'a'..=b'z' | b'0'..=b'9' | b'_');
    (2..=39).contains(&rest.len()) && rest.iter().all(allowed)
}

/// The one definition of the id types.
macro_rules! definition_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        ///
        /// It never changes and is not the display name. Parsing checks the format only.
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        pub struct $name(String);

        impl FromStr for $name {
            type Err = DefinitionError;

            fn from_str(text: &str) -> Result<Self, DefinitionError> {
                if has_id_format(text) {
                    Ok(Self(text.to_owned()))
                } else {
                    Err(DefinitionError::NotAnId)
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        stored_as_text!($name: ToString::to_string);
    };
}

definition_id!(
    /// The identity of a scanner.
    ScannerId
);
definition_id!(
    /// The identity of a strategy. The specification also calls it `LaneId`.
    StrategyId
);

/// The version of one scanner or one strategy, counted from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DefinitionVersion(NonZeroU32);

impl DefinitionVersion {
    pub const FIRST: Self = Self(NonZeroU32::MIN);

    /// Reads a number that was stored or received.
    pub fn new(number: u32) -> Result<Self, DefinitionError> {
        let number = NonZeroU32::new(number);
        number.map(Self).ok_or(DefinitionError::VersionZero)
    }

    pub const fn get(self) -> u32 {
        self.0.get()
    }
}

impl fmt::Display for DefinitionVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "v{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::any::TypeId;

    /// Checks both id types.
    fn check(text: &str, valid: bool) {
        macro_rules! check {
            ($($id:ident),+) => {$(
                let shown = text.parse().map(|id: $id| id.to_string());
                let expected = valid.then(|| text.to_owned());
                assert_eq!(shown, expected.ok_or(DefinitionError::NotAnId), "{text:?}");
            )+};
        }
        check!(ScannerId, StrategyId);
    }

    #[test]
    fn a_valid_id_gives_its_text_back() {
        // The examples of 05 §1.
        let examples = "sc_7f3k2q4m spx_oss_call_2m st_m2x9d1ab spx_oss_2m";
        for text in examples.split(' ') {
            check(text, true);
        }
        // The shortest and the longest, and the ends of every accepted range.
        for text in ["abc", &"a".repeat(40), "a09", "zaz", "a__"] {
            check(text, true);
        }
    }

    #[test]
    fn a_text_outside_the_format_is_not_an_id() {
        for text in ["", "a", "ab", &"a".repeat(41)] {
            check(text, false);
        }
        // The first character is a letter: a digit, `_`, and the neighbours of the range.
        for first in ["0", "9", "_", "`", "{", "A", " ", "é"] {
            check(&format!("{first}bc"), false);
        }
        // The neighbours of the accepted ranges, a capital, spaces and a two-byte character.
        for symbol in ["/", ":", "^", "`", "{", "A", "Z", "-", " ", "\n", "é"] {
            check(&format!("ab{symbol}c"), false);
            check(&format!("abc{symbol}"), false);
        }
    }

    #[test]
    fn a_scanner_id_is_not_a_strategy_id() {
        assert_ne!(TypeId::of::<ScannerId>(), TypeId::of::<StrategyId>());
    }

    #[test]
    fn a_version_starts_at_1() {
        assert_eq!(DefinitionVersion::FIRST.get(), 1);
        assert_eq!(DefinitionVersion::new(1), Ok(DefinitionVersion::FIRST));
        let zero = DefinitionVersion::new(0);
        assert_eq!(zero, Err(DefinitionError::VersionZero));
    }

    #[test]
    fn a_version_keeps_its_number_and_displays_it_after_a_v() {
        for (number, shown) in [(3, "v3"), (u32::MAX, "v4294967295")] {
            let version = DefinitionVersion::new(number).unwrap();
            assert_eq!((version.get(), &*version.to_string()), (number, shown));
        }
    }
}
