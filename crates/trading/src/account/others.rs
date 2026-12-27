//! The orders on the account that no record of the engine names (13 §1): those that somebody else
//! sent, and those with the engine's own mark whose record is lost.
//!
//! Such an order takes its quantity out of the room for a sell for as long as an order of the
//! engine would count: until the venue has named its end and every execution up to that is in the
//! ledger. Nothing here cancels one.
//!
//! The list lives in memory alone. After a restart it is empty until the venue has sent every order
//! of the account, and an order that such a list leaves out stays (REQ-A-026).

use super::ledger::Ledger;
use intellect_core::contract::{ContractId, Holding};
use intellect_core::enums::Side;
use intellect_core::scope::AccountRef;
use intellect_core::time::TsNs;
use intellect_core::trading_types::{
    OrderReport, QuestionNo, ReportedIds, ReportedStatus, ReportedTerms,
};
use std::mem;

#[derive(Debug, Default)]
#[cfg_attr(test, derive(Clone))]
pub(super) struct Others {
    known: Vec<Other>,
    /// What the venue said last of one of them leaves something open, and its list of every order
    /// was not asked for since.
    lacks_a_list: bool,
}

/// One of them, as the venue has shown it last.
#[derive(Clone, Debug, Default)]
pub(super) struct Other {
    pub(super) ids: ReportedIds,
    /// `None` until the venue names them. It counts for nothing until then, because nobody knows
    /// where.
    pub(super) terms: Option<ReportedTerms>,
    end: End,
    /// Whether it has the engine's own mark (05 §1a). A number of the engine is none: another
    /// program can give the same.
    pub(super) is_marked: bool,
    /// The venue's own time for that.
    said_at: Option<TsNs>,
    /// The question of the list that said it, or the last one that had left when it came by itself.
    heard_at: Option<QuestionNo>,
    /// The list was asked for because of it, and what was open is open still.
    has_asked: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum End {
    #[default]
    None,
    /// The venue has not named how much had filled by then. All of it counts.
    Uncounted,
    After(i64),
}

/// Whether two names are of one order. A number means something only in its connection.
fn is_one(first: &ReportedIds, second: &ReportedIds) -> bool {
    let mut host_ids = first.host_ids.iter();
    let number = |ids: &ReportedIds| ids.connection.clone().zip(ids.native_order_id.clone());
    host_ids.any(|id| second.host_ids.contains(id))
        || number(first).is_some_and(|it| Some(it) == number(second))
        || first.client_ref.is_some() && first.client_ref == second.client_ref
}

impl Others {
    /// Takes over what the venue says about an order that none of the engine's is. `is_marked` says
    /// that it has the engine's own mark. `list` is the question that the list answers in which it
    /// stands, and `last` the last question of all. Only a list that was asked for after everything
    /// else is sure to be the newest, because words and answers can overtake each other.
    pub(super) fn hear(
        &mut self,
        report: &OrderReport,
        is_marked: bool,
        list: Option<QuestionNo>,
        last: QuestionNo,
    ) {
        // These answer a question for one order, and nobody asks for one of these.
        if let ReportedStatus::NotFound | ReportedStatus::NotAccepted = report.status {
            return;
        }
        // Without a name only its terms say which order it is, or each list would add it again.
        let has_no_name = |ids: &ReportedIds| *ids == ReportedIds::default();
        let is_it = |it: &Other| {
            let are_nameless = has_no_name(&it.ids) && has_no_name(&report.ids);
            is_one(&it.ids, &report.ids) || are_nameless && it.terms == report.terms
        };
        // One word can say that two names are of one order.
        let all = mem::take(&mut self.known).into_iter();
        let (known, rest) = all.partition(is_it);
        self.known = rest;
        let known: Vec<Other> = known;
        let mut other = known.into_iter().reduce(Other::joined).unwrap_or_default();
        other.is_marked |= is_marked;
        let before = other.clone();
        self.lacks_a_list |= other.hears(report);
        let is_latest = |list| before.heard_at.is_none_or(|at| at < list);
        let is_sure = list.is_some_and(is_latest) || report.venue_ts.is_some();
        other.heard_at = before.heard_at.max(Some(list.unwrap_or(last)));
        if !is_sure && before.leaves_more(&other, list.is_some()) {
            // The list that is asked for now says which of the two is so.
            self.lacks_a_list = true;
            other = Other {
                ids: other.ids,
                heard_at: other.heard_at,
                ..before
            };
        }
        self.known.push(other);
    }

    pub(super) fn all(&self) -> impl Iterator<Item = &Other> {
        self.known.iter()
    }

