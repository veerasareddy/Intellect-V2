//! One session through the three ways of 33 §4: a backtest, the player and Dry Run.
//!
//! No start of the app makes a core for Dry Run before it has market data (M2). So the Dry Run here
//! is wired by the test, with the threads, the channels and the modes of a normal start. The one
//! thing of its own is [`Follows`]: a clock that is played would run away from a core that waits for
//! nobody.

use super::*;
use crate::engine::{Parts, Records, Starting};
use crate::market_loop::RunEnded;
use crate::market_loop::tests::until;
use crate::mode_controller::blocks::Disk;
use crate::player::desk::{OfRun, Trading};
use crate::player::tests::trades::{
    ONE, SETTLED, played_by_the_player, receipts, story, until_then, usd,
};
use crate::trading_core::{Pace, Stopped, ToCore};
use crate::{market_loop, signals, trading_core};
use api::envelope::CommandEnvelope;
use api::types::system::SetDryRun;
use intellect_core::enums::Book;
use intellect_core::event::{Event, ModeChanged, ReceiptIssued, Stream};
use intellect_core::id::{CommandId, IdSource, SeededIds};
use intellect_core::market_types::MarketSnapshot;
use intellect_core::scope::AccountRef;
use intellect_core::signal_types::{Decision, Gate, Outcome};
use intellect_core::time::{TsNs, VirtualClock};
use intellect_core::trading_types::{HaltCause, PlatformMode};
use serde_json::{from_value, json};
use std::collections::HashSet;
use std::sync::LazyLock;
use std::thread;
use storage::instance::InstanceLock;
use storage::sql_for_tests::hold;
use trading::account::Account;
use trading::risk::Now;
use trading::risk::approve::Seat;
use trading::risk::intent::PlanStep;
use trading::signal::plan::Plan;
use trading::signal::scan::BarClosed;

const STOPPED_TRADE: &str = include_str!("../../../../testdata/sessions/stopped_trade.txt");
const REAL: &str = "ibkr:paper:DU1234567";
/// 12:08:00 in milliseconds since 09:29. That day ends a minute later, and the clock of the player
/// goes on behind it.
const STOPPED_UNTIL: i64 = (2 * 60 + 39) * 60_000;

// A day takes long, so the tests share these.
pub(crate) static BACKTEST: LazyLock<RunResult> =
    LazyLock::new(|| backtest("sample-day", capital()).unwrap());
static STOPPED: LazyLock<RunResult> = LazyLock::new(|| finished(begun()).unwrap());
static DRY: LazyLock<RunResult> = LazyLock::new(|| dry_run(sample(), SETTLED));
static STOPPED_DRY: LazyLock<RunResult> = LazyLock::new(|| dry_run(stopped(), STOPPED_UNTIL));

fn sample() -> Session {
    Session::named("sample-day").unwrap()
}

fn stopped() -> Session {
    Session {
        text: STOPPED_TRADE,
        ..sample()
    }
}

fn capital() -> StartCapital {
    "50000".parse().unwrap()
}

fn begun() -> (Begun, Arc<Registry>) {
    let (prepared, bars) = Prepared::without_an_owner(stopped(), capital()).unwrap();
    begin(prepared, bars).unwrap()
}

/// However a run ends, its folder is gone after it.
fn finished(run: (Begun, Arc<Registry>)) -> Result<RunResult, BacktestError> {
    let (result, is_gone) = ended(run);
    assert!(is_gone);
    result
}

/// For a test that has a file of the run open itself: Windows removes no folder with such a file.
fn finished_while_held(run: (Begun, Arc<Registry>)) -> Result<RunResult, BacktestError> {
    let (result, is_gone) = ended(run);
    assert!(is_gone || cfg!(windows));
    result
}

fn ended((begun, registry): (Begun, Arc<Registry>)) -> (Result<RunResult, BacktestError>, bool) {
    let folder = begun.2.folder.path().to_owned();
    assert!(folder.exists());
    let result = finish(begun, registry);
    (result, !folder.exists())
}

