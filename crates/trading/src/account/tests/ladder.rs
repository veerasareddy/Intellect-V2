//! The stop ladder through the one entry of the account (08 §Stop ladder): a test for each row that
//! M1-31 builds. What holds it back is in `held`.
//!
//! Every trade here buys at 1.20. A bid of 0.50 is 60 % below that, and the first limit of the exit
//! is two steps of one cent below the bid.

use super::hold::{OTHER_CONTRACT, PROTECTION};
use super::ledger::{SECOND, heard_of, is_correction, told_of};
use super::others::{owners_sell, sale};
use super::protection::manual_of;
use super::trade::{NOTHING, fill, in_contract};
use super::*;
use intellect_core::enums::WealthPlan;
use intellect_core::event::{OrderReplaceRequested, ProtectionChanged};
use intellect_core::market_types::{FeedEpoch, QuoteSide, Timed};
use intellect_core::trading_types::{LadderState, ProtectionState, StandingExits, TradeState};

pub(super) const MINUTE: i64 = 60_000 * MS;

/// An account, and what its records say in short about its orders and its first exit.
pub(super) struct Leaving {
    pub(super) desk: Desk,
    /// As they are created: the first one is number 1.
    pub(super) orders: Vec<OrderId>,
    /// The records whose command has not left, the oldest first.
    pub(super) held: Vec<EventId>,
    /// Where the exit stood after the last step.
    stood: Option<String>,
    said: Vec<ProtectionChanged>,
    pub(super) lowered: Vec<OrderReplaceRequested>,
}

pub(super) fn bid_of(cents: i64, source_ts: Option<TsNs>, recv_ts: TsNs) -> Quote {
    let value = QuoteSide {
        price: px(cents),
        size: None,
    };
    let bid = Timed {
        value,
        source_ts,
        recv_ts,
        epoch: FeedEpoch(1),
        seq: None,
    };
    Quote {
        bid: Some(bid),
        ask: None,
    }
}

impl Leaving {
    pub(super) fn new() -> Self {
        Self {
            desk: Desk::new(),
            orders: Vec::new(),
            held: Vec::new(),
            stood: None,
            said: Vec::new(),
            lowered: Vec::new(),
        }
    }

    pub(super) fn copy(&self) -> Self {
        Self {
            desk: self.desk.copy(),
            orders: self.orders.clone(),
            held: self.held.clone(),
            stood: self.stood.clone(),
            said: self.said.clone(),
            lowered: self.lowered.clone(),
        }
    }

    /// Holds so many contracts that nothing protects, and its entry is for more when `ordered` is.
    /// The entry is order number 1.
    pub(super) fn holding(held: i64, ordered: u32) -> Self {
        let mut trade = Self::new();
        trade.enters(ordered, None);
        trade.fills(1, "A", held);
        trade
    }

    /// Holds so many, and their target sell works. It is order number 2.
    pub(super) fn covered(held: i64, ordered: u32) -> Self {
        let mut trade = Self::new();
        trade.enters(ordered, Some(250_000));
        trade.fills(1, "A", held);
        trade.leaves();
        trade.works(2, 0);
        trade
    }

    /// Holds 10 contracts, and the first order of the exit works at 0.48. It is order number 2.
    pub(super) fn at_the_first_rung() -> Self {
        let mut trade = Self::holding(10, 10);
        trade.bids(50);
        assert_eq!(trade.stops(), ["sell 10 at 0.48", "RUNG0"]);
        trade.arrives(2);
        trade
    }

    /// The same up to this rung: the bid falls by a cent before each step.
    pub(super) fn at_rung(number: i64) -> Self {
        let mut trade = Self::at_the_first_rung();
        for step in 1..=number {
            trade.bids(50 - step);
            let lowered = format!("lower 2 to 10 at 0.{}", 48 - step);
            let next = format!("RUNG{step}");
            assert_eq!(trade.waits(RUNG_INTERVAL), [lowered, next]);
            assert_eq!(trade.leaves(), NOTHING);
            assert_eq!(trade.has_changed(2, 10, 48 - step), NOTHING);
        }
        trade
    }

    /// Holds 10 contracts, and their market order works. It is order number 2.
    pub(super) fn at_the_market() -> Self {
        let mut trade = Self::holding(10, 10);
        assert_eq!(trade.stops(), ["sell 10 at the market", "MKT"]);
        trade.arrives(2);
        trade
    }

    /// The same, and nobody knows whether the market order is at the venue.
    pub(super) fn unsure_of_the_market_order() -> Self {
        let mut trade = Self::holding(10, 10);
        trade.stops();
        trade.leaves();
        let held = ["HELD ROUND_PAUSE MARKET_SELL_REFUSED_LIVE_SELL"];
        assert_eq!(trade.waits(ACK_TIMEOUT), held);
        trade
    }

    /// The first rung has sold 2 of 10 when it comes out that the target had sold all of them, so 2
    /// too many are sold. The rung is order number 3, and its cancel has left.
    pub(super) fn short() -> Self {
        let mut trade = Self::covered(10, 10);
        trade.bids(50);
        trade.stops();
        trade.leaves();
        trade.is_cancelled(2, 0);
        trade.arrives(3);
        trade.fills(3, "S", 2);
        assert_eq!(trade.fills(2, "T", 10), ["cancel 3 EXCESS_RULE"]);
        trade.leaves();
        trade
    }

    pub(super) fn enters(&mut self, qty: u32, target: Option<i64>) {
        self.does(entry(manual_of(qty, target)));
        self.arrives(self.orders.len());
    }

    /// The command that was decided first leaves, and the venue has this order.
    pub(super) fn arrives(&mut self, number: usize) {
        assert_eq!(self.held.len(), 1);
        self.leaves();
        self.works(number, 0);
    }

    pub(super) fn trade(&self) -> TradeId {
        self.order(1).created().trade_id
    }

    /// A second trade holds 10 of another contract. Its entry is order number 2.
    fn holds_another_contract(&mut self) {
        let mut intent = manual_of(10, None);
        let Entry::Manual { ticket, .. } = &mut intent.entry else {
            panic!("{intent:?}");
        };
        ticket.contract = OTHER_CONTRACT.parse().unwrap();
        self.does(entry(intent));
        self.arrives(2);
        self.does(heard_of(ExecutionReport {
            contract: in_contract(OTHER_CONTRACT),
            ..fill(2, "B", 10, 120, 1)
        }));
    }

    /// A stop exit of that second trade is decided.
    pub(super) fn stops_the_other(&mut self) -> Vec<String> {
        self.does(What::StopExit {
            trade_id: self.order(2).created().trade_id,
            stop: StopExit::HardStop,
            record: None,
        })
    }

    /// A stop exit of the first trade is decided.
    pub(super) fn stops(&mut self) -> Vec<String> {
        self.exits_by(StopExit::HardStop)
    }

    pub(super) fn exits_by(&mut self, stop: StopExit) -> Vec<String> {
        let trade_id = self.trade();
        self.does(What::StopExit {
            trade_id,
            stop,
            record: None,
        })
    }

    /// A bid of this moment.
    pub(super) fn bids(&mut self, cents: i64) -> Vec<String> {
        let now = TsNs(START + self.desk.now);
        self.quotes(bid_of(cents, Some(now), now))
    }

    pub(super) fn quotes(&mut self, quote: Quote) -> Vec<String> {
        let contract = CONTRACT.parse().unwrap();
        self.does(What::Quote { contract, quote })
    }

    pub(super) fn does(&mut self, what: What) -> Vec<String> {
        let step = self.desk.step(what);
        self.reads(&step)
    }

    /// The command that was decided first leaves.
    pub(super) fn leaves(&mut self) -> Vec<String> {
        let record = self.held.remove(0);
        self.does(What::Release(record))
    }

    /// The command that was decided last leaves. Those before it are for orders that have ended.
    pub(super) fn last_leaves(&mut self) -> Vec<String> {
        self.held.drain(..self.held.len() - 1);
        self.leaves()
    }

    /// The command that was decided first may not leave.
    pub(super) fn withdraws(&mut self, reason: Reason) -> Vec<String> {
        let record = self.held.remove(0);
        self.does(What::Withdraw { record, reason })
    }

