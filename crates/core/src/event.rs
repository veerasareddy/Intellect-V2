//! The records of the journal and the registry of their event types (10 §2).

mod definition;
mod money;
mod order;
mod owner;
#[cfg(test)]
mod samples;
mod system;
mod trade;
mod window;

pub use definition::*;
pub use money::*;
pub use order::*;
pub use owner::OwnerProfileChanged;
pub use system::*;
pub use trade::*;
pub use window::{StudyBars, TradeWindowCaptured};

use crate::id::{CommandId, ConfigVersion, DecisionId, EventId, IdError, IdempotencyKey, TradeId};
use crate::market_types::FeedQualityChanged;
use crate::scope::AccountRef;
use crate::signal_types::Decision as DecisionRecorded;
use crate::time::{MonoNs, TsNs};
use serde::{Deserialize, Deserializer, Serialize};
use std::error::Error;
use std::fmt;
use std::str::FromStr;

/// One journal record as the engine hands it over: the header fields and the event.
///
/// The event gives the row its `type`, `schema_version` and `payload`, so they cannot disagree.
/// The journal writer adds `seq`, `stream_seq` and `crc32c`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub event_id: EventId,
    pub stream: Stream,
    pub ts_ns: TsNs,
    pub mono_ns: MonoNs,
    /// The event or command that caused this one.
    pub causation_id: Option<LinkedId>,
    /// The trade or decision this one belongs to.
    pub correlation_id: Option<LinkedId>,
    pub idempotency_key: IdempotencyKey,
    pub event: Event,
}

/// Makes the event types and the events from one list, so that no type can lack its payload.
macro_rules! registry {
    ($($name:ident = $number:literal, version $version:literal;)+) => {
        /// The type of an event. Two types with one number do not compile.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u16)]
        pub enum EventType {
            $($name = $number),+
        }

        impl EventType {
            const ALL: &[Self] = &[$(Self::$name),+];

            /// The version in which the payload is written today.
            pub const fn schema_version(self) -> u16 {
                match self {
                    $(Self::$name => $version),+
                }
            }
        }

        /// An event with its payload. It is written as the payload alone, because the row names
        /// the type.
        #[derive(Clone, Debug, PartialEq, Eq, Serialize)]
        #[serde(untagged)]
        pub enum Event {
            $($name($name)),+
        }

        impl Event {
            pub const fn event_type(&self) -> EventType {
                match self {
                    $(Self::$name(_) => EventType::$name),+
                }
            }

            /// Reads the payload of a row of this type.
            pub fn read<'de, D: Deserializer<'de>>(
                kind: EventType,
                payload: D,
            ) -> Result<Self, D::Error> {
                match kind {
                    $(EventType::$name => $name::deserialize(payload).map(Self::$name)),+
                }
            }
        }
    };
}

