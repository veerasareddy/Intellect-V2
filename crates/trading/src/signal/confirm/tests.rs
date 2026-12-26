//! The last gate before a proposal (12 §6): the data rules, the conditions, the bypass and the pause
//! after a NO_GO.

use super::*;
use crate::signal::eval::tests::{SHIPPED, bars, chart, group};
use crate::signal::eval::{Presets, RuleGate};
use crate::signal::scan::tests::{
    above, at, decided, evidence, market, nothing, on_index, remembered, signal_at, spx, strategy,
    strike, text,
};
use intellect_core::contract::Right;
use intellect_core::market_types::Chart;
use intellect_core::reason::Evidence;
use intellect_core::signal_types::{Decision, Judged, Node, SignalOn};
use intellect_core::time::TsNs;
use serde_json::{Value, json};
use std::sync::Arc;

const ID: &str = "spx_oss_2m";

/// What the 2m chart of the strike has.
#[derive(Clone, Copy, Debug)]
struct Has {
    stored: u32,
    of_today: u32,
    /// Since the close of the newest bar.
    age_ms: i64,
}

/// Exactly what the defaults of 18 ask for.
const ENOUGH: Has = Has {
    stored: 200,
    of_today: 8,
    age_ms: 600_000,
};

/// SPX with this strike. The close of its bars is 10. There is no other chart than the one of 2
/// minutes.
fn market_of(name: &str, has: Has) -> MarketSnapshot {
    let own = chart(
        LookAt::OptionStrike,
        TimeFrame::Min2,
        bars(&[["10", "10"]]),
        Vec::new(),
    );
    let own = Chart {
        stored_bars: has.stored,
        session_bars: has.of_today,
        ..own
    };
    let mut state = market(spx(vec![OptionState {
        charts: vec![Arc::new(own)],
        ..strike(name, "3.75")
    }]));
    state.at = TsNs(state.at.0 + has.age_ms * 1_000_000);
    state
}

fn the_strike(market: &MarketSnapshot) -> &OptionState {
    let chain = market.instruments[0].chain.as_ref().unwrap();
    &chain.contracts[0]
}

fn custom(tree: Value) -> GateRules {
    let gate = RuleGate {
        preset: Preset::Custom,
        condition: Some(group(tree)),
    };
    GateRules::compile(&SHIPPED, &gate).unwrap()
}

/// The defaults of 18, with these conditions.
fn rules(members: &[Value]) -> ConfirmRules {
    ConfirmRules {
        gate: custom(json!({ "group": "ALL", "members": members })),
        bypass: false,
        min_bars: 200,
        max_last_bar_age_min: 10,
        fresh_bars: 8,
        no_go_cooldown_s: 300,
    }
}

fn holds() -> Value {
    above("OPTION_STRIKE", "2m", "9")
}

fn fails() -> Value {
    above("OPTION_STRIKE", "2m", "11")
}

/// There is no chart of 5 minutes.
fn skips() -> Value {
    above("OPTION_STRIKE", "5m", "9")
}

const NO_FRAME: Verdict = Verdict::Skip(SkipReason::FrameNotBuilt);

/// Judges the strike for a signal of 10:00.
fn judge(rules: &ConfirmRules, market: &MarketSnapshot, memory: &Memory) -> Confirmed {
    judge_at("10:00", rules, market, memory)
}

fn judge_at(
    time: &str,
    rules: &ConfirmRules,
    market: &MarketSnapshot,
    memory: &Memory,
) -> Confirmed {
    let signal = signal_at(time, on_index(Right::Call));
    let own = strategy(ID).id;
    confirm(&own, rules, &signal, the_strike(market), market, memory)
}

/// It has let the entry go on, in this way.
fn goes_on(confirmed: &Confirmed, vog: VogOutcome) {
    let Gated { record, ended } = &confirmed.gated;
    assert_eq!((record.verdict, ended), (Verdict::Pass, &None));
    assert_eq!((record.gate, confirmed.vog), (Gate::Vog, Some(vog)));
}

