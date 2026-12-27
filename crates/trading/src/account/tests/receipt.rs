//! The receipt of a trade, its revisions, and the estimate of a fee that nobody reports (08
//! §Receipt, 09 §3 to §5 and §7).

use super::ledger::{SECOND, cents, charged, fees, heard_of, key};
use super::trade::{
    Cycle, NOTHING, ends, fill, history, holds, in_contract, positions, positions_of,
};
use super::*;
use intellect_core::event::ReceiptIssued;
use intellect_core::fees::{Band, Charge, Rate};
use intellect_core::num::Pct;
use intellect_core::trading_types::{
    FeeReport, ReceiptFigures, ReceiptLot, ReceiptReturn, ReceiptStatus,
};
use std::collections::BTreeMap;

const SPX_CALL: &str = "SPXW:SPX:20261112:5900:C";

fn charge(side: Option<Side>, amount: i128) -> Charge {
    let rate = Rate::PerContract(cents(amount));
    Charge::new(side, vec![Band { below: None, rate }]).unwrap()
}

/// The fee fixture of 09 §7.
pub(super) fn fee_table() -> FeeSchedule {
    table_of(65, 30)
}

/// So many cents of commission and for the exchange, for each contract.
pub(super) fn table_of(commission: i128, exchange: i128) -> FeeSchedule {
    FeeSchedule {
        commission: charge(None, commission),
        least_per_order: None,
        most_per_order: None,
        closing_is_free: false,
        exchange: vec![charge(None, exchange)],
        exercise: usd(0),
    }
}

/// The worked example of 09 §7 until 10:05:41, when the trade is flat. The start is 09:45:00.
fn worked_example() -> Cycle {
    let mut cycle = Cycle::new();
    cycle.desk.contract = SPX_CALL;
    cycle.desk.fees = Some(fee_table());
    let mut approved = intent(1_000);
    if let Entry::Manual { ticket, .. } = &mut approved.entry {
        ticket.contract = SPX_CALL.parse().unwrap();
        ticket.price = OrderPrice::Limit(px(400));
    }
    let entry = cycle.enters_with(approved);
    let fills = |cycle: &mut Cycle, number, id, qty, cents, at| {
        cycle.desk.now = at * SECOND;
        cycle.does(heard_of(ExecutionReport {
            contract: in_contract(SPX_CALL),
            ..fill(number, id, qty, cents, at)
        }))
    };
    let holds_none = || positions(ReportSource::Query, &[(SPX_CALL, 0)]);

    let e1 = fills(&mut cycle, 1, "E1", 200, 400, 2);
    assert_eq!(e1, ["E1.1 T1", "T1 OPEN"]);
    cycle.protects(200);
    let e2 = fills(&mut cycle, 2, "E2", -200, 420, 130);
    assert_eq!(e2, ["E2.1 T1", "asks"]);
    assert_eq!(cycle.does(holds_none()), ["T1 FLAT_ENTRY_WORKING"]);
    let e3 = fills(&mut cycle, 1, "E3", 300, 400, 210);
    assert_eq!(e3, ["E3.1 T1", "T1 OPEN"]);
    cycle.protects(300);
    cycle.desk.now = 420 * SECOND;
    cycle.desk.wants_dead(entry, CancelCause::Owner);
    cycle.desk.now = 421 * SECOND;
    assert_eq!(cycle.does(ends(1, 500)), NOTHING);
    let e4 = fills(&mut cycle, 3, "E4", -300, 420, 1_240);
    assert_eq!(e4, ["E4.1 T1", "asks"]);
    cycle.desk.now = 1_241 * SECOND;
    let flat = [
        "T1 FLAT_PENDING_FINAL",
        "R1.0 T1 PROVISIONAL 10000 - 0 = 10000",
    ];
    assert_eq!(cycle.does(holds_none()), flat);
    cycle
}

/// The commission and the exchange fees of an execution of the example.
fn reported(id: &str, commission: i128, exchange: i128) -> What {
    charged(fees(id, 1, commission * 100, Some(exchange * 100)))
}

const FINAL: [&str; 2] = ["R1.1 T1 FINAL 10000 - 950 = 9050", "T1 CLOSED_FINAL"];

