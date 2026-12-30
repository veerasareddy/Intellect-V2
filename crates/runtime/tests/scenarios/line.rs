//! What stands between the core and the rest of a scenario: the line to the simulated broker, and the
//! source of its ids. Both note how far the journal was, so that a run can end at any record of a
//! lap: what the core has sent waits here until the test knows which records there are.

use adapters::sim::{Call, Fault, SimBroker};
use adapters::venue::ExecutionVenue;
use intellect_core::contract::OptionSeries;
use intellect_core::fees::FeeSchedule;
use intellect_core::id::{EventId, IdError, IdSource, OrderId, SeededIds};
use intellect_core::market_types::OptionState;
use intellect_core::time::TsNs;
use intellect_core::trading_types::{
    DurableCommand, NativeId, NativeOrderIdentity, OrderReport, RejectClass, VenueCapabilities,
    VenueCommand, VenueEvent, VenueQuery, VenueReport, VenueText,
};
use runtime::trading_core::Venue;
use std::collections::{BTreeMap, VecDeque};
use std::mem;
use std::sync::{Arc, Mutex, MutexGuard};
use storage::journal::JournalWriter;
use uuid::Uuid;

/// The number of the last record that was handed to the journal.
pub fn handed(journal: &JournalWriter) -> u64 {
    journal.hand_over(Vec::new()).unwrap().end - 1
}

enum Outgoing {
    Connect(Option<NativeId>),
    Command(DurableCommand),
    Question(VenueQuery),
}

/// What becomes of the questions of the core.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answers {
    /// Each has its answer.
    All,
    /// No question for the orders arrives.
    NoOrders,
    /// No question for the positions arrives.
    NoPositions,
    /// No question for an order arrives: neither one for that order alone nor one for all of them.
    NotForAnOrder,
    /// Every answer is there, and it names nothing.
    Nothing,
}

pub struct Broker {
    pub sim: SimBroker,
    /// Its last word on each of its orders.
    pub orders: BTreeMap<String, OrderReport>,
    /// How many contracts it holds, by its last answer about all of its positions.
    pub held: Option<i64>,
    /// How it answers questions for now.
    pub answers: Answers,
    /// Each command that has reached it, by its kind and its order, the oldest first.
    pub got: Vec<(&'static str, OrderId)>,
    /// What it writes beside each code with which it refuses an order, in the place of its own words.
    pub words: Option<String>,
    /// What it says before anything else, the oldest first.
    pub also: VecDeque<VenueEvent>,
    /// What has not left, each with the last record that there was before it.
    outgoing: Vec<(u64, Outgoing)>,
    journal: Arc<JournalWriter>,
}

impl Broker {
    /// What it says next. It is kept here too, also when no engine hears it.
    pub fn says(&mut self) -> Option<VenueEvent> {
        if let Some(event) = self.also.pop_front() {
            return Some(event);
        }
        let mut event = self.sim.next_event()?;
        if let VenueReport::Order(order) = &mut event.report
            && order.venue_code.is_some()
            && let Some(words) = &self.words
        {
            order.venue_text = Some(VenueText(words.clone()));
        }
        match &event.report {
            VenueReport::Order(order) => self.keeps(order),
            // What nobody was told while the connection was away stands only here.
            VenueReport::Orders { orders, .. } => orders.iter().for_each(|it| self.keeps(it)),
            VenueReport::Positions {
                answer_to: Some(_),
                positions,
                ..
            } => self.held = Some(positions.iter().map(|it| it.qty.get()).sum()),
            _ => {}
        }
        Some(event)
    }

    fn keeps(&mut self, order: &OrderReport) {
        if let Some(id) = order.ids.host_ids.last()
            && order.terms.is_some()
        {
            self.orders.insert(id.to_string(), order.clone());
        }
    }

    /// Brings to the broker what was sent while the journal was where `has_left` allows. The rest is
    /// lost.
    pub fn deliver(&mut self, has_left: impl Fn(u64) -> bool) {
        for (after, what) in mem::take(&mut self.outgoing) {
            if !has_left(after) {
                continue;
            }
            match what {
                Outgoing::Connect(last_recorded) => self.sim.connect(last_recorded.as_ref()),
                Outgoing::Command(command) => {
                    self.got.push(match command.command() {
                        VenueCommand::Place { order, .. } => ("place", order.order_id),
                        VenueCommand::Cancel { order } => ("cancel", order.order_id),
                        VenueCommand::Replace { order, .. } => ("replace", order.order_id),
                    });
                    self.sim.send(command);
                }
                Outgoing::Question(query) => self.asked(query),
            }
        }
    }

