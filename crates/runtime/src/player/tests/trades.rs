//! The first automated trade: a played day from the signal to the receipt (M1-44).
//!
//! The sample day and its strategy are as they are shipped. No test here changes a rule, a limit or
//! a setting so that something happens.

mod commanded;
mod corrected;
mod hung;
mod logged;
mod manual;
pub(crate) mod short;
mod shown;

use super::*;
use crate::engine::tests::{alerts_are_written, hold_the_alerts, loaded_as};
use crate::market_loop::Drive;
use crate::market_loop::tests::time_of;
use crate::run_modes::RunResult;
use api::types::market::PlayedWith;
use intellect_core::event::{BrokerFact, Event, ReceiptIssued, Record};
use intellect_core::num::{CurrencyCode, Money};
use intellect_core::reason::EvidenceValue;
use intellect_core::signal_types::{Decision, Gate, Judged, Outcome};
use intellect_core::trading_types::{EntryKind, ReceiptReturn};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

const SECOND: i64 = 1_000_000_000;
/// 10 March 2027, 00:00 in New York.
const MIDNIGHT: i64 = 1_804_654_800 * SECOND;
/// The days begin at 09:29:00. These are milliseconds from there on.
const BEGIN: i64 = MIDNIGHT + (9 * 60 + 29) * 60 * SECOND;
/// 11:56:00: both trades of the morning have their receipts.
pub(crate) const SETTLED: i64 = (2 * 60 + 27) * 60_000;
/// A minute and a half after the last message, when both feeds are lost.
const OVER: i64 = (6 * 60 + 33) * 60_000;

#[derive(Clone, Copy, PartialEq)]
enum How {
    /// The thread gets no time before all of it is due.
    AtOnce,
    /// It looks every so many milliseconds.
    InLaps(i64),
    Stepped,
}

struct Day {
    text: &'static str,
    capital: &'static str,
    runs: PlayedWith,
    how: How,
    until: i64,
    /// The commits of the journal take from nothing to 40 ms, never the same twice in a row.
    is_slow: bool,
}

const SAMPLE: Day = Day {
    text: SAMPLE_DAY,
    capital: "50000",
    runs: PlayedWith::Shipped,
    how: How::AtOnce,
    until: SETTLED,
    is_slow: false,
};

// A day takes long, so the tests share these, and only the first one goes to its end.
static NONE: LazyLock<Vec<Record>> = LazyLock::new(|| sample("25000", OVER));
static SECOND_ONE: LazyLock<Vec<Record>> = LazyLock::new(|| sample("38000", SETTLED));
pub(crate) static ONE: LazyLock<Vec<Record>> = LazyLock::new(|| sample("50000", SETTLED));
static SEVERAL: LazyLock<Vec<Record>> = LazyLock::new(|| sample("100000", SETTLED));

fn sample(capital: &'static str, until: i64) -> Vec<Record> {
    let temp = Temp::new(&format!("trades-{capital}"));
    let day = Day {
        capital,
        until,
        ..SAMPLE
    };
    played_on(&temp, &day)
}

fn loaded_with(temp: &Temp, day: &Day, clock: &Arc<VirtualClock>) -> Engine {
    let load = Load {
        start_capital: day.capital.parse().unwrap(),
        runs: day.runs,
        ..load()
    };
    loaded_as(load, day.text, temp, Arc::clone(clock) as Arc<dyn Clock>)
}

/// What a player that plays this session file through the shipped strategies leaves, with the records
/// up to that moment.
pub(crate) fn played_by_the_player(text: &'static str, until: i64) -> RunResult {
    let day = Day {
        text,
        until,
        ..SAMPLE
    };
    result_of(&Temp::new("trades-text"), &day)
}

/// The records of the run up to that moment.
fn played_on(temp: &Temp, day: &Day) -> Vec<Record> {
    result_of(temp, day).records
}

