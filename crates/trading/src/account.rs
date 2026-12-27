//! One account at one venue: the only writer of its orders and of all that follows from them
//! (06 L1).
//!
//! The account is one function (04 §4). It takes the state and one input, and gives the new state,
//! the records of that input and the commands that may leave now. The time comes with the input and
//! an id from the source that the wiring gives, so the same inputs make the same records.

mod at_risk;
mod at_stop;
mod buyback;
mod flat;
mod ladder;
mod ledger;
mod orders;
mod others;
mod owner_exit;
mod owner_target;
mod protection;
mod protection_change;
mod receipt;
mod reconcile;
mod sell_bound;
mod settlement;
mod shield;
#[cfg(test)]
mod tests;
mod told;
mod trade;
mod window;

pub use at_risk::{AtRisk, ManualEntry, OpenEntry, OpenLot, Realized};
pub use at_stop::{AtEnd, AtStop, Waits as WaitsAtStop};
pub use flat::{NotFlat, Why};
pub use ladder::{Exit, LadderSettings, NotClosed};
pub use orders::Order;
pub use owner_exit::{LimitAt, Policy};
pub use protection::{LessRisk, above};
pub use sell_bound::BoundSource;
pub use shield::{HandBack, MaxHoldAction, Missing, NextRule, Shield, ShieldSettings, SoftStop};
pub use told::OpenExit;
pub use trade::{Difference, Lent};

use crate::risk::intent::{ApprovedChange, ApprovedIntent, Change, Entry, Intent};
use intellect_core::calendar::SessionDate;
use intellect_core::contract::{
    AllocationId, ContractId, ExpiryDate, ExposureKey, Holding, OptionSeries, VenueContractRef,
};
use intellect_core::definition::StrategyId;
use intellect_core::enums::{Book, Shield as ShieldKind, Side};
use intellect_core::event::{
    CommissionReported, Event, LinkedId, OrderOwnerAcknowledged, OrderResolvedOffPlatform, Record,
    Stream,
};
use intellect_core::fees::FeeSchedule;
use intellect_core::id::{CommandId, EventId, IdError, IdSource, IdempotencyKey, OrderId, TradeId};
use intellect_core::market_types::{Quote, Timed};
use intellect_core::num::{Money, Px};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::{AccountRef, ExecKey, UnderlyingId, VenueId};
use intellect_core::signal_types::{OrderPrice, StrategyRef};
use intellect_core::time::{MonoNs, TsNs};
use intellect_core::trading_types::{
    CancelCause, ConnectionChange, EntryKind, FeeReport, Management, NativeOrderIdentity,
    OrderClass, OrderContract, OrderPurpose, OrderState, OrderTerms, QuestionNo, StopExit,
    TimeInForce, VenueCapabilities, VenueCommand, VenueQuery, VenueReport,
};
use ladder::Ladder;
use orders::{NewOrder, Orders};
use owner_target::OwnerTargets;
use protection::Protection;
use reconcile::Heard;
use sell_bound::Bound;
use shield::Shields;
use std::error::Error;
use std::fmt;
use std::num::NonZeroU32;
use std::time::Duration;
use trade::{Replay, Trades};
use window::{Held, Window};

/// The state of one account. Everybody can read it:
///
/// ```
/// use intellect_core::id::OrderId;
/// use intellect_core::trading_types::OrderState;
/// use trading::account::Account;
///
/// fn read(account: &Account, id: OrderId) -> Option<OrderState> {
///     account.order(id).map(|order| order.state())
/// }
/// ```
///
/// Nobody but its own module can write it (T-A-001):
///
/// ```compile_fail,E0616
/// use trading::account::Account;
///
/// fn write(account: &mut Account, other: Account) {
///     account.orders = other.orders;
/// }
/// ```
///
/// Nobody can copy it, so that one account never has two writers (T-A-001):
///
/// ```compile_fail,E0599
/// use trading::account::Account;
///
/// fn copy(account: &Account) -> Account {
///     account.clone()
/// }
/// ```
#[derive(Debug)]
#[cfg_attr(test, derive(Clone))]
pub struct Account {
    account: AccountRef,
    orders: Orders,
    /// With the ledger.
    trades: Trades,
    protection: Protection,
    shields: Shields,
    ladder: Ladder,
    window: Window,
    asked: Asked,
}

/// The numbers of the questions that the account has asked. A restart begins them anew, on a new
/// connection.
#[derive(Clone, Copy, Debug, Default)]
struct Asked {
    last: QuestionNo,
    /// The last one when the connection was last lost or made.
    before_connection: QuestionNo,
}

/// One input, with the time at which the trading core took it.
#[derive(Debug)]
pub struct Input {
    pub ts_ns: TsNs,
    pub mono_ns: MonoNs,
    /// The command of the owner that it comes from.
    pub command: Option<OwnerCommand>,
    pub what: What,
}

/// How a command of the owner is known again (REQ-A-017).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnerCommand {
    pub id: CommandId,
    pub key: IdempotencyKey,
}

