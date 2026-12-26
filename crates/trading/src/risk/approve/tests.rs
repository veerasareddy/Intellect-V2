//! The RiskAuthority as its callers see it: an entry goes in, and what comes out is in the order.

mod bench;
mod between;
mod budget;
mod changes;
mod days;
mod generated;
mod growth;
mod rails;
mod records;
mod streak;
mod trades;

use super::*;
use bench::*;
use intellect_core::event::{Event, OrderCreated};
use intellect_core::trading_types::OrderState;

#[test]
fn t_a_010_the_order_has_the_terms_of_the_proposal_and_the_size_of_the_risk_authority() {
    let mut bench = Bench::new();
    let asked = automated(SPY, "0.45");
    let Asked::Strategy(own) = &asked else {
        panic!("{asked:?}");
    };
    let proposal = own.proposal.clone();
    let judged = bench.judge(asked, Book::Paper);
    let intent = judged.approval.as_ref().unwrap().approved().intent();
    let Entry::Strategy {
        proposal: approved, ..
    } = &intent.entry
    else {
        panic!("{intent:?}");
    };
    assert_eq!(*approved, proposal);
    assert_eq!(intent.risk_capital, usd("5000"));
    assert_eq!(intent.reservation, usd("45"));
    drop(judged);

    let created = bench.enters(automated(SPY, "0.45"), Book::Paper);
    assert_eq!(created.contract.contract_id, proposal.contract);
    assert_eq!(created.terms.qty.get(), 1);
    assert_eq!(created.terms.price, limit("0.45"));
    assert_eq!(created.wealth_plan, Some(WealthPlan::Wm235k));
    assert_eq!(created.reservation, usd("45"));
}

/// What each gate has compared, in the order of 30 §2.
#[test]
fn t_a_010_the_gates_say_what_they_compared() {
    let mut bench = Bench::new();
    let judged = bench.judge(automated(SPY, "0.45"), Book::Paper);
    let gates = judged.gates.iter();
    let gates: Vec<_> = gates
        .map(|gate| {
            assert_eq!((gate.record.verdict, &gate.ended), (Verdict::Pass, &None));
            format!("{}: {}", gate.record.gate, words(&gate.record.values))
        })
        .collect();
    assert_eq!(
        gates,
        [
            "sizing: equity 5000, loss_per_unit 45, qty_risk 1, risk_budget 50, \
             risk_capital 5000, risk_fraction 0.01",
            "bounds: buying_power 5000, buying_power_needed 45, committed_over_capital 0, \
             committed_risk 0, committed_risk_needed 45, committed_risk_room 5000, \
             position_cost 45, position_cost_allowed 1000, risk_budget 50, risk_needed 45",
            "risk_rails: contract_qty 1, contract_qty_limit 50, daily_loss_account 0, \
             daily_loss_account_limit 0, daily_loss_owner 0, daily_loss_owner_limit 1000, \
             entries allowed, entry_limit 0.45, entry_limit_distance 0.20, nbbo_middle 0.45, \
             open_positions 1, open_positions_limit 5, orders_per_second 1, \
             orders_per_second_limit 5, strategy_trades 1, strategy_trades_limit 4294967295",
            "plan_step: plan WM235K, stage plan not connected",
            "reservation: reservation 45",
        ]
    );
    let names: Vec<_> = judged.checks.iter().map(|check| check.name).collect();
    let rows = [
        "risk_budget",
        "position_cost",
        "buying_power",
        "committed_over_capital",
        "committed_risk",
        "daily_loss_owner",
        "daily_loss_account",
        "open_positions",
        "strategy_trades",
        "contract_qty",
        "orders_per_second",
        "entry_limit",
        "entries",
    ];
    assert_eq!(names, rows);
    // What stands in them goes with the approval.
    let intent = judged.approval.as_ref().unwrap().approved().intent();
    assert_eq!(intent.bounds, judged.gates[1].record.values);
    assert_eq!(intent.rails, judged.gates[2].record.values);

    let judged = bench.judge(manual("0.45", 2), Book::Paper);
    let gates: Vec<_> = judged.gates.iter().map(|it| it.record.gate).collect();
    assert_eq!(gates, [Gate::Bounds, Gate::RiskRails, Gate::Reservation]);
    let names: Vec<_> = judged.checks.iter().map(|check| check.name).collect();
    let mut own = rows.to_vec();
    own[0] = "risk_capital";
    own.retain(|name| *name != "strategy_trades");
    assert_eq!(names, own);
}

