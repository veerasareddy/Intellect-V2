//! Random runs at a broker where the owner sells beside the engine (13 §1, REQ-PRT-018).
//!
//! The broker here keeps its own count. What it says and what it is told are on their way for a
//! while, an execution and the word about its order each on their own. The engine is judged by what
//! has reached it: nothing new without room, and no excess that it leaves standing.

use super::hold::{among_all, under};
use super::protection::{EXIT, manual_of};
use super::random::Rng;
use super::timeout::that_waits;
use super::trade::{fill, history, holds};
use super::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Two trades buy up to 20 contracts each, and the first one always wants a target.
#[derive(Clone, Copy, Debug)]
struct Rules {
    /// The second one sells when something decides it. Otherwise it wants a target too.
    exits: bool,
    restarts: bool,
    /// The broker names an order of the owner in a way that says nothing about ours.
    in_doubt: bool,
    /// The trades with a target are of a strategy, which gives its entries a few seconds to fill.
    times_out: bool,
}

/// Each of them on and off, by the bits of the number.
const fn rules(number: u64) -> Rules {
    Rules {
        exits: number & 1 > 0,
        restarts: number & 2 > 0,
        in_doubt: number & 4 > 0,
        times_out: false,
    }
}

/// An order as the broker has it.
#[derive(Clone, Debug)]
struct Placed {
    number: u32,
    /// `None` for one of the owner.
    order_id: Option<OrderId>,
    terms: OrderTerms,
    filled: u32,
    status: ReportedStatus,
}

impl Placed {
    fn left(&self) -> u32 {
        match self.status {
            ReportedStatus::Working => self.terms.qty.get() - self.filled,
            _ => 0,
        }
    }

    fn sells(&self) -> bool {
        self.terms.side == Side::Sell
    }
}

/// What the engine has heard of an order of the owner.
#[derive(Clone, Copy, Debug, Default)]
struct Heard {
    /// What it sells in all: its quantity, and what had filled when it has ended.
    whole: i64,
    booked: i64,
}

struct Run {
    rng: Rng,
    rules: Rules,
    desk: Desk,
    at_broker: Vec<Placed>,
    executions: Vec<ExecutionReport>,
    commands: VecDeque<VenueCommand>,
    /// On their way to the engine.
    words: VecDeque<VenueReport>,
    fills: VecDeque<ExecutionReport>,
    /// The records whose command has not left.
    held: VecDeque<EventId>,
    /// Every order of the engine with its trade, the oldest first.
    made: Vec<(OrderId, usize)>,
    /// The trades with a sell that was made or has left since the last check.
    fresh: BTreeSet<usize>,
    trades: Vec<TradeId>,
    heard: BTreeMap<u32, Heard>,
    booked: BTreeSet<String>,
    /// What has happened that a run without it would not prove.
    seen: BTreeSet<&'static str>,
    trace: Vec<String>,
}

impl Run {
    fn new(seed: u64, rules: Rules) -> Self {
        let mut run = Self {
            rng: Rng::of(seed),
            rules,
            desk: Desk::new(),
            at_broker: Vec::new(),
            executions: Vec::new(),
            commands: VecDeque::new(),
            words: VecDeque::new(),
            fills: VecDeque::new(),
            held: VecDeque::new(),
            made: Vec::new(),
            fresh: BTreeSet::new(),
            trades: Vec::new(),
            heard: BTreeMap::new(),
            booked: BTreeSet::new(),
            seen: BTreeSet::new(),
            trace: Vec::new(),
        };
        run.desk.reads_back = false;
        let seconds = if rules.times_out {
            run.rng.one_of(&[2, 6, 15])
        } else {
            0
        };
        run.desk.timeouts = vec![(1, seconds)];
        for has_target in [true, !rules.exits] {
            let bought = if rules.times_out && has_target {
                that_waits(20, seconds)
            } else {
                manual_of(20, has_target.then_some(250_000))
            };
            run.does(entry(bought));
        }
        run.is_quiet(&[RUNG_INTERVAL]);
        run
    }

    fn does(&mut self, what: What) {
        let step = self.desk.step(what);
        self.reads(step);
    }

