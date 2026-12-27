//! T-CFG-010: what every earlier build has stored, and scenario 113.

use super::*;
use crate::config_authority::raises::reauth_for;
use intellect_core::num::Px;
use std::collections::BTreeSet;
use std::fs;

const STEP: &str = "instrument.SPX.strike_step";
const RISK: &str = "risk.zone";

/// The settings of a build: the id, the default, the least and the greatest value, as a body
/// writes them.
type Settings = &'static [[&'static str; 4]];

const OF_M0: Settings = &[[KEEP, "14", "3", "90"]];

/// The builds whose data exists. The values are those of that build and never change here.
const BUILDS: [(&str, Settings); 3] = [
    ("m0.sql", OF_M0),
    ("m1-schema-2.sql", OF_M0),
    // Those of `main` on 2026-12-26, which has left no file yet.
    (
        "main",
        &[
            [KEEP, "14", "3", "90"],
            ["ladder.reprices", "3", "0", "10"],
            ["ladder.rung_interval_ms", "1000", "200", "5000"],
            ["ladder.ticks_below_bid", "2", "0", "10"],
            ["market.feed_down_s", "60", "15", "300"],
            ["market.feed_stale_s", "15", "5", "60"],
            ["market.option_bar_sessions", "10", "1", "10"],
            ["md.exec_quote_max_age_ms", "2000", "250", "15000"],
            [
                "md.history.entry_gate_coverage_pct",
                r#""100.00""#,
                r#""90.00""#,
                r#""100.00""#,
            ],
            ["owner.session_hours", "12", "1", "24"],
            // This one and the time of an intent have no upper bound, so a large value stands there.
            ["risk.capital_cap", "null", r#""0.01""#, r#""9000000.00""#],
            ["risk.fat_finger_pct", r#""0.20""#, r#""0.01""#, r#""1.00""#],
            ["risk.intent_ttl_ms", "2000", "1", "9000000"],
            [
                "risk.max_daily_loss_account",
                r#""0.00""#,
                r#""0.00""#,
                r#""1000000.00""#,
            ],
            [
                "risk.max_daily_loss_owner",
                r#""1000.00""#,
                r#""0.00""#,
                r#""1000000.00""#,
            ],
            ["risk.max_open_positions", "5", "1", "100"],
            ["risk.max_orders_per_second", "5", "1", "100"],
            [
                "risk.max_position_cost_pct",
                r#""20.00""#,
                r#""1.00""#,
                r#""100.00""#,
            ],
            ["risk.max_qty_per_contract", "50", "1", "10000"],
            [
                "risk.per_trade_risk_pct",
                r#""1.00""#,
                r#""0.10""#,
                r#""5.00""#,
            ],
            ["risk.size_on_full_premium", "true", "true", "false"],
            [
                "shield.day.extension_loss_enabled",
                "false",
                "false",
                "true",
            ],
            [
                "shield.day.extension_loss_pct",
                r#""0.08""#,
                r#""0.00""#,
                r#""1.00""#,
            ],
            [
                "shield.day.hard_stop_pct",
                r#""0.60""#,
                r#""0.01""#,
                r#""0.99""#,
            ],
            [
                "shield.day.max_hold_action",
                r#""market_sell""#,
                r#""breakeven_plus""#,
                r#""custom_pct""#,
            ],
            [
                "shield.day.max_hold_custom_pct",
                r#""0.00""#,
                r#""-1.00""#,
                r#""1.00""#,
            ],
            ["shield.day.max_hold_minutes", "60", "1", "390"],
            ["shield.day.soft_stop_enabled", "true", "false", "true"],
            [
                "shield.day.soft_stop_modify_pct",
                r#""0.25""#,
                r#""0.00""#,
                r#""1.00""#,
            ],
            [
                "shield.day.soft_stop_pct",
                r#""0.30""#,
                r#""0.00""#,
                r#""1.00""#,
            ],
            ["shield.day.stale_sell_enabled", "true", "false", "true"],
            [
                "shield.day.stale_sell_gap_pct",
                r#""0.20""#,
                r#""0.00""#,
                r#""1.00""#,
            ],
            ["shield.day.time_stop_extension_minutes", "5", "0", "120"],
            ["shield.day.time_stop_minutes", "15", "1", "240"],
            [
                "shield.day.time_stop_negative_trail_pct",
                r#""0.02""#,
                r#""0.00""#,
                r#""1.00""#,
            ],
            [
                "shield.day.time_stop_trail_pct",
                r#""0.05""#,
                r#""0.00""#,
                r#""1.00""#,
            ],
            ["shield.fresh_bid_max_age_s", "15", "1", "60"],
            [
                "shield.rapid.extension_loss_enabled",
                "false",
                "false",
                "true",
            ],
            [
                "shield.rapid.extension_loss_pct",
                r#""0.06""#,
                r#""0.00""#,
                r#""1.00""#,
            ],
            [
                "shield.rapid.hard_stop_pct",
                r#""0.20""#,
                r#""0.01""#,
                r#""0.99""#,
            ],
            [
                "shield.rapid.max_hold_action",
                r#""market_sell""#,
                r#""breakeven_plus""#,
                r#""custom_pct""#,
            ],
            [
                "shield.rapid.max_hold_custom_pct",
                r#""0.00""#,
                r#""-1.00""#,
                r#""1.00""#,
            ],
            ["shield.rapid.max_hold_minutes", "10", "1", "390"],
            ["shield.rapid.soft_stop_enabled", "true", "false", "true"],
            [
                "shield.rapid.soft_stop_modify_pct",
                r#""0.20""#,
                r#""0.00""#,
                r#""1.00""#,
            ],
            [
                "shield.rapid.soft_stop_pct",
                r#""0.25""#,
                r#""0.00""#,
                r#""1.00""#,
            ],
            ["shield.rapid.stale_sell_enabled", "false", "false", "true"],
            [
                "shield.rapid.stale_sell_gap_pct",
                r#""0.20""#,
                r#""0.00""#,
                r#""1.00""#,
            ],
            ["shield.rapid.time_stop_extension_minutes", "2", "0", "120"],
            ["shield.rapid.time_stop_minutes", "6", "1", "240"],
            [
                "shield.rapid.time_stop_negative_trail_pct",
                r#""0.01""#,
                r#""0.00""#,
                r#""1.00""#,
            ],
            [
                "shield.rapid.time_stop_trail_pct",
                r#""0.03""#,
                r#""0.00""#,
                r#""1.00""#,
            ],
            ["studio.max_conditions_per_scanner", "12", "1", "40"],
            ["studio.max_group_depth", "3", "1", "5"],
            ["venue.ibkr.account_summary_max_age_s", "200", "1", "600"],
            [
                "venue.tastytrade.account_summary_max_age_s",
                "30",
                "1",
                "600",
            ],
        ],
    ),
];

/// A body with these values, each written as JSON.
fn body_of<'v>(values: impl IntoIterator<Item = (&'v str, &'v str)>) -> String {
    let values = values.into_iter();
    let values = values.map(|(id, text)| (id.to_owned(), serde_json::from_str(text).unwrap()));
    Value::Object(values.collect()).to_string()
}

fn object(body: &str) -> Map<String, Value> {
    serde_json::from_str(body).unwrap()
}

/// The fields whose line would need the owner's password if the owner had made the change.
fn raised(build: &Build, before: &str, applied: &ConfigVersionApplied) -> Vec<String> {
    let fields = fields(build.manifest, &Defined::default());
    let read = |body: &str| -> Values {
        let body = object(body);
        let values = fields.iter().filter_map(|field| {
            let text = body.get(&field.id)?.to_string();
            Some((
                field.id.clone(),
                earlier_setting_of_text(field, &text).unwrap(),
            ))
        });
        values.collect()
    };
    let (before, after) = (read(before), read(&applied.body));
    let changed = |id: &str| applied.changes.iter().any(|line| line.field == id);
    let raises = fields.iter().filter(|field| changed(&field.id));
    let raises = raises.filter(|field| {
        let [old, new] = [&before, &after].map(|values| values.get(&field.id));
        let (old, new) = (old.unwrap_or(&SettingValue::Unset), new.unwrap());
        // What stays has no line.
        old != new && reauth_for(field.entry, [old, new], [&before, &after]).is_some()
    });
    raises.map(|field| field.id.clone()).collect()
}

/// A new file in that folder needs a row above, with the bounds that its build had.
#[test]
fn t_cfg_010_every_stored_database_is_among_the_builds() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/databases");
    let files = fs::read_dir(folder).unwrap();
    let files = files.map(|file| file.unwrap().file_name().into_string().unwrap());
    let named = BUILDS.iter().map(|(name, _)| (*name).to_owned());
    let named = named.filter(|name| name != "main");
    assert_eq!(
        files.collect::<BTreeSet<_>>(),
        named.collect::<BTreeSet<_>>()
    );
    for (name, settings) in &BUILDS[..2] {
        let sql = fs::read_to_string(format!("{folder}/{name}")).unwrap();
        let mut lines = sql.lines();
        let newest = lines.rfind(|line| line.starts_with("INSERT INTO config_versions"));
        let (_, body) = newest.unwrap().split_once(",'{").unwrap();
        let (body, _) = body.split_once("}'").unwrap();
        let body = object(&format!("{{{body}}}"));
        let ids = settings.iter().map(|[id, ..]| *id);
        assert!(body.keys().map(String::as_str).eq(ids), "{name}");
    }
}

