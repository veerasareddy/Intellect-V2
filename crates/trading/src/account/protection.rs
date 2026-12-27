//! What protects each trade (08 §Protection, 13 §1 to §3).
//!
//! Protection is a state that is wanted, and never an answer to one event: after every input the
//! same function reads what the trade holds and what its sells can still fill, and says what is
//! missing. Nothing else places, changes or ends a protective sell. It asks `Orders` for each order
//! and each cancel, and sends nothing itself.

use super::ladder::{is_closed, is_the_owners};
use super::ledger::Allocation;
use super::orders::{NewOrder, Order, Orders};
use super::protection_change::{self, Lost, Tries};
use super::sell_bound::{Bound, executable_sell_qty};
use super::trade::Trades;
use super::{Account, Closed, Refusal, Turn};
use intellect_core::config::SettingValue;
use intellect_core::contract::AllocationId;
use intellect_core::enums::Side;
use intellect_core::event::{Event, ProtectionChanged, Record};
use intellect_core::id::{IdError, OrderId, TradeId};
use intellect_core::num::{Money, Pct, Px};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::signal_types::{Adjustment, OrderPrice};
use intellect_core::trading_types::{
    CancelCause, DesiredTarget, Management, OrderMark, OrderPurpose, OrderState, OrderTerms,
    ProtectionState, StandingExits, TimeInForce,
};
use std::collections::BTreeMap;
use std::mem;
use std::num::NonZeroU32;

/// What a protective sell is for, until a shield moves its price. The room is the same for each.
const FOR_FILLS: OrderPurpose = OrderPurpose::Protect(OrderMark::FillProtection);

#[derive(Debug, Default)]
#[cfg_attr(test, derive(Clone))]
pub(super) struct Protection {
    guards: BTreeMap<TradeId, Guard>,
}

impl Account {
    /// Whether each trade is protected, or is known not to be and why (T-FSM-081).
    pub fn is_swept(&self) -> bool {
        self.protection
            .guards
            .values()
            .all(|guard| match &guard.state {
                ProtectionState::Obligated { waits_for } | ProtectionState::Gap { waits_for } => {
                    waits_for.is_some()
                }
                ProtectionState::Placing | ProtectionState::Replacing => false,
                _ => true,
            })
    }
}

/// What protects one trade.
#[derive(Debug)]
#[cfg_attr(test, derive(Clone))]
struct Guard {
    state: ProtectionState,
    /// The last record of it, without its adjustments.
    said: ProtectionChanged,
    /// What the last record before the start named as too many. It stands until the venue has sent
    /// its list: before that nobody knows what became of the orders of others (10 §2).
    from_before: Option<Reason>,
    /// The adjustments that the records of the trade have.
    adjusted: Vec<Adjustment>,
    /// The protective order that could still fill after the last step.
    order: Option<OrderId>,
    /// What has failed of what is wanted now, or was wanted last.
    tries: Option<Tries>,
}

enum Act {
    Place(NewOrder),
    /// The order gets the terms of the new one, for what is left of it.
    Change(OrderId, NewOrder),
    /// A sell that is left over goes.
    End(OrderId),
    /// It was to go, and is what is wanted again before its cancel has left.
    Keep(OrderId),
}

/// What an order that can still fill does for the protection.
pub(super) enum Stage {
    Created,
    Submitting,
    /// The venue has it.
    Works,
    /// Nobody knows what became of it. This names what is missing (13 §3).
    Lost(&'static str),
}

pub(super) const fn stage_of(state: &OrderState) -> Stage {
    match state {
        OrderState::Created => Stage::Created,
        OrderState::Submitting => Stage::Submitting,
        OrderState::Acked
        | OrderState::Partial
        | OrderState::CancelPending
        | OrderState::ReplacePending => Stage::Works,
        OrderState::Unknown(_) | OrderState::UnknownOwnerAcknowledged => {
            Stage::Lost("order_unknown")
        }
        // One that has ended can fill only while it is watched.
        OrderState::OffPlatformResolved
        | OrderState::NotSent
        | OrderState::Filled
        | OrderState::Cancelled
        | OrderState::Rejected(_)
        | OrderState::Expired
        | OrderState::NotAccepted => Stage::Lost("late_fill_watch"),
    }
}

impl Protection {
    /// Takes over a record of the journal, in the order of the journal. It says only what is said
    /// already: after a restart the state itself begins anew, and the questions of the restart
    /// settle which sells can still fill (T-FSM-272).
    pub(super) fn replay(&mut self, record: &Record) {
        if let Event::ProtectionChanged(changed) = &record.event {
            let guard = self.guard(&changed.allocation);
            guard.from_before.clone_from(&changed.overlap);
            guard.has_said(changed.clone());
        }
    }

