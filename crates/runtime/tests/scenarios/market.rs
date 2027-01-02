//! What the market shows in a scenario, and what a strategy proposes on it.

use crate::harness::{pct, px, simulated};
use intellect_core::definition::DefinitionVersion;
use intellect_core::enums::{Book, FeedQuality, Shield, WealthPlan};
use intellect_core::event::{DefinitionId, PlanActivated, PlanMember};
use intellect_core::id::{DecisionId, IdSource, PayloadHash};
use intellect_core::market_types::{
    Chain, FeedEpoch, Greeks, HistoryState, InstrumentState, LastPrice, MarketSnapshot, NoChain,
    OptionFigures, OptionState, Quote, QuoteSide, Timed, Unqualified,
};
use intellect_core::num::Qty;
use intellect_core::rule::TimeFrame;
use intellect_core::scope::{InstrumentId, UnderlyingId};
use intellect_core::signal_types::{
    ConfigReceipt, Decision, EntryBasis, ScannerRef, Signal, SignalOn, StrategyRef,
};
use intellect_core::time::{MonoNs, TsNs};
use market::registry::{Registry, clock_time};
use runtime::config_authority::EffectiveConfig;
use runtime::trading_core::Offer;
use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::sync::Arc;
use trading::risk::intent::PlanStep;
use trading::signal::confirm::ConfirmRules;
use trading::signal::decision::{Arrival, Proposed, Strategy, heard};
use trading::signal::eval::{Catalogue, GateRules, Preset, RuleGate};
use trading::signal::plan::Plan;
use trading::signal::scan::{Memory, OnlyIfRules, TradeWindows};
use trading::signal::select::{EntryRules, ExitRules, StrikeRules, Targets};

pub const SPY: &str = "SPY:SPY:20261228:590:C";
pub const STRATEGY: &str = "spy_oss_2m";
pub const SCANNER: &str = "spy_oss_call_2m";

/// A contract with these prices, which came in now. Without an ask no entry may be sent on it.
pub fn option(contract: &str, bid: &str, ask: Option<&str>, at: TsNs) -> OptionState {
    let side = |price: &str| {
        timed(
            at,
            QuoteSide {
                price: px(price),
                size: Some(Qty::new(1_000)),
            },
        )
    };
    let qualified = match ask {
        Some(_) => Ok(()),
        None => Err(Unqualified::SideMissing),
    };
    OptionState {
        contract: contract.parse().unwrap(),
        quote: Quote {
            bid: Some(side(bid)),
            ask: ask.map(side),
        },
        qualified,
        // The bid is always there.
        bid_qualified: Ok(()),
        last: None,
        greeks: Some(timed(
            at,
            Greeks {
                delta: Some("0.30".parse().unwrap()),
                gamma: None,
                theta: None,
                vega: None,
                iv: None,
            },
        )),
        open_interest: None,
        history: HistoryState::Complete,
        charts: Vec::new(),
    }
}

const fn timed<T: Copy>(at: TsNs, value: T) -> Timed<T> {
    Timed {
        value,
        source_ts: Some(at),
        recv_ts: at,
        epoch: FeedEpoch(1),
        seq: None,
    }
}

/// The option on SPY at this bid, and nothing else.
pub fn spy_at(registry: &Registry, bid: &str, ask: &str, at: TsNs) -> MarketSnapshot {
    let session = registry.session(InstrumentId::Spy, at).unwrap().clone();
    let contract = Arc::new(option(SPY, bid, Some(ask), at));
    let (class, expiry) = (contract.contract.class(), contract.contract.expiry());
    let version = NonZeroU32::MIN;
    let series = registry.series_version(UnderlyingId::Spy, class, expiry, version);
    let spy = InstrumentState {
        instrument: InstrumentId::Spy,
        ended: None,
        session: Some(session),
        feed: FeedQuality::Live,
        quote: Quote::default(),
        last: None,
        charts: Vec::new(),
        chain: Ok(Chain {
            series: Arc::new(series.unwrap()),
            contracts: vec![contract],
        }),
        figures: OptionFigures::default(),
    };
    MarketSnapshot {
        at,
        instruments: vec![Arc::new(spy)],
        is_day_over: false,
    }
}

/// The VIX at this value, which came in now, with its feed in this state. It is read and never
/// traded.
pub fn vix_at(value: &str, feed: FeedQuality, at: TsNs) -> InstrumentState {
    let last = LastPrice {
        price: px(value),
        size: None,
        day_volume: None,
    };
    InstrumentState {
        instrument: InstrumentId::Vix,
        ended: None,
        session: None,
        feed,
        quote: Quote::default(),
        last: Some(Timed {
            value: last,
            source_ts: Some(at),
            recv_ts: at,
            epoch: FeedEpoch(1),
            seq: None,
        }),
        charts: Vec::new(),
        chain: Err(NoChain::AnalyticsOnly),
        figures: OptionFigures::default(),
    }
}

const fn first<T>(id: T) -> (T, DefinitionVersion) {
    (id, DefinitionVersion::FIRST)
}

