//! Where a new definition starts: a template that ships with the app, or a blank one with the shipped
//! values of its settings (12 §1, §9.11). No figure of a risk is chosen in a template: each is the
//! shipped value of 18.

use api::types::studio::{
    Condition, ConditionGroup, ConditionNode, ConditionValue, DefinitionBody, DefinitionKind,
    GatePreset, OnlyIf, RuleGate, ScannerBody, StrategyBody, StrategyDirection, VogRules,
};
use api::types::text::{Text, Word};
use intellect_core::config;
use intellect_core::enums::{Shield, WealthPlan};
use intellect_core::signal_types::EntryBasis;
use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;
use trading::signal::eval::{Given, Group, Member, Presets};

/// By the id of each. The scanners stand before the strategies that listen to them.
const SHIPPED: &[(&str, &str)] = &[
    (
        "spx_oss_call_2m",
        include_str!("../../../../content/templates/spx_oss_call_2m.json"),
    ),
    (
        "spx_oss_put_2m",
        include_str!("../../../../content/templates/spx_oss_put_2m.json"),
    ),
    (
        "spy_move_call_5m",
        include_str!("../../../../content/templates/spy_move_call_5m.json"),
    ),
    (
        "spy_move_put_5m",
        include_str!("../../../../content/templates/spy_move_put_5m.json"),
    ),
    (
        "spx_oss_2m",
        include_str!("../../../../content/templates/spx_oss_2m.json"),
    ),
];

pub struct Template {
    pub id: &'static str,
    /// In that of a strategy the scanners are named by their templates.
    pub body: DefinitionBody,
}

/// A template that is no definition. The engine does not start with such a file.
#[derive(Debug)]
pub struct TemplateError {
    id: &'static str,
    error: serde_json::Error,
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "content/templates/{}.json: {}", self.id, self.error)
    }
}

impl std::error::Error for TemplateError {}

/// Those that ship inside the app.
pub fn shipped() -> Result<Vec<Template>, TemplateError> {
    let templates = SHIPPED.iter().map(|&(id, text)| {
        let body = serde_json::from_str(text).map_err(|error| TemplateError { id, error })?;
        Ok(Template { id, body })
    });
    templates.collect()
}

impl Template {
    pub fn kind(&self) -> DefinitionKind {
        match self.body {
            DefinitionBody::Scanner(_) => DefinitionKind::Scanner,
            DefinitionBody::Strategy(_) => DefinitionKind::Strategy,
        }
    }

    pub fn name(&self) -> &str {
        match &self.body {
            DefinitionBody::Scanner(scanner) => &scanner.name,
            DefinitionBody::Strategy(strategy) => &strategy.name,
        }
    }

    /// The templates of the scanners that a strategy needs first.
    pub fn listens_to(&self) -> &[String] {
        match &self.body {
            DefinitionBody::Scanner(_) => &[],
            DefinitionBody::Strategy(strategy) => &strategy.scanner_ids,
        }
    }
}

/// What 18 names no value for is left empty, and the check of the draft asks for it. So is whether
/// a strategy takes the strike of the signal: its shipped value depends on the scanners.
pub fn blank(kind: DefinitionKind, name: String, presets: &Presets) -> DefinitionBody {
    // The engine writes the version of its catalogue into every body that it stores.
    let catalogue_version = 0;
    match kind {
        DefinitionKind::Scanner => DefinitionBody::Scanner(ScannerBody {
            name,
            catalogue_version,
            instrument: None,
            direction: None,
            cooldown_seconds: Some(seconds(config::SCANNER_COOLDOWN_SECONDS)),
            price_min: None,
            price_max: None,
            delta_min: None,
            delta_max: None,
            condition: None,
        }),
        DefinitionKind::Strategy => {
            let off = || {
                Some(RuleGate {
                    preset: GatePreset::Off,
                    condition: None,
                })
            };
            DefinitionBody::Strategy(Box::new(StrategyBody {
                name,
                catalogue_version,
                scanner_ids: Vec::new(),
                direction: Some(StrategyDirection::Both),
                instrument: None,
                target_delta: Some(Text(config::LANE_TARGET_DELTA)),
                strike_from_signal: None,
                shield: Some(Word(Shield::Day)),
                target_pct: Some(Text(config::LANE_TARGET_PCT)),
                target_pct_by_instrument: BTreeMap::new(),
                target_pct_by_vix: BTreeMap::new(),
                wealth_plan: Some(Word(WealthPlan::Wm235k)),
                per_trade_risk_pct: None,
                time_zone: Some("America/New_York".to_owned()),
                trade_windows: vec!["09:35-15:30".to_owned()],
                cooldown_minutes: Some(minutes(config::LANE_COOLDOWN_MINUTES)),
                max_concurrent: Some(config::LANE_MAX_CONCURRENT.into()),
                only_if: Some(OnlyIf {
                    call: off(),
                    put: off(),
                }),
                confirm: Some(RuleGate {
                    preset: GatePreset::Standard,
                    condition: Some(as_sent(&presets.confirm.standard)),
                }),
                vog: VogRules {
                    bypass: Some(config::LANE_VOG_BYPASS),
                    min_bars: Some(config::LANE_VOG_MIN_BARS.into()),
                    max_last_bar_age_min: Some(minutes(config::LANE_VOG_MAX_LAST_BAR_AGE_MIN)),
                    fresh_bars: Some(config::LANE_VOG_FRESH_BARS.into()),
                    no_go_cooldown_s: Some(seconds(config::LANE_VOG_NO_GO_COOLDOWN_S)),
                },
                entry_price_basis: Some(Word(EntryBasis::Bid)),
                entry_discount_pct: Some(Text(config::LANE_ENTRY_DISCOUNT_PCT)),
                order_timeout_s: Some(seconds(config::LANE_ORDER_TIMEOUT_S)),
                hold_to_cash_settlement: Some(false),
            }))
        }
    }
}

