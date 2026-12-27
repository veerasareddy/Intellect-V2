//! The bytes of `emergency.log`: 16 bytes that say what the file is, then the records one behind the
//! other, then zeros up to its full length.
//!
//! Each record is its length, the `crc32c` over that length and the record, and the record. Behind
//! the last one there are only zeros, so a length of zero is the end. Nothing else can ever stand
//! behind it: the whole file is laid out anew after a replay, and an append that follows a failed one
//! writes over all that the failed one can have left.

use crate::copy::sync_name;
use crate::journal::{RecordError, Row};
use intellect_core::event::Record;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;

/// The size of the file (10 §2).
pub(super) const LEN: usize = 16 * 1024 * 1024;

/// The first bytes of a file that is laid out. The last of them is the version of this format.
pub(super) const HEAD: [u8; 16] = *b"INTELLECT-EMG\0\0\x01";

/// The length and the checksum before each record.
const FRAME: usize = 8;

/// The file is laid out in parts of this size.
const PART: usize = 1024 * 1024;

/// The journal's fields of a record. It has no `seq` and no `stream_seq` yet: the replay gives both.
#[derive(Serialize, Deserialize)]
struct Fields<'a> {
    event_id: [u8; 16],
    stream: &'a str,
    event_type: u16,
    schema_version: u16,
    ts_ns: i64,
    mono_ns: i64,
    causation_id: Option<[u8; 16]>,
    correlation_id: Option<[u8; 16]>,
    idempotency_key: [u8; 32],
    payload: &'a [u8],
}

/// Every record with its frame, in their order.
pub(super) fn framed(records: &[Record]) -> Result<Vec<u8>, postcard::Error> {
    let mut bytes = Vec::new();
    for record in records {
        let event_type = record.event.event_type();
        let fields = Fields {
            event_id: *record.event_id.as_bytes(),
            stream: &record.stream.full_text(),
            event_type: event_type.number(),
            schema_version: event_type.schema_version(),
            ts_ns: record.ts_ns.0,
            mono_ns: record.mono_ns.0,
            causation_id: record.causation_id.as_ref().map(|id| *id.as_bytes()),
            correlation_id: record.correlation_id.as_ref().map(|id| *id.as_bytes()),
            idempotency_key: *record.idempotency_key.as_bytes(),
            payload: &postcard::to_allocvec(&record.event)?,
        };
        let fields = postcard::to_allocvec(&fields)?;
        let len = u32::try_from(fields.len()).map_err(|_| postcard::Error::SerializeBufferFull)?;
        let len = len.to_le_bytes();
        bytes.extend(len);
        bytes.extend(checksum(len, &fields).to_le_bytes());
        bytes.extend(fields);
    }
    Ok(bytes)
}

fn checksum(len: [u8; 4], fields: &[u8]) -> u32 {
    crc32c::crc32c_append(crc32c::crc32c(&len), fields)
}

fn record(fields: &[u8]) -> Result<Record, RecordError> {
    let (fields, rest) = postcard::take_from_bytes::<Fields>(fields)?;
    if !rest.is_empty() {
        return Err(RecordError::LeftOver(rest.len()));
    }
    Row {
        seq: 0,
        event_id: &fields.event_id,
        stream: fields.stream,
        stream_seq: 0,
        event_type: fields.event_type,
        schema_version: fields.schema_version,
        ts_ns: fields.ts_ns,
        mono_ns: fields.mono_ns,
        causation_id: fields.causation_id.as_ref(),
        correlation_id: fields.correlation_id.as_ref(),
        idempotency_key: &fields.idempotency_key,
        payload: fields.payload,
    }
    .record()
}

/// What the file held when it was read.
#[derive(Debug)]
pub struct Found {
    /// Every record up to the end or to the first fault, in the order of the file.
    pub records: Vec<Record>,
    pub state: FileState,
}

