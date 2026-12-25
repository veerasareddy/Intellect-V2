//! The reason registry (05 §5): every reason code a refusal may carry (REQ-A-018).

use crate::num::{CurrencyCode, Money, Pct, Px, Reading};
use crate::stored::stored_as_text;
use crate::time::TsNs;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

/// The registry's entry of one code.
#[derive(Debug)]
pub struct Entry {
    pub code: &'static str,
    pub category: Category,
    /// A template: `{name}` stands for a value of the refusal.
    pub text: &'static str,
    pub evidence_schema: &'static [Field],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Signal,
    Risk,
    Protection,
    Venue,
    Config,
    Mode,
    Accounting,
    System,
}

/// One field of an evidence schema.
#[derive(Debug)]
pub struct Field {
    pub name: &'static str,
    pub kind: Kind,
    /// The field is always there, but it can say that there is no value.
    pub may_be_absent: bool,
}

/// What a field of an evidence schema holds: the kinds of `EvidenceValue` but `Absent`.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    /// What the text is, in the words of 05 §5: `text`, or the date or the identity it writes.
    Text(&'static str),
    Integer,
    Money,
    Price,
    Percent,
    Reading,
    At,
    Flag,
    /// A list of texts, each of them as in `Text`.
    Texts(&'static str),
    /// A list whose every item has these fields.
    Items(&'static [Field]),
}

const fn field(name: &'static str, kind: Kind) -> Field {
    Field {
        name,
        kind,
        may_be_absent: false,
    }
}

const fn text(name: &'static str) -> Field {
    field(name, Kind::Text("text"))
}

/// Why something was refused or did not happen: a registered code, and the evidence from which its
/// text is built.
///
/// Nothing refuses a reason whose evidence does not fit, because the refusal itself would be lost.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reason {
    pub code: ReasonCode,
    pub evidence: Evidence,
}

/// The values by the names of their fields, so that a record can still be read when the schema of
/// its code has got another field.
pub type Evidence = BTreeMap<String, EvidenceValue>;

/// A value of the evidence. The journal stores the position in this list, so a new kind goes at
/// its end. In JSON it is the value itself, which only the schema can read back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub enum EvidenceValue {
    /// An account stands here in its masked form only.
    Text(String),
    /// A count, or a duration whose unit is in the name of the field.
    Integer(i64),
    Money(Money),
    Price(Px),
    /// 0.03 is 3 %.
    Percent(Pct),
    Reading(Reading),
    At(TsNs),
    Flag(bool),
    /// There is no value. It is said and never left out, and it is not zero.
    Absent,
    Texts(Vec<String>),
    Items(Vec<Evidence>),
}

impl Reason {
    pub fn new<const N: usize>(code: ReasonCode, evidence: [(&str, EvidenceValue); N]) -> Self {
        let evidence = evidence.map(|(name, value)| (name.to_owned(), value));
        Self {
            code,
            evidence: evidence.into(),
        }
    }

    /// Whether the evidence has exactly the fields of the code's schema, each of its kind. The test
    /// of every refusal path asks this (T-A-018).
    pub fn fits_schema(&self) -> bool {
        fits(self.code.entry().evidence_schema, &self.evidence)
    }
}

fn fits(schema: &[Field], evidence: &Evidence) -> bool {
    let value_fits = |field: &Field| {
        let Some(value) = evidence.get(field.name) else {
            return false;
        };
        if *value == EvidenceValue::Absent {
            return field.may_be_absent;
        }
        match field.kind {
            Kind::Text(_) => matches!(value, EvidenceValue::Text(_)),
            Kind::Integer => matches!(value, EvidenceValue::Integer(_)),
            Kind::Money => matches!(value, EvidenceValue::Money(_)),
            Kind::Price => matches!(value, EvidenceValue::Price(_)),
            Kind::Percent => matches!(value, EvidenceValue::Percent(_)),
            Kind::Reading => matches!(value, EvidenceValue::Reading(_)),
            Kind::At => matches!(value, EvidenceValue::At(_)),
            Kind::Flag => matches!(value, EvidenceValue::Flag(_)),
            Kind::Texts(_) => matches!(value, EvidenceValue::Texts(_)),
            Kind::Items(schema) => {
                matches!(value, EvidenceValue::Items(items)
                    if items.iter().all(|item| fits(schema, item)))
            }
        }
    };
    evidence.len() == schema.len() && schema.iter().all(value_fits)
}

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

