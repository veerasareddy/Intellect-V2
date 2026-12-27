//! The trading core (04 §4): one thread that has every account, judges every proposal and releases
//! every command. It does one piece of work after the other, in a fixed order, and it waits for
//! nothing: not for the journal, not for the venue and not for whoever has asked it something.
//!
//! One lap takes, in this order: what the venue says, the word of the journal with the commands
//! that it frees, the owner, one plan or proposal, the market, and the timer when it is due. Before
//! each of them the venue is asked again, so a fill is booked before anything that depends on it.
//! A venue without an end holds up only what adds exposure.
//!
//! Protection, the stop ladder and the shields run inside the step of an account: they follow in the
//! same step from the fill, the quote of a held contract or the timer that causes them.
//! What the owner orders is a request, and all commands that follow leave by the same release.
//!
//! When the journal fails, `failing` hands what reduces risk to the emergency log. A core without one
//! records nothing from then on, and nothing leaves.
//!
//! The core ends before the journal does (M1-50, M1-51). A journal that was shut down says nothing
//! more, not even that it has failed, and the core would wait for its word without an end.

#[cfg(any(test, feature = "contract-suite"))]
pub mod by_hand;
mod entry;
mod failing;
mod inbox;
mod link;
pub(crate) mod manual;
pub(crate) mod owner;
mod release;
#[cfg(test)]
pub(crate) mod tests;
mod trace;
mod turns;
mod values;
mod view;

pub use entry::Offer;
pub use inbox::{NotRecorded, NotTaken, Stopped, ToCore};
pub(crate) use inbox::{Observed, OpenAtStop};
pub use trace::OrderTrace;
pub(crate) use trace::stamp;
pub(crate) use turns::OnThisThread;
pub use turns::{Pace, Turns, start_played};

use crate::config_authority::{InForce, SeenVenue};
use crate::failure::Failure;
use crate::mode_controller::{Action, ModeController, does_not_commit};
use adapters::sim::SimBroker;
use adapters::venue::ExecutionVenue;
use api::read::overview::CountedLoss;
use entry::Terms;
use inbox::{Inbox, Named, Planned, Request, WAITING};
use intellect_core::calendar::SessionDate;
use intellect_core::config::Settings;
use intellect_core::contract::{ContractId, Deliverable, Holding, OptionSeries, Settlement};
use intellect_core::definition::StrategyId;
use intellect_core::event::{
    BrokerFact, DefinitionId, Event, ExecutionCorrected, Record, Stream, VenueStateChanged,
};
use intellect_core::fees::FeeSchedule;
use intellect_core::id::{EventId, IdError, IdSource, IdempotencyKey, OrderId};
use intellect_core::market_types::{MarketSnapshot, OptionState, Unqualified};
use intellect_core::num::{CurrencyCode, Money, Px};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::{AccountRef, InstrumentId, UnderlyingId, VenueId};
use intellect_core::signal_types::{Stage, StrategyRef};
use intellect_core::time::{Clock, MonoNs, TsNs};
use intellect_core::trading_types::{
    CancelCause, ExecutionReport, HaltCause, NativeId, VenueCapabilities, VenueEvent, VenueQuery,
    VenueReport, VenueState,
};
use link::Link;
use manual::Tokens;
use market::registry::{self, Registry};
use release::{Held, Place};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::io;
use std::mem;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;
use storage::journal::{Answer, JournalWriter};
use trace::{Made, Traces};
use trading::account::{
    Account, AtStop, Closed, Input, OwnerCommand, Refusal, Restored, Step, Waits, What, Why, Wiring,
};
use trading::risk::Now;
use trading::risk::approve::{RiskAuthority, Seat, Sources};
use trading::signal::plan::Plan;
use values::Values;

/// How many events of the venue one lap takes. After so many the others have their turn, whatever
/// the venue still has to say.
const EVENTS: usize = 256;

/// The timer (04 §4).
const TICK: Duration = Duration::from_millis(100);

/// How often it says what it knows of the invariants, in nanoseconds (20).
const OBSERVES: i64 = 1_000_000_000;

/// How long an account waits. These settings are not in the manifest yet, so these are their shipped
/// values of 18, in the order of the fields.
const WAITS: Waits = Waits {
    ack_timeout: Duration::from_secs(3),
    replace_gap: Duration::from_secs(2),
    fee_report: Duration::from_secs(30 * 60),
    unknown_min_settle: Duration::from_secs(60),
    settlement_report: Duration::from_secs(24 * 3_600),
    reconcile: Duration::from_secs(5),
};

/// A venue as the core uses it.
pub trait Venue: ExecutionVenue {
    /// Whether one more command goes into its queue. `send` never waits, so without room nothing is
    /// released: an order that is marked as sent was sent.
    fn has_room(&self) -> bool;

    /// What the market shows. The simulator fills by nothing else.
    fn list(&mut self, series: &OptionSeries, fees: &FeeSchedule);
    fn show(&mut self, state: &OptionState);

    /// The series that the engine has to settle for it. A broker settles by itself and reports it
    /// (31 §5a), so only the simulator has any.
    fn to_settle(&self) -> Vec<OptionSeries> {
        Vec::new()
    }

    fn settle(&mut self, _: &OptionSeries, _: Px) {}
}

impl Venue for SimBroker {
    /// It has no queue to anywhere.
    fn has_room(&self) -> bool {
        true
    }

    fn list(&mut self, series: &OptionSeries, fees: &FeeSchedule) {
        Self::list(self, series.clone(), fees.clone());
    }

    fn show(&mut self, state: &OptionState) {
        self.quote(state);
    }

    fn to_settle(&self) -> Vec<OptionSeries> {
        self.held()
    }

