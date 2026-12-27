//! The commands as the page sends them, in any order. What runs is what the records say, a page that
//! follows the topic shows what the list shows, and a restart changes nothing.

use super::derived::{Dice, shake};
use super::start::rewritten;
use super::*;
use crate::engine::tests::{Temp, call, clock, command as line, on_the_definitions, send, start};
use crate::engine::{Engine, Subscription};
use api::ops::transport::Topic;
use intellect_core::enums::DefinitionState::Draft;
use std::collections::BTreeMap;

const SPY_PUT: &str = "spy_move_put_5m";

/// One definition as its records alone tell it.
struct Told {
    name: String,
    is_strategy: bool,
    state: DefinitionState,
    current: u32,
    applied: Option<u32>,
}

/// Reads the records by the words of 12 §9.1 and §9.3. It shares nothing with the registry.
fn told_by(records: &[Record]) -> BTreeMap<String, Told> {
    let mut all = BTreeMap::new();
    for record in records {
        let mut change = |id: &DefinitionId, change: &dyn Fn(&mut Told)| {
            change(all.get_mut(&id.to_string()).unwrap());
        };
        match &record.event {
            Event::DefinitionCreated(it) => {
                let new = Told {
                    name: it.name.clone(),
                    is_strategy: matches!(it.id, DefinitionId::Strategy(_)),
                    state: Draft,
                    current: 0,
                    applied: None,
                };
                assert!(all.insert(it.id.to_string(), new).is_none());
            }
            Event::DefinitionDraftSaved(DefinitionDraftSaved(saved)) => {
                change(&saved.id, &|one| one.current = saved.version.get());
            }
            Event::DefinitionDraftDiscarded(it) => {
                change(&it.id, &|one| one.current = one.applied.unwrap());
            }
            Event::DefinitionRenamed(it) => change(&it.id, &|one| one.name.clone_from(&it.name)),
            Event::DefinitionApplied(it) => change(&it.saved.id, &|one| {
                one.current = it.saved.version.get();
                one.applied = Some(one.current);
                if one.state == Draft {
                    one.state = Active;
                }
            }),
            Event::DefinitionPaused(it) => change(&it.id, &|one| one.state = Paused),
            Event::DefinitionResumed(it) => change(&it.id, &|one| one.state = Active),
            Event::DefinitionArchived(it) => change(&it.id, &|one| one.state = Archived),
            Event::DefinitionRestored(it) => change(&it.id, &|one| one.state = Draft),
            _ => {}
        }
    }
    all
}

/// The rows by their ids, with what a delta tells too.
type Rows = BTreeMap<String, Value>;

const IN_BOTH: [&str; 6] = [
    "name",
    "state",
    "version",
    "draft_version",
    "live_approved",
    "open_trades",
];

fn listed(list: &Value) -> Rows {
    let rows = list["definitions"].as_array().unwrap().iter();
    let rows = rows.map(|row| {
        assert_eq!(row["problem"], Value::Null, "{row}");
        let fields = IN_BOTH.map(|field| (field.to_owned(), row[field].clone()));
        (
            row["id"].as_str().unwrap().to_owned(),
            fields.into_iter().collect(),
        )
    });
    rows.collect()
}

/// An engine and a page that has the Studio open.
struct Walk {
    engine: Engine,
    temp: Temp,
    topic: Subscription,
    /// What the page has made of the snapshot and of every delta since.
    page: Rows,
    seq: u64,
    sent: u32,
    records: usize,
    dice: Dice,
    accepted: BTreeMap<&'static str, u32>,
}

impl Walk {
    fn new(test: &str, seed: u64) -> Self {
        let temp = Temp::new(test);
        let engine = start(&temp, seed, clock()).unwrap();
        let topic = engine.subscribe(Topic::Studio).unwrap();
        let mut walk = Self {
            engine,
            temp,
            topic,
            page: Rows::new(),
            seq: 0,
            sent: 0,
            records: 0,
            dice: Dice(seed),
            accepted: BTreeMap::new(),
        };
        walk.reads_the_snapshot();
        walk.records = walk.all_records().len();
        walk
    }

