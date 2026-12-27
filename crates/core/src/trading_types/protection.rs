//! What protects an open quantity and what ends it: protection, the shield and the stop ladder (08,
//! 13 §2 to §5c).

use super::order::OrderMark;
use crate::enums::closed_enum;
use crate::id::OrderId;
use crate::num::Px;
use crate::reason::Reason;
use crate::time::TsNs;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Where the protection of one allocation stands (08 §Protection).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProtectionState {
    /// Nothing is required.
    None,
    Obligated {
        /// What stands in the way of an order (T-FSM-045). `None`: nothing, it goes out now.
        waits_for: Option<Reason>,
    },
    Placing,
    Covered,
    Gap {
        /// As in `Obligated`.
        waits_for: Option<Reason>,
    },
    /// The old order is being ended, and its successor waits for that.
    Replacing,
    OverlapDetected,
    /// The quick tries are used up.
    SlowRetry {
        /// The order that failed. Its own record says why.
        after: OrderId,
        /// `None` when nothing has set a time for it.
        next_try: Option<TsNs>,
    },
    /// The venue rejects such an order for good. Only other terms lead on.
    CannotPlace {
        after: OrderId,
    },
    /// The stop ladder owns the exit.
    ExitMode,
}

/// The name of the state, without what it holds.
impl fmt::Display for ProtectionState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::None => "NONE",
            Self::Obligated { .. } => "OBLIGATED",
            Self::Placing => "PLACING",
            Self::Covered => "COVERED",
            Self::Gap { .. } => "GAP",
            Self::Replacing => "REPLACING",
            Self::OverlapDetected => "OVERLAP_DETECTED",
            Self::SlowRetry { .. } => "SLOW_RETRY",
            Self::CannotPlace { .. } => "CANNOT_PLACE",
            Self::ExitMode => "EXIT_MODE",
        })
    }
}

/// The price that the target sell has to have now, and what decided it (13 §2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesiredTarget {
    pub price: Px,
    pub mark: OrderMark,
}

closed_enum! {
    /// The rules that exit a position. Each is the mark of the same name (13 §2).
    StopExit {
        HardStop = "HARD_STOP",
        MaxHold = "MAX_HOLD",
        StaleSellRescue = "STALE_SELL_RESCUE",
        LiquidationWindow = "LIQUIDATION_WINDOW",
    }
}

/// The exits of one allocation that stand: decided and not ended (13 §5c).
///
/// A stop exit or a flatten ends a limit exit that was ordered before it. So a limit exit beside
/// one of them is the newer of the two, also after a restart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandingExits {
    pub stop: Option<StopExit>,
    /// The owner's flatten.
    pub flatten: bool,
    /// The price of the owner's limit exit, while its order still waits and while it works.
    pub limit_exit: Option<Px>,
}

closed_enum! {
    /// Where the shield of a trade stands (08 §Shield).
    ShieldState {
        Armed = "ARMED",
        /// The time stop has fired at a profit, which is locked.
        TimeStopGreen = "TIME_STOP_GREEN",
        TimeStopRed = "TIME_STOP_RED",
        Extended = "EXTENDED",
        SoftStopDone = "SOFT_STOP_DONE",
        ExtensionLossDone = "EXTENSION_LOSS_DONE",
        Exiting = "EXITING",
    }
}

closed_enum! {
    /// Where the price came from that a shield was judged at. The first one there is wins (13 §4).
    StopPriceSource {
        FreshBid = "FRESH_BID",
        Mark = "MARK",
        StaleBid = "STALE_BID",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StopPrice {
    pub price: Px,
    pub source: StopPriceSource,
}

/// The highest and the lowest price that a shield has seen since the entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Excursion {
    pub max: Px,
    pub min: Px,
}

closed_enum! {
    /// The steps of a stop ladder (08 §Stop ladder).
    LadderStep {
        Rung0 = "RUNG0",
        Rung1 = "RUNG1",
        Rung2 = "RUNG2",
        Rung3 = "RUNG3",
        Market = "MKT",
        RoundPause = "ROUND_PAUSE",
        OwnerOrder = "OWNER_ORDER",
    }
}

/// Where the ladder of one exit stands. It lives in memory only: after a restart the exit is
/// decided anew (07 §6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LadderState {
    /// Every sell that can still fill is ended first.
    Clearing {
        next: LadderStep,
    },
    At(LadderStep),
    /// Something stands in the way that the exit cannot end by itself (13 §5).
    Held {
        next: LadderStep,
        cause: Reason,
    },
    /// The venue rejects the exit for good. Only the liquidation window or the owner leads on.
    Ended,
    Done,
}

/// The name of the state, without what it holds.
impl fmt::Display for LadderState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Clearing { .. } => f.write_str("CLEARING"),
            Self::At(step) => step.fmt(f),
            Self::Held { .. } => f.write_str("HELD"),
            Self::Ended => f.write_str("ENDED"),
            Self::Done => f.write_str("DONE"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reason::ReasonCode;

    #[test]
    fn a_rule_that_exits_has_the_name_of_its_mark() {
        for stop in [
            StopExit::HardStop,
            StopExit::MaxHold,
            StopExit::StaleSellRescue,
            StopExit::LiquidationWindow,
        ] {
            assert!(stop.to_string().parse::<OrderMark>().is_ok(), "{stop}");
        }
    }

    /// 19 §4 lists what a position shows of its exit, and a finished exit shows nothing.
    #[test]
    fn a_ladder_has_the_names_of_08() {
        let next = LadderStep::Rung0;
        let cause = Reason::new(ReasonCode::HaltedResumeRequired, []);
        let states = [
            LadderState::Clearing { next },
            LadderState::At(LadderStep::Rung0),
            LadderState::At(LadderStep::Rung1),
            LadderState::At(LadderStep::Rung2),
            LadderState::At(LadderStep::Rung3),
            LadderState::At(LadderStep::Market),
            LadderState::At(LadderStep::RoundPause),
            LadderState::Held { next, cause },
            LadderState::At(LadderStep::OwnerOrder),
            LadderState::Ended,
            LadderState::Done,
        ];
        let names = "CLEARING RUNG0 RUNG1 RUNG2 RUNG3 MKT ROUND_PAUSE HELD OWNER_ORDER ENDED DONE";
        let names: Vec<_> = names.split(' ').collect();
        assert_eq!(states.map(|state| state.to_string()).as_slice(), names);
        let spec = include_str!("../../../../docs/spec/trading/08-state-machines.md");
        let ladder = spec
            .split("### ")
            .find(|part| part.starts_with("Stop ladder"));
        for name in names {
            assert!(ladder.unwrap().contains(&format!("| {name}")), "{name}");
        }
    }
}
