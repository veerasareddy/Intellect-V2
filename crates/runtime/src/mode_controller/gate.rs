//! The moment in which an entry leaves. The owner's press of the kill switch comes before it or after
//! it, and never into it.

use super::state::{Modes, State};
use super::{Action, ModeController, permits};
use intellect_core::contract::ContractId;
use intellect_core::enums::{Book, Environment};
use intellect_core::reason::Reason;
use intellect_core::scope::InstrumentId;
use intellect_core::trading_types::ManualRoute;
use std::sync::MutexGuard;

/// The modes stay as they are while this lives, and whoever presses a switch waits for its end.
///
/// It is held for one entry only, from the check to the hand-over to the venue. Whoever holds it
/// waits for nothing, writes nothing and asks the ModeController nothing more.
pub(crate) struct Gate<'a>(MutexGuard<'a, State>);

impl ModeController {
    /// Opens when the table of 16 §7 permits this now, on this contract when it is named. From the
    /// begin of the end of the engine on it permits no entry any more.
    pub(crate) fn gate(&self, action: Action, on: Option<&ContractId>) -> Result<Gate<'_>, Reason> {
        let state = self.settled();
        let on = on.map(|contract| InstrumentId::from(contract.underlying()));
        permits::judge_on(action, on, &state)?;
        Ok(Gate(state))
    }

    /// The book of an automated entry that is decided now (16 §3).
    pub(crate) fn automated_book(&self) -> Book {
        automated_book(&self.settled().effective())
    }

    /// The book of an order that the owner enters now, and the environment in force (16 §4).
    pub(crate) fn manual_book(&self) -> (Book, Environment) {
        let modes = self.settled().effective();
        (manual_book(&modes), modes.environment)
    }

    /// The start has finished (04 §6): the state and the shields are loaded, and each venue was
    /// compared and swept, or it could not be reached. The one definition of that: whoever starts
    /// the engine says it when no venue is linked, and the trading core when its own is so far.
    pub(crate) fn start_has_finished(&self) {
        let mut state = self.lock();
        let halts = state.halts;
        state.halts_in_start.get_or_insert(halts);
    }

    pub(crate) fn has_finished_its_start(&self) -> bool {
        self.lock().halts_in_start.is_some()
    }

    /// The Resume does every step of the start again then (04 §6, T-FSM-309). A latch from before
    /// this run is no such halt.
    pub(crate) fn was_halted_in_its_start(&self) -> bool {
        let state = self.lock();
        state.halts_in_start.unwrap_or(state.halts) > 0
    }

    /// Judges a Resume that the next process records.
    pub(crate) fn may_resume(
        &self,
        password: Result<(), Reason>,
        halts: u64,
    ) -> Result<(), Reason> {
        permits::resumes(&self.settled(), password, halts)
    }

    /// How often the modes have changed since the start. Whoever keeps something that holds for one
    /// version of them compares it.
    pub(crate) fn version(&self) -> u64 {
        self.settled().changes()
    }
}

impl Gate<'_> {
    /// The same at the moment in which it leaves.
    pub fn automated_book(&self) -> Book {
        automated_book(&self.0.effective())
    }

    pub fn manual_book(&self) -> Book {
        manual_book(&self.0.effective())
    }
}

/// The route alone decides it. Dry Run is about the automated entries (16 §4).
fn manual_book(modes: &Modes) -> Book {
    let (route, account) = match modes.environment {
        Environment::Paper => (modes.manual_route.paper, Book::Paper),
        Environment::Live => (modes.manual_route.live, Book::Live),
    };
    match route {
        ManualRoute::Sim => Book::Dry,
        ManualRoute::Account => account,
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

    /// 16 §4: whatever Dry Run says, and a live route is the simulator until the owner changes it.
    #[test]
    fn the_route_alone_decides_where_an_order_of_the_owner_goes() {
        for dry_run in [false, true] {
            let book = |environment, route| {
                let stored = StoredModes {
                    environment: Some(environment),
                    paper_dry_run: Some(dry_run),
                    paper_manual_route: Some(route),
                    ..StoredModes::default()
                };
                manual_book(&Modes::of(stored, false))
            };
            let paper = Environment::Paper;
            assert_eq!(book(paper, ManualRoute::Account), Book::Paper);
            assert_eq!(book(paper, ManualRoute::Sim), Book::Dry);
            assert_eq!(book(Environment::Live, ManualRoute::Account), Book::Dry);
        }
    }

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