/// Scenario 75 up to the order, and the examples of 30 §3.
#[test]
fn t_rsk_002_the_worked_examples_of_30() {
    for (option, price, full, stop, percent, expected) in [
        (SPY, "0.45", true, "0.20", "1", Some((1, "45"))),
        (SPY, "1.20", false, "0.20", "1", Some((2, "240"))),
        (SPY, "0.45", true, "0.20", "5", Some((5, "225"))),
        (SPX, "4.00", true, "0.20", "1", None),
    ] {
        let mut bench = Bench::new();
        bench.settings.risk_size_on_full_premium = full;
        bench.settings.risk_per_trade_risk_pct = pct(percent);
        let asked = Asked::Strategy(Automated {
            hard_stop: pct(stop),
            ..of_a_strategy(option, price)
        });
        let judged = bench.judge(asked, Book::Paper);
        let got = judged.approval.map(|it| {
            let intent = it.approved().intent();
            (intent.entry.qty().get(), intent.reservation)
        });
        assert_eq!(got, expected.map(|(qty, cost)| (qty, usd(cost))));
    }
}

/// REQ-CFG-010, and scenario 47: what was cut off from the size is said.
#[test]
fn a_size_that_is_rounded_down_says_so() {
    for (price, full, percent, expected) in [
        // 50 dollars for contracts that can lose 24 each, and 150 for the same.
        ("1.20", false, "1", Some(("2.083333", 2))),
        ("1.20", false, "3", Some(("6.250000", 6))),
        ("1.24", false, "1", Some(("2.016129", 2))),
        // For contracts that can lose all of their 45.
        ("0.45", true, "1", Some(("1.111111", 1))),
        // Exactly two, and exactly one: nothing was cut off.
        ("1.25", false, "1", None),
        ("2.50", false, "1", None),
        ("0.25", true, "1", None),
    ] {
        let mut bench = Bench::new();
        bench.settings.risk_size_on_full_premium = full;
        bench.settings.risk_per_trade_risk_pct = pct(percent);
        let judged = bench.judge(automated(SPY, price), Book::Paper);
        assert!(judged.approval.is_some(), "{price}");
        let expected = expected.map(|(configured, applied)| Adjustment {
            field: "qty".to_owned(),
            configured: SettingValue::Text(configured.to_owned()),
            applied: SettingValue::Int(applied),
            reason_code: ReasonCode::QtyRoundedDown,
        });
        assert_eq!(judged.adjustments, Vec::from_iter(expected), "{price}");
    }
    // Nobody rounds what the owner asks for, and what is no contract at all is a refusal.
    let mut bench = Bench::new();
    for asked in [manual("0.45", 2), automated(SPX, "4.00")] {
        assert_eq!(bench.judge(asked, Book::Paper).adjustments, []);
    }
}

/// Scenario 76: with both amounts as evidence, whatever the plan could give.
#[test]
fn t_rsk_003_below_one_contract_no_trade_is_made() {
    let mut bench = Bench::new();
    let judged = bench.judge(automated(SPX, "4.00"), Book::Paper);
    assert!(judged.approval.is_none() && judged.checks.is_empty());
    let [gate] = judged.gates.as_slice() else {
        panic!("{judged:?}");
    };
    let Some(Outcome::NoTrade(reason)) = &gate.ended else {
        panic!("{gate:?}");
    };
    assert!(reason.fits_schema());
    assert_eq!(gate.record.gate, Gate::Sizing);
    assert_eq!(reason.code, ReasonCode::SizeBelowOneContract);
    assert_eq!(
        words(&reason.evidence),
        "budget 50, decided_by the risk settings, loss_per_unit 400, qty_plan not judged, \
         qty_risk 0, smallest_capital —"
    );
}

/// 30 §3: a played session names the capital that would have been enough.
#[test]
fn t_rsk_003_a_played_session_names_the_smallest_capital() {
    let of = |cap: Option<&str>| {
        let mut bench = Bench::new();
        bench.settings.risk_capital_cap = cap.map(usd);
        let asked = Asked::Strategy(Automated {
            plan_step: PlanStep::NoPlanRead,
            ..of_a_strategy(SPX, "4.00")
        });
        let reason = refusal(&bench.judge(asked, Book::Paper));
        reason.evidence["smallest_capital"].clone()
    };
    // 400 dollars are one percent of it.
    assert_eq!(of(None), EvidenceValue::Money(usd("40000")));
    assert_eq!(of(Some("40000")), EvidenceValue::Money(usd("40000")));
    assert_eq!(of(Some("39999.99")), EvidenceValue::Absent);
}

