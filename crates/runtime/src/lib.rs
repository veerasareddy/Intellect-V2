//! Wiring: supervisor, ModeController, ConfigAuthority, recovery, scheduler, Doctor, updater, alert
//! workers. The backtest runner: the same wiring with the replay feed, the SimBroker and a virtual
//! clock. Library for `desktop`, and the headless binary.
//!
//! May depend on: all the other engine crates (04 §3).

#![forbid(unsafe_code)]
// The lints do not reach doc tests by themselves.
#![doc(test(attr(forbid(unsafe_code))))]
#![cfg_attr(test, allow(clippy::float_arithmetic))]

pub mod config_authority;
pub mod engine;
pub mod log;