    pub(super) fn order(&self, number: usize) -> &Order {
        self.desk.account.order(self.orders[number - 1]).unwrap()
    }

    /// The order fills at 1.20 when it buys, and at 0.48 when it sells.
    pub(super) fn fills(&mut self, number: usize, id: &str, qty: i64) -> Vec<String> {
        let (qty, cents) = match self.order(number).created().terms.side {
            Side::Buy => (qty, 120),
            Side::Sell => (-qty, 48),
        };
        let number = number.try_into().unwrap();
        self.does(heard_of(fill(number, id, qty, cents, 1)))
    }

    /// The venue takes back an execution of the entry.
    pub(super) fn takes_back(&mut self, id: &str, qty: i64) -> Vec<String> {
        let mistake = ExecutionReport {
            qty: Qty::new(0),
            ..fill(1, id, qty, 120, 1)
        };
        self.does(heard_of(is_correction(2, mistake)))
    }

    /// The venue is asked for the order, and it works.
    pub(super) fn is_there(&mut self, number: usize, filled: i64) -> Vec<String> {
        let order_id = self.orders[number - 1];
        self.does(answered(order_id, ReportedStatus::Working, filled))
    }

    /// The engine starts again. What had not left never leaves.
    pub(super) fn restarts(&mut self) -> Vec<String> {
        self.held.clear();
        let step = self.desk.restart();
        self.reads(&step)
    }

    pub(super) fn is_said(
        &mut self,
        number: usize,
        status: ReportedStatus,
        filled: i64,
    ) -> Vec<String> {
        let order_id = self.orders[number - 1];
        self.does(told_of(report(order_id, status, filled)))
    }

    pub(super) fn works(&mut self, number: usize, filled: i64) -> Vec<String> {
        self.is_said(number, ReportedStatus::Working, filled)
    }

    pub(super) fn is_cancelled(&mut self, number: usize, filled: i64) -> Vec<String> {
        self.is_said(number, ReportedStatus::Cancelled, filled)
    }

    pub(super) fn is_rejected(&mut self, number: usize, class: RejectClass) -> Vec<String> {
        self.is_said(number, rejected(class), 0)
    }

    /// The venue shows the change of a sell in force.
    pub(super) fn has_changed(&mut self, number: usize, qty: u32, cents: i64) -> Vec<String> {
        let order_id = self.orders[number - 1];
        let terms = terms(Side::Sell, qty, cents);
        self.does(told_of(shown(order_id, ReportSource::Stream, terms, 0)))
    }

    pub(super) fn waits(&mut self, time: i64) -> Vec<String> {
        let step = self.desk.wait(time);
        // Nobody asked for anything, so what the exit could not do is nobody's answer.
        assert_eq!(step.refused, None);
        self.reads(&step)
    }

    pub(super) fn connection(&mut self, change: ConnectionChange) -> Vec<String> {
        let venue = VenueId::Ibkr;
        self.does(heard(VenueReport::Connection { venue, change }))
    }

    pub(super) fn exit(&self) -> &Exit {
        self.desk.account.exit(self.trade()).unwrap()
    }

    /// Why nobody has a price for a rung, as the exit says it.
    fn skipped(&self) -> Option<String> {
        let reason = self.exit().skipped()?;
        assert!(reason.fits_schema(), "{reason:?}");
        assert_eq!(reason.code, ReasonCode::LadderSkipped);
        let EvidenceValue::Text(missing) = &reason.evidence["missing"] else {
            panic!("{reason:?}");
        };
        Some(missing.clone())
    }

    /// Five cents to 3.00, and ten from there on (13 §2). The records do not say so.
    fn has_the_grid_of_an_index(&mut self) {
        self.desk.reads_back = false;
        let trade_id = self.trade();
        let share = self.desk.account.trades.ledger.get_mut(trade_id).unwrap();
        let tier = |below: Option<i64>, tick| TickTier {
            below: below.map(px),
            tick: px(tick),
        };
        let tiers = vec![tier(Some(300), 5), tier(None, 10)];
        share.series.tick_grid = TickGrid::new(tiers).unwrap();
    }

    pub(super) fn trade_state(&self) -> TradeState {
        let mut newest = self.desk.journal.iter().rev();
        let state = newest.find_map(|it| match &it.event {
            Event::TradeStateChanged(it) => Some(it.state.clone()),
            _ => None,
        });
        state.unwrap()
    }

    /// What one more protective sell may sell for the trade that this order has entered.
    fn room_of(&self, entry: usize) -> i64 {
        let trades = &self.desk.account.trades;
        let share = trades.ledger.get(self.order(entry).created().trade_id);
        let bound = self.desk.account.bound();
        bound.room(share.unwrap(), PROTECTION, None)
    }

    /// Where the exit stands.
    pub(super) fn stood(&self) -> &str {
        self.stood.as_deref().unwrap()
    }

    pub(super) fn protection(&self) -> &ProtectionChanged {
        self.said.last().unwrap()
    }

    pub(super) fn reads(&mut self, step: &Step) -> Vec<String> {
        let mut all: Vec<_> = step.records.iter().filter_map(|it| self.read(it)).collect();
        let exit = self.desk.account.exit(self.trade()).map(in_short);
        if exit.as_ref().is_some_and(|it| it.starts_with("HELD")) {
            assert_eq!(step.commands, []);
        }
        if exit != self.stood {
            self.stood = exit;
            all.extend(self.stood.clone());
        }
        all
    }

    fn number(&self, order_id: OrderId) -> usize {
        let at = self.orders.iter().position(|it| *it == order_id);
        at.unwrap() + 1
    }

    fn read(&mut self, record: &Record) -> Option<String> {
        match &record.event {
            Event::OrderCreated(created) => {
                self.orders.push(created.order_id);
                self.held.push(record.event_id);
                let qty = created.terms.qty;
                let is_sell = created.terms.side == Side::Sell;
                is_sell.then(|| match created.terms.price {
                    OrderPrice::Limit(limit) => format!("sell {qty} at {limit}"),
                    OrderPrice::Market => format!("sell {qty} at the market"),
                })
            }
            Event::OrderCancelRequested(wanted) if !wanted.is_wish => {
                self.held.push(record.event_id);
                let number = self.number(wanted.order_id);
                Some(format!("cancel {number} {}", wanted.cause))
            }
            Event::OrderReplaceRequested(change) => {
                self.held.push(record.event_id);
                self.lowered.push(*change);
                let OrderPrice::Limit(limit) = change.terms.price else {
                    panic!("{change:?}");
                };
                let number = self.number(change.order_id);
                Some(format!("lower {number} to {} at {limit}", change.terms.qty))
            }
            Event::OrderNotSent(not_sent) => {
                let number = self.number(not_sent.order_id);
                Some(format!("not sent {number} {}", not_sent.reason.code))
            }
            Event::ProtectionChanged(changed) => {
                self.said.push(changed.clone());
                None
            }
            _ => None,
        }
    }
}

/// The state with what it holds.
pub(super) fn in_short(exit: &Exit) -> String {
    match exit.state() {
        LadderState::Clearing { next } => format!("CLEARING {next}"),
        LadderState::Held { next, cause } => {
            assert!(cause.fits_schema(), "{cause:?}");
            format!("HELD {next} {}", cause.code)
        }
        state => state.to_string(),
    }
}

pub(super) fn rejected(class: RejectClass) -> ReportedStatus {
    ReportedStatus::Rejected {
        class,
        reason: reason(),
    }
}

/// The reason with which the trading core takes a command back whose record is not durable in time.
pub(super) fn no_record() -> Reason {
    let contract = EvidenceValue::Text(CONTRACT.to_owned());
    Reason::new(ReasonCode::NoDurableRecord, [("contract", contract)])
}

