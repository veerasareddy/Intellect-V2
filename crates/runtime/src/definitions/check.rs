//! Reads what a version of a scanner or a strategy says, and refuses it with everything that is
//! wrong. The check of a draft, an apply, a resume and the test of the templates ask here, so what
//! one of them accepts runs as it was read.

#[cfg(test)]
pub(super) mod tests;

use super::registry::Registry;
use crate::config_authority::EffectiveConfig;
use api::types::studio::{
    ConditionGroup, ConditionNode, ConditionValue, DefinitionBody, GatePreset, RuleGate,
    ScannerBody, StrategyBody, StrategyDirection,
};
use api::types::text::{OptionSide, Text};
use intellect_core::config::{ConfigError, MANIFEST, SettingValue, VixBucket};
use intellect_core::contract::Right;
use intellect_core::definition::ScannerId;
use intellect_core::enums::DefinitionState::Archived;
use intellect_core::event::{DefinitionId, DefinitionTarget, SavedDefinition};
use intellect_core::num::{Pct, Px};
use intellect_core::reason::{Evidence, EvidenceValue, Reason, ReasonCode};
use intellect_core::rule::LookAt;
use intellect_core::scope::{InstrumentId, UnderlyingId};
use intellect_core::signal_types::{ConfigReceipt, Resolved, ScannerRef, StrategyRef};
use market::registry::{InstrumentKind, clock_time};
use std::collections::BTreeMap;
use std::fmt;
use std::num::NonZeroU32;
use std::sync::Arc;
use trading::signal::confirm::ConfirmRules;
use trading::signal::decision::Strategy;
use trading::signal::eval::{
    self, Catalogue, Conditions, GateRules, Given, Group, Limits, Member, Preset, Presets,
};
use trading::signal::scan::{OnlyIfRules, Scanner, StrikeFilter, TradeWindows};
use trading::signal::select::{EntryRules, ExitRules, StrikeRules, Targets};

const NOT_GIVEN: &str = "It has no value yet. Give it one";
/// The bounds of 18 for the risk of one trade of a strategy, in percent of the risk capital. The
/// upper one is the shipped value of `risk.per_trade_risk_pct`. The lower of the two limits counts.
const PER_TRADE_RISK: [Pct; 2] = [Pct::from_micros(100_000), Pct::from_micros(1_000_000)];

/// Of a draft. They count when it is checked, and never for what was applied before (12 §9.10).
pub fn limits_of(config: &EffectiveConfig) -> Limits {
    let settings = config.settings();
    Limits {
        group_depth: settings.studio_max_group_depth,
        conditions: settings.studio_max_conditions_per_scanner,
    }
}

/// Of what is to run again.
pub const NO_LIMITS: Limits = Limits {
    group_depth: u32::MAX,
    conditions: u32::MAX,
};

/// What this build brings along to judge a definition.
pub struct Rules {
    pub catalogue: Catalogue,
    pub presets: Presets,
    pub instruments: Arc<market::registry::Registry>,
}

/// What a definition is checked against.
pub struct Check<'a> {
    pub rules: &'a Rules,
    pub definitions: &'a Registry,
    pub config: &'a EffectiveConfig,
    /// `None`: the conditions are taken as they are. That is so for what runs, where one that this
    /// build does not know gives no result (12 §6, §9.1).
    pub limits: Option<Limits>,
}

/// A version that was read, ready to be judged.
#[derive(Debug)]
pub enum Ready {
    Scanner(Scanner),
    /// Once for each instrument that its scanners look at.
    Strategy(Vec<Strategy>),
}

/// The refusal of a definition for one of its fields.
pub fn not_valid(definition: &str, field: &str, problem: &dyn fmt::Display) -> Reason {
    all_not_valid(definition, vec![problem_with(field, problem)])
}

/// The refusal of a definition for everything that is wrong with it.
pub fn all_not_valid(definition: &str, problems: Vec<Evidence>) -> Reason {
    let evidence = [
        ("target", EvidenceValue::Text(definition.to_owned())),
        ("problems", EvidenceValue::Items(problems)),
    ];
    Reason::new(ReasonCode::ConfigValidationFailed, evidence)
}

