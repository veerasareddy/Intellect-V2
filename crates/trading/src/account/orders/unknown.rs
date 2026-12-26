//! The order of which nobody knows what became (08 §Order, 05 §1a).
//!
//! The account asks the venue until it knows. Time only leads to the next question. An order ends
//! on what the venue says about the order itself, or with everything that proves that it never
//! accepted it; a late-fill watch ends on the order or on the end of its contract (REQ-A-026).

use super::super::ledger::Allocation;
use super::super::trade::Trades;
use super::super::{Refusal, Turn};
use super::known::Reply;
use super::{
    NewOrder, Order, Orders, is_before, later, names_in_the_answer, shows_it_working, submit_hold,
};
use intellect_core::contract::{ExposureKey, Holding};
use intellect_core::enums::Side;
use intellect_core::event::{
    Event, LateFillWatchReleased, OrderNotAccepted, OrderOwnerAcknowledged,
    OrderResolvedOffPlatform, VenueOrdersCompared, WatchEvidence,
};
use intellect_core::id::{EventId, IdError, OrderId};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::AccountRef;
use intellect_core::time::{MonoNs, TsNs};
use intellect_core::trading_types::{
    NativeId, OrderContract, OrderEnd, OrderLookup, OrderPurpose, OrderReport, OrderState,
    QuestionNo, ReportedStatus, UnknownCause, VenueCommand, VenueQuery,
};
use std::mem;
use std::num::NonZeroU32;

/// The last question of one kind that has its answer. The same answer again, or one that a later
/// one has overtaken, is no more than a report of the stream: it can show an order, and proves
/// nothing.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Answered(pub(super) QuestionNo);

impl Answered {
    /// The question that this answer is to, when it says something new.
    pub(super) fn take(&mut self, answer: QuestionNo, turn: &Turn) -> Option<QuestionNo> {
        let is_new = answer > self.0 && turn.has_asked(answer);
        if is_new {
            self.0 = answer;
        }
        is_new.then_some(answer)
    }
}

/// How far the account is with the question for the executions of an order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum History {
    NotNeeded,
    Wanted,
    /// An answer to this question, or to a later one, has them.
    Asked(QuestionNo),
    Known,
}

/// How far the comparison is with an order whose reply was lost (05 §1a).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Compared {
    Nothing,
    /// The first complete answer does not show the order. The venue can be late with it.
    ShowsNone,
    HasRun,
}

/// What the venue has said against an order. An older word can still be on its way that says the
/// opposite, so only a later one counts.
#[derive(Clone, Copy, Debug)]
struct Doubt {
    /// An answer is later when it is to a question after this one.
    question: QuestionNo,
    /// The time of the venue for what it said. `None` when that has none or stands for something
    /// else.
    said_at: Option<TsNs>,
}

/// What the account has asked about an order and not learnt yet. A restart begins it anew.
#[derive(Debug)]
#[cfg_attr(test, derive(Clone))]
pub(super) struct Inquiry {
    answered: Answered,
    /// A word has left open what an order is that nobody has lost. The last question before the
    /// newest such word: the venue is asked until a later one has its answer.
    wanted: Option<QuestionNo>,
    /// When the next question may leave. `None`: at once.
    ask_again: Option<MonoNs>,
    /// The last question before the order left. The answer to it can be from before that as well.
    begun_after: QuestionNo,
    /// From here on the lookup of the venue has to have the order (`order.unknown_min_settle_s`).
    settles_at: MonoNs,
    /// The last question before that.
    too_early: QuestionNo,
    doubt: Option<Doubt>,
    /// The venue has said that the order has ended, and not how much had filled by then. The
    /// history was asked for after that, so its answer has everything.
    is_over: bool,
    history: History,
    /// The venue says that it never accepted the order.
    is_denied: bool,
    /// What the broker holds was asked for then, for the end of the order.
    positions: Option<QuestionNo>,
    compared: Compared,
}

impl Inquiry {
    pub(super) const fn new() -> Self {
        Self {
            answered: Answered(QuestionNo(0)),
            wanted: None,
            ask_again: None,
            begun_after: QuestionNo(0),
            settles_at: MonoNs(0),
            too_early: QuestionNo(0),
            doubt: None,
            is_over: false,
            history: History::NotNeeded,
            is_denied: false,
            positions: None,
            compared: Compared::Nothing,
        }
    }

    /// The order leaves for the venue now, or it may have left at any time before.
    pub(super) fn begin(&mut self, turn: &Turn) {
        self.settles_at = turn.after(turn.wiring.waits.unknown_min_settle);
        self.begun_after = turn.asked.last;
    }

    /// Whether the answer to this question is from after the order had left.
    pub(super) fn is_after_it_left(&self, answer: QuestionNo) -> bool {
        answer > self.begun_after
    }

