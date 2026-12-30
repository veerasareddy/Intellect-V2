//! Which end is the end of the order (08 §Order).
//!
//! Where a change gives an order a new id, the old one ends while the order works on. So the account
//! keeps for each id whether it can still work. In doubt it can, and the venue is asked.

use super::known::{Known, least_of};
use super::{FoundBy, Order, adds_exposure, names_an_end, names_in_the_answer, shows_it_working};
use crate::account::Turn;
use intellect_core::signal_types::OrderPrice;
use intellect_core::time::MonoNs;
use intellect_core::trading_types::{
    NativeId, OrderLookup, OrderReport, OrderTerms, QuestionNo, VenueText,
};
use std::num::NonZeroU32;

/// What the venue has said about the ids since the start. No record says it.
#[derive(Debug, Default)]
#[cfg_attr(test, derive(Clone))]
pub(super) struct Names {
    /// A change of the order has left, or may have left before the start.
    pub(super) has_sent_a_change: bool,
    ended: Vec<NativeId>,
    /// The ids that it has confirmed or shown working, and last of all the one that came last.
    working: Vec<NativeId>,
    /// The whole quantity and the price in the last word that showed each of them working. The one
    /// without an id is from a word that names none.
    terms: Vec<(Option<NativeId>, u32, Option<OrderPrice>)>,
    /// The last question before a change was confirmed.
    confirmed_after: QuestionNo,
    /// After a change that was confirmed without its new id, an answer has named that one.
    has_the_new_one: bool,
    /// The venue has refused the change that is open, and the order does not stand by that yet.
    pub(super) refusal: Option<Refused>,
    end: Option<End>,
}

/// What the venue has said with its refusal of a change.
#[derive(Clone, Debug)]
pub(super) struct Refused {
    pub(super) code: Option<String>,
    pub(super) text: Option<VenueText>,
}

/// An end that has ended nothing, and that no later answer has settled.
#[derive(Clone, Copy, Debug)]
struct End {
    /// The last question before it.
    question: QuestionNo,
    /// How long the order goes on as if it worked. `None` while another id counts.
    until: Option<MonoNs>,
}

/// Whether a change gives the order a new id here (05 §1a).
fn is_renamed(turn: &Turn) -> bool {
    turn.wiring.capabilities.lookup != OrderLookup::ByNativeId
}

impl Known {
    /// Whether a confirmed change has put a new id in the place of the one with this number, or it
    /// is that of a change that was refused. When nobody knows which id the order had before that
    /// change, or a new one is still to be named, any of them can be the one that works.
    fn is_out(&self, number: usize) -> bool {
        let refused = self.ids_before_refusal.filter(|it| *it > 0);
        let is_refused = refused.is_some_and(|before| number >= before) && !self.lacks_new_id;
        number < self.ids_replaced || is_refused
    }
}

impl Order {
    /// The question of the list that shows the order by its id, as the answer for the order where
    /// the venue has no lookup by id (ADR-0061).
    pub(super) fn answer_in_the_list(
        &mut self,
        list: Option<QuestionNo>,
        by: &FoundBy,
        turn: &Turn,
    ) -> Option<QuestionNo> {
        let is_lookup = matches!(by, FoundBy::Identity) && names_in_the_answer(turn);
        let list = list.filter(|_| is_lookup)?;
        self.inquiry.takes_answer(list, turn)
    }
    /// Takes over what a word says about the ids that it names.
    pub(super) fn hears_of_its_ids(
        &mut self,
        report: &OrderReport,
        answer: Option<QuestionNo>,
        turn: &Turn,
    ) {
        let named = &report.ids.host_ids;
        let names = &mut self.names;
        let settles = |end: End| answer > Some(end.question);
        let is_later = names.end.is_none_or(settles) && answer.is_some();
        if is_later && names_the_state(report) {
            names.end = None;
        }
        let since = self.known.ids_before_change;
        let is_new = |id: &NativeId| {
            let mut known = self.known.host_ids.iter().chain(&self.new_ids).skip(since);
            known.any(|it| it == id)
        };
        if answer > Some(names.confirmed_after) && named.iter().any(is_new) {
            names.has_the_new_one = true;
        }
        if shows_it_working(report) {
            if is_later {
                names.ended.retain(|id| !named.contains(id));
            }
            self.is_shown_working(report, turn);
        } else if names_an_end(report) && is_renamed(turn) {
            names.ended.retain(|id| !named.contains(id));
            names.ended.extend(named.iter().cloned());
        }
    }

