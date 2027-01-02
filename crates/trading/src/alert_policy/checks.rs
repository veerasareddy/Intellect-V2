//! What the checks of the engine itself tell the owner: the invariants of 20 that no record says,
//! and Doctor (25 §9).

use super::{DEGRADED, DOCTOR, FLUSH_LAG, Key, LATENCY, LOCK_LOST, Raise, named, raise};
use intellect_core::contract::ExposureKey;
use intellect_core::trading_types::AlertScope;

/// Which part of Intellect was checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checked {
    /// Its books. None of these checks says that trading has paused.
    Books,
    /// How long a record takes until it is stored.
    Journal,
    /// How long an order takes on its way.
    Pace,
    Doctor,
    /// The free space of the disk is at the critical limit, or not measured, and so no new entry is
    /// taken (17 §3, ADR-0058).
    DiskFails,
}

impl Checked {
    const fn key(self) -> Key {
        match self {
            Self::Books => DEGRADED,
            Self::Journal => FLUSH_LAG,
            Self::Pace => LATENCY,
            Self::Doctor | Self::DiskFails => DOCTOR,
        }
    }
}

/// Whether a check names this state. It is over as soon as the checks do not name it any more.
pub fn is_checked(key: &str) -> bool {
    [DEGRADED, FLUSH_LAG, LATENCY, DOCTOR, LOCK_LOST]
        .iter()
        .any(|of| of.name == key)
}

/// `check` is the name of the check, `found` a sentence of what it found, and `weight` is higher
/// the worse it is.
pub fn of_a_check(
    checked: Checked,
    check: &str,
    exposure: Option<&ExposureKey>,
    found: &str,
    weight: u64,
) -> Raise {
    let next = match checked {
        Checked::Books => {
            "This check repairs nothing. Compare your positions and orders with the app of your \
             broker"
        }
        Checked::Journal => {
            "Orders leave later than they should, because each waits for its record. Look whether \
             the disk of this computer is full or busy"
        }
        Checked::Pace => {
            "Stops and exits go on. Look whether this computer is busy with something else"
        }
        Checked::Doctor => "Trading goes on as before. Doctor in Diagnostics checks it again",
        Checked::DiskFails => {
            "No new trade is opened, and stops and exits go on. Doctor in Diagnostics checks it \
             again"
        }
    };
    let (of, scope) = match exposure {
        Some(exposure) => (
            format!("{}: ", named(Some(exposure))),
            AlertScope::Exposure(exposure.clone()),
        ),
        None => (String::new(), AlertScope::Platform),
    };
    Raise {
        state: Some(check.to_owned()),
        weight,
        ..raise(checked.key(), scope, format!("{of}{found}. {next}"))
    }
}
