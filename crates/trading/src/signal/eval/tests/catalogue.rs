//! The file that ships, and what Validate refuses (12 §9.2, §9.10).

use super::*;
use intellect_core::rule::{ChoiceOption, Input, ParamType, Primitive, shown};
use std::collections::BTreeSet;

const SPEC: &str = include_str!("../../../../../../docs/spec/trading/12-rules-and-signals.md");
const FILE: &str = include_str!("../../../../../../content/rules/catalogue.toml");
const LIMITS: Limits = Limits {
    group_depth: 3,
    conditions: 12,
};

/// The condition of an entry with its defaults, on the first chart where they fit.
fn usual(entry: &Primitive) -> Value {
    let mut condition = json!({ "type": entry.rule_type });
    for param in &entry.params {
        condition[&param.name] = match &param.value_type {
            ParamType::Int { default, .. } => json!(default),
            ParamType::Decimal { default, .. } => json!(default),
            ParamType::Choice { default, .. } => json!(default),
        };
    }
    condition["look_at"] = json!(entry.inputs[0].look_at);
    condition["time_frame"] = json!("5m");
    condition
}

fn with(mut condition: Value, name: &str, value: Value) -> Value {
    condition[name] = value;
    condition
}

fn checked(condition: &Value) -> Result<(), Why> {
    let checked = SHIPPED.check(&group(alone(condition)), LIMITS);
    checked.map_err(|refused| {
        assert_eq!(refused.path, [0]);
        refused.why
    })
}

/// The table of 12 §9.2 in the form (type, what it may look at).
fn written() -> Vec<(String, BTreeSet<String>)> {
    let (_, table) = SPEC
        .split_once("| Family | Type keys | May look at |\n")
        .unwrap();
    let rows = table
        .lines()
        .skip(1)
        .take_while(|line| line.starts_with('|'));
    let mut written = Vec::new();
    for row in rows {
        let cells: Vec<_> = row.trim_matches('|').split('|').map(str::trim).collect();
        let [_, types, looks_at] = cells[..] else {
            panic!("{row}")
        };
        let looks_at = looks_at.split(';').next().unwrap();
        let looks_at = looks_at.split(", ").flat_map(|word| match word {
            "An instrument" => vec!["SPX", "SPY", "QQQ"],
            "the VIX" => vec!["VIX"],
            "the option strike" => vec!["OPTION_STRIKE"],
            "SPY" => vec!["SPY"],
            "QQQ" => vec!["QQQ"],
            other => panic!("{other}"),
        });
        let looks_at: BTreeSet<_> = looks_at.map(str::to_owned).collect();
        let types = types
            .split(", ")
            .map(|name| name.trim_matches('`').to_owned());
        written.extend(types.map(|name| (name, looks_at.clone())));
    }
    written
}

#[test]
fn t_stu_003_the_file_has_the_conditions_of_the_specification_and_what_they_may_look_at() {
    let mut written = written();
    assert_eq!(written.len(), 29);
    // The trend decision comes with M2. What the engine cannot judge is not offered (12 §9).
    written.retain(|(name, _)| name != "trend_decision");
    let mut shipped = Vec::new();
    for entry in SHIPPED.rules() {
        let looks_at = entry.inputs.iter().map(|input| String::from(input.look_at));
        assert_eq!(
            looks_at.clone().count(),
            looks_at.clone().collect::<BTreeSet<_>>().len()
        );
        shipped.push((entry.rule_type.clone(), looks_at.collect::<BTreeSet<_>>()));
    }
    written.sort();
    shipped.sort();
    assert_eq!(shipped, written);
}

#[test]
fn t_stu_003_every_entry_is_whole() {
    let time_frames = |input: &Input| -> Vec<String> {
        let frames = input.time_frames.iter();
        frames
            .map(|it| json!(it).as_str().unwrap().to_owned())
            .collect()
    };
    for entry in SHIPPED.rules() {
        let name = &entry.rule_type;
        for words in [
            &entry.label,
            &entry.family,
            &entry.sentence,
            &entry.semantics,
        ] {
            assert!(!words.trim().is_empty(), "{name}");
        }
        assert!(entry.since <= SHIPPED.version(), "{name}");
        // A gap for each parameter, and none for anything else.
        let gaps = entry.sentence.split('{').skip(1);
        let mut gaps: Vec<_> = gaps.map(|gap| gap.split_once('}').unwrap().0).collect();
        let mut names: Vec<_> = entry.params.iter().map(|param| &*param.name).collect();
        for taken in ["type", "look_at", "time_frame", "group", "members"] {
            assert!(!names.contains(&taken), "{name}");
        }
        gaps.sort_unstable();
        names.sort_unstable();
        assert_eq!(gaps, names, "{name}");
        for param in &entry.params {
            assert!(!param.label.is_empty(), "{name} {}", param.name);
            if let ParamType::Choice { options, .. } = &param.value_type {
                let keys: BTreeSet<_> = options.iter().map(|it| &it.key).collect();
                assert_eq!(keys.len(), options.len(), "{name}");
                // No text has the look of a key, and each stands as it is inside the sentence.
                for ChoiceOption { text, .. } in options {
                    assert!(!text.contains('_') && text.trim() == text, "{name}: {text}");
                }
            }
        }
        for input in &entry.inputs {
            let shown = time_frames(input);
            let allowed: &[&str] = match input.look_at {
                LookAt::OptionStrike => &["2m", "5m", "15m"],
                _ if name == "price_vs_orb" => &["1m", "2m", "5m", "10m", "15m", "30m", "1h"],
                LookAt::Instrument(_) => &["1m", "2m", "5m", "10m", "15m", "30m", "1h", "1d"],
            };
            assert_eq!(shown, allowed, "{name}");
        }
    }
}