#[test]
fn t_fsm_273_a_stop_exit_ends_the_target_first_and_then_goes_out() {
    let mut trade = Leaving::covered(10, 10);
    trade.bids(50);
    assert_eq!(trade.stops(), ["cancel 2 STOP_LADDER", "CLEARING RUNG0"]);
    // Nothing new leaves while the target can fill.
    assert_eq!(trade.leaves(), NOTHING);
    assert_eq!(trade.waits(100 * MS), NOTHING);
    assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at 0.48", "RUNG0"]);
    let (exit, target) = (trade.order(3).created(), trade.order(2).created());
    let hard_stop = OrderPurpose::Exit(OrderMark::HardStop);
    assert_eq!(exit.purpose, hard_stop);
    assert_eq!(exit.contract, target.contract);
    assert_eq!(exit.trade_id, target.trade_id);
    assert_eq!(exit.reservation, usd(0));
}

#[test]
fn the_order_of_an_exit_has_the_wealth_plan_of_its_entry() {
    let mut intent = manual_of(10, None);
    let Entry::Manual { ticket, .. } = &mut intent.entry else {
        panic!("{intent:?}");
    };
    ticket.wealth_plan = Some(WealthPlan::Wm235k);
    let mut trade = Leaving::new();
    trade.does(entry(intent));
    trade.arrives(1);
    trade.fills(1, "A", 10);
    trade.stops();
    let plan = trade.order(2).created().wealth_plan;
    assert_eq!(plan, Some(WealthPlan::Wm235k));
}

/// Nothing rests, so there is nothing to wait for (13 §5).
#[test]
fn t_fsm_273_without_a_sell_the_order_goes_out_in_the_same_step() {
    for stop in [
        StopExit::HardStop,
        StopExit::MaxHold,
        StopExit::StaleSellRescue,
        StopExit::LiquidationWindow,
    ] {
        let mut trade = Leaving::holding(4, 10);
        trade.bids(50);
        assert_eq!(trade.exits_by(stop), ["sell 4 at 0.48", "RUNG0"]);
        let mark = stop.to_string().parse().unwrap();
        assert_eq!(trade.order(2).created().purpose, OrderPurpose::Exit(mark));
        assert_eq!(
            (trade.exit().stop(), trade.exit().decided_by()),
            (Some(stop), None)
        );
    }
}

#[test]
fn t_fsm_273_an_exit_runs_once_and_starts_again_when_it_is_done() {
    let mut trade = Leaving::at_the_first_rung();
    let first = trade.desk.journal[0].event_id;
    let again = What::StopExit {
        trade_id: trade.trade(),
        stop: StopExit::MaxHold,
        record: Some(first),
    };
    assert_eq!(trade.does(again), NOTHING);
    assert_eq!(trade.stops(), NOTHING);
    assert_eq!(trade.exit().stop(), Some(StopExit::HardStop));
    assert_eq!(trade.exit().decided_by(), None);

    // The entry fills further after the first exit has closed the position.
    let mut trade = Leaving::holding(4, 10);
    trade.bids(50);
    trade.stops();
    trade.arrives(2);
    assert_eq!(trade.fills(2, "S", 4), ["DONE"]);
    assert_eq!(trade.fills(1, "B", 2), NOTHING);
    let trade_id = trade.trade();
    let record = Some(first);
    let stop = StopExit::MaxHold;
    let again = What::StopExit {
        trade_id,
        stop,
        record,
    };
    assert_eq!(trade.does(again), ["sell 2 at 0.48", "RUNG0"]);
    assert_eq!(trade.exit().stop(), Some(StopExit::MaxHold));
    assert_eq!(trade.exit().decided_by(), Some(first));
}

/// The contract's session is open, and something is held.
#[test]
fn t_fsm_273_no_exit_starts_without_a_position_or_a_session() {
    let mut trade = Leaving::new();
    trade.enters(10, None);
    assert_eq!(trade.stops(), NOTHING);
    assert_eq!(trade.fills(1, "A", 4), NOTHING);

    let mut between = trade.copy();
    between.desk.closed = Some(Closed {
        ended: None,
        next_open: None,
    });
    assert_eq!(between.stops(), NOTHING);
    between.desk.closed = None;
    assert_eq!(between.waits(SECOND), NOTHING);

    let mut last = trade.copy();
    last.desk.now = CLOSE;
    assert_eq!(last.stops(), NOTHING);
    let mut before = trade.copy();
    before.desk.now = CLOSE - 1;
    assert_eq!(before.stops(), ["sell 4 at the market", "MKT"]);

    let unknown = TradeId::draw(&mut SeededIds::new(9), TsNs(START)).unwrap();
    let step = trade.desk.step(What::StopExit {
        trade_id: unknown,
        stop: StopExit::HardStop,
        record: None,
    });
    assert_eq!(step, not_done(Refusal::NoTrade(unknown)));
}

/// An exit that is decided is EXIT_MODE for the protection from then on, and the trade is exiting,
/// whatever becomes of the orders (T-FSM-013, T-FSM-053).
#[test]
fn t_fsm_273_the_protection_and_the_trade_say_at_once_that_the_exit_stands() {
    let mut trade = Leaving::covered(10, 10);
    assert_eq!(trade.protection().state, ProtectionState::Covered);
    assert_eq!(trade.protection().exits, StandingExits::default());
    trade.bids(50);
    trade.stops();
    assert_eq!(trade.trade_state(), TradeState::Exiting);
    assert_eq!(trade.protection().state, ProtectionState::ExitMode);
    let hard_stop = StandingExits {
        stop: Some(StopExit::HardStop),
        flatten: false,
        limit_exit: None,
    };
    assert_eq!(trade.protection().exits, hard_stop);
    trade.leaves();
    trade.is_cancelled(2, 0);
    assert_eq!(trade.protection().state, ProtectionState::ExitMode);
    trade.arrives(3);
    assert_eq!(trade.fills(3, "S", 10), ["DONE"]);
    assert_eq!(trade.protection().state, ProtectionState::None);
    assert_eq!(trade.protection().exits, StandingExits::default());
}

/// The stop does not wait for a target that is only on its way (13 §5).
#[test]
fn t_fsm_273_a_target_that_has_not_left_ends_at_once_and_one_on_its_way_is_waited_for() {
    let mut trade = Leaving::new();
    trade.enters(10, Some(250_000));
    trade.bids(50);
    assert_eq!(trade.fills(1, "A", 10), ["sell 10 at 1.50"]);
    let mut on_its_way = trade.copy();
    let ended = "not sent 2 CANCELLED_BEFORE_SEND";
    assert_eq!(trade.stops(), [ended, "sell 10 at 0.48", "RUNG0"]);
    // Its command is gone with it.
    let record = trade.held.remove(0);
    let step = trade.desk.step(What::Release(record));
    assert_eq!(step, not_done(Refusal::NothingHeld(record)));

    on_its_way.leaves();
    assert_eq!(on_its_way.order(2).state(), OrderState::Submitting);
    assert_eq!(on_its_way.stops(), ["CLEARING RUNG0"]);
    let protection = on_its_way.protection();
    assert_eq!(protection.state, ProtectionState::ExitMode);
    assert_eq!(protection.executable_sell_qty, 10);
    assert_eq!(on_its_way.waits(RUNG_INTERVAL), NOTHING);
    assert_eq!(on_its_way.works(2, 0), ["cancel 2 STOP_LADDER"]);
    assert_eq!(on_its_way.leaves(), NOTHING);
    // Two of it were sold before the cancel came.
    assert_eq!(on_its_way.fills(2, "S", 2), NOTHING);
    let next = ["sell 8 at 0.48", "RUNG0"];
    assert_eq!(on_its_way.is_cancelled(2, 2), next);
}

#[test]
fn t_fsm_068_the_limit_is_two_steps_below_the_bid_and_never_above_the_one_before() {
    // At a venue that cannot change an order in place.
    let mut trade = Leaving::at_the_first_rung();
    trade.desk.capabilities.replace_mode = ReplaceMode::CancelThenPlace;
    trade.bids(49);
    let cleared = ["cancel 2 STOP_LADDER", "CLEARING RUNG1"];
    assert_eq!(trade.waits(RUNG_INTERVAL), cleared);
    trade.leaves();
    // The bid rises before the first order is dead.
    trade.bids(60);
    assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at 0.48", "RUNG1"]);

    trade.arrives(3);
    trade.bids(45);
    trade.waits(RUNG_INTERVAL);
    trade.leaves();
    trade.bids(40);
    assert_eq!(trade.is_cancelled(3, 0), ["sell 10 at 0.38", "RUNG2"]);
}

