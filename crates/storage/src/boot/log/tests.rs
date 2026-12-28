//! What the log holds is compared with what the SQLite that we ship reads of the same bytes.

use super::*;
use crate::copy::beside;
use crate::journal::{CHECKPOINT_THRESHOLD, JournalWriter};
use crate::open::write_connection;
use intellect_core::event::{ConfigCause, ConfigVersionApplied, Event, Record, Stream};
use intellect_core::id::{EventId, IdempotencyKey};
use intellect_core::time::{MonoNs, TsNs};
use rusqlite::Connection;
use rusqlite::config::DbConfig;
use std::collections::BTreeSet;
use std::path::PathBuf;
#[cfg(unix)]
use std::process::Command;
use std::time::Duration;

/// A data directory under the system's temporary folder, removed at the end of the test.
struct Temp(DataDir);

impl Temp {
    fn new(test: &str) -> Self {
        let name = format!("intellect-log-{}-{test}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        Self(DataDir::open(Some(&dir)).unwrap())
    }

    /// The database as the last checkpoint left it, and this log.
    fn with(test: &str, database: &[u8], log: &[u8]) -> Self {
        let temp = Self::new(test);
        fs::write(temp.0.intellect_db(), database).unwrap();
        fs::write(temp.log(), log).unwrap();
        temp
    }

    fn log(&self) -> PathBuf {
        beside(&self.0.intellect_db(), "-wal")
    }

    fn lock(&self) -> InstanceLock {
        InstanceLock::take(&self.0).unwrap()
    }

    fn look(&self) -> SetAside {
        set_aside(&self.0, &self.lock()).unwrap()
    }

    /// The one file that is put aside.
    fn kept(&self) -> String {
        let SetAside { files, not_kept } = self.look();
        assert!(not_kept.is_none(), "{not_kept:?}");
        let [name] = &files[..] else {
            panic!("{files:?}");
        };
        name.clone()
    }

    /// Neither a file nor a result.
    fn is_whole(&self) -> bool {
        let SetAside { files, not_kept } = self.look();
        assert_eq!(files.is_empty(), self.names().is_empty());
        files.is_empty() && not_kept.is_none()
    }

    fn names(&self) -> Vec<String> {
        names(&self.0).unwrap()
    }

    /// The writer ends as a process that is killed: its log stays.
    fn journal(&self, numbers: impl Iterator<Item = u64>) {
        let lock = self.lock();
        let db = write_connection(&self.0.intellect_db()).unwrap();
        db.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)
            .unwrap();
        let project = crate::projection::project;
        let writer = JournalWriter::start_on(lock, db, CHECKPOINT_THRESHOLD, 1_024, project);
        let writer = writer.unwrap();
        for number in numbers {
            let seq = writer.append(record(number)).unwrap();
            writer.wait_durable(seq).unwrap();
        }
        writer.shutdown().unwrap();
    }

    /// The last record of the journal that SQLite reads.
    fn last_seq(&self) -> u64 {
        let db = connection(&self.0.intellect_db());
        crate::copy::last_seq(&db).unwrap()
    }

    fn files(&self) -> [Vec<u8>; 2] {
        [self.0.intellect_db(), self.log()].map(|path| fs::read(path).unwrap())
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.path());
    }
}

/// Leaves the log where it is when it is closed.
fn connection(path: &Path) -> Connection {
    let db = Connection::open(path).unwrap();
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)
        .unwrap();
    db
}

fn record(number: u64) -> Record {
    let id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000 + u128::from(number);
    Record {
        event_id: EventId::from_bytes(id.to_be_bytes()).unwrap(),
        stream: Stream::Config,
        ts_ns: TsNs(1_000),
        mono_ns: MonoNs(-5),
        causation_id: None,
        correlation_id: None,
        idempotency_key: IdempotencyKey::from_bytes([9; 32]),
        event: Event::ConfigVersionApplied(ConfigVersionApplied {
            number,
            body: format!("{{\"a\":\"{}\"}}", "x".repeat(200)),
            cause: ConfigCause::OwnerEdit,
            changes: Vec::new(),
        }),
    }
}

const PAGE: usize = 512;
const FRAME: usize = PAGE + 24;
const COMMITS: i64 = 3;