    fn reads(&mut self, step: Step) {
        self.trace.push(format!("  {:?}", events(&step)));
        for record in &step.records {
            match &record.event {
                Event::OrderCreated(created) => {
                    let known = self.trades.iter().position(|it| *it == created.trade_id);
                    let trade = known.unwrap_or(self.trades.len());
                    if known.is_none() {
                        self.trades.push(created.trade_id);
                    }
                    self.made.push((created.order_id, trade));
                    self.fresh.insert(trade);
                    self.held.push_back(record.event_id);
                }
                Event::OrderNotSent(kept)
                    if kept.reason.code == ReasonCode::SellWouldExceedLong =>
                {
                    self.seen
                        .insert("a sell was kept back when it was to leave");
                }
                Event::OrderCancelRequested(wanted) if !wanted.is_wish => {
                    self.held.push_back(record.event_id);
                    if wanted.cause == CancelCause::ExcessRule {
                        self.seen.insert("the excess rule has cancelled");
                    }
                    if wanted.cause == CancelCause::EntryTimeout {
                        let (filled, ..) = self.desk.sums(wanted.order_id);
                        self.seen.insert(if filled > 0 {
                            "the time of an entry was over after a part of it"
                        } else {
                            "the time of an entry was over before any fill"
                        });
                    }
                }
                _ => {}
            }
        }
        for command in &step.commands {
            if let VenueCommand::Place { order, .. } = command {
                let mut made = self.made.iter();
                let (_, trade) = made.find(|(id, _)| *id == order.order_id).unwrap();
                self.fresh.insert(*trade);
            }
        }
        self.commands.extend(step.commands);
        for query in &step.queries {
            let answer = match query {
                VenueQuery::Order { order, .. } => self.word_on(order.order_id),
                VenueQuery::Orders { .. } => self.list(),
                VenueQuery::Executions { .. } => history(self.executions.clone()),
                VenueQuery::Positions { .. } => holds(self.long()),
                query => panic!("{query:?}"),
            };
            let What::Report(answer) = answer else {
                panic!("{answer:?}");
            };
            self.words.push_back(*answer);
        }
    }

    // The broker.

    fn long(&self) -> i64 {
        let signed = |it: &Placed| i64::from(it.filled) * if it.sells() { -1 } else { 1 };
        self.at_broker.iter().map(signed).sum()
    }

    fn shows(&self, it: &Placed) -> OrderReport {
        let ids = match it.order_id {
            None if self.rules.in_doubt => under(&format!("H{}", it.number)),
            _ => numbered(&it.number.to_string()),
        };
        OrderReport {
            order_id: it.order_id,
            ids,
            answer_to: None,
            filled: Some(Qty::new(it.filled.into())),
            status: it.status.clone(),
            ..among_all("H", it.terms, 0)
        }
    }

    fn says(&mut self, place: usize) {
        let report = self.shows(&self.at_broker[place]);
        self.words.push_back(VenueReport::Order(report));
    }

    /// The answer to a question for one order. What has left is there by then.
    fn word_on(&mut self, order_id: OrderId) -> What {
        while !self.commands.is_empty() {
            self.command_arrives();
        }
        let found = self
            .at_broker
            .iter()
            .find(|it| it.order_id == Some(order_id));
        let report = found.map_or_else(
            || report(order_id, ReportedStatus::NotFound, 0),
            |it| self.shows(it),
        );
        told(OrderReport {
            answer_to: Some(NO),
            ..report
        })
    }

    fn list(&self) -> What {
        listed(self.at_broker.iter().map(|it| self.shows(it)).collect())
    }

