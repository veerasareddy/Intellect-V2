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
use intellect_core::time::{MonoNs, TsNs};
use market::registry::Refusal;
use std::mem;
use std::sync::Arc;
use std::time::Duration;
use trading::signal::plan::Plan;
use trading::signal::scan::BarClosed;

/// Who evaluates the plan on what the market thread sees.
pub(super) trait Reader: Send {
    /// The plan in force: the snapshots hold what it reads.
    fn plan(&self) -> Arc<Plan>;

    /// The newest snapshot is the one that counts. `closed` are the bars that closed since the one
    /// before, each said this once, and the charts of `market` have them already. It must not wait.
    fn take(&mut self, market: Arc<MarketSnapshot>, closed: Vec<BarClosed>);
}

/// NOT FINISHED: no plan is in force, and whatever comes is dropped. The second part of M1-44 puts
/// the threads of the signals and of the trading core in its place.
#[derive(Default)]
pub(super) struct NobodyReads(Arc<Plan>);

impl Reader for NobodyReads {
    fn plan(&self) -> Arc<Plan> {
        Arc::clone(&self.0)
    }

    fn take(&mut self, _: Arc<MarketSnapshot>, _: Vec<BarClosed>) {}
}

pub(super) struct Snapshots {
    pub(super) reader: Box<dyn Reader>,
    /// The last one, and when it was handed over.
    last: Option<(Arc<MarketSnapshot>, MonoNs)>,
}

impl Snapshots {
    pub(super) fn new(reader: Box<dyn Reader>) -> Self {
        Self { reader, last: None }
    }

    /// Every [`TICK`], also when nothing has changed: whoever reads takes a quote for unconfirmed
    /// when it has not come again within `md.exec_quote_max_age_ms`, which is 250 at least. That a
    /// run has ended does not wait for it.
    pub(super) fn are_due(&self, runs: bool, mono: MonoNs) -> bool {
        let Some((last, shown)) = &self.last else {
            return true;
        };
        let gone = Duration::from_nanos(mono.0.saturating_sub(shown.0).unsigned_abs());
        TICK <= gone || (!runs && !last.instruments.is_empty())
    }

    /// Without a run nothing is known, so there is no instrument.
    pub(super) fn publish(&mut self, books: Option<&mut Books>, now: TsNs, mono: MonoNs) {
        let mut snapshot = MarketSnapshot {
            at: now,
            instruments: Vec::new(),
        };
        let mut closed = Vec::new();
        if let Some(books) = books {
            books.follow_all();
            closed = mem::take(&mut books.closed);
            let before = self.last.iter().flat_map(|(last, _)| &last.instruments);
            let before: Vec<_> = before.collect();
            let instruments = books.feed.capabilities().instruments.iter();
            let states = instruments.map(|instrument| {
                let mut before = before.iter().copied();
                let before = before.find(|it| it.instrument == *instrument);
                let state = state(books, *instrument, now, before.map(|it| &**it));
                shared(before, state)
            });
            snapshot.instruments = states.collect();
        }
        let snapshot = Arc::new(snapshot);
        self.last = Some((Arc::clone(&snapshot), mono));
        self.reader.take(snapshot, closed);
    }
}

/// What stayed the same is not stored a second time.
pub(super) fn shared<T: PartialEq>(before: Option<&Arc<T>>, now: T) -> Arc<T> {
    match before {
        Some(before) if **before == now => Arc::clone(before),
        _ => Arc::new(now),
    }
}

fn state(
    books: &Books,
    instrument: InstrumentId,
    now: TsNs,
    before: Option<&InstrumentState>,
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
            let before = before.and_then(|it| it.chain.as_ref().ok());
            let chain = chain(books, underlying, now, &options, before);
            (chain, options.figures())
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