/// It has ended the Decision, in this way and with this reason.
fn ends(confirmed: &Confirmed, vog: Option<VogOutcome>, code: ReasonCode) -> Evidence {
    assert_eq!(confirmed.vog, vog);
    assert_ne!(confirmed.gated.record.verdict, Verdict::Pass);
    let Some(Outcome::Suppressed(reason)) = confirmed.gated.ended.clone() else {
        panic!("{:?}", confirmed.gated.ended);
    };
    assert_eq!(reason.code, code);
    assert!(reason.fits_schema(), "{reason:?}");
    reason.evidence
}

fn without_data(confirmed: &Confirmed) -> Evidence {
    let vog = Some(VogOutcome::InsufficientData);
    ends(confirmed, vog, ReasonCode::VogInsufficientData)
}

/// What the owner is told to do when the data are not there.
const IS_THE_RULE: &str =
    "This is the rule working. Nothing to do: the next signal is checked again";

fn no_go(confirmed: &Confirmed) -> Evidence {
    ends(confirmed, Some(VogOutcome::NoGo), ReasonCode::VogNoGo)
}

/// The verdict of each condition of the record, in order.
fn given(confirmed: &Confirmed) -> Vec<Option<Verdict>> {
    let nodes = confirmed.gated.record.conditions.iter();
    let leaves = nodes.filter(|node| matches!(node.node, Node::Condition { .. }));
    leaves.map(|node| node.verdict).collect()
}

fn whole(value: i64) -> EvidenceValue {
    EvidenceValue::Integer(value)
}

/// At exactly its number each data rule holds. A put is judged as a call is, because the price of
/// the option has to rise for both.
#[test]
fn t_sig_007_a_strike_goes_on_when_the_data_and_every_condition_hold() {
    let absent = EvidenceValue::Absent;
    let expected = evidence([
        ("preset", text("CUSTOM")),
        ("bypass", EvidenceValue::Flag(false)),
        ("bars", whole(200)),
        ("min_bars", whole(200)),
        ("last_bar_age_ms", whole(600_000)),
        ("max_last_bar_age_min", whole(10)),
        ("session_bars", whole(8)),
        ("fresh_bars", whole(8)),
        ("data_rule", absent.clone()),
        ("last_no_go", absent),
        ("no_go_cooldown_s", whole(300)),
    ]);
    for name in ["5900:C", "5900:P"] {
        let market = market_of(name, ENOUGH);
        let confirmed = judge(&rules(&[holds(), holds()]), &market, &nothing());
        goes_on(&confirmed, VogOutcome::Go);
        assert_eq!(confirmed.gated.record.values, expected);
        assert_eq!(given(&confirmed), [Some(Verdict::Pass); 2]);
    }
}

/// Each fault of the data, with what the record and the reason say of it.
fn faults() -> [(MarketSnapshot, SkipReason, String, String); 8] {
    use SkipReason::{InsufficientBars, Stale};
    let of = |has| market_of("5900:C", has);
    let few = |bars: u32, evidence: &str| {
        let rule = format!("bars:{bars}/200 {evidence}");
        let cause =
            format!("only {bars} of the 200 price bars that the last check before an entry needs");
        (InsufficientBars, rule, cause)
    };
    let (rule, cause) = ("last_bar_age", "no price bar that is at most 10 min old");
    let old = || (Stale, rule.to_owned(), cause.to_owned());
    let fresh = "only 7 of the 8 price bars of this session that the last check before an entry \
                 needs";
    let fresh = (InsufficientBars, "fresh_bars".to_owned(), fresh.to_owned());

    let mut no_chart = of(ENOUGH);
    let mut no_bar = of(ENOUGH);
    for (market, only_the_bar) in [(&mut no_chart, false), (&mut no_bar, true)] {
        let state = Arc::make_mut(&mut market.instruments[0]);
        let own = Arc::make_mut(&mut state.chain.as_mut().unwrap().contracts[0]);
        if only_the_bar {
            Arc::make_mut(&mut own.charts[0]).bars.clear();
        } else {
            own.charts.clear();
        }
    }
    let has = |stored, of_today, age_ms| Has {
        stored,
        of_today,
        age_ms,
    };
    [
        // Scenario 13.
        (of(has(142, 8, 0)), few(142, "subscribed_but_only_142_bars")),
        (of(has(199, 8, 0)), few(199, "subscribed_but_only_199_bars")),
        (of(has(0, 0, 0)), few(0, "subscribed_but_only_0_bars")),
        (no_chart, few(0, "contract_not_in_cache")),
        (of(has(200, 8, 600_001)), old()),
        (no_bar, old()),
        (of(has(200, 7, 0)), fresh),
        // The first rule that does not hold is the one that is named.
        (of(has(200, 1, 600_001)), old()),
    ]
    .map(|(market, (skip, rule, cause))| (market, skip, rule, cause))
}

