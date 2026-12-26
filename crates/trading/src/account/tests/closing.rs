//! The one way to close a trade, under whatever the venue says in whatever order (L-07).

use super::ledger::{SECOND, charged, fees, heard_of, is_correction, of};
use super::receipt::fee_table;
use super::settlement::end;
use super::trade::{Cycle, answer, ends, exposure, positions};
use super::*;
use intellect_core::event::ReceiptIssued;
use intellect_core::trading_types::{
    Delivery, ExpiryOutcome, LedgerAccount, Posting, ReceiptStatus, TradeSource,
};
use proptest::prelude::*;
use proptest::sample::Index;
use std::collections::BTreeMap;

/// The strike of the contract, in dollars.
const STRIKE: i64 = 590;

/// What the venue says of an execution now. An order with an odd number buys, one with an even
/// number sells.
#[derive(Clone, Debug)]
struct Fact {
    number: u32,
    seq: u32,
    qty: i64,
    cents: i64,
    at: i64,
    fee: Option<i128>,
}

impl Fact {
    const fn signed(&self) -> i64 {
        if self.number % 2 == 1 {
            self.qty
        } else {
            -self.qty
        }
    }

    fn report(&self, id: usize) -> What {
        let report = of(
            self.number,
            &format!("E{id}"),
            self.qty,
            self.cents,
            self.at,
        );
        heard_of(is_correction(self.seq, report))
    }

    fn paid(&self, id: usize) -> Option<What> {
        let fee = self.fee?;
        Some(charged(fees(&format!("E{id}"), self.seq, fee, None)))
    }
}

/// What the broker answers when it is asked what it holds.
#[derive(Clone, Debug)]
enum Word {
    Right,
    Wrong(i64),
    /// What was right when the question left.
    Old,
    LeftOut,
}

/// A question for what the broker holds.
#[derive(Clone, Copy, Debug)]
struct Question {
    no: QuestionNo,
    /// The step that asked it, and what was held then.
    step: u32,
    held: i64,
}

#[derive(Clone, Debug)]
enum Act {
    /// An execution of order 1 or 2, at a time of the venue's own.
    Fills(u32, i64, i64, i64),
    /// Another quantity and price of one that was reported.
    Corrects(Index, i64, i64),
    Pays(Index, i128),
    Ends(u32),
    /// The answer to any question that is open, or to none when no one is.
    Answers(Word, Index),
    /// An answer does not come, or only much later.
    Loses(Index),
    /// One comes that has come before, or that seemed lost.
    Repeats(Index),
    /// Somebody else needs to know what the broker holds.
    Compares,
    /// It says so without being asked.
    Streams,
    /// The connection is lost, or it is made.
    Connects(ConnectionChange),
    Waits(i64),
    /// The contract expires, and the broker says what became of what is held: nothing, or shares at
    /// so many cents above the strike.
    Expires(Option<i64>),
    /// Everything that is needed to end the trade, and whether the answer to its question is lost.
    Closes(i64, bool),
    /// The engine stops and starts again, and the account comes back from its records.
    Restarts,
}

/// A price in cents. The one below zero cannot be booked.
fn price() -> impl Strategy<Value = i64> {
    prop_oneof![9 => 0..=300_i64, 1 => Just(-1_i64)]
}

