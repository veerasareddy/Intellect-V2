//! What the records say about an order.
//!
//! The running engine and a restart read them with the same function, so an order that comes back
//! counts what it counted before: a new record is applied before it is handed over, and after a
//! restart it is applied again. Nobody else can write these facts. What no record says has a
//! function of its own at the end of `Known`, and a restart does not know it.

use super::super::OwnerCommand;
use super::adds_exposure;
#[cfg(test)]
use super::search::in_short;
use intellect_core::event::{
    BrokerFact, Event, ExecutionCorrected, OrderAcked, OrderCreated, OrderReplaceRequested,
    WatchEvidence,
};
use intellect_core::id::OrderId;
use intellect_core::num::Money;
use intellect_core::reason::Reason;
use intellect_core::signal_types::OrderPrice;
use intellect_core::time::TsNs;
use intellect_core::trading_types::{
    AckOutcome, CancelCause, NativeId, OrderMark, OrderPurpose, OrderState, OrderTerms,
    UnknownCause,
};
use std::collections::BTreeMap;
use std::mem;
use std::num::NonZeroU32;
use std::ops::Deref;

/// The facts, which everybody can read and only the functions below can write.
#[derive(Debug)]
#[cfg_attr(test, derive(Clone, PartialEq, Eq))]
pub(super) struct Known(Facts);

#[derive(Debug)]
#[cfg_attr(test, derive(Clone, PartialEq, Eq))]
pub(super) struct Facts {
    pub(super) created: OrderCreated,
    pub(super) created_at: TsNs,
    /// The order cannot be older than this at the venue.
    pub(super) written_at: TsNs,
    pub(super) state: OrderState,
    /// Why it was never sent.
    pub(super) not_sent: Option<Reason>,
    /// The terms in force at the venue.
    pub(super) terms: OrderTerms,
    /// The smallest quantity and the lowest limit that can be in force there by the records: a word
    /// with more contracts can be an old one (08, "What counts as more").
    pub(super) least: OrderTerms,
    /// The most that can have filled in the end by the word of the venue. It is more than the terms
    /// in force when the venue has shown more. An open change can still add to it.
    pub(super) total: u32,
    /// What `total` was before the order ended with a smaller one. It counts again when the order
    /// comes back (T-FSM-312).
    pub(super) total_before: u32,
    /// The terms of a change, from its record on until the venue confirms or refuses it. That the
    /// old terms are shown does not settle it (08 §Order, "An unsettled change"), nor does the end
    /// of the order: an increase can still take effect (ADR-0053, point 16).
    pub(super) change: Option<OrderTerms>,
    /// Whether that change is to more contracts than were in force when it was asked for, or than
    /// the order ended with. What the venue has shown since does not answer it.
    pub(super) is_increase: bool,
    /// Whether the owner has asked for that change.
    is_the_owners: bool,
    /// The price that the engine has last put in force. A change of the owner leaves it.
    pub(super) own_price: OrderPrice,
    /// What the RiskAuthority approved for the terms in force.
    approved: Approved,
    /// What it approved for a change that adds exposure. It counts from the record of the change
    /// on, until it is known that the change has not taken effect (30 §5).
    raised: Option<Raised>,
    /// The approval in which a contract could cost most.
    pub(super) dearest: Approved,
    /// The terms that were in force before. What a venue says about a change does not name it, so a
    /// late word about these would be taken for the answer to a change back to them.
    pub(super) past_terms: Vec<OrderTerms>,
    /// How many ids were known when the last change was asked for.
    pub(super) ids_before_change: usize,
    /// Whether a change was ever asked for. No record says whether it has left.
    pub(super) has_changed: bool,
    /// How many of the oldest ids confirmed changes have replaced.
    pub(super) ids_replaced: usize,
    /// The last change was confirmed without a new id. A venue that gives one has it all the same.
    pub(super) lacks_new_id: bool,
    /// In the same way, a refusal that comes twice would be taken for that of the next change. It
    /// says how many ids were known before the change that it refused: a later one can be the id
    /// of that change.
    pub(super) ids_before_refusal: Option<usize>,
    /// What had filled when the order ended. It stays when a correction takes that end back, and
    /// says how much counts until the venue has answered (T-FSM-362).
    pub(super) rested_on: Option<u32>,
    /// It was shown working after its end, or a correction took the end back.
    pub(super) came_back: bool,
    /// A late-fill watch stands beside the state.
    pub(super) is_watched: bool,
    /// The venue has said something that it can only say of an order that it has.
    pub(super) was_shown: bool,
    pub(super) reply: Reply,
    /// Why nobody knows what became of it, as the last record says it. It means something only
    /// while that is so.
    pub(super) lost_by: UnknownCause,
    /// Who wanted it dead last.
    pub(super) wish: Option<Wish>,
    /// Every execution once, by the venue's id of it.
    fills: BTreeMap<String, Fill>,
    /// The venue's own ids, oldest first.
    pub(super) host_ids: Vec<NativeId>,
}

