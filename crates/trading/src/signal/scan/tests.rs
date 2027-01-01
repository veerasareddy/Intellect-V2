//! What a scanner fires, and what the first three gates of a Decision make of it (12 §1 to §5).

mod gates;
mod scanner;
mod windows;

use super::*;
use crate::signal::eval::tests::{SHIPPED, bars, chart, group, px};
use intellect_core::calendar::Session;
use intellect_core::contract::ContractId;
use intellect_core::definition::DefinitionVersion;
use intellect_core::enums::{Book, FeedQuality};
use intellect_core::id::DecisionId;
use intellect_core::market_types::{
    Chain, Chart, FeedEpoch, Greeks, LastPrice, NoChain, OptionFigures, Quote, QuoteSide, Timed,
};
use intellect_core::reason::{Evidence, EvidenceValue, ReasonCode};
use intellect_core::signal_types::{SkipReason, StrategyRef};
use market::registry::{Registry, clock_time};
use serde_json::{Value, json};
use std::sync::{Arc, LazyLock};

pub(in crate::signal) static REGISTRY: LazyLock<Registry> =
    LazyLock::new(|| Registry::shipped().unwrap());

/// A moment, as `2027-03-10T09:35`, in New York before summer time begins.
pub(in crate::signal) fn at(text: &str) -> TsNs {
    let (day, time) = text.split_once('T').unwrap();
    let zone = "America/New_York".parse().unwrap();
    let day = day.replace('-', "").parse().unwrap();
    market::registry::instant(&zone, day, time.parse().unwrap()).unwrap()
}

/// 2027-03-10, a Wednesday: from 09:30 to 16:00 in New York.
pub(in crate::signal) fn today() -> Session {
    let session = REGISTRY.session(InstrumentId::Spx, at("2027-03-10T10:00"));
    session.unwrap().clone()
}

pub(in crate::signal) fn text(value: &str) -> EvidenceValue {
    EvidenceValue::Text(value.to_owned())
}

pub(in crate::signal) fn evidence<const N: usize>(values: [(&str, EvidenceValue); N]) -> Evidence {
    values.map(|(name, value)| (name.to_owned(), value)).into()
}

/// The bar of two minutes of SPX that closes at this time of 2027-03-10.
fn two_minutes(close: &str) -> BarClosed {
    let close = at(&format!("2027-03-10T{close}"));
    BarClosed {
        of: BarOf::Instrument(InstrumentId::Spx),
        time_frame: TimeFrame::Min2,
        ts: TsNs(close.0 - 120 * SECOND),
        close,
    }
}

pub(in crate::signal) fn timed<T>(value: T) -> Timed<T> {
    Timed {
        value,
        source_ts: None,
        recv_ts: TsNs(0),
        epoch: FeedEpoch(0),
        seq: None,
    }
}

pub(in crate::signal) fn quote(bid: &str, ask: &str) -> Quote {
    let side = |price: &str| {
        let price = px(price);
        Some(timed(QuoteSide { price, size: None }))
    };
    Quote {
        bid: side(bid),
        ask: side(ask),
    }
}

pub(in crate::signal) fn greeks(delta: Option<&str>) -> Option<Timed<Greeks>> {
    Some(timed(Greeks {
        delta: delta.map(|delta| delta.parse().unwrap()),
        gamma: None,
        theta: None,
        vega: None,
        iv: None,
    }))
}

/// A strike of SPX with this quote on both sides, that can be judged. The close of its 2m bar is
/// 10, and the conditions of the tests compare that.
pub(in crate::signal) fn strike(name: &str, price: &str) -> OptionState {
    contract(&format!("SPXW:SPX:20270310:{name}"), price)
}

/// The same of any contract.
fn contract(name: &str, price: &str) -> OptionState {
    let contract: ContractId = name.parse().unwrap();
    let delta = match contract.right() {
        Right::Call => "0.30",
        Right::Put => "-0.30",
    };
    let own = chart(
        LookAt::OptionStrike,
        TimeFrame::Min2,
        bars(&[["10", "10"]]),
        Vec::new(),
    );
    OptionState {
        contract,
        quote: quote(price, price),
        qualified: Ok(()),
        bid_qualified: Ok(()),
        last: None,
        greeks: greeks(Some(delta)),
        open_interest: None,
        history: HistoryState::Complete,
        charts: vec![Arc::new(own)],
    }
}

