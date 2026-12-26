//! The truth table: every relation of every condition, true, false, exactly equal, missing, stale
//! and turned round, on each thing that it may look at, for a call and for a put.

use super::*;
use intellect_core::rule::ParamType;
use std::collections::BTreeSet;

const VECTORS: &str = include_str!("../../../../../../testdata/golden/rules.json");

struct Vector {
    name: String,
    rule_type: String,
    params: Value,
    /// The parameters with the inverse relation, where the catalogue has one.
    inverse: Option<Value>,
    cases: Vec<Case>,
}

struct Case {
    what: String,
    /// Two of the sides are exactly equal.
    equal: bool,
    bars: Vec<Bar>,
    lines: Vec<Line>,
    gives: Verdict,
    inverse: Option<Verdict>,
    /// Every value that the condition as written puts into the record.
    records: Option<Evidence>,
}

fn vectors() -> Vec<Vector> {
    let file: Value = serde_json::from_str(VECTORS).unwrap();
    let vectors = file["vectors"].as_array().unwrap().iter();
    vectors.map(vector).collect()
}

fn vector(vector: &Value) -> Vector {
    let params = vector["params"].clone();
    let inverse = vector.get("inverse").map(|other| {
        let mut inverse = params.clone();
        for (name, value) in other.as_object().unwrap() {
            inverse[name] = value.clone();
        }
        inverse
    });
    let cases = vector["cases"].as_array().unwrap().iter().map(case);
    let vector = Vector {
        name: vector["name"].as_str().unwrap().to_owned(),
        rule_type: vector["type"].as_str().unwrap().to_owned(),
        params,
        inverse,
        cases: cases.collect(),
    };
    for case in &vector.cases {
        assert_eq!(
            case.inverse.is_some(),
            vector.inverse.is_some(),
            "{}",
            vector.name
        );
    }
    vector
}

fn case(case: &Value) -> Case {
    let texts = |list: &Value| -> Vec<String> { serde_json::from_value(list.clone()).unwrap() };
    let verdict = |text: &Value| match text.as_str().unwrap() {
        "PASS" => Verdict::Pass,
        "FAIL" => Verdict::Fail,
        other => panic!("{other}"),
    };
    let lines = case.get("lines").and_then(Value::as_object);
    let lines: Vec<_> = lines
        .into_iter()
        .flatten()
        .map(|(name, values)| Line {
            indicator: indicator(name),
            values: texts(values).iter().map(|text| reading(text)).collect(),
        })
        .collect();
    let longest = lines.iter().map(|line| line.values.len()).max();
    let bars = case.get("bars").map_or_else(
        || bars(&vec![["50", "50"]; longest.unwrap_or(1)]),
        |given| {
            let given: Vec<[String; 2]> = serde_json::from_value(given.clone()).unwrap();
            let given: Vec<_> = given
                .iter()
                .map(|[open, close]| [&**open, &**close])
                .collect();
            bars(&given)
        },
    );
    let records = case.get("records").map(|records| {
        let records: BTreeMap<String, String> = serde_json::from_value(records.clone()).unwrap();
        let records = records.into_iter();
        let value = |text: String| EvidenceValue::Reading(text.parse().unwrap());
        records.map(|(name, text)| (name, value(text))).collect()
    });
    Case {
        what: case["what"].as_str().unwrap().to_owned(),
        equal: case.get("equal").is_some_and(|equal| equal == true),
        bars,
        lines,
        gives: verdict(&case["gives"]),
        inverse: case.get("inverse").map(verdict),
        records,
    }
}

/// `macd_signal 12 26 9`.
fn indicator(name: &str) -> Indicator {
    let mut words = name.split(' ');
    let kind = words.next().unwrap();
    let numbers: Vec<u32> = words.map(|it| it.parse().unwrap()).collect();
    match (kind, &numbers[..]) {
        ("ema", &[length]) => Indicator::Ema { length },
        ("sma", &[length]) => Indicator::Sma { length },
        ("hma", &[length]) => Indicator::Hma { length },
        ("vwap", []) => Indicator::Vwap,
        ("heikin_ashi_open", []) => Indicator::HeikinAshiOpen,
        ("heikin_ashi_close", []) => Indicator::HeikinAshiClose,
        ("moxy_momentum", []) => Indicator::MoxyMomentum,
        ("moxy_signal", []) => Indicator::MoxySignal,
        ("moxy_histogram", []) => Indicator::MoxyHistogram,
        ("macd", &[fast, slow]) => Indicator::Macd { fast, slow },
        ("macd_signal", &[fast, slow, signal]) => Indicator::MacdSignal { fast, slow, signal },
        ("macd_histogram", &[fast, slow, signal]) => {
            Indicator::MacdHistogram { fast, slow, signal }
        }
        ("rsi", &[length]) => Indicator::Rsi { length },
        ("stochastic_k", &[k]) => Indicator::StochasticK { k },
        ("stochastic_d", &[k, d]) => Indicator::StochasticD { k, d },
        ("adx", &[length]) => Indicator::Adx { length },
        ("plus_di", &[length]) => Indicator::PlusDi { length },
        ("minus_di", &[length]) => Indicator::MinusDi { length },
        ("ema_distance", &[length]) => Indicator::EmaDistance { length },
        ("atr_expansion", &[length]) => Indicator::AtrExpansion { length },
        ("relative_volume", &[length]) => Indicator::RelativeVolume { length },
        ("opening_high", &[minutes]) => Indicator::OpeningHigh { minutes },
        ("opening_low", &[minutes]) => Indicator::OpeningLow { minutes },
        _ => panic!("no indicator is called {name}"),
    }
}

