//! What the options of an instrument say, and how much of their history is there: the answers for
//! the Options page, the Dashboard and Trade Story (19 §4, Market queries).
//!
//! `market` works every figure out. Here it gets its place in an answer, and one that is not known
//! gets its reason in words.

#[cfg(test)]
pub(super) mod tests;

use super::Limits;
use super::books::Books;
use super::snapshot::shared;
use super::topics::state_words;
use api::types::market as page;
use api::types::text::{Text, Word};
use intellect_core::config::{LANE_VOG_MIN_BARS, VixBucket};
use intellect_core::contract::{ContractId, Right};
use intellect_core::market_types::{
    HistoryState, LastPrice, OptionFigures, OptionState, Provider, SeriesKey, Timed,
};
use intellect_core::num::{CurrencyCode, Px, Reading};
use intellect_core::rule::TimeFrame;
use intellect_core::scope::{InstrumentId, UnderlyingId};
use intellect_core::time::TsNs;
use market::intelligence::{
    AggregateSide, BARS_NEEDED, Favours, GammaExposure, GammaRegime, Known, Lean, MoveCard,
    OptionNow, Unknown, Volatility, Watched, Zones, at_the_money, is_fillable,
};
use market::quotes::{qualified, qualified_bid};
use market::registry::Registry;
use std::sync::Arc;

/// What the sample day holds (33 §5). The other instruments have no feed in this run.
pub(super) const SERVED: [InstrumentId; 2] = [InstrumentId::Spx, InstrumentId::Vix];

/// An instrument at a moment, with its contracts that expire in the session of that moment: the
/// lowest strike first, and its call before its put. Without a feed there is none, and no price.
pub(super) struct Options<'a> {
    registry: &'a Arc<Registry>,
    books: Option<&'a Books>,
    limits: Limits,
    underlying: UnderlyingId,
    now: TsNs,
    options: Vec<OptionNow<'a>>,
}

