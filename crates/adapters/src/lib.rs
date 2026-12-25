//! `ExecutionVenue` and `MarketFeed` traits; `ibkr`, `tastytrade` (includes the DXLink stream),
//! `sim` (SimBroker and the one fill model), `replay` (recorded data as a feed), `messaging`
//! (Telegram, SMTP).
//!
//! May depend on: `core` (04 §3).

#![forbid(unsafe_code)]
// The lints do not reach doc tests by themselves.
#![doc(test(attr(forbid(unsafe_code))))]
#![cfg_attr(test, allow(clippy::float_arithmetic))]

pub mod feed;
pub mod replay;
pub mod sim;
pub mod venue;