fn result_of(temp: &Temp, day: &Day) -> RunResult {
    let clock = clock();
    let engine = loaded_with(temp, day, &clock);
    let run = run_of(temp);
    let is_over = AtomicBool::new(false);
    thread::scope(|scope| {
        if day.is_slow {
            scope.spawn(|| slows_down(&run, &is_over));
        }
        goes_on(&engine, &clock, day.how, day.until);
        is_over.store(true, Ordering::SeqCst);
    });
    // Everything that was written, also what no commit had taken yet.
    stop_journal(&engine);
    let mut result = RunResult::read(&run).unwrap();
    result.records = until_then(result.records.into_iter(), day.until);
    engine.shutdown().unwrap();
    result
}

fn up_to(run: &DataDir, until: i64) -> Vec<Record> {
    let records = Reader::open(run).unwrap().records_after(0).unwrap();
    let records = records.into_iter().map(|(_, record)| record);
    until_then(records, until)
}

pub(crate) fn until_then(records: impl Iterator<Item = Record>, until: i64) -> Vec<Record> {
    let is_earlier = |record: &Record| record.ts_ns.0 <= BEGIN + until * 1_000_000;
    records.filter(is_earlier).collect()
}

fn goes_on(engine: &Engine, clock: &VirtualClock, how: How, until: i64) {
    let end = TsNs(BEGIN + until * 1_000_000);
    let lap = match how {
        How::Stepped => {
            return in_the_market(engine, move |market| {
                while time_of(market).0 < end.0 {
                    market.drive(Drive::Step);
                }
            });
        }
        How::AtOnce => until,
        How::InLaps(lap) => lap,
    };
    in_the_market(engine, |market| market.drive(Drive::Play));
    let (now, mono) = (clock.ts_ns().0, clock.mono_ns().0);
    for ms in (0..=until / lap).map(|laps| laps * lap).chain([until]) {
        let gone = ms * 1_000_000;
        clock.set(TsNs(now + gone), MonoNs(mono + gone));
        in_the_market(engine, |_| ());
    }
}

/// Holds the database again and again. A commit that waits looks only every 100 ms and gives up after
/// 5 s, and after `journal.hang_limit_ms` it counts as hung. So four times in each second it finds a
/// gap that is longer than that look.
fn slows_down(run: &DataDir, is_over: &AtomicBool) {
    let mut any = 88_172_645_463_325_252_u64;
    for round in 1_u64.. {
        if is_over.load(Ordering::SeqCst) {
            return;
        }
        any ^= any << 13;
        any ^= any >> 7;
        any ^= any << 17;
        let held = hold(run);
        thread::sleep(Duration::from_millis(any % 41));
        drop(held);
        let gap = if round.is_multiple_of(10) {
            Duration::from_millis(150)
        } else {
            Duration::from_millis(any % 3)
        };
        thread::sleep(gap);
    }
}

fn time(of: TsNs) -> String {
    let ms = (of.0 - MIDNIGHT) / 1_000_000;
    let (second, ms) = (ms / 1_000, ms % 1_000);
    let (hour, minute) = (second / 3_600, second / 60 % 60);
    format!("{hour:02}:{minute:02}:{:02}.{ms:03}", second % 60)
}

fn decisions(records: &[Record]) -> Vec<(TsNs, &Decision)> {
    let all = records.iter().filter_map(|record| match &record.event {
        Event::DecisionRecorded(decision) => Some((record.ts_ns, decision)),
        _ => None,
    });
    all.collect()
}

/// Each Decision with its moment, its contract, how it ended and at which gate.
fn table(records: &[Record]) -> Vec<String> {
    let all = decisions(records).into_iter().map(|(at, decision)| {
        let Judged::Signal { contract, .. } = &decision.judged else {
            panic!("not of a signal: {decision:?}");
        };
        let contract = contract.as_ref().map(ToString::to_string);
        let contract = contract.as_ref().and_then(|it| it.rsplit_once("20270310:"));
        let contract = contract.map_or("no strike", |(_, strike)| strike);
        let how = match &decision.outcome {
            Outcome::Approved => "APPROVED".to_owned(),
            Outcome::NoTrade(why) => format!("NO_TRADE {}", why.code),
            Outcome::Suppressed(why) => format!("SUPPRESSED {}", why.code),
        };
        let gate = decision.gates.last().unwrap().gate;
        format!("{} {contract} {how} at {gate:?}", time(at))
    });
    all.collect()
}