    /// Fills some of an order, whoever sent it.
    fn fills(&mut self, place: usize) {
        let it = &self.at_broker[place];
        // The entries stay open until their time is over, so that no trade ends by a fill of them.
        let most = it.left().saturating_sub(u32::from(!it.sells()));
        // Nobody can sell what is not there: neither engine nor broker goes short here.
        let long = u32::try_from(self.long()).unwrap();
        let most = if it.sells() { most.min(long) } else { most };
        if most == 0 {
            return;
        }
        let qty = self.rng.qty(most.min(6));
        let it = &mut self.at_broker[place];
        it.filled += qty;
        if it.left() == 0 {
            it.status = ReportedStatus::Filled;
        }
        let signed = i64::from(qty) * if it.sells() { -1 } else { 1 };
        let cents = if it.sells() { 160 } else { 120 };
        let id = format!("E{}", self.executions.len());
        let at = self.desk.now / (1_000 * MS);
        let execution = ExecutionReport {
            ids: self.shows(&self.at_broker[place]).ids,
            ..fill(self.at_broker[place].number, &id, signed, cents, at)
        };
        self.trace
            .push(format!("fills {:?}", self.at_broker[place]));
        self.executions.push(execution.clone());
        self.fills.push_back(execution);
        self.says(place);
    }

    fn command_arrives(&mut self) {
        let place_of = |run: &Self, order: OrderId| {
            let mut all = run.at_broker.iter();
            all.position(|it| it.order_id == Some(order)).unwrap()
        };
        match self.commands.pop_front() {
            None => {}
            Some(VenueCommand::Place { order, terms, .. }) => {
                let number = order.identity.native_order_id.unwrap().to_string();
                self.at_broker.push(Placed {
                    number: number.parse().unwrap(),
                    order_id: Some(order.order_id),
                    terms,
                    filled: 0,
                    status: ReportedStatus::Working,
                });
                self.says(self.at_broker.len() - 1);
            }
            Some(VenueCommand::Cancel { order }) => {
                let place = place_of(self, order.order_id);
                if self.rng.chance(25) {
                    self.fills(place);
                    self.seen.insert("a fill came before the cancel");
                }
                if self.at_broker[place].left() == 0 || self.rng.chance(15) {
                    let refused = OrderReport {
                        status: ReportedStatus::CancelRefused,
                        ..self.shows(&self.at_broker[place])
                    };
                    self.words.push_back(VenueReport::Order(refused));
                    return;
                }
                self.at_broker[place].status = ReportedStatus::Cancelled;
                self.says(place);
            }
            Some(command) => panic!("{command:?}"),
        }
    }

    // The owner at the broker.

    fn owner(&mut self) {
        let is_open = |it: &Placed| it.order_id.is_none() && it.left() > 0;
        let places = 0..self.at_broker.len();
        let open: Vec<_> = places.filter(|it| is_open(&self.at_broker[*it])).collect();
        let act = self.rng.below(4);
        if open.is_empty() || act == 0 && open.len() < 3 {
            let number = 500 + u32::try_from(self.at_broker.len()).unwrap();
            let qty = self.rng.qty(5);
            self.trace
                .push(format!("the owner sells {qty} as {number}"));
            self.at_broker.push(Placed {
                number,
                order_id: None,
                terms: terms(Side::Sell, qty, 160),
                filled: 0,
                status: ReportedStatus::Working,
            });
            let place = self.at_broker.len() - 1;
            // One at the market fills at once.
            if self.rng.chance(50) {
                self.fills(place);
            }
            return self.says(place);
        }
        let place = self.rng.one_of(&open);
        match act {
            1 => {
                self.trace.push(format!("the owner cancels {place}"));
                self.at_broker[place].status = ReportedStatus::Cancelled;
            }
            2 => {
                let more = self.at_broker[place].terms.qty.get() + self.rng.qty(3);
                self.trace
                    .push(format!("the owner changes {place} to {more}"));
                self.at_broker[place].terms.qty = NonZeroU32::new(more).unwrap();
            }
            _ => return self.fills(place),
        }
        self.says(place);
    }

    // What the engine is told.

    fn hears(&mut self, word: VenueReport) {
        match &word {
            VenueReport::Order(report) => self.notes(report),
            VenueReport::Orders { orders, .. } => orders.iter().for_each(|it| self.notes(it)),
            VenueReport::Execution(execution) => self.books(execution),
            VenueReport::Executions { executions, .. } => {
                executions.iter().for_each(|it| self.books(it));
            }
            _ => {}
        }
        self.trace.push(format!("hears {word:?}"));
        self.does(heard(word));
    }

