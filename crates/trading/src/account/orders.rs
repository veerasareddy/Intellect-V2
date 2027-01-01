//! The orders of the account, each through the states of 08 §Order.

mod ended;
mod ids;
mod imported;
mod known;
#[cfg(test)]
mod search;
mod unknown;

use super::ledger::{Booked, Ledger};
use super::others::{Other, Others};
use super::trade::Trades;
use super::{OwnerCommand, Refusal, RestoreError, Turn, Why};
use crate::risk::intent::Change;
use ids::{Names, Refused};
use intellect_core::contract::{ContractId, ExposureKey, Holding};
use intellect_core::enums::{Side, WealthPlan};
use intellect_core::event::{
    BrokerFact, Event, ExecutionConfirmed, ExecutionCorrected, OrderAcked, OrderCancelRequested,
    OrderCancelled, OrderCreated, OrderExpired, OrderFill, OrderNotSent, OrderRejected,
    OrderReplaceRequested, OrderReplaced, OrderSubmitted, OrderUnknown, Record,
    RiskReservationReleased, TradePlanned,
};
use intellect_core::id::{CommandId, EventId, IdError, OrderId, TradeId};
use intellect_core::num::{Money, Px};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::AccountRef;
use intellect_core::signal_types::OrderPrice;
use intellect_core::time::{MonoNs, TsNs};
use intellect_core::trading_types::{
    AckOutcome, CancelCause, ExecutionReport, Management, NativeId, OrderContract, OrderEnd,
    OrderLookup, OrderMark, OrderPurpose, OrderReport, OrderState, OrderTerms, QuestionNo,
    ReplaceMode, ReportedContract, ReportedIds, ReportedStatus, UnknownCause, VenueCommand,
    VenueOrder, VenueQuery, WorkingState,
};
use known::{Approved, Known, Wish};
use std::collections::HashSet;
use std::mem;
use std::num::NonZeroU32;
use std::time::Duration;
use unknown::{Answered, Inquiry};

#[derive(Debug, Default)]
#[cfg_attr(test, derive(Clone))]
pub(super) struct Orders {
    orders: Vec<Order>,
    /// The ids that a comparison has made known and that are of no order here (05 §1a).
    seen: HashSet<NativeId>,
    /// The last question for every order of the venue that has its answer.
    listed: Answered,
    others: Others,
}

/// What a new order is to be.
#[derive(Clone)]
pub(super) struct NewOrder {
    pub(super) contract: OrderContract,
    pub(super) purpose: OrderPurpose,
    pub(super) terms: OrderTerms,
    pub(super) wealth_plan: Option<WealthPlan>,
    pub(super) reservation: Money,
    /// It goes although the list of the venue is missing since the last return.
    pub(super) without_list: bool,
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
    /// Nobody has taken an execution that names one of them, in a contract that is not known.
    pub(super) is_named: bool,
}

/// An order as the engine knows it. It counts for all that can still fill until its end is proven.
#[derive(Debug)]
#[cfg_attr(test, derive(Clone))]
pub struct Order {
    /// What its records say. The rest lives in memory alone, and a restart begins it anew.
    known: Known,
    /// The ids of the venue that no record has yet. The next one of the order takes them.
    new_ids: Vec<NativeId>,
    held: Option<Held>,
    /// The end of the time that the venue has for its answer.
    answer_by: Option<MonoNs>,
    /// The question for the order whose answer settles its state.
    asked: Option<QuestionNo>,
    wanted_dead: Option<WantedDead>,
    /// The latest time that the venue has given for an end of the order.
    ended_at: Option<TsNs>,
    names: Names,
    inquiry: Inquiry,
    /// How long a strategy lets it wait for its fills. `None` for every other order.
    time_to_fill: Option<Duration>,
    /// When it left, on the clock that nobody can set. A restart works it out from the record.
    left_at: Option<MonoNs>,
    /// When it began, and when it stopped, to have ended beside its watch, by the times of the
    /// records. A restart reads it again.
    ended_beside_its_watch: Vec<(TsNs, bool)>,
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
    Cancel {
        cause: CancelCause,
        /// Another record says the wish, so it stays when the record of the cancel is dropped.
        has_wish: bool,
    },
    Change {
        terms: OrderTerms,
        /// The end of the approval, for one that adds exposure.
        expires_at: Option<TsNs>,
    },
}

/// Somebody wants the order dead. A state that takes no cancel and a refusal of the venue only
/// delay that: it is not forgotten until the order has ended.
#[derive(Clone, Copy, Debug)]
struct WantedDead {
    wish: Wish,
    not_before: MonoNs,
}

impl Orders {
    pub(super) fn get(&self, id: OrderId) -> Option<&Order> {
        self.orders.iter().find(|order| order.id() == id)
    }

    /// How the orders of a trade stand, and those of the trades that it continues: what they still
    /// fill goes to it. `chain` has the trade itself last.
    pub(super) fn standing(&self, chain: &[TradeId], ledger: &Ledger) -> Standing {
        let is_in = |order: &&Order| chain.contains(&order.known.created.trade_id);
        let is_named = |order: &Order| {
            let mut ids = ledger.ids_in_unknown_contracts(&order.known.created.account);
            ids.any(|ids| order.is_named_in(ids))
        };
        let all = || self.orders.iter().filter(is_in).map(|order| &order.known);
        // A trade that was imported lives by the one order that it came with.
        let entry = || all().filter(|order| order.is_entry() || order.is_imported());
        let is_exit = |order: &&Known| matches!(order.created.purpose, OrderPurpose::Exit(_));
        let own = |order: &&Known| Some(&order.created.trade_id) == chain.last();
        Standing {
            not_sent: entry().find_map(|order| order.not_sent.clone()),
            is_sent: entry().any(|order| !order.is_created()),
            entry_can_fill: entry().any(|order| !order.is_over()),
            can_fill: all().any(|order| !order.is_over()),
            exits: all().filter(own).filter(is_exit).count(),
            is_named: self.orders.iter().filter(is_in).any(is_named),
        }
    }

    fn of_trade(&self, trade_id: TradeId) -> impl Iterator<Item = &Order> {
        let is_own = move |order: &&Order| order.known.created.trade_id == trade_id;
        self.orders.iter().filter(is_own)
    }

    /// Ends what is left of the entry of a trade that holds nothing (T-FSM-137).
    pub(super) fn cancel_remainder(
        &mut self,
        trade_id: TradeId,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let entry = self.of_trade(trade_id).find(|order| order.known.is_entry());
        match entry.map(Order::id) {
            Some(entry) => self.cancel(entry, CancelCause::EntryRemainder, turn),
            None => Ok(()),
        }
    }

    /// Takes over a record of the journal, in the order of the journal.
    pub(super) fn replay(&mut self, record: &Record) -> Result<(), RestoreError> {
        match &record.event {
            Event::OrderCreated(created) => {
                self.orders.push(Order::new(created.clone(), record.ts_ns));
                return Ok(());
            }
            Event::VenueOrdersCompared(compared) => {
                self.compared(compared);
                return Ok(());
            }
            _ => {}
        }
        let Some(id) = known::subject(&record.event) else {
            return Ok(());
        };
        let Some(order) = self.orders.iter_mut().find(|order| order.id() == id) else {
            // The record of a create that never left can have been lost with its commit. What says
            // that nothing was sent then changes nothing (10 §2, "Emergency log").
            let is_of_a_lost_create = matches!(
                record.event,
                Event::OrderNotSent(_) | Event::RiskReservationReleased(_)
            );
            return match is_of_a_lost_create {
                true => Ok(()),
                false => Err(RestoreError::NoSuchOrder(record.event_id, id)),
            };
        };
        let command = record.causation_id;
        let command = command.and_then(|id| CommandId::from_bytes(*id.as_bytes()).ok());
        let key = record.idempotency_key;
        let command = command.map(|id| OwnerCommand { id, key });
        order.read(&record.event, record.ts_ns, command);
        Ok(())
    }

    /// After the last record: nobody knows what became of an order while the engine was away, so
    /// each that can still fill is asked for (T-FSM-145, T-FSM-251). No command of before is ever
    /// released.
    pub(super) fn restarted(&mut self, turn: &mut Turn) -> Result<(), IdError> {
        for order in &mut self.orders {
            order.inquiry.begin(turn);
            order.left_before_the_start(turn);
            order.restarted(turn)?;
        }
        Ok(())
    }

