//! What the snapshots hold, when they come, and which bars come with them.

use super::*;
use crate::config_authority::InForce;
use crate::definitions::Definitions;
use crate::engine::tests::{NOW, Temp};
use crate::market_loop::books::tests::{Held, contract, history};
use crate::market_loop::options::tests::quoted_and_traded;
use crate::market_loop::tests::{Driven, FIRST, at, day, logged};
use crate::market_loop::{Drive, SECOND};
use crate::mode_controller::ModeController;
use crate::owner::session::SharedSession;
use adapters::replay::text::SAMPLE_DAY;
use api::types::market::{BarsRequest, InstrumentRequest, Known, QuotesRequest};
use api::types::text::Text;
use intellect_core::config::SettingValue;
use intellect_core::contract::Right;
use intellect_core::definition::DefinitionVersion;
use intellect_core::enums::{Book, VogOutcome};
use intellect_core::event::{
    DefinitionApplied, DefinitionAuthor, DefinitionCause, DefinitionCreated, DefinitionId,
    DefinitionOrigin, Event, PlanActivated, PlanMember, Record, SavedDefinition, Stream,
};
use intellect_core::id::{DecisionId, EventId, IdempotencyKey, PayloadHash, RandomIds, SeededIds};
use intellect_core::market_types::{
    Chart, FeedEvent, HistoryState, Indicator, OptionState, Unqualified,
};
use intellect_core::num::{Px, Qty, Reading};
use intellect_core::rule::TimeFrame;
use intellect_core::signal_types::{Decision, PipelineTrace, Signal};
use intellect_core::time::{Clock, MonoNs, VirtualClock};
use market::registry::Registry;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;
use storage::journal::{CHECKPOINT_THRESHOLD, JournalWriter};
use trading::signal::decision::{Arrival, heard};
use trading::signal::scan::{BarOf, Memory, Scanned};

const SPX: InstrumentId = InstrumentId::Spx;
const VIX: InstrumentId = InstrumentId::Vix;
const STRIKES: BarOf = BarOf::StrikesOf(UnderlyingId::Spx);
/// What a lap lasts, in milliseconds.
const LAP: i64 = 100;

type Taken = (Arc<MarketSnapshot>, Vec<BarClosed>);

/// Keeps everything that it gets.
#[derive(Clone, Default)]
pub(in crate::market_loop) struct Keeps(Arc<Mutex<(Arc<Plan>, Vec<Taken>)>>);

impl Reader for Keeps {
    fn plan(&self) -> Arc<Plan> {
        Arc::clone(&self.0.lock().unwrap().0)
    }

    fn take(
        &mut self,
        market: Arc<MarketSnapshot>,
        closed: Vec<BarClosed>,
    ) -> Result<(), RunEnded> {
        self.0.lock().unwrap().1.push((market, closed));
        Ok(())
    }
}

impl Keeps {
    fn on(driven: &mut Driven, plan: &Arc<Plan>) -> Self {
        let keeps = Self::default();
        keeps.goes_by(plan);
        driven.market.snapshots = Snapshots::new(Some(Box::new(keeps.clone())));
        keeps
    }

    fn goes_by(&self, plan: &Arc<Plan>) {
        self.0.lock().unwrap().0 = Arc::clone(plan);
    }

    /// What came since the last call.
    fn taken(&self) -> Vec<Taken> {
        std::mem::take(&mut self.0.lock().unwrap().1)
    }

    /// The newest since the last call.
    fn last(&self) -> Arc<MarketSnapshot> {
        self.taken().pop().unwrap().0
    }
}

/// The plan of these definitions, all ACTIVE, as the engine makes it from its journal.
fn plan_of(test: &str, bodies: &[(&str, Value)]) -> Arc<Plan> {
    let temp = Temp::new(&format!("plan-{test}"));
    let journal = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
    let (mut ids, mut events, mut members) = (SeededIds::new(3), Vec::new(), Vec::new());
    for (id, body) in bodies {
        let id = match body["kind"].as_str().unwrap() {
            "SCANNER" => DefinitionId::Scanner(id.parse().unwrap()),
            _ => DefinitionId::Strategy(id.parse().unwrap()),
        };
        let version = DefinitionVersion::FIRST;
        members.push(PlanMember {
            id: id.clone(),
            version,
            paused: false,
        });
        events.push(Event::DefinitionCreated(DefinitionCreated {
            id: id.clone(),
            origin: DefinitionOrigin::User,
            name: id.to_string(),
            template: None,
        }));
        events.push(Event::DefinitionApplied(DefinitionApplied {
            saved: SavedDefinition {
                id,
                version,
                body: body.to_string(),
                catalogue_version: 1,
                cause: DefinitionCause::OwnerEdit,
                author: DefinitionAuthor::Owner,
                derived_from: None,
                targets: Vec::new(),
            },
            config_version: 1,
            plan_epoch: 1,
        }));
    }
    members.sort_by_key(|it| it.id.to_string());
    events.push(Event::PlanActivated(PlanActivated {
        plan_epoch: 1,
        config_version: 1,
        plan_hash: PayloadHash::of(b"of no meaning here"),
        members,
    }));
    for (at, event) in events.into_iter().enumerate() {
        let record = Record {
            event_id: EventId::draw(&mut ids, TsNs(NOW)).unwrap(),
            stream: Stream::Config,
            ts_ns: TsNs(NOW),
            mono_ns: MonoNs(5),
            causation_id: None,
            correlation_id: None,
            idempotency_key: IdempotencyKey::of(&at.to_be_bytes()),
            event,
        };
        journal
            .wait_durable(journal.append(record).unwrap())
            .unwrap();
    }
    let journal = Arc::new(journal);
    let clock = Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5)));
    let modes = ModeController::start(
        storage::read::Reader::open(&temp.0).unwrap(),
        Arc::clone(&journal),
        clock.clone(),
        Box::new(RandomIds),
        SharedSession::new(clock.clone(), InForce::shipped()),
        Registry::shipped().unwrap(),
        false,
    );
    let definitions = Definitions::start(
        &temp.0,
        journal,
        clock,
        Box::new(ids),
        InForce::shipped(),
        modes.unwrap(),
        Arc::new(Registry::shipped().unwrap()),
    )
    .unwrap();
    assert_eq!(definitions.set_aside(), []);
    Arc::clone(definitions.plan())
}