/// The most that so many contracts can cost together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Approved {
    pub(super) amount: Money,
    pub(super) qty: NonZeroU32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Raised {
    /// For what could still fill at the record of the change.
    approved: Approved,
    /// The most that could have filled in the end by then, without the change.
    before: u32,
}

impl Approved {
    /// What it holds for so many contracts, in micro-dollars. A part of one is held as a whole one,
    /// and more contracts than were approved hold as much each.
    pub(super) fn holds(self, open: u32) -> i128 {
        let (amount, qty) = (self.amount.micros(), i128::from(self.qty.get()));
        let open = i128::from(open);
        if open == 0 {
            0
        } else if open <= qty {
            amount - amount.div_euclid(qty) * (qty - open)
        } else {
            self.of_one() * open
        }
    }

    fn of_one(self) -> i128 {
        -(-self.amount.micros()).div_euclid(self.qty.get().into())
    }

    fn or_dearer(self, other: Self) -> Self {
        if other.of_one() > self.of_one() {
            other
        } else {
            self
        }
    }
}

/// Why somebody wants an order dead, and the owner's command that it comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Wish {
    pub(super) cause: CancelCause,
    pub(super) command: Option<OwnerCommand>,
}

/// What became of the reply to the submit. It means something only at a venue that names an order
/// nowhere else (05 §1a).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reply {
    /// It came, or its time has not run out.
    Expected,
    /// It was lost, and the comparison has to look for the order.
    Lost,
    /// The comparison saw an order that can be this one and is not surely so. Its id is known
    /// since, so no other comparison sees it again, and only the owner can say more.
    Unclear,
}

#[derive(Debug)]
#[cfg_attr(test, derive(Clone, PartialEq, Eq))]
struct Fill {
    qty: u32,
    /// The most that it ever was. The venue does not work again what a correction takes back.
    worked: u32,
}

impl Deref for Known {
    type Target = Facts;

    fn deref(&self) -> &Facts {
        &self.0
    }
}

/// The smaller quantity and the lower limit of the two. The cost of a market order has no bound, so
/// a limit is lower.
pub(super) fn least_of(terms: OrderTerms, qty: NonZeroU32, price: OrderPrice) -> OrderTerms {
    let price = match (terms.price, price) {
        (OrderPrice::Limit(one), OrderPrice::Limit(other)) => OrderPrice::Limit(one.min(other)),
        (OrderPrice::Market, other) => other,
        (one, OrderPrice::Market) => one,
    };
    let qty = terms.qty.min(qty);
    OrderTerms {
        qty,
        price,
        ..terms
    }
}