/// 13 §1: the quantity left, or the room when that is smaller.
#[test]
fn t_fsm_068_an_order_is_for_the_room_when_that_is_smaller() {
    let mut trade = Leaving::holding(10, 10);
    trade.bids(50);
    trade.does(owners_sell("501", 3));
    assert_eq!(trade.stops(), ["sell 7 at 0.48", "RUNG0"]);
    // A change in place is for no more than that either.
    trade.arrives(2);
    trade.bids(48);
    let lowered = ["lower 2 to 7 at 0.46", "RUNG1"];
    assert_eq!(trade.waits(RUNG_INTERVAL), lowered);

    // One contract is room.
    let mut trade = Leaving::at_the_first_rung();
    let ended = trade.does(owners_sell("501", 9));
    assert_eq!(ended, ["cancel 2 EXCESS_RULE"]);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 1 at 0.48", "RUNG0"]);
}

/// The bid of another contract says nothing. One that came before a trade was in the contract
/// prices a rung all the same: whether a bid is qualified is a fact of the market (ADR-0060).
#[test]
fn t_fsm_068_an_exit_goes_by_the_bid_of_its_own_contract() {
    let bids_there = |trade: &mut Leaving| {
        trade.does(What::Quote {
            contract: OTHER_CONTRACT.parse().unwrap(),
            quote: bid_of(90, None, TsNs(START + trade.desk.now)),
        })
    };
    let mut trade = Leaving::holding(10, 10);
    bids_there(&mut trade);
    trade.holds_another_contract();
    let mut late = trade.copy();
    assert_eq!(late.stops_the_other(), ["sell 10 at 0.88"]);

    bids_there(&mut trade);
    assert_eq!(trade.stops(), ["sell 10 at the market", "MKT"]);
    assert_eq!(trade.stops_the_other(), ["sell 10 at 0.88"]);
}

/// The steps of the contract say where a limit may lie.
#[test]
fn t_fsm_068_the_limit_goes_down_to_a_step_of_the_contract() {
    // Five cents below 3.00, and ten from there on.
    for (bid, limit) in [
        (290, "2.80"),
        (299, "2.85"),
        (300, "2.80"),
        (310, "2.90"),
        (319, "2.95"),
        (320, "3.00"),
        (327, "3.00"),
        (330, "3.10"),
        (11, "0"),
    ] {
        let mut trade = Leaving::holding(10, 10);
        trade.has_the_grid_of_an_index();
        trade.bids(bid);
        let expected = if limit == "0" {
            "sell 10 at the market".to_owned()
        } else {
            format!("sell 10 at {limit}")
        };
        assert_eq!(trade.stops()[0], expected, "{bid}");
    }
}

/// A bid of 0.50 for so many contracts.
fn sized(size: i64, trade: &Leaving) -> Quote {
    let mut quote = bid_of(50, None, TsNs(START + trade.desk.now));
    quote.bid.as_mut().unwrap().value.size = Some(Qty::new(size));
    quote
}

#[test]
fn t_fsm_069_without_a_fresh_bid_the_market_order_goes_out_at_once() {
    let none: fn(&mut Leaving) = |_| {};
    let withdrawn: fn(&mut Leaving) = |trade| {
        trade.bids(50);
        trade.quotes(Quote::default());
    };
    let old: fn(&mut Leaving) = |trade| {
        trade.bids(50);
        trade.waits(EXEC + 1);
    };
    // The time of the provider counts, and one after the receipt makes nothing younger.
    let old_at_the_provider: fn(&mut Leaving) = |trade| {
        trade.waits(MINUTE);
        let now = START + trade.desk.now;
        trade.quotes(bid_of(50, Some(TsNs(now - EXEC - 1)), TsNs(now)));
    };
    let from_the_future: fn(&mut Leaving) = |trade| {
        trade.waits(MINUTE);
        let now = START + trade.desk.now;
        trade.quotes(bid_of(50, Some(TsNs(now)), TsNs(now - EXEC - 1)));
    };
    // The clock of the engine has been set back since then, so nobody knows how old it is.
    let of_another_time: fn(&mut Leaving) = |trade| {
        let later = START + trade.desk.now + EXEC + 1;
        trade.quotes(bid_of(50, None, TsNs(later)));
    };
    // Nobody buys for it (11 §3a), and it takes the place of the bid before it.
    let without_a_size: fn(&mut Leaving) = |trade| {
        trade.bids(50);
        trade.quotes(sized(0, trade));
    };
    let all = [
        none,
        withdrawn,
        without_a_size,
        old,
        old_at_the_provider,
        from_the_future,
        of_another_time,
    ];
    for (case, before) in all.into_iter().enumerate() {
        let mut trade = Leaving::holding(10, 10);
        before(&mut trade);
        let market = ["sell 10 at the market", "MKT"];
        assert_eq!(trade.stops(), market, "case {case}");
        assert_eq!(trade.skipped().as_deref(), Some("NO_FRESH_BID"));
        assert_eq!(trade.exit().not_closed(), None);
    }
    // One contract is a bid.
    let mut trade = Leaving::holding(10, 10);
    trade.quotes(sized(1, &trade));
    assert_eq!(trade.stops(), ["sell 10 at 0.48", "RUNG0"]);
    // One of exactly the age of `md.exec_quote_max_age_ms` prices a rung, by the receipt when the
    // provider names no time (REQ-MD-015, ADR-0060).
    let mut trade = Leaving::holding(10, 10);
    let now = TsNs(START + trade.desk.now);
    trade.quotes(bid_of(50, None, now));
    trade.waits(EXEC);
    assert_eq!(trade.stops(), ["sell 10 at 0.48", "RUNG0"]);
    assert_eq!(trade.skipped(), None);
}

#[test]
fn t_fsm_069_without_a_valid_price_the_market_order_goes_out_at_once() {
    for bid in [2, 1, 0] {
        let mut trade = Leaving::holding(10, 10);
        trade.bids(bid);
        assert_eq!(trade.stops(), ["sell 10 at the market", "MKT"], "{bid}");
        assert_eq!(trade.skipped().as_deref(), Some("NO_VALID_RUNG_PRICE"));
    }
    let mut trade = Leaving::holding(10, 10);
    trade.bids(3);
    assert_eq!(trade.stops(), ["sell 10 at 0.01", "RUNG0"]);
}

#[test]
fn t_fsm_274_the_market_order_is_for_the_quantity_left_or_the_room() {
    let mut trade = Leaving::at_rung(3);
    trade.fills(2, "S", 3);
    let last = ["cancel 2 STOP_LADDER", "CLEARING MKT"];
    assert_eq!(trade.waits(RUNG_INTERVAL), last);
    trade.leaves();
    assert_eq!(trade.fills(2, "T", 1), NOTHING);
    let market = ["sell 6 at the market", "MKT"];
    assert_eq!(trade.is_cancelled(2, 4), market);
    let created = trade.order(3).created();
    assert_eq!(created.purpose, OrderPurpose::Exit(OrderMark::HardStop));
    assert_eq!(created.terms.time_in_force, TimeInForce::Day);

    let mut trade = Leaving::holding(10, 10);
    trade.does(owners_sell("501", 3));
    assert_eq!(trade.stops(), ["sell 7 at the market", "MKT"]);

    // The time of a rung is not one of the market order.
    let mut trade = Leaving::at_the_market();
    assert_eq!(trade.waits(MINUTE), NOTHING);
}

