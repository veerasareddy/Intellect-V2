//! The scanners and the strategies as their records leave them (10 §3b, 12 §9.1). The tables of
//! `storage` are made from the same records by the same rules.

use super::compile::SetAside;
use super::hex;
use intellect_core::definition::{DefinitionVersion, ScannerId};
use intellect_core::enums::DefinitionState::{self, Active, Archived, Draft, Paused};
use intellect_core::event::{
    DefinitionId, DefinitionOrigin, DefinitionTarget, Event, EventType, PlanActivated, PlanMember,
    Record, SavedDefinition,
};
use intellect_core::id::PayloadHash;
use intellect_core::time::TsNs;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

/// A scanner or a strategy with every version it ever had.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Definition {
    pub id: DefinitionId,
    pub origin: DefinitionOrigin,
    pub name: String,
    /// The template that it was made from.
    pub template: Option<String>,
    pub state: DefinitionState,
    /// Version 1 stands first, and none is missing.
    versions: Vec<SavedDefinition>,
    current: Option<DefinitionVersion>,
    applied: Option<DefinitionVersion>,
    history: Vec<Step>,
    /// How many were made before it.
    place: usize,
}

/// A record that asked for a state (08), also for the one that the definition had already.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub at: TsNs,
    pub event: EventType,
    /// The version that an apply put in force.
    pub applied: Option<DefinitionVersion>,
}

impl Definition {
    pub fn versions(&self) -> &[SavedDefinition] {
        &self.versions
    }

    /// The oldest first.
    pub fn history(&self) -> &[Step] {
        &self.history
    }

    pub fn version(&self, number: Option<DefinitionVersion>) -> Option<&SavedDefinition> {
        let mut versions = self.versions.iter();
        versions.find(|saved| Some(saved.version) == number)
    }

    /// The one that an editor opens: the draft, or the applied one when no draft waits.
    pub fn current(&self) -> Option<&SavedDefinition> {
        self.version(self.current)
    }

    /// The one that was applied last. After a restore it is not in force.
    pub fn applied(&self) -> Option<&SavedDefinition> {
        self.version(self.applied)
    }

    /// The one that counts while the definition is ACTIVE or PAUSED.
    pub fn in_force(&self) -> Option<&SavedDefinition> {
        self.applied()
            .filter(|_| matches!(self.state, Active | Paused))
    }

    /// The draft that waits for an apply.
    pub fn draft(&self) -> Option<&SavedDefinition> {
        let waits = match self.state {
            Draft => true,
            Active | Paused => self.current != self.applied,
            Archived => false,
        };
        self.current().filter(|_| waits)
    }
}

/// Every definition of the install, whatever its state, and the plan that was activated last.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Registry {
    /// By the text of the id: no scanner and strategy share one. A copy of the registry shares them.
    definitions: BTreeMap<String, Arc<Definition>>,
    plan: Option<PlanActivated>,
}

/// A record that the machine of 08 does not allow after those before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutOfPlace {
    Definition(DefinitionId),
    Plan(u64),
}

impl fmt::Display for OutOfPlace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Definition(id) => write!(f, "a record of {id} does not follow the ones before"),
            Self::Plan(epoch) => write!(f, "plan {epoch} does not come after the last one"),
        }
    }
}

impl std::error::Error for OutOfPlace {}

impl Registry {
    /// As the records of the stream `config` leave it, each with its `seq`.
    pub fn of(records: &[(u64, Record)]) -> Result<Self, OutOfPlace> {
        let mut registry = Self::default();
        for (_, record) in records {
            registry.learn(record.ts_ns, &record.event)?;
        }
        Ok(registry)
    }

    pub fn runs_a_strategy(&self) -> bool {
        let is_strategy = |one: &Definition| matches!(one.id, DefinitionId::Strategy(_));
        self.all()
            .any(|one| one.state == Active && is_strategy(one))
    }