fn act() -> impl Strategy<Value = Act> {
    let word = prop_oneof![
        4 => Just(Word::Right),
        1 => prop_oneof![-3..=-1_i64, 1..=3_i64].prop_map(Word::Wrong),
        1 => Just(Word::Old),
        2 => Just(Word::LeftOut),
    ];
    prop_oneof![
        4 => (1..=2_u32, 1..=4_i64, price(), 0..=20_i64)
            .prop_map(|(number, qty, cents, at)| Act::Fills(number, qty, cents, at)),
        4 => (any::<Index>(), 0..=5_i64, price())
            .prop_map(|(which, qty, cents)| Act::Corrects(which, qty, cents)),
        3 => (any::<Index>(), 0..=99_i128).prop_map(|(which, fee)| Act::Pays(which, fee)),
        2 => (1..=2_u32).prop_map(Act::Ends),
        7 => (word, any::<Index>()).prop_map(|(word, which)| Act::Answers(word, which)),
        1 => any::<Index>().prop_map(Act::Loses),
        2 => any::<Index>().prop_map(Act::Repeats),
        2 => Just(Act::Compares),
        1 => Just(Act::Streams),
        1 => Just(Act::Connects(ConnectionChange::Lost)),
        2 => Just(Act::Connects(ConnectionChange::SignedIn)),
        1 => (0..=3_600_i64).prop_map(Act::Waits),
        1 => proptest::option::of(0..=300_i64).prop_map(Act::Expires),
        2 => (0..=300_i64, any::<bool>()).prop_map(|(cents, loses)| Act::Closes(cents, loses)),
        2 => Just(Act::Restarts),
    ]
}

fn acts() -> impl Strategy<Value = Vec<Act>> {
    proptest::collection::vec(act(), 0..=24)
}

/// A trade that has bought something, the trades that continue it, and what the test itself knows
/// of the venue.
struct Walk {
    cycle: Cycle,
    facts: Vec<Fact>,
    /// How many contracts each outcome of the expiry ended, and at how much above the strike they
    /// became shares.
    outcomes: Vec<(i64, Option<i64>)>,
    /// The trades of the shares.
    stock: Vec<TradeId>,
    /// Whether order 1 and order 2 have ended.
    ended: [bool; 2],
    step: u32,
    /// The last step in which a quantity changed, an order ended or the connection did.
    changed: u32,
    /// The last step in which a quantity changed, and the last one in which the connection did.
    moved: u32,
    connected: u32,
    is_lost: bool,
    /// Whether the broker has said that nothing is held, since the last change of a quantity and of
    /// the connection.
    is_known_flat: bool,
    /// The first of the answers in a row since then that left the contract out.
    left_out: Option<u32>,
    /// What each trade that has ended keeps of each execution.
    kept: BTreeMap<TradeId, Vec<i64>>,
    /// The number of the last question, and those that have no answer yet.
    last: QuestionNo,
    asked: Vec<Question>,
    /// The answers that can come once more, or late.
    told: Vec<(Question, Option<i64>)>,
    /// The step that asked for the newest answer that says how much is held.
    known: Option<u32>,
    states: BTreeMap<TradeId, String>,
    cash: BTreeMap<TradeId, i128>,
    /// What each trade booked for shares that its contracts became.
    shares: BTreeMap<TradeId, i128>,
    receipts: BTreeMap<TradeId, Vec<ReceiptIssued>>,
}

impl Walk {
    fn new(has_table: bool) -> Self {
        let mut cycle = Cycle::working(1_000);
        cycle.desk.fees = has_table.then(fee_table);
        cycle.desk.reads_back = false;
        // Not the owner's own order: that one would be placed again after a restart.
        cycle.sells(OrderPurpose::Exit(OrderMark::HardStop), 1_000);
        let mut walk = Self {
            states: BTreeMap::from([(cycle.trades[0], "ENTRY_WORKING".to_owned())]),
            cycle,
            facts: Vec::new(),
            outcomes: Vec::new(),
            stock: Vec::new(),
            ended: [false; 2],
            step: 0,
            changed: 0,
            moved: 0,
            connected: 0,
            is_lost: false,
            is_known_flat: false,
            left_out: None,
            kept: BTreeMap::new(),
            last: QuestionNo::default(),
            asked: Vec::new(),
            told: Vec::new(),
            known: None,
            cash: BTreeMap::new(),
            shares: BTreeMap::new(),
            receipts: BTreeMap::new(),
        };
        walk.fills(1, 2, 100, 0);
        walk
    }

    fn held(&self) -> i64 {
        let traded: i64 = self.facts.iter().map(Fact::signed).sum();
        traded - self.outcomes.iter().map(|(qty, _)| qty).sum::<i64>()
    }

    /// The next step changes what is held.
    fn moves(&mut self) {
        self.moved = self.step + 1;
        self.forgets();
    }

