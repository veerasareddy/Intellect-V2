//! A trading core whose laps the test makes itself. The journal and the simulated broker are the real
//! ones. The word of the journal goes through the hands of the test, so the test says when a record
//! counts as durable.

use super::super::*;
use crate::config_authority::EffectiveConfig;
use crate::mode_controller::Action;
use crate::mode_controller::blocks::Disk;
use crate::owner::session::SharedSession;
use adapters::sim::{Act, SimSettings};
use api::envelope::CommandEnvelope;
use intellect_core::definition::DefinitionVersion;
use intellect_core::enums::{Book, Environment, FeedQuality, Shield, Side, WealthPlan};
use intellect_core::event::{DefinitionId, Event, OrderCreated, PlanActivated, PlanMember};
use intellect_core::id::{
    CommandId, ConfigVersion, DecisionId, IdempotencyKey, PayloadHash, SeededIds,
};
use intellect_core::market_types::{
    Chain, FeedEpoch, Greeks, HistoryState, InstrumentState, LastPrice, OptionFigures, Quote,
    QuoteSide, Timed, Unqualified,
};
use intellect_core::num::{CurrencyCode, Money, Pct, Qty};
use intellect_core::rule::TimeFrame;
use intellect_core::scope::ExecKey;
use intellect_core::signal_types::{
    ConfigReceipt, Decision, EntryBasis, OrderPrice, Outcome, ScannerRef, Signal, SignalOn,
    StrategyRef,
};
use intellect_core::time::VirtualClock;
use intellect_core::trading_types::{
    AccountSummary, ConnectionChange, DurableCommand, NativeOrderIdentity, OrderClass, OrderLookup,
    OrderReport, OrderState, ReplaceMode, VenueCommand,
};
use market::registry::clock_time;
use serde_json::{Value, from_value, json};
use std::cell::Cell;
use std::fs;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, MutexGuard};
use storage::journal::CHECKPOINT_THRESHOLD;
use storage::paths::DataDir;
use storage::read::Reader;
use trading::account::{Account, Order};
use trading::risk::intent::PlanStep;
use trading::signal::confirm::ConfirmRules;
use trading::signal::decision::{Arrival, Strategy, heard};
use trading::signal::eval::{Catalogue, GateRules, Preset, RuleGate};
use trading::signal::scan::{Memory, OnlyIfRules, TradeWindows};
use trading::signal::select::{EntryRules, ExitRules, StrikeRules, Targets};

/// 2027-03-10, 10:30 in New York.
const NOW: i64 = 1_804_692_600_000_000_000;
/// It only turns a test that waits for ever into one that fails.
pub const LIMIT: Duration = Duration::from_secs(60);
pub const CALL: &str = "SPXW:SPX:20270310:5900:C";
pub const OTHER: &str = "SPXW:SPX:20270310:5910:C";
/// Both calls, each with its bid and its ask.
pub const MARKET: [(&str, &str, &str); 2] = [(CALL, "3.70", "3.80"), (OTHER, "3.70", "3.80")];
pub const OWN: &str = "own_strategy";
const SCANNER: &str = "own_spx";

pub fn px(text: &str) -> Px {
    text.parse().unwrap()
}

fn pct(text: &str) -> Pct {
    text.parse().unwrap()
}

pub fn simulated(number: &str) -> AccountRef {
    AccountRef::new(VenueId::Sim, Environment::Paper, number).unwrap()
}

/// Breaks the run off when nobody says in time that the test is over. A lap that takes a lock twice
/// waits for ever in the thread of the test itself, so the test could not say that it hangs.
fn at_most(limit: Duration) -> Sender<()> {
    let (over, is_over) = channel();
    let test = thread::current().name().unwrap_or_default().to_owned();
    thread::spawn(move || {
        if is_over.recv_timeout(limit).is_err() {
            eprintln!("{test} hangs: it is not over after {limit:?}");
            std::process::exit(101);
        }
    });
    over
}

/// A fresh folder under the system's temporary folder, removed at the end of the test, and the way
/// to say that the test is over.
pub struct Temp(pub DataDir, Sender<()>);