/// A small database with the smallest pages, so that every byte of its log can be tried.
struct Small {
    /// The file as the last checkpoint left it.
    database: Vec<u8>,
    /// The log when each of the commits was done.
    commits: Vec<Vec<u8>>,
    /// With rests, the log of the round before as it ended.
    round_before: Vec<u8>,
}

/// Commits of some pages each. With `rests` the log of an earlier round was longer, so what it held
/// follows behind the last commit.
fn small(test: &str, rests: bool) -> Small {
    let temp = Temp::new(test);
    let path = temp.0.intellect_db();
    let db = connection(&path);
    db.execute_batch(&format!(
        "PRAGMA page_size = {PAGE}; CREATE TABLE a (n INTEGER PRIMARY KEY, b BLOB); \
         PRAGMA journal_mode = WAL; PRAGMA wal_autocheckpoint = 0;"
    ))
    .unwrap();
    let mut round_before = Vec::new();
    if rests {
        db.execute("INSERT INTO a VALUES (0, randomblob(7500))", [])
            .unwrap();
        round_before = fs::read(temp.log()).unwrap();
        // It empties nothing. The next commit begins at the start of the file.
        db.execute_batch("PRAGMA wal_checkpoint(RESTART)").unwrap();
    }
    let database = fs::read(&path).unwrap();
    let commits = (1..=COMMITS).map(|n| {
        db.execute("INSERT INTO a VALUES (?1, randomblob(700))", [n])
            .unwrap();
        fs::read(temp.log()).unwrap()
    });
    let commits = commits.collect();
    Small {
        database,
        commits,
        round_before,
    }
}

impl Small {
    fn whole(&self) -> &[u8] {
        self.commits.last().unwrap()
    }

    /// Where the last commit ends.
    fn end(&self) -> usize {
        frames_of_mark(self.whole()) * FRAME + 32
    }
}

fn frames_of_mark(log: &[u8]) -> usize {
    let frames = log[32..].chunks(FRAME);
    frames
        .take_while(|frame| frame[8..16] == log[16..24])
        .count()
}

/// How many of the commits SQLite reads, in a folder of its own.
struct Sqlite(Temp);

impl Sqlite {
    fn new(test: &str, database: &[u8]) -> Self {
        Self(Temp::with(test, database, &[]))
    }

    fn reads(&self, log: &[u8]) -> i64 {
        fs::write(self.0.log(), log).unwrap();
        let db = connection(&self.0.0.intellect_db());
        // Alone it needs no file for the index of the log.
        db.execute_batch("PRAGMA locking_mode = EXCLUSIVE").unwrap();
        let sql = "SELECT count(*) FROM a WHERE n > 0";
        db.query_row(sql, [], |row| row.get(0)).unwrap()
    }
}

fn is_told(mut log: &[u8]) -> bool {
    holds_more(&mut log).unwrap()
}

/// The two salts of the last frame.
fn last_mark(end: usize) -> std::ops::Range<usize> {
    end - FRAME + 8..end - FRAME + 16
}

/// Each byte three times: one bit is wrong, all bits are, and it is zero.
fn no_wrong_byte_loses_a_commit_in_silence(test: &str, rests: bool) {
    let small = small(test, rests);
    let sqlite = Sqlite::new(&format!("{test}-read"), &small.database);
    let (whole, end) = (small.whole(), small.end());
    assert_eq!(whole.len() > end, rests);
    assert_eq!(sqlite.reads(whole), COMMITS);
    assert!(!is_told(whole));
    let mut log = whole.to_vec();
    for at in 0..whole.len() {
        for wrong in [whole[at] ^ 1, !whole[at], 0] {
            log[at] = wrong;
            let is_lost = sqlite.reads(&log) < COMMITS;
            assert_eq!(is_lost, at < end && wrong != whole[at], "byte {at}");
            // A wrong first salt of the last frame can be that of the next round (ADR-0057).
            let salt = last_mark(end).start..last_mark(end).start + 4;
            let next = u32::from_be_bytes(whole[16..20].try_into().unwrap()).wrapping_add(1);
            let is_next = log[salt] == next.to_be_bytes();
            let expected = is_lost && (!last_mark(end).contains(&at) || is_next);
            assert_eq!(is_told(&log), expected, "byte {at} is {wrong}");
        }
        log[at] = whole[at];
    }
}

#[test]
fn no_wrong_byte_of_a_log_loses_a_commit_in_silence() {
    no_wrong_byte_loses_a_commit_in_silence("byte", false);
}

