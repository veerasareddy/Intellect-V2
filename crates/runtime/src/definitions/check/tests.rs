use super::*;
use crate::config_authority::InForce;
use crate::definitions::registry::next;
use crate::definitions::templates::{Template, shipped};
use intellect_core::enums::DefinitionState::{self, Active, Paused};
use intellect_core::enums::WealthPlan;
use intellect_core::event::{
    DefinitionApplied, DefinitionArchived, DefinitionAuthor, DefinitionCause, DefinitionCreated,
    DefinitionDraftSaved, DefinitionOrigin, DefinitionPaused, Event,
};
use intellect_core::time::TsNs;
use serde_json::{Value, json};
use std::fs::{self, File};
use std::sync::LazyLock;
use tracing::Dispatch;
use tracing::subscriber::NoSubscriber;
use tracing_subscriber::util::SubscriberInitExt;

const CALL: &str = "spx_oss_call_2m";
const PUT: &str = "spx_oss_put_2m";
const SPY_CALL: &str = "spy_move_call_5m";
const SPY_PUT: &str = "spy_move_put_5m";
const BOTH: &str = "spx_oss_2m";

/// The templates of this build, with what the scanners among them became.
struct Bench {
    rules: Rules,
    templates: Vec<Template>,
    definitions: Registry,
    in_force: InForce,
}

fn saved(id: &str, version: Option<&SavedDefinition>, body: &Value) -> SavedDefinition {
    let id = match body["kind"].as_str().unwrap() {
        "SCANNER" => DefinitionId::Scanner(id.parse().unwrap()),
        _ => DefinitionId::Strategy(id.parse().unwrap()),
    };
    SavedDefinition {
        id,
        version: next(version).unwrap(),
        body: body.to_string(),
        catalogue_version: 1,
        cause: DefinitionCause::OwnerEdit,
        author: DefinitionAuthor::Owner,
        derived_from: None,
        targets: Vec::new(),
    }
}

impl Bench {
    fn new() -> Self {
        let catalogue = Catalogue::shipped().unwrap();
        let mut bench = Self {
            rules: Rules {
                presets: Presets::shipped(&catalogue).unwrap(),
                catalogue,
                instruments: Arc::new(market::registry::Registry::shipped().unwrap()),
            },
            templates: shipped().unwrap(),
            definitions: Registry::default(),
            in_force: InForce::shipped(),
        };
        for id in [CALL, PUT, SPY_CALL, SPY_PUT] {
            bench.add(id, Active, &bench.body(id));
        }
        bench
    }

    /// The body of a template as JSON, for a test to change.
    fn body(&self, id: &str) -> Value {
        let mut found = self.templates.iter().filter(|template| template.id == id);
        serde_json::to_value(&found.next().unwrap().body).unwrap()
    }

    /// Adds a definition with this body in this state.
    fn add(&mut self, id: &str, state: DefinitionState, body: &Value) {
        let draft = saved(id, None, body);
        let applied = saved(id, Some(&draft), body);
        let id = draft.id.clone();
        let mut events = vec![
            Event::DefinitionCreated(DefinitionCreated {
                id: id.clone(),
                origin: DefinitionOrigin::User,
                name: format!("The one {id}"),
                template: None,
            }),
            Event::DefinitionDraftSaved(DefinitionDraftSaved(draft)),
        ];
        if state != DefinitionState::Draft {
            events.push(Event::DefinitionApplied(DefinitionApplied {
                saved: applied,
                config_version: 1,
                plan_epoch: 1,
            }));
        }
        match state {
            Paused => events.push(Event::DefinitionPaused(DefinitionPaused { id })),
            Archived => events.push(Event::DefinitionArchived(DefinitionArchived { id })),
            _ => {}
        }
        for event in events {
            self.definitions.learn(TsNs(0), &event).unwrap();
        }
    }

    fn read(&self, id: &str, body: &Value) -> Result<Ready, Reason> {
        self.read_with(id, body, Some(limits_of(&self.in_force.now())))
    }

    fn read_with(&self, id: &str, body: &Value, limits: Option<Limits>) -> Result<Ready, Reason> {
        let check = Check {
            rules: &self.rules,
            definitions: &self.definitions,
            config: &self.in_force.now(),
            limits,
        };
        check.read(&saved(id, None, body))
    }

    fn strategies(&self, body: &Value) -> Vec<Strategy> {
        match self.read(BOTH, body).unwrap() {
            Ready::Strategy(strategies) => strategies,
            Ready::Scanner(_) => panic!("a scanner"),
        }
    }

    /// The code and the evidence with which this body is refused.
    fn refused(&self, id: &str, body: &Value) -> Value {
        let reason = self.read(id, body).unwrap_err();
        assert!(reason.fits_schema(), "{reason:?}");
        json!([reason.code.to_string(), reason.evidence])
    }
}

/// `field` names a place in the body as a refusal does, without the parts of a list.
fn with(body: &Value, field: &str, value: Value) -> Value {
    let mut body = body.clone();
    let place = field.split('.').fold(&mut body, |at, part| &mut at[part]);
    *place = value;
    body
}

fn problem(id: &str, field: &str, problem: &str) -> Value {
    all_of(id, &[(field, problem)])
}

/// The refusal that names these problems and no other.
fn all_of(id: &str, problems: &[(&str, &str)]) -> Value {
    let problems = problems.iter();
    let problems = problems.map(|(field, problem)| json!({"field": field, "problem": problem}));
    let problems: Vec<_> = problems.collect();
    json!(["CONFIG_VALIDATION_FAILED", {"target": id, "problems": problems}])
}

fn no_such_instrument(name: &str) -> Value {
    json!(["OUT_OF_SCOPE", {"kind": "instrument", "value": name}])
}

/// M1-18: every shipped file passes the check of its rules, with the default settings.
#[test]
fn every_template_can_be_applied_as_it_ships() {
    let bench = Bench::new();
    for id in [CALL, PUT, SPY_CALL, SPY_PUT] {
        let ready = bench.read(id, &bench.body(id)).unwrap();
        assert!(matches!(ready, Ready::Scanner(_)), "{id}");
    }
    let strategies = bench.strategies(&bench.body(BOTH));
    assert_eq!(strategies.len(), 1);
    assert_eq!(strategies[0].instrument, UnderlyingId::Spx);
    assert_eq!(bench.templates.len(), 5);
}

