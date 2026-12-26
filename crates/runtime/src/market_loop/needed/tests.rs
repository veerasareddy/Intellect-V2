use super::*;
use crate::market_loop::books::tests::Held;
use crate::market_loop::chart::tests::bars;
use crate::market_loop::snapshot::tests::shipped_plan;
use crate::market_loop::tests::{at, logged};
use intellect_core::scope::InstrumentId;

/// REQ-A-012. The plan gives the lines as a set, which has another order each time.
#[test]
fn the_same_plan_gives_the_same_lines_in_the_same_order() {
    let plan = shipped_plan("order");
    let first = Needs::of(&plan).charts;
    for _ in 0..50 {
        assert_eq!(Needs::of(&plan).charts, first);
    }
}

/// Never a value on a chart whose rule cannot be what it says.
#[test]
fn a_line_that_does_not_fit_its_time_frame_leaves_the_chart_without_lines() {
    let held = Held::new();
    let books = &held.books;
    let key = SeriesKey::Instrument(InstrumentId::Spx);
    let series = |time_frame| books.series(key.clone(), time_frame);
    let chart = (Subscription::Series(key.clone()), TimeFrame::Min2);
    let range = vec![Indicator::OpeningHigh { minutes: 5 }];
    let needs = Needs {
        charts: [(chart, (2, range))].into(),
        min_bars: 200,
    };
    let mut drawn = None;
    let lines = logged(|| drawn = Drawn::of(&needs, &books.registry, series(TimeFrame::Min2)));
    let line = "ERROR no lines on the chart of SPX: no whole number of bars of 120 seconds fills \
                an opening range of 5 minutes";
    assert_eq!(lines, [line]);
    let bars = bars(at(9, 30, 0), 2, 5, 5_990, None);
    let mut drawn = drawn.unwrap();
    drawn.follow(&bars, &bars, true, Some(at(9, 30, 0)));
    assert_eq!((drawn.chart.bars.len(), drawn.chart.lines.len()), (2, 0));
    assert!(Drawn::of(&needs, &books.registry, series(TimeFrame::Min5)).is_none());
}
