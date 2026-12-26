//! The latest version of the configuration and the fields that wait in it (18 §Activation).

use super::{Values, body};
use api::ops::config::{self, ConfigInForceItem, ConfigWaitingItem};
use intellect_core::config::SettingValue;
use intellect_core::event::{ConfigChange, ConfigFieldsActivated, WaitsFor};
use intellect_core::id::ConfigVersion;
use serde_json::json;
use std::collections::BTreeMap;

/// The tables hold the same: the values are the body of the newest version, and each waiting item
/// is a row of `config_effective` (10 §3a).
pub(super) struct Latest {
    pub number: u64,
    pub values: Values,
    /// The fields whose value here is not in force yet, by their ids. Every other value is in force.
    pub waiting: BTreeMap<String, ConfigWaitingItem>,
}

/// What a version changes in one field.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Edit {
    pub field: String,
    pub value: SettingValue,
    pub waits_for: WaitsFor,
}

impl Latest {
    pub fn first(values: Values) -> Self {
        Self {
            number: 1,
            values,
            waiting: BTreeMap::new(),
        }
    }

    pub fn version(&self) -> ConfigVersion {
        ConfigVersion::of(self.number, body(&self.values).as_bytes())
    }

    /// Every value that is in force.
    pub fn in_force(&self) -> Values {
        let mut values = self.values.clone();
        let waiting = self.waiting.values();
        values.extend(waiting.map(|item| (item.field.clone(), item.in_force.clone())));
        values
    }

    /// Whether the field has this value in force now.
    pub fn is_in_force(&self, field: &str, value: &SettingValue) -> bool {
        let earlier = self.waiting.get(field).map(|item| &item.in_force);
        earlier.or_else(|| self.values.get(field)) == Some(value)
    }

    /// The version after this one, and a line for each edit. A value that waited before never takes
    /// effect when its field is edited, and the line says so.
    pub fn after(&self, edits: Vec<Edit>) -> (Self, Vec<ConfigChange>) {
        let (mut values, mut waiting) = (self.values.clone(), self.waiting.clone());
        let number = self.number + 1;
        let mut lines = Vec::new();
        for edit in edits {
            let Edit {
                field,
                value,
                waits_for,
            } = edit;
            let new = json!(value).to_string();
            let old = values.insert(field.clone(), value.clone());
            let waited = waiting.remove(&field);
            lines.push(ConfigChange {
                field: field.clone(),
                old: old
                    .as_ref()
                    .map_or_else(String::new, |old| json!(old).to_string()),
                new,
                reason: None,
                waits_for,
                old_was_waiting: waited.is_some(),
            });
            let in_force = waited.map(|item| item.in_force).or(old);
            if let Some((waits_for, in_force)) = condition(waits_for).zip(in_force) {
                let item = ConfigWaitingItem {
                    field: field.clone(),
                    in_force,
                    value,
                    version: number,
                    waits_for,
                };
                waiting.insert(field, item);
            }
        }
        let next = Self {
            number,
            values,
            waiting,
        };
        (next, lines)
    }

    /// The record that puts the waiting values in force that `is_due` picks.
    pub fn due(&self, is_due: impl Fn(&ConfigWaitingItem) -> bool) -> ConfigFieldsActivated {
        let due = self.waiting.values().filter(|item| is_due(item));
        let fields = due.map(|item| (item.field.clone(), item.version)).collect();
        ConfigFieldsActivated { fields }
    }

    /// The same version once this record is durable, and what took effect.
    pub fn activated(&self, record: &ConfigFieldsActivated) -> (Self, Vec<ConfigInForceItem>) {
        let mut waiting = self.waiting.clone();
        let fields = record.fields.keys();
        let items = fields.filter_map(|field| waiting.remove(field));
        let items = items.map(|item| ConfigInForceItem {
            field: item.field,
            value: item.value,
            version: item.version,
        });
        let items = items.collect();
        let next = Self {
            number: self.number,
            values: self.values.clone(),
            waiting,
        };
        (next, items)
    }
}

/// `None` when nothing waits.
pub(super) fn condition(waits_for: WaitsFor) -> Option<config::WaitsFor> {
    match waits_for {
        WaitsFor::Nothing => None,
        WaitsFor::NextFlat => Some(config::WaitsFor::NextFlat),
        WaitsFor::Restart => Some(config::WaitsFor::Restart),
    }
}