/// The one strategy with its scanner, and neither is paused.
pub fn plan() -> Plan {
    let strategy = DefinitionId::Strategy(STRATEGY.parse().unwrap());
    plan_of(
        1,
        vec![strategy, DefinitionId::Scanner(SCANNER.parse().unwrap())],
    )
}

/// The plan that follows the archive of the strategy: its scanner runs on alone.
pub fn without_the_strategy() -> Plan {
    plan_of(2, vec![DefinitionId::Scanner(SCANNER.parse().unwrap())])
}

/// The plan that follows the archive of the scanner too: nothing runs.
pub fn nothing() -> Plan {
    plan_of(3, Vec::new())
}

fn plan_of(plan_epoch: u64, ids: Vec<DefinitionId>) -> Plan {
    let members = ids.into_iter().map(first).map(|(id, version)| PlanMember {
        id,
        version,
        paused: false,
    });
    let activated = PlanActivated {
        plan_epoch,
        config_version: 1,
        plan_hash: PayloadHash::of(b"of no meaning here"),
        members: members.collect(),
    };
    Plan::new(Some(activated), Vec::new(), Vec::new())
}

/// What the strategy makes of a signal on the option on SPY whose two-minute bar closes at the
/// moment of this market.
pub fn judge(
    ids: &mut dyn IdSource,
    market: &MarketSnapshot,
    config: &EffectiveConfig,
) -> Result<Proposed, Box<Decision>> {
    let at = market.at;
    let strategy = strategy(config);
    let (id, version) = first(SCANNER.parse().unwrap());
    let signal = Signal {
        scanner: ScannerRef { id, version },
        on: SignalOn::Contract(SPY.parse().unwrap()),
        price: None,
        time_frame: TimeFrame::Min2,
        bar_ts: TsNs(at.0 - 120_000_000_000),
        bar_close: at,
        bar_count: 200,
        conditions: Vec::new(),
        skipped: Vec::new(),
    };
    let arrival = Arrival {
        decision_id: DecisionId::draw(ids, at).unwrap(),
        plan_epoch: Some(1),
        book: Book::Paper,
        trace: Vec::new(),
    };
    let mut memory = Memory::since(TsNs(at.0 - 3_600_000_000_000), &[]).unwrap();
    let mut heard = heard(&signal, [&strategy]);
    heard.next().unwrap().judge(arrival, market, &mut memory)
}
/// What the strategy proposes on this market at its bid. Its hard stop is at 20 % below its entry.
pub fn offer(
    ids: &mut dyn IdSource,
    market: &MarketSnapshot,
    decided: MonoNs,
    config: Arc<EffectiveConfig>,
) -> Box<Offer> {
    let proposed = judge(ids, market, &config);
    Box::new(Offer {
        proposed: proposed.unwrap_or_else(|ended| panic!("{:?}", ended.outcome)),
        decided,
        config,
        account: simulated(),
        risk_pct: None,
        // One of the scenarios has three entries at once.
        max_concurrent: 3,
        holds_to_settlement: false,
        hard_stop: pct("0.20"),
        plan_step: PlanStep::NotConnected,
        wealth_plan: WealthPlan::Wm235k,
    })
}

/// None of its gates looks at anything.
fn strategy(config: &EffectiveConfig) -> Strategy {
    let catalogue = Catalogue::shipped().unwrap();
    let off = || {
        let gate = RuleGate {
            preset: Preset::Off,
            condition: None,
        };
        GateRules::compile(&catalogue, &gate).unwrap()
    };
    let (id, version) = first(STRATEGY.parse().unwrap());
    Strategy {
        strategy: StrategyRef { id, version },
        instrument: UnderlyingId::Spy,
        scanners: vec![SCANNER.parse().unwrap()],
        direction: None,
        windows: TradeWindows::read(&["09:35-15:30".to_owned()], Some("ET"), clock_time).unwrap(),
        cooldown_minutes: 15,
        only_if: OnlyIfRules {
            call: off(),
            put: off(),
        },
        strike: StrikeRules {
            from_signal: true,
            target_delta: pct("0.30"),
        },
        entry: EntryRules {
            basis: EntryBasis::Bid,
            discount: pct("0"),
            timeout_s: 300,
        },
        confirm: ConfirmRules {
            gate: off(),
            bypass: false,
            min_bars: 200,
            max_last_bar_age_min: 10,
            fresh_bars: 8,
            no_go_cooldown_s: 300,
        },
        exit: ExitRules {
            shield: Shield::Rapid,
            targets: Targets::new([None; 4], None, Some(pct("0.25")), None).unwrap(),
        },
        wealth_plan: WealthPlan::Wm235k,
        risk_pct: None,
        max_concurrent: 1,
        holds_to_settlement: false,
        receipt: ConfigReceipt {
            config: config.version(),
            resolved: BTreeMap::new(),
            waiting: Vec::new(),
            adjustments: Vec::new(),
        },
    }
}