fn template(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

/// The shipped scanners of the strikes of SPX with their strategy, and a scanner of SPX itself that
/// also looks at the VIX.
pub(in crate::market_loop) fn shipped_plan(test: &str) -> Arc<Plan> {
    let mut strategy = template(include_str!(
        "../../../../../content/templates/spx_oss_2m.json"
    ));
    strategy["scanner_ids"] = json!(["spx_oss_call_2m", "spx_oss_put_2m", "on_spx"]);
    let members = json!([
        {"type": "ema_relation", "look_at": "SPX", "time_frame": "5m",
         "fast": 8, "slow": 21, "relation": "above"},
        {"type": "price_vs_orb", "look_at": "SPX", "time_frame": "15m",
         "minutes": 30, "relation": "above_high"},
        {"type": "ema_relation", "look_at": "VIX", "time_frame": "15m",
         "fast": 8, "slow": 50, "relation": "below"},
    ]);
    let on_spx = json!({
        "kind": "SCANNER", "name": "On SPX", "catalogue_version": 1, "instrument": "SPX",
        "direction": "CALL", "cooldown_seconds": 60, "price_min": null, "price_max": null,
        "delta_min": null, "delta_max": null,
        "condition": {"group": "ALL", "members": members},
    });
    let call = include_str!("../../../../../content/templates/spx_oss_call_2m.json");
    let put = include_str!("../../../../../content/templates/spx_oss_put_2m.json");
    let bodies = [
        ("on_spx", on_spx),
        ("spx_oss_call_2m", template(call)),
        ("spx_oss_put_2m", template(put)),
        ("spx_oss_2m", strategy),
    ];
    plan_of(test, &bodies)
}

fn of(snapshot: &MarketSnapshot, instrument: InstrumentId) -> &Arc<InstrumentState> {
    let mut states = snapshot.instruments.iter();
    states.find(|it| it.instrument == instrument).unwrap()
}

fn options(snapshot: &MarketSnapshot) -> &[Arc<OptionState>] {
    &of(snapshot, SPX).chain.as_ref().unwrap().contracts
}

fn chart(charts: &[Arc<Chart>], time_frame: TimeFrame) -> &Arc<Chart> {
    let mut charts = charts.iter();
    charts
        .find(|it| it.series.time_frame == time_frame)
        .unwrap()
}

/// The charts on which this bar closed. From the end of the session on there is no chain of it.
fn charts_of<'a>(snapshot: &'a MarketSnapshot, closed: &BarClosed) -> Vec<&'a Arc<Chart>> {
    let all: Vec<_> = match (closed.of, &of(snapshot, SPX).chain) {
        (BarOf::Instrument(instrument), _) => of(snapshot, instrument).charts.iter().collect(),
        (BarOf::StrikesOf(_), Ok(chain)) => {
            chain.contracts.iter().flat_map(|it| &it.charts).collect()
        }
        (BarOf::StrikesOf(_), Err(_)) => Vec::new(),
    };
    let own = all.into_iter();
    own.filter(|it| it.series.time_frame == closed.time_frame)
        .collect()
}

/// Judges what closed as the thread of the signals will. A proposal counts as approved.
fn judged(plan: &Plan, taken: &[Taken], memory: &mut Memory) -> (Vec<Signal>, Vec<Decision>) {
    let (mut signals, mut decisions) = (Vec::new(), Vec::new());
    let mut ids = SeededIds::new(9);
    for (market, closed) in taken {
        for (bar, scanner) in closed
            .iter()
            .flat_map(|bar| plan.scanners().iter().map(move |scanner| (bar, scanner)))
        {
            let Scanned::Fired(signal, _) = scanner.judge(*bar, market, memory) else {
                continue;
            };
            for heard in heard(&signal, plan.strategies()) {
                let arrival = Arrival {
                    decision_id: DecisionId::draw(&mut ids, market.at).unwrap(),
                    plan_epoch: None,
                    book: Book::Dry,
                    trace: PipelineTrace::default(),
                };
                let decision = match heard.judge(arrival, market, memory) {
                    Ok(proposed) => proposed.approve(market),
                    Err(ended) => ended,
                };
                memory.learn(&decision);
                decisions.push(*decision);
            }
            signals.push(*signal);
        }
    }
    (signals, decisions)
}

