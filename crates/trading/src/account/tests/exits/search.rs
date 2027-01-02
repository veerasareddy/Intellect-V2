//! The searches of ADR-0041 ("Verification") on the built account (M1-36; 13 §6; 26 §3; scenario
//! 92; REQ-TEST-002, the protection half).
//!
//! A run of the exits is searched breadth first: in every state each move of the row is tried in
//! each of its ways, and a state is gone on from once. The moves and the judgements are those of
//! the random runs in `exits.rs`; there chance chooses one way, here every way is taken. Each
//! state is judged as the run goes. A state in which nothing is on its way any more and time alone
//! changes nothing is brought to rest as a random run is at its end: then the exit has to have
//! come to its end, or it names what is in its way. From the other states time leads on to such a
//! state, which the search reaches too.
//!
//! The model of the record has no time, and the account has. Timers are moves here: time passes
//! by one of the waits of a run. The state of a search holds no id and no time, so two states that
//! differ only in when a wait began are one (as in `orders/search.rs`). What a row has can happen
//! as often as it can, so the state holds no count of it either. Only a false end of an order
//! happens once, as in the model of the record, and the state holds whether it has.
use super::super::ladder::in_short;
use super::super::shield::day;
use super::choose::{RARE, Rare, Script};
use super::*;
use crate::risk::intent::Entry;
use intellect_core::definition::DefinitionVersion;
use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
mod ended;
mod parallel;
mod record;
mod rows;
mod stops;

/// How many words, commands or records can be on their way at once.
const MOST_UNHEARD: usize = 2;

/// What can happen in one move of a search.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Move {
    /// The venue fills one of the engine's orders, the entry among them.
    Fills,
    /// The venue ends an order by itself.
    Ends,
    /// The venue says once more what it said.
    Repeats,
    Arrives,
    Hears,
    HearsFill,
    Releases,
    Price,
    Waits,
    Stop,
    /// The owner orders something in the app.
    Orders,
    /// The owner sells at the broker.
    Sale,
    /// The owner rests a sell at the broker, or it fills, or the owner cancels it.
    Rests,
    Resolves,
    Window,
    Close,
    Connection,
    Restart,
    /// The journal fails; `emergency.log` takes what lowers the risk.
    Journal,
    /// `emergency.log` fails too.
    Emergency,
    Resume,
    Acknowledges,
}

impl Move {
    /// What the row has to have for it. The others are always there, or named where they happen.
    const fn rare(self) -> Option<Rare> {
        Some(match self {
            Self::Price => Rare::Price,
            Self::Stop => Rare::Stop,
            Self::Sale => Rare::Sale,
            Self::Rests => Rare::Rests,
            Self::Resolves => Rare::Resolution,
            Self::Window => Rare::Window,
            Self::Close => Rare::Close,
            Self::Connection => Rare::Connection,
            Self::Restart => Rare::Restart,
            Self::Journal => Rare::Journal,
            Self::Emergency => Rare::Emergency,
            Self::Resume => Rare::Resume,
            Self::Acknowledges => Rare::Acknowledge,
            Self::Repeats => Rare::Lost,
            _ => return None,
        })
    }
}

/// Where a search begins.
#[derive(Clone, Copy, Debug)]
struct Start {
    /// The contracts of the trade, bought before the search begins.
    held: u32,
    /// What its entry can still buy.
    further: u32,
    /// Another trade on the same contract, with as much.
    two: bool,
    /// A ticket of the owner, or an entry of a strategy.
    manual: bool,
    /// The venue changes an order in place.
    in_place: bool,
    /// The shields, the window and the owner's orders.
    orders: bool,
    /// The strategy's lane holds to the settlement.
    holds: bool,
}

/// One search of the record.
#[derive(Clone, Copy, Debug)]
struct Row {
    start: Start,
    /// What may happen.
    rare: [bool; RARE],
    /// The states at which the record cut it. `None`: it ran to its end.
    cut: Option<usize>,
}

/// What a search found.
#[derive(Debug, PartialEq, Eq)]
struct Found {
    states: usize,
    at_rest: usize,
    /// It ran to its end.
    is_complete: bool,
}

/// One step of the way to a state: the move, and the choices that it made.
#[derive(Clone)]
struct Way {
    before: usize,
    what: Move,
    choices: Box<[usize]>,
}