#[derive(Debug)]
pub enum What {
    /// An entry that the RiskAuthority approved, and how the venue names its contract.
    Entry {
        approved: Box<ApprovedIntent>,
        reference: VenueContractRef,
    },
    /// The command of this record may leave now. The trading core promises that it has seen the
    /// record durable and that its re-check before dispatch has just passed (REQ-API-009); the
    /// account promises that a command leaves once, and never after it was withdrawn. The account
    /// itself judges the bound on the sells and the end of an approval once more. When it refuses,
    /// the command is withdrawn.
    Release(EventId),
    /// The command of this record may never leave: the record did not become durable in time, or
    /// the re-check failed.
    Withdraw {
        record: EventId,
        reason: Reason,
    },
    Report(Box<VenueReport>),
    /// Somebody wants the order dead. It is not forgotten until the order has ended. When the owner
    /// cancels a sell that the engine placed for itself, the owner manages the position from then on
    /// (13 §5c, point 7).
    Cancel {
        order_id: OrderId,
        cause: CancelCause,
    },
    /// The owner wants other terms for a working order. The quantity is the whole one, what has
    /// filled included. For the owner's own limit exit only the price counts: it is always for all
    /// that is open.
    Change {
        order_id: OrderId,
        qty: NonZeroU32,
        price: OrderPrice,
    },
    /// The same for the owner's own entry when it adds exposure, which the RiskAuthority approved.
    Raise(ApprovedChange),
    /// The owner knows the risk of an order of which nobody knows what became, and repeats it. That
    /// releases nothing. Whoever hands it in has asked for the password again (T-FSM-143).
    Acknowledge(OrderOwnerAcknowledged),
    /// The owner has found out from the broker that there is no such order, in the same way. That
    /// releases nothing either: a watch goes on (T-FSM-160).
    ResolvedOffPlatform(OrderResolvedOffPlatform),
    /// A rule exits this trade (13 §4, §5d). One exit of a trade runs at a time, and the one that
    /// was decided first goes on.
    StopExit {
        trade_id: TradeId,
        stop: StopExit,
        /// The record that says so. Its place in the journal tells what is newer (13 §5c).
        record: Option<EventId>,
    },
    /// The owner sells all that is open with one limit order. The exit that runs ends first.
    LimitExit {
        trade_id: TradeId,
        at: LimitAt,
    },
    /// The owner sells all that is open through the ladder.
    Flatten {
        trade_id: TradeId,
        /// The owner has confirmed that it may go before the broker has said what is held, and that
        /// it opens a short when that was sold there already (13 §5c, point 9).
        is_confirmed: bool,
    },
    /// The owner says who manages the position from now on.
    Policy {
        trade_id: TradeId,
        policy: Policy,
    },
    /// The owner says which trade a sale at the broker was of (13 §1, 19 §4).
    AssignSale {
        exec_key: ExecKey,
        trade_id: TradeId,
    },
    /// The prices of a contract as they are now. A side is absent as soon as nobody knows it any
    /// more, also when the feed was lost (REQ-MD-014).
    Quote {
        contract: ContractId,
        quote: Quote,
    },
    /// The value that the broker gives a contract. A stop reads it when there is no fresh bid (13
    /// §4). `None` as soon as nobody knows it any more.
    Mark {
        contract: ContractId,
        mark: Option<Timed<Px>>,
    },
    /// Time has passed.
    Tick,
}

/// What the wiring lends to a step.
pub struct Wiring<'a> {
    pub ids: &'a mut dyn IdSource,
    /// Asks the venue how it will know a new order. `None` while it can give no identity.
    pub identify: &'a mut dyn FnMut(OrderId) -> Option<NativeOrderIdentity>,
    /// The record of a contract in the version that is named, or why there is none.
    pub series: &'a dyn Fn(&ContractId, NonZeroU32) -> Result<OptionSeries, Reason>,
    /// What the broker takes for an option on the underlying (09 §2a). `None` when no table has it.
    /// Which broker the simulator stands for is the choice of the wiring.
    pub fees: &'a dyn Fn(UnderlyingId) -> Option<FeeSchedule>,
    /// The official close of an underlying on this day, as the market data has it. `None` until it
    /// is known. An outcome at the expiry needs it when the broker names no settlement price (09
    /// §5a).
    pub official_close: &'a dyn Fn(UnderlyingId, ExpiryDate) -> Option<Px>,
    /// The session in which the options on an underlying trade at a moment, or between which ones
    /// that moment is (11 §1).
    pub session: &'a dyn Fn(UnderlyingId, TsNs) -> Result<SessionDate, Closed>,
    pub capabilities: &'a VenueCapabilities,
    /// `trade.cancel_entry_remainder_on_flat` in this version of the configuration.
    pub cancels_remainder: &'a dyn Fn(u64) -> bool,
    /// The values of the stop ladder in this version of the configuration.
    pub ladder: &'a dyn Fn(u64) -> LadderSettings,
    /// The values of a shield in this version of the configuration.
    pub shield: &'a dyn Fn(u64, ShieldKind) -> ShieldSettings,
    /// For how long the options on an underlying could be traded between two moments: the market
    /// time of 05 §3. `None` when no calendar has all of it.
    pub market_time: &'a dyn Fn(UnderlyingId, TsNs, TsNs) -> Option<Duration>,
    /// `expiry.liquidation_offset_min` in this version of the configuration.
    pub liquidation_offset: &'a dyn Fn(u64) -> Duration,
    /// `lane.{lane}.hold_to_cash_settlement` in this version of a strategy. A version that cannot
    /// be read does not hold: then the position is sold.
    pub holds_to_settlement: &'a dyn Fn(&StrategyRef) -> bool,
    /// Whether the journal or `emergency.log` takes records now (08 T-FSM-278).
    pub can_record: bool,
    /// Only `emergency.log` takes records, so a protective sell that still fits keeps its price
    /// unless a rule lowers it (10 §2).
    pub only_less_risk: bool,
    pub waits: Waits,
}

/// Between which sessions a moment is.
#[derive(Clone, Debug)]
pub struct Closed {
    /// The last session before it. `None` when no calendar has it.
    pub ended: Option<SessionDate>,
    /// When the next one opens: date, time and zone. `None` as above.
    pub next_open: Option<String>,
}

impl Closed {
    /// `next_step` is one of the sentences that 05 §5 lists for it.
    pub fn reason(&self, underlying: UnderlyingId, next_step: &str) -> Reason {
        let text = EvidenceValue::Text;
        let not_known = |what: &str| format!("a {what} that is not known yet");
        let ended = self.ended.map(|date| date.to_string());
        let next_open = self.next_open.clone();
        let evidence = [
            ("instrument", text(underlying.to_string())),
            (
                "session_date",
                text(ended.unwrap_or_else(|| not_known("date"))),
            ),
            (
                "next_open",
                text(next_open.unwrap_or_else(|| not_known("time"))),
            ),
            ("next_step", text(next_step.to_owned())),
        ];
        Reason::new(ReasonCode::SessionClosed, evidence)
    }
}

