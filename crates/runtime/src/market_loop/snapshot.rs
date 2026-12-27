//! The market as the signals and the trading core see it: one value for each moment, which nobody
//! changes any more (04 §4). What a page shows too comes from the function that the page asks.

#[cfg(test)]
pub(super) mod tests;

use super::books::Books;
use super::options::Options;
use super::{TICK, topics};
use intellect_core::enums::FeedQuality;
use intellect_core::market_types::{
    Chain, InstrumentState, MarketSnapshot, NoChain, OptionFigures, SeriesKey,
};
use intellect_core::scope::{InstrumentId, UnderlyingId};
use intellect_core::time::TsNs;
use market::registry::Refusal;
use std::mem;
use std::sync::Arc;
use trading::signal::plan::Plan;
use trading::signal::scan::BarClosed;

/// Who evaluates the plan on what the market thread sees.
pub(crate) trait Reader: Send {
    /// The plan in force: the snapshots hold what it reads.
    fn plan(&self) -> Arc<Plan>;

    /// Whether it needs a snapshot at every tenth of a second. One that says no gets only those with
    /// a bar that has closed, and most of the work of a day goes into the others.
    fn needs_each_tenth(&self) -> bool {
        true
    }

    /// The newest snapshot is the one that counts. `closed` are the bars that closed since the one
    /// before, each said this once, and the charts of `market` have them already.
    ///
    /// In a day that is played the market waits here until all is done that the moment gives: the
    /// time of the day goes on when this returns (33 §5). `Err`: nobody reads any more.
    fn take(&mut self, market: Arc<MarketSnapshot>, closed: Vec<BarClosed>)
    -> Result<(), RunEnded>;
}

/// The signals or the trading core of a played day have ended, so the day does not go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RunEnded {
    /// The engine is ending. If not, it is a fault.
    pub(crate) is_wanted: bool,
}

/// Without a reader no snapshot is made, and no plan is in force. So it is in a normal start until
/// the brokers give market data (M1-50), and after the end of a run.
#[derive(Default)]
pub(super) struct Snapshots {
    reader: Option<Box<dyn Reader>>,
    /// The last one.
    last: Option<Arc<MarketSnapshot>>,
    /// Up to this moment of the run each one has come that was due.
    come: Option<TsNs>,
}

impl Snapshots {
    pub(super) fn new(reader: Option<Box<dyn Reader>>) -> Self {
        Self {
            reader,
            ..Self::default()
        }
    }

    /// From here on the books have the charts that the plan in force reads.
    pub(super) fn guide(&self, books: &mut Books) {
        if let Some(reader) = &self.reader {
            books.go_by(&reader.plan());
        }
    }

    /// The moment of the next one: each tenth of a second of the run, also when nothing has changed.
    /// Whoever reads takes a quote for unconfirmed when it has not come again within
    /// `md.exec_quote_max_age_ms`, which is 250 at least.
    pub(super) fn due(&self, now: TsNs) -> Option<TsNs> {
        self.reader.as_ref()?;
        let tick = i64::try_from(TICK.as_nanos()).unwrap_or(i64::MAX);
        let from = match self.come {
            Some(come) if now.0 <= come.0 => come.0.saturating_add(1),
            _ => now.0,
        };
        let is_on_it = from.rem_euclid(tick) == 0;
        let before = from.div_euclid(tick) * tick;
        let due = if is_on_it { from } else { before + tick };
        Some(TsNs(due))
    }

    /// The one that was due at this moment has come.
    pub(super) const fn has_come(&mut self, now: TsNs) {
        self.come = Some(now);
    }

    /// Whether one has to come now, whatever the time of the run is: the reader has still to hear
    /// that nothing is known any more. Without a reader only the charts of the pages go on.
    pub(super) fn is_wanted(&self, runs: bool) -> bool {
        let last = self.last.as_ref();
        self.reader.is_none() || (!runs && last.is_none_or(|last| !last.instruments.is_empty()))
    }

