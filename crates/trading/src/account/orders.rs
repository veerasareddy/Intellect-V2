//! The orders of the account, each through the states of 08 §Order.

#[cfg(test)]
mod search;

use super::ledger::{Booked, average_price};
use super::trade::Trades;
use super::{OwnerCommand, Refusal, Turn};
use intellect_core::contract::Holding;
use intellect_core::enums::{Side, WealthPlan};
use intellect_core::event::{
    BrokerFact, Event, ExecutionConfirmed, ExecutionCorrected, OrderAcked, OrderCancelRequested,
    OrderCancelled, OrderCreated, OrderExpired, OrderFill, OrderNotSent, OrderRejected,
    OrderReplaceRequested, OrderReplaced, OrderSubmitted, OrderUnknown, RiskReservationReleased,
    TradePlanned,
};
use intellect_core::id::{EventId, IdError, OrderId, TradeId};
use intellect_core::num::{Money, Px};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::AccountRef;
use intellect_core::signal_types::OrderPrice;
use intellect_core::time::{MonoNs, TsNs};
use intellect_core::trading_types::{
    AckOutcome, CancelCause, ExecutionReport, NativeId, OrderContract, OrderLookup, OrderMark,
    OrderPurpose, OrderReport, OrderState, OrderTerms, ReplaceMode, ReportSource, ReportedContract,
    ReportedIds, ReportedStatus, UnknownCause, VenueCommand, VenueOrder, VenueQuery, WorkingState,
};
use std::collections::BTreeMap;
use std::mem;
use std::num::NonZeroU32;

#[derive(Debug, Default)]
#[cfg_attr(test, derive(Clone))]
pub(super) struct Orders {
    orders: Vec<Order>,
    /// A submit got no answer from a venue that names an order only there. Nothing is created until
    /// the comparison of 05 §1a, rule 3, has run, and nothing else ends this.
    submit_hold: bool,
}

/// What a new order is to be.
pub(super) struct NewOrder {
    pub(super) contract: OrderContract,
    pub(super) purpose: OrderPurpose,
    pub(super) terms: OrderTerms,
    pub(super) wealth_plan: Option<WealthPlan>,
    pub(super) reservation: Money,
    /// The end of the approval. An order that only reduces risk needs none.
    pub(super) expires_at: Option<TsNs>,
}

/// What the trade cycle reads of the orders of a trade.
pub(super) struct Standing {
    /// Why the entry was never sent.
    pub(super) not_sent: Option<Reason>,
    /// The entry has left.
    pub(super) is_sent: bool,
    pub(super) entry_can_fill: bool,
    /// Whether any order can still fill.
    pub(super) can_fill: bool,
    /// How many exits it has had.
    pub(super) exits: usize,
}

/// An order as the engine knows it. It counts for all that can still fill until its end is proven.
#[derive(Debug)]
#[cfg_attr(test, derive(Clone))]
pub struct Order {
    created: OrderCreated,
    created_at: TsNs,
    state: OrderState,
    /// Why it was never sent.
    not_sent: Option<Reason>,
    /// The terms in force at the venue.
    terms: OrderTerms,
    /// The terms of a change that has left, until the venue confirms or refuses it. That the old
    /// terms are shown does not settle it (08 §Order, "An unsettled change").
    change: Option<OrderTerms>,
    /// The terms that were in force before. What a venue says about a change does not name it, so a
    /// late word about these would be taken for the answer to a change back to them.
    past_terms: Vec<OrderTerms>,
    /// In the same way, a refusal that comes twice would be taken for that of the next change.
    change_was_refused: bool,
    held: Option<Held>,
    /// The end of the time that the venue has for its answer.
    answer_by: Option<MonoNs>,
    /// The order was asked for, and the answer settles its state.
    asked: bool,
    /// A hint has led to a question, and nothing that is surely about the order has come since.
    hinted: bool,
    wanted_dead: Option<WantedDead>,
    /// Every execution once, by the venue's id of it.
    fills: BTreeMap<String, Fill>,
    /// The venue's own ids, oldest first.
    host_ids: Vec<NativeId>,
    /// How many of them stand in a record.
    recorded_host_ids: usize,
}

/// A command that waits until its record is durable.
#[derive(Debug)]
#[cfg_attr(test, derive(Clone))]
struct Held {
    record: EventId,
    command: Waiting,
}

#[derive(Clone, Copy, Debug)]
enum Waiting {
    Place {
        /// The end of the approval.
        expires_at: Option<TsNs>,
    },
    Cancel(CancelCause),
    Change(OrderTerms),
}

/// Somebody wants the order dead. A state that takes no cancel and a refusal of the venue only
/// delay that: it is not forgotten until the order has ended.
#[derive(Clone, Copy, Debug)]
struct WantedDead {
    cause: CancelCause,
    command: Option<OwnerCommand>,
    not_before: MonoNs,
}

#[derive(Debug)]
#[cfg_attr(test, derive(Clone))]
struct Fill {
    qty: u32,
    /// The price that counts in an average, as the ledger says it (09 §3).
    px: Option<Px>,
}

impl Orders {
    pub(super) fn get(&self, id: OrderId) -> Option<&Order> {
        self.orders.iter().find(|order| order.id() == id)
    }

    pub(super) fn standing(&self, trade_id: TradeId) -> Standing {
        let own = || self.of_trade(trade_id);
        let entry = || own().filter(|order| order.is_entry());
        let is_exit = |order: &&Order| matches!(order.created.purpose, OrderPurpose::Exit(_));
        Standing {
            not_sent: entry().find_map(|order| order.not_sent.clone()),
            is_sent: entry().any(|order| !order.is_created()),
            entry_can_fill: entry().any(|order| !order.has_ended()),
            can_fill: own().any(|order| !order.has_ended()),
            exits: own().filter(is_exit).count(),
        }
    }

