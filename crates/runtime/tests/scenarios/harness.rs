//! What a scenario of 26 §2 runs in: the account, the simulated broker, a clock that only the test
//! moves, ids from a seed, and a journal in a file. It calls what the trading core will call, in
//! the same order: the records of a step first, then what they allow to leave (04 §5).
//!
//! The account can end at any record and is then read back from the journal alone.

use crate::shield::day;
use adapters::sim::{Act, Call, Fault, SimBroker, SimSettings};
use adapters::venue::ExecutionVenue;
use intellect_core::calendar::SessionDate;
use intellect_core::config::{Defined, MANIFEST, Settings, fields};
use intellect_core::contract::{ContractId, OptionSeries, VenueContractRef};
use intellect_core::definition::DefinitionVersion;
use intellect_core::enums::{Book, Environment, Shield, Side, WealthPlan};
use intellect_core::event::{Event, OrderResolvedOffPlatform, ReceiptIssued, Record, Stream};
use intellect_core::fees::Fill;
use intellect_core::id::{
    ConfigVersion, DecisionId, EventId, IdempotencyKey, OrderId, SeededIds, TradeId,
};
use intellect_core::market_types::{FeedEpoch, OptionFigures, Quote, QuoteSide, Timed};
use intellect_core::num::{CurrencyCode, Money, Pct, Px, Qty};
use intellect_core::reason::{Evidence, EvidenceValue, Reason};
use intellect_core::scope::{AccountRef, InstrumentId, UnderlyingId, VenueId};
use intellect_core::signal_types::{
    ConfigReceipt, Decision, EntryBasis, EntryMarket, EntryTerms, ExitTerms, GateRecord, Judged,
    OrderPrice, Outcome, ScannerRef, StrategyRef, Target, TargetSource, Ticket, TradeProposal,
};
use intellect_core::time::{MonoNs, TsNs, VirtualClock};
use intellect_core::trading_types::{
    AccountSummary, CancelCause, DurableCommand, LadderState, NativeId, OrderClass, OrderLookup,
    OrderReport, OrderState, OrderTerms, QuestionNo, ReplaceMode, ReportedStatus, StopExit,
    TimeInForce, VenueCapabilities, VenueQuery, VenueReport,
};
use market::registry::Registry;
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use std::{env, fs, mem, process};
use storage::journal::{CHECKPOINT_THRESHOLD, JournalWriter};
use storage::paths::DataDir;
use storage::read::Reader;
use trading::account::{
    Account, Closed, Exit, Input, LadderSettings, Lent, Refusal, ShieldSettings, Step, Waits, What,
    Wiring,
};
use trading::risk::Now;
use trading::risk::approve::{Asked, RiskAuthority, Seat, Sources, void};
use trading::risk::intent::{ApprovedIntent, Entry, Intent, PlanStep};

/// It trades until 15:00 in Chicago, and a scenario starts four hours before that.
pub const CALL: &str = "SPXW:SPX:20261228:5900:C";
pub const LATENCY: Duration = Duration::from_millis(250);
pub const SECOND: Duration = Duration::from_secs(1);
/// The simulated broker charges what this one would.
const STANDS_FOR: VenueId = VenueId::Ibkr;
/// The timer of the trading core.
const TICK: Duration = Duration::from_millis(100);

pub fn px(text: &str) -> Px {
    text.parse().unwrap()
}

fn usd(dollars: i128) -> Money {
    Money::from_micros(dollars * 1_000_000, CurrencyCode::Usd)
}

fn ns(time: Duration) -> i64 {
    time.as_nanos().try_into().unwrap()
}

pub fn simulated() -> AccountRef {
    AccountRef::new(VenueId::Sim, Environment::Paper, "RUN1").unwrap()
}

/// A buy of the owner at a limit, with the percentage of its target.
pub struct Buy {
    pub of: &'static str,
    pub qty: u32,
    pub limit: &'static str,
    pub target: Option<i64>,
}

/// Where the engine ends, by the number of a record that it is about to write.
#[derive(Clone, Copy, Debug)]
pub struct Crash {
    pub at: u64,
    pub how: End,
}

#[derive(Clone, Copy, Debug)]
pub enum End {
    /// The records of the step are lost, and nothing of it has left.
    Before,
    /// The same, and what the step released had left.
    Sent,
    /// The records are in the journal, and nothing of the step has left.
    After,
}

