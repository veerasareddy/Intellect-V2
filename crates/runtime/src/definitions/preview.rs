//! What a preview replays: the draft, alone or with the scanners that it listens to (12 §9.5).
//! It is taken in one step, so no later change of a definition or a setting gets into a preview.

use super::check::{Check, Ready};
use super::{Definition, Definitions};
use crate::config_authority::InForce;
use intellect_core::enums::DefinitionState::Paused;
use intellect_core::event::{DefinitionId, PlanActivated, PlanMember, SavedDefinition};
use intellect_core::id::PayloadHash;
use intellect_core::reason::Reason;
use std::collections::BTreeSet;
use std::sync::Arc;
use trading::signal::plan::Plan;

pub(crate) struct ToPreview {
    pub(crate) id: DefinitionId,
    /// As it stood. While this is held, a change of it makes another one.
    of: Arc<Definition>,
    /// Of the body that is replayed.
    pub(crate) hash: PayloadHash,
    /// It holds nothing else of what runs.
    pub(crate) plan: Arc<Plan>,
    pub(crate) in_force: InForce,
    pub(crate) notes: Vec<String>,
}

impl Definitions {
    /// The draft, or the applied version when there is none. A draft that could not be applied is
    /// refused as an apply of it would be.
    pub(crate) fn to_preview(&self, id: &str) -> Result<ToPreview, Reason> {
        if let Some(fault) = &self.halt {
            return Err(fault.reason());
        }
        let one = self.changeable(id)?;
        let (saved, ready) = match (one.draft(), one.in_force()) {
            (Some(draft), _) => (draft, self.judge(&self.registry, &one, draft)?),
            (None, Some(applied)) => (applied, self.as_it_runs(applied)?),
            (None, None) => return Err(super::unknown("draft", id)),
        };
        let (mut members, mut notes) = (vec![member(saved)], Vec::new());
        let (scanners, strategies) = match ready {
            Ready::Scanner(scanner) => (vec![scanner], Vec::new()),
            Ready::Strategy(strategies) => {
                let named = strategies.iter().flat_map(|own| &own.scanners);
                let named: BTreeSet<_> = named.map(ToString::to_string).collect();
                let mut scanners = Vec::new();
                for scanner in named {
                    let heard = self.find(&scanner)?;
                    let Some(applied) = heard.in_force() else {
                        continue;
                    };
                    if let Ready::Scanner(scanner) = self.as_it_runs(applied)? {
                        scanners.push(scanner);
                        members.push(member(applied));
                        notes.extend(is_paused(&heard));
                    }
                }
                (scanners, strategies)
            }
        };
        let hash = saved.body_hash();
        let of_it = PlanActivated {
            plan_epoch: self.registry.next_epoch(),
            config_version: self.in_force.now().version().number,
            plan_hash: hash,
            members,
        };
        Ok(ToPreview {
            id: one.id.clone(),
            of: one,
            hash,
            plan: Arc::new(Plan::new(Some(of_it), scanners, strategies)),
            in_force: self.in_force.as_they_are(),
            notes,
        })
    }

    /// From here on exactly this body can be applied. Another draft needs a preview of its own, and so
    /// does one that was changed or restored while the replay ran, also when its body is the same.
    pub(crate) fn was_previewed(&mut self, draft: ToPreview) {
        let now = self.registry.get(&draft.id.to_string());
        if now.is_some_and(|now| Arc::ptr_eq(now, &draft.of)) {
            self.previewed.insert(draft.id, draft.hash);
        }
    }

    /// A condition that this build does not know gives no result here either.
    fn as_it_runs(&self, applied: &SavedDefinition) -> Result<Ready, Reason> {
        let check = Check {
            rules: &self.rules,
            definitions: &self.registry,
            config: &self.in_force.now(),
            limits: None,
        };
        check.read(applied)
    }
}

fn member(saved: &SavedDefinition) -> PlanMember {
    PlanMember {
        id: saved.id.clone(),
        version: saved.version,
        paused: false,
    }
}

fn is_paused(scanner: &Definition) -> Option<String> {
    let note = format!(
        "The scanner \"{}\" is paused. The preview shows what it would have found, but it finds \
         nothing before you resume it.",
        scanner.name
    );
    (scanner.state == Paused).then_some(note)
}