#[test]
fn t_acc_010_the_worked_example_has_its_receipt_and_its_balances() {
    let mut cycle = worked_example();
    cycle.desk.now = 1_290 * SECOND;
    assert_eq!(cycle.does(reported("E1", 130, 60)), NOTHING);
    assert_eq!(cycle.does(reported("E2", 130, 60)), NOTHING);
    assert_eq!(cycle.does(reported("E3", 195, 90)), NOTHING);
    assert_eq!(cycle.does(reported("E4", 195, 90)), FINAL);
    let lot = |opened: &str, closed: &str, qty, realized, hold_s| ReceiptLot {
        opened_by: key(opened, 1),
        closed_by: vec![key(closed, 1)],
        qty: Qty::new(qty),
        cost: px(400),
        exit_vwap: px(420),
        realized: usd(realized),
        hold_s,
    };
    let at = |seconds: i64| TsNs(START + seconds * SECOND);
    let expected = ReceiptFigures {
        lots: vec![
            lot("E1", "E2", 200, 4_000, 128),
            lot("E3", "E4", 300, 6_000, 1_030),
        ],
        entry_vwap: Some(px(400)),
        exit_vwap: Some(px(420)),
        gross: usd(10_000),
        fees: usd(950),
        fees_estimated: usd(0),
        net: usd(9_050),
        returns: ReceiptReturn::OnPremium {
            premium: usd(200_000),
            net_pct: Some(Pct::from_micros(45_300)),
            gross_pct: Some(Pct::from_micros(50_000)),
        },
        first_entry_ts: at(2),
        last_exit_ts: at(1_240),
        cycle_hold_s: 1_238,
    };
    assert_eq!(cycle.issued[1].figures, expected);

    // The next day the exchange takes five cents more for each contract of E4.
    cycle.desk.now += 86_400 * SECOND;
    let revised = cycle.does(reported("E4", 195, 105));
    let line = "R1.2 T1 REVISED 10000 - 965 = 9035, was 9050";
    assert_eq!(revised, [line]);
    let posts = ["FEE_CORRECTION E4.1: Dr FEES:EXCHANGE 15, Cr CASH 15"];
    assert_eq!(cycle.posts(), posts);
    let revised = ReceiptFigures {
        fees: usd(965),
        net: usd(9_035),
        returns: ReceiptReturn::OnPremium {
            premium: usd(200_000),
            net_pct: Some(Pct::from_micros(45_200)),
            gross_pct: Some(Pct::from_micros(50_000)),
        },
        ..expected
    };
    assert_eq!(cycle.issued[2].figures, revised);

    let balances = [
        ("CASH", 9_035),
        ("FEES:COMMISSION", 650),
        ("FEES:EXCHANGE", 315),
        ("PNL:REALIZED", -10_000),
    ];
    let balances = balances.map(|(name, dollars)| (name.to_owned(), dollars * 1_000_000));
    assert_eq!(cycle.books.balances, BTreeMap::from(balances));
}

/// Who and what the receipt is of.
#[test]
fn t_fsm_107_the_provisional_receipt_names_its_trade() {
    let cycle = Cycle::flat(10);
    let [receipt] = &cycle.issued[..] else {
        panic!("{:?}", cycle.issued);
    };
    let expected = ReceiptIssued {
        receipt_id: receipt.receipt_id,
        trade_id: cycle.trades[0],
        status: ReceiptStatus::Provisional,
        figures: receipt.figures.clone(),
        account: ACCOUNT.parse().unwrap(),
        book: Book::Paper,
        strategy: None,
        config_version: 43,
    };
    assert_eq!(*receipt, expected);

    let mut cycle = Cycle::new();
    cycle.enters_with(Intent {
        entry: super::create::of_a_strategy(),
        ..intent(10)
    });
    cycle.fills(1, "B1", 10, 120, 1);
    // The engine itself sells what such a trade holds, at its target.
    let is_target = |it: &&Record| match &it.event {
        Event::OrderCreated(order) => order.terms.side == Side::Sell,
        _ => false,
    };
    let target = cycle.desk.journal.iter().find(is_target).unwrap();
    let target = target.event_id;
    cycle.does(What::Release(target));
    cycle.fills(2, "S1", -10, 130, 2);
    cycle.does(holds(0));
    let strategy = cycle.issued[0].strategy.clone().unwrap();
    assert_eq!(strategy.id, "spy_oss_2m".parse().unwrap());
}

