//! `SimBroker`: the simulated broker with the one fill model (33 §2). Replay, backtest, Dry Run and
//! simulated manual orders all trade with it, through the port of a real venue.
//!
//! It draws nothing at random and reads no clock but the injected one. Whatever it does happens at
//! its own time, however late the engine asks for it. So equal commands, quotes and times give equal
//! reports (33 §1).

mod account;
mod faults;
mod fill;
mod orders;

#[cfg(any(test, feature = "faults-for-tests"))]
pub use faults::{Act, ActError, Call, Fault, Withheld};

use crate::venue::ExecutionVenue;
use account::{Account, Position};
use faults::{Call as Kind, Fate, Faults};
use fill::{Open, Shown};
use intellect_core::contract::{ContractId, ExpiryDate, Holding, OptionSeries};
use intellect_core::enums::Side;
use intellect_core::fees::{FeeSchedule, Fill};
use intellect_core::id::OrderId;
use intellect_core::market_types::OptionState;
use intellect_core::num::{Money, Multiplier, Px, Qty};
use intellect_core::scope::{AccountRef, ExecKey, OptionClass};
use intellect_core::time::{Clock, MonoNs, TsNs};
use intellect_core::trading_types::{
    AccountSummary, ClientRef, ConnectionChange, DurableCommand, ExecutionReport, ExpiryOutcome,
    ExpiryReport, FeeReport, NativeId, NativeOrderIdentity, OrderContract, OrderLookup,
    OrderReport, OrderTerms, PositionReport, QuestionNo, ReplaceMode, ReportedContract,
    ReportedIds, ReportedStatus, VenueCapabilities, VenueCommand, VenueEvent, VenueOrder,
    VenueQuery, VenueReport, VenueText,
};
use orders::{Listed, Order, Refusal, with_code};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::error::Error;
use std::fmt;
use std::num::NonZeroU32;
use std::sync::Arc;

/// Why something was refused that is no command of the engine. A command is refused by a report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimError {
    /// A run needs a starting capital above zero. There is no default (33 §5).
    NoCapital,
    /// The position is zero, larger than any order, or it cost less than nothing.
    NotAPosition,
    /// The account has this position already, so it would count twice.
    AlreadyHeld,
    NotListed,
    /// The settlement value of the series is not taken yet.
    NotSettledYet,
    /// The settlement price is not above zero, or no amount can hold what it gives.
    NotASettlement,
}

impl fmt::Display for SimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoCapital => "a simulated run needs a starting capital above zero",
            Self::NotAPosition => "no position has such a quantity or such a cost",
            Self::AlreadyHeld => "the simulated account has this position already",
            Self::NotListed => "the simulated broker does not list this series",
            Self::NotSettledYet => "the settlement value of the series is not taken yet",
            Self::NotASettlement => "the settlement price gives no amount",
        })
    }
}

impl Error for SimError {}

/// What a run says about its simulated broker.
#[derive(Clone, Debug)]
pub struct SimSettings {
    pub account: AccountRef,
    /// Typed for the run, and recorded with it by whoever starts it (33 §5).
    pub starting_capital: Money,
    /// `sim.slippage_ticks`.
    pub slippage_ticks: u32,
    /// `sim.latency_ms`.
    pub latency_ms: u32,
    /// Those of the broker that it stands for.
    pub capabilities: VenueCapabilities,
}

/// The session of the engine at this broker.
const SESSION: &str = "SIM";

/// One moment on both clocks. A delay is counted on the monotonic one, the end of a session on the
/// other.
#[derive(Clone, Copy, Debug)]
struct Moment {
    ts: i64,
    mono: i64,
}

impl Moment {
    const fn later(self, ns: i64) -> Self {
        Self {
            ts: self.ts.saturating_add(ns),
            mono: self.mono.saturating_add(ns),
        }
    }
}

/// What is on its way and takes effect at its time.
enum UnderWay {
    Command(DurableCommand),
    Question(VenueQuery),
    /// The order that takes the place of one that its broker has cancelled for a change.
    Replacement {
        index: usize,
        terms: OrderTerms,
    },
}

#[cfg_attr(
    not(feature = "faults-for-tests"),
    doc = "
What goes wrong here can be ordered with its feature only:

```compile_fail
use adapters::sim::{Act, SimBroker};

fn lose_the_connection(broker: &mut SimBroker) {
    let _ = broker.act(Act::ConnectionLost);
}
```
"
)]
pub struct SimBroker {
    settings: SimSettings,
    clock: Arc<dyn Clock>,
    /// Of what was before nothing is known here.
    started: i64,
    connected: bool,
    /// The highest native order id that was given or that the journal has.
    last_number: u64,
    /// How often an order has got a client reference.
    references: HashMap<OrderId, u64>,
    listed: Vec<Arc<Listed>>,
    shown: HashMap<ContractId, Shown>,
    /// In the order in which they came, which is that in which they fill.
    orders: Vec<Order>,
    executions: Vec<ExecutionReport>,
    fees: Vec<FeeReport>,
    account: Account,
    /// By the time at which it takes effect, and of the same time by the order of the calls.
    under_way: BTreeMap<(i64, u64), (Moment, UnderWay, Fate)>,
    calls: u64,
    events: VecDeque<VenueEvent>,
    faults: Faults,
}

impl SimBroker {
    pub fn new(settings: SimSettings, clock: Arc<dyn Clock>) -> Result<Self, SimError> {
        if settings.starting_capital.micros() <= 0 {
            return Err(SimError::NoCapital);
        }
        Ok(Self {
            started: clock.ts_ns().0,
            connected: false,
            last_number: 0,
            references: HashMap::new(),
            listed: Vec::new(),
            shown: HashMap::new(),
            orders: Vec::new(),
            executions: Vec::new(),
            fees: Vec::new(),
            account: Account::new(settings.starting_capital),
            under_way: BTreeMap::new(),
            calls: 0,
            events: VecDeque::new(),
            faults: Faults::default(),
            settings,
            clock,
        })
    }

    /// Lists a series with the fee table of the broker that this one stands for. An order on any
    /// other series, or on another version of its record, is refused. A version that is listed again
    /// counts with its new fee table.
    pub fn list(&mut self, series: OptionSeries, fees: FeeSchedule) {
        let id =
            |series: &OptionSeries| (series.class.clone(), series.expiry, series.series_version);
        self.listed
            .retain(|listed| id(&listed.series) != id(&series));
        self.listed.push(Arc::new(Listed { series, fees }));
    }

    /// Takes over what the market shows of a contract. It has to come with every change of the
    /// quote and of its verdict, because an order fills on the last one that came.
    pub fn quote(&mut self, state: &OptionState) {
        let at = self.advance();
        let shown = self.shown.entry(state.contract.clone()).or_default();
        shown.update(state);
        for index in 0..self.orders.len() {
            let order = self.orders.get(index);
            if order.is_some_and(|order| order.contract_id == state.contract) {
                self.trade(index, at, true);
            }
        }
    }

    /// Takes over a position that the account had before this broker was made: the open positions of
    /// the DRY book after a restart. Its cost is in the starting capital and no longer in the cash.
    /// The series of a contract has to be listed before.
    pub fn hold(&mut self, holding: Holding, qty: Qty, cost: Px) -> Result<(), SimError> {
        self.advance();
        let fits = qty.get() != 0 && qty.get().unsigned_abs() <= u32::MAX.into();
        if !fits || cost.micros() < 0 {
            return Err(SimError::NotAPosition);
        }
        if self.account.qty(&holding) != 0 {
            return Err(SimError::AlreadyHeld);
        }
        let multiplier = match &holding {
            Holding::Contract(contract) => {
                let listed = self.latest(contract.class(), contract.expiry());
                listed.ok_or(SimError::NotListed)?.series.multiplier
            }
            Holding::DeliveredStock(_) => Multiplier::new(1),
        };
        let (side, qty) = if qty.get() > 0 {
            (Side::Buy, qty.get())
        } else {
            (Side::Sell, -qty.get())
        };
        let opened = Fill {
            qty: Qty::new(qty),
            px: cost,
        };
        let held = self.account.trade(&holding, multiplier, side, opened);
        held.map_err(|_| SimError::NotAPosition)
    }

    /// Every listed series in which something is held.
    pub fn held(&self) -> Vec<OptionSeries> {
        let positions = self.account.positions().iter();
        let holds = |listed: &Listed| {
            positions.clone().any(|position| match &position.holding {
                Holding::Contract(contract) => listed.holds(contract),
                Holding::DeliveredStock(_) => false,
            })
        };
        let held = self.listed.iter().filter(|listed| holds(listed));
        held.map(|listed| listed.series.clone()).collect()
    }

    /// Ends every position of a series at the settlement price of its underlying (09 §5a).
    pub fn settle(
        &mut self,
        class: &OptionClass,
        expiry: ExpiryDate,
        price: Px,
    ) -> Result<(), SimError> {
        let at = self.advance();
        let listed = self.latest(class, expiry).cloned();
        let listed = listed.ok_or(SimError::NotListed)?;
        if at.ts < listed.series.times.settlement().0 {
            return Err(SimError::NotSettledYet);
        }
        if price.micros() <= 0 {
            return Err(SimError::NotASettlement);
        }
        let mut account = self.account.clone();
        let (mut changed, mut reports) = (Vec::new(), Vec::new());
        for position in self.account.positions() {
            let Holding::Contract(contract) = &position.holding else {
                continue;
            };
            if !listed.holds(contract) {
                continue;
            }
            let outcome = account.expire(contract, &listed.series, price);
            let outcome = outcome.map_err(|_| SimError::NotASettlement)?;
            let fee = match outcome {
                ExpiryOutcome::Worthless => Money::from_micros(0, listed.fees.exercise.currency()),
                _ => listed.fees.exercise,
            };
            let charged = account.charge(fee);
            charged.map_err(|_| SimError::NotASettlement)?;
            // A contract expires once, so no other event has this id.
            let id = format!("{contract}.expiry");
            let key = self.key(&id).ok_or(SimError::NotASettlement)?;
            reports.push(VenueReport::Expiry(ExpiryReport {
                key: key.clone(),
                contract: reported(&position.holding),
                qty: position.qty(),
                outcome,
                venue_ts: Some(TsNs(at.ts)),
            }));
            reports.push(VenueReport::Fees(FeeReport {
                key,
                commission: fee,
                exchange: None,
            }));
            changed.push(position.holding.clone());
        }
        if changed.is_empty() {
            return Ok(());
        }
        let stock = Holding::DeliveredStock(listed.series.underlying);
        if account.qty(&stock) != self.account.qty(&stock) {
            changed.push(stock);
        }
        self.account = account;
        for report in reports {
            self.tell(at, report);
        }
        self.tell_account(at, &changed);
        Ok(())
    }

    /// A series in the version that was listed last.
    fn latest(&self, class: &OptionClass, expiry: ExpiryDate) -> Option<&Arc<Listed>> {
        let same =
            |listed: &&Arc<Listed>| listed.series.class == *class && listed.series.expiry == expiry;
        self.listed.iter().rev().find(same)
    }

    /// Lets everything happen that is due by now, each at its own time.
    fn advance(&mut self) -> Moment {
        let now = Moment {
            ts: self.clock.ts_ns().0,
            mono: self.clock.mono_ns().0,
        };
        loop {
            let first = self.under_way.first_key_value();
            let due = first.map(|((mono, _), _)| *mono);
            let due = due.filter(|due| *due <= now.mono);
            match (due, self.end_of_trading(now)) {
                // At one and the same moment the end comes first: a series no longer trades then.
                (Some(due), end) if end.is_none_or(|end| due < end.mono) => {
                    if let Some((_, (at, what, fate))) = self.under_way.pop_first() {
                        self.arrive(at, what, fate);
                    }
                }
                (_, Some(end)) => self.expire(end),
                (_, None) => return now,
            }
        }
    }

    /// The first moment up to now at which an order has to end with its session.
    fn end_of_trading(&self, now: Moment) -> Option<Moment> {
        let working = self.orders.iter().filter(|order| order.works());
        let ts = working.filter_map(last_trade).min()?;
        (ts <= now.ts).then(|| Moment {
            ts,
            mono: now.mono - (now.ts - ts),
        })
    }

    fn expire(&mut self, end: Moment) {
        for index in 0..self.orders.len() {
            if let Some(order) = self.orders.get_mut(index)
                && order.works()
                && last_trade(order).is_some_and(|last| last <= end.ts)
            {
                order.status = ReportedStatus::Expired;
                self.tell_order(end, index, false);
            }
        }
    }

    fn call(&mut self, kind: Kind, what: UnderWay) {
        let now = self.advance();
        let fate = self.faults.next(kind);
        if self.connected && fate.arrives {
            let at = now.later(self.latency()).later(fate.late_ns);
            self.start(at, what, fate);
        }
    }

    fn latency(&self) -> i64 {
        i64::from(self.settings.latency_ms) * 1_000_000
    }

    fn start(&mut self, at: Moment, what: UnderWay, fate: Fate) {
        self.calls += 1;
        self.under_way
            .insert((at.mono, self.calls), (at, what, fate));
    }

    fn arrive(&mut self, at: Moment, what: UnderWay, fate: Fate) {
        match what {
            UnderWay::Command(durable) => match durable.command() {
                VenueCommand::Place {
                    order,
                    contract,
                    terms,
                } => self.place(at, (order, contract, *terms), fate),
                VenueCommand::Cancel { order } => self.cancel(at, order, fate),
                VenueCommand::Replace {
                    order,
                    contract,
                    terms,
                } => self.replace(at, (order, contract, *terms), fate),
            },
            UnderWay::Question(query) if fate.answered => {
                self.answer(at, &query, fate.refusal.is_some());
            }
            UnderWay::Question(_) => {}
            UnderWay::Replacement { index, terms } => {
                if let Some(order) = self.orders.get_mut(index)
                    && order.works()
                {
                    order.add_host_id();
                    self.change(at, index, terms, fate);
                }
            }
        }
    }

