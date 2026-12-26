//! What is evaluated and subscribed is that of the definitions that are ACTIVE, and of nothing
//! else: after thousands of commands in any order, and after a crash at every record (12 §9.8).

use super::*;
use intellect_core::event::PlanActivated;
use intellect_core::market_types::SeriesKey;
use intellect_core::rule::TimeFrame;
use intellect_core::scope::InstrumentId;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
use trading::signal::plan::{Derived, Job, Subscription};

const SPY_PUT: &str = "spy_move_put_5m";

/// The sets as texts. The depth of the history is judged where it is made.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Sets {
    jobs: BTreeSet<String>,
    subscriptions: BTreeSet<String>,
    history: BTreeSet<String>,
    cooldowns: BTreeSet<String>,
}

fn subscription(it: &Subscription) -> String {
    match it {
        Subscription::Series(series) => series.to_string(),
        Subscription::Chain(underlying) => format!("options of {underlying}"),
    }
}

/// Its spelling in a body.
fn spelled(time_frame: TimeFrame) -> String {
    let spelled = serde_json::to_value(time_frame).unwrap();
    spelled.as_str().unwrap().to_owned()
}

fn sets(derived: &Derived) -> Sets {
    let jobs = derived.jobs.iter().map(|job| match job {
        Job::Judge {
            scanner,
            version,
            at: (of, time_frame),
        } => {
            let (of, time_frame) = (subscription(of), spelled(*time_frame));
            format!("{scanner} {version} on {of} {time_frame}")
        }
        Job::Hear {
            strategy,
            version,
            scanner,
        } => format!("{strategy} {version} hears {scanner}"),
    });
    let history = derived.history.keys();
    let history =
        history.map(|(of, time_frame)| format!("{} {}", subscription(of), spelled(*time_frame)));
    Sets {
        jobs: jobs.collect(),
        subscriptions: derived.subscriptions.iter().map(subscription).collect(),
        history: history.collect(),
        cooldowns: derived.cooldowns.iter().map(ToString::to_string).collect(),
    }
}

/// Every condition of a tree in written order: what it looks at and its time frame.
fn conditions(tree: &Value, on: &str, found: &mut Vec<(String, String)>) {
    for member in tree["members"].as_array().into_iter().flatten() {
        if member.get("group").is_some() {
            conditions(member, on, found);
            continue;
        }
        let of = match member["look_at"].as_str().unwrap() {
            "OPTION_STRIKE" => format!("options of {on}"),
            instrument => instrument.to_owned(),
        };
        let time_frame = member["time_frame"].as_str().unwrap();
        found.push((of, time_frame.to_owned()));
    }
}

/// Reads what the definitions need from their stored bodies alone, by the words of 12 §2, §4 and
/// §9.8. It shares nothing with the plan.
fn needed(desk: &Desk, held: &[ContractId]) -> Sets {
    let mut sets = Sets::default();
    for contract in held {
        let underlying = contract.underlying().to_string();
        sets.subscriptions
            .extend([contract.to_string(), underlying]);
    }
    let all: Vec<_> = desk.own.registry().all().collect();
    let body = |one: &Definition| -> Value {
        serde_json::from_str(&one.in_force().unwrap().body).unwrap()
    };
    let version = |one: &Definition| one.in_force().unwrap().version;
    let length = |spelled: &str| {
        let time_frame: TimeFrame = serde_json::from_value(json!(spelled)).unwrap();
        time_frame.seconds()
    };
    for one in all.iter().filter(|one| one.state == Active) {
        let (id, own) = (one.id.to_string(), body(one));
        let mut reads = Vec::new();
        if let DefinitionId::Scanner(_) = one.id {
            let on = own["instrument"].as_str().unwrap();
            conditions(&own["condition"], on, &mut reads);
            // The first of those with the smallest time frame.
            let (of, time_frame) = reads.iter().min_by_key(|(_, it)| length(it)).unwrap();
            let job = format!("{id} {} on {of} {time_frame}", version(one));
            sets.jobs.insert(job);
            sets.subscriptions.insert(on.to_owned());
        } else {
            let listed = own["scanner_ids"].as_array().unwrap();
            let heard = all.iter().filter(|it| {
                let named = listed.contains(&json!(it.id.to_string()));
                named && it.state == Active && {
                    let side = &body(it)["direction"];
                    own["direction"] == "BOTH" || own["direction"] == *side
                }
            });
            let heard: Vec<_> = heard.collect();
            for scanner in &heard {
                let job = format!("{id} {} hears {}", version(one), scanner.id);
                sets.jobs.insert(job);
                let on = body(scanner)["instrument"].as_str().unwrap().to_owned();
                for gate in [
                    &own["only_if"]["call"],
                    &own["only_if"]["put"],
                    &own["confirm"],
                ] {
                    conditions(&gate["condition"], &on, &mut reads);
                }
                if own["confirm"]["preset"] != "OFF" {
                    reads.push((format!("options of {on}"), "2m".to_owned()));
                }
                let chain = format!("options of {on}");
                sets.subscriptions.extend([chain, on]);
                if own["target_pct_by_vix"] != json!({}) {
                    sets.subscriptions.insert("VIX".to_owned());
                }
            }
            if heard.is_empty() {
                continue;
            }
        }
        sets.cooldowns.insert(id);
        for (of, time_frame) in reads {
            sets.history.insert(format!("{of} {time_frame}"));
            sets.subscriptions.insert(of);
        }
    }
    sets
}

