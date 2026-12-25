//! The rules on bars of the shipped calendar with the lines of the real indicator library: how many
//! bars each one needs, and how long bars are kept for that (11 §4, 12 §10).

use super::*;
use intellect_core::rule::{ParamType, Primitive};
use intellect_core::scope::UnderlyingId;
use market::bars::Retention;
use market::indicators::Indicators;
use market::registry::Registry;

static REGISTRY: LazyLock<Arc<Registry>> = LazyLock::new(|| Arc::new(Registry::shipped().unwrap()));

const SPY: InstrumentId = InstrumentId::Spy;

/// So many completed bars of SPY from the first session of the calendar on, the oldest first. The
/// prices go up and down without a pattern, and are the same on every run.
fn walk(time_frame: TimeFrame, count: u32) -> Vec<Bar> {
    let step = time_frame.seconds() * 1_000_000_000;
    let opens = REGISTRY.sessions(SPY).flat_map(|session| {
        let (open, close) = (session.regular.open.0, session.regular.close.0);
        let bars = (0..).map(move |bar| open + bar * step);
        bars.take_while(move |ts| *ts < close)
    });
    let (mut seed, mut last) = (7_u64, 500_000_000_i64);
    let mut random = move |below: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i64::try_from((seed >> 33) % below).unwrap()
    };
    let bars = opens.take(usize::try_from(count).unwrap()).map(|ts| {
        let open = last;
        last += (random(201) - 100) * 10_000;
        let (above, below) = (random(50) * 10_000, random(50) * 10_000);
        Bar {
            ts: TsNs(ts),
            open: Px::from_micros(open),
            high: Px::from_micros(open.max(last) + above),
            low: Px::from_micros(open.min(last) - below),
            close: Px::from_micros(last),
            volume: Some(Qty::new(1_000 + random(9_000))),
            origin: BarOrigin::Live,
            partial: false,
        }
    });
    let bars: Vec<_> = bars.collect();
    assert_eq!(
        bars.len(),
        usize::try_from(count).unwrap(),
        "the calendar is too short"
    );
    bars
}

/// The chart that the market side makes of these bars for a need.
fn chart_for(need: &ChartNeed, stored: &[Bar]) -> Chart {
    let keep = usize::try_from(need.bars).unwrap();
    let registry = Arc::clone(&REGISTRY);
    let lines = Indicators::new(registry, SPY, need.time_frame, &need.indicators, keep);
    let mut lines = lines.unwrap();
    assert_eq!(lines.follow(stored, stored), []);
    let bars = stored.iter().rev().take(keep).cloned().collect();
    Chart {
        stored_bars: u32::try_from(stored.len()).unwrap(),
        ..chart(
            LookAt::Instrument(SPY),
            need.time_frame,
            bars,
            lines.lines(),
        )
    }
}

/// The condition of an entry with this number for each length, `None`: with its default.
fn condition(entry: &Primitive, time_frame: &str, longest: Option<bool>) -> Value {
    let mut condition = json!({ "type": entry.rule_type, "look_at": "SPY",
        "time_frame": time_frame });
    for param in &entry.params {
        condition[&param.name] = match &param.value_type {
            ParamType::Int { min, max, default } => match longest {
                Some(true) => json!(max),
                Some(false) => json!(min),
                None => json!(default),
            },
            ParamType::Decimal { default, .. } => json!(default),
            ParamType::Choice { default, .. } => json!(default),
        };
    }
    condition
}

fn conditions_of(condition: &Value) -> (Conditions, ChartNeed) {
    let tree = group(alone(condition));
    assert_eq!(SHIPPED.check(&tree, WIDE), Ok(()), "{condition}");
    let conditions = SHIPPED.compile(&tree);
    let mut needs = conditions.needs();
    let need = needs.pop().unwrap();
    assert_eq!(needs, [], "{condition}");
    (conditions, need)
}

const WIDE: Limits = Limits {
    group_depth: 1,
    conditions: 1,
};

fn judged(conditions: &Conditions, chart: Chart) -> Verdict {
    Scene::new()
        .with(LookAt::Instrument(SPY), chart)
        .verdict(conditions)
}

