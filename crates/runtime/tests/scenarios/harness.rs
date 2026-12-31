//! What a scenario of 26 §2 runs in: the trading core with laps that the test makes, the simulated
//! broker, a clock that only the test moves, ids from a seed, and a journal in a file. The core
//! hears of everything on the way it takes in the engine, and the test decides nothing for it.
//!
//! The core can end at any record and then begins again from the journal alone.

use crate::line::{Answers, Ids, Line, handed};
use crate::market::{
    SCANNER, SPY, STRATEGY, judge, offer, option, plan, spy_at, vix_at, without_the_strategy,
};
use adapters::sim::{Act, Call, Fault, SimBroker, SimSettings};
use adapters::venue::ExecutionVenue;
use api::envelope::Refusal;
use intellect_core::config::SettingValue;
use intellect_core::contract::{ContractId, OptionSeries, VenueContractRef};
use intellect_core::definition::DefinitionVersion;
use intellect_core::enums::{Book, Environment, FeedQuality, Shield, Side, WealthPlan};
use intellect_core::event::{
    BrokerFact, Event, OrderResolvedOffPlatform, ReceiptIssued, Record, Stream,
};
use intellect_core::fees::Fill;
use intellect_core::id::{ConfigVersion, DecisionId, EventId, IdempotencyKey, OrderId, TradeId};
use intellect_core::market_types::{MarketSnapshot, OptionFigures, Quote};
use intellect_core::num::{CurrencyCode, Money, Pct, Px, Qty};
use intellect_core::reason::{Evidence, EvidenceValue, Reason};
use intellect_core::scope::{AccountRef, ExecKey, VenueId};
use intellect_core::signal_types::{
    ConfigReceipt, Decision, EntryBasis, EntryMarket, EntryTerms, ExitTerms, GateRecord, Judged,
    OrderPrice, Outcome, ScannerRef, StrategyRef, Target, TargetSource, Ticket, TradeProposal,
};
use intellect_core::time::{Clock, MonoNs, SystemClock, TsNs, VirtualClock};
use intellect_core::trading_types::{
    AccountSummary, CancelCause, LadderState, NativeId, OrderClass, OrderLookup, OrderPurpose,
    OrderState, OrderTerms, ReplaceMode, ReportedStatus, StopExit, TimeInForce, VenueCapabilities,
    VenueEvent, VenueReport, VenueState,
};
use market::registry::Registry;
use runtime::trading_core::by_hand::{ByHand, Run};
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use std::{env, fs, process, thread};
use storage::journal::{Answer, CHECKPOINT_THRESHOLD, JournalWriter};
use storage::paths::DataDir;
use storage::read::Reader;
use storage::read::trading::Moment;
use trading::account::{Account, Exit, Lent, LimitAt, Policy, Restored, What};
use trading::alert_policy::{AlertPolicy, Known, OrderFacts, Raise, Wish};
use trading::risk::intent::{ApprovedIntent, Entry, Intent, PlanStep};
use trading::signal::decision::Proposed as Passed;
use trading::signal::plan::Plan;

/// It trades until 15:00 in Chicago, and a scenario starts four hours before that.
pub const CALL: &str = "SPXW:SPX:20261228:5900:C";
pub const LATENCY: Duration = Duration::from_millis(250);
pub const SECOND: Duration = Duration::from_secs(1);
/// The simulated broker charges what this one would.
const STANDS_FOR: VenueId = VenueId::Ibkr;
/// How the broker finds an order unless a scenario says otherwise.
const BY_ID: OrderLookup = OrderLookup::ByNativeId;
/// The timer of the trading core.
const TICK: Duration = Duration::from_millis(100);

pub fn px(text: &str) -> Px {
    text.parse().unwrap()
}