impl Temp {
    pub fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let name = format!("intellect-core-{}-{next}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        Self(DataDir::open(Some(&dir)).unwrap(), at_most(5 * LIMIT))
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = self.1.send(());
        let _ = fs::remove_dir_all(self.0.path());
    }
}

/// The simulated broker, and what the test wants to see of it or to do to it.
#[derive(Clone)]
pub struct Probe {
    inner: Arc<Mutex<Inner>>,
    capabilities: VenueCapabilities,
}

/// What the tests ask of a command that went to the venue.
#[derive(Debug)]
pub struct Sent {
    pub kind: &'static str,
    pub order: OrderId,
    pub account: AccountRef,
    pub qty: Option<u32>,
    pub price: Option<OrderPrice>,
}

pub struct Inner {
    pub broker: SimBroker,
    /// How many states of a contract it was shown.
    pub shown: usize,
    pub sent: Vec<Sent>,
    /// Called at each command, before the broker gets it.
    pub at_send: Option<Box<dyn FnMut() + Send>>,
    /// The highest order number that the core gave at the connection.
    pub last_recorded: Option<NativeId>,
    /// How many questions it had asked before that.
    pub asked_before: usize,
    pub is_full: bool,
    /// How many times more it says that it has no room.
    pub no_room_for: Cell<u32>,
    /// It always has one more thing to say.
    pub is_endless: bool,
    /// No answer about the positions comes.
    pub names_no_position: bool,
    /// Happens at the broker once it has said everything for the first time.
    pub then: Option<Act>,
    /// How many questions the core has asked.
    pub asked: usize,
    /// How many of them asked for the money.
    pub money_asked: usize,
    pub panics: bool,
    /// Those that the core has heard of, in their order.
    pub executions: Vec<ExecKey>,
    /// What each of them has bought, or has sold with a minus.
    pub traded: BTreeMap<String, i64>,
    /// The last word about each order there.
    pub orders: BTreeMap<String, OrderReport>,
    clock: Arc<VirtualClock>,
}

impl Inner {
    fn hears(&mut self, report: &VenueReport) {
        let (executions, orders) = match report {
            VenueReport::Execution(report) => {
                self.executions.push(report.key.clone());
                (std::slice::from_ref(report), &[][..])
            }
            VenueReport::Executions { executions, .. } => (&executions[..], &[][..]),
            VenueReport::Order(report) => (&[][..], std::slice::from_ref(report)),
            VenueReport::Orders { orders, .. } => (&[][..], &orders[..]),
            _ => return,
        };
        for report in executions {
            let qty = report.qty.get();
            let qty = if report.side == Side::Buy { qty } else { -qty };
            self.traded.insert(format!("{:?}", report.key), qty);
        }
        for report in orders {
            if let Some(id) = report.ids.host_ids.last() {
                self.orders.insert(id.to_string(), report.clone());
            }
        }
    }
}

impl Probe {
    pub fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap()
    }
}

impl ExecutionVenue for Probe {
    fn capabilities(&self) -> &VenueCapabilities {
        &self.capabilities
    }

    fn connect(&mut self, last_recorded: Option<&NativeId>) {
        let mut inner = self.lock();
        inner.last_recorded = last_recorded.cloned();
        inner.asked_before = inner.asked;
        inner.broker.connect(last_recorded);
    }

    fn identify(&mut self, order_id: OrderId) -> Option<NativeOrderIdentity> {
        self.lock().broker.identify(order_id)
    }

    fn send(&mut self, command: DurableCommand) {
        let mut inner = self.lock();
        assert!(!inner.is_full, "nothing is sent into a full queue");
        if let Some(act) = &mut inner.at_send {
            act();
        }
        let (kind, order, terms) = match command.command() {
            VenueCommand::Place { order, terms, .. } => ("place", order, Some(terms)),
            VenueCommand::Cancel { order } => ("cancel", order, None),
            VenueCommand::Replace { order, terms, .. } => ("replace", order, Some(terms)),
        };
        inner.sent.push(Sent {
            kind,
            order: order.order_id,
            account: order.account.clone(),
            qty: terms.map(|terms| terms.qty.get()),
            price: terms.map(|terms| terms.price),
        });
        inner.broker.send(command);
    }