/// ADR-0045: no figure is assumed, and the owner's order gets none either.
#[test]
fn t_rsk_001_without_an_account_or_a_run_nothing_is_approved() {
    let live = "ibkr:live:U7654321";
    for asked in [automated(SPY, "0.45"), manual("0.45", 1)] {
        let mut bench = Bench::new();
        bench.seats.clear();
        let reason = bench.refuses(asked, Book::Paper);
        assert_eq!(reason.code, ReasonCode::NoEquity);
        assert_eq!(words(&reason.evidence), "environment paper, instrument SPY");
    }
    // Nor by the capital of another account.
    let mut bench = Bench::new();
    let mut asked = of_a_strategy(SPY, "0.45");
    asked.account = live.parse().unwrap();
    let reason = bench.refuses(Asked::Strategy(asked), Book::Live);
    assert_eq!(reason.code, ReasonCode::NoEquity);
    // There is one, and it has no such book.
    for (book, venue) in [(Book::Live, "IBKR"), (Book::Dry, "The simulator")] {
        let reason = bench.refuses(automated(SPY, "0.45"), book);
        let state = format!("state it has no account for such a trade, venue {venue}");
        assert_eq!(words(&reason.evidence), state);
    }
}

#[test]
fn t_rsk_001_nothing_is_approved_while_the_money_of_the_account_is_not_known() {
    let mut bench = Bench::new();
    bench.seats = vec![bench.seat(PAPER)];
    for asked in [automated(SPY, "0.45"), manual("0.45", 1)] {
        let reason = bench.refuses(asked, Book::Paper);
        assert_eq!(reason.code, ReasonCode::VenueNotReady);
    }
    // An account that nobody trades on has no place here.
    bench.hears(OTHER, "5000", "5000");
    let reason = bench.refuses(manual("0.45", 1), Book::Paper);
    assert_eq!(reason.code, ReasonCode::VenueNotReady);

    bench.hears(PAPER, "5000", "5000");
    let limit = bench.settings.venue_account_summary_max_age_s[0].1;
    bench.waits(limit);
    assert!(
        bench
            .judge(manual("0.45", 1), Book::Paper)
            .approval
            .is_some()
    );
    bench.waits(Duration::from_nanos(1));
    let judged = bench.judge(manual("0.45", 1), Book::Paper);
    assert_eq!(refusal(&judged).code, ReasonCode::BrokerSummaryStale);
    // What is known is said, and what is not known is good for nothing.
    let gate = judged.gates.last().unwrap();
    // The rails have no gate of their own when a bound has ended the Decision.
    assert_eq!(gate.record.gate, Gate::Bounds);
    assert_eq!(
        words(&gate.record.values),
        "buying_power —, buying_power_needed —, committed_over_capital 0, committed_risk 0, \
         committed_risk_needed 45, committed_risk_room —, contract_qty 1, contract_qty_limit 50, \
         daily_loss_account 0, daily_loss_account_limit 0, daily_loss_owner 0, \
         daily_loss_owner_limit 1000, entries allowed, entry_limit 0.45, \
         entry_limit_distance 0.20, equity —, nbbo_middle 0.45, open_positions 1, \
         open_positions_limit 5, orders_per_second 1, orders_per_second_limit 5, \
         position_cost 45, position_cost_allowed —, risk_capital —"
    );
    let codes = judged.checks.iter().map(|it| it.refusal.as_ref());
    let codes: Vec<_> = codes.map(|it| it.map(|it| it.code)).collect();
    let expected = [
        Some(ReasonCode::BrokerSummaryStale),
        Some(ReasonCode::PositionCostExceeded),
        Some(ReasonCode::InsufficientBuyingPower),
        None,
        Some(ReasonCode::RiskBudgetExceeded),
    ];
    assert_eq!(codes[..5], expected);
    assert_eq!(codes[5..], [None; 7]);
    let automated = bench.refuses(automated(SPY, "0.45"), Book::Paper);
    assert_eq!(automated.code, ReasonCode::BrokerSummaryStale);
}

