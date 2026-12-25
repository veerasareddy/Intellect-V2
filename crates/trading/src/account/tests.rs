//! The account as its callers see it: one input after the other, and what came out.

mod cancels;
mod changes;
mod closing;
mod create;
mod entries;
mod fills;
mod hold;
mod ledger;
mod random;
mod receipt;
mod settlement;
mod trade;

use super::*;
use intellect_core::contract::{Deliverable, ExerciseStyle, SeriesTimes, Settlement};
use intellect_core::contract::{TickGrid, TickTier};
use intellect_core::event::{BrokerFact, OrderFill, RiskReservationReleased};
use intellect_core::event::{ExecutionConfirmed, OrderAcked, OrderSubmitted, OrderUnknown};
use intellect_core::id::{ConfigVersion, DecisionId, SeededIds};
use intellect_core::market_types::{OptionFigures, Quote};
use intellect_core::num::{CurrencyCode, Money, Multiplier, Px, Qty};
use intellect_core::reason::Evidence;
use intellect_core::scope::{ExecKey, UnderlyingId};
use intellect_core::signal_types::{EntryMarket, Ticket};
use intellect_core::trading_types::{
    AckOutcome, ConnectionChange, ExecutionReport, NativeId, OrderLookup, OrderMark, OrderReport,
    OrderState, RejectClass, ReplaceMode, ReportSource, ReportedContract, ReportedIds,
    ReportedStatus, ReportedTerms, UnknownCause, VenueOrder, WorkingState,
};

/// The start of a test on the clock of the wall. The other clock starts at zero.
const START: i64 = 1_800_000_000_000_000_000;
pub(super) const MS: i64 = 1_000_000;
/// The approval of a test ends at this time after its start.
const APPROVED_FOR: i64 = 2_000 * MS;
const ACK_TIMEOUT: i64 = 3_000 * MS;
const RUNG_INTERVAL: i64 = 1_000 * MS;
/// The wait for the reports of the fees after a trade is flat.
const FEE_REPORT: i64 = 30 * 60_000 * MS;
/// The wait for the outcome of an expiry after the close.
const SETTLEMENT_REPORT: i64 = 24 * 3_600_000 * MS;
/// The contracts of a test stop trading at this time after its start.
const CLOSE: i64 = 4 * 3_600_000 * MS;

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
        rails: Evidence::new(),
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
    fee_report: i64,
    /// The fee table of the broker for the underlying of `contract`, when a test needs one.
    fees: Option<FeeSchedule>,
    /// The official close of every underlying on the day of the test.
    official_close: Option<Px>,
    /// The version of the configuration that cancels what is left of an entry.
    cancels_remainder: Option<u64>,
}

impl Desk {
    fn new() -> Self {
        Self {
            account: Account::new(ACCOUNT.parse().unwrap()),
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
            fee_report: FEE_REPORT,
            fees: None,
            official_close: None,
            cancels_remainder: None,
        }
    }

    /// The same moment again, for another way on from it.
    fn copy(&self) -> Self {
        Self {
            account: self.account.clone(),
            ids: SeededIds::new(2),
            identity: self.identity.clone(),
            capabilities: self.capabilities.clone(),
            fees: self.fees.clone(),
            ..*self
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
            series: &|contract, version| {
                let known = (version == NonZeroU32::MIN).then(|| OptionSeries {
                    multiplier: Multiplier::new(self.multiplier),
                    ..series_of(contract)
                });
                known.ok_or_else(reason)
            },
            fees: &|underlying| {
                let contract: ContractId = self.contract.parse().unwrap();
                let is_it = contract.underlying() == underlying;
                self.fees.clone().filter(|_| is_it)
            },
            official_close: &|_, _| self.official_close,
            capabilities: &self.capabilities,
            cancels_remainder: &|version| self.cancels_remainder == Some(version),
            waits: Waits {
                ack_timeout: ns(ACK_TIMEOUT),
                replace_gap: ns(self.replace_gap),
                rung_interval: ns(RUNG_INTERVAL),
                fee_report: ns(self.fee_report),
                settlement_report: ns(SETTLEMENT_REPORT),
            },
        };
        act(&mut self.account, &mut wiring)
    }

    fn step(&mut self, what: What) -> Step {
        let input = Input {
            ts_ns: TsNs(START + self.now),
            mono_ns: MonoNs(self.now),
            command: self.command,
            what,
        };
        self.with_wiring(|account, wiring| {
            let none = Account::new(account.account.clone());
            let taken = std::mem::replace(account, none);
            let (next, step) = taken.step(input, wiring).unwrap();
            *account = next;
            step
        })
    }

    /// A sell of `qty` contracts at 1.60 that rests as the target.
    fn protect(&mut self, qty: u32) -> (OrderId, EventId) {
        created(&self.sell(OrderPurpose::Protect(OrderMark::FillProtection), qty))
    }

