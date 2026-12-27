//! The bound on the sells (13 §1): together they never fill more than is held.
//!
//! Every new sell asks here for its room, whoever wants it. When the sells that can still fill are
//! above the long all the same, because the owner has sold at the broker or an end was wrong, the
//! excess rule ends those of the engine. Nothing else decides that.

use super::buyback::is_buyback;
use super::ledger::Allocation;
use super::orders::{Order, Orders};
use super::others::Other;
use super::trade::Trades;
use super::{Account, Turn};
use intellect_core::contract::{ContractId, ExposureKey, Holding};
use intellect_core::enums::Side;
use intellect_core::id::{IdError, OrderId, TradeId};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::trading_types::{CancelCause, OrderPurpose, OrderState, ReportedIds};
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

/// What these sells can still fill together. A sell counts from its creation to the evidence of its
/// end, and `Order::open_qty` alone says how much of it.
pub(super) fn executable_sell_qty<'a>(sells: impl Iterator<Item = &'a Order>) -> i64 {
    sells.map(|order| i64::from(order.open_qty())).sum()
}

pub(super) fn is_exit(order: &Order) -> bool {
    matches!(order.created().purpose, OrderPurpose::Exit(_))
}

/// The excess rule (T-FSM-158). It is judged after everything else in a step, in every state, for
/// the share of each trade with a sell and for its contract, and only while the contract trades.
/// `Orders` follows each cancel until the sell is dead.
pub(super) fn end_the_excess(
    orders: &mut Orders,
    trades: &Trades,
    turn: &mut Turn,
) -> Result<(), IdError> {
    let bound = Bound { orders, trades };
    let shares = bound.trades_of(bound.sells()).into_values();
    let shares = shares.filter(|share| turn.ts_ns.0 < share.series.times.last_trade().0);
    let too_many: BTreeSet<OrderId> = shares.flat_map(|share| bound.too_many(share)).collect();
    let mut too_many = too_many.into_iter();
    too_many.try_for_each(|order_id| orders.cancel(order_id, CancelCause::ExcessRule, turn))
}

/// Where the bound on a sell comes from. The trace of the order says so (13 §1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundSource {
    /// The broker names less than the executions. Otherwise the ledger is the bound.
    pub is_broker: bool,
    /// Since the last execution the broker has not said what it holds, so its word does not count.
    pub is_snapshot_stale: bool,
}

impl Account {
    /// For a sell of this account, as things are now. It decides nothing. `None` for a buy and for
    /// an order that is not here.
    pub fn bound_source(&self, order_id: OrderId) -> Option<BoundSource> {
        let order = self.order(order_id)?;
        if order.created().terms.side == Side::Buy {
            return None;
        }
        let bound = self.bound();
        let exposure = &bound.share_of(order)?.id.exposure;
        Some(BoundSource {
            is_broker: bound.sell_bound(exposure) < bound.long(exposure),
            is_snapshot_stale: self.trades.broker_long(exposure).is_none(),
        })
    }
}

/// The account as the bound reads it.
#[derive(Clone, Copy)]
pub(super) struct Bound<'a> {
    pub(super) orders: &'a Orders,
    pub(super) trades: &'a Trades,
}