/// The same numbers in every run (xorshift).
pub(super) struct Dice(pub(super) u64);

impl Dice {
    pub(super) fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 >> 33).unwrap() % sides
    }

    pub(super) fn one_of<'a, T>(&mut self, all: &'a [T]) -> &'a T {
        &all[self.roll(all.len())]
    }
}

/// Changes the body of a scanner or a strategy in one or more places. Not every change can be
/// applied.
pub(super) fn shake(body: &mut Value, scanners: &[String], dice: &mut Dice) {
    let level = |look_at: &str, time_frame: &str| {
        json!({"type": "price_level", "look_at": look_at, "time_frame": time_frame,
            "relation": "above", "level": "10"})
    };
    if body["kind"] == "SCANNER" {
        body["cooldown_seconds"] = json!(60 + dice.roll(1_000));
        if dice.roll(2) == 0 {
            body["instrument"] = json!(dice.one_of(&["SPX", "SPX", "SPX", "SPY", "QQQ"]));
            body["direction"] = json!(dice.one_of(&["CALL", "PUT"]));
        }
        let mut members = Vec::new();
        for _ in 0..=dice.roll(3) {
            let look_at = dice.one_of(&["SPX", "SPY", "QQQ", "OPTION_STRIKE", "OPTION_STRIKE"]);
            // Seldom, or somebody always needs the VIX.
            let look_at = if dice.roll(20) == 0 { "VIX" } else { *look_at };
            members.push(level(look_at, dice.one_of(&["2m", "5m", "15m"])));
        }
        let of_strikes = members.iter().any(|it| it["look_at"] == "OPTION_STRIKE");
        let filter = [("price_min", "2.50"), ("price_max", "5.00")];
        for (field, value) in filter
            .into_iter()
            .chain([("delta_min", "0.10"), ("delta_max", "0.70")])
        {
            body[field] = if of_strikes {
                json!(value)
            } else {
                Value::Null
            };
        }
        body["condition"] = json!({"group": "ALL", "members": members});
        return;
    }
    let mut own = Vec::new();
    let named = if scanners.is_empty() { 0 } else { dice.roll(5) };
    for _ in 0..named {
        own.push(dice.one_of(scanners).clone());
    }
    own.dedup();
    body["scanner_ids"] = json!(own);
    body["instrument"] = Value::Null;
    let direction = *dice.one_of(&["BOTH", "BOTH", "CALL", "PUT"]);
    body["direction"] = json!(direction);
    for (field, side) in [("call", "CALL"), ("put", "PUT")] {
        body["only_if"][field] = if direction != "BOTH" && direction != side {
            Value::Null
        } else if dice.roll(3) == 0 {
            let on = dice.one_of(&["SPX", "SPX", "QQQ", "QQQ", "VIX"]);
            let tree = json!({"group": "ALL", "members": [level(on, "1h")]});
            json!({"preset": "CUSTOM", "condition": tree})
        } else {
            json!({"preset": "OFF", "condition": null})
        };
    }
    let targets = [json!({}), json!({"from_25": "0.40"})];
    body["target_pct_by_vix"] = dice.one_of(&targets).clone();
}

/// What the threads that evaluate have seen: the jobs of each plan by its number.
type Seen = BTreeMap<u64, BTreeSet<String>>;

