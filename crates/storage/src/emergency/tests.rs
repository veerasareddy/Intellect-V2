//! The file against a plain model of it, and the way of its records into the journal.

use super::file::{HEAD, LEN, framed, read};
use super::*;
use crate::journal::{Answer, CHECKPOINT_THRESHOLD, JournalError, JournalWriter};
use crate::projection::testing::{id, record, rows, trading};
use crate::rebuild::rebuild;
use intellect_core::enums::Side;
use intellect_core::event::{
    Event, ModeChanged, OrderCancelRequested, OrderCreated, OrderNotSent, OrderSubmitted,
    RiskReservationReleased,
};
use intellect_core::id::OrderId;
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::time::MonoNs;
use intellect_core::trading_types::{
    AckOutcome, CancelCause, HaltCause, NativeOrderIdentity, OrderMark, OrderPurpose, OrderState,
    OrderTerms, WorkingState,
};
use proptest::collection::vec;
use proptest::prelude::*;
use rusqlite::Connection;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

/// A fresh data directory under the system's temporary folder, removed at the end of the test.
struct Temp(DataDir);

impl Temp {
    fn new(test: &str) -> Self {
        let name = format!("intellect-emergency-{}-{test}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        Self(DataDir::open(Some(&dir)).unwrap())
    }

    fn file(&self) -> PathBuf {
        self.0.emergency_log()
    }

    fn start(&self) -> (EmergencyWriter, Receiver<Told>) {
        let (tell, told) = channel();
        let tell = move |it| {
            let _ = tell.send(it);
        };
        (EmergencyWriter::start(&self.0, tell).unwrap(), told)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.path());
    }
}

/// The next answer. The limit only turns a hang into a failure.
fn next(told: &Receiver<Told>) -> Told {
    told.recv_timeout(Duration::from_secs(60)).unwrap()
}

fn found(told: &Receiver<Told>) -> Found {
    match next(told) {
        Told::Found(found) => found,
        other => panic!("{other:?}"),
    }
}

fn laid_out(told: &Receiver<Told>) {
    let answer = next(told);
    assert!(matches!(answer, Told::LaidOut(Ok(()))), "{answer:?}");
}

fn appended(told: &Receiver<Told>, number: u64) {
    match next(told) {
        Told::Appended(of, Ok(())) => assert_eq!(of, number),
        other => panic!("{other:?}"),
    }
}

/// The file in memory. It can fail, and it keeps every write, so that a test can stop anywhere.
#[derive(Clone, Default)]
struct Memory(Arc<Mutex<Bytes>>);

#[derive(Default)]
struct Bytes {
    file: Option<Vec<u8>>,
    /// The writes since the last look: where each began, and its bytes.
    writes: Vec<(usize, Vec<u8>)>,
    /// After so many bytes more a write fails, and the sync after them.
    room: Option<usize>,
    sync_fails: bool,
    aside: Vec<Vec<u8>>,
}

impl Memory {
    fn of(bytes: &[u8]) -> Self {
        let memory = Self::default();
        locked(&memory.0).file = Some(bytes.to_vec());
        memory
    }

    fn change(&self, change: impl FnOnce(&mut Bytes)) {
        change(&mut locked(&self.0));
    }

    fn bytes(&self) -> Vec<u8> {
        locked(&self.0).file.clone().unwrap()
    }

    /// A file that is laid out, and what writes into it.
    fn laid_out() -> (Self, Log<Self>) {
        let memory = Self::default();
        let mut log = Log::new(memory.clone());
        assert!(matches!(log.read().state, FileState::Missing));
        log.lay_out().unwrap();
        memory.change(|bytes| bytes.writes.clear());
        (memory, log)
    }
}

fn failed() -> io::Error {
    io::Error::from(io::ErrorKind::StorageFull)
}

impl Disk for Memory {
    fn read(&mut self) -> io::Result<Option<(Vec<u8>, u64)>> {
        let file = locked(&self.0).file.clone();
        Ok(file.map(|file| {
            let len = file.len() as u64;
            (file, len)
        }))
    }

    fn write(&mut self, at: usize, bytes: &[u8]) -> io::Result<()> {
        let mut this = locked(&self.0);
        let can = this.room.map_or(bytes.len(), |room| room.min(bytes.len()));
        this.room = this.room.map(|room| room - can);
        put(this.file.get_or_insert_default(), at, &bytes[..can]);
        this.writes.push((at, bytes[..can].to_vec()));
        if can == bytes.len() {
            Ok(())
        } else {
            Err(failed())
        }
    }

    fn sync(&mut self) -> io::Result<()> {
        if locked(&self.0).sync_fails {
            Err(failed())
        } else {
            Ok(())
        }
    }

    fn finish(&mut self) -> io::Result<()> {
        locked(&self.0).file.as_mut().unwrap().truncate(LEN);
        Ok(())
    }

    fn set_aside(&mut self) -> io::Result<PathBuf> {
        let mut this = locked(&self.0);
        let old = this.file.take().unwrap();
        this.aside.push(old);
        Ok(PathBuf::from("aside"))
    }

    fn remove(&mut self) -> io::Result<()> {
        locked(&self.0).file = None;
        Ok(())
    }
}

fn put(file: &mut Vec<u8>, at: usize, bytes: &[u8]) {
    file.resize(file.len().max(at + bytes.len()), 0);
    file[at..at + bytes.len()].copy_from_slice(bytes);
}

fn scan(bytes: &[u8]) -> Found {
    read(bytes, bytes.len() as u64).0
}

/// A file with these records.
fn file_of(records: &[Record]) -> Vec<u8> {
    let mut file = [&HEAD[..], &framed(records).unwrap()].concat();
    file.resize(LEN, 0);
    file
}

fn order(number: u64) -> OrderId {
    OrderId::from_bytes(id(number)).unwrap()
}

fn halted() -> Event {
    Event::ModeChanged(ModeChanged::Halted(HaltCause::JournalAppendFailures))
}

fn refusal(order_id: OrderId) -> Event {
    let evidence = [("kind", EvidenceValue::Text("order".to_owned()))];
    let reason = Reason::new(ReasonCode::UnknownId, evidence);
    Event::OrderNotSent(OrderNotSent { order_id, reason })
}

fn cancel(order_id: OrderId) -> Event {
    Event::OrderCancelRequested(OrderCancelRequested {
        order_id,
        cause: CancelCause::KillSwitch,
        is_wish: false,
    })
}