    /// The trades to judge in this step, the oldest first. One that has ended is left out when none
    /// of its sells can fill and its last record names nothing more: such trades become more with
    /// every day.
    pub(super) fn judged<'a>(&self, orders: &Orders, trades: &'a Trades) -> Vec<&'a Allocation> {
        let bound = Bound { orders, trades };
        let selling = bound.trades_of(bound.sells());
        let is_judged = |share: &&Allocation| {
            let id = share.id.trade_id;
            let guard = self.guards.get(&id);
            let is_at_rest = guard.is_none_or(|guard| says_nothing(&guard.said));
            !(share.is_over() && is_at_rest) || selling.contains_key(&id)
        };
        trades.ledger.all().filter(is_judged).collect()
    }

    /// Does for each of these trades what it lacks now, whatever has made it so.
    pub(super) fn follow(
        &mut self,
        judged: &[&Allocation],
        orders: &mut Orders,
        trades: &Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        judged.iter().try_for_each(|share| {
            let guard = self.guard(&share.id);
            guard.follow(share, orders, trades, turn)
        })
    }

    /// Records what has changed, when everything that this step does to the sells is done.
    pub(super) fn tell(
        &mut self,
        judged: &[&Allocation],
        orders: &Orders,
        trades: &Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        judged.iter().try_for_each(|share| {
            let guard = self.guard(&share.id);
            guard.tell(share, orders, trades, turn)
        })
    }

    /// The shares whose last record says that a flatten of the owner stands.
    pub(super) fn flattening(&self) -> impl Iterator<Item = &AllocationId> {
        let said = self.guards.values().map(|guard| &guard.said);
        said.filter(|said| said.exits.flatten)
            .map(|said| &said.allocation)
    }

    fn guard(&mut self, id: &AllocationId) -> &mut Guard {
        let guard = self.guards.entry(id.trade_id);
        guard.or_insert_with(|| Guard::new(id.clone()))
    }
}

fn says_nothing(changed: &ProtectionChanged) -> bool {
    changed.state == ProtectionState::None && changed.overlap.is_none()
}

impl Guard {
    const fn new(allocation: AllocationId) -> Self {
        Self {
            state: ProtectionState::None,
            said: ProtectionChanged {
                allocation,
                state: ProtectionState::None,
                required_qty: 0,
                working_qty: 0,
                executable_sell_qty: 0,
                desired: None,
                exits: StandingExits {
                    stop: None,
                    flatten: false,
                    limit_exit: None,
                },
                adjustments: Vec::new(),
                overlap: None,
            },
            from_before: None,
            adjusted: Vec::new(),
            order: None,
            tries: None,
        }
    }

    fn has_said(&mut self, mut changed: ProtectionChanged) {
        self.adjusted.append(&mut changed.adjustments);
        self.said = changed;
    }

    fn follow(
        &mut self,
        share: &Allocation,
        orders: &mut Orders,
        trades: &Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let refused_now = self.judge_the_end(share, orders, turn);
        let view = View {
            share,
            orders,
            trades,
            turn,
        };
        let (state, act) = self.decide(&view, refused_now);
        let act = match state {
            // The exit clears it.
            ProtectionState::ExitMode => act,
            _ => act.or_else(|| view.left_over().map(Act::End)),
        };
        if matches!(state, ProtectionState::None | ProtectionState::ExitMode) {
            // What is wanted after that is wanted anew (T-FSM-257, T-FSM-268).
            self.tries = None;
        }
        self.state = state;
        match act {
            Some(Act::Change(order_id, new)) => {
                protection_change::change(order_id, &new, orders, turn)?;
            }
            Some(Act::End(order_id)) => {
                orders.cancel(order_id, CancelCause::Replacement, turn)?;
            }
            Some(Act::Keep(order_id)) => {
                orders.no_longer_wanted(order_id, CancelCause::Replacement, turn);
            }
            Some(Act::Place(new)) => self.place(new, orders, turn)?,
            None => {}
        }
        Ok(())
    }