fn dollars(of: Money) -> String {
    let micros = of.micros();
    format!("{}.{:06}", micros / 1_000_000, micros % 1_000_000)
}

/// Every record that is of a trade or of an order, in short and in its order.
pub(crate) fn story(records: &[Record]) -> Vec<String> {
    let all = records.iter().filter_map(|record| {
        let what = match &record.event {
            Event::OrderCreated(it) => format!(
                "OrderCreated {:?} {} {:?}, {} reserved",
                it.terms.side,
                it.terms.qty,
                it.terms.price,
                dollars(it.reservation)
            ),
            Event::OrderCancelRequested(it) => format!("OrderCancelRequested {:?}", it.cause),
            Event::ExecutionConfirmed(it) => match &it.fact {
                BrokerFact::Fill { execution, .. } => format!(
                    "ExecutionConfirmed {:?} {} at {}",
                    execution.side,
                    execution.qty.get(),
                    execution.px
                ),
                BrokerFact::Expiry { report, .. } => {
                    format!("ExecutionConfirmed of the expiry of {}", report.qty.get())
                }
                other => panic!("{other:?}"),
            },
            Event::LedgerEntryPosted(it) => match &it.kind {
                EntryKind::Fill(_) => "LedgerEntryPosted of the fill".to_owned(),
                EntryKind::Fee(_) => "LedgerEntryPosted of the fees".to_owned(),
                EntryKind::Settlement { .. } => "LedgerEntryPosted of the settlement".to_owned(),
                other => panic!("{other:?}"),
            },
            Event::CommissionReported(it) => {
                let exchange = it.0.exchange.map_or("no more".to_owned(), dollars);
                format!(
                    "CommissionReported {} and {exchange}",
                    dollars(it.0.commission)
                )
            }
            Event::TradeStateChanged(it) => format!("TradeStateChanged {}", it.state),
            Event::ShieldStateChanged(it) => format!("ShieldStateChanged {:?}", it.state),
            Event::ProtectionChanged(it) => format!(
                "ProtectionChanged {}, {} of {}",
                it.state, it.working_qty, it.required_qty
            ),
            Event::ReceiptIssued(it) => format!("ReceiptIssued {}", it.status),
            // The connection has its own tests.
            Event::VenueStateChanged(_) => return None,
            _ if matches!(record.stream, Stream::Config | Stream::Market) => return None,
            other => format!("{:?}", other.event_type()),
        };
        Some(format!("{} {what}", time(record.ts_ns)))
    });
    all.collect()
}

pub(crate) fn receipts(records: &[Record]) -> Vec<&ReceiptIssued> {
    let all = records.iter().filter_map(|record| match &record.event {
        Event::ReceiptIssued(receipt) => Some(receipt),
        _ => None,
    });
    all.collect()
}

pub(crate) fn usd(micros: i128) -> Money {
    Money::from_micros(micros, CurrencyCode::Usd)
}

/// The value of this name at this gate of the Decision.
fn value<'a>(decision: &'a Decision, gate: Gate, name: &str) -> &'a EvidenceValue {
    let mut gates = decision.gates.iter();
    let record = gates.find(|it| it.gate == gate).unwrap();
    record.values.get(name).unwrap()
}

