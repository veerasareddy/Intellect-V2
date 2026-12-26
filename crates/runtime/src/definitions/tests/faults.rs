use super::*;
use crate::definitions::check::tests::logged;
use intellect_core::enums::DefinitionState::Draft;
use intellect_core::event::{PlanActivated, UpdateStateChanged};
use std::sync::mpsc::channel;
use uuid::Uuid;

fn halted(invariant: &str) -> Value {
    json!(["HALTED_RESUME_REQUIRED", {"halt_reason": invariant}])
}

/// A record of another part of the engine with this key.
fn foreign(mut like: Record, key: IdempotencyKey, build: &str) -> Record {
    like.event_id = EventId::draw(&mut RandomIds, NOW).unwrap();
    like.stream = Stream::System;
    like.idempotency_key = key;
    let build = build.to_owned();
    like.event = Event::UpdateStateChanged(UpdateStateChanged::Installed { build });
    like
}

#[test]
fn a_full_journal_refuses_one_command_and_the_next_one_goes_through() {
    let mut before = Desk::new("full");
    before.made(template(PUT));
    before.put_in_force(PUT);
    let (folder, sent) = before.stopped();
    // The journal stands still after its first commit until the test drops `held`.
    let (go, word) = channel::<()>();
    let tell = move |_| {
        let _ = word.recv();
    };
    let journal = JournalWriter::start_telling(&folder.dir(), CHECKPOINT_THRESHOLD, tell);
    let mut desk = Desk::on(folder, journal.unwrap(), sent);
    // It goes before the desk when the test fails, and the desk waits for its journal.
    let held = go;
    desk.made(template(CALL));
    let shown = desk.own.registry().clone();
    let plan = Arc::clone(desk.own.plan());
    let record = desk.records().remove(0);
    let fill = |number: u32| {
        let build = number.to_string();
        let key = UpdateStateChanged::installed_key(&build);
        desk.journal.append(foreign(record.clone(), key, &build))
    };
    let last = (0..).map_while(|number| fill(number).ok()).last().unwrap();

    let problem = "It was not saved, because too much waits to be written at this moment. Do it \
                   again";
    let problems = json!([{"field": "the change", "problem": problem}]);
    let refused = json!(["CONFIG_VALIDATION_FAILED", {"target": CALL, "problems": problems}]);
    assert_eq!(refusal(desk.rename(CALL, "Mine")), refused);
    // The refusal of a lifecycle command is the first reason, also when its record is not taken.
    let not_archived = no_such("archived scanner or strategy", CALL);
    assert_eq!(refusal(desk.restore(CALL, Ok(()))), not_archived);
    // The owner is told that it is not paused, and it is not.
    assert_eq!(refusal(desk.pause(PUT))[1]["problems"], problems);
    assert!(desk.own.halt().is_none());
    assert!(desk.halted_by().is_empty());
    assert_eq!(desk.own.registry(), &shown);
    assert!(Arc::ptr_eq(desk.own.plan(), &plan));

    drop(held);
    desk.journal.wait_durable(last).unwrap();
    desk.rename(CALL, "Mine").unwrap();
    assert_eq!(desk.one(CALL).name, "Mine");
    desk.pause(PUT).unwrap();
    assert_eq!(desk.own.plan().scanners().len(), 0);
}

#[test]
fn after_a_commit_error_nothing_changed_and_every_later_command_is_refused() {
    let mut desk = Desk::new("commit-error");
    desk.made(template(CALL));
    // Somebody else takes the number 2, so the transaction of the next command fails.
    let mut other = desk.records().remove(1);
    let Event::DefinitionDraftSaved(DefinitionDraftSaved(saved)) = &mut other.event else {
        panic!("not a draft");
    };
    saved.version = registry::next(Some(saved)).unwrap();
    other.idempotency_key = key(100);
    other.event_id = EventId::draw(&mut RandomIds, NOW).unwrap();
    let seq = desk.journal.append(other).unwrap();
    desk.journal.wait_durable(seq).unwrap();

    let shown = desk.own.registry().clone();
    let body = desk.body(CALL);
    let refused = halted("journal_append_failures");
    assert_eq!(refusal(desk.save(CALL, None, body.clone())), refused);
    let save = desk.sent;
    assert_eq!(desk.own.registry(), &shown);
    assert!(matches!(desk.own.halt(), Some(Fault::Journal(_))));
    assert_eq!(refusal(desk.create(template(PUT))), refused);
    assert_eq!(refusal(desk.archive(CALL)), refused);
    // The resend of a command that came before is no later command.
    let first = desk.own.create(command(1, template(CALL)));
    assert_eq!(first.unwrap().id.to_string(), CALL);
    // No apply can follow a check now.
    assert_eq!(refusal(desk.check(CALL, 1)), refused);

    // The first send left no record, so it is a new command after the restart.
    let mut desk = desk.restarted();
    let again = command(save, edit(CALL, None, body));
    desk.own.save_draft(again).unwrap();
    assert_eq!(desk.stands(CALL), (Draft, vec![1, 2, 3], None));
}