    fn tell(
        &mut self,
        share: &Allocation,
        orders: &Orders,
        trades: &Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let view = View {
            share,
            orders,
            trades,
            turn,
        };
        self.order = view.cover().map(|order| order.created().order_id);
        let mut changed = view.said(self);
        let adjusted = &self.adjusted;
        changed.adjustments.retain(|it| !adjusted.contains(it));
        // While nothing is required, the records of the orders say all there is.
        if changed != self.said && !(says_nothing(&self.said) && says_nothing(&changed)) {
            self.has_said(changed.clone());
            let trade_id = Some(share.id.trade_id);
            turn.record(trade_id, Event::ProtectionChanged(changed))?;
        }
        Ok(())
    }

    /// Reads how the protective order has ended, if it has. Gives the reason when the re-check waits
    /// for the venue: then nothing is decided again in this step (T-FSM-045).
    fn judge_the_end(
        &mut self,
        share: &Allocation,
        orders: &Orders,
        turn: &Turn,
    ) -> Option<Reason> {
        let order = orders.get(self.order?)?;
        let session = |at| (turn.wiring.session)(share.series.underlying, at).ok();
        // A day order ends with its session, also when the engine hears of it later (T-FSM-267).
        let is_its_time = session(order.created_at()) != session(turn.ts_ns);
        let is_lost = match order.state() {
            OrderState::Rejected(_) | OrderState::Expired => true,
            // Some venues call the end of a day order a cancel.
            OrderState::Cancelled => is_its_time,
            _ => false,
        };
        if is_lost {
            self.state = ProtectionState::Obligated { waits_for: None };
        }
        match protection_change::how_lost(order, is_its_time, turn)? {
            Lost::Awaits(reason) => Some(reason),
            Lost::Failed(failure, reason) => {
                let tries = Tries::after(self.tries.take(), order, (failure, reason), turn);
                if !tries.go_at_once() {
                    self.state = ProtectionState::Obligated { waits_for: None };
                }
                self.tries = Some(tries);
                None
            }
        }
    }

    /// The one place that decides about a protective sell: what the state is now, and what is to be
    /// done. It reads and changes nothing.
    fn decide(&self, view: &View, refused_now: Option<Reason>) -> (ProtectionState, Option<Act>) {
        if !view.trades_still() {
            return (ProtectionState::None, None);
        }
        // An exit that is decided stands also while no order of it can fill (13 §5c). Of a sell
        // that is left from before a start only the owner's own is an exit (T-FSM-272).
        let is_owners = |order: &Order| is_the_owners(order.created().purpose);
        if view.exits().is_some() || view.sells().any(is_owners) {
            return (ProtectionState::ExitMode, None);
        }
        if view.overlap(self).is_some() {
            return (ProtectionState::OverlapDetected, None);
        }
        // A sell that can still fill after the position is gone is above it (T-FSM-266).
        let Some(required) = NonZeroU32::new(view.required()) else {
            return (ProtectionState::None, None);
        };
        let cover = view.cover();
        let next = match refused_now {
            Some(reason) => Err(awaited(reason, view.contract())),
            None => self.next_order(required, cover, view),
        };
        let Some(cover) = cover else {
            return match next {
                Ok(new) => (self.lacks(None), Some(Act::Place(new))),
                Err(reason) => {
                    let given_up = self.given_up(required, view);
                    (given_up.unwrap_or_else(|| self.lacks(Some(reason))), None)
                }
            };
        };
        match stage_of(&cover.state()) {
            Stage::Created => (self.lacks(None), None),
            Stage::Submitting => (ProtectionState::Placing, None),
            Stage::Works => self.with_cover(cover, required, next, view),
            Stage::Lost(missing) => {
                let waits_for = Some(view.unknown(missing));
                (ProtectionState::Obligated { waits_for }, None)
            }
        }
    }

