//! `QUERY config.versions`: every version of the settings with what it changed (19 §2).

use api::ops::config::SettingValue;
use api::types::studio::{ChangedField, ConfigVersion, ConfigVersionCause, ConfigVersions};
use intellect_core::event::{ConfigCause, Event, Record};
use intellect_core::scope::InstrumentId;
use market::registry::Registry;

/// The versions among the records of the stream `config`, the newest first. `records` come in the
/// order of the journal.
pub fn versions(records: Vec<(u64, Record)>, registry: &Registry) -> ConfigVersions {
    let newest_first = records.into_iter().rev();
    let versions = newest_first.filter_map(|(_, record)| {
        let Event::ConfigVersionApplied(applied) = record.event else {
            return None;
        };
        let changes = applied.changes.into_iter().map(|change| ChangedField {
            field: change.field,
            old: shown(&change.old),
            new: shown(&change.new),
            reason: change.reason,
        });
        Some(ConfigVersion {
            version: applied.number,
            cause: match applied.cause {
                ConfigCause::Defaults => ConfigVersionCause::Defaults,
                ConfigCause::OwnerEdit => ConfigVersionCause::OwnerEdit,
                ConfigCause::Update => ConfigVersionCause::Update,
                ConfigCause::Rollback => ConfigVersionCause::Rollback,
                ConfigCause::Import => ConfigVersionCause::Import,
            },
            applied_ts_ns: record.ts_ns,
            // As every time of a page that is of no instrument.
            applied: registry.local_time(InstrumentId::Spy, record.ts_ns),
            changes: changes.collect(),
        })
    });
    ConfigVersions {
        versions: versions.collect(),
    }
}

/// The text of a value in a change line. It is empty where there was no such setting.
fn shown(text: &str) -> SettingValue {
    serde_json::from_str(text).unwrap_or(SettingValue::Unset)
}