#[test]
fn no_wrong_byte_of_a_log_with_rests_loses_a_commit_in_silence() {
    no_wrong_byte_loses_a_commit_in_silence("byte-rests", true);
}

/// The head of the log and of each frame, with every value that a byte can have.
#[test]
fn no_value_of_a_byte_in_a_head_is_taken_for_a_whole_log() {
    let small = small("values", true);
    let (whole, end) = (small.whole(), small.end());
    let heads = (32..end).filter(|at| (at - 32) % FRAME < 24);
    let mut log = whole.to_vec();
    for at in (0..32)
        .chain(heads)
        .filter(|at| !last_mark(end).contains(at))
    {
        for wrong in (0..=u8::MAX).filter(|wrong| *wrong != whole[at]) {
            log[at] = wrong;
            assert!(is_told(&log), "byte {at} is {wrong}");
        }
        log[at] = whole[at];
    }
}

/// A cut inside a frame is told when the frame still has its mark. One between two frames, or in
/// front of the mark, looks like the end of a log.
#[test]
fn a_log_that_is_cut_off_is_told_when_a_part_of_a_frame_is_left() {
    let small = small("cut", false);
    let whole = small.whole();
    for length in 0..=whole.len() {
        let in_frame = length.saturating_sub(32) % FRAME;
        assert_eq!(is_told(&whole[..length]), in_frame >= 16, "{length}");
    }
}

/// Zeros of any length from anywhere. When they lose a commit in silence, no frame with a mark is
/// left behind the last commit that SQLite reads but whole ones without their commit.
#[test]
fn a_hole_of_zeros_is_told_while_anything_is_left_behind_it() {
    for rests in [false, true] {
        let small = small(&format!("hole-{rests}"), rests);
        let sqlite = Sqlite::new(&format!("hole-{rests}-read"), &small.database);
        let (whole, end) = (small.whole(), small.end());
        for length in [1, 8, 24, 100, PAGE, FRAME, 3 * FRAME] {
            for start in (0..end).step_by(11) {
                let mut log = whole.to_vec();
                let hole = start..(start + length).min(end);
                log[hole.clone()].fill(0);
                let is_lost = sqlite.reads(&log) < COMMITS;
                let mark = last_mark(end);
                // A salt can hold a zero, and zeros there change nothing.
                let mark_is_gone = log[mark.clone()] != whole[mark];
                if mark_is_gone && start >= 32 {
                    // A frame in front of it can still show the damage.
                    assert!(is_lost);
                } else {
                    assert_eq!(is_told(&log), is_lost, "{hole:?}");
                }
            }
        }
    }
}

/// The marks of all frames of the last commit are gone, and so is every trace of it. The frames of
/// it that are left are whole.
#[test]
fn damage_to_the_mark_of_the_last_commit_is_not_seen() {
    let small = small("mark", false);
    let sqlite = Sqlite::new("mark-read", &small.database);
    let mut log = small.whole().to_vec();
    log[last_mark(small.end())].fill(7);
    assert_eq!(sqlite.reads(&log), COMMITS - 1);
    assert!(!is_told(&log));
}

/// After each commit, with and without a rest, and at the end of each piece of the next one.
#[test]
fn an_end_at_any_commit_or_between_two_frames_is_no_damage() {
    for rests in [false, true] {
        let small = small(&format!("ends-{rests}"), rests);
        let sqlite = Sqlite::new(&format!("ends-{rests}-read"), &small.database);
        let mut before = 0;
        for (number, log) in (1..).zip(&small.commits) {
            assert_eq!(sqlite.reads(log), number);
            assert!(!is_told(log), "{number}");
            let frames = frames_of_mark(log);
            assert!(frames > before + 1);
            for frame in before..frames {
                // The rest of the commit was not written, so there is what was there before.
                let mut broken = log.clone();
                if number == 1 || !rests {
                    broken.truncate(32 + frame * FRAME);
                } else {
                    let earlier = &small.commits[usize::try_from(number).unwrap() - 2];
                    let end = 32 + frame * FRAME;
                    broken[end..].copy_from_slice(&earlier[end..]);
                }
                assert_eq!(sqlite.reads(&broken), number - 1);
                assert!(!is_told(&broken), "{number}, {frame}");
            }
            before = frames;
        }
    }
}