    fn place(
        &mut self,
        at: Moment,
        (sent, contract, terms): (&VenueOrder, &OrderContract, OrderTerms),
        fate: Fate,
    ) {
        if self.find(sent).is_some() {
            // The order that has the id may still work, so nothing here may say that it has ended.
            let why = orders::DUPLICATE_ORDER_ID;
            self.refuse(at, sent, (ReportedStatus::Unlisted, why), fate);
            return;
        }
        let mut listed = self.listed.iter();
        let listed = listed.find(|listed| {
            let version = listed.series.series_version;
            listed.holds(&contract.contract_id) && version == contract.series_version
        });
        let refusal = fate.refusal.or(match listed {
            _ if sent.account != self.settings.account => Some(orders::WRONG_ACCOUNT),
            None => Some(orders::NOT_LISTED),
            Some(listed) if at.ts >= listed.series.times.last_trade().0 => {
                Some(orders::NOT_TRADING)
            }
            Some(listed) if !listed.takes(terms.price) => Some(orders::PRICE_OFF_TICK),
            Some(_) => None,
        });
        let listed = listed.cloned();
        // The broker that is made after a restart counts from one again, so its numbers have the time
        // at which it was made.
        let stem = format!("V{}-{}", self.started, self.orders.len() + 1);
        let mut order = Order {
            order_id: sent.order_id,
            ours: sent.identity.connection.to_string() == SESSION,
            account: sent.account.clone(),
            ids: ReportedIds {
                connection: Some(sent.identity.connection.clone()),
                native_order_id: sent.identity.native_order_id.clone(),
                host_ids: Vec::new(),
                client_ref: sent.identity.client_ref.clone(),
            },
            stem,
            contract_id: contract.contract_id.clone(),
            native: contract.reference.native_id().to_owned(),
            listed,
            terms,
            placed: TsNs(at.ts),
            fills: Vec::new(),
            status: ReportedStatus::Working,
            refusal: None,
            between: false,
        };
        order.add_host_id();
        if let Some(why) = refusal {
            order.reject(self.settings.account.venue(), why);
        }
        let index = self.orders.len();
        self.orders.push(order);
        if fate.answered {
            self.tell_order(at, index, fate.is_answer);
        }
        self.trade(index, at, false);
    }

    fn cancel(&mut self, at: Moment, sent: &VenueOrder, fate: Fate) {
        let found = fate.refusal.map_or_else(|| self.working(sent), Err);
        match found {
            Ok(index) => {
                if let Some(order) = self.orders.get_mut(index) {
                    order.status = ReportedStatus::Cancelled;
                }
                if fate.answered {
                    self.tell_order(at, index, fate.is_answer);
                }
            }
            Err(why) => self.refuse(at, sent, (ReportedStatus::CancelRefused, why), fate),
        }
    }

    fn replace(
        &mut self,
        at: Moment,
        (sent, contract, terms): (&VenueOrder, &OrderContract, OrderTerms),
        fate: Fate,
    ) {
        let found = fate
            .refusal
            .map_or_else(|| self.changeable(sent, contract, terms), Err);
        match found {
            Ok(index) if self.settings.capabilities.replace_mode == ReplaceMode::AtomicAmend => {
                self.change(at, index, terms, fate);
            }
            Ok(index) => {
                if let Some(order) = self.orders.get_mut(index) {
                    order.between = true;
                }
                let there = at.later(self.latency());
                self.start(there, UnderWay::Replacement { index, terms }, fate);
            }
            Err(why) => self.refuse(at, sent, (ReportedStatus::ChangeRefused, why), fate),
        }
    }

    fn changeable(
        &self,
        sent: &VenueOrder,
        contract: &OrderContract,
        terms: OrderTerms,
    ) -> Result<usize, Refusal> {
        if self.settings.capabilities.replace_mode == ReplaceMode::CancelThenPlace {
            return Err(orders::CHANGE_NOT_SUPPORTED);
        }
        let index = self.working(sent)?;
        let order = self.orders.get(index).ok_or(orders::NO_SUCH_ORDER)?;
        let takes = |listed: &Arc<Listed>| listed.takes(terms.price);
        if order.between {
            Err(orders::CHANGE_UNDER_WAY)
        } else if order.contract_id != contract.contract_id || order.terms.side != terms.side {
            Err(orders::NOT_THE_SAME_ORDER)
        } else if !order.listed.as_ref().is_some_and(takes) {
            Err(orders::PRICE_OFF_TICK)
        } else if i64::from(terms.qty.get()) < order.filled() {
            Err(orders::QUANTITY_BELOW_FILLED)
        } else {
            Ok(index)
        }
    }

    /// The change takes effect: the order comes to the market with its new terms.
    fn change(&mut self, at: Moment, index: usize, terms: OrderTerms, fate: Fate) {
        if let Some(order) = self.orders.get_mut(index) {
            order.terms = terms;
            order.between = false;
            if order.filled() == order.qty() {
                order.status = ReportedStatus::Filled;
            }
        }
        if fate.answered {
            self.tell_order(at, index, fate.is_answer);
        }
        self.trade(index, at, false);
    }

    /// Lets an order trade with what the market shows, if it can.
    fn trade(&mut self, index: usize, at: Moment, rests: bool) {
        let Some(order) = self.orders.get(index) else {
            return;
        };
        let (Some(listed), Some(shown)) = (&order.listed, self.shown.get(&order.contract_id))
        else {
            return;
        };
        if !order.works() || order.between {
            return;
        }
        let side = order.terms.side;
        let open = Open {
            side,
            price: order.terms.price,
            left: Qty::new(order.qty() - order.filled()),
            rests,
        };
        let grid = &listed.series.tick_grid;
        let Some(fill) = shown.fill(&open, grid, self.settings.slippage_ticks) else {
            return;
        };
        let contract = order.contract_id.clone();
        if self.execute(index, fill, at).is_some()
            && let Some(shown) = self.shown.get_mut(&contract)
        {
            shown.take(side, fill.qty);
        }
    }

    /// Books an execution and tells of it. `None` when no amount can hold it, and then nothing has
    /// happened.
    fn execute(&mut self, index: usize, fill: Fill, at: Moment) -> Option<()> {
        let order = self.orders.get(index)?;
        let listed = order.listed.as_ref()?;
        let holding = Holding::Contract(order.contract_id.clone());
        let (side, multiplier) = (order.terms.side, listed.series.multiplier);
        let held = self.account.qty(&holding);
        let closes = match side {
            Side::Buy => held <= -fill.qty.get(),
            Side::Sell => held >= fill.qty.get(),
        };
        let fees = &listed.fees;
        // An execution that the venue took back keeps its number and is no fill any more. One that
        // closed for nothing is none for the least and the most that an order costs.
        let counts = |(fill, closed): &&(Fill, bool)| {
            fill.qty.get() > 0 && !(*closed && fees.closing_is_free)
        };
        let earlier = order.fills.iter().filter(counts);
        let earlier: Vec<Fill> = earlier.map(|(fill, _)| *fill).collect();
        let fees = fees.of_execution((side, closes), multiplier, &earlier, fill);
        let fees = fees.ok()?;
        let mut account = self.account.clone();
        account.trade(&holding, multiplier, side, fill).ok()?;
        account.charge(fees.commission).ok()?;
        account.charge(fees.exchange).ok()?;
        let part = order.fills.len();
        let key = self.key(&format!("{}.{}", order.stem, part + 1))?;
        self.account = account;
        let order = self.orders.get_mut(index)?;
        order.fills.push((fill, closes));
        let completes = order.filled() >= order.qty();
        if completes {
            order.status = ReportedStatus::Filled;
        }
        let tells = completes || order.works();
        let report = ExecutionReport {
            key: key.clone(),
            ids: order.ids.clone(),
            contract: order.contract(),
            side,
            qty: fill.qty,
            px: fill.px,
            venue_ts: Some(TsNs(at.ts)),
        };
        self.tell_execution(at, report.clone());
        self.executions.push(report);
        self.tell_fees(
            at,
            FeeReport {
                key,
                commission: fees.commission,
                exchange: Some(fees.exchange),
            },
        );
        // An order that had ended before stays as it was, unless this completes it.
        if tells {
            self.tell_order(at, index, false);
        }
        self.tell_account(at, &[holding]);
        Some(())
    }

    fn answer(&mut self, at: Moment, query: &VenueQuery, names_nothing: bool) {
        let account = self.settings.account.clone();
        let known = self.settings.capabilities.knows_ended_orders;
        let stated = |order: &&Order| !names_nothing && (known || order.works());
        let (no, report) = match query {
            VenueQuery::Order { no, order } => {
                let report = OrderReport {
                    answer_to: Some(*no),
                    ..self.look_up(at, order, names_nothing)
                };
                (*no, VenueReport::Order(report))
            }
            VenueQuery::Orders { no, account: asked } if *asked == account => {
                let report = VenueReport::Orders {
                    answer_to: *no,
                    orders: self
                        .orders
                        .iter()
                        .filter(|order| order.account == account)
                        .filter(stated)
                        // The question is about no order, and the ids say whose it is.
                        .map(|order| self.report(order, at))
                        .collect(),
                    account,
                };
                (*no, report)
            }
            VenueQuery::Positions { no, account: asked } if *asked == account => {
                let report = VenueReport::Positions {
                    answer_to: Some(*no),
                    account,
                    positions: self
                        .account
                        .ever_held()
                        .iter()
                        .filter(|_| !names_nothing)
                        .map(|holding| self.position(holding))
                        .collect(),
                };
                (*no, report)
            }
            VenueQuery::AccountSummary(asked) if *asked == account && !names_nothing => {
                let summary = self.summary(at);
                self.tell(at, summary);
                return;
            }
            VenueQuery::Executions {
                no,
                account: asked,
                since,
            } if *asked == account => {
                self.answer_executions(at, *no, *since, names_nothing);
                return;
            }
            // Nothing is known of another account, and an empty answer would say that it is empty.
            _ => return,
        };
        self.tell_answer(at, no, report);
    }

    /// The fees come with the executions, because a lost report can be one of a fee.
    fn answer_executions(&mut self, at: Moment, no: QuestionNo, since: TsNs, names_nothing: bool) {
        let since = TsNs(since.0.max(self.started));
        let executions = self.executions.iter();
        let executions: Vec<_> = executions
            .filter(|report| !names_nothing && report.venue_ts.is_some_and(|ts| ts.0 >= since.0))
            .cloned()
            .collect();
        let of_these = |fees: &&FeeReport| {
            let mut executions = executions.iter();
            executions.any(|report| report.key.native_exec_id() == fees.key.native_exec_id())
        };
        let fees: Vec<_> = self.fees.iter().filter(of_these).cloned().collect();
        let report = VenueReport::Executions {
            answer_to: no,
            account: self.settings.account.clone(),
            since,
            executions,
        };
        self.tell_answer(at, no, report);
        if self.faults.late_fees.is_none() {
            for fees in fees {
                self.tell(at, VenueReport::Fees(fees));
            }
        }
    }

    /// Finds one order by the id that this kind of venue is certified for (05 §1a).
    fn look_up(&self, at: Moment, asked: &VenueOrder, names_nothing: bool) -> OrderReport {
        let capabilities = &self.settings.capabilities;
        let (lookup, known) = (capabilities.lookup, capabilities.knows_ended_orders);
        let mut orders = self.orders.iter().filter(|order| known || order.works());
        let found = orders.find(|order| is_named(lookup, &order.ids, asked) == Some(true));
        if let Some(order) = found.filter(|_| !names_nothing) {
            return OrderReport {
                order_id: Some(asked.order_id),
                ..self.report(order, at)
            };
        }
        // Only who would know the order can say that it never came: not without an id to go by, and
        // not of a time before this broker was made.
        let has_id = is_named(lookup, &ReportedIds::default(), asked).is_some();
        let since = drawn_at_ms(asked.order_id) >= self.started / 1_000_000;
        let proven = known && has_id && since && !names_nothing;
        OrderReport {
            status: if proven {
                ReportedStatus::NotAccepted
            } else {
                ReportedStatus::NotFound
            },
            ..unknown(asked, at)
        }
    }

    /// The order that a command names, by whatever id it has.
    fn find(&self, sent: &VenueOrder) -> Option<usize> {
        let same = |lookup, order: &Order| is_named(lookup, &order.ids, sent) == Some(true);
        self.orders.iter().position(|order| {
            same(OrderLookup::ByNativeId, order)
                || same(OrderLookup::ByClientRef, order)
                || same(OrderLookup::ByHostId, order)
        })
    }

    fn working(&self, sent: &VenueOrder) -> Result<usize, Refusal> {
        let index = self.find(sent).ok_or(orders::NO_SUCH_ORDER)?;
        let works = self.orders.get(index).is_some_and(Order::works);
        works.then_some(index).ok_or(orders::ORDER_ENDED)
    }

    fn next_number(&mut self) -> Option<String> {
        self.last_number = self.last_number.checked_add(1)?;
        Some(self.last_number.to_string())
    }

    fn key(&self, id: &str) -> Option<ExecKey> {
        ExecKey::new(self.settings.account.clone(), id, NonZeroU32::MIN).ok()
    }

    fn report(&self, order: &Order, at: Moment) -> OrderReport {
        let mut report = order.report(TsNs(at.ts));
        report.filled = report.filled.filter(|_| !self.faults.quantities_withheld);
        report
    }

    fn position(&self, holding: &Holding) -> PositionReport {
        let held = self.account.position(holding);
        PositionReport {
            contract: reported(holding),
            qty: held.map_or(Qty::new(0), Position::qty),
            avg_cost: held.and_then(Position::cost),
        }
    }

