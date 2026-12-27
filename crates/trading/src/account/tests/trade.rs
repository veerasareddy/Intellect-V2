//! The trade cycle through the one entry of the account (08 §Trade cycle): a test for each row.

use super::at_risk::agrees_with_the_receipt;
use super::create::of_a_strategy;
use super::ledger::{
    Books, SECOND, cents, charged, fees, heard_of, is_correction, of, posted_in, told_of,
};
use super::receipt::fee_table;
use super::*;
use intellect_core::enums::{Shield, Structure, WealthPlan};
use intellect_core::event::{ExecutionCorrected, LedgerEntryPosted, ReceiptIssued, TradePlanned};
use intellect_core::id::ReceiptId;
use intellect_core::num::Pct;
use intellect_core::trading_types::{
    PositionReport, ReceiptFigures, ReceiptReturn, ReceiptStatus, TradeSource, TradeState,
};

pub(super) const NOTHING: [&str; 0] = [];
/// In seconds, from the start of a test.
const ALMOST_TO_THE_CLOSE: i64 = 3 * 3_600;

/// An account, and what its records say about its trades in short. The first trade is `T1`.
pub(super) struct Cycle {
    pub(super) desk: Desk,
    pub(super) trades: Vec<TradeId>,
    /// As they are created: the first one is number 1.
    pub(super) orders: Vec<OrderId>,
    pub(super) planned: Vec<TradePlanned>,
    receipts: Vec<ReceiptId>,
    /// Every revision of every receipt.
    pub(super) issued: Vec<ReceiptIssued>,
    pub(super) books: Books,
    /// What the last step has posted.
    entries: Vec<LedgerEntryPosted>,
}

/// The place of an id among those that were seen, from 1 on.
fn place<T: PartialEq>(known: &mut Vec<T>, id: T) -> usize {
    let at = known.iter().position(|it| *it == id);
    at.unwrap_or_else(|| {
        known.push(id);
        known.len() - 1
    }) + 1
}

impl Cycle {
    pub(super) fn new() -> Self {
        Self {
            desk: Desk::new(),
            trades: Vec::new(),
            orders: Vec::new(),
            planned: Vec::new(),
            receipts: Vec::new(),
            issued: Vec::new(),
            books: Books::default(),
            entries: Vec::new(),
        }
    }

    /// With an entry of so many contracts that works. It is order number 1.
    pub(super) fn working(qty: u32) -> Self {
        let mut cycle = Self::new();
        cycle.enters(qty);
        cycle
    }

    /// With so many contracts bought at 4.00 by an entry that has ended.
    pub(super) fn holding(qty: u32) -> Self {
        let mut cycle = Self::working(qty);
        let bought = cycle.fills(1, "B1", qty.into(), 400, 1);
        assert_eq!(bought, ["B1.1 T1", "T1 OPEN"]);
        cycle
    }

    /// With all of it sold at 4.20 by an exit, which is order number 2. The broker is asked and has
    /// not answered yet.
    pub(super) fn sold(qty: u32) -> Self {
        let mut cycle = Self::holding(qty);
        assert_eq!(cycle.exits(qty), ["T1 EXITING"]);
        let sold = cycle.fills(2, "S1", -i64::from(qty), 420, 2);
        assert_eq!(sold, ["S1.1 T1", "asks"]);
        cycle
    }

    /// Flat, with the broker's word for it, and without its fees.
    pub(super) fn flat(qty: u32) -> Self {
        let mut cycle = Self::sold(qty);
        let flat = cycle.does(holds(0));
        assert_eq!(flat.len(), 2, "{flat:?}");
        assert_eq!(flat[0], "T1 FLAT_PENDING_FINAL");
        cycle
    }

    /// With its fees of one dollar for each of the two executions, and its final receipt.
    pub(super) fn closed(qty: u32) -> Self {
        let mut cycle = Self::flat(qty);
        assert_eq!(cycle.pays("B1", 100), NOTHING);
        assert_eq!(cycle.pays("S1", 100)[1], "T1 CLOSED_FINAL");
        cycle
    }

    /// Another entry, which leaves at once. The orders are numbered as they are created.
    pub(super) fn enters(&mut self, qty: u32) -> OrderId {
        self.enters_with(intent(qty))
    }

    pub(super) fn enters_with(&mut self, intent: Intent) -> OrderId {
        let expires_at = TsNs(START + self.desk.now + APPROVED_FOR);
        let approved = Intent {
            expires_at,
            ..intent
        };
        let step = self.desk.step(entry(approved));
        self.reads(&step);
        let (order_id, record) = created(&step);
        self.does(What::Release(record));
        order_id
    }

    /// Another trade buys so much of `ANOTHER`, with the order of this number.
    fn buys_another(&mut self, number: u32, qty: u32) -> Vec<String> {
        let mut approved = intent(qty);
        if let Entry::Manual { ticket, .. } = &mut approved.entry {
            ticket.contract = ANOTHER.parse().unwrap();
        }
        self.enters_with(approved);
        self.does(heard_of(ExecutionReport {
            contract: in_contract(ANOTHER),
            ..fill(number, "B2", qty.into(), 400, 3)
        }))
    }

    /// A sell of the newest trade that leaves at once, whatever room there is, and what the trade
    /// makes of it.
    pub(super) fn sells(&mut self, purpose: OrderPurpose, qty: u32) -> Vec<String> {
        let trade_id = *self.trades.last().unwrap();
        let step = self.desk.sell_of(trade_id, purpose, qty);
        self.reads(&step);
        let step = self.desk.slips_out(created(&step).1);
        self.reads(&step)
    }

    /// The venue answers that the order has ended, with so many filled.
    pub(super) fn has_ended(&mut self, number: usize, filled: i64) -> Vec<String> {
        let order_id = self.orders[number - 1];
        self.does(answered(order_id, ReportedStatus::Cancelled, filled))
    }

    /// It has filled for more than it was for, and the venue answers that this was all
    /// (T-FSM-369).
    pub(super) fn is_whole(&mut self, number: usize, filled: i64) -> Vec<String> {
        let order_id = self.orders[number - 1];
        self.does(answered(order_id, ReportedStatus::Filled, filled))
    }

    pub(super) fn exits(&mut self, qty: u32) -> Vec<String> {
        self.sells(OrderPurpose::Exit(OrderMark::OwnerLimitExit), qty)
    }

    pub(super) fn protects(&mut self, qty: u32) -> Vec<String> {
        self.sells(OrderPurpose::Protect(OrderMark::FillProtection), qty)
    }

    /// The order fills: plus is bought, minus is sold.
    pub(super) fn fills(
        &mut self,
        number: u32,
        id: &str,
        qty: i64,
        cents: i64,
        at: i64,
    ) -> Vec<String> {
        self.does(heard_of(fill(number, id, qty, cents, at)))
    }

    /// The venue corrects an execution for the `seq - 1`th time.
    pub(super) fn corrects(&mut self, seq: u32, report: ExecutionReport) -> Vec<String> {
        self.does(heard_of(is_correction(seq, report)))
    }

    /// What the last step has posted.
    pub(super) fn posts(&self) -> Vec<String> {
        let entries = self.entries.iter();
        entries
            .map(|it| posted_in(self.desk.contract, it))
            .collect()
    }

    /// The venue reports the fees of an execution, in cents.
    pub(super) fn pays(&mut self, id: &str, commission: i128) -> Vec<String> {
        self.does(charged(fees(id, 1, commission, None)))
    }

    pub(super) fn does(&mut self, what: What) -> Vec<String> {
        let step = self.desk.step(what);
        self.reads(&step)
    }

    pub(super) fn waits(&mut self, seconds: i64) -> Vec<String> {
        let step = self.desk.wait(seconds * SECOND);
        self.reads(&step)
    }

    /// The records of a step that are about a trade, and whether the broker is asked what it holds.
    pub(super) fn reads(&mut self, step: &Step) -> Vec<String> {
        self.books.read(step);
        self.entries.clear();
        let records = step.records.iter();
        let mut said: Vec<_> = records.filter_map(|record| self.read(record)).collect();
        let asks = |query: &&VenueQuery| matches!(query, VenueQuery::Positions { .. });
        said.extend(step.queries.iter().filter(asks).map(|_| "asks".to_owned()));
        said
    }