/// A fresh folder under the system's temporary folder, removed at the end of the test.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("intellect-scenario-{}-{next}", process::id());
        let folder = env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What does not change while a scenario runs, and what the wiring lends of it.
struct World {
    registry: Registry,
    capabilities: VenueCapabilities,
}

impl World {
    fn series(&self, id: &ContractId, version: NonZeroU32) -> Result<OptionSeries, Reason> {
        let (class, expiry) = (id.class(), id.expiry());
        let series = self
            .registry
            .series_version(id.underlying(), class, expiry, version);
        series.map_err(|refusal| refusal.reason())
    }

    /// What a judgement borrows. The contract stands at this price, and nothing blocks an entry.
    fn lend<T>(
        &self,
        settings: &Settings,
        price: Option<Px>,
        act: impl FnOnce(&Sources) -> T,
    ) -> T {
        act(&Sources {
            in_force: &|_, _| Some(settings.clone()),
            series: &|id, version| self.series(id, version),
            fees: &|_, underlying| self.registry.fees(underlying, STANDS_FOR).cloned(),
            price: &|_, _| price,
            day: &|now| self.session(UnderlyingId::Spx, now).ok(),
            nbbo: &|_| price.zip(price),
            blocked: &|_, _| None,
            is_reconciling: &|_| false,
        })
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

    /// How long those options could be traded between two moments. `None` before the calendar.
    fn market_time(&self, underlying: UnderlyingId, from: TsNs, to: TsNs) -> Option<Duration> {
        let id = InstrumentId::from(underlying);
        self.registry.session(id, from).ok()?;
        let hours = self.registry.sessions(id).map(|session| session.regular);
        let open = hours.map(|it| (to.0.min(it.close.0) - from.0.max(it.open.0)).max(0));
        u64::try_from(open.sum::<i64>())
            .ok()
            .map(Duration::from_nanos)
    }
}

pub struct Harness {
    world: World,
    clock: Arc<VirtualClock>,
    start: i64,
    /// Since the start, the same on both clocks.
    now: i64,
    ids: SeededIds,
    broker: SimBroker,
    /// The last word of the broker on each of its orders.
    at_broker: BTreeMap<String, OrderReport>,
    /// Those that the owner has placed there.
    owners: BTreeSet<String>,
    /// How many contracts it holds, by its last answer about all of its positions.
    held_at_broker: Option<i64>,
    /// How long the sells there may be above what is held. The engine cannot keep an order from
    /// working or filling after its end, only answer it.
    pub forgives: Duration,
    /// The Day Shield of a strategy watches over every trade from now on, with these values. The
    /// owner does when there is none.
    pub shield: Option<ShieldSettings>,
    /// Since when they are.
    above_since: Option<i64>,
    /// The engine: its account with the one that judges entries, its journal, and the records whose
    /// commands wait for their release.
    seats: Vec<Seat>,
    risk: RiskAuthority,
    pub settings: Settings,
    journal: JournalWriter,
    waiting: Vec<EventId>,
    /// Every record that was made, also one that a crash has lost.
    made: Vec<Record>,
    /// Those that the journal has.
    pub records: Vec<Record>,
    /// The same by the steps that made them: the type of each, or the state that it says.
    items: Vec<Vec<String>>,
    crash: Option<Crash>,
    data: DataDir,
    _folder: Folder,
}

impl Harness {
    pub fn new(seed: u64) -> Self {
        Self::with_crash(seed, None)
    }

    pub fn with_crash(seed: u64, crash: Option<Crash>) -> Self {
        Self::of(CALL, 1_000_000, seed, crash, ReplaceMode::CancelThenPlace)
    }

    /// At a broker that changes an order where it rests.
    pub fn replacing_in_place(seed: u64) -> Self {
        Self::of(CALL, 1_000_000, seed, None, ReplaceMode::AtomicAmend)
    }

    /// Trades this contract, and the run begins with so many dollars.
    pub fn with_capital(contract: &str, dollars: i128, seed: u64) -> Self {
        Self::of(contract, dollars, seed, None, ReplaceMode::CancelThenPlace)
    }

