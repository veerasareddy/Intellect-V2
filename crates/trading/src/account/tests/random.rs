//! Random runs against a second model of the venue.
//!
//! The independent reviewer of M1-22 wrote this model from 08 §Order, 05 §1a and 10 §2, without the
//! one in `orders/search.rs`, so that one reading of the specification does not check itself. It
//! stays the model of another hand: when it and the account disagree, the specification decides.
//!
//! Messages about the order, answers to questions and executions each have their own way to the
//! account.
//!
//! The review of M1-23 asked for more of the venue: answers with the number of their question that
//! get lost or come twice, a new id for every change, executions in a contract that nobody knows,
//! and an order that works again after its end.

use super::hold::under;
use super::timeout::that_waits;
use super::unknown::settled_with_the_broker;
use super::*;
use std::collections::BTreeSet;

/// The same numbers on every run.
#[derive(Clone, Debug)]
pub(super) struct Rng(u64);

impl Rng {
    pub(super) const fn of(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 16
    }

    pub(super) fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    pub(super) fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())]
    }

    /// From 1 to `most`.
    pub(super) fn qty(&mut self, most: u32) -> u32 {
        1 + self.below(most as usize) as u32
    }

    pub(super) fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
}

/// What the venue does to its messages.
#[derive(Clone, Copy, Debug)]
struct Rules {
    /// The answer to a question can be overtaken by the stream, and the reverse.
    channels_race: bool,
    /// Messages of one channel can overtake each other.
    unordered: bool,
    repeats: bool,
    corrections: bool,
    /// It does not always name what has filled. Then it leaves its id out too, unless a change
    /// gives a new one: nobody could tell whose end it is.
    no_count: bool,
    /// The engine stops at any moment and starts again.
    restarts: bool,
    /// The owner takes note of an order or says that the broker has settled it, rightly or not.
    owner: bool,
    /// Every change gives the order a new id, and the old one ends.
    renames: bool,
    /// The contract of an execution can be one that the mapping does not know, and then only the id
    /// of the venue says whose it is.
    strange: bool,
    /// An order can work again after its end. The words from before have come by then or are lost:
    /// without a time nobody could tell an old end from a new one.
    revives: bool,
    /// The order is an entry of a strategy, which gives it a few seconds to fill (12 §4).
    times_out: bool,
}

const TAME: Rules = Rules {
    channels_race: false,
    unordered: false,
    repeats: false,
    corrections: false,
    no_count: false,
    restarts: false,
    owner: false,
    renames: false,
    strange: false,
    revives: false,
    times_out: false,
};

const EVERY_VENUE: [Rules; 19] = [
    TAME,
    Rules {
        renames: true,
        ..TAME
    },
    Rules {
        renames: true,
        strange: true,
        corrections: true,
        no_count: true,
        restarts: true,
        owner: true,
        ..WILD
    },
    Rules {
        strange: true,
        no_count: true,
        ..TAME
    },
    Rules {
        revives: true,
        corrections: true,
        owner: true,
        ..TAME
    },
    Rules {
        revives: true,
        corrections: true,
        owner: true,
        restarts: true,
        renames: true,
        ..TAME
    },
    Rules {
        owner: true,
        ..TAME
    },
    Rules {
        owner: true,
        restarts: true,
        corrections: true,
        ..TAME
    },
    Rules {
        owner: true,
        restarts: true,
        corrections: true,
        no_count: true,
        ..WILD
    },
    Rules {
        channels_race: true,
        ..TAME
    },
    Rules {
        repeats: true,
        ..TAME
    },
    Rules {
        corrections: true,
        ..TAME
    },
    Rules {
        no_count: true,
        ..TAME
    },
    WILD,
    Rules {
        corrections: true,
        ..WILD
    },
    Rules {
        no_count: true,
        ..WILD
    },
    Rules {
        restarts: true,
        ..TAME
    },
    Rules {
        restarts: true,
        corrections: true,
        ..TAME
    },
    Rules {
        restarts: true,
        corrections: true,
        no_count: true,
        ..WILD
    },
];