/// A value that has to be there is asked for by name, and none is filled in.
#[test]
fn a_value_that_is_missing_is_named_and_never_filled_in() {
    let bench = Bench::new();
    let of_a_scanner = ["instrument", "direction", "cooldown_seconds", "condition"];
    let of_strikes = ["price_min", "price_max", "delta_min", "delta_max"];
    let of_a_strategy = [
        "direction",
        "only_if.call",
        "only_if.put",
        "confirm",
        "vog.bypass",
        "vog.min_bars",
        "vog.max_last_bar_age_min",
        "vog.fresh_bars",
        "vog.no_go_cooldown_s",
        "strike_from_signal",
        "target_delta",
        "entry_price_basis",
        "entry_discount_pct",
        "order_timeout_s",
        "shield",
        "cooldown_minutes",
        "max_concurrent",
        "wealth_plan",
        "hold_to_cash_settlement",
    ];
    let of_a_scanner = of_a_scanner.iter().chain(&of_strikes);
    let of_a_scanner = of_a_scanner.map(|field| (CALL, field));
    for (id, field) in of_a_scanner.chain(of_a_strategy.iter().map(|field| (BOTH, field))) {
        let body = with(&bench.body(id), field, Value::Null);
        assert_eq!(bench.refused(id, &body), problem(id, field, NOT_GIVEN));
    }
    let body = with(&bench.body(BOTH), "only_if", Value::Null);
    let both = ["only_if.call", "only_if.put"].map(|field| (field, NOT_GIVEN));
    assert_eq!(bench.refused(BOTH, &body), all_of(BOTH, &both));
    let body = with(&bench.body(BOTH), "target_pct", Value::Null);
    let words = "There is no profit target that holds at every value of the VIX. Set one";
    let refused = problem(BOTH, "target_pct", words);
    assert_eq!(bench.refused(BOTH, &body), refused);
}

/// REQ-RSK-002, REQ-SIG-004: what the RiskAuthority is asked with comes from the version in force.
#[test]
fn a_strategy_has_the_plan_and_the_limits_that_its_version_says() {
    let bench = Bench::new();
    let shown = |own: &Strategy| {
        let holds = own.holds_to_settlement;
        (own.wealth_plan, own.risk_pct, own.max_concurrent, holds)
    };
    let body = bench.body(BOTH);
    let shipped = (WealthPlan::Wm235k, None, 1, false);
    assert_eq!(shown(&bench.strategies(&body)[0]), shipped);
    let body = with(&body, "wealth_plan", json!("WM231K"));
    let body = with(&body, "per_trade_risk_pct", json!("0.4"));
    let body = with(&body, "max_concurrent", json!(3));
    let body = with(&body, "hold_to_cash_settlement", json!(true));
    let own = (WealthPlan::Wm231k, Some("0.4".parse().unwrap()), 3, true);
    assert_eq!(shown(&bench.strategies(&body)[0]), own);
}

/// The bounds of 18, each at its two ends and just outside them.
#[test]
fn a_value_outside_the_bounds_of_its_setting_is_refused() {
    let bench = Bench::new();
    for (id, field, inside, outside) in [
        (
            CALL,
            "cooldown_seconds",
            json!([10, 3600]),
            json!([9, 3601]),
        ),
        (
            CALL,
            "price_min",
            json!(["0.05", "4.99"]),
            json!(["0.04", "100.01"]),
        ),
        (
            CALL,
            "price_max",
            json!(["2.51", "100"]),
            json!(["0.04", "100.01"]),
        ),
        (
            CALL,
            "delta_min",
            json!(["0.05", "0.69"]),
            json!(["0.04", "0.96"]),
        ),
        (
            CALL,
            "delta_max",
            json!(["0.11", "0.95"]),
            json!(["0.04", "0.96"]),
        ),
        (BOTH, "vog.min_bars", json!([50, 2500]), json!([49, 2501])),
        (
            BOTH,
            "vog.max_last_bar_age_min",
            json!([1, 60]),
            json!([0, 61]),
        ),
        (BOTH, "vog.fresh_bars", json!([0, 50]), json!([-1, 51])),
        (
            BOTH,
            "vog.no_go_cooldown_s",
            json!([30, 3600]),
            json!([29, 3601]),
        ),
        (
            BOTH,
            "target_delta",
            json!(["0.05", "0.70"]),
            json!(["0.04", "0.71"]),
        ),
        (
            BOTH,
            "entry_discount_pct",
            json!(["0", "0.30"]),
            json!(["-0.01", "0.31"]),
        ),
        (
            BOTH,
            "order_timeout_s",
            json!([30, 1800]),
            json!([29, 1801]),
        ),
        (
            BOTH,
            "target_pct",
            json!(["0.01", "5.00"]),
            json!(["0", "5.01"]),
        ),
        (
            BOTH,
            "target_pct_by_instrument.SPX",
            json!(["0.01", "5"]),
            json!(["0", "5.01"]),
        ),
        (
            BOTH,
            "target_pct_by_vix.15_to_20",
            json!(["0.01", "5"]),
            json!(["0", "5.01"]),
        ),
        (
            BOTH,
            "per_trade_risk_pct",
            json!(["0.1", "1", null]),
            json!(["0.09", "1.01"]),
        ),
        (BOTH, "cooldown_minutes", json!([0, 240]), json!([-1, 241])),
        (BOTH, "max_concurrent", json!([1, 10]), json!([0, 11])),
    ] {
        let body = bench.body(id);
        for value in inside.as_array().unwrap() {
            let read = bench.read(id, &with(&body, field, value.clone()));
            assert!(read.is_ok(), "{field} {value}: {read:?}");
        }
        for value in outside.as_array().unwrap() {
            let refused = bench.refused(id, &with(&body, field, value.clone()));
            assert_eq!(refused[1]["problems"][0]["field"], field, "{value}");
            assert_eq!(refused[1]["problems"].as_array().unwrap().len(), 1);
        }
    }
    let body = with(&bench.body(CALL), "cooldown_seconds", json!(9));
    let words = "9 is outside the bounds 10 to 3600";
    let refused = problem(CALL, "cooldown_seconds", words);
    assert_eq!(bench.refused(CALL, &body), refused);
    let body = with(&bench.body(BOTH), "per_trade_risk_pct", json!("1.01"));
    let words = "It has to be between 0.10 and 1.00 percent, or empty";
    let refused = problem(BOTH, "per_trade_risk_pct", words);
    assert_eq!(bench.refused(BOTH, &body), refused);
}

