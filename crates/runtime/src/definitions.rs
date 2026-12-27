//! The half of the ConfigAuthority that decides about the scanners and the strategies (12 §9,
//! 08 §Scanner or strategy definition). It alone takes their commands, one after the other.
//!
//! A command takes effect once its records are durable. All records of one command are one item for
//! the journal, so either all of them are stored or none.

mod back;
mod check;
mod compile;
mod preview;
mod registry;
mod templates;

pub use back::{Back, Carried, StrategyBack};
pub use check::{Ready, body_of};
pub use compile::SetAside;
pub(crate) use preview::ToPreview;
pub use registry::{Definition, OutOfPlace, Registry};
pub use templates::TemplateError;

use crate::config_authority::InForce;
use crate::mode_controller::{Halting, ModeController};
use api::envelope::CommandEnvelope;
use api::types::studio::{
    DefinitionBody, DefinitionRequest, GatePresets, OnlyIfPresets, PresetConditions, SlotUse,
    StudioApply, StudioCatalogue, StudioCreate, StudioRename, StudioRestore, StudioSaveDraft,
    StudioSwitch, StudioTemplate, StudioValidate,
};
use api::types::text::Text;
use check::{
    Check, NO_LIMITS, Rules, all_not_valid, archived, limits_of, not_valid, problem_with,
    targets_of,
};
use compile::Next;
use intellect_core::contract::ContractId;
use intellect_core::definition::{DefinitionError, DefinitionVersion};
use intellect_core::enums::DefinitionState::{self, Active, Archived, Paused};
use intellect_core::event::{
    DefinitionApplied, DefinitionArchived, DefinitionAuthor, DefinitionCause, DefinitionCreated,
    DefinitionDraftDiscarded, DefinitionDraftSaved, DefinitionId, DefinitionOrigin,
    DefinitionPaused, DefinitionRefused, DefinitionRenamed, DefinitionRestored, DefinitionResumed,
    DefinitionTarget, Event, LifecycleCommand, Record, SavedDefinition, Stream,
};
use intellect_core::id::{CommandId, EventId, IdError, IdSource, IdempotencyKey, PayloadHash};
use intellect_core::reason::{Evidence, EvidenceValue, Reason, ReasonCode};
use intellect_core::time::{Clock, MonoNs, TsNs};
use intellect_core::trading_types::HaltCause;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::Arc;
use storage::journal::{JournalError, JournalWriter};
use storage::open::OpenError;
use storage::paths::DataDir;
use storage::read::{ReadError, Reader};
use templates::{Template, as_sent, blank};
use trading::signal::eval::{self, Catalogue, CatalogueError, Limits, Presets, PresetsError};
use trading::signal::plan::{Capacity, Plan};
use trading::signal::scan::Scanner;

pub struct Definitions {
    registry: Registry,
    plan: Arc<Plan>,
    set_aside: Vec<SetAside>,
    /// The draft of each definition that the last preview replayed.
    previewed: HashMap<DefinitionId, PayloadHash>,
    rules: Rules,
    templates: Vec<Template>,
    journal: Arc<JournalWriter>,
    clock: Arc<dyn Clock>,
    ids: Box<dyn IdSource>,
    reader: Reader,
    in_force: InForce,
    /// A fault that stops the commands halts the platform there.
    modes: ModeController,
    /// The first answer to every key since the start.
    answers: HashMap<IdempotencyKey, Answer>,
    outcome: Option<(DefinitionId, Outcome)>,
    /// Why every new command is refused. Only a restart clears it.
    halt: Option<Fault>,
}

/// The answer to a command. When it was accepted, its records are durable.
pub type Answer = Result<Done, Reason>;

/// The command that did it, and the definition that it was about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Done {
    pub command_id: CommandId,
    pub id: DefinitionId,
}

/// A draft that can be applied as it is.
#[derive(Debug)]
pub struct Checked {
    pub draft_version: DefinitionVersion,
    /// Lower-case hexadecimal, as the contract writes it.
    pub draft_hash: String,
    pub ready: Ready,
    /// The completed bars that each scanner needs, those of a strategy or the one itself.
    pub warmup_bars: BTreeMap<String, u32>,
    /// `None`: no provider is linked, so nobody has said what it carries.
    pub slot_use: Option<SlotUse>,
}

/// What a command did, as the topic `studio` tells it.
#[derive(Debug)]
pub enum Outcome {
    /// The definition is new, or its state or its draft is another one.
    Changed,
    Renamed,
    /// The draft is in force, under this version of the settings.
    Applied {
        config_version: u64,
    },
    Checked(Checked),
    /// By a check, or of a command that asked for another state.
    Refused(Reason),
}

/// What every record of one command carries.
struct Command {
    /// `None`: the engine does it by itself, at its start.
    id: Option<CommandId>,
    key: IdempotencyKey,
    ts_ns: TsNs,
    mono_ns: MonoNs,
}

/// A definition that does not exist yet.
struct New {
    /// The id that it takes. `None`: one that nobody has.
    id: Option<&'static str>,
    origin: DefinitionOrigin,
    template: Option<String>,
    cause: DefinitionCause,
    name: String,
    body: DefinitionBody,
}

const ANY: &str = "scanner or strategy";

fn unknown(kind: &str, id: &str) -> Reason {
    let evidence = [("kind", kind), ("id", id)];
    let evidence = evidence.map(|(name, value)| (name, EvidenceValue::Text(value.to_owned())));
    Reason::new(ReasonCode::UnknownId, evidence)
}

fn invalid(field: &str, problem: &str) -> Reason {
    let evidence = [("field", field), ("problem", problem)];
    let evidence = evidence.map(|(name, value)| (name, EvidenceValue::Text(value.to_owned())));
    Reason::new(ReasonCode::InvalidShape, evidence)
}

/// How many characters a name has at most.
const LONGEST_NAME: usize = 80;
const COPY: &str = " (copy)";