/// The owner gets the refusal, and the topic and the log have it: only the record is missing.
#[test]
fn a_refusal_whose_record_is_lost_is_told_and_logged() {
    let mut desk = Desk::new("refusal-lost");
    desk.made(template(CALL));
    desk.journal.shutdown().unwrap();
    let mut answer = None;
    let log = logged(|| answer = Some(desk.pause(CALL)));
    let refused = answer.unwrap().unwrap_err();
    assert_eq!(refused.code, ReasonCode::UnknownId);
    let line = format!("the journal has no record of a refused PAUSE of {CALL}");
    assert!(log.contains(&line), "{log}");
    let told = desk.own.take_outcome();
    assert!(
        matches!(&told, Some((id, Outcome::Refused(why))) if id.to_string() == CALL && *why == refused),
        "{told:?}"
    );
}

/// The second record of the command cannot be stored, so the first one is not stored either.
#[test]
fn the_records_of_one_command_are_stored_together_or_not_at_all() {
    let mut desk = Desk::new("one-item");
    desk.made(template(CALL));
    let mut other = foreign(desk.records().remove(0), key(100), "1");
    other.stream = Stream::Config;
    other.event = Event::PlanActivated(PlanActivated {
        plan_epoch: 1,
        config_version: 1,
        plan_hash: PayloadHash::of(b""),
        members: Vec::new(),
    });
    let seq = desk.journal.append(other).unwrap();
    desk.journal.wait_durable(seq).unwrap();

    let all = desk.records();
    let shown = desk.one(CALL).clone();
    let refused = refusal(desk.apply(CALL));
    assert_eq!(refused, halted("journal_append_failures"));
    assert_eq!(desk.records(), all);
    // The plan is swapped only when its record is durable (12 §9.5).
    assert_eq!(desk.own.plan().activated(), None);
    assert_eq!(desk.own.plan().scanners().len(), 0);
    let mut desk = desk.restarted();
    assert_eq!(desk.one(CALL), &shown);
    desk.put_in_force(CALL);
}

/// `true`: the next draw fails, and the ones after it do not.
struct NoIdAtFirst(bool);

impl IdSource for NoIdAtFirst {
    fn draw(&mut self, at: TsNs) -> Result<Uuid, IdError> {
        if std::mem::take(&mut self.0) {
            return Err(IdError::PositionsUsedUp);
        }
        RandomIds.draw(at)
    }

    fn continue_at(&mut self, _position: u64) {}
}

#[test]
fn a_record_that_gets_no_id_or_does_not_fit_is_never_handed_over() {
    let mut desk = Desk::new("no-record");
    desk.made(template(CALL));
    let all = desk.records();
    // An id cannot hold a time before 1970.
    desk.clock.set(TsNs(-1), MonoNs(5));
    let refused = refusal(desk.create(template(PUT)));
    assert_eq!(refused, halted("journal_append_failures"));
    // A later fault does not take the place of the first.
    let later = desk.own.stop(Fault::OutOfPlace(OutOfPlace::Plan(1)));
    assert_eq!(refusal(Err::<(), _>(later)), refused);
    assert!(matches!(desk.own.halt(), Some(Fault::Id(_))));
    assert_eq!(desk.halted_by(), ["journal_append_failures"]);

    // A command that halted is not recorded as refused, or it would stay refused after a restart.
    let mut desk = desk.restarted();
    desk.own.ids = Box::new(NoIdAtFirst(true));
    let refused = refusal(desk.archive(CALL));
    assert_eq!(refused, halted("journal_append_failures"));
    let archive = desk.sent;
    assert_eq!(desk.records(), all);
    let mut desk = desk.restarted();
    desk.own.archive(command(archive, of(CALL))).unwrap();
    desk.restore(CALL, Ok(())).unwrap();
    let all = desk.records();

    // A draft cannot be paused.
    let mut desk = desk.restarted();
    let id = desk.one(CALL).id.clone();
    let paused = Event::DefinitionPaused(DefinitionPaused { id: id.clone() });
    let refused = desk.own.commit(&cause(9), &id, None, vec![paused]);
    assert_eq!(refusal(refused), halted("database_integrity"));
    assert!(matches!(desk.own.halt(), Some(Fault::OutOfPlace(_))));
    // The first one is that of the runs before.
    let both = ["journal_append_failures", "database_integrity"];
    assert_eq!(desk.halted_by(), both);
    // It is said once: after a Resume the next command does not halt the platform again.
    desk.modes.healthy(HaltCause::DatabaseIntegrity);
    let key = key(1_000_000);
    let halts = desk.modes.halts();
    let resumed = desk.modes.resume(cause(8).id.unwrap(), key, Ok(()), halts);
    assert!(resumed.is_ok(), "{resumed:?}");
    refusal(desk.rename(CALL, "Mine"));
    assert!(desk.halted_by().is_empty());
    assert_eq!(desk.records(), all);
    // The journal goes on: only what this part of the engine wanted to write was wrong.
    let mut desk = desk.restarted();
    desk.rename(CALL, "Mine").unwrap();
}