// A number is permanent: it is never changed and never used again. 0 stays unused, so that an
// empty row has no valid type. From the first build that writes a journal on, a changed payload
// gets the next version.
registry! {
    ConfigVersionApplied = 1, version 1;
    OwnerProfileChanged = 2, version 1;
    TradePlanned = 3, version 1;
    OrderCreated = 4, version 1;
    OrderSubmitted = 5, version 1;
    OrderAcked = 6, version 1;
    OrderRejected = 7, version 1;
    OrderUnknown = 8, version 1;
    OrderNotSent = 9, version 1;
    OrderNotAccepted = 10, version 1;
    OrderOwnerAcknowledged = 11, version 1;
    OrderResolvedOffPlatform = 12, version 1;
    LateFillWatchReleased = 13, version 1;
    OrderCancelRequested = 14, version 1;
    OrderCancelled = 15, version 1;
    OrderReplaceRequested = 16, version 1;
    OrderReplaced = 17, version 1;
    OrderExpired = 18, version 1;
    ExecutionConfirmed = 19, version 1;
    CommissionReported = 20, version 1;
    ExecutionCorrected = 21, version 1;
    LedgerEntryPosted = 22, version 1;
    ProtectionChanged = 23, version 2;
    ShieldStateChanged = 24, version 2;
    TradeStateChanged = 25, version 1;
    AllocationChanged = 26, version 1;
    BrokerPositionObserved = 27, version 1;
    RiskReservationReleased = 28, version 1;
    ReceiptIssued = 29, version 1;
    DecisionRecorded = 30, version 1;
    ReconcileMismatch = 31, version 1;
    ReconcileResolved = 32, version 1;
    ConfigFieldsActivated = 33, version 1;
    ModeChanged = 34, version 1;
    VenueStateChanged = 35, version 1;
    FeedQualityChanged = 36, version 1;
    TradeWindowCaptured = 37, version 1;
    AlertIntentCreated = 38, version 1;
    AlertClosed = 39, version 1;
    AlertAcknowledged = 40, version 1;
    UpdateStateChanged = 41, version 1;
    VenueOrdersCompared = 42, version 1;
    DefinitionCreated = 43, version 1;
    DefinitionDraftSaved = 44, version 1;
    DefinitionRenamed = 45, version 1;
    DefinitionApplied = 46, version 1;
    DefinitionPaused = 47, version 1;
    DefinitionResumed = 48, version 1;
    DefinitionArchived = 49, version 1;
    DefinitionRestored = 50, version 1;
    PlanActivated = 51, version 1;
    DefinitionDraftDiscarded = 52, version 1;
    DefinitionRefused = 53, version 1;
}

impl EventType {
    pub const fn number(self) -> u16 {
        self as u16
    }

    /// Reads the `type` and the `schema_version` of a stored row. Every version up to today's is
    /// readable.
    pub fn from_row(number: u16, schema_version: u16) -> Result<Self, EventError> {
        let mut all = Self::ALL.iter().copied();
        let known = all.find(|known| known.number() == number);
        let known = known.ok_or(EventError::UnknownType(number))?;
        if (1..=known.schema_version()).contains(&schema_version) {
            Ok(known)
        } else {
            Err(EventError::UnknownSchemaVersion(known, schema_version))
        }
    }
}

/// A configuration version was applied. The time is that of the record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigVersionApplied {
    pub number: u64,
    /// The whole body, exactly the text that the version's hash is made of.
    pub body: String,
    pub cause: ConfigCause,
    /// In the order in which the ConfigAuthority lists them.
    pub changes: Vec<ConfigChange>,
}

impl ConfigVersionApplied {
    /// The hash is not stored beside the body, so the two cannot disagree.
    pub fn version(&self) -> ConfigVersion {
        ConfigVersion::of(self.number, self.body.as_bytes())
    }
}

/// Why a version was made (10 §3a). The journal stores the position in this list, so a new cause
/// goes at its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConfigCause {
    Defaults,
    OwnerEdit,
    /// The engine made it at a start, because the latest version did not fit its build (18).
    Update,
    /// The owner went back to an earlier version.
    Rollback,
    Import,
}

impl fmt::Display for ConfigCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Defaults => "DEFAULTS",
            Self::OwnerEdit => "OWNER_EDIT",
            Self::Update => "UPDATE",
            Self::Rollback => "ROLLBACK",
            Self::Import => "IMPORT",
        })
    }
}

/// One changed setting: a line of the configuration audit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigChange {
    /// The id of the setting in the manifest.
    pub field: String,
    /// The values are text, as in the audit table.
    pub old: String,
    pub new: String,
    pub reason: Option<String>,
    pub waits_for: WaitsFor,
    /// The old value was itself still waiting: it never took effect.
    pub old_was_waiting: bool,
}

/// What the new value of a change waits for before it is in force (10 §3a). The journal stores the
/// position in this list, so its order is permanent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WaitsFor {
    Nothing,
    NextFlat,
    Restart,
}

/// The key of the version that the engine makes itself at its first start (19 §4): the SHA-256 of
/// the text `DEFAULTS` followed by the 32 bytes of the body hash.
pub fn baseline_key(version: &ConfigVersion) -> IdempotencyKey {
    let mut content = ConfigCause::Defaults.to_string().into_bytes();
    content.extend(version.hash);
    IdempotencyKey::of(&content)
}