impl Run {
    fn at_the_start(row: &Row) -> Self {
        let start = row.start;
        let rules = Rules {
            in_place: start.in_place,
            target: true,
            other: start.two,
            owner: row.rare[Rare::Sale as usize] || row.rare[Rare::Rests as usize],
            restarts: row.rare[Rare::Restart as usize],
            wrong_ends: row.rare[Rare::WrongEnd as usize],
            orders: start.orders,
        };
        let mut run = Self {
            rng: Chooser::Script(Script::with([false; RARE])),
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
        if !start.in_place {
            run.desk.capabilities.replace_mode = ReplaceMode::CancelThenPlace;
        }
        run.desk.syncs = true;
        run.desk.holds = start.holds.then_some(DefinitionVersion::FIRST);
        run.does(connection(ConnectionChange::SignedIn));
        run.enters(start);
        run.trade = *run.made.values().next().unwrap();
        if start.two {
            run.enters(start);
            let first = run.trade;
            run.other = run.made.values().copied().find(|it| *it != first);
        }
        run.is_quiet(100 * MS);
        if start.held > 0 {
            for place in 0..run.at_broker.len() {
                run.rng = Chooser::Script(Script::given(&[start.held as usize - 1], [false; RARE]));
                run.fills_up_to(place, start.held);
            }
        }
        run.is_quiet(100 * MS);
        if start.orders {
            run.desk.shield = day;
            run.desk.window = |_| 15 * MINUTE;
            run.sets(Policy::SystemManaged);
        }
        run.is_calm = false;
        run.rng = Chooser::Script(Script::with(row.rare));
        run
    }
    /// The entry of the trade: a ticket of the owner with a target, or an entry of a strategy.
    fn enters(&mut self, start: Start) {
        let qty = start.held + start.further;
        let intent = if start.manual {
            manual_of(qty, Some(250_000))
        } else {
            let mut entry = super::super::create::of_a_strategy();
            if let Entry::Strategy { qty: of_it, .. } = &mut entry {
                *of_it = NonZeroU32::new(qty).unwrap();
            }
            Intent {
                entry,
                ..manual_of(qty, None)
            }
        };
        self.does(entry(intent));
    }
    /// The same state, for another way on from it. Its ids come from a source of their own.
    fn copy(&self, seed: u64) -> Self {
        let mut desk = self.desk.copy();
        desk.ids = SeededIds::new(seed);
        desk.sessions_asked = self.desk.sessions_asked.clone();
        Self {
            rng: self.rng.clone(),
            rules: self.rules,
            desk,
            at_broker: self.at_broker.clone(),
            executions: self.executions.clone(),
            commands: self.commands.iter().map(again).collect(),
            words: self.words.clone(),
            fills: self.fills.clone(),
            held: self.held.clone(),
            made: self.made.clone(),
            ways: BTreeMap::new(),
            trace: Vec::new(),
            ..*self
        }
    }
    /// Makes the move in the way that the script of the chooser gives.
    fn makes(&mut self, what: Move) {
        if let Some(rare) = what.rare()
            && !self.rng.uses(rare)
        {
            return;
        }
        match what {
            Move::Fills => self.fills_some(),
            Move::Ends => self.ends_one(),
            Move::Repeats => self.repeats(),
            Move::Arrives => self.command_arrives(),
            Move::Hears => self.hears_a_word(),
            Move::HearsFill => self.hears_a_fill(),
            Move::Releases => self.releases(),
            Move::Price => {
                self.bid = self.rng.one_of(&[44, 50, 56]);
                self.quotes_the_bid();
            }
            Move::Waits => self.waits(),
            Move::Stop => self.stops(),
            Move::Orders => self.orders(),
            Move::Sale => self.sells_at_the_broker(),
            Move::Rests => self.rests_at_the_broker(),
            Move::Resolves => self.resolves(),
            Move::Window => self.nears_the_close(),
            Move::Close => self.session(),
            Move::Connection => self.connects(),
            Move::Restart => self.restarts(),
            Move::Journal => self.desk.only_less_risk = true,
            Move::Emergency => self.desk.can_record = false,
            Move::Resume => self.resumes(),
            Move::Acknowledges => self.acknowledges(),
        }
        self.is_within_the_long();
        self.protects_once();
    }
    /// At most one protective sell of an allocation can fill (REQ-TEST-002).
    fn protects_once(&self) {
        for trade_id in [Some(self.trade), self.other].into_iter().flatten() {
            let sells = self.desk.account.orders.sells();
            let protects = sells.filter(|it| {
                let created = it.created();
                let is_protective = matches!(created.purpose, OrderPurpose::Protect(_));
                created.trade_id == trade_id
                    && is_protective
                    && it.open_qty() > 0
                    && !it.came_back()
            });
            if protects.count() > 1 {
                self.fails("TWO PROTECTIVE SELLS can fill");
            }
        }
    }
    /// The venue fills one of the engine's orders, as much of it as it likes. Unlike in a random
    /// run, an entry can fill whole, and the trade end.
    fn fills_some(&mut self) {
        let place = self.rng.below(self.at_broker.len());
        if self.at_broker[place].order_id.is_some() {
            self.fills_up_to(place, self.at_broker[place].left());
        }
    }
    /// The owner sells some of what is held at the broker, at once.
    fn sells_at_the_broker(&mut self) {
        let number = 500 + u32::try_from(self.at_broker.len()).unwrap();
        let qty = self.rng.qty(2);
        self.at_broker.push(Placed {
            number,
            order_id: None,
            terms: terms(Side::Sell, qty, 160),
            filled: 0,
            status: ReportedStatus::Working,
        });
        let place = self.at_broker.len() - 1;
        self.says(place);
        self.fills_up_to(place, qty);
        if self.at_broker[place].left() > 0 {
            self.at_broker[place].status = ReportedStatus::Cancelled;
            self.says(place);
        }
    }
    /// The owner rests a sell at the broker, for what is held or for one more, or it fills, or the
    /// owner cancels it.
    fn rests_at_the_broker(&mut self) {
        let is_open = |it: &Placed| it.order_id.is_none() && it.left() > 0;
        if let Some(place) = self.at_broker.iter().position(is_open) {
            if self.rng.chance(50) {
                self.at_broker[place].status = ReportedStatus::Cancelled;
                return self.says(place);
            }
            return self.fills_up_to(place, self.at_broker[place].left());
        }
        let number = 500 + u32::try_from(self.at_broker.len()).unwrap();
        let held = u32::try_from(self.long().max(1)).unwrap();
        let qty = held + u32::from(self.rng.chance(50));
        self.at_broker.push(Placed {
            number,
            order_id: None,
            terms: terms(Side::Sell, qty, 160),
            filled: 0,
            status: ReportedStatus::Working,
        });
        self.says(self.at_broker.len() - 1);
    }
    /// A stop of a trade is breached. Where the shields decide, the bid falls below the hard stop
    /// of each; else the stop is decided as in the random runs.
    fn stops(&mut self) {
        if self.rules.orders {
            self.bid = 46;
            let now = TsNs(START + self.desk.now);
            let quote = bid_of(self.bid, Some(now), now);
            let contract = CONTRACT.parse().unwrap();
            self.does(What::Quote { contract, quote });
            return;
        }
        let other = self.other.filter(|_| self.rng.chance(50));
        let trade_id = other.unwrap_or(self.trade);
        self.does(What::StopExit {
            trade_id,
            stop: StopExit::HardStop,
            record: None,
        });
    }
    /// The owner resumes after the journal failed: what was made meanwhile is taken over, and
    /// nothing leaves while that is so (16 §7).
    fn resumes(&mut self) {
        if self.desk.can_record && !self.desk.only_less_risk {
            return;
        }
        (self.desk.can_record, self.desk.only_less_risk) = (true, false);
        self.desk.is_replaying = true;
        self.does(What::Tick);
        self.desk.is_replaying = false;
        self.does(What::Tick);
    }
    /// The owner knows the risk of a sell of which nobody knows what became.
    fn acknowledges(&mut self) {
        let is_lost = |it: &&Order| matches!(it.state(), OrderState::Unknown(_));
        let lost = self.desk.account.orders.sells().find(is_lost);
        if let Some(order_id) = lost.map(|it| it.created().order_id) {
            let worst_case = self.desk.exact_sums(order_id).2;
            self.does(What::Acknowledge(OrderOwnerAcknowledged {
                order_id,
                worst_case,
            }));
        }
    }
    /// Whether nothing is on its way any more: no command, word, fill or record.
    fn is_still(&self) -> bool {
        self.commands.is_empty()
            && self.words.is_empty()
            && self.fills.is_empty()
            && self.held.is_empty()
    }
    /// Whether more is on its way than a search lets be: else every wait for an answer would add one
    /// more, and the search would have no end (as `orders/search.rs` bounds it).
    fn is_crowded(&self) -> bool {
        self.words.len() + self.fills.len() > MOST_UNHEARD
            || self.commands.len() > MOST_UNHEARD
            || self.held.len() > MOST_UNHEARD
    }
    /// Everything that decides what can come next, without ids and times. A new field of the run
    /// has to be named here.
    fn key(&self) -> u64 {
        let mut text = String::new();
        self.state_in(&mut text);
        let mut hash = DefaultHasher::new();
        text.hash(&mut hash);
        hash.finish()
    }
    fn state_in(&self, text: &mut String) {
        let account = &self.desk.account;
        let alive: Vec<&Order> = account
            .orders
            .all()
            .filter(|it| self.is_alive(it))
            .collect();
        let alias = |order_id: Option<OrderId>| {
            let place = alive
                .iter()
                .position(|it| Some(it.created().order_id) == order_id);
            place.map_or("x".to_owned(), |place| place.to_string())
        };
        let by_number = |number: &str| {
            let placed = self
                .at_broker
                .iter()
                .find(|it| it.number.to_string() == number);
            placed.map_or("owner".to_owned(), |it| alias(it.order_id))
        };
        for order in &alive {
            let created = order.created();
            let at_broker = self
                .at_broker
                .iter()
                .find(|it| it.order_id == Some(created.order_id));
            let at_broker = at_broker.map(|it| (it.filled, status(&it.status), it.left()));
            let held = self
                .held
                .iter()
                .filter(|record| self.is_record_of(**record, order));
            text.push_str(&format!(
                "[{} {:?} {:?} {} {} {} {} {:?} {} {:?}]",
                created.trade_id == self.trade,
                created.purpose,
                order.terms(),
                state(order.state()),
                order.filled_qty(),
                order.open_qty(),
                order.came_back(),
                order.wanted_dead_by(),
                held.count(),
                at_broker,
            ));
        }
        let owners = self
            .at_broker
            .iter()
            .filter(|it| it.order_id.is_none() && it.left() > 0);
        let owners = owners.map(|it| (it.terms.qty.get(), it.filled, status(&it.status)));
        text.push_str(&format!(
            "{:?} {} {}",
            owners.collect::<Vec<_>>(),
            self.long(),
            self.executions.len()
        ));
        for trade_id in [Some(self.trade), self.other].into_iter().flatten() {
            self.trade_in(trade_id, text);
        }
        for command in &self.commands {
            text.push_str(&match command {
                VenueCommand::Place { order, terms, .. } => {
                    format!("P{} {terms:?}", alias(Some(order.order_id)))
                }
                VenueCommand::Cancel { order } => format!("C{}", alias(Some(order.order_id))),
                VenueCommand::Replace { order, terms, .. } => {
                    format!("R{} {terms:?}", alias(Some(order.order_id)))
                }
            });
        }
        let number = |ids: &ReportedIds| {
            ids.native_order_id
                .as_ref()
                .map_or("—".to_owned(), |it| by_number(&it.to_string()))
        };
        for word in &self.words {
            text.push_str(&match word {
                VenueReport::Order(it) => format!(
                    "o{} {} {:?} {}",
                    it.order_id
                        .map_or_else(|| number(&it.ids), |id| alias(Some(id))),
                    status(&it.status),
                    it.filled,
                    it.answer_to.is_some()
                ),
                VenueReport::Orders { orders, .. } => format!("l{}", orders.len()),
                VenueReport::Executions { executions, .. } => format!("x{}", executions.len()),
                VenueReport::Positions { positions, .. } => {
                    let qty = positions.iter().map(|it| it.qty.get()).sum::<i64>();
                    format!("p{qty}")
                }
                other => format!("{other:?}"),
            });
        }
        for fill in &self.fills {
            text.push_str(&format!("f{} {}", number(&fill.ids), fill.qty.get()));
        }
        // Which questions are open, and not how often each was asked: the engine asks again while
        // nobody answers, and an answer is to the oldest of its kind.
        let open = self.desk.open.iter().map(|query| match query {
            VenueQuery::Order { order, .. } => alias(Some(order.order_id)),
            query => short(format!("{query:?}")),
        });
        let open: std::collections::BTreeSet<String> = open.collect();
        let desk = &self.desk;
        let phase = (desk.now >= CLOSE - 15 * MINUTE, desk.now >= CLOSE);
        text.push_str(&format!(
            "{:?} {} {} {} {} {} {} {phase:?} {} {:?} {} {} {} {} {} {}",
            open,
            desk.connected,
            desk.can_record,
            desk.only_less_risk,
            desk.is_replaying,
            desk.closed.is_some(),
            desk.next_session.is_some(),
            self.bid,
            self.lowest,
            self.renews,
            self.has_a_word,
            self.started_by_window,
            self.decisions,
            self.is_calm,
            self.refusals_in_a_row(),
        ));
        text.push_str(&format!(" {}", self.rng.uses(Rare::WrongEnd)));
    }
    fn trade_in(&self, trade_id: TradeId, text: &mut String) {
        let account = &self.desk.account;
        let ledger = &account.trades.ledger;
        let share = ledger.get(trade_id);
        let exposure = share.map(|it| it.id.exposure.clone());
        let held = share.map(|it| (it.held(), format!("{:?}", it.management)));
        let exit = account.exit(trade_id);
        let exit = exit.map(|it| {
            (
                in_short(it),
                it.stop(),
                it.not_closed().map(|it| short(format!("{it:?}"))),
            )
        });
        let protection = self
            .desk
            .journal
            .iter()
            .rev()
            .find_map(|it| match &it.event {
                Event::ProtectionChanged(it) if it.allocation.trade_id == trade_id => {
                    Some(&it.state)
                }
                _ => None,
            });
        let protection = protection.map(|it| match it {
            ProtectionState::Obligated { waits_for } | ProtectionState::Gap { waits_for } => {
                format!(
                    "{} {:?}",
                    short(format!("{it:?}")),
                    waits_for.as_ref().map(|it| it.code)
                )
            }
            it => short(format!("{it:?}")),
        });
        let contract = exposure.map(|exposure| {
            let nobody = ledger
                .sales_of_nobody(&exposure)
                .map(|(_, qty)| qty)
                .sum::<i64>();
            let limit = account
                .trades
                .positions
                .limit(&exposure)
                .map(|it| it.left());
            (ledger.held(&exposure), nobody, limit)
        });
        let tries = account.protection.tries_in_short(trade_id);
        text.push_str(&format!(
            "{{{held:?} {exit:?} {protection:?} {tries:?} {contract:?}}}"
        ));
    }
    /// Whether the order still matters: it can fill, or something about it is on its way.
    fn is_alive(&self, order: &Order) -> bool {
        let order_id = Some(order.created().order_id);
        let at_broker = self
            .at_broker
            .iter()
            .any(|it| it.order_id == order_id && it.left() > 0);
        let is_over = matches!(
            order.state(),
            OrderState::Filled
                | OrderState::Cancelled
                | OrderState::Expired
                | OrderState::Rejected(_)
                | OrderState::NotAccepted
                | OrderState::NotSent
        );
        !is_over || order.open_qty() > 0 || at_broker
    }
    fn is_record_of(&self, record: EventId, order: &Order) -> bool {
        let order_id = order.created().order_id;
        let record = self
            .desk
            .journal
            .iter()
            .rev()
            .find(|it| it.event_id == record);
        record.is_some_and(|it| match &it.event {
            Event::OrderCreated(it) => it.order_id == order_id,
            Event::OrderCancelRequested(it) => it.order_id == order_id,
            Event::OrderReplaceRequested(it) => it.order_id == order_id,
            _ => false,
        })
    }
    /// What may happen in the search.
    fn allowed(&self) -> [bool; RARE] {
        match &self.rng {
            Chooser::Script(script) => script.allowed,
            Chooser::Random(_) => [false; RARE],
        }
    }
}

/// A command on its way, in one more state of the search. The engine has none of these: in each
/// state the command leaves once.
fn again(command: &VenueCommand) -> VenueCommand {
    match command {
        VenueCommand::Place {
            order,
            contract,
            terms,
        } => VenueCommand::Place {
            order: order.clone(),
            contract: contract.clone(),
            terms: *terms,
        },
        VenueCommand::Cancel { order } => VenueCommand::Cancel {
            order: order.clone(),
        },
        VenueCommand::Replace {
            order,
            contract,
            terms,
        } => VenueCommand::Replace {
            order: order.clone(),
            contract: contract.clone(),
            terms: *terms,
        },
    }
}

/// The name of a state, and of what it holds when that is no id.
fn state(state: OrderState) -> String {
    match state {
        OrderState::Unknown(cause) => format!("UNKNOWN {}", short(format!("{cause:?}"))),
        OrderState::Rejected(class) => format!("REJECTED {class:?}"),
        state => state.to_string(),
    }
}

fn status(status: &ReportedStatus) -> String {
    match status {
        ReportedStatus::Rejected { class, .. } => format!("Rejected {class:?}"),
        status => short(format!("{status:?}")),
    }
}

/// The name before what it holds.
fn short(text: String) -> String {
    let end = text.find([' ', '(', '{']).unwrap_or(text.len());
    text[..end].to_owned()
}

/// Every state that the row reaches, each once, judged; or as many as the record had when it was
/// cut, or until `visit` has seen enough. It takes as many threads as `parallel::threads` gives.
fn search(row: &Row, visit: &mut dyn FnMut(&Run) -> bool) -> Found {
    search_in(row, parallel::threads(), comes_to_rest, visit)
}

/// The search on `threads` threads, which judges each state at rest with `judge`. The threads go on
/// from a chunk of the open states at once, each state alone; the states are visited, seen,
/// numbered and counted in their order, as on one thread, so the search finds the same.
fn search_in(
    row: &Row,
    threads: usize,
    judge: fn(&Run),
    visit: &mut dyn FnMut(&Run) -> bool,
) -> Found {
    let start = Run::at_the_start(row);
    let mut seen = HashSet::from([start.key()]);
    let mut ways = vec![Way {
        before: 0,
        what: Move::Waits,
        choices: Box::new([]),
    }];
    let mut open = VecDeque::from([0]);
    let mut at_rest = 0;
    let mut starts = parallel::starts(&start, threads);
    while !open.is_empty() {
        let chunk = open.len().min(parallel::chunk(threads));
        let chunk: Vec<usize> = open.drain(..chunk).collect();
        let gone_on = parallel::goes_on(&mut starts, row, &ways, &chunk, judge);
        for (number, gone_on) in chunk.into_iter().zip(gone_on) {
            // No thread went on from it, or a judgement broke there: here it is gone on from as on
            // one thread.
            let (node, step) = gone_on.map_or_else(
                || (rebuilt(&start, &ways, number), None),
                |(node, step)| (node, Some(step)),
            );
            let trail = Trail {
                ways: &ways,
                number,
                last: None,
            };
            if !visit(&node) {
                return Found {
                    states: seen.len(),
                    at_rest,
                    is_complete: false,
                };
            }
            drop(trail);
            let step = step.unwrap_or_else(|| goes_on_from(row, &ways, number, &node, judge));
            at_rest += usize::from(step.rests);
            for (next_key, way) in step.next {
                if seen.insert(next_key) {
                    ways.push(way);
                    open.push_back(ways.len() - 1);
                }
            }
            if number % 10_000 == 0 {
                println!(
                    "{number} gone on from, {} found, {at_rest} at rest",
                    seen.len()
                );
            }
            if row.cut.is_some_and(|cut| seen.len() >= cut) {
                return Found {
                    states: seen.len(),
                    at_rest,
                    is_complete: false,
                };
            }
        }
    }
    Found {
        states: seen.len(),
        at_rest,
        is_complete: true,
    }
}

/// Where one state leads: each next state that is not crowded, by its key and with its way there;
/// and whether the state came to rest.
struct Step {
    next: Vec<(u64, Way)>,
    rests: bool,
}

/// Goes on from the state with this number in each way of each move, and judges it with `judge`
/// where it comes to rest.
fn goes_on_from(row: &Row, ways: &[Way], number: usize, node: &Run, judge: fn(&Run)) -> Step {
    let mut trail = Trail {
        ways,
        number,
        last: None,
    };
    let key = node.key();
    // Whether time alone leads on from here.
    let mut goes_on = false;
    let mut found = Vec::new();
    for what in &row.moves() {
        let mut script = Script::with(node.allowed());
        loop {
            let planned = script.planned().to_vec();
            let mut next = node.copy(seed(number, *what, &planned));
            next.rng = Chooser::Script(script);
            trail.last = Some((*what, planned.clone()));
            next.makes(*what);
            let Chooser::Script(mut tried) = next.rng.clone() else {
                unreachable!();
            };
            let choices = planned.into_boxed_slice();
            let next_key = next.key();
            goes_on |= *what == Move::Waits && next_key != key;
            if !next.is_crowded() {
                let way = Way {
                    before: number,
                    what: *what,
                    choices,
                };
                found.push((next_key, way));
            }
            if !tried.next_way() {
                break;
            }
            tried.again();
            tried.allowed = node.allowed();
            script = tried;
        }
    }
    let rests = node.is_still() && !goes_on;
    if rests {
        trail.last = Some((Move::Waits, Vec::new()));
        judge(node);
    }
    Step { next: found, rests }
}

/// The seed of the ids of a copy: the same on every way to the same copy.
fn seed(number: usize, what: Move, choices: &[usize]) -> u64 {
    let mut hash = DefaultHasher::new();
    (number, what, choices).hash(&mut hash);
    hash.finish()
}

/// The state at the end of a way, made again from the start.
fn rebuilt(start: &Run, ways: &[Way], number: usize) -> Run {
    let mut steps = Vec::new();
    let mut at = number;
    while at != 0 {
        steps.push(at);
        at = ways[at].before;
    }
    let mut run = start.copy(seed(0, Move::Waits, &[]));
    for at in steps.into_iter().rev() {
        let way = &ways[at];
        // As the copy of the search had: its ids from a source of their own.
        run.desk.ids = SeededIds::new(seed(way.before, way.what, &way.choices));
        run.rng = Chooser::Script(Script::given(&way.choices, run.allowed()));
        run.makes(way.what);
        run.rng = Chooser::Script(Script::with(run.allowed()));
    }
    run
}

/// Nothing goes wrong any more: the exit comes to its end, or it names what is in its way; and
/// after the last trade nothing of it runs.
fn comes_to_rest(node: &Run) {
    let mut run = node.copy(1);
    run.rng = Chooser::random(1);
    run.comes_to_rest();
    run.expires();
}

/// Prints the way to a judgement that fails: that way is what one needs to see.
struct Trail<'a> {
    ways: &'a [Way],
    number: usize,
    last: Option<(Move, Vec<usize>)>,
}

