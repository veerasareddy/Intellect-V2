//! The ConfigAuthority: it alone decides whether a change of the owner's settings takes effect
//! (19 §4, 18 §Activation). It holds one draft in memory and makes one version from it or none.
//!
//! A value is in force once the record that puts it in force is durable. That is the record of its
//! version, or `ConfigFieldsActivated` when it has to wait. Until then every reader of [`InForce`]
//! gets the value before it.

mod bundle;
mod check;
mod effective;
mod flat;
mod history;
mod latest;
mod raises;
pub(crate) mod stored;

pub use effective::{EffectiveConfig, InForce};
pub use flat::{Open, SeenVenue};
pub use history::versions;

use crate::definitions::{Back, Carried};
use crate::mode_controller::Halting;
use api::envelope::{Accepted, CommandEnvelope, in_json};
use api::ops::config::{
    self, ConfigApply, ConfigDraftSaved, ConfigOutcome, ConfigSaveDraft, ConfigSnapshot,
    ConfigWaitingItem,
};
use api::read::config::ConfigReadError;
use api::types::studio::{
    CheckDraft, CheckRollback, ConfigBundle, ConfigChecked, ConfigImport, ConfigRollback,
    ConfigValidate,
};
use check::{Asked, Check, check, is_fact};
use flat::Scope;
use intellect_core::config::{Defined, Entry, Field, SettingValue, fields};
use intellect_core::event::{
    ConfigCause, ConfigChange, ConfigFieldsActivated, ConfigVersionApplied, Event, LinkedId,
    Record, Stream, WaitsFor, baseline_key, update_key,
};
use intellect_core::id::{CommandId, EventId, IdError, IdSource, IdempotencyKey, PayloadHash};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::time::{Clock, TsNs};
use intellect_core::trading_types::HaltCause;
use latest::{Edit, Latest};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::Arc;
use storage::journal::{JournalError, JournalWriter};
use storage::open::OpenError;
use storage::paths::DataDir;
use storage::read::{ReadError, Reader};
use stored::{Build, THIS_BUILD, stored};

/// Values by field id, in ascending order of the ids.
type Values = BTreeMap<String, SettingValue>;
/// Those of a draft, as the page sent them.
type Edits = BTreeMap<String, config::SettingValue>;
/// Asks for what the engine sees of every venue. It asks anew at each call, and the thread that
/// approves the entries answers.
pub type See<'a> = &'a mut dyn FnMut() -> Vec<SeenVenue>;
/// What the check of the owner's password said, or that there was none. It counts only for a change
/// that needs it.
pub type Password = Result<(), Reason>;

pub struct ConfigAuthority {
    recorder: Recorder,
    reader: Reader,
    manifest: &'static [Entry],
    latest: Latest,
    /// The values of `latest` that are in force, as the engine reads them.
    in_force: InForce,
    /// Its base is always `latest`: every way to a new version takes the draft out.
    draft: Option<Draft>,
    /// The first answer to every key since the start.
    answers: HashMap<IdempotencyKey, Arc<Answer>>,
    /// Why every new command is refused. Only a restart clears it.
    halt: Option<Fault>,
}

struct Draft {
    hash: String,
    asked: Asked,
    /// The scanners and strategies of a bundle.
    carried: Vec<Carried>,
    cause: ConfigCause,
}

/// The answer to a command.
#[derive(Debug)]
pub enum Answer {
    DraftSaved(ConfigDraftSaved),
    Checked(ConfigChecked),
    Accepted(Accepted),
    Refused(Refused),
}

/// A registered code with the evidence of its schema (05 §5).
#[derive(Debug)]
pub struct Refused {
    pub reason_code: ReasonCode,
    pub evidence: Map<String, Value>,
}

/// What became of the values that wait until their scope is flat.
#[derive(Debug)]
#[must_use]
pub enum Activated {
    /// No value waits whose scope is flat now.
    NothingDue,
    /// These took effect. The caller publishes it.
    InForce(ConfigOutcome),
    /// The journal had no room, so the values wait on, and entries go on by the values before. The
    /// caller asks again soon: there may be no other change that makes it ask.
    AskAgain,
    /// Nothing takes effect until a restart, and no entry is approved where a value was about to.
    /// [`ConfigAuthority::halt`] says why.
    Halted,
}

impl ConfigAuthority {
    /// Loads the latest version. It journals one itself in two cases only: version 1 with the
    /// shipped values, when neither the tables nor the journal have any (19 §4), and one with the
    /// cause `UPDATE`, when the latest does not fit this build (18). After that it puts every value
    /// in force that waits for a start.
    pub fn start(
        dir: &DataDir,
        journal: Arc<JournalWriter>,
        clock: Arc<dyn Clock>,
        ids: Box<dyn IdSource>,
    ) -> Result<Self, StartError> {
        Self::start_as(&THIS_BUILD, dir, journal, clock, ids)
    }

    /// The same as a build that knows these settings.
    fn start_as(
        build: &Build,
        dir: &DataDir,
        journal: Arc<JournalWriter>,
        clock: Arc<dyn Clock>,
        ids: Box<dyn IdSource>,
    ) -> Result<Self, StartError> {
        let mut reader = Reader::open(dir).map_err(StartError::NotOpened)?;
        let mut recorder = Recorder {
            journal,
            clock,
            ids,
        };
        let (latest, to_make) = match stored(&mut reader, build)? {
            Some(stored) if stored.changes.is_empty() => (stored.latest, None),
            Some(stored) => {
                let to_make = (ConfigCause::Update, stored.changes);
                (stored.latest, Some(to_make))
            }
            None => {
                let to_make = (ConfigCause::Defaults, Vec::new());
                (Latest::first(defaults(build.manifest)), Some(to_make))
            }
        };
        let due = latest.due(|item| item.waits_for == config::WaitsFor::Restart);
        let (started, _) = latest.activated(&due);
        let version = latest.number;
        let config = EffectiveConfig::of(&started).ok_or(StartError::Incomplete { version })?;
        if let Some((cause, changes)) = to_make {
            let made = recorder.make(&latest, cause, changes);
            made.map_err(StartError::Fault)?;
        }
        if !due.fields.is_empty() {
            recorder.activate(due).map_err(StartError::Fault)?;
        }
        Ok(Self {
            recorder,
            reader,
            manifest: build.manifest,
            latest: started,
            in_force: InForce::new(config),
            draft: None,
            answers: HashMap::new(),
            halt: None,
        })
    }

    /// Where the other threads find the values in force.
    pub fn in_force(&self) -> InForce {
        self.in_force.clone()
    }

    /// The state of the topic `config`.
    pub fn snapshot(&self) -> ConfigSnapshot {
        ConfigSnapshot {
            version: self.latest.number,
            waiting: self.waiting(),
        }
    }

    fn waiting(&self) -> Vec<ConfigWaitingItem> {
        self.latest.waiting.values().cloned().collect()
    }

    /// Why the authority has stopped taking commands.
    pub fn halt(&self) -> Option<&Fault> {
        self.halt.as_ref()
    }

    /// Holds the edits as the one draft. They are checked when it is applied.
    pub fn save_draft(&mut self, command: CommandEnvelope<ConfigSaveDraft>) -> Arc<Answer> {
        let command_id = command.command_id;
        let asked = Asked {
            edits: command.body.values,
            left_out: Vec::new(),
        };
        self.answer(command_id, command.idempotency_key, |authority| {
            authority.hold(command_id, asked, Vec::new(), ConfigCause::OwnerEdit)
        })
    }

    /// Makes a draft of a bundle. Everything in it is checked like that of any draft.
    pub fn import(&mut self, command: CommandEnvelope<ConfigImport>) -> Arc<Answer> {
        let command_id = command.command_id;
        let ConfigImport { bundle, values } = command.body;
        self.answer(
            command_id,
            command.idempotency_key,
            |authority| match bundle::read(&bundle) {
                Ok((of_the_file, carried)) => {
                    let asked = Asked::of(of_the_file, values, &authority.fields());
                    authority.hold(command_id, asked, carried, ConfigCause::Import)
                }
                Err(error) => {
                    let problem: String = error.to_string().chars().take(PROBLEM_CHARS).collect();
                    let evidence = [("problem", problem.into())];
                    Answer::Refused(Refused::new(ReasonCode::BundleNotReadable, evidence))
                }
            },
        )
    }

    fn hold(
        &mut self,
        command_id: CommandId,
        asked: Asked,
        carried: Vec<Carried>,
        cause: ConfigCause,
    ) -> Answer {
        let hash = draft_hash(self.latest.number, &asked.edits, &carried);
        let saved = Answer::DraftSaved(ConfigDraftSaved {
            accepted: Accepted { command_id },
            draft_hash: hash.clone(),
        });
        // The hash says nothing of the cause (19 §4). To save the values of an import again is no
        // edit, so they stay those of the import, with what it has left out.
        let is_import = |held: &Draft| held.hash == hash && held.cause == ConfigCause::Import;
        if self.draft.as_ref().is_some_and(is_import) && cause == ConfigCause::OwnerEdit {
            return saved;
        }
        self.draft = Some(Draft {
            hash,
            asked,
            carried,
            cause,
        });
        saved
    }

    /// The scanners and strategies of the draft with this hash. Of no draft there are none.
    pub fn carried(&self, draft_hash: &str) -> Vec<Carried> {
        let draft = self.held(draft_hash);
        draft.map_or_else(|_| Vec::new(), |draft| draft.carried.clone())
    }

    /// The number of the version that the next change makes.
    pub fn next_number(&self) -> u64 {
        self.latest.number + 1
    }

    /// The latest version and the scanners and strategies in force as one file. `build` is the
    /// version of this app.
    pub fn export(&self, carried: Vec<Carried>, build: &str) -> ConfigBundle {
        ConfigBundle {
            bundle: bundle::write(&self.latest.values, carried, build),
        }
    }