    /// What the broker has said until now is not fresh any more.
    fn forgets(&mut self) {
        self.changed = self.step + 1;
        self.left_out = None;
        self.is_known_flat = false;
    }

    const fn is_expired(&self) -> bool {
        self.cycle.desk.now >= CLOSE
    }

    fn acts(&mut self, act: Act) {
        match act {
            Act::Fills(number, qty, cents, at) => self.fills(number, qty, cents, at),
            Act::Corrects(which, qty, cents) => {
                self.corrects(which.index(self.facts.len()), qty, cents);
            }
            Act::Pays(which, fee) => self.pays(which.index(self.facts.len()), fee),
            Act::Ends(number) => self.ends(number),
            Act::Answers(word, which) => {
                let question = self.takes_question(which);
                self.answers(question, &word);
            }
            Act::Loses(which) => {
                if let Some(question) = self.takes_question(which) {
                    self.told.push((question, Some(question.held)));
                }
            }
            Act::Repeats(which) => {
                if !self.told.is_empty() {
                    let (question, qty) = self.told[which.index(self.told.len())];
                    self.tells(question, qty);
                }
            }
            Act::Compares => self.compares(),
            Act::Streams => {
                let held = self.held();
                self.hears(positions(ReportSource::Stream, &[(CONTRACT, held)]));
            }
            Act::Connects(change) => self.connects(change),
            Act::Waits(seconds) => {
                self.cycle.desk.now += seconds * SECOND;
                self.hears(What::Tick);
            }
            Act::Expires(above) => self.expires(above),
            Act::Closes(cents, loses) => self.closes(cents, loses),
            Act::Restarts => self.restarts(),
        }
    }

    fn takes_question(&mut self, which: Index) -> Option<Question> {
        let open = self.asked.len();
        (open > 0).then(|| self.asked.remove(which.index(open)))
    }

    /// What the broker has said is lost, and so are the questions. The venue is signed in again,
    /// and the numbers begin anew.
    fn restarts(&mut self) {
        self.asked.clear();
        self.told.clear();
        self.last = QuestionNo::default();
        self.is_lost = false;
        self.forgets();
        self.step += 1;
        let step = self.cycle.desk.restart();
        self.takes(&step, false);
    }

    /// No answer to a question that left before counts any more, should one still come.
    fn connects(&mut self, change: ConnectionChange) {
        let open = self.asked.drain(..);
        self.told.extend(open.map(|it| (it, Some(it.held))));
        self.is_lost = change == ConnectionChange::Lost;
        self.connected = self.step + 1;
        self.forgets();
        let venue = VenueId::Ibkr;
        self.hears(heard(VenueReport::Connection { venue, change }));
    }

    fn fills(&mut self, number: u32, qty: i64, cents: i64, at: i64) {
        let fact = Fact {
            number,
            seq: 1,
            qty,
            cents,
            at,
            fee: None,
        };
        let report = fact.report(self.facts.len());
        self.facts.push(fact);
        self.moves();
        self.hears(report);
    }

    fn corrects(&mut self, at: usize, qty: i64, cents: i64) {
        let known = &mut self.facts[at];
        let has_moved = known.qty != qty;
        (known.seq, known.qty, known.cents) = (known.seq + 1, qty, cents);
        let report = known.report(at);
        if has_moved {
            self.moves();
        }
        self.hears(report);
    }

    fn pays(&mut self, at: usize, fee: i128) {
        self.facts[at].fee = Some(fee);
        let paid = self.facts[at].paid(at);
        self.hears(paid.unwrap());
    }

    fn ends(&mut self, number: u32) {
        let ended = &mut self.ended[number as usize - 1];
        if !std::mem::replace(ended, true) {
            self.changed = self.step + 1;
        }
        let own = self.facts.iter().filter(|it| it.number == number);
        self.hears(ends(number, own.map(|it| it.qty).sum()));
    }