/// The same snapshot with every value that a page shows taken from the answer to that page.
fn as_the_pages_show_it(driven: &Driven, snapshot: &MarketSnapshot) -> MarketSnapshot {
    let market = &driven.market;
    let registry = &market.registry;
    let mut shown = snapshot.clone();
    let symbols = vec!["SPX".to_owned(), "VIX".to_owned()];
    let quotes = market.quotes(QuotesRequest { symbols }).unwrap().quotes;
    let of_spx = || InstrumentRequest {
        symbol: "SPX".to_owned(),
    };
    let chain = json!({"symbol": "SPX", "expiry": "20270310"});
    let chain = market.chain(serde_json::from_value(chain).unwrap());
    let chain = chain.unwrap().strikes;
    let strikes = market.strikes(of_spx()).unwrap().strikes;
    let page = market.intelligence(of_spx()).unwrap();
    let redraw = |charts: &mut [Arc<Chart>], kind: &str, of: String| {
        for chart in charts {
            let tf = serde_json::to_value(chart.series.time_frame).unwrap();
            let request = json!({kind: of, "tf": tf, "sessions": 60});
            let request: BarsRequest = serde_json::from_value(request).unwrap();
            let page = market.bars(request).unwrap();
            let chart = Arc::make_mut(chart);
            assert_eq!(chart.stored_bars as usize, page.bars.len());
            for (bar, own) in chart.bars.iter_mut().zip(page.bars.iter().rev()) {
                assert_eq!(registry.local_time(SPX, bar.ts), own.start);
                (bar.open, bar.high) = (own.open.0, own.high.0);
                (bar.low, bar.close) = (own.low.0, own.close.0);
            }
            let read =
                |line: &[Option<Text<Reading>>]| line.iter().map(|it| it.map(|it| it.0)).collect();
            let ha = |of: fn(&api::types::market::HeikinAshi) -> Reading| {
                page.heikin_ashi.iter().map(|it| Some(of(it))).collect()
            };
            let moxy = |of: fn(&api::types::market::MoxyPoint) -> Reading| {
                page.moxy.iter().map(|it| it.as_ref().map(of)).collect()
            };
            for line in &mut chart.lines {
                let own: Vec<Option<Reading>> = match line.indicator {
                    Indicator::Ema { length: 8 } => read(&page.ema_8),
                    Indicator::Ema { length: 21 } => read(&page.ema_21),
                    Indicator::Ema { length: 50 } => read(&page.ema_50),
                    Indicator::Sma { length: 18 } => read(&page.sma_18),
                    Indicator::HeikinAshiOpen => ha(|it| it.open.0),
                    Indicator::HeikinAshiClose => ha(|it| it.close.0),
                    Indicator::MoxyMomentum => moxy(|it| it.momentum.0),
                    Indicator::MoxySignal => moxy(|it| it.signal.0),
                    Indicator::MoxyHistogram => moxy(|it| it.histogram.0),
                    // No page draws the opening range.
                    _ => continue,
                };
                line.values = own.into_iter().rev().take(line.values.len()).collect();
            }
        }
    };
    for (state, quote) in shown.instruments.iter_mut().zip(quotes) {
        let state = Arc::make_mut(state);
        assert_eq!(state.instrument, quote.symbol.0);
        state.feed = quote.quality.0;
        assert_eq!(state.last.is_some(), quote.last.is_some());
        if let Some((last, own)) = state.last.as_mut().zip(quote.last) {
            last.value.price = own.0;
        }
        redraw(&mut state.charts, "symbol", state.instrument.to_string());
        let Ok(chain_of) = &mut state.chain else {
            continue;
        };
        let known = |it: &Known<_>| match it {
            Known::Value(api::types::text::Text(value)) => Some(*value),
            Known::Unknown(_) => None,
        };
        let price = |it: &Known<_>| match it {
            Known::Value(api::types::text::Text(value)) => Some(*value),
            Known::Unknown(_) => None::<Px>,
        };
        let to_reading = |px: Px| Reading::from_millionths(px.micros());
        state.figures = OptionFigures {
            atm_iv: known(&page.iv.atm_iv),
            iv_rank: known(&page.iv.iv_rank),
            expected_move: match &page.expected_move {
                Known::Value(card) => Some(to_reading(card.range.amount.0)),
                Known::Unknown(_) => None,
            },
            put_call: match &page.put_call {
                Known::Value(card) => Some(card.ratio.0),
                Known::Unknown(_) => None,
            },
            net_gex: match &page.gamma {
                Known::Value(card) => Some(card.net_gex.0),
                Known::Unknown(_) => None,
            },
            max_pain: price(&page.zones.max_pain),
        };
        assert_eq!(chain_of.contracts.len(), strikes.len());
        for (option, history) in chain_of.contracts.iter_mut().zip(&strikes) {
            let option = Arc::make_mut(option);
            assert_eq!(option.contract, history.contract_id.0);
            option.history = history.state.0;
            let of_it = chain
                .iter()
                .find(|it| it.strike.0 == option.contract.strike());
            let of_it = of_it.unwrap();
            let page = match option.contract.right() {
                Right::Call => of_it.call.as_ref().unwrap(),
                Right::Put => of_it.put.as_ref().unwrap(),
            };
            let sides = [
                (&mut option.quote.bid, page.bid),
                (&mut option.quote.ask, page.ask),
            ];
            for (side, own) in sides {
                assert_eq!(side.is_some(), own.is_some());
                if let Some((side, own)) = side.as_mut().zip(own) {
                    side.value.price = own.0;
                }
            }
            if let Some(greeks) = &mut option.greeks {
                let greeks = &mut greeks.value;
                greeks.delta = page.delta.map(|it| it.0);
                greeks.gamma = page.gamma.map(|it| it.0);
                greeks.theta = page.theta.map(|it| it.0);
                greeks.vega = page.vega.map(|it| it.0);
                greeks.iv = page.iv.map(|it| it.0);
            }
            let of = option.contract.to_string();
            redraw(&mut option.charts, "contract_id", of);
        }
    }
    shown
}

/// A played day gives snapshots from which a signal, its checks and its strike come out as from the
/// figures that the pages show at that moment.
#[test]
fn a_decision_reads_what_the_pages_show() {
    let plan = shipped_plan("pages");
    let mut driven = Driven::new("as-the-pages", SAMPLE_DAY, NOW);
    let keeps = Keeps::on(&mut driven, &plan);
    let mut memory = Memory::since(at(9, 29, 0), &[]).unwrap();
    let (mut signals, mut decisions) = (Vec::new(), Vec::new());
    for minute in 1..=391 {
        driven.play_to(minute * 60);
        let taken = keeps.taken();
        let (new, ended) = judged(&plan, &taken, &mut memory);
        // Where something was decided, and at moments before the open, at it and all day long. The
        // next one has what came right after the bar too, as the pages have it.
        if !new.is_empty() || minute % 30 == 1 {
            driven.play_to_ms(minute * 60_000 + LAP);
            let last = keeps.last();
            let shown = as_the_pages_show_it(&driven, &last);
            assert_eq!(shown, *last, "minute {minute}");
        }
        signals.extend(new);
        decisions.extend(ended);
    }
    let of = |bar: TimeFrame| signals.iter().filter(|it| it.time_frame == bar).count();
    assert!(
        of(TimeFrame::Min2) > 0 && of(TimeFrame::Min5) > 0,
        "{signals:?}"
    );
    let gone = decisions
        .iter()
        .filter(|it| it.vog == Some(VogOutcome::Go))
        .count();
    assert!(gone > 0, "{decisions:?}");
    // The strike of each stands in the record with every value (10 §2).
    for decision in decisions.iter().filter(|it| it.strike.is_some()) {
        let strike = decision.strike.unwrap();
        let lines = [strike.ema_8, strike.ema_21, strike.ema_50, strike.sma_18];
        assert!(lines.iter().all(Option::is_some), "{strike:?}");
        let states = [strike.moxy_bullish, strike.moxy_up, strike.moxy_above_zero];
        assert!(states.iter().all(Option::is_some), "{strike:?}");
        assert_eq!(strike.candles.unwrap().of, 6);
        assert!(strike.bars.unwrap() > 200);
    }
}

