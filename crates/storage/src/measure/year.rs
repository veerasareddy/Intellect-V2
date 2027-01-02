//! A file of the size of a year, for the commits beside the hourly `quick_check` (M0 storage report
//! §6, point 2). It copies every row that the stand-in journal has written, with new keys, until
//! the file has the size asked for: the rows grow in step with the declared day, as the M0 report
//! worked a year out. The copies keep the checksums of their originals, which no longer fit: the
//! file is for the checks and for the commits beside them, never to be read as records.
use crate::paths::DataDir;
use rusqlite::{Connection, params};
/// One copy of the rows of the journal, behind the last one. A `seq` and a `stream_seq` are each
/// at most the last `seq`, so the copies follow every row.
const JOURNAL: &str = "INSERT INTO journal SELECT seq + ?1, randomblob(16), stream, \
    stream_seq + ?1, type, schema_version, ts_ns, mono_ns, causation_id, correlation_id, \
    randomblob(32), payload, crc32c FROM journal ORDER BY seq";
/// The same for the stand-in tables, with keys of the declared lengths. A ledger entry and its lines
/// keep belonging together.
const STAND_INS: &str = "
INSERT INTO stand_in_orders SELECT hex(randomblob(18)), filler FROM stand_in_orders;
INSERT INTO stand_in_executions SELECT venue, environment, account, hex(randomblob(10)),
  correction_seq, filler FROM stand_in_executions;
CREATE TEMP TABLE moved AS SELECT entry_id AS old, hex(randomblob(18)) AS new
  FROM stand_in_ledger_entries;
INSERT INTO stand_in_ledger_entries SELECT moved.new, hex(randomblob(18)), filler
  FROM stand_in_ledger_entries JOIN moved ON moved.old = entry_id;
INSERT INTO stand_in_ledger_lines SELECT moved.new, line_no, filler
  FROM stand_in_ledger_lines JOIN moved ON moved.old = entry_id;
DROP TABLE moved;
";
const SIZE: &str = "SELECT page_count * page_size FROM pragma_page_count, pragma_page_size";
/// Doubles the rows until `intellect.db` has at least `bytes` bytes, and gives its size. No journal
/// writer may be open on it: the writer counts the rows only when it starts. Each copy is one
/// transaction, and the log is emptied after it. A journal without a row is an error.
pub fn grow(dir: &DataDir, bytes: u64) -> rusqlite::Result<u64> {
    let db = Connection::open(dir.intellect_db())?;
    // The file is made for the measurement: a crash only loses it.
    db.pragma_update(None, "synchronous", "OFF")?;
    loop {
        let size: u64 = db.query_row(SIZE, [], |row| row.get(0))?;
        if size >= bytes {
            return Ok(size);
        }
        let sql = "SELECT max(seq) FROM journal";
        let last: Option<u64> = db.query_row(sql, [], |row| row.get(0))?;
        let last = last.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        let tx = db.unchecked_transaction()?;
        tx.execute(JOURNAL, params![last])?;
        tx.execute_batch(STAND_INS)?;
        tx.commit()?;
        db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks;
    use crate::journal::CHECKPOINT_THRESHOLD;
    use crate::measure::{RowSizes, StandIn, StandInJournal, stored};
    use intellect_core::id::SeededIds;
    use intellect_core::time::{MonoNs, TsNs, VirtualClock};
    use std::fs;
    use std::sync::Arc;
    const SIZES: RowSizes = RowSizes {
        orders: 100,
        executions: 120,
        ledger_entries: 90,
        ledger_lines: 70,
        lines: 2,
    };
    fn journal(dir: &DataDir, clock: &Arc<VirtualClock>) -> StandInJournal {
        StandInJournal::start(dir, CHECKPOINT_THRESHOLD, SIZES, 16, clock.clone()).unwrap()
    }
    fn commit(journal: &StandInJournal, seq: u64, ids: &mut SeededIds, clock: &VirtualClock) {
        let record = StandIn::draw(seq, 200, ids, clock).unwrap();
        assert_eq!(journal.append(record).unwrap(), seq);
        journal.wait_durable(seq).unwrap();
    }
    #[test]
    fn a_grown_file_has_every_row_twice_or_more_and_passes_the_hourly_check_and_takes_commits() {
        let name = format!("intellect-year-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        let dir = DataDir::open(Some(&folder)).unwrap();
        let clock = Arc::new(VirtualClock::new(TsNs(1_000), MonoNs(5)));
        let mut ids = SeededIds::new(1);
        let first = journal(&dir, &clock);
        for seq in 1..=10 {
            commit(&first, seq, &mut ids, &clock);
        }
        first.shutdown().unwrap();
        drop(first);
        let before = stored(&dir).unwrap();
        let size = grow(&dir, 4 * before.database_bytes).unwrap();
        let after = stored(&dir).unwrap();
        assert_eq!(after.database_bytes, size);
        assert!(size >= 4 * before.database_bytes, "{before:?} {after:?}");
        let times = after.records / before.records;
        assert!(
            times >= 4 && times.is_power_of_two(),
            "{before:?} {after:?}"
        );
        let rows = |it: &crate::measure::Stored| {
            [it.orders, it.executions, it.ledger_entries, it.ledger_lines]
        };
        assert_eq!(rows(&after), rows(&before).map(|count| count * times));
        assert_eq!(after.payload_bytes, before.payload_bytes * times);
        checks::hourly(&dir).unwrap();
        let again = journal(&dir, &clock);
        commit(&again, after.records + 1, &mut ids, &clock);
        again.shutdown().unwrap();
        drop(again);
        assert_eq!(stored(&dir).unwrap().records, after.records + 1);
        checks::hourly(&dir).unwrap();
        fs::remove_dir_all(&folder).unwrap();
    }
    #[test]
    fn an_empty_journal_does_not_grow() {
        let name = format!("intellect-year-empty-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        let dir = DataDir::open(Some(&folder)).unwrap();
        let clock = Arc::new(VirtualClock::new(TsNs(1_000), MonoNs(5)));
        let empty = journal(&dir, &clock);
        empty.shutdown().unwrap();
        drop(empty);
        let error = grow(&dir, u64::MAX).unwrap_err();
        assert_eq!(error, rusqlite::Error::QueryReturnedNoRows);
        fs::remove_dir_all(&folder).unwrap();
    }
}