    fn next(&self) -> Option<Value> {
        let next = self.topic.messages.try_recv().ok()?;
        Some(serde_json::from_str(&next).unwrap())
    }

    fn reads_the_snapshot(&mut self) {
        let snapshot = self.next().unwrap();
        assert_eq!(snapshot["kind"], "snapshot");
        (self.page, self.seq) = (listed(&snapshot["data"]), snapshot["seq"].as_u64().unwrap());
    }

    fn all_records(&self) -> Vec<Record> {
        let reader = Reader::open(&self.temp.0).unwrap();
        let records = reader.config_records().unwrap().into_iter();
        records.map(|(_, record)| record).collect()
    }

    /// The page takes each delta as it comes. Gives the states that they told.
    fn follow(&mut self) -> Vec<String> {
        let mut states = Vec::new();
        while let Some(message) = self.next() {
            self.seq += 1;
            assert_eq!(
                (&message["kind"], &message["seq"]),
                (&json!("delta"), &json!(self.seq))
            );
            let told = &message["data"];
            let state = told["state"].as_str().unwrap().to_owned();
            let id = told["id"].as_str().unwrap();
            let row = self.page.entry(id.to_owned()).or_insert_with(|| json!({}));
            for field in IN_BOTH {
                match told.get(field) {
                    // An apply ends the draft, and what is paused stays so (19 §5).
                    None if state == "APPLIED" && field == "draft_version" => {
                        row[field] = Value::Null;
                    }
                    None if state == "APPLIED" && field == "open_trades" => {}
                    Some(_) if state == "APPLIED" && field == "state" => {
                        if row[field] == "DRAFT" {
                            row[field] = json!("ACTIVE");
                        }
                    }
                    _ if field == "state" && state == "RENAMED" => {}
                    // These two say what became of a command, and change nothing.
                    _ if ["REJECTED", "VALIDATED"].contains(&state.as_str()) => {
                        let is_same =
                            field == "state" || told.get(field).is_none_or(|it| *it == row[field]);
                        assert!(is_same, "{told} {row}");
                    }
                    Some(value) => row[field] = value.clone(),
                    None => panic!("{field} is not told: {told}"),
                }
            }
            states.push(state);
        }
        states
    }

    /// Sends the line of a command and checks everything that must hold after it.
    fn does(&mut self, what: &'static str, line: &str) -> bool {
        let answer = send(&self.engine, line);
        let is_accepted = answer["reason_code"].is_null();
        self.holds(what, is_accepted);
        // The same line again: the same answer, no record and no message.
        if self.dice.roll(4) == 0 {
            assert_eq!(send(&self.engine, line), answer);
            assert_eq!(self.follow(), Vec::<String>::new());
            assert_eq!(self.all_records().len(), self.records);
        }
        is_accepted
    }

    fn holds(&mut self, what: &'static str, is_accepted: bool) {
        let records = self.all_records();
        let new = &records[self.records..];
        self.records = records.len();
        let is_refusal = |record: &Record| matches!(record.event, Event::DefinitionRefused(_));
        let states = self.follow();
        if is_accepted {
            *self.accepted.entry(what).or_insert(0) += 1;
        }
        if is_accepted && what != "validate" {
            assert!(
                !new.is_empty() && !new.iter().any(is_refusal),
                "{what} {new:?}"
            );
            assert!(
                !states.iter().any(|state| state == "REJECTED"),
                "{states:?}"
            );
        } else {
            assert!(new.iter().all(is_refusal), "{what} {new:?}");
            let is_told = |state: &String| state == "REJECTED" || state == "VALIDATED";
            assert!(
                states.len() <= 1 && states.iter().all(is_told),
                "{states:?}"
            );
        }

        let told = told_by(&records);
        let in_force = |one: &Told| [Active, Paused].contains(&one.state).then_some(one.applied);
        let runs =
            |(id, one): (&String, &Told)| Some((id.clone(), in_force(one)??, one.state == Paused));
        let expected: Vec<_> = told.iter().filter_map(runs).collect();
        let mut members = on_the_definitions(&self.engine, |own| {
            let plan = own.plan().activated().into_iter();
            let members = plan.flat_map(|plan| &plan.members);
            let members = members.map(|it| (it.id.to_string(), it.version.get(), it.paused));
            members.collect::<Vec<_>>()
        });
        members.sort();
        assert_eq!(members, expected, "{what}");

        let rows = told.iter().map(|(id, one)| {
            let version = match one.state {
                Draft => one.current,
                _ => one.applied.unwrap_or(one.current),
            };
            // What stands as a draft can be applied, also a version that was in force before: that
            // is what a restore and a discard leave.
            let has_draft = match one.state {
                Draft => true,
                Archived => false,
                _ => one.applied != Some(one.current),
            };
            let open_trades = one.is_strategy.then_some(0);
            let row = json!({
                "name": one.name, "state": one.state.to_string(), "version": version,
                "draft_version": has_draft.then_some(one.current),
                "live_approved": open_trades.map(|_| false), "open_trades": open_trades,
            });
            (id.clone(), row)
        });
        let rows: Rows = rows.collect();
        assert_eq!(listed(&self.list()), rows, "{what}");
        assert_eq!(self.page, rows, "{what}");
    }

