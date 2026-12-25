//! The bar cache `market.db`, for its one writer (10 §8).
//!
//! Nothing in the file is truth: it is refilled from the provider. So a file that this build cannot
//! use is put aside, and the engine starts with an empty one (10 §4, §10).

#[cfg(test)]
mod tests;

use intellect_core::enums::BarOrigin;
use intellect_core::market_types::{Bar, BarSeries, Provider};
use intellect_core::num::{Px, Qty};
use intellect_core::rule::TimeFrame;
use intellect_core::scope::{InstrumentId, UnderlyingId};
use intellect_core::time::TsNs;
use rusqlite::{Connection, ErrorCode, params};
use rusqlite_migration::{M, Migrations};
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const MARKET_0001: &str = include_str!("../migrations/market/0001_bars.sql");

/// In the order of their numbers. The file holds in `user_version` how many it has.
const MARKET: &[M] = &[M::up(MARKET_0001)];

/// A bar gives way only to one of the same or a higher origin (REQ-MD-006).
const SAVE: &str = "INSERT INTO bars VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12) \
    ON CONFLICT DO UPDATE SET open = excluded.open, high = excluded.high, low = excluded.low, \
    close = excluded.close, volume = excluded.volume, origin = excluded.origin, \
    partial = excluded.partial WHERE excluded.origin >= origin";

const LOAD: &str = "SELECT bar_ts_ns, open, high, low, close, volume, origin, partial FROM bars \
    WHERE series_key = ?1 AND timeframe_s = ?2 AND price_basis = ?3 AND provider = ?4 \
    ORDER BY bar_ts_ns";

#[derive(Debug)]
pub struct MarketDb {
    db: Connection,
    scratch: bool,
}

/// A file that this build cannot use, and where it lies now.
#[derive(Debug)]
pub struct SetAside {
    pub to: PathBuf,
    pub why: MarketDbError,
}

/// The bars that have one retention (11 §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// All contracts of an underlying, on every time frame.
    OptionsOf(UnderlyingId),
    BarsOf(InstrumentId, TimeFrame),
}

impl MarketDb {
    /// The owner's file, which is created if it is missing.
    pub fn open(path: &Path) -> Result<(Self, Option<SetAside>), MarketDbError> {
        let own = |db| Self { db, scratch: false };
        match connection(path) {
            Ok(db) => Ok((own(db), None)),
            Err(why) if why.lies_in_the_file() => {
                let to = set_aside(path)?;
                Ok((own(connection(path)?), Some(SetAside { to, why })))
            }
            Err(error) => Err(error),
        }
    }

    /// The file of a run, in its temporary folder. Only this one takes invented bars (33 §5).
    pub fn open_scratch(path: &Path) -> Result<Self, MarketDbError> {
        connection(path).map(|db| Self { db, scratch: true })
    }

    /// All bars of a series, from the oldest on.
    pub fn load(&self, series: &BarSeries) -> Result<Vec<Bar>, MarketDbError> {
        let mut query = self.db.prepare(LOAD)?;
        let mut rows = query.query(params![
            series.key.to_string(),
            series.time_frame.seconds(),
            series.basis.to_string(),
            series.provider.to_string(),
        ])?;
        let mut bars = Vec::new();
        while let Some(row) = rows.next()? {
            let price = |column| row.get(column).map(Px::from_micros);
            bars.push(Bar {
                ts: TsNs(row.get(0)?),
                open: price(1)?,
                high: price(2)?,
                low: price(3)?,
                close: price(4)?,
                volume: row.get::<_, Option<i64>>(5)?.map(Qty::new),
                // The table takes no other number than these three.
                origin: match row.get(6)? {
                    3 => BarOrigin::Live,
                    2 => BarOrigin::VendorHist,
                    _ => BarOrigin::Snapshot,
                },
                partial: row.get(7)?,
            });
        }
        Ok(bars)
    }

    /// Writes all of it or nothing.
    pub fn save(&mut self, sets: &[(BarSeries, Vec<Bar>)]) -> Result<(), MarketDbError> {
        let invented = |series: &BarSeries| series.provider == Provider::Synthetic;
        if !self.scratch && sets.iter().any(|(series, _)| invented(series)) {
            return Err(MarketDbError::SyntheticBars);
        }
        let write = self.db.transaction()?;
        {
            let mut save = write.prepare(SAVE)?;
            for (series, bars) in sets {
                let (key, basis) = (series.key.to_string(), series.basis.to_string());
                let provider = series.provider.to_string();
                for bar in bars {
                    save.execute(params![
                        key,
                        series.time_frame.seconds(),
                        basis,
                        provider,
                        bar.ts.0,
                        bar.open.micros(),
                        bar.high.micros(),
                        bar.low.micros(),
                        bar.close.micros(),
                        bar.volume.map(Qty::get),
                        bar.origin.rank(),
                        bar.partial,
                    ])?;
                }
            }
        }
        Ok(write.commit()?)
    }