/// A share of one is stored, and the page shows it in percent. So does the problem.
#[test]
fn a_problem_names_percent_as_the_page_shows_it() {
    let bench = Bench::new();
    for (id, field, value, words) in [
        (
            BOTH,
            "target_delta",
            "0.71",
            "71 % is outside the bounds 5 % to 70 %",
        ),
        (
            BOTH,
            "entry_discount_pct",
            "0.305",
            "30.5 % is outside the bounds 0 % to 30 %",
        ),
        (
            BOTH,
            "target_pct",
            "10",
            "1000 % is outside the bounds 1 % to 500 %",
        ),
        (
            CALL,
            "delta_max",
            "0.96",
            "96 % is outside the bounds 5 % to 95 %",
        ),
        (
            CALL,
            "price_max",
            "100.01",
            "100.01 is outside the bounds 0.05 to 100.00",
        ),
    ] {
        let body = with(&bench.body(id), field, json!(value));
        assert_eq!(bench.refused(id, &body), problem(id, field, words));
    }
    // The words of the page say the same of every such setting.
    let words = include_str!("../../../../../content/config/words.json");
    let words: Value = serde_json::from_str(words).unwrap();
    let shares = MANIFEST.iter().filter(|entry| {
        let field = entry.of_all_definitions();
        field.is_some_and(|field| matches!(field.default, SettingValue::Pct(_)))
    });
    let shares: Vec<_> = shares.map(|entry| entry.id).collect();
    assert_eq!(shares.len(), 4, "{shares:?}");
    for id in shares {
        let shown = &words["fields"][id];
        assert_eq!(
            (&shown["factor"], &shown["unit"]),
            (&json!("100"), &json!("%"))
        );
    }
}

/// One wrong letter in the name of a setting must not take its bounds away.
#[test]
fn a_number_without_a_setting_has_no_bounds_and_is_not_good() {
    let known = inside("lane.{lane}.max_concurrent", &SettingValue::Int(1));
    assert_eq!(known, Ok(()));
    let unknown = inside("lane.{lane}.max_concurent", &SettingValue::Int(1));
    let words = "This version of the app has no such setting";
    assert_eq!(unknown, Err(words.to_owned()));
    // A setting that is not one of a scanner or a strategy is none here.
    inside("studio.max_group_depth", &SettingValue::Int(1)).unwrap_err();
}

/// 05 §5: "Each one is named with its reason."
#[test]
fn everything_that_is_wrong_is_named_at_once() {
    let mut bench = Bench::new();
    bench.add("sc_draft", DefinitionState::Draft, &bench.body(CALL));
    let mut body = bench.body(CALL);
    for (field, value) in [
        ("instrument", Value::Null),
        ("direction", Value::Null),
        ("cooldown_seconds", json!(9)),
        ("condition", Value::Null),
        ("price_min", Value::Null),
        ("price_max", json!("0.01")),
        ("delta_min", json!("0.99")),
        ("delta_max", Value::Null),
    ] {
        body[field] = value;
    }
    let expected = [
        ("instrument", NOT_GIVEN),
        ("direction", NOT_GIVEN),
        ("cooldown_seconds", "9 is outside the bounds 10 to 3600"),
        ("condition", NOT_GIVEN),
        ("price_min", NOT_GIVEN),
        ("price_max", "0.01 is outside the bounds 0.05 to 100.00"),
        ("delta_min", "99 % is outside the bounds 5 % to 95 %"),
        ("delta_max", NOT_GIVEN),
    ];
    assert_eq!(bench.refused(CALL, &body), all_of(CALL, &expected));
    let mut turned = bench.body(CALL);
    turned["price_min"] = json!("5.01");
    turned["delta_min"] = json!("0.71");
    let expected = [
        (
            "price_min",
            "The lowest premium has to be above zero and below the highest",
        ),
        (
            "delta_min",
            "The lowest delta has to be above zero and below the highest",
        ),
    ];
    assert_eq!(bench.refused(CALL, &turned), all_of(CALL, &expected));

    let mut body = bench.body(BOTH);
    for (field, value) in [
        ("scanner_ids", json!(["sc_nobody", CALL, "sc_draft"])),
        ("trade_windows", json!(["9-10", "09:35-15:30"])),
        ("time_zone", Value::Null),
        ("target_delta", json!("0.71")),
        ("strike_from_signal", Value::Null),
        ("shield", Value::Null),
        ("target_pct", json!("6")),
        ("target_pct_by_instrument", json!({"SPX": "7"})),
        ("target_pct_by_vix", json!({"at_30": "8"})),
        ("wealth_plan", Value::Null),
        ("per_trade_risk_pct", json!("2")),
        ("cooldown_minutes", json!(1000)),
        ("max_concurrent", json!(0)),
        ("entry_price_basis", Value::Null),
        ("entry_discount_pct", Value::Null),
        ("order_timeout_s", json!(1)),
        ("hold_to_cash_settlement", Value::Null),
        ("only_if", json!({"call": null, "put": null})),
        ("confirm", Value::Null),
    ] {
        body[field] = value;
    }
    body["vog"] = json!({"min_bars": 1, "fresh_bars": 99});
    let target = "1 % to 500 %";
    let targets = [6, 7, 8].map(|it| format!("{it}00 % is outside the bounds {target}"));
    let expected = [
        (
            "scanner_ids[0]",
            "There is no scanner sc_nobody. Choose another one",
        ),
        (
            "scanner_ids[2]",
            "The scanner The one sc_draft is a draft. Apply it first",
        ),
        (
            "trade_windows[0]",
            "\"9-10\" is not a window. Write it as 09:35-15:30, or as open+5m-close-30m",
        ),
        (
            "time_zone",
            "A window with times of day needs its time zone",
        ),
        ("only_if.call", NOT_GIVEN),
        ("only_if.put", NOT_GIVEN),
        ("confirm", NOT_GIVEN),
        ("vog.bypass", NOT_GIVEN),
        ("vog.min_bars", "1 is outside the bounds 50 to 2500"),
        ("vog.max_last_bar_age_min", NOT_GIVEN),
        ("vog.fresh_bars", "99 is outside the bounds 0 to 50"),
        ("vog.no_go_cooldown_s", NOT_GIVEN),
        ("strike_from_signal", NOT_GIVEN),
        ("target_delta", "71 % is outside the bounds 5 % to 70 %"),
        ("entry_price_basis", NOT_GIVEN),
        ("entry_discount_pct", NOT_GIVEN),
        ("order_timeout_s", "1 is outside the bounds 30 to 1800"),
        ("shield", NOT_GIVEN),
        ("target_pct", &targets[0]),
        ("target_pct_by_instrument.SPX", &targets[1]),
        (
            "target_pct_by_vix.at_30",
            "There is no such range of the VIX",
        ),
        ("target_pct_by_vix.at_30", &targets[2]),
        ("cooldown_minutes", "1000 is outside the bounds 0 to 240"),
        ("max_concurrent", "0 is outside the bounds 1 to 10"),
        ("wealth_plan", NOT_GIVEN),
        (
            "per_trade_risk_pct",
            "It has to be between 0.10 and 1.00 percent, or empty",
        ),
        ("hold_to_cash_settlement", NOT_GIVEN),
    ];
    assert_eq!(bench.refused(BOTH, &body), all_of(BOTH, &expected));
    // What has a code of its own says more than a line of the list, and comes first and alone.
    let elsewhere = with(&body, "target_pct_by_instrument.IWM", json!("7"));
    assert_eq!(bench.refused(BOTH, &elsewhere), no_such_instrument("IWM"));
    // Of two such ones it is the one that is asked first.
    let twice = with(&elsewhere, "instrument", json!("DIA"));
    assert_eq!(bench.refused(BOTH, &twice), no_such_instrument("DIA"));
}