#[test]
fn t_cfg_010_what_each_build_has_stored_stays_with_its_defaults_and_at_its_bounds() {
    for (build, settings) in BUILDS {
        for (at, values) in [(1, "defaults"), (2, "minimum"), (3, "maximum")] {
            let name = format!("{build}-{values}");
            let before = body_of(settings.iter().map(|line| (line[0], line[at])));
            let temp = left_with(&name, &[(&before, vec![])]);
            // The trial of an update comes to the version that the start makes.
            let tried = stored(&mut temp.reader(), &THIS_BUILD).unwrap().unwrap();
            let journal = temp.journal();
            for _ in 0..2 {
                drop(temp.authority_as(&THIS_BUILD, &journal).unwrap());
                let (number, after) = temp.stored();
                assert_eq!(number, tried.latest.number, "{name}");
                assert_eq!(after, crate::config_authority::body(&tried.latest.values));
                assert_eq!(journal.durable_seq(), number, "{name}");
                let after = object(&after);
                for (id, value) in object(&before) {
                    assert_eq!(after.get(&id), Some(&value), "{name}: {id}");
                }
            }
            if tried.changes.is_empty() {
                assert_eq!(before, temp.stored().1, "{name}");
                continue;
            }
            let (_, applied) = newest(&temp);
            assert_eq!(applied.changes, tried.changes, "{name}");
            assert_eq!(raised(&THIS_BUILD, &before, &applied), [""; 0], "{name}");
            // Each value that was not there has one line, and no other value has one.
            let lines = applied.changes.iter().map(|line| {
                assert_eq!(line.reason.as_deref(), Some("NEW_FIELD"), "{name}");
                line.field.clone()
            });
            let after = object(&applied.body).into_iter().map(|(id, _)| id);
            let added = after.filter(|id| !object(&before).contains_key(id));
            assert!(lines.eq(added), "{name}");
        }
    }
}

