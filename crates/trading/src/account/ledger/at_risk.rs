//! What the ledger says to the RiskAuthority (30 §3 to §5): what is open, at its cost, and what
//! each closing has brought. It only reads.

use super::{Allocation, Amount, Execution, Ledger, Source, estimates, is_same, parts};
use crate::account::at_risk::{OpenLot, Realized};
use intellect_core::contract::Holding;
use intellect_core::fees::FeeSchedule;
use intellect_core::id::{OrderId, TradeId};
use intellect_core::num::{CurrencyCode, Money, Multiplier, Px};
use intellect_core::scope::{ExecKey, UnderlyingId};
use intellect_core::trading_types::{FeeReport, Lot};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

/// What the ledger does not know itself.
pub(in crate::account) struct Asked<'a> {
    /// The trades that share the orders of one.
    pub(in crate::account) chain: &'a dyn Fn(TradeId) -> &'a [TradeId],
    /// What was reserved for an order when a contract of it could cost most, and for how many.
    pub(in crate::account) reserved: Reserved<'a>,
    pub(in crate::account) fees: &'a dyn Fn(UnderlyingId) -> Option<FeeSchedule>,
}

type Reserved<'a> = &'a dyn Fn(OrderId) -> Option<(Money, NonZeroU32)>;

impl Ledger {
    pub(in crate::account) fn at_risk(&self, asked: &Asked) -> (Vec<OpenLot>, Vec<Realized>) {
        let worst = self.at_worst(asked.reserved);
        let found = Found::of(&worst.allocations);
        let (mut open, mut realized) = (Vec::new(), Vec::new());
        for allocation in &worst.allocations {
            let estimates = found.estimates_for(allocation, asked);
            let fee = |execution: &Execution| match &execution.fees {
                Some(fees) => Some(fees.posted.0 + fees.posted.1),
                // Another trade that shares it has them.
                None if found.has_fees(&execution.key) => Some(0),
                None => {
                    let mut estimates = estimates.as_ref()?.iter();
                    let own = estimates.find(|it| is_same(&it.key, &execution.key))?;
                    let (commission, exchange) = parts(own);
                    Some(commission + exchange)
                }
            };
            allocation.at_risk(&fee, &mut open, &mut realized);
        }
        for stock in &self.delivered {
            let holding = &stock.allocation.exposure.holding;
            let trade_id = stock.allocation.trade_id;
            open.extend(left(&stock.lots).map(|lot| OpenLot {
                // They cost nothing but their price.
                fees: Some(Money::from_micros(0, CurrencyCode::Usd)),
                ..open_lot(lot, trade_id, holding, Multiplier::new(1))
            }));
        }
        (open, realized)
    }

    /// The same ledger with a price for each execution whose money cannot be booked: what was
    /// bought cost all that was reserved for it, and no sell of its trade brought anything
    /// (ADR-0052).
    fn at_worst(&self, reserved: Reserved) -> Cow<'_, Self> {
        let hides = |it: &Allocation| {
            let mut all = it.executions.iter();
            all.any(|it| it.qty != 0 && it.px.is_none())
        };
        if !self.allocations.iter().any(hides) {
            return Cow::Borrowed(self);
        }
        let mut worst = self.clone();
        for allocation in worst.allocations.iter_mut().filter(|it| hides(it)) {
            let multiplier = Amount::from(allocation.series.multiplier.get());
            let per_share = |order| {
                let (whole, qty) = reserved(order)?;
                let shares = Amount::from(qty.get()) * multiplier;
                let px = (whole.micros() + shares - 1).checked_div(shares)?;
                i64::try_from(px).ok().map(Px::from_micros)
            };
            for execution in &mut allocation.executions {
                execution.px = match execution.source {
                    _ if execution.qty < 0 => Some(Px::from_micros(0)),
                    Source::Order(order) if execution.px.is_none() => per_share(order),
                    _ => execution.px,
                };
            }
        }
        Cow::Owned(worst)
    }
}

/// What each trade would have to look for among all others. It is found once for all of them, so
/// the time grows with the history and not with its square.
struct Found<'a> {
    /// The executions whose fees are known.
    charged: BTreeSet<&'a str>,
    /// In the order of the ledger.
    of_trades: BTreeMap<TradeId, (usize, &'a Allocation)>,
}

impl<'a> Found<'a> {
    fn of(allocations: &'a [Allocation]) -> Self {
        let executions = allocations.iter().flat_map(|it| &it.executions);
        let charged = executions.filter(|it| it.fees.is_some());
        let of_trades = allocations.iter().enumerate();
        Self {
            charged: charged.map(|it| it.key.native_exec_id()).collect(),
            of_trades: of_trades
                .map(|(at, it)| (it.id.trade_id, (at, it)))
                .collect(),
        }
    }

