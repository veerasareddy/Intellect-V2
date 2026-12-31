//! Wiring: supervisor, ModeController, ConfigAuthority, recovery, scheduler, Doctor, updater, alert
//! workers. The backtest runner: the same wiring with the replay feed, the SimBroker and a virtual
//! clock. Library for `desktop`, and the headless binary.
//!
//! May depend on: all the other engine crates (04 §3).

#![forbid(unsafe_code)]
// The lints do not reach doc tests by themselves.
#![doc(test(attr(forbid(unsafe_code))))]
#![cfg_attr(test, allow(clippy::float_arithmetic))]

// The tests of this crate include `memory_store` by its path too, so it names the crate as they do.
#[cfg(any(test, feature = "contract-suite"))]
extern crate self as runtime;

pub mod boot;
pub mod config_authority;
// With `test` the gate also checks it as a module of this library.
#[cfg(any(test, feature = "contract-suite"))]
pub mod contract_suite;
pub mod definitions;
pub mod engine;
mod failure;
mod health;
mod integrity;
mod invariants;
pub mod log;
mod market_loop;
#[cfg(feature = "measure")]
pub mod measure;
#[cfg(any(test, feature = "contract-suite"))]
pub mod memory_store;
pub mod mode_controller;
mod notify;
pub mod owner;
mod owner_commands;
pub mod player;
mod preview;
mod publisher;
pub mod run_modes;
mod sessions;
mod signals;
mod stop;
mod studio;
mod trades;
pub mod trading_core;
mod watchdog;
