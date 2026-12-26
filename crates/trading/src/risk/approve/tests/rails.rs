//! The rails of 30 §4, each at its limit and one step over it, and over the accounts that it is for.

use super::*;
use intellect_core::trading_types::{CancelCause, Delivery, ExpiryOutcome, ReportedStatus};

const LIVE: &str = "ibkr:live:U1234567";

/// So much money, and so high limits, that only the rail refuses that a test is about.
fn wide() -> Bench {
    let mut bench = Bench::new();
    let settings = &mut bench.settings;
    settings.risk_max_daily_loss_owner = usd("1000000");
    settings.risk_max_open_positions = u32::MAX;
    settings.risk_max_qty_per_contract = u32::MAX;
    settings.risk_max_orders_per_second = u32::MAX;
    bench.hears(PAPER, "1000000", "1000000");
    bench
}

/// The same with a second paper account, a live one, and Dry Run for the first.
fn with_all_accounts() -> Bench {
    let mut bench = wide();
    for account in [OTHER, LIVE] {
        bench.seats.push(bench.seat(account));
        bench.hears(account, "1000000", "1000000");
    }
    bench.with_the_simulator();
    bench
}

fn entry() -> Asked {
    manual("0.10", 1)
}

/// What a row says about an entry, and why it refuses it.
fn row(bench: &mut Bench, name: &str, asked: Asked, book: Book) -> (String, Option<Reason>) {
    let judged = bench.judge(asked, book);
    let check = judged.checks.iter().find(|it| it.name == name).unwrap();
    let others = judged.checks.iter().filter(|it| it.name != name);
    let others: Vec<_> = others.filter(|it| it.refusal.is_some()).collect();
    assert!(others.is_empty(), "{others:?}");
    assert_eq!(judged.approval.is_none(), check.refusal.is_some());
    let value = check.values.iter().find(|(it, _)| *it == name).unwrap();
    let value = words(&[(name.to_owned(), value.1.clone())].into());
    let (_, value) = value.split_once(' ').unwrap();
    (value.to_owned(), check.refusal.clone())
}

fn value(bench: &mut Bench, name: &str, asked: Asked, book: Book) -> String {
    row(bench, name, asked, book).0
}

/// The loss counted today over all accounts of this book.
fn loss(bench: &mut Bench) -> String {
    value(bench, "daily_loss_owner", entry(), Book::Paper)
}

fn said(reason: Option<Reason>) -> (ReasonCode, String) {
    let reason = reason.unwrap();
    (reason.code, words(&reason.evidence))
}

/// 30 §4: at the limit, and nothing waits for a final receipt.
#[test]
fn t_rsk_005_a_closing_fill_counts_at_once_and_at_the_limit_an_entry_is_refused() {
    let mut bench = wide();
    bench.settings.risk_max_daily_loss_owner = usd("100");
    bench.prices.insert(SPY.to_owned(), px("3.00"));
    let held = bench.buys(with_target(manual("3.00", 1)), Book::Paper);
    bench.has_lost(PAPER, Book::Paper, 99);
    assert_eq!(loss(&mut bench), "99");
    bench.has_lost(PAPER, Book::Paper, 1);
    let (counted, refusal) = row(&mut bench, "daily_loss_owner", entry(), Book::Paper);
    assert_eq!(counted, "100");
    let text = "counted 100, limit 100, scope over all your accounts";
    assert_eq!(said(refusal), (ReasonCode::RiskDailyLoss, text.to_owned()));

    // It latches nothing: a gain of today makes room again, and it counts no less than a loss.
    bench.fills(held.unwrap(), 1, "3.01");
    assert_eq!(loss(&mut bench), "99");
}

