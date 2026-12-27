//! Where the alerts are written, and how a page sees one.

use super::{Entry, Notify, SECOND};
use crate::config_authority;
use api::types::identity::Id;
use api::types::system::{Alert, AlertScope as ShownScope, Alerts, AlertsRequest, PlanScope};
use api::types::text::{Masked, Text, Word};
use intellect_core::id::EventId;
use intellect_core::scope::InstrumentId;
use intellect_core::time::TsNs;
use intellect_core::trading_types::AlertScope;
use market::registry::Registry;
use std::fmt::Display;
use std::fs;
use std::sync::Arc;
use storage::boot::update;
use storage::instance::InstanceLock;
use storage::journal::{CHECKPOINT_THRESHOLD, JournalWriter};
use storage::paths::DataDir;
use storage::read::{ReadError, Reader};

/// `alerts.in_app.retention_days`. It is not in the manifest yet, so this is its shipped value.
const RETENTION: i64 = 90 * 24 * 3_600 * SECOND;

/// How many finished alerts one page of the inbox has.
const PAGE: usize = 50;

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

impl Notify {
    /// `alerts.inbox`: every alert that is not finished, and then the finished ones, page by page.
    pub(crate) fn page(&self, asked: &AlertsRequest) -> Result<Alerts, ReadError> {
        let before = asked.before.as_ref().map(|id| id.0);
        let is_open = |entry: &&Entry| !entry.is_finished();
        let mut alerts = Vec::new();
        if before.is_none() {
            let open = self.book.values().rev().filter(is_open);
            alerts.extend(open.map(|entry| shown(&self.registry, entry)));
        }
        // Behind an alert that is not finished the finished ones begin.
        let before = before.filter(|id| self.book.get(id).is_none_or(Entry::is_finished));
        let since = TsNs(self.clock.ts_ns().0.saturating_sub(RETENTION));
        let finished = self.finished(since, before)?;
        alerts.extend(finished.iter().map(|it| shown(&self.registry, it)));
        Ok(Alerts { alerts })
    }

    /// The book knows better than the table, which can be behind it.
    fn finished(&self, since: TsNs, before: Option<EventId>) -> Result<Vec<Entry>, ReadError> {
        let count = u32::try_from(PAGE + self.book.len()).unwrap_or(u32::MAX);
        let stored = self.inbox.reader.finished_alerts(since, before, count)?;
        let stored = stored.into_iter();
        let mut rows: Vec<_> = stored
            .filter(|row| !self.book.contains_key(&row.alert.alert_id))
            .collect();
        let own = self.book.values().filter(|entry| entry.is_finished());
        // Those in the book ended minutes ago, so each is inside the window.
        let own = own.map(|entry| entry.row.clone());
        let own = own.filter(|row| before.is_none_or(|before| row.alert.alert_id < before));
        rows.extend(own);
        rows.sort_by_key(|row| std::cmp::Reverse(row.alert.alert_id));
        rows.truncate(PAGE);
        Ok(rows.into_iter().map(|row| Entry::new(row, true)).collect())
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