    fn ask(&mut self, query: VenueQuery) {
        let mut inner = self.lock();
        inner.asked += 1;
        inner.money_asked += usize::from(matches!(query, VenueQuery::AccountSummary(_)));
        inner.broker.ask(query);
    }

    fn next_event(&mut self) -> Option<VenueEvent> {
        let mut inner = self.lock();
        assert!(!inner.panics, "the venue breaks");
        let one_more = inner.is_endless.then(|| VenueEvent {
            ts_ns: inner.clock.ts_ns(),
            mono_ns: inner.clock.mono_ns(),
            report: VenueReport::Connection {
                venue: VenueId::Sim,
                change: ConnectionChange::HeartbeatRestored,
            },
        });
        let names_none = inner.names_no_position;
        let mut said = std::iter::from_fn(|| inner.broker.next_event());
        let event = said
            .find(|event| !names_none || !matches!(event.report, VenueReport::Positions { .. }));
        let event = event.or(one_more);
        if let Some(event) = &event {
            inner.hears(&event.report);
        }
        if event.is_none()
            && let Some(act) = inner.then.take()
        {
            inner.broker.act(act).unwrap();
        }
        event
    }
}

impl Venue for Probe {
    fn has_room(&self) -> bool {
        let inner = self.lock();
        let left = inner.no_room_for.get();
        inner.no_room_for.set(left.saturating_sub(1));
        !inner.is_full && left == 0
    }

    fn list(&mut self, series: &OptionSeries, fees: &FeeSchedule) {
        self.lock().broker.list(series.clone(), fees.clone());
    }

    fn show(&mut self, state: &OptionState) {
        let mut inner = self.lock();
        inner.shown += 1;
        inner.broker.quote(state);
    }

    fn to_settle(&self) -> Vec<OptionSeries> {
        self.lock().broker.held()
    }

    fn settle(&mut self, series: &OptionSeries, price: Px) {
        Venue::settle(&mut self.lock().broker, series, price);
    }
}

/// What a core is started from, before it is.
pub struct Setup {
    pub parts: Parts,
    pub to_core: ToCore,
    pub venue: Probe,
    pub clock: Arc<VirtualClock>,
    pub temp: Temp,
}

impl Setup {
    /// One simulator account with a million dollars, and one strategy that runs.
    pub fn new() -> Self {
        let setup = Self::not_ready();
        setup.parts.modes.ready();
        setup
    }

    /// The same before the boot gate has passed.
    pub fn not_ready() -> Self {
        Self::of(ToCore::default(), |_| {})
    }

    /// The journal tells the core by itself, as in the engine.
    pub fn wired() -> Self {
        let to_core = ToCore::default();
        let told = to_core.clone();
        let setup = Self::of(to_core, move |answer| told.answered(answer));
        setup.parts.modes.ready();
        setup
    }

    fn of(to_core: ToCore, tell: impl Fn(Answer) + Send + 'static) -> Self {
        let clock = Self::clock();
        let venue = venue_of(&clock);
        let journal = (tell, |_: &DataDir, _: &JournalWriter, _: &ToCore| ());
        Self::on((Temp::new(), clock, venue), 7, to_core, journal)
    }