#[test]
fn a_key_that_another_part_of_the_engine_used_is_refused() {
    let mut desk = Desk::new("foreign-key");
    desk.made(template(CALL));
    let other = foreign(desk.records().remove(0), key(50), "1");
    let seq = desk.journal.append(other).unwrap();
    desk.journal.wait_durable(seq).unwrap();
    let refused = refusal(desk.own.archive(command(50, of(CALL))));
    let problem = json!({"field": "idempotency_key", "problem": "Another command has used it"});
    assert_eq!(refused, json!(["INVALID_SHAPE", problem]));
    assert_eq!(desk.stands(CALL).0, Draft);
}

/// REQ-STU-010: a stored state that says more than the journal starts no scanner again.
#[test]
fn t_stu_027_the_engine_corrects_a_stored_state_before_it_reads_anything() {
    let mut desk = Desk::new("corrected");
    desk.made(template(CALL));
    desk.put_in_force(CALL);
    desk.pause(CALL).unwrap();
    let (folder, _) = desk.stopped();
    let start = || {
        let ids = Box::new(RandomIds);
        let clock = Arc::new(VirtualClock::new(NOW, MonoNs(5)));
        let store = Arc::new(crate::memory_store::MemoryStore::default());
        let build = Some("1".to_owned());
        let engine = crate::engine::Engine::start_as(build, "", &folder.dir(), clock, ids, store);
        engine.unwrap().shutdown().unwrap();
    };
    // The first start of a build compares every row with the journal, so it comes before the damage.
    start();
    let dir = folder.dir();
    let file = dir.intellect_db();
    let mut content = fs::read(&file).unwrap();
    // Only the rows write the state so, and the schema with a quote before it. The two words have
    // the same length.
    let mut places = 0;
    for at in 1..content.len() - 6 {
        if content[at..].starts_with(b"PAUSED") && content[at - 1] != b'\'' {
            content[at..at + 6].copy_from_slice(b"ACTIVE");
            places += 1;
        }
    }
    assert_ne!(places, 0);
    fs::write(&file, &content).unwrap();

    start();
    assert_eq!(storage::boot::definitions::check(&dir).unwrap(), []);
}

/// Nobody knows then whether the command was processed before, so it is not taken for a new one.
#[test]
fn a_key_that_cannot_be_looked_up_halts_the_commands() {
    let mut desk = Desk::new("unreadable");
    desk.made(template(CALL));
    // The records are in the file itself once the writer has closed.
    let mut desk = desk.restarted();
    let shown = desk.own.registry().clone();
    let file = desk.folder.dir().intellect_db();
    let file = fs::OpenOptions::new().write(true).open(file).unwrap();
    // Only the first page is left.
    file.set_len(4_096).unwrap();
    let refused = refusal(desk.rename(CALL, "Mine"));
    assert_eq!(refused, halted("database_integrity"));
    assert!(matches!(desk.own.halt(), Some(Fault::NotRead(_))));
    // The record of the halt itself may not get into this file either.
    assert_eq!(desk.halted_by()[0], "database_integrity");
    assert_eq!(desk.own.registry(), &shown);
}
