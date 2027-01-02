//! Each test of a whole start uses another build than this one, or a version of an earlier one: no
//! record has renamed or narrowed a setting yet.

mod update;

use super::*;
use crate::config_authority::tests::{Temp, body_with, entry, foreign, from_0_to_9};
use intellect_core::config::{Range, Shipped, ValueType};
use intellect_core::event::{ConfigCause, Event, Record};
use intellect_core::id::IdempotencyKey;
use std::time::Duration;
use storage::journal::JournalWriter;

const KEEP: &str = "backups.keep";

fn commit(journal: &JournalWriter, record: Record) {
    let seq = journal.append(record).unwrap();
    journal.wait_durable(seq).unwrap();
}

/// A database with these versions, as other builds have left it.
fn left_with(test: &str, versions: &[(&str, Vec<ConfigChange>)]) -> Temp {
    let temp = Temp::new(test);
    let journal = temp.journal();
    for (number, (body, changes)) in (1..).zip(versions) {
        let mut record = foreign(number, body, changes.clone());
        record.idempotency_key = IdempotencyKey::from_bytes([number as u8; 32]);
        commit(&journal, record);
    }
    temp
}

/// The last version in the journal, with its key.
fn newest(temp: &Temp) -> (IdempotencyKey, ConfigVersionApplied) {
    let applied = temp.reader().journaled_versions().unwrap().pop().unwrap();
    let key = intellect_core::event::update_key(&applied.version());
    let (_, record) = temp.reader().record_by_key(&key).unwrap().unwrap();
    let Event::ConfigVersionApplied(found) = record.event else {
        panic!("not a version: {:?}", record.event);
    };
    assert_eq!(found, applied);
    (record.idempotency_key, applied)
}

fn change(field: &str, [old, new]: [&str; 2], reason: &str) -> ConfigChange {
    ConfigChange {
        field: field.to_owned(),
        old: old.to_owned(),
        new: new.to_owned(),
        reason: Some(reason.to_owned()),
        waits_for: WaitsFor::Nothing,
        old_was_waiting: false,
    }
}

/// A trade exits by the settings that it was entered with, whatever has come since (13 §4).
#[test]
fn an_open_trade_gets_the_settings_of_its_own_version_after_a_restart() {
    let versions = [40, 50, 60].map(|seconds| {
        let mut body: Map<String, Value> = serde_json::from_str(&body_with(14)).unwrap();
        body.insert("market.feed_down_s".to_owned(), seconds.into());
        ConfigVersionApplied {
            number: seconds / 10,
            body: serde_json::to_string(&body).unwrap(),
            cause: ConfigCause::OwnerEdit,
            changes: Vec::new(),
        }
    });
    for seconds in [40, 50, 60] {
        let own = settings_of(seconds / 10, &versions).unwrap();
        assert_eq!(own.market_feed_down_s, Duration::from_secs(seconds));
    }
    assert!(settings_of(7, &versions).is_none());
}

