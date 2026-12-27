//! Random runs of the stop ladder (08 §Stop ladder).
//!
//! The broker here keeps its own count. It loses answers, refuses what it is asked for, ends orders
//! by itself and calls some ended that work on. Fills come at any time, the bid rises, falls and
//! goes, records are too late, and the connection breaks. The exits are judged by what leaves for
//! the broker and by what is there.

use super::super::sell_bound::{in_full, is_exit};
use super::hold::among_all;
use super::ladder::{MINUTE, bid_of, in_short, no_record, rejected};
use super::protection::{EXIT, manual_of};
use super::random::Rng;
use super::trade::{fill, history, holds};
use super::unknown::settled_with_the_broker;
use super::*;
use intellect_core::trading_types::{LadderState, LadderStep};
use std::collections::{BTreeMap, VecDeque};

/// What the re-check says when it refuses an order for good. No other rule of a run says it.
const REFUSED: ReasonCode = ReasonCode::IntentExpired;

#[derive(Clone, Copy, Debug)]
struct Rules {
    in_place: bool,
    /// The trade that exits wanted a target before.
    target: bool,
    /// Another trade holds the same contract, with a target.
    other: bool,
    /// The owner sells at the broker.
    owner: bool,
    restarts: bool,
    /// The broker calls orders cancelled that work on.
    wrong_ends: bool,
}

/// Each of them on and off, by the bits of the number.
const fn rules(number: u64) -> Rules {
    Rules {
        in_place: number & 1 > 0,
        target: number & 2 > 0,
        other: number & 4 > 0,
        owner: number & 8 > 0,
        restarts: number & 16 > 0,
        wrong_ends: number & 32 > 0,
    }
}