/// Every condition with its shortest, usual and longest lengths. The opening range is as long as
/// the time frame allows.
fn every_length(mut each: impl FnMut(&Primitive, &Value)) {
    for entry in SHIPPED.rules() {
        if entry.rule_type == "price_vs_orb" {
            for (time_frame, minutes) in [
                ("1m", 60),
                ("1m", 5),
                ("5m", 30),
                ("15m", 15),
                ("30m", 60),
                ("1h", 60),
            ] {
                let mut condition = condition(entry, time_frame, None);
                condition["minutes"] = json!(minutes);
                each(entry, &condition);
            }
            continue;
        }
        for longest in [Some(false), None, Some(true)] {
            each(entry, &condition(entry, "5m", longest));
        }
    }
}

#[test]
fn t_stu_006_with_exactly_the_bars_of_its_warm_up_every_condition_has_a_result() {
    every_length(|entry, condition| {
        let (conditions, need) = conditions_of(condition);
        let bars = walk(need.time_frame, need.warmup_bars);
        let given = judged(&conditions, chart_for(&need, &bars));
        assert!(!matches!(given, Verdict::Skip(_)), "{condition}: {given:?}");
        let (_, fewer) = bars.split_first().unwrap();
        let given = judged(&conditions, chart_for(&need, fewer));
        let reason = if fewer.is_empty() {
            SkipReason::NoBars
        } else {
            SkipReason::InsufficientBars
        };
        assert_eq!(given, skip(reason), "{condition}");
        assert!(need.warmup_bars <= entry.warmup_bars.get(), "{condition}");
    });
}

/// The number of the file against the library itself: how many bars it takes until every line that
/// the condition reads has its values. The conditions that ask for more are named here.
#[test]
fn t_stu_006_a_warm_up_is_what_the_indicator_library_needs() {
    let more = |rule_type: &str| match rule_type {
        "ema_cross_sustained"
        | "ema_slope"
        | "macd_cross"
        | "macd_relation"
        | "adx_threshold"
        | "ha_candles"
        | "price_move" => 1,
        "moxy_momentum" | "moxy_cross_signal" => 26,
        "moxy_accel" => 25,
        "moxy_zero" | "moxy_cross_zero" => 34,
        _ => 0,
    };
    every_length(|entry, condition| {
        let (conditions, need) = conditions_of(condition);
        let bars = walk(need.time_frame, need.warmup_bars);
        let has_a_result = |count: u32| {
            let chart = Chart {
                stored_bars: need.warmup_bars,
                ..chart_for(&need, &bars[..usize::try_from(count).unwrap()])
            };
            !matches!(judged(&conditions, chart), Verdict::Skip(_))
        };
        let enough = need.warmup_bars - more(&entry.rule_type);
        assert!(
            has_a_result(enough),
            "{condition}: {enough} bars are too few"
        );
        assert!(
            !has_a_result(enough - 1),
            "{condition}: {} are enough",
            enough - 1
        );
    });
}

/// The same bars give the same result, however they arrived (12 §10).
#[test]
fn t_stu_006_the_same_bars_give_the_same_result_and_the_same_values() {
    every_length(|_, condition| {
        let (conditions, need) = conditions_of(condition);
        let bars = walk(need.time_frame, need.warmup_bars + 40);
        let keep = usize::try_from(need.bars).unwrap();
        let registry = Arc::clone(&REGISTRY);
        let lines = Indicators::new(registry, SPY, need.time_frame, &need.indicators, keep);
        let mut lines = lines.unwrap();
        for count in 1..=bars.len() {
            lines.follow(&bars[..count], &bars[count - 1..count]);
        }
        let at_once = chart_for(&need, &bars);
        let one_by_one = Chart {
            lines: lines.lines(),
            ..at_once.clone()
        };
        let evaluate = |chart: &Chart| {
            let scene = Scene::new().with(LookAt::Instrument(SPY), chart.clone());
            scene.evaluate(&conditions)
        };
        assert_eq!(evaluate(&at_once), evaluate(&one_by_one), "{condition}");
        assert_eq!(evaluate(&at_once), evaluate(&at_once), "{condition}");
    });
}