/// A name that the owner gives. Two definitions may have the same one (12 §9.1).
fn named(name: &str) -> Result<String, Reason> {
    let name = name.trim();
    if !name.contains(char::is_alphanumeric) {
        Err(invalid("name", "It needs a letter or a digit"))
    } else if name.chars().count() > LONGEST_NAME {
        let problem = format!("It has more than {LONGEST_NAME} characters");
        Err(invalid("name", &problem))
    } else {
        Ok(name.to_owned())
    }
}

fn copy_of(name: &str) -> String {
    let kept: String = name.chars().take(LONGEST_NAME - COPY.len()).collect();
    format!("{}{COPY}", kept.trim_end())
}

impl Definitions {
    /// Reads what the journal says, and has the plan ready before anybody can ask for it (12 §9.5).
    /// It makes no definition by itself, not at the first start and not after an update: the owner
    /// chooses among the templates (25 §2).
    pub fn start(
        dir: &DataDir,
        journal: Arc<JournalWriter>,
        clock: Arc<dyn Clock>,
        ids: Box<dyn IdSource>,
        in_force: InForce,
        modes: ModeController,
        instruments: Arc<market::registry::Registry>,
    ) -> Result<Self, StartError> {
        let reader = Reader::open(dir).map_err(StartError::NotOpened)?;
        let records = reader.config_records().map_err(StartError::NotRead)?;
        let registry = Registry::of(&records).map_err(StartError::OutOfPlace)?;
        let catalogue = Catalogue::shipped().map_err(StartError::Catalogue)?;
        let presets = Presets::shipped(&catalogue).map_err(StartError::Presets)?;
        let mut own = Self {
            registry,
            plan: Arc::default(),
            set_aside: Vec::new(),
            previewed: HashMap::new(),
            rules: Rules {
                catalogue,
                presets,
                instruments,
            },
            templates: templates::shipped().map_err(StartError::Template)?,
            journal,
            clock,
            ids,
            reader,
            in_force,
            modes,
            answers: HashMap::new(),
            outcome: None,
            halt: None,
        };
        own.follow_the_states().map_err(StartError::NoPlan)?;
        for one in own.registry.all() {
            if let Some(Reason { code, evidence }) = own.without_result(one) {
                tracing::warn!(
                    "{} runs, and a condition of it never gives a result: {code} {evidence:?}",
                    one.id
                );
            }
        }
        Ok(own)
    }

    /// Makes the plan again after the settings have changed. Its number and its members are the
    /// same, and the receipts of its strategies name the new version of the settings.
    pub fn settings_changed(&mut self) -> Result<(), Reason> {
        if let Some(fault) = &self.halt {
            return Err(fault.reason());
        }
        let followed = self.follow_the_states();
        followed.map_err(|fault| self.stop(fault))
    }

    /// The states decide what runs, and never the last plan. The two differ when this build cannot
    /// read something that ran, or when the journal ends between two records. Then the plan that
    /// follows from the states is activated, and what runs no more is refused by name (08
    /// T-FSM-206).
    fn follow_the_states(&mut self) -> Result<(), Fault> {
        let ran = self.registry.plan().into_iter();
        let ran = ran.flat_map(|plan| &plan.members).filter(|it| !it.paused);
        let ran: Vec<_> = ran.map(|it| it.id.clone()).collect();
        let (ts_ns, mono_ns) = (self.clock.ts_ns(), self.clock.mono_ns());
        let next = self.next(ts_ns, Vec::new())?;
        let Some(Event::PlanActivated(plan)) = next.events.last() else {
            self.take(next);
            return Ok(());
        };
        let of_it = format!("plan {} {}", plan.plan_epoch, hex(&plan.plan_hash));
        let command = Command {
            id: None,
            key: IdempotencyKey::of(of_it.as_bytes()),
            ts_ns,
            mono_ns,
        };
        let refused = ran.into_iter().filter_map(|id| {
            let of_it = next.set_aside.iter().find(|it| it.id == id);
            let reason = of_it.map(|it| it.reason.clone()).or_else(|| {
                let one = next.registry.get(&id.to_string())?;
                (one.state == Archived).then(|| archived([&**one]))
            })?;
            Some(Event::DefinitionRefused(DefinitionRefused {
                id,
                command: LifecycleCommand::Engine,
                reason,
            }))
        });
        let events = refused.chain(next.events.clone()).collect();
        self.store(&command, None, Next { events, ..next })
    }

    /// Every definition with all of its versions.
    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// The plan in force. It goes to the trading core, which swaps the one that it holds (12 §9.5).
    pub fn plan(&self) -> &Arc<Plan> {
        &self.plan
    }

    /// Those that are ACTIVE and do not run, because this build cannot read them.
    pub fn set_aside(&self) -> &[SetAside] {
        &self.set_aside
    }

    /// The condition of one that runs which this build cannot judge. It is a SKIP at every bar (12
    /// §6), so what it is about can stay silent for ever, and the owner has to know.
    pub fn without_result(&self, one: &Definition) -> Option<Reason> {
        let runs = one.state == Active && self.set_aside.iter().all(|it| it.id != one.id);
        let applied = one.in_force().filter(|_| runs)?;
        check::without_result(applied, &self.rules.catalogue)
    }

    /// Why no more commands are taken.
    pub fn halt(&self) -> Option<&Fault> {
        self.halt.as_ref()
    }

    /// What the editor builds its forms from.
    pub fn catalogue(&self) -> StudioCatalogue {
        let shown = |preset: &eval::PresetConditions| PresetConditions {
            standard: as_sent(&preset.standard),
            strict: as_sent(&preset.strict),
        };
        let presets = &self.rules.presets;
        StudioCatalogue {
            version: self.rules.catalogue.version().get(),
            rules: self.rules.catalogue.rules().to_vec(),
            presets: GatePresets {
                only_if: OnlyIfPresets {
                    call: shown(&presets.only_if.call),
                    put: shown(&presets.only_if.put),
                },
                confirm: shown(&presets.confirm),
            },
        }
    }

    /// The names of the conditions, by their types.
    pub fn labels(&self) -> BTreeMap<String, String> {
        let rules = self.rules.catalogue.rules().iter();
        rules
            .map(|rule| (rule.rule_type.clone(), rule.label.clone()))
            .collect()
    }

