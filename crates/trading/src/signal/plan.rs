//! The plan: the scanners and the strategies that run, as one value (12 §9.5). Whoever judges takes
//! one and keeps it to the end, and a new plan takes the place of the whole old one.
//!
//! What is evaluated, subscribed and remembered is derived from it and from the open trades, and
//! from nothing else (12 §9.8). So a definition that is gone leaves nothing behind.

#[cfg(test)]
pub(super) mod tests;

use super::decision::Strategy;
use super::scan::Scanner;
use intellect_core::contract::ContractId;
use intellect_core::definition::{DefinitionVersion, ScannerId, StrategyId};
use intellect_core::event::{DefinitionId, PlanActivated, PlanMember};
use intellect_core::market_types::{ChartNeed, Indicator, SeriesKey};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::rule::{LookAt, TimeFrame};
use intellect_core::scope::{InstrumentId, UnderlyingId};
use intellect_core::signal_types::{ScannerRef, StrategyRef};
use std::collections::{HashMap, HashSet};

/// What runs, with the record that activated it. Nobody can change one:
///
/// ```compile_fail,E0616
/// fn stop_all(plan: &mut trading::signal::plan::Plan) {
///     plan.scanners.clear();
/// }
/// ```
#[derive(Debug, Default)]
pub struct Plan {
    /// `None`: no plan was ever activated, so nothing runs.
    activated: Option<PlanActivated>,
    scanners: Vec<Scanner>,
    strategies: Vec<Strategy>,
}

/// Something that is evaluated while the plan is in force.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Job {
    /// The scanner is judged whenever a bar of this chart closes.
    Judge {
        scanner: ScannerId,
        version: DefinitionVersion,
        at: (Subscription, TimeFrame),
    },
    /// The strategy hears what this scanner fires.
    Hear {
        strategy: StrategyId,
        version: DefinitionVersion,
        scanner: ScannerId,
    },
}

/// Something whose market data have to come in.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Subscription {
    /// An instrument, or a contract that is held.
    Series(SeriesKey),
    /// The options of today of this underlying (11 §3).
    Chain(UnderlyingId),
}

/// How much of a chart is kept ready. That of a chain is the chart of each strike.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Depth {
    /// As in [`ChartNeed`].
    pub warmup_bars: u32,
    pub bars: u32,
    pub indicators: HashSet<Indicator>,
}

/// What a plan and the open trades need, each thing once. The contracts that are subscribed for the
/// recorder alone are not in it (ADR-0049).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Derived {
    pub jobs: HashSet<Job>,
    pub subscriptions: HashSet<Subscription>,
    pub history: HashMap<(Subscription, TimeFrame), Depth>,
    /// The scanners and the strategies that wait after a signal or a trade.
    pub cooldowns: HashSet<DefinitionId>,
}

/// How many market-data subscriptions the provider carries. Whoever links a provider says which of
/// the two it is: nothing stands in for an answer that nobody has given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capacity {
    /// A played day, and while no provider is linked.
    NoLimit,
    /// The figure of 31.
    Certified {
        subscriptions: u32,
        /// How many contracts of one watched chain are subscribed, calls and puts together.
        of_a_chain: u32,
    },
}

impl Plan {
    /// Only what runs by the record is taken in: nothing else could ever be evaluated.
    pub fn new(
        activated: Option<PlanActivated>,
        scanners: Vec<Scanner>,
        strategies: Vec<Strategy>,
    ) -> Self {
        let mut plan = Self {
            activated,
            ..Self::default()
        };
        let runs = |it: &Scanner| plan.runs_scanner(&it.scanner);
        let scanners = scanners.into_iter().filter(runs).collect();
        let runs = |it: &Strategy| plan.runs_strategy(&it.strategy);
        let strategies = strategies.into_iter().filter(runs).collect();
        plan.scanners = scanners;
        plan.strategies = strategies;
        plan
    }

    /// The record that activated it.
    pub fn activated(&self) -> Option<&PlanActivated> {
        self.activated.as_ref()
    }

    pub fn scanners(&self) -> &[Scanner] {
        &self.scanners
    }

    /// Each once for every instrument of the scanners that it hears.
    pub fn strategies(&self) -> &[Strategy] {
        &self.strategies
    }

