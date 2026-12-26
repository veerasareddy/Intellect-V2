//! The operations of the settings that need more than the core thread (19 §4).
//!
//! The owner's password is asked for by the thread of the caller, and only when the check of the
//! change says so. The core checks the change again when it comes.

use super::{BUILD, COMMIT, Core, Engine, EngineError, version};
use crate::config_authority::{self, Answer, ConfigAuthority, Password, See, SeenVenue};
use crate::definitions::Back;
use crate::mode_controller::Action;
use api::envelope::CommandEnvelope;
use api::ops::config::{ConfigApply, ConfigOutcome};
use api::read::config::ConfigReadError;
use api::types::studio::{ConfigBundle, ConfigRollback, ConfigValidate, ConfigVersions};
use intellect_core::id::{CommandId, IdempotencyKey};
use std::sync::Arc;
use trading::signal::plan::Capacity;

/// This engine has no account yet, so it sees no venue, and what it cannot see is not flat.
fn seen_venues() -> Vec<SeenVenue> {
    Vec::new()
}

impl Engine {
    pub(super) fn of_authority<A: Send + 'static>(
        &self,
        work: impl FnOnce(&mut ConfigAuthority) -> A + Send + 'static,
    ) -> Result<A, EngineError> {
        self.core.ask(|core| core.of_authority(work))
    }

    pub(super) fn apply(
        &self,
        mut command: CommandEnvelope<ConfigApply>,
    ) -> Result<Arc<Answer>, EngineError> {
        let reauth = command.body.reauth.take();
        let (key, hash) = (command.idempotency_key, command.body.draft_hash.clone());
        let is_asked = || {
            let hash = hash.clone();
            self.core.ask(move |core| {
                let back = core.with_draft(&hash);
                core.asks_password(|authority| authority.apply_asks_password(&key, &hash, &back))
            })
        };
        let apply = |password| self.core.ask(|core| core.apply(command, password));
        self.owner
            .confirmed("config.apply", reauth, is_asked, apply)
    }

    pub(super) fn rollback(
        &self,
        mut command: CommandEnvelope<ConfigRollback>,
    ) -> Result<Arc<Answer>, EngineError> {
        let reauth = command.body.reauth.take();
        let (id, key) = (command.command_id, command.idempotency_key);
        let command = Arc::new(command);
        let is_asked = || {
            let asked = Arc::clone(&command);
            self.core.ask(move |core| {
                let (body, back) = (&asked.body, core.with_version(asked.body.version));
                core.asks_password(|authority| authority.rollback_asks_password(&key, body, &back))
            })
        };
        let roll_back = |password: Password| {
            let command = Arc::clone(&command);
            self.core.ask(move |core| {
                let back = core.with_version(command.body.version);
                core.change(id, key, &back, |authority, see| {
                    authority.rollback(&command, &back, password, see)
                })
            })
        };
        self.owner
            .confirmed("config.rollback", reauth, is_asked, roll_back)
    }

    pub(super) fn versions(&self) -> Result<ConfigVersions, EngineError> {
        let records = self.core.ask(|core| core.reader.config_records())?;
        let records = records.map_err(|error| {
            tracing::error!("{error}");
            EngineError::NotRead(ConfigReadError::NotRead(error))
        })?;
        Ok(config_authority::versions(records, &self.registry))
    }

    pub(super) fn export(&self) -> Result<ConfigBundle, EngineError> {
        let build = version(BUILD, COMMIT).build_version;
        self.core.ask(move |core| {
            let carried = core.studio.definitions.carried();
            core.authority.export(carried, &build)
        })
    }

    pub(super) fn validate(
        &self,
        command: CommandEnvelope<ConfigValidate>,
    ) -> Result<Arc<Answer>, EngineError> {
        self.core.ask(|core| {
            let back = match &command.body {
                ConfigValidate::Draft(asked) => core.with_draft(&asked.draft_hash),
                ConfigValidate::Rollback(asked) => core.with_version(asked.rollback_to),
            };
            core.of_authority(|authority| authority.validate(command, &back, &mut seen_venues))
        })
    }
}

impl Core {
    /// What an apply of this draft brings back of the scanners and strategies. This engine has no
    /// provider with a limit yet, and holds no position.
    fn with_draft(&mut self, draft_hash: &str) -> Back {
        let carried = self.authority.carried(draft_hash);
        let next = self.authority.next_number();
        let definitions = &mut self.studio.definitions;
        definitions.of_bundle(carried, next, Capacity::NoLimit, &[])
    }

    /// The same of a rollback to this version.
    fn with_version(&mut self, version: u64) -> Back {
        let next = self.authority.next_number();
        let definitions = &mut self.studio.definitions;
        definitions.of_version(version, next, Capacity::NoLimit, &[])
    }

    /// A change that the safety state refuses costs no try of the password.
    fn asks_password(&mut self, asks: impl FnOnce(&mut ConfigAuthority) -> bool) -> bool {
        self.modes.permits(Action::ConfigApply).is_ok() && self.of_authority(asks)
    }

    pub(super) fn apply(
        &mut self,
        command: CommandEnvelope<ConfigApply>,
        password: Password,
    ) -> Arc<Answer> {
        let (id, key) = (command.command_id, command.idempotency_key);
        let back = self.with_draft(&command.body.draft_hash);
        self.change(id, key, &back, |authority, see| {
            authority.apply(command, &back, password, see)
        })
    }

    /// Every new version of a running engine comes from here: that of an apply, also of an imported
    /// draft, and that of a rollback. The outcome is published once the authority has returned it,
    /// so an applied version is durable, and what came back with it.
    fn change(
        &mut self,
        id: CommandId,
        key: IdempotencyKey,
        back: &Back,
        make: impl FnOnce(&mut ConfigAuthority, See<'_>) -> (Arc<Answer>, Option<ConfigOutcome>),
    ) -> Arc<Answer> {
        if let Err(why) = self.modes.permits(Action::ConfigApply) {
            return self.of_authority(|authority| authority.refuse(id, key, why));
        }
        let made = self.of_authority(|authority| make(authority, &mut seen_venues));
        let (answer, outcome) = made;
        let applied = match &outcome {
            Some(ConfigOutcome::Applied { applied_ts_ns, .. }) => Some(*applied_ts_ns),
            _ => None,
        };
        if let Some(outcome) = outcome {
            self.publish(outcome);
        }
        if let Some(at) = applied
            && let Err(refused) = self.studio(|own| own.came_back(at, &back.events))
        {
            // The settings are applied and stay so. The definitions take no command from now on.
            let code = refused.code;
            tracing::error!("the scanners and strategies do not follow the settings: {code}");
        }
        answer
    }
}