    /// Records a new order, after the trade that it opens. Its command waits for that record. Gives
    /// its id, or `None` when it is refused.
    pub(super) fn create(
        &mut self,
        trade_id: TradeId,
        opens: Option<TradePlanned>,
        new: NewOrder,
        turn: &mut Turn,
    ) -> Result<Option<OrderId>, IdError> {
        if let Some(reason) = self.reason_against(&new, turn) {
            turn.refuse(reason);
            return Ok(None);
        }
        let order_id = OrderId::draw(turn.wiring.ids, turn.ts_ns)?;
        let Some(identity) = (turn.wiring.identify)(order_id) else {
            turn.refuse(turn.not_ready("not connected"));
            return Ok(None);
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
            without_list: Some(new.without_list),
        };
        let record = turn.record(Some(trade_id), Event::OrderCreated(created.clone()))?;
        let command = Waiting::Place {
            expires_at: new.expires_at,
        };
        self.orders.push(Order {
            held: Some(Held { record, command }),
            ..Order::new(created, turn.ts_ns)
        });
        Ok(Some(order_id))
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
        let contract = order.known.created.contract.clone();
        let command = match waiting {
            Waiting::Place { expires_at } => {
                if let Some(reason) = expires_at.and_then(|end| turn.expired(end)) {
                    return order.not_sent(reason, turn);
                }
                let submitted = OrderSubmitted {
                    order_id: order.id(),
                };
                order.tell(Event::OrderSubmitted(submitted), turn)?;
                order.left_at = Some(turn.mono_ns);
                order.inquiry.begin(turn);
                VenueCommand::Place {
                    order: at_venue,
                    contract,
                    terms: order.known.terms,
                }
            }
            Waiting::Cancel { cause, .. } => {
                if cause == CancelCause::Replacement {
                    wait = wait.min(waits.replace_gap);
                }
                order.has_left(OrderState::CancelPending);
                VenueCommand::Cancel { order: at_venue }
            }
            Waiting::Change { terms, .. } => {
                order.has_left(OrderState::ReplacePending);
                order.names.has_sent_a_change = true;
                VenueCommand::Replace {
                    order: at_venue,
                    contract,
                    terms,
                }
            }
        };
        order.answer_by = Some(turn.after(wait));
        turn.step.commands.push(command);
        Ok(())
    }

    /// The created order of this record, while another submit has no answer from a venue that names
    /// an order only there. The comparison of 05 §1a is evidence only when one alone was on its
    /// way. Once the answer is lost, that comparison decides who may go.
    fn waits_in_line(&self, record: EventId, turn: &Turn) -> Option<OrderId> {
        if !names_in_the_answer(turn) {
            return None;
        }
        let is_it = |held: &Held| held.record == record;
        let mut created = self.orders.iter().filter(|order| order.known.is_created());
        let order = created.find(|order| order.held.as_ref().is_some_and(is_it))?;
        let is_on_its_way = |order: &Order| order.state() == OrderState::Submitting;
        let waits = self.orders.iter().any(is_on_its_way) || self.is_held_back(order);
        waits.then(|| order.id())
    }

    /// Whether a lost answer keeps this order from leaving.
    fn is_held_back(&self, order: &Order) -> bool {
        let created = &order.known.created;
        let side = created.terms.side;
        order.known.is_created() && self.holds_back(&created.contract, side, created.purpose)
    }

