//! Every order of events up to a bound: the account against a model of its venue.
//!
//! The model holds what is true at the venue. The account only hears of it: late, twice or not at
//! all. Messages, answers to questions and executions each have a way of their own, and what comes
//! on one can overtake what is on another. Whatever happens, no command may leave that must not,
//! and the account may never count less than what the venue can still fill.

use super::super::tests::{MS, a_sell_of, execution, heard, reason, report, shown, step_at};
use super::super::tests::{is_of_the_trade, terms, with_an_entry};
use super::super::{Account, Refusal, Step, What};
use super::*;
use intellect_core::enums::Side;
use intellect_core::trading_types::{RejectClass, VenueReport};
use std::collections::{HashSet, VecDeque};

impl Orders {
    /// Puts every order into a state that no input of this milestone's machine leads to.
    pub(in crate::account) fn put_into(&mut self, state: OrderState) {
        for order in &mut self.orders {
            order.stand(state);
        }
    }
}

/// How far a search goes.
#[derive(Clone, Copy)]
struct Bound {
    side: Side,
    /// The contracts of the order. Each fills by itself.
    qty: u32,
    /// How often the order sync asks without a reason.
    syncs: u8,
    /// How many messages about the order can be on their way at once.
    unheard: usize,
    /// How often one of them comes twice.
    repeats: u8,
    /// Why somebody wants the order dead, each once and in this order.
    causes: &'static [CancelCause],
    /// How often other terms are asked for, and which.
    changes: u8,
    wishes: &'static [Terms],
}

/// The quantity, and the limit in cents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Terms(u32, i64);