/// A condition of the table on one of the charts that it may look at.
struct Placed {
    label: String,
    look_at: LookAt,
    condition: Value,
    chart: Chart,
    expected: Verdict,
    records: Option<Evidence>,
}

impl Placed {
    fn conditions(&self) -> Conditions {
        SHIPPED.compile(&group(alone(&self.condition)))
    }

    /// The verdicts of the condition alone, under a NOT, and beside a false one in an ANY.
    fn verdicts(&self, given: Chart, prepare: impl Fn(&mut Scene)) -> [Verdict; 3] {
        let mut scene = Scene::new().with(self.look_at, given);
        prepare(&mut scene);
        // In the ANY stands beside it what is false whatever happens to its own instrument.
        let other = match self.own_instrument() {
            InstrumentId::Vix => InstrumentId::Qqq,
            _ => InstrumentId::Vix,
        };
        let never = json!({ "type": "price_level", "look_at": other, "time_frame": "1m",
            "relation": "below", "level": "1" });
        let other = LookAt::Instrument(other);
        let calm = chart(other, TimeFrame::Min1, bars(&[["20", "20"]]), Vec::new());
        let scene = scene.with(other, calm);
        [
            alone(&self.condition),
            json!({ "group": "NOT", "members": [self.condition] }),
            json!({ "group": "ANY", "members": [never, self.condition] }),
        ]
        .map(|tree| scene.verdict(&SHIPPED.compile(&group(tree))))
    }

    /// The one whose feed counts: for a strike its underlying.
    fn own_instrument(&self) -> InstrumentId {
        match self.look_at {
            LookAt::Instrument(instrument) => instrument,
            LookAt::OptionStrike => InstrumentId::Spx,
        }
    }
}

/// Every case of the table, as written and with the inverse relation, on every chart that the
/// catalogue offers for it.
fn every_case(mut judge: impl FnMut(&Placed)) {
    let mut judged = 0;
    for vector in vectors() {
        let entry = entry(&vector.rule_type);
        let inputs = entry.inputs.iter();
        let charts: Vec<_> = inputs
            .flat_map(|input| {
                input
                    .time_frames
                    .iter()
                    .map(|frame| (input.look_at, *frame))
            })
            .collect();
        for case in &vector.cases {
            let sides = [
                (Some(&vector.params), Some(case.gives), &case.records),
                (vector.inverse.as_ref(), case.inverse, &None),
            ];
            for (params, expected, records) in sides {
                let Some((params, expected)) = params.zip(expected) else {
                    continue;
                };
                for (look_at, time_frame) in &charts {
                    let mut condition = params.clone();
                    condition["type"] = json!(vector.rule_type);
                    condition["look_at"] = json!(look_at);
                    condition["time_frame"] = json!(time_frame);
                    let label = format!("{}: {} — {condition}", vector.name, case.what);
                    let (bars, lines) = (case.bars.clone(), case.lines.clone());
                    // An opening range that no whole number of these bars fills.
                    if params.get("minutes").is_some() && !fills(params, *time_frame) {
                        continue;
                    }
                    judged += 1;
                    judge(&Placed {
                        label,
                        look_at: *look_at,
                        condition,
                        chart: chart(*look_at, *time_frame, bars, lines),
                        expected,
                        records: records.clone(),
                    });
                }
            }
        }
    }
    assert!(judged > 5_000, "{judged}");
}

fn fills(params: &Value, time_frame: TimeFrame) -> bool {
    let seconds = params["minutes"].as_i64().unwrap() * 60;
    seconds % time_frame.seconds() == 0
}

fn entry(rule_type: &str) -> &'static intellect_core::rule::Primitive {
    let mut entries = SHIPPED.rules().iter();
    entries.find(|entry| entry.rule_type == rule_type).unwrap()
}