    fn settle(&mut self, series: &OptionSeries, price: Px) {
        if let Err(error) = Self::settle(self, &series.class, series.expiry, price) {
            tracing::error!("a series is not settled: {error}");
        }
    }
}

/// What the core is made of.
pub struct Parts {
    pub clock: Arc<dyn Clock>,
    /// Its own source: nobody else ever waits for it.
    pub ids: Box<dyn IdSource>,
    /// Its answers go to `ToCore::answered`.
    pub journal: Arc<JournalWriter>,
    pub modes: ModeController,
    pub in_force: InForce,
    pub registry: Registry,
    pub venue: Box<dyn Venue>,
    pub venue_id: VenueId,
    /// Whose fees the simulator charges.
    pub stands_for: VenueId,
    /// The accounts that begin with nothing.
    pub seats: Vec<Seat>,
    /// Those that the journal has.
    pub returning: Vec<Returning>,
    /// By its number, the settings of each version of the configuration under which a trade of these
    /// was entered (13 §4).
    pub settings: BTreeMap<u64, Settings>,
    /// The strategies of these trades that hold to settlement what ends in cash. The position of one
    /// that is missing here is sold by the window (13 §5d).
    pub holding: Vec<StrategyRef>,
    /// The highest native order id that the journal has for this venue (05 §1a).
    pub last_recorded: Option<NativeId>,
    /// The accounts of another venue that are ready there. Those of its own the core knows itself.
    pub agrees: HashSet<AccountRef>,
    pub plan: Arc<Plan>,
}

/// An account as the journal has it.
pub struct Returning {
    pub restored: Restored,
    /// The simulator that Dry Run uses in the place of this account (30 §3). `None`: it is judged by
    /// its own capital.
    pub capital: Option<AccountRef>,
}

/// Why the core cannot go on. It ends then and HALTED latches.
#[derive(Debug, PartialEq, Eq)]
enum Fault {
    /// No id could be drawn. The account of the step is gone.
    NoId(IdError),
    /// The accounts and the rest of the core do not agree about what there is.
    NotKnown,
}

impl From<IdError> for Fault {
    fn from(error: IdError) -> Self {
        Self::NoId(error)
    }
}

/// Everything that a step reads and no step changes.
struct World {
    modes: ModeController,
    in_force: InForce,
    values: Values,
    registry: Registry,
    capabilities: VenueCapabilities,
    venue: VenueId,
    stands_for: VenueId,
    link: Link,
    agrees: HashSet<AccountRef>,
    plan: Arc<Plan>,
    market: Arc<MarketSnapshot>,
    /// The newest state of each contract, and when the core has taken it.
    shown: HashMap<ContractId, (Arc<OptionState>, Now)>,
}

struct Core {
    inbox: Arc<Inbox>,
    clock: Arc<dyn Clock>,
    ids: Box<dyn IdSource>,
    journal: Arc<JournalWriter>,
    world: World,
    venue: Box<dyn Venue>,
    seats: Vec<Seat>,
    /// Items that found no room in the journal. Every later one goes behind them.
    unwritten: VecDeque<Vec<Record>>,
    /// What has a record and has not left, in the order of the records.
    waiting: VecDeque<Held>,
    /// Up to which record the loss of today and the risk capitals are counted for the pages, and
    /// when it is time again.
    counted: Option<(u64, MonoNs)>,
    losses: Vec<CountedLoss>,
    capitals: Vec<(AccountRef, Result<Money, Reason>)>,
    /// The last word of the journal.
    durable_seq: u64,
    /// The last record that the journal has taken.
    taken_seq: u64,
    /// The journal takes nothing more. What reduces risk goes on with its record in the emergency log.
    has_failed: bool,
    failure: Failure,
    next_tick: MonoNs,
    /// When the last step of an account began.
    begun: MonoNs,
    traces: Traces,
    /// What it has named for the alerts last.
    named: Named,
    /// When it observes again.
    observes_at: MonoNs,
    tokens: Tokens,
}

/// Starts the thread. It ends when `ToCore::stop` was called, or by a fault, which halts.
pub fn start(to_core: &ToCore, parts: Parts) -> io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("trading-core".to_owned())
        .spawn(life(to_core, parts))
}

/// What the thread does. When the system cannot create one, it is dropped, and that is an end like
/// every other: it halts, and nobody waits for ever.
fn life(to_core: &ToCore, parts: Parts) -> impl FnOnce() + Send + use<> {
    let inbox = Arc::clone(&to_core.0);
    let end = End::of(&inbox, &parts);
    move || match Core::new(inbox, parts) {
        Ok(core) => core.work(end),
        Err(fault) => tracing::error!("the trading core does not start: {fault:?}"),
    }
}

/// What holds at the end of the thread, also after a panic.
struct End {
    inbox: Arc<Inbox>,
    modes: ModeController,
    is_wanted: bool,
}

impl End {
    fn of(inbox: &Arc<Inbox>, parts: &Parts) -> Self {
        Self {
            inbox: Arc::clone(inbox),
            modes: parts.modes.clone(),
            is_wanted: false,
        }
    }
}

impl Drop for End {
    fn drop(&mut self) {
        // First, so that whoever waits in the inbox finds the platform halted when it hears of it.
        if !self.is_wanted {
            self.modes.halt(HaltCause::EngineHeartbeatAge);
        }
        self.inbox.end();
    }
}

impl Core {
    /// An account that comes back asks its first questions before the venue is connected, so none
    /// of its orders counts by what it was before the restart.
    fn new(inbox: Arc<Inbox>, mut parts: Parts) -> Result<Self, Fault> {
        let returning = mem::take(&mut parts.returning);
        let last_recorded = parts.last_recorded.take();
        let mut core = Self::before_the_connection(inbox, parts)?;
        for account in returning {
            core.take_back(account)?;
        }
        let now = core.now();
        core.goes_through(vec![core.world.link.state()], now)?;
        core.venue.connect(last_recorded.as_ref());
        Ok(core)
    }