/// The order that a record is about. `None` when it is about something else.
pub(super) const fn subject(event: &Event) -> Option<OrderId> {
    Some(match event {
        Event::OrderCreated(it) => it.order_id,
        Event::OrderSubmitted(it) => it.order_id,
        Event::OrderNotSent(it) => it.order_id,
        Event::OrderAcked(it) => it.order_id,
        Event::OrderRejected(it) => it.order_id,
        Event::OrderUnknown(it) => it.order_id,
        Event::OrderNotAccepted(it) => it.order_id,
        Event::OrderOwnerAcknowledged(it) => it.order_id,
        Event::OrderResolvedOffPlatform(it) => it.order_id,
        Event::LateFillWatchReleased(it) => it.order_id,
        Event::OrderCancelRequested(it) => it.order_id,
        Event::OrderCancelled(it) => it.order_id,
        Event::OrderReplaceRequested(it) => it.order_id,
        Event::OrderReplaced(it) => it.order_id,
        Event::OrderExpired(it) => it.order_id,
        Event::RiskReservationReleased(it) => it.order_id,
        Event::ExecutionConfirmed(it) => return filled_order(&it.fact),
        Event::ExecutionCorrected(it) => return filled_order(&it.now.fact),
        _ => return None,
    })
}

const fn filled_order(fact: &BrokerFact) -> Option<OrderId> {
    match fact {
        BrokerFact::Fill { order, .. } => Some(order.order_id),
        _ => None,
    }
}

impl Known {
    pub(super) const fn new(created: OrderCreated, created_at: TsNs) -> Self {
        let approved = Approved {
            amount: created.reservation,
            qty: created.terms.qty,
        };
        Self(Facts {
            approved,
            raised: None,
            dearest: approved,
            terms: created.terms,
            least: created.terms,
            total: created.terms.qty.get(),
            total_before: 0,
            is_the_owners: false,
            own_price: created.terms.price,
            created,
            created_at,
            written_at: created_at,
            state: OrderState::Created,
            not_sent: None,
            change: None,
            is_increase: false,
            past_terms: Vec::new(),
            ids_before_change: 0,
            has_changed: false,
            ids_replaced: 0,
            lacks_new_id: false,
            ids_before_refusal: None,
            rested_on: None,
            came_back: false,
            is_watched: false,
            was_shown: false,
            reply: Reply::Expected,
            lost_by: UnknownCause::PossiblySent,
            wish: None,
            fills: BTreeMap::new(),
            host_ids: Vec::new(),
        })
    }

    /// Takes over what a record of this moment says that is about this order. `command` is the
    /// owner's command that the record comes from.
    pub(super) fn apply(&mut self, event: &Event, at: TsNs, command: Option<OwnerCommand>) {
        let it = &mut self.0;
        match event {
            Event::OrderSubmitted(_) => {
                it.written_at = at;
                it.stand(OrderState::Submitting);
            }
            Event::OrderNotSent(refused) => {
                it.not_sent = Some(refused.reason.clone());
                it.stand(OrderState::NotSent);
            }
            Event::OrderAcked(acked) => it.acked(acked),
            Event::OrderRejected(rejected) => {
                it.learn(&rejected.host_ids);
                it.stand(OrderState::Rejected(rejected.class));
            }
            Event::OrderUnknown(unknown) => {
                it.learn(&unknown.host_ids);
                it.lost_by = unknown.cause;
                it.was_shown |= unknown.counted_qty > it.total
                    || unknown.cause == UnknownCause::ExecutionsMissing;
                it.total = it.total.max(unknown.counted_qty);
                if it.is_nameless() && it.reply == Reply::Expected {
                    it.reply = Reply::Lost;
                }
                if let Some(rested_on) = &mut it.rested_on {
                    *rested_on = unknown.counted_qty;
                }
                it.lose(unknown.cause);
            }
            Event::OrderNotAccepted(_) => it.stand(OrderState::NotAccepted),
            Event::OrderOwnerAcknowledged(_) => it.stand(OrderState::UnknownOwnerAcknowledged),
            Event::OrderResolvedOffPlatform(_) => {
                it.is_watched = true;
                it.stand(OrderState::OffPlatformResolved);
            }
            Event::LateFillWatchReleased(released) => {
                it.is_watched = false;
                if let WatchEvidence::OrderEnded { end, host_ids } = &released.evidence {
                    it.learn(host_ids);
                    // This end rests on what has filled by now, whatever an earlier one had.
                    it.rested_on = None;
                    it.stand((*end).into());
                }
            }
            Event::OrderCancelRequested(wanted) => {
                let cause = wanted.cause;
                it.wish = Some(Wish { cause, command });
            }
            Event::OrderCancelled(cancelled) => {
                it.learn(&cancelled.host_ids);
                it.stand(OrderState::Cancelled);
            }
            Event::OrderReplaceRequested(requested) => {
                it.raised = it.raised_by(requested);
                if let Some(raised) = it.raised {
                    it.dearest = it.dearest.or_dearer(raised.approved);
                }
                // One between the least and the terms in force counts with these anyway.
                it.is_increase = requested.terms.qty > it.terms.qty;
                it.is_the_owners = requested.mark == Some(OrderMark::OwnerModify);
                it.change = Some(requested.terms);
                it.ids_before_change = it.host_ids.len();
                it.has_changed = true;
            }
            Event::OrderReplaced(replaced) => {
                it.lacks_new_id = true;
                it.learn(&replaced.host_ids);
                it.lacks_new_id = it.host_ids.len() <= it.ids_before_change;
                it.put_in_force(replaced.terms);
                if !it.is_the_owners {
                    it.own_price = replaced.terms.price;
                }
                it.least = replaced.terms;
                it.total = replaced.terms.qty.get();
                it.change = None;
                if let Some(raised) = it.raised.take() {
                    it.approved = raised.approved;
                }
                it.stand(replaced.state.into());
            }
            Event::OrderExpired(expired) => {
                it.learn(&expired.host_ids);
                it.stand(OrderState::Expired);
            }
            Event::ExecutionConfirmed(confirmed) => {
                // The ids in it have found the order. Those in a correction are not looked at.
                if let BrokerFact::Fill { execution, .. } = &confirmed.fact {
                    it.learn(&execution.ids.host_ids);
                }
                it.filled(&confirmed.fact);
            }
            Event::ExecutionCorrected(corrected) => it.filled(&corrected.now.fact),
            // The others are about something else, and that nothing is held any more follows from
            // the end.
            _ => {}
        }
    }

