//! What everything open and ordered can still lose, against the capital of each account (30 §5).

use super::*;
use intellect_core::trading_types::{CancelCause, ReportedStatus};

/// One entry can take the whole capital, and no broker and no rail stands in its way.
fn at_the_capital() -> Bench {
    let mut bench = Bench::with_dry_run();
    bench.seats.push(bench.seat(OTHER));
    let settings = &mut bench.settings;
    settings.risk_max_position_cost_pct = pct("100");
    settings.risk_max_open_positions = u32::MAX;
    settings.risk_max_qty_per_contract = u32::MAX;
    settings.risk_max_orders_per_second = u32::MAX;
    settings.risk_max_daily_loss_owner = usd("1000000");
    for account in [PAPER, OTHER] {
        bench.hears(account, "5000", "1000000");
    }
    bench
}

/// Every place that an entry can go to.
const PLACES: [(&str, Book); 3] = [
    (PAPER, Book::Paper),
    (OTHER, Book::Paper),
    (PAPER, Book::Dry),
];

fn small() -> Asked {
    manual("0.10", 1)
}

/// The most that the account can take now, in contracts at 1.00.
fn room(bench: &mut Bench, account: &str, book: Book) -> u32 {
    let takes = |bench: &mut Bench, qty| {
        let asked = on(account, manual("1.00", qty));
        bench.judge(asked, book).approval.is_some()
    };
    let most = (1..=60).take_while(|qty| takes(bench, *qty)).last();
    most.unwrap_or(0)
}

/// Everything is blocked for this reason, and the module that watches over it says the same.
fn all_are_blocked(bench: &mut Bench) -> (ReasonCode, String) {
    let cap = bench.settings.risk_capital_cap;
    let over = bench.with_sources(None, |risk, seats, sources| {
        risk.over_capital(cap, seats, sources).unwrap()
    });
    for (account, book) in PLACES {
        let judged = bench.judge(on(account, small()), book);
        let mut checks = judged.checks.iter();
        let row = checks.find(|it| it.name == "committed_over_capital");
        let row = row.unwrap();
        assert_eq!(row.refusal, Some(over.reason.clone()), "{account} {book:?}");
        assert!(judged.approval.is_none());
        let by = words(&row.values);
        let expected = over.by.map_or("—".to_owned(), |by| by.amount_text());
        let expected = expected.trim_end_matches('0').trim_end_matches('.');
        assert_eq!(by, format!("committed_over_capital {expected}"));
    }
    (over.reason.code, words(&over.reason.evidence))
}

/// The evidence of a breach. The number of the account is masked.
fn over(account: &str, capital: &str, committed: &str) -> String {
    let account: AccountRef = account.parse().unwrap();
    format!("account {account}, capital {capital}, committed {committed}")
}

fn none_is_over(bench: &mut Bench) {
    let cap = bench.settings.risk_capital_cap;
    let over = bench.with_sources(None, |risk, seats, sources| {
        risk.over_capital(cap, seats, sources)
    });
    assert!(over.is_none(), "{over:?}");
}

