//! The Studio as the pages see it (19 §4, 12 §9). It shows what [`Definitions`] holds and tells what
//! became of a command, and it decides nothing. What it shows is tested with the definitions, and
//! here how the engine serves it.

use crate::definitions::{Definition, Definitions, Outcome, SetAside, body_of};
use api::ops::studio::{problem, sentence, stands};
use api::types::studio::{
    AppliedVersion, ArchiveImpact, DefinitionDetail, DefinitionKind, DefinitionRow,
    DefinitionStanding, Definitions as Shown, DefinitionsRequest, HistoryKept, LifecycleEvent,
    LifecycleStep, OpenWork, ReferringStrategy, StudioChange, StudioOutcome,
};
use api::types::text::{Text, Word};
use intellect_core::enums::DefinitionState::Draft;
use intellect_core::event::{DefinitionId, EventType, SavedDefinition};
use intellect_core::reason::Reason;
use intellect_core::scope::InstrumentId;
use intellect_core::time::TsNs;
use market::registry::Registry;
use std::sync::Arc;
use storage::read::{NamedBy, ReadError, Reader};

pub(crate) struct Studio {
    pub(crate) definitions: Definitions,
    /// For the clocks of New York.
    registry: Arc<Registry>,
}

impl Studio {
    pub(crate) fn new(definitions: Definitions, registry: Arc<Registry>) -> Self {
        Self {
            definitions,
            registry,
        }
    }

    /// A moment on the clocks of New York, for a text of the platform itself.
    pub(crate) fn local_time(&self, moment: TsNs) -> String {
        self.registry.local_time(InstrumentId::Spy, moment)
    }

    /// `studio.definitions`, and the snapshot of the topic when nothing narrows it down.
    pub(crate) fn list(
        &self,
        reader: &Reader,
        asked: &DefinitionsRequest,
    ) -> Result<Shown, ReadError> {
        let all = self.definitions.registry().all();
        let wanted = all.filter(|one| {
            let is_kind = |kind| kind == DefinitionKind::from(&one.id);
            asked.kind.is_none_or(is_kind) && asked.state.is_none_or(|state| state.0 == one.state)
        });
        let rows = wanted.map(|one| self.row(reader, one));
        let definitions = rows.collect::<Result<_, _>>()?;
        Ok(Shown { definitions })
    }

    /// `studio.definition`.
    pub(crate) fn detail(
        &self,
        reader: &Reader,
        one: &Definition,
    ) -> Result<DefinitionDetail, ReadError> {
        let at = |ts| self.local_time(ts);
        let applied = one.history().iter().rev();
        let applied = applied.filter_map(|step| Some((step.at, one.version(step.applied)?)));
        let versions = applied.map(|(ts, saved)| {
            let (body, unreadable) = match body_of(saved) {
                Ok(body) => (Some(body), None),
                Err(reason) => (None, Some(problem(&reason))),
            };
            AppliedVersion {
                version: saved.version.get(),
                cause: saved.cause.into(),
                applied: at(ts),
                live_approved: live_approved(&one.id),
                body,
                problem: unreadable,
            }
        });
        let history = one.history().iter().filter_map(|step| {
            let event = match step.event {
                EventType::DefinitionCreated => LifecycleEvent::Created,
                EventType::DefinitionApplied => LifecycleEvent::Applied,
                EventType::DefinitionPaused => LifecycleEvent::Paused,
                EventType::DefinitionResumed => LifecycleEvent::Resumed,
                EventType::DefinitionArchived => LifecycleEvent::Archived,
                EventType::DefinitionRestored => LifecycleEvent::Restored,
                // No other record is a step.
                _ => return None,
            };
            let at = at(step.at);
            Some(LifecycleStep { at, event })
        });
        Ok(DefinitionDetail {
            row: self.row(reader, one)?,
            body: one.current().and_then(|saved| body_of(saved).ok()),
            versions: versions.collect(),
            history: history.collect(),
        })
    }

    /// `studio.archive_impact`: what an archive would affect at this moment. The archive itself is
    /// judged again when its command comes (REQ-STU-012).
    pub(crate) fn impact(
        &self,
        reader: &Reader,
        one: &Definition,
    ) -> Result<ArchiveImpact, ReadError> {
        let named_by = reader.named_by(&one.id.to_string())?;
        let referenced_by = match &one.id {
            DefinitionId::Scanner(scanner) => {
                self.definitions.registry().heard_by(scanner).collect()
            }
            DefinitionId::Strategy(_) => Vec::new(),
        };
        let strategies = referenced_by.into_iter().filter_map(|(strategy, applied)| {
            let DefinitionId::Strategy(id) = &strategy.id else {
                return None;
            };
            Some(ReferringStrategy {
                id: Text(id.clone()),
                name: strategy.name.clone(),
                state: Word(strategy.state),
                in_force_version: applied.version.get(),
            })
        });
        let NamedBy {
            decisions,
            trades,
            open_trades,
            working_orders,
        } = named_by;
        Ok(ArchiveImpact {
            id: one.id.to_string(),
            kind: (&one.id).into(),
            state: Word(one.state),
            version: shown_version(one),
            referenced_by: strategies.collect(),
            // No setting names the scanners or the strategies of an alert.
            alert_routes: Vec::new(),
            open: OpenWork {
                open_trades,
                working_orders,
            },
            history_kept: HistoryKept {
                decisions,
                trades,
                versions: one.versions().last().map_or(0, |last| last.version.get()),
            },
        })
    }

