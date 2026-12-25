//! What the broker says it holds of a contract, against what the trades hold of it together (09
//! §5).
//!
//! Only the answer to a question counts, and only for a contract in which nothing was booked since
//! the question left: an older answer neither closes a trade nor says that the two differ.

use super::super::Turn;
use super::super::ledger::Ledger;
use intellect_core::contract::ExposureKey;
use intellect_core::event::{Event, ReconcileMismatch, ReconcileResolved};
use intellect_core::id::IdError;
use intellect_core::num::Qty;
use intellect_core::trading_types::{PositionReport, VenueQuery};
use std::collections::VecDeque;

/// A count of what makes the answers before it worthless. It has nothing to do with a clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Moment(u64);

#[derive(Debug, Default)]
#[cfg_attr(test, derive(Clone))]
pub(super) struct Positions {
    now: Moment,
    /// When each question left that has no answer yet, the oldest first. An answer does not name
    /// its question. When one is lost, the next one is taken for it, so an answer can count as
    /// older than it is and never as newer.
    asked: VecDeque<Moment>,
    /// When the connection was last lost or made. What the broker has said before that is not
    /// fresh: an execution can have been reported while nobody listened.
    connection: Moment,
    is_lost: bool,
    known: Vec<Position>,
}

#[derive(Debug)]
#[cfg_attr(test, derive(Clone))]
struct Position {
    exposure: ExposureKey,
    /// When an execution last changed what is held.
    moved: Moment,
    answer: Option<Answer>,
    /// When the first of the last answers in a row came that did not name the contract.
    left_out: Option<Moment>,
    /// The contract has expired, and what the broker said of its end does not fit or did not come
    /// in time. No answer about what is held can settle that.
    unsettled: Option<Unsettled>,
    /// The broker and the trades differ (REQ-ACC-007), as the last record says it.
    mismatch: Option<ReconcileMismatch>,
}

/// What the broker has said of the ends in a contract together, if it said anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Unsettled(pub(super) Option<Qty>);

#[derive(Clone, Copy, Debug)]
struct Answer {
    asked: Moment,
    /// `None` when it was the second one in a row that left the contract out.
    qty: Option<Qty>,
}

/// Whether the broker's word is that it holds so many. A contract that it leaves out is not one
/// that it holds zero of, but where the ledger holds none, twice in a row means just that (09 §5).
fn is_word_of(broker_qty: Option<Qty>, held: Qty) -> bool {
    broker_qty.unwrap_or(Qty::new(0)) == held
}

impl Positions {
    /// Something has happened, and only what is asked from now on knows of it.
    pub(super) const fn begin(&mut self) -> Moment {
        self.now.0 += 1;
        self.now
    }

    /// An execution has changed what is held.
    pub(super) fn moved(&mut self, exposure: &ExposureKey) {
        let moved = self.begin();
        if let Some(position) = self.find(exposure) {
            position.moved = moved;
            position.left_out = None;
            return;
        }
        self.known.push(Position {
            exposure: exposure.clone(),
            moved,
            answer: None,
            left_out: None,
            unsettled: None,
            mismatch: None,
        });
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

    /// The connection is lost or made. A question that left over another one gets no answer any
    /// more, and none leaves while there is none.
    pub(super) fn connection(&mut self, is_lost: bool) {
        self.is_lost = is_lost;
        self.asked.clear();
        self.connection = self.begin();
        for position in &mut self.known {
            position.left_out = None;
        }
    }

    fn find(&mut self, exposure: &ExposureKey) -> Option<&mut Position> {
        self.known.iter_mut().find(|it| it.exposure == *exposure)
    }

    /// The answer about a contract that counts, when it was asked for at `since` or later.
    fn answer(&self, exposure: &ExposureKey, since: Moment) -> Option<Answer> {
        let position = self.known.iter().find(|it| it.exposure == *exposure)?;
        let since = since.max(position.moved).max(self.connection);
        position.answer.filter(|answer| answer.asked >= since)
    }

    /// Whether the broker has said since then that it holds what the trades hold.
    pub(super) fn agrees(&self, exposure: &ExposureKey, since: Moment, ledger: &Ledger) -> bool {
        let answer = self.answer(exposure, since);
        let both = answer.zip(ledger.held(exposure));
        both.is_some_and(|(answer, held)| is_word_of(answer.qty, Qty::new(held)))
    }

    /// Takes the answer to the oldest question.
    pub(super) fn answered(
        &mut self,
        positions: &[PositionReport],
        ledger: &Ledger,
        turn: &mut Turn,
    ) -> Result<(), IdError> {
        let Some(asked) = self.asked.pop_front() else {
            return Ok(());
        };
        let came = self.begin();
        for position in self.known.iter_mut().filter(|it| asked >= it.moved) {
            let is_it = |it: &&PositionReport| {
                it.contract.holding.as_ref() == Some(&position.exposure.holding)
            };
            let qty = positions.iter().find(is_it).map(|it| it.qty);
            if qty.is_some() {
                position.left_out = None;
            } else if asked < *position.left_out.get_or_insert(came) {
                // One answer without the contract is a reason to ask again, after it has come.
                continue;
            }
            position.answer = Some(Answer { asked, qty });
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

    /// Asks for the positions, unless a question that is new enough waits for its answer already.
    /// The answer is for every contract.
    pub(super) fn ask(&mut self, since: impl IntoIterator<Item = Moment>, turn: &mut Turn) {
        let differs = self.known.iter().filter(|it| it.mismatch.is_some());
        let differs = differs.filter_map(|it| self.lacks(&it.exposure, it.moved));
        let needed = since.into_iter().chain(differs).max();
        let newest = self.asked.back();
        let is_new = |needed| newest.is_none_or(|asked| *asked < needed);
        if !self.is_lost && needed.is_some_and(is_new) {
            self.asked.push_back(self.now);
            let query = VenueQuery::Positions(turn.account.clone());
            turn.step.queries.push(query);
        }
    }

    /// Since when an answer about a contract is needed that has none.
    pub(super) fn lacks(&self, exposure: &ExposureKey, since: Moment) -> Option<Moment> {
        let position = self.known.iter().find(|it| it.exposure == *exposure)?;
        let has_none = self.answer(exposure, since).is_none();
        // Every question that waits is newer than the connection.
        let since = since.max(position.moved);
        has_none.then_some(position.left_out.map_or(since, |came| came.max(since)))
    }
}

impl Position {
    /// Records that the broker and the trades differ, or that they agree again (T-FSM-016). Only an
    /// answer that was asked for after the last execution shows that they agree.
    fn compare(&mut self, ledger: &Ledger, turn: &mut Turn) -> Result<(), IdError> {
        let Some(now) = self.difference(ledger) else {
            return Ok(());
        };
        let is_fresh = self.answer.is_some_and(|it| it.asked >= self.moved);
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

    /// What the last word of the broker and the trades differ in, if they do. A trade that has
    /// ended holds nothing, so a contract with no other trade is not compared: `None`.
    fn difference(&self, ledger: &Ledger) -> Option<Option<ReconcileMismatch>> {
        let answer = self.answer.map(|answer| answer.qty);
        let broker_qty = self.unsettled.map(|Unsettled(ended)| ended).or(answer)?;
        let held = Qty::new(ledger.held(&self.exposure)?);
        let agrees = self.unsettled.is_none() && is_word_of(broker_qty, held);
        Some((!agrees).then(|| ReconcileMismatch {
            exposure: self.exposure.clone(),
            broker_qty,
            ledger_qty: held,
            allocated_qty: held,
        }))
    }
}
