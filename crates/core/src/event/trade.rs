//! What the journal keeps about a trade: its plan, its state, its positions and what protects them
//! (08 §Trade cycle, §Protection, §Shield).

use crate::contract::AllocationId;
use crate::enums::{Book, Structure};
use crate::id::TradeId;
use crate::num::{Px, Qty};
use crate::scope::{AccountRef, ExecKey, UnderlyingId};
use crate::trading_types::{
    DesiredTarget, Excursion, Lot, Management, ProtectionState, ShieldState, StandingExits,
    StopPrice, TradeSource, TradeState, WealthPlan,
};
use serde::{Deserialize, Serialize};

/// A trade exists, before its order. What it names here never changes, except its management.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TradePlanned {
    pub trade_id: TradeId,
    pub account: AccountRef,
    pub book: Book,
    /// The finished trade whose late execution opened this one (T-FSM-139, T-FSM-313).
    pub continuation_of: Option<TradeId>,
    pub source: TradeSource,
    pub management: Management,
    pub instrument: UnderlyingId,
    pub structure: Structure,
    /// The number of the configuration version in force.
    pub config_version: u64,
    /// The VIX at the entry decision. `None` when it had no live value then, and when the engine
    /// decided no entry (ADR-0040).
    pub vix_at_entry: Option<Px>,
    pub wealth_plan: Option<WealthPlan>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TradeStateChanged {
    pub trade_id: TradeId,
    pub state: TradeState,
}

/// The share of a trade in an exposure is opened or changed: its quantity, its lots or who manages
/// it. Only this record says that the management of a position changed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AllocationChanged {
    pub allocation: AllocationId,
    pub management: Management,
    /// The sum of what remains of its lots: plus is long, minus is short.
    pub open_qty: Qty,
    /// `None` while nothing is open, and when the cost of the position is not known.
    pub avg_cost: Option<Px>,
    /// The lots that were opened or changed, each as it is now. A lot is never left out because it
    /// is closed. A position that came without its executions has none.
    pub lots: Vec<Lot>,
    /// The execution that did it. `None` when it was a decision, or the broker's position alone.
    pub execution: Option<ExecKey>,
}

/// The protection of an allocation, or the exits that stand for it, are other than before.
///
/// The three quantities are those of 13 §1.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtectionChanged {
    pub allocation: AllocationId,
    pub state: ProtectionState,
    pub required_qty: u32,
    pub working_qty: u32,
    pub executable_sell_qty: u32,
    /// `None` when no target sell is wanted, and when none can be worked out.
    pub desired: Option<DesiredTarget>,
    pub exits: StandingExits,
}

