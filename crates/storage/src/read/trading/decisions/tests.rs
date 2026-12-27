use super::*;
use crate::projection::testing::trading::planned;
use crate::projection::testing::{self, Db};
use crate::read::Reader;
use intellect_core::contract::Right;
use intellect_core::event::Event;
use intellect_core::reason::ReasonCode;
use intellect_core::scope::UnderlyingId;
use intellect_core::signal_types::{Decision, Judged, SkipReason, Stage};
use intellect_core::time::MonoNs;
use serde_json::json;

/// The milliseconds in the ids of the tests.
const DRAWN: i64 = 0x019b_76da_a87b;

fn decision_id(number: u64) -> DecisionId {
    DecisionId::from_bytes(testing::id(number)).unwrap()
}

fn read<T>(db: Db, of: impl Fn(&Moment<'_>) -> Result<T, ReadError>) -> T {
    of(&Reader(db.db).moment().unwrap()).unwrap()
}

/// The three of the projection: 3 of SPX, 4 of QQQ without a strike, and 5 an order of the owner.
fn three() -> Db {
    let mut db = Db::new();
    for event in testing::decisions() {
        db.apply(event).unwrap();
    }
    db
}

fn asked(db: Db, asked: DecisionsAsked, limit: usize) -> Vec<DecisionId> {
    let rows = read(db, |it| it.decisions(&asked, limit));
    rows.iter().map(|row| row.decision_id).collect()
}

#[test]
fn no_decision_and_no_scanner_is_an_empty_answer() {
    let mut reader = Reader(Db::new().db);
    let it = reader.moment().unwrap();
    let all = it.decisions(&DecisionsAsked::default(), 200).unwrap();
    assert!(all.is_empty());
    assert!(it.decision(&decision_id(3)).unwrap().is_none());
    assert!(it.scanners(TsNs(0)).unwrap().is_empty());
}

#[test]
fn t_api_055_a_list_has_what_it_asks_for_and_the_newest_first() {
    let of = |numbers: &[u64]| {
        numbers
            .iter()
            .map(|it| decision_id(*it))
            .collect::<Vec<_>>()
    };
    let all = DecisionsAsked::default();
    assert_eq!(asked(three(), all.clone(), 200), of(&[5, 4, 3]));
    assert_eq!(asked(three(), all.clone(), 2), of(&[5, 4]));
    let older = DecisionsAsked {
        before: Some(decision_id(4)),
        ..all.clone()
    };
    assert_eq!(asked(three(), older, 2), of(&[3]));
    let of_qqq = DecisionsAsked {
        instrument: Some(InstrumentId::Qqq),
        ..all.clone()
    };
    assert_eq!(asked(three(), of_qqq.clone(), 200), of(&[5, 4]));
    let of_signals = DecisionsAsked {
        of_signals: true,
        ..of_qqq.clone()
    };
    assert_eq!(asked(three(), of_signals, 200), of(&[4]));
    let suppressed = DecisionsAsked {
        outcome: Some("SUPPRESSED"),
        ..all
    };
    assert_eq!(asked(three(), suppressed, 200), of(&[5]));
}

/// Everything that a page shows comes back from the JSON as it was written.
#[test]
fn t_api_056_a_row_says_what_the_decision_said() {
    let row = read(three(), |it| it.decision(&decision_id(3))).unwrap();
    assert_eq!((row.at, row.book), (TsNs(10), Book::Paper));
    let scanner = row.scanner.unwrap();
    assert_eq!(scanner.id.to_string(), "spx_oss_call_2m");
    assert_eq!(scanner.version.get(), 1);
    let strategy = row.strategy.unwrap();
    assert_eq!(strategy.id.to_string(), "spx_oss_2m");
    assert_eq!(strategy.version.get(), 3);
    assert_eq!(row.instrument, InstrumentId::Spx);
    let contract = row.contract.unwrap();
    assert_eq!(contract.to_string(), "SPXW:SPX:20261112:5900:C");
    assert_eq!(row.outcome, "APPROVED");
    assert_eq!(row.trade_id, None);
    let stages: Vec<_> = row.trace.iter().map(|it| (it.stage, it.at)).collect();
    assert_eq!(
        stages,
        [(Stage::FeedRx, MonoNs(1)), (Stage::Rules, MonoNs(40))]
    );

    let judged = row.judged;
    assert_eq!(judged.vog, Some(VogOutcome::Go));
    assert_eq!(judged.reason, None);
    let [gate] = judged.gates.as_slice() else {
        panic!("not one gate");
    };
    assert_eq!(
        (gate.gate, gate.verdict),
        (Gate::QuoteQualified, Verdict::Pass)
    );
    assert_eq!(
        Value::Object(gate.values.clone()),
        json!({"spread": "0.05"})
    );
    let signal = judged.signal.unwrap();
    assert_eq!(signal.on, SignalOn::Contract(contract));
    assert_eq!(signal.price, Some(Px::from_micros(4_050_000)));
    assert_eq!((signal.bar_close, signal.bar_count), (TsNs(121_000), 1_950));
    let [tree, condition] = signal.conditions.as_slice() else {
        panic!("not a group with one condition");
    };
    assert!(matches!(tree.node, Place::Group(GroupKind::Any)));
    assert_eq!((tree.path.len(), tree.verdict), (0, Some(Verdict::Pass)));
    assert_eq!(
        (condition.path.as_slice(), condition.verdict),
        (&[0][..], None)
    );
    let Place::Condition {
        look_at,
        time_frame,
        rule_type,
        values,
    } = &condition.node
    else {
        panic!("not a condition");
    };
    assert_eq!(
        (*look_at, *time_frame),
        (LookAt::OptionStrike, TimeFrame::Min2)
    );
    assert_eq!(rule_type, "rvol");
    assert_eq!(Value::Object(values.clone()), json!({"bars": 20}));
}

#[test]
fn a_decision_without_a_trade_says_why_and_an_order_of_the_owner_has_no_signal() {
    let row = read(three(), |it| it.decision(&decision_id(4))).unwrap();
    assert_eq!((row.outcome.as_str(), row.contract), ("NO_TRADE", None));
    let reason = row.judged.reason.unwrap();
    assert_eq!(reason.code, ReasonCode::UnknownId);
    assert_eq!(Value::Object(reason.evidence), json!({"kind": "strike"}));
    let on = SignalOn::Instrument {
        underlying: UnderlyingId::Qqq,
        right: Right::Put,
    };
    assert_eq!(row.judged.signal.unwrap().on, on);
    let row = read(three(), |it| it.decision(&decision_id(5))).unwrap();
    assert!(row.judged.signal.is_none() && row.scanner.is_none() && row.strategy.is_none());
}

/// It keeps the first one: a late fill can open another trade for the same Decision.
#[test]
fn a_decision_names_the_trade_that_it_began() {
    let mut db = three();
    for number in [9, 8] {
        let mut trade = planned();
        trade.trade_id = TradeId::from_bytes(testing::id(number)).unwrap();
        db.apply(Event::TradePlanned(trade)).unwrap();
    }
    let rows = read(db, |it| it.decisions(&DecisionsAsked::default(), 200));
    let trades: Vec<_> = rows.iter().map(|row| row.trade_id).collect();
    let first = TradeId::from_bytes(testing::id(8)).unwrap();
    assert_eq!(trades, [None, None, Some(first)]);
}

#[test]
fn a_skip_keeps_its_code() {
    let text = r#"{"path":[1],"node":{"Group":"NOT"},"verdict":{"SKIP":"STALE"}}"#;
    let row: NodeRow = serde_json::from_str(text).unwrap();
    assert_eq!(row.verdict, Some(Verdict::Skip(SkipReason::Stale)));
}

/// The signal of the first example, at this bar and of this strike, heard by one strategy.
fn heard(number: u64, scanner: &str, bar_close: i64, contract: &str) -> Event {
    let Event::DecisionRecorded(decision) = testing::decisions().swap_remove(0) else {
        panic!("not a decision");
    };
    let mut decision = Decision {
        decision_id: decision_id(number),
        ..decision
    };
    if let Judged::Signal { signal, .. } = &mut decision.judged {
        signal.scanner.id = scanner.parse().unwrap();
        signal.bar_close = TsNs(bar_close);
        signal.on = SignalOn::Contract(contract.parse().unwrap());
    }
    Event::DecisionRecorded(decision)
}

#[test]
fn t_api_054_a_scanner_has_its_last_signal_and_each_signal_counts_once() {
    let mut db = Db::new();
    for event in testing::steps_of_a_scanner().into_iter().take(4) {
        db.apply(event).unwrap();
    }
    let (low, high) = ("SPXW:SPX:20261112:5900:C", "SPXW:SPX:20261112:5905:C");
    for event in [
        heard(1, "sc_calls", 100, low),
        // The same signal, which another strategy heard.
        heard(2, "sc_calls", 100, low),
        heard(3, "sc_calls", 100, high),
        heard(4, "sc_calls", 200, low),
        heard(5, "other", 900, low),
    ] {
        db.apply(event).unwrap();
    }
    let mut reader = Reader(db.db);
    let it = reader.moment().unwrap();
    let ms = 1_000_000;
    for (since, expected) in [(DRAWN * ms, 3), ((DRAWN + 1) * ms, 0)] {
        let rows = it.scanners(TsNs(since)).unwrap();
        let [row] = rows.as_slice() else {
            panic!("not one scanner");
        };
        assert_eq!(row.id.to_string(), "sc_calls");
        assert_eq!(row.state, DefinitionState::Active);
        assert_eq!(row.last_signal, Some(TsNs(200)));
        assert_eq!(row.signals_since, expected);
        assert!(row.is_heard);
        // The version that is applied is the one that the board shows, and there is no later one.
        let of = |version| {
            let version = DefinitionVersion::new(version).unwrap();
            let id = row.id.clone();
            it.scanner_body(&ScannerRef { id, version }).unwrap()
        };
        assert_eq!(of(1).as_ref(), Some(&row.body));
        assert_eq!(of(9), None);
    }
}

/// A draft does not run, an archived one does not either, and a strategy that is paused hears nothing.
#[test]
fn only_a_scanner_that_was_applied_is_there_and_it_says_whether_it_is_heard() {
    let rows = |events: Vec<Event>| {
        let mut db = Db::new();
        for event in events {
            db.apply(event).unwrap();
        }
        let rows = read(db, |it| it.scanners(TsNs(0)));
        let row = |row: &ScannerRow| (row.name.clone(), row.state, row.is_heard);
        rows.iter().map(row).collect::<Vec<_>>()
    };
    let steps = testing::steps_of_a_scanner();
    let name = || "Calls".to_owned();
    for (count, expected) in [
        (1, vec![]),
        (2, vec![(name(), DefinitionState::Active, false)]),
        (4, vec![(name(), DefinitionState::Active, true)]),
        (5, vec![(name(), DefinitionState::Active, false)]),
        (6, vec![(name(), DefinitionState::Paused, false)]),
        (7, vec![]),
    ] {
        assert_eq!(rows(steps[..count].to_vec()), expected, "{count}");
    }
}

#[test]
fn t_api_056_the_market_of_a_decision_is_that_of_its_record() {
    // Each record under the key that the engine gives it.
    let kept = || {
        let mut db = Db::new();
        for (event, number) in testing::decisions().into_iter().zip(3..) {
            let mut record = db.next(event);
            record.idempotency_key = IdempotencyKey::of(&testing::id(number));
            db.apply_record(record).unwrap();
        }
        db
    };
    let market = |number| read(kept(), |it| it.market_of(&decision_id(number)));
    let of_owner = market(5).unwrap();
    assert_eq!(of_owner.at, TsNs(110));
    assert_eq!(of_owner.underlying, Some(Px::from_micros(610_250_000)));
    // The signal pipeline ended the one, and nobody knows the other.
    assert!(market(4).is_none() && market(9).is_none());
}

#[test]
fn t_api_055_a_decision_says_how_its_strike_stood() {
    let strike = |number| {
        read(three(), |it| it.decision(&decision_id(number)))
            .unwrap()
            .strike
    };
    let of_strike = strike(3).unwrap();
    assert_eq!(of_strike.ema_8.unwrap().millionths(), 4_100_001);
    assert_eq!(of_strike.moxy_up, Some(false));
    assert_eq!(of_strike.moxy_above_zero, None);
    assert_eq!(of_strike.candles.unwrap().of, 3);
    assert!(strike(4).is_none());
}