    fn notes(&mut self, report: &OrderReport) {
        if report.order_id.is_some() {
            return;
        }
        let filled = report.filled.unwrap().get();
        let qty = report.terms.as_ref().unwrap().qty.get();
        let works = report.status == ReportedStatus::Working;
        let known = self.heard.entry(number_of(&report.ids)).or_default();
        known.whole = if works { qty } else { filled };
    }

    fn books(&mut self, execution: &ExecutionReport) {
        let number = number_of(&execution.ids);
        let is_new = self
            .booked
            .insert(execution.key.native_exec_id().to_owned());
        if is_new && number >= 500 {
            self.heard.entry(number).or_default().booked += execution.qty.get();
        }
    }

    // What the engine does.

    /// An exit of any quantity that has room. The ones of the ladder are in `exits`.
    fn exits(&mut self) {
        let trade_id = self.trades[1];
        let bound = self.desk.account.bound();
        let share = self.desk.account.trades.ledger.get(trade_id).unwrap();
        let room = bound.room(share, EXIT, None);
        if !self.rules.exits || room <= 0 || bound.overlap(&share.id.exposure).is_some() {
            return;
        }
        let qty = self.rng.qty(room.try_into().unwrap());
        self.trace.push(format!("an exit of {qty}, room {room}"));
        let step = self.desk.sell_of(trade_id, EXIT, qty);
        self.reads(step);
        self.seen.insert("an exit went out");
        self.does(What::Tick);
    }

    fn restarts(&mut self) {
        while !self.commands.is_empty() {
            self.command_arrives();
        }
        self.trace.push("restart".to_owned());
        self.words.clear();
        self.fills.clear();
        self.held.clear();
        // The executions of the owner are in the journal, and nothing else of the owner's.
        for known in self.heard.values_mut() {
            known.whole = 0;
        }
        let step = self.desk.restart();
        self.reads(step);
        // The comparison after a restart asks for both (M1-35).
        self.desk.asks_for_all();
        for answer in [history(self.executions.clone()), self.list()] {
            let What::Report(answer) = answer else {
                panic!("{answer:?}");
            };
            self.words.push_back(*answer);
        }
        self.seen.insert("a restart");
    }

    fn acts(&mut self) {
        match self.rng.below(20) {
            0..=1 => {
                let entry = self.rng.below(2);
                self.fills(entry);
            }
            2..=3 => {
                let place = self.rng.below(self.at_broker.len());
                if self.at_broker[place].order_id.is_some() {
                    self.fills(place);
                }
            }
            4..=5 => self.owner(),
            6..=8 => self.command_arrives(),
            9..=11 => {
                if let Some(word) = self.words.pop_front() {
                    self.hears(word);
                }
            }
            12..=13 => {
                if let Some(execution) = self.fills.pop_front() {
                    self.hears(VenueReport::Execution(execution));
                }
            }
            14..=16 => {
                if let Some(record) = self.held.pop_front() {
                    self.leaves(record);
                }
            }
            17 => {
                let time = self.rng.one_of(&[100 * MS, RUNG_INTERVAL, ACK_TIMEOUT]);
                self.passes(time);
            }
            18 => self.exits(),
            _ => {
                if self.rules.restarts && self.rng.chance(25) {
                    self.restarts();
                }
            }
        }
    }

    fn leaves(&mut self, record: EventId) {
        if self.rng.chance(10) {
            self.trace.push("withdrawn".to_owned());
            let reason = reason();
            return self.does(What::Withdraw { record, reason });
        }
        self.trace.push("released".to_owned());
        self.does(What::Release(record));
    }

    fn passes(&mut self, time: i64) {
        self.trace.push(format!("{} ms pass", time / MS));
        self.desk.now += time;
        self.does(What::Tick);
    }

