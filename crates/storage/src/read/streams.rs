//! The streams of the journal, as a start reads them (10 §2).

use super::{Cause, ReadError, Reader, all_of};
use crate::journal::STORED_ROWS;
use intellect_core::event::{EventType, Record, Stream};
use intellect_core::scope::{AccountRef, VenueId};
use rusqlite::params;

/// Every stream that begins with `acct:`, once each: the `;` is the character after the colon.
pub(super) const ACCOUNT_STREAMS: &str =
    "SELECT DISTINCT stream FROM journal WHERE stream >= 'acct:' AND stream < 'acct;'";

/// Some of `STORED_ROWS` with a stream behind one of its records, found through the same index.
pub(super) fn part_of_stream() -> String {
    format!(
        "SELECT * FROM ({STORED_ROWS}) WHERE stream = ?1 AND stream_seq > \
         coalesce((SELECT stream_seq FROM journal WHERE seq = ?2), 0) \
         ORDER BY stream_seq LIMIT ?3"
    )
}

impl Reader {
    /// So many records of this stream, the oldest first, behind the one of it with this `seq`. 0
    /// begins with its first. A stream only grows, so whoever needs all of it reads it in parts.
    pub fn stream_after(
        &self,
        stream: &Stream,
        seq: u64,
        count: u32,
    ) -> Result<Vec<(u64, Record)>, ReadError> {
        self.records(&part_of_stream(), params![stream.full_text(), seq, count])
    }

    /// Every change of a mode, the oldest first. The marks of the runs are among them.
    pub fn mode_changes(&self) -> Result<Vec<Record>, ReadError> {
        let kind = EventType::ModeChanged.number();
        let records = self.records(&all_of(), params![Stream::System.full_text(), kind])?;
        Ok(records.into_iter().map(|(_, record)| record).collect())
    }

    /// The accounts at a broker of which the journal has a record. The simulator is no broker.
    pub fn broker_accounts(&self) -> Result<Vec<AccountRef>, ReadError> {
        let mut accounts = self.accounts()?;
        accounts.retain(|account| account.venue() != VenueId::Sim);
        Ok(accounts)
    }

    /// Every account of which the journal has a record, also those of the simulator.
    pub fn accounts(&self) -> Result<Vec<AccountRef>, ReadError> {
        let not_read = |error| ReadError(Cause::Journal(error));
        let mut query = self.0.prepare(ACCOUNT_STREAMS).map_err(not_read)?;
        let streams = query.query_map([], |row| row.get::<_, String>(0));
        let mut accounts = Vec::new();
        for stream in streams.map_err(not_read)? {
            let stream = stream.map_err(not_read)?.parse();
            let stream = stream.map_err(|error| ReadError(Cause::NotAStream(error)))?;
            if let Stream::Account(account) = stream {
                accounts.push(account);
            }
        }
        Ok(accounts)
    }
}