    fn of_trade(&self, trade_id: TradeId) -> impl Iterator<Item = &Order> {
        let is_own = move |order: &&Order| order.created.trade_id == trade_id;
        self.orders.iter().filter(is_own)
    }

    /// Ends what is left of the entry of a trade that holds nothing (T-FSM-137).
    pub(super) fn cancel_remainder(
        &mut self,
        trade_id: TradeId,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let entry = self.of_trade(trade_id).find(|order| order.is_entry());
        match entry.map(Order::id) {
            Some(entry) => self.cancel(entry, CancelCause::EntryRemainder, turn),
            None => Ok(()),
        }
    }

    /// Records a new order, after the trade that it opens. Its command waits for that record.
    pub(super) fn create(
        &mut self,
        trade_id: TradeId,
        opens: Option<TradePlanned>,
        new: NewOrder,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        if self.submit_hold {
            turn.refuse(submit_hold(turn));
            return Ok(());
        }
        let order_id = OrderId::draw(turn.wiring.ids, turn.ts_ns)?;
        let Some(identity) = (turn.wiring.identify)(order_id) else {
            turn.refuse(turn.not_ready("not connected"));
            return Ok(());
        };
        if let Some(planned) = opens {
            turn.record(Some(trade_id), Event::TradePlanned(planned))?;
        }
        let created = OrderCreated {
            order_id,
            trade_id,
            account: turn.account.clone(),
            contract: new.contract,
            purpose: new.purpose,
            terms: new.terms,
            identity,
            wealth_plan: new.wealth_plan,
            reservation: new.reservation,
        };
        let record = turn.record(Some(trade_id), Event::OrderCreated(created.clone()))?;
        self.orders.push(Order {
            terms: created.terms,
            created,
            created_at: turn.ts_ns,
            state: OrderState::Created,
            not_sent: None,
            change: None,
            past_terms: Vec::new(),
            change_was_refused: false,
            held: Some(Held {
                record,
                command: Waiting::Place {
                    expires_at: new.expires_at,
                },
            }),
            answer_by: None,
            asked: false,
            hinted: false,
            wanted_dead: None,
            fills: BTreeMap::new(),
            host_ids: Vec::new(),
            recorded_host_ids: 0,
        });
        Ok(())
    }

    /// Lets the command of a record leave.
    pub(super) fn release(&mut self, record: EventId, turn: &mut Turn) -> Result<(), IdError> {
        if let Some(id) = self.waits_in_line(record, turn) {
            turn.step.refused = Some(Refusal::NotNow(id));
            return Ok(());
        }
        let Some((order, waiting)) = self.take_held(record, turn) else {
            return Ok(());
        };
        let waits = turn.wiring.waits;
        let mut wait = waits.ack_timeout;
        let at_venue = order.at_venue();
        let contract = order.created.contract.clone();
        let (state, command) = match waiting {
            Waiting::Place { expires_at } => {
                if let Some(reason) = expires_at.and_then(|end| turn.expired(end)) {
                    return order.not_sent(reason, turn);
                }
                let submitted = OrderSubmitted {
                    order_id: order.id(),
                };
                order.record(Event::OrderSubmitted(submitted), turn)?;
                let place = VenueCommand::Place {
                    order: at_venue,
                    contract,
                    terms: order.terms,
                };
                (OrderState::Submitting, place)
            }
            Waiting::Cancel(cause) => {
                if cause == CancelCause::Replacement {
                    wait = wait.min(waits.replace_gap);
                }
                let cancel = VenueCommand::Cancel { order: at_venue };
                (OrderState::CancelPending, cancel)
            }
            Waiting::Change(terms) => {
                order.change = Some(terms);
                let replace = VenueCommand::Replace {
                    order: at_venue,
                    contract,
                    terms,
                };
                (OrderState::ReplacePending, replace)
            }
        };
        order.stand(state);
        order.answer_by = Some(turn.after(wait));
        turn.step.commands.push(command);
        Ok(())
    }

    /// The created order of this record, while another submit has no answer from a venue that names
    /// an order only there, or an answer without the name. The comparison of 05 §1a is evidence only
    /// when one alone was on its way.
    fn waits_in_line(&self, record: EventId, turn: &Turn) -> Option<OrderId> {
        let is_on_its_way = |order: &Order| {
            let is_at_venue = !order.is_created() && !order.has_ended();
            order.state == OrderState::Submitting || is_at_venue && order.host_ids.is_empty()
        };
        if !names_in_the_answer(turn) || !self.orders.iter().any(is_on_its_way) {
            return None;
        }
        let is_it = |held: &Held| held.record == record;
        let mut created = self.orders.iter().filter(|order| order.is_created());
        let order = created.find(|order| order.held.as_ref().is_some_and(is_it))?;
        Some(order.id())
    }

    /// Takes the command of a record back before it has left.
    pub(super) fn withdraw(
        &mut self,
        record: EventId,
        reason: Reason,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let Some((order, waiting)) = self.take_held(record, turn) else {
            return Ok(());
        };
        if let Waiting::Place { .. } = waiting {
            return order.not_sent(reason, turn);
        }
        order.cancel_later(turn);
        order.look_up(turn);
        Ok(())
    }

    /// Whoever takes a command has it alone, so it leaves once or never.
    fn take_held(&mut self, record: EventId, turn: &mut Turn) -> Option<(&mut Order, Waiting)> {
        let is_it = |held: &mut Held| held.record == record;
        let mut orders = self.orders.iter_mut();
        let found = orders.find_map(|order| {
            let held = order.held.take_if(is_it)?;
            Some((order, held.command))
        });
        if found.is_none() {
            turn.step.refused = Some(Refusal::NothingHeld(record));
        }
        found
    }