/// What is true at the venue, and what is on its way there and back.
#[derive(Clone, Debug)]
struct World {
    side: Side,
    /// Commands on their way to the venue, oldest first.
    sent: VecDeque<Sent>,
    order: AtVenue,
    filled: u32,
    /// What the venue has said about the order and nobody has heard yet, oldest first.
    said: VecDeque<Said>,
    /// The answers to questions about it, in the same way.
    answers: VecDeque<Said>,
    /// The account has heard one refusal of a cancel twice. It has no name, so the second one is
    /// taken for that of the next cancel.
    a_refusal_came_again: bool,
    /// Which executions the account has been told of.
    told: Vec<bool>,
    order_is_asked: bool,
    history_is_asked: bool,
    syncs_left: u8,
    repeats_left: u8,
    causes_left: &'static [CancelCause],
    changes_left: u8,
    is_wanted_dead: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sent {
    Place(Terms),
    Cancel,
    Replace(Terms),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AtVenue {
    NeverSeen,
    Working(Terms),
    Over(End),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Filled,
    Cancelled,
    Rejected,
    Expired,
}

#[derive(Clone, Copy, Debug)]
struct Said {
    word: Word,
    filled: u32,
    source: ReportSource,
}

#[derive(Clone, Copy, Debug)]
enum Word {
    Order(AtVenue),
    CancelRefused,
    ChangeRefused,
}

#[derive(Clone, Copy, Debug)]
enum Action {
    /// The record is durable and the re-check passed, in time or after the end of the approval.
    Release {
        late: bool,
    },
    Withdraw,
    SomebodyWantsItDead,
    OtherTermsAreWanted(Terms),
    /// More time passes than any wait lasts.
    TimePasses,
    CommandArrives,
    CommandIsRefused,
    CommandIsLost,
    OneContractFills,
    TheVenueEndsIt(End),
    /// The oldest message or answer comes, for the last time or not.
    Arrives {
        way: ReportSource,
        again: bool,
    },
    IsLost(ReportSource),
    ExecutionArrives(usize),
    /// The venue answers a question about the order, or about every execution.
    OrderIsAnswered,
    TheAnswerDoesNotNameIt,
    HistoryIsAnswered,
    OrderSync,
}

const EVERY_ACTION: [Action; 22] = [
    Action::Release { late: false },
    Action::Release { late: true },
    Action::Withdraw,
    Action::SomebodyWantsItDead,
    Action::TimePasses,
    Action::CommandArrives,
    Action::CommandIsRefused,
    Action::CommandIsLost,
    Action::OneContractFills,
    Action::TheVenueEndsIt(End::Cancelled),
    Action::TheVenueEndsIt(End::Rejected),
    Action::TheVenueEndsIt(End::Expired),
    Action::Arrives {
        way: ReportSource::Stream,
        again: false,
    },
    Action::Arrives {
        way: ReportSource::Stream,
        again: true,
    },
    Action::Arrives {
        way: ReportSource::Query,
        again: false,
    },
    Action::Arrives {
        way: ReportSource::Query,
        again: true,
    },
    Action::IsLost(ReportSource::Stream),
    Action::IsLost(ReportSource::Query),
    Action::OrderIsAnswered,
    Action::TheAnswerDoesNotNameIt,
    Action::HistoryIsAnswered,
    Action::OrderSync,
];

#[derive(Clone)]
struct Node {
    account: Account,
    world: World,
    /// As in the bound.
    unheard: usize,
    /// The records whose command has left or can never leave.
    done: Vec<EventId>,
}

/// What the account is told in an action, or nothing when only the venue moved.
enum Told {
    Nothing,
    What(What),
    Late(What),
}

impl World {
    fn new(bound: Bound) -> Self {
        Self {
            side: bound.side,
            sent: VecDeque::new(),
            order: AtVenue::NeverSeen,
            filled: 0,
            said: VecDeque::new(),
            answers: VecDeque::new(),
            a_refusal_came_again: false,
            told: Vec::new(),
            order_is_asked: false,
            history_is_asked: false,
            syncs_left: bound.syncs,
            repeats_left: bound.repeats,
            causes_left: bound.causes,
            changes_left: bound.changes,
            is_wanted_dead: false,
        }
    }

    /// The contracts that can still fill at the venue, now or when a command arrives.
    fn can_fill(&self) -> u32 {
        let on_its_way = |sent: &Sent| match sent {
            Sent::Place(Terms(qty, _)) | Sent::Replace(Terms(qty, _)) => *qty,
            Sent::Cancel => 0,
        };
        let on_its_way = self.sent.iter().map(on_its_way).max().unwrap_or(0);
        match self.order {
            AtVenue::NeverSeen => on_its_way,
            AtVenue::Working(Terms(qty, _)) => qty.max(on_its_way) - self.filled,
            AtVenue::Over(_) => 0,
        }
    }

    fn untold(&self) -> usize {
        self.told.iter().filter(|told| !**told).count()
    }

    fn way(&mut self, source: ReportSource) -> &mut VecDeque<Said> {
        match source {
            ReportSource::Stream => &mut self.said,
            ReportSource::Query => &mut self.answers,
        }
    }

    fn says(&mut self, source: ReportSource, word: Word) {
        let filled = self.filled;
        self.way(source).push_back(Said {
            word,
            filled,
            source,
        });
    }

    fn turns(&mut self, order: AtVenue) {
        self.order = order;
        self.says(ReportSource::Stream, Word::Order(order));
    }

    /// The venue does what the oldest command asks for. `None` when it cannot.
    fn takes(&mut self) -> Option<()> {
        let works = matches!(self.order, AtVenue::Working(_));
        match self.sent.pop_front()? {
            Sent::Place(terms) => self.turns(AtVenue::Working(terms)),
            Sent::Cancel if works => self.turns(AtVenue::Over(End::Cancelled)),
            Sent::Replace(terms) if works => {
                self.turns(AtVenue::Working(terms));
                if terms.0 <= self.filled {
                    self.turns(AtVenue::Over(End::Filled));
                }
            }
            _ => return None,
        }
        Some(())
    }

    /// Does what happens at the venue in `action`. `None` when it cannot happen now.
    fn moves(&mut self, action: Action, order: &Order) -> Option<Told> {
        let held = order.held.as_ref().map(|held| held.record);
        match action {
            Action::Release { late } => {
                // Only the approval of an entry ends.
                if late && (self.side == Side::Sell || order.state != OrderState::Created) {
                    return None;
                }
                let release = What::Release(held?);
                let told = if late { Told::Late } else { Told::What };
                return Some(told(release));
            }
            Action::Withdraw => {
                let (record, reason) = (held?, reason());
                return Some(Told::What(What::Withdraw { record, reason }));
            }
            Action::SomebodyWantsItDead if order.has_ended() => return None,
            Action::SomebodyWantsItDead => {
                let (cause, left) = self.causes_left.split_first()?;
                self.causes_left = left;
                self.is_wanted_dead = true;
                return Some(Told::What(What::Cancel {
                    order_id: order.id(),
                    cause: *cause,
                }));
            }
            Action::OtherTermsAreWanted(_) if order.has_ended() => return None,
            Action::OtherTermsAreWanted(Terms(qty, cents)) => {
                self.changes_left = self.changes_left.checked_sub(1)?;
                let terms = terms(self.side, qty, cents);
                return Some(Told::What(What::Change {
                    order_id: order.id(),
                    qty: terms.qty,
                    price: terms.price,
                }));
            }
            Action::TimePasses => {
                let waits = |wanted: &WantedDead| wanted.not_before.0 > 0;
                if order.answer_by.is_none() && !order.wanted_dead.as_ref().is_some_and(waits) {
                    return None;
                }
                return Some(Told::Late(What::Tick));
            }
            Action::CommandArrives => self.takes()?,
            Action::CommandIsRefused => match self.sent.pop_front()? {
                Sent::Place(_) => self.turns(AtVenue::Over(End::Rejected)),
                Sent::Cancel => self.says(ReportSource::Stream, Word::CancelRefused),
                Sent::Replace(_) => self.says(ReportSource::Stream, Word::ChangeRefused),
            },
            Action::CommandIsLost => {
                self.sent.pop_front()?;
            }
            Action::OneContractFills => {
                let AtVenue::Working(Terms(qty, _)) = self.order else {
                    return None;
                };
                self.filled += 1;
                self.told.push(false);
                if self.filled == qty {
                    self.turns(AtVenue::Over(End::Filled));
                }
            }
            Action::TheVenueEndsIt(end) => {
                let AtVenue::Working(_) = self.order else {
                    return None;
                };
                self.turns(AtVenue::Over(end));
            }
            Action::IsLost(way) => {
                self.way(way).pop_front()?;
            }
            Action::Arrives { way, again } => {
                let said = *self.way(way).front()?;
                if again {
                    self.repeats_left = self.repeats_left.checked_sub(1)?;
                    self.a_refusal_came_again |= matches!(said.word, Word::CancelRefused);
                } else {
                    self.way(way).pop_front();
                }
                let report = VenueReport::Order(self.in_words(order.id(), said));
                return Some(Told::What(heard(report)));
            }
            Action::ExecutionArrives(number) => {
                let told = self.told.get_mut(number)?;
                if mem::replace(told, true) {
                    return None;
                }
                let report = VenueReport::Execution(self.numbered(number));
                return Some(Told::What(heard(report)));
            }
            Action::OrderIsAnswered => {
                if !mem::take(&mut self.order_is_asked) {
                    return None;
                }
                self.says(ReportSource::Query, Word::Order(self.order));
            }
            Action::TheAnswerDoesNotNameIt => {
                if !mem::take(&mut self.order_is_asked) {
                    return None;
                }
                self.says(ReportSource::Query, Word::Order(AtVenue::NeverSeen));
            }
            Action::HistoryIsAnswered => {
                if !mem::take(&mut self.history_is_asked) {
                    return None;
                }
                self.told.fill(true);
                return Some(Told::What(heard(self.history())));
            }
            Action::OrderSync => {
                self.syncs_left = self.syncs_left.checked_sub(1)?;
                self.says(ReportSource::Query, Word::Order(self.order));
            }
        }
        Some(Told::Nothing)
    }

    fn numbered(&self, number: usize) -> ExecutionReport {
        ExecutionReport {
            side: self.side,
            ..execution(&number.to_string(), 1)
        }
    }

    fn history(&self) -> VenueReport {
        let numbers = 0..self.told.len();
        VenueReport::Executions {
            account: execution("0", 1).key.account().clone(),
            since: TsNs(0),
            executions: numbers.map(|number| self.numbered(number)).collect(),
        }
    }

    fn in_words(&self, order_id: OrderId, said: Said) -> OrderReport {
        let filled = i64::from(said.filled);
        let status = match said.word {
            Word::Order(AtVenue::Working(Terms(qty, cents))) => {
                let terms = terms(self.side, qty, cents);
                return shown(order_id, said.source, terms, filled);
            }
            Word::Order(AtVenue::NeverSeen) => ReportedStatus::NotFound,
            Word::Order(AtVenue::Over(End::Filled)) => ReportedStatus::Filled,
            Word::Order(AtVenue::Over(End::Cancelled)) => ReportedStatus::Cancelled,
            Word::Order(AtVenue::Over(End::Rejected)) => ReportedStatus::Rejected {
                class: RejectClass::Permanent,
                reason: reason(),
            },
            Word::Order(AtVenue::Over(End::Expired)) => ReportedStatus::Expired,
            Word::CancelRefused => ReportedStatus::CancelRefused,
            Word::ChangeRefused => ReportedStatus::ChangeRefused,
        };
        OrderReport {
            source: said.source,
            ..report(order_id, status, filled)
        }
    }
}

fn in_short(terms: &OrderTerms) -> Terms {
    let OrderPrice::Limit(limit) = terms.price else {
        panic!("{terms:?}");
    };
    Terms(terms.qty.get(), limit.micros() / 10_000)
}

impl Node {
    fn order(&self) -> &Order {
        let [order] = self.account.orders.orders.as_slice() else {
            panic!("one order");
        };
        order
    }

    /// Everything that decides what can come next, and no id. A new field has to be named here.
    fn key(&self) -> String {
        let Order {
            created: _,
            created_at: _,
            state,
            not_sent: _,
            terms,
            change,
            past_terms,
            change_was_refused,
            held,
            answer_by,
            asked,
            hinted,
            wanted_dead,
            fills,
            host_ids,
            recorded_host_ids,
        } = self.order();
        assert!(host_ids.is_empty() && *recorded_host_ids == 0 && !hinted);
        // The ledger follows from the executions that the order has counted.
        assert!(!self.account.orders.submit_hold);
        let filled: Vec<_> = fills.keys().collect();
        let held = held.as_ref().map(|held| held.command);
        let mut past: Vec<_> = past_terms.iter().map(in_short).collect();
        past.sort_unstable();
        past.dedup();
        let change = (change.as_ref().map(in_short), change_was_refused, past);
        let terms = (in_short(terms), change);
        let wanted_dead = wanted_dead.map(|wanted| (wanted.cause, wanted.not_before));
        let account = (state, terms, held, answer_by, asked, wanted_dead, filled);
        let World {
            side: _,
            sent,
            order,
            filled: _,
            said,
            answers,
            a_refusal_came_again,
            told,
            order_is_asked,
            history_is_asked,
            syncs_left,
            repeats_left,
            causes_left,
            changes_left,
            is_wanted_dead: _,
        } = &self.world;
        let ways = (said, answers, repeats_left, a_refusal_came_again);
        let asked = (order_is_asked, history_is_asked, syncs_left);
        let left = (causes_left.len(), changes_left);
        format!("{account:?} {sent:?} {order:?} {ways:?} {told:?} {asked:?} {left:?}")
    }

    fn tell(&mut self, what: What, at: i64, seed: u64) -> Step {
        let (account, step) = step_at(self.account.clone(), what, at, seed);
        self.account = account;
        step
    }

    /// The node after an action, checked. `None` when the action cannot happen here.
    fn after(&self, action: Action, seed: u64) -> Option<Self> {
        let mut next = self.clone();
        let before = self.order();
        let told = next.world.moves(action, before)?;
        let (what, at) = match told {
            Told::Nothing => {
                let unheard = next.world.said.len() + next.world.answers.len();
                return (unheard <= self.unheard).then_some(next);
            }
            Told::What(what) => (what, 0),
            Told::Late(what) => (what, 1_000_000 * MS),
        };
        let step = next.tell(what, at, seed);
        if step.refused.is_some() {
            // Only other terms can be refused here, and then nothing happens at all.
            assert!(matches!(action, Action::OtherTermsAreWanted(_)));
            assert!(step.records.is_empty() && step.commands.is_empty());
            assert!(step.queries.is_empty());
            next.world = self.world.clone();
            assert_eq!(next.key(), self.key());
            return None;
        }
        let kept = next.order().held.as_ref().map(|held| held.record);
        let held = before.held.as_ref().map(|held| held.record);
        next.done.extend(held.filter(|held| kept != Some(*held)));
        for command in &step.commands {
            assert!(matches!(action, Action::Release { late: false }));
            next.leaves(before, command);
        }
        for query in &step.queries {
            match query {
                VenueQuery::Order(_) => next.world.order_is_asked = true,
                VenueQuery::Executions { .. } => next.world.history_is_asked = true,
                _ => panic!("{query:?}"),
            }
        }
        next.records_tell_the_state(before, &step);
        let order = next.account.orders.orders.first_mut().unwrap();
        // A wait is over or it is not. When it began decides nothing.
        order.answer_by = order.answer_by.map(|_| MonoNs(1));
        if let Some(wanted) = &mut order.wanted_dead {
            wanted.not_before = MonoNs(i64::from(wanted.not_before.0 > at));
        }
        Some(next)
    }

    /// Judges a command by what was known before it left, and sends it on its way.
    fn leaves(&mut self, before: &Order, command: &VenueCommand) {
        let sent = match command {
            VenueCommand::Place { terms, .. } => {
                assert_eq!(before.state, OrderState::Created, "it leaves once");
                assert!(!self.world.is_wanted_dead, "somebody wanted it dead");
                Sent::Place(in_short(terms))
            }
            VenueCommand::Cancel { .. } => {
                assert!(before.is_settled());
                let is_alone = !self.world.sent.contains(&Sent::Cancel);
                assert!(is_alone || self.world.a_refusal_came_again, "two at once");
                Sent::Cancel
            }
            VenueCommand::Replace { terms, .. } => {
                assert!(before.is_settled() && before.change.is_none());
                assert!(!self.world.is_wanted_dead, "somebody wanted it dead");
                let is_change = |sent: &Sent| matches!(sent, Sent::Replace(_));
                assert!(!self.world.sent.iter().any(is_change), "two at once");
                Sent::Replace(in_short(terms))
            }
        };
        self.world.sent.push_back(sent);
    }

    /// The journal has to give the same order after a restart.
    fn records_tell_the_state(&self, before: &Order, step: &Step) {
        let order = self.order();
        let told = step.records.iter().rev().find_map(|record| {
            Some(match &record.event {
                Event::OrderSubmitted(_) => OrderState::Submitting,
                Event::OrderNotSent(_) => OrderState::NotSent,
                Event::OrderAcked(acked) => {
                    assert_eq!(acked.reservation, order.reservation());
                    assert_eq!(acked.terms, order.terms);
                    let unsettled = matches!(acked.outcome, AckOutcome::ChangeUnsettled { .. });
                    assert_eq!(unsettled, order.change.is_some());
                    acked.outcome.state()
                }
                Event::OrderReplaced(replaced) => {
                    assert_eq!(replaced.reservation, order.reservation());
                    assert_eq!(replaced.terms, order.terms);
                    assert_eq!(order.change, None);
                    replaced.state.into()
                }
                Event::OrderRejected(rejected) => OrderState::Rejected(rejected.class),
                Event::OrderCancelled(_) => OrderState::Cancelled,
                Event::OrderExpired(_) => OrderState::Expired,
                Event::OrderUnknown(unknown) => OrderState::Unknown(unknown.cause),
                Event::ExecutionConfirmed(confirmed) => {
                    let BrokerFact::Fill { order: fill, .. } = &confirmed.fact else {
                        panic!("{confirmed:?}");
                    };
                    fill.state
                }
                Event::RiskReservationReleased(_)
                | Event::OrderCancelRequested(_)
                | Event::OrderReplaceRequested(_) => return None,
                event if is_of_the_trade(event) => return None,
                event => panic!("{event:?}"),
            })
        });
        // The record of a cancel or a change was written before its command leaves.
        let sent = step.commands.iter().find_map(|command| match command {
            VenueCommand::Place { .. } => None,
            VenueCommand::Cancel { .. } => Some(OrderState::CancelPending),
            VenueCommand::Replace { .. } => Some(OrderState::ReplacePending),
        });
        assert_eq!(order.state, told.or(sent).unwrap_or(before.state));
        let is_release = |event: &Event| matches!(event, Event::RiskReservationReleased(_));
        let releases = step
            .records
            .iter()
            .filter(|record| is_release(&record.event));
        let ends = order.has_ended() && !before.has_ended();
        assert_eq!(releases.count(), usize::from(ends));
    }

    /// What holds in every state.
    fn check(&mut self) {
        let (world, order) = (&self.world, self.order());
        let told = world.told.iter().filter(|told| **told).count();
        assert_eq!(order.filled_qty() as usize, told, "every execution once");
        let can_come = world.can_fill() as usize + world.untold();
        assert!(order.open_qty() as usize >= can_come, "{can_come} can come");
        let ended = order.has_ended();
        assert_eq!(order.open_qty() == 0, ended);
        let holds = order.reservation().micros() > 0;
        assert_eq!(holds, !ended && world.side == Side::Buy);
        if order.state == OrderState::Filled {
            assert!(told as u32 >= order.terms.qty.get());
        }
        if order.state == OrderState::NotSent {
            assert!(matches!(world.order, AtVenue::NeverSeen) && world.sent.is_empty());
        }
        let owes_an_answer = matches!(
            order.state,
            OrderState::Submitting | OrderState::CancelPending | OrderState::ReplacePending
        );
        assert_eq!(order.answer_by.is_some(), owes_an_answer);
        // What somebody wants dead is not forgotten, and nothing but a refusal delays it.
        assert!(ended || order.wanted_dead.is_some() == world.is_wanted_dead);
        if let Some(wanted) = order.wanted_dead.filter(|_| order.is_settled()) {
            let held = order.held.as_ref().map(|held| held.command);
            let is_decided = matches!(held, Some(Waiting::Cancel(cause)) if cause == wanted.cause);
            assert!(is_decided || wanted.not_before.0 > 0);
        }
        self.check_what_changes_nothing();
    }

    /// A command that is done, in any order; an execution that is known; a message on no list; time
    /// before a wait is over; and a wish that is known.
    fn check_what_changes_nothing(&mut self) {
        let id = self.order().id();
        let key = self.key();
        for record in self.done.clone() {
            let withdraw = What::Withdraw {
                record,
                reason: reason(),
            };
            for what in [What::Release(record), withdraw, What::Release(record)] {
                let refused = Step {
                    refused: Some(Refusal::NothingHeld(record)),
                    ..Step::default()
                };
                assert_eq!(self.tell(what, 0, 0), refused);
            }
        }
        for (number, told) in self.world.told.clone().into_iter().enumerate() {
            if told {
                let again = VenueReport::Execution(self.world.numbered(number));
                assert_eq!(self.tell(heard(again), 0, 0), Step::default());
            }
        }
        // While a change waits for its answer, such a message is a reason to ask (T-FSM-232).
        if self.order().state != OrderState::ReplacePending {
            let unlisted = VenueReport::Order(report(id, ReportedStatus::Unlisted, 0));
            assert_eq!(self.tell(heard(unlisted), 0, 0), Step::default());
        }
        if let Some(wanted) = self
            .order()
            .wanted_dead
            .filter(|_| !self.order().has_ended())
        {
            let again = What::Cancel {
                order_id: id,
                cause: wanted.cause,
            };
            assert_eq!(self.tell(again, 0, 0), Step::default());
        }
        assert_eq!(self.tell(What::Tick, 0, 0), Step::default());
        assert_eq!(self.key(), key);
    }
}

/// Every state that can be reached, each once.
fn search(bound: Bound) -> (usize, HashSet<String>) {
    let start = Node {
        account: match bound.side {
            Side::Buy => with_an_entry(bound.qty),
            Side::Sell => a_sell_of(bound.qty),
        },
        world: World::new(bound),
        unheard: bound.unheard,
        done: Vec::new(),
    };
    let most = bound.wishes.iter().map(|Terms(qty, _)| *qty).max();
    let executions = 0..most.unwrap_or(0).max(bound.qty) as usize;
    let wishes = bound.wishes.iter().copied();
    let actions: Vec<Action> = EVERY_ACTION
        .into_iter()
        .chain(executions.map(Action::ExecutionArrives))
        .chain(wishes.map(Action::OtherTermsAreWanted))
        .collect();
    let mut seen = HashSet::from([start.key()]);
    let mut states = HashSet::new();
    let mut way: Vec<(usize, Option<Action>)> = vec![(0, None)];
    let mut open = VecDeque::from([(0, start)]);
    while let Some((number, mut node)) = open.pop_front() {
        let mut found = Vec::new();
        let mut trail = Trail {
            way: &way,
            number,
            last: None,
        };
        node.check();
        states.insert(format!("{:?}", node.order().state));
        for action in &actions {
            trail.last = Some(*action);
            // The seed of the start is 1.
            if let Some(next) = node.after(*action, number as u64 + 2)
                && seen.insert(next.key())
            {
                found.push((*action, next));
            }
        }
        drop(trail);
        for (action, next) in found {
            way.push((number, Some(action)));
            open.push_back((way.len() - 1, next));
        }
    }
    (seen.len(), states)
}

/// Prints the actions up to a check that fails: the way there is what one needs to see.
struct Trail<'a> {
    way: &'a [(usize, Option<Action>)],
    number: usize,
    last: Option<Action>,
}

impl Drop for Trail<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let mut actions = Vec::from_iter(self.last);
            while let (before, Some(action)) = self.way[self.number] {
                actions.push(action);
                self.number = before;
            }
            actions.reverse();
            eprintln!("the way there: {actions:#?}");
        }
    }
}

