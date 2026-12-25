//! The closed scope: venues, instruments, option classes and accounts (05 §1, §1b).

use crate::enums::Environment;
use crate::reason::ReasonCode;
use crate::stored::{native_id, stored_as_text};
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt;
use std::num::NonZeroU32;
use std::str::FromStr;

/// Why a name of this module was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScopeError {
    /// `value` is not in the closed set that the plain noun `kind` names: the evidence of
    /// `OUT_OF_SCOPE`.
    OutOfScope { kind: &'static str, value: String },
    /// The text is empty or has a character other than an upper-case letter or a digit. The error
    /// does not repeat it, because it may be a real account number.
    NotAnAccountNumber,
    /// The text is not `venue:environment:account_number`. It is not repeated either.
    NotAnAccount,
    /// The venue's execution id is empty, so it identifies nothing.
    EmptyExecutionId,
    /// The text is not the canonical form of an execution. It is not repeated, because it can hold
    /// an account number.
    NotAnExecution,
}

impl ScopeError {
    /// The registered code, for the refusal that has one of its own.
    pub fn reason(&self) -> Option<ReasonCode> {
        match self {
            Self::OutOfScope { .. } => Some(ReasonCode::OutOfScope),
            Self::NotAnAccountNumber
            | Self::NotAnAccount
            | Self::EmptyExecutionId
            | Self::NotAnExecution => None,
        }
    }
}

impl fmt::Display for ScopeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfScope { kind, value } => {
                let text = ReasonCode::OutOfScope.entry().text;
                f.write_str(&text.replace("{kind}", kind).replace("{value}", value))
            }
            Self::NotAnAccountNumber => {
                f.write_str("an account number is upper-case letters and digits")
            }
            Self::NotAnAccount => f.write_str("an account is venue:environment:account_number"),
            Self::EmptyExecutionId => f.write_str("the execution id is empty"),
            Self::NotAnExecution => f.write_str(
                "an execution is venue:environment:account_number:native_exec_id:correction_seq",
            ),
        }
    }
}

impl Error for ScopeError {}

/// The one definition of the closed sets, each with the plain noun for a refusal. Those of `enums`
/// refuse with another error. The journal stores the position of a value, so a new value goes at
/// the end of its set.
macro_rules! closed_sets {
    ($(
        $(#[$doc:meta])*
        $name:ident $noun:literal { $($variant:ident = $text:literal),+ $(,)? }
    )+) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $name {
            $(#[serde(rename = $text)] $variant),+
        }

        impl $name {
            #[cfg(test)]
            const ALL: &[Self] = &[$(Self::$variant),+];
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(match self {
                    $(Self::$variant => $text),+
                })
            }
        }

        impl FromStr for $name {
            type Err = ScopeError;

            fn from_str(text: &str) -> Result<Self, ScopeError> {
                match text {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(ScopeError::OutOfScope {
                        kind: $noun,
                        value: text.to_owned(),
                    }),
                }
            }
        }
    )+};
}

closed_sets! {
    /// A broker session or the built-in simulator (REQ-G-003).
    VenueId "broker" { Ibkr = "ibkr", Tastytrade = "tastytrade", Sim = "sim" }
    /// An instrument of the registry (REQ-G-004). The VIX is for analytics only.
    InstrumentId "instrument" { Spx = "SPX", Spy = "SPY", Qqq = "QQQ", Vix = "VIX" }
    /// The index or ETF under a contract. It has no value for the VIX, so no order can name it.
    UnderlyingId "underlying" { Spx = "SPX", Spy = "SPY", Qqq = "QQQ" }
}

impl TryFrom<InstrumentId> for UnderlyingId {
    type Error = ScopeError;

    fn try_from(instrument: InstrumentId) -> Result<Self, ScopeError> {
        match instrument {
            InstrumentId::Spx => Ok(Self::Spx),
            InstrumentId::Spy => Ok(Self::Spy),
            InstrumentId::Qqq => Ok(Self::Qqq),
            InstrumentId::Vix => Err(ScopeError::OutOfScope {
                kind: "underlying",
                value: instrument.to_string(),
            }),
        }
    }
}

impl From<UnderlyingId> for InstrumentId {
    fn from(underlying: UnderlyingId) -> Self {
        match underlying {
            UnderlyingId::Spx => Self::Spx,
            UnderlyingId::Spy => Self::Spy,
            UnderlyingId::Qqq => Self::Qqq,
        }
    }
}

/// A listed option class. Only the form is checked here: the set of classes is data, the
/// option-series registry.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OptionClass(String);

impl FromStr for OptionClass {
    type Err = ScopeError;

    fn from_str(text: &str) -> Result<Self, ScopeError> {
        if is_upper_case_or_digits(text) && text.len() <= 6 {
            Ok(Self(text.to_owned()))
        } else {
            Err(ScopeError::OutOfScope {
                kind: "option class",
                value: text.to_owned(),
            })
        }
    }
}

