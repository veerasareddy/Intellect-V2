//! Random runs at a venue that names an order only in its answer to the submit, when such answers
//! are lost (05 §1a, rules 2 and 3).
//!
//! The model knows which order of the venue is which. The account has to find that out from the
//! list of all orders, and nothing may leave that it could take for a lost one.

use super::hold::{OTHER_CONTRACT, PROTECTION, among_all, nameless, under};
use super::random::Rng;
use super::trade::positions;
use super::unknown::enters;
use super::*;
use std::collections::{BTreeMap, BTreeSet};

/// How the venue answers.
#[derive(Clone, Copy, Debug)]
struct Rules {
    /// Its list has the orders that have ended.
    knows_ended_orders: bool,
    restarts: bool,
    /// Somebody can place an order beside the engine, on the contract that it trades.
    foreign: bool,
    /// The contract of an execution can be one that the mapping does not know, and so can that of
    /// what the broker holds.
    strange: bool,
    /// An answer can be lost or come twice.
    loses_answers: bool,
    /// Its list can leave out an order that has filled. Only the executions say that it is there.
    forgets: bool,
}

const TAME: Rules = Rules {
    knows_ended_orders: true,
    restarts: false,
    foreign: false,
    strange: false,
    loses_answers: false,
    forgets: false,
};

const EVERY_VENUE: [Rules; 8] = [
    TAME,
    Rules {
        restarts: true,
        ..TAME
    },
    Rules {
        knows_ended_orders: false,
        ..TAME
    },
    Rules {
        restarts: true,
        foreign: true,
        ..TAME
    },
    Rules {
        loses_answers: true,
        ..TAME
    },
    Rules {
        knows_ended_orders: false,
        strange: true,
        ..TAME
    },
    Rules {
        restarts: true,
        strange: true,
        loses_answers: true,
        ..TAME
    },
    Rules {
        strange: true,
        forgets: true,
        ..TAME
    },
];

/// A question for the list of every order: its number, and when it was asked.
#[derive(Clone, Copy, Debug)]
struct ForAll {
    no: QuestionNo,
    act: u32,
    at: i64,
}

/// A submit that has left.
#[derive(Clone, Debug)]
struct Submit {
    order_id: OrderId,
    contract: &'static str,
    terms: OrderTerms,
    /// The number of the act, and the time.
    left: (u32, i64),
    looked: Looked,
}

/// What the lists that were asked for after the submit have shown of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Looked {
    Nowhere,
    /// The first one did not have it, and the venue can be late.
    ShowsNone,
    HasRun,
}

#[derive(Clone, Debug)]
struct AtVenue {
    host_id: String,
    /// `None` for an order that is not of the engine.
    submit: Option<usize>,
    contract: &'static str,
    terms: OrderTerms,
    placed: i64,
    filled: u32,
    status: ReportedStatus,
}

struct Run {
    rng: Rng,
    rules: Rules,
    desk: Desk,
    acts: u32,
    /// Every order that was created, with its contract and side.
    made: Vec<(OrderId, &'static str, Side)>,
    waiting: Vec<EventId>,
    submits: Vec<Submit>,
    /// Those that are on their way to the venue.
    sent: Vec<usize>,
    venue: Vec<AtVenue>,
    /// The orders whose answer to the submit is on its way.
    replies: Vec<usize>,
    lists: Vec<ForAll>,
    orders_asked: Vec<(QuestionNo, OrderId)>,
    histories: Vec<QuestionNo>,
    /// What the broker holds.
    held: BTreeMap<&'static str, i64>,
    executions: Vec<ExecutionReport>,
    unheard: Vec<ExecutionReport>,
    /// What has happened that a run without it would not prove.
    seen: BTreeSet<&'static str>,
    trace: Option<Vec<String>>,
}

type Broken = String;

impl Run {
    fn new(seed: u64, rules: Rules, traced: bool) -> Self {
        let mut desk = nameless();
        desk.reads_back = false;
        desk.capabilities.knows_ended_orders = rules.knows_ended_orders;
        Self {
            rng: Rng::of(seed),
            rules,
            desk,
            acts: 0,
            made: vec![],
            waiting: vec![],
            submits: vec![],
            sent: vec![],
            venue: vec![],
            replies: vec![],
            lists: vec![],
            orders_asked: vec![],
            histories: vec![],
            held: BTreeMap::new(),
            executions: vec![],
            unheard: vec![],
            seen: BTreeSet::new(),
            trace: traced.then(Vec::new),
        }
    }