    /// Judges every deadline.
    pub(super) fn tick(&mut self, turn: &mut Turn) -> Result<(), IdError> {
        let now = turn.mono_ns;
        for order in &mut self.orders {
            if order.answer_by.take_if(|end| end.0 <= now.0).is_some() {
                let is_submit = order.state == OrderState::Submitting;
                self.submit_hold |= is_submit && names_in_the_answer(turn);
                order.unanswered(turn)?;
            }
        }
        if !self.submit_hold {
            return Ok(());
        }
        // An order that waits behind a lost answer does not wait without an end (05 §1a).
        let mut created = self.orders.iter_mut().filter(|order| order.is_created());
        created.try_for_each(|order| order.not_sent(submit_hold(turn), turn))
    }

    /// Takes over what the venue says about an order, and gives the order that it was about.
    pub(super) fn reported(
        &mut self,
        report: &OrderReport,
        trades: &mut Trades,
        turn: &mut Turn,
    ) -> Result<Option<OrderId>, IdError> {
        if report.account != turn.account {
            return Ok(None);
        }
        let named = report.terms.as_ref();
        let own = |order: &Order| named.is_none_or(|it| order.is_for(&it.contract, it.side));
        let found = find(&mut self.orders, report.order_id, &report.ids, turn);
        let Some((order, by)) = found.filter(|(order, _)| own(order)) else {
            return Ok(None);
        };
        match by {
            FoundBy::Hint => order.follow_hint(turn),
            FoundBy::Identity => {
                order.hinted = false;
                order.learn(&report.ids, trades, turn)?;
                order.answered(report, turn)?;
            }
        }
        Ok(Some(order.id()))
    }

    /// Takes over the list of every order that the venue has. One that is not in it was not found.
    pub(super) fn listed(
        &mut self,
        account: &AccountRef,
        reports: &[OrderReport],
        trades: &mut Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        if *account != turn.account {
            return Ok(());
        }
        let mut found = Vec::new();
        for report in reports {
            found.extend(self.reported(report, trades, turn)?);
        }
        let missing = |order: &&mut Order| !found.contains(&order.id());
        let mut missing = self.orders.iter_mut().filter(missing);
        missing.try_for_each(|order| order.not_found(turn))
    }

    /// The order that a command is for, when something of it can still fill.
    fn open(&mut self, id: OrderId, turn: &mut Turn) -> Option<&mut Order> {
        let is_it = |order: &&mut Order| order.id() == id && !order.has_ended();
        let order = self.orders.iter_mut().find(is_it);
        if order.is_none() {
            turn.step.refused = Some(Refusal::NoOpenOrder(id));
        }
        order
    }

    /// Remembers that somebody wants the order dead. A created order has not left, so it ends here.
    pub(super) fn cancel(
        &mut self,
        order_id: OrderId,
        cause: CancelCause,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let Some(order) = self.open(order_id, turn) else {
            return Ok(());
        };
        if order.is_created() {
            let cause = EvidenceValue::Text("NOT_WANTED".to_owned());
            let reason = Reason::new(ReasonCode::IntentVoid, [("cause", cause)]);
            return order.not_sent(reason, turn);
        }
        let first = WantedDead {
            cause,
            command: turn.command,
            not_before: turn.mono_ns,
        };
        match &mut order.wanted_dead {
            Some(wanted) if strength(wanted.cause) >= strength(cause) => return Ok(()),
            Some(wanted) => {
                wanted.cause = cause;
                wanted.command = turn.command;
            }
            none => *none = Some(first),
        }
        order.take_back(turn);
        Ok(())
    }

    /// Asks for the terms that the owner wants. An earlier change that has not left gives way.
    pub(super) fn change(
        &mut self,
        order_id: OrderId,
        qty: NonZeroU32,
        price: OrderPrice,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let Some(order) = self.open(order_id, turn) else {
            return Ok(());
        };
        let terms = OrderTerms {
            qty,
            price,
            ..order.terms
        };
        let mark = match order.created.purpose {
            OrderPurpose::Entry => None,
            OrderPurpose::Protect(_) | OrderPurpose::Exit(_) => Some(OrderMark::OwnerModify),
        };
        if let Some(reason) = order.reason_against(terms) {
            turn.refuse(reason);
            return Ok(());
        }
        if order.wanted_dead.is_some() || !order.is_settled() {
            turn.step.refused = Some(Refusal::NotNow(order_id));
            return Ok(());
        }
        if terms == order.terms && order.change.is_none() {
            // Then nobody wants a change either that has not left.
            if order.held.is_none() {
                turn.step.refused = Some(Refusal::NothingToChange(order_id));
            }
            order.take_back(turn);
            return Ok(());
        }
        let in_place = turn.wiring.capabilities.replace_mode == ReplaceMode::AtomicAmend;
        if !in_place || !order.would_know_the_answer(&terms) {
            turn.step.refused = Some(Refusal::NotInPlace(order_id));
            return Ok(());
        }
        order.take_back(turn);
        let requested = OrderReplaceRequested {
            order_id,
            terms,
            mark,
            reservation: order.reservation(),
        };
        let record = order.record(Event::OrderReplaceRequested(requested), turn)?;
        let command = Waiting::Change(terms);
        order.held = Some(Held { record, command });
        Ok(())
    }

    /// Decides the cancels whose time has come: the last thing in every step, so that whatever has
    /// made an order ready for its cancel is followed by it.
    pub(super) fn cancel_what_is_wanted_dead(&mut self, turn: &mut Turn) -> Result<(), IdError> {
        let mut orders = self.orders.iter_mut();
        orders.try_for_each(|order| order.decide_cancel(turn))
    }