/// Takes the plan that is offered as an evaluation does, and works with that one to the end.
fn evaluate(offered: &Mutex<Arc<Plan>>, ended: &AtomicBool) -> Seen {
    let mut seen = Seen::new();
    let mut last = 0;
    while !ended.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_micros(200));
        let plan = Arc::clone(&offered.lock().unwrap());
        let Some(activated) = plan.activated() else {
            continue;
        };
        assert!(activated.plan_epoch >= last, "an older plan came back");
        last = activated.plan_epoch;
        let runs = |id: DefinitionId, version| {
            let mut members = activated.members.iter();
            members.any(|it| !it.paused && it.id == id && it.version == version)
        };
        let jobs = plan.derived([]).jobs;
        let mut judged = HashSet::new();
        for job in &jobs {
            if let Job::Judge {
                scanner, version, ..
            } = job
            {
                assert!(runs(DefinitionId::Scanner(scanner.clone()), *version));
                judged.insert(scanner.clone());
            }
        }
        for own in plan.strategies() {
            let it = &own.strategy;
            assert!(runs(DefinitionId::Strategy(it.id.clone()), it.version));
        }
        for job in &jobs {
            if let Job::Hear { scanner, .. } = job {
                assert!(judged.contains(scanner));
            }
        }
        let jobs = sets(&Derived {
            jobs,
            ..Derived::default()
        });
        let before = seen.insert(last, jobs.jobs.clone());
        assert!(before.is_none_or(|before| before == jobs.jobs));
    }
    seen
}

