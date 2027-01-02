//! The account as its callers see it: one input after the other, and what came out.

mod assign;
mod at_risk;
mod at_stop;
mod back;
mod buyback;
mod cancel_all;
mod cancels;
mod changes;
mod closing;
mod cover;
mod create;
mod emergency;
mod entries;
mod exits;
mod fills;
mod flat;
mod gap;
mod held;
mod hold;
mod ids;
mod imported;
mod ladder;
mod ledger;
mod limit;
mod lost;
mod net;
mod others;
mod outage;
mod oversell;
mod owner_exit;
mod owner_target;
mod protection;
mod protection_change;
mod raise;
mod random;
mod receipt;
mod reconcile;
mod restart;
mod restore;
mod sell_bound;
mod settlement;
mod shield;
mod sync;
mod timeout;
mod trade;
mod unknown;
mod watch;
mod which_end;
mod window;

use super::*;
use crate::risk::intent::Change;
use intellect_core::contract::{Deliverable, ExerciseStyle, SeriesTimes, Settlement};
use intellect_core::contract::{ExposureKey, Holding, TickGrid, TickTier};
use intellect_core::definition::DefinitionVersion;
use intellect_core::event::OrderResolvedOffPlatform;
use intellect_core::event::{BrokerFact, OrderFill, RiskReservationReleased};
use intellect_core::event::{ExecutionConfirmed, OrderAcked, OrderSubmitted, OrderUnknown};
use intellect_core::event::{OrderCancelRequested, OrderCreated, OrderOwnerAcknowledged};
use intellect_core::id::{ConfigVersion, DecisionId, SeededIds};
use intellect_core::market_types::{OptionFigures, Quote, QuoteSide, Timed};
use intellect_core::num::{CurrencyCode, Money, Multiplier, Px, Qty};
use intellect_core::reason::{Evidence, EvidenceValue};
use intellect_core::scope::{ExecKey, UnderlyingId};
use intellect_core::signal_types::{EntryMarket, Ticket};
use intellect_core::trading_types::{
    AckOutcome, ConnectionChange, ExecutionReport, NativeId, OrderLookup, OrderMark, OrderReport,
    OrderState, QuestionNo, RejectClass, ReplaceMode, ReportSource, ReportedContract, ReportedIds,
    ReportedStatus, ReportedTerms, UnknownCause, VenueOrder, WorkingState,
};
use std::cell::Cell;
use std::collections::HashMap;

/// The start of a test on the clock of the wall. The other clock starts at zero.
const START: i64 = 1_800_000_000_000_000_000;
pub(super) const MS: i64 = 1_000_000;
/// The approval of a test ends at this time after its start.
const APPROVED_FOR: i64 = 2_000 * MS;
const ACK_TIMEOUT: i64 = 3_000 * MS;
const RUNG_INTERVAL: i64 = 1_000 * MS;
/// `md.exec_quote_max_age_ms` (18): how old a bid may be that prices a rung (REQ-MD-015).
pub(super) const EXEC: i64 = 2_000 * MS;
/// The stop ladder as it is shipped (18).
const SHIPPED: LadderSettings = LadderSettings {
    fresh_bid_max_age: Duration::from_secs(15),
    ticks_below_bid: 2,
    rung_interval: Duration::from_nanos(RUNG_INTERVAL.unsigned_abs()),
    reprices: 3,
};
/// The wait for the reports of the fees after a trade is flat.
const FEE_REPORT: i64 = 30 * 60_000 * MS;
/// The contracts of a test stop trading at this time after its start.
const CLOSE: i64 = 4 * 3_600_000 * MS;
/// The time in which a venue may not have a new order in its lookup yet.
const MIN_SETTLE: i64 = 60_000 * MS;
/// The time between two questions for the positions.
const RECONCILE: i64 = 5_000 * MS;
/// The time that the broker has for its reports after an expiry.
const SETTLEMENT_REPORT: i64 = 24 * 3_600_000 * MS;
/// What the trade of a sell holds: more than any test sells.
pub(super) const BOUGHT: u32 = 1_000;
/// Far more words and commands than a random run needs until all is said. An engine that goes on
/// after that does something again and again without a new fact.
const MOST_WITHOUT_A_FACT: usize = 1_000;

const ACCOUNT: &str = "ibkr:paper:DU1234567";
const CONTRACT: &str = "SPY:SPY:20261112:590:C";

fn usd(dollars: i128) -> Money {
    Money::from_micros(dollars * 1_000_000, CurrencyCode::Usd)
}

fn ns(time: i64) -> Duration {
    Duration::from_nanos(time.unsigned_abs())
}

fn px(cents: i64) -> Px {
    Px::from_micros(cents * 10_000)
}

fn native(id: &str) -> NativeId {
    id.parse().unwrap()
}

pub(super) fn reason() -> Reason {
    Reason::new(ReasonCode::HaltedResumeRequired, [])
}

fn reference() -> VenueContractRef {
    VenueContractRef::new(VenueId::Ibkr, "756733", NonZeroU32::MIN).unwrap()
}

/// The record of a contract. SPX is settled in cash, and the others in shares.
fn series_of(contract: &ContractId) -> OptionSeries {
    let shares = Deliverable::Shares(NonZeroU32::new(100).unwrap());
    let is_index = contract.underlying() == UnderlyingId::Spx;
    let tier = TickTier {
        below: None,
        tick: px(1),
    };
    let close = TsNs(START + CLOSE);
    OptionSeries {
        class: contract.class().clone(),
        expiry: contract.expiry(),
        series_version: NonZeroU32::MIN,
        underlying: contract.underlying(),
        currency: CurrencyCode::Usd,
        multiplier: Multiplier::new(100),
        settlement: Settlement::Pm,
        exercise_style: ExerciseStyle::European,
        times: SeriesTimes::new(close, close).unwrap(),
        deliverable: if is_index { Deliverable::Cash } else { shares },
        tick_grid: TickGrid::new(vec![tier]).unwrap(),
        symbology: vec![],
    }
}

