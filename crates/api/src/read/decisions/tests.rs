use super::*;
use crate::read::trades::tests::Fake;
use intellect_core::contract::Right;
use intellect_core::definition::DefinitionVersion;
use intellect_core::enums::{Book, DefinitionState, VogOutcome};
use intellect_core::market_types::{FeedEpoch, Greeks, OptionFigures, Quote, QuoteSide, Timed};
use intellect_core::num::Px;
use intellect_core::reason::ReasonCode;
use intellect_core::scope::UnderlyingId;
use intellect_core::signal_types::{Candles, EntryMarket, Gate, GroupKind, Stage, StrikeState};
use intellect_core::time::MonoNs;
use serde_json::{Value, json};
use storage::read::trading::ReasonRow;
use storage::read::trading::decisions::{GateRow, JudgedRow};

const CALL: &str = "SPXW:SPX:20261112:5900:C";
const PUT: &str = "SPXW:SPX:20261112:5880:P";
/// The clock of `Fake`.
const NOW: i64 = 10_000_000_000;

fn logged(row: stored::DecisionRow) -> Logged {
    Logged {
        decisions: vec![row],
        scanners: vec![],
        names: [("spx_call".to_owned(), "SPX calls".to_owned())].into(),
        market: None,
        more: false,
    }
}

fn labels() -> BTreeMap<String, String> {
    [("rvol".to_owned(), "Relative volume".to_owned())].into()
}

/// The one of a list.
fn listed(row: &stored::DecisionRow) -> Result<DecisionRow> {
    let list = logged(row.clone()).decisions(&Fake(None));
    list.map(|mut list| list.decisions.remove(0))
}

fn taped(row: &stored::DecisionRow) -> Option<TapeRow> {
    let tape = logged(row.clone()).tape(&Fake(None)).unwrap();
    tape.signals.into_iter().next()
}

fn decision_id() -> DecisionId {
    let mut id = [0; 16];
    (id[6], id[8], id[15]) = (0x70, 0x80, 3);
    DecisionId::from_bytes(id).unwrap()
}

fn map(value: Value) -> serde_json::Map<String, Value> {
    value.as_object().unwrap().clone()
}

fn reason() -> ReasonRow {
    ReasonRow {
        code: ReasonCode::InvalidShape,
        evidence: map(json!({ "field": "limit_px", "problem": "no price" })),
    }
}

fn condition(path: &[u16], verdict: Option<Verdict>) -> NodeRow {
    NodeRow {
        path: path.to_vec(),
        node: Place::Condition {
            look_at: LookAt::OptionStrike,
            time_frame: TimeFrame::Min2,
            rule_type: "rvol".to_owned(),
            values: map(json!({ "bars": 20 })),
        },
        verdict,
    }
}

/// The scanner named the call, and the strategy took the put.
fn row() -> stored::DecisionRow {
    let group = NodeRow {
        path: vec![],
        node: Place::Group(GroupKind::Any),
        verdict: Some(Verdict::Pass),
    };
    let signal = SignalRow {
        on: SignalOn::Contract(CALL.parse().unwrap()),
        price: Some(Px::from_micros(4_050_000)),
        bar_close: TsNs(121),
        bar_count: 1_950,
        conditions: vec![group, condition(&[0], None)],
    };
    let gate = |gate, verdict, conditions| GateRow {
        gate,
        verdict,
        values: map(json!({ "spread": "0.05" })),
        conditions,
    };
    let stale = Verdict::Skip(SkipReason::Stale);
    let stamp = |stage, at| Stamp {
        stage,
        at: MonoNs(at),
        queued_ns: None,
    };
    stored::DecisionRow {
        decision_id: decision_id(),
        at: TsNs(130),
        book: Book::Dry,
        scanner: Some(ScannerRef {
            id: "spx_call".parse().unwrap(),
            version: DefinitionVersion::new(4).unwrap(),
        }),
        strategy: Some(StrategyRef {
            id: "spx_oss_2m".parse().unwrap(),
            version: DefinitionVersion::new(3).unwrap(),
        }),
        instrument: InstrumentId::Spx,
        contract: Some(PUT.parse().unwrap()),
        strike: None,
        outcome: "NO_TRADE".to_owned(),
        judged: JudgedRow {
            signal: Some(signal),
            gates: vec![
                gate(Gate::SessionWindow, Verdict::Pass, vec![]),
                gate(
                    Gate::StrategyRules,
                    stale,
                    vec![condition(&[1], Some(stale))],
                ),
            ],
            vog: Some(VogOutcome::NoGo),
            reason: Some(reason()),
        },
        trace: vec![
            stamp(Stage::Rules, 1_000),
            stamp(Stage::Proposed, 8_999),
            stamp(Stage::Sized, 8_000),
        ],
        trade_id: None,
    }
}