/// The settings that say how long the account waits.
#[derive(Clone, Copy, Debug)]
pub struct Waits {
    /// `venue.{venue}.ack_timeout_ms`.
    pub ack_timeout: Duration,
    /// `protection.replace_gap_max_ms`.
    pub replace_gap: Duration,
    /// `mode.fee_final_timeout_min`.
    pub fee_report: Duration,
    /// `order.unknown_min_settle_s`.
    pub unknown_min_settle: Duration,
    /// `expiry.settlement_report_timeout_h`.
    pub settlement_report: Duration,
    /// `venue.reconcile_interval_s`.
    pub reconcile: Duration,
}

/// What came out of one input.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Step {
    /// One item for the journal, in this order (10 §2).
    pub records: Vec<Record>,
    /// Each was released in this step, so it leaves now and is never given again.
    pub commands: Vec<VenueCommand>,
    pub queries: Vec<VenueQuery>,
    pub refused: Option<Refusal>,
}

/// Why the account did not do what the input asked for. Nothing has changed then, but for
/// `Unbalanced`, for a release that the bound on the sells refuses, and for a change that waited to
/// leave: it gives way to a later one also when the venue is away.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Because(Reason),
    /// The two sides of this entry are not the same, so it is not in the ledger. The fact that it
    /// follows from is recorded. Only a mistake of the engine does this: it is the HALT
    /// `ledger_unbalanced_entries` (REQ-ACC-002, 10 §4).
    Unbalanced(EntryKind),
    /// No command waits for this record: it has left or was withdrawn, or there never was one.
    NothingHeld(EventId),
    /// There is no such order here, or it has ended.
    NoOpenOrder(OrderId),
    /// There is no such trade here, or no order of the engine has entered it.
    NoTrade(TradeId),
    /// The order waits for its release or for an answer of the venue, somebody wants it dead,
    /// another submit of the account has no answer yet, or the venue of a change is away. Whoever
    /// wants the step asks again when the state has changed (08 §Order).
    NotNow(OrderId),
    /// It is known what became of the order, or the owner has said already what this says.
    NotUnknown(OrderId),
    /// The owner has to repeat this exposure, and named another one.
    NotRepeated(Money),
    /// The broker's ticket, chat or confirmation has to be named.
    NoReference(OrderId),
    /// The order has these terms already, and no change of it is open.
    NothingToChange(OrderId),
    /// The order works and cannot be changed in place: its venue cannot do that, or an answer to
    /// this change could be taken for that to an earlier one. What is wanted is reached by a cancel
    /// and a new order (T-FSM-147).
    NotInPlace(OrderId),
}

/// Why the records of an account cannot be read as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreError {
    /// This record is about an order that no record before it has created.
    NoSuchOrder(EventId, OrderId),
    /// This record is about a trade that no record before it has planned.
    NoSuchTrade(EventId),
    /// There is no record of the contract, in the version that this order was made under.
    NoSeries(EventId),
}

impl fmt::Display for RestoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSuchOrder(record, order) => {
                write!(f, "no record before {record:?} has created {order:?}")
            }
            Self::NoSuchTrade(record) => {
                write!(f, "no record before {record:?} has planned its trade")
            }
            Self::NoSeries(record) => write!(f, "the contract of {record:?} has no record"),
        }
    }
}

impl Error for RestoreError {}

/// An account as its records say it was. It becomes one again only with the questions that a
/// restart asks, so nobody can use it without them.
#[derive(Debug)]
pub struct Restored {
    account: Account,
    differences: Vec<Difference>,
    without_a_timeout: Vec<OrderId>,
}

impl Restored {
    /// The entries that can still fill and whose strategy version cannot be read, so nobody knows
    /// how long they may wait. The first step cancels them; whoever starts the account logs why.
    pub fn without_a_timeout(&self) -> &[OrderId] {
        &self.without_a_timeout
    }

    /// As the records tell it, before the first step.
    pub fn account(&self) -> &Account {
        &self.account
    }

    /// Where this build works out something else than the records say. The account goes on with the
    /// quantities of the executions and with the money of the records.
    pub fn differences(&self) -> &[Difference] {
        &self.differences
    }

    /// The first step after a restart, at this time. Nobody knows what became of an order while the
    /// engine was away: each that can still fill is unknown, and the venue is asked for it.
    pub fn resume(
        self,
        ts_ns: TsNs,
        mono_ns: MonoNs,
        wiring: &mut Wiring,
    ) -> Result<(Account, Step), IdError> {
        let Self { mut account, .. } = self;
        let mut turn = Turn {
            account: account.account.clone(),
            ts_ns,
            mono_ns,
            command: None,
            wiring,
            asked: account.asked,
            step: Step::default(),
        };
        account.orders.restarted(&mut turn)?;
        account.trades.returns(false, &turn);
        // What the owner has ordered stands before any rule is judged (T-FSM-298).
        (account.ladder).takes_up(&account.orders, &mut account.trades, &turn);
        account.follow(&mut turn)?;
        account.asked = turn.asked;
        Ok((account, turn.step))
    }
}

/// The orders that a position of one leg can need. A venue that cannot take each of them as a day
/// order gets no entry (13 §5a).
const NEEDED_AS_DAY_ORDERS: [OrderClass; 4] = [
    OrderClass::Entry,
    OrderClass::Target,
    OrderClass::StopLadder,
    OrderClass::OwnerExit,
];