    fn has_fees(&self, key: &ExecKey) -> bool {
        self.charged.contains(key.native_exec_id())
    }

    /// The fees of the executions that no report has named yet (09 §5). `None` when nothing says
    /// what they are.
    fn estimates_for(&self, allocation: &Allocation, asked: &Asked) -> Option<Vec<FeeReport>> {
        let mut executions = allocation.executions.iter();
        if executions.all(|it| it.qty == 0 || self.has_fees(&it.key)) {
            return Some(Vec::new());
        }
        let schedule = (asked.fees)(allocation.series.underlying)?;
        let chain = (asked.chain)(allocation.id.trade_id);
        let of_chain = chain.iter().filter_map(|it| self.of_trades.get(it));
        let mut of_chain: Vec<_> = of_chain.copied().collect();
        of_chain.sort_by_key(|(at, _)| *at);
        let of_chain: Vec<_> = of_chain.into_iter().map(|(_, it)| it).collect();
        let has_fees = |key: &ExecKey| self.has_fees(key);
        estimates(&of_chain, *chain.last()?, &has_fees, &schedule)
    }
}

impl Allocation {
    fn at_risk(
        &self,
        fee: &dyn Fn(&Execution) -> Option<Amount>,
        open: &mut Vec<OpenLot>,
        realized: &mut Vec<Realized>,
    ) {
        let trade_id = self.id.trade_id;
        let out = self.work_out();
        // What an execution was charged for so many contracts of it. It can close one lot and open
        // another.
        let share = |key: &ExecKey, qty: i64| {
            let execution = self.part(key)?;
            let of_all = fee(execution)? * i128::from(qty.abs());
            Some(-(-of_all).checked_div_euclid(execution.qty.abs().into())?)
        };
        let holding = &self.id.exposure.holding;
        open.extend(left(&out.lots).map(|lot| OpenLot {
            fees: share(&lot.opened_by, lot.qty_remaining.get()).map(|it| self.money(it)),
            last_trade: Some(self.series.times.last_trade()),
            ..open_lot(lot, trade_id, holding, self.series.multiplier)
        }));

        let mut held: i64 = 0;
        for execution in &self.executions {
            let closes = if held.signum() * execution.qty.signum() == -1 {
                held.abs().min(execution.qty.abs())
            } else {
                0
            };
            held += execution.qty;
            if closes == 0 {
                continue;
            }
            let own = out.closings.iter();
            let own: Vec<_> = own.filter(|it| it.closed_by == execution.first).collect();
            let result = || {
                let entry_fees = own.iter().map(|it| share(&it.opened_by, it.qty));
                let entry_fees = entry_fees.sum::<Option<Amount>>()?;
                let gained = self.at_multiplier(own.iter().map(|it| it.realized).sum());
                let net = gained - entry_fees - share(&execution.first, closes)?;
                // A lot without a cost has no closing.
                let is_whole = own.iter().map(|it| it.qty.abs()).sum::<i64>() == closes;
                is_whole.then(|| self.money(net))
            };
            let has_expired = matches!(execution.source, Source::Expiry(_));
            realized.push(Realized {
                by: execution.key.clone(),
                trade_id,
                ts: execution.ts,
                expiry: has_expired.then_some(self.series.expiry),
                result: result(),
            });
        }
    }
}

#[cfg(test)]
impl Allocation {
    /// The fees of what the venue has taken back.
    pub(in crate::account) fn fees_of_nothing(&self) -> Amount {
        let nothing = self.executions.iter().filter(|it| it.qty == 0);
        let fees = nothing.filter_map(|it| it.fees.as_ref());
        fees.map(|it| it.posted.0 + it.posted.1).sum()
    }
}

/// Those that are not closed yet.
fn left(lots: &[Lot]) -> impl Iterator<Item = &Lot> {
    lots.iter().filter(|lot| lot.qty_remaining.get() != 0)
}

/// Without its fees, and as one of shares.
fn open_lot(lot: &Lot, trade_id: TradeId, holding: &Holding, multiplier: Multiplier) -> OpenLot {
    let mut open = OpenLot {
        by: lot.opened_by.clone(),
        trade_id,
        holding: holding.clone(),
        ts: lot.opened_ts,
        qty: lot.qty_remaining,
        multiplier,
        paid: None,
        fees: None,
        last_trade: None,
    };
    open.paid = lot.cost.and_then(|cost| open.worth(cost));
    open
}