/// What the builder shows of each entry, written by hand: its name, its sentence, and for each
/// parameter the name, the label, the bounds or the options, and the default. An option whose text
/// is not its key stands as `key = text`.
const SHOWN: &str = "\
ema_cross: EMA crosses EMA
  EMA {fast} crosses {direction} EMA {slow}
  fast, Fast EMA: 2–100 (8)
  slow, Slow EMA: 3–300 (21)
  direction, Direction: above, below (above)
ema_cross_sustained: EMA cross that holds
  EMA {fast} has stayed {direction} EMA {slow} for {bars} bars after crossing
  fast, Fast EMA: 2–100 (8)
  slow, Slow EMA: 3–300 (21)
  direction, Direction: above, below (above)
  bars, Bars it must hold: 1–10 (3)
ema_relation: EMA above or below EMA
  EMA {fast} is {relation} EMA {slow}
  fast, Fast EMA: 2–100 (8)
  slow, Slow EMA: 3–300 (21)
  relation, Relation: above, below (above)
ema_slope: EMA direction
  EMA {length} has been {direction} for {bars} bars
  length, EMA length: 2–300 (8)
  direction, Direction: rising, falling (rising)
  bars, Bars: 1–10 (2)
price_vs_ema: Close against EMA
  Close is {relation} EMA {length}
  length, EMA length: 2–300 (21)
  relation, Relation: above, below (above)
sma_relation: Close against SMA
  Close is {relation} SMA {length}
  length, SMA length: 2–300 (18)
  relation, Relation: above, below (above)
hull_direction: Hull MA direction
  Hull MA {length} is {direction}
  length, Hull length: 4–200 (21)
  direction, Direction: rising, falling (rising)
vwap_relation: Close against VWAP
  Close is {relation} VWAP
  relation, Relation: above, below (above)
moxy_momentum: Moxy momentum
  Moxy momentum is {state}
  state, State: bullish, bearish (bullish)
moxy_accel: Moxy acceleration
  Moxy acceleration is {state}
  state, State: up, down (up)
moxy_zero: Moxy against the zero line
  Moxy is {relation} the zero line
  relation, Relation: above, below (above)
moxy_cross_zero: Moxy crosses the zero line
  Moxy momentum crosses {direction} the zero line within the last {bars} bars
  direction, Direction: above, below (above)
  bars, Within bars: 1–10 (1)
moxy_cross_signal: Moxy crosses its signal
  Moxy momentum crosses {direction} its signal line within the last {bars} bars
  direction, Direction: above, below (above)
  bars, Within bars: 1–10 (1)
macd_cross: MACD crosses its signal
  MACD ({fast}, {slow}, {signal}) crosses {direction} its signal line
  fast, Fast: 2–100 (12)
  slow, Slow: 3–300 (26)
  signal, Signal: 2–100 (9)
  direction, Direction: above, below (above)
macd_relation: MACD state
  MACD ({fast}, {slow}, {signal}): {relation}
  fast, Fast: 2–100 (12)
  slow, Slow: 3–300 (26)
  signal, Signal: 2–100 (9)
  relation, State: above_signal = is above its signal, below_signal = is below its signal, \
hist_positive = histogram is positive, hist_negative = histogram is negative, \
above_zero = is above zero, below_zero = is below zero (above_signal)
rsi_threshold: RSI level
  RSI {length} is {relation} {level}
  length, RSI length: 2–100 (14)
  relation, Relation: above, below (above)
  level, Level: 0.00–100.00 (50.00)
rsi_cross: RSI crosses a level
  RSI {length} crosses {direction} {level}
  length, RSI length: 2–100 (14)
  direction, Direction: above, below (above)
  level, Level: 0.00–100.00 (50.00)
stoch_cross: Stochastic crosses
  Stochastic %K ({k}, {d}) crosses {direction} %D
  k, %K length: 2–100 (14)
  d, %D length: 1–50 (3)
  direction, Direction: above, below (above)
stoch_relation: Stochastic state
  Stochastic ({k}, {d}): {relation}
  k, %K length: 2–100 (14)
  d, %D length: 1–50 (3)
  relation, State: k_above_d = %K is above %D, k_below_d = %K is below %D, \