    /// Whether the list of every order of the venue has to be asked for now.
    pub(super) const fn asks_for_a_list(&mut self) -> bool {
        mem::replace(&mut self.lacks_a_list, false)
    }
}

impl Other {
    /// Both are one order. The later word on it counts.
    fn joined(self, later: Self) -> Self {
        let mut ids = self.ids;
        learn(&mut ids, &later.ids);
        Self {
            ids,
            terms: later.terms.or(self.terms),
            is_marked: self.is_marked || later.is_marked,
            ..later
        }
    }

    /// Gives whether that leaves something open that a list can settle.
    fn hears(&mut self, report: &OrderReport) -> bool {
        learn(&mut self.ids, &report.ids);
        let times = report.venue_ts.zip(self.said_at);
        if times.is_some_and(|(now, last)| now.0 < last.0) {
            return false;
        }
        self.said_at = report.venue_ts.or(self.said_at);
        if report.terms.is_some() {
            self.terms.clone_from(&report.terms);
        }
        let had_ended = self.end != End::None;
        let filled = report.filled.map(|qty| qty.get());
        let after = |filled: Option<i64>| filled.map_or(End::Uncounted, End::After);
        self.end = match report.status {
            ReportedStatus::Working => End::None,
            ReportedStatus::Filled => after(filled.or_else(|| self.qty())),
            ReportedStatus::Cancelled
            | ReportedStatus::Rejected { .. }
            | ReportedStatus::Expired => after(filled),
            _ => self.end,
        };
        // It can be the older word that came late.
        let came_back = had_ended && self.end == End::None && times.is_none();
        let is_unclear = self.terms.is_none() && self.end != End::After(0);
        let is_open = is_unclear || self.end == End::Uncounted;
        let asks = came_back || is_open && !self.has_asked;
        self.has_asked = is_open;
        asks
    }

    /// Whether this holds on although `other` came later, and nobody knows which one is newer: with
    /// it more can still fill, or the order has ended, which only a list denies in vain.
    fn leaves_more(&self, other: &Self, is_list: bool) -> bool {
        let has_ended = |it: &Self| it.end != End::None;
        let is_more = self.whole() > other.whole();
        match (has_ended(self), has_ended(other)) {
            (false, false) => is_more,
            (true, true) => is_list && is_more,
            (true, false) => is_list || is_more,
            (false, true) => false,
        }
    }

    /// Whether the venue has not named an end of it.
    pub(super) fn works(&self) -> bool {
        self.end == End::None
    }

    fn qty(&self) -> Option<i64> {
        self.terms.as_ref().map(|terms| terms.qty.get())
    }

    /// What it changes in all: what has filled, and what can still fill.
    fn whole(&self) -> Option<i64> {
        match self.end {
            End::None | End::Uncounted => self.qty(),
            End::After(filled) => Some(filled),
        }
    }

    /// Whether it is an order in this contract, and on which side.
    pub(super) fn side_on(&self, contract: &ContractId) -> Option<Side> {
        let terms = self.terms.as_ref()?;
        let is_on =
            matches!(&terms.contract.holding, Some(Holding::Contract(id)) if id == contract);
        is_on.then_some(terms.side)
    }

    /// What it can still change of what is held: what can fill, and what has filled without its
    /// execution being here.
    pub(super) fn open_qty(&self, account: &AccountRef, ledger: &Ledger) -> i64 {
        let all = ledger.of_no_order(account);
        let own = all.filter(|it| is_one(&it.ids, &self.ids));
        let booked: i64 = own.map(|it| it.qty.get()).sum();
        self.whole().map_or(0, |whole| (whole - booked).max(0))
    }

    /// Whether something of it can still come, also when nobody knows how much.
    pub(super) fn is_open(&self, account: &AccountRef, ledger: &Ledger) -> bool {
        let is_unclear = self.terms.is_none() && !matches!(self.end, End::After(_));
        is_unclear || self.open_qty(account, ledger) > 0
    }

    /// The name under which its owner finds it at the broker.
    pub(super) fn name(&self) -> String {
        let id = self
            .ids
            .host_ids
            .last()
            .or(self.ids.native_order_id.as_ref());
        id.map_or_else(|| "without an id".to_owned(), ToString::to_string)
    }
}

/// Adds the names that are new. A number gives way to that of a later connection.
fn learn(known: &mut ReportedIds, ids: &ReportedIds) {
    for id in &ids.host_ids {
        if !known.host_ids.contains(id) {
            known.host_ids.push(id.clone());
        }
    }
    if ids.native_order_id.is_some() {
        known.connection.clone_from(&ids.connection);
        known.native_order_id.clone_from(&ids.native_order_id);
    }
    if ids.client_ref.is_some() {
        known.client_ref.clone_from(&ids.client_ref);
    }
}
