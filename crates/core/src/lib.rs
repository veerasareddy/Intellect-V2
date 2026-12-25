#![forbid(unsafe_code)]
// The lints do not reach doc tests by themselves.
#![doc(test(attr(forbid(unsafe_code))))]
#![cfg_attr(test, allow(clippy::float_arithmetic))]

pub mod config;
pub mod contract;
pub mod definition;
pub mod enums;
pub mod event;
pub mod id;
pub mod num;
pub mod reason;
pub mod rule;
pub mod scope;
mod stored;
pub mod time;
pub mod trading_types;