    /// The templates of this build, each with the definition that was made from it last.
    pub fn templates(&self) -> Vec<StudioTemplate> {
        let shown = self.templates.iter().map(|template| {
            let reads = targets_of(&template.body).into_iter();
            let reads = reads.filter_map(|target| match target {
                DefinitionTarget::Instrument(instrument) => Some(Text(instrument)),
                DefinitionTarget::Scanner(_) | DefinitionTarget::AlertRoute(_) => None,
            });
            let made = self.registry.made_from(template.id);
            StudioTemplate {
                template: template.id.to_owned(),
                kind: template.kind(),
                name: template.name().to_owned(),
                reads: reads.collect(),
                listens_to: template.listens_to().to_vec(),
                definition: made.last().map(|one| one.id.to_string()),
            }
        });
        shown.collect()
    }

    /// Says what an apply of the draft would say, as an [`Outcome`], and changes nothing: it stores
    /// nothing, and the capacity that it finds is not kept free. What is refused at once names no
    /// draft that waits.
    pub fn validate(
        &mut self,
        command: CommandEnvelope<StudioValidate>,
        capacity: Capacity,
        held: &[ContractId],
    ) -> Answer {
        let (id, key, asked) = parts(command);
        self.once(id, key, |own, command| {
            let one = own.changeable(&asked.id)?;
            let named = |saved: &&SavedDefinition| saved.version.get() == asked.draft_version;
            let draft = one.draft().filter(named);
            let draft = draft.ok_or_else(|| unknown("draft", &asked.draft_version.to_string()))?;
            let checked = own.checked(command, &one, draft, capacity, held);
            let outcome = checked.map_or_else(Outcome::Refused, Outcome::Checked);
            own.outcome = Some((one.id.clone(), outcome));
            Ok(one.id.clone())
        })
    }

    fn checked(
        &mut self,
        command: &Command,
        one: &Definition,
        draft: &SavedDefinition,
        capacity: Capacity,
        held: &[ContractId],
    ) -> Result<Checked, Reason> {
        let ready = self.judge(&self.registry, one, draft)?;
        let applied = self.applied(one, draft)?;
        let (_, slot_use) = self.in_the_plan(command, applied, capacity, held)?;
        Ok(Checked {
            draft_version: draft.version,
            draft_hash: hex(&draft.body_hash()),
            warmup_bars: self.warmup_bars(&one.id, &ready),
            ready,
            slot_use,
        })
    }

    fn warmup_bars(&self, id: &DefinitionId, ready: &Ready) -> BTreeMap<String, u32> {
        let bars = |scanner: &Scanner| {
            let needs = scanner.needs().into_iter();
            needs.map(|need| need.warmup_bars).max().unwrap_or(0)
        };
        let strategies = match ready {
            Ready::Scanner(scanner) => return [(id.to_string(), bars(scanner))].into(),
            Ready::Strategy(strategies) => strategies,
        };
        let heard = strategies.iter().flat_map(|own| &own.scanners);
        let heard = heard.filter_map(|id| {
            let id = id.to_string();
            match self.read(self.registry.get(&id)?.in_force()?, NO_LIMITS) {
                Ok(Ready::Scanner(scanner)) => Some((id, bars(&scanner))),
                _ => None,
            }
        });
        heard.collect()
    }

    /// Whether this restore has to be asked for the password: what is refused without it costs the
    /// owner no try, and a command that is sent again has its answer.
    pub fn asks_for_password(&self, key: &IdempotencyKey, id: &str) -> bool {
        let is_archived = |one: &Arc<Definition>| one.state == Archived;
        self.halt.is_none()
            && !self.answers.contains_key(key)
            && self.registry.get(id).is_some_and(is_archived)
            && matches!(self.reader.record_by_key(key), Ok(None))
    }

    /// What the last command did. It is there once: a command that is sent again did nothing. One
    /// that was refused and asked for no other state has only its answer.
    pub fn take_outcome(&mut self) -> Option<(DefinitionId, Outcome)> {
        self.outcome.take()
    }

    /// Reads a draft by the limits of today, and asks whether it can take the place of what is in
    /// force. `definitions` are those that it runs with.
    fn judge(
        &self,
        definitions: &Registry,
        one: &Definition,
        draft: &SavedDefinition,
    ) -> Result<Ready, Reason> {
        let limits = limits_of(&self.in_force.now());
        let read = self.read_among(definitions, draft, limits);
        let moved = moved(definitions, one, draft);
        let mut problems = match &read {
            _ if moved.is_empty() => return read,
            Ok(_) => Vec::new(),
            Err(refused) => match refused.evidence.get("problems") {
                Some(EvidenceValue::Items(problems)) => problems.clone(),
                // It has a code of its own.
                _ => return read,
            },
        };
        problems.extend(moved);
        Err(all_not_valid(&one.id.to_string(), problems))
    }

    fn read(&self, saved: &SavedDefinition, limits: Limits) -> Result<Ready, Reason> {
        self.read_among(&self.registry, saved, limits)
    }

    fn read_among(
        &self,
        definitions: &Registry,
        saved: &SavedDefinition,
        limits: Limits,
    ) -> Result<Ready, Reason> {
        let check = Check {
            rules: &self.rules,
            definitions,
            config: &self.in_force.now(),
            limits: Some(limits),
        };
        check.read(saved)
    }

    /// Makes a DRAFT from a template, or a blank one. A strategy template names its scanners by
    /// their templates. The new strategy gets the ones that were made from them last, without those
    /// that are archived.
    pub fn create(&mut self, command: CommandEnvelope<StudioCreate>) -> Answer {
        let (id, key, body) = parts(command);
        self.once(id, key, |own, command| {
            let new = match body {
                StudioCreate::Blank(asked) => {
                    let name = named(&asked.name)?;
                    New {
                        id: None,
                        origin: DefinitionOrigin::User,
                        template: None,
                        cause: DefinitionCause::OwnerEdit,
                        body: blank(asked.kind, name.clone(), &own.rules.presets),
                        name,
                    }
                }
                StudioCreate::Template(asked) => own.new_of(&asked.template)?,
            };
            own.make(command, new)
        })
    }

