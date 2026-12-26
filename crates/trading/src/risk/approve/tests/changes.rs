//! A change of a working entry that adds exposure (30 §5).

use super::*;
use intellect_core::signal_types::{Target, TargetSource};

/// What comes of a change: the new terms with their reservation, or the code of the refusal.
/// `None`: there is nothing to judge.
fn change(
    bench: &mut Bench,
    order_id: OrderId,
    qty: u32,
    price: OrderPrice,
) -> Option<Result<Change, Reason>> {
    let judged = bench.judge_change(order_id, qty, price)?;
    Some(match &judged.approval {
        Some(approval) => Ok(*approval.approved().change()),
        None => Err(refusal(&judged)),
    })
}

#[test]
fn t_rsk_004_a_change_that_adds_exposure_is_judged_for_the_new_total() {
    let mut bench = Bench::new();
    bench.hears(PAPER, "5000", "900");
    let order_id = bench.enters(manual("0.40", 10), Book::Paper).order_id;
    // 400 are held for it. They are in the new total, so they do not count beside it.
    for (qty, price, total) in [
        (20, "0.45", "900"),
        (10, "0.90", "900"),
        (11, "0.40", "440"),
        (11, "0.30", "440"),
    ] {
        let approved = change(&mut bench, order_id, qty, limit(price))
            .unwrap()
            .unwrap();
        let expected = Change {
            order_id,
            qty: count(qty),
            limit: px(price),
            reservation: usd(total),
            expires_at: TsNs(bench.now().ts_ns.0 + 2_000_000_000),
        };
        assert_eq!(approved, expected);
    }
    let refused = change(&mut bench, order_id, 20, limit("0.46")).unwrap();
    let reason = refused.unwrap_err();
    assert_eq!(reason.code, ReasonCode::InsufficientBuyingPower);
    assert_eq!(words(&reason.evidence), "buying_power 900, needed 920");
    // The order and what it holds are as they were.
    assert_eq!(bench.reserved(0), usd("400"));
    assert_eq!(bench.state(order_id), OrderState::Acked);

    // The limit on the cost, and an order without a cost.
    bench.hears(PAPER, "5000", "5000");
    for (qty, price) in [(25, limit("0.401")), (10, OrderPrice::Market)] {
        let refused = change(&mut bench, order_id, qty, price).unwrap();
        assert_eq!(refused.unwrap_err().code, ReasonCode::PositionCostExceeded);
    }
    let whole = change(&mut bench, order_id, 25, limit("0.40")).unwrap();
    assert_eq!(whole.unwrap().reservation, usd("1000"));
}

/// Its own fills are in the new total too. Those of another trade are not.
#[test]
fn t_rsk_004_what_the_order_has_filled_counts_once() {
    let mut bench = Bench::new();
    bench.hears(PAPER, "5000", "900");
    bench.waits(Duration::from_secs(1));
    let order_id = bench.enters(manual("0.40", 10), Book::Paper).order_id;
    bench.fills(order_id, 4, "0.40");
    let approved = change(&mut bench, order_id, 20, limit("0.45")).unwrap();
    assert_eq!(approved.unwrap().reservation, usd("900"));

    let other = bench.enters(manual("0.10", 4), Book::Paper).order_id;
    bench.fills(other, 3, "0.10");
    let refused = change(&mut bench, order_id, 20, limit("0.45")).unwrap();
    let reason = refused.unwrap_err();
    assert_eq!(words(&reason.evidence), "buying_power 900, needed 940");
}

#[test]
fn t_rsk_004_a_change_that_adds_nothing_is_not_judged() {
    let mut bench = Bench::new();
    let order_id = bench.enters(manual("0.40", 10), Book::Paper).order_id;
    for (qty, price) in [(10, "0.40"), (9, "0.40"), (10, "0.39"), (9, "0.39")] {
        assert_eq!(change(&mut bench, order_id, qty, limit(price)), None);
    }

    // Neither does a higher price for what it has bought.
    let mut asked = manual("0.40", 10);
    let Asked::Manual { ticket, .. } = &mut asked else {
        panic!("{asked:?}");
    };
    ticket.target = Some(Target {
        pct: pct("0.25"),
        source: TargetSource::Manual,
    });
    let order_id = bench.enters(asked, Book::Paper).order_id;
    let step = bench.fills(order_id, 10, "0.40");
    let mut created = step
        .records
        .iter()
        .filter_map(|record| match &record.event {
            Event::OrderCreated(created) => Some(created),
            _ => None,
        });
    let sell = created.next().unwrap();
    assert_eq!(sell.terms.price, limit("0.50"));
    let dearer = change(&mut bench, sell.order_id, 10, limit("0.60"));
    assert_eq!(dearer, None);
}