/// `risk_capital − Σ committed risk − this reservation ≥ 0`, in each account and each book.
#[test]
fn t_rsk_005_an_entry_takes_what_is_left_of_the_capital_and_no_more() {
    let mut bench = at_the_capital();
    bench.buys(manual("2.00", 10), Book::Paper);
    let waits = bench.enters(manual("1.00", 20), Book::Paper).order_id;
    let judged = bench.judge(manual("1.00", 10), Book::Paper);
    let mut checks = judged.checks.iter();
    let row = checks.find(|it| it.name == "committed_risk").unwrap();
    let expected = "committed_risk 4000, committed_risk_needed 1000, committed_risk_room 1000";
    assert_eq!(words(&row.values), expected);
    assert!(judged.approval.is_some());
    drop(judged);
    let reason = bench.refuses(manual("1.001", 10), Book::Paper);
    assert_eq!(reason.code, ReasonCode::RiskBudgetExceeded);
    let expected = "needed 1001, room 1000, \
                    scope on this account beside what is open and ordered";
    assert_eq!(words(&reason.evidence), expected);
    // The capital of the others is theirs.
    assert_eq!(room(&mut bench, OTHER, Book::Paper), 50);
    assert_eq!(room(&mut bench, PAPER, Book::Dry), 50);
    bench.enters(manual("1.00", 50), Book::Dry);
    assert_eq!(room(&mut bench, PAPER, Book::Dry), 0);
    assert_eq!(room(&mut bench, PAPER, Book::Paper), 10);

    // What fills stays as the cost of what is open, and the rest of the order as before.
    bench.fills(waits, 5, "0.80");
    assert_eq!(room(&mut bench, PAPER, Book::Paper), 11);
    // Only the word of the venue frees the rest.
    bench.is_said(waits, ReportedStatus::Cancelled, 5);
    assert_eq!(room(&mut bench, PAPER, Book::Paper), 26);
}

/// `risk.capital_cap` limits each account by itself.
#[test]
fn t_rsk_005_two_accounts_can_each_use_the_cap_in_full() {
    let mut bench = at_the_capital();
    bench.settings.risk_capital_cap = Some(usd("1000"));
    for account in [PAPER, OTHER] {
        assert_eq!(room(&mut bench, account, Book::Paper), 10);
        bench.enters(on(account, manual("1.00", 10)), Book::Paper);
        assert_eq!(room(&mut bench, account, Book::Paper), 0);
    }
    none_is_over(&mut bench);
    // The owner lowers it below what is ordered already.
    bench.settings.risk_capital_cap = Some(usd("999"));
    let (code, text) = all_are_blocked(&mut bench);
    assert_eq!(code, ReasonCode::RiskCommittedOverCapital);
    assert_eq!(text, over(PAPER, "999", "1000"));
}

/// 16 §7: a breach in one account blocks all entries.
#[test]
fn t_rsk_005_an_account_over_its_capital_blocks_them_all() {
    let mut bench = at_the_capital();
    let sell = bench.buys(on(OTHER, with_target(manual("4.00", 10))), Book::Paper);
    bench.waits(Duration::from_secs(1));
    // What it holds has lost value, and the broker says so. At the capital nothing is wrong yet.
    bench.hears(OTHER, "4000", "1000000");
    none_is_over(&mut bench);
    assert_eq!(room(&mut bench, OTHER, Book::Paper), 0);
    assert_eq!(room(&mut bench, PAPER, Book::Paper), 50);
    bench.hears(OTHER, "3999.99", "1000000");
    let (code, text) = all_are_blocked(&mut bench);
    assert_eq!(code, ReasonCode::RiskCommittedOverCapital);
    assert_eq!(text, over(OTHER, "3999.99", "4000"));

    // It is no less so when the report is old.
    bench.waits(Duration::from_secs(1_800));
    bench.hears(PAPER, "5000", "1000000");
    assert_eq!(all_are_blocked(&mut bench).0, code);
    // It ends with its cause.
    bench.fills(sell.unwrap(), 1, "4.00");
    none_is_over(&mut bench);
    assert_eq!(room(&mut bench, PAPER, Book::Paper), 50);
}

/// The Dry Run book is a book too, and its breach is one.
#[test]
fn t_rsk_005_a_simulated_breach_blocks_them_all_too() {
    let mut bench = at_the_capital();
    bench.enters(manual("1.00", 40), Book::Dry);
    bench.waits(Duration::from_secs(1));
    bench.hears(PAPER, "3000", "1000000");
    let (code, text) = all_are_blocked(&mut bench);
    assert_eq!(code, ReasonCode::RiskCommittedOverCapital);
    let sim = bench.seats[1].account.named().full_text();
    assert_eq!(text, over(&sim, "3000", "4000"));
}

