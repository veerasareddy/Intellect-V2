//! Where the owner's item is kept (21 §2).

use api::envelope::canonical_text;
use api::ops::session::Secret;
use intellect_core::id::InstallId;
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use std::fmt;

/// The one item without an install id. It says that an owner was once created on this computer.
pub const MARKER: &str = "com.intellect.v2.marker";

/// The secret store of the computer. A call can last as long as a person takes to answer a question
/// of the system, so it is never made on the core thread.
pub trait SecretStore: Send + Sync {
    /// `None` says that the store works and has no such item.
    fn read(&self, name: &str) -> Result<Option<Secret>, StoreError>;

    /// Puts the whole item in the place of the one before.
    fn write(&self, name: &str, item: &Secret) -> Result<(), StoreError>;
}

/// The name of the item that holds the owner's hashes. A data folder never touches that of another
/// one, because each has its own id.
pub fn owner_item(install_id: &InstallId) -> String {
    let install_id = canonical_text(install_id.as_bytes());
    format!("com.intellect.v2.{install_id}.owner")
}

/// Why the store did not do it. Each can be tried again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreError {
    Locked,
    /// The computer has no secret store.
    Missing,
    Refused,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Locked => "it is locked",
            Self::Missing => "there is none",
            Self::Refused => "it refused",
        })
    }
}

impl std::error::Error for StoreError {}

impl From<StoreError> for Reason {
    fn from(error: StoreError) -> Self {
        let next_step = match error {
            StoreError::Locked => "Unlock it",
            StoreError::Missing => "Install or switch on the password store of your system",
            StoreError::Refused => "Allow Intellect to use it",
        };
        let evidence = [
            ("problem", EvidenceValue::Text(error.to_string())),
            ("next_step", EvidenceValue::Text(next_step.to_owned())),
        ];
        Self::new(ReasonCode::SecretStoreUnavailable, evidence)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_problem_of_the_store_has_the_two_texts_of_05() {
        let spec = include_str!("../../../../docs/spec/architecture/05-identities.md");
        for error in [StoreError::Locked, StoreError::Missing, StoreError::Refused] {
            let reason = Reason::from(error);
            assert_eq!(reason.code, ReasonCode::SecretStoreUnavailable);
            assert!(reason.fits_schema());
            let text = |field: &str| match &reason.evidence[field] {
                EvidenceValue::Text(text) => text.clone(),
                other => panic!("{other:?}"),
            };
            let pair = format!("\"{}\", \"{}\"", text("problem"), text("next_step"));
            assert!(spec.contains(&pair), "{pair}");
        }
    }

    #[test]
    fn the_item_has_the_name_of_21_with_the_id_of_the_install() {
        let install_id = 0x019b_76da_a87b_7f5a_875c_a9ea_93f1_edc5_u128;
        let install_id = InstallId::from_bytes(install_id.to_be_bytes()).unwrap();
        let name = owner_item(&install_id);
        let id = "019b76da-a87b-7f5a-875c-a9ea93f1edc5";
        let spec = include_str!("../../../../docs/spec/quality/21-security.md");
        assert!(spec.contains(&format!("`{}`", name.replace(id, "<install_id>"))));
        assert!(name.contains(id));
        assert!(spec.contains(&format!("`{MARKER}`")));
    }
}