/// `field` is its place in the body, where the page shows the problem (19 §4).
pub fn problem_with(field: &str, problem: &dyn fmt::Display) -> Evidence {
    let problem = [
        ("field", field.to_owned()),
        ("problem", problem.to_string()),
    ];
    let problem = problem.map(|(name, value)| (name.to_owned(), EvidenceValue::Text(value)));
    problem.into()
}

/// The refusal of what needs definitions that are archived.
pub fn archived<'a>(them: impl IntoIterator<Item = &'a super::Definition>) -> Reason {
    let them = them.into_iter().map(|one| {
        let one = [("id", one.id.to_string()), ("name", one.name.clone())];
        let one = one.map(|(name, value)| (name.to_owned(), EvidenceValue::Text(value)));
        one.into()
    });
    let evidence = [("archived", EvidenceValue::Items(them.collect()))];
    Reason::new(ReasonCode::DefinitionArchived, evidence)
}

fn out_of_scope(instrument: &str) -> Reason {
    let evidence = [("kind", "instrument"), ("value", instrument)];
    let evidence = evidence.map(|(name, value)| (name, EvidenceValue::Text(value.to_owned())));
    Reason::new(ReasonCode::OutOfScope, evidence)
}

/// What the version says. A build that cannot read it refuses it whole, and only the log says in
/// which words the reader failed.
pub fn body_of(saved: &SavedDefinition) -> Result<DefinitionBody, Reason> {
    let SavedDefinition { id, version, .. } = saved;
    let problem = match (id, serde_json::from_str(&saved.body)) {
        (DefinitionId::Scanner(_), Ok(body @ DefinitionBody::Scanner(_)))
        | (DefinitionId::Strategy(_), Ok(body @ DefinitionBody::Strategy(_))) => return Ok(body),
        (_, Ok(_)) => "It is a scanner in one place and a strategy in the other",
        (_, Err(error)) => {
            tracing::warn!("version {} of {id} cannot be read: {error}", version.get());
            "This version was written by another version of the app"
        }
    };
    Err(not_valid(&id.to_string(), "body", &problem))
}

/// The first condition that this version evaluates and that has no rule in this build, or the first
/// group without a condition. It is a SKIP at every bar (12 §6, §9.1). What else a draft is refused
/// for is not asked here, because what runs with it has a result.
pub fn without_result(saved: &SavedDefinition, catalogue: &Catalogue) -> Option<Reason> {
    let body = body_of(saved).ok()?;
    let trees = match &body {
        DefinitionBody::Scanner(scanner) => vec![("condition", scanner.condition.as_ref())],
        DefinitionBody::Strategy(strategy) => {
            let only_if = strategy.only_if.as_ref();
            let [call, put] = [
                only_if.and_then(|it| it.call.as_ref()),
                only_if.and_then(|it| it.put.as_ref()),
            ];
            let tree = |gate: Option<_>| {
                let on = gate.filter(|gate: &&RuleGate| gate.preset != GatePreset::Off);
                on.and_then(|gate| gate.condition.as_ref())
            };
            vec![
                ("only_if.call.condition", tree(call)),
                ("only_if.put.condition", tree(put)),
                ("confirm.condition", tree(strategy.confirm.as_ref())),
            ]
        }
    };
    trees.into_iter().find_map(|(name, tree)| {
        let refused = catalogue.check(&group(tree?).ok()?, NO_LIMITS).err()?;
        Some(refused.reason(&saved.id.to_string(), name))
    })
}

