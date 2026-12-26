use super::*;
use crate::market_loop::SECOND;
use crate::market_loop::tests::{FIRST, at, messages, shipped};
use adapters::feed::Next;
use intellect_core::market_types::{FeedCapabilities, HistoryRequest, Provider, SideChange};
use intellect_core::num::Px;
use std::sync::Mutex;
use std::time::Duration;

/// A feed that writes down what it is asked for, and sends nothing by itself.
struct Asked {
    declared: FeedCapabilities,
    calls: Arc<Mutex<Vec<String>>>,
    refuses: bool,
}

impl Asked {
    fn note(&self, call: &str, keys: &[SeriesKey]) -> Result<(), FeedError> {
        let mut keys: Vec<_> = keys.iter().map(SeriesKey::to_string).collect();
        keys.sort();
        let call = format!("{call} {}", keys.join(" "));
        self.calls.lock().unwrap().push(call);
        if self.refuses {
            return Err(FeedError::Unsupported);
        }
        Ok(())
    }
}

impl MarketFeed for Asked {
    fn capabilities(&self) -> &FeedCapabilities {
        &self.declared
    }

    fn subscribe(&mut self, keys: &[SeriesKey]) -> Result<(), FeedError> {
        self.note("begin", keys)
    }

    fn unsubscribe(&mut self, keys: &[SeriesKey]) {
        let _ = self.note("end", keys);
    }

    fn request_chain(&mut self, underlying: UnderlyingId) -> Result<(), FeedError> {
        self.note("chain", &[SeriesKey::Instrument(underlying.into())])
    }

    fn request_history(&mut self, request: HistoryRequest) -> Result<(), FeedError> {
        self.note("history", &[request.series.key])
    }

    fn next(&mut self, _: Duration) -> Next {
        Next::Nothing
    }
}

/// The books on such a feed. The test hands the messages over.
pub(in crate::market_loop) struct Held {
    pub books: Books,
    calls: Arc<Mutex<Vec<String>>>,
}

impl Held {
    /// Nothing has come yet. `refuses`: the feed does nothing of what it is asked.
    fn on_a_feed(now: TsNs, refuses: bool) -> Self {
        Self::of(vec![InstrumentId::Spx, InstrumentId::Vix], now, refuses)
    }

    /// Of a feed that has these instruments.
    pub fn of(instruments: Vec<InstrumentId>, now: TsNs, refuses: bool) -> Self {
        let calls = Arc::default();
        let feed = Asked {
            declared: FeedCapabilities {
                provider: Provider::Synthetic,
                option_quotes: true,
                side_times: true,
                greeks: true,
                max_series: None,
                instruments,
                sequence: false,
                history: vec![PriceBasis::Mid],
                expired_history: false,
            },
            calls: Arc::clone(&calls),
            refuses,
        };
        let registry = Arc::new(Registry::shipped().unwrap());
        let catalogue = Catalogue::shipped().unwrap();
        let books = Books::new(Box::new(feed), registry, &catalogue, shipped(), now);
        Self { books, calls }
    }

    /// After the first second of the day.
    pub fn new() -> Self {
        let mut held = Self::on_a_feed(at(9, 29, 0), false);
        held.takes(FIRST);
        held.asked();
        held
    }

    /// Takes each message of these lines at the moment of its receipt.
    pub fn takes(&mut self, lines: &str) -> Vec<Write> {
        let messages = messages(lines);
        let writes = messages
            .iter()
            .flat_map(|message| self.books.take(Some(message), message.recv_ts));
        writes.collect()
    }

    pub fn takes_event(&mut self, event: FeedEvent, now: TsNs) {
        let mut message = messages("@09:29\n00 alive").remove(0);
        (message.recv_ts, message.event) = (now, event);
        self.books.take(Some(&message), now);
    }

    pub fn waits(&mut self, now: TsNs) -> Vec<Write> {
        self.books.take(None, now)
    }

    /// The provider answers with these bars that it has all of the series from `from` up to now.
    pub fn answers(&mut self, key: SeriesKey, time_frame: TimeFrame, from: TsNs, bars: Vec<Bar>) {
        let now = self.books.now;
        let answer = FeedEvent::Bars {
            series: self.books.series(key, time_frame),
            from,
            to: now,
            bars,
            complete: true,
        };
        self.takes_event(answer, now);
    }

    /// What the feed was asked for since the last call.
    fn asked(&self) -> Vec<String> {
        self.calls.lock().unwrap().drain(..).collect()
    }

    fn quality(&self, instrument: InstrumentId) -> FeedQuality {
        self.books.quotes.quality(instrument).unwrap()
    }

