//! The ConfigAuthority: it alone decides whether a change of the owner's settings takes effect
//! (19 §4, 18 §Activation). It holds one draft in memory and makes one version from it or none.
//!
//! No field of the M0 manifest can wait, so every applied value is in force from its committed
//! record on.

use api::envelope::{Accepted, CommandEnvelope};
use api::ops::config::{
    self, ConfigApply, ConfigDraftSaved, ConfigOutcome, ConfigSaveDraft, ConfigSnapshot,
};
use api::read::config::{ConfigReadError, section};
use intellect_core::config::{Defined, Entry, MANIFEST, SettingValue, fields};
use intellect_core::event::{
    ConfigCause, ConfigChange, ConfigVersionApplied, Event, LinkedId, Record, Stream, WaitsFor,
    baseline_key,
};
use intellect_core::id::{
    CommandId, ConfigVersion, EventId, IdError, IdSource, IdempotencyKey, PayloadHash,
};
use intellect_core::reason::ReasonCode;
use intellect_core::time::{Clock, TsNs};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::Arc;
use storage::journal::{JournalError, JournalWriter};
use storage::open::OpenError;
use storage::paths::DataDir;
use storage::read::{ReadError, Reader};

/// Values by field id, in ascending order of the ids.
type Values = BTreeMap<String, SettingValue>;
/// Those of a draft, as the page sent them.
type Edits = BTreeMap<String, config::SettingValue>;

pub struct ConfigAuthority {
    recorder: Recorder,
    reader: Reader,
    latest: Latest,
    /// Its base is always `latest`: every way to a new version takes the draft out.
    draft: Option<Draft>,
    /// The first answer to every key since the start.
    answers: HashMap<IdempotencyKey, Arc<Answer>>,
    /// Why every new command is refused. Only a restart clears it.
    halt: Option<Fault>,
}

/// The latest version. All its values are in force.
struct Latest {
    version: u64,
    values: Values,
}

struct Draft {
    hash: String,
    values: Edits,
}

/// The answer to a command.
#[derive(Debug)]
pub enum Answer {
    DraftSaved(ConfigDraftSaved),
    Accepted(Accepted),
    Refused(Refused),
}

/// A registered code with the evidence of its schema (05 §5).
#[derive(Debug)]
pub struct Refused {
    pub reason_code: ReasonCode,
    pub evidence: Map<String, Value>,
}

impl ConfigAuthority {
    /// Loads the latest version. Only when neither the tables nor the journal have one it journals
    /// version 1 with the defaults of the manifest.
    pub fn start(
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
        let latest = match stored(&mut reader)? {
            Some(latest) => latest,
            None => first(&mut recorder).map_err(StartError::Fault)?,
        };
        Ok(Self {
            recorder,
            reader,
            latest,
            draft: None,
            answers: HashMap::new(),
            halt: None,
        })
    }

    /// The state of the topic `config`.
    pub fn snapshot(&self) -> ConfigSnapshot {
        ConfigSnapshot {
            version: self.latest.version,
            waiting: Vec::new(),
        }
    }

    /// Why the authority has stopped taking commands.
    pub fn halt(&self) -> Option<&Fault> {
        self.halt.as_ref()
    }

    /// Holds the edits as the one draft. They are checked when it is applied.
    pub fn save_draft(&mut self, command: CommandEnvelope<ConfigSaveDraft>) -> Arc<Answer> {
        let command_id = command.command_id;
        let values = command.body.values;
        let (answer, _) = self.once(command_id, command.idempotency_key, |authority| {
            let hash = draft_hash(authority.latest.version, &values);
            let saved = Answer::DraftSaved(ConfigDraftSaved {
                accepted: Accepted { command_id },
                draft_hash: hash.clone(),
            });
            authority.draft = Some(Draft { hash, values });
            (saved, None)
        });
        answer
    }