    /// The same while an order of it works at the venue.
    fn with_cover(
        &self,
        cover: &Order,
        required: NonZeroU32,
        next: Result<NewOrder, Reason>,
        view: &View,
    ) -> (ProtectionState, Option<Act>) {
        let is_replaced = cover.wanted_dead_by() == Some(CancelCause::Replacement);
        if is_replaced && cover.state() == OrderState::CancelPending {
            return (ProtectionState::Replacing, None);
        }
        let (required, working) = (required.get(), cover.working_qty());
        let is_worth_it = |new: &NewOrder| {
            let qty = new.terms.qty.get();
            let is_other = cover.terms().price != new.terms.price;
            // Less than before is no gain, whatever its price.
            qty > working || is_other && qty == working
        };
        let is_better = next.as_ref().is_ok_and(is_worth_it);
        let is_right_again = is_replaced && next.is_ok() && !is_better;
        let waits_for_a_change = cover.waits_for_a_change();
        let is_changing = cover.is_being_ended() && !is_right_again || waits_for_a_change;
        let order_id = cover.created().order_id;
        let act = if is_right_again {
            Some(Act::Keep(order_id))
        } else {
            let new = next.as_ref().ok().filter(|_| is_better && !is_changing);
            new.map(|new| Act::Change(order_id, new.clone()))
        };
        let was_gap = matches!(self.state, ProtectionState::Gap { .. });
        if working >= required && !(was_gap && is_changing) {
            return (ProtectionState::Covered, act);
        }
        let waits_for = match next {
            // A cancel that is on its way waits for the venue too.
            Err(reason) => Some(reason),
            // The change that is open brings all that can be had now.
            Ok(new) if waits_for_a_change && covers_after_it(cover, &new) => None,
            // The old sell cannot go before that, so it has the room.
            Ok(_) if waits_for_a_change => Some(view.no_room(required, None)),
            Ok(_) if is_better || is_changing => None,
            Ok(_) => Some(view.no_room(required, Some(cover))),
        };
        (ProtectionState::Gap { waits_for }, act)
    }

    fn given_up(&self, required: NonZeroU32, view: &View) -> Option<ProtectionState> {
        let price = view.target().ok().map(|target| target.price);
        let room = view.bound().room(view.share, FOR_FILLS, None);
        self.tries.as_ref()?.given_up(price, required, room)
    }

    /// The state without an order at the venue: a gap when there was one, or else the obligation.
    fn lacks(&self, waits_for: Option<Reason>) -> ProtectionState {
        match self.state {
            ProtectionState::Placing | ProtectionState::Covered | ProtectionState::Gap { .. } => {
                ProtectionState::Gap { waits_for }
            }
            _ => ProtectionState::Obligated { waits_for },
        }
    }

    /// The protective order that has to go out now, or what stands in its way (T-FSM-045).
    /// `replaced` is the one that would end for it.
    fn next_order(
        &self,
        required: NonZeroU32,
        replaced: Option<&Order>,
        view: &View,
    ) -> Result<NewOrder, Reason> {
        if let Some(closed) = view.closed() {
            return Err(view.session_closed(&closed));
        }
        if let Some(reason) = view.bound().overlap(&view.share.id.exposure) {
            return Err(reason);
        }
        let price = view.target()?.price;
        let chain = view.trades.chain(view.share.id.trade_id);
        let entry = view.orders.entry_of(chain);
        let entry = entry.ok_or_else(|| view.unknown("no_contract_mapping"))?;
        let without = replaced.map(|order| order.created().order_id);
        let others = || {
            view.sells()
                .filter(|it| Some(it.created().order_id) != without)
        };
        let lost = others().find_map(|order| match stage_of(&order.state()) {
            Stage::Lost(missing) => Some(missing),
            _ => None,
        });
        if let Some(missing) = lost {
            return Err(view.unknown(missing));
        }
        if view.trades.is_cut_off() {
            return Err(view.unknown("venue_not_syncing"));
        }
        let mut room = view.bound().room(view.share, FOR_FILLS, without);
        let waits = view.trades.protection_waits(&view.share.id.exposure);
        if waits.is_some() {
            // Only what takes the place of a sell that has ended since the return goes out.
            let freed = i64::from(view.trades.freed(view.share.id.trade_id));
            if freed == 0 || replaced.is_some() {
                return Err(view.unknown("venue_not_syncing"));
            }
            room = room.min(freed);
        }
        let room = u32::try_from(room).ok().and_then(NonZeroU32::new);
        // Any other sell of the trade has to be dead first (T-FSM-049). One that was imported only
        // takes its room (13 §1).
        let room = room.filter(|_| others().all(Order::is_imported));
        let room = room.ok_or_else(|| view.no_room(required.get(), replaced))?;
        let terms = OrderTerms {
            side: Side::Sell,
            qty: required.min(room),
            price: OrderPrice::Limit(price),
            time_in_force: TimeInForce::Day,
        };
        let is_same = |it: &&Tries| it.are_of(terms.qty.get(), terms.price);
        let tries = self.tries.as_ref().filter(is_same);
        if let Some(reason) = tries.and_then(|it| it.hold_back(view.turn)) {
            return Err(reason);
        }
        // The one question whether a record is taken now, be it by the journal or `emergency.log`.
        let wiring = &view.turn.wiring;
        let is_refused = |order: &Order| match why_replaced(order, view.share, view.trades) {
            None => true,
            Some(LessRisk::Fits) => order.working_qty() == terms.qty.get(),
            Some(LessRisk::Lowers) => false,
        };
        if !wiring.can_record || wiring.only_less_risk && replaced.is_some_and(is_refused) {
            let contract = EvidenceValue::Text(view.contract());
            return Err(Reason::new(
                ReasonCode::NoDurableRecord,
                [("contract", contract)],
            ));
        }
        let new = NewOrder {
            contract: entry.contract.clone(),
            purpose: OrderPurpose::Protect(view.mark()),
            terms,
            wealth_plan: entry.wealth_plan,
            reservation: Money::from_micros(0, view.share.series.currency),
            without_list: view.trades.lacks_the_list(),
            expires_at: None,
        };
        match view.orders.would_refuse(&new, view.turn) {
            Some(reason) => Err(reason),
            None => Ok(new),
        }
    }