/// 10 §4: a power cut in the middle of a commit can leave the same picture as damage. The two logs
/// here are the same bytes: a commit whose last page was not written, and one whose last page was
/// confirmed and is damaged. So both are told.
#[test]
fn a_commit_that_broke_off_inside_a_frame_cannot_be_told_from_damage() {
    let small = small("inside", false);
    let whole = small.whole();
    for written in [16, 24, 100, FRAME - 1] {
        let mut log = whole.to_vec();
        let page = log.len() - FRAME + written;
        log[page..].fill(0);
        assert!(is_told(&log), "{written}");
        assert!(is_told(&whole[..page]), "{written}");
    }
}

/// The head is that of the next round and no frame of it was written.
#[test]
fn a_new_head_in_front_of_old_frames_is_no_damage() {
    let small = small("head", true);
    let first = &small.commits[0];
    let mut log = small.whole().to_vec();
    let rests = log.split_off(32 + frames_of_mark(&log) * FRAME);
    let log = [&first[..32], &rests].concat();
    assert!(!rests.is_empty());
    assert_eq!(frames_of_mark(&log), 0);
    assert!(!is_told(&log));
    // Nor is one behind which there is nothing yet, whatever is in it.
    assert!(!is_told(&log[..32]));
    assert!(!is_told(&[0; 32]));
    assert!(is_told(&[0; 33]));
}

/// ADR-0057: the disk lost the write of the new head and kept the frames of the new round behind the
/// head of the round before. SQLite reads none of them.
#[test]
fn a_head_of_the_round_before_with_frames_of_this_round_behind_it_is_told() {
    let small = small("round-before", true);
    let sqlite = Sqlite::new("round-before-read", &small.database);
    let whole = small.whole();
    let before = &small.round_before[..32];
    assert_ne!(before, &whole[..32]);
    for log in [&small.commits[0], whole] {
        let log = [before, &log[32..]].concat();
        assert_eq!(sqlite.reads(&log), 0);
        assert!(is_told(&log));
    }
    // Without the rests of that round behind them: the first frame alone, and the whole round.
    for end in [32 + FRAME, small.end()] {
        let log = [before, &whole[32..end]].concat();
        assert_eq!(sqlite.reads(&log), 0);
        assert!(is_told(&log), "{end}");
    }
}

/// SQLite takes no frame of page 0, also with a right checksum.
#[test]
fn a_frame_of_no_page_ends_the_log_for_sqlite_and_here() {
    let small = small("page-0", false);
    let sqlite = Sqlite::new("page-0-read", &small.database);
    let mut log = small.commits[0].clone();
    let head = Head::of(&log[..32]).unwrap();
    let mut sum = head.sum;
    log[32..36].fill(0);
    for frame in log[32..].chunks_mut(FRAME) {
        sum = checksum(checksum(sum, &frame[..8]), &frame[24..]);
        frame[16..24].copy_from_slice(sum.map(u32::to_be_bytes).as_flattened());
    }
    assert_eq!(sqlite.reads(&log), 0);
    assert!(is_told(&log));
    // With its page the same log is whole.
    log[35] = 1;
    let mut sum = head.sum;
    for frame in log[32..].chunks_mut(FRAME) {
        sum = checksum(checksum(sum, &frame[..8]), &frame[24..]);
        frame[16..24].copy_from_slice(sum.map(u32::to_be_bytes).as_flattened());
    }
    assert!(!is_told(&log));
}

/// The journal itself, killed after each of many commits, with checkpoints in between.
#[test]
fn a_journal_that_is_killed_or_ends_well_leaves_a_whole_log() {
    let temp = Temp::new("journal");
    let copy = Temp::new("journal-copy");
    let lock = temp.lock();
    let db = write_connection(&temp.0.intellect_db()).unwrap();
    let writer = JournalWriter::start_on(lock, db, 60, 1_024, crate::projection::project);
    let writer = writer.unwrap();
    let mut sizes = BTreeSet::new();
    for number in 1..=60 {
        let seq = writer.append(record(number)).unwrap();
        writer.wait_durable(seq).unwrap();
        // A checkpoint can run now. The database is written after the log only.
        let log = fs::read(temp.log()).unwrap();
        sizes.insert(frames_with_page(&log, 4_096));
        fs::write(copy.0.intellect_db(), "a database").unwrap();
        fs::write(copy.log(), log).unwrap();
        assert!(copy.is_whole(), "{number}");
    }
    // The log has begun again more than once.
    assert!(sizes.len() < 60, "{sizes:?}");
    writer.shutdown().unwrap();
    drop(writer);
    assert!(!temp.log().exists());
    assert!(temp.is_whole());
}