/// The terms in force say whether it goes up, and not those that were approved first.
#[test]
fn t_rsk_004_a_lowered_entry_is_judged_again_when_it_goes_up() {
    for (qty, price, (more, dearer), total) in [
        (8, "0.40", (9, "0.40"), "360"),
        (10, "0.38", (10, "0.39"), "400"),
    ] {
        let mut bench = Bench::new();
        let order_id = bench.enters(manual("0.40", 10), Book::Paper).order_id;
        let lower = What::Change {
            order_id,
            qty: count(qty),
            price: limit(price),
        };
        let record = bench.step(0, lower).records[0].event_id;
        bench.step(0, What::Release(record));
        let report = bench.works_with(order_id, qty, limit(price));
        bench.step(0, report);
        assert_eq!(bench.state(order_id), OrderState::Acked);
        let judged = change(&mut bench, order_id, more, limit(dearer)).unwrap();
        assert_eq!(judged.unwrap().reservation, usd(total));
    }
}

/// 30 §5: each by itself. The account refuses it, for nobody can approve it.
#[test]
fn t_rsk_004_nothing_raises_an_automated_entry() {
    let mut bench = Bench::new();
    let created = bench.enters(automated(SPY, "0.10"), Book::Paper);
    let order_id = created.order_id;
    assert_eq!(created.terms.qty.get(), 5);
    for (qty, price) in [(6, "0.10"), (5, "0.11"), (6, "0.09"), (4, "0.11")] {
        assert_eq!(change(&mut bench, order_id, qty, limit(price)), None);
        let asked = What::Change {
            order_id,
            qty: count(qty),
            price: limit(price),
        };
        let step = bench.step(0, asked);
        let Some(crate::account::Refusal::Because(reason)) = step.refused else {
            panic!("{step:?}");
        };
        assert_eq!(reason.code, ReasonCode::IntentTermsChanged);
        assert!(step.records.is_empty() && step.commands.is_empty());
        assert_eq!(bench.reserved(0), usd("50"));
    }
}

/// A contract can have filled at any limit that the order has had, before the account hears of it.
/// So the new total counts each at the highest of them, and what is held covers it.
#[test]
fn t_rsk_005_more_at_a_lower_limit_is_judged_at_the_highest_that_it_had() {
    let mut bench = Bench::new();
    bench.hears(PAPER, "5000", "900");
    let order_id = bench.enters(manual("0.40", 10), Book::Paper).order_id;
    let refused = change(&mut bench, order_id, 23, limit("0.30")).unwrap();
    let reason = refused.unwrap_err();
    assert_eq!(words(&reason.evidence), "buying_power 900, needed 920");

    for (qty, price, held) in [(20, "0.30", "800"), (22, "0.20", "880")] {
        let step = bench.raises(order_id, qty, limit(price)).unwrap();
        bench.step(0, What::Release(step.records[0].event_id));
        assert_eq!(bench.reserved(0), usd(held));
        let report = bench.works_with(order_id, qty, limit(price));
        bench.step(0, report);
        assert_eq!(bench.state(order_id), OrderState::Acked);
        assert_eq!(bench.reserved(0), usd(held));
    }
    // One of the first ten had filled for 40 dollars. The others can still fill.
    bench.fills(order_id, 1, "0.40");
    assert_eq!(bench.reserved(0), usd("840"));
}