pub fn pct(text: &str) -> Pct {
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

/// The journal in a folder of its own, with one more reader of it.
struct Store {
    journal: Arc<JournalWriter>,
    reader: Reader,
    data: DataDir,
    _folder: Folder,
}

impl Store {
    /// It begins with these records.
    fn with(records: &[Record]) -> Self {
        let folder = Folder::new();
        let data = DataDir::open(Some(&folder.0)).unwrap();
        let journal = JournalWriter::start(&data, CHECKPOINT_THRESHOLD).unwrap();
        let last = journal.hand_over(records.to_vec()).unwrap().end - 1;
        journal.wait_durable(last).unwrap();
        Self {
            journal: Arc::new(journal),
            reader: Reader::open(&data).unwrap(),
            data,
            _folder: folder,
        }
    }

    /// Those that are durable.
    fn after(&self, seq: usize) -> Vec<Record> {
        if self.journal.durable_seq() == seq as u64 {
            return Vec::new();
        }
        let read = self.reader.records_after(seq as u64).unwrap();
        read.into_iter().map(|(_, record)| record).collect()
    }
}

pub struct Harness {
    registry: Registry,
    /// The one that is traded, and quoted.
    contract: &'static str,
    clock: Arc<VirtualClock>,
    start: i64,
    /// Since the start, the same on both clocks.
    now: i64,
    ids: Ids,
    line: Line,
    /// The orders that the owner has placed at the broker.
    owners: BTreeSet<String>,
    /// How long the sells there may be above what is held. The engine cannot keep an order from
    /// working or filling after its end, only answer it.
    pub forgives: Duration,
    /// Since when they are.
    above_since: Option<i64>,
    /// Whether a buy is one of a strategy with the Day Shield. If not, it is the owner's own.
    has_a_shield: bool,
    /// How long an entry of a strategy waits for its fill, in seconds.
    entry_timeout_s: u32,
    /// What the VIX is at, and how its feed is, when a strategy proposes. `None`: the market has no
    /// VIX.
    pub vix: Option<(&'static str, FeedQuality)>,
    /// What the market thread says of the feed of SPY.
    feed: FeedQuality,
    core: ByHand,
    changes: BTreeMap<String, SettingValue>,
    store: Store,
    /// Those that the journal has.
    pub records: Vec<Record>,
    /// The same by the steps that made them: the type of each, or the state that it says.
    items: Vec<Vec<String>>,
    crash: Option<Crash>,
    /// The engine that takes over after the crash ends too, as soon as it has made its first records,
    /// and a third one takes over (scenario 25).
    pub twice: bool,
}

impl Harness {
    pub fn new(seed: u64) -> Self {
        Self::with_crash(seed, None)
    }

    pub fn with_crash(seed: u64, crash: Option<Crash>) -> Self {
        let mode = ReplaceMode::CancelThenPlace;
        Self::of(CALL, 1_000_000, seed, crash, (mode, BY_ID), BTreeMap::new())
    }

    /// The rest of an entry works on once its trade is flat (`trade.cancel_entry_remainder_on_flat`
    /// off), as scenarios 2 and 27 of 26 §2 tell it.
    pub fn keeping_the_rest(seed: u64, crash: Option<Crash>) -> Self {
        let id = "trade.cancel_entry_remainder_on_flat".to_owned();
        let changes = [(id, SettingValue::Flag(false))].into();
        let mode = ReplaceMode::CancelThenPlace;
        Self::of(CALL, 1_000_000, seed, crash, (mode, BY_ID), changes)
    }
    /// At a broker that changes an order where it rests.
    pub fn replacing_in_place(seed: u64) -> Self {
        Self::in_place_with_crash(seed, None)
    }

    pub fn in_place_with_crash(seed: u64, crash: Option<Crash>) -> Self {
        let mode = ReplaceMode::AtomicAmend;
        Self::of(CALL, 1_000_000, seed, crash, (mode, BY_ID), BTreeMap::new())
    }
    /// At a broker that finds an order by nothing that the engine gives it, only in its history.
    pub fn by_history_with_crash(seed: u64, crash: Option<Crash>) -> Self {
        let venue = (ReplaceMode::CancelThenPlace, OrderLookup::HistoryOnly);
        Self::of(CALL, 1_000_000, seed, crash, venue, BTreeMap::new())
    }

    /// Trades the option on SPY. The run begins with so many dollars, and an entry is sized by what
    /// its hard stop would lose.
    pub fn sized_by_the_stop(dollars: i128, seed: u64) -> Self {
        let id = "risk.size_on_full_premium".to_owned();
        let changes = [(id, SettingValue::Flag(false))].into();
        let mode = ReplaceMode::CancelThenPlace;
        Self::of(SPY, dollars, seed, None, (mode, BY_ID), changes)
    }

    /// Trades the option on SPY with limits that let many trades be open at once.
    pub fn with_room_for_many(seed: u64) -> Self {
        let changes = [
            ("risk.max_open_positions", 100),
            ("risk.max_qty_per_contract", 10_000),
            ("risk.max_orders_per_second", 100),
        ];
        let changes = changes.map(|(id, most)| (id.to_owned(), SettingValue::Int(most)));
        let mode = ReplaceMode::CancelThenPlace;
        Self::of(SPY, 100_000_000, seed, None, (mode, BY_ID), changes.into())
    }

    /// Every buy is one of a strategy with the Day Shield. The values are those that ship, but for
    /// the rescue, which is off.
    pub fn with_the_day_shield(seed: u64) -> Self {
        let id = "shield.day.stale_sell_enabled".to_owned();
        let changes = [(id, SettingValue::Flag(false))].into();
        let mode = ReplaceMode::CancelThenPlace;
        let mut harness = Self::of(CALL, 1_000_000, seed, None, (mode, BY_ID), changes);
        harness.has_a_shield = true;
        harness
    }

    /// The same on this contract, and nothing that goes by the time comes before the window: neither
    /// a rule of the shield nor the end of an entry that waits.
    pub fn until_the_window(contract: &'static str, seed: u64) -> Self {
        const DAY_IN_MINUTES: i64 = 24 * 60;
        let never = SettingValue::Int(DAY_IN_MINUTES);
        let changes = [
            ("stale_sell_enabled", SettingValue::Flag(false)),
            ("time_stop_minutes", never.clone()),
            ("max_hold_minutes", never),
        ];
        let changes = changes.map(|(id, value)| (format!("shield.day.{id}"), value));
        let mode = ReplaceMode::CancelThenPlace;
        let mut harness = Self::of(
            contract,
            1_000_000,
            seed,
            None,
            (mode, BY_ID),
            changes.into(),
        );
        harness.has_a_shield = true;
        harness.entry_timeout_s = 24 * 3_600;
        harness
    }

    fn of(
        contract: &'static str,
        dollars: i128,
        seed: u64,
        crash: Option<Crash>,
        (replace_mode, lookup): (ReplaceMode, OrderLookup),
        changes: BTreeMap<String, SettingValue>,
    ) -> Self {
        let registry = Registry::shipped().unwrap();
        let capabilities = VenueCapabilities {
            replace_mode,
            lookup,
            knows_ended_orders: true,
            day_orders: vec![
                OrderClass::Entry,
                OrderClass::Target,
                OrderClass::StopLadder,
                OrderClass::OwnerExit,
            ],
        };
        let id: ContractId = contract.parse().unwrap();
        let series = series(&registry, &id, NonZeroU32::MIN).unwrap();
        let start = series.times.last_trade().0 - ns(4 * 3_600 * SECOND);
        let clock = Arc::new(VirtualClock::new(TsNs(start), MonoNs(0)));
        let settings = SimSettings {
            account: simulated(),
            starting_capital: usd(dollars),
            slippage_ticks: 1,
            latency_ms: LATENCY.as_millis().try_into().unwrap(),
            capabilities: capabilities.clone(),
        };
        let mut sim = SimBroker::new(settings, clock.clone()).unwrap();
        let fees = registry.fees(id.underlying(), STANDS_FOR).unwrap();
        sim.list(series, fees.clone());
        let records = vec![decided(TsNs(start))];
        let store = Store::with(&records);
        let ids = Ids::new(seed, Arc::clone(&store.journal));
        let line = Line::new(sim, capabilities, Arc::clone(&store.journal));
        let core = begin(&registry, &clock, &ids, &line, &store, &changes, None);
        let mut harness = Self {
            registry,
            contract,
            clock,
            start,
            now: 0,
            ids,
            line,
            owners: BTreeSet::new(),
            forgives: Duration::ZERO,
            above_since: None,
            has_a_shield: false,
            entry_timeout_s: 300,
            vix: None,
            feed: FeedQuality::Live,
            core,
            changes,
            store,
            records,
            items: Vec::new(),
            crash,
            twice: false,
        };
        harness.goes_on();
        harness.is_ready();
        harness
    }

    // What a scenario does.

    /// The market shows this bid, and the strategy proposes an entry at it. Before the order may
    /// leave, the bid is `then` (30 §3). The strategy has judged it while the feed was live; the
    /// core sees the feed as the market thread says it now.
    pub fn propose(&mut self, bid: &str, then: &str) -> Proposed {
        let above = |bid: &str| Px::from_micros(px(bid).micros() + 20_000).to_string();
        let mut market = spy_at(&self.registry, bid, &above(bid), self.at());
        let mut seen = self.spy(bid, &above(bid));
        if let Some((value, feed)) = self.vix {
            let vix = Arc::new(vix_at(value, feed, self.at()));
            market.instruments.push(Arc::clone(&vix));
            seen.instruments.push(vix);
        }
        let market = Arc::new(market);
        self.core.to_core().market(Arc::new(seen));
        self.laps();
        let now = MonoNs(self.now);
        let offer = offer(&mut self.ids, &market, now, self.core.config());
        let decided = self.core.to_core().propose(offer).unwrap();
        self.core.lap().unwrap();
        let decision = decided.try_recv().unwrap();
        // The core sees the new price before it hears that the record is durable.
        let shown = option(SPY, then, Some(&above(then)), self.at());
        self.core.to_core().quote(Arc::new(shown));
        self.core.lap().unwrap();
        let known = self.records.len();
        self.goes_on();
        let created = self.records[known..].iter().find_map(created);
        self.laps();
        Proposed {
            gates: decision.gates,
            order_id: created,
            outcome: decision.outcome,
        }
    }

    /// The option on SPY at this bid, on the feed that the market thread says.
    fn spy(&self, bid: &str, ask: &str) -> MarketSnapshot {
        let mut market = spy_at(&self.registry, bid, ask, self.at());
        for state in &mut market.instruments {
            Arc::make_mut(state).feed = self.feed;
        }
        market
    }
    /// The market thread says this of the feed of SPY from now on, as after 15 s without data it
    /// says STALE (T-FSM-087).
    pub fn feed_is(&mut self, feed: FeedQuality) {
        self.feed = feed;
        let market = self.spy("1.20", "1.22");
        self.core.to_core().market(Arc::new(market));
        self.laps();
    }
    /// What the strategy makes of a signal whose bar closes now, on the feed as it is.
    pub fn judges(&mut self) -> Result<Passed, Box<Decision>> {
        let market = self.spy("1.20", "1.22");
        judge(&mut self.ids, &market, &self.core.config())
    }
    /// Orders an approved buy, and waits until it works at the broker. One that a crash has kept
    /// from getting there is ordered again, as the owner would.
    pub fn buy(&mut self, buy: &Buy) -> OrderId {
        for _ in 0..2 {
            // The step that has made it can be lost.
            let created = self.tries(buy);
            if let Some(order_id) = created.filter(|id| self.state(*id) == Some(OrderState::Acked))
            {
                return order_id;
            }
        }
        panic!("the order never works");
    }

    /// Orders an approved buy once, and waits until the broker has answered. Gives the order, unless
    /// a crash has lost the step that made it.
    pub fn tries(&mut self, buy: &Buy) -> Option<OrderId> {
        self.is_ready();
        let intent = intent(buy, self.at());
        let intent = match self.has_a_shield {
            true => of_a_strategy(intent, self.entry_timeout_s),
            false => intent,
        };
        let entry = What::Entry {
            approved: Box::new(ApprovedIntent::for_tests(intent)),
            reference: VenueContractRef::new(VenueId::Sim, buy.of, NonZeroU32::MIN).unwrap(),
        };
        let (created, refused) = self.takes(entry);
        assert_eq!(refused, None);
        self.settle();
        created
    }

    /// Nobody orders an entry before the broker has said what is there.
    fn is_ready(&mut self) {
        let state = |it: &Record| match &it.event {
            Event::VenueStateChanged(it) => Some(it.state),
            _ => None,
        };
        for _ in 0..100 {
            if self.records.iter().rev().find_map(state) == Some(VenueState::Ready) {
                return;
            }
            self.wait(SECOND);
        }
        panic!("the venue is never ready");
    }

    pub fn state(&self, order_id: OrderId) -> Option<OrderState> {
        self.account().order(order_id).map(|order| order.state())
    }

    pub fn account(&self) -> &Account {
        self.core.account().unwrap()
    }

    fn at(&self) -> TsNs {
        TsNs(self.start + self.now)
    }

    /// The broker fills so much of an order at this price, whatever the market shows.
    pub fn fill(&mut self, order: OrderId, qty: i64, price: &str) {
        let fill = Fill {
            qty: Qty::new(qty),
            px: px(price),
        };
        self.happens(Act::OrderFilled { order, fill });
    }

    /// One contract of this entry is bought, and the core protects it. Gives how long that took by a
    /// real clock, each from the moment in which the core could see the fill: until the sell was
    /// built, until its record was durable, and until it was handed over.
    pub fn protects(&mut self, entry: OrderId, price: &str) -> [i64; 3] {
        let fill = Fill {
            qty: Qty::new(1),
            px: px(price),
        };
        let act = Act::OrderFilled { order: entry, fill };
        self.line.broker().sim.act(act).unwrap();
        self.stopwatch()
    }

    /// A strategy proposes an entry, and it leaves. Gives the same three times, from the moment in
    /// which the core had the proposal. The order is cancelled afterwards.
    pub fn enters(&mut self) -> [i64; 3] {
        let market = Arc::new(spy_at(&self.registry, "1.20", "1.22", self.at()));
        self.core.to_core().market(Arc::clone(&market));
        self.laps();
        let now = MonoNs(self.now);
        let offer = offer(&mut self.ids, &market, now, self.core.config());
        let decided = self.core.to_core().propose(offer);
        let took = self.stopwatch();
        let decision = decided.unwrap().try_recv().unwrap();
        assert_eq!(decision.outcome, Outcome::Approved);
        self.cancel(self.newest(Side::Buy), CancelCause::Owner);
        self.settle();
        took
    }

    fn stopwatch(&mut self) -> [i64; 3] {
        assert_eq!(self.line.broker().commands(), 0);
        let watch = SystemClock::start();
        self.core.lap().unwrap();
        let built = watch.mono_ns().0;
        let last = handed(&self.store.journal);
        self.store.journal.wait_durable(last).unwrap();
        let durable = watch.mono_ns().0;
        self.core.to_core().answered(Answer::Durable(last));
        self.core.lap().unwrap();
        let sent = watch.mono_ns().0;
        assert_eq!(self.line.broker().commands(), 1);
        self.laps();
        [built, durable, sent]
    }

    /// The owner places a sell at the broker, past the engine.
    pub fn owner_sells(&mut self, qty: u32, limit: &str) -> OrderId {
        let now = self.at();
        let order = OrderId::draw(&mut self.ids, now).unwrap();
        let before: BTreeSet<_> = self.line.broker().orders.keys().cloned().collect();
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
        let broker = self.line.broker();
        let new = broker.orders.keys().filter(|id| !before.contains(*id));
        self.owners.extend(new.cloned());
        order
    }

    /// Something happens at the broker, and the engine hears of it at once.
    pub fn happens(&mut self, act: Act) {
        self.line.broker().sim.act(act).unwrap();
        self.laps();
    }

    /// The connection is lost and is there again after this time, as the adapter builds it up.
    pub fn is_cut_off_for(&mut self, time: Duration, meanwhile: impl FnOnce(&mut Self)) {
        self.happens(Act::ConnectionLost);
        meanwhile(self);
        self.wait(time);
        self.line.broker().sim.connect(None);
        self.laps();
    }

    /// The broker writes this beside each code with which it refuses an order.
    pub fn writes(&mut self, words: &str) {
        self.line.broker().words = Some(words.to_owned());
    }

    /// The broker says how much money the account has now: some came in or went out.
    pub fn has_money(&mut self, dollars: i128) {
        let report = VenueReport::AccountSummary(AccountSummary {
            account: simulated(),
            equity: usd(dollars),
            buying_power: usd(dollars),
            cash: Some(usd(dollars)),
            day_trades_left: None,
            venue_ts: Some(self.at()),
        });
        let event = VenueEvent {
            ts_ns: self.at(),
            mono_ns: MonoNs(self.now),
            report,
        };
        self.line.broker().also.push_back(event);
        self.laps();
    }

    /// How the broker answers from now on.
    pub fn answers(&mut self, answers: Answers) {
        self.line.broker().answers = answers;
    }

    /// The states that the connection to the broker went through, from this record on.
    pub fn venue_states(&self, from: usize) -> Vec<VenueState> {
        let new = self.records.iter().skip(from);
        let states = new.filter_map(|it| match &it.event {
            Event::VenueStateChanged(it) => Some(it.state),
            _ => None,
        });
        states.collect()
    }

    /// Whether each sell was made without the list of the broker's orders, the oldest first.
    pub fn without_list(&self) -> Vec<Option<bool>> {
        let created = self.records.iter().filter_map(|it| match &it.event {
            Event::OrderCreated(it) if it.terms.side == Side::Sell => Some(it.without_list),
            _ => None,
        });
        created.collect()
    }

    /// Orders something about the trade that this order has entered. Gives why it was refused.
    pub fn orders(&mut self, entry: OrderId, what: impl FnOnce(TradeId) -> What) -> Option<String> {
        // The trade that continues it has its fills, and is the one that a page shows.
        let mut trade_id = self.trade_of(entry);
        for record in &self.records {
            match &record.event {
                Event::TradePlanned(it) if it.continuation_of == Some(trade_id) => {
                    trade_id = it.trade_id;
                }
                _ => {}
            }
        }
        self.takes(what(trade_id)).1
    }

    /// The execution at the broker that no order of the engine made, the newest.
    pub fn newest_of_nobody(&self) -> ExecKey {
        let mut all = self.records.iter().rev().filter_map(|it| match &it.event {
            Event::ExecutionConfirmed(it) => match &it.fact {
                BrokerFact::Unmatched(report) => Some(report.key.clone()),
                _ => None,
            },
            _ => None,
        });
        all.next().unwrap()
    }

    /// What becomes of the next call of this kind.
    pub fn fault(&mut self, call: Call, fault: Fault) {
        self.line.broker().sim.fault(call, fault);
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

    /// The owner archives the strategy. The core swaps its plan for the one that follows, in which
    /// the scanner runs on alone (12 §9.5). The records of the archive are those of the definitions,
    /// which no scenario here has. An engine that takes over runs the plan of the start.
    pub fn archives(&mut self) {
        self.runs(without_the_strategy());
    }

    /// The core swaps its plan for this one, as after an archive.
    pub fn runs(&mut self, plan: Plan) {
        let to_core = self.core.to_core().clone();
        let plan = Arc::new(plan);
        let core = &mut self.core;
        thread::scope(|scope| {
            let taken = scope.spawn(move || to_core.activate(plan));
            while !taken.is_finished() {
                core.lap().unwrap();
                thread::yield_now();
            }
            taken.join().unwrap().unwrap();
        });
        self.laps();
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

    /// The owner wants to be out of the trade that this order has entered.
    pub fn flattens(&mut self, entry: OrderId) {
        self.takes(What::Flatten {
            trade_id: self.trade_of(entry),
            is_confirmed: false,
        });
    }

    /// The same at a limit of the owner's own.
    pub fn exits_at(&mut self, entry: OrderId, limit: &str) {
        self.takes(What::LimitExit {
            trade_id: self.trade_of(entry),
            at: LimitAt::Price(px(limit)),
        });
    }

    /// The owner says who manages the trade that this order has entered.
    pub fn sets(&mut self, entry: OrderId, policy: Policy) {
        self.takes(What::Policy {
            trade_id: self.trade_of(entry),
            policy,
        });
    }

    pub fn trade_of(&self, entry: OrderId) -> TradeId {
        let mut created = self.records.iter().filter_map(|it| match &it.event {
            Event::OrderCreated(it) if it.order_id == entry => Some(it.trade_id),
            _ => None,
        });
        created.next().unwrap()
    }

    /// The market shows this bid to the engine. The broker fills an exit only when the test says
    /// so.
    pub fn bids(&mut self, price: &str) {
        let shown = option(self.contract, price, None, self.at());
        self.core.to_core().quote(Arc::new(shown));
        self.laps();
    }

    /// The owner has asked the broker, who has no such order that works.
    pub fn resolves(&mut self, order_id: OrderId) {
        self.takes(What::ResolvedOffPlatform(OrderResolvedOffPlatform {
            order_id,
            broker_reference: "T-1".to_owned(),
            note: String::new(),
        }));
    }

    /// Time passes, and the core makes its laps in it.
    pub fn wait(&mut self, time: Duration) {
        let end = self.now + ns(time);
        while self.now < end {
            let next = (self.now / ns(TICK) + 1) * ns(TICK);
            self.now = next.min(end);
            self.clock.set(self.at(), MonoNs(self.now));
            self.laps();
            self.watch();
        }
    }

    /// Whatever a scenario is about, the sells of the engine at the broker are never for more than
    /// is held there (REQ-PRT-015).
    fn watch(&mut self) {
        let (mut held, mut sells) = (0, 0);
        for (id, order) in &self.line.broker().orders {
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
        if sells <= held.max(0) {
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
        let account = self.account();
        let orders = self.records.iter().filter_map(created);
        let mut states = orders.filter_map(|id| Some(account.order(id)?.state()));
        !self.core.is_waiting()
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

    /// The moment that it is, in seconds since 1970 UTC.
    pub const fn second(&self) -> i64 {
        (self.start + self.now) / 1_000_000_000
    }

    /// The reason that each order of this side was created for (13 §2), the oldest first.
    pub fn purposes(&self, side: Side) -> Vec<String> {
        let created = self.records.iter().filter_map(|it| match &it.event {
            Event::OrderCreated(it) if it.terms.side == side => Some(it),
            _ => None,
        });
        created
            .map(|it| match it.purpose {
                OrderPurpose::Protect(mark) | OrderPurpose::Exit(mark) => mark.to_string(),
                purpose => format!("{purpose:?}"),
            })
            .collect()
    }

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
        let broker = self.line.broker();
        let working = broker.orders.values();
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
    pub fn held_at_broker(&self) -> Option<i64> {
        self.line.broker().held
    }

    /// Every receipt that was issued, the oldest first.
    pub fn receipts(&self) -> Vec<&ReceiptIssued> {
        let issued = self.records.iter().filter_map(|it| match &it.event {
            Event::ReceiptIssued(receipt) => Some(receipt),
            _ => None,
        });
        issued.collect()
    }

    /// What the pages read, from the tables that the journal keeps.
    pub fn reads<T>(&mut self, read: impl FnOnce(&Moment<'_>) -> T) -> T {
        read(&self.store.reader.moment().unwrap())
    }

    /// Every alert that the records raise, with its text as the owner reads it, the oldest first.
    pub fn alerts(&self) -> Vec<Raise> {
        let reader = &self.store.reader;
        let order = |id| {
            let found = reader.alerted_order(id).unwrap()?;
            Some(OrderFacts {
                trade_id: found.trade_id,
                is_entry: found.is_entry,
                side: found.side,
                qty: found.qty,
                exposure: found.exposure,
            })
        };
        let say = |reason: &Reason| Refusal::from(reason.clone()).to_string();
        let at = |at: TsNs| at.0.to_string();
        let known = Known {
            order: &order,
            say: &say,
            at: &at,
        };
        let mut policy = AlertPolicy::default();
        let wishes = self.records.iter().flat_map(|it| policy.wishes(it, &known));
        let raised = wishes.filter_map(|wish| match wish {
            Wish::Raise(raise) => Some(raise),
            Wish::End { .. } => None,
        });
        raised.collect()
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

    /// Each command that has reached the broker, by its kind and its order, the oldest first.
    pub fn got(&self) -> Vec<(&'static str, OrderId)> {
        self.line.broker().got.clone()
    }
    /// The steps that made a record of this type, each with the types of all its records.
    pub fn items_with(&self, kind: &str) -> Vec<Vec<String>> {
        let items = self.items.iter();
        let items = items.filter(|item| item.iter().any(|it| it == kind));
        items.cloned().collect()
    }

    /// The journal as the file has it, after the engine has ended. While anybody reads, the last
    /// records stay in the log beside the file.
    pub fn file(self) -> Vec<u8> {
        let Self { core, store, .. } = self;
        drop((core, store.reader));
        store.journal.shutdown().unwrap();
        let file = fs::read(store.data.intellect_db()).unwrap();
        assert!(!store.data.intellect_db().with_extension("db-wal").exists());
        file
    }

    // The laps of the core, and its end.

    /// One input that nobody can ask of the core yet, and the laps after it. Gives the order that it
    /// has made, or why it did not.
    fn takes(&mut self, what: What) -> (Option<OrderId>, Option<String>) {
        let known = self.records.len();
        let refused = self.core.takes(what).unwrap();
        self.goes_on();
        let made = self.records.get(known..).unwrap_or_default();
        let created = made.iter().find_map(created);
        self.laps();
        (created, refused)
    }

    /// Laps until nothing more comes of them at this time.
    fn laps(&mut self) {
        loop {
            let known = self.records.len();
            self.core.lap().unwrap();
            self.goes_on();
            if self.records.len() == known {
                return;
            }
        }
    }

    /// Writes what the core has made since the last time, tells it, and lets go what it has sent.
    /// Here the engine ends when it is to end in one of these records.
    fn goes_on(&mut self) {
        let last = handed(&self.store.journal);
        self.store.journal.wait_durable(last).unwrap();
        let known = self.records.len();
        let new = self.store.after(known);
        assert_eq!((known + new.len()) as u64, last);
        self.records.extend(new);
        let first = known as u64 + 1;
        let crash = self.crash.take_if(|it| (first..=last).contains(&it.at));
        if let Some(Crash { at, how }) = crash {
            let item = self.item_of(at, last);
            self.ends(item, how);
            if self.twice {
                self.restart();
            }
        } else {
            self.sort_into_items(known);
            self.line.broker().deliver(|_| true);
            self.core.to_core().answered(Answer::Durable(last));
        }
    }

    /// The numbers of the first and the last record of the step that has made the record `at`.
    fn item_of(&self, at: u64, last: u64) -> (u64, u64) {
        let first = (1..=at).rev().find(|seq| self.is_first(*seq)).unwrap();
        let next = (at + 1..=last).find(|seq| self.is_first(*seq));
        (first, next.map_or(last, |next| next - 1))
    }

    fn is_first(&self, seq: u64) -> bool {
        let record = &self.records[seq as usize - 1];
        self.ids.is_first(seq, record.event_id)
    }

    fn sort_into_items(&mut self, known: usize) {
        for at in known..self.records.len() {
            if self.is_first(at as u64 + 1) {
                self.items.push(Vec::new());
            }
            let short = in_short(&self.records[at].event);
            self.items.last_mut().unwrap().push(short);
        }
    }

    /// The engine ends when it has done all that it had to, and another one takes over.
    pub fn restart(&mut self) {
        let last = self.records.len() as u64;
        self.ends((last + 1, last), End::After);
        self.laps();
    }

    /// The engine ends in the step that has made these records, and another one takes over what the
    /// journal has by then.
    fn ends(&mut self, (first, last): (u64, u64), how: End) {
        let known = self.items.iter().map(Vec::len).sum::<usize>() + 1;
        let stays = match how {
            End::Before | End::Sent => first - 1,
            End::After => last,
        };
        self.records.truncate(stays as usize);
        self.sort_into_items(known);
        // What a step sends goes before its records are handed over.
        self.line.broker().deliver(|after| match how {
            End::Before | End::After => after < first - 1,
            End::Sent => after < first,
        });
        self.store.journal.shutdown().unwrap();
        {
            let mut broker = self.line.broker();
            broker.sim.act(Act::ConnectionLost).unwrap();
            while broker.says().is_some() {}
        }
        self.store = Store::with(&self.records);
        assert_eq!(self.store.after(0), self.records);
        self.ids.follows(Arc::clone(&self.store.journal));
        self.line.follows(Arc::clone(&self.store.journal));
        self.core = begin(
            &self.registry,
            &self.clock,
            &self.ids,
            &self.line,
            &self.store,
            &self.changes,
            Some((&self.records, self.entry_timeout_s)),
        );
        self.goes_on();
    }
}

/// What came of a proposal.
pub struct Proposed {
    /// What each gate has compared, in their order.
    pub gates: Vec<GateRecord>,
    /// `None`: it was not approved.
    pub order_id: Option<OrderId>,
    pub outcome: Outcome,
}

/// The core on this journal. `before`: what an engine before it has written there, and how long an
/// entry of a strategy waits, in seconds.
fn begin(
    registry: &Registry,
    clock: &Arc<VirtualClock>,
    ids: &Ids,
    line: &Line,
    store: &Store,
    changes: &BTreeMap<String, SettingValue>,
    before: Option<(&[Record], u32)>,
) -> ByHand {
    let core = ByHand::start(Run {
        clock: Arc::<VirtualClock>::clone(clock) as Arc<dyn Clock>,
        ids: Box::new(ids.clone()),
        ids_of_the_modes: Box::new(ids.clone()),
        reader: Reader::open(&store.data).unwrap(),
        journal: Arc::clone(&store.journal),
        venue: Box::new(line.clone()),
        account: simulated(),
        stands_for: STANDS_FOR,
        restored: before.map(|(records, timeout_s)| restored(registry, records, timeout_s)),
        last_recorded: before.and_then(|(records, _)| last_number(records)),
        changes: changes.clone(),
        plan: Arc::new(plan()),
    });
    core.unwrap()
}

fn restored(registry: &Registry, records: &[Record], timeout_s: u32) -> Restored {
    let timeout = Duration::from_secs(timeout_s.into());
    let lent = Lent {
        series: &|id, version| series(registry, id, version),
        // The one of every proposal here.
        entry_timeout: &|_| Some(timeout),
    };
    let restored = Account::restored(simulated(), records.to_vec(), &lent).unwrap();
    assert_eq!(restored.differences(), []);
    restored
}

fn series(
    registry: &Registry,
    id: &ContractId,
    version: NonZeroU32,
) -> Result<OptionSeries, Reason> {
    let series = registry.series_version(id.underlying(), id.class(), id.expiry(), version);
    series.map_err(|refusal| refusal.reason())
}

/// The order that this record has created.
fn created(record: &Record) -> Option<OrderId> {
    match &record.event {
        Event::OrderCreated(created) => Some(created.order_id),
        _ => None,
    }
}

/// The highest number of an order that the journal has.
fn last_number(records: &[Record]) -> Option<NativeId> {
    let numbers = records.iter().filter_map(|it| match &it.event {
        Event::OrderCreated(created) => created.identity.native_order_id.clone(),
        _ => None,
    });
    numbers.max_by_key(|id| id.to_string().parse::<u64>().unwrap())
}

fn in_short(event: &Event) -> String {
    match event {
        Event::TradeStateChanged(changed) => changed.state.to_string(),
        Event::ProtectionChanged(changed) => changed.state.to_string(),
        event => format!("{:?}", event.event_type()),
    }
}

/// Of the one decision that every ticket here names.
fn decision_id() -> DecisionId {
    let bytes = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc5_u128.to_be_bytes();
    DecisionId::from_bytes(bytes).unwrap()
}

/// The decision that a ticket names is in the journal before its trade is. The entries of the owner
/// write one for each order (M1-43); here one stands for all of them.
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

/// The same buy as the strategy of the plan proposes it with the Day Shield. The core cancels the
/// entry of one that the plan does not run.
fn of_a_strategy(intent: Intent, timeout_s: u32) -> Intent {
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
                id: STRATEGY.parse().unwrap(),
                version: DefinitionVersion::FIRST,
            },
            scanner: ScannerRef {
                id: SCANNER.parse().unwrap(),
                version: DefinitionVersion::FIRST,
            },
            config,
            contract: ticket.contract,
            series_version: ticket.series_version,
            entry: EntryTerms {
                basis: EntryBasis::Bid,
                limit,
                timeout_s,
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