    /// Counts an execution, once, for the order that it belongs to.
    pub(super) fn executed(
        &mut self,
        execution: ExecutionReport,
        trades: &mut Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        // Once it is booked, that alone says whose each of its corrections is, whatever they name.
        let owner = trades.ledger.order_of(&execution.key);
        let found = find(&mut self.orders, None, &execution.ids, turn);
        let named = match found.filter(|(order, _)| order.can_have(&execution)) {
            Some((order, FoundBy::Hint)) if owner.is_none() => {
                order.follow_hint(turn);
                None
            }
            Some((order, FoundBy::Identity)) => Some(order.id()),
            _ => None,
        };
        let order_id = owner.or(named);
        let mut orders = self.orders.iter_mut();
        if let Some(order) = orders.find(|order| Some(order.id()) == order_id) {
            if named == Some(order.id()) {
                order.learn(&execution.ids, trades, turn)?;
            }
            if order.can_have(&execution) {
                order.fill(execution, trades, turn)?;
                return order.take_what_waited(trades, turn);
            }
        }
        if trades.ledger.keep_unmatched(&execution, turn.ts_ns) {
            let fact = BrokerFact::Unmatched(execution);
            let trade_id = None;
            let confirmed = ExecutionConfirmed { fact, trade_id };
            turn.record(trade_id, Event::ExecutionConfirmed(confirmed))?;
        }
        Ok(())
    }
}

/// What a report says that finds its order.
enum FoundBy {
    Identity,
    /// Only the engine's own mark. It proves nothing by itself (05 §1a).
    Hint,
}

/// The order that a report is about: the one that it answers, or the one that an id of the venue
/// names. The engine's own mark comes last, and is an identity only where the venue is certified to
/// find an order by it (05 §1a).
fn find<'a>(
    orders: &'a mut [Order],
    order_id: Option<OrderId>,
    ids: &ReportedIds,
    turn: &Turn,
) -> Option<(&'a mut Order, FoundBy)> {
    let by_order = |order: &Order| Some(order.id()) == order_id;
    let by_host = |order: &Order| order.has_host_id(ids);
    let by_number = |order: &Order| order.number_in(ids) == Some(true);
    let by_mark = |order: &Order| {
        let mark = &order.created.identity.client_ref;
        mark.is_some() && *mark == ids.client_ref && order.number_in(ids).is_none()
    };
    let mark = match turn.wiring.capabilities.lookup {
        OrderLookup::ByClientRef => FoundBy::Identity,
        _ => FoundBy::Hint,
    };
    // Nothing of a created order is at the venue, so nothing there is about it.
    let first = |is_it: &dyn Fn(&Order) -> bool| {
        let mut orders = orders.iter();
        orders.position(|order| !order.is_created() && is_it(order))
    };
    let named = first(&by_order)
        .or_else(|| first(&by_host))
        .or_else(|| first(&by_number))
        .map(|place| (place, FoundBy::Identity));
    let (place, by) = named.or_else(|| Some((first(&by_mark)?, mark)))?;
    Some((orders.get_mut(place)?, by))
}

/// Whether the venue names an order only in its answer to the submit. It gets one submit at a time
/// (05 §1a, rule 2).
fn names_in_the_answer(turn: &Turn) -> bool {
    turn.wiring.capabilities.lookup == OrderLookup::HistoryOnly
}

fn submit_hold(turn: &Turn) -> Reason {
    let venue = EvidenceValue::Text(turn.venue().to_owned());
    Reason::new(ReasonCode::AccountSubmitHold, [("venue", venue)])
}

/// Whether the report names these terms. One that leaves the price open names none.
fn shows(report: &OrderReport, terms: &OrderTerms) -> bool {
    let qty = i64::from(terms.qty.get());
    let named = report.terms.as_ref();
    named.is_some_and(|named| named.qty.get() == qty && named.price == Some(terms.price))
}

/// Which of two causes to keep: the one that stands longer. The owner's word is never taken back,
/// the kill switch holds until its release, and a planned stop until the next start.
const fn strength(cause: CancelCause) -> u8 {
    match cause {
        CancelCause::Owner | CancelCause::OwnerTakesOver { .. } => 3,
        CancelCause::KillSwitch => 2,
        CancelCause::PlatformStopping => 1,
        _ => 0,
    }
}

impl Order {
    pub const fn state(&self) -> OrderState {
        self.state
    }

    /// The sum of the executions, and nothing else (REQ-SAF-005).
    pub fn filled_qty(&self) -> u32 {
        let filled: u64 = self.fills.values().map(|fill| u64::from(fill.qty)).sum();
        u32::try_from(filled).unwrap_or(u32::MAX)
    }

    /// What can still fill (13 §1). It is zero only with the evidence that ended the order. While
    /// a change is open, the larger of both quantities counts, from the record of the change on.
    pub fn open_qty(&self) -> u32 {
        if self.has_ended() {
            return 0;
        }
        let waiting = match &self.held {
            Some(Held {
                command: Waiting::Change(terms),
                ..
            }) => terms.qty.get(),
            _ => 0,
        };
        let qty = self.qty_at_venue().max(waiting);
        qty.saturating_sub(self.filled_qty())
    }

    /// What the order holds of the risk capital, for the part that can still fill (30 §5). A part
    /// of a micro-dollar is held as a whole one.
    pub fn reservation(&self) -> Money {
        let whole = self.created.reservation;
        let qty = i128::from(self.created.terms.qty.get());
        let per_contract = whole.micros() / qty;
        let micros = match self.open_qty() {
            0 => 0,
            open => whole.micros() - per_contract * (qty - i128::from(open)),
        };
        Money::from_micros(micros, whole.currency())
    }

    /// The most that can have filled in the end, with the terms that the venue can have.
    fn qty_at_venue(&self) -> u32 {
        let changed = self.change.map_or(0, |terms| terms.qty.get());
        self.terms.qty.get().max(changed)
    }

    const fn id(&self) -> OrderId {
        self.created.order_id
    }

