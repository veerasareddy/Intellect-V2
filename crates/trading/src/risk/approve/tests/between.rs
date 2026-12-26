//! The money of an account between two summaries of its broker (30 §3), from the reports that come
//! in up to what an entry is judged by.

use super::*;
use intellect_core::enums::Side;
use intellect_core::num::Qty;
use intellect_core::scope::ExecKey;
use intellect_core::trading_types::{
    ExecutionReport, ExpiryOutcome, ReportedContract, ReportedIds, VenueReport,
};

/// Buys for a dollar a share. Gives the sell that works then.
fn bought(bench: &mut Bench, qty: u32) -> OrderId {
    let asked = with_target(manual("1.00", qty));
    let sell = bench.buys(asked, Book::Paper).unwrap();
    bench.waits(Duration::from_secs(1));
    sell
}

/// The risk capital of an entry, or the code of the refusal.
pub(super) fn capital(bench: &mut Bench) -> String {
    capital_in(bench, Book::Paper)
}

fn capital_in(bench: &mut Bench, book: Book) -> String {
    let judged = bench.judge(manual("0.01", 1), book);
    match &judged.approval {
        Some(approval) => approval.approved().intent().risk_capital.amount_text(),
        None => refusal(&judged).code.to_string(),
    }
}

/// 30 §3: Dry Run has the equity of the account that the trade would have used. What the simulator
/// loses is no money of that one.
#[test]
fn t_rsk_001_dry_run_counts_the_losses_of_the_account_that_lends_its_money() {
    for (book, left) in [(Book::Dry, "5000.00"), (Book::Paper, "4910.00")] {
        let mut bench = Bench::with_dry_run();
        bench.waits(Duration::from_secs(1));
        let asked = with_target(manual("1.00", 1));
        let sell = bench.buys(asked, book).unwrap();
        bench.waits(Duration::from_secs(1));
        bench.fills(sell, 1, "0.10");
        for judged_in in [Book::Dry, Book::Paper] {
            assert_eq!(capital_in(&mut bench, judged_in), left, "{book}");
        }
    }
}

/// 30 §3: the equity counts only while the account is not RECONCILING. In Dry Run that is asked of
/// the account that lends its money too.
#[test]
fn t_rsk_001_no_equity_while_the_account_does_not_agree_with_its_broker() {
    for (account, book, is_refused) in [
        (None, Book::Paper, false),
        (Some(PAPER), Book::Paper, true),
        (Some(PAPER), Book::Dry, true),
        (Some(DRY), Book::Dry, true),
        (Some(DRY), Book::Paper, false),
        (Some(OTHER), Book::Paper, false),
    ] {
        for asked in [automated(SPY, "0.45"), manual("0.45", 1)] {
            let mut bench = Bench::with_dry_run();
            bench.reconciling = account;
            let judged = bench.judge(asked, book);
            assert_eq!(judged.approval.is_none(), is_refused, "{account:?} {book}");
            if is_refused {
                let reason = refusal(&judged);
                assert_eq!(reason.code, ReasonCode::VenueNotReady);
                assert!(words(&reason.evidence).contains("does not agree"));
                let values = &judged.gates.last().unwrap().record.values;
                assert_eq!(values["equity"], EvidenceValue::Absent);
            }
        }
    }
    let mut bench = Bench::new();
    let order_id = bench.enters(manual("0.45", 1), Book::Paper).order_id;
    bench.reconciling = Some(PAPER);
    let judged = bench.judge_change(order_id, 2, limit("0.45")).unwrap();
    assert!(judged.approval.is_none());
}

/// What a trade has lost since the summary buys nothing any more.
#[test]
fn t_rsk_004_a_loss_since_the_summary_is_no_buying_power() {
    let mut bench = Bench::new();
    bench.hears(PAPER, "5000", "900");
    bench.waits(Duration::from_secs(1));
    let sell = bought(&mut bench, 9);
    bench.fills(sell, 9, "0.10");
    // 900 were paid and 90 came back.
    assert!(
        bench
            .judge(manual("0.45", 2), Book::Paper)
            .approval
            .is_some()
    );
    let reason = bench.refuses(manual("0.91", 1), Book::Paper);
    assert_eq!(reason.code, ReasonCode::InsufficientBuyingPower);
    assert_eq!(words(&reason.evidence), "buying_power 90, needed 91");
}

