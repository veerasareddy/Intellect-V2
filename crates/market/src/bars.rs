//! The bars of every series that the engine follows, and what is known of the history of a contract
//! (11 §4, §4a; 08, Option history).
//!
//! A bar is built from the messages of its own time frame, and never from shorter bars. Only a
//! bucket that was seen whole gives one: the feed was LIVE without a break from its open to its
//! end. For any other bucket the bar of the provider stands, when it comes, and until then the
//! series has a hole.
//!
//! The caller keeps an order, so that a replay gives the bars of the live session:
//! [`BarBook::advance`] with the time at which a message was received, then the quote book takes the
//! message in, then [`BarBook::apply`]. When no message waits, it calls `advance` with the time of
//! the clock, and only then that of the quote book.

mod grid;
mod retention;

#[cfg(test)]
mod tests;

pub use retention::Retention;

use crate::quotes::{FeedLimits, QuoteBook, Stretch, instrument, qualified};
use crate::registry::Registry;
use grid::{Bucket, Grid, Phase};
use intellect_core::calendar::Span;
use intellect_core::contract::ContractId;
use intellect_core::enums::BarOrigin;
use intellect_core::market_types::{
    Bar, BarSeries, FeedEpoch, FeedEvent, FeedMessage, HistoryState, PriceBasis, Provider,
    SeriesKey, SideChange,
};
use intellect_core::num::{Carried, Px, Qty, fraction};
use intellect_core::rule::TimeFrame;
use intellect_core::scope::InstrumentId;
use intellect_core::time::TsNs;
use std::collections::HashMap;
use std::mem;
use std::sync::Arc;
use std::time::Duration;

/// The settings that decide whether a price may enter a bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarLimits {
    pub feed: FeedLimits,
    /// `md.exec_quote_max_age_ms` (18).
    pub quote_max_age: Duration,
}

/// The bars of the provider in use, and those of others beside them, each series by itself. The
/// market thread owns it (REQ-A-003).
#[derive(Debug)]
pub struct BarBook {
    provider: Provider,
    registry: Arc<Registry>,
    retention: Retention,
    followed: HashMap<SeriesKey, Vec<Series>>,
    /// The stretch in which the feed of each instrument is LIVE, as it was seen last.
    feeds: [(InstrumentId, Option<Stretch>); 4],
    /// No bucket ends before this moment, so most messages need no look at the series.
    next_end: TsNs,
}

impl BarBook {
    pub fn new(provider: Provider, registry: Arc<Registry>, retention: Retention) -> Self {
        use InstrumentId::{Qqq, Spx, Spy, Vix};
        Self {
            provider,
            registry,
            retention,
            followed: HashMap::new(),
            feeds: [Spx, Spy, Qqq, Vix].map(|id| (id, None)),
            next_end: TsNs(i64::MAX),
        }
    }

    /// Begins a series with the bars that are stored of it, the oldest first. A bucket without a
    /// stored bar is a hole until the provider says otherwise.
    pub fn follow(&mut self, series: BarSeries, stored: &[Bar], now: TsNs) {
        if self.series(&series).is_some() {
            return;
        }
        let id = instrument(&series.key);
        let grid = Grid::new(Arc::clone(&self.registry), &series);
        let mut new = Series {
            shown: series.provider == self.provider && series.basis != PriceBasis::Mark,
            series,
            bucket: grid.next(now),
            grid,
            bars: Vec::new(),
            whole: Vec::new(),
            oldest: None,
            current: false,
            off_grid: false,
            since: None,
            running: None,
            arrived: false,
            count: None,
            count_at_open: None,
        };
        new.sees_all_from(self.live(id).map(|_| now));
        new.moves_window(&self.retention);
        new.take(stored, now, false);
        // What was stored says nothing of the grid of an answer.
        new.off_grid = false;
        if let Some(bucket) = new.bucket {
            self.next_end = TsNs(self.next_end.0.min(bucket.end.0));
        }
        let of_key = self.followed.entry(new.series.key.clone()).or_default();
        of_key.push(new);
    }

    /// Forgets every series of the contract or the instrument.
    pub fn unfollow(&mut self, key: &SeriesKey) {
        self.followed.remove(key);
    }

