//! What the owner orders about a position (13 §5c): the two exits of the owner's own, the policy, and
//! what the cancel or the change of one order means for the exit that it belongs to.
//!
//! Nothing is sold here. The stop ladder takes the order over, ends every other sell first and
//! creates it then.

use super::buyback::is_buyback;
use super::ladder::{Exit, is_closed, is_the_owners};
use super::ledger::Allocation;
use super::protection::{is_protected, no_target, own_target, target_in, unknown};
use super::shield::kind_in;
use super::{Account, Closed, Refusal, Turn};
use intellect_core::calendar::SessionDate;
use intellect_core::enums::{Shield, Side};
use intellect_core::event::Event;
use intellect_core::id::{IdError, OrderId, TradeId};
use intellect_core::num::{Pct, Px};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::UnderlyingId;
use intellect_core::signal_types::OrderPrice;
use intellect_core::time::TsNs;
use intellect_core::trading_types::{CancelCause, Management, OrderMark, OrderPurpose, OrderState};

/// The price of the owner's own limit exit.
#[derive(Clone, Copy, Debug)]
pub enum LimitAt {
    Price(Px),
    /// So much above the mean cost of what is open, or below it.
    Percent(Pct),
}

/// Who manages a position from now on.
#[derive(Clone, Copy, Debug)]
pub enum Policy {
    /// With the shield and the target that the trade was made with. A trade that the owner has
    /// opened gets the Day Shield (13 §4).
    SystemManaged,
    ProtectionOnly,
    UserManaged {
        /// Whether a target sell stays: TRG.
        with_target: bool,
    },
}

/// Why the owner cannot sell it now: its session is closed.
fn not_open(share: &Allocation, closed: Option<Closed>) -> Option<Refusal> {
    let next_step = "Order the exit again when it opens.";
    closed.map(|closed| Refusal::Because(closed.reason(share.series.underlying, next_step)))
}

impl Account {
    /// `positions.limit_exit`: one order for all that is open.
    pub(super) fn limit_exit(
        &mut self,
        trade_id: TradeId,
        at: LimitAt,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let (share, exit) = match self.owners_exit(trade_id, turn) {
            Ok(exit) => exit,
            Err(refusal) => {
                turn.step.refused = Some(refusal);
                return Ok(());
            }
        };
        if share.held() < 0 {
            return self.buys_back(trade_id, at, turn);
        }
        let is_there = self.ladder.exit(trade_id).is_some_and(Exit::is_the_owners);
        if is_there || share.held() == 0 {
            turn.refuse(self.exceeds(share, share.held(), OrderMark::OwnerLimitExit));
            return Ok(());
        }
        let contract = share.id.exposure.holding.to_string();
        match price_of(share, at, Side::Sell).ok_or_else(|| unknown(contract, "no_limit")) {
            Ok(price) => (self.ladder).takes_the_limit(trade_id, exit, price, &mut self.trades),
            Err(reason) => turn.refuse(reason),
        }
        Ok(())
    }

    /// `positions.flatten`: everything that is open goes through the ladder. While nothing is open
    /// and the entry can still fill, it waits for that. It only sells, so it closes no short.
    pub(super) fn flatten(&mut self, trade_id: TradeId, is_confirmed: bool, turn: &mut Turn) {
        match self.owners_exit(trade_id, turn) {
            Ok((share, _)) if share.held() < 0 => {
                turn.refuse(self.exceeds(share, share.held(), OrderMark::OwnerFlatten));
            }
            Ok((share, exit)) => {
                // It is the owner's word about what the broker has not named now. One that nothing
                // asked for would sell after a link that is lost later, whatever was sold meanwhile.
                let is_confirmed =
                    is_confirmed && self.trades.lacks_the_position(&share.id.exposure);
                (self.ladder).flattens(trade_id, exit, is_confirmed, &mut self.trades);
            }
            Err(refusal) => turn.step.refused = Some(refusal),
        }
    }

    /// What a flatten of all at that time has left out, each with its refusal. A refusal has no
    /// record, so after a restart it is worked out from what each trade held then.
    pub fn left_out_at(
        &self,
        at: TsNs,
        session: &dyn Fn(UnderlyingId, TsNs) -> Result<SessionDate, Closed>,
    ) -> Vec<(TradeId, Refusal)> {
        let held = self.trades.ledger.all().map(|it| (it, it.held_at(at)));
        let refused = held
            .filter(|(_, held)| *held != 0)
            .filter_map(|(share, held)| {
                let trade_id = share.id.trade_id;
                let is_over = at.0 >= share.series.times.last_trade().0;
                let refusal = not_open(share, session(share.series.underlying, at).err())
                    .or_else(|| is_over.then_some(Refusal::NoTrade(trade_id)))
                    .or_else(|| {
                        let is_short = held < 0;
                        is_short.then(|| {
                            Refusal::Because(self.exceeds(share, held, OrderMark::OwnerFlatten))
                        })
                    });
                Some((trade_id, refusal?))
            });
        refused.collect()
    }