impl Check<'_> {
    pub fn read(&self, saved: &SavedDefinition) -> Result<Ready, Reason> {
        let id = saved.id.to_string();
        let mut fields = Fields {
            id: &id,
            rules: self.rules,
            limits: self.limits,
            values: BTreeMap::new(),
            problems: Vec::new(),
            alone: None,
        };
        let version = saved.version;
        let ready = match (saved.id.clone(), body_of(saved)?) {
            (DefinitionId::Scanner(id), DefinitionBody::Scanner(body)) => {
                let scanner = fields.scanner(ScannerRef { id, version }, &body);
                scanner.map(Ready::Scanner)
            }
            (DefinitionId::Strategy(id), DefinitionBody::Strategy(body)) => {
                let strategy = self.strategy(&mut fields, StrategyRef { id, version }, &body);
                strategy.map(Ready::Strategy)
            }
            // `body_of` gives no other.
            _ => None,
        };
        fields.all_good(ready)
    }

    /// Every field is asked before the first one that is missing ends it.
    fn strategy(
        &self,
        fields: &mut Fields<'_>,
        strategy: StrategyRef,
        body: &StrategyBody,
    ) -> Option<Vec<Strategy>> {
        let (scanners, instruments) = self.scanners(fields, body);
        let direction = fields.given(
            "lane.{lane}.direction",
            body.direction.as_ref(),
            named_direction,
        );
        let direction = direction.map(|direction| match direction {
            StrategyDirection::Call => Some(Right::Call),
            StrategyDirection::Put => Some(Right::Put),
            StrategyDirection::Both => None,
        });
        let windows = fields.windows(body);
        // Which of the two is needed follows from the direction.
        let only_if = direction.map(|direction| {
            [Right::Call, Right::Put].map(|right| {
                let own = fields.only_if(right, direction, body);
                fields.took(own)
            })
        });
        let confirm = fields.confirm_rules(body);
        let strike = fields.strike_rules(body);
        let entry = fields.entry_rules(body);
        let shield = body.shield.as_ref().map(|word| &word.0);
        let shield = fields.given("lane.{lane}.shield", shield, in_words);
        let targets = fields.targets(body, &instruments);
        let cooldown_minutes = fields.whole("lane.{lane}.cooldown_minutes", body.cooldown_minutes);
        let max_concurrent = fields.whole("lane.{lane}.max_concurrent", body.max_concurrent);
        let plan = body.wealth_plan.as_ref().map(|word| &word.0);
        let wealth_plan = fields.given("lane.{lane}.wealth_plan", plan, in_words);
        let risk_pct = body.per_trade_risk_pct.as_ref().map(|own| own.0);
        fields.risk_of_a_trade(risk_pct);
        let holds = fields.held_to_settlement(body.hold_to_cash_settlement, &instruments);

        let resolved = fields.values.iter().map(|(id, value)| {
            let (value, source) = (value.clone(), id.clone());
            (id.clone(), Resolved { value, source })
        });
        let receipt = ConfigReceipt {
            config: self.config.version(),
            resolved: resolved.collect(),
            waiting: self.config.waiting().to_vec(),
            adjustments: Vec::new(),
        };
        let [call, put] = only_if?;
        let only_if = OnlyIfRules {
            call: call?,
            put: put?,
        };
        let (direction, windows, cooldown_minutes) = (direction?, windows?, cooldown_minutes?);
        let (strike, entry, confirm, shield) = (strike?, entry?, confirm?, shield?);
        let (wealth_plan, max_concurrent) = (wealth_plan?, max_concurrent?);
        let on = |(instrument, targets)| Strategy {
            strategy: strategy.clone(),
            instrument,
            scanners: scanners.clone(),
            direction,
            windows: windows.clone(),
            cooldown_minutes,
            only_if: only_if.clone(),
            strike,
            entry,
            confirm: confirm.clone(),
            exit: ExitRules { shield, targets },
            wealth_plan,
            risk_pct,
            max_concurrent,
            holds_to_settlement: holds,
            receipt: receipt.clone(),
        };
        Some(targets?.into_iter().map(on).collect())
    }

    /// The scanners that a strategy names, each ACTIVE or PAUSED, and the instruments that they
    /// signal, each once.
    fn scanners(
        &self,
        fields: &mut Fields<'_>,
        body: &StrategyBody,
    ) -> (Vec<ScannerId>, Vec<UnderlyingId>) {
        let (mut scanners, mut instruments) = (Vec::new(), Vec::new());
        let own = body.instrument.as_deref().map(underlying).transpose();
        let own = fields.took(own).flatten();
        let named = body.scanner_ids.iter().map(|id| self.definitions.get(id));
        let named = named.flatten().map(|one| &**one);
        let mut gone = named.filter(|one| one.state == Archived).peekable();
        if gone.peek().is_some() {
            fields.took::<()>(Err(archived(gone)));
        }
        for (place, id) in body.scanner_ids.iter().enumerate() {
            let refused = |problem| fields.refused(&format!("scanner_ids[{place}]"), &problem);
            let scanner = self.scanner(id, own).map_err(refused);
            if let Some((scanner, instrument)) = fields.took(scanner) {
                scanners.push(scanner);
                if !instruments.contains(&instrument) {
                    instruments.push(instrument);
                }
            }
        }
        (scanners, instruments)
    }

    /// A scanner that a strategy names, with its instrument. `own` is that of the strategy, when it
    /// has one.
    fn scanner(
        &self,
        id: &str,
        own: Option<UnderlyingId>,
    ) -> Result<(ScannerId, UnderlyingId), String> {
        let known = self.definitions.get(id);
        let known = known.and_then(|one| match &one.id {
            DefinitionId::Scanner(id) => Some((id, one)),
            DefinitionId::Strategy(_) => None,
        });
        let Some((id, known)) = known else {
            return Err(format!("There is no scanner {id}. Choose another one"));
        };
        let name = &known.name;
        let Some(applied) = known.in_force() else {
            return Err(format!("The scanner {name} is a draft. Apply it first"));
        };
        let instrument = match body_of(applied) {
            Ok(DefinitionBody::Scanner(body)) => body.instrument.and_then(|it| it.parse().ok()),
            _ => None,
        };
        match (instrument, own) {
            (None, _) => Err(format!(
                "The scanner {name} was written by another version of the app"
            )),
            (Some(instrument), Some(own)) if instrument != own => Err(format!(
                "The strategy trades {own}, and the scanner {name} looks for trades on another \
                 instrument. Choose another scanner, or change the instrument"
            )),
            (Some(instrument), _) => Ok((id.clone(), instrument)),
        }
    }
}

