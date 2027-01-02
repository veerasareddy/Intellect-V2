//! The search on many threads. The threads go on from the states of one chunk of the open ones,
//! each state alone and with the ways found before the chunk; the search takes what they found in
//! the order of the states. A thread whose judgement breaks says nothing: the search goes on from
//! that state once more on its own thread, where the judgement breaks as it does on one thread,
//! with its message and its way there, or not at all when the search ends before that state.
use super::rows::row;
use super::{Found, Row, Run, Step, Way, comes_to_rest, goes_on_from, rebuilt, search_in};
use std::cell::Cell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::num::NonZeroUsize;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::Once;
use std::sync::atomic::{AtomicUsize, Ordering};

/// How many open states the threads go on from at once.
const CHUNK: usize = 4096;
/// The most threads that a search takes when it is not told how many.
const MOST: usize = 12;
const THREADS: &str = "INTELLECT_SEARCH_THREADS";

thread_local! {
    /// The thread goes on from states of a search, whose own thread says what breaks.
    static QUIET: Cell<bool> = const { Cell::new(false) };
}

/// Keeps the threads of the searches quiet when a judgement breaks.
static HOOK: Once = Once::new();

/// How many threads a search takes: `INTELLECT_SEARCH_THREADS`, or else one for each core, at most
/// `MOST`. With one the search goes on from each state itself, one after the other.
pub(super) fn threads() -> usize {
    match std::env::var(THREADS) {
        Ok(text) => text
            .parse::<NonZeroUsize>()
            .unwrap_or_else(|_| panic!("{THREADS}={text} is no number of threads"))
            .get(),
        Err(_) => std::thread::available_parallelism()
            .map_or(1, NonZeroUsize::get)
            .min(MOST),
    }
}

/// How many open states are gone on from at once.
pub(super) const fn chunk(threads: usize) -> usize {
    if threads == 1 { 1 } else { CHUNK }
}

/// A start of its own for each thread: a run is not shared between threads. One thread has none.
pub(super) fn starts(start: &Run, threads: usize) -> Vec<Run> {
    if threads == 1 {
        return Vec::new();
    }
    HOOK.call_once(|| {
        let says = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if !is_quiet() {
                says(info);
            }
        }));
    });
    (0..threads).map(|_| start.copy(0)).collect()
}

pub(super) fn is_quiet() -> bool {
    QUIET.get()
}

/// Goes on from each state of the chunk, on all threads at once: each state, made again, and where
/// it leads. `None` where a judgement broke, and for each state when there are no threads.
pub(super) fn goes_on(
    starts: &mut [Run],
    row: &Row,
    ways: &[Way],
    chunk: &[usize],
    judge: fn(&Run),
) -> Vec<Option<(Run, Step)>> {
    let mut gone_on: Vec<Option<(Run, Step)>> = chunk.iter().map(|_| None).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        let threads: Vec<_> = starts
            .iter_mut()
            .map(|start| {
                let next = &next;
                scope.spawn(move || {
                    QUIET.set(true);
                    let start = &*start;
                    let mut done = Vec::new();
                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        let Some(&number) = chunk.get(at) else {
                            return done;
                        };
                        let tried = catch_unwind(AssertUnwindSafe(|| {
                            let node = rebuilt(start, ways, number);
                            let step = goes_on_from(row, ways, number, &node, judge);
                            (node, step)
                        }));
                        done.push((at, tried.ok()));
                    }
                })
            })
            .collect();
        for thread in threads {
            let done = thread.join().unwrap_or_else(|panic| resume_unwind(panic));
            for (at, tried) in done {
                gone_on[at] = tried;
            }
        }
    });
    gone_on
}

/// With many threads a search finds what it finds with one: the same states in the same order, as
/// many at rest, and it comes to its end as well.
#[test]
#[ignore = "deep"]
fn many_threads_search_as_one() {
    for no in [7, 19, 21, 22, 26] {
        let row = row(no);
        let [one, many] = [1, 8].map(|threads| in_order(&row, threads));
        println!("search {no}: {:?}", one.0);
        assert!(one.0.is_complete, "search {no}");
        assert_eq!(one, many, "search {no}");
    }
}

/// What the search found, how many states it visited, and the keys of them in their order.
fn in_order(row: &Row, threads: usize) -> (Found, usize, u64) {
    let (mut visited, mut keys) = (0, DefaultHasher::new());
    let found = search_in(row, threads, comes_to_rest, &mut |node| {
        visited += 1;
        node.key().hash(&mut keys);
        true
    });
    (found, visited, keys.finish())
}

/// A judgement that breaks on many threads breaks as on one: at the same state, with the same
/// message. Here every state at rest breaks it, and the first of them in their order names itself.
/// The row is No. 26 of the record, whose states come to rest.
#[test]
fn a_judgement_breaks_at_the_same_state_on_many_threads() {
    let row = row(26);
    let [one, many] = [1, 8].map(|threads| {
        let search = || search_in(&row, threads, breaks, &mut |_| true);
        let broken = catch_unwind(AssertUnwindSafe(search)).err();
        broken.and_then(|it| it.downcast::<String>().ok())
    });
    assert!(one.is_some());
    assert_eq!(one, many);
}

fn breaks(node: &Run) {
    panic!("broken on purpose at {}", node.key());
}