impl Account {
    pub fn new(account: AccountRef) -> Self {
        Self {
            account,
            orders: Orders::default(),
            trades: Trades::default(),
            protection: Protection::default(),
            shields: Shields::default(),
            ladder: Ladder::default(),
            window: Window::default(),
            asked: Asked::default(),
        }
    }

    /// Reads an account back from its records, which come in the order of the journal.
    pub fn restored(
        account: AccountRef,
        records: impl IntoIterator<Item = Record>,
        lent: &Lent,
    ) -> Result<Restored, RestoreError> {
        let mut orders = Orders::default();
        let mut trades = Replay::new(lent);
        let mut protection = Protection::default();
        let mut shields = Shields::default();
        let mut ladder = Ladder::default();
        let mut owner_targets = OwnerTargets::default();
        for record in records {
            orders.replay(&record)?;
            trades.read(&record, &orders)?;
            protection.replay(&record);
            if let Some(trade_id) = shields.replay(&record) {
                owner_targets.ends(trade_id);
            }
            owner_targets.replay(&record.event);
            ladder.replay(&record, &orders);
        }
        let (mut trades, differences) = trades.done();
        trades.owner_targets = owner_targets;
        let without_a_timeout =
            orders.give_time_again(|trade_id| trades.strategy_of(trade_id).map(lent.entry_timeout));
        let account = Self {
            account,
            orders,
            trades,
            protection,
            shields,
            ladder,
            window: Window::default(),
            asked: Asked::default(),
        };
        Ok(Restored {
            account,
            differences,
            without_a_timeout,
        })
    }

    pub fn order(&self, id: OrderId) -> Option<&Order> {
        self.orders.get(id)
    }

    /// Each entry that the venue may have, that has not ended and that nobody wants dead, with the
    /// strategy that made it. `None`: the owner did. One that has not left is not here: its release
    /// asks the same questions and withdraws it.
    pub fn entries(&self) -> impl Iterator<Item = (OrderId, Option<&StrategyId>)> {
        let entries = self.orders.all().filter(|order| {
            let has_left = order.state() != OrderState::Created;
            let is_open = has_left && order.keeps_open().is_some() && !order.is_being_ended();
            order.created().purpose == OrderPurpose::Entry && is_open
        });
        entries.map(|order| {
            let made = order.created();
            let strategy = self.trades.strategy_of(made.trade_id);
            (made.order_id, strategy.map(|own| &own.id))
        })
    }

    /// What makes the end or the change of this protective sell less risk now. `None`: nothing does,
    /// and `emergency.log` does not take its record (10 §2).
    pub fn why_replaced(&self, order_id: OrderId) -> Option<LessRisk> {
        let order = self.orders.get(order_id)?;
        let newest = self.trades.chain(order.created().trade_id).last()?;
        protection::why_replaced(order, self.trades.ledger.get(*newest)?, &self.trades)
    }

    /// The shares whose last record says that a flatten of the owner stands.
    pub fn flattening(&self) -> impl Iterator<Item = &AllocationId> {
        self.protection.flattening()
    }

    /// Each order that can still fill, whoever placed it. One whose cancel is on its way is among
    /// them: another order can wait for its end, and only the owner's cancel stops that one too.
    pub fn can_be_cancelled(&self) -> impl Iterator<Item = OrderId> {
        let orders = self.orders.all();
        let open = orders.filter(|it| it.keeps_open().is_some());
        open.map(|order| order.created().order_id)
    }

    /// The last exit of a trade, also after its end. After a restart only what the owner has ordered
    /// is there again.
    pub fn exit(&self, trade_id: TradeId) -> Option<&Exit> {
        self.ladder.exit(trade_id)
    }

    /// Whether the exit of this trade waits because the broker has not named the position since a
    /// start or a return (19 §4). A flatten that the owner then confirms does not wait for it.
    pub fn waits_for_its_position(&self, trade_id: TradeId) -> bool {
        let not_closed = self.exit(trade_id).and_then(Exit::not_closed);
        let Some(NotClosed::Held(cause)) = not_closed else {
            return false;
        };
        let share = self.trades.ledger.get(trade_id);
        cause.code == ReasonCode::VenueNotReady
            && share.is_some_and(|share| self.trades.exit_lacks_the_position(&share.id))
    }

    /// Whether this position is in the window before its last close and the engine does not sell it,
    /// because the owner manages it or nobody does (`position.owner_managed_at_expiry`, 13 §5d).
    pub fn is_left_to_the_owner(&self, trade_id: TradeId) -> bool {
        let share = self.trades.ledger.get(trade_id);
        let held = share.zip(self.trades.held(trade_id));
        held.is_some_and(|(share, held)| self.window.leaves_to_the_owner(share, held.version))
    }

    /// Whether this trade is of this account, also one that is over.
    pub fn has_trade(&self, trade_id: TradeId) -> bool {
        self.trades.ledger.get(trade_id).is_some()
    }

    /// The trades that hold something, long or short.
    pub fn holding(&self) -> impl Iterator<Item = TradeId> {
        let held = self.trades.ledger.all().filter(|share| share.held() != 0);
        held.map(|share| share.id.trade_id)
    }

    /// Whether the money of every execution of its trades is in the books (09 §3).
    pub fn is_booked(&self) -> bool {
        let mut shares = self.trades.ledger.all();
        shares.all(|share| share.work_out().is_booked)
    }

    /// The executions and the outcomes at expiry that no trade owns, each with its quantity.
    pub fn unassigned(&self) -> impl Iterator<Item = (&ExecKey, NonZeroU32)> {
        let ledger = &self.trades.ledger;
        let open = ledger.open_unmatched(&self.account);
        let open = open.map(|it| (&it.key, it.qty.get().unsigned_abs()));
        let ends = ledger.outcomes().iter().map(|it| &it.report);
        let ends = ends.map(|it| (&it.key, ledger.left_of(it).unsigned_abs()));
        let all = open.chain(ends);
        all.filter_map(|(key, qty)| Some((key, NonZeroU32::new(u32::try_from(qty).ok()?)?)))
    }