    /// Remembers a question that leaves before the lookup of the venue has to have the order.
    const fn note(&mut self, question: QuestionNo, turn: &Turn) {
        if turn.mono_ns.0 < self.settles_at.0 {
            self.too_early = question;
        }
    }

    /// A question for the order leaves now.
    pub(super) fn leaves(&mut self, question: QuestionNo, turn: &Turn) {
        self.note(question, turn);
        if self.wanted.is_some() {
            self.ask_again = Some(turn.after(turn.wiring.waits.ack_timeout));
        }
    }

    /// The question for the order that this answer is to, when it says something new.
    pub(super) fn takes_answer(&mut self, answer: QuestionNo, turn: &Turn) -> Option<QuestionNo> {
        let answer = self.answered.take(answer, turn);
        if answer > self.wanted {
            self.wanted = None;
        }
        answer
    }

    /// Remembers that the venue has to be asked for the order. The answer that is on its way can be
    /// from before this word. Gives whether nothing had asked for that yet.
    pub(super) const fn wants(&mut self, turn: &Turn) -> bool {
        self.wanted.replace(turn.asked.last).is_none()
    }

    /// Whether a word has left open what the order is.
    pub(super) const fn is_wanted(&self) -> bool {
        self.wanted.is_some()
    }

    /// The next question has its time already, or gets it now.
    pub(super) fn ask_later(&mut self, turn: &Turn) {
        let next = turn.after(turn.wiring.waits.ack_timeout);
        self.ask_again.get_or_insert(next);
    }

    /// Nothing about the order is open any more but what a word of the venue has left so, and after
    /// the end not that either.
    pub(super) const fn settle(&mut self, has_ended: bool) {
        if has_ended {
            self.wanted = None;
        }
        if self.wanted.is_none() {
            self.ask_again = None;
        }
        self.doubt = None;
        self.is_over = false;
        self.history = History::NotNeeded;
        self.is_denied = false;
        self.positions = None;
    }

    /// The executions of the order are needed as they are from now on, unless an answer that has
    /// them is on its way.
    pub(super) const fn want_history(&mut self) {
        if !matches!(self.history, History::Asked(_)) {
            self.history = History::Wanted;
        }
    }

    /// The venue says that the order has ended. An older word can still show it working.
    fn doubts_what_is_older(&mut self, report: &OrderReport, turn: &Turn) {
        let before = self.doubt.and_then(|doubt| doubt.said_at);
        self.doubt = Some(Doubt {
            question: turn.asked.last,
            said_at: later(before, report.venue_ts),
        });
    }

    /// A correction has taken an end back. Its own time is that of the execution that it corrects,
    /// so only an answer to a later question is later than it.
    pub(super) const fn corrected(&mut self, turn: &Turn) {
        self.doubt = Some(Doubt {
            question: turn.asked.last,
            said_at: None,
        });
        self.is_over = false;
        self.history = History::Wanted;
        self.ask_again = None;
    }

    /// Whether the word is later than what the venue has said against the order.
    fn is_later(&self, report: &OrderReport, answer: Option<QuestionNo>) -> bool {
        self.doubt.is_none_or(|doubt| {
            is_before(doubt.said_at, report.venue_ts) || answer > Some(doubt.question)
        })
    }
}

#[cfg(test)]
impl Inquiry {
    /// Everything that decides what can come next. The numbers of the questions say nothing by
    /// themselves: `rank` gives how many of the answers that can still come are not later than one.
    pub(super) fn key(
        &self,
        rank: impl Fn(QuestionNo) -> usize,
        trades: &Trades,
        of: &ExposureKey,
    ) -> String {
        let Self {
            answered,
            wanted,
            ask_again,
            begun_after,
            settles_at,
            too_early,
            doubt,
            is_over,
            history,
            is_denied,
            positions,
            compared: _,
        } = self;
        let doubt = doubt.map(|doubt| (rank(doubt.question), doubt.said_at));
        let history = match history {
            History::Asked(question) => format!("asked {}", rank(*question)),
            other => format!("{other:?}"),
        };
        let numbers = (rank(answered.0), rank(*begun_after), rank(*too_early));
        let positions = positions.map(|since| trades.agrees(of, since));
        let waits = (settles_at.0 > 0, is_denied, positions, ask_again.is_some());
        let wanted = wanted.map(rank);
        format!("{numbers:?} {wanted:?} {waits:?} {doubt:?} {is_over} {history}")
    }

    pub(super) const fn asks_for_positions(&self) -> bool {
        self.positions.is_some()
    }

    /// As in the search: a wait is over or it is not.
    pub(super) fn has_waited_until(&mut self, now: i64) {
        self.ask_again = self.ask_again.map(|at| MonoNs(i64::from(at.0 > now)));
        self.settles_at = MonoNs(i64::from(self.settles_at.0 > now));
    }
}