    /// Records where the connection to the venue stands. The money is asked for when everything has
    /// been compared: a report of it counts with the executions that are booked by then.
    fn goes_through(&mut self, states: Vec<VenueState>, at: Now) -> Result<(), Fault> {
        for state in states {
            let venue = self.world.venue;
            let event_id = EventId::draw(&mut *self.ids, at.ts_ns)?;
            let record = Record {
                event_id,
                stream: Stream::System,
                ts_ns: at.ts_ns,
                mono_ns: at.mono_ns,
                causation_id: None,
                correlation_id: None,
                idempotency_key: IdempotencyKey::of(event_id.as_bytes()),
                event: Event::VenueStateChanged(VenueStateChanged { venue, state }),
            };
            let records = vec![record];
            self.keep(
                Step {
                    records,
                    ..Step::default()
                },
                None,
            );
            if state == VenueState::Ready {
                self.asks_for_the_money();
            }
        }
        Ok(())
    }

    fn asks_for_the_money(&mut self) {
        for seat in &self.seats {
            let account = seat.account().named().clone();
            self.venue.ask(VenueQuery::AccountSummary(account));
        }
    }

    fn take_back(&mut self, Returning { restored, capital }: Returning) -> Result<(), Fault> {
        let Now { ts_ns, mono_ns } = self.now();
        self.begun = mono_ns;
        for entry in restored.without_a_timeout() {
            tracing::error!(
                "the entry {entry:?} is cancelled: the version of its strategy cannot be read, so \
                 nobody knows how long it may wait"
            );
        }
        let records = (self.can_record(), self.has_failed);
        let (ids, venue) = (&mut *self.ids, &mut *self.venue);
        let resumed = wired(&self.world, ids, venue, records, |wiring| {
            restored.resume(ts_ns, mono_ns, wiring)
        });
        let (account, step) = resumed?;
        self.failure.stand(account.flattening());
        self.seats.push(match capital {
            None => Seat::new(account, ts_ns),
            Some(capital) => Seat::dry(account, capital, ts_ns),
        });
        self.keep(step, None);
        Ok(())
    }

    fn before_the_connection(inbox: Arc<Inbox>, parts: Parts) -> Result<Self, Fault> {
        let nothing = MarketSnapshot {
            at: parts.clock.ts_ns(),
            instruments: Vec::new(),
            is_day_over: false,
        };
        let mut values = Values::new(parts.settings).ok_or(Fault::NotKnown)?;
        parts.holding.into_iter().for_each(|it| values.hold(it));
        Ok(Self {
            failure: Failure::new(inbox.emergency()),
            inbox,
            next_tick: parts.clock.mono_ns(),
            begun: parts.clock.mono_ns(),
            traces: Traces::default(),
            named: Named::default(),
            observes_at: parts.clock.mono_ns(),
            tokens: Tokens::default(),
            clock: parts.clock,
            ids: parts.ids,
            durable_seq: parts.journal.durable_seq(),
            taken_seq: parts.journal.durable_seq(),
            journal: parts.journal,
            world: World {
                modes: parts.modes,
                in_force: parts.in_force,
                registry: parts.registry,
                values,
                capabilities: parts.venue.capabilities().clone(),
                venue: parts.venue_id,
                stands_for: parts.stands_for,
                link: Link::connecting(),
                agrees: parts.agrees,
                plan: parts.plan,
                market: Arc::new(nothing),
                shown: HashMap::new(),
            },
            venue: parts.venue,
            seats: parts.seats,
            unwritten: VecDeque::new(),
            waiting: VecDeque::new(),
            counted: None,
            losses: Vec::new(),
            capitals: Vec::new(),
            has_failed: false,
        })
    }

    fn work(mut self, mut end: End) {
        while !self.inbox.is_to_end() {
            match self.lap() {
                Ok(true) => {}
                // The time only wakes it. What is due is read from the clock.
                Ok(false) => self.inbox.wait(TICK),
                Err(fault) => {
                    tracing::error!("the trading core ends: {fault:?}");
                    return;
                }
            }
        }
        end.is_wanted = true;
    }

    /// Every kind of work once. `false`: there was none.
    fn lap(&mut self) -> Result<bool, Fault> {
        let mut left = EVENTS;
        let mut is_read = self.hear(&mut left)?;
        let mut has_worked = left < EVENTS;

        if let Some(answer) = self.inbox.answer() {
            self.answered(answer)?;
            has_worked = true;
        }
        has_worked |= self.hear_of_the_file()?;
        has_worked |= self.release(is_read)?;
        self.append();

        for _ in 0..WAITING {
            is_read = self.hear(&mut left)?;
            let Some(request) = self.inbox.request() else {
                break;
            };
            self.do_request(request, is_read)?;
            has_worked = true;
        }

        is_read = is_read && self.hear(&mut left)?;
        // While an item waits for room, the Decision could not be written in its place.
        let kept_by = match (is_read, self.unwritten.is_empty()) {
            (false, _) => Some("the venue"),
            (true, false) => Some("the journal"),
            (true, true) => None,
        };
        if let Some(planned) = self.inbox.planned(kept_by) {
            self.do_planned(planned)?;
            has_worked = true;
        }
        has_worked |= self.end_entries()?;

        self.hear(&mut left)?;
        has_worked |= self.see_the_market()?;

        self.hear(&mut left)?;
        has_worked |= self.end_entries()?;
        let now = self.clock.mono_ns();
        if self.next_tick.0 <= now.0 {
            let step = i64::try_from(TICK.as_nanos()).unwrap_or(i64::MAX);
            self.next_tick = MonoNs(now.0.saturating_add(step));
            self.every(self.now(), || What::Tick)?;
        }
        self.hand_over();
        self.append();
        self.tell_the_pages();
        // Last, so that it hears of everything that this lap has decided.
        if let Some(answer) = self.inbox.stop_asks() {
            let _ = answer.send(self.at_stop());
        }
        self.name_the_exits();
        self.observe(now);
        Ok(has_worked || left < EVENTS)
    }

