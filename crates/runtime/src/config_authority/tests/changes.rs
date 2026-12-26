//! The check, the password, the way back to an earlier version and the bundle, on a journal
//! (19 §4 "Config check", 08 §Configuration).

use super::activation::{fill, gated, seen};
use super::*;
use intellect_core::event::DefinitionId;
use intellect_core::scope::UnderlyingId;
use market::registry::Registry;

const LOST: &str = "market.feed_down_s";
const LATE: &str = "market.feed_stale_s";
pub(crate) const FULL_PREMIUM: &str = "risk.size_on_full_premium";
const MULTIPLIER: &str = "instrument.SPX.multiplier";

fn start(temp: &Temp) -> ConfigAuthority {
    temp.start()
}

fn edits(values: Value) -> Edits {
    from_value(values).unwrap()
}

/// Saves the values with command `n` and returns their hash.
fn draft(authority: &mut ConfigAuthority, n: u8, values: Value) -> String {
    let values = edits(values);
    let saved = shown(&authority.save_draft(command(n, ConfigSaveDraft { values })));
    saved["draft_hash"].as_str().unwrap().to_owned()
}

fn check_of(authority: &mut ConfigAuthority, n: u8, body: Value) -> Value {
    let body = command(n, from_value(body).unwrap());
    shown(&authority.validate(body, &Back::default(), &mut not_asked))
}

/// Whether the apply with command `n` asks for the password.
fn apply_asks(authority: &ConfigAuthority, n: u8, hash: &str) -> bool {
    authority.apply_asks_password(&key(n), hash, &Back::default())
}

fn rollback_asks(authority: &mut ConfigAuthority, n: u8, body: &ConfigRollback) -> bool {
    authority.rollback_asks_password(&key(n), body, &Back::default())
}

fn check_draft(authority: &mut ConfigAuthority, n: u8, hash: &str) -> Value {
    check_of(authority, n, json!({"draft_hash": hash}))
}

/// The answer to the apply with command `n` and its outcome, with the password or without it.
fn apply_with(
    authority: &mut ConfigAuthority,
    n: u8,
    hash: &str,
    password: Password,
) -> (Value, Value) {
    apply_back(authority, n, hash, &Back::default(), password)
}

fn apply_back(
    authority: &mut ConfigAuthority,
    n: u8,
    hash: &str,
    back: &Back,
    password: Password,
) -> (Value, Value) {
    let command = command(n, apply_of(hash));
    told(n, authority.apply(command, back, password, &mut not_asked))
}

fn back_to(version: u64, values: Value, base: u64) -> ConfigRollback {
    from_value(json!({"version": version, "values": values, "base": base})).unwrap()
}

fn roll_back(
    authority: &mut ConfigAuthority,
    n: u8,
    body: ConfigRollback,
    password: Password,
) -> (Value, Value) {
    let (command, back) = (command(n, body), Back::default());
    let done = authority.rollback(&command, &back, password, &mut not_asked);
    told(n, done)
}

fn import(authority: &mut ConfigAuthority, n: u8, bundle: &str, values: Value) -> Value {
    let body = json!({"bundle": bundle, "values": values});
    shown(&authority.import(command(n, from_value(body).unwrap())))
}

fn missing(version: &str) -> Value {
    let evidence = json!({"kind": "settings version", "id": version});
    json!({"reason_code": "UNKNOWN_ID", "evidence": evidence})
}

fn asks_for_password() -> Value {
    let evidence = json!({"operation": "the command"});
    json!({"reason_code": "REAUTH_REQUIRED", "evidence": evidence})
}

/// The cause of the record of command `n` and the fields of its lines.
fn made(temp: &Temp, n: u8) -> (ConfigCause, Vec<String>) {
    let (_, record) = temp.record(n).unwrap();
    let Event::ConfigVersionApplied(event) = record.event else {
        panic!("not a version: {record:?}");
    };
    let fields = event.changes.into_iter().map(|change| change.field);
    (event.cause, fields.collect())
}