/// A sell of 4 for the trade of the tests.
fn sell(order_id: OrderId) -> Event {
    Event::OrderCreated(OrderCreated {
        order_id,
        purpose: OrderPurpose::Protect(OrderMark::FillProtection),
        terms: OrderTerms {
            side: Side::Sell,
            ..trading::terms(4, 300)
        },
        identity: NativeOrderIdentity {
            native_order_id: None,
            client_ref: None,
            ..trading::created().identity
        },
        reservation: trading::usd(0),
        ..trading::created()
    })
}

fn admitted(record: &Record) -> Admitted {
    let ground = match &record.event {
        Event::ModeChanged(ModeChanged::Halted(_)) => Ground::Latches,
        Event::OrderNotSent(_) => Ground::RefusesCreate,
        Event::OrderCancelRequested(_) => Ground::CancelsEntry,
        _ => Ground::SellsWithinLong,
    };
    Admitted::new(record.clone(), ground).unwrap()
}

fn all_admitted(records: &[Record]) -> Vec<Admitted> {
    records.iter().map(admitted).collect()
}

/// Four records of four kinds and four lengths.
fn some() -> Vec<Record> {
    let events = [
        halted(),
        refusal(order(7)),
        sell(order(8)),
        cancel(order(9)),
    ];
    (1..)
        .zip(events)
        .map(|(n, event)| record(n, event))
        .collect()
}

// The bytes.

#[test]
fn a_record_is_its_length_its_checksum_and_the_fields_of_the_journal_without_the_two_numbers() {
    let record = record(1, halted());
    let bytes = framed(std::slice::from_ref(&record)).unwrap();
    let (len, rest) = bytes.split_at(4);
    let (sum, fields) = rest.split_at(4);
    assert_eq!(len, (fields.len() as u32).to_le_bytes());
    let checked = crc32c::crc32c(&[len, fields].concat());
    assert_eq!(sum, checked.to_le_bytes());

    let mut expected = record.event_id.as_bytes().to_vec();
    expected.extend(b"\x06system");
    // The type and its version, then the times 10 and -5 in the zigzag form of `postcard`.
    let number = record.event.event_type().number();
    assert!(number < 128);
    expected.extend([number as u8, 1, 20, 9]);
    expected.push(1);
    expected.extend(record.causation_id.as_ref().unwrap().as_bytes());
    expected.push(1);
    expected.extend(record.correlation_id.as_ref().unwrap().as_bytes());
    expected.extend([9; 32]);
    let payload = postcard::to_allocvec(&record.event).unwrap();
    expected.push(payload.len() as u8);
    expected.extend(payload);
    assert_eq!(fields, expected);
}

/// The crash can come after any byte of the append.
#[test]
fn an_append_that_ends_at_any_byte_leaves_its_first_records_and_never_a_later_one_alone() {
    let records = some();
    let old = record(20, halted());
    let before = file_of(std::slice::from_ref(&old));
    let start = HEAD.len() + framed(std::slice::from_ref(&old)).unwrap().len();
    let new = framed(&records).unwrap();
    let ends: Vec<_> = (0..=records.len())
        .map(|count| framed(&records[..count]).unwrap().len())
        .collect();
    for cut in 0..=new.len() {
        let mut file = before.clone();
        put(&mut file, start, &new[..cut]);
        let Found {
            records: read,
            state,
        } = scan(&file);
        // A last byte that is zero is there before it is written.
        let count = ends
            .iter()
            .filter(|end| new[cut.min(**end)..**end].iter().all(|b| *b == 0));
        let count = count.count() - 1;
        let expected = [std::slice::from_ref(&old), &records[..count]].concat();
        assert_eq!(read, expected, "at {cut}");
        let is_end = new[ends[count].min(cut)..cut].iter().all(|byte| *byte == 0);
        assert_eq!(
            matches!(state, FileState::Whole),
            is_end,
            "at {cut}: {state}"
        );
        if !is_end {
            assert!(matches!(state, FileState::Cut(at) if at == start + ends[count]));
        }
    }
}

#[test]
fn a_wrong_byte_anywhere_in_a_record_ends_the_records_before_it() {
    let records = some();
    let whole = file_of(&records);
    let first = HEAD.len() + framed(&records[..1]).unwrap().len();
    let end = HEAD.len() + framed(&records[..2]).unwrap().len();
    for at in first..end {
        for bit in [1, 0x80] {
            let mut file = whole.clone();
            file[at] ^= bit;
            let Found {
                records: read,
                state,
            } = scan(&file);
            assert_eq!(read, records[..1], "byte {at}");
            assert!(
                matches!(state, FileState::Cut(cut) if cut == first),
                "{state}"
            );
        }
    }
    // A length that became zero hides the rest, and that is no end.
    let mut file = whole.clone();
    file[first..first + 4].fill(0);
    assert!(matches!(scan(&file).state, FileState::Cut(cut) if cut == first));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// A disk writes the parts of an append in any order, and a crash can keep any of them.
    #[test]
    fn whichever_parts_of_an_append_reach_the_disk_only_its_first_records_come_back(
        size in 1_usize..90,
        kept in vec(any::<bool>(), 700),
    ) {
        let records = some();
        let new = framed(&records).unwrap();
        prop_assert!(new.len() <= size * 700);
        let mut file = file_of(&[]);
        for (part, _) in kept.iter().enumerate().filter(|(_, kept)| **kept) {
            let from = (part * size).min(new.len());
            let to = (from + size).min(new.len());
            put(&mut file, HEAD.len() + from, &new[from..to]);
        }
        let Found { records: read, state } = scan(&file);
        prop_assert!(records.starts_with(&read));
        prop_assert!(read.len() < 4 || matches!(state, FileState::Whole));
    }
}

// The file.

#[derive(Clone, Debug)]
enum Step {
    /// So many records, each with this many bytes more.
    Append(usize),
    /// The write ends after so many bytes, or the sync fails.
    FailsAt(usize, usize),
    SyncFails(usize),
    Read,
    /// The file is opened again.
    Crash,
    Reset,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        4 => (0_usize..4).prop_map(Step::Append),
        2 => (1_usize..4, 0_usize..500).prop_map(|(count, at)| Step::FailsAt(count, at)),
        1 => (1_usize..4).prop_map(Step::SyncFails),
        2 => Just(Step::Read),
        1 => Just(Step::Crash),
        1 => Just(Step::Reset),
    ]
}

