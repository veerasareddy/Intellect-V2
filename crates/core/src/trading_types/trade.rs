//! A trade: where it came from, who manages it and where it stands (05 §4, 08 §Trade cycle, 13 §6).

use crate::enums::{ManagementPolicy, Shield, TradeOrigin, WealthPlan};
use crate::id::DecisionId;
use crate::num::Pct;
use crate::reason::Reason;
use crate::signal_types::{ScannerRef, StrategyRef};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Who opened a trade, with what is known about it only then. A trade that continues another one has
/// the source of that one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TradeSource {
    Strategy {
        strategy: StrategyRef,
        scanner: ScannerRef,
        /// The evaluation plan in force. Nothing compares it (10 §3).
        plan_epoch: u64,
        decision_id: DecisionId,
        /// The plan of the lane. A lane always has one.
        wealth_plan: WealthPlan,
    },
    Manual {
        decision_id: DecisionId,
        /// The choice of the ticket. `None`: the owner chose no plan.
        wealth_plan: Option<WealthPlan>,
    },
    /// The broker reported a position that no trade owned (REQ-A-023).
    External,
}

impl TradeSource {
    pub const fn origin(&self) -> TradeOrigin {
        match self {
            Self::Strategy { .. } => TradeOrigin::Strategy,
            Self::Manual { .. } => TradeOrigin::Manual,
            Self::External => TradeOrigin::External,
        }
    }

    /// The plan that the trade counts toward (15 §4).
    pub const fn wealth_plan(&self) -> Option<WealthPlan> {
        match self {
            Self::Strategy { wealth_plan, .. } => Some(*wealth_plan),
            Self::Manual { wealth_plan, .. } => *wealth_plan,
            Self::External => None,
        }
    }
}

/// Who manages a position, with what the engine needs for its own part (13 §6).
///
/// The target is the one of the entry and is never read from the configuration again. When a
/// policy that protects has none, no target sell is placed (REQ-A-020).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Management {
    SystemManaged {
        shield: Shield,
        target_pct: Option<Pct>,
    },
    /// The engine places a target sell only while the owner has TRG on. `None`: TRG is off.
    UserManaged {
        target_pct: Option<Pct>,
    },
    ProtectionOnly {
        shield: Shield,
        target_pct: Option<Pct>,
    },
    Unresolved,
}

impl Management {
    pub const fn policy(&self) -> ManagementPolicy {
        match self {
            Self::SystemManaged { .. } => ManagementPolicy::SystemManaged,
            Self::UserManaged { .. } => ManagementPolicy::UserManaged,
            Self::ProtectionOnly { .. } => ManagementPolicy::ProtectionOnly,
            Self::Unresolved => ManagementPolicy::Unresolved,
        }
    }
}

/// Where a trade stands (08 §Trade cycle). RECONCILING is no state: it lies over one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TradeState {
    Planned,
    EntryWorking,
    Open,
    Exiting,
    /// Nothing is held, but an entry order can still fill.
    FlatEntryWorking,
    FlatPendingFinal,
    ExpiryPendingSettlement,
    ClosedFinal,
    /// With the reason when the entry was never sent. `None`: it was sent and ended without a fill,
    /// and the record of the order says how.
    Abandoned(Option<Reason>),
}

/// The name of the state, without what it holds.
impl fmt::Display for TradeState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Planned => "PLANNED",
            Self::EntryWorking => "ENTRY_WORKING",
            Self::Open => "OPEN",
            Self::Exiting => "EXITING",
            Self::FlatEntryWorking => "FLAT_ENTRY_WORKING",
            Self::FlatPendingFinal => "FLAT_PENDING_FINAL",
            Self::ExpiryPendingSettlement => "EXPIRY_PENDING_SETTLEMENT",
            Self::ClosedFinal => "CLOSED_FINAL",
            Self::Abandoned(_) => "ABANDONED",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definition::DefinitionVersion;

    #[test]
    fn the_management_and_the_source_name_the_values_of_05() {
        let target_pct = Some(Pct::from_micros(30_000));
        let shield = Shield::Day;
        for (management, policy) in [
            (
                Management::SystemManaged { shield, target_pct },
                "SYSTEM_MANAGED",
            ),
            (Management::UserManaged { target_pct }, "USER_MANAGED"),
            (
                Management::ProtectionOnly { shield, target_pct },
                "PROTECTION_ONLY",
            ),
            (Management::Unresolved, "UNRESOLVED"),
        ] {
            assert_eq!(management.policy().to_string(), policy);
        }
        let id = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc5_u128.to_be_bytes();
        let decision_id = DecisionId::from_bytes(id).unwrap();
        let version = DefinitionVersion::FIRST;
        let strategy = TradeSource::Strategy {
            strategy: StrategyRef {
                id: "spx_oss_2m".parse().unwrap(),
                version,
            },
            scanner: ScannerRef {
                id: "spx_oss_call_2m".parse().unwrap(),
                version,
            },
            plan_epoch: 7,
            decision_id,
            wealth_plan: WealthPlan::Wm235k,
        };
        let manual = |wealth_plan| TradeSource::Manual {
            decision_id,
            wealth_plan,
        };
        let chosen = Some(WealthPlan::Wm2310k);
        for (source, origin, plan) in [
            (strategy, "STRATEGY", Some(WealthPlan::Wm235k)),
            (manual(chosen), "MANUAL", chosen),
            (manual(None), "MANUAL", None),
            (TradeSource::External, "EXTERNAL", None),
        ] {
            assert_eq!(source.origin().to_string(), origin);
            assert_eq!(source.wealth_plan(), plan);
        }
    }
}
