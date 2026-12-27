//! The settings, the Studio, the scanners and the decisions of 19 (§2; §4 "Config check" and
//! "Scanner and Strategy Studio"; §5). What M0 serves of the settings stands in `ops::config`.
//!
//! What is not known, or does not apply, is `null`. A time is an ISO text with the offset of the
//! exchange's zone. A field, a definition or an instrument in a request is a plain text, because
//! one that the engine does not have has a refusal of its own.

use super::identity::Id;
use super::market::read_either;
use super::text::{OptionSide, Text, Word, words};
use super::trading::OptionContract;
use crate::envelope::Accepted;
use crate::ops::config::SettingValue;
use crate::ops::session::Reauth;
use intellect_core::config;
use intellect_core::contract::ContractId;
use intellect_core::definition::{DefinitionVersion, ScannerId, StrategyId};
use intellect_core::enums::{Book, DefinitionState, Shield, VogOutcome, WealthPlan};
use intellect_core::id::{DecisionId, TradeId};
use intellect_core::num::{Pct, Px, Reading};
use intellect_core::reason::{Evidence, ReasonCode};
use intellect_core::rule::{AtEquality, LookAt, Primitive, Relation, TimeFrame};
use intellect_core::scope::InstrumentId;
use intellect_core::signal_types::{EntryBasis, Gate, GroupKind, SkipReason, Stage};
use intellect_core::time::TsNs;
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use ts_rs::{Config, TS};

words! {
    DefinitionState { Draft, Active, Paused, Archived }
    GroupKind { All, Any, Not }
    EntryBasis { Bid, Mid, Ask }
    Shield { Rapid, Day }
    WealthPlan { Wm231k, Wm232k, Wm235k, Wm2310k, Wm2320k }
    VogOutcome { Go, NoGo, InsufficientData, Bypassed }
    Book { Live, Paper, Dry }
    Relation {
        Above, Bullish, Up, Below, Bearish, Down, CrossesAbove, CrossesBelow, AtLeast, AtMost,
        NoMoreThan, Rising, Falling, Green, Red,
    }
    AtEquality { Pass, Fail, OldSide, Neither }
    SkipReason {
        InsufficientBars, Stale, NoBars, NoValue, NoVolume, FrameNotBuilt, NotBuilt,
        RuleUnsupported,
    }
    Gate {
        SessionWindow, SignalCooling, StrategyRules, StrikeSelection, Vog, PlanVersion,
        LiveApproval, Sizing, Bounds, RiskRails, PlanStep, Reservation, Mode, QuoteQualified,
        PriceBand, VenueReady, IntentValid, LiquidationWindow,
    }
    Stage {
        FeedRx, BookPublished, Indicators, Rules, Vog, Proposed, Sized, Approved, OrderBuilt,
        JournalCommitted, SocketWritten, VenueAck, FirstFill, ProtectWritten, ProtectAck,
    }
}

/// The answer to `config.schema`, whose request is `NoFields`: the manifest with its words (18).
#[derive(Debug, Serialize, TS)]
pub struct ConfigSchema {
    pub fields: Vec<ConfigField>,
    // The sentence of each fixed label of the top bar and the Studio (16 §6).
    pub labels: BTreeMap<String, String>,
}