/// L-19: a market sell went out beside a target that could still fill, and more was sold than was
/// held. Whatever the target says, the market order waits until it is dead.
#[test]
fn t_l_019_no_market_sell_leaves_while_another_sell_can_still_fill() {
    let mut trade = Leaving::covered(10, 10);
    // Without a bid the exit goes to the market at once.
    assert_eq!(trade.stops(), ["cancel 2 STOP_LADDER", "CLEARING RUNG0"]);
    trade.leaves();
    assert_eq!(trade.is_said(2, ReportedStatus::CancelRefused, 0), NOTHING);
    assert_eq!(trade.is_there(2, 0), NOTHING);
    assert_eq!(trade.waits(RUNG_INTERVAL), ["cancel 2 STOP_LADDER"]);
    trade.leaves();
    let unknown = ["HELD RUNG0 MARKET_SELL_REFUSED_LIVE_SELL"];
    assert_eq!(trade.waits(ACK_TIMEOUT), unknown);
    assert_eq!(trade.fills(2, "S", 4), NOTHING);
    assert_eq!(trade.waits(MINUTE), NOTHING);
    let cancelled = answered(trade.orders[1], ReportedStatus::Cancelled, 4);
    let market = ["sell 6 at the market", "MKT"];
    assert_eq!(trade.does(cancelled), market);
    let sells = trade.desk.account.orders.sells();
    assert_eq!(sells.map(|it| i64::from(it.open_qty())).sum::<i64>(), 6);
}

/// The order works on in place, and the change carries the mark of the exit.
#[test]
fn t_fsm_070_a_lower_bid_lowers_the_first_order_in_place() {
    let mut trade = Leaving::at_the_first_rung();
    trade.bids(49);
    assert_eq!(trade.waits(RUNG_INTERVAL - 1), NOTHING);
    let lowered = ["lower 2 to 10 at 0.47", "RUNG1"];
    assert_eq!(trade.waits(1), lowered);
    assert_eq!(trade.lowered[0].mark, Some(OrderMark::HardStop));
}

/// What has filled is in the whole quantity of the order (08 §Order).
#[test]
fn t_fsm_070_a_change_is_for_what_has_filled_and_what_is_left() {
    let mut trade = Leaving::holding(4, 10);
    trade.bids(50);
    trade.stops();
    trade.arrives(2);
    trade.fills(2, "S", 1);
    trade.fills(1, "B", 2);
    trade.bids(49);
    let lowered = ["lower 2 to 6 at 0.47", "RUNG1"];
    assert_eq!(trade.waits(RUNG_INTERVAL), lowered);

    // An execution is taken back in the moment in which the time is over. Until the venue has
    // answered, the order is for more than is held, so it is ended too.
    let mut trade = Leaving::holding(4, 10);
    trade.fills(1, "B", 6);
    trade.bids(50);
    trade.stops();
    trade.arrives(2);
    trade.bids(49);
    trade.desk.now += RUNG_INTERVAL;
    let lowered = ["lower 2 to 4 at 0.47", "cancel 2 EXCESS_RULE", "RUNG1"];
    assert_eq!(trade.takes_back("B", 6), lowered);
}

/// 08, "Events that change no step": the engine cancels it by itself. The next step waits for its
/// end and that of the order that works, also when the bid has not fallen.
#[test]
fn t_fsm_312_a_sell_that_comes_back_is_cleared_by_the_next_step() {
    for bid in [50, 49] {
        let mut trade = Leaving::covered(4, 10);
        trade.bids(50);
        trade.stops();
        trade.leaves();
        assert_eq!(trade.is_cancelled(2, 0), ["sell 4 at 0.48", "RUNG0"]);
        trade.arrives(3);
        trade.fills(1, "B", 5);
        // Both are within the 9 that are held.
        assert_eq!(trade.works(2, 0), ["cancel 2 CAME_BACK"]);
        trade.bids(bid);
        let clears = ["cancel 3 STOP_LADDER", "CLEARING RUNG1"];
        assert_eq!(trade.waits(RUNG_INTERVAL), clears);
        trade.leaves();
        trade.leaves();
        assert_eq!(trade.is_cancelled(3, 0), NOTHING);
        let next = format!("sell 9 at 0.{}", bid - 2);
        assert_eq!(trade.is_cancelled(2, 0), [&*next, "RUNG1"]);
    }
}

/// The same table: after a round no order of a step rests, so nothing follows from it.
#[test]
fn t_fsm_312_a_sell_that_comes_back_changes_nothing_after_the_round() {
    for (class, end) in [
        (RejectClass::Temporary, "ROUND_PAUSE"),
        (RejectClass::Permanent, "ENDED"),
    ] {
        let mut trade = Leaving::at_the_market();
        assert_eq!(trade.is_rejected(2, class), [end]);
        assert_eq!(trade.works(2, 0), ["cancel 2 CAME_BACK"]);
        assert_eq!(trade.leaves(), NOTHING);
        // Nobody knows what became of it.
        assert_eq!(trade.waits(ACK_TIMEOUT), NOTHING);
        assert_eq!(trade.stood(), end);

        // The target had sold everything after all, while the market order works again. The exit
        // is over when that one is too.
        let mut trade = Leaving::covered(10, 10);
        trade.stops();
        trade.leaves();
        trade.is_cancelled(2, 0);
        trade.arrives(3);
        assert_eq!(trade.is_rejected(3, class), [end]);
        trade.works(3, 0);
        trade.leaves();
        trade.fills(2, "S", 10);
        assert_eq!(trade.stood(), end);
        assert_eq!(trade.is_cancelled(3, 0), ["DONE"]);
    }
}

#[test]
fn t_fsm_070_a_bid_that_is_not_lower_leaves_the_first_order_as_it_is() {
    for bid in [50, 51, 90] {
        let mut trade = Leaving::at_the_first_rung();
        trade.bids(bid);
        assert_eq!(trade.waits(RUNG_INTERVAL), ["RUNG1"], "{bid}");
        assert_eq!(trade.held, []);
    }
    // Neither does an order wait for its answer when nothing has to be lowered.
    let mut trade = Leaving::holding(10, 10);
    trade.bids(50);
    trade.stops();
    trade.leaves();
    assert_eq!(trade.waits(RUNG_INTERVAL), ["RUNG1"]);
}

/// The bid is no longer known, or too low: the first order goes, and the market order after it.
#[test]
fn t_fsm_070_without_a_price_the_first_order_makes_room_for_the_market_order() {
    let gone: fn(&mut Leaving) = |trade| {
        trade.quotes(Quote::default());
    };
    let too_low: fn(&mut Leaving) = |trade| {
        trade.bids(2);
    };
    for (missing, falls) in [("NO_FRESH_BID", gone), ("NO_VALID_RUNG_PRICE", too_low)] {
        let mut trade = Leaving::at_the_first_rung();
        falls(&mut trade);
        let cleared = ["cancel 2 STOP_LADDER", "CLEARING RUNG1"];
        assert_eq!(trade.waits(RUNG_INTERVAL), cleared);
        trade.leaves();
        let market = ["sell 10 at the market", "MKT"];
        assert_eq!(trade.is_cancelled(2, 0), market);
        assert_eq!(trade.skipped().as_deref(), Some(missing));
    }
}

/// Where the venue cannot change an order, or while the last change has no answer, the order ends
/// and another one comes.
#[test]
fn t_fsm_070_what_cannot_be_lowered_in_place_is_replaced() {
    let elsewhere: fn() -> Leaving = || {
        let mut trade = Leaving::at_the_first_rung();
        trade.desk.capabilities.replace_mode = ReplaceMode::CancelThenPlace;
        trade
    };
    // The order has no answer yet, so it takes no change.
    let on_its_way: fn() -> Leaving = || {
        let mut trade = Leaving::holding(10, 10);
        trade.bids(50);
        trade.stops();
        trade.leaves();
        trade
    };
    let mut trade = elsewhere();
    trade.bids(49);
    let cleared = ["cancel 2 STOP_LADDER", "CLEARING RUNG1"];
    assert_eq!(trade.waits(RUNG_INTERVAL), cleared);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at 0.47", "RUNG1"]);

    let mut trade = on_its_way();
    trade.bids(49);
    assert_eq!(trade.waits(RUNG_INTERVAL), ["CLEARING RUNG1"]);
    assert_eq!(trade.works(2, 0), ["cancel 2 STOP_LADDER"]);

    // One that has not even left ends at once.
    let mut trade = Leaving::holding(10, 10);
    trade.bids(50);
    trade.stops();
    trade.bids(49);
    let ended = "not sent 2 CANCELLED_BEFORE_SEND";
    let next = [ended, "sell 10 at 0.47", "RUNG1"];
    assert_eq!(trade.waits(RUNG_INTERVAL), next);
}