fn written(it: &impl serde::Serialize) -> Value {
    serde_json::to_value(it).unwrap()
}

#[test]
fn t_api_055_a_decision_says_how_it_ended_and_at_which_gate() {
    let of_row = written(&listed(&row()).unwrap());
    let ended_by = json!({
        "gate": written(&Word(Gate::StrategyRules)),
        "reason_code": "INVALID_SHAPE",
        "message": shown_text(),
    });
    let expected = json!({
        "decision_id": "00000000-0000-7000-8000-000000000003",
        "at": "s130",
        "book": "DRY",
        "scanner": {"id": "spx_call", "version": 4, "name": "SPX calls"},
        // It has no name in the tables.
        "strategy": {"id": "spx_oss_2m", "version": 3, "name": "spx_oss_2m"},
        "instrument": "SPX",
        "side": "PUT",
        "contract_id": PUT,
        "contract": {
            "contract_id": PUT, "instrument": "SPX", "expiry": "20261112",
            "strike": "5880.00", "side": "PUT",
        },
        "outcome": "NO_TRADE",
        "ended_by": ended_by,
        "vog": "NO_GO",
        "bars": 1_950,
        "readings": null,
        "trade_id": null,
    });
    assert_eq!(of_row, expected);
}

fn shown_text() -> String {
    crate::read::trades::shown(&reason()).message
}

#[test]
fn t_api_129_the_tape_has_the_strike_and_the_time_of_the_signal() {
    let tape = written(&taped(&row()).unwrap());
    assert_eq!(tape["at"], "s121");
    assert_eq!(
        (&tape["contract_id"], &tape["side"]),
        (&json!(CALL), &json!("CALL"))
    );
    assert_eq!(tape["contract"]["strike"], "5900.00");
    assert_eq!(tape["price"], "4.05");
    assert_eq!(tape["scanner"]["name"], "SPX calls");
    assert_eq!(tape["decision"]["outcome"], "NO_TRADE");
    assert_eq!(tape["decision"]["ended_by"]["reason_code"], "INVALID_SHAPE");
    assert_eq!(tape["decision"]["strategy"]["version"], 3);
    let mut of_owner = row();
    of_owner.judged.signal = None;
    assert!(taped(&of_owner).is_none());
}

#[test]
fn without_a_contract_the_signal_says_the_side_and_nothing_at_all_is_an_error() {
    let mut row = row();
    row.contract = None;
    let of_row = listed(&row).unwrap();
    assert!(of_row.contract_id.is_none() && of_row.contract.is_none());
    assert_eq!(of_row.side, OptionSide::Call);
    let signal = row.judged.signal.as_mut().unwrap();
    signal.on = SignalOn::Instrument {
        underlying: UnderlyingId::Spx,
        right: Right::Put,
    };
    assert_eq!(listed(&row).unwrap().side, OptionSide::Put);
    let tape = taped(&row).unwrap();
    assert!(tape.contract_id.is_none() && tape.contract.is_none());
    assert_eq!(tape.side, OptionSide::Put);
    row.judged.signal = None;
    let error = listed(&row).unwrap_err();
    assert!(matches!(error, TradesError::NoContract(id) if id == decision_id()));
}

