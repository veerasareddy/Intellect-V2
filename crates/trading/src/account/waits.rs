//! What the wiring lends an account of its configuration for the time it waits.

use std::time::Duration;

/// The settings that say how long the account waits.
#[derive(Clone, Copy, Debug)]
pub struct Waits {
    /// `venue.{venue}.ack_timeout_ms`.
    pub ack_timeout: Duration,
    /// `protection.replace_gap_max_ms`.
    pub replace_gap: Duration,
    /// `mode.fee_final_timeout_min`.
    pub fee_report: Duration,
    /// `order.unknown_min_settle_s`.
    pub unknown_min_settle: Duration,
    /// `expiry.settlement_report_timeout_h`.
    pub settlement_report: Duration,
    /// `venue.reconcile_interval_s`.
    pub reconcile: Duration,
}
