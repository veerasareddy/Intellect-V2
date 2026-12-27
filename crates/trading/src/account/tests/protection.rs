//! What protects a trade, through the one entry of the account (08 §Protection): a test for each
//! row.
//!
//! Every trade here buys 10 contracts at 1.20 and wants 25 % more for them, which is 1.50.

use super::create::of_a_strategy;
use super::hold::{among_all, nameless, under};
use super::ledger::{charged, fees, heard_of, is_correction, told_of};
use super::sell_bound::named;
use super::trade::{NOTHING, fill, holds, in_contract};
use super::unknown::{acknowledged, settled_with_the_broker};
use super::*;
use intellect_core::config::SettingValue;
use intellect_core::enums::{Shield, WealthPlan};
use intellect_core::event::ProtectionChanged;
use intellect_core::num::Pct;
use intellect_core::signal_types::{Adjustment, Target, TargetSource};
use intellect_core::trading_types::ProtectionState;

const SECOND: i64 = 1_000 * MS;
pub(super) const EXIT: OrderPurpose = OrderPurpose::Exit(OrderMark::OwnerLimitExit);

/// An account, and what its records say in short about the sells and the protection.
pub(super) struct Guarded {
    pub(super) desk: Desk,
    /// As they are created: the first one is number 1.
    pub(super) orders: Vec<OrderId>,
    /// The records whose command has not left, the oldest first.
    held: Vec<EventId>,
    said: Vec<ProtectionChanged>,
}

impl Guarded {
    /// With an entry that works, and that is order number 1.
    pub(super) fn buying() -> Self {
        Self::entering(manual(Some(250_000)))
    }

    pub(super) fn entering(intent: Intent) -> Self {
        let mut trade = Self {
            desk: Desk::new(),
            orders: Vec::new(),
            held: Vec::new(),
            said: Vec::new(),
        };
        trade.enters(intent);
        trade
    }

    pub(super) fn copy(&self) -> Self {
        Self {
            desk: self.desk.copy(),
            orders: self.orders.clone(),
            held: self.held.clone(),
            said: self.said.clone(),
        }
    }

    /// With an entry that works, in a trade that is managed so. No input says that yet.
    fn managed(management: Management) -> Self {
        let mut trade = Self::buying();
        trade.desk.reads_back = false;
        let trade_id = trade.order(1).created().trade_id;
        let share = trade.desk.account.trades.ledger.get_mut(trade_id);
        share.unwrap().management = management;
        trade
    }

    pub(super) fn enters(&mut self, intent: Intent) {
        self.does(entry(intent));
        let record = self.held.pop().unwrap();
        self.does(What::Release(record));
        self.works(self.orders.len(), 0);
    }

    /// Every way to 4 contracts held, with their sell at the venue: it is order number 2.
    pub(super) fn covered() -> Self {
        let mut trade = Self::placing();
        assert_eq!(trade.works(2, 0), ["COVERED 4 4 4"]);
        trade
    }

    pub(super) fn placing() -> Self {
        let mut trade = Self::obligated();
        assert_eq!(trade.leaves(), ["PLACING 4 0 4"]);
        trade
    }

    pub(super) fn obligated() -> Self {
        let mut trade = Self::buying();
        let bought = trade.fills(1, "A", 4);
        assert_eq!(bought, ["sell 4 at 1.50", "OBLIGATED 4 0 4"]);
        trade
    }

    /// 8 contracts are held, and the sell of 4 is to be cancelled for one of 8.
    fn with_a_gap() -> Self {
        let mut trade = Self::covered();
        let bought = trade.fills(1, "B", 4);
        assert_eq!(bought, ["GAP 8 4 4", "cancel 2 REPLACEMENT"]);
        trade
    }

    fn replacing() -> Self {
        let mut trade = Self::with_a_gap();
        assert_eq!(trade.leaves(), ["REPLACING 8 4 4"]);
        trade
    }