/// The plain model: what was answered with "yes", and what failed after it.
#[derive(Default)]
struct Model {
    durable: Vec<Record>,
    failed: Vec<Record>,
    last: u64,
}

impl Model {
    fn new_records(&mut self, count: usize) -> Vec<Record> {
        let events = |n: u64| match n % 4 {
            0 => halted(),
            1 => refusal(order(n)),
            2 => sell(order(n)),
            _ => cancel(order(n)),
        };
        let first = self.last + 1;
        self.last += count as u64;
        (first..=self.last).map(|n| record(n, events(n))).collect()
    }

    /// All that is durable, and of the failed append nothing but its beginning.
    fn holds(&self, found: &Found) -> bool {
        let rest = found.records.strip_prefix(&self.durable[..]);
        rest.is_some_and(|rest| self.failed.starts_with(rest))
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(60))]

    #[test]
    fn the_file_holds_what_was_answered_and_at_most_the_beginning_of_what_failed_last(
        steps in vec(step(), 1..25),
    ) {
        let (memory, mut log) = Memory::laid_out();
        let mut model = Model::default();
        for step in steps {
            match step {
                Step::Append(count) => {
                    let records = model.new_records(count);
                    log.append(&records).unwrap();
                    model.durable.extend(records);
                    model.failed.clear();
                }
                Step::FailsAt(count, at) => {
                    let records = model.new_records(count);
                    memory.change(|bytes| bytes.room = Some(at));
                    let result = log.append(&records);
                    memory.change(|bytes| bytes.room = None);
                    if result.is_ok() {
                        model.durable.extend(records);
                        model.failed.clear();
                    } else {
                        model.failed = records;
                    }
                }
                Step::SyncFails(count) => {
                    model.failed = model.new_records(count);
                    memory.change(|bytes| bytes.sync_fails = true);
                    prop_assert!(log.append(&model.failed).is_err());
                    memory.change(|bytes| bytes.sync_fails = false);
                }
                Step::Read => {
                    let found = log.read();
                    prop_assert!(model.holds(&found), "{:?}", found);
                    prop_assert!(log.holds_records() || found.records.is_empty());
                }
                Step::Crash => {
                    log = Log::new(memory.clone());
                    let found = log.read();
                    prop_assert!(model.holds(&found), "{:?}", found);
                    // What was cut is laid out anew once the journal has the records.
                    if !matches!(found.state, FileState::Whole) {
                        prop_assert!(!model.failed.is_empty());
                        log.lay_out().unwrap();
                        model.durable.clear();
                    } else {
                        model.durable = found.records;
                    }
                    model.failed.clear();
                }
                Step::Reset => {
                    log.read();
                    log.lay_out().unwrap();
                    prop_assert_eq!(memory.bytes(), file_of(&[]));
                    model.durable.clear();
                    model.failed.clear();
                }
            }
            // Behind a "yes" there is nothing at all, not even of an older append.
            if model.failed.is_empty() {
                prop_assert_eq!(memory.bytes(), file_of(&model.durable));
            }
        }
    }
}

/// The replay is committed before a reset, so the records can come back or be gone, but nothing
/// else may be found, and nothing may look like a new file that is not one.
#[test]
fn a_reset_that_ends_after_any_write_leaves_the_old_records_or_a_file_that_is_not_laid_out() {
    let records = some();
    let whole = file_of(&records);
    let memory = Memory::of(&whole);
    let mut log = Log::new(memory.clone());
    log.read();
    log.lay_out().unwrap();
    let writes = locked(&memory.0).writes.clone();
    let mut file = whole.clone();
    assert_eq!(scan(&file).records, records);
    for (number, (at, bytes)) in writes.iter().enumerate() {
        // The first bytes are one write inside one sector.
        put(&mut file, *at, bytes);
        let Found {
            records: read,
            state,
        } = scan(&file);
        if number + 1 == writes.len() {
            assert!(matches!(state, FileState::Whole));
        } else {
            assert!(
                matches!(state, FileState::NotLaidOut),
                "write {number}: {state}"
            );
        }
        assert!(records.starts_with(&read));
        assert_eq!(read.is_empty(), number > 0);
    }
    assert_eq!(file, file_of(&[]));
}

#[test]
fn the_space_of_the_file_is_really_taken_at_the_first_run_and_after_a_reset() {
    let temp = Temp::new("space");
    let (writer, told) = temp.start();
    assert!(matches!(found(&told).state, FileState::Missing));
    laid_out(&told);
    let is_taken = || {
        let data = fs::metadata(temp.file()).unwrap();
        assert_eq!(data.len(), LEN as u64);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert!(
                data.blocks() * 512 >= LEN as u64,
                "{} blocks",
                data.blocks()
            );
            // The measure itself: a sparse file of the same length takes nothing.
            let sparse = temp.0.path().join("sparse");
            let file = fs::File::create(&sparse).unwrap();
            file.set_len(LEN as u64).unwrap();
            assert!(fs::metadata(&sparse).unwrap().blocks() * 512 < LEN as u64);
        }
    };
    is_taken();
    assert!(!writer.holds_records());
    writer.append(all_admitted(&some())).unwrap();
    appended(&told, 1);
    assert!(writer.holds_records());
    writer.read().unwrap();
    assert_eq!(found(&told).records, some());
    let journal = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
    writer.reset(committed(&journal, vec![])).unwrap();
    laid_out(&told);
    is_taken();
    assert!(!writer.holds_records());
    assert_eq!(fs::read(temp.file()).unwrap(), file_of(&[]));
}

#[test]
fn a_disk_without_room_at_the_first_run_is_told_and_leaves_no_part_of_a_file() {
    let memory = Memory::default();
    memory.change(|bytes| bytes.room = Some(5_000_000));
    let (tell, told) = channel();
    let writer = EmergencyWriter::start_on(memory.clone(), move |it| tell.send(it).unwrap());
    let writer = writer.unwrap();
    assert!(matches!(found(&told).state, FileState::Missing));
    let answer = next(&told);
    let Told::LaidOut(Err(error @ LayoutError::File(_))) = answer else {
        panic!("{answer:?}");
    };
    assert!(
        error
            .to_string()
            .starts_with("cannot lay out the emergency log: ")
    );
    assert!(locked(&memory.0).file.is_none());
    assert!(!writer.holds_records());

    let append = |number| {
        writer.append(all_admitted(&some())).unwrap();
        match next(&told) {
            Told::Appended(of, result) => {
                assert_eq!(of, number);
                result
            }
            other => panic!("{other:?}"),
        }
    };
    assert!(matches!(append(1), Err(AppendError::NotLaidOut)));
    // There is room again.
    memory.change(|bytes| bytes.room = None);
    let temp = Temp::new("room");
    let journal = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
    writer.reset(committed(&journal, vec![])).unwrap();
    laid_out(&told);
    append(2).unwrap();
}

