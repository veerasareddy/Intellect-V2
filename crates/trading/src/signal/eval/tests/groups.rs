//! `ALL`, `ANY` and `NOT` (12 §10), what stands in the record, and the needs of a whole tree.

use super::*;
use SkipReason::{FrameNotBuilt, NoBars, RuleUnsupported, Stale};
use Verdict::{Fail, Pass, Skip};
use intellect_core::num::Reading;

/// The four instruments, one for each result that a member can have: a close of 50 against 40, and
/// a chart that is not current.
fn scene() -> Scene {
    let on = |instrument, current| {
        let look_at = LookAt::Instrument(instrument);
        let whole = chart(look_at, TimeFrame::Min5, bars(&[["50", "50"]]), Vec::new());
        (look_at, Chart { current, ..whole })
    };
    let (spx, up) = on(InstrumentId::Spx, true);
    let (spy, old) = on(InstrumentId::Spy, false);
    Scene::new().with(spx, up).with(spy, old)
}

fn member(gives: Verdict) -> Value {
    let (look_at, relation, time_frame) = match gives {
        Pass => ("SPX", "above", "5m"),
        Fail => ("SPX", "below", "5m"),
        Skip(Stale) => ("SPY", "above", "5m"),
        Skip(FrameNotBuilt) => ("QQQ", "above", "5m"),
        Skip(other) => panic!("{other:?}"),
    };
    json!({ "type": "price_level", "look_at": look_at, "time_frame": time_frame,
        "relation": relation, "level": "40" })
}

/// The rule of 12 §10 in its own words, without an order: the order only decides which SKIP it is
/// and where a group stops.
fn expected(kind: &str, members: &[Verdict]) -> (Verdict, usize) {
    let first = |wanted: &dyn Fn(&Verdict) -> bool| members.iter().position(wanted);
    let all = members.len();
    match kind {
        "ALL" => first(&|it| *it != Pass).map_or((Pass, all), |at| (members[at], at + 1)),
        "ANY" => first(&|it| *it == Pass).map_or_else(
            || {
                let skipped = first(&|it| matches!(it, Skip(_)));
                (skipped.map_or(Fail, |at| members[at]), all)
            },
            |at| (Pass, at + 1),
        ),
        "NOT" => first(&|it| *it != Fail).map_or((Pass, all), |at| {
            let given = members[at];
            (if given == Pass { Fail } else { given }, at + 1)
        }),
        other => panic!("{other}"),
    }
}

#[test]
fn t_stu_007_a_group_judges_in_order_stops_and_records_every_member() {
    let (scene, results) = (scene(), [Pass, Fail, Skip(Stale), Skip(FrameNotBuilt)]);
    let mut mixes: Vec<Vec<Verdict>> = vec![vec![]];
    let mut judged = 0;
    for _ in 0..4 {
        let longer = mixes.iter().flat_map(|mix| {
            results.map(|result| {
                let mut mix = mix.clone();
                mix.push(result);
                mix
            })
        });
        mixes = longer.collect();
        for (mix, kind) in mixes
            .iter()
            .flat_map(|mix| ["ALL", "ANY", "NOT"].map(|it| (mix, it)))
        {
            let members: Vec<_> = mix.iter().map(|result| member(*result)).collect();
            let conditions = group(json!({ "group": kind, "members": members }));
            assert_eq!(SHIPPED.check(&conditions, WIDE), Ok(()));
            let (verdict, nodes) = scene.evaluate(&SHIPPED.compile(&conditions));
            let (wanted, reached) = expected(kind, mix);
            assert_eq!(verdict, wanted, "{kind} {mix:?}");
            let recorded: Vec<_> = nodes.iter().map(|node| node.verdict).collect();
            let mut wanted = vec![Some(wanted)];
            wanted.extend(
                mix.iter()
                    .enumerate()
                    .map(|(at, given)| (at < reached).then_some(*given)),
            );
            assert_eq!(recorded, wanted, "{kind} {mix:?}");
            let paths: Vec<_> = nodes.iter().skip(1).map(|node| node.path.clone()).collect();
            let count = u16::try_from(mix.len()).unwrap();
            assert_eq!(paths, (0..count).map(|at| vec![at]).collect::<Vec<_>>());
            judged += 1;
        }
    }
    assert_eq!(judged, 3 * (4 + 16 + 64 + 256));
}