/// Makes the codes and their entries from one list, so that no code can lack its entry.
macro_rules! registry {
    ($($variant:ident: $code:literal, $category:ident, $text:literal, $schema:expr;)+) => {
        /// A registered reason code. It prints and parses as the text of 05 §5.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum ReasonCode {
            $($variant,)+
        }

        impl ReasonCode {
            const ALL: &[Self] = &[$(Self::$variant,)+];

            pub fn entry(self) -> &'static Entry {
                match self {
                    $(Self::$variant => {
                        const ENTRY: &Entry = &Entry {
                            code: $code,
                            category: Category::$category,
                            text: $text,
                            evidence_schema: $schema,
                        };
                        ENTRY
                    })+
                }
            }
        }
    };
}

// A code is added here only after its full entry is written in 05 §5.
registry! {
    InvalidShape: "INVALID_SHAPE", System,
        "The request does not match the contract: {field}",
        &[text("field"), text("problem")];
    UnknownId: "UNKNOWN_ID", System,
        "No {kind} with id {id}",
        &[text("kind"), text("id")];
    OutOfScope: "OUT_OF_SCOPE", System,
        "{value} is outside the closed set of {kind}",
        &[text("kind"), text("value")];
    // `target` is the definition id, or the text `config` for a settings draft: such a draft can
    // span sections (19 §4), so each problem names its field.
    ConfigValidationFailed: "CONFIG_VALIDATION_FAILED", Config,
        "{target} was refused: {count} value(s) are not valid",
        &[
            text("target"),
            field("problems", Kind::Items(&[text("field"), text("problem")])),
        ];
    // `halt_reason` is an invariant name of 20.
    HaltedResumeRequired: "HALTED_RESUME_REQUIRED", Mode,
        "The platform is halted: {halt_reason}",
        &[text("halt_reason")];
    // The sign-in (ADR-0045). No evidence of these holds a password or a code.
    NotLoggedIn: "NOT_LOGGED_IN", System,
        "The app is locked. Sign in to go on",
        &[text("operation")];
    SignInRefused: "SIGN_IN_REFUSED", System,
        "That entry is not right. Check it and try again. If the password or the authenticator is \
         lost, use your recovery code",
        &[field("wrong_in_a_row", Kind::Integer)];
    SignInWait: "SIGN_IN_WAIT", System,
        "Too many wrong entries. Try again in {seconds_left} seconds",
        &[field("seconds_left", Kind::Integer)];
    OwnerExists: "OWNER_EXISTS", System,
        "Intellect already has an owner on this computer. Sign in, or use the recovery code",
        &[text("operation")];
    PasswordNotAccepted: "PASSWORD_NOT_ACCEPTED", System,
        "The new password was not accepted: {problem}. Enter it again",
        &[text("problem")];
    SecretStoreUnavailable: "SECRET_STORE_UNAVAILABLE", System,
        "Intellect cannot use the password store of this computer: {problem}. {next_step}, then \
         try again",
        &[text("problem"), text("next_step")];
    OwnerSecretMissing: "OWNER_SECRET_MISSING", System,
        "The sign-in of this install is no longer stored on this computer, so neither the password \
         nor the recovery code can work. If you have open positions, first cancel their resting \
         orders and close them in your broker's own app. Then end Intellect, move its data folder \
         away, keep it, and start again with a new one",
        &[text("data_folder")];
}

impl fmt::Display for ReasonCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.entry().code)
    }
}

impl FromStr for ReasonCode {
    type Err = ReasonError;

    fn from_str(code: &str) -> Result<Self, ReasonError> {
        let mut all = Self::ALL.iter().copied();
        all.find(|known| known.entry().code == code)
            .ok_or(ReasonError::UnknownCode)
    }
}

stored_as_text!(ReasonCode: ToString::to_string);

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Signal => "SIGNAL",
            Self::Risk => "RISK",
            Self::Protection => "PROTECTION",
            Self::Venue => "VENUE",
            Self::Config => "CONFIG",
            Self::Mode => "MODE",
            Self::Accounting => "ACCOUNTING",
            Self::System => "SYSTEM",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReasonError {
    /// The registry has no such code.
    UnknownCode,
}

impl fmt::Display for ReasonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownCode => f.write_str("the reason registry has no such code"),
        }
    }
}