/// What the broker had counted of an execution before it was corrected or taken back, nobody can
/// tell. So nothing is bought on that account until a summary that is later than the correction.
#[test]
fn t_rsk_001_after_a_correction_no_entry_is_made_until_a_later_summary() {
    let judged_on = |bench: &mut Bench, account: &str, book: Book| {
        let judged = bench.judge(on(account, manual("0.01", 1)), book);
        judged.approval.is_some()
    };
    for has_own_time in [false, true] {
        for (is_the_buy, qty, price) in [
            (true, 1, "1.10"),
            (true, 1, "0.90"),
            (false, 1, "1.00"),
            (false, 1, "1.50"),
            (false, 0, "1.40"),
        ] {
            let mut bench = Bench::with_dry_run();
            bench.seats.push(bench.seat(OTHER));
            bench.hears(OTHER, "5000", "5000");
            bench.has_own_time = has_own_time;
            let sell = bought(&mut bench, 1);
            let buy = bench.last_execution();
            bench.fills(sell, 1, "1.40");
            let sale = bench.last_execution();
            bench.waits(Duration::from_secs(1));
            bench.hears(PAPER, "5040", "5040");
            let old = bench.now().ts_ns;
            bench.waits(Duration::from_secs(1));
            assert_eq!(capital(&mut bench), "5040.00");
            let (order, id) = if is_the_buy {
                (bench.entry_of(sell), buy)
            } else {
                (sell, sale)
            };
            bench.executes(order, (&id, 2), qty, price);
            let refused = bench.refuses(manual("0.01", 1), Book::Paper);
            assert_eq!(refused.code, ReasonCode::BrokerSummaryStale);
            assert!(refused.fits_schema());
            assert_eq!(
                words(&refused.evidence),
                "account ibkr:paper:••••4567, age_s 1, limit_s 200, \
                 since since one of its trades was corrected"
            );
            // Dry Run stands for this account, and the other one has nothing to do with it.
            assert!(!judged_on(&mut bench, PAPER, Book::Dry));
            assert!(judged_on(&mut bench, OTHER, Book::Paper));

            // It comes in now and was made before the correction.
            bench.waits(Duration::from_secs(1));
            bench.hears_from(("5040", "5040"), Some(old));
            assert_eq!(capital(&mut bench), "BROKER_SUMMARY_STALE");
            bench.hears(PAPER, "5010", "5010");
            assert_eq!(capital(&mut bench), "5010.00");
            assert!(judged_on(&mut bench, PAPER, Book::Dry));
        }
    }
}

/// The money of Dry Run is that of the account for which it stands, whatever the simulator does.
#[test]
fn t_rsk_001_a_correction_in_dry_run_blocks_nothing() {
    let mut bench = Bench::with_dry_run();
    bench.waits(Duration::from_secs(1));
    let sell = bench
        .buys(with_target(manual("1.00", 1)), Book::Dry)
        .unwrap();
    bench.fills(sell, 1, "1.40");
    let sale = bench.last_execution();
    bench.executes(sell, (&sale, 2), 1, "1.00");
    for book in [Book::Dry, Book::Paper] {
        assert_eq!(capital_in(&mut bench, book), "5000.00");
    }
}

/// The first report of an execution never came, and an end at an expiry is corrected as well.
#[test]
fn t_rsk_001_a_correction_counts_as_one_whatever_it_corrects() {
    let mut bench = Bench::new();
    let sell = bought(&mut bench, 1);
    bench.hears(PAPER, "5000", "5000");
    bench.waits(Duration::from_secs(1));
    bench.executes(sell, ("never told", 2), 1, "1.00");
    assert_eq!(capital(&mut bench), "BROKER_SUMMARY_STALE");

    // It belongs to no order that is known here.
    let mut bench = Bench::new();
    bench.hears(PAPER, "5000", "5000");
    for (number, expected) in [(1, "5000.00"), (2, "BROKER_SUMMARY_STALE")] {
        bench.waits(Duration::from_secs(1));
        let report = ExecutionReport {
            key: ExecKey::new(PAPER.parse().unwrap(), "foreign", count(number)).unwrap(),
            ids: ReportedIds::default(),
            contract: ReportedContract {
                native: "foreign".to_owned(),
                holding: None,
            },
            side: Side::Buy,
            qty: Qty::new(1),
            px: px("1.00"),
            venue_ts: Some(bench.now().ts_ns),
        };
        bench.step(0, What::Report(Box::new(VenueReport::Execution(report))));
        assert_eq!(capital(&mut bench), expected);
    }

    let mut bench = Bench::new();
    let entry = bench.holds_until_the_end(PAPER, manual("1.00", 1));
    bench.ends(entry, 1, ExpiryOutcome::Worthless);
    bench.waits(Duration::from_secs(1));
    bench.hears(PAPER, "4900", "4900");
    assert_eq!(capital(&mut bench), "4900.00");
    bench.waits(Duration::from_secs(1));
    bench.ends_as(entry, 2, 0, ExpiryOutcome::Worthless);
    assert_eq!(capital(&mut bench), "BROKER_SUMMARY_STALE");
}