    /// The shield of a trade. `None` when its policy has none, and before its first fill.
    pub fn shield(&self, trade_id: TradeId) -> Option<&Shield> {
        self.shields.shield(trade_id)
    }

    /// What a hand-back of this position would sell at once (13 §5c, point 12). `None` when the
    /// engine manages it already, and when nobody can rule a sale out.
    pub fn hand_back(&self, trade_id: TradeId) -> Option<HandBack> {
        self.shields.hand_back(trade_id)
    }

    /// The one way to change an account.
    ///
    /// On an error no id could be drawn. The account is gone then, and nothing of the input may be
    /// written or sent.
    pub fn step(mut self, input: Input, wiring: &mut Wiring) -> Result<(Self, Step), IdError> {
        let mut turn = Turn {
            account: self.account.clone(),
            ts_ns: input.ts_ns,
            mono_ns: input.mono_ns,
            command: input.command,
            wiring,
            asked: self.asked,
            step: Step::default(),
        };
        match input.what {
            What::Entry {
                approved,
                reference,
            } => self.enter(approved.intent(), reference, &mut turn)?,
            What::Release(record) => match self.against_the_release(record, &turn) {
                Some(reason) => {
                    let trades = &self.trades;
                    (self.orders).withdraw(record, reason.clone(), trades, &mut turn)?;
                    turn.refuse(reason);
                }
                None => self.orders.release(record, &mut turn)?,
            },
            What::Withdraw { record, reason } => {
                (self.orders).withdraw(record, reason, &self.trades, &mut turn)?;
            }
            What::Report(report) => self.report(*report, &mut turn)?,
            What::Cancel {
                order_id,
                cause: CancelCause::Owner,
            } => self.owner_cancels(order_id, &mut turn)?,
            What::Cancel { order_id, cause } => self.orders.cancel(order_id, cause, &mut turn)?,
            What::Change {
                order_id,
                qty,
                price,
            } => {
                if !self.owner_changes(order_id, price, &mut turn)
                    && !self.owner_moves_target(order_id, price, &mut turn)
                {
                    match self.bound().against(order_id, qty) {
                        Some(reason) => turn.refuse(reason),
                        None => self.change(order_id, (qty, price), None, &mut turn)?,
                    }
                }
            }
            What::LimitExit { trade_id, at } => self.limit_exit(trade_id, at, &mut turn)?,
            What::Flatten {
                trade_id,
                is_confirmed,
            } => self.flatten(trade_id, is_confirmed, &mut turn),
            What::Policy { trade_id, policy } => self.set_policy(trade_id, policy, &mut turn)?,
            What::AssignSale { exec_key, trade_id } => {
                self.trades.assign_sale(&exec_key, trade_id, &mut turn)?;
            }
            What::Raise(approved) => {
                let raise = approved.change();
                let terms = (raise.qty, OrderPrice::Limit(raise.limit));
                let over_the_bound = self.bound().against(raise.order_id, raise.qty);
                let reason = over_the_bound
                    .or_else(|| self.orders.reason_against_raise(raise.order_id, &turn))
                    .or_else(|| self.set_apart(&self.exposure_of(raise.order_id)?))
                    .or_else(|| turn.expired(raise.expires_at));
                match reason {
                    Some(reason) => turn.refuse(reason),
                    None => self.change(raise.order_id, terms, Some(raise), &mut turn)?,
                }
            }
            What::Acknowledge(known) => self.orders.acknowledged(known, &mut turn)?,
            What::ResolvedOffPlatform(resolved) => {
                self.orders.resolved_off_platform(resolved, &mut turn)?;
            }
            What::StopExit {
                trade_id,
                stop,
                record,
            } => {
                let (orders, trades) = (&self.orders, &mut self.trades);
                (self.ladder).starts(trade_id, stop, record, orders, trades, &mut turn);
            }
            What::Quote { contract, quote } => {
                if !self.ladder.hears(contract, &quote, &self.trades) {
                    return Ok((self, turn.step));
                }
            }
            What::Mark { contract, mark } => {
                if !self.shields.hears(contract, mark, &self.trades) {
                    return Ok((self, turn.step));
                }
            }
            What::Tick => self.orders.tick(&mut turn)?,
        }
        self.follow(&mut turn)?;
        self.asked = turn.asked;
        Ok((self, turn.step))
    }

    /// Does what follows from the state, whatever has changed it.
    fn follow(&mut self, turn: &mut Turn) -> Result<(), IdError> {
        self.trades.ask_the_venue(&mut self.orders, turn);
        self.orders.import(&mut self.trades, turn)?;
        self.orders.find_out(&mut self.trades, turn)?;
        self.trades.assign_sales(&self.orders, turn)?;
        self.trades.count_what_ends(0, &self.orders, turn);
        let counted = turn.step.records.len();
        self.trades.follow(&mut self.orders, turn)?;
        let Self { orders, trades, .. } = self;
        orders.say_no_old_word(|trade_id| {
            let newest = trades.chain(trade_id).last()?;
            let exit = trades.exits.get(newest);
            let flattens = exit.is_some_and(|exit| exit.exits.flatten);
            Some((trades.ledger.get(*newest)?.management, flattens))
        });
        // The shields come first: they start an exit, or say where a target is.
        let ladder = &mut self.ladder;
        let by_a_shield = self.shields.follow(ladder, orders, trades, turn)?;
        let by_the_window = self.window.follow(ladder, orders, trades, turn)?;
        if by_a_shield || by_the_window {
            // A trade is EXITING from the decision on (T-FSM-013).
            trades.follow(orders, turn)?;
        }
        (self.shields).foresees(&self.window, ladder, orders, trades, turn);
        // Then the exits: what one has begun or ended decides what the protection may do.
        self.ladder.follow(orders, trades, turn)?;
        let judged = self.protection.judged(orders, trades);
        self.protection.follow(&judged, orders, trades, turn)?;
        // Each reads what the ones before it have changed.
        sell_bound::end_the_excess(orders, trades, turn)?;
        buyback::end_the_excess(orders, trades, turn)?;
        self.protection.tell(&judged, orders, trades, turn)?;
        self.orders.end_late_entries(turn);
        let is_cut_off = trades.is_cut_off();
        self.orders.cancel_what_is_wanted_dead(is_cut_off, turn)?;
        self.trades.count_what_ends(counted, &self.orders, turn);
        Ok(())
    }

