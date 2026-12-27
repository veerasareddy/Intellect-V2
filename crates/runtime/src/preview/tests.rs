//! What a preview finds on the days of this build, and what it leaves.

use super::*;
use crate::definitions::tests::applied;
use crate::engine::Engine;
use crate::engine::tests::{Temp, call, clock, command, id, on_the_definitions, send, start};
use crate::market_loop::tests::folders;
use crate::player::SESSIONS;
use crate::player::tests::trades::short::a_day_with_a_trade;
use crate::run_modes::tests::BACKTEST;
use intellect_core::enums::VogOutcome;
use intellect_core::event::{DefinitionId, Event};
use intellect_core::id::IdSource;
use intellect_core::rule::{LookAt, TimeFrame};
use intellect_core::signal_types::{
    Decision, Gate, GateRecord, Judged, Node, NodeResult, Outcome, SignalOn, SkipReason, Verdict,
};
use serde_json::{Value, json, to_value};
use std::sync::LazyLock;
use trading::signal::scan::{Answer, Judgement, NotJudged};

const CALL: &str = "spx_oss_call_2m";
const PUT: &str = "spx_oss_put_2m";
const BOTH: &str = "spx_oss_2m";
const SAMPLE: Session = SESSIONS[0];
/// The bars of two minutes from 09:30 to 16:00. Each scanner has one moment at each of them.
const BARS: u64 = 195;

fn made(temp: &Temp) -> Engine {
    let engine = start(temp, 7, clock()).unwrap();
    for (n, template) in (1..).zip([CALL, PUT]) {
        create(&engine, n, template);
        applied(&engine, 10 + n, template).unwrap();
    }
    create(&engine, 3, BOTH);
    engine
}

fn create(engine: &Engine, n: u32, template: &str) {
    let done = send(
        engine,
        &command(n, "studio.create", json!({"template": template})),
    );
    assert_eq!(done, json!({"command_id": id(n), "id": template}));
}

fn draft(engine: &Engine, id: &str) -> ToPreview {
    let id = id.to_owned();
    on_the_definitions(engine, move |own| own.to_preview(&id)).unwrap()
}

fn result(temp: &Temp, draft: &ToPreview, sessions: &[Session]) -> Result<Value, NoResult> {
    let registry = Arc::new(Registry::shipped().unwrap());
    let command_id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0001_u128;
    let command_id = CommandId::from_bytes(command_id.to_be_bytes()).unwrap();
    let found = run(draft, sessions, temp.0.path(), &registry, command_id);
    // However it ends, nothing of it is left.
    assert!(folders(temp.0.path()).is_empty());
    found.map(|found| to_value(found).unwrap())
}

fn shown(of: impl serde::Serialize) -> Value {
    to_value(of).unwrap()
}

fn count_of(counts: &Value, key: &str) -> u64 {
    let mut counts = counts.as_array().unwrap().iter();
    counts.find(|it| it["key"] == key).unwrap()["count"]
        .as_u64()
        .unwrap()
}

/// What the shipped strategy decided in the backtest of the sample day.
static TRADED: LazyLock<Vec<Decision>> = LazyLock::new(|| {
    let decisions = BACKTEST
        .records
        .iter()
        .filter_map(|record| match &record.event {
            Event::DecisionRecorded(decision) => Some(decision.clone()),
            _ => None,
        });
    decisions.collect()
});

fn of_signal(decision: &Decision) -> (&intellect_core::signal_types::Signal, Option<String>) {
    let Judged::Signal {
        signal, contract, ..
    } = &decision.judged
    else {
        panic!("not of a signal: {decision:?}");
    };
    (signal, contract.as_ref().map(ToString::to_string))
}

fn row(at: &str, contract: Option<&str>, what: &str) -> String {
    let strike = contract.and_then(|it| it.rsplit_once("20270310:"));
    format!(
        "{at} {} {what}",
        strike.map_or("no strike", |(_, strike)| strike)
    )
}

