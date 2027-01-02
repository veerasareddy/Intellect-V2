//! What trades on a day that is played (33 §5): the signals, the trading core and the simulated
//! broker with its one account. A normal start has none of it.

use super::{NotLoaded, SEED};
use crate::config_authority::InForce;
use crate::market_loop::Reader;
use crate::mode_controller::ModeController;
use crate::signals::{self, Signals, Waits};
use crate::trading_core::{self, Stopped, ToCore};
use crate::watchdog::{Watchdog, Watched};
use adapters::sim::{SimBroker, SimSettings};
use intellect_core::enums::Environment;
use intellect_core::id::{RandomIds, SeededIds};
use intellect_core::num::Money;
use intellect_core::scope::{AccountRef, UnderlyingId, VenueId};
use intellect_core::time::{Clock, VirtualClock};
use intellect_core::trading_types::{OrderClass, OrderLookup, ReplaceMode, VenueCapabilities};
use market::registry::Registry;
use std::collections::BTreeMap;
use std::io;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use storage::journal::JournalWriter;
use trading::account::Account;
use trading::risk::approve::Seat;
use trading::risk::intent::PlanStep;
use trading::signal::plan::Plan;
use trading::signal::scan::Memory;

/// Whose fees the simulator charges and whose abilities it has. No build of M1 has a choice of the
/// broker: it comes with the first link to one (M2). So this is the shipped one of
/// `routing.execution_venue`. What it can do is not measured yet (M1b), and `run.json` says so.
pub(super) const STANDS_FOR: VenueId = VenueId::Ibkr;

/// What it takes of the run that it trades in.
pub(crate) struct OfRun<'a> {
    /// The clock of the day. The market sets it.
    pub(crate) time: &'a Arc<VirtualClock>,
    pub(crate) capital: Money,
    pub(crate) journal: &'a Arc<JournalWriter>,
    pub(crate) modes: &'a ModeController,
    pub(crate) in_force: InForce,
    pub(crate) plan: &'a Arc<Plan>,
    /// The journal tells it what is stored.
    pub(crate) to_core: ToCore,
}

/// All that can fail has not failed. The threads come later, as in a normal start.
pub(crate) struct Trading {
    to_core: ToCore,
    pub(crate) parts: trading_core::Parts,
    pub(crate) of_core: Arc<VirtualClock>,
    pub(crate) signals: Signals,
    time: Arc<VirtualClock>,
}

/// The trading core of a run, for whoever ends the engine. It ends with this at the latest.
pub(crate) struct Running {
    to_core: ToCore,
    /// `None` at the end alone.
    core: Option<JoinHandle<()>>,
    /// It watches the journal until that has ended too.
    _watchdog: Watchdog,
}

impl Trading {
    /// For the planned stop, which asks what is open.
    pub(crate) fn to_core(&self) -> ToCore {
        self.to_core.clone()
    }

    pub(crate) fn new(run: OfRun<'_>) -> Result<Self, NotLoaded> {
        let OfRun {
            time,
            capital,
            journal,
            modes,
            in_force,
            plan,
            to_core,
        } = run;
        let registry = Registry::shipped().map_err(|error| wrong(&error))?;
        for underlying in [UnderlyingId::Spx, UnderlyingId::Spy, UnderlyingId::Qqq] {
            if registry.fees(underlying, STANDS_FOR).is_none() {
                return Err(wrong(&format!("{STANDS_FOR} has no fees for {underlying}")));
            }
        }
        let account = AccountRef::new(VenueId::Sim, Environment::Paper, "RUN1");
        let account = account.map_err(|error| wrong(&error))?;
        let of_core = Arc::new(VirtualClock::new(time.ts_ns(), time.mono_ns()));
        let config = in_force.now();
        let latency = config.settings().sim_latency_ms.as_millis();
        let settings = SimSettings {
            account: account.clone(),
            starting_capital: capital,
            slippage_ticks: config.settings().sim_slippage_ticks,
            latency_ms: u32::try_from(latency).unwrap_or(u32::MAX),
            capabilities: capabilities(),
        };
        let clock = Arc::clone(&of_core) as Arc<dyn Clock>;
        let venue = SimBroker::new(settings, Arc::clone(&clock)).map_err(|error| wrong(&error))?;
        let began = time.ts_ns();
        let memory = Memory::since(began, &[]).ok_or_else(|| wrong(&"the day has no beginning"))?;
        let own = Account::new(account.clone());
        let parts = trading_core::Parts {
            clock,
            ids: Box::new(SeededIds::new(SEED + 3)),
            journal: Arc::clone(journal),
            modes: modes.clone(),
            in_force: in_force.clone(),
            registry,
            venue: Box::new(venue),
            venue_id: VenueId::Sim,
            stands_for: STANDS_FOR,
            // Every order of a run is a Dry Run order, by the capital that was typed for it.
            seats: vec![Seat::dry(own, account.clone(), began)],
            returning: Vec::new(),
            holding: Vec::new(),
            settings: BTreeMap::new(),
            last_recorded: None,
            // It is new, so it has nothing that could be compared.
            agrees: [account.clone()].into(),
            plan: Arc::clone(plan),
        };
        let signals = Signals {
            plan: Arc::clone(plan),
            in_force,
            memory,
            ids: Box::new(SeededIds::new(SEED + 2)),
            account: (account, PlanStep::NoPlanRead),
            waits: Waits::default(),
        };
        Ok(Self {
            to_core,
            parts,
            of_core,
            signals,
            time: Arc::clone(time),
        })
    }