/// The key of a version that the engine makes for its build (18, A new build and the stored
/// values): the SHA-256 of the text `UPDATE`, one space, the number of the version in decimal, one
/// space and the 32 bytes of the body hash.
pub fn update_key(version: &ConfigVersion) -> IdempotencyKey {
    let mut content = format!("{} {} ", ConfigCause::Update, version.number).into_bytes();
    content.extend(version.hash);
    IdempotencyKey::of(&content)
}

/// A sequence of records with its own gap-free `stream_seq`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stream {
    /// One account: its trades, orders, positions and money.
    Account(AccountRef),
    Config,
    Mode,
    Market,
    /// The install itself: its owner, its versions and its backups.
    System,
}

impl Stream {
    /// The text that the journal stores. It has the full number of the account, so it is for the
    /// journal alone. There is no other text of a stream.
    pub fn full_text(&self) -> String {
        match self {
            Self::Account(account) => {
                let (venue, environment) = (account.venue(), account.environment());
                format!("acct:{venue}:{}:{environment}", account.number())
            }
            Self::Config => "config".to_owned(),
            Self::Mode => "mode".to_owned(),
            Self::Market => "market".to_owned(),
            Self::System => "system".to_owned(),
        }
    }
}

impl FromStr for Stream {
    type Err = EventError;

    fn from_str(text: &str) -> Result<Self, EventError> {
        match text {
            "config" => Ok(Self::Config),
            "mode" => Ok(Self::Mode),
            "market" => Ok(Self::Market),
            "system" => Ok(Self::System),
            _ => account_of(text)
                .map(Self::Account)
                .ok_or(EventError::UnknownStream),
        }
    }
}

/// Reads `acct:<venue>:<account>:<env>`, which has another order than the text of the account.
fn account_of(stream: &str) -> Option<AccountRef> {
    let (venue, rest) = stream.strip_prefix("acct:")?.split_once(':')?;
    let (number, environment) = rest.split_once(':')?;
    let (venue, environment) = (venue.parse().ok()?, environment.parse().ok()?);
    AccountRef::new(venue, environment, number).ok()
}

/// The id of what a record refers to. The journal stores only the id, not what kind of id it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkedId([u8; 16]);

impl LinkedId {
    /// Reads an id that was stored.
    pub fn from_bytes(bytes: [u8; 16]) -> Result<Self, IdError> {
        CommandId::from_bytes(bytes).map(Self::from)
    }

    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }
}

macro_rules! linked_from {
    ($($id:ident),+) => {$(
        impl From<$id> for LinkedId {
            fn from(id: $id) -> Self {
                Self(*id.as_bytes())
            }
        }
    )+};
}

linked_from!(CommandId, EventId, TradeId, DecisionId);

/// Why a stored row was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventError {
    /// The registry has no type with this number.
    UnknownType(u16),
    /// This build cannot read this version of the payload.
    UnknownSchemaVersion(EventType, u16),
    UnknownStream,
}

impl fmt::Display for EventError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownType(number) => write!(f, "no event type has the number {number}"),
            Self::UnknownSchemaVersion(kind, version) => {
                write!(f, "{kind:?} has no schema version {version}")
            }
            Self::UnknownStream => f.write_str("the text is not a stream of the journal"),
        }
    }
}

