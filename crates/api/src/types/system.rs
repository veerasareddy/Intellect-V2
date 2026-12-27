//! What the pages get and send about the platform itself: its modes, its safety state, its stop, its
//! alerts, its venues, its risk and its health (16, 17 §1a, 19 §4, §5, 20, 30).

use crate::envelope::{ShownReason, ts_ns_integer};
use crate::ops::config::SettingValue;
use crate::ops::session::Reauth;
use crate::types::identity::{Account, Id};
use crate::types::text::{Masked, NoFields, Text, Word, words};
use crate::types::trading::{Amount, OrderState, PositionSide};
use intellect_core::config;
use intellect_core::contract::{ContractId, ExposureKey};
use intellect_core::definition::StrategyId;
use intellect_core::enums::{Book, Environment, InvariantTier, SafetyState, Side, WealthPlan};
use intellect_core::id::{EventId, OrderId, TradeId};
use intellect_core::num::Pct;
use intellect_core::scope::{AccountRef, InstrumentId, UnderlyingId, VenueId};
use intellect_core::signal_types::Stage;
use intellect_core::time::TsNs;
use intellect_core::trading_types::{
    self, AlertSeverity, HaltCause, ManualRoute, OrderAtStop, PlatformMode, StopProtection,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::num::NonZeroU32;
use ts_rs::{Config, TS};

words! {
    AlertSeverity { Info, Warning, Critical }
    Environment { Paper, Live }
    HaltCause { JournalAppendFailures, DatabaseIntegrity, EngineHeartbeatAge, LedgerUnbalancedEntries }
    InvariantTier { Halt, Scope, Report, Heal }
    ManualRoute { Account, Sim }
    OrderAtStop { Cancelled, Stays, Ends, MayFill }
    PlatformMode { Booting, Replaying, Reconciling, Ready, ExitOnly, Halted, ShuttingDown }
    SafetyState { Normal, Degraded, Halted }
    StopProtection { AtBroker, WithEngine, ExitRuns, LegExposed, AwaitsSettlement, Unprotected }
    VenueId { Ibkr, Tastytrade, Sim }
}

/// The answer to `mode.get`, whose request is `NoFields`, and each message of the topic `mode`.
#[derive(Debug, Serialize, TS)]
pub struct Mode {
    // The one in force.
    pub environment: Word<Environment>,
    pub dry_run: PerEnvironment<bool>,
    pub manual_route: PerEnvironment<Word<ManualRoute>>,
    pub kill_switch: bool,
    // The book of an entry that a strategy decides now. Whether one is permitted, the safety says.
    pub automated_book: Word<Book>,
}

#[derive(Debug, Serialize, TS)]
pub struct PerEnvironment<T> {
    pub paper: T,
    pub live: T,
}

/// The body of `mode.set_dry_run`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct SetDryRun {
    pub environment: Word<Environment>,
    // It has no default: a command that does not say it is refused (REQ-DRY-002).
    pub enabled: bool,
    // Turning Dry Run off for the live environment needs it.
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub confirm: bool,
}

/// The body of `mode.set_kill_switch`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct SetKillSwitch {
    pub engaged: bool,
    // Releasing it needs it.
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub confirm: bool,
}

/// The answer to `safety.state`, whose request is `NoFields`, and each message of the topic
/// `safety`.
#[derive(Debug, Serialize, TS)]
pub struct Safety {
    pub state: Word<SafetyState>,
    pub blocks: Vec<SafetyBlock>,
    // `null` in every state but HALTED.
    pub halt: Option<Halt>,
}

#[derive(Debug, Serialize, TS)]
pub struct SafetyBlock {
    #[serde(flatten)]
    pub scope: SafetyScope,
    #[serde(flatten)]
    pub reason: ShownReason,
}

/// Where new entries are blocked, or what an invariant is measured for (16 §7, 20).
#[derive(Debug, Serialize, TS)]
#[serde(tag = "scope", content = "key", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SafetyScope {
    Platform,
    Venue(Word<VenueId>),
    Account(Masked<AccountRef>),
    Instrument(Text<InstrumentId>),
    Exposure(Masked<ExposureKey>),
    Strategy(Text<StrategyId>),
    // The automated entries on that plan in that environment.
    Plan(PlanScope),
}

#[derive(Debug, Serialize, TS)]
pub struct PlanScope {
    pub wealth_plan: Word<WealthPlan>,
    pub environment: Word<Environment>,
}

/// What halted the platform, and what has to be healthy before a Resume.
#[derive(Debug, Serialize, TS)]
pub struct Halt {
    pub cause: Word<HaltCause>,
    #[serde(with = "ts_ns_integer")]
    #[ts(as = "i64")]
    pub since_ts_ns: TsNs,
    pub since: String,
    pub conditions: Vec<HaltCondition>,
}

#[derive(Debug, Serialize, TS)]
pub struct HaltCondition {
    pub invariant: Word<HaltCause>,
    pub healthy: bool,
}

/// The body of `safety.resume`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct SafetyResume {
    // Without it the command is refused with `REAUTH_REQUIRED`.
    pub reauth: Option<Reauth>,
}

/// The body of `system.shutdown` and of `system.restart`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct StopRequest {
    // Of the list that the owner has confirmed.
    #[ts(optional)]
    pub token: Option<String>,
}

/// The body of `system.answer_stop`.
#[derive(Debug, Deserialize, TS)]
#[serde(tag = "answer", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AnswerStop {
    QuitAnyway(QuitAnyway),
    KeepRunning(NoFields),
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct QuitAnyway {
    pub token: String,
}

/// The evidence of `STOP_NEEDS_CONFIRMATION`: what is open when the app would end.
#[derive(Debug, Serialize, TS)]
pub struct StopList {
    pub token: String,
    pub in_session_window: bool,
    pub state_known: bool,
    pub positions: Vec<StopPosition>,
    pub orders: Vec<StopOrder>,
    pub venues_not_ready: Vec<Word<VenueId>>,
    pub halt: Option<Halt>,
    // Information only: it asks for no confirmation by itself.
    pub fees_not_final: u32,
}

#[derive(Debug, Serialize, TS)]
pub struct StopPosition {
    pub position: Masked<ExposureKey>,
    pub side: PositionSide,
    pub qty: Text<NonZeroU32>,
    pub simulated: bool,
    pub protection: Word<StopProtection>,
}

