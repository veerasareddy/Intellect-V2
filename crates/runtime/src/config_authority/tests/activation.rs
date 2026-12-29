//! A value in force and the one that waits for its moment (18 §Activation, 08 §Configuration).

mod account;
mod waiting;

use super::*;
use intellect_core::event::UpdateStateChanged;
use intellect_core::scope::{UnderlyingId, VenueId};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread;
use storage::rebuild::{TableHashes, rebuild};

const STALE: &str = "market.feed_stale_s";
const SESSIONS: &str = "market.option_bar_sessions";
const WINDOW: &str = "instrument.SPX.strike_window";
const SPX: UnderlyingId = UnderlyingId::Spx;
const SPY: UnderlyingId = UnderlyingId::Spy;

/// No setting of this build waits until it is flat yet. In this one `market.feed_stale_s` does, for
/// the whole platform, and the strike window of 18, for its instrument. All are in one section.
pub(super) fn build() -> Build {
    let window = Range {
        min: 5,
        max: Some(60),
        default: Shipped::PerItem(&[("SPX", 20)]),
    };
    let window = entry(
        "instrument.{instrument}.strike_window",
        ValueType::Int(window),
    );
    let mut manifest = MANIFEST.to_vec();
    manifest.push(window);
    for entry in &mut manifest {
        entry.section = "";
        if [STALE, window.id].contains(&entry.id) {
            entry.activation = Activation::NextFlat;
        }
    }
    Build {
        manifest: manifest.leak(),
        ..THIS_BUILD
    }
}

fn start(temp: &Temp) -> ConfigAuthority {
    temp.authority_as(&build(), &temp.journal()).unwrap()
}

/// Every venue is there and agrees, and the simulator has this open.
pub(super) fn seen(open: &[UnderlyingId]) -> Vec<SeenVenue> {
    let venue = |venue, open: &[UnderlyingId]| SeenVenue {
        venue,
        is_used: true,
        agrees: true,
        accounts: vec![Some(open.iter().copied().map(Some).collect())],
    };
    vec![
        venue(VenueId::Ibkr, &[]),
        venue(VenueId::Tastytrade, &[]),
        venue(VenueId::Sim, open),
    ]
}

/// The same as `change`, while this is open.
fn change_while<const N: usize>(
    authority: &mut ConfigAuthority,
    n: u8,
    edits: [(&str, i64); N],
    open: &[UnderlyingId],
) -> Value {
    change_seeing(authority, n, edits, &mut || seen(open))
}

fn change_seeing<const N: usize>(
    authority: &mut ConfigAuthority,
    n: u8,
    edits: [(&str, i64); N],
    see: See<'_>,
) -> Value {
    let hash = saved(authority, n, edits);
    let (apply, back) = (command(n + 1, apply_of(&hash)), Back::default());
    let applied = authority.apply(apply, &back, no_password(), see);
    let (answer, outcome) = told(n + 1, applied);
    assert_eq!(answer, accepted(n + 1));
    outcome
}

const NOTHING_DUE: &str = "nothing is due";
const ASK_AGAIN: &str = "ask again";
const HALTED: &str = "halted";

/// What `activate` gives while this is open: the outcome, or one of the names above.
fn activate_while(authority: &mut ConfigAuthority, open: &[UnderlyingId]) -> Value {
    activate_seeing(authority, &mut || seen(open))
}

fn activate_seeing(authority: &mut ConfigAuthority, see: See<'_>) -> Value {
    match authority.activate(see) {
        Activated::InForce(outcome) => to_value(outcome).unwrap(),
        Activated::NothingDue => NOTHING_DUE.into(),
        Activated::AskAgain => ASK_AGAIN.into(),
        Activated::Halted => HALTED.into(),
    }
}

fn item(field: &str, [in_force, value]: [i64; 2], version: u64, waits_for: &str) -> Value {
    json!({
        "field": field, "in_force": in_force, "value": value, "version": version,
        "waits_for": waits_for,
    })
}

fn waiting(version: u64, items: &[Value]) -> Value {
    let mut outcome = applied(version);
    outcome["waiting"] = json!(items);
    outcome
}

fn took_effect(field: &str, value: i64, version: u64) -> Value {
    let fields = json!([{"field": field, "value": value, "version": version}]);
    json!({"state": "IN_FORCE", "fields": fields})
}