    /// Writes into a record what the order holds, once it says what the record says.
    pub(super) fn fill_in(&self, event: &mut Event) {
        let holds = self.reservation();
        match event {
            Event::OrderAcked(it) => it.reservation = holds,
            Event::OrderUnknown(it) => it.reservation = holds,
            Event::OrderReplaced(it) => it.reservation = holds,
            Event::ExecutionConfirmed(now)
            | Event::ExecutionCorrected(ExecutionCorrected { now, .. }) => {
                if let BrokerFact::Fill { order, .. } = &mut now.fact {
                    order.reservation = holds;
                }
            }
            _ => {}
        }
    }

    /// A comparison has run, and its record knows every id that it saw. An order that it has not
    /// found says so by its own record before that one. What a restart cannot tell from them is
    /// taken for the worse.
    pub(super) fn compared(&mut self) {
        let it = &mut self.0;
        let is_missing = matches!(it.lost_by, UnknownCause::NotFound { .. });
        if !it.is_unknown() || !it.is_nameless() {
            it.reply = Reply::Expected;
        } else if !is_missing {
            it.reply = Reply::Unclear;
        }
    }

    /// The command of the last request has left. No record says so (10 §2), and after a restart the
    /// order is unknown either way.
    pub(super) const fn has_left(&mut self, state: OrderState) {
        self.0.state = state;
    }

    /// The change that was asked for was withdrawn before it left. No record says so (10 §2), so
    /// after a restart it counts as open until the venue has answered.
    pub(super) const fn change_never_left(&mut self) {
        self.0.change = None;
        self.0.raised = None;
    }

    /// The record of the cancel that said the wish is not kept.
    pub(super) const fn wish_has_no_record(&mut self) {
        self.0.wish = None;
    }

    /// The same for one that the venue may have taken: what it raised counts on.
    #[cfg(test)]
    pub(super) const fn change_is_gone(&mut self) {
        self.0.change = None;
    }

    #[cfg(test)]
    pub(super) const fn is_raised(&self) -> bool {
        self.0.raised.is_some()
    }

    #[cfg(test)]
    pub(super) const fn put_into(&mut self, state: OrderState) {
        self.0.state = state;
        self.0.is_watched = matches!(state, OrderState::OffPlatformResolved);
        if let OrderState::Unknown(cause) = state {
            self.0.lost_by = cause;
        }
    }
}