const WIDE: Limits = Limits {
    group_depth: 5,
    conditions: 40,
};

#[test]
fn t_stu_007_what_was_not_reached_is_recorded_with_all_that_is_in_it() {
    let tree = json!({ "group": "ALL", "members": [
        { "group": "ANY", "members": [member(Pass), member(Fail)] },
        member(Fail),
        { "group": "NOT", "members": [
            member(Pass),
            { "group": "ALL", "members": [member(Fail)] },
        ] },
    ] });
    let (verdict, nodes) = scene().evaluate(&SHIPPED.compile(&group(tree)));
    assert_eq!(verdict, Fail);
    let recorded = nodes.iter().map(|node| {
        let kind = match &node.node {
            Node::Group(kind) => kind.to_string(),
            Node::Condition { rule_type, .. } => rule_type.clone(),
        };
        (node.path.clone(), kind, node.verdict)
    });
    let level = "price_level";
    let expected = [
        (vec![], "ALL", Some(Fail)),
        (vec![0], "ANY", Some(Pass)),
        (vec![0, 0], level, Some(Pass)),
        (vec![0, 1], level, None),
        (vec![1], level, Some(Fail)),
        (vec![2], "NOT", None),
        (vec![2, 0], level, None),
        (vec![2, 1], "ALL", None),
        (vec![2, 1, 0], level, None),
    ];
    let expected = expected.map(|(path, kind, verdict)| (path, kind.to_owned(), verdict));
    assert_eq!(recorded.collect::<Vec<_>>(), expected);
}

/// What a condition compared stands in the record, also of a FAIL. A number of the definition is
/// there too, so that the record can be read alone.
#[test]
fn t_stu_007_the_record_holds_the_values_that_were_compared() {
    let spx = LookAt::Instrument(InstrumentId::Spx);
    let values = |rule: Value, bars: Vec<Bar>, lines: Vec<Line>| {
        let mut rule = rule;
        rule["look_at"] = json!("SPX");
        rule["time_frame"] = json!("5m");
        let chart = chart(spx, TimeFrame::Min5, bars, lines);
        let conditions = SHIPPED.compile(&group(alone(&rule)));
        let (_, mut nodes) = Scene::new().with(spx, chart).evaluate(&conditions);
        let Some(NodeResult {
            node:
                Node::Condition {
                    values,
                    look_at,
                    time_frame,
                    ..
                },
            verdict,
            ..
        }) = nodes.pop()
        else {
            panic!("no condition");
        };
        assert_eq!((look_at, time_frame), (spx, TimeFrame::Min5));
        let shown = values.into_iter().map(|(name, value)| match value {
            EvidenceValue::Reading(value) => format!("{name} {value}"),
            other => panic!("{other:?}"),
        });
        (verdict.unwrap(), shown.collect::<Vec<_>>())
    };
    let fifty = |count: usize| bars(&vec![["50", "50"]; count]);
    let ema = |length, given: &[&str]| line(Indicator::Ema { length }, given);
    let cross = json!({ "type": "ema_cross", "fast": 8, "slow": 21, "direction": "above" });
    let lines = || vec![ema(8, &["10.01", "9.99"]), ema(21, &["10.00", "10.005"])];
    let all = [
        "fast 10.01",
        "fast_1_back 9.99",
        "slow 10.00",
        "slow_1_back 10.005",
    ];
    assert_eq!(
        values(cross.clone(), fifty(2), lines()),
        (Pass, all.map(str::to_owned).into())
    );
    // The value that is missing is not there, and the others are.
    let mut with_a_hole = lines();
    with_a_hole[0].values[1] = None;
    let others = ["fast 10.01", "slow 10.00", "slow_1_back 10.005"];
    let others = (Skip(SkipReason::NoValue), others.map(str::to_owned).into());
    assert_eq!(values(cross, fifty(2), with_a_hole), others);
    let slope = json!({ "type": "ema_slope", "length": 8, "direction": "rising", "bars": 2 });
    let given = values(slope, fifty(3), vec![ema(8, &["10.02", "10.03", "10.00"])]);
    let all = ["ema 10.02", "ema_1_back 10.03", "ema_2_back 10.00"];
    assert_eq!(given, (Fail, all.map(str::to_owned).into()));
    let level = json!({ "type": "price_level", "relation": "above", "level": "49.5" });
    let all = ["close 50.00", "level 49.50"].map(str::to_owned);
    assert_eq!(values(level, fifty(1), vec![]), (Pass, all.into()));
}

