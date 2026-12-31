//! What the core keeps of the owner, and the owner part of `system.status` (19 §4).
use super::{Core, Engine, EngineError};
use crate::config_authority::Fault;
use api::envelope::{Accepted, CommandEnvelope};
use api::ops::session::OwnerFinishSetup;
use api::ops::system::{OwnerState, OwnerStatus};
use intellect_core::event::OwnerProfileChanged;
use intellect_core::id::{CommandId, IdempotencyKey, InstallId};
impl Engine {
    /// `owner.finish_setup`. Once it is accepted, the set-up list is not due for the rest of this
    /// start (ADR-0063).
    pub(super) fn finish_setup(
        &self,
        command: CommandEnvelope<OwnerFinishSetup>,
    ) -> Result<Accepted, EngineError> {
        let accepted = self.modes.finish_setup(command)?;
        self.core.ask(|core| core.owner.setup_due = false)?;
        Ok(accepted)
    }
}
impl Core {
    /// The owner is there once their record is durable. Their session is open then.
    pub(crate) fn create_owner(
        &mut self,
        command_id: CommandId,
        key: IdempotencyKey,
        install_id: InstallId,
    ) -> Result<(), Fault> {
        let created = OwnerProfileChanged::Created { install_id };
        self.record_owner(command_id, key, created)?;
        self.owner = OwnerStatus {
            state: OwnerState::Present,
            earlier_install: false,
            ..self.owner
        };
        self.open_session();
        Ok(())
    }
    /// The set-up list is due while the owner is there, no session is played, none was left in this
    /// start and `owner_profile` says that it comes back (25 §2, ADR-0063). When that cannot be read,
    /// the Dashboard comes after the sign-in.
    pub(super) fn owner_status(&self, is_played: bool) -> OwnerStatus {
        let is_due = self.owner.state == OwnerState::Present && !is_played && self.owner.setup_due;
        let comes_back = || {
            let shown = self.reader.setup_list_shown().map_err(Fault::NotRead);
            shown.inspect_err(|fault| self.modes.report(fault))
        };
        OwnerStatus {
            setup_due: is_due && comes_back().unwrap_or(false),
            ..self.owner
        }
    }
}