/// What the count of the venue at the end of an order says about the ledger.
enum Count {
    /// The ledger has all of it.
    Reached,
    /// The ledger lacks some of it.
    More,
    /// There is none, or it names what a correction has taken back.
    SaysNothing,
}

/// What a comparison shows of one order.
enum Shown<'a> {
    Nothing,
    One(&'a OrderReport),
    /// Two that it can be, or one that is not surely it.
    Unclear,
}

impl Orders {
    /// The owner takes note of what an unknown order can still cost. Nothing is released by it.
    pub(in crate::account) fn acknowledged(
        &mut self,
        known: OrderOwnerAcknowledged,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let is_open = |state| matches!(state, OrderState::Unknown(_));
        let Some(order) = self.unknown(known.order_id, is_open, turn) else {
            return Ok(());
        };
        let worst_case = order.reservation();
        if known.worst_case != worst_case {
            turn.step.refused = Some(Refusal::NotRepeated(worst_case));
            return Ok(());
        }
        order.tell(Event::OrderOwnerAcknowledged(known), turn)?;
        Ok(())
    }

    /// The owner has settled the order with the broker. A watch goes on in its place.
    pub(in crate::account) fn resolved_off_platform(
        &mut self,
        resolved: OrderResolvedOffPlatform,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let is_open = |state| {
            matches!(
                state,
                OrderState::Unknown(_) | OrderState::UnknownOwnerAcknowledged
            )
        };
        let order_id = resolved.order_id;
        let Some(order) = self.unknown(order_id, is_open, turn) else {
            return Ok(());
        };
        if resolved.broker_reference.trim().is_empty() {
            turn.step.refused = Some(Refusal::NoReference(order_id));
            return Ok(());
        }
        // Under a watch all that the venue has ever shown counts. That can be more than before, and
        // the record of the watch names no amount (30 §5).
        order.become_unknown(order.known.lost_by, order.known.total, turn)?;
        order.tell(Event::OrderResolvedOffPlatform(resolved), turn)?;
        Ok(())
    }

    fn unknown(
        &mut self,
        id: OrderId,
        is_open: impl Fn(OrderState) -> bool,
        turn: &mut Turn,
    ) -> Option<&mut Order> {
        let is_it = |order: &&mut Order| order.id() == id && is_open(order.state());
        let order = self.orders.iter_mut().find(is_it);
        if order.is_none() {
            turn.step.refused = Some(Refusal::NotUnknown(id));
        }
        order
    }

    /// Whether nobody knows what became of an order on the contract. Then no entry goes out on it.
    fn is_unsure_of(&self, contract: &OrderContract) -> bool {
        self.orders.iter().any(|order| {
            let is_open = order.known.is_unknown() || order.known.is_watched;
            is_open && order.known.created.contract.contract_id == contract.contract_id
        })
    }

    /// The venue is connected again. Nothing answers what was asked before, so it is asked anew.
    /// What the broker held before proves nothing any more either (09 §5).
    pub(in crate::account) fn connected(&mut self) {
        for order in &mut self.orders {
            order.inquiry.positions = None;
            order.inquiry.ask_again = None;
        }
    }

    /// The venue has sent every execution since `since`, and they are counted.
    pub(in crate::account) fn has_history(
        &mut self,
        answer: QuestionNo,
        account: &AccountRef,
        since: TsNs,
        turn: &Turn,
    ) {
        if *account != turn.account || !turn.has_asked(answer) {
            return;
        }
        for order in &mut self.orders {
            let has_all = since.0 <= order.known.created_at.0;
            if let History::Asked(question) = order.inquiry.history
                && answer >= question
                && has_all
            {
                order.inquiry.history = History::Known;
            }
        }
    }

    /// Ends what is proven by now, and asks the venue for every order of which it has not said
    /// enough.
    pub(in crate::account) fn find_out(
        &mut self,
        trades: &mut Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        for order in &mut self.orders {
            order.judge(trades, turn)?;
        }
        self.ask_for_executions(turn);
        // Only a list from after a submit says anything about it, so one that leaves now is first.
        let is_submit = |command: &VenueCommand| matches!(command, VenueCommand::Place { .. });
        let submits = turn.step.commands.iter().any(is_submit);
        let mut asks_for_all = self.others.asks_for_a_list();
        for order in &mut self.orders {
            if !order.is_due(turn) || submits && order.is_sought(turn) {
                continue;
            }
            let inquiry = &mut order.inquiry;
            inquiry.ask_again = Some(turn.after(turn.wiring.waits.ack_timeout));
            if inquiry.positions.is_some() {
                trades.ask_positions(&order.exposure());
            }
            if order.is_sought(turn) {
                asks_for_all = true;
            }
            if order.is_open() {
                order.ask(turn);
            }
        }
        if asks_for_all {
            let question = turn.ask(|no, account| VenueQuery::Orders { no, account });
            for order in &mut self.orders {
                order.inquiry.note(question, turn);
            }
        }
        Ok(())
    }

