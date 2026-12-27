//! What becomes of a position at the expiry of its contract (08 §Trade cycle, 09 §5a, ADR-0051).

use super::ledger::{SECOND, charged, fees, heard_of, key};
use super::receipt::fee_table;
use super::trade::{ANOTHER_ACCOUNT, Cycle, NOTHING, ends, fill, in_contract, positions};
use super::*;
use intellect_core::contract::AllocationId;
use intellect_core::enums::Structure;
use intellect_core::event::{
    AllocationChanged, ExecutionCorrected, TradePlanned, TradeStateChanged,
};
use intellect_core::num::Pct;
use intellect_core::trading_types::{
    Delivery, EntryKind, ExpiryOutcome, ExpiryReport, Lot, ReceiptReturn, ReceiptStatus,
    SettlementPrice, SettlementSource, TradeSource, TradeState,
};

const SPX_CALL: &str = "SPXW:SPX:20261112:5900:C";
const SPX_PUT: &str = "SPXW:SPX:20261112:5900:P";
pub(super) const SPY_CALL: &str = "SPY:SPY:20261112:500:C";
const SPY_PUT: &str = "SPY:SPY:20261112:500:P";
const PENDING: [&str; 1] = ["T1 EXPIRY_PENDING_SETTLEMENT"];

/// With another contract than the others of this test.
pub(super) fn intent_in(contract: &str, qty: u32) -> Intent {
    let mut approved = intent(qty);
    if let Entry::Manual { ticket, .. } = &mut approved.entry {
        ticket.contract = contract.parse().unwrap();
    }
    approved
}

/// An execution in this contract.
fn fills(cycle: &mut Cycle, number: u32, id: &str, qty: i64, cents: i64) -> Vec<String> {
    let contract = in_contract(cycle.desk.contract);
    cycle.does(heard_of(ExecutionReport {
        contract,
        ..fill(number, id, qty, cents, 1)
    }))
}

/// Holds so many of these contracts at this price: plus is bought. Minus is what a trade has sold
/// that had bought nothing. The time is the start.
fn holding(contract: &'static str, qty: i64, cents: i64) -> Cycle {
    let mut cycle = Cycle::new();
    cycle.desk.contract = contract;
    let contracts = u32::try_from(qty.abs()).unwrap();
    cycle.enters_with(intent_in(contract, contracts));
    if qty > 0 {
        fills(&mut cycle, 1, "B1", qty, cents);
    } else {
        cycle.exits(contracts);
        fills(&mut cycle, 2, "S1", qty, cents);
    }
    cycle
}

/// The same after the close.
fn pending(contract: &'static str, qty: i64, cents: i64) -> Cycle {
    let mut cycle = holding(contract, qty, cents);
    assert_eq!(cycle.waits(CLOSE / SECOND), PENDING);
    cycle
}

fn dollars_and_price(cash: i128, settlement: Option<i64>) -> Delivery {
    Delivery {
        cash: usd(cash),
        settlement_px: settlement.map(px),
    }
}

fn settled(cash: i128, settlement: Option<i64>) -> ExpiryOutcome {
    ExpiryOutcome::CashSettled(dollars_and_price(cash, settlement))
}

fn exercised(cash: i128, settlement: Option<i64>) -> ExpiryOutcome {
    ExpiryOutcome::Exercised(dollars_and_price(cash, settlement))
}

fn assigned(cash: i128, settlement: Option<i64>) -> ExpiryOutcome {
    ExpiryOutcome::Assigned(dollars_and_price(cash, settlement))
}

/// What became of so many contracts, plus of a long position.
pub(super) fn end(contract: &str, id: &str, qty: i64, outcome: ExpiryOutcome) -> ExpiryReport {
    ExpiryReport {
        key: key(id, 1),
        contract: in_contract(contract),
        qty: Qty::new(qty),
        outcome,
        venue_ts: Some(TsNs(START + CLOSE + SECOND)),
    }
}

fn told_end(report: ExpiryReport) -> What {
    heard(VenueReport::Expiry(report))
}

/// It answers that it holds nothing of this contract.
fn holds_none(contract: &str) -> What {
    positions(ReportSource::Query, &[(contract, 0)])
}

/// The end of all that is held, as the broker reports it, and the entry that it makes.
fn entry_of(contract: &'static str, qty: i64, cents: i64, outcome: ExpiryOutcome) -> Vec<String> {
    let mut cycle = pending(contract, qty, cents);
    let said = cycle.does(told_end(end(contract, "X1", qty, outcome)));
    assert_eq!(said[0], "X1.1 T1", "{said:?}");
    cycle.posts()
}

#[test]
fn t_fsm_164_what_is_held_at_the_close_waits_for_its_outcome() {
    for is_exiting in [false, true] {
        let mut cycle = holding(SPX_CALL, 2, 400);
        if is_exiting {
            assert_eq!(cycle.exits(2), ["T1 EXITING"]);
        }
        cycle.desk.now = CLOSE - 1;
        assert_eq!(cycle.does(What::Tick), NOTHING);
        cycle.desk.now = CLOSE;
        assert_eq!(cycle.does(What::Tick), PENDING);
        // It stays, whatever is asked or decided. Nothing says that the position is gone.
        assert_eq!(cycle.does(holds_none(SPX_CALL)), ["asks"]);
        assert_eq!(cycle.exits(2), NOTHING);
        assert_eq!(cycle.waits(3_600), NOTHING);
        assert!(cycle.issued.is_empty());
    }
}

#[test]
fn t_fsm_164_a_trade_that_holds_nothing_stays_as_it_is() {
    // The entry works, the trade is flat with its entry at work, and it is flat for good.
    let mut works = Cycle::working(10);
    assert_eq!(works.waits(CLOSE / SECOND), NOTHING);
    let mut flat = Cycle::working(10);
    flat.fills(1, "B1", 4, 400, 1);
    flat.exits(4);
    flat.fills(2, "S1", -4, 420, 2);
    assert_eq!(flat.does(holds_none(CONTRACT)), ["T1 FLAT_ENTRY_WORKING"]);
    assert_eq!(flat.waits(CLOSE / SECOND), NOTHING);
    let mut final_one = Cycle::flat(10);
    assert_eq!(final_one.waits(CLOSE / SECOND), NOTHING);
    // All is sold, and only the broker's word is missing: there will be no outcome.
    let mut sold = Cycle::sold(10);
    assert_eq!(sold.waits(CLOSE / SECOND), NOTHING);
    let closed = sold.does(holds_none(CONTRACT));
    assert_eq!(closed[0], "T1 FLAT_PENDING_FINAL");

    // What fills before the close and is reported after it opens the trade and leaves it pending.
    for cycle in [&mut works, &mut flat] {
        let bought = cycle.fills(1, "B2", 6, 400, 3);
        let expected = ["B2.1 T1", "T1 OPEN", "T1 EXPIRY_PENDING_SETTLEMENT"];
        assert_eq!(bought, expected);
    }
}