fn rows(found: &Value) -> Vec<String> {
    let samples = found["samples"].as_array().unwrap().iter();
    let one = |it: &Value| {
        let at = it["at"].as_str().unwrap();
        assert!(
            at.starts_with("2027-03-10T") && at.ends_with("-05:00"),
            "{at}"
        );
        row(
            &at[11..16],
            it["contract"].as_str(),
            it["outcome"].as_str().unwrap(),
        )
    };
    samples.map(one).collect()
}

/// The same rows out of the journal of the backtest, whose strategy had the same day before it.
fn of_the_backtest() -> Vec<String> {
    let registry = Registry::shipped().unwrap();
    let one = |decision: &Decision| {
        let (signal, contract) = of_signal(decision);
        let at = registry.local_time(InstrumentId::Spy, signal.bar_close);
        let what = match &decision.outcome {
            Outcome::Approved => "ENTRY",
            Outcome::NoTrade(why) | Outcome::Suppressed(why) => match why.code {
                ReasonCode::SignalCooling => "COOLING",
                ReasonCode::VogNoGo if decision.gates.last().unwrap().conditions.is_empty() => {
                    "NO_GO_WAIT"
                }
                ReasonCode::VogNoGo => "NO_GO",
                other => panic!("{other}"),
            },
        };
        row(&at[11..16], contract.as_deref(), what)
    };
    TRADED.iter().map(one).collect()
}

/// REQ-STU-006: the preview of the shipped strategy says of each signal what the backtest of the
/// same day decided about it.
#[test]
fn t_stu_012_a_preview_of_a_strategy_finds_what_the_backtest_of_the_day_decides() {
    let temp = Temp::new("preview-strategy");
    let engine = made(&temp);
    let found = result(&temp, &draft(&engine, BOTH), &[SAMPLE]).unwrap();
    let expected = [
        "11:44 6015:C ENTRY",
        "10:22 6010:C NO_GO",
        "10:24 6015:C NO_GO",
        "11:46 no strike COOLING",
        "11:50 no strike COOLING",
        "12:58 6000:P NO_GO",
        "13:02 5995:P NO_GO",
        "13:08 5990:P NO_GO",
        "13:18 5990:P NO_GO",
        "13:22 5990:P NO_GO_WAIT",
        "13:34 5990:P NO_GO",
    ];
    assert_eq!(rows(&found), expected);
    let (mut here, mut there) = (rows(&found), of_the_backtest());
    here.sort();
    there.sort();
    assert_eq!(here, there);

    let counts = json!([
        {"key": "heard", "count": 11},
        {"key": "OUTSIDE_WINDOW", "count": 0},
        {"key": "COOLING", "count": 2},
        {"key": "ONLY_IF_FAILED", "count": 0},
        {"key": "ONLY_IF_SKIPPED", "count": 0},
        {"key": "NO_STRIKE", "count": 0},
        {"key": "NO_GO_WAIT", "count": 1},
        {"key": "NO_GO", "count": 7},
        {"key": "INSUFFICIENT_DATA", "count": 0},
        {"key": "BYPASSED", "count": 0},
        {"key": "ENTRY", "count": 1},
    ]);
    assert_eq!(found["counts"], counts);
    assert_eq!(found["samples_total"], 11);
    // The entry has the price of its order, and each check that it passed.
    let entry = &found["samples"][0];
    assert_eq!(
        (&entry["strike"], &entry["premium"]),
        (&json!("6015.00"), &json!("4.70"))
    );
    assert_eq!(entry["scanner"], CALL);
    let gates = |sample: &Value| {
        let gates = sample["gates"].as_array().unwrap().iter();
        let gates = gates.map(|gate| (gate["name"].clone(), gate["verdict"].clone()));
        gates.collect::<Vec<_>>()
    };
    let gate = |name, verdict| (json!(name), json!(verdict));
    assert_eq!(
        gates(entry),
        [gate("signal", "PASS"), gate("confirm", "PASS")]
    );
    let no_go = &found["samples"][1];
    assert_eq!(
        gates(no_go),
        [gate("signal", "PASS"), gate("confirm", "FAIL")]
    );
    assert_eq!(gates(&found["samples"][3]), [gate("signal", "PASS")]);
    // Every signal that came to the last check has each of its conditions counted.
    let tallies = found["conditions"].as_array().unwrap();
    assert_eq!(tallies.len(), 5);
    for (place, tally) in tallies.iter().enumerate() {
        assert_eq!(
            (&tally["gate"], &tally["path"]),
            (&json!("confirm"), &json!([place]))
        );
        let of = |key: &str| tally[key].as_u64().unwrap();
        assert_eq!(
            of("pass") + of("fail") + of("skip") + of("not_evaluated"),
            8,
            "{tally}"
        );
    }
    assert_eq!(found["skipped"], json!([]));
    let head = [
        ("engine", json!("REPLAY")),
        ("kind", json!("STRATEGY")),
        (
            "label",
            json!("SIMULATED · replayed over SYNTHETIC sessions"),
        ),
        ("sessions", json!(1)),
        ("synthetic_sessions", json!(1)),
        ("from", json!("2027-03-10T09:29:00-05:00")),
    ];
    for (field, value) in head {
        assert_eq!(found[field], value, "{field}");
    }
    let notes = found["notes"].as_array().unwrap();
    let limits = notes.last().unwrap().as_str().unwrap();
    assert!(limits.contains("a preview places no order"), "{notes:?}");
}

