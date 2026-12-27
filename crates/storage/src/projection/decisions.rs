//! The table `decisions`: one row for each signal that a strategy heard and for each order of the
//! owner (10 §3, 12 §5).

use super::{hex, json};
use intellect_core::enums::{TradeOrigin, VogOutcome};
use intellect_core::id::canonical_text;
use intellect_core::reason::Reason;
use intellect_core::signal_types::{
    Adjustment, ConfigReceipt, Decision, GateRecord, Judged, Outcome, Resolved, Signal, SignalOn,
};
use intellect_core::time::TsNs;
use rusqlite::{Transaction, params};
use serde::Serialize;
use std::collections::BTreeMap;

/// The keys of the column `gates_json`, which the pages read. The table has no other place for what
/// stands here beside the gates.
///
/// The keys are permanent, like those of the types of `core` below them: with another one the
/// tables of a journal that is there already would come out otherwise.
#[derive(Serialize)]
struct GatesJson<'a> {
    /// What the scanner gave: its bar, its conditions and the strikes that it left out. `null` for
    /// an order of the owner.
    signal: Option<&'a Signal>,
    /// In the order in which they were judged. The last one ended a Decision without a trade.
    gates: &'a [GateRecord],
    /// `null`: that gate was off or not reached.
    vog: Option<VogOutcome>,
    /// Why no trade follows, with its evidence. `null` when one does.
    reason: Option<&'a Reason>,
    /// `null`: no trade follows.
    receipt: Option<ReceiptJson<'a>>,
}

/// What the configuration said (REQ-CFG-009).
#[derive(Serialize)]
struct ReceiptJson<'a> {
    config_version: u64,
    config_hash: String,
    resolved: &'a BTreeMap<String, Resolved>,
    waiting: &'a [String],
    adjustments: &'a [Adjustment],
}

impl<'a> From<&'a ConfigReceipt> for ReceiptJson<'a> {
    fn from(receipt: &'a ConfigReceipt) -> Self {
        Self {
            config_version: receipt.config.number,
            config_hash: hex(&receipt.config.hash),
            resolved: &receipt.resolved,
            waiting: &receipt.waiting,
            adjustments: &receipt.adjustments,
        }
    }
}