    /// The two-minute bars of 5990C that opened today: open, high, low and close.
    fn bars(&self) -> Vec<[Px; 4]> {
        let key = SeriesKey::Contract(contract("5990:C"));
        let series = self.books.series(key, TimeFrame::Min2);
        let bars = self.books.bars.bars(&series).iter();
        let today = bars.filter(|bar| bar.ts.0 >= at(9, 30, 0).0);
        today
            .map(|it| [it.open, it.high, it.low, it.close])
            .collect()
    }
}

/// Of the day of the session files.
pub(in crate::market_loop) fn contract(strike_and_right: &str) -> ContractId {
    let contract = format!("SPXW:SPX:20270310:{strike_and_right}");
    contract.parse().unwrap()
}

/// Signs of life every ten seconds, from the first of these minutes of 09:00 to the last.
fn alive(minutes: std::ops::RangeInclusive<i64>) -> String {
    let lines = minutes.map(|minute| {
        let seconds = (0..6).map(|ten| format!("\n{ten}0 alive"));
        format!("@09:{minute}{}", seconds.collect::<String>())
    });
    lines.collect::<Vec<_>>().join("\n")
}

fn flat(price: &str) -> [Px; 4] {
    [price.parse().unwrap(); 4]
}

#[test]
fn what_the_feed_declares_is_subscribed_and_then_what_it_lists_for_today() {
    let mut held = Held::on_a_feed(at(9, 29, 0), false);
    assert_eq!(held.asked(), ["begin SPX", "chain SPX", "begin VIX"]);
    held.takes(FIRST);
    let (call, put) = ("SPXW:SPX:20270310:5990:C", "SPXW:SPX:20270310:5990:P");
    assert_eq!(
        held.asked(),
        [format!("begin {call}"), format!("begin {put}")]
    );
    // The same list again, with one that is new, one of tomorrow, and one of the class that
    // settles in the morning and is not traded here.
    let others = [
        "SPXW:SPX:20270310:5995:C",
        "SPXW:SPX:20270311:5990:C",
        "SPX:SPX:20270310:5990:C",
    ];
    let listed = [call, put].into_iter().chain(others);
    let event = FeedEvent::Chain {
        underlying: UnderlyingId::Spx,
        contracts: listed.map(|it| it.parse().unwrap()).collect(),
    };
    held.takes_event(event, at(9, 29, 1));
    assert_eq!(held.asked(), [format!("begin {}", others[0])]);
    let listed = held.books.listed(UnderlyingId::Spx);
    assert_eq!(listed.count(), 4);
}

/// The order of 11 §4: bars up to the receipt, the quote, the bars again; and without a message the
/// bars before the quotes. Each part has a bar that another order makes different.
#[test]
fn a_message_goes_to_the_books_in_the_order_in_which_a_replay_gives_the_same_bars() {
    let mut held = Held::new();
    held.takes(&alive(29..=31));
    held.takes("@09:31\n59 5990C 5.00x1 5.20x1");
    // It came after the end of the first bar and is no part of it.
    held.takes("@09:32\n01 5990C 9.00x1 9.20x1");
    let first = held.bars();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0][3], "5.10".parse().unwrap());
    // The second bar begins with that quote and not with the one before it.
    held.takes("@09:32\n10 alive\n20 alive\n30 alive\n40 alive\n50 alive");
    held.takes(&alive(33..=33));
    held.takes("@09:33\n58 alive");
    // The feed is silent for 16 seconds at the end of this call. It was not when the bar ended.
    held.waits(at(9, 34, 14));
    assert_eq!(held.quality(InstrumentId::Spx), FeedQuality::Stale);
    assert_eq!(held.bars()[1..], [flat("9.10")]);
}

/// The price belongs to the bar that ran when it came, however long it waited to be taken.
#[test]
fn a_message_counts_at_its_receipt_and_no_older_one_sets_the_time_back() {
    let one = |line: &str| messages(line).remove(0);
    let mut held = Held::new();
    held.takes(&alive(29..=31));
    let waited = one("@09:31\n59 5990C 5.00x1 5.20x1");
    held.books.take(Some(&waited), at(9, 32, 1));
    assert_eq!(held.books.now, at(9, 31, 59));
    held.waits(at(9, 32, 1));
    assert_eq!(held.bars()[0][3], "5.10".parse().unwrap());
    // Of a whole state: the value came earlier than what was taken before it.
    let older = one("@09:30\n00 SPX 5990");
    held.books.take(Some(&older), at(9, 32, 2));
    assert_eq!(held.books.now, at(9, 32, 1));
    assert!(held.asked().is_empty());
    // The clock was set back after this one had come. That is said once.
    let before = one("@09:32\n05 SPX 5990");
    held.books.take(Some(&before), at(9, 32, 0));
    assert_eq!(held.books.now, at(9, 32, 0));
    assert_eq!(held.asked().len(), 4);
    held.waits(at(9, 32, 1));
    assert!(held.asked().is_empty());
}