    /// For the watchdog of the run.
    pub(crate) fn watched(&self) -> Watched {
        Watched {
            to_core: self.to_core.clone(),
            journal: Arc::clone(&self.parts.journal),
            modes: self.parts.modes.clone(),
            in_force: self.parts.in_force.clone(),
            clock: Arc::clone(&self.parts.clock),
            ids: Box::new(SeededIds::new(SEED + 4)),
        }
    }

    /// The core first: the market thread gets the signals, and with them the core, before its first
    /// moment.
    pub(crate) fn start(self) -> io::Result<(Box<dyn Reader>, Running)> {
        let modes = self.parts.modes.clone();
        let watchdog = Watchdog::start(self.watched())?;
        let (core, turns) = trading_core::start_played(&self.to_core, self.parts, self.of_core)?;
        let running = Running {
            to_core: self.to_core,
            core: Some(core),
            _watchdog: watchdog,
        };
        let core = running.to_core.clone();
        let reader = signals::start_played(self.signals, (core, turns), modes, self.time)?;
        Ok((Box::new(reader), running))
    }

    /// The same without a thread, for a backtest: the core ends with the reader.
    pub(crate) fn on_this_thread(self) -> Result<Box<dyn Reader>, NotLoaded> {
        let modes = self.parts.modes.clone();
        let core = trading_core::OnThisThread::new(&self.to_core, self.parts, self.of_core);
        let core = core.map_err(|Stopped| wrong(&"the trading core has not started"))?;
        let core = (self.to_core, core);
        let reader = signals::OnThisThread::new(self.signals, core, modes, self.time);
        Ok(Box::new(reader))
    }
}

impl Running {
    /// The core of a normal start, with its watchdog before it (04 §7a).
    pub(crate) fn start(to_core: ToCore, parts: trading_core::Parts) -> io::Result<Self> {
        let watched = Watched {
            to_core: to_core.clone(),
            journal: Arc::clone(&parts.journal),
            modes: parts.modes.clone(),
            in_force: parts.in_force.clone(),
            clock: Arc::clone(&parts.clock),
            // Its own source: nobody else ever waits for it.
            ids: Box::new(RandomIds),
        };
        let watchdog = Watchdog::start(watched)?;
        let core = Some(trading_core::start(&to_core, parts)?);
        Ok(Self {
            to_core,
            core,
            _watchdog: watchdog,
        })
    }

    /// Ends the core after the lap that it is in, and with it the wait of the market for it. The
    /// journal must still be there. The error is a panic of the core.
    pub(crate) fn end(&mut self) -> thread::Result<()> {
        self.to_core.stop();
        self.core.take().map_or(Ok(()), JoinHandle::join)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.end();
    }
}

/// As the scenarios have them (26).
fn capabilities() -> VenueCapabilities {
    VenueCapabilities {
        replace_mode: ReplaceMode::CancelThenPlace,
        lookup: OrderLookup::ByNativeId,
        knows_ended_orders: true,
        day_orders: vec![
            OrderClass::Entry,
            OrderClass::Target,
            OrderClass::StopLadder,
            OrderClass::OwnerExit,
        ],
    }
}

fn wrong(why: &dyn ToString) -> NotLoaded {
    NotLoaded::NoTrading(why.to_string())
}