/// Gives the strike another close of its 2m bar.
fn closing_at(mut strike: OptionState, close: &str) -> OptionState {
    let own = chart(
        LookAt::OptionStrike,
        TimeFrame::Min2,
        bars(&[[close, close]]),
        Vec::new(),
    );
    strike.charts = vec![Arc::new(own)];
    strike
}

/// SPX in its session with these strikes. Its 2m and its 5m chart closed at 5900.
pub(in crate::signal) fn spx(strikes: Vec<OptionState>) -> InstrumentState {
    of(UnderlyingId::Spx, "SPXW", ["5900", "5901.25"], strikes)
}

/// The same of SPY, whose charts closed at 590.
fn spy(strikes: Vec<OptionState>) -> InstrumentState {
    of(UnderlyingId::Spy, "SPY", ["590", "590.12"], strikes)
}

fn of(
    underlying: UnderlyingId,
    class: &str,
    [close, last]: [&str; 2],
    strikes: Vec<OptionState>,
) -> InstrumentState {
    let instrument = underlying.into();
    let look_at = LookAt::Instrument(instrument);
    let two_bars = || bars(&[["1", close], ["1", "1"]]);
    let own = |time_frame| Arc::new(chart(look_at, time_frame, two_bars(), vec![]));
    let class = class.parse().unwrap();
    let session = REGISTRY.session(instrument, at("2027-03-10T10:00"));
    let session = session.unwrap().clone();
    let series = REGISTRY.series(underlying, &class, session.date);
    InstrumentState {
        instrument,
        ended: Some("20270309".parse().unwrap()),
        session: Some(session),
        feed: FeedQuality::Live,
        quote: Quote::default(),
        last: Some(timed(LastPrice {
            price: px(last),
            size: None,
            day_volume: None,
        })),
        charts: vec![own(TimeFrame::Min2), own(TimeFrame::Min5)],
        chain: Ok(Chain {
            series: Arc::new(series.unwrap()),
            contracts: strikes.into_iter().map(Arc::new).collect(),
        }),
        figures: OptionFigures::default(),
    }
}

/// The market at 10:00.
pub(in crate::signal) fn market(state: InstrumentState) -> MarketSnapshot {
    market_at(two_minutes("10:00").close, [state])
}

/// The market at this moment. The newest bar of every chart is the last one that closed by then.
fn market_at<const N: usize>(at: TsNs, states: [InstrumentState; N]) -> MarketSnapshot {
    let has_closed = |chart: &mut Arc<Chart>| {
        let chart = Arc::make_mut(chart);
        let step = chart.series.time_frame.seconds() * SECOND;
        for (back, bar) in (1..).zip(&mut chart.bars) {
            bar.ts = TsNs(at.0 - at.0 % step - back * step);
        }
    };
    let instruments = states.map(|mut state| {
        state.charts.iter_mut().for_each(has_closed);
        let strikes = state.chain.iter_mut().flat_map(|it| &mut it.contracts);
        for strike in strikes {
            let strike = Arc::make_mut(strike);
            strike.charts.iter_mut().for_each(has_closed);
        }
        Arc::new(state)
    });
    MarketSnapshot {
        at,
        instruments: instruments.into(),
        is_day_over: false,
    }
}

/// Nothing is remembered, and every bar of the day closes after the start.
pub(in crate::signal) fn nothing() -> Memory {
    remembered(&[])
}

/// The same with the Decisions of the day so far.
pub(in crate::signal) fn remembered(decisions: &[Decision]) -> Memory {
    Memory::since(at("2027-03-10T00:00"), decisions).unwrap()
}

/// Judges a scanner of SPX at the close of its 2m bar, in the market of that moment.
fn judge(scanner: &Scanner, time: &str, state: &InstrumentState, memory: &mut Memory) -> Scanned {
    let bar = two_minutes(time);
    let bar = if scanner.strikes.is_some() {
        of_the_strikes(bar)
    } else {
        bar
    };
    scanner.judge(bar, &market_at(bar.close, [state.clone()]), memory)
}