/// The core of a normal start under a clock that is played: it goes on by its own ticks and by what
/// comes in, and this only waits until it has nothing left to do.
struct Follows {
    to_core: ToCore,
    time: Arc<VirtualClock>,
}

impl Follows {
    /// An answer is given at the end of a lap, and a lap can leave work for the next one.
    fn settle(&self) -> Result<(), Stopped> {
        let mut quiet = 0;
        while quiet < 5 {
            let open = self.to_core.at_stop().recv().map_err(|_| Stopped)?;
            quiet = if open.has_unwritten { 0 } else { quiet + 1 };
        }
        Ok(())
    }
}

impl Pace for Follows {
    fn turn(&mut self, at: Now, market: Option<Arc<MarketSnapshot>>) -> Result<(), Stopped> {
        self.settle()?;
        self.time.set(at.ts_ns, at.mono_ns);
        if let Some(market) = market {
            self.to_core.market(market);
        }
        self.settle()
    }

    fn open(&self) -> Vec<crate::config_authority::SeenVenue> {
        self.to_core.open()
    }

    fn is_wanted_to_end(&self) -> bool {
        false
    }
}

/// Ends the day early: a whole one takes minutes.
struct Until {
    reader: Box<dyn market_loop::Reader>,
    end: TsNs,
}

impl market_loop::Reader for Until {
    fn plan(&self) -> Arc<Plan> {
        self.reader.plan()
    }

    fn take(
        &mut self,
        market: Arc<MarketSnapshot>,
        closed: Vec<BarClosed>,
    ) -> Result<(), RunEnded> {
        if market.at.0 > self.end.0 {
            return Err(RunEnded { is_wanted: true });
        }
        self.reader.take(market, closed)
    }
}

/// Dry Run on for the paper environment, beside a real paper account that is linked too.
fn dry_run(session: Session, until: i64) -> RunResult {
    let (prepared, _bars) = Prepared::without_an_owner(session, capital()).unwrap();
    let folder = Arc::clone(&prepared.folder);
    let dir = DataDir::open(Some(prepared.dir.path())).unwrap();
    let registry = Arc::new(Registry::shipped().unwrap());
    let (time, begin) = (Arc::clone(&prepared.time), prepared.time.ts_ns());
    let clock = Arc::clone(&time) as Arc<dyn Clock>;
    let ((jobs, _), (to_notify, _)) = (sync_channel(1), ToNotify::new());
    let to_core = ToCore::default();
    let records = Records::open(
        InstanceLock::take(&dir).unwrap(),
        &dir,
        &Starting::of(None),
        &clock,
        Box::new(SeededIds::new(33)),
        (&jobs, &to_notify, to_core.clone()),
        Vec::new(),
    );
    let records = records.unwrap();
    let mut parts = Parts::start(&records, &dir, &clock, &clock, &registry, false).unwrap();
    // Nothing measures the disk here.
    parts.modes.disk(Disk::Passes);
    parts.definitions.run_the_shipped().unwrap();
    parts.session.renew();
    parts.modes.set_dry_run(turns_it_on()).unwrap();
    assert_eq!(parts.modes.automated_book(), Book::Dry);
    let trading = Trading::new(OfRun {
        time: &time,
        capital: capital().money(),
        journal: &records.journal,
        modes: &parts.modes,
        in_force: records.authority.in_force(),
        plan: parts.definitions.plan(),
        to_core: to_core.clone(),
    });
    let mut trading = trading.unwrap();
    let real: AccountRef = REAL.parse().unwrap();
    let seat = Seat::new(Account::new(real.clone()), begin);
    trading.parts.seats.push(seat);
    trading.parts.agrees.insert(real);
    trading.signals.account.1 = PlanStep::NotConnected;
    let pace = Follows {
        to_core: to_core.clone(),
        time: trading.of_core,
    };
    let core = trading_core::start(&to_core, trading.parts).unwrap();
    let signals = (to_core.clone(), pace);
    let (modes, day) = (parts.modes.clone(), Arc::clone(&time));
    let reader = signals::start_played(trading.signals, signals, modes, day).unwrap();
    let reader = Box::new(Until {
        reader: Box::new(reader),
        end: TsNs(begin.0 + until * 1_000_000),
    });
    let journal = Arc::clone(&records.journal);
    let day = (prepared.into_day(), journal, reader as _);
    let in_force = records.authority.in_force();
    let (session, modes) = (parts.session, Some(parts.modes));
    let through = market_loop::play_through(day, registry, clock, in_force, session, modes);
    assert_eq!(through, Through::EndedEarly);
    to_core.stop();
    core.join().unwrap();
    records.journal.shutdown().unwrap();
    let result = RunResult::read(&dir).unwrap();
    drop(folder);
    result
}