    pub fn clock() -> Arc<VirtualClock> {
        Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5)))
    }

    /// In this folder and with this broker, as another run has left them. `seed` is the first one of
    /// the three from which the run draws its ids. `is_open` comes before anything reads the journal.
    pub fn on(
        (temp, clock, venue): (Temp, Arc<VirtualClock>, Probe),
        seed: u64,
        to_core: ToCore,
        (tell, is_open): (
            impl Fn(Answer) + Send + 'static,
            impl FnOnce(&DataDir, &JournalWriter, &ToCore),
        ),
    ) -> Self {
        let journal = JournalWriter::start_telling(&temp.0, CHECKPOINT_THRESHOLD, tell);
        let journal = Arc::new(journal.unwrap());
        is_open(&temp.0, &journal, &to_core);
        let in_force = InForce::shipped();
        let session = SharedSession::new(clock.clone(), in_force.clone());
        session.renew();
        let modes = ModeController::start(
            Reader::open(&temp.0).unwrap(),
            Arc::clone(&journal),
            clock.clone(),
            Box::new(SeededIds::new(seed)),
            session,
            Registry::shipped().unwrap(),
            false,
        );
        let modes = modes.unwrap();
        // The disk has room, unless a test says otherwise.
        modes.disk(Disk::Passes);
        let run = simulated("RUN1");
        let parts = Parts {
            clock: clock.clone(),
            ids: Box::new(SeededIds::new(seed + 1)),
            journal,
            modes,
            in_force,
            registry: Registry::shipped().unwrap(),
            venue: Box::new(venue.clone()),
            venue_id: VenueId::Sim,
            stands_for: VenueId::Ibkr,
            seats: vec![Seat::new(Account::new(run.clone()), TsNs(NOW))],
            returning: Vec::new(),
            settings: BTreeMap::new(),
            holding: Vec::new(),
            last_recorded: None,
            agrees: HashSet::new(),
            plan: Arc::new(plan(1, &[(OWN, false)])),
        };
        Self {
            parts,
            to_core,
            venue,
            clock,
            temp,
        }
    }

    /// The core as it is before its first lap.
    pub fn build(self) -> Bench {
        let modes = self.parts.modes.clone();
        let journal = Arc::clone(&self.parts.journal);
        let core = Core::new(Arc::clone(&self.to_core.0), self.parts).unwrap();
        Bench {
            core,
            to_core: self.to_core,
            venue: self.venue,
            clock: self.clock,
            modes,
            journal,
            offers: SeededIds::new(9),
            temp: self.temp,
        }
    }

    /// The core with its account and its market known.
    pub fn begin(self) -> Bench {
        let mut bench = self.build();
        bench.lap();
        bench.show(&MARKET);
        bench.durable();
        bench
    }
}

pub fn venue_of(clock: &Arc<VirtualClock>) -> Probe {
    let capabilities = VenueCapabilities {
        replace_mode: ReplaceMode::CancelThenPlace,
        lookup: OrderLookup::ByNativeId,
        knows_ended_orders: true,
        day_orders: vec![
            OrderClass::Entry,
            OrderClass::Target,
            OrderClass::StopLadder,
            OrderClass::OwnerExit,
        ],
    };
    let settings = SimSettings {
        account: simulated("RUN1"),
        starting_capital: Money::from_micros(1_000_000_000_000, CurrencyCode::Usd),
        slippage_ticks: 1,
        latency_ms: 0,
        capabilities: capabilities.clone(),
    };
    let inner = Inner {
        broker: SimBroker::new(settings, clock.clone()).unwrap(),
        shown: 0,
        sent: Vec::new(),
        at_send: None,
        last_recorded: None,
        asked_before: 0,
        is_full: false,
        no_room_for: Cell::new(0),
        is_endless: false,
        names_no_position: false,
        then: None,
        asked: 0,
        money_asked: 0,
        panics: false,
        executions: Vec::new(),
        traded: BTreeMap::new(),
        orders: BTreeMap::new(),
        clock: clock.clone(),
    };
    Probe {
        inner: Arc::new(Mutex::new(inner)),
        capabilities,
    }
}

pub struct Bench {
    pub(super) core: Core,
    pub to_core: ToCore,
    pub venue: Probe,
    pub clock: Arc<VirtualClock>,
    pub modes: ModeController,
    pub journal: Arc<JournalWriter>,
    pub offers: SeededIds,
    pub temp: Temp,
}

impl Bench {
    pub fn new() -> Self {
        Setup::new().begin()
    }

    pub fn advance(&self, by: Duration) {
        let by = i64::try_from(by.as_nanos()).unwrap();
        let (ts, mono) = (self.clock.ts_ns(), self.clock.mono_ns());
        self.clock.set(TsNs(ts.0 + by), MonoNs(mono.0 + by));
    }