/// The record with this multiplier. There is only the first version of it.
fn series_in(
    multiplier: i64,
    contract: &ContractId,
    version: NonZeroU32,
) -> Result<OptionSeries, Reason> {
    let known = (version == NonZeroU32::MIN).then(|| OptionSeries {
        multiplier: Multiplier::new(multiplier),
        ..series_of(contract)
    });
    known.ok_or_else(reason)
}

fn market() -> EntryMarket {
    EntryMarket {
        at: TsNs(START),
        underlying: None,
        atm_strike: None,
        quote: Quote::default(),
        greeks: None,
        vix: None,
        figures: OptionFigures::default(),
    }
}

/// An approved buy of `qty` contracts at 1.20 that holds 240 dollars.
fn intent(qty: u32) -> Intent {
    let bytes = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc5_u128.to_be_bytes();
    Intent {
        entry: Entry::Manual {
            decision_id: DecisionId::from_bytes(bytes).unwrap(),
            config: ConfigVersion::of(43, b"{}"),
            ticket: Ticket {
                account: ACCOUNT.parse().unwrap(),
                contract: CONTRACT.parse().unwrap(),
                series_version: NonZeroU32::MIN,
                qty: NonZeroU32::new(qty).unwrap(),
                price: OrderPrice::Limit(px(120)),
                target: None,
                wealth_plan: None,
                market: market(),
            },
        },
        book: Book::Paper,
        risk_capital: usd(5_000),
        bounds: Evidence::new(),
        rails: Evidence::from([("open_positions".to_owned(), EvidenceValue::Integer(1))]),
        reservation: usd(240),
        expires_at: TsNs(START + APPROVED_FOR),
    }
}

fn entry(intent: Intent) -> What {
    What::Entry {
        approved: Box::new(ApprovedIntent::for_tests(intent)),
        reference: reference(),
    }
}

/// The identity of the order that asked for one as the `number`th.
fn identity(number: u32) -> NativeOrderIdentity {
    NativeOrderIdentity {
        connection: native("7"),
        native_order_id: Some(native(&number.to_string())),
        client_ref: Some(format!("I2{number:010}").parse().unwrap()),
    }
}

/// An account with what the wiring lends it.
struct Desk {
    account: Account,
    /// Every record so far, as the journal has them.
    journal: Vec<Record>,
    /// What `sell_of` sells.
    contract: &'static str,
    /// Of every contract.
    multiplier: i64,
    ids: SeededIds,
    /// The time since the start, the same on both clocks.
    now: i64,
    command: Option<OwnerCommand>,
    connected: bool,
    identified: u32,
    /// What the venue answers for every order, when a test names it.
    identity: Option<NativeOrderIdentity>,
    capabilities: VenueCapabilities,
    replace_gap: i64,
    /// `journal.hang_limit_ms`. Only the tests of the net give a sell in CREATED any time.
    hang_limit: i64,
    fee_report: i64,
    /// The fee table of the broker for the underlying of `contract`, when a test needs one.
    fees: Option<FeeSchedule>,
    /// The official close of every underlying on the day of the test.
    official_close: Option<Px>,
    /// Between which sessions the test is, when it is.
    closed: Option<Closed>,
    /// Since when the session after the first one runs, when it does.
    next_session: Option<TsNs>,
    /// How often the account has asked for the session. It does so for each trade that it judges.
    sessions_asked: Cell<u32>,
    /// The version of the configuration that cancels what is left of an entry.
    cancels_remainder: Option<u64>,
    /// The stop ladder in each version of the configuration.
    ladder: fn(u64) -> LadderSettings,
    /// The last bid of each contract. It stands for the verdict of the market thread, which has
    /// tests of its own (`market::quotes::qualified_bid`): here it is qualified while it is at most
    /// `EXEC` old and offers something.
    bids: HashMap<ContractId, Timed<QuoteSide>>,
    /// Each shield in each version of the configuration.
    shield: fn(u64, ShieldKind) -> ShieldSettings,
    /// The market time between two moments. The session of a test is open all the time.
    market_time: fn(TsNs, TsNs) -> Option<Duration>,
    /// How long before the close the window opens, in each version of the configuration.
    window: fn(u64) -> i64,
    /// The version of a strategy that holds what it bought until the settlement.
    holds: Option<DefinitionVersion>,
    can_record: bool,
    only_less_risk: bool,
    is_replaying: bool,
    /// After every step the records so far have to tell the same account. A test that starts in the
    /// middle has no such records, and the long random runs restart now and then.
    reads_back: bool,
    /// The versions of the strategy that can be read, each with its `order_timeout_s`.
    timeouts: Vec<(u32, u32)>,
    /// By how much somebody has set the clock of the wall.
    set_by: i64,
    /// The questions that no test has answered yet, the oldest first.
    open: Vec<VenueQuery>,
    /// After a start and a return the account waits for the venue. A test of something else has
    /// none that answers.
    syncs: bool,
}

/// The number in every question that the desk gives and in every answer that a test writes. The
/// desk keeps the real ones: such an answer is to the oldest open question of its kind.
pub(super) const NO: QuestionNo = QuestionNo(0);

/// What a report of this kind says of its question.
pub(super) fn answer_to(source: ReportSource) -> Option<QuestionNo> {
    (source == ReportSource::Query).then_some(NO)
}

/// What a question is about.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Order(Option<OrderId>),
    Orders,
    Executions,
    Positions,
}