/// Every bar of the day, each with when it ends, and once.
#[test]
fn each_bar_that_closes_is_said_once_when_its_charts_have_it() {
    let plan = shipped_plan("closed");
    let shown = |laps: &[i64]| {
        let mut driven = Driven::new(&format!("closed-{}", laps.len()), SAMPLE_DAY, NOW);
        let keeps = Keeps::on(&mut driven, &plan);
        for lap in laps {
            driven.play_to(*lap);
        }
        let taken = keeps.taken().into_iter();
        taken
            .filter(|(_, closed)| !closed.is_empty())
            .collect::<Vec<_>>()
    };
    let end = 392 * 60;
    let taken = shown(&(1..=end).step_by(7).chain([end]).collect::<Vec<_>>());
    let kind = |of: BarOf, frame: TimeFrame| format!("{of:?} {frame:?}");
    let mut found: HashMap<_, Vec<i64>> = HashMap::new();
    for (market, closed) in &taken {
        // All that end at one moment come together, in the same order each time.
        assert!(closed.iter().all(|it| it.close == closed[0].close));
        let order = |it: &BarClosed| (format!("{:?}", it.of), it.time_frame);
        assert!(closed.is_sorted_by_key(order), "{closed:?}");
        for bar in closed {
            assert!(bar.close.0 <= market.at.0, "{bar:?} at {:?}", market.at);
            assert!(market.at.0 - bar.close.0 < 7 * SECOND, "{bar:?}");
            let opened = found.entry(kind(bar.of, bar.time_frame)).or_default();
            opened.push((bar.ts.0 - at(9, 30, 0).0) / (60 * SECOND));
            let full = bar.ts.0 + bar.time_frame.seconds() * SECOND;
            assert_eq!(bar.close.0, full.min(at(16, 0, 0).0), "{bar:?}");
            let charts = charts_of(market, bar);
            let holds = |it: &&&Arc<Chart>| it.current && it.bars[0].ts == bar.ts;
            // A strike whose last buyer has left has no bar any more.
            let has_it = charts.iter().filter(holds).count();
            assert!(has_it > 0 || charts.is_empty(), "{bar:?}");
            assert!(
                has_it == charts.len() || bar.close.0 > at(15, 50, 0).0,
                "{bar:?}"
            );
        }
    }
    let minutes = |frame: TimeFrame| (frame.seconds() / 60).min(390);
    use TimeFrame::{Day1, Hour1, Min1, Min2, Min5, Min10, Min15, Min30};
    let mut expected = HashMap::new();
    for frame in [Min1, Min2, Min5, Min10, Min15, Min30, Hour1, Day1] {
        let opened: Vec<_> = (0..390).step_by(minutes(frame) as usize).collect();
        expected.insert(kind(BarOf::Instrument(SPX), frame), opened.clone());
        expected.insert(kind(BarOf::Instrument(VIX), frame), opened.clone());
        if [Min2, Min5, Min15].contains(&frame) {
            expected.insert(kind(STRIKES, frame), opened);
        }
    }
    assert_eq!(found, expected);

    // A thread that got no time for half an hour says the same, bar for bar.
    let late = shown(&(0..=end).step_by(1_800).chain([end]).collect::<Vec<_>>());
    assert_eq!(late.len(), taken.len());
    for ((late, bars), (market, closed)) in late.iter().zip(&taken) {
        assert_eq!(bars, closed);
        for bar in bars {
            assert_eq!(charts_of(late, bar), charts_of(market, bar), "{bar:?}");
        }
    }
}

/// Bars of a provider, and those of the days before, are no news.
#[test]
fn a_bar_of_the_provider_is_not_offered() {
    let mut held = Held::new();
    held.takes(&history());
    let series = SeriesKey::Contract(contract("5990:C"));
    let charts: Vec<_> = held.books.charts(&series).cloned().collect();
    assert_eq!(chart(&charts, TimeFrame::Min2).stored_bars, 40);
    assert_eq!(held.books.closed, []);
}

/// 5990C and SPX move in the first bucket, and the 5990P never does.
const TWO_BUCKETS: &str = "@09:29\n10 alive\n20 alive\n30 alive\n40 alive\n50 alive\n@09:30\n\
                           00 alive\n10 5990C 4.10x1 4.30x1\n20 SPX 5991\n30 alive\n\
                           40 alive\n50 alive\n@09:31\n00 alive\n10 alive\n20 alive\n30 alive\n\
                           40 alive\n50 alive\n@09:32\n00 alive";

/// The strikes are one, whichever of them has the bar. When a bucket ends without a price, the
/// older bar is not the current one (11 §4).
#[test]
fn a_bar_is_offered_only_while_it_is_the_newest_bucket() {
    let mut held = Held::new();
    held.takes(TWO_BUCKETS);
    let bar = |of, time_frame, ts, close| BarClosed {
        of,
        time_frame,
        ts,
        close,
    };
    let (open, spx) = (at(9, 30, 0), BarOf::Instrument(SPX));
    let expected = [
        bar(spx, TimeFrame::Min1, open, at(9, 31, 0)),
        bar(spx, TimeFrame::Min2, open, at(9, 32, 0)),
        bar(STRIKES, TimeFrame::Min2, open, at(9, 32, 0)),
    ];
    assert_eq!(std::mem::take(&mut held.books.closed), expected);
    let charts = |held: &mut Held| {
        held.books.follow_all();
        let snapshot = snapshot_of(held);
        let both = options(&snapshot).iter();
        let both = both.map(|it| chart(&it.charts, TimeFrame::Min2));
        both.map(|it| (it.current, it.stored_bars, it.session_bars, it.bars.len()))
            .collect::<Vec<_>>()
    };
    assert_eq!(charts(&mut held), [(true, 1, 1, 1), (false, 0, 0, 0)]);

    // Two buckets end while no message comes. Nobody quoted in the second one, so it has no bar.
    let mut held = Held::new();
    held.takes(TWO_BUCKETS.split("\n@09:31").next().unwrap());
    let limits = &mut held.books.limits.bars;
    limits.feed.stale_after = Duration::from_secs(600);
    limits.quote_max_age = limits.feed.stale_after;
    held.waits(at(9, 34, 0));
    assert_eq!(held.books.closed, []);
    assert_eq!(charts(&mut held), [(false, 1, 1, 1), (false, 0, 0, 0)]);
}

/// Of the books of a test, at their moment.
fn snapshot_of(held: &Held) -> MarketSnapshot {
    let books = &held.books;
    let declared = books.feed.capabilities().instruments.iter();
    let states = declared.map(|it| Arc::new(state(books, *it, books.now, None, false)));
    MarketSnapshot {
        at: books.now,
        instruments: states.collect(),
        is_day_over: false,
    }
}