/// What depends on a value that is wrong is not asked before that one is right, and nothing says
/// meanwhile that it is good.
#[test]
fn after_everything_was_corrected_only_what_depended_on_it_is_named() {
    let bench = Bench::new();
    let mut body = bench.body(BOTH);
    for (field, value) in [
        ("instrument", Value::Null),
        ("scanner_ids", json!(["sc_nobody"])),
        ("direction", Value::Null),
        ("target_pct", Value::Null),
        ("target_pct_by_instrument", json!({"SPX": "0"})),
        ("hold_to_cash_settlement", json!(true)),
        ("only_if", json!({"call": null, "put": null})),
    ] {
        body[field] = value;
    }
    let expected = [
        (
            "scanner_ids[0]",
            "There is no scanner sc_nobody. Choose another one",
        ),
        ("direction", NOT_GIVEN),
        (
            "target_pct_by_instrument.SPX",
            "0 % is outside the bounds 1 % to 500 %",
        ),
    ];
    assert_eq!(bench.refused(BOTH, &body), all_of(BOTH, &expected));
    body["scanner_ids"] = json!([SPY_PUT]);
    body["direction"] = json!("PUT");
    body["target_pct_by_instrument"] = json!({"SPX": "0.25"});
    let expected = [
        ("only_if.put", NOT_GIVEN),
        (
            "target_pct",
            "There is no profit target that holds at every value of the VIX. Set one",
        ),
        (
            "hold_to_cash_settlement",
            "Options on SPY are settled in shares and not in cash, so they cannot be held until \
             then. Turn this off",
        ),
    ];
    assert_eq!(bench.refused(BOTH, &body), all_of(BOTH, &expected));
    body["only_if"]["put"] = json!({"preset": "OFF", "condition": null});
    body["target_pct"] = json!("0.25");
    body["hold_to_cash_settlement"] = json!(false);
    assert_eq!(bench.strategies(&body).len(), 1);

    let mut scanner = bench.body(SPY_CALL);
    scanner["direction"] = Value::Null;
    scanner["price_min"] = json!("2.50");
    let missing = ["direction", "price_max", "delta_min", "delta_max"];
    let expected = missing.map(|field| (field, NOT_GIVEN));
    assert_eq!(bench.refused(CALL, &scanner), all_of(CALL, &expected));
    for (field, value) in [
        ("direction", "CALL"),
        ("price_max", "5.00"),
        ("delta_min", "0.10"),
        ("delta_max", "0.70"),
    ] {
        scanner[field] = json!(value);
    }
    let words = "No condition looks at the option strike, so a premium and a delta have no effect. \
                 Take them out";
    let refused = bench.refused(CALL, &scanner);
    assert_eq!(refused, problem(CALL, "price_min", words));
}

#[test]
fn t_stu_004_a_scanner_that_cannot_run_is_refused_with_its_place() {
    let bench = Bench::new();
    let body = bench.body(CALL);
    let of_strikes = &body["condition"]["members"][0];
    let on = |look_at: &str, time_frame: &str, rule_type: &str| json!({"type": rule_type, "look_at": look_at, "time_frame": time_frame, "relation": "above"});
    let group = |members: Value| json!({"group": "ALL", "members": members});
    let first = "condition.members[0]";
    let words = |field: &str, words: &str| problem(CALL, field, words);
    let mut no_filter = body.clone();
    for field in ["price_min", "price_max", "delta_min", "delta_max"] {
        no_filter[field] = Value::Null;
    }
    // A filter is whole or not there: with one end alone the others are asked for.
    let ends = ["price_min", "price_max", "delta_min", "delta_max"];
    for given in ends {
        let one_end = with(&no_filter, given, body[given].clone());
        let missing = ends.into_iter().filter(|end| *end != given);
        let missing: Vec<_> = missing.map(|end| (end, NOT_GIVEN)).collect();
        assert_eq!(bench.refused(CALL, &one_end), all_of(CALL, &missing));
    }
    for (body, refused) in [
        (
            with(&body, "instrument", json!("IWM")),
            no_such_instrument("IWM"),
        ),
        // The VIX is for analysis: it can be looked at, and nothing on it is traded.
        (
            with(&body, "instrument", json!("VIX")),
            no_such_instrument("VIX"),
        ),
        (
            with(
                &body,
                "condition",
                group(json!([on("IWM", "2m", "vwap_relation")])),
            ),
            no_such_instrument("IWM"),
        ),
        (
            with(
                &body,
                "condition",
                group(json!([on("SPY", "2m", "sr_zone")])),
            ),
            json!(["RULE_UNSUPPORTED", {"path": first, "rule_type": "sr_zone"}]),
        ),
        // An index has no volume.
        (
            with(
                &body,
                "condition",
                group(json!([on("SPX", "2m", "vwap_relation")])),
            ),
            words(first, "This condition cannot look at SPX"),
        ),
        (
            with(&body, "condition", group(json!([group(json!([]))]))),
            words(
                first,
                "This group has no condition in it. Add one, or take the group out",
            ),
        ),
        (
            with(
                &no_filter,
                "condition",
                group(json!([on("SPY", "1d", "vwap_relation")])),
            ),
            words(
                "condition",
                "Every condition reads the daily chart. Its bar is complete only when the \
                 session is over, so no trade could follow. Add a condition with a shorter time \
                 frame",
            ),
        ),
        (
            no_filter.clone(),
            words(
                "price_min",
                "A condition looks at the option strike, so the premium and the delta of the \
                 strikes are needed",
            ),
        ),
        (
            with(
                &body,
                "condition",
                group(json!([on("SPY", "2m", "vwap_relation")])),
            ),
            words(
                "price_min",
                "No condition looks at the option strike, so a premium and a delta have no \
                 effect. Take them out",
            ),
        ),
        (
            with(&body, "price_min", json!("5.00")),
            words(
                "price_min",
                "The lowest premium has to be above zero and below the highest",
            ),
        ),
    ] {
        assert_eq!(bench.refused(CALL, &body), refused);
    }
    // The daily chart is fine beside a shorter one.
    let daily = on("SPY", "1d", "vwap_relation");
    let both = with(&body, "condition", group(json!([of_strikes, daily])));
    bench.read(CALL, &both).unwrap();
    let mut fast = body.clone();
    fast["condition"]["members"][0]["fast"] = json!(0);
    let refused = bench.refused(CALL, &fast);
    assert_eq!(refused[0], "RULE_PARAMETER_INVALID");
    assert_eq!(refused[1]["path"], format!("{first}.fast"));
}