#[cfg(test)]
impl Facts {
    /// Every fact that decides what can come next, and no id. A new one has to be named here.
    pub(super) fn key(&self) -> String {
        let Self {
            created: _,
            created_at: _,
            written_at: _,
            state,
            not_sent: _,
            terms,
            least,
            total,
            total_before,
            change,
            is_increase,
            // They say only what the protection wanted last.
            is_the_owners: _,
            own_price: _,
            approved,
            raised,
            // It says only what an execution without a price has cost.
            dearest: _,
            past_terms,
            ids_before_change: _,
            has_changed: _,
            ids_replaced: _,
            lacks_new_id: _,
            ids_before_refusal,
            rested_on,
            came_back,
            is_watched,
            was_shown,
            reply: _,
            lost_by,
            wish,
            fills,
            host_ids,
        } = self;
        assert!(host_ids.is_empty());
        let filled: Vec<_> = fills
            .iter()
            .map(|(id, fill)| format!("{id}:{}/{}", fill.qty, fill.worked))
            .collect();
        let mut past: Vec<_> = past_terms.iter().map(in_short).collect();
        past.sort_unstable();
        past.dedup();
        // Without a change it says nothing.
        let change = change
            .as_ref()
            .map(|change| (in_short(change), is_increase));
        let holds = |it: &Approved| (it.amount.micros(), it.qty);
        let raised = raised.map(|it| (holds(&it.approved), it.before));
        let holds = (holds(approved), raised);
        let terms = (in_short(terms), in_short(least));
        let terms = (terms, total, total_before, change, past, holds);
        let wish = wish.map(|wish| wish.cause);
        let end = (rested_on, came_back, is_watched, was_shown, wish);
        // How often the venue has not found the order decides nothing.
        let state = (
            mem::discriminant(state),
            self.is_unknown().then(|| mem::discriminant(lost_by)),
        );
        let was_refused = ids_before_refusal.is_some();
        format!("{state:?} {terms:?} {was_refused} {end:?} {filled:?}")
    }
}

impl Facts {
    fn acked(&mut self, acked: &OrderAcked) {
        self.learn(&acked.host_ids);
        self.put_in_force(acked.terms);
        let qty = acked.terms.qty.get();
        self.total = self.total.max(qty);
        match &acked.outcome {
            // It is said only while no change is open. One that is open here has never left.
            AckOutcome::Works(_) => {
                if self.change.take().is_some() {
                    self.raised = None;
                }
            }
            AckOutcome::ChangeRefused { .. } => {
                self.change = None;
                self.raised = None;
                self.ids_before_refusal
                    .get_or_insert(self.ids_before_change);
            }
            AckOutcome::ChangeUnsettled { .. } | AckOutcome::IncreaseNeverTookEffect => {}
            AckOutcome::SmallerTotalFilled => {
                self.change = self.change.filter(|change| change.qty.get() > qty);
                self.is_increase = true;
                self.total_before = self.total_before.max(self.total);
                self.total = qty;
            }
        }
        self.stand(acked.outcome.state());
    }

    /// An old message can still show the terms before these.
    fn put_in_force(&mut self, terms: OrderTerms) {
        if terms != self.terms {
            self.past_terms.push(mem::replace(&mut self.terms, terms));
        }
        self.least = least_of(self.least, terms.qty, terms.price);
    }

    fn learn(&mut self, host_ids: &[NativeId]) {
        self.was_shown |= !host_ids.is_empty();
        for id in host_ids {
            if !self.host_ids.contains(id) {
                self.host_ids.push(id.clone());
            }
        }
        if self.lacks_new_id && self.host_ids.len() > self.ids_before_change {
            self.ids_replaced = self.ids_before_change;
        }
    }