fn step(micros: i64) -> ValueType {
    ValueType::Px(Range {
        min: Px::from_micros(1),
        max: None,
        default: Shipped::One(Px::from_micros(micros)),
    })
}

/// A fact of an instrument that is 5 in this build.
fn with_fact(others: impl IntoIterator<Item = Entry>) -> Vec<Entry> {
    let mut manifest = MANIFEST.to_vec();
    manifest.push(Entry {
        activation: Activation::Restart,
        ..entry(STEP, step(5_000_000))
    });
    manifest.extend(others);
    manifest
}

/// The body with the shipped values and these ones.
fn with(values: &[(&str, &str)]) -> String {
    let shipped = object(&body_with(14)).into_iter();
    let shipped: Vec<_> = shipped.map(|(id, value)| (id, value.to_string())).collect();
    let shipped = shipped
        .iter()
        .map(|(id, value)| (id.as_str(), value.as_str()));
    body_of(shipped.chain(values.iter().copied()))
}

/// Scenario 113: the build adds, renames and drops a setting, narrows the bounds of one, corrects a
/// strike step and changes the default of a setting that was never set.
fn build_of_scenario_113() -> Build {
    let new_id = Entry {
        activation: Activation::Restart,
        ..entry("zone.new_id", from_0_to_9(Shipped::One(5)))
    };
    let mut manifest = with_fact([
        entry("zone.added", from_0_to_9(Shipped::One(6))),
        new_id,
        entry("zone.never_set", from_0_to_9(Shipped::One(7))),
    ]);
    for entry in &mut manifest {
        if entry.id == KEEP {
            let range = Range {
                min: 3,
                max: Some(60),
                default: Shipped::One(14),
            };
            entry.value_type = ValueType::Int(range);
        }
    }
    Build {
        manifest: manifest.leak(),
        renamed: &[("zone.old_id", "zone.new_id")],
        narrowed: &[(KEEP, "60")],
    }
}

