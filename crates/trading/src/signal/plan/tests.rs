//! What runs, what may trade and what it needs (12 §9.5, §9.8).

use super::*;
use crate::signal::decision::heard;
use crate::signal::decision::tests::{custom, own};
use crate::signal::scan::tests::{above, all_of, evidence, filter, on_index, signal_at, text};
use crate::signal::select::Targets;
use intellect_core::contract::Right;
use intellect_core::id::PayloadHash;
use intellect_core::scope::UnderlyingId::{Qqq, Spx, Spy};
use intellect_core::signal_types::Signal;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::num::NonZeroU32;
use std::sync::Arc;

fn version(number: u32) -> DefinitionVersion {
    DefinitionVersion::new(number).unwrap()
}

/// It fires calls. One that looks at the option strike has the filter of 18.
fn scanner(id: &str, instrument: UnderlyingId, members: &[Value]) -> Scanner {
    let conditions = all_of(members);
    let strikes = conditions.look_at_the_strike().then(filter);
    let scanner = ScannerRef {
        id: id.parse().unwrap(),
        version: version(1),
    };
    let cooldown = NonZeroU32::new(60).unwrap();
    let about = (instrument, Right::Call);
    Scanner::new(scanner, about, cooldown, conditions, strikes).unwrap()
}

/// It trades SPX, and its "Confirm" needs 200 bars of the 2m chart of the strike.
fn strategy(id: &str, hears: &[&str]) -> Strategy {
    Strategy {
        scanners: hears.iter().map(|id| id.parse().unwrap()).collect(),
        ..own(id)
    }
}

pub(in crate::signal) fn running(id: DefinitionId, version: DefinitionVersion) -> PlanMember {
    PlanMember {
        id,
        version,
        paused: false,
    }
}

pub(in crate::signal) fn record(plan_epoch: u64, members: Vec<PlanMember>) -> PlanActivated {
    PlanActivated {
        plan_epoch,
        config_version: 1,
        plan_hash: PayloadHash::of(b"of no meaning here"),
        members,
    }
}

fn members(scanners: &[Scanner], strategies: &[Strategy]) -> Vec<PlanMember> {
    let scanners = scanners.iter().map(|it| {
        running(
            DefinitionId::Scanner(it.scanner.id.clone()),
            it.scanner.version,
        )
    });
    let strategies = strategies.iter().map(|it| {
        let id = DefinitionId::Strategy(it.strategy.id.clone());
        running(id, it.strategy.version)
    });
    scanners.chain(strategies).collect()
}

/// All of these run.
fn plan(scanners: Vec<Scanner>, strategies: Vec<Strategy>) -> Plan {
    let record = record(1, members(&scanners, &strategies));
    Plan::new(Some(record), scanners, strategies)
}

fn series(instrument: InstrumentId) -> Subscription {
    Subscription::Series(SeriesKey::Instrument(instrument))
}

fn held(contract: &str) -> ContractId {
    contract.parse().unwrap()
}

fn depth(warmup_bars: u32) -> Depth {
    Depth {
        warmup_bars,
        bars: 1,
        indicators: HashSet::new(),
    }
}

/// Two scanners of SPX, on the strikes and on SPY, and a strategy that hears the first one.
fn two_scanners() -> [Scanner; 2] {
    let strike = above("OPTION_STRIKE", "2m", "9");
    [
        scanner("on_strikes", Spx, &[strike, above("SPX", "5m", "1")]),
        scanner("on_spy", Spx, &[above("SPY", "2m", "1")]),
    ]
}

#[test]
fn without_a_plan_nothing_runs_and_nothing_is_needed() {
    let plan = Plan::default();
    assert_eq!(plan.activated(), None);
    assert_eq!(plan.derived([]), Derived::default());
    let [scanner, _] = two_scanners();
    let refused = plan.allows(&own("st_one").strategy, &scanner.scanner);
    assert_eq!(refused.unwrap_err().code, ReasonCode::StrategyNotActive);
}