/// `md.exec_quote_max_age_ms`. The bid came alone, four seconds after the ask that stands beside it.
#[test]
fn the_age_that_a_quote_may_have_decides_which_prices_a_bar_has() {
    let price = |text: &str| text.parse::<Px>().unwrap();
    for (max_age, high) in [(3, "4.10"), (4, "4.15")] {
        let mut held = Held::new();
        held.books.limits.bars.quote_max_age = Duration::from_secs(max_age);
        held.takes(&alive(29..=29));
        held.takes("@09:30\n01 5990C 4.00x1 4.20x1");
        let mut bid = messages("@09:30\n05 5990C 4.10x1 4.20x1").remove(0);
        if let FeedEvent::Quote { ask, .. } = &mut bid.event {
            *ask = SideChange::Unchanged;
        }
        held.books.take(Some(&bid), bid.recv_ts);
        held.takes("@09:30\n06 5990C 3.90x1 4.10x1\n10 alive\n20 alive\n30 alive\n40 alive");
        held.takes("@09:30\n50 alive");
        held.takes(&alive(31..=31));
        held.takes("@09:32\n00 alive");
        let expected = ["4.10", high, "4.00", "4.00"].map(price);
        assert_eq!(held.bars(), [expected], "{max_age}");
    }
}

/// `market.feed_stale_s`, for a bar that time closes. The feed falls silent 30 seconds before its end.
#[test]
fn the_time_after_which_a_feed_is_late_decides_which_bars_time_closes() {
    for (stale_after, closed) in [(15, 0), (60, 1)] {
        let mut held = Held::new();
        held.books.limits.bars.feed.stale_after = Duration::from_secs(stale_after);
        held.takes(&alive(29..=30));
        held.takes("@09:31\n00 alive\n10 alive\n20 5990C 5.00x1 5.20x1\n30 alive");
        held.waits(at(9, 32, 0));
        assert_eq!(held.bars().len(), closed, "{stale_after}");
    }
}

/// The same setting for an instrument that is quiet while messages of another one come.
#[test]
fn a_message_judges_every_feed_by_the_time_after_which_it_is_late() {
    for (stale_after, quality) in [(15, FeedQuality::Stale), (60, FeedQuality::Live)] {
        let mut held = Held::new();
        held.books.limits.bars.feed.stale_after = Duration::from_secs(stale_after);
        held.takes("@09:29\n01 VIX 16\n10 SPX 5990\n20 SPX 5990\n30 SPX 5990");
        assert_eq!(held.quality(InstrumentId::Vix), quality, "{stale_after}");
    }
}

/// 11 §3: at the end of the session the registry gives the next session date, and the chain that is
/// watched moves with it. No new list has to come for that.
#[test]
fn from_the_close_on_the_chain_of_the_next_session_is_watched() {
    let mut held = Held::new();
    let of_the_next = ["SPXW:SPX:20270311:5990:C", "SPXW:SPX:20270311:5990:P"];
    let listed = [
        "SPXW:SPX:20270310:5990:C",
        of_the_next[0],
        of_the_next[1],
        "SPXW:SPX:20270312:5990:C",
    ];
    let event = FeedEvent::Chain {
        underlying: UnderlyingId::Spx,
        contracts: listed.map(|it| it.parse().unwrap()).into(),
    };
    held.takes_event(event, at(9, 29, 1));
    held.waits(TsNs(at(16, 0, 0).0 - 1));
    held.asked();
    assert!(!held.books.watches(&of_the_next[0].parse().unwrap()));
    held.waits(at(16, 0, 0));
    assert_eq!(held.asked(), of_the_next.map(|it| format!("begin {it}")));
    // The chain before stays, because this thread does not know what is open in it.
    assert!(held.books.watches(&listed[0].parse().unwrap()));
    held.waits(at(16, 0, 1));
    assert!(held.asked().is_empty());
}

