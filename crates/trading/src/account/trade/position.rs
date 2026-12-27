//! What the broker says it holds of a contract, against what the trades hold of it together (09
//! §5).
//!
//! Only the answer to a question counts, and only for a contract in which nothing was booked since
//! the question left: an older answer neither closes a trade nor says that the two differ. So each
//! moment here is the number of the last question before it. An answer shows what was true after
//! that moment when its own number is higher, in whatever order the answers come.

use super::super::Turn;
use super::super::ledger::Ledger;
use intellect_core::contract::ExposureKey;
use intellect_core::event::{Event, ReconcileMismatch, ReconcileResolved};
use intellect_core::id::IdError;
use intellect_core::num::Qty;
use intellect_core::trading_types::{PositionReport, QuestionNo, VenueQuery};

#[derive(Debug, Default)]
#[cfg_attr(test, derive(Clone, PartialEq))]
pub(in crate::account) struct Positions {
    /// The last question.
    asked: QuestionNo,
    /// When the connection was last lost or made. What the broker has said before that is not
    /// fresh: an execution can have been reported while nobody listened.
    connection: QuestionNo,
    is_lost: bool,
    known: Vec<Position>,
}

#[derive(Debug)]
#[cfg_attr(test, derive(Clone, PartialEq))]
struct Position {
    exposure: ExposureKey,
    /// When an execution last changed what is held.
    moved: QuestionNo,
    /// Since when an order needs an answer that has not come.
    wanted: Option<QuestionNo>,
    answer: Option<Answer>,
    /// When the first of the last answers in a row came that did not name the contract.
    left_out: Option<QuestionNo>,
    /// The contract has expired, and what the broker said of its end does not fit or did not come
    /// in time. No answer about what is held can settle that.
    unsettled: Option<Unsettled>,
    /// The broker and the trades differ (REQ-ACC-007), as the last record says it.
    mismatch: Option<ReconcileMismatch>,
    /// What was sold since the last answer that counts, and before which question it was reported.
    sales: Vec<(QuestionNo, Sale)>,
    limit: Option<Limit>,
}

/// So many of one execution of the venue.
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(PartialEq))]
struct Sale {
    native_exec_id: String,
    qty: i64,
}

/// A position of the broker that was below the long. No more than that is sold until the broker
/// says it anew (13 §1): the executions do not say what it holds already. So a sale of after that
/// is taken off, and nothing that is bought is ever added, whatever a clock says about it.
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub(in crate::account) struct Limit {
    named: i64,
    /// What was sold and may not be in it.
    sales: Vec<Sale>,
}

impl Limit {
    /// What may still be sold.
    pub(in crate::account) fn left(&self) -> i64 {
        let sold: i64 = self.sales.iter().map(|it| it.qty).sum();
        (self.named - sold).max(0)
    }
}

/// What the broker has said of the ends in a contract together, if it said anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Unsettled(pub(super) Option<Qty>);

#[derive(Clone, Copy, Debug)]
#[cfg_attr(test, derive(PartialEq))]
struct Answer {
    to: QuestionNo,
    /// `None` when it was the second one in a row that left the contract out.
    qty: Option<Qty>,
}

/// Whether the broker's word is that it holds so many. A contract that it leaves out is not one
/// that it holds zero of, but where the ledger holds none, twice in a row means just that (09 §5).
fn is_word_of(broker_qty: Option<Qty>, held: Qty) -> bool {
    broker_qty.unwrap_or(Qty::new(0)) == held
}

impl Positions {
    /// The moment of now. Only an answer to a later question knows what has happened by now.
    pub(super) const fn now(&self) -> QuestionNo {
        self.asked
    }

    /// An execution has changed what is held.
    pub(super) fn moved(&mut self, exposure: &ExposureKey) {
        let moved = self.now();
        self.know(exposure);
        if let Some(position) = self.find(exposure) {
            position.moved = moved;
            position.left_out = None;
        }
    }