    /// Everything arrives, and each of these times passes without anybody doing something new. So
    /// the engine has to be content before the time passes.
    fn is_quiet(&mut self, times: &[i64]) {
        for time in times {
            let mut steps = 0;
            loop {
                steps += 1;
                assert!(steps < MOST_WITHOUT_A_FACT, "NO REST {:?}", self.rules);
                if let Some(execution) = self.fills.pop_front() {
                    self.hears(VenueReport::Execution(execution));
                } else if let Some(word) = self.words.pop_front() {
                    self.hears(word);
                } else if let Some(record) = self.held.pop_front() {
                    self.does(What::Release(record));
                } else if !self.commands.is_empty() {
                    self.command_arrives();
                } else {
                    break;
                }
            }
            self.passes(*time);
        }
    }

    // What has to be true.

    /// The sells of the engine that can still fill, by what its account says.
    fn open_sells(&self) -> Vec<Sell> {
        let made = self.made.iter().filter_map(|(order_id, trade)| {
            let order = self.desk.account.order(*order_id)?;
            let open = i64::from(self.desk.sums(*order_id).1);
            (order.created().terms.side == Side::Sell && open > 0).then(|| Sell {
                open,
                trade: *trade,
                is_exit: order.created().purpose == EXIT,
                is_unsure: matches!(
                    order.state(),
                    OrderState::Submitting | OrderState::Unknown(_)
                ),
                works: matches!(order.state(), OrderState::Acked | OrderState::Partial),
                goes: order.is_being_ended() || order.has_ended(),
            })
        });
        made.collect()
    }

    fn held_by(&self, trade: usize) -> i64 {
        let ledger = &self.desk.account.trades.ledger;
        ledger
            .get(self.trades[trade])
            .map_or(0, |share| share.held())
    }

    /// Two bounds, for each trade and for the contract, each judged as 13 §1 writes it.
    fn check(&mut self) -> Result<(), String> {
        let fresh = std::mem::take(&mut self.fresh);
        let sells = self.open_sells();
        let resting: i64 = self
            .heard
            .values()
            .map(|it| (it.whole - it.booked).max(0))
            .sum();
        let sold: i64 = self.heard.values().map(|it| it.booked).sum();
        let unsure: i64 = sells
            .iter()
            .filter(|it| it.is_unsure)
            .map(|it| it.open)
            .sum();
        // What nobody can tell from an order of the engine is that order until somebody can.
        let doubt = if self.rules.in_doubt { unsure } else { 0 };
        let mut bounds = vec![(None, self.held_by(0) + self.held_by(1), resting + sold)];
        bounds.extend((0..2).map(|trade| (Some(trade), self.held_by(trade), resting)));
        for (trade, held, others) in bounds {
            let own = sells
                .iter()
                .filter(|it| trade.is_none_or(|trade| it.trade == trade));
            let own: Vec<_> = own.collect();
            let sum: i64 = own.iter().map(|it| it.open).sum();
            let mut new = fresh.iter();
            let has_new = new.any(|of| trade.is_none_or(|trade| trade == *of));
            if has_new && sum > 0 && sum + others > held {
                return Err(format!(
                    "NO ROOM for a new one: {trade:?} {sum}+{others}>{held}"
                ));
            }
            let counted = (others - doubt).max(0);
            if sum == 0 || sum + counted <= held {
                continue;
            }
            self.seen.insert("too many sells");
            let mut stay = own.iter().filter(|it| !it.goes);
            let Some(stays) = stay.next() else {
                continue;
            };
            // Nobody doubts what this one is, so all of the others counts beside it.
            let may_stay = stays.works
                && stays.open + others <= held
                && own.iter().all(|it| !it.is_exit)
                && stay.next().is_none();
            if !may_stay {
                return Err(format!("LEFT standing: {trade:?} {own:?}+{others}>{held}"));
            }
            self.seen.insert("the oldest one stays");
        }
        Ok(())
    }