oversold = is oversold (below 20), overbought = is overbought (above 80) (k_above_d)
adx_threshold: ADX strength
  ADX {length} is at least {min}, with {di}
  length, ADX length: 2–100 (14)
  min, At least: 5.00–60.00 (20.00)
  di, Direction: any = either direction, plus_above = +DI above −DI, \
minus_above = −DI above +DI (any)
ha_candles: Heikin-Ashi candles
  At least {n} of the last {m} Heikin-Ashi candles are {colour}
  n, At least: 1–10 (2)
  m, Of the last: 1–10 (2)
  colour, Colour: green, red (green)
consecutive_candles: Candles in a row
  {count} {colour} candles in a row
  count, Candles: 1–10 (3)
  colour, Colour: green, red (green)
price_level: Close against a level
  Close is {relation} {level}
  relation, Relation: above, below (above)
  level, Level: 0.00–100000.00 (20.00)
price_vs_orb: Opening range
  Close is {relation} the first {minutes} minutes of the day
  minutes, Opening range: 5–60 (15)
  relation, Relation: above_high = above the high of, below_low = below the low of (above_high)
atr_expansion: Bar size against ATR
  The bar is {relation} {multiple} × ATR {length}
  relation, Relation: at_least = at least, at_most = at most (at_least)
  length, ATR length: 2–100 (14)
  multiple, Times the ATR: 0.50–5.00 (1.50)
price_move: Price move in points
  Price has moved {direction} by at least {points} points within the last {bars} bars
  direction, Direction: up, down (up)
  points, Points: 0.05–1000.00 (5.00)
  bars, Within bars: 1–60 (1)
ema_distance: Not stretched from the EMA
  Close is no more than {pct}% away from EMA {length}
  pct, Percent: 0.05–100.00 (1.00)
  length, EMA length: 2–300 (21)
rvol: Relative volume
  Volume is at least {multiple} × its average of {length} bars
  length, Average of: 5–100 (20)
  multiple, Times: 0.50–10.00 (1.50)
";

#[test]
fn t_stu_003_the_builder_shows_what_is_written_here() {
    let mut shown = String::new();
    for entry in SHIPPED.rules() {
        shown += &format!("{}: {}\n", entry.rule_type, entry.label);
        shown += &format!("  {}\n", entry.sentence);
        for param in &entry.params {
            let value_type = match &param.value_type {
                ParamType::Int { min, max, default } => format!("{min}–{max} ({default})"),
                ParamType::Decimal { min, max, default } => format!("{min}–{max} ({default})"),
                ParamType::Choice { options, default } => {
                    let options = options.iter().map(|ChoiceOption { key, text }| match key {
                        key if key == text => key.clone(),
                        key => format!("{key} = {text}"),
                    });
                    let options: Vec<_> = options.collect();
                    format!("{} ({default})", options.join(", "))
                }
            };
            shown += &format!("  {}, {}: {value_type}\n", param.name, param.label);
        }
    }
    for (shown, written) in shown.lines().zip(SHOWN.lines()) {
        assert_eq!(shown, written);
    }
    assert_eq!(shown, SHOWN);
}

/// A number that the paragraph of an entry names is one that no parameter holds.
#[test]
fn t_stu_003_the_fixed_numbers_of_a_meaning_are_those_that_count() {
    for entry in SHIPPED.rules() {
        let words = entry
            .semantics
            .split(|letter: char| !letter.is_ascii_digit());
        let numbers: Vec<_> = words.filter(|word| !word.is_empty()).collect();
        let expected: &[&str] = match &*entry.rule_type {
            "stoch_relation" => &["20", "80"],
            "moxy_momentum" => &["12", "26", "9", "14"],
            _ => &[],
        };
        assert_eq!(numbers, expected, "{}", entry.semantics);
    }
    let mut rules = SHIPPED.rules().iter();
    let state = rules.find(|it| it.rule_type == "stoch_relation").unwrap();
    let named = "oversold (%K below 20) or overbought (%K above 80)";
    assert!(state.semantics.contains(named), "{}", state.semantics);
}

/// The builder makes its form of the file, so its defaults and both ends of every range have to be
/// good, and the relations that the file names are those that the engine uses.
#[test]
fn t_stu_003_every_value_that_the_file_offers_can_be_judged() {
    for entry in SHIPPED.rules() {
        let usual = usual(entry);
        assert_eq!(checked(&usual), Ok(()), "{usual}");
        for param in &entry.params {
            let offered = match &param.value_type {
                ParamType::Int { min, max, .. } => vec![json!(min), json!(max)],
                ParamType::Decimal { min, max, .. } => vec![json!(min), json!(max)],
                ParamType::Choice { options, .. } => {
                    options.iter().map(|it| json!(it.key)).collect()
                }
            };
            for value in offered {
                // The partner of the pair that has to rise with it.
                let partner = match &*param.name {
                    "fast" => ("slow", json!(300)),
                    "slow" => ("fast", json!(2)),
                    "n" => ("m", json!(10)),
                    "m" => ("n", json!(1)),
                    _ => (&*param.name, value.clone()),
                };
                let condition = with(usual.clone(), partner.0, partner.1);
                let condition = with(condition, &param.name, value);
                assert_eq!(checked(&condition), Ok(()), "{condition}");
            }
        }
        for input in &entry.inputs {
            for time_frame in &input.time_frames {
                let condition = with(usual.clone(), "look_at", json!(input.look_at));
                let condition = with(condition, "time_frame", json!(time_frame));
                let condition = if entry.rule_type == "price_vs_orb" {
                    with(condition, "minutes", json!(60))
                } else {
                    condition
                };
                assert_eq!(checked(&condition), Ok(()), "{condition}");
            }
        }
    }
}