/// The next two steps are like the first one.
#[test]
fn t_fsm_071_the_second_order_is_lowered_kept_or_replaced() {
    steps_on_from(1);
}

#[test]
fn t_fsm_072_the_third_order_is_lowered_kept_or_replaced() {
    steps_on_from(2);
}

fn steps_on_from(number: i64) {
    let next = format!("RUNG{}", number + 1);
    let mut trade = Leaving::at_rung(number);
    trade.bids(40);
    assert_eq!(trade.waits(RUNG_INTERVAL - 1), NOTHING);
    let lowered = ["lower 2 to 10 at 0.38".to_owned(), next.clone()];
    assert_eq!(trade.waits(1), lowered);

    // The bid stands where it was.
    let mut trade = Leaving::at_rung(number);
    assert_eq!(trade.waits(RUNG_INTERVAL), std::slice::from_ref(&next));

    // The change that brought it here has no answer.
    let mut trade = Leaving::at_rung(number - 1);
    trade.bids(45);
    trade.waits(RUNG_INTERVAL);
    trade.leaves();
    trade.bids(40);
    let cleared = format!("CLEARING {next}");
    assert_eq!(trade.waits(RUNG_INTERVAL), [cleared]);
}

/// A change that the venue has not settled can hold, so the next price is below that one or the
/// order stays as it is (08 §Order, "An unsettled change").
#[test]
fn t_fsm_071_an_open_change_counts_as_the_step_before() {
    let mut trade = Leaving::at_the_first_rung();
    trade.bids(45);
    let lowered = ["lower 2 to 10 at 0.43", "RUNG1"];
    assert_eq!(trade.waits(RUNG_INTERVAL), lowered);
    let mut never_left = trade.copy();
    trade.leaves();
    trade.bids(47);
    assert_eq!(trade.waits(RUNG_INTERVAL), ["RUNG2"]);

    // One that was taken back never held, but it was asked for.
    assert_eq!(never_left.withdraws(reason()), NOTHING);
    never_left.bids(47);
    let lowered = ["lower 2 to 10 at 0.43", "RUNG2"];
    assert_eq!(never_left.waits(RUNG_INTERVAL), lowered);
}

/// The order fills at its old limit before the change to a lower one is there. The venue refuses
/// that change, and what is left still goes out no higher than it asked for. Run 1032647 of the
/// deep search came here.
#[test]
fn t_fsm_068_a_change_that_was_refused_counts_as_the_step_before() {
    let mut trade = Leaving::holding(4, 10);
    trade.bids(50);
    trade.stops();
    trade.arrives(2);
    trade.fills(1, "B", 2);
    trade.bids(45);
    let lowered = ["lower 2 to 6 at 0.43", "RUNG1"];
    assert_eq!(trade.waits(RUNG_INTERVAL), lowered);
    trade.leaves();
    trade.fills(2, "S", 4);
    trade.bids(60);
    trade.is_said(2, ReportedStatus::ChangeRefused, 4);
    let next = ["sell 2 at 0.43"];
    assert_eq!(trade.is_said(2, ReportedStatus::Filled, 4), next);
    assert_eq!(trade.stood(), "RUNG1");
}

/// An exit that starts after the last one is done is bound by none of its limits, and a target is
/// no step of it. After a restart it is the same (T-FSM-298).
#[test]
fn t_fsm_068_a_new_exit_has_no_step_before() {
    let mut trade = Leaving::holding(4, 10);
    trade.bids(30);
    trade.stops();
    trade.arrives(2);
    assert_eq!(trade.fills(2, "S", 4), ["DONE"]);
    trade.fills(1, "B", 2);
    trade.bids(50);
    assert_eq!(trade.stops(), ["sell 2 at 0.48", "RUNG0"]);

    let mut trade = Leaving::covered(10, 10);
    trade.bids(200);
    trade.stops();
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at 1.98", "RUNG0"]);
}

#[test]
fn t_fsm_073_after_the_last_step_comes_the_market_order() {
    let mut trade = Leaving::at_rung(3);
    assert_eq!(trade.waits(RUNG_INTERVAL - 1), NOTHING);
    let cleared = ["cancel 2 STOP_LADDER", "CLEARING MKT"];
    assert_eq!(trade.waits(1), cleared);
    trade.leaves();
    let market = ["sell 10 at the market", "MKT"];
    assert_eq!(trade.is_cancelled(2, 0), market);
    assert_eq!(trade.skipped(), None);
}

/// `ladder.reprices` of the receipt is obeyed. After the third one the name stays (08).
#[test]
fn t_fsm_073_the_receipt_says_how_often_the_order_is_lowered() {
    for reprices in [0, 3, 10] {
        let mut trade = Leaving::holding(10, 10);
        trade.desk.ladder = match reprices {
            0 => |_| LadderSettings {
                reprices: 0,
                ..SHIPPED
            },
            3 => |_| SHIPPED,
            _ => |_| LadderSettings {
                reprices: 10,
                ..SHIPPED
            },
        };
        trade.bids(50);
        trade.stops();
        trade.arrives(2);
        for number in 1..=reprices {
            trade.bids(50 - number);
            let lowered = format!("lower 2 to 10 at 0.{}", 48 - number);
            let mut expected = vec![lowered];
            if number <= 3 {
                expected.push(format!("RUNG{number}"));
            }
            assert_eq!(trade.waits(RUNG_INTERVAL), expected);
            trade.leaves();
            trade.has_changed(2, 10, 48 - number);
        }
        let cleared = ["cancel 2 STOP_LADDER", "CLEARING MKT"];
        assert_eq!(trade.waits(RUNG_INTERVAL), cleared, "{reprices}");
        trade.leaves();
        let market = ["sell 10 at the market", "MKT"];
        assert_eq!(trade.is_cancelled(2, 0), market);
    }
}

/// CR-117: every value comes from the version that the trade was made under, also after a restart.
/// What is saved while the exit runs changes nothing in it.
#[test]
fn t_prt_011_an_exit_goes_by_the_values_of_the_receipt() {
    const OTHERS: LadderSettings = LadderSettings {
        fresh_bid_max_age: Duration::ZERO,
        ticks_below_bid: 0,
        rung_interval: Duration::ZERO,
        reprices: 0,
    };
    for restarts in [false, true] {
        let mut trade = Leaving::holding(10, 10);
        // The version of the entry is 43.
        trade.desk.ladder = |version| match version {
            43 => LadderSettings {
                fresh_bid_max_age: Duration::from_secs(20),
                ticks_below_bid: 5,
                rung_interval: Duration::from_secs(2),
                reprices: 1,
            },
            _ => OTHERS,
        };
        if restarts {
            trade.restarts();
        }
        // The age of a bid that prices a rung is no value of the receipt (ADR-0060).
        trade.waits(20 * SECOND);
        trade.bids(50);
        assert_eq!(trade.stops(), ["sell 10 at 0.45", "RUNG0"]);
        trade.arrives(2);
        trade.bids(48);
        assert_eq!(trade.waits(2 * SECOND - 1), NOTHING);
        let lowered = ["lower 2 to 10 at 0.43", "RUNG1"];
        assert_eq!(trade.waits(1), lowered);
        trade.leaves();
        trade.has_changed(2, 10, 43);
        let cleared = ["cancel 2 STOP_LADDER", "CLEARING MKT"];
        assert_eq!(trade.waits(2 * SECOND), cleared);
        // A cancel that the venue refuses is repeated at the same pace.
        trade.leaves();
        trade.is_said(2, ReportedStatus::CancelRefused, 0);
        trade.is_there(2, 0);
        assert_eq!(trade.waits(2 * SECOND - 1), NOTHING);
        assert_eq!(trade.waits(1), ["cancel 2 STOP_LADDER"]);
    }
}

