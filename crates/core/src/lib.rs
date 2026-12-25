#![forbid(unsafe_code)]
// The lints do not reach doc tests by themselves.
#![doc(test(attr(forbid(unsafe_code))))]
#![cfg_attr(test, allow(clippy::float_arithmetic))]

pub mod calendar;
pub mod config;
pub mod contract;
pub mod definition;
pub mod enums;
pub mod event;
pub mod fees;
pub mod id;
pub mod market_types;
pub mod num;
pub mod reason;
pub mod rule;
pub mod scope;
pub mod signal_types;
mod stored;
pub mod time;
pub mod trading_types;
