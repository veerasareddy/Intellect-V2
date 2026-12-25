//! What an engine has been given of a day up to a place in it, and so what a request for history
//! needs no bars for (33 §3).

use intellect_core::market_types::{
    BarSeries, FeedEpoch, FeedEvent, FeedMessage, HistoryRequest, PriceBasis, SeriesKey, SideChange,
};
use intellect_core::scope::InstrumentId;
use std::collections::HashMap;
use std::mem;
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
struct Feed {
    instrument: InstrumentId,
    /// When its data came for the last time, and at first when the day began.
    heard: i64,
    /// Nothing has come since it became stale.
    silent: bool,
    /// How many valid prices of the instrument in a row begin a stretch.
    needed: u32,
    /// How many have come since the last break.
    valid: u32,
    /// Whether the contracts are there. The VIX has none.
    listed: bool,
    /// Whether the last stretch goes on.
    runs: bool,
    /// The stretches in which the engine took its prices.
    live: Vec<Span>,
}

impl Feed {
    fn new(instrument: InstrumentId, now: i64) -> Self {
        Self {
            instrument,
            heard: now,
            silent: false,
            needed: 1,
            valid: 0,
            listed: instrument == InstrumentId::Vix,
            runs: false,
            live: Vec::new(),
        }
    }

    /// What came until now says nothing about what follows.
    fn breaks(&mut self) {
        (self.valid, self.runs) = (0, false);
    }

    fn goes_on(&mut self, now: i64, stale_after: i64) {
        if self.runs
            && let Some(span) = self.live.last_mut()
        {
            span.to = now.min(self.heard.saturating_add(stale_after));
        }
        if apart(self.heard, now) > stale_after {
            (self.silent, self.needed) = (true, 3);
            self.breaks();
        }
    }

    /// A sign of life came. The one that ends a silence is not counted.
    fn hears(&mut self, message: &FeedMessage, now: i64) {
        if apart(message.recv_ts.0, now) <= apart(self.heard, now) {
            self.heard = message.recv_ts.0;
        }
        if mem::take(&mut self.silent) {
            return;
        }
        match valid_price(&message.event, self.instrument) {
            Some(true) => self.valid = self.valid.saturating_add(1),
            Some(false) => self.valid = 0,
            None => {}
        }
    }

    fn begins(&mut self, now: i64) {
        if !self.runs && self.listed && self.valid >= self.needed {
            (self.runs, self.needed) = (true, 1);
            self.live.push(Span { from: now, to: now });
        }
    }
}

fn apart(a: i64, b: i64) -> i64 {
    a.saturating_sub(b).saturating_abs()
}