    fn filled(&mut self, fact: &BrokerFact) {
        if let BrokerFact::Fill { execution, order } = fact {
            let qty = u32::try_from(execution.qty.get()).unwrap_or(u32::MAX);
            let id = execution.key.native_exec_id().to_owned();
            let worked = self.fills.get(&id).map_or(qty, |fill| fill.worked.max(qty));
            self.fills.insert(id, Fill { qty, worked });
            self.was_shown = true;
            if !self.has_ended() && order.state == OrderState::Filled {
                // Its executions complete the larger quantity, or the change never left. No record
                // says the second, so an order that comes back from its records needs this one.
                self.change = None;
            }
            self.stand(order.state);
            // More than the end rested on proves that end wrong, also while the venue is asked.
            if !self.has_ended() && self.rested_on.is_some_and(|it| self.filled_qty() > it) {
                self.has_come_back();
            }
        }
    }

    /// Nobody knows any more what became of the order. What the owner has said about it stands.
    fn lose(&mut self, cause: UnknownCause) {
        let is_of_the_owner = matches!(
            self.state,
            OrderState::UnknownOwnerAcknowledged | OrderState::OffPlatformResolved
        );
        if !is_of_the_owner {
            self.stand(OrderState::Unknown(cause));
        }
        self.came_back |= self.rested_on.is_some();
    }

    fn stand(&mut self, state: OrderState) {
        let had_ended = self.has_ended();
        self.state = state;
        self.was_shown |= self.is_at_venue();
        if self.has_ended() {
            let before = self.rested_on.filter(|_| had_ended).unwrap_or(0);
            self.rested_on = Some(self.filled_qty().max(before));
        } else if !self.is_unknown() && self.rested_on.is_some() {
            self.has_come_back();
        }
    }

    /// Its end was wrong, and so was the smaller total that it ended with.
    fn has_come_back(&mut self) {
        self.came_back = true;
        self.rested_on = None;
        self.total = self.total.max(mem::take(&mut self.total_before));
    }

    /// The most that a filled order can still fill when its end was wrong (T-FSM-312): a smaller
    /// total had ended it, or an increase had no answer. Zero when neither was so.
    pub(super) fn larger_qty(&self) -> u32 {
        // The end of a watch names no total.
        let has_all = self.worked_qty() >= self.total;
        let total = if has_all { 0 } else { self.total };
        total.max(self.total_before).max(self.increase())
    }

    /// The quantity of an open change to more contracts.
    fn increase(&self) -> u32 {
        let increase = self.change.filter(|_| self.is_increase);
        increase.map_or(0, |terms| terms.qty.get())
    }

    /// The sum of the executions, and nothing else (REQ-SAF-005).
    pub(super) fn filled_qty(&self) -> u32 {
        let filled: u64 = self.fills.values().map(|fill| u64::from(fill.qty)).sum();
        u32::try_from(filled).unwrap_or(u32::MAX)
    }

    /// Everything that the venue has worked, with what corrections have taken back since. When it
    /// reaches the whole quantity, no execution is missing.
    pub(super) fn worked_qty(&self) -> u32 {
        let worked: u64 = self.fills.values().map(|fill| u64::from(fill.worked)).sum();
        u32::try_from(worked).unwrap_or(u32::MAX)
    }

    /// What will have filled when the execution with this id is of `qty` contracts.
    pub(super) fn filled_with(&self, id: &str, qty: u32) -> u32 {
        let before = self.fills.get(id).map_or(0, |fill| fill.qty);
        self.filled_qty().saturating_sub(before).saturating_add(qty)
    }

    /// The most that can have filled in the end, as the records of the order say it. An open change
    /// can still add to it. A watch goes on counting all of it until its own end (T-FSM-255), and
    /// more than a smaller total can have filled.
    pub(super) fn counted(&self) -> u32 {
        match self.rested_on {
            Some(rested_on) if self.is_watched => rested_on.max(self.total),
            Some(rested_on) => rested_on,
            None => self.total,
        }
    }

    /// What can still fill (13 §1). It is zero only with the evidence that ended the order. While
    /// a change is open, the larger of both quantities counts, from the record of the change on,
    /// and again after a correction has taken an end back.
    pub(super) fn open_qty(&self) -> u32 {
        if self.is_over() {
            return 0;
        }
        let most = self.counted().max(self.increase());
        most.saturating_sub(self.filled_qty())
    }