    /// No record says what an exit waits for, so the core leaves it for the alerts (17 §1). It waits
    /// for nobody who reads it.
    fn name_the_exits(&mut self) {
        let accounts = self.seats.iter().map(Seat::account);
        let exits: Vec<_> = accounts.flat_map(Account::open_exits).collect();
        if exits != self.named.exits {
            self.named.exits = exits;
            self.inbox.names(self.named.clone());
        }
    }

    /// For the invariants of 20, once a second. It changes nothing here, whatever it finds.
    fn observe(&mut self, now: MonoNs) {
        if now.0 < self.observes_at.0 {
            return;
        }
        self.observes_at = MonoNs(now.0.saturating_add(OBSERVES));
        let accounts = self.seats.iter().map(Seat::account);
        let kept_open = accounts.flat_map(Account::not_flat);
        let late_fills = kept_open.filter(|it| matches!(it.why, Why::LateFill(_)));
        let late_fills = u64::try_from(late_fills.count()).unwrap_or(u64::MAX);
        let cap = self.world.in_force.now().settings().risk_capital_cap;
        let over = self.world.lend(Action::AutomatedEntry, |sources| {
            RiskAuthority.over_capital(cap, &self.seats, sources)
        });
        let none = Money::from_micros(0, CurrencyCode::Usd);
        let over_capital = over.map_or(Some(none), |over| over.by);
        self.inbox.observes(Observed {
            at: now,
            late_fills,
            over_capital,
        });
    }

    /// Wants each entry dead that may stay no longer. It is asked in each lap and not only at a
    /// change, so none is missed. `false`: there was none.
    fn end_entries(&mut self) -> Result<bool, Fault> {
        // Without a record no cancel could leave.
        if self.has_failed && !self.can_record() {
            return Ok(false);
        }
        // First the reasons that last longer than a stop, which the owner can take back.
        let has_ended = self.end_forbidden()?;
        Ok(self.end_for_the_stop()? || has_ended)
    }

    /// While the planned stop runs no entry stays at a venue (T-FSM-100). One that has not left is
    /// withdrawn at its release, because the modes permit no entry.
    fn end_for_the_stop(&mut self) -> Result<bool, Fault> {
        if !self.world.modes.is_stopping() {
            return Ok(false);
        }
        let mut entries = Vec::new();
        for account in self.seats.iter().map(Seat::account) {
            let of_account = account.entries_to_end().into_iter();
            entries.extend(of_account.map(|order_id| (account.named().clone(), order_id)));
        }
        for (account, order_id) in &entries {
            let cause = CancelCause::PlatformStopping;
            let order_id = *order_id;
            let step = self.step(account, What::Cancel { order_id, cause }, None)?;
            self.keep(step, None);
        }
        Ok(!entries.is_empty())
    }

    fn at_stop(&self) -> OpenAtStop {
        let mut open = AtStop::default();
        for account in self.seats.iter().map(Seat::account) {
            open.add(account.at_stop(self.clock.ts_ns()));
        }
        let link = &self.world.link;
        let is_ready = link.is_known_at_stop();
        OpenAtStop {
            open,
            venues_not_ready: (!is_ready)
                .then_some(self.world.venue)
                .into_iter()
                .collect(),
            is_comparing: link.is_connected() && !is_ready,
            has_unwritten: !self.unwritten.is_empty()
                || !self.waiting.is_empty()
                || self.failure.waits(),
        }
    }

    /// Takes what the venue says, as long as this lap may. `true`: it has said everything.
    fn hear(&mut self, left: &mut usize) -> Result<bool, Fault> {
        while *left > 0 {
            let Some(event) = self.venue.next_event() else {
                return Ok(true);
            };
            *left -= 1;
            self.heard(event)?;
        }
        Ok(false)
    }

    /// By the time of its receipt, also when the core comes to it later: a report of its money that
    /// came in after a correction has to count as later than that.
    fn heard(&mut self, event: VenueEvent) -> Result<(), Fault> {
        let VenueEvent {
            ts_ns,
            mono_ns,
            mut report,
        } = event;
        let received = Now { ts_ns, mono_ns };
        if let VenueReport::Executions {
            account,
            executions,
            ..
        } = &mut report
        {
            executions.retain(|execution| is_of(account, execution));
        }
        match &report {
            VenueReport::Connection { venue, change } if *venue == self.world.venue => {
                let states = self.world.link.hears(change);
                self.goes_through(states, received)?;
            }
            VenueReport::AccountSummary(summary) => {
                let (world, seats) = (&self.world, &mut self.seats);
                world.lend(Action::AutomatedEntry, |sources| {
                    RiskAuthority.hears(summary.clone(), received, seats, sources);
                });
            }
            _ => {}
        }
        let Some(account) = named_in(&report).cloned() else {
            return self.every(received, || What::Report(Box::new(report.clone())));
        };
        // Any other account would keep the fill as one of its own whose order it does not know.
        let mut seats = self.seats.iter();
        if seats.any(|seat| *seat.account().named() == account) {
            self.tell(received, &account, What::Report(Box::new(report)))?;
            // Its answer can be the last one that the connection waited for.
            return self.goes_on(received);
        }
        tracing::error!("a report of {account:?} is about no account of this engine");
        self.names_a_stranger(account);
        Ok(())
    }