/// The sample day and a recorded one of a few minutes with one signal, one after the other.
#[test]
fn t_stu_012_a_preview_of_a_scanner_finds_its_signals_and_says_which_sessions_were_made() {
    let temp = Temp::new("preview-scanner");
    let engine = made(&temp);
    let recorded = Session {
        name: "recorded",
        kind: SessionKind::Recorded,
        text: a_day_with_a_trade(),
    };
    let draft = draft(&engine, CALL);
    let alone = result(&temp, &draft, &[recorded]).unwrap();
    assert_eq!(
        alone["label"],
        "SIMULATED · replayed over recorded sessions"
    );
    assert_eq!(
        (&alone["sessions"], &alone["synthetic_sessions"]),
        (&json!(1), &json!(0))
    );
    let found = result(&temp, &draft, &[SAMPLE, recorded]).unwrap();
    let label = "SIMULATED · replayed over recorded and SYNTHETIC sessions";
    assert_eq!(found["label"], label);
    assert_eq!(
        (&found["sessions"], &found["synthetic_sessions"]),
        (&json!(2), &json!(1))
    );
    // The span goes to the end of the longer one, although the shorter one was played last.
    assert_eq!(found["from"], "2027-03-10T09:29:00-05:00");
    assert!(
        found["to"].as_str().unwrap() > "2027-03-10T16:00",
        "{found}"
    );
    assert!(
        alone["to"].as_str().unwrap() < "2027-03-10T09:46",
        "{alone}"
    );

    // Its signals are those that the strategy of the backtest heard from it, with their prices.
    let heard = TRADED.iter().map(of_signal);
    let heard = heard.filter(|(signal, _)| signal.scanner.id.to_string() == CALL);
    let heard: Vec<_> = heard
        .map(|(signal, _)| {
            let SignalOn::Contract(contract) = &signal.on else {
                panic!("{signal:?}");
            };
            json!([
                contract.to_string(),
                signal.price.unwrap().to_string(),
                "SIGNAL"
            ])
        })
        .collect();
    let samples = found["samples"].as_array().unwrap().iter();
    let samples: Vec<_> = samples
        .map(|it| json!([it["contract"], it["premium"], it["outcome"]]))
        .collect();
    assert_eq!((heard.len(), samples.len()), (5, 6));
    assert_eq!(samples[..5], heard);
    assert_eq!(alone["samples"], json!([found["samples"][5]]));
    let count = |found: &Value, key: &str| count_of(&found["counts"], key);
    let fired = |found| ["passed", "cooled", "fired"].map(|key| count(found, key));
    assert_eq!((fired(&alone), fired(&found)), ([1, 0, 1], [6, 0, 6]));
    // Each bar was judged, or a note says why it was not.
    let missed = |found: &Value| -> u64 {
        let notes = found["notes"].as_array().unwrap().iter();
        let words = notes.map(|note| note.as_str().unwrap().split(' ').nth(1).unwrap());
        words.map(|word| word.parse::<u64>().unwrap()).sum()
    };
    let bars = |found: &Value| count(found, "moments") + missed(found);
    assert_eq!(bars(&found) - bars(&alone), BARS);
    let [tally] = &found["conditions"].as_array().unwrap()[..] else {
        panic!("{found}");
    };
    assert_eq!(
        (&tally["gate"], &tally["type"]),
        (&json!("signal"), &json!("ema_cross"))
    );
    // Two strikes at one bar can hold, and one of them is chosen.
    assert!(tally["pass"].as_u64().unwrap() >= 6, "{tally}");
}