impl<'a> Options<'a> {
    /// `min_bars`: so many bars of two minutes make a history complete (11 §4a).
    pub(super) fn of(
        registry: &'a Arc<Registry>,
        books: Option<&'a Books>,
        limits: Limits,
        underlying: UnderlyingId,
        now: TsNs,
        min_bars: u32,
    ) -> Self {
        let session = registry.session(underlying.into(), now);
        let today = session.ok().map(|session| session.date);
        let option = |books: &'a Books, contract| {
            let key = SeriesKey::Contract(ContractId::clone(contract));
            let quotes = &books.quotes;
            OptionNow {
                contract,
                values: quotes.values(&key),
                history: books
                    .bars
                    .history(contract, now, min_bars, quotes, &limits.bars),
                bars: books.bars.bars(&books.series(key, TimeFrame::Min2)),
            }
        };
        let mut options = Vec::new();
        if let Some(books) = books {
            let listed = books.listed(underlying);
            let ours = listed.filter(|contract| Some(contract.expiry()) == today);
            options.extend(ours.map(|contract| option(books, contract)));
        }
        options.sort_by_key(|it| (it.contract.strike(), it.contract.right() == Right::Put));
        Self {
            registry,
            books,
            limits,
            underlying,
            now,
            options,
        }
    }

    fn instrument(&self) -> InstrumentId {
        self.underlying.into()
    }

    fn last(&self, instrument: InstrumentId) -> Option<Timed<LastPrice>> {
        let key = SeriesKey::Instrument(instrument);
        self.books?.quotes.values(&key).last
    }

    fn watched(&self) -> Watched<'_> {
        let instrument = self.instrument();
        let days = self.books.map(|books| {
            let series = books.series(SeriesKey::Instrument(instrument), TimeFrame::Day1);
            books.bars.bars(&series)
        });
        Watched {
            registry: self.registry,
            underlying: self.underlying,
            now: self.now,
            spot: self.last(instrument).map(|last| last.value.price),
            days: days.unwrap_or_default(),
            options: &self.options,
        }
    }

    /// Everything that is known of each contract. `before`: those of the last snapshot.
    pub(super) fn states(&self, before: &[Arc<OptionState>]) -> Vec<Arc<OptionState>> {
        let Some(books) = self.books else {
            return Vec::new();
        };
        let (connection, max_age) = (books.quotes.connection(), self.limits.bars.quote_max_age);
        let states = self.options.iter().enumerate().map(|(at, it)| {
            let values = it.values;
            let key = SeriesKey::Contract(it.contract.clone());
            let state = OptionState {
                contract: it.contract.clone(),
                quote: values.quote.unwrap_or_default(),
                qualified: qualified(values, connection, self.now, max_age),
                bid_qualified: qualified_bid(values, connection, self.now, max_age),
                last: values.last,
                greeks: values.greeks,
                open_interest: values.open_interest,
                history: it.history,
                charts: books.charts(&key).cloned().collect(),
            };
            // They stand at the same places as long as nothing new is listed.
            shared(before.get(at), state)
        });
        states.collect()
    }

    /// Those that the record of an entry keeps.
    pub(super) fn figures(&self) -> OptionFigures {
        let figures = self.watched().figures();
        let amount = figures.expected_move.ok().map(|card| card.amount.micros());
        OptionFigures {
            atm_iv: figures.volatility.atm_iv.ok(),
            iv_rank: figures.volatility.rank.ok(),
            expected_move: amount.map(Reading::from_millionths),
            put_call: figures.put_call.ok().map(|card| card.ratio),
            net_gex: figures.gamma.ok().map(|card| card.net),
            max_pain: figures.zones.max_pain.ok(),
        }
    }

    pub(super) fn strikes(&self) -> page::Strikes {
        let instrument = self.instrument();
        let spot = self.watched().spot;
        let strikes = self.options.iter().map(|it| it.contract.strike());
        let of_each = self.options.iter().map(|it| page::StrikeHistory {
            contract_id: Text(it.contract.clone()),
            side: it.contract.right().into(),
            strike: Text(it.contract.strike()),
            state: Word(it.history),
            bars: count(it.bars.len()),
        });
        page::Strikes {
            symbol: Text(instrument),
            currency: Text(self.registry.instrument(instrument).currency),
            zone: Text(self.registry.zone(instrument).clone()),
            atm_strike: spot.and_then(|spot| at_the_money(strikes, spot)).map(Text),
            min_bars: LANE_VOG_MIN_BARS,
            instruments: instruments(),
            strikes: of_each.collect(),
        }
    }

    pub(super) fn context(&self) -> page::MarketContext {
        let watched = self.watched();
        let readiness = watched.readiness(self.limits.entry_gate);
        let figures = watched.figures();
        let vix = self.last(InstrumentId::Vix).map(|last| last.value.price);
        let state = |side: Known<AggregateSide>| side.ok().map(|side| state_words(side.state));
        page::MarketContext {
            symbol: Text(self.instrument()),
            vix: vix.map(|level| page::VixLevel {
                value: Text(level),
                regime: Word(VixBucket::of(level)),
            }),
            expected_move: figures.expected_move.ok().map(range),
            moxy_calls: state(figures.moxy.calls),
            moxy_puts: state(figures.moxy.puts),
            strikes_ready: count(readiness.complete),
            strikes_total: count(readiness.fillable),
        }
    }

    pub(super) fn intelligence(&self) -> page::Intelligence {
        let instrument = self.instrument();
        let watched = self.watched();
        let figures = watched.figures();
        let signal = figures.signal;
        let currency = Text(self.registry.instrument(instrument).currency);
        let expiry = self.options.first().map(|it| it.contract.expiry());
        page::Intelligence {
            symbol: Text(instrument),
            instruments: instruments(),
            now: self.registry.local_time(instrument, self.now),
            expiry: expiry.map(Text),
            spot: watched.spot.map(Text),
            currency,
            signal: page::SignalVote {
                lean: lean(signal.lean),
                enough: signal.enough,
                voted: count(signal.voted),
                up: count(signal.up),
                neither: count(signal.neither),
                down: count(signal.down),
            },
            iv: iv(figures.volatility),
            expected_move: known(figures.expected_move, |card| page::MoveCard {
                range: range(card),
                pct: Text(card.share),
                prior_close: known(card.prior_close, Text),
                lean: known(card.lean, lean),
            }),
            put_call: known(figures.put_call, |card| page::PutCall {
                ratio: Text(card.ratio),
                call_premium: Text(card.calls),
                put_premium: Text(card.puts),
                call_share: Text(card.call_share),
                lean: lean(card.lean),
            }),
            gamma: known(figures.gamma, |card| gamma(card, currency)),
            zones: zones(figures.zones),
            moxy: page::MoxyAggregate {
                calls: known(figures.moxy.calls, |side| self.side(side)),
                puts: known(figures.moxy.puts, |side| self.side(side)),
                lean: known(figures.moxy.lean, lean),
            },
        }
    }

    fn side(&self, side: AggregateSide) -> page::MoxySide {
        let points = side.points.iter().map(|point| page::AggregatePoint {
            start: self.registry.local_time(self.instrument(), point.start),
            values: page::MoxyPoint {
                momentum: Text(point.momentum),
                signal: Text(point.signal),
                histogram: Text(point.histogram),
            },
        });
        page::MoxySide {
            points: points.collect(),
            state: state_words(side.state),
            strikes: count(side.strikes),
            left_out: count(side.left_out),
        }
    }

    pub(super) fn readiness(&self) -> page::InstrumentReadiness {
        let instrument = self.instrument();
        let readiness = self.watched().readiness(self.limits.entry_gate);
        let named = |state: HistoryState| {
            let options = self.options.iter().filter(|it| it.history == state);
            options.map(|it| Text(it.contract.clone())).collect()
        };
        let fillable = || self.options.iter().filter(|it| is_fillable(it.history));
        let with = |bars: u32| count(fillable().filter(|it| bars <= count(it.bars.len())).count());
        // Nothing stored comes before every moment, and of two alike the first one counts.
        let incomplete = fillable().filter(|it| it.history != HistoryState::Complete);
        let oldest = incomplete.min_by_key(|it| it.bars.last().map(|bar| bar.ts.0));
        let window = self.books.and_then(|books| {
            let window = &books.retention;
            window
                .options(self.registry, self.underlying, self.now)
                .ok()
        });
        let reaches_back = |it: &&OptionNow| {
            let first = it.bars.first();
            first
                .zip(window)
                .is_some_and(|(bar, begins)| bar.ts.0 <= begins.0)
        };
        let complete = fillable().filter(|it| it.history == HistoryState::Complete);
        let local = |moment| self.registry.local_time(instrument, moment);
        let quiet = readiness.quiet.into_iter().map(|it| page::QuietStretch {
            contract_id: Text(it.contract),
            from: local(it.stretch.open),
            to: local(it.stretch.close),
        });
        // Every day that this build plays is invented (33 §5), and without one there is no history.
        let is_played = self.books.is_some() && SERVED.contains(&instrument);
        let source = is_played.then_some(Word(Provider::Synthetic));
        page::InstrumentReadiness {
            symbol: Text(instrument),
            ready_pct: readiness.share.map(Text),
            gate_pct: Text(self.limits.entry_gate),
            entries_open: readiness.entries_open,
            complete: count(readiness.complete),
            fillable: count(readiness.fillable),
            filling: named(HistoryState::Filling),
            gapped: named(HistoryState::Gapped),
            listed_late: named(HistoryState::ListedLate),
            vendor_unavailable: named(HistoryState::VendorUnavailable),
            unfilled: named(HistoryState::Unfilled),
            quiet: quiet.collect(),
            oldest_incomplete: oldest.map(|it| Text(it.contract.clone())),
            source,
            // Nothing asks a provider for history yet.
            last_topup: None,
            next_topup: None,
            vog_ready: with(LANE_VOG_MIN_BARS),
            vog_min_bars: LANE_VOG_MIN_BARS,
            moxy_ready: with(count(BARS_NEEDED)),
            moxy_min_bars: count(BARS_NEEDED),
            full_history: count(complete.filter(reaches_back).count()),
            window_sessions: self.limits.option_bar_sessions,
        }
    }
}