/// 09 §5a, each row of its two tables with its worked examples.
#[test]
fn t_acc_013_every_outcome_books_the_entry_of_its_row() {
    let worthless = ExpiryOutcome::Worthless;
    for (contract, qty, cents, outcome, expected) in [
        (
            SPX_CALL,
            2,
            400,
            worthless,
            "Dr CASH 0, Cr POS 800, Dr PNL:REALIZED 800",
        ),
        (
            SPY_PUT,
            -2,
            150,
            worthless,
            "Dr CASH 0, Dr POS 300, Cr PNL:REALIZED 300",
        ),
        (
            SPX_CALL,
            2,
            400,
            settled(1_500, Some(590_750)),
            "Dr CASH 1500, Cr POS 800, Cr PNL:REALIZED 700",
        ),
        (
            SPX_PUT,
            2,
            400,
            settled(200, Some(589_900)),
            "Dr CASH 200, Cr POS 800, Dr PNL:REALIZED 600",
        ),
        (
            SPX_CALL,
            -1,
            400,
            settled(-750, Some(590_750)),
            "Cr CASH 750, Dr POS 400, Dr PNL:REALIZED 350",
        ),
        (
            SPX_PUT,
            -1,
            400,
            settled(-100, Some(589_900)),
            "Cr CASH 100, Dr POS 400, Cr PNL:REALIZED 300",
        ),
        // The first worked example of the deliveries, and the second.
        (
            SPY_CALL,
            1,
            200,
            exercised(-50_000, Some(50_300)),
            "Cr CASH 50000, Cr POS 200, Dr POS:STK:SPY 50300, Cr PNL:REALIZED 100",
        ),
        (
            SPY_PUT,
            -1,
            150,
            assigned(-50_000, Some(49_800)),
            "Cr CASH 50000, Dr POS 150, Dr POS:STK:SPY 49800, Dr PNL:REALIZED 50",
        ),
        (
            SPY_PUT,
            2,
            200,
            exercised(100_000, Some(49_700)),
            "Dr CASH 100000, Cr POS 400, Cr POS:STK:SPY 99400, Cr PNL:REALIZED 200",
        ),
        (
            SPY_CALL,
            -1,
            150,
            assigned(50_000, Some(50_300)),
            "Dr CASH 50000, Dr POS 150, Cr POS:STK:SPY 50300, Dr PNL:REALIZED 150",
        ),
        // Out of the money the value is below zero: here by 0.40.
        (
            SPY_PUT,
            -1,
            150,
            assigned(-50_000, Some(50_040)),
            "Cr CASH 50000, Dr POS 150, Dr POS:STK:SPY 50040, Cr PNL:REALIZED 190",
        ),
        // At the strike a delivery is worth nothing by itself.
        (
            SPY_CALL,
            1,
            200,
            exercised(-50_000, Some(50_000)),
            "Cr CASH 50000, Cr POS 200, Dr POS:STK:SPY 50000, Dr PNL:REALIZED 200",
        ),
    ] {
        let posts = entry_of(contract, qty, cents, outcome);
        assert_eq!(posts, [format!("SETTLEMENT X1.1: {expected}")]);
    }
}

#[test]
fn t_fsm_165_the_trade_is_flat_when_its_outcome_is_booked_and_the_broker_holds_nothing() {
    let mut cycle = pending(SPX_CALL, 2, 400);
    cycle.pays("B1", 130);
    let outcome = settled(1_500, Some(590_750));
    let booked = cycle.does(told_end(end(SPX_CALL, "X1", 2, outcome)));
    assert_eq!(booked, ["X1.1 T1", "asks"]);
    let flat = [
        "T1 FLAT_PENDING_FINAL",
        "R1.0 T1 PROVISIONAL 700 - 1.3 = 698.7",
    ];
    assert_eq!(cycle.does(holds_none(SPX_CALL)), flat);
    let end = ["R1.1 T1 FINAL 700 - 6.3 = 693.7", "T1 CLOSED_FINAL"];
    assert_eq!(cycle.pays("X1", 500), end);

    // The value of the settlement is the exit of the receipt.
    let figures = &cycle.issued[1].figures;
    assert_eq!(
        (figures.entry_vwap, figures.exit_vwap),
        (Some(px(400)), Some(px(750)))
    );
    assert_eq!(figures.last_exit_ts, TsNs(START + CLOSE + SECOND));
    assert_eq!(figures.lots[0].closed_by, [key("X1", 1)]);

    // The broker says the same again.
    let again = end_again(&mut cycle, outcome);
    assert_eq!(again, NOTHING);
}

fn end_again(cycle: &mut Cycle, outcome: ExpiryOutcome) -> Vec<String> {
    cycle.does(told_end(end(SPX_CALL, "X1", 2, outcome)))
}

/// Each open lot needs its outcome: one report for a part of them settles nothing.
#[test]
fn t_fsm_165_all_that_is_held_needs_an_outcome() {
    let mut cycle = pending(SPX_CALL, 3, 400);
    let one = end(SPX_CALL, "X1", 1, settled(750, Some(590_750)));
    let said = cycle.does(told_end(one));
    assert_eq!(said, ["X1.1 T1", "broker says 1, ledger 3", "asks"]);
    assert_eq!(cycle.posts(), NOTHING);
    // An answer that names the same number settles nothing either.
    let three = positions(ReportSource::Query, &[(SPX_CALL, 3)]);
    assert_eq!(cycle.does(three), NOTHING);
    let two = end(SPX_CALL, "X2", 2, settled(1_500, Some(590_750)));
    assert_eq!(cycle.does(told_end(two)), ["X2.1 T1", "asks"]);
    let posts = [
        "SETTLEMENT X1.1: Dr CASH 750, Cr POS 400, Cr PNL:REALIZED 350",
        "SETTLEMENT X2.1: Dr CASH 1500, Cr POS 800, Cr PNL:REALIZED 700",
    ];
    assert_eq!(cycle.posts(), posts);
    let flat = [
        "broker agrees",
        "T1 FLAT_PENDING_FINAL",
        "R1.0 T1 PROVISIONAL 1050 - 0 = 1050",
    ];
    assert_eq!(cycle.does(holds_none(SPX_CALL)), flat);
}

/// 09 §5a: the shares are a position of their own, which nobody planned and nobody manages.
#[test]
fn t_fsm_166_delivered_shares_open_an_external_trade() {
    let mut cycle = pending(SPY_PUT, 2, 200);
    let report = end(SPY_PUT, "X1", 2, exercised(100_000, Some(49_700)));
    let step = cycle.desk.step(told_end(report));
    let of_option = step.records[0].correlation_id;
    let record = |at: usize| &step.records[at];
    let Event::TradePlanned(planned) = &record(3).event else {
        panic!("{step:?}");
    };
    let trade_id = planned.trade_id;
    assert_ne!(Some(trade_id.into()), of_option);
    let account: AccountRef = ACCOUNT.parse().unwrap();
    let expected = TradePlanned {
        trade_id,
        account: account.clone(),
        book: Book::Paper,
        continuation_of: None,
        source: TradeSource::External,
        management: Management::Unresolved,
        instrument: UnderlyingId::Spy,
        structure: Structure::Single,
        config_version: 43,
        vix_at_entry: None,
    };
    assert_eq!(*planned, expected);
    let state = TradeState::Open;
    let opened = Event::TradeStateChanged(TradeStateChanged { trade_id, state });
    assert_eq!(record(4).event, opened);
    let exposure = ExposureKey {
        account,
        holding: Holding::DeliveredStock(UnderlyingId::Spy),
    };
    // The holder of a put gives the shares.
    let shares = Qty::new(-200);
    let held = AllocationChanged {
        allocation: AllocationId { exposure, trade_id },
        management: Management::Unresolved,
        open_qty: shares,
        avg_cost: Some(px(49_700)),
        lots: vec![Lot {
            opened_by: key("X1", 1),
            qty_open: shares,
            qty_remaining: shares,
            cost: Some(px(49_700)),
            opened_ts: TsNs(START + CLOSE + SECOND),
        }],
        execution: Some(key("X1", 1)),
    };
    assert_eq!(record(5).event, Event::AllocationChanged(held));
    assert_eq!(step.records.len(), 6);
    for record in &step.records[1..] {
        assert_eq!(record.causation_id, Some(step.records[0].event_id.into()));
    }
    for record in &step.records[3..] {
        assert_eq!(record.correlation_id, Some(trade_id.into()));
    }

    // The option's own trade ends. The broker is compared with the shares too.
    assert_eq!(cycle.reads(&step).last().unwrap(), "asks");
    let all = positions(ReportSource::Query, &[(SPY_PUT, 0)]);
    let VenueReport::Positions { positions, .. } = report_of(&all) else {
        panic!("{all:?}");
    };
    let mut positions = positions.clone();
    let mut stock = positions[0].clone();
    stock.contract.holding = Some(Holding::DeliveredStock(UnderlyingId::Spy));
    stock.qty = Qty::new(-100);
    positions.push(stock);
    let answer = heard(VenueReport::Positions {
        answer_to: Some(NO),
        account: ACCOUNT.parse().unwrap(),
        positions,
    });
    let flat = [
        "broker says -100, ledger -200",
        "T1 FLAT_PENDING_FINAL",
        "R1.0 T1 PROVISIONAL 200 - 0 = 200",
    ];
    assert_eq!(cycle.does(answer), flat);
}

