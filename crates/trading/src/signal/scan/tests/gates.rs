//! The session with the trade windows, the cooling, and "Only if" (12 §3 to §5).

use super::*;
use crate::signal::eval::{GateRules, Preset, RuleGate};
use crate::signal::plan::tests::{record, running};
use intellect_core::event::DefinitionId;
use intellect_core::signal_types::{EntryMarket, Gate, GateRecord, OrderPrice, SkipReason, Ticket};
use std::slice;

fn windows(texts: &[&str]) -> TradeWindows {
    let texts: Vec<_> = texts.iter().map(|text| (*text).to_owned()).collect();
    TradeWindows::read(&texts, Some("America/New_York"), clock_time).unwrap()
}

/// The market in which the session runs, or the next one waits.
fn in_session(session: Option<Session>) -> MarketSnapshot {
    let ended = Some("20270309".parse().unwrap());
    market(InstrumentState {
        session,
        ended,
        ..spx(vec![])
    })
}

/// The next session, as the market side gives it from the moment the regular hours end.
fn next_session() -> MarketSnapshot {
    let next = REGISTRY.session(InstrumentId::Spx, at("2027-03-10T16:00"));
    let mut state = spx(vec![]);
    state.session = Some(next.unwrap().clone());
    state.ended = Some(today().date);
    market(state)
}

#[test]
fn a_signal_inside_the_session_and_a_window_passes_the_first_gate() {
    let signal = signal_at("10:00", on_index(Right::Call));
    let windows = windows(&["09:35-11:30", "09:50-12:00"]);
    let gated = session_window(&signal, &in_session(Some(today())), &windows);
    let values = evidence([
        ("session_date", text("20270310")),
        ("bar_close", EvidenceValue::At(at("2027-03-10T10:00"))),
        ("windows", text("09:35-11:30, 09:50-12:00 America/New_York")),
        ("window", text("09:35-11:30")),
    ]);
    let record = GateRecord {
        gate: Gate::SessionWindow,
        verdict: Verdict::Pass,
        values,
        conditions: vec![],
    };
    assert_eq!(
        gated,
        Gated {
            record,
            ended: None
        }
    );
}

/// Scenario 109, and point j of ADR-0046.
#[test]
fn t_fsm_340_the_bar_that_closes_with_the_session_is_outside() {
    // The window would let all of them pass.
    let all_day = windows(&["00:00-23:59"]);
    let judge = |time: &str, market: &MarketSnapshot| {
        session_window(&signal_at(time, on_index(Right::Put)), market, &all_day)
    };
    let running = in_session(Some(today()));
    for (time, passes) in [
        ("09:29", false),
        ("09:30", true),
        ("15:59", true),
        ("16:00", false),
    ] {
        let gated = judge(time, &running);
        assert_eq!(gated.ended.is_none(), passes, "{time}");
    }
    let gated = judge("16:00", &next_session());
    let reason = Reason::new(
        ReasonCode::SessionClosed,
        [
            ("instrument", text("SPX")),
            ("session_date", text("20270310")),
            ("next_open", text("20270311 08:30 America/Chicago")),
            (
                "next_step",
                text("Nothing to do: a signal ends with its session"),
            ),
        ],
    );
    assert!(reason.fits_schema());
    assert_eq!(gated.ended, Some(Outcome::Suppressed(reason)));
    assert_eq!(gated.record.verdict, Verdict::Fail);
    let values = evidence([
        ("session_date", EvidenceValue::Absent),
        ("bar_close", EvidenceValue::At(at("2027-03-10T16:00"))),
        ("windows", text("00:00-23:59 America/New_York")),
        ("window", EvidenceValue::Absent),
    ]);
    assert_eq!(gated.record.values, values);
}