/// What waits. The tables have the same settings as the memory of the authority, and so do the ones
/// that are made from the journal alone.
fn all_waiting(temp: &Temp, authority: &ConfigAuthority) -> Value {
    let stored = temp.reader().configuration().unwrap().unwrap();
    let served = to_value(answer(&stored, authority.manifest, "").unwrap()).unwrap();
    let mut own = snapshot(authority);
    own["values"] = json!(authority.latest.in_force());
    assert_eq!(served, own);

    let folder = temp.0.path().join("rebuilt");
    fs::create_dir(&folder).unwrap();
    let rebuilt = rebuild(&temp.0, &folder).unwrap();
    assert!(rebuilt.tables.iter().all(TableHashes::are_equal));
    fs::remove_dir_all(folder).unwrap();
    served["waiting"].clone()
}

/// The seconds of `market.feed_stale_s` that an entry on SPX is decided by, if there may be one.
fn for_entry(in_force: &InForce) -> Option<u64> {
    let config = in_force.for_entry(VenueId::Sim, SPX)?;
    Some(config.settings().market_feed_stale_s.as_secs())
}

/// The record that puts these fields in force, each with the version that its value is from.
fn activated(temp: &Temp, fields: &[(&str, u64)]) -> (u64, Record) {
    let fields = fields
        .iter()
        .map(|(id, version)| (id.to_string(), *version));
    let fields = ConfigFieldsActivated {
        fields: fields.collect(),
    };
    let found = temp.reader().record_by_key(&fields.key()).unwrap();
    let (seq, record) = found.unwrap();
    assert_eq!(record.event, Event::ConfigFieldsActivated(fields));
    (seq, record)
}

fn lines_of(temp: &Temp, version: u64) -> Vec<ConfigChange> {
    let mut versions = temp.reader().journaled_versions().unwrap().into_iter();
    versions.find(|it| it.number == version).unwrap().changes
}

/// A journal whose thread stands still after every commit until it gets a word.
pub(super) fn gated(temp: &Temp) -> (Arc<JournalWriter>, SyncSender<()>) {
    let (go, word) = sync_channel(8);
    let tell = move |_| {
        let _ = word.recv();
    };
    let journal = JournalWriter::start_telling(&temp.0, CHECKPOINT_THRESHOLD, tell).unwrap();
    (Arc::new(journal), go)
}

/// Hands records over until the journal takes no more, and returns the `seq` of the last one.
pub(super) fn fill(journal: &JournalWriter) -> u64 {
    let append = |number: u32| {
        let build = number.to_string();
        let mut record = foreign(1, "", vec![]);
        record.stream = Stream::System;
        record.idempotency_key = UpdateStateChanged::installed_key(&build);
        record.event = Event::UpdateStateChanged(UpdateStateChanged::Installed { build });
        journal.append(record)
    };
    let taken = (0..).map_while(|number| append(number).ok());
    taken.last().unwrap()
}

#[test]
fn t_cfg_004_a_value_waits_by_its_class_and_never_when_it_is_in_force_already() {
    for (activation, waits_for, in_force) in [
        (Activation::Hot, WaitsFor::Nothing, 6),
        (Activation::NextTrade, WaitsFor::Nothing, 6),
        (Activation::NextFlat, WaitsFor::NextFlat, 5),
        (Activation::Restart, WaitsFor::Restart, 5),
    ] {
        let manifest = [Entry {
            activation,
            ..entry("a", from_0_to_9(Shipped::One(5)))
        }];
        let fields = fields(&manifest, &Defined::default());
        let first = Latest::first(values([("a", 5)]));
        let none = Back::default();
        let edits = check(&fields, &first, &sent([("a", 6)]), &none);
        let edits = edits.edits().unwrap();
        assert_eq!(edits[0].0.waits_for, waits_for);
        let (second, _) = after(&first, edits);
        assert_eq!(second.in_force(), values([("a", in_force)]));
        let back = check(&fields, &second, &sent([("a", 5)]), &none);
        let back = back.edits().unwrap();
        assert_eq!(back[0].0.waits_for, WaitsFor::Nothing);
    }
}

