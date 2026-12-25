//! `MarketFeed`: the one way in for market data, live or replayed (04 §3, 33 §3).
//!
//! The engine asks a feed for its messages; a feed calls nobody. What it can do it declares, and
//! the engine checks that before it asks (REQ-A-031). A feed never makes up what is missing.

use intellect_core::market_types::{FeedCapabilities, FeedMessage, HistoryRequest, SeriesKey};
use intellect_core::scope::UnderlyingId;
use std::error::Error;
use std::fmt;
use std::time::Duration;

/// Why a feed refused what it was asked for. The connection goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FeedError {
    /// Its declaration does not hold this.
    Unsupported,
    /// More series than `max_series`. None of the call is subscribed.
    TooManySeries { max: u32 },
    /// The provider, or the file of a replay, does not have it.
    UnknownSeries(SeriesKey),
}

impl fmt::Display for FeedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => f.write_str("the feed does not declare this capability"),
            Self::TooManySeries { max } => write!(f, "the feed sends at most {max} series"),
            Self::UnknownSeries(key) => write!(f, "the feed does not have {key}"),
        }
    }
}

impl Error for FeedError {}

/// What [`MarketFeed::next`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    Message(FeedMessage),
    /// Nothing came within the wait.
    Nothing,
    /// There will be nothing more: a replay has reached its end.
    Ended,
}

/// One connection to a provider, or one recording. It counts its epochs itself.
///
/// While the connection lives, something of each subscribed instrument comes at least every two
/// seconds: a value, or `FeedEvent::Alive`. A quote that has not changed since then is only as good
/// as this sign, and without it no entry is allowed (11 §3).
pub trait MarketFeed: Send {
    fn capabilities(&self) -> &FeedCapabilities;

    /// Adds these series to those it sends. One that is sent already stays as it is, and so does
    /// the epoch.
    fn subscribe(&mut self, keys: &[SeriesKey]) -> Result<(), FeedError>;

    /// Ends these series. One that is not sent is passed over.
    fn unsubscribe(&mut self, keys: &[SeriesKey]);

    /// Asks which contracts are listed. The answer is a `FeedEvent::Chain`.
    fn request_chain(&mut self, underlying: UnderlyingId) -> Result<(), FeedError>;

    /// Asks for past bars. The answer is `FeedEvent::Bars`, the last one `complete`, or
    /// `FeedEvent::HistoryFailed`, each with the span of the request.
    fn request_history(&mut self, request: HistoryRequest) -> Result<(), FeedError>;

    /// The next message, in the order in which they came. A live feed waits for one up to
    /// `longest`; a replay never waits.
    fn next(&mut self, longest: Duration) -> Next;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The engine chooses the feed when it runs, so the trait must work without the type behind it.
    #[test]
    fn the_engine_can_hold_any_feed() {
        let feeds: [Option<Box<dyn MarketFeed>>; 1] = [None];
        assert!(feeds[0].is_none());
    }

    #[test]
    fn a_refusal_says_what_is_missing() {
        for (error, text) in [
            (
                FeedError::Unsupported,
                "the feed does not declare this capability",
            ),
            (
                FeedError::TooManySeries { max: 100 },
                "the feed sends at most 100 series",
            ),
            (
                FeedError::UnknownSeries("SPY:SPY:20261112:590:P".parse().unwrap()),
                "the feed does not have SPY:SPY:20261112:590:P",
            ),
        ] {
            assert_eq!(error.to_string(), text);
        }
    }
}
