//! What the journal keeps about the owner's sign-in (10 §3a, ADR-0045).

use crate::id::InstallId;
use serde::{Deserialize, Serialize};

/// Something about the owner's sign-in changed. The time is that of the record.
///
/// It never holds a hash, a secret or whether a second factor is on: a journal and its backups are
/// kept for ever. The journal stores the position in this list, so a new case goes at its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OwnerProfileChanged {
    /// The owner was created, with a first password.
    Created {
        install_id: InstallId,
    },
    PasswordChanged,
    /// A new password was set with the recovery code, which is used up by that.
    Recovered,
    /// The owner confirmed that the recovery code just shown is written down. Only now it counts.
    RecoveryCodeConfirmed,
    /// The owner left the set-up list. It can come back at every start, so this can happen many
    /// times; the first one ends the first run.
    SetupLeft {
        show_again: bool,
    },
    /// A session was loaded for the first time, which ends the first run too. Whether the list is
    /// shown again does not change.
    FirstRunEnded,
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::event::Event;

    /// One of each case, in the order of their permanent positions.
    pub fn samples() -> Vec<(Event, &'static str)> {
        let install_id = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc5_u128.to_be_bytes();
        let install_id = InstallId::from_bytes(install_id).unwrap();
        [
            (
                OwnerProfileChanged::Created { install_id },
                "00019b76daa87b7f5a875ca9ea93f1edc5",
            ),
            (OwnerProfileChanged::PasswordChanged, "01"),
            (OwnerProfileChanged::Recovered, "02"),
            (OwnerProfileChanged::RecoveryCodeConfirmed, "03"),
            (OwnerProfileChanged::SetupLeft { show_again: false }, "0400"),
            (OwnerProfileChanged::SetupLeft { show_again: true }, "0401"),
            (OwnerProfileChanged::FirstRunEnded, "05"),
        ]
        .map(|(change, bytes)| (Event::OwnerProfileChanged(change), bytes))
        .into()
    }
}
