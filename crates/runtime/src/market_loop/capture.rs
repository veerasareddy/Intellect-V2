//! The bars around a trade go into the journal once, so that its study outlives the market store
//! (10 §3c).
//!
//! The tables say which trades are final and have no window. So a start needs nothing else to make
//! up for a record that an earlier process did not write any more.

#[cfg(test)]
mod tests;

use super::books::Books;
use super::window::Window;
use api::read::trades::{Rows, TradesError, studied};
use intellect_core::contract::ContractId;
use intellect_core::event::{StudyBars, TradeWindowCaptured};
use intellect_core::id::{TradeId, canonical_text};
use intellect_core::time::TsNs;
use std::collections::HashSet;
use std::path::Path;
use storage::paths::DataDir;
use storage::read::Reader;

pub(super) struct Captures {
    /// `None`: the database cannot be read, and the log says why.
    tables: Option<Reader>,
    /// Up to which record the trades are known. `None`: nobody has looked yet.
    read_to: Option<u64>,
    /// The replays of the journal after which it has looked.
    replayed: u64,
    /// The final trades whose later bars are not there yet, in the order of their ids.
    waiting: Vec<Final>,
    /// Those that need nothing more. A record of theirs may still be on its way into the tables,
    /// and a second one would contradict it.
    done: HashSet<TradeId>,
}

struct Final {
    trade_id: TradeId,
    contract: ContractId,
    /// When the first one was and the last one.
    fills: [TsNs; 2],
}

impl Captures {
    pub(super) fn of(folder: &Path) -> Self {
        let dir = DataDir::open(Some(folder)).map_err(|error| error.to_string());
        let tables = dir.and_then(|dir| Reader::open(&dir).map_err(|error| error.to_string()));
        if let Err(error) = &tables {
            tracing::error!("no trade of this run keeps the bars of its study: {error}");
        }
        Self {
            tables: tables.ok(),
            read_to: None,
            replayed: 0,
            waiting: Vec::new(),
            done: HashSet::new(),
        }
    }

    /// The windows that can be stored now: the later bars are there, or the session of the last
    /// fill is over. Each comes again until `is_done` was told. `replayed` is how often the journal
    /// was brought back after a failure.
    pub(super) fn due(
        &mut self,
        (durable_seq, replayed): (u64, u64),
        books: &Books,
        now: TsNs,
    ) -> Vec<TradeWindowCaptured> {
        if self.replayed != replayed {
            // A record that was on its way then is lost, or it is in the tables now.
            self.replayed = replayed;
            self.read_to = None;
            self.done.clear();
        }
        if self.read_to != Some(durable_seq) {
            // After an error the next record is reason enough to look again.
            self.read_to = Some(durable_seq);
            if let Err(error) = self.look() {
                tracing::error!("the trades without a window cannot be read: {error}");
            }
        }
        let (mut due, mut lost) = (Vec::new(), Vec::new());
        for it in &self.waiting {
            let instrument = it.contract.underlying().into();
            let [_, last] = it.fills;
            // The one that had begun by then: a venue can give a fill a time just behind the close.
            let mut sessions = books.registry.sessions(instrument).rev();
            let session = sessions.find(|it| it.extended.unwrap_or(it.regular).open.0 <= last.0);
            let is_over = session.is_some_and(|session| session.regular.close.0 <= now.0);
            match books.window(&it.contract, it.fills) {
                Some((window, has_all)) if has_all || is_over => {
                    due.push(captured(it.trade_id, &window));
                }
                None if is_over => lost.push(it.trade_id),
                _ => {}
            }
        }
        for trade_id in lost {
            let id = canonical_text(trade_id.as_bytes());
            tracing::warn!("the trade {id} has no study: the bars of its beginning are not there");
            self.is_done(trade_id);
        }
        due
    }

    /// Its record was handed over, or nobody can write it.
    pub(super) fn is_done(&mut self, trade_id: TradeId) {
        self.waiting.retain(|it| it.trade_id != trade_id);
        self.done.insert(trade_id);
    }

    /// Reads all of them anew, because a correction can change a fill of a final trade.
    fn look(&mut self) -> Result<(), TradesError> {
        let Some(tables) = &mut self.tables else {
            return Ok(());
        };
        let moment = tables.moment()?;
        self.waiting.clear();
        for trade_id in moment.without_window()? {
            if self.done.contains(&trade_id) {
                continue;
            }
            let rows = Rows::of_trade(&moment, &trade_id)?;
            // Delivered stock has no study.
            let Some((contract, fills)) = rows.as_ref().and_then(studied) else {
                self.done.insert(trade_id);
                continue;
            };
            self.waiting.push(Final {
                trade_id,
                contract,
                fills,
            });
        }
        Ok(())
    }
}

fn captured(trade_id: TradeId, window: &Window) -> TradeWindowCaptured {
    TradeWindowCaptured {
        trade_id,
        instrument_bars: StudyBars::of(&window.instrument),
        option_bars: StudyBars::of(&window.option),
    }
}