#[test]
fn an_unknown_session_is_closed_and_says_what_is_not_known() {
    let signal = signal_at("10:00", on_index(Right::Call));
    let all_day = windows(&["00:00-23:59"]);
    let closed = |market: &MarketSnapshot| {
        let ended = session_window(&signal, market, &all_day).ended;
        let Some(Outcome::Suppressed(reason)) = ended else {
            panic!("{ended:?}");
        };
        assert_eq!(reason.code, ReasonCode::SessionClosed);
        assert!(reason.fits_schema());
        ["session_date", "next_open"].map(|name| reason.evidence[name].clone())
    };
    let no_time = text("a time that is not known yet");
    let no_date = text("a date that is not known yet");
    let date = text("20270309");
    assert_eq!(closed(&in_session(None)), [date.clone(), no_time.clone()]);
    // SPX is not in the snapshot.
    let elsewhere = market(InstrumentState {
        instrument: InstrumentId::Spy,
        ..spx(vec![])
    });
    assert_eq!(closed(&elsewhere), [no_date, no_time.clone()]);
    // Later on the same day, in a zone that no clock has.
    let mut session = today();
    session.zone = "America/Nowhere".parse().unwrap();
    session.regular.open = at("2027-03-10T10:01");
    assert_eq!(closed(&in_session(Some(session))), [date, no_time]);
}

#[test]
fn a_signal_outside_every_window_is_not_traded() {
    let windows = windows(&["09:35-11:30", "13:30-15:30"]);
    let judge = |time: &str| {
        let signal = signal_at(time, on_index(Right::Call));
        session_window(&signal, &in_session(Some(today())), &windows)
    };
    assert_eq!(judge("11:29").ended, None);
    let gated = judge("11:30");
    let cause = "11:30 America/New_York is outside the trade windows of this strategy: \
                 09:35-11:30, 13:30-15:30 America/New_York";
    let reason = Reason::new(ReasonCode::TradeWindowClosed, [("cause", text(cause))]);
    assert!(reason.fits_schema());
    assert_eq!(gated.ended, Some(Outcome::Suppressed(reason)));
    assert_eq!(gated.record.verdict, Verdict::Fail);
    // The session was open, and no window was.
    assert_eq!(gated.record.values["session_date"], text("20270310"));
    assert_eq!(gated.record.values["window"], EvidenceValue::Absent);
    // A bar outside both ends with the session, which is judged first.
    let Some(Outcome::Suppressed(reason)) = judge("16:02").ended else {
        panic!("it was let pass");
    };
    assert_eq!(reason.code, ReasonCode::SessionClosed);
}

/// Each instrument has a session of its own, and the extended hours are not the session.
#[test]
fn t_fsm_340_the_session_is_the_regular_one_of_the_instrument_of_the_signal() {
    let on = |underlying| {
        let right = Right::Call;
        SignalOn::Instrument { underlying, right }
    };
    // SPX closes at 13:00 on this day, and SPY has extended hours on both sides of its session.
    let mut short = spx(vec![]);
    short.session.as_mut().unwrap().regular.close = at("2027-03-10T13:00");
    let own = spy(vec![]);
    let extended = own.session.as_ref().unwrap().extended.unwrap();
    assert!(extended.open.0 < at("2027-03-10T08:00").0);
    assert!(extended.close.0 > at("2027-03-10T16:02").0);
    let (clock, offsets) = (windows(&["00:00-23:59"]), windows(&["open+0-close-60"]));
    for turned in [false, true] {
        let mut market = market_at(at("2027-03-10T10:00"), [short.clone(), own.clone()]);
        if turned {
            market.instruments.reverse();
        }
        let judge = |time: &str, underlying, windows: &TradeWindows| {
            let ended = session_window(&signal_at(time, on(underlying)), &market, windows).ended;
            ended.map(|ended| match ended {
                Outcome::Suppressed(reason) => reason.code,
                other => panic!("{other:?}"),
            })
        };
        let closed = Some(ReasonCode::SessionClosed);
        let outside = Some(ReasonCode::TradeWindowClosed);
        for (time, underlying, windows, expected) in [
            ("08:00", UnderlyingId::Spy, &clock, closed),
            ("09:28", UnderlyingId::Spy, &clock, closed),
            ("09:30", UnderlyingId::Spy, &clock, None),
            ("13:00", UnderlyingId::Spy, &clock, None),
            ("15:58", UnderlyingId::Spy, &clock, None),
            ("16:02", UnderlyingId::Spy, &clock, closed),
            ("12:58", UnderlyingId::Spx, &clock, None),
            ("13:00", UnderlyingId::Spx, &clock, closed),
            ("14:58", UnderlyingId::Spy, &offsets, None),
            ("15:00", UnderlyingId::Spy, &offsets, outside),
            ("11:58", UnderlyingId::Spx, &offsets, None),
            ("12:00", UnderlyingId::Spx, &offsets, outside),
        ] {
            assert_eq!(judge(time, underlying, windows), expected, "{time}");
        }
    }
}