/// The clock of the venue can run ahead of ours.
#[test]
fn t_rsk_001_a_summary_is_from_no_later_than_its_receipt() {
    for ahead in [0, 5] {
        let mut bench = Bench::new();
        let sell = bought(&mut bench, 1);
        let ahead = bench.now().ts_ns.0 + ahead * 1_000_000_000;
        bench.hears_from(("5000", "5000"), Some(TsNs(ahead)));
        bench.waits(Duration::from_secs(1));
        bench.fills(sell, 1, "0.10");
        assert_eq!(capital(&mut bench), "4910.00");
    }
}

/// The buying power, and what an entry at this limit needs of it with all that is taken.
pub(super) fn power_row(
    bench: &mut Bench,
    price: &str,
    qty: u32,
) -> (EvidenceValue, EvidenceValue) {
    let asked = of("SPY:SPY:20261112:700:C", manual(price, qty));
    let judged = bench.judge(asked, Book::Paper);
    let mut rows = judged.checks.iter();
    let values = &rows.find(|it| it.name == "buying_power").unwrap().values;
    (
        values["buying_power"].clone(),
        values["buying_power_needed"].clone(),
    )
}

/// The same for ten contracts at 0.80 dollars.
fn has_power(bench: &mut Bench, left: &str, needed: &str) {
    let money = |dollars| EvidenceValue::Money(usd(dollars));
    let expected = (money(left), money(needed));
    assert_eq!(power_row(bench, "0.80", 10), expected);
}

/// The broker had the money of the sale in its figure, whenever it reports it.
#[test]
fn t_rsk_004_a_sale_from_before_the_summary_leaves_nothing_that_was_bought_since() {
    for has_own_time in [false, true] {
        for is_late in [false, true] {
            for sold in [5, 10] {
                let mut bench = Bench::new();
                let sell = bought(&mut bench, 10);
                let at = bench.now().ts_ns;
                bench.waits(Duration::from_secs(1));
                bench.has_own_time = has_own_time;
                if !is_late {
                    bench.fills(sell, sold, "1.00");
                    bench.waits(Duration::from_secs(1));
                }
                bench.hears(PAPER, "5000", "900");
                bench.waits(Duration::from_secs(1));
                if is_late {
                    bench.happened = Some(at);
                    bench.fills(sell, sold, "1.00");
                }
                has_power(&mut bench, "900", "800");
            }
        }
    }
}

/// It is in the buying power with what it cost then.
#[test]
fn t_rsk_004_a_buy_that_was_corrected_before_the_summary_counts_once() {
    let mut bench = Bench::new();
    let entry = bench.enters(manual("1.00", 9), Book::Paper).order_id;
    bench.fills(entry, 9, "0.50");
    let id = bench.last_execution();
    bench.executes(entry, (&id, 2), 9, "1.00");
    bench.waits(Duration::from_secs(1));
    bench.hears(PAPER, "5000", "900");
    has_power(&mut bench, "900", "800");
}

/// The summary counts a closing from before it that is reported later.
#[test]
fn t_rsk_001_a_closing_that_was_reported_late_counts_once() {
    let mut bench = Bench::new();
    let sell = bought(&mut bench, 1);
    let sold = bench.now().ts_ns;
    bench.waits(Duration::from_secs(1));
    bench.has_own_time = true;
    bench.hears(PAPER, "4990", "4990");
    bench.waits(Duration::from_secs(1));
    bench.happened = Some(sold);
    bench.fills(sell, 1, "0.90");
    assert_eq!(capital(&mut bench), "4990.00");
}