    /// Makes every template ACTIVE, one after the other and by the records that the owner's own
    /// commands leave (33 §5, point 3). It is for the scratch database of a run alone: nobody has
    /// looked at a preview of them.
    pub(crate) fn run_the_shipped(&mut self) -> Result<(), Reason> {
        let names: Vec<_> = self.templates.iter().map(|template| template.id).collect();
        for name in names {
            let command = Command {
                id: None,
                key: IdempotencyKey::of(format!("shipped {name}").as_bytes()),
                ts_ns: self.clock.ts_ns(),
                mono_ns: self.clock.mono_ns(),
            };
            let made = self.make(&command, self.new_of(name)?)?;
            let one = self.registry.get(&made.to_string());
            let one = Arc::clone(one.ok_or_else(|| unknown("template", name))?);
            let draft = one.draft().ok_or_else(|| unknown("draft", name))?;
            self.judge(&self.registry, &one, draft)?;
            let applied = self.applied(&one, draft)?;
            self.commit(&command, &made, None, vec![applied])?;
        }
        Ok(())
    }

    fn new_of(&self, name: &str) -> Result<New, Reason> {
        let template = self.templates.iter().find(|template| template.id == name);
        let template = template.ok_or_else(|| unknown("template", name))?;
        let mut body = template.body.clone();
        if let DefinitionBody::Strategy(strategy) = &mut body {
            let mut missing = Vec::new();
            for scanner in &mut strategy.scanner_ids {
                let mut made = self.registry.made_from(scanner).into_iter();
                match made.rfind(|one| one.state != Archived) {
                    Some(last) => *scanner = last.id.to_string(),
                    None => missing.push(scanner.clone()),
                }
            }
            if !missing.is_empty() {
                return Err(self.not_made(&missing));
            }
        }
        Ok(New {
            // The first one has the name of its template as its id.
            id: Some(template.id).filter(|id| self.registry.get(id).is_none()),
            origin: DefinitionOrigin::Template,
            template: Some(template.id.to_owned()),
            cause: DefinitionCause::Template,
            name: template.name().to_owned(),
            body,
        })
    }

    /// The refusal of a strategy template. It names the scanners that the owner has to make first.
    fn not_made(&self, scanners: &[String]) -> Reason {
        let templates = self.templates.iter();
        let missing = templates.filter(|it| scanners.iter().any(|id| id == it.id));
        let names: Vec<_> = missing.map(|it| format!("\"{}\"", it.name())).collect();
        let kind = match &*names {
            [name] => format!("strategy template before its scanner {name} is made"),
            names => {
                let names = names.join(" and ");
                format!("strategy template before its scanners {names} are made")
            }
        };
        unknown(&kind, &scanners.join(", "))
    }

    /// Copies what an editor would open into a new DRAFT, and nothing else (REQ-STU-015). An
    /// archived one comes back only through a restore, so it is not copied either.
    pub fn duplicate(&mut self, command: CommandEnvelope<DefinitionRequest>) -> Answer {
        let (id, key, body) = parts(command);
        self.once(id, key, |own, command| {
            let one = own.changeable(&body.id)?;
            let current = one.current();
            let current = current.ok_or_else(|| unknown("version", &body.id))?;
            let new = New {
                id: None,
                origin: DefinitionOrigin::User,
                template: None,
                cause: DefinitionCause::OwnerEdit,
                name: copy_of(&one.name),
                body: body_of(current)?,
            };
            own.make(command, new)
        })
    }

    fn make(&mut self, command: &Command, new: New) -> Result<DefinitionId, Reason> {
        let is_scanner = matches!(new.body, DefinitionBody::Scanner(_));
        let (event_id, text) = loop {
            let event_id = self.event_id(command)?;
            let text = match new.id {
                Some(id) => id.to_owned(),
                None => new_id(is_scanner, &event_id),
            };
            if self.registry.get(&text).is_none() {
                break (event_id, text);
            }
        };
        let id = if is_scanner {
            text.parse().map(DefinitionId::Scanner)
        } else {
            text.parse().map(DefinitionId::Strategy)
        };
        let id = id.map_err(|error| self.stop(Fault::NoId(error)))?;
        let saved = saved(None, &id, &new.name, new.body, new.cause, &self.rules)?;
        let created = DefinitionCreated {
            id: id.clone(),
            origin: new.origin,
            name: new.name,
            template: new.template,
        };
        let events = vec![
            Event::DefinitionCreated(created),
            Event::DefinitionDraftSaved(DefinitionDraftSaved(saved)),
        ];
        self.commit(command, &id, Some(event_id), events)?;
        Ok(id)
    }

    /// Saves a new version as the draft. Whether it can be applied is asked later: a draft may be
    /// half done. The name in it is always the one of the definition, which only `rename` changes.
    pub fn save_draft(&mut self, command: CommandEnvelope<StudioSaveDraft>) -> Answer {
        let (id, key, asked) = parts(command);
        self.once(id, key, |own, command| {
            let one = own.changeable(&asked.id)?;
            is_the_base(&one, asked.base_version)?;
            let is_of_its_kind = matches!(
                (&one.id, &asked.body),
                (DefinitionId::Scanner(_), DefinitionBody::Scanner(_))
                    | (DefinitionId::Strategy(_), DefinitionBody::Strategy(_))
            );
            if !is_of_its_kind {
                let problem = "A scanner never becomes a strategy, and a strategy never a scanner";
                return Err(invalid("body.kind", problem));
            }
            let mut saved = saved(
                Some(&one),
                &one.id,
                &one.name,
                asked.body,
                DefinitionCause::OwnerEdit,
                &own.rules,
            )?;
            saved.author = DefinitionAuthor::Owner;
            let event = Event::DefinitionDraftSaved(DefinitionDraftSaved(saved));
            own.commit(command, &one.id, None, vec![event])?;
            Ok(one.id.clone())
        })
    }