fn turns_it_on() -> CommandEnvelope<SetDryRun> {
    let id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0001_u128;
    CommandEnvelope {
        command_id: CommandId::from_bytes(id.to_be_bytes()).unwrap(),
        idempotency_key: "d1".repeat(32).parse().unwrap(),
        body: from_value(json!({"environment": "paper", "enabled": true})).unwrap(),
    }
}

/// All that the day has brought. Each way writes its settings and its modes at the start, and there
/// they differ. The values of the plan step are left out.
fn traded(records: &[Record]) -> Vec<Record> {
    let start = records[0].ts_ns;
    let is_of_the_start = |it: &Record| {
        let is_set = matches!(it.stream, Stream::Config | Stream::Mode | Stream::System);
        is_set && it.ts_ns == start
    };
    let all = records.iter().filter(|it| !is_of_the_start(it));
    let mut all: Vec<_> = all.cloned().collect();
    assert!(!decisions(&all).is_empty());
    for record in &mut all {
        if let Event::DecisionRecorded(decision) = &mut record.event {
            for gate in &mut decision.gates {
                if gate.gate == Gate::PlanStep {
                    gate.values.clear();
                }
            }
        }
    }
    all
}

fn decisions(records: &[Record]) -> Vec<&Decision> {
    let all = records.iter().filter_map(|record| match &record.event {
        Event::DecisionRecorded(decision) => Some(decision),
        _ => None,
    });
    all.collect()
}

fn assert_same(one: &[Record], other: &[Record]) {
    for (one, other) in one.iter().zip(other) {
        assert_eq!(one, other);
    }
    assert_eq!(one.len(), other.len());
}

fn the_one_trade(records: &[Record]) -> &ReceiptIssued {
    let all = receipts(records);
    let trades: HashSet<_> = all.iter().map(|receipt| receipt.trade_id).collect();
    assert_eq!(trades.len(), 1, "{all:?}");
    let approved = decisions(records);
    let approved = approved.iter().filter(|it| it.outcome == Outcome::Approved);
    assert_eq!(approved.count(), 1);
    all.last().unwrap()
}

/// Not one record of the whole journal differs, with its ids, its times and its causes.
#[test]
fn t_test_014_a_backtest_and_the_player_leave_the_same_journal() {
    let played = played_by_the_player(STOPPED_TRADE, STOPPED_UNTIL);
    let stopped = until_then(STOPPED.records.iter().cloned(), STOPPED_UNTIL);
    assert_same(&stopped, &played.records);
    assert_eq!(STOPPED.made_from, played.made_from);
    let sample = until_then(BACKTEST.records.iter().cloned(), SETTLED);
    assert_same(&sample, &ONE);
    assert_eq!(the_one_trade(&stopped).figures.net, usd(-293_297_890));
    assert_eq!(the_one_trade(&sample).figures.net, usd(116_702_110));
}

#[test]
fn t_test_014_a_dry_run_decides_and_trades_as_a_backtest() {
    let stopped = until_then(STOPPED.records.iter().cloned(), STOPPED_UNTIL);
    let sample = until_then(BACKTEST.records.iter().cloned(), SETTLED);
    for (tested, dry) in [(&stopped, &STOPPED_DRY), (&sample, &DRY)] {
        assert_same(&traded(tested), &traded(&dry.records));
        the_one_trade(&dry.records);
    }
}