#[test]
fn an_approved_decision_was_ended_by_nothing() {
    let mut row = row();
    row.outcome = "APPROVED".to_owned();
    row.judged.reason = None;
    let of_row = listed(&row).unwrap();
    assert_eq!(of_row.outcome, DecisionOutcome::Approved);
    assert!(of_row.ended_by.is_none());
    row.outcome = "MAYBE".to_owned();
    let error = listed(&row).unwrap_err();
    assert!(matches!(error, TradesError::NoSuchState(it) if it == "MAYBE"));
}

/// A strategy that hears the same signal again suppresses it before its first gate.
#[test]
fn a_decision_that_ended_before_its_first_gate_is_shown_and_hides_no_other() {
    let mut again = row();
    again.outcome = "SUPPRESSED".to_owned();
    again.judged.gates.clear();
    again.judged.reason = Some(ReasonRow {
        code: ReasonCode::DuplicateSignal,
        evidence: map(json!({})),
    });
    let mut log = logged(again);
    log.decisions.push(row());
    let list = serde_json::to_value(log.decisions(&Fake(None)).unwrap()).unwrap();
    let list = list["decisions"].as_array().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0]["ended_by"]["gate"], Value::Null);
    assert_eq!(list[0]["ended_by"]["reason_code"], "DUPLICATE_SIGNAL");
    let tape = log.tape(&Fake(None)).unwrap();
    assert_eq!(tape.signals.len(), 2);
    assert!(log.decision(&Fake(None)).unwrap().unwrap().gates.is_empty());
}

#[test]
fn t_api_056_the_detail_has_every_gate_with_its_conditions_and_the_time_of_each_stage() {
    let detail = written(&logged(row()).decision(&Fake(None)).unwrap().unwrap());
    assert_eq!(detail["outcome"], "NO_TRADE");
    let signal = json!([
        {"path": [], "group": "ANY", "result": "PASS"},
        {
            "path": [0], "on": "OPTION_STRIKE", "frame": "2m", "type": "rvol",
            "result": "NOT_EVALUATED", "reason": null, "values": {"bars": 20},
        },
    ]);
    assert_eq!(detail["signal"], signal);
    let gates = detail["gates"].as_array().unwrap();
    assert_eq!(gates.len(), 2);
    assert_eq!(gates[0]["verdict"], "PASS");
    assert_eq!(gates[0]["values"], json!({"spread": "0.05"}));
    assert_eq!(gates[1]["verdict"], "SKIP");
    let condition = &gates[1]["conditions"][0];
    assert_eq!(condition["result"], "SKIP");
    let reason = "STALE: the newest bar was too old, or the feed had stopped";
    assert_eq!(condition["reason"], reason);
    // The last stage stands before the one that came earlier: there is no such time.
    let took: Vec<_> = detail["trace"].as_array().unwrap().iter().collect();
    let took: Vec<_> = took
        .iter()
        .map(|it| (&it["stage"], &it["took_us"]))
        .collect();
    let expected = [
        (&json!("rules"), &Value::Null),
        (&json!("proposed"), &json!(7)),
        (&json!("sized"), &Value::Null),
    ];
    assert_eq!(took, expected);
}

fn body(condition: &Value) -> Value {
    json!({
        "kind": "SCANNER", "name": "Calls", "catalogue_version": 1, "instrument": "SPX",
        "direction": "CALL", "cooldown_seconds": 60, "price_min": "2.50", "price_max": "5.00",
        "delta_min": null, "delta_max": null, "condition": condition,
    })
}