    /// An execution of the venue has changed the long by so much: plus is more. A correction can
    /// give back what it had taken.
    pub(super) fn executed(&mut self, exposure: &ExposureKey, native_exec_id: &str, by: i64) {
        self.moved(exposure);
        let at = self.now();
        let Some(position) = self.find(exposure) else {
            return;
        };
        let sales = position.sales.iter_mut().map(|(_, sale)| sale);
        let limited = position.limit.iter_mut().flat_map(|it| &mut it.sales);
        if by > 0 {
            for sale in sales.chain(limited) {
                if sale.native_exec_id == native_exec_id {
                    sale.qty = (sale.qty - by).max(0);
                }
            }
        } else if by < 0 {
            let native_exec_id = native_exec_id.to_owned();
            let qty = by.saturating_neg();
            let sale = Sale {
                native_exec_id,
                qty,
            };
            position.sales.push((at, sale.clone()));
            if let Some(limit) = &mut position.limit {
                limit.sales.push(sale);
            }
        }
    }

    /// What limits the sells in a contract beside the executions.
    pub(in crate::account) fn limit(&self, exposure: &ExposureKey) -> Option<&Limit> {
        let position = self.known.iter().find(|it| it.exposure == *exposure)?;
        position.limit.as_ref()
    }

    /// The venue has sent what it holds without being asked. Nobody knows what it had seen when
    /// that left. So it can limit the sells, and the answer to a question decides.
    pub(super) fn sent(&mut self, positions: &[PositionReport], ledger: &Ledger) {
        let now = self.now();
        for position in &mut self.known {
            if let Some(qty) = position.named_in(positions)
                && position.is_limited(qty.get(), Vec::new(), ledger)
            {
                position.wanted = Some(now);
            }
        }
    }

    /// Wants an answer about a contract, also about one in which nothing was ever booked.
    pub(super) fn want(&mut self, exposure: &ExposureKey) -> QuestionNo {
        let since = self.now();
        self.know(exposure);
        if let Some(position) = self.find(exposure) {
            position.wanted = Some(since);
        }
        since
    }

    /// Takes over from a record whether the broker and the trades differ.
    pub(super) fn recorded(&mut self, exposure: &ExposureKey, mismatch: Option<ReconcileMismatch>) {
        self.know(exposure);
        if let Some(position) = self.find(exposure) {
            position.mismatch = mismatch;
        }
    }

    /// The contracts that the answers are compared in, and which of them differ.
    #[cfg(test)]
    pub(super) fn by_the_records(&self, ledger: &Ledger) -> Self {
        let mut compared = Self::default();
        let known = self.known.iter();
        let mut known: Vec<_> = known
            .filter(|it| it.mismatch.is_some() || ledger.held(&it.exposure).is_some())
            .collect();
        known.sort_by_key(|it| format!("{:?}", it.exposure));
        for position in known {
            compared.recorded(&position.exposure, position.mismatch.clone());
        }
        compared
    }

    fn know(&mut self, exposure: &ExposureKey) {
        if self.find(exposure).is_none() {
            self.known.push(Position {
                exposure: exposure.clone(),
                moved: QuestionNo::default(),
                wanted: None,
                answer: None,
                left_out: None,
                unsettled: None,
                mismatch: None,
                sales: Vec::new(),
                limit: None,
            });
        }
    }

    /// Says whether the end of a contract is open although it should not be. When that is over, the
    /// next answer of the broker decides whether the two agree again.
    pub(super) fn expired(
        &mut self,
        exposure: &ExposureKey,
        unsettled: Option<Unsettled>,
        ledger: &Ledger,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let Some(position) = self.find(exposure) else {
            return Ok(());
        };
        position.unsettled = unsettled;
        if unsettled.is_some() {
            position.compare(ledger, turn)?;
        }
        Ok(())
    }

    /// The connection is lost or made. No question leaves while there is none.
    pub(super) fn connection(&mut self, is_lost: bool) {
        self.is_lost = is_lost;
        self.connection = self.now();
        for position in &mut self.known {
            position.left_out = None;
        }
    }

    fn find(&mut self, exposure: &ExposureKey) -> Option<&mut Position> {
        self.known.iter_mut().find(|it| it.exposure == *exposure)
    }

    /// The answer about a contract that counts, when it was asked for after `since`.
    fn answer(&self, exposure: &ExposureKey, since: QuestionNo) -> Option<Answer> {
        let position = self.known.iter().find(|it| it.exposure == *exposure)?;
        let since = since.max(position.moved).max(self.connection);
        position.answer.filter(|answer| answer.to > since)
    }