    /// Time goes on. Gives the bars that have closed, to be stored, in no order of the series.
    ///
    /// Each bucket is judged at the moment at which it ended and not at the time of the call, so
    /// the bars are the same however often this is called.
    pub fn advance(
        &mut self,
        now: TsNs,
        quotes: &QuoteBook,
        limits: &BarLimits,
    ) -> Vec<(BarSeries, Vec<Bar>)> {
        let mut closed = Vec::new();
        if self.next_end.0 <= now.0 {
            let mut next_end = i64::MAX;
            for series in self.followed.values_mut().flatten() {
                let bars = series.close(now, quotes, limits, &self.retention);
                if !bars.is_empty() {
                    closed.push((series.series.clone(), bars));
                }
                if let Some(bucket) = series.bucket {
                    next_end = next_end.min(bucket.end.0);
                }
            }
            self.next_end = TsNs(next_end);
        }
        self.look_at_feeds(now, quotes, limits);
        closed
    }

    /// Takes a message in that the quote book has already. Gives the bars of a provider that
    /// changed something, to be stored.
    pub fn apply(
        &mut self,
        message: &FeedMessage,
        now: TsNs,
        quotes: &QuoteBook,
        limits: &BarLimits,
    ) -> Vec<(BarSeries, Vec<Bar>)> {
        self.look_at_feeds(now, quotes, limits);
        match &message.event {
            FeedEvent::Quote {
                bid: SideChange::Unchanged,
                ask: SideChange::Unchanged,
                ..
            } => {}
            FeedEvent::Quote { key, .. } => {
                let mid = mid(quotes, key, message.recv_ts, limits.quote_max_age);
                for series in self.shown(key, message.epoch) {
                    if series.series.basis == PriceBasis::Mid {
                        series.price_came(mid, message.recv_ts);
                    }
                }
            }
            FeedEvent::Last { key, last, .. } => {
                let held = quotes.values(key).last;
                // One that came out of order is not kept by the quote book, and is no news here.
                if held.is_none_or(|it| (it.value, it.recv_ts) != (*last, message.recv_ts)) {
                    return Vec::new();
                }
                let price = Some(last.price).filter(|price| price.micros() > 0);
                for series in self.shown(key, message.epoch) {
                    if series.series.basis == PriceBasis::Trade {
                        series.price_came(price, message.recv_ts);
                    }
                    series.volume_came(last.day_volume, message.recv_ts);
                }
            }
            FeedEvent::Bars {
                series,
                from,
                to,
                bars,
                complete,
            } => {
                let mut of_key = self.followed.get_mut(&series.key).into_iter().flatten();
                if let Some(held) = of_key.find(|it| it.series == *series) {
                    let changed = held.take(bars, now, *complete);
                    if *complete {
                        held.answered(*from, *to);
                    }
                    if !changed.is_empty() {
                        return vec![(series.clone(), changed)];
                    }
                }
            }
            _ => {}
        }
        Vec::new()
    }

    /// The completed bars, the oldest first. None when nobody follows the series.
    pub fn bars(&self, series: &BarSeries) -> &[Bar] {
        self.series(series).map_or(&[], |it| &it.bars)
    }

    /// Whether the newest completed bar is that of the latest bucket that ended (11 §4, Current
    /// for evaluation).
    pub fn current(&self, series: &BarSeries) -> bool {
        self.series(series).is_some_and(|it| it.current)
    }

    /// What is known of the history of a contract with the provider in use: UNFILLED, GAPPED,
    /// LISTED_LATE or COMPLETE, computed from the bars.
    ///
    /// A hole counts on each of the three time frames of an option. `min_bars`, the
    /// `lane.{lane}.vog.min_bars` of the lane that asks, counts on two minutes alone, the frame
    /// that the shipped checks read: a condition on another one has a warm-up of its own.
    pub fn history(
        &self,
        contract: &ContractId,
        now: TsNs,
        min_bars: u32,
        quotes: &QuoteBook,
        limits: &BarLimits,
    ) -> HistoryState {
        let key = SeriesKey::Contract(contract.clone());
        let of_key = self.followed.get(&key).into_iter().flatten();
        let mids = of_key
            .filter(|it| (it.series.basis, it.series.provider) == (PriceBasis::Mid, self.provider));
        let frames = [TimeFrame::Min2, TimeFrame::Min5, TimeFrame::Min15];
        let frames = frames.map(|frame| mids.clone().find(|it| it.series.time_frame == frame));
        let no_hole = |series: &Option<&Series>| series.is_some_and(Series::has_no_hole);

        // The feed of the instrument lives, and it has shown this contract since it connected.
        let live = quotes.live(instrument(&key), now, &limits.feed);
        let quote = quotes.values(&key).quote.unwrap_or_default();
        let mut sides = [quote.bid, quote.ask].into_iter().flatten();
        let live = sides.any(|side| Some(side.epoch) == live.map(|it| it.epoch));

        let held = |series: &Series| u32::try_from(series.bars.len()).unwrap_or(u32::MAX);
        let [two_minutes, ..] = frames;
        if live && frames.iter().all(no_hole) {
            if two_minutes.map_or(0, held) < min_bars {
                HistoryState::ListedLate
            } else {
                HistoryState::Complete
            }
        } else if frames
            .into_iter()
            .flatten()
            .all(|series| series.bars.is_empty())
        {
            HistoryState::Unfilled
        } else {
            HistoryState::Gapped
        }
    }