/// 09 §5, the example: at 10:35:41 the report for E4 is still missing.
#[test]
fn t_fsm_108_a_fee_that_is_missing_after_the_wait_is_estimated() {
    let late = || {
        let mut cycle = worked_example();
        cycle.does(reported("E1", 130, 60));
        cycle.does(reported("E2", 130, 60));
        cycle.does(reported("E3", 195, 90));
        cycle.desk.now += FEE_REPORT - 1;
        assert_eq!(cycle.does(What::Tick), NOTHING);
        assert_eq!(cycle.posts(), NOTHING);
        cycle.desk.now += 1;
        assert_eq!(cycle.does(What::Tick), FINAL);
        let posts = ["FEE_ESTIMATE E4.1: Dr FEES:COMMISSION 195, Dr FEES:EXCHANGE 90, Cr CASH 285"];
        assert_eq!(cycle.posts(), posts);
        assert_eq!(cycle.issued[1].figures.fees_estimated, usd(285));
        // It is over: no second estimate.
        assert_eq!(cycle.waits(86_400), NOTHING);
        assert_eq!(cycle.posts(), NOTHING);
        cycle
    };

    let mut cycle = late();
    let line = "R1.2 T1 REVISED 10000 - 965 = 9035, was 9050";
    assert_eq!(cycle.does(reported("E4", 195, 105)), [line]);
    let posts = ["FEE_CORRECTION E4.1: Dr FEES:EXCHANGE 15, Cr CASH 15"];
    assert_eq!(cycle.posts(), posts);
    assert_eq!(cycle.issued[2].figures.fees_estimated, usd(0));

    // A report that says the same posts no money. The fee is no estimate any more.
    let mut cycle = late();
    let line = "R1.2 T1 REVISED 10000 - 950 = 9050, was 9050";
    assert_eq!(cycle.does(reported("E4", 195, 90)), [line]);
    assert_eq!(cycle.posts(), NOTHING);
    let before = cycle.issued[1].figures.clone();
    let expected = ReceiptFigures {
        fees_estimated: usd(0),
        ..before
    };
    assert_eq!(cycle.issued[2].figures, expected);
    assert_eq!(cycle.does(reported("E4", 195, 90)), NOTHING);
}

/// Without a fee table there is no estimate, and a fee that is not known is never zero.
#[test]
fn t_fsm_108_without_a_fee_table_the_receipt_stays_provisional() {
    let mut cycle = Cycle::flat(10);
    cycle.pays("B1", 100);
    assert_eq!(cycle.waits(86_400), NOTHING);
    let end = ["R1.1 T1 FINAL 200 - 2 = 198", "T1 CLOSED_FINAL"];
    assert_eq!(cycle.pays("S1", 100), end);
}

/// Nothing is estimated while the trade cannot end.
#[test]
fn t_fsm_108_the_estimate_waits_for_the_barrier() {
    let mut cycle = Cycle::flat(10);
    cycle.desk.fees = Some(fee_table());
    let of_nobody = ExecutionReport {
        ids: ReportedIds::default(),
        ..fill(2, "X1", -1, 420, 3)
    };
    cycle.does(heard_of(of_nobody));
    assert_eq!(cycle.waits(86_400), NOTHING);
    assert_eq!(cycle.posts(), NOTHING);
}

/// The wait is that of the settings, and it runs from the last time that the trade got flat.
#[test]
fn t_fsm_108_the_wait_for_the_fees_runs_from_the_last_time_that_it_was_flat() {
    for minutes in [30, 5] {
        let mut cycle = Cycle::flat(10);
        cycle.desk.fee_report = minutes * 60 * SECOND;
        cycle.desk.fees = Some(fee_table());
        assert_eq!(cycle.waits(minutes * 40), NOTHING);
        cycle.fills(1, "B2", 2, 400, 3);
        cycle.is_whole(1, 12);
        cycle.exits(2);
        cycle.fills(3, "S2", -2, 420, 4);
        cycle.does(holds(2));
        assert!(
            cycle
                .does(holds(0))
                .contains(&"T1 FLAT_PENDING_FINAL".to_owned())
        );
        assert_eq!(cycle.waits(minutes * 60 - 1), NOTHING);
        assert_eq!(cycle.waits(1)[1], "T1 CLOSED_FINAL");
    }
}

/// What was bought late and sold late comes in one answer. Nothing is open after it, and the
/// receipt of before is wrong all the same.
#[test]
fn t_fsm_138_a_late_buy_and_its_sell_in_one_step_open_the_trade_again() {
    let mut cycle = Cycle::flat(10);
    let late = vec![fill(1, "B2", 2, 400, 3), fill(2, "S2", -2, 430, 4)];
    let opened = [
        "B2.1 T1",
        "S2.1 T1",
        "T1 OPEN",
        "R1.1 T1 VOID 200 - 0 = 200",
        "asks",
    ];
    assert_eq!(cycle.does(history(late)), opened);
    cycle.is_whole(1, 12);
    assert_eq!(cycle.is_whole(2, 12), ["asks"]);
    assert_eq!(cycle.does(holds(0)), NOTHING, "it was asked before");
    let flat = ["T1 FLAT_PENDING_FINAL", "R2.0 T1 PROVISIONAL 260 - 0 = 260"];
    assert_eq!(cycle.does(holds(0)), flat);
}