    /// 4 contracts are held, and an order of the owner's exit has left. It is order number 3, and
    /// the target has ended for it.
    pub(super) fn exiting() -> Self {
        let mut trade = Self::covered();
        let (order_id, cause) = (trade.orders[1], CancelCause::StopLadder);
        let wanted = trade.does(What::Cancel { order_id, cause });
        assert_eq!(wanted, ["cancel 2 STOP_LADDER"]);
        trade.leaves();
        trade.exits(4);
        assert_eq!(trade.is_cancelled(2, 0), ["EXIT_MODE 4 0 4"]);
        trade.leaves();
        trade.works(3, 0);
        trade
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

    /// The same, without a word of the bound on the sells.
    pub(super) fn slips_out(&mut self) -> Vec<String> {
        let record = self.held.remove(0);
        let step = self.desk.slips_out(record);
        self.reads(&step)
    }

    /// The re-check before dispatch refuses the command that was decided first.
    pub(super) fn withdraws(&mut self, reason: Reason) -> Vec<String> {
        let record = self.held.remove(0);
        self.does(What::Withdraw { record, reason })
    }

    pub(super) fn order(&self, number: usize) -> &Order {
        self.desk.account.order(self.orders[number - 1]).unwrap()
    }

    /// The order fills at 1.20 when it buys, and at 1.50 when it sells.
    pub(super) fn fills(&mut self, number: usize, id: &str, qty: i64) -> Vec<String> {
        let buys = self.order(number).created().terms.side == Side::Buy;
        self.fills_at(number, id, qty, if buys { 120 } else { 150 })
    }

    fn fills_at(&mut self, number: usize, id: &str, qty: i64, cents: i64) -> Vec<String> {
        let buys = self.order(number).created().terms.side == Side::Buy;
        let qty = if buys { qty } else { -qty };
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

    pub(super) fn stands(
        &mut self,
        number: usize,
        status: ReportedStatus,
        filled: i64,
    ) -> Vec<String> {
        let order_id = self.orders[number - 1];
        self.does(told_of(report(order_id, status, filled)))
    }

    pub(super) fn works(&mut self, number: usize, filled: i64) -> Vec<String> {
        self.stands(number, ReportedStatus::Working, filled)
    }

    pub(super) fn is_cancelled(&mut self, number: usize, filled: i64) -> Vec<String> {
        self.stands(number, ReportedStatus::Cancelled, filled)
    }

    pub(super) fn connection(&mut self, change: ConnectionChange) -> Vec<String> {
        let venue = VenueId::Ibkr;
        self.does(heard(VenueReport::Connection { venue, change }))
    }

    pub(super) fn waits(&mut self, time: i64) -> Vec<String> {
        let step = self.desk.wait(time);
        self.reads(&step)
    }

    /// Something decides an exit. The rules for that come with M1-31.
    fn exits(&mut self, qty: u32) {
        self.sells(EXIT, qty);
    }

    /// One more sell in the first trade, whatever room there is. No rule makes such a one.
    pub(super) fn sells(&mut self, purpose: OrderPurpose, qty: u32) -> Vec<String> {
        let trade_id = self.order(1).created().trade_id;
        let step = self.desk.sell_of(trade_id, purpose, qty);
        assert_eq!(step.refused, None);
        self.reads(&step)
    }

    /// The engine ends and another one reads its records.
    pub(super) fn restarts(&mut self) -> Vec<String> {
        self.held.clear();
        let step = self.desk.restart();
        self.reads(&step)
    }

    pub(super) fn reads(&mut self, step: &Step) -> Vec<String> {
        let records = step.records.iter();
        records.filter_map(|record| self.read(record)).collect()
    }

    fn read(&mut self, record: &Record) -> Option<String> {
        match &record.event {
            Event::OrderCreated(created) => {
                self.orders.push(created.order_id);
                self.held.push(record.event_id);
                let OrderPrice::Limit(limit) = created.terms.price else {
                    panic!("{created:?}");
                };
                let is_sell = created.terms.side == Side::Sell;
                is_sell.then(|| format!("sell {} at {limit}", created.terms.qty))
            }
            Event::OrderCancelRequested(wanted) if !wanted.is_wish => {
                self.held.push(record.event_id);
                let mut orders = self.orders.iter();
                let number = orders.position(|id| *id == wanted.order_id).unwrap() + 1;
                Some(format!("cancel {number} {}", wanted.cause))
            }
            Event::ProtectionChanged(changed) => {
                self.said.push(changed.clone());
                Some(in_short(changed))
            }
            _ => None,
        }
    }

    pub(super) fn last(&self) -> &ProtectionChanged {
        self.said.last().unwrap()
    }
}

/// The state, the three quantities of 13 §1 in the order of that section, and what is waited for.
fn in_short(changed: &ProtectionChanged) -> String {
    let state = &changed.state;
    let (required, working) = (changed.required_qty, changed.working_qty);
    let sells = changed.executable_sell_qty;
    let waits_for = match state {
        ProtectionState::Obligated { waits_for } | ProtectionState::Gap { waits_for } => waits_for,
        _ => &None,
    };
    let waits_for = waits_for.as_ref().map(|reason| {
        assert!(reason.fits_schema(), "{reason:?}");
        let text = |name| match reason.evidence.get(name) {
            Some(EvidenceValue::Text(text)) => Some(text),
            _ => None,
        };
        let code = reason.code;
        match (text("missing"), text("venue_code")) {
            (Some(missing), _) => format!(": {code}:{missing}"),
            (_, Some(venue_code)) => format!(": {code} {venue_code}"),
            _ => format!(": {code}"),
        }
    });
    let waits_for = waits_for.unwrap_or_default();
    format!("{state} {required} {working} {sells}{waits_for}")
}

fn rejection() -> ReportedStatus {
    let evidence = [("venue", "IBKR"), ("venue_code", "201")];
    let evidence = evidence.map(|(name, text)| (name, EvidenceValue::Text(text.to_owned())));
    ReportedStatus::Rejected {
        class: RejectClass::Temporary,
        reason: Reason::new(ReasonCode::VenueRejected, evidence),
    }
}

/// A buy of the owner with this percentage of its target, in parts of a million.
fn manual(target: Option<i64>) -> Intent {
    manual_of(10, target)
}

pub(super) fn manual_of(qty: u32, target: Option<i64>) -> Intent {
    let mut intent = intent(qty);
    let Entry::Manual { ticket, .. } = &mut intent.entry else {
        panic!("{intent:?}");
    };
    ticket.target = target.map(|micros| Target {
        pct: Pct::from_micros(micros),
        source: TargetSource::Manual,
    });
    intent
}

#[test]
fn t_fsm_043_an_entry_fill_is_followed_by_its_sell_in_the_same_step() {
    let mut trade = Guarded::buying();
    assert_eq!(trade.said, []);
    let step = trade.desk.step(heard_of(fill(1, "A", 4, 120, 1)));
    let is_fact = matches!(step.records[0].event, Event::ExecutionConfirmed(_));
    assert!(is_fact, "{step:?}");
    let created = step.records.iter().find_map(|it| match &it.event {
        Event::OrderCreated(created) => Some(created),
        _ => None,
    });
    let (created, entry) = (created.unwrap(), trade.order(1).created());
    assert_eq!(created.trade_id, entry.trade_id);
    assert_eq!(created.contract, entry.contract);
    assert_eq!(created.terms, terms(Side::Sell, 4, 150));
    assert_eq!(
        created.purpose,
        OrderPurpose::Protect(OrderMark::FillProtection)
    );
    assert_eq!(created.reservation, usd(0));
    // Nothing leaves before the record is durable.
    assert_eq!(step.commands, []);
    assert_eq!(trade.reads(&step), ["sell 4 at 1.50", "OBLIGATED 4 0 4"]);
    // The price was on a step already.
    assert_eq!(trade.last().adjustments, []);
}

/// Every order of a trade names the plan of its trade (15).
#[test]
fn the_sell_has_the_wealth_plan_of_its_entry() {
    let mut intent = manual(Some(250_000));
    let Entry::Manual { ticket, .. } = &mut intent.entry else {
        panic!("{intent:?}");
    };
    ticket.wealth_plan = Some(WealthPlan::Wm235k);
    let mut trade = Guarded::entering(intent);
    trade.fills(1, "A", 4);
    let plan = trade.order(2).created().wealth_plan;
    assert_eq!(plan, Some(WealthPlan::Wm235k));
}

/// The policy asks for no protection, or the position has none that anybody could have asked for.
#[test]
fn t_fsm_043_what_asks_for_no_protection_gets_none() {
    let mut trade = Guarded::entering(manual(None));
    assert_eq!(trade.fills(1, "A", 4), NOTHING);
    assert_eq!(trade.waits(SECOND), NOTHING);
    assert_eq!(trade.orders.len(), 1);
}

#[test]
fn t_fsm_044_the_sell_is_being_placed_when_it_has_left() {
    let mut trade = Guarded::obligated();
    assert_eq!(trade.waits(100 * MS), NOTHING);
    assert_eq!(trade.leaves(), ["PLACING 4 0 4"]);
    // What the entry buys in between is read at the acknowledgement.
    assert_eq!(trade.fills(1, "B", 4), ["PLACING 8 0 4"]);
}

#[test]
fn t_fsm_046_the_sell_covers_when_it_works() {
    let mut trade = Guarded::placing();
    assert_eq!(trade.works(2, 0), ["COVERED 4 4 4"]);
    assert_eq!(trade.waits(SECOND), NOTHING);

    // A fill before the acknowledgement says the same.
    let mut trade = Guarded::placing();
    assert_eq!(trade.fills(2, "S", 1), ["COVERED 3 3 3"]);
}

#[test]
fn t_fsm_259_a_sell_that_works_for_too_few_leaves_a_gap_and_goes_for_a_larger_one() {
    let mut trade = Guarded::placing();
    trade.fills(1, "B", 4);
    assert_eq!(trade.works(2, 0), ["GAP 8 4 4", "cancel 2 REPLACEMENT"]);
}

#[test]
fn t_fsm_048_a_further_entry_fill_opens_a_gap() {
    let mut trade = Guarded::covered();
    assert_eq!(
        trade.fills(1, "B", 1),
        ["GAP 5 4 4", "cancel 2 REPLACEMENT"]
    );
    // The cancel is wanted once, however much more the entry buys.
    assert_eq!(trade.fills(1, "C", 1), ["GAP 6 4 4"]);
    assert_eq!(trade.waits(SECOND), NOTHING);
}

#[test]
fn t_fsm_147_the_old_sell_counts_until_it_is_dead() {
    let mut trade = Guarded::with_a_gap();
    assert_eq!(trade.leaves(), ["REPLACING 8 4 4"]);
    assert_eq!(trade.fills(1, "C", 2), ["REPLACING 10 4 4"]);
    assert_eq!(trade.fills(2, "S", 1), ["REPLACING 9 3 3"]);
}

/// A sell is replaced once for one fact, and never without one: not because the venue repeats
/// itself, and not because time passes.
#[test]
fn t_fsm_147_a_sell_is_replaced_once_for_one_fact() {
    let mut trade = Guarded::with_a_gap();
    trade.leaves();
    trade.is_cancelled(2, 0);
    trade.leaves();
    // This one is for all that is held, at the price that is wanted.
    assert_eq!(trade.works(3, 0), ["COVERED 8 8 8"]);
    assert_eq!(trade.works(3, 0), NOTHING);
    assert_eq!(trade.does(holds(8)), NOTHING);
    assert_eq!(trade.waits(60 * SECOND), NOTHING);
}

/// Six ways to a sell raced on one contract until 27 of them stood there.
#[test]
fn t_l_001_whatever_happens_one_protective_sell_stands() {
    let steps: [fn(&mut Guarded) -> Vec<String>; 14] = [
        |trade| trade.leaves(),
        |trade| trade.works(2, 0),
        |trade| trade.waits(RUNG_INTERVAL),
        |trade| trade.does(holds(4)),
        |trade| trade.fills(1, "B", 4),
        // The same word once more.
        |trade| trade.fills(1, "B", 4),
        |trade| trade.connection(ConnectionChange::Lost),
        |trade| trade.connection(ConnectionChange::SignedIn),
        |trade| trade.leaves(),
        |trade| trade.fills(1, "C", 2),
        |trade| trade.is_cancelled(2, 0),
        |trade| trade.leaves(),
        |trade| trade.restarts(),
        |trade| trade.works(3, 0),
    ];
    let mut trade = Guarded::obligated();
    for (number, step) in steps.into_iter().enumerate() {
        step(&mut trade);
        let sells = trade.desk.account.orders.sells();
        let open = sells.filter(|order| order.open_qty() > 0);
        assert_eq!(open.count(), 1, "after step {number}");
    }
    assert_eq!(trade.orders.len(), 3);
    assert_eq!(in_short(trade.last()), "COVERED 10 10 10");
}

/// 08 §Order, "A wanted cancel": the wish to replace a sell ends with its reason. The execution
/// that asked for a larger one is taken back while the cancel waits, so the sell that works is
/// right again.
#[test]
fn t_fsm_147_a_sell_that_is_right_again_is_not_replaced() {
    let refused = || {
        let mut trade = Guarded::replacing();
        trade.stands(2, ReportedStatus::CancelRefused, 0);
        let answer = answered(trade.orders[1], ReportedStatus::Working, 0);
        assert_eq!(trade.does(answer), ["GAP 8 4 4"]);
        trade
    };
    let withdrawn = || {
        let mut trade = Guarded::with_a_gap();
        trade.withdraws(Reason::new(ReasonCode::VenueNotReady, []));
        trade
    };
    for mut trade in [refused(), withdrawn()] {
        let mut wanted_still = trade.copy();
        assert_eq!(trade.takes_back("B", 4), ["COVERED 4 4 4"]);
        assert!(!trade.order(2).is_being_ended());
        assert_eq!(trade.waits(RUNG_INTERVAL), NOTHING);
        // The next fill asks for it anew, and at once.
        let bought = trade.fills(1, "C", 2);
        assert_eq!(bought, ["GAP 6 4 4", "cancel 2 REPLACEMENT"]);

        let again = wanted_still.waits(RUNG_INTERVAL);
        assert_eq!(again, ["cancel 2 REPLACEMENT"]);
    }
    // One that has left runs on, and the next sell is for what is held then.
    let mut trade = Guarded::replacing();
    assert_eq!(trade.takes_back("B", 4), ["REPLACING 4 4 4"]);
    let ended = trade.is_cancelled(2, 0);
    assert_eq!(ended, ["sell 4 at 1.50", "OBLIGATED 4 0 4"]);
}

/// 08, "An unsettled change": the order is not changed again, so what is wanted next is reached by
/// cancel and place. While the change waits to leave, or for its answer, the trade says for which
/// sell it waits (T-FSM-045).
#[test]
fn t_fsm_147_a_sell_with_an_unsettled_change_is_replaced_too() {
    let mut trade = Guarded::covered();
    let order_id = trade.orders[1];
    let step = trade.desk.wants_changed(order_id, 4, 160);
    let waits = ["GAP 8 4 4: SELL_WOULD_EXCEED_LONG"];
    assert_eq!(trade.fills(1, "B", 4), waits);
    let ProtectionState::Gap {
        waits_for: Some(reason),
    } = &trade.last().state
    else {
        panic!("{:?}", trade.last());
    };
    let quantity = |name: &str| reason.evidence[name].clone();
    let asked_and_room = [quantity("asked_qty"), quantity("room_qty")];
    assert_eq!(asked_and_room, [8, 4].map(EvidenceValue::Integer));
    assert_eq!(named(reason), [(4, in_full(order_id))]);
    assert_eq!(trade.does(What::Release(record_of(&step))), NOTHING);
    assert_eq!(trade.order(2).state(), OrderState::ReplacePending);
    assert_eq!(trade.waits(ACK_TIMEOUT), NOTHING);

    let mut again = trade.copy();
    let unknown = "OBLIGATED 8 0 4: PROTECTION_STATE_UNKNOWN:order_unknown";
    assert_eq!(again.restarts(), [unknown]);
    for mut trade in [trade, again] {
        let in_force = terms(Side::Sell, 4, 150);
        let old = shown(order_id, ReportSource::Query, in_force, 0);
        let replaced = ["GAP 8 4 4", "cancel 2 REPLACEMENT"];
        let found = trade.does(told_of(old));
        assert_eq!(found, replaced);
        assert_eq!(trade.leaves(), ["REPLACING 8 4 4"]);
        let placed = trade.is_cancelled(2, 0);
        assert_eq!(placed, ["sell 8 at 1.50", "OBLIGATED 8 0 8"]);
    }
}

/// The change is to fewer contracts than have sold by now, and nobody knows whether it holds. So
/// the sell covers nothing for sure, and what is left gets one of its own.
#[test]
fn t_fsm_147_a_sell_that_may_be_for_less_than_it_has_sold_is_replaced() {
    let mut trade = Guarded::covered();
    let order_id = trade.orders[1];
    let step = trade.desk.wants_changed(order_id, 2, 160);
    trade.does(What::Release(record_of(&step)));
    let waits = ["GAP 1 0 1: SELL_WOULD_EXCEED_LONG"];
    assert_eq!(trade.fills(2, "S", 3), waits);
    let mut again = trade.copy();
    again.restarts();
    for mut trade in [trade, again] {
        let in_force = terms(Side::Sell, 4, 150);
        let old = shown(order_id, ReportSource::Query, in_force, 3);
        let replaced = ["GAP 1 0 1", "cancel 2 REPLACEMENT"];
        assert_eq!(trade.does(told_of(old)), replaced);
        assert_eq!(trade.leaves(), ["REPLACING 1 0 1"]);
        let placed = trade.is_cancelled(2, 3);
        assert_eq!(placed, ["sell 1 at 1.50", "OBLIGATED 1 0 1"]);
    }
}

/// The desired price has changed by a step, and the quantity has not.
#[test]
fn t_fsm_147_another_price_alone_replaces_the_sell_too() {
    let mut trade = Guarded::covered();
    // What was sold counts for the mean as before: (4 x 1.20 + 4 x 1.24) / 8 is 1.22.
    trade.fills(2, "S", 3);
    assert_eq!(
        trade.fills_at(1, "B", 4, 124),
        ["GAP 5 1 1", "cancel 2 REPLACEMENT"]
    );
    trade.leaves();
    let placed = trade.is_cancelled(2, 3);
    assert_eq!(placed, ["sell 5 at 1.53", "OBLIGATED 5 0 5"]);
    trade.leaves();
    trade.works(3, 0);
    // The venue corrects a price: the mean is 1.24 now, and the quantity is the same.
    let dearer = is_correction(2, fill(1, "A", 4, 124, 1));
    let step = trade.does(heard_of(dearer));
    assert_eq!(step, ["COVERED 5 5 5", "cancel 3 REPLACEMENT"]);
    assert_eq!(trade.last().desired.unwrap().price, px(155));
    assert_eq!(trade.leaves(), ["REPLACING 5 5 5"]);
}

/// 13 §3: a change within one step of the price is not sent.
#[test]
fn a_price_that_stays_on_its_step_replaces_nothing() {
    let mut trade = Guarded::covered();
    // The mean is 1.201 now, and 25 % above it is 1.50125, which is the step 1.51.
    let dearer = |cents: i64, micros| {
        let mut report = is_correction(2, fill(1, "A", 4, cents, 1));
        report.px = Px::from_micros(micros);
        report
    };
    let step = trade.does(heard_of(dearer(120, 1_201_000)));
    assert_eq!(step, ["COVERED 4 4 4", "cancel 2 REPLACEMENT"]);
    trade.leaves();
    trade.is_cancelled(2, 0);
    trade.leaves();
    trade.works(3, 0);
    let mut again = dearer(120, 1_202_000);
    again.key = ExecKey::new(ACCOUNT.parse().unwrap(), "A", NonZeroU32::new(3).unwrap()).unwrap();
    // It only says what the exact price would have been.
    assert_eq!(trade.does(heard_of(again)), ["COVERED 4 4 4"]);
    assert_eq!(trade.last().desired.unwrap().price, px(151));
}

#[test]
fn t_fsm_148_the_end_of_the_old_sell_brings_the_new_one_in_the_same_step() {
    let mut trade = Guarded::replacing();
    let placed = trade.is_cancelled(2, 0);
    assert_eq!(placed, ["sell 8 at 1.50", "OBLIGATED 8 0 8"]);
    assert_eq!(trade.leaves(), ["PLACING 8 0 8"]);
    assert_eq!(trade.works(3, 0), ["COVERED 8 8 8"]);
}

/// The cancel has lost its race.
#[test]
fn t_fsm_148_the_new_sell_is_for_what_is_left() {
    let mut trade = Guarded::replacing();
    let placed = trade.fills(2, "S", 4);
    assert_eq!(placed, ["sell 4 at 1.50", "OBLIGATED 4 0 4"]);

    // An execution is still missing: the end proves nothing before it has come.
    let mut trade = Guarded::replacing();
    let missing = trade.is_cancelled(2, 3);
    let waits = "OBLIGATED 8 0 4: PROTECTION_STATE_UNKNOWN:order_unknown";
    assert_eq!(missing, [waits]);
    trade.fills(2, "S", 3);
    let ended = answered(trade.orders[1], ReportedStatus::Cancelled, 3);
    let placed = trade.does(ended);
    assert_eq!(placed, ["sell 5 at 1.50", "OBLIGATED 5 0 5"]);

    // Nothing is left.
    let mut trade = Guarded::covered();
    trade.fills_at(1, "B", 0, 120);
    let dearer = is_correction(2, fill(1, "A", 4, 124, 1));
    trade.does(heard_of(dearer));
    trade.leaves();
    assert_eq!(trade.fills(2, "S", 4), ["NONE 0 0 0"]);
}

#[test]
fn t_fsm_305_a_sell_that_is_complete_is_followed_by_the_next_at_once() {
    let mut trade = Guarded::with_a_gap();
    let sold = trade.fills(2, "S", 4);
    assert_eq!(sold, ["sell 4 at 1.50", "GAP 4 0 4"]);

    // Before its acknowledgement.
    let mut trade = Guarded::placing();
    trade.fills(1, "B", 4);
    let sold = trade.fills(2, "S", 4);
    assert_eq!(sold, ["sell 4 at 1.50", "GAP 4 0 4"]);
}

#[test]
fn t_fsm_049_the_gap_ends_when_the_next_sell_has_left() {
    let mut trade = Guarded::with_a_gap();
    trade.fills(2, "S", 4);
    // The cancel of the first one never leaves.
    let cancel = trade.held.remove(0);
    let late = trade.desk.step(What::Release(cancel));
    assert_eq!(late, not_done(Refusal::NothingHeld(cancel)));
    assert_eq!(trade.leaves(), ["PLACING 4 0 4"]);
    assert_eq!(trade.works(3, 0), ["COVERED 4 4 4"]);
}

#[test]
fn t_fsm_311_a_gap_ends_when_the_sell_covers_what_is_left() {
    let mut trade = Guarded::covered();
    trade.connection(ConnectionChange::Lost);
    let waits = "GAP 8 4 4: PROTECTION_STATE_UNKNOWN:venue_not_syncing";
    assert_eq!(trade.fills(1, "B", 4), [waits]);
    assert_eq!(trade.takes_back("B", 4), ["COVERED 4 4 4"]);

    // A cancel that has not left never leaves then (T-FSM-252).
    let mut trade = Guarded::with_a_gap();
    assert_eq!(trade.takes_back("B", 4), ["COVERED 4 4 4"]);
    let cancel = trade.held.remove(0);
    let late = trade.desk.step(What::Release(cancel));
    assert_eq!(late, not_done(Refusal::NothingHeld(cancel)));

    // Not while the cancel can still take the cover away. Without the venue nobody knows whether
    // another sell is wanted.
    let mut trade = Guarded::with_a_gap();
    trade.connection(ConnectionChange::Lost);
    let waits = "GAP 4 4 4: PROTECTION_STATE_UNKNOWN:venue_not_syncing";
    assert_eq!(trade.takes_back("B", 4), [waits]);
    // And not while it is being ended.
    let mut trade = Guarded::covered();
    let (order_id, cause) = (trade.orders[1], CancelCause::CameBack);
    trade.does(What::Cancel { order_id, cause });
    assert_eq!(trade.fills(1, "B", 4), ["GAP 8 4 4"]);
    assert_eq!(trade.takes_back("B", 4), ["GAP 4 4 4"]);
}

#[test]
fn t_fsm_052_a_part_of_the_target_leaves_the_rest_covered() {
    let mut trade = Guarded::covered();
    assert_eq!(trade.fills(2, "S", 1), ["COVERED 3 3 3"]);
    assert_eq!(trade.fills(2, "R", 2), ["COVERED 1 1 1"]);
    assert_eq!(trade.orders.len(), 2);
}

#[test]
fn t_fsm_055_a_target_that_sells_all_ends_the_protection() {
    let mut trade = Guarded::covered();
    assert_eq!(trade.fills(2, "S", 4), ["NONE 0 0 0"]);
    assert_eq!(trade.waits(SECOND), NOTHING);
    // What is left of the entry buys, and it begins anew (T-FSM-043).
    let bought = trade.fills(1, "B", 3);
    assert_eq!(bought, ["sell 3 at 1.50", "OBLIGATED 3 0 3"]);
}

#[test]
fn t_fsm_053_an_exit_takes_over_from_every_state() {
    // The sell that was there ends first where both would be too much (T-FSM-158).
    let is_withdrawn = |trade: &mut Guarded| trade.withdraws(reason());
    let has_ended = |trade: &mut Guarded| trade.is_cancelled(2, 0);
    let works_on = |trade: &mut Guarded| trade.waits(0);
    type State = fn() -> Guarded;
    type Then = fn(&mut Guarded) -> Vec<String>;
    let states: [(State, Then, &str); 5] = [
        (Guarded::obligated, is_withdrawn, "EXIT_MODE 4 0 4"),
        (Guarded::placing, has_ended, "EXIT_MODE 4 0 4"),
        (Guarded::covered, has_ended, "EXIT_MODE 4 0 4"),
        (Guarded::with_a_gap, works_on, "EXIT_MODE 8 4 8"),
        (Guarded::replacing, works_on, "EXIT_MODE 8 4 8"),
    ];
    for (state, then, expected) in states {
        let mut trade = state();
        let sells = trade.orders.len();
        trade.exits(4);
        assert_eq!(then(&mut trade), [expected]);
        // Nothing is placed beside the exit, whatever fills.
        assert_eq!(trade.fills(1, "C", 1).len(), 1);
        assert_eq!(trade.orders.len(), sells + 1);
        assert_eq!(trade.last().state, ProtectionState::ExitMode);
        assert_eq!(trade.last().desired, None);
    }
    // Also where the policy asks for no protection.
    let mut trade = Guarded::entering(manual(None));
    trade.fills(1, "A", 4);
    trade.exits(4);
    assert_eq!(trade.waits(0), ["EXIT_MODE 0 0 4"]);
}

#[test]
fn t_fsm_054_the_exit_is_over_when_no_sell_can_fill() {
    let mut trade = Guarded::exiting();
    assert_eq!(trade.fills(3, "S", 4), ["NONE 0 0 0"]);

    // The exit has ended and left everything.
    let mut trade = Guarded::exiting();
    let placed = ["sell 4 at 1.50", "OBLIGATED 4 0 4"];
    assert_eq!(trade.is_cancelled(3, 0), placed);
    // And beside a sell that covers a part of it.
    let mut trade = Guarded::replacing();
    trade.exits(4);
    assert_eq!(trade.leaves(), ["EXIT_MODE 8 4 8"]);
    assert_eq!(trade.is_cancelled(3, 0), ["REPLACING 8 4 4"]);
}

#[test]
fn t_fsm_266_nothing_is_required_of_a_position_that_is_gone() {
    // OBLIGATED.
    let mut trade = Guarded::buying();
    trade.connection(ConnectionChange::Lost);
    let waits = "OBLIGATED 4 0 0: PROTECTION_STATE_UNKNOWN:venue_not_syncing";
    assert_eq!(trade.fills(1, "A", 4), [waits]);
    assert_eq!(trade.takes_back("A", 4), ["NONE 0 0 0"]);
    // PLACING.
    let mut trade = Guarded::placing();
    assert_eq!(trade.fills(2, "S", 4), ["NONE 0 0 0"]);
    // GAP: one sell was for all of it.
    let mut trade = Guarded::with_a_gap();
    trade.takes_back("B", 4);
    assert_eq!(trade.fills(2, "S", 4), ["NONE 0 0 0"]);
}

/// What stands in the way has a name, and the timer judges it again.
#[test]
fn t_fsm_045_what_is_missing_is_named_and_nothing_is_placed() {
    let waits = |what: &str| format!("OBLIGATED 4 0 0: {what}");
    let placed = ["sell 4 at 1.50", "OBLIGATED 4 0 4"];

    // No connection, as the account knows it.
    let mut trade = Guarded::buying();
    trade.connection(ConnectionChange::Lost);
    let missing = waits("PROTECTION_STATE_UNKNOWN:venue_not_syncing");
    assert_eq!(trade.fills(1, "A", 4), [missing.as_str()]);
    assert_eq!(trade.waits(100 * MS), NOTHING);
    assert_eq!(trade.connection(ConnectionChange::SignedIn), placed);

    // As the adapter knows it alone. The input has its own answer.
    let mut trade = Guarded::buying();
    trade.desk.connected = false;
    let step = trade.desk.step(heard_of(fill(1, "A", 4, 120, 1)));
    assert_eq!(step.refused, None);
    assert_eq!(trade.reads(&step), [missing]);
    trade.desk.connected = true;
    // Also when that input is itself refused: the sell goes out, and the refusal stays.
    let mut refused = trade.copy();
    let order_id = OrderId::draw(&mut refused.desk.ids, TsNs(START)).unwrap();
    let cause = CancelCause::Owner;
    let step = refused.desk.step(What::Cancel { order_id, cause });
    assert_eq!(step.refused, Some(Refusal::NoOpenOrder(order_id)));
    assert_eq!(refused.reads(&step), placed);
    assert_eq!(trade.waits(100 * MS), placed);

    // The session of the contract is closed.
    let mut trade = Guarded::buying();
    trade.desk.closed = Some(Closed {
        ended: None,
        next_open: None,
    });
    assert_eq!(trade.fills(1, "A", 4), [waits("SESSION_CLOSED")]);
    trade.desk.closed = None;
    assert_eq!(trade.waits(100 * MS), placed);

    // The re-check before dispatch found that the venue is not ready. It is not decided again in
    // that step.
    let mut trade = Guarded::obligated();
    let not_ready = [("venue", "IBKR"), ("state", "not connected")];
    let not_ready = not_ready.map(|(name, text)| (name, EvidenceValue::Text(text.to_owned())));
    let missing = waits("PROTECTION_STATE_UNKNOWN:venue_not_syncing");
    let refused = trade.withdraws(Reason::new(ReasonCode::VenueNotReady, not_ready));
    assert_eq!(refused, [missing]);
    assert_eq!(trade.waits(100 * MS), placed);
}

/// A gap says what it waits for, also while the cancel of the sell that is too small cannot leave.
#[test]
fn t_fsm_045_a_gap_names_what_its_cancel_waits_for() {
    let away = "GAP 8 4 4: PROTECTION_STATE_UNKNOWN:venue_not_syncing";
    let mut trade = Guarded::with_a_gap();
    assert_eq!(trade.connection(ConnectionChange::Lost), [away]);
    trade.withdraws(Reason::new(ReasonCode::VenueNotReady, []));
    assert_eq!(trade.waits(100 * MS), NOTHING);
    let back = trade.connection(ConnectionChange::SignedIn);
    assert_eq!(back, ["GAP 8 4 4"]);
    assert_eq!(trade.waits(RUNG_INTERVAL), ["cancel 2 REPLACEMENT"]);

    let mut trade = Guarded::with_a_gap();
    trade.desk.closed = Some(Closed {
        ended: None,
        next_open: None,
    });
    assert_eq!(trade.waits(100 * MS), ["GAP 8 4 4: SESSION_CLOSED"]);
}

/// Neither the price nor the percentage of a target is ever guessed.
#[test]
fn t_fsm_045_a_target_without_its_price_or_its_percentage_is_named() {
    // One below zero is no price that could be booked (09 §3), and nobody sells for nothing.
    for cents in [-1, 0] {
        let mut trade = Guarded::buying();
        let missing = "OBLIGATED 4 0 0: PROTECTION_STATE_UNKNOWN:no_target";
        assert_eq!(trade.fills_at(1, "A", 4, cents), [missing]);
        assert_eq!(trade.last().desired, None);
        let right = is_correction(2, fill(1, "A", 4, 120, 1));
        let placed = ["sell 4 at 1.50", "OBLIGATED 4 0 4"];
        assert_eq!(trade.does(heard_of(right)), placed);
    }
    // The mean is that of the prices that count (ADR-0052).
    let mut trade = Guarded::buying();
    trade.fills_at(1, "A", 4, -1);
    let placed = trade.fills(1, "B", 4);
    assert_eq!(placed, ["sell 8 at 1.50", "OBLIGATED 8 0 8"]);

    // The policy protects, and the trade does not say at which profit.
    for (management, expected) in [
        (
            Management::SystemManaged {
                shield: Shield::Rapid,
                target_pct: None,
            },
            "OBLIGATED 4 0 0: TARGET_PROVENANCE_BROKEN",
        ),
        (
            Management::ProtectionOnly {
                shield: Shield::Rapid,
                target_pct: None,
            },
            "OBLIGATED 4 0 0: TARGET_PROVENANCE_BROKEN",
        ),
    ] {
        let mut trade = Guarded::managed(management);
        assert_eq!(trade.fills(1, "A", 4), [expected]);
    }
    let mut trade = Guarded::managed(Management::Unresolved);
    assert_eq!(trade.fills(1, "A", 4), NOTHING);
}

/// No order of the trade says how the venue names the contract.
#[test]
fn t_fsm_045_a_contract_without_its_name_at_the_venue_is_named() {
    let mut trade = Guarded::buying();
    // A trade of its own with 4 contracts that no order here has bought.
    trade.desk.reads_back = false;
    let ts_ns = TsNs(START);
    let trade_id = TradeId::draw(&mut trade.desk.ids, ts_ns).unwrap();
    let order_id = OrderId::draw(&mut trade.desk.ids, ts_ns).unwrap();
    let account = trade.desk.account.account.clone();
    let planned = super::super::trade::planned(trade_id, account, &manual(Some(250_000)));
    let contract = CONTRACT.parse().unwrap();
    let series = series_of(&contract);
    trade.desk.account.trades.enter(planned, contract, series);
    trade.desk.in_a_turn(|account, turn| {
        let bought = fill(9, "A", 4, 120, 1);
        let booked = account.trades.book(trade_id, order_id, &bought, turn)?;
        assert!(booked.is_some());
        Ok(())
    });
    let missing = "OBLIGATED 4 0 0: PROTECTION_STATE_UNKNOWN:no_contract_mapping";
    assert_eq!(trade.waits(0), [missing]);
}

/// Another submit has lost its answer at a venue that names an order only there (05 §1a).
#[test]
fn t_fsm_045_the_submit_hold_is_named_and_waited_for() {
    let works = |trade: &mut Guarded, number: usize, host_id| {
        let ack = report(trade.orders[number - 1], ReportedStatus::Working, 0);
        trade.does(with_host_ids(ack, &[host_id]))
    };
    let bought = |id: &str, host_id| {
        heard_of(ExecutionReport {
            ids: under(host_id),
            ..fill(1, id, 4, 120, 1)
        })
    };
    let start = || {
        let mut trade = Guarded {
            desk: nameless(),
            orders: Vec::new(),
            held: Vec::new(),
            said: Vec::new(),
        };
        trade.does(entry(manual(Some(250_000))));
        trade.leaves();
        works(&mut trade, 1, "H1");
        trade.does(entry(manual(None)));
        trade
    };
    let waits = "OBLIGATED 4 0 0: ACCOUNT_SUBMIT_HOLD";
    let placed = ["sell 4 at 1.50", "OBLIGATED 4 0 4"];
    let found = || listed(vec![among_all("H2", terms(Side::Buy, 10, 120), 0)]);

    let mut trade = start();
    trade.leaves();
    trade.waits(ACK_TIMEOUT);
    assert_eq!(trade.does(bought("A", "H1")), [waits]);
    assert_eq!(trade.waits(100 * MS), NOTHING);
    assert_eq!(trade.does(found()), placed);

    // The sell was already created, and waits behind that submit.
    let mut trade = start();
    trade.leaves();
    assert_eq!(trade.does(bought("A", "H1")), placed);
    assert_eq!(trade.waits(ACK_TIMEOUT), [waits]);
    assert_eq!(trade.does(found()), placed);

    // A sell that works is not given up for one that may not leave.
    let mut trade = start();
    trade.does(bought("A", "H1"));
    trade.held.swap(0, 1);
    trade.leaves();
    assert_eq!(works(&mut trade, 3, "H3"), ["COVERED 4 4 4"]);
    trade.leaves();
    trade.waits(ACK_TIMEOUT);
    let waits = "GAP 8 4 4: ACCOUNT_SUBMIT_HOLD";
    assert_eq!(trade.does(bought("B", "H1")), [waits]);
    let entries = ["H1", "H2"].map(|id| among_all(id, terms(Side::Buy, 10, 120), 0));
    let target = among_all("H3", terms(Side::Sell, 4, 150), 0);
    let all = listed(entries.into_iter().chain([target]).collect());
    assert_eq!(trade.does(all), ["GAP 8 4 4", "cancel 3 REPLACEMENT"]);
}

/// A sell of unknown fate holds the next one back until its evidence comes.
#[test]
fn t_fsm_264_nothing_is_placed_beside_a_sell_of_unknown_fate() {
    let unknown = "OBLIGATED 4 0 4: PROTECTION_STATE_UNKNOWN:order_unknown";
    let mut trade = Guarded::placing();
    assert_eq!(trade.waits(ACK_TIMEOUT), [unknown]);
    assert_eq!(trade.waits(SECOND), NOTHING);
    // That the owner has seen it is no evidence.
    let known = What::Acknowledge(acknowledged(trade.orders[1], 0));
    assert_eq!(trade.does(known), NOTHING);
    let state = trade.order(2).state();
    assert_eq!(state, OrderState::UnknownOwnerAcknowledged);
    assert_eq!(trade.waits(SECOND), NOTHING);
    // T-FSM-265.
    let order_id = trade.orders[1];
    let works = trade.does(answered(order_id, ReportedStatus::Working, 0));
    assert_eq!(works, ["COVERED 4 4 4"]);

    // Nor when more is bought, for which there would be room.
    let mut trade = Guarded::placing();
    trade.waits(ACK_TIMEOUT);
    let more = "OBLIGATED 8 0 4: PROTECTION_STATE_UNKNOWN:order_unknown";
    assert_eq!(trade.fills(1, "B", 4), [more]);
    let mut again = trade.copy();
    assert_eq!(again.restarts(), NOTHING);
    for mut trade in [trade, again] {
        assert_eq!(trade.waits(60 * SECOND), NOTHING);
        assert_eq!(trade.orders.len(), 2);
        let order_id = trade.orders[1];
        let works = trade.does(answered(order_id, ReportedStatus::Working, 0));
        assert_eq!(works, ["GAP 8 4 4", "cancel 2 REPLACEMENT"]);
    }

    // The owner has said that there is no such order. The venue has not.
    let mut trade = Guarded::placing();
    trade.waits(ACK_TIMEOUT);
    let order_id = trade.orders[1];
    let resolved = settled_with_the_broker(order_id, "T-1");
    let watched = "OBLIGATED 4 0 4: PROTECTION_STATE_UNKNOWN:late_fill_watch";
    assert_eq!(trade.does(What::ResolvedOffPlatform(resolved)), [watched]);

    // It never got there, so it was not refused either.
    let mut trade = Guarded::placing();
    almost_never_accepted(&mut trade.desk, trade.orders[1]);
    let placed = trade.does(holds(4));
    assert_eq!(placed, ["sell 4 at 1.50", "OBLIGATED 4 0 4"]);
}

/// One that came back after its end covers nothing, and no other sell comes beside it.
#[test]
fn t_fsm_045_an_older_sell_that_works_is_dead_before_the_next_one_comes() {
    let mut trade = Guarded::covered();
    trade.connection(ConnectionChange::Lost);
    let cut_off =
        |quantities: &str| format!("GAP {quantities}: PROTECTION_STATE_UNKNOWN:venue_not_syncing");
    assert_eq!(trade.is_cancelled(2, 0), [cut_off("4 0 0")]);
    // The cancel cannot leave now, so it waits for the return of the venue.
    assert_eq!(trade.works(2, 0), [cut_off("4 0 4")]);
    let signed_in = trade.connection(ConnectionChange::SignedIn);
    let back = ["GAP 4 0 4: SELL_WOULD_EXCEED_LONG", "cancel 2 CAME_BACK"];
    assert_eq!(signed_in, back);
    let more = trade.fills(1, "B", 4);
    assert_eq!(more, ["GAP 8 0 4: SELL_WOULD_EXCEED_LONG"]);
    let ProtectionState::Gap {
        waits_for: Some(reason),
    } = &trade.last().state
    else {
        panic!("{:?}", trade.last());
    };
    let sells = [
        ("order", EvidenceValue::Text(in_full(trade.orders[1]))),
        ("qty", EvidenceValue::Integer(4)),
    ];
    let sells = sells.map(|(name, value)| (name.to_owned(), value));
    let evidence = [
        ("contract", EvidenceValue::Text(CONTRACT.to_owned())),
        ("asked_qty", EvidenceValue::Integer(8)),
        ("room_qty", EvidenceValue::Integer(4)),
        ("sells", EvidenceValue::Items(vec![sells.into()])),
    ];
    let expected = Reason::new(ReasonCode::SellWouldExceedLong, evidence);
    assert_eq!(*reason, expected);
    // What another trade holds of the contract is no room for this one.
    let mut beside = trade.copy();
    beside.enters(Intent {
        expires_at: TsNs(START + beside.desk.now + APPROVED_FOR),
        ..manual(None)
    });
    assert_eq!(beside.fills(3, "C", 3), NOTHING);
    trade.leaves();
    let mut unanswered = trade.copy();
    let unknown = "GAP 8 0 4: PROTECTION_STATE_UNKNOWN:order_unknown";
    assert_eq!(unanswered.waits(ACK_TIMEOUT), [unknown]);
    let placed = trade.is_cancelled(2, 0);
    assert_eq!(placed, ["sell 8 at 1.50", "GAP 8 0 8"]);
}

/// As every other text of the engine has the id of an order.
fn in_full(order_id: OrderId) -> String {
    let hex: String = order_id
        .as_bytes()
        .iter()
        .map(|it| format!("{it:02x}"))
        .collect();
    let parts = [
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..],
    ];
    parts.join("-")
}

/// What the venue or the re-check has refused is not sent again in the same version, and once in a
/// new one. The tries of 13 §3a take the place of this (M1-30).
#[test]
fn a_refused_sell_is_sent_again_only_on_new_terms() {
    for (status, state, code) in [
        (rejection(), "OBLIGATED", "201"),
        (ReportedStatus::Cancelled, "GAP", "none"),
        (ReportedStatus::Expired, "OBLIGATED", "none"),
    ] {
        let mut trade = Guarded::covered();
        assert_eq!(trade.fills(2, "S", 1), ["COVERED 3 3 3"]);
        let refused = format!("{state} 3 0 0: VENUE_REJECTED {code}");
        assert_eq!(trade.stands(2, status, 1), [refused]);
        assert_eq!(trade.waits(SECOND), NOTHING);
        let placed = trade.fills(1, "B", 2);
        assert_eq!(
            placed,
            ["sell 5 at 1.50".to_owned(), format!("{state} 5 0 5")]
        );
        trade.leaves();
        let refused = trade.stands(3, rejection(), 0);
        assert_eq!(refused, ["OBLIGATED 5 0 0: VENUE_REJECTED 201"]);
        assert_eq!(trade.waits(SECOND), NOTHING);
        // The same quantity at another price is another version too.
        let dearer = is_correction(2, fill(1, "B", 2, 125, 1));
        assert_eq!(trade.does(heard_of(dearer))[0], "sell 5 at 1.53");
    }

    // Refused by the re-check, and not for the state of the venue.
    let mut trade = Guarded::obligated();
    let halted = [(
        "halt_reason",
        EvidenceValue::Text("ledger_mismatch".to_owned()),
    )];
    let refused = trade.withdraws(Reason::new(ReasonCode::HaltedResumeRequired, halted));
    assert_eq!(refused, ["OBLIGATED 4 0 0: HALTED_RESUME_REQUIRED"]);
    assert_eq!(trade.waits(SECOND), NOTHING);
    // Other terms have worked since. So the old ones are a newer version when they come again.
    trade.fills(1, "B", 2);
    trade.leaves();
    assert_eq!(trade.works(3, 0), ["COVERED 6 6 6"]);
    trade.takes_back("B", 2);
    trade.leaves();
    let placed = trade.is_cancelled(3, 0);
    assert_eq!(placed, ["sell 4 at 1.50", "OBLIGATED 4 0 4"]);
}

/// A cancel that the engine wanted is no refusal of the venue. One of the owner takes the target
/// away for good (T-FSM-270).
#[test]
fn a_sell_that_was_ended_on_purpose_comes_again() {
    let mut trade = Guarded::covered();
    let (order_id, cause) = (trade.orders[1], CancelCause::CameBack);
    assert_eq!(
        trade.does(What::Cancel { order_id, cause }),
        ["cancel 2 CAME_BACK"]
    );
    // Its place is still covered while the cancel is on its way.
    assert_eq!(trade.leaves(), NOTHING);
    let placed = trade.is_cancelled(2, 0);
    assert_eq!(placed, ["sell 4 at 1.50", "GAP 4 0 4"]);

    // The same before it has left: it ends at once, and so the next one comes at once.
    let mut trade = Guarded::obligated();
    let order_id = trade.orders[1];
    let placed = trade.does(What::Cancel { order_id, cause });
    assert_eq!(placed, ["sell 4 at 1.50"]);
    assert_eq!(trade.desk.state(order_id), OrderState::NotSent);
}

/// REQ-A-020: up to the next step, and the record says what that has changed, once.
#[test]
fn the_price_of_a_target_goes_up_to_its_step_and_says_so_once() {
    let mut trade = Guarded::buying();
    let placed = trade.fills_at(1, "A", 4, 121);
    assert_eq!(placed, ["sell 4 at 1.52", "OBLIGATED 4 0 4"]);
    let adjustment = Adjustment {
        field: "target_px".to_owned(),
        configured: SettingValue::Px(Px::from_micros(1_512_500)),
        applied: SettingValue::Px(px(152)),
        reason_code: ReasonCode::AdjustedToTick,
    };
    assert_eq!(trade.last().adjustments, [adjustment]);
    trade.leaves();
    trade.works(2, 0);
    trade.restarts();
    assert_eq!(trade.said.len(), 4);
    assert!(trade.said[1..].iter().all(|it| it.adjustments.is_empty()));
    assert!(
        trade
            .said
            .iter()
            .all(|it| it.desired.unwrap().price == px(152))
    );

    // A part of a micro-dollar is not left away: it could be the profit that was asked for.
    let mut trade = Guarded::entering(manual(Some(1)));
    let placed = trade.fills_at(1, "A", 4, 120);
    assert_eq!(placed[0], "sell 4 at 1.21");
    let exact = &trade.last().adjustments[0].configured;
    assert_eq!(*exact, SettingValue::Px(Px::from_micros(1_200_002)));
}

/// 13 §2: the mean is that of every buy of the trade, also of what is sold already.
#[test]
fn a_partial_exit_between_two_buys_does_not_change_the_mean() {
    let mut trade = Guarded::covered();
    trade.fills(2, "S", 4);
    // 4 at 1.20 and 4 at 1.40 are 1.30 in the mean. What is held has cost 1.40.
    let placed = trade.fills_at(1, "B", 4, 140);
    assert_eq!(placed, ["sell 4 at 1.63", "OBLIGATED 4 0 4"]);
}

/// The owner has changed the price of the target in place. It stays until the price or the quantity
/// that is wanted changes.
#[test]
fn a_change_of_the_owner_stands_until_something_else_is_wanted() {
    let mut trade = Guarded::covered();
    let order_id = trade.orders[1];
    let step = trade.desk.wants_changed(order_id, 4, 160);
    trade.desk.step(What::Release(record_of(&step)));
    // While it waits for its answer, the order is not replaced.
    let waits = ["GAP 6 4 4: SELL_WOULD_EXCEED_LONG"];
    assert_eq!(trade.fills(1, "B", 2), waits);
    trade.takes_back("B", 2);
    let changed = terms(Side::Sell, 4, 160);
    let settled = told_of(shown(order_id, ReportSource::Stream, changed, 0));
    assert_eq!(trade.does(settled), ["COVERED 4 4 4"]);
    assert_eq!(trade.waits(SECOND), NOTHING);
    let more = trade.fills(1, "C", 2);
    assert_eq!(more, ["GAP 6 4 4", "cancel 2 REPLACEMENT"]);

    // One that has not left is not taken back for that.
    let mut trade = Guarded::covered();
    let step = trade.desk.wants_changed(trade.orders[1], 4, 160);
    assert_eq!(trade.fills(1, "B", 2), waits);
    let step = trade.desk.step(What::Release(record_of(&step)));
    assert_eq!((step.refused, step.commands.len()), (None, 1));

    // While a larger quantity is on its way, it can fill, and it is no cover yet.
    let mut trade = Guarded::covered();
    trade.desk.closed = Some(Closed {
        ended: None,
        next_open: None,
    });
    trade.fills(1, "B", 2);
    let step = trade.desk.wants_changed(trade.orders[1], 6, 150);
    assert_eq!(trade.reads(&step), ["GAP 6 4 6: SESSION_CLOSED"]);
}

#[test]
fn t_fsm_267_outside_its_session_the_obligation_stands_and_nothing_is_placed() {
    let mut trade = Guarded::covered();
    trade.desk.closed = Some(Closed {
        ended: Some("20261111".parse().unwrap()),
        next_open: Some("20261112 08:30 America/Chicago".to_owned()),
    });
    let closed = "SESSION_CLOSED";
    assert_eq!(trade.fills(1, "B", 1), [format!("GAP 5 4 4: {closed}")]);
    let ended = trade.stands(2, ReportedStatus::Expired, 0);
    assert_eq!(ended, [format!("OBLIGATED 5 0 0: {closed}")]);
    let ProtectionState::Obligated {
        waits_for: Some(reason),
    } = &trade.last().state
    else {
        panic!("{:?}", trade.last());
    };
    let evidence = [
        ("instrument", "SPY"),
        ("session_date", "20261111"),
        ("next_open", "20261112 08:30 America/Chicago"),
        (
            "next_step",
            "Nothing to do: the protective sell is placed when it opens.",
        ),
    ];
    let evidence = evidence.map(|(name, text)| (name, EvidenceValue::Text(text.to_owned())));
    assert_eq!(*reason, Reason::new(ReasonCode::SessionClosed, evidence));
    assert_eq!(trade.waits(SECOND), NOTHING);
    // The day order has ended with its session, and that is no refusal.
    trade.desk.closed = None;
    let placed = ["sell 5 at 1.50", "OBLIGATED 5 0 5"];
    assert_eq!(trade.waits(100 * MS), placed);

    // Nor is one that was refused before it closed.
    let mut trade = Guarded::covered();
    trade.stands(2, rejection(), 0);
    trade.desk.closed = Some(Closed {
        ended: None,
        next_open: None,
    });
    assert_eq!(
        trade.waits(100 * MS),
        [format!("OBLIGATED 4 0 0: {closed}")]
    );
    trade.desk.closed = None;
    let placed = ["sell 4 at 1.50", "OBLIGATED 4 0 4"];
    assert_eq!(trade.waits(100 * MS), placed);

    // The engine was not there when it closed, and hears of the end only after the next open.
    let mut trade = Guarded::covered();
    trade.connection(ConnectionChange::Lost);
    trade.desk.next_session = Some(TsNs(START + SECOND));
    trade.waits(SECOND);
    trade.connection(ConnectionChange::SignedIn);
    let mut at_once = trade.copy();
    assert_eq!(trade.stands(2, ReportedStatus::Expired, 0), placed);
    // One of the new session that ends by itself is refused like any other.
    trade.leaves();
    trade.works(3, 0);
    let refused = ["OBLIGATED 4 0 0: VENUE_REJECTED none"];
    assert_eq!(trade.stands(3, ReportedStatus::Expired, 0), refused);
    // And so is one that the venue has rejected, whenever that is heard of.
    let refused = ["OBLIGATED 4 0 0: VENUE_REJECTED 201"];
    assert_eq!(at_once.stands(2, rejection(), 0), refused);
}

/// From the last trade on nothing is required, and the order counts until the venue has ended it.
#[test]
fn t_fsm_271_after_the_last_trade_nothing_is_required() {
    let mut trade = Guarded::covered();
    assert_eq!(trade.waits(CLOSE - trade.desk.now - 1), NOTHING);
    assert_eq!(trade.waits(1), ["NONE 0 4 4"]);
    assert_eq!(trade.last().desired, None);
    assert_eq!(trade.stands(2, ReportedStatus::Expired, 0), NOTHING);
    // Also where an exit ran.
    let mut trade = Guarded::exiting();
    assert_eq!(trade.waits(CLOSE - trade.desk.now), ["NONE 0 0 4"]);
}

#[test]
fn t_fsm_272_a_restart_asks_for_the_sell_before_it_places_another() {
    let mut trade = Guarded::covered();
    let unknown = "OBLIGATED 4 0 4: PROTECTION_STATE_UNKNOWN:order_unknown";
    assert_eq!(trade.restarts(), [unknown]);
    let order_id = trade.orders[1];
    let works = trade.does(answered(order_id, ReportedStatus::Working, 0));
    assert_eq!(works, ["COVERED 4 4 4"]);

    // A sell that was refused before is tried once more.
    let mut trade = Guarded::covered();
    trade.stands(2, rejection(), 0);
    assert_eq!(trade.restarts(), ["sell 4 at 1.50", "OBLIGATED 4 0 4"]);

    // So does a gap: what was there before is not known any more.
    let mut trade = Guarded::covered();
    trade.is_cancelled(2, 0);
    assert_eq!(trade.restarts(), ["sell 4 at 1.50", "OBLIGATED 4 0 4"]);

    // Nothing was required, and nothing is.
    let mut trade = Guarded::covered();
    trade.fills(2, "S", 4);
    assert_eq!(trade.restarts(), NOTHING);
}

/// 13 §3a: only what the venue has ended by itself is a refusal of these terms. Whose cancel it was
/// stands in the journal, so a restart between the cancel and its answer does not matter.
#[test]
fn t_fsm_272_a_cancel_of_the_engine_is_its_own_after_a_restart_too() {
    let placed = ["sell 4 at 1.50", "OBLIGATED 4 0 4"];
    // An exit has cleared the target, and after the restart nothing asks for the exit any more.
    let mut trade = Guarded::covered();
    let (order_id, cause) = (trade.orders[1], CancelCause::StopLadder);
    trade.does(What::Cancel { order_id, cause });
    trade.leaves();
    trade.restarts();
    assert_eq!(trade.is_cancelled(2, 0), placed);
    // This one nobody but the venue has ended.
    trade.leaves();
    trade.works(3, 0);
    trade.restarts();
    let refused = "OBLIGATED 4 0 0: VENUE_REJECTED none";
    assert_eq!(trade.is_cancelled(3, 0), [refused]);
    assert_eq!(trade.waits(SECOND), NOTHING);

    // A larger sell was to take its place, and is not needed any more.
    let mut trade = Guarded::covered();
    trade.fills(1, "B", 2);
    trade.leaves();
    trade.restarts();
    trade.takes_back("B", 2);
    assert_eq!(trade.is_cancelled(2, 0), placed);
}

/// The state says what is true now, so an engine that starts anew says the same. That nothing is
/// too much any more it says only with the list of the venue.
#[test]
fn a_restart_changes_nothing_of_a_sell_whose_position_is_gone() {
    let mut trade = Guarded::placing();
    let unknown = "OBLIGATED 4 0 4: PROTECTION_STATE_UNKNOWN:order_unknown";
    assert_eq!(trade.waits(ACK_TIMEOUT), [unknown]);
    assert_eq!(trade.takes_back("A", 4), ["OVERLAP_DETECTED 0 0 4"]);
    let mut again = trade.copy();
    assert_eq!(again.restarts(), NOTHING);
    let works = answered(trade.orders[1], ReportedStatus::Working, 0);
    let found = ["OVERLAP_DETECTED 0 4 4", "cancel 2 EXCESS_RULE"];
    assert_eq!(trade.does(works), found);
    let works = answered(trade.orders[1], ReportedStatus::Working, 0);
    assert_eq!(again.does(works), found);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["NONE 0 0 0"]);
    again.leaves();
    assert_eq!(again.is_cancelled(2, 0), ["OVERLAP_DETECTED 0 0 0"]);
    again.desk.asks_for_all();
    assert_eq!(again.does(listed(vec![])), ["NONE 0 0 0"]);
}