/// An order that can still fill.
#[derive(Debug, Serialize, TS)]
pub struct StopOrder {
    pub order_id: Id<OrderId>,
    pub account: Masked<AccountRef>,
    pub contract: Text<ContractId>,
    pub side: Word<Side>,
    // What has not filled.
    pub open_qty: Text<NonZeroU32>,
    pub simulated: bool,
    pub state: OrderState,
    pub at_stop: Word<OrderAtStop>,
}

/// Each message of the topic `system`.
#[derive(Debug, Serialize, TS)]
pub struct SystemState {
    // It also says whether the engine has started and is ready.
    pub platform_mode: Word<PlatformMode>,
    pub sessions: MarketSessions,
    // `null` unless one runs.
    pub stop: Option<RunningStop>,
}

/// A planned stop between its acceptance and its end (08 §Platform mode).
#[derive(Debug, Serialize, TS)]
pub struct RunningStop {
    pub began: String,
    // Else it ends in a quit.
    pub restarts: bool,
    // What is unfinished, once the owner is asked. When nothing is left in it, all has finished.
    pub asked: Option<StopList>,
}

/// The regular session of each enabled instrument, by the calendar and the clock of the engine
/// (11 §1), also in `system.status`.
#[derive(Debug, Serialize, TS)]
pub struct MarketSessions {
    // While a session is played it is the time of that session.
    pub now: String,
    pub instruments: Vec<InstrumentSession>,
}

#[derive(Debug, Serialize, TS)]
pub struct InstrumentSession {
    pub id: Text<InstrumentId>,
    pub state: SessionState,
    pub reason: Option<SessionReason>,
    // Of today. Both are `null` on a day without a session.
    pub open: Option<String>,
    pub close: Option<String>,
    pub next_open: Option<String>,
}

/// `Unknown` is a day that the calendar does not hold.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum SessionState {
    Open,
    Closed,
    Unknown,
}

/// On a day that closes early, `EarlyClose` is given from the open on.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SessionReason {
    OutsideHours,
    Weekend,
    Holiday,
    EarlyClose,
}

/// What the locked page says about the stops of the open positions, in `system.status` (21 §5).
#[derive(Debug, Serialize, TS)]
pub struct Stops {
    pub running: bool,
    // The linked and enabled brokers that are not connected.
    pub not_connected: Vec<Word<VenueId>>,
    // A session is played while a broker is linked.
    pub not_watched: bool,
}

/// The request of `alerts.inbox`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct AlertsRequest {
    // The last alert that the page holds. `null` asks for the first page.
    pub before: Option<Id<EventId>>,
}

/// The answer to `alerts.inbox`, whose last page is empty, and the snapshot of the topic `alerts`.
#[derive(Debug, Serialize, TS)]
pub struct Alerts {
    pub alerts: Vec<Alert>,
}

/// An alert of the app (17 §1a), and each delta of the topic `alerts`. One that no longer waits for
/// the owner leaves the topic.
#[derive(Debug, Serialize, TS)]
pub struct Alert {
    pub alert_id: Id<EventId>,
    // Its canonical key (17 §8).
    pub key: String,
    pub severity: Word<AlertSeverity>,
    pub text: String,
    pub scope: AlertScope,
    pub first: String,
    pub last: String,
    pub times: u32,
    // Since when its cause has gone. `null` while it stands, and for an event, which cannot end.
    pub closed: Option<String>,
    pub acknowledged: Option<String>,
    pub waits_for_owner: bool,
}

/// What an alert is about, so that the page can open it.
#[derive(Debug, Serialize, TS)]
#[serde(tag = "kind", content = "id", rename_all = "lowercase")]
pub enum AlertScope {
    Platform,
    Trade(Id<TradeId>),
    Order(Id<OrderId>),
    Exposure(Masked<ExposureKey>),
    Instrument(Text<InstrumentId>),
    Venue(Word<VenueId>),
    Account(Masked<AccountRef>),
    Plan(PlanScope),
}

/// The body of `alerts.ack`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct AckAlert {
    pub alert_id: Id<EventId>,
}

/// The answer to `venues.list`, whose request is `NoFields`.
#[derive(Debug, Serialize, TS)]
pub struct Venues {
    pub venues: Vec<Venue>,
}

#[derive(Debug, Serialize, TS)]
pub struct Venue {
    pub id: Word<VenueId>,
    // `null` for a broker that is not linked, which is a fact and no fault (REQ-UI-060).
    pub state: Option<VenueState>,
    pub accounts: Vec<VenueAccount>,
}

/// The state of a venue by its name in 08.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum VenueState {
    Disconnected,
    Connecting,
    Authenticated,
    Syncing,
    ProtectionSweep,
    Ready,
    Degraded,
    Down,
}

impl From<trading_types::VenueState> for VenueState {
    fn from(state: trading_types::VenueState) -> Self {
        use trading_types::VenueState as Core;
        match state {
            Core::Disconnected { .. } => Self::Disconnected,
            Core::Connecting => Self::Connecting,
            Core::Authenticated => Self::Authenticated,
            Core::Syncing => Self::Syncing,
            Core::ProtectionSweep => Self::ProtectionSweep,
            Core::Ready => Self::Ready,
            Core::Degraded => Self::Degraded,
            Core::Down => Self::Down,
        }
    }
}

/// An account as an order names it, and as a page shows it.
#[derive(Debug, Serialize, TS)]
pub struct VenueAccount {
    account: Account,
    shown: Masked<AccountRef>,
}

impl From<AccountRef> for VenueAccount {
    fn from(account: AccountRef) -> Self {
        Self {
            shown: Masked(account.clone()),
            account: Id(account),
        }
    }
}

/// The answer to `risk.settings`, whose request is `NoFields`.
#[derive(Debug, Serialize, TS)]
pub struct RiskSettings {
    // Those in force by the id of their field, as in `config.section`.
    #[ts(as = "BTreeMap<String, SettingValue>")]
    pub values: BTreeMap<String, config::SettingValue>,
    // Of each account in the environment in force. Without an account there is no risk capital, and
    // every entry is refused.
    pub accounts: Vec<AccountCapital>,
}

#[derive(Debug, Serialize, TS)]
pub struct AccountCapital {
    pub account: Masked<AccountRef>,
    pub risk_capital: RiskCapital,
}

/// The amount that the settings apply to (30 §3), or why it is not known.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum RiskCapital {
    Value(Amount),
    Unknown(ShownReason),
}

/// Real and simulated results stand apart, because they never offset each other.
#[derive(Debug, Serialize, TS)]
pub struct PerBook<T> {
    pub real: T,
    pub dry_run: T,
}

