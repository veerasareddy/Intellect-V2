//! What an approval asks for, and what it leaves in the intent and in the records.

use super::*;
use intellect_core::id::CommandId;
use std::cell::RefCell;

const TASTY: &str = "tastytrade:paper:5WT00001";

/// A record says which command asked for it, and when by the clock that nobody sets.
#[test]
fn t_a_010_the_records_name_the_command_of_the_owner_and_both_clocks() {
    let mut bench = Bench::new();
    bench.waits(Duration::from_secs(1));
    let bytes = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc5_u128.to_be_bytes();
    let command = OwnerCommand {
        id: CommandId::from_bytes(bytes).unwrap(),
        key: "11".repeat(32).parse().unwrap(),
    };
    bench.command = Some(command);
    let step = bench.hands_over(manual("0.45", 1), Book::Paper);
    let record = &step.records[0];
    assert_eq!(record.causation_id, Some(command.id.into()));
    assert_eq!(record.ts_ns, bench.now().ts_ns);
    assert_eq!(record.mono_ns, bench.now().mono_ns);
}

/// The sources are asked for the version of the contract, the underlying and the account of the
/// entry. In Dry Run the simulator has the fees, for its own trades.
#[test]
fn t_a_010_each_source_is_asked_for_the_entry() {
    let mut bench = Bench::with_dry_run();
    let of_dry = bench.enters(manual("0.45", 1), Book::Dry);
    bench.fills(of_dry.order_id, 1, "0.45");
    let mut own = of_a_strategy(SPX, "0.45");
    own.proposal.series_version = count(3);
    let versions = RefCell::new(Vec::new());
    let underlyings = RefCell::new(Vec::new());
    let accounts = RefCell::new(Vec::new());
    let settings = bench.settings.clone();
    let sources = Sources {
        in_force: &|_, underlying| {
            underlyings.borrow_mut().push(underlying);
            Some(settings.clone())
        },
        series: &|contract, version| {
            versions.borrow_mut().push(version.get());
            Ok(series(&contract.to_string(), 100))
        },
        fees: &|account, _| {
            accounts.borrow_mut().push(account.venue());
            None
        },
        price: &|_, _| None,
        day: &|_| None,
        nbbo: &|_| None,
        blocked: &|_, _| None,
        is_reconciling: &|_| false,
    };
    let now = bench.now();
    let asked = Asked::Strategy(own);
    let judged = (bench.risk).judge(asked, Book::Dry, now, &mut bench.seats, &sources);
    drop(judged);
    assert_eq!(*versions.borrow(), [3]);
    assert_eq!(*underlyings.borrow(), [UnderlyingId::Spx; 2]);
    let accounts = accounts.borrow();
    assert!(!accounts.is_empty() && accounts.iter().all(|it| *it == VenueId::Sim));
}

/// A raise is for the version of the contract that its order has, and not for the newest one.
#[test]
fn t_rsk_005_a_raise_is_judged_by_the_version_of_its_order() {
    let mut bench = Bench::new();
    let mut asked = manual("0.45", 1);
    let Asked::Manual { ticket, .. } = &mut asked else {
        panic!("{asked:?}");
    };
    ticket.series_version = count(3);
    let order_id = bench.enters(asked, Book::Paper).order_id;
    let versions = RefCell::new(Vec::new());
    let settings = bench.settings.clone();
    let sources = Sources {
        in_force: &|_, _| Some(settings.clone()),
        series: &|contract, version| {
            versions.borrow_mut().push(version.get());
            Ok(series(&contract.to_string(), 100))
        },
        fees: &|_, _| None,
        price: &|_, _| None,
        day: &|_| None,
        nbbo: &|_| None,
        blocked: &|_, _| None,
        is_reconciling: &|_| false,
    };
    let (now, two, price) = (bench.now(), count(2), limit("0.45"));
    let judged = (bench.risk).judge_change(order_id, two, price, now, &mut bench.seats, &sources);
    assert!(judged.is_some());
    assert_eq!(*versions.borrow(), [3]);
}

/// What was approved says what it was judged by.
#[test]
fn t_a_010_the_intent_and_its_checks_say_what_was_judged() {
    let mut bench = Bench::new();
    bench.hears(PAPER, "10000", "10000");
    let judged = bench.judge(automated(SPY, "0.45"), Book::Paper);
    let intent = judged.approval.as_ref().unwrap().approved().intent();
    let budget = &judged.checks[0];
    assert_eq!(budget.name, "risk_budget");
    assert_eq!(words(&budget.values), "risk_budget 100, risk_needed 90");
    assert_eq!(intent.bounds, judged.gates[1].record.values);
    assert!(words(&intent.bounds).contains("position_cost 90"));
    let Entry::Strategy {
        plan_epoch,
        qty,
        risk_fraction,
        loss_per_unit,
        ..
    } = &intent.entry
    else {
        panic!("{intent:?}");
    };
    assert_eq!(qty.get(), 2);
    assert_eq!(*loss_per_unit, usd("45"));
    assert_eq!(*risk_fraction, pct("0.01"));
    assert_eq!(*plan_epoch, 7);
}

/// 18: 30 seconds for tastytrade, and more for IBKR.
#[test]
fn t_rsk_001_the_summary_of_each_venue_has_an_age_of_its_own() {
    let mut bench = Bench::new();
    bench.seats.push(bench.seat(TASTY));
    bench.hears(TASTY, "5000", "5000");
    bench.waits(Duration::from_secs(31));
    let refused = bench.refuses(on(TASTY, manual("0.45", 1)), Book::Paper);
    assert_eq!(refused.code, ReasonCode::BrokerSummaryStale);
    assert!(
        bench
            .judge(manual("0.45", 1), Book::Paper)
            .approval
            .is_some()
    );
}

#[test]
fn t_rsk_001_the_reason_names_the_environment_without_an_account() {
    let mut bench = Bench::new();
    let asked = on("ibkr:live:U1234567", manual("0.45", 1));
    let refused = bench.refuses(asked, Book::Live);
    assert_eq!(refused.code, ReasonCode::NoEquity);
    assert_eq!(words(&refused.evidence), "environment live, instrument SPY");
}

/// A lot has the time of its execution, and a summary with a time of its own is compared by it.
#[test]
fn t_rsk_004_what_was_bought_after_the_own_time_of_the_summary_counts() {
    let mut bench = Bench::new();
    bench.waits(Duration::from_secs(1));
    bench.has_own_time = true;
    bench.hears(PAPER, "5000", "900");
    bench.waits(Duration::from_secs(1));
    bench.buys(manual("0.80", 10), Book::Paper);
    let refused = bench.refuses(manual("0.80", 10), Book::Paper);
    assert_eq!(refused.code, ReasonCode::InsufficientBuyingPower);
    assert_eq!(words(&refused.evidence), "buying_power 900, needed 1600");
}

/// ADR-0052: each execution without an amount counts at what was reserved for it.
#[test]
fn t_rsk_005_two_trades_without_an_amount_both_count() {
    let mut bench = Bench::new();
    // Nothing new is bought in the contract once an execution there cannot be booked.
    let entries = [(); 2].map(|()| bench.enters(manual("0.40", 5), Book::Paper).order_id);
    for order_id in entries {
        bench.fills(order_id, 5, "-1.00");
    }
    let costs: Vec<_> = bench.at_risk(0).open.iter().map(|it| it.paid).collect();
    assert_eq!(costs, [Some(usd("200")); 2]);
}
