//! Journal and projections in `intellect.db`, bar cache in `market.db`, recorder files, emergency
//! log, migrations, backups.
//!
//! May depend on: `core` (04 §3).

#![forbid(unsafe_code)]
// The lints do not reach doc tests by themselves.
#![doc(test(attr(forbid(unsafe_code))))]
#![cfg_attr(test, allow(clippy::float_arithmetic))]

pub mod boot;
pub mod checks;
pub mod copy;
pub mod disk;
pub mod emergency;
pub mod instance;
pub mod journal;
pub mod market_db;
#[cfg(feature = "measure")]
pub mod measure;
pub mod open;
pub mod paths;
mod projection;
pub mod read;
pub mod rebuild;
pub mod recording;
#[cfg(any(test, feature = "sql-for-tests"))]
pub mod sql_for_tests;
