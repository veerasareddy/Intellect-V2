//! What the account has to hear after a start and after each return of its venue (08 §Venue
//! connection, "The first list after a start or a reconnect").
//!
//! Nobody knows what the owner did at the broker in between. The list of all orders says what still
//! rests there, only the position says what was sold, and the executions say how. Until they are
//! here a new sell waits. After that the positions are asked for again and again (09 §6).

use super::orders::{Order, Orders};
use super::trade::Trades;
use super::{Account, Turn};
use intellect_core::contract::{AllocationId, ExposureKey};
use intellect_core::event::Event;
use intellect_core::id::{OrderId, TradeId};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::time::{MonoNs, TsNs};
use intellect_core::trading_types::{
    OrderReport, QuestionNo, ReportedStatus, VenueCommand, VenueQuery,
};
use std::collections::BTreeMap;

const DAY_NS: i64 = 86_400_000_000_000;

const NO_POSITION: &str = "it has not said yet what you hold";
const NO_LIST: &str = "it has not listed your open orders yet";

/// Nothing is held for longer than a day.
const fn a_day_before(time: TsNs) -> TsNs {
    TsNs(time.0.saturating_sub(DAY_NS))
}

fn because(exposure: &ExposureKey, cause: String) -> Reason {
    let contract = exposure.holding.to_string();
    let evidence = [("contract", contract), ("cause", cause)];
    let evidence = evidence.map(|(name, text)| (name, EvidenceValue::Text(text)));
    Reason::new(ReasonCode::ExposureReconciling, evidence)
}

/// The reason of a contract with an order that was imported (13 §1).
pub(super) fn imported(exposure: &ExposureKey) -> Reason {
    let cause = "an order there has the mark of Intellect, and Intellect had no record of it";
    because(exposure, cause.to_owned())
}

#[derive(Debug, Default)]
#[cfg_attr(test, derive(Clone, PartialEq))]
pub(super) struct Sync {
    is_connected: bool,
    lacks: Lacks,
    /// What was held at the return and the broker has not named since.
    unnamed: Vec<ExposureKey>,
    /// When the venue came back last.
    since: Option<TsNs>,
    /// Where nobody has answered for every execution from, before the first loss after which none
    /// were answered.
    missed_from: Option<TsNs>,
    /// When the last question for every execution was asked that has its answer.
    answered_to: Option<TsNs>,
    /// When the list was first asked for, while none has come since. A further return does not
    /// start this time anew.
    list_asked: Option<MonoNs>,
    /// When the next questions may leave. `None` is at once.
    again: Option<MonoNs>,
    /// The last question before a contract was seen to differ, while no executions have come that
    /// were asked for after it.
    differs: Option<QuestionNo>,
    /// The questions for every execution since then that nobody has answered, and when each was
    /// asked. The answer about one order says nothing about the others.
    whole: Vec<(QuestionNo, TsNs)>,
    /// The orders that the venue has shown working in an answer since the return. The end of any
    /// other one can be older than the return, and the owner can have sold its contracts.
    shown: BTreeMap<OrderId, Shown>,
    /// What the sells of each trade had left that have ended since the return. One that takes their
    /// place does not wait.
    freed: BTreeMap<TradeId, u32>,
    /// Where a record from before the start says something else than what follows from the
    /// executions. `None`: nobody can say in which contract. Only a start finds it, and it stands.
    pub(super) in_doubt: Vec<Option<ExposureKey>>,
    /// A test of something else has no venue that answers.
    #[cfg(test)]
    pub(super) is_left_out: bool,
}

/// The smallest quantity and the most filled that the venue has shown of an order since then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shown {
    qty: i64,
    filled: i64,
}

/// What nobody has answered since the start or the last return.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Lacks {
    list: bool,
    positions: bool,
    executions: bool,
}

/// What the venue has answered in full.
#[derive(Clone, Copy, Debug)]
pub(super) enum Heard {
    List,
    Positions,
    /// The question that it answers.
    Executions(QuestionNo),
}