    fn list(&self) -> Value {
        send(&self.engine, &call("studio.definitions", json!({})))
    }

    fn detail(&self, id: &str) -> Value {
        send(&self.engine, &call("studio.definition", json!({"id": id})))
    }

    fn line(&mut self, operation: &str, body: Value) -> String {
        self.sent += 1;
        line(self.sent, operation, body)
    }

    fn apply(&mut self, id: &str) {
        self.sent += 1;
        let done = applied(&self.engine, self.sent, id);
        self.holds("apply", done.is_ok());
    }

    /// The password is asked for elsewhere.
    fn restore(&mut self, id: &str) {
        self.sent += 1;
        let restore = StudioRestore {
            id: id.to_owned(),
            reauth: None,
        };
        let restore = command(self.sent, restore);
        let done = on_the_definitions(&self.engine, |own| own.restore(restore, Ok(())));
        self.holds("restore", done.is_ok());
    }

    fn step(&mut self) {
        let list = self.list();
        let all = list["definitions"].as_array().unwrap();
        let live: Vec<_> = all
            .iter()
            .filter(|row| row["state"] != "ARCHIVED")
            .collect();
        let what = match live.len() {
            0..4 => 0,
            // An archive makes room.
            14.. => 12,
            _ => self.dice.roll(18),
        };
        if what == 0 {
            let template = *self.dice.one_of(&[CALL, PUT, SPY_PUT, BOTH, "none"]);
            let create = match self.dice.roll(4) {
                0 => json!({"kind": self.dice.one_of(&["SCANNER", "STRATEGY"]), "name": "Mine"}),
                _ => json!({"template": template}),
            };
            let line = self.line("studio.create", create);
            self.does("create", &line);
            return;
        }
        // Few are paused, and few have a draft beside what is in force.
        let fits = |row: &&&Value| match what {
            10 | 11 => row["state"] == "PAUSED",
            16 => row["state"] != "DRAFT" && !row["draft_version"].is_null(),
            _ => true,
        };
        let fitting: Vec<_> = live.iter().filter(fits).collect();
        // Mostly one that can change, and at times one that is archived.
        let row = match self.dice.roll(8) {
            0 => self.dice.one_of(all),
            1..=6 if !fitting.is_empty() => self.dice.one_of(&fitting),
            _ => self.dice.one_of(&live),
        };
        let id = row["id"].as_str().unwrap();
        // At times the page is behind.
        let is_behind = self.dice.roll(6) == 0;
        let version = |of: &Value| of.as_u64().map(|it| it + u64::from(is_behind));
        let of_it = json!({"id": id});
        let shown = json!({"id": id, "version": version(&row["version"])});
        let (operation, what, body) = match what {
            1..=4 => {
                let detail = self.detail(id);
                let mut body = detail["body"].clone();
                let scanners = all.iter().filter(|it| {
                    it["kind"] == "SCANNER"
                        && ["ACTIVE", "PAUSED"].iter().any(|s| it["state"] == *s)
                });
                let scanners = scanners.map(|it| it["id"].as_str().unwrap().to_owned());
                shake(&mut body, &scanners.collect::<Vec<_>>(), &mut self.dice);
                let is_in_force = row["state"] == "ACTIVE" || row["state"] == "PAUSED";
                let base = is_in_force.then(|| version(&row["version"]));
                let save = json!({"id": id, "base_version": base, "body": body});
                ("studio.save_draft", "save", save)
            }
            5..=8 => return self.apply(id),
            9 => ("studio.pause", "pause", shown),
            10 | 11 => ("studio.resume", "resume", shown),
            12 => ("studio.archive", "archive", of_it),
            13 => {
                let gone: Vec<_> = all.iter().filter(|it| it["state"] == "ARCHIVED").collect();
                if let Some(one) = (!gone.is_empty()).then(|| *self.dice.one_of(&gone)) {
                    self.restore(one["id"].as_str().unwrap());
                }
                return;
            }
            14 => ("studio.duplicate", "duplicate", of_it),
            15 => {
                let name = format!("Name {}", self.sent);
                ("studio.rename", "rename", json!({"id": id, "name": name}))
            }
            16 => ("studio.discard_draft", "discard", of_it),
            _ => {
                let draft = version(&row["draft_version"]).unwrap_or(1);
                let body = json!({"id": id, "draft_version": draft});
                ("studio.validate", "validate", body)
            }
        };
        // A first draft names no version, and the commands without one change nothing that runs.
        let names_one = body["version"].is_u64() || body["base_version"].is_u64();
        let line = self.line(operation, body);
        let is_accepted = self.does(what, &line);
        assert!(!(is_behind && names_one && is_accepted), "{line}");
    }