    fn summary(&self, at: Moment) -> VenueReport {
        VenueReport::AccountSummary(AccountSummary {
            account: self.settings.account.clone(),
            equity: self.account.equity(),
            buying_power: self.account.cash(),
            cash: Some(self.account.cash()),
            day_trades_left: None,
            venue_ts: Some(TsNs(at.ts)),
        })
    }

    /// Commands that are under way still arrive. The answers to the questions of this connection come
    /// to nobody.
    fn disconnect(&mut self) {
        self.connected = false;
        self.faults.disconnect();
        self.under_way.retain(|_, (_, what, fate)| {
            fate.is_answer = false;
            !matches!(what, UnderWay::Question(_))
        });
    }

    /// Sends a report, if there is somebody to take it.
    fn tell(&mut self, at: Moment, report: VenueReport) {
        if !self.connected {
            return;
        }
        match self.faults.held_back(&report) {
            Some(waiting) => waiting.push(report),
            None => self.events.push_back(event(at, report)),
        }
    }

    fn tell_answer(&mut self, at: Moment, no: QuestionNo, report: VenueReport) {
        self.faults.remember_answer(no, &report);
        self.tell(at, report);
    }

    fn tell_connection(&mut self, at: Moment, change: ConnectionChange) {
        let venue = self.settings.account.venue();
        let report = VenueReport::Connection { venue, change };
        self.events.push_back(event(at, report));
    }

    fn tell_order(&mut self, at: Moment, index: usize, is_answer: bool) {
        if let Some(order) = self.orders.get(index) {
            let report = self.streamed(order, at, is_answer);
            self.tell_report(at, order.order_id, report);
        }
    }

    /// The answer to a command names the order of the engine. What comes by itself does so only when
    /// the venue sends the reference of the engine along.
    fn streamed(&self, order: &Order, at: Moment, is_answer: bool) -> OrderReport {
        let named = order.ours && (is_answer || self.sends_references());
        OrderReport {
            order_id: named.then_some(order.order_id),
            ..self.report(order, at)
        }
    }

    fn sends_references(&self) -> bool {
        self.settings.capabilities.lookup == OrderLookup::ByClientRef
    }

    fn tell_report(&mut self, at: Moment, order_id: OrderId, report: OrderReport) {
        self.faults.remember(order_id, &report);
        self.tell(at, VenueReport::Order(report));
    }

    /// Answers a command that changed nothing. That is no news of an order, so on another connection
    /// than that of the command nobody hears of it.
    fn refuse(
        &mut self,
        at: Moment,
        sent: &VenueOrder,
        (status, why): (ReportedStatus, Refusal),
        fate: Fate,
    ) {
        if !fate.answered || !fate.is_answer {
            return;
        }
        let known = self.find(sent).and_then(|index| self.orders.get(index));
        let report = match known {
            Some(order) => self.report(order, at),
            None => unknown(sent, at),
        };
        let report = OrderReport {
            order_id: Some(sent.order_id),
            status,
            ..with_code(report, why)
        };
        self.tell_report(at, sent.order_id, report);
    }

    fn tell_execution(&mut self, at: Moment, mut report: ExecutionReport) {
        if self.faults.ids_withheld {
            report.ids = ReportedIds::default();
        }
        if !self.faults.executions_withheld {
            self.tell(at, VenueReport::Execution(report));
        }
    }

    fn tell_fees(&mut self, at: Moment, fees: FeeReport) {
        self.fees.push(fees.clone());
        if self.faults.late_fees.is_some() || !self.faults.executions_withheld {
            self.tell(at, VenueReport::Fees(fees));
        }
    }

    /// Tells of the positions that changed, and of the account after it (30 §3).
    fn tell_account(&mut self, at: Moment, changed: &[Holding]) {
        let report = VenueReport::Positions {
            answer_to: None,
            account: self.settings.account.clone(),
            positions: changed.iter().map(|held| self.position(held)).collect(),
        };
        self.tell(at, report);
        let summary = self.summary(at);
        self.tell(at, summary);
    }
}

const fn event(at: Moment, report: VenueReport) -> VenueEvent {
    VenueEvent {
        ts_ns: TsNs(at.ts),
        mono_ns: MonoNs(at.mono),
        report,
    }
}

/// A holding under its own text: the simulated broker has no names of its own for contracts.
fn reported(holding: &Holding) -> ReportedContract {
    ReportedContract {
        native: holding.to_string(),
        holding: Some(holding.clone()),
    }
}

/// What a venue says of an order that it does not have.
fn unknown(asked: &VenueOrder, at: Moment) -> OrderReport {
    OrderReport {
        account: asked.account.clone(),
        order_id: Some(asked.order_id),
        ids: ReportedIds::default(),
        answer_to: None,
        terms: None,
        filled: None,
        status: ReportedStatus::NotFound,
        venue_ts: Some(TsNs(at.ts)),
        venue_code: None,
        venue_text: None,
    }
}

/// Whether an order is the one that is asked for, by the one id that a lookup goes by. `None` when
/// the question does not have that id.
fn is_named(lookup: OrderLookup, known: &ReportedIds, asked: &VenueOrder) -> Option<bool> {
    let identity = &asked.identity;
    match lookup {
        OrderLookup::ByHostId => {
            let mut ids = asked.host_ids.iter();
            let named = ids.any(|id| known.host_ids.contains(id));
            (!asked.host_ids.is_empty()).then_some(named)
        }
        OrderLookup::ByNativeId => {
            let id = identity.native_order_id.as_ref()?;
            Some(known.native_order_id.as_ref() == Some(id))
        }
        OrderLookup::ByClientRef => {
            let reference = identity.client_ref.as_ref()?;
            Some(known.client_ref.as_ref() == Some(reference))
        }
        OrderLookup::HistoryOnly | OrderLookup::ByNothing => None,
    }
}

/// The milliseconds in which an id was drawn: the first 48 bits of it.
fn drawn_at_ms(order_id: OrderId) -> i64 {
    let [a, b, c, d, e, f, ..] = *order_id.as_bytes();
    i64::from_be_bytes([0, 0, a, b, c, d, e, f])
}

/// The mark of an order in the venue's free text: ten characters of base32 from the bits of its id
/// that are drawn at random. The journal can have a mark already, and then the next one is taken
/// (05 §1a).
fn client_ref(order_id: OrderId, drawn: u64) -> Option<ClientRef> {
    const DIGITS: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let [.., a, b, c, d, e, f, g, h] = *order_id.as_bytes();
    let bits = u64::from_be_bytes([a, b, c, d, e, f, g, h]).wrapping_add(drawn);
    let digit = |place: u32| {
        let digit = usize::try_from((bits >> (5 * place)) & 31).ok()?;
        DIGITS.chars().nth(digit)
    };
    let token: Option<String> = (0..10).rev().map(digit).collect();
    format!("I2{}", token?).parse().ok()
}

fn last_trade(order: &Order) -> Option<i64> {
    let listed = order.listed.as_ref()?;
    Some(listed.series.times.last_trade().0)
}

impl ExecutionVenue for SimBroker {
    fn capabilities(&self) -> &VenueCapabilities {
        &self.settings.capabilities
    }

    fn connect(&mut self, last_recorded: Option<&NativeId>) {
        let at = self.advance();
        let recorded = last_recorded.map_or(Ok(0), |id| id.to_string().parse::<u64>());
        self.disconnect();
        let change = match recorded {
            _ if std::mem::take(&mut self.faults.sign_in_refused) => {
                ConnectionChange::SignInFailed(None)
            }
            Ok(recorded) => {
                self.last_number = self.last_number.max(recorded);
                self.connected = true;
                ConnectionChange::SignedIn
            }
            Err(_) => {
                let text = "The last recorded order id is no number, so no new one is safe";
                ConnectionChange::SignInFailed(Some(VenueText(text.to_owned())))
            }
        };
        self.tell_connection(at, change);
    }

    fn identify(&mut self, order_id: OrderId) -> Option<NativeOrderIdentity> {
        if !self.connected {
            return None;
        }
        let (native, client) = match self.settings.capabilities.lookup {
            OrderLookup::ByNativeId | OrderLookup::ByHostId => (true, true),
            OrderLookup::ByClientRef => (false, true),
            OrderLookup::HistoryOnly | OrderLookup::ByNothing => (false, false),
        };
        let native_order_id = if native {
            Some(self.next_number()?.parse().ok()?)
        } else {
            None
        };
        let client_ref = if client {
            let drawn = self.references.entry(order_id).or_default();
            let reference = client_ref(order_id, *drawn)?;
            *drawn += 1;
            Some(reference)
        } else {
            None
        };
        Some(NativeOrderIdentity {
            connection: SESSION.parse().ok()?,
            native_order_id,
            client_ref,
        })
    }

    fn send(&mut self, command: DurableCommand) {
        let kind = match command.command() {
            VenueCommand::Place { .. } => Kind::Place,
            VenueCommand::Cancel { .. } => Kind::Cancel,
            VenueCommand::Replace { .. } => Kind::Replace,
        };
        self.call(kind, UnderWay::Command(command));
    }

    fn ask(&mut self, query: VenueQuery) {
        self.call(Kind::Question, UnderWay::Question(query));
    }