/// ADR-0053: it is asked in the step that reserves, for the account and for the place where the
/// order goes.
#[test]
fn t_rsk_001_nothing_is_approved_while_a_setting_takes_effect() {
    for (held, book, is_held) in [
        (None, Book::Paper, false),
        (Some(VenueId::Ibkr), Book::Paper, true),
        (Some(VenueId::Tastytrade), Book::Paper, false),
        (Some(VenueId::Sim), Book::Paper, false),
        (Some(VenueId::Ibkr), Book::Dry, true),
        (Some(VenueId::Sim), Book::Dry, true),
    ] {
        for asked in [automated(SPY, "0.45"), manual("0.45", 1)] {
            let mut bench = Bench::with_dry_run();
            bench.held = held;
            let judged = bench.judge(asked, book);
            assert_eq!(judged.approval.is_none(), is_held, "{held:?} {book:?}");
            if is_held {
                let evidence = words(&refusal(&judged).evidence);
                assert!(evidence.starts_with("state a changed setting"));
                // Without a limit no row is kept. In Dry Run the other venue can name them.
                let mut checks = judged.checks.iter();
                assert!(book == Book::Dry || checks.all(|it| it.refusal.is_some()));
            }
        }
    }
}

/// REQ-RSK-007: every row but the first, and no quantity but the one of the owner.
#[test]
fn t_rsk_007_a_manual_quantity_that_breaks_a_bound_is_refused_and_never_resized() {
    // 20 % of 5,000 is what 22 of them cost at most: 990. One trade may lose 50 dollars.
    let mut bench = Bench::new();
    let created = bench.enters(manual("0.45", 22), Book::Paper);
    assert_eq!(created.terms.qty.get(), 22);
    assert_eq!(created.reservation, usd("990"));

    let mut bench = Bench::new();
    let judged = bench.judge(manual("0.45", 23), Book::Paper);
    let reason = refusal(&judged);
    assert_eq!(reason.code, ReasonCode::PositionCostExceeded);
    assert_eq!(words(&reason.evidence), "allowed 1000, cost 1035");
    let broken = judged.checks.iter().filter(|it| it.refusal.is_some());
    let broken: Vec<_> = broken.map(|it| it.name).collect();
    assert_eq!(broken, ["position_cost"]);
}

/// Nothing without a bound gets past: it is refused at its cost, and nothing is held for it.
#[test]
fn t_rsk_007_an_order_without_a_limit_has_no_cost_and_is_refused() {
    let mut bench = Bench::new();
    let asked = with_price(OrderPrice::Market, 1);
    let judged = bench.judge(asked, Book::Paper);
    assert!(judged.approval.is_none());
    let reason = refusal(&judged);
    assert_eq!(reason.code, ReasonCode::PositionCostExceeded);
    assert_eq!(words(&reason.evidence), "allowed 1000, cost —");
    assert!(reason.fits_schema());
    let gates: Vec<_> = judged.gates.iter().map(|it| it.record.gate).collect();
    assert_eq!(gates, [Gate::Bounds]);
    for price in ["0", "-1.00"] {
        let reason = bench.refuses(manual(price, 1), Book::Paper);
        assert_eq!(reason.code, ReasonCode::PositionCostExceeded);
    }
    assert_eq!(bench.reserved(0), usd("0"));
}