/// REQ-SIG-012: at a limit that lets nothing in, everything still gets out.
#[test]
fn t_rsk_005_no_exit_and_no_cancel_waits_for_a_rail() {
    let mut bench = wide();
    let (held, waits) = (
        bench.enters(with_target(manual("3.00", 2)), Book::Paper),
        bench.enters(entry(), Book::Paper),
    );
    let settings = &mut bench.settings;
    settings.risk_max_daily_loss_owner = usd("0");
    settings.risk_max_open_positions = 0;
    settings.risk_max_qty_per_contract = 0;
    settings.risk_max_orders_per_second = 0;
    let halted = Reason::new(ReasonCode::HaltedResumeRequired, []);
    bench.blocked.insert(PAPER.to_owned(), halted);
    let step = bench.fills(held.order_id, 2, "3.00");
    let (sell, record) = created_in(&step).unwrap();
    assert_eq!(bench.step(0, What::Release(record)).commands.len(), 1);
    bench.fills(sell, 2, "0.01");
    assert_eq!(bench.state(sell), OrderState::Filled);
    let cancel = What::Cancel {
        order_id: waits.order_id,
        cause: CancelCause::Owner,
    };
    let record = bench.step(0, cancel).records[0].event_id;
    assert_eq!(bench.step(0, What::Release(record)).commands.len(), 1);
}

/// The owner's limit has no "off", and that of one account has.
#[test]
fn t_rsk_005_a_limit_of_nothing_refuses_every_entry() {
    let mut bench = wide();
    assert_eq!(bench.settings.risk_max_daily_loss_account, usd("0"));
    bench.has_lost(PAPER, Book::Paper, 50);
    let (counted, refusal) = row(&mut bench, "daily_loss_account", entry(), Book::Paper);
    assert_eq!((counted.as_str(), refusal), ("50", None));

    let mut bench = wide();
    bench.settings.risk_max_daily_loss_owner = usd("0");
    let (counted, refusal) = row(&mut bench, "daily_loss_owner", entry(), Book::Paper);
    assert_eq!(counted, "0");
    assert_eq!(said(refusal).0, ReasonCode::RiskDailyLoss);
}

#[test]
fn t_rsk_005_an_open_loss_counts_with_its_fees_and_an_open_gain_does_not() {
    let mut bench = wide();
    bench.fees = Some(costs("1"));
    bench.buys(manual("2.00", 2), Book::Paper);
    bench.buys(of(SPX, manual("5.00", 1)), Book::Paper);
    for (spy, spx, counted) in [
        // 402 were paid, and 300 would come back.
        (Some("1.50"), Some("9.00"), "102"),
        (Some("2.01"), Some("9.00"), "0"),
        (Some("2.00"), Some("5.00"), "3"),
        // Without a price all of it counts, and so it does when it is worth nothing.
        (None, Some("9.00"), "402"),
        (Some("0"), Some("9.00"), "402"),
        (None, None, "903"),
    ] {
        let mut price = |contract: &str, price: Option<&str>| {
            bench.prices.remove(contract);
            let price = price.map(|price| (contract.to_owned(), px(price)));
            bench.prices.extend(price);
        };
        price(SPY, spy);
        price(SPX, spx);
        assert_eq!(loss(&mut bench), counted, "{spy:?} {spx:?}");
    }
}

/// The lots of one position are one, and two positions in one contract are two.
#[test]
fn t_rsk_005_each_position_counts_by_itself() {
    let mut bench = wide();
    bench.prices.insert(SPY.to_owned(), px("1.50"));
    let both = bench.enters(manual("2.00", 2), Book::Paper).order_id;
    bench.fills(both, 1, "2.00");
    bench.fills(both, 1, "1.00");
    assert_eq!(loss(&mut bench), "0");
    bench.buys(manual("2.00", 1), Book::Paper);
    bench.buys(manual("1.00", 1), Book::Paper);
    assert_eq!(loss(&mut bench), "50");
    // A gain that is closed counts against what is open.
    let sell = bench.buys(with_target(manual("1.00", 1)), Book::Paper);
    bench.fills(sell.unwrap(), 1, "1.20");
    assert_eq!(loss(&mut bench), "30");
}