fn report_of(what: &What) -> &VenueReport {
    let What::Report(report) = what else {
        panic!("{what:?}");
    };
    report
}

#[test]
fn t_fsm_167_without_an_outcome_in_time_the_trade_stays_and_differs() {
    let mut cycle = pending(SPX_CALL, 2, 400);
    cycle.desk.now = CLOSE + SETTLEMENT_REPORT - 1;
    assert_eq!(cycle.does(What::Tick), NOTHING);
    cycle.desk.now = CLOSE + SETTLEMENT_REPORT;
    let late = ["broker says nothing, ledger 2", "asks"];
    assert_eq!(cycle.does(What::Tick), late);
    // No answer about what is held ends that, and it is said once.
    for qty in [0, 2] {
        let answer = positions(ReportSource::Query, &[(SPX_CALL, qty)]);
        assert_eq!(cycle.does(answer), NOTHING);
        assert_eq!(cycle.waits(86_400), NOTHING);
    }
    // The outcome does, and then the word of the broker.
    let report = end(SPX_CALL, "X1", 2, ExpiryOutcome::Worthless);
    assert_eq!(cycle.does(told_end(report)), ["X1.1 T1", "asks"]);
    let flat = [
        "broker agrees",
        "T1 FLAT_PENDING_FINAL",
        "R1.0 T1 PROVISIONAL -800 - 0 = -800",
    ];
    assert_eq!(cycle.does(holds_none(SPX_CALL)), flat);
}

#[test]
fn t_fsm_242_a_sell_from_before_the_close_leaves_the_rest_pending() {
    let mut cycle = holding(SPX_CALL, 3, 400);
    cycle.exits(3);
    cycle.waits(CLOSE / SECOND);
    assert_eq!(fills(&mut cycle, 2, "S1", -1, 420), ["S1.1 T1"]);
    // The broker's outcome is for what is left.
    let two = end(SPX_CALL, "X1", 2, settled(1_500, Some(590_750)));
    assert_eq!(cycle.does(told_end(two)), ["X1.1 T1"]);
    let posts = ["SETTLEMENT X1.1: Dr CASH 1500, Cr POS 800, Cr PNL:REALIZED 700"];
    assert_eq!(cycle.posts(), posts);

    // It can also come after the outcome, which fits only then.
    let mut cycle = holding(SPX_CALL, 3, 400);
    cycle.exits(3);
    cycle.waits(CLOSE / SECOND);
    let two = end(SPX_CALL, "X1", 2, settled(1_500, Some(590_750)));
    let said = cycle.does(told_end(two));
    assert_eq!(said, ["X1.1 T1", "broker says 2, ledger 3", "asks"]);
    let sold = fills(&mut cycle, 2, "S1", -1, 420);
    assert_eq!(sold, ["S1.1 T1", "asks"]);
    let posts = [
        "FILL S1.1: Dr CASH 420, Cr POS 400, Cr PNL:REALIZED 20",
        "SETTLEMENT X1.1: Dr CASH 1500, Cr POS 800, Cr PNL:REALIZED 700",
    ];
    assert_eq!(cycle.posts(), posts);

    // With nothing left the trade is flat as any other.
    let mut cycle = holding(SPX_CALL, 3, 400);
    cycle.exits(3);
    cycle.waits(CLOSE / SECOND);
    assert_eq!(fills(&mut cycle, 2, "S1", -3, 420), ["S1.1 T1", "asks"]);
    let flat = ["T1 FLAT_PENDING_FINAL", "R1.0 T1 PROVISIONAL 60 - 0 = 60"];
    assert_eq!(cycle.does(holds_none(SPX_CALL)), flat);
}

/// Two trades that hold 2 and 3 of a contract after its close.
pub(super) fn two_pending(contract: &'static str) -> Cycle {
    let mut cycle = holding(contract, 2, 400);
    cycle.enters_with(intent_in(contract, 3));
    fills(&mut cycle, 2, "B2", 3, 500);
    let both = [
        "T1 EXPIRY_PENDING_SETTLEMENT",
        "T2 EXPIRY_PENDING_SETTLEMENT",
    ];
    assert_eq!(cycle.waits(CLOSE / SECOND), both);
    cycle
}

/// ADR-0051, point 6: each trade closes its own quantity at the same price.
#[test]
fn one_outcome_is_divided_among_the_trades_that_hold_the_contract() {
    let first = "Dr CASH 1500, Cr POS 800, Cr PNL:REALIZED 700";
    let second = "Dr CASH 2250, Cr POS 1500, Cr PNL:REALIZED 750";
    let mut cycle = two_pending(SPX_CALL);
    let five = end(SPX_CALL, "X1", 5, settled(3_750, Some(590_750)));
    assert_eq!(cycle.does(told_end(five)), ["X1.1 nobody", "asks"]);
    let posts = [
        format!("SETTLEMENT X1.1: {first}"),
        format!("SETTLEMENT X1.1: {second}"),
    ];
    assert_eq!(cycle.posts(), posts);
    let flat = [
        "T1 FLAT_PENDING_FINAL",
        "R1.0 T1 PROVISIONAL 700 - 0 = 700",
        "T2 FLAT_PENDING_FINAL",
        "R2.0 T2 PROVISIONAL 750 - 0 = 750",
    ];
    assert_eq!(cycle.does(holds_none(SPX_CALL)), flat);

    // Its fee is one, and the first trade has it. The other needs none of its own.
    cycle.pays("B1", 100);
    cycle.pays("B2", 100);
    let mut both = cycle.pays("X1", 500);
    both.sort();
    let end = [
        "R1.1 T1 FINAL 700 - 6 = 694",
        "R2.1 T2 FINAL 750 - 1 = 749",
        "T1 CLOSED_FINAL",
        "T2 CLOSED_FINAL",
    ];
    assert_eq!(both, end);

    // Two reports that end alike are one, whoever has which. The second trade shares the first one.
    let mut cycle = two_pending(SPX_CALL);
    let one = end_of(SPX_CALL, "X1", 1);
    assert_eq!(cycle.does(told_end(one))[0], "X1.1 nobody");
    assert_eq!(cycle.posts(), NOTHING);
    assert_eq!(cycle.does(told_end(end_of(SPX_CALL, "X2", 4))).len(), 2);
    let posts = [
        "SETTLEMENT X1.1: Dr CASH 750, Cr POS 400, Cr PNL:REALIZED 350",
        "SETTLEMENT X2.1: Dr CASH 750, Cr POS 400, Cr PNL:REALIZED 350",
        "SETTLEMENT X2.1: Dr CASH 2250, Cr POS 1500, Cr PNL:REALIZED 750",
    ];
    assert_eq!(cycle.posts(), posts);
}

