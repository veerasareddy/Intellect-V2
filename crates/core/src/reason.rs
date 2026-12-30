//! The reason registry (05 §5): every reason code a refusal may carry (REQ-A-018).

use crate::num::{CurrencyCode, Money, Pct, Px, Reading};
use crate::stored::stored_as_text;
use crate::time::TsNs;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

mod error;
pub use error::ReasonError;

/// The registry's entry of one code.
#[derive(Debug)]
pub struct Entry {
    pub code: &'static str,
    pub category: Category,
    /// A template: `{name}` stands for a value of the refusal.
    pub text: &'static str,
    pub evidence_schema: &'static [Field],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Signal,
    Risk,
    Protection,
    Venue,
    Config,
    Mode,
    Accounting,
    System,
}

/// One field of an evidence schema.
#[derive(Debug)]
pub struct Field {
    pub name: &'static str,
    pub kind: Kind,
    /// The field is always there, but it can say that there is no value.
    pub may_be_absent: bool,
}

/// What a field of an evidence schema holds: the kinds of `EvidenceValue` but `Absent`.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    /// What the text is, in the words of 05 §5: `text`, or the date or the identity it writes.
    Text(&'static str),
    Integer,
    Money,
    Price,
    Percent,
    Reading,
    At,
    Flag,
    /// A list of texts, each of them as in `Text`.
    Texts(&'static str),
    /// A list whose every item has these fields.
    Items(&'static [Field]),
}

const fn field(name: &'static str, kind: Kind) -> Field {
    Field {
        name,
        kind,
        may_be_absent: false,
    }
}

const fn text(name: &'static str) -> Field {
    field(name, Kind::Text("text"))
}

/// Why something was refused or did not happen: a registered code, and the evidence from which its
/// text is built.
///
/// Nothing refuses a reason whose evidence does not fit, because the refusal itself would be lost.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reason {
    pub code: ReasonCode,
    pub evidence: Evidence,
}

/// The values by the names of their fields, so that a record can still be read when the schema of
/// its code has got another field.
pub type Evidence = BTreeMap<String, EvidenceValue>;

/// A value of the evidence. The journal stores the position in this list, so a new kind goes at
/// its end. In JSON it is the value itself, which only the schema can read back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub enum EvidenceValue {
    /// An account stands here in its masked form only.
    Text(String),
    /// A count, or a duration whose unit is in the name of the field.
    Integer(i64),
    Money(Money),
    Price(Px),
    /// 0.03 is 3 %.
    Percent(Pct),
    Reading(Reading),
    At(TsNs),
    Flag(bool),
    /// There is no value. It is said and never left out, and it is not zero.
    Absent,
    Texts(Vec<String>),
    Items(Vec<Evidence>),
}

impl Reason {
    pub fn new<const N: usize>(code: ReasonCode, evidence: [(&str, EvidenceValue); N]) -> Self {
        let evidence = evidence.map(|(name, value)| (name.to_owned(), value));
        Self {
            code,
            evidence: evidence.into(),
        }
    }

    /// Whether the evidence has exactly the fields of the code's schema, each of its kind. The test
    /// of every refusal path asks this (T-A-018).
    pub fn fits_schema(&self) -> bool {
        fits(self.code.entry().evidence_schema, &self.evidence)
    }
}

fn fits(schema: &[Field], evidence: &Evidence) -> bool {
    let value_fits = |field: &Field| {
        let Some(value) = evidence.get(field.name) else {
            return false;
        };
        if *value == EvidenceValue::Absent {
            return field.may_be_absent;
        }
        match field.kind {
            Kind::Text(_) => matches!(value, EvidenceValue::Text(_)),
            Kind::Integer => matches!(value, EvidenceValue::Integer(_)),
            Kind::Money => matches!(value, EvidenceValue::Money(_)),
            Kind::Price => matches!(value, EvidenceValue::Price(_)),
            Kind::Percent => matches!(value, EvidenceValue::Percent(_)),
            Kind::Reading => matches!(value, EvidenceValue::Reading(_)),
            Kind::At => matches!(value, EvidenceValue::At(_)),
            Kind::Flag => matches!(value, EvidenceValue::Flag(_)),
            Kind::Texts(_) => matches!(value, EvidenceValue::Texts(_)),
            Kind::Items(schema) => {
                matches!(value, EvidenceValue::Items(items)
                    if items.iter().all(|item| fits(schema, item)))
            }
        }
    };
    evidence.len() == schema.len() && schema.iter().all(value_fits)
}

impl Serialize for EvidenceValue {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        /// The two texts of an amount (05 §2).
        #[derive(Serialize)]
        struct Amount {
            amount: String,
            currency: CurrencyCode,
        }

        if !to.is_human_readable() {
            return Self::serialize(self, to);
        }
        match self {
            Self::Text(text) => to.serialize_str(text),
            Self::Integer(number) => to.serialize_i64(*number),
            Self::Money(money) => Amount {
                amount: money.amount_text(),
                currency: money.currency(),
            }
            .serialize(to),
            Self::Price(price) => to.collect_str(price),
            Self::Percent(percent) => to.collect_str(percent),
            Self::Reading(reading) => to.collect_str(reading),
            Self::At(time) => time.serialize(to),
            Self::Flag(flag) => to.serialize_bool(*flag),
            Self::Absent => to.serialize_none(),
            Self::Texts(texts) => texts.serialize(to),
            Self::Items(items) => items.serialize(to),
        }
    }
}

impl<'de> Deserialize<'de> for EvidenceValue {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        if from.is_human_readable() {
            // The text "4.25" can be a price or a word.
            return Err(D::Error::custom("evidence in JSON does not say its kinds"));
        }
        Self::deserialize(from)
    }
}

/// Makes the codes and their entries from one list, so that no code can lack its entry.
macro_rules! registry {
    ($($variant:ident: $code:literal, $category:ident, $text:literal, $schema:expr;)+) => {
        /// A registered reason code. It prints and parses as the text of 05 §5.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum ReasonCode {
            $($variant,)+
        }

        impl ReasonCode {
            const ALL: &[Self] = &[$(Self::$variant,)+];

            pub fn entry(self) -> &'static Entry {
                match self {
                    $(Self::$variant => {
                        const ENTRY: &Entry = &Entry {
                            code: $code,
                            category: Category::$category,
                            text: $text,
                            evidence_schema: $schema,
                        };
                        ENTRY
                    })+
                }
            }
        }
    };
}