    /// A report on an account that the core does not have counts nowhere, and the owner hears of it.
    fn names_a_stranger(&mut self, account: AccountRef) {
        if !self.named.strangers.contains(&account) {
            self.named.strangers.push(account);
            self.inbox.names(self.named.clone());
        }
    }

    /// Gives the same to every account.
    fn every(&mut self, at: Now, what: impl Fn() -> What) -> Result<(), Fault> {
        let seats = self.seats.iter();
        let accounts: Vec<_> = seats.map(|it| it.account().named().clone()).collect();
        let mut accounts = accounts.iter();
        accounts.try_for_each(|account| self.tell(at, account, what()))?;
        self.goes_on(at)
    }

    fn tell(&mut self, at: Now, account: &AccountRef, what: What) -> Result<(), Fault> {
        let step = self.step_at(at, account, what, None)?;
        let mut filled: Vec<_> = step.records.iter().filter_map(filled_in).collect();
        filled.dedup();
        let is_corrected = |it: &Record| matches!(it.event, Event::ExecutionCorrected(_));
        let is_corrected = step.records.iter().any(is_corrected);
        self.keep(step, None);
        if is_corrected {
            self.asks_for_the_money();
        }
        let mut filled = filled.iter();
        filled.try_for_each(|contract| self.show_again(account, contract))
    }

    /// Moves the connection as far as all accounts of the venue are.
    fn goes_on(&mut self, at: Now) -> Result<(), Fault> {
        let own = self.seats.iter().map(Seat::account);
        let own: Vec<_> = own
            .filter(|it| it.named().venue() == self.world.venue)
            .collect();
        let states = self.world.link.follows(&own);
        self.goes_through(states, at)
    }

    /// An account keeps no price of a contract that it does not hold. So after a fill it gets the
    /// newest one once more, or it would judge nothing until the next one comes.
    fn show_again(&mut self, account: &AccountRef, contract: &ContractId) -> Result<(), Fault> {
        let Some((state, _)) = self.world.shown.get(contract) else {
            return Ok(());
        };
        let quote = quote_of(state);
        let step = self.step(account, quote, None)?;
        self.keep(step, None);
        Ok(())
    }

    fn answered(&mut self, answer: Answer) -> Result<(), Fault> {
        match answer {
            Answer::Durable(seq) => {
                self.durable_seq = self.durable_seq.max(seq);
                self.failure.is_durable(self.durable_seq);
                let now = self.clock.mono_ns();
                for held in &self.waiting {
                    if let Some(order_id) = held.creates.filter(|_| held.is_durable(seq)) {
                        self.traces.passes(order_id, Stage::JournalCommitted, now);
                    }
                }
                Ok(())
            }
            Answer::Failed { durable_seq, error } => {
                self.durable_seq = self.durable_seq.max(durable_seq);
                self.failure.is_durable(self.durable_seq);
                self.journal_failed(&error);
                Ok(())
            }
        }
    }

    fn do_request(&mut self, request: Request, is_read: bool) -> Result<(), Fault> {
        match request {
            Request::Cancel {
                command,
                order_id,
                cause,
                answer,
            } => {
                let done = self.cancel(command, order_id, cause)?;
                // Whoever has asked can have gone.
                let _ = answer.send(done);
            }
            Request::Owner {
                command,
                word,
                answer,
            } => {
                let done = self.owner_says(command, word)?;
                let _ = answer.send(done);
            }
            Request::LeftOut { at, answer } => {
                let _ = answer.send(self.left_out_at(at));
            }
            Request::Check { order, answer } => {
                let _ = answer.send(self.check(&order, is_read)?);
            }
            Request::Place {
                command,
                order,
                consent,
                answer,
            } => {
                let done = self.place(command, &order, consent, is_read)?;
                let _ = answer.send(done);
            }
            Request::Modify {
                command,
                order_id,
                terms,
                answer,
            } => {
                let done = self.modify(command, order_id, terms, is_read)?;
                let _ = answer.send(done);
            }
            Request::CancelAll { command, answer } => {
                let _ = answer.send(self.cancel_all(command)?);
            }
            Request::Open(answer) => {
                let _ = answer.send(self.open());
            }
            Request::Resume(record, answer) => {
                self.failure.resumes(record, answer, does_not_commit());
            }
        }
        Ok(())
    }

    fn cancel(
        &mut self,
        command: OwnerCommand,
        order_id: OrderId,
        cause: CancelCause,
    ) -> Result<Result<(), Refusal>, Fault> {
        if self.has_failed && !self.can_record() {
            // The cancel could not leave, and the owner has to know that.
            return Ok(Err(Refusal::Because(halted())));
        }
        let mut seats = self.seats.iter();
        let seat = seats.find(|seat| seat.account().order(order_id).is_some());
        let Some(account) = seat.map(|seat| seat.account().named().clone()) else {
            return Ok(Err(Refusal::NoOpenOrder(order_id)));
        };
        let what = What::Cancel { order_id, cause };
        let mut step = self.step(&account, what, Some(command))?;
        let refused = step.refused.take();
        self.keep(step, None);
        Ok(refused.map_or(Ok(()), Err))
    }

    /// Every entry may not fill any more while the kill switch is engaged (16 §4), and that of a
    /// strategy which the plan does not run never (12 §9.5). The account keeps the wish until the
    /// order has ended, and sends one cancel at a time (08 §Order, "A wanted cancel").
    fn end_forbidden(&mut self) -> Result<bool, Fault> {
        let mut doomed = Vec::new();
        for account in self.seats.iter().map(Seat::account) {
            for (order_id, strategy) in account.entries() {
                let cause = if self.world.modes.mode().kill_switch {
                    CancelCause::KillSwitch
                } else if strategy.is_some_and(|id| !self.world.runs(id)) {
                    CancelCause::StrategyNotActive
                } else {
                    continue;
                };
                doomed.push((account.named().clone(), order_id, cause));
            }
        }
        let has_any = !doomed.is_empty();
        for (account, order_id, cause) in doomed {
            let step = self.step(&account, What::Cancel { order_id, cause }, None)?;
            self.keep(step, None);
        }
        Ok(has_any)
    }

