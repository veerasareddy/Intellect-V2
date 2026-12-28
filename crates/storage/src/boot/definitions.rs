//! The boot check of the scanners and the strategies (10 §3b, REQ-STU-010). What the journal says is
//! right: a row with another state is corrected, so that nothing that is archived runs again. A
//! version is never changed, so one that is not that of the journal is damage.

#[cfg(test)]
mod tests;

use super::IntegrityError;
use crate::open::with_settings;
use crate::paths::DataDir;
use crate::projection::hex;
use crate::read::Reader;
use intellect_core::enums::DefinitionState;
use intellect_core::event::{Event, Record, SavedDefinition};
use intellect_core::id::PayloadHash;
use rusqlite::{Connection, OpenFlags, params};
use std::collections::BTreeMap;

/// A scanner or a strategy whose row had another state than the journal. The row is right now.
#[derive(Debug, PartialEq, Eq)]
pub struct Corrected {
    pub id: String,
    pub stored: String,
    pub journal: DefinitionState,
}

/// The last record that gave a definition its state.
struct Last {
    state: DefinitionState,
    seq: u64,
    ts_ns: i64,
}

/// What the journal says about the tables. The comparison takes out what it has found.
#[derive(Default)]
struct Journaled {
    states: BTreeMap<String, Last>,
    versions: BTreeMap<(String, u32), PayloadHash>,
}

/// Compares the tables with the journal, and says in the log what it has corrected. The one who
/// holds the lock calls it after the check of the journal and before the writer starts. Without a
/// file there is nothing to compare.
pub fn check(dir: &DataDir) -> Result<Vec<Corrected>, IntegrityError> {
    let path = dir.intellect_db();
    if !path.exists() {
        return Ok(Vec::new());
    }
    let reader = Reader::open(dir).map_err(IntegrityError::Open)?;
    let records = reader.config_records();
    let mut journaled = Journaled::default();
    for (seq, record) in records.map_err(IntegrityError::NotAJournal)? {
        journaled.learn(seq, &record);
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    let db = with_settings(db).map_err(IntegrityError::Open)?;
    let corrected = correct(db, journaled)?;
    for wrong in &corrected {
        tracing::error!(
            "studio_resurrected_definition: {} was stored as {}, and its last record says {}. \
             The record is right, and the stored state is corrected",
            wrong.id,
            wrong.stored,
            wrong.journal
        );
    }
    Ok(corrected)
}

impl Journaled {
    fn learn(&mut self, seq: u64, record: &Record) {
        use DefinitionState::{Active, Archived, Draft, Paused};
        let (id, state) = match &record.event {
            Event::DefinitionCreated(created) => (&created.id, Draft),
            Event::DefinitionRestored(restored) => (&restored.id, Draft),
            Event::DefinitionResumed(resumed) => (&resumed.id, Active),
            Event::DefinitionPaused(paused) => (&paused.id, Paused),
            Event::DefinitionArchived(archived) => (&archived.id, Archived),
            Event::DefinitionDraftSaved(draft) => return self.add_version(&draft.0),
            Event::DefinitionApplied(applied) => {
                let saved = &applied.saved;
                self.add_version(saved);
                // An applied edit of a paused one leaves it paused (08 T-FSM-365).
                let last = self.states.get(&saved.id.to_string());
                if last.is_some_and(|last| last.state == Paused) {
                    return;
                }
                (&saved.id, Active)
            }
            _ => return,
        };
        let ts_ns = record.ts_ns.0;
        let last = Last { state, seq, ts_ns };
        self.states.insert(id.to_string(), last);
    }

    fn add_version(&mut self, saved: &SavedDefinition) {
        let version = (saved.id.to_string(), saved.version.get());
        self.versions.insert(version, saved.body_hash());
    }
}

fn correct(mut db: Connection, mut journaled: Journaled) -> Result<Vec<Corrected>, IntegrityError> {
    let tx = db.transaction()?;
    let mut corrected = Vec::new();
    for (id, stored) in rows(
        &tx,
        "SELECT id, state FROM definitions ORDER BY id",
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
    )? {
        let Some(Last { state, seq, ts_ns }) = journaled.states.remove(&id) else {
            return Err(IntegrityError::Definition { id });
        };
        if stored == state.to_string() {
            continue;
        }
        let archived_ts = (state == DefinitionState::Archived).then_some(ts_ns);
        tx.execute(
            "UPDATE definitions SET state = ?2, state_ts = ?3, state_seq = ?4, archived_ts = ?5 \
             WHERE id = ?1",
            params![id, state.to_string(), ts_ns, seq, archived_ts],
        )?;
        let journal = state;
        corrected.push(Corrected {
            id,
            stored,
            journal,
        });
    }
    let sql = "SELECT id, version, body_json, body_hash FROM definition_versions";
    for (version, body, hash) in rows(&tx, sql, |row| {
        let version: (String, u32) = (row.get(0)?, row.get(1)?);
        Ok((version, row.get::<_, String>(2)?, row.get::<_, String>(3)?))
    })? {
        let of_the_body = PayloadHash::of(body.as_bytes());
        let journal = journaled.versions.remove(&version);
        if journal != Some(of_the_body) || hash != hex(of_the_body.as_bytes()) {
            return Err(IntegrityError::Definition { id: version.0 });
        }
    }
    let states = journaled.states.into_keys();
    let mut missing = states.chain(journaled.versions.into_keys().map(|(id, _)| id));
    if let Some(id) = missing.next() {
        return Err(IntegrityError::Definition { id });
    }
    tx.commit()?;
    Ok(corrected)
}

fn rows<T>(
    db: &Connection,
    sql: &str,
    read: impl Fn(&rusqlite::Row) -> rusqlite::Result<T>,
) -> rusqlite::Result<Vec<T>> {
    let mut query = db.prepare(sql)?;
    let rows = query.query_map([], read)?;
    rows.collect()
}
