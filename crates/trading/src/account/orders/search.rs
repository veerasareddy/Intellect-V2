//! Every order of events up to a bound: the account against a model of its venue.
//!
//! The model holds what is true at the venue. The account only hears of it: late, twice or not at
//! all. Messages, answers to questions and executions each have a way of their own, and what comes
//! on one can overtake what is on another. Whatever happens, no command may leave that must not,
//! and the account may never count less than what the venue can still fill.

use super::super::tests::{
    BOUGHT, changed_at, raise_of, report, restarted_at, shown, step_at, terms, with_an_entry,
};
use super::super::tests::{MS, a_sell_of, corrected, execution, heard, reason};
use super::super::{Account, Refusal, Step, What};
use super::*;
use intellect_core::enums::Side;
use intellect_core::num::Qty;
use intellect_core::scope::VenueId;
use intellect_core::trading_types::{
    ConnectionChange, PositionReport, QuestionNo, RejectClass, ReportSource, VenueReport,
};
use std::collections::{HashSet, VecDeque};

impl Orders {
    /// Puts every order into a state that no input of this milestone's machine leads to.
    pub(in crate::account) fn put_into(&mut self, state: OrderState) {
        for order in &mut self.orders {
            order.known.put_into(state);
        }
    }

    /// Reads the records of a step and compares what each of them says that an order holds with
    /// what the order holds by then (30 §5). The tables see nothing but the record.
    pub(in crate::account) fn hold_what_is_said(&mut self, records: &[Record]) {
        for record in records {
            let subject = known::subject(&record.event);
            let held = |orders: &Self| Some(orders.get(subject?)?.reservation());
            let before = held(self);
            self.replay(record).unwrap();
            let (order_id, said) = match &record.event {
                Event::OrderCreated(it) => (it.order_id, it.reservation),
                Event::OrderAcked(it) => (it.order_id, it.reservation),
                Event::OrderUnknown(it) => (it.order_id, it.reservation),
                Event::OrderReplaceRequested(it) => (it.order_id, it.reservation),
                Event::OrderReplaced(it) => (it.order_id, it.reservation),
                Event::ExecutionConfirmed(now)
                | Event::ExecutionCorrected(ExecutionCorrected { now, .. }) => match &now.fact {
                    BrokerFact::Fill { order, .. } => (order.order_id, order.reservation),
                    _ => continue,
                },
                _ => {
                    // It names no amount, so it can only be an end, with which nothing is held.
                    let now = held(self);
                    let is_nothing = now.is_some_and(|now| now.micros() == 0);
                    assert!(is_nothing || now == before, "{:?}", record.event);
                    continue;
                }
            };
            let order = self.get(order_id).unwrap();
            let mut without = order.known.clone();
            without.change_never_left();
            // No record says that a raise was withdrawn, so a reader of the records holds more.
            let is_said = said == order.reservation() || said == without.reservation();
            assert!(is_said, "{:?}", record.event);
            if let Event::OrderUnknown(it) = &record.event {
                // As the comment at the field tells a reader to count. More can have filled than an
                // order was for.
                let known = &order.known;
                let increase = known.change.filter(|_| known.is_increase);
                let increase = increase.map_or(0, |terms| terms.qty.get());
                let open = it.counted_qty.max(increase);
                let open = open.saturating_sub(order.filled_qty());
                assert_eq!(open, order.open_qty(), "{it:?}");
            }
        }
    }
}

/// How far a search goes.
#[derive(Clone, Copy)]
struct Bound {
    side: Side,
    /// The contracts of the order. Each fills by itself.
    qty: u32,
    /// How many messages about the order can be on their way at once.
    unheard: usize,
    /// While so many questions for the order are open, time leads to no other one.
    questions: usize,
    /// Why somebody wants the order dead, each once and in this order.
    causes: &'static [CancelCause],
    /// Which other terms are asked for.
    wishes: &'static [Terms],
    /// The count of the venue at the end still names what it has taken back.
    names_what_it_took: bool,
    often: Often,
}

/// How often it can happen.
#[derive(Clone, Copy, Debug)]
struct Often {
    /// The order sync asks without a reason.
    syncs: u8,
    /// The connection is lost, with every question that is open.
    losses: u8,
    /// The engine starts anew.
    restarts: u8,
    /// A message or an answer comes twice.
    repeats: u8,
    /// A question or its answer is lost, and the connection stays.
    unanswered: u8,
    /// Other terms are asked for.
    changes: u8,
    /// The venue takes an execution back.
    corrections: u8,
}

/// No more than so many are on their way to the venue at once: a cancel without an answer leads to
/// another one, and so on without end.
const MOST_COMMANDS: usize = 2;

const NEVER: Often = Often {
    syncs: 0,
    losses: 0,
    restarts: 0,
    repeats: 0,
    unanswered: 0,
    changes: 0,
    corrections: 0,
};

/// The quantity, and the limit in cents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Terms(u32, i64);

/// What is true at the venue, and what is on its way there and back.
#[derive(Clone, Debug)]
struct World {
    side: Side,
    /// Commands on their way to the venue, oldest first.
    sent: VecDeque<Sent>,
    order: AtVenue,
    /// Every contract that has ever filled.
    fills: Vec<Fill>,
    /// The contracts that the venue does not work again after it took them back.
    void: u32,
    /// What the venue has said about the order and nobody has heard yet, oldest first.
    said: VecDeque<Said>,
    /// The answers to questions about it, in the same way.
    answers: VecDeque<Said>,
    /// A cancel can be on its way although the account may send another: it had no answer in time,
    /// or one refusal came twice. That has no name, so the second one is taken for that of the next
    /// cancel.
    a_cancel_is_forgotten: bool,
    /// The questions for the order and for the executions that the venue has not answered, oldest
    /// first.
    order_asked: VecDeque<Question>,
    history_asked: VecDeque<QuestionNo>,
    /// The newest question for the positions, until it is answered.
    positions_asked: Option<QuestionNo>,
    has_settled: bool,
    /// As in the bound.
    questions: usize,
    names_what_it_took: bool,
    /// What can still happen.
    left: Often,
    causes_left: &'static [CancelCause],
    is_wanted_dead: bool,
}