/// The shipped values, and what else the owner can set (18 §Shields).
const SETTINGS: [fn(u64) -> LadderSettings; 4] = [
    |_| SHIPPED,
    |_| SHIPPED,
    |_| LadderSettings {
        reprices: 0,
        ticks_below_bid: 0,
        ..SHIPPED
    },
    |_| LadderSettings {
        reprices: 10,
        ticks_below_bid: 5,
        ..SHIPPED
    },
];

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
    /// The trade of every order of the engine.
    made: BTreeMap<OrderId, TradeId>,
    /// The trade whose exits are judged.
    trade: TradeId,
    /// The other one, which exits too.
    other: Option<TradeId>,
    /// The position that the broker has named to the engine last.
    named: Option<i64>,
    bid: i64,
    /// The last limit of the exit that has left for the broker.
    lowest: Option<Px>,
    /// Nothing goes wrong any more.
    is_calm: bool,
    /// How often the exit went from one state to another one.
    ways: BTreeMap<String, u32>,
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
            made: BTreeMap::new(),
            trade: TradeId::draw(&mut SeededIds::new(9), TsNs(START)).unwrap(),
            other: None,
            named: None,
            bid: 50,
            lowest: None,
            is_calm: true,
            ways: BTreeMap::new(),
            trace: Vec::new(),
        };
        run.desk.reads_back = false;
        if !rules.in_place {
            run.desk.capabilities.replace_mode = ReplaceMode::CancelThenPlace;
        }
        run.desk.ladder = run.rng.one_of(&SETTINGS);
        run.does(entry(manual_of(20, rules.target.then_some(250_000))));
        run.trade = *run.made.values().next().unwrap();
        if rules.other {
            run.does(entry(manual_of(20, Some(250_000))));
            let first = run.trade;
            let second = *run.made.values().find(|it| **it != first).unwrap();
            let both = [(first, second), (second, first)];
            let (trade, other) = run.rng.one_of(&both);
            (run.trade, run.other) = (trade, Some(other));
        }
        run.is_quiet(100 * MS);
        for entry in 0..run.at_broker.len() {
            run.fills(entry);
        }
        run.is_quiet(100 * MS);
        run.is_calm = false;
        run
    }

    fn fails(&self, what: &str) -> ! {
        let from = self.trace.len().saturating_sub(70);
        let trace = self.trace[from..].join("\n");
        let run = self.trace.iter().find(|it| it.starts_with("run "));
        let orders = self.desk.account.orders.all().map(|it| {
            let created = it.created();
            let is_its = created.trade_id == self.trade;
            let (state, filled) = (it.state(), it.filled_qty());
            format!(
                "{is_its} {:?} {:?} {filled} {state:?}",
                created.purpose,
                it.terms()
            )
        });
        let orders = Vec::from_iter(orders).join("\n");
        panic!(
            "{trace}\n{orders}\n{what} in {run:?} at {:?} with {:?}",
            self.state(),
            self.rules
        );
    }

    /// The rungs count together.
    fn counts(&mut self, way: &str) {
        let rungs = ["RUNG0", "RUNG1", "RUNG2", "RUNG3"];
        let way = rungs
            .iter()
            .fold(way.to_owned(), |way, rung| way.replace(rung, "RUNG"));
        *self.ways.entry(way).or_default() += 1;
    }

    fn state(&self) -> Option<LadderState> {
        self.desk.account.exit(self.trade).map(Exit::state)
    }

    fn is_of_the_exit(&self, order_id: OrderId) -> bool {
        let order = self.desk.account.order(order_id).unwrap();
        self.made[&order_id] == self.trade && is_exit(order)
    }

    fn does(&mut self, what: What) {
        let before = self.state();
        let step = self.desk.step(what);
        self.reads(step, before.as_ref());
    }

    fn reads(&mut self, step: Step, before: Option<&LadderState>) {
        self.trace.push(format!("  {:?}", events(&step)));
        for record in &step.records {
            match &record.event {
                Event::OrderCreated(created) => {
                    self.made.insert(created.order_id, created.trade_id);
                    self.held.push_back(record.event_id);
                }
                Event::OrderCancelRequested(wanted) if !wanted.is_wish => {
                    self.held.push_back(record.event_id);
                }
                Event::OrderReplaceRequested(_) => self.held.push_back(record.event_id),
                _ => {}
            }
        }
        self.judges(&step, before);
        if self.desk.connected {
            self.commands.extend(step.commands);
        }
        for query in &step.queries {
            let answer = match query {
                VenueQuery::Order { order, .. } => self.word_on(order.order_id),
                VenueQuery::Orders { .. } => self.list(),
                VenueQuery::Executions { .. } => history(self.executions.clone()),
                VenueQuery::Positions { .. } => holds(self.long()),
                query => panic!("{query:?}"),
            };
            self.hears_later(answer);
        }
    }

    fn hears_later(&mut self, what: What) {
        let What::Report(word) = what else {
            panic!("{what:?}");
        };
        if self.desk.connected {
            self.words.push_back(*word);
        }
    }

    // What has to be true.

    fn judges(&mut self, step: &Step, before: Option<&LadderState>) {
        let after = self.state();
        let name = |state: Option<&LadderState>| match state {
            Some(_) => in_short(self.desk.account.exit(self.trade).unwrap()),
            None => "—".to_owned(),
        };
        let now = name(after.as_ref());
        let was = before.map_or("—".to_owned(), |state| match state {
            LadderState::Clearing { next } => format!("CLEARING {next}"),
            LadderState::Held { next, cause } => format!("HELD {next} {}", cause.code),
            state => state.to_string(),
        });
        let is_over = |state: Option<&LadderState>| matches!(state, None | Some(LadderState::Done));
        if is_over(before) && !is_over(after.as_ref()) {
            self.lowest = None;
        }
        // No rung comes before the first one, so a hold there ends the bound.
        if let Some(LadderState::Held { next, .. }) = before
            && *next == LadderStep::Rung0
        {
            self.lowest = None;
        }
        if was != now {
            self.trace.push(format!("  {was} > {now}"));
            self.counts(&format!("{was} > {now}"));
        }
        let exit = self.desk.account.exit(self.trade);
        if let Some(NotClosed::NotCancelled(_)) = exit.and_then(Exit::not_closed) {
            self.counts("a cancel did not work");
        }
        if let Some(LadderState::Held { cause, .. }) = &after
            && cause.code == ReasonCode::SellWouldExceedLong
            && before != after.as_ref()
            && !self.is_by_a_known_number(cause)
        {
            self.fails("THE EXIT WAITS for a number that nobody has named");
        }
        let is_held = matches!(after, Some(LadderState::Held { .. }));
        self.creates_one_at_most(step, is_held, is_over(after.as_ref()));
        self.leaves_nothing_beside(step, is_held);
        if !is_over(after.as_ref()) {
            let sells = self.desk.account.orders.sells();
            let own = sells.filter(|it| self.made[&it.created().order_id] == self.trade);
            let open = own.filter(|it| it.open_qty() > 0 && !it.came_back());
            if open.count() > 1 {
                self.fails("TWO SELLS can fill");
            }
        }
    }

    /// Whether the room that the reason names is what one of these leaves beside the sells that it
    /// names: the position that the broker has named last, the executions, or what the trade holds.
    fn is_by_a_known_number(&self, cause: &Reason) -> bool {
        let number = |value: &EvidenceValue| match value {
            EvidenceValue::Integer(number) => *number,
            other => panic!("{other:?}"),
        };
        let EvidenceValue::Items(sells) = &cause.evidence["sells"] else {
            panic!("{cause:?}");
        };
        let is_of_the_other = |sell: &&BTreeMap<String, EvidenceValue>| {
            let of_the_other = self.made.iter().filter(|(_, it)| Some(**it) == self.other);
            let mut names = of_the_other.map(|(id, _)| EvidenceValue::Text(in_full(*id)));
            names.any(|name| name == sell["order"])
        };
        let all: i64 = sells.iter().map(|sell| number(&sell["qty"])).sum();
        let of_the_other = sells.iter().filter(is_of_the_other);
        let of_the_other: i64 = of_the_other.map(|sell| number(&sell["qty"])).sum();

        let ledger = &self.desk.account.trades.ledger;
        let share = ledger.get(self.trade).unwrap();
        let exposure = &share.id.exposure;
        let sales = ledger.open_unmatched(&exposure.account);
        let sales = sales.filter(|it| it.side == Side::Sell);
        let sales: i64 = sales.map(|it| it.qty.get()).sum();
        let long = ledger.held(exposure).unwrap() - sales;
        let by_the_contract = self.named.into_iter().chain([long]);
        let by_the_trade = share.held() + of_the_other;
        let mut limits = by_the_contract.chain([by_the_trade]);
        let room = number(&cause.evidence["room_qty"]);
        limits.any(|limit| (limit - all).max(0) == room)
    }

    /// One order in a step, for no more than there is room, and none while it is held or over.
    fn creates_one_at_most(&self, step: &Step, is_held: bool, is_over: bool) {
        let created = step
            .records
            .iter()
            .filter_map(|record| match &record.event {
                Event::OrderCreated(it) if self.is_of_the_exit(it.order_id) => Some(it.order_id),
                _ => None,
            });
        let created: Vec<_> = created.collect();
        if created.len() > 1 || is_held && !created.is_empty() || is_over && !created.is_empty() {
            self.fails("TOO MANY ORDERS in one step");
        }
        for order_id in created {
            let order = self.desk.account.order(order_id).unwrap();
            let share = self.desk.account.trades.ledger.get(self.trade).unwrap();
            let bound = self.desk.account.bound();
            let room = bound.room(share, order.created().purpose, Some(order_id));
            if i64::from(order.open_qty()) > room.min(share.held()) {
                self.fails("NO ROOM for the order");
            }
        }
        let is_asked = |record: &Record| match &record.event {
            Event::OrderCancelRequested(it) => self.is_its_cancel(it.order_id) && !it.is_wish,
            Event::OrderReplaceRequested(it) => self.is_of_the_exit(it.order_id),
            _ => false,
        };
        if is_held && step.records.iter().any(is_asked) {
            self.fails("A HELD EXIT wants something of the venue");
        }
    }

    /// Whether a cancel of this order is one that its trade may not send while the exit is held (13
    /// §5, "nothing is sent from it").
    fn is_its_cancel(&self, order_id: OrderId) -> bool {
        let order = self.desk.account.order(order_id).unwrap();
        let is_its_sell =
            self.made[&order_id] == self.trade && order.created().terms.side == Side::Sell;
        let is_forbidden = |cause: CancelCause| match cause {
            // The exit's own, and that of a target which the exit has taken over.
            CancelCause::StopLadder | CancelCause::Replacement => true,
            // In every state (08 §Stop ladder, T-FSM-312).
            CancelCause::CameBack => false,
            // In every state (08 §Protection, T-FSM-158).
            CancelCause::ExcessRule => false,
            // The owner's own word, which no hold of the engine stops (T-FSM-270, T-FSM-296).
            CancelCause::Owner | CancelCause::OwnerTakesOver { .. } => false,
            // They end entries (12 §4, 13 §5d, 16 §4, T-FSM-100, T-FSM-137), so a sell never has
            // one.
            CancelCause::EntryTimeout
            | CancelCause::KillSwitch
            | CancelCause::TradeWindowClosed
            | CancelCause::PlatformStopping
            | CancelCause::StrategyNotActive
            | CancelCause::EntryRemainder => true,
        };
        // One that nobody wants is a fault too.
        is_its_sell && order.wanted_dead_by().is_none_or(is_forbidden)
    }

    /// What leaves for the broker is never dearer than what has left before it, and nothing that
    /// can fill is beside it there. The broker's own count says so.
    fn leaves_nothing_beside(&mut self, step: &Step, is_held: bool) {
        for command in &step.commands {
            let (order, terms) = match command {
                VenueCommand::Place { order, terms, .. }
                | VenueCommand::Replace { order, terms, .. } => (order.order_id, *terms),
                VenueCommand::Cancel { order } => {
                    if is_held && self.is_its_cancel(order.order_id) {
                        self.fails("A HELD EXIT cancels");
                    }
                    continue;
                }
            };
            if !self.is_of_the_exit(order) {
                continue;
            }
            if is_held {
                self.fails("A HELD EXIT sends");
            }
            let beside = self.at_broker.iter().any(|it| {
                let is_own = |id: OrderId| id != order && self.made[&id] == self.trade;
                it.sells() && it.left() > 0 && it.order_id.is_some_and(is_own)
            });
            if beside && !self.rules.wrong_ends {
                self.fails("A SELL WORKS BESIDE at the broker");
            }
            if let OrderPrice::Limit(limit) = terms.price {
                if self.lowest.is_some_and(|lowest| limit > lowest) {
                    self.fails("THE PRICE RISES");
                }
                self.lowest = Some(limit);
            }
        }
    }

    /// Where nobody sells but the engine, and the broker says what is true, its sells there are
    /// never more than what is held.
    fn is_within_the_long(&self) {
        let own: u32 = (self.at_broker.iter().filter(|it| it.sells()))
            .map(Placed::left)
            .sum();
        let is_told_the_truth = !self.rules.owner && !self.rules.wrong_ends;
        if is_told_the_truth && i64::from(own) > self.long() {
            self.fails("OVERSOLD at the broker");
        }
    }

    // The broker.

    fn long(&self) -> i64 {
        let signed = |it: &Placed| i64::from(it.filled) * if it.sells() { -1 } else { 1 };
        self.at_broker.iter().map(signed).sum()
    }

    fn shows(&self, it: &Placed) -> OrderReport {
        let ids = ReportedIds {
            host_ids: vec![native(&format!("H{}", it.number))],
            ..numbered(&it.number.to_string())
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
        self.hears_later(told(report));
    }

    /// The same, with another word on how the order stands.
    fn says_that(&mut self, place: usize, status: ReportedStatus) {
        let report = self.shows(&self.at_broker[place]);
        self.hears_later(told(OrderReport { status, ..report }));
    }

    /// The answer to a question for one order. What has left is there by then.
    fn word_on(&mut self, order_id: OrderId) -> What {
        while !self.commands.is_empty() {
            self.command_arrives();
        }
        // In the end the broker is sure that it never had the order.
        let none = if self.is_calm {
            ReportedStatus::NotAccepted
        } else {
            ReportedStatus::NotFound
        };
        let mut all = self.at_broker.iter();
        let found = all.find(|it| it.order_id == Some(order_id));
        let report = found.map_or_else(|| report(order_id, none, 0), |it| self.shows(it));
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
        // The entries stay open, so that no trade ends.
        let most = if it.sells() {
            it.left()
        } else {
            it.left().saturating_sub(1)
        };
        self.fills_up_to(place, most.min(6));
    }

    fn fills_up_to(&mut self, place: usize, most: u32) {
        let it = &self.at_broker[place];
        // Nobody can sell what is not there.
        let long = u32::try_from(self.long()).unwrap();
        let most = if it.sells() { most.min(long) } else { most };
        if most == 0 || self.desk.closed.is_some() {
            return;
        }
        let qty = if self.is_calm && it.sells() {
            most
        } else {
            self.rng.qty(most)
        };
        let it = &mut self.at_broker[place];
        it.filled += qty;
        if it.left() == 0 {
            it.status = ReportedStatus::Filled;
        }
        let signed = i64::from(qty) * if it.sells() { -1 } else { 1 };
        let cents = if it.sells() { 45 } else { 120 };
        let id = format!("E{}", self.executions.len());
        let at = self.desk.now / (1_000 * MS);
        let execution = fill(it.number, &id, signed, cents, at);
        self.trace
            .push(format!("fills {:?}", self.at_broker[place]));
        self.executions.push(execution.clone());
        if self.desk.connected {
            self.fills.push_back(execution);
        }
        self.says(place);
    }

    fn chance(&mut self, percent: u64) -> bool {
        !self.is_calm && self.rng.chance(percent)
    }

    fn place_of(&self, order_id: OrderId) -> usize {
        let mut all = self.at_broker.iter();
        all.position(|it| it.order_id == Some(order_id)).unwrap()
    }

    fn command_arrives(&mut self) {
        let Some(command) = self.commands.pop_front() else {
            return;
        };
        self.trace.push(format!("arrives {command:?}"));
        let is_lost = self.chance(10);
        let had = self.words.len();
        match command {
            VenueCommand::Place { order, terms, .. } => self.is_placed(order, terms),
            VenueCommand::Cancel { order } => {
                let place = self.place_of(order.order_id);
                if self.chance(30) {
                    self.fills(place);
                }
                if self.at_broker[place].left() == 0 || self.chance(15) {
                    self.says_that(place, ReportedStatus::CancelRefused);
                } else if self.rules.wrong_ends && self.chance(15) {
                    self.says_that(place, ReportedStatus::Cancelled);
                } else {
                    self.at_broker[place].status = ReportedStatus::Cancelled;
                    self.says(place);
                }
            }
            VenueCommand::Replace { order, terms, .. } => {
                let place = self.place_of(order.order_id);
                if self.chance(20) {
                    self.fills(place);
                }
                let it = &self.at_broker[place];
                if it.left() == 0 || terms.qty.get() <= it.filled || self.chance(15) {
                    self.says_that(place, ReportedStatus::ChangeRefused);
                } else {
                    self.at_broker[place].terms = terms;
                    self.says(place);
                }
            }
        }
        if is_lost {
            self.trace.push("its answer is lost".to_owned());
            self.words.truncate(had);
        }
    }

    fn is_placed(&mut self, order: VenueOrder, terms: OrderTerms) {
        let number = order.identity.native_order_id.unwrap().to_string();
        self.at_broker.push(Placed {
            number: number.parse().unwrap(),
            order_id: Some(order.order_id),
            terms,
            filled: 0,
            status: ReportedStatus::Working,
        });
        let place = self.at_broker.len() - 1;
        if self.desk.closed.is_some() || self.chance(12) {
            self.at_broker[place].status = self.rejects();
            return self.says(place);
        }
        self.says(place);
        if terms.price == OrderPrice::Market && !self.chance(40) {
            let left = self.at_broker[place].left();
            self.fills_up_to(place, left);
        }
    }

    fn rejects(&mut self) -> ReportedStatus {
        rejected(self.rng.one_of(&[
            RejectClass::Temporary,
            RejectClass::Unclassified,
            RejectClass::Permanent,
        ]))
    }

    /// The broker ends an order of the engine by itself, or rejects it after all.
    fn ends_one(&mut self) {
        let places = 0..self.at_broker.len();
        let is_own_sell = |it: &Placed| it.sells() && it.order_id.is_some() && it.left() > 0;
        let open: Vec<_> = places
            .filter(|it| is_own_sell(&self.at_broker[*it]))
            .collect();
        if !open.is_empty() {
            let place = self.rng.one_of(&open);
            self.at_broker[place].status = match self.rng.below(10) {
                0..=2 => ReportedStatus::Expired,
                3..=5 => self.rejects(),
                _ => ReportedStatus::Cancelled,
            };
            self.trace.push(format!("ends {:?}", self.at_broker[place]));
            self.says(place);
        }
    }

    // The owner at the broker.

    fn owner(&mut self) {
        let is_open = |it: &Placed| it.order_id.is_none() && it.left() > 0;
        let places = 0..self.at_broker.len();
        let open: Vec<_> = places.filter(|it| is_open(&self.at_broker[*it])).collect();
        if let Some(place) = open.first().copied() {
            if self.rng.chance(50) {
                self.at_broker[place].status = ReportedStatus::Cancelled;
                return self.says(place);
            }
            return self.fills(place);
        }
        let number = 500 + u32::try_from(self.at_broker.len()).unwrap();
        self.at_broker.push(Placed {
            number,
            order_id: None,
            terms: terms(Side::Sell, self.rng.qty(5), 160),
            filled: 0,
            status: ReportedStatus::Working,
        });
        self.trace.push(format!("the owner sells as {number}"));
        self.says(self.at_broker.len() - 1);
    }

    /// The owner says of a sell without an answer that there is none, whether that is so or not.
    fn resolves(&mut self) {
        let is_lost = |it: &&Order| matches!(it.state(), OrderState::Unknown(_));
        let lost = self.desk.account.orders.sells().find(is_lost);
        let lost = lost.map(|it| it.created().order_id);
        if let Some(order_id) = lost {
            self.trace.push(format!("the owner resolves {order_id:?}"));
            let resolved = settled_with_the_broker(order_id, "T-1");
            self.does(What::ResolvedOffPlatform(resolved));
        }
    }

    // What the engine is told.

    fn hears(&mut self, word: VenueReport) {
        self.trace.push(format!("hears {word:?}"));
        if let VenueReport::Positions { positions, .. } = &word {
            self.named = positions.last().map(|it| it.qty.get());
        }
        self.does(heard(word));
    }

    fn quotes(&mut self) {
        let step = self.rng.one_of(&[-6, -3, -2, -1, 0, 1, 2, 4]);
        self.bid = (self.bid + step).max(1);
        let now = START + self.desk.now;
        let quote = match self.rng.below(10) {
            _ if self.is_calm => bid_of(self.bid, None, TsNs(now)),
            0 => Quote::default(),
            1 => bid_of(self.bid, Some(TsNs(now - 16_000 * MS)), TsNs(now)),
            2 => bid_of(2, None, TsNs(now)),
            _ => bid_of(self.bid, Some(TsNs(now)), TsNs(now)),
        };
        self.trace.push(format!("quotes {:?}", quote.bid));
        let contract = CONTRACT.parse().unwrap();
        self.does(What::Quote { contract, quote });
    }

    fn exits(&mut self, trade_id: TradeId) {
        let is_its = trade_id == self.trade;
        self.trace.push(format!("an exit is decided: {is_its}"));
        self.does(What::StopExit {
            trade_id,
            stop: StopExit::HardStop,
            record: None,
        });
    }

    fn connection(&mut self, is_lost: bool) {
        if self.desk.connected != is_lost {
            return;
        }
        // Nobody knows what of this has arrived.
        while !self.commands.is_empty() {
            if self.chance(50) {
                self.commands.pop_front();
            }
            self.command_arrives();
        }
        self.words.clear();
        self.fills.clear();
        self.desk.connected = !is_lost;
        self.trace.push(format!("connected: {}", !is_lost));
        let change = if is_lost {
            ConnectionChange::Lost
        } else {
            ConnectionChange::SignedIn
        };
        let venue = VenueId::Ibkr;
        self.does(heard(VenueReport::Connection { venue, change }));
        if !is_lost {
            self.compares();
        }
    }

    /// The order sync asks for all of it (M1-35).
    fn compares(&mut self) {
        self.desk.asks_for_all();
        self.hears_later(history(self.executions.clone()));
        self.hears_later(self.list());
        self.hears_later(holds(self.long()));
    }

    fn restarts(&mut self) {
        while !self.commands.is_empty() {
            self.command_arrives();
        }
        self.trace.push("restart".to_owned());
        self.words.clear();
        self.fills.clear();
        self.held.clear();
        let step = self.desk.restart();
        self.counts("a restart");
        self.reads(step, None);
        self.compares();
    }

    /// The session ends, and every day order with it. The next one opens at once or later.
    fn session(&mut self) {
        if self.desk.closed.take().is_some() {
            self.desk.next_session = Some(TsNs(START + self.desk.now));
            self.trace.push("the session opens".to_owned());
            return self.does(What::Tick);
        }
        if self.desk.next_session.is_some() {
            return;
        }
        self.trace.push("the session closes".to_owned());
        self.desk.closed = Some(Closed {
            ended: None,
            next_open: None,
        });
        for place in 0..self.at_broker.len() {
            if self.at_broker[place].left() > 0 {
                self.at_broker[place].status = ReportedStatus::Expired;
                self.says(place);
            }
        }
        self.does(What::Tick);
    }

    fn acts(&mut self) {
        match self.rng.below(100) {
            0..=5 => self.fills(0),
            6..=13 => {
                let place = self.rng.below(self.at_broker.len());
                if self.at_broker[place].order_id.is_some() {
                    self.fills(place);
                }
            }
            14..=15 if self.rules.owner => self.owner(),
            16..=17 => self.ends_one(),
            // The broker repeats itself.
            18..=20 => {
                let place = self.rng.below(self.at_broker.len());
                self.says(place);
            }
            21..=38 => self.command_arrives(),
            39..=54 => {
                if let Some(word) = self.words.pop_front() {
                    self.hears(word);
                }
            }
            55..=60 => {
                if let Some(execution) = self.fills.pop_front() {
                    self.hears(VenueReport::Execution(execution));
                }
            }
            61..=74 => {
                if let Some(record) = self.held.pop_front() {
                    self.leaves(record);
                }
            }
            75..=82 => self.quotes(),
            83..=90 => {
                let time = [
                    100 * MS,
                    500 * MS,
                    RUNG_INTERVAL,
                    RUNG_INTERVAL,
                    ACK_TIMEOUT,
                ];
                let time = self.rng.one_of(&time);
                self.passes(time);
            }
            91..=94 => {
                let other = self.other.filter(|_| self.rng.chance(30));
                self.exits(other.unwrap_or(self.trade));
            }
            95 => {
                self.desk.can_record = !self.desk.can_record;
                self.trace
                    .push(format!("can record: {}", self.desk.can_record));
            }
            96 | 97 => {
                let is_lost = self.desk.connected && self.rng.chance(40);
                self.connection(is_lost);
            }
            98 if self.rng.chance(25) => self.session(),
            98 if self.rules.restarts && self.rng.chance(50) => self.restarts(),
            99 => self.resolves(),
            _ => {}
        }
        self.is_within_the_long();
    }

    /// The command of this record leaves, or it is taken back: its record is too late, or the
    /// re-check has something against it.
    fn leaves(&mut self, record: EventId) {
        let text = |text: &str| EvidenceValue::Text(text.to_owned());
        let not_ready = [("venue", text("IBKR")), ("state", text("not connected"))];
        let not_ready = Reason::new(ReasonCode::VenueNotReady, not_ready);
        let hold = Reason::new(ReasonCode::AccountSubmitHold, [("venue", text("IBKR"))]);
        let reason = if !self.desk.can_record {
            Some(no_record())
        } else if !self.desk.connected {
            Some(not_ready)
        } else if self.chance(12) {
            let kind = self.rng.below(7);
            Some(match kind {
                0..=3 => no_record(),
                4 => not_ready,
                5 => hold,
                _ => Reason::new(REFUSED, [("late_ms", EvidenceValue::Integer(1))]),
            })
        } else {
            None
        };
        let name = reason.as_ref().map(|it| it.code);
        self.trace.push(format!("released, or not: {name:?}"));
        self.does(match reason {
            Some(reason) => What::Withdraw { record, reason },
            None => What::Release(record),
        });
    }

    fn passes(&mut self, time: i64) {
        self.trace.push(format!("{} ms pass", time / MS));
        self.desk.now += time;
        self.does(What::Tick);
    }

    /// Everything arrives, and then this time passes.
    fn is_quiet(&mut self, time: i64) {
        loop {
            if let Some(execution) = self.fills.pop_front() {
                self.hears(VenueReport::Execution(execution));
            } else if let Some(word) = self.words.pop_front() {
                self.hears(word);
            } else if let Some(record) = self.held.pop_front() {
                self.leaves(record);
            } else if !self.commands.is_empty() {
                self.command_arrives();
            } else {
                break;
            }
        }
        self.passes(time);
    }

    /// When nothing goes wrong any more, the exit comes to its end in a bounded number of steps, or
    /// it names what is still in its way.
    fn comes_to_rest(&mut self) {
        self.is_calm = true;
        self.desk.can_record = true;
        self.connection(false);
        if self.desk.closed.is_some() {
            self.session();
        }
        self.compares();
        // What a venue has to say of an order without an answer takes minutes, and a round seconds.
        self.goes_on(&[MINUTE; 6]);
        self.goes_on(&[RUNG_INTERVAL; 20]);
        self.rests();
    }

    /// The venue says of every order what is true, and fills each market order.
    fn goes_on(&mut self, times: &[i64]) {
        for time in times {
            self.quotes();
            for place in 0..self.at_broker.len() {
                let it = &self.at_broker[place];
                if it.left() > 0 && it.terms.price == OrderPrice::Market {
                    self.fills_up_to(place, self.at_broker[place].left());
                }
                self.says(place);
            }
            self.is_quiet(*time);
            self.is_within_the_long();
        }
    }

    /// Whether what the engine goes by is an answer that the broker gave before the last purchase:
    /// it is below what the executions say, and nobody asks again before M1-35.
    fn is_told_too_few(&self) -> bool {
        let trades = &self.desk.account.trades;
        let exposure = &trades.ledger.get(self.trade).unwrap().id.exposure;
        let held = trades.ledger.held(exposure).unwrap();
        let told = trades.broker_long(exposure);
        told.is_some_and(|told| told < held && self.named == Some(told))
    }

    /// Whether a sell of the owner can still fill, or one that has filled belongs to no trade yet.
    fn owner_sells(&self) -> bool {
        let ledger = &self.desk.account.trades.ledger;
        let exposure = &ledger.get(self.trade).unwrap().id.exposure;
        let can_fill = |it: &Placed| it.order_id.is_none() && it.sells() && it.left() > 0;
        self.at_broker.iter().any(can_fill)
            || ledger.open_unmatched(&exposure.account).next().is_some()
    }

    /// Whether the contract is flat in the ledger and really at the broker. The other trade has
    /// sold some of this one then, after an end of its sell that was wrong.
    fn has_nothing_to_sell(&self) -> bool {
        let ledger = &self.desk.account.trades.ledger;
        let exposure = &ledger.get(self.trade).unwrap().id.exposure;
        ledger.held(exposure).unwrap() == 0 && self.long() == 0
    }

    /// How many orders of the exit were too much for a sell bound since the last one that left. One
    /// that the excess rule has withdrawn counts too (08 "The one try").
    fn refusals_in_a_row(&self) -> usize {
        let orders = self.desk.account.orders.all();
        let its = orders.filter(|it| it.created().trade_id == self.trade && is_exit(it));
        let its = Vec::from_iter(its);
        let excess = EvidenceValue::Text(CancelCause::ExcessRule.to_string());
        let was_too_much = |reason: &&Reason| match reason.code {
            ReasonCode::SellWouldExceedLong | ReasonCode::SellOverlap => true,
            ReasonCode::CancelledBeforeSend => reason.evidence.get("cause") == Some(&excess),
            _ => false,
        };
        let last = its.iter().rev();
        let last = last.take_while(|it| it.state() == OrderState::NotSent);
        last.filter_map(|it| it.why_not_sent())
            .filter(was_too_much)
            .count()
    }

    fn rests(&mut self) {
        let share = self.desk.account.trades.ledger.get(self.trade).unwrap();
        let bound = self.desk.account.bound();
        // The broker never had it. The owner has settled it, so only the end of the contract ends
        // its watch (T-FSM-168), or a sale of the owner may be one of it.
        let is_unsure = |order: &Order| {
            let order_id = Some(order.created().order_id);
            !self.at_broker.iter().any(|it| it.order_id == order_id)
        };
        // The one try is used up. Only the pause of M1-90 ends that, also when there is room again.
        let has_tried = self.refusals_in_a_row() > 1;
        let mut waits_for_an_answer = false;
        let mut is_all_sold = false;
        let is_right = match self.state() {
            None | Some(LadderState::Done | LadderState::Ended) => true,
            Some(LadderState::At(step)) => step == LadderStep::RoundPause,
            Some(LadderState::Clearing { .. }) => false,
            Some(LadderState::Held { cause, .. }) => match cause.code {
                ReasonCode::MarketSellRefusedLiveSell => bound.sells_of(share).any(is_unsure),
                ReasonCode::SellWouldExceedLong => {
                    let has_no_room = bound.room(share, EXIT, None) <= 0;
                    let is_known = has_tried || self.owner_sells() && has_no_room;
                    waits_for_an_answer = !is_known && has_no_room && self.is_told_too_few();
                    is_all_sold = !is_known && has_no_room && self.has_nothing_to_sell();
                    is_known || waits_for_an_answer || is_all_sold
                }
                ReasonCode::SellOverlap => bound.overlap(&share.id.exposure).is_some() || has_tried,
                // The re-check has refused it, and the time after which it is tried again is M1-90.
                code => code == REFUSED,
            },
        };
        if !is_right {
            self.fails("THE EXIT DOES NOT COME TO REST");
        }
        let exit = self.desk.account.exit(self.trade);
        if let Some(LadderState::Held { cause, .. }) = self.state()
            && exit.and_then(Exit::not_closed) != Some(NotClosed::Held(cause))
        {
            self.fails("THE EXIT WAITS and the owner hears no cause");
        }
        self.counts(&format!("rests: {}", exit.map_or("—".to_owned(), in_short)));
        if is_all_sold {
            // The true number is known already, so no answer frees the exit.
            self.counts("nothing is left to sell");
        }
        if waits_for_an_answer {
            self.asks_again();
        }
    }

    /// The broker is asked for the position again, as M1-35 will, and says what is true. Then the
    /// exit gets out by itself.
    fn asks_again(&mut self) {
        self.counts("the position is asked for again");
        let trades = &mut self.desk.account.trades;
        let exposure = trades.ledger.get(self.trade).unwrap().id.exposure.clone();
        trades.ask_positions(&exposure);
        self.does(What::Tick);
        self.hears_later(holds(self.long()));
        self.goes_on(&[RUNG_INTERVAL; 20]);
        let account = &self.desk.account;
        let is_sold = account.trades.ledger.get(self.trade).unwrap().held() == 0;
        let is_over = matches!(self.state(), None | Some(LadderState::Done));
        let is_told = account
            .exit(self.trade)
            .and_then(Exit::not_closed)
            .is_some();
        if !is_sold || !is_over || is_told || self.long() < 0 {
            self.fails("THE EXIT WAITS although the broker has said what it holds");
        }
    }

    /// The contract stops trading. Whatever comes, nothing of the exit leaves any more.
    fn expires(&mut self) {
        self.desk.now = CLOSE;
        self.does(What::Tick);
        self.exits(self.trade);
        self.is_quiet(RUNG_INTERVAL);
        if !matches!(self.state(), None | Some(LadderState::Done)) {
            self.fails("AN EXIT RUNS after the last trade");
        }
    }
}