    /// What a played session takes over from the records that this registry was made of (33 §5,
    /// point 3): every version of the settings, and what is ACTIVE with all of its own records. A
    /// scanner that is paused comes along, and stays so, when a strategy that is ACTIVE listens to
    /// it, because that strategy cannot be read without it. The run makes a plan of its own.
    pub fn copy_of_what_runs(&self, records: Vec<(u64, Record)>) -> Vec<Record> {
        let mut runs = Vec::new();
        for one in self.all().filter(|one| one.state == Active) {
            runs.push(one.id.clone());
            let targets = one.in_force().into_iter().flat_map(|saved| &saved.targets);
            runs.extend(targets.filter_map(|target| match target {
                DefinitionTarget::Scanner(id) => Some(DefinitionId::Scanner(id.clone())),
                DefinitionTarget::Instrument(_) | DefinitionTarget::AlertRoute(_) => None,
            }));
        }
        let is_copied = |event: &Event| match event {
            Event::DefinitionCreated(it) => runs.contains(&it.id),
            Event::DefinitionDraftSaved(it) => runs.contains(&it.0.id),
            Event::DefinitionDraftDiscarded(it) => runs.contains(&it.id),
            Event::DefinitionRenamed(it) => runs.contains(&it.id),
            Event::DefinitionApplied(it) => runs.contains(&it.saved.id),
            Event::DefinitionPaused(it) => runs.contains(&it.id),
            Event::DefinitionResumed(it) => runs.contains(&it.id),
            Event::DefinitionArchived(it) => runs.contains(&it.id),
            Event::DefinitionRestored(it) => runs.contains(&it.id),
            Event::ConfigVersionApplied(_) | Event::ConfigFieldsActivated(_) => true,
            _ => false,
        };
        let records = records.into_iter().map(|(_, record)| record);
        records.filter(|it| is_copied(&it.event)).collect()
    }

    pub fn get(&self, id: &str) -> Option<&Arc<Definition>> {
        self.definitions.get(id)
    }

    /// In the order of the ids.
    pub fn all(&self) -> impl Iterator<Item = &Definition> {
        self.definitions.values().map(|one| &**one)
    }

    /// The strategies that are ACTIVE or PAUSED and name this scanner, each with its version in
    /// force.
    pub fn heard_by(
        &self,
        scanner: &ScannerId,
    ) -> impl Iterator<Item = (&Definition, &SavedDefinition)> {
        let named = DefinitionTarget::Scanner(scanner.clone());
        let in_force = self.all();
        let in_force = in_force.filter_map(|one| Some((one, one.in_force()?)));
        in_force.filter(move |(_, applied)| applied.targets.contains(&named))
    }

    pub fn plan(&self) -> Option<&PlanActivated> {
        self.plan.as_ref()
    }

    /// The plan that has to be activated for what holds here. `None`: the last one has the same
    /// members. A definition is in it while it is ACTIVE or PAUSED, and those that are set aside
    /// stand in it as paused.
    pub fn following_plan(
        &self,
        config_version: u64,
        set_aside: &[SetAside],
    ) -> Option<PlanActivated> {
        let mut content = String::new();
        let mut members = Vec::new();
        for one in self.all() {
            let Some(saved) = one.in_force() else {
                continue;
            };
            let (id, version) = (one.id.clone(), saved.version);
            let paused = one.state == Paused || set_aside.iter().any(|it| it.id == id);
            let hash = hex(&saved.body_hash());
            content.push_str(&format!("{id} {} {paused} {hash}\n", version.get()));
            members.push(PlanMember {
                id,
                version,
                paused,
            });
        }
        let last = self.plan.as_ref();
        if last.map_or(&[][..], |last| &last.members) == members {
            return None;
        }
        Some(PlanActivated {
            plan_epoch: self.next_epoch(),
            config_version,
            plan_hash: PayloadHash::of(content.as_bytes()),
            members,
        })
    }

    /// The number of the plan that is activated next.
    pub fn next_epoch(&self) -> u64 {
        self.plan.as_ref().map_or(0, |last| last.plan_epoch) + 1
    }

    /// Those that were made from this template, in their order.
    pub fn made_from(&self, template: &str) -> Vec<&Definition> {
        let of_it = |one: &&Definition| one.template.as_deref() == Some(template);
        let mut made: Vec<_> = self.all().filter(of_it).collect();
        made.sort_by_key(|one| one.place);
        made
    }

