//! What keeps an account from being flat (18 §Activation). A setting that waits for that reads it.

use super::Account;
use super::ledger::Allocation;
use intellect_core::contract::{AllocationId, ExposureKey, Holding};
use intellect_core::id::OrderId;
use intellect_core::scope::{AccountRef, UnderlyingId};
use intellect_core::trading_types::{ReportedContract, ReportedIds};

/// One thing that keeps the account from being flat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotFlat {
    pub account: AccountRef,
    /// `None` when the mapping does not know the contract: it can be on any of them.
    pub underlying: Option<UnderlyingId>,
    pub why: Why,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// The share of a trade of any origin, also one that nobody has assigned yet. It holds
    /// something, or the broker has not said since its last execution that it holds nothing.
    Open(AllocationId),
    /// An execution or the end of a position that belongs to no trade.
    OfNobody(ReportedContract),
    /// An order that can still fill, from its first record on.
    Working(OrderId),
    /// An order whose fate is unknown.
    Unknown(OrderId),
    /// An order that was settled with the broker and can still bring a late fill.
    LateFill(OrderId),
    /// An order on the account that no record names, as long as something of it can still come. Its
    /// contract is not known until the venue has named it.
    NotOurs(ReportedIds),
}

const fn underlying(holding: &Holding) -> UnderlyingId {
    match holding {
        Holding::Contract(contract) => contract.underlying(),
        Holding::DeliveredStock(underlying) => *underlying,
    }
}

impl Account {
    /// Everything that keeps the account from being flat, as far as the account knows. Whether the
    /// venue is connected and agrees is not in it.
    pub fn not_flat(&self) -> Vec<NotFlat> {
        let open = self.trades.ledger.all().filter(|share| self.is_open(share));
        let open = open.map(|share| {
            let on = underlying(&share.id.exposure.holding);
            (Some(on), Why::Open(share.id.clone()))
        });
        let of_nobody = self.trades.ledger.unmatched_contracts(&self.account);
        let of_nobody = of_nobody.map(|contract| {
            let on = contract.holding.as_ref().map(underlying);
            (on, Why::OfNobody(contract.clone()))
        });
        let orders = self.orders.all().filter_map(|order| {
            let on = order.created().contract.contract_id.underlying();
            Some((Some(on), order.keeps_open()?))
        });
        let others = self.orders.others();
        let others = others.filter(|it| it.is_open(&self.account, &self.trades.ledger));
        let others = others.map(|it| {
            let holding = it
                .terms
                .as_ref()
                .and_then(|it| it.contract.holding.as_ref());
            (holding.map(underlying), Why::NotOurs(it.ids.clone()))
        });
        let all = open.chain(of_nobody).chain(orders).chain(others);
        let entry = |(underlying, why)| NotFlat {
            account: self.account.clone(),
            underlying,
            why,
        };
        all.map(entry).collect()
    }

    /// Each contract that holds something or that an order can still fill on, once: what a quote
    /// that is not good enough makes DEGRADED (16 §7, ADR-0044).
    pub fn at_stake(&self) -> Vec<ExposureKey> {
        let open = self.trades.ledger.all().filter(|share| self.is_open(share));
        let open = open.map(|share| share.id.exposure.clone());
        let orders = self
            .orders
            .all()
            .filter(|order| order.keeps_open().is_some());
        let orders = orders.map(|order| ExposureKey {
            account: self.account.clone(),
            holding: Holding::Contract(order.contract().clone()),
        });
        let mut all: Vec<ExposureKey> = Vec::new();
        for key in open.chain(orders) {
            if !all.contains(&key) {
                all.push(key);
            }
        }
        all
    }

    fn is_open(&self, share: &Allocation) -> bool {
        let is_empty_there = self.trades.broker_long(&share.id.exposure) == Some(0);
        let holds = share.held() != 0 || share.is_closed() && !is_empty_there;
        holds && !share.is_over()
    }
}