/// 30 §5: the second one finds what the first has reserved, before either is sent.
#[test]
fn t_rsk_004_two_entries_never_use_the_same_buying_power() {
    let mut bench = Bench::new();
    bench.hears(PAPER, "5000", "900");
    bench.enters(manual("0.45", 10), Book::Paper);
    assert_eq!(bench.reserved(0), usd("450"));
    let reason = bench.refuses(manual("0.46", 10), Book::Paper);
    assert_eq!(reason.code, ReasonCode::InsufficientBuyingPower);
    assert_eq!(words(&reason.evidence), "buying_power 900, needed 910");
    bench.enters(manual("0.45", 10), Book::Paper);
    assert_eq!(bench.reserved(0), usd("900"));

    // Those that filled since the last report are not in it yet.
    let mut bench = Bench::new();
    bench.hears(PAPER, "5000", "900");
    let order_id = bench.enters(manual("0.45", 10), Book::Paper).order_id;
    bench.waits(Duration::from_secs(1));
    bench.fills(order_id, 10, "0.40");
    assert_eq!(bench.state(order_id), OrderState::Filled);
    let reason = bench.refuses(manual("0.51", 10), Book::Paper);
    assert_eq!(words(&reason.evidence), "buying_power 900, needed 910");
    let judged = bench.judge(manual("0.50", 10), Book::Paper);
    assert!(judged.approval.is_some());
    // The next one has it.
    bench.waits(Duration::from_secs(1));
    bench.hears(PAPER, "5000", "500");
    let judged = bench.judge(manual("0.50", 10), Book::Paper);
    assert!(judged.approval.is_some());

    // Nobody knows what shares take of it that were sold without being held, before it says so.
    let mut bench = Bench::new();
    bench.sells_shares();
    let reason = bench.refuses(manual("0.50", 1), Book::Paper);
    assert_eq!(words(&reason.evidence), "buying_power 5000, needed —");
    bench.waits(Duration::from_secs(1));
    // It could buy them back now and still have more than this entry costs.
    bench.prices.insert("SPY".to_owned(), px("590"));
    bench.hears(PAPER, "100000", "500");
    let judged = bench.judge(manual("0.50", 10), Book::Paper);
    assert!(judged.approval.is_some());
}

/// 30 §3, §5: the equity of the account, and nothing else of it.
#[test]
fn t_rsk_002_dry_run_is_sized_by_the_account_that_it_stands_for() {
    let mut bench = Bench::with_dry_run();
    bench.enters(manual("0.45", 20), Book::Paper);
    let created = bench.enters(automated(SPY, "0.45"), Book::Dry);
    assert_eq!(created.account.venue(), VenueId::Sim);
    assert_eq!(
        (bench.reserved(0), bench.reserved(1)),
        (usd("900"), usd("45"))
    );

    // What the simulator has filled is still not in the buying power that the broker reports.
    for has_own_time in [false, true] {
        let mut bench = Bench::with_dry_run();
        bench.has_own_time = has_own_time;
        let order_id = bench.enters(manual("0.45", 10), Book::Dry).order_id;
        bench.fills(order_id, 10, "0.45");
        bench.waits(Duration::from_secs(1));
        bench.hears(PAPER, "5000", "900");
        // It is the report of the broker that grows old.
        bench.waits(Duration::from_secs(60));
        let reason = bench.refuses(manual("0.46", 10), Book::Dry);
        assert_eq!(words(&reason.evidence), "buying_power 900, needed 910");
        let judged = bench.judge(manual("0.46", 10), Book::Paper);
        assert!(judged.approval.is_some());
    }
}

/// 30 §5: each entry goes to its own account and is judged by the money and the losses of that one.
#[test]
fn t_rsk_005_no_account_is_judged_by_another() {
    let mut bench = Bench::new();
    bench.seats.push(bench.seat(OTHER));
    let capital_of = |bench: &mut Bench, account| {
        let judged = bench.judge(on(account, manual("0.45", 1)), Book::Paper);
        let approval = judged.approval.unwrap();
        approval.approved().intent().risk_capital
    };
    bench.hears(OTHER, "300", "300");
    assert_eq!(capital_of(&mut bench, PAPER), usd("5000"));
    assert_eq!(capital_of(&mut bench, OTHER), usd("300"));
    let created = bench.enters(on(OTHER, manual("0.45", 1)), Book::Paper);
    assert_eq!(created.account, OTHER.parse().unwrap());
    assert_eq!(
        (bench.reserved(0), bench.reserved(1)),
        (usd("0"), usd("45"))
    );

    // The next report of the account that has lost something counts that.
    bench.hears(OTHER, "5000", "5000");
    bench.loses(OTHER, "100");
    bench.hears(PAPER, "5000", "5000");
    assert_eq!(capital_of(&mut bench, PAPER), usd("5000"));
    assert_eq!(capital_of(&mut bench, OTHER), usd("4900"));
    bench.waits(Duration::from_secs(1));
    bench.hears(OTHER, "4900", "4900");
    assert_eq!(capital_of(&mut bench, OTHER), usd("4900"));
}