#[test]
fn a_full_file_is_a_failed_append_that_changes_nothing() {
    let (memory, mut log) = Memory::laid_out();
    let one = record(1, halted());
    let size = framed(std::slice::from_ref(&one)).unwrap().len();
    let count = (LEN - HEAD.len()) / size;
    let many = vec![one.clone(); count - 1];
    log.append(&many).unwrap();
    let before = memory.bytes();
    let error = log.append(&[one.clone(), one.clone()]).unwrap_err();
    assert!(matches!(error, AppendError::Full), "{error}");
    assert_eq!(error.to_string(), "the emergency log is full");
    assert_eq!(memory.bytes(), before);
    // One still fits, and the file is right up to its last bytes.
    log.append(std::slice::from_ref(&one)).unwrap();
    assert!(matches!(log.append(&[one]), Err(AppendError::Full)));
    let Found { records, state } = log.read();
    assert!(matches!(state, FileState::Whole), "{state}");
    assert_eq!(records.len(), count);
}

#[test]
fn a_record_that_was_appended_after_the_last_read_is_not_laid_over() {
    let (memory, mut log) = Memory::laid_out();
    log.read();
    log.append(&some()).unwrap();
    let error = log.lay_out().unwrap_err();
    assert!(matches!(error, LayoutError::NewRecords), "{error}");
    assert_eq!(memory.bytes(), file_of(&some()));
    log.read();
    log.lay_out().unwrap();
    assert_eq!(memory.bytes(), file_of(&[]));
}