    /// While the venue is away no change is decided that could not leave. The ladder asks for none
    /// then either.
    fn change(
        &mut self,
        order_id: OrderId,
        terms: (NonZeroU32, OrderPrice),
        raise: Option<&Change>,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        if self.trades.is_cut_off() || !self.is_named(order_id) {
            self.orders.cannot_change_now(order_id, turn);
            return Ok(());
        }
        self.orders.change(order_id, terms, raise, turn)
    }

    /// Whether the venue has shown this order since it was back. A change of one that it has not can
    /// be a change of nothing (ADR-0057).
    fn is_named(&self, order_id: OrderId) -> bool {
        let order = self.orders.get(order_id);
        order.is_none_or(|order| self.trades.sync.has_named(order))
    }

    const fn bound(&self) -> Bound<'_> {
        Bound {
            orders: &self.orders,
            trades: &self.trades,
        }
    }

    /// The part of the re-check before dispatch that only the account can do (T-FSM-233).
    fn against_the_release(&self, record: EventId, turn: &Turn) -> Option<Reason> {
        let (order_id, qty) = self.orders.quantity_of(record)?;
        let over_the_bound = self.bound().against(order_id, qty);
        over_the_bound
            .or_else(|| self.orders.reason_against_release(record, turn))
            .or_else(|| turn.expired(self.orders.end_of_raise(record)?))
            .or_else(|| self.against_the_entry(order_id, turn))
            .or_else(|| self.against_the_buy(order_id, record))
            .or_else(|| self.against_the_change(order_id, turn))
            .or_else(|| self.against_the_sell(order_id, turn))
    }

    fn exposure_of(&self, order_id: OrderId) -> Option<ExposureKey> {
        let trade_id = self.orders.get(order_id)?.created().trade_id;
        Some(self.trades.ledger.get(trade_id)?.id.exposure.clone())
    }

    /// The broker can have named another position since an entry or its raise was approved.
    fn against_the_buy(&self, order_id: OrderId, record: EventId) -> Option<Reason> {
        let order = self.orders.get(order_id)?;
        let is_new = order.state() == OrderState::Created;
        let is_more = is_new || self.orders.end_of_raise(record).is_some();
        let buys = order.created().purpose == OrderPurpose::Entry && is_more;
        let exposure = self.exposure_of(order_id).filter(|_| buys)?;
        self.set_apart(&exposure)
    }

    /// The venue can have been away since the owner changed an entry.
    fn against_the_change(&self, order_id: OrderId, turn: &Turn) -> Option<Reason> {
        let order = self.orders.get(order_id)?;
        let is_change = order.waits_for_a_change();
        let is_entry = order.created().purpose == OrderPurpose::Entry;
        let is_unnamed = is_entry && is_change && !self.is_named(order_id);
        is_unnamed.then(|| turn.not_ready("it has not named this order yet since it is back"))
    }

    /// Why nothing new is bought in a contract until somebody has cleared it up (09 §6, 13 §1).
    fn set_apart(&self, exposure: &ExposureKey) -> Option<Reason> {
        let is_imported = || self.orders.has_imported(exposure, &self.trades);
        let imported = || is_imported().then(|| reconcile::imported(exposure));
        self.trades.reconciling(exposure).or_else(imported)
    }

    /// The venue can have been away since the sell was created (T-FSM-080).
    fn against_the_sell(&self, order_id: OrderId, turn: &Turn) -> Option<Reason> {
        let order = self.orders.get(order_id)?;
        let share = &self.trades.ledger.get(order.created().trade_id)?.id;
        let waits = match order.created().purpose {
            OrderPurpose::Entry | OrderPurpose::Unknown => None,
            OrderPurpose::Protect(_) => self.trades.protection_waits(&share.exposure),
            // What it needs to hear is asked in the bound.
            OrderPurpose::Exit(_) if buyback::is_buyback(order) => None,
            OrderPurpose::Exit(_) => self.trades.exit_waits(share, turn),
        };
        let is_old = self.trades.is_before_the_return(order.created_at());
        Some(turn.not_ready(waits.filter(|_| is_old)?))
    }

    /// The window can have opened since the entry was ordered.
    fn against_the_entry(&self, order_id: OrderId, turn: &Turn) -> Option<Reason> {
        let created = self.orders.get(order_id)?.created();
        let entry = Some(created).filter(|created| created.purpose == OrderPurpose::Entry)?;
        let share = self.trades.ledger.get(entry.trade_id)?;
        let held = self.trades.held(entry.trade_id)?;
        self.window.against(&held, &share.id.exposure, turn)
    }

    fn enter(
        &mut self,
        intent: &Intent,
        reference: VenueContractRef,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let (new, series) = match self.judged(intent, reference, turn) {
            Ok(taken) => taken,
            Err(reason) => {
                turn.refuse(reason);
                return Ok(());
            }
        };
        let contract_id = new.contract.contract_id.clone();
        let trade_id = TradeId::draw(turn.wiring.ids, turn.ts_ns)?;
        let planned = trade::planned(trade_id, self.account.clone(), intent);
        let created = (self.orders).create(trade_id, Some(planned.clone()), new, turn)?;
        if let Some(order_id) = created {
            self.trades.enter(planned, contract_id, series);
            if let Entry::Strategy { proposal, .. } = &intent.entry {
                let time = Duration::from_secs(proposal.entry.timeout_s.into());
                self.orders.gives_time_to_fill(order_id, time);
            }
        }
        Ok(())
    }

    /// Why the account would not take this entry now. Nothing comes of the question.
    pub(crate) fn would_refuse(
        &self,
        intent: &Intent,
        reference: VenueContractRef,
        (ts_ns, mono_ns): (TsNs, MonoNs),
        wiring: &mut Wiring,
    ) -> Option<Reason> {
        let turn = Turn {
            account: self.account.clone(),
            ts_ns,
            mono_ns,
            command: None,
            wiring,
            asked: self.asked,
            step: Step::default(),
        };
        self.judged(intent, reference, &turn).err()
    }

    /// The order that an approved entry becomes, or what the account has against it.
    fn judged(
        &self,
        intent: &Intent,
        reference: VenueContractRef,
        turn: &Turn,
    ) -> Result<(NewOrder, OptionSeries), Reason> {
        if let Some(reason) = self.reason_against(intent, turn) {
            return Err(reason);
        }
        let (contract_id, series_version, price) = match &intent.entry {
            Entry::Strategy { proposal, .. } => (
                &proposal.contract,
                proposal.series_version,
                OrderPrice::Limit(proposal.entry.limit),
            ),
            Entry::Manual { ticket, .. } => (&ticket.contract, ticket.series_version, ticket.price),
        };
        let exposure = ExposureKey {
            account: self.account.clone(),
            holding: Holding::Contract(contract_id.clone()),
        };
        let overlap = self.bound().overlap(&exposure);
        if let Some(reason) = overlap.or_else(|| self.set_apart(&exposure)) {
            return Err(reason);
        }
        let series = (turn.wiring.series)(contract_id, series_version)?;
        let (version, strategy) = match &intent.entry {
            Entry::Strategy { proposal, .. } => (proposal.config.number, Some(&proposal.strategy)),
            Entry::Manual { config, .. } => (config.number, None),
        };
        let held = Held {
            series: &series,
            management: &management_of(&intent.entry),
            version,
            strategy,
        };
        if let Some(reason) = self.window.against(&held, &exposure, turn) {
            return Err(reason);
        }
        let new = NewOrder {
            contract: OrderContract {
                contract_id: contract_id.clone(),
                series_version,
                reference,
            },
            purpose: OrderPurpose::Entry,
            terms: OrderTerms {
                side: Side::Buy,
                qty: intent.entry.qty(),
                price,
                time_in_force: TimeInForce::Day,
            },
            wealth_plan: intent.entry.wealth_plan(),
            reservation: intent.reservation,
            without_list: self.trades.lacks_the_list(),
            expires_at: Some(intent.expires_at),
        };
        match self.orders.would_refuse(&new, turn) {
            Some(reason) => Err(reason),
            None => Ok((new, series)),
        }
    }

    /// What the account itself has against an approved entry. It can refuse one and never change it
    /// (REQ-RSK-006).
    fn reason_against(&self, intent: &Intent, turn: &Turn) -> Option<Reason> {
        let simulated = self.account.venue() == VenueId::Sim;
        let for_this_account = match intent.book {
            // It was judged against the account that it would have used.
            Book::Dry => simulated,
            Book::Live | Book::Paper => *intent.entry.account() == self.account,
        };
        let day_orders = &turn.wiring.capabilities.day_orders;
        let takes_every_order = NEEDED_AS_DAY_ORDERS
            .iter()
            .all(|class| day_orders.contains(class));
        if !for_this_account {
            Some(turn.not_ready("this trade was approved for another account"))
        } else if intent.rails.is_empty() {
            Some(turn.not_ready("the limits for losses and orders were not asked about this trade"))
        } else if !takes_every_order {
            Some(turn.not_ready("it cannot take every order that a position may need"))
        } else {
            turn.expired(intent.expires_at)
        }
    }

    fn report(&mut self, report: VenueReport, turn: &mut Turn) -> Result<(), IdError> {
        // An execution goes to the ledger before anything else reads it: the order that it belongs
        // to gives it there first, and counts it only when the ledger has taken it.
        let trades = &mut self.trades;
        match report {
            VenueReport::Order(report) => self.orders.reported(&report, trades, turn),
            VenueReport::Orders {
                answer_to,
                account,
                orders,
            } => {
                if account == self.account && turn.has_asked(answer_to) {
                    trades.sync.hears(Heard::List);
                }
                (self.orders).listed(answer_to, &account, &orders, trades, turn)
            }
            VenueReport::Execution(execution) => self.orders.executed(execution, trades, turn),
            VenueReport::Executions {
                answer_to,
                account,
                since,
                executions,
            } => {
                for execution in executions {
                    self.orders.executed(execution, trades, turn)?;
                }
                if account == self.account && turn.has_asked(answer_to) {
                    trades.sync.hears(Heard::Executions(answer_to));
                }
                (self.orders).has_history(answer_to, &account, since, turn);
                Ok(())
            }
            VenueReport::Fees(fees) => self.charged(fees, turn),
            VenueReport::Positions {
                answer_to: Some(to),
                account,
                positions,
            } if account == self.account && turn.has_asked(to) => {
                trades.sync.hears(Heard::Positions);
                trades.answered(to, &positions, turn)
            }
            VenueReport::Connection {
                venue,
                change:
                    change @ (ConnectionChange::SignedIn
                    | ConnectionChange::Lost
                    | ConnectionChange::LinkLost
                    | ConnectionChange::LinkRestored),
            } if venue == self.account.venue() => {
                // A lost connection proves nothing about an order (08 §Order).
                // Without the venue's own link nothing gets through either (T-FSM-368).
                let is_lost = matches!(change, ConnectionChange::Lost | ConnectionChange::LinkLost);
                turn.asked.before_connection = turn.asked.last;
                trades.connection(is_lost);
                trades.returns(!is_lost, turn);
                if !is_lost {
                    self.orders.connected();
                }
                Ok(())
            }
            VenueReport::Expiry(expiry) => trades.expired(expiry, turn),
            VenueReport::Positions {
                account, positions, ..
            } if account == self.account => {
                trades.sent(&positions);
                Ok(())
            }
            VenueReport::Connection { .. }
            | VenueReport::AccountSummary(_)
            | VenueReport::Positions { .. } => Ok(()),
        }
    }

    fn charged(&mut self, report: FeeReport, turn: &mut Turn) -> Result<(), IdError> {
        let Some(charged) = self.trades.ledger.charge(report.clone()) else {
            return Ok(());
        };
        let reported = Event::CommissionReported(CommissionReported(report));
        let cause = turn.record(charged.trade_id, reported)?;
        turn.record_after(cause, charged.trade_id, charged.entry)
    }
}