/// REQ-PRT-017: what the broker says it holds counts only when it is newer than the last execution.
#[test]
fn the_word_of_the_broker_bounds_a_sell_only_when_it_is_newer_than_the_last_fill() {
    // All is sold and the broker still shows 3, so it is asked again after the next fill.
    let differs = || {
        let mut trade = Guarded::covered();
        trade.fills(2, "S", 4);
        trade.does(holds(3));
        let placed = trade.fills(1, "B", 4);
        assert_eq!(placed, ["sell 4 at 1.50", "OBLIGATED 4 0 4"]);
        trade.leaves();
        trade.works(3, 0);
        trade
    };
    let bound = |trade: &Guarded, number: usize| {
        let source = trade.desk.account.bound_source(trade.orders[number - 1]);
        source.map(|it| (it.is_broker, it.is_snapshot_stale))
    };
    let mut trade = differs();
    assert_eq!(bound(&trade, 1), None, "a buy has none");
    assert_eq!(bound(&trade, 3), Some((false, true)));
    let mut agrees = trade.copy();
    agrees.does(holds(4));
    assert_eq!(bound(&agrees, 3), Some((false, false)));
    // The sell that works stays: an answer alone starts no cancel. The next one is smaller.
    assert_eq!(trade.does(holds(3)), NOTHING);
    assert_eq!(bound(&trade, 3), Some((true, false)));
    // Nor is it given up for a smaller one at a better price.
    let mut dearer = trade.copy();
    let paid_more = is_correction(2, fill(1, "B", 4, 124, 1));
    assert_eq!(dearer.does(heard_of(paid_more)), ["COVERED 4 4 4"]);
    let next = trade.stands(3, rejection(), 0);
    assert_eq!(next, ["sell 3 at 1.50", "OBLIGATED 4 0 3"]);
    trade.leaves();
    let works = trade.works(4, 0);
    assert_eq!(works, ["GAP 4 3 3: SELL_WOULD_EXCEED_LONG"]);
    assert_eq!(trade.waits(SECOND), NOTHING);
    // The entry fills: that answer says nothing about now.
    let bought = trade.fills(1, "C", 1);
    assert_eq!(bought, ["GAP 5 3 3", "cancel 4 REPLACEMENT"]);
    trade.leaves();
    let placed = trade.is_cancelled(4, 0);
    assert_eq!(placed, ["sell 5 at 1.50", "OBLIGATED 5 0 5"]);
    assert_eq!(bound(&trade, 5), Some((false, true)));

    // It holds none at all.
    let mut trade = differs();
    trade.does(holds(0));
    let refused = trade.stands(3, rejection(), 0);
    assert_eq!(refused, ["OBLIGATED 4 0 0: SELL_WOULD_EXCEED_LONG"]);
}