/// A setting as the manifest declares it, without `affects_open_trades`, which is always false.
#[derive(Debug, Serialize, TS)]
pub struct ConfigField {
    pub id: String,
    // The id as 18 writes it, with its items in braces. It is the row of a table.
    pub entry: String,
    // What the id has in the place of the braces, in its order.
    pub items: Vec<String>,
    pub section: String,
    pub label: String,
    pub help: String,
    pub level: FieldLevel,
    // Of a number. For money it is the currency.
    pub unit: Option<String>,
    // Turns the stored number into the shown one.
    pub factor: Option<Text<Reading>>,
    #[serde(rename = "type")]
    pub field_type: FieldType,
    // `null`: there is no bound.
    #[ts(as = "SettingValue")]
    pub min: config::SettingValue,
    #[ts(as = "SettingValue")]
    pub max: config::SettingValue,
    // `null`: the setting is unset, which the owner may choose as well.
    #[ts(as = "SettingValue")]
    pub default: config::SettingValue,
    // The values of an `enum`. Empty for every other type.
    pub choices: Vec<FieldChoice>,
    // The setting that holds the zone of a `time`.
    pub zone: Option<String>,
    pub scope: FieldScope,
    pub activation: FieldActivation,
    pub ui_widget: FieldWidget,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum FieldLevel {
    Basic,
    Advanced,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum FieldType {
    Bool,
    Int,
    Pct,
    Px,
    Money,
    Minutes,
    Seconds,
    Ms,
    Enum,
    Time,
    Text,
    List,
}

#[derive(Debug, Serialize, TS)]
pub struct FieldChoice {
    pub value: String,
    pub label: String,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum FieldScope {
    Global,
    Instrument,
    Strategy,
    Scanner,
    Venue,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FieldActivation {
    Hot,
    NextTrade,
    NextFlat,
    Restart,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum FieldWidget {
    Toggle,
    Number,
    Percent,
    Select,
    Time,
    Chips,
    Table,
}

/// The body of `config.validate`: a draft, or an earlier version to go back to.
#[derive(Debug, TS)]
#[ts(untagged)]
pub enum ConfigValidate {
    Draft(CheckDraft),
    Rollback(CheckRollback),
}

impl<'de> Deserialize<'de> for ConfigValidate {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        read_either(
            Map::deserialize(from)?,
            ("draft_hash", Self::Draft),
            ("rollback_to", Self::Rollback),
        )
    }
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct CheckDraft {
    pub draft_hash: String,
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct CheckRollback {
    pub rollback_to: u64,
    // The owner's corrections. They replace the values of the version.
    pub values: BTreeMap<String, SettingValue>,
}

/// The accepted answer to `config.validate`: what the change would do.
#[derive(Debug, Serialize, TS)]
pub struct ConfigChecked {
    #[serde(flatten)]
    pub accepted: Accepted,
    // The latest version, with which the check compared.
    pub base: u64,
    // `null` for a rollback.
    pub draft_hash: Option<String>,
    pub valid: bool,
    // Each field that would change or is refused.
    pub fields: Vec<CheckedField>,
    // The fields that this build does not have.
    pub left_out: Vec<String>,
    // The strategy versions that a rollback or an import would bring back.
    pub strategies: Vec<CheckedStrategy>,
}

#[derive(Debug, Serialize, TS)]
pub struct CheckedField {
    pub field: String,
    #[ts(as = "SettingValue")]
    pub old: config::SettingValue,
    // As it was asked for, so that a value of a wrong type can be shown too.
    pub new: SettingValue,
    pub problem: Option<String>,
    // `null` beside a problem.
    pub takes_effect: Option<TakesEffect>,
    pub reauth: Option<ReauthFor>,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TakesEffect {
    Now,
    NextTrade,
    NextFlat,
    Restart,
}

/// Why a change needs the password (21 §5).
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReauthFor {
    RaisesRiskLimit,
    AutomaticBuyback,
}

#[derive(Debug, Serialize, TS)]
pub struct CheckedStrategy {
    pub id: Text<StrategyId>,
    pub version: u32,
    // Why it stays out.
    pub refused: Option<Text<ReasonCode>>,
    pub reauth: Option<ReauthFor>,
}

/// The body of `config.rollback`. Its accepted answer is `Accepted`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ConfigRollback {
    pub version: u64,
    pub values: BTreeMap<String, SettingValue>,
    // The one of the check that the owner has seen.
    pub base: u64,
    // Where the check asks for it.
    pub reauth: Option<Reauth>,
}

/// The body of `config.import`. Its accepted answer is `ConfigDraftSaved`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ConfigImport {
    // The whole text of the file.
    pub bundle: String,
    pub values: BTreeMap<String, SettingValue>,
}

/// The answer to `config.export`, whose request is `NoFields`.
#[derive(Debug, Serialize, TS)]
pub struct ConfigBundle {
    // The whole text of the file, its checksum included.
    pub bundle: String,
}

/// The answer to `config.versions`, whose request is `NoFields`: the newest first.
#[derive(Debug, Serialize, TS)]
pub struct ConfigVersions {
    pub versions: Vec<ConfigVersion>,
}

#[derive(Debug, Serialize, TS)]
pub struct ConfigVersion {
    pub version: u64,
    pub cause: ConfigVersionCause,
    #[serde(with = "crate::envelope::ts_ns_integer")]
    #[ts(as = "i64")]
    pub applied_ts_ns: TsNs,
    pub applied: String,
    pub changes: Vec<ChangedField>,
}

/// Why a version of the configuration was made (10 §3a).
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConfigVersionCause {
    Defaults,
    OwnerEdit,
    Rollback,
    Import,
    Update,
}

/// A change line. Its values are read without the type of the field, which this build may not have.
#[derive(Debug, Serialize, TS)]
pub struct ChangedField {
    pub field: String,
    pub old: SettingValue,
    pub new: SettingValue,
    // Of a change that the engine made itself.
    pub reason: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum DefinitionKind {
    Scanner,
    Strategy,
}

/// The request of `studio.definitions`. `null` asks for every kind or state.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct DefinitionsRequest {
    pub kind: Option<DefinitionKind>,
    pub state: Option<Word<DefinitionState>>,
}

/// Also the snapshot of the topic `studio`.
#[derive(Debug, Serialize, TS)]
pub struct Definitions {
    pub definitions: Vec<DefinitionRow>,
}

#[derive(Debug, Serialize, TS)]
pub struct DefinitionRow {
    pub id: String,
    pub kind: DefinitionKind,
    pub name: String,
    pub state: Word<DefinitionState>,
    // The applied one. In the state DRAFT, that of the draft.
    pub version: u32,
    // The draft that waits for an apply.
    pub draft_version: Option<u32>,
    // Whether `version` may open live trades (16 §8). `null` for a scanner.
    pub live_approved: Option<bool>,
    // `null` for a scanner.
    pub open_trades: Option<u32>,
    // What it does.
    pub sentence: String,
    // Why it does not run although it is ACTIVE, or which condition of what runs never gives a
    // result, or why a version of it cannot be shown.
    pub problem: Option<DefinitionProblem>,
}

/// What this build cannot read or judge of a definition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct DefinitionProblem {
    pub reason_code: Text<ReasonCode>,
    pub message: String,
}

/// The request of `studio.definition` and of `studio.archive_impact`, and the body of
/// `studio.duplicate`, `studio.discard_draft`, `studio.preview` and `studio.archive`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct DefinitionRequest {
    pub id: String,
}

/// The answer to `studio.definition`.
#[derive(Debug, Serialize, TS)]
pub struct DefinitionDetail {
    #[serde(flatten)]
    pub row: DefinitionRow,
    // What the editor opens: the draft, or the applied version when none waits. `null` beside a
    // `problem`.
    pub body: Option<DefinitionBody>,
    // The applied ones, the newest first.
    pub versions: Vec<AppliedVersion>,
    // The oldest first.
    pub history: Vec<LifecycleStep>,
}

#[derive(Debug, Serialize, TS)]
pub struct AppliedVersion {
    pub version: u32,
    pub cause: DefinitionCause,
    pub applied: String,
    // `null` for a scanner.
    pub live_approved: Option<bool>,
    // Either the body or the problem is `null`.
    pub body: Option<DefinitionBody>,
    pub problem: Option<DefinitionProblem>,
}

/// Why a version of a definition was made (12 §9.1).
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DefinitionCause {
    OwnerEdit,
    Rollback,
    Restore,
    Import,
    Template,
}

#[derive(Debug, Serialize, TS)]
pub struct LifecycleStep {
    pub at: String,
    pub event: LifecycleEvent,
}

/// What changed the state of a definition (08).
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum LifecycleEvent {
    Created,
    Applied,
    Paused,
    Resumed,
    Archived,
    Restored,
}

/// What a definition says (12 §1, §4). A value that is `null` was not given. `studio.validate`
/// names it, and also what is wrong in a plain text or outside its bounds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "UPPERCASE")]
pub enum DefinitionBody {
    Scanner(ScannerBody),
    Strategy(Box<StrategyBody>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ScannerBody {
    pub name: String,
    pub catalogue_version: u32,
    pub instrument: Option<String>,
    pub direction: Option<OptionSide>,
    pub cooldown_seconds: Option<i64>,
    // The four below are the strike filter of a scanner that looks at the option strike.
    pub price_min: Option<Text<Px>>,
    pub price_max: Option<Text<Px>>,
    pub delta_min: Option<Text<Pct>>,
    pub delta_max: Option<Text<Pct>>,
    pub condition: Option<ConditionGroup>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct StrategyBody {
    pub name: String,
    pub catalogue_version: u32,
    pub scanner_ids: Vec<String>,
    pub direction: Option<StrategyDirection>,
    pub instrument: Option<String>,
    pub target_delta: Option<Text<Pct>>,
    pub strike_from_signal: Option<bool>,
    pub shield: Option<Word<Shield>>,
    pub target_pct: Option<Text<Pct>>,
    #[serde(default)]
    pub target_pct_by_instrument: BTreeMap<String, Text<Pct>>,
    #[serde(default)]
    pub target_pct_by_vix: BTreeMap<String, Text<Pct>>,
    pub wealth_plan: Option<Word<WealthPlan>>,
    pub per_trade_risk_pct: Option<Text<Pct>>,
    pub time_zone: Option<String>,
    pub trade_windows: Vec<String>,
    pub cooldown_minutes: Option<i64>,
    pub max_concurrent: Option<i64>,
    pub only_if: Option<OnlyIf>,
    pub confirm: Option<RuleGate>,
    pub vog: VogRules,
    pub entry_price_basis: Option<Word<EntryBasis>>,
    pub entry_discount_pct: Option<Text<Pct>>,
    pub order_timeout_s: Option<i64>,
    pub hold_to_cash_settlement: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum StrategyDirection {
    Call,
    Put,
    Both,
}

/// The market gate, one for each side that is traded (12 §3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct OnlyIf {
    pub call: Option<RuleGate>,
    pub put: Option<RuleGate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct RuleGate {
    pub preset: GatePreset,
    // `null` for OFF.
    pub condition: Option<ConditionGroup>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum GatePreset {
    Off,
    Standard,
    Strict,
    Custom,
}

/// The data rules of the Confirm gate (12 §6).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct VogRules {
    pub bypass: Option<bool>,
    pub min_bars: Option<i64>,
    pub max_last_bar_age_min: Option<i64>,
    pub fresh_bars: Option<i64>,
    pub no_go_cooldown_s: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ConditionGroup {
    pub group: Word<GroupKind>,
    pub members: Vec<ConditionNode>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(untagged)]
pub enum ConditionNode {
    Group(ConditionGroup),
    Condition(Condition),
}

impl<'de> Deserialize<'de> for ConditionNode {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let fields = Map::deserialize(from)?;
        if fields.contains_key("type") {
            // serde reads flattened fields last, and then does not know the name of a refused one.
            let mut values = fields.iter();
            let refused = values.find(|(_, value)| ConditionValue::deserialize(*value).is_err());
            if let Some((name, _)) = refused {
                let problem = format_args!("`{name}`: neither a whole number nor a text");
                return Err(D::Error::custom(problem));
            }
        }
        read_either(fields, ("type", Self::Condition), ("group", Self::Group))
    }
}

/// What stands beside the three named fields are the parameters, by their names in the catalogue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Condition {
    #[serde(rename = "type")]
    pub rule_type: String,
    pub look_at: String,
    pub time_frame: Word<TimeFrame>,
    #[serde(flatten)]
    pub params: BTreeMap<String, ConditionValue>,
}

/// A whole number, or the text of a decimal or of a choice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(untagged)]
pub enum ConditionValue {
    Int(i64),
    Text(String),
}

/// The answer to `studio.catalogue`, whose request is `NoFields` (12 §9.2).
#[derive(Debug, Serialize, TS)]
pub struct StudioCatalogue {
    pub version: u32,
    #[ts(as = "Vec<CatalogueRule>")]
    pub rules: Vec<Primitive>,
    pub presets: GatePresets,
}

/// How a `Primitive` stands in TypeScript. `core` writes it itself, and a test holds the two equal.
#[derive(Debug, Serialize, TS)]
pub struct CatalogueRule {
    #[serde(rename = "type")]
    pub rule_type: String,
    pub label: String,
    pub family: String,
    pub sentence: String,
    pub params: Vec<CatalogueParam>,
    pub inputs: Vec<CatalogueInput>,
    pub relations: Vec<CatalogueRelation>,
    pub warmup_bars: u32,
    pub semantics: String,
    pub since: u32,
}

#[derive(Debug, Serialize, TS)]
pub struct CatalogueParam {
    pub name: String,
    pub label: String,
    pub value_type: CatalogueParamType,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum CatalogueParamType {
    Int {
        min: i64,
        max: i64,
        default: i64,
    },
    Decimal {
        min: Text<Pct>,
        max: Text<Pct>,
        default: Text<Pct>,
    },
    Choice {
        options: Vec<CatalogueOption>,
        // The key of one of them.
        default: String,
    },
}

/// A definition stores the key, and people read the text.
#[derive(Debug, Serialize, TS)]
pub struct CatalogueOption {
    pub key: String,
    pub text: String,
}

#[derive(Debug, Serialize, TS)]
pub struct CatalogueInput {
    // An instrument, or OPTION_STRIKE.
    pub look_at: String,
    pub time_frames: Vec<Word<TimeFrame>>,
}

#[derive(Debug, Serialize, TS)]
pub struct CatalogueRelation {
    pub relation: Word<Relation>,
    pub at_equality: Word<AtEquality>,
}

/// The conditions with which a gate starts when its preset is chosen (12 §3, §6).
#[derive(Debug, Serialize, TS)]
pub struct GatePresets {
    pub only_if: OnlyIfPresets,
    pub confirm: PresetConditions,
}

#[derive(Debug, Serialize, TS)]
pub struct OnlyIfPresets {
    pub call: PresetConditions,
    pub put: PresetConditions,
}

#[derive(Debug, Serialize, TS)]
pub struct PresetConditions {
    pub standard: ConditionGroup,
    pub strict: ConditionGroup,
}

/// The answer to `studio.templates`, whose request is `NoFields`.
#[derive(Debug, Serialize, TS)]
pub struct StudioTemplates {
    pub templates: Vec<StudioTemplate>,
}

#[derive(Debug, Serialize, TS)]
pub struct StudioTemplate {
    pub template: String,
    pub kind: DefinitionKind,
    pub name: String,
    // The instruments whose data it needs.
    pub reads: Vec<Text<InstrumentId>>,
    // The scanner templates that a strategy needs first.
    pub listens_to: Vec<String>,
    // The definition that was last made from it.
    pub definition: Option<String>,
}

/// The body of `studio.create`: a draft from a template, or a blank one.
#[derive(Debug, TS)]
#[ts(untagged)]
pub enum StudioCreate {
    Template(CreateFromTemplate),
    Blank(CreateBlank),
}

impl<'de> Deserialize<'de> for StudioCreate {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        read_either(
            Map::deserialize(from)?,
            ("template", Self::Template),
            ("kind", Self::Blank),
        )
    }
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct CreateFromTemplate {
    pub template: String,
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct CreateBlank {
    pub kind: DefinitionKind,
    pub name: String,
}

/// The accepted answer to `studio.create` and `studio.duplicate`.
#[derive(Debug, Serialize, TS)]
pub struct StudioCreated {
    #[serde(flatten)]
    pub accepted: Accepted,
    // Of the new definition.
    pub id: String,
}

/// The body of `studio.save_draft`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct StudioSaveDraft {
    pub id: String,
    // The applied version that the draft would replace. `null` in the state DRAFT.
    pub base_version: Option<u32>,
    pub body: DefinitionBody,
}

/// The body of `studio.rename`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct StudioRename {
    pub id: String,
    pub name: String,
}

/// The body of `studio.validate`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct StudioValidate {
    pub id: String,
    pub draft_version: u32,
}

/// The body of `studio.apply`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct StudioApply {
    pub id: String,
    pub draft_hash: String,
    // As in `StudioSaveDraft`.
    pub base_version: Option<u32>,
}

/// The body of `studio.pause` and `studio.resume`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct StudioSwitch {
    pub id: String,
    // The one that the page shows.
    pub version: u32,
}

/// The body of `studio.restore`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct StudioRestore {
    pub id: String,
    // Without it the command is refused with `REAUTH_REQUIRED`.
    pub reauth: Option<Reauth>,
}

/// The answer to `studio.archive_impact`: what an archive would affect. It is no promise.
#[derive(Debug, Serialize, TS)]
pub struct ArchiveImpact {
    pub id: String,
    pub kind: DefinitionKind,
    pub state: Word<DefinitionState>,
    pub version: u32,
    pub referenced_by: Vec<ReferringStrategy>,
    pub alert_routes: Vec<String>,
    pub open: OpenWork,
    pub history_kept: HistoryKept,
}

#[derive(Debug, Serialize, TS)]
pub struct ReferringStrategy {
    pub id: Text<StrategyId>,
    pub name: String,
    pub state: Word<DefinitionState>,
    pub in_force_version: u32,
}

#[derive(Debug, Serialize, TS)]
pub struct OpenWork {
    pub open_trades: u32,
    pub working_orders: u32,
}

#[derive(Debug, Serialize, TS)]
pub struct HistoryKept {
    pub decisions: u64,
    pub trades: u64,
    pub versions: u32,
}

/// The accepted answer to `studio.preview`: what the definition would have done.
#[derive(Debug, Serialize, TS)]
pub struct StudioPreviewed {
    #[serde(flatten)]
    pub accepted: Accepted,
    pub engine: PreviewEngine,
    pub label: String,
    pub kind: DefinitionKind,
    pub draft_hash: String,
    pub sessions: u32,
    // Those of `sessions` that were made and not recorded.
    pub synthetic_sessions: u32,
    pub from: String,
    pub to: String,
    pub counts: Vec<PreviewCount>,
    pub samples: Vec<PreviewSample>,
    pub samples_total: u32,
    pub skipped: Vec<PreviewSkipped>,
    pub conditions: Vec<ConditionTally>,
    pub notes: Vec<String>,
}

/// There is no other: a preview runs the draft on recorded bars (REQ-STU-006).
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum PreviewEngine {
    Replay,
}

#[derive(Debug, Serialize, TS)]
pub struct PreviewCount {
    pub key: PreviewCountKey,
    pub count: u32,
}

/// A scanner has the first four steps. A strategy has `heard` and each outcome of a signal.
#[derive(Debug, Serialize, TS)]
#[serde(untagged)]
pub enum PreviewCountKey {
    Step(PreviewStep),
    Outcome(PreviewOutcome),
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum PreviewStep {
    // The moments at which it was judged.
    Moments,
    // Every condition was true.
    Passed,
    // Held back by the cooldown.
    Cooled,
    Fired,
    Heard,
}

#[derive(Debug, Serialize, TS)]
pub struct PreviewSample {
    pub at: String,
    pub outcome: PreviewOutcome,
    pub scanner: Text<ScannerId>,
    // The three below are `null` when no strike was chosen.
    pub contract: Option<Text<ContractId>>,
    pub strike: Option<Text<Px>>,
    pub premium: Option<Text<Px>>,
    pub gates: Vec<PreviewGate>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PreviewOutcome {
    Signal,
    Entry,
    Bypassed,
    OutsideWindow,
    Cooling,
    OnlyIfFailed,
    OnlyIfSkipped,
    NoStrike,
    NoGoWait,
    NoGo,
    InsufficientData,
}

#[derive(Debug, Serialize, TS)]
pub struct PreviewGate {
    pub name: PreviewGateName,
    pub verdict: GateVerdict,
    pub recorded: Vec<ConditionResult>,
    pub note: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum PreviewGateName {
    // The conditions of the scanner.
    Signal,
    OnlyIf,
    Confirm,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum GateVerdict {
    Pass,
    Fail,
    Skip,
}

/// What one condition gave, in a preview and in a decision.
#[derive(Debug, Serialize, TS)]
pub struct ConditionResult {
    // The position in each group from the outermost on.
    pub path: Vec<u16>,
    // An instrument, or OPTION_STRIKE.
    #[ts(type = "string")]
    pub on: LookAt,
    pub frame: Word<TimeFrame>,
    #[serde(rename = "type")]
    pub rule_type: String,
    pub result: ConditionOutcome,
    // The code and the text of a SKIP.
    pub reason: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConditionOutcome {
    Pass,
    Fail,
    Skip,
    // Its group was decided before it.
    NotEvaluated,
}

#[derive(Debug, Serialize, TS)]
pub struct PreviewSkipped {
    pub code: Word<SkipReason>,
    pub count: u32,
}

/// How often one condition gave each result.
#[derive(Clone, Debug, Serialize, TS)]
pub struct ConditionTally {
    pub gate: PreviewGateName,
    pub path: Vec<u16>,
    #[serde(rename = "type")]
    pub rule_type: String,
    #[ts(type = "string")]
    pub on: LookAt,
    pub frame: Word<TimeFrame>,
    pub pass: u32,
    pub fail: u32,
    pub skip: u32,
    pub not_evaluated: u32,
}

/// A delta of the topic `studio`: what became of a definition or of a command on it.
#[derive(Debug, Serialize, TS)]
pub struct StudioChange {
    pub id: String,
    pub kind: DefinitionKind,
    pub name: String,
    // As in `DefinitionRow`.
    pub version: u32,
    #[serde(flatten)]
    pub outcome: StudioOutcome,
}

#[derive(Debug, Serialize, TS)]
#[serde(tag = "state", rename_all = "UPPERCASE")]
pub enum StudioOutcome {
    // The first four are the state of the definition, also after a draft was saved or discarded.
    Draft(DefinitionStanding),
    Active(DefinitionStanding),
    Paused(DefinitionStanding),
    Archived(DefinitionStanding),
    Renamed(DefinitionStanding),
    Applied {
        config_version: u64,
        // `null` for a scanner.
        live_approved: Option<bool>,
    },
    Validated {
        draft_version: u32,
        // The completed bars that each scanner needs.
        warmup_bars: BTreeMap<String, u32>,
        // `null` while no data provider is linked.
        slot_use: Option<SlotUse>,
        draft_hash: String,
    },
    Rejected {
        reason_code: Text<ReasonCode>,
        #[ts(type = "Record<string, unknown>")]
        evidence: Evidence,
    },
}

/// Each as in `DefinitionRow`.
#[derive(Debug, Serialize, TS)]
pub struct DefinitionStanding {
    pub draft_version: Option<u32>,
    pub live_approved: Option<bool>,
    // `null` for a strategy too, when its trades cannot be read.
    pub open_trades: Option<u32>,
    // That of the `problem`.
    pub reason_code: Option<Text<ReasonCode>>,
}

/// Market-data subscriptions (12 §9.10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub struct SlotUse {
    pub current: u32,
    pub adds: u32,
    pub limit: u32,
}

/// A definition at the version that was evaluated, with its name of today.
#[derive(Debug, Serialize, TS)]
pub struct EvaluatedDefinition {
    pub id: String,
    pub version: u32,
    pub name: String,
}

impl EvaluatedDefinition {
    /// One without a name in this list has its id for a name.
    pub(crate) fn named(
        id: String,
        version: DefinitionVersion,
        names: &BTreeMap<String, String>,
    ) -> Self {
        let name = names.get(&id).unwrap_or(&id).clone();
        let version = version.get();
        Self { id, version, name }
    }
}

/// The scanners that were applied and are not archived. The answer to `scanners.list`, whose request is `NoFields`, and the snapshot of `scanners`.
#[derive(Debug, Serialize, TS)]
pub struct Scanners {
    pub scanners: Vec<ScannerRow>,
}

#[derive(Debug, Serialize, TS)]
pub struct ScannerRow {
    pub id: Text<ScannerId>,
    pub name: String,
    pub state: Word<DefinitionState>,
    // It looks at the option strikes. The requirements call it the OSS.
    pub per_strike: bool,
    pub instrument: Text<InstrumentId>,
    pub direction: OptionSide,
    // What it is, as the Studio says it.
    pub sentence: String,
    // What it waits for: its conditions by their names in the catalogue.
    pub trigger: String,
    // The smallest that its conditions name: it is judged at each close of it.
    pub time_frame: Word<TimeFrame>,
    // The premium band, only of one that looks at the option strikes.
    pub price_min: Option<Text<Px>>,
    pub price_max: Option<Text<Px>>,
    pub last_signal: Option<String>,
    // The end of the cooldown that the last signal began. `null` when it is over.
    pub cooling_until: Option<String>,
    // `null` when no strategy that runs listens to it: a signal that nobody hears is not recorded.
    pub signals_today: Option<u32>,
}

/// A delta of the topic `scanners`.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ScannersChange {
    Scanner(ScannerRow),
    Signal(TapeRow),
}

/// The request of `signals.tape`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct TapeRequest {
    // From 1 to 200.
    pub limit: u32,
}

/// The newest first.
#[derive(Debug, Serialize, TS)]
pub struct SignalTape {
    pub signals: Vec<TapeRow>,
    // Older ones were left out.
    pub more: bool,
}

/// A signal as one strategy heard it. One that no strategy listens to is not recorded yet, so it has
/// no row.
#[derive(Debug, Serialize, TS)]
pub struct TapeRow {
    pub at: String,
    pub scanner: EvaluatedDefinition,
    pub instrument: Text<InstrumentId>,
    pub side: OptionSide,
    // The strike that the scanner chose. Both are `null` when it does not look at the strikes.
    pub contract_id: Option<Text<ContractId>>,
    pub contract: Option<OptionContract>,
    pub price: Option<Text<Px>>,
    // `null` when no strategy listens.
    pub decision: Option<TapeDecision>,
}

#[derive(Debug, Serialize, TS)]
pub struct TapeDecision {
    pub decision_id: Id<DecisionId>,
    pub strategy: EvaluatedDefinition,
    pub outcome: DecisionOutcome,
    pub ended_by: Option<EndedBy>,
}

/// The request of `decisions.list`. `null` asks for every instrument or outcome.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct DecisionsRequest {
    pub instrument: Option<String>,
    pub outcome: Option<DecisionOutcome>,
    // Those before this one, which is the last of the page before.
    pub before: Option<Id<DecisionId>>,
    // From 1 to 200.
    pub limit: u32,
}

/// The newest first. The last page of the list is empty. Also the snapshot of the topic
/// `decisions`: the last 200.
#[derive(Debug, Serialize, TS)]
pub struct Decisions {
    pub decisions: Vec<DecisionRow>,
    // Older ones follow, which the list asks for with `before`.
    pub more: bool,
}

/// Also each delta of the topic `decisions`. A Decision comes again when its trade begins.
#[derive(Debug, Serialize, TS)]
pub struct DecisionRow {
    pub decision_id: Id<DecisionId>,
    pub at: String,
    pub book: Word<Book>,
    // Both are `null` for an order of the owner.
    pub scanner: Option<EvaluatedDefinition>,
    pub strategy: Option<EvaluatedDefinition>,
    pub instrument: Text<InstrumentId>,
    pub side: OptionSide,
    // Both are `null` when no strike was chosen.
    pub contract_id: Option<Text<ContractId>>,
    pub contract: Option<OptionContract>,
    pub outcome: DecisionOutcome,
    pub ended_by: Option<EndedBy>,
    // `null` when that gate was not reached.
    pub vog: Option<Word<VogOutcome>>,
    // The completed bars that the chart of the signal had.
    pub bars: Option<u32>,
    // `null` when no strike was chosen.
    pub readings: Option<StrikeReadings>,
    pub trade_id: Option<Id<TradeId>>,
}

/// How the chosen strike stood at the signal, on its own chart of 2 minutes (REQ-UI-035). It judged
/// nothing. What the snapshot did not hold is `null`.
#[derive(Debug, Serialize, TS)]
pub struct StrikeReadings {
    pub ema_8: Option<Text<Reading>>,
    pub ema_21: Option<Text<Reading>>,
    pub ema_50: Option<Text<Reading>>,
    pub sma_18: Option<Text<Reading>>,
    pub moxy_bullish: Option<bool>,
    pub moxy_up: Option<bool>,
    pub moxy_above_zero: Option<bool>,
    pub heikin_ashi: Option<HeikinAshiCount>,
    // All completed bars that its chart had.
    pub bars: Option<u32>,
}

/// The last Heikin-Ashi bars: `green` of `of` closed above their open.
#[derive(Debug, Serialize, TS)]
pub struct HeikinAshiCount {
    pub green: u32,
    pub of: u32,
}

/// What the market looked like when an entry was decided, as its record has it. What was not known
/// then is `null`.
#[derive(Debug, Serialize, TS)]
pub struct DecisionMarket {
    // With milliseconds.
    pub at: String,
    // The last price of the instrument, and the listed strike nearest to it.
    pub underlying: Option<Text<Px>>,
    pub atm_strike: Option<Text<Px>>,
    // Of the contract.
    pub bid: Option<Text<Px>>,
    pub ask: Option<Text<Px>>,
    pub greeks: Option<EntryGreeks>,
    pub vix: Option<Text<Px>>,
    pub atm_iv: Option<Text<Reading>>,
    // From 0 to 100.
    pub iv_rank: Option<Text<Reading>>,
    // In the unit of the price.
    pub expected_move: Option<Text<Reading>>,
    pub put_call: Option<Text<Reading>>,
    // In USD for a move of 1 %.
    pub net_gex: Option<Text<Reading>>,
    pub max_pain: Option<Text<Px>>,
}

#[derive(Debug, Serialize, TS)]
pub struct EntryGreeks {
    pub delta: Option<Text<Reading>>,
    pub gamma: Option<Text<Reading>>,
    pub theta: Option<Text<Reading>>,
    pub vega: Option<Text<Reading>>,
    pub iv: Option<Text<Reading>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DecisionOutcome {
    Approved,
    NoTrade,
    Suppressed,
}

impl DecisionOutcome {
    /// Its word in the tables, which is that of the contract.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Approved => "APPROVED",
            Self::NoTrade => "NO_TRADE",
            Self::Suppressed => "SUPPRESSED",
        }
    }
}

/// The gate at which a decision ended without a trade, and why.
#[derive(Debug, Serialize, TS)]
pub struct EndedBy {
    // `null` when it ended before the first gate: the strategy had the same signal before.
    pub gate: Option<Word<Gate>>,
    pub reason_code: Text<ReasonCode>,
    pub message: String,
}

/// The request of `decisions.get`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct DecisionRequest {
    pub decision_id: Id<DecisionId>,
}

#[derive(Debug, Serialize, TS)]
pub struct DecisionDetail {
    #[serde(flatten)]
    pub row: DecisionRow,
    // The conditions of the scanner. Empty for an order of the owner.
    pub signal: Vec<JudgedNode>,
    // In the order in which they were judged. One that is not here was not reached.
    pub gates: Vec<JudgedGate>,
    // `null` when it ended before a strategy had a proposal.
    pub market: Option<DecisionMarket>,
    pub trace: Vec<TracedStage>,
}

#[derive(Debug, Serialize, TS)]
pub struct JudgedGate {
    pub gate: Word<Gate>,
    pub verdict: GateVerdict,
    // What it compared.
    #[ts(type = "Record<string, unknown>")]
    pub values: Map<String, Value>,
    // Of "Only if" and of Confirm. Empty for every other gate.
    pub conditions: Vec<JudgedNode>,
}

/// The result at one place of a condition tree. The groups are here because NOT turns the result of
/// what stands in it. The path of the tree itself is empty.
#[derive(Debug, Serialize, TS)]
#[serde(untagged)]
pub enum JudgedNode {
    Group(JudgedGroup),
    Condition(JudgedCondition),
}

#[derive(Debug, Serialize, TS)]
pub struct JudgedGroup {
    pub path: Vec<u16>,
    pub group: Word<GroupKind>,
    pub result: ConditionOutcome,
}

#[derive(Debug, Serialize, TS)]
pub struct JudgedCondition {
    #[serde(flatten)]
    pub condition: ConditionResult,
    // What it compared.
    #[ts(type = "Record<string, unknown>")]
    pub values: Map<String, Value>,
}

/// One stage of the way from the quote to the order (REQ-PERF-005).
#[derive(Debug, Serialize, TS)]
pub struct TracedStage {
    pub stage: Word<Stage>,
    // Since the stage before it. `null` for the first.
    pub took_us: Option<u64>,
}

pub(crate) fn declarations(cfg: &Config) -> Vec<String> {
    vec![
        ConfigSchema::decl(cfg),
        ConfigField::decl(cfg),
        FieldLevel::decl(cfg),
        FieldType::decl(cfg),
        FieldChoice::decl(cfg),
        FieldScope::decl(cfg),
        FieldActivation::decl(cfg),
        FieldWidget::decl(cfg),
        ConfigValidate::decl(cfg),
        CheckDraft::decl(cfg),
        CheckRollback::decl(cfg),
        ConfigChecked::decl(cfg),
        CheckedField::decl(cfg),
        TakesEffect::decl(cfg),
        ReauthFor::decl(cfg),
        CheckedStrategy::decl(cfg),
        ConfigRollback::decl(cfg),
        ConfigImport::decl(cfg),
        ConfigBundle::decl(cfg),
        ConfigVersions::decl(cfg),
        ConfigVersion::decl(cfg),
        ConfigVersionCause::decl(cfg),
        ChangedField::decl(cfg),
        DefinitionKind::decl(cfg),
        DefinitionsRequest::decl(cfg),
        Definitions::decl(cfg),
        DefinitionRow::decl(cfg),
        DefinitionProblem::decl(cfg),
        DefinitionRequest::decl(cfg),
        DefinitionDetail::decl(cfg),
        AppliedVersion::decl(cfg),
        DefinitionCause::decl(cfg),
        LifecycleStep::decl(cfg),
        LifecycleEvent::decl(cfg),
        DefinitionBody::decl(cfg),
        ScannerBody::decl(cfg),
        StrategyBody::decl(cfg),
        StrategyDirection::decl(cfg),
        OnlyIf::decl(cfg),
        RuleGate::decl(cfg),
        GatePreset::decl(cfg),
        VogRules::decl(cfg),
        ConditionGroup::decl(cfg),
        ConditionNode::decl(cfg),
        Condition::decl(cfg),
        ConditionValue::decl(cfg),
        StudioCatalogue::decl(cfg),
        CatalogueRule::decl(cfg),
        CatalogueParam::decl(cfg),
        CatalogueParamType::decl(cfg),
        CatalogueOption::decl(cfg),
        CatalogueInput::decl(cfg),
        CatalogueRelation::decl(cfg),
        GatePresets::decl(cfg),
        OnlyIfPresets::decl(cfg),
        PresetConditions::decl(cfg),
        StudioTemplates::decl(cfg),
        StudioTemplate::decl(cfg),
        StudioCreate::decl(cfg),
        CreateFromTemplate::decl(cfg),
        CreateBlank::decl(cfg),
        StudioCreated::decl(cfg),
        StudioSaveDraft::decl(cfg),
        StudioRename::decl(cfg),
        StudioValidate::decl(cfg),
        StudioApply::decl(cfg),
        StudioSwitch::decl(cfg),
        StudioRestore::decl(cfg),
        ArchiveImpact::decl(cfg),
        ReferringStrategy::decl(cfg),
        OpenWork::decl(cfg),
        HistoryKept::decl(cfg),
        StudioPreviewed::decl(cfg),
        PreviewEngine::decl(cfg),
        PreviewCount::decl(cfg),
        PreviewCountKey::decl(cfg),
        PreviewStep::decl(cfg),
        PreviewSample::decl(cfg),
        PreviewOutcome::decl(cfg),
        PreviewGate::decl(cfg),
        PreviewGateName::decl(cfg),
        GateVerdict::decl(cfg),
        ConditionResult::decl(cfg),
        ConditionOutcome::decl(cfg),
        PreviewSkipped::decl(cfg),
        ConditionTally::decl(cfg),
        StudioChange::decl(cfg),
        StudioOutcome::decl(cfg),
        DefinitionStanding::decl(cfg),
        SlotUse::decl(cfg),
        EvaluatedDefinition::decl(cfg),
        Scanners::decl(cfg),
        ScannerRow::decl(cfg),
        ScannersChange::decl(cfg),
        TapeRequest::decl(cfg),
        SignalTape::decl(cfg),
        TapeRow::decl(cfg),
        TapeDecision::decl(cfg),
        DecisionsRequest::decl(cfg),
        Decisions::decl(cfg),
        DecisionRow::decl(cfg),
        StrikeReadings::decl(cfg),
        HeikinAshiCount::decl(cfg),
        DecisionMarket::decl(cfg),
        EntryGreeks::decl(cfg),
        DecisionOutcome::decl(cfg),
        EndedBy::decl(cfg),
        DecisionRequest::decl(cfg),
        DecisionDetail::decl(cfg),
        JudgedGate::decl(cfg),
        JudgedNode::decl(cfg),
        JudgedGroup::decl(cfg),
        JudgedCondition::decl(cfg),
        TracedStage::decl(cfg),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::typescript_config;
    use intellect_core::id::CommandId;
    use intellect_core::reason::EvidenceValue;
    use serde::de::DeserializeOwned;
    use serde_json::{Value, from_value, json, to_value};
    use std::fmt::Debug;
    use std::str::FromStr;

    const CONTRACT: &str = include_str!("../../../../docs/spec/interface/19-ui-contract.md");
    const MANIFEST: &str = include_str!("../../../../docs/spec/interface/18-config-manifest.md");
    const RULES: &str = include_str!("../../../../docs/spec/trading/12-rules-and-signals.md");
    const STORAGE: &str = include_str!("../../../../docs/spec/data/10-storage.md");
    const UUID: &str = "019b76da-a87b-7f5a-875c-a9ea93f1edc5";
    const CALL: &str = "SPXW:SPX:20261112:5900:C";
    const AT: &str = "2026-11-12T10:31:00-05:00";

    fn text<T: FromStr<Err: Debug>>(text: &str) -> Text<T> {
        Text(text.parse().unwrap())
    }

    fn some<T: FromStr<Err: Debug>>(value: &str) -> Option<Text<T>> {
        Some(text(value))
    }

    fn at() -> String {
        AT.to_owned()
    }

    fn accepted() -> Accepted {
        let bytes = 0x019b_76da_a87b_7f5a_875c_a9ea_93f1_edc5_u128.to_be_bytes();
        let command_id = CommandId::from_bytes(bytes).unwrap();
        Accepted { command_id }
    }

    /// The first object after `marker` in 19. An ellipsis without quotes stands for a text there,
    /// or for further items of a list.
    fn example(marker: &str) -> Value {
        let (_, after) = CONTRACT.split_once(marker).unwrap();
        let object = &after[after.find('{').unwrap()..];
        let object = object.replace(",…]", "]").replace(":…", ":\"…\"");
        let mut values = serde_json::Deserializer::from_str(&object).into_iter();
        values.next().unwrap().unwrap()
    }

    /// `example` with more fields.
    fn with(mut example: Value, more: Value) -> Value {
        let more = more.as_object().unwrap().clone();
        example.as_object_mut().unwrap().extend(more);
        example
    }

    /// Every value of the example stands in `written` under the same name.
    fn holds(written: impl Serialize, example: &Value) {
        let written = to_value(written).unwrap();
        for (key, value) in example.as_object().unwrap() {
            assert_eq!(&written[key], value, "{key}");
        }
    }

    /// The names of all fields, those inside of others with their way to them.
    fn names(value: &Value, way: &str, all: &mut Vec<String>) {
        match value {
            Value::Object(fields) => {
                for (key, value) in fields {
                    all.push(format!("{way}{key}"));
                    names(value, &format!("{way}{key}."), all);
                }
            }
            Value::Array(items) => {
                for item in items {
                    names(item, way, all);
                }
            }
            _ => {}
        }
        all.sort();
        all.dedup();
    }

    fn problem<T: DeserializeOwned + Debug>(body: Value) -> String {
        from_value::<T>(body).unwrap_err().to_string()
    }

    /// The body is read. Without any of `fields`, or with one that is not known, it is refused, and
    /// the refusal names the field.
    fn reads_only<T: DeserializeOwned + Debug>(body: Value, fields: &[&str]) -> T {
        for field in fields {
            let mut without = body.clone();
            without.as_object_mut().unwrap().remove(*field).unwrap();
            let problem = problem::<T>(without);
            let names_it = problem.contains(&format!("`{field}`"));
            assert!(
                problem.starts_with("missing field ") && names_it,
                "without {field}: {problem}"
            );
        }
        let more = problem::<T>(with(body.clone(), json!({"force": true})));
        assert!(more.starts_with("unknown field `force`"), "{more}");
        from_value(body).unwrap()
    }

    /// The union of a closed list in TypeScript.
    fn union<T: TS>() -> String {
        T::inline(&typescript_config())
    }

    fn union_of<'a>(words: impl Iterator<Item = &'a str>) -> String {
        let words: Vec<_> = words.map(|word| format!("\"{word}\"")).collect();
        words.join(" | ")
    }

    /// The code spans of the row `key` of a table, behind its first cell.
    fn spans_of_row(document: &'static str, key: &str) -> impl Iterator<Item = &'static str> {
        let (_, row) = document.split_once(&format!("\n| `{key}` | ")).unwrap();
        row.lines().next().unwrap().split('`').skip(1).step_by(2)
    }

    #[test]
    fn t_api_064_a_setting_has_every_key_of_the_entry_format_in_its_words() {
        let unset = config::SettingValue::Unset;
        let field = ConfigField {
            id: "shield.rapid.hard_stop_pct".to_owned(),
            entry: "shield.{shield}.hard_stop_pct".to_owned(),
            items: vec!["rapid".to_owned()],
            section: "Shields".to_owned(),
            label: "Hard stop".to_owned(),
            help: "Sells at this loss.".to_owned(),
            level: FieldLevel::Basic,
            unit: Some("%".to_owned()),
            factor: some("100"),
            field_type: FieldType::Pct,
            min: config::SettingValue::Pct("0.01".parse().unwrap()),
            max: unset,
            default: config::SettingValue::Pct("0.2".parse().unwrap()),
            choices: vec![FieldChoice {
                value: "a".to_owned(),
                label: "A".to_owned(),
            }],
            zone: Some("owner.timezone".to_owned()),
            scope: FieldScope::Global,
            activation: FieldActivation::NextTrade,
            ui_widget: FieldWidget::Percent,
        };
        let schema = ConfigSchema {
            fields: vec![field],
            labels: [("HALTED".to_owned(), "Nothing opens.".to_owned())].into(),
        };
        let expected = json!({
            "fields": [{
                "id": "shield.rapid.hard_stop_pct", "entry": "shield.{shield}.hard_stop_pct",
                "items": ["rapid"], "section": "Shields", "label": "Hard stop",
                "help": "Sells at this loss.", "level": "basic", "unit": "%", "factor": "100.00",
                "type": "pct", "min": "0.01", "max": null, "default": "0.20",
                "choices": [{"value": "a", "label": "A"}], "zone": "owner.timezone",
                "scope": "global", "activation": "NEXT_TRADE", "ui_widget": "percent",
            }],
            "labels": {"HALTED": "Nothing opens."},
        });
        let written = to_value(schema).unwrap();
        assert_eq!(written, expected);

        let (_, format) = MANIFEST.split_once("\n## Manifest entry format\n").unwrap();
        let rows = format.lines().skip_while(|line| !line.starts_with("| `"));
        let rows = rows.take_while(|line| line.starts_with('|'));
        let keys = rows.map(|row| row.split('|').nth(1).unwrap());
        let keys: Vec<_> = keys
            .flat_map(|cell| cell.split('`').skip(1).step_by(2))
            .collect();
        assert_eq!(keys.len(), 15);
        for key in keys.into_iter().filter(|key| *key != "affects_open_trades") {
            assert!(written["fields"][0].get(key).is_some(), "{key}");
        }
        let level = "`basic` or `advanced`";
        assert!(format.contains(level) && union::<FieldLevel>() == r#""basic" | "advanced""#);
        for (key, written) in [
            ("type", union::<FieldType>()),
            ("scope", union::<FieldScope>()),
            ("activation", union::<FieldActivation>()),
            ("ui_widget", union::<FieldWidget>()),
        ] {
            assert_eq!(written, union_of(spans_of_row(MANIFEST, key)), "{key}");
        }
    }

    #[test]
    fn t_api_067_a_draft_or_an_earlier_version_is_checked_and_never_both() {
        let (_, check) = CONTRACT
            .split_once("\n### Config check (ADR-0047)\n")
            .unwrap();
        let examples = check.split("It takes `").nth(1).unwrap();
        let mut examples = examples.split('`').step_by(2);
        let mut next = || serde_json::from_str::<Value>(examples.next().unwrap()).unwrap();
        let (draft, rollback) = (next(), next());
        let read: ConfigValidate = reads_only(draft.clone(), &["draft_hash"]);
        assert!(matches!(read, ConfigValidate::Draft(draft) if draft.draft_hash == "9f1c…"));
        let read: ConfigValidate = reads_only(rollback.clone(), &["rollback_to", "values"]);
        let ConfigValidate::Rollback(read) = read else {
            panic!("not a rollback");
        };
        assert_eq!((read.rollback_to, read.values.len()), (41, 0));
        let more = |example: &Value, more: Value| with(example.clone(), more);
        let both = more(&draft, rollback.clone());
        let as_a_text = more(&rollback, json!({"rollback_to": "41"}));
        for (body, expected) in [
            (json!({}), "missing field `draft_hash` or `rollback_to`"),
            (both, "unknown field `rollback_to`"),
            (json!({"draft_hash": 5}), "`draft_hash`: invalid type"),
            (as_a_text, "`rollback_to`: invalid type"),
            (more(&rollback, json!({"values": {"a": 1.5}})), "`values`: "),
        ] {
            let problem = problem::<ConfigValidate>(body);
            assert!(problem.starts_with(expected), "{problem}");
        }
    }

    #[test]
    fn t_api_067_a_check_says_what_would_change_when_and_what_needs_the_password() {
        let money = |amount| {
            let money = intellect_core::num::Money::parse(amount, "USD").unwrap();
            config::SettingValue::Money(money)
        };
        let checked = ConfigChecked {
            accepted: accepted(),
            base: 44,
            draft_hash: Some("9f1c…".to_owned()),
            valid: true,
            fields: vec![
                CheckedField {
                    field: "risk.max_daily_loss_owner".to_owned(),
                    old: money("1000"),
                    new: SettingValue::Text("1500.00".to_owned()),
                    problem: None,
                    takes_effect: Some(TakesEffect::Now),
                    reauth: Some(ReauthFor::RaisesRiskLimit),
                },
                CheckedField {
                    field: "market.option_bar_sessions".to_owned(),
                    old: config::SettingValue::Int(5),
                    new: SettingValue::Int(7),
                    problem: None,
                    takes_effect: Some(TakesEffect::Restart),
                    reauth: None,
                },
            ],
            left_out: vec![],
            strategies: vec![CheckedStrategy {
                id: text("st_m2x9d1ab"),
                version: 3,
                refused: None,
                reauth: None,
            }],
        };
        let answer = example("`{ \"rollback_to\": 41, \"values\": {} }`, and answers:");
        let expected = with(answer, json!({"command_id": UUID}));
        assert_eq!(to_value(checked).unwrap(), expected);

        let stays_out = to_value(CheckedStrategy {
            id: text("st_m2x9d1ab"),
            version: 3,
            refused: Some(Text(ReasonCode::UnknownId)),
            reauth: Some(ReauthFor::AutomaticBuyback),
        });
        let expected = json!({"id": "st_m2x9d1ab", "version": 3,
                              "refused": "UNKNOWN_ID", "reauth": "AUTOMATIC_BUYBACK"});
        assert_eq!(stays_out.unwrap(), expected);
        let words = ["NOW", "NEXT_TRADE", "NEXT_FLAT", "RESTART"];
        assert_eq!(union::<TakesEffect>(), union_of(words.into_iter()));
    }

    #[test]
    fn t_api_069_a_rollback_names_the_version_the_owner_compared_with() {
        let body = example("`COMMAND config.rollback` `");
        let fields = ["version", "values", "base"];
        let read: ConfigRollback = reads_only(body.clone(), &fields);
        assert_eq!((read.version, read.base), (41, 44));
        assert!(read.reauth.is_none());
        let confirmed = with(body, json!({"reauth": {"password": "p"}}));
        let read: ConfigRollback = from_value(confirmed).unwrap();
        assert!(read.reauth.is_some());
    }

    #[test]
    fn t_api_071_a_bundle_is_one_text_in_both_directions() {
        let written = to_value(ConfigBundle {
            bundle: "the text".to_owned(),
        });
        assert_eq!(written.unwrap(), json!({"bundle": "the text"}));
        let body = example("`COMMAND config.import` `");
        let read: ConfigImport = reads_only(body, &["bundle", "values"]);
        assert_eq!((&*read.bundle, read.values.len()), ("…", 0));
    }

    #[test]
    fn t_api_070_a_version_says_what_it_changed_and_why() {
        let versions = ConfigVersions {
            versions: vec![ConfigVersion {
                version: 44,
                cause: ConfigVersionCause::Update,
                applied_ts_ns: TsNs(7),
                applied: at(),
                changes: vec![ChangedField {
                    field: "backups.keep".to_owned(),
                    old: SettingValue::Int(120),
                    new: SettingValue::Int(90),
                    reason: Some("120 is outside the bounds 3 to 90".to_owned()),
                }],
            }],
        };
        let expected = json!({"versions": [{
            "version": 44, "cause": "UPDATE", "applied_ts_ns": 7, "applied": AT,
            "changes": [{"field": "backups.keep", "old": 120, "new": 90,
                         "reason": "120 is outside the bounds 3 to 90"}],
        }]});
        assert_eq!(to_value(versions).unwrap(), expected);

        let (_, causes) = STORAGE.split_once("The cause is ").unwrap();
        let (causes, _) = causes.split_once('|').unwrap();
        let causes = causes.split('`').skip(1).step_by(2);
        assert_eq!(union::<ConfigVersionCause>(), union_of(causes));
        let causes = spans_of_row(RULES, "cause");
        assert_eq!(union::<DefinitionCause>(), union_of(causes));
    }

    fn scanner_body() -> Value {
        example("the catalogue names every `type`):")
    }

    fn strategy_body() -> Value {
        example("(the lane fields of 12 §4, with ids):")
    }

    #[test]
    fn a_body_is_read_and_written_as_19_shows_it() {
        let read: DefinitionBody =
            reads_only(scanner_body(), &["kind", "name", "catalogue_version"]);
        holds(&read, &scanner_body());
        let DefinitionBody::Scanner(scanner) = read else {
            panic!("not a scanner");
        };
        assert_eq!(scanner.cooldown_seconds, None);
        let group = scanner.condition.unwrap();
        let ConditionNode::Condition(cross) = &group.members[0] else {
            panic!("not a condition");
        };
        assert_eq!(
            (&*cross.rule_type, &*cross.look_at, cross.time_frame),
            ("ema_cross", "SPX", Word(TimeFrame::Min5))
        );
        assert_eq!(cross.params["fast"], ConditionValue::Int(8));
        let above = ConditionValue::Text("above".to_owned());
        assert_eq!(cross.params["direction"], above);
        assert_eq!(cross.params.len(), 3);

        let fields = [
            "kind",
            "name",
            "catalogue_version",
            "scanner_ids",
            "trade_windows",
            "vog",
        ];
        let read: DefinitionBody = reads_only(strategy_body(), &fields);
        let written = to_value(&read).unwrap();
        let mut expected = strategy_body();
        expected["vog"] = json!({"bypass": null, "min_bars": null, "max_last_bar_age_min": null,
                                 "fresh_bars": null, "no_go_cooldown_s": null});
        holds(&read, &expected);
        assert_eq!(from_value::<DefinitionBody>(written).unwrap(), read);
    }

    /// The fields that 18 has of a definition, by their names in a body.
    #[test]
    fn a_body_has_a_place_for_every_field_of_18() {
        let gate = json!({"preset": "OFF", "condition": null});
        let scanner = json!({
            "kind": "SCANNER", "name": "a", "catalogue_version": 7, "instrument": "SPX",
            "direction": "PUT", "cooldown_seconds": 60, "price_min": "2.50", "price_max": "5.00",
            "delta_min": "0.10", "delta_max": "0.70", "condition": {"group": "ANY", "members": []},
        });
        let strategy = json!({
            "kind": "STRATEGY", "name": "b", "catalogue_version": 7, "scanner_ids": [],
            "direction": "BOTH", "instrument": "SPX", "target_delta": "0.30",
            "strike_from_signal": true, "shield": "RAPID", "target_pct": "0.25",
            "target_pct_by_instrument": {"SPX": "0.20"}, "target_pct_by_vix": {"from_25": "0.30"},
            "wealth_plan": "WM2310K", "per_trade_risk_pct": "0.50", "time_zone": "America/New_York",
            "trade_windows": ["open+5-close-30"], "cooldown_minutes": 15, "max_concurrent": 1,
            "only_if": {"call": gate, "put": null},
            "confirm": {"preset": "CUSTOM", "condition": {"group": "NOT", "members": []}},
            "vog": {"bypass": false, "min_bars": 200, "max_last_bar_age_min": 10, "fresh_bars": 8,
                    "no_go_cooldown_s": 300},
            "entry_price_basis": "MID", "entry_discount_pct": "0.00", "order_timeout_s": 300,
            "hold_to_cash_settlement": false,
        });
        for body in [&scanner, &strategy] {
            let read: DefinitionBody = from_value(body.clone()).unwrap();
            assert_eq!(&to_value(read).unwrap(), body);
        }

        let rows = MANIFEST.lines().filter_map(|line| line.strip_prefix("| `"));
        let ids = rows.map(|row| row.split('`').next().unwrap());
        let mut found = 0;
        for id in ids {
            let mut parts = id.split('.');
            let body = match (parts.next(), parts.next()) {
                (Some("scanner" | "oss"), Some("{scanner}")) => &scanner,
                (Some("lane"), Some("{lane}")) => &strategy,
                _ => continue,
            };
            let name = match parts.next().unwrap() {
                // The state of the definition says it.
                "enabled" => continue,
                "conditions" => "condition",
                name => name,
            };
            found += 1;
            let value = body.get(name).unwrap_or_else(|| panic!("{id}"));
            if let Some(inner) = parts.next().filter(|inner| !inner.starts_with('{')) {
                assert!(value.get(inner).is_some(), "{id}");
            }
        }
        assert_eq!(found, 33);
    }

    #[test]
    fn a_condition_stands_in_groups_as_deep_as_it_is_written() {
        let condition = json!({"type": "moxy_zero", "look_at": "OPTION_STRIKE", "time_frame": "2m",
                               "level": "-0.5"});
        let inner = json!({"group": "ALL", "members": [condition]});
        let tree = json!({"group": "NOT", "members": [inner, condition]});
        let read: ConditionGroup = reads_only(tree.clone(), &["group", "members"]);
        assert_eq!(to_value(read).unwrap(), tree);
    }

    #[test]
    fn a_refused_condition_names_its_field_however_deep_it_stands() {
        let save = |node: Value| {
            let group = |node| json!({"group": "ALL", "members": [node]});
            let condition = json!({"condition": group(group(group(node)))});
            json!({"id": "sc_7f3k2q4m", "base_version": null,
                   "body": with(scanner_body(), condition)})
        };
        let other = |field: &str, value: Value| {
            let mut node = json!({"type": "moxy_zero", "look_at": "SPX", "time_frame": "2m"});
            node[field] = value;
            node
        };
        assert!(from_value::<StudioSaveDraft>(save(other("level", json!(3)))).is_ok());
        let not_a_parameter = "`level`: neither a whole number nor a text";
        for (node, expected) in [
            (other("level", json!(0.5)), not_a_parameter),
            (other("level", json!(null)), not_a_parameter),
            (other("level", json!(true)), not_a_parameter),
            (other("members", json!([])), "`members`: neither"),
            (
                other("time_frame", json!("3m")),
                "`time_frame`: unknown variant `3m`",
            ),
            (other("look_at", json!(5)), "`look_at`: invalid type"),
            (json!({"type": "moxy_zero"}), "missing field `look_at`"),
            (json!({"look_at": "SPX"}), "missing field `type` or `group`"),
            (json!({"group": "ALL"}), "missing field `members`"),
            (
                json!({"group": "NONE", "members": []}),
                "`group`: unknown variant `NONE`",
            ),
            (
                json!({"group": "ALL", "members": [], "level": 3}),
                "unknown field `level`",
            ),
            // serde would read a list as the fields in their order.
            (json!(["ALL", []]), "invalid type: sequence"),
        ] {
            let problem = problem::<StudioSaveDraft>(save(node));
            let expected = format!("`members`: `members`: {expected}");
            assert!(problem.starts_with(&expected), "{problem}");
        }
    }

    #[test]
    fn t_api_098_the_catalogue_stands_in_typescript_as_core_writes_it() {
        let param = |name: &str, value_type| CatalogueParam {
            name: name.to_owned(),
            label: "Name".to_owned(),
            value_type,
        };
        let rule = to_value(CatalogueRule {
            rule_type: "ema_cross".to_owned(),
            label: "EMA cross".to_owned(),
            family: "EMA, SMA, Hull, VWAP".to_owned(),
            sentence: "EMA {fast} crosses {direction}".to_owned(),
            params: vec![
                param(
                    "fast",
                    CatalogueParamType::Int {
                        min: 2,
                        max: 200,
                        default: 8,
                    },
                ),
                param(
                    "level",
                    CatalogueParamType::Decimal {
                        min: text("-1"),
                        max: text("2.5"),
                        default: text("0.125"),
                    },
                ),
                param(
                    "direction",
                    CatalogueParamType::Choice {
                        options: vec![CatalogueOption {
                            key: "any".to_owned(),
                            text: "either direction".to_owned(),
                        }],
                        default: "any".to_owned(),
                    },
                ),
            ],
            inputs: ["SPX", "OPTION_STRIKE"]
                .map(|look_at| CatalogueInput {
                    look_at: look_at.to_owned(),
                    time_frames: vec![Word(TimeFrame::Min2)],
                })
                .into(),
            relations: vec![CatalogueRelation {
                relation: Word(Relation::CrossesAbove),
                at_equality: Word(AtEquality::OldSide),
            }],
            warmup_bars: 22,
            semantics: "What it does.".to_owned(),
            since: 1,
        });
        let rule = rule.unwrap();
        let of_core: Primitive = from_value(rule.clone()).unwrap();
        let group = || ConditionGroup {
            group: Word(GroupKind::All),
            members: vec![],
        };
        let preset = || PresetConditions {
            standard: group(),
            strict: group(),
        };
        let written = to_value(StudioCatalogue {
            version: 7,
            rules: vec![of_core],
            presets: GatePresets {
                only_if: OnlyIfPresets {
                    call: preset(),
                    put: preset(),
                },
                confirm: preset(),
            },
        });
        let group = json!({"group": "ALL", "members": []});
        let preset = json!({"standard": group, "strict": group});
        let expected = json!({
            "version": 7, "rules": [rule],
            "presets": {"only_if": {"call": preset, "put": preset}, "confirm": preset},
        });
        assert_eq!(written.unwrap(), expected);
    }

    #[test]
    fn t_api_179_a_template_says_what_it_needs() {
        let templates = StudioTemplates {
            templates: vec![StudioTemplate {
                template: "spx_oss_2m".to_owned(),
                kind: DefinitionKind::Strategy,
                name: "…".to_owned(),
                reads: vec![text("SPX")],
                listens_to: ["spx_oss_call_2m", "spx_oss_put_2m"]
                    .map(str::to_owned)
                    .into(),
                definition: None,
            }],
        };
        let expected = example("`QUERY studio.templates` →");
        assert_eq!(to_value(templates).unwrap(), expected);
    }

    #[test]
    fn t_api_101_a_draft_is_made_from_a_template_or_blank_with_a_name() {
        let template = example("`COMMAND studio.create ");
        let read: StudioCreate = reads_only(template.clone(), &["template"]);
        assert!(matches!(read, StudioCreate::Template(from) if from.template == "spx_oss_2m"));
        let blank = json!({"kind": "SCANNER", "name": "My scanner"});
        let read: StudioCreate = reads_only(blank.clone(), &["kind", "name"]);
        assert!(
            matches!(read, StudioCreate::Blank(CreateBlank { kind: DefinitionKind::Scanner, name })
                if name == "My scanner")
        );
        for (body, expected) in [
            (json!({}), "missing field `template` or `kind`"),
            (with(template, blank.clone()), "unknown field `kind`"),
            (json!({"template": null}), "`template`: invalid type: null"),
            (
                with(blank, json!({"kind": "ALERT"})),
                "`kind`: unknown variant `ALERT`",
            ),
        ] {
            let problem = problem::<StudioCreate>(body);
            assert!(problem.starts_with(expected), "{problem}");
        }
        let created = StudioCreated {
            accepted: accepted(),
            id: "sc_7f3k2q4m".to_owned(),
        };
        let expected = json!({"command_id": UUID, "id": "sc_7f3k2q4m"});
        assert_eq!(to_value(created).unwrap(), expected);
    }

    /// 19 shows the fields beside the `id`.
    #[test]
    fn every_command_on_a_definition_names_it_by_its_id() {
        let id = || json!({"id": "st_m2x9d1ab"});
        let read: DefinitionRequest = reads_only(id(), &["id"]);
        assert_eq!(read.id, "st_m2x9d1ab");

        let body = with(id(), json!({"base_version": 2, "body": strategy_body()}));
        let read: StudioSaveDraft = reads_only(body.clone(), &["id", "body"]);
        assert_eq!((&*read.id, read.base_version), ("st_m2x9d1ab", Some(2)));
        assert!(matches!(read.body, DefinitionBody::Strategy(_)));
        let first = with(body, json!({"base_version": null}));
        let read: StudioSaveDraft = from_value(first).unwrap();
        assert_eq!(read.base_version, None);

        let body = with(example("`COMMAND studio.rename "), id());
        let read: StudioRename = reads_only(body, &["id", "name"]);
        assert_eq!((&*read.id, &*read.name), ("st_m2x9d1ab", "My SPX scalper"));

        let body = with(example("`COMMAND studio.validate "), id());
        let read: StudioValidate = reads_only(body, &["id", "draft_version"]);
        assert_eq!((&*read.id, read.draft_version), ("st_m2x9d1ab", 4));

        let body = with(example("`COMMAND studio.apply "), id());
        let read: StudioApply = reads_only(body, &["id", "draft_hash"]);
        assert_eq!((&*read.id, &*read.draft_hash), ("st_m2x9d1ab", "9f1c…"));
        assert_eq!(read.base_version, Some(2));

        let body = with(id(), json!({"version": 3}));
        let read: StudioSwitch = reads_only(body, &["id", "version"]);
        assert_eq!((&*read.id, read.version), ("st_m2x9d1ab", 3));

        // Without the password the shape is right, and the refusal is `REAUTH_REQUIRED`.
        let read: StudioRestore = reads_only(id(), &["id"]);
        assert_eq!((&*read.id, read.reauth.is_none()), ("st_m2x9d1ab", true));
        let confirmed = with(id(), json!({"reauth": {"password": "p"}}));
        let read: StudioRestore = reads_only(confirmed, &["id"]);
        assert!(read.reauth.is_some());
    }

    #[test]
    fn t_api_110_an_archive_says_what_it_would_affect() {
        let impact = ArchiveImpact {
            id: "sc_7f3k2q4m".to_owned(),
            kind: DefinitionKind::Scanner,
            state: Word(DefinitionState::Active),
            version: 4,
            referenced_by: vec![ReferringStrategy {
                id: text("st_m2x9d1ab"),
                name: "SPX momentum calls".to_owned(),
                state: Word(DefinitionState::Active),
                in_force_version: 3,
            }],
            alert_routes: vec!["trade.signal".to_owned()],
            open: OpenWork {
                open_trades: 0,
                working_orders: 0,
            },
            history_kept: HistoryKept {
                decisions: 412,
                trades: 9,
                versions: 4,
            },
        };
        let expected = example("`QUERY studio.archive_impact` →");
        assert_eq!(to_value(impact).unwrap(), expected);
    }

    fn result(result: ConditionOutcome, reason: Option<&str>) -> ConditionResult {
        ConditionResult {
            path: vec![0],
            on: LookAt::OptionStrike,
            frame: Word(TimeFrame::Min2),
            rule_type: "ema_cross".to_owned(),
            result,
            reason: reason.map(str::to_owned),
        }
    }

    #[test]
    fn t_api_106_a_preview_has_exactly_the_fields_of_19() {
        let written = to_value(StudioPreviewed {
            accepted: accepted(),
            engine: PreviewEngine::Replay,
            label: "SIMULATED · …".to_owned(),
            kind: DefinitionKind::Scanner,
            draft_hash: "9f1c…".to_owned(),
            sessions: 5,
            synthetic_sessions: 1,
            from: at(),
            to: at(),
            counts: vec![PreviewCount {
                key: PreviewCountKey::Step(PreviewStep::Moments),
                count: 815,
            }],
            samples: vec![PreviewSample {
                at: at(),
                outcome: PreviewOutcome::OnlyIfSkipped,
                scanner: text("sc_7f3k2q4m"),
                contract: some(CALL),
                strike: some("5900"),
                premium: some("4.25"),
                gates: vec![PreviewGate {
                    name: PreviewGateName::OnlyIf,
                    verdict: GateVerdict::Skip,
                    recorded: vec![result(ConditionOutcome::Skip, Some("CODE: text"))],
                    note: Some("bars:150/200".to_owned()),
                }],
            }],
            samples_total: 78,
            skipped: vec![PreviewSkipped {
                code: Word(SkipReason::InsufficientBars),
                count: 3,
            }],
            conditions: vec![ConditionTally {
                gate: PreviewGateName::Signal,
                path: vec![0],
                rule_type: "ema_cross".to_owned(),
                on: LookAt::OptionStrike,
                frame: Word(TimeFrame::Min2),
                pass: 14,
                fail: 615,
                skip: 0,
                not_evaluated: 0,
            }],
            notes: vec!["…".to_owned()],
        });
        let written = written.unwrap();
        let shown = example("→ accepted with the result:");
        let [mut of_19, mut of_the_type] = [Vec::new(), Vec::new()];
        names(
            &with(shown.clone(), json!({"command_id": UUID})),
            "",
            &mut of_19,
        );
        names(&written, "", &mut of_the_type);
        assert_eq!(of_19, of_the_type);
        for field in ["engine", "sessions", "counts", "samples_total", "skipped"] {
            assert_eq!(written[field], shown[field], "{field}");
        }
        let [sample, of_19] = [&written, &shown].map(|preview| &preview["samples"][0]);
        assert_eq!(sample["contract"], CALL);
        assert_eq!(sample["strike"], "5900.00");
        assert_eq!(sample["premium"], "4.25");
        assert_eq!(sample["gates"][0]["recorded"][0]["on"], "OPTION_STRIKE");
        let gate = &of_19["gates"][0];
        for (written, words) in [
            (union::<PreviewOutcome>(), &of_19["outcome"]),
            (union::<PreviewGateName>(), &gate["name"]),
            (union::<GateVerdict>(), &gate["verdict"]),
            (union::<ConditionOutcome>(), &gate["recorded"][0]["result"]),
            (union::<DefinitionKind>(), &shown["kind"]),
        ] {
            assert_eq!(written, union_of(words.as_str().unwrap().split('|')));
        }
        let mut tally = shown["conditions"][0].clone();
        tally["type"] = json!("ema_cross");
        tally["on"] = json!("OPTION_STRIKE");
        assert_eq!(written["conditions"][0], tally);
    }

    #[test]
    fn t_api_106_what_a_preview_counts_and_why_it_skips_are_the_closed_lists_of_19() {
        fn spans(text: &str) -> impl Iterator<Item = &str> {
            text.split('`').skip(1).step_by(2)
        }
        let (_, counts) = CONTRACT.split_once("\n`counts` for a scanner").unwrap();
        let (steps, skips) = counts
            .split_once(" and the number of signals that ended in each outcome.")
            .unwrap();
        assert_eq!(union::<PreviewStep>(), union_of(spans(steps)));
        let keys = PreviewCountKey::decl(&typescript_config());
        assert_eq!(keys, "type PreviewCountKey = PreviewStep | PreviewOutcome;");
        let outcome = PreviewCountKey::Outcome(PreviewOutcome::NoGoWait);
        assert_eq!(to_value(outcome).unwrap(), "NO_GO_WAIT");

        let (_, codes) = skips.split_once("a reason code, never PASS (").unwrap();
        let codes = codes.split_once(')').unwrap().0;
        // The evaluator of 12 §10 has one more: the draft names a condition that it does not know.
        assert!(RULES.contains("does not know the condition's type (`RULE_UNSUPPORTED`)"));
        let codes = spans(codes).chain(["RULE_UNSUPPORTED"]);
        assert_eq!(union::<Word<SkipReason>>(), union_of(codes));
    }

    fn standing(draft_version: Option<u32>) -> DefinitionStanding {
        DefinitionStanding {
            draft_version,
            live_approved: Some(false),
            open_trades: Some(2),
            reason_code: None,
        }
    }

    #[test]
    fn t_api_160_what_became_of_a_definition_has_the_shapes_of_19() {
        let change = |version, outcome| StudioChange {
            id: "st_m2x9d1ab".to_owned(),
            kind: DefinitionKind::Strategy,
            name: "SPX momentum calls".to_owned(),
            version,
            outcome,
        };
        let marker =
            "`COMMAND studio.validate {\"draft_version\": 4}` → accepted, then on `studio`:";
        let validated = StudioOutcome::Validated {
            draft_version: 4,
            warmup_bars: [("sc_7f3k2q4m".to_owned(), 34)].into(),
            slot_use: Some(SlotUse {
                current: 61,
                adds: 8,
                limit: 95,
            }),
            draft_hash: "9f1c…".to_owned(),
        };
        holds(change(3, validated), &example(marker));
        let evidence = [
            ("path", "condition.members[1].level"),
            ("allowed", "0–100"),
            ("got", "155"),
        ];
        let text = |text: &str| EvidenceValue::Text(text.to_owned());
        let evidence: Evidence = evidence
            .map(|(name, value)| (name.to_owned(), text(value)))
            .into();
        let rejected = StudioOutcome::Rejected {
            reason_code: Text(ReasonCode::UnknownId),
            evidence,
        };
        // The code of the example is not registered yet.
        let mut shown = example("draft_hash\":\"9f1c…\"}`\nor `");
        shown["reason_code"] = json!("UNKNOWN_ID");
        holds(change(3, rejected), &shown);
        let applied = StudioOutcome::Applied {
            config_version: 88,
            live_approved: Some(false),
        };
        let marker = "\"base_version\":2}` → accepted, then ";
        holds(change(3, applied), &example(marker));
        let restored = StudioOutcome::Draft(standing(Some(5)));
        let marker = "`COMMAND studio.restore` (re-authenticated) →";
        holds(change(5, restored), &example(marker));
        let marker = "`COMMAND studio.rename {\"name\":\"My SPX scalper\"}` →";
        let renamed = StudioOutcome::Renamed(standing(None));
        holds(change(3, renamed), &example(marker));

        let states = [
            StudioOutcome::Active,
            StudioOutcome::Paused,
            StudioOutcome::Archived,
        ];
        for (outcome, state) in states.into_iter().zip(["ACTIVE", "PAUSED", "ARCHIVED"]) {
            let written = to_value(change(3, outcome(standing(Some(4))))).unwrap();
            let expected = json!({
                "id": "st_m2x9d1ab", "kind": "STRATEGY", "name": "SPX momentum calls", "version": 3,
                "state": state, "draft_version": 4, "live_approved": false, "open_trades": 2,
                "reason_code": null,
            });
            assert_eq!(written, expected);
        }
        let waits = DefinitionStanding {
            reason_code: Some(Text(ReasonCode::RuleUnsupported)),
            ..standing(None)
        };
        let written = to_value(change(3, StudioOutcome::Active(waits))).unwrap();
        assert_eq!(written["reason_code"], "RULE_UNSUPPORTED");
    }

    #[test]
    fn t_api_099_and_100_a_definition_has_its_state_its_versions_and_its_history() {
        let request = json!({"kind": "SCANNER", "state": "PAUSED"});
        let read: DefinitionsRequest = reads_only(request, &[]);
        assert_eq!(read.kind, Some(DefinitionKind::Scanner));
        assert_eq!(read.state, Some(Word(DefinitionState::Paused)));
        let all: DefinitionsRequest = from_value(json!({"kind": null, "state": null})).unwrap();
        assert!(all.kind.is_none() && all.state.is_none());

        let row = || DefinitionRow {
            id: "sc_7f3k2q4m".to_owned(),
            kind: DefinitionKind::Scanner,
            name: "My SPX momentum".to_owned(),
            state: Word(DefinitionState::Active),
            version: 3,
            draft_version: Some(4),
            live_approved: None,
            open_trades: None,
            sentence: "EMA 8 crosses above EMA 21".to_owned(),
            problem: Some(DefinitionProblem {
                reason_code: Text(ReasonCode::RuleUnsupported),
                message: "Not known.".to_owned(),
            }),
        };
        let shown = json!({
            "id": "sc_7f3k2q4m", "kind": "SCANNER", "name": "My SPX momentum", "state": "ACTIVE",
            "version": 3, "draft_version": 4, "live_approved": null, "open_trades": null,
            "sentence": "EMA 8 crosses above EMA 21",
            "problem": {"reason_code": "RULE_UNSUPPORTED", "message": "Not known."},
        });
        let list = Definitions {
            definitions: vec![row()],
        };
        assert_eq!(to_value(list).unwrap(), json!({"definitions": [shown]}));

        let body: DefinitionBody = from_value(scanner_body()).unwrap();
        let detail = DefinitionDetail {
            row: row(),
            body: None,
            versions: vec![AppliedVersion {
                version: 3,
                cause: DefinitionCause::OwnerEdit,
                applied: at(),
                live_approved: Some(false),
                body: Some(body.clone()),
                problem: None,
            }],
            history: vec![LifecycleStep {
                at: at(),
                event: LifecycleEvent::Restored,
            }],
        };
        let more = json!({
            "body": null,
            "versions": [{"version": 3, "cause": "OWNER_EDIT", "applied": AT,
                          "live_approved": false, "body": body, "problem": null}],
            "history": [{"at": AT, "event": "RESTORED"}],
        });
        assert_eq!(to_value(detail).unwrap(), with(shown, more));
    }

    fn scanner() -> EvaluatedDefinition {
        EvaluatedDefinition {
            id: "sc_7f3k2q4m".to_owned(),
            version: 4,
            name: "My SPX momentum".to_owned(),
        }
    }

    fn strategy() -> EvaluatedDefinition {
        EvaluatedDefinition {
            id: "st_m2x9d1ab".to_owned(),
            version: 3,
            name: "SPX momentum calls".to_owned(),
        }
    }

    fn ended_by() -> EndedBy {
        EndedBy {
            gate: Some(Word(Gate::Sizing)),
            reason_code: Text(ReasonCode::PlanCapitalUnknown),
            message: "Not known.".to_owned(),
        }
    }

    fn id<T: Copy>(from_bytes: fn([u8; 16]) -> Result<T, intellect_core::id::IdError>) -> Id<T> {
        let bytes = 0x019b_76da_a87b_7f5a_875c_a9ea_93f1_edc5_u128.to_be_bytes();
        Id(from_bytes(bytes).unwrap())
    }

    fn contract() -> Option<OptionContract> {
        Some(CALL.parse::<ContractId>().unwrap().into())
    }

    fn of_call() -> Value {
        to_value(contract()).unwrap()
    }

    #[test]
    fn t_api_159_the_board_and_the_tape_say_what_became_of_each_signal() {
        let row = || ScannerRow {
            id: text("sc_7f3k2q4m"),
            name: "My SPX momentum".to_owned(),
            state: Word(DefinitionState::Active),
            per_strike: true,
            instrument: text("SPX"),
            direction: OptionSide::Call,
            sentence: "EMA 8 crosses above EMA 21".to_owned(),
            trigger: "EMA crosses EMA".to_owned(),
            time_frame: Word(TimeFrame::Min2),
            price_min: some("2.5"),
            price_max: some("5"),
            last_signal: Some(at()),
            cooling_until: None,
            signals_today: Some(3),
        };
        let shown = json!({
            "id": "sc_7f3k2q4m", "name": "My SPX momentum", "state": "ACTIVE", "per_strike": true,
            "instrument": "SPX", "direction": "CALL", "sentence": "EMA 8 crosses above EMA 21",
            "trigger": "EMA crosses EMA",
            "time_frame": "2m", "price_min": "2.50", "price_max": "5.00", "last_signal": AT,
            "cooling_until": null, "signals_today": 3,
        });
        let board = Scanners {
            scanners: vec![row()],
        };
        assert_eq!(to_value(board).unwrap(), json!({"scanners": [shown]}));
        let changed = to_value(ScannersChange::Scanner(row())).unwrap();
        assert_eq!(changed, json!({"scanner": shown}));

        let signal = |decision| TapeRow {
            at: at(),
            scanner: scanner(),
            instrument: text("SPX"),
            side: OptionSide::Call,
            contract_id: some(CALL),
            contract: contract(),
            price: some("4.25"),
            decision,
        };
        let heard = signal(Some(TapeDecision {
            decision_id: id(DecisionId::from_bytes),
            strategy: strategy(),
            outcome: DecisionOutcome::NoTrade,
            ended_by: Some(ended_by()),
        }));
        let shown = json!({
            "at": AT, "scanner": {"id": "sc_7f3k2q4m", "version": 4, "name": "My SPX momentum"},
            "instrument": "SPX", "side": "CALL", "contract_id": CALL,
            "contract": of_call(), "price": "4.25",
            "decision": {
                "decision_id": UUID, "outcome": "NO_TRADE",
                "strategy": {"id": "st_m2x9d1ab", "version": 3, "name": "SPX momentum calls"},
                "ended_by": {"gate": "sizing", "reason_code": "PLAN_CAPITAL_UNKNOWN",
                             "message": "Not known."},
            },
        });
        let tape = SignalTape {
            signals: vec![heard],
            more: true,
        };
        let expected = json!({"signals": [shown], "more": true});
        assert_eq!(to_value(tape).unwrap(), expected);
        let unheard = to_value(ScannersChange::Signal(signal(None))).unwrap();
        assert_eq!(unheard["signal"]["decision"], json!(null));
        let read: TapeRequest = reads_only(json!({"limit": 40}), &["limit"]);
        assert_eq!(read.limit, 40);
    }

    #[test]
    fn t_api_055_and_056_a_decision_names_the_gate_that_ended_it_and_every_value() {
        let request = json!({"instrument": "SPX", "outcome": "NO_TRADE", "limit": 100});
        let read: DecisionsRequest = reads_only(request, &["limit"]);
        assert_eq!(read.instrument.as_deref(), Some("SPX"));
        assert_eq!(read.outcome, Some(DecisionOutcome::NoTrade));
        assert_eq!(read.limit, 100);
        let one: DecisionRequest = reads_only(json!({"decision_id": UUID}), &["decision_id"]);
        assert_eq!(one.decision_id, id(DecisionId::from_bytes));
        assert!(from_value::<DecisionRequest>(json!({"decision_id": "D-7"})).is_err());

        let row = |ended_by, trade_id| DecisionRow {
            decision_id: id(DecisionId::from_bytes),
            at: at(),
            book: Word(Book::Dry),
            scanner: Some(scanner()),
            strategy: None,
            instrument: text("SPX"),
            side: OptionSide::Put,
            contract_id: some(CALL),
            contract: contract(),
            outcome: DecisionOutcome::Approved,
            ended_by,
            vog: Some(Word(VogOutcome::Bypassed)),
            bars: Some(142),
            readings: None,
            trade_id,
        };
        let shown = json!({
            "decision_id": UUID, "at": AT, "book": "DRY",
            "scanner": {"id": "sc_7f3k2q4m", "version": 4, "name": "My SPX momentum"},
            "strategy": null, "instrument": "SPX", "side": "PUT", "contract_id": CALL,
            "contract": of_call(), "readings": null,
            "outcome": "APPROVED", "ended_by": null, "vog": "BYPASSED", "bars": 142,
            "trade_id": UUID,
        });
        let list = Decisions {
            decisions: vec![row(None, Some(id(TradeId::from_bytes)))],
            more: false,
        };
        let expected = json!({"decisions": [shown], "more": false});
        assert_eq!(to_value(list).unwrap(), expected);

        let compared = |bars: i64| Map::from_iter([("bars".to_owned(), Value::from(bars))]);
        let detail = DecisionDetail {
            row: row(Some(ended_by()), None),
            market: None,
            signal: vec![JudgedNode::Group(JudgedGroup {
                path: vec![],
                group: Word(GroupKind::Not),
                result: ConditionOutcome::Pass,
            })],
            gates: vec![JudgedGate {
                gate: Word(Gate::Vog),
                verdict: GateVerdict::Fail,
                values: compared(142),
                conditions: vec![JudgedNode::Condition(JudgedCondition {
                    condition: result(ConditionOutcome::NotEvaluated, None),
                    values: compared(7),
                })],
            }],
            trace: vec![
                TracedStage {
                    stage: Word(Stage::FeedRx),
                    took_us: None,
                },
                TracedStage {
                    stage: Word(Stage::Rules),
                    took_us: Some(180),
                },
            ],
        };
        let more = json!({
            "ended_by": {"gate": "sizing", "reason_code": "PLAN_CAPITAL_UNKNOWN",
                         "message": "Not known."},
            "trade_id": null, "market": null,
            "signal": [{"path": [], "group": "NOT", "result": "PASS"}],
            "gates": [{"gate": "vog", "verdict": "FAIL", "values": {"bars": 142}, "conditions": [
                {"path": [0], "on": "OPTION_STRIKE", "frame": "2m", "type": "ema_cross",
                 "result": "NOT_EVALUATED", "reason": null, "values": {"bars": 7}},
            ]}],
            "trace": [{"stage": "feed_rx", "took_us": null}, {"stage": "rules", "took_us": 180}],
        });
        assert_eq!(to_value(detail).unwrap(), with(shown, more));
        let words = ["APPROVED", "NO_TRADE", "SUPPRESSED"];
        assert_eq!(union::<DecisionOutcome>(), union_of(words.into_iter()));
    }
}