fn frames_with_page(log: &[u8], page: usize) -> usize {
    let frames = log[32..].chunks(page + 24);
    frames
        .take_while(|frame| frame[8..16] == log[16..24])
        .count()
}

/// Bytes of a log of the size that it has on a day, chosen by a rule that a run repeats.
#[test]
fn a_wrong_byte_of_a_large_log_loses_no_record_in_silence() {
    let temp = Temp::new("large");
    let lock = temp.lock();
    let db = write_connection(&temp.0.intellect_db()).unwrap();
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)
        .unwrap();
    db.pragma_update(None, "synchronous", "OFF").unwrap();
    let writer =
        JournalWriter::start_on(lock, db, u32::MAX, 1_024, crate::projection::project).unwrap();
    for number in 1..=200 {
        let seq = writer.append(record(number)).unwrap();
        writer.wait_durable(seq).unwrap();
    }
    writer.shutdown().unwrap();
    let [database, whole] = temp.files();
    let frames = (whole.len() - 32) / 4_120;
    assert!(frames > 1_000, "{frames}");
    assert!(!is_told(&whole));

    let mut log = whole.clone();
    let mut random = 7_u64;
    for _ in 0..60 {
        random = random.wrapping_mul(6_364_136_223_846_793_005);
        random = random.wrapping_add(1_442_695_040_888_963_407);
        let at = usize::try_from(random >> 20).unwrap() % whole.len();
        log[at] ^= 1 << (random >> 60 & 7);
        let copy = Temp::with("large-copy", &database, &log);
        let lost = copy.last_seq() < 200;
        assert!(lost, "byte {at}");
        let name = copy.kept();
        assert!(fs::read(copy.0.path().join(name)).unwrap() == log);
        log[at] = whole[at];
    }
}

/// Scenario 116: the middle of the log, then its head. The first frame is a case of its own, since
/// SQLite then reads the head and no commit.
#[test]
fn a_damaged_log_is_put_aside_as_it_was_and_nothing_else_is_written() {
    let temp = Temp::new("aside");
    temp.journal(1..=5);
    let [database, whole] = temp.files();
    for at in [whole.len() / 2, 20, 100] {
        let mut log = whole.clone();
        log[at] ^= 1;
        let temp = Temp::with(&format!("aside-{at}"), &database, &log);
        let time = UNIX_EPOCH + Duration::new(1_798_296_843, 123_456_700);
        let file = File::options().write(true).open(temp.log()).unwrap();
        file.set_modified(time).unwrap();
        drop(file);

        let name = temp.kept();
        assert_eq!(
            name,
            "intellect-log_set-aside_2026-12-26T14-54-03.123456700Z"
        );
        assert_eq!(temp.files(), [database.clone(), log.clone()]);
        let kept = temp.0.path().join(&name);
        assert!(fs::read(&kept).unwrap() == log);
        assert_eq!(temp.names(), [name.as_str()]);

        // A process that is killed here leaves the same log, and it is no second one.
        assert_eq!(temp.kept(), name);
        // The start goes on, and the writer keeps what SQLite reads. Killed after that, it leaves
        // a whole log.
        let left = temp.last_seq();
        assert!(left < 5);
        temp.journal(left + 1..=left + 1);
        assert_eq!(temp.last_seq(), left + 1);
        assert!(!is_told(&fs::read(temp.log()).unwrap()));
        assert_eq!(temp.kept(), name);
        assert!(fs::read(&kept).unwrap() == log);
    }
}

/// A commit that broke off leaves frames with the mark of the log. The next one can be shorter.
#[test]
fn the_rest_of_a_commit_that_broke_off_is_gone_when_the_writer_starts() {
    let temp = Temp::new("rest");
    temp.journal(1..=4);
    let log = fs::read(temp.log()).unwrap();
    // Without the last frame no commit is there that these belong to.
    fs::write(temp.log(), &log[..log.len() - 4_120]).unwrap();
    assert!(temp.is_whole());
    assert_eq!(temp.last_seq(), 3);
    drop(connection(&temp.0.intellect_db()));
    let db = write_connection(&temp.0.intellect_db()).unwrap();
    assert_eq!(fs::metadata(temp.log()).unwrap().len(), 0);
    assert_eq!(crate::copy::last_seq(&db).unwrap(), 3);
}