    fn compares(&mut self) {
        let exposure = exposure();
        self.step += 1;
        let step = self.cycle.desk.in_a_turn(|account, turn| {
            account.trades.ask_positions(&exposure);
            account.follow(turn)
        });
        self.takes(&step, false);
    }

    fn answers(&mut self, question: Option<Question>, word: &Word) {
        let held = self.held();
        let qty = match word {
            Word::Right => Some(held),
            Word::Wrong(by) => Some(held + by),
            Word::Old => Some(question.map_or(held, |it| it.held)),
            Word::LeftOut => None,
        };
        match question {
            Some(question) => {
                self.told.push((question, qty));
                self.tells(question, qty);
            }
            // The number of a question that nobody has asked.
            None => self.hears(answer(QuestionNo(u64::MAX), qty)),
        }
    }

    /// The answer to a question comes, in time, late or once more. It says something when the
    /// question left after the last execution and over this connection, and when none has said how
    /// much is held whose question was the same or a later one.
    fn tells(&mut self, question: Question, qty: Option<i64>) {
        let Question { no, step, .. } = question;
        let held = self.held();
        let mut is_zero = false;
        let is_fresh = step >= self.moved.max(self.connected);
        if is_fresh && self.known.is_none_or(|known| step > known) {
            // Left out twice in a row it is a zero too, when the second was asked for after the
            // first had come.
            self.left_out = match qty {
                None => self.left_out.or(Some(self.step + 1)),
                Some(_) => None,
            };
            let is_second = self.left_out.is_some_and(|came| step >= came);
            is_zero = qty == Some(0) || is_second;
            if qty.is_some() || is_second {
                self.known = Some(step);
            }
            let is_other = qty.is_some_and(|qty| qty != 0);
            self.is_known_flat = held == 0 && (is_zero || self.is_known_flat && !is_other);
        }
        let is_flat = held == 0 && is_zero && step >= self.changed;
        self.reads(answer(no, qty), is_flat && self.ended == [true; 2]);
    }

    fn expires(&mut self, above: Option<i64>) {
        self.cycle.desk.now = self.cycle.desk.now.max(CLOSE);
        self.hears(What::Tick);
        let held = self.held();
        if held == 0 {
            return;
        }
        let shares = |above: i64| Delivery {
            cash: usd(-i128::from(held * STRIKE * 100)),
            settlement_px: Some(px(STRIKE * 100 + above)),
        };
        let outcome = match above {
            None => ExpiryOutcome::Worthless,
            Some(above) if held > 0 => ExpiryOutcome::Exercised(shares(above)),
            Some(above) => ExpiryOutcome::Assigned(shares(above)),
        };
        let id = format!("X{}", self.outcomes.len());
        let report = end(CONTRACT, &id, held, outcome);
        self.outcomes.push((held, above));
        self.moves();
        self.hears(heard(VenueReport::Expiry(report)));
        self.hears(charged(fees(&id, 1, 0, None)));
    }

    /// How many contracts of an execution are the trade's. One that has ended keeps what it had,
    /// and the rest is for the one that goes on.
    fn share(&self, trade_id: &TradeId, at: usize) -> i64 {
        let of = |kept: &Vec<i64>| kept.get(at).copied().unwrap_or(0);
        let kept = self.kept.get(trade_id).map(of);
        kept.unwrap_or_else(|| self.facts[at].signed() - self.kept.values().map(of).sum::<i64>())
    }

    /// Whether all that a trade has of the executions has a price that can be booked.
    fn is_priced(&self, trade_id: &TradeId) -> bool {
        let mut facts = self.facts.iter().enumerate();
        facts.all(|(at, fact)| fact.cents >= 0 || self.share(trade_id, at) == 0)
    }