/// The states of an order that nobody wants dead or changed.
const OF_A_NEW_ORDER: [&str; 12] = [
    "Created",
    "NotSent",
    "Submitting",
    "Acked",
    "Partial",
    "Filled",
    "Cancelled",
    "Expired",
    "Rejected(Permanent)",
    "Unknown(SubmitUnanswered)",
    "Unknown(ExecutionsMissing)",
    "Unknown(NotFound { attempt: 1 })",
];

const OF_A_CANCEL: [&str; 2] = ["CancelPending", "Unknown(CancelUnanswered)"];

const OF_A_CHANGE: [&str; 2] = ["ReplacePending", "Unknown(ChangeUnanswered)"];

/// Searches, and shows that it was not empty: every state of the rows was there and no other.
fn search_finds(bound: Bound, expected: &[&[&str]]) {
    let (count, states) = search(bound);
    println!("{count} states");
    let expected: HashSet<String> = expected.concat().into_iter().map(str::to_owned).collect();
    assert_eq!(states, expected);
}

#[test]
fn t_fsm_023_no_order_of_events_sends_twice_or_frees_what_can_still_fill() {
    let bound = Bound {
        side: Side::Buy,
        qty: 2,
        syncs: 1,
        unheard: 4,
        repeats: 1,
        causes: &[],
        changes: 0,
        wishes: &[],
    };
    search_finds(bound, &[&OF_A_NEW_ORDER]);
}

