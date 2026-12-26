//! What holds once the records of a command are durable: the definitions, and the plan that is made
//! from them (12 §9.5). It is made before, so that a change that the provider cannot carry is
//! refused and not stored.

use super::check::{Check, Ready, Rules};
use super::registry::{OutOfPlace, Registry};
use crate::config_authority::EffectiveConfig;
use intellect_core::definition::DefinitionVersion;
use intellect_core::enums::DefinitionState::Active;
use intellect_core::event::{DefinitionId, Event};
use intellect_core::reason::Reason;
use intellect_core::time::TsNs;
use std::sync::Arc;
use trading::signal::plan::Plan;

/// A definition that is ACTIVE and cannot run in this build. Its state stays, the plan names it as
/// paused, and it waits for the owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetAside {
    pub id: DefinitionId,
    pub version: DefinitionVersion,
    /// What could not be read.
    pub reason: Reason,
}

pub struct Next {
    /// The records, with that of the plan at the end when its members change.
    pub events: Vec<Event>,
    pub registry: Registry,
    pub plan: Arc<Plan>,
    pub set_aside: Vec<SetAside>,
}

impl Next {
    /// What follows from these records. They are tried here before they are handed over: a record
    /// that the tables refuse ends the journal. Beside the settings stands the number of the version
    /// that the record of a plan names.
    pub fn of(
        rules: &Rules,
        (config, config_version): (&EffectiveConfig, u64),
        mut registry: Registry,
        at: TsNs,
        mut events: Vec<Event>,
    ) -> Result<Self, OutOfPlace> {
        for event in &events {
            registry.learn(at, event)?;
        }
        let check = Check {
            rules,
            definitions: &registry,
            config,
            limits: None,
        };
        let (mut scanners, mut strategies) = (Vec::new(), Vec::new());
        let mut set_aside = Vec::new();
        for one in registry.all().filter(|one| one.state == Active) {
            let Some(applied) = one.in_force() else {
                continue;
            };
            match check.read(applied) {
                Ok(Ready::Scanner(scanner)) => scanners.push(scanner),
                Ok(Ready::Strategy(of_each_instrument)) => strategies.extend(of_each_instrument),
                Err(reason) => set_aside.push(SetAside {
                    id: one.id.clone(),
                    version: applied.version,
                    reason,
                }),
            }
        }
        if let Some(plan) = registry.following_plan(config_version, &set_aside) {
            let plan = Event::PlanActivated(plan);
            registry.learn(at, &plan)?;
            events.push(plan);
        }
        let plan = Plan::new(registry.plan().cloned(), scanners, strategies);
        Ok(Self {
            events,
            registry,
            plan: Arc::new(plan),
            set_aside,
        })
    }
}