    /// Each order that a cancel of all at that time has left out, with the refusal that
    /// `orders.cancel` gave for it. The refusal has no record, so after a restart it is worked out
    /// from what each order was then: one that had ended beside its watch takes no cancel.
    pub fn not_cancelled_at(&self, at: TsNs) -> impl Iterator<Item = (OrderId, Refusal)> + '_ {
        let refused = self
            .orders
            .all()
            .filter(move |it| it.had_ended_beside_its_watch(at));
        let refused = refused.map(|order| order.created().order_id);
        refused.map(|order_id| (order_id, Refusal::NoOpenOrder(order_id)))
    }
    /// An exit for this trade, when the owner can order one now.
    fn owners_exit(&self, trade_id: TradeId, turn: &Turn) -> Result<(&Allocation, Exit), Refusal> {
        let share = self.trades.ledger.get(trade_id);
        let share = share.filter(|share| !share.is_over());
        let exit = Exit::new(trade_id, &self.orders, &self.trades, turn);
        let (share, exit) = share.zip(exit).ok_or(Refusal::NoTrade(trade_id))?;
        let closed = (turn.wiring.session)(share.series.underlying, turn.ts_ns).err();
        if let Some(refusal) = not_open(share, closed) {
            return Err(refusal);
        }
        let has_more = || self.bound().entries_of(share).next().is_some();
        if is_closed(share, turn) || share.held() == 0 && !has_more() {
            Err(Refusal::NoTrade(trade_id))
        } else {
            Ok((share, exit))
        }
    }

    fn exceeds(&self, share: &Allocation, held: i64, mark: OrderMark) -> Reason {
        let asked = u32::try_from(held.unsigned_abs()).unwrap_or(u32::MAX);
        let purpose = OrderPurpose::Exit(mark);
        self.bound().no_room(share, purpose, asked, None)
    }

    /// `positions.set_policy`.
    pub(super) fn set_policy(
        &mut self,
        trade_id: TradeId,
        policy: Policy,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let share = self.trades.ledger.get(trade_id);
        let share = share.filter(|share| !share.is_over());
        let Some((share, plan)) = share.zip(self.trades.first_plan(trade_id)) else {
            turn.step.refused = Some(Refusal::NoTrade(trade_id));
            return Ok(());
        };
        let shield = kind_in(&plan.management).unwrap_or(Shield::Day);
        let planned = target_in(&plan.management);
        let management = match policy {
            Policy::SystemManaged => Management::SystemManaged {
                shield,
                target_pct: planned,
            },
            Policy::ProtectionOnly => Management::ProtectionOnly {
                shield,
                target_pct: planned,
            },
            Policy::UserManaged { with_target } => {
                // The target of now, wherever a rule has moved it.
                let moved = self.trades.moved.get(&trade_id).map(|moved| moved.pct);
                let target = moved.or(own_target(share)).or(planned);
                if with_target && target.is_none() {
                    turn.refuse(no_target(share.id.exposure.holding.to_string()));
                    return Ok(());
                }
                Management::UserManaged {
                    target_pct: target.filter(|_| with_target),
                }
            }
        };
        self.is_managed_by(trade_id, management, turn)
    }

    /// The record of the policy comes before the cancels that follow from it.
    fn is_managed_by(
        &mut self,
        trade_id: TradeId,
        management: Management,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let Some(share) = self.trades.ledger.get_mut(trade_id) else {
            return Ok(());
        };
        if share.management != management {
            let changed = share.is_managed_by(management);
            (self.trades.owner_targets).is_managed_by(trade_id, &management);
            turn.record(Some(trade_id), Event::AllocationChanged(changed))?;
        }
        if let Management::UserManaged { target_pct } = management {
            self.trades.moved.remove(&trade_id);
            self.takes_over(trade_id, target_pct, turn)?;
        }
        Ok(())
    }

    /// Ends what the engine sells for itself. The owner's own order goes on when it can still fill
    /// (T-FSM-270, T-FSM-296, T-FSM-302).
    fn takes_over(
        &mut self,
        trade_id: TradeId,
        target_pct: Option<Pct>,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let Some(share) = self.trades.ledger.get(trade_id) else {
            return Ok(());
        };
        let has_target = is_protected(&share.management);
        let (mut own, mut ends) = (None, Vec::new());
        for order in self.bound().sells_of(share) {
            let created = order.created();
            match created.purpose {
                purpose if is_the_owners(purpose) => own = Some(created.order_id),
                OrderPurpose::Protect(_) if has_target => {}
                OrderPurpose::Unknown => {}
                _ if order.has_ended() => {}
                _ => ends.push(created.order_id),
            }
        }
        for order_id in ends {
            let cause = CancelCause::OwnerTakesOver { target_pct };
            self.orders.cancel(order_id, cause, turn)?;
        }
        if let Some(order_id) = own {
            (self.orders).no_longer_wanted(order_id, CancelCause::StopLadder, turn);
        }
        let own = own.and_then(|order_id| self.orders.get(order_id));
        let own = own.and_then(|order| {
            let can_end = order.state() == OrderState::CancelPending;
            let OrderPrice::Limit(price) = order.asked_terms().price else {
                return None;
            };
            Some((order.created().order_id, price, can_end))
        });
        (self.ladder).is_taken_over(trade_id, own, &mut self.trades);
        Ok(())
    }

    /// `orders.cancel`. To cancel a sell that the engine placed for itself is to take the position
    /// over: anything else would have it placed again at once (13 §5c, point 7).
    pub(super) fn owner_cancels(
        &mut self,
        order_id: OrderId,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let order = self.orders.get(order_id).filter(|it| !it.has_ended());
        let of_an_exit = order.filter(|order| {
            let purpose = order.created().purpose;
            !matches!(purpose, OrderPurpose::Entry | OrderPurpose::Unknown)
        });
        let Some(order) = of_an_exit else {
            return self.orders.cancel(order_id, CancelCause::Owner, turn);
        };
        let created = order.created();
        let trade_id = self.trades.chain(created.trade_id).last().copied();
        let trade_id = trade_id.unwrap_or(created.trade_id);
        if is_the_owners(created.purpose) {
            if let OrderPrice::Limit(price) = order.asked_terms().price {
                let own = (order_id, price);
                (self.ladder).withdraws_the_next(trade_id, own, &mut self.trades);
            }
            return self.orders.cancel(order_id, CancelCause::Owner, turn);
        }
        let management = Management::UserManaged { target_pct: None };
        self.is_managed_by(trade_id, management, turn)
    }

    /// The part of `orders.modify` that is about an order of an exit, or one that was imported.
    /// Gives whether it was. The
    /// owner's own order can have ended: while the next one waits, the newest price is the one that
    /// is sent (08, "Events that change no step").
    pub(super) fn owner_changes(
        &mut self,
        order_id: OrderId,
        price: OrderPrice,
        turn: &mut Turn,
    ) -> bool {
        let Some(order) = self.orders.get(order_id) else {
            return false;
        };
        let created = order.created();
        if order.is_imported() && !order.has_ended() {
            // It can only be cancelled (13 §1).
            let exposure = self.exposure_of(order_id);
            let reason = exposure.and_then(|exposure| self.set_apart(&exposure));
            turn.step.refused = reason.map(Refusal::Because);
            return true;
        }
        if !matches!(created.purpose, OrderPurpose::Exit(_)) {
            return false;
        }
        if is_buyback(order) {
            // A new price is a cancel, and then a new buy with the same checks.
            let share = self.bound().share_of(order).filter(|_| !order.has_ended());
            let refused = share.and_then(|share| self.bound().short_of(share, None).err());
            turn.step.refused = refused.map(Refusal::Because);
            return turn.step.refused.is_some();
        }
        let (purpose, contract) = (created.purpose, created.contract.contract_id.to_string());
        let trade_id = self.trades.chain(created.trade_id).last().copied();
        let share = trade_id.and_then(|trade_id| self.trades.ledger.get(trade_id));
        let asked = match price {
            OrderPrice::Limit(limit) => {
                share.and_then(|share| price_of(share, LimitAt::Price(limit), Side::Sell))
            }
            OrderPrice::Market => None,
        };
        let exit = trade_id.and_then(|trade_id| self.ladder.running(trade_id));
        let exit = exit.filter(|exit| is_the_owners(purpose) && exit.is_the_owners());
        if order.has_ended() && !exit.as_ref().is_some_and(|it| it.waits_for_the_owners()) {
            return false;
        }
        match exit.zip(asked) {
            Some((exit, price)) if exit.own_price() == Some(price) => {
                turn.step.refused = Some(Refusal::NothingToChange(order_id));
            }
            // It counts as ordered now, and the one before it ends first (T-FSM-314).
            Some((exit, price)) => exit.waits_with(price),
            None => {
                let contract = EvidenceValue::Text(contract);
                let code = ReasonCode::OrderOfRunningExit;
                turn.refuse(Reason::new(code, [("contract", contract)]));
            }
        }
        true
    }
}

/// The price on a step of the contract, and never worse than what the owner asked for. `None` when
/// the owner names a part of a cost that nobody knows, and for a price that is not above zero.
pub(super) fn price_of(share: &Allocation, at: LimitAt, side: Side) -> Option<Px> {
    let exact = match at {
        LimitAt::Price(price) => price,
        LimitAt::Percent(pct) => super::protection::above(share.avg_cost()?, pct)?,
    };
    let is_above_zero = |price: &Px| price.micros() > 0;
    let exact = Some(exact).filter(is_above_zero)?;
    let grid = &share.series.tick_grid;
    match side {
        Side::Sell => grid.up(exact),
        Side::Buy => grid.down(exact).filter(is_above_zero),
    }
}
