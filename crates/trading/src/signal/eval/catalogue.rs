//! The condition catalogue: the file of `content/rules`, read once, and the check of a condition
//! against its entry (12 §9.2).

use super::rules::{self, Rule};
use super::{Condition, Given, Why};
use intellect_core::num::Reading;
use intellect_core::rule::{Decimal, ParamType, ParamValue, Primitive, Relation, TimeFrame, shown};
use serde::Deserialize;
use std::error::Error;
use std::fmt;
use std::num::NonZeroU32;

const SHIPPED: &str = include_str!("../../../../../content/rules/catalogue.toml");

/// Every condition that a definition can name, with its bounds and its meaning.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalogue {
    version: NonZeroU32,
    rules: Vec<Primitive>,
}

/// Why a catalogue was refused. The engine does not start with such a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CatalogueError {
    /// The text says at which line.
    NotReadable(String),
    /// Two entries have this type.
    Twice(String),
    /// The engine has no function for this type, or the entry says something else than it does.
    NotEvaluable { rule_type: String, why: Why },
    /// `warmup_bars` is less than what the condition needs with its longest lengths.
    WarmupTooShort { rule_type: String, needed: u32 },
}

impl fmt::Display for CatalogueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("content/rules/catalogue.toml: ")?;
        match self {
            Self::NotReadable(problem) => f.write_str(problem),
            Self::Twice(rule_type) => write!(f, "`{rule_type}` is there twice"),
            Self::NotEvaluable { rule_type, why } => write!(f, "`{rule_type}`: {why}"),
            Self::WarmupTooShort { rule_type, needed } => {
                write!(
                    f,
                    "`{rule_type}` needs {needed} bars at its longest lengths"
                )
            }
        }
    }
}

impl Error for CatalogueError {}

impl Catalogue {
    /// The one that ships inside the app.
    pub fn shipped() -> Result<Self, CatalogueError> {
        Self::read(SHIPPED)
    }

    pub(super) fn read(text: &str) -> Result<Self, CatalogueError> {
        let catalogue: Self =
            toml::from_str(text).map_err(|error| CatalogueError::NotReadable(error.to_string()))?;
        if let Some(rule_type) = twice(catalogue.rules.iter().map(|entry| &entry.rule_type)) {
            return Err(CatalogueError::Twice(rule_type.clone()));
        }
        for entry in &catalogue.rules {
            let rule_type = || entry.rule_type.clone();
            let needed = fits(entry).and_then(|()| longest(entry));
            let needed = needed.map_err(|why| {
                let rule_type = rule_type();
                CatalogueError::NotEvaluable { rule_type, why }
            })?;
            if entry.warmup_bars.get() < needed {
                let rule_type = rule_type();
                return Err(CatalogueError::WarmupTooShort { rule_type, needed });
            }
        }
        Ok(catalogue)
    }

    pub fn version(&self) -> NonZeroU32 {
        self.version
    }

    /// In the order of the file, for the builder and for how long bars are kept (11 §4).
    pub fn rules(&self) -> &[Primitive] {
        &self.rules
    }

    /// The rule of a condition, when the catalogue allows everything that it says.
    pub(super) fn rule(&self, condition: &Condition) -> Result<Rule, Why> {
        let rule_type = &condition.rule_type;
        let entry = self.rules.iter().find(|it| it.rule_type == *rule_type);
        let entry = entry.ok_or_else(|| unsupported(rule_type))?;
        let mut inputs = entry.inputs.iter();
        let input = inputs.find(|input| input.look_at == condition.look_at);
        let input = input.ok_or(Why::LookAt(condition.look_at))?;
        if !input.time_frames.contains(&condition.time_frame) {
            return Err(Why::TimeFrame);
        }
        let names: Vec<_> = entry.params.iter().map(|param| &*param.name).collect();
        let mut given = condition.params.keys();
        if let Some(unknown) = given.find(|name| !names.contains(&&***name)) {
            return Err(not_allowed(unknown, names.join(", "), unknown));
        }
        let mut values = Vec::new();
        for param in &entry.params {
            let given = condition.params.get(&param.name);
            let value = given.and_then(|given| typed(given, &param.value_type));
            let value = value.filter(|value| param.value_type.check(value).is_ok());
            let value = value.ok_or_else(|| {
                let got = given.map_or("nothing".to_owned(), ToString::to_string);
                let mut allowed = allowed(&param.value_type);
                if let (ParamType::Decimal { .. }, Some(Given::Other(_))) =
                    (&param.value_type, given)
                {
                    allowed += ", written as a text";
                }
                not_allowed(&param.name, allowed, &got)
            })?;
            values.push((&*param.name, value));
        }
        let mut rule = build(entry, condition.time_frame, values)?;
        // What the file asks for beyond the longest need holds for every length.
        rule.warmup_bars += entry.warmup_bars.get().saturating_sub(longest(entry)?);
        Ok(rule)
    }
}