/// 30 §4: "The day of a result is the day of its event, whenever the report comes."
#[test]
fn t_rsk_005_a_settlement_that_is_reported_the_next_morning_belongs_to_the_day_before() {
    let night = Duration::from_secs(16 * 3_600);
    let mut bench = wide();
    let entry = bench.holds_until_the_end(PAPER, manual("1.00", 1));
    // It waits for its settlement, and no price of before says anything.
    bench.prices.insert(SPY.to_owned(), px("9.00"));
    assert_eq!(loss(&mut bench), "100");
    bench.waits(night);
    bench.hears(PAPER, "1000000", "1000000");
    assert_eq!(loss(&mut bench), "0");
    // What it can lose stays until it is settled.
    let committed = |bench: &mut Bench| {
        let judged = bench.judge(manual("0.10", 1), Book::Paper);
        let mut checks = judged.checks.iter();
        let row = checks.find(|it| it.name == "committed_risk").unwrap();
        words(&row.values)
    };
    assert!(committed(&mut bench).starts_with("committed_risk 100, "));
    bench.ends(entry, 1, ExpiryOutcome::Worthless);
    assert!(committed(&mut bench).starts_with("committed_risk 0, "));
    assert_eq!(loss(&mut bench), "0");

    // Reported on its own day, it counts on that day and not on the next.
    let mut bench = wide();
    bench.loses(PAPER, "100");
    assert_eq!(loss(&mut bench), "100");
    bench.waits(night);
    bench.hears(PAPER, "1000000", "1000000");
    assert_eq!(loss(&mut bench), "0");

    // So does what was sold.
    let mut bench = wide();
    bench.has_lost(PAPER, Book::Paper, 30);
    assert_eq!(loss(&mut bench), "30");
    bench.waits(Duration::from_secs(4 * 3_600) + night);
    bench.hears(PAPER, "1000000", "1000000");
    assert_eq!(loss(&mut bench), "0");
}

/// Until the last trade its price counts, and from then on its cost.
#[test]
fn t_rsk_005_a_contract_has_a_price_until_its_last_trade() {
    let mut bench = wide();
    bench.prices.insert(SPY.to_owned(), px("1.00"));
    bench.buys(manual("1.00", 1), Book::Paper);
    bench.waits(Duration::from_secs(4 * 3_600) - Duration::from_nanos(1));
    bench.hears(PAPER, "1000000", "1000000");
    assert_eq!(loss(&mut bench), "0");
    bench.waits(Duration::from_nanos(1));
    assert_eq!(loss(&mut bench), "100");
}

