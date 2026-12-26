//! What a rollback or an import of the settings brings back of the scanners and the strategies
//! (12 §9.7, 19 §4). It is only said here. The ConfigAuthority stores it with the new version of
//! the settings as one item, and hands it back once that is durable.

use super::check::{body_of, not_valid};
use super::compile::Next;
use super::registry::Definition;
use super::{Definitions, Fault, named, saved};
use api::types::studio::DefinitionBody;
use intellect_core::config::SettingValue;
use intellect_core::contract::ContractId;
use intellect_core::definition::{DefinitionVersion, StrategyId};
use intellect_core::enums::DefinitionState::{Archived, Draft};
use intellect_core::event::{
    DefinitionApplied, DefinitionCause, DefinitionCreated, DefinitionDraftSaved, DefinitionId,
    DefinitionOrigin, DefinitionTarget, Event, PlanMember, SavedDefinition,
};
use intellect_core::reason::{Reason, ReasonCode};
use intellect_core::time::TsNs;
use trading::signal::plan::Capacity;

/// The settings of a strategy that can raise a limit (19 §4 "What raises a risk limit").
const LANE: [&str; 3] = [
    "lane.{lane}.per_trade_risk_pct",
    "lane.{lane}.max_concurrent",
    "lane.{lane}.shield",
];

/// What comes back with a version of the settings.
#[derive(Debug, Default)]
pub struct Back {
    /// Its records, in their order.
    pub events: Vec<Event>,
    pub strategies: Vec<StrategyBack>,
    /// Why nothing can come back. The whole change is refused with it.
    pub refused: Option<Reason>,
}

/// A strategy version that comes back or stays out.
#[derive(Debug)]
pub struct StrategyBack {
    pub id: StrategyId,
    /// The one that was applied here before, or the number of a new draft.
    pub version: DefinitionVersion,
    pub stays_out: Option<ReasonCode>,
    /// The settings of [`LANE`] that change in what is in force, each with its old and new value.
    pub changes: Vec<(&'static str, [SettingValue; 2])>,
}

/// A scanner or a strategy of a bundle. Only its form is right.
#[derive(Clone, Debug)]
pub struct Carried {
    pub id: DefinitionId,
    pub body: DefinitionBody,
}

/// What is asked for.
struct Wanted {
    id: DefinitionId,
    /// Or why this build cannot read it.
    body: Result<DefinitionBody, Reason>,
    /// The version with this body that was applied here before.
    from: Option<DefinitionVersion>,
}

impl Definitions {
    /// What a rollback to this version of the settings brings back. That version will be number
    /// `next`.
    pub fn of_version(
        &mut self,
        version: u64,
        next: u64,
        capacity: Capacity,
        held: &[ContractId],
    ) -> Back {
        let members = match self.plan_of(version) {
            Ok(members) => members,
            Err(fault) => return self.nothing(fault),
        };
        let wanted = members.into_iter().filter_map(|member| {
            let one = self.registry.get(&member.id.to_string())?;
            let saved = one.version(Some(member.version))?;
            Some(Wanted {
                id: member.id,
                body: body_of(saved),
                from: Some(member.version),
            })
        });
        let wanted = wanted.collect();
        self.back(wanted, DefinitionCause::Rollback, next, capacity, held)
    }

    /// The members of the plan that was activated last while this version or an earlier one was the
    /// latest. The order of the journal says so: a plan is only stored when its members change, so
    /// that of this version can name an earlier one.
    fn plan_of(&self, version: u64) -> Result<Vec<PlanMember>, Fault> {
        let mut members = Vec::new();
        for (_, record) in self.reader.config_records().map_err(Fault::NotRead)? {
            match record.event {
                Event::ConfigVersionApplied(applied) if applied.number > version => break,
                Event::PlanActivated(plan) => members = plan.members,
                _ => {}
            }
        }
        Ok(members)
    }

    /// The same of an import. What was never applied here comes as a draft.
    pub fn of_bundle(
        &mut self,
        carried: Vec<Carried>,
        next: u64,
        capacity: Capacity,
        held: &[ContractId],
    ) -> Back {
        let wanted = carried.into_iter().map(|Carried { id, body }| Wanted {
            from: self.applied_with(&id, &body),
            id,
            body: Ok(body),
        });
        let wanted = wanted.collect();
        self.back(wanted, DefinitionCause::Import, next, capacity, held)
    }

    /// The last version with this body that was applied here.
    fn applied_with(&self, id: &DefinitionId, body: &DefinitionBody) -> Option<DefinitionVersion> {
        let one = self.registry.get(&id.to_string())?;
        let text = self.text(one, body.clone())?;
        let mut steps = one.history().iter().rev();
        steps.find_map(|step| {
            let applied = one.version(step.applied)?;
            self.says(one, applied, &text).then_some(applied.version)
        })
    }

