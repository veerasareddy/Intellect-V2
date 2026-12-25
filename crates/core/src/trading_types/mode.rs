//! The modes of the platform, the state of a venue, and what a stop leaves open (08 §Platform mode,
//! 08 §Venue connection, 16, 19 §4).

use super::order::OrderState;
use crate::contract::{ContractId, ExposureKey};
use crate::enums::{Side, closed_enum};
use crate::id::OrderId;
use crate::num::Qty;
use crate::scope::AccountRef;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::num::NonZeroU32;

closed_enum! {
    PlatformMode {
        Booting = "BOOTING",
        Replaying = "REPLAYING",
        Reconciling = "RECONCILING",
        Ready = "READY",
        ExitOnly = "EXIT_ONLY",
        Halted = "HALTED",
        ShuttingDown = "SHUTTING_DOWN",
    }
}

closed_enum! {
    /// Where a manual order goes: to the broker account of its environment, or to the simulator.
    ManualRoute { Account = "ACCOUNT", Sim = "SIM" }
}

closed_enum! {
    /// The invariants that halt the platform (20). No other one may.
    HaltCause {
        JournalAppendFailures = "journal_append_failures",
        DatabaseIntegrity = "database_integrity",
        EngineHeartbeatAge = "engine_heartbeat_age",
        LedgerUnbalancedEntries = "ledger_unbalanced_entries",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VenueState {
    Disconnected {
        /// The venue refused the sign-in (T-FSM-078).
        sign_in_refused: bool,
    },
    Connecting,
    Authenticated,
    Syncing,
    ProtectionSweep,
    Ready,
    Degraded,
    Down,
}

/// The name of the state, without what it holds.
impl fmt::Display for VenueState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Disconnected { .. } => "DISCONNECTED",
            Self::Connecting => "CONNECTING",
            Self::Authenticated => "AUTHENTICATED",
            Self::Syncing => "SYNCING",
            Self::ProtectionSweep => "PROTECTION_SWEEP",
            Self::Ready => "READY",
            Self::Degraded => "DEGRADED",
            Self::Down => "DOWN",
        })
    }
}

/// A position that is open when the app is about to end.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionAtStop {
    pub position: ExposureKey,
    /// Plus is long, minus is short.
    pub qty: Qty,
    pub simulated: bool,
    pub protection: StopProtection,
}

closed_enum! {
    /// What covers a position when the app has ended.
    StopProtection {
        /// An order for the whole quantity rests at the broker.
        AtBroker = "AT_BROKER",
        /// It is simulated, so everything ends with the app.
        WithEngine = "WITH_ENGINE",
        ExitRuns = "EXIT_RUNS",
        LegExposed = "LEG_EXPOSED",
        AwaitsSettlement = "AWAITS_SETTLEMENT",
        /// Nothing covers the whole quantity.
        Unprotected = "NONE",
    }
}

/// An order that can still fill when the app is about to end.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenOrderAtStop {
    pub order_id: OrderId,
    pub account: AccountRef,
    pub contract: ContractId,
    pub side: Side,
    /// What has not filled.
    pub open_qty: NonZeroU32,
    pub simulated: bool,
    pub state: OrderState,
    pub at_stop: OrderAtStop,
}

closed_enum! {
    /// What becomes of an order when the app ends.
    OrderAtStop {
        Cancelled = "CANCELLED",
        /// It reduces risk and rests at the broker.
        Stays = "STAYS",
        /// It is simulated.
        Ends = "ENDS",
        /// It is UNKNOWN or in its late-fill watch.
        MayFill = "MAY_FILL",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_halt_has_one_of_the_four_causes_of_20() {
        let spec = include_str!("../../../../docs/spec/quality/20-invariants.md");
        let halting = |line: &&str| line.starts_with("| `") && line.contains("| HALT |");
        let rows = spec.lines().filter(halting);
        let causes = rows.map(|line| line.split('`').nth(1).unwrap().parse::<HaltCause>());
        let four = [
            HaltCause::JournalAppendFailures,
            HaltCause::DatabaseIntegrity,
            HaltCause::EngineHeartbeatAge,
            HaltCause::LedgerUnbalancedEntries,
        ];
        assert_eq!(causes.collect::<Vec<_>>(), four.map(Ok));
    }
}
