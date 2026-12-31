//! The scenarios of 26 §2, each in the running core and written as its row says it.
//!
//! 104 and 107 go through the sign-in and a played day, so they run on the whole engine (`install`).
//! 57, 58 and 67 are about the Studio and stand in `src/definitions/tests/scenarios.rs`. 102 is about
//! the kill switch and stands in `src/mode_controller/tests/blocks.rs`.

#![cfg(test)]
#![forbid(unsafe_code)]

mod archive;
mod crash;
mod facts;
mod harness;
mod install;
mod ladder;
mod line;
mod market;
mod measure;
mod owner_exit;
mod protection;
mod reconcile;
mod risk;
mod safety;
mod sample_day;
mod sell_bound;
mod shield;
mod sign_in;
mod window;