    fn of(
        contract: &str,
        dollars: i128,
        seed: u64,
        crash: Option<Crash>,
        replace_mode: ReplaceMode,
    ) -> Self {
        let world = World {
            registry: Registry::shipped().unwrap(),
            capabilities: VenueCapabilities {
                replace_mode,
                lookup: OrderLookup::ByNativeId,
                knows_ended_orders: true,
                day_orders: vec![
                    OrderClass::Entry,
                    OrderClass::Target,
                    OrderClass::StopLadder,
                    OrderClass::OwnerExit,
                ],
            },
        };
        let id: ContractId = contract.parse().unwrap();
        let series = world.series(&id, NonZeroU32::MIN).unwrap();
        let start = series.times.last_trade().0 - ns(4 * 3_600 * SECOND);
        let clock = Arc::new(VirtualClock::new(TsNs(start), MonoNs(0)));
        let settings = SimSettings {
            account: simulated(),
            starting_capital: usd(dollars),
            slippage_ticks: 1,
            latency_ms: LATENCY.as_millis().try_into().unwrap(),
            capabilities: world.capabilities.clone(),
        };
        let mut broker = SimBroker::new(settings, clock.clone()).unwrap();
        let fees = world.registry.fees(id.underlying(), STANDS_FOR).unwrap();
        broker.list(series, fees.clone());
        broker.connect(None);
        let folder = Folder::new();
        let data = DataDir::open(Some(&folder.0)).unwrap();
        let journal = JournalWriter::start(&data, CHECKPOINT_THRESHOLD).unwrap();
        let decided = decided(TsNs(start));
        // A crash is named by the `seq` of a record, and `keep` counts on from the durable ones.
        let seq = journal.append(decided.clone()).unwrap();
        journal.wait_durable(seq).unwrap();
        let mut harness = Self {
            world,
            clock,
            start,
            now: 0,
            ids: SeededIds::new(seed),
            broker,
            at_broker: BTreeMap::new(),
            owners: BTreeSet::new(),
            held_at_broker: None,
            forgives: Duration::ZERO,
            shield: None,
            above_since: None,
            seats: vec![Seat::new(Account::new(simulated()), TsNs(start))],
            risk: RiskAuthority,
            settings: shipped(),
            journal,
            waiting: Vec::new(),
            made: vec![decided.clone()],
            records: vec![decided],
            items: Vec::new(),
            crash,
            data,
            _folder: folder,
        };
        harness.broker.ask(VenueQuery::AccountSummary(simulated()));
        harness.listen();
        harness
    }

    // What a scenario does.

    /// Proposes an entry to the RiskAuthority, which hands it over in the same step when it
    /// approves it. Before the order may leave, the price of the contract is this one (30 §3).
    pub fn propose(&mut self, asked: Asked, of: &str, limit: &str, price: &str) -> Proposed {
        let now = self.moment();
        let world = &self.world;
        let (risk, seats) = (&self.risk, &mut self.seats);
        let judged = world.lend(&self.settings, Some(px(price)), |sources| {
            risk.judge(asked, Book::Paper, now, seats, sources)
        });
        let gates = judged.gates.into_iter();
        let mut proposed = Proposed {
            gates: gates.map(|gate| gate.record).collect(),
            order_id: None,
        };
        let Some(approval) = judged.approval else {
            return proposed;
        };
        let reference = VenueContractRef::new(VenueId::Sim, of, NonZeroU32::MIN).unwrap();
        let step = wired(
            world,
            self.shield,
            &mut self.ids,
            &mut self.broker,
            |wiring| approval.hand_over(reference, None, wiring).unwrap(),
        );
        let step = self.keep(step);
        let record = self.waiting.pop().unwrap();
        proposed.order_id = created_in(&step);
        let series = self.world.series(&of.parse().unwrap(), NonZeroU32::MIN);
        match void(px(limit), px(price), &series.unwrap().tick_grid) {
            Some(reason) => self.takes(What::Withdraw { record, reason }),
            None => self.takes(What::Release(record)),
        };
        proposed
    }

    /// Orders an approved buy, and waits until it works at the broker. One that a crash has kept
    /// from getting there is ordered again, as the owner would.
    pub fn buy(&mut self, buy: &Buy) -> OrderId {
        for _ in 0..2 {
            let at = TsNs(self.start + self.now);
            let step = self.takes(What::Entry {
                approved: Box::new(ApprovedIntent::for_tests(match self.shield {
                    Some(_) => of_a_strategy(intent(buy, at)),
                    None => intent(buy, at),
                })),
                reference: VenueContractRef::new(VenueId::Sim, buy.of, NonZeroU32::MIN).unwrap(),
            });
            let created = created_in(&step);
            let order_id = created.unwrap_or_else(|| panic!("{:?}", step.refused));
            self.settle();
            if self.state(order_id) == Some(OrderState::Acked) {
                return order_id;
            }
        }
        panic!("the order never works");
    }