    /// Says what a draft or a rollback would do. A draft that cannot be applied is held no longer,
    /// and nothing else changes. `back` is what the definitions say of the same change, here and in
    /// every method below.
    ///
    /// It asks `see` only when a value takes effect once its scope is flat.
    pub fn validate(
        &mut self,
        command: CommandEnvelope<ConfigValidate>,
        back: &Back,
        see: See<'_>,
    ) -> Arc<Answer> {
        let command_id = command.command_id;
        self.answer(command_id, command.idempotency_key, |authority| {
            let checked = match command.body {
                ConfigValidate::Draft(CheckDraft { draft_hash }) => {
                    let asked = authority.held(&draft_hash).map(|draft| draft.asked.clone());
                    asked.map(|asked| (Some(draft_hash), asked))
                }
                ConfigValidate::Rollback(CheckRollback {
                    rollback_to,
                    values,
                }) => {
                    let asked = authority.asked_of(rollback_to, values);
                    asked.map(|asked| (None, asked))
                }
            };
            let (draft_hash, asked) = match checked {
                Ok(checked) => checked,
                Err(refused) => return Answer::Refused(refused),
            };
            let mut check = authority.check(&asked, back);
            let valid = check.is_valid();
            if !valid && draft_hash.is_some() {
                authority.draft = None;
            }
            Answer::Checked(ConfigChecked {
                accepted: Accepted { command_id },
                base: authority.latest.number,
                draft_hash,
                valid,
                strategies: check.take_strategies(),
                fields: check.shown(|scope| scope.is_flat(&see())),
                left_out: asked.left_out,
            })
        })
    }

    /// Whether the apply with this key gets as far as the owner's password.
    pub fn apply_asks_password(&self, key: &IdempotencyKey, draft_hash: &str, back: &Back) -> bool {
        let draft = self.held(draft_hash);
        self.is_new(key) && draft.is_ok_and(|draft| self.check(&draft.asked, back).asks_password())
    }

    /// The same of a rollback.
    pub fn rollback_asks_password(
        &mut self,
        key: &IdempotencyKey,
        body: &ConfigRollback,
        back: &Back,
    ) -> bool {
        if !self.is_new(key) {
            return false;
        }
        let asked = self.asked_by(body);
        asked.is_ok_and(|asked| self.check(&asked, back).asks_password())
    }

    fn is_new(&self, key: &IdempotencyKey) -> bool {
        let is_answered = self.halt.is_some() || self.answers.contains_key(key);
        // When it cannot be read, the command itself halts.
        !is_answered && matches!(self.reader.record_by_key(key), Ok(None))
    }

    /// Makes one version of the draft or none. The outcome is there when the apply was accepted,
    /// and not when the key comes again. An applied version is durable when the call returns, and
    /// with it what comes back of the scanners and strategies. The caller tells the definitions.
    ///
    /// It asks `see` only when the draft changes a value that takes effect once its scope is flat.
    pub fn apply(
        &mut self,
        command: CommandEnvelope<ConfigApply>,
        back: &Back,
        password: Password,
        see: See<'_>,
    ) -> (Arc<Answer>, Option<ConfigOutcome>) {
        let (command_id, key) = (command.command_id, command.idempotency_key);
        let named = command.body.draft_hash;
        self.once(command_id, key, |authority| {
            let (asked, cause) = match authority.held(&named) {
                Ok(draft) => (draft.asked.clone(), draft.cause),
                Err(refused) => return (Answer::Refused(refused), None),
            };
            let change = Made {
                command_id,
                key,
                cause,
                operation: "config.apply",
            };
            let (answer, outcome) = authority.decide(change, &asked, back, password, see);
            if outcome.is_some() {
                authority.draft = None;
            }
            (answer, outcome)
        })
    }

    /// Makes one version with the values of an earlier one, or none. All the rest is as with an
    /// apply.
    pub fn rollback(
        &mut self,
        command: &CommandEnvelope<ConfigRollback>,
        back: &Back,
        password: Password,
        see: See<'_>,
    ) -> (Arc<Answer>, Option<ConfigOutcome>) {
        let (command_id, key) = (command.command_id, command.idempotency_key);
        self.once(command_id, key, |authority| {
            let asked = match authority.asked_by(&command.body) {
                Ok(asked) => asked,
                Err(refused) => return (Answer::Refused(refused), None),
            };
            let change = Made {
                command_id,
                key,
                cause: ConfigCause::Rollback,
                operation: "config.rollback",
            };
            authority.decide(change, &asked, back, password, see)
        })
    }

    /// The change is checked again as a whole. One that needs the password and does not have it is
    /// refused, and the draft stays.
    fn decide(
        &mut self,
        change: Made,
        asked: &Asked,
        back: &Back,
        password: Password,
        see: See<'_>,
    ) -> (Answer, Option<ConfigOutcome>) {
        let check = self.check(asked, back);
        if check.asks_password()
            && let Err(why) = password
        {
            return (Answer::Refused(Refused::of(why)), None);
        }
        let command_id = change.command_id;
        let outcome = match self.make_version(change, check, back, see) {
            Ok(applied) => applied,
            Err(refused) => ConfigOutcome::Rejected {
                command_id: Some(command_id),
                reason_code: refused.reason_code,
                evidence: refused.evidence,
            },
        };
        (Answer::Accepted(Accepted { command_id }), Some(outcome))
    }

    fn fields(&self) -> Vec<Field<'static>> {
        fields(self.manifest, &Defined::default())
    }

    fn check(&self, asked: &Asked, back: &Back) -> Check {
        check(&self.fields(), &self.latest, &asked.edits, back)
    }

    fn held(&self, hash: &str) -> Result<&Draft, Refused> {
        let draft = self.draft.as_ref().filter(|draft| draft.hash == hash);
        draft.ok_or_else(|| Refused::unknown("draft", hash.to_owned()))
    }

    /// What a rollback asks for. The owner may have seen the check of another latest version.
    fn asked_by(&mut self, body: &ConfigRollback) -> Result<Asked, Refused> {
        if body.base != self.latest.number {
            return Err(Refused::unknown(SETTINGS_VERSION, body.base.to_string()));
        }
        self.asked_of(body.version, body.values.clone())
    }

    /// The values of an earlier version with what the owner has corrected in them.
    fn asked_of(&mut self, version: u64, corrected: Edits) -> Result<Asked, Refused> {
        let versions = self.reader.journaled_versions();
        let versions = versions.map_err(|error| self.stop(Fault::NotRead(error)))?;
        let found = versions.into_iter().find(|found| found.number == version);
        let values = found.and_then(|found| serde_json::from_str::<Edits>(&found.body).ok());
        let values = values.ok_or_else(|| Refused::unknown(SETTINGS_VERSION, version.to_string()));
        let mut values = values?;
        // The facts of the instruments stay those of the latest version (19 §4).
        values.retain(|id, _| !is_fact(id));
        Ok(Asked::of(values, corrected, &self.fields()))
    }

    /// The answer to a change that the safety state refuses. A draft stays.
    pub fn refuse(
        &mut self,
        command_id: CommandId,
        key: IdempotencyKey,
        why: Reason,
    ) -> Arc<Answer> {
        self.answer(command_id, key, |_| Answer::Refused(Refused::of(why)))
    }

    /// The same as `once`, for a command that no outcome follows.
    fn answer(
        &mut self,
        command_id: CommandId,
        key: IdempotencyKey,
        first: impl FnOnce(&mut Self) -> Answer,
    ) -> Arc<Answer> {
        let (answer, _) = self.once(command_id, key, |authority| (first(authority), None));
        answer
    }

    /// Runs `first` only for a key that was never processed (REQ-A-017). Any other key gets its
    /// first answer, whatever the command holds this time, and no outcome.
    fn once(
        &mut self,
        command_id: CommandId,
        key: IdempotencyKey,
        first: impl FnOnce(&mut Self) -> (Answer, Option<ConfigOutcome>),
    ) -> (Arc<Answer>, Option<ConfigOutcome>) {
        if let Some(answer) = self.answers.get(&key) {
            return (Arc::clone(answer), None);
        }
        let (answer, outcome) = match self.reader.record_by_key(&key) {
            Ok(Some((_, record))) => {
                // A record that the engine made itself names no command.
                let caused_by = record.causation_id;
                let caused_by = caused_by.and_then(|id| CommandId::from_bytes(*id.as_bytes()).ok());
                let command_id = caused_by.unwrap_or(command_id);
                (Answer::Accepted(Accepted { command_id }), None)
            }
            Ok(None) => match &self.halt {
                Some(fault) => (Answer::Refused(fault.refused()), None),
                None => first(self),
            },
            Err(error) => (Answer::Refused(self.stop(Fault::NotRead(error))), None),
        };
        let answer = Arc::new(answer);
        self.answers.insert(key, Arc::clone(&answer));
        (answer, outcome)
    }

    /// Every value of the change gets its place in the one version: in force, or waiting.
    fn make_version(
        &mut self,
        change: Made,
        check: Check,
        back: &Back,
        see: See<'_>,
    ) -> Result<ConfigOutcome, Refused> {
        let edits = check.edits().map_err(Refused::problems)?;
        if let Some(why) = &back.refused {
            return Err(Refused::of(why.clone()));
        }
        let edits = self.when_flat(edits, see);
        // The authority alone makes versions, one after the other, so this is the next number in
        // the order of the hand-over.
        let (next, changes) = self.latest.after(edits);
        let version = next.number;
        let applied = ConfigVersionApplied {
            number: version,
            body: body(&next.values),
            cause: change.cause,
            changes,
        };
        // The version stands before what comes back with it: the order says which plan was its own.
        let mut events = vec![Event::ConfigVersionApplied(applied)];
        events.extend(back.events.iter().cloned());
        let command_id = change.command_id;
        match self.commit(next, Some(command_id.into()), change.key, events) {
            Ok(applied_ts_ns) => {
                tracing::info!("configuration version {version} is applied");
                // It was made for the version before.
                self.draft = None;
                Ok(ConfigOutcome::Applied {
                    command_id: Some(command_id),
                    version,
                    applied_ts_ns,
                    waiting: self.waiting(),
                })
            }
            Err(NotDone::Halted(refused)) => Err(refused),
            Err(NotDone::NotTaken) => {
                let evidence = [("operation", change.operation.into())];
                Err(Refused::new(ReasonCode::JournalBusy, evidence))
            }
        }
    }

    /// Puts every value in force that waits until its scope is flat, when it is now. The caller asks
    /// after each change of an account or a venue.
    pub fn activate(&mut self, see: See<'_>) -> Activated {
        if self.halt.is_some() {
            return Activated::Halted;
        }
        let fields = fields(self.manifest, &Defined::default());
        let waiting = self.latest.waiting.values();
        let waiting = waiting.filter(|item| item.waits_for == config::WaitsFor::NextFlat);
        let scopes = waiting.filter_map(|item| {
            let field = fields.iter().find(|field| field.id == item.field)?;
            Some((item.field.clone(), Scope::of(field)))
        });
        let scopes: BTreeMap<String, Scope> = scopes.collect();
        let flat = self.hold_flat(scopes.values().copied().collect(), see);
        let is_flat = |field: &str| scopes.get(field).is_some_and(|scope| flat.contains(scope));
        let due = self.latest.due(|item| is_flat(&item.field));
        if due.fields.is_empty() {
            return Activated::NothingDue;
        }
        let (next, fields) = self.latest.activated(&due);
        let (key, event) = (due.key(), Event::ConfigFieldsActivated(due));
        match self.commit(next, None, key, vec![event]) {
            Ok(_) => Activated::InForce(ConfigOutcome::InForce { fields }),
            Err(NotDone::NotTaken) => Activated::AskAgain,
            Err(NotDone::Halted(_)) => Activated::Halted,
        }
    }

    /// The edits, where a value waits for nothing when its scope is flat now.
    fn when_flat(&self, edits: Vec<(Edit, Scope)>, see: See<'_>) -> Vec<Edit> {
        let waits = |edit: &Edit| edit.waits_for == WaitsFor::NextFlat;
        let scopes = edits.iter().filter(|(edit, _)| waits(edit));
        let flat = self.hold_flat(scopes.map(|(_, scope)| *scope).collect(), see);
        let edits = edits.into_iter().map(|(mut edit, scope)| {
            if waits(&edit) && flat.contains(&scope) {
                edit.waits_for = WaitsFor::Nothing;
            }
            edit
        });
        edits.collect()
    }

    /// Those of the scopes that are flat. From here to the end of the commit no entry is approved in
    /// them: a value never takes effect under new exposure (18).
    fn hold_flat(&self, mut scopes: Vec<Scope>, see: See<'_>) -> Vec<Scope> {
        let mut keep_flat = |scopes: &mut Vec<Scope>| {
            if !scopes.is_empty() {
                let seen = see();
                scopes.retain(|scope| scope.is_flat(&seen));
            }
        };
        keep_flat(&mut scopes);
        self.in_force.hold(scopes.clone());
        // An entry that was approved before the hold is seen now, and there is none after it.
        keep_flat(&mut scopes);
        self.in_force.hold(scopes.clone());
        scopes
    }

    /// Hands the records over. Once they are durable, `next` is the latest version and its values
    /// are in force.
    fn commit(
        &mut self,
        next: Latest,
        causation_id: Option<LinkedId>,
        key: IdempotencyKey,
        events: Vec<Event>,
    ) -> Result<TsNs, NotDone> {
        let Some(config) = EffectiveConfig::of(&next) else {
            // Every value has gone through the check of its setting, so nothing comes here.
            self.in_force.hold(Vec::new());
            return Err(NotDone::NotTaken);
        };
        match self.recorder.commit(causation_id, key, events) {
            Ok(ts_ns) => {
                self.latest = next;
                self.in_force.replace(config);
                Ok(ts_ns)
            }
            Err(Fault::Journal(JournalError::Full)) => {
                self.in_force.hold(Vec::new());
                Err(NotDone::NotTaken)
            }
            // The records may be stored all the same, so what is held stays held.
            Err(fault) => Err(NotDone::Halted(self.stop(fault))),
        }
    }

    /// Halts and logs it. A later fault neither takes the place of the first nor leaves a line.
    fn stop(&mut self, fault: Fault) -> Refused {
        let fault = self.halt.get_or_insert_with(|| {
            tracing::error!(
                "the command is not confirmed, and no more changes are taken until a restart: \
                 {fault}"
            );
            fault
        });
        fault.refused()
    }
}