/// What the wait of 30 minutes posts for ten contracts that were bought at this price.
fn estimate_of_a_buy(cycle: &mut Cycle, cents: i64) -> String {
    cycle.fills(1, "B1", 10, cents, 1);
    cycle.exits(10);
    cycle.fills(2, "S1", -10, cents, 2);
    cycle.does(holds(0));
    cycle.waits(1_800);
    let posts = cycle.posts().into_iter();
    let mut of_buy = posts.filter(|it| it.starts_with("FEE_ESTIMATE B1.1"));
    of_buy.next().unwrap_or_default()
}

fn commission_of(amount: &str) -> String {
    format!("FEE_ESTIMATE B1.1: Dr FEES:COMMISSION {amount}, Cr CASH {amount}")
}

/// A dollar for each contract below 2.00, and two from there on.
#[test]
fn an_estimate_is_worked_out_at_the_price_of_the_execution() {
    let band = |below, dollars| {
        let rate = Rate::PerContract(usd(dollars));
        Band { below, rate }
    };
    let by_price = Charge::new(None, vec![band(Some(px(200)), 1), band(None, 2)]).unwrap();
    for (cents, amount) in [(199, "10"), (200, "20")] {
        let mut cycle = Cycle::working(10);
        cycle.desk.fees = Some(FeeSchedule {
            commission: by_price.clone(),
            exchange: vec![],
            ..fee_table()
        });
        let estimate = estimate_of_a_buy(&mut cycle, cents);
        assert_eq!(estimate, commission_of(amount), "{cents}");
    }
}

/// A hundred dollars for each million that is paid: ten contracts at 4.00 cost 4,000 dollars with
/// 100 shares each, and 400 with ten.
#[test]
fn an_estimate_is_worked_out_with_the_multiplier_of_the_contract() {
    let rate = Rate::PerMillion(usd(100));
    let by_money = Charge::new(None, vec![Band { below: None, rate }]).unwrap();
    for (multiplier, amount) in [(100, "0.4"), (10, "0.04")] {
        let mut cycle = Cycle::new();
        cycle.desk.multiplier = multiplier;
        cycle.enters(10);
        cycle.desk.fees = Some(FeeSchedule {
            commission: by_money.clone(),
            exchange: vec![],
            ..fee_table()
        });
        let estimate = estimate_of_a_buy(&mut cycle, 400);
        assert_eq!(estimate, commission_of(amount), "{multiplier}");
    }
}

/// The fees of an order count all that it filled, also what an earlier trade has of it. When one of
/// these has no price, nobody knows the fees, and they are not worked out with a price of zero.
#[test]
fn an_estimate_waits_for_the_price_of_what_the_order_filled_before() {
    let mut cycle = Cycle::closed(10);
    cycle.desk.fees = Some(fee_table());
    cycle.fills(1, "B2", 2, 400, 3);
    cycle.is_whole(1, 12);
    cycle.exits(2);
    cycle.fills(3, "S2", -2, 420, 4);
    let flat = ["T2 FLAT_PENDING_FINAL", "R2.0 T2 PROVISIONAL 40 - 0 = 40"];
    assert_eq!(cycle.does(holds(0)), flat);
    assert_eq!(cycle.corrects(2, fill(1, "B1", 10, -1, 1)), ["B1.2 T1"]);
    assert_eq!(cycle.waits(1_800), NOTHING);
    assert_eq!(cycle.posts(), NOTHING);
    let priced = cycle.corrects(3, fill(1, "B1", 10, 400, 1));
    assert_eq!(priced.last().unwrap(), "T2 CLOSED_FINAL");
}

/// The table is that of the underlying. Without one for it, the fees stay unknown.
#[test]
fn an_estimate_is_by_the_table_of_its_underlying() {
    for (contract, has_an_estimate) in [(CONTRACT, true), (SPX_CALL, false)] {
        let mut cycle = Cycle::working(10);
        cycle.fills(1, "B1", 10, 400, 1);
        cycle.exits(10);
        cycle.fills(2, "S1", -10, 420, 2);
        cycle.does(holds(0));
        cycle.desk.fees = Some(fee_table());
        // The desk has the table of this one from here on.
        cycle.desk.contract = contract;
        let ends = cycle.waits(1_800);
        assert_eq!(!ends.is_empty(), has_an_estimate, "{contract}");
    }
}

