//! The records of the journal and the registry of their event types (10 §2).

mod owner;

pub use owner::OwnerProfileChanged;

use crate::id::{CommandId, ConfigVersion, EventId, IdError, IdempotencyKey};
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
}

impl fmt::Display for ConfigCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Defaults => "DEFAULTS",
            Self::OwnerEdit => "OWNER_EDIT",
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

/// A sequence of records with its own gap-free `stream_seq`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stream {
    Config,
    /// The install itself: its owner, its versions and its backups.
    System,
}

impl fmt::Display for Stream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config => f.write_str("config"),
            Self::System => f.write_str("system"),
        }
    }
}

impl FromStr for Stream {
    type Err = EventError;

    fn from_str(text: &str) -> Result<Self, EventError> {
        match text {
            "config" => Ok(Self::Config),
            "system" => Ok(Self::System),
            _ => Err(EventError::UnknownStream),
        }
    }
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

impl From<CommandId> for LinkedId {
    fn from(id: CommandId) -> Self {
        Self(*id.as_bytes())
    }
}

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
    use std::collections::BTreeSet;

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
        let mut all = vec![applied];
        all.extend(owner::tests::samples());
        all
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
    fn every_stored_sample_is_still_read_and_written_as_it_was() {
        for (event, hex) in samples() {
            let stored = bytes(hex);
            assert_eq!(postcard::to_allocvec(&event).unwrap(), stored, "{event:?}");
            assert_eq!(read(event.event_type(), &stored), Some(event));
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
    fn a_stream_prints_and_parses_as_its_text() {
        for (stream, text) in [(Stream::Config, "config"), (Stream::System, "system")] {
            assert_eq!(stream.to_string(), text);
            assert_eq!(text.parse(), Ok(stream));
        }
        for text in ["", "Config", "config ", "owner"] {
            assert_eq!(text.parse::<Stream>(), Err(EventError::UnknownStream));
        }
    }

    #[test]
    fn a_linked_id_survives_its_bytes_and_only_a_version_7_uuid_is_one() {
        let bytes = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc5_u128.to_be_bytes();
        let command = CommandId::from_bytes(bytes).unwrap();
        let linked = LinkedId::from(command);
        assert_eq!(linked.as_bytes(), &bytes);
        assert_eq!(LinkedId::from_bytes(bytes), Ok(linked));
        assert_eq!(LinkedId::from_bytes([0; 16]), Err(IdError::NotVersion7));
    }
}