/// L-24: without enough data nothing goes on, and the owner reads what is missing.
#[test]
fn t_sig_008_without_enough_data_a_strike_is_refused_and_no_condition_is_judged() {
    for (market, skip, rule, cause) in faults() {
        // Not even a condition that fails is looked at.
        for own in [holds(), fails()] {
            let confirmed = judge(&rules(&[own]), &market, &nothing());
            let bars = confirmed.gated.record.values["bars"].clone();
            let expected = evidence([
                ("bars", bars),
                ("required", whole(200)),
                ("contract", text("SPXW:SPX:20270310:5900:C")),
                ("cause", text(&cause)),
                ("next_step", text(IS_THE_RULE)),
            ]);
            assert_eq!(without_data(&confirmed), expected);
            let record = &confirmed.gated.record;
            assert_eq!(record.verdict, Verdict::Skip(skip), "{rule}");
            assert_eq!(record.values["data_rule"], text(&rule));
            assert_eq!(record.conditions, []);
        }
    }
}

/// The words of the example in 19 §1.
#[test]
fn t_l_024_142_of_200_bars_are_a_refusal_with_the_count() {
    let [(market, ..), ..] = faults();
    let evidence = without_data(&judge(&rules(&[holds()]), &market, &nothing()));
    assert_eq!(evidence["bars"], whole(142));
    assert_eq!(evidence["required"], whole(200));
    let [cause, next_step] = ["cause", "next_step"].map(|name| {
        let EvidenceValue::Text(words) = &evidence[name] else {
            panic!("{evidence:?}");
        };
        words.as_str()
    });
    let message = ReasonCode::VogInsufficientData.entry().text;
    assert_eq!(
        message
            .replace("{cause}", cause)
            .replace("{next_step}", next_step),
        "This strike has only 142 of the 200 price bars that the last check before an entry \
         needs, so it is not traded. This is the rule working. Nothing to do: the next signal is \
         checked again"
    );
}

#[test]
fn t_sig_007_each_data_rule_has_the_number_of_the_strategy() {
    let own = ConfirmRules {
        min_bars: 50,
        max_last_bar_age_min: 1,
        fresh_bars: 3,
        ..rules(&[holds()])
    };
    let judge = |has| judge(&own, &market_of("5900:C", has), &nothing());
    let enough = Has {
        stored: 50,
        of_today: 3,
        age_ms: 60_000,
    };
    goes_on(&judge(enough), VogOutcome::Go);
    for (has, cause) in [
        (
            Has {
                stored: 49,
                ..enough
            },
            "only 49 of the 50 price bars that the last check before an entry needs",
        ),
        (
            Has {
                age_ms: 60_001,
                ..enough
            },
            "no price bar that is at most 1 min old",
        ),
        (
            Has {
                of_today: 2,
                ..enough
            },
            "only 2 of the 3 price bars of this session that the last check before an entry needs",
        ),
    ] {
        let evidence = without_data(&judge(has));
        assert_eq!(evidence["cause"], text(cause));
        assert_eq!(evidence["required"], whole(50));
    }
    // Zero asks for nothing.
    let own = ConfirmRules {
        fresh_bars: 0,
        ..own
    };
    let none_today = Has {
        of_today: 0,
        ..enough
    };
    let market = market_of("5900:C", none_today);
    let confirmed = super::confirm(
        &strategy(ID).id,
        &own,
        &signal_at("10:00", on_index(Right::Call)),
        the_strike(&market),
        &market,
        &nothing(),
    );
    goes_on(&confirmed, VogOutcome::Go);
}

