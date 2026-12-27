//! What the journal keeps about a trade: its plan, its state, its positions and what protects them
//! (08 §Trade cycle, §Protection, §Shield).

use crate::contract::AllocationId;
use crate::enums::{Book, Structure};
use crate::id::TradeId;
use crate::num::{Px, Qty};
use crate::reason::Reason;
use crate::scope::{AccountRef, ExecKey, UnderlyingId};
use crate::signal_types::Adjustment;
use crate::trading_types::{
    DesiredTarget, Excursion, Lot, Management, ProtectionState, ShieldState, StandingExits,
    StopPrice, TradeSource, TradeState,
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
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TradeStateChanged {
    pub trade_id: TradeId,
    pub state: TradeState,
}

/// The share of a trade in an exposure is opened or changed: its quantity, its lots or who manages
/// it. That the management of a position changed is said here, and by the cancel with which the owner
/// takes a position over, `CancelCause::OwnerTakesOver`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AllocationChanged {
    pub allocation: AllocationId,
    pub management: Management,
    /// The sum of what remains of its lots: plus is long, minus is short.
    pub open_qty: Qty,
    /// Of what is open, the mean of the prices that count (09 §3). It is shown, and the owner's limit
    /// exit in percent counts from it. The target and the stops count from the mean of everything
    /// that was bought (13 §4). `None` while nothing is open, and when no such price is known.
    pub avg_cost: Option<Px>,
    /// The lots that were opened or changed, each as it is now. A lot is never left out because it
    /// is closed. A position that came without its executions has none.
    pub lots: Vec<Lot>,
    /// The execution that did it. `None` when it was a decision, or the broker's position alone.
    pub execution: Option<ExecKey>,
}