    /// What belongs to the latest version, for an export: what is in force. One that this build
    /// cannot read would make the whole file unreadable, so the file goes without it.
    pub fn carried(&self) -> Vec<Carried> {
        let in_force = self.registry.all().filter_map(Definition::in_force);
        let in_force = in_force.filter_map(|saved| {
            let body = body_of(saved).inspect_err(|_| {
                tracing::error!("the export goes without {}, which cannot be read", saved.id);
            });
            Some(Carried {
                id: saved.id.clone(),
                body: body.ok()?,
            })
        });
        in_force.collect()
    }

    /// Takes in what came back. Its records are durable since `at`.
    pub fn came_back(&mut self, at: TsNs, events: &[Event]) -> Result<(), Reason> {
        for event in events {
            let learned = self.registry.learn(at, event);
            learned.map_err(|error| self.stop(Fault::OutOfPlace(error)))?;
        }
        self.settings_changed()
    }

    fn nothing(&mut self, fault: Fault) -> Back {
        Back {
            refused: Some(self.stop(fault)),
            ..Back::default()
        }
    }

    fn back(
        &mut self,
        mut wanted: Vec<Wanted>,
        cause: DefinitionCause,
        next: u64,
        capacity: Capacity,
        held: &[ContractId],
    ) -> Back {
        // The owner's settings go on without the scanners and strategies.
        if let Some(fault) = self.halt.as_ref().filter(|_| !wanted.is_empty()) {
            return Back {
                refused: Some(fault.reason()),
                ..Back::default()
            };
        }
        let mut back = Back::default();
        // A strategy names its scanners, so they stand before it.
        wanted.sort_by_key(|one| matches!(one.id, DefinitionId::Strategy(_)));
        for one in wanted {
            if let Err(reason) = self.one_back(one, cause, next, &mut back) {
                back.refused.get_or_insert(reason);
            }
        }
        if back.refused.is_none() && !back.events.is_empty() {
            let events = std::mem::take(&mut back.events);
            match self.judged(events, next, capacity, held) {
                Ok(events) => back.events = events,
                Err(reason) => back.refused = Some(reason),
            }
        }
        if back.refused.is_some() {
            back.events.clear();
        }
        back
    }

    /// Nothing becomes ACTIVE here that is not ACTIVE today, and what is archived stays so (12
    /// §9.7).
    fn one_back(
        &self,
        wanted: Wanted,
        cause: DefinitionCause,
        next: u64,
        back: &mut Back,
    ) -> Result<(), Reason> {
        let Wanted { id, body, from } = wanted;
        let one = self.registry.get(&id.to_string()).map(|one| &**one);
        if one.is_some_and(|one| one.id != id) {
            let problem = "It is a scanner in one place and a strategy in the other";
            return Err(not_valid(&id.to_string(), "id", &problem));
        }
        let saved = body.and_then(|body| {
            let name = match one {
                Some(one) => one.name.clone(),
                None => named(name_of(&body))?,
            };
            let made = saved(one, &id, &name, body, cause, &self.rules)?;
            Ok(SavedDefinition {
                derived_from: from,
                ..made
            })
        });
        let version = match (from, &saved) {
            (Some(from), _) => from,
            (None, Ok(saved)) => saved.version,
            (None, Err(reason)) => return Err(reason.clone()),
        };
        let mut comes = |stays_out, changes| {
            if let DefinitionId::Strategy(id) = &id {
                back.strategies.push(StrategyBack {
                    id: id.clone(),
                    version,
                    stays_out,
                    changes,
                });
            }
        };
        if one.is_some_and(|one| one.state == Archived) {
            comes(Some(ReasonCode::DefinitionArchived), Vec::new());
            return Ok(());
        }
        let saved = match saved {
            Ok(saved) => saved,
            // What this build cannot read runs in no build but the one that wrote it.
            Err(_) if one.and_then(Definition::in_force).map(|own| own.version) == from => {
                return Ok(());
            }
            Err(reason) => return Err(reason),
        };
        // What was applied here goes to where it was. Nothing else is in force without a preview.
        let is_in_force = from.is_some() && one.is_some_and(|one| one.state != Draft);
        let today = one.and_then(|one| match is_in_force {
            true => one.in_force(),
            false => one.current(),
        });
        if let Some((one, today)) = one.zip(today)
            && self.says(one, today, &saved.body)
        {
            return Ok(());
        }
        if saved.targets.iter().any(|target| self.is_archived(target)) {
            comes(Some(ReasonCode::DefinitionArchived), Vec::new());
            return Ok(());
        }
        if let Some(one) = one.filter(|one| self.has_work(one)) {
            let again = match cause {
                DefinitionCause::Import => "import",
                _ => "restore",
            };
            let problem = format!(
                "{} has a draft that waits. Apply or discard it first, then {again} again",
                one.name
            );
            return Err(not_valid(&id.to_string(), "draft", &problem));
        }
        if is_in_force {
            comes(None, changes([today, Some(&saved)]));
            back.events
                .push(Event::DefinitionApplied(DefinitionApplied {
                    saved,
                    config_version: next,
                    plan_epoch: self.registry.next_epoch(),
                }));
            return Ok(());
        }
        comes(None, Vec::new());
        if one.is_none() {
            let body = body_of(&saved)?;
            back.events
                .push(Event::DefinitionCreated(DefinitionCreated {
                    id,
                    origin: DefinitionOrigin::Import,
                    name: name_of(&body).to_owned(),
                    template: None,
                }));
        }
        let draft = DefinitionDraftSaved(saved);
        back.events.push(Event::DefinitionDraftSaved(draft));
        Ok(())
    }