    pub fn rename(&mut self, command: CommandEnvelope<StudioRename>) -> Answer {
        let (id, key, asked) = parts(command);
        self.once(id, key, |own, command| {
            let one = own.changeable(&asked.id)?;
            let id = one.id.clone();
            let name = named(&asked.name)?;
            let event = Event::DefinitionRenamed(DefinitionRenamed { id, name });
            own.commit(command, &one.id, None, vec![event])?;
            own.outcome = Some((one.id.clone(), Outcome::Renamed));
            Ok(one.id.clone())
        })
    }

    /// The applied version is the current one again. The draft stays readable with its number.
    pub fn discard_draft(&mut self, command: CommandEnvelope<DefinitionRequest>) -> Answer {
        let (id, key, asked) = parts(command);
        self.once(id, key, |own, command| {
            let one = own.changeable(&asked.id)?;
            let of_it = |code| {
                let id = EvidenceValue::Text(one.id.to_string());
                Err(Reason::new(code, [("id", id)]))
            };
            let version = match (one.current(), one.applied()) {
                (_, None) => return of_it(ReasonCode::NeverApplied),
                (Some(draft), Some(applied)) if draft.version != applied.version => draft.version,
                _ => return of_it(ReasonCode::NoDraft),
            };
            let id = one.id.clone();
            let draft = DefinitionDraftDiscarded { id, version };
            let event = Event::DefinitionDraftDiscarded(draft);
            own.commit(command, &one.id, None, vec![event])?;
            Ok(one.id.clone())
        })
    }

    /// Puts the draft in force as the next version, with the body that was previewed. One that is
    /// PAUSED stays so (08 T-FSM-365). `permitted` is what the table of 16 §7 says to a config
    /// apply: a refusal of it is the refusal of the command. `held` are the contracts of the open
    /// trades and of the working orders, which the provider carries too.
    pub fn apply(
        &mut self,
        command: CommandEnvelope<StudioApply>,
        permitted: Result<(), Reason>,
        capacity: Capacity,
        held: &[ContractId],
    ) -> Answer {
        let (id, key, asked) = parts(command);
        self.lifecycle(
            LifecycleCommand::Apply,
            id,
            key,
            &asked.id,
            |own, command, one| {
                if one.state == Archived {
                    return Err(archived([one]));
                }
                permitted?;
                is_the_base(one, asked.base_version)?;
                let draft = one.draft();
                let draft = draft.ok_or_else(|| unknown("draft", &asked.draft_hash))?;
                own.judge(&own.registry, one, draft)?;
                let hash = draft.body_hash();
                let previewed = own.previewed.get(&one.id) == Some(&hash);
                if !previewed || hex(&hash) != asked.draft_hash {
                    let id = EvidenceValue::Text(asked.id.clone());
                    return Err(Reason::new(ReasonCode::PreviewRequired, [("id", id)]));
                }
                let applied = own.applied(one, draft)?;
                let (next, _) = own.in_the_plan(command, applied, capacity, held)?;
                own.confirm(command, &one.id, None, next)?;
                let config_version = own.in_force.now().version().number;
                own.outcome = Some((one.id.clone(), Outcome::Applied { config_version }));
                Ok(())
            },
        )
    }

    /// Nothing of it is evaluated from here on, and a proposal of it is refused. Its open trades go
    /// on under the version of their entry (08 T-FSM-196).
    pub fn pause(&mut self, command: CommandEnvelope<StudioSwitch>) -> Answer {
        let (id, key, asked) = parts(command);
        let pause = LifecycleCommand::Pause;
        self.lifecycle(pause, id, key, &asked.id, |own, command, one| {
            is_in(Active, one, &asked)?;
            let id = one.id.clone();
            let paused = Event::DefinitionPaused(DefinitionPaused { id });
            own.commit(command, &one.id, None, vec![paused])
        })
    }

    /// Runs what was paused again, when the catalogue of this build still takes it (08 T-FSM-197).
    /// The limits of today are not asked: they count for a draft (12 §9.10). It puts something in
    /// the plan, so it needs `permitted` as an apply does.
    pub fn resume(
        &mut self,
        command: CommandEnvelope<StudioSwitch>,
        permitted: Result<(), Reason>,
        capacity: Capacity,
        held: &[ContractId],
    ) -> Answer {
        let (id, key, asked) = parts(command);
        let resume = LifecycleCommand::Resume;
        self.lifecycle(resume, id, key, &asked.id, |own, command, one| {
            let paused = is_in(Paused, one, &asked)?;
            permitted?;
            own.read(paused, NO_LIMITS)?;
            let id = one.id.clone();
            let resumed = Event::DefinitionResumed(DefinitionResumed { id });
            let (next, _) = own.in_the_plan(command, resumed, capacity, held)?;
            own.confirm(command, &one.id, None, next)
        })
    }

    /// Takes the definition out of the plan. A scanner that an ACTIVE or PAUSED strategy listens to
    /// stays, judged on what holds at this moment (T-FSM-231).
    pub fn archive(&mut self, command: CommandEnvelope<DefinitionRequest>) -> Answer {
        let (id, key, asked) = parts(command);
        self.lifecycle(
            LifecycleCommand::Archive,
            id,
            key,
            &asked.id,
            |own, command, one| {
                if one.state == Archived {
                    return Err(archived([one]));
                }
                if let DefinitionId::Scanner(scanner) = &one.id {
                    let strategies = own.registry.heard_by(scanner).map(|(strategy, applied)| {
                        let text = EvidenceValue::Text;
                        let version = applied.version.get().into();
                        let it = [
                            ("id", text(strategy.id.to_string())),
                            ("name", text(strategy.name.clone())),
                            ("state", text(strategy.state.to_string())),
                            ("version", EvidenceValue::Integer(version)),
                        ];
                        it.map(|(name, value)| (name.to_owned(), value)).into()
                    });
                    let strategies: Vec<_> = strategies.collect();
                    if !strategies.is_empty() {
                        let evidence = [
                            ("scanner", EvidenceValue::Text(scanner.to_string())),
                            ("strategies", EvidenceValue::Items(strategies)),
                        ];
                        return Err(Reason::new(ReasonCode::DefinitionReferenced, evidence));
                    }
                }
                let id = one.id.clone();
                let event = Event::DefinitionArchived(DefinitionArchived { id });
                own.commit(command, &one.id, None, vec![event])
            },
        )
    }