#[test]
fn t_rsk_001_a_loss_lowers_the_equity_at_once() {
    let mut bench = Bench::with_dry_run();
    bench.waits(Duration::from_secs(1));
    bench.loses(PAPER, "100");
    for book in [Book::Paper, Book::Dry] {
        let judged = bench.judge(manual("0.45", 1), book);
        let intent = judged.approval.unwrap();
        assert_eq!(intent.approved().intent().risk_capital, usd("4900"));
    }

    // An amount that no report and no table names leaves none.
    let mut bench = Bench::new();
    bench.waits(Duration::from_secs(1));
    bench.fees = None;
    bench.loses(PAPER, "100");
    let reason = bench.refuses(manual("0.45", 1), Book::Paper);
    assert_eq!(reason.code, ReasonCode::VenueNotReady);
}

/// 30 §3a: in this build no plan bounds an automated entry, so none is made with real money.
#[test]
fn t_rsk_001_no_automated_entry_is_made_with_real_money_before_the_plan_step() {
    let mut bench = Bench::new();
    let account = "ibkr:live:U7654321";
    bench.seats = vec![bench.seat(account)];
    bench.hears(account, "5000", "5000");
    let mut own = of_a_strategy(SPY, "0.45");
    own.account = account.parse().unwrap();
    let judged = bench.judge(Asked::Strategy(own), Book::Live);
    assert!(judged.approval.is_none());
    let reason = refusal(&judged);
    assert_eq!(reason.code, ReasonCode::PlanCapitalUnknown);
    let gates: Vec<_> = judged.gates.iter().map(|it| it.record.gate).collect();
    let expected = [Gate::Sizing, Gate::Bounds, Gate::RiskRails, Gate::PlanStep];
    assert_eq!(gates, expected);

    let Asked::Manual {
        decision_id,
        config,
        mut ticket,
    } = manual("0.45", 1)
    else {
        panic!("a ticket");
    };
    ticket.account = account.parse().unwrap();
    let own = Asked::Manual {
        decision_id,
        config,
        ticket,
    };
    assert!(bench.judge(own, Book::Live).approval.is_some());
}

/// REQ-RSK-006: two seconds, by the setting. From that moment on it is none.
#[test]
fn t_rsk_006_an_approval_ends_after_its_time() {
    for millis in [2_000, 500] {
        let mut bench = Bench::new();
        bench.settings.risk_intent_ttl_ms = Duration::from_millis(millis);
        let judged = bench.judge(automated(SPY, "0.45"), Book::Paper);
        let ends = judged.approval.unwrap().approved().intent().expires_at;
        assert_eq!(
            Some(ends.0 - bench.now().ts_ns.0),
            i64::try_from(millis * 1_000_000).ok()
        );

        // Its order leaves before that moment only.
        for (after, leaves) in [(1, true), (0, false)] {
            let mut bench = Bench::new();
            bench.settings.risk_intent_ttl_ms = Duration::from_millis(millis);
            let (order_id, record) = bench.creates(automated(SPY, "0.45"), Book::Paper);
            let wait = Duration::from_millis(millis) - Duration::from_nanos(after);
            bench.waits(wait);
            let step = bench.step(0, What::Release(record));
            assert_eq!(!step.commands.is_empty(), leaves);
            let state = if leaves {
                OrderState::Submitting
            } else {
                OrderState::NotSent
            };
            assert_eq!(bench.state(order_id), state);
            let held = if leaves { "45" } else { "0" };
            assert_eq!(bench.reserved(0), usd(held));
        }
    }
}