impl Sync {
    /// Takes over that this answer to a question of now has come.
    pub(super) fn hears(&mut self, what: Heard) {
        match what {
            Heard::List => {
                self.lacks.list = false;
                self.list_asked = None;
            }
            Heard::Positions => self.lacks.positions = false,
            Heard::Executions(to) => {
                let asked = self.whole.iter().find(|(no, _)| *no == to);
                if let Some((_, asked)) = asked.copied() {
                    self.answered_to = Some(asked);
                    self.whole.retain(|(no, _)| *no > to);
                    self.lacks.executions = false;
                    self.differs = self.differs.filter(|since| to <= *since);
                }
            }
        }
    }

    /// Takes over a word about an order. `is_answer`: to a question since the return.
    pub(super) fn hears_of(&mut self, order_id: OrderId, report: &OrderReport, is_answer: bool) {
        let qty = report.terms.as_ref().map(|terms| terms.qty.get());
        let filled = report.filled.map(|filled| filled.get());
        if let Some(shown) = self.shown.get_mut(&order_id) {
            shown.qty = qty.map_or(shown.qty, |qty| shown.qty.min(qty));
            shown.filled = filled.map_or(shown.filled, |filled| shown.filled.max(filled));
        } else if is_answer
            && report.status == ReportedStatus::Working
            && let Some((qty, filled)) = qty.zip(filled)
        {
            self.shown.insert(order_id, Shown { qty, filled });
        }
    }

    /// Whether the venue has shown this order since it was back. One that was made after that it has
    /// from this connection.
    pub(super) fn has_named(&self, order: &Order) -> bool {
        let is_newer = self
            .since
            .is_none_or(|since| since.0 < order.created_at().0);
        is_newer || self.shown.contains_key(&order.created().order_id)
    }

    /// What such an order had left when it ended, by the venue and by the engine. Nothing when it
    /// was not shown working.
    fn left_at_its_end(&self, order: &Order) -> u32 {
        let filled = i64::from(order.filled_qty());
        let left = |it: &Shown| it.qty - it.filled.max(filled);
        let left = self.shown.get(&order.created().order_id).map_or(0, left);
        let counted = order.terms().qty.get().saturating_sub(order.filled_qty());
        u32::try_from(left).unwrap_or(0).min(counted)
    }

    /// Whether everything has come that was asked for at the return.
    pub(super) const fn has_all(&self) -> bool {
        let lacks = self.lacks;
        !(lacks.list || lacks.positions || lacks.executions) && self.unnamed.is_empty()
    }

    fn doubts(&self, exposure: &ExposureKey) -> bool {
        let mut in_doubt = self.in_doubt.iter();
        in_doubt.any(|it| it.as_ref().is_none_or(|it| it == exposure))
    }

    #[cfg(not(test))]
    const fn is_left_out(&self) -> bool {
        false
    }

    #[cfg(test)]
    const fn is_left_out(&self) -> bool {
        self.is_left_out
    }
}

impl Account {
    /// Whether the list, the positions and the executions have come since the venue was back, so
    /// that everything is compared (T-FSM-080, T-FSM-368). A contract in which the two differ does
    /// not hold this up.
    pub fn is_synced(&self) -> bool {
        self.trades.sync.has_all()
    }

    /// Whether the broker and the trades differ in any contract.
    pub fn has_differences(&self) -> bool {
        self.trades.positions.differ()
    }

    /// The contracts whose records from before the start contradict each other, once each. `None`:
    /// nobody can say which, and then nothing new is bought in any.
    pub fn in_doubt(&self) -> &[Option<ExposureKey>] {
        &self.trades.sync.in_doubt
    }
}

impl Trades {
    /// The engine has started, or the connection is lost or made. What the venue said before that
    /// proves nothing any more.
    pub(super) fn returns(&mut self, is_connected: bool, turn: &Turn) {
        if self.sync.is_left_out() {
            return;
        }
        // Also one with nothing in it yet: its entry can have filled in between.
        let open = self.ledger.all().filter(|share| !share.is_over());
        let mut unnamed: Vec<ExposureKey> = Vec::new();
        for share in open {
            if !unnamed.contains(&share.id.exposure) {
                unnamed.push(share.id.exposure.clone());
            }
        }
        if is_connected {
            for exposure in &unnamed {
                self.ask_positions(exposure);
            }
        }
        // One that comes by itself later is no proof that the ones between have come. After a start
        // nobody knows whether the last one was such a one, however long the engine was away.
        if !self.sync.lacks.executions {
            let last = self.unanswered_from();
            let is_start = self.sync.since.is_none();
            let covered = |last| if is_start { a_day_before(last) } else { last };
            self.sync.missed_from = last.map(covered);
        }
        let sync = &mut self.sync;
        sync.is_connected = is_connected;
        sync.lacks = Lacks {
            list: true,
            positions: true,
            executions: true,
        };
        sync.unnamed = unnamed;
        sync.since = Some(turn.ts_ns);
        sync.again = None;
        sync.whole.clear();
        sync.shown.clear();
        sync.freed.clear();
    }