/// What the comparison leaves out is there, and it says what each way knows of a plan (30 §3a).
#[test]
fn only_a_dry_run_says_that_no_plan_is_connected() {
    let of_a_plan = |records: &[Record]| {
        let all = decisions(records);
        let approved = all.iter().find(|it| it.outcome == Outcome::Approved);
        let gates = approved.unwrap().gates.iter();
        let mut of_it = gates.filter(|it| it.gate == Gate::PlanStep);
        format!("{:?}", of_it.next().unwrap().values)
    };
    assert!(of_a_plan(&STOPPED.records).contains("no plan read"));
    assert!(of_a_plan(&STOPPED_DRY.records).contains("plan not connected"));
}

/// From the first order to the receipt, with the target, the stop and the fees of a real trade. No
/// build of M1 has a report over the versions of a strategy, so what counts there is the receipt.
#[test]
fn scenario_79_dry_run_measured_result() {
    let all = story(&STOPPED_DRY.records);
    let of_the_trade: Vec<_> = all.iter().map(String::as_str).collect();
    for line in [
        "11:44:00.000 OrderCreated Buy 1 Limit(Px(4700000)), 470.000000 reserved",
        "11:45:54.000 ExecutionConfirmed Buy 1 at 4.70",
        "11:45:54.000 ShieldStateChanged Armed",
        "11:45:54.000 CommissionReported 1.000000 and 0.647300",
        "11:45:54.250 ProtectionChanged COVERED, 1 of 1",
        "11:56:09.000 ShieldStateChanged Exiting",
        "11:56:09.000 OrderCancelRequested StopLadder",
        "11:56:09.550 ExecutionConfirmed Sell 1 at 1.80",
        "11:56:09.550 CommissionReported 1.000000 and 0.650590",
        "11:56:09.850 ReceiptIssued FINAL",
    ] {
        assert!(of_the_trade.contains(&line), "{line} in {all:#?}");
    }
    let receipt = the_one_trade(&STOPPED_DRY.records);
    assert_eq!(receipt.book, Book::Dry);
    assert_eq!(receipt.figures.net, usd(-293_297_890));
}

/// The real account beside it was linked the whole day.
#[test]
fn scenario_14_dry_run_pipeline() {
    let run: AccountRef = "sim:paper:RUN1".parse().unwrap();
    for dry in [&STOPPED_DRY, &DRY] {
        let planned = dry.records.iter().find_map(|record| match &record.event {
            Event::TradePlanned(planned) => Some(planned),
            _ => None,
        });
        let planned = planned.unwrap();
        assert_eq!((&planned.account, planned.book), (&run, Book::Dry));
        let decided = decisions(&dry.records);
        assert!(decided.iter().all(|decision| decision.book == Book::Dry));
        assert_eq!(the_one_trade(&dry.records).book, Book::Dry);
        let is_of_another = |record: &Record| match &record.stream {
            Stream::Account(account) => *account != run,
            _ => false,
        };
        assert!(!dry.records.iter().any(is_of_another));
    }
}

/// No build of M1 has a wealth plan, so nothing can be posted to one. What is posted at all is in
/// the ledger of the simulator, and its receipt names a book that 15 leaves out.
#[test]
fn t_l_016_what_a_dry_run_books_is_in_the_ledger_of_the_simulator_alone() {
    let run: AccountRef = "sim:paper:RUN1".parse().unwrap();
    let posted = STOPPED_DRY.records.iter();
    let posted = posted.filter(|it| matches!(it.event, Event::LedgerEntryPosted(_)));
    let streams: Vec<_> = posted.map(|record| record.stream.clone()).collect();
    assert_eq!(streams, vec![Stream::Account(run); 4]);
    let receipts = receipts(&STOPPED_DRY.records);
    assert!(receipts.iter().all(|receipt| receipt.book == Book::Dry));
}

