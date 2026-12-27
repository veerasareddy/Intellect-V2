//! The bars around a trade that its study shows (10 §3c), cut out of what the market store holds, and
//! their charts.

#[cfg(test)]
mod tests;

use super::Market;
use super::chart::Chart;
use api::types::trading::StudyCharts;
use intellect_core::contract::ContractId;
use intellect_core::market_types::{Bar, SeriesKey};
use intellect_core::rule::TimeFrame;
use intellect_core::time::TsNs;
use market::registry::Registry;
use std::sync::Arc;

/// How many bars the window has before the bar of the first fill and after that of the last one.
const OF_OPTION: [usize; 2] = [30, 20];
const OF_INSTRUMENT: [usize; 2] = [14, 8];

/// The raw bars, the oldest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Window {
    /// In 15 minutes.
    pub(crate) instrument: Vec<Bar>,
    /// In 2 minutes.
    pub(crate) option: Vec<Bar>,
}

impl Window {
    /// The lines are calculated from these bars alone. So a study shows the same whether its bars
    /// still come from the market store or from the window that was kept.
    pub(crate) fn charts(&self, registry: &Arc<Registry>, contract: ContractId) -> StudyCharts {
        let instrument = SeriesKey::Instrument(contract.underlying().into());
        let option = SeriesKey::Contract(contract);
        StudyCharts {
            instrument: Chart::over(registry, instrument, TimeFrame::Min15, &self.instrument),
            option: Chart::over(registry, option, TimeFrame::Min2, &self.option),
        }
    }
}

impl Market {
    /// The window of a trade in this option with its first and its last fill at these times. `None`
    /// when the bars of its beginning are not there any more.
    pub(crate) fn window(&self, contract: &ContractId, fills: [TsNs; 2]) -> Option<Window> {
        let books = self.books()?;
        let around = |key, time_frame, counts| {
            let series = books.series(key, time_frame);
            cut(books.bars.bars(&series), fills, counts)
        };
        let instrument = SeriesKey::Instrument(contract.underlying().into());
        let option = SeriesKey::Contract(contract.clone());
        Some(Window {
            instrument: around(instrument, TimeFrame::Min15, OF_INSTRUMENT)?,
            option: around(option, TimeFrame::Min2, OF_OPTION)?,
        })
    }
}

fn cut(bars: &[Bar], [first, last]: [TsNs; 2], [before, after]: [usize; 2]) -> Option<Vec<Bar>> {
    let begun = |at: TsNs| bars.partition_point(|bar| bar.ts.0 <= at.0);
    let of_first = begun(first).checked_sub(1)?;
    let from = of_first.saturating_sub(before);
    let to = begun(last).saturating_add(after).min(bars.len());
    bars.get(from..to).map(<[Bar]>::to_vec)
}