    /// Everything is listed that is open or can become so, from the first record of an order on.
    fn open(&self) -> Vec<SeenVenue> {
        let venues = [VenueId::Ibkr, VenueId::Tastytrade, VenueId::Sim];
        let venues = venues.map(|venue| {
            let seats = self.seats.iter().map(Seat::account);
            let own: Vec<_> = seats.filter(|it| it.named().venue() == venue).collect();
            let agrees = |it: &&Account| self.world.is_ready(it.named()) && !it.has_differences();
            let agrees = own.iter().all(agrees);
            let open = own.iter().map(|account| {
                let open = account.not_flat().into_iter();
                Some(open.map(|it| it.underlying).collect())
            });
            SeenVenue {
                venue,
                is_used: venue == self.world.venue,
                agrees: self.world.link.is_connected() && agrees,
                accounts: open.collect(),
            }
        });
        venues.into()
    }

    fn do_planned(&mut self, planned: Planned) -> Result<(), Fault> {
        match planned {
            Planned::Plan(plan, taken) => {
                self.world.plan = plan;
                let _ = taken.send(());
            }
            // Its Decision could not be written. The sender hears that there is none.
            Planned::Offer(..) | Planned::Ended(_) if self.has_failed => {}
            Planned::Ended(decision) => {
                let mut step = Step::default();
                step.records.push(self.record_of(&decision, self.now())?);
                self.keep(step, None);
            }
            Planned::Offer(offer, kept_by, answer) => {
                let decision = self.judge(*offer, kept_by)?;
                let _ = answer.send(decision);
            }
        }
        Ok(())
    }

    fn see_the_market(&mut self) -> Result<bool, Fault> {
        let (market, quotes) = self.inbox.news();
        let has_news = market.is_some() || !quotes.is_empty();
        let now = self.now();
        if let Some(market) = market {
            let states = market.instruments.iter();
            for chain in states.filter_map(|state| state.chain.as_ref().ok()) {
                let (series, venue) = (&chain.series, self.world.stands_for);
                if let Some(fees) = self.world.registry.fees(series.underlying, venue) {
                    self.venue.list(series, fees);
                }
                for state in &chain.contracts {
                    self.show(state, now)?;
                }
            }
            self.disqualify_what_left(&market);
            if market.is_day_over && !self.world.market.is_day_over {
                self.settle_the_day(&market);
            }
            self.world.market = market;
        }
        for state in &quotes {
            self.show(state, now)?;
        }
        Ok(has_news)
    }

    /// The simulator fills on the last quote that it was shown, and nobody confirms the quote of a
    /// contract that is in no chain any more. So it hears that this one is not qualified (33 §2). The
    /// account does not: an exit goes by the last quote with its own age (11 §3a).
    fn disqualify_what_left(&mut self, market: &MarketSnapshot) {
        let chains = market.instruments.iter().flat_map(|it| &it.chain);
        let states = chains.flat_map(|chain| &chain.contracts);
        let listed: HashSet<_> = states.map(|state| &state.contract).collect();
        for (contract, (state, _)) in &mut self.world.shown {
            if state.qualified.is_ok() && !listed.contains(contract) {
                Arc::make_mut(state).qualified = Err(Unqualified::Unconfirmed);
                self.venue.show(state);
            }
        }
    }

    /// The data of a played day have ended, so the simulator settles what is held over its expiry
    /// (09 §5a). Without a price nothing is made up, and the trade stays in
    /// `EXPIRY_PENDING_SETTLEMENT`.
    fn settle_the_day(&mut self, market: &MarketSnapshot) {
        for series in self.venue.to_settle() {
            match closing_value(&series, market) {
                Ok(price) => self.venue.settle(&series, price),
                Err(why) => tracing::warn!(
                    "what is held of {} {} waits for its settlement: {why}",
                    series.class,
                    series.expiry
                ),
            }
        }
    }

    /// The simulator first, so that a fill is on its way before a rule judges the same price. No
    /// market data have a mark of the broker yet, so the rules of an exit go by the bid.
    ///
    /// A state that is handed over again is only confirmed: nothing has changed, and what the
    /// simulator may fill of a size is not offered twice (33 §2).
    fn show(&mut self, state: &Arc<OptionState>, now: Now) -> Result<(), Fault> {
        if let Some((last, taken)) = self.world.shown.get_mut(&state.contract)
            && Arc::ptr_eq(last, state)
        {
            *taken = now;
            return Ok(());
        }
        self.venue.show(state);
        let shown = (Arc::clone(state), now);
        self.world.shown.insert(state.contract.clone(), shown);
        self.every(self.now(), || quote_of(state))
    }

    fn now(&self) -> Now {
        Now {
            ts_ns: self.clock.ts_ns(),
            mono_ns: self.clock.mono_ns(),
        }
    }

    fn step(
        &mut self,
        account: &AccountRef,
        what: What,
        command: Option<OwnerCommand>,
    ) -> Result<Step, Fault> {
        self.step_at(self.now(), account, what, command)
    }