/// T-STU-005 with the settings themselves: the check asks for them each time.
#[test]
fn t_stu_005_the_limits_of_a_tree_are_the_settings_in_force() {
    let bench = Bench::new();
    let mut deep = bench.body(CALL);
    let inner = json!({"group": "ANY", "members": deep["condition"]["members"]});
    let members = deep["condition"]["members"].as_array_mut().unwrap();
    members.push(inner);
    bench.read(CALL, &deep).unwrap();
    // A gate has the same limits.
    let mut gate = bench.body(BOTH);
    let vwap = json!({
        "type": "vwap_relation", "look_at": "SPY", "time_frame": "2m", "relation": "above"
    });
    let tree = json!({"group": "ALL", "members": [vwap, {"group": "ANY", "members": [vwap]}]});
    gate["only_if"]["put"] = json!({"preset": "CUSTOM", "condition": tree});
    bench.read(BOTH, &gate).unwrap();

    for (setting, words) in [
        (
            "studio.max_group_depth",
            "Groups can stand inside each other 1 deep at most",
        ),
        (
            "studio.max_conditions_per_scanner",
            "There are 2 conditions, and 1 are allowed",
        ),
    ] {
        let bench = Bench::new();
        bench.in_force.set(setting, SettingValue::Int(1));
        let refused = bench.refused(CALL, &deep);
        assert_eq!(refused[1]["problems"][0]["problem"], words);
        bench.in_force.set(setting, SettingValue::Int(1));
        // `STANDARD` of the entry check has more conditions than one.
        let gate = with(
            &gate,
            "confirm",
            json!({"preset": "OFF", "condition": null}),
        );
        let refused = bench.refused(BOTH, &gate);
        assert_eq!(refused[1]["problems"][0]["problem"], words);
        let field = refused[1]["problems"][0]["field"].as_str().unwrap();
        assert!(field.starts_with("only_if.put.condition"), "{field}");
    }
}

#[test]
fn a_strategy_that_cannot_run_is_refused_with_its_place() {
    let mut bench = Bench::new();
    let scanner = bench.body(CALL);
    bench.add("sc_draft", DefinitionState::Draft, &scanner);
    bench.add("sc_paused", Paused, &scanner);
    for id in ["sc_gone", "sc_gone_too"] {
        bench.add(id, Archived, &scanner);
    }
    let body = bench.body(BOTH);
    let words = |field: &str, words: &str| problem(BOTH, field, words);
    let gone = |ids: &[&str]| {
        let them = ids
            .iter()
            .map(|id| json!({"id": id, "name": format!("The one {id}")}));
        json!(["DEFINITION_ARCHIVED", {"archived": them.collect::<Value>()}])
    };
    let off = json!({"preset": "OFF", "condition": null});
    let custom = |look_at: &str| {
        let own = json!({"type": "moxy_accel", "look_at": look_at, "time_frame": "2m",
            "state": "up"});
        let tree = json!({"group": "ALL", "members": [own]});
        json!({"preset": "CUSTOM", "condition": tree})
    };
    let mut one_side = with(&body, "direction", json!("CALL"));
    one_side["scanner_ids"] = json!([CALL]);
    let other_side = with(&one_side, "only_if.put", custom("SPY"));
    let off_and_more = json!({"preset": "OFF", "condition": custom("SPY")["condition"]});
    let off_and_more = with(&one_side, "only_if.put", off_and_more);
    let spy = with(&body, "instrument", json!("SPY"));
    let mut spy_held = with(&spy, "hold_to_cash_settlement", json!(true));
    spy_held["scanner_ids"] = json!([SPY_CALL]);
    let not_its_kind = "There is no scanner spx_oss_2m. Choose another one";
    bench.add(BOTH, Active, &body);
    for (body, refused) in [
        (
            with(&body, "scanner_ids", json!([CALL, "sc_draft"])),
            words(
                "scanner_ids[1]",
                "The scanner The one sc_draft is a draft. Apply it first",
            ),
        ),
        (
            with(&body, "scanner_ids", json!(["sc_nobody", CALL])),
            words(
                "scanner_ids[0]",
                "There is no scanner sc_nobody. Choose another one",
            ),
        ),
        (
            with(&body, "scanner_ids", json!([BOTH])),
            words("scanner_ids[0]", not_its_kind),
        ),
        // Every one that is archived is named, before anything else about the list.
        (
            with(
                &body,
                "scanner_ids",
                json!(["sc_draft", "sc_gone", CALL, "sc_gone_too"]),
            ),
            gone(&["sc_gone", "sc_gone_too"]),
        ),
        (
            with(&body, "instrument", json!("VIX")),
            no_such_instrument("VIX"),
        ),
        (
            with(&spy, "scanner_ids", json!([CALL, SPY_CALL])),
            words(
                "scanner_ids[0]",
                "The strategy trades SPY, and the scanner The one spx_oss_call_2m looks for \
                 trades on another instrument. Choose another scanner, or change the instrument",
            ),
        ),
        (
            spy_held,
            words(
                "hold_to_cash_settlement",
                "Options on SPY are settled in shares and not in cash, so they cannot be held \
                 until then. Turn this off",
            ),
        ),
        (
            other_side,
            words(
                "only_if.put",
                "The strategy does not trade this side, so the check would have no effect. Turn \
                 it OFF",
            ),
        ),
        (
            off_and_more,
            words(
                "only_if.put.preset",
                "It is OFF and has conditions. Take them out, or choose CUSTOM",
            ),
        ),
        (
            with(&body, "trade_windows", json!([])),
            words("trade_windows", "There is no trade window. Add one"),
        ),
        (
            with(&body, "time_zone", Value::Null),
            words(
                "time_zone",
                "A window with times of day needs its time zone",
            ),
        ),
        (
            with(&body, "target_pct_by_vix.at_30", json!("0.5")),
            words(
                "target_pct_by_vix.at_30",
                "There is no such range of the VIX",
            ),
        ),
        (
            with(&body, "target_pct_by_instrument.IWM", json!("0.5")),
            no_such_instrument("IWM"),
        ),
        // "Only if" looks at instruments, and the check before the entry at the option.
        (
            with(&body, "only_if.call", custom("OPTION_STRIKE")),
            words(
                "only_if.call.condition.members[0]",
                "This condition cannot look at the option strike",
            ),
        ),
        (
            with(&body, "confirm", custom("SPY")),
            words(
                "confirm.condition.members[0]",
                "This condition cannot look at SPY",
            ),
        ),
        (
            with(&body, "confirm.preset", json!("STRICT")),
            words(
                "confirm.preset",
                "The conditions are not those of STRICT. Choose CUSTOM",
            ),
        ),
        (
            with(&body, "only_if.put.preset", json!("CUSTOM")),
            words(
                "only_if.put.preset",
                "There is no condition. Add one, or turn it OFF",
            ),
        ),
    ] {
        assert_eq!(bench.refused(BOTH, &body), refused);
    }

    // A paused scanner can be named, and a zone is not needed for windows of the session.
    let paused = with(&body, "scanner_ids", json!(["sc_paused"]));
    bench.read(BOTH, &paused).unwrap();
    let mut of_the_session = with(&body, "time_zone", Value::Null);
    of_the_session["trade_windows"] = json!(["open+5m-close-30m"]);
    bench.read(BOTH, &of_the_session).unwrap();
    // The check of the side that is not traded can be OFF, or not be there.
    for put in [off.clone(), Value::Null] {
        one_side["only_if"]["put"] = put;
        let read = bench.strategies(&one_side);
        assert_eq!(read[0].direction, Some(Right::Call));
    }
    let other_side = with(&one_side, "direction", json!("PUT"));
    let other_side = with(&other_side, "only_if", json!({"call": null, "put": off}));
    let read = bench.strategies(&other_side);
    assert_eq!(read[0].direction, Some(Right::Put));
}

