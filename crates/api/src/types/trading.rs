//! What the pages get and send about trades (19 §4, §5).

use crate::envelope::{Accepted, ShownReason, ts_ns_integer};
use crate::ops::config::SettingValue;
use crate::ops::session::Reauth;
use crate::types::identity::{Account, Id};
use crate::types::market::ChartBars;
use crate::types::studio::EvaluatedDefinition;
use crate::types::system::PerBook;
use crate::types::text::{Masked, OptionSide, Text, Word, words};
use intellect_core::calendar::{SessionDate, ZoneName};
use intellect_core::config::VixBucket;
use intellect_core::contract::{ContractId, ExpiryDate, ExposureKey};
use intellect_core::enums::{
    Book, Environment, ManagementPolicy, OrderType, Shield, Side, TradeOrigin, VogOutcome,
};
use intellect_core::id::{DecisionId, EventId, OrderId, ReceiptId, TradeId};
use intellect_core::num::{CurrencyCode, Money, Pct, Px, Qty, Reading};
use intellect_core::scope::{AccountRef, ExecKey, UnderlyingId, VenueId};
use intellect_core::time::TsNs;
use intellect_core::trading_types::{
    self, LadderState, LadderStep, OrderMark, RejectClass, ShieldState, VenueText,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;
use std::num::NonZeroU32;
use ts_rs::{Config, TS};

words! {
    ManagementPolicy { SystemManaged, UserManaged, ProtectionOnly, Unresolved }
    OrderMark {
        FillProtection, ShieldReprice, SoftStop, TimeStopProfitLock, ExtensionLoss, HardStop,
        MaxHold, StaleSellRescue, LiquidationWindow, OwnerModify, OwnerFlatten, OwnerLimitExit,
    }
    OrderType { Lmt, Mkt }
    RejectClass { Temporary, Permanent, Unclassified }
    ShieldState {
        Armed, TimeStopGreen, TimeStopRed, Extended, SoftStopDone, ExtensionLossDone, Exiting,
    }
    Side { Buy, Sell }
    TradeOrigin { Strategy, Manual, External }
}

/// The body of `orders.preflight`: what the owner's ticket asks for. Every check answers for these
/// values, and none of them changes one (REQ-RSK-007).
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct OrderTicket {
    // It says the venue and the environment too (05 §1).
    pub account: Account,
    pub contract: Text<ContractId>,
    pub side: Word<Side>,
    pub qty: Text<NonZeroU32>,
    #[serde(rename = "type")]
    pub order_type: Word<OrderType>,
    // Given for `LMT` and left out for `MKT`.
    #[ts(optional)]
    pub limit_px: Option<Text<Px>>,
    pub target: TicketTarget,
}

/// The profit target of a ticket.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct TicketTarget {
    pub enabled: bool,
    // Over the entry price: 0.25 is 25 %.
    pub pct: Text<Pct>,
}

/// The answer to `orders.preflight` (REQ-API-006).
#[derive(Debug, Serialize, TS)]
pub struct Preflight {
    // For one order, and only with the very values that were checked.
    pub token: String,
    #[serde(with = "ts_ns_integer")]
    #[ts(as = "i64")]
    pub expires_ts_ns: TsNs,
    pub checks: Vec<PreflightCheck>,
    pub route: OrderRoute,
    pub warnings: Vec<ShownReason>,
    // Every check passed.
    pub can_submit: bool,
    pub summary: TicketSummary,
    // The one that the checks used, and the step of the price there: the page compares the bid with
    // it before it sends (REQ-UI-019).
    pub quote: ContractQuote,
    pub tick: Text<Px>,
}

#[derive(Debug, Serialize, TS)]
pub struct PreflightCheck {
    pub name: CheckName,
    #[serde(flatten)]
    pub result: CheckResult,
    // The figures that it compared, by their names. Left out when there are none.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(as = "Option<BTreeMap<String, String>>", optional)]
    pub values: BTreeMap<String, String>,
}

/// The checks of 28 §3, and with them each rail of 30 §4 that refuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum CheckName {
    VenueReady,
    KillSwitch,
    SafetyState,
    SessionOpen,
    FeedFresh,
    TickGrid,
    FatFinger,
    MaxQty,
    MaxPositions,
    OrderRate,
    PositionCost,
    BuyingPower,
    CommittedRisk,
    DailyLoss,
}

/// A check that fails has the reason with which `orders.place` would refuse the order.
#[derive(Debug, Serialize, TS)]
#[serde(tag = "result", rename_all = "UPPERCASE")]
pub enum CheckResult {
    Pass,
    Fail(ShownReason),
}

/// Where an order goes (16 §4, §6): to an account of a broker, or to the simulator.
#[derive(Debug, Serialize, TS)]
#[serde(tag = "manual_route", rename_all = "UPPERCASE")]
pub enum OrderRoute {
    Account(AccountRoute),
    Sim,
}

/// It is made from the account, so a route to a live one always says that the money is real.
#[derive(Debug, Serialize, TS)]
pub struct AccountRoute {
    destination: Masked<AccountRef>,
    real_money: bool,
}

impl From<AccountRef> for OrderRoute {
    fn from(account: AccountRef) -> Self {
        Self::Account(AccountRoute {
            real_money: account.environment() == Environment::Live,
            destination: Masked(account),
        })
    }
}

/// What a ticket comes to.
#[derive(Debug, Serialize, TS)]
pub struct TicketSummary {
    pub cost: Amount,
    pub one_contract: Amount,
    pub max_loss: Amount,
    // Both are `null` while the target is off.
    pub target_px: Option<Text<Px>>,
    pub target_gain: Option<Amount>,
    // The budget of one trade. It sizes automated entries, so a ticket is not checked against it
    // (30 §6). `null` while the risk capital is unknown.
    pub risk_budget: Option<Amount>,
}

/// The quote of an option. What is not known is `null`.
#[derive(Debug, Serialize, TS)]
pub struct ContractQuote {
    pub bid: Option<Text<Px>>,
    pub ask: Option<Text<Px>>,
    // The age of its older side.
    pub age_ms: Option<u64>,
}

/// The body of `orders.place`: the ticket as it was checked, and one of the last two fields. `quick`
/// skips the token and the confirmation and never a check (REQ-API-009).
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct PlaceOrder {
    pub account: Account,
    pub contract: Text<ContractId>,
    pub side: Word<Side>,
    pub qty: Text<NonZeroU32>,
    #[serde(rename = "type")]
    pub order_type: Word<OrderType>,
    #[ts(optional)]
    pub limit_px: Option<Text<Px>>,
    pub target: TicketTarget,
    #[ts(optional)]
    pub preflight_token: Option<String>,
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub quick: bool,
}

/// The answer to `orders.place`: the engine has taken the order over. Whether it works, its row says.
#[derive(Debug, Serialize, TS)]
pub struct OrderPlaced {
    #[serde(flatten)]
    pub accepted: Accepted,
    pub trade_id: Id<TradeId>,
    pub order_id: Id<OrderId>,
}

/// The body of `orders.modify`: what is to change, so at least one of the two. A target and the
/// owner's own limit exit take a price and no quantity (19 §4).
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ModifyOrder {
    pub order_id: Id<OrderId>,
    #[ts(optional)]
    pub limit_px: Option<Text<Px>>,
    #[ts(optional)]
    pub qty: Option<Text<NonZeroU32>>,
}

/// The body of `orders.cancel` and the request of `orders.trace`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct OrderRequest {
    pub order_id: Id<OrderId>,
}

/// The body of `orders.owner_resolution`, for an order of which the venue does not say what became
/// of it (08 §Order). Neither kind releases what the order holds.
#[derive(Debug, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OwnerResolution {
    AcknowledgeRisk(AcknowledgeRisk),
    OffPlatformResolved(OffPlatformResolved),
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct AcknowledgeRisk {
    pub order_id: Id<OrderId>,
    // Without it the command is refused with `REAUTH_REQUIRED`.
    pub reauth: Option<Reauth>,
    // It has to repeat the worst case that the page shows.
    #[ts(type = "string")]
    pub ack_text: OwnerText,
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct OffPlatformResolved {
    pub order_id: Id<OrderId>,
    pub reauth: Option<Reauth>,
    // As above: the risk stays until the watch for late fills has ended.
    #[ts(type = "string")]
    pub ack_text: OwnerText,
    // The number of the broker's ticket, chat or confirmation.
    #[ts(type = "string")]
    pub broker_reference: OwnerText,
    #[ts(type = "string")]
    pub note: OwnerText,
}

/// What the owner typed. It can hold the number of an account, so `Debug` does not show it (17 §5).
#[derive(Deserialize)]
#[serde(transparent)]
pub struct OwnerText(pub String);

impl fmt::Debug for OwnerText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "OwnerText({} bytes)", self.0.len())
    }
}

/// The snapshot of the topic `orders`: those that work and the recent ones.
#[derive(Debug, Serialize, TS)]
pub struct Orders {
    pub orders: Vec<Order>,
}

/// An order of a single-leg trade. Also each delta of the topic `orders`.
#[derive(Debug, Serialize, TS)]
pub struct Order {
    pub order_id: Id<OrderId>,
    pub trade_id: Id<TradeId>,
    pub contract: OptionContract,
    pub route: OrderRoute,
    // That of its trade: whether a working entry is automated, also before it holds anything.
    pub origin: Word<TradeOrigin>,
    #[serde(flatten)]
    pub purpose: OrderPurpose,
    pub side: Word<Side>,
    // The whole quantity, what has filled included.
    pub qty: Text<NonZeroU32>,
    pub filled_qty: Text<u32>,
    // `null` for a market order.
    pub limit_px: Option<Text<Px>>,
    // Of what has filled.
    pub avg_px: Option<Text<Px>>,
    pub created: String,
    pub state: OrderState,
    // The venue's own words for that state, shown like `reject.venue_text` (REQ-UI-048).
    #[ts(as = "Option<String>")]
    pub venue_status: Option<VenueText>,
    // What it can still cost at worst: as long as nobody knows what became of it, and then while the
    // watch for its late fills lasts. The owner repeats it in `ack_text`. Otherwise `null`.
    pub worst_case: Option<Amount>,
    // Why the engine did not send it. `null` in every state but `NOT_SENT`.
    pub not_sent: Option<ShownReason>,
    pub reject: Option<Reject>,
    pub quote: ContractQuote,
    // The average price at which the trade was opened, and how far the limit is above it.
    pub entry_px: Option<Text<Px>>,
    pub over_entry_pct: Option<Text<Pct>>,
}

/// Why an order exists. One of a target or an exit has its reason of 13 §2. `UNKNOWN`: Intellect found
/// an order of its own at the broker that it had no record of, and a page never shows it as an entry
/// or an exit.
#[derive(Debug, Serialize, TS)]
#[serde(tag = "role", content = "reason", rename_all = "UPPERCASE")]
pub enum OrderPurpose {
    Entry,
    Protect(Word<OrderMark>),
    Exit(Word<OrderMark>),
    Unknown,
}

impl From<trading_types::OrderPurpose> for OrderPurpose {
    fn from(purpose: trading_types::OrderPurpose) -> Self {
        use trading_types::OrderPurpose as Core;
        match purpose {
            Core::Entry => Self::Entry,
            Core::Protect(mark) => Self::Protect(Word(mark)),
            Core::Exit(mark) => Self::Exit(Word(mark)),
            Core::Unknown => Self::Unknown,
        }
    }
}

/// An option with the parts of its id, because no page reads them out of the id (05 §1).
#[derive(Debug, Serialize, TS)]
pub struct OptionContract {
    contract_id: Text<ContractId>,
    instrument: Text<UnderlyingId>,
    expiry: Text<ExpiryDate>,
    strike: Text<Px>,
    side: OptionSide,
}

impl From<ContractId> for OptionContract {
    fn from(contract: ContractId) -> Self {
        Self {
            instrument: Text(contract.underlying()),
            expiry: Text(contract.expiry()),
            strike: Text(contract.strike()),
            side: contract.right().into(),
            contract_id: Text(contract),
        }
    }
}

/// The answer to `orders.trace`: an order from the quote that the owner saw to what the page shows
/// now (17b L-26).
#[derive(Debug, Serialize, TS)]
pub struct OrderTrace {
    pub order: Order,
    // On the page, and in the last check before the send. `null` when there was none: only an order
    // of a ticket was shown.
    pub shown: Option<ContractQuote>,
    pub checked: Option<ContractQuote>,
    // The contract as the venue names it.
    pub native_contract: String,
    // The limit reached the other side of the checked quote. It promises no fill.
    pub marketable: Option<bool>,
    // Every record of the order, the oldest first: each answer of the venue and each execution.
    pub events: Vec<JournalEvent>,
}

/// The answer to `positions.list`, whose request is `NoFields`, and the snapshot of the topic
/// `positions`.
#[derive(Debug, Serialize, TS)]
pub struct Positions {
    pub positions: Vec<Position>,
    pub totals: PerBook<PositionTotals>,
    pub unassigned: Vec<UnassignedSale>,
}

/// A delta of the topic `positions`. The totals and the sales that nobody can assign are always sent
/// whole: a sale that is no longer in the list has been assigned.
#[derive(Debug, Serialize, TS)]
pub struct PositionsChanged {
    // Those that are new or other than in the message before.
    pub upsert: Vec<Position>,
    // Those of trades that hold nothing any more.
    pub remove: Vec<Id<TradeId>>,
    pub totals: PerBook<PositionTotals>,
    pub unassigned: Vec<UnassignedSale>,
}

/// An option, or the words for what is held instead. Exactly one of the two is `null`, and both only
/// of a trade that has no order yet, which is the default.
#[derive(Debug, Default, Serialize, TS)]
pub struct HeldContract {
    contract: Option<OptionContract>,
    // Shares that were delivered, or the contract as the venue names it.
    other_contract: Option<String>,
}

impl HeldContract {
    pub fn option(contract: ContractId) -> Self {
        Self {
            contract: Some(contract.into()),
            other_contract: None,
        }
    }

    pub fn other(words: String) -> Self {
        Self {
            contract: None,
            other_contract: Some(words),
        }
    }
}

/// What one trade holds of a contract: its own share of what the account has (05 §1). A command
/// names it by its trade. What is not known is `null`.
#[derive(Debug, Serialize, TS)]
pub struct Position {
    pub trade_id: Id<TradeId>,
    #[serde(flatten)]
    pub held: HeldContract,
    pub side: PositionSide,
    pub route: OrderRoute,
    pub book: Word<Book>,
    pub origin: Word<TradeOrigin>,
    // `null` unless a strategy opened the trade.
    pub strategy: Option<EvaluatedDefinition>,
    pub opened: String,
    pub qty: Text<NonZeroU32>,
    pub avg_cost: Option<Text<Px>>,
    pub cost: Option<Amount>,
    pub quote: ContractQuote,
    // Both at the bid. `null` for a short, which nobody can close at the bid.
    pub value: Option<Amount>,
    pub pnl: Option<Amount>,
    pub pnl_pct: Option<Text<Pct>>,
    pub policy: Word<ManagementPolicy>,
    pub protection: Protection,
    // A hard stop still protects it.
    pub hard_stop_armed: bool,
    // `null` when the policy has none.
    pub shield: Option<PositionShield>,
    pub target: Option<PositionTarget>,
    // `null` when no exit was decided.
    pub exit: Option<RunningExit>,
    // What would follow at once if the owner gave it back to the engine now: the page says it before
    // that is confirmed (13 §5c). `null` while the engine manages it. With the `policy`
    // `USER_MANAGED` or `UNRESOLVED` it means that nobody can rule out a sale, never that nothing
    // would be sold.
    pub hand_back: Option<HandBack>,
    // An entry order of the trade can still fill.
    pub entry_working: bool,
    pub reconciling: bool,
}