const STOP_THEN_OWNER: &[CancelCause] = &[CancelCause::PlatformStopping, CancelCause::Owner];

const A_CANCEL: Bound = Bound {
    side: Side::Buy,
    qty: 2,
    syncs: 0,
    unheard: 2,
    repeats: 0,
    causes: STOP_THEN_OWNER,
    changes: 0,
    wishes: &[],
};

#[test]
fn t_fsm_035_no_order_of_events_loses_a_cancel_or_sends_two_at_once() {
    search_finds(A_CANCEL, &[&OF_A_NEW_ORDER, &OF_A_CANCEL]);
}

/// Fewer contracts, the terms that it has, and more contracts, which an entry never gets.
const A_CHANGED_ENTRY: Bound = Bound {
    causes: &[CancelCause::Owner],
    changes: 1,
    wishes: &[Terms(1, 110), Terms(2, 120), Terms(3, 120)],
    ..A_CANCEL
};

/// More can have filled than the smaller total before the venue takes the change.
#[test]
fn t_fsm_361_no_order_of_events_lets_a_smaller_total_hide_a_fill() {
    let bound = Bound {
        qty: 3,
        causes: &[],
        wishes: &[Terms(1, 120)],
        ..A_CHANGED_ENTRY
    };
    search_finds(bound, &[&OF_A_NEW_ORDER, &OF_A_CHANGE]);
}

