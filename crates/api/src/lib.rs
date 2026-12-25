//! The UI contract: command, query and event types, generated to TypeScript; read models over the
//! projections. No transport.
//!
//! May depend on: `core`, `storage` (read side) (04 §3).

#![forbid(unsafe_code)]
// The lints do not reach doc tests by themselves.
#![doc(test(attr(forbid(unsafe_code))))]
#![cfg_attr(test, allow(clippy::float_arithmetic))]

pub mod contract;
pub mod contract_version;
pub mod envelope;
pub mod ops;
pub mod read;
pub mod types;