#[derive(Debug, Serialize, TS)]
pub struct HandBack {
    // The rule that would sell it, by its mark in 13 §2. `null`: none.
    pub due: Option<Word<OrderMark>>,
}

/// The sums over the positions of one book.
#[derive(Debug, Serialize, TS)]
pub struct PositionTotals {
    pub positions: u32,
    pub working_orders: u32,
    pub contracts: u32,
    // Those of them for which a working sell stands.
    pub covered: u32,
    pub cost: Option<Amount>,
    pub value: Option<Amount>,
    pub net_pnl: Option<Amount>,
    pub if_targets_fill: Option<Amount>,
    // `null` when it is unknown, or when it has no bound because one of the positions is a short. The
    // `side` of the positions tells which.
    pub max_loss: Option<Amount>,
    // The gain if the targets fill for each dollar that can be lost.
    pub reward_to_risk: Option<Text<Reading>>,
}

/// An execution at the broker that no trade owns. A sale that more than one trade could own stands
/// here until `positions.assign_execution` answers it (13 §1).
#[derive(Debug, Serialize, TS)]
pub struct UnassignedSale {
    // Whole, because the answer has to send it back.
    pub exec_key: Id<ExecKey>,
    pub account: Masked<AccountRef>,
    #[serde(flatten)]
    pub held: HeldContract,
    // A purchase belongs to no trade that is there, so nobody can assign it.
    pub side: Word<Side>,
    pub at: String,
    // What no trade owns yet.
    pub qty: Text<NonZeroU32>,
    // `null` when the broker has not said it, as at an end at expiry.
    pub px: Option<Text<Px>>,
    // Those that hold the contract. Empty for a purchase.
    pub trades: Vec<Id<TradeId>>,
}

/// The snapshot of the topic `protection`.
#[derive(Debug, Serialize, TS)]
pub struct Protections {
    pub protections: Vec<HeldProtection>,
}

/// The protection of what one trade holds in an account. Also each delta of the topic `protection`.
#[derive(Debug, Serialize, TS)]
pub struct HeldProtection {
    pub exposure: Masked<ExposureKey>,
    pub trade_id: Id<TradeId>,
    #[serde(flatten)]
    pub protection: Protection,
}

/// How much has to be covered, how much a working sell covers, and the state of 08 §Protection.
#[derive(Debug, Serialize, TS)]
pub struct Protection {
    pub required: Text<u32>,
    pub working: Text<u32>,
    #[serde(flatten)]
    pub state: ProtectionState,
}

#[derive(Debug, Serialize, TS)]
#[serde(tag = "state", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProtectionState {
    None,
    Obligated(ProtectionWait),
    Placing,
    Covered,
    Gap(ProtectionWait),
    Replacing,
    OverlapDetected,
    SlowRetry(SlowRetry),
    CannotPlace(FailedSell),
    ExitMode,
}

#[derive(Debug, Serialize, TS)]
pub struct ProtectionWait {
    // `null` when nothing stands in the way, so the sell goes out now.
    pub waits_for: Option<ShownReason>,
}

/// The protective sell that the venue did not take.
#[derive(Debug, Serialize, TS)]
pub struct FailedSell {
    pub reject: Reject,
    pub class: Word<RejectClass>,
}

#[derive(Debug, Serialize, TS)]
pub struct SlowRetry {
    #[serde(flatten)]
    pub failed: FailedSell,
    // Both are `null` while nothing has set a time for it.
    #[ts(as = "Option<i64>")]
    pub next_try_ts_ns: Option<TsNs>,
    pub next_try: Option<String>,
}

/// Where the shield of a position stands (13 §4).
#[derive(Debug, Serialize, TS)]
pub struct PositionShield {
    pub shield: Word<Shield>,
    pub state: Word<ShieldState>,
    pub hard_stop_px: Option<Text<Px>>,
    // `null` when no rule is left, while an exit runs, and when nobody knows how long the session
    // was open since the entry: none or not known, so a page shows "—".
    pub next: Option<NextRule>,
}

/// The rule of a shield that comes next, by its mark in 13 §2.
#[derive(Debug, Serialize, TS)]
pub struct NextRule {
    pub rule: Word<OrderMark>,
    // `null` for a rule that waits for a price.
    pub due_in_s: Option<u64>,
}

#[derive(Debug, Serialize, TS)]
pub struct PositionTarget {
    pub px: Text<Px>,
    pub if_fills: Amount,
    // From the bid to the target, and the share of the way from the cost that is done.
    pub to_go: Option<Text<Px>>,
    pub progress: Option<Text<Pct>>,
}

/// An exit that was decided and has not closed the position (19 §4).
#[derive(Debug, Serialize, TS)]
pub struct RunningExit {
    pub step: ExitStep,
    pub reason: Word<OrderMark>,
    // Counts from 1.
    pub round: NonZeroU32,
    pub waits_for: Option<ExitWait>,
    // Both are `null` unless a next round is due.
    #[ts(as = "Option<i64>")]
    pub next_try_ts_ns: Option<TsNs>,
    pub next_try: Option<String>,
    // The owner's own order rests over a stop exit that stood before it (13 §5c).
    pub stop_stands: bool,
}

/// The state of a stop ladder by its name in 08.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ExitStep {
    Clearing,
    Rung0,
    Rung1,
    Rung2,
    Rung3,
    Mkt,
    RoundPause,
    Held,
    OwnerOrder,
    Ended,
}

impl ExitStep {
    /// `None` for a ladder that is done: its exit has closed the position.
    pub fn of(ladder: &LadderState) -> Option<Self> {
        Some(match ladder {
            LadderState::Clearing { .. } => Self::Clearing,
            LadderState::At(LadderStep::Rung0) => Self::Rung0,
            LadderState::At(LadderStep::Rung1) => Self::Rung1,
            LadderState::At(LadderStep::Rung2) => Self::Rung2,
            LadderState::At(LadderStep::Rung3) => Self::Rung3,
            LadderState::At(LadderStep::Market) => Self::Mkt,
            LadderState::At(LadderStep::RoundPause) => Self::RoundPause,
            LadderState::At(LadderStep::OwnerOrder) => Self::OwnerOrder,
            LadderState::Held { .. } => Self::Held,
            LadderState::Ended => Self::Ended,
            LadderState::Done => return None,
        })
    }
}

/// What an exit waits for: a cause of 13 §5 and the order that it names.
#[derive(Debug, Serialize, TS)]
pub struct ExitWait {
    #[serde(flatten)]
    pub reason: ShownReason,
    pub order_id: Option<Id<OrderId>>,
    // Nobody but the owner can end that order, at the broker.
    pub only_owner_can_end: bool,
    // The broker has not named the position since a start or a reconnect. A flatten then says so
    // too (13 §5c).
    pub position_unconfirmed: bool,
}

/// The body of `positions.limit_exit`. The order is for the whole open quantity.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct LimitExit {
    pub trade_id: Id<TradeId>,
    pub price: ExitPrice,
}

/// Exactly one of the two.
#[derive(Debug, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ExitPrice {
    LimitPx(Text<Px>),
    // So far above the average cost; the engine works the price out. 0.25 is 25 %.
    OverCostPct(Text<Pct>),
}

/// The body of `positions.flatten`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct Flatten {
    pub trade_id: Id<TradeId>,
    // The owner has confirmed that it goes before the broker has said what is held (13 §5c).
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub position_unconfirmed: bool,
}

/// The body of `positions.flatten_all`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct FlattenAll {
    // The same, for the trades that the confirmation named and for no other.
    #[serde(default)]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub position_unconfirmed: Vec<Id<TradeId>>,
}

/// The answer to `positions.flatten_all`.
#[derive(Debug, Serialize, TS)]
pub struct AllFlattened {
    #[serde(flatten)]
    pub accepted: Accepted,
    // The positions that the engine does not sell, such as a short (13 §5c). The others are sold, or
    // wait for a cause that `exit` names.
    pub left_out: Vec<LeftOut>,
}

/// A position with the refusal that `positions.flatten` would give for it.
#[derive(Debug, Serialize, TS)]
pub struct LeftOut {
    pub trade_id: Id<TradeId>,
    #[serde(flatten)]
    pub reason: ShownReason,
}

/// The body of `positions.set_policy`. The engine alone sets UNRESOLVED (13 §6).
#[derive(Debug, Deserialize, TS)]
#[serde(tag = "policy", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SetPolicy {
    SystemManaged(TradeRequest),
    ProtectionOnly(TradeRequest),
    UserManaged(UserManaged),
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct UserManaged {
    pub trade_id: Id<TradeId>,
    // The engine keeps a target sell for the owner (TRG).
    pub target_on: bool,
}

/// The body of `positions.assign_execution`: the trade to which a sale at the broker belongs.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct AssignExecution {
    pub exec_key: Id<ExecKey>,
    pub trade_id: Id<TradeId>,
}

/// The request of `trades.list`. `null` asks for all.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct TradesRequest {
    // The session on which the trade was opened.
    pub day: Option<Text<SessionDate>>,
    pub book: Option<Word<Book>>,
    pub side: Option<OptionSide>,
    // By their ids.
    pub strategy: Option<String>,
    pub scanner: Option<String>,
    pub result: Option<TradeResult>,
    // The last trade that the page holds. `null` asks for the first page.
    pub before: Option<Id<TradeId>>,
}

/// A win has a net result above zero, a loss one below it (28 §5), and a flat trade one of zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum TradeResult {
    Win,
    Loss,
    Flat,
}

/// The answer to `trades.list`, the newest first, whose last page is empty; and the snapshot of the
/// topic `trades`: those that are open and those of today.
#[derive(Debug, Serialize, TS)]
pub struct Trades {
    pub trades: Vec<Trade>,
    // Older ones follow, which the list asks for with `before`. The topic leaves none of its own out.
    pub more: bool,
}

/// A single-leg trade. Also the answer to `trades.get` and each delta of the topic `trades`. What is
/// not known, or not yet, is `null`.
#[derive(Debug, Serialize, TS)]
pub struct Trade {
    pub trade_id: Id<TradeId>,
    #[serde(flatten)]
    pub held: HeldContract,
    pub route: OrderRoute,
    pub book: Word<Book>,
    pub origin: Word<TradeOrigin>,
    // Both are `null` unless a strategy opened the trade.
    pub strategy: Option<EvaluatedDefinition>,
    pub scanner: Option<EvaluatedDefinition>,
    // `null` for a trade that came from outside.
    pub decision_id: Option<Id<DecisionId>>,
    // The finished trade whose late execution opened this one.
    pub continues: Option<Id<TradeId>>,
    pub config_version: u64,
    pub vix_at_entry: Option<Text<Px>>,
    #[serde(flatten)]
    pub state: TradeState,
    pub reconciling: bool,
    pub opened: Option<String>,
    pub closed: Option<String>,
    // What was bought in all.
    pub qty: Text<u32>,
    pub entry_px: Option<Text<Px>>,
    pub exit_px: Option<Text<Px>>,
    // Why it was exited, by the mark of the order that did it (13 §2).
    pub exit_reason: Option<Word<OrderMark>>,
    pub hold_s: Option<u64>,
    pub signal_to_fill_ms: Option<u64>,
    pub net: Option<Amount>,
    pub return_on_premium_pct: Option<Text<Pct>>,
    pub receipt: Option<TradeReceipt>,
}

/// The state of a trade by its name in 08.
#[derive(Debug, Serialize, TS)]
#[serde(tag = "state", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TradeState {
    Planned,
    EntryWorking,
    Open,
    Exiting,
    FlatEntryWorking,
    FlatPendingFinal,
    ExpiryPendingSettlement,
    ClosedFinal,
    Abandoned(Abandoned),
}

#[derive(Debug, Serialize, TS)]
pub struct Abandoned {
    // `null` when the entry was sent and ended without a fill: its order says how.
    pub not_sent: Option<ShownReason>,
}

/// The current receipt of a trade.
#[derive(Debug, Serialize, TS)]
pub struct TradeReceipt {
    pub receipt_id: Id<ReceiptId>,
    pub status: ReceiptName,
}

/// The status of a receipt by its name in 09 §4, without what `core` keeps with it.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum ReceiptName {
    Provisional,
    Final,
    Revised,
    Void,
}

impl From<&trading_types::ReceiptStatus> for ReceiptName {
    fn from(status: &trading_types::ReceiptStatus) -> Self {
        use trading_types::ReceiptStatus as Core;
        match status {
            Core::Provisional => Self::Provisional,
            Core::Final => Self::Final,
            Core::Void => Self::Void,
            Core::Revised { .. } => Self::Revised,
        }
    }
}

/// The request of `receipts.get`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ReceiptRequest {
    pub receipt_id: Id<ReceiptId>,
}

/// The answer to `receipts.get`: every revision of one receipt, the oldest first.
#[derive(Debug, Serialize, TS)]
pub struct ReceiptHistory {
    pub revisions: Vec<Receipt>,
}

/// The snapshot of the topic `receipts`: the current revision of each receipt of today.
#[derive(Debug, Serialize, TS)]
pub struct Receipts {
    pub receipts: Vec<Receipt>,
}

/// One revision of the receipt of a single-leg trade (09 §4). Also each delta of the topic
/// `receipts`.
#[derive(Debug, Serialize, TS)]
pub struct Receipt {
    pub receipt_id: Id<ReceiptId>,
    pub trade_id: Id<TradeId>,
    // Counts from 0.
    pub revision: u32,
    #[serde(flatten)]
    pub status: ReceiptStatus,
    pub figures: ReceiptFigures,
    pub account: Masked<AccountRef>,
    pub book: Word<Book>,
    // `null` for a trade that no strategy opened.
    pub strategy: Option<EvaluatedDefinition>,
    pub config_version: u64,
}

/// Only a revised one has the figures of the revision before it.
#[derive(Debug, Serialize, TS)]
#[serde(tag = "status", content = "before", rename_all = "UPPERCASE")]
pub enum ReceiptStatus {
    Provisional,
    Final,
    Void,
    Revised(Box<ReceiptFigures>),
}

#[derive(Debug, Serialize, TS)]
pub struct ReceiptFigures {
    pub lots: Vec<ReceiptLot>,
    // Both weighted by the quantity. `None` when the venue took back every execution of the trade.
    pub entry_vwap: Option<Text<Px>>,
    pub exit_vwap: Option<Text<Px>>,
    pub gross: Amount,
    pub fees: Amount,
    // The part of `fees` that the broker has not reported yet.
    pub fees_estimated: Amount,
    pub net: Amount,
    // What was paid for the option: both returns are shares of it (09 §3).
    pub premium: Amount,
    pub return_on_premium_pct: Option<Text<Pct>>,
    pub gross_return_on_premium_pct: Option<Text<Pct>>,
    pub first_entry: String,
    pub last_exit: String,
    // In market time (REQ-ACC-009).
    pub hold_s: u64,
}

#[derive(Debug, Serialize, TS)]
pub struct ReceiptLot {
    // The broker's own ids of the executions.
    pub opened_by: String,
    pub closed_by: Vec<String>,
    pub qty: Text<Qty>,
    pub cost: Text<Px>,
    pub exit_vwap: Text<Px>,
    pub realized: Amount,
    pub hold_s: u64,
}

/// The answer to `portfolio.summary`, whose request is `NoFields`: a card for each account in the
/// environment in force, and one for each broker that has none linked.
#[derive(Debug, Serialize, TS)]
pub struct Portfolio {
    pub cards: Vec<BrokerCard>,
}

#[derive(Debug, Serialize, TS)]
pub struct BrokerCard {
    pub venue: Word<VenueId>,
    // `null` for a broker that is not linked (REQ-UI-032).
    pub account: Option<AccountCard>,
}