    /// The one way to an account of the core.
    fn step_at(
        &mut self,
        Now { ts_ns, mono_ns }: Now,
        account: &AccountRef,
        what: What,
        command: Option<OwnerCommand>,
    ) -> Result<Step, Fault> {
        let input = Input {
            ts_ns,
            mono_ns,
            command,
            what,
        };
        let mut seats = self.seats.iter();
        let at = seats.position(|seat| seat.account().named() == account);
        let at = at.ok_or(Fault::NotKnown)?;
        let seat = self.seats.remove(at);
        self.begun = self.clock.mono_ns();
        let records = (self.can_record(), self.has_failed);
        let (ids, venue) = (&mut *self.ids, &mut *self.venue);
        let stepped = wired(&self.world, ids, venue, records, |wiring| {
            seat.step(input, wiring)
        });
        let (seat, step) = stepped?;
        self.seats.insert(at, seat);
        Ok(step)
    }

    /// Whether a record that is made now goes at once into the journal, or into the emergency log
    /// when the journal has failed.
    fn can_record(&self) -> bool {
        match self.has_failed {
            true => self.failure.can_record(self.clock.mono_ns()),
            false => self.unwritten.is_empty(),
        }
    }

    /// Takes over what a step has made. Its records are one item of the journal, and what they hold
    /// waits for them.
    fn keep(&mut self, step: Step, mut terms: Option<Box<Terms>>) {
        let Step {
            records,
            queries,
            refused,
            ..
        } = step;
        // A question changes nothing at the venue, so it needs no record.
        for query in queries {
            self.venue.ask(query);
        }
        if matches!(refused, Some(Refusal::Unbalanced(_))) {
            self.world.modes.halt(HaltCause::LedgerUnbalancedEntries);
        }
        self.failure.sees(&records);
        if self.has_failed && !self.failure.commits() {
            return self.keep_without_the_journal(records, &mut terms);
        }
        if records.is_empty() {
            return;
        }
        let made = Made {
            records: &records,
            begun: self.begun,
            now: self.clock.mono_ns(),
        };
        let accounts = || self.seats.iter().map(Seat::account);
        let bound = |order_id| accounts().find_map(|account| account.bound_source(order_id));
        for trace in self.traces.follow(made, bound) {
            self.inbox.traced(trace);
        }
        let held = records.iter().filter_map(|it| Held::of(it, &mut terms));
        self.waiting.extend(held);
        self.unwritten.push_back(records);
        self.hand_over();
    }

    /// Hands the items over in the order in which they were made. When there is no room the rest
    /// waits here, and it has no `seq` yet, so nothing of it can leave.
    fn hand_over(&mut self) {
        while let Some(item) = self.unwritten.front() {
            // A failure comes as an answer of the journal too, and is dealt with there. After a
            // shutdown none comes. So the journal is shut down only when the core has ended.
            let Ok(seqs) = self.journal.hand_over(item.clone()) else {
                return;
            };
            let last = seqs.end.saturating_sub(1);
            self.taken_seq = last.max(self.taken_seq);
            for (seq, record) in seqs.zip(item) {
                let mut waiting = self.waiting.iter_mut();
                if let Some(held) = waiting.find(|held| held.record == record.event_id) {
                    held.place = Place::Journal(seq);
                }
            }
            if let Some(item) = self.unwritten.pop_front() {
                self.failure.handed_over(last, item);
            }
        }
    }
}

impl World {
    /// Whether the venue of the account takes entries (T-FSM-081).
    fn is_ready(&self, account: &AccountRef) -> bool {
        if account.venue() == self.venue {
            self.link.is_ready()
        } else {
            self.agrees.contains(account)
        }
    }

    fn plan_epoch(&self) -> u64 {
        self.plan.activated().map_or(0, |plan| plan.plan_epoch)
    }

    /// Whether the plan runs any version of this strategy.
    fn runs(&self, strategy: &StrategyId) -> bool {
        let id = DefinitionId::Strategy(strategy.clone());
        let plan = self.plan.activated().into_iter();
        let mut members = plan.flat_map(|plan| &plan.members);
        members.any(|own| own.id == id && !own.paused)
    }

    fn series(&self, id: &ContractId, version: NonZeroU32) -> Result<OptionSeries, Reason> {
        let (class, expiry) = (id.class(), id.expiry());
        let series = self
            .registry
            .series_version(id.underlying(), class, expiry, version);
        series.map_err(|refusal| refusal.reason())
    }

    fn fees(&self, venue: VenueId, underlying: UnderlyingId) -> Option<FeeSchedule> {
        let venue = match venue {
            VenueId::Sim => self.stands_for,
            own => own,
        };
        self.registry.fees(underlying, venue).cloned()
    }

    /// What one of these would bring now (13 §4). No broker names a price of its own yet.
    fn price(&self, holding: &Holding) -> Option<Px> {
        match holding {
            Holding::Contract(contract) => {
                let (state, _) = self.shown.get(contract)?;
                state.quote.bid.map(|side| side.value.price)
            }
            Holding::DeliveredStock(underlying) => {
                let mut states = self.market.instruments.iter();
                let state = states.find(|it| it.instrument == (*underlying).into())?;
                state.last.map(|last| last.value.price)
            }
        }
    }

    /// The session of the options on this underlying, or between which ones they are. They trade in
    /// its regular one.
    fn session(&self, underlying: UnderlyingId, now: TsNs) -> Result<SessionDate, Closed> {
        let id = InstrumentId::from(underlying);
        let next = self.registry.session(id, now).ok();
        if let Some(session) = next.filter(|session| session.regular.open.0 <= now.0) {
            return Ok(session.date);
        }
        let mut sessions = self.registry.sessions(id);
        let ended = sessions.rfind(|session| session.regular.close.0 <= now.0);
        Err(Closed {
            ended: ended.map(|session| session.date),
            next_open: next.map(|session| format!("{} {}", session.date, session.zone)),
        })
    }