    /// One question for every order that needs one. It goes out again with the next question for an
    /// order whose answer has not come.
    fn ask_for_executions(&mut self, turn: &mut Turn) {
        let needs_it = |order: &&Order| match order.inquiry.history {
            History::Wanted => true,
            History::Asked(_) => order.is_due(turn),
            History::NotNeeded | History::Known => false,
        };
        let needing = self.orders.iter().filter(needs_it);
        let Some(since) = needing.map(|order| order.known.created_at.0).min() else {
            return;
        };
        let since = TsNs(since);
        let question = turn.ask(|no, account| VenueQuery::Executions { no, account, since });
        for order in &mut self.orders {
            let history = &mut order.inquiry.history;
            if *history == History::Wanted {
                *history = History::Asked(question);
            }
        }
    }

    /// Whether the account may not submit this order yet: another submit has no reply, at a venue
    /// that names an order only there, and the comparison has not run for it. An exit does not wait
    /// for the time in which the venue can be late when it can be taken for no lost order.
    pub(super) fn holds_back(
        &self,
        contract: &OrderContract,
        side: Side,
        purpose: OrderPurpose,
    ) -> bool {
        let is_lost = |order: &&Order| order.is_nameless() && !order.known.has_ended();
        let was_lost = |order: &&Order| order.known.reply != Reply::Expected;
        let lost = self.orders.iter().filter(is_lost).filter(was_lost);
        let is_apart = |order: &Order| !order.is_on(contract, side);
        let can_go_early = purpose != OrderPurpose::Entry && lost.clone().all(is_apart);
        self.orders.iter().any(|order| {
            let shows_none = order.inquiry.compared == Compared::ShowsNone;
            order.holds_the_next() && !(can_go_early && shows_none)
        })
    }

    /// What speaks against a new order while nobody knows what became of another one.
    pub(super) fn reason_against(&self, new: &NewOrder, turn: &Turn) -> Option<Reason> {
        let (contract, side) = (&new.contract, new.terms.side);
        if names_in_the_answer(turn) && self.holds_back(contract, side, new.purpose) {
            return Some(submit_hold(turn));
        }
        if new.purpose != OrderPurpose::Entry {
            return None;
        }
        self.unsure_of(contract, turn)
    }

    /// What speaks against more contracts or a higher limit for this entry, as it does against a
    /// new entry.
    pub(in crate::account) fn reason_against_raise(
        &self,
        order_id: OrderId,
        turn: &Turn,
    ) -> Option<Reason> {
        self.unsure_of(&self.get(order_id)?.created().contract, turn)
    }

    /// What may have come since the command of this record was decided (T-FSM-233, T-FSM-252): the
    /// session of a new order is over, or nobody knows any more what became of another order on the
    /// contract that it adds to.
    pub(in crate::account) fn reason_against_release(
        &self,
        record: EventId,
        turn: &Turn,
    ) -> Option<Reason> {
        let mut orders = self.orders.iter();
        let order = orders.find(|it| it.held.as_ref().is_some_and(|held| held.record == record))?;
        let created = order.created();
        let is_new = order.known.is_created();
        if is_new {
            let underlying = created.contract.contract_id.underlying();
            if let Err(closed) = (turn.wiring.session)(underlying, turn.ts_ns) {
                return Some(closed.reason(underlying, "Nothing to do: the order was not sent."));
            }
        }
        let is_entry = is_new && created.purpose == OrderPurpose::Entry;
        let adds = is_entry || self.end_of_raise(record).is_some();
        adds.then(|| self.unsure_of(&created.contract, turn))?
    }

    fn unsure_of(&self, contract: &OrderContract, turn: &Turn) -> Option<Reason> {
        let venue = EvidenceValue::Text(turn.venue().to_owned());
        let named = EvidenceValue::Text(contract.contract_id.to_string());
        let evidence = [("venue", venue), ("contract", named)];
        let is_unsure = self.is_unsure_of(contract);
        is_unsure.then(|| Reason::new(ReasonCode::OrderUnknown, evidence))
    }