/// The records of a trade that its target ends, without the Decisions of later signals.
struct Trade {
    entry: &'static str,
    /// When the entry fills and when the target does, up to the seconds.
    fills: [&'static str; 2],
    qty: u8,
    prices: [&'static str; 2],
    reserved: &'static str,
    /// Of the buy and of the sale.
    fees: [&'static str; 2],
}

impl Trade {
    fn story(&self) -> Vec<String> {
        let Self {
            entry,
            fills: [bought, sold],
            qty,
            prices: [buy, sell],
            reserved,
            fees: [fee, last_fee],
        } = self;
        let order = |side, price: &str, reserved: &str| {
            let micros = price.replace('.', "") + "0000";
            format!("OrderCreated {side} {qty} Limit(Px({micros})), {reserved} reserved")
        };
        let (at, after) = (
            |it: &str| format!("{it}.000"),
            |it: &str| format!("{it}.250"),
        );
        let rows = [
            (at(entry), "DecisionRecorded".to_owned()),
            (at(entry), "TradePlanned".to_owned()),
            (at(entry), order("Buy", buy, reserved)),
            (at(entry), "OrderSubmitted".to_owned()),
            (at(entry), "TradeStateChanged ENTRY_WORKING".to_owned()),
            (after(entry), "OrderAcked".to_owned()),
            (at(bought), format!("ExecutionConfirmed Buy {qty} at {buy}")),
            (at(bought), "LedgerEntryPosted of the fill".to_owned()),
            (at(bought), "AllocationChanged".to_owned()),
            (at(bought), "RiskReservationReleased".to_owned()),
            (at(bought), "TradeStateChanged OPEN".to_owned()),
            (at(bought), "ShieldStateChanged Armed".to_owned()),
            (at(bought), order("Sell", sell, "0.000000")),
            (
                at(bought),
                format!("ProtectionChanged OBLIGATED, 0 of {qty}"),
            ),
            (at(bought), format!("CommissionReported {fee}")),
            (at(bought), "LedgerEntryPosted of the fees".to_owned()),
            (at(bought), "OrderSubmitted".to_owned()),
            (at(bought), format!("ProtectionChanged PLACING, 0 of {qty}")),
            (after(bought), "OrderAcked".to_owned()),
            (
                after(bought),
                format!("ProtectionChanged COVERED, {qty} of {qty}"),
            ),
            (at(sold), format!("ExecutionConfirmed Sell {qty} at {sell}")),
            (at(sold), "LedgerEntryPosted of the fill".to_owned()),
            (at(sold), "AllocationChanged".to_owned()),
            (at(sold), "RiskReservationReleased".to_owned()),
            (at(sold), "ShieldStateChanged Armed".to_owned()),
            (at(sold), "ProtectionChanged NONE, 0 of 0".to_owned()),
            (at(sold), format!("CommissionReported {last_fee}")),
            (at(sold), "LedgerEntryPosted of the fees".to_owned()),
            (
                after(sold),
                "TradeStateChanged FLAT_PENDING_FINAL".to_owned(),
            ),
            (after(sold), "ReceiptIssued PROVISIONAL".to_owned()),
            (after(sold), "ReceiptIssued FINAL".to_owned()),
            (after(sold), "TradeStateChanged CLOSED_FINAL".to_owned()),
        ];
        rows.map(|(time, what)| format!("{time} {what}")).into()
    }
}

/// The same of the records, from the Decision of the trade on.
fn trade(records: &[Record]) -> Vec<String> {
    let story = story(records);
    let planned = story.iter().position(|row| row.ends_with("TradePlanned"));
    let (first, rest) = story[planned.unwrap() - 1..].split_first().unwrap();
    let rest = rest.iter().filter(|row| !row.ends_with("DecisionRecorded"));
    [first].into_iter().chain(rest).cloned().collect()
}

const NO_GO: [&str; 2] = [
    "10:22:00.000 6010:C SUPPRESSED VOG_NO_GO at Vog",
    "10:24:00.000 6015:C SUPPRESSED VOG_NO_GO at Vog",
];

/// The whole day. The first figures by hand: the option costs 4.70 a share, so one contract of a
/// hundred can lose 470.00. 1 % of 25,000 is 250.00, and 470.00 needs a capital of 47,000.
#[test]
fn scenario_76_t_fsm_224_a_capital_that_reaches_no_contract_makes_no_trade() {
    let records = &*NONE;
    let expected = [
        "11:44:00.000 6015:C NO_TRADE SIZE_BELOW_ONE_CONTRACT at Sizing",
        "11:46:00.000 6020:C NO_TRADE SIZE_BELOW_ONE_CONTRACT at Sizing",
        "11:50:00.000 6020:C SUPPRESSED VOG_NO_GO at Vog",
        "12:58:00.000 6000:P SUPPRESSED VOG_NO_GO at Vog",
        "13:02:00.000 5995:P SUPPRESSED VOG_NO_GO at Vog",
        "13:08:00.000 5990:P SUPPRESSED VOG_NO_GO at Vog",
        "13:18:00.000 5990:P SUPPRESSED VOG_NO_GO at Vog",
        "13:22:00.000 5990:P SUPPRESSED VOG_NO_GO at Vog",
        "13:34:00.000 5990:P SUPPRESSED VOG_NO_GO at Vog",
    ];
    assert_eq!(table(records), [&NO_GO[..], &expected].concat());
    // A Decision is all that is written: no trade and no order.
    assert!(
        story(records)
            .iter()
            .all(|row| row.ends_with("DecisionRecorded"))
    );
    let Outcome::NoTrade(why) = &decisions(records)[2].1.outcome else {
        panic!("{:?}", table(records));
    };
    let words = |text: &str| EvidenceValue::Text(text.to_owned());
    let expected = [
        ("budget", EvidenceValue::Money(usd(250_000_000))),
        ("decided_by", words("the risk settings")),
        ("loss_per_unit", EvidenceValue::Money(usd(470_000_000))),
        ("qty_plan", words("not judged")),
        ("qty_risk", EvidenceValue::Integer(0)),
        (
            "smallest_capital",
            EvidenceValue::Money(usd(47_000_000_000)),
        ),
    ];
    assert!(
        why.evidence
            .iter()
            .map(|(name, value)| (&**name, value.clone()))
            .eq(expected)
    );
}

/// Scenarios 1 and 11: the day with one contract. 1 % of 50,000 is 500.00, which 470.00 fits
/// into once. The contract is sold 1.20 a share higher: 120.00, less the fees of 1.6473 and 1.65059.
#[test]
fn scenario_1_and_11_the_day_shows_one_trade_from_its_signal_to_its_receipt() {
    let records = &*ONE;
    let expected = [
        "11:44:00.000 6015:C APPROVED at IntentValid",
        "11:46:00.000 no strike SUPPRESSED SIGNAL_COOLING at SignalCooling",
        "11:50:00.000 no strike SUPPRESSED SIGNAL_COOLING at SignalCooling",
    ];
    assert_eq!(table(records), [&NO_GO[..], &expected].concat());
    let expected = Trade {
        entry: "11:44:00",
        fills: ["11:45:57", "11:55:42"],
        qty: 1,
        prices: ["4.70", "5.90"],
        reserved: "470.000000",
        fees: ["1.000000 and 0.647300", "1.000000 and 0.650590"],
    };
    assert_eq!(trade(records), expected.story());
    let [first, last] = receipts(records)[..] else {
        panic!("not two");
    };
    assert_eq!(first.figures, last.figures);
    let it = &last.figures;
    assert_eq!((it.gross, it.fees), (usd(120_000_000), usd(3_297_890)));
    assert_eq!((it.net, it.fees_estimated), (usd(116_702_110), usd(0)));
    // From 11:45:57 to 11:55:42. 116.70211 of 470.00 are 24.83 %.
    assert_eq!(it.cycle_hold_s, 585);
    let ReceiptReturn::OnPremium { net_pct, .. } = it.returns else {
        panic!("{it:?}");
    };
    assert_eq!(net_pct, Some("0.2483".parse().unwrap()));
}

/// Each gate stands in the Decision of the trade, in the order of 12 §5 and with what it looked at.
#[test]
fn the_decision_of_a_trade_names_all_that_was_looked_at() {
    let decision = decisions(&ONE)[2].1;
    let gates: Vec<_> = decision.gates.iter().map(|it| it.gate).collect();
    let expected = [
        Gate::SessionWindow,
        Gate::SignalCooling,
        Gate::StrategyRules,
        Gate::StrikeSelection,
        Gate::Vog,
        Gate::PlanVersion,
        Gate::LiveApproval,
        Gate::Sizing,
        Gate::Bounds,
        Gate::RiskRails,
        Gate::PlanStep,
        Gate::Reservation,
        Gate::Mode,
        Gate::QuoteQualified,
        Gate::PriceBand,
        Gate::VenueReady,
        Gate::IntentValid,
    ];
    assert_eq!(gates, expected);
    let money = |dollars: i128| EvidenceValue::Money(usd(dollars * 1_000_000));
    let is = |gate, name, expected| assert_eq!(*value(decision, gate, name), expected, "{name}");
    is(Gate::Sizing, "risk_budget", money(500));
    is(Gate::Sizing, "loss_per_unit", money(470));
    is(Gate::Sizing, "qty_risk", EvidenceValue::Integer(1));
    is(Gate::Bounds, "position_cost", money(470));
    let words = |text: &str| EvidenceValue::Text(text.to_owned());
    is(Gate::PlanStep, "stage", words("no plan read"));
    is(Gate::VenueReady, "venue", words("sim"));
    // The gate of the strategy shows each of its conditions with its values (scenario 11).
    let vog = decision
        .gates
        .iter()
        .find(|it| it.gate == Gate::Vog)
        .unwrap();
    assert!(vog.conditions.len() >= 5, "{:?}", vog.conditions);
}

/// 1 % of 100,000 is 1,000.00 and buys two. Each costs 0.70 in commission, for one alone the least
/// is 1.00.
#[test]
fn a_larger_capital_buys_two_contracts_in_the_same_trade() {
    let records = &*SEVERAL;
    let expected = Trade {
        entry: "11:44:00",
        fills: ["11:45:57", "11:55:42"],
        qty: 2,
        prices: ["4.70", "5.90"],
        reserved: "940.000000",
        fees: ["1.400000 and 1.294600", "1.400000 and 1.301180"],
    };
    assert_eq!(trade(records), expected.story());
    assert_eq!(table(records), table(&ONE));
    let it = &receipts(records).last().unwrap().figures;
    assert_eq!((it.gross, it.net), (usd(240_000_000), usd(234_604_220)));
}

/// What the task asks of one day: an entry refused with its reason and a trade to its receipt. 380.00
/// is too little for 470.00 and enough for 350.00.
#[test]
fn with_38_000_the_first_signal_is_refused_and_the_second_one_trades() {
    let records = &*SECOND_ONE;
    let expected = [
        "11:44:00.000 6015:C NO_TRADE SIZE_BELOW_ONE_CONTRACT at Sizing",
        "11:46:00.000 6020:C APPROVED at IntentValid",
        "11:50:00.000 no strike SUPPRESSED SIGNAL_COOLING at SignalCooling",
    ];
    assert_eq!(table(records), [&NO_GO[..], &expected].concat());
    let it = &receipts(records).last().unwrap().figures;
    assert_eq!((it.gross, it.net), (usd(90_000_000), usd(86_702_110)));
}

/// 33 §5: the sample day stepped through with slow commits gives the journal of the day that is
/// played, record by record.
#[test]
fn the_sample_day_gives_the_same_journal_stepped_with_slow_commits() {
    let day = Day {
        how: How::Stepped,
        is_slow: true,
        ..SAMPLE
    };
    let stepped = played_on(&Temp::new("trades-stepped"), &day);
    assert_eq!(receipts(&stepped).len(), 2);
    assert!(stepped == *ONE);
}