/// Nobody guesses: what cannot be said refuses every entry.
#[test]
fn t_rsk_005_a_loss_that_nobody_can_say_refuses_every_entry() {
    let refused = |bench: &mut Bench| {
        let judged = bench.judge(entry(), Book::Paper);
        let mut checks = judged.checks.iter();
        let row = checks.find(|it| it.name == "daily_loss_owner").unwrap();
        let reason = row.refusal.clone().unwrap();
        assert_eq!(reason.code, ReasonCode::RiskDailyLoss);
        assert!(judged.approval.is_none());
        words(&row.values)
    };
    let nothing = "daily_loss_owner —, daily_loss_owner_limit 1000000";

    // Short shares without a price.
    let mut bench = wide();
    bench.sells_shares();
    bench.waits(Duration::from_secs(1));
    bench.hears(PAPER, "1000000", "1000000");
    assert_eq!(refused(&mut bench), nothing);
    // They have brought 590 each. The put for them has cost 100, a dollar for each.
    for (price, counted) in [("590", "100"), ("595", "600"), ("589", "0"), ("580", "0")] {
        bench.prices.insert("SPY".to_owned(), px(price));
        assert_eq!(loss(&mut bench), counted, "{price}");
    }

    // A contract that is short, whatever its price is.
    let mut bench = wide();
    bench.prices.insert(SPY.to_owned(), px("1.00"));
    let sell = bench.buys(with_target(manual("1.00", 1)), Book::Paper);
    bench.fills(sell.unwrap(), 2, "1.25");
    assert_eq!(refused(&mut bench), nothing);

    // Fees that no table names.
    let mut bench = wide();
    bench.prices.insert(SPY.to_owned(), px("1.00"));
    bench.buys(manual("1.00", 1), Book::Paper);
    bench.fees = None;
    assert_eq!(refused(&mut bench), nothing);

    // A moment that no calendar knows.
    let mut bench = wide();
    bench.waits(Duration::from_secs(40 * 3_600));
    bench.hears(PAPER, "1000000", "1000000");
    assert_eq!(refused(&mut bench), nothing);

    // Nothing is open any more, and one of its fees has no table.
    let mut bench = wide();
    bench.has_lost(PAPER, Book::Paper, 40);
    bench.waits(Duration::from_secs(1));
    bench.hears(PAPER, "1000000", "1000000");
    assert_eq!(loss(&mut bench), "40");
    bench.fees = None;
    assert_eq!(refused(&mut bench), nothing);

    // Both executions are from a day that no calendar knows, and today is known.
    let mut bench = wide();
    let early = |bench: &Bench, seconds: i64| {
        let ago = 3 * 24 * 3_600 - seconds;
        Some(TsNs(bench.now().ts_ns.0 - ago * 1_000_000_000))
    };
    let entry_id = bench.enters(with_target(manual("1.00", 1)), Book::Paper);
    bench.happened = early(&bench, 0);
    let step = bench.fills(entry_id.order_id, 1, "1.00");
    let (sell, record) = created_in(&step).unwrap();
    bench.sends(sell, record);
    bench.happened = early(&bench, 1);
    bench.fills(sell, 1, "0.60");
    bench.waits(Duration::from_secs(1));
    bench.hears(PAPER, "1000000", "1000000");
    assert!(bench.at_risk(0).open.is_empty());
    assert_eq!(refused(&mut bench), nothing);

    // Long shares without a price. Their whole cost is not taken for the answer.
    let mut bench = wide();
    let entry = bench.holds_until_the_end(PAPER, manual("1.00", 1));
    let paid = Delivery {
        cash: usd("-59000"),
        settlement_px: Some(px("600")),
    };
    bench.ends(entry, 1, ExpiryOutcome::Exercised(paid));
    bench.waits(Duration::from_secs(1));
    bench.hears(PAPER, "1000000", "1000000");
    assert_eq!(refused(&mut bench), nothing);
}

/// Shares that an exercise has brought in are worth what the underlying is.
#[test]
fn t_rsk_005_delivered_shares_count_at_the_last_price_of_the_underlying() {
    let mut bench = wide();
    let entry = bench.holds_until_the_end(PAPER, manual("1.00", 1));
    let paid = Delivery {
        cash: usd("-59000"),
        settlement_px: Some(px("600")),
    };
    bench.ends(entry, 1, ExpiryOutcome::Exercised(paid));
    bench.waits(Duration::from_secs(1));
    bench.hears(PAPER, "1000000", "1000000");
    bench.prices.insert("SPY".to_owned(), px("588"));
    // 100 for the call and 2 for each share.
    assert_eq!(loss(&mut bench), "300");
}