/// One contract that has filled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fill {
    /// The limit at that moment.
    cents: i64,
    /// The venue has taken it back.
    is_void: bool,
    heard: Heard,
}

/// What the account was told of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Heard {
    Nothing,
    ItFilled,
    ItIsVoid,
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
struct Question {
    no: QuestionNo,
    /// It left before the venue had to have the order.
    is_early: bool,
}

#[derive(Clone, Copy, Debug)]
struct Said {
    word: Word,
    filled: u32,
    /// The question that it answers.
    answer_to: Option<QuestionNo>,
    /// It is in the list of every order, and no answer to a question about this one.
    is_listed: bool,
}

/// What a question is for that is lost.
#[derive(Clone, Copy, Debug)]
enum For {
    Order,
    Executions,
    Positions,
}

#[derive(Clone, Copy, Debug)]
enum Word {
    Order(AtVenue),
    /// It never accepted the order.
    NeverAccepted,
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
    AMessageIsLost,
    /// The oldest question for this never gets an answer.
    NoAnswerComes(For),
    ExecutionArrives(usize),
    /// The venue takes the execution back, and works the contract again or not.
    TheVenueTakesBack {
        number: usize,
        works_again: bool,
    },
    CorrectionArrives(usize),
    /// The venue answers a question about the order, the oldest one or the newest first, or about
    /// every execution. When it was asked too early, it can deny an order that is still on its way.
    OrderIsAnswered,
    TheNewestQuestionIsAnswered,
    TheAnswerDoesNotNameIt,
    TheVenueDeniesIt,
    HistoryIsAnswered,
    /// The broker says what it holds.
    PositionsAreAnswered,
    OrderSync,
    /// The connection is lost, and the venue is signed in again.
    ConnectionIsLost,
    Restart,
}

const EVERY_ACTION: [Action; 29] = [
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
    Action::AMessageIsLost,
    Action::NoAnswerComes(For::Order),
    Action::NoAnswerComes(For::Executions),
    Action::NoAnswerComes(For::Positions),
    Action::OrderIsAnswered,
    Action::TheNewestQuestionIsAnswered,
    Action::TheAnswerDoesNotNameIt,
    Action::TheVenueDeniesIt,
    Action::HistoryIsAnswered,
    Action::PositionsAreAnswered,
    Action::OrderSync,
    Action::ConnectionIsLost,
    Action::Restart,
];

#[derive(Clone)]
struct Node {
    account: Account,
    /// The orders as the records alone tell them.
    replayed: Orders,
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
    /// The owner wants them for an entry, or the engine for a sell of its own.
    OtherTerms(OrderId, u32, i64),
    Restart,
    /// What the broker holds, by now.
    Positions,
    /// Nothing yet: the order sync has asked for every order, and the venue has made its list.
    Sync,
}

impl World {
    fn new(bound: Bound) -> Self {
        Self {
            side: bound.side,
            sent: VecDeque::new(),
            order: AtVenue::NeverSeen,
            fills: Vec::new(),
            void: 0,
            said: VecDeque::new(),
            answers: VecDeque::new(),
            a_cancel_is_forgotten: false,
            order_asked: VecDeque::new(),
            history_asked: VecDeque::new(),
            positions_asked: None,
            has_settled: false,
            questions: bound.questions,
            names_what_it_took: bound.names_what_it_took,
            left: bound.often,
            causes_left: bound.causes,
            is_wanted_dead: false,
        }
    }

    /// The contracts that have filled and that the venue has not taken back.
    fn filled(&self) -> u32 {
        self.fills.iter().filter(|fill| !fill.is_void).count() as u32
    }

