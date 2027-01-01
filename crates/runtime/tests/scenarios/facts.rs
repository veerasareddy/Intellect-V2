//! What a past record keeps (M1-106): scenario 87, `TRADE_FACTS_KEPT`, and T-STU-037. The pages
//! read the tables that the journal keeps, as here; a page shows "—" where they have nothing.
use crate::harness::{Buy, CALL, Harness, px};
use crate::market::{SCANNER, STRATEGY, nothing};
use adapters::sim::{Act, Call, Fault};
use api::read::summary::Ended;
use api::read::trades::Around;
use api::types::trading::ContractQuote;
use intellect_core::calendar::{ClockTime, ZoneName};
use intellect_core::contract::ContractId;
use intellect_core::definition::DefinitionVersion;
use intellect_core::enums::{Environment, FeedQuality, Side};
use intellect_core::event::{BrokerFact, Event};
use intellect_core::fees::Fill;
use intellect_core::id::TradeId;
use intellect_core::num::{CurrencyCode, Money, Multiplier, Px, Qty};
use intellect_core::reason::{EvidenceValue, ReasonCode};
use intellect_core::signal_types::{ScannerRef, StrategyRef};
use intellect_core::time::TsNs;
use intellect_core::trading_types::{CancelCause, OrderState, RejectClass, TimeInForce, VenueText};
use serde_json::{Value, to_value};
use std::time::Duration;

/// 10 contracts at 4.00, with a target 25 % above that, at 5.00.
const TEN: Buy = Buy {
    of: CALL,
    qty: 10,
    limit: "4.00",
    target: Some(25),
};
/// What the venue writes beside its code: markup, and the number of an account.
const WORDS: &str =
    "<b>Account U7654321</b> may not trade <i>this</i> option. <a href=\"x\">Why</a>";

/// The VIX at the entry of this trade, as the pages read it.
fn vix_read(run: &mut Harness, trade_id: TradeId) -> Option<Px> {
    run.reads(|it| it.trade(&trade_id).unwrap().unwrap().vix_at_entry)
}

/// Scenario 87, the VIX: one entry is decided while its feed is live, the next one while it is
/// stale. The first trade keeps the value of that moment and the second none, also after a restart.
#[test]
fn scenario_87_a_trade_keeps_the_vix_of_its_entry_or_none() {
    let mut run = Harness::with_room_for_many(87);
    let trades = [FeedQuality::Live, FeedQuality::Stale].map(|feed| {
        run.vix = Some(("18.25", feed));
        let order_id = run.propose("1.20", "1.20").order_id.unwrap();
        // So that the next entry has the room of this one.
        run.cancel(order_id, CancelCause::Owner);
        run.settle();
        run.trade_of(order_id)
    });
    let planned = trades.map(|trade_id| {
        let planned = run.records.iter().find_map(|it| match &it.event {
            Event::TradePlanned(it) if it.trade_id == trade_id => Some(it.vix_at_entry),
            _ => None,
        });
        planned.unwrap()
    });
    let kept = [Some(px("18.25")), None];
    assert_eq!(planned, kept);
    assert_eq!(trades.map(|it| vix_read(&mut run, it)), kept);
    run.restart();
    assert_eq!(trades.map(|it| vix_read(&mut run, it)), kept);
}