/// After a night the owner reads that the strike waits for its first bar of today. That bar is never
/// too old.
#[test]
fn t_sig_008_before_its_first_bar_of_today_a_strike_waits_for_it() {
    let overnight = market_of(
        "5900:C",
        Has {
            of_today: 0,
            age_ms: 63_120_000,
            ..ENOUGH
        },
    );
    let first = market_of(
        "5900:C",
        Has {
            of_today: 1,
            age_ms: 0,
            ..ENOUGH
        },
    );
    let own = rules(&[holds()]);
    for (market, cause) in [
        (&overnight, "no price bar of today yet"),
        (
            &first,
            "only 1 of the 8 price bars of this session that the last check before an entry needs",
        ),
    ] {
        let evidence = without_data(&judge(&own, market, &nothing()));
        assert_eq!(evidence["cause"], text(cause));
    }
    let own = ConfirmRules {
        fresh_bars: 1,
        ..own
    };
    without_data(&judge(&own, &overnight, &nothing()));
    goes_on(&judge(&own, &first, &nothing()), VogOutcome::Go);
}

/// A part of a millisecond too old is too old.
#[test]
fn a_bar_is_too_old_from_the_first_nanosecond_on() {
    let mut market = market_of("5900:C", ENOUGH);
    market.at.0 += 1;
    let evidence = without_data(&judge(&rules(&[holds()]), &market, &nothing()));
    let cause = "no price bar that is at most 10 min old";
    assert_eq!(evidence["cause"], text(cause));
}

/// Every order of a condition that holds and one without a value.
#[test]
fn t_sig_008_a_condition_without_a_value_is_missing_data() {
    let market = market_of("5900:C", ENOUGH);
    for members in [[holds(), skips()], [skips(), holds()], [skips(), skips()]] {
        let confirmed = judge(&rules(&members), &market, &nothing());
        let evidence = without_data(&confirmed);
        let cause = "no usable value for a condition of the last check before an entry";
        assert_eq!(evidence["cause"], text(cause));
        assert_eq!(evidence["next_step"], text(IS_THE_RULE));
        assert_eq!(evidence["bars"], whole(200));
        let record = &confirmed.gated.record;
        assert_eq!(record.verdict, NO_FRAME);
        assert_eq!(record.values["data_rule"], EvidenceValue::Absent);
        let wanted = members.map(|own| {
            Some(if own == skips() {
                NO_FRAME
            } else {
                Verdict::Pass
            })
        });
        assert_eq!(given(&confirmed), wanted);
    }
}

/// Each half of REQ-SIG-008: missing data go on, a condition that fails does not.
#[test]
fn t_sig_008_a_bypass_lets_missing_data_go_on_and_never_a_condition_that_fails() {
    let with = |bypass, members: &[Value]| ConfirmRules {
        bypass,
        ..rules(members)
    };
    let enough = market_of("5900:C", ENOUGH);
    // There is nothing to pass by, so it is a GO.
    let whole = judge(&with(true, &[holds()]), &enough, &nothing());
    goes_on(&whole, VogOutcome::Go);
    let shown = &whole.gated.record.values["bypass"];
    assert_eq!(*shown, EvidenceValue::Flag(true));

    for members in [
        vec![skips()],
        vec![holds(), skips()],
        vec![skips(), holds()],
    ] {
        let confirmed = judge(&with(true, &members), &enough, &nothing());
        goes_on(&confirmed, VogOutcome::Bypassed);
        without_data(&judge(&with(false, &members), &enough, &nothing()));
    }
    let (inside, never) = (
        json!({ "group": "ANY", "members": [fails(), fails()] }),
        json!({ "group": "NOT", "members": [holds()] }),
    );
    let one_fails = [
        vec![fails()],
        vec![skips(), fails()],
        vec![fails(), skips()],
        vec![holds(), skips(), fails()],
        vec![skips(), inside],
        vec![skips(), never],
    ];
    for members in &one_fails {
        for bypass in [false, true] {
            no_go(&judge(&with(bypass, members), &enough, &nothing()));
        }
    }
    let mut with_a_bar = 0;
    for (market, _, rule, _) in faults() {
        let confirmed = judge(&with(true, &[holds()]), &market, &nothing());
        // The record still says what was missing.
        let record = &confirmed.gated.record;
        assert_eq!(record.values["data_rule"], text(&rule));
        goes_on(&confirmed, VogOutcome::Bypassed);
        // Without a bar a condition has no value, and so it cannot fail.
        let chart = the_strike(&market).charts.first();
        let has_a_bar = chart.is_some_and(|own| own.stored_bars > 0 && !own.bars.is_empty());
        let [Some(verdict)] = given(&confirmed)[..] else {
            panic!("{rule}: it was not judged");
        };
        assert_eq!(verdict == Verdict::Pass, has_a_bar, "{rule}");
        if has_a_bar {
            for members in &one_fails {
                no_go(&judge(&with(true, members), &market, &nothing()));
            }
            with_a_bar += 1;
        }
    }
    assert_eq!(with_a_bar, 5);
}