    /// Takes the command of a record back before it has left.
    pub(super) fn withdraw(
        &mut self,
        record: EventId,
        reason: Reason,
        trades: &Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let Some((order, waiting)) = self.take_held(record, turn) else {
            return Ok(());
        };
        match waiting {
            Waiting::Place { .. } => return order.not_sent(reason, turn),
            // Its record is dropped (10 §2), so the wish that lasts gets one of its own.
            Waiting::Cancel { has_wish, .. }
                if !has_wish && reason.code == ReasonCode::NoDurableRecord =>
            {
                let lasts = order.known.wish.is_some_and(|wish| order.lasts(&wish));
                if lasts {
                    order.known.wish_has_no_record();
                }
            }
            Waiting::Cancel { .. } => {}
            Waiting::Change { .. } => order.known.change_never_left(),
        }
        order.cancel_later(trades, turn);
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
                order.unanswered(turn)?;
            }
            if order.is_no_cover_any_more(turn) {
                order.become_unknown(UnknownCause::ChangeUnanswered, 0, turn)?;
            }
        }
        if !names_in_the_answer(turn) {
            return Ok(());
        }
        // An order that waits behind a lost answer does not wait without an end (05 §1a).
        let held_back = self.orders.iter().filter(|order| self.is_held_back(order));
        let held_back: Vec<OrderId> = held_back.map(Order::id).collect();
        let mut orders = self.orders.iter_mut();
        orders.try_for_each(|order| {
            if held_back.contains(&order.id()) {
                order.not_sent(submit_hold(turn), turn)?;
            }
            Ok(())
        })
    }

    /// Takes over what the venue says about an order.
    pub(super) fn reported(
        &mut self,
        report: &OrderReport,
        trades: &mut Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let Some((order, by)) = self.about(report, None, turn) else {
            return Ok(());
        };
        // The number says which question for the order this is the answer to.
        let is_named = report.order_id == Some(order.id());
        let answer = report.answer_to.filter(|_| is_named);
        if matches!(by, FoundBy::Identity) {
            let is_answer = answer.is_some_and(|to| turn.has_asked(to));
            trades.sync.hears_of(order.id(), report, is_answer);
        }
        let answer = answer.and_then(|to| order.inquiry.takes_answer(to, turn));
        order.hears(report, by, answer, trades, turn)
    }

    /// The order that a report is about, and what says so. `list`: the question of the list in which
    /// it stands.
    fn about(
        &mut self,
        report: &OrderReport,
        list: Option<QuestionNo>,
        turn: &Turn,
    ) -> Option<(&mut Order, FoundBy)> {
        if report.account != turn.account {
            return None;
        }
        let is_known = report.order_id.is_some_and(|id| self.get(id).is_some());
        let found = find(&mut self.orders, report.order_id, &report.ids, turn);
        // Nothing of an order that has not left is at the venue.
        let has_not_left = found.is_none() && is_known;
        let found = found.filter(|(order, _)| order.can_be(report));
        if found.is_none() && !has_not_left {
            // An adapter names one that is not here only when the venue has sent its mark back.
            let names_a_lost_one = report.order_id.is_some() && !is_known;
            let is_marked = names_a_lost_one || report.ids.client_ref.is_some();
            self.others.hear(report, is_marked, list, turn.asked.last);
        }
        found
    }

    /// Takes over the list of every order that the venue has. One that had left before the question
    /// for the list and that is not in it was not found. The list answers no question for an order,
    /// and it can show one order under several ids: then the one that works says what the order is.
    pub(super) fn listed(
        &mut self,
        answer: QuestionNo,
        account: &AccountRef,
        reports: &[OrderReport],
        trades: &mut Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        if *account != turn.account {
            return Ok(());
        }
        let list = Some(answer);
        let answer = self.listed.take(answer, turn);
        let mut found = Vec::new();
        for does_work in [true, false] {
            let shown = |report: &&OrderReport| shows_it_working(report) == does_work;
            let working = found.clone();
            for report in reports.iter().filter(shown) {
                let about = self.about(report, list, turn);
                if let Some((order, by)) = about.filter(|(order, _)| !working.contains(&order.id()))
                {
                    found.push(order.id());
                    if matches!(by, FoundBy::Identity) {
                        trades.sync.hears_of(order.id(), report, answer.is_some());
                    }
                    let asked = order.answer_in_the_list(answer, &by, turn);
                    order.hears(report, by, asked, trades, turn)?;
                }
            }
        }
        // A list that nobody has asked for, or an old one, can show an order. It misses none.
        let Some(answer) = answer else {
            return Ok(());
        };
        // The comparison looks for those without a name, and gives them one.
        let is_missing = |order: &&Order| {
            let is_sought = names_in_the_answer(turn) && order.is_nameless();
            let is_too_old = !order.inquiry.is_after_it_left(answer);
            !found.contains(&order.id()) && !is_sought && !is_too_old
        };
        let missing = self.orders.iter().filter(is_missing);
        let missing: Vec<OrderId> = missing.map(Order::id).collect();
        self.compare(answer, reports, trades, turn)?;
        let mut orders = self.orders.iter_mut();
        orders.try_for_each(|order| {
            if missing.contains(&order.id()) {
                order.not_found(false, turn)?;
            }
            Ok(())
        })
    }

    /// The order that a command is for, when something of it can still fill.
    fn open(&mut self, id: OrderId, turn: &mut Turn) -> Option<&mut Order> {
        let is_it = |order: &&mut Order| order.id() == id && !order.known.has_ended();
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
        if order.known.is_created() {
            let cause = EvidenceValue::Text(cause.to_string());
            let reason = Reason::new(ReasonCode::CancelledBeforeSend, [("cause", cause)]);
            return order.not_sent(reason, turn);
        }
        let command = turn.command;
        if order.want_dead(Wish { cause, command }, turn) {
            order.take_back(turn);
        }
        Ok(())
    }

    /// The reason of a cancel has ended, and the wish with it when it is one that does. A cancel
    /// that has left runs on (08 §Order, "A wanted cancel").
    pub(super) fn no_longer_wanted(
        &mut self,
        order_id: OrderId,
        cause: CancelCause,
        turn: &mut Turn,
    ) {
        let mut orders = self.orders.iter_mut();
        if let Some(order) = orders.find(|order| order.id() == order_id) {
            let is_of_the_window = cause == CancelCause::TradeWindowClosed;
            let ends = |wanted: WantedDead| {
                wanted.wish.cause == cause && (is_of_the_window || !order.lasts(&wanted.wish))
            };
            if order.wanted_dead.is_some_and(ends) {
                order.wanted_dead = None;
                order.take_back(turn);
            }
        }
    }

    /// The cancel by which the owner took a position over says that policy too (13 §5c). One that is
    /// decided again must not say it behind a newer word of the owner, or a restart would read the
    /// old word as the new one (10 §2, ADR-0058). `now` gives the policy of the trade of an order,
    /// and whether a flatten stands.
    pub(super) fn say_no_old_word(&mut self, now: impl Fn(TradeId) -> Option<(Management, bool)>) {
        let is_free = |order: &&mut Order| order.held.is_none() && order.known.is_settled();
        for order in self.orders.iter_mut().filter(is_free) {
            let Some(wanted) = &mut order.wanted_dead else {
                continue;
            };
            let CancelCause::OwnerTakesOver { target_pct } = wanted.wish.cause else {
                continue;
            };
            let Some((policy, flattens)) = now(order.known.created.trade_id) else {
                continue;
            };
            if policy == (Management::UserManaged { target_pct }) && !flattens {
                continue;
            }
            let ends_it = match policy {
                Management::UserManaged { target_pct } => {
                    let is_target = matches!(order.known.created.purpose, OrderPurpose::Protect(_));
                    !(is_target && target_pct.is_some())
                }
                _ => false,
            };
            // A wish with a record stands in front of the newer word, and lasts.
            if ends_it || order.known.wish == Some(wanted.wish) {
                wanted.wish.cause = CancelCause::Owner;
            } else {
                order.wanted_dead = None;
            }
        }
    }

    /// The owner wants other terms, and no change can leave now. An earlier one that has not left
    /// gives way all the same, because nobody wants it any more.
    pub(super) fn cannot_change_now(&mut self, order_id: OrderId, turn: &mut Turn) {
        let Some(order) = self.open(order_id, turn) else {
            return;
        };
        let waiting = order.held.as_ref().map(|held| held.command);
        if let Some(Waiting::Change { .. }) = waiting {
            order.take_back(turn);
        }
        turn.step.refused = Some(Refusal::NotNow(order_id));
    }

    /// Asks for the terms that the owner wants. An earlier change that has not left gives way.
    /// `raise` is the approval of these terms, when they add exposure.
    pub(super) fn change(
        &mut self,
        order_id: OrderId,
        (qty, price): (NonZeroU32, OrderPrice),
        raise: Option<&Change>,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let mark = match self.get(order_id).map(|it| it.created().purpose) {
            None | Some(OrderPurpose::Entry | OrderPurpose::Unknown) => None,
            // Only the protection moves a target and only its exit an order of an exit (13 §5c,
            // point 8).
            Some(OrderPurpose::Protect(mark) | OrderPurpose::Exit(mark)) => Some(mark),
        };
        self.change_as(mark, order_id, (qty, price), raise, turn)
    }

    /// The same, for whom the mark says.
    pub(super) fn change_as(
        &mut self,
        mark: Option<OrderMark>,
        order_id: OrderId,
        (qty, price): (NonZeroU32, OrderPrice),
        raise: Option<&Change>,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let Some(order) = self.open(order_id, turn) else {
            return Ok(());
        };
        let in_force = order.known.terms;
        let terms = OrderTerms {
            qty,
            price,
            ..in_force
        };
        if let Some(reason) = order.reason_against(terms).filter(|_| raise.is_none()) {
            turn.refuse(reason);
            return Ok(());
        }
        if order.wanted_dead.is_some() || !order.known.is_settled() {
            turn.step.refused = Some(Refusal::NotNow(order_id));
            return Ok(());
        }
        if terms == in_force && order.sent_change().is_none() {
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
            reservation: order.reservation_with(raise),
            adds_exposure: Some(raise.is_some()),
        };
        let record = order.tell(Event::OrderReplaceRequested(requested), turn)?;
        let expires_at = raise.map(|raise| raise.expires_at);
        let command = Waiting::Change { terms, expires_at };
        order.held = Some(Held { record, command });
        Ok(())
    }

    /// When the approval of the change ends that waits for this record.
    pub(super) fn end_of_raise(&self, record: EventId) -> Option<TsNs> {
        let mut held = self.orders.iter().filter_map(|order| order.held.as_ref());
        match held.find(|held| held.record == record)?.command {
            Waiting::Change { expires_at, .. } => expires_at,
            Waiting::Place { .. } | Waiting::Cancel { .. } => None,
        }
    }

    /// Decides the cancels whose time has come: the last thing in every step, so that whatever has
    /// made an order ready for its cancel is followed by it. `is_cut_off`: the venue is away, so
    /// each waits for its return.
    pub(super) fn cancel_what_is_wanted_dead(
        &mut self,
        is_cut_off: bool,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let mut orders = self.orders.iter_mut();
        orders.try_for_each(|order| order.decide_cancel(is_cut_off, turn))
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
                order.is_hinted_at(turn);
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
        if let Some(follows) = trades.keep_unmatched(&execution, turn.ts_ns) {
            let fact = BrokerFact::Unmatched(execution);
            let trade_id = None;
            let confirmed = ExecutionConfirmed { fact, trade_id };
            let record = turn.record(trade_id, Event::ExecutionConfirmed(confirmed))?;
            for (trade_id, event) in follows {
                turn.record_after(record, Some(trade_id), [event])?;
            }
        }
        Ok(())
    }

    /// Whether a sale under these ids can be of a sell of the engine: nobody knows what became of
    /// it, or it is open and a change of it is on its way, which can bring a new id.
    pub(super) fn can_have_sold(&self, exposure: &ExposureKey, ids: &ReportedIds) -> bool {
        let mut orders = self.orders.iter();
        orders.any(|order| {
            let created = &order.known.created;
            let contract = Holding::Contract(created.contract.contract_id.clone());
            let is_there = created.terms.side == Side::Sell && contract == exposure.holding;
            let has_a_new_name = !order.has_ended() && order.sent_change().is_some();
            is_there && (order.may_be(ids) || has_a_new_name)
        })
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
    let by_mark = |order: &Order| order.is_marked_in(ids);
    let mark = match turn.wiring.capabilities.lookup {
        OrderLookup::ByClientRef => FoundBy::Identity,
        _ => FoundBy::Hint,
    };
    // Nothing of a created order is at the venue, so nothing there is about it.
    let first = |is_it: &dyn Fn(&Order) -> bool| {
        let mut orders = orders.iter();
        orders.position(|order| !order.known.is_created() && is_it(order))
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

fn shows_it_working(report: &OrderReport) -> bool {
    report.status == ReportedStatus::Working
}

/// Whether the report says that the order, or one id of it, has ended.
const fn names_an_end(report: &OrderReport) -> bool {
    matches!(
        report.status,
        ReportedStatus::Filled
            | ReportedStatus::Cancelled
            | ReportedStatus::Rejected { .. }
            | ReportedStatus::Expired
    )
}

/// The order goes on as it was, because the venue has refused the change of it.
fn refused(refusal: &Refused, state: WorkingState, turn: &Turn) -> AckOutcome {
    let text = |text: &str| EvidenceValue::Text(text.to_owned());
    let code = refusal.code.as_deref().unwrap_or("none");
    let evidence = [("venue", text(turn.venue())), ("venue_code", text(code))];
    AckOutcome::ChangeRefused {
        state,
        reason: Reason::new(ReasonCode::ChangeRefused, evidence),
        venue_text: refusal.text.clone(),
    }
}

/// Whether the venue names two times and the first is the earlier one.
fn is_before(first: Option<TsNs>, second: Option<TsNs>) -> bool {
    let both = first.zip(second);
    both.is_some_and(|(first, second)| first.0 < second.0)
}

/// The later of two times of the venue, as far as it names them.
fn later(before: Option<TsNs>, now: Option<TsNs>) -> Option<TsNs> {
    if before.is_none() || is_before(before, now) {
        now
    } else {
        before
    }
}

/// Which of two causes to keep: the one that stands longer. The owner's word is never taken back,
/// and an order that is too much stays so. The kill switch holds until its release, and a planned
/// stop until the next start. The others end with their reason, but not for an entry: there only
/// the liquidation window does.
const fn strength(cause: CancelCause) -> u8 {
    match cause {
        CancelCause::Owner
        | CancelCause::OwnerTakesOver { .. }
        | CancelCause::ExcessRule
        | CancelCause::CameBack => 4,
        CancelCause::KillSwitch => 3,
        CancelCause::PlatformStopping => 2,
        CancelCause::EntryTimeout
        | CancelCause::StrategyNotActive
        | CancelCause::EntryRemainder
        | CancelCause::Replacement
        | CancelCause::StopLadder => 1,
        CancelCause::TradeWindowClosed => 0,
    }
}

/// Whether the terms asked for are for more contracts than those in force, or can cost more for
/// each (30 §5).
pub(super) fn adds_exposure(
    in_force: (NonZeroU32, OrderPrice),
    asked: (NonZeroU32, OrderPrice),
) -> bool {
    let costs_more = match (in_force.1, asked.1) {
        (OrderPrice::Limit(now), OrderPrice::Limit(asked)) => asked > now,
        // The cost of a market order has no bound to compare.
        (now, asked) => now != asked,
    };
    costs_more || asked.0 > in_force.0
}

/// The one of the two at which a contract can cost more. The cost of a market order has no bound.
pub(super) fn dearer(one: OrderPrice, other: OrderPrice) -> OrderPrice {
    match (one, other) {
        (OrderPrice::Limit(one), OrderPrice::Limit(other)) => OrderPrice::Limit(one.max(other)),
        _ => OrderPrice::Market,
    }
}

impl Order {
    fn new(created: OrderCreated, created_at: TsNs) -> Self {
        Self {
            known: Known::new(created, created_at),
            new_ids: Vec::new(),
            held: None,
            answer_by: None,
            asked: None,
            wanted_dead: None,
            ended_at: None,
            names: Names::default(),
            inquiry: Inquiry::new(),
            time_to_fill: None,
            left_at: None,
            ended_beside_its_watch: Vec::new(),
        }
    }

    pub fn state(&self) -> OrderState {
        self.known.state
    }

    pub fn contract(&self) -> &ContractId {
        &self.known.created.contract.contract_id
    }

    /// The sum of the executions, and nothing else (REQ-SAF-005).
    pub fn filled_qty(&self) -> u32 {
        self.known.filled_qty()
    }

    /// What can still fill (13 §1). It is zero only with the evidence that ended the order. While
    /// a change is open, the larger of both quantities counts, from the record of the change on.
    pub fn open_qty(&self) -> u32 {
        self.known.open_qty()
    }

    /// Whether anything of it can still fill, be it known how much or not.
    pub(super) fn can_fill(&self) -> bool {
        self.open_qty() > 0 || self.may_be_larger()
    }

    /// Whether an execution above all that was known of it has shown that it was made larger at the
    /// broker, and not by how much (T-FSM-369). After a restart its records say so too.
    pub(super) fn may_be_larger(&self) -> bool {
        let is_unknown = matches!(
            self.state(),
            OrderState::Unknown(_) | OrderState::UnknownOwnerAcknowledged
        );
        is_unknown && self.open_qty() == 0
    }

    /// How much of it can have filled by all that is known.
    fn most_that_can_fill(&self) -> u32 {
        let known = &self.known;
        let of_the_end = known.rested_on.filter(|_| known.has_ended());
        match of_the_end {
            Some(rested_on) => rested_on.max(known.larger_qty()),
            None => self.qty_at_venue().max(known.total_before),
        }
    }

    /// What the order holds of the risk capital, for the part that can still fill (30 §5). A part
    /// of a micro-dollar is held as a whole one.
    pub fn reservation(&self) -> Money {
        self.known.reservation()
    }

    /// Whether its end was wrong. Then it is no coverage and no order of an exit any more, also
    /// after a restart (08 §Order).
    pub fn came_back(&self) -> bool {
        self.known.came_back
    }

    /// The change that has left, and that the venue has not settled.
    fn sent_change(&self) -> Option<OrderTerms> {
        let waits = |held: &Held| matches!(held.command, Waiting::Change { .. });
        let has_left = !self.held.as_ref().is_some_and(waits);
        self.known.change.filter(|_| has_left)
    }

    /// The most that can have filled in the end, with the terms that the venue can have.
    fn qty_at_venue(&self) -> u32 {
        let changed = self.sent_change().map_or(0, |terms| terms.qty.get());
        self.known.total.max(changed)
    }

    fn id(&self) -> OrderId {
        self.known.id()
    }

    fn working(&self) -> WorkingState {
        if self.filled_qty() == 0 {
            WorkingState::Acked
        } else {
            WorkingState::Partial
        }
    }

    /// Whether this is the answer that the state of the order waits for.
    fn settles_it(&self, answer: Option<QuestionNo>) -> bool {
        self.asked.is_some() && answer >= self.asked
    }

    /// Where a word of the venue about the terms leaves the order. A cancel that is on its way
    /// stays so until the answer to a question settles it.
    fn settled_by(&mut self, is_answer: bool) -> WorkingState {
        if is_answer {
            self.asked = None;
        } else if self.state() == OrderState::CancelPending {
            return WorkingState::CancelPending;
        }
        self.working()
    }

    /// Whether only the answer to a change to these terms could be taken for it.
    fn would_know_the_answer(&self, terms: &OrderTerms) -> bool {
        let is_first = self.sent_change().is_none() && self.known.ids_before_refusal.is_none();
        is_first && !self.known.past_terms.contains(terms)
    }

    /// The reason against terms with which an entry could cost more than it can now (30 §5).
    fn reason_against(&self, asked: OrderTerms) -> Option<Reason> {
        let limit = |terms: OrderTerms| match terms.price {
            OrderPrice::Limit(limit) => Some(limit),
            OrderPrice::Market => None,
        };
        let allowed = self.least_terms();
        let qty = |terms: OrderTerms| EvidenceValue::Integer(terms.qty.get().into());
        let price = |limit: Option<Px>| limit.map_or(EvidenceValue::Absent, EvidenceValue::Price);
        let evidence = [
            ("allowed_qty", qty(allowed)),
            ("asked_qty", qty(asked)),
            ("allowed_limit", price(limit(allowed))),
            ("asked_limit", price(limit(asked))),
        ];
        let is_raise = self.is_raised_by(asked);
        is_raise.then(|| Reason::new(ReasonCode::IntentTermsChanged, evidence))
    }

    /// What it holds from the record of a change on: the higher amount of the two terms (30 §5).
    fn reservation_with(&self, raise: Option<&Change>) -> Money {
        let held = self.reservation();
        let raised = raise.map_or(0, |raise| {
            let approved = Approved {
                amount: raise.reservation,
                qty: raise.qty,
            };
            approved.holds(raise.qty.get().saturating_sub(self.filled_qty()))
        });
        Money::from_micros(raised.max(held.micros()), held.currency())
    }

    fn host_ids(&self) -> impl Iterator<Item = &NativeId> {
        self.known.host_ids.iter().chain(&self.new_ids)
    }

    /// Whether the venue has not named it.
    fn is_nameless(&self) -> bool {
        self.host_ids().next().is_none()
    }

    fn at_venue(&self) -> VenueOrder {
        VenueOrder {
            order_id: self.id(),
            account: self.known.created.account.clone(),
            identity: self.known.created.identity.clone(),
            host_ids: self.host_ids().cloned().collect(),
        }
    }

    fn has_host_id(&self, ids: &ReportedIds) -> bool {
        self.host_ids().any(|id| ids.host_ids.contains(id))
    }

    /// Whether the number in the ids is that of this order. `None` when they say nothing about it:
    /// a number counts only in the connection that gave it.
    fn number_in(&self, ids: &ReportedIds) -> Option<bool> {
        let identity = &self.known.created.identity;
        if ids.connection.as_ref() != Some(&identity.connection) {
            return None;
        }
        Some(identity.native_order_id.as_ref()? == ids.native_order_id.as_ref()?)
    }

    /// Whether the ids have the engine's own mark of this order, and no number that says otherwise.
    fn is_marked_in(&self, ids: &ReportedIds) -> bool {
        let mark = &self.known.created.identity.client_ref;
        mark.is_some() && *mark == ids.client_ref && self.number_in(ids).is_none()
    }

    /// Whether the ids name this order, be it only as a hint.
    fn is_named_in(&self, ids: &ReportedIds) -> bool {
        self.has_host_id(ids) || self.number_in(ids) == Some(true) || self.is_marked_in(ids)
    }

    /// Whether what a venue names is the contract and the side of this order. Another one says that
    /// an id is wrong. A reference that the mapping does not know contradicts nothing.
    fn is_for(&self, contract: &ReportedContract, side: Side) -> bool {
        let created = &self.known.created;
        let contract_id = &created.contract.contract_id;
        let own = |holding: &Holding| matches!(holding, Holding::Contract(id) if id == contract_id);
        side == created.terms.side && contract.holding.as_ref().is_none_or(own)
    }

    /// Whether the execution can be one of this order.
    fn can_have(&self, execution: &ExecutionReport) -> bool {
        *execution.key.account() == self.known.created.account
            && self.is_for(&execution.contract, execution.side)
            && u32::try_from(execution.qty.get()).is_ok()
    }

    fn tell(&mut self, event: Event, turn: &mut Turn) -> Result<EventId, IdError> {
        self.tell_in(self.known.created.trade_id, event, turn)
    }

    /// Hands over a record, after the order has read it as it would after a restart. What the order
    /// counts and holds by then goes into it.
    fn tell_in(
        &mut self,
        trade_id: TradeId,
        mut event: Event,
        turn: &mut Turn,
    ) -> Result<EventId, IdError> {
        let was = self.state();
        let had_ended = self.known.rested_on.is_some();
        self.read(&event, turn.ts_ns, turn.command);
        let host_ids = &self.known.host_ids;
        self.new_ids.retain(|id| !host_ids.contains(id));
        if self.known.change.is_none() {
            self.names.refusal = None;
        }
        self.stands_after(was);
        self.known.fill_in(&mut event);
        if had_ended && self.known.rested_on.is_none() {
            self.wants_no_comeback(turn);
        }
        turn.record(Some(trade_id), event)
    }

    /// The end of the order was wrong. Everything since was decided as if it were dead, so it has
    /// to be (T-FSM-312).
    fn wants_no_comeback(&mut self, turn: &Turn) {
        let (cause, command) = (CancelCause::CameBack, None);
        self.want_dead(Wish { cause, command }, turn);
        if let Some(wanted) = &mut self.wanted_dead {
            wanted.not_before = turn.mono_ns;
        }
    }

    /// Keeps the wish that stands longer. Gives whether it is this one.
    fn want_dead(&mut self, wish: Wish, turn: &Turn) -> bool {
        let is_entry = self.known.is_entry();
        match &mut self.wanted_dead {
            // The cancel stays the same. Were it withdrawn and decided again as that of another
            // target, no log could take it before the Resume, and the exit would wait (ADR-0058).
            Some(wanted)
                if !is_entry
                    && wanted.wish.cause == CancelCause::Replacement
                    && wish.cause == CancelCause::StopLadder =>
            {
                wanted.wish = wish;
                return false;
            }
            Some(wanted) if strength(wanted.wish.cause) >= strength(wish.cause) => return false,
            Some(wanted) => wanted.wish = wish,
            none => {
                let not_before = turn.mono_ns;
                *none = Some(WantedDead { wish, not_before });
            }
        }
        true
    }

    /// Whether the wish lasts until the order has ended, whatever becomes of its reason (08 §Order,
    /// "A wanted cancel").
    fn lasts(&self, wish: &Wish) -> bool {
        self.known.is_entry() || strength(wish.cause) > 1
    }

    fn has_left(&mut self, state: OrderState) {
        let was = self.state();
        self.known.has_left(state);
        self.stands_after(was);
    }

    /// A deadline, a question and a command that waits belong to the state that set them. Whether a
    /// part of a working order has filled makes no difference to them.
    fn stands_after(&mut self, was: OrderState) {
        let was_settled = matches!(was, OrderState::Acked | OrderState::Partial);
        if self.state() != was && !(was_settled && self.known.is_settled()) {
            self.answer_by = None;
            self.asked = None;
            self.drop_held();
        }
        if !self.known.is_unknown() && !self.known.is_watched {
            self.inquiry.settle(self.known.has_ended());
        }
    }

    /// Gives whether a command waited. Then it never leaves.
    fn drop_held(&mut self) -> bool {
        let held = self.held.take();
        if let Some(Waiting::Change { .. }) = held.as_ref().map(|held| held.command) {
            self.known.change_never_left();
        }
        held.is_some()
    }

    fn restarted(&mut self, turn: &mut Turn) -> Result<(), IdError> {
        let not_before = turn.mono_ns;
        self.names.has_sent_a_change = self.known.has_changed;
        let wish = self.known.wish.filter(|wish| self.lasts(wish));
        self.wanted_dead = wish.map(|wish| WantedDead { wish, not_before });
        let cause = match self.state() {
            _ if self.known.has_ended() => return Ok(()),
            OrderState::Created | OrderState::Submitting => UnknownCause::PossiblySent,
            _ if self.known.is_unknown() => self.known.lost_by,
            _ => UnknownCause::Restarted,
        };
        self.become_unknown(cause, 0, turn)?;
        if self.known.rested_on.is_some() {
            self.inquiry.corrected(turn);
        }
        Ok(())
    }

    /// Records that nothing is held any more, when nothing of the order can fill.
    fn let_go(&mut self, turn: &mut Turn) -> Result<(), IdError> {
        if self.known.is_over() {
            let order_id = self.id();
            let released = RiskReservationReleased { order_id };
            self.tell(Event::RiskReservationReleased(released), turn)?;
        }
        Ok(())
    }

    fn not_sent(&mut self, reason: Reason, turn: &mut Turn) -> Result<(), IdError> {
        let order_id = self.id();
        let not_sent = OrderNotSent { order_id, reason };
        self.tell(Event::OrderNotSent(not_sent), turn)?;
        self.let_go(turn)
    }

    /// Nobody knows what became of the order, from here on or still. `shown` is the most that the
    /// venue has shown of it. A record that would say nothing new is none. The venue is asked at
    /// the end of the step.
    fn become_unknown(
        &mut self,
        cause: UnknownCause,
        shown: u32,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let counted = self.known.counted();
        let is_known = self.known.is_unknown() && self.known.lost_by == cause;
        if is_known && shown <= counted && self.new_ids.is_empty() {
            return Ok(());
        }
        let unknown = OrderUnknown {
            order_id: self.id(),
            cause,
            owner_acknowledged: self.state() == OrderState::UnknownOwnerAcknowledged,
            host_ids: mem::take(&mut self.new_ids),
            counted_qty: counted.max(shown),
            // Of before. `tell_in` puts the amount for the quantity of this record in its place.
            reservation: self.reservation(),
        };
        self.tell(Event::OrderUnknown(unknown), turn)?;
        Ok(())
    }

    /// Asks the venue for the order, and gives the number of the question. One that has no name
    /// there is found by the comparison of 05 §1a alone. A venue whose lookup is HISTORY_ONLY has
    /// no lookup by id: the order sync and the history settle the order there (ADR-0061).
    fn ask(&mut self, turn: &mut Turn) -> Option<QuestionNo> {
        let identity = &self.known.created.identity;
        let named = identity.native_order_id.is_some() || identity.client_ref.is_some();
        if (!named && self.is_nameless()) || names_in_the_answer(turn) {
            return None;
        }
        let order = self.at_venue();
        let question = turn.ask(|no, _| VenueQuery::Order { no, order });
        self.inquiry.leaves(question, turn);
        Some(question)
    }

    /// A word leaves open what the order is, so the venue is asked until it has answered: at once,
    /// or not before the time of the next question. After an earlier such word that has its time.
    fn wants_an_answer(&mut self, at_once: bool, turn: &mut Turn) {
        if !self.inquiry.wants(turn) {
            return;
        }
        if at_once {
            self.ask(turn);
        } else {
            self.inquiry.ask_later(turn);
        }
    }

    /// Something names the mark of the order alone. The answer brings the ids that prove whose it
    /// is. It can name the mark alone too, so one question serves until its own answer has come.
    fn is_hinted_at(&mut self, turn: &mut Turn) {
        if !self.inquiry.is_wanted() {
            self.wants_an_answer(true, turn);
        }
    }

    /// Asks for the order, and lets the answer settle its state.
    fn look_up(&mut self, turn: &mut Turn) {
        self.asked = self.ask(turn);
    }

    /// Withdraws a cancel or a change that has not left and that nothing asks for any more
    /// (T-FSM-252).
    fn take_back(&mut self, turn: &mut Turn) {
        if self.drop_held() {
            self.look_up(turn);
        }
    }

    /// Whether one of the two quantities of an open change has filled. Only the venue can say
    /// whether that was all.
    fn has_reached_a_change(&self) -> bool {
        let in_force = self.known.total;
        let reached = |change: OrderTerms| self.filled_qty() >= change.qty.get().min(in_force);
        self.sent_change().is_some_and(reached)
    }

    /// Asks whether a change took effect, until the venue has answered. The time that it has for a
    /// word about the change runs on.
    fn ask_about_change(&mut self, turn: &mut Turn) {
        self.inquiry.wants(turn);
        let question = self.ask(turn);
        if self.state() == OrderState::ReplacePending {
            self.asked = self.asked.or(question);
        }
    }

    /// The venue has not answered in time.
    fn unanswered(&mut self, turn: &mut Turn) -> Result<(), IdError> {
        if self.state() == OrderState::ReplacePending && self.asked.is_none() {
            self.ask_about_change(turn);
            if self.asked.is_some() {
                // The answer to the question has its own time.
                self.answer_by = Some(turn.after(turn.wiring.waits.ack_timeout));
                return Ok(());
            }
        }
        let cause = match self.state() {
            OrderState::ReplacePending => UnknownCause::ChangeUnanswered,
            OrderState::CancelPending => UnknownCause::CancelUnanswered,
            _ => UnknownCause::SubmitUnanswered,
        };
        self.become_unknown(cause, 0, turn)
    }

    /// A cancel that did not work is decided again after a step of the ladder (13 §5c, point 7), as
    /// long as one is in the version that the trade was made under (13 §4).
    fn cancel_later(&mut self, trades: &Trades, turn: &Turn) {
        let settings = trades.ladder(self.known.created.trade_id, turn);
        if let Some((wanted, settings)) = self.wanted_dead.as_mut().zip(settings) {
            wanted.not_before = turn.after(settings.rung_interval);
        }
    }

    /// Decides the cancel when the order takes one now. A wish that has to wait gets a record when
    /// it lasts and the last one does not say it yet, so that a restart does not forget it.
    fn decide_cancel(&mut self, is_cut_off: bool, turn: &mut Turn) -> Result<(), IdError> {
        let Some(wanted) = self.wanted_dead.filter(|_| !self.known.has_ended()) else {
            return Ok(());
        };
        let wish = wanted.wish;
        let is_time = wanted.not_before.0 <= turn.mono_ns.0;
        let can_take_one = self.known.is_settled() && self.held.is_none();
        let is_ready = can_take_one && is_time && !is_cut_off;
        let is_recorded = self.known.wish == Some(wish);
        if !is_ready && (is_recorded || !self.lasts(&wish)) {
            return Ok(());
        }
        // It can be long since the owner gave the command.
        turn.command = wish.command;
        let requested = OrderCancelRequested {
            order_id: self.id(),
            cause: wish.cause,
            is_wish: !is_ready,
        };
        let record = self.tell(Event::OrderCancelRequested(requested), turn)?;
        if is_ready {
            let command = Waiting::Cancel {
                cause: wish.cause,
                has_wish: is_recorded,
            };
            self.held = Some(Held { record, command });
        }
        Ok(())
    }

    /// Takes over a word that is about this order. `answer` is the question of the order that it
    /// answers.
    fn hears(
        &mut self,
        report: &OrderReport,
        by: FoundBy,
        answer: Option<QuestionNo>,
        trades: &mut Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        match by {
            FoundBy::Hint => {
                self.is_hinted_at(turn);
                Ok(())
            }
            FoundBy::Identity => {
                self.learn(&report.ids, trades, turn)?;
                self.answered(report, answer, trades, turn)?;
                let is_open = self.has_reached_a_change() && !self.known.has_ended();
                if answer.is_some() && is_open {
                    self.wants_an_answer(false, turn);
                }
                self.records_its_ids(turn)
            }
        }
    }

    /// Adds the ids that the venue gives the order, and the executions that came under them before.
    fn learn(
        &mut self,
        ids: &ReportedIds,
        trades: &mut Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        for id in &ids.host_ids {
            if !self.host_ids().any(|known| known == id) {
                self.new_ids.push(id.clone());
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
            if !trades.ledger.can_be_taken(&execution.key) {
                return false;
            }
            let booked = trades.ledger.order_of(&execution.key);
            let is_own = booked.map_or_else(
                || self.has_host_id(&execution.ids),
                |order_id| order_id == self.id(),
            );
            is_own && self.can_have(execution)
        });
        next.cloned()
    }

    fn answered(
        &mut self,
        report: &OrderReport,
        answer: Option<QuestionNo>,
        trades: &Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        self.hears_of_its_ids(report, answer, turn);
        self.takes_over(report, answer, trades, turn)?;
        self.judges_its_end(turn);
        Ok(())
    }

    fn takes_over(
        &mut self,
        report: &OrderReport,
        answer: Option<QuestionNo>,
        trades: &Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        match &report.status {
            ReportedStatus::Filled
            | ReportedStatus::Cancelled
            | ReportedStatus::Rejected { .. }
            | ReportedStatus::Expired => self.reported_over(report, answer, trades, turn),
            ReportedStatus::Working if self.known.has_ended() => self.comes_back(report, turn),
            ReportedStatus::Working => self.shown_working(report, answer, turn),
            _ if self.known.has_ended() => Ok(()),
            // Only the time for this answer was over.
            ReportedStatus::ChangeRefused
                if self.known.is_unknown()
                    && self.known.lost_by == UnknownCause::ChangeUnanswered
                    && !self.is_in_doubt(report, answer) =>
            {
                self.change_refused(report, turn)
            }
            // It settles nothing, and it can still show more contracts.
            _ if self.known.is_unknown() => {
                self.count_more(report, turn)?;
                match report.status {
                    ReportedStatus::ChangeRefused => {
                        self.keeps_the_refusal(report);
                        Ok(())
                    }
                    // Without a question of now it is an old word, and proves nothing.
                    ReportedStatus::NotFound | ReportedStatus::NotAccepted if answer.is_some() => {
                        self.not_found(self.is_denied_by(report, answer, turn), turn)
                    }
                    _ => Ok(()),
                }
            }
            ReportedStatus::CancelRefused => {
                self.count_more(report, turn)?;
                self.cancel_refused(trades, turn);
                Ok(())
            }
            ReportedStatus::ChangeRefused => self.change_refused(report, turn),
            ReportedStatus::NotFound | ReportedStatus::NotAccepted => {
                self.count_more(report, turn)?;
                if answer.is_some() {
                    self.not_found(false, turn)?;
                }
                Ok(())
            }
            ReportedStatus::Unlisted => {
                self.count_more(report, turn)?;
                // It can be the answer to the change (08 §Order, "Two kinds of refusal").
                if self.state() == OrderState::ReplacePending && self.asked.is_none() {
                    self.ask_about_change(turn);
                }
                Ok(())
            }
        }
    }

    /// The venue shows an order working that has ended (T-FSM-312). After the end of its watch a
    /// contract has expired, and nothing is left that could work.
    fn comes_back(&mut self, report: &OrderReport, turn: &mut Turn) -> Result<(), IdError> {
        let is_older = is_before(report.venue_ts, self.ended_at);
        let is_done = match self.state() {
            OrderState::Filled => !self.shows_a_wrong_total(report),
            state => state == OrderState::OffPlatformResolved,
        };
        if is_older || is_done {
            return Ok(());
        }
        let terms = self.more_shown(report).unwrap_or(self.known.terms);
        self.acknowledge(self.works(self.working(), turn), terms, turn)
    }

    /// Whether a filled order that the venue shows working had ended with too few contracts, or was
    /// made larger at the broker (T-FSM-367). A word with fewer filled than the ledger has is an
    /// old one.
    fn shows_a_wrong_total(&self, report: &OrderReport) -> bool {
        let filled = self.filled_qty();
        let larger = self.known.larger_qty();
        let named = report.terms.as_ref().map(|named| named.qty.get());
        let is_open = report.filled.is_none_or(|counted| {
            let counted = counted.get();
            counted >= i64::from(filled) && counted < named.unwrap_or(larger.into())
        });
        named.unwrap_or(0).max(larger.into()) > filled.into() && is_open
    }

    /// Whether the venue names a count, and the ledger has every execution up to it.
    fn ledger_has_all(&self, report: &OrderReport) -> bool {
        let filled = i64::from(self.filled_qty());
        report.filled.is_some_and(|counted| counted.get() <= filled)
    }

    /// Records what the word of the venue means for the order, which stands so from here on.
    fn acknowledge(
        &mut self,
        outcome: AckOutcome,
        terms: OrderTerms,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let acked = OrderAcked {
            order_id: self.id(),
            outcome,
            terms,
            host_ids: mem::take(&mut self.new_ids),
            reservation: self.reservation(),
        };
        self.tell(Event::OrderAcked(acked), turn)?;
        self.let_go(turn)
    }

    /// The most contracts that the venue shows for the order. Its own count says something new only
    /// when the ledger lacks executions.
    fn shown_qty(&self, report: &OrderReport) -> u32 {
        // Nothing fills any more under an id that has ended.
        let named = report.terms.as_ref().filter(|_| !names_an_end(report));
        let named = named.map(|named| named.qty.get());
        let filled = i64::from(self.filled_qty());
        let counted = report.filled.map(|counted| counted.get());
        let shown = named.max(counted.filter(|counted| *counted > filled));
        shown.and_then(|qty| u32::try_from(qty).ok()).unwrap_or(0)
    }

    /// The terms that the venue shows, when they have more contracts than those in force. Whoever
    /// changed the order, and however old the word is, too much counts then and never too little.
    /// No report brings the count down like this.
    fn more_shown(&self, report: &OrderReport) -> Option<OrderTerms> {
        let in_force = self.known.terms;
        let qty = NonZeroU32::new(self.shown_qty(report))?;
        let price = report.terms.as_ref().and_then(|named| named.price);
        let shown = OrderTerms {
            qty,
            price: price.unwrap_or(in_force.price),
            ..in_force
        };
        (qty > in_force.qty).then_some(shown)
    }

    /// Counts more contracts at once when a word shows them that says nothing else about the state.
    fn count_more(&mut self, report: &OrderReport, turn: &mut Turn) -> Result<(), IdError> {
        if self.known.is_unknown() {
            return self.become_unknown(self.known.lost_by, self.shown_qty(report), turn);
        }
        let Some(more) = self.more_shown(report) else {
            return Ok(());
        };
        if self.state() == OrderState::Submitting && self.lacks_its_name(turn) {
            // An acknowledgement would be a reply, and this is none.
            let cause = UnknownCause::SubmitUnanswered;
            return self.become_unknown(cause, self.shown_qty(report), turn);
        }
        let state = self.settled_by(false);
        self.acknowledge(self.works(state, turn), more, turn)
    }

    /// The venue shows the order working. That proves something about a cancel or a change only in
    /// the answer to a question that came after it.
    fn shown_working(
        &mut self,
        report: &OrderReport,
        answer: Option<QuestionNo>,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        if self.is_in_doubt(report, answer) {
            // It can be from before what the venue has said against it. Then too much counts, and
            // the answer to a later question says what the order is.
            let known = self.known.total.max(self.known.total_before);
            let shown = self.shown_qty(report).max(known);
            return self.become_unknown(self.known.lost_by, shown, turn);
        }
        let is_open = self.state() == OrderState::Submitting || self.known.is_unknown();
        // After an end that can be that of the order, only a later answer shows it working.
        if self.may_be_over() || is_open && self.lacks_its_name(turn) {
            return self.count_more(report, turn);
        }
        if self.may_be_larger() && !self.shows_a_wrong_total(report) {
            return Ok(());
        }
        if let Some(change) = self.sent_change().filter(|change| shows(report, change)) {
            if self.may_be_over_with(report) {
                return self.count_more(report, turn);
            }
            return self.changed(change, report, answer, turn);
        }
        let is_answer = self.settles_it(answer);
        let more = self.more_shown(report);
        if !is_open && !is_answer && more.is_none() {
            return Ok(());
        }
        let state = self.settled_by(is_answer);
        let terms = more.unwrap_or(self.known.terms);
        self.acknowledge(self.works(state, turn), terms, turn)
    }

    /// The order works, and that says nothing about a change that is open and was not refused.
    fn works(&self, state: WorkingState, turn: &Turn) -> AckOutcome {
        if self.known.change.is_none() {
            return AckOutcome::Works(state);
        }
        // Once the old quantity has filled, the venue has to say whether that was all.
        let goes_on = self.filled_qty() < self.known.total && !self.may_be_over();
        if let Some(refusal) = self.names.refusal.as_ref().filter(|_| goes_on) {
            return refused(refusal, state, turn);
        }
        let venue = EvidenceValue::Text(turn.venue().to_owned());
        let reason = Reason::new(ReasonCode::ChangeUnanswered, [("venue", venue)]);
        AckOutcome::ChangeUnsettled { state, reason }
    }

    /// The venue has the change in force.
    fn changed(
        &mut self,
        terms: OrderTerms,
        report: &OrderReport,
        answer: Option<QuestionNo>,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        // Executions that the ledger lacks still come, and they can be more than a smaller total.
        let qty = terms.qty.get();
        let at_venue = report.filled.map_or(i64::MAX, |counted| counted.get());
        let has_filled = qty <= self.filled_qty();
        let can_be_exceeded = qty < self.known.total && at_venue > i64::from(qty);
        if (has_filled || can_be_exceeded) && !self.ledger_has_all(report) {
            // The answer says nothing new before these have come.
            self.inquiry.want_history();
            self.wants_an_answer(false, turn);
            return Ok(());
        }
        if has_filled {
            return self.acknowledge(AckOutcome::SmallerTotalFilled, terms, turn);
        }
        let is_answer = self.settles_it(answer);
        let replaced = OrderReplaced {
            order_id: self.id(),
            state: self.settled_by(is_answer),
            terms,
            host_ids: mem::take(&mut self.new_ids),
            reservation: self.reservation(),
        };
        self.tell(Event::OrderReplaced(replaced), turn)?;
        self.is_confirmed(turn);
        Ok(())
    }

    /// The venue refused the cancel that is on its way. What the order is has to be asked
    /// (T-FSM-249), and the cancel comes again when it still works.
    fn cancel_refused(&mut self, trades: &Trades, turn: &mut Turn) {
        if self.state() != OrderState::CancelPending || self.asked.is_some() {
            return;
        }
        self.cancel_later(trades, turn);
        self.look_up(turn);
    }

    /// The venue refused the change, so it can never take effect.
    fn change_refused(&mut self, report: &OrderReport, turn: &mut Turn) -> Result<(), IdError> {
        let terms = self.more_shown(report).unwrap_or(self.known.terms);
        // The old quantity has filled, and only the venue can say that this was all (T-FSM-306).
        let has_filled = self.filled_qty() >= self.known.total.max(terms.qty.get());
        let refusal = self.keeps_the_refusal(report);
        let Some(refusal) = refusal.filter(|_| !has_filled && !self.may_be_over()) else {
            self.count_more(report, turn)?;
            if self.sent_change().is_some() {
                self.ask_about_change(turn);
            }
            return Ok(());
        };
        let outcome = refused(&refusal, self.settled_by(false), turn);
        self.acknowledge(outcome, terms, turn)
    }

    /// The id of a change that was refused is not that of the order, also while nobody knows
    /// whether the order works.
    fn keeps_the_refusal(&mut self, report: &OrderReport) -> Option<Refused> {
        self.names.refusal = self.sent_change().map(|_| Refused {
            code: report.venue_code.clone(),
            text: report.venue_text.clone(),
        });
        self.names.refusal.clone()
    }

    /// The venue was asked and does not show the order.
    fn not_found(&mut self, is_proof: bool, turn: &mut Turn) -> Result<(), IdError> {
        match self.state() {
            OrderState::Acked
            | OrderState::Partial
            | OrderState::Unknown(_)
            | OrderState::UnknownOwnerAcknowledged => self.is_missing(is_proof, turn),
            OrderState::ReplacePending if self.asked.is_some() => {
                self.become_unknown(UnknownCause::ChangeUnanswered, 0, turn)
            }
            // What is on its way has its own time, and a watch does not end like this (T-FSM-169).
            _ => Ok(()),
        }
    }

    /// The venue says that the order has ended. That counts when the ledger has every execution up
    /// to the venue's own count.
    fn reported_over(
        &mut self,
        report: &OrderReport,
        answer: Option<QuestionNo>,
        trades: &Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let is_whole = self.is_whole_end(report, answer, turn);
        if is_whole {
            self.ended_at = later(self.ended_at, report.venue_ts);
        }
        let is_for_the_watch = self.is_for_the_watch(report, answer, turn);
        if self.known.has_ended() && !is_for_the_watch {
            return Ok(());
        }
        if !is_whole {
            self.is_left_open_by(report, turn);
            self.wants_an_answer(answer.is_none(), turn);
            return self.count_more(report, turn);
        }
        if !self.adds_up(report, answer, trades) {
            return self.lacks_executions(report, answer, turn);
        }
        let end = match &report.status {
            ReportedStatus::Cancelled => OrderEnd::Cancelled,
            ReportedStatus::Rejected { class, .. } => OrderEnd::Rejected(*class),
            ReportedStatus::Expired => OrderEnd::Expired,
            _ => OrderEnd::Filled,
        };
        if is_for_the_watch && (end != OrderEnd::Filled || self.explains(report).is_some()) {
            return self.release_watch(end, turn);
        }
        if self.state() == OrderState::OffPlatformResolved {
            // Only the answer to a question for the order itself ends the watch (T-FSM-162).
            self.wants_an_answer(answer.is_none(), turn);
            return Ok(());
        }
        self.ends(report, answer, turn)
    }

    fn ends(
        &mut self,
        report: &OrderReport,
        answer: Option<QuestionNo>,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let order_id = self.id();
        let event = match &report.status {
            ReportedStatus::Cancelled => Event::OrderCancelled(OrderCancelled {
                order_id,
                venue_code: report.venue_code.clone(),
                venue_text: report.venue_text.clone(),
                host_ids: mem::take(&mut self.new_ids),
            }),
            ReportedStatus::Rejected { class, reason } => Event::OrderRejected(OrderRejected {
                order_id,
                class: *class,
                reason: reason.clone(),
                venue_text: report.venue_text.clone(),
                host_ids: mem::take(&mut self.new_ids),
            }),
            ReportedStatus::Expired => Event::OrderExpired(OrderExpired {
                order_id,
                host_ids: mem::take(&mut self.new_ids),
            }),
            _ => return self.reported_filled(report, answer, turn),
        };
        self.tell(event, turn)?;
        self.let_go(turn)
    }

    /// The venue calls the order filled, with less than the engine counts. When nothing explains
    /// that, the order goes on counting.
    fn reported_filled(
        &mut self,
        report: &OrderReport,
        answer: Option<QuestionNo>,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        match self.explains(report) {
            Some((outcome, terms)) => self.acknowledge(outcome, terms, turn),
            None => self.lacks_executions(report, answer, turn),
        }
    }

    /// Why the order is filled with less than the engine counts, and with which terms: a change was
    /// settled like this, corrections have taken the rest back, or the venue names as the whole one
    /// a quantity that has filled, with what corrections have taken back since.
    fn explains(&self, report: &OrderReport) -> Option<(AckOutcome, OrderTerms)> {
        let filled = self.filled_qty();
        let in_force = self.known.terms;
        let change = self.sent_change();
        if let Some(change) = change.filter(|change| change.qty.get() <= filled) {
            return Some((AckOutcome::SmallerTotalFilled, change));
        }
        let worked = self.known.worked_qty();
        let has_grown = change.is_some() && worked > self.known.total;
        if worked >= self.known.total && !has_grown {
            return Some((AckOutcome::IncreaseNeverTookEffect, in_force));
        }
        let named = report.terms.as_ref()?;
        let whole = u32::try_from(named.qty.get()).ok()?;
        let has_filled = (filled..=worked).contains(&whole);
        let qty = NonZeroU32::new(whole).filter(|_| has_filled)?;
        let price = named.price.unwrap_or(in_force.price);
        let terms = OrderTerms {
            qty,
            price,
            ..in_force
        };
        Some((AckOutcome::SmallerTotalFilled, terms))
    }

    /// Where the order stands when `filled` contracts have filled.
    fn state_with(&self, filled: u32) -> OrderState {
        let proves_more = self
            .known
            .rested_on
            .is_some_and(|rested_on| filled > rested_on);
        // Below the total from before a smaller one, only the venue says that this was all.
        let is_whole = filled >= self.qty_at_venue().max(self.known.total_before);
        match self.state() {
            // A watch does not end like this.
            OrderState::OffPlatformResolved => OrderState::OffPlatformResolved,
            OrderState::Filled if filled >= self.known.larger_qty() => OrderState::Filled,
            // It completes the order, or it is what the end rested on.
            state if self.known.has_ended() && (is_whole || !proves_more) => state,
            _ if self.known.has_ended() => OrderState::Partial,
            _ if is_whole => OrderState::Filled,
            OrderState::Submitting | OrderState::Acked | OrderState::Partial if filled == 0 => {
                OrderState::Acked
            }
            OrderState::Submitting | OrderState::Acked => OrderState::Partial,
            state => state,
        }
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
        let booked = trades.book(self.known.created.trade_id, self.id(), &execution, turn)?;
        let Some(Booked {
            trade_id,
            corrects,
            avg_px,
            follows,
            ..
        }) = booked
        else {
            return Ok(());
        };
        let was_over = self.known.has_ended();
        let most = self.most_that_can_fill();
        let is_correction = corrects.is_some();
        let filled_qty = self.known.filled_with(execution.key.native_exec_id(), qty);
        let order = OrderFill {
            order_id: self.id(),
            state: self.state_with(filled_qty),
            filled_qty,
            avg_px,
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
        let cause = self.tell_in(trade_id, event, turn)?;
        for (trade_id, event) in follows {
            turn.record_after(cause, Some(trade_id), [event])?;
        }
        if is_correction {
            self.take_end_back(trades, turn)?;
        }
        if self.state() == OrderState::Filled && filled_qty > most {
            self.was_made_larger(trades, turn)?;
        }
        if self.known.has_ended() {
            return if was_over { Ok(()) } else { self.let_go(turn) };
        }
        if self.has_reached_a_change() {
            self.ask_about_change(turn);
        }
        Ok(())
    }
}

// What the protection, the bound on the sells and the word on a flat account read (M1-29, M1-101).

impl Orders {
    /// Every order, the oldest first.
    pub(super) fn all(&self) -> impl Iterator<Item = &Order> {
        self.orders.iter()
    }

    /// Every sell of the account, whatever became of it.
    pub(super) fn sells(&self) -> impl Iterator<Item = &Order> {
        let orders = self.orders.iter();
        orders.filter(|order| order.terms().side == Side::Sell)
    }

    /// The entry of the oldest of these trades. A trade that continues another one has none.
    pub(super) fn entry_of(&self, chain: &[TradeId]) -> Option<&OrderCreated> {
        let mut entries = self.orders.iter().filter(|order| order.known.is_entry());
        let entry = entries.find(|order| chain.contains(&order.known.created.trade_id))?;
        Some(&entry.known.created)
    }

    /// Whether the venue has sent the list of all its orders since the start. Before that nobody
    /// knows which orders of others are there.
    pub(super) fn has_the_list(&self) -> bool {
        self.listed.0 > QuestionNo::default()
    }

    /// The orders on the account that are none of these. One whose name an order here has got since
    /// is that order, unless its contract or its side says otherwise.
    pub(super) fn others(&self) -> impl Iterator<Item = &Other> {
        let is_it = |order: &Order, it: &Other| {
            let named = it.terms.as_ref();
            order.is_named_in(&it.ids)
                && named.is_none_or(|named| order.is_for(&named.contract, named.side))
        };
        let is_here = move |it: &&Other| self.orders.iter().any(|order| is_it(order, it));
        self.others.all().filter(move |it| !is_here(it))
    }

    /// The order that the command of this record gives a quantity at the venue, and all of that
    /// quantity. `None` for a cancel, and when nothing waits for the record.
    pub(super) fn quantity_of(&self, record: EventId) -> Option<(OrderId, NonZeroU32)> {
        self.orders.iter().find_map(|order| {
            let held = order.held.as_ref().filter(|held| held.record == record)?;
            let terms = match held.command {
                Waiting::Place { .. } => order.known.terms,
                Waiting::Change { terms, .. } => terms,
                Waiting::Cancel { .. } => return None,
            };
            Some((order.id(), terms.qty))
        })
    }

    /// Why the account may not submit this order now, as far as that can be said before it has an
    /// identity.
    pub(super) fn would_refuse(&self, new: &NewOrder, turn: &Turn) -> Option<Reason> {
        self.reason_against(new, turn)
    }
}

impl Order {
    /// What the order covers for sure (13 §1). Of all the quantities that can be in force the
    /// smallest one counts here, and in `open_qty` the largest one.
    pub(super) fn working_qty(&self) -> u32 {
        let does_work = self.known.is_settled()
            || matches!(
                self.state(),
                OrderState::CancelPending | OrderState::ReplacePending
            );
        if !does_work {
            return 0;
        }
        let in_force = self.known.terms.qty.get();
        let changed = self.sent_change().map(|terms| terms.qty.get());
        let others = [changed, self.shown_qty_at_least()].into_iter().flatten();
        let least = others.fold(in_force, u32::min);
        least.saturating_sub(self.filled_qty())
    }

    /// Whether a cancel is wanted, waits or is on its way. Under a watch a wish only waits, and one
    /// that has left runs on when nobody wants it any more.
    pub(super) fn is_being_ended(&self) -> bool {
        self.wanted_dead.is_some() || self.state() == OrderState::CancelPending
    }

    pub fn created(&self) -> &OrderCreated {
        &self.known.created
    }

    /// The terms in force, as far as the venue has said.
    pub fn terms(&self) -> OrderTerms {
        self.known.terms
    }

    /// What was approved for it when a contract could cost most, and for how many. Nobody knows
    /// under which terms an execution without a price was made.
    pub(super) fn dearest(&self) -> (Money, NonZeroU32) {
        (self.known.dearest.amount, self.known.dearest.qty)
    }

    /// The highest limit of all terms that were in force, are, or can still come into force.
    pub(super) fn dearest_limit(&self) -> OrderPrice {
        let others = self.known.past_terms.iter().chain(&self.known.change);
        others.fold(self.known.terms.price, |dearest, terms| {
            dearer(dearest, terms.price)
        })
    }

    /// The terms of a change that nobody has settled.
    pub(super) fn open_change(&self) -> Option<OrderTerms> {
        self.known.change
    }

    pub(super) fn created_at(&self) -> TsNs {
        self.known.created_at
    }

    /// Whether a change of it waits: to leave, or for its answer. An unsettled one waits for
    /// nothing, and what is wanted next is reached by cancel and place (08 §Order, "An unsettled
    /// change").
    pub(super) fn waits_for_a_change(&self) -> bool {
        let is_unsettled = self.known.is_settled() && self.sent_change().is_some();
        self.known.change.is_some() && !is_unsettled
    }

    /// Whether other terms can be wanted for it now: it works, nobody wants it dead, and no change of
    /// it has left that the venue has not settled.
    pub(super) fn takes_a_change(&self) -> bool {
        let is_free = self.wanted_dead.is_none() && self.sent_change().is_none();
        self.known.is_settled() && is_free
    }

    /// Whether a sell in its contract that the venue names so can be this one: nobody knows what
    /// became of it, or its name is still on its way.
    pub(super) fn may_be(&self, ids: &ReportedIds) -> bool {
        let is_unsure = self.state() == OrderState::Submitting || self.known.is_unknown();
        let is_hinted = self.is_marked_in(ids);
        let is_other = self.number_in(ids) == Some(false);
        is_unsure && !is_other || is_hinted
    }

    /// Who wants it dead, or wanted it when it ended.
    pub(super) fn wanted_dead_by(&self) -> Option<CancelCause> {
        self.wanted_dead.map(|wanted| wanted.wish.cause)
    }

    /// Whether a record says that somebody wanted it dead, whatever became of the wish since.
    pub(super) fn has_a_recorded_wish(&self) -> bool {
        self.known.wish.is_some()
    }

    /// What it keeps its account from being flat with (18 §Activation).
    pub(super) fn keeps_open(&self) -> Option<Why> {
        let id = self.id();
        if self.known.is_over() {
            None
        } else if self.known.is_watched {
            Some(Why::LateFill(id))
        } else if self.known.is_unknown() {
            Some(Why::Unknown(id))
        } else {
            Some(Why::Working(id))
        }
    }
}

// The time that a strategy gives its entries (12 §4).

impl Orders {
    pub(super) fn gives_time_to_fill(&mut self, order_id: OrderId, time: Duration) {
        let mut orders = self.orders.iter_mut();
        if let Some(order) = orders.find(|order| order.id() == order_id) {
            order.time_to_fill = Some(time);
        }
    }

    /// Gives every entry of a strategy its time again after a restart, also one that has ended: a
    /// correction can take that end back. `of` says which time the strategy of a trade gives, and
    /// `None` within it that nobody knows. Then the time is over. Those that can still fill are
    /// named, because the owner has to learn why they end.
    pub(super) fn give_time_again(
        &mut self,
        of: impl Fn(TradeId) -> Option<Option<Duration>>,
    ) -> Vec<OrderId> {
        let mut without = Vec::new();
        for order in self.orders.iter_mut().filter(|it| it.known.is_entry()) {
            let Some(time) = of(order.known.created.trade_id) else {
                continue;
            };
            if time.is_none() && !order.known.has_ended() {
                without.push(order.id());
            }
            order.time_to_fill = Some(time.unwrap_or_default());
        }
        without
    }

    /// Wants every entry dead whose time to fill is over.
    pub(super) fn end_late_entries(&mut self, turn: &mut Turn) {
        for order in &mut self.orders {
            let (cause, command) = (CancelCause::EntryTimeout, None);
            if order.is_late(turn) && order.want_dead(Wish { cause, command }, turn) {
                order.take_back(turn);
            }
        }
    }
}

impl Order {
    /// Whether its time to fill is over. That runs from the record of its release, and by either
    /// clock: one of them stands still while the computer sleeps, and the other one can be set.
    fn is_late(&self, turn: &Turn) -> bool {
        let Some((time, left_at)) = self.time_to_fill.zip(self.left_at) else {
            return false;
        };
        let time = i64::try_from(time.as_nanos()).unwrap_or(i64::MAX);
        let since_the_record = turn.ts_ns.0.saturating_sub(self.known.written_at.0);
        let since_it_left = turn.mono_ns.0.saturating_sub(left_at.0);
        !self.known.has_ended() && since_the_record.max(since_it_left) >= time
    }

    /// After a restart. When the record is of a time that has not come yet, the clock was set back
    /// and nobody knows how long ago it was. Then all of the time is over.
    fn left_before_the_start(&mut self, turn: &Turn) {
        let ago = turn.ts_ns.0.saturating_sub(self.known.written_at.0);
        let ago = if ago < 0 { i64::MAX } else { ago };
        self.left_at = Some(MonoNs(turn.mono_ns.0.saturating_sub(ago)));
    }
}

// What the stop ladder reads (M1-31).

impl Order {
    /// The terms of the last change that is open, or else those in force.
    pub(super) fn asked_terms(&self) -> OrderTerms {
        self.known.change.unwrap_or(self.known.terms)
    }

    pub(super) fn why_not_sent(&self) -> Option<&Reason> {
        self.known.not_sent.as_ref()
    }

    /// Whether it works on after a cancel that did not reach it, and waits for the next one.
    pub(super) fn has_outlived_a_cancel(&self, turn: &Turn) -> bool {
        let waits = |wanted: WantedDead| wanted.not_before.0 > turn.mono_ns.0;
        self.known.is_settled() && self.wanted_dead.is_some_and(waits)
    }
}