    fn note(&mut self, line: impl FnOnce() -> String) {
        if let Some(trace) = &mut self.trace {
            trace.push(line());
        }
    }

    /// The ids that the records of the order give it.
    fn names(&self, order_id: OrderId) -> Vec<String> {
        let ids = self.desk.journal.iter().map(|it| match &it.event {
            Event::OrderAcked(it) if it.order_id == order_id => &it.host_ids[..],
            Event::OrderRejected(it) if it.order_id == order_id => &it.host_ids,
            Event::OrderUnknown(it) if it.order_id == order_id => &it.host_ids,
            Event::OrderCancelled(it) if it.order_id == order_id => &it.host_ids,
            Event::ExecutionConfirmed(it) => match &it.fact {
                BrokerFact::Fill { execution, order } if order.order_id == order_id => {
                    &execution.ids.host_ids[..]
                }
                _ => &[],
            },
            _ => &[],
        });
        ids.flatten().map(ToString::to_string).collect()
    }

    fn give(&mut self, what: What) -> Result<(), Broken> {
        let step = self.desk.step(what);
        self.take(&step)
    }

    fn take(&mut self, step: &Step) -> Result<(), Broken> {
        for command in &step.commands {
            match command {
                VenueCommand::Place {
                    order,
                    contract,
                    terms,
                } => self.has_left(order.order_id, contract, *terms)?,
                VenueCommand::Cancel { order } => {
                    let is_it = |it: &&mut AtVenue| {
                        order.host_ids.iter().any(|id| id.to_string() == it.host_id)
                    };
                    if let Some(it) = self.venue.iter_mut().find(is_it)
                        && it.status == ReportedStatus::Working
                    {
                        it.status = ReportedStatus::Cancelled;
                    }
                }
                VenueCommand::Replace { .. } => panic!("nobody asked for a change"),
            }
        }
        for query in std::mem::take(&mut self.desk.open) {
            match query {
                VenueQuery::Order { no, order } => self.orders_asked.push((no, order.order_id)),
                VenueQuery::Executions { no, .. } => self.histories.push(no),
                VenueQuery::Orders { no, .. } => self.lists.push(ForAll {
                    no,
                    act: self.acts,
                    at: self.desk.now,
                }),
                // The desk knows that they are open.
                VenueQuery::Positions { .. } => self.desk.open.push(query),
                VenueQuery::AccountSummary(_) => panic!("{query:?}"),
            }
        }
        if self.trace.is_some() {
            let records: Vec<_> = events(step).iter().map(|it| format!("{it:?}")).collect();
            let refused = &step.refused;
            let queries = step.queries.len();
            self.note(|| format!("   -> {records:#?}, queries {queries}, refused {refused:?}"));
        }
        self.check()
    }

