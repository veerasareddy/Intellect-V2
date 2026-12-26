//! Puts drafts in force without a preview, for the tests that need something that runs. No command of
//! this build applies one (M1-20), so the record that the apply will leave is written into the
//! journal while no engine is there. The next start makes the plan that follows from it.
//!
//! `written` gives the body that is stored, for one that another build wrote.

use intellect_core::definition::DefinitionVersion;
use intellect_core::event::{DefinitionApplied, Event, Record, SavedDefinition};
use intellect_core::id::{EventId, IdSource, IdempotencyKey};
use storage::journal::{CHECKPOINT_THRESHOLD, JournalWriter};
use storage::paths::DataDir;
use storage::read::Reader;

pub fn put_in_force(
    data: &DataDir,
    ids: &mut dyn IdSource,
    definitions: &[&str],
    written: impl Fn(&str) -> String,
) {
    let journal = JournalWriter::start(data, CHECKPOINT_THRESHOLD).unwrap();
    for id in definitions {
        let records = Reader::open(data).unwrap().config_records().unwrap();
        let mut epoch = 0;
        let mut draft = None;
        for (_, record) in records {
            match &record.event {
                Event::DefinitionDraftSaved(saved) if saved.0.id.to_string() == *id => {
                    draft = Some(record);
                }
                Event::PlanActivated(plan) => epoch = plan.plan_epoch,
                _ => {}
            }
        }
        let draft = draft.unwrap();
        let Event::DefinitionDraftSaved(saved) = &draft.event else {
            panic!("{draft:?}");
        };
        let saved = SavedDefinition {
            version: DefinitionVersion::new(saved.0.version.get() + 1).unwrap(),
            derived_from: Some(saved.0.version),
            body: written(&saved.0.body),
            ..saved.0.clone()
        };
        let of_it = format!("in force: {id} {}", saved.version);
        let record = Record {
            event_id: EventId::draw(ids, draft.ts_ns).unwrap(),
            causation_id: None,
            idempotency_key: IdempotencyKey::of(of_it.as_bytes()),
            event: Event::DefinitionApplied(DefinitionApplied {
                saved,
                config_version: 1,
                plan_epoch: epoch + 1,
            }),
            ..draft
        };
        let seq = journal.append(record).unwrap();
        journal.wait_durable(seq).unwrap();
    }
    journal.shutdown().unwrap();
}