/// "All of nothing" and "none of nothing" would be true. Validate refuses such a group, and should
/// one get past it, it lets no entry through.
#[test]
fn an_empty_group_is_never_true() {
    for kind in ["ALL", "ANY", "NOT"] {
        let empty = json!({ "group": kind, "members": [] });
        for tree in [
            empty.clone(),
            json!({ "group": "ALL", "members": [empty] }),
            json!({ "group": "NOT", "members": [empty] }),
        ] {
            let refused = SHIPPED.check(&group(tree.clone()), WIDE).unwrap_err();
            assert_eq!(refused.why, Why::EmptyGroup, "{tree}");
            let verdict = scene().verdict(&SHIPPED.compile(&group(tree)));
            assert_eq!(verdict, Skip(RuleUnsupported), "{kind}");
        }
    }
}

/// A stored version can name what a later catalogue no longer has (12 §9.1). It does not get
/// another meaning, and nothing beside it is judged otherwise.
#[test]
fn t_stu_004_a_condition_that_the_engine_does_not_know_is_a_skip() {
    let gone = json!({ "type": "trend_decision", "look_at": "SPX", "time_frame": "5m",
        "state": "LEAN_UP" });
    for (tree, wanted) in [
        (alone(&gone), Skip(RuleUnsupported)),
        (
            json!({ "group": "NOT", "members": [gone] }),
            Skip(RuleUnsupported),
        ),
        (
            json!({ "group": "ANY", "members": [gone, member(Fail)] }),
            Skip(RuleUnsupported),
        ),
        (
            json!({ "group": "ANY", "members": [gone, member(Pass)] }),
            Pass,
        ),
        (
            json!({ "group": "ALL", "members": [member(Fail), gone] }),
            Fail,
        ),
    ] {
        let conditions = SHIPPED.compile(&group(tree.clone()));
        assert_eq!(scene().verdict(&conditions), wanted, "{tree}");
    }
    assert_eq!(SHIPPED.compile(&group(alone(&gone))).needs(), []);
    // What stands beside it still gets its bars, whichever of the two is written first.
    let own = SHIPPED.compile(&group(alone(&member(Pass)))).needs();
    assert_eq!(own.len(), 1);
    for members in [[&gone, &member(Pass)], [&member(Pass), &gone]] {
        let both = json!({ "group": "ANY", "members": members });
        assert_eq!(SHIPPED.compile(&group(both)).needs(), own);
    }
}

#[test]
fn a_condition_on_the_strike_without_a_strike_and_an_instrument_that_is_not_there_are_skips() {
    let on = |look_at: &str| {
        let level = json!({ "type": "price_level", "look_at": look_at, "time_frame": "5m",
            "relation": "above", "level": "40" });
        SHIPPED.compile(&group(alone(&level)))
    };
    let mut scene = scene();
    assert_eq!(scene.verdict(&on("OPTION_STRIKE")), Skip(FrameNotBuilt));
    scene.instruments.clear();
    assert_eq!(scene.verdict(&on("SPX")), Skip(FrameNotBuilt));
    // A strike is as good as the feed of its underlying, so without that one nothing is known.
    let look_at = LookAt::OptionStrike;
    let own = chart(look_at, TimeFrame::Min5, bars(&[["50", "50"]]), Vec::new());
    let alone = scene.with(look_at, own);
    assert_eq!(alone.verdict(&on("OPTION_STRIKE")), Skip(FrameNotBuilt));
}

