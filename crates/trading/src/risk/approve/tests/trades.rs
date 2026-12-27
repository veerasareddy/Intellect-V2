//! How many trades of one strategy are open at once (30 §4, "Open trades of a strategy"; scenario
//! 117).

use super::*;
use crate::account::{LimitAt, Policy};
use intellect_core::definition::DefinitionVersion;
use intellect_core::signal_types::StrategyRef;
use intellect_core::trading_types::{ReportedStatus, UnknownCause};

const LIVE: &str = "ibkr:live:U1234567";
const ROW: &str = "strategy_trades";

/// Two paper accounts, a live one, and Dry Run for the first. Only the limit of a strategy refuses
/// anything here.
fn wide() -> Bench {
    let mut bench = Bench::new();
    let settings = &mut bench.settings;
    settings.risk_max_open_positions = u32::MAX;
    settings.risk_max_qty_per_contract = u32::MAX;
    settings.risk_max_orders_per_second = u32::MAX;
    // One contract at 1.00 for each trade.
    settings.risk_size_on_full_premium = true;
    settings.risk_per_trade_risk_pct = pct("0.01");
    for account in [OTHER, LIVE] {
        bench.seats.push(bench.seat(account));
    }
    for account in [PAPER, OTHER, LIVE] {
        bench.hears(account, "1000000", "1000000");
    }
    bench.with_the_simulator();
    bench
}

/// An entry of a strategy that may have so many trades.
fn of(strategy: &str, version: u32, max_concurrent: u32) -> Asked {
    let mut own = Automated {
        max_concurrent,
        ..of_a_strategy(SPY, "1.00")
    };
    own.proposal.strategy = StrategyRef {
        id: strategy.parse().unwrap(),
        version: DefinitionVersion::new(version).unwrap(),
    };
    Asked::Strategy(own)
}

fn own(max_concurrent: u32) -> Asked {
    of("spy_oss_2m", 1, max_concurrent)
}

/// How many trades the row counts beside this entry, with a limit that refuses none.
fn counted(bench: &mut Bench, asked: Asked, book: Book) -> i64 {
    let judged = bench.judge(asked, book);
    // Without a plan no strategy uses real money, whatever this row says.
    let is_live = book == Book::Live;
    assert_ne!(judged.approval.is_some(), is_live, "{judged:?}");
    let check = judged.checks.iter().find(|it| it.name == ROW).unwrap();
    assert_eq!(check.refusal, None);
    let EvidenceValue::Integer(together) = check.values[ROW] else {
        panic!("{check:?}");
    };
    together - 1
}

fn others(bench: &mut Bench) -> i64 {
    counted(bench, own(10), Book::Paper)
}

/// One below the limit, at it and above it.
#[test]
fn t_rsk_005_a_strategy_opens_no_more_trades_than_it_may() {
    let mut bench = wide();
    for open in 0..4 {
        for limit in 1..=4 {
            let judged = bench.judge(own(limit), Book::Paper);
            let is_kept = open < limit;
            assert_eq!(judged.approval.is_some(), is_kept, "{open} of {limit}");
            let names: Vec<_> = judged.checks.iter().map(|it| it.name).collect();
            assert_eq!(names.iter().filter(|it| **it == ROW).count(), 1);
            if !is_kept {
                let reason = refusal(&judged);
                assert!(reason.fits_schema(), "{reason:?}");
                assert_eq!(reason.code, ReasonCode::StrategyTradesFull);
                let expected = format!("limit {limit}, open {open}, strategy spy_oss_2m");
                assert_eq!(words(&reason.evidence), expected);
            }
        }
        bench.enters(own(10), Book::Paper);
    }
}

#[test]
fn t_rsk_005_an_entry_counts_from_its_approval_until_it_can_fill_no_more() {
    let mut bench = wide();
    bench.ack_timeout = Duration::from_secs(3);
    // Two signals come at once, with room for one.
    let (order_id, record) = bench.creates(own(1), Book::Paper);
    let refused = bench.refuses(own(1), Book::Paper);
    assert_eq!(refused.code, ReasonCode::StrategyTradesFull);
    let at = bench.seat_of(order_id);
    bench.step(at, What::Release(record));
    assert_eq!(bench.state(order_id), OrderState::Submitting);
    assert_eq!(others(&mut bench), 1);
    bench.waits(bench.ack_timeout);
    bench.step(at, What::Tick);
    let unknown = OrderState::Unknown(UnknownCause::SubmitUnanswered);
    assert_eq!(bench.state(order_id), unknown);
    assert_eq!(others(&mut bench), 1);
    bench.is_said(order_id, ReportedStatus::Working, 0);
    assert_eq!(others(&mut bench), 1);
    bench.is_said(order_id, ReportedStatus::Cancelled, 0);
    assert_eq!(others(&mut bench), 0);
}

#[test]
fn t_rsk_005_a_trade_counts_until_it_holds_nothing_and_not_until_its_fees_are_known() {
    let mut bench = wide();
    let entry = bench.enters(own(1), Book::Paper).order_id;
    let step = bench.fills(entry, 1, "1.00");
    let (sell, record) = created_in(&step).unwrap();
    bench.sends(sell, record);
    // It counts once, with what it holds and with what it sells.
    assert_eq!(others(&mut bench), 1);
    bench.fills(sell, 1, "1.25");
    assert_eq!(bench.state(sell), OrderState::Filled);
    let at = bench.seat_of(sell);
    // No fee was reported yet, so the trade has no receipt.
    let is_closed = |it: &Record| matches!(it.event, Event::ReceiptIssued(_));
    let step = bench.step(at, What::Tick);
    assert!(!step.records.iter().any(is_closed));
    assert_eq!(others(&mut bench), 0);
}