/// What it had found up to there would look like a day on which nothing came later.
#[test]
fn a_replay_that_ends_before_its_day_is_no_result() {
    let temp = Temp::new("preview-ends-early");
    let engine = made(&temp);
    let draft = draft(&engine, BOTH);
    let day = Session {
        text: a_day_with_a_trade(),
        ..SAMPLE
    };
    let registry = Arc::new(Registry::shipped().unwrap());
    let found = Arc::default();
    // The first Decision of the day gets no id.
    let mut none = SeededIds::new(SEED);
    none.continue_at(u64::MAX);
    let ended = replay(&draft, &day, temp.0.path(), &registry, (none, &found));
    assert!(matches!(ended, Err(NoResult::EndedEarly)), "{ended:?}");
    assert!(folders(temp.0.path()).is_empty());
    let ids = SeededIds::new(SEED);
    replay(&draft, &day, temp.0.path(), &registry, (ids, &found)).unwrap();
}

/// 12 §9.5: a session without an instrument of the draft would find nothing.
#[test]
fn t_stu_011_a_draft_whose_instruments_no_session_holds_is_not_replayed() {
    let temp = Temp::new("preview-missing");
    let engine = made(&temp);
    create(&engine, 4, "spy_move_put_5m");
    let missing = |id: &str, sessions: &[Session]| {
        let answer = result(&temp, &draft(&engine, id), sessions);
        let Err(NoResult::Refused(reason)) = answer else {
            panic!("{answer:?}");
        };
        assert_eq!(reason.code, ReasonCode::NoSessionToReplay);
        to_value(&reason.evidence).unwrap()["missing"].clone()
    };
    assert_eq!(missing("spy_move_put_5m", &[SAMPLE]), json!(["SPY"]));
    assert_eq!(missing(CALL, &[]), json!(["SPX"]));

    // One that reads two is not replayed over a session with one of them, and only the other one is
    // named.
    let asked = call("studio.definition", json!({"id": "spy_move_put_5m"}));
    let mut body = send(&engine, &asked)["body"].take();
    let members = body["condition"]["members"].as_array_mut().unwrap();
    let mut second = members[0].clone();
    second["look_at"] = json!("SPX");
    members.push(second);
    let edit = json!({"id": "spy_move_put_5m", "base_version": null, "body": body});
    let done = send(&engine, &command(5, "studio.save_draft", edit));
    assert_eq!(done, json!({"command_id": id(5)}));
    assert_eq!(missing("spy_move_put_5m", &[SAMPLE]), json!(["SPY"]));
    assert_eq!(missing("spy_move_put_5m", &[]), json!(["SPX", "SPY"]));
}

static ENTRY: LazyLock<&'static Decision> = LazyLock::new(|| {
    let mut all = TRADED.iter();
    all.find(|decision| decision.outcome == Outcome::Approved)
        .unwrap()
});

fn condition(path: u16, verdict: Option<Verdict>) -> NodeResult {
    NodeResult {
        path: vec![path],
        node: Node::Condition {
            look_at: LookAt::OptionStrike,
            time_frame: TimeFrame::Min2,
            rule_type: "ema_cross".to_owned(),
            values: Default::default(),
        },
        verdict,
    }
}

/// The entry of the day, had this gate ended it.
fn ended(gate: Gate, verdict: Verdict, vog: Option<VogOutcome>) -> Decision {
    let mut decision = (*ENTRY).clone();
    let at = decision
        .gates
        .iter()
        .position(|it| it.gate == gate)
        .unwrap();
    decision.gates.truncate(at + 1);
    decision.gates[at].verdict = verdict;
    decision.vog = vog;
    decision.outcome = Outcome::Suppressed(Reason::new(ReasonCode::VogNoGo, []));
    decision
}