/// REQ-CFG-009, for an automated entry.
#[test]
fn t_rsk_002_the_receipt_says_what_the_size_came_from() {
    let receipt = |change: &dyn Fn(&mut Bench, &mut Automated)| {
        let mut bench = Bench::new();
        let mut own = of_a_strategy(SPY, "0.10");
        change(&mut bench, &mut own);
        let judged = bench.judge(Asked::Strategy(own), Book::Paper);
        let intent = judged.approval.as_ref().unwrap().approved().intent();
        let capital = &judged.resolved["risk_capital"].value;
        assert_eq!(*capital, SettingValue::Money(intent.risk_capital));
        let of = |(name, it): (&String, &Resolved)| format!("{name} {} ({})", it.value, it.source);
        judged.resolved.iter().map(of).collect::<Vec<_>>()
    };
    let [loss, capital, fraction] = [
        "loss_per_unit 10.00 (risk.size_on_full_premium)",
        "risk_capital 5000.00 (account equity)",
        "risk_fraction 0.01 (risk.per_trade_risk_pct)",
    ];
    assert_eq!(receipt(&|_, _| {}), [loss, capital, fraction]);
    // A lower one of the lane counts, and an equal or a higher one says nothing.
    for own_pct in ["5", "1"] {
        let own = receipt(&|_, own| own.risk_pct = Some(pct(own_pct)));
        assert_eq!(own, [loss, capital, fraction]);
    }
    let lower = receipt(&|_, own| own.risk_pct = Some(pct("0.5")));
    let of_the_lane = "risk_fraction 0.005 (lane.spy_oss_2m.per_trade_risk_pct)";
    assert_eq!(lower, [loss, capital, of_the_lane]);
    let capped = receipt(&|bench, _| bench.settings.risk_capital_cap = Some(usd("4000")));
    let cap = "risk_capital 4000.00 (risk.capital_cap)";
    assert_eq!(capped, [loss, cap, fraction]);
    let equal = receipt(&|bench, _| bench.settings.risk_capital_cap = Some(usd("5000")));
    assert_eq!(equal, [loss, capital, fraction]);
    let by_stop = receipt(&|bench, own| {
        bench.settings.risk_size_on_full_premium = false;
        own.hard_stop = pct("0.5");
    });
    let stop = "loss_per_unit 5.00 (hard stop)";
    assert_eq!(by_stop, [stop, capital, fraction]);
}

/// Each setting that this task reads changes an answer.
#[test]
fn every_setting_that_is_read_here_counts() {
    /// A quantity, or the code of the refusal.
    fn answer(asked: Asked, change: impl FnOnce(&mut Bench)) -> Result<u32, ReasonCode> {
        let mut bench = Bench::new();
        change(&mut bench);
        let judged = bench.judge(asked, Book::Paper);
        match &judged.approval {
            Some(approval) => Ok(approval.approved().intent().entry.qty().get()),
            None => Err(refusal(&judged).code),
        }
    }
    let own = || automated(SPY, "0.10");
    assert_eq!(answer(own(), |_| {}), Ok(5));
    let more = |bench: &mut Bench| bench.settings.risk_per_trade_risk_pct = pct("2");
    assert_eq!(answer(own(), more), Ok(10));
    let cap = |bench: &mut Bench| bench.settings.risk_capital_cap = Some(usd("2000"));
    assert_eq!(answer(own(), cap), Ok(2));
    let stop = |bench: &mut Bench| bench.settings.risk_size_on_full_premium = false;
    assert_eq!(answer(own(), stop), Ok(25));
    let cost = |bench: &mut Bench| bench.settings.risk_max_position_cost_pct = pct("0.9");
    let refused = Err(ReasonCode::PositionCostExceeded);
    assert_eq!(answer(own(), cost), refused);
    let old = |bench: &mut Bench| {
        bench.waits(Duration::from_secs(61));
        let ages = &mut bench.settings.venue_account_summary_max_age_s;
        ages.iter_mut()
            .for_each(|(_, age)| *age = Duration::from_secs(60));
    };
    assert_eq!(answer(own(), old), Err(ReasonCode::BrokerSummaryStale));
}

/// REQ-RSK-003: the approval of a size is void when the price is more than one tick away.
#[test]
fn t_rsk_003_a_move_of_more_than_one_tick_voids_the_approval() {
    let ticks = series(SPY, 100).tick_grid;
    for (now, is_void) in [
        ("1.18", true),
        ("1.19", false),
        ("1.20", false),
        ("1.21", false),
        ("1.22", true),
    ] {
        let reason = void(px("1.20"), px(now), &ticks);
        assert_eq!(reason.is_some(), is_void, "{now}");
        if let Some(reason) = reason {
            assert!(reason.fits_schema());
            assert_eq!(words(&reason.evidence), "cause PRICE_MOVED");
        }
    }
}

/// Another record than the one of its order reserves nothing, and none is written before it.
#[test]
fn an_approval_that_nobody_hands_over_reserves_nothing() {
    let mut bench = Bench::new();
    drop(bench.judge(manual("0.45", 1), Book::Paper));
    assert_eq!(bench.reserved(0), usd("0"));
    let step = bench.hands_over(manual("0.45", 1), Book::Paper);
    let orders = step.records.iter();
    let orders = orders.filter(|it| matches!(it.event, Event::OrderCreated(OrderCreated { .. })));
    assert_eq!(orders.count(), 1);
    assert_eq!(bench.reserved(0), usd("45"));
}
