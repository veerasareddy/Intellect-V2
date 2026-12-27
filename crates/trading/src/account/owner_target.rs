//! The price that the owner gives a target (13 §5c, point 8). It is a newer version of what the
//! protection wants, and not a word about one order. So it stays when the venue refuses the change or
//! ends the order, when the entry fills further, and after a restart. It ends when somebody decides
//! something newer about the target: a rule of a shield that moves it, or the owner with another
//! policy.

use super::ladder::is_the_owners;
use super::orders::Order;
use super::protection::is_protected;
use super::{Account, Refusal, Turn};
use intellect_core::event::Event;
use intellect_core::id::{OrderId, TradeId};
use intellect_core::num::Px;
use intellect_core::signal_types::OrderPrice;
use intellect_core::trading_types::{Management, OrderMark, OrderPurpose};
use std::collections::BTreeMap;

/// The targets that the owner has set, each on a step of its contract.
#[derive(Debug, Default)]
#[cfg_attr(test, derive(Clone, PartialEq))]
pub(super) struct OwnerTargets(BTreeMap<TradeId, Px>);

impl OwnerTargets {
    pub(super) fn of(&self, trade_id: TradeId) -> Option<Px> {
        self.0.get(&trade_id).copied()
    }

    /// Something newer says where the target is, or that there is none.
    pub(super) fn ends(&mut self, trade_id: TradeId) {
        self.0.remove(&trade_id);
    }

    /// The owner says who manages the trade. Only an owner who goes on with a target keeps its
    /// price: the engine has a target of its own again.
    pub(super) fn is_managed_by(&mut self, trade_id: TradeId, management: &Management) {
        let keeps =
            matches!(management, Management::UserManaged { target_pct } if target_pct.is_some());
        if !keeps {
            self.ends(trade_id);
        }
    }

    /// Takes over a record of the journal. That a shield has moved a target the shields say.
    pub(super) fn replay(&mut self, event: &Event) {
        match event {
            Event::ProtectionChanged(said) => {
                let trade_id = said.allocation.trade_id;
                match said.desired {
                    Some(it) if it.mark == OrderMark::OwnerModify => {
                        self.0.insert(trade_id, it.price);
                    }
                    Some(_) => self.ends(trade_id),
                    // While an exit runs no target is wanted, and the price of the owner stays.
                    None => {}
                }
            }
            Event::AllocationChanged(changed) if changed.execution.is_none() => {
                self.is_managed_by(changed.allocation.trade_id, &changed.management);
            }
            _ => {}
        }
    }
}

impl Account {
    /// The part of `orders.modify` that is about a target. Gives whether it was. Only the price
    /// counts: a target is always for all that has to be covered. How the sell gets the price the
    /// protection decides in the same step (13 §3).
    pub(super) fn owner_moves_target(
        &mut self,
        order_id: OrderId,
        price: OrderPrice,
        turn: &mut Turn,
    ) -> bool {
        let order = self.orders.get(order_id).filter(|it| !it.has_ended());
        let is_target = |it: &&Order| matches!(it.created().purpose, OrderPurpose::Protect(_));
        let Some(order) = order.filter(is_target) else {
            return false;
        };
        turn.step.refused = match self.target_that_moves(order, price) {
            Err(refusal) => Some(refusal),
            Ok((trade_id, price)) => {
                self.trades.owner_targets.0.insert(trade_id, price);
                None
            }
        };
        true
    }

    fn target_that_moves(
        &self,
        order: &Order,
        price: OrderPrice,
    ) -> Result<(TradeId, Px), Refusal> {
        let order_id = order.created().order_id;
        let not_now = || Refusal::NotNow(order_id);
        let share = self.bound().share_of(order).ok_or_else(not_now)?;
        let trade_id = share.id.trade_id;
        let mut sells = self.bound().sells_of(share);
        let is_leaving = self.trades.exits.contains_key(&trade_id)
            || sells.any(|it| is_the_owners(it.created().purpose));
        let is_wanted = is_protected(&share.management) && share.held() > 0 && !is_leaving;
        if !is_wanted || self.trades.is_cut_off() || !order.takes_a_change() {
            return Err(not_now());
        }
        let OrderPrice::Limit(asked) = price else {
            return Err(not_now());
        };
        // Never worse than what the owner asked for (ADR-0057).
        let asked = share.series.tick_grid.up(asked.max(Px::from_micros(1)));
        let asked = asked.ok_or_else(not_now)?;
        let is_there = order.asked_terms().price == OrderPrice::Limit(asked)
            && self.trades.owner_targets.of(trade_id) == Some(asked);
        if is_there {
            return Err(Refusal::NothingToChange(order_id));
        }
        Ok((trade_id, asked))
    }
}