fn told(found: &Found, id: &str) -> found::Told {
    let id = match id {
        BOTH => DefinitionId::Strategy(id.parse().unwrap()),
        _ => DefinitionId::Scanner(id.parse().unwrap()),
    };
    found.told(&id, &|at| at.0.to_string())
}

#[test]
fn each_gate_that_ends_a_signal_has_an_outcome_of_its_own() {
    let skip = Verdict::Skip(SkipReason::Stale);
    let no_go = Some(VogOutcome::NoGo);
    let no_data = Some(VogOutcome::InsufficientData);
    let cases = [
        (
            ended(Gate::SessionWindow, Verdict::Fail, None),
            "OUTSIDE_WINDOW",
        ),
        (ended(Gate::SignalCooling, Verdict::Fail, None), "COOLING"),
        (
            ended(Gate::StrategyRules, Verdict::Fail, None),
            "ONLY_IF_FAILED",
        ),
        (ended(Gate::StrategyRules, skip, None), "ONLY_IF_SKIPPED"),
        (
            ended(Gate::StrikeSelection, Verdict::Fail, None),
            "NO_STRIKE",
        ),
        (ended(Gate::Vog, Verdict::Fail, None), "NO_GO_WAIT"),
        (ended(Gate::Vog, Verdict::Fail, no_go), "NO_GO"),
        (ended(Gate::Vog, skip, no_data), "INSUFFICIENT_DATA"),
        ((*ENTRY).clone(), "ENTRY"),
    ];
    let bypassed = Decision {
        vog: Some(VogOutcome::Bypassed),
        ..(*ENTRY).clone()
    };
    for (decision, expected) in cases.into_iter().chain([(bypassed, "BYPASSED")]) {
        let mut found = Found::default();
        found.decided(&decision);
        let told = told(&found, BOTH);
        assert_eq!(shown(told.samples[0].outcome), expected);
        let counts = shown(&told.counts);
        for one in counts.as_array().unwrap() {
            let is_it = one["key"] == "heard" || one["key"] == expected;
            assert_eq!(one["count"], u64::from(is_it), "{expected}: {one}");
        }
    }
    // One that no gate has judged was heard before, and counts as nothing.
    let mut again = (*ENTRY).clone();
    again.gates.clear();
    again.outcome = Outcome::Suppressed(Reason::new(ReasonCode::VogNoGo, []));
    let mut found = Found::default();
    found.decided(&again);
    assert_eq!(told(&found, BOTH).samples_total, 0);
}

/// "Only if" has a tree for calls and one for puts, and the same place in both is two conditions.
#[test]
fn what_could_not_be_judged_is_counted_by_its_reason_and_each_condition_at_its_place() {
    let stale = Verdict::Skip(SkipReason::Stale);
    let no_bars = Verdict::Skip(SkipReason::NoBars);
    let only_if = |verdict, conditions| {
        let mut decision = ended(Gate::StrategyRules, verdict, None);
        decision.gates.last_mut().unwrap().conditions = conditions;
        decision
    };
    let mut found = Found::default();
    let first = vec![condition(0, Some(stale)), condition(1, None)];
    found.decided(&only_if(stale, first));
    found.decided(&only_if(no_bars, vec![condition(0, Some(no_bars))]));
    found.decided(&only_if(no_bars, vec![condition(0, Some(Verdict::Pass))]));
    let of_put = TRADED
        .iter()
        .find(|it| of_signal(it).0.scanner.id.to_string() == PUT);
    let mut put = of_put.unwrap().clone();
    let rules = put
        .gates
        .iter()
        .position(|it| it.gate == Gate::StrategyRules)
        .unwrap();
    put.gates.truncate(rules + 1);
    put.gates[rules] = GateRecord {
        verdict: Verdict::Fail,
        conditions: vec![condition(0, Some(Verdict::Fail))],
        ..put.gates[rules].clone()
    };
    found.decided(&put);
    let told = told(&found, BOTH);
    let expected = json!([{"code": "NO_BARS", "count": 2}, {"code": "STALE", "count": 1}]);
    assert_eq!(shown(&told.skipped), expected);
    let tallies = shown(&told.conditions);
    let tallies = tallies.as_array().unwrap().iter().map(|it| {
        assert_eq!(it["gate"], "only_if");
        let results = ["pass", "fail", "skip", "not_evaluated"];
        (
            it["path"][0].clone(),
            results.map(|key| it[key].as_u64().unwrap()),
        )
    });
    let mut tallies: Vec<_> = tallies
        .map(|(path, of)| (path.as_u64().unwrap(), of))
        .collect();
    tallies.sort();
    let expected = [(0, [0, 1, 0, 0]), (0, [1, 0, 2, 0]), (1, [0, 0, 0, 1])];
    assert_eq!(tallies, expected);
    let gate = &shown(&told.samples)[0]["gates"][1];
    assert_eq!(
        (&gate["name"], &gate["verdict"]),
        (&json!("only_if"), &json!("SKIP"))
    );
}

