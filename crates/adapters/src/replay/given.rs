//! What an engine has been given of a day up to a place in it, and so what a request for history
//! needs no bars for (33 §3).

use intellect_core::market_types::{
    BarSeries, FeedEvent, FeedMessage, HistoryRequest, SeriesKey, SideChange,
};
use intellect_core::scope::InstrumentId;
use std::collections::HashMap;
use std::time::Duration;

/// From a moment up to but without another one, in nanoseconds.
struct Span {
    from: i64,
    to: i64,
}

/// The end of the span that reaches farthest, among those that hold a moment.
fn end<'a>(spans: impl IntoIterator<Item = &'a Span>, moment: i64) -> Option<i64> {
    let spans = spans.into_iter();
    let hold = spans.filter(|span| span.from <= moment && moment < span.to);
    hold.map(|span| span.to).max()
}

/// The feed of one instrument.
#[derive(Default)]
struct Feed {
    /// When something came of it for the last time. `None`: nothing yet, or nobody can tell.
    heard: Option<i64>,
    /// The time in which it was connected and not stale.
    live: Vec<Span>,
}

/// What the day holds of one series.
#[derive(Default)]
struct Recorded {
    /// Whether somebody quotes the bid, and the ask.
    sides: [bool; 2],
    spans: Vec<Span>,
}

impl Recorded {
    fn begins(&mut self, now: i64) {
        if self.spans.last().is_none_or(|span| span.to != i64::MAX) {
            let to = i64::MAX;
            self.spans.push(Span { from: now, to });
        }
    }

    fn ends(&mut self, now: i64) {
        if let Some(span) = self.spans.last_mut() {
            span.to = span.to.min(now);
        }
    }
}

pub(super) struct Given {
    stale_after: i64,
    connected: bool,
    now: Option<i64>,
    feeds: HashMap<InstrumentId, Feed>,
    recorded: HashMap<SeriesKey, Recorded>,
    /// The spans of the complete sets of bars. The bars outlast a gap, so these do too.
    sets: HashMap<BarSeries, Vec<Span>>,
}

impl Given {
    pub fn new(stale_after: Duration) -> Self {
        Self {
            stale_after: i64::try_from(stale_after.as_nanos()).unwrap_or(i64::MAX),
            connected: false,
            now: None,
            feeds: HashMap::new(),
            recorded: HashMap::new(),
            sets: HashMap::new(),
        }
    }

    /// The time reaches this moment.
    pub fn goes_on(&mut self, now: i64) {
        let before = self.now.replace(now).unwrap_or(now);
        for feed in self.feeds.values_mut() {
            if now < before {
                // The clock was set back, and nobody can tell how old the last value is.
                feed.heard = None;
            }
            let Some(heard) = feed.heard.filter(|_| self.connected) else {
                continue;
            };
            let to = now.min(heard.saturating_add(self.stale_after));
            match feed.live.last_mut() {
                Some(span) if span.to == before => span.to = span.to.max(to),
                _ if before < to => feed.live.push(Span { from: before, to }),
                _ => {}
            }
        }
    }

    /// A message is given at this moment. A value of a whole state came earlier than that.
    pub fn take(&mut self, message: &FeedMessage, now: i64) {
        self.goes_on(now);
        let came = Some(message.recv_ts.0);
        match &message.event {
            FeedEvent::Connected => self.connected = true,
            FeedEvent::Disconnected => self.connected = false,
            FeedEvent::Gap => {
                self.connected = false;
                for recorded in self.recorded.values_mut() {
                    recorded.sides = [false; 2];
                    recorded.ends(now);
                }
            }
            FeedEvent::Alive => {
                for feed in self.feeds.values_mut() {
                    feed.heard = feed.heard.max(came);
                }
            }
            FeedEvent::Bars {
                series,
                from,
                to,
                complete: true,
                ..
            } => {
                let (from, to) = (from.0, to.0);
                let sets = self.sets.entry(series.clone()).or_default();
                sets.push(Span { from, to });
            }
            event => {
                if let Some(key) = value_of(event) {
                    let feed = self.feeds.entry(instrument(&key)).or_default();
                    feed.heard = feed.heard.max(came);
                    self.record(key, event, now);
                }
            }
        }
    }

    /// The recording of a series begins with a side of its quote or with a last price. It ends when
    /// nobody quotes either side: so it is written when the recorded engine gives a contract up
    /// (10 §9), and from there on it had no message of it.
    fn record(&mut self, key: SeriesKey, event: &FeedEvent, now: i64) {
        let recorded = self.recorded.entry(key).or_default();
        match event {
            FeedEvent::Quote { bid, ask, .. } => {
                for (there, change) in recorded.sides.iter_mut().zip([bid, ask]) {
                    match change {
                        SideChange::Unchanged => {}
                        SideChange::Gone => *there = false,
                        SideChange::Now { .. } => *there = true,
                    }
                }
                if recorded.sides.contains(&true) {
                    recorded.begins(now);
                } else {
                    recorded.ends(now);
                }
            }
            FeedEvent::Last { .. } => recorded.begins(now),
            _ => {}
        }
    }

    /// Whether the complete sets of the series and the time in which the engine had its messages
    /// cover the span together.
    pub fn covers(&self, request: &HistoryRequest) -> bool {
        let key = &request.series.key;
        let sets = self.sets.get(&request.series);
        let feed = self.feeds.get(&instrument(key));
        let recorded = self.recorded.get(key);
        let mut reached = request.from.0;
        while reached < request.to.0 {
            let set = end(sets.into_iter().flatten(), reached);
            let live = end(feed.iter().flat_map(|it| &it.live), reached);
            let recorded = end(recorded.iter().flat_map(|it| &it.spans), reached);
            let had = live
                .zip(recorded)
                .map(|(live, recorded)| live.min(recorded));
            let Some(next) = set.or(had) else {
                return false;
            };
            reached = next;
        }
        true
    }
}

/// The series that a value is of. `None`: the message brings no value.
pub(super) fn value_of(event: &FeedEvent) -> Option<SeriesKey> {
    match event {
        FeedEvent::Quote { key, .. } | FeedEvent::Last { key, .. } => Some(key.clone()),
        FeedEvent::Greeks { contract, .. } | FeedEvent::OpenInterest { contract, .. } => {
            Some(SeriesKey::Contract(contract.clone()))
        }
        FeedEvent::Connected
        | FeedEvent::Disconnected
        | FeedEvent::Alive
        | FeedEvent::Gap
        | FeedEvent::Chain { .. }
        | FeedEvent::Bars { .. }
        | FeedEvent::HistoryFailed { .. } => None,
    }
}

/// The one whose feed a series belongs to.
fn instrument(key: &SeriesKey) -> InstrumentId {
    match key {
        SeriesKey::Contract(contract) => contract.underlying().into(),
        SeriesKey::Instrument(instrument) => *instrument,
    }
}