/// The broker takes one fee for it, so the estimate is one too.
#[test]
fn an_outcome_that_two_trades_share_has_one_estimate() {
    let mut cycle = two_pending(SPX_CALL);
    cycle.desk.fees = Some(FeeSchedule {
        exercise: usd(5),
        ..fee_table()
    });
    cycle.pays("B1", 100);
    cycle.pays("B2", 100);
    cycle.does(told_end(end_of(SPX_CALL, "X1", 5)));
    cycle.does(holds_none(SPX_CALL));
    cycle.waits(30 * 60);
    let estimate = "FEE_ESTIMATE X1.1: Dr FEES:COMMISSION 5, Cr CASH 5";
    assert_eq!(cycle.posts(), [estimate]);
}

/// The broker delivers them for all five contracts, so they are one position.
#[test]
fn the_shares_of_an_outcome_that_two_trades_share_are_one_position() {
    let mut cycle = two_pending(SPY_CALL);
    let five = end(SPY_CALL, "X1", 5, exercised(-250_000, Some(50_300)));
    let step = cycle.desk.step(told_end(five));
    let records = step.records.iter();
    let of_stock = records.filter_map(|it| match &it.event {
        Event::AllocationChanged(changed) => match changed.allocation.exposure.holding {
            Holding::DeliveredStock(_) => Some(changed.open_qty.get()),
            Holding::Contract(_) => None,
        },
        _ => None,
    });
    assert_eq!(of_stock.collect::<Vec<_>>(), [500]);
}

/// So many contracts, settled at 7.50.
fn end_of(contract: &str, id: &str, qty: i64) -> ExpiryReport {
    end(
        contract,
        id,
        qty,
        settled(i128::from(qty) * 750, Some(590_750)),
    )
}

/// 19 §4: what a flatten of all has left out is worked out again for its moment. A fill of that very
/// moment counts, and from the last trade of the contract on nothing of it can be sold.
#[test]
fn what_a_flatten_leaves_out_is_that_of_its_moment() {
    let cycle = holding(SPX_CALL, 2, 400);
    let left_out = |at: i64| {
        let session = |_, _| Ok("20261112".parse().unwrap());
        cycle.desk.account.left_out_at(TsNs(at), &session)
    };
    let ledger = &cycle.desk.account.trades.ledger;
    let share = ledger.all().next().unwrap();
    let mut seconds = (0..10).map(|second| START + second * SECOND);
    let bought = seconds.find(|at| share.held_at(TsNs(*at)) == 2);
    let bought = bought.unwrap();
    assert_eq!(share.held_at(TsNs(bought - 1)), 0);
    let last = share.series.times.last_trade().0;
    assert_eq!(left_out(last - 1), []);
    let gone = [(share.id.trade_id, Refusal::NoTrade(share.id.trade_id))];
    assert_eq!(left_out(last), gone);
}

/// ADR-0051, point 6: with other numbers nothing is booked and the two differ.
#[test]
fn an_outcome_of_another_quantity_books_nothing() {
    for (qty, cash) in [(4, 3_000), (6, 4_500), (-5, -3_750)] {
        let mut cycle = two_pending(SPX_CALL);
        let report = end(SPX_CALL, "X1", qty, settled(cash, Some(590_750)));
        let differs = format!("broker says {qty}, ledger 5");
        let said = cycle.does(told_end(report));
        assert_eq!(said, ["X1.1 nobody".to_owned(), differs, "asks".to_owned()]);
        assert_eq!(cycle.posts(), NOTHING);
        assert_eq!(cycle.does(holds_none(SPX_CALL)), NOTHING);
        assert_eq!(cycle.waits(3_600), NOTHING);
        assert!(cycle.issued.is_empty());
    }
}

/// ADR-0051, point 6: only the owner can say which trade was exercised and which was not.
#[test]
fn outcomes_of_two_kinds_are_not_divided_among_two_trades() {
    let reports = [
        end(SPY_CALL, "X1", 2, exercised(-100_000, Some(50_300))),
        end(SPY_CALL, "X2", 3, ExpiryOutcome::Worthless),
    ];
    let mut cycle = two_pending(SPY_CALL);
    for report in reports.clone() {
        cycle.does(told_end(report));
        assert_eq!(cycle.posts(), NOTHING);
    }
    assert_eq!(cycle.waits(3_600), NOTHING);

    // Of one trade both are.
    let mut cycle = pending(SPY_CALL, 5, 200);
    for report in reports {
        cycle.does(told_end(report));
    }
    let posts = [
        "SETTLEMENT X1.1: Cr CASH 100000, Cr POS 400, Dr POS:STK:SPY 100600, Cr PNL:REALIZED 200",
        "SETTLEMENT X2.1: Dr CASH 0, Cr POS 600, Dr PNL:REALIZED 600",
    ];
    assert_eq!(cycle.posts(), posts);
}

/// What each trade holds.
fn held(cycle: &Cycle) -> Vec<i64> {
    let ledger = &cycle.desk.account.trades.ledger;
    ledger.all().map(|share| share.held()).collect()
}

/// The outcomes that no trade has, and how much of each.
fn open_ends(cycle: &Cycle) -> Vec<(String, u32)> {
    let open = cycle.desk.account.unassigned();
    open.map(|(key, qty)| (key.native_exec_id().to_owned(), qty.get()))
        .collect()
}

fn is_of(cycle: &Cycle, id: &str, trade: usize) -> What {
    What::AssignSale {
        exec_key: key(id, 1),
        trade_id: cycle.trades[trade],
    }
}

fn exercised_so_many(id: &str, qty: i64) -> ExpiryReport {
    let cash = i128::from(qty) * -50_000;
    end(SPY_CALL, id, qty, exercised(cash, Some(50_300)))
}

/// 19 §4, 09 §5a, ADR-0051 point 6: the owner says which trade had which. What is left for the other
/// one needs no second word.
#[test]
fn the_owner_says_which_trade_was_exercised_and_which_was_not() {
    for (id, trade) in [("X1", 0), ("X2", 1)] {
        let mut cycle = two_pending(SPY_CALL);
        cycle.does(told_end(exercised_so_many("X1", 2)));
        cycle.does(told_end(end(SPY_CALL, "X2", 3, ExpiryOutcome::Worthless)));
        assert_eq!(
            open_ends(&cycle),
            [("X1".to_owned(), 2), ("X2".to_owned(), 3)]
        );
        cycle.desk.restart();
        let step = cycle.desk.step(is_of(&cycle, id, trade));
        assert_eq!(step.refused, None);
        cycle.reads(&step);
        let mut posts = cycle.posts();
        posts.sort();
        let expected = [
            "SETTLEMENT X1.1: Cr CASH 100000, Cr POS 800, Dr POS:STK:SPY 100600, Dr PNL:REALIZED 200",
            "SETTLEMENT X2.1: Dr CASH 0, Cr POS 1500, Dr PNL:REALIZED 1500",
        ];
        assert_eq!(posts, expected);
        assert_eq!((held(&cycle), open_ends(&cycle)), (vec![0, 0], vec![]));
        cycle.desk.restart();
        assert_eq!(held(&cycle), [0, 0]);
        // Nobody can say it twice.
        let step = cycle.desk.step(is_of(&cycle, id, trade));
        assert_eq!(
            super::sell_bound::refused(&step).code,
            ReasonCode::UnknownId
        );
    }
}