/// The number in a question, and its kind.
fn number_in(query: &mut VenueQuery) -> (&mut QuestionNo, Kind) {
    match query {
        VenueQuery::Order { no, order } => (no, Kind::Order(Some(order.order_id))),
        VenueQuery::Orders { no, .. } => (no, Kind::Orders),
        VenueQuery::Executions { no, .. } => (no, Kind::Executions),
        VenueQuery::Positions { no, .. } => (no, Kind::Positions),
        VenueQuery::AccountSummary(_) => panic!("{query:?}"),
    }
}

/// The number in an answer, the kind of its question, and the account that it is about.
fn number_to(report: &mut VenueReport) -> Option<(&mut QuestionNo, Kind, &AccountRef)> {
    match report {
        VenueReport::Order(it) => {
            let kind = Kind::Order(it.order_id);
            Some((it.answer_to.as_mut()?, kind, &it.account))
        }
        VenueReport::Orders {
            answer_to, account, ..
        } => Some((answer_to, Kind::Orders, account)),
        VenueReport::Executions {
            answer_to, account, ..
        } => Some((answer_to, Kind::Executions, account)),
        VenueReport::Positions {
            answer_to, account, ..
        } => Some((answer_to.as_mut()?, Kind::Positions, account)),
        _ => None,
    }
}

impl Desk {
    fn new() -> Self {
        let mut account = Account::new(ACCOUNT.parse().unwrap());
        account.trades.sync.is_left_out = true;
        Self {
            account,
            journal: vec![],
            contract: CONTRACT,
            multiplier: 100,
            ids: SeededIds::new(1),
            now: 0,
            command: None,
            connected: true,
            identified: 0,
            identity: None,
            capabilities: VenueCapabilities {
                replace_mode: ReplaceMode::AtomicAmend,
                lookup: OrderLookup::ByNativeId,
                knows_ended_orders: true,
                day_orders: vec![
                    OrderClass::Entry,
                    OrderClass::Target,
                    OrderClass::StopLadder,
                    OrderClass::OwnerExit,
                ],
            },
            replace_gap: 2_000 * MS,
            hang_limit: 0,
            fee_report: FEE_REPORT,
            fees: None,
            official_close: None,
            closed: None,
            next_session: None,
            sessions_asked: Cell::default(),
            cancels_remainder: None,
            ladder: |_| SHIPPED,
            bids: HashMap::new(),
            shield: |_, kind| shield::shipped(kind),
            market_time: |from, to| Some(ns(to.0 - from.0)),
            // Then it is over as soon as it opens, so only the tests of the window have one.
            window: |_| 0,
            holds: None,
            can_record: true,
            only_less_risk: false,
            is_replaying: false,
            reads_back: true,
            timeouts: vec![(1, 300)],
            set_by: 0,
            open: vec![],
            syncs: false,
        }
    }

    /// The same moment again, for another way on from it.
    fn copy(&self) -> Self {
        Self {
            account: self.account.clone(),
            journal: self.journal.clone(),
            ids: SeededIds::new(2),
            identity: self.identity.clone(),
            capabilities: self.capabilities.clone(),
            fees: self.fees.clone(),
            closed: self.closed.clone(),
            sessions_asked: Cell::default(),
            timeouts: self.timeouts.clone(),
            open: self.open.clone(),
            bids: self.bids.clone(),
            ..*self
        }
    }

    /// Gives an answer the number of its question. No question of an earlier connection has one.
    fn answers(&mut self, report: &mut VenueReport) {
        if let VenueReport::Connection { venue, change } = report
            && *venue == self.account.account.venue()
            && matches!(change, ConnectionChange::SignedIn | ConnectionChange::Lost)
        {
            self.open.clear();
        }
        let Some((no, kind, account)) = number_to(report) else {
            return;
        };
        let mut open = self.open.iter_mut().map(number_in);
        let is_it = |(known, of): (&mut QuestionNo, _)| of == kind && (*no == NO || known == no);
        if let Some(at) = open.position(is_it) {
            *no = *number_in(&mut self.open[at]).0;
            // An answer about another account can have the same number, and answers nothing here.
            if *account == self.account.account {
                self.open.remove(at);
            }
        }
    }

    /// Keeps the records of a step, and its questions with their numbers.
    fn keeps(&mut self, step: &mut Step) {
        self.journal.extend(step.records.iter().cloned());
        for query in &mut step.queries {
            self.open.push(query.clone());
            *number_in(query).0 = NO;
        }
    }

    /// With one order of 10 contracts in one of the states that an entry goes through.
    fn with_order(state: OrderState) -> (Self, OrderId) {
        let mut desk = Self::new();
        let (order_id, record) = desk.enter(intent(10));
        if state == OrderState::Created {
            return (desk, order_id);
        }
        desk.step(What::Release(record));
        match state {
            OrderState::Submitting => {}
            OrderState::Acked => {
                desk.step(said(order_id, ReportedStatus::Working, 0));
            }
            OrderState::Partial => {
                desk.step(said(order_id, ReportedStatus::Working, 0));
                desk.step(filled("a", 4));
            }
            OrderState::CancelPending => {
                desk.step(said(order_id, ReportedStatus::Working, 0));
                desk.cancel(order_id);
            }
            // To 5 contracts at 1.10.
            OrderState::ReplacePending => {
                desk.step(said(order_id, ReportedStatus::Working, 0));
                desk.change(order_id, 5, 110);
            }
            OrderState::Unknown(UnknownCause::SubmitUnanswered) => {
                desk.now += ACK_TIMEOUT;
                desk.step(What::Tick);
            }
            _ => panic!("{state:?} has no way here"),
        }
        assert_eq!(desk.state(order_id), state);
        (desk, order_id)
    }