/// The loss counted today in one book of the environment in force (30 §4). Each message of the topic
/// `risk` is a `PerBook` of it.
#[derive(Debug, Serialize, TS)]
pub struct BookLoss {
    // Over all accounts, beside the limit of the owner. `null` when nobody can say it: delivered
    // stock has no price, a short option is held, the money or the day of a closing is not known, or
    // the calendar has no date for now. A long option without a price counts with its whole cost.
    pub loss: Option<Amount>,
    pub limit: Amount,
    // The loss as a share of that limit. `null` with the loss, and at a limit of zero, which has no
    // share and refuses every entry.
    pub used_pct: Option<Text<Pct>>,
    pub accounts: Vec<AccountLoss>,
}

#[derive(Debug, Serialize, TS)]
pub struct AccountLoss {
    pub account: Masked<AccountRef>,
    // `null` as over all accounts.
    pub loss: Option<Amount>,
    // `null` when it is off.
    pub limit: Option<Amount>,
}

/// The answer to `dashboard.summary`, whose request is `NoFields`. The modes, the blocks and the
/// loss counted today come with their own topics.
#[derive(Debug, Serialize, TS)]
pub struct DashboardSummary {
    pub readiness: Vec<ReadinessItem>,
    pub today: PerBook<Today>,
}

/// One light of the readiness strip (REQ-UI-011).
#[derive(Debug, Serialize, TS)]
pub struct ReadinessItem {
    #[serde(flatten)]
    pub needed: Needed,
    // `null` when it is ready.
    pub missing: Option<ShownReason>,
}

/// What an automated entry needs.
#[derive(Debug, Serialize, TS)]
#[serde(tag = "item", content = "id", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Needed {
    Engine,
    // A linked one.
    Venue(Word<VenueId>),
    Feed(Text<UnderlyingId>),
    OptionHistory(Text<UnderlyingId>),
}

#[derive(Debug, Serialize, TS)]
pub struct Today {
    // The results of the day and the open positions together. `null` while one has no price.
    pub net_pnl: Option<Amount>,
    pub open_positions: u32,
    pub protected_positions: u32,
    pub working_orders: u32,
}

/// The answer to `health.summary`, whose request is `NoFields`, and each message of the topic
/// `health`.
#[derive(Debug, Serialize, TS)]
pub struct Health {
    pub readiness: Vec<ReadinessItem>,
    pub feeds: Vec<FeedAge>,
    pub invariants: Vec<InvariantReading>,
    // `null` before the first run.
    pub doctor: Option<DoctorReport>,
}

#[derive(Debug, Serialize, TS)]
pub struct FeedAge {
    pub instrument: Text<InstrumentId>,
    // Of the last quote. `null` before the first one.
    pub age_ms: Option<u64>,
}

/// The answer to `health.invariants`, whose request is `NoFields`.
#[derive(Debug, Serialize, TS)]
pub struct Invariants {
    pub invariants: Vec<InvariantReading>,
}

/// An invariant of 20 in one scope. Its limits and its value are texts with their unit.
#[derive(Debug, Serialize, TS)]
pub struct InvariantReading {
    pub invariant: String,
    #[serde(flatten)]
    pub scope: SafetyScope,
    pub tier: Word<InvariantTier>,
    pub target: String,
    pub warning: Option<String>,
    pub critical: String,
    pub reading: Measured,
}

/// What cannot be measured is a fault and never healthy (20).
#[derive(Debug, Serialize, TS)]
#[serde(tag = "level", content = "value", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Measured {
    OnTarget(String),
    Warning(String),
    Critical(String),
    NotMeasured,
}

/// The answer to `health.latency`, whose request is `NoFields`, and each message of the topic
/// `latency`. What has not been measured yet has no entry.
#[derive(Debug, Serialize, TS)]
pub struct Latency {
    pub stages: Vec<StageLatency>,
}

#[derive(Debug, Serialize, TS)]
pub struct StageLatency {
    pub stage: Word<Stage>,
    // `null` for a stage that has nothing to do with a venue.
    pub venue: Option<Word<VenueId>>,
    pub samples: u64,
    // Since the stage before it.
    pub took: Percentiles,
    // In the queue in front of it. `null` when it has none.
    pub queued: Option<Percentiles>,
}

/// In microseconds.
#[derive(Debug, Serialize, TS)]
pub struct Percentiles {
    pub p50_us: u64,
    pub p95_us: u64,
    pub p99_us: u64,
    pub p999_us: u64,
}

/// The answer to `doctor.report`, which is `null` before the first run. `doctor.run` takes
/// `NoFields`.
#[derive(Clone, Debug, Serialize, TS)]
pub struct DoctorReport {
    pub ran: String,
    pub checks: Vec<DoctorCheck>,
}

#[derive(Clone, Debug, Serialize, TS)]
pub struct DoctorCheck {
    pub check: DoctorItem,
    pub result: DoctorResult,
    // In words. For the disk it has the sizes of what Intellect keeps (10 §5).
    pub found: String,
}

/// The rows of 25 §9 that need no broker.
#[derive(Clone, Copy, Debug, Serialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DoctorItem {
    ClockDrift,
    DiskFree,
    SecretStore,
    Power,
    Engine,
}

#[derive(Clone, Copy, Debug, Serialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum DoctorResult {
    Pass,
    Warn,
    Fail,
}