/// The least and the most of an order count once for all that it filled, whether it was reported,
/// estimated, or belongs to the trade before (09 §2a).
#[test]
fn an_estimate_counts_the_order_as_a_whole() {
    let least_is_a_dollar = FeeSchedule {
        least_per_order: Some(usd(1)),
        exchange: vec![],
        ..fee_table()
    };
    let to_close_is_free = FeeSchedule {
        closing_is_free: true,
        exchange: vec![charge(Some(Side::Sell), 30)],
        ..least_is_a_dollar.clone()
    };
    let commission = |id: &str, amount: &str| {
        format!("FEE_ESTIMATE {id}.1: Dr FEES:COMMISSION {amount}, Cr CASH {amount}")
    };
    let exchange = |id: &str, amount: &str| {
        format!("FEE_ESTIMATE {id}.1: Dr FEES:EXCHANGE {amount}, Cr CASH {amount}")
    };
    // Bought in two parts by one order, and sold in two parts by two.
    let two_and_two = |table: &FeeSchedule| {
        let mut cycle = Cycle::working(2);
        cycle.desk.fees = Some(table.clone());
        cycle.fills(1, "B1", 1, 400, 1);
        cycle.fills(1, "B2", 1, 400, 2);
        for (number, id) in [(2, "S1"), (3, "S2")] {
            cycle.exits(1);
            cycle.fills(number, id, -1, 420, 3);
        }
        cycle.does(holds(0));
        cycle
    };
    let mut cycle = two_and_two(&least_is_a_dollar);
    let end = ["R1.1 T1 FINAL 40 - 3.3 = 36.7", "T1 CLOSED_FINAL"];
    assert_eq!(cycle.waits(1_800), end);
    let expected = [
        commission("B1", "1"),
        commission("B2", "0.3"),
        commission("S1", "1"),
        commission("S2", "1"),
    ];
    assert_eq!(cycle.posts(), expected);

    let mut cycle = two_and_two(&to_close_is_free);
    cycle.pays("B1", 100);
    cycle.waits(1_800);
    let expected = [
        commission("B2", "0.3"),
        exchange("S1", "0.3"),
        exchange("S2", "0.3"),
    ];
    assert_eq!(cycle.posts(), expected);

    // The order had filled 10 for the trade before, so its least is long paid.
    let mut cycle = Cycle::closed(10);
    cycle.desk.fees = Some(least_is_a_dollar);
    cycle.fills(1, "B2", 1, 400, 3);
    cycle.is_whole(1, 11);
    cycle.exits(1);
    cycle.fills(3, "S2", -1, 420, 4);
    cycle.does(holds(0));
    cycle.waits(1_800);
    assert_eq!(
        cycle.posts(),
        [commission("B2", "0.65"), commission("S2", "1")]
    );

    // A correction after the end left a part of the execution to each trade. The order filled what
    // the broker says now, and pays eight dollars at the most.
    for (corrected, bought, paid, sold_for) in [
        (12, 1, "0.2", "1.95"),
        (8, 6, "2.8", "2.6"),
        (0, 12, "7.8", "1.3"),
    ] {
        let mut cycle = Cycle::closed(10);
        cycle.desk.fees = Some(FeeSchedule {
            most_per_order: Some(usd(8)),
            exchange: vec![],
            ..fee_table()
        });
        cycle.corrects(2, fill(1, "B1", corrected, 400, 1));
        cycle.fills(1, "B2", bought, 400, 3);
        cycle.is_whole(1, corrected + bought);
        let held = corrected - 10 + bought;
        cycle.exits(u32::try_from(held).unwrap());
        cycle.fills(3, "S2", -held, 420, 4);
        cycle.does(holds(0));
        cycle.waits(1_800);
        let expected = [commission("B2", paid), commission("S2", sold_for)];
        assert_eq!(cycle.posts(), expected, "{corrected}");
    }
}

/// One fee that cannot be worked out, or that does not fit the journal, keeps all of them unknown.
#[test]
fn t_fsm_108_an_estimate_that_fails_books_nothing() {
    for amount in [i64::MAX.into(), i128::MAX] {
        let mut cycle = Cycle::flat(10);
        let rate = Rate::PerContract(Money::from_micros(amount, CurrencyCode::Usd));
        cycle.desk.fees = Some(FeeSchedule {
            commission: Charge::new(None, vec![Band { below: None, rate }]).unwrap(),
            closing_is_free: true,
            ..fee_table()
        });
        assert_eq!(cycle.waits(86_400), NOTHING);
        assert_eq!(cycle.posts(), NOTHING);
        cycle.pays("B1", 100);
        let expected = [
            "FEE B1.1: Dr FEES:COMMISSION 1, Cr CASH 1",
            "FEE_ESTIMATE S1.1: Dr FEES:EXCHANGE 3, Cr CASH 3",
        ];
        assert_eq!(cycle.posts(), expected);
    }
}