/// A quiet quote is said again and again, with its own times, for as long as it is good.
#[test]
fn a_quote_that_nobody_changes_comes_again_in_time_and_never_looks_newer() {
    let lines = format!("{FIRST}\n20 alive\n25 alive");
    let mut driven = Driven::new("quiet", day(&lines), NOW);
    let keeps = Keeps::on(&mut driven, &Arc::default());
    let mut qualified = Vec::new();
    let mut before: Option<Arc<MarketSnapshot>> = None;
    for lap in 0..300 {
        driven.play_to_ms(lap * LAP);
        let market = keeps.last();
        assert_eq!(market.at.0, at(9, 29, 0).0 + lap * LAP * 1_000_000);
        let [option, _] = options(&market) else {
            panic!("two were listed");
        };
        let bid = option.quote.bid.unwrap();
        assert_eq!(
            (bid.recv_ts, bid.source_ts),
            (at(9, 29, 0), Some(at(9, 29, 0)))
        );
        qualified.push(option.qualified);
        if let Some(before) = &before {
            let was = &options(before)[0];
            // What stayed the same is the same one.
            assert_eq!(Arc::ptr_eq(was, option), was.qualified == option.qualified);
            let (was, vix) = (of(before, VIX), of(&market, VIX));
            assert_eq!(Arc::ptr_eq(was, vix), was.feed == vix.feed);
        }
        before = Some(market);
    }
    // The quote and each sign of life carry it for two seconds.
    let good = |from: usize| (from * 10..=from * 10 + 20).collect::<Vec<_>>();
    let expected = [good(0), good(20), good(25)].concat();
    for (lap, qualified) in qualified.into_iter().enumerate() {
        let is_good = expected.contains(&lap);
        let expected = is_good.then_some(()).ok_or(Unqualified::Unconfirmed);
        assert_eq!(qualified, expected, "lap {lap}");
    }
}

/// Asks for no snapshot but those with a bar.
struct AtTheBars(Keeps);

impl Reader for AtTheBars {
    fn plan(&self) -> Arc<Plan> {
        self.0.plan()
    }

    fn needs_each_tenth(&self) -> bool {
        false
    }

    fn take(
        &mut self,
        market: Arc<MarketSnapshot>,
        closed: Vec<BarClosed>,
    ) -> Result<(), RunEnded> {
        self.0.take(market, closed)
    }
}

/// 33 §5: whoever leaves the others out judges each bar on the same market.
#[test]
fn a_snapshot_with_a_bar_is_the_same_without_those_between() {
    let plan = shipped_plan("between");
    let [all, few] = [true, false].map(|is_each| {
        let mut driven = Driven::new(&format!("between-{is_each}"), SAMPLE_DAY, NOW);
        let keeps = Keeps::on(&mut driven, &plan);
        if !is_each {
            let reader = Box::new(AtTheBars(keeps.clone()));
            driven.market.snapshots = Snapshots::new(Some(reader));
        }
        driven.play_to(15 * 60);
        keeps.taken()
    });
    let with_a_bar = all.iter().filter(|(_, closed)| !closed.is_empty());
    let with_a_bar: Vec<_> = with_a_bar.cloned().collect();
    assert!(with_a_bar.len() >= 14 && all.len() > 9_000, "{}", all.len());
    assert!(few == with_a_bar, "{} and {}", few.len(), with_a_bar.len());
}

/// Requests bring no more of them, and hold none up.
#[test]
fn a_snapshot_comes_every_tenth_of_a_second_however_often_the_thread_is_asked() {
    let mut driven = Driven::new("often", day(FIRST), NOW);
    let keeps = Keeps::on(&mut driven, &Arc::default());
    let mut times = Vec::new();
    for ms in (0..=1_000).step_by(30) {
        driven.play_to_ms(ms);
        let taken = keeps.taken().into_iter();
        times.extend(taken.map(|(market, _)| (market.at.0 - at(9, 29, 0).0) / 1_000_000));
    }
    assert_eq!(times, (0..=9).map(|tenth| tenth * LAP).collect::<Vec<_>>());
}

/// The limit of the owner counts at once.
#[test]
fn a_quote_is_judged_by_the_limit_in_force() {
    let mut driven = Driven::new("limit", day(FIRST), NOW);
    let keeps = Keeps::on(&mut driven, &Arc::default());
    let is_good = |driven: &mut Driven, ms| {
        driven.play_to_ms(ms);
        options(&keeps.last())[0].qualified.is_ok()
    };
    assert!(is_good(&mut driven, 500));
    let in_force = driven.market.in_force.clone();
    in_force.set("md.exec_quote_max_age_ms", SettingValue::Int(250));
    assert!(!is_good(&mut driven, 600));
}

/// 33 §5: a step goes over the end of a minute here. The bar that closed on the way is judged on the
/// market of its own moment, and every tenth of a second on the way comes as it does while the day is
/// played. While the day stands still its clock does too, and nothing comes.
#[test]
fn a_step_gives_every_tenth_of_a_second_and_a_day_that_stands_still_gives_nothing() {
    let quiet = "10 alive\n20 alive\n30 alive\n40 alive\n50 alive";
    let lines = format!("{FIRST}\n{quiet}\n@09:30\n00 SPX 5991\n{quiet}\n@09:31\n02 alive");
    let mut driven = Driven::standing("steps", day(&lines), NOW);
    let keeps = Keeps::on(&mut driven, &Arc::default());
    let moments = || {
        let taken = keeps.taken().into_iter();
        let taken = taken.map(|(market, closed)| {
            assert!(closed.iter().all(|bar| bar.close == market.at));
            (market.at, !closed.is_empty())
        });
        taken.collect::<Vec<_>>()
    };
    while driven.run().time.ts_ns() != at(9, 30, 50) {
        driven.market.drive(Drive::Step);
    }
    assert_eq!(moments().last(), Some(&(at(9, 30, 50), false)));
    // The clock of the computer has not moved, and still no step goes unseen.
    driven.market.drive(Drive::Step);
    let tenths = |tenths: std::ops::RangeInclusive<i64>| {
        let moment = |tenth| TsNs(at(9, 30, 50).0 + tenth * LAP * 1_000_000);
        tenths.map(move |it| (moment(it), it == 100))
    };
    // The step ends at the next message, twelve seconds later.
    // The bar is judged at once, and the tenth of a second comes when no message is left in it.
    let end = [(at(9, 31, 0), false)];
    let expected = tenths(1..=100).chain(end).chain(tenths(101..=120));
    assert!(moments().into_iter().eq(expected));
    driven.market.drive(Drive::Step);
    assert!(moments().into_iter().eq(tenths(121..=130)));
    for _ in 0..3 {
        driven.goes_on(LAP * 1_000_000);
        assert_eq!(moments(), []);
    }
}

