//! The market-store writer (04 §4): the way of the bars to the thread that writes them, so that the
//! market thread never waits for a disk.

#[cfg(test)]
mod tests;

use intellect_core::market_types::{Bar, BarSeries};
use intellect_core::time::TsNs;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Weak};
use storage::market_db::{Kept, MarketDb, MarketDbError};

/// How many writes can wait for the disk. The whole sample day at once gives 407.
const WRITES: usize = 4_096;

#[derive(Debug)]
pub(super) enum Write {
    Bars(Vec<(BarSeries, Vec<Bar>)>),
    /// The bars that opened before this moment go.
    Forget(Kept, TsNs),
}

/// The way to the writer. When it is dropped, what still waits is not written any more, so the end
/// of a run does not wait for the disk.
///
/// A disk that is too slow or that fails ends it for this run, and the run goes on from memory.
/// Both are right for the temporary file of a run, which nobody reads later. The bars of the owner,
/// in the `market.db` of the data directory, get a rule of their own in M2.
pub(super) struct Store(Option<Arc<SyncSender<Write>>>);

/// The other end, for `work`.
pub(super) struct Queue {
    writes: Receiver<Write>,
    /// Gone with the store.
    store: Weak<SyncSender<Write>>,
}

impl Store {
    pub(super) fn new() -> (Self, Queue) {
        let (to_queue, writes) = sync_channel(WRITES);
        let to_queue = Arc::new(to_queue);
        let store = Arc::downgrade(&to_queue);
        (Self(Some(to_queue)), Queue { writes, store })
    }

    /// Never waits, and keeps the order.
    pub(super) fn hand_over(&mut self, new: Vec<Write>) {
        let Some(writes) = &self.0 else { return };
        let handed_over = new.into_iter().try_for_each(|write| writes.try_send(write));
        if let Err(error) = handed_over {
            // A writer that has ended has said why.
            if matches!(error, TrySendError::Full(_)) {
                tracing::error!("the bar store is too slow; this run goes on without it");
            }
            self.0 = None;
        }
    }
}

/// Writes until the store is dropped or a write fails, and closes the file.
pub(super) fn work(mut db: MarketDb, queue: &Queue) {
    let is_wanted = |_: &Write| 0 < queue.store.strong_count();
    let mut writes = queue.writes.iter().take_while(is_wanted);
    let written = writes.try_for_each(|write| write.to(&mut db));
    if let Err(error) = written {
        tracing::error!("the bar store failed; this run goes on without it: {error}");
    }
}

impl Write {
    fn to(&self, db: &mut MarketDb) -> Result<(), MarketDbError> {
        match self {
            Self::Bars(sets) => db.save(sets),
            Self::Forget(kept, oldest) => db.delete_before(*kept, *oldest),
        }
    }
}
