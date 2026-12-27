//! What goes to a venue and what comes back (04 §3, §5; 05 §1a; 31 §4).
//!
//! A report holds what the venue said and never what the engine makes of it. A value that the venue
//! did not send is `None`.

use super::order::{ClientRef, NativeId, NativeOrderIdentity, OrderTerms, RejectClass};
use crate::contract::{ContractId, Holding, VenueContractRef};
use crate::enums::{Side, closed_enum};
use crate::id::OrderId;
use crate::num::{Money, Px, Qty};
use crate::reason::Reason;
use crate::scope::{AccountRef, ExecKey, VenueId};
use crate::signal_types::OrderPrice;
use crate::time::{MonoNs, TsNs};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::num::NonZeroU32;

/// The contract of an order, as the engine and as the venue names it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderContract {
    pub contract_id: ContractId,
    /// The version of the series record that the order is made under (REQ-A-030).
    pub series_version: NonZeroU32,
    pub reference: VenueContractRef,
}

/// The order that a command or a query is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VenueOrder {
    pub order_id: OrderId,
    pub account: AccountRef,
    pub identity: NativeOrderIdentity,
    /// The ids that the venue has given it, oldest first.
    pub host_ids: Vec<NativeId>,
}

/// What the engine wants a venue to do. It changes something there, so its record comes first
/// (REQ-A-013). It has no copy: one command is released at most once.
#[derive(Debug, PartialEq, Eq)]
pub enum VenueCommand {
    Place {
        order: VenueOrder,
        contract: OrderContract,
        terms: OrderTerms,
    },
    Cancel {
        order: VenueOrder,
    },
    /// Changes an order that works. The new terms name its whole quantity.
    Replace {
        order: VenueOrder,
        contract: OrderContract,
        terms: OrderTerms,
    },
}

/// A command whose record is durable. An adapter takes nothing else.
///
/// Everybody can read it:
///
/// ```
/// use intellect_core::trading_types::{DurableCommand, VenueCommand};
///
/// fn read(durable: &DurableCommand) -> &VenueCommand {
///     durable.command()
/// }
/// ```
///
/// Nobody can copy one, so that one record is never two commands:
///
/// ```compile_fail
/// use intellect_core::trading_types::DurableCommand;
///
/// fn copy(durable: &DurableCommand) -> DurableCommand {
///     durable.clone()
/// }
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct DurableCommand(VenueCommand);

impl DurableCommand {
    /// Releases a command, after its record was seen durable. Only the trading core may do this
    /// (06 L15). The architecture test looks for the name, so nothing else may have it.
    pub fn after_durable_record(command: VenueCommand) -> Self {
        Self(command)
    }

    pub const fn command(&self) -> &VenueCommand {
        &self.0
    }
}

/// The number of a question about an account. It rises as long as the engine runs and is never used
/// twice, so an answer that names it can be late, lost or doubled and is taken for no other one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct QuestionNo(pub u64);

/// A question to a venue. It changes nothing there, so it needs no record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VenueQuery {
    /// Asks for one order, by the strongest lookup that the venue is certified for.
    Order {
        no: QuestionNo,
        order: VenueOrder,
    },
    /// Asks for every order that works and for those that have ended, as far as the venue keeps
    /// them.
    Orders {
        no: QuestionNo,
        account: AccountRef,
    },
    Executions {
        no: QuestionNo,
        account: AccountRef,
        since: TsNs,
    },
    Positions {
        no: QuestionNo,
        account: AccountRef,
    },
    /// The answer has the time of the venue, and that says how new it is.
    AccountSummary(AccountRef),
}

/// What a venue can do. The engine checks it before it routes anything there, and never makes up
/// for what is missing (REQ-A-031).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VenueCapabilities {
    pub replace_mode: ReplaceMode,
    pub lookup: OrderLookup,
    /// The lookup and the order history hold the ended orders of the session too. Only then does
    /// an order that they do not have count as never accepted (T-CONF-009).
    pub knows_ended_orders: bool,
    /// The classes that the venue takes as a day order (13 §5a).
    pub day_orders: Vec<OrderClass>,
}