    fn with_wiring<T>(&mut self, act: impl FnOnce(&mut Account, &mut Wiring) -> T) -> T {
        let mut identify = |_| {
            self.identified += 1;
            let own = || identity(self.identified);
            self.connected
                .then(|| self.identity.clone().unwrap_or_else(own))
        };
        let mut wiring = Wiring {
            ids: &mut self.ids,
            identify: &mut identify,
            series: &|contract, version| series_in(self.multiplier, contract, version),
            fees: &|underlying| {
                let contract: ContractId = self.contract.parse().unwrap();
                let is_it = contract.underlying() == underlying;
                self.fees.clone().filter(|_| is_it)
            },
            official_close: &|_, _| self.official_close,
            session: &|_, at| {
                self.sessions_asked.update(|number| number + 1);
                let is_next = self.next_session.is_some_and(|since| since.0 <= at.0);
                let date = if is_next { "20261112" } else { "20261111" };
                // It has closed by now. What was before had its session.
                let is_now = at.0 >= START + self.now;
                let closed = self.closed.clone().filter(|_| is_now);
                closed.map_or_else(|| Ok(date.parse().unwrap()), Err)
            },
            capabilities: &self.capabilities,
            cancels_remainder: &|version| self.cancels_remainder == Some(version),
            ladder: &self.ladder,
            qualified_bid: &|contract, now, _| {
                let bid = self.bids.get(contract)?;
                let offers = bid.value.size.is_none_or(|size| size.get() > 0);
                let is_young = super::ladder::age(bid, now) <= ns(EXEC);
                (offers && is_young).then_some(bid.value.price)
            },
            shield: &self.shield,
            market_time: &|_, from, to| (self.market_time)(from, to),
            liquidation_offset: &|version| ns((self.window)(version)),
            holds_to_settlement: &|strategy| self.holds == Some(strategy.version),
            can_record: self.can_record,
            only_less_risk: self.only_less_risk,
            is_replaying: self.is_replaying,
            hang_limit: ns(self.hang_limit),
            waits: Waits {
                ack_timeout: ns(ACK_TIMEOUT),
                replace_gap: ns(self.replace_gap),
                fee_report: ns(self.fee_report),
                unknown_min_settle: ns(MIN_SETTLE),
                settlement_report: ns(SETTLEMENT_REPORT),
                reconcile: ns(RECONCILE),
            },
        };
        self.account.trades.sync.is_left_out = !self.syncs;
        act(&mut self.account, &mut wiring)
    }

    fn step(&mut self, mut what: What) -> Step {
        if let What::Report(report) = &mut what {
            self.answers(report);
        }
        if let What::Quote { contract, quote } = &what {
            match quote.bid {
                Some(bid) => self.bids.insert(contract.clone(), bid),
                None => self.bids.remove(contract),
            };
        }
        let input = Input {
            ts_ns: TsNs(START + self.now + self.set_by),
            mono_ns: MonoNs(self.now),
            command: self.command,
            what,
        };
        let mut orders = self.account.orders.clone();
        let mut step = self.with_wiring(|account, wiring| {
            let none = Account::new(account.account.clone());
            let taken = std::mem::replace(account, none);
            let (next, step) = taken.step(input, wiring).unwrap();
            *account = next;
            step
        });
        orders.hold_what_is_said(&step.records);
        self.keeps(&mut step);
        if self.reads_back {
            self.read_back_alike();
        }
        step
    }

    /// The account as its records tell it.
    fn read_back(&self) -> Result<Restored, RestoreError> {
        let lent = Lent {
            series: &|contract, version| series_in(self.multiplier, contract, version),
            entry_timeout: &|strategy| {
                assert_eq!(strategy.id.to_string(), "spy_oss_2m");
                let mut versions = self.timeouts.iter();
                let own = versions.find(|(version, _)| *version == strategy.version.get());
                own.map(|(_, seconds)| Duration::from_secs((*seconds).into()))
            },
        };
        let account = self.account.account.clone();
        Account::restored(account, self.journal.iter().cloned(), &lent)
    }

    /// The account as its records tell it, which is what it is.
    fn read_back_alike(&self) -> Restored {
        let restored = self.read_back_with_more();
        assert_eq!(self.at_risk_in(&restored.account), self.at_risk());
        restored
    }

    /// In the same way, but no record says that a change was withdrawn. So what it raised counts
    /// again.
    fn read_back_with_more(&self) -> Restored {
        let restored = self.read_back().unwrap();
        assert_eq!(restored.differences(), []);
        let trades = |account: &Account| account.trades.by_the_records();
        assert_eq!(trades(&restored.account), trades(&self.account));
        let shields = |account: &Account| account.shields.by_the_records();
        assert_eq!(shields(&restored.account), shields(&self.account));
        let (read, runs) = (self.at_risk_in(&restored.account), self.at_risk());
        assert_eq!((read.open, read.realized), (runs.open, runs.realized));
        for entry in &runs.entries {
            let mut again = read.entries.iter();
            let again = again.find(|it| it.trade_id == entry.trade_id).unwrap();
            assert!(again.qty >= entry.qty, "{again:?} for {entry:?}");
            assert!(again.reserved.micros() >= entry.reserved.micros());
        }
        restored
    }

    fn at_risk(&self) -> AtRisk {
        self.at_risk_in(&self.account)
    }

    /// With the fee table of the desk.
    fn at_risk_in(&self, account: &Account) -> AtRisk {
        account.at_risk(&|_| self.fees.clone())
    }

    /// The engine stops and starts again, and the account comes back from its records.
    fn restart(&mut self) -> Step {
        let restored = self.read_back_alike();
        self.resume(restored)
    }

    fn resume(&mut self, mut restored: Restored) -> Step {
        restored.account.trades.sync.is_left_out = !self.syncs;
        let ts_ns = TsNs(START + self.now + self.set_by);
        let mono_ns = MonoNs(self.now);
        let mut orders = restored.account.orders.clone();
        let mut step = self.with_wiring(|account, wiring| {
            let (next, step) = restored.resume(ts_ns, mono_ns, wiring).unwrap();
            *account = next;
            step
        });
        orders.hold_what_is_said(&step.records);
        self.open.clear();
        self.keeps(&mut step);
        if self.reads_back {
            self.read_back_alike();
        }
        step
    }