/// The shield of a trade is armed, or one of its rules has fired. Which shield that is stands in
/// the trade.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShieldStateChanged {
    pub trade_id: TradeId,
    pub state: ShieldState,
    /// `None` when the rule looks at no price, as the maximum hold does.
    pub judged_at: Option<StopPrice>,
    /// `None` until a first price was seen.
    pub excursion: Option<Excursion>,
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::definition::DefinitionVersion;
    use crate::enums::Shield;
    use crate::event::Event;
    use crate::event::samples::{
        account, decision_id, exec, exposure, order_id, px, reason, trade_id,
    };
    use crate::num::Pct;
    use crate::signal_types::{ScannerRef, StrategyRef};
    use crate::time::TsNs;
    use crate::trading_types::{OrderMark, StopExit, StopPriceSource};

    fn planned() -> TradePlanned {
        let version = DefinitionVersion::new(3).unwrap();
        TradePlanned {
            trade_id: trade_id(),
            account: account(),
            book: Book::Paper,
            continuation_of: None,
            source: TradeSource::Strategy {
                strategy: StrategyRef {
                    id: "spx_oss_2m".parse().unwrap(),
                    version,
                },
                scanner: ScannerRef {
                    id: "spx_oss_call_2m".parse().unwrap(),
                    version,
                },
                plan_epoch: 7,
                decision_id: decision_id(),
            },
            management: Management::SystemManaged {
                shield: Shield::Rapid,
                target_pct: Some(Pct::from_micros(30_000)),
            },
            instrument: UnderlyingId::Spx,
            structure: Structure::Single,
            config_version: 12,
            vix_at_entry: Some(px(1_625)),
            wealth_plan: Some(WealthPlan::Wm235k),
        }
    }

    pub fn samples() -> Vec<(Event, &'static str)> {
        let allocation = || AllocationId {
            exposure: exposure(),
            trade_id: trade_id(),
        };
        let imported = TradePlanned {
            continuation_of: Some(trade_id()),
            source: TradeSource::External,
            management: Management::Unresolved,
            instrument: UnderlyingId::Qqq,
            vix_at_entry: None,
            wealth_plan: None,
            ..planned()
        };
        let state = |state| {
            let trade_id = trade_id();
            Event::TradeStateChanged(TradeStateChanged { trade_id, state })
        };
        let reduced = AllocationChanged {
            allocation: allocation(),
            management: Management::ProtectionOnly {
                shield: Shield::Day,
                target_pct: Some(Pct::from_micros(30_000)),
            },
            open_qty: Qty::new(150),
            avg_cost: Some(px(400)),
            lots: vec![Lot {
                opened_by: exec("E1"),
                qty_open: Qty::new(200),
                qty_remaining: Qty::new(150),
                cost: px(400),
                opened_ts: TsNs(1_000_000_000),
            }],
            execution: Some(exec("E2")),
        };
        let taken_over = AllocationChanged {
            management: Management::UserManaged { target_pct: None },
            lots: vec![],
            execution: None,
            ..reduced.clone()
        };
        let covered = ProtectionChanged {
            allocation: allocation(),
            state: ProtectionState::Covered,
            required_qty: 200,
            working_qty: 200,
            executable_sell_qty: 200,
            desired: Some(DesiredTarget {
                price: px(420),
                mark: OrderMark::FillProtection,
            }),
            exits: StandingExits::default(),
        };
        let retried = ProtectionChanged {
            state: ProtectionState::SlowRetry {
                after: order_id(),
                next_try: TsNs(2_000_000_000),
            },
            working_qty: 50,
            executable_sell_qty: 120,
            desired: None,
            exits: StandingExits {
                stop: Some(StopExit::LiquidationWindow),
                flatten: true,
                limit_exit: Some(px(410)),
            },
            ..covered.clone()
        };
        let shield = |state, judged_at, excursion| {
            Event::ShieldStateChanged(ShieldStateChanged {
                trade_id: trade_id(),
                state,
                judged_at,
                excursion,
            })
        };
        let stop_price = StopPrice {
            price: px(320),
            source: StopPriceSource::Mark,
        };
        let excursion = Excursion {
            max: px(415),
            min: px(320),
        };
        vec![
            (
                Event::TradePlanned(planned()),
                "019b76daa87b7f5a875ca9ea93f1ed010e73696d3a70617065723a53494d310100000a7370785f6f\
                 73735f326d030f7370785f6f73735f63616c6c5f326d0307019b76daa87b7f5a875ca9ea93f1ed03\
                 000001e0d40300000c01a0d2bf0f0102",
            ),
            (
                Event::TradePlanned(imported),
                "019b76daa87b7f5a875ca9ea93f1ed010e73696d3a70617065723a53494d310101019b76daa87b7f\
                 5a875ca9ea93f1ed01020302000c0000",
            ),
            (
                state(TradeState::Open),
                "019b76daa87b7f5a875ca9ea93f1ed0102",
            ),
            (
                state(TradeState::Abandoned(Some(reason()))),
                "019b76daa87b7f5a875ca9ea93f1ed0108011648414c5445445f524553554d455f52455155495245\
                 44010b68616c745f726561736f6e001264617461626173655f696e74656772697479",
            ),
            (
                Event::AllocationChanged(reduced),
                "0e73696d3a70617065723a53494d310018535058573a5350583a32303236313131323a353930303a\
                 43019b76daa87b7f5a875ca9ea93f1ed01020101e0d403ac020180a4e803010e73696d3a70617065\
                 723a53494d31024531019003ac0280a4e80380a8d6b907010e73696d3a70617065723a53494d3102\
                 453201",
            ),
            (
                Event::AllocationChanged(taken_over),
                "0e73696d3a70617065723a53494d310018535058573a5350583a32303236313131323a353930303a\
                 43019b76daa87b7f5a875ca9ea93f1ed010100ac020180a4e8030000",
            ),
            (
                Event::ProtectionChanged(covered),
                "0e73696d3a70617065723a53494d310018535058573a5350583a32303236313131323a353930303a\
                 43019b76daa87b7f5a875ca9ea93f1ed0103c801c801c8010180d9800400000000",
            ),
            (
                Event::ProtectionChanged(retried),
                "0e73696d3a70617065723a53494d310018535058573a5350583a32303236313131323a353930303a\
                 43019b76daa87b7f5a875ca9ea93f1ed0107019b76daa87b7f5a875ca9ea93f1ed0280d0acf30ec8\
                 0132780001030101c0bef403",
            ),
            (
                shield(ShieldState::Armed, None, None),
                "019b76daa87b7f5a875ca9ea93f1ed01000000",
            ),
            (
                shield(ShieldState::Exiting, Some(stop_price), Some(excursion)),
                "019b76daa87b7f5a875ca9ea93f1ed01060180d086030101e0cbfa0380d08603",
            ),
        ]
    }
}