/// A version that somebody else made, with these values in place of the shipped ones.
fn foreign_version(journal: &JournalWriter, number: u64, values: Value) {
    let mut body: Value = serde_json::from_str(&body(&defaults(MANIFEST))).unwrap();
    for (id, value) in values.as_object().unwrap() {
        body[id] = value.clone();
    }
    let seq = journal.append(foreign(number, &body.to_string(), vec![]));
    journal.wait_durable(seq.unwrap()).unwrap();
}

/// Scenario 111, first part.
#[test]
fn t_fsm_102_the_check_of_a_draft_changes_nothing_and_the_draft_stays() {
    let temp = Temp::new("check");
    let mut authority = start(&temp);
    let id = "market.option_bar_sessions";
    let hash = draft(&mut authority, 1, json!({FULL_PREMIUM: false, id: 5}));
    let line = |field: &str, [old, new]: [Value; 2], takes_effect: &str, reauth: Value| {
        json!({
            "field": field, "old": old, "new": new, "problem": null,
            "takes_effect": takes_effect, "reauth": reauth,
        })
    };
    let raises = json!("RAISES_RISK_LIMIT");
    let expected = json!({
        "command_id": accepted(2)["command_id"], "base": 1, "draft_hash": hash, "valid": true,
        "fields": [
            line(id, [json!(10), json!(5)], "RESTART", Value::Null),
            line(FULL_PREMIUM, [json!(true), json!(false)], "NEXT_TRADE", raises),
        ],
        "left_out": [], "strategies": [],
    });
    assert_eq!(check_draft(&mut authority, 2, &hash), expected);
    assert_eq!(temp.stored().0, 1);
    // It is held still, so it can be checked and applied.
    let again = check_draft(&mut authority, 3, &hash);
    assert_eq!(again["fields"], expected["fields"]);
    let (_, outcome) = apply_with(&mut authority, 4, &hash, Ok(()));
    assert_eq!(outcome["version"], 2);
    let expected = (ConfigCause::OwnerEdit, vec![id.into(), FULL_PREMIUM.into()]);
    assert_eq!(made(&temp, 4), expected);
}

#[test]
fn t_fsm_103_the_check_of_a_bad_draft_ends_it_and_that_of_a_bad_rollback_does_not() {
    let temp = Temp::new("check-bad");
    let mut authority = start(&temp);
    let good = draft(&mut authority, 1, json!({KEEP: 15}));
    // Not the draft that is held.
    assert_eq!(check_draft(&mut authority, 2, "other"), unknown("other"));
    let nothing = check_of(&mut authority, 3, json!({"rollback_to": 1, "values": {}}));
    let expected = json!({
        "command_id": accepted(3)["command_id"], "base": 1, "draft_hash": null, "valid": false,
        "fields": [], "left_out": [], "strategies": [],
    });
    assert_eq!(nothing, expected);
    assert_eq!(check_draft(&mut authority, 4, &good)["valid"], true);

    let bad = draft(&mut authority, 5, json!({KEEP: 2}));
    let found = check_draft(&mut authority, 6, &bad);
    let problem = "2 is outside the bounds 3 to 90";
    assert_eq!(found["valid"], false);
    assert_eq!(found["fields"][0]["problem"], problem);
    assert_eq!(check_draft(&mut authority, 7, &bad), unknown(&bad));
}