    /// Whatever has left before it must be known by now, or be no order that this one can be taken
    /// for.
    fn has_left(
        &mut self,
        order_id: OrderId,
        contract: &OrderContract,
        terms: OrderTerms,
    ) -> Result<(), Broken> {
        let own = [CONTRACT, OTHER_CONTRACT];
        let contract = own
            .into_iter()
            .find(|it| contract.contract_id.to_string() == **it)
            .unwrap();
        for earlier in &self.submits {
            let state = self.desk.state(earlier.order_id);
            let is_known = !self.names(earlier.order_id).is_empty() || is_over(state);
            let is_apart = earlier.contract != contract || earlier.terms.side != terms.side;
            let can_go = match earlier.looked {
                _ if is_known => true,
                Looked::HasRun => true,
                Looked::ShowsNone => is_apart && terms.side == Side::Sell,
                Looked::Nowhere => false,
            };
            if !can_go {
                return Err(format!("LEFT under the hold of {earlier:?}"));
            }
            if !is_known && earlier.looked == Looked::ShowsNone {
                self.seen.insert("an exit went early");
            }
        }
        self.submits.push(Submit {
            order_id,
            contract,
            terms,
            left: (self.acts, self.desk.now),
            looked: Looked::Nowhere,
        });
        self.sent.push(self.submits.len() - 1);
        Ok(())
    }

    fn check(&mut self) -> Result<(), Broken> {
        let mut lost = 0;
        for (number, submit) in self.submits.iter().enumerate() {
            let state = self.desk.state(submit.order_id);
            let (filled, open, _) = self.desk.sums(submit.order_id);
            let qty = submit.terms.qty.get();
            let is_coming = self.sent.contains(&number);
            let at_venue = self.venue.iter().find(|it| it.submit == Some(number));
            let names = self.names(submit.order_id);
            if names
                .iter()
                .any(|name| at_venue.is_none_or(|it| it.host_id != *name))
            {
                return Err(format!("WRONG NAME {names:?} for {submit:?}, {at_venue:?}"));
            }
            let works = at_venue.is_some_and(|it| it.status == ReportedStatus::Working);
            let true_filled = at_venue.map_or(0, |it| it.filled);
            let most = if works || is_coming { qty } else { true_filled };
            if filled > true_filled {
                return Err(format!("FILLED {filled} of {true_filled}"));
            }
            if filled + open < most {
                return Err(format!("UNDERCOUNT {filled} + {open} of {most} in {state}"));
            }
            if state == OrderState::NotAccepted {
                self.seen.insert("proven never accepted");
                if is_coming || at_venue.is_some() {
                    return Err(format!("NOT_ACCEPTED but {at_venue:?}"));
                }
            }
            let is_nameless = names.is_empty() && matches!(state, OrderState::Unknown(_));
            lost += usize::from(is_nameless && at_venue.is_some());
        }
        if lost > 1 {
            self.seen.insert("two were lost at once");
        }
        Ok(())
    }

    fn act(&mut self) -> Result<(), Broken> {
        self.acts += 1;
        match self.rng.below(24) {
            0..=2 => self.create(),
            3..=6 => {
                if self.waiting.is_empty() {
                    return Ok(());
                }
                let record = self.rng.one_of(&self.waiting);
                self.note(|| "release".to_owned());
                self.give(What::Release(record))
            }
            7..=9 => {
                let time = [1_000 * MS, ACK_TIMEOUT, MIN_SETTLE / 2, MIN_SETTLE];
                let time = self.rng.one_of(&time);
                self.pass(time)
            }
            10..=12 => {
                self.submit_arrives();
                Ok(())
            }
            13 => {
                if self.replies.is_empty() {
                    return Ok(());
                }
                let number = self.replies.remove(0);
                if self.rng.chance(60) {
                    self.note(|| "the answer to the submit is lost".to_owned());
                    return Ok(());
                }
                self.reply(number)
            }
            14 => {
                self.work();
                Ok(())
            }
            15 => {
                if self.unheard.is_empty() {
                    return Ok(());
                }
                let n = self.rng.below(self.unheard.len());
                let execution = self.unheard.remove(n);
                self.hear(execution)
            }
            16 | 17 => self.list(true),
            18 => self.history(),
            19 => self.positions(),
            20 => self.answer(),
            21 => {
                if self.rules.foreign && self.rng.chance(20) {
                    self.somebody_else();
                }
                Ok(())
            }
            22 => {
                if self.submits.is_empty() || self.rng.chance(70) {
                    return Ok(());
                }
                let n = self.rng.below(self.submits.len());
                let order_id = self.submits[n].order_id;
                let cause = CancelCause::Owner;
                self.note(|| format!("wanted dead: {n}"));
                self.give(What::Cancel { order_id, cause })
            }
            _ => {
                if self.rng.chance(70) {
                    return Ok(());
                }
                self.cut_off();
                if self.rules.restarts && self.rng.chance(70) {
                    self.note(|| "restart".to_owned());
                    self.waiting.clear();
                    let step = self.desk.restart();
                    return self.take(&step);
                }
                self.note(|| "a new connection".to_owned());
                let (venue, change) = (VenueId::Ibkr, ConnectionChange::SignedIn);
                self.give(heard(VenueReport::Connection { venue, change }))
            }
        }
    }

