//! The moment in which an entry leaves. The owner's press of the kill switch comes before it or after
//! it, and never into it.

use super::state::{Modes, State};
use super::{Action, ModeController, permits};
use intellect_core::enums::{Book, Environment};
use intellect_core::reason::Reason;
use std::sync::MutexGuard;

/// The modes stay as they are while this lives, and whoever presses a switch waits for its end.
///
/// It is held for one entry only, from the check to the hand-over to the venue. Whoever holds it
/// waits for nothing, writes nothing and asks the ModeController nothing more.
pub(crate) struct Gate<'a>(MutexGuard<'a, State>);

impl ModeController {
    /// Opens when the table of 16 §7 permits this now. From the begin of the end of the engine on it
    /// permits no entry any more.
    pub(crate) fn gate(&self, action: Action) -> Result<Gate<'_>, Reason> {
        let state = self.settled();
        permits::judge(action, &state)?;
        Ok(Gate(state))
    }

    /// The book of an automated entry that is decided now (16 §3).
    pub(crate) fn automated_book(&self) -> Book {
        automated_book(&self.settled().effective())
    }
}

impl Gate<'_> {
    /// The same at the moment in which it leaves.
    pub fn automated_book(&self) -> Book {
        automated_book(&self.0.effective())
    }
}

/// No strategy version has a live approval, because no command of this build gives one. So each one
/// runs in Dry Run in the live environment, whatever the switch says (DRY-11).
pub(super) fn automated_book(modes: &Modes) -> Book {
    match (modes.environment, modes.dry_run.paper) {
        (Environment::Paper, false) => Book::Paper,
        (Environment::Paper, true) | (Environment::Live, _) => Book::Dry,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use storage::read::StoredModes;

    #[test]
    fn dry_11_without_a_live_approval_every_entry_of_the_live_environment_is_a_dry_run() {
        let book = |environment, dry_run| {
            let stored = StoredModes {
                environment: Some(environment),
                paper_dry_run: Some(dry_run),
                ..StoredModes::default()
            };
            automated_book(&Modes::of(stored, false))
        };
        assert_eq!(book(Environment::Paper, false), Book::Paper);
        assert_eq!(book(Environment::Paper, true), Book::Dry);
        assert_eq!(book(Environment::Live, false), Book::Dry);
        assert_eq!(book(Environment::Live, true), Book::Dry);
    }
}