impl Drop for Trail<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() && !parallel::is_quiet() {
            let mut steps = Vec::from_iter(self.last.take());
            let mut at = self.number;
            while at != 0 {
                let way = &self.ways[at];
                steps.push((way.what, way.choices.to_vec()));
                at = way.before;
            }
            steps.reverse();
            eprintln!("the way there: {steps:?}");
        }
    }
}

/// The model of the record has "one false end of an order" ("What the model leaves out"), so the
/// orders that work at the broker after the engine took them as ended never grow with the owner's
/// orders that repeat: at most one in every state.
#[test]
fn a_search_has_one_false_end_of_an_order() {
    let mut rare = [false; RARE];
    for it in [Rare::WrongEnd, Rare::Flatten, Rare::OwnerCancel] {
        rare[it as usize] = true;
    }
    let start = Start {
        held: 1,
        further: 0,
        two: false,
        manual: false,
        in_place: false,
        orders: true,
        holds: false,
    };
    let row = Row {
        start,
        rare,
        cut: None,
    };
    let mut most = 0;
    let found = search(&row, &mut |node| {
        let after_its_end = node.desk.account.orders.all().filter(|order| {
            let order_id = Some(order.created().order_id);
            let works = node
                .at_broker
                .iter()
                .any(|it| it.order_id == order_id && it.left() > 0);
            works && matches!(order.state(), OrderState::Cancelled)
        });
        most = most.max(after_its_end.count());
        most <= 1
    });
    assert!(
        found.is_complete,
        "{} states, {most} after their end",
        found.states
    );
    // The false end must still happen, or the rows that ask for it would no longer search it.
    assert_eq!(most, 1, "{} states", found.states);
}