/// How the file was found. Only the first two are as they should be.
#[derive(Debug)]
pub enum FileState {
    /// It has its full length and is right up to its end.
    Whole,
    /// There is no file: the first run.
    Missing,
    /// It has zeros where a file that is laid out says what it is. A crash while it was laid out
    /// leaves this, and then no record is lost: that happens only when the journal has them all.
    NotLaidOut,
    /// It has this many bytes. A record behind its end is lost.
    WrongLength(u64),
    /// At this byte stands something that is no whole record. What follows is not read. After a
    /// crash it is an append that was never answered, so its command was never sent.
    Cut(usize),
    /// The record at this byte is as it was written, and this build cannot read it.
    UnknownRecord(usize, RecordError),
    /// Its first bytes are not those of this format, so no record was read.
    OtherFormat,
    /// The system did not give its bytes.
    NotRead(io::Error),
}

impl FileState {
    /// It can hold a good record that was not read, so it is not written over. Behind a damaged
    /// place whole records can still stand (10 §2, ADR-0057).
    fn is_kept(&self) -> bool {
        !matches!(self, Self::Whole | Self::Missing | Self::NotLaidOut)
    }
}

impl fmt::Display for FileState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Whole => f.write_str("the emergency log is whole"),
            Self::Missing => f.write_str("there is no emergency log yet"),
            Self::NotLaidOut => f.write_str("the emergency log was not laid out to its end"),
            Self::WrongLength(len) => {
                write!(f, "the emergency log has {len} bytes instead of {LEN}")
            }
            Self::Cut(at) => write!(
                f,
                "the emergency log is cut at byte {at}: what follows is no whole record"
            ),
            Self::UnknownRecord(at, error) => write!(
                f,
                "this build cannot read the record at byte {at} of the emergency log: {error}"
            ),
            Self::OtherFormat => f.write_str("the emergency log has a format of another build"),
            Self::NotRead(error) => write!(f, "the emergency log cannot be read: {error}"),
        }
    }
}

/// Why the records stop.
enum Stop {
    End,
    Cut,
    Unknown(RecordError),
}

/// Reads the bytes of a file of `len` bytes. The second value is the end of the last record.
pub(super) fn read(bytes: &[u8], len: u64) -> (Found, usize) {
    let head = bytes.get(..HEAD.len()).unwrap_or(bytes);
    let is_blank = is_zero(head);
    if !is_blank && head != HEAD {
        let state = if head.len() < HEAD.len() {
            FileState::WrongLength(len)
        } else {
            FileState::OtherFormat
        };
        let records = Vec::new();
        return (Found { records, state }, HEAD.len());
    }
    let mut records = Vec::new();
    let mut at = HEAD.len();
    let stop = loop {
        match next(bytes.get(at..).unwrap_or_default()) {
            Ok((record, len)) => {
                records.push(record);
                at += len;
            }
            Err(stop) => break stop,
        }
    };
    let state = match stop {
        Stop::Unknown(error) => FileState::UnknownRecord(at, error),
        _ if is_blank => FileState::NotLaidOut,
        _ if len != LEN as u64 => FileState::WrongLength(len),
        Stop::Cut => FileState::Cut(at),
        Stop::End => FileState::Whole,
    };
    (Found { records, state }, at)
}

/// The record at the start of these bytes and its length with the frame.
fn next(bytes: &[u8]) -> Result<(Record, usize), Stop> {
    let whole = || {
        let (len, behind) = bytes.split_first_chunk::<4>()?;
        let (sum, behind) = behind.split_first_chunk::<4>()?;
        let size = usize::try_from(u32::from_le_bytes(*len)).ok()?;
        let fields = behind.get(..size).filter(|fields| !fields.is_empty())?;
        (u32::from_le_bytes(*sum) == checksum(*len, fields)).then_some(fields)
    };
    match whole() {
        Some(fields) => {
            let record = record(fields).map_err(Stop::Unknown)?;
            Ok((record, FRAME + fields.len()))
        }
        None if is_zero(bytes) => Err(Stop::End),
        None => Err(Stop::Cut),
    }
}

fn is_zero(bytes: &[u8]) -> bool {
    const ZEROS: [u8; 4096] = [0; 4096];
    bytes
        .chunks(ZEROS.len())
        .all(|chunk| ZEROS.starts_with(chunk))
}