    fn series(&self, series: &BarSeries) -> Option<&Series> {
        let mut of_key = self.followed.get(&series.key)?.iter();
        of_key.find(|it| it.series == *series)
    }

    fn live(&self, id: InstrumentId) -> Option<Stretch> {
        let feed = self.feeds.iter().find(|(known, _)| *known == id);
        feed.and_then(|(_, stretch)| *stretch)
    }

    /// The series that a price of this epoch is for: none, unless the feed is LIVE in it.
    fn shown(&mut self, key: &SeriesKey, epoch: FeedEpoch) -> impl Iterator<Item = &mut Series> {
        let live = self.live(instrument(key));
        let live = live.is_some_and(|stretch| stretch.epoch == epoch);
        let of_key = self.followed.get_mut(key).filter(|_| live);
        of_key.into_iter().flatten().filter(|series| series.shown)
    }

    /// Whenever a feed stops to be LIVE or begins another stretch of it, something may be missing
    /// before this moment.
    fn look_at_feeds(&mut self, now: TsNs, quotes: &QuoteBook, limits: &BarLimits) {
        for (id, held) in &mut self.feeds {
            let live = quotes.live(*id, now, &limits.feed);
            if live == mem::replace(held, live) {
                continue;
            }
            let all = self.followed.iter_mut();
            let of_feed = all.filter(|(key, _)| instrument(key) == *id);
            for series in of_feed.flat_map(|(_, series)| series) {
                series.sees_all_from(live.map(|_| now));
            }
        }
    }
}

#[derive(Debug)]
struct Series {
    series: BarSeries,
    grid: Grid,
    /// Whether the messages of the feed show its prices. They are those of the provider in use, and
    /// no message brings a mark.
    shown: bool,
    /// The completed ones, the oldest first.
    bars: Vec<Bar>,
    /// The stretches of time in which no bar is missing, in order and apart from each other. Each
    /// reaches from the open of a bucket to the open of another one, also over a night.
    whole: Vec<Span>,
    /// From when on bars are kept. `None`: the calendar does not reach back far enough to say.
    oldest: Option<TsNs>,
    current: bool,
    /// A bar of the answer that is coming does not stand on the grid.
    off_grid: bool,
    /// The bucket that runs, or the next one. `None`: the calendar has ended.
    bucket: Option<Bucket>,
    /// The moment since which every message was seen.
    since: Option<TsNs>,
    running: Option<Bar>,
    /// Whether the running bucket had any message with a price, a good one or not.
    arrived: bool,
    /// What the provider counts of the volume of the day: now, and when the running bucket opened.
    count: Option<Qty>,
    count_at_open: Option<Qty>,
}

impl Series {
    /// What came before a break is forgotten. After a clock was set back its bucket may run once
    /// more, and its prices are of another time then.
    fn sees_all_from(&mut self, moment: Option<TsNs>) {
        self.since = moment.filter(|_| self.shown);
        (self.running, self.arrived) = (None, false);
        (self.count, self.count_at_open) = (None, None);
    }

    /// `None`: a message came, and its price is not good enough. One that came before the bucket
    /// opened is not of it. None came after its end, because it would have been closed by then.
    fn price_came(&mut self, price: Option<Px>, at: TsNs) {
        let Some(bucket) = self.bucket.filter(|it| it.open.0 <= at.0) else {
            return;
        };
        self.arrived = true;
        if let Some(price) = price {
            self.extend(price, bucket.open);
        }
    }

