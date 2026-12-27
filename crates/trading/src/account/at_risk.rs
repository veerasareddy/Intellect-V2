//! What an account has at risk and what its closings have brought, for the RiskAuthority (30 §3 to
//! §5). It is worked out anew each time and kept nowhere, so a restart changes nothing of it.

use super::Account;
use super::ledger::at_risk::Asked;
use super::orders::{adds_exposure, dearer};
use intellect_core::contract::{ContractId, ExpiryDate, Holding};
use intellect_core::definition::StrategyId;
use intellect_core::enums::Side;
use intellect_core::fees::FeeSchedule;
use intellect_core::id::{OrderId, TradeId};
use intellect_core::num::{CurrencyCode, Money, Multiplier, Px, Qty};
use intellect_core::scope::{AccountRef, ExecKey, UnderlyingId};
use intellect_core::signal_types::OrderPrice;
use intellect_core::time::TsNs;
use intellect_core::trading_types::OrderPurpose;
use std::num::NonZeroU32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtRisk {
    /// What is open, of every trade. What a trade holds of one contract stands together.
    pub open: Vec<OpenLot>,
    /// What each execution that closed something has brought, and each end at an expiry.
    pub realized: Vec<Realized>,
    /// The entries that can still fill: those that work, those of which nobody knows what became,
    /// those that a watch follows, and a buy that was found at the broker with the engine's own mark.
    pub entries: Vec<OpenEntry>,
}

/// What nobody has closed yet of one execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenLot {
    /// As it was reported first.
    pub by: ExecKey,
    pub trade_id: TradeId,
    pub holding: Holding,
    pub ts: TsNs,
    /// Plus is long, minus is short.
    pub qty: Qty,
    /// One for shares.
    pub multiplier: Multiplier,
    /// What it cost, or what was reserved for it when its money cannot be booked (ADR-0052). A
    /// short one has brought money, so it is below zero. `None` when nothing says what it was.
    pub paid: Option<Money>,
    /// Its share of the fees of the entry. `None` when nothing says what they are.
    pub fees: Option<Money>,
    /// From this moment on nobody trades it. `None` for shares.
    pub last_trade: Option<TsNs>,
}

/// What an execution has closed of a trade.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Realized {
    /// In its last correction.
    pub by: ExecKey,
    pub trade_id: TradeId,
    /// When it happened, whenever it was reported.
    pub ts: TsNs,
    /// The expiry that ended the position. `None` when it was sold or bought back.
    pub expiry: Option<ExpiryDate>,
    /// With its own fees and its share of those of the entry. A loss is below zero. `None` when
    /// nothing says what it was.
    pub result: Option<Money>,
}

/// An entry that can still fill.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenEntry {
    pub trade_id: TradeId,
    pub contract: ContractId,
    /// What can still fill.
    pub qty: u32,
    /// What it holds of the risk capital for that.
    pub reserved: Money,
}

/// The owner's entry, for a change of it that adds exposure (30 §5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManualEntry {
    pub trade_id: TradeId,
    pub contract: ContractId,
    pub series_version: NonZeroU32,
    /// In force, as far as the venue has said.
    pub qty: NonZeroU32,
    pub price: OrderPrice,
    /// The smallest quantity and the lowest limit that may be in force (08, "What counts as more").
    pub least: (NonZeroU32, OrderPrice),
    /// The highest limit that it has had, or that a change asks for that nobody has settled.
    pub dearest: OrderPrice,
    /// How many contracts such a change asks for. It can still come into force.
    pub open_change: Option<NonZeroU32>,
}

impl AtRisk {
    /// What all entries hold together. `None` when no number can hold the sum.
    pub fn reserved(&self) -> Option<Money> {
        let none = Money::from_micros(0, CurrencyCode::Usd);
        let mut entries = self.entries.iter();
        entries.try_fold(none, |sum, entry| sum.checked_add(entry.reserved).ok())
    }