/// How much the refusal of a bundle says at most.
const PROBLEM_CHARS: usize = 300;

/// The noun for a version in a refusal.
const SETTINGS_VERSION: &str = "settings version";

/// What a version is made for.
struct Made {
    command_id: CommandId,
    key: IdempotencyKey,
    cause: ConfigCause,
    /// The name of the command.
    operation: &'static str,
}

/// Why the values of a record are not in force.
enum NotDone {
    /// The journal took nothing of it and goes on, and so does the authority.
    NotTaken,
    Halted(Refused),
}

/// Tries whether this build can start on the stored settings and brings none over: an update asks it
/// before anything is journaled (08 §Update by hand).
pub(crate) fn try_stored(reader: &mut Reader) -> Result<(), StartError> {
    stored(reader, &THIS_BUILD).map(drop)
}

/// The shipped values. Those of the scanners and the strategies are in their definitions.
fn defaults(manifest: &[Entry]) -> Values {
    let fields = fields(manifest, &Defined::default()).into_iter();
    fields.map(|field| (field.id, field.default)).collect()
}

/// Makes the records and hands them to the journal.
struct Recorder {
    journal: Arc<JournalWriter>,
    clock: Arc<dyn Clock>,
    ids: Box<dyn IdSource>,
}

impl Recorder {
    /// Journals a version that no command asked for.
    fn make(
        &mut self,
        latest: &Latest,
        cause: ConfigCause,
        changes: Vec<ConfigChange>,
    ) -> Result<(), Fault> {
        let version = latest.number;
        let applied = ConfigVersionApplied {
            number: version,
            body: body(&latest.values),
            cause,
            changes,
        };
        let key = match cause {
            ConfigCause::Update => update_key(&applied.version()),
            _ => baseline_key(&applied.version()),
        };
        self.commit(None, key, vec![Event::ConfigVersionApplied(applied)])?;
        if cause == ConfigCause::Update {
            tracing::info!("configuration version {version} brings the settings to this build");
        }
        Ok(())
    }

    /// Journals that the start puts these waiting values in force.
    fn activate(&mut self, due: ConfigFieldsActivated) -> Result<(), Fault> {
        let (key, event) = (due.key(), Event::ConfigFieldsActivated(due));
        self.commit(None, key, vec![event]).map(drop)
    }

    /// Hands the records over as one item and returns their time once they are durable. The
    /// authority waits here and nowhere else.
    fn commit(
        &mut self,
        causation_id: Option<LinkedId>,
        idempotency_key: IdempotencyKey,
        events: Vec<Event>,
    ) -> Result<TsNs, Fault> {
        let (ts_ns, mono_ns) = (self.clock.ts_ns(), self.clock.mono_ns());
        let records = events.into_iter().map(|event| {
            Ok(Record {
                event_id: EventId::draw(&mut *self.ids, ts_ns)?,
                stream: Stream::Config,
                ts_ns,
                mono_ns,
                causation_id,
                correlation_id: None,
                idempotency_key,
                event,
            })
        });
        let records = records.collect::<Result<_, _>>().map_err(Fault::Id)?;
        let handed = self.journal.hand_over(records).map_err(Fault::Journal)?;
        let durable = self.journal.wait_durable(handed.end.saturating_sub(1));
        durable.map_err(Fault::Journal)?;
        Ok(ts_ns)
    }
}

/// The field ids of a draft with what is wrong with each.
type Problems = Vec<(String, String)>;

/// The name of a draft: the SHA-256 of the number of its base in decimal, one space and its values
/// as `body` writes them. The number ends at the space, and JSON writes two different sets of
/// values differently, so no two drafts have the same bytes. The scanners and strategies of a bundle
/// follow after one more space, when it has any.
fn draft_hash(base: u64, edits: &Edits, carried: &[Carried]) -> String {
    let mut bytes = format!("{base} {}", body(edits));
    if !carried.is_empty() {
        bytes = format!("{bytes} {}", bundle::written(carried));
    }
    hex(PayloadHash::of(bytes.as_bytes()).as_bytes())
}

/// The one written form of values: a flat, compact JSON object, the ids in ascending order.
fn body<V: Serialize>(values: &BTreeMap<String, V>) -> String {
    json!(values).to_string()
}