#[test]
fn the_plan_holds_only_what_its_record_runs() {
    let [strikes, spy] = two_scanners();
    let hears = ["on_strikes", "on_spy"];
    let [one, two] = ["st_one", "st_two"].map(|id| strategy(id, &hears));
    let all = members(&[strikes.clone(), spy.clone()], &[one.clone(), two.clone()]);
    let with = |change: &dyn Fn(&mut Vec<PlanMember>)| {
        let mut members = all.clone();
        change(&mut members);
        let scanners = vec![strikes.clone(), spy.clone()];
        let plan = Plan::new(
            Some(record(4, members.clone())),
            scanners,
            vec![one.clone(), two.clone()],
        );
        assert_eq!(plan.activated(), Some(&record(4, members)));
        let scanners = plan.scanners().iter().map(|it| it.scanner.id.to_string());
        let strategies = plan.strategies().iter();
        let strategies = strategies.map(|it| it.strategy.id.to_string());
        scanners.chain(strategies).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(with(&|_| ()), "on_strikes on_spy st_one st_two");
    let changed = with(&|all| {
        all[0].paused = true;
        all[2].version = version(2);
    });
    assert_eq!(changed, "on_spy st_two");
    let gone = with(&|all| {
        all.remove(3);
        all.remove(1);
    });
    assert_eq!(gone, "on_strikes st_one");
}

/// The answer that the trading core asks for before it takes a proposal (12 §9.5).
#[test]
fn a_proposal_is_refused_with_the_first_reason_that_applies() {
    let [strikes, _] = two_scanners();
    let one = strategy("st_one", &["on_strikes"]);
    type Change = fn(&mut Vec<PlanMember>);
    let asked = |change: Change| {
        let (scanners, strategies) = (vec![strikes.clone()], vec![one.clone()]);
        let mut members = members(&scanners, &strategies);
        change(&mut members);
        let plan = Plan::new(Some(record(1, members)), scanners, strategies);
        plan.allows(&one.strategy, &strikes.scanner)
    };
    asked(|_| ()).unwrap();
    let of_the_scanner: [Change; 4] = [
        |all| all[0].paused = true,
        |all| all[0].version = version(2),
        |all| drop(all.remove(0)),
        // A strategy with the same name as the scanner is not the scanner.
        |all| all[0].id = DefinitionId::Strategy("on_strikes".parse().unwrap()),
    ];
    let of_the_strategy: [Change; 5] = [
        |all| all[1].paused = true,
        |all| all[1].version = version(2),
        |all| drop(all.remove(1)),
        |all| all.iter_mut().for_each(|it| it.paused = true),
        Vec::clear,
    ];
    let of_the_scanner = of_the_scanner.map(|it| (it, ReasonCode::ScannerNotActive));
    let of_the_strategy = of_the_strategy.map(|it| (it, ReasonCode::StrategyNotActive));
    for (change, code) in of_the_scanner.into_iter().chain(of_the_strategy) {
        let refused = asked(change).unwrap_err();
        let expected = evidence([
            ("strategy", text("st_one")),
            ("strategy_version", EvidenceValue::Integer(1)),
            ("scanner", text("on_strikes")),
            ("scanner_version", EvidenceValue::Integer(1)),
        ]);
        assert_eq!((refused.code, &refused.evidence), (code, &expected));
        assert!(refused.fits_schema(), "{refused:?}");
    }
}

#[test]
fn a_plan_needs_what_its_members_read_and_each_open_trade_brings_its_own() {
    let [strikes, spy] = two_scanners();
    let judge = |own: &Scanner, at| Job::Judge {
        scanner: own.scanner.id.clone(),
        version: version(1),
        at: (at, TimeFrame::Min2),
    };
    let chain = Subscription::Chain(Spx);
    let hear = Job::Hear {
        strategy: "st_one".parse().unwrap(),
        version: version(1),
        scanner: "on_strikes".parse().unwrap(),
    };
    let mut expected = Derived {
        jobs: [
            judge(&strikes, chain.clone()),
            judge(&spy, series(InstrumentId::Spy)),
            hear,
        ]
        .into(),
        subscriptions: [
            chain.clone(),
            series(InstrumentId::Spx),
            series(InstrumentId::Spy),
        ]
        .into(),
        history: [
            // The scanner needs one bar, and the entry check 200.
            ((chain.clone(), TimeFrame::Min2), depth(200)),
            ((series(InstrumentId::Spx), TimeFrame::Min5), depth(1)),
            ((series(InstrumentId::Spy), TimeFrame::Min2), depth(1)),
        ]
        .into(),
        cooldowns: [
            DefinitionId::Scanner(strikes.scanner.id.clone()),
            DefinitionId::Scanner(spy.scanner.id.clone()),
            DefinitionId::Strategy("st_one".parse().unwrap()),
        ]
        .into(),
    };
    let one = strategy("st_one", &["on_strikes"]);
    let own_plan = plan(vec![strikes.clone(), spy.clone()], vec![one.clone()]);
    assert_eq!(own_plan.derived([]), expected);

    // What an "Only if" reads belongs to the instrument that it names, and each side counts.
    let mut careful = one.clone();
    careful.only_if.call = custom(json!({"type": "price_vs_ema", "look_at": "VIX",
        "time_frame": "5m", "length": 21, "relation": "below"}));
    careful.only_if.put = custom(above("QQQ", "15m", "1"));
    let careful = plan(vec![strikes.clone(), spy.clone()], vec![careful]);
    let derived = careful.derived([]);
    let mut more = expected.clone();
    let [vix, qqq] = [InstrumentId::Vix, InstrumentId::Qqq].map(series);
    more.subscriptions.extend([vix.clone(), qqq.clone()]);
    let of_the_vix = &derived.history[&(vix.clone(), TimeFrame::Min5)];
    assert_eq!(
        of_the_vix.indicators,
        [Indicator::Ema { length: 21 }].into()
    );
    more.history
        .insert((vix.clone(), TimeFrame::Min5), of_the_vix.clone());
    more.history.insert((qqq, TimeFrame::Min15), depth(1));
    assert_eq!(derived, more);

    // A target by the value of the VIX needs that value, and no chart of it.
    let mut by_vix = one.clone();
    let pct = |text: &str| Some(text.parse().unwrap());
    let targets = [None, None, None, pct("0.40")];
    by_vix.exit.targets = Targets::new(targets, None, pct("0.25"), None).unwrap();
    let by_vix = plan(vec![strikes.clone(), spy.clone()], vec![by_vix]);
    let mut more = expected.clone();
    more.subscriptions.insert(vix);
    assert_eq!(by_vix.derived([]), more);

    // The strike is chosen among the options, also when no condition looks at one.
    let mut blunt = strategy("st_one", &["on_spy"]);
    blunt.confirm.gate = blunt.only_if.call.clone();
    let blunt = plan(vec![spy.clone()], vec![blunt]).derived([]);
    assert!(blunt.subscriptions.contains(&chain));
    assert!(!blunt.history.contains_key(&(chain, TimeFrame::Min2)));

    // An open trade of SPY, with the price of SPY for its Shield. No job, and no chain.
    let contract = held("SPY:SPY:20270310:590:C");
    expected
        .subscriptions
        .insert(Subscription::Series(SeriesKey::Contract(contract.clone())));
    assert_eq!(own_plan.derived([&contract, &contract]), expected);
    let alone = Plan::default().derived([&contract]);
    assert_eq!(alone.subscriptions.len(), 2);
    let own = Subscription::Series(SeriesKey::Contract(contract));
    assert_eq!(alone.subscriptions, [own, series(InstrumentId::Spy)].into());
    assert_eq!((alone.jobs.len(), alone.history.len()), (0, 0));
}

#[test]
fn t_stu_010_a_strategy_without_a_scanner_evaluates_nothing_and_needs_nothing() {
    let [strikes, spy] = two_scanners();
    let scanners = vec![strikes.clone(), spy];
    let without = plan(scanners.clone(), vec![]).derived([]);
    let hears = |own: Strategy| plan(scanners.clone(), vec![own]).derived([]);
    assert_eq!(hears(strategy("st_one", &[])), without);
    // Nor does one that hears a scanner of another instrument, or of the side that it does not
    // trade.
    let mut of_puts = strategy("st_one", &["on_strikes"]);
    of_puts.direction = Some(Right::Put);
    assert_eq!(hears(of_puts), without);
    let mut of_spy = strategy("st_one", &["on_strikes"]);
    of_spy.instrument = Spy;
    assert_eq!(hears(of_spy), without);
    // One that hears it.
    let hearing = strategy("st_one", &["on_strikes"]);
    assert_eq!(hears(hearing).jobs.len(), without.jobs.len() + 1);

    let nobody = plan(scanners, vec![strategy("st_one", &[])]);
    let signal = signal_at("10:00", on_index(Right::Call));
    assert_eq!(heard(&signal, nobody.strategies()).count(), 0);
}

#[test]
fn t_stu_016_a_subscription_goes_with_the_last_one_that_needs_it() {
    let on_spy = |id| scanner(id, Spy, &[above("SPY", "2m", "1")]);
    let of = |scanners: Vec<Scanner>| plan(scanners, vec![]).derived([]).subscriptions;
    let spy: HashSet<_> = [series(InstrumentId::Spy)].into();
    assert_eq!(of(vec![on_spy("one"), on_spy("two")]), spy);
    assert_eq!(of(vec![on_spy("two")]), spy);
    assert_eq!(of(vec![]), HashSet::new());
    // The larger need of two on one chart is kept, whichever comes first.
    let ema = |length: u32| {
        json!({"type": "price_vs_ema", "look_at": "SPY", "time_frame": "2m",
            "length": length, "relation": "above"})
    };
    let one = scanner("one", Spy, &[ema(9)]);
    let two = scanner("two", Spy, &[above("SPY", "2m", "1"), ema(21)]);
    let first = plan(vec![one.clone(), two.clone()], vec![]).derived([]);
    let turned = plan(vec![two.clone(), one], vec![]).derived([]);
    assert_eq!(first, turned);
    let chart = (series(InstrumentId::Spy), TimeFrame::Min2);
    let both = [9, 21].map(|length| Indicator::Ema { length });
    assert_eq!(first.history[&chart].indicators, both.into());
    let alone = plan(vec![two], vec![]).derived([]);
    let bars = |of: &Derived| (of.history[&chart].warmup_bars, of.history[&chart].bars);
    assert_eq!(bars(&first), bars(&alone));
}

/// REQ-STU-014: refused with what is in use, what would come and what the provider carries.
#[test]
fn a_provider_that_carries_less_than_a_plan_needs_refuses_it() {
    let [strikes, spy] = two_scanners();
    let in_use = plan(vec![spy.clone()], vec![]).derived([]);
    let contract = held("SPXW:SPX:20270310:5900:C");
    let with_a_trade = plan(vec![spy.clone()], vec![]).derived([&contract]);
    let needed = plan(vec![strikes, spy], vec![]).derived([&contract]);
    // SPX, SPY and the held contract, and 80 of the chain.
    assert_eq!([&in_use, &with_a_trade].map(|it| it.slots(80)), [2, 3]);
    assert_eq!(needed.slots(80), 83);
    let of = |subscriptions, of_a_chain| Capacity::Certified {
        subscriptions,
        of_a_chain,
    };
    of(83, 80).carries(&needed, &with_a_trade).unwrap();
    Capacity::NoLimit.carries(&needed, &with_a_trade).unwrap();
    let refusal = |capacity: Capacity, in_use: &Derived| {
        let refused = capacity.carries(&needed, in_use).unwrap_err();
        assert_eq!(refused.code, ReasonCode::SlotCapacityExceeded);
        assert!(refused.fits_schema(), "{refused:?}");
        ["capacity", "in_use", "added"].map(|name| refused.evidence[name].clone())
    };
    let counts = |all: [i64; 3]| all.map(EvidenceValue::Integer);
    assert_eq!(refusal(of(82, 80), &with_a_trade), counts([82, 3, 80]));
    // A provider that is linked later: the plan in force is too large as it is.
    assert_eq!(refusal(of(82, 80), &needed), counts([82, 83, 0]));
    // A count that no number holds is too large, and never a small one.
    let max = i64::from(u32::MAX);
    let refused = refusal(of(u32::MAX - 1, u32::MAX), &in_use);
    assert_eq!(refused, counts([max - 1, 2, max - 2]));
}

#[test]
fn t_stu_028_a_mismatch_stops_the_strategies_that_it_touches() {
    let [strikes, spy] = two_scanners();
    let strategies = [("st_one", "on_strikes"), ("st_two", "on_spy")];
    let strategies = strategies.map(|(id, hears)| strategy(id, &[hears]));
    let scanners = vec![strikes.clone(), spy.clone()];
    let plan = plan(scanners.clone(), strategies.to_vec());
    let active = members(&scanners, &strategies);
    let active: Vec<_> = active.into_iter().map(|it| (it.id, it.version)).collect();
    let in_use = plan.derived([]);
    let found = |active: &[_], in_use: &Derived| {
        plan.mismatch(active, in_use, []).map(|stopped| {
            let mut ids: Vec<_> = stopped.iter().map(ToString::to_string).collect();
            ids.sort();
            ids.join(" ")
        })
    };
    assert_eq!(found(&active, &in_use), None);
    // Something that is ACTIVE and not in the plan is no mismatch of what the plan holds.
    let mut more = active.clone();
    more.push((DefinitionId::Scanner("other".parse().unwrap()), version(1)));
    assert_eq!(found(&more, &in_use), None);
    // Nor is a member that is paused: it does not run, whatever its state is.
    let resting = DefinitionId::Scanner("resting".parse().unwrap());
    let mut with_it = members(&scanners, &strategies);
    with_it.push(PlanMember {
        paused: true,
        ..running(resting, version(1))
    });
    let with_it = Plan::new(Some(record(1, with_it)), scanners, strategies.to_vec());
    assert_eq!(with_it.mismatch(&active, &in_use, []), None);

    // A member that is not ACTIVE, or that is ACTIVE in another version.
    for (member, stopped) in [(0, "st_one"), (1, "st_two"), (2, "st_one"), (3, "st_two")] {
        let mut without = active.clone();
        without.remove(member);
        assert_eq!(found(&without, &in_use).as_deref(), Some(stopped));
        let mut other = active.clone();
        other[member].1 = version(2);
        assert_eq!(found(&other, &in_use).as_deref(), Some(stopped));
    }

    // Something is missing.
    let without_job = |of: &dyn Fn(&Job) -> bool| {
        let mut less = in_use.clone();
        less.jobs.retain(|job| !of(job));
        assert_eq!(less.jobs.len() + 1, in_use.jobs.len());
        found(&active, &less)
    };
    let judged = |id: &'static str| move |job: &Job| matches!(job, Job::Judge { scanner, .. } if scanner.to_string() == id);
    let hears = |id: &'static str| move |job: &Job| matches!(job, Job::Hear { strategy, .. } if strategy.to_string() == id);
    assert_eq!(without_job(&judged("on_spy")).as_deref(), Some("st_two"));
    assert_eq!(without_job(&hears("st_one")).as_deref(), Some("st_one"));
    let without = |gone: Subscription| {
        let mut less = in_use.clone();
        assert!(less.subscriptions.remove(&gone));
        found(&active, &less)
    };
    let spy_gone = without(series(InstrumentId::Spy));
    assert_eq!(spy_gone.as_deref(), Some("st_two"));
    // Both trade the options of SPX.
    let chain_gone = without(Subscription::Chain(Spx));
    assert_eq!(chain_gone.as_deref(), Some("st_one st_two"));

    // Something is in use that nobody needs.
    let mut more = in_use.clone();
    more.subscriptions.insert(Subscription::Chain(Qqq));
    assert_eq!(found(&active, &more).as_deref(), Some(""));
    let old_version = |job: &Job| match job.clone() {
        Job::Judge { scanner, at, .. } => Job::Judge {
            scanner,
            version: version(9),
            at,
        },
        Job::Hear {
            strategy, scanner, ..
        } => Job::Hear {
            strategy,
            version: version(9),
            scanner,
        },
    };
    for job in &in_use.jobs {
        let mut more = in_use.clone();
        more.jobs.insert(old_version(job));
        let of_one = judged("on_strikes")(job) || hears("st_one")(job);
        let own = if of_one { "st_one" } else { "st_two" };
        assert_eq!(found(&active, &more).as_deref(), Some(own), "{job:?}");
    }
    // The contract of an open trade belongs to what is needed.
    let contract = held("SPXW:SPX:20270310:5900:C");
    let missing = plan.mismatch(&active, &in_use, [&contract]);
    assert_eq!(missing, Some(HashSet::new()));
    let with_it = plan.derived([&contract]);
    assert_eq!(plan.mismatch(&active, &with_it, [&contract]), None);
}

/// A model of the two threads and their queue (04 §4): every order of their steps is played.
///
/// One thread judges two bars. Another command is accepted meanwhile: first the scanner is edited,
/// then the strategy. Each new plan goes to the thread that judges, and through the queue of the
/// trading core, where the proposals stand too.
#[derive(Clone)]
struct World {
    /// The plan that the signal thread takes when it begins with a bar.
    offered: Arc<Plan>,
    /// The run that is not finished: its plan, and what its scanner fired.
    run: Option<(Arc<Plan>, Signal)>,
    bars_left: u8,
    /// The steps of the swaps that are left. Each plan is first queued and then offered.
    swaps: VecDeque<Swap>,
    queue: VecDeque<Item>,
    /// The plan that the trading core holds.
    held: Arc<Plan>,
}

#[derive(Clone)]
enum Swap {
    Queue(Arc<Plan>),
    Offer(Arc<Plan>),
}

#[derive(Clone)]
enum Item {
    Plan(Arc<Plan>),
    Proposal(StrategyRef, ScannerRef),
}

/// What came up in all orders of the steps.
#[derive(Default)]
struct Seen {
    orders: u32,
    taken: u32,
    refused: Vec<ReasonCode>,
}

impl World {
    fn judge(&mut self) -> bool {
        if let Some((plan, signal)) = self.run.take() {
            let own = plan.strategies().iter();
            let own = own.filter(|own| own.scanners.contains(&signal.scanner.id));
            for own in own {
                let versions = (own.strategy.clone(), signal.scanner.clone());
                // Both are of one plan, whatever was swapped since the scanner fired.
                plan.allows(&versions.0, &versions.1).unwrap();
                self.queue.push_back(Item::Proposal(versions.0, versions.1));
            }
        } else if self.bars_left > 0 {
            self.bars_left -= 1;
            let plan = Arc::clone(&self.offered);
            let signal = Signal {
                scanner: plan.scanners()[0].scanner.clone(),
                ..signal_at("10:00", on_index(Right::Call))
            };
            self.run = Some((plan, signal));
        } else {
            return false;
        }
        true
    }

    fn swap(&mut self) -> bool {
        match self.swaps.pop_front() {
            Some(Swap::Queue(plan)) => self.queue.push_back(Item::Plan(plan)),
            Some(Swap::Offer(plan)) => self.offered = plan,
            None => return false,
        }
        true
    }

    fn decide(&mut self, seen: &mut Seen) -> bool {
        match self.queue.pop_front() {
            Some(Item::Plan(plan)) => self.held = plan,
            Some(Item::Proposal(strategy, scanner)) => {
                let members = &self.held.activated().unwrap().members;
                let runs = |version| members.iter().any(|it| it.version == version);
                let [first, second] = &members[..] else {
                    panic!("{members:?}");
                };
                assert!(runs(first.version) && runs(second.version));
                let fits = (scanner.version, strategy.version) == (first.version, second.version);
                match self.held.allows(&strategy, &scanner) {
                    Ok(()) => {
                        assert!(fits);
                        seen.taken += 1;
                    }
                    Err(reason) => {
                        assert!(!fits);
                        seen.refused.push(reason.code);
                    }
                }
            }
            None => return false,
        }
        true
    }

    fn play(&self, seen: &mut Seen) {
        let mut ended = true;
        for step in 0..3 {
            let mut next = self.clone();
            let moved = match step {
                0 => next.judge(),
                1 => next.swap(),
                _ => next.decide(seen),
            };
            if moved {
                ended = false;
                next.play(seen);
            }
        }
        if ended {
            seen.orders += 1;
            assert_eq!(self.held.activated().unwrap().plan_epoch, 3);
        }
    }
}

#[test]
fn t_stu_013_no_order_of_the_steps_mixes_two_plans() {
    let of = |epoch: u64, versions: [u32; 2]| {
        let mut scanner = scanner("own_spx", Spx, &[above("SPX", "2m", "1")]);
        scanner.scanner.version = version(versions[0]);
        let mut strategy = strategy("st_one", &["own_spx"]);
        strategy.strategy.version = version(versions[1]);
        let (scanners, strategies) = (vec![scanner], vec![strategy]);
        let record = record(epoch, members(&scanners, &strategies));
        Arc::new(Plan::new(Some(record), scanners, strategies))
    };
    let [first, second, third] =
        [(1, [1, 1]), (2, [2, 1]), (3, [2, 2])].map(|(epoch, it)| of(epoch, it));
    let swaps = [second, third];
    let swaps = swaps
        .into_iter()
        .flat_map(|plan| [Swap::Queue(Arc::clone(&plan)), Swap::Offer(plan)]);
    let world = World {
        offered: Arc::clone(&first),
        run: None,
        bars_left: 2,
        swaps: swaps.collect(),
        queue: VecDeque::new(),
        held: first,
    };
    let mut seen = Seen::default();
    world.play(&mut seen);
    // Every case has come up, so nothing above is true only because nothing happened.
    assert!(seen.orders > 1_000, "{}", seen.orders);
    assert!(seen.taken > 0);
    for code in [ReasonCode::StrategyNotActive, ReasonCode::ScannerNotActive] {
        assert!(seen.refused.contains(&code), "{code}");
    }
}