    /// Without a run nothing is known, so there is no instrument.
    pub(super) fn publish(
        &mut self,
        books: Option<&mut Books>,
        now: TsNs,
        is_day_over: bool,
    ) -> Result<(), RunEnded> {
        let mut snapshot = MarketSnapshot {
            at: now,
            instruments: Vec::new(),
            is_day_over,
        };
        let mut books = books;
        let mut closed = Vec::new();
        if let Some(books) = &mut books {
            books.follow_all();
            closed = mem::take(&mut books.closed);
        }
        let Some(reader) = &mut self.reader else {
            return Ok(());
        };
        if closed.is_empty() && !reader.needs_each_tenth() {
            return Ok(());
        }
        if let Some(books) = books {
            // Nothing has come since the last one but time, less than a second of it.
            let is_quiet = (self.last.as_ref()).is_some_and(|last| books.now.0 < last.at.0);
            let before = self.last.iter().flat_map(|last| &last.instruments);
            let before: Vec<_> = before.collect();
            let instruments = books.feed.capabilities().instruments.iter();
            let states = instruments.map(|instrument| {
                let mut before = before.iter().copied();
                let before = before.find(|it| it.instrument == *instrument);
                let last = before.map(|it| &**it);
                let state = state(books, *instrument, now, last, is_quiet);
                shared(before, state)
            });
            snapshot.instruments = states.collect();
        }
        let snapshot = Arc::new(snapshot);
        self.last = Some(Arc::clone(&snapshot));
        reader.take(snapshot, closed)
    }
}

/// What stayed the same is not stored a second time.
pub(super) fn shared<T: PartialEq>(before: Option<&Arc<T>>, now: T) -> Arc<T> {
    match before {
        Some(before) if **before == now => Arc::clone(before),
        _ => Arc::new(now),
    }
}

/// `is_quiet`: the figures are those of `before`. They are of the whole chain and most of the work
/// here, no bar closes meanwhile, and only what is judged at a bar reads them.
fn state(
    books: &Books,
    instrument: InstrumentId,
    now: TsNs,
    before: Option<&InstrumentState>,
    is_quiet: bool,
) -> InstrumentState {
    let key = SeriesKey::Instrument(instrument);
    let values = books.quotes.values(&key);
    let session = books.registry.session(instrument, now).ok();
    let ended = session.and_then(|session| {
        let mut sessions = books.registry.sessions(instrument).rev();
        sessions.find(|it| it.date < session.date)
    });
    let mut feed = topics::quality(Some(books), instrument);
    let (chain, figures) = match UnderlyingId::try_from(instrument) {
        Ok(underlying) => {
            // As the page of the chain says it. So no condition is judged on an instrument whose
            // contracts nobody knows, and no signal ends there for a reason that is not true.
            if !books.has_list(underlying) {
                feed = FeedQuality::Down;
            }
            let (limits, min_bars) = (books.limits, books.min_bars());
            let registry = &books.registry;
            let options = Options::of(registry, Some(books), limits, underlying, now, min_bars);
            let known = before.filter(|_| is_quiet).map(|it| it.figures);
            let before = before.and_then(|it| it.chain.as_ref().ok());
            let chain = chain(books, underlying, now, &options, before);
            (chain, known.unwrap_or_else(|| options.figures()))
        }
        Err(_) => (Err(NoChain::AnalyticsOnly), OptionFigures::default()),
    };
    InstrumentState {
        instrument,
        session: session.cloned(),
        ended: ended.map(|it| it.date),
        feed,
        quote: values.quote.unwrap_or_default(),
        last: values.last,
        charts: books.charts(&key).cloned().collect(),
        chain,
        figures,
    }
}

/// While nobody knows what the provider lists, the chain has no contracts. That there is no series
/// today would be a claim.
fn chain(
    books: &Books,
    underlying: UnderlyingId,
    now: TsNs,
    options: &Options<'_>,
    before: Option<&Chain>,
) -> Result<Chain, NoChain> {
    let registry = &books.registry;
    let class = &registry.instrument(underlying.into()).trading_class;
    let class = class.as_ref().ok_or(NoChain::AnalyticsOnly)?;
    let session = registry.session(underlying.into(), now);
    let series = session.and_then(|it| registry.series(underlying, class, it.date));
    let series = series.map_err(|refusal| match refusal {
        Refusal::CalendarUnknown { from, to, .. } | Refusal::NoRecord { from, to, .. } => {
            NoChain::CalendarUnknown { from, to }
        }
        Refusal::OutOfScope { class } | Refusal::SeriesChanged { class, .. } => {
            NoChain::NoSeriesToday(class)
        }
    })?;
    let contracts = options.states(before.map_or(&[], |it| &it.contracts));
    if contracts.is_empty() && books.has_list(underlying) {
        return Err(NoChain::NoSeriesToday(class.clone()));
    }
    Ok(Chain {
        series: shared(before.map(|it| &it.series), series),
        contracts,
    })
}