/// Scenario 111, second part.
#[test]
fn t_fsm_104_an_apply_that_raises_a_limit_needs_the_password_and_the_draft_waits_for_it() {
    let temp = Temp::new("password");
    let mut authority = start(&temp);
    let hash = draft(&mut authority, 1, json!({FULL_PREMIUM: false, KEEP: 15}));
    assert!(apply_asks(&authority, 2, &hash));
    let refused = apply_with(&mut authority, 2, &hash, no_password());
    assert_eq!(refused, (asks_for_password(), Value::Null));
    assert_eq!(temp.stored().0, 1);
    // The key has its answer, so nobody asks for the password again. A new one gets there.
    assert!(!apply_asks(&authority, 2, &hash));
    assert!(!apply_asks(&authority, 3, "other"));
    assert!(apply_asks(&authority, 3, &hash));
    let (answer, outcome) = apply_with(&mut authority, 3, &hash, Ok(()));
    assert_eq!((answer, outcome), (accepted(3), applied(2)));
    assert!(!apply_asks(&authority, 3, &hash));

    // The way back lowers the risk, so it asks for nothing.
    let lower = back_to(1, json!({}), 2);
    assert!(!rollback_asks(&mut authority, 4, &lower));
    let (_, outcome) = roll_back(&mut authority, 4, lower, no_password());
    assert_eq!(outcome, applied(3));
    // The way forth raises it again.
    let higher = || back_to(2, json!({}), 3);
    assert!(rollback_asks(&mut authority, 5, &higher()));
    let refused = roll_back(&mut authority, 5, higher(), no_password());
    assert_eq!(refused, (asks_for_password(), Value::Null));
    assert!(!rollback_asks(&mut authority, 5, &higher()));
    let old_base = back_to(2, json!({}), 2);
    assert!(!rollback_asks(&mut authority, 6, &old_base));
    let (_, outcome) = roll_back(&mut authority, 6, higher(), Ok(()));
    assert_eq!(outcome, applied(4));
}

/// The key of an apply that a restart has forgotten is in the journal.
#[test]
fn t_a_017_a_key_of_the_journal_asks_for_no_password() {
    let temp = Temp::new("password-again");
    let mut authority = start(&temp);
    let hash = draft(&mut authority, 1, json!({KEEP: 15}));
    apply_with(&mut authority, 2, &hash, no_password());
    drop(authority);
    let mut authority = start(&temp);
    let hash = draft(&mut authority, 3, json!({FULL_PREMIUM: false}));
    assert!(!apply_asks(&authority, 2, &hash));
    let back = back_to(1, json!({}), 2);
    assert!(!rollback_asks(&mut authority, 2, &back));
    assert!(apply_asks(&authority, 4, &hash));
}

#[test]
fn t_fsm_105_t_fsm_106_a_rollback_is_a_new_version_with_the_values_of_the_old_one() {
    let temp = Temp::new("rollback");
    let mut authority = start(&temp);
    assert_eq!(change(&mut authority, 1, [(KEEP, 15)]), applied(2));
    assert_eq!(
        change(&mut authority, 3, [(KEEP, 16), (LATE, 20)]),
        applied(3)
    );
    let held = draft(&mut authority, 5, json!({KEEP: 40}));

    // The owner has seen the check of an older latest version, or there is no such version.
    for (n, body, named) in [
        (10, back_to(1, json!({}), 2), "2"),
        (11, back_to(1, json!({}), 4), "4"),
        (12, back_to(4, json!({}), 3), "4"),
        (13, back_to(0, json!({}), 3), "0"),
    ] {
        let refused = roll_back(&mut authority, n, body, no_password());
        assert_eq!(refused, (missing(named), Value::Null));
    }
    // Back to the latest version changes nothing.
    let (answer, outcome) = roll_back(&mut authority, 14, back_to(3, json!({}), 3), no_password());
    assert_eq!(answer, accepted(14));
    let named = &outcome["evidence"]["problems"][0];
    let problem = "16 is its value already, so it changes nothing";
    assert_eq!(*named, json!({"field": KEEP, "problem": problem}));
    assert_eq!(temp.stored().0, 3);
    // None of these ends the draft.
    assert_eq!(check_draft(&mut authority, 15, &held)["valid"], true);

    let back = back_to(2, json!({}), 3);
    let (answer, outcome) = roll_back(&mut authority, 20, back, no_password());
    assert_eq!((answer, outcome), (accepted(20), applied(4)));
    let lines = vec![KEEP.to_owned(), LATE.to_owned()];
    assert_eq!(made(&temp, 20), (ConfigCause::Rollback, lines));
    let (_, body) = temp.stored();
    let values: Value = serde_json::from_str(&body).unwrap();
    assert_eq!([&values[KEEP], &values[LATE]], [15, 15]);
    // The draft was made for the version before.
    assert_eq!(check_draft(&mut authority, 21, &held), unknown(&held));
    // The key again is no second rollback.
    let again = roll_back(&mut authority, 20, back_to(1, json!({}), 4), no_password());
    assert_eq!(again, (accepted(20), Value::Null));
}

