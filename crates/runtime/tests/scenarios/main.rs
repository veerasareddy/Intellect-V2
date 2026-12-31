//! The scenarios of 26 §2, each in the running core and written as its row says it.
//!
//! 57, 58 and 67 are about the Studio and stand in `src/definitions/tests/scenarios.rs`.

#![cfg(test)]
#![forbid(unsafe_code)]

mod archive;
mod crash;
mod facts;
mod harness;
mod ladder;
mod line;
mod market;
mod measure;
mod owner_exit;
mod protection;
mod reconcile;
mod risk;
mod sell_bound;
mod shield;
mod window;
