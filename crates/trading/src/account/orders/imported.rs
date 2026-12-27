//! An order with the engine's own mark and no record, for example after a restore (13 §1, ADR-0011
//! §6). It gets its records when it is found, in a trade that nobody planned. A sell can then be
//! cancelled by an exit and by the excess rule. A buy only by the owner.

use super::super::others::Other;
use super::super::trade::Trades;
use super::super::{Turn, trade};
use super::{Order, Orders};
use intellect_core::contract::{ExposureKey, Holding, OptionSeries};
use intellect_core::enums::Side;
use intellect_core::event::{Event, OrderCreated, TradePlanned};
use intellect_core::id::{IdError, OrderId, TradeId};
use intellect_core::num::Money;
use intellect_core::signal_types::OrderPrice;
use intellect_core::trading_types::{
    AckOutcome, Management, NativeOrderIdentity, OrderContract, OrderPurpose, OrderTerms,
    TimeInForce, WorkingState,
};
use std::num::NonZeroU32;

/// What an import needs to know beside the ids of the order.
struct Found {
    terms: OrderTerms,
    contract: OrderContract,
    /// As of the newest order that the engine has sent there.
    identity: NativeOrderIdentity,
    planned: TradePlanned,
    series: OptionSeries,
}

/// What it reserves: a buy can cost its limit for every contract. A buy without a limit has no such
/// sum, and its contract takes no entry while it can fill. A sell costs nothing.
fn most_it_costs(terms: &OrderTerms, series: &OptionSeries) -> Money {
    let micros = match (terms.side, terms.price) {
        (Side::Buy, OrderPrice::Limit(limit)) => {
            let of_one = i128::from(limit.micros()) * i128::from(series.multiplier.get());
            of_one.saturating_mul(terms.qty.get().into())
        }
        (Side::Buy, OrderPrice::Market) | (Side::Sell, _) => 0,
    };
    Money::from_micros(micros, series.currency)
}

impl Orders {
    /// Gives each of them that works its records. One in a contract that no order here was ever in
    /// stays as it is: nobody knows the version of its series.
    pub(in crate::account) fn import(
        &mut self,
        trades: &mut Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let marked = self.others().filter(|it| it.is_marked);
        let marked: Vec<_> = marked
            .filter_map(|it| Some((it.ids.clone(), self.found(it, trades)?)))
            .collect();
        for (ids, found) in marked {
            let trade_id = TradeId::draw(turn.wiring.ids, turn.ts_ns)?;
            let planned = trade::of_nobody(trade_id, &found.planned);
            turn.record(Some(trade_id), Event::TradePlanned(planned.clone()))?;
            let created = OrderCreated {
                order_id: OrderId::draw(turn.wiring.ids, turn.ts_ns)?,
                trade_id,
                account: turn.account.clone(),
                contract: found.contract.clone(),
                purpose: OrderPurpose::Unknown,
                terms: found.terms,
                identity: NativeOrderIdentity {
                    connection: ids.connection.clone().unwrap_or(found.identity.connection),
                    native_order_id: ids.native_order_id.clone(),
                    client_ref: ids.client_ref.clone(),
                },
                wealth_plan: None,
                reservation: most_it_costs(&found.terms, &found.series),
                without_list: None,
            };
            turn.record(Some(trade_id), Event::OrderCreated(created.clone()))?;
            trades.enter(planned, found.contract.contract_id, found.series);
            let mut order = Order::new(created, turn.ts_ns);
            order.new_ids.clone_from(&ids.host_ids);
            order.acknowledge(AckOutcome::Works(WorkingState::Acked), found.terms, turn)?;
            order.take_what_waited(trades, turn)?;
            self.orders.push(order);
        }
        Ok(())
    }

    fn found(&self, other: &Other, trades: &Trades) -> Option<Found> {
        let named = other.terms.as_ref().filter(|_| other.works())?;
        // Without an id of the venue no later word about it finds it.
        let ids = &other.ids;
        let is_named = !ids.host_ids.is_empty() || ids.native_order_id.is_some();
        let Some(Holding::Contract(contract)) =
            named.contract.holding.as_ref().filter(|_| is_named)
        else {
            return None;
        };
        let mut known = self.orders.iter().rev();
        let last = known.find(|it| it.created().contract.contract_id == *contract)?;
        let created = last.created();
        let share = trades.ledger.get(created.trade_id)?;
        Some(Found {
            terms: OrderTerms {
                side: named.side,
                qty: u32::try_from(named.qty.get())
                    .ok()
                    .and_then(NonZeroU32::new)?,
                price: named.price?,
                time_in_force: TimeInForce::Day,
            },
            contract: created.contract.clone(),
            identity: created.identity.clone(),
            planned: trades.first_plan(created.trade_id)?.clone(),
            series: share.series.clone(),
        })
    }

    /// Whether such an order can still fill in the contract, or its trade holds something that
    /// nobody has taken over.
    pub(in crate::account) fn has_imported(&self, exposure: &ExposureKey, trades: &Trades) -> bool {
        let mut imported = self.orders.iter().filter(|it| it.is_imported());
        imported.any(|order| {
            let chain = trades.chain(order.created().trade_id);
            let share = chain.last().and_then(|id| trades.ledger.get(*id));
            share.is_some_and(|share| {
                let is_open = share.management == Management::Unresolved && share.held() != 0;
                share.id.exposure == *exposure && (is_open || !order.known.is_over())
            })
        })
    }
}

impl Order {
    pub(in crate::account) fn is_imported(&self) -> bool {
        self.known.is_imported()
    }
}
