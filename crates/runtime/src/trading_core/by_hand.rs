//! The core for the scenarios of 26 §2: the same laps as on its thread, but the test makes them. No
//! build that trades has it.

use super::{Core, Fault, Parts, Returning, ToCore, Venue};
use crate::config_authority::{EffectiveConfig, InForce};
use crate::mode_controller::ModeController;
use crate::owner::session::SharedSession;
use intellect_core::config::SettingValue;
use intellect_core::id::{IdError, IdSource};
use intellect_core::scope::{AccountRef, VenueId};
use intellect_core::time::Clock;
use intellect_core::trading_types::NativeId;
use market::registry::Registry;
use std::collections::{BTreeMap, HashSet};
use std::error::Error;
use std::sync::Arc;
use storage::journal::JournalWriter;
use storage::read::Reader;
use trading::account::{Account, Restored, What};
use trading::risk::approve::Seat;
use trading::signal::plan::Plan;

/// What a run begins with. Its one account is that of the simulator.
pub struct Run {
    pub clock: Arc<dyn Clock>,
    pub ids: Box<dyn IdSource>,
    /// Those of the modes. The core shares its own with nobody.
    pub ids_of_the_modes: Box<dyn IdSource>,
    pub reader: Reader,
    pub journal: Arc<JournalWriter>,
    pub venue: Box<dyn Venue>,
    pub account: AccountRef,
    pub stands_for: VenueId,
    /// The account as the journal has it. `None`: it begins with nothing.
    pub restored: Option<Restored>,
    pub last_recorded: Option<NativeId>,
    /// The settings that are not as this build ships them. Version 1 has them.
    pub changes: BTreeMap<String, SettingValue>,
    pub plan: Arc<Plan>,
}

/// A core that only moves when it is told to.
pub struct ByHand {
    core: Core,
    to_core: ToCore,
    config: Arc<EffectiveConfig>,
    account: AccountRef,
}

impl ByHand {
    /// The boot gate has passed, and nothing stops an entry.
    pub fn start(run: Run) -> Result<Self, Box<dyn Error>> {
        let in_force = InForce::shipped_but(run.changes).ok_or("a setting has no value")?;
        let config = in_force.now();
        let session = SharedSession::new(Arc::clone(&run.clock), in_force.clone());
        let modes = ModeController::start(
            run.reader,
            Arc::clone(&run.journal),
            Arc::clone(&run.clock),
            run.ids_of_the_modes,
            session,
            Registry::shipped()?,
            false,
        )?;
        modes.ready();
        let account = run.account;
        // Only a new account agrees with its broker before anybody has compared them (M1-35).
        let (seats, returning, agrees) = match run.restored {
            None => {
                let new = Account::new(account.clone());
                let seat = Seat::new(new, run.clock.ts_ns());
                (vec![seat], Vec::new(), [account.clone()].into())
            }
            Some(restored) => {
                let capital = None;
                let returning = vec![Returning { restored, capital }];
                (Vec::new(), returning, HashSet::new())
            }
        };
        let parts = Parts {
            clock: run.clock,
            ids: run.ids,
            journal: run.journal,
            modes,
            in_force,
            registry: Registry::shipped()?,
            venue: run.venue,
            venue_id: account.venue(),
            stands_for: run.stands_for,
            seats,
            returning,
            settings: [(config.version().number, config.settings().clone())].into(),
            holding: Vec::new(),
            last_recorded: run.last_recorded,
            agrees,
            plan: run.plan,
        };
        let to_core = ToCore::default();
        let core = Core::new(Arc::clone(&to_core.0), parts).map_err(in_words)?;
        Ok(Self {
            core,
            to_core,
            config,
            account,
        })
    }

    /// Every kind of work once.
    pub fn lap(&mut self) -> Result<(), Box<dyn Error>> {
        self.core.lap().map(|_| ()).map_err(in_words)
    }

    /// One input for the account, in the way that every other one takes. It is for what nobody can
    /// ask of the core yet: an approved ticket, a change, a rule that exits. Gives why the account
    /// did not do it.
    pub fn takes(&mut self, what: What) -> Result<Option<String>, Box<dyn Error>> {
        let account = self.account.clone();
        let step = self.core.step(&account, what, None).map_err(in_words)?;
        let refused = step.refused.as_ref().map(|refused| format!("{refused:?}"));
        self.core.keep(step, None);
        Ok(refused)
    }

    /// The account agrees with its broker again. The comparison that says so comes with M1-35, and
    /// until then a scenario takes its place: no entry leaves without it.
    pub fn is_compared(&mut self) {
        self.core.world.agrees.insert(self.account.clone());
    }

    pub const fn to_core(&self) -> &ToCore {
        &self.to_core
    }

    /// The configuration in force.
    pub fn config(&self) -> Arc<EffectiveConfig> {
        Arc::clone(&self.config)
    }

    pub fn account(&self) -> Option<&Account> {
        let mut accounts = self.core.seats.iter().map(Seat::account);
        accounts.find(|account| *account.named() == self.account)
    }

    /// Whether the command of a record has not left yet.
    pub fn is_waiting(&self) -> bool {
        !self.core.waiting.is_empty()
    }
}

fn in_words(fault: Fault) -> Box<dyn Error> {
    match fault {
        Fault::NoId(error) => Box::<IdError>::new(error),
        Fault::NotKnown => "the core and its accounts do not agree".into(),
    }
}