/// The settings of this build with one more.
fn with_one_more(id: &'static str) -> &'static [Entry] {
    let mut manifest = MANIFEST.to_vec();
    manifest.push(entry(id, from_0_to_9(Shipped::One(5))));
    manifest.leak()
}

/// The body of a version with the shipped values and this one, whose id comes after all of them.
fn with_zone(id: &str, value: i64) -> String {
    let body = body_with(14);
    format!(r#"{},"{id}":{value}}}"#, &body[..body.len() - 1])
}

/// The stored settings of M0, the shipped ones of the settings that came after it, and one that
/// this build does not have.
#[test]
fn t_api_064_what_an_earlier_build_stored_is_read_and_one_version_tells_each_difference() {
    let versions = [
        (r#"{"backups.keep":14}"#, vec![]),
        (r#"{"backups.keep":30,"gone.setting":[true,"x"]}"#, vec![]),
    ];
    let temp = left_with("earlier", &versions);
    let journal = temp.journal();
    let authority = temp.authority_as(&THIS_BUILD, &journal).unwrap();
    assert_eq!(temp.stored(), (3, body_with(30)));
    assert_eq!(authority.snapshot().version, 3);
    assert_eq!(authority.in_force().now().settings().backups_keep, 30);

    let (key, applied) = newest(&temp);
    // SHA-256 of `UPDATE 3 ` and the 32 bytes of SHA-256(body), computed outside this program.
    let expected = "8e09b630dac7f474bb1318bebbf1b85866eb1e17053e5dd17b65b0fbf929fb67";
    assert_eq!(key, expected.parse().unwrap());
    let added = |field, value| change(field, ["", value], "NEW_FIELD");
    let changes = vec![
        added("expiry.liquidation_offset_min", "15"),
        change("gone.setting", [r#"[true,"x"]"#, ""], "FIELD_GONE"),
        added("journal.hang_limit_ms", "1000"),
        added("ladder.reprices", "3"),
        added("ladder.rung_interval_ms", "1000"),
        added("ladder.ticks_below_bid", "2"),
        added("manual.preflight_token_ttl_s", "10"),
        added("market.feed_down_s", "60"),
        added("market.feed_stale_s", "15"),
        added("market.option_bar_sessions", "10"),
        added("md.exec_quote_max_age_ms", "2000"),
        added("md.history.entry_gate_coverage_pct", r#""100.00""#),
        added("owner.session_hours", "12"),
        added("risk.capital_cap", "null"),
        added("risk.fat_finger_pct", r#""0.20""#),
        added("risk.intent_ttl_ms", "2000"),
        added("risk.max_daily_loss_account", r#""0.00""#),
        added("risk.max_daily_loss_owner", r#""1000.00""#),
        added("risk.max_open_positions", "5"),
        added("risk.max_orders_per_second", "5"),
        added("risk.max_position_cost_pct", r#""20.00""#),
        added("risk.max_qty_per_contract", "50"),
        added("risk.per_trade_risk_pct", r#""1.00""#),
        added("risk.size_on_full_premium", "true"),
        added("shield.day.extension_loss_enabled", "false"),
        added("shield.day.extension_loss_pct", r#""0.08""#),
        added("shield.day.hard_stop_pct", r#""0.60""#),
        added("shield.day.max_hold_action", r#""market_sell""#),
        added("shield.day.max_hold_custom_pct", r#""0.00""#),
        added("shield.day.max_hold_minutes", "60"),
        added("shield.day.soft_stop_enabled", "true"),
        added("shield.day.soft_stop_modify_pct", r#""0.25""#),
        added("shield.day.soft_stop_pct", r#""0.30""#),
        added("shield.day.stale_sell_enabled", "true"),
        added("shield.day.stale_sell_gap_pct", r#""0.20""#),
        added("shield.day.time_stop_extension_minutes", "5"),
        added("shield.day.time_stop_minutes", "15"),
        added("shield.day.time_stop_negative_trail_pct", r#""0.02""#),
        added("shield.day.time_stop_trail_pct", r#""0.05""#),
        added("shield.fresh_bid_max_age_s", "15"),
        added("shield.rapid.extension_loss_enabled", "false"),
        added("shield.rapid.extension_loss_pct", r#""0.06""#),
        added("shield.rapid.hard_stop_pct", r#""0.20""#),
        added("shield.rapid.max_hold_action", r#""market_sell""#),
        added("shield.rapid.max_hold_custom_pct", r#""0.00""#),
        added("shield.rapid.max_hold_minutes", "10"),
        added("shield.rapid.soft_stop_enabled", "false"),
        added("shield.rapid.soft_stop_modify_pct", r#""0.20""#),
        added("shield.rapid.soft_stop_pct", r#""0.25""#),
        added("shield.rapid.stale_sell_enabled", "false"),
        added("shield.rapid.stale_sell_gap_pct", r#""0.20""#),
        added("shield.rapid.time_stop_extension_minutes", "2"),
        added("shield.rapid.time_stop_minutes", "6"),
        added("shield.rapid.time_stop_negative_trail_pct", r#""0.01""#),
        added("shield.rapid.time_stop_trail_pct", r#""0.03""#),
        added("sim.latency_ms", "250"),
        added("sim.slippage_ticks", "1"),
        added("studio.max_conditions_per_scanner", "12"),
        added("studio.max_group_depth", "3"),
        added("trade.cancel_entry_remainder_on_flat", "true"),
        added("venue.ibkr.account_summary_max_age_s", "200"),
        added("venue.tastytrade.account_summary_max_age_s", "30"),
    ];
    let expected = ConfigVersionApplied {
        number: 3,
        body: body_with(30),
        cause: ConfigCause::Update,
        changes,
    };
    assert_eq!(applied, expected);

    // From now on the version fits, so no start writes another.
    drop(authority);
    for _ in 0..2 {
        drop(temp.authority_as(&THIS_BUILD, &journal).unwrap());
        assert_eq!(journal.durable_seq(), 3);
    }
}

/// An update never changes a value by itself (18): another shipped default is no difference.
#[test]
fn a_new_shipped_default_leaves_the_stored_value_and_writes_nothing() {
    let mut manifest = MANIFEST.to_vec();
    for entry in &mut manifest {
        if let intellect_core::config::ValueType::Int(range) = &mut entry.value_type {
            range.default = Shipped::One(range.min);
        }
    }
    let manifest = manifest.leak();
    let build = Build {
        manifest,
        ..THIS_BUILD
    };
    let versions = [(&*body_with(14), vec![])];
    let temp = left_with("new-default", &versions);
    let journal = temp.journal();
    let authority = temp.authority_as(&build, &journal).unwrap();
    assert_eq!(authority.in_force().now().settings().backups_keep, 14);
    assert_eq!(journal.durable_seq(), 1);
    assert_eq!(temp.stored(), (1, body_with(14)));
}

/// The owner installs a later build, an earlier one again and the later one.
#[test]
fn a_setting_that_comes_back_has_the_last_value_that_the_owner_gave_it() {
    let later = Build {
        manifest: with_one_more("zone.new"),
        ..THIS_BUILD
    };
    let body = |keep: i64, new: i64| {
        let body = body_with(keep);
        format!(r#"{},"zone.new":{new}}}"#, &body[..body.len() - 1])
    };
    let temp = left_with("back", &[(&body_with(14), vec![])]);
    let journal = temp.journal();
    drop(temp.authority_as(&later, &journal).unwrap());
    assert_eq!(temp.stored(), (2, body(14, 5)));
    // The owner's own change.
    commit(&journal, foreign(3, &body(20, 8), vec![]));
    drop(temp.authority_as(&THIS_BUILD, &journal).unwrap());
    assert_eq!(temp.stored(), (4, body_with(20)));
    let gone = change("zone.new", ["8", ""], "FIELD_GONE");
    assert_eq!(newest(&temp).1.changes, [gone]);
    drop(temp.authority_as(&later, &journal).unwrap());
    assert_eq!(temp.stored(), (5, body(20, 8)));
    let back = change("zone.new", ["", "8"], "NEW_FIELD");
    assert_eq!(newest(&temp).1.changes, [back]);
}

/// The later build has renamed the setting, and the earlier one is installed again.
#[test]
fn a_renamed_setting_keeps_its_value_on_the_way_to_the_new_build_and_back() {
    let old = Build {
        manifest: with_one_more("zone.old"),
        ..THIS_BUILD
    };
    let new = Build {
        manifest: with_one_more("zone.new"),
        renamed: &[("zone.old", "zone.new")],
        ..THIS_BUILD
    };
    let temp = Temp::new("renamed");
    let journal = temp.journal();
    drop(temp.authority_as(&old, &journal).unwrap());
    commit(&journal, foreign(2, &with_zone("zone.old", 3), vec![]));
    drop(temp.authority_as(&new, &journal).unwrap());
    assert_eq!(temp.stored(), (3, with_zone("zone.new", 3)));
    let line = change("zone.new", ["3", "3"], "RENAMED zone.old");
    assert_eq!(newest(&temp).1.changes, [line]);
    let mut record = foreign(4, &with_zone("zone.new", 7), vec![]);
    record.idempotency_key = IdempotencyKey::from_bytes([4; 32]);
    commit(&journal, record);
    drop(temp.authority_as(&old, &journal).unwrap());
    assert_eq!(temp.stored(), (5, with_zone("zone.old", 7)));
    let lines = [
        change("zone.new", ["7", ""], "FIELD_GONE"),
        change("zone.old", ["", "7"], "NEW_FIELD"),
    ];
    assert_eq!(newest(&temp).1.changes, lines);
}

#[test]
fn a_value_outside_narrower_bounds_becomes_the_one_that_the_record_names() {
    let build = Build {
        narrowed: &[("market.feed_down_s", "90"), (KEEP, "60")],
        ..THIS_BUILD
    };
    let temp = left_with("narrowed", &[(&body_with(91), vec![])]);
    let journal = temp.journal();
    let authority = temp.authority_as(&build, &journal).unwrap();
    assert_eq!(authority.in_force().now().settings().backups_keep, 60);
    // The other one is inside its bounds, so its record changes nothing.
    assert_eq!(temp.stored(), (2, body_with(60)));
    let line = change(KEEP, ["91", "60"], "NEW_LIMITS");
    assert_eq!(newest(&temp).1.changes, [line]);
}

/// What the new value of such a line waits for follows its class (18).
#[test]
fn only_a_line_with_new_limits_can_wait() {
    let mut manifest = [
        Activation::Hot,
        Activation::NextTrade,
        Activation::NextFlat,
        Activation::Restart,
    ]
    .map(|activation| Entry {
        activation,
        ..entry("", from_0_to_9(Shipped::One(5)))
    });
    for (entry, id) in manifest.iter_mut().zip(["a", "b", "c", "d"]) {
        entry.id = id;
    }
    let build = Build {
        narrowed: &[("a", "9"), ("b", "9"), ("c", "9"), ("d", "9")],
        ..THIS_BUILD
    };
    let fields = fields(&manifest, &Defined::default());
    let brought = |body| {
        let stored = InTables {
            version: 1,
            body: api::read::config::body(1, body).unwrap(),
            waiting: vec![],
        };
        let brought = bring_over(&build, &fields, stored, &[]);
        brought.unwrap().changes
    };
    let waits = |changes: Vec<ConfigChange>| {
        let changes = changes.into_iter();
        changes.map(|it| it.waits_for).collect::<Vec<_>>()
    };
    let classes = [
        WaitsFor::Nothing,
        WaitsFor::Nothing,
        WaitsFor::NextFlat,
        WaitsFor::Restart,
    ];
    let outside = brought(r#"{"a":10,"b":10,"c":10,"d":10}"#);
    assert_eq!(waits(outside), classes);
    let added = brought(r#"{"z":1}"#);
    assert_eq!(waits(added), [WaitsFor::Nothing; 5]);
}

/// The version 2 of the earlier build has set 8, which waits beside the 5 in force. A line always
/// names what its value takes the place of, and one line ends what waited.
#[test]
fn what_is_in_force_stays_so_until_the_moment_of_the_class_when_another_build_comes() {
    use WaitsFor::{NextFlat, Nothing, Restart};
    let with = |id, max, activation| {
        let range = Range {
            min: 0,
            max: Some(max),
            default: Shipped::One(5),
        };
        let mut manifest = MANIFEST.to_vec();
        manifest.push(Entry {
            activation,
            ..entry(id, ValueType::Int(range))
        });
        &*manifest.leak()
    };
    let renamed = |activation| Build {
        manifest: with("zone.new", 9, activation),
        renamed: &[("zone.old", "zone.new")],
        ..THIS_BUILD
    };
    let narrowed = |narrowed| Build {
        manifest: with("zone.old", 7, Activation::NextFlat),
        narrowed,
        ..THIS_BUILD
    };
    let line = |waits_for, old_was_waiting, line| ConfigChange {
        waits_for,
        old_was_waiting,
        ..line
    };
    let gone = || line(Nothing, true, change("zone.old", ["8", ""], "FIELD_GONE"));
    let has_new_id = |waits_for| {
        let new = change("zone.new", ["5", "8"], "RENAMED zone.old");
        vec![line(waits_for, false, new), gone()]
    };
    let has_limits = |waits_for, value| {
        let new = change("zone.old", ["8", value], "NEW_LIMITS");
        vec![line(waits_for, true, new)]
    };
    for (name, build, changes, in_force, waiting) in [
        ("gone", THIS_BUILD, vec![gone()], None, None),
        (
            "hot",
            renamed(Activation::Hot),
            has_new_id(Nothing),
            Some(8),
            None,
        ),
        (
            "flat",
            renamed(Activation::NextFlat),
            has_new_id(NextFlat),
            Some(5),
            Some(8),
        ),
        (
            "restart",
            renamed(Activation::Restart),
            has_new_id(Restart),
            Some(8),
            None,
        ),
        (
            "limits",
            narrowed(&[("zone.old", "6")]),
            has_limits(NextFlat, "6"),
            Some(5),
            Some(6),
        ),
        (
            "as-before",
            narrowed(&[("zone.old", "5")]),
            has_limits(Nothing, "5"),
            Some(5),
            None,
        ),
    ] {
        let set = ConfigChange {
            reason: None,
            waits_for: NextFlat,
            ..change("zone.old", ["5", "8"], "")
        };
        let versions = [
            (&*with_zone("zone.old", 5), vec![]),
            (&with_zone("zone.old", 8), vec![set]),
        ];
        let temp = left_with(&format!("moves-{name}"), &versions);
        let journal = temp.journal();
        // A value of the class RESTART takes effect in the same start, with a record of its own.
        let records = if name == "restart" { 4 } else { 3 };
        for _ in 0..2 {
            let authority = temp.authority_as(&build, &journal).unwrap();
            assert_eq!(newest(&temp).1.changes, changes, "{name}");
            assert_eq!(journal.durable_seq(), records, "{name}");
            let latest = &authority.latest;
            let zone = |(id, value): (String, _)| id.starts_with("zone.").then_some(value);
            let of_the_zone = latest.in_force().into_iter().find_map(zone);
            assert_eq!(of_the_zone, in_force.map(SettingValue::Int), "{name}");
            let item = |(id, item): (&String, &ConfigWaitingItem)| {
                assert_eq!((id, item.version), (&item.field, 3), "{name}");
                item.value.clone()
            };
            let items: Vec<_> = latest.waiting.iter().map(item).collect();
            let expected = waiting.map(SettingValue::Int);
            assert_eq!(items, Vec::from_iter(expected), "{name}");
        }
    }
}

#[test]
fn a_waiting_row_that_contradicts_the_latest_version_is_an_error() {
    let manifest = [entry("a", from_0_to_9(Shipped::One(5)))];
    let fields = fields(&manifest, &Defined::default());
    let row = |field: &str, in_force: &str, waiting: &str| WaitingRow {
        field: field.to_owned(),
        in_force: in_force.to_owned(),
        waiting: waiting.to_owned(),
        version: 1,
        waits_for: "NEXT_FLAT".to_owned(),
    };
    let error = |row| {
        let stored = InTables {
            version: 2,
            body: api::read::config::body(2, r#"{"a":8}"#).unwrap(),
            waiting: vec![row],
        };
        let brought = bring_over(&THIS_BUILD, &fields, stored, &[]);
        brought.err().map(|error| error.to_string())
    };
    assert_eq!(error(row("a", "5", "8")), None);
    for (field, waiting) in [("a", "7"), ("b", "8")] {
        let expected = format!(
            "the value that waits for `{field}` is not its value in configuration version 2"
        );
        assert_eq!(error(row(field, "5", waiting)), Some(expected));
    }
    // What was in force may be outside the bounds of this build, but it is of the type.
    assert_eq!(error(row("a", "70", "8")), None);
    let expected = r#"`a` cannot have the stored value `"5"`"#;
    assert_eq!(error(row("a", r#""5""#, "8")).unwrap(), expected);
}

/// 18: a body that cannot be brought over ends the start, and nothing is changed.
#[test]
fn what_no_record_names_a_value_for_ends_the_start_and_changes_nothing() {
    let named_outside = Build {
        narrowed: &[(KEEP, "2")],
        ..THIS_BUILD
    };
    let other_named = Build {
        narrowed: &[("owner.session_hours", "5")],
        ..THIS_BUILD
    };
    let outside = "the stored value of `backups.keep`: 91 is outside the bounds 3 to 90";
    let of_no_type = "`backups.keep` cannot have the stored value `\"14\"`";
    let not_flat = r#"{"backups.keep":14,"backups.keep":14}"#;
    let twice = "the body of configuration version 2 is not compact JSON with each field once, in \
                 ascending order";
    let with_text = body_with(14).replace("14", r#""14""#);
    for (name, build, body, problem) in [
        ("no-record", THIS_BUILD, &*body_with(91), outside),
        ("other-record", other_named, &body_with(91), outside),
        (
            "named-outside",
            named_outside,
            &body_with(91),
            "the stored value of `backups.keep`: 2 is outside the bounds 3 to 90",
        ),
        ("type", THIS_BUILD, &with_text, of_no_type),
        ("twice", THIS_BUILD, not_flat, twice),
    ] {
        let temp = left_with(name, &[(&body_with(14), vec![]), (body, vec![])]);
        let journal = temp.journal();
        let error = temp.authority_as(&build, &journal).err().unwrap();
        assert_eq!(error.to_string(), problem);
        let reason = error.reason().unwrap();
        assert!(reason.fits_schema(), "{reason:?}");
        let evidence = serde_json::to_value(&reason.evidence).unwrap();
        assert_eq!(evidence, json!({"version": 2, "problem": problem}));
        assert_eq!(reason.code.to_string(), "CONFIG_NOT_READABLE");
        assert_eq!(
            (temp.stored(), journal.durable_seq()),
            ((2, body.to_owned()), 2)
        );
    }
}

/// An earlier version is asked only for a setting that the latest one lacks.
#[test]
fn an_earlier_version_that_cannot_be_read_matters_only_when_a_setting_is_missing() {
    let later = Build {
        manifest: with_one_more("zone.new"),
        ..THIS_BUILD
    };
    let temp = left_with("history", &[("[]", vec![]), (&body_with(14), vec![])]);
    let journal = temp.journal();
    drop(temp.authority_as(&THIS_BUILD, &journal).unwrap());
    let error = temp.authority_as(&later, &journal).err().unwrap();
    let start = "the body of configuration version 1 cannot be read: ";
    assert!(error.to_string().starts_with(start), "{error}");
    assert_eq!(journal.durable_seq(), 2);
}

#[test]
fn a_reason_is_read_as_it_is_written() {
    let written = |difference: Difference<'_>| {
        let values = ["", "1"].map(str::to_owned);
        line("new", values, difference)
    };
    for (difference, text, old) in [
        (Difference::NewField, "NEW_FIELD", None),
        (
            Difference::Renamed { old_id: "a.b" },
            "RENAMED a.b",
            Some("a.b"),
        ),
        (Difference::FieldGone, "FIELD_GONE", None),
        (Difference::NewLimits, "NEW_LIMITS", None),
    ] {
        let line = written(difference);
        assert_eq!(line.reason.as_deref(), Some(text));
        assert_eq!(old_id(&line), old);
    }
    let without = ConfigChange {
        reason: None,
        ..written(Difference::NewField)
    };
    assert_eq!(old_id(&without), None);
}

#[test]
fn the_last_value_of_a_setting_is_found_through_every_later_name() {
    let renamed = |old: &str, new: &str| change(new, ["", ""], &format!("RENAMED {old}"));
    let versions = [
        (r#"{"a":1}"#, vec![]),
        (r#"{"a":2}"#, vec![]),
        // Another setting gets a new name first.
        (r#"{"a":3,"y":9}"#, vec![renamed("x", "y")]),
        (r#"{"b":3,"y":9}"#, vec![renamed("a", "b")]),
        (r#"{"b":4,"y":9}"#, vec![]),
        (r#"{"c":4}"#, vec![renamed("b", "c")]),
        (r#"{"c":5}"#, vec![]),
    ];
    let history: Vec<_> = versions
        .iter()
        .map(|(body, changes)| (serde_json::from_str(body).unwrap(), changes.as_slice()))
        .collect();
    let last = |until: usize, ids: &[&str]| last_of(&history[..until], ids).cloned();
    assert_eq!(last(2, &["a"]), Some(json!(2)));
    assert_eq!(last(3, &["a"]), Some(json!(3)));
    assert_eq!(last(5, &["a"]), Some(json!(4)));
    assert_eq!(last(7, &["a"]), Some(json!(5)));
    assert_eq!(last(7, &["b"]), Some(json!(5)));
    assert_eq!(last(7, &["y"]), Some(json!(9)));
    assert_eq!(last(7, &["x"]), None);
    assert_eq!(last(0, &["a"]), None);
    // A later build knows the earlier ids, and the newest version with one of them counts.
    assert_eq!(last(3, &["d", "c", "b", "a"]), Some(json!(3)));
    assert_eq!(last(5, &["d", "c", "b", "a"]), Some(json!(4)));
    assert_eq!(last(7, &["d", "c", "b", "a"]), Some(json!(5)));
}

const RENAMED_TWICE: &[(&str, &str)] = &[("zone.b", "zone.c"), ("zone.a", "zone.b")];

/// Two records have renamed a setting one after the other. The owner has left out the build between
/// them, or has it for some time, or installs an earlier one again.
#[test]
fn a_setting_that_was_renamed_twice_keeps_the_owners_value_whatever_builds_come_between() {
    let build = |id, renamed| Build {
        manifest: with_one_more(id),
        renamed,
        ..THIS_BUILD
    };
    let first = build("zone.a", &[]);
    let second = build("zone.b", &RENAMED_TWICE[1..]);
    let third = build("zone.c", RENAMED_TWICE);
    let without = THIS_BUILD;
    for (name, builds) in [
        ("left-out", vec![(third, "zone.c")]),
        ("each", vec![(second, "zone.b"), (third, "zone.c")]),
        (
            "back-and-on",
            vec![(third, "zone.c"), (first, "zone.a"), (third, "zone.c")],
        ),
        (
            "back-to-the-second",
            vec![(third, "zone.c"), (second, "zone.b"), (third, "zone.c")],
        ),
        // No version of that build has the setting, so its last value comes from the journal.
        ("gone-between", vec![(without, ""), (third, "zone.c")]),
        (
            "gone-later",
            vec![(second, "zone.b"), (without, ""), (third, "zone.c")],
        ),
    ] {
        let body = with_zone("zone.a", 8);
        let temp = left_with(&format!("twice-{name}"), &[(&*body, vec![])]);
        let journal = temp.journal();
        for (number, (build, id)) in (2..).zip(builds) {
            drop(temp.authority_as(&build, &journal).unwrap());
            let body = if id.is_empty() {
                body_with(14)
            } else {
                with_zone(id, 8)
            };
            assert_eq!(temp.stored(), (number, body), "{name}");
        }
    }
}

/// 18: "The value that the record of the narrower bounds names for it". Without one the owner has to
/// hear of it, whatever way the value comes.
#[test]
fn a_renamed_or_a_returning_value_outside_the_bounds_ends_the_start_and_is_not_reset() {
    let build = Build {
        manifest: with_one_more("zone.new"),
        renamed: &[("zone.old", "zone.new")],
        ..THIS_BUILD
    };
    let named = Build {
        narrowed: &[("zone.new", "9")],
        ..build
    };
    let old = with_zone("zone.old", 10);
    let new = with_zone("zone.new", 10);
    let without = body_with(14);
    for (name, versions) in [
        ("outside-renamed", vec![(&*old, vec![])]),
        ("outside-back", vec![(&*new, vec![]), (&without, vec![])]),
        (
            "outside-back-renamed",
            vec![(&*old, vec![]), (&without, vec![])],
        ),
    ] {
        let temp = left_with(name, &versions);
        let journal = temp.journal();
        let error = temp.authority_as(&build, &journal).err().unwrap();
        let problem = "the stored value of `zone.new`: 10 is outside the bounds 0 to 9";
        assert_eq!(error.to_string(), problem, "{name}");
        let last = versions.len() as u64;
        assert_eq!(journal.durable_seq(), last, "{name}");
        let newest = versions.last().unwrap().0.to_owned();
        assert_eq!(temp.stored(), (last, newest), "{name}");

        drop(temp.authority_as(&named, &journal).unwrap());
        assert_eq!(temp.stored(), (last + 1, with_zone("zone.new", 9)));
    }
}

/// The first start takes the value of the record, which is in force at the moment of its class.
/// Every start after it finds what the one before has left.
#[test]
fn after_narrower_bounds_every_start_goes_well_with_each_class() {
    let build = |activation| {
        let mut manifest = MANIFEST.to_vec();
        manifest.push(Entry {
            activation,
            ..entry("zone.new", from_0_to_9(Shipped::One(5)))
        });
        Build {
            manifest: manifest.leak(),
            narrowed: &[("zone.new", "9")],
            ..THIS_BUILD
        }
    };
    for (activation, in_force, records) in [
        (Activation::Hot, 9, 2),
        (Activation::NextTrade, 9, 2),
        (Activation::NextFlat, 10, 2),
        // A record of its own puts it in force.
        (Activation::Restart, 9, 3),
    ] {
        let name = format!("narrower-{activation:?}");
        let temp = left_with(&name, &[(&*with_zone("zone.new", 10), vec![])]);
        let journal = temp.journal();
        for _ in 0..3 {
            let authority = temp.authority_as(&build(activation), &journal).unwrap();
            let latest = &authority.latest;
            let value = |values: &Values| values.get("zone.new").cloned();
            assert_eq!(value(&latest.values), Some(SettingValue::Int(9)), "{name}");
            let found = value(&latest.in_force());
            assert_eq!(found, Some(SettingValue::Int(in_force)), "{name}");
            assert_eq!(latest.waiting.len(), usize::from(in_force != 9), "{name}");
            assert_eq!(journal.durable_seq(), records, "{name}");
        }
    }
}

/// The ids of the values that no start could take.
fn unfit(build: &Build) -> Vec<&'static str> {
    let fields = fields(build.manifest, &Defined::default());
    let fits = |at: usize, (id, named): &(&str, &str)| {
        let field = fields.iter().find(|field| field.id == *id);
        let is_first = build.narrowed[..at]
            .iter()
            .all(|(earlier, _)| earlier != id);
        is_first && field.is_some_and(|field| setting_of_text(field, named).is_ok())
    };
    let named = build.narrowed.iter().enumerate();
    let unfit = named.filter(|(at, line)| !fits(*at, line));
    unfit.map(|(_, (id, _))| *id).collect()
}

/// A value that is wrong here would end the start of an owner whose value is outside the bounds.
#[test]
fn every_value_that_a_record_names_fits_its_setting() {
    assert_eq!(unfit(&THIS_BUILD), [""; 0]);
    let wrong = Build {
        narrowed: &[
            (KEEP, "60"),
            ("market.feed_down_s", "9"),
            ("market.feed_stale_s", r#""9""#),
            ("no.setting", "5"),
            (KEEP, "50"),
        ],
        ..THIS_BUILD
    };
    let found = [
        "market.feed_down_s",
        "market.feed_stale_s",
        "no.setting",
        KEEP,
    ];
    assert_eq!(unfit(&wrong), found);
}