#[test]
fn t_rsk_005_a_strategy_counts_over_its_versions_and_accounts_in_one_book() {
    let mut bench = wide();
    bench.enters(of("spy_oss_2m", 1, 10), Book::Paper);
    bench.enters(on(OTHER, of("spy_oss_2m", 2, 10)), Book::Paper);
    for account in [PAPER, OTHER] {
        for version in [1, 2, 3] {
            let asked = on(account, of("spy_oss_2m", version, 10));
            assert_eq!(counted(&mut bench, asked, Book::Paper), 2, "{account}");
        }
    }
    // Neither do these count for it, nor it for them.
    assert_eq!(counted(&mut bench, of("spy_oss_5m", 1, 10), Book::Paper), 0);
    let live = on(LIVE, own(10));
    assert_eq!(counted(&mut bench, live, Book::Live), 0);
    assert_eq!(counted(&mut bench, own(10), Book::Dry), 0);
    bench.enters(of("spy_oss_5m", 1, 10), Book::Paper);
    bench.enters(own(10), Book::Dry);
    bench.buys(manual("1.00", 1), Book::Paper);
    assert_eq!(others(&mut bench), 2);
    // The accounts know it again after a restart.
    bench.restarts();
    for account in [PAPER, OTHER, LIVE] {
        bench.hears(account, "1000000", "1000000");
    }
    let reason = refusal(&bench.judge(own(2), Book::Paper));
    assert_eq!(reason.code, ReasonCode::StrategyTradesFull);
    assert_eq!(others(&mut bench), 2);
}

#[test]
fn t_rsk_005_the_order_of_the_owner_is_not_judged_by_the_limit_of_a_strategy() {
    let mut bench = wide();
    bench.enters(own(1), Book::Paper);
    let judged = bench.judge(manual("1.00", 1), Book::Paper);
    assert!(judged.approval.is_some());
    assert!(judged.checks.iter().all(|it| it.name != ROW));
}

/// The value in force counts. A lower one closes and cancels nothing.
#[test]
fn t_rsk_005_a_lower_limit_only_stops_new_trades() {
    let mut bench = wide();
    let first = bench.enters(own(2), Book::Paper).order_id;
    let second = bench.enters(own(2), Book::Paper).order_id;
    for open in [first, second] {
        let reason = bench.refuses(own(1), Book::Paper);
        assert_eq!(reason.code, ReasonCode::StrategyTradesFull);
        assert_eq!(bench.state(open), OrderState::Acked);
        bench.is_said(open, ReportedStatus::Cancelled, 0);
    }
    assert!(bench.judge(own(1), Book::Paper).approval.is_some());
}

/// What the owner orders about a trade is no new one, also when the strategy has all that it may.
#[test]
fn t_rsk_005_an_exit_a_takeover_and_a_hand_back_are_no_new_trade() {
    let mut bench = wide();
    let entry = bench.enters(own(1), Book::Paper).order_id;
    let step = bench.fills(entry, 1, "1.00");
    let (mut sell, record) = created_in(&step).unwrap();
    bench.sends(sell, record);
    let (at, trade_id) = (bench.seat_of(entry), bench.order(entry).trade_id);
    let manages = |policy| What::Policy { trade_id, policy };
    let at_a_limit = LimitAt::Price(px("1.10"));
    let orders = [
        manages(Policy::UserManaged { with_target: false }),
        manages(Policy::SystemManaged),
        What::LimitExit {
            trade_id,
            at: at_a_limit,
        },
        What::Flatten {
            trade_id,
            is_confirmed: false,
        },
    ];
    for what in orders {
        let name = format!("{what:?}");
        let step = bench.step(at, what);
        assert_eq!(step.refused, None, "{name}");
        assert_eq!(others(&mut bench), 1, "{name}");
        // The sell before it is dead, so the next one can go.
        let next = created_in(&step);
        let step = bench.is_said(sell, ReportedStatus::Cancelled, 0);
        assert_eq!(others(&mut bench), 1, "{name}");
        if let Some((order_id, record)) = next.or_else(|| created_in(&step)) {
            bench.sends(order_id, record);
            sell = order_id;
        }
        let refused = bench.refuses(own(1), Book::Paper);
        assert_eq!(refused.code, ReasonCode::StrategyTradesFull, "{name}");
    }
    bench.fills(sell, 1, "1.05");
    assert_eq!(others(&mut bench), 0);
}

/// A fill comes after the trade has closed, and its order works again. The new trade goes on for
/// the old one, and together they are one.
#[test]
fn t_rsk_005_a_trade_and_its_continuation_count_once() {
    let mut bench = wide();
    bench.settings.risk_per_trade_risk_pct = pct("0.03");
    let created = bench.enters(own(10), Book::Paper);
    let entry = created.order_id;
    assert_eq!(created.terms.qty.get(), 3);
    bench.is_said(entry, ReportedStatus::Cancelled, 0);
    assert_eq!(others(&mut bench), 0);
    bench.fills(entry, 1, "1.00");
    // The one holds the contract, and the entry of the other can still fill.
    let at_risk = bench.at_risk(bench.seat_of(entry));
    let ([held], [waits]) = (&at_risk.open[..], &at_risk.entries[..]) else {
        panic!("{at_risk:?}");
    };
    assert_ne!(held.trade_id, waits.trade_id);
    assert_eq!(others(&mut bench), 1);
}