/// What a gate with this tree gives, without and with the bypass.
fn both(tree: &Value, market: &MarketSnapshot) -> [Confirmed; 2] {
    [false, true].map(|bypass| {
        let own = ConfirmRules {
            gate: custom(tree.clone()),
            bypass,
            ..rules(&[holds()])
        };
        judge(&own, market, &nothing())
    })
}

fn of(kind: &str, members: &[&Value]) -> Value {
    json!({ "group": kind, "members": members })
}

/// Only a PASS of 12 §10 is GO, and no missing value hides a FAIL, in no group. Every condition has
/// a result.
#[test]
fn t_sig_008_a_missing_value_hides_no_fail_in_any_group() {
    let market = market_of("5900:C", ENOUGH);
    let [holds, fails, skips] = &[holds(), fails(), skips()];
    let hides = &of("ALL", &[skips, fails]);
    for (tree, vog) in [
        (of("ANY", &[skips, fails, holds]), VogOutcome::Go),
        (of("NOT", &[fails]), VogOutcome::Go),
        (of("ANY", &[fails, fails]), VogOutcome::NoGo),
        (of("NOT", &[holds]), VogOutcome::NoGo),
        (of("ALL", &[hides]), VogOutcome::NoGo),
        (of("ANY", &[hides, fails]), VogOutcome::NoGo),
        (of("NOT", &[skips, holds]), VogOutcome::NoGo),
        // The group inside fails, so without any stop this is a PASS. 12 §10 says SKIP.
        (of("NOT", &[hides]), VogOutcome::InsufficientData),
        (of("ANY", &[fails, skips]), VogOutcome::InsufficientData),
        (of("NOT", &[fails, skips]), VogOutcome::InsufficientData),
    ] {
        let [without, with] = both(&tree, &market);
        for confirmed in [&without, &with] {
            assert!(given(confirmed).iter().all(Option::is_some), "{tree}");
        }
        match vog {
            VogOutcome::Go => [without, with].iter().for_each(|it| goes_on(it, vog)),
            VogOutcome::NoGo => [without, with].iter().for_each(|it| drop(no_go(it))),
            _ => {
                without_data(&without);
                assert_eq!(without.gated.record.verdict, NO_FRAME, "{tree}");
                goes_on(&with, VogOutcome::Bypassed);
            }
        }
    }
}

/// The newest bar of the strike is a moment too old.
fn old() -> MarketSnapshot {
    let has = Has {
        age_ms: 600_001,
        ..ENOUGH
    };
    market_of("5900:C", has)
}

/// The rule does not work here: the owner has something to do.
fn says_what_is_unknown(evidence: &Evidence) {
    let cause = "no result from the last check before an entry, because this version of Intellect \
                 cannot use one of its conditions";
    assert_eq!(evidence["cause"], text(cause));
    let next_step = "Open the strategy in Studio, and correct that condition or choose another one";
    assert_eq!(evidence["next_step"], text(next_step));
}

