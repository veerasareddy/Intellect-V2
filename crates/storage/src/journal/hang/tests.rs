//! A writer that hangs in the projection of a record until the test lets it go.

use super::super::Replayed;
use super::*;
use crate::instance::InstanceLock;
use crate::paths::DataDir;
use crate::projection::testing::{examples, record};
use intellect_core::event::Record;
use std::fs;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

const HANGS: &str = "the journal writer does not come back";

/// Each record says that it is there and waits for a word.
fn start(test: &str) -> (DataDir, Arc<JournalWriter>, Receiver<()>, Sender<()>) {
    let name = format!("intellect-hang-{}-{test}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    fs::create_dir(&folder).unwrap();
    let dir = DataDir::open(Some(&folder)).unwrap();
    let ((there, is_there), (word, wait)) = (channel(), channel());
    let gate = move |_: &rusqlite::Transaction, _: &Record| {
        let _ = there.send(());
        let _ = wait.recv();
        Ok(())
    };
    let writer = JournalWriter::start_with(&dir, u32::MAX, 9, gate).unwrap();
    (dir, Arc::new(writer), is_there, word)
}

fn some(n: u64) -> Record {
    record(n, examples().remove(0))
}

/// The limit only turns a test that waits for ever into one that fails.
fn comes<T>(from: &Receiver<T>) -> T {
    from.recv_timeout(Duration::from_secs(60)).unwrap()
}

fn until(is_so: impl Fn() -> bool) {
    for _ in 0..60_000 {
        if is_so() {
            return;
        }
        thread::sleep(Duration::from_millis(1));
    }
    panic!("it never was so");
}

/// What this gives on a thread of its own.
fn beside<T: Send + 'static>(
    writer: &Arc<JournalWriter>,
    ask: impl FnOnce(&JournalWriter) -> T + Send + 'static,
) -> Receiver<T> {
    let ((tell, told), writer) = (channel(), Arc::clone(writer));
    thread::spawn(move || {
        let answer = ask(&writer);
        drop(writer);
        let _ = tell.send(answer);
    });
    told
}

/// 10 §2: every wait for it ends, and only a replay that comes behind it leads back.
#[test]
fn a_commit_and_a_replay_that_hang_count_as_failed_until_a_replay_is_through() {
    let (dir, writer, is_there, word) = start("replay");
    assert!(writer.give_up().is_none(), "nothing waits");
    writer.append(some(1)).unwrap();
    writer.append(some(2)).unwrap();
    comes(&is_there);
    assert_eq!(writer.awaited(), [(2, 0), (0, 0)]);
    let waited = beside(&writer, |writer| writer.wait_durable(2));
    let Some(Answer::Failed { durable_seq, error }) = writer.give_up() else {
        panic!("it waits for two");
    };
    assert_eq!((durable_seq, error.to_string()), (0, HANGS.to_owned()));
    assert_eq!(comes(&waited).unwrap_err().to_string(), HANGS);
    assert!(writer.give_up().is_none(), "it has said so");
    word.send(()).unwrap();
    comes(&is_there);
    word.send(()).unwrap();
    until(|| !writer.is_outstanding());
    // Both are stored after all, and still nothing may follow them.
    assert_eq!(writer.durable_seq(), 2);
    assert_eq!(writer.append(some(3)).unwrap_err().to_string(), HANGS);

    let (done, seqs) = channel();
    let again = |n| {
        let done = done.clone();
        let done = move |it: Replayed| done.send(it.seqs().to_vec()).unwrap();
        writer.replay(vec![some(1), some(n)], done).unwrap();
        comes(&is_there);
    };
    again(3);
    assert_eq!(writer.awaited(), [(2, 2), (1, 0)]);
    assert!(writer.give_up().is_some());
    word.send(()).unwrap();
    assert_eq!(comes(&seqs), [1, 3]);
    assert_eq!(writer.append(some(4)).unwrap_err().to_string(), HANGS);
    again(4);
    word.send(()).unwrap();
    assert_eq!(comes(&seqs), [1, 4]);
    drop(word);
    let last = writer.append(some(5)).unwrap();
    writer.wait_durable(last).unwrap();
    writer.shutdown().unwrap();
    fs::remove_dir_all(dir.path()).unwrap();
}

/// The end of a run does not wait for it, and no other start gets the folder while it can still write.
#[test]
fn an_end_leaves_a_commit_that_hangs_behind_and_with_it_the_lock() {
    let (dir, writer, is_there, word) = start("end");
    writer.append(some(1)).unwrap();
    comes(&is_there);
    let ended = beside(&writer, JournalWriter::shutdown);
    until(|| writer.append(some(2)).is_err());
    until(|| writer.give_up().is_some());
    assert_eq!(comes(&ended).unwrap_err().to_string(), HANGS);
    drop(writer);
    assert!(InstanceLock::take(&dir).is_err());
    drop(word);
    until(|| InstanceLock::take(&dir).is_ok());
    fs::remove_dir_all(dir.path()).unwrap();
}