    /// Makes a DRAFT of what was the current version when it was archived. `password` is what the
    /// check of the owner's password gave: a refusal of it is the refusal of the command.
    pub fn restore(
        &mut self,
        command: CommandEnvelope<StudioRestore>,
        password: Result<(), Reason>,
    ) -> Answer {
        let (id, key, asked) = parts(command);
        self.lifecycle(
            LifecycleCommand::Restore,
            id,
            key,
            &asked.id,
            |own, command, one| {
                if one.state != Archived {
                    return Err(unknown("archived scanner or strategy", &asked.id));
                }
                password?;
                let current = one.current();
                let current = current.ok_or_else(|| unknown("version", &asked.id))?;
                let body = body_of(current)?;
                let cause = DefinitionCause::Restore;
                let saved = saved(Some(one), &one.id, &one.name, body, cause, &own.rules)?;
                let id = one.id.clone();
                let events = vec![
                    Event::DefinitionRestored(DefinitionRestored { id }),
                    Event::DefinitionDraftSaved(DefinitionDraftSaved(saved)),
                ];
                own.commit(command, &one.id, None, events)?;
                // What comes back is previewed again, also when its body is the one of before.
                own.previewed.remove(&one.id);
                Ok(())
            },
        )
    }

    pub fn find(&self, id: &str) -> Result<Arc<Definition>, Reason> {
        let found = self.registry.get(id).map(Arc::clone);
        found.ok_or_else(|| unknown(ANY, id))
    }

    /// One that is archived is only read.
    fn changeable(&self, id: &str) -> Result<Arc<Definition>, Reason> {
        let one = self.find(id)?;
        if one.state == Archived {
            return Err(archived([&*one]));
        }
        Ok(one)
    }

    /// Runs `first` only for a key that was never processed (REQ-A-017). Any other key gets its
    /// first answer, whatever the command holds this time.
    fn once(
        &mut self,
        id: CommandId,
        key: IdempotencyKey,
        first: impl FnOnce(&mut Self, &Command) -> Result<DefinitionId, Reason>,
    ) -> Answer {
        self.outcome = None;
        if let Some(answer) = self.answers.get(&key) {
            return answer.clone();
        }
        let answer = match self.reader.record_by_key(&key) {
            Ok(Some((_, record))) => answered(id, &record),
            Ok(None) => match &self.halt {
                Some(fault) => Err(fault.reason()),
                None => {
                    let command = Command {
                        id: Some(id),
                        key,
                        ts_ns: self.clock.ts_ns(),
                        mono_ns: self.clock.mono_ns(),
                    };
                    let of_it = first(self, &command);
                    of_it.map(|of_it| {
                        let changed = || (of_it.clone(), Outcome::Changed);
                        self.outcome.get_or_insert_with(changed);
                        Done {
                            command_id: id,
                            id: of_it,
                        }
                    })
                }
            },
            Err(error) => Err(self.stop(Fault::NotRead(error))),
        };
        self.answers.insert(key, answer.clone());
        answer
    }

    /// A command that asks for another state. When it is refused, the journal says so (08
    /// T-FSM-206, 208, 231).
    fn lifecycle(
        &mut self,
        kind: LifecycleCommand,
        id: CommandId,
        key: IdempotencyKey,
        definition: &str,
        change: impl FnOnce(&mut Self, &Command, &Definition) -> Result<(), Reason>,
    ) -> Answer {
        self.once(id, key, |own, command| {
            let one = own.find(definition)?;
            let Err(reason) = change(own, command, &one) else {
                return Ok(one.id.clone());
            };
            if own.halt.is_none() {
                let refused = Event::DefinitionRefused(DefinitionRefused {
                    id: one.id.clone(),
                    command: kind,
                    reason: reason.clone(),
                });
                // Nothing changed, so the owner gets the refusal also when its record is lost.
                if own.commit(command, &one.id, None, vec![refused]).is_err() {
                    tracing::error!(
                        "the journal has no record of a refused {kind} of {}",
                        one.id
                    );
                }
            }
            own.outcome = Some((one.id.clone(), Outcome::Refused(reason.clone())));
            Err(reason)
        })
    }

    fn event_id(&mut self, command: &Command) -> Result<EventId, Reason> {
        let drawn = EventId::draw(&mut *self.ids, command.ts_ns);
        drawn.map_err(|error| self.stop(Fault::Id(error)))
    }

    /// Stores the records of a command with that of the plan that follows from them, and puts that
    /// plan in force. It asks for nothing else: what takes something out of the plan is never
    /// refused because of another definition.
    fn commit(
        &mut self,
        command: &Command,
        definition: &DefinitionId,
        first_id: Option<EventId>,
        events: Vec<Event>,
    ) -> Result<(), Reason> {
        let next = self.next(command.ts_ns, events);
        let next = next.map_err(|fault| self.stop(fault))?;
        self.confirm(command, definition, first_id, next)
    }

    fn next(&self, at: TsNs, events: Vec<Event>) -> Result<Next, Fault> {
        let config = self.in_force.now();
        let version = config.version().number;
        let registry = self.registry.clone();
        let next = Next::of(&self.rules, (&config, version), registry, at, events);
        next.map_err(Fault::OutOfPlace)
    }

    /// What follows from an apply or a resume, when the provider carries it, and how many
    /// subscriptions that takes.
    fn in_the_plan(
        &mut self,
        command: &Command,
        event: Event,
        capacity: Capacity,
        held: &[ContractId],
    ) -> Result<(Next, Option<SlotUse>), Reason> {
        let next = self.next(command.ts_ns, vec![event]);
        let next = next.map_err(|fault| self.stop(fault))?;
        let slot_use = self.slot_use(&next, capacity, held)?;
        Ok((next, slot_use))
    }