const fn turned_round(verdict: Verdict) -> Verdict {
    match verdict {
        Verdict::Pass => Verdict::Fail,
        Verdict::Fail => Verdict::Pass,
        skip => skip,
    }
}

#[test]
fn t_test_013_every_relation_gives_the_result_of_the_table_for_a_call_and_for_a_put() {
    every_case(|placed| {
        for contract in [CALL, PUT] {
            let verdicts = placed.verdicts(placed.chart.clone(), |scene| {
                if placed.look_at == LookAt::OptionStrike {
                    scene.strike(CALL).contract = contract.parse().unwrap();
                }
            });
            let expected = placed.expected;
            let expected = [expected, turned_round(expected), expected];
            assert_eq!(verdicts, expected, "{}", placed.label);
        }
    });
}

#[test]
fn t_test_013_the_table_has_true_false_and_equal_for_every_choice_of_every_condition() {
    let (vectors, mut seen) = (vectors(), BTreeSet::new());
    for vector in &vectors {
        for case in &vector.cases {
            let sides = [
                (Some(&vector.params), Some(case.gives)),
                (vector.inverse.as_ref(), case.inverse),
            ];
            for (params, verdict) in sides {
                let Some((params, verdict)) = params.zip(verdict) else {
                    continue;
                };
                for (name, value) in params.as_object().unwrap() {
                    let place = format!("{} {name} {value}", vector.rule_type);
                    seen.insert((place.clone(), format!("{verdict:?}")));
                    if case.equal {
                        seen.insert((place, "equal".to_owned()));
                    }
                }
            }
        }
    }
    for entry in SHIPPED.rules() {
        let of_this = |vector: &&Vector| vector.rule_type == entry.rule_type;
        assert!(
            vectors.iter().any(|vector| of_this(&vector)),
            "{}",
            entry.rule_type
        );
        for param in &entry.params {
            let ParamType::Choice { options, .. } = &param.value_type else {
                // Two numbers, so that the usual one in the place of the owner's is found out.
                let own = vectors.iter().filter(of_this);
                let numbers: BTreeSet<_> =
                    own.map(|it| it.params[&param.name].to_string()).collect();
                assert!(numbers.len() > 1, "{} {}", entry.rule_type, param.name);
                continue;
            };
            for option in options {
                let place = format!("{} {} \"{}\"", entry.rule_type, param.name, option.key);
                for what in ["Pass", "Fail", "equal"] {
                    let wanted = (place.clone(), what.to_owned());
                    assert!(seen.contains(&wanted), "{wanted:?}");
                }
            }
        }
    }
}

#[test]
fn t_stu_007_the_record_has_every_value_that_was_compared_under_a_name_of_its_own() {
    let mut recorded = BTreeSet::new();
    every_case(|placed| {
        let Some(records) = &placed.records else {
            return;
        };
        let scene = Scene::new().with(placed.look_at, placed.chart.clone());
        let (_, mut nodes) = scene.evaluate(&placed.conditions());
        let Some(Node::Condition {
            values, rule_type, ..
        }) = nodes.pop().map(|last| last.node)
        else {
            panic!("{}", placed.label);
        };
        assert_eq!(&values, records, "{}", placed.label);
        recorded.insert(rule_type);
    });
    assert_eq!(recorded.len(), SHIPPED.rules().len(), "{recorded:?}");
}

#[test]
fn t_test_013_a_missing_value_is_a_skip_and_never_true() {
    let volume = |indicator| {
        matches!(
            indicator,
            Indicator::Vwap | Indicator::RelativeVolume { .. }
        )
    };
    every_case(|placed| {
        let gives = |chart: Chart, reason: SkipReason| {
            let verdicts = placed.verdicts(chart, |_| {});
            assert_eq!(verdicts, [skip(reason); 3], "{}", placed.label);
        };
        for (line, values) in placed.chart.lines.iter().enumerate() {
            // One value of one line.
            for bar in 0..values.values.len() {
                let mut chart = placed.chart.clone();
                chart.lines[line].values[bar] = None;
                gives(chart.clone(), SkipReason::NoValue);
                chart.bars[bar].volume = None;
                let reads_volume = volume(values.indicator);
                let without = [SkipReason::NoValue, SkipReason::NoVolume];
                gives(chart, without[usize::from(reads_volume)]);
            }
            // The oldest value was not handed on.
            let mut chart = placed.chart.clone();
            chart.lines[line].values.pop();
            gives(chart, SkipReason::NoValue);
            // The whole line was not.
            let mut chart = placed.chart.clone();
            chart.lines.remove(line);
            gives(chart.clone(), SkipReason::NotBuilt);
            // That is an error of the engine, and it is said also when another line has holes.
            for other in &mut chart.lines {
                other.values.fill(None);
            }
            gives(chart, SkipReason::NotBuilt);
        }
        // Fewer bars than the condition reads, where it reads the prices of a bar.
        if placed.chart.lines.is_empty() {
            let mut chart = placed.chart.clone();
            chart.bars.pop();
            gives(chart, SkipReason::InsufficientBars);
        }
    });
}