/// 18: a value never takes effect under new exposure.
#[test]
fn t_fsm_235_a_value_takes_effect_with_its_version_when_flat_and_no_entry_comes_between() {
    let temp = Temp::new("flat");
    let mut authority = start(&temp);
    let in_force = authority.in_force();

    let mut looks = Vec::new();
    let outcome = change_seeing(&mut authority, 1, [(STALE, 20), (KEEP, 15)], &mut || {
        looks.push(for_entry(&in_force));
        seen(&[])
    });
    assert_eq!(outcome, applied(2));
    // From the second look on the engine approves no entry, and it sees what came before.
    assert_eq!(looks, [Some(15), None]);
    assert_eq!(for_entry(&in_force), Some(20));
    assert_eq!(all_waiting(&temp, &authority), json!([]));
    let lines = [line(KEEP, ["14", "15"]), line(STALE, ["15", "20"])];
    assert_eq!(lines_of(&temp, 2), lines);

    // An entry on SPY is approved between the first look and the hold.
    let mut looks = Vec::new();
    let outcome = change_seeing(&mut authority, 3, [(STALE, 25)], &mut || {
        looks.push(for_entry(&in_force));
        seen(if looks.len() == 1 { &[] } else { &[SPY] })
    });
    let waits = [item(STALE, [20, 25], 3, "NEXT_FLAT")];
    assert_eq!(outcome, waiting(3, &waits));
    assert_eq!(looks, [Some(20), None]);
    assert_eq!(for_entry(&in_force), Some(20));

    // The same while the value waits. No record is made, and all the same nothing stays held.
    let mut looks = Vec::new();
    let nothing = activate_seeing(&mut authority, &mut || {
        looks.push(for_entry(&in_force));
        seen(if looks.len() == 1 { &[] } else { &[SPY] })
    });
    assert_eq!(nothing, NOTHING_DUE);
    assert_eq!(looks, [Some(20), None]);
    assert_eq!(for_entry(&in_force), Some(20));

    // What is open on SPY is no matter to a setting of SPX, and its hold is none to SPY. Another
    // value of the same draft has a scope of its own, and that one is not flat.
    let mut looks = Vec::new();
    let edits = [(WINDOW, 30), (STALE, 30)];
    let outcome = change_seeing(&mut authority, 5, edits, &mut || {
        looks.push([SPX, SPY].map(|on| in_force.for_entry(VenueId::Sim, on).is_some()));
        seen(&[SPY])
    });
    let waits = [item(STALE, [20, 30], 4, "NEXT_FLAT")];
    assert_eq!(outcome, waiting(4, &waits));
    assert_eq!(looks, [[true, true], [false, true]]);
    assert_eq!(all_waiting(&temp, &authority), json!(waits));
}

/// Several values can be about to take effect, each in a scope of its own.
#[test]
fn t_fsm_235_no_entry_is_approved_in_any_scope_that_is_held() {
    let in_force = InForce::shipped();
    let may_enter = || {
        let on = [SPX, SPY, UnderlyingId::Qqq];
        on.map(|on| in_force.for_entry(VenueId::Sim, on).is_some())
    };
    let held = [SPX, SPY].map(|on| flat::Scope::Instrument(on.into()));
    in_force.hold(held.to_vec());
    assert_eq!(may_enter(), [false, false, true]);
    in_force.hold(Vec::new());
    assert_eq!(may_enter(), [true; 3]);
}

/// The first step of scenario 80.
#[test]
fn t_fsm_236_a_value_that_has_to_wait_is_kept_and_published_beside_the_one_in_force() {
    let temp = Temp::new("waits");
    let mut authority = start(&temp);
    let edits = [(KEEP, 15), (WINDOW, 25), (SESSIONS, 5)];
    let outcome = change_while(&mut authority, 1, edits, &[SPX]);
    let items = [
        item(WINDOW, [20, 25], 2, "NEXT_FLAT"),
        item(SESSIONS, [10, 5], 2, "RESTART"),
    ];
    assert_eq!(outcome, waiting(2, &items));
    assert_eq!(all_waiting(&temp, &authority), json!(items));
    let waits = |waits_for, line| ConfigChange { waits_for, ..line };
    let lines = [
        line(KEEP, ["14", "15"]),
        waits(WaitsFor::NextFlat, line(WINDOW, ["20", "25"])),
        waits(WaitsFor::Restart, line(SESSIONS, ["10", "5"])),
    ];
    assert_eq!(lines_of(&temp, 2), lines);

    // What a receipt of this moment names (REQ-CFG-009).
    let now = authority.in_force().now();
    let settings = now.settings();
    assert_eq!(settings.backups_keep, 15);
    assert_eq!(settings.market_option_bar_sessions, 10);
    assert_eq!(
        now.version(),
        temp.reader().journaled_version().unwrap().unwrap()
    );
    assert_eq!(now.waiting(), [WINDOW, SESSIONS]);

    // The engine sees no venue, so it does not know that nothing is open.
    let outcome = change_seeing(&mut authority, 3, [(STALE, 20)], &mut Vec::new);
    assert_eq!(outcome["waiting"][1], item(STALE, [15, 20], 3, "NEXT_FLAT"));
}

