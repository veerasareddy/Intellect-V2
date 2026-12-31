//! What the tests of the commands share.

mod back;
mod commands;
mod derived;
mod faults;
#[path = "../../tests/in_force/mod.rs"]
mod in_force;
mod lifecycle;
mod scenarios;
mod served;
mod start;
mod studio;

use super::*;
use crate::engine::Engine;
use crate::engine::tests::on_the_definitions;
use crate::mode_controller::blocks::Disk;
use crate::owner::session::SharedSession;
use api::ops::session::{Reauth, Secret};
use api::types::studio::{CreateBlank, CreateFromTemplate, DefinitionKind};
use intellect_core::id::{RandomIds, SeededIds};
use intellect_core::time::VirtualClock;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use storage::journal::CHECKPOINT_THRESHOLD;
use uuid::Uuid;

/// 2026-01-01.
const NOW: TsNs = TsNs(1_767_225_600_000_000_000);
const CALL: &str = "spx_oss_call_2m";
const PUT: &str = "spx_oss_put_2m";
const BOTH: &str = "spx_oss_2m";

/// A fresh data directory under the system's temporary folder, removed at the end of the test.
struct Folder(PathBuf);

impl Folder {
    fn new(test: &str) -> Self {
        let name = format!("intellect-definitions-{}-{test}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn dir(&self) -> DataDir {
        DataDir::open(Some(&self.0)).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The definitions of one install with their journal. Each command gets an id and a key of its own.
struct Desk {
    own: Definitions,
    modes: ModeController,
    journal: Arc<JournalWriter>,
    clock: Arc<VirtualClock>,
    folder: Folder,
    sent: u32,
}

fn key(n: u32) -> IdempotencyKey {
    IdempotencyKey::of(&n.to_be_bytes())
}

fn command_id(n: u32) -> CommandId {
    let id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000 + u128::from(n);
    CommandId::from_bytes(id.to_be_bytes()).unwrap()
}

/// What command `n` stands for in its records.
fn cause(n: u32) -> Command {
    Command {
        id: Some(command_id(n)),
        key: key(n),
        ts_ns: NOW,
        mono_ns: MonoNs(5),
    }
}

fn command<B>(n: u32, body: B) -> CommandEnvelope<B> {
    CommandEnvelope {
        command_id: command_id(n),
        idempotency_key: key(n),
        body,
    }
}

fn of(id: &str) -> DefinitionRequest {
    DefinitionRequest { id: id.to_owned() }
}

fn template(name: &str) -> StudioCreate {
    let template = name.to_owned();
    StudioCreate::Template(CreateFromTemplate { template })
}

fn blank_one(kind: DefinitionKind, name: &str) -> StudioCreate {
    let name = name.to_owned();
    StudioCreate::Blank(CreateBlank { kind, name })
}

fn edit(id: &str, base_version: Option<u32>, body: DefinitionBody) -> StudioSaveDraft {
    StudioSaveDraft {
        id: id.to_owned(),
        base_version,
        body,
    }
}

fn draft_of(id: &str, draft_version: u32) -> StudioValidate {
    StudioValidate {
        id: id.to_owned(),
        draft_version,
    }
}

/// Applies the draft as if it had been previewed: a preview takes long, and most of these drafts read
/// what no stored session holds.
pub(crate) fn applied(engine: &Engine, number: u32, id: &str) -> Answer {
    let asked = id.to_owned();
    on_the_definitions(engine, move |own| {
        let one = own.find(&asked)?;
        let draft = one.draft().ok_or_else(|| unknown("draft", &asked))?;
        let hash = draft.body_hash();
        own.previewed.insert(one.id.clone(), hash);
        let apply = StudioApply {
            id: asked,
            draft_hash: hex(&hash),
            base_version: one.in_force().map(|applied| applied.version.get()),
        };
        own.apply(command(number, apply), Ok(()), Capacity::NoLimit, &[])
    })
}

/// The refusal as the page gets it, without the message that the contract adds.
fn refusal<T: fmt::Debug>(answer: Result<T, Reason>) -> Value {
    let reason = answer.unwrap_err();
    assert!(reason.fits_schema(), "{reason:?}");
    json!([reason.code.to_string(), reason.evidence])
}

fn no_such(kind: &str, id: &str) -> Value {
    json!(["UNKNOWN_ID", {"kind": kind, "id": id}])
}

/// Ids that run out, so that a search for a free one that finds none ends as a failure.
struct RunsOut<S>(u32, S);

impl<S: IdSource> IdSource for RunsOut<S> {
    fn draw(&mut self, at: TsNs) -> Result<Uuid, IdError> {
        self.0 = self.0.checked_sub(1).ok_or(IdError::PositionsUsedUp)?;
        self.1.draw(at)
    }

    fn continue_at(&mut self, _: u64) {}
}

impl Desk {
    fn new(test: &str) -> Self {
        let folder = Folder::new(test);
        let journal = JournalWriter::start(&folder.dir(), CHECKPOINT_THRESHOLD);
        Self::on(folder, journal.unwrap(), 0)
    }

    /// The first start on a journal that holds these records.
    fn with(test: &str, records: &[Record]) -> Self {
        let folder = Folder::new(test);
        let journal = JournalWriter::start(&folder.dir(), CHECKPOINT_THRESHOLD).unwrap();
        let handed_over = records.iter().map(|record| journal.append(record.clone()));
        if let Some(last) = handed_over.map(Result::unwrap).last() {
            journal.wait_durable(last).unwrap();
        }
        // The keys of its own commands are other ones.
        Self::on(folder, journal, 1_000)
    }

    fn on(folder: Folder, journal: JournalWriter, sent: u32) -> Self {
        let journal = Arc::new(journal);
        let clock = Arc::new(VirtualClock::new(NOW, MonoNs(5)));
        // The same ids in every run, and other ones after a restart.
        let ids = SeededIds::new(journal.durable_seq());
        let modes = ModeController::start(
            Reader::open(&folder.dir()).unwrap(),
            Arc::clone(&journal),
            Arc::clone(&clock) as _,
            Box::new(RandomIds),
            SharedSession::new(Arc::clone(&clock) as _, InForce::shipped()),
            market::registry::Registry::shipped().unwrap(),
            false,
        );
        let modes = modes.unwrap();
        // Nothing measures the disk here, so a Resume after a failed journal is not held up by it.
        modes.disk(Disk::Passes);
        let own = Definitions::start(
            &folder.dir(),
            Arc::clone(&journal),
            Arc::clone(&clock) as _,
            Box::new(RunsOut(10_000, ids)),
            InForce::shipped(),
            modes.clone(),
            Arc::new(market::registry::Registry::shipped().unwrap()),
        );
        Self {
            own: own.unwrap(),
            modes,
            journal,
            clock,
            folder,
            sent,
        }
    }

    /// The same install after a restart of the engine.
    fn restarted(self) -> Self {
        let (folder, sent) = self.stopped();
        let journal = JournalWriter::start(&folder.dir(), CHECKPOINT_THRESHOLD);
        Self::on(folder, journal.unwrap(), sent)
    }

    /// Its folder, which nothing holds any more, and how many commands it got.
    fn stopped(self) -> (Folder, u32) {
        self.modes.close();
        (self.folder, self.sent)
    }

    /// What the platform is halted by, as a page shows it.
    fn halted_by(&self) -> Vec<String> {
        let halt = self.modes.safety().halt;
        let conditions = halt.map(|halt| halt.conditions).unwrap_or_default();
        let conditions = conditions.into_iter();
        conditions.map(|one| one.invariant.0.to_string()).collect()
    }

    fn send<B>(&mut self, body: B) -> CommandEnvelope<B> {
        self.sent += 1;
        command(self.sent, body)
    }

    fn create(&mut self, body: StudioCreate) -> Answer {
        let command = self.send(body);
        self.own.create(command)
    }

    fn made(&mut self, body: StudioCreate) -> String {
        self.create(body).unwrap().id.to_string()
    }

    fn save(&mut self, id: &str, base_version: Option<u32>, body: DefinitionBody) -> Answer {
        let command = self.send(edit(id, base_version, body));
        self.own.save_draft(command)
    }

    fn rename(&mut self, id: &str, name: &str) -> Answer {
        let (id, name) = (id.to_owned(), name.to_owned());
        let command = self.send(StudioRename { id, name });
        self.own.rename(command)
    }

    fn discard(&mut self, id: &str) -> Answer {
        let command = self.send(of(id));
        self.own.discard_draft(command)
    }

    fn duplicate(&mut self, id: &str) -> Answer {
        let command = self.send(of(id));
        self.own.duplicate(command)
    }

    fn archive(&mut self, id: &str) -> Answer {
        let command = self.send(of(id));
        self.own.archive(command)
    }

    fn restore(&mut self, id: &str, password: Result<(), Reason>) -> Answer {
        let given = Reauth {
            password: Secret::new("any".to_owned()),
        };
        let command = self.send(StudioRestore {
            id: id.to_owned(),
            reauth: Some(given),
        });
        self.own.restore(command, password)
    }

    /// What the check of this draft finds, or why it was not made.
    fn check(&mut self, id: &str, draft_version: u32) -> Result<Checked, Reason> {
        self.check_for(id, draft_version, Capacity::NoLimit, &[])
    }

    fn check_for(
        &mut self,
        id: &str,
        draft_version: u32,
        capacity: Capacity,
        held: &[ContractId],
    ) -> Result<Checked, Reason> {
        let command = self.send(draft_of(id, draft_version));
        let answer = self.own.validate(command, capacity, held);
        let found = self.own.take_outcome();
        assert_eq!(answer.is_ok(), found.is_some());
        let of_it = answer?.id;
        assert_eq!(of_it.to_string(), id);
        match found {
            Some((id, Outcome::Checked(checked))) if id == of_it => Ok(checked),
            Some((id, Outcome::Refused(reason))) if id == of_it => Err(reason),
            other => panic!("{other:?}"),
        }
    }

    /// The request of an apply of its draft, which the last preview has replayed.
    fn previewed(&mut self, id: &str) -> StudioApply {
        let one = self.one(id);
        let (of_it, hash) = (one.id.clone(), one.draft().unwrap().body_hash());
        let base_version = one.in_force().map(|applied| applied.version.get());
        self.own.previewed.insert(of_it, hash);
        StudioApply {
            id: id.to_owned(),
            draft_hash: hex(&hash),
            base_version,
        }
    }

    fn apply(&mut self, id: &str) -> Answer {
        let asked = self.previewed(id);
        self.sent_apply(asked)
    }

    fn sent_apply(&mut self, asked: StudioApply) -> Answer {
        let command = self.send(asked);
        self.own.apply(command, Ok(()), Capacity::NoLimit, &[])
    }

    /// Saves its current body as a draft with this change.
    fn change(&mut self, id: &str, change: impl FnOnce(&mut Value)) {
        let mut body = serde_json::to_value(self.body(id)).unwrap();
        change(&mut body);
        let one = self.one(id);
        let base = one.in_force().map(|applied| applied.version.get());
        let body = serde_json::from_value(body).unwrap();
        self.save(id, base, body).unwrap();
    }

    fn put_in_force(&mut self, id: &str) {
        self.apply(id).unwrap();
    }

    fn pause(&mut self, id: &str) -> Answer {
        let asked = self.shown(id);
        let command = self.send(asked);
        self.own.pause(command)
    }

    fn resume(&mut self, id: &str) -> Answer {
        let asked = self.shown(id);
        let command = self.send(asked);
        self.own.resume(command, Ok(()), Capacity::NoLimit, &[])
    }

    /// The version that a page shows of it.
    fn shown(&self, id: &str) -> StudioSwitch {
        let one = self.one(id);
        let applied = one.applied().or_else(|| one.current());
        StudioSwitch {
            id: id.to_owned(),
            version: applied.unwrap().version.get(),
        }
    }

    fn one(&self, id: &str) -> &Definition {
        self.own.registry().get(id).unwrap()
    }

    /// The state with the numbers of its versions and of the one in force.
    fn stands(&self, id: &str) -> (DefinitionState, Vec<u32>, Option<u32>) {
        let one = self.one(id);
        let versions = one.versions().iter().map(|saved| saved.version.get());
        let in_force = one.in_force().map(|saved| saved.version.get());
        (one.state, versions.collect(), in_force)
    }

    fn body(&self, id: &str) -> DefinitionBody {
        body_of(self.one(id).current().unwrap()).unwrap()
    }

    /// The body of a strategy with these scanners in place of its own.
    fn body_with(&self, id: &str, scanners: &[&str]) -> DefinitionBody {
        let mut body = self.body(id);
        let DefinitionBody::Strategy(strategy) = &mut body else {
            panic!("{id} is a scanner");
        };
        strategy.scanner_ids = scanners.iter().map(|id| (*id).to_owned()).collect();
        body
    }

    fn records(&self) -> Vec<Record> {
        let reader = Reader::open(&self.folder.dir()).unwrap();
        let records = reader.config_records().unwrap().into_iter();
        records.map(|(_, record)| record).collect()
    }

    /// The types of the records that the last command left. All of them carry its id and its key.
    fn left(&self) -> Vec<String> {
        let own = self.records().into_iter();
        let own = own.filter(|record| record.idempotency_key == key(self.sent));
        let left = own.map(|record| {
            assert_eq!(record.causation_id, Some(command_id(self.sent).into()));
            assert_eq!(record.stream, Stream::Config);
            assert_eq!((record.ts_ns, record.mono_ns), (NOW, MonoNs(5)));
            format!("{:?}", record.event.event_type())
        });
        left.collect()
    }

    /// Those of the plan that was activated last: id, version and whether it is paused.
    fn members(&self) -> Value {
        let plan = self.own.registry().plan().into_iter();
        let members = plan.flat_map(|plan| &plan.members);
        let members = members.map(|it| json!([it.id.to_string(), it.version.get(), it.paused]));
        members.collect()
    }
}

/// Both scanners of SPX and the strategy that listens to them, all three in force at version 2.
fn with_a_strategy(test: &str) -> Desk {
    let mut desk = Desk::new(test);
    for id in [CALL, PUT, BOTH] {
        assert_eq!(desk.made(template(id)), id);
        desk.put_in_force(id);
    }
    desk
}