/// 19 §4: it takes at most what the trade holds, and for the rest the question stays open. The
/// shares of the whole outcome are one position from the first word on.
#[test]
fn what_is_left_of_an_outcome_waits_for_the_next_word() {
    let mut cycle = holding(SPY_CALL, 2, 400);
    for (number, qty) in [(2, 3), (3, 1)] {
        cycle.enters_with(intent_in(SPY_CALL, u32::try_from(qty).unwrap()));
        fills(&mut cycle, number, &format!("B{number}"), qty, 500);
    }
    cycle.waits(CLOSE / SECOND);
    cycle.does(told_end(exercised_so_many("X1", 4)));
    cycle.does(told_end(end(SPY_CALL, "X2", 2, ExpiryOutcome::Worthless)));
    let mut stock = Vec::new();
    for (trade, left, open) in [
        (
            0,
            vec![0, 3, 1],
            vec![("X1".to_owned(), 2), ("X2".to_owned(), 2)],
        ),
        (2, vec![0, 0, 0], vec![]),
    ] {
        let step = cycle.desk.step(is_of(&cycle, "X1", trade));
        assert_eq!(step.refused, None);
        let of_stock = step.records.iter().filter_map(|it| match &it.event {
            Event::AllocationChanged(it) => match it.allocation.exposure.holding {
                Holding::DeliveredStock(_) => Some(it.open_qty.get()),
                Holding::Contract(_) => None,
            },
            _ => None,
        });
        stock.extend(of_stock);
        assert_eq!((held(&cycle), open_ends(&cycle)), (left.clone(), open));
        cycle.desk.restart();
        assert_eq!(held(&cycle), left);
        // The same report again takes nothing back.
        let again = cycle.desk.step(told_end(exercised_so_many("X1", 4)));
        assert_eq!(again.records, []);
    }
    assert_eq!(stock, [400]);
}

/// Late fills after the first word: one trade holds one more and another one less, so the numbers fit
/// again. A second word gives the trade the rest beside what it has of this outcome, and not in its
/// place.
#[test]
fn a_second_part_of_an_outcome_counts_beside_the_first() {
    let mut cycle = holding(SPY_CALL, 2, 400);
    for (number, qty) in [(2, 3), (3, 1)] {
        cycle.enters_with(intent_in(SPY_CALL, u32::try_from(qty).unwrap()));
        fills(&mut cycle, number, &format!("B{number}"), qty, 500);
    }
    cycle.exits(1);
    cycle.waits(CLOSE / SECOND);
    cycle.does(told_end(exercised_so_many("X1", 4)));
    cycle.does(told_end(end(SPY_CALL, "X2", 2, ExpiryOutcome::Worthless)));
    cycle.does(is_of(&cycle, "X1", 0));
    assert_eq!(held(&cycle), [0, 3, 1]);
    fills(&mut cycle, 1, "B4", 1, 400);
    fills(&mut cycle, 4, "S4", -1, 400);
    assert_eq!(held(&cycle), [1, 3, 0]);
    for restarts in [false, true] {
        if restarts {
            cycle.desk.restart();
        } else {
            let step = cycle.desk.step(is_of(&cycle, "X1", 0));
            assert_eq!(step.refused, None);
        }
        assert_eq!((held(&cycle), open_ends(&cycle)), (vec![0, 0, 0], vec![]));
    }
}

/// Too much was sold of one trade, so two are long and one is short. The outcome of a long is never
/// that of the short one, also when the owner says so.
#[test]
fn an_outcome_is_never_given_to_the_other_side() {
    let mut cycle = holding(SPY_CALL, 2, 400);
    cycle.enters_with(intent_in(SPY_CALL, 1));
    fills(&mut cycle, 2, "B2", 1, 500);
    cycle.enters_with(intent_in(SPY_CALL, 3));
    cycle.exits(3);
    fills(&mut cycle, 4, "S1", -3, 500);
    assert_eq!(held(&cycle), [2, 1, -3]);
    cycle.waits(CLOSE / SECOND);
    cycle.does(told_end(exercised_so_many("X1", 2)));
    cycle.does(told_end(end(SPY_CALL, "X2", 1, ExpiryOutcome::Worthless)));
    cycle.does(told_end(end(SPY_CALL, "X3", -3, ExpiryOutcome::Worthless)));
    let before = held(&cycle);
    assert_eq!(before[..2], [2, 1]);
    let step = cycle.desk.step(is_of(&cycle, "X1", 2));
    let refused = super::sell_bound::refused(&step);
    assert_eq!(refused.code, ReasonCode::UnknownId);
    assert_eq!(held(&cycle), before);
}

/// ADR-0051, point 6: while the numbers do not fit nothing is booked, whoever says whose it is. Nor
/// for a trade of another contract, or for one that holds nothing any more.
#[test]
fn an_outcome_that_does_not_fit_is_of_nobody() {
    let is_refused = |cycle: &mut Cycle, id: &str, trade: usize| {
        let step = cycle.desk.step(is_of(cycle, id, trade));
        assert_eq!(
            super::sell_bound::refused(&step).code,
            ReasonCode::UnknownId
        );
        assert_eq!(step.records, []);
    };
    let mut cycle = two_pending(SPY_CALL);
    cycle.does(told_end(exercised_so_many("X1", 2)));
    is_refused(&mut cycle, "X1", 0);
    // The settlement price is not known, so nobody knows the value.
    let unpriced = end(SPY_CALL, "X2", 3, exercised(-150_000, None));
    cycle.does(told_end(unpriced));
    is_refused(&mut cycle, "X2", 1);
    assert_eq!(held(&cycle), [2, 3]);

    let mut cycle = two_pending(SPY_CALL);
    cycle.does(told_end(exercised_so_many("X1", 2)));
    cycle.does(told_end(end(SPY_CALL, "X2", 3, ExpiryOutcome::Worthless)));
    is_refused(&mut cycle, "X3", 0);
    cycle.does(is_of(&cycle, "X1", 0));
    is_refused(&mut cycle, "X1", 0);
    assert_eq!(held(&cycle), [0, 0]);
}

/// A lot that was sold too much is on the other side, and the broker has reported nothing of it.
#[test]
fn an_outcome_closes_only_lots_of_its_own_side() {
    let mut cycle = holding(SPX_CALL, 2, 400);
    cycle.enters_with(intent_in(SPX_CALL, 3));
    cycle.exits(3);
    fills(&mut cycle, 3, "S1", -3, 500);
    cycle.waits(CLOSE / SECOND);
    let said = cycle.does(told_end(end_of(SPX_CALL, "X1", 2)));
    assert_eq!(said, ["X1.1 nobody", "asks"]);
    let posts = ["SETTLEMENT X1.1: Dr CASH 1500, Cr POS 800, Cr PNL:REALIZED 700"];
    assert_eq!(cycle.posts(), posts);
    let said = cycle.does(told_end(end_of(SPX_CALL, "X2", -3)));
    assert_eq!(said, ["X2.1 T2", "asks"]);
    let posts = ["SETTLEMENT X2.1: Cr CASH 2250, Dr POS 1500, Dr PNL:REALIZED 750"];
    assert_eq!(cycle.posts(), posts);
}