#[test]
fn t_fsm_237_a_waiting_value_takes_effect_once_its_record_is_durable_and_not_before() {
    let temp = Temp::new("activated");
    let (journal, go) = gated(&temp);
    let mut authority = temp.authority_as(&build(), &journal).unwrap();
    let in_force = authority.in_force();
    let stale = || in_force.now().settings().market_feed_stale_s.as_secs();
    go.send(()).unwrap();
    change_while(&mut authority, 1, [(STALE, 20)], &[SPX]);
    assert_eq!(activate_while(&mut authority, &[SPX]), NOTHING_DUE);
    assert_eq!(journal.durable_seq(), 2);

    // The thread of the journal stands still, so the next record is handed over and not durable.
    let outcome = thread::scope(|scope| {
        let activating = scope.spawn(|| activate_while(&mut authority, &[]));
        while journal.hand_over(vec![]).unwrap().start == 3 {
            thread::yield_now();
        }
        assert_eq!((stale(), for_entry(&in_force)), (15, None));
        assert_eq!(journal.durable_seq(), 2);
        drop(go);
        activating.join().unwrap()
    });
    assert_eq!(outcome, took_effect(STALE, 20, 2));
    assert_eq!((stale(), for_entry(&in_force)), (20, Some(20)));
    assert_eq!(all_waiting(&temp, &authority), json!([]));
    assert!(in_force.now().waiting().is_empty());
    assert_eq!(in_force.now().version().number, 2);
    let (seq, record) = activated(&temp, &[(STALE, 2)]);
    assert_eq!((seq, record.stream), (3, Stream::Config));
    assert_eq!((record.causation_id, record.ts_ns), (None, TsNs(NOW)));

    // Nothing waits any more, so nobody is asked and nothing is written.
    assert_eq!(activate_seeing(&mut authority, &mut not_asked), NOTHING_DUE);
    assert_eq!(journal.durable_seq(), 3);
}

#[test]
fn t_fsm_238_after_a_restart_a_value_waits_on_until_it_is_flat() {
    let temp = Temp::new("waits-on");
    let mut authority = start(&temp);
    change_while(&mut authority, 1, [(STALE, 20), (SESSIONS, 5)], &[SPX]);
    // The values above stay those of version 2.
    change_while(&mut authority, 3, [(KEEP, 15)], &[SPX]);
    drop(authority);
    // The first start puts the other value in force, and the second one writes nothing.
    for _ in 0..2 {
        let authority = start(&temp);
        let items = json!([item(STALE, [15, 20], 2, "NEXT_FLAT")]);
        assert_eq!(all_waiting(&temp, &authority), items);
        let now = authority.in_force().now();
        assert_eq!(now.settings().market_feed_stale_s.as_secs(), 15);
        assert_eq!(now.settings().market_option_bar_sessions, 5);
        assert_eq!(authority.recorder.journal.durable_seq(), 4);
    }
    let (seq, record) = activated(&temp, &[(SESSIONS, 2)]);
    assert_eq!((seq, record.causation_id), (4, None));

    let mut authority = start(&temp);
    assert_eq!(activate_while(&mut authority, &[SPX]), NOTHING_DUE);
    let outcome = activate_while(&mut authority, &[]);
    assert_eq!(outcome, took_effect(STALE, 20, 2));
    drop(authority);
    let authority = start(&temp);
    assert_eq!(all_waiting(&temp, &authority), json!([]));
    assert_eq!(authority.recorder.journal.durable_seq(), 5);
}

