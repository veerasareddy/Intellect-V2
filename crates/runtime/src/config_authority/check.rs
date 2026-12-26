//! What a change of the settings would do (19 §4 "Config check"). A draft, an import and a rollback
//! go through the one [`check`], and the page gets the answer that decides the apply.

#[cfg(test)]
mod tests;

use super::flat::Scope;
use super::latest::{Edit, Latest};
use super::raises::{reauth_for, reauth_for_lane};
use super::stored::waits_for;
use super::{Edits, Problems, Values};
use crate::definitions::{Back, StrategyBack};
use api::ops::config;
use api::types::studio::{CheckedField, CheckedStrategy, ReauthFor, TakesEffect};
use api::types::text::Text;
use intellect_core::config::{Activation, Field, MODE_FIELDS, SettingValue};
use intellect_core::event::WaitsFor;

/// The settings that depend on each other (18): a feed is late before it is lost.
const LATE: &str = "market.feed_stale_s";
const LOST: &str = "market.feed_down_s";

/// The settings of an instrument with the default "per seed" (18).
const FACTS: [&str; 4] = ["multiplier", "strike_step", "tick_grid", "calendar"];

/// Whether it is a fact about an instrument, which is not the owner's to change (19 §4).
pub(super) fn is_fact(id: &str) -> bool {
    let mut parts = id.split('.');
    let is_of_an_instrument = parts.next() == Some("instrument");
    is_of_an_instrument && parts.nth(1).is_some_and(|part| FACTS.contains(&part))
}

/// The values that a change asks for, and what it leaves out because this build does not have it.
#[derive(Clone)]
pub(super) struct Asked {
    pub edits: Edits,
    pub left_out: Vec<String>,
}

impl Asked {
    /// Those of an earlier version or of a bundle. The state of the ModeController never comes back
    /// with them. What the owner has corrected takes the place of a value, and is read like any
    /// draft.
    pub fn of(values: Edits, corrected: Edits, fields: &[Field<'_>]) -> Self {
        let mut asked = Self {
            edits: Edits::new(),
            left_out: Vec::new(),
        };
        for (id, value) in values {
            if MODE_FIELDS.contains(&id.as_str()) {
                continue;
            }
            if is_fact(&id) || fields.iter().any(|field| field.id == id) {
                asked.edits.insert(id, value);
            } else {
                asked.left_out.push(id);
            }
        }
        asked.edits.extend(corrected);
        asked
    }
}

/// The answer to all of them.
pub(super) struct Check {
    /// Each field that would change or is refused, in the order of the ids.
    fields: Vec<Judged>,
    /// Those that were asked for and have the value already.
    unchanged: Problems,
    strategies: Vec<CheckedStrategy>,
    /// Whether the scanners and strategies let the change happen.
    is_open: bool,
}

struct Judged {
    field: String,
    /// It is said to be unset when this build has no such setting.
    old: SettingValue,
    new: config::SettingValue,
    found: Result<Change, String>,
}

struct Change {
    edit: Edit,
    scope: Scope,
    takes_effect: TakesEffect,
    reauth: Option<ReauthFor>,
}

/// Judges every value as it would stand after the whole change, and says which strategies come back
/// with it.
pub(super) fn check(fields: &[Field<'_>], latest: &Latest, asked: &Edits, back: &Back) -> Check {
    let mut after = latest.values.clone();
    let mut unchanged = Problems::new();
    let mut read = Vec::new();
    for (id, new) in asked {
        let found = read_one(fields, id, new);
        if let Ok((_, value)) = &found {
            if latest.values.get(id) == Some(value) {
                let problem = format!("{value} is its value already, so it changes nothing");
                unchanged.push((id.clone(), problem));
                continue;
            }
            after.insert(id.clone(), value.clone());
        }
        read.push((id.clone(), new.clone(), found));
    }
    if let Some(problem) = lost_before_late(fields, &after) {
        match read.iter_mut().find(|(id, ..)| id == LOST) {
            Some((_, _, found @ Ok(_))) => *found = Err(problem),
            // It has a problem of its own.
            Some(_) => {}
            None => {
                let stays = after.get(LOST).map(config::SettingValue::from);
                let stays = stays.unwrap_or(config::SettingValue::Unset);
                read.push((LOST.to_owned(), stays, Err(problem)));
                read.sort_by(|a, b| a.0.cmp(&b.0));
            }
        }
    }
    let judged = read.into_iter().map(|(id, new, found)| {
        let old = latest.values.get(&id).unwrap_or(&SettingValue::Unset);
        let found = found.map(|(field, value)| Change {
            scope: Scope::of(field),
            takes_effect: takes_effect(field, latest, &value),
            reauth: reauth_for(field.entry, [old, &value], [&latest.values, &after]),
            edit: Edit {
                field: id.clone(),
                waits_for: if latest.is_in_force(&id, &value) {
                    WaitsFor::Nothing
                } else {
                    waits_for(field.entry)
                },
                value,
            },
        });
        Judged {
            old: old.clone(),
            field: id,
            new,
            found,
        }
    });
    let strategies = back.strategies.iter();
    Check {
        fields: judged.collect(),
        unchanged,
        strategies: strategies
            .map(|strategy| shown(strategy, [&latest.values, &after]))
            .collect(),
        is_open: back.refused.is_none(),
    }
}

fn shown(strategy: &StrategyBack, values: [&Values; 2]) -> CheckedStrategy {
    let mut changes = strategy.changes.iter();
    CheckedStrategy {
        id: Text(strategy.id.clone()),
        version: strategy.version.get(),
        refused: strategy.stays_out.map(Text),
        reauth: changes.find_map(|(id, [old, new])| reauth_for_lane(id, [old, new], values)),
    }
}

/// The setting with its new value, or what is wrong with it.
fn read_one<'f>(
    fields: &'f [Field<'f>],
    id: &str,
    new: &config::SettingValue,
) -> Result<(&'f Field<'f>, SettingValue), String> {
    if MODE_FIELDS.contains(&id) {
        return Err("a command of its own switches it, and never a saved setting".to_owned());
    }
    if is_fact(id) {
        return Err("it is a fact about the instrument, and no setting".to_owned());
    }
    let field = fields.iter().find(|field| field.id == id);
    let field = field.ok_or("the manifest has no such field")?;
    let value = new.read(field).map_err(|error| error.to_string())?;
    Ok((field, value))
}