/// Who manages the position of a new trade: the engine what a strategy bought, and the owner what
/// the owner bought (05 §4).
const fn management_of(entry: &Entry) -> Management {
    match entry {
        Entry::Strategy { proposal, .. } => Management::SystemManaged {
            shield: proposal.exit.shield,
            target_pct: Some(proposal.exit.target.pct),
        },
        Entry::Manual { ticket, .. } => Management::UserManaged {
            target_pct: match ticket.target {
                Some(target) => Some(target.pct),
                None => None,
            },
        },
    }
}

/// One step as it runs.
struct Turn<'a, 'w> {
    account: AccountRef,
    ts_ns: TsNs,
    mono_ns: MonoNs,
    command: Option<OwnerCommand>,
    wiring: &'a mut Wiring<'w>,
    asked: Asked,
    step: Step,
}

impl Turn<'_, '_> {
    /// Asks the venue, under the next number.
    fn ask(&mut self, query: impl FnOnce(QuestionNo, AccountRef) -> VenueQuery) -> QuestionNo {
        self.asked.last.0 += 1;
        let query = query(self.asked.last, self.account.clone());
        self.step.queries.push(query);
        self.asked.last
    }

    /// Whether the account has asked this question on the connection of now. The answer to any
    /// other one is no more than a report of the stream.
    fn has_asked(&self, no: QuestionNo) -> bool {
        self.asked.before_connection < no && no <= self.asked.last
    }