/// Scenario 87, a rejected order: it keeps the code and the venue's own words as they came, markup
/// included, which a page shows as text. The alert has the registered text and not the words, and
/// a record in the log shows no word of them.
#[test]
fn scenario_87_a_rejected_order_keeps_its_code_and_the_words_of_the_venue() {
    let mut run = Harness::new(87);
    run.writes(WORDS);
    let (class, code) = (RejectClass::Permanent, "NO_TRADING_PERMISSION");
    run.fault(Call::Place, Fault::Refused { class, code });
    let order_id = run.tries(&Buy { qty: 1, ..TEN }).unwrap();
    assert!(matches!(run.state(order_id), Some(OrderState::Rejected(_))));
    let rejected = run.records.iter().find_map(|it| match &it.event {
        Event::OrderRejected(it) => Some(it.clone()),
        _ => None,
    });
    let rejected = rejected.unwrap();
    assert_eq!(rejected.order_id, order_id);
    assert_eq!(rejected.reason.code, ReasonCode::VenueRejected);
    let venue_code = rejected.reason.evidence.get("venue_code");
    assert_eq!(venue_code, Some(&EvidenceValue::Text(code.to_owned())));
    let words = Some(VenueText(WORDS.to_owned()));
    assert_eq!(rejected.venue_text, words);
    let row = run.reads(|it| it.order(&order_id).unwrap().unwrap().reject.unwrap());
    assert_eq!(row.venue_text, words);
    let alerts = run.alerts();
    let refused = alerts.iter().find(|it| it.text.contains("did not accept"));
    let text = &refused.unwrap().text;
    assert!(text.contains(&format!("(code {code})")), "{text}");
    for word in ["7654321", "<b>", "Account"] {
        assert!(!text.contains(word), "{text}");
        assert!(!format!("{rejected:?}").contains(word));
    }
}

/// What the pages are told of the times. The curve shows only those of its points.
struct Pages;

impl Around for Pages {
    fn now(&self) -> TsNs {
        TsNs(0)
    }
    fn environment(&self) -> Environment {
        Environment::Paper
    }
    fn quote(&self, _: &ContractId) -> ContractQuote {
        ContractQuote {
            bid: None,
            ask: None,
            age_ms: None,
        }
    }
    fn multiplier(&self, _: &ContractId) -> Option<Multiplier> {
        None
    }
    fn time(&self, at: TsNs) -> String {
        at.0.to_string()
    }
    fn time_with_ms(&self, at: TsNs) -> String {
        at.0.to_string()
    }
    fn zone(&self) -> ZoneName {
        "America/New_York".parse().unwrap()
    }
    fn clock(&self, _: &ZoneName, _: TsNs) -> Option<ClockTime> {
        None
    }
    fn tick(&self, _: &ContractId, _: Px) -> Option<Px> {
        None
    }
}

/// The points of the trade-results curve of `portfolio.growth`, each with its running total.
fn curve(run: &mut Harness) -> Vec<Value> {
    let growth = run.reads(|it| Ended::of_all(it).unwrap().growth(&Pages));
    let mut growth = to_value(growth).unwrap();
    match growth["curves"].as_array_mut().unwrap().pop() {
        None => Vec::new(),
        Some(curve) => curve["points"].as_array().cloned().unwrap(),
    }
}

/// The running sum of the net result of each final receipt, in the order of the trades, each by
/// its newest revision.
fn running_sum(run: &Harness) -> Vec<String> {
    let mut newest: Vec<(TradeId, i128)> = Vec::new();
    for receipt in run.receipts() {
        if receipt.status.to_string() == "PROVISIONAL" {
            continue;
        }
        let net = receipt.figures.net.micros();
        match newest.iter_mut().find(|(id, _)| *id == receipt.trade_id) {
            Some((_, kept)) => *kept = net,
            None => newest.push((receipt.trade_id, net)),
        }
    }
    let mut total = 0;
    let totals = newest.into_iter().map(|(_, net)| {
        total += net;
        Money::from_micros(total, CurrencyCode::Usd).amount_text()
    });
    totals.collect()
}

fn totals(run: &mut Harness) -> Vec<String> {
    let points = curve(run).into_iter();
    points
        .map(|it| it["total"].as_str().unwrap().to_owned())
        .collect()
}

/// One trade of ten from its entry to its target, which fills at this price.
fn trades_to_the_target(run: &mut Harness, price: &str) {
    let entry = run.buy(&TEN);
    run.fill(entry, 10, "4.00");
    run.settle();
    run.fill(run.newest(Side::Sell), 10, price);
    run.settle();
    assert_eq!(run.held_at_broker(), Some(0));
}