/// What is wrong when a feed would count as lost before it counts as late.
fn lost_before_late(fields: &[Field<'_>], after: &Values) -> Option<String> {
    let stands = |id: &str| {
        let entry = fields.iter().find(|field| field.id == id)?.entry;
        let &SettingValue::Int(value) = after.get(id)? else {
            return None;
        };
        let unit = entry.unit.unwrap_or_default();
        Some((value, format!("\"{}\" ({value} {unit})", entry.label)))
    };
    let ((lost, lost_text), (late, late_text)) = stands(LOST).zip(stands(LATE))?;
    (lost < late).then(|| format!("{lost_text} cannot be shorter than {late_text}"))
}

/// Before anybody has looked whether the scope is flat.
fn takes_effect(field: &Field<'_>, latest: &Latest, value: &SettingValue) -> TakesEffect {
    if latest.is_in_force(&field.id, value) {
        return TakesEffect::Now;
    }
    match field.entry.activation {
        Activation::Hot => TakesEffect::Now,
        Activation::NextTrade => TakesEffect::NextTrade,
        Activation::NextFlat => TakesEffect::NextFlat,
        Activation::Restart => TakesEffect::Restart,
    }
}

impl Check {
    /// Whether an apply would make a version of it.
    pub fn is_valid(&self) -> bool {
        let is_good = self.fields.iter().all(|judged| judged.found.is_ok());
        self.is_open && !self.fields.is_empty() && is_good
    }

    /// An apply that makes no version asks for nothing.
    pub fn asks_password(&self) -> bool {
        let asks = |judged: &Judged| {
            let change = judged.found.as_ref();
            change.is_ok_and(|change| change.reauth.is_some())
        };
        let is_asked = self.fields.iter().any(asks)
            || self
                .strategies
                .iter()
                .any(|strategy| strategy.reauth.is_some());
        self.is_valid() && is_asked
    }

    /// The strategies that come back or stay out.
    pub fn take_strategies(&mut self) -> Vec<CheckedStrategy> {
        std::mem::take(&mut self.strategies)
    }

    /// What the version changes, each with the scope that has to be flat for it.
    pub fn edits(self) -> Result<Vec<(Edit, Scope)>, Problems> {
        if self.fields.is_empty() {
            return Err(self.unchanged);
        }
        let (mut edits, mut problems) = (Vec::new(), Problems::new());
        for Judged { field, found, .. } in self.fields {
            match found {
                Ok(change) => edits.push((change.edit, change.scope)),
                Err(problem) => problems.push((field, problem)),
            }
        }
        if problems.is_empty() {
            Ok(edits)
        } else {
            Err(problems)
        }
    }

    /// As the page shows it. It asks `is_flat` only where a value waits for that.
    pub fn shown(self, mut is_flat: impl FnMut(Scope) -> bool) -> Vec<CheckedField> {
        let fields = self.fields.into_iter().map(|judged| {
            let (problem, takes_effect, reauth) = match judged.found {
                Err(problem) => (Some(problem), None, None),
                Ok(change) => {
                    let takes_effect = match change.takes_effect {
                        TakesEffect::NextFlat if is_flat(change.scope) => TakesEffect::Now,
                        other => other,
                    };
                    (None, Some(takes_effect), change.reauth)
                }
            };
            CheckedField {
                field: judged.field,
                old: judged.old,
                new: judged.new,
                problem,
                takes_effect,
                reauth,
            }
        });
        fields.collect()
    }
}