    /// Asks for a sell at 1.60 in a trade of its own, which holds nothing.
    fn sell(&mut self, purpose: OrderPurpose, qty: u32) -> Step {
        let ts_ns = TsNs(START + self.now);
        let trade_id = TradeId::draw(&mut self.ids, ts_ns).unwrap();
        let contract = CONTRACT.parse().unwrap();
        let series = series_of(&contract);
        let id = AllocationId {
            exposure: ExposureKey {
                account: self.account.account.clone(),
                holding: Holding::Contract(contract),
            },
            trade_id,
        };
        let step = self.sell_of(trade_id, purpose, qty);
        if step.refused.is_none() {
            let account = self.account.account.clone();
            let planned = super::trade::planned(trade_id, account, &intent(qty));
            let allocation = Allocation::new(id, planned.book, planned.management, series);
            self.account.trades.open(planned, allocation);
        }
        step
    }

    /// Asks for a sell at 1.60. Only the protection and the exits create one (M1-29, M1-31), so no
    /// input does yet.
    fn sell_of(&mut self, trade_id: TradeId, purpose: OrderPurpose, qty: u32) -> Step {
        let new = NewOrder {
            contract: OrderContract {
                contract_id: self.contract.parse().unwrap(),
                series_version: NonZeroU32::MIN,
                reference: reference(),
            },
            purpose,
            terms: terms(Side::Sell, qty, 160),
            wealth_plan: None,
            reservation: usd(0),
            expires_at: None,
        };
        self.in_a_turn(|account, turn| account.orders.create(trade_id, None, new, turn))
    }

    /// A step of something that no input does.
    fn in_a_turn(
        &mut self,
        act: impl FnOnce(&mut Account, &mut Turn) -> Result<(), IdError>,
    ) -> Step {
        let (ts_ns, mono_ns) = (TsNs(START + self.now), MonoNs(self.now));
        self.with_wiring(|account, wiring| {
            let mut turn = Turn {
                account: account.account.clone(),
                ts_ns,
                mono_ns,
                command: None,
                wiring,
                step: Step::default(),
            };
            act(account, &mut turn).unwrap();
            turn.step
        })
    }

    /// What comes of it when time passes.
    fn wait(&mut self, time: i64) -> Step {
        self.now += time;
        self.step(What::Tick)
    }

    fn wants_dead(&mut self, order_id: OrderId, cause: CancelCause) -> Step {
        self.step(What::Cancel { order_id, cause })
    }

    fn wants_changed(&mut self, order_id: OrderId, qty: u32, cents: i64) -> Step {
        self.step(What::Change {
            order_id,
            qty: NonZeroU32::new(qty).unwrap(),
            price: OrderPrice::Limit(px(cents)),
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
        let order = self.account.order(order_id).unwrap();
        let held = order.reservation().micros();
        assert_eq!(held % 1_000_000, 0);
        (order.filled_qty(), order.open_qty(), held / 1_000_000)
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
    let account = ACCOUNT.parse().unwrap();
    heard(VenueReport::Orders { account, orders })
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
    desk.enter(intent(qty));
    desk.account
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
        ..Desk::new()
    };
    let step = desk.step(what);
    (desk.account, step)
}

/// What the venue says about an order that a command named, with its own count of what has filled.
pub(super) fn report(order_id: OrderId, status: ReportedStatus, filled: i64) -> OrderReport {
    OrderReport {
        account: ACCOUNT.parse().unwrap(),
        order_id: Some(order_id),
        ids: ReportedIds::default(),
        source: ReportSource::Stream,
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
        source: ReportSource::Query,
        ..report(order_id, status, filled)
    }))
}

/// The venue shows the order working with these terms.
pub(super) fn shown(
    order_id: OrderId,
    source: ReportSource,
    terms: OrderTerms,
    filled: i64,
) -> OrderReport {
    OrderReport {
        source,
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
    VenueQuery::Order(VenueOrder {
        order_id,
        account: ACCOUNT.parse().unwrap(),
        identity: identity(number),
        host_ids: host_ids.iter().map(|id| native(id)).collect(),
    })
}

fn history() -> VenueQuery {
    VenueQuery::Executions {
        account: ACCOUNT.parse().unwrap(),
        since: TsNs(START),
    }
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

fn unknown(order_id: OrderId, cause: UnknownCause) -> Event {
    Event::OrderUnknown(OrderUnknown {
        order_id,
        cause,
        owner_acknowledged: false,
        host_ids: vec![],
    })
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

/// Whether the record says what the ledger or the trade made of a fact. The tests of the orders
/// leave these out, and `ledger` and `trade` judge them.
pub(super) const fn is_of_the_trade(event: &Event) -> bool {
    matches!(
        event,
        Event::LedgerEntryPosted(_)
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