/// Scenario 87, the curve: it has no point before the first trade, each point is the running sum of
/// the final results, a deposit and a withdrawal do not move it, and a revised receipt does.
#[test]
fn scenario_87_the_curve_is_the_running_sum_of_the_final_results() {
    let mut run = Harness::new(871);
    assert_eq!(curve(&mut run), Vec::<Value>::new());
    trades_to_the_target(&mut run, "5.00");
    trades_to_the_target(&mut run, "4.50");
    let before = totals(&mut run);
    assert_eq!(before.len(), 2);
    assert_eq!(before, running_sum(&run));
    for dollars in [1_500_000, 500_000] {
        run.has_money(dollars);
        assert_eq!(totals(&mut run), before);
    }
    // The venue corrects the price of the last sell.
    let sold = run.records.iter().rev().find_map(|it| match &it.event {
        Event::ExecutionConfirmed(it) => match &it.fact {
            BrokerFact::Fill { execution, .. } => Some(execution.key.clone()),
            _ => None,
        },
        _ => None,
    });
    let fill = Fill {
        qty: Qty::new(10),
        px: px("4.60"),
    };
    run.happens(Act::ExecutionCorrected {
        key: sold.unwrap(),
        fill,
    });
    run.settle();
    let after = totals(&mut run);
    assert_eq!(after, running_sum(&run));
    assert_eq!(after[0], before[0]);
    assert_ne!(after[1], before[1]);
}

/// Scenario 87, the end of a session: every order of the run is a day order, and an entry that has
/// not filled by then ends EXPIRED by the venue's word. Nothing of the run works after that, also
/// not for the engine that takes over.
#[test]
fn scenario_87_an_unfilled_entry_expires_with_its_session() {
    let mut run = Harness::new(872);
    let entry = run.buy(&Buy { qty: 1, ..TEN });
    let resting = run.buy(&Buy {
        qty: 1,
        limit: "3.00",
        ..TEN
    });
    run.fill(entry, 1, "4.00");
    run.settle();
    run.wait(Duration::from_secs(4 * 3_600 + 60));
    assert_eq!(run.state(resting), Some(OrderState::Expired));
    let expired = run.records.iter().filter_map(|it| match &it.event {
        Event::OrderExpired(it) => Some(it.order_id),
        _ => None,
    });
    assert!(expired.collect::<Vec<_>>().contains(&resting));
    let terms = run.records.iter().filter_map(|it| match &it.event {
        Event::OrderCreated(it) => Some(it.terms.time_in_force),
        _ => None,
    });
    let terms: Vec<_> = terms.collect();
    assert!(terms.len() > 2);
    assert!(terms.iter().all(|it| *it == TimeInForce::Day), "{terms:?}");
    let sent = run.got().len();
    run.restart();
    run.settle();
    assert_eq!(run.resting(Side::Buy), []);
    assert_eq!(run.resting(Side::Sell), []);
    let again = run.got().into_iter().skip(sent);
    assert!(!again.into_iter().any(|(kind, _)| kind == "place"));
}

/// T-STU-037: a trade that has ended still names the scanner and the strategy that it was entered
/// by, in the versions of then and under the version of the settings of its receipt, after both
/// are archived and after a restart.
#[test]
fn t_stu_037_a_past_trade_names_what_it_used_after_their_archive_and_a_restart() {
    let mut run = Harness::with_the_day_shield(37);
    trades_to_the_target(&mut run, "5.00");
    assert_eq!(run.statuses(), ["PROVISIONAL", "FINAL"]);
    let receipt = run.receipts().pop().unwrap().clone();
    let used = |run: &mut Harness| {
        run.reads(|it| {
            let row = it.trade(&receipt.trade_id).unwrap().unwrap();
            (row.scanner, row.strategy, row.config_version)
        })
    };
    let strategy = StrategyRef {
        id: STRATEGY.parse().unwrap(),
        version: DefinitionVersion::FIRST,
    };
    let scanner = ScannerRef {
        id: SCANNER.parse().unwrap(),
        version: DefinitionVersion::FIRST,
    };
    let then = (Some(scanner), Some(strategy.clone()), 1);
    assert_eq!(used(&mut run), then);
    run.archives();
    run.runs(nothing());
    assert_eq!(used(&mut run), then);
    run.restart();
    assert_eq!(used(&mut run), then);
    assert_eq!(
        (receipt.strategy, receipt.config_version),
        (Some(strategy), 1)
    );
}
