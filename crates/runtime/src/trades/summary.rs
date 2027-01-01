//! The Dashboard, the risk settings, the statistics and the curves of the results on the thread of the
//! trades (19 §4). The statistics of every page come from `Ended`.

use super::{Trades, not_shown};
use crate::engine::EngineError;
use api::read::overview;
use api::read::summary::Ended;
use api::read::trades::TradesError;
use api::types::system::{DashboardSummary, ReadinessItem, RiskSettings, Venues};
use api::types::text::NoFields;
use api::types::trading::{Growth, Statistics, StatsRequest};
use intellect_core::time::TsNs;
use std::num::NonZeroU32;
use storage::read::trading::Moment;

impl Trades {
    /// `dashboard.summary`.
    pub(crate) fn dashboard(
        &mut self,
        readiness: Vec<ReadinessItem>,
    ) -> Result<DashboardSummary, EngineError> {
        self.look()?;
        let today = self.of_now(|seen| Ok(seen.today()))?;
        Ok(DashboardSummary { readiness, today })
    }

    /// Until the core has said something, its accounts would look like none.
    fn hears_the_core(&mut self) -> Result<(), EngineError> {
        self.waits_until(|own| own.from.view.is_none() || own.now.view.is_some())
    }

    /// `venues.list`.
    pub(crate) fn venues(&mut self, NoFields {}: NoFields) -> Result<Venues, EngineError> {
        self.hears_the_core()?;
        Ok(overview::venues(self.now.view.as_deref()))
    }

    /// `risk.settings`.
    pub(crate) fn risk_settings(
        &mut self,
        NoFields {}: NoFields,
    ) -> Result<RiskSettings, EngineError> {
        self.hears_the_core()?;
        let config = self.from.in_force.now();
        let (view, environment) = (self.now.view.as_deref(), self.from.modes.environment());
        Ok(overview::risk_settings(
            config.risk().clone(),
            view,
            environment,
        ))
    }

    /// `stats.single`.
    pub(crate) fn statistics(&mut self, request: StatsRequest) -> Result<Statistics, EngineError> {
        let now = self.from.clock.ts_ns();
        let since = request.days.and_then(|days| self.first_of(days, now));
        let ended = self.ended(|moment| Ended::of_book(moment, request.book.0, since))?;
        Ok(ended.statistics(&self.around(now)))
    }

    /// `portfolio.growth`.
    pub(crate) fn growth(&mut self, NoFields {}: NoFields) -> Result<Growth, EngineError> {
        let ended = self.ended(Ended::of_all)?;
        Ok(ended.growth(&self.around(self.from.clock.ts_ns())))
    }

    fn ended(
        &mut self,
        read: impl FnOnce(&Moment<'_>) -> Result<Ended, TradesError>,
    ) -> Result<Ended, EngineError> {
        let moment = self.from.reader.moment().map_err(TradesError::from);
        moment.and_then(|moment| read(&moment)).map_err(not_shown)
    }

    /// The first moment of so many days up to today, in New York. `None` when that is before every
    /// date.
    pub(super) fn first_of(&self, days: NonZeroU32, now: TsNs) -> Option<TsNs> {
        const DAY: i64 = 24 * 60 * 60 * 1_000_000_000;
        let [midnight, _] = self.day_at(now)?;
        // From noon, so that a day of 23 or 25 hours leads to no other date.
        let back = DAY.checked_mul(i64::from(days.get()) - 1)?;
        let noon = midnight.0.checked_add(DAY / 2)?.checked_sub(back)?;
        self.day_at(TsNs(noon)).map(|[first, _]| first)
    }
}