impl Error for EventError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::{Book, Environment, FeedQuality};
    use crate::market_types::{OptionFigures, Provider, Quote};
    use crate::scope::{InstrumentId, VenueId};
    use crate::signal_types::{EntryMarket, Judged, OrderPrice, Outcome, Ticket};
    use std::collections::BTreeSet;
    use std::num::NonZeroU32;

    const SPEC: &str = include_str!("../../../docs/spec/data/10-storage.md");
    const BODY: &str = r#"{"backups.keep":14}"#;

    /// The stored payloads that every later version must still read, in hexadecimal. They are
    /// permanent: a changed line reads the journals of earlier builds wrongly.
    fn samples() -> Vec<(Event, &'static str)> {
        let applied = (
            Event::ConfigVersionApplied(applied()),
            "02137b226261636b7570732e6b656570223a31347d0102067a2e6c617374023135023134000000\
             07612e66697273740131013201037768790101",
        );
        let quality = FeedQualityChanged {
            instrument: InstrumentId::Vix,
            provider: Provider::Ibkr,
            from: Some(FeedQuality::Live),
            to: FeedQuality::Stale,
        };
        let mut all = vec![
            applied,
            (
                Event::DecisionRecorded(decision()),
                "019b76daa87b7f5a875ca9ea93f1ed030002010e73696d3a70617065723a53494d3118535058573a\
                 5350583a32303236313131323a353930303a43010501000080a8d6b9070000000000000000000000\
                 00000000021648414c5445445f524553554d455f5245515549524544010b68616c745f726561736f\
                 6e001264617461626173655f696e746567726974790000",
            ),
            (Event::FeedQualityChanged(quality), "0301010102"),
        ];
        all.extend(owner::tests::samples());
        all.extend(trade::tests::samples());
        all.extend(order::tests::samples());
        all.extend(money::tests::samples());
        all.extend(system::tests::samples());
        all.extend(window::tests::samples());
        all.extend(definition::tests::samples());
        all
    }

    /// The smallest one: a ticket at the market that no gate judged. `signal_types` has samples of
    /// all that a Decision can hold.
    fn decision() -> DecisionRecorded {
        let ticket = Ticket {
            account: samples::account(),
            contract: samples::contract(),
            series_version: NonZeroU32::MIN,
            qty: NonZeroU32::new(5).unwrap(),
            price: OrderPrice::Market,
            target: None,
            wealth_plan: None,
            market: EntryMarket {
                at: TsNs(1_000_000_000),
                underlying: None,
                atm_strike: None,
                quote: Quote::default(),
                greeks: None,
                vix: None,
                figures: OptionFigures::default(),
            },
        };
        DecisionRecorded {
            decision_id: samples::decision_id(),
            plan_epoch: None,
            book: Book::Dry,
            judged: Judged::Manual(Box::new(ticket)),
            gates: vec![],
            vog: None,
            receipt: None,
            outcome: Outcome::Suppressed(samples::reason()),
            trace: vec![],
            strike: None,
        }
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn bytes(hex: &str) -> Vec<u8> {
        let digits = hex
            .as_bytes()
            .chunks(2)
            .map(|two| str::from_utf8(two).unwrap());
        digits
            .map(|two| u8::from_str_radix(two, 16).unwrap())
            .collect()
    }

    fn read(kind: EventType, bytes: &[u8]) -> Option<Event> {
        let mut from = postcard::Deserializer::from_bytes(bytes);
        let event = Event::read(kind, &mut from).ok()?;
        from.finalize().unwrap().is_empty().then_some(event)
    }

    #[test]
    fn every_stored_sample_is_still_written_as_it_was() {
        let changed = samples().into_iter().filter_map(|(event, stored)| {
            let written = hex(&postcard::to_allocvec(&event).unwrap());
            let kind = event.event_type();
            (written != stored).then(|| format!("{kind:?} is written as {written}"))
        });
        assert_eq!(changed.collect::<Vec<_>>(), Vec::<String>::new());
    }

    #[test]
    fn every_stored_sample_is_still_read_as_it_was() {
        for (event, stored) in samples() {
            assert_eq!(read(event.event_type(), &bytes(stored)), Some(event));
        }
    }

    #[test]
    fn every_event_type_has_a_stored_sample() {
        let samples: Vec<_> = samples()
            .iter()
            .map(|(event, _)| event.event_type())
            .collect();
        for kind in EventType::ALL {
            assert!(samples.contains(kind), "{kind:?} has no sample");
        }
    }

    #[test]
    fn a_payload_that_is_cut_or_has_an_unknown_case_is_refused() {
        for (event, hex) in samples() {
            let stored = bytes(hex);
            for length in 0..stored.len() {
                let cut = stored.get(..length).unwrap();
                assert_eq!(read(event.event_type(), cut), None, "{event:?} {length}");
            }
        }
        assert_eq!(read(EventType::OwnerProfileChanged, &[6]), None);
    }

    fn applied() -> ConfigVersionApplied {
        ConfigVersionApplied {
            number: 2,
            body: BODY.to_owned(),
            cause: ConfigCause::OwnerEdit,
            changes: vec![
                ConfigChange {
                    field: "z.last".to_owned(),
                    old: "15".to_owned(),
                    new: "14".to_owned(),
                    reason: None,
                    waits_for: WaitsFor::Nothing,
                    old_was_waiting: false,
                },
                ConfigChange {
                    field: "a.first".to_owned(),
                    old: "1".to_owned(),
                    new: "2".to_owned(),
                    reason: Some("why".to_owned()),
                    waits_for: WaitsFor::NextFlat,
                    old_was_waiting: true,
                },
            ],
        }
    }

    #[test]
    fn the_registry_is_the_list_of_permanent_numbers() {
        let registered = EventType::ALL.iter().map(|kind| {
            let name = format!("{kind:?}");
            assert!(SPEC.contains(&format!("`{name}`")), "10 §2 has no {name}");
            (name, kind.number(), kind.schema_version())
        });
        // A released line of this list never changes; a new event type adds one.
        let permanent = [
            ("ConfigVersionApplied", 1, 1),
            ("OwnerProfileChanged", 2, 1),
            ("TradePlanned", 3, 1),
            ("OrderCreated", 4, 1),
            ("OrderSubmitted", 5, 1),
            ("OrderAcked", 6, 1),
            ("OrderRejected", 7, 1),
            ("OrderUnknown", 8, 1),
            ("OrderNotSent", 9, 1),
            ("OrderNotAccepted", 10, 1),
            ("OrderOwnerAcknowledged", 11, 1),
            ("OrderResolvedOffPlatform", 12, 1),
            ("LateFillWatchReleased", 13, 1),
            ("OrderCancelRequested", 14, 1),
            ("OrderCancelled", 15, 1),
            ("OrderReplaceRequested", 16, 1),
            ("OrderReplaced", 17, 1),
            ("OrderExpired", 18, 1),
            ("ExecutionConfirmed", 19, 1),
            ("CommissionReported", 20, 1),
            ("ExecutionCorrected", 21, 1),
            ("LedgerEntryPosted", 22, 1),
            ("ProtectionChanged", 23, 2),
            ("ShieldStateChanged", 24, 2),
            ("TradeStateChanged", 25, 1),
            ("AllocationChanged", 26, 1),
            ("BrokerPositionObserved", 27, 1),
            ("RiskReservationReleased", 28, 1),
            ("ReceiptIssued", 29, 1),
            ("DecisionRecorded", 30, 1),
            ("ReconcileMismatch", 31, 1),
            ("ReconcileResolved", 32, 1),
            ("ConfigFieldsActivated", 33, 1),
            ("ModeChanged", 34, 1),
            ("VenueStateChanged", 35, 1),
            ("FeedQualityChanged", 36, 1),
            ("TradeWindowCaptured", 37, 1),
            ("AlertIntentCreated", 38, 1),
            ("AlertClosed", 39, 1),
            ("AlertAcknowledged", 40, 1),
            ("UpdateStateChanged", 41, 1),
            ("VenueOrdersCompared", 42, 1),
            ("DefinitionCreated", 43, 1),
            ("DefinitionDraftSaved", 44, 1),
            ("DefinitionRenamed", 45, 1),
            ("DefinitionApplied", 46, 1),
            ("DefinitionPaused", 47, 1),
            ("DefinitionResumed", 48, 1),
            ("DefinitionArchived", 49, 1),
            ("DefinitionRestored", 50, 1),
            ("PlanActivated", 51, 1),
            ("DefinitionDraftDiscarded", 52, 1),
            ("DefinitionRefused", 53, 1),
        ]
        .map(|(name, number, version)| (name.to_owned(), number, version));
        assert_eq!(registered.collect::<Vec<_>>(), permanent);
    }

    #[test]
    fn event_type_numbers_are_unique_and_never_0() {
        let numbers: BTreeSet<_> = EventType::ALL.iter().map(|kind| kind.number()).collect();
        assert_eq!(numbers.len(), EventType::ALL.len());
        assert!(!numbers.contains(&0));
    }

    #[test]
    fn a_stored_type_is_read_only_when_its_number_and_version_are_known() {
        for kind in EventType::ALL {
            let current = kind.schema_version();
            for version in 1..=current {
                assert_eq!(EventType::from_row(kind.number(), version), Ok(*kind));
            }
            for version in [0, current + 1] {
                let refused = EventError::UnknownSchemaVersion(*kind, version);
                assert_eq!(EventType::from_row(kind.number(), version), Err(refused));
            }
        }
        let last = EventType::ALL
            .iter()
            .map(|kind| kind.number())
            .max()
            .unwrap();
        for number in [0, last + 1, u16::MAX] {
            let refused = EventError::UnknownType(number);
            assert_eq!(EventType::from_row(number, 1), Err(refused));
        }
    }

    #[test]
    fn an_event_has_the_type_of_its_payload() {
        let event = Event::ConfigVersionApplied(applied());
        assert_eq!(event.event_type(), EventType::ConfigVersionApplied);
    }

    #[test]
    fn the_same_event_encodes_to_the_same_bytes_and_back() {
        let bytes = serde_json::to_vec(&applied()).unwrap();
        assert_eq!(serde_json::to_vec(&applied()).unwrap(), bytes);
        // The journal's encoding stores no field name, so the order of the fields is permanent too.
        let expected = concat!(
            r#"{"number":2,"body":"{\"backups.keep\":14}","cause":"OwnerEdit","changes":["#,
            r#"{"field":"z.last","old":"15","new":"14","reason":null,"#,
            r#""waits_for":"Nothing","old_was_waiting":false},"#,
            r#"{"field":"a.first","old":"1","new":"2","reason":"why","#,
            r#""waits_for":"NextFlat","old_was_waiting":true}]}"#,
        );
        assert_eq!(String::from_utf8(bytes).unwrap(), expected);
        let read: ConfigVersionApplied = serde_json::from_str(expected).unwrap();
        assert_eq!(read, applied());
    }

    #[test]
    fn a_line_that_waits_and_one_that_does_not_differ_in_their_bytes() {
        let mut written = BTreeSet::new();
        for waits_for in [WaitsFor::Nothing, WaitsFor::NextFlat, WaitsFor::Restart] {
            for old_was_waiting in [false, true] {
                let mut line = applied().changes.remove(0);
                line.waits_for = waits_for;
                line.old_was_waiting = old_was_waiting;
                let bytes = serde_json::to_vec(&line).unwrap();
                let read: ConfigChange = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(read, line);
                assert!(written.insert(bytes), "the same bytes twice: {line:?}");
            }
        }
    }

    #[test]
    fn what_a_value_waits_for_is_the_closed_list_of_10_with_permanent_positions() {
        // Without a wildcard arm, so that a fourth case does not compile.
        let text = |waits_for| match waits_for {
            WaitsFor::Nothing => "nothing",
            WaitsFor::NextFlat => "`NEXT_FLAT`",
            WaitsFor::Restart => "`RESTART`",
        };
        let all = [WaitsFor::Nothing, WaitsFor::NextFlat, WaitsFor::Restart];
        assert_eq!(all.map(|waits_for| waits_for as u32), [0, 1, 2]);
        let [nothing, next_flat, restart] = all.map(text);
        let list = format!("what the new value waits for ({nothing}, {next_flat} or {restart})");
        assert!(SPEC.contains(&list), "10 §3a has no: {list}");
    }

    #[test]
    fn a_cause_has_its_text_and_its_permanent_position() {
        let causes = [
            (ConfigCause::Defaults, 0, "DEFAULTS"),
            (ConfigCause::OwnerEdit, 1, "OWNER_EDIT"),
            (ConfigCause::Update, 2, "UPDATE"),
            (ConfigCause::Rollback, 3, "ROLLBACK"),
            (ConfigCause::Import, 4, "IMPORT"),
        ];
        for (cause, position, text) in causes {
            assert_eq!(cause as u32, position);
            assert_eq!(cause.to_string(), text);
            assert!(SPEC.contains(&format!("`{text}`")));
        }
    }

    #[test]
    fn a_version_is_its_number_and_the_hash_of_its_body() {
        assert_eq!(applied().version(), ConfigVersion::of(2, BODY.as_bytes()));
    }

    #[test]
    fn the_baseline_key_is_the_hash_of_the_cause_and_the_body_hash() {
        // Computed outside this program: SHA-256 of `DEFAULTS` and the 32 bytes of SHA-256(BODY).
        let key = "81281c46f0d5ea0b1926bef69bec1fb7300eba954a93b99abbff79444df245dc";
        let version = ConfigVersion::of(1, BODY.as_bytes());
        assert_eq!(baseline_key(&version).to_string(), key);
    }

    #[test]
    fn the_key_of_an_update_is_the_hash_of_the_cause_the_number_and_the_body_hash() {
        // Computed outside this program: SHA-256 of `UPDATE 5 ` and the 32 bytes of SHA-256(BODY).
        let key = "a2726472d16a328d0a10f706bc4d4c18524d55427d573c6c57f1b350048a82b0";
        let version = ConfigVersion::of(5, BODY.as_bytes());
        assert_eq!(update_key(&version).to_string(), key);
    }

    #[test]
    fn a_stream_is_stored_and_read_as_its_text() {
        let account = AccountRef::new(VenueId::Ibkr, Environment::Paper, "DU1234567").unwrap();
        for (stream, text) in [
            (Stream::Account(account), "acct:ibkr:DU1234567:paper"),
            (Stream::Config, "config"),
            (Stream::Mode, "mode"),
            (Stream::Market, "market"),
            (Stream::System, "system"),
        ] {
            assert_eq!(stream.full_text(), text);
            assert_eq!(text.parse(), Ok(stream));
        }
        for text in [
            "",
            "Config",
            "config ",
            "owner",
            "acct:ibkr:paper:DU1234567",
            "acct:ibkr:DU1234567",
            "acct:ibkr::paper",
            "acct:ibkr:DU1234567:paper:",
            "acct:nyse:DU1234567:paper",
            "ibkr:DU1234567:paper",
        ] {
            let read = text.parse::<Stream>();
            assert_eq!(read, Err(EventError::UnknownStream), "{text}");
        }
    }

    #[test]
    fn the_stream_of_an_account_does_not_show_its_number() {
        let stream: Stream = "acct:ibkr:DU1234567:paper".parse().unwrap();
        assert!(!format!("{stream:?}").contains("1234567"), "{stream:?}");
    }

    #[test]
    fn a_linked_id_survives_its_bytes_and_only_a_version_7_uuid_is_one() {
        let bytes = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc5_u128.to_be_bytes();
        for linked in [
            LinkedId::from(CommandId::from_bytes(bytes).unwrap()),
            LinkedId::from(EventId::from_bytes(bytes).unwrap()),
            LinkedId::from(TradeId::from_bytes(bytes).unwrap()),
            LinkedId::from(DecisionId::from_bytes(bytes).unwrap()),
        ] {
            assert_eq!(linked.as_bytes(), &bytes);
            assert_eq!(LinkedId::from_bytes(bytes), Ok(linked));
        }
        assert_eq!(LinkedId::from_bytes([0; 16]), Err(IdError::NotVersion7));
    }
}