    /// The contracts of an order that the venue does not work any more, for one reason or another.
    fn done(&self) -> u32 {
        self.filled() + self.void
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
            AtVenue::Working(Terms(qty, _)) => qty.max(on_its_way) - self.done(),
            AtVenue::Over(_) => 0,
        }
    }

    /// What an entry can still cost beside what the account was told of, in dollars.
    fn can_cost(&self) -> i64 {
        let untold = self
            .fills
            .iter()
            .map(|fill| match (fill.is_void, fill.heard) {
                (false, Heard::Nothing) => fill.cents,
                // What the account takes for filled can fill again.
                (true, Heard::ItFilled) => -fill.cents,
                _ => 0,
            });
        let left = |Terms(qty, cents)| i64::from(qty.saturating_sub(self.done())) * cents;
        let on_its_way = self.sent.iter().map(|sent| match sent {
            Sent::Place(terms) | Sent::Replace(terms) => left(*terms),
            Sent::Cancel => 0,
        });
        let on_its_way = on_its_way.max().unwrap_or(0);
        let left = match self.order {
            AtVenue::NeverSeen => on_its_way,
            AtVenue::Working(terms) => left(terms).max(on_its_way),
            AtVenue::Over(_) => 0,
        };
        untold.sum::<i64>() + left
    }

    fn way(&mut self, source: ReportSource) -> &mut VecDeque<Said> {
        match source {
            ReportSource::Stream => &mut self.said,
            ReportSource::Query => &mut self.answers,
        }
    }

    fn says(&mut self, word: Word) {
        self.answers(None, word, false);
    }

    fn answers(&mut self, answer_to: Option<QuestionNo>, word: Word, is_listed: bool) {
        let filled = if self.names_what_it_took {
            self.fills.len() as u32
        } else {
            self.filled()
        };
        let source = match answer_to {
            None => ReportSource::Stream,
            Some(_) => ReportSource::Query,
        };
        self.way(source).push_back(Said {
            word,
            filled,
            answer_to,
            is_listed,
        });
    }

    /// Nothing that was asked or answered before gets through any more.
    fn loses_every_question(&mut self) {
        self.answers.clear();
        self.order_asked.clear();
        self.history_asked.clear();
        self.positions_asked = None;
    }

    /// What a step asks for is open until it is answered.
    fn is_asked_for(&mut self, step: &Step) {
        let is_early = !self.has_settled;
        for query in &step.queries {
            match query {
                VenueQuery::Order { no, .. } => {
                    self.order_asked.push_back(Question { no: *no, is_early });
                }
                VenueQuery::Executions { no, .. } => self.history_asked.push_back(*no),
                VenueQuery::Positions { no, .. } => self.positions_asked = Some(*no),
                _ => panic!("{query:?}"),
            }
        }
    }

    /// The numbers of the answers that can still come, each once and in their order.
    fn can_be_answered(&self) -> Vec<QuestionNo> {
        let of_the_order = self.order_asked.iter().map(|question| question.no);
        let on_their_way = self.answers.iter().filter_map(|said| said.answer_to);
        let others = self
            .history_asked
            .iter()
            .copied()
            .chain(self.positions_asked);
        let mut all: Vec<_> = of_the_order.chain(on_their_way).chain(others).collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    fn turns(&mut self, order: AtVenue) {
        self.order = order;
        self.says(Word::Order(order));
    }

    /// The venue does what the oldest command asks for. `None` when it cannot.
    fn takes(&mut self) -> Option<()> {
        let works = matches!(self.order, AtVenue::Working(_));
        match self.sent.pop_front()? {
            Sent::Place(terms) => self.turns(AtVenue::Working(terms)),
            Sent::Cancel if works => self.turns(AtVenue::Over(End::Cancelled)),
            Sent::Replace(terms) if works => {
                self.turns(AtVenue::Working(terms));
                if terms.0 <= self.done() {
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
                // Only the approval of an entry or of its raise ends.
                let is_new = self.side == Side::Buy && order.known.is_created();
                if late && !is_new && !is_a_raise(order) {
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
            Action::SomebodyWantsItDead if order.known.has_ended() => return None,
            Action::SomebodyWantsItDead => {
                let (cause, left) = self.causes_left.split_first()?;
                self.causes_left = left;
                self.is_wanted_dead = true;
                return Some(Told::What(What::Cancel {
                    order_id: order.id(),
                    cause: *cause,
                }));
            }
            Action::OtherTermsAreWanted(_) if order.known.has_ended() => return None,
            Action::OtherTermsAreWanted(Terms(qty, cents)) => {
                self.left.changes = self.left.changes.checked_sub(1)?;
                let terms = terms(self.side, qty, cents);
                if order.is_raised_by(terms) {
                    let approved = raise_of(order, qty, cents, 0);
                    return Some(Told::What(What::Raise(approved)));
                }
                return Some(Told::OtherTerms(order.id(), qty, cents));
            }
            Action::TimePasses => {
                let waits = |wanted: &WantedDead| wanted.not_before.0 > 0;
                let has_a_wait = order.answer_by.is_some()
                    || order.wanted_dead.as_ref().is_some_and(waits)
                    || order.known.is_unknown();
                // Every wait that is over leads to another question.
                let open = self.order_asked.len() + self.answers.len();
                let open = open.max(self.history_asked.len());
                if !has_a_wait || open >= self.questions {
                    return None;
                }
                return Some(Told::Late(What::Tick));
            }
            Action::CommandArrives => self.takes()?,
            Action::CommandIsRefused => match self.sent.pop_front()? {
                Sent::Place(_) => self.turns(AtVenue::Over(End::Rejected)),
                Sent::Cancel => self.says(Word::CancelRefused),
                Sent::Replace(_) => self.says(Word::ChangeRefused),
            },
            Action::CommandIsLost => {
                self.sent.pop_front()?;
            }
            Action::OneContractFills => {
                let AtVenue::Working(Terms(qty, cents)) = self.order else {
                    return None;
                };
                self.fills.push(Fill {
                    cents,
                    is_void: false,
                    heard: Heard::Nothing,
                });
                if self.done() == qty {
                    self.turns(AtVenue::Over(End::Filled));
                }
            }
            Action::TheVenueTakesBack {
                number,
                works_again,
            } => {
                let fill = self.fills.get_mut(number).filter(|fill| !fill.is_void)?;
                self.left.corrections = self.left.corrections.checked_sub(1)?;
                fill.is_void = true;
                self.void += u32::from(!works_again);
                if let (AtVenue::Over(_), true) = (self.order, works_again) {
                    let Terms(_, cents) = in_short(&order.known.terms);
                    self.turns(AtVenue::Working(Terms(self.done() + 1, cents)));
                }
            }
            Action::TheVenueEndsIt(end) => {
                let AtVenue::Working(_) = self.order else {
                    return None;
                };
                self.turns(AtVenue::Over(end));
            }
            Action::AMessageIsLost => {
                self.said.pop_front()?;
            }
            Action::NoAnswerComes(of) => {
                self.left.unanswered = self.left.unanswered.checked_sub(1)?;
                match of {
                    For::Order => self.order_asked.pop_front().map(|question| question.no),
                    For::Executions => self.history_asked.pop_front(),
                    For::Positions => self.positions_asked.take(),
                }?;
            }
            Action::ConnectionIsLost => {
                self.left.losses = self.left.losses.checked_sub(1)?;
                self.loses_every_question();
                let venue = VenueId::Ibkr;
                let change = ConnectionChange::SignedIn;
                return Some(Told::What(heard(VenueReport::Connection { venue, change })));
            }
            Action::Restart => {
                self.left.restarts = self.left.restarts.checked_sub(1)?;
                self.loses_every_question();
                self.said.clear();
                return Some(Told::Restart);
            }
            Action::Arrives { way, again } => {
                let said = *self.way(way).front()?;
                if again {
                    self.left.repeats = self.left.repeats.checked_sub(1)?;
                    self.a_cancel_is_forgotten |= matches!(said.word, Word::CancelRefused);
                } else {
                    self.way(way).pop_front();
                }
                let report = self.in_words(order.id(), said);
                if !said.is_listed {
                    return Some(Told::What(heard(VenueReport::Order(report))));
                }
                let account = report.account.clone();
                let mut orders = vec![report];
                orders.retain(|report| report.status != ReportedStatus::NotFound);
                return Some(Told::What(heard(VenueReport::Orders {
                    answer_to: said.answer_to?,
                    account,
                    orders,
                })));
            }
            Action::ExecutionArrives(number) => {
                let fill = self.fills.get_mut(number)?;
                if fill.heard != Heard::Nothing {
                    return None;
                }
                fill.heard = Heard::ItFilled;
                let report = VenueReport::Execution(self.numbered(number, false));
                return Some(Told::What(heard(report)));
            }
            Action::CorrectionArrives(number) => {
                let fill = self.fills.get_mut(number).filter(|fill| fill.is_void)?;
                if mem::replace(&mut fill.heard, Heard::ItIsVoid) == Heard::ItIsVoid {
                    return None;
                }
                let report = VenueReport::Execution(self.numbered(number, true));
                return Some(Told::What(heard(report)));
            }
            Action::OrderIsAnswered => {
                let question = self.order_asked.pop_front()?;
                self.answers(Some(question.no), Word::Order(self.order), false);
            }
            Action::TheNewestQuestionIsAnswered => {
                let question = self.order_asked.pop_back()?;
                self.answers(Some(question.no), Word::Order(self.order), false);
            }
            Action::TheAnswerDoesNotNameIt => {
                let question = self.order_asked.pop_front()?;
                self.answers(Some(question.no), Word::Order(AtVenue::NeverSeen), false);
            }
            Action::TheVenueDeniesIt => {
                let question = self.order_asked.pop_front()?;
                let was_placed = |sent: &Sent| matches!(sent, Sent::Place(_));
                let is_seen = self.order != AtVenue::NeverSeen;
                if !question.is_early && (is_seen || self.sent.iter().any(was_placed)) {
                    return None;
                }
                self.answers(Some(question.no), Word::NeverAccepted, false);
            }
            Action::HistoryIsAnswered => {
                let question = self.history_asked.pop_front()?;
                for fill in &mut self.fills {
                    fill.heard = if fill.is_void {
                        Heard::ItIsVoid
                    } else {
                        Heard::ItFilled
                    };
                }
                return Some(Told::What(heard(self.history(question))));
            }
            Action::PositionsAreAnswered => {
                order.inquiry.asks_for_positions().then_some(())?;
                return Some(Told::Positions);
            }
            Action::OrderSync => {
                self.left.syncs = self.left.syncs.checked_sub(1)?;
                return Some(Told::Sync);
            }
        }
        Some(Told::Nothing)
    }

    fn numbered(&self, number: usize, is_void: bool) -> ExecutionReport {
        let filled = ExecutionReport {
            side: self.side,
            ..execution(&number.to_string(), 1)
        };
        if is_void {
            corrected(&filled, 2, 0)
        } else {
            filled
        }
    }

    fn history(&self, answer_to: QuestionNo) -> VenueReport {
        let fills = self.fills.iter().enumerate();
        VenueReport::Executions {
            answer_to,
            account: execution("0", 1).key.account().clone(),
            since: TsNs(0),
            executions: fills
                .map(|(number, fill)| self.numbered(number, fill.is_void))
                .collect(),
        }
    }

    /// What the broker holds of the contract, in the answer to the question `no`.
    fn positions(&self, no: QuestionNo) -> VenueReport {
        let ExecutionReport { key, contract, .. } = execution("0", 1);
        let fills = self.fills.iter().filter(|fill| !fill.is_void);
        let filled = i64::try_from(fills.count()).unwrap();
        let held = match self.side {
            Side::Buy => filled,
            Side::Sell => i64::from(BOUGHT) - filled,
        };
        let position = PositionReport {
            contract,
            qty: Qty::new(held),
            avg_cost: None,
        };
        VenueReport::Positions {
            answer_to: Some(no),
            account: key.account().clone(),
            positions: vec![position],
        }
    }

    fn in_words(&self, order_id: OrderId, said: Said) -> OrderReport {
        let filled = i64::from(said.filled);
        let answer_to = said.answer_to.filter(|_| !said.is_listed);
        let status = match said.word {
            Word::Order(AtVenue::Working(Terms(qty, cents))) => {
                let terms = terms(self.side, qty, cents);
                return OrderReport {
                    answer_to,
                    ..shown(order_id, ReportSource::Stream, terms, filled)
                };
            }
            Word::Order(AtVenue::NeverSeen) => ReportedStatus::NotFound,
            Word::Order(AtVenue::Over(End::Filled)) => ReportedStatus::Filled,
            Word::Order(AtVenue::Over(End::Cancelled)) => ReportedStatus::Cancelled,
            Word::Order(AtVenue::Over(End::Rejected)) => ReportedStatus::Rejected {
                class: RejectClass::Permanent,
                reason: reason(),
            },
            Word::Order(AtVenue::Over(End::Expired)) => ReportedStatus::Expired,
            Word::NeverAccepted => ReportedStatus::NotAccepted,
            Word::CancelRefused => ReportedStatus::CancelRefused,
            Word::ChangeRefused => ReportedStatus::ChangeRefused,
        };
        OrderReport {
            answer_to,
            ..report(order_id, status, filled)
        }
    }
}

/// Whether the approval of a raise waits for its release.
fn is_a_raise(order: &Order) -> bool {
    let held = order.held.as_ref().map(|held| held.command);
    matches!(held, Some(Waiting::Change { expires_at, .. }) if expires_at.is_some())
}

pub(super) fn in_short(terms: &OrderTerms) -> Terms {
    let OrderPrice::Limit(limit) = terms.price else {
        panic!("{terms:?}");
    };
    Terms(terms.qty.get(), limit.micros() / 10_000)
}

impl Node {
    /// The one that is searched. The trade of a sell has bought before, with an order that is done.
    fn order(&self) -> &Order {
        self.account.orders.orders.last().unwrap()
    }

    /// Everything that decides what can come next, and no id. A new field has to be named here.
    fn key(&self) -> String {
        let Order {
            known,
            new_ids,
            held,
            answer_by,
            asked,
            wanted_dead,
            ended_at,
            // The venue here gives no id. The quantities that it has shown are read by the cover and
            // the room for a sell alone, and here there is room for every one.
            names,
            inquiry,
            // No order here is of a strategy.
            time_to_fill: _,
            left_at: _,
            // It says only what an answer of an earlier time was.
            ended_beside_its_watch: _,
        } = self.order();
        assert!(new_ids.is_empty() && ended_at.is_none());
        // Every later question has a higher number than all of these. So of a number only this
        // decides anything: which of the answers that can still come are later.
        let can_come = self.world.can_be_answered();
        let rank = |no: QuestionNo| can_come.iter().filter(|it| **it <= no).count();
        // The ledger follows from the executions that the order has counted.
        let held = held.as_ref().map(|held| held.command);
        let wanted_dead = wanted_dead.map(|wanted| (wanted.wish.cause, wanted.not_before));
        let asked = (asked.map(rank), rank(self.account.orders.listed.0));
        let exposure = self.order().exposure();
        let inquiry = inquiry.key(rank, &self.account.trades, &exposure);
        let held = (held, names.refusal.is_some());
        let account = (known.key(), held, answer_by, asked, wanted_dead, inquiry);
        let World {
            side: _,
            sent,
            order,
            fills,
            void,
            said,
            answers,
            a_cancel_is_forgotten,
            order_asked,
            history_asked,
            positions_asked,
            has_settled,
            questions: _,
            names_what_it_took: _,
            left,
            causes_left,
            is_wanted_dead: _,
        } = &self.world;
        let way = |way: &VecDeque<Said>| -> Vec<_> {
            let said = way.iter();
            said.map(|it| (it.word, it.filled, it.answer_to.map(rank), it.is_listed))
                .collect()
        };
        let ways = (way(said), way(answers), a_cancel_is_forgotten);
        let of_the_order = order_asked.iter().map(|it| (rank(it.no), it.is_early));
        let of_the_history = history_asked.iter().map(|no| rank(*no));
        let asked = (
            of_the_order.collect::<Vec<_>>(),
            of_the_history.collect::<Vec<_>>(),
            positions_asked.map(rank),
            has_settled,
        );
        let left = (left, causes_left.len());
        format!("{account:?} {sent:?} {order:?} {fills:?} {void} {ways:?} {asked:?} {left:?}")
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
        if let Told::Sync = told {
            let last = &mut next.account.asked.last;
            last.0 += 1;
            let shown = Word::Order(next.world.order);
            next.world.answers(Some(*last), shown, true);
        }
        let (step, at) = match told {
            Told::Nothing | Told::Sync => {
                let unheard = next.world.said.len() + next.world.answers.len();
                return (unheard <= self.unheard).then_some(next);
            }
            Told::What(what) => (next.tell(what, 0, seed), 0),
            Told::Late(what) => {
                let late = 1_000_000 * MS;
                (next.tell(what, late, seed), late)
            }
            Told::OtherTerms(order_id, qty, cents) => {
                let account = next.account.clone();
                let (account, step) = changed_at(account, (order_id, qty, cents), seed);
                next.account = account;
                (step, 0)
            }
            Told::Restart => {
                let account = Account {
                    orders: next.replayed.clone(),
                    trades: next.account.trades.by_the_records(),
                    protection: next.account.protection.clone(),
                    ..Account::new(next.account.account.clone())
                };
                let (account, step) = restarted_at(account, 0, seed);
                next.account = account;
                (step, 0)
            }
            Told::Positions => {
                // Until no question for them is open.
                let mut all = Step::default();
                while let Some(no) = next.world.positions_asked.take() {
                    let step = next.tell(heard(next.world.positions(no)), 0, seed);
                    next.world.is_asked_for(&step);
                    all.records.extend(step.records);
                    all.commands.extend(step.commands);
                }
                (all, 0)
            }
        };
        let is_too_late = matches!(action, Action::Release { late: true }) && is_a_raise(before);
        assert!(!is_too_late || step.refused.is_some() && step.commands.is_empty());
        if step.refused.is_some() && !is_too_late {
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
        next.world.has_settled |= at > 0;
        next.world.is_asked_for(&step);
        next.records_tell_the_state(before, &step);
        if next.world.sent.len() > MOST_COMMANDS {
            return None;
        }
        let is_open = next.world.sent.contains(&Sent::Cancel);
        let waits = next.order().state() == OrderState::CancelPending;
        next.world.a_cancel_is_forgotten |= is_open && !waits;
        let order = next.account.orders.orders.last_mut().unwrap();
        // A wait is over or it is not. When it began decides nothing.
        order.answer_by = order.answer_by.map(|_| MonoNs(1));
        order.inquiry.has_waited_until(at);
        if let Some(wanted) = &mut order.wanted_dead {
            wanted.not_before = MonoNs(i64::from(wanted.not_before.0 > at));
        }
        Some(next)
    }

    /// Judges a command by what was known before it left, and sends it on its way.
    fn leaves(&mut self, before: &Order, command: &VenueCommand) {
        let sent = match command {
            VenueCommand::Place { terms, .. } => {
                assert!(before.known.is_created(), "it leaves once");
                assert!(!self.world.is_wanted_dead, "somebody wanted it dead");
                Sent::Place(in_short(terms))
            }
            VenueCommand::Cancel { .. } => {
                assert!(before.known.is_settled());
                let is_alone = !self.world.sent.contains(&Sent::Cancel);
                assert!(is_alone || self.world.a_cancel_is_forgotten, "two at once");
                Sent::Cancel
            }
            VenueCommand::Replace { terms, .. } => {
                assert!(before.known.is_settled() && before.sent_change().is_none());
                assert!(!self.world.is_wanted_dead, "somebody wanted it dead");
                let is_change = |sent: &Sent| matches!(sent, Sent::Replace(_));
                assert!(!self.world.sent.iter().any(is_change), "two at once");
                Sent::Replace(in_short(terms))
            }
        };
        self.world.sent.push_back(sent);
    }

    /// The journal has to give the same order after a restart.
    fn records_tell_the_state(&mut self, before: &Order, step: &Step) {
        for record in &step.records {
            self.replayed.replay(record).unwrap();
        }
        let read = self.replayed.orders.last().unwrap();
        let order = self.order();
        let (mut read, mut known) = (read.known.clone(), order.known.clone());
        // That a command has left has no record of its own, and that one was withdrawn neither.
        if let OrderState::CancelPending | OrderState::ReplacePending = known.state {
            assert!(read.is_settled() || read.state == known.state);
            known.has_left(read.state);
        }
        if known.change.is_none() {
            assert!(read.open_qty() >= known.open_qty());
            assert!(read.reservation().micros() >= known.reservation().micros());
            if known.is_raised() {
                read.change_is_gone();
            } else {
                read.change_never_left();
            }
        }
        assert_eq!(read, known);
        let holds = step
            .records
            .iter()
            .rev()
            .find_map(|record| match &record.event {
                Event::OrderAcked(acked) => Some(acked.reservation),
                Event::OrderReplaceRequested(requested) => Some(requested.reservation),
                Event::OrderReplaced(replaced) => Some(replaced.reservation),
                Event::OrderUnknown(unknown) => Some(unknown.reservation),
                Event::ExecutionConfirmed(now)
                | Event::ExecutionCorrected(ExecutionCorrected { now, .. }) => match &now.fact {
                    BrokerFact::Fill { order, .. } => Some(order.reservation),
                    _ => None,
                },
                _ => None,
            });
        assert_eq!(
            holds.unwrap_or_else(|| order.reservation()),
            order.reservation()
        );
        // What it holds is given back with each end, and once.
        let mut is_over = before.known.is_over();
        for record in &step.records {
            match &record.event {
                Event::RiskReservationReleased(_) => {
                    assert!(!is_over);
                    is_over = true;
                }
                Event::OrderAcked(_) | Event::OrderUnknown(_) => is_over = false,
                Event::ExecutionConfirmed(now) => {
                    let is_partial = |fact: &BrokerFact| {
                        matches!(fact, BrokerFact::Fill { order, .. }
                            if order.state == OrderState::Partial)
                    };
                    is_over &= !is_partial(&now.fact);
                }
                _ => {}
            }
        }
        assert_eq!(is_over, order.known.is_over());
    }

    /// What holds in every state.
    fn check(&mut self) {
        let (world, order) = (&self.world, self.order());
        let told = world
            .fills
            .iter()
            .filter(|fill| fill.heard == Heard::ItFilled);
        let told = told.count() as u32;
        assert_eq!(order.filled_qty(), told, "every execution once");
        // Until the account has heard that one is taken back, it stands for the contract that the
        // venue works again.
        let can_be = world.filled() + world.can_fill();
        assert!(told + order.open_qty() >= can_be, "{can_be} can fill");
        if world.side == Side::Buy {
            let can_cost = i128::from(world.can_cost()) * 1_000_000;
            let held = order.reservation().micros();
            assert!(held >= can_cost, "{held} for {can_cost}");
        }
        let state = order.state();
        let ended = order.known.has_ended();
        // What the venue took back can have filled again before it has said how the order stands.
        let has_void = world.fills.iter().any(|fill| fill.is_void);
        assert!(ended || order.open_qty() > 0 || has_void);
        assert!(!ended || order.open_qty() == 0);
        let holds = order.reservation().micros() > 0;
        assert_eq!(holds, order.open_qty() > 0 && world.side == Side::Buy);
        if state == OrderState::Filled {
            let void = world.fills.iter().filter(|fill| fill.is_void);
            assert!(told + void.count() as u32 >= order.known.terms.qty.get());
        }
        if let OrderState::NotSent | OrderState::NotAccepted = state {
            assert!(matches!(world.order, AtVenue::NeverSeen) && world.sent.is_empty());
        }
        let owes_an_answer = matches!(
            state,
            OrderState::Submitting | OrderState::CancelPending | OrderState::ReplacePending
        );
        assert_eq!(order.answer_by.is_some(), owes_an_answer);
        // What somebody wants dead is not forgotten, and nothing but a refusal delays it. An order
        // that came back is wanted dead by the engine itself.
        let came_back = order.known.came_back;
        let is_back = came_back && order.known.rested_on.is_none();
        let is_wanted = order.wanted_dead.is_some();
        assert!(ended || is_wanted || !(world.is_wanted_dead || is_back));
        assert!(ended || !is_wanted || world.is_wanted_dead || came_back);
        if let Some(wanted) = order.wanted_dead.filter(|_| order.known.is_settled()) {
            let held = order.held.as_ref().map(|held| held.command);
            let cause = wanted.wish.cause;
            let is_decided =
                matches!(held, Some(Waiting::Cancel { cause: held, .. }) if held == cause);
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
        for (number, fill) in self.world.fills.clone().into_iter().enumerate() {
            let known: &[bool] = match fill.heard {
                Heard::Nothing => &[],
                Heard::ItFilled => &[false],
                Heard::ItIsVoid => &[false, true],
            };
            for is_void in known {
                let again = VenueReport::Execution(self.world.numbered(number, *is_void));
                assert_eq!(self.tell(heard(again), 0, 0), Step::default());
            }
        }
        // Nobody has asked this question, or it was on a connection of before.
        for status in [ReportedStatus::NotFound, ReportedStatus::NotAccepted] {
            let denied = OrderReport {
                answer_to: Some(QuestionNo(0)),
                ..report(id, status, 0)
            };
            let denied = heard(VenueReport::Order(denied));
            assert_eq!(self.tell(denied, 0, 0), Step::default());
        }
        let nothing = VenueReport::Orders {
            answer_to: QuestionNo(0),
            account: self.account.account.clone(),
            orders: vec![],
        };
        assert_eq!(self.tell(heard(nothing), 0, 0), Step::default());
        // While a change waits for its answer, such a message is a reason to ask (T-FSM-232).
        if self.order().state() != OrderState::ReplacePending {
            let unlisted = VenueReport::Order(report(id, ReportedStatus::Unlisted, 0));
            assert_eq!(self.tell(heard(unlisted), 0, 0), Step::default());
        }
        if let Some(wanted) = self
            .order()
            .wanted_dead
            .filter(|_| !self.order().known.has_ended())
        {
            let again = What::Cancel {
                order_id: id,
                cause: wanted.wish.cause,
            };
            assert_eq!(self.tell(again, 0, 0), Step::default());
        }
        assert_eq!(self.tell(What::Tick, 0, 0), Step::default());
        assert_eq!(self.key(), key);
    }
}

/// Every state that can be reached, each once.
fn search(bound: Bound) -> (usize, HashSet<String>) {
    let account = match bound.side {
        Side::Buy => with_an_entry(bound.qty),
        Side::Sell => a_sell_of(bound.qty),
    };
    let mut replayed = account.orders.clone();
    // No record brings a held command back.
    replayed
        .orders
        .iter_mut()
        .for_each(|order| order.held = None);
    let start = Node {
        replayed,
        account,
        world: World::new(bound),
        unheard: bound.unheard,
        done: Vec::new(),
    };
    let most = bound.wishes.iter().map(|Terms(qty, _)| *qty).max();
    let most = most.unwrap_or(0).max(bound.qty) + u32::from(bound.often.corrections);
    let takes_back = |number, works_again| Action::TheVenueTakesBack {
        number,
        works_again,
    };
    let of_an_execution = |number| {
        [
            Action::ExecutionArrives(number),
            Action::CorrectionArrives(number),
            takes_back(number, false),
            takes_back(number, true),
        ]
    };
    let wishes = bound.wishes.iter().copied();
    let actions: Vec<Action> = EVERY_ACTION
        .into_iter()
        .chain((0..most as usize).flat_map(of_an_execution))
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
        states.insert(match node.order().state() {
            OrderState::Unknown(UnknownCause::NotFound { .. }) => "Unknown(NotFound)".to_owned(),
            state => format!("{state:?}"),
        });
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
const OF_AN_ORDER: [&str; 13] = [
    "Created",
    "NotSent",
    "Submitting",
    "Acked",
    "Partial",
    "Filled",
    "Cancelled",
    "Expired",
    "Rejected(Permanent)",
    "NotAccepted",
    "Unknown(SubmitUnanswered)",
    "Unknown(ExecutionsMissing)",
    "Unknown(NotFound)",
];

/// Also of an order that comes back, which the engine cancels itself.
const OF_A_CANCEL: [&str; 2] = ["CancelPending", "Unknown(CancelUnanswered)"];

const OF_A_RESTART: [&str; 2] = ["Unknown(PossiblySent)", "Unknown(Restarted)"];

/// It ended with less than it was for, and more has filled after that (T-FSM-369).
const OF_A_LARGER_ONE: [&str; 1] = ["Unknown(ChangeUnanswered)"];

const OF_A_CHANGE: [&str; 2] = ["ReplacePending", "Unknown(ChangeUnanswered)"];

/// Searches, and shows that it was not empty: every state of the rows was there and no other.
fn search_finds(bound: Bound, expected: &[&[&str]]) {
    let (count, states) = search(bound);
    println!("{count} states");
    let expected: HashSet<String> = expected.concat().into_iter().map(str::to_owned).collect();
    assert_eq!(states, expected);
}

const AN_ENTRY: Bound = Bound {
    side: Side::Buy,
    qty: 2,
    unheard: 2,
    questions: 1,
    causes: &[],
    wishes: &[],
    names_what_it_took: false,
    often: NEVER,
};

#[test]
fn t_fsm_023_no_order_of_events_sends_twice_or_frees_what_can_still_fill() {
    let often = Often {
        repeats: 1,
        ..NEVER
    };
    let bound = Bound { often, ..AN_ENTRY };
    search_finds(bound, &[&OF_AN_ORDER, &OF_A_CANCEL]);
}

/// The order sync asks, and the connection is lost with whatever is open.
#[test]
fn t_fsm_141_no_order_of_events_ends_an_order_on_an_answer_that_leaves_it_out() {
    let often = Often {
        syncs: 1,
        losses: 1,
        ..NEVER
    };
    let bound = Bound { often, ..AN_ENTRY };
    search_finds(bound, &[&OF_AN_ORDER, &OF_A_CANCEL]);
}

/// One answer never comes, and one word or answer comes twice.
#[test]
fn t_fsm_141_no_order_of_events_takes_an_answer_for_that_to_another_question() {
    let often = Often {
        unanswered: 1,
        repeats: 1,
        ..NEVER
    };
    let bound = Bound { often, ..AN_ENTRY };
    search_finds(bound, &[&OF_AN_ORDER, &OF_A_CANCEL]);
}

/// The engine starts anew at every step of the way.
#[test]
fn t_fsm_145_no_order_of_events_counts_less_after_a_restart() {
    let often = Often {
        restarts: 1,
        ..NEVER
    };
    let bound = Bound { often, ..AN_ENTRY };
    search_finds(bound, &[&OF_AN_ORDER, &OF_A_CANCEL, &OF_A_RESTART]);
}

/// The venue takes an execution back, and works the contract again or not.
const A_CORRECTION: Bound = Bound {
    qty: 1,
    often: Often {
        corrections: 1,
        ..NEVER
    },
    ..AN_ENTRY
};

#[test]
fn t_fsm_362_no_order_of_events_counts_less_after_a_correction() {
    search_finds(
        A_CORRECTION,
        &[&OF_AN_ORDER, &OF_A_CANCEL, &OF_A_LARGER_ONE],
    );
}

/// The same at a venue whose count still names what it has taken back.
#[test]
fn t_fsm_362_no_count_of_the_venue_hides_what_a_correction_took_back() {
    let bound = Bound {
        names_what_it_took: true,
        ..A_CORRECTION
    };
    search_finds(bound, &[&OF_AN_ORDER, &OF_A_CANCEL, &OF_A_LARGER_ONE]);
}

const A_CANCEL: Bound = Bound {
    unheard: 1,
    causes: &[CancelCause::PlatformStopping, CancelCause::Owner],
    ..AN_ENTRY
};

#[test]
fn t_fsm_035_no_order_of_events_loses_a_cancel_or_sends_two_at_once() {
    search_finds(A_CANCEL, &[&OF_AN_ORDER, &OF_A_CANCEL]);
}

const A_CHANGE: Often = Often {
    changes: 1,
    ..NEVER
};

/// Fewer contracts, and a raise that the RiskAuthority approved: more of them, or fewer that can
/// cost more each.
const A_CHANGED_ENTRY: Bound = Bound {
    unheard: 1,
    causes: &[CancelCause::Owner],
    wishes: &[Terms(1, 110), Terms(3, 120), Terms(1, 130)],
    often: A_CHANGE,
    ..AN_ENTRY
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
    search_finds(bound, &[&OF_AN_ORDER, &OF_A_CHANGE]);
}

#[test]
fn t_fsm_146_no_order_of_events_counts_less_than_a_changed_entry_can_fill() {
    let expected: [&[&str]; 3] = [&OF_AN_ORDER, &OF_A_CANCEL, &OF_A_CHANGE];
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
    let expected: [&[&str]; 3] = [&OF_AN_ORDER, &OF_A_CANCEL, &OF_A_CHANGE];
    search_finds(A_CHANGED_SELL, &expected);
}

/// More contracts and the way back: a word about the one change can come when the other has left.
const TWO_CHANGES: Bound = Bound {
    causes: &[],
    often: Often {
        repeats: 1,
        changes: 2,
        ..NEVER
    },
    ..A_CHANGED_SELL
};

#[test]
fn t_fsm_147_no_order_of_events_takes_the_answer_to_one_change_for_that_to_another() {
    search_finds(TWO_CHANGES, &[&OF_AN_ORDER, &OF_A_CHANGE]);
}

/// The same searches with more of everything. Each takes a minute or more in a release build.
#[test]
#[ignore = "deep"]
fn t_fsm_141_deep_two_questions_are_open_at_once() {
    let bound = Bound {
        unheard: 3,
        questions: 2,
        often: Often {
            syncs: 1,
            losses: 1,
            ..NEVER
        },
        ..AN_ENTRY
    };
    search_finds(bound, &[&OF_AN_ORDER, &OF_A_CANCEL]);
}

#[test]
#[ignore = "deep"]
fn t_fsm_145_deep_a_restart_of_an_order_that_is_corrected_and_wanted_dead() {
    let bound = Bound {
        unheard: 1,
        causes: &[CancelCause::Owner],
        often: Often {
            restarts: 1,
            corrections: 1,
            ..NEVER
        },
        ..AN_ENTRY
    };
    search_finds(bound, &[&OF_AN_ORDER, &OF_A_CANCEL, &OF_A_RESTART]);
}

#[test]
#[ignore = "deep"]
fn t_fsm_362_deep_two_contracts() {
    for names_what_it_took in [false, true] {
        let bound = Bound {
            qty: 2,
            names_what_it_took,
            ..A_CORRECTION
        };
        search_finds(bound, &[&OF_AN_ORDER, &OF_A_CANCEL, &OF_A_LARGER_ONE]);
    }
}

#[test]
#[ignore = "deep"]
fn t_fsm_035_deep_a_cancel_of_two_contracts() {
    let often = Often {
        repeats: 1,
        ..NEVER
    };
    let bound = Bound {
        unheard: 2,
        often,
        ..A_CANCEL
    };
    search_finds(bound, &[&OF_AN_ORDER, &OF_A_CANCEL]);
}

#[test]
#[ignore = "deep"]
fn t_fsm_146_deep_a_changed_entry() {
    let bound = Bound {
        unheard: 2,
        wishes: &[Terms(1, 110), Terms(2, 100), Terms(3, 120)],
        ..A_CHANGED_ENTRY
    };
    search_finds(bound, &[&OF_AN_ORDER, &OF_A_CANCEL, &OF_A_CHANGE]);
}

/// It is raised twice, and the engine starts anew at every step of the way.
#[test]
#[ignore = "deep"]
fn t_fsm_146_deep_a_raised_entry_after_a_restart() {
    let bound = Bound {
        wishes: &[Terms(3, 120), Terms(2, 130)],
        often: Often {
            restarts: 1,
            changes: 2,
            ..NEVER
        },
        ..A_CHANGED_ENTRY
    };
    let expected: [&[&str]; 4] = [&OF_AN_ORDER, &OF_A_CANCEL, &OF_A_CHANGE, &OF_A_RESTART];
    search_finds(bound, &expected);
}

#[test]
#[ignore = "deep"]
fn t_fsm_146_deep_a_changed_sell_after_a_restart() {
    let bound = Bound {
        unheard: 2,
        wishes: &[Terms(1, 150), Terms(2, 160)],
        often: Often {
            restarts: 1,
            ..A_CHANGE
        },
        ..A_CHANGED_SELL
    };
    let expected: [&[&str]; 4] = [&OF_AN_ORDER, &OF_A_CANCEL, &OF_A_CHANGE, &OF_A_RESTART];
    search_finds(bound, &expected);
}

#[test]
#[ignore = "deep"]
fn t_fsm_147_deep_two_changes_and_a_cancel() {
    let bound = Bound {
        unheard: 2,
        causes: &[CancelCause::Owner],
        wishes: &[Terms(2, 160), Terms(1, 160), Terms(2, 150)],
        ..TWO_CHANGES
    };
    search_finds(bound, &[&OF_AN_ORDER, &OF_A_CANCEL, &OF_A_CHANGE]);
}