/// 13 §1: each trade on a contract has a sell of its own, for its own quantity and its own price.
#[test]
fn two_trades_on_one_contract_are_protected_each_by_itself() {
    let mut trade = Guarded::covered();
    trade.enters(Intent {
        expires_at: TsNs(START + APPROVED_FOR),
        entry: of_a_strategy(),
        ..intent(10)
    });
    let bought = trade.fills_at(3, "B", 2, 160);
    assert_eq!(bought, ["sell 2 at 2.00", "OBLIGATED 2 0 2"]);
    trade.leaves();
    assert_eq!(trade.works(4, 0), ["COVERED 2 2 2"]);
    assert_eq!(trade.fills(2, "S", 4), ["NONE 0 0 0"]);
    let bought = trade.fills_at(3, "C", 1, 160);
    assert_eq!(bought, ["GAP 3 2 2", "cancel 4 REPLACEMENT"]);
    trade.leaves();
    let placed = trade.is_cancelled(4, 0);
    assert_eq!(placed, ["sell 3 at 2.00", "OBLIGATED 3 0 3"]);
}

/// A sell in one contract takes nothing from the room in another, and too many of them there change
/// nothing here.
#[test]
fn a_trade_on_another_contract_has_a_room_of_its_own() {
    let mut trade = Guarded::covered();
    let another = "SPY:SPY:20261112:595:C";
    let mut intent = manual(Some(250_000));
    intent.expires_at = TsNs(START + APPROVED_FOR);
    let Entry::Manual { ticket, .. } = &mut intent.entry else {
        panic!("{intent:?}");
    };
    ticket.contract = another.parse().unwrap();
    trade.enters(intent);
    let bought = ExecutionReport {
        contract: in_contract(another),
        ..fill(3, "B", 2, 120, 1)
    };
    let placed = trade.does(heard_of(bought));
    assert_eq!(placed, ["sell 2 at 1.50", "OBLIGATED 2 0 2"]);
    trade.leaves();
    trade.works(4, 0);
    // The owner has sold one of them at the broker.
    let sold = ExecutionReport {
        contract: in_contract(another),
        ..fill(77, "O", -1, 150, 1)
    };
    let ended = trade.does(heard_of(sold));
    assert_eq!(ended, ["OVERLAP_DETECTED 2 2 2", "cancel 4 EXCESS_RULE"]);
    let bought = trade.fills(1, "C", 2);
    assert_eq!(bought, ["GAP 6 4 4", "cancel 2 REPLACEMENT"]);
}