/// "Real and simulated results never offset each other", and neither do paper and live.
#[test]
fn t_rsk_005_each_daily_limit_counts_its_own_accounts() {
    let mut bench = with_all_accounts();
    let sim = Account::new("sim:paper:RUN2".parse().unwrap());
    let seat = Seat::dry(sim, LIVE.parse().unwrap(), bench.now().ts_ns);
    bench.seats.push(seat);
    let places = [
        (PAPER, Book::Paper, 60),
        (OTHER, Book::Paper, 30),
        (PAPER, Book::Dry, 5),
        (LIVE, Book::Live, 7),
        (LIVE, Book::Dry, 3),
    ];
    for (account, book, dollars) in places {
        bench.has_lost(account, book, dollars);
    }
    let mut both = |account: &str, book: Book| {
        let mut one = |name| value(&mut bench, name, on(account, entry()), book);
        (one("daily_loss_owner"), one("daily_loss_account"))
    };
    let text = |owner: &str, account: &str| (owner.to_owned(), account.to_owned());
    assert_eq!(both(PAPER, Book::Paper), text("90", "60"));
    assert_eq!(both(OTHER, Book::Paper), text("90", "30"));
    assert_eq!(both(PAPER, Book::Dry), text("5", "5"));
    assert_eq!(both(LIVE, Book::Live), text("7", "7"));
    assert_eq!(both(LIVE, Book::Dry), text("3", "3"));

    // The limit of one account holds for each by itself.
    bench.settings.risk_max_daily_loss_account = usd("30");
    let name = "daily_loss_account";
    let (_, refusal) = row(&mut bench, name, on(OTHER, entry()), Book::Paper);
    let expected = "counted 30, limit 30, scope on this account";
    assert_eq!(said(refusal).1, expected);
    for (account, book) in [(PAPER, Book::Dry), (LIVE, Book::Live)] {
        assert_eq!(row(&mut bench, name, on(account, entry()), book).1, None);
    }
    bench.settings.risk_max_daily_loss_account = usd("31");
    assert_eq!(
        row(&mut bench, name, on(OTHER, entry()), Book::Paper).1,
        None
    );
    bench.settings.risk_max_daily_loss_account = usd("5");
    let (_, refusal) = row(&mut bench, name, entry(), Book::Dry);
    let expected = "counted 5, limit 5, scope on this account in Dry Run";
    assert_eq!(said(refusal).1, expected);
}

#[test]
fn t_rsk_005_a_position_that_is_open_or_ordered_counts_once() {
    let mut bench = with_all_accounts();
    bench.settings.risk_max_open_positions = 2;
    let name = "open_positions";
    let held = bench.enters(with_target(manual("1.00", 3)), Book::Paper);
    bench.fills(held.order_id, 1, "1.00");
    bench.fills(held.order_id, 1, "0.90");
    // Two lots, a rest that still works and a sell are one position.
    assert_eq!(
        row(&mut bench, name, entry(), Book::Paper),
        ("2".to_owned(), None)
    );
    let waits = bench.enters(on(OTHER, entry()), Book::Paper);
    for account in [PAPER, OTHER] {
        let (count, refusal) = row(&mut bench, name, on(account, entry()), Book::Paper);
        assert_eq!(count, "3");
        let expected = (ReasonCode::RiskMaxPositions, "limit 2, open 2".to_owned());
        assert_eq!(said(refusal), expected);
    }
    // Dry Run and the live accounts count their own.
    for (account, book) in [(PAPER, Book::Dry), (LIVE, Book::Live)] {
        assert_eq!(value(&mut bench, name, on(account, entry()), book), "1");
    }
    // A change of an order opens nothing new.
    let change = bench
        .judge_change(waits.order_id, 2, limit("0.10"))
        .unwrap();
    assert!(change.approval.is_some());
    drop(change);

    // An order that has ended is none.
    bench.is_said(waits.order_id, ReportedStatus::Cancelled, 0);
    assert_eq!(bench.state(waits.order_id), OrderState::Cancelled);
    assert_eq!(value(&mut bench, name, entry(), Book::Paper), "2");
}

