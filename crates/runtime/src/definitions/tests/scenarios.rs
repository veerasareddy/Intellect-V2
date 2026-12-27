//! Scenarios 57, 58 and 67 of 26 §2: what the owner does in the Studio, and what runs after it
//! (M1-19). They stand here and not in `tests/scenarios`, because nothing outside the crate makes a
//! ModeController.

use super::in_force::put_in_force;
use crate::config_authority::ConfigAuthority;
use crate::definitions::{Definition, Definitions};
use crate::mode_controller::ModeController;
use crate::owner::session::SharedSession;
use api::envelope::CommandEnvelope;
use api::types::studio::{
    CreateFromTemplate, DefinitionRequest, StudioCreate, StudioRename, StudioSaveDraft,
    StudioSwitch,
};
use intellect_core::enums::DefinitionState;
use intellect_core::event::{DefinitionId, Event, EventType, PlanActivated};
use intellect_core::id::{CommandId, IdempotencyKey, RandomIds};
use intellect_core::market_types::SeriesKey;
use intellect_core::reason::{Reason, ReasonCode};
use intellect_core::rule::TimeFrame;
use intellect_core::scope::InstrumentId;
use intellect_core::time::{MonoNs, TsNs, VirtualClock};
use market::registry::Registry;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::{env, fs, process};
use storage::journal::{CHECKPOINT_THRESHOLD, JournalWriter};
use storage::paths::DataDir;
use storage::read::Reader;
use trading::signal::plan::{Capacity, Derived, Subscription};

/// 2026-01-01.
const NOW: TsNs = TsNs(1_767_225_600_000_000_000);
const CALL: &str = "spx_oss_call_2m";
const PUT: &str = "spx_oss_put_2m";
const BOTH: &str = "spx_oss_2m";

/// The definitions of one install, on its journal and with its settings, as the engine makes them.
struct Studio {
    own: Option<Definitions>,
    data: DataDir,
    folder: PathBuf,
    sent: u8,
}