    /// Whether a proposal of these versions may become a trade. `Err`: the first reason that
    /// applies (12 §9.5). A version that was edited since the signal is another one, so it runs no
    /// more.
    pub fn allows(&self, strategy: &StrategyRef, scanner: &ScannerRef) -> Result<(), Reason> {
        let code = if !self.runs_strategy(strategy) {
            ReasonCode::StrategyNotActive
        } else if !self.runs_scanner(scanner) {
            ReasonCode::ScannerNotActive
        } else {
            return Ok(());
        };
        let text = |id: &dyn ToString| EvidenceValue::Text(id.to_string());
        let number = |version: DefinitionVersion| EvidenceValue::Integer(version.get().into());
        let evidence = [
            ("strategy", text(&strategy.id)),
            ("strategy_version", number(strategy.version)),
            ("scanner", text(&scanner.id)),
            ("scanner_version", number(scanner.version)),
        ];
        Err(Reason::new(code, evidence))
    }

    fn runs_scanner(&self, scanner: &ScannerRef) -> bool {
        let own = self.scanner(&scanner.id);
        own.is_some_and(|own| own.version == scanner.version && !own.paused)
    }

    fn runs_strategy(&self, strategy: &StrategyRef) -> bool {
        let own = self.strategy(&strategy.id);
        own.is_some_and(|own| own.version == strategy.version && !own.paused)
    }

    /// Also one that is paused.
    pub(super) fn scanner(&self, id: &ScannerId) -> Option<&PlanMember> {
        let is_it = |own: &&PlanMember| match &own.id {
            DefinitionId::Scanner(own) => own == id,
            DefinitionId::Strategy(_) => false,
        };
        self.members().iter().find(is_it)
    }

    /// Also one that is paused.
    pub(super) fn strategy(&self, id: &StrategyId) -> Option<&PlanMember> {
        let is_it = |own: &&PlanMember| match &own.id {
            DefinitionId::Strategy(own) => own == id,
            DefinitionId::Scanner(_) => false,
        };
        self.members().iter().find(is_it)
    }

    fn members(&self) -> &[PlanMember] {
        self.activated.as_ref().map_or(&[], |it| &it.members)
    }

    /// The scanners whose signals this strategy hears (`decision::heard`).
    fn heard_by<'a>(&'a self, own: &'a Strategy) -> impl Iterator<Item = &'a Scanner> {
        self.scanners.iter().filter(|it| {
            let trades = own.direction.is_none_or(|own| own == it.direction);
            trades && own.instrument == it.instrument && own.scanners.contains(&it.scanner.id)
        })
    }

    /// Computed anew each time. `held` are the contracts of the open trades and of the working
    /// orders: they bring their own data, whatever became of their strategy (12 §9.8).
    pub fn derived<'a>(&self, held: impl IntoIterator<Item = &'a ContractId>) -> Derived {
        let mut derived = Derived::default();
        for contract in held {
            derived.read(contract.underlying(), Vec::new());
            let contract = SeriesKey::Contract(contract.clone());
            let contract = Subscription::Series(contract);
            derived.subscriptions.insert(contract);
        }
        for own in &self.scanners {
            derived.add_scanner(own);
        }
        for own in &self.strategies {
            self.add_strategy(own, &mut derived);
        }
        derived
    }

    /// A strategy that hears nobody evaluates nothing, so it needs nothing (12 §9.3).
    fn add_strategy(&self, own: &Strategy, derived: &mut Derived) {
        let mut hears = self.heard_by(own).peekable();
        if hears.peek().is_none() {
            return;
        }
        let StrategyRef { id, version } = &own.strategy;
        derived.jobs.extend(hears.map(|it| Job::Hear {
            strategy: id.clone(),
            version: *version,
            scanner: it.scanner.id.clone(),
        }));
        let cooldown = DefinitionId::Strategy(id.clone());
        derived.cooldowns.insert(cooldown);
        let chain = Subscription::Chain(own.instrument);
        derived.subscriptions.insert(chain);
        let gates = [&own.only_if.call, &own.only_if.put];
        for needs in gates.map(|gate| gate.needs()) {
            derived.read(own.instrument, needs);
        }
        derived.read(own.instrument, own.confirm.needs());
        if own.exit.targets.read_the_vix() {
            let vix = SeriesKey::Instrument(InstrumentId::Vix);
            derived.subscriptions.insert(Subscription::Series(vix));
        }
    }

    /// The check of `studio_plan_mismatch` (20): whether each version that runs is ACTIVE, and
    /// whether the jobs and the subscriptions in use are those that this plan needs. `None`: all of
    /// it fits. Else the strategies whose entries stop; there is none when only something that
    /// nobody needs is in use.
    pub fn mismatch<'a>(
        &self,
        active: &[(DefinitionId, DefinitionVersion)],
        in_use: &Derived,
        held: impl IntoIterator<Item = &'a ContractId>,
    ) -> Option<HashSet<StrategyId>> {
        let needed = self.derived(held);
        let running = self.members().iter().filter(|own| !own.paused);
        let wrong: HashSet<_> = running
            .filter(|own| !active.contains(&(own.id.clone(), own.version)))
            .map(|own| &own.id)
            .collect();
        if wrong.is_empty()
            && needed.jobs == in_use.jobs
            && needed.subscriptions == in_use.subscriptions
        {
            return None;
        }
        let strategies = wrong.iter().filter_map(|id| match id {
            DefinitionId::Strategy(id) => Some(id.clone()),
            DefinitionId::Scanner(_) => None,
        });
        let mut stopped: HashSet<_> = strategies.collect();
        for own in &self.strategies {
            let mut part = Derived::default();
            self.add_strategy(own, &mut part);
            let mut is_wrong = false;
            for scanner in self.heard_by(own) {
                part.add_scanner(scanner);
                is_wrong |= wrong.contains(&DefinitionId::Scanner(scanner.scanner.id.clone()));
            }
            let has_all = part.jobs.is_subset(&in_use.jobs)
                && part.subscriptions.is_subset(&in_use.subscriptions);
            if is_wrong || !has_all {
                stopped.insert(own.strategy.id.clone());
            }
        }
        // A job that should not run is that of its strategy, or of those that hear its scanner.
        for job in in_use.jobs.difference(&needed.jobs) {
            match job {
                Job::Hear { strategy, .. } => {
                    stopped.insert(strategy.clone());
                }
                Job::Judge { scanner, .. } => {
                    let hear = |own: &&Strategy| own.scanners.contains(scanner);
                    let hear = self.strategies.iter().filter(hear);
                    stopped.extend(hear.map(|own| own.strategy.id.clone()));
                }
            }
        }
        Some(stopped)
    }
}