    fn extend(&mut self, price: Px, open: TsNs) {
        let bar = self.running.get_or_insert(Bar {
            ts: open,
            open: price,
            high: price,
            low: price,
            close: price,
            volume: None,
            origin: BarOrigin::Live,
            partial: false,
        });
        (bar.high, bar.low) = (bar.high.max(price), bar.low.min(price));
        bar.close = price;
    }

    /// A count that came before the day began may still be that of the day before.
    fn volume_came(&mut self, count: Option<Qty>, at: TsNs) {
        let Some(bucket) = self.bucket.filter(|it| it.phase.day.0 <= at.0) else {
            return;
        };
        self.count = count;
        if at.0 < bucket.open.0 {
            self.count_at_open = count;
        }
    }

    /// Closes every bucket that has ended, each as of its end.
    fn close(
        &mut self,
        now: TsNs,
        quotes: &QuoteBook,
        limits: &BarLimits,
        retention: &Retention,
    ) -> Vec<Bar> {
        let mut closed = Vec::new();
        while let Some(bucket) = self.bucket.filter(|it| it.end.0 <= now.0) {
            // A side that was too old when the other one came may have become quiet since.
            if self.arrived && self.series.basis == PriceBasis::Mid {
                let mid = mid(quotes, &self.series.key, bucket.end, limits.quote_max_age);
                if let Some(mid) = mid {
                    self.extend(mid, bucket.open);
                }
            }
            let id = instrument(&self.series.key);
            let live = quotes.live(id, bucket.end, &limits.feed).is_some();
            let seen = live && self.since.is_some_and(|since| since.0 <= bucket.open.0);
            let bar = self.running.take().filter(|_| seen);
            let next = self.grid.after(&bucket);
            // Without any message the price did not change, and that is no hole (11 §4a, 3).
            if seen && (bar.is_some() || !self.arrived) {
                self.has_all_of(bucket.open, next.map_or(bucket.end, |it| it.open));
            }
            if let Some(bar) = bar {
                let counts = self.count.zip(self.count_at_open);
                let volume = counts.and_then(|(now, before)| now.checked_sub(before).ok());
                let bar = Bar {
                    volume: volume.filter(|volume| volume.get() >= 0),
                    partial: self.grid.partial(&bucket),
                    ..bar
                };
                // No origin stands above a live one, so it is always kept.
                self.keep(bar);
                closed.push(bar);
            }
            (self.bucket, self.arrived) = (next, false);
            self.count_at_open = self.count;
            let phase = next.map(|it| it.phase);
            if phase.map(|it| it.day) != Some(bucket.phase.day) {
                (self.count, self.count_at_open) = (None, None);
            }
            if phase != Some(bucket.phase) {
                self.moves_window(retention);
            }
            self.current = self.bars.last().is_some_and(|bar| bar.ts == bucket.open);
        }
        closed
    }

    /// The window of the bars that are kept moves only between two phases of the day, and depends
    /// on the next bucket alone. So it is the same after a restart.
    fn moves_window(&mut self, retention: &Retention) {
        self.oldest = self.bucket.and_then(|bucket| {
            let (registry, at) = (self.grid.registry(), bucket.open);
            let oldest = match &self.series.key {
                SeriesKey::Contract(it) => retention.options(registry, it.underlying(), at),
                SeriesKey::Instrument(id) => {
                    retention.underlying(registry, *id, self.series.time_frame, at, None)
                }
            };
            oldest.ok()
        });
        if let Some(oldest) = self.oldest {
            let older = self.bars.partition_point(|bar| bar.ts.0 < oldest.0);
            self.bars.drain(..older);
        }
    }