/// The trade stays as it is, for no line says that it goes anywhere (T-FSM-018).
#[test]
fn t_fsm_109_every_correction_after_the_end_is_a_revision_of_its_own() {
    let mut cycle = Cycle::closed(10);
    let dearer = cycle.pays("B1", 115);
    let second = "R1.2 T1 REVISED 200 - 2.15 = 197.85, was 198";
    assert_eq!(dearer, [second]);
    let cheaper = cycle.pays("S1", 85);
    let third = "R1.3 T1 REVISED 200 - 2 = 198, was 197.85";
    assert_eq!(cheaper, [third]);
    let higher = cycle.corrects(2, fill(2, "S1", -10, 430, 2));
    let fourth = "R1.4 T1 REVISED 300 - 2 = 298, was 198";
    assert_eq!(higher, ["S1.2 T1", fourth]);
    // The same numbers under a new key change nothing on the receipt.
    let same = cycle.corrects(3, fill(2, "S1", -10, 430, 2));
    assert_eq!(same, ["S1.3 T1"]);
    let fifth = cycle.pays("B1", 100);
    assert_eq!(fifth, ["R1.5 T1 REVISED 300 - 1.85 = 298.15, was 298"]);
}

/// `LATE_FEE_CORRECTION_REVISED`, but for the wealth plan (scenario 22).
#[test]
fn t_acc_005_a_revision_holds_what_was_and_changes_no_earlier_one() {
    let mut cycle = Cycle::closed(10);
    let earlier = cycle.issued.clone();
    cycle.pays("S1", 115);
    cycle.corrects(2, fill(1, "B1", 10, 390, 1));
    assert_eq!(cycle.issued[..earlier.len()], earlier);
    let revisions = cycle.issued.iter().map(|it| it.revision().revision);
    assert_eq!(revisions.collect::<Vec<_>>(), [0, 1, 2, 3]);
    for (earlier, later) in cycle.issued.iter().zip(&cycle.issued[1..]) {
        assert_eq!(earlier.receipt_id, later.receipt_id);
        if let ReceiptStatus::Revised { before, .. } = &later.status {
            assert_eq!(**before, earlier.figures);
        }
    }
}

/// 09 §3: two decimals, half away from zero, from the two amounts. Nothing is divided by nothing.
#[test]
fn a_return_is_rounded_once_and_absent_without_a_premium() {
    let pct = |hundredths: i64| Some(Pct::from_micros(hundredths * 100));
    for (bought, sold, fee, net, gross) in [
        // 90.50 of 2,000 is 4.525 %.
        (200, 210, 950, pct(453), pct(500)),
        (200, 196, 5_050, pct(-453), pct(-200)),
        // 90.49 is 4.5245 %.
        (200, 210, 951, pct(452), pct(500)),
        (200, 196, 5_049, pct(-452), pct(-200)),
        (200, 200, 0, pct(0), pct(0)),
        (0, 5, 100, None, None),
    ] {
        let mut cycle = Cycle::working(10);
        cycle.fills(1, "B1", 10, bought, 1);
        cycle.exits(10);
        cycle.fills(2, "S1", -10, sold, 2);
        cycle.pays("B1", fee);
        cycle.does(holds(0));
        let expected = ReceiptReturn::OnPremium {
            premium: usd(i128::from(bought) * 10),
            net_pct: net,
            gross_pct: gross,
        };
        assert_eq!(cycle.issued[0].figures.returns, expected, "{bought} {sold}");
    }
}

/// Bought in two parts and sold in two others. The prices are means of the quantities.
#[test]
fn a_receipt_has_each_lot_with_what_closed_it() {
    let mut cycle = Cycle::working(5);
    cycle.fills(1, "B1", 3, 100, 1);
    cycle.fills(1, "B2", 2, 200, 2);
    cycle.exits(5);
    cycle.fills(2, "S1", -4, 300, 10);
    cycle.fills(2, "S2", -1, 500, 20);
    cycle.does(holds(0));
    let figures = &cycle.issued[0].figures;
    let lots = [
        ReceiptLot {
            opened_by: key("B1", 1),
            closed_by: vec![key("S1", 1)],
            qty: Qty::new(3),
            cost: px(100),
            exit_vwap: px(300),
            realized: usd(600),
            hold_s: 9,
        },
        ReceiptLot {
            opened_by: key("B2", 1),
            closed_by: vec![key("S1", 1), key("S2", 1)],
            qty: Qty::new(2),
            cost: px(200),
            exit_vwap: px(400),
            realized: usd(400),
            hold_s: 18,
        },
    ];
    assert_eq!(figures.lots, lots);
    assert_eq!(
        (figures.entry_vwap, figures.exit_vwap),
        (Some(px(140)), Some(px(340)))
    );
    assert_eq!((figures.gross, figures.cycle_hold_s), (usd(1_000), 19));
}