    fn restarted(mut self, seed: u64) -> Self {
        let before = self.list();
        self.engine.shutdown().unwrap();
        self.engine = start(&self.temp, seed, clock()).unwrap();
        self.topic = self.engine.subscribe(Topic::Studio).unwrap();
        self.reads_the_snapshot();
        assert_eq!(self.list(), before);
        assert_eq!(self.all_records().len(), self.records);
        self
    }
}

/// Gives how often each command was accepted.
fn walks(test: &str, seed: u64, steps: u32) -> BTreeMap<&'static str, u32> {
    let mut walk = Walk::new(test, seed);
    for step in 1..=steps {
        walk.step();
        if step % 100 == 0 {
            walk = walk.restarted(seed + u64::from(step));
        }
    }
    walk.accepted
}

const COMMANDS: usize = 11;

#[test]
fn t_stu_002_after_commands_in_any_order_the_page_the_records_and_the_plan_agree() {
    let accepted = walks("served", 0x9e37_79b9_7f4a_7c15, 400);
    assert_eq!(accepted.len(), COMMANDS, "{accepted:?}");
}

#[test]
#[ignore = "40,000 commands; run it after a change of the Studio"]
fn t_stu_002_after_forty_thousand_commands_the_page_the_records_and_the_plan_agree() {
    let mut accepted = BTreeMap::new();
    for install in 1..=80 {
        let test = format!("served-{install}");
        for (what, count) in walks(&test, 0x9e37_79b9 * install, 500) {
            *accepted.entry(what).or_insert(0) += count;
        }
    }
    assert_eq!(accepted.len(), COMMANDS, "{accepted:?}");
    assert!(accepted.values().all(|count| *count > 500), "{accepted:?}");
}