    /// What the broker holds, asked after the last execution. One that has left the contract out
    /// twice in a row holds none for a sell: too few is the safe side here.
    pub(super) fn broker_long(&self, exposure: &ExposureKey) -> Option<i64> {
        let answer = self.answer(exposure, QuestionNo::default())?;
        Some(answer.qty.map_or(0, Qty::get))
    }

    pub(super) const fn is_cut_off(&self) -> bool {
        self.is_lost
    }

    /// Whether the broker has said since then that it holds what the trades hold.
    pub(super) fn agrees(
        &self,
        exposure: &ExposureKey,
        since: QuestionNo,
        ledger: &Ledger,
    ) -> bool {
        let held = Qty::new(ledger.held(exposure).unwrap_or(0));
        let answer = self.answer(exposure, since);
        answer.is_some_and(|answer| is_word_of(answer.qty, held))
    }

    /// Whether the broker has named the contract since then.
    pub(super) fn names_it(&self, exposure: &ExposureKey, since: QuestionNo) -> bool {
        let answer = self.answer(exposure, since);
        answer.is_some_and(|answer| answer.qty.is_some())
    }

    /// Takes the answer to a question. What it says of a contract counts when nothing was booked
    /// there since the question left, and no answer to that or to a later question has come.
    pub(super) fn answered(
        &mut self,
        to: QuestionNo,
        positions: &[PositionReport],
        ledger: &Ledger,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        for held in positions.iter().filter(|it| it.qty != Qty::new(0)) {
            if let Some(holding) = held.contract.holding.clone() {
                let account = turn.account.clone();
                self.know(&ExposureKey { account, holding });
            }
        }
        let came = self.now();
        for position in &mut self.known {
            let before = position.answer.map(|answer| answer.to);
            let qty = position.named_in(positions);
            if Some(to) <= before.max(Some(position.moved)) {
                // It can make a limit narrower, and never begins or ends one.
                if let Some(qty) = qty.filter(|_| position.limit.is_some()) {
                    let sales = position.sales.iter().filter(|(at, _)| to <= *at);
                    let sales = sales.map(|(_, sale)| sale.clone()).collect();
                    position.is_limited(qty.get(), sales, ledger);
                }
                continue;
            }
            if qty.is_some() {
                position.left_out = None;
                position.sales.clear();
                position.limit = None;
            } else if to <= *position.left_out.get_or_insert(came) {
                // One answer without the contract is a reason to ask again, after it has come.
                continue;
            }
            position.answer = Some(Answer { to, qty });
            position.wanted = position.wanted.filter(|since| to <= *since);
            // One that has left the contract out twice in a row holds none for a sell: too few is
            // the safe side here.
            position.is_limited(qty.map_or(0, Qty::get), Vec::new(), ledger);
            position.compare(ledger, turn)?;
        }
        Ok(())
    }

    /// Says that a contract differs from the last word of the broker, although that is older.
    pub(super) fn reopened(
        &mut self,
        exposure: &ExposureKey,
        ledger: &Ledger,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        match self.find(exposure) {
            Some(position) => position.compare(ledger, turn),
            None => Ok(()),
        }
    }

    /// Asks for the positions, unless a question that is new enough has left already. The answer is
    /// for every contract.
    pub(super) fn ask(&mut self, since: impl IntoIterator<Item = QuestionNo>, turn: &mut Turn) {
        let own = self.known.iter().filter_map(|it| {
            let differs = it.mismatch.is_some() || it.limit.is_some();
            let differs = differs.then_some(it.moved);
            self.lacks(&it.exposure, it.wanted.max(differs)?)
        });
        let needed = since.into_iter().chain(own).max();
        if !self.is_lost && needed.is_some_and(|since| self.asked <= since) {
            self.asked = turn.ask(|no, account| VenueQuery::Positions { no, account });
        }
    }

    /// Whether the broker and the trades differ in any contract.
    pub(in crate::account) fn differ(&self) -> bool {
        self.known.iter().any(|it| it.mismatch.is_some())
    }

