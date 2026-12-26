//! What the journal keeps about the scanners, the strategies and the plan that runs them (10 §3b,
//! 12 §9). The command that caused a record is in its header.

use crate::definition::{DefinitionVersion, ScannerId, StrategyId};
use crate::enums::closed_enum;
use crate::id::PayloadHash;
use crate::reason::Reason;
use crate::scope::InstrumentId;
use serde::{Deserialize, Serialize};
use std::fmt;

/// A scanner or a strategy. No id is ever both.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DefinitionId {
    Scanner(ScannerId),
    Strategy(StrategyId),
}

impl fmt::Display for DefinitionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scanner(id) => id.fmt(f),
            Self::Strategy(id) => id.fmt(f),
        }
    }
}

closed_enum! {
    DefinitionOrigin { User = "USER", Template = "TEMPLATE", Import = "IMPORT" }
}

closed_enum! {
    /// Why a version exists (12 §9.1).
    DefinitionCause {
        OwnerEdit = "OWNER_EDIT",
        Rollback = "ROLLBACK",
        Restore = "RESTORE",
        Import = "IMPORT",
        Template = "TEMPLATE",
    }
}

closed_enum! {
    /// Who made a version. A command can make the engine write one.
    DefinitionAuthor { Owner = "OWNER", Engine = "ENGINE" }
}

/// What a version points at. An archive asks who points at a scanner (REQ-STU-008).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DefinitionTarget {
    Scanner(ScannerId),
    AlertRoute(String),
    Instrument(InstrumentId),
}

/// One version of a scanner or a strategy, whole. It is never changed: a draft that is applied
/// becomes a version of its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedDefinition {
    pub id: DefinitionId,
    pub version: DefinitionVersion,
    /// The body in JSON, exactly the text that its hash is made of.
    pub body: String,
    /// The version of the rule catalogue that the body was checked with.
    pub catalogue_version: u32,
    pub cause: DefinitionCause,
    pub author: DefinitionAuthor,
    /// The version that this one was made from.
    pub derived_from: Option<DefinitionVersion>,
    pub targets: Vec<DefinitionTarget>,
}

impl SavedDefinition {
    /// The hash is not stored beside the body, so the two cannot disagree.
    pub fn body_hash(&self) -> PayloadHash {
        PayloadHash::of(self.body.as_bytes())
    }
}

/// A new scanner or strategy, a DRAFT. The record of its first version follows in the same commit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinitionCreated {
    pub id: DefinitionId,
    pub origin: DefinitionOrigin,
    pub name: String,
    /// The template that it was made from. The Studio names the last one that was made from each.
    pub template: Option<String>,
}

/// A draft was saved: the first one, or one beside a version that is applied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinitionDraftSaved(pub SavedDefinition);

/// The draft beside an applied version is given up, and that version is the current one again. The
/// draft keeps its number, so the next one gets a new number.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinitionDraftDiscarded {
    pub id: DefinitionId,
    /// The version of the draft.
    pub version: DefinitionVersion,
}

/// Only the name that is shown changes, and no version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinitionRenamed {
    pub id: DefinitionId,
    pub name: String,
}

/// A version is in force from here on. The record of the plan that runs it follows in the same
/// commit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinitionApplied {
    pub saved: SavedDefinition,
    /// The number of the configuration version in force.
    pub config_version: u64,
    pub plan_epoch: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinitionPaused {
    pub id: DefinitionId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinitionResumed {
    pub id: DefinitionId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinitionArchived {
    pub id: DefinitionId,
}

/// An archived one is a DRAFT again. The record of its new version follows in the same commit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinitionRestored {
    pub id: DefinitionId,
}

closed_enum! {
    /// The commands that ask for another state of a definition, or for another version in force.
    LifecycleCommand {
        Apply = "APPLY",
        Pause = "PAUSE",
        Resume = "RESUME",
        Archive = "ARCHIVE",
        Restore = "RESTORE",
        /// No command of the owner: the engine had to activate a plan by itself, and the
        /// definition could not run in it.
        Engine = "ENGINE",
    }
}

/// The command changed nothing, and this says why (08 T-FSM-206, T-FSM-208, T-FSM-231).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinitionRefused {
    pub id: DefinitionId,
    pub command: LifecycleCommand,
    pub reason: Reason,
}