/// A scanner that can be read again brings its strategy back, and the page hears of both.
#[test]
fn every_row_that_one_command_changes_is_published() {
    let before = with_a_strategy("all-rows-before");
    let good = before.body(CALL);
    let written = serde_json::to_string(&good).unwrap();
    let written = written.replace(r#""kind":"SCANNER""#, r#""kind":"SCANNER","urgent":true"#);
    let temp = Temp::new("all-rows");
    let journal = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
    let records = rewritten(&before, CALL, &written).into_iter();
    let last = records.map(|record| journal.append(record).unwrap()).last();
    journal.wait_durable(last.unwrap()).unwrap();
    drop(journal);

    let engine = start(&temp, 2, clock()).unwrap();
    on_the_definitions(&engine, |own| {
        own.save_draft(command(900, edit(CALL, Some(2), good)))
    })
    .unwrap();
    let topic = engine.subscribe(Topic::Studio).unwrap();
    applied(&engine, 901, CALL).unwrap();
    let messages = topic.messages.try_iter().skip(1);
    let told = messages.map(|message| {
        let mut message: Value = serde_json::from_str(&message).unwrap();
        assert_eq!(message["data"]["reason_code"], Value::Null);
        message["data"]["id"].take()
    });
    assert_eq!(told.collect::<Vec<_>>(), [CALL, BOTH]);
    engine.shutdown().unwrap();
}

/// As the owner does it on the settings pages.
fn asks_to_set(walk: &mut Walk, value: i64) -> Value {
    let draft = json!({"values": {"market.option_bar_sessions": value}});
    let draft = walk.line("config.save_draft", draft);
    let hash = send(&walk.engine, &draft)["draft_hash"].take();
    let apply = walk.line("config.apply", json!({"draft_hash": hash}));
    send(&walk.engine, &apply)
}

fn sets(walk: &mut Walk, value: i64) {
    let applied = asks_to_set(walk, value);
    assert_eq!(applied["reason_code"], Value::Null, "{applied}");
}

/// No setting of this build brings a definition back, so a scanner is set aside here by hand.
#[test]
fn what_a_changed_setting_does_to_a_definition_is_published() {
    let mut walk = Walk::new("settings-told", 1);
    let create = walk.line("studio.create", json!({"template": CALL}));
    assert_eq!(send(&walk.engine, &create)["id"], CALL);
    walk.apply(CALL);
    on_the_definitions(&walk.engine, |own| {
        let one = own.find(CALL).unwrap();
        own.set_aside.push(SetAside {
            id: one.id.clone(),
            version: one.in_force().unwrap().version,
            reason: archived([&*one]),
        });
    });
    let told = |walk: &Walk| walk.next().map(|it| it["data"]["reason_code"].clone());
    assert_eq!(told(&walk), Some(json!("DEFINITION_ARCHIVED")));
    sets(&mut walk, 7);
    assert_eq!(told(&walk), Some(Value::Null));
    assert_eq!(told(&walk), None);
}

#[test]
fn a_changed_setting_stands_in_the_plan_at_once_and_a_studio_that_stopped_does_not_hold_it_up() {
    let mut walk = Walk::new("settings-in-the-plan", 1);
    let password = "correct horse battery";
    let owner = json!({"password": password, "password_again": password});
    let owner = walk.line("owner.create", owner);
    send(&walk.engine, &owner);
    for id in [CALL, PUT, BOTH] {
        let create = walk.line("studio.create", json!({"template": id}));
        assert_eq!(send(&walk.engine, &create)["id"], id);
        walk.apply(id);
    }
    let named = |walk: &Walk| {
        on_the_definitions(&walk.engine, |own| {
            let strategies = own.plan().strategies().iter();
            let numbers = strategies.map(|own| own.receipt.config.number);
            numbers.collect::<Vec<_>>()
        })
    };
    assert_eq!(named(&walk), [1]);
    sets(&mut walk, 7);
    assert_eq!(named(&walk), [2]);

    on_the_definitions(&walk.engine, |own| {
        own.stop(Fault::OutOfPlace(OutOfPlace::Plan(1)))
    });
    // That halts the platform, and a halt refuses every change of the settings (16 §7).
    let refused = asks_to_set(&mut walk, 8);
    assert_eq!(refused["reason_code"], "HALTED_RESUME_REQUIRED");
    // The owner ends the halt, but the studio takes no command before a restart. The setting is
    // applied all the same, and what runs stays as it was.
    on_the_definitions(&walk.engine, |own| {
        own.modes.healthy(HaltCause::DatabaseIntegrity);
    });
    let resume = walk.line("safety.resume", json!({"reauth": {"password": password}}));
    let resumed = send(&walk.engine, &resume);
    assert_eq!(resumed["reason_code"], Value::Null, "{resumed}");
    sets(&mut walk, 8);
    assert_eq!(named(&walk), [2]);
    walk.engine.shutdown().unwrap();
}