const fn seconds(time: Duration) -> i64 {
    time.as_secs().cast_signed()
}

const fn minutes(time: Duration) -> i64 {
    seconds(time) / 60
}

/// The conditions of a preset as the page takes them.
pub(super) fn as_sent(tree: &Group) -> ConditionGroup {
    let members = tree.members.iter().map(|member| match member {
        Member::Group(inner) => ConditionNode::Group(as_sent(inner)),
        Member::Condition(own) => {
            let params = own.params.iter().map(|(name, given)| {
                let value = match given {
                    Given::Int(number) => ConditionValue::Int(*number),
                    Given::Text(text) | Given::Other(text) => ConditionValue::Text(text.clone()),
                };
                (name.clone(), value)
            });
            ConditionNode::Condition(Condition {
                rule_type: own.rule_type.clone(),
                look_at: own.look_at.into(),
                time_frame: Word(own.time_frame),
                params: params.collect(),
            })
        }
    });
    ConditionGroup {
        group: Word(tree.group),
        members: members.collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::fs;
    use trading::signal::eval::Catalogue;

    /// The folder and the list name the same templates, and no other file ships as one.
    #[test]
    fn every_file_of_the_folder_ships_and_is_read() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/templates");
        let files = fs::read_dir(folder).unwrap();
        let mut files: Vec<_> = files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect();
        files.sort();
        let mut names: Vec<_> = SHIPPED.iter().map(|(id, _)| format!("{id}.json")).collect();
        names.sort();
        assert_eq!(files, names);
        assert_eq!(shipped().unwrap().len(), 5);
    }

    /// Value by value. The sentence is the row of 12 §1, and what it does not name is from 18.
    #[test]
    fn every_scanner_that_ships_is_the_one_of_its_row() {
        let spec = include_str!("../../../../docs/spec/trading/12-rules-and-signals.md");
        let cross = json!({
            "type": "ema_cross", "look_at": "OPTION_STRIKE", "time_frame": "2m",
            "fast": 8, "slow": 21, "direction": "above",
        });
        let moved = |direction: &str| {
            json!({
                "type": "price_move", "look_at": "SPY", "time_frame": "5m",
                "direction": direction, "points": "5", "bars": 1,
            })
        };
        let strikes = ["2.50", "5.00", "0.10", "0.70"].map(Some);
        for (id, row, [instrument, direction], filter, condition) in [
            (
                "spx_oss_call_2m",
                "Calls on SPX. The option strike · 2m · EMA 8 crosses above EMA 21. Premium band \
                 2.50–5.00",
                ["SPX", "CALL"],
                strikes,
                cross.clone(),
            ),
            (
                "spx_oss_put_2m",
                "Puts on SPX. The same condition: a put scanner reads the put's own price, so \
                 \"above\" is unchanged (§10)",
                ["SPX", "PUT"],
                strikes,
                cross,
            ),
            (
                "spy_move_call_5m",
                "Calls on SPY. SPY · 5m · Price has moved up by at least 5 points within the last \
                 1 bar",
                ["SPY", "CALL"],
                [None; 4],
                moved("up"),
            ),
            (
                "spy_move_put_5m",
                "Puts on SPY. SPY · 5m · Price has moved down by at least 5 points within the last \
                 1 bar",
                ["SPY", "PUT"],
                [None; 4],
                moved("down"),
            ),
        ] {
            let row = format!("| `{id}` | Scanner. {row} |\n");
            assert!(spec.contains(&row), "{row}");
            let (_, own) = SHIPPED.iter().find(|(own, _)| *own == id).unwrap();
            let own: Value = serde_json::from_str(own).unwrap();
            let [price_min, price_max, delta_min, delta_max] = filter;
            let expected = json!({
                "kind": "SCANNER", "name": own["name"], "catalogue_version": 1,
                "instrument": instrument, "direction": direction, "cooldown_seconds": 60,
                "price_min": price_min, "price_max": price_max,
                "delta_min": delta_min, "delta_max": delta_max,
                "condition": {"group": "ALL", "members": [condition]},
            });
            assert_eq!(own, expected);
        }
    }

    /// The sentence of 12 §1, the column STANDARD of 12 §6 and the defaults of 18.
    #[test]
    fn the_strategy_that_ships_is_the_one_of_its_row() {
        let spec = include_str!("../../../../docs/spec/trading/12-rules-and-signals.md");
        let row = "| `spx_oss_2m` | Strategy. Listens to the two SPX strike scanners, trades calls \
                   and puts, Only if off (§3), Confirm at STANDARD (§6), Day Shield |\n";
        assert!(spec.contains(row));
        let (_, own) = SHIPPED.last().unwrap();
        let own: Value = serde_json::from_str(own).unwrap();
        let on_the_strike = |rule_type: &str, params: Value| {
            let mut own = json!({
                "type": rule_type, "look_at": "OPTION_STRIKE", "time_frame": "2m",
            });
            own.as_object_mut()
                .unwrap()
                .extend(params.as_object().unwrap().clone());
            own
        };
        let relation = |fast, slow| json!({"fast": fast, "slow": slow, "relation": "above"});
        let candles = json!({"n": 2, "m": 2, "colour": "green"});
        let off = json!({"preset": "OFF", "condition": null});
        let expected = json!({
            "kind": "STRATEGY", "name": own["name"], "catalogue_version": 1,
            "scanner_ids": ["spx_oss_call_2m", "spx_oss_put_2m"],
            "direction": "BOTH", "instrument": "SPX",
            "target_delta": "0.30", "strike_from_signal": true, "shield": "DAY",
            "target_pct": "0.25", "target_pct_by_instrument": {}, "target_pct_by_vix": {},
            "wealth_plan": "WM235K", "per_trade_risk_pct": null,
            "time_zone": "America/New_York", "trade_windows": ["09:35-15:30"],
            "cooldown_minutes": 15, "max_concurrent": 1,
            "only_if": {"call": off, "put": off},
            "confirm": {"preset": "STANDARD", "condition": {"group": "ALL", "members": [
                on_the_strike("moxy_momentum", json!({"state": "bullish"})),
                on_the_strike("moxy_accel", json!({"state": "up"})),
                on_the_strike("ema_relation", relation(8, 21)),
                on_the_strike("ema_relation", relation(21, 50)),
                on_the_strike("ha_candles", candles),
            ]}},
            "vog": {
                "bypass": false, "min_bars": 200, "max_last_bar_age_min": 10, "fresh_bars": 8,
                "no_go_cooldown_s": 300,
            },
            "entry_price_basis": "BID", "entry_discount_pct": "0.00", "order_timeout_s": 300,
            "hold_to_cash_settlement": false,
        });
        assert_eq!(own, expected);
    }

    /// Each value is that of 18: the constants are made from it, and what is no number stands here
    /// as its table has it.
    #[test]
    fn a_blank_definition_has_the_shipped_values_and_guesses_nothing() {
        let presets = Presets::shipped(&Catalogue::shipped().unwrap()).unwrap();
        let shown = |kind| {
            let body = blank(kind, "Mine".to_owned(), &presets);
            serde_json::to_value(body).unwrap()
        };
        let mut expected = serde_json::json!({
            "kind": "SCANNER", "name": "Mine", "catalogue_version": 0,
            "instrument": null, "direction": null, "cooldown_seconds": 60,
            "price_min": null, "price_max": null, "delta_min": null, "delta_max": null,
            "condition": null,
        });
        assert_eq!(shown(DefinitionKind::Scanner), expected);
        // The template of the strategy has these values too. It names its scanners, what they look
        // at and their instrument.
        let (_, own) = SHIPPED.last().unwrap();
        expected = serde_json::from_str(own).unwrap();
        for (field, value) in [
            ("name", serde_json::json!("Mine")),
            ("catalogue_version", serde_json::json!(0)),
            ("scanner_ids", serde_json::json!([])),
            ("instrument", serde_json::Value::Null),
            ("strike_from_signal", serde_json::Value::Null),
        ] {
            expected[field] = value;
        }
        assert_eq!(shown(DefinitionKind::Strategy), expected);
    }
}