    fn is_entry(&self) -> bool {
        self.created.purpose == OrderPurpose::Entry
    }

    const fn is_created(&self) -> bool {
        matches!(self.state, OrderState::Created)
    }

    const fn has_ended(&self) -> bool {
        matches!(
            self.state,
            OrderState::NotSent
                | OrderState::Filled
                | OrderState::Rejected(_)
                | OrderState::Cancelled
                | OrderState::Expired
                | OrderState::NotAccepted
        )
    }

    /// Whether the order works and the venue owes no answer. Only then does a command of it leave.
    const fn is_settled(&self) -> bool {
        matches!(self.state, OrderState::Acked | OrderState::Partial)
    }

    /// Whether the protocol for an order of unknown fate reads what the venue says (T-FSM-039).
    const fn is_unknown(&self) -> bool {
        matches!(
            self.state,
            OrderState::Unknown(_)
                | OrderState::UnknownOwnerAcknowledged
                | OrderState::OffPlatformResolved
        )
    }

    fn working(&self) -> WorkingState {
        if self.filled_qty() == 0 {
            WorkingState::Acked
        } else {
            WorkingState::Partial
        }
    }

    /// Where a word of the venue about the terms leaves the order. A cancel that is on its way stays
    /// so until the answer to a question settles it.
    fn settled_by(&mut self, is_answer: bool) -> WorkingState {
        if is_answer {
            self.asked = false;
        } else if self.state == OrderState::CancelPending {
            return WorkingState::CancelPending;
        }
        self.working()
    }

    /// Whether only the answer to a change to these terms could be taken for it.
    fn would_know_the_answer(&self, terms: &OrderTerms) -> bool {
        let is_first = self.change.is_none() && !self.change_was_refused;
        is_first && !self.past_terms.contains(terms)
    }

    /// The reason against terms with which an entry could cost more than it can now (30 §5).
    fn reason_against(&self, asked: OrderTerms) -> Option<Reason> {
        let limit = |terms: OrderTerms| match terms.price {
            OrderPrice::Limit(limit) => Some(limit),
            OrderPrice::Market => None,
        };
        let limits = (limit(self.terms), limit(asked));
        let costs_more = match limits {
            (Some(now), Some(asked)) => asked > now,
            // The cost of a market order has no bound to compare.
            (now, asked) => now != asked,
        };
        let raises = self.is_entry() && (costs_more || asked.qty > self.terms.qty);
        let qty = |terms: OrderTerms| EvidenceValue::Integer(terms.qty.get().into());
        let price = |limit: Option<Px>| limit.map_or(EvidenceValue::Absent, EvidenceValue::Price);
        let evidence = [
            ("allowed_qty", qty(self.terms)),
            ("asked_qty", qty(asked)),
            ("allowed_limit", price(limits.0)),
            ("asked_limit", price(limits.1)),
        ];
        raises.then(|| Reason::new(ReasonCode::IntentTermsChanged, evidence))
    }

    fn at_venue(&self) -> VenueOrder {
        VenueOrder {
            order_id: self.id(),
            account: self.created.account.clone(),
            identity: self.created.identity.clone(),
            host_ids: self.host_ids.clone(),
        }
    }

    fn has_host_id(&self, ids: &ReportedIds) -> bool {
        ids.host_ids.iter().any(|id| self.host_ids.contains(id))
    }

    /// Whether the number in the ids is that of this order. `None` when they say nothing about it:
    /// a number counts only in the connection that gave it.
    fn number_in(&self, ids: &ReportedIds) -> Option<bool> {
        let identity = &self.created.identity;
        if ids.connection.as_ref() != Some(&identity.connection) {
            return None;
        }
        Some(identity.native_order_id.as_ref()? == ids.native_order_id.as_ref()?)
    }

    /// Whether what a venue names is the contract and the side of this order. Another one says that
    /// an id is wrong. A reference that the mapping does not know contradicts nothing.
    fn is_for(&self, contract: &ReportedContract, side: Side) -> bool {
        let contract_id = &self.created.contract.contract_id;
        let own = |holding: &Holding| matches!(holding, Holding::Contract(id) if id == contract_id);
        side == self.created.terms.side && contract.holding.as_ref().is_none_or(own)
    }

    /// Whether the execution can be one of this order.
    fn can_have(&self, execution: &ExecutionReport) -> bool {
        *execution.key.account() == self.created.account
            && self.is_for(&execution.contract, execution.side)
            && u32::try_from(execution.qty.get()).is_ok()
    }

    fn record(&self, event: Event, turn: &mut Turn) -> Result<EventId, IdError> {
        turn.record(Some(self.created.trade_id), event)
    }

    /// The ids of the venue that no record has yet, for the record that is written now.
    fn new_host_ids(&mut self) -> Vec<NativeId> {
        let recorded = mem::replace(&mut self.recorded_host_ids, self.host_ids.len());
        self.host_ids.iter().skip(recorded).cloned().collect()
    }

    /// A deadline, a question and a command that waits belong to the state that set them. Whether a
    /// part of a working order has filled makes no difference to them.
    fn stand(&mut self, state: OrderState) {
        let was_settled = self.is_settled();
        let is_new = state != self.state;
        self.state = state;
        if is_new && !(was_settled && self.is_settled()) {
            self.answer_by = None;
            self.asked = false;
            self.held = None;
        }
    }

    /// Ends the order. Its record stands before this one.
    fn end(&mut self, state: OrderState, turn: &mut Turn) -> Result<(), IdError> {
        self.stand(state);
        let order_id = self.id();
        let released = RiskReservationReleased { order_id };
        self.record(Event::RiskReservationReleased(released), turn)?;
        Ok(())
    }