// A code is added here only after its full entry is written in 05 §5.
registry! {
    InvalidShape: "INVALID_SHAPE", System,
        "Intellect could not read a part of this request, so the request changed nothing. If you \
         typed a value, correct it; if not, open the page again",
        &[text("field"), text("problem")];
    // `kind` is a plain noun, here and in the next one.
    UnknownId: "UNKNOWN_ID", System,
        "Intellect cannot use this {kind}: it is not there, or something newer has replaced it. \
         The request changed nothing. Open the page again and repeat the step",
        &[text("kind"), text("id")];
    OutOfScope: "OUT_OF_SCOPE", System,
        "Intellect does not work with the {kind} {value}. The list is fixed on purpose. Choose one \
         from the list",
        &[text("kind"), text("value")];
    // `target` is the definition id, or the text `config` for a settings draft: such a draft can
    // span sections (19 §4), so each problem names its field.
    ConfigValidationFailed: "CONFIG_VALIDATION_FAILED", Config,
        "Nothing was changed: {count} value(s) cannot be used as they are. Each one is named with \
         its reason. Correct them and save again",
        &[
            text("target"),
            field("problems", Kind::Items(&[text("field"), text("problem")])),
        ];
    // `halt_reason` is an invariant name of 20.
    HaltedResumeRequired: "HALTED_RESUME_REQUIRED", Mode,
        "Intellect has halted, because one of its own checks failed. It takes no new entry and no \
         change until you press Resume at the top of the page. You can still close positions and \
         cancel orders. The cause is shown there and has to be gone first. If you have just sent a \
         change, check after the Resume whether it was stored",
        &[text("halt_reason")];

    // `age` is "no time" when the Greeks have neither a source time nor a receive time.
    GreeksStale: "GREEKS_STALE", Signal,
        "The Greeks of this strike are too old to judge it by ({age}; the limit is {limit_ms} ms), \
         so it is not traded. This is the rule working. Nothing to do: the next signal is checked \
         again",
        &[
            field("contract", Kind::Text("ContractId")),
            text("age"),
            field("limit_ms", Kind::Integer),
        ];
    NoSeriesToday: "NO_SERIES_TODAY", Signal,
        "{instrument} has no {trading_class} options that expire on {session_date}, so nothing is \
         traded on it in this session. This is the rule working. Nothing to do",
        &[
            field("instrument", Kind::Text("InstrumentId")),
            text("trading_class"),
            field("session_date", Kind::Text("date")),
        ];
    // `venue_code` is "none" when the venue sent no code. Its own text is a field of the order.
    VenueRejected: "VENUE_REJECTED", Venue,
        "{venue} did not accept the order (code {venue_code}). Read what the broker wrote beside \
         this message, and ask the broker when it is not clear",
        &[field("venue", Kind::Text("VenueId")), text("venue_code")];

    // `plan` is the plan's id, in the next two as well. 05 §5 lists the values of each `cause`.
    PlanCapitalUnknown: "PLAN_CAPITAL_UNKNOWN", Risk,
        "Intellect does not know how much money the wealth plan {plan} may use in {environment}, \
         so it starts no automated trade on it. The Wealth page names the cause and what to do",
        &[text("plan"), text("environment"), text("cause")];
    TradesNotFinal: "TRADES_NOT_FINAL", Accounting,
        "{count} trade(s) on the wealth plan {plan} in {environment} are not finished, and its \
         book can be opened or reset only when all are. This is the rule working. Try again when \
         they are closed and their fees are final",
        &[
            text("plan"),
            text("environment"),
            field("trades", Kind::Texts("TradeId")),
        ];
    WealthCommandRefused: "WEALTH_COMMAND_REFUSED", Accounting,
        "This step does not fit the book of the wealth plan {plan} in {environment} as it stands, \
         so nothing was posted. The Wealth page shows whether the book is open and whether there \
         is a difference to repair",
        &[text("plan"), text("environment"), text("kind"), text("cause")];

    BundleNotReadable: "BUNDLE_NOT_READABLE", Config,
        "This file is not a complete settings export of Intellect, or it was damaged. Nothing was \
         changed. Choose another file, or export the settings again",
        &[text("problem")];

    // The list of what is open, with the token that confirms it (19 §4). An account stands in it
    // in its masked form only.
    StopNeedsConfirmation: "STOP_NEEDS_CONFIRMATION", Mode,
        "When Intellect closes, it no longer watches your positions, and only what rests at the \
         broker stays. Check the list of what is open, then confirm, or let Intellect run on",
        &[
            text("token"),
            field("in_session_window", Kind::Flag),
            field("state_known", Kind::Flag),
            field("positions", Kind::Items(&[
                field("position", Kind::Text("ExposureKey")),
                text("side"),
                field("qty", Kind::Text("Qty")),
                field("simulated", Kind::Flag),
                text("protection"),
            ])),
            field("orders", Kind::Items(&[
                field("order_id", Kind::Text("OrderId")),
                field("account", Kind::Text("AccountRef")),
                field("contract", Kind::Text("ContractId")),
                text("side"),
                field("open_qty", Kind::Text("Qty")),
                field("simulated", Kind::Flag),
                text("state"),
                text("at_stop"),
            ])),
            field("venues_not_ready", Kind::Texts("VenueId")),
            Field { name: "halt", kind: Kind::Text("text"), may_be_absent: true },
            field("fees_not_final", Kind::Integer),
        ];
    // `action` is "Releasing the kill switch" or "Turning live Dry Run off", and `auto_orders` the
    // text of the Auto chip as it will be (16 §6).
    ConfirmationRequired: "CONFIRMATION_REQUIRED", Mode,
        "{action} lets new entries start again ({environment}, {auto_orders}, {active_strategies} \
         active strategies). Confirm it, or leave it as it is",
        &[
            text("action"),
            text("environment"),
            text("auto_orders"),
            field("active_strategies", Kind::Integer),
        ];
    PlatformStopping: "PLATFORM_STOPPING", Mode,
        "Intellect is stopping, so this is not possible now. If its window asks whether to quit or \
         to keep running, answer there; otherwise there is nothing to do",
        &[field("began_ts_ns", Kind::Integer)];
    DiskSpaceLow: "DISK_SPACE_LOW", System,
        "Only {free_mb} MB are free on the disk that holds Intellect's data. At {limit_mb} MB or \
         less no new entry is taken, so that every order can still be recorded; exits go on. Free \
         some disk space",
        &[field("free_mb", Kind::Integer), field("limit_mb", Kind::Integer)];
    // `venue` is the broker's name, or "The paper account" when a paper setting needs one (16 §4a).
    // `state` says in plain words where the connection stands.
    VenueNotReady: "VENUE_NOT_READY", Venue,
        "{venue} is not ready: {state}. No new order goes there, and none is sent anywhere else. \
         Nothing to do while it connects; otherwise connect it in Config, Brokers & Routing",
        &[text("venue"), text("state")];

    // No text and no evidence from here to `OWNER_SECRET_MISSING` holds a password, a code or a
    // secret.
    NotLoggedIn: "NOT_LOGGED_IN", System,
        "The app is locked. Sign in to go on",
        &[text("operation")];
    ReauthRequired: "REAUTH_REQUIRED", System,
        "This step asks for your password again, and for the code of your authenticator app if you \
         use one. Enter them to go on",
        &[text("operation")];
    SignInRefused: "SIGN_IN_REFUSED", System,
        "That entry is not right. Check it and try again. If the password or the authenticator is \
         lost, use your recovery code",
        &[field("wrong_in_a_row", Kind::Integer)];
    SignInWait: "SIGN_IN_WAIT", System,
        "Too many wrong entries. Try again in {seconds_left} seconds",
        &[field("seconds_left", Kind::Integer)];
    OwnerExists: "OWNER_EXISTS", System,
        "Intellect already has an owner on this computer. Sign in, or use the recovery code",
        &[text("operation")];
    // 05 §5 lists the values of `problem`, and in the next one its pairs with `next_step`.
    PasswordNotAccepted: "PASSWORD_NOT_ACCEPTED", System,
        "The new password was not accepted: {problem}. Enter it again",
        &[text("problem")];
    SecretStoreUnavailable: "SECRET_STORE_UNAVAILABLE", System,
        "Intellect cannot use the password store of this computer: {problem}. {next_step}, then \
         try again",
        &[text("problem"), text("next_step")];
    OwnerSecretMissing: "OWNER_SECRET_MISSING", System,
        "The sign-in of this install is no longer stored on this computer, so neither the password \
         nor the recovery code can work. If you have open positions, first cancel their resting \
         orders and close them in your broker's own app. Then end Intellect, move its data folder \
         away, keep it, and start again with a new one",
        &[text("data_folder")];
    NotSimulatorMode: "NOT_SIMULATOR_MODE", Mode,
        "No sample day or recorded session is open. Choose one first",
        &[text("action")];
    SessionLoaded: "SESSION_LOADED", Mode,
        "This cannot be changed while a session is played. Leave the session first, or quit the \
         app and open it again",
        &[text("operation"), text("session")];
    // `blocking` has one line for each account with what keeps it from being flat.
    ReplayNotFlat: "REPLAY_NOT_FLAT", Mode,
        "A session can be played only while every linked broker is connected and has nothing open, \
         because the app watches no broker during it. This is the rule working. Try again when \
         that is so",
        &[field("blocking", Kind::Texts("text"))];
    EngineStopped: "ENGINE_STOPPED", System,
        "The engine has stopped. Stops are not running. Check your positions at your broker now. \
         It is not known whether your request was carried out. Quit the app, open it again and \
         check",
        &[text("operation")];
    // `version` is 0 when no version could be found.
    ConfigNotReadable: "CONFIG_NOT_READABLE", Config,
        "The stored settings could not be read, and nothing was changed. Quit the app and open it \
         again. If this comes back, keep the data folder as it is and save a support bundle",
        &[field("version", Kind::Integer), text("problem")];
    NoEquity: "NO_EQUITY", Risk,
        "No {environment} account of a broker is linked and no session is played, so there is no \
         capital to judge this trade by. Connect one, or play a session with a capital that you \
         type",
        &[field("instrument", Kind::Text("InstrumentId")), text("environment")];

    // `session_date` is the session that has ended, and `next_open` has its time and zone in it.
    // 05 §5 lists the values of `next_step`.
    SessionClosed: "SESSION_CLOSED", System,
        "{instrument} has no open session now. The next one opens at {next_open}. {next_step}",
        &[
            field("instrument", Kind::Text("InstrumentId")),
            field("session_date", Kind::Text("date")),
            text("next_open"),
            text("next_step"),
        ];
    NoSessionToReplay: "NO_SESSION_TO_REPLAY", Config,
        "No stored session holds everything this draft reads, so it could not be tried out. \
         Missing: {missing}. Preview it again when such a session is stored; until then it cannot \
         be applied",
        &[field("missing", Kind::Texts("InstrumentId"))];
    RiskCommittedOverCapital: "RISK_COMMITTED_OVER_CAPITAL", Risk,
        "The open trades on {account} can lose more than its risk capital allows now ({committed} \
         of {capital}), so no new trade is taken on any account. Stops and exits go on. Nothing to \
         do: entries start again when enough of these trades have closed",
        &[
            text("account"),
            field("committed", Kind::Money),
            field("capital", Kind::Money),
        ];
    // `from` and `to` are the first and the last date of the instrument's calendar.
    CalendarUnknown: "CALENDAR_UNKNOWN", System,
        "Intellect has no trading hours of {instrument} for this date, so nothing is traded on it. \
         Its calendar goes from {from} to {to}. If the date is not between them, install the newest \
         version of Intellect. Otherwise there is nothing to do",
        &[
            field("instrument", Kind::Text("InstrumentId")),
            field("from", Kind::Text("date")),
            field("to", Kind::Text("date")),
        ];
    // `held` is the `series_version` of the position, `newest` that of the refused record.
    SeriesChangeWithExposure: "SERIES_CHANGE_WITH_EXPOSURE", System,
        "A change of the {class} options that expire on {expiry} was refused, because you have an \
         open position in them and it would settle, count or deliver in another way. The position \
         keeps the terms it was opened with. This is the rule working. Nothing to do: the change \
         can be used when the position is closed",
        &[
            field("class", Kind::Text("OptionClass")),
            field("expiry", Kind::Text("date")),
            field("held", Kind::Integer),
            field("newest", Kind::Integer),
        ];
    // `late_ms` is the time between the end of the approval and the moment of sending.
    IntentExpired: "INTENT_EXPIRED", Risk,
        "This order was not sent, because its approval had already ended ({late_ms} ms before). An \
         approval is good for a short time only, so that no order goes out on old prices. This is \
         the rule working. Nothing to do",
        &[field("late_ms", Kind::Integer)];
    // 05 §5 lists the two values of `cause`.
    IntentVoid: "INTENT_VOID", Risk,
        "This order was not sent, because its price had moved after the approval. No part of it can \
         fill. This is the rule working. Nothing to do",
        &[text("cause")];
    // Beside what was asked for stands the most that is allowed now. A limit is missing when the
    // order asks for the market price.
    IntentTermsChanged: "INTENT_TERMS_CHANGED", Risk,
        "This asks for other terms than were approved, so nothing was sent, and an order that \
         works stays as it is. The number of contracts and the limit of an approved order can \
         only go down. This is the rule working. Nothing to do",
        &[
            field("allowed_qty", Kind::Integer),
            field("asked_qty", Kind::Integer),
            Field { name: "allowed_limit", kind: Kind::Price, may_be_absent: true },
            Field { name: "asked_limit", kind: Kind::Price, may_be_absent: true },
        ];
    ChangeUnanswered: "CHANGE_UNANSWERED", Venue,
        "{venue} has not said whether it took the change of this order, and the order still works \
         as it was before. The change can still take effect, so Intellect counts the larger of \
         both quantities until it knows. Nothing to do",
        &[field("venue", Kind::Text("VenueId"))];
    AccountSubmitHold: "ACCOUNT_SUBMIT_HOLD", Venue,
        "This order was not sent, and no part of it can fill. {venue} has not said what became of \
         an earlier order on this account, and that one can still fill. Until Intellect has \
         looked for it at the broker, no other order goes there, because the two could be taken \
         for each other. Cancels still go out. This is the rule working. Nothing to do",
        &[field("venue", Kind::Text("VenueId"))];
    // `path` is the place in the definition, here and in the next one (19 §4).
    RuleUnsupported: "RULE_UNSUPPORTED", Config,
        "This version of Intellect does not have one of the conditions, so nothing was changed. \
         Take that condition out, or choose another one from the list, and check again",
        &[text("path"), text("rule_type")];
    RuleParameterInvalid: "RULE_PARAMETER_INVALID", Config,
        "A value in one of the conditions cannot be used, so nothing was changed. The value and \
         what is allowed in its place stand beside this. Correct it and check again",
        &[text("path"), text("allowed"), text("got")];
    // 05 §5 lists the two forms of `cause`.
    TradeWindowClosed: "TRADE_WINDOW_CLOSED", Signal,
        "No entry is made now, because {cause}. This is the rule working. Nothing to do",
        &[text("cause")];
    // `last_trade` is the close of the bar whose signal gave that trade or that proposal.
    SignalCooling: "SIGNAL_COOLING", Signal,
        "This signal was not traded, because this strategy has traded the same signal, or was \
         about to, less than {cooldown_minutes} minutes before. This is the rule working. Nothing \
         to do: after that time the next signal counts again",
        &[
            field("strategy", Kind::Text("StrategyId")),
            field("scanner", Kind::Text("ScannerId")),
            field("instrument", Kind::Text("InstrumentId")),
            text("direction"),
            field("last_trade", Kind::At),
            field("cooldown_minutes", Kind::Integer),
        ];
    // `path` is the place in the definition of the strategy.
    StrategyRuleFailed: "STRATEGY_RULE_FAILED", Signal,
        "This signal was not traded, because the check \"Only if\" of this strategy did not pass. \
         What each of its {count} condition(s) gave is listed beside this. This is the rule \
         working. Nothing to do",
        &[
            field("strategy", Kind::Text("StrategyId")),
            field("conditions", Kind::Items(&[text("path"), text("rule_type"), text("result")])),
        ];
    // `delta` is that of the nearest strike. Both are none when no strike of that side has a delta.
    NoStrikeInTolerance: "NO_STRIKE_IN_TOLERANCE", Signal,
        "No {direction} option of {instrument} has a delta near enough to the one that this \
         strategy asks for, so nothing is traded. This is the rule working. Nothing to do: the \
         next signal is checked again",
        &[
            field("instrument", Kind::Text("InstrumentId")),
            text("direction"),
            field("target_delta", Kind::Reading),
            field("tolerance", Kind::Reading),
            Field { name: "nearest", kind: Kind::Text("ContractId"), may_be_absent: true },
            Field { name: "delta", kind: Kind::Reading, may_be_absent: true },
        ];
    // 05 §5 lists the values of `state` and the forms of each `cause`, here and in the next two.
    QuoteNotQualified: "QUOTE_NOT_QUALIFIED", Signal,
        "The quote of this contract cannot be used for an order now, because {cause}, so no order \
         is sent on it. This is the rule working. Nothing to do: the next check looks at the \
         quote again",
        &[field("contract", Kind::Text("ContractId")), text("state"), text("cause")];
    FeedStale: "FEED_STALE", Signal,
        "The market data of {instrument} is not live: it is {feed}. So no new trade is made on it. \
         Stops and exits go on. This is the rule working. Nothing to do: entries go on when the \
         data is live again. If it lasts, look at the connection in Config, Brokers & Routing",
        &[field("instrument", Kind::Text("InstrumentId")), text("feed")];
    // `ready_pct` is absent while no option of the instrument is known.
    HistoryNotReady: "HISTORY_NOT_READY", Signal,
        "The price history of the options of {instrument} is not complete enough for a new trade. \
         Stops and exits go on. This is the rule working. Nothing to do",
        &[
            field("instrument", Kind::Text("InstrumentId")),
            Field { name: "ready_pct", kind: Kind::Percent, may_be_absent: true },
            field("gate_pct", Kind::Percent),
        ];
    VogInsufficientData: "VOG_INSUFFICIENT_DATA", Signal,
        "This strike has {cause}, so it is not traded. {next_step}",
        &[
            field("bars", Kind::Integer),
            field("required", Kind::Integer),
            field("contract", Kind::Text("ContractId")),
            text("cause"),
            text("next_step"),
        ];
    // `path` is the place in the definition of the strategy.
    VogNoGo: "VOG_NO_GO", Signal,
        "This strike is not traded, because {cause}. This is the rule working. Nothing to do: the \
         next signal is checked again",
        &[
            field("strategy", Kind::Text("StrategyId")),
            field("contract", Kind::Text("ContractId")),
            text("cause"),
            field("conditions", Kind::Items(&[text("path"), text("rule_type"), text("result")])),
        ];
    // `contract` is none when the signal names no strike.
    DuplicateSignal: "DUPLICATE_SIGNAL", Signal,
        "This signal was not judged, because this strategy has had the same signal before, and one \
         signal makes one trade at most. This is the rule working. Nothing to do: the first one has \
         a record of its own",
        &[
            field("strategy", Kind::Text("StrategyId")),
            field("scanner", Kind::Text("ScannerId")),
            field("instrument", Kind::Text("InstrumentId")),
            text("direction"),
            Field { name: "contract", kind: Kind::Text("ContractId"), may_be_absent: true },
            field("bar_close", Kind::At),
        ];
    // An adjustment (REQ-CFG-010) has the same three values beside its code.
    AdjustedToTick: "ADJUSTED_TO_TICK", Config,
        "This price was put onto a price step that the contract can be ordered at. The price of an \
         entry goes down to the step, and that of a target goes up. The price before and the price \
         after stand beside this. This is the rule working. Nothing to do",
        &[
            text("field"),
            field("configured", Kind::Price),
            field("applied", Kind::Price),
        ];
    QtyRoundedDown: "QTY_ROUNDED_DOWN", Config,
        "What this trade may lose is enough for {configured} contracts, and only whole contracts \
         can be ordered. So its size was rounded down to {applied}. This is the rule working. \
         Nothing to do",
        &[
            text("field"),
            text("configured"),
            field("applied", Kind::Integer),
        ];
    OrderUnknown: "ORDER_UNKNOWN", Venue,
        "No new entry goes out on this contract. It is not certain what became of an earlier order \
         on it at {venue}, and that one can still fill. This is the rule working. Intellect goes \
         on by itself once it is certain. If that takes more than a few minutes, look for that \
         order in the app of your broker and tell Intellect what you found. New entries on this \
         contract can still wait until it expires. If that order was a sell, look there too \
         whether the position has a stop",
        &[
            field("venue", Kind::Text("VenueId")),
            field("contract", Kind::Text("ContractId")),
        ];
    ChangeRefused: "CHANGE_REFUSED", Venue,
        "{venue} did not take the change of this order (code {venue_code}). The order still works \
         as it was before the change. Read what the broker wrote beside this message. If you want \
         other terms, cancel the order and place a new one",
        &[field("venue", Kind::Text("VenueId")), text("venue_code")];
    // `cause` is who wanted it dead, by the name of the cause.
    CancelledBeforeSend: "CANCELLED_BEFORE_SEND", Risk,
        "This order was cancelled before it was sent. Nothing went to the broker, and no part of \
         it can fill. This is the rule working. Nothing to do",
        &[text("cause")];
    // 05 §5 lists the values of `missing`.
    ProtectionStateUnknown: "PROTECTION_STATE_UNKNOWN", Protection,
        "Intellect does not know enough about the target sell of {contract} to place one now, so \
         nothing was placed. It goes on as soon as it knows. Nothing to do at first. If it takes \
         long, look at the position and its orders in the app of your broker",
        &[field("contract", Kind::Text("ContractId")), text("missing")];
    // Each of `sells` can still fill. `order` is its id, or that of the broker when Intellect did
    // not send it.
    SellWouldExceedLong: "SELL_WOULD_EXCEED_LONG", Protection,
        "A sell of {asked_qty} on {contract} was not sent, because together with the sells that \
         can still fill it could sell more than you hold. There is room for {room_qty} now. This \
         is the rule working. What Intellect sells by itself is tried again when there is room; \
         after a refusal that can take a short pause. If one of the other sells is your own at the \
         broker, cancel it there to make room",
        &[
            field("contract", Kind::Text("ContractId")),
            field("asked_qty", Kind::Integer),
            field("room_qty", Kind::Integer),
            field("sells", Kind::Items(&[text("order"), field("qty", Kind::Integer)])),
        ];
    // `long_qty` is what is held by the executions, and `sells` is as above.
    SellOverlap: "SELL_OVERLAP", Protection,
        "Nothing new goes out on {contract}. The sells that can still fill there are for more than \
         you hold, or an order there has the mark of Intellect and Intellect has no record of it. \
         Intellect cancels those of its own sells that are too many, and goes on when they are \
         gone. Look at the orders on this contract in the app of your broker. If one of them is \
         your own and you do not want it, cancel it there",
        &[
            field("contract", Kind::Text("ContractId")),
            field("long_qty", Kind::Integer),
            field("sells", Kind::Items(&[text("order"), field("qty", Kind::Integer)])),
        ];
    // `cause` says in plain words what differs, or that money is missing.
    ExposureReconciling: "EXPOSURE_RECONCILING", Accounting,
        "What your broker shows on {contract} and what Intellect has written do not agree: \
         {cause}. Until they do, nothing new is bought there, and no more is sold than both leave. \
         Other contracts are not touched. This ends by itself when the two agree again. If it \
         stays, compare the contract with the app of your broker",
        &[field("contract", Kind::Text("ContractId")), text("cause")];
    // `broker_qty` is below zero for a short, and absent while the broker has not said it since the
    // last execution.
    BuybackShortNotConfirmed: "BUYBACK_SHORT_NOT_CONFIRMED", Protection,
        "Nothing was bought on {contract}. Intellect counts {short_qty} sold too many there, and \
         your broker has not confirmed that. A buy could open a new position. Intellect asks the \
         broker by itself. Order it again when the broker shows the short, or close it in the app \
         of your broker",
        &[
            field("contract", Kind::Text("ContractId")),
            field("short_qty", Kind::Integer),
            Field { name: "broker_qty", kind: Kind::Integer, may_be_absent: true },
        ];
    BuybackCompetingOrder: "BUYBACK_COMPETING_ORDER", Protection,
        "Nothing was bought on {contract}, because the buy {order} can still fill there. Two buys \
         together could buy more than what was sold too many. Cancel that one first, and order \
         again when it is gone",
        &[field("contract", Kind::Text("ContractId")), text("order")];
    TargetProvenanceBroken: "TARGET_PROVENANCE_BROKEN", Protection,
        "This trade does not say at which profit it is sold, so Intellect has placed no target \
         sell of {contract}. It takes none from the settings of today. You can sell the position \
         on the Positions page",
        &[field("contract", Kind::Text("ContractId"))];
    KillSwitch: "KILL_SWITCH", Mode,
        "The kill switch is on, so no new entry is taken. Positions stay open, and their stops and \
         exits go on. Release it at the top of the page when new entries may start again",
        &[text("platform_mode")];
    PlatformNotReady: "PLATFORM_NOT_READY", Mode,
        "Intellect is still getting ready, so this is not possible yet. Nothing to do: it goes on \
         by itself as soon as its start has finished",
        &[text("platform_mode")];
    DefinitionArchived: "DEFINITION_ARCHIVED", Config,
        "Nothing was changed, because this step needs something that is archived. What it is \
         stands beside this. An archived scanner or strategy never runs, and it can still be read. \
         If you want to use it again, restore it: it comes back as a draft. If it is a scanner that \
         your strategy names, you can also take it out of the list of that strategy",
        &[field("archived", Kind::Items(&[text("id"), text("name")]))];
    // Those in the state ACTIVE or PAUSED whose applied version names the scanner.
    DefinitionReferenced: "DEFINITION_REFERENCED", Config,
        "This scanner was not archived, because {count} of your strategies listen(s) to it. They \
         are named beside this. Take the scanner out of each of them and apply the change, or \
         archive them first. Then archive the scanner",
        &[
            field("scanner", Kind::Text("ScannerId")),
            field(
                "strategies",
                Kind::Items(&[
                    field("id", Kind::Text("StrategyId")),
                    text("name"),
                    text("state"),
                    field("version", Kind::Integer),
                ]),
            ),
        ];
    NoDraft: "NO_DRAFT", Config,
        "Nothing was discarded, because no draft waits here. What you applied last is unchanged. \
         Nothing to do",
        &[text("id")];
    NeverApplied: "NEVER_APPLIED", Config,
        "This draft was not discarded, because it has never been applied, so there is nothing that \
         would take its place. If you do not need it, archive it",
        &[text("id")];
    // The versions that made the signal. Those that run now are others, or none.
    StrategyNotActive: "STRATEGY_NOT_ACTIVE", Signal,
        "This signal is not traded, because the strategy was paused, archived or edited after the \
         signal came. This is the rule working. Nothing to do",
        &[
            field("strategy", Kind::Text("StrategyId")),
            field("strategy_version", Kind::Integer),
            field("scanner", Kind::Text("ScannerId")),
            field("scanner_version", Kind::Integer),
        ];
    ScannerNotActive: "SCANNER_NOT_ACTIVE", Signal,
        "This signal is not traded, because the scanner that gave it was paused, archived or \
         edited after the signal came. This is the rule working. Nothing to do",
        &[
            field("strategy", Kind::Text("StrategyId")),
            field("strategy_version", Kind::Integer),
            field("scanner", Kind::Text("ScannerId")),
            field("scanner_version", Kind::Integer),
        ];
    SlotCapacityExceeded: "SLOT_CAPACITY_EXCEEDED", Config,
        "Your data provider cannot deliver all the prices that would be needed. It delivers up to \
         {capacity} at the same time, {in_use} are in use, and this would add {added}. Pause or \
         archive a scanner or a strategy that you do not need, and try again",
        &[
            field("capacity", Kind::Integer),
            field("in_use", Kind::Integer),
            field("added", Kind::Integer),
        ];
    PreviewRequired: "PREVIEW_REQUIRED", Config,
        "This draft was not applied, because it was never previewed, or it has changed since its \
         last preview. Preview it, and look at what it would have done. Then apply it",
        &[text("id")];
    // 05 §5 lists the pairs of `missing` and `cause`.
    LadderSkipped: "LADDER_SKIPPED", Protection,
        "The stop of {contract} sells at the market price at once and sets no limit, because \
         {cause}. This is the rule working. Nothing to do",
        &[
            field("contract", Kind::Text("ContractId")),
            text("missing"),
            text("cause"),
        ];
    MarketSellRefusedLiveSell: "MARKET_SELL_REFUSED_LIVE_SELL", Protection,
        "The exit of {contract} waits. It is not certain what became of an earlier sell of it, \
         {order_id}, and that one can still fill. A second sell beside it could sell more than you \
         hold. This is the rule working. The exit goes on by itself once that is certain. If it \
         takes more than a few minutes, look for that sell in the app of your broker and tell \
         Intellect what you found",
        &[
            field("contract", Kind::Text("ContractId")),
            field("order_id", Kind::Text("OrderId")),
            text("state"),
        ];
    NoDurableRecord: "NO_DURABLE_RECORD", Protection,
        "The exit of {contract} waits, because Intellect cannot store what it is about to do, and \
         it sends nothing that it has not stored. It goes on by itself once it can. Look whether \
         the disk of this computer is full. If the position has to be closed now, close it in the \
         app of your broker",
        &[field("contract", Kind::Text("ContractId"))];
    OrderOfRunningExit: "ORDER_OF_RUNNING_EXIT", Protection,
        "The price of this order was not changed. Intellect is selling {contract} with it now, and \
         sets that price itself, step by step. To sell at a price of your own, order a limit exit \
         on the Positions page. To stop this exit, cancel the order: then you manage the position",
        &[field("contract", Kind::Text("ContractId"))];
    // An adjustment (REQ-CFG-010) has the same three values beside its code.
    ShieldHardStopLevelInvalid: "SHIELD_HARD_STOP_LEVEL_INVALID", Protection,
        "The stored loss at which this trade is sold is not a share between 0 and 1, so Intellect \
         cannot use it. The stop of this trade goes by another one: the last usable value that was \
         stored before it, or the one that Intellect ships. Both values stand beside this. Look at \
         that setting on the Config page before the next trade",
        &[
            text("field"),
            field("configured", Kind::Percent),
            field("applied", Kind::Percent),
        ];
    ProfitLocked: "PROFIT_LOCKED", Protection,
        "The sell price of this trade was not lowered, although its loss is now as large as the \
         one at which that is done. The trade had no loss at its time stop, and from then on this \
         rule does not lower the price. The price that it asked for and the price that stays stand \
         beside this. This is the rule working. Nothing to do",
        &[
            text("field"),
            field("configured", Kind::Price),
            field("applied", Kind::Price),
        ];
    SizeBelowOneContract: "SIZE_BELOW_ONE_CONTRACT", Risk,
        "No trade was made, because one contract can lose {loss_per_unit}, and one trade may lose \
         {budget} at most. This is the rule working. Nothing to do",
        &[
            field("budget", Kind::Money),
            field("loss_per_unit", Kind::Money),
            field("qty_risk", Kind::Integer),
            text("qty_plan"),
            text("decided_by"),
            Field { name: "smallest_capital", kind: Kind::Money, may_be_absent: true },
        ];
    RiskBudgetExceeded: "RISK_BUDGET_EXCEEDED", Risk,
        "This entry can lose more than there is room for {scope}, or one of the two amounts is not \
         known. What is known of both stands beside this. This is the rule working. If the order \
         is your own, ask for fewer contracts. Otherwise there is nothing to do",
        &[
            text("scope"),
            Field { name: "needed", kind: Kind::Money, may_be_absent: true },
            Field { name: "room", kind: Kind::Money, may_be_absent: true },
        ];
    PositionCostExceeded: "POSITION_COST_EXCEEDED", Risk,
        "This entry costs more than one trade may cost, or it has no limit that says what it costs \
         at most, or one of the two amounts is not known. What is known of both amounts stands \
         beside this. This is the rule working. If the order is your own, ask for fewer contracts \
         or give it a limit. Otherwise there is nothing to do",
        &[
            Field { name: "cost", kind: Kind::Money, may_be_absent: true },
            Field { name: "allowed", kind: Kind::Money, may_be_absent: true },
        ];
    InsufficientBuyingPower: "INSUFFICIENT_BUYING_POWER", Risk,
        "The buying power that the broker reported, less what was lost since, does not cover this \
         entry together with the orders that can still fill and what was bought since that \
         report, or one of the two amounts is not known. In Dry Run all that the simulator holds \
         counts too. What is known of both stands beside this. This is the rule working. If the \
         order is your own, ask for fewer contracts. Otherwise there is nothing to do",
        &[
            Field { name: "needed", kind: Kind::Money, may_be_absent: true },
            Field { name: "buying_power", kind: Kind::Money, may_be_absent: true },
        ];
    BrokerSummaryStale: "BROKER_SUMMARY_STALE", Risk,
        "{account} has not reported its money {since}, so no new trade is made on it. Stops and \
         exits go on. This is the rule working. Nothing to do: entries go on with the next report. \
         If it lasts, look at the connection in Config, Brokers & Routing",
        &[
            field("account", Kind::Text("AccountRef")),
            field("since", Kind::Text("text")),
            field("age_s", Kind::Integer),
            Field { name: "limit_s", kind: Kind::Integer, may_be_absent: true },
        ];
    RiskDailyLoss: "RISK_DAILY_LOSS", Risk,
        "The loss counted today {scope} is at or above the limit of {limit}, or it cannot be \
         worked out, so no new trade is taken now. What is known of it stands beside this. Open \
         trades count with what they have lost so far. Stops and exits go on. This is the rule \
         working. Nothing to do",
        &[
            text("scope"),
            Field { name: "counted", kind: Kind::Money, may_be_absent: true },
            field("limit", Kind::Money),
        ];
    RiskMaxPositions: "RISK_MAX_POSITIONS", Risk,
        "As many trades in single options as you allow are open or wait for their entry to fill: \
         {open}, and {limit} is the most. No new one is taken until one of them has ended. Stops \
         and exits go on. This is the rule working. Nothing to do",
        &[field("open", Kind::Integer), field("limit", Kind::Integer)];
    StrategyTradesFull: "STRATEGY_TRADES_FULL", Risk,
        "As many trades of this strategy as you allow at once are open or wait for their entry to \
         fill: {open}, and {limit} is the most. It opens no new one until one of them has ended. \
         Stops and exits go on. This is the rule working. Nothing to do",
        &[
            field("strategy", Kind::Text("StrategyId")),
            field("open", Kind::Integer),
            field("limit", Kind::Integer),
        ];
    RiskMaxQty: "RISK_MAX_QTY", Risk,
        "This entry is for {asked} of {contract}, and you hold or have ordered {held} of it \
         already. Together that is more than the {limit} that you allow for one contract. This is \
         the rule working. If the order is your own, ask for fewer contracts. Otherwise there is \
         nothing to do",
        &[
            field("contract", Kind::Text("ContractId")),
            field("held", Kind::Integer),
            field("asked", Kind::Integer),
            field("limit", Kind::Integer),
        ];
    RiskOrderRate: "RISK_ORDER_RATE", Risk,
        "Within the last second {orders} orders have been made already, and {limit} is the most \
         that you allow, so this entry is not taken. Stops and exits do not wait for this. This is \
         the rule working. If the order is your own, try again in a moment. Otherwise there is \
         nothing to do",
        &[field("orders", Kind::Integer), field("limit", Kind::Integer)];
    RiskFatFinger: "RISK_FAT_FINGER", Risk,
        "The limit of this entry in {contract} is further from the middle between the bid and the \
         ask than you allow, or it has no limit, or the market shows no bid and ask. What is known \
         of the prices stands beside this. This is the rule working. If the order is your own, \
         look at its limit. Otherwise there is nothing to do",
        &[
            field("contract", Kind::Text("ContractId")),
            Field { name: "limit_price", kind: Kind::Price, may_be_absent: true },
            Field { name: "reference", kind: Kind::Price, may_be_absent: true },
            field("allowed_pct", Kind::Percent),
        ];
    PreflightTokenInvalid: "PREFLIGHT_TOKEN_INVALID", Risk,
        "This order was not sent, because {cause}. The checks that you saw do not hold for it. This \
         is the rule working. Check the order again, look at the new result and confirm it",
        &[text("field"), text("cause")];
    // `conditions` are invariant names of 20.
    HaltConditionUnhealthy: "HALT_CONDITION_UNHEALTHY", Mode,
        "Intellect stays halted, because what halted it is still wrong. The cause stands beside \
         this. Put it right and press Resume again. If it stays, quit Intellect and open it again. \
         Until then watch your open positions in the app of your broker",
        &[field("conditions", Kind::Texts("text"))];
    // Only for a command that needs its record first, so nothing has changed.
    JournalBusy: "JOURNAL_BUSY", System,
        "This was not saved, because too much waits to be written at this moment. Nothing was \
         changed. Try it again in a moment",
        &[text("operation")];
    SessionNotLoaded: "SESSION_NOT_LOADED", Mode,
        "The session was not loaded, because {problem}. The attempt changed none of your \
         trades, and Intellect is in its normal start. Load the session again. If the same reason \
         comes back, it has to be put right first",
        &[text("session"), text("problem")];
    // `folder` is the data folder of Intellect.
    InstanceLockLost: "INSTANCE_LOCK_LOST", System,
        "The lock file in {folder} was deleted or replaced, so a second Intellect could be running \
         on the same data. No new entry is taken until Intellect is started again; stops and exits \
         go on. Look whether another Intellect window is open on this data and close it, then quit \
         Intellect and open it again when it suits",
        &[text("folder")];
}