    /// A sell of `qty` contracts at 1.60 that rests as the target.
    fn protect(&mut self, qty: u32) -> (OrderId, EventId) {
        created(&self.sell(OrderPurpose::Protect(OrderMark::FillProtection), qty))
    }

    /// Asks for a sell at 1.60 in a trade of its own, which holds `BOUGHT` contracts.
    fn sell(&mut self, purpose: OrderPurpose, qty: u32) -> Step {
        let trade_id = self.has_bought(BOUGHT);
        self.sell_of(trade_id, purpose, qty)
    }

    /// A trade that holds so many contracts, without the steps that lead there. The owner watches
    /// over it, so nothing protects it.
    fn has_bought(&mut self, qty: u32) -> TradeId {
        let ts_ns = TsNs(START + self.now);
        let trade_id = TradeId::draw(&mut self.ids, ts_ns).unwrap();
        let order_id = OrderId::draw(&mut self.ids, ts_ns).unwrap();
        // No number that an order of a test gets.
        let number = 1_000 + u32::try_from(self.journal.len()).unwrap();
        let contract = self.order_contract();
        let bought = ExecutionReport {
            ids: numbered(&number.to_string()),
            contract: ReportedContract {
                native: "756733".to_owned(),
                holding: Some(Holding::Contract(contract.contract_id.clone())),
            },
            ..execution(&format!("bought {number}"), qty.into())
        };
        let account = self.account.account.clone();
        let planned = super::trade::planned(trade_id, account.clone(), &intent(qty));
        let created = OrderCreated {
            order_id,
            trade_id,
            account,
            contract: contract.clone(),
            purpose: OrderPurpose::Entry,
            terms: terms(Side::Buy, qty, 120),
            identity: identity(number),
            wealth_plan: None,
            reservation: usd(0),
            without_list: Some(false),
        };
        self.in_a_turn(|account, turn| {
            turn.record(Some(trade_id), Event::TradePlanned(planned.clone()))?;
            turn.record(Some(trade_id), Event::OrderCreated(created))?;
            let sent = Event::OrderSubmitted(OrderSubmitted { order_id });
            turn.record(Some(trade_id), sent)?;
            let Account { orders, trades, .. } = account;
            for record in &turn.step.records {
                orders.replay(record).unwrap();
            }
            let series = series_of(&contract.contract_id);
            trades.enter(planned, contract.contract_id, series);
            orders.executed(bought, trades, turn)?;
            trades.follow(orders, turn)
        });
        assert_eq!(self.state(order_id), OrderState::Filled);
        trade_id
    }

    /// Asks for a sell at 1.60. Only the protection and the exits create one, so no input does.
    fn sell_of(&mut self, trade_id: TradeId, purpose: OrderPurpose, qty: u32) -> Step {
        let new = NewOrder {
            contract: self.order_contract(),
            purpose,
            terms: terms(Side::Sell, qty, 160),
            wealth_plan: None,
            reservation: usd(0),
            without_list: false,
            expires_at: None,
        };
        self.in_a_turn(|account, turn| {
            account.orders.create(trade_id, None, new, turn)?;
            Ok(())
        })
    }

    /// The command of this record leaves although no bound on the sells was asked: a mistake that
    /// only the excess rule can still meet.
    fn slips_out(&mut self, record: EventId) -> Step {
        self.in_a_turn(|account, turn| {
            account.orders.release(record, turn)?;
            account.follow(turn)
        })
    }

    fn order_contract(&self) -> OrderContract {
        OrderContract {
            contract_id: self.contract.parse().unwrap(),
            series_version: NonZeroU32::MIN,
            reference: reference(),
        }
    }

    /// A step of something that no input does.
    fn in_a_turn(
        &mut self,
        act: impl FnOnce(&mut Account, &mut Turn) -> Result<(), IdError>,
    ) -> Step {
        let (ts_ns, mono_ns) = (TsNs(START + self.now), MonoNs(self.now));
        let mut orders = self.account.orders.clone();
        let mut step = self.with_wiring(|account, wiring| {
            let mut turn = Turn {
                account: account.account.clone(),
                ts_ns,
                mono_ns,
                command: None,
                wiring,
                asked: account.asked,
                step: Step::default(),
            };
            act(account, &mut turn).unwrap();
            account.asked = turn.asked;
            turn.step
        });
        orders.hold_what_is_said(&step.records);
        self.keeps(&mut step);
        step
    }

    /// What comes of it when time passes.
    fn wait(&mut self, time: i64) -> Step {
        self.now += time;
        self.step(What::Tick)
    }

    /// The broker answers every question about what it holds, and names no contract but what a test
    /// has bought for its sells. Gives the last step.
    fn broker_holds_nothing(&mut self) -> Step {
        let exposure = ExposureKey {
            account: self.account.account.clone(),
            holding: Holding::Contract(self.contract.parse().unwrap()),
        };
        let held = self.account.trades.ledger.held(&exposure).unwrap_or(0);
        let answer = || match held {
            0 => holds_nothing(),
            held => trade::positions(ReportSource::Query, &[(self.contract, held)]),
        };
        let mut step = self.step(answer());
        while self.is_asking_for_positions() {
            step = self.step(answer());
        }
        step
    }

    fn is_asking_for_positions(&self) -> bool {
        let is_it = |query: &VenueQuery| matches!(query, VenueQuery::Positions { .. });
        self.open.iter().any(is_it)
    }

    /// Asks for every order of the venue, whatever the account needs.
    fn asks_for_all(&mut self) {
        self.in_a_turn(|_, turn| {
            turn.ask(|no, account| VenueQuery::Orders { no, account });
            Ok(())
        });
    }