/// The bypass is for missing market data alone. A condition that the engine does not know settles
/// nothing, and beside a PASS in a group ANY it hinders nothing.
#[test]
fn t_sig_008_a_condition_that_the_engine_does_not_know_is_never_bypassed() {
    let gone = json!({ "type": "gone", "look_at": "OPTION_STRIKE", "time_frame": "2m" });
    let too_long = json!({ "type": "price_vs_ema", "look_at": "OPTION_STRIKE",
        "time_frame": "2m", "length": 100_000, "relation": "above" });
    let enough = market_of("5900:C", ENOUGH);
    for unknown in &[gone, too_long] {
        // Whether it is the condition that ends the entry also without the bypass.
        for (tree, is_first) in [
            (of("ALL", &[unknown]), true),
            (of("ALL", &[&skips(), unknown]), false),
            (of("ANY", &[&of("NOT", &[unknown]), &skips()]), true),
            // The group inside is a PASS, so only the missing data are in the way.
            (
                of("ALL", &[&skips(), &of("ANY", &[&holds(), unknown])]),
                false,
            ),
        ] {
            // With the bypass an old bar would not stop the entry, so the condition is what is said.
            let [_, on_old_data] = both(&tree, &old());
            let [without, with] = both(&tree, &enough);
            for confirmed in [with, on_old_data] {
                says_what_is_unknown(&without_data(&confirmed));
            }
            let evidence = without_data(&without);
            if is_first {
                says_what_is_unknown(&evidence);
            } else {
                let cause = "no usable value for a condition of the last check before an entry";
                assert_eq!(evidence["cause"], text(cause));
                assert_eq!(evidence["next_step"], text(IS_THE_RULE));
            }
        }
        for confirmed in both(&of("ALL", &[unknown, &fails()]), &enough) {
            no_go(&confirmed);
        }
        let beside = of("ANY", &[unknown, &holds()]);
        for confirmed in both(&beside, &enough) {
            goes_on(&confirmed, VogOutcome::Go);
        }
        // Then the missing data are not bypassed either. Without the bypass no condition is looked at.
        let [without, with] = both(&beside, &old());
        let evidence = without_data(&without);
        assert_eq!(evidence["next_step"], text(IS_THE_RULE));
        says_what_is_unknown(&without_data(&with));
        for confirmed in [without, with] {
            let record = &confirmed.gated.record;
            assert_eq!(record.verdict, Verdict::Skip(SkipReason::Stale));
            assert_eq!(record.values["data_rule"], text("last_bar_age"));
        }
    }
}

/// The chart is there, and the engine did not build the line that a condition reads. That is an
/// error in the gate: never GO, and never bypassed (12 §6).
#[test]
fn t_sig_008_an_error_in_the_gate_is_never_a_go_and_never_bypassed() {
    let not_built = &json!({ "type": "price_vs_ema", "look_at": "OPTION_STRIKE",
        "time_frame": "2m", "length": 21, "relation": "above" });
    let market = market_of("5900:C", ENOUGH);
    for tree in [
        of("ALL", &[not_built]),
        of("ALL", &[&skips(), not_built]),
        of("ANY", &[not_built, &holds()]),
        of("ANY", &[&holds(), not_built]),
        of("ALL", &[&holds(), &of("ANY", &[&holds(), not_built])]),
    ] {
        // With the bypass an old bar would not stop the entry, so the error is what is said.
        let [_, on_old_data] = both(&tree, &old());
        let [without, with] = both(&tree, &market);
        for confirmed in [without, with, on_old_data] {
            let evidence = without_data(&confirmed);
            let cause = "no result from the last check before an entry, because Intellect could \
                         not work out one of its conditions";
            assert_eq!(evidence["cause"], text(cause));
            let next_step = "This is a fault of Intellect, not of your strategy. The next signal \
                             is checked again";
            assert_eq!(evidence["next_step"], text(next_step));
            let values = &confirmed.gated.record.values;
            assert_eq!(values["data_rule"], text("gate_error"), "{tree}");
        }
    }
    for confirmed in both(&of("ALL", &[not_built, &fails()]), &market) {
        no_go(&confirmed);
    }
}

#[test]
fn t_sig_009_a_refused_strike_names_every_condition_with_what_it_gave() {
    let market = market_of("5900:C", ENOUGH);
    let inside = json!({ "group": "ANY", "members": [holds(), fails()] });
    let members = [skips(), fails(), inside, fails()];
    let confirmed = judge(&rules(&members), &market, &nothing());
    let item = |place: &str, result: &str| {
        evidence([
            ("path", text(&format!("confirm.condition{place}"))),
            ("rule_type", text("price_level")),
            ("result", text(result)),
        ])
    };
    let expected = evidence([
        ("strategy", text(ID)),
        ("contract", text("SPXW:SPX:20270310:5900:C")),
        (
            "cause",
            text("it did not pass the last check before an entry"),
        ),
        (
            "conditions",
            EvidenceValue::Items(vec![
                item(".members[0]", "SKIP FRAME_NOT_BUILT"),
                item(".members[1]", "FAIL"),
                item(".members[2].members[0]", "PASS"),
                item(".members[2].members[1]", "FAIL"),
                item(".members[3]", "FAIL"),
            ]),
        ),
    ]);
    assert_eq!(no_go(&confirmed), expected);
    // The record has what each looked at, its frame and the values that it compared.
    let record = &confirmed.gated.record;
    assert_eq!(record.verdict, Verdict::Fail);
    let failed = record.conditions.iter();
    let failed = failed.filter(|node| node.verdict == Some(Verdict::Fail));
    let mut leaves = 0;
    for node in failed {
        let Node::Condition {
            look_at,
            time_frame,
            values,
            ..
        } = &node.node
        else {
            continue;
        };
        assert_eq!((*look_at, *time_frame), OWN_CHART);
        let compared = values.values().cloned().collect::<Vec<_>>();
        let number = |text: &str| EvidenceValue::Reading(text.parse().unwrap());
        assert!(compared.contains(&number("10")), "{values:?}");
        assert!(compared.contains(&number("11")), "{values:?}");
        leaves += 1;
    }
    assert_eq!(leaves, 3);
}