/// Then the log stays as it is until the writer can begin it again.
#[test]
fn a_reader_that_needs_the_log_does_not_stop_the_writer() {
    let temp = Temp::new("reader");
    temp.journal(1..=2);
    let reader = connection(&temp.0.intellect_db());
    reader.execute_batch("BEGIN").unwrap();
    assert_eq!(crate::copy::last_seq(&reader).unwrap(), 2);
    let db = write_connection(&temp.0.intellect_db()).unwrap();
    assert!(fs::metadata(temp.log()).unwrap().len() > 0);
    assert_eq!(crate::copy::last_seq(&db).unwrap(), 2);
}

/// Another log of the same time has the name already. It stays, and the start goes on.
#[test]
fn a_file_that_was_put_aside_is_never_replaced() {
    let temp = Temp::new("never");
    temp.journal(1..=3);
    let mut log = fs::read(temp.log()).unwrap();
    log[100] ^= 1;
    fs::write(temp.log(), &log).unwrap();
    let name = temp.kept();
    let kept = temp.0.path().join(&name);
    fs::write(&kept, "another log").unwrap();
    let SetAside { files, not_kept } = temp.look();
    assert_eq!(files, [name]);
    let error = not_kept.unwrap();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&kept).unwrap(), b"another log");
    assert_eq!(temp.names().len(), 1);

    // One of another time gets a name of its own.
    fs::write(temp.log(), &log).unwrap();
    let file = File::options().write(true).open(temp.log()).unwrap();
    file.set_modified(UNIX_EPOCH).unwrap();
    drop(file);
    let SetAside { files, not_kept } = temp.look();
    assert!(not_kept.is_none());
    assert_eq!(files.len(), 2);
    let name = "intellect-log_set-aside_1970-01-01T00-00-00.000000000Z";
    assert!(files.contains(&name.to_owned()));
}

#[test]
fn a_part_that_an_earlier_start_left_is_deleted_also_beside_a_whole_log() {
    let temp = Temp::new("part");
    temp.journal(1..=3);
    let part = temp.0.path().join(format!("{NAME}x{PART}"));
    let other = temp.0.path().join("intellect.db.partial");
    fs::write(&part, "a part").unwrap();
    fs::write(&other, "not of a log").unwrap();
    assert!(temp.is_whole());
    assert!(!part.exists() && other.exists());

    // The part of this very log.
    let mut log = fs::read(temp.log()).unwrap();
    log[100] ^= 1;
    fs::write(temp.log(), &log).unwrap();
    let name = temp.kept();
    let kept = temp.0.path().join(&name);
    let part = beside(&kept, PART);
    fs::rename(&kept, &part).unwrap();
    fs::write(&part, "a part").unwrap();
    assert_eq!(temp.kept(), name);
    assert!(!part.exists());
    assert!(fs::read(&kept).unwrap() == log);
}

/// A folder has the name of the part, so nothing can be written there.
#[test]
fn a_log_that_cannot_be_put_aside_is_said_and_the_start_goes_on() {
    let temp = Temp::new("cannot");
    temp.journal(1..=3);
    let mut log = fs::read(temp.log()).unwrap();
    log[100] ^= 1;
    fs::write(temp.log(), &log).unwrap();
    let name = temp.kept();
    let kept = temp.0.path().join(name);
    fs::remove_file(&kept).unwrap();
    fs::create_dir(beside(&kept, PART)).unwrap();
    let before = temp.files();
    let SetAside { files, not_kept } = temp.look();
    assert!(files.is_empty() && not_kept.is_some());
    assert_eq!(temp.files(), before);
    temp.journal(1..=1);
    assert_eq!(temp.last_seq(), 1);
}

#[cfg(unix)]
const CHILD: &str = "INTELLECT_TEST_LOG";

/// Not a test of its own: the next one starts it in a process that may write only small files.
#[test]
#[cfg(unix)]
fn the_process_whose_disk_is_full() {
    let Some(dir) = std::env::var_os(CHILD) else {
        return;
    };
    let dir = DataDir::open(Some(Path::new(&dir))).unwrap();
    let lock = InstanceLock::take(&dir).unwrap();
    let SetAside { files, not_kept } = set_aside(&dir, &lock).unwrap();
    assert!(files.is_empty() && not_kept.is_some());
}