fn left_for_scenario_113() -> String {
    with(&[
        (KEEP, "90"),
        ("gone.setting", "1"),
        (STEP, r#""2.50""#),
        ("zone.never_set", "2"),
        ("zone.old_id", "3"),
    ])
}

#[test]
fn t_cfg_010_one_version_has_a_line_and_a_reason_for_each_difference() {
    let build = build_of_scenario_113();
    let temp = left_with("scenario-113", &[(&left_for_scenario_113(), vec![])]);
    let journal = temp.journal();
    let after = with(&[
        (KEEP, "60"),
        (STEP, r#""5.00""#),
        ("zone.added", "6"),
        ("zone.never_set", "2"),
        ("zone.new_id", "3"),
    ]);
    for _ in 0..2 {
        let authority = temp.authority_as(&build, &journal).unwrap();
        assert_eq!(temp.stored(), (2, after.clone()));
        // The corrected fact is in force since this start.
        let in_force = authority.latest.in_force();
        let expected = SettingValue::Px(Px::from_micros(5_000_000));
        assert_eq!(in_force.get(STEP), Some(&expected));
        assert_eq!(journal.durable_seq(), 3);
    }
    let (_, applied) = newest(&temp);
    let fact = ConfigChange {
        waits_for: WaitsFor::Restart,
        ..change(STEP, [r#""2.50""#, r#""5.00""#], "SHIPPED_FACT")
    };
    let lines = [
        change(KEEP, ["90", "60"], "NEW_LIMITS"),
        change("gone.setting", ["1", ""], "FIELD_GONE"),
        fact,
        change("zone.added", ["", "6"], "NEW_FIELD"),
        change("zone.new_id", ["3", "3"], "RENAMED zone.old_id"),
    ];
    assert_eq!((applied.cause, applied.number), (ConfigCause::Update, 2));
    assert_eq!(applied.changes, lines);
    let records = temp.reader().config_records().unwrap();
    let last = records.last().map(|(_, record)| &record.event);
    let Some(Event::ConfigFieldsActivated(activated)) = last else {
        panic!("not after the version: {last:?}");
    };
    assert_eq!(activated.fields, [(STEP.to_owned(), 2)].into());
}

/// Each start here finds the records that the one before had made when the power went.
#[test]
fn t_cfg_010_the_version_is_made_once_wherever_the_power_goes() {
    let build = build_of_scenario_113();
    let versions = [(&*left_for_scenario_113(), vec![])];
    let whole = left_with("power-stays", &versions);
    drop(whole.authority_as(&build, &whole.journal()).unwrap());
    let events = |temp: &Temp| -> Vec<Event> {
        let records = temp.reader().config_records().unwrap().into_iter();
        records.map(|(_, record)| record.event).collect()
    };
    let records = whole.reader().config_records().unwrap();
    assert_eq!(records.len(), 3);
    for made in 1..=records.len() {
        let temp = Temp::new(&format!("power-goes-{made}"));
        let journal = temp.journal();
        for (_, record) in &records[..made] {
            commit(&journal, record.clone());
        }
        drop(temp.authority_as(&build, &journal).unwrap());
        assert_eq!(temp.stored(), whole.stored(), "{made}");
        assert_eq!(events(&temp), events(&whole), "{made}");
    }
}

/// A fact is the shipped one whatever is stored, also when that is outside the bounds or comes from
/// an earlier version. A setting of the owner that stands beside it is not.
#[test]
fn t_cfg_010_a_fact_of_an_instrument_is_always_the_shipped_one() {
    const WINDOW: &str = "instrument.SPX.strike_window";
    let manifest = with_fact([entry(WINDOW, from_0_to_9(Shipped::One(5)))]);
    let build = Build {
        manifest: manifest.leak(),
        ..THIS_BUILD
    };
    let had = |step: &str| with(&[(STEP, step), (WINDOW, "8")]);
    let shipped = had(r#""5.00""#);
    for (name, versions, reason) in [
        ("fits", vec![had(r#""5.00""#)], None),
        ("other", vec![had(r#""2.50""#)], Some("SHIPPED_FACT")),
        ("outside", vec![had(r#""0.00""#)], Some("SHIPPED_FACT")),
        (
            "earlier",
            vec![had(r#""2.50""#), with(&[(WINDOW, "8")])],
            Some("NEW_FIELD"),
        ),
    ] {
        let versions = versions.iter().map(|body| (body.as_str(), vec![]));
        let temp = left_with(&format!("fact-{name}"), &versions.collect::<Vec<_>>());
        let journal = temp.journal();
        drop(temp.authority_as(&build, &journal).unwrap());
        assert_eq!(temp.stored().1, shipped, "{name}");
        let applied = temp.reader().journaled_versions().unwrap().pop().unwrap();
        let reasons = applied.changes.iter().map(|line| line.reason.as_deref());
        assert!(reasons.eq(reason.map(Some)), "{name}");
    }
}

/// The old id is in no other place, so its reason stands before any other.
#[test]
fn t_cfg_010_a_new_id_is_the_reason_also_when_the_value_does_not_stay() {
    let build = Build {
        manifest: with_fact([entry("zone.new_id", from_0_to_9(Shipped::One(5)))]).leak(),
        renamed: &[
            ("instrument.SPX.old_step", STEP),
            ("zone.old_id", "zone.new_id"),
        ],
        narrowed: &[("zone.new_id", "9")],
    };
    let old = with(&[
        ("instrument.SPX.old_step", r#""2.50""#),
        ("zone.old_id", "20"),
    ]);
    let temp = left_with("renamed-and-other", &[(&old, vec![])]);
    drop(temp.authority_as(&build, &temp.journal()).unwrap());
    let fact = change(
        STEP,
        [r#""2.50""#, r#""5.00""#],
        "RENAMED instrument.SPX.old_step",
    );
    let lines = [
        ConfigChange {
            waits_for: WaitsFor::Restart,
            ..fact
        },
        change("zone.new_id", ["20", "9"], "RENAMED zone.old_id"),
    ];
    assert_eq!(newest(&temp).1.changes, lines);
}

/// A record that names a value above the stored one has named none: an update never raises a risk
/// limit, and the trial of the update says so first.
#[test]
fn t_cfg_010_no_named_value_raises_a_risk_limit() {
    let risk = |named| {
        let range = Range {
            min: 3,
            max: Some(9),
            default: Shipped::One(5),
        };
        let limit = Entry {
            section: "Risk Rails",
            ..entry(RISK, ValueType::Int(range))
        };
        let mut manifest = MANIFEST.to_vec();
        manifest.push(limit);
        Build {
            manifest: manifest.leak(),
            narrowed: named,
            ..THIS_BUILD
        }
    };
    let lower = risk(&[(RISK, "9")]);
    let before = with(&[(RISK, "20")]);
    let temp = left_with("limit-falls", &[(&before, vec![])]);
    drop(temp.authority_as(&lower, &temp.journal()).unwrap());
    let (_, applied) = newest(&temp);
    assert_eq!(applied.changes, [change(RISK, ["20", "9"], "NEW_LIMITS")]);
    assert_eq!(raised(&lower, &before, &applied), [""; 0]);

    let higher = risk(&[(RISK, "3")]);
    let before = with(&[(RISK, "2")]);
    let temp = left_with("limit-rises", &[(&before, vec![])]);
    let problem = "the stored value of `risk.zone`: 2 is outside the bounds 3 to 9";
    let trial = stored(&mut temp.reader(), &higher).err().unwrap();
    assert_eq!(trial.to_string(), problem);
    let journal = temp.journal();
    let error = temp.authority_as(&higher, &journal).err().unwrap();
    assert_eq!(error.to_string(), problem);
    assert_eq!((temp.stored(), journal.durable_seq()), ((1, before), 1));

    // A new name beside it hides nothing.
    let renamed = Build {
        renamed: &[("risk.old_zone", RISK)],
        ..higher
    };
    let before = with(&[("risk.old_zone", "2")]);
    let temp = left_with("renamed-limit-rises", &[(&before, vec![])]);
    let trial = stored(&mut temp.reader(), &renamed).err().unwrap();
    assert_eq!(trial.to_string(), problem);
}