/// Takes five seconds of the computer for the snapshot of this number, and ends at another one.
struct Holds {
    clock: Arc<VirtualClock>,
    taken: usize,
    waits_at: usize,
    ends_at: usize,
}

impl Reader for Holds {
    fn plan(&self) -> Arc<Plan> {
        Arc::default()
    }

    fn take(&mut self, _: Arc<MarketSnapshot>, _: Vec<BarClosed>) -> Result<(), RunEnded> {
        self.taken += 1;
        if self.taken == self.waits_at {
            let (now, mono) = (self.clock.ts_ns(), self.clock.mono_ns());
            let long = 5_000_000_000;
            self.clock.set(TsNs(now.0 + long), MonoNs(mono.0 + long));
        }
        if self.taken == self.ends_at {
            return Err(RunEnded { is_wanted: false });
        }
        Ok(())
    }
}

fn held(test: &str, waits_at: usize, ends_at: usize) -> Driven {
    let mut driven = Driven::new(test, day(&format!("{FIRST}\n30 alive")), NOW);
    let reader = Holds {
        clock: Arc::clone(&driven.clock),
        taken: 0,
        waits_at,
        ends_at,
    };
    driven.market.snapshots = Snapshots::new(Some(Box::new(reader)));
    driven
}

/// 33 §5: the day waits for its trades. Afterwards it goes on at the same pace and catches nothing
/// up.
#[test]
fn a_day_that_has_waited_does_not_hurry() {
    let mut driven = held("waits", 4, usize::MAX);
    let ms = |driven: &Driven| (driven.run().time.ts_ns().0 - at(9, 29, 0).0) / 1_000_000;
    driven.goes_on(500_000_000);
    let before = ms(&driven);
    assert!((300..=500).contains(&before), "{before}");
    driven.goes_on(100_000_000);
    driven.goes_on(100_000_000);
    assert!(ms(&driven) <= before + 300, "{}", ms(&driven));
}

/// Nobody could protect a position then, so the market does not play on, and that is seen.
#[test]
fn a_day_whose_trades_have_ended_ends_visibly() {
    let mut driven = held("ends", usize::MAX, 3);
    let lines = logged(|| driven.goes_on(2_000_000_000));
    let why = "ERROR the played day ends, because its signals or its trading core ended";
    assert_eq!(lines, [why]);
    assert!(driven.market.run.is_none());
    assert!(driven.market.player.as_ref().unwrap().playing.is_none());
    let request = InstrumentRequest {
        symbol: "SPX".to_owned(),
    };
    assert_eq!(driven.market.strikes(request).unwrap().strikes.len(), 0);
    let again = logged(|| driven.goes_on(2_000_000_000));
    assert_eq!(again, [""; 0]);
}

/// Nothing is known then, and whoever has the last snapshot hears it at once.
#[test]
fn without_a_run_there_is_no_instrument() {
    let mut driven = Driven::new("lost", day(FIRST), NOW);
    let run = driven.market.run.take();
    let keeps = Keeps::on(&mut driven, &Arc::default());
    let nothing = |market: Arc<MarketSnapshot>| market.instruments.is_empty();
    driven.play_to_ms(0);
    assert!(nothing(keeps.last()));
    driven.market.run = run;
    driven.play_to_ms(100);
    assert!(!nothing(keeps.last()));
    driven.market.run = None;
    driven.play_to_ms(101);
    assert!(nothing(keeps.last()));
    driven.play_to_ms(102);
    assert_eq!(keeps.taken().len(), 0);
}

#[test]
fn an_instrument_says_its_session_and_what_it_has_of_a_chain() {
    let mut held = Held::new();
    let market = snapshot_of(&held);
    let (spx, vix) = (of(&market, SPX), of(&market, VIX));
    let dates = |state: &InstrumentState| {
        let session = state.session.as_ref().map(|it| it.date.to_string());
        (session, state.ended.map(|it| it.to_string()))
    };
    let on = |session: &str, ended: &str| (Some(session.to_owned()), Some(ended.to_owned()));
    assert_eq!(dates(spx), on("20270310", "20270309"));
    assert_eq!(dates(vix), on("20270310", "20270309"));
    assert_eq!(vix.chain, Err(NoChain::AnalyticsOnly));
    assert_eq!(vix.figures, OptionFigures::default());
    assert_eq!(vix.last.unwrap().value.price, "16".parse().unwrap());
    let chain = spx.chain.as_ref().unwrap();
    let registry = &held.books.registry;
    let date = "20270310".parse().unwrap();
    let class = "SPXW".parse().unwrap();
    let series = registry.series(UnderlyingId::Spx, &class, date);
    assert_eq!(*chain.series, series.unwrap());
    let contracts: Vec<_> = chain.contracts.iter().map(|it| &it.contract).collect();
    assert_eq!(contracts, [&contract("5990:C"), &contract("5990:P")]);

    // From the close on the next session counts, and nothing that is listed expires in it.
    held.waits(at(16, 0, 0));
    let market = snapshot_of(&held);
    assert_eq!(dates(of(&market, SPX)), on("20270311", "20270310"));
    let none = Err(NoChain::NoSeriesToday(class));
    assert_eq!(of(&market, SPX).chain, none);

    // The calendar ends.
    let last = registry_end(&held);
    held.waits(last);
    let market = snapshot_of(&held);
    let spx = of(&market, SPX);
    assert_eq!(dates(spx), (None, None));
    let Err(NoChain::CalendarUnknown { from, to }) = &spx.chain else {
        panic!("{:?}", spx.chain);
    };
    let sessions = held.books.registry.sessions(SPX);
    let known: Vec<_> = sessions.map(|it| it.date).collect();
    assert!(*from <= known[0] && known[known.len() - 1] <= *to);
}

fn registry_end(held: &Held) -> TsNs {
    let mut sessions = held.books.registry.sessions(SPX).rev();
    sessions.next().unwrap().regular.close
}

