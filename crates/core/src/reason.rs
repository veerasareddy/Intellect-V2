//! The reason registry (05 §5): every reason code a refusal may carry (REQ-A-018).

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
}

#[derive(Debug)]
pub enum Kind {
    Text,
    /// A list whose every item has these fields.
    ListOf(&'static [Field]),
}

const fn text(name: &'static str) -> Field {
    Field {
        name,
        kind: Kind::Text,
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
            Field { name: "problems", kind: Kind::ListOf(&[text("field"), text("problem")]) },
        ];
    // `halt_reason` is an invariant name of 20.
    HaltedResumeRequired: "HALTED_RESUME_REQUIRED", Mode,
        "The platform is halted: {halt_reason}",
        &[text("halt_reason")];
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

    /// The cells of the rows under `header`.
    fn table<const N: usize>(header: &str) -> Vec<[&'static str; N]> {
        let rows = section().lines().skip_while(|line| *line != header).skip(2);
        rows.take_while(|line| line.starts_with('|'))
            .map(|line| {
                let cells = line.trim_matches('|').split('|').map(str::trim);
                cells.collect::<Vec<_>>().try_into().unwrap()
            })
            .collect()
    }

    /// The schema in the notation of 05 §5.
    fn notation(schema: &[Field]) -> String {
        let fields = schema.iter().map(|field| match field.kind {
            Kind::Text => format!("{}: text", field.name),
            Kind::ListOf(item) => format!("{}: list of {}", field.name, notation(item)),
        });
        format!("{{{}}}", fields.collect::<Vec<_>>().join(", "))
    }

    #[test]
    fn t_a_018_the_registry_holds_exactly_the_entries_of_the_table() {
        let header = "| `code` | `category` | `text` (template) | `evidence_schema` |";
        let written = table(header).into_iter().map(|row: [_; 4]| {
            let [code, category, text, schema] = row;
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
        assert!(table("| Field | Example |").contains(&["`category`", &row]));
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
