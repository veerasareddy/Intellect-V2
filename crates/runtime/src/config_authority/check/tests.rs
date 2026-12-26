//! What the check says of each field, before anything is applied.

use super::*;
use crate::config_authority::tests::{entry, from_0_to_9};
use intellect_core::config::{Defined, Entry, MANIFEST, Shipped, fields};
use intellect_core::definition::DefinitionVersion;
use intellect_core::reason::{Reason, ReasonCode};
use serde_json::{Value, json, to_value};

const KEEP: &str = "backups.keep";
const FULL_PREMIUM: &str = "risk.size_on_full_premium";

/// The settings of this build and one of each class of 18.
fn manifest() -> Vec<Entry> {
    let mut manifest = MANIFEST.to_vec();
    for (id, activation) in [
        ("hot", Activation::Hot),
        ("trade", Activation::NextTrade),
        ("flat", Activation::NextFlat),
        ("restart", Activation::Restart),
    ] {
        let number = from_0_to_9(Shipped::One(5));
        manifest.push(Entry {
            activation,
            ..entry(id, number)
        });
    }
    manifest
}

/// The answer to these values of the page, on the shipped values.
struct Asks {
    manifest: Vec<Entry>,
    latest: Latest,
}

impl Asks {
    fn new() -> Self {
        let manifest = manifest();
        let every = fields(&manifest, &Defined::default()).into_iter();
        let values = every.map(|field| (field.id, field.default)).collect();
        Self {
            latest: Latest::first(values),
            manifest,
        }
    }

    fn check(&self, values: Value) -> Check {
        self.check_with(values, &Back::default())
    }

    fn check_with(&self, values: Value, back: &Back) -> Check {
        let values = serde_json::from_value(values).unwrap();
        let fields = fields(&self.manifest, &Defined::default());
        super::check(&fields, &self.latest, &values, back)
    }

    /// The fields as the page gets them, where no scope is flat.
    fn shown(&self, values: Value) -> Value {
        to_value(self.check(values).shown(|_| false)).unwrap()
    }
}

/// The line of a value that is good.
fn good(field: &str, [old, new]: [Value; 2], takes_effect: &str) -> Value {
    json!({
        "field": field, "old": old, "new": new, "problem": null, "takes_effect": takes_effect,
        "reauth": null,
    })
}

fn bad(field: &str, [old, new]: [Value; 2], problem: &str) -> Value {
    json!({
        "field": field, "old": old, "new": new, "problem": problem, "takes_effect": null,
        "reauth": null,
    })
}