/// The money is that of the broker, and a result of the simulator changes nothing in it.
#[test]
fn t_rsk_005_a_simulated_result_that_nobody_knows_is_no_breach() {
    let mut bench = at_the_capital();
    bench.enters(manual("1.00", 1), Book::Dry);
    let sell = bench.buys(with_target(manual("1.00", 1)), Book::Dry);
    bench.fills(sell.unwrap(), 1, "1.00");
    bench.fees = None;
    none_is_over(&mut bench);
}

/// Nobody knows whether an account keeps to its capital when nobody knows its capital.
#[test]
fn t_rsk_005_an_account_with_something_at_risk_and_no_report_blocks_them_all() {
    let mut bench = at_the_capital();
    bench.buys(on(OTHER, manual("1.00", 10)), Book::Paper);
    bench.enters(on(OTHER, manual("1.00", 5)), Book::Paper);
    let before = [
        room(&mut bench, PAPER, Book::Paper),
        room(&mut bench, OTHER, Book::Paper),
    ];
    assert_eq!(before, [50, 35]);
    bench.restarts();
    bench.hears(PAPER, "5000", "1000000");
    let (code, _) = all_are_blocked(&mut bench);
    assert_eq!(code, ReasonCode::VenueNotReady);
    // The records tell the same account, so the same is left.
    bench.hears(OTHER, "5000", "1000000");
    let after = [
        room(&mut bench, PAPER, Book::Paper),
        room(&mut bench, OTHER, Book::Paper),
    ];
    assert_eq!(after, before);

    // One that has nothing at risk cannot be over anything.
    let mut bench = at_the_capital();
    bench.restarts();
    bench.hears(PAPER, "5000", "1000000");
    assert_eq!(room(&mut bench, PAPER, Book::Paper), 50);
    assert_eq!(room(&mut bench, OTHER, Book::Paper), 0);
}

/// L17: "Never on a timeout; an UNKNOWN order keeps its reservation."
#[test]
fn t_rsk_005_no_time_frees_anything() {
    let mut bench = at_the_capital();
    bench.ack_timeout = Duration::from_secs(3);
    let (lost, record) = bench.creates(manual("1.00", 30), Book::Paper);
    bench.step(0, What::Release(record));
    let waits = bench.enters(manual("1.00", 10), Book::Paper).order_id;
    for wait in [3, 60, 3_600, 86_400, 30 * 86_400] {
        bench.waits(Duration::from_secs(wait));
        bench.step(0, What::Tick);
        assert!(matches!(bench.state(lost), OrderState::Unknown(_)));
        assert_eq!(bench.reserved(0), usd("4000"));
        bench.restarts();
        assert!(matches!(bench.state(waits), OrderState::Unknown(_)));
        assert_eq!(bench.reserved(0), usd("4000"));
    }
}

/// An order that was refused before anything left holds nothing any more.
#[test]
fn t_rsk_005_an_order_that_never_left_frees_what_it_held() {
    let mut bench = at_the_capital();
    let (order_id, record) = bench.creates(manual("1.00", 30), Book::Paper);
    assert_eq!(room(&mut bench, PAPER, Book::Paper), 20);
    let reason = Reason::new(ReasonCode::HaltedResumeRequired, []);
    bench.step(0, What::Withdraw { record, reason });
    assert_eq!(bench.state(order_id), OrderState::NotSent);
    assert_eq!(room(&mut bench, PAPER, Book::Paper), 50);

    // A cancel that is only asked for frees nothing.
    let waits = bench.enters(manual("1.00", 30), Book::Paper).order_id;
    let cancel = What::Cancel {
        order_id: waits,
        cause: CancelCause::Owner,
    };
    let record = bench.step(0, cancel).records[0].event_id;
    bench.step(0, What::Release(record));
    assert_eq!(room(&mut bench, PAPER, Book::Paper), 20);
}