    /// Nothing that was asked or answered in this connection comes any more.
    fn cut_off(&mut self) {
        self.replies.clear();
        self.lists.clear();
        self.orders_asked.clear();
        self.histories.clear();
    }

    /// Takes an answer from its way, unless the venue sends it twice. `None`: it is lost.
    fn on_its_way<T: Copy>(&mut self, of: fn(&mut Self) -> &mut Vec<T>, n: usize) -> Option<T> {
        if self.rules.loses_answers && self.rng.chance(20) {
            return Some(of(self)[n]);
        }
        let answer = of(self).remove(n);
        let is_lost = self.rules.loses_answers && self.rng.chance(20);
        if is_lost {
            self.note(|| "an answer is lost".to_owned());
        }
        (!is_lost).then_some(answer)
    }

    fn create(&mut self) -> Result<(), Broken> {
        if self.submits.len() + self.waiting.len() > 3 {
            return Ok(());
        }
        let contract = self.rng.one_of(&[CONTRACT, CONTRACT, OTHER_CONTRACT]);
        let is_entry = self.rng.chance(40);
        self.note(|| format!("creates on {contract}, entry {is_entry}"));
        let step = if is_entry {
            enters(&mut self.desk, contract)
        } else {
            self.desk.contract = contract;
            *self.held.entry(contract).or_insert(0) += i64::from(BOUGHT);
            self.desk.sell(PROTECTION, 5)
        };
        if let Some(Refusal::Because(reason)) = &step.refused {
            assert!(records(&step).is_empty());
            if reason.code == ReasonCode::AccountSubmitHold {
                self.seen.insert("the hold refused");
            }
        } else {
            let (order_id, record) = created(&step);
            self.waiting.push(record);
            let side = if is_entry { Side::Buy } else { Side::Sell };
            self.made.push((order_id, contract, side));
        }
        self.take(&step)
    }

    /// By the end of the time that the venue has for its list, every submit has arrived or is lost.
    fn pass(&mut self, time: i64) -> Result<(), Broken> {
        while let Some(first) = self.sent.first()
            && self.desk.now + time >= self.submits[*first].left.1 + MIN_SETTLE
        {
            self.submit_arrives();
        }
        self.note(|| format!("{} ms pass", time / MS));
        self.desk.now += time;
        self.give(What::Tick)
    }

    fn submit_arrives(&mut self) {
        if self.sent.is_empty() {
            return;
        }
        let number = self.sent.remove(0);
        if self.rng.chance(25) {
            self.note(|| format!("submit {number} is lost"));
            return;
        }
        let submit = &self.submits[number];
        let rejected = ReportedStatus::Rejected {
            class: RejectClass::Permanent,
            reason: reason(),
        };
        let is_rejected = self.rng.chance(15);
        self.venue.push(AtVenue {
            host_id: format!("H{}", self.venue.len()),
            submit: Some(number),
            contract: submit.contract,
            terms: submit.terms,
            placed: self.desk.now,
            filled: 0,
            status: if is_rejected {
                rejected
            } else {
                ReportedStatus::Working
            },
        });
        self.replies.push(self.venue.len() - 1);
        self.note(|| format!("submit {number} arrives"));
    }