#[derive(Debug, Serialize, TS)]
pub struct AccountCard {
    pub account: Masked<AccountRef>,
    // `null` until the broker has reported it.
    pub balance: Option<Balance>,
    pub positions: u32,
    // Realized and open. `null` while a position has no price.
    pub today_pnl: Option<Amount>,
}

/// The broker's own figures, from its latest summary.
#[derive(Debug, Serialize, TS)]
pub struct Balance {
    pub net_liquidation: Amount,
    pub buying_power: Amount,
    pub cash: Option<Amount>,
    pub day_trades_left: Option<u32>,
    // The time that the summary itself names.
    pub at: Option<String>,
}

/// The answer to `portfolio.growth`, whose request is `NoFields`: what the closed trades of each
/// account came to. It is not the value of an account (19 §4).
#[derive(Debug, Serialize, TS)]
pub struct Growth {
    pub curves: Vec<GrowthCurve>,
}

#[derive(Debug, Serialize, TS)]
pub struct GrowthCurve {
    pub account: Masked<AccountRef>,
    pub currency: Text<CurrencyCode>,
    // In the order in which the trades closed.
    pub points: Vec<GrowthPoint>,
}

#[derive(Debug, Serialize, TS)]
pub struct GrowthPoint {
    pub trade_id: Id<TradeId>,
    #[serde(with = "ts_ns_integer")]
    #[ts(as = "i64")]
    pub closed_ts_ns: TsNs,
    pub closed: String,
    // The net results up to this trade, in the currency of the curve.
    pub total: String,
}

/// The request of `stats.single`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct StatsRequest {
    pub book: Word<Book>,
    // The trades that closed in so many days up to today: 1 is today. `null` asks for all.
    pub days: Option<NonZeroU32>,
}

/// The answer to `stats.single`: the statistics of 28 §5 over the single-leg trades of one book that
/// closed in the days asked for, each at its current receipt. A list has no row without a trade.
#[derive(Debug, Serialize, TS)]
pub struct Statistics {
    // Two kinds of closed trades that are not counted: those with a provisional receipt, and those
    // in another currency than the rest.
    pub provisional: u32,
    pub other_currency: u32,
    // `null` when no trade is counted.
    pub summary: Option<StatsSummary>,
    // In the currency of the summary.
    pub curve: Vec<GrowthPoint>,
    pub strategies: Vec<DefinitionStats>,
    pub scanners: Vec<DefinitionStats>,
    pub results: Vec<TradeShare<TradeResult>>,
    // `null` for the trades that no order of Intellect closed.
    pub exits: Vec<TradeShare<Option<Word<OrderMark>>>>,
    pub sides: Vec<TradeShare<OptionSide>>,
    pub entry_times: Vec<EntryTimes>,
    pub vix: VixStats,
    pub blocked: BlockedSignals,
    pub execution: ExecutionQuality,
}

/// What a group of trades came to, of which there is at least one.
#[derive(Debug, Serialize, TS)]
pub struct GroupFigures {
    pub trades: u32,
    pub win_pct: Text<Pct>,
    // The average net result.
    pub expectancy: Amount,
}

#[derive(Debug, Serialize, TS)]
pub struct StatsSummary {
    #[serde(flatten)]
    pub figures: GroupFigures,
    pub wins: u32,
    pub losses: u32,
    pub flat: u32,
    pub net: Amount,
    #[serde(flatten)]
    pub averages: WinsAndLosses,
    pub best: Amount,
    pub worst: Amount,
    pub avg_hold_s: u64,
    // The most wins, and the most losses, one after the other. A trade with a result of 0 ends
    // either.
    pub win_streak: u32,
    pub loss_streak: u32,
    // How deep the curve fell from a peak, and how far it is below its peak now.
    pub max_drawdown: Amount,
    pub from_peak: Amount,
}

/// `null` is what needs a win or a loss that there was not.
#[derive(Debug, Serialize, TS)]
pub struct WinsAndLosses {
    pub avg_win: Option<Amount>,
    pub avg_loss: Option<Amount>,
    // All that was won, for each unit that was lost.
    pub profit_factor: Option<Text<Reading>>,
    // The average win for each unit of the average loss.
    pub risk_reward: Option<Text<Reading>>,
}

/// The trades of one strategy or of one scanner over all its versions.
#[derive(Debug, Serialize, TS)]
pub struct DefinitionStats {
    // The newest version that traded. `null` for the trades that no strategy opened.
    pub definition: Option<EvaluatedDefinition>,
    #[serde(flatten)]
    pub figures: GroupFigures,
    #[serde(flatten)]
    pub averages: WinsAndLosses,
    pub net: Amount,
    pub last_20_expectancy: Amount,
}

/// The trades that have one thing in common, such as why they were exited.
#[derive(Debug, Serialize, TS)]
pub struct TradeShare<T> {
    pub of: T,
    pub trades: u32,
    pub share_pct: Text<Pct>,
    pub avg_net: Amount,
}

/// The trades by the time of their entry, in the zone of the strategy's `time_zone`.
#[derive(Debug, Serialize, TS)]
pub struct EntryTimes {
    pub time_zone: String,
    pub half_hours: Vec<HalfHour>,
}

#[derive(Debug, Serialize, TS)]
pub struct HalfHour {
    // Its first minute, such as `09:30`.
    pub from: String,
    #[serde(flatten)]
    pub figures: GroupFigures,
}

#[derive(Debug, Serialize, TS)]
pub struct VixStats {
    // All of them, the lowest first.
    pub buckets: Vec<VixBucketStats>,
    pub without_reading: u32,
}

#[derive(Debug, Serialize, TS)]
pub struct VixBucketStats {
    pub bucket: Word<VixBucket>,
    // `null` when no trade was entered at such a VIX.
    pub figures: Option<GroupFigures>,
}

/// The signals that became no trade, by the reason.
#[derive(Debug, Serialize, TS)]
pub struct BlockedSignals {
    pub total: u32,
    pub reasons: Vec<BlockedReason>,
}

#[derive(Debug, Serialize, TS)]
pub struct BlockedReason {
    // As the newest of these signals has it.
    pub reason: ShownReason,
    pub signals: u32,
    pub share_pct: Text<Pct>,
}

#[derive(Debug, Serialize, TS)]
pub struct ExecutionQuality {
    pub brokers: Vec<BrokerExecution>,
    // From the first fill until the venue had taken the protective sell. `null` when no trade has
    // both.
    pub fill_to_protection: Option<FillToProtection>,
}

#[derive(Debug, Serialize, TS)]
pub struct BrokerExecution {
    pub venue: Word<VenueId>,
    pub trades: u32,
    // `null` when no entry had a limit.
    pub slippage: Option<Slippage>,
}

#[derive(Debug, Serialize, TS)]
pub struct Slippage {
    pub entries: u32,
    // The fill less the limit: below zero is a better price than the limit.
    pub avg_ticks: Text<Reading>,
}

#[derive(Debug, Serialize, TS)]
pub struct FillToProtection {
    pub trades: u32,
    pub p50_ms: u64,
    pub p99_ms: u64,
}

/// The state of an order by its name in 08, without the cause that `core` keeps with some.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OrderState {
    Created,
    NotSent,
    Submitting,
    Acked,
    Partial,
    Filled,
    Rejected,
    CancelPending,
    Cancelled,
    ReplacePending,
    Expired,
    Unknown,
    UnknownOwnerAcknowledged,
    OffPlatformResolved,
    NotAccepted,
}

impl From<trading_types::OrderState> for OrderState {
    fn from(state: trading_types::OrderState) -> Self {
        use trading_types::OrderState as Core;
        match state {
            Core::Created => Self::Created,
            Core::NotSent => Self::NotSent,
            Core::Submitting => Self::Submitting,
            Core::Acked => Self::Acked,
            Core::Partial => Self::Partial,
            Core::Filled => Self::Filled,
            Core::Rejected(_) => Self::Rejected,
            Core::CancelPending => Self::CancelPending,
            Core::Cancelled => Self::Cancelled,
            Core::ReplacePending => Self::ReplacePending,
            Core::Expired => Self::Expired,
            Core::Unknown(_) => Self::Unknown,
            Core::UnknownOwnerAcknowledged => Self::UnknownOwnerAcknowledged,
            Core::OffPlatformResolved => Self::OffPlatformResolved,
            Core::NotAccepted => Self::NotAccepted,
        }
    }
}

/// The sign of a position in words. Its quantity stands beside it without one.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum PositionSide {
    Long,
    Short,
}

/// An amount of money with its currency (05 §2).
#[derive(Debug, Serialize, TS)]
pub struct Amount {
    amount: String,
    currency: Text<CurrencyCode>,
}

impl From<Money> for Amount {
    fn from(money: Money) -> Self {
        Self {
            amount: money.amount_text(),
            currency: Text(money.currency()),
        }
    }
}

/// Why the venue rejected an order (ADR-0040).
#[derive(Debug, Serialize, TS)]
pub struct Reject {
    #[serde(flatten)]
    pub reason: ShownReason,
    // The broker's own words, unchanged: a page shows them as text, never as markup.
    #[ts(as = "Option<String>")]
    pub venue_text: Option<VenueText>,
}

/// The snapshot of the topic `events`: the last 150 records of the journal, the newest first.
#[derive(Debug, Serialize, TS)]
pub struct RecentEvents {
    pub events: Vec<JournalEvent>,
}

/// One record of the journal: a step of `trades.timeline`, and each delta of the topic `events`.
#[derive(Debug, Serialize, TS)]
pub struct JournalEvent {
    pub event_id: Id<EventId>,
    // With milliseconds.
    pub at: String,
    // The type of the record (10 §2), such as `OrderAcked`. Each milestone adds some, so a page
    // shows one that it has no words for under this name.
    pub event: String,
    pub trade_id: Option<Id<TradeId>>,
    pub order_id: Option<Id<OrderId>>,
    pub facts: Vec<Fact>,
    // `null` unless the venue rejected the order.
    pub reject: Option<Reject>,
}

/// A value of a record, under the name of its field there.
#[derive(Debug, Serialize, TS)]
pub struct Fact {
    pub name: String,
    pub value: FactValue,
}

/// The kind says how a page writes the value, also of a record that it does not know.
#[derive(Debug, Serialize, TS)]
#[serde(tag = "kind", content = "value", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FactValue {
    // An account in it is masked.
    Text(String),
    Count(u64),
    Qty(Text<Qty>),
    Price(Text<Px>),
    Percent(Text<Pct>),
    Money(Amount),
    Reason(ShownReason),
}

/// The request of every query about one trade, and the body of a command that needs no more, such as
/// `positions.flatten`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct TradeRequest {
    pub trade_id: Id<TradeId>,
}

/// The answer to `trades.timeline`: every record of the trade, the oldest first.
#[derive(Debug, Serialize, TS)]
pub struct TradeTimeline {
    pub events: Vec<JournalEvent>,
    // `null` for a trade that nobody decided: it came from outside. What the engine adjusts of it
    // later stands in `events`.
    pub config_receipt: Option<ConfigReceipt>,
}

/// What the configuration said when the entry was decided, and what the engine changed of it, then
/// and later (REQ-CFG-009, REQ-CFG-010, REQ-UI-052). What each gate compared with it stands in the
/// Decision, and what was executed in the trade. An amount is in USD, like every setting.
#[derive(Debug, Serialize, TS)]
pub struct ConfigReceipt {
    pub config_version: u64,
    pub config_hash: String,
    // Every value that mattered, as it was in force. The name is the id of a setting, or a word such
    // as `risk_capital` for what was worked out.
    pub resolved: BTreeMap<String, ResolvedSetting>,
    // The settings whose new value was not in force yet.
    pub waiting: Vec<String>,
    // The oldest first.
    pub adjustments: Vec<SettingAdjustment>,
}

#[derive(Debug, Serialize, TS)]
pub struct ResolvedSetting {
    #[ts(as = "SettingValue")]
    pub value: Value,
    // The id of a setting, or words such as `account equity`.
    pub source: String,
}

#[derive(Debug, Serialize, TS)]
pub struct SettingAdjustment {
    pub field: String,
    #[ts(as = "SettingValue")]
    pub configured: Value,
    #[ts(as = "SettingValue")]
    pub applied: Value,
    pub reason: ShownReason,
}

/// The answer to `trades.study`, whose request is `TradeRequest`: how one closed trade was taken
/// (REQ-UI-054). What started it and how it ended stands in the trade.
#[derive(Debug, Serialize, TS)]
pub struct TradeStudy {
    pub trade: Trade,
    // `null` when the engine did not decide the entry.
    pub vog: Option<Word<VogOutcome>>,
    // How it was protected, as fixed at the entry. `null` when it had none.
    pub shield: Option<Word<Shield>>,
    pub target_pct: Option<Text<Pct>>,
    // The oldest first.
    pub fills: Vec<StudyFill>,
    // Of every price here and of the money of the trade.
    pub currency: Text<CurrencyCode>,
    // Of the times of the trade and of its fills. A bar has the zone of its instrument in its own.
    pub time_zone: Text<ZoneName>,
    // What the scanner of the trade waited for in the version that it had then. `null` without one.
    pub trigger: Option<String>,
    // `null` when the bars are no longer kept (10 §3c).
    pub charts: Option<StudyCharts>,
}

/// An execution at its own time and price.
#[derive(Debug, Serialize, TS)]
pub struct StudyFill {
    // With milliseconds.
    pub at: String,
    pub side: Word<Side>,
    pub qty: Text<Qty>,
    pub px: Text<Px>,
    // The price of the instrument at that moment. `null` when it is not known.
    pub instrument_px: Option<Text<Px>>,
}

/// The bars around the trade with their lines.
#[derive(Debug, Serialize, TS)]
pub struct StudyCharts {
    // In 15 minutes.
    pub instrument: ChartBars,
    // In 2 minutes.
    pub option: ChartBars,
}