impl<'a> Bound<'a> {
    /// Every sell of the engine that can still fill.
    pub(super) fn sells(self) -> impl Iterator<Item = &'a Order> {
        self.orders.sells().filter(|order| order.open_qty() > 0)
    }

    /// The sells of this trade that can still fill, with those of the trades that it continues.
    /// When another trade goes on with it, that one has them all.
    pub(super) fn sells_of(self, share: &Allocation) -> impl Iterator<Item = &'a Order> + use<'a> {
        self.every_sell_of(share).filter(|order| order.can_fill())
    }

    /// What the sells of this trade can still fill, without the one that a new one replaces. One of
    /// which nobody knows how large it is can fill all that the trade holds (T-FSM-369).
    fn own_qty(self, share: &Allocation, without: Option<OrderId>) -> i64 {
        let counts = |order: &&Order| Some(order.created().order_id) != without;
        let mut unsized_ones = self.sells_of(share).filter(counts);
        let most = unsized_ones.any(Order::may_be_larger);
        let known = executable_sell_qty(self.sells_of(share).filter(counts));
        known + if most { share.held().max(0) } else { 0 }
    }

    /// The same with those that can fill no more. One that was imported counts against every trade
    /// in its contract but its own, which holds nothing that it could be for (13 §1).
    pub(super) fn every_sell_of(
        self,
        share: &Allocation,
    ) -> impl Iterator<Item = &'a Order> + use<'a> {
        let chain = self.trades.chain(share.id.trade_id);
        let goes_on = chain.last() != Some(&share.id.trade_id);
        let contract = contract_of(&share.id.exposure).cloned();
        let sells = self.orders.sells().filter(move |_| !goes_on);
        sells.filter(move |order| {
            let created = order.created();
            let is_own = chain.contains(&created.trade_id);
            if order.is_imported() {
                !is_own && contract.as_ref() == Some(&created.contract.contract_id)
            } else {
                is_own
            }
        })
    }

    /// The entries of this trade, and of those that it continues, that can still fill.
    pub(super) fn entries_of(
        self,
        share: &Allocation,
    ) -> impl Iterator<Item = &'a Order> + use<'a> {
        let chain = self.trades.chain(share.id.trade_id);
        let entries = self
            .orders
            .all()
            .filter(|order| order.created().purpose == OrderPurpose::Entry && order.open_qty() > 0);
        entries.filter(move |order| chain.contains(&order.created().trade_id))
    }

    /// Every sell of the engine in the contract that can still fill, whichever trade it is of.
    fn sells_on(self, exposure: &'a ExposureKey) -> impl Iterator<Item = &'a Order> {
        let is_in = |order: &&Order| {
            let contract_id = &order.created().contract.contract_id;
            contract_of(exposure) == Some(contract_id)
        };
        self.sells().filter(is_in)
    }

    /// The trades that have these sells now, each once. One that has ended is among them when a
    /// sell of it came back (T-FSM-312). The rules ask for these and never judge every trade:
    /// those that have ended become more with every day.
    pub(super) fn trades_of(
        self,
        sells: impl Iterator<Item = &'a Order>,
    ) -> BTreeMap<TradeId, &'a Allocation> {
        let shares = sells.filter_map(|order| self.share_of(order));
        shares.map(|share| (share.id.trade_id, share)).collect()
    }

    /// The last of the trades that go on with the one of this order.
    pub(super) fn share_of(self, order: &Order) -> Option<&'a Allocation> {
        let trade_id = self.trades.chain(order.created().trade_id).last()?;
        self.trades.ledger.get(*trade_id)
    }

    /// Every order of others that can still sell in the contract, and how much. It counts in full
    /// against each trade in it, because nobody knows for which one it is.
    fn others_on(self, exposure: &'a ExposureKey) -> impl Iterator<Item = (&'a Other, i64)> {
        self.orders.others().filter_map(move |other| {
            let side = other.side_on(contract_of(exposure)?)?;
            let qty = other.open_qty(&exposure.account, &self.trades.ledger);
            (side == Side::Sell && qty > 0).then_some((other, qty))
        })
    }

    /// What the trades hold of the contract together.
    fn held(self, exposure: &ExposureKey) -> i64 {
        self.trades.ledger.held(exposure).unwrap_or(0)
    }

    /// The long by the executions alone.
    fn long(self, exposure: &ExposureKey) -> i64 {
        self.trades.ledger.long(exposure)
    }

    /// How much one more sell of this trade may sell: what the trade holds and what is held of the
    /// contract, each less the sells that can still fill, whichever leaves less. `without` is the
    /// order that the new one replaces. It is zero or less when there is no room.
    pub(super) fn room(
        self,
        share: &'a Allocation,
        purpose: OrderPurpose,
        without: Option<OrderId>,
    ) -> i64 {
        let exposure = &share.id.exposure;
        let counts = |order: &&Order| Some(order.created().order_id) != without;
        let own = self.own_qty(share, without);
        let all = executable_sell_qty(self.sells_on(exposure).filter(counts));
        let others: i64 = self.others_on(exposure).map(|(_, qty)| qty).sum();
        let kept = match purpose {
            OrderPurpose::Protect(_) => self.kept_for_exits(share),
            OrderPurpose::Entry | OrderPurpose::Exit(_) | OrderPurpose::Unknown => 0,
        };
        (share.held() - own).min(self.sell_bound(exposure) - all - kept) - others
    }

    /// What the exits of the other trades in the contract still have to sell, beyond the orders
    /// that they have already. A protective sell leaves them the room for that, also while an exit
    /// has no order.
    fn kept_for_exits(self, share: &'a Allocation) -> i64 {
        let exits = self.sells_on(&share.id.exposure);
        let mut exits = self.trades_of(exits.filter(|order| is_exit(order)));
        let running = self.trades.exits.iter().filter(|(_, exit)| exit.sells_on);
        let running = running.filter_map(|(trade_id, _)| self.trades.ledger.get(*trade_id));
        let running = running.filter(|other| other.id.exposure == share.id.exposure);
        exits.extend(running.map(|other| (other.id.trade_id, other)));
        let others = exits.into_values().filter(|other| other.id != share.id);
        others
            .map(|other| (other.held() - executable_sell_qty(self.sells_of(other))).max(0))
            .sum()
    }

    /// What may be sold of the contract. A position of the broker that was below the long goes on
    /// limiting it (REQ-PRT-017, ADR-0056).
    fn sell_bound(self, exposure: &ExposureKey) -> i64 {
        // Whatever lowers the long lowers a limit as well, so a limit is never above it.
        let limit = self.trades.positions.limit(exposure);
        limit.map_or_else(|| self.long(exposure), |limit| limit.left())
    }

    /// Why a sell of `asked` contracts, or a part of it, does not go out. The rest is as in `room`.
    pub(super) fn no_room(
        self,
        share: &'a Allocation,
        purpose: OrderPurpose,
        asked: u32,
        without: Option<OrderId>,
    ) -> Reason {
        let room = self.room(share, purpose, without);
        let exposure = &share.id.exposure;
        let evidence = [
            (
                "contract",
                EvidenceValue::Text(exposure.holding.to_string()),
            ),
            ("asked_qty", EvidenceValue::Integer(asked.into())),
            ("room_qty", EvidenceValue::Integer(room.max(0))),
            ("sells", self.named(exposure, without)),
        ];
        Reason::new(ReasonCode::SellWouldExceedLong, evidence)
    }

    /// Each sell that can still fill, and how much. One of which nobody knows how large it is can
    /// fill all that its trade holds (T-FSM-369).
    fn named(self, exposure: &'a ExposureKey, without: Option<OrderId>) -> EvidenceValue {
        let contract = contract_of(exposure);
        let own = self.orders.sells().filter(|it| it.can_fill());
        let own = own.filter(move |it| {
            let created = it.created();
            contract == Some(&created.contract.contract_id) && Some(created.order_id) != without
        });
        let own = own.map(|it| {
            let held = || self.share_of(it).map_or(0, |share| share.held().max(0));
            let qty = if it.may_be_larger() {
                held()
            } else {
                it.open_qty().into()
            };
            (in_full(it.created().order_id), qty)
        });
        let others = self.others_on(exposure);
        let others = others.map(|(other, qty)| (other.name(), qty));
        let sells = own.chain(others).map(|(order, qty)| {
            let order = ("order".to_owned(), EvidenceValue::Text(order));
            [order, ("qty".to_owned(), EvidenceValue::Integer(qty))].into()
        });
        EvidenceValue::Items(sells.collect())
    }

    /// Why an order may not have this whole quantity at the venue: the one check before anything
    /// leaves that could fill more than now, whether the order is new or changed (T-FSM-151,
    /// T-FSM-233). It is asked when a change is wanted, and again at the release of every command,
    /// because what is held or shown can have become less since.
    pub(super) fn against(self, order_id: OrderId, qty: NonZeroU32) -> Option<Reason> {
        let order = self.orders.get(order_id)?;
        let asked = qty.get().saturating_sub(order.filled_qty());
        if asked <= order.working_qty() {
            return None;
        }
        let created = order.created();
        let share = self.share_of(order)?;
        let (purpose, without) = (created.purpose, Some(order_id));
        if is_buyback(order) {
            // Too many sells do not hold it back (13 §5c).
            return self.short_of(share, without).err();
        }
        let has_room = created.terms.side == Side::Buy
            || i64::from(asked) <= self.room(share, purpose, without);
        let no_room = || (!has_room).then(|| self.no_room(share, purpose, asked, without));
        self.overlap(&share.id.exposure).or_else(no_room)
    }

    /// Why nothing new goes out on the contract (REQ-PRT-018): the sells were too many and are not
    /// all dead, or an order with the engine's own mark is there that it has no record of. That one
    /// stands in the way whatever becomes of it, until it has a record (ADR-0011).
    pub(super) fn overlap(self, exposure: &'a ExposureKey) -> Option<Reason> {
        let too_many = || {
            let mut shares = self.trades_of(self.sells_on(exposure)).into_values();
            let is_set_apart =
                self.has_too_many_on(exposure) || shares.any(|share| self.is_overlapped(share));
            is_set_apart.then(|| self.sell_overlap(exposure))
        };
        self.without_a_record(exposure).or_else(too_many)
    }

    /// The part of it that no end of a sell takes away.
    pub(super) fn without_a_record(self, exposure: &'a ExposureKey) -> Option<Reason> {
        let contract = contract_of(exposure)?;
        let mut others = self.orders.others();
        let is_there = others.any(|it| it.is_marked && it.side_on(contract).is_some());
        is_there.then(|| self.sell_overlap(exposure))
    }

    /// What is held of the contract, and every sell that can still fill there.
    pub(super) fn sell_overlap(self, exposure: &'a ExposureKey) -> Reason {
        let evidence = [
            (
                "contract",
                EvidenceValue::Text(exposure.holding.to_string()),
            ),
            ("long_qty", EvidenceValue::Integer(self.long(exposure))),
            ("sells", self.named(exposure, None)),
        ];
        Reason::new(ReasonCode::SellOverlap, evidence)
    }

    /// Whether the sells of the trade were too many and are not all dead (T-FSM-158, T-FSM-159).
    pub(super) fn is_overlapped(self, share: &'a Allocation) -> bool {
        let is_ended = |order: &Order| order.wanted_dead_by() == Some(CancelCause::ExcessRule);
        self.has_too_many_on(&share.id.exposure)
            || self.has_too_many(share)
            || self.sells_of(share).any(is_ended)
    }

    /// Without a sell of its own the trade has none too many: those of others only take its room.
    fn has_too_many(self, share: &'a Allocation) -> bool {
        let own = self.own_qty(share, None);
        own > 0 && own + self.beside(&share.id.exposure, false) > share.held()
    }

    fn has_too_many_on(self, exposure: &'a ExposureKey) -> bool {
        let others = self.beside(exposure, true);
        executable_sell_qty(self.sells_on(exposure)) + others > self.held(exposure)
    }

    /// The sells that have to go because of this trade or its contract.
    fn too_many(self, share: &'a Allocation) -> Vec<OrderId> {
        let exposure = &share.id.exposure;
        let mut all = Vec::new();
        // Nobody doubts what the one that stays is. So all of the others counts beside it, and all
        // that was sold is gone.
        let others: i64 = self.others_on(exposure).map(|(_, qty)| qty).sum();
        if self.has_too_many(share) {
            let within = share.held() - others;
            all.extend(without_the_oldest(self.sells_of(share), within));
        }
        if self.has_too_many_on(exposure) {
            let within = self.long(exposure) - others;
            all.extend(without_the_oldest(self.sells_on(exposure), within));
        }
        all
    }

    /// What sells beside the orders of the engine, as the excess rule counts it: what the orders of
    /// others can still sell, and with `and_sales` what was sold and is of nobody.
    ///
    /// Any of that can be an order of the engine whose name or whose fate nobody knows. Then both
    /// count once until the venue has said which it is, so that no good sell is ended on a doubt.
    fn beside(self, exposure: &'a ExposureKey, and_sales: bool) -> i64 {
        let others = self.others_on(exposure);
        let others = others.map(|(other, qty)| (&other.ids, qty));
        let sales = self.trades.ledger.sales_of_nobody(exposure);
        let sales = sales.filter(|_| and_sales);
        let sales = sales.map(|(it, qty)| (&it.ids, qty));
        let all: Vec<_> = others.chain(sales).collect();
        let can_be = |order: &Order, (ids, _): &(&ReportedIds, i64)| order.may_be(ids);
        let unsure = self.sells_on(exposure);
        let unsure =
            executable_sell_qty(unsure.filter(|order| all.iter().any(|it| can_be(order, it))));
        let (perhaps, surely): (Vec<_>, Vec<_>) = all
            .iter()
            .partition(|it| self.sells_on(exposure).any(|order| can_be(order, it)));
        let sum = |some: Vec<&(_, i64)>| some.into_iter().map(|(_, qty)| qty).sum::<i64>();
        sum(surely) + (sum(perhaps) - unsure).max(0)
    }
}