    fn place(
        &mut self,
        new: NewOrder,
        orders: &mut Orders,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        // What the input asked for has its own answer.
        let answer = turn.step.refused.take();
        let (qty, price) = (new.terms.qty.get(), new.terms.price);
        orders.create(self.said.allocation.trade_id, None, new, turn)?;
        match mem::replace(&mut turn.step.refused, answer) {
            Some(Refusal::Because(reason)) => {
                let contract = self.said.allocation.exposure.holding.to_string();
                self.state = self.lacks(Some(awaited(reason, contract)));
            }
            // Each other quantity or price begins with tries of its own.
            _ => self.tries = self.tries.take().filter(|it| it.are_of(qty, price)),
        }
        Ok(())
    }
}

/// What makes the end or the change of a protective sell less risk. `emergency.log` takes the record
/// only then (10 §2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LessRisk {
    /// Its quantity no longer fits what the trade holds.
    Fits,
    /// One of the four rules of a shield has lowered the target below its price.
    Lowers,
}

pub(super) fn why_replaced(order: &Order, share: &Allocation, trades: &Trades) -> Option<LessRisk> {
    if !matches!(order.created().purpose, OrderPurpose::Protect(_)) {
        return None;
    }
    let required = match is_protected(&share.management) {
        true => share.held().max(0),
        false => 0,
    };
    if i64::from(order.working_qty()) != required {
        return Some(LessRisk::Fits);
    }
    let moved = trades.moved.get(&share.id.trade_id)?;
    let lowers = matches!(
        moved.mark,
        OrderMark::SoftStop
            | OrderMark::TimeStopProfitLock
            | OrderMark::ExtensionLoss
            | OrderMark::MaxHold
    );
    let target = target_at(share, moved.pct).filter(|_| lowers)?;
    let OrderPrice::Limit(px) = order.terms().price else {
        return None;
    };
    (target.price < px).then_some(LessRisk::Lowers)
}

/// Whether the open change of the order asks for as much as the new one.
fn covers_after_it(cover: &Order, new: &NewOrder) -> bool {
    let asked = cover.asked_terms().qty.get();
    asked.saturating_sub(cover.filled_qty()) >= new.terms.qty.get()
}

/// What the judgement of one trade reads.
struct View<'a, 'b, 'w> {
    share: &'a Allocation,
    orders: &'a Orders,
    trades: &'a Trades,
    turn: &'a Turn<'b, 'w>,
}

/// The price of a target, before and after it was put onto a step of the contract.
pub(super) struct Target {
    pub(super) exact: Px,
    pub(super) price: Px,
}

/// The target so much above the entry price of a trade, up to the next step (REQ-A-020). `None`
/// without an entry price above zero. Nobody sells for nothing, so the lowest target is one step.
pub(super) fn target_at(share: &Allocation, pct: Pct) -> Option<Target> {
    let paid = share.entry_vwap().filter(|paid| paid.micros() > 0)?;
    let exact = above(paid, pct)?;
    let price = share.series.tick_grid.up(exact.max(Px::from_micros(1)))?;
    Some(Target { exact, price })
}