    /// Looks for the orders without a name among all that the venue has (05 §1a, rule 3). `answer`
    /// is the question that brought the list.
    pub(super) fn compare(
        &mut self,
        answer: QuestionNo,
        reports: &[OrderReport],
        trades: &mut Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let is_sought = |order: &Order| order.is_sought(turn);
        // The list can show an order that had not left when it was asked for, or whose reply is
        // still on its way. Its id would count as known, and nothing would ever find that order.
        let is_too_old = |order: &Order| {
            order.state() == OrderState::Submitting
                || order.is_unnamed() && !order.inquiry.is_after_it_left(answer)
        };
        if !self.orders.iter().any(is_sought) || self.orders.iter().any(is_too_old) {
            return Ok(());
        }
        let held = self.held_back_by();
        let mut is_unclear = false;
        for (order_id, shown) in self.look_among(reports) {
            let Some(order) = self.orders.iter_mut().find(|order| order.id() == order_id) else {
                continue;
            };
            match shown {
                Shown::Nothing => order.is_not_among_them(answer, turn)?,
                Shown::One(report) => order.is_found(report, trades, turn)?,
                Shown::Unclear => {
                    is_unclear = true;
                    order.may_be_among_them(turn)?;
                }
            }
        }
        for order in &mut self.orders {
            // It has a name by now, or it has ended.
            if order.holds_the_next() && !order.is_unnamed() {
                order.inquiry.compared = Compared::HasRun;
            }
        }
        let host_ids = self.unrecorded(reports);
        if host_ids.is_empty() && !is_unclear && held == self.held_back_by() {
            return Ok(());
        }
        let account = turn.account.clone();
        let compared = VenueOrdersCompared { account, host_ids };
        self.compared(&compared);
        turn.record(None, Event::VenueOrdersCompared(compared))?;
        Ok(())
    }

    /// Takes over the record of a comparison.
    pub(super) fn compared(&mut self, compared: &VenueOrdersCompared) {
        self.seen.extend(compared.host_ids.iter().cloned());
        for order in &mut self.orders {
            order.known.compared();
        }
    }

    /// How many lost replies hold the next submit back.
    fn held_back_by(&self) -> usize {
        let orders = self.orders.iter();
        orders.filter(|order| order.holds_the_next()).count()
    }

    fn look_among<'a>(&self, reports: &'a [OrderReport]) -> Vec<(OrderId, Shown<'a>)> {
        let is_known = |report: &&OrderReport| {
            let seen = report.ids.host_ids.iter().any(|id| self.seen.contains(id));
            seen || self.orders.iter().any(|it| it.has_host_id(&report.ids))
        };
        // The live orders and the history can both have one order. Then the one that works says
        // what it is.
        let mut new: Vec<&OrderReport> = Vec::new();
        for does_work in [true, false] {
            for report in reports
                .iter()
                .filter(|it| shows_it_working(it) == does_work)
            {
                let is_it = |other: &&OrderReport| {
                    let ids = &other.ids.host_ids;
                    report.ids.host_ids.iter().any(|id| ids.contains(id))
                };
                if !is_known(&report) && !new.iter().any(is_it) {
                    new.push(report);
                }
            }
        }
        let unnamed = self.orders.iter().filter(|order| order.is_unnamed());
        let shown = unnamed.map(|order| {
            let candidates: Vec<_> = new.iter().filter(|it| order.can_be(it)).collect();
            let shown = match candidates.as_slice() {
                [] => Shown::Nothing,
                [one] if order.is_surely(one) && !self.can_be_another(one, order) => {
                    Shown::One(one)
                }
                _ => Shown::Unclear,
            };
            (order.id(), shown)
        });
        shown.collect()
    }

    /// Whether what the venue shows is as surely another order that it has not named.
    fn can_be_another(&self, report: &OrderReport, order: &Order) -> bool {
        self.orders.iter().any(|other| {
            let is_open = !other.known.is_created() && !other.known.has_ended();
            let is_unnamed = other.is_nameless() && (is_open || other.known.reply == Reply::Lost);
            other.id() != order.id()
                && is_unnamed
                && other.can_be(report)
                && other.is_surely(report)
        })
    }

    /// The ids in the reports that no record has yet, each once.
    fn unrecorded(&self, reports: &[OrderReport]) -> Vec<NativeId> {
        let mut new: Vec<NativeId> = Vec::new();
        for id in reports.iter().flat_map(|report| &report.ids.host_ids) {
            let mut orders = self.orders.iter();
            let is_recorded =
                self.seen.contains(id) || orders.any(|it| it.known.host_ids.contains(id));
            if !is_recorded && !new.contains(id) {
                new.push(id.clone());
            }
        }
        new
    }
}

impl Order {
    pub(super) fn exposure(&self) -> ExposureKey {
        ExposureKey {
            account: self.known.created.account.clone(),
            holding: Holding::Contract(self.known.created.contract.contract_id.clone()),
        }
    }

    fn is_on(&self, contract: &OrderContract, side: Side) -> bool {
        let created = &self.known.created;
        created.contract.contract_id == contract.contract_id && created.terms.side == side
    }

    /// Whether the venue has the order, or can have it, and has not named it. One that the owner
    /// has to settle is none of these.
    fn is_unnamed(&self) -> bool {
        let is_there = !matches!(self.state(), OrderState::Created | OrderState::Submitting)
            && !self.known.has_ended();
        is_there && self.is_nameless() && self.known.reply != Reply::Unclear
    }