/// The sells of the trade that it continues fill for it, so they count for it.
#[test]
fn a_trade_that_continues_another_one_counts_its_sells() {
    let mut trade = Guarded::exiting();
    trade.fills(3, "S", 4);
    trade.is_cancelled(1, 4);
    trade.desk.broker_holds_nothing();
    for id in ["A", "S"] {
        trade.does(charged(fees(id, 1, 100, None)));
    }
    let late = trade.fills(1, "B", 2);
    let sell = ["sell 2 at 1.50", "OBLIGATED 2 0 2"];
    assert_eq!(late[..2], sell, "{late:?}");
    let of = |number| trade.order(number).created().trade_id;
    assert_ne!(of(4), of(1));
    assert_eq!(trade.copy().leaves(), ["PLACING 2 0 2"]);
    let back = trade.works(2, 0);
    // Its own sell had not left yet, so it ends at once.
    assert_eq!(back, ["OVERLAP_DETECTED 2 0 4", "cancel 2 CAME_BACK"]);
}

/// The trades of an account become more with every day, and a step may not take longer for them.
#[test]
fn a_trade_that_has_ended_is_judged_no_more() {
    let judged_in_a_tick = |trade: &mut Guarded| {
        trade.desk.sessions_asked.take();
        assert_eq!(trade.waits(100 * MS), NOTHING);
        trade.desk.sessions_asked.get()
    };
    let mut trade = Guarded::buying();
    let mut while_one_is_open = Vec::new();
    for _ in 0..4 {
        let entry = trade.orders.len();
        let ids = ["B", "S"].map(|side| format!("{side}{entry}"));
        trade.fills(entry, &ids[0], 10);
        trade.leaves();
        trade.works(entry + 1, 0);
        while_one_is_open.push(judged_in_a_tick(&mut trade));
        trade.fills(entry + 1, &ids[1], 10);
        trade.desk.broker_holds_nothing();
        for id in ids {
            trade.does(charged(fees(&id, 1, 100, None)));
        }
        assert_eq!(judged_in_a_tick(&mut trade), 0);
        // Nor is it after a restart.
        let mut again = trade.copy();
        again.restarts();
        assert_eq!(judged_in_a_tick(&mut again), 0);
        trade.enters(manual(Some(250_000)));
    }
    let first = while_one_is_open[0];
    assert!(first > 0);
    assert_eq!(while_one_is_open, [first; 4]);
}