    fn not_sent(&mut self, reason: Reason, turn: &mut Turn) -> Result<(), IdError> {
        let order_id = self.id();
        self.not_sent = Some(reason.clone());
        let not_sent = OrderNotSent { order_id, reason };
        self.record(Event::OrderNotSent(not_sent), turn)?;
        self.end(OrderState::NotSent, turn)
    }

    fn become_unknown(&mut self, cause: UnknownCause, turn: &mut Turn) -> Result<(), IdError> {
        let owner_acknowledged = self.state == OrderState::UnknownOwnerAcknowledged;
        if self.state == OrderState::Unknown(cause) {
            return Ok(());
        }
        let unknown = OrderUnknown {
            order_id: self.id(),
            cause,
            owner_acknowledged,
            host_ids: self.new_host_ids(),
        };
        self.record(Event::OrderUnknown(unknown), turn)?;
        if !owner_acknowledged {
            self.stand(OrderState::Unknown(cause));
        }
        Ok(())
    }

    /// Asks the venue for the order. One that has no name there is found by the comparison of
    /// 05 §1a alone.
    fn ask(&self, turn: &mut Turn) {
        let identity = &self.created.identity;
        let named = identity.native_order_id.is_some() || identity.client_ref.is_some();
        if named || !self.host_ids.is_empty() {
            turn.step.queries.push(VenueQuery::Order(self.at_venue()));
        }
    }

    /// Asks for the order that a hint points at: the answer brings the ids that prove it. One
    /// question serves until something is surely about the order, or it would lead to the next.
    fn follow_hint(&mut self, turn: &mut Turn) {
        if !mem::replace(&mut self.hinted, true) {
            self.ask(turn);
        }
    }

    /// Asks for the order, and lets the answer settle its state.
    fn look_up(&mut self, turn: &mut Turn) {
        self.asked = true;
        self.ask(turn);
    }

    /// Withdraws a cancel or a change that has not left and that nothing asks for any more
    /// (T-FSM-252).
    fn take_back(&mut self, turn: &mut Turn) {
        if self.held.take().is_some() {
            self.look_up(turn);
        }
    }

    /// Asks whether a change took effect. The time that the venue has for a word about it runs on.
    fn ask_about_change(&mut self, turn: &mut Turn) {
        self.asked |= self.state == OrderState::ReplacePending;
        self.ask(turn);
    }

    fn ask_history(&self, turn: &mut Turn) {
        turn.step.queries.push(VenueQuery::Executions {
            account: self.created.account.clone(),
            since: self.created_at,
        });
    }

    /// The venue has not answered in time.
    fn unanswered(&mut self, turn: &mut Turn) -> Result<(), IdError> {
        let cause = match self.state {
            // The answer to the question has its own time.
            OrderState::ReplacePending if !self.asked => {
                self.answer_by = Some(turn.after(turn.wiring.waits.ack_timeout));
                self.ask_about_change(turn);
                return Ok(());
            }
            OrderState::ReplacePending => UnknownCause::ChangeUnanswered,
            OrderState::CancelPending => UnknownCause::CancelUnanswered,
            _ => UnknownCause::SubmitUnanswered,
        };
        self.become_unknown(cause, turn)?;
        self.ask(turn);
        Ok(())
    }

    /// A cancel that did not work is decided again after a step of the ladder (13 §5c, point 7).
    fn cancel_later(&mut self, turn: &Turn) {
        if let Some(wanted) = &mut self.wanted_dead {
            wanted.not_before = turn.after(turn.wiring.waits.rung_interval);
        }
    }

    fn decide_cancel(&mut self, turn: &mut Turn) -> Result<(), IdError> {
        let Some(wanted) = self.wanted_dead else {
            return Ok(());
        };
        let is_time = wanted.not_before.0 <= turn.mono_ns.0;
        if !self.is_settled() || self.held.is_some() || !is_time {
            return Ok(());
        }
        // It can be long since the owner gave the command.
        turn.command = wanted.command;
        let cause = wanted.cause;
        let order_id = self.id();
        let requested = OrderCancelRequested { order_id, cause };
        let record = self.record(Event::OrderCancelRequested(requested), turn)?;
        let command = Waiting::Cancel(cause);
        self.held = Some(Held { record, command });
        Ok(())
    }

    /// Adds the ids that the venue gives the order, and the executions that came under them before.
    fn learn(
        &mut self,
        ids: &ReportedIds,
        trades: &mut Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        for id in &ids.host_ids {
            if !self.host_ids.contains(id) {
                self.host_ids.push(id.clone());
            }
        }
        self.take_what_waited(trades, turn)
    }

    /// Counts the executions that waited for this order: those under its ids, and the corrections
    /// of what it has. Each turn reads the list again: one that is booked takes older ones along.
    fn take_what_waited(&mut self, trades: &mut Trades, turn: &mut Turn) -> Result<(), IdError> {
        // Each turn takes one off the list, so there are never more turns than that.
        for _ in 0..trades.ledger.unmatched().count() {
            let Some(execution) = self.next_that_waited(trades) else {
                break;
            };
            self.fill(execution, trades, turn)?;
        }
        Ok(())
    }

    fn next_that_waited(&self, trades: &Trades) -> Option<ExecutionReport> {
        let mut waiting = trades.ledger.unmatched();
        let next = waiting.find(|execution| {
            let booked = trades.ledger.order_of(&execution.key);
            let is_own = booked.map_or_else(
                || self.has_host_id(&execution.ids),
                |order_id| order_id == self.id(),
            );
            is_own && self.can_have(execution)
        });
        next.cloned()
    }