/// 13 §1, ADR-0051 point 6: a sale at the broker is of nobody when the session closes, and the outcome
/// says how many were left. The word of the owner on the sale lets both be booked, each once, and
/// each trade has one receipt of each kind, whichever of the two came first.
#[test]
fn a_sale_that_is_assigned_after_the_close_settles_both_trades_once() {
    for is_told_first in [false, true] {
        for restarts in [false, true] {
            let mut cycle = holding(SPX_CALL, 2, 400);
            cycle.enters_with(intent_in(SPX_CALL, 3));
            fills(&mut cycle, 2, "B2", 3, 500);
            assert_eq!(fills(&mut cycle, 77, "O", -1, 600)[0], "O.1 nobody");
            cycle.waits(CLOSE / SECOND);
            let outcome = || told_end(end_of(SPX_CALL, "X1", 4));
            if is_told_first {
                cycle.does(outcome());
                assert_eq!(cycle.posts(), NOTHING);
            }
            assert_eq!(held(&cycle), [2, 3]);
            assert!(cycle.issued.is_empty());
            if restarts {
                cycle.desk.restart();
            }
            let step = cycle.desk.step(is_of(&cycle, "O", 1));
            assert_eq!(step.refused, None);
            cycle.reads(&step);
            let mut posts = cycle.posts();
            if !is_told_first {
                assert_eq!(held(&cycle), [2, 2]);
                cycle.does(outcome());
                posts.extend(cycle.posts());
            }
            let expected = [
                "FILL O.1: Dr CASH 600, Cr POS 500, Cr PNL:REALIZED 100",
                "SETTLEMENT X1.1: Dr CASH 1500, Cr POS 800, Cr PNL:REALIZED 700",
                "SETTLEMENT X1.1: Dr CASH 1500, Cr POS 1000, Cr PNL:REALIZED 500",
            ];
            assert_eq!(posts, expected);
            assert_eq!((held(&cycle), open_ends(&cycle)), (vec![0, 0], vec![]));
            for id in ["B1", "B2", "O", "X1"] {
                cycle.pays(id, 100);
            }
            // Each step before has asked the broker what it holds.
            while cycle.desk.is_asking_for_positions() {
                cycle.does(holds_none(SPX_CALL));
            }
            cycle.waits(30 * 60);
            // The same report and the same word again bring nothing.
            assert_eq!(cycle.does(outcome()), NOTHING);
            let step = cycle.desk.step(is_of(&cycle, "O", 1));
            let refused = super::sell_bound::refused(&step);
            assert_eq!(refused.code, ReasonCode::UnknownId);
            let issued = cycle.issued.iter();
            let gross: Vec<_> = issued
                .filter(|it| it.status == ReceiptStatus::Final)
                .map(|it| it.figures.gross)
                .collect();
            assert_eq!(gross, [usd(700), usd(600)], "{:?}", cycle.issued);
        }
    }
}

/// The value of an outcome, as its record has it, and what was booked of it.
fn value_of(contract: &'static str, outcome: ExpiryOutcome) -> (Option<SettlementPrice>, bool) {
    let mut cycle = pending(contract, 1, 200);
    value_in(&mut cycle, end(contract, "X1", 1, outcome))
}

fn value_in(cycle: &mut Cycle, report: ExpiryReport) -> (Option<SettlementPrice>, bool) {
    let step = cycle.desk.step(told_end(report));
    let Event::ExecutionConfirmed(ExecutionConfirmed {
        fact: BrokerFact::Expiry { closed_at, .. },
        ..
    }) = &step.records[0].event
    else {
        panic!("{step:?}");
    };
    let closed_at = *closed_at;
    cycle.reads(&step);
    (closed_at, !cycle.posts().is_empty())
}

const fn by_the_broker(price: Px) -> SettlementPrice {
    SettlementPrice {
        price,
        source: SettlementSource::BrokerReport,
    }
}

/// 09 §5a: the price of the report, and without one the official close, whenever that comes.
#[test]
fn a_delivery_waits_for_the_settlement_price() {
    let outcome = exercised(-50_000, None);
    let mut cycle = pending(SPY_CALL, 1, 200);
    let report = end(SPY_CALL, "X1", 1, outcome);
    assert_eq!(value_in(&mut cycle, report.clone()), (None, false));
    assert_eq!(cycle.waits(3_600), NOTHING);
    cycle.desk.official_close = Some(px(50_300));
    let step = cycle.desk.wait(SECOND);
    cycle.reads(&step);
    let Event::LedgerEntryPosted(entry) = &step.records[0].event else {
        panic!("{step:?}");
    };
    let at_close = |price| SettlementPrice {
        price,
        source: SettlementSource::OfficialClose,
    };
    let expected = EntryKind::Settlement {
        key: key("X1", 1),
        underlying: Some(at_close(px(50_300))),
    };
    assert_eq!(entry.kind, expected);

    // Known in time, it is in the record of the outcome.
    let mut cycle = pending(SPY_CALL, 1, 200);
    cycle.desk.official_close = Some(px(50_300));
    let value = value_in(&mut cycle, report);
    assert_eq!(value, (Some(at_close(px(300))), true));

    // The word of the broker goes before it.
    let mut cycle = pending(SPY_CALL, 1, 200);
    cycle.desk.official_close = Some(px(50_300));
    let report = end(SPY_CALL, "X1", 1, exercised(-50_000, Some(50_200)));
    let value = value_in(&mut cycle, report);
    assert_eq!(value, (Some(by_the_broker(px(200))), true));
}

#[test]
fn the_value_of_an_outcome_is_known_or_nothing_is_booked() {
    let known = |cents| (Some(by_the_broker(px(cents))), true);
    let unknown = (None, false);
    for (contract, outcome, expected) in [
        (SPX_CALL, ExpiryOutcome::Worthless, known(0)),
        // The cash alone says the value of a settlement in cash.
        (SPX_CALL, settled(750, None), known(750)),
        (SPX_PUT, settled(0, None), known(0)),
        (SPX_PUT, settled(0, Some(590_100)), known(0)),
        (SPX_CALL, settled(-1, None), unknown),
        // The cash and the price contradict each other.
        (SPX_CALL, settled(751, Some(590_750)), unknown),
        (SPX_CALL, settled(750, Some(590_751)), unknown),
        (SPX_CALL, settled(0, Some(0)), unknown),
        (SPY_CALL, exercised(-50_001, Some(50_300)), unknown),
        (SPY_CALL, exercised(50_000, Some(50_300)), unknown),
        (SPY_CALL, exercised(-50_000, Some(0)), unknown),
        // The outcome is none of this contract, or none of this side.
        (SPX_CALL, exercised(-590_000, Some(590_750)), unknown),
        (SPY_CALL, settled(300, Some(50_300)), unknown),
        (SPY_CALL, assigned(-50_000, Some(50_300)), unknown),
    ] {
        assert_eq!(value_of(contract, outcome), expected, "{outcome:?}");
    }
    // A part of a millionth for a share is no price.
    let cash = Money::from_micros(750_000_050, CurrencyCode::Usd);
    let settlement_px = None;
    let outcome = ExpiryOutcome::CashSettled(Delivery {
        cash,
        settlement_px,
    });
    assert_eq!(value_of(SPX_CALL, outcome), unknown);
    let mut short = pending(SPY_PUT, -1, 200);
    let report = end(SPY_PUT, "X1", -1, exercised(-50_000, Some(49_800)));
    assert_eq!(value_in(&mut short, report), unknown);
}

/// An option of the American style can be exercised before its last day ends.
#[test]
fn an_outcome_from_before_the_close_waits_for_it() {
    let mut cycle = holding(SPX_CALL, 2, 400);
    let report = end_of(SPX_CALL, "X1", 2);
    assert_eq!(cycle.does(told_end(report)), ["X1.1 T1"]);
    assert_eq!(cycle.posts(), NOTHING);
    cycle.desk.now = CLOSE - 1;
    assert_eq!(cycle.does(What::Tick), NOTHING);
    cycle.desk.now = CLOSE;
    let expected = ["T1 EXPIRY_PENDING_SETTLEMENT", "asks"];
    assert_eq!(cycle.does(What::Tick), expected);
    let posts = ["SETTLEMENT X1.1: Dr CASH 1500, Cr POS 800, Cr PNL:REALIZED 700"];
    assert_eq!(cycle.posts(), posts);
}