    /// Whether the next submit waits for the comparison because the reply to this one was lost.
    fn holds_the_next(&self) -> bool {
        self.known.reply == Reply::Lost && self.inquiry.compared != Compared::HasRun
    }

    /// Whether the list of every order of the venue is needed for the order.
    fn is_sought(&self, turn: &Turn) -> bool {
        let is_lost = self.known.is_unknown() && self.is_unnamed();
        names_in_the_answer(turn) && (self.holds_the_next() || is_lost)
    }

    /// Whether the venue is asked for the order itself, until it has said what that is.
    fn is_open(&self) -> bool {
        self.known.is_unknown() || self.known.is_watched || self.inquiry.is_wanted()
    }

    fn is_due(&self, turn: &Turn) -> bool {
        let again = self.inquiry.ask_again;
        let is_time = again.is_none_or(|at| at.0 <= turn.mono_ns.0);
        is_time && (self.is_open() || self.is_sought(turn))
    }

    /// Whether the order has no name at a venue that finds it by one of its own ids. A word that it
    /// works without such an id is no reply to the submit: nobody could ask for the order, or
    /// cancel it.
    pub(super) fn lacks_its_name(&self, turn: &Turn) -> bool {
        let lookup = turn.wiring.capabilities.lookup;
        self.is_nameless() && matches!(lookup, OrderLookup::HistoryOnly | OrderLookup::ByHostId)
    }

    /// Whether the report can be about this order. Only another contract or another side says that
    /// it is not.
    pub(super) fn can_be(&self, report: &OrderReport) -> bool {
        let named = report.terms.as_ref();
        named.is_none_or(|named| self.is_for(&named.contract, named.side))
    }

    /// Whether everything that 05 §1a, rule 3, names is the same, and the venue created it after
    /// the submit was written.
    fn is_surely(&self, report: &OrderReport) -> bool {
        let terms = self.known.terms;
        report.terms.as_ref().is_some_and(|named| {
            let is_named = named.contract.holding.is_some() && !report.ids.host_ids.is_empty();
            let written_at = self.known.written_at;
            let is_newer = named
                .placed_ts
                .is_some_and(|placed| placed.0 >= written_at.0);
            let is_same = named.qty.get() == i64::from(terms.qty.get());
            is_named && is_newer && is_same && named.price == Some(terms.price)
        })
    }

    fn is_not_among_them(&mut self, answer: QuestionNo, turn: &mut Turn) -> Result<(), IdError> {
        let is_settled = answer > self.inquiry.too_early;
        if is_settled {
            self.inquiry.compared = Compared::HasRun;
        } else if self.inquiry.compared == Compared::Nothing {
            self.inquiry.compared = Compared::ShowsNone;
        }
        if self.known.is_unknown() {
            self.is_missing(is_settled, turn)
        } else {
            self.not_found(false, turn)
        }
    }

    /// The order takes its name, and goes on from what the venue says about it.
    fn is_found(
        &mut self,
        report: &OrderReport,
        trades: &mut Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        self.learn(&report.ids, trades, turn)?;
        self.answered(report, None, trades, turn)?;
        self.records_its_ids(turn)
    }

    /// A word can say nothing new but an id of the order. A restart has to know that one too
    /// (05 §1a). While the answer to a submit or a change is awaited, the record of that has it.
    pub(super) fn records_its_ids(&mut self, turn: &mut Turn) -> Result<(), IdError> {
        if self.new_ids.is_empty() {
            return Ok(());
        }
        match self.state() {
            OrderState::Acked | OrderState::Partial | OrderState::CancelPending => {
                let state = self.settled_by(false);
                self.acknowledge(self.works(state, turn), self.known.terms, turn)
            }
            _ if self.known.is_unknown() => self.become_unknown(self.known.lost_by, 0, turn),
            _ => Ok(()),
        }
    }

    /// One of the ids that the record of the comparison is about to make known can be this order's.
    /// After this the record says so: the last word about the order is not that nothing was found.
    fn may_be_among_them(&mut self, turn: &mut Turn) -> Result<(), IdError> {
        self.inquiry.is_denied = false;
        if self.known.is_unknown() {
            self.become_unknown(UnknownCause::SubmitUnanswered, 0, turn)?;
        }
        Ok(())
    }

    /// The venue was asked and does not show the order. That alone proves nothing (REQ-A-026). With
    /// `is_proof` it is the word of a lookup that has to know the order, and then the executions
    /// and the positions decide (T-FSM-140).
    pub(super) fn is_missing(&mut self, is_proof: bool, turn: &mut Turn) -> Result<(), IdError> {
        let attempt = match self.known.lost_by {
            UnknownCause::NotFound { attempt } if self.known.is_unknown() => {
                attempt.saturating_add(1)
            }
            _ => NonZeroU32::MIN,
        };
        self.become_unknown(UnknownCause::NotFound { attempt }, 0, turn)?;
        let is_proof = is_proof && turn.wiring.capabilities.knows_ended_orders;
        if is_proof && !self.inquiry.is_denied {
            self.inquiry.history = History::Wanted;
        }
        self.inquiry.is_denied = is_proof;
        Ok(())
    }

