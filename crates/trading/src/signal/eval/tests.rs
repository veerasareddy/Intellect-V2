//! What the evaluator gives (12 §9.2, §10): the truth table of `testdata/golden/rules.json`, what is
//! missing or stale, the groups, and the catalogue that ships.

mod bars;
mod catalogue;
mod gate;
mod groups;
mod truth;

use super::*;
use intellect_core::contract::{ContractId, Right};
use intellect_core::enums::BarOrigin;
use intellect_core::market_types::{
    Bar, BarSeries, Indicator, InstrumentState, Line, NoChain, OptionFigures, PriceBasis, Provider,
    Quote, SeriesKey, Unqualified,
};
use intellect_core::num::{Px, Qty};
use intellect_core::scope::InstrumentId;
use intellect_core::time::TsNs;
use serde_json::{Value, json};
use std::sync::{Arc, LazyLock};

const CALL: &str = "SPXW:SPX:20270310:5900:C";
const PUT: &str = "SPXW:SPX:20270310:5900:P";
/// Every reason why nothing may be read of a chart, but for a missing one.
const NOT_LIVE: [FeedQuality; 4] = [
    FeedQuality::Warming,
    FeedQuality::Stale,
    FeedQuality::Down,
    FeedQuality::Recovering,
];

pub(in crate::signal) static SHIPPED: LazyLock<Catalogue> =
    LazyLock::new(|| Catalogue::shipped().unwrap());

pub(in crate::signal) fn group(tree: Value) -> Group {
    serde_json::from_value(tree).unwrap()
}

/// A tree of this condition alone.
fn alone(condition: &Value) -> Value {
    json!({ "group": "ALL", "members": [condition] })
}

pub(in crate::signal) fn px(text: &str) -> Px {
    text.parse().unwrap()
}

/// `None` for "-".
fn reading(text: &str) -> Option<intellect_core::num::Reading> {
    (text != "-").then(|| text.parse().unwrap())
}

/// Bars of [open, close], the newest first. Each has a volume.
pub(in crate::signal) fn bars(prices: &[[&str; 2]]) -> Vec<Bar> {
    let bar = |(back, [open, close]): (i64, &[&str; 2])| {
        let (open, close) = (px(open), px(close));
        Bar {
            ts: TsNs(1_000_000 - back),
            open,
            high: Px::from_micros(open.micros().max(close.micros())),
            low: Px::from_micros(open.micros().min(close.micros())),
            close,
            volume: Some(Qty::new(1)),
            origin: BarOrigin::Live,
            partial: false,
        }
    };
    (0..).zip(prices).map(bar).collect()
}

fn line(indicator: Indicator, values: &[&str]) -> Line {
    Line {
        indicator,
        values: values.iter().map(|text| reading(text)).collect(),
    }
}

/// With far more bars stored than any condition needs.
pub(in crate::signal) fn chart(
    look_at: LookAt,
    time_frame: TimeFrame,
    bars: Vec<Bar>,
    lines: Vec<Line>,
) -> Chart {
    let key = match look_at {
        LookAt::Instrument(instrument) => SeriesKey::Instrument(instrument),
        LookAt::OptionStrike => SeriesKey::Contract(CALL.parse().unwrap()),
    };
    Chart {
        series: BarSeries {
            key,
            time_frame,
            basis: PriceBasis::Trade,
            provider: Provider::Tastytrade,
        },
        stored_bars: 1_000,
        session_bars: 100,
        current: true,
        bars,
        lines,
    }
}

/// What one test looks at: the instruments with their charts, and a strike with its own.
#[derive(Clone)]
struct Scene {
    instruments: Vec<InstrumentState>,
    strike: Option<OptionState>,
}

impl Scene {
    /// All four instruments live, with no chart.
    fn new() -> Self {
        let instruments = [
            InstrumentId::Spx,
            InstrumentId::Spy,
            InstrumentId::Qqq,
            InstrumentId::Vix,
        ];
        let state = |instrument| InstrumentState {
            instrument,
            session: None,
            ended: None,
            feed: FeedQuality::Live,
            quote: Quote::default(),
            last: None,
            charts: Vec::new(),
            chain: Err(NoChain::CalendarUnknown {
                from: "20260101".parse().unwrap(),
                to: "20271231".parse().unwrap(),
            }),
            figures: OptionFigures::default(),
        };
        Self {
            instruments: instruments.map(state).into(),
            strike: None,
        }
    }

    fn with(mut self, look_at: LookAt, chart: Chart) -> Self {
        match look_at {
            LookAt::Instrument(instrument) => {
                self.instrument(instrument).charts.push(Arc::new(chart));
            }
            LookAt::OptionStrike => self.strike(CALL).charts.push(Arc::new(chart)),
        }
        self
    }

    fn instrument(&mut self, id: InstrumentId) -> &mut InstrumentState {
        let mut instruments = self.instruments.iter_mut();
        instruments.find(|it| it.instrument == id).unwrap()
    }

    fn strike(&mut self, contract: &str) -> &mut OptionState {
        let contract: ContractId = contract.parse().unwrap();
        self.strike.get_or_insert(OptionState {
            contract,
            quote: Quote::default(),
            // A quote is no input of a condition.
            qualified: Err(Unqualified::Warming),
            bid_qualified: Err(Unqualified::Warming),
            last: None,
            greeks: None,
            open_interest: None,
            history: HistoryState::Complete,
            charts: Vec::new(),
        })
    }

    fn market(&self) -> MarketSnapshot {
        MarketSnapshot {
            at: TsNs(2_000_000),
            instruments: self.instruments.iter().cloned().map(Arc::new).collect(),
            is_day_over: false,
        }
    }

    fn evaluate(&self, conditions: &Conditions) -> (Verdict, Vec<NodeResult>) {
        evaluate(conditions, &self.market(), self.strike.as_ref())
    }

    fn verdict(&self, conditions: &Conditions) -> Verdict {
        self.evaluate(conditions).0
    }
}

const fn skip(reason: SkipReason) -> Verdict {
    Verdict::Skip(reason)
}

#[test]
fn the_right_of_the_two_strikes_is_what_their_names_say() {
    let right = |text: &str| text.parse::<ContractId>().unwrap().right();
    assert_eq!([right(CALL), right(PUT)], [Right::Call, Right::Put]);
}
