//! An order: what it asks for, how a venue knows it, why it exists and where it stands (05 §1a, 08
//! §Order, 13 §2).

use super::venue::VenueText;
use crate::enums::{Side, closed_enum};
use crate::num::Pct;
use crate::reason::Reason;
use crate::signal_types::OrderPrice;
use crate::stored::stored_as_text;
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt;
use std::num::NonZeroU32;
use std::str::FromStr;

/// Why an identity of an order was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderError {
    /// It identifies nothing.
    EmptyNativeId,
    NotAClientRef,
}

impl fmt::Display for OrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::EmptyNativeId => "the venue's id is empty",
            Self::NotAClientRef => "a client reference is I2 and 10 characters of base32",
        })
    }
}

impl Error for OrderError {}

/// An id in the venue's own form: of an order, or of a connection.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NativeId(String);

impl FromStr for NativeId {
    type Err = OrderError;

    fn from_str(text: &str) -> Result<Self, OrderError> {
        if text.is_empty() {
            return Err(OrderError::EmptyNativeId);
        }
        Ok(Self(text.to_owned()))
    }
}

impl fmt::Display for NativeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The token that the engine writes into the free text field of a venue: `I2` and 10 characters of
/// Crockford's base32. It is a hint to an order and no identity.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ClientRef(String);

impl FromStr for ClientRef {
    type Err = OrderError;

    fn from_str(text: &str) -> Result<Self, OrderError> {
        let digit = |byte: u8| {
            (byte.is_ascii_digit() || byte.is_ascii_uppercase()) && !b"ILOU".contains(&byte)
        };
        let token = text.strip_prefix("I2").unwrap_or_default();
        if token.len() == 10 && token.bytes().all(digit) {
            Ok(Self(text.to_owned()))
        } else {
            Err(OrderError::NotAClientRef)
        }
    }
}

impl fmt::Display for ClientRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

stored_as_text!(NativeId: ToString::to_string, ClientRef: ToString::to_string);

/// How a venue knows an order before it has answered. The adapter allocates it, and it is stored
/// in the record that comes before the order, so a crash can never use it twice (REQ-A-028).
///
/// The ids that the venue gives afterwards are a list of their own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeOrderIdentity {
    /// The session of the venue that owns the order. A recovery asks this one.
    pub connection: NativeId,
    /// `None` at a venue that gives its id only in the answer.
    pub native_order_id: Option<NativeId>,
    /// `None` at a venue without a field for it.
    pub client_ref: Option<ClientRef>,
}

closed_enum! {
    /// How long an order works. Every order of the engine is a day order (13 §5a).
    TimeInForce { Day = "DAY" }
}

/// What an order asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderTerms {
    pub side: Side,
    /// The whole quantity of the order, what has filled included. That holds for a change too.
    pub qty: NonZeroU32,
    pub price: OrderPrice,
    pub time_in_force: TimeInForce,
}

/// Why an order exists. A sell that the engine decided has its mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderPurpose {
    Entry,
    /// It rests to cover an open quantity.
    Protect(OrderMark),
    /// It belongs to an exit that runs.
    Exit(OrderMark),
    /// It had the engine's own mark and no record, so nobody knows (13 §1, ADR-0057).
    Unknown,
}

closed_enum! {
    /// The reason of 13 §2. It is also how an order is known again after a restart.
    OrderMark {
        FillProtection = "FILL_PROTECTION",
        ShieldReprice = "SHIELD_REPRICE",
        SoftStop = "SOFT_STOP",
        TimeStopProfitLock = "TIME_STOP_PROFIT_LOCK",
        ExtensionLoss = "EXTENSION_LOSS",
        HardStop = "HARD_STOP",
        MaxHold = "MAX_HOLD",
        StaleSellRescue = "STALE_SELL_RESCUE",
        LiquidationWindow = "LIQUIDATION_WINDOW",
        OwnerModify = "OWNER_MODIFY",
        OwnerFlatten = "OWNER_FLATTEN",
        OwnerLimitExit = "OWNER_LIMIT_EXIT",
    }
}