/// Nobody knows which of two changes comes into force, or both terms of which one. So the larger
/// quantity counts at the higher limit.
#[test]
fn t_rsk_005_a_raise_beside_an_open_one_is_judged_for_the_larger_total() {
    let mut bench = Bench::new();
    bench.hears(PAPER, "10000", "10000");
    let order_id = bench.enters(manual("0.40", 10), Book::Paper).order_id;
    let step = bench.raises(order_id, 20, limit("0.45")).unwrap();
    bench.step(0, What::Release(step.records[0].event_id));
    assert_eq!(bench.state(order_id), OrderState::ReplacePending);
    for (qty, price, total) in [
        (15, "0.42", "900"),
        (25, "0.42", "1125"),
        (15, "0.50", "1000"),
        (25, "0.50", "1250"),
    ] {
        let judged = change(&mut bench, order_id, qty, limit(price)).unwrap();
        let judged = judged.unwrap();
        assert_eq!((judged.qty, judged.limit), (count(qty), px(price)));
        assert_eq!(judged.reservation, usd(total));
    }
    let refused = change(&mut bench, order_id, 15, limit("1.01")).unwrap();
    let reason = refused.unwrap_err();
    assert_eq!(reason.code, ReasonCode::PositionCostExceeded);
    assert_eq!(words(&reason.evidence), "allowed 2000, cost 2020");
    bench.settings.risk_max_qty_per_contract = 19;
    let refused = change(&mut bench, order_id, 15, limit("0.42")).unwrap();
    assert_eq!(refused.unwrap_err().code, ReasonCode::RiskMaxQty);
}

/// A raise is as good as a new entry, and none goes out while nobody knows what became of an
/// order on the contract: of this one, or of another.
#[test]
fn t_rsk_005_no_raise_while_an_order_on_the_contract_is_unknown() {
    let mut bench = Bench::new();
    bench.ack_timeout = Duration::from_secs(3);
    let known = bench.enters(manual("0.40", 10), Book::Paper).order_id;
    let elsewhere = of("SPY:SPY:20261112:591:C", manual("0.40", 10));
    let elsewhere = bench.enters(elsewhere, Book::Paper).order_id;
    let (lost, record) = bench.creates(manual("0.40", 1), Book::Paper);
    bench.step(0, What::Release(record));
    bench.waits(Duration::from_secs(3));
    bench.step(0, What::Tick);
    assert!(matches!(bench.state(lost), OrderState::Unknown(_)));
    let before = bench.reserved(0);
    for order_id in [lost, known] {
        let step = bench.raises(order_id, 11, limit("0.40")).unwrap();
        let Some(crate::account::Refusal::Because(reason)) = &step.refused else {
            panic!("{step:?}");
        };
        assert_eq!(reason.code, ReasonCode::OrderUnknown);
        assert!(reason.fits_schema());
        assert!(step.records.is_empty() && step.commands.is_empty());
        assert_eq!(bench.reserved(0), before);
    }
    let step = bench.raises(elsewhere, 11, limit("0.40")).unwrap();
    assert_eq!(step.refused, None);
}

/// The account that has the order gets the raise, and each account keeps its place.
#[test]
fn t_rsk_005_a_raise_goes_to_the_account_of_its_order() {
    let mut bench = Bench::with_dry_run();
    bench.seats.push(bench.seat(OTHER));
    bench.hears(OTHER, "5000", "5000");
    let places = [PAPER, DRY, OTHER];
    for (at, (account, book)) in [
        (PAPER, Book::Paper),
        (PAPER, Book::Dry),
        (OTHER, Book::Paper),
    ]
    .into_iter()
    .enumerate()
    {
        let asked = on(account, manual("0.40", 1));
        let order_id = bench.enters(asked, book).order_id;
        let before: Vec<_> = (0..3).map(|at| bench.reserved(at)).collect();
        let step = bench.raises(order_id, 2, limit("0.40")).unwrap();
        assert_eq!(step.refused, None);
        for other in 0..3 {
            let expected = if other == at {
                usd("80")
            } else {
                before[other]
            };
            assert_eq!(bench.reserved(other), expected, "{account} {book}");
            let named = bench.seats[other].account.named();
            assert_eq!(named.full_text(), places[other]);
        }
    }
}

/// By the capital of the account that Dry Run stands for, and with the sums of its own book.
#[test]
fn t_rsk_004_a_change_is_judged_in_its_own_book() {
    let mut bench = Bench::with_dry_run();
    bench.hears(PAPER, "5000", "900");
    bench.enters(manual("0.45", 10), Book::Paper);
    let order_id = bench.enters(manual("0.40", 10), Book::Dry).order_id;
    let approved = change(&mut bench, order_id, 20, limit("0.45")).unwrap();
    assert_eq!(approved.unwrap().reservation, usd("900"));
    // While a setting takes effect, nothing gets more.
    bench.held = Some(VenueId::Sim);
    let refused = change(&mut bench, order_id, 11, limit("0.40")).unwrap();
    assert_eq!(refused.unwrap_err().code, ReasonCode::VenueNotReady);
}