pub(super) const fn contract_of(exposure: &ExposureKey) -> Option<&ContractId> {
    match &exposure.holding {
        Holding::Contract(contract) => Some(contract),
        Holding::DeliveredStock(_) => None,
    }
}

/// Which of these sells go. The oldest one that works may stay when it is within what is left of
/// the long and no exit runs. One that came back after its end is being ended already, so it never
/// does.
fn without_the_oldest<'a>(
    sells: impl Iterator<Item = &'a Order>,
    within: i64,
) -> impl Iterator<Item = OrderId> {
    let sells: Vec<&Order> = sells.collect();
    let runs_exit = sells.iter().any(|order| is_exit(order));
    let oldest = sells.iter().find(|order| works_on(order));
    let stays = oldest.filter(|order| !runs_exit && i64::from(order.open_qty()) <= within);
    let stays = stays.map(|order| order.created().order_id);
    // One that has ended takes no cancel. It can still bring a late fill, so it counts.
    let others = sells.into_iter().filter(|order| !order.has_ended());
    let others = others.map(|order| order.created().order_id);
    others.filter(move |order_id| Some(*order_id) != stays)
}

/// Whether the venue has acknowledged the order and nobody ends it.
fn works_on(order: &Order) -> bool {
    let is_acked = matches!(
        order.state(),
        OrderState::Acked | OrderState::Partial | OrderState::ReplacePending
    );
    is_acked && !order.is_being_ended()
}

/// The id as every other text of the engine has it.
pub(super) fn in_full(id: OrderId) -> String {
    let id = u128::from_be_bytes(*id.as_bytes());
    let part = |shift: u32, digits: u32| id >> shift & ((1 << (4 * digits)) - 1);
    let (time, more, version) = (part(96, 8), part(80, 4), part(64, 4));
    let (variant, node) = (part(48, 4), part(0, 12));
    format!("{time:08x}-{more:04x}-{version:04x}-{variant:04x}-{node:012x}")
}