    /// Another order of the other quantity, which is a partial match of what is lost there.
    fn somebody_else(&mut self) {
        if self.venue.iter().any(|it| it.submit.is_none()) {
            return;
        }
        let own = self
            .rng
            .one_of(&[terms(Side::Buy, 3, 120), terms(Side::Sell, 3, 160)]);
        self.venue.push(AtVenue {
            host_id: format!("H{}", self.venue.len()),
            submit: None,
            contract: CONTRACT,
            terms: own,
            placed: self.desk.now,
            filled: 0,
            status: ReportedStatus::Working,
        });
        self.note(|| format!("somebody else places {own:?}"));
    }

    fn reply(&mut self, number: usize) -> Result<(), Broken> {
        let submit = self.venue[number].submit.unwrap();
        let order_id = self.submits[submit].order_id;
        self.note(|| format!("the answer to submit {submit}"));
        let report = OrderReport {
            order_id: Some(order_id),
            answer_to: None,
            ..self.shows(number)
        };
        self.give(told(report))
    }

    fn shows(&self, number: usize) -> OrderReport {
        let it = &self.venue[number];
        let report = among_all(&it.host_id, it.terms, it.placed);
        let contract = Holding::Contract(it.contract.parse().unwrap());
        OrderReport {
            filled: Some(Qty::new(i64::from(it.filled))),
            status: it.status.clone(),
            terms: report.terms.map(|mut terms| {
                terms.contract.holding = Some(contract);
                terms
            }),
            ..report
        }
    }

    fn work(&mut self) {
        let works = |it: &&mut AtVenue| it.status == ReportedStatus::Working;
        let mut working: Vec<_> = self.venue.iter_mut().filter(works).collect();
        if working.is_empty() {
            return;
        }
        let n = self.rng.below(working.len());
        let it = &mut *working[n];
        if self.rng.chance(30) {
            it.status = ReportedStatus::Cancelled;
            return;
        }
        let qty = self.rng.qty(it.terms.qty.get() - it.filled);
        it.filled += qty;
        if it.filled == it.terms.qty.get() {
            it.status = ReportedStatus::Filled;
        }
        let sign = if it.terms.side == Side::Buy { 1 } else { -1 };
        *self.held.entry(it.contract).or_insert(0) += sign * i64::from(qty);
        let report = execution(&format!("e{}", self.executions.len()), i64::from(qty));
        let is_known = !(self.rules.strange && self.rng.chance(50));
        let contract = Holding::Contract(it.contract.parse().unwrap());
        let execution = ExecutionReport {
            ids: under(&it.host_id),
            contract: ReportedContract {
                holding: is_known.then_some(contract),
                ..report.contract
            },
            side: it.terms.side,
            ..report
        };
        let host_id = it.host_id.clone();
        self.executions.push(execution.clone());
        self.unheard.push(execution);
        self.note(|| format!("{qty} fill of {host_id}"));
    }

    fn hear(&mut self, execution: ExecutionReport) -> Result<(), Broken> {
        self.note(|| format!("execution of {:?}", execution.ids.host_ids));
        self.give(heard(VenueReport::Execution(execution)))
    }