/// REQ-STU-005: only the id counts, and only what is in force.
#[test]
fn a_scanner_is_found_by_its_id_and_read_as_it_runs() {
    let mut bench = Bench::new();
    let last = bench.definitions.get(CALL).unwrap().applied().unwrap();
    // An edit of the scanner that waits for its apply.
    let draft = saved(CALL, Some(last), &bench.body(SPY_CALL));
    let draft = Event::DefinitionDraftSaved(DefinitionDraftSaved(draft));
    bench.definitions.learn(TsNs(0), &draft).unwrap();
    let mut body = bench.body(BOTH);
    let read = bench.strategies(&body);
    assert_eq!(read[0].instrument, UnderlyingId::Spx);
    body["instrument"] = Value::Null;
    let read = bench.strategies(&body);
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].instrument, UnderlyingId::Spx);

    let name = format!("The one {CALL}");
    assert_eq!(bench.definitions.get(CALL).unwrap().name, name);
    let body = with(&body, "scanner_ids", json!([name]));
    let words = format!("There is no scanner {name}. Choose another one");
    let refused = problem(BOTH, "scanner_ids[0]", &words);
    assert_eq!(bench.refused(BOTH, &body), refused);
}

/// 12 §3: the presets of the puts are not those of the calls.
#[test]
fn only_if_is_compared_with_the_preset_of_its_own_side() {
    let bench = Bench::new();
    let presets = &bench.rules.presets.only_if;
    let sent = |tree: &Group| crate::definitions::templates::as_sent(tree);
    let [call, put] = [&presets.call.standard, &presets.put.standard].map(sent);
    let with_gates = |call: &ConditionGroup, put: &ConditionGroup| {
        let gate = |tree| json!({"preset": "STANDARD", "condition": tree});
        let gates = json!({"call": gate(call), "put": gate(put)});
        with(&bench.body(BOTH), "only_if", gates)
    };
    assert_eq!(bench.strategies(&with_gates(&call, &put)).len(), 1);
    let words = "The conditions are not those of STANDARD. Choose CUSTOM";
    let expected = ["only_if.call.preset", "only_if.put.preset"].map(|field| (field, words));
    let turned = bench.refused(BOTH, &with_gates(&put, &call));
    assert_eq!(turned, all_of(BOTH, &expected));
}

/// A target for each range of the VIX is none for the time in which its value is not known.
#[test]
fn a_missing_target_is_never_taken_from_the_ranges_of_the_vix() {
    let bench = Bench::new();
    let mut body = with(&bench.body(BOTH), "target_pct", Value::Null);
    body["target_pct_by_vix"] =
        json!({"under_15": "0.2", "15_to_20": "0.2", "20_to_25": "0.2", "from_25": "0.2"});
    let words = "There is no profit target that holds at every value of the VIX. Set one";
    assert_eq!(
        bench.refused(BOTH, &body),
        problem(BOTH, "target_pct", words)
    );
    // One for its instrument is enough.
    body["target_pct_by_instrument"] = json!({"SPX": "0.2"});
    assert_eq!(bench.strategies(&body).len(), 1);
    // For each of them.
    body["instrument"] = Value::Null;
    body["scanner_ids"] = json!([CALL, SPY_CALL]);
    assert_eq!(
        bench.refused(BOTH, &body),
        problem(BOTH, "target_pct", words)
    );
}

#[test]
fn every_instrument_has_to_settle_in_cash_for_what_is_held_until_then() {
    let bench = Bench::new();
    let mut body = with(&bench.body(BOTH), "hold_to_cash_settlement", json!(true));
    assert_eq!(bench.strategies(&body).len(), 1);
    body["instrument"] = Value::Null;
    for scanners in [[CALL, SPY_CALL], [SPY_CALL, CALL]] {
        body["scanner_ids"] = json!(scanners);
        let refused = bench.refused(BOTH, &body);
        assert_eq!(
            refused[1]["problems"][0]["field"],
            "hold_to_cash_settlement"
        );
    }
}