/// REQ-STU-018. Three threads evaluate meanwhile. What each of them saw of a plan is what the
/// definitions said when that plan was activated, so none of them ever saw two plans in one.
#[test]
fn t_stu_013_t_stu_016_after_thousands_of_commands_the_sets_are_those_of_the_definitions() {
    let mut desk = Desk::new("walk");
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let offered = Mutex::new(Arc::clone(desk.own.plan()));
    let ended = AtomicBool::new(false);
    let mut activated = Seen::new();
    let mut accepted = BTreeMap::new();
    let (mut heard, mut without_vix) = (0, 0);
    let contracts: [ContractId; 2] = [
        "SPXW:SPX:20260102:5900:C".parse().unwrap(),
        "SPY:SPY:20260102:590:P".parse().unwrap(),
    ];
    let (mut desk, seen) = thread::scope(|threads| {
        // The threads end also when a check below fails.
        struct End<'a>(&'a AtomicBool);
        impl Drop for End<'_> {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Relaxed);
            }
        }
        let end = End(&ended);
        let readers = [(); 3].map(|()| threads.spawn(|| evaluate(&offered, &ended)));
        for step in 1..=2_000 {
            let all: Vec<_> = desk.own.registry().all().collect();
            let ids = |fits: &dyn Fn(&Definition) -> bool| -> Vec<String> {
                let fitting = all.iter().filter(|one| fits(one));
                fitting.map(|one| one.id.to_string()).collect()
            };
            let live = ids(&|one| one.state != Archived);
            let is_scanner = |one: &Definition| matches!(one.id, DefinitionId::Scanner(_));
            // A strategy can only be applied with these.
            let scanners = ids(&|one| one.in_force().is_some() && is_scanner(one));
            let any = ids(&|_| true);
            // Room for each kind by itself. Nothing holds a strategy back from its archive, so the
            // scanners would take every place.
            let has_room = |of_scanners: bool| {
                let same =
                    |one: &&&Definition| one.state != Archived && is_scanner(one) == of_scanners;
                all.iter().filter(same).count() < 6
            };
            let has_room_for = |id: &str| has_room(is_scanner(desk.one(id)));
            let what = if live.len() < 4 { 0 } else { dice.roll(13) };
            let name = match what {
                0 => {
                    let templates = [CALL, PUT, SPY_PUT, BOTH, BOTH, BOTH];
                    let asked = *dice.one_of(&templates);
                    let made = has_room(asked != BOTH) && desk.create(template(asked)).is_ok();
                    made.then_some("create")
                }
                1..=3 => {
                    let id = dice.one_of(&live).clone();
                    desk.change(&id, |body| shake(body, &scanners, &mut dice));
                    desk.apply(&id).is_ok().then_some("apply")
                }
                4 => {
                    let id = dice.one_of(&live).clone();
                    desk.change(&id, |body| shake(body, &scanners, &mut dice));
                    Some("edit")
                }
                5 => {
                    let waits = ids(&|one| one.draft().is_some());
                    let id = waits.first().cloned();
                    id.and_then(|id| desk.apply(&id).is_ok().then_some("apply"))
                }
                6 => desk.pause(dice.one_of(&any)).is_ok().then_some("pause"),
                7 | 8 => desk.resume(dice.one_of(&any)).is_ok().then_some("resume"),
                9 => desk.archive(dice.one_of(&any)).is_ok().then_some("archive"),
                10 => {
                    let gone = ids(&|one| one.state == Archived && has_room(is_scanner(one)));
                    let id = (!gone.is_empty()).then(|| dice.one_of(&gone).clone());
                    id.and_then(|id| desk.restore(&id, Ok(())).is_ok().then_some("restore"))
                }
                11 => {
                    let id = dice.one_of(&live).clone();
                    let made = has_room_for(&id) && desk.duplicate(&id).is_ok();
                    made.then_some("duplicate")
                }
                _ => desk
                    .discard(dice.one_of(&live))
                    .is_ok()
                    .then_some("discard"),
            };
            if let Some(name) = name {
                *accepted.entry(name).or_insert(0) += 1;
            }
            let held = &contracts[..dice.roll(3)];
            let plan = desk.own.plan();
            let expected = needed(&desk, held);
            if expected.jobs.iter().any(|job| job.contains(" hears ")) {
                heard += 1;
                without_vix += usize::from(!expected.subscriptions.contains("VIX"));
            }
            assert_eq!(sets(&plan.derived(held)), expected, "{step}");
            if let Some(PlanActivated { plan_epoch, .. }) = plan.activated() {
                let jobs = needed(&desk, &[]).jobs;
                let before = activated.insert(*plan_epoch, jobs.clone());
                assert!(before.is_none_or(|before| before == jobs));
            }
            *offered.lock().unwrap() = Arc::clone(plan);

            if step % 100 == 0 {
                let registry = desk.own.registry().clone();
                let derived = desk.own.plan().derived([]);
                let count = desk.records().len();
                desk = desk.restarted();
                assert_eq!(desk.own.registry(), &registry);
                assert_eq!(desk.own.plan().derived([]), derived);
                assert_eq!(desk.own.set_aside(), []);
                assert_eq!(desk.records().len(), count);
            }
        }
        drop(end);
        (desk, readers.map(|reader| reader.join().unwrap()))
    });
    // Enough of everything has happened.
    assert_eq!(accepted.len(), 9, "{accepted:?}");
    assert!(accepted.values().all(|count| *count >= 10), "{accepted:?}");
    // Also of strategies that hear somebody, and of those while nobody needs the VIX.
    assert!(heard > 1_000 && without_vix > 100, "{heard} {without_vix}");
    for seen in seen {
        assert!(seen.len() > 50, "{}", seen.len());
        for (epoch, jobs) in seen {
            assert_eq!(activated.get(&epoch), Some(&jobs), "{epoch}");
        }
    }

    // Without one that is ACTIVE nothing is left.
    let all = desk.own.registry().all();
    let mut all: Vec<_> = all.filter(|one| one.state != Archived).collect();
    // The strategies first: a scanner that one of them names cannot go.
    all.sort_by_key(|one| matches!(one.id, DefinitionId::Scanner(_)));
    let all: Vec<_> = all.iter().map(|one| one.id.to_string()).collect();
    for id in all {
        desk.archive(&id).unwrap();
    }
    assert_eq!(desk.own.plan().derived([]), Derived::default());
}

/// REQ-STU-018: what comes and goes leaves the sets as they were.
#[test]
fn t_stu_016_a_scanner_that_is_made_and_archived_leaves_nothing_behind() {
    let mut desk = with_a_strategy("come-and-go");
    let before = desk.own.plan().derived([]);
    let spy = Subscription::Series(SeriesKey::Instrument(InstrumentId::Spy));
    assert!(!before.subscriptions.contains(&spy));
    let mut epoch = desk.own.plan().activated().unwrap().plan_epoch;
    for _ in 0..50 {
        let [first, second] = [(); 2].map(|()| desk.made(template(SPY_PUT)));
        desk.put_in_force(&first);
        desk.put_in_force(&second);
        let with = |desk: &Desk| desk.own.plan().derived([]).subscriptions.contains(&spy);
        assert!(with(&desk));
        // The second one still needs it.
        desk.archive(&first).unwrap();
        assert!(with(&desk));
        desk.archive(&second).unwrap();
        assert_eq!(desk.own.plan().derived([]), before);
        let next = desk.own.plan().activated().unwrap().plan_epoch;
        assert_eq!(next, epoch + 4);
        epoch = next;
    }
}