closed_enum! {
    /// Whether trying again can help after a rejection: the second mark of a code on the venue's
    /// list of terminal codes (13 §3a). It is never guessed.
    RejectClass {
        Temporary = "TEMPORARY",
        Permanent = "PERMANENT",
        /// The list has the code without the mark. It counts as temporary.
        Unclassified = "UNCLASSIFIED",
    }
}

/// Why it is not known what became of an order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnknownCause {
    SubmitUnanswered,
    /// A restart found the record of the order and nothing after it.
    PossiblySent,
    /// The order worked when the engine stopped.
    Restarted,
    /// The venue was asked and does not show it. That proves nothing (REQ-A-026).
    NotFound {
        attempt: NonZeroU32,
    },
    CancelUnanswered,
    ChangeUnanswered,
    /// The venue says that it has ended with more filled than the ledger holds.
    ExecutionsMissing,
}

impl fmt::Display for UnknownCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::SubmitUnanswered => "SUBMIT_UNANSWERED",
            Self::PossiblySent => "POSSIBLY_SENT",
            Self::Restarted => "RESTARTED",
            Self::NotFound { .. } => "NOT_FOUND",
            Self::CancelUnanswered => "CANCEL_UNANSWERED",
            Self::ChangeUnanswered => "CHANGE_UNANSWERED",
            Self::ExecutionsMissing => "EXECUTIONS_MISSING",
        })
    }
}

/// Where an order stands (08 §Order). A late-fill watch is no state: it stands beside one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderState {
    /// It is recorded, and no command of it is released.
    Created,
    /// Refused or withdrawn before its command was released.
    NotSent,
    Submitting,
    Acked,
    Partial,
    Filled,
    Rejected(RejectClass),
    CancelPending,
    Cancelled,
    ReplacePending,
    Expired,
    Unknown(UnknownCause),
    UnknownOwnerAcknowledged,
    OffPlatformResolved,
    NotAccepted,
}

/// The name of the state, without what it holds.
impl fmt::Display for OrderState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Created => "CREATED",
            Self::NotSent => "NOT_SENT",
            Self::Submitting => "SUBMITTING",
            Self::Acked => "ACKED",
            Self::Partial => "PARTIAL",
            Self::Filled => "FILLED",
            Self::Rejected(_) => "REJECTED",
            Self::CancelPending => "CANCEL_PENDING",
            Self::Cancelled => "CANCELLED",
            Self::ReplacePending => "REPLACE_PENDING",
            Self::Expired => "EXPIRED",
            Self::Unknown(_) => "UNKNOWN",
            Self::UnknownOwnerAcknowledged => "UNKNOWN_OWNER_ACKNOWLEDGED",
            Self::OffPlatformResolved => "OFF_PLATFORM_RESOLVED",
            Self::NotAccepted => "NOT_ACCEPTED",
        })
    }
}

closed_enum! {
    /// Where an order can stand after its venue said that it works.
    WorkingState {
        Acked = "ACKED",
        Partial = "PARTIAL",
        /// A cancel is on its way, and an earlier change was answered late.
        CancelPending = "CANCEL_PENDING",
    }
}

impl From<WorkingState> for OrderState {
    fn from(state: WorkingState) -> Self {
        match state {
            WorkingState::Acked => Self::Acked,
            WorkingState::Partial => Self::Partial,
            WorkingState::CancelPending => Self::CancelPending,
        }
    }
}