/// A later limit, and a condition that this build does not have, stop nothing that runs: one that
/// cannot be judged gives SKIP (12 §6). Every other value is asked again.
#[test]
fn what_was_applied_before_is_asked_for_its_values_and_not_for_its_conditions() {
    let bench = Bench::new();
    let body = bench.body(CALL);
    let zone = json!({"type": "sr_zone", "look_at": "OPTION_STRIKE", "time_frame": "2m"});
    let unknown = with(
        &body,
        "condition",
        json!({"group": "ALL", "members": [zone]}),
    );
    let gate = json!({"preset": "CUSTOM", "condition": unknown["condition"]});
    let of_a_strategy = with(&bench.body(BOTH), "only_if.put", gate);
    for (id, own) in [(CALL, &unknown), (BOTH, &of_a_strategy)] {
        assert_eq!(bench.refused(id, own)[0], "RULE_UNSUPPORTED");
        bench.read_with(id, own, None).unwrap();
        // What is to run again is asked by the catalogue of this build.
        let refused = bench.read_with(id, own, Some(NO_LIMITS)).unwrap_err();
        assert_eq!(refused.code, ReasonCode::RuleUnsupported);
    }
    let few = "studio.max_conditions_per_scanner";
    bench.in_force.set(few, SettingValue::Int(1));
    let own = bench.body(BOTH);
    assert_eq!(bench.refused(BOTH, &own)[0], "CONFIG_VALIDATION_FAILED");
    for limits in [None, Some(NO_LIMITS)] {
        bench.read_with(BOTH, &own, limits).unwrap();
    }

    let own = with(&body, "cooldown_seconds", json!(0));
    let refused = bench.read_with(CALL, &own, None).unwrap_err();
    assert_eq!(refused.code, ReasonCode::ConfigValidationFailed);
}

/// What `work` logs on this thread.
pub fn logged(work: impl FnOnce()) -> String {
    // While a process has one log only, the library asks the thread that comes first to a line
    // whether anybody wants it, and the threads of the other tests have none.
    static ANOTHER: LazyLock<Dispatch> = LazyLock::new(|| Dispatch::new(NoSubscriber::new()));
    LazyLock::force(&ANOTHER);
    let (process, thread) = (std::process::id(), std::thread::current().id());
    let name = format!("intellect-definitions-{process}-{thread:?}-log");
    let path = std::env::temp_dir().join(name);
    let log = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(File::create(&path).unwrap())
        .set_default();
    work();
    drop(log);
    let logged = fs::read_to_string(&path).unwrap();
    fs::remove_file(path).unwrap();
    logged
}

/// A stored text that is no body of this build runs as nothing else. The owner reads a plain
/// sentence, and the log has the words of the reader.
#[test]
fn a_body_that_cannot_be_read_is_refused_whole() {
    let bench = Bench::new();
    let mut unknown = saved(CALL, None, &bench.body(CALL));
    unknown.body = unknown.body.replace("cooldown_seconds", "cooldown");
    let mut refused = None;
    let log = logged(|| refused = body_of(&unknown).err());
    let refused = refused.unwrap();
    let words = "This version was written by another version of the app";
    assert_eq!(
        json!([refused.code.to_string(), refused.evidence]),
        problem(CALL, "body", words)
    );
    let line = format!("version 1 of {CALL} cannot be read: unknown field `cooldown`");
    assert!(log.contains(&line), "{log}");
    let mut other = saved(CALL, None, &bench.body(CALL));
    other.body = bench.body(BOTH).to_string();
    let refused = body_of(&other).unwrap_err();
    let words = "It is a scanner in one place and a strategy in the other";
    assert_eq!(
        json!([refused.code.to_string(), refused.evidence]),
        problem(CALL, "body", words)
    );
}

/// A version is stored for good, so a build that cannot read one of these takes a scanner or a
/// strategy out of an install. A later build may write more fields; it still gives back all of
/// these.
#[test]
fn every_build_reads_the_bodies_that_were_ever_stored() {
    let golden = include_str!("../../../../../testdata/golden/definitions.json");
    let golden: Value = serde_json::from_str(golden).unwrap();
    let bench = Bench::new();
    let mut kinds = Vec::new();
    for vector in golden["vectors"].as_array().unwrap() {
        let (id, stored) = (vector["id"].as_str().unwrap(), &vector["body"]);
        let body = body_of(&saved(id, None, stored)).unwrap();
        let written = serde_json::to_value(body).unwrap();
        for (field, value) in stored.as_object().unwrap() {
            assert_eq!(&written[field], value, "{field} of {id}");
        }
        bench.read(id, stored).unwrap();
        kinds.push(stored["kind"].as_str().unwrap());
    }
    assert_eq!(kinds, ["SCANNER", "STRATEGY"]);
}