    pub fn state(&self, order_id: OrderId) -> Option<OrderState> {
        self.account().order(order_id).map(|order| order.state())
    }

    pub fn account(&self) -> &Account {
        self.seats[0].account()
    }

    fn moment(&self) -> Now {
        Now {
            ts_ns: TsNs(self.start + self.now),
            mono_ns: MonoNs(self.now),
        }
    }

    /// The broker fills so much of an order at this price, whatever the market shows.
    pub fn fill(&mut self, order: OrderId, qty: i64, price: &str) {
        let fill = Fill {
            qty: Qty::new(qty),
            px: px(price),
        };
        self.happens(Act::OrderFilled { order, fill });
    }

    /// The owner places a sell at the broker, past the engine.
    pub fn owner_sells(&mut self, qty: u32, limit: &str) -> OrderId {
        let order = OrderId::draw(&mut self.ids, TsNs(self.start + self.now)).unwrap();
        let before: BTreeSet<_> = self.at_broker.keys().cloned().collect();
        self.happens(Act::OwnerPlaced {
            order,
            contract: CALL.parse().unwrap(),
            terms: OrderTerms {
                side: Side::Sell,
                qty: NonZeroU32::new(qty).unwrap(),
                price: OrderPrice::Limit(px(limit)),
                time_in_force: TimeInForce::Day,
            },
        });
        let new = self.at_broker.keys().filter(|id| !before.contains(*id));
        self.owners.extend(new.cloned());
        order
    }

    /// Something happens at the broker, and the engine hears of it at once.
    pub fn happens(&mut self, act: Act) {
        self.broker.act(act).unwrap();
        self.listen();
    }

    /// What becomes of the next call of this kind.
    pub fn fault(&mut self, call: Call, fault: Fault) {
        self.broker.fault(call, fault);
    }

    pub fn cancel(&mut self, order_id: OrderId, cause: CancelCause) {
        self.takes(What::Cancel { order_id, cause });
    }

    /// The owner wants these terms for an order that works.
    pub fn change(&mut self, order_id: OrderId, qty: u32, limit: &str) {
        self.takes(What::Change {
            order_id,
            qty: NonZeroU32::new(qty).unwrap(),
            price: OrderPrice::Limit(px(limit)),
        });
    }

    /// The hard stop of the trade that this order has entered is breached. The shields decide it in
    /// M1-32.
    pub fn stops(&mut self, entry: OrderId) {
        self.takes(What::StopExit {
            trade_id: self.trade_of(entry),
            stop: StopExit::HardStop,
            record: None,
        });
    }

    fn trade_of(&self, entry: OrderId) -> TradeId {
        let mut created = self.records.iter().filter_map(|it| match &it.event {
            Event::OrderCreated(it) if it.order_id == entry => Some(it.trade_id),
            _ => None,
        });
        created.next().unwrap()
    }

    /// The market shows this bid to the engine. The broker fills an exit only when the test says
    /// so.
    pub fn bids(&mut self, price: &str) {
        let now = TsNs(self.start + self.now);
        let bid = Timed {
            value: QuoteSide {
                price: px(price),
                size: None,
            },
            source_ts: Some(now),
            recv_ts: now,
            epoch: FeedEpoch(1),
            seq: None,
        };
        self.takes(What::Quote {
            contract: CALL.parse().unwrap(),
            quote: Quote {
                bid: Some(bid),
                ask: None,
            },
        });
    }

    /// The owner has asked the broker, who has no such order that works.
    pub fn resolves(&mut self, order_id: OrderId) {
        self.takes(What::ResolvedOffPlatform(OrderResolvedOffPlatform {
            order_id,
            broker_reference: "T-1".to_owned(),
            note: String::new(),
        }));
    }

    /// Time passes, and the timer of the trading core with it.
    pub fn wait(&mut self, time: Duration) {
        let end = self.now + ns(time);
        while self.now < end {
            let next = (self.now / ns(TICK) + 1) * ns(TICK);
            self.now = next.min(end);
            let (ts, mono) = (TsNs(self.start + self.now), MonoNs(self.now));
            self.clock.set(ts, mono);
            self.listen();
            if self.now == next {
                self.takes(What::Tick);
            }
            self.watch();
        }
    }