/// The bars of the strikes of SPX that close together with this one.
fn of_the_strikes(bar: BarClosed) -> BarClosed {
    BarClosed {
        of: BarOf::StrikesOf(UnderlyingId::Spx),
        ..bar
    }
}

fn signal(scanned: Scanned) -> Option<Signal> {
    match scanned {
        Scanned::Fired(signal, _) => Some(*signal),
        _ => None,
    }
}

/// The close of a chart is above a level.
pub(in crate::signal) fn above(look_at: &str, time_frame: &str, level: &str) -> Value {
    json!({ "type": "price_level", "look_at": look_at, "time_frame": time_frame,
        "relation": "above", "level": level })
}

pub(in crate::signal) fn all_of(members: &[Value]) -> Conditions {
    SHIPPED.compile(&group(json!({ "group": "ALL", "members": members })))
}

fn scanner_ref(id: &str) -> ScannerRef {
    ScannerRef {
        id: id.parse().unwrap(),
        version: DefinitionVersion::FIRST,
    }
}

/// The defaults of 18: a premium from 2.50 to 5.00 and a delta from 0.10 to 0.70.
pub(in crate::signal) fn filter() -> StrikeFilter {
    let delta = ["0.10", "0.70"].map(|delta| delta.parse().unwrap());
    StrikeFilter::new([px("2.50"), px("5.00")], delta).unwrap()
}

/// Judges each strike on its own 2m chart: its close is above 9.
fn on_strikes(direction: Right) -> Scanner {
    let conditions = all_of(&[above("OPTION_STRIKE", "2m", "9")]);
    let cooldown = NonZeroU32::new(300).unwrap();
    let about = (UnderlyingId::Spx, direction);
    let filter = Some(filter());
    Scanner::new(
        scanner_ref("own_strikes"),
        about,
        cooldown,
        conditions,
        filter,
    )
    .unwrap()
}

/// Judges SPX: its 2m close is above this level.
fn on_spx(direction: Right, level: &str) -> Scanner {
    let conditions = all_of(&[above("SPX", "2m", level)]);
    let cooldown = NonZeroU32::new(300).unwrap();
    let about = (UnderlyingId::Spx, direction);
    Scanner::new(scanner_ref("own_spx"), about, cooldown, conditions, None).unwrap()
}

/// What a scanner fired at this time of 2027-03-10.
pub(in crate::signal) fn signal_at(time: &str, on: SignalOn) -> Signal {
    let bar = two_minutes(time);
    Signal {
        scanner: scanner_ref("own_spx"),
        on,
        price: None,
        time_frame: bar.time_frame,
        bar_ts: bar.ts,
        bar_close: bar.close,
        bar_count: 0,
        conditions: vec![],
        skipped: vec![],
    }
}

pub(in crate::signal) fn on_index(right: Right) -> SignalOn {
    SignalOn::Instrument {
        underlying: UnderlyingId::Spx,
        right,
    }
}

pub(in crate::signal) fn strategy(id: &str) -> StrategyRef {
    StrategyRef {
        id: id.parse().unwrap(),
        version: DefinitionVersion::FIRST,
    }
}

pub(in crate::signal) fn decided(id: &str, signal: Signal, outcome: Outcome) -> Decision {
    let decision_id = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc5_u128.to_be_bytes();
    Decision {
        decision_id: DecisionId::from_bytes(decision_id).unwrap(),
        plan_epoch: None,
        book: Book::Dry,
        judged: Judged::Signal {
            strategy: strategy(id),
            signal: Box::new(signal),
            contract: None,
            proposal: None,
        },
        gates: vec![],
        vog: None,
        receipt: None,
        outcome,
        trace: vec![],
        strike: None,
    }
}

fn no_trade() -> Reason {
    Reason::new(ReasonCode::TradeWindowClosed, [("cause", text("a test"))])
}

/// The strike of a signal, as in the names of `strike`.
fn fired(signal: Option<&Signal>) -> Option<String> {
    let SignalOn::Contract(contract) = &signal?.on else {
        panic!("the signal names no contract");
    };
    let name = contract.to_string();
    name.strip_prefix("SPXW:SPX:20270310:").map(str::to_owned)
}