#[test]
fn sixty_samples_are_shown_and_the_entries_come_first() {
    let mut found = Found::default();
    for _ in 0..61 {
        found.decided(&ended(Gate::SignalCooling, Verdict::Fail, None));
    }
    found.decided(&ENTRY);
    let told = told(&found, BOTH);
    assert_eq!((told.samples.len(), told.samples_total), (60, 62));
    assert_eq!(shown(told.samples[0].outcome), "ENTRY");
    assert_eq!(shown(told.samples[1].outcome), "COOLING");
    assert_eq!(count_of(&shown(&told.counts), "COOLING"), 61);
}

/// A bar that is not the scanner's is no moment. One that nobody could judge is, and it is told.
#[test]
fn a_moment_of_a_scanner_counts_once_however_many_strikes_it_had() {
    let (signal, _) = of_signal(&ENTRY);
    let answer = |verdict| Answer {
        on: signal.on.clone(),
        price: signal.price,
        bar_count: 30,
        verdict,
        conditions: vec![condition(0, Some(verdict))],
    };
    let judged = |verdicts: &[Verdict]| Judgement {
        answers: verdicts.iter().map(|verdict| answer(*verdict)).collect(),
        skipped: Vec::new(),
    };
    let stale = Verdict::Skip(SkipReason::Stale);
    let mut found = Found::default();
    let signal = Box::new(signal.clone());
    for scanned in [
        Scanned::NoneHolds(judged(&[Verdict::Fail, stale, stale])),
        Scanned::Cooled(judged(&[Verdict::Pass, Verdict::Fail])),
        Scanned::Fired(signal, judged(&[Verdict::Pass, stale])),
        Scanned::NotJudged(NotJudged::NotItsClock),
        Scanned::NotJudged(NotJudged::BeforeTheStart),
        Scanned::NotJudged(NotJudged::JudgedBefore),
        Scanned::NotJudged(NotJudged::NoStrike(Vec::new())),
        Scanned::NotJudged(NotJudged::NoInstrument),
        Scanned::NotJudged(NotJudged::OtherBar(None)),
    ] {
        found.scanned(&scanned);
    }
    let told = told(&found, CALL);
    let expected = json!([
        {"key": "moments", "count": 3},
        {"key": "passed", "count": 2},
        {"key": "cooled", "count": 1},
        {"key": "fired", "count": 1},
    ]);
    assert_eq!(shown(&told.counts), expected);
    // The skip of a moment at which another strike held hid nothing.
    assert_eq!(shown(&told.skipped), json!([{"code": "STALE", "count": 1}]));
    let tally = &shown(&told.conditions)[0];
    let results = ["pass", "fail", "skip", "not_evaluated"].map(|key| tally[key].clone());
    assert_eq!(json!(results), json!([2, 2, 3, 0]));
    let expected = [
        "At 1 closed bar(s) a scanner was not judged: no strike was inside its limits.",
        "At 2 closed bar(s) a scanner was not judged: the market data for it were missing.",
    ];
    assert_eq!(told.notes, expected);
}