    /// For how long those options could be traded between two moments. `None` when the calendar does
    /// not have all of it.
    fn market_time(&self, underlying: UnderlyingId, from: TsNs, to: TsNs) -> Option<Duration> {
        let id = InstrumentId::from(underlying);
        for moment in [from, to] {
            self.registry.session(id, moment).ok()?;
        }
        let hours = self.registry.sessions(id).map(|session| session.regular);
        let open = hours.map(|it| (to.0.min(it.close.0) - from.0.max(it.open.0)).max(0));
        let open = u64::try_from(open.sum::<i64>()).ok()?;
        Some(Duration::from_nanos(open))
    }

    /// What a judgement of this kind of entry borrows.
    fn lend<T>(&self, action: Action, act: impl FnOnce(&Sources) -> T) -> T {
        let blocked = self.modes.permits(action).err();
        act(&Sources {
            in_force: &|venue, underlying| {
                let config = self.in_force.for_entry(venue, underlying)?;
                Some(config.settings().clone())
            },
            series: &|id, version| self.series(id, version),
            fees: &|account, underlying| self.fees(account.venue(), underlying),
            price: &|_, holding| self.price(holding),
            // The market zone of SPY is New York, and it has a date at night too.
            day: &|at| registry::date(self.registry.zone(InstrumentId::Spy), at),
            nbbo: &|contract| {
                let (state, _) = self.shown.get(contract)?;
                let (bid, ask) = state.quote.bid.zip(state.quote.ask)?;
                Some((bid.value.price, ask.value.price))
            },
            blocked: &|_, _| blocked.clone(),
            is_reconciling: &|account| {
                let is_own = account.venue() == self.venue;
                !(is_own && self.link.is_compared() || self.agrees.contains(account))
            },
        })
    }
}

fn wired<T>(
    world: &World,
    ids: &mut dyn IdSource,
    venue: &mut dyn Venue,
    (can_record, only_less_risk): (bool, bool),
    act: impl FnOnce(&mut Wiring) -> T,
) -> T {
    act(&mut Wiring {
        ids,
        identify: &mut |order_id| venue.identify(order_id),
        series: &|id, version| world.series(id, version),
        fees: &|underlying| world.fees(world.venue, underlying),
        // The market data have no official close yet.
        official_close: &|_, _| None,
        session: &|underlying, now| world.session(underlying, now),
        capabilities: &world.capabilities,
        // `trade.cancel_entry_remainder_on_flat` is not in the manifest yet.
        cancels_remainder: &|_| false,
        ladder: &|version| world.values.ladder(version),
        shield: &|version, shield| world.values.shield(version, shield),
        market_time: &|underlying, from, to| world.market_time(underlying, from, to),
        liquidation_offset: &|version| world.values.liquidation_offset(version),
        holds_to_settlement: &|strategy| world.values.holds(strategy),
        can_record,
        only_less_risk,
        waits: WAITS,
    })
}

/// The settlement price of a series on a played day that is over: the last value of its index, if
/// that is from the settlement time or later. Otherwise why there is none.
fn closing_value(series: &OptionSeries, market: &MarketSnapshot) -> Result<Px, &'static str> {
    if series.deliverable != Deliverable::Cash {
        return Err(
            "it is settled in shares at the official close, and the last trade of a played day is \
             not that",
        );
    }
    if series.settlement != Settlement::Pm {
        return Err("it settles by the opening prices, and a played day does not have that value");
    }
    let mut states = market.instruments.iter();
    let state = states.find(|it| it.instrument == series.underlying.into());
    let last = state.and_then(|state| state.last);
    let last = last.filter(|last| {
        let at = last.source_ts.unwrap_or(last.recv_ts);
        series.times.settlement().0 <= at.0
    });
    let last = last.ok_or("the played day has no value of its index from after the close")?;
    Ok(last.value.price)
}

/// Whether it is good enough for an entry is not asked here: a stop goes by the bid and its age (13
/// §4).
fn quote_of(state: &OptionState) -> What {
    What::Quote {
        contract: state.contract.clone(),
        quote: state.quote,
    }
}

/// The one account whose orders, fills or positions a report tells. `None`: it is about the venue, or
/// about money, which the RiskAuthority hears for every seat that has this capital.
const fn named_in(report: &VenueReport) -> Option<&AccountRef> {
    match report {
        VenueReport::Connection { .. } | VenueReport::AccountSummary(_) => None,
        VenueReport::Order(report) => Some(&report.account),
        VenueReport::Execution(report) => Some(report.key.account()),
        VenueReport::Fees(report) => Some(report.key.account()),
        VenueReport::Expiry(report) => Some(report.key.account()),
        VenueReport::Positions { account, .. }
        | VenueReport::Orders { account, .. }
        | VenueReport::Executions { account, .. } => Some(account),
    }
}

/// Whether an execution belongs in the history of this account. One that names another would be booked
/// here, as one whose order is not known.
fn is_of(account: &AccountRef, execution: &ExecutionReport) -> bool {
    let named = execution.key.account();
    if named != account {
        tracing::error!(
            "the history of {account:?} has an execution of {named:?}, and it is left out"
        );
    }
    named == account
}

/// The contract in which this record books something.
fn filled_in(record: &Record) -> Option<ContractId> {
    let (Event::ExecutionConfirmed(now)
    | Event::ExecutionCorrected(ExecutionCorrected { now, .. })) = &record.event
    else {
        return None;
    };
    match &now.fact {
        BrokerFact::Fill { execution, .. } | BrokerFact::Unmatched(execution) => {
            match execution.contract.holding.as_ref()? {
                Holding::Contract(contract) => Some(contract.clone()),
                Holding::DeliveredStock(_) => None,
            }
        }
        BrokerFact::Expiry { .. } => None,
    }
}

fn halted() -> Reason {
    let cause = EvidenceValue::Text(HaltCause::JournalAppendFailures.to_string());
    Reason::new(ReasonCode::HaltedResumeRequired, [("halt_reason", cause)])
}