#[test]
fn every_window_of_a_strategy_counts() {
    let windows = windows(&["09:35-10:00", "11:00-11:30", "13:30-14:00", "15:00-15:30"]);
    let open = |time: &str| {
        let signal = signal_at(time, on_index(Right::Call));
        let gated = session_window(&signal, &in_session(Some(today())), &windows);
        gated.record.values["window"].clone()
    };
    for (time, expected) in [
        ("09:40", "09:35-10:00"),
        ("11:10", "11:00-11:30"),
        ("13:40", "13:30-14:00"),
        ("15:10", "15:00-15:30"),
    ] {
        assert_eq!(open(time), text(expected));
    }
    for time in ["10:30", "12:00", "14:30", "15:40"] {
        assert_eq!(open(time), EvidenceValue::Absent, "{time}");
    }
}

/// Whether the strategy "own" cools for 15 minutes on this signal.
fn cools(memory: &Memory, signal: &Signal) -> bool {
    let own = strategy("own").id;
    cooling(&own, 15, signal, memory).ended.is_some()
}

#[test]
fn t_sig_013_a_strategy_cools_for_its_minutes_after_a_trade() {
    let mut memory = nothing();
    let own = strategy("own").id;
    let judge = |minutes, time: &str, memory: &Memory| {
        cooling(
            &own,
            minutes,
            &signal_at(time, on_index(Right::Call)),
            memory,
        )
    };
    // Nothing was traded yet.
    let gated = judge(15, "10:00", &memory);
    let values = |last| {
        evidence([
            ("last_trade", last),
            ("cooldown_minutes", EvidenceValue::Integer(15)),
        ])
    };
    let passed = |last| Gated {
        record: GateRecord {
            gate: Gate::SignalCooling,
            verdict: Verdict::Pass,
            values: values(last),
            conditions: vec![],
        },
        ended: None,
    };
    assert_eq!(gated, passed(EvidenceValue::Absent));
    let traded = signal_at("10:00", on_index(Right::Call));
    memory.learn(&decided("own", traded, Outcome::Approved));
    let last = EvidenceValue::At(at("2027-03-10T10:00"));
    let gated = judge(15, "10:14", &memory);
    let reason = Reason::new(
        ReasonCode::SignalCooling,
        [
            ("strategy", text("own")),
            ("scanner", text("own_spx")),
            ("instrument", text("SPX")),
            ("direction", text("CALL")),
            ("last_trade", last.clone()),
            ("cooldown_minutes", EvidenceValue::Integer(15)),
        ],
    );
    assert!(reason.fits_schema());
    assert_eq!(gated.ended, Some(Outcome::Suppressed(reason)));
    assert_eq!(gated.record.verdict, Verdict::Fail);
    assert_eq!(gated.record.values, values(last.clone()));
    // At exactly 15 minutes it is over, and a nanosecond before it is not.
    assert_eq!(judge(15, "10:15", &memory), passed(last));
    let mut early = signal_at("10:15", on_index(Right::Call));
    early.bar_close.0 -= 1;
    assert!(cools(&memory, &early));
    // Without minutes there is no cooling, and a bar before the trade is never after it.
    assert_eq!(judge(0, "10:00", &memory).ended, None);
    assert!(judge(0, "09:58", &memory).ended.is_some());
    // The longest that a strategy may have (18): four hours.
    assert!(judge(240, "13:58", &memory).ended.is_some());
    assert_eq!(judge(240, "14:00", &memory).ended, None);
}

/// A live trade cools the strategy as one on paper and one of the Dry Run do.
#[test]
fn t_sig_013_a_trade_of_every_book_begins_the_cooling() {
    for book in [Book::Live, Book::Paper, Book::Dry] {
        let traded = signal_at("10:00", on_index(Right::Call));
        let mut memory = nothing();
        memory.learn(&Decision {
            book,
            ..decided("own", traded, Outcome::Approved)
        });
        let next = signal_at("10:14", on_index(Right::Call));
        assert!(cools(&memory, &next), "{book:?}");
    }
}

