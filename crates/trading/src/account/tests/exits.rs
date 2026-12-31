//! Random runs of the stop ladder (08 §Stop ladder).
//!
//! The broker here keeps its own count. It loses answers, refuses what it is asked for, ends orders
//! by itself and calls some ended that work on. Fills come at any time, the bid rises, falls and
//! goes, records are too late, and the connection breaks. The exits are judged by what leaves for
//! the broker and by what is there.

use super::super::ladder::is_the_owners;
use super::super::sell_bound::{in_full, is_exit};
use super::hold::among_all;
use super::ladder::{MINUTE, bid_of, in_short, no_record, rejected};
use super::ledger::SECOND;
use super::protection::{EXIT, manual_of};
use super::shield::{Settings, day, shipped};
use super::sync::connection;
use super::trade::{fill, history, holds};
use super::unknown::settled_with_the_broker;
use super::window::patient;
use super::*;
use intellect_core::num::Pct;
use intellect_core::trading_types::{LadderState, LadderStep, ProtectionState};
use std::collections::{BTreeMap, VecDeque};
use std::mem;
mod choose;
mod search;
use choose::{Chooser, Rare};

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
    /// The shield decides the exits, the owner orders some too, and the window opens.
    orders: bool,
}

/// Each of them on and off, by the bits of the number.
const fn rules(number: u64) -> Rules {
    Rules {
        orders: false,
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

/// The shield of a trade whose exits are not decided by the run itself. Its hard stop is at 0.48,
/// about where the bid is.
const SHIELDS: [Settings; 3] = [day, patient, |version, kind| ShieldSettings {
    stale_sell_gap: shipped(kind).stale_sell_gap,
    ..patient(version, kind)
}];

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
    rng: Chooser,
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
    bid: i64,
    /// The last limit of the exit that has left for the broker.
    lowest: Option<Px>,
    /// The owner has ordered a limit exit, so the next round has a bound of its own as soon as that
    /// order can fill no more.
    renews: bool,
    /// The step that is judged is an order of the owner.
    is_ordered: bool,
    /// The owner has named a price, and no order at it was created yet.
    has_a_word: bool,
    /// How often the window has started the exit once more after its end.
    started_by_window: u32,
    /// The record of the last decision of a stop, and how many came since nothing goes wrong.
    decided: Option<EventId>,
    decisions: u32,
    /// Nothing goes wrong any more.
    is_calm: bool,
    /// How often the exit went from one state to another one.
    ways: BTreeMap<String, u32>,
    trace: Vec<String>,
}

impl Run {
    fn new(seed: u64, rules: Rules) -> Self {
        let mut run = Self {
            rng: Chooser::random(seed),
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
            bid: 50,
            lowest: None,
            renews: false,
            is_ordered: false,
            has_a_word: false,
            started_by_window: 0,
            decided: None,
            decisions: 0,
            is_calm: true,
            ways: BTreeMap::new(),
            trace: Vec::new(),
        };
        run.desk.reads_back = false;
        if !rules.in_place {
            run.desk.capabilities.replace_mode = ReplaceMode::CancelThenPlace;
        }
        run.desk.ladder = run.rng.one_of(&SETTINGS);
        run.desk.syncs = true;
        run.does(connection(ConnectionChange::SignedIn));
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
        if rules.orders {
            run.desk.shield = run.rng.one_of(&SHIELDS);
            run.desk.window = |_| 15 * MINUTE;
            run.sets(Policy::SystemManaged);
        }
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

    /// Gives whether it was refused.
    fn does(&mut self, what: What) -> bool {
        let before = self.state();
        let is_a_release = matches!(what, What::Release(_));
        let step = self.desk.step(what);
        // Only a record that the trading core has seen durable lets its command leave (ADR-0011).
        if !is_a_release && !step.commands.is_empty() {
            self.fails("A COMMAND LEAVES before its record is durable");
        }
        let was_refused = step.refused.is_some();
        self.reads(step, before.as_ref());
        was_refused
    }

    fn reads(&mut self, step: Step, before: Option<&LadderState>) {
        self.trace.push(format!("  {:?}", events(&step)));
        for record in &step.records {
            match &record.event {
                Event::OrderCreated(created) => {
                    if let OrderPurpose::Exit(mark) = created.purpose {
                        self.counts(&format!("sells by {mark}"));
                    }
                    // One word of the owner is one order, whatever becomes of it (13 §5c, point 3).
                    if is_the_owners(created.purpose) && !mem::take(&mut self.has_a_word) {
                        self.fails("THE OWNER'S ORDER IS MADE AGAIN");
                    }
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
        // The desk keeps the number of each question, so an old word answers no newer one.
        let from = self.desk.open.len() - step.queries.len();
        let asked = self.desk.open[from..].to_vec();
        for mut query in asked {
            let answer = match &query {
                VenueQuery::Order { order, .. } => self.word_on(order.order_id),
                VenueQuery::Orders { .. } => self.list(),
                VenueQuery::Executions { .. } => history(self.executions.clone()),
                VenueQuery::Positions { .. } => holds(self.long()),
                query => panic!("{query:?}"),
            };
            let What::Report(mut answer) = answer else {
                panic!("{answer:?}");
            };
            *number_to(&mut answer).unwrap().0 = *number_in(&mut query).0;
            self.hears_later(What::Report(answer));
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
            self.renews = false;
        }
        let is_of_the_owner = |state: &LadderState| {
            matches!(
                state,
                LadderState::At(LadderStep::OwnerOrder)
                    | LadderState::Clearing {
                        next: LadderStep::OwnerOrder
                    }
                    | LadderState::Held {
                        next: LadderStep::OwnerOrder,
                        ..
                    }
            )
        };
        // T-FSM-068 binds a rung to "the rung before it", so a new round begins without a bound.
        // T-FSM-292 and T-FSM-294 begin one after the owner's order, and only once that can no
        // longer fill.
        let is_the_owners_turn = after.as_ref().is_some_and(is_of_the_owner);
        self.has_a_word &= is_the_owners_turn;
        self.renews |= is_the_owners_turn || before.is_some_and(is_of_the_owner);
        if self.renews && !is_the_owners_turn && !self.the_owners_can_fill() {
            self.lowest = None;
            self.renews = false;
        }
        // T-FSM-288: the window begins one after the end of the rounds, "once more, and only once".
        let exit = self.desk.account.exit(self.trade);
        let by_the_window = exit.and_then(Exit::stop) == Some(StopExit::LiquidationWindow);
        let has_ended = |state: Option<&LadderState>| state == Some(&LadderState::Ended);
        let goes_on = has_ended(before) && !has_ended(after.as_ref()) && !is_over(after.as_ref());
        if goes_on && by_the_window && !self.is_ordered {
            self.lowest = None;
            self.started_by_window += 1;
            self.counts("the window starts an exit once more");
            if self.started_by_window > 1 {
                self.fails("THE WINDOW STARTS AGAIN AND AGAIN");
            }
        }
        self.counts_the_decisions();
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
        self.sells_only_what_the_policy_asks_for(step);
        if !is_over(after.as_ref()) {
            let sells = self.desk.account.orders.sells();
            let own = sells.filter(|it| self.made[&it.created().order_id] == self.trade);
            let open = own.filter(|it| it.open_qty() > 0 && !it.came_back());
            if open.count() > 1 {
                self.fails("TWO SELLS can fill");
            }
        }
    }

    /// When nobody orders anything any more, each cause of a stop can still begin one round: the
    /// hard stop, the longest hold, the rescue and the window (13 §4, §5c point 4, §5d). More of
    /// them would be an exit that never comes to its end.
    /// Whether the owner's own order for this trade can still fill, as far as the engine knows.
    fn the_owners_can_fill(&self) -> bool {
        let mut sells = self.desk.account.orders.sells();
        sells.any(|it| {
            let is_its = self.made[&it.created().order_id] == self.trade;
            is_its && is_the_owners(it.created().purpose) && it.open_qty() > 0
        })
    }

    fn counts_the_decisions(&mut self) {
        let decided = self
            .desk
            .account
            .exit(self.trade)
            .and_then(Exit::decided_by);
        if decided.is_none() || decided == self.decided {
            return;
        }
        self.decided = decided;
        self.decisions += u32::from(self.is_calm);
        if self.decisions > 4 {
            self.fails("THE STOPS DECIDE AGAIN AND AGAIN");
        }
    }

    /// Where the owner manages the trade, only the owner's own exits sell and only the target that
    /// the owner keeps. Where the window is open for one that the engine manages, no target does
    /// (13 §5d, §6).
    fn sells_only_what_the_policy_asks_for(&self, step: &Step) {
        let share = self.desk.account.trades.ledger.get(self.trade);
        let Some(share) = share.filter(|_| self.rules.orders) else {
            return;
        };
        let (is_managed, has_target) = match &share.management {
            Management::UserManaged { target_pct } => (false, target_pct.is_some()),
            _ => (true, true),
        };
        let is_in_the_window = (CLOSE - 15 * MINUTE..CLOSE).contains(&self.desk.now);
        for record in &step.records {
            let Event::OrderCreated(created) = &record.event else {
                continue;
            };
            if created.trade_id != self.trade {
                continue;
            }
            let is_asked_for = match created.purpose {
                OrderPurpose::Exit(OrderMark::OwnerFlatten | OrderMark::OwnerLimitExit) => true,
                OrderPurpose::Exit(_) => is_managed,
                OrderPurpose::Protect(_) => has_target && !(is_managed && is_in_the_window),
                _ => true,
            };
            if !is_asked_for {
                self.fails("NOBODY ASKED for this order");
            }
        }
    }

    /// Whether the room that the reason names is what one of these leaves beside the sells that it
    /// names: a position of the broker that was too low, the executions, or what the trade holds.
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
        let sales = ledger.sales_of_nobody(exposure);
        let sales: i64 = sales.map(|(_, qty)| qty).sum();
        let long = ledger.held(exposure).unwrap() - sales;
        let limit = self.desk.account.trades.positions.limit(exposure);
        let limit = limit.map(|it| it.left());
        let by_the_contract = limit.into_iter().chain([long]);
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
            if !is_the_owners(order.created().purpose) && self.the_owners_can_fill() {
                self.fails("A ROUND STARTS while the owner's order can fill");
            }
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
            // The price of the owner's own order is the owner's.
            let purpose = self.desk.account.order(order).unwrap().created().purpose;
            if let OrderPrice::Limit(limit) = terms.price
                && !is_the_owners(purpose)
            {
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
    /// The same for a fault that a search allows only so often.
    fn fault(&mut self, rare: Rare, percent: u64) -> bool {
        self.chance(percent) && self.rng.uses(rare)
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
        let is_lost = self.fault(Rare::Lost, 10);
        let had = self.words.len();
        match command {
            VenueCommand::Place { order, terms, .. } => self.is_placed(order, terms),
            VenueCommand::Cancel { order } => {
                let place = self.place_of(order.order_id);
                if self.chance(30) {
                    self.fills(place);
                }
                if self.at_broker[place].left() == 0 || self.fault(Rare::CancelRefused, 15) {
                    self.says_that(place, ReportedStatus::CancelRefused);
                } else if self.rules.wrong_ends && self.fault(Rare::WrongEnd, 15) {
                    self.rng.spends(Rare::WrongEnd);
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
                let is_too_late = it.left() == 0 || terms.qty.get() <= it.filled;
                if is_too_late || self.fault(Rare::ChangeRefused, 15) {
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
        if self.desk.closed.is_some() || self.fault(Rare::Rejected, 12) {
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
        let class = self.rng.one_of(&[
            RejectClass::Temporary,
            RejectClass::Unclassified,
            RejectClass::Permanent,
        ]);
        // A search that has no code outside the lists rejects for a while instead.
        let is_listed = class != RejectClass::Unclassified || self.rng.uses(Rare::Unlisted);
        rejected(if is_listed {
            class
        } else {
            RejectClass::Temporary
        })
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
            let (fault, status) = match self.rng.case(10, &[0, 3, 6]) {
                0..=2 => (Rare::Expiry, ReportedStatus::Expired),
                3..=5 => (Rare::Rejected, self.rejects()),
                _ => (Rare::VenueCancel, ReportedStatus::Cancelled),
            };
            if !self.rng.uses(fault) {
                return;
            }
            self.at_broker[place].status = status;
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
        self.does(heard(word));
    }

    fn quotes(&mut self) {
        let step = self.rng.one_of(&[-6, -3, -2, -1, 0, 1, 2, 4]);
        self.bid = (self.bid + step).max(1);
        self.quotes_the_bid();
    }
    /// The bid as it is now, or another word on it: none, an old one, one far below.
    fn quotes_the_bid(&mut self) {
        let now = START + self.desk.now;
        let quote = match self.rng.case(10, &[0, 1, 2, 3]) {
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

    fn sets(&mut self, policy: Policy) {
        self.trace.push(format!("the owner sets {policy:?}"));
        let trade_id = self.trade;
        self.does(What::Policy { trade_id, policy });
    }

    /// What the owner orders in the app.
    fn orders(&mut self) {
        let trade_id = self.trade;
        let price = Px::from_micros(i64::from(self.rng.price(40)) * 10_000 + 400_000);
        let case = self.rng.case(12, &[0, 3, 6, 7, 9, 10, 11]);
        let rare = match case {
            0..=2 => Rare::Flatten,
            3..=6 => Rare::Limit,
            7..=9 => Rare::Policy,
            10 => Rare::OwnerCancel,
            _ => Rare::NewPrice,
        };
        if !self.rng.uses(rare) {
            return;
        }
        let what = match case {
            0..=2 => super::owner_exit::flatten_of(trade_id),
            3..=5 => What::LimitExit {
                trade_id,
                at: LimitAt::Price(price),
            },
            6 => What::LimitExit {
                trade_id,
                at: LimitAt::Percent(Pct::from_micros(-400_000)),
            },
            7 | 8 => return self.sets(Policy::SystemManaged),
            9 => {
                let with_target = self.rng.chance(50);
                return self.sets(Policy::UserManaged { with_target });
            }
            number => {
                let all = self.desk.account.orders.sells();
                let its = all.filter(|it| self.made[&it.created().order_id] == trade_id);
                let its = its.filter(|it| it.open_qty() > 0);
                let Some(order_id) = its.last().map(|it| it.created().order_id) else {
                    return;
                };
                if number == 10 {
                    let cause = CancelCause::Owner;
                    What::Cancel { order_id, cause }
                } else if self.is_of_the_exit(order_id) {
                    What::Change {
                        order_id,
                        qty: NonZeroU32::MIN,
                        price: OrderPrice::Limit(price),
                    }
                } else {
                    // The price of a target is for M1-30.
                    return;
                }
            }
        };
        self.gives(what);
    }

    /// The engine gets this order of the owner.
    fn gives(&mut self, what: What) {
        self.trace.push(format!("the owner orders {what:?}"));
        let has_ended = matches!(
            self.state(),
            Some(LadderState::Ended | LadderState::At(LadderStep::RoundPause))
        );
        let before = (self.lowest, self.renews, self.has_a_word);
        self.has_a_word |= matches!(what, What::LimitExit { .. } | What::Change { .. });
        // A stop that is due in the same step begins a round over the order (T-FSM-294), and a
        // flatten begins one after the last (T-FSM-290).
        self.renews |= matches!(what, What::LimitExit { .. });
        if matches!(what, What::Flatten { .. }) && has_ended {
            self.lowest = None;
        }
        self.is_ordered = true;
        let was_refused = self.does(what);
        self.is_ordered = false;
        if was_refused {
            (self.lowest, self.renews, self.has_a_word) = before;
        }
    }

    /// The newest sell of the engine for this trade that works at the broker.
    fn newest_sell(&self) -> Option<usize> {
        let is_its = |it: &Placed| it.order_id.is_some_and(|id| self.made[&id] == self.trade);
        let mut places = (0..self.at_broker.len()).rev();
        places.find(|place| {
            let it = &self.at_broker[*place];
            is_its(it) && it.sells() && it.left() > 0
        })
    }

    /// The engine hears all that the broker has said, and no command arrives there.
    fn hears_all(&mut self) {
        while !self.fills.is_empty() || !self.words.is_empty() {
            while let Some(execution) = self.fills.pop_front() {
                self.hears(VenueReport::Execution(execution));
            }
            if let Some(word) = self.words.pop_front() {
                self.hears(word);
            }
        }
    }

    /// The owner's own order fills whole while an older sell of the trade has come back, and then
    /// the entry buys more (T-FSM-292, T-FSM-293). Chance alone does not lead there.
    fn sells_beside_an_older_one(&mut self) {
        self.is_calm = true;
        self.is_quiet(100 * MS);
        if self.rng.chance(50) {
            self.bid = 46;
            self.quotes();
            self.is_quiet(100 * MS);
        }
        let older = self.newest_sell();
        self.gives(What::LimitExit {
            trade_id: self.trade,
            at: LimitAt::Price(px(130)),
        });
        self.is_quiet(100 * MS);
        let own = self.newest_sell();
        if let Some((older, own)) = older.zip(own).filter(|(older, own)| older != own) {
            self.at_broker[older].status = ReportedStatus::Working;
            self.says(older);
            self.hears_all();
            self.fills_up_to(own, self.at_broker[own].left());
            self.hears_all();
            let entry = self.at_broker.iter().position(|it| {
                let is_its = it.order_id.is_some_and(|id| self.made[&id] == self.trade);
                is_its && !it.sells()
            });
            self.fills(entry.unwrap());
            self.hears_all();
            self.counts("the owner's order fills beside an older sell");
            self.is_quiet(100 * MS);
        }
        self.decisions = 0;
        self.is_calm = false;
    }

    /// The hours until the window go by.
    fn nears_the_close(&mut self) {
        let before = CLOSE - 15 * MINUTE - 5 * SECOND;
        if self.desk.now < before {
            self.passes(before - self.desk.now);
        }
    }

    fn exits(&mut self, trade_id: TradeId) {
        if self.rules.orders {
            return self.orders();
        }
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
        if self.desk.connected {
            self.does(connection(ConnectionChange::SignedIn));
        }
    }

    /// The session ends, and every day order with it. The next one opens at once or later.
    fn session(&mut self) {
        if self.desk.closed.take().is_some() {
            self.desk.next_session = Some(TsNs(START + self.desk.now));
            self.trace.push("the session opens".to_owned());
            self.does(What::Tick);
            return;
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
            6..=13 => self.fills_one(),
            14..=15 if self.rules.owner => self.owner(),
            16..=17 => self.ends_one(),
            18..=20 => self.repeats(),
            21..=38 => self.command_arrives(),
            39..=54 => self.hears_a_word(),
            55..=60 => self.hears_a_fill(),
            61..=74 => self.releases(),
            75..=82 => self.quotes(),
            83..=90 => self.waits(),
            91..=94 => self.decides(),
            95 => self.records(),
            96 | 97 => self.connects(),
            98 if self.rules.orders && self.rng.chance(15) => self.nears_the_close(),
            98 if self.rng.chance(25) => self.session(),
            98 if self.rules.restarts && self.rng.chance(50) => self.restarts(),
            99 => self.resolves(),
            _ => {}
        }
        self.is_within_the_long();
    }
    /// The venue fills one of the engine's orders.
    fn fills_one(&mut self) {
        let place = self.rng.below(self.at_broker.len());
        if self.at_broker[place].order_id.is_some() {
            self.fills(place);
        }
    }
    /// The broker repeats itself.
    fn repeats(&mut self) {
        let place = self.rng.below(self.at_broker.len());
        self.says(place);
    }
    fn hears_a_word(&mut self) {
        if let Some(word) = self.words.pop_front() {
            self.hears(word);
        }
    }
    fn hears_a_fill(&mut self) {
        if let Some(execution) = self.fills.pop_front() {
            self.hears(VenueReport::Execution(execution));
        }
    }
    fn releases(&mut self) {
        if let Some(record) = self.held.pop_front() {
            self.leaves(record);
        }
    }
    fn waits(&mut self) {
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
    /// A stop exits one of the trades.
    fn decides(&mut self) {
        let other = self.other.filter(|_| self.rng.chance(30));
        self.exits(other.unwrap_or(self.trade));
    }
    fn records(&mut self) {
        self.desk.can_record = !self.desk.can_record;
        self.trace
            .push(format!("can record: {}", self.desk.can_record));
    }
    fn connects(&mut self) {
        let is_lost = self.desk.connected && self.rng.chance(40);
        self.connection(is_lost);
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
            let (fault, reason) = match self.rng.case(7, &[0, 4, 5, 6]) {
                0..=3 => (Rare::NoRecord, no_record()),
                4 => (Rare::NotReady, not_ready),
                5 => (Rare::Hold, hold),
                _ => (
                    Rare::Recheck,
                    Reason::new(REFUSED, [("late_ms", EvidenceValue::Integer(1))]),
                ),
            };
            self.rng.uses(fault).then_some(reason)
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

    /// Everything arrives, and then this time passes. No new fact comes in between, so the engine
    /// has to be content at some time: a sell that is replaced again and again never is.
    fn is_quiet(&mut self, time: i64) {
        for _ in 0..MOST_WITHOUT_A_FACT {
            if let Some(execution) = self.fills.pop_front() {
                self.hears(VenueReport::Execution(execution));
            } else if let Some(word) = self.words.pop_front() {
                self.hears(word);
            } else if let Some(record) = self.held.pop_front() {
                self.leaves(record);
            } else if !self.commands.is_empty() {
                self.command_arrives();
            } else {
                return self.passes(time);
            }
        }
        self.fails("THE ENGINE DOES NOT COME TO REST without a new fact");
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
        // What a venue has to say of an order without an answer takes minutes, and a round seconds.
        self.goes_on(&[MINUTE; 6]);
        self.gets_out();
        self.counts(&format!("decisions at the end: {}", self.decisions));
        self.rests();
    }

    /// An exit has so many steps from its decision on, also when a stop takes the place of the
    /// owner's order at the very end. How many decisions there can be is bounded by itself.
    fn gets_out(&mut self) {
        let mut before = None;
        while before != Some(self.decisions) {
            before = Some(self.decisions);
            self.goes_on(&[RUNG_INTERVAL; 20]);
        }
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

    /// Whether what the engine goes by is a position that the broker named before the last purchase:
    /// it is below what the executions say. The next comparison ends that.
    fn is_told_too_few(&self) -> bool {
        let trades = &self.desk.account.trades;
        let exposure = &trades.ledger.get(self.trade).unwrap().id.exposure;
        let held = trades.ledger.held(exposure).unwrap();
        let limit = trades.positions.limit(exposure);
        limit.is_some_and(|limit| limit.left() < held)
    }

    /// Whether a sell of the owner can still fill, or one that has filled belongs to no trade yet.
    fn owner_sells(&self) -> bool {
        let ledger = &self.desk.account.trades.ledger;
        let exposure = &ledger.get(self.trade).unwrap().id.exposure;
        let can_fill = |it: &Placed| it.order_id.is_none() && it.sells() && it.left() > 0;
        self.at_broker.iter().any(can_fill) || ledger.sales_of_nobody(exposure).next().is_some()
    }

    /// Whether the contract is flat in the ledger and really at the broker. The other trade has
    /// sold some of this one then, after an end of its sell that was wrong.
    fn has_nothing_to_sell(&self) -> bool {
        let ledger = &self.desk.account.trades.ledger;
        let exposure = &ledger.get(self.trade).unwrap().id.exposure;
        ledger.held(exposure).unwrap() == 0 && self.long() == 0
    }

    /// How many orders of the rounds were too much for a sell bound since the last order of the
    /// exit that left. One that the excess rule has withdrawn counts too (08 "The one try"). The
    /// owner's own order gets no try and uses none, but it ends the row when it leaves.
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
        last.filter(|it| !is_the_owners(it.created().purpose))
            .filter_map(|it| it.why_not_sent())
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
        // It rests at the price that the owner has named, or waits for the entry (13 §5c, point 9).
        let is_there = bound.sells_of(share).next().is_some();
        let waits = share.held() == 0 && bound.entries_of(share).next().is_some();
        let is_right = match self.state() {
            None | Some(LadderState::Done | LadderState::Ended) => true,
            Some(LadderState::At(LadderStep::OwnerOrder)) => is_there,
            Some(LadderState::At(step)) => step == LadderStep::RoundPause,
            Some(LadderState::Clearing { next }) => next == LadderStep::Rung0 && waits,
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
        self.leaves_no_long_alone();
        if is_all_sold {
            // The true number is known already, so no answer frees the exit.
            self.counts("nothing is left to sell");
        }
        if waits_for_an_answer {
            self.asks_again();
        }
    }

    /// What is held has a sell at the broker, or the engine names what is in its way, or the owner
    /// has taken it over.
    fn leaves_no_long_alone(&mut self) {
        let share = self.desk.account.trades.ledger.get(self.trade).unwrap();
        if !self.rules.orders || share.held() <= 0 {
            return;
        }
        let is_the_owners = matches!(share.management, Management::UserManaged { .. });
        let has_a_sell = self.desk.account.bound().sells_of(share).next().is_some();
        let exit = self.desk.account.exit(self.trade);
        let runs = !matches!(self.state(), None | Some(LadderState::Done));
        let is_named = exit.and_then(Exit::not_closed).is_some();
        let protection = self
            .desk
            .journal
            .iter()
            .rev()
            .find_map(|it| match &it.event {
                Event::ProtectionChanged(it) if it.allocation.trade_id == self.trade => {
                    Some(&it.state)
                }
                _ => None,
            });
        let waits = match protection {
            Some(ProtectionState::Obligated { waits_for } | ProtectionState::Gap { waits_for }) => {
                waits_for.as_ref().map(|it| it.code)
            }
            Some(ProtectionState::OverlapDetected) if self.is_sold_by_others() => {
                Some(ReasonCode::SellOverlap)
            }
            _ => None,
        };
        let how = if has_a_sell {
            "a sell".to_owned()
        } else if runs && is_named {
            "an exit that says why".to_owned()
        } else if is_the_owners {
            "the owner".to_owned()
        } else if let Some(code) = waits {
            format!("nothing, for {code}")
        } else {
            self.fails("A LONG IS LEFT ALONE");
        };
        self.counts(&format!("held by {how}"));
        if waits == Some(ReasonCode::SellOverlap) && !has_a_sell {
            // Those sells go, and what they covered is the engine's again.
            for place in 0..self.at_broker.len() {
                if self.at_broker[place].order_id.is_none() && self.at_broker[place].left() > 0 {
                    self.at_broker[place].status = ReportedStatus::Cancelled;
                    self.says(place);
                }
            }
            self.gets_out();
            self.leaves_no_long_alone();
        }
    }

    /// Whether the sells at the broker that are not the engine's cover all that is held there.
    fn is_sold_by_others(&self) -> bool {
        let others = self.at_broker.iter();
        let others = others.filter(|it| it.sells() && it.order_id.is_none());
        let left: u32 = others.map(Placed::left).sum();
        i64::from(left) >= self.long()
    }

    /// The broker is asked for the position again and says what is true. Then the exit gets out by
    /// itself.
    fn asks_again(&mut self) {
        self.counts("the position is asked for again");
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

fn ways_of(seeds: std::ops::Range<u64>, orders: bool) -> BTreeMap<String, u32> {
    makes_runs(seeds, orders, |_| {})
}

fn makes_runs(
    seeds: std::ops::Range<u64>,
    orders: bool,
    begins: fn(&mut Run),
) -> BTreeMap<String, u32> {
    let mut ways = BTreeMap::new();
    for seed in seeds {
        let rules = Rules {
            orders,
            ..rules(seed % 64)
        };
        let mut run = Run::new(seed, rules);
        run.trace.push(format!("run {seed}"));
        begins(&mut run);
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
    let ways = ways_of(0..768, false);
    for (way, number) in &ways {
        println!("{number:6} {way}");
    }
    let missing = ROWS.iter().filter(|(_, way)| !ways.contains_key(*way));
    assert_eq!(Vec::from_iter(missing), Vec::<&(&str, &str)>::new());
}

/// The same with the shields, the window and everything that the owner orders (13 §5c, §5d).
#[test]
fn t_prt_011_no_order_of_the_owner_leaves_two_sells_or_a_long_alone() {
    let ways = ways_of(0..384, true);
    for (way, number) in &ways {
        println!("{number:6} {way}");
    }
    let missing = OWNERS_ROWS
        .iter()
        .filter(|(_, way)| !ways.contains_key(*way));
    assert_eq!(Vec::from_iter(missing), Vec::<&(&str, &str)>::new());
}

/// What those runs have to come by.
const OWNERS_ROWS: [(&str, &str); 19] = [
    ("T-FSM-290", "sells by OWNER_FLATTEN"),
    ("T-FSM-276", "sells by OWNER_LIMIT_EXIT"),
    ("T-FSM-273", "sells by HARD_STOP"),
    ("T-FSM-273", "sells by MAX_HOLD"),
    ("T-FSM-288", "sells by LIQUIDATION_WINDOW"),
    ("T-FSM-289", "— > CLEARING OWNER_ORDER"),
    ("T-FSM-289", "RUNG > CLEARING OWNER_ORDER"),
    ("T-FSM-289", "MKT > CLEARING OWNER_ORDER"),
    ("T-FSM-289", "ROUND_PAUSE > OWNER_ORDER"),
    ("T-FSM-314", "OWNER_ORDER > CLEARING OWNER_ORDER"),
    ("T-FSM-294", "OWNER_ORDER > CLEARING RUNG"),
    ("T-FSM-292", "OWNER_ORDER > MKT"),
    ("T-FSM-293", "OWNER_ORDER > DONE"),
    ("T-FSM-296", "RUNG > DONE"),
    ("T-FSM-298", "a restart"),
    ("T-FSM-303", "a cancel did not work"),
    ("REQ-PRT-018", "held by a sell"),
    ("REQ-PRT-018", "held by an exit that says why"),
    ("T-FSM-270", "held by the owner"),
];

/// Runs in which a protective sell that nobody had refused was not sent again.
#[test]
fn t_fsm_258_the_runs_that_lost_a_sell_come_to_rest() {
    for seed in [21_001_397, 21_001_423] {
        ways_of(seed..seed + 1, false);
    }
}

#[test]
#[ignore = "deep"]
fn t_prt_011_deep_from_1_000() {
    makes_many_runs(1_000, false);
}

#[test]
#[ignore = "deep"]
fn t_prt_011_deep_with_the_owner_from_1_000() {
    makes_many_runs(1_000, true);
}

#[test]
#[ignore = "deep"]
fn t_prt_011_deep_from_1_000_000() {
    makes_many_runs(1_000_000, false);
}

#[test]
#[ignore = "deep"]
fn t_prt_011_deep_from_7_000_000() {
    makes_many_runs(7_000_000, false);
}

/// Rare ones out of the deep run, each for a rule of its own: a stop over the owner's order at the
/// very end, a stop that is due when the owner orders, sells of the owner over all that is held
/// (twice), executions while the position is asked for, and a new breach after a restart.
#[test]
fn t_prt_011_rare_runs_with_the_owner() {
    for seed in [23_810, 12_098, 18_331, 23_306, 24_996, 6_743] {
        ways_of(seed..seed + 1, true);
    }
    let ways = makes_runs(0..64, true, Run::sells_beside_an_older_one);
    let steered = ways.get("the owner's order fills beside an older sell");
    assert!(steered.is_some_and(|number| *number > 32), "{steered:?}");
}

/// Every run is made, also after one that fails, so that all of those are named.
fn makes_many_runs(first: u64, orders: bool) {
    let mut all: BTreeMap<String, u32> = BTreeMap::new();
    let mut failed = Vec::new();
    for seed in first..first + 40_000 {
        match std::panic::catch_unwind(|| ways_of(seed..seed + 1, orders)) {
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