/// 33 §5, point 2: with it the same journal comes again. No record of the end says that the engine
/// has halted: the day was over.
#[test]
fn a_result_has_every_record_and_says_what_it_was_made_from() {
    let first = BACKTEST.records.first().unwrap();
    assert!(matches!(first.event, Event::ConfigVersionApplied(_)));
    let halts = |it: &Record| matches!(it.event, Event::ModeChanged(ModeChanged::Halted(_)));
    assert!(!BACKTEST.records.iter().any(halts));
    // The last bar of the day at which something fires closes at 13:34. At 14:00 the last trade has
    // the bars that its study needs.
    let last = BACKTEST.records.last().unwrap();
    assert!(matches!(last.event, Event::TradeWindowCaptured(_)));
    assert_eq!(last.ts_ns.0 - first.ts_ns.0, (4 * 60 + 31) * 60_000_000_000);
    let windows = BACKTEST.records.iter().filter_map(|it| match &it.event {
        Event::TradeWindowCaptured(window) => Some(window.trade_id),
        _ => None,
    });
    let trades = BACKTEST.records.iter().filter_map(|it| match &it.event {
        Event::TradePlanned(planned) => Some(planned.trade_id),
        _ => None,
    });
    assert_eq!(windows.collect::<Vec<_>>(), trades.collect::<Vec<_>>());
    let made = &BACKTEST.made_from;
    let sum = sample().text.trim_end().rsplit(' ').next();
    let shown = serde_json::to_value(made).unwrap();
    let expected = json!({
        "session": "sample-day",
        "sha256": sum,
        "start_capital": "50000.00",
        "currency": "USD",
        "runs": "SHIPPED",
        "seed": 33,
        "build": null,
        "simulates": "ibkr",
        "is_measured": false,
    });
    assert_eq!(shown, expected);
}

fn why(result: Result<RunResult, BacktestError>) -> String {
    result.unwrap_err().to_string()
}

/// The core has an id for each of the five states of the connection up to READY, and none for the
/// first Decision.
#[test]
fn a_run_that_ends_before_its_day_has_no_result() {
    let mut run = begun();
    let mut few = SeededIds::new(1);
    few.continue_at(u64::MAX - 5);
    run.0.4.parts.ids = Box::new(few);
    // It reads the database of the run.
    let modes = run.0.1.modes.clone();
    let expected = "the run ended before its session did";
    assert_eq!(why(finished_while_held(run)), expected);
    assert_eq!(modes.platform_mode(), PlatformMode::Halted);
}

#[test]
fn a_run_whose_records_are_not_all_stored_has_no_result() {
    let run = begun();
    let held = hold(&run.0.2.dir).unwrap();
    let why = why(finished_while_held(run));
    let expected = "the records of the run are not complete: ";
    assert!(why.starts_with(expected), "{why}");
    drop(held);
}

/// The commit hangs, the journal is latched for it, and the day goes on. Then the commit is done
/// after all: every record is there, and some can stand at another moment than in the next run.
#[test]
fn a_run_that_did_not_wait_for_a_commit_has_no_result_also_when_it_came_later() {
    let run = begun();
    let (time, began) = (Arc::clone(&run.0.2.time), run.0.2.time.ts_ns());
    let journal = Arc::clone(&run.0.0.journal);
    run.0.1.modes.halt(HaltCause::JournalAppendFailures);
    let stored = journal.hand_over(Vec::new()).unwrap().start - 1;
    journal.wait_durable(stored).unwrap();
    let held = hold(&run.0.2.dir).unwrap();
    let frees = thread::spawn(move || {
        until(|| time.ts_ns().0 > began.0 + 2_000_000_000);
        assert_eq!(journal.durable_seq(), stored);
        assert!(journal.hand_over(Vec::new()).unwrap().start > stored + 1);
        drop(held);
    });
    let why = why(finished_while_held(run));
    frees.join().unwrap();
    let expected = "the records of the run are not complete: the day did not wait for a commit";
    assert_eq!(why, expected);
}

#[test]
fn a_session_that_nobody_has_cannot_be_run() {
    let why = why(backtest("another-day", capital()));
    assert!(why.starts_with("the run cannot begin: "), "{why}");
}
