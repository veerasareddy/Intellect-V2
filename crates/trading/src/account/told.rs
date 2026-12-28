//! What the owner has to be told of the exits of an account and no record holds (17 §3).

use super::Account;
use super::protection::is_protected;
use intellect_core::contract::AllocationId;
use intellect_core::id::OrderId;
use intellect_core::reason::Reason;
use intellect_core::trading_types::StopExit;

/// What the owner has to know of an exit that has not closed its position (17 §3,
/// `position.exit_not_closed`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotClosed {
    Held(Reason),
    /// This sell works, and the cancel that the exit needs did not end it. It is decided again.
    NotCancelled(OrderId),
    /// The market order has ended too, and the next round has not begun.
    RoundEnded,
    /// The venue rejects the exit for good.
    Rejected,
    /// The session of the contract has closed over it.
    SessionClosed,
    /// The owner's own order works, and this stop had been decided before it (T-FSM-291).
    OverAStop(StopExit),
    /// This stop has replaced the owner's own order (T-FSM-294).
    ReplacedTheOwners(StopExit),
    /// Nobody knows what became of the owner's own order (T-FSM-295).
    OwnersUnknown(OrderId),
    /// So much is held above the owner's own order, and the policy keeps no stop (T-FSM-317).
    Uncovered(u32),
    /// The owner's own order has ended, and the policy asks for no protection (T-FSM-293).
    OwnersEnded,
    /// The owner manages the position now, so no stop protects it (T-FSM-296, T-FSM-302).
    /// `can_end`: the owner's own order goes on, and its cancel had left already.
    TakenOver {
        can_end: bool,
    },
    /// A limit exit of the owner's that still waited at the last stop is not taken up again.
    LimitExitDropped,
    /// A flatten of an earlier session is not taken up again.
    FlattenDropped,
}

impl NotClosed {
    /// It says how the exit has ended, and nothing about what covers the position since.
    pub(crate) const fn is_an_end(&self) -> bool {
        matches!(
            self,
            Self::SessionClosed
                | Self::OwnersEnded
                | Self::TakenOver { .. }
                | Self::LimitExitDropped
                | Self::FlattenDropped
        )
    }
}

/// A trade whose exit was decided and has not closed it, or one that the engine leaves to the owner
/// before its last close.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenExit {
    pub allocation: AllocationId,
    /// What is held of it.
    pub held: u64,
    pub why: Option<NotClosed>,
    pub is_left_to_the_owner: bool,
}

impl Account {
    /// In the order of the trades. It ends with the trade.
    pub fn open_exits(&self) -> Vec<OpenExit> {
        let shares = self.trades.ledger.all().filter(|share| !share.is_over());
        let told = shares.filter_map(|share| {
            let trade_id = share.id.trade_id;
            let why = self.exit(trade_id).and_then(|exit| exit.not_closed());
            // The owner has given the position back since, and a target or a stop covers it again.
            let is_past = why == Some(NotClosed::OwnersEnded) && is_protected(&share.management);
            let why = why.filter(|_| !is_past);
            let is_left_to_the_owner = self.is_left_to_the_owner(trade_id);
            (why.is_some() || is_left_to_the_owner).then(|| OpenExit {
                allocation: share.id.clone(),
                held: share.held().unsigned_abs(),
                why,
                is_left_to_the_owner,
            })
        });
        told.collect()
    }
}