    /// Lets the venue correct every price that cannot be booked, buys one more, sells all, and lets
    /// the venue say what is missing. After the close nobody can sell. When its answer is lost,
    /// the next question does.
    fn closes(&mut self, cents: i64, loses: bool) {
        if self.is_lost {
            self.connects(ConnectionChange::SignedIn);
        }
        for at in 0..self.facts.len() {
            // One that was taken back needs a price too when a closed trade keeps it: the trade
            // that continues that one gives it back at the corrected price.
            if self.facts[at].cents < 0 {
                self.corrects(at, self.facts[at].qty, cents);
            }
        }
        self.fills(1, 1, cents, 20);
        match self.held() {
            0 => {}
            _ if self.is_expired() => self.expires(Some(cents)),
            held if held > 0 => self.fills(2, held, cents, 20),
            held => self.fills(1, -held, cents, 20),
        }
        self.ends(1);
        self.ends(2);
        for at in 0..self.facts.len() {
            if self.facts[at].fee.is_none() {
                self.pays(at, 65);
            }
        }
        if loses {
            self.asked.clear();
            self.compares();
        }
        while let Some(question) = self.asked.pop() {
            self.answers(Some(question), &Word::Right);
        }
        let mut newest = self.cycle.trades.iter().rev();
        let newest = newest.find(|it| !self.stock.contains(it)).unwrap();
        assert_eq!(self.states[newest], "CLOSED_FINAL");
    }

    fn hears(&mut self, what: What) {
        self.reads(what, false);
    }

    fn reads(&mut self, what: What, is_barrier: bool) {
        self.step += 1;
        let step = self.cycle.desk.step(what);
        self.takes(&step, is_barrier);
    }

    /// Holds what the records of a step say against 08 §Trade cycle and §Receipt. `is_barrier` when
    /// its input is the word that a flat trade waits for.
    fn takes(&mut self, step: &Step, is_barrier: bool) {
        self.cycle.reads(step);
        assert_eq!(step.refused, None);
        let held = self.held();
        for query in &self.cycle.desk.open {
            if let VenueQuery::Positions { no, .. } = *query
                && no > self.last
            {
                self.last = no;
                let step = self.step;
                self.asked.push(Question { no, step, held });
            }
        }
        // Nobody can answer while there is no connection.
        assert!(!self.is_lost || self.asked.is_empty());
        let (mut last_receipts, mut over) = (Vec::new(), Vec::new());
        for record in &step.records {
            match &record.event {
                Event::TradePlanned(planned) => {
                    if planned.source == TradeSource::External {
                        self.stock.push(planned.trade_id);
                    } else {
                        let before = self.states[&planned.continuation_of.unwrap()].as_str();
                        assert_eq!(before, "CLOSED_FINAL");
                    }
                    self.states.insert(planned.trade_id, "PLANNED".to_owned());
                }
                Event::TradeStateChanged(changed) => {
                    let state = changed.state.to_string();
                    let from = self.states.insert(changed.trade_id, state.clone());
                    goes(&from.unwrap(), &state);
                    assert!(state != "FLAT_PENDING_FINAL" || is_barrier);
                    assert!(state != "EXPIRY_PENDING_SETTLEMENT" || self.is_expired());
                    if state == "CLOSED_FINAL" {
                        assert!(self.is_known_flat);
                        let facts = 0..self.facts.len();
                        let kept = facts.map(|at| self.share(&changed.trade_id, at));
                        self.kept.insert(changed.trade_id, kept.collect());
                        over.push(changed.trade_id);
                    }
                }
                Event::LedgerEntryPosted(entry) => {
                    for line in &entry.lines {
                        let amount = match line.amount {
                            Posting::Debit(amount) => amount.micros(),
                            Posting::Credit(amount) => -amount.micros(),
                        };
                        let stock = Holding::DeliveredStock(UnderlyingId::Spy);
                        let sums = match &line.account {
                            LedgerAccount::Cash => &mut self.cash,
                            LedgerAccount::Position(it) if *it == stock => &mut self.shares,
                            _ => continue,
                        };
                        *sums.entry(entry.trade_id.unwrap()).or_default() += amount;
                    }
                }
                Event::ReceiptIssued(receipt) => {
                    let result = self.result(&receipt.trade_id);
                    let has_prices = self.is_priced(&receipt.trade_id);
                    let known = self.receipts.entry(receipt.trade_id).or_default();
                    follows(known.last(), receipt);
                    let is_void = receipt.status == ReceiptStatus::Void;
                    assert!(is_void || receipt.figures.net.micros() == result);
                    // It names no amount while the money of an execution is missing.
                    assert!(is_void || has_prices);
                    if receipt.status == ReceiptStatus::Final {
                        last_receipts.push(receipt.trade_id);
                    }
                    known.push(receipt.clone());
                }
                _ => {}
            }
        }
        // The final receipt and the end of the trade are one step (L-07).
        assert_eq!(last_receipts, over);
        self.answers_for_orders(step);
    }