/// The protection of an allocation, or the exits that stand for it, are other than before.
///
/// The three quantities are those of 13 §1. Up to version 2 of the payload the next slow try always
/// has a time.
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
    /// What this change worked out other than configured, such as a price put onto its tick
    /// (REQ-CFG-010). One that an earlier record of the trade has is not repeated.
    pub adjustments: Vec<Adjustment>,
    /// `SELL_OVERLAP` with every sell that can still fill, from the moment the excess rule (13 §1)
    /// finds too many until each one that it ends is dead. The alerts name the sells from it.
    /// Version 1 of the payload ends before it.
    pub overlap: Option<Reason>,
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
    /// As in `ProtectionChanged`: a hard stop level that is not valid gives way to another (13 §4),
    /// and a profit lock keeps the price that the soft stop would have lowered.
    pub adjustments: Vec<Adjustment>,
    /// Whether the excursion has every price since the entry. After a restart it can lack those
    /// that came after the last record. Version 1 of the payload ends before it.
    pub excursion_is_whole: bool,
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::config::SettingValue;
    use crate::definition::DefinitionVersion;
    use crate::enums::{Shield, WealthPlan};
    use crate::event::Event;
    use crate::event::samples::{
        account, decision_id, exec, exposure, order_id, px, reason, trade_id,
    };
    use crate::num::Pct;
    use crate::reason::ReasonCode;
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
                wealth_plan: WealthPlan::Wm235k,
            },
            management: Management::SystemManaged {
                shield: Shield::Rapid,
                target_pct: Some(Pct::from_micros(30_000)),
            },
            instrument: UnderlyingId::Spx,
            structure: Structure::Single,
            config_version: 12,
            vix_at_entry: Some(px(1_625)),
        }
    }

    pub fn samples() -> Vec<(Event, &'static str)> {
        let allocation = || AllocationId {
            exposure: exposure(),
            trade_id: trade_id(),
        };
        let manual = TradePlanned {
            source: TradeSource::Manual {
                decision_id: decision_id(),
                wealth_plan: Some(WealthPlan::Wm232k),
            },
            ..planned()
        };
        let imported = TradePlanned {
            continuation_of: Some(trade_id()),
            source: TradeSource::External,
            management: Management::Unresolved,
            instrument: UnderlyingId::Qqq,
            vix_at_entry: None,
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
                cost: Some(px(400)),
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
        let adjusted = |field: &str, configured, applied| Adjustment {
            field: field.to_owned(),
            configured,
            applied,
            reason_code: ReasonCode::OutOfScope,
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
            adjustments: vec![adjusted(
                "target_px",
                SettingValue::Px(px(412)),
                SettingValue::Px(px(420)),
            )],
            overlap: None,
        };
        let retried = ProtectionChanged {
            state: ProtectionState::SlowRetry {
                after: order_id(),
                next_try: Some(TsNs(2_000_000_000)),
            },
            working_qty: 50,
            executable_sell_qty: 120,
            desired: None,
            exits: StandingExits {
                stop: Some(StopExit::LiquidationWindow),
                flatten: true,
                limit_exit: Some(px(410)),
            },
            adjustments: vec![],
            overlap: Some(reason()),
            ..covered.clone()
        };
        let open = |state| {
            Event::ProtectionChanged(ProtectionChanged {
                state,
                overlap: None,
                ..retried.clone()
            })
        };
        let waits_for = Some(reason());
        let shield = |state, judged_at, excursion, adjustments| {
            Event::ShieldStateChanged(ShieldStateChanged {
                trade_id: trade_id(),
                state,
                judged_at,
                excursion,
                adjustments,
                excursion_is_whole: true,
            })
        };
        let level = adjusted(
            "hard_stop_pct",
            SettingValue::Pct(Pct::from_micros(1_500_000)),
            SettingValue::Pct(Pct::from_micros(200_000)),
        );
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
                 02000001e0d40300000c01a0d2bf0f",
            ),
            (
                Event::TradePlanned(manual),
                "019b76daa87b7f5a875ca9ea93f1ed010e73696d3a70617065723a53494d31010001019b76daa87b\
                 7f5a875ca9ea93f1ed030101000001e0d40300000c01a0d2bf0f",
            ),
            (
                Event::TradePlanned(imported),
                "019b76daa87b7f5a875ca9ea93f1ed010e73696d3a70617065723a53494d310101019b76daa87b7f\
                 5a875ca9ea93f1ed01020302000c00",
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
                 723a53494d31024531019003ac020180a4e80380a8d6b907010e73696d3a70617065723a53494d31\
                 02453201",
            ),
            (
                Event::AllocationChanged(taken_over),
                "0e73696d3a70617065723a53494d310018535058573a5350583a32303236313131323a353930303a\
                 43019b76daa87b7f5a875ca9ea93f1ed010100ac020180a4e8030000",
            ),
            (
                Event::ProtectionChanged(covered),
                "0e73696d3a70617065723a53494d310018535058573a5350583a32303236313131323a353930303a\
                 43019b76daa87b7f5a875ca9ea93f1ed0103c801c801c8010180d980040000000001097461726765\
                 745f70780380f7f6030380d980040c4f55545f4f465f53434f504500",
            ),
            (
                open(ProtectionState::Gap { waits_for }),
                "0e73696d3a70617065723a53494d310018535058573a5350583a32303236313131323a353930303a\
                 43019b76daa87b7f5a875ca9ea93f1ed0104011648414c5445445f524553554d455f524551554952\
                 4544010b68616c745f726561736f6e001264617461626173655f696e74656772697479c801327800\
                 01030101c0bef4030000",
            ),
            (
                open(ProtectionState::CannotPlace { after: order_id() }),
                "0e73696d3a70617065723a53494d310018535058573a5350583a32303236313131323a353930303a\
                 43019b76daa87b7f5a875ca9ea93f1ed0108019b76daa87b7f5a875ca9ea93f1ed02c80132780001\
                 030101c0bef4030000",
            ),
            (
                open(ProtectionState::SlowRetry {
                    after: order_id(),
                    next_try: None,
                }),
                "0e73696d3a70617065723a53494d310018535058573a5350583a32303236313131323a353930303a\
                 43019b76daa87b7f5a875ca9ea93f1ed0107019b76daa87b7f5a875ca9ea93f1ed0200c801327800\
                 01030101c0bef4030000",
            ),
            (
                Event::ProtectionChanged(retried),
                "0e73696d3a70617065723a53494d310018535058573a5350583a32303236313131323a353930303a\
                 43019b76daa87b7f5a875ca9ea93f1ed0107019b76daa87b7f5a875ca9ea93f1ed020180d0acf30e\
                 c80132780001030101c0bef40300011648414c5445445f524553554d455f5245515549524544010b\
                 68616c745f726561736f6e001264617461626173655f696e74656772697479",
            ),
            (
                shield(ShieldState::Armed, None, None, vec![level]),
                "019b76daa87b7f5a875ca9ea93f1ed01000000010d686172645f73746f705f70637402c08db70102\
                 80b5180c4f55545f4f465f53434f504501",
            ),
            (
                shield(
                    ShieldState::Exiting,
                    Some(stop_price),
                    Some(excursion),
                    vec![],
                ),
                "019b76daa87b7f5a875ca9ea93f1ed01060180d086030101e0cbfa0380d086030001",
            ),
        ]
    }
}
