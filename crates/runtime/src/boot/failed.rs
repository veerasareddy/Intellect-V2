//! A start that failed before it knew any position (04 §6, 08 T-FSM-093, T-FSM-309). The app stays
//! open: the owner signs in, reads what is wrong and that nothing is protected, and ends the halt.
//! Nothing of their data is shown, because nothing of it is known.
//!
//! Such an engine stands on empty records in a folder of its own, as a played session does. The
//! owner's data stays locked and as it is. Their Resume is a Restart that leaves word: the next
//! process runs every step from the first, and it journals the Resume when the data is sound.

use crate::engine::StartError;
use crate::market_loop::day::{self, Scratch};
use crate::mode_controller::{ModeController, halted_by};
use api::ops::transport::Topic;
use intellect_core::event::{Event, ModeChanged, Record, Stream};
use intellect_core::id::{CommandId, EventId, IdSource, IdempotencyKey, InstallId, RandomIds};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::time::Clock;
use intellect_core::trading_types::HaltCause;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::Duration;
use storage::boot::update::UpdateError;
use storage::emergency::{Admitted, EmergencyWriter, Ground, Told};
use storage::instance::InstanceLock;
use storage::paths::DataDir;
use storage::read::Reader;

/// How long the start waits for the latch to be stored. The disk can be what is wrong.
const LATCH: Duration = Duration::from_secs(5);

/// What is served without the owner's data.
const SERVED: [&str; 12] = [
    "system.version",
    "system.status",
    "system.restart",
    "system.shutdown",
    "system.answer_stop",
    "session.login",
    "session.logout",
    "mode.get",
    "safety.state",
    "safety.resume",
    "alerts.inbox",
    "alerts.ack",
];

/// What an engine has instead of its records.
pub(crate) struct Failed {
    pub(crate) cause: HaltCause,
    /// In words, for the alert.
    pub(crate) fault: String,
    pub(crate) install_id: InstallId,
}

/// Where the records of such an engine are, and the lock on the owner's data.
pub(crate) struct Place {
    pub(crate) folder: Arc<Scratch>,
    pub(crate) dir: DataDir,
    pub(crate) lock: InstanceLock,
}

impl Failed {
    /// `None`: this fault is one of the cases in which no engine starts (25 §7). One of them is that
    /// not even the owner can be read, because then nobody can sign in. `last_before` is the newest
    /// record from before this start, `None` when it did not come as far as to read it.
    pub(crate) fn of(
        error: &StartError,
        dir: &DataDir,
        last_before: Option<EventId>,
        clock: &dyn Clock,
    ) -> Option<(Self, Place)> {
        let cause = cause_of(error)?;
        let install_id = Reader::open(dir).ok()?.owner().ok()??;
        // The start that has failed has let go of it.
        let lock = InstanceLock::take(dir).ok()?;
        let folder = Arc::new(Scratch::new(dir.path()).ok()?);
        let own = DataDir::open(Some(folder.path())).ok()?;
        tracing::error!("the start did not finish, and the platform is halted: {error}");
        latch(dir, cause, last_before, clock);
        let failed = Self {
            cause,
            fault: error.to_string(),
            install_id,
        };
        let dir = own;
        Some((failed, Place { folder, dir, lock }))
    }

    pub(crate) fn serves(&self, operation: &str) -> Result<(), Reason> {
        match SERVED.contains(&operation) {
            true => Ok(()),
            false => Err(halted_by(self.cause)),
        }
    }

    pub(crate) fn shows(&self, topic: &Topic) -> Result<(), Reason> {
        match topic {
            Topic::System | Topic::Mode | Topic::Safety | Topic::Alerts => Ok(()),
            _ => Err(halted_by(self.cause)),
        }
    }
}

/// Leaves word of the owner's Resume for the next process on this data.
pub(crate) fn leaves_word(
    data: &Path,
    modes: &ModeController,
    (command, key): (CommandId, IdempotencyKey),
) -> Result<(), Reason> {
    day::ask_to_resume(data, command, key).map_err(|error| {
        tracing::error!("the word of the Resume cannot be left: {error}");
        let causes = modes.halt_causes();
        let conditions = causes.iter().map(ToString::to_string).collect();
        let conditions = EvidenceValue::Texts(conditions);
        Reason::new(
            ReasonCode::HaltConditionUnhealthy,
            [("conditions", conditions)],
        )
    })
}

fn cause_of(error: &StartError) -> Option<HaltCause> {
    match error {
        StartError::AlreadyRunning
        | StartError::Update(_)
        | StartError::Records(UpdateError::Missing { .. })
        // These are of the app or of the system, and every other engine would meet them too.
        | StartError::Registry(_)
        | StartError::Thread(_) => None,
        StartError::Build(_) | StartError::Journal(_) => Some(HaltCause::JournalAppendFailures),
        StartError::Integrity(_)
        | StartError::Records(_)
        | StartError::Owner(_)
        | StartError::Config(_)
        | StartError::Modes(_)
        | StartError::Definitions(_)
        | StartError::Boot(_)
        | StartError::Alerts(_)
        | StartError::Inbox(_) => Some(HaltCause::DatabaseIntegrity),
    }
}

/// Tells the latch of a start from that of a run.
fn key_of_a_latch(event_id: EventId) -> IdempotencyKey {
    let key = [b"START FAILED ".as_slice(), event_id.as_bytes()].concat();
    IdempotencyKey::of(&key)
}

pub(super) fn is_latch_of_a_start(record: &Record) -> bool {
    record.idempotency_key == key_of_a_latch(record.event_id)
}

/// Only the owner ends this halt, also when the next start finds the data sound (16 §7). The
/// database may not take the latch, so the emergency log does. A log that is itself the fault stays
/// as it is, and stops every start until somebody has looked at it. The latch names the last record
/// from before its start, so the next one tells what this start has written from what a run has.
fn latch(dir: &DataDir, cause: HaltCause, last_before: Option<EventId>, clock: &dyn Clock) {
    let ts_ns = clock.ts_ns();
    let Ok(event_id) = EventId::draw(&mut RandomIds as &mut dyn IdSource, ts_ns) else {
        return;
    };
    let record = Record {
        event_id,
        stream: Stream::System,
        ts_ns,
        mono_ns: clock.mono_ns(),
        causation_id: last_before.map(Into::into),
        correlation_id: None,
        idempotency_key: key_of_a_latch(event_id),
        event: Event::ModeChanged(ModeChanged::Halted(cause)),
    };
    let (tell, told) = channel();
    let writer = EmergencyWriter::start(dir, move |said| drop(tell.send(said)));
    let appended = Admitted::new(record, Ground::Latches).ok().zip(writer.ok());
    let appended = appended.and_then(|(record, writer)| {
        writer.append(vec![record]).ok()?;
        while let Ok(said) = told.recv_timeout(LATCH) {
            if let Told::Appended(_, stored) = said {
                return stored.ok();
            }
        }
        None
    });
    if appended.is_none() {
        tracing::error!("the halt is not stored, so the next start does not know of it");
    }
}
