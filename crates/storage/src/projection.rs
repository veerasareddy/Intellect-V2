//! The projection of the journal into the other tables of `intellect.db` (10 §3).

mod config;

use intellect_core::event::{Event, Record};
use rusqlite::Transaction;

/// Applies one record to the projection tables. It reads the record and the rows of the tables and
/// nothing else, so a replay of the journal gives the same tables. On an error the caller rolls the
/// transaction back.
pub(crate) fn project(tx: &Transaction, record: &Record) -> rusqlite::Result<()> {
    match &record.event {
        Event::ConfigVersionApplied(applied) => config::apply_version(tx, record.ts_ns, applied),
        // Named one by one and never by a wildcard, so that no new event is forgotten here.
        Event::OwnerProfileChanged(_) => Ok(()),
    }
}
