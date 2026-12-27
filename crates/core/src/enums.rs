//! The closed enums (05 §4). Each prints and parses exactly the text of the table there.
//!
//! The journal stores the position of a value, so a new value goes at the end of its enum.

use std::error::Error;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnumError {
    /// The text is not a value of the enum `kind`.
    UnknownValue { kind: &'static str },
}

impl fmt::Display for EnumError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownValue { kind } => write!(f, "the text is not a value of {kind}"),
        }
    }
}

impl Error for EnumError {}

/// The one definition of a closed enum. One outside the table of 05 §4 stands in the module that
/// needs it, and here when several do.
macro_rules! closed_enum {
    ($(#[$doc:meta])* $name:ident {
        $($(#[$note:meta])* $variant:ident = $text:literal),+ $(,)?
    }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
        pub enum $name {
            $($(#[$note])* #[serde(rename = $text)] $variant),+
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(match self {
                    $(Self::$variant => $text),+
                })
            }
        }

        impl std::str::FromStr for $name {
            type Err = $crate::enums::EnumError;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                match text {
                    $($text => Ok(Self::$variant),)+
                    _ => Err($crate::enums::EnumError::UnknownValue { kind: stringify!($name) }),
                }
            }
        }
    };
}
pub(crate) use closed_enum;

macro_rules! closed_enums {
    ($($name:ident { $($variant:ident = $text:literal),+ $(,)? })+) => {
        $(closed_enum! { $name { $($variant = $text),+ } })+

        /// Every enum of this module, so that the test cannot miss one.
        #[cfg(test)]
        fn all_enums() -> Vec<tests::EnumInCode> {
            vec![$(tests::EnumInCode {
                name: stringify!($name),
                values: vec![$((
                    format!("{:?}", $name::$variant),
                    $name::$variant.to_string(),
                )),+],
                parse: |text| text.parse::<$name>().map(|value| format!("{value:?}")),
            }),+]
        }
    };
}

closed_enums! {
    TradeOrigin { Strategy = "STRATEGY", Manual = "MANUAL", External = "EXTERNAL" }
    ManagementPolicy {
        SystemManaged = "SYSTEM_MANAGED",
        UserManaged = "USER_MANAGED",
        ProtectionOnly = "PROTECTION_ONLY",
        Unresolved = "UNRESOLVED",
    }
    Book { Live = "LIVE", Paper = "PAPER", Dry = "DRY" }
    Environment { Paper = "paper", Live = "live" }
    Shield { Rapid = "RAPID", Day = "DAY" }
    Side { Buy = "BUY", Sell = "SELL" }
    OrderType { Lmt = "LMT", Mkt = "MKT" }
    OrderRole {
        Entry = "ENTRY",
        Protect = "PROTECT",
        Exit = "EXIT",
        Leg = "LEG",
        Unknown = "UNKNOWN",
    }
    Structure {
        Single = "SINGLE",
        CreditSpread = "CREDIT_SPREAD",
        DebitSpread = "DEBIT_SPREAD",
        IronCondor = "IRON_CONDOR",
        Straddle = "STRADDLE",
        Strangle = "STRANGLE",
    }
    FeedQuality {
        Warming = "WARMING",
        Live = "LIVE",
        Stale = "STALE",
        Down = "DOWN",
        Recovering = "RECOVERING",
    }
    BarOrigin { Live = "live", VendorHist = "vendor_hist", Snapshot = "snapshot" }
    VogOutcome {
        Go = "GO",
        NoGo = "NO_GO",
        InsufficientData = "INSUFFICIENT_DATA",
        Bypassed = "BYPASSED",
    }
    InvariantTier { Halt = "HALT", Scope = "SCOPE", Report = "REPORT", Heal = "HEAL" }
    SafetyState { Normal = "NORMAL", Degraded = "DEGRADED", Halted = "HALTED" }
    DefinitionState {
        Draft = "DRAFT",
        Active = "ACTIVE",
        Paused = "PAUSED",
        Archived = "ARCHIVED",
    }
}

closed_enum! {
    /// The wealth plan that a trade counts toward (15 §1). It is chosen at the entry and stays.
    WealthPlan {
        Wm231k = "WM231K",
        Wm232k = "WM232K",
        Wm235k = "WM235K",
        Wm2310k = "WM2310K",
        Wm2320k = "WM2320K",
    }
}

impl BarOrigin {
    /// Within one series, the bar of the higher rank wins (11 §4).
    pub fn rank(self) -> u8 {
        match self {
            Self::Live => 3,
            Self::VendorHist => 2,
            Self::Snapshot => 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: &str = include_str!("../../../docs/spec/architecture/05-identities.md");

    pub(super) struct EnumInCode {
        pub name: &'static str,
        /// The variant's name and its printed text.
        pub values: Vec<(String, String)>,
        /// Gives the variant's name.
        pub parse: fn(&str) -> Result<String, EnumError>,
    }

    /// The rows of the table: the first cell, then each value with the note behind it.
    fn table() -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
        SPEC.lines()
            .skip_while(|line| *line != "## 4. Closed enums")
            .skip(1)
            .take_while(|line| !line.starts_with("## "))
            .filter(|line| line.starts_with('|'))
            .skip(2)
            .map(|row| {
                let cells: Vec<_> = row.trim_matches('|').split('|').map(str::trim).collect();
                let [name, values] = cells[..] else {
                    panic!("not two cells: {row}");
                };
                let value = |item: &'static str| {
                    let quoted = item.strip_prefix('`').and_then(|item| item.split_once('`'));
                    quoted.unwrap_or_else(|| panic!("not a value: {item}"))
                };
                (name, values.split(" · ").map(value).collect())
            })
            .collect()
    }

    #[test]
    fn the_enums_are_exactly_the_table_of_05() {
        let (table, code) = (table(), all_enums());
        let names: Vec<_> = table
            .iter()
            .map(|(name, _)| name.trim_end_matches(" (rank)"))
            .collect();
        assert_eq!(code.iter().map(|row| row.name).collect::<Vec<_>>(), names);
        for ((name, values), row) in table.iter().zip(&code) {
            let in_table: Vec<_> = values.iter().map(|(text, _)| *text).collect();
            let printed: Vec<_> = row.values.iter().map(|(_, text)| text.as_str()).collect();
            assert_eq!(printed, in_table, "{name}");
            for (variant, text) in &row.values {
                assert!(variant.eq_ignore_ascii_case(&text.replace('_', "")));
                assert_eq!((row.parse)(text).as_ref(), Ok(variant));
            }
        }
    }

    #[test]
    fn any_other_text_is_refused() {
        for row in all_enums() {
            let refused = Err(EnumError::UnknownValue { kind: row.name });
            for (_, text) in &row.values {
                let mut other_case = text.to_ascii_lowercase();
                if other_case == *text {
                    other_case = text.to_ascii_uppercase();
                }
                for other in [other_case, format!(" {text}"), format!("{text} ")] {
                    assert_eq!((row.parse)(&other), refused, "{other:?}");
                }
            }
            assert_eq!((row.parse)(""), refused);
        }
    }

    #[test]
    fn every_wealth_plan_is_a_row_of_15() {
        let spec = include_str!("../../../docs/spec/money/15-wealth.md");
        let rows = spec.lines().filter(|line| line.starts_with("| WM"));
        let plans = rows.filter_map(|line| line.split(' ').nth(1));
        let plans: Vec<_> = plans.map(|plan| plan.parse::<WealthPlan>()).collect();
        let all = [
            WealthPlan::Wm231k,
            WealthPlan::Wm232k,
            WealthPlan::Wm235k,
            WealthPlan::Wm2310k,
            WealthPlan::Wm2320k,
        ];
        assert_eq!(plans, all.map(Ok));
    }

    #[test]
    fn a_bar_origin_has_the_rank_of_the_table() {
        let table = table();
        let (_, values) = table
            .iter()
            .find(|row| row.0 == "BarOrigin (rank)")
            .unwrap();
        for (text, note) in values {
            let origin: BarOrigin = text.parse().unwrap();
            assert_eq!(format!(" ({})", origin.rank()), *note, "{text}");
        }
    }
}