/// What the file needs of the system. A test has one that fails.
pub(super) trait Disk: Send + 'static {
    /// The bytes, at most `LEN` of them, and the length of the file. `None` when there is no file.
    fn read(&mut self) -> io::Result<Option<(Vec<u8>, u64)>>;

    /// Creates the file when it is missing.
    fn write(&mut self, at: usize, bytes: &[u8]) -> io::Result<()>;

    /// The full sync, the same as that of the journal.
    fn sync(&mut self) -> io::Result<()>;

    /// Cuts off what is behind `LEN` and makes the name of the file durable.
    fn finish(&mut self) -> io::Result<()>;

    /// Gives the file another name, beside the old one.
    fn set_aside(&mut self) -> io::Result<PathBuf>;

    fn remove(&mut self) -> io::Result<()>;
}

pub(super) struct OnDisk {
    path: PathBuf,
    file: Option<File>,
}

impl OnDisk {
    pub(super) fn new(path: PathBuf) -> Self {
        Self { path, file: None }
    }

    fn file(&mut self) -> io::Result<&mut File> {
        let file = match self.file.take() {
            Some(file) => file,
            None => File::options()
                .create(true)
                .truncate(false)
                .write(true)
                .open(&self.path)?,
        };
        Ok(self.file.insert(file))
    }
}

impl Disk for OnDisk {
    fn read(&mut self) -> io::Result<Option<(Vec<u8>, u64)>> {
        let file = match File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let len = file.metadata()?.len();
        let mut bytes = Vec::new();
        file.take(LEN as u64).read_to_end(&mut bytes)?;
        Ok(Some((bytes, len)))
    }

    fn write(&mut self, at: usize, bytes: &[u8]) -> io::Result<()> {
        let file = self.file()?;
        file.seek(SeekFrom::Start(at as u64))?;
        file.write_all(bytes)
    }

    fn sync(&mut self) -> io::Result<()> {
        self.file()?.sync_all()
    }

    fn finish(&mut self) -> io::Result<()> {
        self.file()?.set_len(LEN as u64)?;
        sync_name(&self.path)
    }

    fn set_aside(&mut self) -> io::Result<PathBuf> {
        self.file = None;
        let mut number = 1;
        loop {
            let to = self.path.with_extension(format!("log.unread-{number}"));
            if !to.try_exists()? {
                fs::rename(&self.path, &to)?;
                return Ok(to);
            }
            number += 1;
        }
    }

    fn remove(&mut self) -> io::Result<()> {
        self.file = None;
        fs::remove_file(&self.path)
    }
}

/// The file as its one writer knows it.
pub(super) struct Log<D> {
    disk: D,
    /// The end of the last record. `None` while nothing can be appended: the file is not laid out,
    /// or something stands behind the end that is no record.
    end: Option<usize>,
    /// Behind this byte the file holds only zeros, whatever failed. It counts only with an `end`.
    written: usize,
    /// It is given another name before a new one is laid out.
    is_kept: bool,
    is_missing: bool,
    /// Something was appended since the file was read.
    has_new: bool,
    /// The file has something that the journal may not have.
    holds_records: bool,
}

impl<D: Disk> Log<D> {
    pub(super) fn new(disk: D) -> Self {
        Self {
            disk,
            end: None,
            written: 0,
            is_kept: false,
            is_missing: false,
            has_new: false,
            holds_records: false,
        }
    }

    /// Reads the whole file. The first time this finds the end. After that the writer knows its own:
    /// behind it can stand what a failed append left, and that one is read too.
    pub(super) fn read(&mut self) -> Found {
        let (found, end) = match self.disk.read() {
            Ok(Some((bytes, len))) => read(&bytes, len),
            Ok(None) => (of_no_record(FileState::Missing), 0),
            Err(error) => (of_no_record(FileState::NotRead(error)), 0),
        };
        let is_whole = matches!(found.state, FileState::Whole);
        if self.end.is_none() && is_whole {
            self.end = Some(end);
            self.written = end;
        }
        self.is_kept = found.state.is_kept();
        self.is_missing = matches!(found.state, FileState::Missing);
        self.has_new = false;
        self.holds_records = !found.records.is_empty() || !(is_whole || self.is_missing);
        found
    }

