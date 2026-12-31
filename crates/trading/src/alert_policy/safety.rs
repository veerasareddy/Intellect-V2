//! What the safety state has to say (17 §3): a halt, a lock file that was taken away, and a quote
//! that blocks a contract at stake.
use super::{DEGRADED, HALTED, LOCK_LOST, Raise, named, raise};
use intellect_core::contract::ExposureKey;
use intellect_core::trading_types::{AlertScope, HaltCause};

/// The platform is halted by this. The engine asks for it also at a start, where no new record says
/// so.
pub fn halted_by(cause: HaltCause) -> Raise {
    let what = match cause {
        HaltCause::JournalAppendFailures => {
            "Intellect cannot store what it does. Look whether the disk of this computer is full"
        }
        HaltCause::DatabaseIntegrity => {
            "The stored data of Intellect did not pass a check, so records can be wrong or missing"
        }
        HaltCause::EngineHeartbeatAge => {
            "The part of Intellect that trades stood still or has ended, so stops may not run"
        }
        HaltCause::LedgerUnbalancedEntries => {
            "The books of Intellect did not balance, so its figures can be wrong"
        }
    };
    Raise {
        state: Some(cause.to_string()),
        ..raise(
            HALTED,
            AlertScope::Platform,
            format!(
                "Intellect is halted and opens no new trade. {what}. Compare your positions with \
                 the app of your broker. It does not end by itself: when you have found the cause, \
                 press Resume"
            ),
        )
    }
}

/// The lock file under the name of the instance lock is not the one that this process holds (21 §3,
/// ADR-0056). It stays until the next start.
pub fn lock_lost() -> Raise {
    Raise {
        state: Some("instance_lock_lost".to_owned()),
        ..raise(
            LOCK_LOST,
            AlertScope::Platform,
            "The lock file in the data folder of Intellect was deleted or replaced, so a second \
             Intellect could be running on the same data. No new entry is taken until Intellect is \
             started again; stops and exits go on. Look whether another Intellect window is open on \
             this data and close that one, then quit Intellect and open it again when it suits"
                .to_owned(),
        )
    }
}

/// The quote of a contract that holds something or that an order can still fill on is not good
/// enough for an order (16 §7, ADR-0044). `why` is the text of its reason.
pub fn quote_at_stake(exposure: &ExposureKey, why: &str) -> Raise {
    let of = named(Some(exposure));
    Raise {
        state: Some("quote_not_qualified".to_owned()),
        ..raise(
            DEGRADED,
            AlertScope::Exposure(exposure.clone()),
            format!(
                "{of}: {why}. While it lasts Intellect is DEGRADED, so Go Live and an update wait. \
                 Stops and exits go on"
            ),
        )
    }
}