#[test]
#[cfg(unix)]
fn a_copy_that_breaks_off_leaves_no_part_of_a_file() {
    let temp = Temp::new("full");
    temp.journal(1..=20);
    let mut log = fs::read(temp.log()).unwrap();
    log[100] ^= 1;
    fs::write(temp.log(), &log).unwrap();
    // 8 blocks of 512 bytes. Past them a write is an error, as on a full disk.
    let script = "trap '' XFSZ; ulimit -f 8; exec \"$0\" --exact \"$1\"";
    let test = "boot::log::tests::the_process_whose_disk_is_full";
    let output = Command::new("sh")
        .args(["-c", script])
        .arg(std::env::current_exe().unwrap())
        .arg(test)
        .env(CHILD, temp.0.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(said.contains("1 passed"), "{said}");
    assert_eq!(temp.names(), [""; 0]);
    assert!(fs::read(temp.log()).unwrap() == log);
    // With room it is written.
    temp.kept();
}

/// What happens then is decided elsewhere (08, T-FSM-364), and it needs every file as it was.
#[test]
fn without_a_database_nothing_is_touched() {
    for database in [None, Some("")] {
        let temp = Temp::new(&format!("none-{}", database.is_some()));
        if let Some(text) = database {
            fs::write(temp.0.intellect_db(), text).unwrap();
        }
        fs::write(temp.log(), [7; 100]).unwrap();
        let part = temp.0.path().join(format!("{NAME}x{PART}"));
        fs::write(&part, "a part").unwrap();
        let SetAside { files, not_kept } = temp.look();
        assert!(files.is_empty() && not_kept.is_none());
        assert_eq!(fs::read(temp.log()).unwrap(), [7; 100]);
        assert!(part.exists());
        // With a database this is a damaged log.
        fs::write(temp.0.intellect_db(), "a database").unwrap();
        temp.kept();
    }
}

#[test]
#[cfg(unix)]
fn the_log_of_a_database_behind_a_link_is_the_one_that_sqlite_reads() {
    let temp = Temp::new("link");
    let away = temp.0.path().join("away.db");
    fs::write(&away, "a database").unwrap();
    std::os::unix::fs::symlink(&away, temp.0.intellect_db()).unwrap();
    assert!(temp.is_whole());
    fs::write(beside(&away, "-wal"), [7; 100]).unwrap();
    temp.kept();
}

#[test]
fn a_log_that_cannot_be_read_is_an_error() {
    let temp = Temp::new("not-read");
    fs::write(temp.0.intellect_db(), "a database").unwrap();
    fs::create_dir(temp.log()).unwrap();
    let error = set_aside(&temp.0, &temp.lock()).unwrap_err();
    assert!(matches!(error, IntegrityError::Log(_)), "{error}");
}

/// SQLite reads such a log whole and puts its old pages over the new ones. Nothing in the log says
/// so. Only the checks of the database can find it.
#[test]
fn the_log_of_an_older_database_is_whole() {
    let old = Temp::new("older");
    old.journal(1..=3);
    let new = Temp::new("newer");
    drop(JournalWriter::start(&new.0, CHECKPOINT_THRESHOLD).unwrap());
    fs::copy(old.log(), new.log()).unwrap();
    assert!(new.is_whole());
}

#[test]
fn the_name_says_the_time_in_utc() {
    // Windows keeps a SystemTime in steps of 100 ns, so every nanosecond here is a multiple of 100.
    for (seconds, ns, text) in [
        (0, 0, "1970-01-01T00-00-00.000000000Z"),
        (951_782_399, 100, "2000-02-28T23-59-59.000000100Z"),
        (951_782_400, 0, "2000-02-29T00-00-00.000000000Z"),
        (951_868_800, 0, "2000-03-01T00-00-00.000000000Z"),
        (1_798_761_599, 999_999_900, "2026-12-31T23-59-59.999999900Z"),
        (1_798_761_600, 0, "2027-01-01T00-00-00.000000000Z"),
        (4_107_542_400, 0, "2100-03-01T00-00-00.000000000Z"),
    ] {
        let time = UNIX_EPOCH + Duration::new(seconds, ns);
        assert_eq!(utc(time), text);
    }
    let before = UNIX_EPOCH - Duration::from_secs(1);
    assert_eq!(utc(before), "1969-12-31T23-59-59.000000000Z");
}