    /// What the broker and the trades differ in, as the last record says it.
    pub(in crate::account) fn differ_in(
        &self,
        exposure: &ExposureKey,
    ) -> Option<&ReconcileMismatch> {
        let position = self.known.iter().find(|it| it.exposure == *exposure)?;
        position.mismatch.as_ref()
    }

    /// Asks once more, whatever was asked before: an answer can be lost.
    pub(in crate::account) fn ask_anew(&mut self, turn: &mut Turn) {
        self.asked = turn.ask(|no, account| VenueQuery::Positions { no, account });
    }

    /// Whether the broker has named the contract since the connection was made, also when something
    /// was booked there after that.
    pub(in crate::account) fn is_named(&self, exposure: &ExposureKey) -> bool {
        let position = self.known.iter().find(|it| it.exposure == *exposure);
        let answer = position.and_then(|it| it.answer);
        answer.is_some_and(|answer| answer.to > self.connection)
    }

    /// Since when an answer about a contract is needed that has none.
    pub(super) fn lacks(&self, exposure: &ExposureKey, since: QuestionNo) -> Option<QuestionNo> {
        let position = self.known.iter().find(|it| it.exposure == *exposure)?;
        let has_none = self.answer(exposure, since).is_none();
        let since = since.max(position.moved).max(self.connection);
        has_none.then_some(position.left_out.map_or(since, |came| came.max(since)))
    }
}

impl Position {
    /// How many the broker names of the contract.
    fn named_in(&self, positions: &[PositionReport]) -> Option<Qty> {
        let is_it =
            |it: &&PositionReport| it.contract.holding.as_ref() == Some(&self.exposure.holding);
        positions.iter().find(is_it).map(|it| it.qty)
    }

    /// Lets this position of the broker limit the sells when it leaves less than the long and than
    /// the limit of now. Gives whether it does.
    fn is_limited(&mut self, named: i64, sales: Vec<Sale>, ledger: &Ledger) -> bool {
        let new = Limit { named, sales };
        let long = ledger.long(&self.exposure);
        let most = self.limit.as_ref().map_or(long, Limit::left);
        let is_less = new.left() < most;
        if is_less {
            self.limit = Some(new);
        }
        is_less
    }

    /// Records that the broker and the trades differ, or that they agree again (T-FSM-016). Only an
    /// answer that was asked for after the last execution shows that they agree.
    fn compare(&mut self, ledger: &Ledger, turn: &mut Turn) -> Result<(), IdError> {
        let Some(now) = self.difference(ledger) else {
            return Ok(());
        };
        let is_fresh = self.answer.is_some_and(|it| it.to > self.moved);
        if now == self.mismatch || now.is_none() && !is_fresh {
            return Ok(());
        }
        self.mismatch.clone_from(&now);
        let exposure = self.exposure.clone();
        let agrees = || Event::ReconcileResolved(ReconcileResolved { exposure });
        let event = now.map_or_else(agrees, Event::ReconcileMismatch);
        turn.record(None, event)?;
        Ok(())
    }

    /// What the last word of the broker and the trades differ in, if they do. Without a trade that
    /// goes on the trades hold none, and what the broker names there is never imported (09 §6).
    /// `None`: the broker has said nothing yet, or nothing since the last of them has ended.
    fn difference(&self, ledger: &Ledger) -> Option<Option<ReconcileMismatch>> {
        let held = ledger.held(&self.exposure);
        let answer = self
            .answer
            .filter(|it| held.is_some() || it.to > self.moved);
        let answer = answer.map(|answer| answer.qty);
        let said = self.unsettled.map(|Unsettled(ended)| ended).or(answer);
        let held = Qty::new(ledger.allocated(&self.exposure));
        let long = Qty::new(ledger.long(&self.exposure));
        // With a sale of no trade they differ whatever the broker says it holds (13 §1).
        let broker_qty = said.or((long != held).then_some(None))?;
        let agrees = self.unsettled.is_none() && long == held && is_word_of(broker_qty, held);
        Some((!agrees).then(|| ReconcileMismatch {
            exposure: self.exposure.clone(),
            broker_qty,
            ledger_qty: long,
            allocated_qty: held,
        }))
    }
}