type Values<'a> = Vec<(&'a str, ParamValue)>;

fn build(entry: &Primitive, time_frame: TimeFrame, values: Values<'_>) -> Result<Rule, Why> {
    let function = rules::function(&entry.rule_type);
    let function = function.ok_or_else(|| unsupported(&entry.rule_type))?;
    function(&Params {
        entry,
        time_frame,
        values,
    })
}

fn unsupported(rule_type: &str) -> Why {
    Why::Unsupported {
        rule_type: rule_type.to_owned(),
    }
}

fn not_allowed(parameter: &str, allowed: String, got: &str) -> Why {
    Why::Value {
        parameter: parameter.to_owned(),
        allowed,
        got: got.to_owned(),
    }
}

/// The bars that a condition needs with the greatest number of each parameter, on whichever time
/// frame it needs the most.
fn longest(entry: &Primitive) -> Result<u32, Why> {
    let mut needed = 0;
    for time_frame in entry.inputs.iter().flat_map(|input| &input.time_frames) {
        let greatest = values(entry, |value_type| match value_type {
            ParamType::Int { max, .. } => ParamValue::Int(*max),
            other => default_of(other),
        });
        let rule = build(entry, *time_frame, greatest)?;
        needed = needed.max(rule.warmup_bars);
    }
    Ok(needed)
}

fn default_of(value_type: &ParamType) -> ParamValue {
    match value_type {
        ParamType::Int { default, .. } => ParamValue::Int(*default),
        ParamType::Decimal { default, .. } => ParamValue::Decimal(*default),
        ParamType::Choice { default, .. } => ParamValue::Choice(default.clone()),
    }
}

/// Such a value for each parameter of the entry.
fn values(entry: &Primitive, of: fn(&ParamType) -> ParamValue) -> Values<'_> {
    let params = entry.params.iter();
    let values = params.map(|param| (&*param.name, of(&param.value_type)));
    values.collect()
}

/// Refuses an entry that says something else than its function does. The options of a choice are
/// compared where the function reads them.
fn fits(entry: &Primitive) -> Result<(), Why> {
    let refuse = |name: &str, allowed: &str, got: &str| not_allowed(name, allowed.to_owned(), got);
    let looks_at = entry.inputs.iter().map(|input| input.look_at.into());
    let names = entry.params.iter().map(|param| param.name.clone());
    if let Some(name) = twice(names.chain(looks_at)) {
        return Err(refuse(&name, "there once", "there twice"));
    }
    let first = entry.inputs.first().and_then(|it| it.time_frames.first());
    let first = *first.ok_or_else(|| refuse("inputs", "at least one chart", "nothing"))?;
    // Every option once with the defaults of the others, and the defaults alone.
    let mut variants = Vec::new();
    for param in &entry.params {
        let (name, default) = (&*param.name, default_of(&param.value_type));
        if let ParamType::Choice { options, .. } = &param.value_type {
            let empty = options.iter().any(|option| option.text.trim().is_empty());
            let texts = options.iter().map(|option| option.text.trim());
            if empty || twice(texts).is_some() {
                let expected = "a text of its own for each option";
                return Err(refuse(name, expected, &shown(options)));
            }
        }
        if param.value_type.check(&default).is_err() {
            let allowed = allowed(&param.value_type);
            return Err(refuse(name, &allowed, &default.to_string()));
        }
        let mut others = values(entry, default_of);
        others.retain(|(own, _)| *own != name);
        if build(entry, first, others.clone()).is_ok() {
            return Err(refuse(name, "what the condition reads", "never read"));
        }
        if let ParamType::Choice { options, .. } = &param.value_type {
            for option in options {
                let option = (name, ParamValue::Choice(option.key.clone()));
                variants.push([others.clone(), vec![option]].concat());
            }
        }
    }
    variants.push(values(entry, default_of));
    let mut used: Vec<Relation> = Vec::new();
    for variant in variants {
        for relation in build(entry, first, variant)?.relations() {
            if !used.contains(&relation) {
                used.push(relation);
            }
        }
    }
    let offered: Vec<_> = entry.relations.iter().map(|offered| offered.0).collect();
    if used == offered {
        Ok(())
    } else {
        let [used, offered] = [used, offered].map(|relations| format!("{relations:?}"));
        Err(refuse("relations", &used, &offered))
    }
}

