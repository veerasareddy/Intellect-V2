//! `signal` (the evaluator, scanners, strategy gates, VOG, strike selection, proposals; pure),
//! `risk` (the RiskAuthority: sizing, rails, reservations, approval), `account` (AccountAuthority:
//! orders, protection, shields, ladder, ledger, closure, receipts, reconciliation, Spread Desk),
//! `wealth` (tracker and projection; reads the ledger) and `alert_policy` (pure).
//!
//! May depend on: `core`, `market` (snapshot types only) (04 §3).

#![forbid(unsafe_code)]
// The lints do not reach doc tests by themselves.
#![doc(test(attr(forbid(unsafe_code))))]
#![cfg_attr(test, allow(clippy::float_arithmetic))]

pub mod account;
pub mod alert_policy;
pub mod risk;
pub mod signal;
