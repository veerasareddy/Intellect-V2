//! What the owner has to be told of the exits of an account and no record holds (17 §3).

use super::protection::is_protected;
use super::{Account, NotClosed};
use intellect_core::contract::AllocationId;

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