    /// Whatever a scenario is about, the sells of the engine at the broker are never for more than
    /// is held there (REQ-PRT-015).
    fn watch(&mut self) {
        let (mut held, mut sells) = (0, 0);
        for (id, order) in &self.at_broker {
            let (terms, filled) = (order.terms.as_ref().unwrap(), order.filled.unwrap().get());
            held += if terms.side == Side::Buy {
                filled
            } else {
                -filled
            };
            let works = order.status == ReportedStatus::Working && terms.side == Side::Sell;
            if works && !self.owners.contains(id) {
                sells += terms.qty.get() - filled;
            }
        }
        if sells <= held {
            self.above_since = None;
            return;
        }
        let since = *self.above_since.get_or_insert(self.now);
        let may_last = ns(self.forgives);
        assert!(
            self.now - since < may_last,
            "{sells} are to be sold, {held} are held"
        );
    }

    /// Waits until the broker has answered everything and nobody asks for more.
    pub fn settle(&mut self) {
        for _ in 0..200 {
            let known = self.records.len();
            self.wait(SECOND);
            if self.records.len() == known && self.is_calm() {
                return;
            }
        }
        panic!("it never comes to rest");
    }

    fn is_calm(&self) -> bool {
        let created = self.records.iter().filter_map(|it| match &it.event {
            Event::OrderCreated(created) => Some(created.order_id),
            _ => None,
        });
        let account = self.account();
        let mut states = created.filter_map(|id| Some(account.order(id)?.state()));
        self.waiting.is_empty()
            && states.all(|state| {
                !matches!(
                    state,
                    OrderState::Created
                        | OrderState::Submitting
                        | OrderState::CancelPending
                        | OrderState::ReplacePending
                        | OrderState::Unknown(_)
                )
            })
    }

    // What a scenario sees.

    /// Where the exit of the trade stands that this order has entered: its state, and the code of
    /// what holds it.
    pub fn exit(&self, entry: OrderId) -> String {
        let account = self.account();
        match account.exit(self.trade_of(entry)).map(Exit::state) {
            None => "—".to_owned(),
            Some(LadderState::Clearing { next }) => format!("CLEARING {next}"),
            Some(LadderState::Held { next, cause }) => format!("HELD {next} {}", cause.code),
            Some(state) => state.to_string(),
        }
    }

    /// What still works at the broker, by its own last word: how much, and at which limit. An order
    /// at the market says MKT.
    pub fn resting(&self, side: Side) -> Vec<(i64, String)> {
        let working = self.at_broker.values();
        let working = working.filter(|it| it.status == ReportedStatus::Working);
        let mut resting: Vec<_> = working
            .filter_map(|it| {
                let terms = it.terms.as_ref().filter(|terms| terms.side == side)?;
                let price = match terms.price.unwrap() {
                    OrderPrice::Limit(limit) => limit.to_string(),
                    OrderPrice::Market => "MKT".to_owned(),
                };
                Some((terms.qty.get() - it.filled.unwrap().get(), price))
            })
            .collect();
        resting.sort_unstable();
        resting
    }

    /// How many contracts the broker holds, by its own last word.
    pub const fn held_at_broker(&self) -> Option<i64> {
        self.held_at_broker
    }

    /// Every receipt that was issued, the oldest first.
    pub fn receipts(&self) -> Vec<&ReceiptIssued> {
        let issued = self.records.iter().filter_map(|it| match &it.event {
            Event::ReceiptIssued(receipt) => Some(receipt),
            _ => None,
        });
        issued.collect()
    }

    /// The status of each of them.
    pub fn statuses(&self) -> Vec<String> {
        let issued = self.receipts().into_iter();
        issued.map(|it| it.status.to_string()).collect()
    }

    /// The order of this side that was made last.
    pub fn newest(&self, side: Side) -> OrderId {
        let mut created = self.records.iter().rev().filter_map(|it| match &it.event {
            Event::OrderCreated(created) if created.terms.side == side => Some(created.order_id),
            _ => None,
        });
        created.next().unwrap()
    }