/// A part of a second that is not over does not count, neither for a lot nor for the trade.
#[test]
fn the_time_of_a_trade_is_in_whole_seconds() {
    let mut cycle = Cycle::working(10);
    cycle.fills(1, "B1", 10, 400, 1);
    cycle.exits(10);
    let almost_four = Some(TsNs(START + 5 * SECOND - 1));
    cycle.does(heard_of(ExecutionReport {
        venue_ts: almost_four,
        ..fill(2, "S1", -10, 420, 0)
    }));
    cycle.does(holds(0));
    let figures = &cycle.issued[0].figures;
    assert_eq!((figures.cycle_hold_s, figures.lots[0].hold_s), (3, 3));
}

/// The book is that of the approval, through every record of the trade and of the one that goes on.
#[test]
fn a_trade_keeps_its_book() {
    for (account, book) in [
        (ACCOUNT, Book::Paper),
        ("ibkr:live:DU1234567", Book::Live),
        ("sim:paper:SIM1", Book::Dry),
    ] {
        let mut cycle = Cycle::new();
        cycle.desk.account = Account::new(account.parse().unwrap());
        let mut approved = Intent { book, ..intent(10) };
        if let Entry::Manual { ticket, .. } = &mut approved.entry {
            ticket.account = account.parse().unwrap();
        }
        cycle.enters_with(approved);
        cycle.exits(10);
        let fills = |cycle: &mut Cycle, number, id, qty| {
            let key = ExecKey::new(account.parse().unwrap(), id, NonZeroU32::MIN).unwrap();
            let fees = fees(id, 1, 100, None);
            let bought = heard_of(ExecutionReport {
                key: key.clone(),
                ..fill(number, id, qty, 400, 1)
            });
            for what in [bought, charged(FeeReport { key, ..fees })] {
                let step = cycle.desk.step(what);
                cycle.reads(&step);
                let entries = step.records.iter().filter_map(|it| match &it.event {
                    Event::LedgerEntryPosted(entry) => Some(entry.book),
                    _ => None,
                });
                assert_eq!(entries.collect::<Vec<_>>(), [book]);
            }
        };
        fills(&mut cycle, 1, "B1", 10);
        fills(&mut cycle, 2, "S1", -10);
        cycle.does(positions_of(account, ReportSource::Query, &[(CONTRACT, 0)]));
        // The trade has ended, and this one goes on.
        fills(&mut cycle, 1, "B2", 2);
        let planned = cycle.planned.iter().map(|it| it.book);
        assert_eq!(planned.collect::<Vec<_>>(), [book; 2]);
        let issued = cycle.issued.iter().map(|it| it.book);
        assert_eq!(issued.collect::<Vec<_>>(), [book; 2]);
    }
}

/// The venue's times can have the sell first. What was bought is the entry all the same.
#[test]
fn a_receipt_of_a_sell_before_its_buy_has_its_entry_and_its_exit() {
    let mut cycle = Cycle::closed(10);
    cycle.fills(2, "S2", -2, 420, 3);
    cycle.fills(1, "B2", 2, 400, 5);
    cycle.is_whole(1, 12);
    assert_eq!(cycle.is_whole(2, 12), ["asks"]);
    assert_eq!(cycle.does(holds(0)), NOTHING, "it was asked before");
    cycle.does(holds(0));
    let figures = &cycle.issued[2].figures;
    let lot = ReceiptLot {
        opened_by: key("S2", 1),
        closed_by: vec![key("B2", 1)],
        qty: Qty::new(-2),
        cost: px(420),
        exit_vwap: px(400),
        realized: usd(40),
        hold_s: 2,
    };
    assert_eq!(figures.lots, [lot]);
    assert_eq!(
        (figures.entry_vwap, figures.exit_vwap),
        (Some(px(400)), Some(px(420)))
    );
    let at = |seconds: i64| TsNs(START + seconds * SECOND);
    let times = (figures.first_entry_ts, figures.last_exit_ts);
    assert_eq!(times, (at(5), at(3)));
    assert_eq!((figures.gross, figures.cycle_hold_s), (usd(40), 2));
}

