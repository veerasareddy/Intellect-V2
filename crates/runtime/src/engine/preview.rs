//! `studio.preview`. The thread of the caller replays the draft, so the core and every other call
//! go on meanwhile. The core gives the draft before, and takes its hash after.

use super::{Engine, EngineError, locked};
use crate::player::{SESSIONS, Session};
use crate::preview::{self, NoResult, PreviewError};
use api::envelope::{CommandEnvelope, Refusal};
use api::types::studio::{DefinitionRequest, StudioPreviewed};
use intellect_core::id::IdempotencyKey;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

type Answer = Result<Arc<StudioPreviewed>, Refusal>;

/// What the engine keeps for its previews.
pub(super) struct Previews {
    /// The directory of this install, which gives the temporary folders their name.
    data: PathBuf,
    pub(super) sessions: Vec<Session>,
    /// The first answer to every key since the start (REQ-A-017). Who holds it replays: two
    /// previews at once would only take twice as long.
    answers: Mutex<HashMap<IdempotencyKey, Answer>>,
}

impl Previews {
    pub(super) fn of(data: PathBuf) -> Self {
        Self {
            data,
            sessions: SESSIONS.into(),
            answers: Mutex::default(),
        }
    }
}

impl Engine {
    pub(super) fn preview(
        &self,
        command: CommandEnvelope<DefinitionRequest>,
    ) -> Result<Arc<StudioPreviewed>, EngineError> {
        let mut answers = locked(&self.previews.answers);
        if let Some(answer) = answers.get(&command.idempotency_key) {
            return Ok(answer.clone()?);
        }
        let id = command.body.id.clone();
        let key = command.idempotency_key;
        let answer = match self.replay(command) {
            Ok(result) => Ok(Arc::new(result)),
            Err(EngineError::Refused(refusal)) => Err(refusal),
            // That is no answer, so the key can still get one.
            Err(error) => {
                tracing::error!("the preview of {id} failed: {error}");
                return Err(error);
            }
        };
        // The audit entry (REQ-STU-006). A preview leaves nothing else.
        match &answer {
            Ok(result) => tracing::info!(
                "previewed {id}, draft {}, over {} session(s), {} of them synthetic",
                result.draft_hash,
                result.sessions,
                result.synthetic_sessions
            ),
            Err(refusal) => tracing::info!("the preview of {id} was refused: {refusal}"),
        }
        answers.insert(key, answer.clone());
        Ok(answer?)
    }

    fn replay(
        &self,
        command: CommandEnvelope<DefinitionRequest>,
    ) -> Result<StudioPreviewed, EngineError> {
        let id = command.body.id;
        let draft = self
            .core
            .ask(move |core| core.studio.definitions.to_preview(&id))??;
        let Previews { data, sessions, .. } = &self.previews;
        let result = preview::run(&draft, sessions, data, &self.registry, command.command_id);
        let result = result.map_err(|error| match error {
            NoResult::Refused(reason) => reason.into(),
            error => EngineError::NotReplayed(PreviewError(error)),
        })?;
        self.core.ask(move |core| {
            core.studio.definitions.was_previewed(draft);
        })?;
        Ok(result)
    }
}