#[test]
fn a_condition_reads_the_chart_of_its_own_time_frame() {
    for look_at in [LookAt::Instrument(InstrumentId::Spx), LookAt::OptionStrike] {
        let of = |time_frame, close| chart(look_at, time_frame, bars(&[["50", close]]), Vec::new());
        let scene = Scene::new().with(look_at, of(TimeFrame::Min2, "30"));
        let scene = scene.with(look_at, of(TimeFrame::Min5, "50"));
        for (time_frame, wanted) in [("2m", Fail), ("5m", Pass), ("15m", Skip(FrameNotBuilt))] {
            let level = json!({ "type": "price_level", "look_at": look_at,
                "time_frame": time_frame, "relation": "above", "level": "40" });
            let conditions = SHIPPED.compile(&group(alone(&level)));
            assert_eq!(scene.verdict(&conditions), wanted, "{level}");
        }
    }
}

#[test]
fn a_strike_is_as_current_as_the_feed_of_its_own_underlying() {
    let level = json!({ "type": "price_level", "look_at": "OPTION_STRIKE", "time_frame": "5m",
        "relation": "above", "level": "40" });
    let conditions = SHIPPED.compile(&group(alone(&level)));
    let verdict = |stale| {
        let mut scene = Scene::new();
        scene.strike("QQQ:QQQ:20270310:500:C");
        scene.instrument(stale).feed = FeedQuality::Stale;
        let look_at = LookAt::OptionStrike;
        let own = chart(look_at, TimeFrame::Min5, bars(&[["50", "50"]]), Vec::new());
        scene.with(look_at, own).verdict(&conditions)
    };
    assert_eq!(verdict(InstrumentId::Qqq), Skip(Stale));
    assert_eq!(verdict(InstrumentId::Spx), Pass);
}

/// The first of several reasons is always the same one.
#[test]
fn a_chart_with_several_faults_gives_one_reason() {
    let spx = LookAt::Instrument(InstrumentId::Spx);
    let ema = json!({ "type": "price_vs_ema", "look_at": "SPX", "time_frame": "5m",
        "length": 21, "relation": "above" });
    let conditions = SHIPPED.compile(&group(alone(&ema)));
    for (stored_bars, current, wanted) in [
        (0, false, NoBars),
        (20, false, Stale),
        (20, true, SkipReason::InsufficientBars),
        (21, true, SkipReason::NotBuilt),
    ] {
        let whole = chart(spx, TimeFrame::Min5, bars(&[["50", "50"]]), Vec::new());
        let faulty = Chart {
            stored_bars,
            current,
            ..whole
        };
        assert_eq!(
            Scene::new().with(spx, faulty).verdict(&conditions),
            Skip(wanted)
        );
    }
}

#[test]
fn the_needs_of_a_tree_are_one_for_each_chart_with_the_most_that_any_condition_asks() {
    let on = |look_at: &str, time_frame: &str, mut rule: Value| {
        rule["look_at"] = json!(look_at);
        rule["time_frame"] = json!(time_frame);
        rule
    };
    let relation = json!({ "type": "ema_relation", "fast": 8, "slow": 21, "relation": "above" });
    let slope = json!({ "type": "ema_slope", "length": 30, "direction": "rising", "bars": 4 });
    let candles = json!({ "type": "consecutive_candles", "count": 3, "colour": "red" });
    let tree = json!({ "group": "ALL", "members": [
        on("SPX", "5m", relation.clone()),
        { "group": "ANY", "members": [
            on("OPTION_STRIKE", "5m", candles),
            on("SPX", "5m", slope),
            on("SPX", "2m", relation.clone()),
        ] },
        on("SPX", "5m", relation),
    ] });
    let need = |look_at, time_frame, warmup_bars, bars, lengths: &[u32]| ChartNeed {
        look_at,
        time_frame,
        warmup_bars,
        bars,
        indicators: lengths
            .iter()
            .map(|&length| Indicator::Ema { length })
            .collect(),
    };
    let spx = LookAt::Instrument(InstrumentId::Spx);
    let expected = [
        need(spx, TimeFrame::Min5, 35, 5, &[8, 21, 30]),
        need(LookAt::OptionStrike, TimeFrame::Min5, 3, 3, &[]),
        need(spx, TimeFrame::Min2, 21, 1, &[8, 21]),
    ];
    assert_eq!(SHIPPED.compile(&group(tree)).needs(), expected);
}

/// A price and the line beside it are compared on one scale.
#[test]
fn a_price_reads_as_the_same_number() {
    assert_eq!(
        reading("4.25"),
        Some(Reading::from_millionths(px("4.25").micros()))
    );
}