/// Scenario 81, second part, and 19 §4: the facts are those of the latest version.
#[test]
fn t_fsm_106_a_rollback_leaves_the_modes_and_the_facts_as_they_are() {
    let temp = Temp::new("rollback-modes");
    let journal = temp.journal();
    let mut authority = temp.authority(&journal).unwrap();
    // As the other environment has left it, with Dry Run off.
    let mut other = json!({KEEP: 20, MULTIPLIER: 50, "gone": 1});
    for id in MODE_FIELDS {
        other[id] = json!("live");
    }
    foreign_version(&journal, 2, other);
    foreign_version(&journal, 3, json!({}));
    drop(authority);
    authority = temp.authority(&journal).unwrap();

    let checked = check_of(&mut authority, 1, json!({"rollback_to": 2, "values": {}}));
    assert_eq!(checked["valid"], true);
    assert_eq!(checked["fields"].as_array().unwrap().len(), 1);
    // This build does not have it, and says so.
    assert_eq!(checked["left_out"], json!(["gone"]));
    let back = back_to(2, json!({}), 3);
    let (_, outcome) = roll_back(&mut authority, 2, back, no_password());
    assert_eq!(outcome, applied(4));
    let lines = vec![KEEP.to_owned()];
    assert_eq!(made(&temp, 2), (ConfigCause::Rollback, lines));
    // What the owner types is a draft like any other.
    let typed = back_to(2, json!({MULTIPLIER: 1}), 4);
    let (_, outcome) = roll_back(&mut authority, 3, typed, no_password());
    let problem = "it is a fact about the instrument, and no setting";
    let problems = json!([{"field": MULTIPLIER, "problem": problem}]);
    assert_eq!(outcome, rejected(problems));
}

/// Scenario 111, the Restore of a value outside today's bounds.
#[test]
fn t_fsm_106_an_old_value_outside_the_bounds_is_marked_and_the_owner_corrects_it() {
    let temp = Temp::new("rollback-bounds");
    let journal = temp.journal();
    drop(temp.authority(&journal).unwrap());
    foreign_version(&journal, 2, json!({KEEP: 91, LATE: 20}));
    foreign_version(&journal, 3, json!({}));
    let mut authority = temp.authority(&journal).unwrap();
    let check = |authority: &mut ConfigAuthority, n: u8, values: Value| {
        check_of(authority, n, json!({"rollback_to": 2, "values": values}))
    };
    let found = check(&mut authority, 1, json!({}));
    assert_eq!(found["valid"], false);
    let problem = "91 is outside the bounds 3 to 90";
    assert_eq!(found["fields"][0]["problem"], problem);
    let (_, outcome) = roll_back(&mut authority, 2, back_to(2, json!({}), 3), Ok(()));
    let problems = json!([{"field": KEEP, "problem": problem}]);
    assert_eq!(outcome, rejected(problems));

    let corrected = json!({KEEP: 30});
    assert_eq!(check(&mut authority, 3, corrected.clone())["valid"], true);
    let (_, outcome) = roll_back(&mut authority, 4, back_to(2, corrected, 3), Ok(()));
    assert_eq!(outcome, applied(4));
    let values: Value = serde_json::from_str(&temp.stored().1).unwrap();
    assert_eq!([&values[KEEP], &values[LATE]], [30, 20]);
}

