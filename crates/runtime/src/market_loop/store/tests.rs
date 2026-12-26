use super::*;
use crate::market_loop::tests::{logged, until};
use intellect_core::enums::BarOrigin;
use intellect_core::market_types::{PriceBasis, Provider, SeriesKey};
use intellect_core::rule::TimeFrame;
use intellect_core::scope::{InstrumentId, UnderlyingId};
use std::fs;
use std::path::PathBuf;
use std::thread;

/// A bar store of its own for one test, removed at the end.
struct Temp(PathBuf);

impl Temp {
    fn new(test: &str) -> Self {
        let name = format!("intellect-bars-{}-{test}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn open(&self) -> MarketDb {
        MarketDb::open_scratch(&self.0.join("market.db")).unwrap()
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Writes that can be told apart by their moment.
fn writes(moments: std::ops::Range<usize>) -> Vec<Write> {
    let kept = Kept::OptionsOf(UnderlyingId::Spx);
    let moments = moments.map(|it| i64::try_from(it).unwrap());
    moments.map(|it| Write::Forget(kept, TsNs(it))).collect()
}

fn moment(write: Write) -> usize {
    let Write::Forget(_, TsNs(moment)) = write else {
        panic!("{write:?}");
    };
    usize::try_from(moment).unwrap()
}

/// 04 §4: the disk never holds the market thread up. Here nobody writes at all.
#[test]
fn a_disk_that_hangs_holds_nobody_up_and_is_given_up_when_too_much_waits() {
    let (mut store, queue) = Store::new();
    let market = thread::spawn(move || {
        let room = logged(|| {
            store.hand_over(writes(0..WRITES - 1));
            store.hand_over(writes(WRITES - 1..WRITES));
        });
        let no_room = logged(|| {
            for more in 1..=3 {
                store.hand_over(writes(WRITES + more..WRITES + more + 1));
            }
        });
        (room, no_room)
    });
    until(|| market.is_finished());
    let (room, no_room) = market.join().unwrap();
    assert!(room.is_empty(), "{room:?}");
    let once = "ERROR the bar store is too slow; this run goes on without it";
    assert_eq!(no_room, [once]);
    // What had room has its place, and then comes the end.
    assert!(queue.writes.into_iter().map(moment).eq(0..WRITES));
}

#[test]
fn a_disk_that_fails_is_given_up_with_the_first_error() {
    let temp = Temp::new("fails");
    let db = temp.open();
    // Another program wrote over the file.
    fs::write(temp.0.join("market.db"), "no database").unwrap();
    let (mut store, queue) = Store::new();
    store.hand_over(writes(0..5));
    // It ends although the other end is still there.
    let writer = thread::spawn(move || logged(|| work(db, &queue)));
    until(|| writer.is_finished());
    let lines = writer.join().unwrap();
    let [line] = &lines[..] else {
        panic!("not one line: {lines:?}");
    };
    let why = "ERROR the bar store failed; this run goes on without it: ";
    assert!(line.starts_with(why), "{line}");
    let lines = logged(|| {
        store.hand_over(writes(5..7));
        store.hand_over(writes(7..9));
    });
    assert!(lines.is_empty(), "{lines:?}");
}

fn series() -> BarSeries {
    BarSeries {
        key: SeriesKey::Instrument(InstrumentId::Spx),
        time_frame: TimeFrame::Min1,
        basis: PriceBasis::Trade,
        provider: Provider::Synthetic,
    }
}

fn bar(moment: i64) -> Bar {
    let price = "5990".parse().unwrap();
    Bar {
        ts: TsNs(moment),
        open: price,
        high: price,
        low: price,
        close: price,
        volume: None,
        origin: BarOrigin::Live,
        partial: false,
    }
}

#[test]
fn new_bars_reach_the_file_and_old_ones_leave_it() {
    let temp = Temp::new("new");
    let (mut store, queue) = Store::new();
    let bars = vec![bar(1), bar(2), bar(3)];
    store.hand_over(vec![Write::Bars(vec![(series(), bars)])]);
    let kept = Kept::BarsOf(InstrumentId::Spx, TimeFrame::Min1);
    store.hand_over(vec![Write::Forget(kept, TsNs(2))]);
    let (db, stored) = (temp.open(), temp.open());
    let writer = thread::spawn(move || work(db, &queue));
    until(|| stored.load(&series()).unwrap() == [bar(2), bar(3)]);
    // While the run goes on, the writer waits for more.
    store.hand_over(vec![Write::Bars(vec![(series(), vec![bar(4)])])]);
    until(|| stored.load(&series()).unwrap().len() == 3);
    drop(store);
    writer.join().unwrap();
}

/// Whoever ends the engine waits for the writer, and nobody reads the file of a run that is over.
#[test]
fn what_still_waits_at_the_end_is_not_written() {
    let temp = Temp::new("end");
    let (mut store, queue) = Store::new();
    store.hand_over(vec![Write::Bars(vec![(series(), vec![bar(1)])])]);
    drop(store);
    work(temp.open(), &queue);
    assert_eq!(temp.open().load(&series()).unwrap(), []);
}