/// The fields of one definition. It keeps the values of those of a strategy for its receipts, and
/// goes on after one that is wrong, so that the owner learns of all of them at once (05 §5).
struct Fields<'a> {
    id: &'a str,
    rules: &'a Rules,
    /// `None`: the conditions are taken as they are.
    limits: Option<Limits>,
    values: BTreeMap<String, SettingValue>,
    problems: Vec<Evidence>,
    /// The first refusal with a code of its own. It says more than a line of a list could, so it is
    /// the answer without the others.
    alone: Option<Reason>,
}

/// The setting of the manifest whose bounds hold for this one. 18 lets the upper end of a range go
/// as far as the lower one.
fn bounds_of(setting: &str) -> &str {
    match setting {
        "oss.{scanner}.price_max" => "oss.{scanner}.price_min",
        "oss.{scanner}.delta_max" => "oss.{scanner}.delta_min",
        other => other,
    }
}

/// Where the value of a setting stands in the body of a definition.
fn place_of(setting: &str) -> &str {
    setting.split_once("}.").map_or(setting, |(_, field)| field)
}

/// Says why a number is not inside the bounds of its setting, with percent as the page shows it.
fn inside(setting: &str, value: &SettingValue) -> Result<(), String> {
    let mut entries = MANIFEST.iter().filter(|entry| entry.id == setting);
    let field = entries.find_map(|entry| entry.of_all_definitions());
    let field = field.ok_or("This version of the app has no such setting")?;
    field.check(value).map_err(|error| match error {
        ConfigError::OutOfBounds {
            value: SettingValue::Pct(value),
            min: SettingValue::Pct(min),
            max: Some(SettingValue::Pct(max)),
        } => {
            let [value, min, max] = [value, min, max].map(in_percent);
            format!("{value} % is outside the bounds {min} % to {max} %")
        }
        error => error.to_string(),
    })
}

