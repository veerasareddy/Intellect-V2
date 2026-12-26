//! Which pages still read what they get (19 §5). A page with a subscription gets a heartbeat every
//! 2 s and answers each one with the call `heartbeat`. One that has not made this call for 5 s is
//! silent and gets nothing more, not even a heartbeat, until the bridge begins its topics again.
//! One with a topic that has ended by itself gets no heartbeat either: that would tell it that its
//! figures are current. When all have ended it is like a new page: a topic that it follows since
//! then begins at once.

use api::envelope::Heartbeat;
use api::ops::transport::Topic;
use runtime::engine::{Clock, MonoNs};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

const BEAT: Duration = Duration::from_secs(2);
/// In nanoseconds.
const SILENT: i64 = 5_000_000_000;

/// Hands a message to a page. `false` says that it takes no more.
pub(super) type ToPage = Arc<dyn Fn(String) -> bool + Send + Sync>;

pub(super) struct Pages {
    clock: Arc<dyn Clock>,
    /// By the label of the window. A page without a subscription is not here.
    pages: Mutex<BTreeMap<String, Page>>,
}

struct Page {
    /// Its last call, or its first subscription.
    heard: MonoNs,
    /// The oldest first.
    topics: Vec<Followed>,
}

/// One subscription of a page.
struct Followed {
    topic: Topic,
    to_page: ToPage,
    /// By itself, and the bridge has not begun it again.
    has_ended: bool,
}

impl Pages {
    /// Their heartbeat ends with the last user of the value.
    pub(super) fn start(clock: Arc<dyn Clock>) -> Arc<Self> {
        let pages = Arc::new(Self {
            clock,
            pages: Mutex::default(),
        });
        let beating = Arc::downgrade(&pages);
        thread::spawn(move || {
            loop {
                thread::sleep(BEAT);
                let Some(pages) = beating.upgrade() else {
                    return;
                };
                pages.beat();
            }
        });
        pages
    }

    pub(super) fn add(&self, window: &str, topic: Topic, to_page: ToPage) {
        let mut pages = self.pages();
        let now = self.clock.mono_ns();
        let page = pages.entry(window.to_owned()).or_insert_with(|| Page {
            heard: now,
            topics: Vec::new(),
        });
        // Nothing that it followed before goes on, so this is its first subscription again.
        if page.topics.iter().all(|followed| followed.has_ended) {
            page.heard = now;
        }
        page.topics.push(Followed {
            topic,
            to_page,
            has_ended: false,
        });
    }

    pub(super) fn remove(&self, window: &str, topic: &Topic) {
        let mut pages = self.pages();
        let Some(page) = pages.get_mut(window) else {
            return;
        };
        page.topics.retain(|followed| followed.topic != *topic);
        if page.topics.is_empty() {
            pages.remove(window);
        }
    }

    /// This topic of the page has ended by itself.
    pub(super) fn end(&self, window: &str, topic: &Topic) {
        if let Some(page) = self.pages().get_mut(window) {
            let of_topic = |followed: &&mut Followed| followed.topic == *topic;
            page.topics
                .iter_mut()
                .filter(of_topic)
                .for_each(|followed| followed.has_ended = true);
        }
    }

    /// Whether a message of this topic goes to the page.
    pub(super) fn takes(&self, window: &str, topic: &Topic) -> bool {
        self.pages().get(window).is_none_or(|page| {
            let mut topics = page.topics.iter();
            let has_ended = topics.any(|followed| followed.topic == *topic && followed.has_ended);
            !has_ended && !self.is_late(page)
        })
    }

    /// The page has made the call. `false` for one that is silent already, which stays so because
    /// it has missed messages, and for one without a subscription.
    pub(super) fn hear(&self, window: &str) -> bool {
        let mut pages = self.pages();
        let page = pages.get_mut(window).filter(|page| !self.has_lost(page));
        page.map(|page| page.heard = self.clock.mono_ns()).is_some()
    }

    /// Whether its topics have to begin again when it makes the call.
    pub(super) fn is_silent(&self, window: &str) -> bool {
        self.pages()
            .get(window)
            .is_some_and(|page| self.has_lost(page))
    }

    pub(super) fn topics(&self, window: &str) -> Vec<(Topic, ToPage)> {
        let pages = self.pages();
        let followed = pages.get(window).map(|page| &page.topics);
        let followed = followed.into_iter().flatten();
        followed
            .map(|followed| (followed.topic.clone(), Arc::clone(&followed.to_page)))
            .collect()
    }