    /// In the same way it asks for this order.
    fn asks_for(&mut self, order_id: OrderId) {
        let VenueQuery::Order { order, .. } = asked_for(order_id, 1, &[]) else {
            panic!("a question for an order");
        };
        self.in_a_turn(|_, turn| {
            turn.ask(|no, _| VenueQuery::Order { no, order });
            Ok(())
        });
    }

    /// The number of the oldest open question.
    fn oldest(&self) -> QuestionNo {
        *number_in(&mut self.open[0].clone()).0
    }

    fn wants_dead(&mut self, order_id: OrderId, cause: CancelCause) -> Step {
        self.step(What::Cancel { order_id, cause })
    }

    /// The owner for an entry. For a target it is the protection, which asks the orders themselves.
    fn wants_changed(&mut self, order_id: OrderId, qty: u32, cents: i64) -> Step {
        let qty = NonZeroU32::new(qty).unwrap();
        let price = OrderPrice::Limit(px(cents));
        let order = self.account.order(order_id);
        let is_target =
            order.is_some_and(|it| matches!(it.created().purpose, OrderPurpose::Protect(_)));
        if !is_target {
            return self.step(What::Change {
                order_id,
                qty,
                price,
            });
        }
        self.in_a_turn(|account, turn| {
            match account.bound().against(order_id, qty) {
                Some(reason) => turn.refuse(reason),
                None => account.change(order_id, (qty, price), None, turn)?,
            }
            account.follow(turn)
        })
    }

    /// The owner's cancel, released.
    fn cancel(&mut self, order_id: OrderId) {
        let step = self.wants_dead(order_id, CancelCause::Owner);
        self.step(What::Release(record_of(&step)));
        assert_eq!(self.state(order_id), OrderState::CancelPending);
    }

    /// A change, released.
    fn change(&mut self, order_id: OrderId, qty: u32, cents: i64) {
        let step = self.wants_changed(order_id, qty, cents);
        self.step(What::Release(record_of(&step)));
        assert_eq!(self.state(order_id), OrderState::ReplacePending);
    }

    /// The new order and the record that its command waits for.
    fn enter(&mut self, intent: Intent) -> (OrderId, EventId) {
        let step = self.step(entry(intent));
        created(&step)
    }

    fn state(&self, order_id: OrderId) -> OrderState {
        self.account.order(order_id).unwrap().state()
    }

    /// What has filled, what can still fill and what is held for it, in dollars.
    fn sums(&self, order_id: OrderId) -> (u32, u32, i128) {
        let (filled, open, held) = self.exact_sums(order_id);
        assert_eq!(held.micros() % 1_000_000, 0);
        (filled, open, held.micros() / 1_000_000)
    }

    fn exact_sums(&self, order_id: OrderId) -> (u32, u32, Money) {
        let order = self.account.order(order_id).unwrap();
        (order.filled_qty(), order.open_qty(), order.reservation())
    }
}

fn of_the_owner() -> OwnerCommand {
    let bytes = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc6_u128.to_be_bytes();
    OwnerCommand {
        id: CommandId::from_bytes(bytes).unwrap(),
        key: IdempotencyKey::from_bytes([7; 32]),
    }
}

/// The records of a step that are about orders, or about facts of the venue.
fn records(step: &Step) -> Vec<&Record> {
    let records = step.records.iter();
    records
        .filter(|record| !is_of_the_trade(&record.event))
        .collect()
}

/// The only one of these.
fn record_of(step: &Step) -> EventId {
    let [record] = records(step)[..] else {
        panic!("{step:?}");
    };
    record.event_id
}

fn created(step: &Step) -> (OrderId, EventId) {
    let Event::OrderCreated(created) = &records(step)[0].event else {
        panic!("{step:?}");
    };
    (created.order_id, record_of(step))
}

pub(super) fn terms(side: Side, qty: u32, cents: i64) -> OrderTerms {
    OrderTerms {
        side,
        qty: NonZeroU32::new(qty).unwrap(),
        price: OrderPrice::Limit(px(cents)),
        time_in_force: TimeInForce::Day,
    }
}

pub(super) fn heard(report: VenueReport) -> What {
    What::Report(Box::new(report))
}

fn told(report: OrderReport) -> What {
    heard(VenueReport::Order(report))
}

fn listed(orders: Vec<OrderReport>) -> What {
    heard(VenueReport::Orders {
        answer_to: NO,
        account: ACCOUNT.parse().unwrap(),
        orders,
    })
}

fn sold(id: &str, qty: i64) -> What {
    heard(VenueReport::Execution(ExecutionReport {
        side: Side::Sell,
        ..execution(id, qty)
    }))
}

/// The step of an input that the account does not follow. Nothing has changed.
fn not_done(refusal: Refusal) -> Step {
    Step {
        refused: Some(refusal),
        ..Step::default()
    }
}

/// The step of an input that only leads to questions.
fn only_asks(queries: Vec<VenueQuery>) -> Step {
    Step {
        queries,
        ..Step::default()
    }
}

/// An account whose only order is a created entry of `qty` contracts.
pub(super) fn with_an_entry(qty: u32) -> Account {
    let mut desk = Desk::new();
    desk.enter(Intent {
        reservation: usd(120 * i128::from(qty)),
        ..intent(qty)
    });
    desk.account
}

/// The approval of these terms at this time after the start, for all that they can cost.
pub(super) fn raise(order_id: OrderId, qty: u32, cents: i64, now: i64) -> ApprovedChange {
    ApprovedChange::for_tests(Change {
        order_id,
        qty: NonZeroU32::new(qty).unwrap(),
        limit: px(cents),
        reservation: usd(i128::from(qty) * i128::from(cents)),
        expires_at: TsNs(START + now + APPROVED_FOR),
    })
}