    /// Takes in a record that is durable. There is no other way in, so what is held here cannot
    /// differ from the journal. `at` is the time of the record. After an error nothing of it is
    /// taken.
    pub fn learn(&mut self, at: TsNs, event: &Event) -> Result<(), OutOfPlace> {
        self.take(event)?;
        let (id, applied) = match event {
            Event::DefinitionCreated(created) => (&created.id, None),
            Event::DefinitionApplied(applied) => (&applied.saved.id, Some(applied.saved.version)),
            Event::DefinitionPaused(paused) => (&paused.id, None),
            Event::DefinitionResumed(resumed) => (&resumed.id, None),
            Event::DefinitionArchived(archived) => (&archived.id, None),
            Event::DefinitionRestored(restored) => (&restored.id, None),
            _ => return Ok(()),
        };
        if let Some(one) = self.definitions.get_mut(&id.to_string()) {
            let event = event.event_type();
            Arc::make_mut(one).history.push(Step { at, event, applied });
        }
        Ok(())
    }

    fn take(&mut self, event: &Event) -> Result<(), OutOfPlace> {
        match event {
            Event::DefinitionCreated(created) => {
                let id = created.id.to_string();
                if self.definitions.contains_key(&id) {
                    return Err(OutOfPlace::Definition(created.id.clone()));
                }
                let definition = Definition {
                    id: created.id.clone(),
                    origin: created.origin,
                    name: created.name.clone(),
                    template: created.template.clone(),
                    state: Draft,
                    versions: Vec::new(),
                    current: None,
                    applied: None,
                    history: Vec::new(),
                    place: self.definitions.len(),
                };
                self.definitions.insert(id, Arc::new(definition));
            }
            Event::DefinitionDraftSaved(draft) => self.add(&draft.0)?,
            Event::DefinitionDraftDiscarded(draft) => {
                let of_it = |one: &Definition| {
                    one.current == Some(draft.version)
                        && one.applied.is_some_and(|applied| applied != draft.version)
                };
                let one = self.find(&draft.id, &[Draft, Active, Paused], of_it)?;
                one.current = one.applied;
            }
            Event::DefinitionRenamed(renamed) => {
                let one = self.find(&renamed.id, &[Draft, Active, Paused], |_| true)?;
                one.name.clone_from(&renamed.name);
            }
            Event::DefinitionApplied(applied) => {
                self.add(&applied.saved)?;
                let one = self.find(&applied.saved.id, &[Draft, Active, Paused], |_| true)?;
                one.applied = one.current;
                // What the owner has paused starts only when they resume it (08 T-FSM-365).
                if one.state != Paused {
                    one.state = Active;
                }
            }
            Event::DefinitionPaused(paused) => self.enter(&paused.id, &[Active], Paused)?,
            Event::DefinitionResumed(resumed) => self.enter(&resumed.id, &[Paused], Active)?,
            Event::DefinitionArchived(archived) => {
                self.enter(&archived.id, &[Draft, Active, Paused], Archived)?;
            }
            Event::DefinitionRestored(restored) => {
                self.enter(&restored.id, &[Archived], Draft)?;
            }
            Event::PlanActivated(plan) => {
                let last = self.plan.as_ref().map_or(0, |last| last.plan_epoch);
                if plan.plan_epoch <= last {
                    return Err(OutOfPlace::Plan(plan.plan_epoch));
                }
                self.plan = Some(plan.clone());
            }
            _ => {}
        }
        Ok(())
    }

    fn find(
        &mut self,
        id: &DefinitionId,
        states: &[DefinitionState],
        fits: impl FnOnce(&Definition) -> bool,
    ) -> Result<&mut Definition, OutOfPlace> {
        let found = self.definitions.get_mut(&id.to_string());
        let found = found.filter(|one| one.id == *id && states.contains(&one.state) && fits(one));
        let found = found.map(Arc::make_mut);
        found.ok_or_else(|| OutOfPlace::Definition(id.clone()))
    }

    fn enter(
        &mut self,
        id: &DefinitionId,
        from: &[DefinitionState],
        to: DefinitionState,
    ) -> Result<(), OutOfPlace> {
        self.find(id, from, |_| true)?.state = to;
        Ok(())
    }

    /// The new version is the current one.
    fn add(&mut self, saved: &SavedDefinition) -> Result<(), OutOfPlace> {
        let is_next = |one: &Definition| Some(saved.version) == next(one.versions.last());
        let one = self.find(&saved.id, &[Draft, Active, Paused], is_next)?;
        one.versions.push(saved.clone());
        one.current = Some(saved.version);
        Ok(())
    }
}