#[test]
fn t_fsm_239_a_later_change_takes_the_place_of_a_waiting_value() {
    let temp = Temp::new("replaced");
    let mut authority = start(&temp);
    let mut set = |n, value, open: &[UnderlyingId]| {
        let outcome = change_while(&mut authority, n, [(STALE, value)], open);
        assert_eq!(all_waiting(&temp, &authority), outcome["waiting"]);
        outcome
    };
    let waits = |values, version| waiting(version, &[item(STALE, values, version, "NEXT_FLAT")]);
    assert_eq!(set(1, 20, &[SPX]), waits([15, 20], 2));
    assert_eq!(set(3, 25, &[SPX]), waits([15, 25], 3));
    // Back to the value in force.
    assert_eq!(set(5, 15, &[SPX]), applied(4));
    assert_eq!(activate_seeing(&mut authority, &mut not_asked), NOTHING_DUE);

    let mut set = |n, value| change_while(&mut authority, n, [(STALE, value)], &[SPX]);
    assert_eq!(set(7, 20), waits([15, 20], 5));
    let outcome = activate_while(&mut authority, &[]);
    assert_eq!(outcome, took_effect(STALE, 20, 5));
    // The same field again, at once after it took effect.
    let mut set = |n, value| change_while(&mut authority, n, [(STALE, value)], &[SPX]);
    assert_eq!(set(9, 30), waits([20, 30], 6));
    assert_eq!(set(11, 35), waits([20, 35], 7));
    let outcome = activate_while(&mut authority, &[]);
    assert_eq!(outcome, took_effect(STALE, 35, 7));
    assert_eq!(all_waiting(&temp, &authority), json!([]));

    use WaitsFor::{NextFlat, Nothing};
    for (version, values, waits_for, old_was_waiting) in [
        (2, ["15", "20"], NextFlat, false),
        (3, ["20", "25"], NextFlat, true),
        (4, ["25", "15"], Nothing, true),
        (5, ["15", "20"], NextFlat, false),
        (6, ["20", "30"], NextFlat, false),
        (7, ["30", "35"], NextFlat, true),
    ] {
        let expected = ConfigChange {
            waits_for,
            old_was_waiting,
            ..line(STALE, values)
        };
        assert_eq!(lines_of(&temp, version), [expected], "{version}");
    }
    assert_eq!(activated(&temp, &[(STALE, 5)]).0, 6);
    assert_eq!(activated(&temp, &[(STALE, 7)]).0, 9);
}

/// Several fields of several versions take effect with one record, each when its own scope is flat.
/// What waits for a start is none of them.
#[test]
fn t_fsm_237_every_value_whose_scope_is_flat_takes_effect_and_the_others_wait_on() {
    let temp = Temp::new("scopes");
    let mut authority = start(&temp);
    change_while(&mut authority, 1, [(WINDOW, 25), (SESSIONS, 5)], &[SPX]);
    change_while(&mut authority, 3, [(STALE, 20)], &[SPX]);
    let outcome = activate_while(&mut authority, &[SPY]);
    assert_eq!(outcome, took_effect(WINDOW, 25, 2));
    let for_a_start = item(SESSIONS, [10, 5], 2, "RESTART");
    let items = json!([item(STALE, [15, 20], 3, "NEXT_FLAT"), for_a_start]);
    assert_eq!(all_waiting(&temp, &authority), items);

    change_while(&mut authority, 5, [(WINDOW, 30)], &[SPX]);
    let outcome = activate_while(&mut authority, &[]);
    let mut expected = took_effect(WINDOW, 30, 4);
    expected["fields"]
        .as_array_mut()
        .unwrap()
        .push(took_effect(STALE, 20, 3)["fields"][0].clone());
    assert_eq!(outcome, expected);
    activated(&temp, &[(WINDOW, 4), (STALE, 3)]);
    assert_eq!(all_waiting(&temp, &authority), json!([for_a_start]));
}

/// 10 §2: a full queue refuses one item, and the journal goes on.
#[test]
fn a_full_journal_refuses_one_change_and_the_authority_goes_on() {
    let temp = Temp::new("full");
    let (journal, go) = gated(&temp);
    let mut authority = temp.authority_as(&build(), &journal).unwrap();
    let in_force = authority.in_force();
    go.send(()).unwrap();
    change_while(&mut authority, 1, [(STALE, 20)], &[SPX]);
    let last = fill(&journal);

    let outcome = change_while(&mut authority, 3, [(KEEP, 15), (STALE, 25)], &[]);
    let busy = json!({
        "state": "REJECTED",
        "reason_code": "JOURNAL_BUSY",
        "evidence": {"operation": "config.apply"},
    });
    assert_eq!(outcome, busy);
    assert_eq!(activate_while(&mut authority, &[]), ASK_AGAIN);
    // Nothing is halted or held, and what waited waits on.
    assert!(authority.halt().is_none());
    assert_eq!(for_entry(&in_force), Some(15));
    let items = json!([item(STALE, [15, 20], 2, "NEXT_FLAT")]);
    assert_eq!(
        snapshot(&authority),
        json!({"version": 2, "waiting": items})
    );

    drop(go);
    journal.wait_durable(last).unwrap();
    assert_eq!(
        activate_while(&mut authority, &[]),
        took_effect(STALE, 20, 2)
    );
    let outcome = change_while(&mut authority, 5, [(KEEP, 15), (STALE, 25)], &[]);
    assert_eq!(outcome, applied(3));
    assert_eq!(all_waiting(&temp, &authority), json!([]));
}