    /// Adds a record and gives its id, for which a command can wait.
    fn record(&mut self, trade_id: Option<TradeId>, event: Event) -> Result<EventId, IdError> {
        let command = self.command.map(|command| command.id.into());
        self.add(command, trade_id, event)
    }

    /// Adds what follows from the fact in the record `cause`.
    fn record_after(
        &mut self,
        cause: EventId,
        trade_id: Option<TradeId>,
        events: impl IntoIterator<Item = Event>,
    ) -> Result<(), IdError> {
        let mut events = events.into_iter();
        events.try_for_each(|event| self.add(Some(cause.into()), trade_id, event).map(|_| ()))
    }

    fn add(
        &mut self,
        causation_id: Option<LinkedId>,
        trade_id: Option<TradeId>,
        event: Event,
    ) -> Result<EventId, IdError> {
        let event_id = EventId::draw(self.wiring.ids, self.ts_ns)?;
        if let Event::LedgerEntryPosted(entry) = &event
            && !ledger::is_balanced(entry)
        {
            self.step.refused = Some(Refusal::Unbalanced(entry.kind.clone()));
            return Ok(event_id);
        }
        // The engine does each of its own operations once, so the record is the operation.
        let own_key = || IdempotencyKey::of(event_id.as_bytes());
        self.step.records.push(Record {
            event_id,
            stream: Stream::Account(self.account.clone()),
            ts_ns: self.ts_ns,
            mono_ns: self.mono_ns,
            causation_id,
            correlation_id: trade_id.map(Into::into),
            idempotency_key: self.command.map_or_else(own_key, |command| command.key),
            event,
        });
        Ok(event_id)
    }

    fn refuse(&mut self, reason: Reason) {
        self.step.refused = Some(Refusal::Because(reason));
    }

    /// The moment when a wait that begins now is over.
    fn after(&self, wait: Duration) -> MonoNs {
        let wait = i64::try_from(wait.as_nanos()).unwrap_or(i64::MAX);
        MonoNs(self.mono_ns.0.saturating_add(wait))
    }

    /// The reason when an approval that ends at this moment has ended.
    fn expired(&self, expires_at: TsNs) -> Option<Reason> {
        let late_ns = self.ts_ns.0.saturating_sub(expires_at.0);
        let late_ms = EvidenceValue::Integer(late_ns / 1_000_000);
        (late_ns >= 0).then(|| Reason::new(ReasonCode::IntentExpired, [("late_ms", late_ms)]))
    }

    /// The name of the venue at the start of a sentence.
    const fn venue(&self) -> &'static str {
        name_of(self.account.venue())
    }

    fn not_ready(&self, state: &str) -> Reason {
        not_ready(self.account.venue(), state)
    }
}

const fn name_of(venue: VenueId) -> &'static str {
    match venue {
        VenueId::Ibkr => "IBKR",
        VenueId::Tastytrade => "tastytrade",
        VenueId::Sim => "The simulator",
    }
}

/// `state` goes on with the sentence "{venue} is not ready: ".
pub fn not_ready(venue: VenueId, state: &str) -> Reason {
    let text = |text: &str| EvidenceValue::Text(text.to_owned());
    let evidence = [("venue", text(name_of(venue))), ("state", text(state))];
    Reason::new(ReasonCode::VenueNotReady, evidence)
}
