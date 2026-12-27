//! Where the alerts are written, and how a page sees one.

use super::Entry;
use crate::config_authority;
use api::types::identity::Id;
use api::types::system::{Alert, AlertScope as ShownScope, PlanScope};
use api::types::text::{Masked, Text, Word};
use intellect_core::scope::InstrumentId;
use intellect_core::trading_types::AlertScope;
use market::registry::Registry;
use std::fmt::Display;
use std::fs;
use std::sync::Arc;
use storage::boot::update;
use storage::instance::InstanceLock;
use storage::journal::{CHECKPOINT_THRESHOLD, JournalWriter};
use storage::paths::DataDir;
use storage::read::Reader;

pub(crate) struct Inbox {
    pub(super) journal: Arc<JournalWriter>,
    pub(super) reader: Reader,
    /// Every record up to here has its alerts, or needs none.
    pub(super) from: u64,
    /// The last record of the run before, 0 for a new journal.
    pub(super) found: u64,
}

impl Inbox {
    /// That of the owner, in their own journal.
    pub(crate) fn of_owner(
        dir: &DataDir,
        journal: &Arc<JournalWriter>,
        found: u64,
    ) -> Result<Self, String> {
        let reader = Reader::open(dir).map_err(in_words)?;
        // Without any alert it reads from the first record on.
        let from = reader.last_alerted().map_err(in_words)?.unwrap_or(0);
        let journal = Arc::clone(journal);
        Ok(Self {
            journal,
            reader,
            from,
            found,
        })
    }

    /// That of a run, new and empty, in its folder. What stands in the journal by now was copied
    /// from the owner.
    pub(crate) fn of_run(folder: &DataDir, journal: &JournalWriter) -> Result<Self, String> {
        let place = folder.path().join("alerts");
        fs::create_dir(&place).map_err(in_words)?;
        let dir = DataDir::open(Some(&place)).map_err(in_words)?;
        let lock = InstanceLock::take(&dir).map_err(in_words)?;
        update::open(&dir, &lock, None, config_authority::try_stored, &|| ()).map_err(in_words)?;
        let own = JournalWriter::start_locked(lock, &dir, CHECKPOINT_THRESHOLD, |_| ());
        Ok(Self {
            journal: Arc::new(own.map_err(in_words)?),
            reader: Reader::open(&dir).map_err(in_words)?,
            from: journal.durable_seq(),
            found: 0,
        })
    }
}

fn in_words(error: impl Display) -> String {
    error.to_string()
}

pub(super) fn shown(registry: &Registry, entry: &Entry) -> Alert {
    let alert = &entry.row.alert;
    let at = |moment| registry.local_time(InstrumentId::Spy, moment);
    Alert {
        alert_id: Id(alert.alert_id),
        key: alert.key.clone(),
        severity: Word(alert.severity),
        text: alert.text.clone(),
        scope: scope(&alert.scope),
        first: at(alert.first_ts),
        last: at(alert.last_ts),
        times: alert.times,
        closed: entry.row.closed_ts.map(at),
        acknowledged: alert.acknowledged_ts.map(at),
        waits_for_owner: entry.waits(),
    }
}

fn scope(scope: &AlertScope) -> ShownScope {
    match scope {
        AlertScope::Platform => ShownScope::Platform,
        AlertScope::Trade(id) => ShownScope::Trade(Id(*id)),
        AlertScope::Order(id) => ShownScope::Order(Id(*id)),
        AlertScope::Exposure(exposure) => ShownScope::Exposure(Masked(exposure.clone())),
        AlertScope::Instrument(instrument) => ShownScope::Instrument(Text(*instrument)),
        AlertScope::Venue(venue) => ShownScope::Venue(Word(*venue)),
        AlertScope::Account(account) => ShownScope::Account(Masked(account.clone())),
        AlertScope::Plan(plan, environment) => ShownScope::Plan(PlanScope {
            wealth_plan: Word(*plan),
            environment: Word(*environment),
        }),
    }
}