/// A restart shows whether the record is stored. Until then the values before it are in force, and
/// no entry is approved in a scope where the new one may take effect.
#[test]
fn a_value_whose_record_is_not_confirmed_is_not_in_force_and_no_entry_follows_it() {
    let temp = Temp::new("not-confirmed");
    let journal = temp.journal();
    let mut authority = temp.authority_as(&build(), &journal).unwrap();
    // Somebody else takes the number 2, so the transaction of the authority's own fails.
    let body = body(&authority.latest.values);
    let seq = journal.append(foreign(2, &body, vec![])).unwrap();
    journal.wait_durable(seq).unwrap();
    let outcome = change_while(&mut authority, 1, [(STALE, 20)], &[]);
    assert_eq!(outcome["reason_code"], "HALTED_RESUME_REQUIRED");
    let in_force = authority.in_force();
    assert_eq!(in_force.now().settings().market_feed_stale_s.as_secs(), 15);
    assert_eq!(for_entry(&in_force), None);
    assert_eq!(activate_seeing(&mut authority, &mut not_asked), HALTED);
    drop((authority, journal));

    let temp = Temp::new("not-confirmed-later");
    let journal = temp.journal();
    let mut authority = temp.authority_as(&build(), &journal).unwrap();
    change_while(&mut authority, 1, [(STALE, 20)], &[SPX]);
    // Here somebody else has put the value in force.
    let mut record = foreign(1, "", vec![]);
    let fields = [(STALE.to_owned(), 2)].into();
    record.event = Event::ConfigFieldsActivated(ConfigFieldsActivated { fields });
    let seq = journal.append(record).unwrap();
    journal.wait_durable(seq).unwrap();
    assert_eq!(activate_while(&mut authority, &[]), HALTED);
    // It asks for nothing more, although the value waits and its scope is flat.
    assert_eq!(activate_seeing(&mut authority, &mut not_asked), HALTED);
    assert!(authority.halt().is_some());
    let in_force = authority.in_force();
    assert_eq!(in_force.now().settings().market_feed_stale_s.as_secs(), 15);
    assert_eq!(for_entry(&in_force), None);
    assert_eq!(snapshot(&authority)["waiting"][0]["value"], 20);
}

/// 04 §6: the engine is HALTED then, and the values in force stay.
#[test]
fn a_start_that_cannot_journal_what_takes_effect_is_an_error_and_the_value_waits_on() {
    let temp = Temp::new("start-stopped");
    let mut authority = start(&temp);
    change_while(&mut authority, 1, [(SESSIONS, 5)], &[]);
    drop(authority);
    let journal = temp.journal();
    journal.shutdown().unwrap();
    let error = temp.authority_as(&build(), &journal).err().unwrap();
    assert!(matches!(error, StartError::Fault(Fault::Journal(_))));
    drop(journal);
    let stored = temp.reader().configuration().unwrap().unwrap();
    assert_eq!(stored.waiting[0].field, SESSIONS);
    let authority = start(&temp);
    assert_eq!(all_waiting(&temp, &authority), json!([]));
}

/// Scenario 81, its draft: only the commands of the mode write these fields (REQ-A-005).
#[test]
fn t_fsm_103_a_draft_with_a_field_of_the_mode_is_refused_whole() {
    // The manifest has the first one, so it is not refused because it is unknown.
    let mut manifest = MANIFEST.to_vec();
    manifest.push(entry(MODE_FIELDS[0], from_0_to_9(Shipped::One(5))));
    let build = Build {
        manifest: manifest.leak(),
        ..THIS_BUILD
    };
    let temp = Temp::new("mode");
    let mut authority = temp.authority_as(&build, &temp.journal()).unwrap();
    let written = [
        "mode.environment",
        "mode.dry_run.paper",
        "mode.dry_run.live",
        "mode.manual_route.paper",
        "mode.manual_route.live",
    ];
    assert_eq!(MODE_FIELDS, written);
    let problem = "a command of its own switches it, and never a saved setting";
    for (n, field) in (1..).step_by(2).zip(written) {
        let outcome = change(&mut authority, n, [(KEEP, 15), (field, 1)]);
        let problems = json!([{"field": field, "problem": problem}]);
        assert_eq!(outcome, rejected(problems));
        assert_eq!(authority.recorder.journal.durable_seq(), 1);
    }
}