impl Derived {
    fn add_scanner(&mut self, own: &Scanner) {
        let ScannerRef { id, version } = &own.scanner;
        let (look_at, time_frame) = own.clock;
        self.jobs.insert(Job::Judge {
            scanner: id.clone(),
            version: *version,
            at: (source(own.instrument, look_at), time_frame),
        });
        let cooldown = DefinitionId::Scanner(id.clone());
        self.cooldowns.insert(cooldown);
        self.read(own.instrument, own.needs());
    }

    /// Adds an underlying with the charts that are read for it.
    fn read(&mut self, underlying: UnderlyingId, needs: Vec<ChartNeed>) {
        let own = SeriesKey::Instrument(underlying.into());
        self.subscriptions.insert(Subscription::Series(own));
        for need in needs {
            let of = source(underlying, need.look_at);
            self.subscriptions.insert(of.clone());
            let depth = self.history.entry((of, need.time_frame)).or_default();
            depth.warmup_bars = depth.warmup_bars.max(need.warmup_bars);
            depth.bars = depth.bars.max(need.bars);
            depth.indicators.extend(need.indicators);
        }
    }

    /// How many subscriptions of the provider that is, when so many contracts of a watched chain
    /// are subscribed. A held contract counts by itself: it can have left the chain.
    pub fn slots(&self, of_a_chain: u32) -> u32 {
        let each = self.subscriptions.iter().map(|it| match it {
            Subscription::Series(_) => 1,
            Subscription::Chain(_) => of_a_chain,
        });
        each.fold(0, u32::saturating_add)
    }
}

/// What a condition about this underlying looks at.
const fn source(underlying: UnderlyingId, look_at: LookAt) -> Subscription {
    match look_at {
        LookAt::Instrument(instrument) => Subscription::Series(SeriesKey::Instrument(instrument)),
        LookAt::OptionStrike => Subscription::Chain(underlying),
    }
}

impl Capacity {
    /// Whether the provider carries what is needed (REQ-STU-014). For the plan in force both are
    /// the same: a provider that is linked later can carry less than what runs.
    pub fn carries(self, needed: &Derived, in_use: &Derived) -> Result<(), Reason> {
        let Self::Certified {
            subscriptions,
            of_a_chain,
        } = self
        else {
            return Ok(());
        };
        let [needed, in_use] = [needed, in_use].map(|it| it.slots(of_a_chain));
        if needed <= subscriptions {
            return Ok(());
        }
        let evidence = [
            ("capacity", subscriptions),
            ("in_use", in_use),
            ("added", needed.saturating_sub(in_use)),
        ];
        let evidence = evidence.map(|(name, count)| (name, EvidenceValue::Integer(count.into())));
        Err(Reason::new(ReasonCode::SlotCapacityExceeded, evidence))
    }
}