/// The same as the RiskAuthority approves it: each contract at the highest limit of the order.
pub(super) fn raise_of(order: &Order, qty: u32, cents: i64, now: i64) -> ApprovedChange {
    let OrderPrice::Limit(dearest) = order.dearest_limit() else {
        panic!("{order:?}");
    };
    let cost = i128::from(qty) * i128::from(dearest.max(px(cents)).micros()) * 100;
    ApprovedChange::for_tests(Change {
        order_id: order.created().order_id,
        qty: NonZeroU32::new(qty).unwrap(),
        limit: px(cents),
        reservation: Money::from_micros(cost, CurrencyCode::Usd),
        expires_at: TsNs(START + now + APPROVED_FOR),
    })
}

/// An account whose only order is a created sell of `qty` contracts.
pub(super) fn a_sell_of(qty: u32) -> Account {
    let mut desk = Desk::new();
    desk.protect(qty);
    desk.account
}

/// One step at a time after the start, with ids that no step with another seed draws.
pub(super) fn step_at(account: Account, what: What, now: i64, seed: u64) -> (Account, Step) {
    let mut desk = Desk {
        account,
        now,
        ids: SeededIds::new(seed),
        reads_back: false,
        ..Desk::new()
    };
    let mut step = desk.step(what);
    step.queries = desk.open;
    (desk.account, step)
}

/// The step in which other terms are wanted, in the same way.
pub(super) fn changed_at(
    account: Account,
    (order_id, qty, cents): (OrderId, u32, i64),
    seed: u64,
) -> (Account, Step) {
    let mut desk = Desk {
        account,
        ids: SeededIds::new(seed),
        reads_back: false,
        ..Desk::new()
    };
    let mut step = desk.wants_changed(order_id, qty, cents);
    step.queries = desk.open;
    (desk.account, step)
}

/// The first step after a restart, in the same way. The orders are as their records tell them.
pub(super) fn restarted_at(account: Account, now: i64, seed: u64) -> (Account, Step) {
    let mut orders = account.orders.clone();
    let restored = Restored {
        account,
        differences: vec![],
        without_a_timeout: vec![],
    };
    let mut desk = Desk {
        now,
        ids: SeededIds::new(seed),
        ..Desk::new()
    };
    let (ts_ns, mono_ns) = (TsNs(START + now), MonoNs(now));
    let (account, step) = desk
        .with_wiring(|_, wiring| restored.resume(ts_ns, mono_ns, wiring))
        .unwrap();
    orders.hold_what_is_said(&step.records);
    (account, step)
}

/// What the venue says about an order that a command named, with its own count of what has filled.
pub(super) fn report(order_id: OrderId, status: ReportedStatus, filled: i64) -> OrderReport {
    OrderReport {
        account: ACCOUNT.parse().unwrap(),
        order_id: Some(order_id),
        ids: ReportedIds::default(),
        answer_to: None,
        terms: None,
        filled: Some(Qty::new(filled)),
        status,
        venue_ts: None,
        venue_code: None,
        venue_text: None,
    }
}

fn said(order_id: OrderId, status: ReportedStatus, filled: i64) -> What {
    heard(VenueReport::Order(report(order_id, status, filled)))
}

/// The answer to a question about the order.
fn answered(order_id: OrderId, status: ReportedStatus, filled: i64) -> What {
    heard(VenueReport::Order(OrderReport {
        answer_to: Some(NO),
        ..report(order_id, status, filled)
    }))
}

/// The same with the id that the venue gave the order, without which no watch ends (T-FSM-162).
fn named_answer(order_id: OrderId, status: ReportedStatus, filled: i64) -> What {
    let answer = OrderReport {
        answer_to: Some(NO),
        ..report(order_id, status, filled)
    };
    with_host_ids(answer, &["H1"])
}

/// The venue shows the order working with these terms.
pub(super) fn shown(
    order_id: OrderId,
    source: ReportSource,
    terms: OrderTerms,
    filled: i64,
) -> OrderReport {
    OrderReport {
        answer_to: answer_to(source),
        terms: Some(ReportedTerms {
            contract: execution("a", 1).contract,
            side: terms.side,
            qty: Qty::new(i64::from(terms.qty.get())),
            price: Some(terms.price),
            placed_ts: None,
        }),
        ..report(order_id, ReportedStatus::Working, filled)
    }
}

fn with_host_ids(report: OrderReport, host_ids: &[&str]) -> What {
    let ids = ReportedIds {
        host_ids: host_ids.iter().map(|id| native(id)).collect(),
        ..ReportedIds::default()
    };
    heard(VenueReport::Order(OrderReport { ids, ..report }))
}

/// The question for the order that was identified as the `number`th.
fn asked_for(order_id: OrderId, number: u32, host_ids: &[&str]) -> VenueQuery {
    let order = VenueOrder {
        order_id,
        account: ACCOUNT.parse().unwrap(),
        identity: identity(number),
        host_ids: host_ids.iter().map(|id| native(id)).collect(),
    };
    VenueQuery::Order { no: NO, order }
}

fn history() -> VenueQuery {
    VenueQuery::Executions {
        no: NO,
        account: ACCOUNT.parse().unwrap(),
        since: TsNs(START),
    }
}

/// The question for the positions.
fn what_it_holds() -> VenueQuery {
    let account = ACCOUNT.parse().unwrap();
    VenueQuery::Positions { no: NO, account }
}

/// The answer to the question for the execution history.
fn the_history(executions: Vec<ExecutionReport>) -> What {
    heard(VenueReport::Executions {
        answer_to: NO,
        account: ACCOUNT.parse().unwrap(),
        since: TsNs(START),
        executions,
    })
}

