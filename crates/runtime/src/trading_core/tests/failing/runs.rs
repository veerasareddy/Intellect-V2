//! Random runs in which the journal and the emergency log fail and come back at any moment, and a
//! crash can end the run at any lap.

use super::*;
use intellect_core::trading_types::ReportedStatus;
use trading::account::LimitAt;

/// A small generator, so that a run is the same each time (SplitMix64).
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (mixed ^ (mixed >> 31)) % sides
    }

    fn of<'a, T>(&mut self, all: &'a [T]) -> Option<&'a T> {
        let sides = u64::try_from(all.len()).unwrap();
        (sides > 0).then(|| &all[usize::try_from(self.roll(sides)).unwrap()])
    }
}

/// What a run met, so that no run is taken for a proof that met nothing.
#[derive(Debug, Default)]
struct Met {
    failures: u32,
    resumes: u32,
    refused: u32,
    restarts: u32,
    exits_in_the_file: usize,
    /// Sells that no record named, and those of them whose cancel went into the file.
    found: u32,
    found_in_the_file: usize,
    bought: i64,
}

struct Run {
    both: Both,
    dice: Dice,
    /// The bid of the call, in cents.
    bid: u64,
    met: Met,
}

fn dollars(cents: u64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

impl Run {
    fn quotes(&mut self) {
        let step = self.dice.roll(9) * 10;
        self.bid = (self.bid + step).saturating_sub(40).clamp(50, 800);
        let (bid, ask) = (dollars(self.bid), dollars(self.bid + 10));
        self.both.bench.quote((CALL, &bid, &ask));
    }

    fn trades(&self) -> Vec<TradeId> {
        let mut all = self.both.records_of_the_core();
        all.extend(self.both.file());
        let mut trades: Vec<_> = all
            .iter()
            .filter_map(created)
            .map(|it| it.trade_id)
            .collect();
        trades.sort_unstable();
        trades.dedup();
        trades
    }

    fn orders(&self) -> Vec<OrderId> {
        let inner = self.both.bench.venue.lock();
        let placed = inner.sent.iter().filter(|it| it.kind == "place");
        placed.map(|it| it.order).collect()
    }

    /// Something that the owner, the market or the broker does. Nothing here waits for a log.
    fn acts(&mut self) {
        let trade_id = {
            let trades = self.trades();
            self.dice.of(&trades).copied()
        };
        let order_id = {
            let orders = self.orders();
            self.dice.of(&orders).copied()
        };
        match (self.dice.roll(13), trade_id, order_id) {
            (0..=2, ..) => self.quotes(),
            (3, ..) => {
                let offer = self.both.bench.offer(CALL);
                let _ = self.both.bench.hands_over(offer);
                self.both.bench.lap();
            }
            (4, _, Some(order)) => {
                let fill = Fill {
                    qty: Qty::new(1 + i64::try_from(self.dice.roll(3)).unwrap()),
                    px: px(&dollars(self.bid)),
                };
                // It fills as a broker fills: an order that works there, and no more than its rest.
                // The core can know less than that, for example while the link is lost.
                let broker = &mut self.both.bench.venue.lock().broker;
                if fill.qty.get() <= broker.rest_of(order) {
                    broker.act(Act::OrderFilled { order, fill }).unwrap();
                }
            }
            (5, _, Some(order_id)) => {
                let own = owner_command(self.both.next());
                let _ = self
                    .both
                    .bench
                    .answer(|core| core.cancel(own, order_id, CancelCause::Owner));
            }
            (6, Some(trade_id), _) => self.both.decides(flatten(trade_id)),
            (7, Some(trade_id), _) => {
                let policy = match self.dice.roll(5) {
                    0 | 1 => Policy::SystemManaged,
                    2 => Policy::ProtectionOnly,
                    _ => Policy::UserManaged {
                        with_target: self.dice.roll(2) == 0,
                    },
                };
                self.both.decides(What::Policy { trade_id, policy });
            }
            (8, Some(trade_id), _) => {
                let at = LimitAt::Price(px(&dollars(self.bid + 20)));
                self.both.decides(What::LimitExit { trade_id, at });
            }
            (9, Some(trade_id), _) => self.both.decides(What::StopExit {
                trade_id,
                stop: StopExit::HardStop,
                record: None,
            }),
            // The time stop moves the target, up or down.
            (10, ..) => self.minutes_go_by(),
            (11, ..) => self.a_sell_is_found(),
            _ => self.quotes(),
        }
    }

    /// Once in a run, and mostly while no log or only the file takes records. No bid reaches it, so
    /// that it cannot fill before its cancel arrives.
    fn a_sell_is_found(&mut self) {
        let like = self.both.records_of_the_core().iter().find_map(created);
        let Some(like) = like.filter(|_| self.is_connected() && self.met.found == 0) else {
            return;
        };
        self.met.found = 1;
        let qty = 1 + u32::try_from(self.dice.roll(30)).unwrap();
        places_without_a_record(&self.both, &like, (Side::Sell, qty), "9.00");
    }

    fn minutes_go_by(&mut self) {
        for _ in 0..1 + self.dice.roll(6) {
            self.quotes();
            self.both.bench.advance(Duration::from_secs(30));
            for _ in 0..4 {
                self.both.bench.lap();
            }
        }
    }

    fn is_connected(&self) -> bool {
        self.both.bench.core.world.link.is_connected()
    }

    /// What was decided while the commit hung is taken back when it fails. That is where an order can
    /// be left with a cause or a word that no longer counts, so the runs do most of it here.
    fn a_commit_sticks_and_fails(mut self) -> Self {
        // The time stop is judged after some minutes, and moves the target of a position once.
        let raises = self.dice.roll(2) == 0;
        let held = hold(&self.both.bench.temp.0).unwrap();
        let poison = self.both.poison();
        let _ = self.both.bench.journal.hand_over(vec![poison]);
        if raises {
            self.the_target_goes_up();
        } else {
            for _ in 0..1 + self.dice.roll(2) {
                self.the_owner_speaks();
                self.both.bench.lap();
            }
        }
        for _ in 0..self.dice.roll(3) {
            self.acts();
        }
        drop(held);
        self.both.journal_fails();
        self.both.settles();
        match self.dice.roll(4) {
            0 => {}
            // An exit is decided, and it may not wait for the Resume.
            _ if raises => {
                self.answers_again();
                for trade_id in self.trades() {
                    self.both.decides(flatten(trade_id));
                }
                self.both.goes_on(100);
                if self.is_connected() {
                    self.every_exit_leaves_or_says_why();
                }
            }
            // A start after the Resume finds what the owner said last.
            _ => {
                self.answers_again();
                self.both.goes_on(12);
                self.sees_the_file();
                if self.both.resumes().is_ok() {
                    self.met.resumes += 1;
                    self.both.goes_on(12);
                    self = self.starts_again();
                    self.both.goes_on(1_500);
                    self.every_position_has_an_exit_or_a_reason();
                }
            }
        }
        self
    }

    fn starts_again(mut self) -> Self {
        self.met.restarts += 1;
        Self {
            both: self.both.restarts(),
            bid: 370,
            ..self
        }
    }

    fn the_target_goes_up(&mut self) {
        for _ in 0..14 {
            self.both.bench.quote((CALL, "4.40", "4.50"));
            self.both.bench.advance(Duration::from_secs(30));
            for _ in 0..4 {
                self.both.bench.lap();
            }
            if !self.both.bench.core.waiting.is_empty() {
                return;
            }
        }
    }

    /// A takeover, or the cancel of a sell that is one, and mostly a newer word behind it.
    fn the_owner_speaks(&mut self) {
        let Some(sell) = self.a_working_sell() else {
            return;
        };
        let trade_id = sell.trade_id;
        if self.dice.roll(2) == 0 {
            let own = owner_command(self.both.next());
            let bench = &mut self.both.bench;
            let _ = bench.answer(|core| core.cancel(own, sell.order_id, CancelCause::Owner));
        } else {
            self.both.decides(takeover(&sell));
        }
        self.both.bench.lap();
        let policy = match self.dice.roll(4) {
            0 => return,
            1 => Policy::UserManaged { with_target: true },
            _ => Policy::SystemManaged,
        };
        self.both.decides(What::Policy { trade_id, policy });
    }

    fn a_working_sell(&mut self) -> Option<OrderCreated> {
        let account = self.both.bench.core.seats[0].account();
        let orders = self.orders().into_iter().filter_map(|id| account.order(id));
        let sells =
            orders.filter(|order| order.created().terms.side == Side::Sell && order.open_qty() > 0);
        let sells: Vec<_> = sells.map(|order| order.created().clone()).collect();
        self.dice.of(&sells).cloned()
    }

    fn answers_again(&mut self) {
        let held = {
            let mut answers = self.both.answers.lock().unwrap();
            answers.hangs = false;
            answers.fails = false;
            mem::take(&mut answers.held)
        };
        held.into_iter()
            .for_each(|it| self.both.bench.to_core.told(it));
    }

    fn goes_on(mut self) -> Self {
        let has_failed = self.both.bench.core.has_failed;
        match self.dice.roll(16) {
            0 if !has_failed => {
                self.met.failures += 1;
                self.both.journal_fails();
            }
            1 | 12 | 13 if !has_failed && self.is_connected() => {
                self.met.failures += 1;
                self = self.a_commit_sticks_and_fails();
            }
            2 => self.both.answers.lock().unwrap().fails = true,
            3 => self.both.answers.lock().unwrap().hangs = true,
            4 | 5 => self.answers_again(),
            6 | 7 if has_failed => {
                self.sees_the_file();
                match self.both.resumes() {
                    Ok(()) => self.met.resumes += 1,
                    Err(_) => self.met.refused += 1,
                }
            }
            8 => {
                let engaged = self.dice.roll(2) == 0;
                let _ = self.both.presses(engaged);
            }
            9 => self
                .both
                .goes_on(1 + u32::try_from(self.dice.roll(25)).unwrap()),
            10 => match self.is_connected() {
                true => self.both.bench.loses_the_venue(),
                false => self.both.bench.finds_the_venue(),
            },
            11 if self.dice.roll(3) == 0 => {
                self.sees_the_file();
                self = self.starts_again();
            }
            _ => self.acts(),
        }
        match self.dice.roll(3) {
            0 => {
                for _ in 0..self.dice.roll(4) {
                    self.both.bench.lap();
                }
            }
            _ => self.both.settles(),
        }
        self
    }

    /// How many exits have their record in the emergency log and not in the journal.
    fn sees_the_file(&mut self) {
        let sells = self.both.file().into_iter();
        let sells = sells.filter(|it| created(it).is_some_and(|it| it.terms.side == Side::Sell));
        self.met.exits_in_the_file += sells.count();
        let file = self.both.file();
        let mut found = file.iter().filter_map(created);
        let found = found.find(|it| it.purpose == OrderPurpose::Unknown);
        if let Some(found) = found {
            // Never without its cancel (ADR-0058).
            assert!(
                file.iter()
                    .any(|it| is_about(it, found.order_id) && created(it).is_none())
            );
            self.met.found_in_the_file += 1;
        }
    }

    /// By the last word of the broker itself: no more was sold than bought, and what works there can
    /// sell no more than is held. A sell that was found can be too much until its cancel arrives.
    fn sells_no_more_than_it_holds(&self, counts_the_found: bool) {
        let inner = self.both.bench.venue.lock();
        let held: i64 = inner.traded.values().sum();
        assert!(held >= 0, "more was sold than bought: {held}");
        if !self.is_connected() {
            return;
        }
        let working = inner.orders.values().filter_map(|it| {
            let terms = it.terms.as_ref()?;
            let is_found = it
                .ids
                .client_ref
                .as_ref()
                .map(ToString::to_string)
                .as_deref()
                == Some(FOUND);
            let is_one = it.status == ReportedStatus::Working
                && terms.side == Side::Sell
                && (counts_the_found || !is_found);
            is_one.then(|| terms.qty.get() - it.filled.map_or(0, Qty::get))
        });
        let sells: i64 = working.sum();
        assert!(sells <= held, "{sells} are to be sold, {held} are held");
    }

    /// Everything works again, and the owner resumes. Then nothing may be left hanging.
    fn ends(mut self) -> Met {
        self.answers_again();
        self.both.goes_on(12);
        self.sees_the_file();
        if !self.is_connected() {
            self.both.bench.finds_the_venue();
        }
        self.both.settles();
        self.both.bench.show(&MARKET);
        // Until the Resume no exit may wait without a word. Its last sell may still have to end.
        self.both.goes_on(100);
        self.every_exit_leaves_or_says_why();
        self.sells_no_more_than_it_holds(true);
        if self.both.bench.journal.hand_over(Vec::new()).is_err() {
            assert_eq!(self.both.resumes(), Ok(()));
            self.met.resumes += 1;
        }
        self.both.bench.show(&MARKET);
        // As long as an unknown order can take to be settled, and longer.
        self.both.goes_on(1_500);
        self.both.nothing_left_without_a_record();
        self.sells_no_more_than_it_holds(true);
        self.both.is_what_the_journal_says();
        self.every_position_has_an_exit_or_a_reason();
        let bought = self.both.bench.venue.lock();
        self.met.bought = bought.traded.values().filter(|qty| **qty > 0).sum();
        drop(bought);
        self.met
    }

    /// An exit has an order that works, or it names what it waits for.
    fn has_left_or_says_why(&self, trade_id: TradeId) -> Option<bool> {
        let account = self.both.bench.core.seats[0].account();
        let state = account.exit(trade_id)?.state();
        let sells = self.orders().into_iter().filter(|order_id| {
            let order = account.order(*order_id).unwrap();
            let created = order.created();
            (created.trade_id, created.terms.side) == (trade_id, Side::Sell)
        });
        let works = |order_id: OrderId| self.both.bench.venue.lock().broker.rest_of(order_id) > 0;
        Some(match state {
            LadderState::Held { .. } | LadderState::Ended | LadderState::Done => true,
            LadderState::At(_) => sells.into_iter().any(works),
            LadderState::Clearing { .. } => false,
        })
    }

    fn every_exit_leaves_or_says_why(&self) {
        let mut records = self.both.records_of_the_core();
        records.extend(self.both.file());
        for trade_id in self.trades() {
            // Of an entry that has not filled there is nothing to sell.
            let last = last_share(&records, trade_id);
            if last.is_none_or(|it| it.open_qty.get() == 0) {
                continue;
            }
            let is_well = self.has_left_or_says_why(trade_id).unwrap_or(true);
            let account = self.both.bench.core.seats[0].account();
            assert!(is_well, "{trade_id}: {:?}", account.exit(trade_id));
        }
    }

    fn every_position_has_an_exit_or_a_reason(&self) {
        let records = self.both.records_of_the_core();
        for trade_id in self.trades() {
            let last = last_share(&records, trade_id);
            let Some(last) = last.filter(|it| it.open_qty.get() != 0) else {
                continue;
            };
            let exit = self.has_left_or_says_why(trade_id);
            // The owner wants none.
            let is_the_owners = last.management == (Management::UserManaged { target_pct: None });
            if is_the_owners && exit.is_none() {
                continue;
            }
            let state = protection(&self.both, trade_id);
            let has_one = match (exit, &state) {
                (Some(is_well), _) => is_well,
                (
                    None,
                    ProtectionState::Covered
                    | ProtectionState::SlowRetry { .. }
                    | ProtectionState::CannotPlace { .. },
                ) => true,
                (
                    None,
                    ProtectionState::Obligated { waits_for } | ProtectionState::Gap { waits_for },
                ) => waits_for.is_some(),
                _ => false,
            };
            assert!(has_one, "{trade_id} has {} and is {state:?}", last.open_qty);
        }
    }
}

fn run(seed: u64, steps: u32) -> Met {
    // Most of them hold something from the start, so that there is something to lose.
    let both = match seed % 4 {
        0 => {
            let mut both = Both::new();
            both.bench.approved(CALL);
            both
        }
        // Its targets go up, and after a restart down again.
        1 | 2 => with_a_far_target().0,
        _ => Both::with_a_position().0,
    };
    let mut run = Run {
        both,
        dice: Dice(seed),
        bid: 370,
        met: Met::default(),
    };
    for _ in 0..steps {
        run = run.goes_on();
        run.sells_no_more_than_it_holds(false);
    }
    run.ends()
}

fn runs(seeds: std::ops::Range<u64>, steps: u32) {
    let mut all = Met::default();
    for seed in seeds {
        println!("seed {seed}");
        let met = run(seed, steps);
        all.failures += met.failures;
        all.resumes += met.resumes;
        all.refused += met.refused;
        all.restarts += met.restarts;
        all.exits_in_the_file += met.exits_in_the_file;
        all.found += met.found;
        all.found_in_the_file += met.found_in_the_file;
        all.bought += met.bought;
    }
    println!("{all:?}");
    let has_met = [
        all.failures > 0,
        all.resumes > 0,
        all.restarts > 0,
        all.exits_in_the_file > 0,
        all.bought > 0,
    ];
    assert!(!has_met.contains(&false), "{all:?}");
}

/// REQ-PRT-015, 10 §2: never more is sold than is held, nothing is at the broker without a record,
/// no position is without an exit or a reason, and the journal tells the same as the live account.
#[test]
fn t_fsm_299_no_run_with_failing_logs_sells_too_much_or_sends_without_a_record() {
    runs(0..12, 50);
}

#[test]
#[ignore = "it looks at the one run of SEED"]
fn t_fsm_299_one_seed_of_the_runs_with_failing_logs() {
    let seed = std::env::var("SEED").unwrap().parse().unwrap();
    println!("{:?}", run(seed, 120));
}

#[test]
#[ignore = "it takes minutes"]
fn t_fsm_299_deep_many_more_runs_with_failing_logs() {
    let from = std::env::var("RUNS_FROM").map_or(1_000, |from| from.parse().unwrap());
    runs(from..from + 100, 120);
}