/// The broker names a contract that no trade holds. It is kept for the reconciliation, and a trade
/// in the contract does not end before somebody has said whose it is.
#[test]
fn an_outcome_that_nobody_holds_is_recorded_and_books_nothing() {
    let mut cycle = Cycle::flat(10);
    cycle.pays("B1", 100);
    let of_owner = end(CONTRACT, "X1", 3, ExpiryOutcome::Worthless);
    let unnamed = ExpiryReport {
        key: key("X2", 1),
        contract: ReportedContract {
            native: "756733".to_owned(),
            holding: None,
        },
        ..of_owner.clone()
    };
    cycle.waits(CLOSE / SECOND);
    let said = cycle.does(told_end(of_owner.clone()));
    assert_eq!(said, ["X1.1 nobody", "broker says 3, ledger 0"]);
    assert_eq!(cycle.does(told_end(unnamed.clone())), ["X2.1 nobody"]);
    for report in [of_owner, unnamed] {
        assert_eq!(cycle.does(told_end(report)), NOTHING);
    }
    assert_eq!(cycle.pays("S1", 100), NOTHING);
    assert_eq!(cycle.issued.len(), 1);

    // Neither another contract stops it nor the same one in another account.
    let another_account = ANOTHER_ACCOUNT.parse().unwrap();
    for other in [
        end(SPY_CALL, "X1", 3, ExpiryOutcome::Worthless),
        ExpiryReport {
            key: ExecKey::new(another_account, "X1", NonZeroU32::MIN).unwrap(),
            ..end(CONTRACT, "X1", 3, ExpiryOutcome::Worthless)
        },
    ] {
        let mut cycle = Cycle::flat(10);
        cycle.pays("B1", 100);
        assert_eq!(cycle.does(told_end(other)), ["X1.1 nobody"]);
        assert_eq!(cycle.pays("S1", 100)[1], "T1 CLOSED_FINAL");
    }
}

fn is_corrected(seq: u32, report: ExpiryReport) -> ExpiryReport {
    let id = report.key.native_exec_id().to_owned();
    ExpiryReport {
        key: key(&id, seq),
        ..report
    }
}

/// REQ-ACC-005: a corrected settlement value revises the final receipt, and nobody opens a trade.
#[test]
fn a_corrected_value_reprices_the_outcome() {
    let mut cycle = two_pending(SPX_CALL);
    cycle.does(told_end(end_of(SPX_CALL, "X1", 5)));
    cycle.does(holds_none(SPX_CALL));
    for id in ["B1", "B2", "X1"] {
        cycle.pays(id, 0);
    }
    assert_eq!(cycle.issued.len(), 4);
    let dearer = end(SPX_CALL, "X1", 5, settled(4_000, Some(590_800)));
    let step = cycle.desk.step(told_end(is_corrected(2, dearer.clone())));
    let Event::ExecutionCorrected(ExecutionCorrected { corrects, .. }) = &step.records[0].event
    else {
        panic!("{step:?}");
    };
    assert_eq!(*corrects, NonZeroU32::MIN);
    let expected = [
        "X1.2 nobody",
        "R1.2 T1 REVISED 800 - 0 = 800, was 700",
        "R2.2 T2 REVISED 900 - 0 = 900, was 750",
    ];
    assert_eq!(cycle.reads(&step), expected);
    let posts = [
        "REVERSAL X1.1: Cr CASH 1500, Dr POS 800, Dr PNL:REALIZED 700",
        "SETTLEMENT X1.2: Dr CASH 1600, Cr POS 800, Cr PNL:REALIZED 800",
        "REVERSAL X1.1: Cr CASH 2250, Dr POS 1500, Dr PNL:REALIZED 750",
        "SETTLEMENT X1.2: Dr CASH 2400, Cr POS 1500, Cr PNL:REALIZED 900",
    ];
    assert_eq!(cycle.posts(), posts);
    // Neither the same again nor the older one changes that.
    assert_eq!(
        cycle.does(told_end(is_corrected(2, dearer.clone()))),
        NOTHING
    );
    assert_eq!(cycle.does(told_end(dearer)), NOTHING);

    // Another quantity after the end is booked nowhere, and the two differ: whose it is, the owner
    // says.
    let four = is_corrected(3, end_of(SPX_CALL, "X1", 4));
    let differs = ["X1.3 nobody", "broker says 4, ledger 0"];
    assert_eq!(cycle.does(told_end(four)), differs);
    assert_eq!(cycle.posts(), NOTHING);
}

/// What waits is replaced by its correction, and by a report of nothing it is gone.
#[test]
fn a_correction_takes_the_place_of_an_outcome_that_waits() {
    let mut cycle = pending(SPX_CALL, 2, 400);
    let said = cycle.does(told_end(end_of(SPX_CALL, "X1", 3)));
    assert_eq!(said, ["X1.1 T1", "broker says 3, ledger 2", "asks"]);
    let right = is_corrected(2, end_of(SPX_CALL, "X1", 2));
    let step = cycle.desk.step(told_end(right));
    // The record says what it corrects, although that was never booked.
    let is_correction = matches!(&step.records[0].event, Event::ExecutionCorrected(_));
    assert!(is_correction, "{step:?}");
    assert_eq!(cycle.reads(&step), ["X1.2 T1", "asks"]);
    let posts = ["SETTLEMENT X1.2: Dr CASH 1500, Cr POS 800, Cr PNL:REALIZED 700"];
    assert_eq!(cycle.posts(), posts);

    let mut cycle = pending(SPX_CALL, 2, 400);
    cycle.does(told_end(end_of(SPX_CALL, "X1", 3)));
    let none = is_corrected(2, end(SPX_CALL, "X1", 0, ExpiryOutcome::Worthless));
    // It takes nothing from anybody, and the difference ends with the next word of the broker.
    assert_eq!(cycle.does(told_end(none)), ["X1.2 T1"]);
    assert_eq!(
        cycle.does(told_end(end_of(SPX_CALL, "X2", 2))),
        ["X2.1 T1", "asks"]
    );
    assert_eq!(cycle.posts().len(), 1);
    let flat = [
        "broker agrees",
        "T1 FLAT_PENDING_FINAL",
        "R1.0 T1 PROVISIONAL 700 - 0 = 700",
    ];
    // The first answer is to the question that left with the difference.
    assert_eq!(cycle.does(holds_none(SPX_CALL)), NOTHING);
    assert_eq!(cycle.does(holds_none(SPX_CALL)), flat);
}

/// The broker takes back what is booked. Nobody knows what became of the position then, and that is
/// shown.
#[test]
fn an_outcome_that_is_taken_back_is_shown_and_books_nothing() {
    let mut cycle = pending(SPX_CALL, 2, 400);
    cycle.does(told_end(end_of(SPX_CALL, "X1", 2)));
    let none = is_corrected(2, end(SPX_CALL, "X1", 0, ExpiryOutcome::Worthless));
    let said = cycle.does(told_end(none));
    assert_eq!(said, ["X1.2 nobody", "broker says 0, ledger 0"]);
    assert_eq!(cycle.posts(), NOTHING);
    // The books still have what was taken back, so the trade does not end with it.
    let flat = ["T1 FLAT_PENDING_FINAL", "R1.0 T1 PROVISIONAL 700 - 0 = 700"];
    assert_eq!(cycle.does(holds_none(SPX_CALL)), flat);
    cycle.pays("B1", 100);
    assert_eq!(cycle.pays("X1", 0), NOTHING);
    assert_eq!(cycle.waits(2 * 86_400), NOTHING);
}

