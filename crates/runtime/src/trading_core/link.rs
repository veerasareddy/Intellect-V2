//! Where the connection to the venue stands (08 §Venue connection). Only READY takes entries. Each
//! change is a record, and the core writes it.

use crate::mode_controller::ModeController;
use intellect_core::trading_types::{ConnectionChange, VenueState};
use trading::account::Account;

#[derive(Debug)]
pub(super) struct Link {
    state: VenueState,
    /// The heartbeat is late. That is no loss: nothing was missed.
    is_late: bool,
    /// The venue has lost its own link since READY, so what happened there is not known.
    has_missed: bool,
}

impl Link {
    /// The venue is told to connect (T-FSM-076).
    pub const fn connecting() -> Self {
        Self {
            state: VenueState::Connecting,
            is_late: false,
            has_missed: false,
        }
    }

    pub const fn state(&self) -> VenueState {
        self.state
    }

    pub const fn is_ready(&self) -> bool {
        matches!(self.state, VenueState::Ready)
    }

    /// The start waits for the venue no longer (04 §6) once it was compared and swept, or could not
    /// be reached.
    pub fn tells(&self, modes: &ModeController) {
        let waits_no_longer = matches!(
            self.state,
            VenueState::Ready | VenueState::Disconnected { .. } | VenueState::Down
        );
        if waits_no_longer {
            modes.start_has_finished();
        }
    }

    /// Whether everything there was compared since it was missed.
    pub const fn is_compared(&self) -> bool {
        match self.state {
            VenueState::ProtectionSweep | VenueState::Ready => true,
            VenueState::Degraded => !self.has_missed,
            _ => false,
        }
    }

    /// Whether a planned stop can go by what is known of the venue (08 §Platform mode).
    pub const fn is_known_at_stop(&self) -> bool {
        matches!(self.state, VenueState::Degraded | VenueState::Ready)
    }

    /// Whether a command reaches the venue at all.
    pub const fn is_connected(&self) -> bool {
        !matches!(
            self.state,
            VenueState::Disconnected { .. } | VenueState::Connecting | VenueState::Down
        )
    }

    /// Goes on with the sentence "{venue} is not ready: ".
    pub const fn in_words(&self) -> &'static str {
        match self.state {
            VenueState::Disconnected {
                sign_in_refused: true,
            } => "it has refused the sign-in",
            VenueState::Disconnected { .. } | VenueState::Connecting | VenueState::Down => {
                "it is not connected"
            }
            VenueState::Authenticated | VenueState::Syncing => {
                "it has not said yet what you hold and which orders rest there"
            }
            VenueState::ProtectionSweep => "what you hold there is not protected yet",
            VenueState::Degraded | VenueState::Ready => "its connection is disturbed",
        }
    }

    /// Takes over what the adapter sees. Gives the states that it went through.
    pub fn hears(&mut self, change: &ConnectionChange) -> Vec<VenueState> {
        let before = self.state;
        match change {
            ConnectionChange::SignedIn => {
                *self = Self {
                    state: VenueState::Syncing,
                    ..Self::connecting()
                };
                return vec![VenueState::Authenticated, VenueState::Syncing];
            }
            ConnectionChange::SignInFailed(_) => {
                self.state = VenueState::Disconnected {
                    sign_in_refused: true,
                };
            }
            ConnectionChange::Lost => self.state = VenueState::Down,
            ConnectionChange::HeartbeatLate => self.is_late = true,
            ConnectionChange::HeartbeatRestored => self.is_late = false,
            ConnectionChange::LinkLost => self.has_missed = true,
            // It counts when the answers are here.
            ConnectionChange::LinkRestored => {}
        }
        if self.is_ready() && (self.is_late || self.has_missed) {
            self.state = VenueState::Degraded;
        }
        if self.state == before {
            return Vec::new();
        }
        vec![self.state]
    }

    /// Goes on as far as its accounts are. Gives the states that it went through.
    pub fn follows(&mut self, accounts: &[&Account]) -> Vec<VenueState> {
        let mut through = Vec::new();
        while let Some(next) = self.next(accounts) {
            self.state = next;
            through.push(next);
        }
        through
    }

    fn next(&mut self, accounts: &[&Account]) -> Option<VenueState> {
        let all = |is_so: fn(&Account) -> bool| accounts.iter().all(|it| is_so(it));
        match self.state {
            VenueState::Syncing if all(Account::is_synced) => Some(VenueState::ProtectionSweep),
            VenueState::ProtectionSweep if all(Account::is_synced) && all(Account::is_swept) => {
                self.has_missed = false;
                Some(VenueState::Ready)
            }
            VenueState::Ready if self.is_late => Some(VenueState::Degraded),
            VenueState::Degraded if !self.is_late => {
                self.has_missed &= !all(Account::is_synced);
                (!self.has_missed).then_some(VenueState::Ready)
            }
            _ => None,
        }
    }
}