/// Whatever the venue says against the order, the market order goes out now.
#[test]
fn t_fsm_074_an_order_that_the_venue_does_not_take_is_followed_by_the_market_order() {
    let market = ["sell 10 at the market", "MKT"];
    for number in 0..=3 {
        for status in [
            rejected(RejectClass::Temporary),
            rejected(RejectClass::Unclassified),
            rejected(RejectClass::Permanent),
            ReportedStatus::Cancelled,
            ReportedStatus::Expired,
        ] {
            let mut trade = Leaving::at_rung(number);
            assert_eq!(trade.is_said(2, status.clone(), 0), market, "{status:?}");
        }
    }
    // The same before its acknowledgement.
    let mut trade = Leaving::holding(10, 10);
    trade.bids(50);
    trade.stops();
    trade.leaves();
    assert_eq!(trade.is_rejected(2, RejectClass::Temporary), market);
}

/// The venue has refused the lower price, and the order works on as it was. It goes, and the market
/// order after it.
#[test]
fn t_fsm_074_a_refused_change_leads_to_the_market_order() {
    for number in 0..=2 {
        let mut trade = Leaving::at_rung(number);
        trade.bids(30);
        trade.waits(RUNG_INTERVAL);
        trade.leaves();
        let refused = trade.is_said(2, ReportedStatus::ChangeRefused, 0);
        assert_eq!(refused, ["cancel 2 STOP_LADDER", "CLEARING MKT"]);
        trade.leaves();
        let market = ["sell 10 at the market", "MKT"];
        assert_eq!(trade.is_cancelled(2, 0), market);
    }

    // The change of another order says nothing about this one. That order gets the price that its
    // owner wants by a new one.
    let mut trade = Leaving::at_the_first_rung();
    trade.enters(4, Some(250_000));
    trade.fills(3, "C", 4);
    trade.leaves();
    trade.works(4, 0);
    trade.does(What::Change {
        order_id: trade.orders[3],
        qty: NonZeroU32::new(4).unwrap(),
        price: OrderPrice::Limit(px(160)),
    });
    trade.leaves();
    let refused = trade.is_said(4, ReportedStatus::ChangeRefused, 0);
    assert_eq!(refused, ["cancel 4 REPLACEMENT"]);
    assert_eq!(trade.stood(), "RUNG0");
}

/// What the owner asks for has its own answer, also when a step of the exit falls together with it.
#[test]
fn the_answer_to_an_input_is_not_that_to_the_exit() {
    let mut trade = Leaving::at_the_first_rung();
    trade.bids(49);
    trade.desk.now += RUNG_INTERVAL;
    let entry = trade.orders[0];
    let step = trade.desk.step(What::Cancel {
        order_id: entry,
        cause: CancelCause::Owner,
    });
    assert_eq!(step.refused, Some(Refusal::NoOpenOrder(entry)));
    assert_eq!(trade.reads(&step), ["lower 2 to 10 at 0.47", "RUNG1"]);
}

/// Its record did not become durable in time. The bid and the quantity of now decide the next one,
/// which has a name of its own, and not in the same turn: a journal that cannot write gets one
/// question after each event and no more.
#[test]
fn t_fsm_277_an_order_whose_record_came_too_late_is_decided_again() {
    let mut trade = Leaving::holding(4, 10);
    trade.bids(50);
    trade.stops();
    let not_sent = "not sent 2 NO_DURABLE_RECORD";
    assert_eq!(trade.withdraws(no_record()), [not_sent, "CLEARING RUNG0"]);
    assert_eq!(trade.exit().not_closed(), None);
    let next = trade.fills(1, "B", 2);
    assert_eq!(next, ["sell 6 at 0.48", "RUNG0"]);
    assert_ne!(trade.orders[1], trade.orders[2]);

    // The time of the step begins anew.
    trade.arrives(3);
    trade.bids(49);
    assert_eq!(trade.waits(RUNG_INTERVAL - 1), NOTHING);
    assert_eq!(trade.waits(1), ["lower 3 to 6 at 0.47", "RUNG1"]);

    // The same at each other step.
    let mut trade = Leaving::holding(10, 10);
    trade.stops();
    let ended = trade.withdraws(no_record());
    assert_eq!(ended, [not_sent, "CLEARING MKT"]);
    let market = ["sell 10 at the market", "MKT"];
    assert_eq!(trade.waits(100 * MS), market);
    // Why it has no limit does not change with that.
    assert_eq!(trade.skipped().as_deref(), Some("NO_FRESH_BID"));
}

/// The entry has filled further, or the order was for the room only.
#[test]
fn t_fsm_283_an_order_that_has_filled_with_quantity_left_is_followed_by_one_at_the_same_step() {
    let mut trade = Leaving::holding(4, 10);
    trade.bids(50);
    trade.stops();
    trade.arrives(2);
    trade.waits(RUNG_INTERVAL);
    assert_eq!(trade.fills(1, "B", 3), NOTHING);
    assert_eq!(trade.fills(2, "S", 4), ["sell 3 at 0.48"]);
    assert_eq!(in_short(trade.exit()), "RUNG1");

    let mut trade = Leaving::holding(4, 10);
    trade.stops();
    trade.arrives(2);
    trade.fills(1, "B", 3);
    assert_eq!(trade.fills(2, "S", 4), ["sell 3 at the market"]);
    assert_eq!(in_short(trade.exit()), "MKT");
}

/// The price of the order that comes after is not above the one before either.
#[test]
fn t_fsm_283_the_price_does_not_rise_within_a_step() {
    let mut trade = Leaving::holding(4, 10);
    trade.bids(50);
    trade.stops();
    trade.arrives(2);
    trade.fills(1, "B", 3);
    trade.bids(70);
    assert_eq!(trade.fills(2, "S", 4), ["sell 3 at 0.48"]);
}

/// The end of the round: the wait before the next one comes with M1-90, and until then the exit
/// stands and says so.
#[test]
fn t_fsm_285_a_market_order_that_ends_with_quantity_left_ends_the_round() {
    for status in [
        rejected(RejectClass::Temporary),
        rejected(RejectClass::Unclassified),
        ReportedStatus::Cancelled,
        ReportedStatus::Expired,
    ] {
        let mut trade = Leaving::at_the_market();
        trade.fills(2, "S", 3);
        assert_eq!(trade.exit().not_closed(), None);
        assert_eq!(trade.is_said(2, status, 3), ["ROUND_PAUSE"]);
        assert_eq!(trade.exit().not_closed(), Some(NotClosed::RoundEnded));
        trade.bids(50);
        assert_eq!(trade.waits(MINUTE), NOTHING);
        assert_eq!(trade.stops(), NOTHING);
        assert_eq!(trade.protection().state, ProtectionState::ExitMode);
    }
}

/// Nobody knew for a while whether the market order was there. It is, so the round ends when it is
/// dead.
#[test]
fn t_fsm_275_the_pause_begins_when_the_market_order_can_fill_no_more() {
    let clears = ["cancel 2 STOP_LADDER", "CLEARING ROUND_PAUSE"];
    let mut trade = Leaving::unsure_of_the_market_order();
    assert_eq!(trade.is_there(2, 0), clears);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["ROUND_PAUSE"]);
    assert_eq!(trade.exit().not_closed(), Some(NotClosed::RoundEnded));
    trade.bids(50);
    assert_eq!(trade.waits(MINUTE), NOTHING);

    // The target has come back beside the market order. It is ended, also when no more could be
    // sold now.
    let mut trade = Leaving::covered(4, 20);
    trade.stops();
    trade.leaves();
    let market = ["sell 4 at the market", "MKT"];
    assert_eq!(trade.is_cancelled(2, 0), market);
    trade.arrives(3);
    trade.fills(1, "B", 6);
    trade.works(2, 0);
    trade.leaves();
    assert_eq!(trade.is_cancelled(3, 0), ["CLEARING ROUND_PAUSE"]);
    trade.does(owners_sell("501", 10));
    assert_eq!(trade.stood(), "CLEARING ROUND_PAUSE");
    assert_eq!(trade.is_cancelled(2, 0), ["ROUND_PAUSE"]);
}

/// A permanent code: Intellect does not sell this position by itself any more.
#[test]
fn t_fsm_286_a_permanent_rejection_of_the_market_order_ends_the_rounds() {
    let mut trade = Leaving::at_the_market();
    let ended = trade.is_rejected(2, RejectClass::Permanent);
    assert_eq!(ended, ["ENDED"]);
    assert_eq!(trade.exit().not_closed(), Some(NotClosed::Rejected));
    trade.bids(50);
    assert_eq!(trade.stops(), NOTHING);
    assert_eq!(trade.waits(MINUTE), NOTHING);
    // It stands on, so nothing places a target beside it.
    assert_eq!(trade.protection().state, ProtectionState::ExitMode);
}