/// 0.125 is 12.5.
fn in_percent(share: Pct) -> String {
    let percent = Pct::from_micros(share.micros().saturating_mul(100)).to_string();
    percent
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

fn in_words<T: fmt::Display>(value: T) -> SettingValue {
    SettingValue::Text(value.to_string())
}

fn named_direction(direction: StrategyDirection) -> SettingValue {
    in_words(match direction {
        StrategyDirection::Call => "CALL",
        StrategyDirection::Put => "PUT",
        StrategyDirection::Both => "BOTH",
    })
}

fn underlying(text: &str) -> Result<UnderlyingId, Reason> {
    text.parse().map_err(|_| out_of_scope(text))
}

impl Fields<'_> {
    fn refused(&self, field: &str, problem: &dyn fmt::Display) -> Reason {
        not_valid(self.id, field, problem)
    }

    /// What was read, or `None` with its refusal kept.
    fn took<T>(&mut self, read: Result<T, Reason>) -> Option<T> {
        let refused = match read {
            Ok(read) => return Some(read),
            Err(refused) => refused,
        };
        match refused.evidence.get("problems") {
            Some(EvidenceValue::Items(problems)) => self.problems.extend_from_slice(problems),
            _ => drop(self.alone.get_or_insert(refused)),
        }
        None
    }

    /// The same for what can be refused more than once.
    fn took_all<T, E>(
        &mut self,
        read: Result<T, Vec<E>>,
        reason: impl Fn(E, &str) -> Reason,
    ) -> Option<T> {
        let refused = match read {
            Ok(read) => return Some(read),
            Err(refused) => refused,
        };
        for one in refused {
            self.took::<()>(Err(reason(one, self.id)));
        }
        None
    }

    /// What was read, when nothing at all was refused.
    fn all_good<T>(self, read: Option<T>) -> Result<T, Reason> {
        match (self.alone, read) {
            (Some(alone), _) => Err(alone),
            (None, Some(read)) if self.problems.is_empty() => Ok(read),
            _ => Err(all_not_valid(self.id, self.problems)),
        }
    }

    fn keep(&mut self, setting: &str, value: SettingValue) {
        let id = setting.replace("{lane}", self.id);
        self.values.insert(id, value);
    }

    /// A value that has to be there.
    fn given<T: Clone>(
        &mut self,
        setting: &str,
        value: Option<&T>,
        typed: fn(T) -> SettingValue,
    ) -> Option<T> {
        let given = value.cloned();
        let given = given.ok_or_else(|| self.refused(place_of(setting), &NOT_GIVEN));
        let given = self.took(given)?;
        self.keep(setting, typed(given.clone()));
        Some(given)
    }

    /// A number that has to be there, inside the bounds of its setting.
    fn number<T: Copy>(
        &mut self,
        setting: &str,
        value: Option<T>,
        typed: fn(T) -> SettingValue,
    ) -> Option<T> {
        let given = self.given(setting, value.as_ref(), typed)?;
        let good = inside(bounds_of(setting), &typed(given));
        let good = good.map_err(|problem| self.refused(place_of(setting), &problem));
        self.took(good.map(|()| given))
    }

    fn whole(&mut self, setting: &str, value: Option<i64>) -> Option<u32> {
        let number = self.number(setting, value, SettingValue::Int)?;
        u32::try_from(number).ok()
    }

    fn flag(&mut self, setting: &str, value: Option<bool>) -> Option<bool> {
        self.given(setting, value.as_ref(), SettingValue::Flag)
    }

    fn percent(&mut self, setting: &str, value: Option<&Text<Pct>>) -> Option<Pct> {
        self.number(setting, value.map(|text| text.0), SettingValue::Pct)
    }

    fn price(&mut self, setting: &str, value: Option<&Text<Px>>) -> Option<Px> {
        self.number(setting, value.map(|text| text.0), SettingValue::Px)
    }

    fn scanner(&mut self, scanner: ScannerRef, body: &ScannerBody) -> Option<Scanner> {
        let not_given = |field: &str| not_valid(self.id, field, &NOT_GIVEN);
        let instrument = body.instrument.as_deref();
        let instrument = instrument.ok_or_else(|| not_given("instrument"));
        let direction = body.direction.ok_or_else(|| not_given("direction"));
        let tree = body.condition.as_ref();
        let tree = tree.ok_or_else(|| not_given("condition"));

        let instrument = self.took(instrument.and_then(underlying));
        let direction = self.took(direction).map(|direction| match direction {
            OptionSide::Call => Right::Call,
            OptionSide::Put => Right::Put,
        });
        let setting = "scanner.{scanner}.cooldown_seconds";
        let cooldown = self.whole(setting, body.cooldown_seconds);
        let conditions = tree.and_then(|tree| self.conditions(tree));
        let conditions = self.took(conditions);
        let strikes = self.strikes(body);

        let about = (instrument?, direction?);
        let cooldown = cooldown.and_then(NonZeroU32::new)?;
        let scanner = Scanner::new(scanner, about, cooldown, conditions?, strikes?);
        self.took(scanner.map_err(|error| error.reason(self.id)))
    }

    /// `Some(None)`: there is no filter, and none of its ends is given.
    fn strikes(&mut self, body: &ScannerBody) -> Option<Option<StrikeFilter>> {
        let price = [body.price_min.as_ref(), body.price_max.as_ref()];
        let delta = [body.delta_min.as_ref(), body.delta_max.as_ref()];
        if price == [None; 2] && delta == [None; 2] {
            return Some(None);
        }
        let [min, max] = price;
        let price = [
            self.price("oss.{scanner}.price_min", min),
            self.price("oss.{scanner}.price_max", max),
        ];
        let [min, max] = delta;
        let delta = [
            self.percent("oss.{scanner}.delta_min", min),
            self.percent("oss.{scanner}.delta_max", max),
        ];
        let ([Some(cheapest), Some(dearest)], [Some(least), Some(most)]) = (price, delta) else {
            return None;
        };
        let filter = StrikeFilter::new([cheapest, dearest], [least, most]);
        let filter = self.took_all(filter, |error, id| error.reason(id));
        filter.map(Some)
    }

    fn windows(&mut self, body: &StrategyBody) -> Option<TradeWindows> {
        let zone = body.time_zone.as_deref();
        let windows = TradeWindows::read(&body.trade_windows, zone, clock_time);
        let texts = SettingValue::List(body.trade_windows.clone());
        self.keep("lane.{lane}.trade_windows", texts);
        let zone = body.time_zone.clone();
        let zone = zone.map_or(SettingValue::Unset, SettingValue::Text);
        self.keep("lane.{lane}.time_zone", zone);
        self.took_all(windows, |error, id| error.reason(id))
    }

    fn confirm_rules(&mut self, body: &StrategyBody) -> Option<ConfirmRules> {
        let vog = &body.vog;
        let gate = self.confirm(body.confirm.as_ref());
        let gate = self.took(gate);
        let bypass = self.flag("lane.{lane}.vog.bypass", vog.bypass);
        let min_bars = self.whole("lane.{lane}.vog.min_bars", vog.min_bars);
        let setting = "lane.{lane}.vog.max_last_bar_age_min";
        let max_last_bar_age_min = self.whole(setting, vog.max_last_bar_age_min);
        let fresh_bars = self.whole("lane.{lane}.vog.fresh_bars", vog.fresh_bars);
        let setting = "lane.{lane}.vog.no_go_cooldown_s";
        let no_go_cooldown_s = self.whole(setting, vog.no_go_cooldown_s);
        Some(ConfirmRules {
            gate: gate?,
            bypass: bypass?,
            min_bars: min_bars?,
            max_last_bar_age_min: max_last_bar_age_min?,
            fresh_bars: fresh_bars?,
            no_go_cooldown_s: no_go_cooldown_s?,
        })
    }

    fn strike_rules(&mut self, body: &StrategyBody) -> Option<StrikeRules> {
        let from_signal = self.flag("lane.{lane}.strike_from_signal", body.strike_from_signal);
        let target_delta = self.percent("lane.{lane}.target_delta", body.target_delta.as_ref());
        Some(StrikeRules {
            from_signal: from_signal?,
            target_delta: target_delta?,
        })
    }

    fn entry_rules(&mut self, body: &StrategyBody) -> Option<EntryRules> {
        let basis = body.entry_price_basis.as_ref().map(|word| &word.0);
        let basis = self.given("lane.{lane}.entry_price_basis", basis, in_words);
        let discount = body.entry_discount_pct.as_ref();
        let discount = self.percent("lane.{lane}.entry_discount_pct", discount);
        let timeout_s = self.whole("lane.{lane}.order_timeout_s", body.order_timeout_s);
        Some(EntryRules {
            basis: basis?,
            discount: discount?,
            timeout_s: timeout_s?,
        })
    }

    fn conditions(&self, tree: &ConditionGroup) -> Result<Conditions, Reason> {
        let tree = group(tree)?;
        let catalogue = &self.rules.catalogue;
        if let Some(limits) = self.limits {
            let good = catalogue.check(&tree, limits);
            good.map_err(|refused| refused.reason(self.id, "condition"))?;
        }
        Ok(catalogue.compile(&tree))
    }

    fn only_if(
        &self,
        right: Right,
        direction: Option<Right>,
        body: &StrategyBody,
    ) -> Result<GateRules, Reason> {
        let gates = body.only_if.as_ref();
        let (name, own) = match right {
            Right::Call => ("only_if.call", gates.and_then(|gates| gates.call.as_ref())),
            Right::Put => ("only_if.put", gates.and_then(|gates| gates.put.as_ref())),
        };
        let own = match (direction.is_none_or(|own| own == right), own) {
            (true, None) => return Err(self.refused(name, &NOT_GIVEN)),
            (false, None) => eval::RuleGate {
                preset: Preset::Off,
                condition: None,
            },
            (false, Some(own)) if own.preset != GatePreset::Off => {
                let problem = "The strategy does not trade this side, so the check would have no \
                               effect. Turn it OFF";
                return Err(self.refused(name, &problem));
            }
            (_, Some(own)) => gate(own)?,
        };
        let Rules {
            catalogue, presets, ..
        } = self.rules;
        let check = |limits| presets.check_only_if(right, &own, catalogue, limits);
        let good = self.limits.map_or(Ok(()), check);
        let rules = good.and_then(|()| GateRules::compile(catalogue, &own));
        rules.map_err(|error| error.reason(self.id, name))
    }

    fn confirm(&self, own: Option<&RuleGate>) -> Result<GateRules, Reason> {
        let name = "confirm";
        let own = gate(own.ok_or_else(|| self.refused(name, &NOT_GIVEN))?)?;
        let Rules {
            catalogue, presets, ..
        } = self.rules;
        let check = |limits| presets.check_confirm(&own, catalogue, limits);
        let good = self.limits.map_or(Ok(()), check);
        let rules = good.and_then(|()| GateRules::compile(catalogue, &own));
        rules.map_err(|error| error.reason(self.id, name))
    }

    /// The targets on each of the instruments. None of these has a default of its own yet
    /// (`instrument.{instrument}.default_target_pct`), so that place is empty.
    fn targets(
        &mut self,
        body: &StrategyBody,
        instruments: &[UnderlyingId],
    ) -> Option<Vec<(UnderlyingId, Targets)>> {
        let before = self.problems.len();
        let lane = body.target_pct.as_ref();
        let lane = lane.and_then(|value| self.target("target_pct", value));
        let mut by_instrument = Vec::new();
        for (instrument, value) in &body.target_pct_by_instrument {
            let field = format!("target_pct_by_instrument.{instrument}");
            let instrument = self.took(underlying(instrument));
            by_instrument.push((instrument, self.target(&field, value)));
        }
        let mut by_vix = [None; 4];
        for (bucket, value) in &body.target_pct_by_vix {
            let field = format!("target_pct_by_vix.{bucket}");
            let unknown = |_| self.refused(&field, &"There is no such range of the VIX");
            let bucket = bucket.parse::<VixBucket>().map_err(unknown);
            let bucket = self.took(bucket);
            let value = self.target(&field, value);
            if let Some(place) = bucket.and_then(|bucket| by_vix.get_mut(bucket as usize)) {
                *place = value;
            }
        }
        // One that is wrong is not missing beside that.
        if self.problems.len() > before {
            return None;
        }
        let on = |instrument: &UnderlyingId| {
            let mut own = by_instrument.iter();
            let own = own.find(|(on, _)| *on == Some(*instrument));
            let own = own.and_then(|(_, value)| *value);
            let targets = Targets::new(by_vix, own, lane, None);
            let targets = targets.map_err(|error| error.reason(self.id))?;
            Ok((*instrument, targets))
        };
        let targets = instruments.iter().map(on).collect();
        self.took(targets)
    }

    fn target(&mut self, field: &str, value: &Text<Pct>) -> Option<Pct> {
        let good = inside("lane.{lane}.target_pct", &SettingValue::Pct(value.0));
        let good = good.map_err(|problem| self.refused(field, &problem));
        self.took(good.map(|()| value.0))
    }

    /// Nothing given is a choice too: the strategy has no limit of its own then.
    fn risk_of_a_trade(&mut self, own: Option<Pct>) {
        let setting = "lane.{lane}.per_trade_risk_pct";
        let [min, max] = PER_TRADE_RISK;
        if own.is_some_and(|own| !(min.micros()..=max.micros()).contains(&own.micros())) {
            let problem = format!("It has to be between {min} and {max} percent, or empty");
            self.took::<()>(Err(self.refused(place_of(setting), &problem)));
        }
        self.keep(setting, own.map_or(SettingValue::Unset, SettingValue::Pct));
    }

    fn held_to_settlement(&mut self, holds: Option<bool>, instruments: &[UnderlyingId]) -> bool {
        let setting = "lane.{lane}.hold_to_cash_settlement";
        let holds = self.flag(setting, holds) == Some(true);
        let in_shares = |it: &&UnderlyingId| {
            let kind = self.rules.instruments.instrument((**it).into()).kind;
            kind != InstrumentKind::Index
        };
        if let Some(it) = instruments.iter().find(in_shares).filter(|_| holds) {
            let problem = format!(
                "Options on {it} are settled in shares and not in cash, so they cannot be held \
                 until then. Turn this off"
            );
            self.took::<()>(Err(self.refused(place_of(setting), &problem)));
        }
        holds
    }
}