closed_enum! {
    /// How a venue changes an order that works (13 §3).
    ReplaceMode {
        AtomicAmend = "ATOMIC_AMEND",
        BrokerCancelReplace = "BROKER_CANCEL_REPLACE",
        CancelThenPlace = "CANCEL_THEN_PLACE",
    }
}

closed_enum! {
    /// By what a venue finds an order (05 §1a).
    OrderLookup {
        ByHostId = "BY_HOST_ID",
        ByClientRef = "BY_CLIENT_REF",
        ByNativeId = "BY_NATIVE_ID",
        HistoryOnly = "HISTORY_ONLY",
        ByNothing = "NONE",
    }
}

closed_enum! {
    /// The classes of orders of 13 §5a.
    OrderClass {
        Entry = "ENTRY",
        Target = "TARGET",
        StopLadder = "STOP_LADDER",
        OwnerExit = "OWNER_EXIT",
        SpreadCombination = "SPREAD_COMBINATION",
        LegBuyBack = "LEG_BUY_BACK",
    }
}

/// A report of a venue, with the time at which its adapter received it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VenueEvent {
    pub ts_ns: TsNs,
    pub mono_ns: MonoNs,
    pub report: VenueReport,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VenueReport {
    Connection {
        venue: VenueId,
        change: ConnectionChange,
    },
    Order(OrderReport),
    Execution(ExecutionReport),
    Fees(FeeReport),
    Expiry(ExpiryReport),
    AccountSummary(AccountSummary),
    Positions {
        /// An answer has every position of the account. `None` is a report of the stream, which has
        /// only those that changed.
        answer_to: Option<QuestionNo>,
        account: AccountRef,
        positions: Vec<PositionReport>,
    },
    /// The answer to `VenueQuery::Orders`. The order sync looks here for each of its orders.
    Orders {
        answer_to: QuestionNo,
        account: AccountRef,
        orders: Vec<OrderReport>,
    },
    /// The answer to `VenueQuery::Executions`.
    Executions {
        answer_to: QuestionNo,
        account: AccountRef,
        /// The answer has everything from here on. It can be later than what was asked for.
        since: TsNs,
        executions: Vec<ExecutionReport>,
    },
}

/// What an adapter sees of its connection. The states are those of 08 §Venue connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectionChange {
    SignedIn,
    /// The venue refused the sign-in.
    SignInFailed(Option<VenueText>),
    HeartbeatLate,
    HeartbeatRestored,
    /// The connection stands, but the venue has lost its own link behind it. An adapter that cannot
    /// tell a late heartbeat from that says this (T-FSM-368).
    LinkLost,
    LinkRestored,
    Lost,
}

closed_enum! {
    /// How a report came: as an answer, or by itself.
    ReportSource { Query = "QUERY", Stream = "STREAM" }
}

/// The venue's own words, unchanged. They can hold an account number, so `Debug` does not show
/// them (17 §5).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VenueText(pub String);

impl fmt::Debug for VenueText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "VenueText({} bytes)", self.0.len())
    }
}

/// The ids under which a venue speaks of an order, as far as a message has them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportedIds {
    pub connection: Option<NativeId>,
    pub native_order_id: Option<NativeId>,
    /// Oldest first. One that the engine does not know yet joins the list of its order.
    pub host_ids: Vec<NativeId>,
    /// The engine's own mark. A text that is none is no mark.
    pub client_ref: Option<ClientRef>,
}

/// A contract as a venue reported it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportedContract {
    /// The venue's own reference, unchanged.
    pub native: String,
    /// `None` when the mapping knows no such reference.
    pub holding: Option<Holding>,
}

/// What a venue says about one order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderReport {
    pub account: AccountRef,
    /// The order of the command or the query that this answers. A report that answers none names one
    /// only when the venue sent the order's client reference back.
    pub order_id: Option<OrderId>,
    pub ids: ReportedIds,
    /// The question for this one order. `None` for what the venue says by itself or to a command,
    /// and in a list of orders, which names its own question.
    pub answer_to: Option<QuestionNo>,
    pub terms: Option<ReportedTerms>,
    /// What has filled by the venue's own count; of an ended order the final quantity.
    pub filled: Option<Qty>,
    pub status: ReportedStatus,
    pub venue_ts: Option<TsNs>,
    pub venue_code: Option<String>,
    pub venue_text: Option<VenueText>,
}