    /// The venue answers every question about an order. One that has ended is over all the same
    /// after a late execution (T-FSM-312) or a correction (T-FSM-362).
    fn answers_for_orders(&mut self, step: &Step) {
        let asked = step.queries.iter().filter_map(|query| match query {
            VenueQuery::Order { order, .. } => Some(order.order_id),
            _ => None,
        });
        let back = step
            .records
            .iter()
            .filter_map(|record| match &record.event {
                Event::OrderCancelRequested(it) if it.cause == CancelCause::CameBack => {
                    Some(it.order_id)
                }
                _ => None,
            });
        for order_id in asked.chain(back) {
            let mut orders = self.cycle.orders.iter();
            let at = orders.position(|it| *it == order_id).unwrap();
            let own = self.facts.iter().filter(|it| it.number as usize == at + 1);
            let filled = own.map(|it| it.qty).sum();
            let status = if self.ended[at] {
                self.changed = self.step + 1;
                ReportedStatus::Cancelled
            } else {
                ReportedStatus::Working
            };
            self.hears(answered(order_id, status, filled));
        }
    }

    /// The fees by the last word on each execution, in millionths of a dollar.
    fn fees(&self) -> i128 {
        self.facts.iter().filter_map(|it| it.fee).sum::<i128>() * 10_000
    }

    /// What a trade that holds nothing any more came to: its cash, and what it gave for shares.
    fn result(&self, trade_id: &TradeId) -> i128 {
        let booked = |sums: &BTreeMap<_, _>| sums.get(trade_id).copied().unwrap_or(0);
        booked(&self.cash) + booked(&self.shares)
    }

    /// What the delivered shares cost, in millionths of a dollar.
    fn delivered(&self) -> i128 {
        let cost = |(qty, above): &(i64, Option<i64>)| above.map(|it| qty * (STRIKE * 100 + it));
        i128::from(self.outcomes.iter().filter_map(cost).sum::<i64>()) * 1_000_000
    }

    /// The cash by the last word on each execution and by each outcome.
    fn paid(&self) -> i128 {
        let prices = self.facts.iter().map(|it| it.signed() * it.cents);
        let shares = self.outcomes.iter().filter(|(_, above)| above.is_some());
        let strikes = shares.map(|(qty, _)| qty * STRIKE * 100);
        let cents = prices.sum::<i64>() + strikes.sum::<i64>();
        -i128::from(cents) * 1_000_000 - self.fees()
    }

    /// What each account has to come to as soon as nothing of the contract is held.
    fn balances(&self) -> BTreeMap<String, i128> {
        let (cash, fees, shares) = (self.paid(), self.fees(), self.delivered());
        let balances = [
            ("CASH", cash),
            ("FEES:COMMISSION", fees),
            ("POS:STK:SPY", shares),
            ("PNL:REALIZED", -(cash + fees + shares)),
        ];
        let moved = balances.into_iter().filter(|(_, balance)| *balance != 0);
        moved
            .map(|(name, balance)| (name.to_owned(), balance))
            .collect()
    }
}