/// The evaluation plan in force from here on: the point at which a Studio command takes effect
/// (12 §9.5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanActivated {
    pub plan_epoch: u64,
    /// The number of the configuration version in force.
    pub config_version: u64,
    pub plan_hash: PayloadHash,
    pub members: Vec<PlanMember>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanMember {
    pub id: DefinitionId,
    pub version: DefinitionVersion,
    pub paused: bool,
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::event::Event;
    use crate::event::samples::reason;

    fn scanner() -> DefinitionId {
        DefinitionId::Scanner("spx_oss_call_2m".parse().unwrap())
    }

    fn strategy() -> DefinitionId {
        DefinitionId::Strategy("st_m2x9d1ab".parse().unwrap())
    }

    fn version(number: u32) -> DefinitionVersion {
        DefinitionVersion::new(number).unwrap()
    }

    pub fn samples() -> Vec<(Event, &'static str)> {
        let draft = SavedDefinition {
            id: strategy(),
            version: version(3),
            body: r#"{"vog":{}}"#.to_owned(),
            catalogue_version: 7,
            cause: DefinitionCause::Restore,
            author: DefinitionAuthor::Engine,
            derived_from: Some(version(2)),
            targets: vec![
                DefinitionTarget::Scanner("spx_oss_call_2m".parse().unwrap()),
                DefinitionTarget::AlertRoute("trade.signal".to_owned()),
                DefinitionTarget::Instrument(InstrumentId::Spx),
            ],
        };
        let applied = DefinitionApplied {
            saved: SavedDefinition {
                id: scanner(),
                version: version(1),
                cause: DefinitionCause::OwnerEdit,
                author: DefinitionAuthor::Owner,
                derived_from: None,
                targets: vec![],
                ..draft.clone()
            },
            config_version: 88,
            plan_epoch: 5,
        };
        let created = DefinitionCreated {
            id: strategy(),
            origin: DefinitionOrigin::Template,
            name: "Calls".to_owned(),
            template: Some("spx_oss_2m".to_owned()),
        };
        let renamed = DefinitionRenamed {
            id: scanner(),
            name: "Puts".to_owned(),
        };
        let member = |id, number, paused| PlanMember {
            id,
            version: version(number),
            paused,
        };
        let plan = PlanActivated {
            plan_epoch: 6,
            config_version: 88,
            plan_hash: PayloadHash::from_bytes([0xab; 32]),
            members: vec![member(scanner(), 1, false), member(strategy(), 3, true)],
        };
        vec![
            (
                Event::DefinitionCreated(created),
                "010b73745f6d32783964316162010543616c6c73010a7370785f6f73735f326d",
            ),
            (
                Event::DefinitionDraftSaved(DefinitionDraftSaved(draft)),
                "010b73745f6d32783964316162030a7b22766f67223a7b7d7d070201010203000f7370785f6f7373\
                 5f63616c6c5f326d010c74726164652e7369676e616c0200",
            ),
            (
                Event::DefinitionRenamed(renamed),
                "000f7370785f6f73735f63616c6c5f326d0450757473",
            ),
            (
                Event::DefinitionApplied(applied),
                "000f7370785f6f73735f63616c6c5f326d010a7b22766f67223a7b7d7d07000000005805",
            ),
            (
                Event::DefinitionPaused(DefinitionPaused { id: strategy() }),
                "010b73745f6d32783964316162",
            ),
            (
                Event::DefinitionResumed(DefinitionResumed { id: strategy() }),
                "010b73745f6d32783964316162",
            ),
            (
                Event::DefinitionArchived(DefinitionArchived { id: scanner() }),
                "000f7370785f6f73735f63616c6c5f326d",
            ),
            (
                Event::DefinitionRestored(DefinitionRestored { id: scanner() }),
                "000f7370785f6f73735f63616c6c5f326d",
            ),
            (
                Event::PlanActivated(plan),
                "0658abababababababababababababababababababababababababababababababab02000f737078\
                 5f6f73735f63616c6c5f326d0100010b73745f6d327839643161620301",
            ),
            (
                Event::DefinitionDraftDiscarded(DefinitionDraftDiscarded {
                    id: strategy(),
                    version: version(4),
                }),
                "010b73745f6d3278396431616204",
            ),
            (
                Event::DefinitionRefused(DefinitionRefused {
                    id: scanner(),
                    command: LifecycleCommand::Archive,
                    reason: reason(),
                }),
                "000f7370785f6f73735f63616c6c5f326d031648414c5445445f524553554d455f5245515549524544\
                 010b68616c745f726561736f6e001264617461626173655f696e74656772697479",
            ),
        ]
    }

    /// Each is stored by its position, which is permanent, and two are the closed lists of tables.
    #[test]
    fn an_origin_and_a_cause_are_the_lists_of_10_in_their_order() {
        let spec = include_str!("../../../../docs/spec/data/10-storage.md");
        let texts = |column: &str| {
            let (_, list) = spec.split_once(&format!("CHECK ({column} IN (")).unwrap();
            let (list, _) = list.split_once("))").unwrap();
            let list = list.split(',').map(|text| text.trim_matches('\''));
            list.map(str::to_owned).collect::<Vec<_>>()
        };
        for (position, text) in texts("origin").iter().enumerate() {
            let origin: DefinitionOrigin = text.parse().unwrap();
            assert_eq!((origin as usize, &origin.to_string()), (position, text));
        }
        assert_eq!(texts("origin").len(), 3);
        for (position, text) in texts("cause").iter().enumerate() {
            let cause: DefinitionCause = text.parse().unwrap();
            assert_eq!((cause as usize, &cause.to_string()), (position, text));
        }
        assert_eq!(texts("cause").len(), 5);
        let authors = [DefinitionAuthor::Owner, DefinitionAuthor::Engine];
        assert_eq!(postcard::to_allocvec(&authors).unwrap(), [0, 1]);
    }

    #[test]
    fn a_body_has_the_hash_of_its_text() {
        let saved = SavedDefinition {
            id: scanner(),
            version: DefinitionVersion::FIRST,
            body: "abc".to_owned(),
            catalogue_version: 1,
            cause: DefinitionCause::Template,
            author: DefinitionAuthor::Engine,
            derived_from: None,
            targets: vec![],
        };
        assert_eq!(saved.body_hash(), PayloadHash::of(b"abc"));
    }
}