/// What the answer of a venue about an order means for a change of it (08 §Order).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AckOutcome {
    /// No change of the order is open.
    Works(WorkingState),
    /// The venue refused the change, and it can never take effect (T-FSM-038).
    ChangeRefused {
        state: WorkingState,
        reason: Reason,
        venue_text: Option<VenueText>,
    },
    /// The order works with its old terms, and the change can still take effect (T-FSM-232,
    /// T-FSM-039). Until a later record settles it, the order counts in every sum with the larger
    /// quantity of the two, also after a restart.
    ChangeUnsettled { state: WorkingState, reason: Reason },
    /// The order had filled completely: the increase that the engine still counted never took
    /// effect (T-FSM-306).
    IncreaseNeverTookEffect,
    /// The venue has the smaller total quantity of a change in force, and all of it had filled
    /// (T-FSM-361).
    SmallerTotalFilled,
}

impl AckOutcome {
    pub fn state(&self) -> OrderState {
        match self {
            Self::Works(state)
            | Self::ChangeRefused { state, .. }
            | Self::ChangeUnsettled { state, .. } => OrderState::from(*state),
            Self::IncreaseNeverTookEffect | Self::SmallerTotalFilled => OrderState::Filled,
        }
    }
}

/// Why an order is to be cancelled. A cancel that was on its way at a restart is decided again only
/// when its cause still stands (T-FSM-251).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CancelCause {
    /// The owner cancelled an entry or the owner's own limit exit. The policy stays (13 §5c).
    Owner,
    /// The owner took the position over: USER_MANAGED holds from here on. To cancel a sell that the
    /// engine placed for itself is the same command (13 §5c).
    ///
    /// The policy stands here because `emergency.log` takes no other record that says it (10 §2).
    OwnerTakesOver {
        /// As in `Management::UserManaged`.
        target_pct: Option<Pct>,
    },
    /// The entry did not fill in the time that its lane gives it (12 §4).
    EntryTimeout,
    KillSwitch,
    /// The open liquidation window would sell at once what the entry buys (13 §5d).
    TradeWindowClosed,
    /// The planned stop ends every entry that can still fill (T-FSM-100).
    PlatformStopping,
    /// The strategy was paused or archived (12 §9.5).
    StrategyNotActive,
    /// The trade is flat, and a setting ends the rest of its entry (T-FSM-137).
    EntryRemainder,
    /// A new order comes in its place, once it is dead (T-FSM-045, T-FSM-147).
    Replacement,
    /// An exit clears before its next step, the owner's own order included (13 §5).
    StopLadder,
    /// The sells were above the long (13 §1).
    ExcessRule,
    /// The order worked after its end (T-FSM-312).
    CameBack,
}

/// The name of the cause, without what it holds.
impl fmt::Display for CancelCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Owner => "OWNER",
            Self::OwnerTakesOver { .. } => "OWNER_TAKES_OVER",
            Self::EntryTimeout => "ENTRY_TIMEOUT",
            Self::KillSwitch => "KILL_SWITCH",
            Self::TradeWindowClosed => "TRADE_WINDOW_CLOSED",
            Self::PlatformStopping => "PLATFORM_STOPPING",
            Self::StrategyNotActive => "STRATEGY_NOT_ACTIVE",
            Self::EntryRemainder => "ENTRY_REMAINDER",
            Self::Replacement => "REPLACEMENT",
            Self::StopLadder => "STOP_LADDER",
            Self::ExcessRule => "EXCESS_RULE",
            Self::CameBack => "CAME_BACK",
        })
    }
}

/// The ends of an order that a venue names (T-FSM-162).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderEnd {
    Filled,
    Cancelled,
    Rejected(RejectClass),
    Expired,
}