#[test]
fn t_sig_013_a_call_cools_without_the_put_and_each_scanner_and_strategy_for_itself() {
    let mut memory = nothing();
    let call = || signal_at("10:02", on_index(Right::Call));
    let traded = signal_at("10:00", on_index(Right::Call));
    memory.learn(&decided("own", traded, Outcome::Approved));
    assert!(cools(&memory, &call()));
    assert!(!cools(&memory, &signal_at("10:02", on_index(Right::Put))));
    let scanner = Signal {
        scanner: scanner_ref("another"),
        ..call()
    };
    assert!(!cools(&memory, &scanner));
    let instrument = SignalOn::Instrument {
        underlying: UnderlyingId::Spy,
        right: Right::Call,
    };
    assert!(!cools(&memory, &signal_at("10:02", instrument)));
    let other = strategy("other").id;
    assert_eq!(cooling(&other, 15, &call(), &memory).ended, None);
    // A signal that names its strike is about the same instrument and side, whichever strike it is.
    let strikes = ["5900:C", "5910:C", "5900:P"].map(|name| {
        let contract = strike(name, "1").contract;
        cools(&memory, &signal_at("10:02", SignalOn::Contract(contract)))
    });
    assert_eq!(strikes, [true, true, false]);
}

/// The trading core refuses a proposal of the scanner that was archived meanwhile, and the Decision
/// that says so brings nothing back.
#[test]
fn t_stu_015_an_archive_takes_the_cooldowns_with_it_and_a_pause_does_not() {
    let call = |time| signal_at(time, on_index(Right::Call));
    let of_the_other = |time| Signal {
        scanner: scanner_ref("another"),
        ..call(time)
    };
    let refused_strike = Decision {
        judged: Judged::Signal {
            strategy: strategy("own"),
            signal: Box::new(of_the_other("10:00")),
            contract: Some(strike("5900:C", "1").contract),
            proposal: None,
        },
        vog: Some(VogOutcome::NoGo),
        ..decided("own", call("10:00"), Outcome::Suppressed(no_trade()))
    };
    let all = [
        decided("own", call("10:00"), Outcome::Approved),
        decided("own", of_the_other("10:00"), Outcome::Approved),
        decided("other", call("10:00"), Outcome::Approved),
        refused_strike,
    ];
    let scanner = |id: &str| DefinitionId::Scanner(id.parse().unwrap());
    let strategies = ["own", "other"].map(|id| DefinitionId::Strategy(id.parse().unwrap()));
    let members = [scanner("own_spx"), scanner("another")]
        .into_iter()
        .chain(strategies);
    let members: Vec<_> = members
        .map(|id| running(id, DefinitionVersion::FIRST))
        .collect();
    let plan = |members| Plan::new(Some(record(2, members)), vec![], vec![]);

    // A pause and an edit leave every time as it is.
    let mut changed = members.clone();
    changed[0].paused = true;
    changed[2].paused = true;
    changed[3].version = DefinitionVersion::new(2).unwrap();
    let mut memory = remembered(&all);
    memory.keep_those_of(&plan(changed));
    assert_eq!(memory, remembered(&all));

    let without = |gone: usize| {
        let mut members = members.clone();
        members.remove(gone);
        plan(members)
    };
    // Without the scanner "own_spx".
    let archived = without(0);
    memory.keep_those_of(&archived);
    let own_spx = scanner_ref("own_spx").id;
    let mut expected = remembered(&all);
    expected.judged.remove(&own_spx);
    expected.fired.retain(|(id, _), _| *id != own_spx);
    expected.traded.retain(|(_, id, ..), _| *id != own_spx);
    let left = [
        expected.judged.len(),
        expected.fired.len(),
        expected.traded.len(),
        expected.refused.len(),
    ];
    assert_eq!(left, [1; 4]);
    assert_eq!(memory, expected);
    assert!(!cools(&memory, &call("10:02")));
    assert!(cools(&memory, &of_the_other("10:02")));
    let late = decided("own", call("10:02"), Outcome::Suppressed(no_trade()));
    memory.learn(&late);
    memory.keep_those_of(&archived);
    expected
        .heard
        .insert(key(&strategy("own").id, &call("10:02")));
    assert_eq!(memory, expected);

    // Without the strategy "own": its trades and the strike that it refused.
    let mut memory = remembered(&all);
    memory.keep_those_of(&without(2));
    let mut expected = remembered(&all);
    let own = strategy("own").id;
    expected.traded.retain(|(id, ..), _| *id != own);
    expected.refused.clear();
    assert_eq!(expected.traded.len(), 1);
    assert_eq!(memory, expected);
}