    /// Why nothing new may be bought on this contract: the broker and the trades differ there, money
    /// is missing (16 §7), or its records contradict each other (10 §4). It holds up no other
    /// contract, and no sell.
    pub(super) fn reconciling(&self, exposure: &ExposureKey) -> Option<Reason> {
        let cause = if let Some(it) = self.positions.differ_in(exposure) {
            let broker = it.broker_qty.map_or("—".to_owned(), |qty| qty.to_string());
            let ledger = it.ledger_qty;
            format!("the broker names {broker} contracts, and the executions make {ledger}")
        } else if self.ledger.lacks_money(exposure) {
            "an execution there has a price that cannot be booked".to_owned()
        } else if self.sync.doubts(exposure) {
            "the records of Intellect about it do not follow from its executions".to_owned()
        } else {
            return None;
        };
        Some(because(exposure, cause))
    }

    /// What a new sell that protects this contract still has to hear, in the words of its reason.
    pub(super) fn protection_waits(&self, exposure: &ExposureKey) -> Option<&'static str> {
        if self.lacks_the_position(exposure) {
            Some(NO_POSITION)
        } else {
            self.sync.lacks.list.then_some(NO_LIST)
        }
    }

    /// What an exit of this trade still has to hear, in the words of its reason. It waits for the
    /// position in every case, and for the list only for the time that an answer of the venue may
    /// take. A flatten that the owner has confirmed waits for neither (13 §5c, point 9).
    pub(super) fn exit_waits(&self, share: &AllocationId, turn: &Turn) -> Option<&'static str> {
        let exit = self.exits.get(&share.trade_id);
        if exit.is_some_and(|exit| exit.is_confirmed) {
            return None;
        }
        if self.lacks_the_position(&share.exposure) {
            return Some(NO_POSITION);
        }
        let wait = turn.wiring.waits.ack_timeout.as_nanos();
        let is_over = |asked: MonoNs| {
            let waited = turn.mono_ns.0.saturating_sub(asked.0);
            u128::try_from(waited).is_ok_and(|waited| waited >= wait)
        };
        let has_time = !self.sync.list_asked.is_some_and(is_over);
        (self.sync.lacks.list && has_time).then_some(NO_LIST)
    }

    /// Whether the venue has not listed its open orders since it was back.
    pub(super) const fn lacks_the_list(&self) -> bool {
        self.sync.lacks.list
    }

    /// Whether it is the position that an exit still has to hear, and not first the connection.
    pub(super) fn exit_lacks_the_position(&self, share: &AllocationId) -> bool {
        let exit = self.exits.get(&share.trade_id);
        !self.is_cut_off()
            && !exit.is_some_and(|exit| exit.is_confirmed)
            && self.lacks_the_position(&share.exposure)
    }

    /// Whether the broker still has to name this position since a start or a return.
    pub(super) fn lacks_the_position(&self, exposure: &ExposureKey) -> bool {
        self.sync.lacks.positions || self.sync.unnamed.contains(exposure)
    }

    /// How many contracts a new sell of this trade may have while it would wait.
    pub(super) fn freed(&self, trade_id: TradeId) -> u32 {
        let chain = self.chain(trade_id).iter();
        chain.filter_map(|it| self.sync.freed.get(it)).sum()
    }

    /// Whether the venue came back after this moment. What was decided before that waits with
    /// everything else.
    pub(super) fn is_before_the_return(&self, created_at: TsNs) -> bool {
        let since = self.sync.since;
        since.is_some_and(|since| created_at.0 <= since.0)
    }

    /// What has ended in this step had so much left, and what was created takes its place. `from`:
    /// the records before that are counted.
    pub(super) fn count_what_ends(&mut self, from: usize, orders: &Orders, turn: &Turn) {
        if self.sync.has_all() {
            return;
        }
        for record in turn.step.records.iter().skip(from) {
            let (order_id, is_new) = match &record.event {
                Event::OrderCancelled(it) => (it.order_id, false),
                Event::OrderExpired(it) => (it.order_id, false),
                Event::OrderRejected(it) => (it.order_id, false),
                Event::OrderNotSent(it) => (it.order_id, false),
                Event::OrderCreated(it) => (it.order_id, true),
                _ => continue,
            };
            let Some(order) = orders.sells().find(|it| it.created().order_id == order_id) else {
                continue;
            };
            let qty = order.terms().qty.get();
            let left = if !matches!(record.event, Event::OrderNotSent(_)) {
                self.sync.left_at_its_end(order)
            } else if self.is_before_the_return(order.created_at()) {
                // One that never left and is from before the return has taken nothing from here.
                0
            } else {
                qty
            };
            let freed = &mut self.sync.freed;
            let freed = freed.entry(order.created().trade_id).or_default();
            *freed = if is_new {
                freed.saturating_sub(qty)
            } else {
                freed.saturating_add(left)
            };
        }
    }

    /// The last execution, or the last question for all of them that has its answer when that is
    /// older: one that came by itself since can have come ahead of others.
    fn unanswered_from(&self) -> Option<TsNs> {
        let last = self.ledger.last_execution();
        last.map(|last| TsNs(last.0.min(self.sync.answered_to.unwrap_or(last).0)))
    }

    /// Asks for what is missing, the list first. A list that leaves together with a submit could
    /// miss it, so then all of it waits for the next step.
    pub(super) fn ask_the_venue(&mut self, orders: &mut Orders, turn: &mut Turn) {
        // Once the executions are here, an entry that has not filled cannot have hidden anything.
        let waits_for_fills = self.sync.lacks != Lacks::default();
        let lacks = |exposure: &ExposureKey| {
            let is_held = self.ledger.held(exposure).is_some_and(|held| held != 0);
            !self.positions.is_named(exposure) && (is_held || waits_for_fills)
        };
        self.sync.unnamed.retain(lacks);
        // Nothing but the executions explains a difference, so they are asked for at once (09 §6).
        let mut records = turn.step.records.iter();
        if records.any(|it| matches!(it.event, Event::ReconcileMismatch(_))) {
            self.sync.differs = Some(turn.asked.last);
            self.sync.again = None;
        }
        let is_submit = |command: &VenueCommand| matches!(command, VenueCommand::Place { .. });
        let submits = turn.step.commands.iter().any(is_submit);
        let again = self.sync.again;
        let is_due = again.is_none_or(|again| again.0 <= turn.mono_ns.0);
        if !self.sync.is_connected || self.sync.is_left_out() || !is_due || submits {
            return;
        }
        let has_all = self.sync.has_all();
        let waits = turn.wiring.waits;
        let differs = self.sync.differs.is_some();
        let wait = if has_all && !differs {
            waits.reconcile
        } else {
            waits.ack_timeout
        };
        self.sync.again = Some(turn.after(wait));
        let lacks = self.sync.lacks;
        if lacks.list {
            self.sync.list_asked.get_or_insert(turn.mono_ns);
            orders.asks_for_the_list(turn);
        }
        if has_all || lacks.positions || !self.sync.unnamed.is_empty() {
            self.positions.ask_anew(turn);
        }
        if lacks.executions || differs {
            let last = if lacks.executions {
                self.sync.missed_from
            } else {
                self.unanswered_from()
            };
            // The missing one can be older than the last that is booked.
            let mut since = last.unwrap_or(TsNs(0));
            if self.positions.differ() {
                since = TsNs(since.0.min(a_day_before(turn.ts_ns).0));
            }
            let asked = turn.ask(|no, account| VenueQuery::Executions { no, account, since });
            self.sync.whole.push((asked, turn.ts_ns));
        }
    }
}