    /// The steps that made a record of this type, each with the types of all its records.
    pub fn items_with(&self, kind: &str) -> Vec<Vec<String>> {
        let items = self.items.iter();
        let items = items.filter(|item| item.iter().any(|it| it == kind));
        items.cloned().collect()
    }

    /// The journal as the file has it, after the engine has ended.
    pub fn file(self) -> Vec<u8> {
        self.journal.shutdown().unwrap();
        fs::read(self.data.intellect_db()).unwrap()
    }

    // What the trading core will do.

    /// Every report of the broker goes to the account.
    fn listen(&mut self) {
        while let Some(report) = self.next_report() {
            if let VenueReport::AccountSummary(summary) = &report {
                self.hears(summary.clone());
            }
            self.takes(What::Report(Box::new(report)));
        }
    }

    fn hears(&mut self, summary: AccountSummary) {
        let now = self.moment();
        let (risk, seats) = (&self.risk, &mut self.seats);
        self.world.lend(&self.settings, None, |sources| {
            risk.hears(summary, now, seats, sources);
        });
    }

    /// What the broker says next. The test keeps it too, also when no engine hears it.
    fn next_report(&mut self) -> Option<VenueReport> {
        let report = self.broker.next_event()?.report;
        match &report {
            VenueReport::Order(order) if order.terms.is_some() => {
                if let Some(id) = order.ids.host_ids.last() {
                    self.at_broker.insert(id.to_string(), order.clone());
                }
            }
            VenueReport::Positions {
                answer_to: Some(_),
                positions,
                ..
            } => self.held_at_broker = Some(positions.iter().map(|it| it.qty.get()).sum()),
            _ => {}
        }
        Some(report)
    }

    /// One input, and then every command whose record is in the journal.
    fn takes(&mut self, what: What) -> Step {
        let step = self.step(what);
        loop {
            let waiting = mem::take(&mut self.waiting);
            let known = self.records.len();
            for record in waiting {
                let released = self.step(What::Release(record));
                if matches!(released.refused, Some(Refusal::NotNow(_))) {
                    self.waiting.push(record);
                }
            }
            if self.waiting.is_empty() || self.records.len() == known {
                return step;
            }
        }
    }

    fn step(&mut self, what: What) -> Step {
        let input = Input {
            ts_ns: TsNs(self.start + self.now),
            mono_ns: MonoNs(self.now),
            command: None,
            what,
        };
        let seat = self.seats.remove(0);
        let (seat, step) = wired(
            &self.world,
            self.shield,
            &mut self.ids,
            &mut self.broker,
            |wiring| seat.step(input, wiring).unwrap(),
        );
        self.seats.insert(0, seat);
        self.keep(step)
    }

    /// Writes the records of a step, and lets go only what they allow.
    fn keep(&mut self, mut step: Step) -> Step {
        self.made.extend(step.records.iter().cloned());
        let first = self.journal.durable_seq() + 1;
        let end = first + step.records.len() as u64;
        let crash = self.crash.take_if(|it| (first..end).contains(&it.at));
        let how = crash.map(|crash| crash.how);
        if matches!(how, None | Some(End::After)) && !step.records.is_empty() {
            let seqs = self.journal.hand_over(step.records.clone()).unwrap();
            self.journal.wait_durable(seqs.end - 1).unwrap();
            self.records.extend(step.records.iter().cloned());
            let item = step.records.iter().map(|it| in_short(&it.event));
            self.items.push(item.collect());
            let held = step.records.iter().filter(|it| holds_a_command(&it.event));
            self.waiting.extend(held.map(|it| it.event_id));
        }
        if matches!(how, None | Some(End::Sent)) {
            for command in step.commands.drain(..) {
                let durable = DurableCommand::after_durable_record(command);
                self.broker.send(durable);
            }
            for query in step.queries.drain(..) {
                self.broker.ask(query);
            }
        }
        if how.is_some() {
            self.restart();
        }
        step
    }