impl fmt::Display for OptionClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

stored_as_text!(OptionClass: ToString::to_string, AccountRef: AccountRef::full_text);

/// One or more ASCII upper-case letters or digits.
fn is_upper_case_or_digits(text: &str) -> bool {
    let allowed = |byte: u8| byte.is_ascii_uppercase() || byte.is_ascii_digit();
    !text.is_empty() && text.bytes().all(allowed)
}

/// A broker account. The environment is part of its identity: the same number in paper and in live
/// is two accounts.
///
/// `Display` and `Debug` mask the number, so that a log or a message cannot leak it by accident.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct AccountRef {
    venue: VenueId,
    environment: Environment,
    number: String,
}

impl AccountRef {
    pub fn new(venue: VenueId, environment: Environment, number: &str) -> Result<Self, ScopeError> {
        if !is_upper_case_or_digits(number) {
            return Err(ScopeError::NotAnAccountNumber);
        }
        Ok(Self {
            venue,
            environment,
            number: number.to_owned(),
        })
    }

    pub const fn venue(&self) -> VenueId {
        self.venue
    }

    pub const fn environment(&self) -> Environment {
        self.environment
    }

    /// The full number, not masked.
    pub fn number(&self) -> &str {
        &self.number
    }

    /// The canonical form `venue:environment:account_number`, not masked.
    pub fn full_text(&self) -> String {
        format!("{}:{}:{}", self.venue, self.environment, self.number)
    }
}

/// Reads the canonical form.
impl FromStr for AccountRef {
    type Err = ScopeError;

    fn from_str(text: &str) -> Result<Self, ScopeError> {
        let parts: Vec<_> = text.split(':').collect();
        let &[venue, environment, number] = parts.as_slice() else {
            return Err(ScopeError::NotAnAccount);
        };
        let venue = venue.parse().map_err(|_| ScopeError::NotAnAccount)?;
        let environment = environment.parse().map_err(|_| ScopeError::NotAnAccount)?;
        Self::new(venue, environment, number)
    }
}

/// The canonical form with only the last 4 characters of the number, and none of a number that has
/// no more than 4.
impl fmt::Display for AccountRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hidden = self.number.len().checked_sub(4).filter(|count| *count > 0);
        let shown = hidden.and_then(|count| self.number.get(count..));
        let shown = shown.unwrap_or_default();
        write!(f, "{}:{}:••••{shown}", self.venue, self.environment)
    }
}

impl fmt::Debug for AccountRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AccountRef({self})")
    }
}

/// The key that makes an execution count once (REQ-ACC-001). A venue's execution id is unique only
/// inside one account.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ExecKey {
    account: AccountRef,
    #[serde(deserialize_with = "native_id")]
    native_exec_id: String,
    correction_seq: NonZeroU32,
}

impl ExecKey {
    /// `correction_seq` is 1 for the first report of an execution and grows with each correction.
    pub fn new(
        account: AccountRef,
        native_exec_id: &str,
        correction_seq: NonZeroU32,
    ) -> Result<Self, ScopeError> {
        if native_exec_id.is_empty() {
            return Err(ScopeError::EmptyExecutionId);
        }
        Ok(Self {
            account,
            native_exec_id: native_exec_id.to_owned(),
            correction_seq,
        })
    }

    /// The venue, the environment and the account of the key.
    pub const fn account(&self) -> &AccountRef {
        &self.account
    }

    pub fn native_exec_id(&self) -> &str {
        &self.native_exec_id
    }

    pub const fn correction_seq(&self) -> NonZeroU32 {
        self.correction_seq
    }

    /// The canonical form `venue:environment:account_number:native_exec_id:correction_seq`, with
    /// the full number of the account. The id of the venue stands in it unchanged, so it can hold a
    /// colon.
    pub fn full_text(&self) -> String {
        let account = self.account.full_text();
        format!("{account}:{}:{}", self.native_exec_id, self.correction_seq)
    }
}

/// Reads the canonical form.
impl FromStr for ExecKey {
    type Err = ScopeError;

