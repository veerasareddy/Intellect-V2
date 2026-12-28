//! The target of a trade: whether its policy asks for one, and its price (13 §1, REQ-A-020).

use crate::account::ledger::Allocation;
use intellect_core::config::SettingValue;
use intellect_core::num::{Pct, Px};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::signal_types::Adjustment;
use intellect_core::trading_types::Management;

/// The price of a target, before and after it was put onto a step of the contract.
pub(in crate::account) struct Target {
    pub(in crate::account) exact: Px,
    pub(in crate::account) price: Px,
}

/// The target so much above the entry price of a trade, up to the next step (REQ-A-020). `None`
/// without an entry price above zero. Nobody sells for nothing, so the lowest target is one step.
pub(in crate::account) fn target_at(share: &Allocation, pct: Pct) -> Option<Target> {
    let paid = share.entry_vwap().filter(|paid| paid.micros() > 0)?;
    let exact = above(paid, pct)?;
    let price = share.series.tick_grid.up(exact.max(Px::from_micros(1)))?;
    Some(Target { exact, price })
}

/// Whether a policy asks for a target sell (13 §1).
pub(in crate::account) const fn is_protected(management: &Management) -> bool {
    match management {
        Management::SystemManaged { .. } | Management::ProtectionOnly { .. } => true,
        Management::UserManaged { target_pct } => target_pct.is_some(),
        Management::Unresolved => false,
    }
}

/// The percentage that the trade itself names for its target.
pub(in crate::account) const fn own_target(share: &Allocation) -> Option<Pct> {
    target_in(&share.management)
}

pub(in crate::account) const fn target_in(management: &Management) -> Option<Pct> {
    match management {
        Management::SystemManaged { target_pct, .. }
        | Management::ProtectionOnly { target_pct, .. }
        | Management::UserManaged { target_pct } => *target_pct,
        Management::Unresolved => None,
    }
}

/// Why no target can be placed when the trade names none (REQ-A-020).
pub(in crate::account) fn no_target(contract: String) -> Reason {
    let contract = EvidenceValue::Text(contract);
    Reason::new(ReasonCode::TargetProvenanceBroken, [("contract", contract)])
}

impl Target {
    pub(super) fn adjustment(&self) -> Adjustment {
        Adjustment {
            field: "target_px".to_owned(),
            configured: SettingValue::Px(self.exact),
            applied: SettingValue::Px(self.price),
            reason_code: ReasonCode::AdjustedToTick,
        }
    }
}

/// The price that is so much above another one, and not a part of a micro-dollar below that.
pub fn above(paid: Px, pct: Pct) -> Option<Px> {
    const ONE: i128 = 1_000_000;
    let exact = i128::from(paid.micros()) * (ONE + i128::from(pct.micros()));
    let price = -(-exact).div_euclid(ONE);
    i64::try_from(price).ok().map(Px::from_micros)
}