    /// The same questions as at an apply, asked of everything together: each version is judged with
    /// the others as they stand afterwards. Gives the records with that of the plan.
    fn judged(
        &mut self,
        events: Vec<Event>,
        next: u64,
        capacity: Capacity,
        held: &[ContractId],
    ) -> Result<Vec<Event>, Reason> {
        let config = self.in_force.now();
        let registry = self.registry.clone();
        let next = Next::of(
            &self.rules,
            (&config, next),
            registry,
            self.clock.ts_ns(),
            events,
        );
        let next = next.map_err(|error| self.stop(Fault::OutOfPlace(error)))?;
        for event in &next.events {
            if let Event::DefinitionApplied(applied) = event {
                let one = self.find(&applied.saved.id.to_string())?;
                self.judge(&next.registry, &one, &applied.saved)?;
            }
        }
        self.slot_use(&next, capacity, held)?;
        Ok(next.events)
    }

    fn is_archived(&self, target: &DefinitionTarget) -> bool {
        let DefinitionTarget::Scanner(id) = target else {
            return false;
        };
        let one = self.registry.get(&id.to_string());
        one.is_some_and(|one| one.state == Archived)
    }

    /// Whether a draft waits that says something else than what was applied last.
    fn has_work(&self, one: &Definition) -> bool {
        let Some(current) = one.current() else {
            return false;
        };
        let applied = one.applied();
        applied.is_none_or(|applied| {
            applied.version != current.version && !self.says(one, applied, &current.body)
        })
    }

    /// Whether this version of it says the same as this text. A new name and a new catalogue make no
    /// version, but both stand in the body. So they are taken as they are today.
    fn says(&self, one: &Definition, version: &SavedDefinition, text: &str) -> bool {
        let of_today = || self.text(one, body_of(version).ok()?);
        version.body == text || of_today().is_some_and(|own| own == text)
    }

    /// The body as a version of today would store it.
    fn text(&self, one: &Definition, body: DefinitionBody) -> Option<String> {
        let cause = DefinitionCause::OwnerEdit;
        let made = saved(Some(one), &one.id, &one.name, body, cause, &self.rules);
        Some(made.ok()?.body)
    }
}

fn name_of(body: &DefinitionBody) -> &str {
    match body {
        DefinitionBody::Scanner(scanner) => &scanner.name,
        DefinitionBody::Strategy(strategy) => &strategy.name,
    }
}

/// The settings of [`LANE`] that differ between what is in force and what takes its place.
fn changes(versions: [Option<&SavedDefinition>; 2]) -> Vec<(&'static str, [SettingValue; 2])> {
    let [old, new] = versions.map(|saved| lane_of(saved.map(body_of)));
    let values = LANE.into_iter().zip(old.into_iter().zip(new));
    let changed = values.filter(|(_, (old, new))| old != new);
    changed.map(|(id, (old, new))| (id, [old, new])).collect()
}

/// Of what this build cannot read each value is an empty text, which nobody can compare. So it
/// counts as raised.
fn lane_of(body: Option<Result<DefinitionBody, Reason>>) -> [SettingValue; 3] {
    let Some(Ok(DefinitionBody::Strategy(body))) = body else {
        return LANE.map(|_| SettingValue::Text(String::new()));
    };
    let share = body.per_trade_risk_pct.map(|share| share.0);
    let shield = body.shield.map(|shield| shield.0.to_string());
    [
        share.map_or(SettingValue::Unset, SettingValue::Pct),
        body.max_concurrent
            .map_or(SettingValue::Unset, SettingValue::Int),
        shield.map_or(SettingValue::Unset, SettingValue::Text),
    ]
}