/// Both prices are there, so this is an error of the engine and no missing value (12 §6).
#[test]
fn a_move_that_no_number_can_hold_is_no_missing_value() {
    let spx = LookAt::Instrument(InstrumentId::Spx);
    for (direction, open, close) in [("up", i64::MIN, 1), ("down", 1, i64::MIN)] {
        let tree = json!({ "type": "price_move", "look_at": "SPX", "time_frame": "5m",
            "direction": direction, "points": "1", "bars": 1 });
        let conditions = SHIPPED.compile(&group(alone(&tree)));
        let mut own = bars(&[["50", "50"]; 3]);
        for bar in &mut own {
            (bar.open, bar.close) = (Px::from_micros(open), Px::from_micros(close));
        }
        let scene = Scene::new().with(spx, chart(spx, TimeFrame::Min5, own, vec![]));
        assert_eq!(scene.verdict(&conditions), skip(SkipReason::NotBuilt));
    }
}

#[test]
fn t_test_013_a_chart_that_is_not_current_is_a_skip_and_never_true() {
    every_case(|placed| {
        let gives = |chart: Chart, reason: SkipReason, prepare: &dyn Fn(&mut Scene)| {
            let verdicts = placed.verdicts(chart, prepare);
            assert_eq!(verdicts, [skip(reason); 3], "{}", placed.label);
        };
        let same = |_: &mut Scene| {};
        let chart = || placed.chart.clone();
        let old = Chart {
            current: false,
            ..chart()
        };
        gives(old, SkipReason::Stale, &same);
        let none = Chart {
            stored_bars: 0,
            ..chart()
        };
        gives(none, SkipReason::NoBars, &same);
        let own = placed.own_instrument();
        for feed in NOT_LIVE {
            gives(chart(), SkipReason::Stale, &|scene| {
                scene.instrument(own).feed = feed;
            });
        }
        if placed.look_at == LookAt::OptionStrike {
            for history in [
                HistoryState::Unfilled,
                HistoryState::Filling,
                HistoryState::Gapped,
                HistoryState::ListedLate,
                HistoryState::VendorUnavailable,
            ] {
                gives(chart(), SkipReason::InsufficientBars, &|scene| {
                    scene.strike(CALL).history = history;
                });
            }
            // Its own chart must not be taken from the instrument, and the other way round.
            gives(chart(), SkipReason::FrameNotBuilt, &|scene| {
                let charts = std::mem::take(&mut scene.strike(CALL).charts);
                scene.instrument(InstrumentId::Spx).charts = charts;
            });
        } else {
            gives(chart(), SkipReason::FrameNotBuilt, &|scene| {
                let charts = std::mem::take(&mut scene.instrument(own).charts);
                scene.strike(CALL).charts = charts;
            });
        }
    });
}

#[test]
fn t_stu_006_one_bar_fewer_than_the_warm_up_is_a_skip_and_never_true() {
    every_case(|placed| {
        let needs = placed.conditions().needs();
        let [need] = &needs[..] else {
            panic!("{}: {needs:?}", placed.label);
        };
        let with = |stored_bars| {
            let chart = Chart {
                stored_bars,
                ..placed.chart.clone()
            };
            placed.verdicts(chart, |_| {})
        };
        let expected = placed.expected;
        let enough = with(need.warmup_bars);
        assert_eq!(enough[0], expected, "{}", placed.label);
        let fewer = with(need.warmup_bars - 1);
        let reason = if need.warmup_bars == 1 {
            SkipReason::NoBars
        } else {
            SkipReason::InsufficientBars
        };
        assert_eq!(fewer, [skip(reason); 3], "{}", placed.label);
    });
}

#[test]
fn a_condition_asks_for_exactly_the_bars_and_lines_that_it_reads() {
    every_case(|placed| {
        let needs = placed.conditions().needs();
        let [need] = &needs[..] else {
            panic!("{}: {needs:?}", placed.label);
        };
        assert_eq!(need.look_at, placed.look_at, "{}", placed.label);
        assert_eq!(need.time_frame, placed.chart.series.time_frame);
        assert_eq!(need.bars, u32::try_from(placed.chart.bars.len()).unwrap());
        // The table gives no line and no bar that is not read.
        let lines = placed.chart.lines.iter().map(|line| line.indicator);
        let lines: Vec<_> = lines.collect();
        assert_eq!(need.indicators.len(), lines.len(), "{}", placed.label);
        assert!(lines.iter().all(|line| need.indicators.contains(line)));
    });
}