impl From<OrderEnd> for OrderState {
    fn from(end: OrderEnd) -> Self {
        match end {
            OrderEnd::Filled => Self::Filled,
            OrderEnd::Cancelled => Self::Cancelled,
            OrderEnd::Rejected(class) => Self::Rejected(class),
            OrderEnd::Expired => Self::Expired,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reason::ReasonCode;

    #[test]
    fn a_state_that_a_venue_names_is_a_state_of_the_order_by_the_same_name() {
        for state in [
            WorkingState::Acked,
            WorkingState::Partial,
            WorkingState::CancelPending,
        ] {
            assert_eq!(OrderState::from(state).to_string(), state.to_string());
        }
        let class = RejectClass::Permanent;
        let ends = [
            (OrderEnd::Filled, 0, OrderState::Filled),
            (OrderEnd::Cancelled, 1, OrderState::Cancelled),
            (OrderEnd::Rejected(class), 2, OrderState::Rejected(class)),
            (OrderEnd::Expired, 3, OrderState::Expired),
        ];
        for (end, position, state) in ends {
            assert_eq!(OrderState::from(end), state);
            assert_eq!(postcard::to_allocvec(&end).unwrap()[0], position);
        }
    }

    /// An acknowledgement is never a fill: only the two outcomes that settle a change of an order
    /// whose whole quantity had filled already mean FILLED (T-FSM-361 is the other one).
    #[test]
    fn t_fsm_306_no_other_word_of_a_venue_that_an_order_works_completes_it() {
        let reason = || Reason::new(ReasonCode::HaltedResumeRequired, []);
        for state in [
            WorkingState::Acked,
            WorkingState::Partial,
            WorkingState::CancelPending,
        ] {
            let refused = AckOutcome::ChangeRefused {
                state,
                reason: reason(),
                venue_text: None,
            };
            let unsettled = AckOutcome::ChangeUnsettled {
                state,
                reason: reason(),
            };
            for outcome in [AckOutcome::Works(state), refused, unsettled] {
                assert_eq!(outcome.state(), OrderState::from(state));
            }
        }
        for outcome in [
            AckOutcome::IncreaseNeverTookEffect,
            AckOutcome::SmallerTotalFilled,
        ] {
            assert_eq!(outcome.state(), OrderState::Filled);
        }
    }

    #[test]
    fn an_id_of_a_venue_is_any_text_but_an_empty_one() {
        for text in ["30412", "1840023391", " "] {
            assert_eq!(text.parse::<NativeId>().unwrap().to_string(), text);
        }
        assert_eq!("".parse::<NativeId>(), Err(OrderError::EmptyNativeId));
    }

    #[test]
    fn a_client_reference_is_i2_and_10_characters_of_base32() {
        for text in ["I2K7Q3M9X1P0", "I20123456789", "I2ABCDEFGHJK"] {
            assert_eq!(text.parse::<ClientRef>().unwrap().to_string(), text);
        }
        for text in [
            "",
            "I2",
            "I2K7Q3M9X1P",
            "I2K7Q3M9X1P00",
            "K7Q3M9X1P0",
            "K7Q3M9X1P012",
            "i2K7Q3M9X1P0",
            "I2k7q3m9x1p0",
            "I2K7Q3M9X1PI",
            "I2K7Q3M9X1PL",
            "I2K7Q3M9X1PO",
            "I2K7Q3M9X1PU",
            "I2K7Q3M9X1P ",
        ] {
            let refused = text.parse::<ClientRef>();
            assert_eq!(refused, Err(OrderError::NotAClientRef), "{text:?}");
        }
    }

    #[test]
    fn a_stored_id_is_checked_when_it_is_read() {
        assert!(postcard::from_bytes::<NativeId>(b"\x00").is_err());
        assert_eq!(
            postcard::from_bytes::<NativeId>(b"\x0530412").unwrap(),
            "30412".parse().unwrap()
        );
        assert!(postcard::from_bytes::<ClientRef>(b"\x05I2K7Q").is_err());
    }

    #[test]
    fn every_mark_of_an_order_is_a_reason_of_13() {
        let spec = include_str!("../../../../docs/spec/trading/13-protection.md");
        let row = spec.lines().find(|line| line.starts_with("| `reason` |"));
        let row = row.unwrap().split('`').skip(3).step_by(2);
        let mark = |text: &str| text.parse::<OrderMark>().unwrap() as usize;
        assert_eq!(
            row.map(mark).collect::<Vec<_>>(),
            (0..12).collect::<Vec<_>>()
        );
    }
}