    fn next_event(&mut self) -> Option<VenueEvent> {
        self.advance();
        self.events.pop_front()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::contract::{
        Deliverable, ExerciseStyle, SeriesTimes, Settlement, TickGrid, TickTier, VenueContractRef,
    };
    use intellect_core::enums::Environment;
    use intellect_core::enums::Side::{self, Buy, Sell};
    use intellect_core::fees::{Band, Charge, Rate};
    use intellect_core::id::SeededIds;
    use intellect_core::market_types::{
        FeedEpoch, HistoryState, Quote, QuoteSide, Timed, Unqualified,
    };
    use intellect_core::num::{CurrencyCode, Multiplier};
    use intellect_core::scope::{UnderlyingId, VenueId};
    use intellect_core::signal_types::OrderPrice;
    use intellect_core::time::{MonoNs, TsNs, VirtualClock};
    use intellect_core::trading_types::{
        ConnectionChange, Delivery, ExpiryOutcome, OrderClass, OrderContract, OrderLookup,
        OrderReport, OrderTerms, RejectClass, ReplaceMode, ReportedStatus, TimeInForce,
        VenueCommand, VenueOrder, VenueReport,
    };
    use std::num::NonZeroU32;

    /// Two clocks that share nothing, so that no test passes with the wrong one.
    const START: i64 = 1_798_122_600_000_000_000;
    const MONO: i64 = 7_000_000_000;
    /// What every id begins with that a broker gives which was made at the start.
    pub const MADE_AT_START: &str = "V1798122600000000000-";
    /// In milliseconds after the start, as every time of these tests.
    pub const LAST_TRADE: i64 = 3_600_000;

    pub const CALL: &str = "SPXW:SPX:20261224:5900:C";
    pub const PUT: &str = "SPXW:SPX:20261224:5900:P";
    const SPY_CALL: &str = "SPY:SPY:20261224:500:C";
    const SPY_PUT: &str = "SPY:SPY:20261224:500:P";

    pub fn px(text: &str) -> Px {
        text.parse().unwrap()
    }

    fn usd(text: &str) -> Money {
        Money::parse(text, "USD").unwrap()
    }

    pub fn account(number: &str) -> AccountRef {
        AccountRef::new(VenueId::Sim, Environment::Paper, number).unwrap()
    }

    /// The number of a question that is the only one of its test.
    const NO: QuestionNo = QuestionNo(1);

    pub fn look_up(no: QuestionNo, order: &VenueOrder) -> VenueQuery {
        let order = order.clone();
        VenueQuery::Order { no, order }
    }

    pub fn all_orders(number: &str) -> VenueQuery {
        let account = account(number);
        VenueQuery::Orders { no: NO, account }
    }

    pub fn positions(no: QuestionNo, number: &str) -> VenueQuery {
        let account = account(number);
        VenueQuery::Positions { no, account }
    }

    pub fn executions(number: &str, since: i64) -> VenueQuery {
        VenueQuery::Executions {
            no: NO,
            account: account(number),
            since: TsNs(since),
        }
    }

    pub fn settings() -> SimSettings {
        SimSettings {
            account: account("RUN1"),
            starting_capital: usd("10000.00"),
            slippage_ticks: 1,
            latency_ms: 250,
            capabilities: VenueCapabilities {
                replace_mode: ReplaceMode::AtomicAmend,
                lookup: OrderLookup::ByNativeId,
                knows_ended_orders: true,
                day_orders: vec![OrderClass::Entry, OrderClass::Target],
            },
        }
    }

    pub fn series(class: &str, underlying: UnderlyingId, deliverable: Deliverable) -> OptionSeries {
        let tier = |below: Option<&str>, tick| TickTier {
            below: below.map(px),
            tick: px(tick),
        };
        let last_trade = TsNs(START + LAST_TRADE * 1_000_000);
        let settlement = TsNs(last_trade.0 + 1_000_000);
        OptionSeries {
            class: class.parse().unwrap(),
            expiry: "20261224".parse().unwrap(),
            series_version: NonZeroU32::MIN,
            underlying,
            currency: CurrencyCode::Usd,
            multiplier: Multiplier::new(100),
            settlement: Settlement::Pm,
            exercise_style: ExerciseStyle::European,
            times: SeriesTimes::new(last_trade, settlement).unwrap(),
            deliverable,
            tick_grid: TickGrid::new(vec![tier(Some("3.00"), "0.05"), tier(None, "0.10")]).unwrap(),
            symbology: Vec::new(),
        }
    }

    /// The fee fixture of 09 §7, with a fee for an exercise.
    pub fn fees() -> FeeSchedule {
        let each = |amount| {
            let rate = Rate::PerContract(usd(amount));
            Charge::new(None, vec![Band { below: None, rate }]).unwrap()
        };
        FeeSchedule {
            commission: each("0.65"),
            least_per_order: None,
            most_per_order: None,
            closing_is_free: false,
            exchange: vec![each("0.30")],
            exercise: usd("5.00"),
        }
    }

    pub fn contract(text: &str) -> OrderContract {
        OrderContract {
            contract_id: text.parse().unwrap(),
            series_version: NonZeroU32::MIN,
            reference: VenueContractRef::new(VenueId::Sim, text, NonZeroU32::MIN).unwrap(),
        }
    }

    /// `MKT` is a market order, everything else a limit.
    pub fn terms(side: Side, qty: u32, price: &str) -> OrderTerms {
        OrderTerms {
            side,
            qty: NonZeroU32::new(qty).unwrap(),
            price: match price {
                "MKT" => OrderPrice::Market,
                limit => OrderPrice::Limit(px(limit)),
            },
            time_in_force: TimeInForce::Day,
        }
    }

    /// A quote whose two sides were sent at this time, with the verdict of now.
    fn snapshot(
        contract: &str,
        sent_ms: i64,
        bid: (&str, i64),
        ask: (&str, i64),
        qualified: Result<(), Unqualified>,
    ) -> OptionState {
        let side = |(price, size): (&str, i64)| {
            Some(Timed {
                value: QuoteSide {
                    price: px(price),
                    size: Some(Qty::new(size)),
                },
                source_ts: None,
                recv_ts: TsNs(START + sent_ms * 1_000_000),
                epoch: FeedEpoch(1),
                seq: None,
            })
        };
        OptionState {
            contract: contract.parse().unwrap(),
            quote: Quote {
                bid: side(bid),
                ask: side(ask),
            },
            qualified,
            bid_qualified: qualified,
            last: None,
            greeks: None,
            open_interest: None,
            history: HistoryState::Complete,
            charts: Vec::new(),
        }
    }

    /// The simulated broker with a clock that a test sets and with what the engine would do.
    pub struct Bench {
        pub broker: SimBroker,
        clock: Arc<VirtualClock>,
        ids: SeededIds,
        ms: i64,
    }

    impl Bench {
        pub fn new() -> Self {
            Self::with(settings())
        }

        pub fn with(settings: SimSettings) -> Self {
            let mut bench = Self::before_connect(settings, 1);
            bench.broker.connect(None);
            assert_eq!(bench.told(), ["0 signed in"]);
            bench
        }

        fn before_connect(settings: SimSettings, seed: u64) -> Self {
            Self::made_at(0, settings, seed)
        }

        /// So many nanoseconds after the start.
        fn made_at(ns: i64, settings: SimSettings, seed: u64) -> Self {
            let clock = Arc::new(VirtualClock::new(TsNs(START + ns), MonoNs(MONO + ns)));
            let mut broker = SimBroker::new(settings, clock.clone()).unwrap();
            let shares = Deliverable::Shares(NonZeroU32::new(100).unwrap());
            let spxw = series("SPXW", UnderlyingId::Spx, Deliverable::Cash);
            broker.list(spxw, fees());
            broker.list(series("SPY", UnderlyingId::Spy, shares), fees());
            Self {
                broker,
                clock,
                ids: SeededIds::new(seed),
                ms: ns / 1_000_000,
            }
        }

        pub fn at(&mut self, ms: i64) -> &mut Self {
            self.ms = ms;
            let ns = ms * 1_000_000;
            self.clock.set(TsNs(START + ns), MonoNs(MONO + ns));
            self
        }

        /// A quote of the call, whose two sides were sent now.
        pub fn quote(&mut self, bid: (&str, i64), ask: (&str, i64)) {
            self.show(CALL, bid, ask, Ok(()));
        }

        pub fn show(
            &mut self,
            contract: &str,
            bid: (&str, i64),
            ask: (&str, i64),
            qualified: Result<(), Unqualified>,
        ) {
            let state = snapshot(contract, self.ms, bid, ask, qualified);
            self.broker.quote(&state);
        }

        pub fn new_order(&mut self) -> VenueOrder {
            let order_id = OrderId::draw(&mut self.ids, self.clock.ts_ns()).unwrap();
            VenueOrder {
                order_id,
                account: self.broker.settings.account.clone(),
                identity: self.broker.identify(order_id).unwrap(),
                host_ids: Vec::new(),
            }
        }

        pub fn place(&mut self, side: Side, qty: u32, price: &str) -> VenueOrder {
            self.place_on(CALL, side, qty, price)
        }

        pub fn place_on(&mut self, on: &str, side: Side, qty: u32, price: &str) -> VenueOrder {
            let order = self.new_order();
            self.send_place(&order, contract(on), terms(side, qty, price));
            order
        }

        fn send_place(&mut self, order: &VenueOrder, contract: OrderContract, terms: OrderTerms) {
            self.send(VenueCommand::Place {
                order: order.clone(),
                contract,
                terms,
            });
        }

        pub fn cancel(&mut self, order: &VenueOrder) {
            self.send(VenueCommand::Cancel {
                order: order.clone(),
            });
        }

        pub fn replace(&mut self, order: &VenueOrder, side: Side, qty: u32, price: &str) {
            self.send(VenueCommand::Replace {
                order: order.clone(),
                contract: contract(CALL),
                terms: terms(side, qty, price),
            });
        }

        fn send(&mut self, command: VenueCommand) {
            let durable = DurableCommand::after_durable_record(command);
            self.broker.send(durable);
        }

        pub fn events(&mut self) -> Vec<VenueEvent> {
            std::iter::from_fn(|| self.broker.next_event()).collect()
        }

        /// What came since the last look, one line for each report.
        pub fn told(&mut self) -> Vec<String> {
            self.events().iter().map(line).collect()
        }

        /// Of those the lines about orders and executions.
        pub fn trades(&mut self) -> Vec<String> {
            let mut told = self.told();
            told.retain(|line| line.contains(" order ") || line.contains(" exec "));
            told
        }

        /// The answer to a question that is asked now, 250 ms later.
        pub fn answer(&mut self, query: VenueQuery) -> Vec<VenueEvent> {
            self.broker.ask(query);
            assert_eq!(self.events(), []);
            self.at(self.ms + 250);
            self.events()
        }

        /// The equity and the cash of the account, by its own answer.
        pub fn money(&mut self) -> (String, String) {
            let account = self.broker.settings.account.clone();
            let answer = self.answer(VenueQuery::AccountSummary(account));
            match &answer[..] {
                [
                    VenueEvent {
                        report: VenueReport::AccountSummary(summary),
                        ..
                    },
                ] => (
                    summary.equity.amount_text(),
                    summary.cash.unwrap().amount_text(),
                ),
                other => panic!("{other:?}"),
            }
        }

        /// What a lookup says of an order.
        pub fn look_up(&mut self, order: &VenueOrder) -> OrderReport {
            let mut answer = self.answer(look_up(NO, order));
            match (answer.pop().map(|event| event.report), answer.len()) {
                (Some(VenueReport::Order(report)), 0) => report,
                other => panic!("{other:?}"),
            }
        }
    }

    fn order_line(order: &OrderReport) -> String {
        let id = order.ids.native_order_id.as_ref();
        let id = id.map_or_else(|| "-".to_owned(), ToString::to_string);
        let status = match &order.status {
            ReportedStatus::Rejected { class, .. } => format!("Rejected {class:?}"),
            other => format!("{other:?}"),
        };
        let filled = order
            .filled
            .map_or_else(|| "?".to_owned(), |filled| filled.to_string());
        let terms = order.terms.as_ref().map(|terms| {
            let price = match terms.price {
                Some(OrderPrice::Limit(limit)) => limit.to_string(),
                Some(OrderPrice::Market) => "MKT".to_owned(),
                None => "?".to_owned(),
            };
            format!("/{} {} @ {price}", terms.qty, terms.side)
        });
        let code = order.venue_code.as_ref().map(|code| format!(" {code}"));
        format!(
            "order {id} {status} {filled}{}{}",
            terms.unwrap_or_default(),
            code.unwrap_or_default()
        )
    }

    /// The id of an execution or an expiry without the time at which the broker was made.
    fn short_id(key: &ExecKey) -> &str {
        let id = key.native_exec_id();
        id.strip_prefix(MADE_AT_START).unwrap_or(id)
    }

    /// The same with the number of the correction if it is one.
    fn exec_id(key: &ExecKey) -> String {
        let id = short_id(key);
        match key.correction_seq().get() {
            1 => id.to_owned(),
            seq => format!("{id}#{seq}"),
        }
    }

    fn delivered(delivery: Delivery) -> String {
        let price = delivery.settlement_px.unwrap();
        format!("{} at {price}", delivery.cash.amount_text())
    }

    pub fn line(event: &VenueEvent) -> String {
        let ms = (event.ts_ns.0 - START) / 1_000_000;
        assert_eq!(event.ts_ns.0 - START, event.mono_ns.0 - MONO, "{event:?}");
        let text = match &event.report {
            VenueReport::Connection { change, .. } => match change {
                ConnectionChange::SignedIn => "signed in".to_owned(),
                ConnectionChange::SignInFailed(_) => "sign-in failed".to_owned(),
                other => format!("{other:?}"),
            },
            VenueReport::Order(order) => order_line(order),
            VenueReport::Execution(execution) => format!(
                "exec {} {} {} @ {}",
                exec_id(&execution.key),
                execution.side,
                execution.qty,
                execution.px
            ),
            VenueReport::Fees(fees) => format!(
                "fees {} {} + {}",
                short_id(&fees.key),
                fees.commission.amount_text(),
                fees.exchange
                    .map_or_else(|| "?".to_owned(), Money::amount_text)
            ),
            VenueReport::Expiry(expiry) => format!(
                "expiry {} {} {}",
                expiry.contract.native,
                expiry.qty,
                match expiry.outcome {
                    ExpiryOutcome::Worthless => "worthless".to_owned(),
                    ExpiryOutcome::CashSettled(delivery) =>
                        format!("settled {}", delivered(delivery)),
                    ExpiryOutcome::Exercised(delivery) =>
                        format!("exercised {}", delivered(delivery)),
                    ExpiryOutcome::Assigned(delivery) =>
                        format!("assigned {}", delivered(delivery)),
                }
            ),
            VenueReport::AccountSummary(summary) => format!(
                "account {} cash {}",
                summary.equity.amount_text(),
                summary.cash.unwrap().amount_text()
            ),
            VenueReport::Positions {
                answer_to,
                positions,
                ..
            } => {
                let way = answer_to.map_or("STREAM", |_| "QUERY");
                let all = positions.iter().map(|position| {
                    // Nothing that is held has no cost.
                    assert_eq!(position.avg_cost.is_none(), position.qty == Qty::new(0));
                    let cost = position.avg_cost.map(|cost| format!(" @ {cost}"));
                    let cost = cost.unwrap_or_default();
                    format!(" {} {}{cost}", position.contract.native, position.qty)
                });
                format!("positions {way}{}", all.collect::<String>())
            }
            VenueReport::Orders { orders, .. } => {
                let all = orders
                    .iter()
                    .map(|order| format!(" [{}]", order_line(order)));
                format!("all orders{}", all.collect::<String>())
            }
            VenueReport::Executions { executions, .. } => {
                let all = executions.iter();
                let all = all.map(|execution| format!(" {}", exec_id(&execution.key)));
                format!("all executions{}", all.collect::<String>())
            }
        };
        format!("{ms} {text}")
    }

    #[test]
    fn a_run_without_a_capital_is_refused() {
        for capital in ["0.00", "-1.00", "-0.000001"] {
            let clock = Arc::new(VirtualClock::new(TsNs(START), MonoNs(MONO)));
            let settings = SimSettings {
                starting_capital: usd(capital),
                ..settings()
            };
            let refused = SimBroker::new(settings, clock).map(|_| ());
            assert_eq!(refused, Err(SimError::NoCapital), "{capital}");
        }
        let least = SimSettings {
            starting_capital: usd("0.000001"),
            ..settings()
        };
        let mut bench = Bench::with(least);
        assert_eq!(bench.money(), ("0.000001".into(), "0.000001".into()));
    }

    #[test]
    fn t_rsh_001_an_order_fills_at_its_time_and_not_before() {
        let mut bench = Bench::new();
        bench.quote(("4.00", 50), ("4.10", 50));
        bench.at(100);
        bench.place(Buy, 10, "4.50");
        for ms in [100, 249, 349] {
            assert_eq!(bench.at(ms).told(), [""; 0]);
        }
        // The acknowledgement is one report and the execution another.
        assert_eq!(
            bench.at(350).told(),
            [
                "350 order 1 Working 0/10 BUY @ 4.50",
                "350 exec 1.1 BUY 10 @ 4.20",
                "350 fees 1.1 6.50 + 3.00",
                "350 order 1 Filled 10/10 BUY @ 4.50",
                "350 positions STREAM SPXW:SPX:20261224:5900:C 10 @ 4.20",
                "350 account 9990.50 cash 5790.50",
            ]
        );
        assert_eq!(bench.at(10_000).told(), [""; 0]);
    }

    #[test]
    fn t_rsh_001_an_acknowledgement_is_not_a_fill() {
        let mut bench = Bench::new();
        let order = bench.place(Buy, 10, "4.50");
        // No quote at all, and then one that is not good enough.
        assert_eq!(
            bench.at(250).told(),
            ["250 order 1 Working 0/10 BUY @ 4.50"]
        );
        bench.show(CALL, ("4.00", 50), ("4.10", 50), Err(Unqualified::AskStale));
        assert_eq!(bench.at(1_000).told(), [""; 0]);
        let report = bench.look_up(&order);
        assert_eq!(report.status, ReportedStatus::Working);
        assert_eq!(report.filled, Some(Qty::new(0)));
        assert_eq!(bench.money(), ("10000.00".into(), "10000.00".into()));
    }

    #[test]
    fn t_rsh_001_a_quote_has_to_be_qualified_at_the_moment_of_the_fill() {
        for (before, then, filled) in [
            (Ok(()), Err(Unqualified::AskStale), false),
            (Err(Unqualified::AskStale), Ok(()), true),
        ] {
            let state = |verdict| snapshot(CALL, 0, ("4.00", 50), ("4.10", 50), verdict);
            let mut bench = Bench::new();
            bench.broker.quote(&state(before));
            bench.place(Buy, 10, "MKT");
            // The verdict changes while the order travels. The quote is the same.
            bench.at(100).broker.quote(&state(then));
            let trades = bench.at(250).trades();
            assert_eq!(trades.len(), if filled { 3 } else { 1 }, "{trades:?}");
            // An order that found no good quote fills as soon as there is one.
            bench.broker.quote(&state(Ok(())));
            assert_eq!(bench.trades().len(), if filled { 0 } else { 2 });
        }
    }

    #[test]
    fn t_rsh_001_how_often_the_engine_asks_changes_nothing() {
        let run = |every: i64| {
            let mut bench = Bench::new();
            let mut events = Vec::new();
            let mut order = None;
            for ms in 0..=LAST_TRADE / 1_000 {
                bench.at(ms);
                match ms {
                    0 => bench.quote(("4.00", 3), ("4.10", 4)),
                    10 => order = Some(bench.place(Buy, 10, "4.10")),
                    20 => drop(bench.place(Sell, 5, "4.00")),
                    300 => bench.quote(("4.00", 3), ("4.10", 4)),
                    310 => bench.replace(order.as_ref().unwrap(), Buy, 9, "4.20"),
                    400 => bench.cancel(order.as_ref().unwrap()),
                    600 => bench.quote(("3.90", 3), ("4.00", 1)),
                    // It is still there when its session ends.
                    700 => drop(bench.place(Sell, 1, "9.00")),
                    _ => {}
                }
                if ms % every == 0 {
                    events.extend(bench.events());
                }
            }
            bench.at(LAST_TRADE + 5);
            events.extend(bench.events());
            events
        };
        let often = run(1);
        assert_eq!(
            often.len(),
            31,
            "{:#?}",
            often.iter().map(line).collect::<Vec<_>>()
        );
        assert_eq!(run(7), often);
        assert_eq!(run(1_000_000), often);
    }

    #[test]
    fn t_rsh_001_an_order_fills_in_parts_as_far_as_the_size_is_shown() {
        let mut bench = Bench::new();
        bench.quote(("4.00", 50), ("4.10", 4));
        bench.place(Buy, 10, "4.30");
        assert_eq!(
            bench.at(250).trades(),
            [
                "250 order 1 Working 0/10 BUY @ 4.30",
                "250 exec 1.1 BUY 4 @ 4.20",
                "250 order 1 Working 4/10 BUY @ 4.30",
            ]
        );
        // The rest is an order that rests: it pays its limit.
        bench.at(300).quote(("4.00", 50), ("4.10", 5));
        assert_eq!(
            bench.trades(),
            [
                "300 exec 1.2 BUY 5 @ 4.30",
                "300 order 1 Working 9/10 BUY @ 4.30",
            ]
        );
        bench.at(400).quote(("4.00", 50), ("4.40", 5));
        assert_eq!(bench.trades(), [""; 0]);
        bench.at(500).quote(("4.00", 50), ("4.30", 5));
        assert_eq!(
            bench.trades(),
            [
                "500 exec 1.3 BUY 1 @ 4.30",
                "500 order 1 Filled 10/10 BUY @ 4.30",
            ]
        );
    }

    #[test]
    fn t_rsh_001_two_orders_share_the_size_in_the_order_in_which_they_came() {
        let mut bench = Bench::new();
        bench.quote(("4.00", 50), ("4.10", 7));
        bench.place(Buy, 5, "MKT");
        bench.at(1);
        bench.place(Buy, 5, "MKT");
        assert_eq!(
            bench.at(300).trades(),
            [
                "250 order 1 Working 0/5 BUY @ MKT",
                "250 exec 1.1 BUY 5 @ 4.20",
                "250 order 1 Filled 5/5 BUY @ MKT",
                "251 order 2 Working 0/5 BUY @ MKT",
                "251 exec 2.1 BUY 2 @ 4.20",
                "251 order 2 Working 2/5 BUY @ MKT",
            ]
        );
        // Another contract has its own quote.
        bench.show(PUT, ("4.00", 50), ("4.10", 50), Ok(()));
        assert_eq!(bench.trades(), [""; 0]);
        bench.quote(("4.00", 50), ("4.10", 50));
        assert_eq!(
            bench.trades(),
            [
                "300 exec 2.2 BUY 3 @ 4.20",
                "300 order 2 Filled 5/5 BUY @ MKT",
            ]
        );
    }

    #[test]
    fn t_rsh_001_orders_that_rest_fill_in_the_order_in_which_they_came() {
        let mut bench = Bench::new();
        bench.place(Buy, 5, "4.10");
        bench.at(1);
        // The better limit does not come first: the engine is alone at this broker.
        bench.place(Buy, 5, "4.30");
        assert_eq!(bench.at(300).trades().len(), 2);
        bench.quote(("4.00", 50), ("4.10", 7));
        assert_eq!(
            bench.trades(),
            [
                "300 exec 1.1 BUY 5 @ 4.10",
                "300 order 1 Filled 5/5 BUY @ 4.10",
                "300 exec 2.1 BUY 2 @ 4.30",
                "300 order 2 Working 2/5 BUY @ 4.30",
            ]
        );
    }

    #[test]
    fn t_rsh_001_a_target_fills_at_its_limit_when_the_bid_reaches_it() {
        let mut bench = Bench::new();
        bench.quote(("4.00", 50), ("4.10", 50));
        bench.place(Sell, 10, "5.00");
        assert_eq!(bench.at(250).trades().len(), 1);
        bench.at(300).quote(("4.90", 50), ("5.00", 50));
        assert_eq!(bench.trades(), [""; 0]);
        bench.at(400).quote(("5.60", 50), ("5.70", 50));
        assert_eq!(
            bench.trades(),
            [
                "400 exec 1.1 SELL 10 @ 5.00",
                "400 order 1 Filled 10/10 SELL @ 5.00",
            ]
        );
    }

    #[test]
    fn t_rsh_001_a_cancel_takes_effect_after_the_latency_and_a_fill_before_it_wins() {
        let mut bench = Bench::new();
        let order = bench.place(Buy, 10, "4.10");
        assert_eq!(bench.at(250).trades().len(), 1);
        bench.at(300);
        bench.cancel(&order);
        bench.at(549).quote(("4.00", 50), ("4.10", 3));
        assert_eq!(
            bench.at(550).trades(),
            [
                "549 exec 1.1 BUY 3 @ 4.10",
                "549 order 1 Working 3/10 BUY @ 4.10",
                "550 order 1 Cancelled 3/10 BUY @ 4.10",
            ]
        );
        // It is dead, whatever the market shows.
        bench.at(600).quote(("4.00", 50), ("4.10", 50));
        assert_eq!(bench.trades(), [""; 0]);
        // A cancel that comes too late is refused, and changes nothing.
        let order = bench.place(Buy, 10, "4.10");
        assert_eq!(bench.at(850).trades().len(), 3);
        bench.cancel(&order);
        assert_eq!(
            bench.at(1_100).trades(),
            ["1100 order 2 CancelRefused 10/10 BUY @ 4.10 ORDER_ENDED"]
        );
        assert_eq!(bench.look_up(&order).status, ReportedStatus::Filled);
    }

    #[test]
    fn t_rsh_001_a_change_takes_effect_after_the_latency_and_a_fill_before_it_wins() {
        let mut bench = Bench::new();
        let order = bench.place(Buy, 10, "4.10");
        assert_eq!(bench.at(250).trades().len(), 1);
        bench.at(300);
        bench.replace(&order, Buy, 8, "4.40");
        bench.at(549).quote(("4.00", 50), ("4.10", 3));
        // The shown size is used up when the change comes.
        assert_eq!(
            bench.at(550).trades(),
            [
                "549 exec 1.1 BUY 3 @ 4.10",
                "549 order 1 Working 3/10 BUY @ 4.10",
                "550 order 1 Working 3/8 BUY @ 4.40",
            ]
        );
        bench.at(600).quote(("4.00", 50), ("4.20", 50));
        assert_eq!(
            bench.trades(),
            [
                "600 exec 1.2 BUY 5 @ 4.40",
                "600 order 1 Filled 8/8 BUY @ 4.40",
            ]
        );
        // Nothing changes an order that has ended.
        bench.replace(&order, Buy, 9, "4.40");
        assert_eq!(
            bench.at(850).trades(),
            ["850 order 1 ChangeRefused 8/8 BUY @ 4.40 ORDER_ENDED"]
        );
    }

    #[test]
    fn t_rsh_001_a_changed_price_comes_to_the_market_as_a_new_order_does() {
        let mut bench = Bench::new();
        bench.quote(("4.00", 50), ("4.20", 6));
        let order = bench.place(Buy, 10, "4.10");
        assert_eq!(bench.at(250).trades().len(), 1);
        bench.replace(&order, Buy, 10, "4.50");
        assert_eq!(
            bench.at(500).trades(),
            [
                "500 order 1 Working 0/10 BUY @ 4.50",
                "500 exec 1.1 BUY 6 @ 4.30",
                "500 order 1 Working 6/10 BUY @ 4.50",
            ]
        );
        bench.at(600).quote(("4.00", 50), ("4.20", 50));
        assert_eq!(bench.trades()[0], "600 exec 1.2 BUY 4 @ 4.50");
    }

    #[test]
    fn a_change_to_what_has_filled_ends_the_order_and_one_below_it_is_refused() {
        let mut bench = Bench::new();
        bench.quote(("4.00", 50), ("4.10", 4));
        let order = bench.place(Buy, 10, "4.10");
        assert_eq!(bench.at(250).trades().len(), 3);
        bench.replace(&order, Buy, 3, "4.10");
        assert_eq!(
            bench.at(500).trades(),
            ["500 order 1 ChangeRefused 4/10 BUY @ 4.10 QUANTITY_BELOW_FILLED"]
        );
        bench.replace(&order, Buy, 4, "4.10");
        assert_eq!(
            bench.at(750).trades(),
            ["750 order 1 Filled 4/4 BUY @ 4.10"]
        );
    }

    #[test]
    fn a_change_of_anything_else_is_refused() {
        let mut bench = Bench::new();
        let order = bench.place(Buy, 10, "4.10");
        assert_eq!(bench.at(250).trades().len(), 1);
        bench.replace(&order, Sell, 10, "4.10");
        bench.send(VenueCommand::Replace {
            order: order.clone(),
            contract: contract(PUT),
            terms: terms(Buy, 10, "4.10"),
        });
        bench.replace(&order, Buy, 10, "4.15");
        bench.replace(&order, Buy, 10, "0.00");
        let unknown = VenueOrder {
            identity: bench.new_order().identity,
            ..order.clone()
        };
        bench.replace(&unknown, Buy, 10, "4.20");
        bench.cancel(&unknown);
        assert_eq!(
            bench.at(500).trades(),
            [
                "500 order 1 ChangeRefused 0/10 BUY @ 4.10 NOT_THE_SAME_ORDER",
                "500 order 1 ChangeRefused 0/10 BUY @ 4.10 NOT_THE_SAME_ORDER",
                "500 order 1 ChangeRefused 0/10 BUY @ 4.10 PRICE_OFF_TICK",
                "500 order 1 ChangeRefused 0/10 BUY @ 4.10 PRICE_OFF_TICK",
                "500 order - ChangeRefused ? NO_SUCH_ORDER",
                "500 order - CancelRefused ? NO_SUCH_ORDER",
            ]
        );
        let report = bench.look_up(&order);
        assert_eq!(report.status, ReportedStatus::Working);
        assert_eq!(report.terms.unwrap().qty, Qty::new(10));
    }

    fn with_mode(replace_mode: ReplaceMode) -> SimSettings {
        let mut settings = settings();
        settings.capabilities.replace_mode = replace_mode;
        settings
    }

    #[test]
    fn a_broker_that_cancels_and_replaces_leaves_a_gap_and_gives_a_new_id() {
        let mut bench = Bench::with(with_mode(ReplaceMode::BrokerCancelReplace));
        let order = bench.place(Buy, 10, "4.10");
        assert_eq!(bench.at(250).trades().len(), 1);
        bench.replace(&order, Buy, 8, "4.40");
        bench.at(499).quote(("4.00", 50), ("4.10", 3));
        assert_eq!(bench.trades().len(), 2);
        // From 500 on the first order is dead, and the second is not there before 750.
        bench.at(500).quote(("4.00", 50), ("4.10", 50));
        bench.at(749).quote(("4.00", 50), ("4.20", 50));
        assert_eq!(bench.trades(), [""; 0]);
        let events = bench.at(750).events();
        assert_eq!(line(&events[0]), "750 order 1 Working 3/8 BUY @ 4.40");
        assert_eq!(line(&events[1]), "750 exec 1.2 BUY 5 @ 4.30");
        let host_ids = |event: &VenueEvent| match &event.report {
            VenueReport::Order(order) => order.ids.host_ids.len(),
            VenueReport::Execution(execution) => execution.ids.host_ids.len(),
            other => panic!("{other:?}"),
        };
        assert_eq!((host_ids(&events[0]), host_ids(&events[1])), (2, 2));
    }

    #[test]
    fn an_order_can_be_cancelled_or_expire_in_the_gap_of_its_change() {
        let mut bench = Bench::with(with_mode(ReplaceMode::BrokerCancelReplace));
        let order = bench.place(Buy, 10, "4.10");
        assert_eq!(bench.at(250).trades().len(), 1);
        bench.replace(&order, Buy, 8, "4.40");
        bench.at(300);
        bench.replace(&order, Buy, 7, "4.40");
        bench.at(301);
        bench.cancel(&order);
        bench.at(560).quote(("4.00", 50), ("4.10", 50));
        assert_eq!(
            bench.at(2_000).trades(),
            [
                "550 order 1 ChangeRefused 0/10 BUY @ 4.10 CHANGE_UNDER_WAY",
                "551 order 1 Cancelled 0/10 BUY @ 4.10",
            ]
        );
        let order = bench.place(Buy, 10, "4.00");
        bench.at(LAST_TRADE - 260);
        assert_eq!(bench.trades().len(), 1);
        bench.replace(&order, Buy, 8, "4.40");
        assert_eq!(
            bench.at(LAST_TRADE + 1_000).trades(),
            [format!("{LAST_TRADE} order 2 Expired 0/10 BUY @ 4.00")]
        );
    }

    #[test]
    fn a_broker_that_does_not_declare_a_change_refuses_it() {
        let mut bench = Bench::with(with_mode(ReplaceMode::CancelThenPlace));
        let order = bench.place(Buy, 10, "4.10");
        bench.replace(&order, Buy, 8, "4.10");
        assert_eq!(
            bench.at(250).trades(),
            [
                "250 order 1 Working 0/10 BUY @ 4.10",
                "250 order 1 ChangeRefused 0/10 BUY @ 4.10 CHANGE_NOT_SUPPORTED",
            ]
        );
    }

    #[test]
    fn an_order_that_no_venue_would_take_is_rejected_with_a_code() {
        let mut bench = Bench::new();
        // Versions 1 and 3 are listed, and the order names the one between them.
        let mut later = series("SPXW", UnderlyingId::Spx, Deliverable::Cash);
        later.series_version = NonZeroU32::new(3).unwrap();
        bench.broker.list(later, fees());
        let mut other_version = contract(CALL);
        other_version.series_version = NonZeroU32::new(2).unwrap();
        for (contract, terms, code) in [
            (
                contract("SPXW:SPX:20261223:5900:C"),
                terms(Buy, 1, "4.10"),
                "NOT_LISTED",
            ),
            (
                contract("QQQ:QQQ:20261224:500:C"),
                terms(Buy, 1, "MKT"),
                "NOT_LISTED",
            ),
            (other_version, terms(Buy, 1, "4.10"), "NOT_LISTED"),
            (contract(CALL), terms(Buy, 1, "4.15"), "PRICE_OFF_TICK"),
            (contract(CALL), terms(Sell, 1, "0.00"), "PRICE_OFF_TICK"),
            (contract(CALL), terms(Sell, 1, "-0.05"), "PRICE_OFF_TICK"),
        ] {
            let order = bench.new_order();
            bench.send_place(&order, contract, terms);
            bench.at(bench.ms + 250);
            let events = bench.events();
            let [event] = &events[..] else {
                panic!("{events:?}");
            };
            let VenueReport::Order(report) = &event.report else {
                panic!("{event:?}");
            };
            assert_eq!(report.order_id, Some(order.order_id));
            assert_eq!(report.venue_code.as_deref(), Some(code));
            // It has an end, so it says how much filled.
            assert_eq!(report.filled, Some(Qty::new(0)));
            assert!(report.venue_text.is_some());
            let ReportedStatus::Rejected { class, reason } = &report.status else {
                panic!("{report:?}");
            };
            assert_eq!(*class, RejectClass::Permanent);
            assert!(reason.fits_schema());
            // A lookup says the same as the stream.
            let found = bench.look_up(&order);
            assert_eq!(found.status, report.status);
            assert_eq!(found.venue_code, report.venue_code);
        }
    }

    #[test]
    fn an_order_for_another_account_is_rejected_and_is_none_of_this_one() {
        let mut bench = Bench::new();
        let mut order = bench.new_order();
        order.account = account("RUN2");
        bench.send_place(&order, contract(CALL), terms(Buy, 1, "4.10"));
        assert_eq!(
            bench.at(250).told(),
            ["250 order 1 Rejected Permanent 0/1 BUY @ 4.10 WRONG_ACCOUNT"]
        );
        let all = bench.answer(all_orders("RUN1"));
        assert_eq!(all.iter().map(line).collect::<Vec<_>>(), ["500 all orders"]);
    }

    #[test]
    fn an_id_that_was_used_is_no_new_order() {
        let mut bench = Bench::new();
        let order = bench.place(Buy, 10, "4.10");
        assert_eq!(bench.at(250).trades().len(), 1);
        bench.send_place(&order, contract(CALL), terms(Buy, 5, "4.20"));
        // The order that works is not ended by it, so the code is one that decides nothing.
        assert_eq!(
            bench.at(500).trades(),
            ["500 order 1 Unlisted 0/10 BUY @ 4.10 DUPLICATE_ORDER_ID"]
        );
        bench.quote(("4.00", 50), ("4.10", 50));
        assert_eq!(bench.trades().len(), 2);
        assert_eq!(bench.look_up(&order).filled, Some(Qty::new(10)));
    }

    #[test]
    fn a_day_order_ends_with_the_trading_of_its_series() {
        let mut bench = Bench::new();
        bench.quote(("4.00", 50), ("4.10", 3));
        bench.place(Buy, 10, "4.10");
        bench.place(Sell, 10, "9.00");
        assert_eq!(bench.at(250).trades().len(), 4);
        bench.at(LAST_TRADE - 100);
        let late = bench.place(Buy, 1, "4.10");
        // Asked long after it, it ended at its time, and the quote of that moment fills nothing.
        bench.at(LAST_TRADE).quote(("4.00", 50), ("4.10", 50));
        assert_eq!(
            bench.at(LAST_TRADE + 9_000).trades(),
            [
                format!("{LAST_TRADE} order 1 Expired 3/10 BUY @ 4.10"),
                format!("{LAST_TRADE} order 2 Expired 0/10 SELL @ 9.00"),
                format!(
                    "{} order 3 Rejected Permanent 0/1 BUY @ 4.10 NOT_TRADING",
                    LAST_TRADE + 150
                ),
            ]
        );
        assert_eq!(bench.look_up(&late).filled, Some(Qty::new(0)));

        // What arrives at the very moment finds that it has ended.
        let mut bench = Bench::new();
        let order = bench.place(Buy, 10, "4.10");
        assert_eq!(bench.at(LAST_TRADE - 250).told().len(), 1);
        bench.cancel(&order);
        bench.place(Buy, 1, "4.10");
        assert_eq!(
            bench.at(LAST_TRADE).told(),
            [
                format!("{LAST_TRADE} order 1 Expired 0/10 BUY @ 4.10"),
                format!("{LAST_TRADE} order 1 CancelRefused 0/10 BUY @ 4.10 ORDER_ENDED"),
                format!("{LAST_TRADE} order 2 Rejected Permanent 0/1 BUY @ 4.10 NOT_TRADING"),
            ]
        );
    }

    #[test]
    fn the_account_is_the_capital_and_the_net_results() {
        let mut bench = Bench::new();
        bench.quote(("4.00", 50), ("4.10", 50));
        bench.place(Buy, 10, "MKT");
        assert_eq!(
            bench.at(250).told().pop().unwrap(),
            "250 account 9990.50 cash 5790.50"
        );
        bench.at(300).quote(("5.10", 50), ("5.20", 50));
        // The price has risen, and nothing is realized by that.
        assert_eq!(bench.money().0, "9990.50");
        bench.place(Sell, 4, "MKT");
        // 4 × 0.80 × 100, less 4 × 0.95.
        assert_eq!(
            bench.at(900).told().pop().unwrap(),
            "800 account 10306.70 cash 7786.70"
        );
        bench.place(Sell, 6, "MKT");
        assert_eq!(
            bench.at(1_200).told()[3..],
            [
                "1150 order 3 Filled 6/6 SELL @ MKT",
                "1150 positions STREAM SPXW:SPX:20261224:5900:C 0",
                "1150 account 10781.00 cash 10781.00",
            ]
        );
    }

    #[test]
    fn a_position_from_before_is_taken_over_once() {
        let mut bench = Bench::new();
        let call = || Holding::Contract(CALL.parse().unwrap());
        assert_eq!(bench.broker.hold(call(), Qty::new(2), px("4.00")), Ok(()));
        for qty in [2, -2, 1] {
            let again = bench.broker.hold(call(), Qty::new(qty), px("4.00"));
            assert_eq!(again, Err(SimError::AlreadyHeld));
        }
        let put = || Holding::Contract(PUT.parse().unwrap());
        for qty in [0, i64::MAX, i64::MIN, i64::from(u32::MAX) + 1] {
            let refused = bench.broker.hold(put(), Qty::new(qty), px("4.00"));
            assert_eq!(refused, Err(SimError::NotAPosition), "{qty}");
        }
        for qty in [2, -2] {
            let refused = bench.broker.hold(put(), Qty::new(qty), px("-0.000001"));
            assert_eq!(refused, Err(SimError::NotAPosition), "{qty}");
        }
        assert_eq!(bench.broker.hold(put(), Qty::new(-3), px("1.00")), Ok(()));
        let again = bench.broker.hold(put(), Qty::new(-3), px("1.00"));
        assert_eq!(again, Err(SimError::AlreadyHeld));
        let positions = bench.answer(positions(NO, "RUN1"));
        assert_eq!(
            positions.iter().map(line).collect::<Vec<_>>(),
            [format!(
                "250 positions QUERY {CALL} 2 @ 4.00 {PUT} -3 @ 1.00"
            )]
        );
        // The two were paid with 800.00, and the three sold for 300.00.
        assert_eq!(bench.money(), ("10000.00".into(), "9500.00".into()));
        // What an order of this run has opened is held too.
        bench.show(SPY_CALL, ("4.00", 50), ("4.10", 50), Ok(()));
        bench.place_on(SPY_CALL, Buy, 1, "MKT");
        bench.at(1_000);
        let held = Holding::Contract(SPY_CALL.parse().unwrap());
        let again = bench.broker.hold(held, Qty::new(1), px("4.00"));
        assert_eq!(again, Err(SimError::AlreadyHeld));
        // Of a contract that is not listed nobody knows what one is worth.
        let unknown = Holding::Contract("QQQ:QQQ:20261224:500:C".parse().unwrap());
        let refused = bench.broker.hold(unknown, Qty::new(1), px("4.00"));
        assert_eq!(refused, Err(SimError::NotListed));
        // A share is one.
        let shares = Holding::DeliveredStock(UnderlyingId::Spy);
        let before = bench.broker.account.cash();
        assert_eq!(bench.broker.hold(shares, Qty::new(7), px("10.00")), Ok(()));
        let paid = before.checked_sub(bench.broker.account.cash());
        assert_eq!(paid, Ok(usd("70.00")));
        // What was sold for nothing cost nothing.
        let other = Holding::Contract(SPY_PUT.parse().unwrap());
        assert_eq!(bench.broker.hold(other, Qty::new(-1), px("0.00")), Ok(()));
    }

    #[test]
    fn a_position_from_before_costs_what_it_cost() {
        let mut bench = Bench::new();
        let call = Holding::Contract(CALL.parse().unwrap());
        bench.broker.hold(call, Qty::new(2), px("4.00")).unwrap();
        bench.place(Sell, 2, "4.00");
        bench.at(300).quote(("4.00", 50), ("4.10", 50));
        // It is flat again, and only the fees are gone.
        let told = bench.told();
        assert_eq!(told.last().unwrap(), "300 account 9998.10 cash 9998.10");
    }

    /// A position that is missing in an answer is not zero (09 §5), so an answer has to say the zero.
    #[test]
    fn an_answer_names_what_was_held_before_with_a_zero() {
        let mut bench = Bench::new();
        let holds = |bench: &mut Bench| {
            let answer = bench.answer(positions(NO, "RUN1"));
            let lines: Vec<_> = answer.iter().map(line).collect();
            let [line] = lines.as_slice() else {
                panic!("{lines:?}");
            };
            line.split_once(" positions QUERY").unwrap().1.to_owned()
        };
        assert_eq!(holds(&mut bench), "");
        let put = Holding::Contract(PUT.parse().unwrap());
        bench.broker.hold(put, Qty::new(1), px("3.00")).unwrap();
        bench.quote(("4.00", 50), ("4.10", 50));
        bench.place(Buy, 2, "MKT");
        bench.at(bench.ms + 500).told();
        assert_eq!(
            holds(&mut bench),
            format!(" {PUT} 1 @ 3.00 {CALL} 2 @ 4.20")
        );
        bench.place(Sell, 2, "MKT");
        bench.at(bench.ms + 500).told();
        assert_eq!(holds(&mut bench), format!(" {PUT} 1 @ 3.00 {CALL} 0"));
        bench.at(LAST_TRADE + 1);
        let (class, expiry) = ("SPXW".parse().unwrap(), "20261224".parse().unwrap());
        bench.broker.settle(&class, expiry, px("5890.00")).unwrap();
        bench.told();
        assert_eq!(holds(&mut bench), format!(" {PUT} 0 {CALL} 0"));
    }

    /// Holds these, settles their series, and gives what was told.
    fn settled(held: &[(&str, i64, &str)], class: &str, price: &str) -> Vec<String> {
        let mut bench = Bench::new();
        for (contract, qty, cost) in held {
            let holding = Holding::Contract(contract.parse().unwrap());
            let held = bench.broker.hold(holding, Qty::new(*qty), px(cost));
            held.unwrap();
        }
        bench.at(LAST_TRADE + 1);
        let (class, expiry) = (class.parse().unwrap(), "20261224".parse().unwrap());
        bench.broker.settle(&class, expiry, px(price)).unwrap();
        let told = bench.told();
        // A series settles once.
        bench.broker.settle(&class, expiry, px(price)).unwrap();
        assert_eq!(bench.told(), [""; 0]);
        let at = format!("{} ", LAST_TRADE + 1);
        told.iter().map(|line| line.replace(&at, "")).collect()
    }

    #[test]
    fn an_index_option_is_settled_in_cash_or_expires_worthless() {
        let held = [(CALL, 2, "4.00"), (PUT, 1, "3.00"), (SPY_CALL, 1, "1.00")];
        assert_eq!(
            settled(&held, "SPXW", "5907.50"),
            [
                format!("expiry {CALL} 2 settled 1500.00 at 5907.50"),
                format!("fees {CALL}.expiry 5.00 + ?"),
                format!("expiry {PUT} 1 worthless"),
                format!("fees {PUT}.expiry 0.00 + ?"),
                format!("positions STREAM {CALL} 0 {PUT} 0"),
                // 2 × 3.50 × 100, less 300.00, less the fee. The third is still held for 100.00.
                "account 10395.00 cash 10295.00".to_owned(),
            ]
        );
        // The other way round, and short.
        let held = [(CALL, -2, "4.00"), (PUT, -1, "3.00")];
        assert_eq!(
            settled(&held, "SPXW", "5890.00"),
            [
                format!("expiry {CALL} -2 worthless"),
                format!("fees {CALL}.expiry 0.00 + ?"),
                format!("expiry {PUT} -1 settled -1000.00 at 5890.00"),
                format!("fees {PUT}.expiry 5.00 + ?"),
                format!("positions STREAM {CALL} 0 {PUT} 0"),
                // 800.00 are kept, and 1000.00 − 300.00 are lost.
                "account 10095.00 cash 10095.00".to_owned(),
            ]
        );
        // At the strike itself neither has a value.
        let held = [(CALL, 1, "4.00"), (PUT, 1, "3.00")];
        let at_the_strike = settled(&held, "SPXW", "5900.00");
        assert_eq!(at_the_strike[0], format!("expiry {CALL} 1 worthless"));
        assert_eq!(at_the_strike[2], format!("expiry {PUT} 1 worthless"));
    }

    #[test]
    fn an_option_on_a_fund_becomes_shares_at_its_strike() {
        // The two worked examples of 09 §5a first.
        for (contract, qty, cost, price, outcome, shares, account) in [
            (
                SPY_CALL,
                1,
                "2.00",
                "503.00",
                "exercised -50000.00",
                100,
                // The shares were paid with 50300.00.
                "10095.00 cash -40205.00",
            ),
            (
                SPY_PUT,
                -1,
                "1.50",
                "498.00",
                "assigned -50000.00",
                100,
                "9945.00 cash -39855.00",
            ),
            (
                SPY_PUT,
                2,
                "1.50",
                "498.00",
                "exercised 100000.00",
                -200,
                "10095.00 cash 109695.00",
            ),
            (
                SPY_CALL,
                -2,
                "2.00",
                "503.00",
                "assigned 100000.00",
                -200,
                "9795.00 cash 110395.00",
            ),
        ] {
            let told = settled(&[(contract, qty, cost)], "SPY", price);
            assert_eq!(
                told,
                [
                    format!("expiry {contract} {qty} {outcome} at {price}"),
                    format!("fees {contract}.expiry 5.00 + ?"),
                    format!("positions STREAM {contract} 0 STK:SPY {shares} @ {price}"),
                    format!("account {account}"),
                ]
            );
        }
        // Shares that were there are told of when they change, to none as well, and only then.
        for (contract, shares, changed) in [
            (SPY_CALL, -100, format!("{SPY_CALL} 0 STK:SPY 0")),
            (SPY_PUT, 100, format!("{SPY_PUT} 0")),
        ] {
            let mut bench = Bench::new();
            let option = Holding::Contract(contract.parse().unwrap());
            let stock = Holding::DeliveredStock(UnderlyingId::Spy);
            for (holding, qty, cost) in [(option, 1, "2.00"), (stock, shares, "500.00")] {
                let held = bench.broker.hold(holding, Qty::new(qty), px(cost));
                held.unwrap();
            }
            bench.at(LAST_TRADE + 1);
            let (class, expiry) = ("SPY".parse().unwrap(), "20261224".parse().unwrap());
            bench.broker.settle(&class, expiry, px("503.00")).unwrap();
            let positions = format!("{} positions STREAM {changed}", LAST_TRADE + 1);
            assert_eq!(bench.told()[2], positions);
        }
    }

    #[test]
    fn a_contract_becomes_as_many_shares_as_its_series_says() {
        let mut bench = Bench::new();
        let shares = Deliverable::Shares(NonZeroU32::new(10).unwrap());
        bench
            .broker
            .list(series("SPY", UnderlyingId::Spy, shares), fees());
        let call = Holding::Contract(SPY_CALL.parse().unwrap());
        bench.broker.hold(call, Qty::new(2), px("2.00")).unwrap();
        bench.at(LAST_TRADE + 1);
        let (class, expiry) = ("SPY".parse().unwrap(), "20261224".parse().unwrap());
        bench.broker.settle(&class, expiry, px("503.00")).unwrap();
        let positions = format!("positions STREAM {SPY_CALL} 0 STK:SPY 20 @ 503.00");
        assert!(bench.told()[2].ends_with(&positions));
    }

    #[test]
    fn of_two_versions_of_a_series_the_last_one_counts() {
        let mut bench = Bench::new();
        let mut later = series("SPXW", UnderlyingId::Spx, Deliverable::Cash);
        later.series_version = NonZeroU32::new(2).unwrap();
        later.multiplier = Multiplier::new(10);
        let exercise = usd("7.00");
        let fees = FeeSchedule { exercise, ..fees() };
        bench.broker.list(later, fees);
        let call = Holding::Contract(CALL.parse().unwrap());
        bench.broker.hold(call, Qty::new(1), px("4.00")).unwrap();
        bench.at(LAST_TRADE + 1);
        let (class, expiry) = ("SPXW".parse().unwrap(), "20261224".parse().unwrap());
        bench.broker.settle(&class, expiry, px("5907.50")).unwrap();
        let told = bench.told();
        assert!(told[0].ends_with("settled 75.00 at 5907.50"), "{told:?}");
        assert!(told[1].ends_with(".expiry 7.00 + ?"), "{told:?}");
        // Bought for 40.00.
        assert!(told[3].ends_with("account 10028.00 cash 10028.00"));
    }

    #[test]
    fn a_series_is_settled_by_its_value_and_not_before_it_is_taken() {
        let mut bench = Bench::new();
        let expiry: ExpiryDate = "20261224".parse().unwrap();
        let spxw: OptionClass = "SPXW".parse().unwrap();
        bench.at(LAST_TRADE);
        let early = bench.broker.settle(&spxw, expiry, px("5900.00"));
        assert_eq!(early, Err(SimError::NotSettledYet));
        bench.at(LAST_TRADE + 1);
        for price in ["0.00", "-1.00"] {
            let refused = bench.broker.settle(&spxw, expiry, px(price));
            assert_eq!(refused, Err(SimError::NotASettlement));
        }
        let qqq: OptionClass = "QQQ".parse().unwrap();
        let next: ExpiryDate = "20261228".parse().unwrap();
        for (class, expiry) in [(&qqq, expiry), (&spxw, next)] {
            let refused = bench.broker.settle(class, expiry, px("5900.00"));
            assert_eq!(refused, Err(SimError::NotListed));
        }
        assert_eq!(bench.broker.settle(&spxw, expiry, px("5900.00")), Ok(()));
        assert_eq!(bench.told(), [""; 0]);
    }

    #[test]
    fn the_fee_table_knows_what_an_order_closes() {
        let mut bench = Bench::new();
        let free = FeeSchedule {
            closing_is_free: true,
            ..fees()
        };
        bench
            .broker
            .list(series("SPXW", UnderlyingId::Spx, Deliverable::Cash), free);
        bench.quote(("4.00", 50), ("4.10", 50));
        let mut paid = |side, qty| {
            bench.place(side, qty, "MKT");
            bench.at(bench.ms + 250);
            let told = bench.told();
            told[2].split_once(' ').unwrap().1.to_owned()
        };
        assert_eq!(paid(Buy, 3), "fees 1.1 1.95 + 0.90");
        assert_eq!(paid(Sell, 2), "fees 2.1 0.00 + 0.60");
        // One closes and one opens, so it is not free.
        assert_eq!(paid(Sell, 2), "fees 3.1 1.30 + 0.60");
        assert_eq!(paid(Sell, 1), "fees 4.1 0.65 + 0.30");
        assert_eq!(paid(Buy, 2), "fees 5.1 0.00 + 0.60");
        // The other way round.
        assert_eq!(paid(Sell, 1), "fees 6.1 0.65 + 0.30");
        assert_eq!(paid(Buy, 2), "fees 7.1 1.30 + 0.60");
    }

    /// The fees of the two parts of ten in which this order fills, with this table.
    fn paid_for_two_parts(fees: FeeSchedule, held: i64, side: Side) -> Vec<String> {
        let mut bench = Bench::new();
        bench
            .broker
            .list(series("SPXW", UnderlyingId::Spx, Deliverable::Cash), fees);
        if held != 0 {
            let call = Holding::Contract(CALL.parse().unwrap());
            bench.broker.hold(call, Qty::new(held), px("4.00")).unwrap();
        }
        bench.place(side, 20, "4.00");
        bench.at(300).told();
        for _ in 0..2 {
            bench.at(bench.ms + 1).quote(("4.00", 10), ("4.00", 10));
        }
        let told = bench.told();
        let fees = told.iter().filter(|line| line.contains(" fees "));
        let fees = fees.map(|line| line.split_once(" 1.").unwrap().1.to_owned());
        fees.collect()
    }

    #[test]
    fn the_least_and_the_most_count_once_for_an_order_that_fills_in_parts() {
        let least_per_order = Some(usd("8.00"));
        let least = FeeSchedule {
            least_per_order,
            ..fees()
        };
        // Ten cost 6.50 and twenty 13.00.
        let paid = paid_for_two_parts(least, 0, Buy);
        assert_eq!(paid, ["1 8.00 + 3.00", "2 5.00 + 3.00"]);
        let most = FeeSchedule {
            most_per_order: Some(usd("8.00")),
            ..fees()
        };
        let paid = paid_for_two_parts(most.clone(), 0, Buy);
        assert_eq!(paid, ["1 6.50 + 3.00", "2 1.50 + 3.00"]);
        // What closes for nothing uses up nothing of the most of what opens after it.
        let free = FeeSchedule {
            closing_is_free: true,
            ..most.clone()
        };
        for (held, side) in [(10, Sell), (-10, Buy)] {
            let paid = paid_for_two_parts(free.clone(), held, side);
            assert_eq!(paid, ["1 0.00 + 3.00", "2 6.50 + 3.00"]);
            // Where closing costs the same, it is one order as any other.
            let paid = paid_for_two_parts(most.clone(), held, side);
            assert_eq!(paid, ["1 6.50 + 3.00", "2 1.50 + 3.00"]);
        }
        // A part that closes five and opens five was paid for, so it counts.
        for (held, side) in [(5, Sell), (-5, Buy)] {
            let paid = paid_for_two_parts(free.clone(), held, side);
            assert_eq!(paid, ["1 6.50 + 3.00", "2 1.50 + 3.00"]);
        }
    }

    #[test]
    fn a_fee_on_the_money_of_a_trade_counts_the_whole_contract() {
        let rate = Rate::PerMillion(usd("20.00"));
        let charge = Charge::new(None, vec![Band { below: None, rate }]).unwrap();
        let exchange = vec![charge];
        let of_the_money = FeeSchedule { exchange, ..fees() };
        // Ten for 4.00 are 4000.00.
        let paid = paid_for_two_parts(of_the_money, 0, Buy);
        assert_eq!(paid, ["1 6.50 + 0.08", "2 6.50 + 0.08"]);
    }

    #[test]
    fn an_order_is_found_by_what_the_venue_is_certified_for() {
        use OrderLookup::{ByClientRef, ByHostId, ByNativeId, ByNothing, HistoryOnly};
        let looked_up = |lookup, knows_ended_orders| {
            let mut settings = settings();
            settings.capabilities.lookup = lookup;
            settings.capabilities.knows_ended_orders = knows_ended_orders;
            let mut bench = Bench::with(settings);
            bench.at(10);
            let mut works = bench.place(Buy, 1, "4.10");
            let mut ended = bench.place(Buy, 1, "4.15");
            let events = bench.at(260).events();
            for (order, event) in [&mut works, &mut ended].into_iter().zip(events) {
                let VenueReport::Order(report) = event.report else {
                    panic!("{event:?}");
                };
                order.host_ids = report.ids.host_ids;
            }
            // One that was never sent, with every id that such an order has.
            let never = bench.new_order();
            [works, ended, never].map(|order| {
                let report = bench.look_up(&order);
                assert_eq!(report.order_id, Some(order.order_id));
                assert_eq!(report.answer_to, Some(NO));
                // Also of an order that has ended.
                let names_terms = report.terms.is_some();
                match report.status {
                    ReportedStatus::Rejected { .. } if names_terms => "rejected",
                    ReportedStatus::Working if names_terms => "working",
                    ReportedStatus::NotAccepted => "never accepted",
                    ReportedStatus::NotFound => "not found",
                    other => panic!("{other:?}"),
                }
            })
        };
        for lookup in [ByNativeId, ByClientRef] {
            let known = ["working", "rejected", "never accepted"];
            assert_eq!(looked_up(lookup, true), known, "{lookup}");
            let known = ["working", "not found", "not found"];
            assert_eq!(looked_up(lookup, false), known, "{lookup}");
        }
        // An order without an answer has no id of the host by which it could be found.
        let known = ["working", "rejected", "not found"];
        assert_eq!(looked_up(ByHostId, true), known);
        for lookup in [HistoryOnly, ByNothing] {
            assert_eq!(looked_up(lookup, true), ["not found"; 3], "{lookup}");
        }
    }

    #[test]
    fn every_host_id_of_its_list_names_an_order() {
        let mut settings = settings();
        settings.capabilities.lookup = OrderLookup::ByHostId;
        let mut bench = Bench::with(settings);
        let mut order = bench.place(Buy, 1, "4.10");
        assert_eq!(bench.at(250).told().len(), 1);
        for (known, status) in [
            (&["1-1", "1-9"][..], ReportedStatus::Working),
            (&["1-9", "1-1"], ReportedStatus::Working),
            (&["1-9"], ReportedStatus::NotAccepted),
        ] {
            let known_ids = known.iter().map(|id| format!("{MADE_AT_START}{id}"));
            order.host_ids = known_ids.map(|id| id.parse().unwrap()).collect();
            assert_eq!(bench.look_up(&order).status, status, "{known:?}");
        }
    }

    #[test]
    fn an_order_from_before_this_broker_was_made_is_not_called_never_accepted() {
        let mut bench = Bench::new();
        bench.at(-1);
        let earlier = bench.new_order();
        bench.at(10);
        let later = bench.new_order();
        assert_eq!(bench.look_up(&earlier).status, ReportedStatus::NotFound);
        assert_eq!(bench.look_up(&later).status, ReportedStatus::NotAccepted);
    }

    #[test]
    fn an_order_has_the_ids_that_its_kind_of_venue_gives() {
        use OrderLookup::{ByClientRef, ByHostId, ByNativeId, ByNothing, HistoryOnly};
        for (lookup, native, client) in [
            (ByNativeId, true, true),
            (ByHostId, true, true),
            (ByClientRef, false, true),
            (HistoryOnly, false, false),
            (ByNothing, false, false),
        ] {
            let mut settings = settings();
            settings.capabilities.lookup = lookup;
            let mut bench = Bench::with(settings);
            let mut order = bench.place(Buy, 1, "4.10");
            let identity = order.identity.clone();
            assert_eq!(identity.native_order_id.is_some(), native, "{lookup}");
            assert_eq!(identity.client_ref.is_some(), client, "{lookup}");
            let events = bench.at(250).events();
            let VenueReport::Order(report) = &events[0].report else {
                panic!("{events:?}");
            };
            assert_eq!(report.ids.connection, Some(identity.connection));
            assert_eq!(report.ids.native_order_id, identity.native_order_id);
            assert_eq!(report.ids.client_ref, identity.client_ref);
            // The venue's own id came with the answer, and with it every order can be cancelled.
            assert_eq!(report.ids.host_ids.len(), 1);
            order.host_ids.clone_from(&report.ids.host_ids);
            order.identity.native_order_id = None;
            order.identity.client_ref = None;
            bench.cancel(&order);
            let events = bench.at(500).events();
            assert!(line(&events[0]).contains("Cancelled"), "{lookup}");
        }
    }

    #[test]
    fn no_id_is_given_twice() {
        let mut bench = Bench::before_connect(settings(), 1);
        let order_id = OrderId::draw(&mut SeededIds::new(5), TsNs(START)).unwrap();
        // Before the sign-in there is none.
        assert_eq!(bench.broker.identify(order_id), None);
        bench.broker.connect(Some(&"41".parse().unwrap()));
        let first = bench.broker.identify(order_id).unwrap();
        let second = bench.broker.identify(order_id).unwrap();
        let native =
            |identity: &NativeOrderIdentity| identity.native_order_id.as_ref().unwrap().to_string();
        assert_eq!(
            (native(&first), native(&second)),
            ("42".into(), "43".into())
        );
        // The reference comes from the id of the order, and the next one for a collision too.
        assert_ne!(first.client_ref, second.client_ref);
        let mut other = Bench::before_connect(settings(), 1);
        other.broker.connect(None);
        let same = other.broker.identify(order_id).unwrap();
        assert_eq!(
            (native(&same), &same.client_ref),
            ("1".into(), &first.client_ref)
        );
        // The journal can know less than was given, and more.
        bench.broker.connect(Some(&"7".parse().unwrap()));
        assert_eq!(native(&bench.broker.identify(order_id).unwrap()), "44");
        bench.broker.connect(Some(&"90".parse().unwrap()));
        assert_eq!(native(&bench.broker.identify(order_id).unwrap()), "91");
        // Above an id that is no number nobody can go on.
        bench.told();
        bench.broker.connect(Some(&"A7".parse().unwrap()));
        assert_eq!(bench.told(), ["0 sign-in failed"]);
        assert_eq!(bench.broker.identify(order_id), None);
        bench
            .broker
            .connect(Some(&u64::MAX.to_string().parse().unwrap()));
        assert_eq!(bench.broker.identify(order_id), None);
    }

    #[test]
    fn a_broker_that_is_made_again_gives_no_id_of_the_one_before() {
        use OrderLookup::{ByClientRef, ByHostId, ByNativeId, ByNothing, HistoryOnly};
        for lookup in [ByNativeId, ByHostId, ByClientRef, HistoryOnly, ByNothing] {
            let mut given = Vec::new();
            // One nanosecond apart, and nobody tells the second one which ids the first one gave.
            for made_ns in [0, 1] {
                let mut settings = settings();
                settings.capabilities.lookup = lookup;
                let mut bench = Bench::made_at(made_ns, settings, 1);
                bench.broker.connect(None);
                bench.quote(("4.00", 50), ("4.10", 50));
                bench.place(Buy, 1, "MKT");
                for event in bench.at(251).events() {
                    match event.report {
                        VenueReport::Order(report) if report.filled == Some(Qty::new(0)) => {
                            given.extend(report.ids.host_ids.iter().map(ToString::to_string));
                        }
                        VenueReport::Execution(report) => given.push(report.key.full_text()),
                        _ => {}
                    }
                }
            }
            assert_eq!(given.len(), 4, "{given:?}");
            let different: std::collections::BTreeSet<_> = given.iter().collect();
            assert_eq!(different.len(), 4, "{lookup} {given:?}");
        }
    }

    #[test]
    fn a_report_names_the_order_that_it_answers_or_whose_reference_comes_along() {
        use OrderLookup::{ByClientRef, ByHostId, ByNativeId, ByNothing, HistoryOnly};
        for lookup in [ByNativeId, ByHostId, ByClientRef, HistoryOnly, ByNothing] {
            let mut settings = settings();
            settings.capabilities.lookup = lookup;
            let mut bench = Bench::with(settings);
            let named = |bench: &mut Bench| {
                let events = bench.events();
                let orders = events.iter().filter_map(|event| match &event.report {
                    VenueReport::Order(report) => Some((report.order_id, &report.ids.host_ids)),
                    _ => None,
                });
                let orders = orders.map(|(id, host_ids)| (id, host_ids.clone()));
                orders.unzip::<_, _, Vec<_>, Vec<_>>()
            };
            let mut order = bench.place(Buy, 10, "4.10");
            let id = Some(order.order_id);
            let by_itself = id.filter(|_| lookup == ByClientRef);
            let (names, host_ids) = named(bench.at(250));
            assert_eq!(names, [id], "{lookup}");
            order.host_ids.clone_from(&host_ids[0]);
            bench.quote(("4.00", 50), ("4.10", 4));
            assert_eq!(named(&mut bench).0, [by_itself], "{lookup}");
            // A change, a cancel, and a cancel that is refused.
            bench.replace(&order, Buy, 9, "4.10");
            bench.at(251);
            bench.cancel(&order);
            bench.at(252);
            bench.cancel(&order);
            assert_eq!(named(bench.at(600)).0, [id; 3], "{lookup}");
            let id = Some(bench.place(Buy, 1, "4.00").order_id);
            assert_eq!(named(bench.at(900)).0, [id], "{lookup}");
            let by_itself = id.filter(|_| lookup == ByClientRef);
            assert_eq!(named(bench.at(LAST_TRADE)).0, [by_itself], "{lookup}");
            // A question about all orders is about none of them.
            let all = bench.answer(all_orders("RUN1"));
            let VenueReport::Orders { orders, .. } = &all[0].report else {
                panic!("{all:?}");
            };
            let names: Vec<_> = orders.iter().map(|order| order.order_id).collect();
            assert_eq!(names, [None, None], "{lookup}");
        }
    }

    #[test]
    fn every_report_has_the_time_at_which_it_happened() {
        let mut bench = Bench::new();
        bench.at(100);
        bench.place(Buy, 2, "4.20");
        bench.at(400).quote(("4.00", 50), ("4.10", 1));
        let (class, expiry) = ("SPXW".parse().unwrap(), "20261224".parse().unwrap());
        bench.at(LAST_TRADE + 1);
        bench.broker.settle(&class, expiry, px("5907.50")).unwrap();
        bench
            .broker
            .ask(VenueQuery::AccountSummary(account("RUN1")));
        // The engine asks for all of them long after they happened.
        bench.at(LAST_TRADE + 900);
        let mut kinds = [0; 4];
        for event in &bench.events() {
            let (kind, at) = match &event.report {
                VenueReport::Order(report) => {
                    let placed = report.terms.as_ref().unwrap().placed_ts;
                    assert_eq!(placed, Some(TsNs(START + 350_000_000)));
                    (0, report.venue_ts)
                }
                VenueReport::Execution(report) => (1, report.venue_ts),
                VenueReport::Expiry(report) => (2, report.venue_ts),
                VenueReport::AccountSummary(summary) => {
                    // What a position cost can buy nothing any more.
                    assert_eq!(Some(summary.buying_power), summary.cash);
                    (3, summary.venue_ts)
                }
                _ => continue,
            };
            assert_eq!(at, Some(event.ts_ns), "{event:?}");
            kinds[kind] += 1;
        }
        assert_eq!(kinds, [3, 1, 1, 3]);
    }

    #[test]
    fn a_question_is_answered_with_all_there_is() {
        let mut bench = Bench::new();
        bench.quote(("4.00", 50), ("4.10", 3));
        bench.place(Buy, 2, "4.10");
        bench.at(1);
        bench.place(Buy, 2, "4.10");
        bench.at(300).told();
        let answer = |bench: &mut Bench, query| {
            let events = bench.answer(query);
            let lines: Vec<_> = events.iter().map(line).collect();
            lines
        };
        assert_eq!(
            answer(&mut bench, all_orders("RUN1")),
            ["550 all orders [order 1 Filled 2/2 BUY @ 4.10] [order 2 Working 1/2 BUY @ 4.10]"]
        );
        let since = |ms: i64| executions("RUN1", START + ms * 1_000_000);
        // The fees come with the executions, because a lost report can be one of a fee.
        assert_eq!(
            answer(&mut bench, since(250)),
            [
                "800 all executions 1.1 2.1",
                "800 fees 1.1 1.30 + 0.60",
                "800 fees 2.1 0.65 + 0.30",
            ]
        );
        assert_eq!(
            answer(&mut bench, since(251)),
            ["1050 all executions 2.1", "1050 fees 2.1 0.65 + 0.30"]
        );
        assert_eq!(answer(&mut bench, since(252)), ["1300 all executions"]);
        // It cannot know what was before it was made, and says from when on it knows.
        for (asked, known) in [(-5, 0), (0, 0), (252, 252)] {
            let events = bench.answer(since(asked));
            let VenueReport::Executions { since, .. } = events[0].report else {
                panic!("{events:?}");
            };
            assert_eq!(since, TsNs(START + known * 1_000_000));
        }
        // Another account gets no answer, because an empty one would say that it holds nothing.
        for query in [
            all_orders("RUN2"),
            positions(NO, "RUN2"),
            VenueQuery::AccountSummary(account("RUN2")),
            executions("RUN2", START),
        ] {
            assert_eq!(bench.answer(query), []);
        }
    }

    #[test]
    fn an_order_book_without_history_names_only_what_works() {
        let mut settings = settings();
        settings.capabilities.knows_ended_orders = false;
        let mut bench = Bench::with(settings);
        bench.place(Buy, 1, "4.15");
        bench.place(Buy, 1, "4.10");
        bench.at(250).told();
        let events = bench.answer(all_orders("RUN1"));
        assert_eq!(
            line(&events[0]),
            "500 all orders [order 2 Working 0/1 BUY @ 4.10]"
        );
    }

    #[test]
    fn t_rsh_001_equal_ids_and_inputs_give_equal_reports_and_other_ids_change_no_fill() {
        let run = |seed| {
            let mut bench = Bench::before_connect(settings(), seed);
            bench.broker.connect(None);
            bench.quote(("4.00", 3), ("4.10", 4));
            let first = bench.place(Buy, 10, "4.30");
            bench.place(Sell, 2, "MKT");
            bench.at(400).quote(("4.10", 3), ("4.20", 4));
            bench.replace(&first, Buy, 9, "4.40");
            bench.at(700).quote(("4.00", 3), ("4.10", 4));
            bench.cancel(&first);
            bench.broker.ask(all_orders("RUN1"));
            bench.at(LAST_TRADE + 1);
            let settled = bench.broker.settle(
                &"SPXW".parse().unwrap(),
                "20261224".parse().unwrap(),
                px("5901.00"),
            );
            settled.unwrap();
            bench.events()
        };
        let (first, second, other) = (run(1), run(1), run(2));
        assert_eq!(format!("{first:?}"), format!("{second:?}"));
        assert_ne!(first, other);
        let lines = |events: &[VenueEvent]| events.iter().map(line).collect::<Vec<_>>();
        assert_eq!(lines(&first), lines(&other));
        let fills = lines(&first)
            .iter()
            .filter(|line| line.contains(" exec "))
            .count();
        assert!(fills >= 4, "{:#?}", lines(&first));
    }
}