fn ways_of(seeds: std::ops::Range<u64>) -> BTreeMap<String, u32> {
    let mut ways = BTreeMap::new();
    for seed in seeds {
        let mut run = Run::new(seed, rules(seed % 64));
        run.trace.push(format!("run {seed}"));
        for _ in 0..300 {
            run.acts();
        }
        run.comes_to_rest();
        run.expires();
        for (way, number) in run.ways {
            *ways.entry(way).or_default() += number;
        }
    }
    ways
}

/// The rows of 08 §Stop ladder, each as the way that it leads. A row that no run takes is not
/// tested here.
const ROWS: [(&str, &str); 46] = [
    ("T-FSM-273", "— > CLEARING RUNG"),
    ("T-FSM-273", "DONE > RUNG"),
    ("T-FSM-068", "CLEARING RUNG > RUNG"),
    ("T-FSM-069", "CLEARING RUNG > MKT"),
    ("T-FSM-274", "CLEARING MKT > MKT"),
    ("T-FSM-275", "CLEARING ROUND_PAUSE > ROUND_PAUSE"),
    ("T-FSM-070", "RUNG > RUNG"),
    ("T-FSM-070", "RUNG > CLEARING RUNG"),
    ("T-FSM-073", "RUNG > CLEARING MKT"),
    ("T-FSM-074", "RUNG > MKT"),
    ("T-FSM-277", "MKT > CLEARING MKT"),
    ("T-FSM-285", "MKT > ROUND_PAUSE"),
    ("T-FSM-286", "MKT > ENDED"),
    (
        "T-FSM-286",
        "HELD ROUND_PAUSE MARKET_SELL_REFUSED_LIVE_SELL > ENDED",
    ),
    ("T-FSM-075", "CLEARING RUNG > DONE"),
    ("T-FSM-075", "RUNG > DONE"),
    ("T-FSM-075", "MKT > DONE"),
    ("T-FSM-075", "ROUND_PAUSE > DONE"),
    ("T-FSM-278", "CLEARING RUNG > HELD RUNG NO_DURABLE_RECORD"),
    ("T-FSM-278", "RUNG > HELD RUNG NO_DURABLE_RECORD"),
    ("T-FSM-278", "MKT > HELD MKT NO_DURABLE_RECORD"),
    (
        "T-FSM-280",
        "CLEARING RUNG > HELD RUNG MARKET_SELL_REFUSED_LIVE_SELL",
    ),
    ("T-FSM-280", "CLEARING RUNG > HELD RUNG VENUE_NOT_READY"),
    (
        "T-FSM-280",
        "CLEARING MKT > HELD MKT MARKET_SELL_REFUSED_LIVE_SELL",
    ),
    (
        "T-FSM-280",
        "CLEARING MKT > HELD MKT SELL_WOULD_EXCEED_LONG",
    ),
    ("T-FSM-280", "RUNG > HELD MKT MARKET_SELL_REFUSED_LIVE_SELL"),
    ("T-FSM-280", "RUNG > HELD MKT VENUE_NOT_READY"),
    ("T-FSM-280", "RUNG > HELD RUNG VENUE_NOT_READY"),
    ("T-FSM-280", "RUNG > HELD RUNG ACCOUNT_SUBMIT_HOLD"),
    (
        "T-FSM-280",
        "MKT > HELD ROUND_PAUSE MARKET_SELL_REFUSED_LIVE_SELL",
    ),
    ("T-FSM-280", "MKT > HELD MKT SELL_WOULD_EXCEED_LONG"),
    ("T-FSM-280", "MKT > HELD MKT ACCOUNT_SUBMIT_HOLD"),
    (
        "T-FSM-281",
        "HELD RUNG MARKET_SELL_REFUSED_LIVE_SELL > CLEARING RUNG",
    ),
    (
        "T-FSM-281",
        "HELD RUNG MARKET_SELL_REFUSED_LIVE_SELL > RUNG",
    ),
    ("T-FSM-281", "HELD RUNG NO_DURABLE_RECORD > RUNG"),
    ("T-FSM-281", "HELD RUNG VENUE_NOT_READY > RUNG"),
    ("T-FSM-281", "HELD RUNG ACCOUNT_SUBMIT_HOLD > RUNG"),
    ("T-FSM-281", "HELD RUNG SELL_WOULD_EXCEED_LONG > RUNG"),
    ("T-FSM-281", "HELD RUNG SELL_OVERLAP > RUNG"),
    ("T-FSM-281", "HELD MKT MARKET_SELL_REFUSED_LIVE_SELL > MKT"),
    (
        "T-FSM-281",
        "HELD ROUND_PAUSE MARKET_SELL_REFUSED_LIVE_SELL > ROUND_PAUSE",
    ),
    (
        "T-FSM-281",
        "HELD RUNG VENUE_NOT_READY > HELD RUNG NO_DURABLE_RECORD",
    ),
    ("T-FSM-298", "a restart"),
    ("T-FSM-303", "a cancel did not work"),
    ("T-FSM-308", "RUNG > HELD RUNG INTENT_EXPIRED"),
    ("T-FSM-308", "MKT > HELD MKT INTENT_EXPIRED"),
];