/// The version after this one. `None`: the numbers are used up.
pub fn next(last: Option<&SavedDefinition>) -> Option<DefinitionVersion> {
    let Some(last) = last else {
        return Some(DefinitionVersion::FIRST);
    };
    let number = last.version.get().checked_add(1)?;
    DefinitionVersion::new(number).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::event::{
        DefinitionApplied, DefinitionArchived, DefinitionAuthor, DefinitionCause,
        DefinitionCreated, DefinitionDraftDiscarded, DefinitionDraftSaved, DefinitionPaused,
        DefinitionRenamed, DefinitionRestored, DefinitionResumed,
    };

    const ID: &str = "sc_7f3k2q4m";

    fn id() -> DefinitionId {
        DefinitionId::Scanner(ID.parse().unwrap())
    }

    fn version(number: u32) -> DefinitionVersion {
        DefinitionVersion::new(number).unwrap()
    }

    fn saved(number: u32) -> SavedDefinition {
        SavedDefinition {
            id: id(),
            version: version(number),
            body: format!("body {number}"),
            catalogue_version: 1,
            cause: DefinitionCause::OwnerEdit,
            author: DefinitionAuthor::Owner,
            derived_from: None,
            targets: Vec::new(),
        }
    }

    fn created(id: DefinitionId) -> Event {
        Event::DefinitionCreated(DefinitionCreated {
            id,
            origin: DefinitionOrigin::User,
            name: "First".to_owned(),
            template: None,
        })
    }

    fn draft(number: u32) -> Event {
        Event::DefinitionDraftSaved(DefinitionDraftSaved(saved(number)))
    }

    fn applied(number: u32) -> Event {
        Event::DefinitionApplied(DefinitionApplied {
            saved: saved(number),
            config_version: 1,
            plan_epoch: 1,
        })
    }

    fn discarded(number: u32) -> Event {
        let version = version(number);
        Event::DefinitionDraftDiscarded(DefinitionDraftDiscarded { id: id(), version })
    }

    fn renamed() -> Event {
        let name = "Second".to_owned();
        Event::DefinitionRenamed(DefinitionRenamed { id: id(), name })
    }

    fn paused() -> Event {
        Event::DefinitionPaused(DefinitionPaused { id: id() })
    }

    fn resumed() -> Event {
        Event::DefinitionResumed(DefinitionResumed { id: id() })
    }

    fn archived() -> Event {
        Event::DefinitionArchived(DefinitionArchived { id: id() })
    }

    fn restored() -> Event {
        Event::DefinitionRestored(DefinitionRestored { id: id() })
    }

    fn plan(plan_epoch: u64) -> Event {
        Event::PlanActivated(PlanActivated {
            plan_epoch,
            config_version: 1,
            plan_hash: PayloadHash::of(b""),
            members: Vec::new(),
        })
    }

    fn after(events: &[Event]) -> Registry {
        let mut registry = Registry::default();
        for (at, event) in (0..).zip(events) {
            registry.learn(TsNs(at), event).unwrap();
        }
        registry
    }

    /// Its state with the numbers of the current version, of the applied one, of the one in force
    /// and of the draft that waits.
    fn stands(events: &[Event]) -> (DefinitionState, [u32; 4]) {
        let registry = after(events);
        let one = registry.get(ID).unwrap();
        let shown = [one.current(), one.applied(), one.in_force(), one.draft()];
        let number = |saved: Option<&SavedDefinition>| saved.map_or(0, |it| it.version.get());
        (one.state, shown.map(number))
    }

    #[test]
    fn each_record_leaves_the_state_and_the_versions_that_08_names() {
        let mut events = vec![created(id())];
        for (event, state, numbers) in [
            (draft(1), Draft, [1, 0, 0, 1]),
            (draft(2), Draft, [2, 0, 0, 2]),
            (renamed(), Draft, [2, 0, 0, 2]),
            (applied(3), Active, [3, 3, 3, 0]),
            (draft(4), Active, [4, 3, 3, 4]),
            (discarded(4), Active, [3, 3, 3, 0]),
            (draft(5), Active, [5, 3, 3, 5]),
            (paused(), Paused, [5, 3, 3, 5]),
            (applied(6), Paused, [6, 6, 6, 0]),
            (resumed(), Active, [6, 6, 6, 0]),
            (draft(7), Active, [7, 6, 6, 7]),
            (archived(), Archived, [7, 6, 0, 0]),
            (restored(), Draft, [7, 6, 0, 7]),
            (draft(8), Draft, [8, 6, 0, 8]),
            (discarded(8), Draft, [6, 6, 0, 6]),
            (archived(), Archived, [6, 6, 0, 0]),
            (restored(), Draft, [6, 6, 0, 6]),
            (applied(9), Active, [9, 9, 9, 0]),
        ] {
            events.push(event);
            assert_eq!(stands(&events), (state, numbers), "{:?}", events.last());
        }
        let registry = after(&events);
        let one = registry.get(ID).unwrap();
        assert_eq!(one.name, "Second");
        // No version was changed by what came after it, and none is missing.
        let all: Vec<_> = (1..=9).map(saved).collect();
        assert_eq!(one.versions(), all);
        // Record n came at n. A draft, its end and a new name are no step.
        let steps = one.history().iter().map(|step| {
            let applied = step.applied.map(DefinitionVersion::get);
            (step.at.0, format!("{:?}", step.event), applied)
        });
        let steps: Vec<_> = steps.collect();
        let of = |at, event: &str, applied| (at, format!("Definition{event}"), applied);
        assert_eq!(
            steps,
            [
                of(0, "Created", None),
                of(4, "Applied", Some(3)),
                of(8, "Paused", None),
                of(9, "Applied", Some(6)),
                of(10, "Resumed", None),
                of(12, "Archived", None),
                of(13, "Restored", None),
                of(16, "Archived", None),
                of(17, "Restored", None),
                of(18, "Applied", Some(9)),
            ]
        );
    }

    #[test]
    fn a_record_that_08_does_not_allow_is_refused_and_changes_nothing() {
        let strategy = DefinitionId::Strategy(ID.parse().unwrap());
        let of_the_strategy = Event::DefinitionPaused(DefinitionPaused {
            id: strategy.clone(),
        });
        let is_draft = vec![created(id()), draft(1)];
        let with = |more: &[Event]| [&is_draft, more].concat();
        let is_active = with(&[applied(2)]);
        let is_paused = with(&[applied(2), paused()]);
        let is_archived = with(&[applied(2), archived()]);
        for (before, events) in [
            (vec![], vec![draft(1), applied(1), archived(), renamed()]),
            (
                is_draft,
                vec![
                    // The same id again, also as the id of a strategy.
                    created(id()),
                    created(strategy),
                    // Not the next version.
                    draft(1),
                    draft(3),
                    applied(1),
                    applied(3),
                    paused(),
                    resumed(),
                    restored(),
                    discarded(1),
                ],
            ),
            (
                is_active,
                vec![resumed(), restored(), discarded(2), of_the_strategy],
            ),
            (is_paused, vec![paused(), restored()]),
            (
                is_archived,
                vec![
                    draft(3),
                    applied(3),
                    renamed(),
                    paused(),
                    resumed(),
                    archived(),
                    discarded(2),
                ],
            ),
            (vec![plan(4)], vec![plan(4), plan(3)]),
        ] {
            let before = after(&before);
            for event in events {
                let mut registry = before.clone();
                registry.learn(TsNs(99), &event).unwrap_err();
                assert_eq!(registry, before, "{event:?}");
            }
        }
        assert_eq!(after(&[plan(4), plan(6)]).plan().unwrap().plan_epoch, 6);
    }

    #[test]
    fn what_was_made_from_a_template_is_found_in_the_order_in_which_it_was_made() {
        let made = |id: &str, template: Option<&str>| {
            Event::DefinitionCreated(DefinitionCreated {
                id: DefinitionId::Scanner(id.parse().unwrap()),
                origin: DefinitionOrigin::Template,
                name: String::new(),
                template: template.map(str::to_owned),
            })
        };
        let registry = after(&[
            made("scanner_z", Some("one")),
            made("scanner_b", Some("two")),
            made("scanner_c", None),
            made("scanner_a", Some("one")),
        ]);
        let ids = |template| {
            let made = registry.made_from(template).into_iter();
            made.map(|one| one.id.to_string()).collect::<Vec<_>>()
        };
        assert_eq!(ids("one"), ["scanner_z", "scanner_a"]);
        assert_eq!(ids("two"), ["scanner_b"]);
        assert!(ids("three").is_empty());
    }
}