impl Drop for Studio {
    fn drop(&mut self) {
        self.own = None;
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl Studio {
    fn new(test: &str) -> Self {
        let name = format!("intellect-scenario-{}-{test}", process::id());
        let folder = env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        let data = DataDir::open(Some(&folder)).unwrap();
        let mut studio = Self {
            own: None,
            data,
            folder,
            sent: 0,
        };
        studio.start();
        studio
    }

    fn start(&mut self) {
        self.own = None;
        let journal = JournalWriter::start(&self.data, CHECKPOINT_THRESHOLD).unwrap();
        let journal = Arc::new(journal);
        let clock = Arc::new(VirtualClock::new(NOW, MonoNs(5)));
        let (writer, time) = (Arc::clone(&journal), Arc::clone(&clock) as _);
        let settings = ConfigAuthority::start(&self.data, writer, time, Box::new(RandomIds));
        let in_force = settings.unwrap().in_force();
        let modes = ModeController::start(
            Reader::open(&self.data).unwrap(),
            Arc::clone(&journal),
            Arc::clone(&clock) as _,
            Box::new(RandomIds),
            SharedSession::new(Arc::clone(&clock) as _, in_force.clone()),
            Registry::shipped().unwrap(),
            false,
        );
        let own = Definitions::start(
            &self.data,
            journal,
            clock,
            Box::new(RandomIds),
            in_force,
            modes.unwrap(),
            Arc::new(Registry::shipped().unwrap()),
        );
        self.own = Some(own.unwrap());
    }

    fn own(&mut self) -> &mut Definitions {
        self.own.as_mut().unwrap()
    }

    fn one(&self, id: &str) -> &Definition {
        self.own.as_ref().unwrap().registry().get(id).unwrap()
    }

    fn command<B>(&mut self, body: B) -> CommandEnvelope<B> {
        self.sent += 1;
        let id = 0x019b_76da_a87b_7f5a_875c_0000_0000_0000 + u128::from(self.sent);
        CommandEnvelope {
            command_id: CommandId::from_bytes(id.to_be_bytes()).unwrap(),
            idempotency_key: IdempotencyKey::of(&[self.sent]),
            body,
        }
    }

    fn made(&mut self, template: &str) -> String {
        let template = template.to_owned();
        let create = self.command(StudioCreate::Template(CreateFromTemplate { template }));
        self.own().create(create).unwrap().id.to_string()
    }

    fn duplicated(&mut self, id: &str) -> String {
        let command = self.command(DefinitionRequest { id: id.to_owned() });
        self.own().duplicate(command).unwrap().id.to_string()
    }

    fn put_in_force(&mut self, ids: &[&str]) {
        self.own = None;
        put_in_force(&self.data, &mut RandomIds, ids, str::to_owned);
        self.start();
    }

    fn rename(&mut self, id: &str, name: &str) {
        let (id, name) = (id.to_owned(), name.to_owned());
        let command = self.command(StudioRename { id, name });
        self.own().rename(command).unwrap();
    }

    fn switch(&self, id: &str) -> StudioSwitch {
        let version = self.one(id).applied().unwrap().version.get();
        let id = id.to_owned();
        StudioSwitch { id, version }
    }

    fn archive(&mut self, id: &str) -> Result<(), Reason> {
        let command = self.command(DefinitionRequest { id: id.to_owned() });
        self.own().archive(command).map(drop)
    }

    fn derived(&self) -> Derived {
        self.own.as_ref().unwrap().plan().derived([])
    }

    /// The plan in force, and what it needs.
    fn plan(&self) -> (Option<PlanActivated>, Derived) {
        let plan = self.own.as_ref().unwrap().plan();
        (plan.activated().cloned(), self.derived())
    }

    /// Everything that a restart makes anew from the records.
    fn after_a_start_is_the_same(&mut self) {
        let shown = self.own().registry().clone();
        let derived = self.derived();
        self.start();
        assert_eq!(*self.own().registry(), shown);
        assert_eq!(self.derived(), derived);
    }

    /// The events since this many records.
    fn events(&self) -> Vec<Event> {
        let records = Reader::open(&self.data).unwrap().config_records().unwrap();
        records
            .into_iter()
            .map(|(_, record)| record.event)
            .collect()
    }
}

/// The text of a scanner that watches the chart of SPX itself.
fn on_spx_5m(studio: &Studio, id: &str) -> StudioSaveDraft {
    let body = &studio.one(id).current().unwrap().body;
    let mut body: Value = serde_json::from_str(body).unwrap();
    body["instrument"] = json!("SPX");
    body["condition"]["members"][0]["look_at"] = json!("SPX");
    let draft = json!({"id": id, "base_version": null, "body": body});
    serde_json::from_value(draft).unwrap()
}

#[test]
fn scenario_57_studio_rename_duplicate() {
    let mut studio = Studio::new("57");
    for template in [CALL, PUT, BOTH] {
        assert_eq!(studio.made(template), template);
    }
    studio.put_in_force(&[CALL, PUT, BOTH]);
    let plan = studio.plan();
    assert!(plan.0.is_some());
    let versions = |studio: &Studio, id: &str| studio.one(id).versions().to_vec();
    let before = [CALL, BOTH].map(|id| versions(&studio, id));

    studio.rename(CALL, "Mine");
    assert_eq!(studio.one(CALL).name, "Mine");
    let copy = studio.duplicated(BOTH);
    let original = studio.one(BOTH).name.clone();
    assert_ne!(studio.one(&copy).name, original);
    studio.rename(&copy, &original);
    // Two definitions may carry one name.
    assert_eq!(studio.one(&copy).name, studio.one(BOTH).name);
    assert_ne!(copy, BOTH);

    // No other plan was activated, and no version was added. The strategy names the scanner still.
    assert_eq!(studio.plan(), plan);
    assert_eq!([CALL, BOTH].map(|id| versions(&studio, id)), before);
    let DefinitionId::Scanner(scanner) = studio.one(CALL).id.clone() else {
        panic!("not a scanner");
    };
    let heard_by = studio.own().registry().heard_by(&scanner);
    let heard_by: Vec<_> = heard_by.map(|(one, _)| one.id.to_string()).collect();
    assert_eq!(heard_by, [BOTH]);
    // The copy is a draft with a history of its own, and nothing of it runs or waits.
    let new = studio.one(&copy).clone();
    assert_eq!(new.state, DefinitionState::Draft);
    let steps: Vec<_> = new.history().iter().map(|step| step.event).collect();
    assert_eq!(steps, [EventType::DefinitionCreated]);
    assert!(!studio.derived().cooldowns.contains(&new.id));
    studio.after_a_start_is_the_same();

    // Once both run, each of them waits by itself.
    studio.put_in_force(&[&copy]);
    let cooldowns = studio.derived().cooldowns;
    assert!(cooldowns.contains(&new.id) && cooldowns.contains(&studio.one(BOTH).id));
}

#[test]
fn scenario_58_studio_scanner_archive_shared_subscription() {
    let mut studio = Studio::new("58");
    let [first, second] = [(); 2].map(|()| studio.made("spy_move_put_5m"));
    for id in [&first, &second] {
        let draft = on_spx_5m(&studio, id);
        let draft = studio.command(draft);
        studio.own().save_draft(draft).unwrap();
    }
    studio.put_in_force(&[&first, &second]);
    let spx = Subscription::Series(SeriesKey::Instrument(InstrumentId::Spx));
    let five_minutes: TimeFrame = serde_json::from_value(json!("5m")).unwrap();
    let chart = (spx.clone(), five_minutes);
    let watches = |studio: &Studio| {
        let derived = studio.derived();
        let is_kept = derived.history.contains_key(&chart);
        (
            derived.subscriptions.contains(&spx),
            is_kept,
            derived.jobs.len(),
        )
    };
    assert_eq!(watches(&studio), (true, true, 2));

    studio.archive(&first).unwrap();
    assert_eq!(watches(&studio), (true, true, 1));
    studio.after_a_start_is_the_same();
    studio.archive(&second).unwrap();
    // Nothing needs a chart or a contract any more, so no history is asked for.
    assert_eq!(studio.derived(), Derived::default());
    studio.after_a_start_is_the_same();
}

/// `Reason` of the refusal: the strategies that hold the scanner back, by their ids and states.
fn held_back_by(refused: &Reason) -> Vec<(String, String)> {
    assert_eq!(refused.code, ReasonCode::DefinitionReferenced);
    let evidence = serde_json::to_value(&refused.evidence).unwrap();
    assert_eq!(evidence["scanner"], CALL);
    let strategies = evidence["strategies"].as_array().unwrap().iter();
    let text = |it: &Value| it.as_str().unwrap().to_owned();
    strategies
        .map(|it| (text(&it["id"]), text(&it["state"])))
        .collect()
}

#[test]
fn scenario_67_studio_shared_scanner_archive_refused() {
    let mut studio = Studio::new("67");
    for template in [CALL, PUT, BOTH] {
        studio.made(template);
    }
    let paused = studio.duplicated(BOTH);
    let later = studio.duplicated(BOTH);
    studio.put_in_force(&[CALL, PUT, BOTH, &paused]);
    let pause = studio.switch(&paused);
    let pause = studio.command(pause);
    studio.own().pause(pause).unwrap();

    let is_refused = |studio: &mut Studio, expected: &[(&str, &str)]| {
        let shown = studio.own().registry().clone();
        let plan = studio.plan();
        let count = studio.events().len();
        let refused = studio.archive(CALL).unwrap_err();
        // The ids of the copies are random, and so is their order.
        let mut held = held_back_by(&refused);
        held.sort();
        let expected = expected.iter();
        let expected = expected.map(|(id, state)| ((*id).to_owned(), (*state).to_owned()));
        let mut expected: Vec<_> = expected.collect();
        expected.sort();
        assert_eq!(held, expected);
        // Only the refusal is on record, and nothing else has changed.
        assert_eq!(*studio.own().registry(), shown);
        assert_eq!(studio.plan(), plan);
        let events = studio.events();
        assert!(matches!(&events[count..], [Event::DefinitionRefused(_)]));
    };
    let two = [(BOTH, "ACTIVE"), (paused.as_str(), "PAUSED")];
    is_refused(&mut studio, &two);
    // This one starts to use it after the owner has read the list of two.
    studio.put_in_force(&[&later]);
    let three = [two[0], two[1], (later.as_str(), "ACTIVE")];
    is_refused(&mut studio, &three);

    studio.archive(BOTH).unwrap();
    studio.archive(&later).unwrap();
    is_refused(&mut studio, &two[1..]);
    studio.archive(&paused).unwrap();
    studio.archive(CALL).unwrap();
    assert_eq!(studio.one(CALL).state, DefinitionState::Archived);
    studio.after_a_start_is_the_same();
    let command = studio.switch(PUT);
    let command = studio.command(command);
    let refused = studio.own().resume(command, Ok(()), Capacity::NoLimit, &[]);
    assert_eq!(refused.unwrap_err().code, ReasonCode::UnknownId);
}