/// The answer to the question for the positions, which names none.
fn holds_nothing() -> What {
    heard(VenueReport::Positions {
        answer_to: Some(NO),
        account: ACCOUNT.parse().unwrap(),
        positions: vec![],
    })
}

/// Gives everything that proves that an order that has left was never accepted, but the word of the
/// broker for what it holds.
fn almost_never_accepted(desk: &mut Desk, order_id: OrderId) {
    desk.wait(ACK_TIMEOUT);
    desk.step(answered(order_id, ReportedStatus::NotFound, 0));
    desk.wait(MIN_SETTLE);
    desk.step(answered(order_id, ReportedStatus::NotAccepted, 0));
    desk.step(the_history(vec![]));
}

/// Takes it to NOT_ACCEPTED (T-FSM-140).
fn never_accepted(desk: &mut Desk, order_id: OrderId) -> Step {
    almost_never_accepted(desk, order_id);
    let step = desk.broker_holds_nothing();
    assert_eq!(desk.state(order_id), OrderState::NotAccepted);
    step
}

/// The execution as the venue corrects it, to this quantity.
pub(super) fn corrected(execution: &ExecutionReport, number: u32, qty: i64) -> ExecutionReport {
    let account = ACCOUNT.parse().unwrap();
    let number = NonZeroU32::new(number).unwrap();
    ExecutionReport {
        key: ExecKey::new(account, execution.key.native_exec_id(), number).unwrap(),
        qty: Qty::new(qty),
        ..execution.clone()
    }
}

/// The record that somebody wants the order dead: the cancel that is decided, or the wish alone.
fn wanted(order_id: OrderId, cause: CancelCause, is_wish: bool) -> Event {
    Event::OrderCancelRequested(OrderCancelRequested {
        order_id,
        cause,
        is_wish,
    })
}

/// The record of an outcome, with what the order holds now.
fn acked(desk: &Desk, order_id: OrderId, outcome: AckOutcome, terms: OrderTerms) -> Event {
    let order = desk.account.order(order_id).unwrap();
    Event::OrderAcked(OrderAcked {
        order_id,
        outcome,
        terms,
        host_ids: vec![],
        reservation: order.reservation(),
    })
}

/// The record of an unknown order without an open change, with what it counts and holds now.
fn unknown(desk: &Desk, order_id: OrderId, cause: UnknownCause) -> Event {
    let order = desk.account.order(order_id).unwrap();
    let counted_qty = order.filled_qty() + order.open_qty();
    Event::OrderUnknown(lost(desk, order_id, cause, counted_qty))
}

/// The same record when an open change can make it more than `counted_qty`.
fn lost(desk: &Desk, order_id: OrderId, cause: UnknownCause, counted_qty: u32) -> OrderUnknown {
    OrderUnknown {
        order_id,
        cause,
        owner_acknowledged: false,
        host_ids: vec![],
        counted_qty,
        reservation: desk.account.order(order_id).unwrap().reservation(),
    }
}

/// The ids of an order that is named by its number, in the connection that gave it.
fn numbered(number: &str) -> ReportedIds {
    ReportedIds {
        connection: Some(native("7")),
        native_order_id: Some(native(number)),
        ..ReportedIds::default()
    }
}

/// The ids of an order that is named by the mark of the engine alone.
fn marked(number: u32) -> ReportedIds {
    ReportedIds {
        client_ref: identity(number).client_ref,
        ..ReportedIds::default()
    }
}

/// An execution at 1.20 of the first order that was identified.
pub(super) fn execution(id: &str, qty: i64) -> ExecutionReport {
    ExecutionReport {
        key: ExecKey::new(ACCOUNT.parse().unwrap(), id, NonZeroU32::MIN).unwrap(),
        ids: numbered("1"),
        contract: ReportedContract {
            native: "756733".to_owned(),
            holding: Some(Holding::Contract(CONTRACT.parse().unwrap())),
        },
        side: Side::Buy,
        qty: Qty::new(qty),
        px: px(120),
        venue_ts: None,
    }
}

fn filled(id: &str, qty: i64) -> What {
    heard(VenueReport::Execution(execution(id, qty)))
}

/// Whether the record says what the ledger, the trade or its protection made of a fact. The tests
/// of the orders leave these out, and `ledger`, `trade` and `protection` judge them.
pub(super) const fn is_of_the_trade(event: &Event) -> bool {
    matches!(
        event,
        Event::LedgerEntryPosted(_)
            | Event::ProtectionChanged(_)
            | Event::AllocationChanged(_)
            | Event::TradePlanned(_)
            | Event::TradeStateChanged(_)
            | Event::ReceiptIssued(_)
            | Event::ReconcileMismatch(_)
            | Event::ReconcileResolved(_)
    )
}

/// The records of a step but for those of the trade.
fn events(step: &Step) -> Vec<Event> {
    let records = records(step).into_iter();
    records.map(|record| record.event.clone()).collect()
}

/// As `events`. Everything that can come out of a step beside its records is empty.
fn only_records(step: &Step) -> Vec<Event> {
    let nothing = Step {
        records: step.records.clone(),
        ..Step::default()
    };
    assert_eq!(*step, nothing);
    events(step)
}

fn every_status() -> [ReportedStatus; 10] {
    let rejected = ReportedStatus::Rejected {
        class: RejectClass::Permanent,
        reason: reason(),
    };
    [
        ReportedStatus::Working,
        ReportedStatus::Filled,
        ReportedStatus::Cancelled,
        rejected,
        ReportedStatus::Expired,
        ReportedStatus::CancelRefused,
        ReportedStatus::ChangeRefused,
        ReportedStatus::NotFound,
        ReportedStatus::NotAccepted,
        ReportedStatus::Unlisted,
    ]
}

fn released(order_id: OrderId) -> Event {
    Event::RiskReservationReleased(RiskReservationReleased { order_id })
}