pub(crate) fn declarations(cfg: &Config) -> Vec<String> {
    vec![
        Mode::decl(cfg),
        PerEnvironment::<()>::decl(cfg),
        SetDryRun::decl(cfg),
        SetKillSwitch::decl(cfg),
        Safety::decl(cfg),
        SafetyBlock::decl(cfg),
        SafetyScope::decl(cfg),
        PlanScope::decl(cfg),
        Halt::decl(cfg),
        HaltCondition::decl(cfg),
        SafetyResume::decl(cfg),
        StopRequest::decl(cfg),
        AnswerStop::decl(cfg),
        QuitAnyway::decl(cfg),
        StopList::decl(cfg),
        StopPosition::decl(cfg),
        StopOrder::decl(cfg),
        SystemState::decl(cfg),
        RunningStop::decl(cfg),
        MarketSessions::decl(cfg),
        InstrumentSession::decl(cfg),
        SessionState::decl(cfg),
        SessionReason::decl(cfg),
        Stops::decl(cfg),
        AlertsRequest::decl(cfg),
        Alerts::decl(cfg),
        Alert::decl(cfg),
        AlertScope::decl(cfg),
        AckAlert::decl(cfg),
        Venues::decl(cfg),
        Venue::decl(cfg),
        VenueState::decl(cfg),
        VenueAccount::decl(cfg),
        RiskSettings::decl(cfg),
        AccountCapital::decl(cfg),
        RiskCapital::decl(cfg),
        PerBook::<()>::decl(cfg),
        BookLoss::decl(cfg),
        AccountLoss::decl(cfg),
        DashboardSummary::decl(cfg),
        ReadinessItem::decl(cfg),
        Needed::decl(cfg),
        Today::decl(cfg),
        Health::decl(cfg),
        FeedAge::decl(cfg),
        Invariants::decl(cfg),
        InvariantReading::decl(cfg),
        Measured::decl(cfg),
        Latency::decl(cfg),
        StageLatency::decl(cfg),
        Percentiles::decl(cfg),
        DoctorReport::decl(cfg),
        DoctorCheck::decl(cfg),
        DoctorItem::decl(cfg),
        DoctorResult::decl(cfg),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::{CommandEnvelope, typescript_config};
    use intellect_core::contract::Holding;
    use intellect_core::num::Money;
    use intellect_core::reason::ReasonCode;
    use serde::de::DeserializeOwned;
    use serde_json::{Deserializer, Map, Value, from_value, json, to_value};

    const CONTRACT: &str = include_str!("../../../../docs/spec/interface/19-ui-contract.md");

    const EVENT: &str = "019b76da-a87b-7f5a-875c-a9ea93f1ed01";
    const TRADE: &str = "019b76da-a87b-7f5a-875c-a9ea93f1ed02";
    const ORDER: &str = "019b76da-a87b-7f5a-875c-a9ea93f1ed03";

    /// The JSON that stands in 19 right after `words`. Three dots stand there for what an example
    /// leaves out.
    fn written_in_19(words: &str) -> Value {
        let (_, rest) = CONTRACT.split_once(words).unwrap();
        let rest = rest
            .replace("{…}", r#"{"password": "x"}"#)
            .replace('…', "7");
        let mut values = Deserializer::from_str(&rest).into_iter();
        values.next().unwrap().unwrap()
    }

    fn account() -> AccountRef {
        "ibkr:paper:DU1234567".parse().unwrap()
    }

    fn exposure() -> ExposureKey {
        ExposureKey {
            account: account(),
            holding: Holding::Contract("SPXW:SPX:20261112:5900:C".parse().unwrap()),
        }
    }

    fn money(amount: &str) -> Amount {
        Money::parse(amount, "USD").unwrap().into()
    }

    fn plan() -> PlanScope {
        PlanScope {
            wealth_plan: Word(WealthPlan::Wm235k),
            environment: Word(Environment::Paper),
        }
    }

    fn refused<T: DeserializeOwned + std::fmt::Debug>(body: Value) -> String {
        from_value::<T>(body).unwrap_err().to_string()
    }

    #[test]
    fn t_api_009_the_modes_stand_per_environment_beside_the_one_in_force() {
        let mode = Mode {
            environment: Word(Environment::Paper),
            dry_run: PerEnvironment {
                paper: false,
                live: true,
            },
            manual_route: PerEnvironment {
                paper: Word(ManualRoute::Account),
                live: Word(ManualRoute::Sim),
            },
            kill_switch: false,
            automated_book: Word(Book::Dry),
        };
        assert_eq!(
            to_value(mode).unwrap(),
            json!({
                "environment": "paper",
                "dry_run": {"paper": false, "live": true},
                "manual_route": {"paper": "ACCOUNT", "live": "SIM"},
                "kill_switch": false,
                "automated_book": "DRY",
            })
        );
        assert_eq!(
            Mode::decl(&typescript_config()),
            "type Mode = { environment: \"paper\" | \"live\", dry_run: PerEnvironment<boolean>, \
             manual_route: PerEnvironment<\"ACCOUNT\" | \"SIM\">, kill_switch: boolean, \
             automated_book: \"LIVE\" | \"PAPER\" | \"DRY\", };"
        );
    }

    #[test]
    fn t_api_011_dry_run_names_its_environment_and_says_on_or_off() {
        let example = written_in_19("`COMMAND mode.set_dry_run` `");
        let read: SetDryRun = from_value(example).unwrap();
        assert_eq!(read.environment.0, Environment::Live);
        assert!(!read.enabled && read.confirm);
        let on = json!({"environment": "paper", "enabled": true});
        let on: SetDryRun = from_value(on).unwrap();
        assert!(on.enabled && !on.confirm);

        let missing = refused::<SetDryRun>(json!({"environment": "live"}));
        assert_eq!(missing, "missing field `enabled`");
        let unknown = json!({"environment": "live", "enabled": false, "sure": true});
        let unknown = refused::<SetDryRun>(unknown);
        assert!(unknown.starts_with("unknown field `sure`"), "{unknown}");
        let other = refused::<SetDryRun>(json!({"environment": "LIVE", "enabled": true}));
        assert!(other.starts_with("unknown variant `LIVE`"), "{other}");
        assert_eq!(
            SetDryRun::decl(&typescript_config()),
            "type SetDryRun = { environment: \"paper\" | \"live\", enabled: boolean, \
             confirm?: boolean, };"
        );
    }

    #[test]
    fn t_api_012_the_kill_switch_is_engaged_or_released_and_a_release_can_be_confirmed() {
        let read = |words| from_value::<SetKillSwitch>(written_in_19(words)).unwrap();
        let engage = read("`COMMAND mode.set_kill_switch` `");
        assert!(engage.engaged && !engage.confirm);
        let release = read("acts at once.\n`");
        assert!(!release.engaged && release.confirm);

        let missing = refused::<SetKillSwitch>(json!({}));
        assert_eq!(missing, "missing field `engaged`");
        let unknown = refused::<SetKillSwitch>(json!({"engaged": true, "reason": "x"}));
        assert!(unknown.starts_with("unknown field `reason`"), "{unknown}");
        let null = refused::<SetKillSwitch>(json!({"engaged": false, "confirm": null}));
        assert!(null.starts_with("invalid type: null"), "{null}");
    }

    #[test]
    fn t_api_121_the_safety_state_is_shown_as_in_19_with_the_words_of_each_reason() {
        // The code of the example has no text yet, so another one stands here for it.
        let reason = ShownReason::new(ReasonCode::VenueNotReady, &Map::new());
        let shown = to_value(&reason).unwrap();
        let safety = Safety {
            state: Word(SafetyState::Degraded),
            blocks: vec![SafetyBlock {
                scope: SafetyScope::Instrument(Text(InstrumentId::Spx)),
                reason,
            }],
            halt: None,
        };
        let mut expected = written_in_19("(REQ-SAF-001, 16 §7):\n\n```json\n");
        for field in ["reason_code", "message"] {
            expected["blocks"][0][field] = shown[field].clone();
        }
        assert_eq!(to_value(safety).unwrap(), expected);

        let cause = Word(HaltCause::LedgerUnbalancedEntries);
        let halt = Halt {
            cause,
            since_ts_ns: TsNs(7),
            since: "2026-11-12T10:31:05-05:00".to_owned(),
            conditions: vec![HaltCondition {
                invariant: cause,
                healthy: false,
            }],
        };
        let mut expected = written_in_19("In HALTED, `halt` is\n`");
        expected["since"] = json!("2026-11-12T10:31:05-05:00");
        assert_eq!(to_value(halt).unwrap(), expected);
    }

    #[test]
    fn t_api_121_a_block_names_what_it_holds_back_and_never_a_whole_account_number() {
        let written = [
            SafetyScope::Platform,
            SafetyScope::Venue(Word(VenueId::Ibkr)),
            SafetyScope::Account(Masked(account())),
            SafetyScope::Instrument(Text(InstrumentId::Qqq)),
            SafetyScope::Exposure(Masked(exposure())),
            SafetyScope::Strategy(Text("st_m2x9d1ab".parse().unwrap())),
            SafetyScope::Plan(plan()),
        ]
        .map(|scope| to_value(scope).unwrap());
        assert_eq!(
            json!(written),
            json!([
                {"scope": "PLATFORM"},
                {"scope": "VENUE", "key": "ibkr"},
                {"scope": "ACCOUNT", "key": "ibkr:paper:••••4567"},
                {"scope": "INSTRUMENT", "key": "QQQ"},
                {"scope": "EXPOSURE", "key": "ibkr:paper:••••4567:SPXW:SPX:20261112:5900:C"},
                {"scope": "STRATEGY", "key": "st_m2x9d1ab"},
                {"scope": "PLAN", "key": {"wealth_plan": "WM235K", "environment": "paper"}},
            ])
        );
    }

    #[test]
    fn t_api_122_a_resume_carries_the_password_or_is_refused_later_for_its_absence() {
        let example = written_in_19("`COMMAND safety.resume` `");
        let read: SafetyResume = from_value(example).unwrap();
        assert_eq!(read.reauth.unwrap().password.text(), "x");
        let without: SafetyResume = from_value(json!({})).unwrap();
        assert!(without.reauth.is_none());
        let unknown = refused::<SafetyResume>(json!({"confirm": true}));
        assert!(unknown.starts_with("unknown field `confirm`"), "{unknown}");
    }

    #[test]
    fn t_api_008_a_stop_is_asked_for_without_a_token_or_with_the_one_of_the_list() {
        let read = from_value::<StopRequest>;
        assert_eq!(read(json!({})).unwrap().token, None);
        let example = written_in_19("take `{}` or `");
        assert_eq!(read(example).unwrap().token.unwrap(), "st_01JD7");
        let unknown = refused::<StopRequest>(json!({"force": true}));
        assert!(unknown.starts_with("unknown field `force`"), "{unknown}");
        assert_eq!(
            StopRequest::decl(&typescript_config()),
            "type StopRequest = { token?: string, };"
        );
    }

    #[test]
    fn t_api_008_the_list_of_a_stop_names_each_open_position_and_order_as_in_19() {
        let list = StopList {
            token: "st_01JD7".to_owned(),
            in_session_window: true,
            state_known: true,
            positions: vec![StopPosition {
                position: Masked(exposure()),
                side: PositionSide::Long,
                qty: Text(NonZeroU32::new(10).unwrap()),
                simulated: false,
                protection: Word(StopProtection::AtBroker),
            }],
            orders: vec![StopOrder {
                order_id: from_value(json!(ORDER)).unwrap(),
                account: Masked(account()),
                contract: Text("SPXW:SPX:20261112:5950:C".parse().unwrap()),
                side: Word(Side::Buy),
                open_qty: Text(NonZeroU32::new(5).unwrap()),
                simulated: false,
                state: OrderState::Acked,
                at_stop: Word(OrderAtStop::Cancelled),
            }],
            venues_not_ready: Vec::new(),
            halt: None,
            fees_not_final: 0,
        };
        let example = "the engine's list:\n\n```json\n";
        let mut expected = written_in_19(example)["evidence"].take();
        // The example cuts the number of the account and the id short.
        let position = "ibkr:paper:••••4567:SPXW:SPX:20261112:5900:C";
        expected["positions"][0]["position"] = json!(position);
        expected["orders"][0]["order_id"] = json!(ORDER);
        expected["orders"][0]["account"] = json!("ibkr:paper:••••4567");
        assert_eq!(to_value(list).unwrap(), expected);
    }

    #[test]
    fn t_api_169_the_answer_to_a_running_stop_is_one_of_two_and_quitting_needs_the_token() {
        let quit = written_in_19("`COMMAND system.answer_stop` takes\n`");
        let AnswerStop::QuitAnyway(quit) = from_value(quit).unwrap() else {
            panic!("not the answer to quit");
        };
        assert_eq!(quit.token, "st_01JD7");
        let keep = json!({"answer": "KEEP_RUNNING"});
        assert_eq!(written_in_19("\"token\": \"st_01JD…\" }` or `"), keep);
        let keep: AnswerStop = from_value(keep).unwrap();
        assert!(matches!(keep, AnswerStop::KeepRunning(NoFields {})));

        let without = refused::<AnswerStop>(json!({"answer": "QUIT_ANYWAY"}));
        assert_eq!(without, "missing field `token`");
        let unknown = refused::<AnswerStop>(json!({"answer": "KEEP_RUNNING", "token": "st_1"}));
        assert!(unknown.starts_with("unknown field `token`"), "{unknown}");
        let more = json!({"answer": "QUIT_ANYWAY", "token": "st_1", "now": 1});
        let unknown = refused::<AnswerStop>(more);
        assert!(unknown.starts_with("unknown field `now`"), "{unknown}");
        assert_eq!(
            AnswerStop::decl(&typescript_config()),
            "type AnswerStop = { \"answer\": \"QUIT_ANYWAY\" } & QuitAnyway | \
             { \"answer\": \"KEEP_RUNNING\" } & NoFields;"
        );
    }

    #[test]
    fn t_api_143_the_platform_shows_its_mode_the_sessions_and_a_stop_while_it_runs() {
        let text = |time: &str| Some(format!("2026-11-{time}:00-05:00"));
        let session = InstrumentSession {
            id: Text(InstrumentId::Spx),
            state: SessionState::Closed,
            reason: Some(SessionReason::EarlyClose),
            open: text("27T09:30"),
            close: text("27T13:00"),
            next_open: text("30T09:30"),
        };
        let sessions = MarketSessions {
            now: text("27T13:05").unwrap(),
            instruments: vec![session],
        };
        let example = written_in_19("\"sessions\": ");
        assert_eq!(to_value(&sessions).unwrap(), example);

        let all_done = StopList {
            token: "st_2".to_owned(),
            in_session_window: false,
            state_known: true,
            positions: Vec::new(),
            orders: Vec::new(),
            venues_not_ready: vec![Word(VenueId::Tastytrade)],
            halt: None,
            fees_not_final: 1,
        };
        let mut system = SystemState {
            platform_mode: Word(PlatformMode::ShuttingDown),
            sessions,
            stop: Some(RunningStop {
                began: text("27T13:04").unwrap(),
                restarts: true,
                asked: Some(all_done),
            }),
        };
        assert_eq!(
            to_value(&system).unwrap(),
            json!({
                "platform_mode": "SHUTTING_DOWN",
                "sessions": example,
                "stop": {
                    "began": "2026-11-27T13:04:00-05:00", "restarts": true,
                    "asked": {
                        "token": "st_2", "in_session_window": false, "state_known": true,
                        "positions": [], "orders": [], "venues_not_ready": ["tastytrade"],
                        "halt": null, "fees_not_final": 1,
                    },
                },
            })
        );
        system.stop.as_mut().unwrap().asked = None;
        let running =
            json!({"began": "2026-11-27T13:04:00-05:00", "restarts": true, "asked": null});
        assert_eq!(to_value(&system).unwrap()["stop"], running);
        system.stop = None;
        assert_eq!(
            to_value(&system).unwrap(),
            json!({"platform_mode": "SHUTTING_DOWN", "sessions": example, "stop": null})
        );
    }

    #[test]
    fn t_api_005_the_locked_page_is_told_whether_the_stops_are_watched() {
        let stops = Stops {
            running: true,
            not_connected: vec![Word(VenueId::Ibkr)],
            not_watched: false,
        };
        assert_eq!(to_value(stops).unwrap(), written_in_19("\"stops\": "));

        // A day that the calendar does not hold, and a weekend: what is not known is null.
        let day = |state, reason| InstrumentSession {
            id: Text(InstrumentId::Spy),
            state,
            reason,
            open: None,
            close: None,
            next_open: None,
        };
        let days = [
            day(SessionState::Unknown, None),
            day(SessionState::Closed, Some(SessionReason::Weekend)),
        ];
        assert_eq!(
            to_value(days).unwrap(),
            json!([
                {"id": "SPY", "state": "UNKNOWN", "reason": null, "open": null, "close": null,
                 "next_open": null},
                {"id": "SPY", "state": "CLOSED", "reason": "WEEKEND", "open": null,
                 "close": null, "next_open": null},
            ])
        );
        let cfg = &typescript_config();
        assert_eq!(
            [SessionState::decl(cfg), SessionReason::decl(cfg)],
            [
                "type SessionState = \"OPEN\" | \"CLOSED\" | \"UNKNOWN\";",
                "type SessionReason = \"OUTSIDE_HOURS\" | \"WEEKEND\" | \"HOLIDAY\" | \
                 \"EARLY_CLOSE\";",
            ]
        );
    }

    #[test]
    fn t_api_073_an_alert_has_the_shape_of_19_in_the_inbox_and_on_its_topic() {
        let alert = Alert {
            alert_id: from_value(json!(EVENT)).unwrap(),
            key: "risk.protection.coverage_gap.v1".to_owned(),
            severity: Word(AlertSeverity::Critical),
            text: "7".to_owned(),
            scope: AlertScope::Trade(from_value(json!(TRADE)).unwrap()),
            first: "2026-11-12T10:31:05-05:00".to_owned(),
            last: "2026-11-12T10:34:05-05:00".to_owned(),
            times: 4,
            closed: None,
            acknowledged: None,
            waits_for_owner: true,
        };
        let mut expected = written_in_19("so that the page can open it:\n\n```json\n");
        // The example cuts both ids short.
        expected["alert_id"] = json!(EVENT);
        expected["scope"]["id"] = json!(TRADE);
        assert_eq!(to_value(&alert).unwrap(), expected);

        let seen = Alert {
            closed: Some("2026-11-12T10:40:00-05:00".to_owned()),
            acknowledged: Some("2026-11-12T10:41:00-05:00".to_owned()),
            waits_for_owner: false,
            ..alert
        };
        expected["closed"] = json!("2026-11-12T10:40:00-05:00");
        expected["acknowledged"] = json!("2026-11-12T10:41:00-05:00");
        expected["waits_for_owner"] = json!(false);
        let page = Alerts { alerts: vec![seen] };
        assert_eq!(to_value(page).unwrap(), json!({"alerts": [expected]}));

        let read = from_value::<AlertsRequest>;
        let first = written_in_19("`QUERY alerts.inbox` `");
        assert_eq!(read(first).unwrap().before, None);
        let next = read(json!({"before": EVENT})).unwrap();
        assert_eq!(next.before, from_value(json!(EVENT)).unwrap());
        let unknown = refused::<AlertsRequest>(json!({"before": null, "limit": 5}));
        assert!(unknown.starts_with("unknown field `limit`"), "{unknown}");
    }

    #[test]
    fn t_api_073_an_alert_says_what_it_is_about_and_never_a_whole_account_number() {
        let written = [
            AlertScope::Platform,
            AlertScope::Trade(from_value(json!(TRADE)).unwrap()),
            AlertScope::Order(from_value(json!(ORDER)).unwrap()),
            AlertScope::Exposure(Masked(exposure())),
            AlertScope::Instrument(Text(InstrumentId::Vix)),
            AlertScope::Venue(Word(VenueId::Ibkr)),
            AlertScope::Account(Masked(account())),
            AlertScope::Plan(plan()),
        ]
        .map(|scope| to_value(scope).unwrap());
        assert_eq!(
            json!(written),
            json!([
                {"kind": "platform"},
                {"kind": "trade", "id": TRADE},
                {"kind": "order", "id": ORDER},
                {"kind": "exposure", "id": "ibkr:paper:••••4567:SPXW:SPX:20261112:5900:C"},
                {"kind": "instrument", "id": "VIX"},
                {"kind": "venue", "id": "ibkr"},
                {"kind": "account", "id": "ibkr:paper:••••4567"},
                {"kind": "plan", "id": {"wealth_plan": "WM235K", "environment": "paper"}},
            ])
        );
    }

    #[test]
    fn t_api_074_an_alert_is_acknowledged_by_its_whole_id() {
        let mut body = written_in_19("`COMMAND alerts.ack` `");
        // The example cuts the id short.
        let cut = refused::<AckAlert>(body.clone());
        assert_eq!(cut, "not the lower-case text of a version-7 UUID");
        body["alert_id"] = json!(EVENT);
        let read: AckAlert = from_value(body.clone()).unwrap();
        assert_eq!(to_value(read.alert_id).unwrap(), json!(EVENT));
        body["all"] = json!(true);
        let unknown = refused::<AckAlert>(body);
        assert!(unknown.starts_with("unknown field `all`"), "{unknown}");
    }

    #[test]
    fn t_api_013_a_broker_that_is_not_linked_has_no_state_and_an_account_has_two_texts() {
        let venues = Venues {
            venues: vec![
                Venue {
                    id: Word(VenueId::Ibkr),
                    state: Some(VenueState::Ready),
                    accounts: vec![account().into()],
                },
                Venue {
                    id: Word(VenueId::Tastytrade),
                    state: None,
                    accounts: Vec::new(),
                },
            ],
        };
        assert_eq!(
            to_value(venues).unwrap(),
            json!({"venues": [
                {"id": "ibkr", "state": "READY", "accounts": [
                    {"account": "ibkr:paper:DU1234567", "shown": "ibkr:paper:••••4567"}]},
                {"id": "tastytrade", "state": null, "accounts": []},
            ]})
        );
    }

    #[test]
    fn t_api_013_the_state_of_a_venue_has_the_name_that_core_gives_it() {
        use trading_types::VenueState as Core;
        let states = [
            Core::Disconnected {
                sign_in_refused: true,
            },
            Core::Connecting,
            Core::Authenticated,
            Core::Syncing,
            Core::ProtectionSweep,
            Core::Ready,
            Core::Degraded,
            Core::Down,
        ];
        let mut names = Vec::new();
        for state in states {
            let name = state.to_string();
            assert_eq!(to_value(VenueState::from(state)).unwrap(), json!(name));
            names.push(format!("\"{name}\""));
        }
        assert_eq!(
            VenueState::decl(&typescript_config()),
            format!("type VenueState = {};", names.join(" | "))
        );
    }

    #[test]
    fn t_api_130_the_risk_settings_stand_beside_the_capital_that_they_apply_to() {
        let reason = ShownReason::new(ReasonCode::NoEquity, &Map::new());
        let words = to_value(&reason).unwrap();
        let of = |risk_capital| AccountCapital {
            account: Masked(account()),
            risk_capital,
        };
        let settings = RiskSettings {
            values: BTreeMap::from([
                (
                    "risk.max_open_positions".to_owned(),
                    config::SettingValue::Int(5),
                ),
                ("risk.capital_cap".to_owned(), config::SettingValue::Unset),
            ]),
            accounts: vec![
                of(RiskCapital::Value(money("5000"))),
                of(RiskCapital::Unknown(reason)),
            ],
        };
        let shown = "ibkr:paper:••••4567";
        let five_thousand = json!({"amount": "5000.00", "currency": "USD"});
        assert_eq!(
            to_value(settings).unwrap(),
            json!({
                "values": {"risk.capital_cap": null, "risk.max_open_positions": 5},
                "accounts": [
                    {"account": shown, "risk_capital": {"value": five_thousand}},
                    {"account": shown, "risk_capital": {"unknown": words}},
                ],
            })
        );
        let cfg = &typescript_config();
        assert_eq!(
            [RiskSettings::decl(cfg), RiskCapital::decl(cfg)],
            [
                "type RiskSettings = { values: { [key in string]: SettingValue }, \
                 accounts: Array<AccountCapital>, };",
                "type RiskCapital = { \"value\": Amount } | { \"unknown\": ShownReason };",
            ]
        );
    }

    #[test]
    fn t_api_185_the_loss_counted_today_stands_beside_its_limit_in_each_book() {
        let real = BookLoss {
            loss: Some(money("250.5")),
            limit: money("1000"),
            used_pct: Some(Text("0.2505".parse().unwrap())),
            accounts: vec![AccountLoss {
                account: Masked(account()),
                loss: Some(money("250.5")),
                limit: Some(money("400")),
            }],
        };
        let dry_run = BookLoss {
            loss: None,
            limit: money("1000"),
            used_pct: None,
            accounts: vec![AccountLoss {
                account: Masked(account()),
                loss: None,
                limit: None,
            }],
        };
        let usd = |amount: &str| json!({"amount": amount, "currency": "USD"});
        let shown = "ibkr:paper:••••4567";
        assert_eq!(
            to_value(PerBook { real, dry_run }).unwrap(),
            json!({
                "real": {
                    "loss": usd("250.50"), "limit": usd("1000.00"), "used_pct": "0.2505",
                    "accounts": [
                        {"account": shown, "loss": usd("250.50"), "limit": usd("400.00")}],
                },
                "dry_run": {
                    "loss": null, "limit": usd("1000.00"), "used_pct": null,
                    "accounts": [{"account": shown, "loss": null, "limit": null}],
                },
            })
        );
    }

    #[test]
    fn t_api_061_the_dashboard_says_for_each_item_what_it_lacks_and_shows_today_by_book() {
        let missing = ShownReason::new(ReasonCode::VenueNotReady, &Map::new());
        let words = to_value(&missing).unwrap();
        let ready = |needed| ReadinessItem {
            needed,
            missing: None,
        };
        let summary = DashboardSummary {
            readiness: vec![
                ready(Needed::Engine),
                ReadinessItem {
                    needed: Needed::Venue(Word(VenueId::Ibkr)),
                    missing: Some(missing),
                },
                ready(Needed::Feed(Text(UnderlyingId::Spx))),
                ready(Needed::OptionHistory(Text(UnderlyingId::Qqq))),
            ],
            today: PerBook {
                real: Today {
                    net_pnl: Some(money("-12")),
                    open_positions: 2,
                    protected_positions: 1,
                    working_orders: 3,
                },
                dry_run: Today {
                    net_pnl: None,
                    open_positions: 0,
                    protected_positions: 0,
                    working_orders: 0,
                },
            },
        };
        assert_eq!(
            to_value(summary).unwrap(),
            json!({
                "readiness": [
                    {"item": "ENGINE", "missing": null},
                    {"item": "VENUE", "id": "ibkr", "missing": words},
                    {"item": "FEED", "id": "SPX", "missing": null},
                    {"item": "OPTION_HISTORY", "id": "QQQ", "missing": null},
                ],
                "today": {
                    "real": {
                        "net_pnl": {"amount": "-12.00", "currency": "USD"},
                        "open_positions": 2, "protected_positions": 1, "working_orders": 3,
                    },
                    "dry_run": {
                        "net_pnl": null,
                        "open_positions": 0, "protected_positions": 0, "working_orders": 0,
                    },
                },
            })
        );
    }

    fn invariant(scope: SafetyScope, reading: Measured) -> InvariantReading {
        InvariantReading {
            invariant: "unknown_orders".to_owned(),
            scope,
            tier: Word(InvariantTier::Scope),
            target: "0".to_owned(),
            warning: Some("1".to_owned()),
            critical: "≥ 3".to_owned(),
            reading,
        }
    }

    #[test]
    fn t_api_080_an_invariant_that_cannot_be_measured_has_no_value_and_is_not_on_target() {
        let on_target = Measured::OnTarget("0".to_owned());
        let single = InvariantReading {
            warning: None,
            ..invariant(SafetyScope::Platform, Measured::NotMeasured)
        };
        let answer = Invariants {
            invariants: vec![
                invariant(SafetyScope::Venue(Word(VenueId::Sim)), on_target),
                single,
            ],
        };
        assert_eq!(
            to_value(answer).unwrap(),
            json!({"invariants": [
                {"invariant": "unknown_orders", "scope": "VENUE", "key": "sim", "tier": "SCOPE",
                 "target": "0", "warning": "1", "critical": "≥ 3",
                 "reading": {"level": "ON_TARGET", "value": "0"}},
                {"invariant": "unknown_orders", "scope": "PLATFORM", "tier": "SCOPE",
                 "target": "0", "warning": null, "critical": "≥ 3",
                 "reading": {"level": "NOT_MEASURED"}},
            ]})
        );
        assert_eq!(
            Measured::decl(&typescript_config()),
            "type Measured = { \"level\": \"ON_TARGET\", \"value\": string } | \
             { \"level\": \"WARNING\", \"value\": string } | \
             { \"level\": \"CRITICAL\", \"value\": string } | { \"level\": \"NOT_MEASURED\" };"
        );
    }

    #[test]
    fn t_api_079_the_health_shows_what_is_not_there_yet_as_null() {
        let critical = Measured::Critical("3".to_owned());
        let age = |instrument, age_ms| FeedAge {
            instrument: Text(instrument),
            age_ms,
        };
        let mut health = Health {
            readiness: vec![ReadinessItem {
                needed: Needed::Engine,
                missing: None,
            }],
            feeds: vec![
                age(InstrumentId::Spx, Some(120)),
                age(InstrumentId::Vix, None),
            ],
            invariants: vec![invariant(SafetyScope::Platform, critical)],
            doctor: None,
        };
        let mut expected = json!({
            "readiness": [{"item": "ENGINE", "missing": null}],
            "feeds": [
                {"instrument": "SPX", "age_ms": 120}, {"instrument": "VIX", "age_ms": null}],
            "invariants": [
                {"invariant": "unknown_orders", "scope": "PLATFORM", "tier": "SCOPE",
                 "target": "0", "warning": "1", "critical": "≥ 3",
                 "reading": {"level": "CRITICAL", "value": "3"}}],
            "doctor": null,
        });
        assert_eq!(to_value(&health).unwrap(), expected);

        health.doctor = Some(DoctorReport {
            ran: "2026-11-12T09:00:00-05:00".to_owned(),
            checks: vec![DoctorCheck {
                check: DoctorItem::SecretStore,
                result: DoctorResult::Fail,
                found: "The keychain did not answer".to_owned(),
            }],
        });
        expected["doctor"] = json!({
            "ran": "2026-11-12T09:00:00-05:00",
            "checks": [
                {"check": "SECRET_STORE", "result": "FAIL", "found": "The keychain did not answer"}],
        });
        assert_eq!(to_value(&health).unwrap(), expected);
    }

    #[test]
    fn t_api_083_doctor_has_a_check_for_each_row_of_25_that_needs_no_broker() {
        let cfg = &typescript_config();
        assert_eq!(
            [DoctorItem::decl(cfg), DoctorResult::decl(cfg)],
            [
                "type DoctorItem = \"CLOCK_DRIFT\" | \"DISK_FREE\" | \"SECRET_STORE\" | \
                 \"POWER\" | \"ENGINE\";",
                "type DoctorResult = \"PASS\" | \"WARN\" | \"FAIL\";",
            ]
        );
    }

    #[test]
    fn t_api_081_the_latency_of_a_stage_has_its_four_percentiles_and_its_wait_apart() {
        let times = |p50_us| Percentiles {
            p50_us,
            p95_us: 40,
            p99_us: 80,
            p999_us: 160,
        };
        let latency = Latency {
            stages: vec![
                StageLatency {
                    stage: Word(Stage::Sized),
                    venue: None,
                    samples: 12,
                    took: times(20),
                    queued: Some(times(5)),
                },
                StageLatency {
                    stage: Word(Stage::VenueAck),
                    venue: Some(Word(VenueId::Sim)),
                    samples: 3,
                    took: times(30),
                    queued: None,
                },
            ],
        };
        let shown = |p50| json!({"p50_us": p50, "p95_us": 40, "p99_us": 80, "p999_us": 160});
        assert_eq!(
            to_value(latency).unwrap(),
            json!({"stages": [
                {"stage": "sized", "venue": null, "samples": 12, "took": shown(20),
                 "queued": shown(5)},
                {"stage": "venue_ack", "venue": "sim", "samples": 3, "took": shown(30),
                 "queued": null},
            ]})
        );
    }

    /// Both got through a trial in M0. The envelope is read alike for every command.
    #[test]
    fn a_command_with_a_malformed_key_or_an_unknown_field_is_refused() {
        let command = |key: &str, body: Value| {
            let id = "019b76da-a87b-7f5a-875c-a9ea93f1edc5";
            let command = json!({"command_id": id, "idempotency_key": key, "body": body});
            let read = CommandEnvelope::<SetKillSwitch>::read(command);
            read.map_err(|refusal| to_value(refusal).unwrap()["evidence"]["field"].clone())
        };
        let key = "0f".repeat(32);
        let body = || json!({"engaged": true});
        assert!(command(&key, body()).unwrap().body.engaged);
        for malformed in ["", "0f", &key.to_uppercase(), &format!("{key}0f")] {
            assert_eq!(command(malformed, body()).unwrap_err(), "idempotency_key");
        }
        let unknown = command(&key, json!({"engaged": true, "now": true}));
        assert_eq!(unknown.unwrap_err(), "body");
    }
}