/// Every row of the feed quality in 08, from the start of the subscription on, each with the state
/// before it. Its alert comes with M1-55.
#[test]
fn t_fsm_085_to_090_each_change_of_a_feed_is_kept_for_the_journal() {
    use FeedQuality::{Down, Live, Recovering, Stale, Warming};
    let mut held = Held::of(vec![InstrumentId::Spx], at(9, 29, 0), false);
    held.takes(FIRST);
    held.waits(at(9, 30, 1));
    held.waits(at(9, 30, 2));
    held.takes("@09:30\n03 SPX 5990\n04 SPX 5990\n05 SPX 5990\n06 SPX 5990\n07 SPX 5990");
    let changes = std::mem::take(&mut held.books.changes);
    let steps = changes.iter().map(|change| (change.from, change.to));
    let expected = [
        (None, Warming),
        (Some(Warming), Live),
        (Some(Live), Stale),
        (Some(Stale), Down),
        (Some(Down), Recovering),
        (Some(Recovering), Live),
    ];
    assert_eq!(steps.collect::<Vec<_>>(), expected);
    for change in changes {
        let of = (change.instrument, change.provider);
        assert_eq!(of, (InstrumentId::Spx, Provider::Synthetic));
    }
}

/// The row LIVE → STALE of 08, whose second half is done here, and the rows after it.
#[test]
fn t_fsm_087_a_feed_that_fell_silent_is_subscribed_again_once() {
    use FeedQuality::{Down, Live, Recovering, Stale};
    let mut held = Held::new();
    held.takes("@09:29\n10 VIX 16");
    assert!(held.waits(at(9, 29, 15)).is_empty() && held.asked().is_empty());
    assert_eq!(held.quality(InstrumentId::Spx), Live);
    held.waits(TsNs(at(9, 29, 15).0 + 1));
    assert_eq!(held.quality(InstrumentId::Spx), Stale);
    // Its contracts with it, and nothing of the other instrument, which is not silent.
    let all = "SPX SPXW:SPX:20270310:5990:C SPXW:SPX:20270310:5990:P";
    assert_eq!(held.asked(), [format!("end {all}"), format!("begin {all}")]);
    assert_eq!(held.quality(InstrumentId::Vix), Live);
    held.takes("@09:29\n20 VIX 16\n30 VIX 16\n40 VIX 16\n50 VIX 16");
    held.waits(at(9, 30, 0));
    assert_eq!(held.quality(InstrumentId::Spx), Stale);
    held.waits(TsNs(at(9, 30, 0).0 + 1));
    assert_eq!(held.quality(InstrumentId::Spx), Down);
    held.takes("@09:30\n01 SPX 5990");
    assert_eq!(held.quality(InstrumentId::Spx), Recovering);
    held.takes("@09:30\n02 SPX 5990\n03 SPX 5990\n04 SPX 5990");
    assert_eq!(held.quality(InstrumentId::Spx), Live);
    assert!(held.asked().is_empty());
}

/// A contract that is quiet says nothing by itself, so nobody knows the age of its quote then.
#[test]
fn after_a_step_back_of_the_clock_everything_is_subscribed_again() {
    let mut held = Held::new();
    held.waits(at(9, 29, 5));
    assert!(held.asked().is_empty());
    held.waits(at(9, 29, 4));
    let spx = "SPX SPXW:SPX:20270310:5990:C SPXW:SPX:20270310:5990:P";
    let calls = ["end", "begin"].map(|call| format!("{call} {spx}"));
    let vix = ["end VIX", "begin VIX"].map(str::to_owned);
    assert_eq!(held.asked(), [calls, vix].concat());
    held.waits(at(9, 29, 5));
    assert!(held.asked().is_empty());
}

#[test]
fn a_feed_that_refuses_a_request_leaves_the_books_as_they_are() {
    let mut held = Held::on_a_feed(at(9, 29, 0), true);
    held.takes(FIRST);
    assert_eq!(held.quality(InstrumentId::Spx), FeedQuality::Live);
    held.waits(at(9, 29, 16));
    assert_eq!(held.quality(InstrumentId::Spx), FeedQuality::Stale);
}

/// The oldest bar that stays, by what the write is about.
fn kept(writes: &[Write]) -> Vec<(Kept, TsNs)> {
    let kept = writes.iter().filter_map(|write| match write {
        Write::Forget(kept, oldest) => Some((*kept, *oldest)),
        Write::Bars(_) => None,
    });
    kept.collect()
}