/// What the start finds in a file, and what a reset leaves of it.
fn start_with(test: &str, bytes: &[u8]) -> (Found, Vec<PathBuf>) {
    let temp = Temp::new(test);
    fs::write(temp.file(), bytes).unwrap();
    let (writer, told) = temp.start();
    let found = found(&told);
    let is_new = matches!(found.state, FileState::NotLaidOut) && found.records.is_empty();
    if is_new {
        laid_out(&told);
    } else {
        // Without the journal nothing is lost.
        writer.append(all_admitted(&some())).unwrap();
        let answer = next(&told);
        let is_whole = matches!(found.state, FileState::Whole);
        assert_eq!(matches!(answer, Told::Appended(1, Ok(()))), is_whole);
        if !is_whole {
            assert_eq!(fs::read(temp.file()).unwrap(), bytes);
        }
        writer.read().unwrap();
        next(&told);
        let journal = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
        writer.reset(committed(&journal, vec![])).unwrap();
        laid_out(&told);
    }
    assert_eq!(fs::read(temp.file()).unwrap(), file_of(&[]));
    let names = fs::read_dir(temp.0.path()).unwrap();
    let names = names.map(|entry| entry.unwrap().path());
    let aside: Vec<_> = names
        .filter(|path| path.to_string_lossy().contains("unread"))
        .collect();
    for path in &aside {
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
    let aside = aside
        .iter()
        .map(|path| PathBuf::from(path.file_name().unwrap()));
    (found, aside.collect())
}

#[test]
fn a_file_that_is_not_as_it_should_be_has_an_answer_of_its_own_and_loses_no_record_in_silence() {
    let records = some();
    let whole = file_of(&records);
    let two = HEAD.len() + framed(&records[..2]).unwrap().len();
    let kept = PathBuf::from("emergency.log.unread-1");

    let (found, aside) = start_with("whole", &whole);
    assert!(matches!(found.state, FileState::Whole), "{}", found.state);
    assert_eq!((found.records, aside.len()), (records.clone(), 0));

    // A length of zero, or zeros of the full length.
    for (test, len) in [("empty", 0), ("zeros", LEN), ("part", 5000)] {
        let (found, aside) = start_with(test, &vec![0; len]);
        assert!(
            matches!(found.state, FileState::NotLaidOut),
            "{}",
            found.state
        );
        assert_eq!((found.records.len(), aside.len()), (0, 0));
    }
    // Zeros only where the file says what it is: every record is still found.
    let mut blank = whole.clone();
    blank[..HEAD.len()].fill(0);
    let (found, aside) = start_with("blank", &blank);
    assert!(
        matches!(found.state, FileState::NotLaidOut),
        "{}",
        found.state
    );
    assert_eq!((found.records, aside.len()), (records.clone(), 0));

    // Cut off inside the third record, behind the records, and longer than it should be.
    let longer = [&whole[..], &[7; 9]].concat();
    for (test, bytes, count) in [
        ("short", &whole[..two + 11], 2),
        ("shorter", &whole[..LEN - 1], 4),
        ("longer", &longer[..], 4),
    ] {
        let (found, aside) = start_with(test, bytes);
        let len = bytes.len() as u64;
        assert!(matches!(found.state, FileState::WrongLength(of) if of == len));
        // Bytes are missing or too many, and nobody knows what stood in their place.
        let expected = (&records[..count], vec![kept.clone()]);
        assert_eq!((&found.records[..], aside), expected);
    }
    let (found, _) = start_with("head", &whole[..7]);
    assert!(
        matches!(found.state, FileState::WrongLength(7)),
        "{}",
        found.state
    );

    let mut wrong = whole.clone();
    wrong[two + 20] ^= 4;
    let (found, aside) = start_with("wrong", &wrong);
    let message =
        format!("the emergency log is cut at byte {two}: what follows is no whole record");
    assert_eq!(found.state.to_string(), message);
    // One good record stands behind the damage, so the whole file is kept (ADR-0057).
    let expected = (&records[..2], vec![kept.clone()]);
    assert_eq!((&found.records[..], aside), expected);

    // Another version of the format, and what is no emergency log at all.
    let mut other = whole.clone();
    other[HEAD.len() - 1] = 2;
    for (test, bytes) in [("other", &other[..]), ("text", &[b'x'; 300][..])] {
        let (found, aside) = start_with(test, bytes);
        assert!(
            matches!(found.state, FileState::OtherFormat),
            "{}",
            found.state
        );
        assert_eq!((found.records.len(), aside), (0, vec![kept.clone()]));
    }

    // A record of a later build: its checksum is right, and its type is not known.
    let mut fields = framed(&records[2..3]).unwrap().split_off(8);
    // Behind the id and the text `system` of the stream.
    fields[23] = 127;
    let len = (fields.len() as u32).to_le_bytes();
    let sum = crc32c::crc32c(&[&len, &fields[..]].concat());
    let mut later = whole.clone();
    put(
        &mut later,
        two,
        &[&len, &sum.to_le_bytes(), &fields[..]].concat(),
    );
    let (found, aside) = start_with("later", &later);
    assert!(matches!(found.state, FileState::UnknownRecord(at, _) if at == two));
    assert_eq!((&found.records[..], aside), (&records[..2], vec![kept]));
}

/// A folder of that name cannot be read as a file.
#[test]
fn a_file_that_cannot_be_read_is_told_and_gets_another_name_that_is_free() {
    let temp = Temp::new("unreadable");
    fs::create_dir(temp.file()).unwrap();
    fs::write(temp.file().with_extension("log.unread-1"), "older").unwrap();
    let (writer, told) = temp.start();
    let found = found(&told);
    assert!(
        matches!(found.state, FileState::NotRead(_)),
        "{}",
        found.state
    );
    assert!(writer.holds_records());
    let journal = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
    writer.reset(committed(&journal, vec![])).unwrap();
    laid_out(&told);
    assert!(temp.file().with_extension("log.unread-2").is_dir());
    let older = fs::read(temp.file().with_extension("log.unread-1")).unwrap();
    assert_eq!(older, b"older");
}

// The thread.

#[test]
fn nobody_waits_for_the_file_and_after_an_answer_is_given_up_nothing_is_taken_until_all_came() {
    let (memory, _) = Memory::laid_out();
    let (tell, told) = channel();
    let tell = move |it| {
        let _ = tell.send(it);
    };
    let writer = EmergencyWriter::start_on(memory.clone(), tell).unwrap();
    found(&told);
    // Without an open answer there is nothing to give up.
    assert!(!writer.give_up());
    let records = some();
    let part = |from: usize| all_admitted(&records[from..from + 1]);
    {
        // The disk stands still as long as this lock is held.
        let _held = memory.0.lock().unwrap();
        assert_eq!(writer.append(part(0)), Ok(1));
        assert_eq!(writer.append(part(1)), Ok(2));
        assert!(writer.is_outstanding());
        assert!(writer.give_up());
        assert_eq!(writer.append(part(2)), Err(NotTaken::Overdue));
        assert!(told.try_recv().is_err());
    }
    appended(&told, 1);
    appended(&told, 2);
    assert!(!writer.is_outstanding());
    assert_eq!(writer.append(part(3)), Ok(3));
    appended(&told, 3);
    // The two that were given up are in the file all the same.
    writer.read().unwrap();
    let expected = [&records[..2], &records[3..]].concat();
    assert_eq!(found(&told).records, expected);
}

#[test]
fn an_append_takes_the_latch_only_as_its_first_record() {
    let (memory, _) = Memory::laid_out();
    let (tell, told) = channel();
    let tell = move |it| {
        let _ = tell.send(it);
    };
    let writer = EmergencyWriter::start_on(memory.clone(), tell).unwrap();
    found(&told);
    let mut records = some();
    records.swap(0, 1);
    let error = writer.append(all_admitted(&records)).unwrap_err();
    assert_eq!(error, NotTaken::LatchNotFirst);
    assert_eq!(writer.append(all_admitted(&some())), Ok(1));
    appended(&told, 1);
    assert_eq!(memory.bytes(), file_of(&some()));
}

#[test]
fn a_thread_that_has_ended_takes_nothing() {
    let (memory, _) = Memory::laid_out();
    let writer = EmergencyWriter::start_on(memory, |_| panic!("a listener panics in this test"));
    let writer = writer.unwrap();
    let mut refused = Ok(1);
    for _ in 0..6000 {
        refused = writer.append(vec![]);
        if refused.is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(refused, Err(NotTaken::Stopped));
}

// The replay.

/// Waits for the replay of these records.
fn replayed(journal: &JournalWriter, records: Vec<Record>) -> Result<Replayed, JournalError> {
    let (done, answer) = channel();
    let done = move |replayed| done.send(replayed).unwrap();
    journal.replay(records, done)?;
    match answer.recv() {
        Ok(replayed) => Ok(replayed),
        Err(_) => Err(journal.shutdown().unwrap_err()),
    }
}

fn committed(journal: &JournalWriter, records: Vec<Record>) -> Replayed {
    replayed(journal, records).unwrap()
}

/// What the journal has before it fails: a trade and its entry order, which was sent.
fn before() -> Vec<Record> {
    let order_id = trading::order_id();
    vec![
        record(
            1,
            Event::TradePlanned(trading::external(trading::trade_id())),
        ),
        record(2, Event::OrderCreated(trading::created())),
        record(3, Event::OrderSubmitted(OrderSubmitted { order_id })),
    ]
}

const TABLES: &str = "SELECT name FROM sqlite_schema WHERE type = 'table' \
                      AND name NOT GLOB 'sqlite_*' ORDER BY name";

/// Every row of every table.
fn tables(dir: &DataDir) -> Vec<Vec<String>> {
    let db = Connection::open(dir.intellect_db()).unwrap();
    let mut names = db.prepare(TABLES).unwrap();
    let names = names.query_map([], |row| row.get::<_, String>(0)).unwrap();
    names.map(|name| rows(&db, &name.unwrap())).collect()
}

fn one(dir: &DataDir, sql: &str) -> String {
    let db = Connection::open(dir.intellect_db()).unwrap();
    db.query_row(sql, [], |row| row.get(0)).unwrap()
}

const HALTS: &str = "SELECT ifnull(halt_causes_json, 'none') FROM mode_state";
const ORDERS: &str = "SELECT group_concat(substr(order_id, -2) || ' ' || state, ', ') \
                      FROM (SELECT * FROM orders ORDER BY order_id)";
const NUMBERS: &str = "SELECT group_concat(seq || ':' || stream_seq || ':' || ts_ns, ' ') \
                       FROM (SELECT * FROM journal ORDER BY seq)";

fn journal_with(temp: &Temp, records: Vec<Record>) -> JournalWriter {
    let journal = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
    let seqs = journal.hand_over(records).unwrap();
    journal.wait_durable(seqs.end - 1).unwrap();
    journal
}

/// The rows give the same tables again, so the journal stays the truth.
fn assert_rebuilds(temp: &Temp) {
    let folder = temp.0.path().join("new");
    fs::create_dir(&folder).unwrap();
    let rebuilt = rebuild(&temp.0, &folder).unwrap();
    for table in &rebuilt.tables {
        assert!(table.are_equal(), "{}", table.table);
    }
    fs::remove_dir_all(folder).unwrap();
}

/// One start: it reads the file and replays it. `stops` is how far it comes.
fn start(temp: &Temp, stops: usize) {
    let (writer, told) = temp.start();
    let found = found(&told);
    let is_new = matches!(found.state, FileState::Missing | FileState::NotLaidOut)
        && found.records.is_empty();
    if is_new {
        laid_out(&told);
    }
    if stops == 0 {
        return;
    }
    let journal = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
    let committed = committed(&journal, found.records);
    journal.shutdown().unwrap();
    if stops == 1 {
        return;
    }
    writer.reset(committed).unwrap();
    laid_out(&told);
}

#[test]
fn an_end_at_any_point_and_a_second_replay_give_the_same_tables_byte_for_byte() {
    let mut records = some();
    // The latch, the refusal of an order that the journal does not have, a sell, a cancel.
    records[3] = record(24, cancel(trading::order_id()));
    let mut all = Vec::new();
    for (test, stops) in [
        ("straight", vec![2]),
        ("before-commit", vec![0, 2]),
        ("before-reset", vec![1, 2]),
        ("again-and-again", vec![1, 1, 0, 1, 2, 2]),
    ] {
        let temp = Temp::new(test);
        drop(journal_with(&temp, vec![]));
        // The order works, so its cancel shows.
        let works = AckOutcome::Works(WorkingState::Acked);
        let works = trading::acked(works, trading::terms(10, 400), "1840023391", 4_000);
        drop(journal_with(
            &temp,
            [before(), vec![record(4, works)]].concat(),
        ));
        for (n, record) in (20..).zip(&mut records) {
            record.event_id = self::record(n, halted()).event_id;
        }
        fs::write(temp.file(), file_of(&records)).unwrap();
        stops.iter().for_each(|stops| start(&temp, *stops));
        assert_eq!(fs::read(temp.file()).unwrap(), file_of(&[]));
        assert_rebuilds(&temp);
        all.push(tables(&temp.0));

        // In the order of the file, behind the last row, with their own times.
        let numbers = "1:1:10 2:2:20 3:3:30 4:4:40 5:5:10 6:6:20 7:7:30 8:8:240";
        assert_eq!(one(&temp.0, NUMBERS), numbers);
        assert_eq!(one(&temp.0, ORDERS), "08 CREATED, 21 CANCEL_PENDING");
        let halts = r#"[{"cause":"journal_append_failures","ts_ns":10}]"#;
        assert_eq!(one(&temp.0, HALTS), halts);
    }
    assert!(all.iter().all(|tables| *tables == all[0]));
}

#[test]
fn a_record_that_is_there_gives_its_seq_and_takes_effect_no_second_time() {
    let temp = Temp::new("known");
    let journal = journal_with(&temp, before());
    let latch = record(20, halted());
    let sold = record(21, sell(order(8)));
    let first = committed(&journal, vec![latch.clone(), sold.clone()]);
    assert_eq!(first.seqs(), [4, 5]);
    assert_eq!(journal.durable_seq(), 5);
    // The Resume releases the latch, and the order goes on.
    let resume = record(22, Event::ModeChanged(ModeChanged::Resume));
    let order_id = order(8);
    let sent = record(23, Event::OrderSubmitted(OrderSubmitted { order_id }));
    assert_eq!(journal.hand_over(vec![resume, sent]).unwrap(), 6..8);
    journal.wait_durable(7).unwrap();
    let before = tables(&temp.0);

    let again = committed(&journal, vec![sold.clone(), latch.clone(), latch.clone()]);
    assert_eq!(again.seqs(), [5, 4, 4]);
    assert_eq!(tables(&temp.0), before);
    assert_eq!(one(&temp.0, HALTS), "none");
    assert_eq!(one(&temp.0, ORDERS), "08 SUBMITTING, 21 SUBMITTING");

    // One that is new between two that are known, twice in the same replay.
    let new = record(24, cancel(trading::order_id()));
    let mixed = committed(&journal, vec![latch, new.clone(), sold, new]);
    assert_eq!(mixed.seqs(), [4, 8, 5, 8]);
    assert_eq!(journal.append(record(25, halted())).unwrap(), 9);
    journal.shutdown().unwrap();
    assert_rebuilds(&temp);
}

/// The append failed or was given up, so nothing was sent, but the record is whole in the file.
#[test]
fn a_create_that_was_never_answered_comes_back_and_is_never_shown_as_sent() {
    for (test, is_refused, expected) in [
        ("alone", false, "08 CREATED, 21 SUBMITTING"),
        ("refused", true, "08 NOT_SENT, 21 SUBMITTING"),
    ] {
        let temp = Temp::new(test);
        let journal = journal_with(&temp, before());
        let (memory, mut log) = Memory::laid_out();
        let created = record(20, sell(order(8)));
        memory.change(|bytes| bytes.sync_fails = true);
        log.append(std::slice::from_ref(&created)).unwrap_err();
        memory.change(|bytes| bytes.sync_fails = false);
        let file = log.read().records;
        assert_eq!(file, [created]);

        let refused = record(21, refusal(order(8)));
        let memory = if is_refused { vec![refused] } else { vec![] };
        let resume = record(22, Event::ModeChanged(ModeChanged::Resume));
        committed(&journal, at_resume(file, memory, resume));
        assert_eq!(one(&temp.0, ORDERS), expected);
        let sent = "SELECT count(*) || '' FROM journal WHERE type = \
                    (SELECT type FROM journal WHERE seq = 3)";
        assert_eq!(one(&temp.0, sent), "1");
        journal.shutdown().unwrap();
        assert_rebuilds(&temp);
    }
}

/// The commit fails, the emergency log takes over, and the owner resumes.
#[test]
fn after_a_failed_commit_the_records_of_the_file_and_of_the_memory_are_in_the_journal_once() {
    let temp = Temp::new("resume");
    let (tell, answers) = channel();
    let tell = move |answer| {
        let _ = tell.send(answer);
    };
    let journal = JournalWriter::start_telling(&temp.0, CHECKPOINT_THRESHOLD, tell).unwrap();
    journal.hand_over(before()).unwrap();
    assert!(matches!(answers.recv().unwrap(), Answer::Durable(3)));
    let (writer, told) = temp.start();
    found(&told);
    laid_out(&told);

    // The second record has the id of the first, so the create is not stored either.
    let withdrawn = record(10, sell(order(7)));
    let wrong = record(10, halted());
    journal.hand_over(vec![withdrawn, wrong]).unwrap();
    let answer = answers.recv().unwrap();
    assert!(
        matches!(answer, Answer::Failed { durable_seq: 3, .. }),
        "{answer:?}"
    );

    let order_id = order(7);
    let released = RiskReservationReleased { order_id };
    let latch = record(11, halted());
    let refused = record(12, refusal(order_id));
    let released = record(13, Event::RiskReservationReleased(released));
    let works = AckOutcome::Works(WorkingState::Acked);
    let works = trading::acked(works, trading::terms(10, 400), "1840023391", 4_000);
    let acked = record(14, works);
    let canceled = record(15, cancel(trading::order_id()));
    let watchdog = record(16, halted());
    writer
        .append(all_admitted(&[latch.clone(), refused.clone()]))
        .unwrap();
    writer.append(vec![admitted(&canceled)]).unwrap();
    writer.append(vec![admitted(&watchdog)]).unwrap();
    (1..=3).for_each(|number| appended(&told, number));
    assert!(matches!(
        journal.append(acked.clone()),
        Err(JournalError::Commit(_))
    ));

    writer.read().unwrap();
    let file = found(&told).records;
    let memory = vec![latch, refused, released, acked, canceled];
    let resume = record(17, Event::ModeChanged(ModeChanged::Resume));
    let all = at_resume(file, memory.clone(), resume.clone());
    assert_eq!(all, [&memory[..], &[watchdog, resume]].concat());
    let replayed = committed(&journal, all);
    assert_eq!(replayed.seqs(), (4..11).collect::<Vec<_>>());
    writer.reset(replayed).unwrap();
    laid_out(&told);

    let numbers = "1:1:10 2:2:20 3:3:30 4:4:110 5:5:120 6:6:130 7:7:140 8:8:150 9:9:160 10:10:170";
    assert_eq!(one(&temp.0, NUMBERS), numbers);
    assert_eq!(one(&temp.0, HALTS), "none");
    assert_eq!(one(&temp.0, ORDERS), "21 CANCEL_PENDING");
    // The same writer goes on.
    assert_eq!(journal.append(record(18, halted())).unwrap(), 11);
    assert!(matches!(answers.recv().unwrap(), Answer::Durable(11)));
    journal.shutdown().unwrap();
    assert_rebuilds(&temp);
}

#[test]
fn a_replay_that_fails_stores_nothing_and_the_next_one_can_still_come() {
    let temp = Temp::new("fails");
    let journal = journal_with(&temp, before());
    let before = tables(&temp.0);
    // The second one is a cancel of an order that nobody knows.
    let records = vec![record(20, halted()), record(21, cancel(order(9)))];
    let (done, answer) = channel::<Replayed>();
    journal
        .replay(records, move |replayed| done.send(replayed).unwrap())
        .unwrap();
    assert!(answer.recv().is_err());
    let error = journal.wait_durable(4).unwrap_err();
    assert!(error.to_string().contains("there is no order"), "{error}");
    assert_eq!(tables(&temp.0), before);
    assert!(matches!(
        journal.append(record(22, halted())),
        Err(JournalError::Commit(_))
    ));

    assert_eq!(committed(&journal, vec![record(20, halted())]).seqs(), [4]);
    assert_eq!(journal.durable_seq(), 4);
    assert_eq!(journal.append(record(22, halted())).unwrap(), 5);
    journal.shutdown().unwrap();
    let error = journal.replay(vec![], drop).unwrap_err();
    assert!(matches!(error, JournalError::Stopped));
}

#[test]
fn a_sample_day_writes_no_byte_into_the_file_of_the_owner() {
    let owner = Temp::new("owner");
    let sample = Temp::new("sample");
    fs::write(owner.file(), file_of(&some())).unwrap();
    let seen = || {
        let data = fs::metadata(owner.file()).unwrap();
        (fs::read(owner.file()).unwrap(), data.modified().unwrap())
    };
    let before = seen();
    let journal = journal_with(&sample, self::before());
    let (writer, told) = sample.start();
    found(&told);
    laid_out(&told);
    writer.append(all_admitted(&some())).unwrap();
    appended(&told, 1);
    writer.read().unwrap();
    found(&told);
    writer.reset(committed(&journal, vec![])).unwrap();
    laid_out(&told);
    assert_eq!(seen(), before);
    let names = |path: &Path| fs::read_dir(path).unwrap().count();
    assert_eq!(names(owner.0.path()), 1);
}

#[derive(Clone, Debug)]
enum Turn {
    /// So many records into the journal, and then so many into the emergency log.
    Run(usize, usize),
    /// A start that comes so far.
    Start(usize),
    /// A Resume in the same process.
    Resume,
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// The plain model is two lists: what the journal has, and what only the file has.
    #[test]
    fn whatever_ends_a_run_each_record_is_in_the_journal_once_and_in_its_place(
        turns in vec(
            prop_oneof![
                3 => (0_usize..3, 0_usize..4).prop_map(|(a, b)| Turn::Run(a, b)),
                3 => (0_usize..3).prop_map(Turn::Start),
                1 => Just(Turn::Resume),
            ],
            1..9,
        ),
    ) {
        let temp = Temp::new("random");
        let (mut in_journal, mut in_file) = (Vec::<Record>::new(), Vec::<Record>::new());
        let mut last = 0;
        let mut new = |count: usize| -> Vec<Record> {
            let first = last + 1;
            last += count as u64;
            (first..=last).map(|n| record(n, halted())).collect()
        };
        // What the file has is in the journal too, once a replay is committed.
        let replay = |in_journal: &mut Vec<Record>, in_file: &[Record]| {
            let missing = in_file.iter().filter(|it| !in_journal.contains(it)).cloned();
            let missing: Vec<_> = missing.collect();
            in_journal.extend(missing);
        };
        start(&temp, 2);
        for turn in turns {
            match turn {
                Turn::Run(count, others) => {
                    let journal = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
                    let records = new(count);
                    journal.hand_over(records.clone()).unwrap();
                    journal.shutdown().unwrap();
                    in_journal.extend(records);
                    let (writer, told) = temp.start();
                    prop_assert_eq!(&found(&told).records, &in_file);
                    let one_each = new(others);
                    for (number, record) in (1..).zip(&one_each) {
                        writer.append(vec![admitted(record)]).unwrap();
                        appended(&told, number);
                    }
                    in_file.extend(one_each);
                }
                Turn::Start(stops) => {
                    start(&temp, stops);
                    if stops > 0 {
                        replay(&mut in_journal, &in_file);
                    }
                    if stops > 1 {
                        in_file.clear();
                    }
                }
                Turn::Resume => {
                    let journal = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
                    let (writer, told) = temp.start();
                    let file = found(&told).records;
                    let resume = new(1).remove(0);
                    let committed = committed(&journal, at_resume(file, vec![], resume.clone()));
                    writer.reset(committed).unwrap();
                    laid_out(&told);
                    in_file.push(resume);
                    replay(&mut in_journal, &in_file);
                    in_file.clear();
                }
            }
            let db = Connection::open(temp.0.intellect_db()).unwrap();
            let mut ids = db.prepare("SELECT event_id FROM journal ORDER BY seq").unwrap();
            let ids = ids.query_map([], |row| row.get::<_, [u8; 16]>(0)).unwrap();
            let ids: Vec<_> = ids.map(Result::unwrap).collect();
            let expected: Vec<_> = in_journal.iter().map(|it| *it.event_id.as_bytes()).collect();
            prop_assert_eq!(ids, expected);
        }
        // Each latch took effect once.
        let halts = "SELECT ifnull((SELECT json_array_length(halt_causes_json) \
                     FROM mode_state), 0) || ''";
        prop_assert_eq!(one(&temp.0, halts), in_journal.len().to_string());
        assert_rebuilds(&temp);
    }
}

// The order of a Resume.

#[test]
fn a_record_that_only_the_file_has_stands_before_what_followed_it_there() {
    let at = |number: u64, mono_ns| Record {
        mono_ns: MonoNs(mono_ns),
        ..record(number, halted())
    };
    // The file: a create that was withdrawn, its refusal, and a latch of the watchdog.
    let (create, refusal, latch) = (at(1, 50), at(2, 60), at(3, 75));
    let (early, same, late) = (at(4, 40), at(5, 50), at(6, 80));
    let resume = at(9, 90);
    let file = vec![create.clone(), refusal.clone(), latch.clone()];
    let memory = vec![early.clone(), same.clone(), refusal.clone(), late.clone()];
    let expected = [
        early.clone(),
        same.clone(),
        create.clone(),
        refusal.clone(),
        latch,
        late,
        resume.clone(),
    ];
    assert_eq!(at_resume(file, memory, resume.clone()), expected);

    // Its time is that of another run. The refusal still comes behind it.
    let create = at(1, 9_999);
    let all = at_resume(
        vec![create.clone(), refusal.clone()],
        vec![early.clone(), refusal.clone()],
        resume.clone(),
    );
    assert_eq!(all, [early, create, refusal, resume.clone()]);
    assert_eq!(at_resume(vec![], vec![], resume.clone()), [resume]);
}

/// A step of the core gives all its records one time. The order comes last in it, so what it stands
/// on is in the journal first, and its refusal comes behind it.
#[test]
fn an_order_that_only_the_file_has_stands_behind_the_rest_of_its_step() {
    let at = |number, event| Record {
        mono_ns: MonoNs(500),
        ..record(number, event)
    };
    let resume = record(90, Event::ModeChanged(ModeChanged::Resume));
    let fill = trading::order_fill(OrderState::Filled, 10, Some(trading::px(400)), 0);
    let bought = trading::filled(trading::bought(trading::exec("E1", 1), 10, 400), fill);
    let planned = trading::external(trading::trade_id());
    for (test, stored, premise) in [
        ("step-fill", before(), Event::ExecutionConfirmed(bought)),
        ("step-trade", vec![], Event::TradePlanned(planned)),
    ] {
        for is_refused in [false, true] {
            let temp = Temp::new(test);
            let journal = journal_with(&temp, stored.clone());
            let (premise, sell) = (at(20, premise.clone()), at(21, sell(order(8))));
            let refused = is_refused.then(|| at(22, refusal(order(8))));
            let memory: Vec<_> = [premise.clone()]
                .into_iter()
                .chain(refused.clone())
                .collect();
            let all = at_resume(vec![sell.clone()], memory, resume.clone());
            let made = [premise, sell].into_iter().chain(refused);
            assert_eq!(all, made.chain([resume.clone()]).collect::<Vec<_>>());
            committed(&journal, all);
            journal.shutdown().unwrap();
            assert_rebuilds(&temp);
        }
    }
}

/// The latch stands in front of the create in the file, and in a played run all of it has one time.
/// With the refusal in front of its create the next start would take the sell for an open one.
#[test]
fn t_fsm_299_a_refusal_stands_behind_its_create_also_when_a_latch_is_in_front_of_both() {
    let at = |number, event| Record {
        mono_ns: MonoNs(500),
        ..record(number, event)
    };
    let resume = record(90, Event::ModeChanged(ModeChanged::Resume));
    let (latch, sell) = (at(20, halted()), at(21, sell(order(8))));
    let refused = at(22, refusal(order(8)));
    let file = vec![latch.clone(), sell.clone()];
    let all = at_resume(file, vec![refused.clone()], resume.clone());
    assert_eq!(all, [latch, sell, refused, resume]);
}

proptest! {
    /// Each record was made at its number, and either side has any part of them.
    #[test]
    fn the_order_of_a_resume_is_that_in_which_all_were_made(
        places in vec(1_u8..4, 0..30),
    ) {
        let made: Vec<_> = (1_u64..)
            .zip(&places)
            .map(|(n, _)| Record { mono_ns: MonoNs(n as i64), ..record(n, halted()) })
            .collect();
        let part = |bit: u8| -> Vec<Record> {
            let both = made.iter().zip(&places);
            both.filter(|(_, place)| *place & bit != 0).map(|(it, _)| it.clone()).collect()
        };
        let resume = record(99, Event::ModeChanged(ModeChanged::Resume));
        let all = at_resume(part(1), part(2), resume.clone());
        prop_assert_eq!(all, [&made[..], &[resume]].concat());
    }
}