    /// Writes these records behind the last one and syncs them. After an error they do not count,
    /// and the next append takes their place. A crash before that can leave them in the file, all of
    /// them or the first ones.
    pub(super) fn append(&mut self, records: &[Record]) -> Result<(), AppendError> {
        let end = self.end.ok_or(AppendError::NotLaidOut)?;
        let mut bytes = framed(records).map_err(AppendError::Encode)?;
        let new_end = end + bytes.len();
        if new_end > LEN {
            return Err(AppendError::Full);
        }
        // What a failed append left behind the new end becomes zero again.
        bytes.resize(bytes.len().max(self.written.saturating_sub(end)), 0);
        self.written = self.written.max(new_end);
        self.has_new = true;
        self.holds_records = true;
        self.disk.write(end, &bytes).map_err(AppendError::File)?;
        self.disk.sync().map_err(AppendError::File)?;
        self.end = Some(new_end);
        Ok(())
    }

    /// Lays the file out: every byte of it is written, so that its space is really taken. The first
    /// bytes go first and come last, so a crash at any moment leaves `NotLaidOut`.
    pub(super) fn lay_out(&mut self) -> Result<(), LayoutError> {
        if self.has_new {
            return Err(LayoutError::NewRecords);
        }
        if self.is_kept {
            let kept = self.disk.set_aside().map_err(LayoutError::NotSetAside)?;
            tracing::error!("the old emergency log is kept as \"{}\"", kept.display());
            self.is_kept = false;
            self.is_missing = true;
        }
        self.end = None;
        self.holds_records = false;
        if let Err(error) = self.write_out() {
            // A part of a new file only takes the last space of the disk.
            if self.is_missing {
                let _ = self.disk.remove();
            }
            return Err(LayoutError::File(error));
        }
        self.is_missing = false;
        self.end = Some(HEAD.len());
        self.written = HEAD.len();
        Ok(())
    }

    fn write_out(&mut self) -> io::Result<()> {
        self.disk.write(0, &[0; HEAD.len()])?;
        self.disk.sync()?;
        let zeros = vec![0; PART];
        for at in (0..LEN).step_by(PART) {
            self.disk.write(at, &zeros)?;
        }
        self.disk.finish()?;
        self.disk.sync()?;
        self.disk.write(0, &HEAD)?;
        self.disk.sync()
    }

    pub(super) fn holds_records(&self) -> bool {
        self.holds_records
    }
}

fn of_no_record(state: FileState) -> Found {
    Found {
        records: Vec::new(),
        state,
    }
}

/// Why an append failed. Nothing of it counts, and none of its commands is sent.
#[derive(Debug)]
pub enum AppendError {
    /// The records do not fit behind the last one.
    Full,
    /// No file can take a record before one is laid out.
    NotLaidOut,
    Encode(postcard::Error),
    /// The write or the sync failed. The disk can be full in spite of the space that was taken.
    File(io::Error),
}

impl fmt::Display for AppendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Full => f.write_str("the emergency log is full"),
            Self::NotLaidOut => f.write_str("there is no emergency log that can take a record"),
            Self::Encode(error) => write!(f, "the record cannot be encoded: {error}"),
            Self::File(error) => write!(f, "cannot write the emergency log: {error}"),
        }
    }
}

impl std::error::Error for AppendError {}

#[derive(Debug)]
pub enum LayoutError {
    /// A record was appended after the file was read, so the replay does not have it. The file is as
    /// it was.
    NewRecords,
    /// The old file can hold a good record and did not get another name. It is as it was.
    NotSetAside(io::Error),
    /// There is no room, or the disk failed. Until the next try no record is taken.
    File(io::Error),
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NewRecords => {
                f.write_str("the emergency log got a record that the replay does not have")
            }
            Self::NotSetAside(error) => {
                write!(f, "the old emergency log cannot be set aside: {error}")
            }
            Self::File(error) => write!(f, "cannot lay out the emergency log: {error}"),
        }
    }
}

impl std::error::Error for LayoutError {}