    pub fn lap(&mut self) -> bool {
        self.core.lap().unwrap()
    }

    /// Everything that was handed over is in the file. The core has not heard of it.
    pub fn written(&self) -> u64 {
        let last = self.journal.hand_over(Vec::new()).unwrap().end - 1;
        self.journal.wait_durable(last).unwrap();
        last
    }

    /// The core hears that everything is durable, and makes a lap.
    pub fn durable(&mut self) {
        let last = self.written();
        self.to_core.answered(Answer::Durable(last));
        self.lap();
    }

    /// Makes laps for as long as somebody waits for an answer of the core.
    pub fn answer<T: Send>(&mut self, ask: impl FnOnce(&ToCore) -> T + Send) -> T {
        let to_core = self.to_core.clone();
        thread::scope(|scope| {
            let asked = scope.spawn(move || ask(&to_core));
            while !asked.is_finished() {
                self.lap();
                thread::yield_now();
            }
            asked.join().unwrap()
        })
    }

    /// Everything that the journal has.
    pub fn records(&self) -> Vec<Record> {
        self.written();
        let reader = Reader::open(&self.temp.0).unwrap();
        let records = reader.records_after(0).unwrap().into_iter();
        records.map(|(_, record)| record).collect()
    }

    /// A snapshot with these contracts and no others, and a lap.
    pub fn show(&mut self, quotes: &[(&str, &str, &str)]) {
        self.to_core
            .market(Arc::new(snapshot(&*self.clock, quotes)));
        self.lap();
    }

    /// One contract has changed, and a lap.
    pub fn quote(&mut self, quote: (&str, &str, &str)) {
        self.to_core.quote(Arc::new(option(quote)));
        self.lap();
    }

    /// What this strategy makes of a signal on this contract now.
    pub fn offer_of(&mut self, strategy: &str, contract: &str) -> Box<Offer> {
        offer_of(&*self.clock, &mut self.offers, strategy, contract)
    }

    pub fn offer(&mut self, contract: &str) -> Box<Offer> {
        self.offer_of(OWN, contract)
    }

    /// What it makes of the signal while this configuration is in force.
    pub fn offer_under(&mut self, config: Arc<EffectiveConfig>) -> Box<Offer> {
        offer_under(config, &*self.clock, &mut self.offers, OWN, CALL)
    }

    /// Proposes it, and makes no lap.
    pub fn hands_over(&self, offer: Box<Offer>) -> Result<Receiver<Box<Decision>>, NotTaken> {
        self.to_core.propose(offer)
    }

    /// Proposes it, and makes the lap in which it is judged.
    pub fn propose(&mut self, contract: &str) -> Decision {
        let offer = self.offer(contract);
        let decided = self.hands_over(offer).unwrap();
        self.lap();
        *decided.try_recv().unwrap()
    }

    /// An entry that is approved, and whose record nobody has called durable yet.
    pub fn approved(&mut self, contract: &str) -> OrderId {
        let decision = self.propose(contract);
        assert_eq!(decision.outcome, Outcome::Approved);
        self.last_order()
    }

    /// An entry that is refused.
    pub fn approved_none(&mut self, contract: &str) {
        let decision = self.propose(contract);
        assert_ne!(decision.outcome, Outcome::Approved);
    }

    /// A report of the money of this account that comes in now.
    pub fn money_of(&self, account: &AccountRef, dollars: i128) -> VenueEvent {
        let money = Money::from_micros(dollars * 1_000_000, CurrencyCode::Usd);
        let report = VenueReport::AccountSummary(AccountSummary {
            account: account.clone(),
            equity: money,
            buying_power: money,
            cash: None,
            day_trades_left: None,
            venue_ts: None,
        });
        self.event(report)
    }

    pub fn event(&self, report: VenueReport) -> VenueEvent {
        VenueEvent {
            ts_ns: self.clock.ts_ns(),
            mono_ns: self.clock.mono_ns(),
            report,
        }
    }

