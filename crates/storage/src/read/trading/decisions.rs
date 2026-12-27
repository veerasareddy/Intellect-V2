//! What the pages read of the scanners and of what became of their signals (19 §4).
//!
//! A signal is in the tables only as part of a Decision, so one that no strategy heard is in none of
//! these answers. An id of a Decision begins with the time of its signal, so the order of the ids is
//! that of the time.

use super::super::by_key;
use super::{
    Moment, ReadError, ReasonRow, TradeId, canonical_text, first_id, id, records, ts, word, wrong,
};
use intellect_core::contract::ContractId;
use intellect_core::definition::{DefinitionVersion, ScannerId};
use intellect_core::enums::{Book, DefinitionState, VogOutcome};
use intellect_core::event::{Event, Record};
use intellect_core::id::{DecisionId, IdempotencyKey};
use intellect_core::num::Px;
use intellect_core::rule::{LookAt, TimeFrame};
use intellect_core::scope::InstrumentId;
use intellect_core::signal_types::{
    EntryMarket, Gate, GroupKind, Judged, ScannerRef, SignalOn, Stamp, StrategyRef, StrikeState,
    Verdict,
};
use intellect_core::time::TsNs;
use rusqlite::{Row, params};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Which Decisions a list asks for. `None` asks for all.
#[derive(Clone, Debug, Default)]
pub struct DecisionsAsked {
    /// Those before this one in the list.
    pub before: Option<DecisionId>,
    pub instrument: Option<InstrumentId>,
    /// The word of the table.
    pub outcome: Option<&'static str>,
    /// Leaves out the orders of the owner, which no signal began.
    pub of_signals: bool,
}

#[derive(Clone, Debug)]
pub struct DecisionRow {
    pub decision_id: DecisionId,
    pub at: TsNs,
    pub book: Book,
    pub scanner: Option<ScannerRef>,
    pub strategy: Option<StrategyRef>,
    pub instrument: InstrumentId,
    pub contract: Option<ContractId>,
    /// `None`: no strike was chosen.
    pub strike: Option<StrikeState>,
    pub outcome: String,
    pub judged: JudgedRow,
    pub trace: Vec<Stamp>,
    /// `None` before the first record of a trade that it began.
    pub trade_id: Option<TradeId>,
}