/// Those whose options this run watches.
fn instruments() -> Vec<Text<InstrumentId>> {
    let with_options = SERVED
        .into_iter()
        .filter(|it| UnderlyingId::try_from(*it).is_ok());
    with_options.map(Text).collect()
}

fn count(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn known<T, U>(figure: Known<T>, form: impl FnOnce(T) -> U) -> page::Known<U> {
    match figure {
        Ok(figure) => page::Known::Value(form(figure)),
        Err(unknown) => {
            if unknown == Unknown::OutOfRange {
                tracing::error!("a figure of the options is missing: {unknown}");
            }
            page::Known::Unknown(unknown.to_string())
        }
    }
}

fn lean(lean: Lean) -> page::Lean {
    match lean {
        Lean::Bull => page::Lean::Bull,
        Lean::Bear => page::Lean::Bear,
        Lean::Neutral => page::Lean::Neutral,
    }
}

fn range(card: MoveCard) -> page::ExpectedMove {
    page::ExpectedMove {
        amount: Text(card.amount),
        low: Text(card.low),
        high: Text(card.high),
    }
}

fn iv(of: Volatility) -> page::IvRegime {
    page::IvRegime {
        call_iv: known(of.call_iv, Text),
        put_iv: known(of.put_iv, Text),
        atm_iv: known(of.atm_iv, Text),
        realised: known(of.realised, |it| page::RealisedVolatility {
            value: Text(it.value),
            sessions: it.sessions,
        }),
        iv_to_realised: known(of.to_realised, Text),
        favours: known(of.favours, |favours| match favours {
            Favours::Buyers => page::Favours::Buyers,
            Favours::Sellers => page::Favours::Sellers,
            Favours::Fair => page::Favours::Fair,
        }),
        iv_rank: known(of.rank, Text),
        spread: known(of.spread, Text),
        gamma: known(of.gamma, Text),
        theta: known(of.theta, Text),
        vega: known(of.vega, Text),
    }
}

fn gamma(of: GammaExposure, currency: Text<CurrencyCode>) -> page::GammaExposure {
    let top = of.top_calls.into_iter();
    page::GammaExposure {
        currency,
        net_gex: Text(of.net),
        regime: known(of.regime, |regime| match regime {
            GammaRegime::Short => page::GammaRegime::Short,
            GammaRegime::Long => page::GammaRegime::Long,
        }),
        call_wall: of.call_wall.map(Text),
        put_wall: of.put_wall.map(Text),
        top_calls: top
            .map(|(strike, gex)| page::StrikeExposure {
                strike: Text(strike),
                gex: Text(gex),
            })
            .collect(),
    }
}

fn zones(of: Zones) -> page::StrikeZones {
    let strikes = |strikes: Vec<(Px, Reading)>| {
        let strikes = strikes
            .into_iter()
            .map(|(strike, gamma)| page::StrikeGamma {
                strike: Text(strike),
                gamma: Text(gamma),
            });
        strikes.collect()
    };
    page::StrikeZones {
        max_pain: known(of.max_pain, Text),
        atm_gamma: known(of.atm_gamma, Text),
        resistance: known(of.resistance, strikes),
        support: known(of.support, strikes),
        lean: known(of.lean, lean),
    }
}