    /// Does this work, and says what the topic has to tell of it once its records are durable: what
    /// became of the definition that a command named, and then every other one that came back with
    /// the settings, or that runs from now on, or no longer.
    pub(crate) fn watch<A>(
        &mut self,
        reader: &Reader,
        work: impl FnOnce(&mut Definitions) -> A,
    ) -> (A, Vec<StudioChange>) {
        let before = self.definitions.registry().clone();
        let aside_before = self.definitions.set_aside().to_vec();
        let answer = work(&mut self.definitions);
        let outcome = self.definitions.take_outcome();
        let named = outcome.as_ref().map(|(id, _)| id.clone());
        let aside = self.definitions.set_aside();
        let of = |list: &[SetAside], id: &DefinitionId| {
            let found = list.iter().find(|it| it.id == *id);
            found.map(|it| it.reason.clone())
        };
        let others = self.definitions.registry().all().filter(|one| {
            let is_as_before = before
                .get(&one.id.to_string())
                .is_some_and(|was| **was == **one)
                && of(&aside_before, &one.id) == of(aside, &one.id);
            Some(&one.id) != named.as_ref() && !is_as_before
        });
        let others = others.map(|one| (one.id.clone(), Outcome::Changed));
        let changes = outcome.into_iter().chain(others);
        let changes = changes.filter_map(|(id, outcome)| self.change(reader, &id, outcome));
        let changes = changes.collect();
        (answer, changes)
    }

    /// What the topic tells when a trade of this strategy has begun or ended.
    pub(crate) fn counted(&self, reader: &Reader, strategy: &str) -> Option<StudioChange> {
        let one = self.definitions.registry().get(strategy)?;
        self.change(reader, &one.id, Outcome::Changed)
    }

    fn change(&self, reader: &Reader, id: &DefinitionId, outcome: Outcome) -> Option<StudioChange> {
        let one = self.definitions.registry().get(&id.to_string())?;
        let standing = || DefinitionStanding {
            draft_version: one.draft().map(|draft| draft.version.get()),
            live_approved: live_approved(id),
            open_trades: open_trades(reader, id).unwrap_or_else(|error| {
                tracing::error!("the open trades of {id} are not told: {error}");
                None
            }),
            reason_code: self.why(one).map(|reason| Text(reason.code)),
        };
        let outcome = match outcome {
            Outcome::Changed => stands(one.state, standing()),
            Outcome::Renamed => StudioOutcome::Renamed(standing()),
            Outcome::Applied { config_version } => StudioOutcome::Applied {
                config_version,
                live_approved: live_approved(id),
            },
            Outcome::Checked(checked) => StudioOutcome::Validated {
                draft_version: checked.draft_version.get(),
                warmup_bars: checked.warmup_bars,
                slot_use: checked.slot_use,
                draft_hash: checked.draft_hash,
            },
            Outcome::Refused(reason) => StudioOutcome::Rejected {
                reason_code: Text(reason.code),
                evidence: reason.evidence,
            },
        };
        Some(StudioChange {
            id: id.to_string(),
            kind: id.into(),
            name: one.name.clone(),
            version: shown_version(one),
            outcome,
        })
    }

    fn row(&self, reader: &Reader, one: &Definition) -> Result<DefinitionRow, ReadError> {
        let body = one.current().and_then(|saved| body_of(saved).ok());
        let unreadable = || "This version of the app cannot read what it does".to_owned();
        Ok(DefinitionRow {
            id: one.id.to_string(),
            kind: (&one.id).into(),
            name: one.name.clone(),
            state: Word(one.state),
            version: shown_version(one),
            draft_version: one.draft().map(|draft| draft.version.get()),
            live_approved: live_approved(&one.id),
            open_trades: open_trades(reader, &one.id)?,
            sentence: body.as_ref().map_or_else(unreadable, sentence),
            problem: self.why(one).as_ref().map(problem),
        })
    }

    /// Why it does not run although it is ACTIVE, or which condition of what runs never gives a
    /// result, or why the editor cannot open it.
    fn why(&self, one: &Definition) -> Option<Reason> {
        let mut set_aside = self.definitions.set_aside().iter();
        let not_run = set_aside.find(|it| it.id == one.id);
        let not_run = not_run.map(|it| it.reason.clone());
        let silent = not_run.or_else(|| self.definitions.without_result(one));
        silent.or_else(|| body_of(one.current()?).err())
    }
}

/// The version that was applied last, also of one that is archived. In the state DRAFT, and of one
/// that was never applied, that of the draft.
fn shown_version(one: &Definition) -> u32 {
    let applied = one.applied().filter(|_| one.state != Draft);
    let shown: Option<&SavedDefinition> = applied.or_else(|| one.current());
    // A definition and its first version are one item of the journal.
    shown.map_or(1, |saved| saved.version.get())
}

/// Nobody can approve a version for live trades in this build (16 §8), so none is approved.
fn live_approved(id: &DefinitionId) -> Option<bool> {
    matches!(id, DefinitionId::Strategy(_)).then_some(false)
}

/// `None` for a scanner.
fn open_trades(reader: &Reader, id: &DefinitionId) -> Result<Option<u32>, ReadError> {
    match id {
        DefinitionId::Scanner(_) => Ok(None),
        DefinitionId::Strategy(id) => reader.open_trades(&id.to_string()).map(Some),
    }
}

#[cfg(test)]
mod tests;