/// Not the last of two values is taken, and nothing is passed over in silence.
#[test]
fn t_stu_003_a_name_that_is_there_twice_or_that_nothing_reads_is_refused() {
    let read = |text: &str| serde_json::from_str::<Group>(text);
    let level = r#"{"type":"price_level","look_at":"SPX","time_frame":"5m","relation":"above","level":"40"}"#;
    let tree = format!(r#"{{"group":"ALL","members":[{level}]}}"#);
    let good = read(&tree).unwrap();
    assert_eq!(SHIPPED.check(&good, LIMITS), Ok(()));
    let mut refused = 0;
    for (from, to) in [
        // The group, and the condition with what every one has and with its own.
        (r#""group":"ALL""#, r#""group":"ALL","group":"ALL""#),
        (r#""group":"ALL""#, r#""group":"ALL","negate":true"#),
        (r#""level":"40""#, r#""level":"40","level":"40""#),
        (r#""look_at":"SPX""#, r#""look_at":"SPX","look_at":"SPX""#),
        // What is no value at all.
        (r#""level":"40""#, r#""level":["40"]"#),
        (r#""level":"40""#, r#""level":{"of":"40"}"#),
    ] {
        assert_eq!(tree.matches(from).count(), 1, "{from}");
        let changed = tree.replace(from, to);
        assert!(read(&changed).is_err(), "{changed}");
        let inside = format!(r#"{{"group":"NOT","members":[{changed}]}}"#);
        assert!(read(&inside).is_err(), "{inside}");
        refused += 1;
    }
    assert_eq!(refused, 6);
    let doubled = tree.replace(r#""level":"40""#, r#""level":"40","level":"40""#);
    let why = read(&doubled).unwrap_err().to_string();
    let expected = "a member is a group, or a condition that has each of its fields once";
    assert!(why.starts_with(expected), "{why}");
    // Of a condition the catalogue knows the names, so there the refusal has a place.
    let negated = tree.replace(r#""level":"40""#, r#""level":"40","negate":true"#);
    let refused = SHIPPED.check(&read(&negated).unwrap(), LIMITS).unwrap_err();
    let expected = "at [0]: negate is negate, and allowed is relation, level";
    assert_eq!(refused.to_string(), expected);
}

#[test]
fn t_stu_003_a_value_outside_its_bounds_is_refused_with_its_place() {
    let refusal = |condition: &Value, parameter: &str, allowed: &str, got: &str| {
        let tree = json!({ "group": "ALL", "members": [
            { "type": "price_level", "look_at": "SPX", "time_frame": "5m", "relation": "above",
              "level": "1" },
            { "group": "NOT", "members": [condition] },
        ] });
        let refused = SHIPPED.check(&group(tree), LIMITS).unwrap_err();
        assert_eq!(refused.path, [1, 0], "{condition}");
        let reason = refused.reason("sc_7f3k2q4m", "condition");
        assert!(reason.fits_schema(), "{reason:?}");
        let shown = serde_json::to_value(&reason).unwrap();
        let path = format!("condition.members[1].members[0].{parameter}");
        let evidence = json!({ "path": path, "allowed": allowed, "got": got });
        let expected = json!({ "code": "RULE_PARAMETER_INVALID", "evidence": evidence });
        assert_eq!(shown, expected, "{condition}");
    };
    let mut refused = 0;
    for entry in SHIPPED.rules() {
        let usual = usual(entry);
        for param in &entry.params {
            let (allowed, wrong) = match &param.value_type {
                ParamType::Int { min, max, .. } => (
                    format!("{min}–{max}"),
                    vec![
                        json!(min - 1),
                        json!(max + 1),
                        json!("a"),
                        json!(min.to_string()),
                        json!(55.5),
                        json!(5.0),
                        json!(u64::MAX),
                        json!(true),
                        json!(null),
                    ],
                ),
                ParamType::Decimal { min, max, .. } => {
                    let [below, above] = match &*min.to_string() {
                        "0.00" => ["-0.000001", "100000.000001"],
                        "5.00" => ["4.999999", "60.000001"],
                        "0.05" => ["0.049999", "1000.000001"],
                        "0.50" => ["0.499999", "10.000001"],
                        other => panic!("{other}"),
                    };
                    let bounds = format!("{min}–{max}");
                    // A number with a point is no decimal, also when it lies inside the bounds.
                    let condition = with(usual.clone(), &param.name, json!(5.5));
                    let as_text = format!("{bounds}, written as a text");
                    refusal(&condition, &param.name, &as_text, "5.5");
                    let wrong = [below, above, "a", "", "1.0000001"].map(|it| json!(it));
                    (bounds, wrong.into())
                }
                ParamType::Choice { options, .. } => (
                    shown(options),
                    // The text of an option is no value.
                    vec![
                        json!("either direction"),
                        json!("Above"),
                        json!(""),
                        json!(1),
                        json!(true),
                    ],
                ),
            };
            for wrong in wrong {
                let got = match &wrong {
                    Value::String(text) => text.clone(),
                    Value::Null => "nothing".to_owned(),
                    other => other.to_string(),
                };
                let condition = with(usual.clone(), &param.name, wrong);
                refusal(&condition, &param.name, &allowed, &got);
                refused += 1;
            }
            let mut without = usual.clone();
            without.as_object_mut().unwrap().remove(&param.name);
            refusal(&without, &param.name, &allowed, "nothing");
        }
        let names: Vec<_> = entry.params.iter().map(|param| &*param.name).collect();
        let more = with(usual, "period", json!(14));
        refusal(&more, "period", &names.join(", "), "period");
    }
    assert!(refused > 200, "{refused}");
}

/// What two parameters say together (the approved builder refuses the same).
#[test]
fn t_stu_003_two_values_that_do_not_fit_each_other_are_refused() {
    let refused = |rule: &str, change: &[(&str, i64)]| {
        let entry = SHIPPED.rules().iter().find(|it| it.rule_type == rule);
        let mut condition = usual(entry.unwrap());
        for (name, value) in change {
            condition[*name] = json!(value);
        }
        checked(&condition).map_err(|why| match why {
            Why::Value {
                parameter,
                allowed,
                got,
            } => [parameter, allowed, got].join(" | "),
            other => panic!("{other:?}"),
        })
    };
    let lengths = [
        "ema_cross",
        "ema_cross_sustained",
        "ema_relation",
        "macd_cross",
    ];
    for rule in lengths.into_iter().chain(["macd_relation"]) {
        assert_eq!(refused(rule, &[("fast", 20), ("slow", 21)]), Ok(()));
        let same = Err("fast | less than 21 | 21".to_owned());
        assert_eq!(refused(rule, &[("fast", 21), ("slow", 21)]), same, "{rule}");
        let turned = Err("fast | less than 21 | 22".to_owned());
        assert_eq!(
            refused(rule, &[("fast", 22), ("slow", 21)]),
            turned,
            "{rule}"
        );
    }
    assert_eq!(refused("ha_candles", &[("n", 3), ("m", 3)]), Ok(()));
    let more = Err("n | at most 3 | 4".to_owned());
    assert_eq!(refused("ha_candles", &[("n", 4), ("m", 3)]), more);
    let on = |minutes: i64, time_frame: &str| {
        let entry = SHIPPED
            .rules()
            .iter()
            .find(|it| it.rule_type == "price_vs_orb");
        let condition = with(usual(entry.unwrap()), "minutes", json!(minutes));
        checked(&with(condition, "time_frame", json!(time_frame)))
    };
    for (minutes, time_frame, bar) in [
        (15, "2m", 2),
        (15, "10m", 10),
        (15, "30m", 30),
        (59, "1h", 60),
        (7, "5m", 5),
    ] {
        let expected = Why::Value {
            parameter: "minutes".to_owned(),
            allowed: format!("a whole number of bars of {bar} minutes"),
            got: minutes.to_string(),
        };
        assert_eq!(on(minutes, time_frame), Err(expected));
    }
    for (minutes, time_frame) in [(15, "15m"), (15, "5m"), (59, "1m"), (60, "1h"), (30, "30m")] {
        assert_eq!(on(minutes, time_frame), Ok(()));
    }
}

/// 19 §4 writes the level of an ADX and of an RSI without a point.
#[test]
fn a_whole_number_is_taken_for_a_decimal_and_a_text_is_not_taken_for_a_number() {
    let level = |level: Value| {
        json!({ "type": "price_level", "look_at": "SPX", "time_frame": "5m",
            "relation": "above", "level": level })
    };
    let rule = |given: Value| SHIPPED.rule(&serde_json::from_value(level(given)).unwrap());
    assert_eq!(rule(json!(55)), rule(json!("55.00")));
    assert!(rule(json!(55)).is_ok());
    assert_ne!(rule(json!(55)), rule(json!("55.01")));
}

#[test]
fn t_stu_004_a_condition_that_the_catalogue_does_not_have_is_refused() {
    for name in ["trend_decision", "EMA_CROSS", "ema_cross_live", ""] {
        let condition = json!({ "type": name, "look_at": "SPX", "time_frame": "5m" });
        let refused = SHIPPED
            .check(&group(alone(&condition)), LIMITS)
            .unwrap_err();
        let reason = refused.reason("sc_7f3k2q4m", "condition");
        assert!(reason.fits_schema(), "{reason:?}");
        let expected = json!({ "code": "RULE_UNSUPPORTED",
            "evidence": { "path": "condition.members[0]", "rule_type": name } });
        assert_eq!(serde_json::to_value(&reason).unwrap(), expected);
    }
}

/// An index has no volume, and VWAP is for the underlying only. Such a condition is refused and is
/// not left to a SKIP on every bar (12 §9.2).
#[test]
fn t_stu_003_a_condition_looks_only_at_what_its_row_allows() {
    let on = |rule: &str, look_at: &str, time_frame: &str| {
        let entry = SHIPPED.rules().iter().find(|it| it.rule_type == rule);
        let condition = with(usual(entry.unwrap()), "look_at", json!(look_at));
        with(condition, "time_frame", json!(time_frame))
    };
    let mut refused = 0;
    for (rule, allowed) in written() {
        if rule == "trend_decision" {
            continue;
        }
        for look_at in ["SPX", "SPY", "QQQ", "VIX", "OPTION_STRIKE"] {
            let expected = if allowed.contains(look_at) {
                Ok(())
            } else {
                refused += 1;
                Err(Why::LookAt(look_at.to_owned().try_into().unwrap()))
            };
            assert_eq!(
                checked(&on(&rule, look_at, "5m")),
                expected,
                "{rule} {look_at}"
            );
        }
    }
    // VWAP on three, volume on two, four rules on the VIX, and the opening range on two.
    assert_eq!(refused, 3 + 2 + 4 + 2);
    for time_frame in ["1m", "10m", "30m", "1h", "1d"] {
        let condition = on("price_level", "OPTION_STRIKE", time_frame);
        assert_eq!(checked(&condition), Err(Why::TimeFrame), "{time_frame}");
        assert_eq!(checked(&on("price_level", "SPX", time_frame)), Ok(()));
    }
    assert_eq!(
        checked(&on("price_vs_orb", "SPX", "1d")),
        Err(Why::TimeFrame)
    );
}

fn problem(refused: &Refused) -> String {
    let reason = refused.reason("st_m2x9d1ab", "only_if.call.condition");
    assert!(reason.fits_schema(), "{reason:?}");
    let shown = serde_json::to_value(&reason).unwrap();
    assert_eq!(shown["code"], "CONFIG_VALIDATION_FAILED");
    assert_eq!(shown["evidence"]["target"], "st_m2x9d1ab");
    let problems = shown["evidence"]["problems"].as_array().unwrap();
    let [problem] = &problems[..] else {
        panic!("{shown}")
    };
    let part = |name: &str| problem[name].as_str().unwrap();
    [part("field"), part("problem")].join(": ")
}

#[test]
fn t_stu_005_a_tree_that_is_too_deep_or_too_large_is_refused_with_the_numbers() {
    let entry = SHIPPED
        .rules()
        .iter()
        .find(|it| it.rule_type == "price_level");
    let level = usual(entry.unwrap());
    let nested = |levels: usize| {
        let inside = |tree, _| json!({ "group": "ALL", "members": [level, tree] });
        (1..levels).fold(alone(&level), inside)
    };
    let check = |tree: &Value| SHIPPED.check(&group(tree.clone()), LIMITS);
    assert_eq!(check(&nested(3)), Ok(()));
    let refused = check(&nested(4)).unwrap_err();
    assert_eq!(
        (&refused.path[..], &refused.why),
        (&[1, 1, 1][..], &Why::TooDeep { limit: 3 })
    );
    let place = "only_if.call.condition.members[1].members[1].members[1]";
    let expected = format!("{place}: Groups can stand inside each other 3 deep at most");
    assert_eq!(problem(&refused), expected);
    // Conditions count wherever they stand, and groups do not.
    let of = |own: usize, inner: usize| {
        let mut members = vec![level.clone(); own];
        members.push(json!({ "group": "ANY", "members": vec![level.clone(); inner] }));
        json!({ "group": "ALL", "members": members })
    };
    assert_eq!(check(&of(6, 6)), Ok(()));
    for (own, inner) in [(6, 7), (7, 6), (0, 13)] {
        let refused = check(&of(own, inner)).unwrap_err();
        let why = Why::TooMany {
            limit: 12,
            count: 13,
        };
        assert_eq!((&refused.path[..], &refused.why), (&[][..], &why));
        let expected = "only_if.call.condition: There are 13 conditions, and 12 are allowed";
        assert_eq!(problem(&refused), expected);
    }
}

#[test]
fn every_other_refusal_says_in_plain_words_what_is_wrong() {
    let at = |why| Refused { path: vec![2], why };
    let vix = LookAt::Instrument(InstrumentId::Vix);
    for (why, words) in [
        (Why::LookAt(vix), "This condition cannot look at VIX"),
        (
            Why::LookAt(LookAt::OptionStrike),
            "This condition cannot look at the option strike",
        ),
        (
            Why::TimeFrame,
            "This condition cannot use this time frame. Choose another one",
        ),
        (
            Why::EmptyGroup,
            "This group has no condition in it. Add one, or take the group out",
        ),
    ] {
        let refused = at(why);
        assert_eq!(
            problem(&refused),
            format!("only_if.call.condition.members[2]: {words}")
        );
        assert_eq!(refused.to_string(), format!("at [2]: {words}"));
    }
    let value = Why::Value {
        parameter: "level".to_owned(),
        allowed: "0.00–100.00".to_owned(),
        got: "155".to_owned(),
    };
    assert_eq!(
        value.to_string(),
        "level is 155, and allowed is 0.00–100.00"
    );
    let unsupported = Why::Unsupported {
        rule_type: "abc".to_owned(),
    };
    assert_eq!(unsupported.to_string(), "There is no condition \"abc\"");
}

/// A file with this entry in the place of `price_level`.
fn read_with(change: &[(&str, &str)]) -> Result<Catalogue, CatalogueError> {
    let (_, entry) = FILE.split_once("type = \"price_level\"").unwrap();
    let (entry, _) = entry.split_once("[[rules]]").unwrap();
    let mut entry = format!("[[rules]]\ntype = \"price_level\"{entry}");
    for (from, to) in change {
        assert_eq!(entry.matches(from).count(), 1, "{from}");
        entry = entry.replace(from, to);
    }
    Catalogue::read(&format!("version = 7\n{entry}"))
}

#[test]
fn a_file_that_does_not_fit_the_engine_is_refused() {
    let good = read_with(&[]).unwrap();
    assert_eq!((good.version().get(), good.rules().len()), (7, 1));
    let message = |change: &[(&str, &str)]| read_with(change).unwrap_err().to_string();
    let starts = |change: &[(&str, &str)], start: &str| {
        let message = message(change);
        let start = format!("content/rules/catalogue.toml: {start}");
        assert!(message.starts_with(&start), "{message}");
    };
    // The line is that of the file.
    starts(&[("family = ", "famliy = ")], "TOML parse error at line 5");
    // Nor is a key passed over that nobody knows, in an entry or beside them.
    let more = [("since = 1", "since = 1\nnegate = true")];
    assert!(message(&more).contains("unknown field `negate`"));
    let beside = Catalogue::read(&format!("negate = true\n{FILE}")).unwrap_err();
    assert!(beside.to_string().contains("unknown field `negate`"));
    starts(
        &[(
            "at_equality = \"FAIL\" },\n]",
            "at_equality = \"PASS\" },\n]",
        )],
        "TOML parse error",
    );
    starts(
        &[("type = \"price_level\"", "type = \"price_levels\"")],
        "`price_levels`: There is no condition \"price_levels\"",
    );
    // The function asks for a parameter that the entry does not have, or for one of another kind.
    starts(
        &[("name = \"level\"", "name = \"number\"")],
        "`price_level`: level is nothing, and allowed is a decimal",
    );
    let decimal = "{ decimal = { min = \"0\", max = \"100000\", default = \"20\" } }";
    let whole = "{ int = { min = 0, max = 100, default = 20 } }";
    starts(
        &[(decimal, whole)],
        "`price_level`: level is 20, and allowed is a decimal",
    );
    // The entry says something else than its function does, or it contradicts itself.
    let relation = "name = \"relation\"";
    let level = "name = \"level\"";
    let option = "{ key = \"below\", text = \"below\" }";
    let bare = message(&[(option, "{ key = \"below\" }")]);
    assert!(bare.contains("missing field `text`"), "{bare}");
    let bare = message(&[(option, "\"below\"")]);
    assert!(bare.contains("TOML parse error"), "{bare}");
    let spx = "look_at = \"SPX\"";
    let above = "relation = \"above\", at_equality = \"FAIL\"";
    let below = "relation = \"below\", at_equality = \"FAIL\"";
    let least = "relation = \"at_least\", at_equality = \"PASS\"";
    let more = format!("{above} }},\n  {{ {least}");
    let again = format!("{above} }},\n  {{ {above}");
    for (from, to, problem) in [
        (
            "default = \"above\"",
            "default = \"over\"",
            "relation is over, and allowed is above, below",
        ),
        (
            "default = \"20\"",
            "default = \"100000.01\"",
            "level is 100000.01, and allowed is 0.00–100000.00",
        ),
        (
            "min = \"0\"",
            "min = \"200000\"",
            "level is 20.00, and allowed is 200000.00–100000.00",
        ),
        // A text for a key that does not exist, and a key that has no text.
        (
            option,
            &format!("{option}, {{ key = \"near\", text = \"near\" }}"),
            "relation is above, below, near, and allowed is above, below",
        ),
        (
            option,
            "{ key = \"under\", text = \"below\" }",
            "relation is above, under, and allowed is above, below",
        ),
        (
            &format!(", {option}"),
            "",
            "relation is above, and allowed is above, below",
        ),
        (
            option,
            &format!("{option}, {{ key = \"below\", text = \"under\" }}"),
            "relation is above, below, below, and allowed is above, below",
        ),
        // An empty text, and one that stands for two.
        (
            option,
            "{ key = \"below\", text = \"\" }",
            "relation is above, , and allowed is a text of its own for each option",
        ),
        (
            option,
            "{ key = \"below\", text = \" \" }",
            "relation is above,  , and allowed is a text of its own for each option",
        ),
        (
            option,
            "{ key = \"below\", text = \"above\" }",
            "relation is above, above, and allowed is a text of its own for each option",
        ),
        (
            option,
            "{ key = \"below\", text = \"above \" }",
            "relation is above, above , and allowed is a text of its own for each option",
        ),
        (
            level,
            relation,
            "relation is there twice, and allowed is there once",
        ),
        (
            "look_at = \"SPY\"",
            spx,
            "SPX is there twice, and allowed is there once",
        ),
        (
            above,
            least,
            "relations is [AtLeast, Below], and allowed is [Above, Below]",
        ),
        (
            below,
            above,
            "relations is [Above, Above], and allowed is [Above, Below]",
        ),
        (
            above,
            &more,
            "relations is [Above, AtLeast, Below], and allowed is [Above, Below]",
        ),
        (
            above,
            &again,
            "relations is [Above, Above, Below], and allowed is [Above, Below]",
        ),
    ] {
        starts(&[(from, to)], &format!("`price_level`: {problem}"));
    }
    let own = format!("{{ name = \"level\", label = \"Level\", value_type = {decimal} }},");
    let unread = format!("{own}\n{}", own.replace("\"level\"", "\"other\""));
    starts(
        &[(&own, &unread)],
        "`price_level`: other is never read, and allowed is what the condition reads",
    );
    let twice = FILE.replace("type = \"price_level\"", "type = \"rvol\"");
    let twice = Catalogue::read(&twice).unwrap_err();
    assert_ne!(twice, CatalogueError::NotReadable(String::new()));
    let (_, entry) = FILE.split_once("[[rules]]").unwrap();
    let doubled = Catalogue::read(&format!(
        "{FILE}\n[[rules]]{}",
        entry.split("[[rules]]").next().unwrap()
    ));
    assert_eq!(doubled, Err(CatalogueError::Twice("ema_cross".to_owned())));
    let shown = CatalogueError::Twice("ema_cross".to_owned()).to_string();
    assert_eq!(
        shown,
        "content/rules/catalogue.toml: `ema_cross` is there twice"
    );
}

/// A whole number that no length can be is refused, so no sum of two of them overflows.
#[test]
fn a_length_beyond_all_reason_is_refused_when_the_file_is_read() {
    let changed = FILE.replacen("max = 300, default = 21", "max = 65536, default = 21", 1);
    let refused = Catalogue::read(&changed).unwrap_err().to_string();
    let expected = "`ema_cross`: slow is 65536, and allowed is a whole number";
    assert!(refused.ends_with(expected), "{refused}");
}

/// Also when a later file should allow it: no bar would have to be over before it counts.
#[test]
fn an_opening_range_of_no_minutes_is_refused() {
    let changed = FILE.replacen(
        "min = 5, max = 60, default = 15",
        "min = 0, max = 60, default = 15",
        1,
    );
    let catalogue = Catalogue::read(&changed).unwrap();
    let range = json!({ "type": "price_vs_orb", "look_at": "SPX", "time_frame": "5m",
        "minutes": 0, "relation": "above_high" });
    let refused = catalogue.check(&group(alone(&range)), LIMITS).unwrap_err();
    assert_eq!(
        refused.to_string(),
        "at [0]: minutes is 0, and allowed is a whole number of bars of 5 minutes"
    );
}

#[test]
fn t_stu_006_a_warm_up_that_is_too_short_for_the_longest_lengths_is_refused() {
    for entry in SHIPPED.rules() {
        let needed = entry.warmup_bars.get();
        let own = format!("type = \"{}\"", entry.rule_type);
        let (before, rest) = FILE.split_once(&own).unwrap();
        let line = format!("warmup_bars = {needed}\n");
        let with = |bars: u32| {
            let rest = rest.replacen(&line, &format!("warmup_bars = {bars}\n"), 1);
            Catalogue::read(&format!("{before}{own}{rest}"))
        };
        // The file says exactly what is needed.
        if needed > 1 {
            let rule_type = entry.rule_type.clone();
            let refused = Err(CatalogueError::WarmupTooShort { rule_type, needed });
            assert_eq!(with(needed - 1), refused);
        }
        // A longer one holds for a condition with every length.
        let condition = serde_json::from_value(usual(entry)).unwrap();
        let shipped = SHIPPED.rule(&condition).unwrap().warmup_bars;
        let longer = with(needed + 7).unwrap().rule(&condition).unwrap();
        assert_eq!(longer.warmup_bars, shipped + 7, "{}", entry.rule_type);
    }
    let short = CatalogueError::WarmupTooShort {
        rule_type: "rvol".to_owned(),
        needed: 101,
    };
    let expected = "content/rules/catalogue.toml: `rvol` needs 101 bars at its longest lengths";
    assert_eq!(short.to_string(), expected);
}