    /// Whether the answer to its own question says that the venue never accepted the order.
    pub(super) fn is_denied_by(
        &self,
        report: &OrderReport,
        answer: Option<QuestionNo>,
        turn: &Turn,
    ) -> bool {
        let is_certified = !matches!(
            turn.wiring.capabilities.lookup,
            OrderLookup::HistoryOnly | OrderLookup::ByNothing
        );
        report.status == ReportedStatus::NotAccepted
            && is_certified
            && answer > Some(self.inquiry.too_early)
    }

    /// Takes the order for unknown again after a correction of it: what the correction took back
    /// can work again at the venue, or the trade is void (T-FSM-362).
    pub(super) fn take_end_back(
        &mut self,
        trades: &Trades,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        if self.known.has_ended() {
            let is_less = self.known.rested_on > Some(self.filled_qty());
            let last_trade = self
                .allocation(trades)
                .map(|it| it.series.times.last_trade());
            let has_stopped = last_trade.is_some_and(|last| last.0 <= turn.ts_ns.0);
            if !is_less || has_stopped {
                return Ok(());
            }
            self.become_unknown(UnknownCause::ExecutionsMissing, 0, turn)?;
        }
        if self.known.is_unknown() {
            self.inquiry.corrected(turn);
        }
        Ok(())
    }