#[test]
fn old_bars_go_once_for_each_session() {
    let registry = Registry::shipped().unwrap();
    let catalogue = Catalogue::shipped().unwrap();
    let retention = Retention::new(catalogue.rules(), 10);
    let mut held = Held::on_a_feed(at(9, 29, 0), false);
    let first = kept(&held.waits(at(9, 29, 0)));
    // The contracts of SPX, and each time frame of the two instruments but that of a day: the
    // longest condition reads more days than the calendar knows, so none of them goes.
    assert_eq!(first.len(), 1 + 2 * (TIME_FRAMES.len() - 1));
    let daily = |(kept, _): &(Kept, TsNs)| matches!(kept, Kept::BarsOf(_, TimeFrame::Day1));
    assert!(!first.iter().any(daily));
    let options = |now| {
        let oldest = retention.options(&registry, UnderlyingId::Spx, now);
        (Kept::OptionsOf(UnderlyingId::Spx), oldest.unwrap())
    };
    assert_eq!(first[0], options(at(9, 29, 0)));
    for (kept, oldest) in &first[1..] {
        let Kept::BarsOf(instrument, time_frame) = *kept else {
            panic!("{kept:?}");
        };
        let (now, none) = (at(9, 29, 0), None);
        let expected = retention.underlying(&registry, instrument, time_frame, now, none);
        assert_eq!(*oldest, expected.unwrap());
    }
    assert!(kept(&held.waits(at(9, 30, 0))).is_empty());
    assert!(kept(&held.waits(TsNs(at(16, 0, 0).0 - 1))).is_empty());
    // The regular session is over, so the next one counts.
    let next = kept(&held.waits(at(16, 0, 0)));
    assert_eq!(next[0], options(at(16, 0, 0)));
    assert!(next[0].1.0 > first[0].1.0);
    assert!(kept(&held.waits(at(16, 1, 0))).is_empty());
}

/// Nobody knows then which session a bar belongs to, or how many lie between two days.
#[test]
fn nothing_is_deleted_while_the_calendar_does_not_know_how_old_a_bar_is() {
    const DAY: i64 = 86_400 * SECOND;
    // 2026-01-05, the second session of the calendar, and a day after its last one.
    let (early, late) = (at(12, 0, 0).0 - 429 * DAY, at(12, 0, 0).0 + 400 * DAY);
    let mut held = Held::on_a_feed(TsNs(early), false);
    let writes = kept(&held.waits(TsNs(early)));
    let of_options = |(kept, _): &(Kept, TsNs)| matches!(kept, Kept::OptionsOf(_));
    assert!(!writes.iter().any(of_options), "{writes:?}");
    let mut held = Held::on_a_feed(TsNs(late), false);
    assert!(held.waits(TsNs(late)).is_empty());
}

/// Forty bars of 5990C of yesterday, up to its close. The price falls for thirty of them and then
/// rises, each time by a cent. The momentum is below zero then, and above its signal already.
pub(in crate::market_loop) fn history() -> String {
    of_yesterday("2m", "14:40", (171..=200).rev().chain(172..=181))
}

/// The bars of 5990C from this time of yesterday on, each with one price, in cents.
fn of_yesterday(time_frame: &str, from: &str, cents: impl Iterator<Item = i64>) -> String {
    let bars = cents.map(|cent| {
        let price = format!("{}.{:02}", cent / 100, cent % 100);
        format!(" {}", vec![price; 4].join("/"))
    });
    let bars = bars.collect::<String>();
    format!("@09:29\n00 bars 5990C {time_frame} MID -1/{from} 0/09:29\n- -1/{from}{bars}")
}

#[test]
fn a_moxy_is_that_of_the_bucket_that_ended_last() {
    let mut held = Held::new();
    let call = contract("5990:C");
    assert_eq!(held.books.newest_moxy(&call), None);
    let writes = held.takes(&history());
    // The bars of the provider are stored too.
    let series = held
        .books
        .series(SeriesKey::Contract(call.clone()), TimeFrame::Min2);
    let [Write::Bars(sets)] = &writes[..] else {
        panic!("{writes:?}");
    };
    assert_eq!(
        sets[..],
        [(series.clone(), held.books.bars.bars(&series).to_vec())]
    );
    assert_eq!(sets[0].1.len(), 40);
    let rises = MoxyState {
        bull: true,
        up: true,
        above_zero: false,
    };
    assert_eq!(held.books.newest_moxy(&call), Some(rises));
    assert_eq!(held.books.newest_moxy(&contract("5990:P")), None);
    // Those of five minutes fall all the time, and are no part of it.
    held.takes(&of_yesterday("5m", "12:40", (161..=200).rev()));
    assert_eq!(held.books.newest_moxy(&call), Some(rises));
    // Nobody quoted in the first bucket of today, so it has no bar, and the newest is not its.
    held.takes(&alive(29..=31));
    assert_eq!(held.books.newest_moxy(&call), Some(rises));
    held.takes("@09:32\n00 alive");
    assert_eq!(held.books.newest_moxy(&call), None);
}