/// The Decision of the strategy on this strike.
fn decision(time: &str, confirmed: &Confirmed) -> Decision {
    let on = on_index(Right::Call);
    let outcome = confirmed.gated.ended.clone().unwrap_or(Outcome::Approved);
    let mut decision = decided(ID, signal_at(time, on), outcome);
    let Judged::Signal { contract, .. } = &mut decision.judged else {
        panic!("a signal");
    };
    *contract = Some("SPXW:SPX:20270310:5900:C".parse().unwrap());
    decision.vog = confirmed.vog;
    decision
}

/// Scenario 12, its second half.
#[test]
fn t_sig_009_after_a_no_go_the_strike_waits_for_the_pause() {
    let market = market_of("5900:C", ENOUGH);
    let refuses = rules(&[fails()]);
    let mut memory = nothing();
    let first = judge_at("10:00", &refuses, &market, &memory);
    no_go(&first);
    memory.learn(&decision("10:00", &first));
    // The strike would pass now, and it is not looked at.
    let own = |no_go_cooldown_s| ConfirmRules {
        no_go_cooldown_s,
        bypass: true,
        ..rules(&[holds()])
    };
    for (time, pause, waits) in [
        ("10:00", 30, true),
        ("10:02", 300, true),
        ("10:04", 300, true),
        ("10:04", 241, true),
        ("10:04", 240, false),
        ("10:06", 300, false),
        ("10:58", 3_600, true),
        ("11:00", 3_600, false),
    ] {
        let confirmed = judge_at(time, &own(pause), &market, &memory);
        let last_no_go = EvidenceValue::At(at("2027-03-10T10:00"));
        let values = &confirmed.gated.record.values;
        assert_eq!(values["last_no_go"], last_no_go);
        assert_eq!(values["no_go_cooldown_s"], whole(pause.into()));
        if !waits {
            goes_on(&confirmed, VogOutcome::Go);
            continue;
        }
        let cause = format!(
            "it did not pass the last check before an entry, and {pause} seconds have not gone \
             by since"
        );
        let expected = evidence([
            ("strategy", text(ID)),
            ("contract", text("SPXW:SPX:20270310:5900:C")),
            ("cause", text(&cause)),
            ("conditions", EvidenceValue::Items(vec![])),
        ]);
        let given = ends(&confirmed, None, ReasonCode::VogNoGo);
        assert_eq!(given, expected, "{time}");
        assert_eq!(confirmed.gated.record.verdict, Verdict::Fail);
        assert_eq!(confirmed.gated.record.conditions, []);
        // A signal that waited does not make the pause longer.
        memory.learn(&decision(time, &confirmed));
    }
}

/// "The same (strategy, strike, direction)" (REQ-SIG-009).
#[test]
fn t_sig_009_the_pause_is_that_of_one_strategy_and_one_strike() {
    let refused = judge(&rules(&[fails()]), &market_of("5900:C", ENOUGH), &nothing());
    let memory = remembered(&[decision("10:00", &refused)]);
    let own = rules(&[holds()]);
    for (id, name, waits) in [
        (ID, "5900:C", true),
        (ID, "5900:P", false),
        (ID, "5910:C", false),
        ("spx_retest", "5900:C", false),
    ] {
        let market = market_of(name, ENOUGH);
        // Nothing depends on the scanner that gave the signal.
        for on in [
            on_index(Right::Call),
            SignalOn::Contract(the_strike(&market).contract.clone()),
        ] {
            let signal = signal_at("10:02", on);
            let id = strategy(id).id;
            let strike = the_strike(&market);
            let confirmed = confirm(&id, &own, &signal, strike, &market, &memory);
            assert_eq!(confirmed.vog.is_none(), waits, "{id} {name}");
        }
    }
}