#[test]
fn only_a_trade_begins_the_cooling() {
    let refused = [
        Outcome::Suppressed(no_trade()),
        Outcome::NoTrade(no_trade()),
    ];
    for outcome in refused {
        let mut memory = nothing();
        let signal = signal_at("10:00", on_index(Right::Call));
        memory.learn(&decided("own", signal, outcome));
        assert!(!cools(&memory, &signal_at("10:02", on_index(Right::Call))));
        // The scanner has fired all the same.
        let scanner = on_spx(Right::Call, "5899");
        let mut judged = |time| judge(&scanner, time, &spx(vec![]), &mut memory);
        assert!(matches!(judged("10:04"), Scanned::Cooled(_)));
        assert!(matches!(judged("10:06"), Scanned::Fired(..)));
    }
}

/// After a start the Decisions of the day are learned again, in any order (04 §4).
#[test]
fn the_memory_is_the_same_when_it_is_learned_from_the_decisions() {
    let scanner = on_spx(Right::Call, "5899");
    let state = spx(vec![]);
    let mut lived = nothing();
    let mut decisions = Vec::new();
    for time in ["10:00", "10:06", "10:12"] {
        let signal = signal(judge(&scanner, time, &state, &mut lived)).unwrap();
        // Two strategies hear it, and one of them trades it.
        let outcome = Outcome::Suppressed(no_trade());
        decisions.push(decided("other", signal.clone(), outcome));
        decisions.push(decided("own", signal, Outcome::Approved));
    }
    decisions.iter().for_each(|decision| lived.learn(decision));
    assert_eq!(remembered(&decisions), lived);
    decisions.reverse();
    assert_eq!(remembered(&decisions), lived);
    assert!(cools(&lived, &signal_at("10:26", on_index(Right::Call))));
    assert!(!cools(&lived, &signal_at("10:27", on_index(Right::Call))));
}

#[test]
fn an_order_of_the_owner_is_no_signal() {
    let quote = quote("3", "4");
    let ticket = Ticket {
        account: "sim:paper:SIM1".parse().unwrap(),
        contract: strike("5900:C", "1").contract,
        series_version: NonZeroU32::MIN,
        qty: NonZeroU32::MIN,
        price: OrderPrice::Market,
        target: None,
        wealth_plan: None,
        market: EntryMarket {
            at: at("2027-03-10T10:00"),
            underlying: None,
            atm_strike: None,
            quote,
            greeks: None,
            vix: None,
            figures: OptionFigures::default(),
        },
    };
    let signal = signal_at("10:00", on_index(Right::Call));
    let mut decision = decided("own", signal, Outcome::Approved);
    decision.judged = Judged::Manual(Box::new(ticket));
    let mut memory = nothing();
    memory.learn(&decision);
    assert_eq!(memory, nothing());
}

/// "Only if" with these conditions on this side, in one group. The other side is off, so it lets
/// every signal pass.
fn rules(side: Right, kind: &str, members: &[Value]) -> OnlyIfRules {
    let tree = json!({ "group": kind, "members": members });
    let gate = RuleGate {
        preset: Preset::Custom,
        condition: Some(group(tree)),
    };
    let own = GateRules::compile(&SHIPPED, &gate).unwrap();
    match side {
        Right::Call => OnlyIfRules {
            call: own,
            put: off(),
        },
        Right::Put => OnlyIfRules {
            call: off(),
            put: own,
        },
    }
}