/// What stands in the column `gates_json`. A piece of evidence in it does not say its kind.
#[derive(Clone, Debug, Deserialize)]
pub struct JudgedRow {
    /// `None` for an order of the owner.
    pub signal: Option<SignalRow>,
    pub gates: Vec<GateRow>,
    pub vog: Option<VogOutcome>,
    /// `None` when a trade follows.
    pub reason: Option<ReasonRow>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SignalRow {
    pub on: SignalOn,
    pub price: Option<Px>,
    pub bar_close: TsNs,
    pub bar_count: u32,
    pub conditions: Vec<NodeRow>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GateRow {
    pub gate: Gate,
    pub verdict: Verdict,
    pub values: Map<String, Value>,
    pub conditions: Vec<NodeRow>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct NodeRow {
    pub path: Vec<u16>,
    pub node: Place,
    /// `None`: its group was decided before it.
    pub verdict: Option<Verdict>,
}

/// The names of the cases are those of `Node` in `core`.
#[derive(Clone, Debug, Deserialize)]
pub enum Place {
    Group(GroupKind),
    Condition {
        look_at: LookAt,
        time_frame: TimeFrame,
        rule_type: String,
        values: Map<String, Value>,
    },
}

/// A scanner that was applied and is not archived.
#[derive(Clone, Debug)]
pub struct ScannerRow {
    pub id: ScannerId,
    pub name: String,
    pub state: DefinitionState,
    /// What the version says that was applied last.
    pub body: String,
    /// An ACTIVE strategy listens to it. The signals of one that nobody hears are not recorded.
    pub is_heard: bool,
    /// The close of the bar of its last signal.
    pub last_signal: Option<TsNs>,
    /// A signal that several strategies heard counts once.
    pub signals_since: u32,
}

const DECISIONS: &str = "SELECT decision_id, ts_ns, book, scanner_id, scanner_version, \
     strategy_id, strategy_version, instrument, contract_id, outcome, gates_json, trace_json, \
     strike_json \
     FROM decisions";

impl Moment<'_> {
    /// The newest first.
    pub fn decisions(
        &self,
        asked: &DecisionsAsked,
        limit: usize,
    ) -> Result<Vec<DecisionRow>, ReadError> {
        let sql = format!(
            "{DECISIONS} WHERE (?1 IS NULL OR decision_id < ?1) \
             AND (?2 IS NULL OR instrument = ?2) AND (?3 IS NULL OR outcome = ?3) \
             AND (?4 = 0 OR scanner_id IS NOT NULL) ORDER BY decision_id DESC LIMIT ?5"
        );
        let before = asked.before.as_ref();
        let values = params![
            before.map(|id| canonical_text(id.as_bytes())),
            asked.instrument.map(|instrument| instrument.to_string()),
            asked.outcome,
            asked.of_signals,
            limit,
        ];
        self.with_their_trades(self.all(&sql, values, decision)?)
    }

    pub fn decision(&self, decision_id: &DecisionId) -> Result<Option<DecisionRow>, ReadError> {
        let sql = format!("{DECISIONS} WHERE decision_id = ?1");
        let id = canonical_text(decision_id.as_bytes());
        let found = self.all(&sql, [id], decision)?;
        Ok(self.with_their_trades(found)?.pop())
    }

    /// What the market looked like when it was decided. No table has it, so this reads the record.
    /// `None`: the signal pipeline ended it, or there is no such Decision.
    pub fn market_of(&self, decision_id: &DecisionId) -> Result<Option<EntryMarket>, ReadError> {
        let key = IdempotencyKey::of(decision_id.as_bytes());
        let found = records(&self.0, &by_key(), [key.as_bytes()])?.pop();
        let Some((
            _,
            Record {
                event: Event::DecisionRecorded(decision),
                ..
            },
        )) = found
        else {
            return Ok(None);
        };
        Ok(match decision.judged {
            Judged::Signal { proposal, .. } => proposal.map(|it| it.market),
            Judged::Manual(ticket) => Some(ticket.market),
        })
    }

    /// The first trade of each. A late fill can have opened another one after it (09 §3).
    fn with_their_trades(&self, mut rows: Vec<DecisionRow>) -> Result<Vec<DecisionRow>, ReadError> {
        let ids = rows
            .iter()
            .map(|row| canonical_text(row.decision_id.as_bytes()));
        let ids = serde_json::json!(ids.collect::<Vec<_>>()).to_string();
        let sql = "SELECT decision_id, min(trade_id) FROM trades \
                   WHERE decision_id IN (SELECT value FROM json_each(?1)) GROUP BY decision_id";
        let trades = self.all(sql, [ids], |row| {
            let decision: DecisionId = id(row, 0, DecisionId::from_bytes)?;
            Ok((*decision.as_bytes(), id(row, 1, TradeId::from_bytes)?))
        })?;
        let trades: BTreeMap<_, _> = trades.into_iter().collect();
        for row in &mut rows {
            row.trade_id = trades.get(row.decision_id.as_bytes()).copied();
        }
        Ok(rows)
    }

    /// What a version of a scanner says.
    pub fn scanner_body(&self, scanner: &ScannerRef) -> Result<Option<String>, ReadError> {
        let sql = "SELECT body_json FROM definition_versions WHERE id = ?1 AND version = ?2";
        let values = params![scanner.id.to_string(), scanner.version.get()];
        Ok(self.all(sql, values, |row| row.get(0))?.pop())
    }

    /// By their names. The signals are counted from this time on.
    pub fn scanners(&self, since: TsNs) -> Result<Vec<ScannerRow>, ReadError> {
        let sql = "SELECT d.id, d.name, d.state, v.body_json, \
             EXISTS (SELECT 1 FROM definition_refs AS r JOIN definitions AS s \
             ON s.id = r.referrer_id AND s.applied_version = r.referrer_version \
             WHERE r.target_kind = 'SCANNER' AND r.target_id = d.id AND s.state = 'ACTIVE'), \
             (SELECT gates_json ->> '$.signal.bar_close' FROM decisions \
             WHERE scanner_id = d.id ORDER BY decision_id DESC LIMIT 1), \
             (SELECT count(DISTINCT concat(gates_json ->> '$.signal.bar_close', \
             gates_json ->> '$.signal.on')) FROM decisions \
             WHERE scanner_id = d.id AND decision_id >= ?1) \
             FROM definitions AS d JOIN definition_versions AS v \
             ON v.id = d.id AND v.version = d.applied_version \
             WHERE d.kind = 'SCANNER' AND d.state IN ('ACTIVE', 'PAUSED') ORDER BY d.name, d.id";
        self.all(sql, [first_id(since)], |row| {
            Ok(ScannerRow {
                id: word(row, 0)?,
                name: row.get(1)?,
                state: word(row, 2)?,
                body: row.get(3)?,
                is_heard: row.get(4)?,
                last_signal: ts(row, 5)?,
                signals_since: row.get(6)?,
            })
        })
    }
}

fn decision(row: &Row<'_>) -> rusqlite::Result<DecisionRow> {
    let scanner = super::definition(row, 3)?;
    let strategy = super::definition(row, 5)?;
    let of = |(id, version): (_, DefinitionVersion)| ScannerRef { id, version };
    let strike: Option<String> = row.get(12)?;
    let strike = strike.map(|text| serde_json::from_str(&text)).transpose();
    Ok(DecisionRow {
        decision_id: id(row, 0, DecisionId::from_bytes)?,
        at: TsNs(row.get(1)?),
        book: word(row, 2)?,
        scanner: scanner.map(of),
        strategy: strategy.map(|(id, version)| StrategyRef { id, version }),
        instrument: word(row, 7)?,
        contract: crate::read::word(row, 8)?,
        outcome: row.get(9)?,
        judged: read_json(row, 10)?,
        trace: read_json(row, 11)?,
        strike: strike.map_err(|error| wrong(12, error))?,
        trade_id: None,
    })
}

pub(super) fn read_json<T: DeserializeOwned>(row: &Row<'_>, column: usize) -> rusqlite::Result<T> {
    let text: String = row.get(column)?;
    serde_json::from_str(&text).map_err(|error| wrong(column, error))
}

#[cfg(test)]
mod tests;