pub(crate) fn declarations(cfg: &Config) -> Vec<String> {
    vec![
        OrderTicket::decl(cfg),
        TicketTarget::decl(cfg),
        Preflight::decl(cfg),
        PreflightCheck::decl(cfg),
        CheckName::decl(cfg),
        CheckResult::decl(cfg),
        OrderRoute::decl(cfg),
        AccountRoute::decl(cfg),
        TicketSummary::decl(cfg),
        ContractQuote::decl(cfg),
        PlaceOrder::decl(cfg),
        OrderPlaced::decl(cfg),
        ModifyOrder::decl(cfg),
        OrderRequest::decl(cfg),
        OwnerResolution::decl(cfg),
        AcknowledgeRisk::decl(cfg),
        OffPlatformResolved::decl(cfg),
        Orders::decl(cfg),
        Order::decl(cfg),
        OrderPurpose::decl(cfg),
        OptionContract::decl(cfg),
        OrderTrace::decl(cfg),
        Positions::decl(cfg),
        PositionsChanged::decl(cfg),
        HeldContract::decl(cfg),
        Position::decl(cfg),
        HandBack::decl(cfg),
        PositionTotals::decl(cfg),
        UnassignedSale::decl(cfg),
        Protections::decl(cfg),
        HeldProtection::decl(cfg),
        Protection::decl(cfg),
        ProtectionState::decl(cfg),
        ProtectionWait::decl(cfg),
        FailedSell::decl(cfg),
        SlowRetry::decl(cfg),
        PositionShield::decl(cfg),
        NextRule::decl(cfg),
        PositionTarget::decl(cfg),
        RunningExit::decl(cfg),
        ExitStep::decl(cfg),
        ExitWait::decl(cfg),
        LimitExit::decl(cfg),
        ExitPrice::decl(cfg),
        Flatten::decl(cfg),
        FlattenAll::decl(cfg),
        AllFlattened::decl(cfg),
        LeftOut::decl(cfg),
        SetPolicy::decl(cfg),
        UserManaged::decl(cfg),
        AssignExecution::decl(cfg),
        TradesRequest::decl(cfg),
        TradeResult::decl(cfg),
        Trades::decl(cfg),
        Trade::decl(cfg),
        TradeState::decl(cfg),
        Abandoned::decl(cfg),
        TradeReceipt::decl(cfg),
        ReceiptName::decl(cfg),
        ReceiptRequest::decl(cfg),
        ReceiptHistory::decl(cfg),
        Receipts::decl(cfg),
        Receipt::decl(cfg),
        ReceiptStatus::decl(cfg),
        ReceiptFigures::decl(cfg),
        ReceiptLot::decl(cfg),
        Portfolio::decl(cfg),
        BrokerCard::decl(cfg),
        AccountCard::decl(cfg),
        Balance::decl(cfg),
        Growth::decl(cfg),
        GrowthCurve::decl(cfg),
        GrowthPoint::decl(cfg),
        StatsRequest::decl(cfg),
        Statistics::decl(cfg),
        GroupFigures::decl(cfg),
        StatsSummary::decl(cfg),
        WinsAndLosses::decl(cfg),
        DefinitionStats::decl(cfg),
        TradeShare::<()>::decl(cfg),
        EntryTimes::decl(cfg),
        HalfHour::decl(cfg),
        VixStats::decl(cfg),
        VixBucketStats::decl(cfg),
        BlockedSignals::decl(cfg),
        BlockedReason::decl(cfg),
        ExecutionQuality::decl(cfg),
        BrokerExecution::decl(cfg),
        Slippage::decl(cfg),
        FillToProtection::decl(cfg),
        OrderState::decl(cfg),
        PositionSide::decl(cfg),
        Amount::decl(cfg),
        Reject::decl(cfg),
        RecentEvents::decl(cfg),
        JournalEvent::decl(cfg),
        Fact::decl(cfg),
        FactValue::decl(cfg),
        TradeRequest::decl(cfg),
        TradeTimeline::decl(cfg),
        ConfigReceipt::decl(cfg),
        ResolvedSetting::decl(cfg),
        SettingAdjustment::decl(cfg),
        TradeStudy::decl(cfg),
        StudyFill::decl(cfg),
        StudyCharts::decl(cfg),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::typescript_config;
    use intellect_core::contract::Holding;
    use intellect_core::id::CommandId;
    use intellect_core::reason::{Reason, ReasonCode};
    use intellect_core::rule::TimeFrame;
    use serde::de::DeserializeOwned;
    use serde_json::{Value, from_value, json, to_value};

    const CONTRACT: &str = include_str!("../../../../docs/spec/interface/19-ui-contract.md");
    const ACCOUNT: &str = "ibkr:paper:DU1234567";
    const OPTION: &str = "SPXW:SPX:20261112:5900:C";
    const AT: &str = "2026-11-12T10:31:05.123-05:00";
    const EVENT: &str = "019b76da-a87b-7f5a-875c-a9ea93f1ed01";
    const TRADE: &str = "019b76da-a87b-7f5a-875c-a9ea93f1ed02";
    const ORDER: &str = "019b76da-a87b-7f5a-875c-a9ea93f1ed03";

    fn id<T>(text: &str) -> Id<T>
    where
        Id<T>: DeserializeOwned,
    {
        from_value(json!(text)).unwrap()
    }

    /// The first example of 19 after `start`.
    fn example(start: &str) -> Value {
        let (_, rest) = CONTRACT.split_once(start).unwrap();
        let (_, rest) = rest.split_once("```json\n").unwrap();
        serde_json::from_str(rest.split_once("```").unwrap().0).unwrap()
    }

    fn px(price: &str) -> Text<Px> {
        Text(price.parse().unwrap())
    }

    fn usd(amount: &str) -> Amount {
        Money::parse(amount, "USD").unwrap().into()
    }

    /// An amount as a page gets it.
    fn money(amount: &str) -> Value {
        json!({"amount": amount, "currency": "USD"})
    }

    fn quote(bid: &str, ask: &str) -> ContractQuote {
        ContractQuote {
            bid: Some(px(bid)),
            ask: Some(px(ask)),
            age_ms: Some(120),
        }
    }

    fn refused<T: DeserializeOwned + fmt::Debug>(body: &Value) -> String {
        from_value::<T>(body.clone()).unwrap_err().to_string()
    }

    /// The ticket of 19, and with `field` as `value`.
    fn ticket() -> Value {
        example("### Preflight and place order")
    }

    fn ticket_with(field: &str, value: Value) -> Value {
        let mut ticket = ticket();
        ticket[field] = value;
        ticket
    }

    fn without(mut body: Value, field: &str) -> Value {
        body.as_object_mut().unwrap().remove(field).unwrap();
        body
    }

    /// What both commands that take a ticket refuse in it.
    fn a_wrong_ticket_is_refused<T: DeserializeOwned + fmt::Debug>() {
        let wrong = [
            ("venue", json!("ibkr"), "unknown field `venue`"),
            ("account", json!("DU1234567"), "an account is "),
            ("contract", json!("SPX 5900 C"), "the contract is "),
            ("side", json!("HOLD"), "unknown variant `HOLD`"),
            ("qty", json!("0"), "number would be zero"),
            ("qty", json!(10), "invalid type: integer `10`"),
            ("type", json!("STP"), "unknown variant `STP`"),
            ("limit_px", json!(4.0), "invalid type: floating point"),
            ("target", json!({"pct": "0.25"}), "missing field `enabled`"),
            ("target", json!({"enabled": true}), "missing field `pct`"),
            (
                "target",
                json!({"enabled": true, "pct": "0.25", "gain": "100"}),
                "unknown field `gain`",
            ),
        ];
        for (field, value, start) in wrong {
            let message = refused::<T>(&ticket_with(field, value));
            assert!(message.starts_with(start), "{field}: {message}");
        }
        for field in ["account", "contract", "side", "qty", "type", "target"] {
            let message = refused::<T>(&without(ticket(), field));
            assert_eq!(message, format!("missing field `{field}`"));
        }
    }

    fn order() -> Order {
        let mark = trading_types::OrderPurpose::Protect(OrderMark::FillProtection);
        Order {
            order_id: id(ORDER),
            trade_id: id(TRADE),
            contract: OPTION.parse::<ContractId>().unwrap().into(),
            route: ACCOUNT.parse::<AccountRef>().unwrap().into(),
            origin: Word(TradeOrigin::Strategy),
            purpose: mark.into(),
            side: Word(Side::Sell),
            qty: Text("10".parse().unwrap()),
            filled_qty: Text(4),
            limit_px: Some(px("5")),
            avg_px: Some(px("5.05")),
            created: AT.to_owned(),
            state: OrderState::Partial,
            venue_status: Some(VenueText("PreSubmitted".to_owned())),
            worst_case: None,
            not_sent: None,
            reject: Some(rejected()),
            quote: quote("4.9", "5"),
            entry_px: Some(px("4")),
            over_entry_pct: Some(Text("0.25".parse().unwrap())),
        }
    }

    fn rejected() -> Reject {
        let evidence = json!({"venue": "ibkr", "venue_code": "201"});
        Reject {
            reason: ShownReason::new(ReasonCode::VenueRejected, evidence.as_object().unwrap()),
            venue_text: Some(VenueText("The broker's own words, unchanged".to_owned())),
        }
    }

    #[test]
    fn t_api_029_a_ticket_says_everything_that_is_checked() {
        let read = from_value::<OrderTicket>(ticket()).unwrap();
        assert_eq!(read.account.0.full_text(), ACCOUNT);
        assert_eq!(read.contract.0.to_string(), OPTION);
        assert_eq!(read.side, Word(Side::Buy));
        assert_eq!(read.qty.0.get(), 10);
        assert_eq!(read.order_type, Word(OrderType::Lmt));
        assert_eq!(read.limit_px, Some(px("4")));
        assert!(read.target.enabled);
        assert_eq!(read.target.pct, Text("0.25".parse().unwrap()));
        assert!(!format!("{read:?}").contains("1234567"), "{read:?}");

        let market = without(ticket_with("type", json!("MKT")), "limit_px");
        let read = from_value::<OrderTicket>(market).unwrap();
        assert_eq!(read.order_type, Word(OrderType::Mkt));
        assert_eq!(read.limit_px, None);

        a_wrong_ticket_is_refused::<OrderTicket>();
    }

    #[test]
    fn t_api_029_the_check_is_answered_as_in_19() {
        let passed = |name, figures: &[(&str, &str)]| PreflightCheck {
            name,
            result: CheckResult::Pass,
            values: figures
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
        };
        let answer = Preflight {
            token: "pf_01JD…".to_owned(),
            expires_ts_ns: TsNs(1_762_960_000_000_000_000),
            checks: vec![
                passed(CheckName::VenueReady, &[]),
                passed(CheckName::FatFinger, &[("limit", "4.00"), ("mid", "4.05")]),
                passed(CheckName::MaxQty, &[("qty", "10"), ("max", "50")]),
                passed(CheckName::TickGrid, &[("tick", "0.10")]),
            ],
            route: ACCOUNT.parse::<AccountRef>().unwrap().into(),
            warnings: Vec::new(),
            can_submit: true,
            summary: TicketSummary {
                cost: usd("4000"),
                one_contract: usd("400"),
                max_loss: usd("4006.5"),
                target_px: Some(px("5")),
                target_gain: Some(usd("1000")),
                risk_budget: None,
            },
            quote: quote("4", "4.1"),
            tick: px("0.1"),
        };
        let mut expected = example("Accepted answer:");
        // 19 writes the mask of an account in its own way.
        expected["route"]["destination"] = json!("ibkr:paper:••••4567");
        expected["summary"]["one_contract"] = json!({"amount": "400.00", "currency": "USD"});
        expected["summary"]["max_loss"] = json!({"amount": "4006.50", "currency": "USD"});
        expected["summary"]["target_gain"] = json!({"amount": "1000.00", "currency": "USD"});
        expected["summary"]["risk_budget"] = Value::Null;
        expected["quote"] = json!({"bid": "4.00", "ask": "4.10", "age_ms": 120});
        expected["tick"] = json!("0.10");
        assert_eq!(to_value(answer).unwrap(), expected);
    }

    #[test]
    fn t_api_029_a_check_that_fails_has_the_reason_of_the_refusal() {
        let evidence = json!({"venue": "ibkr", "state": "SYNCING"});
        let reason = ShownReason::new(ReasonCode::VenueNotReady, evidence.as_object().unwrap());
        let mut expected = to_value(&reason).unwrap();
        assert_eq!(expected["reason_code"], "VENUE_NOT_READY");
        expected["name"] = json!("venue_ready");
        expected["result"] = json!("FAIL");
        let check = PreflightCheck {
            name: CheckName::VenueReady,
            result: CheckResult::Fail(reason),
            values: BTreeMap::new(),
        };
        assert_eq!(to_value(check).unwrap(), expected);
    }

    #[test]
    fn t_api_029_only_a_live_account_is_real_money_and_no_number_is_shown_whole() {
        let accounts = [
            (ACCOUNT, "ibkr:paper:••••4567", false),
            ("ibkr:live:U7654321", "ibkr:live:••••4321", true),
            ("tastytrade:live:5WX01605", "tastytrade:live:••••1605", true),
        ];
        for (account, shown, real_money) in accounts {
            let route = OrderRoute::from(account.parse::<AccountRef>().unwrap());
            assert_eq!(
                to_value(route).unwrap(),
                json!({
                    "manual_route": "ACCOUNT", "destination": shown, "real_money": real_money,
                })
            );
        }
        let simulator = to_value(OrderRoute::Sim).unwrap();
        assert_eq!(simulator, json!({"manual_route": "SIM"}));
    }

    #[test]
    fn t_api_030_an_order_is_placed_as_it_was_checked_with_its_token_or_quick() {
        let checked = ticket_with("preflight_token", json!("pf_01JD…"));
        let read = from_value::<PlaceOrder>(checked).unwrap();
        assert_eq!(read.account.0.full_text(), ACCOUNT);
        assert_eq!(read.contract.0.to_string(), OPTION);
        assert_eq!(read.side, Word(Side::Buy));
        assert_eq!(read.qty.0.get(), 10);
        assert_eq!(read.order_type, Word(OrderType::Lmt));
        assert_eq!(read.limit_px, Some(px("4")));
        assert!(read.target.enabled);
        assert_eq!(read.preflight_token.as_deref(), Some("pf_01JD…"));
        assert!(!read.quick);

        let quick = from_value::<PlaceOrder>(ticket_with("quick", json!(true))).unwrap();
        assert!(quick.quick);
        assert_eq!(quick.preflight_token, None);
        a_wrong_ticket_is_refused::<PlaceOrder>();

        let command = 0x019b_76da_a87b_7f5a_875c_a9ea_93f1_ed04_u128;
        let placed = OrderPlaced {
            accepted: Accepted {
                command_id: CommandId::from_bytes(command.to_be_bytes()).unwrap(),
            },
            trade_id: id(TRADE),
            order_id: id(ORDER),
        };
        assert_eq!(
            to_value(placed).unwrap(),
            json!({
                "command_id": "019b76da-a87b-7f5a-875c-a9ea93f1ed04",
                "trade_id": TRADE, "order_id": ORDER,
            })
        );
    }

    #[test]
    fn t_api_031_a_change_names_the_order_and_only_what_changes() {
        let read = |body: Value| from_value::<ModifyOrder>(body).unwrap();
        let price = read(json!({"order_id": ORDER, "limit_px": "4.20"}));
        assert_eq!(price.order_id, id(ORDER));
        assert_eq!((price.limit_px, price.qty), (Some(px("4.2")), None));
        let size = read(json!({"order_id": ORDER, "qty": "3"}));
        assert_eq!(size.limit_px, None);
        assert_eq!(size.qty.unwrap().0.get(), 3);

        let none = refused::<ModifyOrder>(&json!({"order_id": ORDER, "qty": "0"}));
        assert!(none.starts_with("number would be zero"), "{none}");
        let more = refused::<ModifyOrder>(&json!({"order_id": ORDER, "side": "SELL"}));
        assert!(more.starts_with("unknown field `side`"), "{more}");
        let which = refused::<ModifyOrder>(&json!({"limit_px": "4.20"}));
        assert_eq!(which, "missing field `order_id`");
    }

    #[test]
    fn t_api_032_a_cancel_names_one_order_and_nothing_else() {
        let read = from_value::<OrderRequest>(json!({"order_id": ORDER})).unwrap();
        assert_eq!(read.order_id, id(ORDER));
        let more = refused::<OrderRequest>(&json!({"order_id": ORDER, "all": true}));
        assert!(more.starts_with("unknown field `all`"), "{more}");
        let none = refused::<OrderRequest>(&json!({}));
        assert_eq!(none, "missing field `order_id`");
    }

    #[test]
    fn t_api_094_each_kind_of_resolution_has_its_own_words_and_no_log_repeats_them() {
        let words = "4000.00 USD in DU1234567";
        let acknowledge = json!({
            "kind": "ACKNOWLEDGE_RISK", "order_id": ORDER,
            "reauth": {"password": "x"}, "ack_text": words,
        });
        let resolved = json!({
            "kind": "OFF_PLATFORM_RESOLVED", "order_id": ORDER,
            "reauth": {"password": "x"}, "ack_text": words, "broker_reference": words,
            "note": "no such order",
        });
        let read = |body: &Value| from_value::<OwnerResolution>(body.clone()).unwrap();
        for body in [&acknowledge, &resolved] {
            let shown = format!("{:?}", read(body));
            assert!(shown.contains("OwnerText(24 bytes)"), "{shown}");
            assert!(!shown.contains("1234567"), "{shown}");
        }
        let OwnerResolution::AcknowledgeRisk(risk) = read(&acknowledge) else {
            panic!("the wrong kind");
        };
        assert_eq!(risk.order_id, id(ORDER));
        assert!(risk.reauth.is_some());
        assert_eq!(risk.ack_text.0, words);
        let OwnerResolution::OffPlatformResolved(ended) = read(&resolved) else {
            panic!("the wrong kind");
        };
        assert_eq!(ended.order_id, id(ORDER));
        assert!(ended.reauth.is_some());
        assert_eq!(ended.ack_text.0, words);
        assert_eq!(ended.broker_reference.0, words);
        assert_eq!(ended.note.0, "no such order");

        // Without the password it is read, so that its refusal can ask for one.
        for body in [&acknowledge, &resolved] {
            read(&without(body.clone(), "reauth"));
        }

        for (body, field) in [
            (&acknowledge, "ack_text"),
            (&acknowledge, "order_id"),
            (&resolved, "ack_text"),
            (&resolved, "broker_reference"),
            (&resolved, "note"),
            (&resolved, "order_id"),
        ] {
            let message = refused::<OwnerResolution>(&without(body.clone(), field));
            assert_eq!(message, format!("missing field `{field}`"));
        }
        for (mut body, field) in [(acknowledge, "note"), (resolved, "qty")] {
            body[field] = json!("not of this kind");
            let message = refused::<OwnerResolution>(&body);
            let start = format!("unknown field `{field}`");
            assert!(message.starts_with(&start), "{message}");
        }
    }

    #[test]
    fn t_api_150_an_order_shows_where_it_goes_whose_it_is_why_it_exists_and_what_became_of_it() {
        let contract = json!({
            "contract_id": OPTION, "instrument": "SPX", "expiry": "20261112", "strike": "5900.00",
            "side": "CALL",
        });
        let orders = vec![order()];
        assert_eq!(
            to_value(Orders { orders }).unwrap(),
            json!({"orders": [{
                "order_id": ORDER, "trade_id": TRADE, "contract": contract,
                "route": {
                    "manual_route": "ACCOUNT", "destination": "ibkr:paper:••••4567",
                    "real_money": false,
                },
                "origin": "STRATEGY", "role": "PROTECT", "reason": "FILL_PROTECTION",
                "side": "SELL", "qty": "10", "filled_qty": "4",
                "limit_px": "5.00", "avg_px": "5.05", "created": AT,
                "state": "PARTIAL", "venue_status": "PreSubmitted",
                "worst_case": null, "not_sent": null,
                "reject": to_value(rejected()).unwrap(),
                "quote": {"bid": "4.90", "ask": "5.00", "age_ms": 120},
                "entry_px": "4.00", "over_entry_pct": "0.25",
            }]})
        );

        // An entry has no reason, and what nobody knows yet is null.
        let wait = json!({"seconds_left": 7});
        let wait = ShownReason::new(ReasonCode::SignInWait, wait.as_object().unwrap());
        let entry = Order {
            route: OrderRoute::Sim,
            origin: Word(TradeOrigin::Manual),
            purpose: trading_types::OrderPurpose::Entry.into(),
            side: Word(Side::Buy),
            filled_qty: Text(0),
            limit_px: None,
            avg_px: None,
            state: OrderState::NotSent,
            venue_status: None,
            not_sent: Some(wait),
            reject: None,
            quote: ContractQuote {
                bid: None,
                ask: None,
                age_ms: None,
            },
            entry_px: None,
            over_entry_pct: None,
            ..order()
        };
        assert_eq!(
            to_value(entry).unwrap(),
            json!({
                "order_id": ORDER, "trade_id": TRADE, "contract": contract,
                "route": {"manual_route": "SIM"}, "origin": "MANUAL", "role": "ENTRY",
                "side": "BUY", "qty": "10", "filled_qty": "0",
                "limit_px": null, "avg_px": null, "created": AT,
                "state": "NOT_SENT", "venue_status": null, "worst_case": null,
                "not_sent": {
                    "reason_code": "SIGN_IN_WAIT",
                    "message": "Too many wrong entries. Try again in 7 seconds",
                },
                "reject": null,
                "quote": {"bid": null, "ask": null, "age_ms": null},
                "entry_px": null, "over_entry_pct": null,
            })
        );

        // Of an order whose fate nobody knows, the page shows what the owner has to repeat.
        let unknown = Order {
            state: OrderState::Unknown,
            worst_case: Some(usd("4000")),
            ..order()
        };
        let unknown = to_value(unknown).unwrap();
        assert_eq!(unknown["worst_case"], money("4000.00"));
        assert_eq!(unknown["state"], "UNKNOWN");

        let exit = trading_types::OrderPurpose::Exit(OrderMark::OwnerFlatten);
        assert_eq!(
            to_value(OrderPurpose::from(exit)).unwrap(),
            json!({"role": "EXIT", "reason": "OWNER_FLATTEN"})
        );
        let put: ContractId = "SPY:SPY:20261112:590.5:P".parse().unwrap();
        assert_eq!(
            to_value(OptionContract::from(put)).unwrap(),
            json!({
                "contract_id": "SPY:SPY:20261112:590.5:P", "instrument": "SPY",
                "expiry": "20261112", "strike": "590.50", "side": "PUT",
            })
        );
    }

    #[test]
    fn t_api_095_a_trace_goes_from_the_quote_on_the_page_to_the_last_answer() {
        let trace = OrderTrace {
            order: order(),
            shown: Some(quote("4", "4.1")),
            checked: Some(quote("4.1", "4.2")),
            native_contract: "SPXW  261112C05900000".to_owned(),
            marketable: Some(true),
            events: Vec::new(),
        };
        let written = to_value(trace).unwrap();
        assert_eq!(
            written,
            json!({
                "order": to_value(order()).unwrap(),
                "shown": {"bid": "4.00", "ask": "4.10", "age_ms": 120},
                "checked": {"bid": "4.10", "ask": "4.20", "age_ms": 120},
                "native_contract": "SPXW  261112C05900000", "marketable": true, "events": [],
            })
        );
    }

    fn not_ready() -> ShownReason {
        let evidence = json!({"venue": "ibkr", "state": "SYNCING"});
        ShownReason::new(ReasonCode::VenueNotReady, evidence.as_object().unwrap())
    }

    fn failed() -> FailedSell {
        FailedSell {
            reject: rejected(),
            class: Word(RejectClass::Temporary),
        }
    }

    fn position() -> Position {
        Position {
            trade_id: id(TRADE),
            held: HeldContract::option(OPTION.parse().unwrap()),
            side: PositionSide::Long,
            route: ACCOUNT.parse::<AccountRef>().unwrap().into(),
            book: Word(Book::Paper),
            origin: Word(TradeOrigin::Strategy),
            strategy: Some(strategy()),
            opened: AT.to_owned(),
            qty: Text("10".parse().unwrap()),
            avg_cost: Some(px("4")),
            cost: Some(usd("4000")),
            quote: quote("4.9", "5"),
            value: Some(usd("4900")),
            pnl: Some(usd("900")),
            pnl_pct: Some(Text("0.225".parse().unwrap())),
            policy: Word(ManagementPolicy::SystemManaged),
            protection: Protection {
                required: Text(10),
                working: Text(4),
                state: ProtectionState::Gap(ProtectionWait {
                    waits_for: Some(not_ready()),
                }),
            },
            hard_stop_armed: true,
            shield: Some(PositionShield {
                shield: Word(Shield::Rapid),
                state: Word(ShieldState::Armed),
                hard_stop_px: Some(px("3")),
                next: Some(NextRule {
                    rule: Word(OrderMark::TimeStopProfitLock),
                    due_in_s: Some(90),
                }),
            }),
            target: Some(PositionTarget {
                px: px("5"),
                if_fills: usd("1000"),
                to_go: Some(px("0.1")),
                progress: Some(Text("0.9".parse().unwrap())),
            }),
            exit: Some(RunningExit {
                step: ExitStep::Held,
                reason: Word(OrderMark::HardStop),
                round: "2".parse().unwrap(),
                waits_for: Some(ExitWait {
                    reason: not_ready(),
                    order_id: Some(id(ORDER)),
                    only_owner_can_end: true,
                    position_unconfirmed: true,
                }),
                next_try_ts_ns: Some(TsNs(1_762_960_000_000_000_000)),
                next_try: Some(AT.to_owned()),
                stop_stands: false,
            }),
            hand_back: Some(HandBack {
                due: Some(Word(OrderMark::TimeStopProfitLock)),
            }),
            entry_working: false,
            reconciling: false,
        }
    }

    fn totals() -> PerBook<PositionTotals> {
        let nothing = || PositionTotals {
            positions: 0,
            working_orders: 0,
            contracts: 0,
            covered: 0,
            cost: None,
            value: None,
            net_pnl: None,
            if_targets_fill: None,
            max_loss: None,
            reward_to_risk: None,
        };
        PerBook {
            real: PositionTotals {
                positions: 1,
                working_orders: 2,
                contracts: 10,
                covered: 4,
                cost: Some(usd("4000")),
                value: Some(usd("4900")),
                net_pnl: Some(usd("900")),
                if_targets_fill: Some(usd("1000")),
                max_loss: Some(usd("4000")),
                reward_to_risk: Some(Text("0.25".parse().unwrap())),
            },
            dry_run: nothing(),
        }
    }

    fn written_totals() -> Value {
        json!({
            "real": {
                "positions": 1, "working_orders": 2, "contracts": 10, "covered": 4,
                "cost": money("4000.00"), "value": money("4900.00"), "net_pnl": money("900.00"),
                "if_targets_fill": money("1000.00"), "max_loss": money("4000.00"),
                "reward_to_risk": "0.25",
            },
            "dry_run": {
                "positions": 0, "working_orders": 0, "contracts": 0, "covered": 0,
                "cost": null, "value": null, "net_pnl": null, "if_targets_fill": null,
                "max_loss": null, "reward_to_risk": null,
            },
        })
    }

    #[test]
    fn t_api_037_a_position_shows_its_result_its_protection_and_its_exit() {
        let reason = to_value(not_ready()).unwrap();
        let (code, message) = (&reason["reason_code"], &reason["message"]);
        let sale = UnassignedSale {
            exec_key: id("ibkr:paper:DU1234567:0000e0d5.6730f1a2.01:1"),
            account: Masked(ACCOUNT.parse().unwrap()),
            held: HeldContract::option(OPTION.parse().unwrap()),
            side: Word(Side::Sell),
            at: AT.to_owned(),
            qty: Text("3".parse().unwrap()),
            px: Some(px("4.85")),
            trades: vec![id(TRADE)],
        };
        let contract = json!({
            "contract_id": OPTION, "instrument": "SPX", "expiry": "20261112", "strike": "5900.00",
            "side": "CALL",
        });
        let written = to_value(Positions {
            positions: vec![position()],
            totals: totals(),
            unassigned: vec![sale],
        });
        assert_eq!(
            written.unwrap(),
            json!({
                "positions": [{
                    "trade_id": TRADE, "contract": contract, "other_contract": null,
                    "side": "LONG",
                    "route": {
                        "manual_route": "ACCOUNT", "destination": "ibkr:paper:••••4567",
                        "real_money": false,
                    },
                    "book": "PAPER", "origin": "STRATEGY",
                    "strategy": {"id": "spx-trend", "version": 3, "name": "SPX trend"},
                    "opened": AT, "qty": "10", "avg_cost": "4.00",
                    "cost": {"amount": "4000.00", "currency": "USD"},
                    "quote": {"bid": "4.90", "ask": "5.00", "age_ms": 120},
                    "value": {"amount": "4900.00", "currency": "USD"},
                    "pnl": {"amount": "900.00", "currency": "USD"}, "pnl_pct": "0.225",
                    "policy": "SYSTEM_MANAGED",
                    "protection": {
                        "required": "10", "working": "4", "state": "GAP",
                        "waits_for": {"reason_code": code, "message": message},
                    },
                    "hard_stop_armed": true,
                    "shield": {
                        "shield": "RAPID", "state": "ARMED", "hard_stop_px": "3.00",
                        "next": {"rule": "TIME_STOP_PROFIT_LOCK", "due_in_s": 90},
                    },
                    "target": {
                        "px": "5.00", "if_fills": {"amount": "1000.00", "currency": "USD"},
                        "to_go": "0.10", "progress": "0.90",
                    },
                    "exit": {
                        "step": "HELD", "reason": "HARD_STOP", "round": 2,
                        "waits_for": {
                            "reason_code": code, "message": message, "order_id": ORDER,
                            "only_owner_can_end": true, "position_unconfirmed": true,
                        },
                        "next_try_ts_ns": 1_762_960_000_000_000_000_i64, "next_try": AT,
                        "stop_stands": false,
                    },
                    "hand_back": {"due": "TIME_STOP_PROFIT_LOCK"},
                    "entry_working": false, "reconciling": false,
                }],
                "totals": written_totals(),
                "unassigned": [{
                    "exec_key": "ibkr:paper:DU1234567:0000e0d5.6730f1a2.01:1",
                    "account": "ibkr:paper:••••4567", "contract": contract,
                    "other_contract": null, "side": "SELL", "at": AT, "qty": "3", "px": "4.85", "trades": [TRADE],
                }],
            })
        );
    }

    #[test]
    fn t_api_151_what_nobody_knows_of_a_position_is_null() {
        let bare = Position {
            origin: Word(TradeOrigin::External),
            strategy: None,
            avg_cost: None,
            cost: None,
            value: None,
            pnl: None,
            pnl_pct: None,
            shield: None,
            target: None,
            exit: None,
            ..position()
        };
        let mut expected = to_value(position()).unwrap();
        for field in [
            "strategy", "avg_cost", "cost", "value", "pnl", "pnl_pct", "shield", "target", "exit",
        ] {
            assert!(!expected[field].is_null(), "{field}");
            expected[field] = Value::Null;
        }
        expected["origin"] = json!("EXTERNAL");
        let change = PositionsChanged {
            upsert: vec![bare],
            remove: vec![id(TRADE)],
            totals: totals(),
            unassigned: Vec::new(),
        };
        assert_eq!(
            to_value(change).unwrap(),
            json!({
                "upsert": [expected], "remove": [TRADE], "totals": written_totals(),
                "unassigned": [],
            })
        );

        let short = Position {
            held: HeldContract::other("SPY shares that were delivered".to_owned()),
            side: PositionSide::Short,
            ..position()
        };
        let written = to_value(short).unwrap();
        assert_eq!(written["contract"], Value::Null);
        let other = &written["other_contract"];
        assert_eq!(other, "SPY shares that were delivered");
        assert_eq!(written["side"], "SHORT");

        let shield = PositionShield {
            shield: Word(Shield::Day),
            state: Word(ShieldState::Exiting),
            hard_stop_px: None,
            next: None,
        };
        assert_eq!(
            to_value(shield).unwrap(),
            json!({"shield": "DAY", "state": "EXITING", "hard_stop_px": null, "next": null})
        );
        let by_price = NextRule {
            rule: Word(OrderMark::SoftStop),
            due_in_s: None,
        };
        assert_eq!(
            to_value(by_price).unwrap(),
            json!({"rule": "SOFT_STOP", "due_in_s": null})
        );
        let without_bid = PositionTarget {
            px: px("5"),
            if_fills: usd("1000"),
            to_go: None,
            progress: None,
        };
        assert_eq!(
            to_value(without_bid).unwrap(),
            json!({
                "px": "5.00", "if_fills": {"amount": "1000.00", "currency": "USD"},
                "to_go": null, "progress": null,
            })
        );
    }

    #[test]
    fn t_api_153_protection_has_the_states_of_08_and_says_what_it_waits_for() {
        use super::ProtectionState as Wire;
        use trading_types::ProtectionState as Core;
        let after = id::<OrderId>(ORDER).0;
        let next_try = Some(TsNs(1_762_960_000_000_000_000));
        let wait = || ProtectionWait {
            waits_for: Some(not_ready()),
        };
        let retry = SlowRetry {
            failed: failed(),
            next_try_ts_ns: next_try,
            next_try: Some(AT.to_owned()),
        };
        let states = [
            (Core::None, Wire::None),
            (Core::Obligated { waits_for: None }, Wire::Obligated(wait())),
            (Core::Placing, Wire::Placing),
            (Core::Covered, Wire::Covered),
            (Core::Gap { waits_for: None }, Wire::Gap(wait())),
            (Core::Replacing, Wire::Replacing),
            (Core::OverlapDetected, Wire::OverlapDetected),
            (Core::SlowRetry { after, next_try }, Wire::SlowRetry(retry)),
            (Core::CannotPlace { after }, Wire::CannotPlace(failed())),
            (Core::ExitMode, Wire::ExitMode),
        ];
        let reject = to_value(rejected()).unwrap();
        for (core, state) in states {
            let name = core.to_string();
            let mut expected = json!({"state": name});
            match name.as_str() {
                "OBLIGATED" | "GAP" => expected["waits_for"] = to_value(not_ready()).unwrap(),
                "SLOW_RETRY" => {
                    expected["reject"] = reject.clone();
                    expected["class"] = json!("TEMPORARY");
                    expected["next_try_ts_ns"] = json!(1_762_960_000_000_000_000_i64);
                    expected["next_try"] = json!(AT);
                }
                "CANNOT_PLACE" => {
                    expected["reject"] = reject.clone();
                    expected["class"] = json!("TEMPORARY");
                }
                _ => {}
            }
            assert_eq!(to_value(state).unwrap(), expected);
        }
        let without_a_time = to_value(Wire::SlowRetry(SlowRetry {
            failed: failed(),
            next_try_ts_ns: None,
            next_try: None,
        }));
        let without_a_time = without_a_time.unwrap();
        assert_eq!(without_a_time["next_try_ts_ns"], json!(null));
        assert_eq!(without_a_time["next_try"], json!(null));

        let at_once = Wire::Obligated(ProtectionWait { waits_for: None });
        let row = HeldProtection {
            exposure: Masked(ExposureKey {
                account: ACCOUNT.parse().unwrap(),
                holding: Holding::Contract(OPTION.parse().unwrap()),
            }),
            trade_id: id(TRADE),
            protection: Protection {
                required: Text(10),
                working: Text(0),
                state: at_once,
            },
        };
        let protections = vec![row];
        assert_eq!(
            to_value(Protections { protections }).unwrap(),
            json!({"protections": [{
                "exposure": "ibkr:paper:••••4567:SPXW:SPX:20261112:5900:C", "trade_id": TRADE,
                "required": "10", "working": "0", "state": "OBLIGATED", "waits_for": null,
            }]})
        );
    }

    #[test]
    fn t_api_037_an_exit_has_the_fields_and_the_steps_of_19() {
        let (_, table) = CONTRACT.split_once("| `step` | ").unwrap();
        let (table, _) = table.split_once("\n\n").unwrap();
        let mut fields = vec!["step"];
        let rows = table.lines().skip(1);
        fields.extend(rows.map(|row| row.split('`').nth(1).unwrap()));
        // The time as a page shows it stands beside its number.
        fields.push("next_try");
        fields.sort_unstable();
        let exit = to_value(position().exit.unwrap()).unwrap();
        let written: Vec<_> = exit.as_object().unwrap().keys().collect();
        assert_eq!(written, fields);

        let next = LadderStep::Rung0;
        let cause = Reason::new(ReasonCode::VenueNotReady, []);
        let ladders = [
            LadderState::Clearing { next },
            LadderState::At(LadderStep::Rung0),
            LadderState::At(LadderStep::Rung1),
            LadderState::At(LadderStep::Rung2),
            LadderState::At(LadderStep::Rung3),
            LadderState::At(LadderStep::Market),
            LadderState::At(LadderStep::RoundPause),
            LadderState::At(LadderStep::OwnerOrder),
            LadderState::Held { next, cause },
            LadderState::Ended,
        ];
        for ladder in ladders {
            let name = ladder.to_string();
            let step = ExitStep::of(&ladder).unwrap();
            assert_eq!(to_value(step).unwrap(), json!(name));
        }
        assert!(ExitStep::of(&LadderState::Done).is_none());
    }

    #[test]
    fn t_api_038_a_limit_exit_has_a_price_or_a_share_over_the_cost() {
        let body = |price: Value| json!({"trade_id": TRADE, "price": price});
        let read = |price| from_value::<LimitExit>(body(price)).unwrap();
        let limit = read(json!({"limit_px": "4.20"}));
        assert_eq!(limit.trade_id, id(TRADE));
        assert_eq!(limit.price, ExitPrice::LimitPx(px("4.2")));
        let over_cost = ExitPrice::OverCostPct(Text("0.25".parse().unwrap()));
        assert_eq!(read(json!({"over_cost_pct": "0.25"})).price, over_cost);

        let both = body(json!({"limit_px": "4.20", "over_cost_pct": "0.25"}));
        let both = refused::<LimitExit>(&both);
        assert!(both.contains("map with a single key"), "{both}");
        let none = refused::<LimitExit>(&body(json!({})));
        assert!(none.contains("map with a single key"), "{none}");
        let mut less = body(json!({"limit_px": "4.20"}));
        less["qty"] = json!("3");
        let less = refused::<LimitExit>(&less);
        assert!(less.starts_with("unknown field `qty`"), "{less}");
    }

    /// ADR-0056: only the owner's confirmation lets one go before the broker has said what is held,
    /// so nothing that is left out or misspelt counts as one.
    #[test]
    fn t_api_039_a_flatten_is_confirmed_only_by_its_own_words() {
        let read = |body: Value| from_value::<Flatten>(body).unwrap();
        let plain = read(json!({"trade_id": TRADE}));
        assert_eq!(
            (plain.trade_id, plain.position_unconfirmed),
            (id(TRADE), false)
        );
        let confirmed = json!({"trade_id": TRADE, "position_unconfirmed": true});
        assert!(read(confirmed).position_unconfirmed);
        let more = refused::<Flatten>(&json!({"trade_id": TRADE, "confirmed": true}));
        assert!(more.starts_with("unknown field `confirmed`"), "{more}");
    }

    #[test]
    fn t_api_040_a_flatten_of_all_names_what_was_confirmed_and_what_it_left_out() {
        let read = |body: Value| from_value::<FlattenAll>(body).unwrap();
        assert_eq!(read(json!({})).position_unconfirmed, []);
        let named = read(json!({"position_unconfirmed": [TRADE]}));
        assert_eq!(named.position_unconfirmed, [id(TRADE)]);
        let more = refused::<FlattenAll>(&json!({"trade_id": TRADE}));
        assert!(more.starts_with("unknown field `trade_id`"), "{more}");

        let reason = to_value(not_ready()).unwrap();
        // The number of `TRADE`.
        let command = 0x019b_76da_a87b_7f5a_875c_a9ea_93f1_ed02_u128;
        let written = to_value(AllFlattened {
            accepted: Accepted {
                command_id: CommandId::from_bytes(command.to_be_bytes()).unwrap(),
            },
            left_out: vec![LeftOut {
                trade_id: id(TRADE),
                reason: not_ready(),
            }],
        });
        let expected = json!({
            "command_id": TRADE,
            "left_out": [{
                "trade_id": TRADE,
                "reason_code": reason["reason_code"], "message": reason["message"],
            }],
        });
        assert_eq!(written.unwrap(), expected);
    }

    #[test]
    fn t_api_041_the_owner_sets_a_policy_and_the_target_only_where_it_is_theirs() {
        let read = |body: Value| from_value::<SetPolicy>(body).unwrap();
        for policy in ["SYSTEM_MANAGED", "PROTECTION_ONLY"] {
            let body = json!({"policy": policy, "trade_id": TRADE});
            let trade = match read(body) {
                SetPolicy::SystemManaged(trade) if policy == "SYSTEM_MANAGED" => trade,
                SetPolicy::ProtectionOnly(trade) if policy == "PROTECTION_ONLY" => trade,
                other => panic!("{other:?}"),
            };
            assert_eq!(trade.trade_id, id(TRADE));
            let more = json!({"policy": policy, "trade_id": TRADE, "target_on": true});
            let more = refused::<SetPolicy>(&more);
            assert!(more.starts_with("unknown field `target_on`"), "{more}");
        }
        for target_on in [true, false] {
            let body = json!({"policy": "USER_MANAGED", "trade_id": TRADE, "target_on": target_on});
            let SetPolicy::UserManaged(user) = read(body) else {
                panic!("the wrong policy");
            };
            assert_eq!((user.trade_id, user.target_on), (id(TRADE), target_on));
        }
        let silent = json!({"policy": "USER_MANAGED", "trade_id": TRADE});
        assert_eq!(refused::<SetPolicy>(&silent), "missing field `target_on`");
        let more = json!({
            "policy": "USER_MANAGED", "trade_id": TRADE, "target_on": true, "qty": "3",
        });
        let more = refused::<SetPolicy>(&more);
        assert!(more.starts_with("unknown field `qty`"), "{more}");
        let other = refused::<SetPolicy>(&json!({"policy": "UNRESOLVED", "trade_id": TRADE}));
        assert!(other.starts_with("unknown variant `UNRESOLVED`"), "{other}");
    }

    #[test]
    fn t_api_168_a_sale_at_the_broker_is_given_to_one_trade() {
        let sale = "ibkr:paper:DU1234567:0000e0d5.6730f1a2.01:1";
        let body = json!({"exec_key": sale, "trade_id": TRADE});
        let read = from_value::<AssignExecution>(body.clone()).unwrap();
        assert_eq!(read.exec_key.0.full_text(), sale);
        assert_eq!(read.trade_id, id(TRADE));
        assert!(!format!("{read:?}").contains("1234567"), "{read:?}");
        for field in ["exec_key", "trade_id"] {
            let message = refused::<AssignExecution>(&without(body.clone(), field));
            assert_eq!(message, format!("missing field `{field}`"));
        }
        let mut more = body;
        more["qty"] = json!("3");
        let message = refused::<AssignExecution>(&more);
        assert!(message.starts_with("unknown field `qty`"), "{message}");
    }

    fn strategy() -> EvaluatedDefinition {
        EvaluatedDefinition {
            id: "spx-trend".to_owned(),
            version: 3,
            name: "SPX trend".to_owned(),
        }
    }

    fn trade() -> Trade {
        Trade {
            trade_id: id(TRADE),
            held: HeldContract::option(OPTION.parse().unwrap()),
            route: OrderRoute::Sim,
            book: Word(Book::Dry),
            origin: Word(TradeOrigin::Strategy),
            strategy: Some(strategy()),
            scanner: Some(EvaluatedDefinition {
                id: "ema-cross".to_owned(),
                version: 1,
                name: "EMA cross".to_owned(),
            }),
            decision_id: Some(id(EVENT)),
            continues: Some(id(ORDER)),
            config_version: 7,
            vix_at_entry: Some(px("16.2")),
            state: TradeState::ClosedFinal,
            reconciling: false,
            opened: Some(AT.to_owned()),
            closed: Some(AT.to_owned()),
            qty: Text(10),
            entry_px: Some(px("4")),
            exit_px: Some(px("5")),
            exit_reason: Some(Word(OrderMark::FillProtection)),
            hold_s: Some(600),
            signal_to_fill_ms: Some(180),
            net: Some(usd("993.5")),
            return_on_premium_pct: Some(Text("0.2484".parse().unwrap())),
            receipt: Some(TradeReceipt {
                receipt_id: id(EVENT),
                status: ReceiptName::Final,
            }),
        }
    }

    #[test]
    fn t_api_042_a_trade_shows_what_opened_it_and_how_it_ended() {
        let trades = vec![trade()];
        assert_eq!(
            to_value(Trades { trades, more: true }).unwrap(),
            json!({"more": true, "trades": [{
                "trade_id": TRADE,
                "contract": {
                    "contract_id": OPTION, "instrument": "SPX", "expiry": "20261112",
                    "strike": "5900.00", "side": "CALL",
                },
                "other_contract": null,
                "route": {"manual_route": "SIM"}, "book": "DRY", "origin": "STRATEGY",
                "strategy": {"id": "spx-trend", "version": 3, "name": "SPX trend"},
                "scanner": {"id": "ema-cross", "version": 1, "name": "EMA cross"},
                "decision_id": EVENT, "continues": ORDER, "config_version": 7,
                "vix_at_entry": "16.20", "state": "CLOSED_FINAL", "reconciling": false,
                "opened": AT, "closed": AT, "qty": "10", "entry_px": "4.00", "exit_px": "5.00",
                "exit_reason": "FILL_PROTECTION", "hold_s": 600, "signal_to_fill_ms": 180,
                "net": {"amount": "993.50", "currency": "USD"},
                "return_on_premium_pct": "0.2484",
                "receipt": {"receipt_id": EVENT, "status": "FINAL"},
            }]})
        );
    }

    #[test]
    fn t_api_154_what_a_trade_does_not_have_yet_is_null() {
        let planned = Trade {
            held: HeldContract::default(),
            origin: Word(TradeOrigin::External),
            strategy: None,
            scanner: None,
            decision_id: None,
            continues: None,
            vix_at_entry: None,
            state: TradeState::Planned,
            opened: None,
            closed: None,
            qty: Text(0),
            entry_px: None,
            exit_px: None,
            exit_reason: None,
            hold_s: None,
            signal_to_fill_ms: None,
            net: None,
            return_on_premium_pct: None,
            receipt: None,
            ..trade()
        };
        assert_eq!(
            to_value(planned).unwrap(),
            json!({
                "trade_id": TRADE, "contract": null, "other_contract": null,
                "route": {"manual_route": "SIM"}, "book": "DRY", "origin": "EXTERNAL",
                "strategy": null, "scanner": null, "decision_id": null, "continues": null,
                "config_version": 7, "vix_at_entry": null, "state": "PLANNED",
                "reconciling": false, "opened": null, "closed": null, "qty": "0",
                "entry_px": null, "exit_px": null, "exit_reason": null, "hold_s": null,
                "signal_to_fill_ms": null, "net": null, "return_on_premium_pct": null,
                "receipt": null,
            })
        );
    }

    #[test]
    fn t_api_154_a_trade_has_the_states_of_08() {
        use super::TradeState as Wire;
        use trading_types::TradeState as Core;
        let states = [
            (Core::Planned, Wire::Planned),
            (Core::EntryWorking, Wire::EntryWorking),
            (Core::Open, Wire::Open),
            (Core::Exiting, Wire::Exiting),
            (Core::FlatEntryWorking, Wire::FlatEntryWorking),
            (Core::FlatPendingFinal, Wire::FlatPendingFinal),
            (Core::ExpiryPendingSettlement, Wire::ExpiryPendingSettlement),
            (Core::ClosedFinal, Wire::ClosedFinal),
        ];
        for (core, state) in states {
            assert_eq!(to_value(state).unwrap(), json!({"state": core.to_string()}));
        }
        let ended = |not_sent| to_value(Wire::Abandoned(Abandoned { not_sent })).unwrap();
        let name = Core::Abandoned(None).to_string();
        assert_eq!(ended(None), json!({"state": name, "not_sent": null}));
        let reason = to_value(not_ready()).unwrap();
        let expected = json!({"state": name, "not_sent": reason});
        assert_eq!(ended(Some(not_ready())), expected);
    }

    #[test]
    fn t_api_042_the_list_of_trades_is_asked_by_what_the_page_filters() {
        let body = json!({
            "day": "20261112", "book": "PAPER", "side": "PUT", "strategy": "spx-trend",
            "scanner": "ema-cross", "result": "LOSS", "before": TRADE,
        });
        let read = from_value::<TradesRequest>(body.clone()).unwrap();
        assert_eq!(read.day.unwrap().0.to_string(), "20261112");
        assert_eq!(read.book, Some(Word(Book::Paper)));
        assert_eq!(read.side, Some(OptionSide::Put));
        assert_eq!(read.strategy.as_deref(), Some("spx-trend"));
        assert_eq!(read.scanner.as_deref(), Some("ema-cross"));
        assert_eq!(read.result, Some(TradeResult::Loss));
        assert_eq!(read.before, Some(id(TRADE)));

        let mut all = body.clone();
        for value in all.as_object_mut().unwrap().values_mut() {
            *value = Value::Null;
        }
        let first = from_value::<TradesRequest>(all).unwrap();
        assert!(first.day.is_none() && first.before.is_none() && first.result.is_none());

        let mut wrong = body.clone();
        wrong["day"] = json!("20261131");
        assert_eq!(
            refused::<TradesRequest>(&wrong),
            "the expiry is not a calendar date written YYYYMMDD"
        );
        let mut more = body;
        more["limit"] = json!(5);
        let more = refused::<TradesRequest>(&more);
        assert!(more.starts_with("unknown field `limit`"), "{more}");
    }

    fn figures(net: &str) -> ReceiptFigures {
        ReceiptFigures {
            lots: vec![ReceiptLot {
                opened_by: "0000e0d5.01".to_owned(),
                closed_by: vec!["0000e0d5.02".to_owned()],
                qty: Text("10".parse().unwrap()),
                cost: px("4"),
                exit_vwap: px("5"),
                realized: usd("1000"),
                hold_s: 540,
            }],
            entry_vwap: Some(px("4.01")),
            exit_vwap: Some(px("5.02")),
            gross: usd("1010"),
            fees: usd("6.5"),
            fees_estimated: usd("1.3"),
            net: usd(net),
            premium: usd("4010"),
            return_on_premium_pct: Some(Text("0.25".parse().unwrap())),
            gross_return_on_premium_pct: Some(Text("0.26".parse().unwrap())),
            first_entry: AT.to_owned(),
            last_exit: AT.to_owned(),
            hold_s: 600,
        }
    }

    fn receipt(status: ReceiptStatus) -> Receipt {
        Receipt {
            receipt_id: id(EVENT),
            trade_id: id(TRADE),
            revision: 2,
            status,
            figures: figures("1003.5"),
            account: Masked(ACCOUNT.parse().unwrap()),
            book: Word(Book::Paper),
            strategy: Some(strategy()),
            config_version: 7,
        }
    }

    #[test]
    fn t_api_045_a_revised_receipt_shows_the_figures_before_it() {
        let written = |net: &str| {
            json!({
                "lots": [{
                    "opened_by": "0000e0d5.01", "closed_by": ["0000e0d5.02"], "qty": "10",
                    "cost": "4.00", "exit_vwap": "5.00", "realized": money("1000.00"),
                    "hold_s": 540,
                }],
                "entry_vwap": "4.01", "exit_vwap": "5.02", "gross": money("1010.00"),
                "fees": money("6.50"), "fees_estimated": money("1.30"), "net": money(net),
                "premium": money("4010.00"), "return_on_premium_pct": "0.25",
                "gross_return_on_premium_pct": "0.26", "first_entry": AT, "last_exit": AT,
                "hold_s": 600,
            })
        };
        let of = |status: &str| {
            json!({
                "receipt_id": EVENT, "trade_id": TRADE, "revision": 2, "status": status,
                "figures": written("1003.50"), "account": "ibkr:paper:••••4567", "book": "PAPER",
                "strategy": {"id": "spx-trend", "version": 3, "name": "SPX trend"},
                "config_version": 7,
            })
        };
        let mut revised = of("REVISED");
        revised["before"] = written("1000.00");
        let before = ReceiptStatus::Revised(Box::new(figures("1000")));
        let revisions = vec![
            receipt(ReceiptStatus::Provisional),
            receipt(ReceiptStatus::Final),
            receipt(before),
        ];
        assert_eq!(
            to_value(ReceiptHistory { revisions }).unwrap(),
            json!({"revisions": [of("PROVISIONAL"), of("FINAL"), revised]})
        );

        let by_hand = Receipt {
            strategy: None,
            figures: ReceiptFigures {
                entry_vwap: None,
                exit_vwap: None,
                return_on_premium_pct: None,
                gross_return_on_premium_pct: None,
                ..figures("1003.5")
            },
            ..receipt(ReceiptStatus::Void)
        };
        let mut expected = of("VOID");
        expected["strategy"] = Value::Null;
        expected["figures"]["entry_vwap"] = Value::Null;
        expected["figures"]["exit_vwap"] = Value::Null;
        expected["figures"]["return_on_premium_pct"] = Value::Null;
        expected["figures"]["gross_return_on_premium_pct"] = Value::Null;
        let receipts = vec![by_hand];
        assert_eq!(
            to_value(Receipts { receipts }).unwrap(),
            json!({"receipts": [expected]})
        );

        let read = from_value::<ReceiptRequest>(json!({"receipt_id": EVENT})).unwrap();
        assert_eq!(read.receipt_id, id(EVENT));
        let more = refused::<ReceiptRequest>(&json!({"receipt_id": EVENT, "revision": 1}));
        assert!(more.starts_with("unknown field `revision`"), "{more}");
    }

    #[test]
    fn t_api_046_a_card_has_the_figures_of_the_broker_or_says_that_there_are_none() {
        let card = |venue, account| BrokerCard {
            venue: Word(venue),
            account,
        };
        let account = |balance, today_pnl| AccountCard {
            account: Masked(ACCOUNT.parse().unwrap()),
            balance,
            positions: 2,
            today_pnl,
        };
        let balance = |cash, day_trades_left, at| Balance {
            net_liquidation: usd("25000"),
            buying_power: usd("20000"),
            cash,
            day_trades_left,
            at,
        };
        let full = balance(Some(usd("15000")), Some(3), Some(AT.to_owned()));
        let short = balance(None, None, None);
        let cards = vec![
            card(VenueId::Ibkr, Some(account(Some(full), Some(usd("-12.5"))))),
            card(VenueId::Ibkr, Some(account(Some(short), None))),
            card(VenueId::Ibkr, Some(account(None, None))),
            card(VenueId::Tastytrade, None),
        ];
        let shown = "ibkr:paper:••••4567";
        assert_eq!(
            to_value(Portfolio { cards }).unwrap(),
            json!({"cards": [
                {"venue": "ibkr", "account": {
                    "account": shown, "positions": 2, "today_pnl": money("-12.50"),
                    "balance": {
                        "net_liquidation": money("25000.00"), "buying_power": money("20000.00"),
                        "cash": money("15000.00"), "day_trades_left": 3, "at": AT,
                    },
                }},
                {"venue": "ibkr", "account": {
                    "account": shown, "positions": 2, "today_pnl": null,
                    "balance": {
                        "net_liquidation": money("25000.00"), "buying_power": money("20000.00"),
                        "cash": null, "day_trades_left": null, "at": null,
                    },
                }},
                {"venue": "ibkr", "account": {
                    "account": shown, "positions": 2, "today_pnl": null, "balance": null,
                }},
                {"venue": "tastytrade", "account": null},
            ]})
        );
    }

    #[test]
    fn t_api_047_the_growth_curve_is_written_as_in_19() {
        let point = GrowthPoint {
            trade_id: id(TRADE),
            closed_ts_ns: TsNs(1_794_508_200_000_000_000),
            closed: "2026-11-12T13:30:00-05:00".to_owned(),
            total: "128.40".to_owned(),
        };
        let curve = GrowthCurve {
            account: Masked(ACCOUNT.parse().unwrap()),
            currency: Text("USD".parse().unwrap()),
            points: vec![point],
        };
        let mut expected = example("**The trade-results curve.**");
        // 19 leaves the number of the account and the id out.
        expected["curves"][0]["account"] = json!("ibkr:paper:••••4567");
        expected["curves"][0]["points"][0]["trade_id"] = json!(TRADE);
        let curves = vec![curve];
        assert_eq!(to_value(Growth { curves }).unwrap(), expected);
    }

    #[test]
    fn t_api_057_statistics_are_asked_for_a_book_and_so_many_days() {
        let week = from_value::<StatsRequest>(json!({"book": "PAPER", "days": 7})).unwrap();
        assert_eq!(week.book, Word(Book::Paper));
        assert_eq!(week.days, NonZeroU32::new(7));
        let all = from_value::<StatsRequest>(json!({"book": "DRY", "days": null})).unwrap();
        assert_eq!(all.days, None);
        let none = refused::<StatsRequest>(&json!({"book": "DRY", "days": 0}));
        assert!(none.contains("nonzero"), "{none}");
        let more = refused::<StatsRequest>(&json!({"book": "DRY", "days": 7, "range": "7d"}));
        assert!(more.starts_with("unknown field `range`"), "{more}");
    }

    fn group(trades: u32) -> GroupFigures {
        GroupFigures {
            trades,
            win_pct: Text("0.6".parse().unwrap()),
            expectancy: usd("12.5"),
        }
    }

    fn averages() -> WinsAndLosses {
        WinsAndLosses {
            avg_win: Some(usd("40")),
            avg_loss: Some(usd("-28.75")),
            profit_factor: Some(Text("2.08".parse().unwrap())),
            risk_reward: Some(Text("1.39".parse().unwrap())),
        }
    }

    fn share<T: Serialize>(of: T) -> Value {
        let share = TradeShare {
            of,
            trades: 4,
            share_pct: Text("0.4".parse().unwrap()),
            avg_net: usd("-20"),
        };
        to_value(share).unwrap()
    }

    fn written_share(of: Value) -> Value {
        json!({"of": of, "trades": 4, "share_pct": "0.40", "avg_net": money("-20.00")})
    }

    #[test]
    fn t_api_057_the_summary_says_what_the_trades_came_to() {
        let summary = |averages| StatsSummary {
            figures: group(10),
            wins: 6,
            losses: 3,
            flat: 1,
            net: usd("125"),
            averages,
            best: usd("80"),
            worst: usd("-45"),
            avg_hold_s: 540,
            win_streak: 4,
            loss_streak: 2,
            max_drawdown: usd("60"),
            from_peak: usd("15"),
        };
        let mut expected = json!({
            "trades": 10, "win_pct": "0.60", "expectancy": money("12.50"),
            "wins": 6, "losses": 3, "flat": 1, "net": money("125.00"),
            "avg_win": money("40.00"), "avg_loss": money("-28.75"),
            "profit_factor": "2.08", "risk_reward": "1.39",
            "best": money("80.00"), "worst": money("-45.00"), "avg_hold_s": 540,
            "win_streak": 4, "loss_streak": 2,
            "max_drawdown": money("60.00"), "from_peak": money("15.00"),
        });
        assert_eq!(to_value(summary(averages())).unwrap(), expected);

        for missing in ["avg_win", "avg_loss", "profit_factor", "risk_reward"] {
            expected[missing] = Value::Null;
        }
        let only_flat = WinsAndLosses {
            avg_win: None,
            avg_loss: None,
            profit_factor: None,
            risk_reward: None,
        };
        assert_eq!(to_value(summary(only_flat)).unwrap(), expected);
    }

    fn row(definition: Option<EvaluatedDefinition>) -> DefinitionStats {
        DefinitionStats {
            definition,
            figures: group(5),
            averages: averages(),
            net: usd("62.5"),
            last_20_expectancy: usd("11.5"),
        }
    }

    #[test]
    fn t_api_057_the_trades_are_grouped_by_what_they_have_in_common() {
        let mut expected = json!({
            "definition": {"id": "spx-trend", "version": 3, "name": "SPX trend"},
            "trades": 5, "win_pct": "0.60", "expectancy": money("12.50"),
            "avg_win": money("40.00"), "avg_loss": money("-28.75"),
            "profit_factor": "2.08", "risk_reward": "1.39",
            "net": money("62.50"), "last_20_expectancy": money("11.50"),
        });
        assert_eq!(to_value(row(Some(strategy()))).unwrap(), expected);
        expected["definition"] = Value::Null;
        assert_eq!(to_value(row(None)).unwrap(), expected);

        assert_eq!(share(TradeResult::Flat), written_share(json!("FLAT")));
        let hard_stop = Some(Word(OrderMark::HardStop));
        assert_eq!(share(hard_stop), written_share(json!("HARD_STOP")));
        let by_no_order: Option<Word<OrderMark>> = None;
        assert_eq!(share(by_no_order), written_share(Value::Null));
        assert_eq!(share(OptionSide::Put), written_share(json!("PUT")));

        let entry_times = EntryTimes {
            time_zone: "America/New_York".to_owned(),
            half_hours: vec![HalfHour {
                from: "09:30".to_owned(),
                figures: group(3),
            }],
        };
        assert_eq!(
            to_value(entry_times).unwrap(),
            json!({"time_zone": "America/New_York", "half_hours": [{
                "from": "09:30", "trades": 3, "win_pct": "0.60", "expectancy": money("12.50"),
            }]})
        );
    }

    #[test]
    fn t_api_057_a_vix_bucket_without_a_trade_has_no_figures() {
        let bucket = |bucket, figures| VixBucketStats {
            bucket: Word(bucket),
            figures,
        };
        let vix = VixStats {
            buckets: vec![
                bucket(VixBucket::Under15, Some(group(2))),
                bucket(VixBucket::From25, None),
            ],
            without_reading: 1,
        };
        assert_eq!(
            to_value(vix).unwrap(),
            json!({"without_reading": 1, "buckets": [
                {"bucket": "under_15", "figures": {
                    "trades": 2, "win_pct": "0.60", "expectancy": money("12.50"),
                }},
                {"bucket": "from_25", "figures": null},
            ]})
        );
    }

    #[test]
    fn t_api_057_a_blocked_signal_and_an_execution_say_what_is_known() {
        let blocked = BlockedSignals {
            total: 4,
            reasons: vec![BlockedReason {
                reason: not_ready(),
                signals: 3,
                share_pct: Text("0.75".parse().unwrap()),
            }],
        };
        let reason = to_value(not_ready()).unwrap();
        assert_eq!(
            to_value(blocked).unwrap(),
            json!({"total": 4, "reasons": [
                {"reason": reason, "signals": 3, "share_pct": "0.75"},
            ]})
        );

        let broker = |venue, slippage| BrokerExecution {
            venue: Word(venue),
            trades: 4,
            slippage,
        };
        let better = Slippage {
            entries: 3,
            avg_ticks: Text("-0.25".parse().unwrap()),
        };
        let execution = ExecutionQuality {
            brokers: vec![
                broker(VenueId::Ibkr, Some(better)),
                broker(VenueId::Tastytrade, None),
            ],
            fill_to_protection: Some(FillToProtection {
                trades: 5,
                p50_ms: 180,
                p99_ms: 900,
            }),
        };
        assert_eq!(
            to_value(execution).unwrap(),
            json!({
                "brokers": [
                    {"venue": "ibkr", "trades": 4, "slippage": {
                        "entries": 3, "avg_ticks": "-0.25",
                    }},
                    {"venue": "tastytrade", "trades": 4, "slippage": null},
                ],
                "fill_to_protection": {"trades": 5, "p50_ms": 180, "p99_ms": 900},
            })
        );
    }

    fn no_statistics() -> Statistics {
        Statistics {
            provisional: 2,
            other_currency: 1,
            summary: None,
            curve: Vec::new(),
            strategies: Vec::new(),
            scanners: Vec::new(),
            results: Vec::new(),
            exits: Vec::new(),
            sides: Vec::new(),
            entry_times: Vec::new(),
            vix: VixStats {
                buckets: Vec::new(),
                without_reading: 0,
            },
            blocked: BlockedSignals {
                total: 0,
                reasons: Vec::new(),
            },
            execution: ExecutionQuality {
                brokers: Vec::new(),
                fill_to_protection: None,
            },
        }
    }

    #[test]
    fn t_api_057_without_a_counted_trade_there_are_no_statistics() {
        assert_eq!(
            to_value(no_statistics()).unwrap(),
            json!({
                "provisional": 2, "other_currency": 1, "summary": null, "curve": [],
                "strategies": [], "scanners": [], "results": [], "exits": [], "sides": [],
                "entry_times": [], "vix": {"buckets": [], "without_reading": 0},
                "blocked": {"total": 0, "reasons": []},
                "execution": {"brokers": [], "fill_to_protection": null},
            })
        );
    }

    #[test]
    fn t_api_057_a_strategy_stands_among_the_strategies_and_a_scanner_among_the_scanners() {
        let of_strategies = Statistics {
            strategies: vec![row(Some(strategy()))],
            ..no_statistics()
        };
        let shown = to_value(of_strategies).unwrap();
        assert_eq!(shown["strategies"][0]["definition"]["id"], "spx-trend");
        assert_eq!(shown["scanners"], json!([]));
        let of_scanners = Statistics {
            scanners: vec![row(Some(strategy()))],
            ..no_statistics()
        };
        let shown = to_value(of_scanners).unwrap();
        assert_eq!(shown["scanners"][0]["definition"]["id"], "spx-trend");
        assert_eq!(shown["strategies"], json!([]));
    }

    #[test]
    fn t_api_029_each_check_has_the_name_that_the_page_knows() {
        assert_eq!(
            CheckName::decl(&typescript_config()),
            "type CheckName = \"venue_ready\" | \"kill_switch\" | \"safety_state\" | \
             \"session_open\" | \"feed_fresh\" | \"tick_grid\" | \"fat_finger\" | \"max_qty\" | \
             \"max_positions\" | \"order_rate\" | \"position_cost\" | \"buying_power\" | \
             \"committed_risk\" | \"daily_loss\";"
        );
    }

    #[test]
    fn t_api_150_an_exit_that_waits_for_no_order_says_so() {
        let wait = ExitWait {
            reason: not_ready(),
            order_id: None,
            only_owner_can_end: false,
            position_unconfirmed: false,
        };
        let shown = to_value(wait).unwrap();
        assert_eq!(shown.get("order_id"), Some(&Value::Null));
    }

    #[test]
    fn t_api_155_the_status_of_a_receipt_has_the_name_that_core_gives_it() {
        use trading_types::ReceiptStatus as Core;
        let before = Box::new(trading_types::ReceiptFigures {
            lots: Vec::new(),
            entry_vwap: Some("4".parse().unwrap()),
            exit_vwap: Some("5".parse().unwrap()),
            gross: Money::parse("0", "USD").unwrap(),
            fees: Money::parse("0", "USD").unwrap(),
            fees_estimated: Money::parse("0", "USD").unwrap(),
            net: Money::parse("0", "USD").unwrap(),
            returns: trading_types::ReceiptReturn::OnPremium {
                premium: Money::parse("0", "USD").unwrap(),
                net_pct: None,
                gross_pct: None,
            },
            first_entry_ts: TsNs(0),
            last_exit_ts: TsNs(0),
            cycle_hold_s: 0,
        });
        let correction = NonZeroU32::MIN;
        for status in [
            Core::Provisional,
            Core::Final,
            Core::Void,
            Core::Revised { correction, before },
        ] {
            let name = to_value(ReceiptName::from(&status)).unwrap();
            assert_eq!(name, json!(status.to_string()));
        }
    }

    #[test]
    fn in_typescript_an_exit_price_has_its_kind_and_a_state_what_it_needs() {
        let cfg = &typescript_config();
        assert_eq!(
            ExitPrice::decl(cfg),
            "type ExitPrice = { \"limit_px\": string } | { \"over_cost_pct\": string };"
        );
        assert_eq!(
            SetPolicy::decl(cfg),
            "type SetPolicy = { \"policy\": \"SYSTEM_MANAGED\" } & TradeRequest | \
             { \"policy\": \"PROTECTION_ONLY\" } & TradeRequest | \
             { \"policy\": \"USER_MANAGED\" } & UserManaged;"
        );
        assert_eq!(
            ExitWait::decl(cfg),
            "type ExitWait = { order_id: string | null, only_owner_can_end: boolean, \
             position_unconfirmed: boolean, reason_code: string, message: string, };"
        );
        let exit = RunningExit::decl(cfg);
        assert!(exit.contains(" next_try_ts_ns: number | null, "), "{exit}");
    }

    #[test]
    fn t_api_150_no_log_repeats_the_words_of_a_venue() {
        let words = "Order rejected for account DU1234567";
        let order = Order {
            venue_status: Some(VenueText(words.to_owned())),
            reject: Some(Reject {
                venue_text: Some(VenueText(words.to_owned())),
                ..rejected()
            }),
            ..order()
        };
        let shown = format!("{order:?}");
        assert!(!shown.contains("1234567"), "{shown}");
        assert_eq!(shown.matches("VenueText(36 bytes)").count(), 2, "{shown}");
    }

    #[test]
    fn in_typescript_a_ticket_leaves_out_what_it_does_not_need() {
        let cfg = &typescript_config();
        let ticket = "account: string, contract: string, side: \"BUY\" | \"SELL\", qty: string, \
                      type: \"LMT\" | \"MKT\", limit_px?: string, target: TicketTarget, ";
        assert_eq!(
            OrderTicket::decl(cfg),
            format!("type OrderTicket = {{ {ticket}}};")
        );
        assert_eq!(
            PlaceOrder::decl(cfg),
            format!("type PlaceOrder = {{ {ticket}preflight_token?: string, quick?: boolean, }};")
        );
        assert_eq!(
            ModifyOrder::decl(cfg),
            "type ModifyOrder = { order_id: string, limit_px?: string, qty?: string, };"
        );
        assert_eq!(
            PreflightCheck::decl(cfg),
            "type PreflightCheck = { name: CheckName, values?: { [key in string]: string }, } & \
             ({ \"result\": \"PASS\" } | { \"result\": \"FAIL\" } & ShownReason);"
        );
        assert_eq!(
            AcknowledgeRisk::decl(cfg),
            "type AcknowledgeRisk = { order_id: string, reauth: Reauth | null, ack_text: string, };"
        );
        assert_eq!(
            OffPlatformResolved::decl(cfg),
            "type OffPlatformResolved = { order_id: string, reauth: Reauth | null, \
             ack_text: string, broker_reference: string, note: string, };"
        );
        let order = Order::decl(cfg);
        assert!(order.contains(" venue_status: string | null, "), "{order}");
    }

    #[test]
    fn t_api_044_a_rejected_order_is_shown_as_in_19() {
        let example = &example("**A rejected order.**")["reject"];
        let written = to_value(rejected()).unwrap();
        // The example cuts the text of the registry short.
        let start = example["message"].as_str().unwrap().strip_suffix('…');
        let message = written["message"].as_str().unwrap();
        assert!(message.starts_with(start.unwrap()), "{message}");
        let mut expected = example.clone();
        expected["message"] = written["message"].clone();
        assert_eq!(written, expected);

        let silent = Reject {
            venue_text: None,
            ..rejected()
        };
        expected["venue_text"] = Value::Null;
        assert_eq!(to_value(silent).unwrap(), expected);
    }

    #[test]
    fn t_api_044_a_record_shows_its_type_and_each_value_by_its_kind() {
        let fact = |name: &str, value| Fact {
            name: name.to_owned(),
            value,
        };
        let fees = Money::parse("-6.5", "USD").unwrap();
        let share = Text("0.25".parse().unwrap());
        let seconds = json!({"seconds_left": 7});
        let reason = ShownReason::new(ReasonCode::SignInWait, seconds.as_object().unwrap());
        let record = JournalEvent {
            event_id: id(EVENT),
            at: AT.to_owned(),
            event: "OrderRejected".to_owned(),
            trade_id: Some(id(TRADE)),
            order_id: Some(id(ORDER)),
            facts: vec![
                fact("state", FactValue::Text("REJECTED".to_owned())),
                fact("revision", FactValue::Count(2)),
                fact("qty", FactValue::Qty(Text("10".parse().unwrap()))),
                fact("limit_px", FactValue::Price(Text("4.20".parse().unwrap()))),
                fact("target_pct", FactValue::Percent(share)),
                fact("fees", FactValue::Money(fees.into())),
                fact("reason", FactValue::Reason(reason)),
            ],
            reject: Some(rejected()),
        };
        let mut written = to_value(&record).unwrap();
        assert_eq!(written["reject"], to_value(rejected()).unwrap());
        written["reject"] = Value::Null;
        let wait = "Too many wrong entries. Try again in 7 seconds";
        assert_eq!(
            written,
            json!({
                "event_id": EVENT, "at": AT, "event": "OrderRejected",
                "trade_id": TRADE, "order_id": ORDER,
                "facts": [
                    {"name": "state", "value": {"kind": "TEXT", "value": "REJECTED"}},
                    {"name": "revision", "value": {"kind": "COUNT", "value": 2}},
                    {"name": "qty", "value": {"kind": "QTY", "value": "10"}},
                    {"name": "limit_px", "value": {"kind": "PRICE", "value": "4.20"}},
                    {"name": "target_pct", "value": {"kind": "PERCENT", "value": "0.25"}},
                    {"name": "fees", "value": {
                        "kind": "MONEY", "value": {"amount": "-6.50", "currency": "USD"}}},
                    {"name": "reason", "value": {
                        "kind": "REASON",
                        "value": {"reason_code": "SIGN_IN_WAIT", "message": wait}}},
                ],
                "reject": null,
            })
        );
    }

    #[test]
    fn t_api_157_what_a_record_of_the_feed_does_not_have_is_null() {
        let events = vec![JournalEvent {
            event_id: id(EVENT),
            at: AT.to_owned(),
            event: "ConfigApplied".to_owned(),
            trade_id: None,
            order_id: None,
            facts: Vec::new(),
            reject: None,
        }];
        assert_eq!(
            to_value(RecentEvents { events }).unwrap(),
            json!({"events": [{
                "event_id": EVENT, "at": AT, "event": "ConfigApplied",
                "trade_id": null, "order_id": null, "facts": [], "reject": null,
            }]})
        );
    }

    fn chart(contract_id: Option<Text<ContractId>>, tf: TimeFrame) -> ChartBars {
        ChartBars {
            symbol: Text("SPX".parse().unwrap()),
            contract_id,
            tf: Word(tf),
            bars: Vec::new(),
            origins: Vec::new(),
            heikin_ashi: Vec::new(),
            ema_8: Vec::new(),
            ema_21: Vec::new(),
            ema_50: Vec::new(),
            ema_100: Vec::new(),
            sma_18: Vec::new(),
            hma_21: Vec::new(),
            vwap: None,
            moxy: Vec::new(),
            moxy_state: None,
        }
    }

    #[test]
    fn t_api_115_a_study_shows_how_a_trade_was_taken_on_both_charts() {
        let fill = |side, price, instrument_px| StudyFill {
            at: AT.to_owned(),
            side: Word(side),
            qty: Text("10".parse().unwrap()),
            px: px(price),
            instrument_px,
        };
        let instrument = || chart(None, TimeFrame::Min15);
        let option = || chart(Some(Text(OPTION.parse().unwrap())), TimeFrame::Min2);
        let study = TradeStudy {
            trade: trade(),
            vog: Some(Word(VogOutcome::Go)),
            shield: Some(Word(Shield::Rapid)),
            target_pct: Some(Text("0.25".parse().unwrap())),
            fills: vec![
                fill(Side::Buy, "4", Some(px("5903.5"))),
                fill(Side::Sell, "5", None),
            ],
            currency: Text(CurrencyCode::Usd),
            time_zone: Text("America/New_York".parse().unwrap()),
            trigger: Some("EMA crosses EMA".to_owned()),
            charts: Some(StudyCharts {
                instrument: instrument(),
                option: option(),
            }),
        };
        let of_the_trade = to_value(trade()).unwrap();
        let charts = json!({
            "instrument": to_value(instrument()).unwrap(),
            "option": to_value(option()).unwrap(),
        });
        assert_eq!(
            to_value(study).unwrap(),
            json!({
                "trade": of_the_trade, "vog": "GO", "shield": "RAPID", "target_pct": "0.25",
                "fills": [
                    {"at": AT, "side": "BUY", "qty": "10", "px": "4.00",
                     "instrument_px": "5903.50"},
                    {"at": AT, "side": "SELL", "qty": "10", "px": "5.00", "instrument_px": null},
                ],
                "currency": "USD", "time_zone": "America/New_York",
                "trigger": "EMA crosses EMA", "charts": charts,
            })
        );

        let by_hand_and_old = TradeStudy {
            trade: trade(),
            vog: None,
            shield: None,
            target_pct: None,
            fills: Vec::new(),
            currency: Text(CurrencyCode::Usd),
            time_zone: Text("America/New_York".parse().unwrap()),
            trigger: None,
            charts: None,
        };
        assert_eq!(
            to_value(by_hand_and_old).unwrap(),
            json!({
                "trade": of_the_trade, "vog": null, "shield": null, "target_pct": null,
                "fills": [], "currency": "USD", "time_zone": "America/New_York",
                "trigger": null, "charts": null,
            })
        );
    }

    #[test]
    fn the_state_of_an_order_has_the_name_that_core_gives_it() {
        use intellect_core::trading_types::{OrderState as Core, RejectClass, UnknownCause};
        let states = [
            Core::Created,
            Core::NotSent,
            Core::Submitting,
            Core::Acked,
            Core::Partial,
            Core::Filled,
            Core::Rejected(RejectClass::Permanent),
            Core::CancelPending,
            Core::Cancelled,
            Core::ReplacePending,
            Core::Expired,
            Core::Unknown(UnknownCause::SubmitUnanswered),
            Core::UnknownOwnerAcknowledged,
            Core::OffPlatformResolved,
            Core::NotAccepted,
        ];
        let mut names = Vec::new();
        for state in states {
            let name = state.to_string();
            assert_eq!(to_value(OrderState::from(state)).unwrap(), json!(name));
            names.push(format!("\"{name}\""));
        }
        // So the page knows all of them and no other.
        assert_eq!(
            OrderState::decl(&typescript_config()),
            format!("type OrderState = {};", names.join(" | "))
        );
    }

    #[test]
    fn t_api_044_a_query_about_a_trade_names_it_and_nothing_else() {
        let read = from_value::<TradeRequest>;
        let request = read(json!({"trade_id": TRADE})).unwrap();
        assert_eq!(request.trade_id, id(TRADE));
        let refused = |body: Value| read(body).unwrap_err().to_string();
        let more = refused(json!({"trade_id": TRADE, "limit": 5}));
        assert!(more.starts_with("unknown field `limit`"), "{more}");
        assert_eq!(refused(json!({})), "missing field `trade_id`");
        // The short name that a page shows is no identity.
        let short = refused(json!({"trade_id": "T-F1EDC5"}));
        assert_eq!(short, "not the lower-case text of a version-7 UUID");
    }

    #[test]
    fn in_typescript_a_fact_has_a_kind_with_its_value() {
        let cfg = &typescript_config();
        assert_eq!(
            FactValue::decl(cfg),
            "type FactValue = { \"kind\": \"TEXT\", \"value\": string } | \
             { \"kind\": \"COUNT\", \"value\": number } | \
             { \"kind\": \"QTY\", \"value\": string } | \
             { \"kind\": \"PRICE\", \"value\": string } | \
             { \"kind\": \"PERCENT\", \"value\": string } | \
             { \"kind\": \"MONEY\", \"value\": Amount } | \
             { \"kind\": \"REASON\", \"value\": ShownReason };"
        );
        assert_eq!(
            Reject::decl(cfg),
            "type Reject = { venue_text: string | null, reason_code: string, message: string, };"
        );
    }
}