    /// When nothing happens any more, the sells at the broker are within what is held there, and
    /// the first trade has a sell for all that there is room for.
    fn comes_to_rest(&mut self) -> Result<(), String> {
        self.is_quiet(&[RUNG_INTERVAL; 8]);
        self.is_quiet(&[MIN_SETTLE, MIN_SETTLE, RUNG_INTERVAL, RUNG_INTERVAL]);
        let sum = |is_own: bool| -> i64 {
            let all = self.at_broker.iter().filter(|it| it.sells());
            let all = all.filter(|it| it.order_id.is_some() == is_own);
            all.map(|it| i64::from(it.left())).sum()
        };
        let (own, others, long) = (sum(true), sum(false), self.long());
        if own > 0 && own + others > long {
            return Err(format!("TOO MANY at rest: {own}+{others}>{long}"));
        }
        // A sell that had not left before a restart is unknown until the ledger agrees with the
        // broker. Sales of nobody are in the way of that until the owner has assigned them.
        if self.open_sells().iter().any(|it| it.is_unsure) {
            self.seen.insert("left to the owner");
            return Ok(());
        }
        self.seen.insert("everything is settled");
        let entry = &self.at_broker[0];
        if self.rules.times_out && entry.left() > 0 {
            return Err(format!("STILL BUYS after its time: {entry:?}"));
        }
        let of_the_first = self.open_sells().into_iter().filter(|it| it.trade == 0);
        let covered: i64 = of_the_first.map(|it| it.open).sum();
        let elsewhere = own - covered;
        let share = self.desk.account.trades.ledger.get(self.trades[0]).unwrap();
        let room = (long - elsewhere).min(share.held()) - others;
        // An exit of the other trade keeps the room for all that this one still has to sell.
        let kept = if self.rules.exits && elsewhere > 0 {
            self.held_by(1) - elsewhere
        } else {
            0
        };
        if covered < (room - kept).min(share.held()) {
            return Err(format!("UNCOVERED {covered}, room {room}, kept {kept}"));
        }
        Ok(())
    }
}

#[derive(Debug)]
struct Sell {
    trade: usize,
    open: i64,
    is_exit: bool,
    /// Nobody knows what became of it, or it has no answer yet.
    is_unsure: bool,
    works: bool,
    /// Somebody ends it, or no command reaches it any more.
    goes: bool,
}

fn number_of(ids: &ReportedIds) -> u32 {
    let host_id = ids.host_ids.first().map(ToString::to_string);
    let number = ids.native_order_id.as_ref().map(ToString::to_string);
    let name = host_id.or(number).unwrap();
    name.trim_start_matches('H').parse().unwrap()
}

/// Runs that have found a fault.
const FOUND: [u64; 4] = [9_005_030, 9_008_642, 9_009_701, 9_011_870];

/// What has happened in all of these runs, when nothing broke.
fn runs(times_out: bool) -> BTreeSet<&'static str> {
    let mut seen = BTreeSet::new();
    for seed in (0..320).chain(FOUND) {
        let of_the_seed = rules(seed % 8);
        let mut run = Run::new(
            seed,
            Rules {
                times_out,
                ..of_the_seed
            },
        );
        let broken = (0..150).find_map(|_| {
            run.acts();
            run.check().err()
        });
        if let Some(broken) = broken.or_else(|| run.comes_to_rest().err()) {
            let from = run.trace.len().saturating_sub(60);
            let trace = run.trace[from..].join("\n");
            panic!("{trace}\n{broken} in run {seed} with {:?}", run.rules);
        }
        seen.append(&mut run.seen);
    }
    seen
}

const EXPECTED: [&str; 9] = [
    "a fill came before the cancel",
    "a restart",
    "a sell was kept back when it was to leave",
    "an exit went out",
    "everything is settled",
    "left to the owner",
    "the excess rule has cancelled",
    "the oldest one stays",
    "too many sells",
];

#[test]
fn t_prt_015_no_run_leaves_more_sells_than_contracts() {
    assert_eq!(runs(false), BTreeSet::from(EXPECTED));
}

/// The entries of a strategy end at any moment, with any part filled. What has filled keeps its
/// sell, and nothing more is sold.
#[test]
fn the_time_of_an_entry_leaves_every_filled_part_with_its_sell() {
    let mut expected = BTreeSet::from(EXPECTED);
    expected.extend([
        "the time of an entry was over after a part of it",
        "the time of an entry was over before any fill",
    ]);
    assert_eq!(runs(true), expected);
}