/// Lower-case, as the table and the contract write a hash.
fn hex(hash: &[u8; 32]) -> String {
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

impl Refused {
    fn new<const N: usize>(reason_code: ReasonCode, evidence: [(&str, Value); N]) -> Self {
        let evidence = evidence.map(|(name, value)| (name.to_owned(), value));
        Self {
            reason_code,
            evidence: evidence.into_iter().collect(),
        }
    }

    fn of(why: Reason) -> Self {
        Self {
            reason_code: why.code,
            evidence: in_json(why.evidence),
        }
    }

    fn unknown(kind: &str, id: String) -> Self {
        let evidence = [("kind", kind.into()), ("id", id.into())];
        Self::new(ReasonCode::UnknownId, evidence)
    }

    fn problems(problems: Problems) -> Self {
        let problems = problems.into_iter();
        let problems = problems.map(|(field, problem)| json!({"field": field, "problem": problem}));
        let evidence = [
            ("target", "config".into()),
            ("problems", problems.collect()),
        ];
        Self::new(ReasonCode::ConfigValidationFailed, evidence)
    }
}

/// What stops the authority until a restart.
#[derive(Debug)]
pub enum Fault {
    /// The record got no id, so it was not handed over.
    Id(IdError),
    /// The journal did not confirm the record. After a commit error a restart shows whether it is
    /// stored.
    Journal(JournalError),
    /// Whether a key was processed before cannot be read.
    NotRead(ReadError),
}

impl Fault {
    /// The invariant of 20 that failed.
    pub fn invariant(&self) -> HaltCause {
        match self {
            Self::Id(_) | Self::Journal(_) => HaltCause::JournalAppendFailures,
            Self::NotRead(_) => HaltCause::DatabaseIntegrity,
        }
    }

    /// The refusal of every command after it.
    fn refused(&self) -> Refused {
        let evidence = [("halt_reason", self.invariant().to_string().into())];
        Refused::new(ReasonCode::HaltedResumeRequired, evidence)
    }
}

impl Halting for Fault {
    /// A journal that only has no room at this moment has not failed.
    fn halts(&self) -> Option<HaltCause> {
        let has_no_room = matches!(self, Self::Journal(JournalError::Full));
        (!has_no_room).then(|| self.invariant())
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Id(error) => error.fmt(f),
            Self::Journal(error) => error.fmt(f),
            Self::NotRead(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Fault {}

/// Why there is no authority. Nothing stored was repaired or replaced.
#[derive(Debug)]
pub enum StartError {
    NotOpened(OpenError),
    /// The journal did not confirm the version that the start had to make.
    Fault(Fault),
    NotRead(ReadError),
    /// The newest version of the tables, by its number and its body, is not that of the journal.
    /// These are the numbers, `None` where there is no version.
    NotThatOfTheJournal {
        tables: Option<u64>,
        journal: Option<u64>,
    },
    /// The stored hash of this version is not that of its body.
    OtherHash {
        version: u64,
    },
    /// The latest version cannot be brought to this build, because no record names a value for what
    /// does not fit (18).
    NotFitting {
        version: u64,
        error: ConfigReadError,
    },
    /// The version has no value for a setting that this build reads.
    Incomplete {
        version: u64,
    },
}

impl StartError {
    /// The refusal of the owner's stored settings (18). `None`: they are not at fault, but the file
    /// or the journal is.
    pub fn reason(&self) -> Option<Reason> {
        let version = match self {
            Self::NotOpened(_) | Self::Fault(_) => return None,
            // No version could be found.
            Self::NotRead(_) => 0,
            Self::NotThatOfTheJournal { tables, .. } => tables.unwrap_or_default(),
            Self::OtherHash { version }
            | Self::NotFitting { version, .. }
            | Self::Incomplete { version } => *version,
        };
        let version = i64::try_from(version).unwrap_or(i64::MAX);
        let evidence = [
            ("version", EvidenceValue::Integer(version)),
            ("problem", EvidenceValue::Text(self.to_string())),
        ];
        Some(Reason::new(ReasonCode::ConfigNotReadable, evidence))
    }
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOpened(error) => error.fmt(f),
            Self::Fault(fault) => fault.fmt(f),
            Self::NotThatOfTheJournal { tables, journal } => {
                let number = |newest: &Option<u64>| newest.map_or("none".into(), |n| n.to_string());
                write!(
                    f,
                    "the newest configuration version of the tables, {}, is not that of the \
                     journal, {}, by its number or its body",
                    number(tables),
                    number(journal)
                )
            }
            Self::OtherHash { version } => write!(
                f,
                "the stored hash of configuration version {version} is not that of its body"
            ),
            Self::NotRead(error) => error.fmt(f),
            Self::NotFitting { error, .. } => error.fmt(f),
            Self::Incomplete { version } => write!(
                f,
                "configuration version {version} lacks a value of a setting that this build reads"
            ),
        }
    }
}

impl std::error::Error for StartError {}

/// The tests of the engine use the body of a version too.
#[cfg(test)]
pub(crate) mod tests {
    mod activation;
    pub(crate) mod changes;

    use super::*;
    use api::read::config::{answer, section};
    use intellect_core::calendar::ClockTime;
    use intellect_core::config::{
        Activation, Level, MANIFEST, MODE_FIELDS, Range, Scope, Shipped, ValueType, Widget, read,
    };
    use intellect_core::id::RandomIds;
    use intellect_core::num::{CurrencyCode, Money, Pct, Px};
    use intellect_core::scope::OptionClass;
    use intellect_core::time::{MonoNs, VirtualClock};
    use serde_json::{from_value, to_value};
    use std::fs;
    use std::sync::atomic::{AtomicI64, Ordering};
    use storage::journal::CHECKPOINT_THRESHOLD;
    use storage::read::{Configuration, WaitingRow};

    const KEEP: &str = "backups.keep";
    const BACKUPS: &str = "Updates & Backups";
    /// 2026-01-01.
    const NOW: i64 = 1_767_225_600_000_000_000;

    /// Removes the last cell of a small table or index in a database file, if it has one. That is the
    /// newest row of a table, and in an index its entry when the keys rise. `root` is the number of
    /// its first page.
    pub(crate) fn remove_newest(content: &mut [u8], root: usize) {
        const PAGE: usize = 4096;
        assert_eq!(content[16..18], [16, 0]);
        let start_of = |number: u32| (usize::try_from(number).unwrap() - 1) * PAGE;
        let page = (root - 1) * PAGE;
        if content[page] == 0x05 {
            // Two rows that do not fit on one page have a page each. The first one moves to the
            // root, and both pages go to the free list, whose first page names the other.
            let number = |at: usize| u32::from_be_bytes(content[at..at + 4].try_into().unwrap());
            let cell = usize::from(u16::from_be_bytes([content[page + 12], content[page + 13]]));
            let (first, second) = (number(page + cell), number(page + 8));
            for (at, kind) in [
                (page, 0x05),
                (start_of(first), 0x0d),
                (start_of(second), 0x0d),
            ] {
                assert_eq!((content[at], &content[at + 3..at + 5]), (kind, &[0, 1][..]));
            }
            assert_eq!(content[32..40], [0; 8]);
            let leaf = start_of(first);
            content.copy_within(leaf..leaf + PAGE, page);
            for (at, number) in [
                (32, first),
                (36, 2),
                (leaf, 0),
                (leaf + 4, 1),
                (leaf + 8, second),
            ] {
                content[at..at + 4].copy_from_slice(&number.to_be_bytes());
            }
            return;
        }
        let page = &mut content[page..page + PAGE];
        // A leaf of a table or of an index, with fewer than 256 cells.
        assert!(matches!(page[0], 0x0d | 0x0a) && page[3] == 0);
        let Some(left) = page[4].checked_sub(1) else {
            return;
        };
        page[4] = left;
        // The free space now ends at the cell before it, or at the end of the page.
        let before = 6 + 2 * usize::from(left);
        let start = [page[before], page[before + 1]];
        page[5..7].copy_from_slice(if left == 0 { &[16, 0] } else { &start });
    }

    /// A fresh data directory under the system's temporary folder, removed at the end of the test.
    pub(super) struct Temp(DataDir);

    impl Temp {
        pub(super) fn new(test: &str) -> Self {
            let name = format!("intellect-config-{}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir(&dir).unwrap();
            Self(DataDir::open(Some(&dir)).unwrap())
        }

        pub(super) fn journal(&self) -> Arc<JournalWriter> {
            Arc::new(JournalWriter::start(&self.0, CHECKPOINT_THRESHOLD).unwrap())
        }

        /// The authority on this journal, with a clock that stands at `NOW`.
        fn authority(&self, journal: &Arc<JournalWriter>) -> Result<ConfigAuthority, StartError> {
            self.authority_as(&THIS_BUILD, journal)
        }

        /// The same of another build.
        pub(super) fn authority_as(
            &self,
            build: &Build,
            journal: &Arc<JournalWriter>,
        ) -> Result<ConfigAuthority, StartError> {
            let clock = Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5)));
            let journal = Arc::clone(journal);
            ConfigAuthority::start_as(build, &self.0, journal, clock, Box::new(RandomIds))
        }

        fn start(&self) -> ConfigAuthority {
            self.authority(&self.journal()).unwrap()
        }

        /// What ends the start, and the version that `CONFIG_NOT_READABLE` names when the stored
        /// settings are at fault.
        fn start_error(&self, journal: &Arc<JournalWriter>) -> (Option<Value>, String) {
            let error = self.authority(journal).err().unwrap();
            let text = error.to_string();
            let version = error.reason().map(|reason| {
                assert_eq!(reason.code, ReasonCode::ConfigNotReadable);
                assert!(reason.fits_schema(), "{reason:?}");
                let evidence = to_value(&reason.evidence).unwrap();
                assert_eq!(evidence["problem"], text);
                evidence["version"].clone()
            });
            (version, text)
        }

        pub(super) fn reader(&self) -> Reader {
            Reader::open(&self.0).unwrap()
        }

        /// The highest committed version. Nothing waits beside it.
        pub(super) fn stored(&self) -> (u64, String) {
            let stored = self.reader().configuration().unwrap().unwrap();
            assert_eq!(stored.waiting, []);
            (stored.version, stored.body)
        }

        /// The committed record of command `n` and its `seq`.
        fn record(&self, n: u8) -> Option<(u64, Record)> {
            self.reader().record_by_key(&key(n)).unwrap()
        }

        /// Changes the last byte of each place in the file that holds `bytes`. Only one of them is
        /// read, and a page that was split can keep an old copy.
        fn damage(&self, bytes: &[u8]) {
            // The writer, closing as the last connection, moves the write-ahead log into the file.
            drop(self.journal());
            let file = self.0.intellect_db();
            let mut content = fs::read(&file).unwrap();
            let windows = content.windows(bytes.len()).enumerate();
            let places = windows.filter(|(_, at)| *at == bytes).map(|(at, _)| at);
            let places: Vec<usize> = places.collect();
            assert!(!places.is_empty());
            for place in places {
                content[place + bytes.len() - 1] ^= 1;
            }
            fs::write(&file, content).unwrap();
        }

        /// Removes the newest row of each of these tables, and its entry in each of these indexes.
        fn remove_newest(&self, roots: &[usize]) {
            drop(self.journal());
            let file = self.0.intellect_db();
            let mut content = fs::read(&file).unwrap();
            for root in roots {
                remove_newest(&mut content, *root);
            }
            fs::write(&file, content).unwrap();
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.0.path());
        }
    }

    fn key(n: u8) -> IdempotencyKey {
        IdempotencyKey::from_bytes([n; 32])
    }

    fn command_id(n: u8) -> CommandId {
        let id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000 + u128::from(n);
        CommandId::from_bytes(id.to_be_bytes()).unwrap()
    }

    /// Command `n` has an id and a key of its own.
    fn command<B>(n: u8, body: B) -> CommandEnvelope<B> {
        CommandEnvelope {
            command_id: command_id(n),
            idempotency_key: key(n),
            body,
        }
    }

    fn values<const N: usize>(values: [(&str, i64); N]) -> Values {
        let values = values.map(|(id, value)| (id.to_owned(), SettingValue::Int(value)));
        values.into()
    }

    /// From now on the authority looks for its keys here.
    pub(crate) fn read_from(authority: &mut ConfigAuthority, reader: Reader) {
        authority.reader = reader;
    }

    /// The body of a version with this `backups.keep` and the shipped values beside it.
    pub(crate) fn body_with(keep: i64) -> String {
        let mut every = defaults(MANIFEST);
        every.extend(values([(KEEP, keep)]));
        body(&every)
    }

    /// The same as the page sends it.
    fn sent<const N: usize>(values: [(&str, i64); N]) -> Edits {
        let number = config::SettingValue::Int;
        let values = values.map(|(id, value)| (id.to_owned(), number(value)));
        values.into()
    }

    /// The answer in one form for all its kinds, without the message that the contract adds.
    fn shown(answer: &Answer) -> Value {
        match answer {
            Answer::DraftSaved(saved) => to_value(saved).unwrap(),
            Answer::Checked(checked) => to_value(checked).unwrap(),
            Answer::Accepted(accepted) => to_value(accepted).unwrap(),
            Answer::Refused(refused) => json!({
                "reason_code": refused.reason_code.to_string(),
                "evidence": refused.evidence,
            }),
        }
    }

    fn accepted(n: u8) -> Value {
        json!({ "command_id": format!("019b76da-a87b-7f5a-875c-{n:012x}") })
    }

    fn unknown(hash: &str) -> Value {
        let evidence = json!({"kind": "draft", "id": hash});
        json!({"reason_code": "UNKNOWN_ID", "evidence": evidence})
    }

    fn halted(invariant: &str) -> Value {
        let evidence = json!({"halt_reason": invariant});
        json!({"reason_code": "HALTED_RESUME_REQUIRED", "evidence": evidence})
    }

    fn save<const N: usize>(
        authority: &mut ConfigAuthority,
        n: u8,
        edits: [(&str, i64); N],
    ) -> Value {
        let values = sent(edits);
        shown(&authority.save_draft(command(n, ConfigSaveDraft { values })))
    }

    /// Saves the edits and returns their hash.
    fn saved<const N: usize>(
        authority: &mut ConfigAuthority,
        n: u8,
        edits: [(&str, i64); N],
    ) -> String {
        let answer = save(authority, n, edits);
        assert_eq!(answer["command_id"], accepted(n)["command_id"]);
        answer["draft_hash"].as_str().unwrap().to_owned()
    }

    /// Nobody asks what is open when no value of a draft waits for that.
    fn not_asked() -> Vec<SeenVenue> {
        panic!("asked what is open");
    }

    fn apply_of(hash: &str) -> ConfigApply {
        ConfigApply {
            draft_hash: hash.to_owned(),
            reauth: None,
        }
    }

    /// What the owner's side says to a command without the password.
    fn no_password() -> Password {
        let evidence = [("operation", EvidenceValue::Text("the command".to_owned()))];
        Err(Reason::new(ReasonCode::ReauthRequired, evidence))
    }

    /// The answer, and the outcome or null.
    fn apply(authority: &mut ConfigAuthority, n: u8, hash: &str) -> (Value, Value) {
        let (apply, back) = (command(n, apply_of(hash)), Back::default());
        let applied = authority.apply(apply, &back, no_password(), &mut not_asked);
        told(n, applied)
    }

    /// The answer to command `n`, and its outcome or null. The outcome names the command, and here
    /// it is without that name.
    fn told(n: u8, (answer, outcome): (Arc<Answer>, Option<ConfigOutcome>)) -> (Value, Value) {
        let mut outcome = to_value(outcome).unwrap();
        if let Some(fields) = outcome.as_object_mut() {
            let named = fields.remove("command_id");
            assert_eq!(named.as_ref(), accepted(n).get("command_id"));
        }
        (shown(&answer), outcome)
    }

    /// Saves the edits with command `n`, applies them with command `n + 1` and returns the outcome.
    fn change<const N: usize>(
        authority: &mut ConfigAuthority,
        n: u8,
        edits: [(&str, i64); N],
    ) -> Value {
        let hash = saved(authority, n, edits);
        let (answer, outcome) = apply(authority, n + 1, &hash);
        assert_eq!(answer, accepted(n + 1));
        outcome
    }

    fn applied(version: u64) -> Value {
        json!({"state": "APPLIED", "version": version, "applied_ts_ns": NOW, "waiting": []})
    }

    fn rejected(problems: Value) -> Value {
        json!({
            "state": "REJECTED",
            "reason_code": "CONFIG_VALIDATION_FAILED",
            "evidence": {"target": "config", "problems": problems},
        })
    }

    fn snapshot(authority: &ConfigAuthority) -> Value {
        to_value(authority.snapshot()).unwrap()
    }

    fn not_readable(version: u64, problem: &str) -> (Option<Value>, String) {
        (Some(json!(version)), problem.to_owned())
    }

    /// The record of a version that somebody else hands over.
    pub(crate) fn foreign(number: u64, body: &str, changes: Vec<ConfigChange>) -> Record {
        Record {
            event_id: EventId::draw(&mut RandomIds, TsNs(NOW)).unwrap(),
            stream: Stream::Config,
            ts_ns: TsNs(NOW),
            mono_ns: MonoNs(5),
            causation_id: None,
            correlation_id: None,
            idempotency_key: key(250),
            event: Event::ConfigVersionApplied(ConfigVersionApplied {
                number,
                body: body.to_owned(),
                cause: ConfigCause::OwnerEdit,
                changes,
            }),
        }
    }

    fn line(field: &str, [old, new]: [&str; 2]) -> ConfigChange {
        ConfigChange {
            field: field.to_owned(),
            old: old.to_owned(),
            new: new.to_owned(),
            reason: None,
            waits_for: WaitsFor::Nothing,
            old_was_waiting: false,
        }
    }

    #[test]
    fn a_new_directory_holds_version_1_with_the_defaults_and_a_later_start_adds_nothing() {
        let temp = Temp::new("new");
        // The defaults of 18.
        let body = concat!(
            r#"{"backups.keep":14,"expiry.liquidation_offset_min":15,"#,
            r#""journal.hang_limit_ms":1000,"ladder.reprices":3,"ladder.rung_interval_ms":1000,"#,
            r#""ladder.ticks_below_bid":2,"manual.preflight_token_ttl_s":10,"#,
            r#""market.feed_down_s":60,"market.feed_stale_s":15,"#,
            r#""market.option_bar_sessions":10,"md.exec_quote_max_age_ms":2000,"#,
            r#""md.history.entry_gate_coverage_pct":"100.00","owner.session_hours":12,"#,
            r#""risk.capital_cap":null,"risk.fat_finger_pct":"0.20","risk.intent_ttl_ms":2000,"#,
            r#""risk.max_daily_loss_account":"0.00","risk.max_daily_loss_owner":"1000.00","#,
            r#""risk.max_open_positions":5,"risk.max_orders_per_second":5,"#,
            r#""risk.max_position_cost_pct":"20.00","risk.max_qty_per_contract":50,"#,
            r#""risk.per_trade_risk_pct":"1.00","risk.size_on_full_premium":true,"#,
            r#""shield.day.extension_loss_enabled":false,"shield.day.extension_loss_pct":"0.08","#,
            r#""shield.day.hard_stop_pct":"0.60","shield.day.max_hold_action":"market_sell","#,
            r#""shield.day.max_hold_custom_pct":"0.00","shield.day.max_hold_minutes":60,"#,
            r#""shield.day.soft_stop_enabled":true,"shield.day.soft_stop_modify_pct":"0.25","#,
            r#""shield.day.soft_stop_pct":"0.30","shield.day.stale_sell_enabled":true,"#,
            r#""shield.day.stale_sell_gap_pct":"0.20","shield.day.time_stop_extension_minutes":5,"#,
            r#""shield.day.time_stop_minutes":15,"shield.day.time_stop_negative_trail_pct":"0.02","#,
            r#""shield.day.time_stop_trail_pct":"0.05","shield.fresh_bid_max_age_s":15,"#,
            r#""shield.rapid.extension_loss_enabled":false,"shield.rapid.extension_loss_pct":"0.06","#,
            r#""shield.rapid.hard_stop_pct":"0.20","shield.rapid.max_hold_action":"market_sell","#,
            r#""shield.rapid.max_hold_custom_pct":"0.00","shield.rapid.max_hold_minutes":10,"#,
            r#""shield.rapid.soft_stop_enabled":false,"shield.rapid.soft_stop_modify_pct":"0.20","#,
            r#""shield.rapid.soft_stop_pct":"0.25","shield.rapid.stale_sell_enabled":false,"#,
            r#""shield.rapid.stale_sell_gap_pct":"0.20","#,
            r#""shield.rapid.time_stop_extension_minutes":2,"shield.rapid.time_stop_minutes":6,"#,
            r#""shield.rapid.time_stop_negative_trail_pct":"0.01","#,
            r#""shield.rapid.time_stop_trail_pct":"0.03","#,
            r#""sim.latency_ms":250,"sim.slippage_ticks":1,"#,
            r#""studio.max_conditions_per_scanner":12,"studio.max_group_depth":3,"#,
            r#""trade.cancel_entry_remainder_on_flat":true,"#,
            r#""venue.ibkr.account_summary_max_age_s":200,"#,
            r#""venue.tastytrade.account_summary_max_age_s":30}"#,
        );
        for _ in 0..2 {
            let authority = temp.start();
            assert_eq!(snapshot(&authority), json!({"version": 1, "waiting": []}));
            assert_eq!(temp.stored(), (1, body.to_owned()));
            assert_eq!(authority.recorder.journal.durable_seq(), 1);
        }
        // Computed outside this program: SHA-256 of `DEFAULTS` and the 32 bytes of SHA-256(body).
        let key = "5b5e2c14ebc5eaa00e4c2d730b879144a49fa3be8f4cd92b1ffb00aa271c9e06";
        let found = temp.reader().record_by_key(&key.parse().unwrap());
        let (seq, record) = found.unwrap().unwrap();
        let mut expected = foreign(1, body, vec![]);
        expected.event_id = record.event_id;
        expected.idempotency_key = key.parse().unwrap();
        let Event::ConfigVersionApplied(event) = &mut expected.event else {
            panic!("not a version: {expected:?}");
        };
        event.cause = ConfigCause::Defaults;
        assert_eq!((seq, record), (1, expected));
    }

    #[test]
    fn t_cfg_003_each_draft_makes_one_version_with_its_lines_and_the_section_reads_it() {
        let temp = Temp::new("versions");
        let clock = Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5)));
        let time: Arc<dyn Clock> = Arc::clone(&clock) as _;
        let ids = Box::new(RandomIds);
        let mut authority = ConfigAuthority::start(&temp.0, temp.journal(), time, ids).unwrap();
        for (n, version, old, new) in [(10, 2, 14, 15), (20, 3, 15, 14), (30, 4, 14, 15)] {
            let at = NOW + i64::from(n);
            clock.set(TsNs(at), MonoNs(at));
            let mut expected = applied(version);
            expected["applied_ts_ns"] = json!(at);
            assert_eq!(change(&mut authority, n, [(KEEP, new)]), expected);

            let state = json!({"version": version, "waiting": []});
            assert_eq!(snapshot(&authority), state);
            let body = body_with(new);
            assert_eq!(temp.stored(), (version, body.clone()));
            let read = to_value(section(&mut temp.reader(), BACKUPS).unwrap()).unwrap();
            let served = json!({"version": version, "values": {KEEP: new}, "waiting": []});
            assert_eq!(read, served);

            let (seq, record) = temp.record(n + 1).unwrap();
            let lines = vec![line(KEEP, [&old.to_string(), &new.to_string()])];
            let expected = Record {
                event_id: record.event_id,
                ts_ns: TsNs(at),
                mono_ns: MonoNs(at),
                causation_id: Some(command_id(n + 1).into()),
                idempotency_key: key(n + 1),
                ..foreign(version, &body, lines)
            };
            assert_eq!((seq, record), (version, expected));
        }
    }

    #[test]
    fn t_cfg_003_a_draft_with_a_refused_value_makes_no_version_and_applies_nothing() {
        let temp = Temp::new("refused");
        let mut authority = temp.start();
        let bounds = |value: i64| format!("{value} is outside the bounds 3 to 90");
        let keep = |problem: String| json!([{"field": KEEP, "problem": problem}]);
        let other = json!({"field": "other", "problem": "the manifest has no such field"});
        let nothing = || keep("14 is its value already, so it changes nothing".to_owned());
        let other_type = || keep("the setting does not take such a value".to_owned());
        let [text, items] = [
            config::SettingValue::Text("15".to_owned()),
            config::SettingValue::List(vec![]),
        ]
        .map(|value| Edits::from([(KEEP.to_owned(), value)]));
        for (n, edits, problems) in [
            (10, sent([(KEEP, 2)]), keep(bounds(2))),
            (20, sent([(KEEP, 91)]), keep(bounds(91))),
            (30, sent([("other", 5)]), json!([other])),
            // The good value beside it is not applied.
            (40, sent([(KEEP, 15), ("other", 5)]), json!([other])),
            (
                50,
                sent([(KEEP, 2), ("other", 5)]),
                json!([keep(bounds(2))[0], other]),
            ),
            (60, sent([(KEEP, 14)]), nothing()),
            (63, text, other_type()),
            (66, items, other_type()),
            (70, sent([]), json!([])),
        ] {
            let saved = authority.save_draft(command(n, ConfigSaveDraft { values: edits }));
            let hash = shown(&saved)["draft_hash"].as_str().unwrap().to_owned();
            let (answer, outcome) = apply(&mut authority, n + 1, &hash);
            assert_eq!(answer, accepted(n + 1));
            assert_eq!(outcome, rejected(problems));
            assert_eq!(temp.stored(), (1, body_with(14)));
            assert_eq!(authority.recorder.journal.durable_seq(), 1);
            // The accepted apply has ended the draft.
            let (answer, outcome) = apply(&mut authority, n + 2, &hash);
            assert_eq!((answer, outcome), (unknown(&hash), Value::Null));
        }
        // Nothing of them is left behind: the line starts from 14.
        assert_eq!(change(&mut authority, 80, [(KEEP, 16)]), applied(2));
        let (_, record) = temp.record(81).unwrap();
        let Event::ConfigVersionApplied(event) = record.event else {
            panic!("not a version: {record:?}");
        };
        assert_eq!(event.changes, [line(KEEP, ["14", "16"])]);
    }

    #[test]
    fn a_draft_is_named_by_the_hash_of_its_base_and_its_values() {
        // Computed outside this program with `shasum -a 256`, of the texts
        // `1 {"backups.keep":15}`, `2 {"backups.keep":15}` and `1 {"a\"b":-1,"backups.keep":15}`.
        let vectors = [
            "b6bc3bfc36ef8eccf95294926e77af8e8c7215be84ddc8b7da83964b0fd0a635",
            "b93c51a4ee7ab61e6b7d87866f45d4812f6d1abcbbe9e8f05d55619f54a09d74",
            "9892d4b5bec2c320c46ba559109b25a6898b0501b4c4c6e43ed792429db3fd42",
        ];
        let keep = sent([(KEEP, 15)]);
        assert_eq!(draft_hash(1, &keep, &[]), vectors[0]);
        assert_eq!(draft_hash(2, &keep, &[]), vectors[1]);
        let two = sent([(KEEP, 15), ("a\"b", -1)]);
        assert_eq!(draft_hash(1, &two, &[]), vectors[2]);

        let temp = Temp::new("name");
        let mut authority = temp.start();
        let first = saved(&mut authority, 1, [(KEEP, 15)]);
        assert_eq!(first, vectors[0]);
        let other = saved(&mut authority, 2, [(KEEP, 16)]);
        assert_ne!(other, first);
        // The second save has replaced the first. The refused apply leaves the draft held.
        let refused = apply(&mut authority, 3, &first);
        assert_eq!(refused, (unknown(&first), Value::Null));
        // Only the whole hash names it, and it is still held after each of these.
        for (n, part) in [(20, ""), (21, &other[..63]), (22, &format!("{other}0"))] {
            let refused = apply(&mut authority, n, part);
            assert_eq!(refused, (unknown(part), Value::Null));
        }
        assert_eq!(apply(&mut authority, 4, &other).1, applied(2));
        // The same edits on another base, saved twice.
        assert_eq!(saved(&mut authority, 5, [(KEEP, 15)]), vectors[1]);
        assert_eq!(saved(&mut authority, 6, [(KEEP, 15)]), vectors[1]);
        assert_eq!(apply(&mut authority, 7, vectors[1]).1, applied(3));
        // An applied draft and one of an earlier base are no longer held.
        for (n, hash) in [(8, vectors[1]), (9, &other), (10, &first), (11, "")] {
            let refused = apply(&mut authority, n, hash);
            assert_eq!(refused, (unknown(hash), Value::Null));
        }
        assert_eq!(temp.stored().0, 3);
    }

    #[test]
    fn the_body_is_one_flat_object_with_its_ids_in_ascending_order() {
        let written = body(&values([("b", -2), ("a.c", 1), ("a\"é\n", 3)]));
        assert_eq!(written, "{\"a\\\"é\\n\":3,\"a.c\":1,\"b\":-2}");
        assert_eq!(body(&values([])), "{}");
    }

    pub(super) const fn entry(id: &'static str, value_type: ValueType) -> Entry {
        Entry {
            id,
            section: "",
            label: "",
            help: "",
            level: Level::Basic,
            value_type,
            unit: None,
            factor: None,
            scope: Scope::Global,
            activation: Activation::Hot,
            ui_widget: Widget::Number,
        }
    }

    pub(super) const fn from_0_to_9(default: Shipped<i64>) -> ValueType {
        let (min, max) = (0, Some(9));
        ValueType::Int(Range { min, max, default })
    }

    /// The version that these checked edits make, and its lines.
    fn after(latest: &Latest, edits: Vec<(Edit, flat::Scope)>) -> (Latest, Vec<ConfigChange>) {
        latest.after(edits.into_iter().map(|(edit, _)| edit).collect())
    }

    #[test]
    fn a_line_is_made_for_each_value_that_differs_and_every_problem_is_named() {
        let manifest = ["a", "b", "c", "d"].map(|id| entry(id, from_0_to_9(Shipped::One(5))));
        let fields = fields(&manifest, &Defined::default());
        let latest = Latest::first(values([("a", 1), ("b", 2), ("c", 3), ("d", 4)]));
        let check = |edits| check(&fields, &latest, &edits, &Back::default()).edits();
        let edits = check(sent([("d", 9), ("b", 2), ("a", 0)])).unwrap();
        let (next, lines) = after(&latest, edits);
        assert_eq!(lines, [line("a", ["1", "0"]), line("d", ["4", "9"])]);
        // Every other value of the latest version is in the new one too.
        let values = values([("a", 0), ("b", 2), ("c", 3), ("d", 9)]);
        assert_eq!((next.number, next.values), (2, values));
        assert!(next.waiting.is_empty());

        let problem = |id: &str, text: &str| (id.to_owned(), text.to_owned());
        let refused = vec![
            problem("a", "-1 is outside the bounds 0 to 9"),
            problem("d", "10 is outside the bounds 0 to 9"),
            problem("e", "the manifest has no such field"),
        ];
        let edits = sent([("a", -1), ("b", 2), ("c", 4), ("d", 10), ("e", 1)]);
        assert_eq!(check(edits), Err(refused));
        let same = vec![
            problem("b", "2 is its value already, so it changes nothing"),
            problem("c", "3 is its value already, so it changes nothing"),
        ];
        assert_eq!(check(sent([("b", 2), ("c", 3)])), Err(same));
    }

    const fn share(hundredths: i64) -> Pct {
        Pct::from_micros(hundredths * 10_000)
    }

    const fn usd(dollars: i128) -> Money {
        Money::from_micros(dollars * 1_000_000, CurrencyCode::Usd)
    }

    /// A setting of every type.
    const EVERY_TYPE: &[Entry] = &[
        entry("flag", ValueType::Flag(Shipped::One(false))),
        entry(
            "wait.{venue}",
            from_0_to_9(Shipped::PerItem(&[("ibkr", 3)])),
        ),
        entry(
            "stop.{shield}",
            ValueType::Pct(Range {
                min: share(1),
                max: Some(share(99)),
                default: Shipped::PerItem(&[("rapid", share(20)), ("day", share(60))]),
            }),
        ),
        entry(
            "price",
            ValueType::Px(Range {
                min: Px::from_micros(50_000),
                max: None,
                default: Shipped::One(Px::from_micros(2_500_000)),
            }),
        ),
        entry(
            "cap",
            ValueType::Money(Range {
                min: usd(1),
                max: Some(usd(1_000_000)),
                default: Shipped::Unset,
            }),
        ),
        entry(
            "at",
            ValueType::Time {
                zone: "zone",
                default: Shipped::One(ClockTime::from_minutes(1050)),
            },
        ),
        entry(
            "basis",
            ValueType::Choice {
                of: &["BID", "MID", "ASK"],
                words: &["Bid", "Middle", "Ask"],
                default: Shipped::One("BID"),
            },
        ),
        entry(
            "classes",
            ValueType::List {
                item: |text| read::<OptionClass>(text).map(drop),
                default: Shipped::One(&["SPXW"]),
            },
        ),
        entry("lane.{lane}.on", ValueType::Flag(Shipped::One(true))),
    ];

    /// Default, refusal, change, stored JSON, reading back and wire (18, 10 §3a, 19 §4). The page
    /// may write a number in another way than the one in which it is stored.
    #[test]
    fn a_setting_of_each_type_goes_the_whole_way_from_its_default_to_the_page() {
        let shipped = json!({
            "at": "17:30", "basis": "BID", "cap": null, "classes": ["SPXW"], "flag": false,
            "price": "2.50", "stop.day": "0.60", "stop.rapid": "0.20", "wait.ibkr": 3,
        });
        let outside = json!({
            "at": "24:00", "basis": "LAST", "cap": "0.99", "classes": ["SPXW", "spy"],
            "flag": null, "lane.first.on": false, "price": "0.04", "stop.day": "1",
            "stop.night": "0.50", "stop.rapid": 0, "wait.ibkr": 10,
        });
        let problems = json!({
            "at": "24:00: the time of day is not HH:MM, from 00:00 to 23:59",
            "basis": "LAST is not one of: BID, MID, ASK",
            "cap": "0.99 is outside the bounds 1.00 to 1000000.00",
            "classes": "spy: Intellect does not work with the option class spy. The list is \
                fixed on purpose. Choose one from the list",
            "flag": "the setting does not take such a value",
            // The settings of a strategy are in the versions of its definition.
            "lane.first.on": "the manifest has no such field",
            "price": "0.04 is below 0.05",
            "stop.day": "1.00 is outside the bounds 0.01 to 0.99",
            "stop.night": "the manifest has no such field",
            "stop.rapid": "the setting does not take such a value",
            "wait.ibkr": "10 is outside the bounds 0 to 9",
        });
        let inside = json!({
            "at": "09:35", "basis": "ASK", "cap": "1000", "classes": [], "flag": true,
            "price": "3", "stop.day": "0.550", "stop.rapid": "0.01", "wait.ibkr": 0,
        });
        let stored = json!({
            "at": "09:35", "basis": "ASK", "cap": "1000.00", "classes": [], "flag": true,
            "price": "3.00", "stop.day": "0.55", "stop.rapid": "0.01", "wait.ibkr": 0,
        });

        let first = Latest::first(defaults(EVERY_TYPE));
        assert_eq!(body(&first.values), shipped.to_string());
        let fields = fields(EVERY_TYPE, &Defined::default());
        let check = |latest: &Latest, values: &Value| {
            let draft: ConfigSaveDraft = from_value(json!({"values": values})).unwrap();
            check(&fields, latest, &draft.values, &Back::default()).edits()
        };
        let problems: BTreeMap<String, String> = from_value(problems).unwrap();
        assert_eq!(check(&first, &outside), Err(problems.into_iter().collect()));

        let (next, lines) = after(&first, check(&first, &inside).unwrap());
        let ids: Vec<&String> = stored.as_object().unwrap().keys().collect();
        let changed = |id: &&String| {
            let [old, new] = [&shipped, &stored].map(|values| values[*id].to_string());
            line(id, [&old, &new])
        };
        assert_eq!(lines, ids.iter().map(changed).collect::<Vec<_>>());
        assert_eq!(body(&next.values), stored.to_string());
        let same = stored.as_object().unwrap().iter().map(|(id, value)| {
            let value = value.as_str().map_or(value.to_string(), str::to_owned);
            let problem = format!("{value} is its value already, so it changes nothing");
            (id.clone(), problem)
        });
        assert_eq!(check(&next, &inside), Err(same.collect()));

        // A waiting row holds the two texts of its line, and the section the value in force.
        let served = |waiting| {
            let body = stored.to_string();
            let configuration = Configuration {
                version: 7,
                body,
                waiting,
            };
            to_value(answer(&configuration, EVERY_TYPE, "").unwrap()).unwrap()
        };
        let expected = json!({"version": 7, "values": stored, "waiting": []});
        assert_eq!(served(vec![]), expected);
        let rows = lines.into_iter().map(|line| WaitingRow {
            field: line.field,
            in_force: line.old,
            waiting: line.new,
            version: 6,
            waits_for: "RESTART".to_owned(),
        });
        let waiting = ids.iter().map(|id| {
            json!({
                "field": id, "in_force": shipped[*id], "value": stored[*id], "version": 6,
                "waits_for": "RESTART",
            })
        });
        let waiting: Vec<Value> = waiting.collect();
        let expected = json!({"version": 7, "values": shipped, "waiting": waiting});
        assert_eq!(served(rows.collect()), expected);
    }

    #[test]
    fn t_fsm_235_a_value_is_in_force_once_its_record_is_durable_and_not_before() {
        let temp = Temp::new("in-force");
        let journal = temp.journal();
        let mut authority = temp.authority(&journal).unwrap();
        let in_force = authority.in_force();
        let stale = || in_force.now().settings().market_feed_stale_s.as_secs();
        let before = in_force.now();
        assert_eq!(stale(), 15);
        let edits = [("market.feed_stale_s", 20)];
        assert_eq!(change(&mut authority, 1, edits), applied(2));
        assert_eq!(stale(), 20);
        // What was read before does not change under its reader.
        assert_eq!(before.settings().market_feed_stale_s.as_secs(), 15);

        // Somebody else takes the number 3, so the transaction of the next one fails.
        let seq = journal.append(foreign(3, &body_with(14), vec![])).unwrap();
        journal.wait_durable(seq).unwrap();
        let outcome = change(&mut authority, 3, [("market.feed_stale_s", 25)]);
        assert_eq!(outcome["state"], "REJECTED");
        assert_eq!(stale(), 20);
        drop((authority, journal));
        let stored = temp.start().in_force();
        assert_eq!(stored.now().settings().market_feed_stale_s.as_secs(), 15);
    }

    #[test]
    fn t_a_017_a_repeated_key_gets_the_first_answer_and_has_no_second_effect() {
        let temp = Temp::new("repeated");
        let mut authority = temp.start();
        let first = save(&mut authority, 1, [(KEEP, 15)]);
        let missing = apply(&mut authority, 2, "missing");
        let hash = saved(&mut authority, 3, [(KEEP, 16)]);
        // The saved draft of command 1 does not come back, whatever the body is this time.
        assert_eq!(save(&mut authority, 1, [(KEEP, 15)]), first);
        assert_eq!(save(&mut authority, 1, [(KEEP, 17)]), first);
        // The key of a refusal, now with a draft that is held, and that of the other command.
        assert_eq!(apply(&mut authority, 2, &hash), missing);
        assert_eq!(apply(&mut authority, 1, &hash), (first, Value::Null));
        assert_eq!(temp.stored().0, 1);

        assert_eq!(apply(&mut authority, 4, &hash).1, applied(2));
        let next = saved(&mut authority, 5, [(KEEP, 20)]);
        for hash in [&hash, &next] {
            let again = apply(&mut authority, 4, hash);
            assert_eq!(again, (accepted(4), Value::Null));
        }
        assert_eq!(save(&mut authority, 4, [(KEEP, 21)]), accepted(4));
        // The draft is still held, so the resends did nothing.
        assert_eq!(apply(&mut authority, 6, &next).1, applied(3));
    }

    #[test]
    fn t_a_017_after_a_restart_the_answer_to_an_applied_key_comes_from_the_journal() {
        let temp = Temp::new("restart");
        let mut authority = temp.start();
        assert_eq!(change(&mut authority, 1, [(KEEP, 15)]), applied(2));
        assert_eq!(change(&mut authority, 3, [(KEEP, 16)]), applied(3));
        let lost = saved(&mut authority, 5, [(KEEP, 17)]);
        drop(authority);

        let mut authority = temp.start();
        assert_eq!(snapshot(&authority), json!({"version": 3, "waiting": []}));
        // The draft was in memory only.
        assert_eq!(apply(&mut authority, 6, &lost).0, unknown(&lost));
        let next = saved(&mut authority, 7, [(KEEP, 18)]);
        // The id is that of the first send, not of this one.
        let resent = CommandEnvelope {
            command_id: command_id(99),
            ..command(2, apply_of(&next))
        };
        let back = Back::default();
        let (answer, outcome) = authority.apply(resent, &back, no_password(), &mut not_asked);
        assert_eq!(shown(&answer), accepted(2));
        assert!(outcome.is_none());
        assert_eq!(save(&mut authority, 4, [(KEEP, 19)]), accepted(4));
        // The engine used this key itself.
        let own = "5b5e2c14ebc5eaa00e4c2d730b879144a49fa3be8f4cd92b1ffb00aa271c9e06";
        let with_own_key = CommandEnvelope {
            idempotency_key: own.parse().unwrap(),
            ..command(8, apply_of(&next))
        };
        let done = authority.apply(with_own_key, &back, no_password(), &mut not_asked);
        let (answer, outcome) = done;
        assert_eq!(shown(&answer), accepted(8));
        assert!(outcome.is_none());
        assert_eq!(temp.stored().0, 3);
        // The command that wrote no record is new again.
        assert_eq!(saved(&mut authority, 5, [(KEEP, 18)]), next);
        assert_eq!(apply(&mut authority, 9, &next).1, applied(4));
    }

    #[test]
    fn t_a_017_a_halt_does_not_change_the_answer_that_comes_from_the_journal() {
        let temp = Temp::new("halt-resend");
        assert_eq!(change(&mut temp.start(), 1, [(KEEP, 15)]), applied(2));
        let journal = temp.journal();
        let mut authority = temp.authority(&journal).unwrap();
        journal.append(foreign(3, &body_with(20), vec![])).unwrap();
        let outcome = change(&mut authority, 3, [(KEEP, 16)]);
        assert_eq!(outcome["reason_code"], "HALTED_RESUME_REQUIRED");
        assert!(authority.halt().is_some());
        assert_eq!(apply(&mut authority, 2, "any"), (accepted(2), Value::Null));
    }

    /// Every reading is one later than the one before.
    struct MovingClock(AtomicI64);

    impl Clock for MovingClock {
        fn ts_ns(&self) -> TsNs {
            TsNs(self.0.fetch_add(1, Ordering::Relaxed))
        }

        fn mono_ns(&self) -> MonoNs {
            MonoNs(self.ts_ns().0)
        }
    }

    #[test]
    fn the_applied_time_is_that_of_the_record_also_when_the_clock_moves_on() {
        let temp = Temp::new("moving");
        let clock = Arc::new(MovingClock(AtomicI64::new(NOW)));
        let ids = Box::new(RandomIds);
        let mut authority = ConfigAuthority::start(&temp.0, temp.journal(), clock, ids).unwrap();
        let outcome = change(&mut authority, 1, [(KEEP, 15)]);
        let (_, record) = temp.record(2).unwrap();
        assert_eq!(outcome["applied_ts_ns"], json!(record.ts_ns.0));
    }

    #[test]
    fn after_a_commit_error_the_new_value_is_not_used_and_every_later_command_is_refused() {
        let temp = Temp::new("commit-error");
        let journal = temp.journal();
        let mut authority = temp.authority(&journal).unwrap();
        assert!(authority.halt().is_none());
        // Somebody else takes the number 2, so the transaction of the authority's own fails.
        let body = body_with(20);
        let seq = journal.append(foreign(2, &body, vec![])).unwrap();
        journal.wait_durable(seq).unwrap();

        let halted = halted("journal_append_failures");
        let mut outcome = halted.clone();
        outcome["state"] = json!("REJECTED");
        assert_eq!(change(&mut authority, 1, [(KEEP, 15)]), outcome);
        assert_eq!(snapshot(&authority), json!({"version": 1, "waiting": []}));
        assert_eq!(temp.stored(), (2, body));
        let cause = "the journal commit failed: configuration version 2 does not follow 2";
        assert_eq!(authority.halt().unwrap().to_string(), cause);

        assert_eq!(save(&mut authority, 3, [(KEEP, 15)]), halted);
        let refused = apply(&mut authority, 4, "any");
        assert_eq!(refused, (halted, Value::Null));
        // The resend of a command that came before is no later command.
        assert_eq!(apply(&mut authority, 2, "any"), (accepted(2), Value::Null));

        drop((authority, journal));
        let mut authority = temp.start();
        // The first send left no record, so it is a new command now.
        assert_eq!(change(&mut authority, 1, [(KEEP, 15)]), applied(3));
    }

    #[test]
    fn a_record_that_gets_no_id_halts_like_a_commit_error() {
        let temp = Temp::new("no-id");
        let mut authority = temp.start();
        assert_eq!(change(&mut authority, 11, [(KEEP, 20)]), applied(2));
        // The start reads the newest record itself.
        assert_eq!(change(&mut authority, 13, [(KEEP, 21)]), applied(3));
        drop(authority);
        temp.damage(command_id(12).as_bytes());
        let clock = Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5)));
        let time: Arc<dyn Clock> = Arc::clone(&clock) as _;
        let ids = Box::new(RandomIds);
        let mut authority = ConfigAuthority::start(&temp.0, temp.journal(), time, ids).unwrap();
        clock.set(TsNs(-1), MonoNs(5));
        let mut outcome = halted("journal_append_failures");
        outcome["state"] = json!("REJECTED");
        assert_eq!(change(&mut authority, 1, [(KEEP, 15)]), outcome);
        // A record that cannot be read does not take the place of the first fault.
        let refused = halted("journal_append_failures");
        assert_eq!(apply(&mut authority, 12, "any").0, refused);
        let cause = "an identifier cannot hold a time before 1970";
        assert_eq!(authority.halt().unwrap().to_string(), cause);
        assert_eq!(temp.stored().0, 3);
    }

    #[test]
    fn a_key_whose_record_is_damaged_halts_and_is_never_taken_for_a_new_one() {
        let temp = Temp::new("damaged");
        let mut authority = temp.start();
        assert_eq!(change(&mut authority, 1, [(KEEP, 15)]), applied(2));
        // The start reads the newest record itself.
        assert_eq!(change(&mut authority, 11, [(KEEP, 17)]), applied(3));
        drop(authority);
        // The id of the command is only in the journal row.
        temp.damage(command_id(2).as_bytes());

        let mut authority = temp.start();
        let hash = saved(&mut authority, 3, [(KEEP, 16)]);
        let halted = halted("database_integrity");
        let refused = apply(&mut authority, 2, &hash);
        assert_eq!(refused, (halted.clone(), Value::Null));
        let cause = "the checksum of journal row 2 is wrong";
        assert_eq!(authority.halt().unwrap().to_string(), cause);
        assert_eq!(apply(&mut authority, 4, &hash), (halted, Value::Null));
        assert_eq!(temp.stored().0, 3);
    }

    #[test]
    fn a_version_whose_hash_is_not_that_of_its_body_is_an_error_of_the_start() {
        let temp = Temp::new("hash");
        drop(temp.start());
        // SHA-256 of the body with the defaults, computed outside this program.
        temp.damage(b"16515bbf165cd23ed999b12f323eb0a57a3be46ce7a31a76a2d15cd796a581e0");
        let journal = temp.journal();
        let message = "the stored hash of configuration version 1 is not that of its body";
        assert_eq!(temp.start_error(&journal), not_readable(1, message));
        assert_eq!(journal.durable_seq(), 1);
    }

    #[test]
    fn the_newest_version_of_the_tables_is_that_of_the_journal_or_there_is_no_start() {
        // The pages of the tables of the versions and their lines with its index, and those of the
        // journal with its indexes.
        let (tables, journal) = ([7, 10, 11], [2, 3, 4, 5, 6]);
        for (name, pages, newest) in [
            ("tables", &tables[..], [["1", "2"], ["none", "2"]]),
            ("journal", &journal, [["2", "1"], ["2", "none"]]),
        ] {
            let temp = Temp::new(&format!("newest-{name}"));
            let clock = Arc::new(VirtualClock::new(TsNs(NOW), MonoNs(5)));
            let (time, ids): (Arc<dyn Clock>, _) = (Arc::clone(&clock) as _, Box::new(RandomIds));
            let mut authority = ConfigAuthority::start(&temp.0, temp.journal(), time, ids).unwrap();
            // The id and the key of the second record are higher than those of the first.
            clock.set(TsNs(NOW + 1_000_000), MonoNs(6));
            let outcome = change(&mut authority, 254, [(KEEP, 15)]);
            assert_eq!(outcome["version"], 2);
            drop(authority);
            for [tables, journal] in newest {
                temp.remove_newest(pages);
                let writer = temp.journal();
                // The integrity checks of the start find nothing.
                storage::boot::check(&temp.0).unwrap();
                let seq = writer.durable_seq();
                let message = format!(
                    "the newest configuration version of the tables, {tables}, is not that of the \
                     journal, {journal}, by its number or its body"
                );
                let version = tables.parse().unwrap_or(0);
                assert_eq!(temp.start_error(&writer), not_readable(version, &message));
                assert_eq!(writer.durable_seq(), seq);
            }
        }

        // The same number with another body is another version.
        let temp = Temp::new("newest-body");
        assert_eq!(change(&mut temp.start(), 1, [(KEEP, 15)]), applied(2));
        // The hash, computed outside this program, stands before the body only in the tables.
        let hash = "a632542f1bf87f98ab76f7876fe1158dc06d9a1320ab07e7487c03819b9a3225";
        temp.damage(format!(r#"{hash}{{"backups.keep":15"#).as_bytes());
        let message = "the newest configuration version of the tables, 2, is not that of the \
                       journal, 2, by its number or its body";
        assert_eq!(temp.start_error(&temp.journal()), not_readable(2, message));
        // Without its record nothing says that it is the newest.
        temp.damage(command_id(2).as_bytes());
        let message = "the checksum of journal row 2 is wrong";
        assert_eq!(temp.start_error(&temp.journal()), not_readable(0, message));
    }

    #[test]
    fn a_version_that_does_not_fit_this_build_is_an_error_of_the_start_and_stays_as_it_is() {
        let temp = Temp::new("bounds");
        let journal = temp.journal();
        drop(temp.authority(&journal).unwrap());
        let seq = journal.append(foreign(2, &body_with(91), vec![])).unwrap();
        journal.wait_durable(seq).unwrap();
        let message = "the stored value of `backups.keep`: 91 is outside the bounds 3 to 90";
        assert_eq!(temp.start_error(&journal), not_readable(2, message));
        assert_eq!(journal.durable_seq(), seq);
    }

    #[test]
    fn a_start_that_cannot_open_or_write_is_an_error() {
        let temp = Temp::new("not-open");
        let other = Temp::new("not-open-other");
        let journal = temp.journal();
        // The settings are not at fault here.
        let (version, error) = other.start_error(&journal);
        let start = "cannot open the database: unable to open database file";
        assert!(error.starts_with(start), "{error}");
        assert_eq!(version, None);
        journal.shutdown().unwrap();
        let stopped = "the journal writer is stopped".to_owned();
        assert_eq!(temp.start_error(&journal), (None, stopped));
        // An empty file is a database without tables.
        fs::write(other.0.intellect_db(), "").unwrap();
        let (version, error) = other.start_error(&journal);
        let start = "cannot read the configuration: no such table: config_versions";
        assert!(error.starts_with(start), "{error}");
        assert_eq!(version, Some(json!(0)));
    }
}