pub(super) fn record(tx: &Transaction, ts_ns: TsNs, decision: &Decision) -> rusqlite::Result<()> {
    // Every field is named, so that this does not compile when a Decision gets one more.
    let Decision {
        decision_id,
        plan_epoch,
        book,
        judged,
        gates,
        vog,
        receipt,
        outcome,
        trace,
        strike,
    } = decision;
    let (source, strategy, signal, contract) = match judged {
        Judged::Signal {
            strategy,
            signal,
            contract,
            // A trade that follows has a row of its own.
            proposal: _,
        } => (
            TradeOrigin::Strategy,
            Some(strategy),
            Some(&**signal),
            contract.as_ref(),
        ),
        Judged::Manual(ticket) => (TradeOrigin::Manual, None, None, Some(&ticket.contract)),
    };
    let instrument = match judged {
        Judged::Signal { signal, .. } => match &signal.on {
            SignalOn::Contract(contract) => contract.underlying(),
            SignalOn::Instrument { underlying, .. } => *underlying,
        },
        Judged::Manual(ticket) => ticket.contract.underlying(),
    };
    let (outcome, reason) = match outcome {
        Outcome::Approved => ("APPROVED", None),
        Outcome::NoTrade(reason) => ("NO_TRADE", Some(reason)),
        Outcome::Suppressed(reason) => ("SUPPRESSED", Some(reason)),
    };
    let scanner = signal.map(|signal| &signal.scanner);
    let gates = GatesJson {
        signal,
        gates,
        vog: *vog,
        reason,
        receipt: receipt.as_ref().map(ReceiptJson::from),
    };
    let values = params![
        canonical_text(decision_id.as_bytes()),
        ts_ns.0,
        source.to_string(),
        strategy.map(|strategy| strategy.id.to_string()),
        strategy.map(|strategy| strategy.version.get()),
        scanner.map(|scanner| scanner.id.to_string()),
        scanner.map(|scanner| scanner.version.get()),
        plan_epoch,
        instrument.to_string(),
        contract.map(ToString::to_string),
        outcome,
        reason.map(|reason| reason.code.to_string()),
        json(&gates)?,
        json(trace)?,
        book.to_string(),
        strike.as_ref().map(json).transpose()?,
    ];
    let sql = "INSERT INTO decisions \
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)";
    tx.execute(sql, values)?;
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::projection::testing::{Db, id};
    use intellect_core::config::SettingValue;
    use intellect_core::contract::Right;
    use intellect_core::definition::DefinitionVersion;
    use intellect_core::enums::Book;
    use intellect_core::event::Event;
    use intellect_core::id::{ConfigVersion, DecisionId};
    use intellect_core::market_types::{HistoryState, OptionFigures, Quote, Unqualified};
    use intellect_core::num::{CurrencyCode, Money, Pct, Px, Reading};
    use intellect_core::reason::{Evidence, EvidenceValue, ReasonCode};
    use intellect_core::rule::{LookAt, TimeFrame};
    use intellect_core::scope::{InstrumentId, UnderlyingId};
    use intellect_core::signal_types::{
        Candles, EntryMarket, Gate, GroupKind, Node, NodeResult, OrderPrice, ScannerRef,
        SkipReason, SkippedStrike, Stage, Stamp, StrategyRef, StrikeFault, StrikeState, Ticket,
        Verdict,
    };
    use intellect_core::time::MonoNs;
    use rusqlite::Connection;
    use serde_json::{Value, json};
    use std::num::NonZeroU32;

    fn decision_id(number: u64) -> DecisionId {
        DecisionId::from_bytes(id(number)).unwrap()
    }

    fn signal(on: SignalOn) -> Signal {
        let condition = Node::Condition {
            look_at: LookAt::OptionStrike,
            time_frame: TimeFrame::Min2,
            rule_type: "rvol".to_owned(),
            values: [("bars".to_owned(), EvidenceValue::Integer(20))].into(),
        };
        let result = |path: &[u16], node, verdict| NodeResult {
            path: path.to_vec(),
            node,
            verdict,
        };
        Signal {
            scanner: ScannerRef {
                id: "spx_oss_call_2m".parse().unwrap(),
                version: DefinitionVersion::FIRST,
            },
            on,
            price: Some(Px::from_micros(4_050_000)),
            time_frame: TimeFrame::Min2,
            bar_ts: TsNs(1_000),
            bar_close: TsNs(121_000),
            bar_count: 1_950,
            conditions: vec![
                result(&[], Node::Group(GroupKind::Any), Some(Verdict::Pass)),
                result(&[0], condition, None),
            ],
            skipped: vec![SkippedStrike {
                contract: "SPXW:SPX:20261112:5905:C".parse().unwrap(),
                fault: StrikeFault::GreeksStale,
            }],
        }
    }

    fn strategy() -> StrategyRef {
        StrategyRef {
            id: "spx_oss_2m".parse().unwrap(),
            version: DefinitionVersion::new(3).unwrap(),
        }
    }

    fn gate(gate: Gate, verdict: Verdict) -> GateRecord {
        GateRecord {
            gate,
            verdict,
            values: [(
                "spread".to_owned(),
                EvidenceValue::Price(Px::from_micros(50_000)),
            )]
            .into(),
            conditions: vec![],
        }
    }

    fn receipt() -> ConfigReceipt {
        let value = SettingValue::Money(Money::from_micros(5_000_000_000, CurrencyCode::Usd));
        let source = "account equity".to_owned();
        ConfigReceipt {
            config: ConfigVersion::of(43, b"abc"),
            resolved: [("risk_capital".to_owned(), Resolved { value, source })].into(),
            waiting: vec!["instrument.SPX.strike_window".to_owned()],
            adjustments: vec![Adjustment {
                field: "target_pct".to_owned(),
                configured: SettingValue::Pct(Pct::from_micros(250_000)),
                applied: SettingValue::Pct(Pct::from_micros(200_000)),
                reason_code: ReasonCode::OutOfScope,
            }],
        }
    }

    /// Something stands at every place that a row or its JSON can hold.
    fn approved() -> Decision {
        let contract = "SPXW:SPX:20261112:5900:C";
        Decision {
            decision_id: decision_id(3),
            plan_epoch: Some(7),
            book: Book::Paper,
            judged: Judged::Signal {
                strategy: strategy(),
                signal: Box::new(signal(SignalOn::Contract(contract.parse().unwrap()))),
                contract: Some(contract.parse().unwrap()),
                proposal: None,
            },
            gates: vec![gate(Gate::QuoteQualified, Verdict::Pass)],
            vog: Some(VogOutcome::Go),
            receipt: Some(receipt()),
            outcome: Outcome::Approved,
            trace: vec![
                Stamp {
                    stage: Stage::FeedRx,
                    at: MonoNs(1),
                    queued_ns: None,
                },
                Stamp {
                    stage: Stage::Rules,
                    at: MonoNs(40),
                    queued_ns: Some(3),
                },
            ],
            strike: Some(StrikeState {
                ema_8: Some(Reading::from_millionths(4_100_001)),
                ema_21: Some(Reading::from_millionths(4_050_000)),
                ema_50: Some(Reading::from_millionths(4_000_000)),
                sma_18: Some(Reading::from_millionths(-1)),
                moxy_bullish: Some(true),
                moxy_up: Some(false),
                moxy_above_zero: None,
                candles: Some(Candles { green: 0, of: 3 }),
                bars: Some(195),
            }),
        }
    }

    /// The scanner named no contract, and the strategy came to none.
    fn without_a_strike() -> Decision {
        let evidence = [("kind", EvidenceValue::Text("strike".to_owned()))];
        let on = SignalOn::Instrument {
            underlying: UnderlyingId::Qqq,
            right: Right::Put,
        };
        Decision {
            decision_id: decision_id(4),
            plan_epoch: Some(8),
            book: Book::Live,
            judged: Judged::Signal {
                strategy: strategy(),
                signal: Box::new(signal(on)),
                contract: None,
                proposal: None,
            },
            gates: vec![gate(Gate::StrikeSelection, Verdict::Fail)],
            vog: None,
            receipt: None,
            outcome: Outcome::NoTrade(Reason::new(ReasonCode::UnknownId, evidence)),
            trace: vec![],
            strike: None,
        }
    }

    fn manual() -> Decision {
        let ticket = Ticket {
            account: "ibkr:paper:DU1234567".parse().unwrap(),
            contract: "QQQ:QQQ:20261112:610:P".parse().unwrap(),
            series_version: NonZeroU32::MIN,
            qty: NonZeroU32::new(10).unwrap(),
            price: OrderPrice::Market,
            target: None,
            wealth_plan: None,
            market: EntryMarket {
                at: TsNs(110),
                underlying: Some(Px::from_micros(610_250_000)),
                atm_strike: None,
                quote: Quote::default(),
                greeks: None,
                vix: None,
                figures: OptionFigures::default(),
            },
        };
        Decision {
            decision_id: decision_id(5),
            plan_epoch: None,
            book: Book::Dry,
            judged: Judged::Manual(Box::new(ticket)),
            gates: vec![],
            vog: None,
            receipt: None,
            outcome: Outcome::Suppressed(Reason::new(ReasonCode::OutOfScope, [])),
            trace: vec![],
            strike: None,
        }
    }

    /// The row without its JSON columns, and whether it says how the strike stood.
    fn columns(db: &Connection) -> Vec<String> {
        let sql = "SELECT concat_ws(' ', decision_id, ts_ns, source, ifnull(strategy_id, 'NULL'), \
                   ifnull(strategy_version, 'NULL'), ifnull(scanner_id, 'NULL'), \
                   ifnull(scanner_version, 'NULL'), ifnull(plan_epoch, 'NULL'), instrument, \
                   ifnull(contract_id, 'NULL'), outcome, ifnull(reason_code, 'NULL'), book, \
                   iif(strike_json IS NULL, 'NULL', 'STRIKE')) FROM decisions ORDER BY 1";
        let mut query = db.prepare(sql).unwrap();
        let rows = query.query_map([], |row| row.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    }

    fn texts(db: &Connection, number: u64) -> [String; 2] {
        let sql = "SELECT gates_json, trace_json FROM decisions WHERE decision_id = ?1";
        let id = canonical_text(&id(number));
        let texts = db.query_row(sql, [id], |row| Ok([row.get(0)?, row.get(1)?]));
        texts.unwrap()
    }

    pub fn examples() -> Vec<Event> {
        let decisions = [approved(), without_a_strike(), manual()];
        decisions.map(Event::DecisionRecorded).into()
    }

    fn all() -> Db {
        let mut db = Db::new();
        for decision in examples() {
            db.apply(decision).unwrap();
        }
        db
    }

    #[test]
    fn t_a_007_a_decision_is_one_row_and_what_it_does_not_have_is_null() {
        let mut db = all();
        let id = "019b76da-a87b-7f5a-875c-00000000000";
        let rows = [
            format!(
                "{id}3 10 STRATEGY spx_oss_2m 3 spx_oss_call_2m 1 7 SPX SPXW:SPX:20261112:5900:C \
                 APPROVED NULL PAPER STRIKE"
            ),
            // Its instrument is known also without a contract.
            format!(
                "{id}4 20 STRATEGY spx_oss_2m 3 spx_oss_call_2m 1 8 QQQ NULL NO_TRADE UNKNOWN_ID \
                 LIVE NULL"
            ),
            format!(
                "{id}5 30 MANUAL NULL NULL NULL NULL NULL QQQ QQQ:QQQ:20261112:610:P SUPPRESSED \
                 OUT_OF_SCOPE DRY NULL"
            ),
        ];
        assert_eq!(columns(&db.db), rows);
        let again = Event::DecisionRecorded(approved());
        let message = db.refused(again, &["decisions"]);
        assert_eq!(message, "UNIQUE constraint failed: decisions.decision_id");
    }

    /// The contract of the row is that of the strategy. The one that the scanner named stands in the
    /// signal alone.
    #[test]
    fn a_strategy_that_took_no_strike_has_none_in_its_row() {
        let mut db = Db::new();
        let mut refused = approved();
        if let Judged::Signal { contract, .. } = &mut refused.judged {
            *contract = None;
        }
        db.apply(Event::DecisionRecorded(refused)).unwrap();
        let sql = "SELECT contract_id, gates_json ->> '$.signal.on.Contract', instrument \
                   FROM decisions";
        let found: [Option<String>; 3] = db
            .db
            .query_row(sql, [], |row| Ok([row.get(0)?, row.get(1)?, row.get(2)?]))
            .unwrap();
        let named = Some("SPXW:SPX:20261112:5900:C".to_owned());
        assert_eq!(found, [None, named, Some("SPX".to_owned())]);
    }

    /// The cases of the JSON columns that hold something. As the bytes below, each is permanent. A
    /// value of a closed list, a setting and a piece of evidence have theirs in `core`.
    #[test]
    fn every_case_in_the_json_of_a_decision_keeps_its_text() {
        let values = Evidence::from([("bars".to_owned(), EvidenceValue::Absent)]);
        let condition = |look_at| Node::Condition {
            look_at,
            time_frame: TimeFrame::Min15,
            rule_type: "rvol".to_owned(),
            values: values.clone(),
        };
        let [strike, vix] =
            [LookAt::OptionStrike, LookAt::Instrument(InstrumentId::Vix)].map(condition);
        let contract = SignalOn::Contract("SPXW:SPX:20261112:5900:C".parse().unwrap());
        let instrument = SignalOn::Instrument {
            underlying: UnderlyingId::Spy,
            right: Right::Call,
        };
        let skip = Verdict::Skip(SkipReason::NoVolume);
        let history = StrikeFault::History(HistoryState::Gapped);
        let quote = StrikeFault::Quote(Unqualified::BidStale);
        for (written, text) in [
            (super::json(&Verdict::Pass), r#""PASS""#),
            (super::json(&Verdict::Fail), r#""FAIL""#),
            (super::json(&skip), r#"{"SKIP":"NO_VOLUME"}"#),
            (
                super::json(&Node::Group(GroupKind::Not)),
                r#"{"Group":"NOT"}"#,
            ),
            (
                super::json(&strike),
                r#"{"Condition":{"look_at":"OPTION_STRIKE","time_frame":"15m","rule_type":"rvol","values":{"bars":null}}}"#,
            ),
            (
                super::json(&vix),
                r#"{"Condition":{"look_at":"VIX","time_frame":"15m","rule_type":"rvol","values":{"bars":null}}}"#,
            ),
            (
                super::json(&contract),
                r#"{"Contract":"SPXW:SPX:20261112:5900:C"}"#,
            ),
            (
                super::json(&instrument),
                r#"{"Instrument":{"underlying":"SPY","right":"C"}}"#,
            ),
            (super::json(&history), r#"{"History":"GAPPED"}"#),
            (super::json(&quote), r#"{"Quote":"SIDE_STALE:bid"}"#),
            (super::json(&StrikeFault::GreeksStale), r#""GreeksStale""#),
        ] {
            assert_eq!(written.unwrap(), text);
        }
    }

    /// The bytes are permanent (T-A-007). A changed line here says that a database which is there
    /// already would differ from its rebuild after the update to this build.
    #[test]
    fn the_json_of_a_decision_has_the_bytes_of_its_first_version() {
        let db = all();
        // The hash is the SHA-256 of `abc`.
        let gates = concat!(
            r#"{"signal":{"scanner":{"id":"spx_oss_call_2m","version":1},"#,
            r#""on":{"Contract":"SPXW:SPX:20261112:5900:C"},"price":4050000,"time_frame":"2m","#,
            r#""bar_ts":1000,"bar_close":121000,"bar_count":1950,"conditions":["#,
            r#"{"path":[],"node":{"Group":"ANY"},"verdict":"PASS"},"#,
            r#"{"path":[0],"node":{"Condition":{"look_at":"OPTION_STRIKE","time_frame":"2m","#,
            r#""rule_type":"rvol","values":{"bars":20}}},"verdict":null}],"#,
            r#""skipped":[{"contract":"SPXW:SPX:20261112:5905:C","fault":"GreeksStale"}]},"#,
            r#""gates":[{"gate":"quote_qualified","verdict":"PASS","values":{"spread":"0.05"},"#,
            r#""conditions":[]}],"vog":"GO","reason":null,"receipt":{"config_version":43,"#,
            r#""config_hash":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad","#,
            r#""resolved":{"risk_capital":{"value":"5000.00","source":"account equity"}},"#,
            r#""waiting":["instrument.SPX.strike_window"],"adjustments":[{"field":"target_pct","#,
            r#""configured":"0.25","applied":"0.20","reason_code":"OUT_OF_SCOPE"}]}}"#,
        );
        let trace = concat!(
            r#"[{"stage":"feed_rx","at":1,"queued_ns":null},"#,
            r#"{"stage":"rules","at":40,"queued_ns":3}]"#,
        );
        assert_eq!(texts(&db.db, 3), [gates, trace]);
        let gates = r#"{"signal":null,"gates":[],"vog":null,"reason":{"code":"OUT_OF_SCOPE","evidence":{}},"receipt":null}"#;
        assert_eq!(texts(&db.db, 5), [gates, "[]"]);
    }

    /// 10 §2, ADR-0050: a value that the snapshot did not hold is `null` there, never 0 or false. A
    /// strike that a gate refused is told of too.
    #[test]
    fn how_the_strike_stood_has_the_bytes_of_its_first_version_and_keeps_what_is_missing() {
        let mut db = all();
        let refused = Decision {
            decision_id: decision_id(6),
            strike: Some(StrikeState::default()),
            ..without_a_strike()
        };
        db.apply(Event::DecisionRecorded(refused)).unwrap();
        let text = |number| -> String {
            let sql = "SELECT strike_json FROM decisions WHERE decision_id = ?1";
            let id = canonical_text(&id(number));
            db.db.query_row(sql, [id], |row| row.get(0)).unwrap()
        };
        let known = concat!(
            r#"{"ema_8":4100001,"ema_21":4050000,"ema_50":4000000,"sma_18":-1,"#,
            r#""moxy_bullish":true,"moxy_up":false,"moxy_above_zero":null,"#,
            r#""candles":{"green":0,"of":3},"bars":195}"#,
        );
        assert_eq!(text(3), known);
        let nothing = concat!(
            r#"{"ema_8":null,"ema_21":null,"ema_50":null,"sma_18":null,"moxy_bullish":null,"#,
            r#""moxy_up":null,"moxy_above_zero":null,"candles":null,"bars":null}"#,
        );
        assert_eq!(text(6), nothing);
    }

    /// What `decisions.list` and `decisions.get` show and the table has no column for (19 §4).
    #[test]
    fn a_page_finds_what_it_shows_under_the_keys_of_the_json() {
        let db = all();
        let read = |number| -> [Value; 2] {
            texts(&db.db, number).map(|text| serde_json::from_str(&text).unwrap())
        };
        let keys =
            |value: &Value| -> Vec<String> { value.as_object().unwrap().keys().cloned().collect() };
        let [strategy, trace] = read(3);
        // `serde_json` reads the keys in the order of the alphabet.
        let all_keys = ["gates", "reason", "receipt", "signal", "vog"];
        assert_eq!(keys(&strategy), all_keys);
        assert_eq!(strategy["vog"], "GO");
        assert_eq!(strategy["signal"]["bar_count"], 1_950);
        assert_eq!(strategy["signal"]["conditions"][0]["verdict"], "PASS");
        assert_eq!(strategy["gates"][0]["gate"], "quote_qualified");
        assert_eq!(strategy["gates"][0]["values"]["spread"], "0.05");
        assert_eq!(strategy["reason"], Value::Null);
        assert_eq!(strategy["receipt"]["config_version"], 43);
        assert_eq!(
            trace[1],
            json!({"stage": "rules", "at": 40, "queued_ns": 3})
        );

        let [refused, trace] = read(4);
        assert_eq!(keys(&refused), all_keys);
        assert_eq!(refused["signal"]["on"]["Instrument"]["underlying"], "QQQ");
        assert_eq!(refused["signal"]["on"]["Instrument"]["right"], "P");
        assert_eq!(refused["reason"]["code"], "UNKNOWN_ID");
        assert_eq!(refused["reason"]["evidence"], json!({"kind": "strike"}));
        assert_eq!([&refused["vog"], &refused["receipt"]], [&Value::Null; 2]);
        assert_eq!(trace, json!([]));

        let [manual, _] = read(5);
        assert_eq!(keys(&manual), all_keys);
        assert_eq!(manual["signal"], Value::Null);
        assert_eq!(manual["gates"], json!([]));
    }
}