/// What an order at a venue asks for. It can be an order that the engine did not send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportedTerms {
    pub contract: ReportedContract,
    pub side: Side,
    pub qty: Qty,
    /// `None` for a type of order that the engine does not use.
    pub price: Option<OrderPrice>,
    pub placed_ts: Option<TsNs>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReportedStatus {
    /// It works: an acknowledgement, a change that took effect, or what a query found.
    Working,
    Filled,
    Cancelled,
    /// Only a code of the venue's list of terminal codes says so (31 §5a). The adapter reads the
    /// reason from the code and nothing from the text.
    Rejected {
        class: RejectClass,
        reason: Reason,
    },
    Expired,
    CancelRefused,
    ChangeRefused,
    /// The answer to a query does not name it. That proves nothing (REQ-A-026).
    NotFound,
    /// A lookup that knows every order of the session says that it was never accepted.
    NotAccepted,
    /// A code or a message that is on none of the venue's lists. It decides nothing.
    Unlisted,
}

/// One execution. A correction has the key of the first report with a higher `correction_seq`, and
/// names what is right now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionReport {
    pub key: ExecKey,
    pub ids: ReportedIds,
    pub contract: ReportedContract,
    pub side: Side,
    pub qty: Qty,
    pub px: Px,
    pub venue_ts: Option<TsNs>,
}

/// The fees of one execution, or of one outcome at expiry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeeReport {
    pub key: ExecKey,
    pub commission: Money,
    /// `None` when the venue names one sum only, which is the commission then.
    pub exchange: Option<Money>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionReport {
    pub contract: ReportedContract,
    /// Plus is long, minus is short.
    pub qty: Qty,
    pub avg_cost: Option<Px>,
}

/// What became of a position that its expiry ended (09 §5a). Only the venue can say it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpiryReport {
    pub key: ExecKey,
    pub contract: ReportedContract,
    /// The contracts that ended, plus for a long position and minus for a short one.
    pub qty: Qty,
    pub outcome: ExpiryOutcome,
    pub venue_ts: Option<TsNs>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExpiryOutcome {
    Worthless,
    CashSettled(Delivery),
    /// The owner's long option became stock.
    Exercised(Delivery),
    /// Another owner's exercise fell on a short option.
    Assigned(Delivery),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Delivery {
    /// What moved on the account, plus when it was received.
    pub cash: Money,
    /// The settlement price of the underlying, when the report carries it.
    pub settlement_px: Option<Px>,
}

/// The state of an account by the venue's own figures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountSummary {
    pub account: AccountRef,
    /// The net liquidation value.
    pub equity: Money,
    pub buying_power: Money,
    pub cash: Option<Money>,
    pub day_trades_left: Option<u32>,
    /// The summary's own time, which decides whether a loss came after it (30 §3).
    pub venue_ts: Option<TsNs>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::num::CurrencyCode;
    use crate::stored::is_its_sample;

    #[test]
    fn the_words_of_a_venue_are_not_shown_by_debug() {
        let text = VenueText("Order rejected for account DU1234567".to_owned());
        assert_eq!(format!("{text:?}"), "VenueText(36 bytes)");
    }

    #[test]
    fn an_outcome_of_an_expiry_is_stored_at_its_permanent_position() {
        let delivery = Delivery {
            cash: Money::from_micros(-1, CurrencyCode::Usd),
            settlement_px: None,
        };
        for (outcome, bytes) in [
            (ExpiryOutcome::Worthless, "00"),
            (ExpiryOutcome::CashSettled(delivery), "01010000"),
            (ExpiryOutcome::Exercised(delivery), "02010000"),
            (ExpiryOutcome::Assigned(delivery), "03010000"),
        ] {
            is_its_sample(&outcome, bytes);
        }
    }
}