/// The venue took an execution back before the trade ended, and brings it again after that. No
/// trade has paid for it yet, so the one that holds it does.
#[test]
fn t_acc_012_an_execution_that_comes_back_brings_its_own_fees() {
    let again = |has_table: bool| {
        let mut cycle = Cycle::holding(10);
        cycle.desk.fees = has_table.then(fee_table);
        cycle.fills(1, "B2", 2, 400, 1);
        cycle.is_whole(1, 12);
        cycle.corrects(2, fill(1, "B2", 0, 400, 1));
        // The order was over all the same (T-FSM-362).
        cycle.has_ended(1, 10);
        cycle.exits(10);
        cycle.fills(2, "S1", -10, 420, 2);
        cycle.pays("B1", 100);
        cycle.pays("S1", 100);
        assert_eq!(cycle.does(holds(0)).last().unwrap(), "T1 CLOSED_FINAL");
        let late = cycle.corrects(3, fill(1, "B2", 2, 400, 1));
        assert_eq!(late, ["T2 PLANNED after T1", "B2.3 T2", "T2 OPEN"]);
        cycle.is_whole(1, 12);
        cycle.exits(2);
        cycle.fills(3, "S2", -2, 420, 3);
        cycle.pays("S2", 100);
        let flat = ["T2 FLAT_PENDING_FINAL", "R2.0 T2 PROVISIONAL 40 - 1 = 39"];
        assert_eq!(cycle.does(holds(0)), flat);
        cycle
    };
    let end = |line| [line, "T2 CLOSED_FINAL"];
    let paid = charged(fees("B2", 3, 100, None));
    let final_one = "R2.1 T2 FINAL 40 - 2 = 38";
    assert_eq!(again(false).does(paid), end(final_one));
    let estimated = "R2.1 T2 FINAL 40 - 2.9 = 37.1";
    assert_eq!(again(true).waits(1_800), end(estimated));
}

/// REQ-ACC-012: the difference is like a late execution of that size. The final trade keeps its
/// quantity, and it has a new receipt only when the price is another one.
#[test]
fn t_acc_012_a_correction_of_the_quantity_after_the_end_goes_to_a_new_trade() {
    let buy = |qty, cents| fill(1, "B1", qty, cents, 1);
    let sell = |qty: i64, cents| fill(2, "S1", -qty, cents, 2);
    for (corrected, whose, posts) in [
        // Two more are held.
        (
            buy(12, 400),
            "B1.2 T2",
            "FILL B1.2: Cr CASH 800, Dr POS 800",
        ),
        (
            sell(8, 420),
            "S1.2 T2",
            "FILL S1.2: Cr CASH 840, Dr POS 840",
        ),
        // Two fewer.
        (buy(8, 400), "B1.2 T2", "FILL B1.2: Dr CASH 800, Cr POS 800"),
        (
            sell(12, 420),
            "S1.2 T2",
            "FILL S1.2: Dr CASH 840, Cr POS 840",
        ),
    ] {
        let mut cycle = Cycle::closed(10);
        let late = cycle.corrects(2, corrected);
        assert_eq!(late, ["T2 PLANNED after T1", whose, "T2 OPEN"]);
        assert_eq!(cycle.posts(), [posts]);
    }

    let mut cycle = Cycle::closed(10);
    let late = cycle.corrects(2, fill(1, "B1", 12, 410, 9));
    let expected = [
        "T2 PLANNED after T1",
        "B1.2 T2",
        "R1.2 T1 REVISED 100 - 2 = 98, was 198",
        "T2 OPEN",
    ];
    assert_eq!(late, expected);
    // The next correction moves the same trade. Its fees are where the execution was.
    let posts = [
        "REVERSAL B1.2: Dr CASH 820, Cr POS 820",
        "FILL B1.3: Cr CASH 1230, Dr POS 1230",
    ];
    let later = fill(1, "B1", 13, 410, 9);
    assert_eq!(cycle.corrects(3, later), ["B1.3 T2"]);
    assert_eq!(cycle.posts(), posts);
    let paid = cycle.does(charged(fees("B1", 3, 130, None)));
    let line = "R1.3 T1 REVISED 100 - 2.3 = 97.7, was 98";
    assert_eq!(paid, [line]);

    // Sold, it ends without a fee of its own for what was left of the correction.
    cycle.is_whole(1, 13);
    cycle.exits(3);
    cycle.fills(3, "S2", -3, 430, 4);
    cycle.pays("S2", 100);
    let end = [
        "T2 FLAT_PENDING_FINAL",
        "R2.0 T2 PROVISIONAL 60 - 1 = 59",
        "R2.1 T2 FINAL 60 - 1 = 59",
        "T2 CLOSED_FINAL",
    ];
    assert_eq!(cycle.does(holds(0)), end);
    // The lot has the name and the time of the execution, whatever its corrections say.
    let [.., last] = &cycle.issued[..] else {
        panic!("no receipt");
    };
    let [lot] = &last.figures.lots[..] else {
        panic!("{last:?}");
    };
    assert_eq!((&lot.opened_by, lot.hold_s), (&key("B1", 1), 3));
    let late = cycle.corrects(4, buy(14, 410));
    assert_eq!(late, ["T3 PLANNED after T2", "B1.4 T3", "T3 OPEN"]);
}