    fn asked(&mut self, query: VenueQuery) {
        match (self.answers, &query) {
            (Answers::NoOrders, VenueQuery::Orders { .. })
            | (Answers::NoPositions, VenueQuery::Positions { .. })
            | (Answers::NotForAnOrder, VenueQuery::Order { .. } | VenueQuery::Orders { .. }) => {
                return;
            }
            (Answers::Nothing, _) => {
                let class = RejectClass::Permanent;
                let code = "none";
                self.sim
                    .fault(Call::Question, Fault::Refused { class, code });
            }
            _ => {}
        }
        self.sim.ask(query);
    }

    /// How many commands the core has sent since the last delivery.
    pub fn commands(&self) -> usize {
        let commands = self.outgoing.iter();
        let commands = commands.filter(|(_, what)| matches!(what, Outgoing::Command(_)));
        commands.count()
    }

    fn leaves(&mut self, what: Outgoing) {
        self.outgoing.push((handed(&self.journal), what));
    }
}

/// The broker as the core sees it. The market shows it nothing: an order fills when the test says
/// so.
#[derive(Clone)]
pub struct Line {
    broker: Arc<Mutex<Broker>>,
    capabilities: VenueCapabilities,
}

impl Line {
    pub fn new(
        sim: SimBroker,
        capabilities: VenueCapabilities,
        journal: Arc<JournalWriter>,
    ) -> Self {
        let broker = Broker {
            sim,
            orders: BTreeMap::new(),
            held: None,
            answers: Answers::All,
            got: Vec::new(),
            words: None,
            also: VecDeque::new(),
            outgoing: Vec::new(),
            journal,
        };
        Self {
            broker: Arc::new(Mutex::new(broker)),
            capabilities,
        }
    }

    pub fn broker(&self) -> MutexGuard<'_, Broker> {
        self.broker.lock().unwrap()
    }

    /// The next engine writes into another file.
    pub fn follows(&self, journal: Arc<JournalWriter>) {
        self.broker().journal = journal;
    }
}

impl ExecutionVenue for Line {
    fn capabilities(&self) -> &VenueCapabilities {
        &self.capabilities
    }

    fn connect(&mut self, last_recorded: Option<&NativeId>) {
        let last_recorded = last_recorded.cloned();
        self.broker().leaves(Outgoing::Connect(last_recorded));
    }

    fn identify(&mut self, order_id: OrderId) -> Option<NativeOrderIdentity> {
        self.broker().sim.identify(order_id)
    }

    fn send(&mut self, command: DurableCommand) {
        self.broker().leaves(Outgoing::Command(command));
    }

    fn ask(&mut self, query: VenueQuery) {
        self.broker().leaves(Outgoing::Question(query));
    }

    fn next_event(&mut self) -> Option<VenueEvent> {
        self.broker().says()
    }
}

impl Venue for Line {
    fn has_room(&self) -> bool {
        true
    }

    fn list(&mut self, _: &OptionSeries, _: &FeeSchedule) {}

    fn show(&mut self, _: &OptionState) {}
}

struct Drawn {
    ids: SeededIds,
    /// Each id with the last record that there was when it was drawn.
    after: BTreeMap<[u8; 16], u64>,
    journal: Arc<JournalWriter>,
}

/// One source for a whole run, whoever draws and however often the engine ends.
#[derive(Clone)]
pub struct Ids(Arc<Mutex<Drawn>>);

impl Ids {
    pub fn new(seed: u64, journal: Arc<JournalWriter>) -> Self {
        Self(Arc::new(Mutex::new(Drawn {
            ids: SeededIds::new(seed),
            after: BTreeMap::new(),
            journal,
        })))
    }

    pub fn follows(&self, journal: Arc<JournalWriter>) {
        self.0.lock().unwrap().journal = journal;
    }

    /// Whether the record with this number is the first one of its step: the records of a step are
    /// made before any of them is handed over.
    pub fn is_first(&self, seq: u64, record: EventId) -> bool {
        let drawn = self.0.lock().unwrap();
        let after = drawn.after.get(record.as_bytes());
        after.is_none_or(|after| after + 1 == seq)
    }
}

impl IdSource for Ids {
    fn draw(&mut self, at: TsNs) -> Result<Uuid, IdError> {
        let mut drawn = self.0.lock().unwrap();
        let id = drawn.ids.draw(at)?;
        let after = handed(&drawn.journal);
        drawn.after.insert(*id.as_bytes(), after);
        Ok(id)
    }

    fn continue_at(&mut self, position: u64) {
        self.0.lock().unwrap().ids.continue_at(position);
    }
}
