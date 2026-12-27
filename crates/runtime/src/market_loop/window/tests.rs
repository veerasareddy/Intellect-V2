use super::*;
use intellect_core::enums::BarOrigin;
use intellect_core::num::Px;

fn bars(count: i64) -> Vec<Bar> {
    let bar = |at| Bar {
        ts: TsNs(at * 10),
        open: Px::from_micros(at),
        high: Px::from_micros(at),
        low: Px::from_micros(at),
        close: Px::from_micros(at),
        volume: None,
        origin: BarOrigin::Live,
        partial: false,
    };
    (0..count).map(bar).collect()
}

/// A bar begins at each tenth. The window has the bars of both fills and so many around them.
#[test]
fn t_study_003_the_window_has_the_bar_of_each_fill() {
    for (count, fills, expected) in [
        (50, [205, 251], Some((17, 28))),
        // A fill at the first moment of a bar belongs to it.
        (50, [200, 250], Some((17, 28))),
        (50, [199, 249], Some((16, 27))),
        (50, [205, 205], Some((17, 23))),
        // There are no more on either side.
        (24, [15, 235], Some((0, 24))),
        // The bar of the last fill has not closed yet.
        (21, [205, 251], Some((17, 21))),
        (0, [205, 251], None),
    ] {
        let found = cut(&bars(count), fills.map(TsNs), [3, 2]);
        let ends = found.map(|bars| {
            let at = |bar: Option<&Bar>| bar.unwrap().ts.0 / 10;
            (at(bars.first()), at(bars.last()) + 1)
        });
        assert_eq!(ends, expected, "{count} {fills:?}");
    }
    // The beginning of the trade is not kept any more, and nothing is shown in its place.
    let rest = bars(50).split_off(30);
    assert_eq!(cut(&rest, [TsNs(205), TsNs(310)], [3, 2]), None);
}