/// Scenario 111, the import, and scenario 81, its last part.
#[test]
fn t_fsm_101_an_import_is_a_draft_that_is_checked_like_any_other() {
    let temp = Temp::new("import");
    let mut authority = start(&temp);
    change(&mut authority, 1, [(LATE, 20)]);
    let mut carried = values([(KEEP, 91), (MULTIPLIER, 50), ("unknown", 1)]);
    carried.extend(MODE_FIELDS.map(|id| (id.to_owned(), SettingValue::Flag(true))));
    let bundle = bundle_of(&carried);

    let saved = import(&mut authority, 3, &bundle, json!({}));
    let hash = saved["draft_hash"].as_str().unwrap();
    let expected = json!({"command_id": accepted(3)["command_id"], "draft_hash": hash});
    assert_eq!(saved, expected);
    let found = check_draft(&mut authority, 4, hash);
    assert_eq!(found["valid"], false);
    assert_eq!(found["left_out"], json!(["unknown"]));
    let problems = [0, 1].map(|index| {
        let field = &found["fields"][index];
        [field["field"].clone(), field["problem"].clone()]
    });
    let expected = json!([
        [KEEP, "91 is outside the bounds 3 to 90"],
        [
            MULTIPLIER,
            "it is a fact about the instrument, and no setting"
        ],
    ]);
    assert_eq!(json!(problems), expected);
    assert_eq!(found["fields"].as_array().unwrap().len(), 2);

    // The same without the fact, and with the owner's correction.
    carried.remove(MULTIPLIER);
    let saved = import(&mut authority, 5, &bundle_of(&carried), json!({KEEP: 30}));
    let hash = saved["draft_hash"].as_str().unwrap();
    assert_eq!(apply(&mut authority, 6, hash), (accepted(6), applied(3)));
    assert_eq!(made(&temp, 6), (ConfigCause::Import, vec![KEEP.to_owned()]));
    // What the bundle lacks keeps its value.
    let values: Value = serde_json::from_str(&temp.stored().1).unwrap();
    assert_eq!([&values[KEEP], &values[LATE]], [30, 20]);
}

/// A bundle with these values as this build would write it, with a checksum that fits. It carries
/// also what an export leaves out.
fn bundle_of(values: &Values) -> String {
    let mut bundle = json!({
        "build": "1", "format": "intellect-settings", "format_version": 1, "values": values,
        "scanners_and_strategies": [],
    });
    let sum = PayloadHash::of(bundle.to_string().as_bytes());
    bundle["sha256"] = hex(sum.as_bytes()).into();
    bundle.to_string()
}

#[test]
fn t_fsm_101_an_export_comes_back_to_the_values_it_was_made_of() {
    let temp = Temp::new("export");
    let mut authority = start(&temp);
    let hash = draft(&mut authority, 1, json!({FULL_PREMIUM: false, KEEP: 15}));
    apply_with(&mut authority, 2, &hash, Ok(()));
    let exported = authority.export(Vec::new(), "1.2.3").bundle;
    let of_the_export: Value = serde_json::from_str(&exported).unwrap();
    assert_eq!(of_the_export["build"], "1.2.3");
    let latest: Value = serde_json::from_str(&temp.stored().1).unwrap();
    assert_eq!(of_the_export["values"], latest);
    roll_back(&mut authority, 3, back_to(1, json!({}), 2), Ok(()));

    // It raises the limit again, so it asks as any other way does.
    let saved = import(&mut authority, 4, &exported, json!({}));
    let hash = saved["draft_hash"].as_str().unwrap();
    assert!(apply_asks(&authority, 5, hash));
    let refused = apply_with(&mut authority, 5, hash, no_password());
    assert_eq!(refused.0, asks_for_password());
    assert_eq!(apply_with(&mut authority, 6, hash, Ok(())).1, applied(4));
    assert_eq!(
        serde_json::from_str::<Value>(&temp.stored().1).unwrap(),
        latest
    );

    // A value that waits for a restart belongs to the latest version all the same.
    let sessions = "market.option_bar_sessions";
    let hash = draft(&mut authority, 7, json!({sessions: 5}));
    apply_with(&mut authority, 8, &hash, Ok(()));
    let in_force = authority.in_force().now();
    assert_eq!(in_force.settings().market_option_bar_sessions, 10);
    let exported = authority.export(Vec::new(), "1.2.3").bundle;
    let exported: Value = serde_json::from_str(&exported).unwrap();
    assert_eq!(exported["values"][sessions], 5);
}

