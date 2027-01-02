//! Why a text is no code of the registry.
use std::fmt;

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