    fn read(&mut self, record: &Record) -> Option<String> {
        let mut name = |id| format!("T{}", place(&mut self.trades, id));
        let correlation = record.correlation_id;
        let is_of = |id: TradeId| assert_eq!(correlation, Some(id.into()), "{record:?}");
        Some(match &record.event {
            Event::TradePlanned(planned) => {
                is_of(planned.trade_id);
                let before = planned.continuation_of.map(&mut name);
                let before = before.map(|before| format!(" after {before}"));
                let trade = name(planned.trade_id);
                self.planned.push(planned.clone());
                format!("{trade} PLANNED{}", before.unwrap_or_default())
            }
            Event::TradeStateChanged(changed) => {
                is_of(changed.trade_id);
                let why = match &changed.state {
                    TradeState::Abandoned(Some(reason)) => format!(" {}", reason.code),
                    _ => String::new(),
                };
                format!("{} {}{why}", name(changed.trade_id), changed.state)
            }
            Event::ExecutionConfirmed(now)
            | Event::ExecutionCorrected(ExecutionCorrected { now, .. }) => {
                let key = match &now.fact {
                    BrokerFact::Fill { execution, .. } | BrokerFact::Unmatched(execution) => {
                        &execution.key
                    }
                    BrokerFact::Expiry { report, .. } => &report.key,
                };
                let whose = now.trade_id.map(|id| {
                    is_of(id);
                    name(id)
                });
                let whose = whose.unwrap_or_else(|| "nobody".to_owned());
                format!("{}.{} {whose}", key.native_exec_id(), key.correction_seq())
            }
            Event::LedgerEntryPosted(entry) => {
                is_of(entry.trade_id.unwrap());
                self.entries.push(entry.clone());
                return None;
            }
            Event::ReceiptIssued(receipt) => {
                is_of(receipt.trade_id);
                agrees_with_the_receipt(&self.desk, receipt);
                self.issued.push(receipt.clone());
                let figures = &receipt.figures;
                let was = match &receipt.status {
                    ReceiptStatus::Revised { before, .. } => {
                        format!(", was {}", dollars(before.net))
                    }
                    _ => String::new(),
                };
                format!(
                    "R{}.{} {} {} {} - {} = {}{was}",
                    place(&mut self.receipts, receipt.receipt_id),
                    receipt.revision().revision,
                    name(receipt.trade_id),
                    receipt.status,
                    dollars(figures.gross),
                    dollars(figures.fees),
                    dollars(figures.net),
                )
            }
            Event::ReconcileMismatch(differs) => {
                let broker = differs.broker_qty.map(|qty| qty.to_string());
                let broker = broker.unwrap_or_else(|| "nothing".to_owned());
                let (ledger, all) = (differs.ledger_qty, differs.allocated_qty);
                // A sale of nobody is in no trade.
                let of_all = if ledger == all {
                    format!("ledger {ledger}")
                } else {
                    format!("{ledger} of {all}")
                };
                format!("broker says {broker}, {of_all}")
            }
            Event::ReconcileResolved(_) => "broker agrees".to_owned(),
            Event::OrderCancelRequested(request) => format!("cancel {}", request.cause),
            Event::OrderCreated(created) => {
                self.orders.push(created.order_id);
                return None;
            }
            _ => return None,
        })
    }
}