/// Whether a policy asks for a target sell (13 §1).
pub(super) const fn is_protected(management: &Management) -> bool {
    match management {
        Management::SystemManaged { .. } | Management::ProtectionOnly { .. } => true,
        Management::UserManaged { target_pct } => target_pct.is_some(),
        Management::Unresolved => false,
    }
}

/// The percentage that the trade itself names for its target.
pub(super) const fn own_target(share: &Allocation) -> Option<Pct> {
    target_in(&share.management)
}

pub(super) const fn target_in(management: &Management) -> Option<Pct> {
    match management {
        Management::SystemManaged { target_pct, .. }
        | Management::ProtectionOnly { target_pct, .. }
        | Management::UserManaged { target_pct } => *target_pct,
        Management::Unresolved => None,
    }
}

/// Why no target can be placed when the trade names none (REQ-A-020).
pub(super) fn no_target(contract: String) -> Reason {
    let contract = EvidenceValue::Text(contract);
    Reason::new(ReasonCode::TargetProvenanceBroken, [("contract", contract)])
}

impl<'a> View<'a, '_, '_> {
    /// Whether the contract still trades on its last day (13 §3).
    fn trades_still(&self) -> bool {
        self.turn.ts_ns.0 < self.share.series.times.last_trade().0
    }

    fn closed(&self) -> Option<Closed> {
        (self.turn.wiring.session)(self.share.series.underlying, self.turn.ts_ns).err()
    }

    /// What a sell has to cover now.
    fn required(&self) -> u32 {
        if is_protected(&self.share.management) && self.trades_still() {
            u32::try_from(self.share.held().max(0)).unwrap_or(u32::MAX)
        } else {
            0
        }
    }

    /// Every sell of the trade that can still fill.
    fn sells(&self) -> impl Iterator<Item = &'a Order> + use<'a> {
        self.bound().sells_of(self.share)
    }

