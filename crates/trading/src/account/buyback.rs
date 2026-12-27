//! The owner's buy that closes a short (13 §5c, ADR-0053).
//!
//! A sell that fills after everything was sold leaves the account short. The engine never buys that
//! back by itself. The owner's limit exit is a buy there, for no more than the short, and it ends at
//! once when it could buy more.

use super::ladder::is_the_owners;
use super::ledger::Allocation;
use super::orders::{NewOrder, Order, Orders};
use super::owner_exit::{LimitAt, price_of};
use super::protection::unknown;
use super::sell_bound::{Bound, contract_of, in_full};
use super::trade::Trades;
use super::{Account, Refusal, Turn};
use intellect_core::enums::Side;
use intellect_core::id::{IdError, OrderId, TradeId};
use intellect_core::num::Money;
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::signal_types::OrderPrice;
use intellect_core::trading_types::{
    CancelCause, OrderMark, OrderPurpose, OrderTerms, TimeInForce,
};
use std::num::NonZeroU32;

pub(super) fn is_buyback(order: &Order) -> bool {
    let created = order.created();
    created.terms.side == Side::Buy && is_the_owners(created.purpose)
}

impl Account {
    /// `positions.limit_exit` on a short.
    pub(super) fn buys_back(
        &mut self,
        trade_id: TradeId,
        at: LimitAt,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        if self.trades.is_cut_off() {
            turn.refuse(turn.not_ready("not connected"));
            return Ok(());
        }
        match self.buyback(trade_id, at) {
            Ok(new) => {
                self.orders.create(trade_id, None, new, turn)?;
            }
            Err(refusal) => turn.step.refused = Some(refusal),
        }
        Ok(())
    }

    fn buyback(&self, trade_id: TradeId, at: LimitAt) -> Result<NewOrder, Refusal> {
        let share = self.trades.ledger.get(trade_id);
        let entry = self.orders.entry_of(self.trades.chain(trade_id));
        let (share, entry) = share.zip(entry).ok_or(Refusal::NoTrade(trade_id))?;
        let qty = self.bound().short_of(share, None);
        let qty = qty.map_err(Refusal::Because)?;
        let contract = || share.id.exposure.holding.to_string();
        let price = price_of(share, at, Side::Buy);
        let price = price.ok_or_else(|| Refusal::Because(unknown(contract(), "no_limit")))?;
        Ok(NewOrder {
            contract: entry.contract.clone(),
            purpose: OrderPurpose::Exit(OrderMark::OwnerLimitExit),
            terms: OrderTerms {
                side: Side::Buy,
                qty,
                price: OrderPrice::Limit(price),
                time_in_force: TimeInForce::Day,
            },
            wealth_plan: entry.wealth_plan,
            reservation: Money::from_micros(0, share.series.currency),
            without_list: self.trades.lacks_the_list(),
            expires_at: None,
        })
    }
}

impl<'a> Bound<'a> {
    /// How much may be bought to close the short of this trade: no more than the broker has said
    /// since the last execution, and nothing while another buy can still fill (14 §7). `without` is
    /// the buy that asks.
    pub(super) fn short_of(
        self,
        share: &'a Allocation,
        without: Option<OrderId>,
    ) -> Result<NonZeroU32, Reason> {
        let exposure = &share.id.exposure;
        let contract = (
            "contract",
            EvidenceValue::Text(exposure.holding.to_string()),
        );
        if let Some(order) = self.another_buy(share, without) {
            let evidence = [contract, ("order", EvidenceValue::Text(order))];
            return Err(Reason::new(ReasonCode::BuybackCompetingOrder, evidence));
        }
        let broker = self.trades.broker_long(exposure);
        let least = broker.unwrap_or(0).max(share.held());
        let short = u32::try_from(-least).ok().and_then(NonZeroU32::new);
        short.ok_or_else(|| {
            let broker = broker.map_or(EvidenceValue::Absent, EvidenceValue::Integer);
            let short = EvidenceValue::Integer(-share.held());
            let evidence = [contract, ("short_qty", short), ("broker_qty", broker)];
            Reason::new(ReasonCode::BuybackShortNotConfirmed, evidence)
        })
    }

    /// The name of a buy in the contract that can still fill, whoever sent it.
    fn another_buy(self, share: &Allocation, without: Option<OrderId>) -> Option<String> {
        let exposure = &share.id.exposure;
        let contract = contract_of(exposure)?;
        let mut own = self.orders.all().filter(|order| {
            let created = order.created();
            let is_it = created.terms.side == Side::Buy && Some(created.order_id) != without;
            is_it && created.contract.contract_id == *contract && order.can_fill()
        });
        let own = own.next().map(|order| in_full(order.created().order_id));
        let mut others = self.orders.others().filter(|other| {
            let can_fill = other.open_qty(&exposure.account, &self.trades.ledger) > 0;
            other.side_on(contract) == Some(Side::Buy) && can_fill
        });
        own.or_else(|| Some(others.next()?.name()))
    }
}

/// Ends every buy of a short that could buy more than what is short now. The account can be short
/// of less than the trades say, because the owner has bought at the broker.
pub(super) fn end_the_excess(
    orders: &mut Orders,
    trades: &Trades,
    turn: &mut Turn,
) -> Result<(), IdError> {
    let bound = Bound { orders, trades };
    let is_too_much = |order: &&Order| {
        let share = bound.share_of(order);
        let short = share.map_or(0, |share| {
            let broker = trades.broker_long(&share.id.exposure);
            -share.held().max(broker.unwrap_or(i64::MIN))
        });
        i64::from(order.open_qty()) > short.max(0)
    };
    let buys = orders.all().filter(|order| is_buyback(order));
    let buys = buys.filter(|order| !order.has_ended()).filter(is_too_much);
    let buys: Vec<OrderId> = buys.map(|order| order.created().order_id).collect();
    for order_id in buys {
        orders.cancel(order_id, CancelCause::ExcessRule, turn)?;
    }
    Ok(())
}