/// 30 §5: what comes back counts at once, also when that is more than the capital.
#[test]
fn t_rsk_005_a_fill_after_the_end_of_its_order_can_break_the_capital() {
    let mut bench = at_the_capital();
    let ended = bench.enters(manual("1.00", 50), Book::Paper).order_id;
    bench.is_said(ended, ReportedStatus::Cancelled, 0);
    bench.enters(manual("1.00", 50), Book::Paper);
    none_is_over(&mut bench);
    bench.fills(ended, 1, "1.00");
    let (code, text) = all_are_blocked(&mut bench);
    assert_eq!(code, ReasonCode::RiskCommittedOverCapital);
    // Its other 49 can fill too, until the venue has said how it stands.
    assert_eq!(text, over(PAPER, "5000", "10000"));
}

/// It reserves as an entry does: the next one sees it.
#[test]
fn t_rsk_005_a_raise_takes_the_capital_from_the_next_entry() {
    let mut bench = at_the_capital();
    let order_id = bench.enters(manual("1.00", 20), Book::Paper).order_id;
    assert_eq!(room(&mut bench, PAPER, Book::Paper), 30);
    // The order holds 2,000 of the 5,000 by itself, and they are in its new total.
    let reason = bench.raises(order_id, 51, limit("1.00")).unwrap_err();
    assert_eq!(reason.code, ReasonCode::PositionCostExceeded);
    let step = bench.raises(order_id, 25, limit("1.20")).unwrap();
    assert_eq!(bench.reserved(0), usd("3000"));
    assert_eq!(room(&mut bench, PAPER, Book::Paper), 20);
    bench.step(0, What::Release(step.records[0].event_id));
    assert_eq!(room(&mut bench, PAPER, Book::Paper), 20);
    bench.is_said(order_id, ReportedStatus::ChangeRefused, 0);
    assert_eq!(room(&mut bench, PAPER, Book::Paper), 30);

    // Beside another entry it can have what that one leaves.
    let mut bench = at_the_capital();
    let order_id = bench.enters(manual("1.00", 20), Book::Paper).order_id;
    bench.enters(manual("1.00", 20), Book::Paper);
    let reason = bench.raises(order_id, 31, limit("1.00")).unwrap_err();
    assert_eq!(reason.code, ReasonCode::RiskBudgetExceeded);
    bench.raises(order_id, 30, limit("1.00")).unwrap();
    assert_eq!(room(&mut bench, PAPER, Book::Paper), 0);
}

/// What an exercise has sold short can cost more than it has brought.
#[test]
fn t_rsk_005_what_is_short_has_no_limit_but_its_price() {
    let mut bench = at_the_capital();
    bench.sells_shares();
    bench.waits(Duration::from_secs(1));
    let blocked = |bench: &mut Bench, equity: &str| {
        for account in [PAPER, OTHER] {
            bench.hears(account, equity, "1000000");
        }
        all_are_blocked(bench)
    };
    // Nobody says what the shares cost now.
    assert_eq!(blocked(&mut bench, "100000").0, ReasonCode::VenueNotReady);
    bench.prices.insert("SPY".to_owned(), px("600"));
    let (code, text) = blocked(&mut bench, "59999.99");
    assert_eq!(code, ReasonCode::RiskCommittedOverCapital);
    assert_eq!(text, over(PAPER, "59999.99", "60000"));
    bench.waits(Duration::from_secs(1));
    bench.hears(PAPER, "60000", "1000000");
    none_is_over(&mut bench);

    // A short option can cost any amount, whatever its price is.
    let mut bench = at_the_capital();
    bench.prices.insert(SPY.to_owned(), px("1.00"));
    let sell = bench.buys(with_target(manual("1.00", 1)), Book::Paper);
    bench.fills(sell.unwrap(), 2, "1.00");
    assert_eq!(all_are_blocked(&mut bench).0, ReasonCode::VenueNotReady);
}