    fn allocation<'a>(&self, trades: &'a Trades) -> Option<&'a Allocation> {
        trades.ledger.get(self.known.created.trade_id)
    }

    /// Whether the word can be from before what the venue has said against the order.
    pub(super) fn is_in_doubt(&self, report: &OrderReport, answer: Option<QuestionNo>) -> bool {
        self.known.is_unknown() && !self.inquiry.is_later(report, answer)
    }

    /// Whether the ledger has every execution up to the end that the report names. When its count
    /// does not say so, the history has to: there is none, or it names what a correction took back.
    pub(super) fn adds_up(
        &self,
        report: &OrderReport,
        answer: Option<QuestionNo>,
        trades: &Trades,
    ) -> bool {
        if !self.is_after_the_correction(report, answer) {
            return false;
        }
        match self.count_of(report) {
            Count::Reached => true,
            Count::More => false,
            Count::SaysNothing => {
                let has_all = self.inquiry.is_over && self.inquiry.history == History::Known;
                has_all && !trades.ledger.may_have_unmatched_in(&self.exposure())
            }
        }
    }

    /// Whether the word can no longer be about an end that a correction has taken back.
    fn is_after_the_correction(&self, report: &OrderReport, answer: Option<QuestionNo>) -> bool {
        let is_open = self.known.is_unknown() && self.known.rested_on.is_some();
        !is_open || self.inquiry.is_later(report, answer)
    }

    fn count_of(&self, report: &OrderReport) -> Count {
        let filled = i64::from(self.filled_qty());
        let taken_back = self.known.rested_on.filter(|_| self.known.is_unknown());
        let rested_on = taken_back.map_or(filled, i64::from);
        match report.filled.map(|counted| counted.get()) {
            Some(counted) if counted <= filled => Count::Reached,
            Some(counted) if counted > rested_on => Count::More,
            _ => Count::SaysNothing,
        }
    }

    /// The venue says that the order has ended, and the ledger does not add up to that. The watch
    /// of an order is no state that this changes.
    pub(super) fn lacks_executions(
        &mut self,
        report: &OrderReport,
        answer: Option<QuestionNo>,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let is_later = self.is_after_the_correction(report, answer);
        let is_short = matches!(self.count_of(report), Count::More);
        let cause = if self.state() == OrderState::OffPlatformResolved {
            self.known.lost_by
        } else {
            UnknownCause::ExecutionsMissing
        };
        if !self.known.has_ended() {
            self.become_unknown(cause, self.shown_qty(report), turn)?;
        }
        if self.known.rested_on.is_none() {
            self.inquiry.doubts_what_is_older(report, turn);
        }
        if is_short {
            self.inquiry.want_history();
        } else if is_later && !self.inquiry.is_over {
            // The answer to an earlier question can be from before this end.
            self.inquiry.is_over = true;
            self.inquiry.history = History::Wanted;
        }
        Ok(())
    }

    /// Whether the word can end the watch beside the order: the answer to a question for the order
    /// itself, with its count and an id of the venue, from a lookup that the venue is certified for
    /// (T-FSM-162). Without such an id the watch stands until the contract has expired.
    pub(super) fn is_for_the_watch(
        &self,
        report: &OrderReport,
        answer: Option<QuestionNo>,
        turn: &Turn,
    ) -> bool {
        let is_certified = turn.wiring.capabilities.lookup != OrderLookup::ByNothing;
        // Which of its ids it has to be says `is_whole_end`.
        let has_all = !report.ids.host_ids.is_empty() && report.filled.is_some();
        self.known.is_watched && answer.is_some() && has_all && is_certified
    }

    /// Whether the end that the venue names is that of the whole order (T-FSM-162). It can be that
    /// of one id alone, while the order works under another. As long as a change is open that one
    /// can be unknown, and only the answer to a question for the order settles it (T-FSM-232). Once
    /// a change was refused, an older id than the last can be the one that works. Otherwise an end
    /// without an id is about the order that the venue found.
    pub(super) fn is_whole_end(
        &self,
        report: &OrderReport,
        answer: Option<QuestionNo>,
        turn: &Turn,
    ) -> bool {
        let named = &report.ids.host_ids;
        let names_the_last = self.host_ids().last().is_some_and(|id| named.contains(id));
        // The number that the engine gave stays with the order through a change.
        let is_renamed = turn.wiring.capabilities.lookup != OrderLookup::ByNativeId;
        let is_open = is_renamed && self.sent_change().is_some();
        let has_others =
            self.known.ids_before_refusal.is_some() && self.host_ids().nth(1).is_some();
        if !is_open && !(is_renamed && has_others) {
            return named.is_empty() || names_the_last;
        }
        let names_all = self.host_ids().all(|id| named.contains(id));
        if answer.is_none() {
            return !is_open && names_all;
        }
        // The newest id decides (ADR-0053, point 14). One that came after a change was asked for can
        // be that of the change that was refused, and then the order still works under the newest
        // from before it. So the end has to name that one too, and every later one.
        let before = self.known.ids_before_refusal.unwrap_or(0);
        if has_others && self.host_ids().nth(before).is_some() {
            let mut since = self.host_ids().skip(before.saturating_sub(1));
            return since.all(|id| named.contains(id));
        }
        names_the_last || self.host_ids().next().is_none()
    }

    pub(super) fn release_watch(&mut self, end: OrderEnd, turn: &mut Turn) -> Result<(), IdError> {
        let host_ids = mem::take(&mut self.new_ids);
        let evidence = WatchEvidence::OrderEnded { end, host_ids };
        self.no_more_watch(evidence, turn)
    }

    fn no_more_watch(&mut self, evidence: WatchEvidence, turn: &mut Turn) -> Result<(), IdError> {
        let order_id = self.id();
        let released = LateFillWatchReleased { order_id, evidence };
        self.tell(Event::LateFillWatchReleased(released), turn)?;
        self.let_go(turn)
    }

    /// Ends the order that was never accepted (T-FSM-140), or the watch of one whose contract has
    /// expired (T-FSM-168), once everything that the row names is there. What the broker holds is
    /// asked for from then on. That it was never accepted ends no watch (T-FSM-169).
    fn judge(&mut self, trades: &mut Trades, turn: &mut Turn) -> Result<(), IdError> {
        let is_watched = self.known.is_watched;
        let has_expired = is_watched && self.has_expired(trades, turn);
        let is_denied = self.inquiry.is_denied && !self.known.was_shown && !is_watched;
        if !has_expired && !is_denied {
            self.inquiry.positions = None;
            return Ok(());
        }
        let exposure = self.exposure();
        let asked = &mut self.inquiry.positions;
        let since = *asked.get_or_insert_with(|| trades.ask_positions(&exposure));
        if trades.ledger.may_have_unmatched_in(&exposure) {
            return Ok(());
        }
        if has_expired {
            // A contract that is still held needs the outcome of its expiry too (M1-26).
            let holds_nothing = trades.ledger.held(&exposure).unwrap_or(0) == 0;
            if holds_nothing && trades.shows_what_is_held(&exposure, since) {
                return self.no_more_watch(WatchEvidence::ContractExpired, turn);
            }
        } else if self.inquiry.history == History::Known && trades.agrees(&exposure, since) {
            let order_id = self.id();
            let not_accepted = OrderNotAccepted { order_id };
            self.tell(Event::OrderNotAccepted(not_accepted), turn)?;
            return self.let_go(turn);
        }
        Ok(())
    }

    /// Whether the contract has stopped trading, and the time of the broker for its late reports is
    /// over as well.
    fn has_expired(&self, trades: &Trades, turn: &Turn) -> bool {
        let last_trade = self
            .allocation(trades)
            .map(|it| it.series.times.last_trade());
        let wait = turn.wiring.waits.settlement_report.as_nanos();
        last_trade.is_some_and(|last| {
            let since = i128::from(turn.ts_ns.0) - i128::from(last.0);
            u128::try_from(since).is_ok_and(|since| since >= wait)
        })
    }
}