impl std::error::Error for ReasonError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// 05 §5.
    fn section() -> &'static str {
        let spec = include_str!("../../../docs/spec/architecture/05-identities.md");
        let (_, section) = spec.split_once("\n## 5. Reason registry").unwrap();
        section.split_once("\n## ").map_or(section, |(own, _)| own)
    }

    /// The cells of the rows under each `header`, one list for every such table.
    fn tables<const N: usize>(header: &str) -> Vec<Vec<[&'static str; N]>> {
        let after_header = section().split(header).skip(1);
        after_header
            .map(|table| {
                let rows = table.lines().skip(2);
                rows.take_while(|line| line.starts_with('|'))
                    .map(|line| {
                        let cells = line.trim_matches('|').split('|').map(str::trim);
                        cells.collect::<Vec<_>>().try_into().unwrap()
                    })
                    .collect()
            })
            .collect()
    }

    /// The schema in the notation of 05 §5.
    fn notation(schema: &[Field]) -> String {
        let kind = |kind: &Kind| match kind {
            Kind::Text(form) => (*form).to_owned(),
            Kind::Integer => "integer".to_owned(),
            Kind::Money => "money".to_owned(),
            Kind::Price => "price".to_owned(),
            Kind::Percent => "percent".to_owned(),
            Kind::Reading => "reading".to_owned(),
            Kind::At => "time".to_owned(),
            Kind::Flag => "flag".to_owned(),
            Kind::Texts(form) => format!("list of {form}"),
            Kind::Items(item) => format!("list of {}", notation(item)),
        };
        let fields = schema.iter().map(|field| {
            let or_none = if field.may_be_absent { " or none" } else { "" };
            format!("{}: {}{or_none}", field.name, kind(&field.kind))
        });
        format!("{{{}}}", fields.collect::<Vec<_>>().join(", "))
    }

    const ITEM: &[Field] = &[text("field")];

    /// One value of each kind of evidence, in the order of the permanent positions, with its bytes
    /// in the journal, its JSON and a kind of the schema that it fits.
    fn values() -> Vec<(EvidenceValue, &'static [u8], &'static str, Option<Kind>)> {
        use EvidenceValue::*;
        let item = Evidence::from([("field".to_owned(), Text("a".to_owned()))]);
        let money = crate::num::Money::from_micros(-3_500_000, CurrencyCode::Usd);
        let texts = vec!["SPX".to_owned(), "SPY".to_owned()];
        let reading = crate::num::Reading::from_millionths(70);
        // No kind has `Absent` alone: it stands where the schema allows it.
        vec![
            (
                Text("SPX".to_owned()),
                b"\x00\x03SPX",
                r#""SPX""#,
                Some(Kind::Text("text")),
            ),
            (Integer(-3), b"\x01\x05", "-3", Some(Kind::Integer)),
            (
                Money(money),
                b"\x02\xbf\x9f\xab\x03\x00",
                r#"{"amount":"-3.50","currency":"USD"}"#,
                Some(Kind::Money),
            ),
            (
                Price(Px::from_micros(1)),
                b"\x03\x02",
                r#""0.000001""#,
                Some(Kind::Price),
            ),
            (
                Percent(Pct::from_micros(30_000)),
                b"\x04\xe0\xd4\x03",
                r#""0.03""#,
                Some(Kind::Percent),
            ),
            (
                Reading(reading),
                b"\x05\x8c\x01",
                r#""0.00007""#,
                Some(Kind::Reading),
            ),
            (At(TsNs(1)), b"\x06\x02", "1", Some(Kind::At)),
            (Flag(true), b"\x07\x01", "true", Some(Kind::Flag)),
            (Absent, b"\x08", "null", None),
            (
                Texts(texts),
                b"\x09\x02\x03SPX\x03SPY",
                r#"["SPX","SPY"]"#,
                Some(Kind::Texts("text")),
            ),
            (
                Items(vec![item]),
                b"\x0a\x01\x01\x05field\x00\x01a",
                r#"[{"field":"a"}]"#,
                Some(Kind::Items(ITEM)),
            ),
        ]
    }

    // The bytes are permanent: every stored refusal is read with them.
    #[test]
    fn a_reason_is_stored_with_its_code_and_each_kind_of_evidence_at_its_position() {
        for (position, (value, bytes, json, _)) in values().into_iter().enumerate() {
            assert_eq!(usize::from(bytes[0]), position, "{value:?}");
            let reason = Reason::new(ReasonCode::OutOfScope, [("value", value)]);
            let stored = [&b"\x0cOUT_OF_SCOPE\x01\x05value"[..], bytes].concat();
            assert_eq!(
                postcard::to_allocvec(&reason).unwrap(),
                stored,
                "{reason:?}"
            );
            assert_eq!(postcard::from_bytes::<Reason>(&stored).unwrap(), reason);
            let written = serde_json::to_string(&reason).unwrap();
            let expected = format!(r#"{{"code":"OUT_OF_SCOPE","evidence":{{"value":{json}}}}}"#);
            assert_eq!(written, expected);
            assert!(
                serde_json::from_str::<Reason>(&written).is_err(),
                "{written}"
            );
        }
        // The position after the last is no kind, so `values` has them all.
        let unknown = b"\x0cOUT_OF_SCOPE\x01\x05value\x0b";
        let error = postcard::from_bytes::<Reason>(unknown).unwrap_err();
        assert_eq!(error, postcard::Error::SerdeDeCustom);
    }

    #[test]
    fn a_schema_can_ask_for_each_kind_of_evidence_and_only_that_one_fits() {
        for (asked, (.., kind)) in values().into_iter().enumerate() {
            let Some(kind) = kind else { continue };
            for may_be_absent in [false, true] {
                let schema = [Field {
                    name: "a",
                    kind,
                    may_be_absent,
                }];
                for (given, (value, ..)) in values().into_iter().enumerate() {
                    let fitting = if value == EvidenceValue::Absent {
                        may_be_absent
                    } else {
                        given == asked
                    };
                    let evidence = Evidence::from([("a".to_owned(), value)]);
                    assert_eq!(fits(&schema, &evidence), fitting, "{schema:?} {evidence:?}");
                }
            }
        }
        // `Absent` is the one kind that no schema can ask for by itself.
        let without = values().into_iter().filter(|(.., kind)| kind.is_none());
        let without: Vec<_> = without.map(|(value, ..)| value).collect();
        assert_eq!(without, [EvidenceValue::Absent]);
    }

    #[test]
    fn t_a_018_a_reason_fits_only_with_every_field_of_its_schema_and_no_other() {
        let text = |text: &str| EvidenceValue::Text(text.to_owned());
        let named = |names: &[&str]| -> Evidence {
            names
                .iter()
                .map(|name| ((*name).to_owned(), text("a")))
                .collect()
        };
        let fits = |code, evidence| Reason { code, evidence }.fits_schema();
        for (names, fitting) in [
            (&["kind", "id"][..], true),
            (&["kind"], false),
            (&["kind", "name"], false),
            (&["kind", "id", "name"], false),
        ] {
            assert_eq!(
                fits(ReasonCode::UnknownId, named(names)),
                fitting,
                "{names:?}"
            );
        }
        // The fields of every item are checked too. That a list may be empty is for its code.
        for (items, fitting) in [
            (vec![named(&["field", "problem"])], true),
            (vec![], true),
            (vec![named(&["field", "problem"]), named(&["field"])], false),
        ] {
            let evidence = [
                ("target", text("config")),
                ("problems", EvidenceValue::Items(items)),
            ];
            let reason = Reason::new(ReasonCode::ConfigValidationFailed, evidence);
            assert_eq!(reason.fits_schema(), fitting, "{reason:?}");
        }
    }

    /// The entries of the first table are all built. An entry of a later table is built with its
    /// refusal path, so one that is missing here is no fault.
    #[test]
    fn t_a_018_the_registry_holds_exactly_the_entries_of_the_tables() {
        let header = "| `code` | `category` | `text` (template) | `evidence_schema` |";
        let first = tables::<4>(header)[0].len();
        let is_built = |code: &str| {
            let mut all = ReasonCode::ALL.iter();
            all.any(|built| code == format!("`{built}`"))
        };
        let rows = tables(header).into_iter().flatten().enumerate();
        let rows = rows.filter(|(at, row): &(usize, [&str; 4])| *at < first || is_built(row[0]));
        let written = rows.map(|(_, [code, category, text, schema])| {
            // The schema is the first code span; a remark may follow it.
            let schema = schema.split('`').nth(1).unwrap();
            [code, category, text, &format!("`{schema}`")].map(str::to_owned)
        });
        let registered = ReasonCode::ALL.iter().map(|code| {
            let entry = code.entry();
            [
                format!("`{}`", entry.code),
                format!("`{}`", entry.category),
                format!("\"{}\"", entry.text),
                format!("`{}`", notation(entry.evidence_schema)),
            ]
        });
        assert_eq!(
            registered.collect::<Vec<_>>(),
            written.collect::<Vec<_>>(),
            "left: the registry, right: 05 §5"
        );
    }

    #[test]
    fn the_categories_are_those_of_the_specification() {
        let all = [
            Category::Signal,
            Category::Risk,
            Category::Protection,
            Category::Venue,
            Category::Config,
            Category::Mode,
            Category::Accounting,
            Category::System,
        ];
        let row = all.map(|category| format!("`{category}`")).join(" · ");
        assert!(tables("| Field | Example |")[0].contains(&["`category`", &row]));
    }

    #[test]
    fn a_code_prints_and_parses_as_its_text() {
        for code in ReasonCode::ALL {
            assert_eq!(code.to_string(), code.entry().code);
            assert_eq!(code.to_string().parse(), Ok(*code));
        }
        // A reserved name, another case, a longer text.
        for text in ["KILL_SWITCH", "invalid_shape", "INVALID_SHAPE ", ""] {
            assert_eq!(text.parse::<ReasonCode>(), Err(ReasonError::UnknownCode));
        }
    }
}