    fn has_lost(&self, page: &Page) -> bool {
        self.is_late(page) || page.topics.iter().any(|followed| followed.has_ended)
    }

    /// Read while the pages are locked, so nobody sees a page speak that another one saw silent.
    fn is_late(&self, page: &Page) -> bool {
        self.clock.mono_ns().0.saturating_sub(page.heard.0) >= SILENT
    }

    /// One for each page, on the channel of its oldest subscription.
    fn beat(&self) {
        let heartbeat = Heartbeat::at(self.clock.ts_ns());
        let Ok(heartbeat) = serde_json::to_string(&heartbeat) else {
            return;
        };
        let reading: Vec<ToPage> = {
            let pages = self.pages();
            let reading = pages.values().filter(|page| !self.has_lost(page));
            let first = |page: &Page| page.topics.first().map(|first| Arc::clone(&first.to_page));
            reading.filter_map(first).collect()
        };
        for to_page in reading {
            // Its subscription notices a page that takes no more.
            let _ = to_page(heartbeat.clone());
        }
    }

    fn pages(&self) -> MutexGuard<'_, BTreeMap<String, Page>> {
        self.pages.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use runtime::engine::TsNs;
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::sync::mpsc::{Receiver, channel};

    /// The time in milliseconds, set by the test.
    struct ByHand(AtomicI64);

    impl Clock for ByHand {
        fn ts_ns(&self) -> TsNs {
            TsNs(1_794_493_859_000_000_000)
        }

        fn mono_ns(&self) -> MonoNs {
            MonoNs(self.0.load(Ordering::SeqCst) * 1_000_000)
        }
    }

    impl ByHand {
        fn set(&self, ms: i64) {
            self.0.store(ms, Ordering::SeqCst);
        }
    }

    /// Without the thread, so that only the test makes a beat.
    fn pages() -> (Pages, Arc<ByHand>) {
        let clock = Arc::new(ByHand(AtomicI64::new(1_000)));
        let pages = Pages {
            clock: clock.clone(),
            pages: Mutex::default(),
        };
        (pages, clock)
    }

    fn add(pages: &Pages, window: &str, topic: Topic) -> Receiver<String> {
        let (send, messages) = channel();
        let to_page: ToPage = Arc::new(move |message| send.send(message).is_ok());
        pages.add(window, topic, to_page);
        messages
    }

    fn quotes() -> Topic {
        Topic::Quotes("SPX".to_owned())
    }

    #[test]
    fn a_heartbeat_goes_to_each_page_once_on_its_oldest_subscription() {
        let (pages, _clock) = pages();
        let [first, second] = [Topic::Config, quotes()].map(|topic| add(&pages, "main", topic));
        let other = add(&pages, "other", quotes());
        pages.beat();
        let written = r#"{"v":1,"kind":"heartbeat","ts_ns":1794493859000000000}"#;
        assert_eq!(first.try_iter().collect::<Vec<_>>(), [written]);
        assert_eq!(second.try_iter().count(), 0);
        assert_eq!(other.try_iter().collect::<Vec<_>>(), [written]);
        pages.remove("main", &Topic::Config);
        pages.beat();
        assert_eq!(first.try_iter().count(), 0);
        assert_eq!(second.try_iter().collect::<Vec<_>>(), [written]);
        pages.remove("main", &quotes());
        pages.beat();
        assert_eq!(second.try_iter().count(), 0);
        assert!(pages.topics("main").is_empty());
    }