    /// Deletes the bars that opened before this moment, also those of contracts that nobody follows
    /// any more.
    pub fn delete_before(&mut self, kept: Kept, oldest: TsNs) -> Result<(), MarketDbError> {
        match kept {
            // The underlying is the second part of a ContractId, and no other part has it between
            // two colons.
            Kept::OptionsOf(underlying) => self.db.execute(
                "DELETE FROM bars WHERE instr(series_key, ?1) AND bar_ts_ns < ?2",
                params![format!(":{underlying}:"), oldest.0],
            ),
            Kept::BarsOf(instrument, time_frame) => self.db.execute(
                "DELETE FROM bars WHERE series_key = ?1 AND timeframe_s = ?2 AND bar_ts_ns < ?3",
                params![instrument.to_string(), time_frame.seconds(), oldest.0],
            ),
        }?;
        Ok(())
    }
}

fn connection(path: &Path) -> Result<Connection, MarketDbError> {
    let mut db = Connection::open(path)?;
    let found: String = db.pragma_query_value(None, "quick_check", |row| row.get(0))?;
    if found != "ok" {
        return Err(MarketDbError::Damaged(found));
    }
    Migrations::from_slice(MARKET).to_latest(&mut db)?;
    // Last, because it is written into the file, and one of a newer build is put aside as it is.
    db.pragma_update(None, "journal_mode", "wal")?;
    db.pragma_update(None, "synchronous", "normal")?;
    Ok(db)
}

/// Moves the file to a free name beside it, together with its log, which SQLite would else read
/// into the new one. Nothing is deleted, and no file that was put aside before is replaced.
fn set_aside(path: &Path) -> Result<PathBuf, MarketDbError> {
    let with = |path: &Path, tail: &str| {
        let mut name = OsString::from(path);
        name.push(tail);
        PathBuf::from(name)
    };
    let mut number = 1_u32;
    let mut to = with(path, ".aside1");
    while to.try_exists()? {
        number = number.saturating_add(1);
        to = with(path, &format!(".aside{number}"));
    }
    for log in ["-wal", "-shm"] {
        match fs::rename(with(path, log), with(&to, log)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
    }
    fs::rename(path, &to)?;
    Ok(to)
}

#[derive(Debug)]
pub enum MarketDbError {
    Sqlite(rusqlite::Error),
    /// The file has a schema version that this build does not know.
    Schema(rusqlite_migration::Error),
    /// What the check of SQLite found first.
    Damaged(String),
    /// The unusable file could not be moved away.
    NotSetAside(io::Error),
    /// Bars of the provider `synthetic` for the owner's file.
    SyntheticBars,
}

impl MarketDbError {
    /// A new file helps, and waiting or another try does not.
    fn lies_in_the_file(&self) -> bool {
        match self {
            Self::Damaged(_) | Self::Schema(_) => true,
            // The migration met tables that are not those of this file.
            Self::Sqlite(rusqlite::Error::SqlInputError { .. }) => true,
            Self::Sqlite(error) => matches!(
                error.sqlite_error_code(),
                Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)
            ),
            Self::NotSetAside(_) | Self::SyntheticBars => false,
        }
    }
}

impl From<rusqlite::Error> for MarketDbError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

impl From<rusqlite_migration::Error> for MarketDbError {
    fn from(error: rusqlite_migration::Error) -> Self {
        match error {
            rusqlite_migration::Error::RusqliteError { err, .. } => Self::Sqlite(err),
            other => Self::Schema(other),
        }
    }
}

impl From<io::Error> for MarketDbError {
    fn from(error: io::Error) -> Self {
        Self::NotSetAside(error)
    }
}

impl fmt::Display for MarketDbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sqlite(error) => write!(f, "the bar cache failed: {error}"),
            Self::Schema(error) => write!(
                f,
                "this build does not know the schema version of the bar cache: {error}"
            ),
            Self::Damaged(found) => write!(f, "the bar cache is damaged: {found}"),
            Self::NotSetAside(error) => {
                write!(f, "the unusable bar cache cannot be moved away: {error}")
            }
            Self::SyntheticBars => {
                f.write_str("invented bars belong only into the scratch file of a run")
            }
        }
    }
}

impl std::error::Error for MarketDbError {}