    /// Whether these terms are for more contracts than can be in force, or can cost more for each
    /// (30 §5). Only an entry can cost anything.
    pub(super) fn is_raised_by(&self, asked: OrderTerms) -> bool {
        let least = self.least_with(self.change);
        self.is_entry() && adds_exposure((least.qty, least.price), (asked.qty, asked.price))
    }

    /// The least that can be in force when this change can be too.
    pub(super) fn least_with(&self, change: Option<OrderTerms>) -> OrderTerms {
        change.map_or(self.least, |it| least_of(self.least, it.qty, it.price))
    }

    fn raised_by(&self, requested: &OrderReplaceRequested) -> Option<Raised> {
        let open = requested.terms.qty.get().saturating_sub(self.filled_qty());
        let approved = Approved {
            amount: requested.reservation,
            qty: NonZeroU32::new(open)?,
        };
        self.is_raised_by(requested.terms).then(|| Raised {
            approved,
            before: self.counted(),
        })
    }

    /// What the order holds of the risk capital, for the part that can still fill (30 §5). While
    /// nobody knows whether a raise is in force, the higher amount of the two terms.
    pub(super) fn reservation(&self) -> Money {
        let micros = self.raised.filter(|_| !self.is_over()).map_or_else(
            || self.approved.holds(self.open_qty()),
            |raised| self.holds_with(raised),
        );
        Money::from_micros(micros, self.approved.amount.currency())
    }

    fn holds_with(&self, raised: Raised) -> i128 {
        let counted = self.counted();
        // The venue has shown more than either, or the order has filled and nobody knows by which
        // terms. Then all of it can have the new price.
        let asked = self.change.map(|change| change.qty.get());
        let asked = asked.filter(|asked| counted <= raised.before.max(*asked));
        let open = |most: u32| most.saturating_sub(self.filled_qty());
        let in_force = self.approved.holds(open(counted));
        in_force.max(raised.approved.holds(open(asked.unwrap_or(counted))))
    }

    pub(super) const fn id(&self) -> OrderId {
        self.created.order_id
    }

    pub(super) fn is_entry(&self) -> bool {
        self.created.purpose == OrderPurpose::Entry
    }

    /// It came with the engine's own mark and without a record (13 §1).
    pub(super) fn is_imported(&self) -> bool {
        self.created.purpose == OrderPurpose::Unknown
    }

    pub(super) const fn is_created(&self) -> bool {
        matches!(self.state, OrderState::Created)
    }

    /// Whether the venue has not named it, as far as the records say.
    pub(super) const fn is_nameless(&self) -> bool {
        self.host_ids.is_empty()
    }

    /// Whether the order stands as only the venue can say it.
    const fn is_at_venue(&self) -> bool {
        matches!(
            self.state,
            OrderState::Acked
                | OrderState::Partial
                | OrderState::CancelPending
                | OrderState::ReplacePending
                | OrderState::Filled
                | OrderState::Cancelled
                | OrderState::Rejected(_)
                | OrderState::Expired
        )
    }

    pub(super) const fn has_ended(&self) -> bool {
        match self.state {
            OrderState::NotSent
            | OrderState::Filled
            | OrderState::Rejected(_)
            | OrderState::Cancelled
            | OrderState::Expired
            | OrderState::NotAccepted => true,
            OrderState::OffPlatformResolved => !self.is_watched,
            _ => false,
        }
    }

    /// Whether nothing of it can fill any more. An end does not end the watch beside it.
    pub(super) const fn is_over(&self) -> bool {
        self.has_ended() && !self.is_watched
    }

    /// Whether the order works and the venue owes no answer. Only then does a command of it leave.
    pub(super) const fn is_settled(&self) -> bool {
        matches!(self.state, OrderState::Acked | OrderState::Partial)
    }

    /// Whether the protocol for an order of unknown fate reads what the venue says (T-FSM-039).
    pub(super) const fn is_unknown(&self) -> bool {
        match self.state {
            OrderState::Unknown(_) | OrderState::UnknownOwnerAcknowledged => true,
            OrderState::OffPlatformResolved => self.is_watched,
            _ => false,
        }
    }
}