/// Only a NO_GO begins it, and a restart gives it back from the Decisions in any order.
#[test]
fn t_sig_009_only_a_no_go_begins_the_pause() {
    let (enough, own) = (market_of("5900:C", ENOUGH), rules(&[holds()]));
    let after = |decisions: &[Decision]| {
        let confirmed = judge_at("10:04", &own, &enough, &remembered(decisions));
        confirmed.gated.record.values["last_no_go"].clone()
    };
    let absent = EvidenceValue::Absent;
    let bypassing = ConfirmRules {
        bypass: true,
        ..rules(&[skips()])
    };
    for (rules, vog) in [
        (own.clone(), VogOutcome::Go),
        (rules(&[skips()]), VogOutcome::InsufficientData),
        (bypassing, VogOutcome::Bypassed),
    ] {
        let confirmed = judge(&rules, &enough, &nothing());
        assert_eq!(confirmed.vog, Some(vog));
        assert_eq!(after(&[decision("10:00", &confirmed)]), absent);
    }
    let refused = judge(&rules(&[fails()]), &enough, &nothing());
    let [early, late] = ["09:58", "10:02"].map(|time| decision(time, &refused));
    let last = EvidenceValue::At(at("2027-03-10T10:02"));
    assert_eq!(after(&[early.clone(), late.clone()]), last);
    assert_eq!(after(&[late, early]), last);
}

fn off() -> GateRules {
    let gate = RuleGate {
        preset: Preset::Off,
        condition: None,
    };
    GateRules::compile(&SHIPPED, &gate).unwrap()
}

/// 12 §3: "not evaluated", so nothing is asked of the data either.
#[test]
fn t_sig_007_confirm_that_is_off_lets_every_strike_pass() {
    let own = ConfirmRules {
        gate: off(),
        ..rules(&[holds()])
    };
    for (market, ..) in faults() {
        let confirmed = judge(&own, &market, &nothing());
        assert_eq!(confirmed.vog, None);
        assert_eq!(confirmed.gated.ended, None);
        let record = confirmed.gated.record;
        assert_eq!((record.gate, record.verdict), (Gate::Vog, Verdict::Pass));
        assert_eq!(record.values, evidence([("preset", text("OFF"))]));
        assert_eq!(record.conditions, []);
    }
    assert_eq!(own.needs(), []);
}

#[test]
fn t_sig_007_confirm_keeps_the_chart_of_the_data_rules_ready() {
    let presets = Presets::shipped(&SHIPPED).unwrap();
    let standard = RuleGate {
        preset: Preset::Standard,
        condition: Some(presets.confirm.standard),
    };
    let with = |gate| ConfirmRules {
        gate,
        min_bars: 120,
        ..rules(&[holds()])
    };
    // The conditions read this chart too: one need, with the larger warm-up.
    let gate = GateRules::compile(&SHIPPED, &standard).unwrap();
    let [own] = &gate.needs()[..] else {
        panic!("{:?}", gate.needs());
    };
    assert!(own.warmup_bars < 120);
    let expected = ChartNeed {
        warmup_bars: 120,
        ..own.clone()
    };
    assert_eq!(with(gate).needs(), [expected]);
    let slow = json!({ "type": "price_vs_ema", "look_at": "OPTION_STRIKE", "time_frame": "2m",
        "length": 300, "relation": "above" });
    let gate = custom(json!({ "group": "ALL", "members": [slow] }));
    let own = gate.needs();
    assert!(own[0].warmup_bars >= 300);
    assert_eq!(with(gate).needs(), own);
    // No condition reads it.
    let gate = custom(json!({ "group": "ALL", "members": [skips()] }));
    let mut expected = gate.needs();
    expected.push(ChartNeed {
        look_at: LookAt::OptionStrike,
        time_frame: TimeFrame::Min2,
        warmup_bars: 120,
        bars: 1,
        indicators: vec![],
    });
    assert_eq!(expected.len(), 2);
    assert_eq!(with(gate).needs(), expected);
}