/// Whether a message gives the instrument a valid price. `None`: it says nothing of its price. The
/// quote book completes a quote of one side with what it holds of the other. Here such a quote counts
/// as not valid, so a stretch never begins too early.
fn valid_price(event: &FeedEvent, instrument: InstrumentId) -> Option<bool> {
    let own = |key: &SeriesKey| *key == SeriesKey::Instrument(instrument);
    match event {
        FeedEvent::Last { key, last, .. } if own(key) => Some(last.price.micros() > 0),
        FeedEvent::Quote { key, bid, ask } if own(key) => Some(match (bid, ask) {
            (SideChange::Now { side: bid, .. }, SideChange::Now { side: ask, .. }) => {
                bid.price.micros() > 0 && bid.price <= ask.price
            }
            _ => false,
        }),
        _ => None,
    }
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

/// It counts the connection, its breaks and the stretches between them as the quote book of the engine
/// does (08): a stretch begins with a valid price of the instrument, after a silence with the third
/// one, and not before its contracts are listed. Until then the engine builds no bars, and a request
/// for this time would be called complete while its bars have a hole.
pub(super) struct Given {
    stale_after: i64,
    /// The newest one that a message has named.
    pub epoch: FeedEpoch,
    /// `Some(false)`: the connection was lost in this epoch, and only a later one connects again.
    /// `None`: nobody has said yet that it stands.
    stands: Option<bool>,
    now: i64,
    feeds: Vec<Feed>,
    recorded: HashMap<SeriesKey, Recorded>,
    /// The spans of the complete sets of bars. The bars outlast a gap, so these do too.
    sets: HashMap<BarSeries, Vec<Span>>,
}

impl Given {
    /// The day begins at this moment, with these instruments.
    pub fn new(instruments: &[InstrumentId], now: i64, stale_after: Duration) -> Self {
        Self {
            stale_after: i64::try_from(stale_after.as_nanos()).unwrap_or(i64::MAX),
            epoch: FeedEpoch(0),
            stands: None,
            now,
            feeds: instruments.iter().map(|it| Feed::new(*it, now)).collect(),
            recorded: HashMap::new(),
            sets: HashMap::new(),
        }
    }

    /// The time reaches this moment.
    pub fn goes_on(&mut self, now: i64) {
        // When the clock was set back, nobody can tell how old the last value is.
        if now < mem::replace(&mut self.now, now) {
            self.feeds.iter_mut().for_each(Feed::breaks);
        }
        for feed in &mut self.feeds {
            feed.goes_on(now, self.stale_after);
        }
    }

    /// What a message says of the connection.
    fn connect(&mut self, message: &FeedMessage) {
        let stood = (self.epoch, self.stands);
        if self.epoch < message.epoch || message.event == FeedEvent::Gap {
            self.epoch = self.epoch.max(message.epoch);
            self.stands = None;
        }
        // The state after a gap has values of an earlier epoch.
        let current = message.epoch == self.epoch;
        match message.event {
            FeedEvent::Connected if current => {
                self.stands.get_or_insert(true);
            }
            FeedEvent::Disconnected if current => self.stands = Some(false),
            _ => {}
        }
        if stood != (self.epoch, self.stands) {
            self.feeds.iter_mut().for_each(Feed::breaks);
        }
    }

    /// A message is given at this moment. A value of a whole state came earlier than that.
    pub fn take(&mut self, message: &FeedMessage, now: i64) {
        self.goes_on(now);
        self.connect(message);
        let value = value_of(&message.event);
        let of = value.as_ref().map(instrument);
        // Without a connection, from an epoch before, and when it is old, it shows nothing of the
        // present.
        let shows = self.stands == Some(true)
            && message.epoch == self.epoch
            && apart(message.recv_ts.0, now) <= self.stale_after;
        for feed in &mut self.feeds {
            if shows && (message.event == FeedEvent::Alive || of == Some(feed.instrument)) {
                feed.hears(message, now);
            }
            match &message.event {
                FeedEvent::Gap => feed.listed = feed.instrument == InstrumentId::Vix,
                FeedEvent::Chain { underlying, .. } => {
                    feed.listed |= feed.instrument == InstrumentId::from(*underlying);
                }
                _ => {}
            }
            feed.begins(now);
        }
        match &message.event {
            FeedEvent::Gap => {
                for recorded in self.recorded.values_mut() {
                    recorded.sides = [false; 2];
                    recorded.ends(now);
                }
            }
            FeedEvent::Bars {
                series,
                from,
                to,
                complete: true,
                ..
            } => {
                // Nobody has bars of a time that has not come.
                let (from, to) = (from.0, to.0.min(message.recv_ts.0));
                let sets = self.sets.entry(series.clone()).or_default();
                sets.push(Span { from, to });
            }
            event => {
                if let Some(key) = value {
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
    ///
    /// Where one stretch of that time ends and the next begins something may be missing, even when
    /// they touch. So the next one counts only when a set reaches up to there. No message brings a
    /// mark, so of marks the engine had none.
    pub fn covers(&self, request: &HistoryRequest) -> bool {
        let BarSeries { key, basis, .. } = &request.series;
        let sets = || self.sets.get(&request.series).into_iter().flatten();
        let feed = self
            .feeds
            .iter()
            .find(|it| it.instrument == instrument(key));
        let recorded = self.recorded.get(key);
        let mut reached = request.from.0;
        while reached < request.to.0 {
            let live = end(feed.iter().flat_map(|it| &it.live), reached);
            let recorded = end(recorded.iter().flat_map(|it| &it.spans), reached);
            let had = live.zip(recorded);
            let had = had.map(|(live, recorded)| live.min(recorded));
            let counts = *basis != PriceBasis::Mark
                && (reached == request.from.0
                    || sets().any(|set| set.from < reached && reached <= set.to));
            let Some(next) = end(sets(), reached).or(had.filter(|_| counts)) else {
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