    /// Less money, so that a second entry on the contract of the first one finds its risk free.
    pub fn is_modest(&mut self) {
        let money = self.money_of(&simulated("RUN1"), 300_000);
        self.core.heard(money).unwrap();
    }

    /// An entry that has filled, with the sell that protects it. Nobody has called its record
    /// durable yet.
    pub fn filled(&mut self, contract: &str) -> OrderId {
        let order_id = self.working(contract);
        self.quote((contract, "3.60", "3.70"));
        self.lap();
        assert_eq!(self.state(order_id), Some(OrderState::Filled));
        self.last_order()
    }

    pub fn loses_the_venue(&mut self) {
        self.at_the_venue(Act::ConnectionLost);
        self.lap();
        assert!(!self.core.world.link.is_connected());
    }

    pub fn finds_the_venue(&mut self) {
        self.venue.lock().broker.connect(None);
        self.lap();
        assert!(self.core.world.link.is_connected());
    }

    /// Everything becomes durable as it comes, for so many tenths of a second.
    pub fn goes_on(&mut self, tenths: u32) {
        for _ in 0..tenths {
            self.advance(TICK);
            self.durable();
        }
    }

    pub fn sim(&self) -> SeenVenue {
        let mut venues = self.core.open().into_iter();
        venues.find(|it| it.venue == VenueId::Sim).unwrap()
    }

    /// An entry that works at the venue.
    pub fn working(&mut self, contract: &str) -> OrderId {
        let order_id = self.approved(contract);
        self.durable();
        self.lap();
        assert_eq!(self.state(order_id), Some(OrderState::Acked));
        order_id
    }

    /// The order of the last record that waits.
    pub fn last_order(&self) -> OrderId {
        self.last_created().order_id
    }

    pub fn last_created(&self) -> OrderCreated {
        let held = self.core.waiting.back().unwrap();
        let (_, record) = self.record(held.record.as_bytes()).unwrap();
        match record.event {
            Event::OrderCreated(created) => created,
            other => panic!("{other:?}"),
        }
    }

    /// The record of the journal with the key of this id, when everything is written.
    pub fn record(&self, of: &[u8]) -> Option<(u64, Record)> {
        self.written();
        let reader = Reader::open(&self.temp.0).unwrap();
        reader.record_by_key(&IdempotencyKey::of(of)).unwrap()
    }

    pub fn order(&self, order_id: OrderId) -> Option<&Order> {
        let mut seats = self.core.seats.iter();
        seats.find_map(|seat| seat.account().order(order_id))
    }

    pub fn state(&self, order_id: OrderId) -> Option<OrderState> {
        self.order(order_id).map(Order::state)
    }

    /// What went to the venue so far, each by its kind.
    pub fn sent(&self) -> Vec<&'static str> {
        let inner = self.venue.lock();
        inner.sent.iter().map(|command| command.kind).collect()
    }

    pub fn at_the_venue(&self, act: Act) {
        self.venue.lock().broker.act(act).unwrap();
    }

    pub fn cancel(&mut self, n: u32, order_id: OrderId) -> Result<(), Refusal> {
        let command = owner_command(n);
        self.answer(|core| core.cancel(command, order_id, CancelCause::Owner))
            .unwrap()
    }

    pub fn plan(&mut self, epoch: u64, strategies: &[(&str, bool)]) {
        let plan = Arc::new(plan(epoch, strategies));
        self.answer(|core| core.activate(plan)).unwrap();
    }

    pub fn press(&self, engaged: bool) {
        press(&self.modes, engaged);
    }

    pub fn dry_run(&self, enabled: bool) {
        let body = json!({"environment": Environment::Paper, "enabled": enabled, "confirm": true});
        self.modes.set_dry_run(command(77, body)).unwrap();
    }

    pub fn may_enter(&self) -> Result<(), Reason> {
        self.modes.permits(Action::AutomatedEntry)
    }
}

