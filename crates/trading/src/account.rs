//! One account at one venue: the only writer of its orders and of all that follows from them
//! (06 L1).
//!
//! The account is one function (04 §4). It takes the state and one input, and gives the new state,
//! the records of that input and the commands that may leave now. The time comes with the input and
//! an id from the source that the wiring gives, so the same inputs make the same records.

mod ledger;
mod orders;
mod receipt;
mod settlement;
#[cfg(test)]
mod tests;
mod trade;

pub use orders::Order;

use crate::risk::intent::{ApprovedIntent, Entry, Intent};
use intellect_core::contract::{
    AllocationId, ContractId, ExpiryDate, ExposureKey, Holding, OptionSeries, VenueContractRef,
};
use intellect_core::enums::{Book, Side};
use intellect_core::event::{CommissionReported, Event, LinkedId, Record, Stream};
use intellect_core::fees::FeeSchedule;
use intellect_core::id::{CommandId, EventId, IdError, IdSource, IdempotencyKey, OrderId, TradeId};
use intellect_core::num::Px;
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::{AccountRef, UnderlyingId, VenueId};
use intellect_core::signal_types::OrderPrice;
use intellect_core::time::{MonoNs, TsNs};
use intellect_core::trading_types::{
    CancelCause, ConnectionChange, EntryKind, FeeReport, Management, NativeOrderIdentity,
    OrderClass, OrderContract, OrderPurpose, OrderTerms, ReportSource, TimeInForce,
    VenueCapabilities, VenueCommand, VenueQuery, VenueReport,
};
use ledger::Allocation;
use orders::{NewOrder, Orders};
use std::num::NonZeroU32;
use std::time::Duration;
use trade::Trades;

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
#[derive(Clone, Copy, Debug)]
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
    /// account promises that a command leaves once, and never after it was withdrawn.
    Release(EventId),
    /// The command of this record may never leave: the record did not become durable in time, or
    /// the re-check failed.
    Withdraw {
        record: EventId,
        reason: Reason,
    },
    Report(Box<VenueReport>),
    /// Somebody wants the order dead. It is not forgotten until the order has ended.
    Cancel {
        order_id: OrderId,
        cause: CancelCause,
    },
    /// The owner wants other terms for a working order. The quantity is the whole one, what has
    /// filled included.
    Change {
        order_id: OrderId,
        qty: NonZeroU32,
        price: OrderPrice,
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
    pub capabilities: &'a VenueCapabilities,
    /// `trade.cancel_entry_remainder_on_flat` in this version of the configuration.
    pub cancels_remainder: &'a dyn Fn(u64) -> bool,
    pub waits: Waits,
}