    fn answered(&mut self, report: &OrderReport, turn: &mut Turn) -> Result<(), IdError> {
        if self.has_ended() {
            return Ok(());
        }
        match &report.status {
            ReportedStatus::Filled
            | ReportedStatus::Cancelled
            | ReportedStatus::Rejected { .. }
            | ReportedStatus::Expired => self.reported_over(report, turn),
            _ if self.is_unknown() => Ok(()),
            ReportedStatus::Working => self.shown_working(report, turn),
            ReportedStatus::CancelRefused => {
                if self.raise(report) {
                    let state = self.settled_by(false);
                    self.acknowledge(self.works(state, turn), turn)?;
                }
                self.cancel_refused(turn);
                Ok(())
            }
            ReportedStatus::ChangeRefused => self.change_refused(report, turn),
            ReportedStatus::NotFound | ReportedStatus::NotAccepted => self.not_found(turn),
            ReportedStatus::Unlisted => {
                // It can be the answer to the change (08 §Order, "Two kinds of refusal").
                if self.state == OrderState::ReplacePending && !self.asked {
                    self.ask_about_change(turn);
                }
                Ok(())
            }
        }
    }

    /// Whether the venue names a count, and the ledger has every execution up to it.
    fn ledger_has_all(&self, report: &OrderReport) -> bool {
        let filled = i64::from(self.filled_qty());
        report.filled.is_some_and(|counted| counted.get() <= filled)
    }

    /// Records what the word of the venue means for the order, which stands so from here on.
    fn acknowledge(&mut self, outcome: AckOutcome, turn: &mut Turn) -> Result<(), IdError> {
        self.stand(outcome.state());
        let acked = OrderAcked {
            order_id: self.id(),
            outcome,
            terms: self.terms,
            host_ids: self.new_host_ids(),
            reservation: self.reservation(),
        };
        self.record(Event::OrderAcked(acked), turn)?;
        if self.has_ended() {
            return self.end(self.state, turn);
        }
        Ok(())
    }

    /// Puts terms in force. An old message can still show the ones before them.
    fn set_terms(&mut self, terms: OrderTerms) {
        self.past_terms.push(mem::replace(&mut self.terms, terms));
    }

    /// Takes over the terms that the venue shows, when they have more contracts than those in force.
    /// Whoever changed the order, and however old the word is, too much counts then and never too
    /// little. No report brings the count down like this.
    fn raise(&mut self, report: &OrderReport) -> bool {
        let shown = report.terms.as_ref().and_then(|named| {
            let qty = NonZeroU32::new(u32::try_from(named.qty.get()).ok()?)?;
            let price = named.price.unwrap_or(self.terms.price);
            Some(OrderTerms {
                qty,
                price,
                ..self.terms
            })
        });
        let more = shown.filter(|shown| shown.qty > self.terms.qty);
        more.map(|more| self.set_terms(more)).is_some()
    }

    /// The venue shows the order working. That proves something about a cancel or a change only in
    /// the answer to a question that came after it.
    fn shown_working(&mut self, report: &OrderReport, turn: &mut Turn) -> Result<(), IdError> {
        let is_answer = self.asked && report.source == ReportSource::Query;
        if let Some(change) = self.change.filter(|change| shows(report, change)) {
            return self.changed(change, is_answer, report, turn);
        }
        let is_more = self.raise(report);
        if self.state != OrderState::Submitting && !is_answer && !is_more {
            return Ok(());
        }
        let state = self.settled_by(is_answer);
        self.acknowledge(self.works(state, turn), turn)
    }

    /// The order works, and that says nothing about a change that is open.
    fn works(&self, state: WorkingState, turn: &Turn) -> AckOutcome {
        if self.change.is_none() {
            return AckOutcome::Works(state);
        }
        let venue = EvidenceValue::Text(turn.venue().to_owned());
        let reason = Reason::new(ReasonCode::ChangeUnanswered, [("venue", venue)]);
        AckOutcome::ChangeUnsettled { state, reason }
    }

    /// The venue has the change in force.
    fn changed(
        &mut self,
        terms: OrderTerms,
        is_answer: bool,
        report: &OrderReport,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        // Executions that the ledger lacks still come, and they can be more than a smaller total.
        let qty = terms.qty.get();
        let at_venue = report.filled.map_or(i64::MAX, |counted| counted.get());
        let has_filled = qty <= self.filled_qty();
        let can_be_exceeded = qty < self.terms.qty.get() && at_venue > i64::from(qty);
        if (has_filled || can_be_exceeded) && !self.ledger_has_all(report) {
            self.ask_history(turn);
            return Ok(());
        }
        self.set_terms(terms);
        self.change = None;
        if has_filled {
            return self.acknowledge(AckOutcome::SmallerTotalFilled, turn);
        }
        let state = self.settled_by(is_answer);
        self.stand(state.into());
        let replaced = OrderReplaced {
            order_id: self.id(),
            state,
            terms,
            host_ids: self.new_host_ids(),
            reservation: self.reservation(),
        };
        self.record(Event::OrderReplaced(replaced), turn)?;
        Ok(())
    }

    /// The venue refused the cancel that is on its way. What the order is has to be asked
    /// (T-FSM-249), and the cancel comes again when it still works.
    fn cancel_refused(&mut self, turn: &mut Turn) {
        if self.state != OrderState::CancelPending || self.asked {
            return;
        }
        self.cancel_later(turn);
        self.look_up(turn);
    }

    /// The venue refused the change, so it can never take effect.
    fn change_refused(&mut self, report: &OrderReport, turn: &mut Turn) -> Result<(), IdError> {
        let is_more = self.raise(report);
        // The old quantity has filled, and only the venue can say that this was all (T-FSM-306).
        let has_filled = self.filled_qty() >= self.terms.qty.get();
        if self.change.is_none() || has_filled {
            if is_more {
                let state = self.settled_by(false);
                self.acknowledge(self.works(state, turn), turn)?;
            }
            if self.change.is_some() {
                self.ask_about_change(turn);
            }
            return Ok(());
        }
        self.change = None;
        self.change_was_refused = true;
        let code = report.venue_code.as_deref().unwrap_or("none");
        let text = |text: &str| EvidenceValue::Text(text.to_owned());
        let evidence = [("venue", text(turn.venue())), ("venue_code", text(code))];
        let outcome = AckOutcome::ChangeRefused {
            state: self.settled_by(false),
            reason: Reason::new(ReasonCode::VenueRejected, evidence),
            venue_text: report.venue_text.clone(),
        };
        self.acknowledge(outcome, turn)
    }