    /// The venue sends the list of all orders. One that it was asked for too early can lack a new
    /// order.
    fn list(&mut self, can_be_late: bool) -> Result<(), Broken> {
        if self.lists.is_empty() {
            return Ok(());
        }
        let n = if self.rng.chance(80) {
            0
        } else {
            self.rng.below(self.lists.len())
        };
        let Some(asked) = self.on_its_way(|run| &mut run.lists, n) else {
            return Ok(());
        };
        let mut shown = Vec::new();
        for (number, it) in self.venue.iter().enumerate() {
            let is_over = it.status != ReportedStatus::Working;
            let left = it.submit.map(|submit| self.submits[submit].left.1);
            let is_early = left.is_some_and(|left| asked.at < left + MIN_SETTLE);
            let is_late = can_be_late && is_early && self.rng.chance(50);
            let is_forgotten = self.rules.forgets && it.filled > 0 && self.rng.chance(50);
            if !is_late && !is_forgotten && !(is_over && !self.rules.knows_ended_orders) {
                shown.push(number);
            }
        }
        self.looks_among(&shown, asked);
        self.note(|| format!("the list {n}: {shown:?}"));
        let nameless = |run: &Self| {
            let ids = run.submits.iter().map(|it| it.order_id);
            let lacks_a_name = ids.filter(|id| run.names(*id).is_empty());
            lacks_a_name.count()
        };
        let before = nameless(self);
        let orders = shown.iter().map(|number| self.shows(*number)).collect();
        self.give(heard(VenueReport::Orders {
            answer_to: asked.no,
            account: ACCOUNT.parse().unwrap(),
            orders,
        }))?;
        if before >= nameless(self) + 2 {
            self.seen.insert("one list named two");
        } else if before > nameless(self) {
            self.seen.insert("a list named one");
        }
        Ok(())
    }

    /// What the list says about each submit, as 05 §1a has it.
    fn looks_among(&mut self, shown: &[usize], asked: ForAll) {
        let known: Vec<_> = self
            .submits
            .iter()
            .flat_map(|it| self.names(it.order_id))
            .collect();
        for submit in &mut self.submits {
            if asked.act < submit.left.0 || submit.looked == Looked::HasRun {
                continue;
            }
            let is_settled = asked.at >= submit.left.1 + MIN_SETTLE;
            let has_candidate = shown.iter().any(|number| {
                let it = &self.venue[*number];
                let is_like = it.contract == submit.contract && it.terms.side == submit.terms.side;
                is_like && !known.contains(&it.host_id)
            });
            submit.looked = if is_settled || has_candidate {
                Looked::HasRun
            } else {
                Looked::ShowsNone
            };
        }
    }

    fn history(&mut self) -> Result<(), Broken> {
        if self.histories.is_empty() {
            return Ok(());
        }
        let Some(answer_to) = self.on_its_way(|run| &mut run.histories, 0) else {
            return Ok(());
        };
        self.note(|| "the execution history".to_owned());
        self.give(heard(VenueReport::Executions {
            answer_to,
            account: ACCOUNT.parse().unwrap(),
            since: TsNs(START),
            executions: self.executions.clone(),
        }))
    }

    /// The broker answers every question about what it holds, and leaves out what it does not hold.
    fn positions(&mut self) -> Result<(), Broken> {
        let mut held: Vec<_> = self.held.iter().map(|(id, qty)| (*id, *qty)).collect();
        held.retain(|(_, qty)| *qty != 0 && !(self.rules.strange && self.rng.chance(50)));
        self.note(|| format!("the positions: {held:?}"));
        while self.desk.is_asking_for_positions() {
            self.give(positions(ReportSource::Query, &held))?;
        }
        Ok(())
    }

    /// The answer to a question for an order that has a name.
    fn answer(&mut self) -> Result<(), Broken> {
        if self.orders_asked.is_empty() {
            return Ok(());
        }
        let Some((no, order_id)) = self.on_its_way(|run| &mut run.orders_asked, 0) else {
            return Ok(());
        };
        let submit = self.submits.iter().position(|it| it.order_id == order_id);
        self.note(|| format!("the answer about {submit:?}"));
        let Some(number) = self.venue.iter().position(|it| it.submit == submit) else {
            return Err(format!("ASKED for submit {submit:?}, which never arrived"));
        };
        let report = OrderReport {
            order_id: Some(order_id),
            answer_to: Some(no),
            ..self.shows(number)
        };
        self.give(told(report))
    }