    fn is_shown_working(&mut self, report: &OrderReport, turn: &Turn) {
        let known = self.host_ids().cloned().enumerate();
        let named = known.filter(|(_, id)| report.ids.host_ids.contains(id));
        let named = named.filter(|(number, id)| is_renamed(turn) && self.can_work(*number, id));
        let named: Vec<NativeId> = named.map(|(_, id)| id).collect();
        if is_renamed(turn) && named.is_empty() && !report.ids.host_ids.is_empty() {
            return;
        }
        let terms = report.terms.as_ref();
        let terms = terms.and_then(|it| Some((u32::try_from(it.qty.get()).ok()?, it.price)));
        let names = &mut self.names;
        names.working.retain(|id| !named.contains(id));
        names.working.extend(named.iter().cloned());
        if let Some((qty, price)) = terms {
            let is_old = |id: &Option<NativeId>| id.as_ref().is_none_or(|id| named.contains(id));
            names.terms.retain(|(id, ..)| !is_old(id));
            let mut of: Vec<_> = named.into_iter().map(Some).collect();
            if of.is_empty() {
                of.push(None);
            }
            names
                .terms
                .extend(of.into_iter().map(|id| (id, qty, price)));
        }
    }

    /// Whether the id can still work. Three things say that it cannot: its end, a confirmed change
    /// with a new one, and the refusal of the change that it came from.
    fn can_work(&self, number: usize, id: &NativeId) -> bool {
        let is_refused = self.names.refusal.is_some()
            && self.known.ids_before_change > 0
            && number >= self.known.ids_before_change;
        !self.known.is_out(number) && !is_refused && !self.names.ended.contains(id)
    }

    /// Whether the order works under a new id that the venue has not named for sure.
    fn lacks_its_new_id(&self) -> bool {
        self.known.lacks_new_id && !self.names.has_the_new_one
    }

    /// Whether the venue has an id of the order that nobody knows here.
    fn can_have_another(&self) -> bool {
        self.sent_change().is_some() || self.lacks_its_new_id()
    }

    /// What the venue has shown last for each id that can still work.
    fn shown_for_the_live(&self) -> impl Iterator<Item = (u32, Option<OrderPrice>)> {
        let is_live = |of: &NativeId| {
            let mut known = self.host_ids().enumerate();
            known.any(|(number, id)| id == of && self.can_work(number, id))
        };
        let shown = self.names.terms.iter();
        let live = shown.filter(move |(id, ..)| id.as_ref().is_none_or(is_live));
        live.map(|(_, qty, price)| (*qty, *price))
    }

    /// The smallest quantity among them.
    pub(super) fn shown_qty_at_least(&self) -> Option<u32> {
        self.shown_for_the_live().map(|(qty, _)| qty).min()
    }

    /// The smallest quantity and the lowest limit that may be in force now (08, "What counts as
    /// more").
    pub(in crate::account) fn least_terms(&self) -> OrderTerms {
        let shown = self.shown_for_the_live();
        shown.fold(
            self.known.least_with(self.sent_change()),
            |least, (qty, price)| {
                let qty = NonZeroU32::new(qty).unwrap_or(least.qty);
                least_of(least, qty, price.unwrap_or(least.price))
            },
        )
    }

    /// Whether an entry can fill or cost more with these terms than with those (30 §5).
    pub(super) fn is_raised_by(&self, asked: OrderTerms) -> bool {
        let least = self.least_terms();
        self.known.is_entry() && adds_exposure((least.qty, least.price), (asked.qty, asked.price))
    }

    /// Whether the end that the venue names is that of the whole order.
    pub(super) fn is_whole_end(
        &self,
        report: &OrderReport,
        answer: Option<QuestionNo>,
        turn: &Turn,
    ) -> bool {
        let named = &report.ids.host_ids;
        let is_named = |id: &NativeId| named.contains(id);
        if !is_renamed(turn) {
            return named.is_empty() || self.host_ids().last().is_some_and(is_named);
        }
        if answer.is_some() && !named.is_empty() {
            return self.is_ended_by_the_answer(named);
        }
        if answer.is_some() && self.is_nameless() {
            return true;
        }
        if self.can_have_another() {
            return false;
        }
        let has_changed = self.names.has_sent_a_change;
        if named.is_empty() {
            return !has_changed && self.host_ids().nth(1).is_none();
        }
        let mut known = self.host_ids().enumerate();
        let can_work = known.any(|(number, id)| self.can_work(number, id));
        !can_work && (!has_changed || self.names.working.last().is_some_and(is_named))
    }

