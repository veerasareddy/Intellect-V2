//! The presets of the gates, and the check of a gate against them (12 §3).

use super::*;
use Verdict::{Fail, Pass};
use intellect_core::signal_types::Gate;

const FILE: &str = include_str!("../../../../../../content/rules/presets.toml");
const LIMITS: Limits = Limits {
    group_depth: 3,
    conditions: 12,
};

static PRESETS: LazyLock<Presets> = LazyLock::new(|| Presets::shipped(&SHIPPED).unwrap());

/// The side of "Only if" and its two presets.
fn sides() -> [(Right, &'static PresetConditions); 2] {
    let own = &PRESETS.only_if;
    [(Right::Call, &own.call), (Right::Put, &own.put)]
}

fn gate(preset: Preset, condition: Option<Group>) -> RuleGate {
    RuleGate { preset, condition }
}

fn check(right: Right, gate: &RuleGate) -> Result<(), GateError> {
    PRESETS.check_only_if(right, gate, &SHIPPED, LIMITS)
}

fn price_vs_ema(look_at: &str, relation: &str) -> Value {
    json!({ "type": "price_vs_ema", "look_at": look_at, "time_frame": "5m", "length": 21,
        "relation": relation })
}

/// The conditions of a preset, as the builder writes them.
fn words(tree: &Group) -> Vec<String> {
    assert_eq!(tree.group, GroupKind::All);
    let members = tree.members.iter().map(|member| {
        let Member::Condition(condition) = member else {
            panic!("a group in a preset");
        };
        let own = SHIPPED
            .rules()
            .iter()
            .find(|it| it.rule_type == condition.rule_type);
        let mut sentence = own.unwrap().sentence.clone();
        for (name, given) in &condition.params {
            sentence = sentence.replace(&format!("{{{name}}}"), &given.to_string());
        }
        let look_at = String::from(condition.look_at);
        let time_frame = serde_json::to_value(condition.time_frame).unwrap();
        format!("{look_at} {} {sentence}", time_frame.as_str().unwrap())
    });
    members.collect()
}

/// The two tables of 12 §3.
#[test]
fn t_sig_014_a_preset_has_the_conditions_of_the_specification() {
    for (right, own) in sides() {
        let (with, against) = match right {
            Right::Call => ("above", "below"),
            Right::Put => ("below", "above"),
        };
        let mut expected = vec![
            format!("SPY 5m Close is {with} EMA 21"),
            format!("VIX 5m Close is {against} EMA 21"),
        ];
        assert_eq!(words(&own.standard), expected);
        expected.push(format!("SPY 10m EMA 8 is {with} EMA 21"));
        expected.push("SPY 5m ADX 14 is at least 20, with any".to_owned());
        assert_eq!(words(&own.strict), expected);
    }
}

/// The table of 12 §6, in its order.
#[test]
fn t_sig_007_the_presets_of_confirm_have_the_conditions_of_the_specification() {
    let own = |sentences: &[&str]| -> Vec<String> {
        let on_the_strike = |sentence| format!("OPTION_STRIKE 2m {sentence}");
        sentences.iter().map(on_the_strike).collect()
    };
    let standard = [
        "Moxy momentum is bullish",
        "Moxy acceleration is up",
        "EMA 8 is above EMA 21",
        "EMA 21 is above EMA 50",
        "At least 2 of the last 2 Heikin-Ashi candles are green",
    ];
    let strict = [
        "Moxy momentum is bullish",
        "Moxy acceleration is up",
        "Moxy is above the zero line",
        "EMA 8 is above EMA 21",
        "EMA 21 is above EMA 50",
        "At least 3 of the last 3 Heikin-Ashi candles are green",
        "Close is above SMA 18",
    ];
    assert_eq!(words(&PRESETS.confirm.standard), own(&standard));
    assert_eq!(words(&PRESETS.confirm.strict), own(&strict));
}

#[test]
fn t_sig_007_confirm_with_the_name_of_a_preset_has_its_conditions() {
    let own = &PRESETS.confirm;
    let check = |preset, tree: &Group| {
        PRESETS.check_confirm(&gate(preset, Some(tree.clone())), &SHIPPED, LIMITS)
    };
    let renamed = |preset| Err(GateError::Renamed(preset));
    assert_eq!(check(Preset::Standard, &own.standard), Ok(()));
    assert_eq!(check(Preset::Strict, &own.strict), Ok(()));
    let (standard, strict) = (Preset::Standard, Preset::Strict);
    assert_eq!(check(standard, &own.strict), renamed(standard));
    assert_eq!(check(strict, &own.standard), renamed(strict));
    for tree in [&own.standard, &own.strict] {
        assert_eq!(check(Preset::Custom, tree), Ok(()));
        let any = Group {
            group: GroupKind::Any,
            ..tree.clone()
        };
        assert_eq!(check(standard, &any), renamed(standard));
        assert_eq!(check(strict, &any), renamed(strict));
    }
    assert_eq!(
        PRESETS.check_confirm(&gate(Preset::Off, None), &SHIPPED, LIMITS),
        Ok(())
    );
}

/// Every condition of the gate, also one deep in the tree, and on each of the three frames.
#[test]
fn t_sig_007_confirm_looks_at_the_strike_and_at_nothing_else() {
    let check = |tree: Value| {
        let gate = gate(Preset::Custom, Some(group(tree)));
        PRESETS.check_confirm(&gate, &SHIPPED, LIMITS)
    };
    let on = |look_at: &str, time_frame: &str| {
        let mut condition = price_vs_ema(look_at, "above");
        condition["time_frame"] = json!(time_frame);
        condition
    };
    for time_frame in ["2m", "5m", "15m"] {
        let own = json!({ "group": "ALL", "members": [on("OPTION_STRIKE", time_frame)] });
        assert_eq!(check(own), Ok(()), "{time_frame}");
    }
    for look_at in [
        InstrumentId::Spx,
        InstrumentId::Spy,
        InstrumentId::Qqq,
        InstrumentId::Vix,
    ] {
        let other = on(look_at.to_string().as_str(), "2m");
        let inside = json!({ "group": "ANY", "members": [on("OPTION_STRIKE", "2m"), other] });
        let tree = json!({ "group": "ALL", "members": [on("OPTION_STRIKE", "2m"), inside] });
        let wrong = Refused {
            path: vec![1, 1],
            why: Why::LookAt(LookAt::Instrument(look_at)),
        };
        assert_eq!(check(tree), Err(GateError::Conditions(wrong)));
    }
}

#[test]
fn t_sig_014_a_gate_with_the_name_of_a_preset_has_its_conditions() {
    for ((right, own), (_, other)) in sides().into_iter().zip(sides().into_iter().rev()) {
        let named = [
            (Preset::Standard, &own.standard),
            (Preset::Strict, &own.strict),
        ];
        for (preset, tree) in named {
            assert_eq!(check(right, &gate(preset, Some(tree.clone()))), Ok(()));
            for wrong in [&other.standard, &other.strict, &own.standard, &own.strict] {
                if wrong == tree {
                    continue;
                }
                let renamed = gate(preset, Some(wrong.clone()));
                assert_eq!(check(right, &renamed), Err(GateError::Renamed(preset)));
                // With its own name anything goes.
                let custom = gate(Preset::Custom, Some(wrong.clone()));
                assert_eq!(check(right, &custom), Ok(()));
            }
        }
    }
}

/// A preset is its conditions with their group, their charts and their time frames.
#[test]
fn t_sig_014_a_preset_under_another_group_or_on_another_chart_is_renamed() {
    for (right, own) in sides() {
        for (preset, tree) in [
            (Preset::Standard, &own.standard),
            (Preset::Strict, &own.strict),
        ] {
            let mut wrong = Vec::new();
            for kind in [GroupKind::Any, GroupKind::Not] {
                wrong.push(Group {
                    group: kind,
                    ..tree.clone()
                });
            }
            for place in 0..tree.members.len() {
                let mut change = |change: &dyn Fn(&mut Condition)| {
                    let mut tree = tree.clone();
                    let Member::Condition(condition) = &mut tree.members[place] else {
                        panic!("a group in a preset");
                    };
                    change(condition);
                    wrong.push(tree);
                };
                change(&|condition| condition.time_frame = TimeFrame::Min1);
                change(&|condition| condition.time_frame = TimeFrame::Min15);
                change(&|condition| condition.look_at = LookAt::Instrument(InstrumentId::Qqq));
            }
            // A group of one condition with NOT is the only NOT that Validate knows, so the tree
            // is refused in one way or the other.
            for wrong in wrong {
                let renamed = check(right, &gate(preset, Some(wrong.clone())));
                match wrong.group {
                    GroupKind::Not => assert!(renamed.is_err()),
                    _ => assert_eq!(renamed, Err(GateError::Renamed(preset))),
                }
            }
        }
    }
}

/// The same level in another writing is the same condition.
#[test]
fn a_preset_is_compared_by_its_values() {
    for (given, expected) in [
        (Given::Int(20), Ok(())),
        (Given::Text("20.00".to_owned()), Ok(())),
        (
            Given::Text("20.01".to_owned()),
            Err(GateError::Renamed(Preset::Strict)),
        ),
    ] {
        let mut strict = PRESETS.only_if.call.strict.clone();
        let Some(Member::Condition(adx)) = strict.members.last_mut() else {
            panic!("the last one is a condition");
        };
        adx.params.insert("min".to_owned(), given);
        let gate = gate(Preset::Strict, Some(strict));
        assert_eq!(check(Right::Call, &gate), expected);
    }
}

#[test]
fn t_sig_014_only_if_looks_at_instruments_and_the_vix_only() {
    let strike = price_vs_ema("OPTION_STRIKE", "above");
    let inside = json!({ "group": "NOT", "members": [price_vs_ema("VIX", "above"), strike] });
    let tree = json!({ "group": "ANY", "members": [price_vs_ema("QQQ", "above"), inside] });
    let wrong = GateError::Conditions(Refused {
        path: vec![1, 1],
        why: Why::LookAt(LookAt::OptionStrike),
    });
    let gate = gate(Preset::Custom, Some(group(tree)));
    for right in [Right::Call, Right::Put] {
        assert_eq!(check(right, &gate), Err(wrong.clone()));
    }
    let reason = wrong.reason("spx_oss_2m", "only_if.put");
    let field = "only_if.put.condition.members[1].members[1]";
    let problem = "This condition cannot look at the option strike";
    assert_eq!(reason, not_valid("spx_oss_2m", field.to_owned(), &problem));
}

#[test]
fn a_gate_that_is_not_whole_is_refused() {
    let standard = Some(PRESETS.only_if.call.standard.clone());
    let empty = json!({ "group": "ALL", "members": [] });
    let without = GateError::NoCondition;
    for (preset, condition, expected) in [
        (Preset::Off, None, Ok(())),
        (Preset::Off, standard, Err(GateError::OffWithConditions)),
        (Preset::Standard, None, Err(without.clone())),
        (Preset::Strict, None, Err(without.clone())),
        (Preset::Custom, None, Err(without)),
        (
            Preset::Custom,
            Some(group(empty)),
            Err(GateError::Conditions(refused(&[], Why::EmptyGroup))),
        ),
    ] {
        assert_eq!(check(Right::Call, &gate(preset, condition)), expected);
    }
    // The owner's limits hold for a preset too.
    let strict = gate(Preset::Strict, Some(PRESETS.only_if.call.strict.clone()));
    let limits = Limits {
        conditions: 3,
        ..LIMITS
    };
    let too_many = Why::TooMany { limit: 3, count: 4 };
    assert_eq!(
        PRESETS.check_only_if(Right::Call, &strict, &SHIPPED, limits),
        Err(GateError::Conditions(refused(&[], too_many)))
    );
}

#[test]
fn t_a_018_a_refused_gate_says_in_plain_words_what_is_wrong() {
    for (error, problem) in [
        (
            GateError::NoCondition,
            "There is no condition. Add one, or turn it OFF",
        ),
        (
            GateError::OffWithConditions,
            "It is OFF and has conditions. Take them out, or choose CUSTOM",
        ),
        (
            GateError::Renamed(Preset::Standard),
            "The conditions are not those of STANDARD. Choose CUSTOM",
        ),
        (
            GateError::Renamed(Preset::Strict),
            "The conditions are not those of STRICT. Choose CUSTOM",
        ),
    ] {
        let reason = error.reason("spx_oss_2m", "only_if.call");
        assert!(reason.fits_schema());
        let field = "only_if.call.preset".to_owned();
        assert_eq!(reason, not_valid("spx_oss_2m", field, &problem));
    }
    let refused = refused(&[1], Why::EmptyGroup);
    let shown = refused.to_string();
    assert_eq!(GateError::Conditions(refused).to_string(), shown);
}

#[test]
fn a_file_of_presets_that_does_not_fit_is_refused() {
    // Every one of the six trees is judged: the first condition of each is changed in turn.
    let (strike, spy) = ("OPTION_STRIKE", "SPY");
    for (gate, preset, own, other, seen) in [
        ("only_if.call", "standard", spy, strike, "the option strike"),
        ("only_if.call", "strict", spy, strike, "the option strike"),
        ("only_if.put", "standard", spy, strike, "the option strike"),
        ("only_if.put", "strict", spy, strike, "the option strike"),
        ("confirm", "standard", strike, spy, "SPY"),
        ("confirm", "strict", strike, spy, "SPY"),
    ] {
        let table = format!("[{gate}.{preset}]");
        let (before, after) = FILE.split_once(&table).unwrap();
        let read = |to: &str| {
            let text = format!("{before}{table}{}", after.replacen(own, to, 1));
            let presets = Presets::read(&text, &SHIPPED);
            presets.map_err(|error| error.to_string())
        };
        assert_eq!(read(own), Ok(PRESETS.clone()));
        let refused = format!(
            "content/rules/presets.toml: {gate} {}: at [0]: This condition cannot look at {seen}",
            preset.to_uppercase()
        );
        assert_eq!(read(other), Err(refused));
        let not_readable = read("IWM").unwrap_err();
        assert!(not_readable.starts_with("content/rules/presets.toml: TOML parse error"));
    }
    // A part that nothing reads, at each level.
    for unread in [
        "[note]",
        "[only_if.note]",
        "[only_if.put.note]",
        "[confirm.note]",
    ] {
        let refused = Presets::read(&format!("{FILE}\n{unread}\n"), &SHIPPED);
        let refused = refused.unwrap_err().to_string();
        assert!(refused.contains("unknown field `note`"), "{refused}");
    }
}

/// The market in which the call side of STANDARD holds.
fn calm() -> Scene {
    let chart = |look_at, close: &str, average: &str| {
        let lines = vec![line(Indicator::Ema { length: 21 }, &[average])];
        chart(look_at, TimeFrame::Min5, bars(&[[close, close]]), lines)
    };
    let (spy, vix) = (
        LookAt::Instrument(InstrumentId::Spy),
        LookAt::Instrument(InstrumentId::Vix),
    );
    let scene = Scene::new().with(spy, chart(spy, "600", "598"));
    scene.with(vix, chart(vix, "14", "15"))
}

#[test]
fn t_sig_014_a_gate_judges_its_conditions_and_off_is_not_evaluated() {
    let judge = |scene: &Scene, given: &RuleGate| {
        let own = GateRules::compile(&SHIPPED, given).unwrap();
        own.judge(&scene.market())
    };
    let mut stale = calm();
    stale.instrument(InstrumentId::Vix).feed = FeedQuality::Stale;
    let own = &PRESETS.only_if;
    for (scene, tree, expected) in [
        (calm(), &own.call.standard, Pass),
        (calm(), &own.put.standard, Fail),
        (stale, &own.call.standard, skip(SkipReason::Stale)),
    ] {
        let conditions = SHIPPED.compile(tree);
        let record = judge(&scene, &gate(Preset::Standard, Some(tree.clone())));
        let (verdict, nodes) = scene.evaluate(&conditions);
        assert_eq!((verdict, record.verdict), (expected, expected));
        assert_eq!(record.conditions, nodes);
        assert_eq!(record.gate, Gate::StrategyRules);
        let preset = EvidenceValue::Text("STANDARD".to_owned());
        assert_eq!(record.values, [("preset".to_owned(), preset)].into());
    }
    let record = judge(&calm(), &gate(Preset::Off, None));
    let off = EvidenceValue::Text("OFF".to_owned());
    assert_eq!((record.verdict, &record.values["preset"]), (Pass, &off));
    assert_eq!(record.conditions, []);
}

/// Validate refuses it, and so does whoever reads a stored version (12 §6).
#[test]
fn t_sig_008_a_gate_that_asks_for_nothing_is_refused_unless_it_is_off() {
    let empty = json!({ "group": "ALL", "members": [] });
    let inside = json!({ "group": "ALL", "members": [{ "group": "NOT", "members": [] }] });
    for tree in [None, Some(group(empty)), Some(group(inside))] {
        for preset in [Preset::Standard, Preset::Strict, Preset::Custom] {
            let read = GateRules::compile(&SHIPPED, &gate(preset, tree.clone()));
            assert_eq!(read, Err(GateError::NoCondition), "{preset} {tree:?}");
        }
        let off = GateRules::compile(&SHIPPED, &gate(Preset::Off, tree));
        assert_eq!(off.unwrap().preset, Preset::Off);
    }
}

#[test]
fn what_a_gate_needs_is_what_its_conditions_need() {
    let strict = &PRESETS.only_if.put.strict;
    let needs = |own| GateRules::compile(&SHIPPED, &own).unwrap().needs();
    let own = needs(gate(Preset::Strict, Some(strict.clone())));
    assert_eq!(own, SHIPPED.compile(strict).needs());
    assert_eq!(own.len(), 3);
    assert_eq!(needs(gate(Preset::Off, None)), []);
}

/// As 19 §4 writes a gate.
#[test]
fn a_gate_is_read_as_the_contract_writes_it() {
    let read = |value: Value| serde_json::from_value::<RuleGate>(value);
    let off = read(json!({ "preset": "OFF", "condition": null })).unwrap();
    assert_eq!(off, gate(Preset::Off, None));
    let tree = json!({ "group": "ALL", "members": [price_vs_ema("SPY", "above")] });
    for (text, preset) in [
        ("STANDARD", Preset::Standard),
        ("STRICT", Preset::Strict),
        ("CUSTOM", Preset::Custom),
    ] {
        let given = read(json!({ "preset": text, "condition": tree })).unwrap();
        assert_eq!(given, gate(preset, Some(group(tree.clone()))));
        assert_eq!(preset.to_string(), text);
    }
    assert!(read(json!({ "preset": "off", "condition": null })).is_err());
    assert!(read(json!({ "preset": "OFF", "condition": null, "side": "call" })).is_err());
}