/// The settings that say how long the account waits.
#[derive(Clone, Copy, Debug)]
pub struct Waits {
    /// `venue.{venue}.ack_timeout_ms`.
    pub ack_timeout: Duration,
    /// `protection.replace_gap_max_ms`.
    pub replace_gap: Duration,
    /// `ladder.rung_interval_ms`.
    pub rung_interval: Duration,
    /// `mode.fee_final_timeout_min`.
    pub fee_report: Duration,
    /// `expiry.settlement_report_timeout_h`.
    pub settlement_report: Duration,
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
/// `Unbalanced`.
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
    /// The order waits for its release or for an answer of the venue, somebody wants it dead, or
    /// another submit of the account has no answer yet. Whoever wants the step asks again when the
    /// state has changed (08 §Order).
    NotNow(OrderId),
    /// The order has these terms already, and no change of it is open.
    NothingToChange(OrderId),
    /// The order works and cannot be changed in place: its venue cannot do that, or an answer to
    /// this change could be taken for that to an earlier one. What is wanted is reached by a cancel
    /// and a new order (T-FSM-147).
    NotInPlace(OrderId),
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
        }
    }

    pub fn order(&self, id: OrderId) -> Option<&Order> {
        self.orders.get(id)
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
            step: Step::default(),
        };
        match input.what {
            What::Entry {
                approved,
                reference,
            } => self.enter(approved.intent(), reference, &mut turn)?,
            What::Release(record) => self.orders.release(record, &mut turn)?,
            What::Withdraw { record, reason } => self.orders.withdraw(record, reason, &mut turn)?,
            What::Report(report) => self.report(*report, &mut turn)?,
            What::Cancel { order_id, cause } => self.orders.cancel(order_id, cause, &mut turn)?,
            What::Change {
                order_id,
                qty,
                price,
            } => self.orders.change(order_id, qty, price, &mut turn)?,
            What::Tick => self.orders.tick(&mut turn)?,
        }
        self.trades.follow(&mut self.orders, &mut turn)?;
        // The places of the protection, the ladder, the shields and the window, in this order: each
        // reads what the ones before it have changed.
        self.orders.cancel_what_is_wanted_dead(&mut turn)?;
        Ok((self, turn.step))
    }

    fn enter(
        &mut self,
        intent: &Intent,
        reference: VenueContractRef,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        if let Some(reason) = self.reason_against(intent, turn) {
            turn.refuse(reason);
            return Ok(());
        }
        let (contract_id, series_version, price) = match &intent.entry {
            Entry::Strategy { proposal, .. } => (
                &proposal.contract,
                proposal.series_version,
                OrderPrice::Limit(proposal.entry.limit),
            ),
            Entry::Manual { ticket, .. } => (&ticket.contract, ticket.series_version, ticket.price),
        };
        let series = match (turn.wiring.series)(contract_id, series_version) {
            Ok(series) => series,
            Err(reason) => {
                turn.refuse(reason);
                return Ok(());
            }
        };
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
            expires_at: Some(intent.expires_at),
        };
        let trade_id = TradeId::draw(turn.wiring.ids, turn.ts_ns)?;
        let id = AllocationId {
            exposure: ExposureKey {
                account: self.account.clone(),
                holding: Holding::Contract(contract_id.clone()),
            },
            trade_id,
        };
        let planned = trade::planned(trade_id, self.account.clone(), intent);
        self.orders
            .create(trade_id, Some(planned.clone()), new, turn)?;
        if turn.step.refused.is_none() {
            let allocation = Allocation::new(id, intent.book, planned.management, series);
            self.trades.open(planned, allocation);
        }
        Ok(())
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
            VenueReport::Order(report) => {
                self.orders.reported(&report, trades, turn)?;
                Ok(())
            }
            VenueReport::Orders { account, orders } => {
                self.orders.listed(&account, &orders, trades, turn)
            }
            VenueReport::Execution(execution) => self.orders.executed(execution, trades, turn),
            VenueReport::Executions { executions, .. } => executions
                .into_iter()
                .try_for_each(|execution| self.orders.executed(execution, trades, turn)),
            VenueReport::Fees(fees) => self.charged(fees, turn),
            // The stream is no answer: nobody knows what it had seen when it left (09 §5).
            VenueReport::Positions {
                account,
                source: ReportSource::Query,
                positions,
            } if account == self.account => trades.answered(&positions, turn),
            VenueReport::Connection {
                venue,
                change: change @ (ConnectionChange::SignedIn | ConnectionChange::Lost),
            } if venue == self.account.venue() => {
                trades.connection(change == ConnectionChange::Lost);
                Ok(())
            }
            VenueReport::Expiry(expiry) => trades.expired(expiry, turn),
            // A lost connection proves nothing about an order (08 §Order), and the others are the
            // facts of the reconciliation.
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
    step: Step,
}

impl Turn<'_, '_> {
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
        match self.account.venue() {
            VenueId::Ibkr => "IBKR",
            VenueId::Tastytrade => "tastytrade",
            VenueId::Sim => "The simulator",
        }
    }

    fn not_ready(&self, state: &str) -> Reason {
        let text = |text: &str| EvidenceValue::Text(text.to_owned());
        let evidence = [("venue", text(self.venue())), ("state", text(state))];
        Reason::new(ReasonCode::VenueNotReady, evidence)
    }
}