/// The hash of a draft is that of its values (19 §4), so it does not tell the two causes apart.
#[test]
fn t_fsm_101_the_values_of_an_import_saved_again_are_still_those_of_the_import() {
    let temp = Temp::new("import-saved");
    let mut authority = start(&temp);
    let bundle = bundle_of(&values([(KEEP, 15), ("gone", 1)]));
    let imported = import(&mut authority, 1, &bundle, json!({}));
    let hash = draft(&mut authority, 2, json!({KEEP: 15}));
    assert_eq!(imported["draft_hash"], hash);
    let left_out = &check_draft(&mut authority, 3, &hash)["left_out"];
    assert_eq!(left_out, &json!(["gone"]));
    apply_with(&mut authority, 4, &hash, Ok(()));
    assert_eq!(made(&temp, 4), (ConfigCause::Import, vec![KEEP.into()]));

    // Another value is the owner's, and an import takes the place of any draft.
    import(
        &mut authority,
        5,
        &bundle_of(&values([(KEEP, 16)])),
        json!({}),
    );
    let hash = draft(&mut authority, 6, json!({KEEP: 17}));
    apply_with(&mut authority, 7, &hash, Ok(()));
    assert_eq!(made(&temp, 7).0, ConfigCause::OwnerEdit);
    draft(&mut authority, 8, json!({KEEP: 18}));
    let imported = import(
        &mut authority,
        9,
        &bundle_of(&values([(KEEP, 18)])),
        json!({}),
    );
    let hash = imported["draft_hash"].as_str().unwrap();
    apply_with(&mut authority, 10, hash, Ok(()));
    assert_eq!(made(&temp, 10).0, ConfigCause::Import);
}

/// The page asks before the apply, and there is no venue in this build yet. So the test says what
/// is open.
#[test]
fn t_fsm_102_the_check_looks_whether_the_scope_of_a_value_is_flat() {
    let temp = Temp::new("check-flat");
    let build = super::activation::build();
    let mut authority = temp.authority_as(&build, &temp.journal()).unwrap();
    let hash = draft(&mut authority, 1, json!({LATE: 20}));
    let mut takes_effect = |n, open: &[UnderlyingId]| {
        let body = command(n, from_value(json!({"draft_hash": hash})).unwrap());
        let found = authority.validate(body, &Back::default(), &mut || seen(open));
        shown(&found)["fields"][0]["takes_effect"].clone()
    };
    assert_eq!(takes_effect(2, &[]), "NOW");
    assert_eq!(takes_effect(3, &[UnderlyingId::Spx]), "NEXT_FLAT");
}

/// What the records say is not known then, so nothing more is changed before a restart.
#[test]
fn t_fsm_105_versions_that_cannot_be_read_halt_a_rollback_and_its_check() {
    let damaged = Temp::new("versions-damaged");
    let journal = damaged.journal();
    drop(damaged.authority(&journal).unwrap());
    journal.shutdown().unwrap();
    drop(journal);
    let file = damaged.0.intellect_db();
    let mut content = fs::read(&file).unwrap();
    let mut places = 0;
    for at in 0..content.len() - KEEP.len() {
        if content[at..].starts_with(KEEP.as_bytes()) {
            // No text has this byte.
            content[at] = 0xff;
            places += 1;
        }
    }
    assert_ne!(places, 0);
    fs::write(&file, &content).unwrap();

    let halted = halted("database_integrity");
    let check = json!({"rollback_to": 1, "values": {KEEP: 15}});
    for is_check in [false, true] {
        let temp = Temp::new("versions-unread");
        let mut authority = start(&temp);
        authority.reader = damaged.reader();
        let back = back_to(1, json!({KEEP: 15}), 1);
        let answer = match is_check {
            true => check_of(&mut authority, 1, check.clone()),
            false => roll_back(&mut authority, 1, back, Ok(())).0,
        };
        assert_eq!(answer, halted);
        assert!(matches!(authority.halt(), Some(Fault::NotRead(_))));
    }
}

/// The refusal of a scanner or a strategy, in words of a test.
fn not_there() -> Reason {
    let text = |text: &str| EvidenceValue::Text(text.to_owned());
    let evidence = [("kind", text("scanner")), ("id", text("sc_00000001"))];
    Reason::new(ReasonCode::UnknownId, evidence)
}