/// REQ-PRT-011 for whatever comes in between.
#[test]
fn t_prt_011_no_run_leaves_two_sells_or_raises_a_price() {
    let ways = ways_of(0..384);
    for (way, number) in &ways {
        println!("{number:6} {way}");
    }
    let missing = ROWS.iter().filter(|(_, way)| !ways.contains_key(*way));
    assert_eq!(Vec::from_iter(missing), Vec::<&(&str, &str)>::new());
}

/// Runs in which a protective sell that nobody had refused was not sent again.
#[test]
fn t_fsm_258_the_runs_that_lost_a_sell_come_to_rest() {
    for seed in [21_001_397, 21_001_423] {
        ways_of(seed..seed + 1);
    }
}

#[test]
#[ignore = "deep"]
fn t_prt_011_deep_from_1_000() {
    makes_many_runs(1_000);
}

#[test]
#[ignore = "deep"]
fn t_prt_011_deep_from_1_000_000() {
    makes_many_runs(1_000_000);
}

#[test]
#[ignore = "deep"]
fn t_prt_011_deep_from_7_000_000() {
    makes_many_runs(7_000_000);
}

/// Every run is made, also after one that fails, so that all of those are named.
fn makes_many_runs(first: u64) {
    let mut all: BTreeMap<String, u32> = BTreeMap::new();
    let mut failed = Vec::new();
    for seed in first..first + 40_000 {
        match std::panic::catch_unwind(|| ways_of(seed..seed + 1)) {
            Ok(ways) => {
                for (way, number) in ways {
                    *all.entry(way).or_default() += number;
                }
            }
            Err(_) => failed.push(seed),
        }
    }
    for (way, number) in all {
        println!("{first} {number:6} {way}");
    }
    assert_eq!(failed, Vec::<u64>::new());
}