const WILD: Rules = Rules {
    channels_race: true,
    unordered: true,
    repeats: true,
    ..TAME
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum V {
    Never,
    /// The quantity, and the limit in cents.
    Works(u32, i64),
    Over(End),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Filled,
    Cancelled,
    Rejected,
    Expired,
}

/// What a message answers.
#[derive(Clone, Copy, Debug)]
enum To {
    Nothing,
    Question(QuestionNo),
    /// The question for every order. The list is no answer to one for an order.
    List(QuestionNo),
}

#[derive(Clone, Debug)]
struct Msg {
    at: u64,
    status: ReportedStatus,
    to: To,
    host_id: Option<String>,
    shown: Option<(u32, i64)>,
    count: u32,
}

#[derive(Clone, Copy, Debug)]
enum Cmd {
    Place(u32, i64),
    Cancel,
    Replace(u32, i64),
}

struct Venue {
    rules: Rules,
    side: Side,
    state: V,
    /// The terms that it worked with last, and how many ids it has had.
    last: (u32, i64),
    ids: u32,
    /// The terms before its last change, and those of a change that met the filled order.
    before: (u32, i64),
    missed: Option<(u32, i64)>,
    /// The sequence number of the last correction, and the quantity.
    execs: Vec<(u32, u32)>,
    /// The id that each of them came under, and whether its contract is a known one.
    of: Vec<(Option<String>, bool)>,
    /// The lowest and the highest limit of the run, in cents.
    limits: (i64, i64),
    inbox: Vec<Cmd>,
    questions: Vec<QuestionNo>,
    history: Vec<QuestionNo>,
    stream: Vec<Msg>,
    answers: Vec<Msg>,
    exec_msgs: Vec<(usize, u32, u32)>,
    clock: u64,
}

impl Venue {
    fn filled(&self) -> u32 {
        self.execs.iter().map(|exec| exec.1).sum()
    }

    /// What counts toward the end of the order. A contract that a correction took back is not
    /// worked again: every execution started with its whole quantity, one less per correction.
    fn gross(&self) -> u32 {
        self.execs.iter().map(|exec| exec.1 + exec.0 - 1).sum()
    }

    /// The most that can have filled in the end.
    fn at_most(&self) -> u32 {
        let coming = self.inbox.iter().map(|cmd| match cmd {
            Cmd::Place(qty, _) | Cmd::Replace(qty, _) => *qty,
            Cmd::Cancel => 0,
        });
        let coming = coming.max().unwrap_or(0);
        match self.state {
            V::Never => coming,
            V::Works(qty, _) => qty.max(coming).max(self.gross()) - (self.gross() - self.filled()),
            V::Over(_) => self.filled(),
        }
    }

    /// What an entry can still cost at least beside so many contracts, in dollars. Nobody asks what
    /// an execution cost that the account has not heard of, or has not lost yet: that is as
    /// little as it can be.
    fn can_cost(&self, known: u32) -> i64 {
        let left = |qty: u32, cents: i64| i64::from(qty.saturating_sub(self.gross())) * cents;
        let coming = self.inbox.iter().map(|cmd| match cmd {
            Cmd::Place(qty, cents) | Cmd::Replace(qty, cents) => left(*qty, *cents),
            Cmd::Cancel => 0,
        });
        let coming = coming.max().unwrap_or(0);
        let left = match self.state {
            V::Never => coming,
            V::Works(qty, cents) => left(qty, cents).max(coming),
            V::Over(_) => 0,
        };
        let unknown = i64::from(self.filled()) - i64::from(known);
        let (lowest, highest) = self.limits;
        left + unknown * if unknown > 0 { lowest } else { highest }
    }

    fn host_id(&self) -> Option<String> {
        // Without an id no answer ends a watch (T-FSM-162).
        let has_ids = self.rules.renames || self.rules.strange || self.rules.owner;
        (has_ids && self.state != V::Never).then(|| format!("H{}", self.ids))
    }

    fn msg(&mut self, status: ReportedStatus, to: To) -> Msg {
        self.clock += 1;
        let shown = match self.state {
            V::Works(qty, cents) => Some((qty, cents)),
            _ => None,
        };
        Msg {
            at: self.clock,
            status,
            to,
            host_id: self.host_id(),
            shown,
            count: self.filled(),
        }
    }

    fn works(&mut self, qty: u32, cents: i64) {
        self.last = (qty, cents);
        self.state = V::Works(qty, cents);
    }

    /// The change is in force. The old id ends, and the order works on under a new one.
    fn changes(&mut self, qty: u32, cents: i64) {
        if self.rules.renames {
            let old = self.msg(ReportedStatus::Cancelled, To::Nothing);
            self.stream.push(Msg { shown: None, ..old });
            self.ids += 1;
        }
        self.before = self.last;
        self.works(qty, cents);
        self.say();
    }

    /// An order that has ended works again with the rest of its last terms, and nobody says so. A
    /// filled one does it with the terms of `filled_with`, when there are some (T-FSM-312). A
    /// change that met the ended order is void otherwise.
    fn revive(&mut self, filled_with: Option<(u32, i64)>) -> bool {
        let terms = match self.state {
            V::Over(End::Filled) => filled_with,
            V::Over(_) => Some(self.last),
            _ => None,
        };
        let Some((qty, cents)) = terms.filter(|(qty, _)| *qty > self.gross()) else {
            return false;
        };
        self.works(qty, cents);
        self.stream.clear();
        self.answers.clear();
        self.inbox.retain(|cmd| matches!(cmd, Cmd::Cancel));
        true
    }

    fn status(&self) -> ReportedStatus {
        match self.state {
            V::Never => ReportedStatus::NotFound,
            V::Works(..) => ReportedStatus::Working,
            V::Over(End::Filled) => ReportedStatus::Filled,
            V::Over(End::Cancelled) => ReportedStatus::Cancelled,
            V::Over(End::Rejected) => ReportedStatus::Rejected {
                class: RejectClass::Permanent,
                reason: reason(),
            },
            V::Over(End::Expired) => ReportedStatus::Expired,
        }
    }

    fn say(&mut self) {
        self.say_that(self.status());
    }

    fn say_that(&mut self, status: ReportedStatus) {
        let msg = self.msg(status, To::Nothing);
        self.stream.push(msg);
    }

    fn take(&mut self, refuses: bool, rng: &mut Rng) {
        if self.inbox.is_empty() {
            return;
        }
        let works = matches!(self.state, V::Works(..));
        match self.inbox.remove(0) {
            Cmd::Place(qty, cents) => {
                self.works(qty, cents);
                if refuses {
                    self.state = V::Over(End::Rejected);
                }
                self.say();
            }
            Cmd::Cancel if works && !refuses => {
                self.state = V::Over(End::Cancelled);
                self.say();
            }
            Cmd::Cancel => self.say_that(ReportedStatus::CancelRefused),
            Cmd::Replace(qty, cents) if works && !refuses && qty > self.gross() => {
                self.changes(qty, cents);
            }
            // T-FSM-361: the smaller total is in force, and all of it has filled.
            Cmd::Replace(qty, cents) if works && !refuses && rng.chance(50) => {
                self.changes(qty, cents);
                self.state = V::Over(End::Filled);
                self.say();
            }
            Cmd::Replace(qty, cents) => {
                if self.state == V::Over(End::Filled) {
                    self.missed = Some((qty, cents));
                }
                self.say_that(ReportedStatus::ChangeRefused);
            }
        }
    }

    fn fill(&mut self, rng: &mut Rng) {
        let V::Works(whole, _) = self.state else {
            return;
        };
        let qty = rng.qty(whole - self.gross());
        self.execs.push((1, qty));
        let is_known = !(self.rules.strange && rng.chance(40));
        self.of.push((self.host_id(), is_known));
        self.exec_msgs.push((self.execs.len() - 1, 1, qty));
        if self.gross() == whole {
            self.state = V::Over(End::Filled);
            self.say();
        } else if rng.chance(50) {
            self.say();
        }
    }

    /// Takes one contract of an execution back.
    fn correct(&mut self, rng: &mut Rng) {
        if self.execs.is_empty() {
            return;
        }
        let n = rng.below(self.execs.len());
        let (seq, qty) = self.execs[n];
        if qty > 0 {
            self.execs[n] = (seq + 1, qty - 1);
            self.exec_msgs.push((n, seq + 1, qty - 1));
        }
    }

    fn answer(&mut self, status: ReportedStatus, to: To) {
        let msg = self.msg(status, to);
        self.answers.push(msg);
    }

    fn next_msg(&mut self, rng: &mut Rng) -> Option<Msg> {
        let first = |list: &[Msg]| list.first().map(|msg| msg.at);
        let from_answers = match (first(&self.stream), first(&self.answers)) {
            (None, None) => return None,
            (Some(_), Some(_)) if self.rules.channels_race => rng.chance(50),
            (Some(stream), Some(answers)) => answers < stream,
            (stream, _) => stream.is_none(),
        };
        let list = if from_answers {
            &mut self.answers
        } else {
            &mut self.stream
        };
        let n = if self.rules.unordered {
            rng.below(list.len())
        } else {
            0
        };
        if self.rules.repeats && rng.chance(20) {
            return Some(list[n].clone());
        }
        Some(list.remove(n))
    }
}

struct Run {
    rng: Rng,
    desk: Desk,
    id: OrderId,
    venue: Venue,
    /// Records whose command waits.
    waiting: Vec<EventId>,
    /// Records whose command was released or withdrawn.
    done: Vec<EventId>,
    placed: u32,
    wanted: bool,
    /// Also after a restart.
    wanted_for_good: bool,
    /// A change or its refusal was lost, so the account can count more for ever.
    lost: bool,
    /// The order works again since this time of the venue, and nothing has said so to the account.
    /// More in the ledger than had ever filled by then says it too.
    revived: Option<(u64, u32)>,
    has_revived: bool,
    /// What had filled when the venue ended a watch. More than that is news as well, although an
    /// end before the watch had rested on more.
    watch_ended_with: Option<u32>,
    /// The seconds that the strategy gives, and when the order has left as far as anybody knows.
    /// One that was created before a restart can have left at once.
    timeout: Option<u32>,
    left_at: Option<i64>,
    /// Somebody has asked for its end, by the records.
    asked_to_end: bool,
    states: BTreeSet<String>,
    /// What happened, when somebody wants to read it.
    trace: Option<Vec<String>>,
}

/// What broke.
type Broken = String;

impl Run {
    /// Most runs begin with an order that works.
    fn new(seed: u64, rules: Rules, traced: bool) -> Result<Self, Broken> {
        let mut rng = Rng::of(seed);
        let mut desk = Desk::new();
        desk.reads_back = false;
        if rules.renames {
            // The number of the engine stays with an order, and a change ends no id there.
            desk.capabilities.lookup = OrderLookup::ByClientRef;
        }
        let sell = !rules.times_out && rng.chance(60);
        let qty = rng.qty(4);
        let timeout = rules.times_out.then(|| rng.one_of(&[1, 4, 12]));
        let (id, record) = if sell {
            desk.protect(qty)
        } else if let Some(seconds) = timeout {
            desk.timeouts = vec![(1, seconds)];
            desk.enter(that_waits(qty, seconds))
        } else {
            desk.enter(Intent {
                reservation: usd(120 * i128::from(qty)),
                ..intent(qty)
            })
        };
        let (side, cents, limits) = if sell {
            (Side::Sell, 160, (150, 160))
        } else {
            (Side::Buy, 120, (110, 130))
        };
        let mut run = Self {
            rng,
            desk,
            id,
            venue: Venue {
                rules,
                side,
                state: V::Never,
                last: (qty, cents),
                ids: 1,
                before: (qty, cents),
                missed: None,
                execs: vec![],
                of: vec![],
                limits,
                inbox: vec![],
                questions: vec![],
                history: vec![],
                stream: vec![],
                answers: vec![],
                exec_msgs: vec![],
                clock: 0,
            },
            waiting: vec![record],
            done: vec![],
            placed: 0,
            wanted: false,
            wanted_for_good: false,
            lost: false,
            revived: None,
            has_revived: false,
            watch_ended_with: None,
            timeout,
            left_at: None,
            asked_to_end: false,
            states: BTreeSet::new(),
            trace: traced.then(Vec::new),
        };
        run.note(|| format!("{side:?} {qty}"));
        if run.rng.chance(80) {
            run.waiting.clear();
            run.give(What::Release(record), Some(record))?;
            run.venue.inbox.clear();
            run.venue.state = V::Works(qty, cents);
            run.venue.say();
            let ack = run.venue.stream.remove(0);
            run.hear(&ack)?;
            if rules.revives && run.rng.chance(50) {
                run.end_under_a_watch()?;
            }
        }
        Ok(run)
    }

    /// A correction takes an end back, and the owner settles the order with the broker. What can
    /// follow is too long a way for chance.
    fn end_under_a_watch(&mut self) -> Result<(), Broken> {
        self.venue.fill(&mut self.rng);
        if matches!(self.venue.state, V::Works(..)) {
            self.venue.state = V::Over(End::Cancelled);
            self.venue.say();
        }
        self.note_the_venue();
        while let Some(msg) = self.venue.exec_msgs.pop() {
            self.exec(msg)?;
        }
        while let Some(msg) = self.venue.next_msg(&mut self.rng) {
            self.hear(&msg)?;
        }
        self.venue.correct(&mut self.rng);
        while let Some(msg) = self.venue.exec_msgs.pop() {
            self.exec(msg)?;
        }
        let resolved = settled_with_the_broker(self.id, "ticket 7");
        self.note(|| "the owner settles it".to_owned());
        self.give(What::ResolvedOffPlatform(resolved), None)
    }

    fn note(&mut self, line: impl FnOnce() -> String) {
        if let Some(trace) = &mut self.trace {
            trace.push(line());
        }
    }

    fn give(&mut self, what: What, released: Option<EventId>) -> Result<(), Broken> {
        let was_watched = self.desk.state(self.id) == OrderState::OffPlatformResolved;
        let step = self.desk.step(what);
        if was_watched && has_ended(self.desk.state(self.id)) {
            self.watch_ended_with = Some(self.desk.exact_sums(self.id).0);
        }
        self.take(&step, released)
    }

    /// Nothing that was said or asked before comes any more, and no command that waits ever leaves.
    /// What has left can have arrived.
    fn restart(&mut self) -> Result<(), Broken> {
        self.note(|| "restart".to_owned());
        self.done.append(&mut self.waiting.clone());
        self.venue.stream.clear();
        self.leave_unanswered();
        self.wanted = self.wanted_for_good;
        // One that was withdrawn counts as possibly sent.
        let is_change = |it: &Record| matches!(it.event, Event::OrderReplaceRequested(_));
        self.lost |= self.desk.journal.iter().any(is_change);
        let created_at = 0;
        self.left_at.get_or_insert(created_at);
        let restored = self.desk.read_back_with_more();
        let step = self.desk.resume(restored);
        self.take(&step, None)
    }

    fn leave_unanswered(&mut self) {
        self.venue.answers.clear();
        self.venue.questions.clear();
        self.venue.history.clear();
    }

    fn sign_in_again(&mut self) -> Result<(), Broken> {
        self.note(|| "a new connection".to_owned());
        self.leave_unanswered();
        let (venue, change) = (VenueId::Ibkr, ConnectionChange::SignedIn);
        self.give(heard(VenueReport::Connection { venue, change }), None)
    }

    fn take(&mut self, step: &Step, released: Option<EventId>) -> Result<(), Broken> {
        let may_leave = released.is_some_and(|record| !self.done.contains(&record));
        if step.commands.len() > usize::from(may_leave) {
            return Err(format!("LEFT without its release: {:?}", step.commands));
        }
        self.done.extend(released);
        for record in &step.records {
            // An entry of a strategy gets a sell when it fills. Nothing of that one leaves here:
            // `oversell` has the runs with both.
            let of = match &record.event {
                Event::OrderCreated(it) => it.order_id,
                Event::OrderCancelRequested(it) => it.order_id,
                Event::OrderReplaceRequested(it) => it.order_id,
                _ => continue,
            };
            if of == self.id {
                self.waiting.push(record.event_id);
            }
        }
        for command in &step.commands {
            let cmd = match command {
                VenueCommand::Place { terms, .. } => {
                    self.left_at = Some(self.desk.now);
                    self.placed += 1;
                    if self.placed > 1 {
                        return Err("PLACED twice".to_owned());
                    }
                    Cmd::Place(terms.qty.get(), cents(terms.price))
                }
                VenueCommand::Cancel { .. } => Cmd::Cancel,
                VenueCommand::Replace { terms, .. } => {
                    Cmd::Replace(terms.qty.get(), cents(terms.price))
                }
            };
            self.venue.inbox.push(cmd);
        }
        // The desk keeps the questions with their numbers.
        for query in std::mem::take(&mut self.desk.open) {
            match query {
                VenueQuery::Order { no, order } if order.order_id == self.id => {
                    self.venue.questions.push(no);
                }
                VenueQuery::Executions { no, .. } => self.venue.history.push(no),
                _ => {}
            }
        }
        let state = self.desk.state(self.id);
        self.states.insert(state.to_string());
        let sums = self.desk.exact_sums(self.id);
        let (commands, queries) = (step.commands.len(), step.queries.len());
        let refused = step.refused.is_some();
        self.note(|| {
            let names: Vec<_> = step.records.iter().map(name).collect();
            format!(
                "   -> {state:?} {sums:?}, records {names:?}, commands {commands}, \
                 queries {queries}, refused {refused}"
            )
        });
        self.is_ended_in_time(step)?;
        self.check()
    }

    /// The step in which the time runs out asks for the end, and none before it.
    fn is_ended_in_time(&mut self, step: &Step) -> Result<(), Broken> {
        let Some(seconds) = self.timeout else {
            return Ok(());
        };
        let time = i64::from(seconds) * 1_000 * MS;
        let is_late = self.left_at.is_some_and(|at| self.desk.now >= at + time);
        for record in &step.records {
            if let Event::OrderCancelRequested(wanted) = &record.event
                && wanted.order_id == self.id
            {
                self.asked_to_end = true;
                if wanted.cause == CancelCause::EntryTimeout && !is_late {
                    return Err("TOO EARLY for the time of the strategy".to_owned());
                }
            }
        }
        let state = self.desk.state(self.id);
        if !is_late || has_ended(state) || state == OrderState::NotSent {
            return Ok(());
        }
        (self.wanted, self.wanted_for_good) = (true, true);
        if self.asked_to_end {
            return Ok(());
        }
        Err(format!("TOO LATE: nobody ends it in {state}"))
    }

    fn check(&mut self) -> Result<(), Broken> {
        let state = self.desk.state(self.id);
        let (ledger, open, held) = self.desk.exact_sums(self.id);
        let (most, at_venue) = (self.venue.at_most(), self.venue.state);
        let ended = has_ended(state);
        self.revived.take_if(|(_, gross)| ledger > *gross);
        // Nothing has said yet that it works again.
        if self.revived.is_some() {
            return Ok(());
        }
        if ended && !matches!(at_venue, V::Over(_)) {
            return Err(format!("ENDED {state} while {at_venue:?}"));
        }
        if state == OrderState::NotSent && self.placed > 0 {
            return Err("NOT_SENT after it left".to_owned());
        }
        if ledger + open < most {
            return Err(format!(
                "UNDERCOUNT {ledger} filled and {open} open, but {most} can fill: {at_venue:?}"
            ));
        }
        let can_cost = usd(i128::from(self.venue.can_cost(ledger)));
        if self.venue.side == Side::Buy && held.micros() < can_cost.micros() {
            return Err(format!(
                "UNDERHELD {held:?}, but {can_cost:?} can be spent: {at_venue:?}"
            ));
        }
        // The account cannot know of a correction that is on its way.
        let is_coming = self.venue.rules.corrections && !self.venue.exec_msgs.is_empty();
        if ended && !is_coming && ledger != self.venue.filled() {
            return Err(format!("ENDED with {ledger} of {}", self.venue.filled()));
        }
        Ok(())
    }

    fn hear(&mut self, msg: &Msg) -> Result<(), Broken> {
        self.note(|| format!("hears {msg:?}"));
        // It says something about an order whose change has no answer, and nothing about one that
        // the venue did not find.
        let unanswered = OrderState::Unknown(UnknownCause::ChangeUnanswered);
        let state = self.desk.state(self.id);
        self.lost |= msg.status == ReportedStatus::ChangeRefused
            && matches!(state, OrderState::Unknown(_))
            && state != unanswered;
        // After the end no other status says anything (08 §Order).
        let works = msg.status == ReportedStatus::Working;
        // For a filled order it is an old word when the ledger has more, for example because a
        // correction is on its way.
        let looks_old = state == OrderState::Filled && msg.count < self.desk.exact_sums(self.id).0;
        let is_news = works && !looks_old;
        self.revived.take_if(|(at, _)| is_news && msg.at > *at);
        let counted = !self.venue.rules.no_count || self.rng.chance(60);
        let (answer_to, list) = match msg.to {
            To::Nothing => (None, None),
            To::Question(no) => (Some(no), None),
            To::List(no) => (None, Some(no)),
        };
        let host_id = msg.host_id.as_ref();
        let named = host_id.filter(|_| counted || self.venue.rules.renames);
        let host_ids = named.map(|id| native(id)).into_iter().collect();
        let report = OrderReport {
            answer_to,
            ids: ReportedIds {
                host_ids,
                ..ReportedIds::default()
            },
            filled: counted.then(|| Qty::new(i64::from(msg.count))),
            terms: msg.shown.map(|(qty, cents)| ReportedTerms {
                contract: execution("a", 1).contract,
                side: self.venue.side,
                qty: Qty::new(i64::from(qty)),
                price: Some(OrderPrice::Limit(px(cents))),
                placed_ts: None,
            }),
            ..report(self.id, msg.status.clone(), 0)
        };
        let has_it = msg.status != ReportedStatus::NotFound;
        let what = match list {
            Some(no) => heard(VenueReport::Orders {
                answer_to: no,
                account: ACCOUNT.parse().unwrap(),
                orders: has_it.then_some(report).into_iter().collect(),
            }),
            None => told(report),
        };
        self.give(what, None)
    }

    fn execution(&self, (n, seq, qty): (usize, u32, u32)) -> ExecutionReport {
        let seq = NonZeroU32::new(seq).unwrap();
        let mut report = ExecutionReport {
            key: ExecKey::new(ACCOUNT.parse().unwrap(), &format!("e{n}"), seq).unwrap(),
            side: self.venue.side,
            ..execution("a", i64::from(qty))
        };
        let (host_id, is_known) = &self.venue.of[n];
        if let Some(id) = host_id {
            report.ids = under(id);
        }
        if !is_known {
            report.contract.holding = None;
        }
        report
    }

    fn exec(&mut self, (n, seq, qty): (usize, u32, u32)) -> Result<(), Broken> {
        self.note(|| format!("execution {n}, sequence {seq}, quantity {qty}"));
        let execution = self.execution((n, seq, qty));
        self.give(heard(VenueReport::Execution(execution)), None)
    }

    fn tell_history(&mut self) -> Result<(), Broken> {
        if self.venue.history.is_empty() {
            return Ok(());
        }
        let no = self.venue.history.remove(0);
        self.note(|| "the execution history".to_owned());
        let execs = self.venue.execs.iter().enumerate();
        let all = execs.map(|(n, &(seq, qty))| self.execution((n, seq, qty)));
        let history = VenueReport::Executions {
            answer_to: no,
            account: ACCOUNT.parse().unwrap(),
            since: TsNs(START),
            executions: all.collect(),
        };
        self.give(heard(history), None)
    }

    /// The order sync asks without a reason.
    fn list(&mut self) {
        self.desk.asks_for_all();
        let mut asked = std::mem::take(&mut self.desk.open);
        let no = *number_in(&mut asked[0]).0;
        self.venue.answer(self.venue.status(), To::List(no));
    }

    /// The larger terms that a filled order can have after all, by what the account has recorded: a
    /// smaller total had ended it, or an increase that the venue never settled was open.
    fn larger(&self) -> Option<(u32, i64)> {
        let (mut larger, mut is_open) = (None, false);
        for record in &self.desk.journal {
            match &record.event {
                Event::OrderReplaceRequested(_) => is_open = true,
                Event::OrderReplaced(_) => (larger, is_open) = (None, false),
                Event::OrderAcked(acked) => match acked.outcome {
                    AckOutcome::SmallerTotalFilled => larger = Some(self.venue.before),
                    AckOutcome::IncreaseNeverTookEffect => {
                        larger = self.venue.missed.filter(|_| is_open);
                    }
                    AckOutcome::ChangeUnsettled { .. } => larger = None,
                    _ => (larger, is_open) = (None, false),
                },
                _ => {}
            }
        }
        larger
    }

    fn revive(&mut self) {
        let larger = self.larger();
        if self.has_revived || !self.venue.rules.revives || !self.venue.revive(larger) {
            return;
        }
        self.has_revived = true;
        let known = self.watch_ended_with.unwrap_or(self.venue.gross());
        self.revived = Some((self.venue.clock, known));
        // A refusal can be among what is lost.
        self.lost = true;
        // The account wants an order dead that it had taken for ended (T-FSM-312).
        if has_ended(self.desk.state(self.id)) {
            self.wanted = true;
            self.wanted_for_good = true;
        }
        self.note(|| "it works again".to_owned());
        self.note_the_venue();
    }

    fn act(&mut self) -> Result<(), Broken> {
        match self.rng.below(22) {
            0..=2 => self.release(),
            3 => self.withdraw(),
            4 => self.want_it_dead(),
            5 | 6 => self.want_other_terms(),
            7 => {
                let time = self.rng.one_of(&[100 * MS, 1_000 * MS, 3_000 * MS]);
                self.pass(time)
            }
            8..=10 => {
                let refuses = self.rng.chance(25);
                self.venue.take(refuses, &mut self.rng);
                self.note_the_venue();
                Ok(())
            }
            11 => {
                if !self.venue.inbox.is_empty() && self.rng.chance(30) {
                    let cmd = self.venue.inbox.remove(0);
                    self.note(|| format!("lost on its way: {cmd:?}"));
                    self.lost |= matches!(cmd, Cmd::Replace(..));
                }
                Ok(())
            }
            12 => {
                self.venue.fill(&mut self.rng);
                self.note_the_venue();
                Ok(())
            }
            13 => {
                if matches!(self.venue.state, V::Works(..)) && self.rng.chance(25) {
                    let ends = [End::Cancelled, End::Rejected, End::Expired];
                    self.venue.state = V::Over(self.rng.one_of(&ends));
                    self.venue.say();
                    self.note_the_venue();
                }
                Ok(())
            }
            14 | 15 => {
                let Some(msg) = self.venue.next_msg(&mut self.rng) else {
                    return Ok(());
                };
                if self.rng.chance(15) {
                    self.note(|| format!("lost: {msg:?}"));
                    self.lost |= msg.status == ReportedStatus::ChangeRefused;
                    return Ok(());
                }
                self.hear(&msg)
            }
            16 => {
                if self.venue.exec_msgs.is_empty() {
                    return Ok(());
                }
                let n = self.rng.below(self.venue.exec_msgs.len());
                let msg = self.venue.exec_msgs.remove(n);
                self.exec(msg)
            }
            17 => {
                if !self.venue.questions.is_empty() {
                    let no = self.venue.questions.remove(0);
                    let status = if self.rng.chance(10) {
                        ReportedStatus::NotFound
                    } else {
                        self.venue.status()
                    };
                    self.venue.answer(status, To::Question(no));
                }
                Ok(())
            }
            18 if !self.venue.history.is_empty() && self.rng.chance(15) => {
                self.note(|| "lost: the execution history".to_owned());
                self.venue.history.remove(0);
                Ok(())
            }
            18 => self.tell_history(),
            19 if self.rng.chance(10) => self.sign_in_again(),
            19 => {
                self.revive();
                Ok(())
            }
            20 if self.venue.rules.restarts => self.restart(),
            21 if self.venue.rules.owner => self.the_owner_says(),
            _ => {
                if self.venue.rules.corrections && self.rng.chance(30) {
                    self.venue.correct(&mut self.rng);
                    self.note_the_venue();
                } else if self.rng.chance(20) {
                    self.list();
                }
                Ok(())
            }
        }
    }

    /// In any state: the account refuses what it has no use for.
    fn the_owner_says(&mut self) -> Result<(), Broken> {
        let what = if self.rng.chance(50) {
            What::Acknowledge(OrderOwnerAcknowledged {
                order_id: self.id,
                worst_case: self.desk.exact_sums(self.id).2,
            })
        } else {
            What::ResolvedOffPlatform(settled_with_the_broker(self.id, "ticket 7"))
        };
        self.note(|| format!("the owner: {what:?}"));
        self.give(what, None)
    }

    fn note_the_venue(&mut self) {
        let (state, filled) = (self.venue.state, self.venue.filled());
        self.note(|| format!("at the venue: {state:?}, {filled} filled"));
    }

    fn pass(&mut self, time: i64) -> Result<(), Broken> {
        self.desk.now += time;
        self.note(|| format!("{} ms pass", time / MS));
        self.give(What::Tick, None)
    }

    fn release(&mut self) -> Result<(), Broken> {
        if self.waiting.is_empty() {
            return Ok(());
        }
        let n = self.rng.below(self.waiting.len());
        // Sometimes a second time, or after the withdrawal.
        let record = if self.rng.chance(90) {
            self.waiting.remove(n)
        } else {
            self.waiting[n]
        };
        self.note(|| "release".to_owned());
        self.give(What::Release(record), Some(record))
    }

    fn withdraw(&mut self) -> Result<(), Broken> {
        if self.waiting.is_empty() || self.rng.chance(60) {
            return Ok(());
        }
        let record = self.rng.one_of(&self.waiting);
        self.note(|| "withdraw".to_owned());
        let reason = reason();
        self.give(What::Withdraw { record, reason }, None)?;
        self.done.push(record);
        Ok(())
    }

    fn want_it_dead(&mut self) -> Result<(), Broken> {
        if self.rng.chance(50) {
            return Ok(());
        }
        let cause = self.rng.one_of(&[
            CancelCause::Owner,
            CancelCause::EntryTimeout,
            CancelCause::KillSwitch,
            CancelCause::Replacement,
        ]);
        // Here the account alone knows when the time is over.
        if self.timeout.is_some() && cause == CancelCause::EntryTimeout {
            return Ok(());
        }
        self.wanted = true;
        let lasts = matches!(cause, CancelCause::Owner | CancelCause::KillSwitch);
        self.wanted_for_good |= lasts || self.venue.side == Side::Buy;
        self.note(|| format!("wanted dead: {cause}"));
        let order_id = self.id;
        self.give(What::Cancel { order_id, cause }, None)
    }

    fn want_other_terms(&mut self) -> Result<(), Broken> {
        let qty = self.rng.qty(4);
        let limits: &[i64] = match self.venue.side {
            Side::Sell => &[150, 160],
            Side::Buy => &[110, 120, 130],
        };
        let cents = self.rng.one_of(limits);
        self.note(|| format!("wanted: {qty} at {cents}"));
        let entry = self.desk.account.manual_entry(self.id);
        let asked = What::Change {
            order_id: self.id,
            qty: NonZeroU32::new(qty).unwrap(),
            price: OrderPrice::Limit(px(cents)),
        };
        let is_raise = entry.is_some_and(|it| {
            let qty = NonZeroU32::new(qty).unwrap();
            it.is_raised_by(qty, OrderPrice::Limit(px(cents)))
        });
        let what = if is_raise {
            let order = self.desk.account.orders.get(self.id).unwrap();
            What::Raise(raise_of(order, qty, cents, self.desk.now))
        } else {
            asked
        };
        self.give(what, None)
    }

    /// The venue behaves from here on, and everything arrives. What does the account say then?
    fn settle(&mut self) -> Result<(), Broken> {
        // One order sync at the end, so that a lost message explains nothing that is left. A lost
        // answer costs nothing but time.
        self.list();
        self.venue.rules.repeats = false;
        // A watch ends only with an answer that has a count, and that can take a while.
        let rounds = if self.venue.rules.owner { 30 } else { 12 };
        for round in 0..rounds {
            while let Some(record) = self.waiting.pop() {
                self.give(What::Release(record), Some(record))?;
            }
            while !self.venue.inbox.is_empty() {
                // It has to take the cancel in the end.
                let refuses = round < 6 && self.rng.chance(25);
                self.venue.take(refuses, &mut self.rng);
                self.note_the_venue();
            }
            for no in std::mem::take(&mut self.venue.questions) {
                self.venue.answer(self.venue.status(), To::Question(no));
            }
            while let Some(msg) = self.venue.next_msg(&mut self.rng) {
                self.hear(&msg)?;
            }
            while let Some(msg) = self.venue.exec_msgs.pop() {
                self.exec(msg)?;
            }
            while !self.venue.history.is_empty() {
                self.tell_history()?;
            }
            self.pass(3_000 * MS)?;
        }
        self.check_the_end()
    }

    fn check_the_end(&self) -> Result<(), Broken> {
        let state = self.desk.state(self.id);
        let (ledger, open, _) = self.desk.exact_sums(self.id);
        // It says that the order works or waits. An unknown one has said that it needs help.
        let is_silent = matches!(
            state,
            OrderState::Acked
                | OrderState::Partial
                | OrderState::CancelPending
                | OrderState::ReplacePending
                | OrderState::Submitting
        );
        let is_unknown = matches!(
            state,
            OrderState::Unknown(_)
                | OrderState::UnknownOwnerAcknowledged
                | OrderState::OffPlatformResolved
        );
        let Rules {
            channels_race,
            unordered,
            no_count,
            corrections,
            ..
        } = self.venue.rules;
        // What can be old raises the count and never lowers it. A smaller total without a count can
        // hide fills, so it does not lower it either (T-FSM-361).
        let can_be_more = self.lost || channels_race || unordered || no_count;
        match self.venue.state {
            _ if has_ended(state) && ledger != self.venue.filled() => {
                Err(format!("ENDED with {ledger} of {}", self.venue.filled()))
            }
            // It is called filled with less than an old message has shown, or a contract was taken
            // back before the account had heard of it, and nothing says so.
            V::Over(End::Filled) if !is_silent && (can_be_more || corrections) => Ok(()),
            // The venue has answered every question.
            V::Works(..) | V::Over(_) if is_unknown => Err(format!("NEVER SETTLED but {state}")),
            V::Over(_) if open > 0 && !is_silent => Err(format!("COUNTS {open} after {state}")),
            _ if !is_silent => Ok(()),
            V::Over(end) => Err(format!("HANGS in {state}, the venue has {end:?}")),
            V::Works(..) if self.wanted => Err(format!("NOT CANCELLED but {state}")),
            V::Works(qty, _) if ledger + open < qty || ledger + open > qty && !can_be_more => {
                Err(format!("MISCOUNT {ledger} + {open} of {qty} in {state}"))
            }
            _ => Ok(()),
        }
    }
}

/// Whether the venue ended the order, as the account sees it.
const fn has_ended(state: OrderState) -> bool {
    matches!(
        state,
        OrderState::Filled | OrderState::Cancelled | OrderState::Rejected(_) | OrderState::Expired
    )
}

fn cents(price: OrderPrice) -> i64 {
    match price {
        OrderPrice::Limit(px) => px.micros() / 10_000,
        OrderPrice::Market => panic!("nobody asked for the market price"),
    }
}

fn name(record: &Record) -> String {
    let text = format!("{:?}", record.event);
    text.split('(').next().unwrap_or_default().to_owned()
}

/// One run: what broke, the states that the order went through, and the way there.
fn play(seed: u64, rules: Rules, traced: bool) -> (Result<(), Broken>, Run) {
    let mut run = Run::new(seed, rules, traced).unwrap();
    let acts = (0..60).try_for_each(|_| run.act());
    let result = acts.and_then(|()| run.settle());
    (result, run)
}

/// Shows the shortest way to anything that broke.
fn search(rules: Rules, runs: u64) {
    let mut states = BTreeSet::new();
    let mut shortest: Option<(Broken, Vec<String>)> = None;
    for seed in 1..=runs {
        let (result, run) = play(seed, rules, false);
        states.extend(run.states);
        let Err(broken) = result else { continue };
        let trace = play(seed, rules, true).1.trace.unwrap();
        if shortest
            .as_ref()
            .is_none_or(|(_, known)| trace.len() < known.len())
        {
            shortest = Some((broken, trace));
        }
    }
    if let Some((broken, trace)) = shortest {
        panic!("{rules:?}\n{broken}\n{}", trace.join("\n"));
    }
    // A search that finds nothing has to have been everywhere.
    let everywhere = [
        "ACKED",
        "CANCELLED",
        "CANCEL_PENDING",
        "CREATED",
        "EXPIRED",
        "FILLED",
        "NOT_SENT",
        "PARTIAL",
        "REJECTED",
        "REPLACE_PENDING",
        "SUBMITTING",
        "UNKNOWN",
    ];
    let of_the_owner = ["OFF_PLATFORM_RESOLVED", "UNKNOWN_OWNER_ACKNOWLEDGED"];
    let mut everywhere = everywhere.to_vec();
    if rules.owner {
        everywhere.extend(of_the_owner);
        everywhere.sort_unstable();
    }
    assert!(states.iter().eq(everywhere.iter()), "{states:?}");
}

#[test]
fn random_runs_free_nothing_that_can_fill_and_leave_nothing_hanging() {
    for rules in EVERY_VENUE {
        search(rules, 2_000);
    }
}

/// The time of the strategy runs out at any moment: before the answer, between two fills, while
/// nobody knows the fate of the order, on a new connection and across a restart.
#[test]
fn random_runs_end_an_entry_of_a_strategy_when_its_time_is_over() {
    for rules in EVERY_VENUE {
        let times_out = true;
        search(Rules { times_out, ..rules }, 1_000);
    }
}

#[test]
#[ignore = "it takes minutes in a debug build"]
fn many_more_random_runs() {
    for rules in EVERY_VENUE {
        search(rules, 400_000);
        let times_out = true;
        search(Rules { times_out, ..rules }, 200_000);
    }
}