    const fn bound(&self) -> Bound<'a> {
        Bound {
            orders: self.orders,
            trades: self.trades,
        }
    }

    /// Its protective orders, which are more than one only while the excess rule ends them. One
    /// that came back after its end is none (T-FSM-312).
    fn covers(&self) -> impl Iterator<Item = &'a Order> + use<'a> {
        let is_protective = |it: &&Order| {
            matches!(it.created().purpose, OrderPurpose::Protect(_)) && !it.came_back()
        };
        self.sells().filter(is_protective)
    }

    /// A sell of an exit from before a start that nothing asks for any more. It goes before
    /// anything else comes in its place (T-FSM-045), and only when every rule that could want it
    /// has been judged now. A flatten and the window have been, in every step before this.
    fn left_over(&self) -> Option<OrderId> {
        // After the close nothing more leaves (T-FSM-297).
        let is_unjudged = self.trades.unjudged.contains(&self.share.id.trade_id);
        // It serves no exit that is decided, so `emergency.log` does not take its cancel (10 §2).
        // Until the Resume it works on, and an exit that is decided meanwhile ends it.
        let has_no_record = self.turn.wiring.only_less_risk;
        if is_unjudged || has_no_record || is_closed(self.share, self.turn) {
            return None;
        }
        let is_it = |order: &&Order| {
            matches!(order.created().purpose, OrderPurpose::Exit(_))
                && matches!(stage_of(&order.state()), Stage::Works)
        };
        self.sells().find(is_it).map(|it| it.created().order_id)
    }

    fn cover(&self) -> Option<&'a Order> {
        self.covers().last()
    }

    /// Who asks for the target as it is now: the owner, or the rule that moved it last.
    fn mark(&self) -> OrderMark {
        if self.of_the_owner().is_some() {
            return OrderMark::OwnerModify;
        }
        let moved = self.trades.moved.get(&self.share.id.trade_id);
        moved.map_or(OrderMark::FillProtection, |moved| moved.mark)
    }

    fn of_the_owner(&self) -> Option<Px> {
        self.trades.owner_targets.of(self.share.id.trade_id)
    }

    /// The percentage comes from the trade and never from the settings (REQ-A-020), until a rule of
    /// its shield moves the target (13 §4). A price of the owner's own stands, whatever the contracts
    /// have cost since (13 §5c, point 8).
    fn target(&self) -> Result<Target, Reason> {
        if let Some(price) = self.of_the_owner() {
            let exact = price;
            return Ok(Target { exact, price });
        }
        let moved = self.trades.moved.get(&self.share.id.trade_id);
        let pct = moved.map(|moved| moved.pct).or(own_target(self.share));
        let pct = pct.ok_or_else(|| no_target(self.contract()))?;
        target_at(self.share, pct).ok_or_else(|| self.unknown("no_target"))
    }

    fn contract(&self) -> String {
        self.share.id.exposure.holding.to_string()
    }

    /// The exits of the trade that stand, as the ladder has written them.
    fn exits(&self) -> Option<StandingExits> {
        let exit = self.trades.exits.get(&self.share.id.trade_id)?;
        Some(exit.exits)
    }

    fn unknown(&self, missing: &str) -> Reason {
        unknown(self.contract(), missing)
    }

    fn no_room(&self, asked: u32, replaced: Option<&Order>) -> Reason {
        let without = replaced.map(|order| order.created().order_id);
        self.bound().no_room(self.share, FOR_FILLS, asked, without)
    }

    fn session_closed(&self, closed: &Closed) -> Reason {
        let next_step = "Nothing to do: the protective sell is placed when it opens.";
        closed.reason(self.share.series.underlying, next_step)
    }

    /// The record of the state as it is after this step.
    fn said(&self, guard: &Guard) -> ProtectionChanged {
        let state = &guard.state;
        let count = |qty: i64| u32::try_from(qty).unwrap_or(u32::MAX);
        let is_wanted = !matches!(state, ProtectionState::None | ProtectionState::ExitMode);
        let target = self.target().ok().filter(|_| is_wanted);
        let adjusted = target.as_ref().filter(|it| it.price != it.exact);
        ProtectionChanged {
            allocation: self.share.id.clone(),
            state: state.clone(),
            required_qty: self.required(),
            working_qty: self.covers().map(Order::working_qty).sum(),
            executable_sell_qty: count(executable_sell_qty(self.sells())),
            desired: target.as_ref().map(|target| DesiredTarget {
                price: target.price,
                mark: self.mark(),
            }),
            exits: self.exits().unwrap_or_default(),
            adjustments: adjusted.map(Target::adjustment).into_iter().collect(),
            overlap: self.overlap(guard),
        }
    }

    /// The sells of the trade, when they are too many (T-FSM-158, T-FSM-159). Nothing new is found
    /// after the last trade. What the last record had found is followed until it is over.
    fn overlap(&self, guard: &Guard) -> Option<Reason> {
        let from_before = guard.from_before.as_ref();
        if let Some(before) = from_before.filter(|_| !self.orders.has_the_list()) {
            return Some(before.clone());
        }
        let is_judged = guard.said.overlap.is_some() || self.trades_still();
        let is_overlapped = is_judged && self.bound().is_overlapped(self.share);
        is_overlapped.then(|| self.bound().sell_overlap(&self.share.id.exposure))
    }
}

impl Target {
    fn adjustment(&self) -> Adjustment {
        Adjustment {
            field: "target_px".to_owned(),
            configured: SettingValue::Px(self.exact),
            applied: SettingValue::Px(self.price),
            reason_code: ReasonCode::AdjustedToTick,
        }
    }
}

/// The price that is so much above another one, and not a part of a micro-dollar below that.
pub fn above(paid: Px, pct: Pct) -> Option<Px> {
    const ONE: i128 = 1_000_000;
    let exact = i128::from(paid.micros()) * (ONE + i128::from(pct.micros()));
    let price = -(-exact).div_euclid(ONE);
    i64::try_from(price).ok().map(Px::from_micros)
}

pub(super) fn unknown(contract: String, missing: &str) -> Reason {
    let evidence = [
        ("contract", EvidenceValue::Text(contract)),
        ("missing", EvidenceValue::Text(missing.to_owned())),
    ];
    Reason::new(ReasonCode::ProtectionStateUnknown, evidence)
}

/// What the protection waits for when the account cannot order now. A venue that is not ready has a
/// name of its own there (13 §3).
fn awaited(reason: Reason, contract: String) -> Reason {
    match reason.code {
        ReasonCode::VenueNotReady => unknown(contract, "venue_not_syncing"),
        _ => reason,
    }
}