/// The strategy judges the market of the signal, whatever the core sees later.
pub fn offer_of(
    clock: &dyn Clock,
    ids: &mut SeededIds,
    strategy: &str,
    contract: &str,
) -> Box<Offer> {
    offer_under(InForce::shipped().now(), clock, ids, strategy, contract)
}

/// The same while this configuration is in force.
fn offer_under(
    config: Arc<EffectiveConfig>,
    clock: &dyn Clock,
    ids: &mut SeededIds,
    strategy: &str,
    contract: &str,
) -> Box<Offer> {
    let at = clock.ts_ns();
    let mut strategy = strategy_of(strategy);
    strategy.receipt.config = config.version();
    let signal = signal(contract, at);
    let arrival = Arrival {
        decision_id: DecisionId::draw(ids, at).unwrap(),
        plan_epoch: Some(1),
        book: Book::Paper,
        trace: vec![trace::stamp(Stage::Proposed, clock.mono_ns())],
    };
    let market = snapshot(clock, &MARKET);
    let mut memory = Memory::since(TsNs(at.0 - 3_600_000_000_000), &[]).unwrap();
    let mut heard = heard(&signal, [&strategy]);
    let proposed = heard.next().unwrap().judge(arrival, &market, &mut memory);
    Box::new(Offer {
        proposed: proposed.unwrap_or_else(|ended| panic!("{:?}", ended.outcome)),
        decided: clock.mono_ns(),
        config,
        account: simulated("RUN1"),
        risk_pct: None,
        max_concurrent: u32::MAX,
        holds_to_settlement: false,
        hard_stop: pct("0.20"),
        plan_step: PlanStep::NotConnected,
        wealth_plan: WealthPlan::Wm235k,
    })
}

pub fn press(modes: &ModeController, engaged: bool) {
    let body = json!({"engaged": engaged, "confirm": true});
    // Under the key of the press the release would only be its repetition.
    let number = 780 + u32::from(engaged);
    modes.set_kill_switch(command(number, body)).unwrap();
}

pub fn owner_command(n: u32) -> OwnerCommand {
    OwnerCommand {
        id: command_id(n),
        key: IdempotencyKey::of(&n.to_be_bytes()),
    }
}

fn command_id(n: u32) -> CommandId {
    let id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000_u128 + u128::from(n);
    CommandId::from_bytes(id.to_be_bytes()).unwrap()
}

pub fn command<B: serde::de::DeserializeOwned>(n: u32, body: Value) -> CommandEnvelope<B> {
    let own = owner_command(n);
    CommandEnvelope {
        command_id: own.id,
        idempotency_key: own.key,
        body: from_value(body).unwrap(),
    }
}

/// Every strategy hears the one scanner. `true`: it is paused.
pub fn plan(epoch: u64, strategies: &[(&str, bool)]) -> Plan {
    let member = |id, paused| PlanMember {
        id,
        version: DefinitionVersion::FIRST,
        paused,
    };
    let scanner = member(DefinitionId::Scanner(SCANNER.parse().unwrap()), false);
    let strategies = strategies.iter().map(|(id, paused)| {
        let id = DefinitionId::Strategy(id.parse().unwrap());
        member(id, *paused)
    });
    let activated = PlanActivated {
        plan_epoch: epoch,
        config_version: 1,
        plan_hash: PayloadHash::of(b"of no meaning here"),
        members: strategies.chain([scanner]).collect(),
    };
    Plan::new(Some(activated), Vec::new(), Vec::new())
}

fn timed<T>(value: T) -> Timed<T> {
    Timed {
        value,
        source_ts: None,
        recv_ts: TsNs(NOW),
        epoch: FeedEpoch(0),
        seq: None,
    }
}