fn scanner_row(body: &Value) -> stored::ScannerRow {
    stored::ScannerRow {
        id: "spx_call".parse().unwrap(),
        name: "SPX calls".to_owned(),
        state: DefinitionState::Active,
        body: body.to_string(),
        is_heard: true,
        last_signal: None,
        signals_since: 3,
    }
}

fn condition_of(look_at: &str, time_frame: &str) -> Value {
    json!({"type": "rvol", "look_at": look_at, "time_frame": time_frame})
}

#[test]
fn t_api_054_a_scanner_says_what_it_looks_at_and_how_long_it_cools() {
    let inner = json!({"group": "ANY", "members": [condition_of("OPTION_STRIKE", "2m")]});
    let tree = json!({"group": "ALL", "members": [condition_of("SPX", "15m"), inner]});
    let mut row = scanner_row(&body(&tree));
    let of_row = written(&scanner(&row, &labels(), &Fake(None)).unwrap());
    let expected = json!({
        "id": "spx_call", "name": "SPX calls", "state": "ACTIVE", "per_strike": true,
        "instrument": "SPX", "direction": "CALL",
        "sentence": "calls on SPX · 2 conditions · looks at option strikes",
        "trigger": "Relative volume and Relative volume",
        "time_frame": "2m", "price_min": "2.50", "price_max": "5.00", "last_signal": null,
        "cooling_until": null, "signals_today": 3,
    });
    assert_eq!(of_row, expected);

    // The cooldown is over at its last moment.
    let minute = 60_000_000_000;
    for (last, cools) in [(NOW - minute, false), (NOW - minute + 1, true)] {
        row.last_signal = Some(TsNs(last));
        let of_row = scanner(&row, &labels(), &Fake(None)).unwrap();
        assert_eq!(of_row.last_signal, Some(format!("s{last}")));
        let until = cools.then(|| format!("s{}", last + minute));
        assert_eq!(of_row.cooling_until, until);
    }
    row.is_heard = false;
    let of_row = scanner(&row, &labels(), &Fake(None)).unwrap();
    assert_eq!(of_row.signals_today, None);
}

#[test]
fn a_scanner_of_the_instrument_has_no_premium_and_one_that_nobody_can_read_is_left_out() {
    let tree = json!({"group": "ALL", "members": [condition_of("SPX", "15m")]});
    let of_row = scanner(&scanner_row(&body(&tree)), &labels(), &Fake(None)).unwrap();
    assert!(!of_row.per_strike && of_row.price_min.is_none() && of_row.price_max.is_none());
    assert_eq!(written(&of_row.time_frame), "15m");
    let broken = scanner_row(&json!({"kind": "SCANNER"}));
    assert!(scanner(&broken, &labels(), &Fake(None)).is_none());
}

/// The word that the tables are asked for is the one that the contract has.
#[test]
fn the_words_of_the_outcomes_are_those_of_the_contract() {
    use DecisionOutcome::{Approved, NoTrade, Suppressed};
    for outcome in [Approved, NoTrade, Suppressed] {
        assert_eq!(written(&outcome), outcome.word());
    }
}

/// REQ-UI-034: AND, OR and NOT stay what they are.
#[test]
fn t_api_054_the_trigger_is_the_tree_in_the_words_of_the_catalogue() {
    let of = |tree: Value| {
        let row = scanner_row(&body(&tree));
        scanner(&row, &labels(), &Fake(None)).unwrap().trigger
    };
    let known = || condition_of("SPX", "5m");
    let unknown = || json!({"type": "tomorrow", "look_at": "SPX", "time_frame": "5m"});
    let group = |kind: &str, members: Vec<Value>| json!({"group": kind, "members": members});
    assert_eq!(of(group("ALL", vec![known()])), "Relative volume");
    let either = || group("ANY", vec![known(), unknown()]);
    assert_eq!(of(either()), "Relative volume or tomorrow");
    let both = group("ALL", vec![either(), group("NOT", vec![unknown()])]);
    assert_eq!(of(both), "(Relative volume or tomorrow) and not tomorrow");
    let neither = group("NOT", vec![either()]);
    assert_eq!(of(neither), "not (Relative volume or tomorrow)");
    let neither = group("NOT", vec![known(), unknown()]);
    assert_eq!(of(neither), "not (Relative volume or tomorrow)");
}