/// The first one that was there before.
fn twice<T: PartialEq>(all: impl Iterator<Item = T>) -> Option<T> {
    let mut seen = Vec::new();
    for one in all {
        if seen.contains(&one) {
            return Some(one);
        }
        seen.push(one);
    }
    None
}

/// `None`: it cannot be a value of this type.
fn typed(given: &Given, value_type: &ParamType) -> Option<ParamValue> {
    match (value_type, given) {
        (ParamType::Int { .. }, Given::Int(number)) => Some(ParamValue::Int(*number)),
        (ParamType::Decimal { .. }, Given::Int(_) | Given::Text(_)) => {
            // A definition may write 55 for a decimal (19 §4).
            let decimal = Decimal::try_from(given.to_string()).ok()?;
            Some(ParamValue::Decimal(decimal))
        }
        (ParamType::Choice { .. }, Given::Text(text)) => Some(ParamValue::Choice(text.clone())),
        _ => None,
    }
}

impl fmt::Display for Given {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(number) => number.fmt(f),
            Self::Text(text) | Self::Other(text) => f.write_str(text),
        }
    }
}

fn allowed(value_type: &ParamType) -> String {
    match value_type {
        ParamType::Int { min, max, .. } => format!("{min}–{max}"),
        ParamType::Decimal { min, max, .. } => format!("{min}–{max}"),
        ParamType::Choice { options, .. } => shown(options),
    }
}

/// The parameters of a condition, each a value that its entry allows.
///
/// What is refused here is an entry that does not fit the function of its type.
pub(super) struct Params<'a> {
    entry: &'a Primitive,
    pub(super) time_frame: TimeFrame,
    values: Values<'a>,
}

impl Params<'_> {
    fn get(&self, name: &str) -> Option<&ParamValue> {
        let mut values = self.values.iter();
        values.find(|(own, _)| *own == name).map(|(_, value)| value)
    }

    /// No sum of such numbers can overflow.
    pub(super) fn int(&self, name: &str) -> Result<u32, Why> {
        let number = match self.get(name) {
            Some(ParamValue::Int(number)) => u16::try_from(*number).ok(),
            _ => None,
        };
        let number = number.map(u32::from);
        number.ok_or_else(|| self.not_allowed(name, "a whole number".to_owned()))
    }

    pub(super) fn decimal(&self, name: &str) -> Result<Reading, Why> {
        match self.get(name) {
            Some(ParamValue::Decimal(number)) => Ok((*number).into()),
            _ => Err(self.not_allowed(name, "a decimal".to_owned())),
        }
    }

    /// What the chosen key stands for. The entry has to offer exactly the keys that have a meaning.
    pub(super) fn choice<T: Copy>(&self, name: &str, of: &[(&str, T)]) -> Result<T, Why> {
        let keys: Vec<_> = of.iter().map(|(key, _)| *key).collect();
        let mut params = self.entry.params.iter();
        let own = params.find(|param| param.name == name);
        if let Some(ParamType::Choice { options, .. }) = own.map(|param| &param.value_type) {
            let offered: Vec<_> = options.iter().map(|option| &*option.key).collect();
            if offered != keys {
                return Err(not_allowed(name, keys.join(", "), &offered.join(", ")));
            }
        }
        let chosen = match self.get(name) {
            Some(ParamValue::Choice(chosen)) => of.iter().find(|(key, _)| key == chosen),
            _ => None,
        };
        let chosen = chosen.map(|(_, meaning)| *meaning);
        chosen.ok_or_else(|| self.not_allowed(name, keys.join(", ")))
    }

    pub(super) fn not_allowed(&self, name: &str, allowed: String) -> Why {
        let got = self
            .get(name)
            .map_or("nothing".to_owned(), ToString::to_string);
        not_allowed(name, allowed, &got)
    }
}