    /// Takes bars in, the oldest first. Gives those that changed something.
    ///
    /// A bar outside the hours of the series or older than its window is left out, and so is one
    /// that has not ended. The one exception is the running bar in a complete set of live bars: a
    /// recording holds it after a gap, with all that the engine had seen of it (10 §9).
    fn take(&mut self, bars: &[Bar], now: TsNs, complete: bool) -> Vec<Bar> {
        let mut changed = Vec::new();
        let mut before: Option<Bucket> = None;
        for bar in bars {
            // Most bars lie in the phase of the one before, and that saves a look at the calendar.
            let phase = before.map(|it| it.phase);
            let same = |it: &Phase| it.open.0 <= bar.ts.0 && bar.ts.0 < it.close.0;
            let bucket = match phase.filter(same) {
                Some(phase) => Some(self.grid.bucket(phase, bar.ts)),
                None => self.grid.next(bar.ts),
            };
            let kept = self.oldest.is_none_or(|oldest| oldest.0 <= bar.ts.0);
            let inside = |it: &Bucket| kept && it.phase.open.0 <= bar.ts.0;
            let Some(bucket) = bucket.filter(inside) else {
                continue;
            };
            before = Some(bucket);
            if bar.ts != bucket.open {
                self.off_grid = true;
                continue;
            }
            if now.0 < bucket.end.0 {
                let own = complete && bar.origin == BarOrigin::Live && self.since.is_some();
                if own && self.bucket == Some(bucket) {
                    (self.running, self.arrived) = (Some(*bar), true);
                    self.since = Some(bucket.open);
                }
                continue;
            }
            let next = self.grid.after(&bucket);
            self.has_all_of(bucket.open, next.map_or(bucket.end, |it| it.open));
            let bar = Bar {
                partial: self.grid.partial(&bucket),
                ..*bar
            };
            if self.keep(bar) {
                changed.push(bar);
            }
        }
        self.current = self.is_current();
        changed
    }

    /// The provider has sent all that it has of the buckets that open from `from` up to but without
    /// `to`, so what is missing there does not exist. An answer on another grid says nothing.
    fn answered(&mut self, from: TsNs, to: TsNs) {
        let on_grid = !mem::take(&mut self.off_grid);
        let Some(running) = self.bucket.filter(|_| on_grid) else {
            return;
        };
        let ended = TsNs(to.0.min(running.open.0));
        if let Some((first, last)) = self.grid.opens(from).zip(self.grid.opens(ended)) {
            self.has_all_of(first, last);
        }
    }

    /// Keeps a completed bar, unless the one that is held has a higher origin (REQ-MD-006).
    /// `false`: nothing changed.
    fn keep(&mut self, bar: Bar) -> bool {
        match self.bars.binary_search_by_key(&bar.ts.0, |it| it.ts.0) {
            Err(at) => self.bars.insert(at, bar),
            Ok(at) => match self.bars.get_mut(at) {
                Some(held) if *held != bar && bar.origin.rank() >= held.origin.rank() => {
                    *held = bar;
                }
                _ => return false,
            },
        }
        true
    }

    /// No bar is missing from one open to another.
    fn has_all_of(&mut self, from: TsNs, to: TsNs) {
        if to.0 <= from.0 {
            return;
        }
        let first = self.whole.partition_point(|it| it.close.0 < from.0);
        let after = self.whole.partition_point(|it| it.open.0 <= to.0);
        let mut joined = Span {
            open: from,
            close: to,
        };
        for span in self.whole.drain(first..after) {
            joined.open = TsNs(joined.open.0.min(span.open.0));
            joined.close = TsNs(joined.close.0.max(span.close.0));
        }
        self.whole.insert(first, joined);
    }

    /// From the oldest day that is kept up to the running bucket.
    fn has_no_hole(&self) -> bool {
        self.oldest
            .zip(self.bucket)
            .is_some_and(|(oldest, bucket)| {
                let mut spans = self.whole.iter();
                spans.any(|it| it.open.0 <= oldest.0 && bucket.open.0 <= it.close.0)
            })
    }

    fn is_current(&self) -> bool {
        let newest = self.bars.last().and_then(|bar| self.grid.next(bar.ts));
        newest.is_some_and(|newest| self.grid.after(&newest) == self.bucket)
    }
}

/// Half of bid plus ask, when the quote is good enough to act on at this moment.
fn mid(quotes: &QuoteBook, key: &SeriesKey, at: TsNs, max_age: Duration) -> Option<Px> {
    let values = quotes.values(key);
    qualified(values, quotes.connection(), at, max_age).ok()?;
    let quote = values.quote?;
    let (bid, ask) = quote.bid.zip(quote.ask)?;
    let [bid, ask] = [bid, ask].map(|side| Carried::from(side.value.price).trillionths());
    let mid = fraction(bid + ask, 2).ok()?.read().ok()?;
    Some(Px::from_micros(mid.millionths()))
}