/// A permanent code on a rung lets the market order of its round go out, and no other round.
#[test]
fn t_fsm_286_a_permanent_rejection_of_a_rung_makes_its_round_the_last_one() {
    for (class, end) in [
        (RejectClass::Permanent, "ENDED"),
        (RejectClass::Temporary, "ROUND_PAUSE"),
    ] {
        let mut trade = Leaving::at_the_first_rung();
        let market = ["sell 10 at the market", "MKT"];
        assert_eq!(trade.is_rejected(2, class), market);
        trade.arrives(3);
        assert_eq!(trade.is_cancelled(3, 0), [end]);
    }
}

/// The owner sells at the broker, so the order of the exit is too much. The excess rule ends it,
/// and the exit goes on at the same step for what is left.
#[test]
fn t_fsm_301_an_order_that_the_excess_rule_ends_is_followed_by_one_for_what_is_left() {
    for (mut trade, step, price) in [
        (Leaving::at_the_first_rung(), "RUNG0", "0.48"),
        (Leaving::at_rung(2), "RUNG2", "0.46"),
        (Leaving::at_the_market(), "MKT", "the market"),
    ] {
        let excess = trade.does(owners_sell("501", 4));
        assert_eq!(excess, ["cancel 2 EXCESS_RULE"]);
        assert_eq!(trade.leaves(), [format!("CLEARING {step}")]);
        let next = [format!("sell 6 at {price}"), step.to_owned()];
        assert_eq!(trade.is_cancelled(2, 0), next);
    }
    // One that has not left ends at once.
    let mut trade = Leaving::holding(10, 10);
    trade.bids(50);
    trade.stops();
    let excess = trade.does(owners_sell("501", 4));
    assert_eq!(excess, ["not sent 2 CANCELLED_BEFORE_SEND"]);
    assert_eq!(trade.waits(100 * MS), ["sell 6 at 0.48"]);
    assert_eq!(trade.stood(), "RUNG0");
}

#[test]
fn t_fsm_075_a_flat_position_ends_the_exit_when_no_sell_can_fill() {
    // While an order of it works.
    for mut trade in [
        Leaving::at_the_first_rung(),
        Leaving::at_rung(3),
        Leaving::at_the_market(),
    ] {
        assert_eq!(trade.fills(2, "S", 9), NOTHING);
        assert_eq!(trade.fills(2, "T", 1), ["DONE"]);
        assert_eq!(trade.exit().not_closed(), None);
        assert_eq!(trade.waits(MINUTE), NOTHING);
        // It has been told, and nothing of it is kept.
        assert!(trade.desk.account.exit(trade.trade()).is_none());
    }
    // More was sold than was held.
    let mut trade = Leaving::short();
    assert_eq!(trade.is_cancelled(3, 2), ["DONE"]);
    trade.waits(SECOND);
    assert!(trade.desk.account.exit(trade.trade()).is_none());
    // While it clears: the target has sold everything before its cancel came.
    let mut trade = Leaving::covered(10, 10);
    trade.stops();
    trade.leaves();
    assert_eq!(trade.fills(2, "S", 10), ["DONE"]);
    // After the round, and after the last one: the executions come later than the end.
    for (class, end) in [
        (RejectClass::Temporary, "ROUND_PAUSE"),
        (RejectClass::Permanent, "ENDED"),
    ] {
        let mut trade = Leaving::at_the_market();
        assert_eq!(trade.is_rejected(2, class), [end]);
        assert_eq!(trade.fills(2, "S", 10), ["DONE"]);
    }
}

/// The venue takes the purchase back, so nothing is held, and a sell can still fill. That one is
/// ended first.
#[test]
fn t_fsm_075_a_sell_beside_a_flat_position_is_ended_before_the_exit_is_done() {
    let mut trade = Leaving::covered(4, 4);
    trade.stops();
    trade.leaves();
    assert_eq!(trade.takes_back("A", 4), NOTHING);
    assert_eq!(trade.is_cancelled(2, 0), ["DONE"]);

    let mut trade = Leaving::holding(4, 4);
    trade.stops();
    trade.arrives(2);
    let excess = trade.takes_back("A", 4);
    assert_eq!(excess, ["cancel 2 EXCESS_RULE"]);
    assert_eq!(trade.leaves(), ["CLEARING ROUND_PAUSE"]);
    assert_eq!(trade.is_cancelled(2, 0), ["DONE"]);
}

/// 13 §1: a protective sell of another trade in the contract leaves an exit the room for all that
/// it still has to sell, from the decision on, also while the exit has no order. An exit that
/// Intellect has given up takes none.
#[test]
fn an_exit_that_runs_keeps_its_room_before_the_protection_of_another_trade() {
    // Each trade holds 4 contracts, and the owner has sold 2 of the 8 at the broker.
    let two = || {
        let mut trade = Leaving::holding(4, 4);
        trade.enters(4, None);
        trade.fills(2, "B", 4);
        trade.does(sale(501, "O", 2));
        trade
    };
    assert_eq!(two().room_of(2), 4);

    let mut runs = two();
    runs.stops();
    let mut states = runs.desk.journal.iter().filter_map(|it| match &it.event {
        Event::TradeStateChanged(it) if it.state == TradeState::Exiting => Some(it.trade_id),
        _ => None,
    });
    assert_eq!((states.next(), states.next()), (Some(runs.trade()), None));
    // Its order can sell the 4, and they are not counted twice.
    assert_eq!(in_short(runs.exit()), "MKT");
    assert_eq!(runs.room_of(2), 2);
    runs.arrives(3);
    runs.fills(3, "S", 1);
    assert_eq!(runs.room_of(2), 2);
    let mut rejected = runs.copy();
    runs.is_cancelled(3, 1);
    assert_eq!(in_short(runs.exit()), "ROUND_PAUSE");
    assert_eq!(runs.room_of(2), 2);

    rejected.is_rejected(3, RejectClass::Permanent);
    assert_eq!(in_short(rejected.exit()), "ENDED");
    assert_eq!(rejected.room_of(2), 4);

    let mut held = two();
    held.desk.can_record = false;
    held.stops();
    assert_eq!(in_short(held.exit()), "HELD RUNG0 NO_DURABLE_RECORD");
    assert_eq!(held.room_of(2), 2);
    held.desk.closed = Some(Closed {
        ended: None,
        next_open: None,
    });
    assert_eq!(held.waits(SECOND), ["DONE"]);
    assert_eq!(held.room_of(2), 4);

    // One in another contract takes nothing of it.
    let mut trade = Leaving::holding(10, 10);
    trade.holds_another_contract();
    trade.desk.can_record = false;
    assert_eq!(trade.stops_the_other(), NOTHING);
    assert_eq!(trade.room_of(1), 10);
}

/// A quote of a contract that nobody holds costs one lookup and no judgement.
#[test]
fn a_quote_of_a_contract_that_nobody_holds_is_judged_by_nobody() {
    let mut trade = Leaving::new();
    trade.enters(10, None);
    let asked = trade.desk.sessions_asked.get();
    let other = What::Quote {
        contract: "SPY:SPY:20261112:600:C".parse().unwrap(),
        quote: bid_of(50, None, TsNs(START)),
    };
    assert_eq!(trade.desk.step(other), Step::default());
    trade.bids(50);
    assert_eq!(trade.desk.sessions_asked.get(), asked);
    // The bid that came before the first fill counts all the same.
    trade.fills(1, "A", 10);
    assert_eq!(trade.stops(), ["sell 10 at 0.48", "RUNG0"]);

    // The first trade in it has sold everything, and the second one holds some.
    trade.arrives(2);
    trade.fills(2, "S", 10);
    trade.enters(4, None);
    trade.fills(3, "B", 4);
    let asked = trade.desk.sessions_asked.get();
    trade.bids(50);
    assert!(trade.desk.sessions_asked.get() > asked);
}