/// A gap in a recording takes the list of the provider with it. Nobody claims then that nothing
/// expires today, and nothing is judged, also not a bar that ended just before.
#[test]
fn while_the_list_is_unknown_the_chain_is_down_and_nothing_fires() {
    let body = json!({
        "kind": "SCANNER", "name": "Always", "catalogue_version": 1, "instrument": "SPX",
        "direction": "CALL", "cooldown_seconds": 60, "price_min": null, "price_max": null,
        "delta_min": null, "delta_max": null,
        "condition": {"group": "ALL", "members": [
            {"type": "price_level", "look_at": "SPX", "time_frame": "1m",
             "relation": "above", "level": "1"},
        ]},
    });
    let plan = plan_of("gap", &[("always", body)]);
    let judge = |held: &mut Held| {
        held.books.go_by(&plan);
        held.books.follow_all();
        let market = snapshot_of(held);
        let mut memory = Memory::since(at(9, 29, 0), &[]).unwrap();
        let bar = held.books.closed.remove(0);
        let scanned = plan.scanners()[0].judge(bar, &market, &mut memory);
        (market, scanned)
    };
    let first_minute = TWO_BUCKETS.split("\n@09:31").next().unwrap();
    let mut held = Held::new();
    held.takes(first_minute);
    held.takes_event(FeedEvent::Alive, at(9, 31, 0));
    let (market, scanned) = judge(&mut held);
    assert_eq!(of(&market, SPX).feed, FeedQuality::Live);
    assert!(matches!(scanned, Scanned::Fired(..)), "{scanned:?}");

    let mut held = Held::new();
    held.takes(first_minute);
    held.takes_event(FeedEvent::Gap, at(9, 31, 0));
    let (market, scanned) = judge(&mut held);
    let spx = of(&market, SPX);
    // The page of the quotes goes on to call the feed live, and that of the chain says DOWN.
    assert_eq!(held.books.quotes.quality(SPX), Some(FeedQuality::Live));
    assert_eq!((spx.feed, options(&market)), (FeedQuality::Down, &[][..]));
    assert!(matches!(scanned, Scanned::NoneHolds(_)), "{scanned:?}");
}

/// The volume of the day and the open interest of the provider, and the ratio that comes from them.
#[test]
fn what_was_traded_and_what_is_open_stand_in_the_snapshot() {
    let market = snapshot_of(&quoted_and_traded());
    // 40,200 dollars of puts to 41,000 of calls, as T-API-116 has it.
    let ratio = of(&market, SPX).figures.put_call;
    assert_eq!(ratio, Some("0.980488".parse().unwrap()));
    let interest = options(&market).iter().map(|it| {
        let interest = it.open_interest.unwrap().value;
        (it.contract.clone(), interest)
    });
    let mut interest: Vec<_> = interest.collect();
    interest.sort_by_key(|(_, interest)| *interest);
    let expected = [
        ("5985:C", 100),
        ("5990:C", 200),
        ("5995:C", 300),
        ("6000:C", 400),
        ("5985:P", 500),
        ("5990:P", 600),
        ("5995:P", 700),
        ("6000:P", 800),
    ];
    assert_eq!(
        interest,
        expected.map(|(it, of)| (contract(it), Qty::new(of)))
    );
}

/// A page that asks before the next snapshot is made finds the bars of the new charts.
#[test]
fn a_new_plan_has_the_bars_of_its_charts_at_once() {
    let mut held = Held::new();
    held.takes(&history());
    held.books.go_by(&shipped_plan("at-once"));
    let key = SeriesKey::Contract(contract("5990:C"));
    let charts: Vec<_> = held.books.charts(&key).cloned().collect();
    let chart = chart(&charts, TimeFrame::Min2);
    assert_eq!((chart.stored_bars, chart.bars.len()), (40, 6));
}

/// A strategy with this number of bars, and its scanner. A `0` stands for one whose "Confirm" is
/// off and that says 50.
fn with_min_bars(test: &str, min_bars: &[u32]) -> Arc<Plan> {
    let call = include_str!("../../../../../content/templates/spx_oss_call_2m.json");
    let own = include_str!("../../../../../content/templates/spx_oss_2m.json");
    let names: Vec<_> = (0..min_bars.len()).map(|at| format!("own_{at}")).collect();
    let mut bodies = vec![("spx_oss_call_2m", template(call))];
    for (name, min_bars) in names.iter().zip(min_bars) {
        let mut body = template(own);
        body["name"] = json!(name);
        body["scanner_ids"] = json!(["spx_oss_call_2m"]);
        body["direction"] = json!("CALL");
        body["vog"]["min_bars"] = json!(min_bars);
        if *min_bars == 0 {
            body["vog"]["min_bars"] = json!(50);
            body["confirm"] = json!({"preset": "OFF", "condition": null});
        }
        bodies.push((name, body));
    }
    plan_of(test, &bodies)
}

/// A history is ready for the strategy that asks for the least, and "Confirm" of each counts its
/// own number.
#[test]
fn the_smallest_number_of_bars_decides_whether_a_history_is_complete() {
    let needs = |plan: &Plan| crate::market_loop::needed::Needs::of(plan).min_bars;
    assert_eq!(needs(&Plan::default()), 200);
    let three = with_min_bars("three", &[210, 60, 300]);
    assert_eq!(needs(&three), 60);
    let two = with_min_bars("two", &[210, 300]);
    assert_eq!(needs(&two), 210);
    // One whose "Confirm" is off never reads its number, so it lowers it for nobody.
    assert_eq!(needs(&with_min_bars("one-off", &[210, 0])), 210);
    assert_eq!(needs(&with_min_bars("all-off", &[0])), 200);

    let mut driven = Driven::new("min-bars", SAMPLE_DAY, NOW);
    let bars = |driven: &Driven| {
        let books = &driven.run().books;
        let key = SeriesKey::Contract(contract("5990:C"));
        let series = books.series(key, TimeFrame::Min2);
        u32::try_from(books.bars.bars(&series).len()).unwrap()
    };
    let has = bars(&driven);
    let keeps = Keeps::on(&mut driven, &with_min_bars("more", &[has + 1]));
    let state = |driven: &mut Driven, ms| {
        driven.play_to_ms(ms);
        options(&keeps.last())
            .iter()
            .find(|it| it.contract == contract("5990:C"))
            .unwrap()
            .history
    };
    assert_eq!(state(&mut driven, 100), HistoryState::ListedLate);
    // A new plan counts from the next lap on.
    keeps.goes_by(&with_min_bars("less", &[has + 1, has]));
    assert_eq!(state(&mut driven, 200), HistoryState::Complete);
}

fn wanted(charts: &[Arc<Chart>]) -> Vec<(TimeFrame, usize, usize)> {
    let charts = charts.iter();
    charts
        .map(|it| (it.series.time_frame, it.bars.len(), it.lines.len()))
        .collect()
}