#[test]
fn t_fsm_146_no_order_of_events_counts_less_than_a_changed_entry_can_fill() {
    let expected: [&[&str]; 3] = [&OF_A_NEW_ORDER, &OF_A_CANCEL, &OF_A_CHANGE];
    search_finds(A_CHANGED_ENTRY, &expected);
}

/// More contracts, and the terms that it has.
const A_CHANGED_SELL: Bound = Bound {
    side: Side::Sell,
    qty: 1,
    wishes: &[Terms(2, 160), Terms(1, 160)],
    ..A_CHANGED_ENTRY
};

#[test]
fn t_fsm_146_no_order_of_events_counts_less_than_a_changed_sell_can_fill() {
    let expected: [&[&str]; 3] = [&OF_A_NEW_ORDER, &OF_A_CANCEL, &OF_A_CHANGE];
    search_finds(A_CHANGED_SELL, &expected);
}

/// More contracts and the way back: a word about the one change can come when the other has left.
const TWO_CHANGES: Bound = Bound {
    repeats: 1,
    causes: &[],
    changes: 2,
    ..A_CHANGED_SELL
};

#[test]
fn t_fsm_147_no_order_of_events_takes_the_answer_to_one_change_for_that_to_another() {
    search_finds(TWO_CHANGES, &[&OF_A_NEW_ORDER, &OF_A_CHANGE]);
}

/// The same with a message that comes twice, an order sync and other limits.
#[test]
#[ignore = "it takes minutes in a release build"]
fn t_fsm_146_the_deeper_searches() {
    let cancel = Bound {
        syncs: 1,
        repeats: 1,
        ..A_CANCEL
    };
    search_finds(cancel, &[&OF_A_NEW_ORDER, &OF_A_CANCEL]);
    let all: [&[&str]; 3] = [&OF_A_NEW_ORDER, &OF_A_CANCEL, &OF_A_CHANGE];
    let entry = Bound {
        repeats: 1,
        wishes: &[Terms(1, 110), Terms(2, 100)],
        ..A_CHANGED_ENTRY
    };
    search_finds(entry, &all);
    let sell = Bound {
        qty: 2,
        repeats: 1,
        wishes: &[Terms(1, 150), Terms(2, 150), Terms(3, 160)],
        ..A_CHANGED_SELL
    };
    search_finds(sell, &all);
    let two_changes = Bound {
        causes: &[CancelCause::Owner],
        wishes: &[Terms(2, 160), Terms(1, 160), Terms(2, 150)],
        ..TWO_CHANGES
    };
    search_finds(two_changes, &all);
}