    #[test]
    fn a_page_is_silent_5_seconds_after_its_last_call_and_then_a_call_is_too_late() {
        let (pages, clock) = pages();
        let messages = add(&pages, "main", Topic::Config);
        // A later subscription is no answer.
        clock.set(5_999);
        assert!(!pages.is_silent("main"));
        add(&pages, "main", quotes());
        assert!(pages.hear("main"));
        clock.set(10_998);
        assert!(!pages.is_silent("main"));
        pages.beat();
        assert_eq!(messages.try_iter().count(), 1);
        clock.set(10_999);
        let _other = add(&pages, "other", Topic::Config);
        assert!(pages.is_silent("main") && !pages.is_silent("other"));
        pages.beat();
        assert_eq!(messages.try_iter().count(), 0);
        assert!(!pages.hear("main"));
        assert!(pages.is_silent("main"));
        // Only a page that begins again is heard again.
        let topics = pages.topics("main");
        let named: Vec<_> = topics.iter().map(|(topic, _)| topic.clone()).collect();
        assert_eq!(named, [Topic::Config, quotes()]);
        for topic in &named {
            assert!(pages.is_silent("main"));
            pages.remove("main", topic);
        }
        add(&pages, "main", Topic::Config);
        assert!(!pages.is_silent("main"));
        assert!(!pages.is_silent("no page"));
        assert!(!pages.hear("no page"));
        assert!(pages.topics("no page").is_empty());
    }

    #[test]
    fn the_5_seconds_of_a_page_count_from_its_first_subscription() {
        let (pages, clock) = pages();
        let messages = add(&pages, "main", Topic::Config);
        clock.set(5_999);
        let _second = add(&pages, "main", quotes());
        pages.beat();
        assert_eq!(messages.try_iter().count(), 1);
        clock.set(6_000);
        assert!(pages.is_silent("main"));
        pages.beat();
        assert_eq!(messages.try_iter().count(), 0);
    }

    /// The page still answers, and a heartbeat would say that its figures are current.
    #[test]
    fn a_page_whose_topic_has_ended_by_itself_is_silent_until_it_begins_again() {
        let (pages, _clock) = pages();
        let messages = [Topic::Config, quotes()].map(|topic| add(&pages, "main", topic));
        let other = add(&pages, "other", Topic::Config);
        pages.end("main", &quotes());
        pages.end("no page", &quotes());
        pages.beat();
        assert!(messages.iter().all(|topic| topic.try_iter().count() == 0));
        assert_eq!(other.try_iter().count(), 1);
        assert!(pages.is_silent("main") && !pages.hear("main"));
        assert!(pages.takes("main", &Topic::Config) && !pages.takes("main", &quotes()));
        assert!(pages.hear("other") && !pages.is_silent("no page"));
        assert!(pages.takes("other", &Topic::Config) && pages.takes("no page", &quotes()));
    }

    /// The owner signs in again, at once or after a long time, and the page follows its topics
    /// again one after the other. It gets a heartbeat only when nothing old is left.
    #[test]
    fn a_topic_that_a_page_follows_again_begins_at_once() {
        for away in [0, 60_000] {
            let (pages, clock) = pages();
            let topics = [Topic::Config, quotes()];
            let _old = topics.clone().map(|topic| add(&pages, "main", topic));
            topics.iter().for_each(|topic| pages.end("main", topic));
            clock.set(1_000 + away);
            let again = topics.map(|topic| {
                assert!(pages.is_silent("main") && !pages.takes("main", &topic));
                pages.beat();
                pages.remove("main", &topic);
                let again = add(&pages, "main", topic.clone());
                assert!(pages.takes("main", &topic));
                again
            });
            assert!(again.iter().all(|topic| topic.try_iter().count() == 0));
            pages.beat();
            assert_eq!(again[0].try_iter().count(), 1);
            assert!(!pages.is_silent("main") && pages.hear("main"));
        }
    }

    /// Only the call `heartbeat` says that a page reads again, and no other one (19 §5).
    #[test]
    fn a_silent_page_gets_nothing_of_a_topic_that_it_follows_since_then() {
        let (pages, clock) = pages();
        let _old = add(&pages, "main", Topic::Config);
        clock.set(60_000);
        let _new = add(&pages, "main", quotes());
        assert!(!pages.takes("main", &quotes()) && !pages.takes("main", &Topic::Config));
        assert!(pages.is_silent("main") && !pages.hear("main"));
    }

    /// Whoever takes the message can wait for something that waits for the list.
    #[test]
    fn a_heartbeat_is_sent_while_the_list_is_free() {
        let (pages, _clock) = pages();
        let pages = Arc::new(pages);
        let (asks, (send, heard)) = (Arc::downgrade(&pages), channel());
        let to_page: ToPage = Arc::new(move |_| {
            let pages = asks.upgrade().unwrap();
            send.send(pages.pages.try_lock().is_ok()).is_ok()
        });
        pages.add("main", Topic::Config, to_page);
        pages.beat();
        assert!(heard.recv().unwrap());
    }
}