/// 08 T-FSM-106: all of it or nothing.
#[test]
fn t_fsm_106_what_the_strategies_refuse_makes_no_version_and_the_page_hears_why() {
    let temp = Temp::new("refused-by-strategies");
    let mut authority = start(&temp);
    let back = Back {
        refused: Some(not_there()),
        ..Back::default()
    };
    let hash = draft(&mut authority, 1, json!({FULL_PREMIUM: false}));
    assert!(!authority.apply_asks_password(&key(2), &hash, &back));
    let (answer, outcome) = apply_back(&mut authority, 2, &hash, &back, no_password());
    assert_eq!(answer, accepted(2));
    let evidence = json!({"kind": "scanner", "id": "sc_00000001"});
    let expected = json!({
        "state": "REJECTED", "reason_code": "UNKNOWN_ID", "evidence": evidence,
    });
    assert_eq!(outcome, expected);
    assert_eq!(temp.stored().0, 1);

    // What is wrong with the settings comes first: the owner can put it right on this page.
    let hash = draft(&mut authority, 3, json!({KEEP: 91}));
    let (_, outcome) = apply_back(&mut authority, 4, &hash, &back, no_password());
    let problem = "91 is outside the bounds 3 to 90";
    assert_eq!(
        outcome,
        rejected(json!([{"field": KEEP, "problem": problem}]))
    );
}

/// The name of a draft says all that an apply of it does.
#[test]
fn t_fsm_101_the_scanners_and_strategies_of_a_bundle_belong_to_the_name_of_its_draft() {
    let temp = Temp::new("carried");
    let mut authority = start(&temp);
    let bundle = |id: &str| {
        let body = json!({
            "kind": "SCANNER", "name": "Mine", "catalogue_version": 1, "instrument": null,
            "direction": null, "cooldown_seconds": null, "price_min": null, "price_max": null,
            "delta_min": null, "delta_max": null, "condition": null,
        });
        let own = Carried {
            id: DefinitionId::Scanner(id.parse().unwrap()),
            body: from_value(body).unwrap(),
        };
        let values = [(KEEP.to_owned(), SettingValue::Int(15))].into();
        bundle::write(&values, vec![own], "1")
    };
    let mut held = |n: u8, bundle: &str| {
        let saved = import(&mut authority, n, bundle, json!({}));
        let hash = saved["draft_hash"].as_str().unwrap().to_owned();
        let carried = authority.carried(&hash).into_iter();
        let ids: Vec<_> = carried.map(|one| one.id.to_string()).collect();
        (hash, ids)
    };
    let first = held(1, &bundle("sc_00000001"));
    assert_eq!(first.1, ["sc_00000001"]);
    let second = held(2, &bundle("sc_00000002"));
    assert_eq!(second.1, ["sc_00000002"]);
    let none = held(3, &bundle_of(&values([(KEEP, 15)])));
    assert_eq!(none.1, Vec::<String>::new());
    assert!(first.0 != second.0 && first.0 != none.0);
    // A draft that is not held any more carries nothing.
    assert!(authority.carried(&first.0).is_empty());
    assert_eq!(draft(&mut authority, 4, json!({KEEP: 15})), none.0);
}

#[test]
fn t_fsm_103_a_bundle_that_is_not_read_leaves_the_draft_that_is_held() {
    let temp = Temp::new("import-refused");
    let mut authority = start(&temp);
    let held = draft(&mut authority, 1, json!({KEEP: 15}));
    let refused = import(&mut authority, 2, "{}", json!({KEEP: 20}));
    let problem = "the file is no settings export of Intellect";
    let evidence = json!({"problem": problem});
    let expected = json!({"reason_code": "BUNDLE_NOT_READABLE", "evidence": evidence});
    assert_eq!(refused, expected);
    // A refusal does not repeat the file.
    let long = json!("ü".repeat(1000)).to_string();
    let refused = import(&mut authority, 4, &long, json!({}));
    let problem = refused["evidence"]["problem"].as_str().unwrap();
    assert!(problem.starts_with("the file is no JSON object: "));
    assert_eq!(problem.chars().count(), 300);
    assert_eq!(apply(&mut authority, 3, &held).1, applied(2));
}