    /// The venue was asked and does not show the order. That proves nothing (REQ-A-026).
    fn not_found(&mut self, turn: &mut Turn) -> Result<(), IdError> {
        let attempt = NonZeroU32::MIN;
        match self.state {
            OrderState::Acked | OrderState::Partial => {
                self.become_unknown(UnknownCause::NotFound { attempt }, turn)
            }
            OrderState::ReplacePending if self.asked => {
                self.become_unknown(UnknownCause::ChangeUnanswered, turn)
            }
            // What is on its way has its own time.
            _ => Ok(()),
        }
    }

    /// The venue says that the order has ended. That counts when the ledger has every execution up
    /// to the venue's own count.
    fn reported_over(&mut self, report: &OrderReport, turn: &mut Turn) -> Result<(), IdError> {
        if !self.ledger_has_all(report) {
            return self.lacks_executions(turn);
        }
        let order_id = self.id();
        let (state, event) = match &report.status {
            ReportedStatus::Cancelled => (
                OrderState::Cancelled,
                Event::OrderCancelled(OrderCancelled {
                    order_id,
                    venue_code: report.venue_code.clone(),
                    venue_text: report.venue_text.clone(),
                    host_ids: self.new_host_ids(),
                }),
            ),
            ReportedStatus::Rejected { class, reason } => (
                OrderState::Rejected(*class),
                Event::OrderRejected(OrderRejected {
                    order_id,
                    class: *class,
                    reason: reason.clone(),
                    venue_text: report.venue_text.clone(),
                    host_ids: self.new_host_ids(),
                }),
            ),
            ReportedStatus::Expired => (
                OrderState::Expired,
                Event::OrderExpired(OrderExpired {
                    order_id,
                    host_ids: self.new_host_ids(),
                }),
            ),
            _ => return self.reported_filled(report, turn),
        };
        self.record(event, turn)?;
        self.end(state, turn)
    }

    /// The venue says that the order has ended, and the ledger does not add up to that.
    fn lacks_executions(&mut self, turn: &mut Turn) -> Result<(), IdError> {
        self.become_unknown(UnknownCause::ExecutionsMissing, turn)?;
        self.ask_history(turn);
        Ok(())
    }

    /// The venue calls the order filled, with less than the engine counts. An open change can
    /// explain that.
    fn reported_filled(&mut self, report: &OrderReport, turn: &mut Turn) -> Result<(), IdError> {
        let filled = self.filled_qty();
        let outcome = match self.change {
            Some(change) if change.qty.get() <= filled => {
                self.terms = change;
                AckOutcome::SmallerTotalFilled
            }
            Some(_) if self.terms.qty.get() == filled => AckOutcome::IncreaseNeverTookEffect,
            // Nothing explains it, so the order goes on counting. A message is checked with a
            // question.
            _ => {
                self.lacks_executions(turn)?;
                if report.source == ReportSource::Stream {
                    self.ask(turn);
                }
                return Ok(());
            }
        };
        self.change = None;
        self.acknowledge(outcome, turn)
    }

    /// Counts an execution that the ledger books, and that one books each once.
    fn fill(
        &mut self,
        execution: ExecutionReport,
        trades: &mut Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let Ok(qty) = u32::try_from(execution.qty.get()) else {
            return Ok(());
        };
        let booked = trades.book(self.created.trade_id, self.id(), &execution, turn)?;
        let Some(Booked {
            trade_id,
            corrects,
            counted_px: px,
            follows,
            ..
        }) = booked
        else {
            return Ok(());
        };
        let id = execution.key.native_exec_id().to_owned();
        self.fills.insert(id, Fill { qty, px });
        let was_over = self.has_ended();
        match self.state {
            _ if was_over => {}
            _ if self.filled_qty() >= self.qty_at_venue() => self.stand(OrderState::Filled),
            OrderState::Submitting | OrderState::Acked | OrderState::Partial => {
                self.stand(self.working().into());
            }
            _ => {}
        }
        let order = OrderFill {
            order_id: self.id(),
            state: self.state,
            filled_qty: self.filled_qty(),
            avg_px: self.average_price(),
            reservation: self.reservation(),
        };
        let now = ExecutionConfirmed {
            fact: BrokerFact::Fill { execution, order },
            trade_id: Some(trade_id),
        };
        let event = match corrects {
            None => Event::ExecutionConfirmed(now),
            Some(corrects) => Event::ExecutionCorrected(ExecutionCorrected { now, corrects }),
        };
        let cause = turn.record(Some(trade_id), event)?;
        for (trade_id, event) in follows {
            turn.record_after(cause, Some(trade_id), [event])?;
        }
        if self.has_ended() {
            return if was_over {
                Ok(())
            } else {
                self.end(self.state, turn)
            };
        }
        // One of the two quantities has filled. Only the venue can say whether that was all.
        let reached =
            |change: OrderTerms| self.filled_qty() >= change.qty.min(self.terms.qty).get();
        if self.change.is_some_and(reached) {
            self.ask_about_change(turn);
        }
        Ok(())
    }

    /// The price of all that has filled at a price that counts, to the nearest micro-dollar.
    fn average_price(&self) -> Option<Px> {
        let fills = self.fills.values();
        average_price(fills.filter_map(|fill| Some((fill.qty.into(), fill.px?))))
    }
}