/// Without the zeros at its end.
fn dollars(money: Money) -> String {
    let text = money.amount_text();
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// An execution of the order with this number: plus is bought, minus is sold.
pub(super) fn fill(number: u32, id: &str, qty: i64, cents: i64, at: i64) -> ExecutionReport {
    ExecutionReport {
        ids: numbered(&number.to_string()),
        side: if qty < 0 { Side::Sell } else { Side::Buy },
        ..of(1, id, qty.abs(), cents, at)
    }
}

pub(super) fn in_contract(contract: &str) -> ReportedContract {
    ReportedContract {
        native: "756733".to_owned(),
        holding: Some(Holding::Contract(contract.parse().unwrap())),
    }
}

/// One that the mapping does not know.
pub(super) fn unknown_contract() -> ReportedContract {
    ReportedContract {
        native: "1".to_owned(),
        holding: None,
    }
}

/// The broker says how much it holds of some contracts.
pub(super) fn positions(source: ReportSource, positions: &[(&str, i64)]) -> What {
    positions_of(ACCOUNT, source, positions)
}

pub(super) fn positions_of(account: &str, source: ReportSource, positions: &[(&str, i64)]) -> What {
    let one = |(contract, qty): &(&str, i64)| PositionReport {
        contract: in_contract(contract),
        qty: Qty::new(*qty),
        avg_cost: None,
    };
    heard(VenueReport::Positions {
        answer_to: answer_to(source),
        account: account.parse().unwrap(),
        positions: positions.iter().map(one).collect(),
    })
}

/// It answers how much of `CONTRACT` it holds.
pub(super) fn holds(qty: i64) -> What {
    positions(ReportSource::Query, &[(CONTRACT, qty)])
}

const ANOTHER: &str = "SPY:SPY:20261112:595:C";
pub(super) const ANOTHER_ACCOUNT: &str = "ibkr:paper:DU7654321";

/// Its answer leaves `CONTRACT` out.
pub(super) fn leaves_out() -> What {
    positions(ReportSource::Query, &[(ANOTHER, 0)])
}

/// The answer to the question `no`: how much of `CONTRACT` it holds, or `None` where it leaves
/// that out.
pub(super) fn answer(no: QuestionNo, qty: Option<i64>) -> What {
    let mut what = qty.map_or_else(leaves_out, holds);
    if let What::Report(report) = &mut what
        && let VenueReport::Positions { answer_to, .. } = &mut **report
    {
        *answer_to = Some(no);
    }
    what
}

pub(super) fn exposure() -> ExposureKey {
    ExposureKey {
        account: ACCOUNT.parse().unwrap(),
        holding: Holding::Contract(CONTRACT.parse().unwrap()),
    }
}

/// The venue says how an order stands, and how much of it has filled.
fn stands(number: u32, status: ReportedStatus, filled: i64) -> What {
    let some = OrderId::draw(&mut SeededIds::new(9), TsNs(START)).unwrap();
    told_of(OrderReport {
        order_id: None,
        ids: numbered(&number.to_string()),
        ..report(some, status, filled)
    })
}

pub(super) fn ends(number: u32, filled: i64) -> What {
    stands(number, ReportedStatus::Cancelled, filled)
}

fn rejected() -> ReportedStatus {
    ReportedStatus::Rejected {
        class: RejectClass::Permanent,
        reason: reason(),
    }
}

fn trade_of(step: &Step) -> TradeId {
    let id = step.records[0].correlation_id.unwrap();
    TradeId::from_bytes(*id.as_bytes()).unwrap()
}

/// The policy of `of_a_strategy`.
fn of_the_engine() -> Management {
    Management::SystemManaged {
        shield: Shield::Rapid,
        target_pct: Some(Pct::from_micros(250_000)),
    }
}

/// 07: the trade stands in the journal before its order, and both come in one step.
#[test]
fn t_fsm_006_an_approved_intent_plans_its_trade() {
    let mut manual = intent(10);
    let vix = px(1_725);
    let Entry::Manual {
        decision_id,
        config,
        ticket,
    } = &mut manual.entry
    else {
        panic!("{manual:?}");
    };
    ticket.market.vix = Some(vix);
    ticket.wealth_plan = Some(WealthPlan::Wm235k);
    let by_the_owner = TradeSource::Manual {
        decision_id: *decision_id,
        wealth_plan: ticket.wealth_plan,
    };
    let number = config.number;
    let of_a_strategy = Intent {
        entry: of_a_strategy(),
        ..intent(10)
    };
    let Entry::Strategy {
        proposal,
        plan_epoch,
        wealth_plan,
        ..
    } = &of_a_strategy.entry
    else {
        panic!("{of_a_strategy:?}");
    };
    let by_the_strategy = TradeSource::Strategy {
        strategy: proposal.strategy.clone(),
        scanner: proposal.scanner.clone(),
        plan_epoch: *plan_epoch,
        decision_id: proposal.decision_id,
        wealth_plan: *wealth_plan,
    };
    let owners = Management::UserManaged { target_pct: None };
    for (intent, source, management, vix_at_entry) in [
        (manual, by_the_owner, owners, Some(vix)),
        (of_a_strategy, by_the_strategy, of_the_engine(), None),
    ] {
        let step = Desk::new().step(entry(intent));
        let [planned, order] = &step.records[..] else {
            panic!("{step:?}");
        };
        let expected = TradePlanned {
            trade_id: trade_of(&step),
            account: ACCOUNT.parse().unwrap(),
            book: Book::Paper,
            continuation_of: None,
            source,
            management,
            instrument: UnderlyingId::Spy,
            structure: Structure::Single,
            config_version: number,
            vix_at_entry,
        };
        assert_eq!(planned.event, Event::TradePlanned(expected));
        assert!(matches!(order.event, Event::OrderCreated(_)));
    }
}

#[test]
fn t_fsm_007_the_trade_works_when_its_entry_leaves() {
    let mut cycle = Cycle::new();
    let step = cycle.desk.step(entry(intent(10)));
    assert_eq!(cycle.reads(&step), ["T1 PLANNED"]);
    assert_eq!(cycle.does(What::Tick), NOTHING);
    let released = cycle.does(What::Release(created(&step).1));
    assert_eq!(released, ["T1 ENTRY_WORKING"]);
}

#[test]
fn t_fsm_008_a_trade_whose_entry_never_leaves_is_abandoned_with_the_reason() {
    type Act = fn(&mut Desk, OrderId, EventId) -> Step;
    let not_durable: Act = |desk, _, record| {
        let reason = reason();
        desk.step(What::Withdraw { record, reason })
    };
    let too_late: Act = |desk, _, record| {
        desk.now = APPROVED_FOR;
        desk.step(What::Release(record))
    };
    let not_wanted: Act = |desk, order_id, _| desk.wants_dead(order_id, CancelCause::Owner);
    for (act, reason) in [
        (not_durable, ReasonCode::HaltedResumeRequired),
        (too_late, ReasonCode::IntentExpired),
        (not_wanted, ReasonCode::CancelledBeforeSend),
    ] {
        let mut cycle = Cycle::new();
        let step = cycle.desk.step(entry(intent(10)));
        cycle.reads(&step);
        let (order_id, record) = created(&step);
        let step = act(&mut cycle.desk, order_id, record);
        assert_eq!(cycle.reads(&step), [format!("T1 ABANDONED {reason}")]);
        assert_eq!(cycle.does(What::Tick), NOTHING);
    }
}

#[test]
fn t_fsm_010_the_first_fill_opens_the_trade_in_its_own_step() {
    let mut cycle = Cycle::working(10);
    // An acknowledgement is no fill, whatever it counts.
    for filled in [0, 4] {
        let working = stands(1, ReportedStatus::Working, filled);
        assert_eq!(cycle.does(working), NOTHING);
    }
    assert_eq!(cycle.fills(1, "B1", 4, 400, 1), ["B1.1 T1", "T1 OPEN"]);
}

#[test]
fn t_fsm_011_an_entry_that_ends_without_a_fill_abandons_the_trade() {
    for status in [
        ReportedStatus::Cancelled,
        ReportedStatus::Expired,
        rejected(),
    ] {
        let mut cycle = Cycle::working(10);
        let ended = cycle.does(stands(1, status.clone(), 0));
        assert_eq!(ended, ["T1 ABANDONED"], "{status:?}");
        // The venue counts a fill that has not come yet, so nothing is over.
        let mut cycle = Cycle::working(10);
        assert_eq!(cycle.does(stands(1, status.clone(), 4)), NOTHING);
        let bought = cycle.fills(1, "B1", 4, 400, 1);
        assert_eq!(bought, ["B1.1 T1", "T1 OPEN"], "{status:?}");
    }
    // Silence says nothing.
    assert_eq!(Cycle::working(10).waits(3_600), NOTHING);
}

#[test]
fn t_fsm_313_a_fill_after_the_trade_was_abandoned_opens_one_that_continues_it() {
    let mut cycle = Cycle::working(10);
    assert_eq!(cycle.does(ends(1, 0)), ["T1 ABANDONED"]);
    let bought = cycle.fills(1, "B1", 4, 400, 1);
    // The order has come back (T-FSM-312).
    let back = "cancel CAME_BACK";
    assert_eq!(bought, ["T2 PLANNED after T1", "B1.1 T2", "T2 OPEN", back]);
    // The next one belongs to it too.
    assert_eq!(cycle.fills(1, "B2", 6, 400, 1), ["B2.1 T2"]);
}

#[test]
fn t_fsm_012_another_fill_of_the_entry_leaves_the_trade_open() {
    let mut cycle = Cycle::working(10);
    cycle.fills(1, "B1", 4, 400, 1);
    assert_eq!(cycle.fills(1, "B2", 6, 410, 2), ["B2.1 T1"]);
}

#[test]
fn t_fsm_013_an_exit_that_is_decided_or_a_sell_that_fills_makes_it_exit() {
    assert_eq!(Cycle::holding(10).exits(10), ["T1 EXITING"]);
    // The protection rests until it fills.
    let mut cycle = Cycle::holding(10);
    assert_eq!(cycle.protects(10), NOTHING);
    let sold = cycle.fills(2, "S1", -4, 420, 2);
    assert_eq!(sold, ["S1.1 T1", "T1 EXITING"]);
    // The first report says that nothing is sold yet.
    let mut cycle = Cycle::holding(10);
    cycle.protects(10);
    let none = ExecutionReport {
        qty: Qty::new(0),
        ..fill(2, "S1", -4, 420, 2)
    };
    assert_eq!(cycle.does(heard_of(none)), ["S1.1 T1"]);
    let sold = cycle.corrects(2, fill(2, "S1", -4, 420, 2));
    assert_eq!(sold, ["S1.2 T1", "T1 EXITING"]);
}

/// The correction takes contracts from the trade that goes on, and none of them is sold.
#[test]
fn t_fsm_013_a_buy_that_was_smaller_is_no_exit() {
    let mut cycle = Cycle::closed(10);
    let late = cycle.fills(1, "B2", 5, 400, 3);
    assert_eq!(late, ["T2 PLANNED after T1", "B2.1 T2", "T2 OPEN"]);
    let smaller = cycle.corrects(2, fill(1, "B1", 8, 400, 1));
    assert_eq!(smaller, ["B1.2 T2"]);
    // Nor when the venue takes back a part of what was sold before.
    let less = cycle.corrects(2, fill(2, "S1", -9, 420, 2));
    assert_eq!(less, ["S1.2 T2"]);
    // A late sell that takes more is an exit, whatever number its execution has.
    let more = cycle.corrects(3, fill(2, "S1", -11, 420, 2));
    assert_eq!(more, ["S1.3 T2", "T2 EXITING"]);
}

/// Both come in one answer of the history, and nothing of them is open after it.
#[test]
fn t_fsm_010_an_entry_that_is_sold_in_the_same_step_has_opened() {
    let mut cycle = Cycle::working(10);
    cycle.exits(4);
    let both = cycle.does(history(vec![
        fill(1, "B1", 4, 400, 1),
        fill(2, "S1", -4, 420, 2),
    ]));
    assert_eq!(both, ["B1.1 T1", "S1.1 T1", "T1 OPEN", "asks"]);
}

/// The answer of the broker to the question about its executions.
pub(super) fn history(executions: Vec<ExecutionReport>) -> What {
    heard(VenueReport::Executions {
        answer_to: NO,
        account: ACCOUNT.parse().unwrap(),
        since: TsNs(START),
        executions,
    })
}

#[test]
fn t_fsm_014_an_exit_that_leaves_something_goes_on() {
    let mut cycle = Cycle::holding(10);
    cycle.exits(10);
    for id in ["S1", "S2", "S3"] {
        assert_eq!(cycle.fills(2, id, -3, 420, 2), [format!("{id}.1 T1")]);
    }
}

#[test]
fn t_fsm_241_a_fill_of_the_entry_while_it_exits_changes_no_state() {
    let mut cycle = Cycle::working(10);
    cycle.fills(1, "B1", 4, 400, 1);
    assert_eq!(cycle.exits(4), ["T1 EXITING"]);
    assert_eq!(cycle.fills(1, "B2", 6, 400, 2), ["B2.1 T1"]);
    // Nor does the end of that exit: the others are still held.
    assert_eq!(cycle.fills(2, "S1", -4, 420, 3), ["S1.1 T1"]);
}

const FLAT: [&str; 2] = ["T1 FLAT_PENDING_FINAL", "R1.0 T1 PROVISIONAL 200 - 0 = 200"];

/// Each part of the closure barrier alone keeps the trade where it is.
#[test]
fn t_fsm_009_the_trade_is_flat_when_ledger_broker_and_orders_say_so() {
    assert_eq!(Cycle::sold(10).does(holds(0)), FLAT);

    // No word of the broker, or one that nobody has asked for, or one about another account.
    let mut cycle = Cycle::sold(10);
    assert_eq!(cycle.waits(60), NOTHING);
    let streamed = positions(ReportSource::Stream, &[(CONTRACT, 0)]);
    assert_eq!(cycle.does(streamed), NOTHING);
    let of_another = positions_of(ANOTHER_ACCOUNT, ReportSource::Query, &[(CONTRACT, 0)]);
    assert_eq!(cycle.does(of_another), NOTHING);
    assert_eq!(cycle.does(holds(0)), FLAT);

    // The exit can still sell more than was held, so nobody asks yet. The excess rule ends it.
    let mut cycle = Cycle::holding(10);
    cycle.exits(12);
    let sold = cycle.fills(2, "S1", -10, 420, 2);
    assert_eq!(sold, ["S1.1 T1", "cancel EXCESS_RULE"]);
    assert_eq!(cycle.does(holds(0)), NOTHING);
    assert_eq!(cycle.does(ends(2, 10)), ["asks"]);
    assert_eq!(cycle.does(holds(0)), FLAT);

    // Something is held.
    let mut cycle = Cycle::holding(10);
    cycle.exits(9);
    assert_eq!(cycle.fills(2, "S1", -9, 420, 2), ["S1.1 T1"]);
    assert_eq!(cycle.does(holds(1)), NOTHING);
}

/// An answer that was on its way when the last fill came knows nothing of that fill.
#[test]
fn t_fsm_009_an_answer_from_before_the_last_fill_closes_nothing() {
    let mut cycle = Cycle::sold(10);
    let nine = cycle.corrects(2, fill(2, "S1", -9, 420, 2));
    assert_eq!(nine, ["S1.2 T1"]);
    let ten = cycle.corrects(3, fill(2, "S1", -10, 420, 2));
    assert_eq!(ten, ["S1.3 T1", "asks"]);
    assert_eq!(cycle.does(holds(0)), NOTHING);
    assert_eq!(cycle.does(holds(0)), FLAT);
}

/// 09 §5, T-FSM-168: an order that nobody has seen ends when the broker holds what the trades hold,
/// and the watch for its late fills only when the broker has named the contract. Both rest on an
/// answer to a question of after the wish for one.
#[test]
fn an_order_learns_in_two_ways_what_the_broker_holds() {
    let exposure = exposure();
    let wants = |cycle: &mut Cycle| cycle.desk.account.trades.ask_positions(&exposure);
    let says = |cycle: &Cycle, since| {
        let trades = &cycle.desk.account.trades;
        let shows = trades.shows_what_is_held(&exposure, since);
        (trades.agrees(&exposure, since), shows)
    };
    let (nothing, agrees, shows) = ((false, false), (true, false), (true, true));

    // No trade was ever in it.
    let mut cycle = Cycle::new();
    let since = wants(&mut cycle);
    assert_eq!(cycle.does(holds(0)), ["asks"], "an answer to no question");
    assert_eq!(says(&cycle, since), nothing);
    assert_eq!(cycle.does(leaves_out()), ["asks"]);
    assert_eq!(says(&cycle, since), nothing);
    assert_eq!(cycle.does(leaves_out()), NOTHING);
    assert_eq!(says(&cycle, since), agrees);

    let since = wants(&mut cycle);
    assert_eq!(says(&cycle, since), nothing);
    assert_eq!(cycle.does(What::Tick), ["asks"]);
    assert_eq!(cycle.does(holds(0)), NOTHING);
    assert_eq!(says(&cycle, since), shows);
    let since = wants(&mut cycle);
    assert_eq!(cycle.does(What::Tick), ["asks"]);
    assert_eq!(cycle.does(holds(3)), ["broker says 3, ledger 0"]);
    assert_eq!(says(&cycle, since), nothing);

    // Ten are held, and a contract that the broker leaves out is not one that it holds ten of.
    let mut cycle = Cycle::holding(10);
    let since = wants(&mut cycle);
    assert_eq!(cycle.does(What::Tick), ["asks"]);
    assert_eq!(cycle.does(holds(10)), NOTHING);
    assert_eq!(says(&cycle, since), shows);
    // What is bought after it makes it old.
    cycle.fills(1, "B2", 2, 400, 3);
    assert_eq!(says(&cycle, since), nothing);
    let since = wants(&mut cycle);
    assert_eq!(cycle.does(What::Tick), ["asks"]);
    cycle.does(leaves_out());
    cycle.does(leaves_out());
    assert_eq!(says(&cycle, since), nothing);
}

fn last_question(cycle: &Cycle) -> QuestionNo {
    let Some(VenueQuery::Positions { no, .. }) = cycle.desk.open.last() else {
        panic!("{:?}", cycle.desk.open);
    };
    *no
}

/// When the answer to the question for a wish leaves the contract out, it is asked for once more,
/// also when the answer to an older question has named it since.
#[test]
fn t_fsm_168_an_older_answer_does_not_fulfil_a_later_wish() {
    let mut cycle = Cycle::holding(10);
    let mut asks = || {
        let since = cycle.desk.account.trades.ask_positions(&exposure());
        assert_eq!(cycle.does(What::Tick), ["asks"]);
        (since, last_question(&cycle))
    };
    let (_, first) = asks();
    let (since, second) = asks();
    assert_eq!(cycle.does(answer(first, Some(10))), NOTHING);
    assert!(!cycle.desk.account.trades.agrees(&exposure(), since));
    assert_eq!(cycle.does(answer(second, None)), ["asks"]);

    // Once it is fulfilled nobody needs an answer any more, also over a new connection.
    let third = last_question(&cycle);
    assert_eq!(cycle.does(answer(third, Some(10))), NOTHING);
    let (venue, change) = (VenueId::Ibkr, ConnectionChange::SignedIn);
    let signed_in = heard(VenueReport::Connection { venue, change });
    assert_eq!(cycle.does(signed_in), NOTHING);
}

/// The number of its question says what an answer proves, whatever is lost and in whatever order
/// the rest comes.
#[test]
fn t_fsm_009_an_answer_proves_what_was_true_when_its_question_left() {
    // It does not come, and the next question is as good.
    let mut cycle = Cycle::sold(10);
    let lost = last_question(&cycle);
    cycle.desk.account.trades.ask_positions(&exposure());
    assert_eq!(cycle.does(What::Tick), ["asks"]);
    let next = last_question(&cycle);
    assert_eq!(next.0, lost.0 + 1);
    assert_eq!(cycle.does(answer(next, Some(0))), FLAT);
    // It comes after all, and is older than what is known.
    assert_eq!(cycle.does(answer(lost, Some(10))), NOTHING);

    // One that comes twice does not leave the contract out twice.
    let mut cycle = Cycle::sold(10);
    let first = last_question(&cycle);
    assert_eq!(cycle.does(answer(first, None)), ["asks"]);
    assert_eq!(cycle.does(answer(first, None)), NOTHING);
    let second = last_question(&cycle);
    assert_eq!(cycle.does(answer(second, None)), FLAT);

    // Nor do two whose questions left before one of them came.
    let mut cycle = Cycle::sold(10);
    let first = last_question(&cycle);
    cycle.desk.account.trades.ask_positions(&exposure());
    assert_eq!(cycle.does(What::Tick), ["asks"]);
    let second = last_question(&cycle);
    assert_eq!(cycle.does(answer(second, None)), ["asks"]);
    assert_eq!(cycle.does(answer(first, None)), NOTHING);
    let third = last_question(&cycle);
    assert_eq!(cycle.does(answer(third, None)), FLAT);

    // One from before the last execution, before and after the one from after it.
    let mut cycle = Cycle::sold(10);
    let before = last_question(&cycle);
    cycle.fills(1, "B2", 2, 400, 3);
    assert_eq!(cycle.fills(2, "S2", -2, 420, 4), ["S2.1 T1", "asks"]);
    cycle.is_whole(1, 12);
    assert_eq!(cycle.is_whole(2, 12), ["asks"]);
    let after = last_question(&cycle);
    assert_eq!(cycle.does(answer(before, Some(0))), NOTHING);
    assert_eq!(cycle.does(answer(after, Some(0)))[0], FLAT[0]);
    assert_eq!(cycle.does(answer(before, Some(2))), NOTHING);
}

/// What came over an earlier connection, and what nobody has asked, answers nothing.
#[test]
fn t_acc_006_only_a_question_of_this_connection_has_an_answer() {
    let changed = |change| {
        let venue = VenueId::Ibkr;
        heard(VenueReport::Connection { venue, change })
    };
    for lost_first in [true, false] {
        let mut cycle = Cycle::sold(10);
        let old = last_question(&cycle);
        if lost_first {
            assert_eq!(cycle.does(changed(ConnectionChange::Lost)), NOTHING);
            assert_eq!(cycle.does(answer(old, Some(3))), NOTHING);
        }
        assert_eq!(cycle.does(changed(ConnectionChange::SignedIn)), ["asks"]);
        let now = last_question(&cycle);
        for no in [old, QuestionNo(now.0 + 1)] {
            // One that agrees says nothing, and would hide the others under the same number.
            for qty in [Some(3), None, Some(0)] {
                assert_eq!(cycle.does(answer(no, qty)), NOTHING, "{no:?} {qty:?}");
            }
        }
        assert_eq!(cycle.does(answer(now, Some(0))), FLAT);
    }
}

/// The answers that were on their way over the old connection never come.
#[test]
fn t_fsm_009_the_question_leaves_again_over_a_new_connection() {
    let mut cycle = Cycle::sold(10);
    let changed = |venue, change| heard(VenueReport::Connection { venue, change });
    let lost = changed(VenueId::Ibkr, ConnectionChange::Lost);
    assert_eq!(cycle.does(lost), NOTHING);
    let other = changed(VenueId::Tastytrade, ConnectionChange::SignedIn);
    assert_eq!(cycle.does(other), NOTHING);
    let signed_in = changed(VenueId::Ibkr, ConnectionChange::SignedIn);
    assert_eq!(cycle.does(signed_in), ["asks"]);
    assert_eq!(cycle.does(holds(0)), FLAT);
}

/// What the broker said before a loss is not fresh: an execution can have been reported while
/// nobody listened. The end waits for an answer to a question that left after the new sign-in.
#[test]
fn t_acc_006_a_lost_connection_ends_every_earlier_answer() {
    let changed = |change| {
        let venue = VenueId::Ibkr;
        heard(VenueReport::Connection { venue, change })
    };
    let mut cycle = Cycle::flat(10);
    cycle.desk.fees = Some(fee_table());
    assert_eq!(cycle.does(changed(ConnectionChange::Lost)), NOTHING);
    // The wait for the fees is long over, and nothing is asked while nobody can answer.
    assert_eq!(cycle.waits(86_400), NOTHING);
    assert_eq!(cycle.posts(), NOTHING);
    assert_eq!(cycle.does(changed(ConnectionChange::SignedIn)), ["asks"]);
    assert_eq!(cycle.waits(1), NOTHING);
    // It holds two that were bought while nobody listened.
    assert_eq!(cycle.does(holds(2)), ["broker says 2, ledger 0"]);
    let bought = cycle.fills(1, "B2", 2, 400, 3);
    let opened = ["B2.1 T1", "T1 OPEN", "R1.1 T1 VOID 200 - 0 = 200"];
    assert_eq!(bought[..3], opened);

    // Nothing had happened, and it ends with the answer.
    let mut cycle = Cycle::flat(10);
    cycle.pays("B1", 100);
    cycle.does(changed(ConnectionChange::Lost));
    assert_eq!(cycle.pays("S1", 100), NOTHING);
    assert_eq!(cycle.does(changed(ConnectionChange::SignedIn)), ["asks"]);
    let ended = ["R1.1 T1 FINAL 200 - 2 = 198", "T1 CLOSED_FINAL"];
    assert_eq!(cycle.does(holds(0)), ended);
}

/// Nor are two answers without the contract in a row when the connection was lost between them.
#[test]
fn t_acc_006_a_lost_connection_stands_between_two_answers() {
    let mut cycle = Cycle::sold(10);
    assert_eq!(cycle.does(leaves_out()), ["asks"]);
    for change in [ConnectionChange::Lost, ConnectionChange::SignedIn] {
        let venue = VenueId::Ibkr;
        cycle.does(heard(VenueReport::Connection { venue, change }));
    }
    assert_eq!(cycle.does(leaves_out()), ["asks"]);
    assert_eq!(cycle.does(leaves_out()), FLAT);
}

/// Two trades hold one contract, and the broker names one sum (REQ-ACC-007).
#[test]
fn t_fsm_009_the_broker_is_compared_with_all_trades_of_the_contract() {
    let mut cycle = Cycle::sold(10);
    cycle.enters(5);
    let bought = cycle.fills(3, "B2", 5, 400, 3);
    assert_eq!(bought, ["B2.1 T2", "T2 OPEN", "asks"]);
    // This answer was asked for before the second trade bought.
    assert_eq!(cycle.does(holds(0)), NOTHING);
    assert_eq!(cycle.does(holds(5)), FLAT);

    // What is held of another contract does not count.
    let mut cycle = Cycle::sold(10);
    assert_eq!(cycle.buys_another(3, 5), ["B2.1 T2", "T2 OPEN"]);
    let both = positions(ReportSource::Query, &[(ANOTHER, 5), (CONTRACT, 0)]);
    assert_eq!(cycle.does(both), FLAT);
}

/// What the broker holds of a contract in which no trade holds any is a position from elsewhere, or
/// a fill that is still on its way. It is named (09 §6), and no other trade waits for it.
#[test]
fn a_contract_that_no_trade_holds_is_compared_too() {
    for has_an_entry in [false, true] {
        let mut cycle = Cycle::closed(10);
        if has_an_entry {
            cycle.enters(5);
        }
        let number = 3 + u32::from(has_an_entry);
        cycle.buys_another(number, 5);
        cycle.desk.contract = ANOTHER;
        cycle.exits(5);
        let sold = cycle.does(heard_of(ExecutionReport {
            contract: in_contract(ANOTHER),
            ..fill(number + 1, "S2", -5, 420, 4)
        }));
        assert_eq!(sold[1], "asks");
        let both = positions(ReportSource::Query, &[(ANOTHER, 0), (CONTRACT, 3)]);
        let flat = cycle.does(both);
        assert_eq!(flat[0], "broker says 3, ledger 0");
        assert!(flat[1].ends_with("FLAT_PENDING_FINAL"), "{flat:?}");
        assert_eq!(flat.len(), 3, "{flat:?}");
    }
}

/// 09 §5, ADR-0052: one answer that leaves the contract out is no zero. Where the ledger holds
/// none, two in a row are one.
#[test]
fn t_acc_006_one_answer_without_the_contract_closes_nothing() {
    let mut cycle = Cycle::sold(10);
    assert_eq!(cycle.does(leaves_out()), ["asks"]);
    assert_eq!(cycle.waits(ALMOST_TO_THE_CLOSE), NOTHING);
    assert_eq!(cycle.does(leaves_out()), FLAT);

    // The second answer names it.
    let mut cycle = Cycle::sold(10);
    assert_eq!(cycle.does(leaves_out()), ["asks"]);
    assert_eq!(cycle.does(holds(0)), FLAT);
    let mut cycle = Cycle::sold(10);
    assert_eq!(cycle.does(leaves_out()), ["asks"]);
    let differs = cycle.does(holds(3));
    assert_eq!(differs, ["broker says 3, ledger 0"]);

    // After another execution two answers are needed again.
    let mut cycle = Cycle::sold(10);
    assert_eq!(cycle.does(leaves_out()), ["asks"]);
    cycle.corrects(2, fill(2, "S1", -9, 420, 2));
    let ten = cycle.corrects(3, fill(2, "S1", -10, 420, 2));
    assert_eq!(ten, ["S1.3 T1", "asks"]);
    assert_eq!(cycle.does(leaves_out()), NOTHING);
    assert_eq!(cycle.does(leaves_out()), ["asks"]);
    assert_eq!(cycle.does(leaves_out()), FLAT);
}

/// A question that was on its way when the first answer came is not a second look.
#[test]
fn t_acc_006_the_second_answer_is_asked_for_after_the_first_has_come() {
    let mut cycle = Cycle::working(10);
    cycle.fills(1, "B1", 4, 400, 1);
    cycle.exits(4);
    let sold = cycle.fills(2, "S1", -4, 420, 2);
    assert_eq!(sold, ["S1.1 T1", "asks"]);
    // The end of the entry needs an answer of its own. Both questions are on their way now.
    assert_eq!(cycle.does(ends(1, 4)), ["asks"]);
    assert_eq!(cycle.does(leaves_out()), ["asks"]);
    assert_eq!(cycle.does(leaves_out()), NOTHING);
    let flat = cycle.does(leaves_out());
    assert_eq!(flat[0], "T1 FLAT_PENDING_FINAL");
}

/// An answer that names the contract stands between two that do not.
#[test]
fn t_acc_006_only_two_answers_in_a_row_count() {
    let mut cycle = Cycle::working(10);
    cycle.fills(1, "B1", 4, 400, 1);
    cycle.exits(4);
    cycle.fills(2, "S1", -4, 420, 2);
    assert_eq!(cycle.does(leaves_out()), ["asks"]);
    let named = cycle.does(holds(0));
    assert_eq!(named, ["T1 FLAT_ENTRY_WORKING"]);
    assert_eq!(cycle.does(ends(1, 4)), ["asks"]);
    assert_eq!(cycle.does(leaves_out()), ["asks"]);
    let flat = cycle.does(leaves_out());
    assert_eq!(flat[0], "T1 FLAT_PENDING_FINAL");
}

/// Where something is held, no number of such answers says how much it is.
#[test]
fn what_the_broker_leaves_out_differs_from_what_is_held() {
    let mut cycle = Cycle::sold(10);
    cycle.does(holds(3));
    let seven = cycle.corrects(2, fill(2, "S1", -7, 420, 2));
    assert_eq!(seven, ["S1.2 T1", "asks"]);
    assert_eq!(cycle.does(leaves_out()), ["asks"]);
    let differs = "broker says nothing, ledger 3";
    assert_eq!(cycle.does(leaves_out()), [differs]);
    assert_eq!(cycle.waits(ALMOST_TO_THE_CLOSE), NOTHING);
}

#[test]
fn t_fsm_015_a_protection_that_fills_at_once_makes_the_open_trade_flat() {
    let mut cycle = Cycle::holding(10);
    cycle.protects(10);
    assert_eq!(cycle.fills(2, "S1", -10, 420, 2), ["S1.1 T1", "asks"]);
    assert_eq!(cycle.does(holds(0)), FLAT);
}

/// The block of new entries on top of it is T-FSM-019.
#[test]
fn t_fsm_016_a_broker_that_still_holds_something_keeps_the_trade_exiting() {
    let mut cycle = Cycle::sold(10);
    let differs = cycle.does(holds(3));
    assert_eq!(differs, ["broker says 3, ledger 0"]);
    assert_eq!(cycle.waits(ALMOST_TO_THE_CLOSE), NOTHING);
    // It was right: the venue corrects its report, and then the rest is sold.
    let seven = cycle.corrects(2, fill(2, "S1", -7, 420, 2));
    assert_eq!(seven, ["S1.2 T1", "asks"]);
    assert_eq!(cycle.does(holds(3)), ["broker agrees"]);
    // The order was over all the same (T-FSM-362).
    assert_eq!(cycle.has_ended(2, 7), NOTHING);
    cycle.exits(3);
    assert_eq!(cycle.fills(3, "S2", -3, 420, 3), ["S2.1 T1", "asks"]);
    assert_eq!(cycle.does(holds(0)), FLAT);

    // Another difference is said, and the same one is not said again.
    let mut cycle = Cycle::sold(10);
    cycle.does(holds(3));
    for (seq, sold, said) in [
        (2, 8, &["broker says 3, ledger 2"][..]),
        (3, 10, &["broker says 3, ledger 0"]),
        (4, 10, &[]),
    ] {
        cycle.corrects(seq, fill(2, "S1", -sold, 420, 2));
        assert_eq!(cycle.does(holds(3)), said, "{seq}");
    }
    cycle.corrects(5, fill(2, "S1", -9, 420, 2));
    cycle.corrects(6, fill(2, "S1", -10, 420, 2));
    assert_eq!(cycle.does(holds(3)), NOTHING);
    assert_eq!(cycle.does(holds(3)), NOTHING);
}

#[test]
fn t_fsm_017_the_trade_ends_with_the_last_report_of_a_fee() {
    let mut cycle = Cycle::flat(10);
    assert_eq!(cycle.pays("B1", 950), NOTHING);
    let expected = ["R1.1 T1 FINAL 200 - 19 = 181", "T1 CLOSED_FINAL"];
    assert_eq!(cycle.pays("S1", 950), expected);
}

/// All fees were known before the broker's word came. Both revisions follow in one step.
#[test]
fn t_fsm_017_a_trade_whose_fees_are_known_ends_at_once() {
    let mut cycle = Cycle::sold(10);
    cycle.pays("B1", 950);
    cycle.pays("S1", 950);
    let expected = [
        "T1 FLAT_PENDING_FINAL",
        "R1.0 T1 PROVISIONAL 200 - 19 = 181",
        "R1.1 T1 FINAL 200 - 19 = 181",
        "T1 CLOSED_FINAL",
    ];
    assert_eq!(cycle.does(holds(0)), expected);
}

/// The barrier holds at the end too: another trade has bought the contract since the last answer.
#[test]
fn t_fsm_017_the_broker_is_asked_again_before_the_end() {
    let mut cycle = Cycle::flat(10);
    cycle.pays("B1", 950);
    cycle.enters(5);
    let bought = cycle.fills(3, "B2", 5, 400, 3);
    assert_eq!(bought, ["B2.1 T2", "T2 OPEN", "asks"]);
    assert_eq!(cycle.pays("S1", 950), NOTHING);
    let expected = ["R1.1 T1 FINAL 200 - 19 = 181", "T1 CLOSED_FINAL"];
    assert_eq!(cycle.does(holds(5)), expected);
}

/// An execution that no order has taken can be one of this trade. The owner can trade anything else
/// in the same account, so one in a contract that the mapping does not know keeps no trade open.
#[test]
fn t_fsm_017_an_unmatched_execution_in_its_contract_keeps_the_trade_from_its_end() {
    let end = ["R1.1 T1 FINAL 200 - 19 = 181", "T1 CLOSED_FINAL"];
    for (account, contract, expected) in [
        (ACCOUNT, in_contract(CONTRACT), &end[..0]),
        (ACCOUNT, in_contract(ANOTHER), &end[..]),
        (ACCOUNT, unknown_contract(), &end[..]),
        (ANOTHER_ACCOUNT, in_contract(CONTRACT), &end[..]),
    ] {
        let mut cycle = Cycle::flat(10);
        cycle.pays("B1", 950);
        let of_nobody = ExecutionReport {
            key: ExecKey::new(account.parse().unwrap(), "X1", NonZeroU32::MIN).unwrap(),
            ids: ReportedIds::default(),
            contract,
            ..fill(2, "X1", -1, 420, 3)
        };
        assert_eq!(cycle.does(heard_of(of_nobody))[0], "X1.1 nobody");
        while cycle.desk.is_asking_for_positions() {
            cycle.does(holds(0));
        }
        assert_eq!(cycle.pays("S1", 950), expected);
        assert_eq!(cycle.waits(86_400), NOTHING);
    }
}

/// In a contract that the mapping does not know, it counts for the trade whose order it names, also
/// where the mark of the engine alone proves nothing (05 §1a).
#[test]
fn t_fsm_017_an_execution_in_an_unknown_contract_counts_for_the_trade_whose_order_it_names() {
    let end = ["R1.1 T1 FINAL 200 - 19 = 181", "T1 CLOSED_FINAL"];
    let of_host = |id| ReportedIds {
        host_ids: vec![native(id)],
        ..ReportedIds::default()
    };
    let another_number = ReportedIds {
        client_ref: marked(1).client_ref,
        ..numbered("9")
    };
    let known = in_contract(ANOTHER);
    // The entry has bought. A sell under its ids is none of its own, and still it names the order.
    for (account, ids, contract, expected) in [
        (ACCOUNT, marked(1), unknown_contract(), &end[..0]),
        (ACCOUNT, marked(2), unknown_contract(), &end[..0]),
        (ACCOUNT, numbered("1"), unknown_contract(), &end[..0]),
        (ACCOUNT, of_host("H1"), unknown_contract(), &end[..0]),
        // The orders of another trade, and of nobody.
        (ACCOUNT, marked(3), unknown_contract(), &end[..]),
        (ACCOUNT, marked(9), unknown_contract(), &end[..]),
        (ACCOUNT, of_host("H9"), unknown_contract(), &end[..]),
        // The number says that the mark is wrong, and so does a contract that is another one.
        (ACCOUNT, another_number, unknown_contract(), &end[..]),
        (ACCOUNT, marked(1), known, &end[..]),
        (ANOTHER_ACCOUNT, marked(1), unknown_contract(), &end[..]),
    ] {
        let mut cycle = Cycle::working(10);
        cycle.does(told_of(OrderReport {
            order_id: Some(cycle.orders[0]),
            ids: of_host("H1"),
            ..report(cycle.orders[0], ReportedStatus::Working, 0)
        }));
        cycle.fills(1, "B1", 10, 400, 1);
        cycle.exits(10);
        cycle.fills(2, "S1", -10, 420, 2);
        cycle.does(holds(0));
        cycle.buys_another(3, 5);
        cycle.pays("B1", 950);
        let report = ExecutionReport {
            key: ExecKey::new(account.parse().unwrap(), "X1", NonZeroU32::MIN).unwrap(),
            ids: ids.clone(),
            contract,
            ..fill(2, "X1", -1, 420, 3)
        };
        // In the contract of the other trade it is a sale of that one.
        let is_known = report.contract.holding.is_some();
        let said = [
            &["X1.1 nobody"][..],
            &["T2 EXITING"][..usize::from(is_known)],
        ]
        .concat();
        assert_eq!(cycle.does(heard_of(report.clone())), said);
        assert_eq!(cycle.pays("S1", 950), expected, "{account}, {ids:?}");
        // After a day only the other trade has come to its expiry.
        assert_eq!(cycle.waits(86_400), ["T2 EXPIRY_PENDING_SETTLEMENT"]);
        if expected.is_empty() {
            // The venue takes it back.
            let mistake = ExecutionReport {
                qty: Qty::new(0),
                ..report
            };
            let said = cycle.corrects(2, mistake);
            assert_eq!(said, ["X1.2 nobody", end[0], end[1]]);
        }
    }
}

/// Only the last word on it counts, in whatever order the words come. One of zero contracts is none
/// of this trade.
#[test]
fn t_fsm_017_an_unmatched_execution_that_was_a_mistake_does_not_keep_the_trade_open() {
    let end = ["R1.1 T1 FINAL 200 - 19 = 181", "T1 CLOSED_FINAL"];
    for (words, expected) in [
        (&[(1, 2), (2, 0)][..], &end[..]),
        (&[(2, 0), (1, 2)], &end),
        (&[(1, 0), (2, 2)], &end[..0]),
        (&[(1, 2), (3, 1), (2, 0)], &end[..0]),
    ] {
        let mut cycle = Cycle::flat(10);
        cycle.pays("B1", 950);
        for (seq, qty) in words {
            let of_nobody = ExecutionReport {
                ids: ReportedIds::default(),
                ..fill(1, "X1", *qty, 400, 3)
            };
            let said = cycle.corrects(*seq, of_nobody);
            // What is held can be other than the broker has said, so it is asked again.
            assert_eq!(said, [format!("X1.{seq} nobody"), "asks".to_owned()]);
        }
        while cycle.desk.is_asking_for_positions() {
            cycle.does(holds(0));
        }
        assert_eq!(cycle.pays("S1", 950), expected, "{words:?}");
    }
}

/// Neither at once nor after a day (T-ACC-011).
#[test]
fn t_fsm_134_a_flat_trade_whose_entry_still_works_gets_no_receipt() {
    for is_exit in [true, false] {
        let mut cycle = Cycle::new();
        let order_id = cycle.enters(10);
        cycle.fills(1, "B1", 4, 400, 1);
        if is_exit {
            cycle.exits(4);
        } else {
            cycle.protects(4);
        }
        assert_eq!(cycle.fills(2, "S1", -4, 420, 2), ["S1.1 T1", "asks"]);
        assert_eq!(cycle.does(holds(0)), ["T1 FLAT_ENTRY_WORKING"]);
        // The entry keeps its reservation, and nobody asks again.
        assert_eq!(cycle.desk.sums(order_id), (4, 6, 144));
        assert_eq!(cycle.waits(86_400), NOTHING);
    }
}

/// A trade that is flat while 6 of its 10 contracts can still be bought, and how it became so.
fn with_a_remainder(cancels_remainder: bool) -> (Cycle, OrderId, Vec<String>) {
    let mut cycle = Cycle::new();
    let order_id = cycle.enters(10);
    // Its own version of the configuration decides, and no later one.
    cycle.desk.cancels_remainder = Some(if cancels_remainder { 43 } else { 44 });
    cycle.does(stands(1, ReportedStatus::Working, 0));
    cycle.fills(1, "B1", 4, 400, 1);
    cycle.exits(4);
    cycle.fills(2, "S1", -4, 420, 2);
    let flat = cycle.does(holds(0));
    (cycle, order_id, flat)
}

#[test]
fn t_fsm_135_a_fill_of_the_remainder_opens_the_trade_again() {
    let (mut cycle, _, flat) = with_a_remainder(false);
    assert_eq!(flat, ["T1 FLAT_ENTRY_WORKING"]);
    assert_eq!(cycle.fills(1, "B2", 3, 400, 3), ["B2.1 T1", "T1 OPEN"]);
}

#[test]
fn t_fsm_136_the_trade_is_flat_for_good_when_its_entry_has_ended() {
    let (mut cycle, ..) = with_a_remainder(false);
    // Something could have filled until the order ended, so the broker is asked again.
    assert_eq!(cycle.does(ends(1, 4)), ["asks"]);
    let flat = ["T1 FLAT_PENDING_FINAL", "R1.0 T1 PROVISIONAL 80 - 0 = 80"];
    assert_eq!(cycle.does(holds(0)), flat);
}

#[test]
fn t_fsm_137_the_remainder_is_cancelled_and_can_fill_until_then() {
    let (mut cycle, _, flat) = with_a_remainder(true);
    assert_eq!(flat, ["T1 FLAT_ENTRY_WORKING", "cancel ENTRY_REMAINDER"]);
    assert_eq!(cycle.fills(1, "B2", 3, 400, 3), ["B2.1 T1", "T1 OPEN"]);

    // The owner's own cancel leaves the trade where it is.
    let (mut cycle, order_id, _) = with_a_remainder(false);
    let step = cycle.desk.wants_dead(order_id, CancelCause::Owner);
    assert_eq!(cycle.reads(&step), ["cancel OWNER"]);
    assert_eq!(cycle.fills(1, "B2", 3, 400, 3), ["B2.1 T1", "T1 OPEN"]);
}

/// 09 §4: the receipt that was issued is void, and the next one is another receipt.
#[test]
fn t_fsm_138_a_fill_after_the_end_of_its_order_opens_the_flat_trade_again() {
    let mut cycle = Cycle::flat(10);
    let expected = [
        "B2.1 T1",
        "T1 OPEN",
        "R1.1 T1 VOID 200 - 0 = 200",
        "broker says 0, ledger 2",
        "asks",
    ];
    assert_eq!(cycle.fills(1, "B2", 2, 400, 3), expected);
    assert_eq!(cycle.does(holds(2)), ["broker agrees"]);
    assert_eq!(cycle.is_whole(1, 12), NOTHING);
    assert_eq!(cycle.exits(2), ["T1 EXITING"]);
    assert_eq!(cycle.fills(3, "S2", -2, 420, 4), ["S2.1 T1", "asks"]);
    let flat = ["T1 FLAT_PENDING_FINAL", "R2.0 T1 PROVISIONAL 240 - 0 = 240"];
    assert_eq!(cycle.does(holds(0)), flat);
}

/// The trades and the broker differed already, by just as much as the late fill has. Its answer is
/// from before that fill, so it can show that they differ, and never that they agree.
#[test]
fn t_fsm_138_an_answer_from_before_the_late_fill_ends_no_difference() {
    for is_lost in [false, true] {
        for (late, differs) in [(2, None), (1, Some("broker says 7, ledger 6"))] {
            let mut cycle = Cycle::flat(10);
            cycle.enters(5);
            cycle.fills(3, "B2", 5, 400, 3);
            assert_eq!(cycle.does(holds(7))[0], "broker says 7, ledger 5");
            if is_lost {
                for change in [ConnectionChange::Lost, ConnectionChange::SignedIn] {
                    let venue = VenueId::Ibkr;
                    cycle.does(heard(VenueReport::Connection { venue, change }));
                }
            }
            let said = cycle.fills(1, "B3", late, 400, 4);
            let mut expected = vec!["B3.1 T1", "T1 OPEN", "R1.1 T1 VOID 200 - 0 = 200"];
            expected.extend(differs);
            expected.push("asks");
            assert_eq!(said, expected);
            // The questions from before it have no answer that counts.
            let mut said = Vec::new();
            for _ in 0..3 {
                said.extend(cycle.does(holds(5 + late)));
            }
            assert_eq!(said, ["broker agrees"]);
        }
    }
}

/// A trade that is not final takes its corrections itself.
#[test]
fn t_fsm_142_a_correction_of_the_quantity_opens_the_flat_trade_again() {
    let mut cycle = Cycle::flat(10);
    let eight = cycle.corrects(2, fill(2, "S1", -8, 420, 2));
    let expected = [
        "S1.2 T1",
        "T1 OPEN",
        "R1.1 T1 VOID 200 - 0 = 200",
        "broker says 0, ledger 2",
        "asks",
    ];
    assert_eq!(eight, expected);

    // One of the price does not, for the same is held. The final receipt has it.
    let mut cycle = Cycle::flat(10);
    let dearer = cycle.corrects(2, fill(2, "S1", -10, 430, 2));
    assert_eq!(dearer, ["S1.2 T1"]);
    cycle.pays("B1", 100);
    let end = ["R1.1 T1 FINAL 300 - 2 = 298", "T1 CLOSED_FINAL"];
    assert_eq!(cycle.pays("S1", 100), end);
}

#[test]
fn t_fsm_139_a_fill_after_the_final_receipt_opens_a_trade_that_continues_it() {
    let mut cycle = Cycle::closed(10);
    let late = cycle.fills(1, "B2", 2, 400, 3);
    assert_eq!(late, ["T2 PLANNED after T1", "B2.1 T2", "T2 OPEN"]);
    // Every later one goes to the newest trade, whichever order it is of.
    let late = cycle.fills(2, "S2", -1, 420, 4);
    assert_eq!(late, ["S2.1 T2", "T2 EXITING"]);
    assert_eq!(cycle.is_whole(1, 12), NOTHING);
    assert_eq!(cycle.is_whole(2, 11), NOTHING);
    assert_eq!(cycle.exits(1), NOTHING);
    assert_eq!(cycle.fills(3, "S3", -1, 420, 5), ["S3.1 T2", "asks"]);
    for id in ["B2", "S2", "S3"] {
        assert_eq!(cycle.pays(id, 100), NOTHING);
    }
    let end = [
        "T2 FLAT_PENDING_FINAL",
        "R2.0 T2 PROVISIONAL 40 - 3 = 37",
        "R2.1 T2 FINAL 40 - 3 = 37",
        "T2 CLOSED_FINAL",
    ];
    assert_eq!(cycle.does(holds(0)), end);
    // That one is over too, so the next one continues it.
    let late = cycle.fills(1, "B3", 1, 400, 6);
    assert_eq!(late, ["T3 PLANNED after T2", "B3.1 T3", "T3 OPEN"]);
}

/// It has an id of its own, and all else of the trade before: its source, and the policy that asks
/// for a protection.
#[test]
fn t_fsm_139_the_trade_that_continues_has_the_source_and_the_policy_of_the_first() {
    let mut desk = Desk::new();
    let step = desk.step(entry(Intent {
        entry: of_a_strategy(),
        ..intent(10)
    }));
    let Event::TradePlanned(first) = step.records[0].event.clone() else {
        panic!("{step:?}");
    };
    desk.step(What::Release(created(&step).1));
    desk.step(ends(1, 0));
    let step = desk.step(heard_of(fill(1, "B1", 4, 400, 1)));
    let trade_id = trade_of(&step);
    assert_ne!(trade_id, first.trade_id);
    let expected = TradePlanned {
        trade_id,
        continuation_of: Some(first.trade_id),
        ..first
    };
    assert_eq!(step.records[0].event, Event::TradePlanned(expected));
    let held = step.records.iter().find_map(|record| match &record.event {
        Event::AllocationChanged(held) => Some(held),
        _ => None,
    });
    let held = held.unwrap();
    assert_eq!(held.allocation.trade_id, trade_id);
    assert_eq!(held.management, of_the_engine());
    assert_eq!(held.open_qty, Qty::new(4));
}

/// A sell that is reported too late is no short position that anybody manages. The trade cannot end
/// until the buy that belongs to it is there.
#[test]
fn t_fsm_139_a_late_sell_is_a_difference_that_stays_open() {
    let mut cycle = Cycle::closed(10);
    let late = cycle.fills(2, "S2", -2, 420, 3);
    assert_eq!(late, ["T2 PLANNED after T1", "S2.1 T2", "T2 OPEN"]);
    assert_eq!(cycle.does(holds(-2)), NOTHING);
    assert_eq!(cycle.waits(ALMOST_TO_THE_CLOSE), NOTHING);
    assert_eq!(cycle.fills(1, "B2", 2, 400, 3), ["B2.1 T2", "asks"]);
    // Neither of the two may have more to fill.
    cycle.is_whole(1, 12);
    assert_eq!(cycle.is_whole(2, 12), ["asks"]);
    assert_eq!(cycle.does(holds(0)), NOTHING, "it was asked before");
    let flat = ["T2 FLAT_PENDING_FINAL", "R2.0 T2 PROVISIONAL 40 - 0 = 40"];
    assert_eq!(cycle.does(holds(0)), flat);
}

/// No input takes a trade with a fill to ABANDONED, and nothing could ask for it (ADR-0052).
#[test]
fn t_fsm_021_a_trade_with_a_fill_is_never_abandoned() {
    for status in [
        ReportedStatus::Cancelled,
        ReportedStatus::Expired,
        ReportedStatus::NotFound,
        rejected(),
    ] {
        for (filled, is_exiting) in [(0, false), (0, true), (4, false), (4, true), (10, true)] {
            let mut cycle = Cycle::working(10);
            cycle.fills(1, "B1", 4, 400, 1);
            if is_exiting {
                assert_eq!(cycle.exits(4), ["T1 EXITING"]);
            }
            assert_eq!(cycle.does(stands(1, status.clone(), filled)), NOTHING);
            assert_eq!(cycle.waits(ALMOST_TO_THE_CLOSE), NOTHING);
            // Not even when the venue takes the fill back.
            let mut said = cycle.corrects(2, fill(1, "B1", 0, 400, 1));
            said.extend(cycle.does(holds(0)));
            let is_abandoned = said.iter().any(|it| it.contains("ABANDONED"));
            assert!(!is_abandoned, "{status:?}, {filled}: {said:?}");
        }
    }
}

/// 09 §3, ADR-0052: the venue takes everything back, and the trade ends as any other does. Its
/// receipt names no lot and no price, and the fees that stay are the loss.
#[test]
fn t_acc_011_a_trade_whose_fills_are_all_taken_back_ends_with_its_fees_as_the_loss() {
    for price in [400, -1] {
        let mut cycle = Cycle::working(10);
        cycle.fills(1, "B1", 4, 400, 1);
        cycle.fills(1, "B2", 1, 410, 6);
        cycle.pays("B1", 260);
        cycle.does(ends(1, 5));
        assert_eq!(cycle.corrects(2, fill(1, "B1", 0, price, 1)), ["B1.2 T1"]);
        // The order was over all the same, each time (T-FSM-362).
        assert_eq!(cycle.has_ended(1, 1), NOTHING);
        let taken = cycle.corrects(2, fill(1, "B2", 0, price, 6));
        assert_eq!(taken, ["B2.2 T1", "asks"]);
        // The broker has to say that nothing is held, as for any trade.
        assert_eq!(cycle.waits(60), NOTHING);
        assert_eq!(cycle.has_ended(1, 0), ["asks"]);
        // The first answer was asked for before the order had ended.
        assert_eq!(cycle.does(holds(0)), NOTHING);
        let ended = [
            "T1 FLAT_PENDING_FINAL",
            "R1.0 T1 PROVISIONAL 0 - 2.6 = -2.6",
            "R1.1 T1 FINAL 0 - 2.6 = -2.6",
            "T1 CLOSED_FINAL",
        ];
        assert_eq!(cycle.does(holds(0)), ended);
        let expected = ReceiptFigures {
            lots: Vec::new(),
            entry_vwap: None,
            exit_vwap: None,
            gross: usd(0),
            fees: cents(260),
            fees_estimated: usd(0),
            net: cents(-260),
            returns: ReceiptReturn::OnPremium {
                premium: usd(0),
                net_pct: None,
                gross_pct: None,
            },
            first_entry_ts: TsNs(START + SECOND),
            last_exit_ts: TsNs(START + 6 * SECOND),
            cycle_hold_s: 5,
        };
        assert_eq!(cycle.issued[1].figures, expected);
        // The broker gives the fees back too.
        let given_back = charged(fees("B1", 2, 0, None));
        let revised = ["R1.2 T1 REVISED 0 - 0 = 0, was -2.6"];
        assert_eq!(cycle.does(given_back), revised);
    }
}

/// 09 §3, ADR-0052: the trade is flat by its quantities, and there is no receipt as long as the
/// money of an execution is missing. The correction that names a price brings both receipts.
#[test]
fn t_acc_011_a_trade_without_all_its_money_has_no_receipt() {
    // What it bought has no price, or what it sold.
    for (bought, sold, id, qty, right) in [(-1, 420, "B1", 10, 400), (400, -1, "S1", -10, 420)] {
        let mut cycle = Cycle::working(10);
        let opened = cycle.fills(1, "B1", 10, bought, 1);
        assert_eq!(opened, ["B1.1 T1", "T1 OPEN"]);
        assert_eq!(cycle.exits(10), ["T1 EXITING"]);
        let closed = cycle.fills(2, "S1", -10, sold, 2);
        assert_eq!(closed, ["S1.1 T1", "asks"]);
        assert_eq!(cycle.does(holds(0)), ["T1 FLAT_PENDING_FINAL"]);
        assert_eq!(cycle.pays("B1", 100), NOTHING);
        assert_eq!(cycle.pays("S1", 100), NOTHING);
        // Not by waiting either, and not by another price of that kind.
        assert_eq!(cycle.waits(ALMOST_TO_THE_CLOSE), NOTHING);
        let number = if qty > 0 { 1 } else { 2 };
        let again = cycle.corrects(2, fill(number, id, qty, -2, 1));
        assert_eq!(again, [format!("{id}.2 T1")]);
        let priced = cycle.corrects(3, fill(number, id, qty, right, 1));
        let expected = [
            &format!("{id}.3 T1"),
            "R1.0 T1 PROVISIONAL 200 - 2 = 198",
            "R1.1 T1 FINAL 200 - 2 = 198",
            "T1 CLOSED_FINAL",
        ];
        assert_eq!(priced, expected);
    }
}

/// An entry that does not balance is never written, so its money is missing too.
#[test]
fn t_acc_011_a_trade_whose_sell_does_not_balance_has_no_receipt() {
    let mut cycle = Cycle::holding(10);
    cycle.exits(10);
    let ledger = &mut cycle.desk.account.trades.ledger;
    let allocation = ledger.get_mut(cycle.trades[0]).unwrap();
    allocation.mistaken = Some(fill(2, "S1", -10, 420, 2).key);
    cycle.desk.reads_back = false;
    assert_eq!(cycle.fills(2, "S1", -10, 420, 2), ["S1.1 T1", "asks"]);
    assert_eq!(cycle.does(holds(0)), ["T1 FLAT_PENDING_FINAL"]);
    cycle.pays("B1", 100);
    assert_eq!(cycle.pays("S1", 100), NOTHING);
    let end = [
        "S1.2 T1",
        "R1.0 T1 PROVISIONAL 200 - 2 = 198",
        "R1.1 T1 FINAL 200 - 2 = 198",
        "T1 CLOSED_FINAL",
    ];
    assert_eq!(cycle.corrects(2, fill(2, "S1", -10, 420, 2)), end);
}

/// The price can come together with a smaller quantity. Then the trade is open, and nobody was
/// ever told of an end.
#[test]
fn a_price_that_comes_with_a_smaller_sell_opens_the_trade_without_a_receipt() {
    let mut cycle = Cycle::holding(10);
    cycle.exits(10);
    cycle.fills(2, "S1", -10, -1, 2);
    assert_eq!(cycle.does(holds(0)), ["T1 FLAT_PENDING_FINAL"]);
    let opened = cycle.corrects(2, fill(2, "S1", -6, 420, 2));
    let expected = ["S1.2 T1", "T1 OPEN", "broker says 0, ledger 4", "asks"];
    assert_eq!(opened, expected);
}

/// The trade that has ended keeps its last receipt until a price comes that can be booked.
#[test]
fn a_correction_to_no_price_after_the_end_revises_nothing_until_a_price_comes() {
    let mut cycle = Cycle::closed(10);
    let none = cycle.corrects(2, fill(2, "S1", -10, -1, 2));
    assert_eq!(none, ["S1.2 T1"]);
    let gone = "REVERSAL S1.1: Cr CASH 4200, Dr POS 4000, Dr PNL:REALIZED 200";
    assert_eq!(cycle.posts(), [gone]);
    assert_eq!(cycle.waits(ALMOST_TO_THE_CLOSE), NOTHING);
    let priced = cycle.corrects(3, fill(2, "S1", -10, 410, 2));
    let revised = "R1.2 T1 REVISED 100 - 2 = 98, was 198";
    assert_eq!(priced, ["S1.3 T1", revised]);
}

/// While its entry can still fill it waits, and no other trade in the contract waits for it.
#[test]
fn a_trade_whose_fills_are_all_taken_back_stops_no_other() {
    let mut cycle = Cycle::working(10);
    cycle.fills(1, "B1", 4, 400, 1);
    let taken = cycle.corrects(2, fill(1, "B1", 0, 400, 1));
    assert_eq!(taken, ["B1.2 T1", "asks"]);
    assert_eq!(cycle.does(holds(0)), ["T1 FLAT_ENTRY_WORKING"]);

    cycle.enters(5);
    let bought = cycle.fills(2, "B2", 5, 400, 3);
    assert_eq!(bought, ["B2.1 T2", "T2 OPEN", "asks"]);
    assert_eq!(cycle.does(holds(5)), NOTHING);
    cycle.exits(5);
    assert_eq!(cycle.fills(3, "S2", -5, 420, 4), ["S2.1 T2", "asks"]);
    let flat = ["T2 FLAT_PENDING_FINAL", "R1.0 T2 PROVISIONAL 100 - 0 = 100"];
    assert_eq!(cycle.does(holds(0)), flat);

    // A new execution of its own order opens the trade again like any other.
    let bought = cycle.fills(1, "B3", 4, 400, 5);
    assert_eq!(bought[..2], ["B3.1 T1", "T1 OPEN"]);
}