#[test]
fn t_rsk_005_the_quantity_of_a_contract_counts_what_is_held_and_what_can_still_fill() {
    let mut bench = with_all_accounts();
    bench.settings.risk_max_qty_per_contract = 10;
    let name = "contract_qty";
    let sell = bench.buys(with_target(manual("1.00", 4)), Book::Paper);
    let waits = bench.enters(on(OTHER, manual("0.10", 3)), Book::Paper);
    bench.fills(waits.order_id, 1, "0.10");
    for account in [PAPER, OTHER] {
        let asked = |qty| on(account, manual("0.10", qty));
        assert_eq!(
            row(&mut bench, name, asked(3), Book::Paper),
            ("10".to_owned(), None)
        );
        let (together, refusal) = row(&mut bench, name, asked(4), Book::Paper);
        assert_eq!(together, "11");
        let text = format!("asked 4, contract {SPY}, held 7, limit 10");
        assert_eq!(said(refusal), (ReasonCode::RiskMaxQty, text));
    }
    // Another contract and another book have nothing yet.
    let other = of(SPX, manual("0.10", 10));
    assert_eq!(value(&mut bench, name, other, Book::Paper), "10");
    assert_eq!(value(&mut bench, name, manual("0.10", 10), Book::Dry), "10");

    // A change is for its new total, in which its own fill stands already.
    let mut change = |qty| {
        let judged = bench
            .judge_change(waits.order_id, qty, limit("0.10"))
            .unwrap();
        judged.approval.is_some()
    };
    assert_eq!((change(6), change(7)), (true, false));

    // What was sold makes room. One more than was held makes none.
    let sell = sell.unwrap();
    bench.fills(sell, 4, "1.00");
    assert_eq!(value(&mut bench, name, manual("0.10", 1), Book::Paper), "4");
}

/// One contract that is short takes as much of the limit as one that is held.
#[test]
fn t_rsk_005_a_short_contract_makes_no_room() {
    let mut bench = wide();
    let sell = bench.buys(with_target(manual("1.00", 4)), Book::Paper);
    bench.fills(sell.unwrap(), 6, "1.00");
    let judged = bench.judge(manual("0.10", 1), Book::Paper);
    let mut checks = judged.checks.iter();
    let row = checks.find(|it| it.name == "contract_qty").unwrap();
    assert!(words(&row.values).starts_with("contract_qty 3, "));
}

/// A whole second back, its first moment too.
#[test]
fn t_rsk_005_every_order_of_the_last_second_counts() {
    let mut bench = with_all_accounts();
    bench.settings.risk_max_orders_per_second = 3;
    let name = "orders_per_second";
    // An entry and its sell, and an entry on another account.
    bench.buys(with_target(manual("1.00", 1)), Book::Paper);
    assert_eq!(
        row(&mut bench, name, entry(), Book::Paper),
        ("3".to_owned(), None)
    );
    bench.enters(on(OTHER, entry()), Book::Paper);
    let refused = (ReasonCode::RiskOrderRate, "limit 3, orders 3".to_owned());
    for wait in [Duration::ZERO, Duration::from_secs(1)] {
        bench.waits(wait);
        let (count, refusal) = row(&mut bench, name, entry(), Book::Paper);
        assert_eq!((count.as_str(), said(refusal)), ("4", refused.clone()));
        assert_eq!(value(&mut bench, name, entry(), Book::Dry), "1");
    }
    bench.waits(Duration::from_nanos(1));
    assert_eq!(value(&mut bench, name, entry(), Book::Paper), "1");

    // One that has ended with nothing was made too.
    let order_id = bench.enters(entry(), Book::Paper).order_id;
    bench.is_said(order_id, ReportedStatus::Cancelled, 0);
    assert_eq!(bench.state(order_id), OrderState::Cancelled);
    assert_eq!(value(&mut bench, name, entry(), Book::Paper), "2");
}