/// An end that nobody had, and that the broker has taken back, is nothing that a trade could wait
/// for.
#[test]
fn t_fsm_165_an_end_that_was_a_mistake_does_not_keep_the_trade_open() {
    let mut cycle = pending(SPX_CALL, 2, 400);
    cycle.pays("B1", 100);
    cycle.does(told_end(end_of(SPX_CALL, "X1", 3)));
    let none = is_corrected(2, end(SPX_CALL, "X1", 0, ExpiryOutcome::Worthless));
    cycle.does(told_end(none));
    cycle.does(told_end(end_of(SPX_CALL, "X2", 2)));
    for _ in 0..2 {
        cycle.does(holds_none(SPX_CALL));
    }
    let end = ["R1.1 T1 FINAL 700 - 1 = 699", "T1 CLOSED_FINAL"];
    assert_eq!(cycle.pays("X2", 0), end);
}

/// The price of delivered shares only divides the result between the option and the shares.
#[test]
fn a_corrected_settlement_price_moves_the_cost_of_the_shares() {
    let mut cycle = pending(SPY_CALL, 1, 200);
    let first = end(SPY_CALL, "X1", 1, exercised(-50_000, Some(50_300)));
    cycle.does(told_end(first));
    let books = cycle.books.balances.clone();
    let right = end(SPY_CALL, "X1", 1, exercised(-50_000, Some(50_250)));
    let step = cycle.desk.step(told_end(is_corrected(2, right)));
    let stock = step.records.iter().rev().find_map(|it| match &it.event {
        Event::AllocationChanged(changed) => Some(changed),
        _ => None,
    });
    let stock = stock.unwrap();
    assert_eq!(
        stock.allocation.exposure.holding,
        Holding::DeliveredStock(UnderlyingId::Spy)
    );
    assert_eq!(stock.lots[0].opened_by, key("X1", 1));
    assert_eq!(
        (stock.lots[0].cost, stock.open_qty),
        (Some(px(50_250)), Qty::new(100))
    );
    cycle.reads(&step);
    // It has no second trade, and the cash is as it was.
    assert_eq!(cycle.trades.len(), 2);
    let cash = |books: &std::collections::BTreeMap<String, i128>| books["CASH"];
    assert_eq!(cash(&cycle.books.balances), cash(&books));
    assert_eq!(cycle.books.balances["POS:STK:SPY"], 50_250_000_000);
}

/// 09 §2a and §5: the fee of an outcome is an entry of its own, whenever it comes.
#[test]
fn the_fee_of_an_outcome_is_reported_or_estimated() {
    // It can come before what it is for.
    let mut cycle = pending(SPX_CALL, 2, 400);
    assert_eq!(cycle.pays("X1", 500), NOTHING);
    cycle.does(told_end(end_of(SPX_CALL, "X1", 2)));
    let posts = [
        "SETTLEMENT X1.1: Dr CASH 1500, Cr POS 800, Cr PNL:REALIZED 700",
        "FEE X1.1: Dr FEES:COMMISSION 5, Cr CASH 5",
    ];
    assert_eq!(cycle.posts(), posts);

    // The fee table takes 5 dollars for each outcome but a worthless one. A delivery at the strike
    // is none.
    let schedule = FeeSchedule {
        exercise: usd(5),
        ..fee_table()
    };
    for (contract, outcome, fee) in [
        (SPX_CALL, settled(1_500, Some(590_750)), "5"),
        (SPX_CALL, ExpiryOutcome::Worthless, "0"),
        (SPY_CALL, exercised(-100_000, Some(50_000)), "5"),
    ] {
        let mut cycle = pending(contract, 2, 400);
        cycle.desk.fees = Some(schedule.clone());
        cycle.does(charged(fees("B1", 1, 130, Some(60))));
        cycle.does(told_end(end(contract, "X1", 2, outcome)));
        assert_eq!(cycle.does(holds_none(contract))[0], "T1 FLAT_PENDING_FINAL");
        assert_eq!(cycle.waits(30 * 60 - 1), NOTHING);
        let ended = cycle.waits(1);
        assert_eq!(ended[1], "T1 CLOSED_FINAL", "{outcome:?}");
        let sign = if fee == "0" { "Dr" } else { "Cr" };
        let exchange = if fee == "0" {
            "Dr FEES:EXCHANGE 0, "
        } else {
            ""
        };
        let posted =
            format!("FEE_ESTIMATE X1.1: Dr FEES:COMMISSION {fee}, {exchange}{sign} CASH {fee}");
        assert_eq!(cycle.posts(), [posted]);
        let dollars: i128 = fee.parse().unwrap();
        assert_eq!(cycle.issued[1].figures.fees_estimated, usd(dollars));
        // The broker says the same, which moves nothing.
        let same = charged(fees("X1", 1, dollars * 100, Some(0)));
        let revised = cycle.does(same);
        assert_eq!(revised.len(), usize::from(fee != "0"));
        assert_eq!(cycle.posts(), NOTHING);
    }
}

/// The shares are worth far more than the option. An amount that does not fit is never cut (10 §3).
#[test]
fn an_outcome_whose_amounts_do_not_fit_is_not_booked() {
    // A contract pays its strike and brings shares of that price, each a third of what fits.
    let strike = i64::MAX / 3 / 1_000_000 / 100;
    let contract = format!("SPY:SPY:20261112:{strike}:C").leak();
    for (qty, is_booked) in [(1, true), (2, false)] {
        let mut cycle = pending(contract, qty, 100);
        let paid = i128::from(strike * 100 * qty);
        let outcome = exercised(-paid, Some(strike * 100));
        cycle.does(told_end(end(contract, "X1", qty, outcome)));
        assert_eq!(cycle.posts().len(), usize::from(is_booked), "{qty}");
        // What it corrects leaves its room to it.
        let outcome = exercised(-paid, Some(strike * 100 - 1));
        let right = is_corrected(2, end(contract, "X1", qty, outcome));
        cycle.does(told_end(right));
        assert_eq!(cycle.posts().len(), 2 * usize::from(is_booked), "{qty}");
    }
}

/// Scenario 41, `RETURN_METRICS_BY_STRUCTURE`, for one leg: the return is on the premium that was
/// paid, whether the position was sold, settled or lost.
#[test]
fn return_metrics_of_a_single_leg_are_on_its_premium() {
    // A long call, and one whose entry is averaged: two at 4.00 and one at 5.00 are 1,300 dollars.
    let once: &[(i64, i64)] = &[(2, 400)];
    let averaged: &[(i64, i64)] = &[(2, 400), (1, 500)];
    for (bought, outcome, premium, net, gross) in [
        // 700 and 950 dollars, less 5 for the settlement.
        (once, settled(1_500, None), 800, 868_800, 875_000),
        (averaged, settled(2_250, None), 1_300, 726_900, 730_800),
        (
            averaged,
            ExpiryOutcome::Worthless,
            1_300,
            -1_003_800,
            -1_000_000,
        ),
    ] {
        let mut cycle = Cycle::new();
        cycle.desk.contract = SPX_CALL;
        cycle.enters_with(intent_in(SPX_CALL, 3));
        for (id, (qty, cents)) in ["B1", "B2"].into_iter().zip(bought) {
            fills(&mut cycle, 1, id, *qty, *cents);
            cycle.pays(id, 0);
        }
        cycle.does(ends(1, bought.iter().map(|(qty, _)| qty).sum()));
        cycle.waits(CLOSE / SECOND);
        let qty = bought.iter().map(|(qty, _)| qty).sum();
        cycle.does(told_end(end(SPX_CALL, "X1", qty, outcome)));
        cycle.does(holds_none(SPX_CALL));
        cycle.pays("X1", 500);
        let last = cycle.issued.last().unwrap();
        assert_eq!(last.status, ReceiptStatus::Final);
        let expected = ReceiptReturn::OnPremium {
            premium: usd(premium),
            net_pct: Some(Pct::from_micros(net)),
            gross_pct: Some(Pct::from_micros(gross)),
        };
        assert_eq!(last.figures.returns, expected);
    }
}