    /// The answer to a question speaks of the whole order. Only an id that another one has replaced,
    /// or that of a refused change, is not the order's any more.
    fn is_ended_by_the_answer(&self, named: &[NativeId]) -> bool {
        let known = &self.known;
        let is_refused = self.names.refusal.is_some();
        let first_new = known.ids_before_change;
        let was_refused = known.ids_before_refusal.or(is_refused.then_some(first_new));
        if was_refused == Some(0) {
            // Nobody knows which of them is that of the change.
            return self.host_ids().all(|id| named.contains(id));
        }
        // A change that is open has a new id already, whether or not it is confirmed.
        let has_a_new_one =
            !is_refused && self.sent_change().is_some() && self.host_ids().nth(first_new).is_some();
        let mut shown = self.host_ids().enumerate();
        shown.any(|(number, id)| {
            let is_replaced = has_a_new_one && number < first_new;
            let is_of_the_refused = is_refused && number >= first_new;
            let is_out = known.is_out(number) || is_replaced || is_of_the_refused;
            named.contains(id) && !is_out
        })
    }

    /// Whether another id counts after an end that has ended nothing: one that can still work, and
    /// that the venue has confirmed or shown working since the start.
    fn has_one_that_counts(&self) -> bool {
        let first = if self.lacks_its_new_id() {
            self.known.ids_before_change
        } else {
            0
        };
        let mut known = self.host_ids().enumerate().skip(first);
        known.any(|(number, id)| self.names.working.contains(id) && self.can_work(number, id))
    }

    /// Whether the venue has reported an end that can be the end of the order. Only the answer to a
    /// later question says whether it is.
    pub(super) fn may_be_over(&self) -> bool {
        self.names.end.is_some() && !self.has_one_that_counts()
    }

    /// Whether no id counts any more once this word has confirmed the change that is open: only the
    /// new one does then, and the word has to name it.
    pub(super) fn may_be_over_with(&self, report: &OrderReport) -> bool {
        let new = self
            .host_ids()
            .enumerate()
            .skip(self.known.ids_before_change);
        let mut named = new.filter(|(_, id)| report.ids.host_ids.contains(id));
        self.names.end.is_some() && !named.any(|(number, id)| self.can_work(number, id))
    }

    /// An end has ended nothing.
    pub(super) fn is_left_open_by(&mut self, report: &OrderReport, turn: &Turn) {
        if !is_renamed(turn) {
            return;
        }
        if report.ids.host_ids.is_empty() {
            self.names.working.clear();
        }
        let question = turn.asked.last;
        let until = self.names.end.and_then(|end| end.until);
        self.names.end = Some(End { question, until });
    }

    /// The venue has confirmed a change.
    pub(super) const fn is_confirmed(&mut self, turn: &Turn) {
        self.names.confirmed_after = turn.asked.last;
        self.names.has_the_new_one = false;
    }

    /// Judges after every word whether an id counts. When none does, the time of the venue begins.
    pub(super) fn judges_its_end(&mut self, turn: &Turn) {
        let is_over = self.may_be_over();
        if let Some(end) = &mut self.names.end {
            let until = end.until;
            let time = || turn.after(turn.wiring.waits.ack_timeout);
            end.until = is_over.then(|| until.unwrap_or_else(time));
        }
        if self.known.has_ended() {
            self.names.end = None;
        }
    }

    /// Whether the venue has not said in time whether the order works or has ended (T-FSM-366).
    pub(super) fn is_no_cover_any_more(&self, turn: &Turn) -> bool {
        let until = self.names.end.and_then(|end| end.until);
        self.known.is_settled() && until.is_some_and(|until| until.0 <= turn.mono_ns.0)
    }
}

/// Whether the word says that the order works or that it has ended.
fn names_the_state(report: &OrderReport) -> bool {
    shows_it_working(report) || names_an_end(report)
}