    /// The engine ends, and another one takes over what the journal has.
    pub fn restart(&mut self) {
        self.journal.shutdown().unwrap();
        self.waiting.clear();
        self.broker.act(Act::ConnectionLost).unwrap();
        while self.next_report().is_some() {}
        let records = self.read_back();
        assert_eq!(records, self.records);
        let world = &self.world;
        let lent = Lent {
            series: &|id, version| world.series(id, version),
            // The one of every proposal here.
            entry_timeout: &|_| Some(Duration::from_secs(300)),
        };
        let last = last_number(&records);
        let restored = Account::restored(simulated(), records, &lent).unwrap();
        assert_eq!(restored.differences(), []);
        let (ts, mono) = (TsNs(self.start + self.now), MonoNs(self.now));
        let (account, step) = wired(
            world,
            self.shield,
            &mut self.ids,
            &mut self.broker,
            |wiring| restored.resume(ts, mono, wiring).unwrap(),
        );
        self.seats = vec![Seat::new(account, ts)];
        self.keep(step);
        self.broker.connect(last.as_ref());
        self.broker.ask(VenueQuery::AccountSummary(simulated()));
        // The comparison after a reconnect asks this (T-FSM-079). It comes with M1-35.
        self.broker.ask(VenueQuery::Executions {
            no: QuestionNo::default(),
            account: simulated(),
            since: TsNs(self.start),
        });
        self.listen();
    }