/// Scenario 111: nothing goes on after a fault, and no password is asked for it.
#[test]
fn a_halt_refuses_the_check_the_rollback_and_the_import_and_asks_for_no_password() {
    let temp = Temp::new("halted-changes");
    let journal = temp.journal();
    let mut authority = temp.authority(&journal).unwrap();
    foreign_version(&journal, 2, json!({}));
    assert_eq!(change(&mut authority, 1, [(KEEP, 15)])["state"], "REJECTED");
    let halted = halted("journal_append_failures");
    assert_eq!(check_draft(&mut authority, 3, "any"), halted);
    let raise = back_to(1, json!({FULL_PREMIUM: false}), 1);
    assert!(!rollback_asks(&mut authority, 4, &raise));
    let refused = roll_back(&mut authority, 4, raise, Ok(()));
    assert_eq!(refused, (halted.clone(), Value::Null));
    assert_eq!(import(&mut authority, 5, "{}", json!({})), halted);
}

/// 10 §2: the refusal names the command.
#[test]
fn t_cfg_003_a_full_journal_refuses_a_rollback_by_its_own_name() {
    let temp = Temp::new("full-rollback");
    let (journal, go) = gated(&temp);
    let mut authority = temp.authority(&journal).unwrap();
    go.send(()).unwrap();
    change(&mut authority, 1, [(KEEP, 15)]);
    fill(&journal);
    let (_, outcome) = roll_back(&mut authority, 3, back_to(1, json!({}), 2), no_password());
    let evidence = json!({"operation": "config.rollback"});
    let busy = json!({"state": "REJECTED", "reason_code": "JOURNAL_BUSY", "evidence": evidence});
    assert_eq!(outcome, busy);
    assert_eq!(snapshot(&authority)["version"], 2);
    assert!(authority.halt().is_none());
    drop(go);
}

#[test]
fn the_history_shows_every_version_with_its_cause_and_its_lines() {
    let registry = Registry::shipped().unwrap();
    let causes = [
        (ConfigCause::Defaults, "DEFAULTS"),
        (ConfigCause::OwnerEdit, "OWNER_EDIT"),
        (ConfigCause::Update, "UPDATE"),
        (ConfigCause::Rollback, "ROLLBACK"),
        (ConfigCause::Import, "IMPORT"),
    ];
    let mut records = Vec::new();
    for (number, (cause, _)) in (1..).zip(causes) {
        let mut lines = vec![line(KEEP, ["14", "15"]), line("new", ["", r#""0.50""#])];
        lines[1].reason = Some("the update".to_owned());
        let mut record = foreign(number, "", lines);
        let Event::ConfigVersionApplied(event) = &mut record.event else {
            panic!("not a version: {record:?}");
        };
        event.cause = cause;
        records.push((number, record));
    }
    let found = to_value(versions(records, &registry)).unwrap();
    let expected = (1..).zip(causes).map(|(number, (_, cause))| {
        json!({
            "version": number, "cause": cause, "applied_ts_ns": NOW,
            "applied": found["versions"][0]["applied"],
            "changes": [
                {"field": KEEP, "old": 14, "new": 15, "reason": null},
                {"field": "new", "old": null, "new": "0.50", "reason": "the update"},
            ],
        })
    });
    let mut expected: Vec<Value> = expected.collect();
    expected.reverse();
    assert_eq!(found, json!({"versions": expected}));
    // 2026-01-01 00:00 UTC in New York.
    let applied = &found["versions"][0]["applied"];
    assert!(applied.to_string().contains("2025-12-31"), "{applied}");
}

/// `LOST` is refused with `LATE` also by these ways.
#[test]
fn t_cfg_003_a_rollback_is_checked_as_a_whole() {
    let temp = Temp::new("rollback-pair");
    let mut authority = start(&temp);
    change(&mut authority, 1, [(LATE, 40), (LOST, 50)]);
    let back = back_to(1, json!({LATE: 60, LOST: 59}), 2);
    let (_, outcome) = roll_back(&mut authority, 3, back, no_password());
    let problem = "\"Price feed is lost after\" (59 seconds) cannot be shorter than \"Price feed is \
                   late after\" (60 seconds)";
    let problems = json!([{"field": LOST, "problem": problem}]);
    assert_eq!(outcome, rejected(problems));
}
