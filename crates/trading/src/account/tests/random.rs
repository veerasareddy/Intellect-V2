//! Random runs against a second model of the venue.
//!
//! The independent reviewer of M1-22 wrote this model from 08 §Order, 05 §1a and 10 §2, without the
//! one in `orders/search.rs`, so that one reading of the specification does not check itself. It
//! stays the model of another hand: when it and the account disagree, the specification decides.
//!
//! Messages about the order, answers to questions and executions each have their own way to the
//! account.

use super::*;
use std::collections::BTreeSet;

/// The same numbers on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 16
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())]
    }

    /// From 1 to `most`.
    fn qty(&mut self, most: u32) -> u32 {
        1 + self.below(most as usize) as u32
    }

    fn chance(&mut self, percent: u64) -> bool {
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
    /// It does not always name what has filled.
    no_count: bool,
}

const TAME: Rules = Rules {
    channels_race: false,
    unordered: false,
    repeats: false,
    corrections: false,
    no_count: false,
};

const EVERY_VENUE: [Rules; 8] = [
    TAME,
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

#[derive(Clone, Debug)]
struct Msg {
    at: u64,
    status: ReportedStatus,
    source: ReportSource,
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
    /// The sequence number of the last correction, and the quantity.
    execs: Vec<(u32, u32)>,
    inbox: Vec<Cmd>,
    questions: u32,
    history: u32,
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

    fn msg(&mut self, status: ReportedStatus, source: ReportSource) -> Msg {
        self.clock += 1;
        let shown = match self.state {
            V::Works(qty, cents) => Some((qty, cents)),
            _ => None,
        };
        Msg {
            at: self.clock,
            status,
            source,
            shown,
            count: self.filled(),
        }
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
        let msg = self.msg(status, ReportSource::Stream);
        self.stream.push(msg);
    }

    fn take(&mut self, rng: &mut Rng) {
        if self.inbox.is_empty() {
            return;
        }
        let refuses = rng.chance(25);
        let works = matches!(self.state, V::Works(..));
        match self.inbox.remove(0) {
            Cmd::Place(qty, cents) => {
                self.state = if refuses {
                    V::Over(End::Rejected)
                } else {
                    V::Works(qty, cents)
                };
                self.say();
            }
            Cmd::Cancel if works && !refuses => {
                self.state = V::Over(End::Cancelled);
                self.say();
            }
            Cmd::Cancel => self.say_that(ReportedStatus::CancelRefused),
            Cmd::Replace(qty, cents) if works && !refuses && qty > self.gross() => {
                self.state = V::Works(qty, cents);
                self.say();
            }
            // T-FSM-361: the smaller total is in force, and all of it has filled.
            Cmd::Replace(qty, cents) if works && !refuses && rng.chance(50) => {
                self.state = V::Works(qty, cents);
                self.say();
                self.state = V::Over(End::Filled);
                self.say();
            }
            Cmd::Replace(..) => self.say_that(ReportedStatus::ChangeRefused),
        }
    }

    fn fill(&mut self, rng: &mut Rng) {
        let V::Works(whole, _) = self.state else {
            return;
        };
        let qty = rng.qty(whole - self.gross());
        self.execs.push((1, qty));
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

    fn answer(&mut self, status: ReportedStatus) {
        let msg = self.msg(status, ReportSource::Query);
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
    /// A change or its refusal was lost, so the account can count more for ever.
    lost: bool,
    states: BTreeSet<String>,
    /// What happened, when somebody wants to read it.
    trace: Option<Vec<String>>,
}

/// What broke.
type Broken = String;

impl Run {
    /// Most runs begin with an order that works.
    fn new(seed: u64, rules: Rules, traced: bool) -> Result<Self, Broken> {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut desk = Desk::new();
        let sell = rng.chance(60);
        let qty = rng.qty(4);
        let (id, record) = if sell {
            desk.protect(qty)
        } else {
            desk.enter(intent(qty))
        };
        let (side, cents) = if sell {
            (Side::Sell, 160)
        } else {
            (Side::Buy, 120)
        };
        let mut run = Self {
            rng,
            desk,
            id,
            venue: Venue {
                rules,
                side,
                state: V::Never,
                execs: vec![],
                inbox: vec![],
                questions: 0,
                history: 0,
                stream: vec![],
                answers: vec![],
                exec_msgs: vec![],
                clock: 0,
            },
            waiting: vec![record],
            done: vec![],
            placed: 0,
            wanted: false,
            lost: false,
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
        }
        Ok(run)
    }

    fn note(&mut self, line: impl FnOnce() -> String) {
        if let Some(trace) = &mut self.trace {
            trace.push(line());
        }
    }

    fn give(&mut self, what: What, released: Option<EventId>) -> Result<(), Broken> {
        let step = self.desk.step(what);
        let may_leave = released.is_some_and(|record| !self.done.contains(&record));
        if step.commands.len() > usize::from(may_leave) {
            return Err(format!("LEFT without its release: {:?}", step.commands));
        }
        self.done.extend(released);
        for record in &step.records {
            if matches!(
                record.event,
                Event::OrderCreated(_)
                    | Event::OrderCancelRequested(_)
                    | Event::OrderReplaceRequested(_)
            ) {
                self.waiting.push(record.event_id);
            }
        }
        for command in &step.commands {
            let cmd = match command {
                VenueCommand::Place { terms, .. } => {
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
        for query in &step.queries {
            match query {
                VenueQuery::Order(_) => self.venue.questions += 1,
                VenueQuery::Executions { .. } => self.venue.history += 1,
                _ => {}
            }
        }
        let state = self.desk.state(self.id);
        self.states.insert(state.to_string());
        let sums = self.desk.sums(self.id);
        let (commands, queries) = (step.commands.len(), step.queries.len());
        let refused = step.refused.is_some();
        self.note(|| {
            let names: Vec<_> = step.records.iter().map(name).collect();
            format!(
                "   -> {state:?} {sums:?}, records {names:?}, commands {commands}, \
                 queries {queries}, refused {refused}"
            )
        });
        self.check()
    }

    fn check(&self) -> Result<(), Broken> {
        let state = self.desk.state(self.id);
        let (ledger, open, _) = self.desk.sums(self.id);
        let (most, at_venue) = (self.venue.at_most(), self.venue.state);
        let ended = has_ended(state);
        if ended && !matches!(at_venue, V::Over(_)) {
            return Err(format!("ENDED {state} while {at_venue:?}"));
        }
        if state == OrderState::NotSent && self.placed > 0 {
            return Err("NOT_SENT after it left".to_owned());
        }
        // The end of an order is proven by a count, and with a correction on its way two counts can
        // agree by chance. The order is over at the venue then, and what is missing still comes.
        if ended && self.venue.rules.corrections && !self.venue.exec_msgs.is_empty() {
            return Ok(());
        }
        if ledger + open < most {
            return Err(format!(
                "UNDERCOUNT {ledger} filled and {open} open, but {most} can fill: {at_venue:?}"
            ));
        }
        if ended && ledger != self.venue.filled() {
            return Err(format!("ENDED with {ledger} of {}", self.venue.filled()));
        }
        Ok(())
    }

    fn hear(&mut self, msg: &Msg) -> Result<(), Broken> {
        self.note(|| format!("hears {msg:?}"));
        let counted = !self.venue.rules.no_count || self.rng.chance(60);
        let report = OrderReport {
            source: msg.source,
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
        self.give(heard(VenueReport::Order(report)), None)
    }

    fn exec(&mut self, (n, seq, qty): (usize, u32, u32)) -> Result<(), Broken> {
        self.note(|| format!("execution {n}, sequence {seq}, quantity {qty}"));
        let seq = NonZeroU32::new(seq).unwrap();
        let execution = ExecutionReport {
            key: ExecKey::new(ACCOUNT.parse().unwrap(), &format!("e{n}"), seq).unwrap(),
            side: self.venue.side,
            ..execution("a", i64::from(qty))
        };
        self.give(heard(VenueReport::Execution(execution)), None)
    }

    fn tell_history(&mut self) -> Result<(), Broken> {
        if self.venue.history == 0 {
            return Ok(());
        }
        self.venue.history -= 1;
        for n in 0..self.venue.execs.len() {
            let (seq, qty) = self.venue.execs[n];
            self.exec((n, seq, qty))?;
        }
        Ok(())
    }

    fn act(&mut self) -> Result<(), Broken> {
        match self.rng.below(20) {
            0..=2 => self.release(),
            3 => self.withdraw(),
            4 => self.want_it_dead(),
            5 | 6 => self.want_other_terms(),
            7 => {
                let time = self.rng.one_of(&[100 * MS, 1_000 * MS, 3_000 * MS]);
                self.pass(time)
            }
            8..=10 => {
                self.venue.take(&mut self.rng);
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
                if self.venue.questions > 0 {
                    self.venue.questions -= 1;
                    let status = if self.rng.chance(10) {
                        ReportedStatus::NotFound
                    } else {
                        self.venue.status()
                    };
                    self.venue.answer(status);
                }
                Ok(())
            }
            18 => self.tell_history(),
            _ => {
                if self.venue.rules.corrections && self.rng.chance(30) {
                    self.venue.correct(&mut self.rng);
                    self.note_the_venue();
                } else if self.rng.chance(20) {
                    // The order sync asks without a reason.
                    self.venue.questions += 1;
                }
                Ok(())
            }
        }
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
        self.wanted = true;
        self.note(|| format!("wanted dead: {cause}"));
        let order_id = self.id;
        self.give(What::Cancel { order_id, cause }, None)
    }

    fn want_other_terms(&mut self) -> Result<(), Broken> {
        let qty = self.rng.qty(4);
        let limits = match self.venue.side {
            Side::Sell => [150, 160],
            Side::Buy => [110, 120],
        };
        let cents = self.rng.one_of(&limits);
        self.note(|| format!("wanted: {qty} at {cents}"));
        let what = What::Change {
            order_id: self.id,
            qty: NonZeroU32::new(qty).unwrap(),
            price: OrderPrice::Limit(px(cents)),
        };
        self.give(what, None)
    }

    /// The venue behaves from here on, and everything arrives. What does the account say then?
    fn settle(&mut self) -> Result<(), Broken> {
        // One order sync at the end, so that a lost message explains nothing that is left.
        self.venue.questions += 1;
        self.venue.rules.repeats = false;
        for _ in 0..12 {
            while let Some(record) = self.waiting.pop() {
                self.give(What::Release(record), Some(record))?;
            }
            while !self.venue.inbox.is_empty() {
                self.venue.take(&mut self.rng);
                self.note_the_venue();
            }
            for _ in 0..std::mem::take(&mut self.venue.questions) {
                self.venue.answer(self.venue.status());
            }
            while let Some(msg) = self.venue.next_msg(&mut self.rng) {
                self.hear(&msg)?;
            }
            while let Some(msg) = self.venue.exec_msgs.pop() {
                self.exec(msg)?;
            }
            while self.venue.history > 0 {
                self.tell_history()?;
            }
            self.pass(3_000 * MS)?;
        }
        self.check_the_end()
    }

    fn check_the_end(&self) -> Result<(), Broken> {
        let state = self.desk.state(self.id);
        let (ledger, open, _) = self.desk.sums(self.id);
        // It says that the order works or waits. An unknown one has said that it needs help.
        let is_silent = matches!(
            state,
            OrderState::Acked
                | OrderState::Partial
                | OrderState::CancelPending
                | OrderState::ReplacePending
                | OrderState::Submitting
        );
        let Rules {
            channels_race,
            unordered,
            no_count,
            ..
        } = self.venue.rules;
        // What can be old raises the count and never lowers it. A smaller total without a count can
        // hide fills, so it does not lower it either (T-FSM-361).
        let can_be_more = self.lost || channels_race || unordered || no_count;
        match self.venue.state {
            _ if has_ended(state) && ledger != self.venue.filled() => {
                Err(format!("ENDED with {ledger} of {}", self.venue.filled()))
            }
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
    assert!(states.iter().eq(everywhere.iter()), "{states:?}");
}

#[test]
fn random_runs_free_nothing_that_can_fill_and_leave_nothing_hanging() {
    for rules in EVERY_VENUE {
        search(rules, 2_000);
    }
}

#[test]
#[ignore = "it takes minutes in a debug build"]
fn many_more_random_runs() {
    for rules in EVERY_VENUE {
        search(rules, 400_000);
    }
}