    /// The same without what this trade holds and has ordered.
    #[must_use]
    pub fn without(&self, trade_id: Option<TradeId>) -> Self {
        let mut others = self.clone();
        others.open.retain(|lot| Some(lot.trade_id) != trade_id);
        others.entries.retain(|it| Some(it.trade_id) != trade_id);
        others
    }
}

impl ManualEntry {
    /// Whether these terms add exposure to those that may be in force (30 §5).
    pub fn is_raised_by(&self, qty: NonZeroU32, price: OrderPrice) -> bool {
        adds_exposure(self.least, (qty, price))
    }

    /// The most that the order can come to with these terms: the largest quantity of them, of those
    /// in force and of an open change, at the highest limit. A contract can have filled at an
    /// earlier limit without the account having heard of it.
    pub fn at_most(&self, qty: NonZeroU32, price: OrderPrice) -> (NonZeroU32, OrderPrice) {
        let most = self.open_change.map_or(qty, |open| open.max(qty));
        (most.max(self.qty), dearer(self.dearest, price))
    }
}

impl OpenLot {
    /// At this price for a share. What is short has to be bought back, so it is below zero. `None`
    /// when no number can hold it.
    pub fn worth(&self, price: Px) -> Option<Money> {
        let shares = i128::from(self.qty.get()).checked_mul(self.multiplier.get().into())?;
        let worth = shares.checked_mul(price.micros().into())?;
        Some(Money::from_micros(worth, CurrencyCode::Usd))
    }
}

impl Account {
    pub const fn named(&self) -> &AccountRef {
        &self.account
    }

    /// `None` for every other order. The terms of an automated entry come from its approval, and
    /// nothing raises them.
    pub fn manual_entry(&self, order_id: OrderId) -> Option<ManualEntry> {
        let order = self.orders.get(order_id)?;
        let created = order.created();
        let is_manual =
            created.purpose == OrderPurpose::Entry && self.trades.is_manual(created.trade_id);
        is_manual.then(|| ManualEntry {
            trade_id: created.trade_id,
            contract: created.contract.contract_id.clone(),
            series_version: created.contract.series_version,
            qty: order.terms().qty,
            price: order.terms().price,
            least: (order.least_terms().qty, order.least_terms().price),
            dearest: order.dearest_limit(),
            open_change: order.open_change().map(|terms| terms.qty),
        })
    }

    /// `fees` is the fee table of 09 §2a, for a fee that no report has named yet.
    pub fn at_risk(&self, fees: &dyn Fn(UnderlyingId) -> Option<FeeSchedule>) -> AtRisk {
        let chains = self.trades.chains();
        let (open, realized) = self.trades.ledger.at_risk(&Asked {
            chain: &|trade_id| chains.get(&trade_id).copied().unwrap_or_default(),
            reserved: &|order_id| Some(self.orders.get(order_id)?.dearest()),
            fees,
        });
        let can_fill = self.orders.all().filter(|order| {
            let created = order.created();
            let is_found = order.is_imported() && created.terms.side == Side::Buy;
            (created.purpose == OrderPurpose::Entry || is_found) && order.open_qty() != 0
        });
        let entries = can_fill.map(|order| OpenEntry {
            trade_id: order.created().trade_id,
            contract: order.created().contract.contract_id.clone(),
            qty: order.open_qty(),
            reserved: order.reservation(),
        });
        AtRisk {
            open,
            realized,
            entries: entries.collect(),
        }
    }

    /// The strategy that has opened this trade, and the first of the trades that it continues. A
    /// trade and the one that goes on for it are one (30 §4). `None` for a trade of the owner.
    pub fn opened_by(&self, trade_id: TradeId) -> Option<(&StrategyId, TradeId)> {
        let strategy = self.trades.strategy_of(trade_id)?;
        let first = self.trades.chain(trade_id).first().copied();
        Some((&strategy.id, first.unwrap_or(trade_id)))
    }

    /// How many orders it has made from this moment on, whatever they are for.
    pub fn ordered_since(&self, since: TsNs) -> usize {
        let orders = self.orders.all();
        orders.filter(|it| it.created_at().0 >= since.0).count()
    }
}