/// The share of the middle of the market that the limit may be away from it, on both sides.
#[test]
fn t_rsk_005_a_limit_far_from_the_market_is_refused() {
    let mut bench = wide();
    let name = "entry_limit";
    for (share, bid, ask, asked, is_kept) in [
        ("0.20", "1.00", "1.00", "1.20", true),
        ("0.20", "1.00", "1.00", "1.21", false),
        ("0.20", "1.00", "1.00", "0.80", true),
        ("0.20", "1.00", "1.00", "0.79", false),
        // The middle is 1.025, and a fifth more is 1.23.
        ("0.20", "1.00", "1.05", "1.23", true),
        ("0.20", "1.00", "1.05", "1.24", false),
        ("0.20", "0", "0.10", "0.06", true),
        ("0.20", "0", "0.10", "0.07", false),
        ("0", "1.00", "1.02", "1.01", true),
        ("0", "1.00", "1.02", "1.02", false),
    ] {
        bench.settings.risk_fat_finger_pct = pct(share);
        bench.quote = Some(Some((px(bid), px(ask))));
        let (_, refusal) = row(&mut bench, name, manual(asked, 1), Book::Paper);
        assert_eq!(refusal.is_none(), is_kept, "{asked} for {bid} to {ask}");
    }
    bench.settings.risk_fat_finger_pct = pct("0.20");
    bench.quote = Some(Some((px("1.00"), px("1.05"))));
    let (_, refusal) = row(&mut bench, name, manual("1.24", 1), Book::Paper);
    let text = format!("allowed_pct 0.20, contract {SPY}, limit_price 1.24, reference 1.025");
    assert_eq!(said(refusal), (ReasonCode::RiskFatFinger, text));

    // Without a market nobody knows how far it is, and one of nothing is none.
    for quote in [None, Some((px("0"), px("0")))] {
        bench.quote = Some(quote);
        let (_, refusal) = row(&mut bench, name, manual("1.00", 1), Book::Paper);
        assert_eq!(said(refusal).0, ReasonCode::RiskFatFinger);
    }
}

/// 16 §7: the reason is that of the block, and an entry of Dry Run is no way around it.
#[test]
fn t_rsk_005_a_blocked_account_takes_no_entry() {
    let halted = || Reason::new(ReasonCode::HaltedResumeRequired, []);
    let mut bench = with_all_accounts();
    let sim = bench.seats.last().unwrap().account.named().full_text();
    let places = [
        (PAPER, Book::Paper),
        (OTHER, Book::Paper),
        (PAPER, Book::Dry),
        (LIVE, Book::Live),
    ];
    for (blocked, takes) in [
        (PAPER, [false, true, false, true]),
        (OTHER, [true, false, true, true]),
        (sim.as_str(), [true, true, false, true]),
    ] {
        bench.blocked = [(blocked.to_owned(), halted())].into();
        for ((account, book), is_taken) in places.into_iter().zip(takes) {
            let (state, refusal) = row(&mut bench, "entries", on(account, entry()), book);
            let expected = (!is_taken).then(halted);
            assert_eq!(refusal, expected, "{blocked} for {account} {book:?}");
            let name = if is_taken {
                "allowed"
            } else {
                "HALTED_RESUME_REQUIRED"
            };
            assert_eq!(state, name);
        }
    }
}

/// 30 §4: "A rail refuses; it never reduces a quantity silently."
#[test]
fn t_rsk_007_a_quantity_that_breaks_a_rail_is_refused_and_never_resized() {
    let mut bench = wide();
    bench.settings.risk_max_qty_per_contract = 4;
    let reason = bench.refuses(manual("0.10", 5), Book::Paper);
    assert_eq!(reason.code, ReasonCode::RiskMaxQty);
    let created = bench.enters(manual("0.10", 4), Book::Paper);
    assert_eq!(created.terms.qty, count(4));
    // The same for the size of an automated entry.
    let sized = bench.judge(automated(SPY, "0.45"), Book::Paper);
    assert_eq!(refusal(&sized).code, ReasonCode::RiskMaxQty);
}