    /// How many subscriptions this plan takes, when the provider carries it (REQ-STU-014). This is
    /// the one place that asks the capacity.
    fn slot_use(
        &self,
        next: &Next,
        capacity: Capacity,
        held: &[ContractId],
    ) -> Result<Option<SlotUse>, Reason> {
        let [needed, in_use] = [&next.plan, &self.plan].map(|plan| plan.derived(held));
        // An edit of what is paused starts nothing, unless a strategy waited for it.
        if needed != in_use {
            capacity.carries(&needed, &in_use)?;
        }
        Ok(match capacity {
            Capacity::NoLimit => None,
            Capacity::Certified {
                subscriptions,
                of_a_chain,
            } => {
                let current = in_use.slots(of_a_chain);
                Some(SlotUse {
                    current,
                    adds: needed.slots(of_a_chain).saturating_sub(current),
                    limit: subscriptions,
                })
            }
        })
    }

    /// The record that puts this draft in force as the next version, with the body that it has.
    fn applied(&self, one: &Definition, draft: &SavedDefinition) -> Result<Event, Reason> {
        Ok(Event::DefinitionApplied(DefinitionApplied {
            saved: SavedDefinition {
                version: next_version(Some(one), &one.id)?,
                catalogue_version: self.rules.catalogue.version().get(),
                derived_from: Some(draft.version),
                ..draft.clone()
            },
            config_version: self.in_force.now().version().number,
            plan_epoch: self.registry.next_epoch(),
        }))
    }

    fn confirm(
        &mut self,
        command: &Command,
        definition: &DefinitionId,
        first_id: Option<EventId>,
        next: Next,
    ) -> Result<(), Reason> {
        match self.store(command, first_id, next) {
            Ok(()) => Ok(()),
            // The journal took nothing of it and goes on.
            Err(Fault::Journal(JournalError::Full)) => {
                let problem = "It was not saved, because too much waits to be written at this \
                               moment. Do it again";
                Err(not_valid(&definition.to_string(), "the change", &problem))
            }
            Err(fault) => Err(self.stop(fault)),
        }
    }

    /// Hands the records over as one item, and takes in what follows from them once they are
    /// durable. The command waits here and nowhere else.
    fn store(
        &mut self,
        command: &Command,
        first_id: Option<EventId>,
        next: Next,
    ) -> Result<(), Fault> {
        let mut drawn = first_id;
        let mut records = Vec::with_capacity(next.events.len());
        for event in &next.events {
            let event_id = match drawn.take() {
                Some(id) => id,
                None => EventId::draw(&mut *self.ids, command.ts_ns).map_err(Fault::Id)?,
            };
            records.push(Record {
                event_id,
                stream: Stream::Config,
                ts_ns: command.ts_ns,
                mono_ns: command.mono_ns,
                causation_id: command.id.map(Into::into),
                correlation_id: None,
                idempotency_key: command.key,
                event: event.clone(),
            });
        }
        let handed = self.journal.hand_over(records);
        let durable = handed.and_then(|seqs| self.journal.wait_durable(seqs.end.saturating_sub(1)));
        durable.map_err(Fault::Journal)?;
        self.take(next);
        Ok(())
    }

    fn take(&mut self, next: Next) {
        self.registry = next.registry;
        self.plan = next.plan;
        self.set_aside = next.set_aside;
    }

    /// Halts and logs it. A later fault neither takes the place of the first nor leaves a line.
    fn stop(&mut self, fault: Fault) -> Reason {
        let fault = self.halt.get_or_insert_with(|| {
            tracing::error!(
                "the command is not confirmed, and no scanner and no strategy is changed until a \
                 restart: {fault}"
            );
            self.modes.report(&fault);
            fault
        });
        fault.reason()
    }
}

fn parts<B>(command: CommandEnvelope<B>) -> (CommandId, IdempotencyKey, B) {
    (command.command_id, command.idempotency_key, command.body)
}

/// What the first command with this key was answered, by the first record that it left.
fn answered(asked: CommandId, record: &Record) -> Answer {
    let id = match &record.event {
        Event::DefinitionRefused(refused) => return Err(refused.reason.clone()),
        Event::DefinitionCreated(created) => &created.id,
        Event::DefinitionDraftSaved(draft) => &draft.0.id,
        Event::DefinitionDraftDiscarded(draft) => &draft.id,
        Event::DefinitionRenamed(renamed) => &renamed.id,
        Event::DefinitionApplied(applied) => &applied.saved.id,
        Event::DefinitionPaused(paused) => &paused.id,
        Event::DefinitionResumed(resumed) => &resumed.id,
        Event::DefinitionArchived(archived) => &archived.id,
        Event::DefinitionRestored(restored) => &restored.id,
        _ => return Err(invalid("idempotency_key", "Another command has used it")),
    };
    let caused_by = record.causation_id;
    let caused_by = caused_by.and_then(|id| CommandId::from_bytes(*id.as_bytes()).ok());
    Ok(Done {
        command_id: caused_by.unwrap_or(asked),
        id: id.clone(),
    })
}

/// A strategy trades what its scanners find. So no change of a scanner moves a strategy that is in
/// force to another instrument, with another settlement perhaps, or to the other side: the owner
/// looked at that strategy, and allowed it, where it is now. Each of them is a problem.
fn moved(definitions: &Registry, one: &Definition, draft: &SavedDefinition) -> Vec<Evidence> {
    let (DefinitionId::Scanner(id), Some(applied)) = (&one.id, one.in_force()) else {
        return Vec::new();
    };
    // As they are stored: also of a version that this build cannot read whole.
    let [old, new] = [applied, draft]
        .map(|saved| -> Value { serde_json::from_str(&saved.body).unwrap_or_default() });
    let is_another = |field: &str| {
        let new = new.get(field).filter(|new| !new.is_null());
        new.is_some_and(|new| old.get(field) != Some(new))
    };
    let (field, other) = if is_another("instrument") {
        ("instrument", "another instrument")
    } else if is_another("direction") {
        ("direction", "the other side")
    } else {
        return Vec::new();
    };
    let problems = definitions.heard_by(id).map(|(strategy, _)| {
        let problem = format!(
            "The strategy {} ({}) listens to this scanner, so the scanner cannot move to {other}. \
             Change that strategy first, or make a new scanner for {other}",
            strategy.name, strategy.id
        );
        problem_with(field, &problem)
    });
    problems.collect()
}