/// A strategy that comes back with these settings changed.
fn comes_back(changes: &[(&'static str, [SettingValue; 2])]) -> Back {
    let strategy = StrategyBack {
        id: "st_00000001".parse().unwrap(),
        version: DefinitionVersion::new(3).unwrap(),
        stays_out: None,
        changes: changes.to_vec(),
    };
    Back {
        strategies: vec![strategy],
        ..Back::default()
    }
}

#[test]
fn t_fsm_104_a_strategy_that_comes_back_with_more_risk_asks_for_the_password() {
    let asks = Asks::new();
    let share = "lane.{lane}.per_trade_risk_pct";
    let [low, high] = ["0.25", "0.50"].map(|share| SettingValue::Pct(share.parse().unwrap()));
    let [one, two] = [1, 2].map(SettingValue::Int);
    let count = "lane.{lane}.max_concurrent";
    // The body of today cannot be read, so nobody knows what it risks.
    let unread = SettingValue::Text(String::new());
    for (changes, raises) in [
        (vec![], false),
        (vec![(share, [low.clone(), high.clone()])], true),
        (vec![(share, [high.clone(), low.clone()])], false),
        (vec![(count, [one.clone(), two.clone()])], true),
        (vec![(count, [two.clone(), one.clone()])], false),
        // One of them is enough.
        (
            vec![(share, [high, low.clone()]), (count, [one, two])],
            true,
        ),
        (vec![(share, [unread, low])], true),
    ] {
        let mut check = asks.check_with(json!({KEEP: 15}), &comes_back(&changes));
        assert_eq!(check.asks_password(), raises, "{changes:?}");
        let reauth = raises.then_some("RAISES_RISK_LIMIT");
        let expected = json!([{
            "id": "st_00000001", "version": 3, "refused": null, "reauth": reauth,
        }]);
        assert_eq!(to_value(check.take_strategies()).unwrap(), expected);
    }
}

/// 19 §4: a lower stop buys more only while the size is made of the stop. The settings count as
/// they stand after the change.
#[test]
fn t_fsm_104_another_shield_asks_while_the_size_is_made_of_the_stop() {
    let mut asks = Asks::new();
    for (shield, stop) in [("rapid", "0.20"), ("day", "0.30")] {
        let id = format!("shield.{shield}.hard_stop_pct");
        let stop = SettingValue::Pct(stop.parse().unwrap());
        asks.latest.values.insert(id, stop);
    }
    let [rapid, day] = ["RAPID", "DAY"].map(|shield| SettingValue::Text(shield.to_owned()));
    let shield = "lane.{lane}.shield";
    let lower = comes_back(&[(shield, [day.clone(), rapid.clone()])]);
    let higher = comes_back(&[(shield, [rapid, day])]);
    let asks_for = |values: Value, back: &Back| {
        let strategies = asks.check_with(values, back).take_strategies();
        strategies[0].reauth.is_some()
    };
    assert!(!asks_for(json!({KEEP: 15}), &lower));
    assert!(asks_for(json!({FULL_PREMIUM: false}), &lower));
    assert!(!asks_for(json!({FULL_PREMIUM: false}), &higher));
}

/// The old stop is the one before the change, also when the change moves it.
#[test]
fn t_fsm_104_another_shield_is_judged_with_the_stop_that_it_had() {
    let pct = |stop: &str| SettingValue::Pct(stop.parse().unwrap());
    let [rapid, day] = ["RAPID", "DAY"].map(|shield| SettingValue::Text(shield.to_owned()));
    let back = comes_back(&[("lane.{lane}.shield", [rapid, day])]);
    for ([old, new], raises) in [(["0.40", "0.20"], true), (["0.20", "0.40"], false)] {
        let mut asks = Asks::new();
        asks.latest.values.extend([
            (FULL_PREMIUM.to_owned(), SettingValue::Flag(false)),
            ("shield.rapid.hard_stop_pct".to_owned(), pct(old)),
            ("shield.day.hard_stop_pct".to_owned(), pct("0.30")),
        ]);
        let mut check = asks.check_with(json!({"shield.rapid.hard_stop_pct": new}), &back);
        let strategy = &check.take_strategies()[0];
        assert_eq!(strategy.reauth.is_some(), raises, "{old} to {new}");
    }
}

#[test]
fn t_fsm_106_a_change_that_the_strategies_refuse_is_not_valid_and_asks_for_nothing() {
    let asks = Asks::new();
    let back = Back {
        refused: Some(Reason::new(ReasonCode::DefinitionArchived, [])),
        ..Back::default()
    };
    let check = asks.check_with(json!({FULL_PREMIUM: false}), &back);
    assert!(!check.is_valid() && !check.asks_password());
    // A strategy that stays out holds nothing up, and it alone makes no version.
    let mut back = comes_back(&[]);
    back.strategies[0].stays_out = Some(ReasonCode::DefinitionArchived);
    let mut check = asks.check_with(json!({KEEP: 15}), &back);
    assert!(check.is_valid());
    assert_eq!(
        to_value(check.take_strategies()).unwrap()[0]["refused"],
        "DEFINITION_ARCHIVED"
    );
    assert!(!asks.check_with(json!({}), &comes_back(&[])).is_valid());
}

#[test]
fn t_fsm_102_each_field_says_when_it_takes_effect() {
    let asks = Asks::new();
    let every = json!({"hot": 6, "trade": 6, "flat": 6, "restart": 6});
    let change = || [json!(5), json!(6)];
    let expected = json!([
        good("flat", change(), "NEXT_FLAT"),
        good("hot", change(), "NOW"),
        good("restart", change(), "RESTART"),
        good("trade", change(), "NEXT_TRADE"),
    ]);
    assert_eq!(asks.shown(every.clone()), expected);
    let check = asks.check(every);
    assert!(check.is_valid() && !check.asks_password());
    // Only the value that waits for a flat scope makes it ask, and then it is there at once.
    let mut asked = 0;
    let shown = check.shown(|_| {
        asked += 1;
        true
    });
    assert_eq!(to_value(&shown[0]).unwrap(), good("flat", change(), "NOW"));
    assert_eq!(asked, 1);
    assert_eq!(to_value(&shown[2]).unwrap(), expected[2]);
}

/// The page can save a value back to the one in force while another one waits.
#[test]
fn t_fsm_102_a_change_back_to_the_value_in_force_waits_for_nothing() {
    let mut asks = Asks::new();
    let (edits, _): (Vec<_>, Vec<_>) = asks
        .check(json!({"restart": 6}))
        .edits()
        .unwrap()
        .into_iter()
        .unzip();
    asks.latest = asks.latest.after(edits).0;
    assert_eq!(asks.latest.waiting.len(), 1);
    let back = asks.shown(json!({"restart": 5}));
    assert_eq!(back, json!([good("restart", [json!(6), json!(5)], "NOW")]));
}

#[test]
fn t_fsm_103_one_bad_value_makes_the_whole_change_bad_and_the_good_ones_are_shown() {
    let asks = Asks::new();
    let values = json!({"hot": 6, "restart": 10, "other": 1, "trade": 5});
    let expected = json!([
        good("hot", [json!(5), json!(6)], "NOW"),
        // Nothing is known of its old value.
        bad(
            "other",
            [Value::Null, json!(1)],
            "the manifest has no such field"
        ),
        bad(
            "restart",
            [json!(5), json!(10)],
            "10 is outside the bounds 0 to 9"
        ),
    ]);
    assert_eq!(asks.shown(values.clone()), expected);
    assert!(!asks.check(values).is_valid());
    // It changes nothing.
    let nothing = asks.check(json!({"hot": 5}));
    assert!(!nothing.is_valid());
    assert_eq!(asks.shown(json!({"hot": 5})), json!([]));
    assert!(!asks.check(json!({})).is_valid());
}

#[test]
fn t_fsm_103_no_draft_switches_a_mode_or_changes_a_fact_of_an_instrument() {
    let asks = Asks::new();
    let modes = "a command of its own switches it, and never a saved setting";
    for id in MODE_FIELDS {
        let found = asks.check(json!({id: true, KEEP: 15})).edits();
        assert_eq!(found.unwrap_err(), [(id.to_owned(), modes.to_owned())]);
    }
    let fact = "it is a fact about the instrument, and no setting";
    for part in ["multiplier", "strike_step", "tick_grid", "calendar"] {
        let id = format!("instrument.SPX.{part}");
        let found = asks.check(json!({&id: 1})).edits();
        assert_eq!(found.unwrap_err(), [(id, fact.to_owned())]);
    }
    for id in [
        "instrument.SPX.strike_window",
        "instrument.SPX",
        "other.SPX.multiplier",
        "instrument.multiplier",
    ] {
        assert!(!is_fact(id), "{id}");
    }
}

/// The whole change counts: whichever of the two it changes, the answer names both.
#[test]
fn t_cfg_003_a_feed_is_never_lost_before_it_is_late() {
    let mut asks = Asks::new();
    let problem = |lost: i64, late: i64| {
        format!(
            "\"Price feed is lost after\" ({lost} seconds) cannot be shorter than \"Price feed is \
             late after\" ({late} seconds)"
        )
    };
    let refused = |asks: &Asks, values: Value| asks.check(values).edits().unwrap_err();
    let lost = |problem: String| vec![(LOST.to_owned(), problem)];
    let is_good = |asks: &Asks, values: Value| asks.check(values).is_valid();
    let both = json!({LOST: 20, LATE: 21});
    assert_eq!(refused(&asks, both), lost(problem(20, 21)));
    // Equal is not shorter.
    for values in [
        json!({LOST: 15}),
        json!({LATE: 60}),
        json!({LOST: 30, LATE: 30}),
    ] {
        assert!(is_good(&asks, values.clone()), "{values}");
    }

    let mut set = |id: &str, value: i64| {
        let old = asks
            .latest
            .values
            .insert(id.to_owned(), SettingValue::Int(value));
        assert!(old.is_some());
    };
    set(LATE, 30);
    set(LOST, 40);
    assert_eq!(refused(&asks, json!({LOST: 29})), lost(problem(29, 30)));
    assert_eq!(refused(&asks, json!({LATE: 41})), lost(problem(40, 41)));
    assert!(is_good(&asks, json!({LOST: 50, LATE: 41})));
    // Its place is that of its id, and its value is the one that stays.
    let shown = asks.shown(json!({"hot": 6, LATE: 41, KEEP: 15}));
    let ids = [0, 1, 2, 3].map(|index| shown[index]["field"].clone());
    assert_eq!(json!(ids), json!([KEEP, "hot", LOST, LATE]));
    let stays = [json!(40), json!(40)];
    assert_eq!(shown[2], bad(LOST, stays, &problem(40, 41)));

    // A value with a problem of its own keeps that one.
    let own = refused(&asks, json!({LOST: "text", LATE: 41}));
    let type_of = "the setting does not take such a value";
    assert_eq!(own, lost(type_of.to_owned()));

    // An earlier build has stored such a pair. Nothing else is saved until it is put right.
    let mut stored = asks;
    for (id, value) in [(LOST, 15), (LATE, 60)] {
        let value = SettingValue::Int(value);
        stored.latest.values.insert(id.to_owned(), value);
    }
    assert_eq!(refused(&stored, json!({KEEP: 15})), lost(problem(15, 60)));
    assert!(is_good(&stored, json!({KEEP: 15, LOST: 60})));
    assert!(is_good(&stored, json!({LATE: 15})));
}

#[test]
fn t_fsm_104_the_change_asks_for_the_password_only_when_it_would_be_made() {
    let asks = Asks::new();
    let raise = json!({FULL_PREMIUM: false});
    let mut line = good(FULL_PREMIUM, [json!(true), json!(false)], "NEXT_TRADE");
    line["reauth"] = json!("RAISES_RISK_LIMIT");
    assert_eq!(asks.shown(raise.clone()), json!([line]));
    assert!(asks.check(raise).asks_password());
    // It makes no version, so it raises nothing.
    let refused = json!({FULL_PREMIUM: false, "hot": 10});
    assert!(!asks.check(refused).asks_password());
    assert!(!asks.check(json!({"hot": 6})).asks_password());
}

/// Whether the size is made of the stop is said by the values after the change, not before it.
#[test]
fn t_fsm_104_a_lower_stop_is_judged_with_what_changes_beside_it() {
    let mut asks = Asks::new();
    let stop = "shield.rapid.hard_stop_pct";
    let reauth = |asks: &Asks, is_on: bool| {
        let shown = asks.shown(json!({stop: "0.10", FULL_PREMIUM: is_on}));
        let shown = shown.as_array().unwrap().clone();
        let line = shown.into_iter().find(|line| line["field"] == stop);
        line.unwrap()["reauth"].clone()
    };
    assert_eq!(reauth(&asks, true), Value::Null);
    assert_eq!(reauth(&asks, false), "RAISES_RISK_LIMIT");
    let off = SettingValue::Flag(false);
    asks.latest.values.insert(FULL_PREMIUM.to_owned(), off);
    assert_eq!(reauth(&asks, false), "RAISES_RISK_LIMIT");
    assert_eq!(reauth(&asks, true), Value::Null);
}

#[test]
fn t_fsm_106_what_comes_back_leaves_out_the_modes_and_names_what_this_build_does_not_have() {
    let manifest = manifest();
    let fields = fields(&manifest, &Defined::default());
    let of = |values: Value| -> Edits { serde_json::from_value(values).unwrap() };
    let mut stored = json!({
        "gone": 1, "hot": 6, KEEP: 91, "old.name": 2, "instrument.SPX.multiplier": 100,
    });
    for id in MODE_FIELDS {
        stored[id] = json!(true);
    }
    let asked = Asked::of(of(stored), of(json!({KEEP: 15, "typed": 1})), &fields);
    assert_eq!(asked.left_out, ["gone", "old.name"]);
    // What the owner has typed is read like any draft, so an id that nobody knows stays in it.
    let expected = json!({
        "hot": 6, KEEP: 15, "typed": 1, "instrument.SPX.multiplier": 100,
    });
    assert_eq!(json!(asked.edits), expected);
}