/// The charts that the plan reads and no other, as deep as it reads them. That of a strike on two
/// minutes is always there, for the record of a Decision.
#[test]
fn the_charts_are_those_of_the_plan_in_force() {
    let mut driven = Driven::new("charts", SAMPLE_DAY, NOW);
    let keeps = Keeps::on(&mut driven, &Arc::default());
    driven.play_to_ms(100);
    let market = keeps.last();
    assert_eq!(wanted(&of(&market, SPX).charts), []);
    let recorded = [(TimeFrame::Min2, 6, 9)];
    assert_eq!(options(&market).len(), 22);
    for option in options(&market) {
        assert_eq!(wanted(&option.charts), recorded);
    }

    let plan = shipped_plan("charts");
    keeps.goes_by(&plan);
    driven.play_to_ms(200);
    let market = keeps.last();
    // The two EMAs of the condition, and the high or the low of the opening range.
    let own = [(TimeFrame::Min5, 1, 2), (TimeFrame::Min15, 1, 1)];
    assert_eq!(wanted(&of(&market, SPX).charts), own);
    let own = [(TimeFrame::Min15, 1, 2)];
    assert_eq!(wanted(&of(&market, VIX).charts), own);
    for option in options(&market) {
        assert_eq!(wanted(&option.charts), recorded);
        let chart = &option.charts[0];
        for line in &chart.lines {
            assert_eq!(line.values.len(), 6);
            assert!(line.values.iter().all(Option::is_some), "{line:?}");
        }
    }
    // The same plan changes nothing.
    driven.play_to_ms(300);
    let again = keeps.last();
    assert!(Arc::ptr_eq(of(&again, VIX), of(&market, VIX)));

    // A rule that compares more bars than the record shows gets them.
    let candles = json!({
        "kind": "SCANNER", "name": "Candles", "catalogue_version": 1, "instrument": "SPX",
        "direction": "CALL", "cooldown_seconds": 60, "price_min": "2.50", "price_max": "5.00",
        "delta_min": "0.10", "delta_max": "0.70",
        "condition": {"group": "ALL", "members": [
            {"type": "ha_candles", "look_at": "OPTION_STRIKE", "time_frame": "2m",
             "n": 2, "m": 9, "colour": "green"},
            {"type": "ema_relation", "look_at": "OPTION_STRIKE", "time_frame": "15m",
             "fast": 8, "slow": 21, "relation": "above"},
        ]},
    });
    keeps.goes_by(&plan_of("candles", &[("candles", candles)]));
    driven.play_to_ms(400);
    let market = keeps.last();
    let own = [(TimeFrame::Min2, 9, 9), (TimeFrame::Min15, 1, 2)];
    assert_eq!(wanted(&options(&market)[0].charts), own);
}

/// How much of the chart is of the current session changes when it begins, and nothing else does.
#[test]
fn the_bars_of_the_session_are_counted_from_its_open() {
    let mut held = Held::new();
    held.takes(&history());
    let key = SeriesKey::Contract(contract("5990:C"));
    let counted = |held: &mut Held| {
        held.books.follow_all();
        let charts: Vec<_> = held.books.charts(&key).cloned().collect();
        let chart = chart(&charts, TimeFrame::Min2);
        (chart.stored_bars, chart.session_bars, chart.current)
    };
    assert_eq!(counted(&mut held), (40, 0, true));
    held.takes(TWO_BUCKETS);
    assert_eq!(counted(&mut held), (41, 1, true));
    held.waits(at(9, 34, 0));
    assert_eq!(counted(&mut held), (41, 1, false));
    // The session is over, and its bars are those of the day before.
    held.waits(at(16, 0, 0));
    assert_eq!(counted(&mut held), (41, 0, false));
}

/// As many bars as before, and one of them has another close.
#[test]
fn a_bar_that_the_provider_corrects_is_new_on_the_chart() {
    let mut held = Held::new();
    held.takes(&history());
    let key = SeriesKey::Contract(contract("5990:C"));
    let shown = |held: &mut Held| {
        held.books.follow_all();
        let charts: Vec<_> = held.books.charts(&key).cloned().collect();
        Arc::clone(chart(&charts, TimeFrame::Min2))
    };
    let before = shown(&mut held);
    let series = held.books.series(key.clone(), TimeFrame::Min2);
    let mut bars = held.books.bars.bars(&series).to_vec();
    let last = bars.last_mut().unwrap();
    last.low = "1.50".parse().unwrap();
    last.close = last.low;
    assert_ne!(last.close, before.bars[0].close);
    let (from, close) = (bars[0].ts, bars[bars.len() - 1].close);
    held.answers(key.clone(), TimeFrame::Min2, from, bars);
    let after = shown(&mut held);
    assert_eq!(after.stored_bars, before.stored_bars);
    assert_eq!(after.bars[0].close, close);
    assert_ne!(after.lines, before.lines);
}

/// No bar closes then that could bring the chart up to the moment.
#[test]
fn a_snapshot_says_that_a_bucket_ended_without_a_bar() {
    let alive = |from: i64| {
        let lines = (from..6).map(|ten| format!("\n{ten}0 alive"));
        lines.collect::<String>()
    };
    let first = TWO_BUCKETS.strip_prefix("@09:29\n").unwrap();
    let after = [alive(1), alive(0)].join("\n@09:33");
    let lines = format!("{FIRST}\n{first}{after}\n@09:34\n00 alive");
    let mut driven = Driven::new("no-bar", day(&lines), NOW);
    let keeps = Keeps::on(&mut driven, &Arc::default());
    let mut at_minute = |minute: i64| {
        driven.play_to(minute * 60);
        driven.play_to_ms(minute * 60_000 + LAP);
        let (market, closed) = keeps.taken().pop().unwrap();
        let chart = &options(&market)[0].charts[0];
        (chart.current, chart.bars[0].ts, closed)
    };
    assert_eq!(at_minute(4), (true, at(9, 30, 0), Vec::new()));
    assert_eq!(at_minute(5), (false, at(9, 30, 0), Vec::new()));
}

/// The charts of the pages go on all the same, and no bar waits for a reader.
#[test]
fn without_a_reader_no_snapshot_is_made() {
    let mut driven = Driven::new("nobody", day(FIRST), NOW);
    driven.play_to(130);
    let snapshots = &driven.market.snapshots;
    assert_eq!(snapshots.due(driven.run().time.ts_ns()), None);
    assert!(snapshots.last.is_none());
    assert_eq!(driven.run().books.closed, []);
}