fn gate(own: &RuleGate) -> Result<eval::RuleGate, Reason> {
    Ok(eval::RuleGate {
        preset: match own.preset {
            GatePreset::Off => Preset::Off,
            GatePreset::Standard => Preset::Standard,
            GatePreset::Strict => Preset::Strict,
            GatePreset::Custom => Preset::Custom,
        },
        condition: own.condition.as_ref().map(group).transpose()?,
    })
}

/// The conditions as the evaluator takes them.
fn group(tree: &ConditionGroup) -> Result<Group, Reason> {
    let members = tree.members.iter().map(|member| match member {
        ConditionNode::Group(inner) => group(inner).map(Member::Group),
        ConditionNode::Condition(own) => {
            let look_at = own.look_at.clone();
            let look_at = LookAt::try_from(look_at).map_err(|_| out_of_scope(&own.look_at))?;
            let params = own.params.iter().map(|(name, value)| {
                let value = match value {
                    ConditionValue::Int(number) => Given::Int(*number),
                    ConditionValue::Text(text) => Given::Text(text.clone()),
                };
                (name.clone(), value)
            });
            Ok(Member::Condition(eval::Condition {
                rule_type: own.rule_type.clone(),
                look_at,
                time_frame: own.time_frame.0,
                params: params.collect(),
            }))
        }
    });
    Ok(Group {
        group: tree.group.0,
        members: members.collect::<Result<_, _>>()?,
    })
}