/// Every kind of record that a definition can leave, in an order in which an owner could cause it.
fn a_life() -> Vec<Record> {
    let mut desk = with_a_strategy("life");
    let other = |body: &mut Value| body["cooldown_seconds"] = json!(90);
    desk.change(CALL, other);
    desk.put_in_force(CALL);
    desk.pause(PUT).unwrap();
    desk.resume(PUT).unwrap();
    desk.pause(BOTH).unwrap();
    desk.change(BOTH, |body| body["cooldown_minutes"] = json!(20));
    desk.put_in_force(BOTH);
    desk.resume(BOTH).unwrap();
    desk.archive(CALL).unwrap_err();
    desk.rename(PUT, "Mine").unwrap();
    desk.change(PUT, other);
    desk.discard(PUT).unwrap();
    desk.archive(BOTH).unwrap();
    desk.archive(CALL).unwrap();
    desk.restore(CALL, Ok(())).unwrap();
    desk.put_in_force(CALL);
    desk.pause(CALL).unwrap();
    desk.archive(CALL).unwrap();
    desk.records()
}

/// The journal can end after any record when a disk is damaged, also between two that are one item.
/// The states count, the plan that follows from them is activated before anything can ask for it,
/// and what ran and is archived is refused by name (08 T-FSM-206).
#[test]
fn t_fsm_206_after_a_crash_at_any_record_the_states_and_the_plan_agree() {
    let life = a_life();
    let mut kinds: Vec<_> = life.iter().map(|it| it.event.event_type()).collect();
    kinds.dedup();
    assert!(life.len() > 30 && kinds.len() > 11, "{kinds:?}");
    let mut repaired = 0;
    let mut refused = 0;
    for ends in 0..=life.len() {
        let stored = &life[..ends];
        let mut states = Registry::default();
        for record in stored {
            states.learn(record.ts_ns, &record.event).unwrap();
        }
        let last = states.plan().cloned();
        let desk = Desk::with(&format!("crash-{ends}"), stored);

        // No state and no version is another one, and the plan says what they say.
        let shown: Vec<_> = desk.own.registry().all().collect();
        assert_eq!(shown, states.all().collect::<Vec<_>>());
        let in_force = shown.iter().filter_map(|one| Some((one, one.in_force()?)));
        let members = in_force.map(|(one, applied)| {
            json!([
                one.id.to_string(),
                applied.version.get(),
                one.state == Paused
            ])
        });
        assert_eq!(desk.members(), members.collect::<Value>(), "{ends}");
        assert_eq!(desk.own.plan().activated(), desk.own.registry().plan());
        assert_eq!(sets(&desk.own.plan().derived([])), needed(&desk, &[]));
        assert_eq!(desk.own.set_aside(), []);

        let records = desk.records();
        let (old, new) = records.split_at(ends);
        assert_eq!(old, stored);
        if let Some((plan, before)) = new.split_last() {
            repaired += 1;
            let Event::PlanActivated(plan) = &plan.event else {
                panic!("{plan:?}");
            };
            assert_eq!(plan.plan_epoch, last.map_or(0, |last| last.plan_epoch) + 1);
            assert!(new.iter().all(|it| it.causation_id.is_none()));
            assert!(
                new.iter()
                    .all(|it| it.idempotency_key == new[0].idempotency_key)
            );
            for record in before {
                refused += 1;
                let Event::DefinitionRefused(it) = &record.event else {
                    panic!("{record:?}");
                };
                assert_eq!(it.command, LifecycleCommand::Engine);
                assert_eq!(it.reason.code, ReasonCode::DefinitionArchived);
                assert!(it.reason.fits_schema());
                assert_eq!(desk.stands(&it.id.to_string()).0, Archived);
            }
        }
        // Between two items there is nothing to repair.
        let of = |record: &Record| record.idempotency_key;
        let whole = life.get(ends).map(of) != stored.last().map(of);
        assert!(!whole || new.is_empty(), "{ends}");
        // The next start finds nothing more to do.
        let desk = desk.restarted();
        assert_eq!(desk.records(), records);
    }
    // Six applies, three pauses, two resumes and three archives have a plan as their second record.
    // Two of those that were archived ran until then, and the third was paused.
    assert_eq!((repaired, refused), (14, 2));
}