    /// Makes one version of the draft or none. The outcome is there when the apply was accepted,
    /// and not when the key comes again. An applied version is durable when the call returns.
    pub fn apply(
        &mut self,
        command: CommandEnvelope<ConfigApply>,
    ) -> (Arc<Answer>, Option<ConfigOutcome>) {
        let (command_id, key) = (command.command_id, command.idempotency_key);
        let named = command.body.draft_hash;
        self.once(command_id, key, |authority| {
            let Some(draft) = authority.draft.take_if(|draft| draft.hash == named) else {
                let evidence = [("kind", "draft".into()), ("id", named.into())];
                let refused = Refused::new(ReasonCode::UnknownId, evidence);
                return (Answer::Refused(refused), None);
            };
            let outcome = match authority.make_version(command_id, key, draft.values) {
                Ok(applied) => applied,
                Err(refused) => ConfigOutcome::Rejected {
                    reason_code: refused.reason_code,
                    evidence: refused.evidence,
                },
            };
            (Answer::Accepted(Accepted { command_id }), Some(outcome))
        })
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

    /// The version and its values are used only once the record is durable.
    fn make_version(
        &mut self,
        command_id: CommandId,
        key: IdempotencyKey,
        edits: Edits,
    ) -> Result<ConfigOutcome, Refused> {
        let checked = check(MANIFEST, &self.latest.values, &edits);
        let (edits, changes) = checked.map_err(Refused::problems)?;
        let values = merged(&self.latest.values, edits);
        // The authority alone makes versions, one after the other, so this is the next number in
        // the order of the hand-over.
        let version = self.latest.version + 1;
        let applied = ConfigVersionApplied {
            number: version,
            body: body(&values),
            cause: ConfigCause::OwnerEdit,
            changes,
        };
        match self.recorder.commit(Some(command_id.into()), key, applied) {
            Ok(applied_ts_ns) => {
                tracing::info!("configuration version {version} is applied");
                self.latest = Latest { version, values };
                Ok(ConfigOutcome::Applied {
                    version,
                    applied_ts_ns,
                    waiting: Vec::new(),
                })
            }
            Err(fault) => Err(self.stop(fault)),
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

/// Tries whether an authority can start on what is stored. It writes nothing.
pub(crate) fn try_stored(reader: &mut Reader) -> Result<(), StartError> {
    stored(reader).map(drop)
}

/// The latest version of the tables, `None` when there is no version.
fn stored(reader: &mut Reader) -> Result<Option<Latest>, StartError> {
    let not_read = |error| StartError::Fault(Fault::NotRead(error));
    let stored = reader.configuration().map_err(not_read)?;
    let tables = stored.map(|stored| ConfigVersion::of(stored.version, stored.body.as_bytes()));
    let journal = reader.journaled_version().map_err(not_read)?;
    // Without this an earlier version or the defaults would silently replace the owner's values.
    if tables != journal {
        let [tables, journal] = [tables, journal].map(|newest| newest.map(|one| one.number));
        return Err(StartError::NotThatOfTheJournal { tables, journal });
    }
    let Some(newest) = tables else {
        return Ok(None);
    };
    let version = newest.number;
    if reader.stored_hash(version).map_err(not_read)? != hex(&newest.hash) {
        return Err(StartError::OtherHash { version });
    }
    let mut values = Values::new();
    for entry in MANIFEST {
        // It refuses a body that does not fit the manifest, whatever the section.
        let read = section(reader, entry.section).map_err(StartError::NotFitting)?;
        if !read.waiting.is_empty() {
            return Err(StartError::Waiting {
                section: entry.section,
            });
        }
        values.extend(read.values);
    }
    Ok(Some(Latest { version, values }))
}

/// The shipped values. Those of the scanners and the strategies are in their definitions.
fn defaults(manifest: &[Entry]) -> Values {
    let fields = fields(manifest, &Defined::default()).into_iter();
    fields.map(|field| (field.id, field.default)).collect()
}

/// Journals version 1 with the defaults of the manifest (19 §4).
fn first(recorder: &mut Recorder) -> Result<Latest, Fault> {
    let values = defaults(MANIFEST);
    let version = 1;
    let applied = ConfigVersionApplied {
        number: version,
        body: body(&values),
        cause: ConfigCause::Defaults,
        changes: Vec::new(),
    };
    recorder.commit(None, baseline_key(&applied.version()), applied)?;
    Ok(Latest { version, values })
}

/// Makes the records and hands them to the journal.
struct Recorder {
    journal: Arc<JournalWriter>,
    clock: Arc<dyn Clock>,
    ids: Box<dyn IdSource>,
}

impl Recorder {
    /// Hands the record over and returns its time once it is durable. The authority waits here and
    /// nowhere else.
    fn commit(
        &mut self,
        causation_id: Option<LinkedId>,
        idempotency_key: IdempotencyKey,
        applied: ConfigVersionApplied,
    ) -> Result<TsNs, Fault> {
        let ts_ns = self.clock.ts_ns();
        let record = Record {
            event_id: EventId::draw(&mut *self.ids, ts_ns).map_err(Fault::Id)?,
            stream: Stream::Config,
            ts_ns,
            mono_ns: self.clock.mono_ns(),
            causation_id,
            correlation_id: None,
            idempotency_key,
            event: Event::ConfigVersionApplied(applied),
        };
        let seq = self.journal.append(record).map_err(Fault::Journal)?;
        self.journal.wait_durable(seq).map_err(Fault::Journal)?;
        Ok(ts_ns)
    }
}

/// The field ids of a draft with what is wrong with each.
type Problems = Vec<(String, String)>;

/// Checks the whole draft. Gives its values and a line for each that differs from the latest
/// version.
fn check(
    manifest: &[Entry],
    latest: &Values,
    edits: &Edits,
) -> Result<(Values, Vec<ConfigChange>), Problems> {
    let fields = fields(manifest, &Defined::default());
    let mut values = Values::new();
    let (mut changes, mut unchanged, mut problems) = (Vec::new(), Vec::new(), Vec::new());
    for (id, new) in edits {
        let field = fields.iter().find(|field| field.id == *id);
        let (Some(field), Some(old)) = (field, latest.get(id)) else {
            problems.push((id.clone(), "the manifest has no such field".to_owned()));
            continue;
        };
        let new = match new.read(field) {
            Ok(new) => new,
            Err(error) => {
                problems.push((id.clone(), error.to_string()));
                continue;
            }
        };
        if new == *old {
            let problem = format!("{new} is its value already, so it changes nothing");
            unchanged.push((id.clone(), problem));
        } else {
            changes.push(ConfigChange {
                field: id.clone(),
                old: json!(old).to_string(),
                new: json!(new).to_string(),
                reason: None,
                waits_for: WaitsFor::Nothing,
                old_was_waiting: false,
            });
        }
        values.insert(id.clone(), new);
    }
    if !problems.is_empty() {
        Err(problems)
    } else if changes.is_empty() {
        Err(unchanged)
    } else {
        Ok((values, changes))
    }
}

/// The values of the latest version with the edits in their place.
fn merged(latest: &Values, edits: Values) -> Values {
    let mut values = latest.clone();
    values.extend(edits);
    values
}

/// The name of a draft: the SHA-256 of the number of its base in decimal, one space and its values
/// as `body` writes them. The number ends at the space, and JSON writes two different sets of
/// values differently, so no two drafts have the same bytes.
fn draft_hash(base: u64, edits: &Edits) -> String {
    let bytes = format!("{base} {}", body(edits));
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
    /// The refusal of every command after it. It names the invariant of 20 that failed.
    fn refused(&self) -> Refused {
        let invariant = match self {
            Self::Id(_) | Self::Journal(_) => "journal_append_failures",
            Self::NotRead(_) => "database_integrity",
        };
        let evidence = [("halt_reason", invariant.into())];
        Refused::new(ReasonCode::HaltedResumeRequired, evidence)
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
    /// The database could not be read, or the journal did not confirm version 1.
    Fault(Fault),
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
    /// The latest version does not fit the manifest of this build.
    NotFitting(ConfigReadError),
    /// A value waits, and this build has no rule for one.
    Waiting {
        section: &'static str,
    },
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
            Self::NotFitting(error) => error.fmt(f),
            Self::Waiting { section } => write!(
                f,
                "a value of the section `{section}` waits, and this build has no rule for it"
            ),
        }
    }
}

impl std::error::Error for StartError {}

#[cfg(test)]
mod tests {
    use super::*;
    use api::read::config::answer;
    use intellect_core::calendar::ClockTime;
    use intellect_core::config::{Activation, Range, Scope, Shipped, ValueType, Widget, read};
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

    /// A fresh data directory under the system's temporary folder, removed at the end of the test.
    struct Temp(DataDir);

    impl Temp {
        fn new(test: &str) -> Self {
            let name = format!("intellect-config-{}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir(&dir).unwrap();
            Self(DataDir::open(Some(&dir)).unwrap())
        }

        fn journal(&self) -> Arc<JournalWriter> {
            Arc::new(JournalWriter::start(&self.0, CHECKPOINT_THRESHOLD).unwrap())
        }

        /// The authority on this journal, with a clock that stands at `NOW`.
        fn authority(&self, journal: &Arc<JournalWriter>) -> Result<ConfigAuthority, StartError> {
            let clock = VirtualClock::new(TsNs(NOW), MonoNs(5));
            let journal = Arc::clone(journal);
            ConfigAuthority::start(&self.0, journal, Arc::new(clock), Box::new(RandomIds))
        }

        fn start(&self) -> ConfigAuthority {
            self.authority(&self.journal()).unwrap()
        }

        fn start_error(&self, journal: &Arc<JournalWriter>) -> String {
            self.authority(journal).err().unwrap().to_string()
        }

        fn reader(&self) -> Reader {
            Reader::open(&self.0).unwrap()
        }

        /// The highest committed version. Nothing waits beside it.
        fn stored(&self) -> (u64, String) {
            let stored = self.reader().configuration().unwrap().unwrap();
            assert_eq!(stored.waiting, []);
            (stored.version, stored.body)
        }

        /// The committed record of command `n` and its `seq`.
        fn record(&self, n: u8) -> Option<(u64, Record)> {
            self.reader().record_by_key(&key(n)).unwrap()
        }

        /// Changes the last byte of the one place in the file that holds `bytes`.
        fn damage(&self, bytes: &[u8]) {
            // The writer, closing as the last connection, moves the write-ahead log into the file.
            drop(self.journal());
            let file = self.0.intellect_db();
            let mut content = fs::read(&file).unwrap();
            let windows = content.windows(bytes.len()).enumerate();
            let places = windows.filter(|(_, at)| *at == bytes).map(|(at, _)| at);
            let places: Vec<usize> = places.collect();
            assert_eq!(places.len(), 1);
            content[places[0] + bytes.len() - 1] ^= 1;
            fs::write(&file, content).unwrap();
        }

        /// Removes the last cell of each of these pages in the file, if it has one. That is the
        /// newest row of a small table, and in an index its entry when the keys rise.
        fn remove_newest(&self, pages: &[usize]) {
            const PAGE: usize = 4096;
            drop(self.journal());
            let file = self.0.intellect_db();
            let mut content = fs::read(&file).unwrap();
            assert_eq!(content[16..18], [16, 0]);
            for number in pages {
                let page = content.chunks_mut(PAGE).nth(number - 1).unwrap();
                // A leaf of a table or of an index, with fewer than 256 cells.
                assert!(matches!(page[0], 0x0d | 0x0a) && page[3] == 0);
                let Some(left) = page[4].checked_sub(1) else {
                    continue;
                };
                page[4] = left;
                // The free space now ends at the cell before it, or at the end of the page.
                let before = 6 + 2 * usize::from(left);
                let start = [page[before], page[before + 1]];
                page[5..7].copy_from_slice(if left == 0 { &[16, 0] } else { &start });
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

    /// The answer, and the outcome or null.
    fn apply(authority: &mut ConfigAuthority, n: u8, hash: &str) -> (Value, Value) {
        let draft_hash = hash.to_owned();
        let (answer, outcome) = authority.apply(command(n, ConfigApply { draft_hash }));
        (shown(&answer), to_value(outcome).unwrap())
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

    /// The record of a version that somebody else hands over.
    fn foreign(number: u64, body: &str, changes: Vec<ConfigChange>) -> Record {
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
        let body = r#"{"backups.keep":14}"#;
        for _ in 0..2 {
            let authority = temp.start();
            assert_eq!(snapshot(&authority), json!({"version": 1, "waiting": []}));
            assert_eq!(temp.stored(), (1, body.to_owned()));
            assert_eq!(authority.recorder.journal.durable_seq(), 1);
        }
        // Computed outside this program: SHA-256 of `DEFAULTS` and the 32 bytes of SHA-256(body).
        let key = "81281c46f0d5ea0b1926bef69bec1fb7300eba954a93b99abbff79444df245dc";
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
            let body = format!(r#"{{"backups.keep":{new}}}"#);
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
            assert_eq!(temp.stored(), (1, r#"{"backups.keep":14}"#.to_owned()));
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
        assert_eq!(draft_hash(1, &keep), vectors[0]);
        assert_eq!(draft_hash(2, &keep), vectors[1]);
        let two = sent([(KEEP, 15), ("a\"b", -1)]);
        assert_eq!(draft_hash(1, &two), vectors[2]);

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

    const fn entry(id: &'static str, value_type: ValueType) -> Entry {
        Entry {
            id,
            section: "",
            label: "",
            help: "",
            value_type,
            unit: None,
            scope: Scope::Global,
            activation: Activation::Hot,
            ui_widget: Widget::Number,
        }
    }

    const fn from_0_to_9(default: Shipped<i64>) -> ValueType {
        let (min, max) = (0, Some(9));
        ValueType::Int(Range { min, max, default })
    }

    /// M0's own manifest has one field, which cannot show what a draft of several does.
    #[test]
    fn a_line_is_made_for_each_value_that_differs_and_every_problem_is_named() {
        let manifest = ["a", "b", "c", "d"].map(|id| entry(id, from_0_to_9(Shipped::One(5))));
        let latest = values([("a", 1), ("b", 2), ("c", 3), ("d", 4)]);
        let check = |edits| check(&manifest, &latest, &edits);
        let lines = vec![line("a", ["1", "0"]), line("d", ["4", "9"])];
        let edits = [("d", 9), ("b", 2), ("a", 0)];
        assert_eq!(check(sent(edits)), Ok((values(edits), lines)));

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

        let first = defaults(EVERY_TYPE);
        assert_eq!(body(&first), shipped.to_string());
        let check = |latest: &Values, values: &Value| {
            let draft: ConfigSaveDraft = from_value(json!({"values": values})).unwrap();
            check(EVERY_TYPE, latest, &draft.values)
        };
        let problems: BTreeMap<String, String> = from_value(problems).unwrap();
        assert_eq!(check(&first, &outside), Err(problems.into_iter().collect()));

        let (edits, lines) = check(&first, &inside).unwrap();
        let ids: Vec<&String> = stored.as_object().unwrap().keys().collect();
        let changed = |id: &&String| {
            let [old, new] = [&shipped, &stored].map(|values| values[*id].to_string());
            line(id, [&old, &new])
        };
        assert_eq!(lines, ids.iter().map(changed).collect::<Vec<_>>());
        let next = merged(&first, edits);
        assert_eq!(body(&next), stored.to_string());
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
    fn the_new_version_has_the_edits_and_every_other_value_of_the_latest() {
        let latest = values([("a", 1), ("b", 2)]);
        let edited = values([("a", 1), ("b", 3)]);
        assert_eq!(merged(&latest, values([("b", 3)])), edited);
    }

    /// `check` says of every line that nothing waits. A field that can wait needs its rules first.
    #[test]
    fn no_field_of_the_manifest_can_wait() {
        for entry in MANIFEST {
            let never = [Activation::Hot, Activation::NextTrade];
            assert!(never.contains(&entry.activation), "{}", entry.id);
        }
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
        let draft_hash = next.clone();
        let resent = CommandEnvelope {
            command_id: command_id(99),
            ..command(2, ConfigApply { draft_hash })
        };
        let (answer, outcome) = authority.apply(resent);
        assert_eq!(shown(&answer), accepted(2));
        assert!(outcome.is_none());
        assert_eq!(save(&mut authority, 4, [(KEEP, 19)]), accepted(4));
        // The engine used this key itself.
        let own = "81281c46f0d5ea0b1926bef69bec1fb7300eba954a93b99abbff79444df245dc";
        let draft_hash = next.clone();
        let with_own_key = CommandEnvelope {
            idempotency_key: own.parse().unwrap(),
            ..command(8, ConfigApply { draft_hash })
        };
        let (answer, outcome) = authority.apply(with_own_key);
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
        let body = r#"{"backups.keep":20}"#;
        journal.append(foreign(3, body, vec![])).unwrap();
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
        let body = r#"{"backups.keep":20}"#;
        let seq = journal.append(foreign(2, body, vec![])).unwrap();
        journal.wait_durable(seq).unwrap();

        let halted = halted("journal_append_failures");
        let mut outcome = halted.clone();
        outcome["state"] = json!("REJECTED");
        assert_eq!(change(&mut authority, 1, [(KEEP, 15)]), outcome);
        assert_eq!(snapshot(&authority), json!({"version": 1, "waiting": []}));
        assert_eq!(temp.stored(), (2, body.to_owned()));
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
        // SHA-256 of `{"backups.keep":14}`, computed outside this program.
        temp.damage(b"e54282c7a313e017ee84b6fe4bc702f0fac6fc8775a8ea26a37bf06d9718924c");
        let journal = temp.journal();
        let message = "the stored hash of configuration version 1 is not that of its body";
        assert_eq!(temp.start_error(&journal), message);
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
                assert_eq!(temp.start_error(&writer), message);
                assert_eq!(writer.durable_seq(), seq);
            }
        }

        // The same number with another body is another version.
        let temp = Temp::new("newest-body");
        assert_eq!(change(&mut temp.start(), 1, [(KEEP, 15)]), applied(2));
        // The hash, computed outside this program, stands before the body only in the tables.
        let hash = "6547b9d35408c9df916aa2c3d86f1605550eea469d902c89b065e4ce1050a273";
        temp.damage(format!(r#"{hash}{{"backups.keep":15"#).as_bytes());
        let message = "the newest configuration version of the tables, 2, is not that of the \
                       journal, 2, by its number or its body";
        assert_eq!(temp.start_error(&temp.journal()), message);
        // Without its record nothing says that it is the newest.
        temp.damage(command_id(2).as_bytes());
        let message = "the checksum of journal row 2 is wrong";
        assert_eq!(temp.start_error(&temp.journal()), message);
    }

    #[test]
    fn a_version_that_does_not_fit_this_build_is_an_error_of_the_start_and_stays_as_it_is() {
        let waits = ConfigChange {
            waits_for: WaitsFor::Restart,
            ..line(KEEP, ["14", "15"])
        };
        for (name, body, changes, message) in [
            (
                "bounds",
                r#"{"backups.keep":91}"#,
                vec![],
                "the stored value of `backups.keep`: 91 is outside the bounds 3 to 90",
            ),
            (
                "missing",
                "{}",
                vec![],
                "configuration version 2 has no value for `backups.keep`",
            ),
            (
                "waiting",
                r#"{"backups.keep":15}"#,
                vec![waits],
                "a value of the section `Updates & Backups` waits, and this build has no rule for \
                 it",
            ),
        ] {
            let temp = Temp::new(name);
            let journal = temp.journal();
            drop(temp.authority(&journal).unwrap());
            let seq = journal.append(foreign(2, body, changes)).unwrap();
            journal.wait_durable(seq).unwrap();
            assert_eq!(temp.start_error(&journal), message);
            assert_eq!(journal.durable_seq(), seq);
        }
    }

    #[test]
    fn a_start_that_cannot_open_or_write_is_an_error() {
        let temp = Temp::new("not-open");
        let other = Temp::new("not-open-other");
        let journal = temp.journal();
        let error = other.start_error(&journal);
        let start = "cannot open the database: unable to open database file";
        assert!(error.starts_with(start), "{error}");
        journal.shutdown().unwrap();
        assert_eq!(temp.start_error(&journal), "the journal writer is stopped");
        // An empty file is a database without tables.
        fs::write(other.0.intellect_db(), "").unwrap();
        let error = other.start_error(&journal);
        let start = "cannot read the configuration: no such table: config_versions";
        assert!(error.starts_with(start), "{error}");
    }
}