/// What a body points at, each thing once: the scanners that it names, and every instrument that it
/// trades or reads. What is no id and no instrument is left to the check.
pub fn targets_of(body: &DefinitionBody) -> Vec<DefinitionTarget> {
    let mut read = Vec::new();
    let (scanners, instrument) = match body {
        DefinitionBody::Scanner(scanner) => {
            looks_at(scanner.condition.as_ref(), &mut read);
            (&[][..], &scanner.instrument)
        }
        DefinitionBody::Strategy(strategy) => {
            let only_if = strategy.only_if.as_ref();
            let call = only_if.and_then(|gates| gates.call.as_ref());
            let put = only_if.and_then(|gates| gates.put.as_ref());
            for own in [call, put, strategy.confirm.as_ref()].into_iter().flatten() {
                looks_at(own.condition.as_ref(), &mut read);
            }
            (&*strategy.scanner_ids, &strategy.instrument)
        }
    };
    let scanners = scanners.iter().filter_map(|id| id.parse().ok());
    let scanners = scanners.map(DefinitionTarget::Scanner);
    let instruments = instrument.iter().map(String::as_str).chain(read);
    let instruments = instruments.filter_map(|text| text.parse::<InstrumentId>().ok());
    let mut targets = Vec::new();
    for target in scanners.chain(instruments.map(DefinitionTarget::Instrument)) {
        if !targets.contains(&target) {
            targets.push(target);
        }
    }
    targets
}

fn looks_at<'a>(tree: Option<&'a ConditionGroup>, read: &mut Vec<&'a str>) {
    for member in tree.iter().flat_map(|tree| &tree.members) {
        match member {
            ConditionNode::Group(inner) => looks_at(Some(inner), read),
            ConditionNode::Condition(own) => read.push(&own.look_at),
        }
    }
}
