//! MarketHub: quote book, chains, bars with price basis, the one indicator library, option
//! intelligence, VIX regime, history planning.
//!
//! May depend on: `core` (04 §3).

#![forbid(unsafe_code)]
// The lints do not reach doc tests by themselves.
#![doc(test(attr(forbid(unsafe_code))))]
#![cfg_attr(test, allow(clippy::float_arithmetic))]

pub mod bars;
pub mod indicators;
pub mod intelligence;
pub mod quotes;
pub mod registry;