/// After a missing bar the volume of the session is not known any more, so VWAP has no value until
/// the next one (ADR-0052), and a condition on it is judged on neither side.
#[test]
fn a_condition_on_vwap_is_a_skip_after_a_missing_bar_and_judged_again_in_the_next_session() {
    let on = |relation: &str| {
        conditions_of(
            &json!({ "type": "vwap_relation", "look_at": "SPY", "time_frame": "5m",
            "relation": relation }),
        )
    };
    let whole = walk(TimeFrame::Min5, 100);
    let mut holed = whole.clone();
    holed.remove(30);
    // A session has 78 bars of five minutes.
    for (count, is_known) in [(30, true), (31, false), (77, false), (78, true), (99, true)] {
        let results = ["above", "below"].map(|relation| {
            let (conditions, need) = on(relation);
            judged(&conditions, chart_for(&need, &holed[..count]))
        });
        if is_known {
            assert!(results.contains(&Verdict::Pass), "{count}: {results:?}");
        } else {
            assert_eq!(results, [skip(SkipReason::NoValue); 2], "{count}");
        }
    }
}

const FILE: &str = include_str!("../../../../../../content/rules/catalogue.toml");

/// `Retention` reads the catalogue, so a longer number in the file keeps more bars with no other
/// change.
#[test]
fn t_md_025_a_longer_warm_up_in_the_file_keeps_more_bars() {
    let longest = SHIPPED
        .rules()
        .iter()
        .map(|entry| entry.warmup_bars.get())
        .max();
    assert_eq!(longest, Some(401));
    assert_eq!(FILE.matches("warmup_bars = 401\n").count(), 1);
    let longer = FILE.replace("warmup_bars = 401\n", "warmup_bars = 480\n");
    let longer = Catalogue::read(&longer).unwrap();
    // Late enough for the calendar to reach back so far on the daily frame.
    let now = REGISTRY.sessions(SPY).next_back().unwrap().regular.open;
    let sessions_kept = |catalogue: &Catalogue, instrument, time_frame| {
        let retention = Retention::new(catalogue.rules(), 5);
        let from = retention.underlying(&REGISTRY, instrument, time_frame, now, None);
        let from: TsNs = from.unwrap();
        let before_today = REGISTRY.sessions(instrument).rev().skip(1);
        let opens = before_today.map(|it| it.extended.unwrap_or(it.regular).open.0);
        opens.filter(|open| from.0 <= *open).count()
    };
    for (time_frame, shipped, with_longer) in [
        // 390 bars of one minute are a session, 78 of five, 26 of fifteen.
        (TimeFrame::Min1, 2, 2),
        (TimeFrame::Min5, 6, 7),
        (TimeFrame::Min15, 16, 19),
        (TimeFrame::Day1, 401, 480),
    ] {
        for instrument in [InstrumentId::Spy, InstrumentId::Qqq] {
            let kept = sessions_kept(&SHIPPED, instrument, time_frame);
            assert_eq!(kept, shipped, "{instrument} {time_frame:?}");
            let kept = sessions_kept(&longer, instrument, time_frame);
            assert_eq!(kept, with_longer, "{instrument} {time_frame:?}");
        }
    }
    // Options keep their own number of sessions, whatever the conditions need.
    let options = |catalogue: &Catalogue| {
        Retention::new(catalogue.rules(), 5).options(&REGISTRY, UnderlyingId::Spy, now)
    };
    assert_eq!(options(&SHIPPED), options(&longer));
}

/// "A condition with the longest warm-up on the daily frame warms up from stored bars".
#[test]
fn t_md_025_the_longest_warm_up_on_the_daily_frame_is_ready_from_the_bars_that_are_kept() {
    let entry = SHIPPED.rules().iter().max_by_key(|entry| entry.warmup_bars);
    let (conditions, need) = conditions_of(&condition(entry.unwrap(), "1d", Some(true)));
    let now = REGISTRY.sessions(SPY).next_back().unwrap().regular.open;
    let retention = Retention::new(SHIPPED.rules(), 5);
    let from = retention.underlying(&REGISTRY, SPY, TimeFrame::Day1, now, None);
    let from: TsNs = from.unwrap();
    let all = u32::try_from(REGISTRY.sessions(SPY).count()).unwrap();
    let mut kept = walk(TimeFrame::Day1, all);
    kept.retain(|bar| from.0 <= bar.ts.0 && bar.ts.0 < now.0);
    let given = judged(&conditions, chart_for(&need, &kept));
    assert!(!matches!(given, Verdict::Skip(_)), "{given:?}");
    let (_, fewer) = kept.split_first().unwrap();
    let given = judged(&conditions, chart_for(&need, fewer));
    assert_eq!(given, skip(SkipReason::InsufficientBars));
}