    /// Everything arrives, and the venue answers every question. Then nothing is left open.
    fn settle(&mut self) -> Result<(), Broken> {
        while !self.sent.is_empty() {
            self.submit_arrives();
        }
        self.rules.loses_answers = false;
        self.rules.strange = false;
        self.rules.forgets = false;
        for _ in 0..8 {
            self.acts += 1;
            while !self.lists.is_empty() {
                self.list(false)?;
            }
            while !self.orders_asked.is_empty() {
                self.answer()?;
            }
            while let Some(execution) = self.unheard.pop() {
                self.hear(execution)?;
            }
            while !self.histories.is_empty() {
                self.history()?;
            }
            self.positions()?;
            self.pass(MIN_SETTLE)?;
        }
        let mut free = self.desk.copy();
        let step = enters(&mut free, OTHER_CONTRACT);
        if let Some(Refusal::Because(reason)) = step.refused
            && reason.code == ReasonCode::AccountSubmitHold
        {
            return Err("HELD for ever".to_owned());
        }
        // Two of a kind, or one of somebody else beside them, are for the owner to settle, and what
        // has filled of them is in the way of every other proof. Nobody knows after a restart that
        // an order has not left.
        let could_leave = |it: &&(OrderId, _, _)| self.desk.state(it.0) != OrderState::NotSent;
        let made = self.made.iter().filter(could_leave);
        let kinds: Vec<_> = made.map(|(_, contract, side)| (contract, side)).collect();
        let is_alone = |kind| kinds.iter().filter(|it| *it == kind).count() == 1;
        let can_be_told =
            kinds.iter().all(is_alone) && self.rules.knows_ended_orders && !self.rules.foreign;
        for (number, submit) in self.submits.iter().enumerate() {
            let state = self.desk.state(submit.order_id);
            let at_venue = self.venue.iter().find(|it| it.submit == Some(number));
            let is_unknown = matches!(state, OrderState::Unknown(_));
            if is_unknown && can_be_told {
                return Err(format!("NEVER SETTLED {submit:?}, {at_venue:?}, {state:?}"));
            }
            if is_unknown {
                self.seen.insert("left to the owner");
            }
        }
        Ok(())
    }
}

const fn is_over(state: OrderState) -> bool {
    matches!(
        state,
        OrderState::NotSent
            | OrderState::Filled
            | OrderState::Rejected(_)
            | OrderState::Cancelled
            | OrderState::Expired
            | OrderState::NotAccepted
    )
}

fn play(seed: u64, rules: Rules, traced: bool) -> (Result<(), Broken>, Run) {
    let mut run = Run::new(seed, rules, traced);
    let acts = (0..70).try_for_each(|_| run.act());
    let result = acts.and_then(|()| run.settle());
    (result, run)
}

/// Shows the shortest way to anything that broke.
fn search(runs: u64) {
    let mut seen = BTreeSet::new();
    for rules in EVERY_VENUE {
        let mut shortest: Option<(Broken, Vec<String>)> = None;
        for seed in 1..=runs {
            let (result, run) = play(seed, rules, false);
            seen.extend(run.seen);
            let Err(broken) = result else { continue };
            let trace = play(seed, rules, true).1.trace.unwrap();
            let is_shorter = |(_, known): &(_, Vec<_>)| trace.len() < known.len();
            if shortest.as_ref().is_none_or(is_shorter) {
                shortest = Some((broken, trace));
            }
        }
        if let Some((broken, trace)) = shortest {
            panic!("{rules:?}\n{broken}\n{}", trace.join("\n"));
        }
    }
    // A search that finds nothing has to have been everywhere.
    let everywhere = [
        "a list named one",
        "an exit went early",
        "left to the owner",
        "one list named two",
        "proven never accepted",
        "the hold refused",
        "two were lost at once",
    ];
    assert!(seen.iter().eq(everywhere.iter()), "{seen:?}");
}

#[test]
fn t_fsm_025_no_run_takes_one_order_for_another_or_sends_one_under_the_hold() {
    search(2_000);
}

#[test]
#[ignore = "deep"]
fn t_fsm_025_deep_many_more_runs_with_lost_answers() {
    search(300_000);
}