/// Every value has its own place: two that were read from each other's field would show here.
#[test]
fn a_strategy_runs_with_the_values_of_its_body_and_the_receipt_names_them() {
    let mut bench = Bench::new();
    bench.add("sc_paused", Paused, &bench.body(SPY_PUT));
    let mut body = bench.body(BOTH);
    let off = body["only_if"]["call"].clone();
    let own = json!({"type": "moxy_accel", "look_at": "SPY", "time_frame": "2m", "state": "up"});
    let tree = json!({"group": "ALL", "members": [own]});
    let own_gate = json!({"preset": "CUSTOM", "condition": tree});
    let compiled = |own: &Value| {
        let own = gate(&serde_json::from_value(own.clone()).unwrap()).unwrap();
        GateRules::compile(&bench.rules.catalogue, &own).unwrap()
    };
    for (field, value) in [
        ("only_if.put", own_gate.clone()),
        ("instrument", Value::Null),
        ("scanner_ids", json!([CALL, SPY_PUT, PUT, "sc_paused"])),
        ("target_delta", json!("0.31")),
        ("strike_from_signal", json!(false)),
        ("shield", json!("RAPID")),
        ("target_pct", json!("0.26")),
        ("target_pct_by_instrument", json!({"SPY": "0.27"})),
        (
            "target_pct_by_vix",
            json!({"from_25": "0.28", "under_15": "0.29"}),
        ),
        ("wealth_plan", json!("WM2310K")),
        ("per_trade_risk_pct", json!("0.7")),
        ("trade_windows", json!(["09:45-11:00", "13:00-15:00"])),
        ("time_zone", json!("America/Chicago")),
        ("cooldown_minutes", json!(16)),
        ("max_concurrent", json!(2)),
        ("vog.bypass", json!(true)),
        ("vog.min_bars", json!(201)),
        ("vog.max_last_bar_age_min", json!(11)),
        ("vog.fresh_bars", json!(9)),
        ("vog.no_go_cooldown_s", json!(301)),
        ("entry_price_basis", json!("MID")),
        ("entry_discount_pct", json!("0.02")),
        ("order_timeout_s", json!(302)),
    ] {
        body = with(&body, field, value);
    }
    let read = bench.strategies(&body);
    let pct = |text: &str| text.parse::<Pct>().unwrap();
    // One for each instrument, in the order in which the scanners name them.
    let on: Vec<_> = read.iter().map(|it| it.instrument).collect();
    assert_eq!(on, [UnderlyingId::Spx, UnderlyingId::Spy]);
    let buckets = [Some(pct("0.29")), None, None, Some(pct("0.28"))];
    let of_spy = Some(pct("0.27"));
    for (strategy, own) in read.iter().zip([None, of_spy]) {
        assert_eq!(strategy.strategy.id.to_string(), BOTH);
        assert_eq!(strategy.strategy.version.get(), 1);
        let scanners = strategy.scanners.iter().map(ScannerId::to_string);
        let named = [CALL, SPY_PUT, PUT, "sc_paused"];
        assert_eq!(scanners.collect::<Vec<_>>(), named);
        assert_eq!(strategy.direction, None);
        assert_eq!(strategy.cooldown_minutes, 16);
        let strike = StrikeRules {
            from_signal: false,
            target_delta: pct("0.31"),
        };
        assert_eq!(strategy.strike, strike);
        let entry = EntryRules {
            basis: intellect_core::signal_types::EntryBasis::Mid,
            discount: pct("0.02"),
            timeout_s: 302,
        };
        assert_eq!(strategy.entry, entry);
        let confirm = &strategy.confirm;
        let bars = (
            confirm.min_bars,
            confirm.max_last_bar_age_min,
            confirm.fresh_bars,
        );
        assert_eq!(bars, (201, 11, 9));
        assert_eq!((confirm.bypass, confirm.no_go_cooldown_s), (true, 301));
        assert_eq!(confirm.gate, compiled(&body["confirm"]));
        assert_eq!(strategy.only_if.call, compiled(&off));
        assert_eq!(strategy.only_if.put, compiled(&own_gate));
        let lane = Some(pct("0.26"));
        let exit = ExitRules {
            shield: intellect_core::enums::Shield::Rapid,
            targets: Targets::new(buckets, own, lane, None).unwrap(),
        };
        assert_eq!(strategy.exit, exit);
        let windows = ["09:45-11:00", "13:00-15:00"].map(str::to_owned);
        let windows = TradeWindows::read(&windows, Some("America/Chicago"), clock_time);
        let windows = windows.unwrap();
        assert_eq!(format!("{:?}", strategy.windows), format!("{windows:?}"));
    }

    let receipt = &read[0].receipt;
    assert_eq!(receipt.config, bench.in_force.now().version());
    let shown = receipt.resolved.iter().map(|(id, resolved)| {
        assert_eq!(&resolved.source, id);
        let field = id.strip_prefix("lane.spx_oss_2m.").unwrap();
        (field.to_owned(), json!(resolved.value))
    });
    let expected = json!({
        "direction": "BOTH",
        "trade_windows": ["09:45-11:00", "13:00-15:00"],
        "time_zone": "America/Chicago",
        "vog.bypass": true,
        "vog.min_bars": 201,
        "vog.max_last_bar_age_min": 11,
        "vog.fresh_bars": 9,
        "vog.no_go_cooldown_s": 301,
        "strike_from_signal": false,
        "target_delta": "0.31",
        "entry_price_basis": "MID",
        "entry_discount_pct": "0.02",
        "order_timeout_s": 302,
        "shield": "RAPID",
        "cooldown_minutes": 16,
        "max_concurrent": 2,
        "wealth_plan": "WM2310K",
        "per_trade_risk_pct": "0.70",
        "hold_to_cash_settlement": false,
    });
    assert_eq!(Value::Object(shown.collect()), expected);
}

#[test]
fn t_stu_010_a_strategy_without_a_scanner_is_whole_and_hears_nothing() {
    let bench = Bench::new();
    let body = with(&bench.body(BOTH), "scanner_ids", json!([]));
    assert!(bench.strategies(&body).is_empty());
}

/// A put scanner that reads the strikes of SPX, and one that reads SPY alone.
#[test]
fn a_scanner_runs_with_the_values_of_its_body() {
    let bench = Bench::new();
    let shown = |id: &str, body: &Value| match bench.read(id, body).unwrap() {
        Ready::Scanner(scanner) => format!("{scanner:?}"),
        Ready::Strategy(_) => panic!("a strategy"),
    };
    let own = |id: &str, filter: Option<StrikeFilter>, about, cooldown: u32| {
        let tree = serde_json::from_value(bench.body(id)["condition"].clone()).unwrap();
        let conditions = bench.rules.catalogue.compile(&group(&tree).unwrap());
        let version = next(None).unwrap();
        let id = id.parse().unwrap();
        let cooldown = NonZeroU32::new(cooldown).unwrap();
        let reference = ScannerRef { id, version };
        let scanner = Scanner::new(reference, about, cooldown, conditions, filter);
        format!("{:?}", scanner.unwrap())
    };
    let body = with(&bench.body(PUT), "cooldown_seconds", json!(61));
    let price = ["2.50", "5.00"].map(|text| text.parse().unwrap());
    let delta = ["0.10", "0.70"].map(|text| text.parse().unwrap());
    let filter = StrikeFilter::new(price, delta).unwrap();
    let spx = (UnderlyingId::Spx, Right::Put);
    assert_eq!(shown(PUT, &body), own(PUT, Some(filter), spx, 61));
    let spy = (UnderlyingId::Spy, Right::Call);
    let body = bench.body(SPY_CALL);
    assert_eq!(shown(SPY_CALL, &body), own(SPY_CALL, None, spy, 60));
}

#[test]
fn what_a_body_points_at_is_named_once_and_in_its_order() {
    let bench = Bench::new();
    let vix = json!({"type": "price_move", "look_at": "VIX", "time_frame": "5m",
        "direction": "down", "points": "1", "bars": 1});
    let mut qqq = vix.clone();
    qqq["look_at"] = json!("QQQ");
    let mut body = bench.body(BOTH);
    let inner = json!({"group": "ANY", "members": [vix, vix]});
    let tree = json!({"group": "ALL", "members": [inner]});
    body["only_if"]["put"] = json!({"preset": "CUSTOM", "condition": tree});
    let targets = |body: Value| {
        let targets = targets_of(&serde_json::from_value(body).unwrap());
        let shown = targets.iter().map(|target| match target {
            DefinitionTarget::Scanner(id) => id.to_string(),
            DefinitionTarget::Instrument(id) => id.to_string(),
            DefinitionTarget::AlertRoute(_) => panic!("{target:?}"),
        });
        shown.collect::<Vec<_>>()
    };
    // A draft may hold what the check refuses.
    body["confirm"] = json!({"preset": "CUSTOM", "condition": {"group": "ALL", "members": [qqq]}});
    assert_eq!(targets(body), [CALL, PUT, "SPX", "VIX", "QQQ"]);
    assert_eq!(targets(bench.body(CALL)), ["SPX"]);
    assert_eq!(targets(bench.body(SPY_PUT)), ["SPY"]);
}