/// Whether the page has seen the version that is in force. In the state DRAFT there is none.
fn is_the_base(one: &Definition, base: Option<u32>) -> Result<(), Reason> {
    let in_force = one.in_force().map(|saved| saved.version.get());
    if in_force == base {
        return Ok(());
    }
    let base = base.map_or("none".to_owned(), |version| version.to_string());
    Err(unknown("version", &base))
}

/// The version in force of one in this state, when it is the one that the page shows.
fn is_in<'a>(
    state: DefinitionState,
    one: &'a Definition,
    asked: &StudioSwitch,
) -> Result<&'a SavedDefinition, Reason> {
    if one.state == Archived {
        return Err(archived([one]));
    }
    let of_it = |kind: &str| Err(unknown(kind, &asked.id));
    match one.in_force() {
        Some(applied) if one.state == state => {
            is_the_base(one, Some(asked.version))?;
            Ok(applied)
        }
        _ if state == Paused => of_it("paused scanner or strategy"),
        _ => of_it("active scanner or strategy"),
    }
}

/// The number of the version that comes next.
fn next_version(one: Option<&Definition>, id: &DefinitionId) -> Result<DefinitionVersion, Reason> {
    let version = registry::next(one.and_then(|one| one.versions().last()));
    let problem = "It has too many versions";
    version.ok_or_else(|| not_valid(&id.to_string(), "version", &problem))
}

/// The next version, a draft that the engine writes. `one` is `None` for the first one.
fn saved(
    one: Option<&Definition>,
    id: &DefinitionId,
    name: &str,
    mut body: DefinitionBody,
    cause: DefinitionCause,
    rules: &Rules,
) -> Result<SavedDefinition, Reason> {
    let catalogue_version = rules.catalogue.version().get();
    let (own_name, own_version) = match &mut body {
        DefinitionBody::Scanner(scanner) => (&mut scanner.name, &mut scanner.catalogue_version),
        DefinitionBody::Strategy(strategy) => (&mut strategy.name, &mut strategy.catalogue_version),
    };
    name.clone_into(own_name);
    *own_version = catalogue_version;
    let written = serde_json::to_string(&body);
    Ok(SavedDefinition {
        id: id.clone(),
        version: next_version(one, id)?,
        body: written.map_err(|_| not_valid(&id.to_string(), "body", &"It cannot be stored"))?,
        catalogue_version,
        cause,
        author: DefinitionAuthor::Engine,
        derived_from: one.and_then(Definition::current).map(|from| from.version),
        targets: targets_of(&body),
    })
}

/// `sc_` or `st_` and 8 symbols from the last 40 bits of the id of its first record, all of which
/// are random. In Crockford's alphabet no two symbols look alike.
fn new_id(is_scanner: bool, event_id: &EventId) -> String {
    const SYMBOLS: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
    let bits = u128::from_be_bytes(*event_id.as_bytes());
    let symbols = (0..8).rev().filter_map(|place| {
        let symbol = usize::try_from(bits >> (5 * place) & 31).ok()?;
        SYMBOLS.get(symbol).copied().map(char::from)
    });
    let kind = if is_scanner { "sc_" } else { "st_" };
    kind.chars().chain(symbols).collect()
}

pub(crate) fn hex(hash: &PayloadHash) -> String {
    let bytes = hash.as_bytes().iter();
    bytes.map(|byte| format!("{byte:02x}")).collect()
}

/// What stops the commands until a restart.
#[derive(Debug)]
pub enum Fault {
    /// A record got no id, so nothing was handed over.
    Id(IdError),
    NoId(DefinitionError),
    /// The journal did not confirm the records. A restart shows whether they are stored.
    Journal(JournalError),
    /// Whether a key was processed before cannot be read.
    NotRead(ReadError),
    /// The engine made a record that does not follow from the ones before. It was not handed over.
    OutOfPlace(OutOfPlace),
}

impl Fault {
    /// The invariant of 20 that failed.
    fn invariant(&self) -> HaltCause {
        match self {
            Self::Id(_) | Self::NoId(_) | Self::Journal(_) => HaltCause::JournalAppendFailures,
            Self::NotRead(_) | Self::OutOfPlace(_) => HaltCause::DatabaseIntegrity,
        }
    }

    /// The refusal of every command after it.
    fn reason(&self) -> Reason {
        let invariant = self.invariant().to_string();
        let evidence = [("halt_reason", EvidenceValue::Text(invariant))];
        Reason::new(ReasonCode::HaltedResumeRequired, evidence)
    }
}

impl Halting for Fault {
    /// Each one stops the commands until a restart. A command that finds no room in the journal
    /// makes no fault.
    fn halts(&self) -> Option<HaltCause> {
        Some(self.invariant())
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Id(error) => error.fmt(f),
            Self::NoId(error) => error.fmt(f),
            Self::Journal(error) => error.fmt(f),
            Self::NotRead(error) => error.fmt(f),
            Self::OutOfPlace(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Fault {}

/// Why the definitions could not be read. Nothing stored was repaired or replaced.
#[derive(Debug)]
pub enum StartError {
    NotOpened(OpenError),
    NotRead(ReadError),
    OutOfPlace(OutOfPlace),
    /// The plan that follows from the states is not stored, so nothing may run.
    NoPlan(Fault),
    /// A file that ships with this build is wrong.
    Catalogue(CatalogueError),
    Presets(PresetsError),
    Template(TemplateError),
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOpened(error) => error.fmt(f),
            Self::NotRead(error) => error.fmt(f),
            Self::OutOfPlace(error) => error.fmt(f),
            Self::NoPlan(fault) => fault.fmt(f),
            Self::Catalogue(error) => error.fmt(f),
            Self::Presets(error) => error.fmt(f),
            Self::Template(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for StartError {}

#[cfg(test)]
pub(crate) mod tests;