    /// Reads every record back by its own key: no function reads a whole stream yet.
    fn read_back(&mut self) -> Vec<Record> {
        // The old writer holds the lock of the folder until it is gone.
        let elsewhere = Folder::new();
        let other = DataDir::open(Some(&elsewhere.0)).unwrap();
        self.journal = JournalWriter::start(&other, CHECKPOINT_THRESHOLD).unwrap();
        self.journal = JournalWriter::start(&self.data, CHECKPOINT_THRESHOLD).unwrap();
        let reader = Reader::open(&self.data).unwrap();
        let by_key = |it: &Record| reader.record_by_key(&it.idempotency_key).unwrap();
        let mut stored: Vec<_> = self.made.iter().filter_map(by_key).collect();
        stored.sort_by_key(|(seq, _)| *seq);
        stored.into_iter().map(|(_, record)| record).collect()
    }
}

/// What came of a proposal.
pub struct Proposed {
    /// What each gate of the RiskAuthority compared, in their order.
    pub gates: Vec<GateRecord>,
    /// `None`: it was not approved.
    pub order_id: Option<OrderId>,
}

fn wired<T>(
    world: &World,
    shield: Option<ShieldSettings>,
    ids: &mut SeededIds,
    broker: &mut SimBroker,
    act: impl FnOnce(&mut Wiring) -> T,
) -> T {
    act(&mut Wiring {
        ids,
        identify: &mut |order_id| broker.identify(order_id),
        series: &|id, version| world.series(id, version),
        fees: &|underlying| world.registry.fees(underlying, STANDS_FOR).cloned(),
        official_close: &|_, _| None,
        session: &|underlying, now| world.session(underlying, now),
        capabilities: &world.capabilities,
        cancels_remainder: &|_| false,
        ladder: &|_| LadderSettings {
            fresh_bid_max_age: 15 * SECOND,
            ticks_below_bid: 2,
            rung_interval: SECOND,
            reprices: 3,
        },
        shield: &|_, _| shield.unwrap_or(day()),
        market_time: &|underlying, from, to| world.market_time(underlying, from, to),
        can_record: true,
        waits: Waits {
            ack_timeout: 3 * SECOND,
            replace_gap: 2 * SECOND,
            fee_report: 30 * 60 * SECOND,
            unknown_min_settle: 60 * SECOND,
            settlement_report: 24 * 3_600 * SECOND,
        },
    })
}

/// Every setting as it is shipped.
fn shipped() -> Settings {
    let all = fields(MANIFEST, &Defined::default()).into_iter();
    let all = all.map(|field| (field.id, field.default)).collect();
    Settings::of(&all).unwrap()
}

/// The order that this step has created.
fn created_in(step: &Step) -> Option<OrderId> {
    step.records.iter().find_map(|record| match &record.event {
        Event::OrderCreated(created) => Some(created.order_id),
        _ => None,
    })
}

/// The highest number of an order that the journal has.
fn last_number(records: &[Record]) -> Option<NativeId> {
    let numbers = records.iter().filter_map(|it| match &it.event {
        Event::OrderCreated(created) => created.identity.native_order_id.clone(),
        _ => None,
    });
    numbers.max_by_key(|id| id.to_string().parse::<u64>().unwrap())
}

fn holds_a_command(event: &Event) -> bool {
    match event {
        Event::OrderCreated(_) | Event::OrderReplaceRequested(_) => true,
        Event::OrderCancelRequested(requested) => !requested.is_wish,
        _ => false,
    }
}

fn in_short(event: &Event) -> String {
    match event {
        Event::TradeStateChanged(changed) => changed.state.to_string(),
        Event::ProtectionChanged(changed) => changed.state.to_string(),
        event => format!("{:?}", event.event_type()),
    }
}

/// Of the one decision that every trade here names.
pub fn decision_id() -> DecisionId {
    let bytes = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc5_u128.to_be_bytes();
    DecisionId::from_bytes(bytes).unwrap()
}

/// The decision that a trade names is in the journal before the trade is. The trading core writes
/// one for each order (M1-43); here one stands for all of them.
fn decided(now: TsNs) -> Record {
    let any = Buy {
        of: CALL,
        qty: 1,
        limit: "1.00",
        target: None,
    };
    let decision = Decision {
        decision_id: decision_id(),
        plan_epoch: None,
        book: Book::Paper,
        judged: Judged::Manual(Box::new(ticket(&any, now))),
        gates: vec![],
        vog: None,
        receipt: Some(ConfigReceipt {
            config: ConfigVersion::of(1, b"{}"),
            resolved: BTreeMap::new(),
            waiting: vec![],
            adjustments: vec![],
        }),
        outcome: Outcome::Approved,
        trace: vec![],
        strike: None,
    };
    Record {
        event_id: EventId::from_bytes(*decision.decision_id.as_bytes()).unwrap(),
        stream: Stream::System,
        ts_ns: now,
        mono_ns: MonoNs(0),
        causation_id: None,
        correlation_id: None,
        idempotency_key: IdempotencyKey::from_bytes([1; 32]),
        event: Event::DecisionRecorded(decision),
    }
}

fn ticket(buy: &Buy, now: TsNs) -> Ticket {
    Ticket {
        account: simulated(),
        contract: buy.of.parse().unwrap(),
        series_version: NonZeroU32::MIN,
        qty: NonZeroU32::new(buy.qty).unwrap(),
        price: OrderPrice::Limit(px(buy.limit)),
        target: buy.target.map(|percent| Target {
            pct: Pct::from_micros(percent * 10_000),
            source: TargetSource::Manual,
        }),
        wealth_plan: None,
        market: EntryMarket {
            at: now,
            underlying: None,
            atm_strike: None,
            quote: Quote::default(),
            greeks: None,
            vix: None,
            figures: OptionFigures::default(),
        },
    }
}

/// The same buy as a strategy with the Day Shield proposes it.
fn of_a_strategy(intent: Intent) -> Intent {
    let Entry::Manual {
        decision_id,
        config,
        ticket,
    } = intent.entry
    else {
        panic!("the ticket of the owner");
    };
    let OrderPrice::Limit(limit) = ticket.price else {
        panic!("an entry has a limit");
    };
    let entry = Entry::Strategy {
        proposal: TradeProposal {
            decision_id,
            strategy: StrategyRef {
                id: "spx_oss_2m".parse().unwrap(),
                version: DefinitionVersion::FIRST,
            },
            scanner: ScannerRef {
                id: "spx_oss_call_2m".parse().unwrap(),
                version: DefinitionVersion::FIRST,
            },
            config,
            contract: ticket.contract,
            series_version: ticket.series_version,
            entry: EntryTerms {
                basis: EntryBasis::Bid,
                limit,
                timeout_s: 300,
            },
            exit: ExitTerms {
                shield: Shield::Day,
                target: ticket.target.unwrap(),
            },
            market: ticket.market,
        },
        account: ticket.account,
        plan_epoch: 1,
        qty: ticket.qty,
        risk_fraction: Pct::from_micros(10_000),
        loss_per_unit: usd(1),
        plan_step: PlanStep::NotConnected,
        wealth_plan: WealthPlan::Wm235k,
    };
    Intent { entry, ..intent }
}

fn intent(buy: &Buy, now: TsNs) -> Intent {
    Intent {
        entry: Entry::Manual {
            decision_id: decision_id(),
            config: ConfigVersion::of(1, b"{}"),
            ticket: ticket(buy, now),
        },
        book: Book::Paper,
        risk_capital: usd(1_000_000),
        bounds: Evidence::new(),
        rails: Evidence::from([("open_positions".to_owned(), EvidenceValue::Integer(1))]),
        reservation: usd(500_000),
        expires_at: TsNs(now.0 + ns(2 * SECOND)),
    }
}