/// The rows of 08 §Trade cycle from the first fill on. No row leads out of CLOSED_FINAL, and none
/// from a trade with a fill to ABANDONED (T-FSM-021).
fn goes(from: &str, to: &str) {
    let may = match from {
        "PLANNED" | "ENTRY_WORKING" => &["OPEN"][..],
        "OPEN" => &[
            "EXITING",
            "FLAT_ENTRY_WORKING",
            "FLAT_PENDING_FINAL",
            "EXPIRY_PENDING_SETTLEMENT",
        ],
        "EXITING" => &[
            "FLAT_ENTRY_WORKING",
            "FLAT_PENDING_FINAL",
            "EXPIRY_PENDING_SETTLEMENT",
        ],
        "EXPIRY_PENDING_SETTLEMENT" => &["FLAT_PENDING_FINAL"],
        "FLAT_ENTRY_WORKING" => &["OPEN", "FLAT_PENDING_FINAL"],
        "FLAT_PENDING_FINAL" => &["OPEN", "CLOSED_FINAL"],
        _ => &[],
    };
    assert!(may.contains(&to), "from {from} to {to}");
}

/// The rows of 08 §Receipt.
fn follows(last: Option<&ReceiptIssued>, next: &ReceiptIssued) {
    let figures = &next.figures;
    let net = figures.gross.micros() - figures.fees.micros();
    assert_eq!(figures.net.micros(), net);
    let is_void = |it: &ReceiptIssued| it.status == ReceiptStatus::Void;
    let Some(last) = last.filter(|last| !is_void(last)) else {
        assert_eq!(next.status, ReceiptStatus::Provisional);
        return;
    };
    assert_eq!(next.receipt_id, last.receipt_id);
    let expected = last.revision().revision + 1;
    assert_eq!(next.revision().revision, expected);
    match (&last.status, &next.status) {
        (ReceiptStatus::Provisional, ReceiptStatus::Final) => {}
        (ReceiptStatus::Provisional, ReceiptStatus::Void) => {
            assert_eq!(next.figures, last.figures);
        }
        (
            ReceiptStatus::Final | ReceiptStatus::Revised { .. },
            ReceiptStatus::Revised { before, .. },
        ) => {
            assert_eq!(**before, last.figures);
            assert_ne!(next.figures, last.figures);
        }
        (last, next) => panic!("{next:?} after {last:?}"),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4_000))]

    /// Only the rows of the table, no receipt before the barrier holds, and one final receipt for
    /// each trade that ends (T-FSM-009, T-FSM-017, T-ACC-006, T-ACC-011).
    #[test]
    fn t_l_007_a_trade_closes_in_one_way_only(has_table: bool, acts in acts()) {
        let mut walk = Walk::new(has_table);
        for act in acts {
            walk.acts(act);
        }
    }

    /// REQ-ACC-012: corrections before and after the end, late executions, and trades that continue
    /// one another, and what is left at the expiry. Together they come to what the last word on
    /// each execution makes: the cash after every step, and every account when nothing is held.
    #[test]
    fn t_acc_012_the_trades_together_come_to_the_right_numbers(
        has_table: bool,
        acts in acts(),
        cents in 0..=300_i64,
    ) {
        let mut walk = Walk::new(has_table);
        for act in acts {
            walk.acts(act);
            // With a table there can be an estimate in it.
            let has_prices = walk.facts.iter().all(|it| it.cents >= 0);
            if !has_table && has_prices {
                prop_assert_eq!(walk.cash.values().sum::<i128>(), walk.paid());
            }
        }
        walk.acts(Act::Closes(cents, false));
        prop_assert_eq!(&walk.cycle.books.balances, &walk.balances());
        // Each receipt has the cash of its trade, and a trade without one has moved nothing.
        let of_shares = |trade_id: &TradeId| walk.stock.contains(trade_id);
        for (trade_id, state) in walk.states.iter().filter(|(it, _)| !of_shares(it)) {
            let last = walk.receipts.get(trade_id).and_then(|it| it.last());
            prop_assert_eq!(state.as_str(), "CLOSED_FINAL");
            prop_assert_eq!(last.unwrap().figures.net.micros(), walk.result(trade_id));
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    /// 08 §Boot recovery: wherever the engine stops, the records tell the account that wrote them.
    #[test]
    fn the_records_tell_the_trades_after_every_step(has_table: bool, acts in acts()) {
        let mut walk = Walk::new(has_table);
        walk.cycle.desk.reads_back = true;
        for act in acts {
            walk.acts(act);
        }
    }
}