    fn from_str(text: &str) -> Result<Self, ScopeError> {
        // From both ends, because only the id between them can hold a colon.
        let key = || {
            let (rest, correction_seq) = text.rsplit_once(':')?;
            let (at, _) = rest.match_indices(':').nth(2)?;
            let (account, native_exec_id) = rest.split_at(at);
            let native_exec_id = native_exec_id.strip_prefix(':')?;
            let correction_seq = correction_seq.parse().ok()?;
            Self::new(account.parse().ok()?, native_exec_id, correction_seq).ok()
        };
        // A number has several texts, and only one of them is canonical.
        let key = key().filter(|key| key.full_text() == text);
        key.ok_or(ScopeError::NotAnExecution)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn out_of_scope(kind: &'static str, value: &str) -> ScopeError {
        ScopeError::OutOfScope {
            kind,
            value: value.to_owned(),
        }
    }

    fn account(venue: VenueId, environment: Environment, number: &str) -> AccountRef {
        AccountRef::new(venue, environment, number).unwrap()
    }

    #[test]
    fn t_g_010_any_other_venue_or_instrument_is_out_of_scope() {
        macro_rules! check {
            ($name:ident, $noun:literal, $inside:expr, $outside:expr) => {
                let texts: Vec<_> = $name::ALL.iter().map(ToString::to_string).collect();
                assert_eq!(texts, $inside);
                for (value, text) in $name::ALL.iter().zip(&texts) {
                    assert_eq!(text.parse(), Ok(*value));
                }
                for text in $outside {
                    let refused = Err(out_of_scope($noun, text));
                    assert_eq!(text.parse::<$name>(), refused);
                }
            };
        }
        check!(
            VenueId,
            "broker",
            ["ibkr", "tastytrade", "sim"],
            ["dxfeed", "schwab", "IBKR", " ibkr", "ibkr ", ""]
        );
        check!(
            InstrumentId,
            "instrument",
            ["SPX", "SPY", "QQQ", "VIX"],
            ["ES", "IWM", "SPXW", "spx", " SPX", "SPX ", ""]
        );
        check!(
            UnderlyingId,
            "underlying",
            ["SPX", "SPY", "QQQ"],
            ["VIX", "ES", "SPXW", "spx", " SPX", "SPX ", ""]
        );
    }

    #[test]
    fn t_g_010_the_vix_is_no_underlying_and_every_other_instrument_is_its_own() {
        for instrument in InstrumentId::ALL {
            let text = instrument.to_string();
            match UnderlyingId::try_from(*instrument) {
                Ok(underlying) => {
                    assert_eq!(underlying.to_string(), text);
                    assert_eq!(InstrumentId::from(underlying), *instrument);
                }
                Err(error) => {
                    assert_eq!(*instrument, InstrumentId::Vix);
                    assert_eq!(error, out_of_scope("underlying", "VIX"));
                }
            }
        }
        assert!(UnderlyingId::try_from(InstrumentId::Vix).is_err());
    }

    #[test]
    fn t_g_010_an_out_of_scope_error_fills_the_entry_of_its_code() {
        let error = "ES".parse::<InstrumentId>().unwrap_err();
        let entry = error.reason().unwrap().entry();
        assert_eq!(entry.code, "OUT_OF_SCOPE");
        let fields: Vec<_> = entry.evidence_schema.iter().map(|f| f.name).collect();
        assert_eq!(fields, ["kind", "value"]);
        assert_eq!(
            error.to_string(),
            "Intellect does not work with the instrument ES. The list is fixed on purpose. Choose \
             one from the list"
        );
        // A name that looks like a place in the text stays as it is.
        let strange = out_of_scope("broker", "{kind}{value}").to_string();
        assert!(strange.contains("the broker {kind}{value}. "), "{strange}");

        for other in [
            ScopeError::NotAnAccountNumber,
            ScopeError::NotAnAccount,
            ScopeError::EmptyExecutionId,
            ScopeError::NotAnExecution,
        ] {
            assert_eq!(other.reason(), None);
        }
    }

    #[test]
    fn an_option_class_is_1_to_6_upper_case_letters_or_digits() {
        for text in ["SPXW", "SPX", "SPY", "QQQ", "SPY1", "A", "Z", "0", "ABCDE9"] {
            assert_eq!(text.parse::<OptionClass>().unwrap().to_string(), text);
        }
        for text in ["", "ABCDEFG", "spxw", "SPXw", "SPX:", "SPX ", " SPX", "É"] {
            let refused = Err(out_of_scope("option class", text));
            assert_eq!(text.parse::<OptionClass>(), refused);
        }
    }

    #[test]
    fn t_g_010_an_account_is_its_venue_its_environment_and_its_number() {
        let paper = account(VenueId::Ibkr, Environment::Paper, "DU1234567");
        assert_eq!(paper.venue(), VenueId::Ibkr);
        assert_eq!(paper.environment(), Environment::Paper);
        assert_eq!(paper.number(), "DU1234567");
        assert_eq!(paper.full_text(), "ibkr:paper:DU1234567");

        // The same account text in live or at another venue is another account.
        let all = [
            paper.clone(),
            account(VenueId::Ibkr, Environment::Live, "DU1234567"),
            account(VenueId::Tastytrade, Environment::Paper, "DU1234567"),
            account(VenueId::Ibkr, Environment::Paper, "DU1234568"),
        ];
        assert_eq!(HashSet::from(all).len(), 4);
        assert_eq!(
            paper,
            account(VenueId::Ibkr, Environment::Paper, "DU1234567")
        );
    }

    #[test]
    fn an_account_is_read_from_its_canonical_form_only() {
        let live = account(VenueId::Tastytrade, Environment::Live, "5WT00001");
        assert_eq!(live.full_text().parse(), Ok(live));
        for text in [
            "",
            "5WT00001",
            "live:5WT00001",
            "tastytrade:live:5WT00001:",
            ":tastytrade:live:5WT00001",
            "dxfeed:live:5WT00001",
            "tastytrade:LIVE:5WT00001",
        ] {
            assert_eq!(text.parse::<AccountRef>(), Err(ScopeError::NotAnAccount));
        }
        // The masked form is for people and is not one of its texts.
        let masked = "ibkr:live:••••4567".parse::<AccountRef>();
        assert_eq!(masked, Err(ScopeError::NotAnAccountNumber));
    }

    #[test]
    fn an_account_number_is_upper_case_letters_and_digits() {
        for text in ["", "DU:1", "du1234567", "DU 1", "DU1\n", "DU-1", "DÜ1"] {
            let refused = AccountRef::new(VenueId::Ibkr, Environment::Live, text);
            assert_eq!(refused, Err(ScopeError::NotAnAccountNumber), "{text:?}");
        }
    }

    #[test]
    fn a_printed_account_shows_at_most_the_last_4_characters() {
        for (number, shown) in [
            ("DU1234567", "ibkr:live:••••4567"),
            ("12345", "ibkr:live:••••2345"),
            // The last 4 characters would be the whole number.
            ("1234", "ibkr:live:••••"),
            ("1", "ibkr:live:••••"),
        ] {
            let account = account(VenueId::Ibkr, Environment::Live, number);
            assert_eq!(account.to_string(), shown);
            assert_eq!(format!("{account:?}"), format!("AccountRef({shown})"));
            let key = ExecKey::new(account, "0000e0d5.01", NonZeroU32::MIN).unwrap();
            assert!(format!("{key:?}").contains(&format!("AccountRef({shown})")));
        }
    }

    #[test]
    fn an_execution_is_the_same_only_when_every_part_of_its_key_is() {
        const ID: &str = "0000e0d5.6730f1a2.01";
        let paper = account(VenueId::Ibkr, Environment::Paper, "DU1234567");
        let live = account(VenueId::Ibkr, Environment::Live, "DU1234567");
        let second = NonZeroU32::new(2).unwrap();
        let key = |account: &AccountRef, id, correction| {
            ExecKey::new(account.clone(), id, correction).unwrap()
        };

        let first = key(&paper, ID, NonZeroU32::MIN);
        assert_eq!(first.account(), &paper);
        assert_eq!(first.native_exec_id(), ID);
        assert_eq!(key(&paper, ID, second).correction_seq(), second);
        let all = [
            first.clone(),
            key(&live, ID, NonZeroU32::MIN),
            key(&paper, "0000e0d5.6730f1a2.02", NonZeroU32::MIN),
            key(&paper, ID, second),
        ];
        assert_eq!(HashSet::from(all).len(), 4);
        assert_eq!(first, key(&paper, ID, NonZeroU32::MIN));

        let empty = ExecKey::new(paper, "", NonZeroU32::MIN);
        assert_eq!(empty, Err(ScopeError::EmptyExecutionId));
    }

    #[test]
    fn an_execution_is_read_from_its_canonical_form_only() {
        let paper = account(VenueId::Ibkr, Environment::Paper, "DU1234567");
        for (native_id, correction, text) in [
            ("0000e0d5.01", 1, "ibkr:paper:DU1234567:0000e0d5.01:1"),
            ("a:b:", 12, "ibkr:paper:DU1234567:a:b::12"),
        ] {
            let correction = NonZeroU32::new(correction).unwrap();
            let key = ExecKey::new(paper.clone(), native_id, correction).unwrap();
            assert_eq!(key.full_text(), text);
            assert_eq!(text.parse(), Ok(key));
        }
        for text in [
            "",
            "DU1234567",
            "ibkr:paper:DU1234567:E1",
            "ibkr:paper:DU1234567::1",
            "ibkr:paper:DU1234567:E1:0",
            "ibkr:paper:DU1234567:E1:01",
            "ibkr:paper:DU1234567:E1:+1",
            "ibkr:other:DU1234567:E1:1",
            "ibkr:paper:••••4567:E1:1",
        ] {
            let refused = text.parse::<ExecKey>().unwrap_err();
            assert_eq!(refused, ScopeError::NotAnExecution, "{text}");
            let form = "venue:environment:account_number:native_exec_id:correction_seq";
            assert_eq!(refused.to_string(), format!("an execution is {form}"));
        }
    }
}