/// An empty price is a side that the feed has lost.
pub fn option((contract, bid, ask): (&str, &str, &str)) -> OptionState {
    let side = |price: &str| {
        let price = (!price.is_empty()).then(|| px(price))?;
        let size = Some(Qty::new(1_000));
        Some(timed(QuoteSide { price, size }))
    };
    let quote = Quote {
        bid: side(bid),
        ask: side(ask),
    };
    let is_whole = quote.bid.is_some() && quote.ask.is_some();
    OptionState {
        contract: contract.parse().unwrap(),
        quote,
        qualified: is_whole.then_some(()).ok_or(Unqualified::SideMissing),
        bid_qualified: quote.bid.map(drop).ok_or(Unqualified::SideMissing),
        last: None,
        greeks: Some(timed(Greeks {
            delta: Some("0.30".parse().unwrap()),
            gamma: None,
            theta: None,
            vega: None,
            iv: None,
        })),
        open_interest: None,
        history: HistoryState::Complete,
        charts: Vec::new(),
    }
}

pub fn snapshot(clock: &dyn Clock, quotes: &[(&str, &str, &str)]) -> MarketSnapshot {
    let registry = Registry::shipped().unwrap();
    let at = clock.ts_ns();
    let session = registry.session(InstrumentId::Spx, at).unwrap().clone();
    let class = "SPXW".parse().unwrap();
    let series = registry.series(UnderlyingId::Spx, &class, session.date);
    let spx = InstrumentState {
        instrument: InstrumentId::Spx,
        ended: Some("20270309".parse().unwrap()),
        session: Some(session),
        feed: FeedQuality::Live,
        quote: Quote::default(),
        last: Some(timed(LastPrice {
            price: px("5900"),
            size: None,
            day_volume: None,
        })),
        charts: Vec::new(),
        chain: Ok(Chain {
            series: Arc::new(series.unwrap()),
            contracts: quotes.iter().map(|it| Arc::new(option(*it))).collect(),
        }),
        figures: OptionFigures::default(),
    };
    MarketSnapshot {
        at,
        instruments: vec![Arc::new(spx)],
        is_day_over: false,
    }
}

fn signal(contract: &str, at: TsNs) -> Signal {
    Signal {
        scanner: ScannerRef {
            id: SCANNER.parse().unwrap(),
            version: DefinitionVersion::FIRST,
        },
        on: SignalOn::Contract(contract.parse().unwrap()),
        price: None,
        time_frame: TimeFrame::Min2,
        bar_ts: TsNs(at.0 - 120_000_000_000),
        bar_close: at,
        bar_count: 200,
        conditions: Vec::new(),
        skipped: Vec::new(),
    }
}

/// It takes the strike of the signal at its bid, and none of its gates looks at anything.
pub fn strategy_of(id: &str) -> Strategy {
    let catalogue = Catalogue::shipped().unwrap();
    let off = || {
        let gate = RuleGate {
            preset: Preset::Off,
            condition: None,
        };
        GateRules::compile(&catalogue, &gate).unwrap()
    };
    Strategy {
        strategy: StrategyRef {
            id: id.parse().unwrap(),
            version: DefinitionVersion::FIRST,
        },
        instrument: UnderlyingId::Spx,
        scanners: vec![SCANNER.parse().unwrap()],
        direction: None,
        windows: TradeWindows::read(&["09:35-16:00".to_owned()], Some("ET"), clock_time).unwrap(),
        cooldown_minutes: 15,
        only_if: OnlyIfRules {
            call: off(),
            put: off(),
        },
        strike: StrikeRules {
            from_signal: true,
            target_delta: pct("0.30"),
        },
        entry: EntryRules {
            basis: EntryBasis::Bid,
            discount: pct("0"),
            timeout_s: 300,
        },
        confirm: ConfirmRules {
            gate: off(),
            bypass: false,
            min_bars: 200,
            max_last_bar_age_min: 10,
            fresh_bars: 8,
            no_go_cooldown_s: 300,
        },
        exit: ExitRules {
            shield: Shield::Rapid,
            targets: Targets::new([None; 4], None, Some(pct("0.25")), None).unwrap(),
        },
        wealth_plan: WealthPlan::Wm235k,
        risk_pct: None,
        max_concurrent: 1,
        holds_to_settlement: false,
        receipt: ConfigReceipt {
            config: ConfigVersion::of(1, b"abc"),
            resolved: [].into(),
            waiting: Vec::new(),
            adjustments: Vec::new(),
        },
    }
}