/// 30 §3: "Equity rises only when a newer summary says so".
#[test]
fn t_rsk_001_the_lowest_equity_since_the_summary_counts_until_a_newer_one() {
    let mut bench = Bench::new();
    bench.fees = Some(costs("5"));
    bench.has_own_time = true;
    let sell = bought(&mut bench, 1);
    bench.hears(PAPER, "5000", "5000");
    let old = bench.now().ts_ns;
    bench.waits(Duration::from_secs(1));
    bench.fills(sell, 1, "0.10");
    let id = bench.last_execution();
    // Nobody asks for it in between. The broker took nothing where five dollars were expected.
    bench.waits(Duration::from_secs(1));
    bench.charges(sell, &id, "0");
    assert_eq!(capital(&mut bench), "4900.00");

    // One from before it, and the same one again.
    for since in [-1, 0] {
        bench.hears_from(("5000", "5000"), Some(TsNs(old.0 + since)));
        assert_eq!(capital(&mut bench), "4900.00", "{since}");
    }
    bench.waits(Duration::from_secs(1));
    bench.hears(PAPER, "4990", "4990");
    assert_eq!(capital(&mut bench), "4990.00");
}

/// Two figures of one moment: nobody knows which is right.
#[test]
fn t_rsk_001_of_two_summaries_of_one_moment_the_lower_figures_count() {
    let mut bench = Bench::new();
    bench.waits(Duration::from_secs(1));
    let at = Some(bench.now().ts_ns);
    for (equity, buying_power) in [("5000", "900"), ("4000", "500"), ("6000", "2000")] {
        bench.hears_from((equity, buying_power), at);
    }
    assert_eq!(capital(&mut bench), "4000.00");
    let reason = bench.refuses(manual("0.51", 10), Book::Paper);
    assert_eq!(words(&reason.evidence), "buying_power 500, needed 510");
}

/// The lower one counts with the loss that was there when it came in, also when less was lost.
#[test]
fn t_rsk_001_a_second_summary_of_one_moment_begins_with_what_was_lost() {
    let mut bench = Bench::new();
    bench.fees = Some(costs("5"));
    let sell = bought(&mut bench, 1);
    let at = Some(bench.now().ts_ns);
    bench.hears_from(("5000", "5000"), at);
    bench.waits(Duration::from_secs(1));
    bench.fills(sell, 1, "0.10");
    let id = bench.last_execution();
    bench.hears_from(("4900", "4900"), at);
    bench.charges(sell, &id, "0");
    assert_eq!(capital(&mut bench), "4800.00");
}

/// The second one says less, and still raises nothing that was lower in between.
#[test]
fn t_rsk_004_a_second_summary_of_one_moment_raises_no_buying_power() {
    let mut bench = Bench::new();
    bench.fees = Some(costs("5"));
    let sell = bought(&mut bench, 1);
    let at = Some(bench.now().ts_ns);
    bench.hears_from(("5000", "900"), at);
    bench.waits(Duration::from_secs(1));
    bench.fills(sell, 1, "0.10");
    let id = bench.last_execution();
    has_power(&mut bench, "800", "800");
    bench.charges(sell, &id, "0");
    bench.hears_from(("4999", "900"), at);
    has_power(&mut bench, "800", "800");
}

/// The journal has no summary (ADR-0040), so nothing is known of the money until a new one is here.
#[test]
fn t_rsk_001_after_a_restart_only_a_summary_from_after_it_counts() {
    let mut bench = Bench::new();
    bench.waits(Duration::from_secs(10));
    let before = bench.now().ts_ns;
    bench.waits(Duration::from_secs(1));
    bench.restarts();
    assert_eq!(capital(&mut bench), "VENUE_NOT_READY");
    // It comes in now, and is from before the restart.
    bench.hears_from(("5000", "5000"), Some(before));
    assert_eq!(capital(&mut bench), "VENUE_NOT_READY");
    // It had come in before, and is delivered now.
    bench.delivers(("5000", "5000"), before);
    assert_eq!(capital(&mut bench), "VENUE_NOT_READY");
    bench.waits(Duration::from_secs(1));
    bench.hears(PAPER, "5000", "5000");
    assert_eq!(capital(&mut bench), "5000.00");
}