#[test]
fn t_api_055_the_readings_of_the_strike_are_shown_and_a_missing_one_is_null() {
    let mut row = row();
    row.strike = Some(StrikeState {
        ema_8: Some("4.100001".parse().unwrap()),
        ema_21: Some("4.05".parse().unwrap()),
        ema_50: None,
        sma_18: Some("3.9".parse().unwrap()),
        moxy_bullish: Some(true),
        moxy_up: Some(false),
        moxy_above_zero: None,
        candles: Some(Candles { green: 2, of: 3 }),
        bars: Some(195),
    });
    let readings = written(&listed(&row).unwrap())["readings"].take();
    let expected = json!({
        "ema_8": "4.100001", "ema_21": "4.05", "ema_50": null, "sma_18": "3.90",
        "moxy_bullish": true, "moxy_up": false, "moxy_above_zero": null,
        "heikin_ashi": {"green": 2, "of": 3}, "bars": 195,
    });
    assert_eq!(readings, expected);
}

#[test]
fn t_api_056_the_market_of_the_decision_is_shown_with_the_greeks_at_the_entry() {
    let reading = |text: &str| Some(text.parse().unwrap());
    let px = |micros| Some(Px::from_micros(micros));
    fn timed<T>(value: T) -> Option<Timed<T>> {
        let epoch = FeedEpoch(0);
        let (source_ts, recv_ts, seq) = (None, TsNs(1), None);
        Some(Timed {
            value,
            source_ts,
            recv_ts,
            epoch,
            seq,
        })
    }
    let side = |micros| {
        timed(QuoteSide {
            price: Px::from_micros(micros),
            size: None,
        })
    };
    let mut log = logged(row());
    assert_eq!(
        written(&log.decision(&Fake(None)).unwrap().unwrap())["market"],
        Value::Null
    );
    log.market = Some(EntryMarket {
        at: TsNs(129),
        underlying: px(5_901_230_000),
        atm_strike: px(5_900_000_000),
        quote: Quote {
            bid: side(4_000_000),
            ask: side(4_100_000),
        },
        greeks: timed(Greeks {
            delta: reading("0.42"),
            gamma: reading("0.011"),
            theta: reading("-1.5"),
            vega: None,
            iv: reading("0.18"),
        }),
        vix: px(16_200_000),
        figures: OptionFigures {
            atm_iv: reading("0.17"),
            iv_rank: reading("35"),
            expected_move: reading("38.2"),
            put_call: reading("1.1"),
            net_gex: reading("-2000000"),
            max_pain: px(5_895_000_000),
        },
    });
    let shown =
        |log: &Logged| written(&log.decision(&Fake(None)).unwrap().unwrap())["market"].take();
    let expected = json!({
        "at": "ms129", "underlying": "5901.23", "atm_strike": "5900.00",
        "bid": "4.00", "ask": "4.10",
        "greeks": {"delta": "0.42", "gamma": "0.011", "theta": "-1.50", "vega": null, "iv": "0.18"},
        "vix": "16.20", "atm_iv": "0.17", "iv_rank": "35.00", "expected_move": "38.20",
        "put_call": "1.10", "net_gex": "-2000000.00", "max_pain": "5895.00",
    });
    assert_eq!(shown(&log), expected);
    let market = log.market.as_mut().unwrap();
    (market.greeks, market.quote) = (None, Quote::default());
    let without = shown(&log);
    assert_eq!(without["greeks"], Value::Null);
    assert_eq!(
        (&without["bid"], &without["ask"]),
        (&Value::Null, &Value::Null)
    );
}