fn off() -> GateRules {
    let gate = RuleGate {
        preset: Preset::Off,
        condition: None,
    };
    GateRules::compile(&SHIPPED, &gate).unwrap()
}

#[test]
fn t_sig_014_a_signal_is_judged_by_the_rules_of_its_own_side() {
    let own = strategy("spx_oss_2m").id;
    let state = market(spx(vec![]));
    let fails = [above("SPX", "5m", "5901")];
    let strike = |name: &str| SignalOn::Contract(strike(name, "1").contract);
    for (side, other, contracts) in [
        (Right::Call, Right::Put, ["5900:C", "5900:P"]),
        (Right::Put, Right::Call, ["5900:P", "5900:C"]),
    ] {
        let rules = rules(side, "ALL", &fails);
        let [with, without] = contracts.map(strike);
        for (on, ends) in [
            (on_index(side), true),
            (with, true),
            (on_index(other), false),
            (without, false),
        ] {
            let gated = only_if(&own, &rules, &signal_at("10:00", on), &state);
            assert_eq!(gated.ended.is_some(), ends);
        }
    }
}

#[test]
fn t_sig_014_a_signal_goes_on_only_when_only_if_passes() {
    let own = strategy("spx_oss_2m").id;
    let state = market(spx(vec![]));
    let (holds, fails) = (above("SPX", "5m", "5899"), above("SPX", "5m", "5901"));
    let missing = above("VIX", "5m", "1");
    let call = signal_at("10:00", on_index(Right::Call));
    let one = rules(Right::Call, "ALL", slice::from_ref(&holds));
    let passed = only_if(&own, &one, &call, &state);
    assert_eq!((passed.record.verdict, passed.ended), (Verdict::Pass, None));
    assert_eq!(passed.record.gate, Gate::StrategyRules);
    assert_eq!(passed.record.conditions.len(), 2);

    let item = |path: &str, result: &str| {
        evidence([
            ("path", text(path)),
            ("rule_type", text("price_level")),
            ("result", text(result)),
        ])
    };
    let inner = json!({ "group": "ANY", "members": [missing.clone(), holds.clone()] });
    for (kind, members, side, verdict, results) in [
        (
            "ALL",
            vec![inner, fails, holds.clone()],
            Right::Call,
            Verdict::Fail,
            vec![
                item(
                    "only_if.call.condition.members[0].members[0]",
                    "SKIP FRAME_NOT_BUILT",
                ),
                item("only_if.call.condition.members[0].members[1]", "PASS"),
                item("only_if.call.condition.members[1]", "FAIL"),
                item("only_if.call.condition.members[2]", "NOT_EVALUATED"),
            ],
        ),
        // What could not be judged ends the Decision as a FAIL does.
        (
            "ALL",
            vec![missing],
            Right::Put,
            Verdict::Skip(SkipReason::FrameNotBuilt),
            vec![item(
                "only_if.put.condition.members[0]",
                "SKIP FRAME_NOT_BUILT",
            )],
        ),
        (
            "NOT",
            vec![holds],
            Right::Put,
            Verdict::Fail,
            vec![item("only_if.put.condition.members[0]", "PASS")],
        ),
    ] {
        let signal = signal_at("10:00", on_index(side));
        let gated = only_if(&own, &rules(side, kind, &members), &signal, &state);
        assert_eq!(gated.record.verdict, verdict);
        let conditions = ("conditions", EvidenceValue::Items(results));
        let expected = [("strategy", text("spx_oss_2m")), conditions];
        let reason = Reason::new(ReasonCode::StrategyRuleFailed, expected);
        assert!(reason.fits_schema());
        assert_eq!(gated.ended, Some(Outcome::Suppressed(reason)));
    }
}

#[test]
fn only_if_that_is_off_lets_every_signal_pass() {
    let rules = OnlyIfRules {
        call: off(),
        put: off(),
    };
    let signal = signal_at("10:00", on_index(Right::Call));
    let gated = only_if(&strategy("own").id, &rules, &signal, &market(spx(vec![])));
    assert_eq!((gated.record.verdict, gated.ended), (Verdict::Pass, None));
    assert_eq!(gated.record.values, evidence([("preset", text("OFF"))]));
    assert_eq!(gated.record.conditions, []);
}