impl fmt::Display for ReasonCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.entry().code)
    }
}

impl FromStr for ReasonCode {
    type Err = ReasonError;

    fn from_str(code: &str) -> Result<Self, ReasonError> {
        let mut all = Self::ALL.iter().copied();
        all.find(|known| known.entry().code == code)
            .ok_or(ReasonError::UnknownCode)
    }
}

stored_as_text!(ReasonCode: ToString::to_string);

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Signal => "SIGNAL",
            Self::Risk => "RISK",
            Self::Protection => "PROTECTION",
            Self::Venue => "VENUE",
            Self::Config => "CONFIG",
            Self::Mode => "MODE",
            Self::Accounting => "ACCOUNTING",
            Self::System => "SYSTEM",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 05 §5.
    fn section() -> &'static str {
        let spec = include_str!("../../../docs/spec/architecture/05-identities.md");
        let (_, section) = spec.split_once("\n## 5. Reason registry").unwrap();
        section.split_once("\n## ").map_or(section, |(own, _)| own)
    }

    /// The cells of the rows of every table with this header.
    fn rows<const N: usize>(header: &str) -> Vec<[&'static str; N]> {
        let parts = section().split("\n\n");
        let tables = parts.filter_map(|part| part.strip_prefix(header));
        // The end of the header's own line comes first, then the line under it.
        let rows = tables.flat_map(|table| table.lines().skip(2));
        rows.map(|line| {
            let cells = line.trim_matches('|').split('|').map(str::trim);
            cells.collect::<Vec<_>>().try_into().unwrap()
        })
        .collect()
    }

    /// The schema in the notation of 05 §5.
    fn notation(schema: &[Field]) -> String {
        let kind = |kind: &Kind| match kind {
            Kind::Text(form) => (*form).to_owned(),
            Kind::Integer => "integer".to_owned(),
            Kind::Money => "money".to_owned(),
            Kind::Price => "price".to_owned(),
            Kind::Percent => "percent".to_owned(),
            Kind::Reading => "reading".to_owned(),
            Kind::At => "time".to_owned(),
            Kind::Flag => "flag".to_owned(),
            Kind::Texts(form) => format!("list of {form}"),
            Kind::Items(item) => format!("list of {}", notation(item)),
        };
        let fields = schema.iter().map(|field| {
            let or_none = if field.may_be_absent { " or none" } else { "" };
            format!("{}: {}{or_none}", field.name, kind(&field.kind))
        });
        format!("{{{}}}", fields.collect::<Vec<_>>().join(", "))
    }

    const ITEM: &[Field] = &[text("field")];

    /// One value of each kind of evidence, in the order of the permanent positions, with its bytes
    /// in the journal, its JSON and a kind of the schema that it fits.
    fn values() -> Vec<(EvidenceValue, &'static [u8], &'static str, Option<Kind>)> {
        use EvidenceValue::*;
        let item = Evidence::from([("field".to_owned(), Text("a".to_owned()))]);
        let money = crate::num::Money::from_micros(-3_500_000, CurrencyCode::Usd);
        let texts = vec!["SPX".to_owned(), "SPY".to_owned()];
        let reading = crate::num::Reading::from_millionths(70);
        // No kind has `Absent` alone: it stands where the schema allows it.
        vec![
            (
                Text("SPX".to_owned()),
                b"\x00\x03SPX",
                r#""SPX""#,
                Some(Kind::Text("text")),
            ),
            (Integer(-3), b"\x01\x05", "-3", Some(Kind::Integer)),
            (
                Money(money),
                b"\x02\xbf\x9f\xab\x03\x00",
                r#"{"amount":"-3.50","currency":"USD"}"#,
                Some(Kind::Money),
            ),
            (
                Price(Px::from_micros(1)),
                b"\x03\x02",
                r#""0.000001""#,
                Some(Kind::Price),
            ),
            (
                Percent(Pct::from_micros(30_000)),
                b"\x04\xe0\xd4\x03",
                r#""0.03""#,
                Some(Kind::Percent),
            ),
            (
                Reading(reading),
                b"\x05\x8c\x01",
                r#""0.00007""#,
                Some(Kind::Reading),
            ),
            (At(TsNs(1)), b"\x06\x02", "1", Some(Kind::At)),
            (Flag(true), b"\x07\x01", "true", Some(Kind::Flag)),
            (Absent, b"\x08", "null", None),
            (
                Texts(texts),
                b"\x09\x02\x03SPX\x03SPY",
                r#"["SPX","SPY"]"#,
                Some(Kind::Texts("text")),
            ),
            (
                Items(vec![item]),
                b"\x0a\x01\x01\x05field\x00\x01a",
                r#"[{"field":"a"}]"#,
                Some(Kind::Items(ITEM)),
            ),
        ]
    }

    // The bytes are permanent: every stored refusal is read with them.
    #[test]
    fn a_reason_is_stored_with_its_code_and_each_kind_of_evidence_at_its_position() {
        for (position, (value, bytes, json, _)) in values().into_iter().enumerate() {
            assert_eq!(usize::from(bytes[0]), position, "{value:?}");
            let reason = Reason::new(ReasonCode::OutOfScope, [("value", value)]);
            let stored = [&b"\x0cOUT_OF_SCOPE\x01\x05value"[..], bytes].concat();
            assert_eq!(
                postcard::to_allocvec(&reason).unwrap(),
                stored,
                "{reason:?}"
            );
            assert_eq!(postcard::from_bytes::<Reason>(&stored).unwrap(), reason);
            let written = serde_json::to_string(&reason).unwrap();
            let expected = format!(r#"{{"code":"OUT_OF_SCOPE","evidence":{{"value":{json}}}}}"#);
            assert_eq!(written, expected);
            assert!(
                serde_json::from_str::<Reason>(&written).is_err(),
                "{written}"
            );
        }
        // The position after the last is no kind, so `values` has them all.
        let unknown = b"\x0cOUT_OF_SCOPE\x01\x05value\x0b";
        let error = postcard::from_bytes::<Reason>(unknown).unwrap_err();
        assert_eq!(error, postcard::Error::SerdeDeCustom);
        // The name of a kind is no way into it from JSON.
        for json in [r#""Absent""#, r#"{"Text":"SPX"}"#] {
            assert!(
                serde_json::from_str::<EvidenceValue>(json).is_err(),
                "{json}"
            );
        }
    }

    #[test]
    fn a_schema_can_ask_for_each_kind_of_evidence_and_only_that_one_fits() {
        for (asked, (.., kind)) in values().into_iter().enumerate() {
            let Some(kind) = kind else { continue };
            for may_be_absent in [false, true] {
                let schema = [Field {
                    name: "a",
                    kind,
                    may_be_absent,
                }];
                for (given, (value, ..)) in values().into_iter().enumerate() {
                    let fitting = if value == EvidenceValue::Absent {
                        may_be_absent
                    } else {
                        given == asked
                    };
                    let evidence = Evidence::from([("a".to_owned(), value)]);
                    assert_eq!(fits(&schema, &evidence), fitting, "{schema:?} {evidence:?}");
                }
            }
        }
        // `Absent` is the one kind that no schema can ask for by itself.
        let without = values().into_iter().filter(|(.., kind)| kind.is_none());
        let without: Vec<_> = without.map(|(value, ..)| value).collect();
        assert_eq!(without, [EvidenceValue::Absent]);
    }

    #[test]
    fn t_a_018_a_reason_fits_only_with_every_field_of_its_schema_and_no_other() {
        let text = |text: &str| EvidenceValue::Text(text.to_owned());
        let named = |names: &[&str]| -> Evidence {
            names
                .iter()
                .map(|name| ((*name).to_owned(), text("a")))
                .collect()
        };
        let fits = |code, evidence| Reason { code, evidence }.fits_schema();
        for (names, fitting) in [
            (&["kind", "id"][..], true),
            (&["kind"], false),
            (&["kind", "name"], false),
            (&["kind", "id", "name"], false),
        ] {
            assert_eq!(
                fits(ReasonCode::UnknownId, named(names)),
                fitting,
                "{names:?}"
            );
        }
        // The fields of every item are checked too. That a list may be empty is for its code.
        for (items, fitting) in [
            (vec![named(&["field", "problem"])], true),
            (vec![], true),
            (vec![named(&["field", "problem"]), named(&["field"])], false),
        ] {
            let evidence = [
                ("target", text("config")),
                ("problems", EvidenceValue::Items(items)),
            ];
            let reason = Reason::new(ReasonCode::ConfigValidationFailed, evidence);
            assert_eq!(reason.fits_schema(), fitting, "{reason:?}");
        }
    }

    #[test]
    fn t_a_018_the_registry_holds_exactly_the_entries_of_the_tables() {
        let header = "| `code` | `category` | `text` (template) | `evidence_schema` |";
        let written = rows(header).into_iter().map(|row: [_; 4]| {
            let [code, category, text, schema] = row;
            // The schema is the first code span; a remark may follow it. One cell has none.
            let schema = schema.split('`').nth(1).unwrap_or(schema);
            [code, category, text, schema].map(str::to_owned)
        });
        let registered = ReasonCode::ALL.iter().map(|code| {
            let entry = code.entry();
            let schema = match code {
                // The next test reads its fields there.
                ReasonCode::StopNeedsConfirmation => {
                    "The list and its token, with the fields of 19 §4 (Stop, restart and kill \
                     switch)"
                        .to_owned()
                }
                _ => notation(entry.evidence_schema),
            };
            [
                format!("`{}`", entry.code),
                format!("`{}`", entry.category),
                format!("\"{}\"", entry.text),
                schema,
            ]
        });
        assert_eq!(
            registered.collect::<Vec<_>>(),
            written.collect::<Vec<_>>(),
            "left: the registry, right: 05 §5"
        );
    }

    #[test]
    fn t_a_018_the_evidence_of_a_stop_is_the_list_of_19() {
        let spec = include_str!("../../../docs/spec/interface/19-ui-contract.md");
        let heading = "\n### Stop, restart and kill switch";
        let (_, section) = spec.split_once(heading).unwrap();
        let (_, block) = section.split_once("```json\n").unwrap();
        let (example, _) = block.split_once("```").unwrap();
        let example: serde_json::Value = serde_json::from_str(example).unwrap();

        let text = |text: &str| EvidenceValue::Text(text.to_owned());
        let flag = EvidenceValue::Flag;
        let item = |fields: Vec<(&str, EvidenceValue)>| {
            let named = |(name, value): (&str, _)| (name.to_owned(), value);
            EvidenceValue::Items(vec![fields.into_iter().map(named).collect()])
        };
        let positions = item(vec![
            ("position", text("ibkr:paper:DU…:SPXW:SPX:20261112:5900:C")),
            ("side", text("LONG")),
            ("qty", text("10")),
            ("simulated", flag(false)),
            ("protection", text("AT_BROKER")),
        ]);
        let orders = item(vec![
            ("order_id", text("01JD…")),
            ("account", text("ibkr:paper:DU…")),
            ("contract", text("SPXW:SPX:20261112:5950:C")),
            ("side", text("BUY")),
            ("open_qty", text("5")),
            ("simulated", flag(false)),
            ("state", text("ACKED")),
            ("at_stop", text("CANCELLED")),
        ]);
        let evidence = [
            ("token", text("st_01JD…")),
            ("in_session_window", flag(true)),
            ("state_known", flag(true)),
            ("positions", positions),
            ("orders", orders),
            ("venues_not_ready", EvidenceValue::Texts(vec![])),
            ("halt", EvidenceValue::Absent),
            ("fees_not_final", EvidenceValue::Integer(0)),
        ];
        let reason = Reason::new(ReasonCode::StopNeedsConfirmation, evidence);
        assert!(reason.fits_schema(), "{reason:?}");
        assert_eq!(example["reason_code"], reason.code.to_string());
        let written = serde_json::to_value(&reason.evidence).unwrap();
        assert_eq!(written, example["evidence"]);
    }

    /// The part of the writing rule of ADR-0047 that a program can check.
    #[test]
    fn t_a_018_every_text_is_written_by_the_rule_and_names_only_its_evidence() {
        for code in ReasonCode::ALL {
            let entry = code.entry();
            let schema = entry.evidence_schema;
            assert!(!schema.is_empty(), "{code}");
            let is_list = |field: &&Field| matches!(field.kind, Kind::Texts(_) | Kind::Items(_));
            let lists = schema.iter().filter(is_list).count();
            let mut parts = entry.text.split('{');
            let mut words = parts.next().unwrap().to_owned();
            for part in parts {
                let (name, rest) = part.split_once('}').unwrap();
                words.push_str(rest);
                // The one name that no schema has: the length of the list.
                if name == "count" {
                    assert_eq!(lists, 1, "{code}");
                    continue;
                }
                let named = schema.iter().find(|field| field.name == name);
                let field = named.unwrap_or_else(|| panic!("{code} has no {name}"));
                // `api` writes these kinds into a text. Another one needs its form there first.
                let has_a_form = match field.kind {
                    Kind::Text(_) | Kind::Integer | Kind::Money | Kind::Texts(_) => true,
                    Kind::Price | Kind::Percent | Kind::Reading | Kind::At => false,
                    Kind::Flag | Kind::Items(_) => false,
                };
                assert!(has_a_form && !field.may_be_absent, "{code}: {field:?}");
            }
            assert!(words.starts_with(char::is_alphabetic) || entry.text.starts_with('{'));
            assert!(!entry.text.ends_with('.'), "{code}");
            // A name from inside the engine has a `_`. The long dash says that a value is missing.
            assert!(!words.contains(['_', '}', '—']), "{code}: {words}");
            let mut words = words.split(|symbol: char| !symbol.is_alphanumeric());
            let short = ["VOG", "OSS", "lane", "rung", "intent"];
            assert!(!words.any(|word| short.contains(&word)), "{code}");
        }
    }

    #[test]
    fn the_categories_are_those_of_the_specification() {
        let all = [
            Category::Signal,
            Category::Risk,
            Category::Protection,
            Category::Venue,
            Category::Config,
            Category::Mode,
            Category::Accounting,
            Category::System,
        ];
        let row = all.map(|category| format!("`{category}`")).join(" · ");
        assert!(rows("| Field | Example |").contains(&["`category`", &row]));
    }

    #[test]
    fn a_code_prints_and_parses_as_its_text() {
        for code in ReasonCode::ALL {
            assert_eq!(code.to_string(), code.entry().code);
            assert_eq!(code.to_string().parse(), Ok(*code));
        }
        // A reserved name, another case, a longer text.
        for text in [
            "WEALTH_EXCLUDED_BOOK",
            "invalid_shape",
            "INVALID_SHAPE ",
            "",
        ] {
            assert_eq!(text.parse::<ReasonCode>(), Err(ReasonError::UnknownCode));
        }
    }
}
