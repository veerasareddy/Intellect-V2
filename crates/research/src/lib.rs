//! Statistics, reports and the study workflow over the journals and recordings a run produced.
//! Holds no wiring and starts no engine.
//!
//! May depend on: `core`, `market`, `storage` (04 §3).

#![forbid(unsafe_code)]
// The lints do not reach doc tests by themselves.
#![doc(test(attr(forbid(unsafe_code))))]
#![cfg_attr(test, allow(clippy::float_arithmetic))]
