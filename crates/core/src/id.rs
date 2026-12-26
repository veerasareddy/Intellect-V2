//! Identifiers and hashes, and the one place an identifier is made (05 §1, 04 §4).

use crate::time::TsNs;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest, Sha256};
use std::error::Error;
use std::fmt;
use std::str::FromStr;
use std::time::Duration;
use uuid::{Builder, NoContext, Timestamp, Uuid, Variant};

/// Why an identifier or a key was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdError {
    /// The bytes are not a version-7 UUID.
    NotVersion7,
    /// The text is not 64 lower-case hexadecimal characters.
    NotAKey,
    /// The time is before 1970, which a version-7 UUID cannot hold.
    BeforeEpoch,
    /// The seeded source has no position left.
    PositionsUsedUp,
}

impl fmt::Display for IdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotVersion7 => "the identifier is not a version-7 UUID",
            Self::NotAKey => "the key is not 64 lower-case hexadecimal characters",
            Self::BeforeEpoch => "an identifier cannot hold a time before 1970",
            Self::PositionsUsedUp => "the seeded id source has no position left",
        })
    }
}

impl Error for IdError {}

/// Where every identifier of the engine comes from.
///
/// One thread owns a source: with two, the order of the draws, and so the journal, would depend on
/// their timing.
pub trait IdSource: Send {
    /// A new version-7 UUID with the milliseconds of `at`. The `draw` of an id type calls this.
    fn draw(&mut self, at: TsNs) -> Result<Uuid, IdError>;

    /// Continues after the first `position` ids of the run, and never goes back. A source that does
    /// not repeat a run has nothing to do.
    fn continue_at(&mut self, position: u64);
}

/// The source for production: every free bit is random, from the operating system.
pub struct RandomIds;

impl IdSource for RandomIds {
    #[expect(clippy::disallowed_methods, reason = "the id source makes the id here")]
    fn draw(&mut self, at: TsNs) -> Result<Uuid, IdError> {
        let time = since_epoch(at)?;
        let time = Timestamp::from_unix(NoContext, time.as_secs(), time.subsec_nanos());
        Ok(Uuid::new_v7(time))
    }

    fn continue_at(&mut self, _position: u64) {}
}

/// The source for replay, backtest and tests: the same seed, position and time give the same id.
pub struct SeededIds {
    seed: u64,
    /// How many ids the run has drawn.
    position: u64,
}

impl SeededIds {
    pub const fn new(seed: u64) -> Self {
        Self { seed, position: 0 }
    }
}

impl IdSource for SeededIds {
    fn draw(&mut self, at: TsNs) -> Result<Uuid, IdError> {
        let time = since_epoch(at)?;
        let next = self.position.checked_add(1);
        let next = next.ok_or(IdError::PositionsUsedUp)?;
        let mut hash = Sha256::new();
        hash.update(self.seed.to_be_bytes());
        hash.update(self.position.to_be_bytes());
        hash.update(at.0.to_be_bytes());
        let mut free_bits = [0; 10];
        for (to, from) in free_bits.iter_mut().zip(hash.finalize()) {
            *to = from;
        }
        self.position = next;
        let millis = time.as_secs() * 1_000 + u64::from(time.subsec_millis());
        Ok(Builder::from_unix_timestamp_millis(millis, &free_bits).into_uuid())
    }

    fn continue_at(&mut self, position: u64) {
        self.position = self.position.max(position);
    }
}

/// The last `TsNs` is in the year 2262, far inside the 48 bits of milliseconds of an id.
fn since_epoch(at: TsNs) -> Result<Duration, IdError> {
    let ns = u64::try_from(at.0).map_err(|_| IdError::BeforeEpoch)?;
    Ok(Duration::from_nanos(ns))
}

/// The canonical text of a UUID: lower-case, in groups of 8, 4, 4, 4 and 12.
pub fn canonical_text(uuid: &[u8; 16]) -> String {
    Uuid::from_bytes(*uuid).hyphenated().to_string()
}

/// The one definition of the types that are a version-7 UUID.
macro_rules! uuid_v7 {
    ($($(#[$doc:meta])* $name:ident;)+) => {$(
        $(#[$doc])*
        ///
        /// Ids of different milliseconds order by time; inside one millisecond the order is random.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(Uuid);

        impl $name {
            /// Reads an id that was stored or received.
            pub fn from_bytes(bytes: [u8; 16]) -> Result<Self, IdError> {
                let id = Uuid::from_bytes(bytes);
                if id.get_version_num() == 7 && id.get_variant() == Variant::RFC4122 {
                    Ok(Self(id))
                } else {
                    Err(IdError::NotVersion7)
                }
            }

            pub const fn as_bytes(&self) -> &[u8; 16] {
                self.0.as_bytes()
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
                self.as_bytes().serialize(to)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
                let bytes = <[u8; 16]>::deserialize(from)?;
                Self::from_bytes(bytes).map_err(D::Error::custom)
            }
        }
    )+};
}

uuid_v7! {
    /// The identity of a journal record.
    EventId;
    /// The identity of an owner command. The UI makes it, so the engine cannot draw one.
    CommandId;
    /// The identity of a signal evaluation.
    DecisionId;
    /// Intellect's identity of an order, never sent to a venue as its order id.
    OrderId;
    /// The identity of a trade.
    TradeId;
    /// The identity of a receipt, the same for all its revisions.
    ReceiptId;
    /// The identity of a data directory. It names the owner's items in the OS keychain.
    InstallId;
}

macro_rules! drawn_by_the_engine {
    ($($name:ident),+) => {$(
        impl $name {
            pub fn draw(ids: &mut dyn IdSource, at: TsNs) -> Result<Self, IdError> {
                ids.draw(at).map(Self)
            }
        }
    )+};
}

drawn_by_the_engine!(EventId, DecisionId, OrderId, TradeId, ReceiptId, InstallId);

/// `T-` and the last 30 bits of the id, which are random, in Crockford's base32. For people only:
/// two trades can show the same six characters.
impl fmt::Display for TradeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const DIGITS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
        f.write_str("T-")?;
        for shift in [25, 20, 15, 10, 5, 0] {
            let digit = (self.0.as_u128() >> shift) as usize % DIGITS.len();
            let digit = DIGITS.get(digit).ok_or(fmt::Error)?;
            write!(f, "{}", char::from(*digit))?;
        }
        Ok(())
    }
}

/// One revision of a receipt: 0 is provisional, 1 is final or void, 2 and up are revised.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ReceiptRevision {
    pub receipt_id: ReceiptId,
    pub revision: u32,
}

/// The one definition of the types that are 32 bytes.
macro_rules! sha_256 {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub struct $name([u8; 32]);

        impl $name {
            /// The SHA-256 of `content`.
            pub fn of(content: &[u8]) -> Self {
                Self(Sha256::digest(content).into())
            }

            /// Reads what was stored.
            pub const fn from_bytes(bytes: [u8; 32]) -> Self {
                Self(bytes)
            }

            pub const fn as_bytes(&self) -> &[u8; 32] {
                &self.0
            }
        }
    };
}

sha_256!(
    /// The hash of canonical payload bytes, only to detect a conflict.
    PayloadHash
);
sha_256!(
    /// The same key twice has one effect (REQ-A-017). What the engine produces is keyed by the hash
    /// of its content; an owner command brings a random key as 64 hexadecimal characters.
    IdempotencyKey
);

impl FromStr for IdempotencyKey {
    type Err = IdError;

    fn from_str(text: &str) -> Result<Self, IdError> {
        let (pairs, rest) = text.as_bytes().as_chunks::<2>();
        if pairs.len() != 32 || !rest.is_empty() {
            return Err(IdError::NotAKey);
        }
        let mut key = [0; 32];
        for (byte, [high, low]) in key.iter_mut().zip(pairs) {
            *byte = hex_digit(*high)? << 4 | hex_digit(*low)?;
        }
        Ok(Self(key))
    }
}

fn hex_digit(symbol: u8) -> Result<u8, IdError> {
    match symbol {
        b'0'..=b'9' => Ok(symbol - b'0'),
        b'a'..=b'f' => Ok(symbol - b'a' + 10),
        _ => Err(IdError::NotAKey),
    }
}

impl fmt::Display for IdempotencyKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

/// A configuration version: a number that only grows, and the SHA-256 of the version's body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ConfigVersion {
    pub number: u64,
    pub hash: [u8; 32],
}

impl ConfigVersion {
    pub fn of(number: u64, body: &[u8]) -> Self {
        let hash = Sha256::digest(body).into();
        Self { number, hash }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-01-01T00:00:00.123456789Z.
    const NOW: TsNs = TsNs(1_767_225_600_123_456_789);
    const NEXT_MS: TsNs = TsNs(NOW.0 + 1_000_000);
    const NOW_MS: u64 = 1_767_225_600_123;
    /// What the seeded source gives at `NOW` for the seed 42 and the positions 0, 1 and 2, computed
    /// outside this program.
    const SEED_42: [u128; 3] = [
        0x019b76da_a87b_7f5a_875c_a9ea93f1edc5,
        0x019b76da_a87b_759a_8873_0f476bec57ee,
        0x019b76da_a87b_7f83_95da_7e120ca2b578,
    ];
    /// SHA-256 of `abc` (FIPS 180-4).
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn millis(id: Uuid) -> u64 {
        u64::try_from(id.as_u128() >> 80).unwrap()
    }

    fn sources() -> [Box<dyn IdSource>; 2] {
        [Box::new(RandomIds), Box::new(SeededIds::new(42))]
    }

    #[test]
    fn an_id_survives_its_bytes_and_only_a_version_7_uuid_is_an_id() {
        let good = SEED_42[0].to_be_bytes();
        let (mut version_4, mut other_variant) = (good, good);
        version_4[6] = 0x4f;
        other_variant[8] = 0xc7;
        macro_rules! check {
            ($($id:ident),+) => {$(
                assert_eq!($id::from_bytes(good).unwrap().as_bytes(), &good);
                for bad in [version_4, other_variant, [0; 16], [0xff; 16]] {
                    assert_eq!($id::from_bytes(bad), Err(IdError::NotVersion7));
                }
            )+};
        }
        check!(
            EventId, CommandId, DecisionId, OrderId, TradeId, ReceiptId, InstallId
        );
    }

    #[test]
    fn a_trade_id_displays_the_last_30_bits_in_base32() {
        let shown = |low: u32| {
            let id = (SEED_42[0] >> 32 << 32) | u128::from(low);
            TradeId::from_bytes(id.to_be_bytes()).unwrap().to_string()
        };
        // The example of 05 §1; the two bits above the six characters are not shown.
        assert_eq!(shown(0x0ef1_cc57), "T-7F3K2Q");
        assert_eq!(shown(0xcef1_cc57), "T-7F3K2Q");
        for (digit, symbol) in (0..32).zip("0123456789ABCDEFGHJKMNPQRSTVWXYZ".chars()) {
            assert_eq!(shown(digit), format!("T-00000{symbol}"));
        }
    }

    #[test]
    fn two_ids_of_one_millisecond_differ_also_when_displayed() {
        for mut ids in sources() {
            let first = TradeId::draw(&mut *ids, NOW).unwrap();
            let second = TradeId::draw(&mut *ids, NOW).unwrap();
            assert_ne!(first, second);
            assert_ne!(first.to_string(), second.to_string());
        }
    }

    #[test]
    fn a_drawn_id_is_version_7_and_ids_of_different_milliseconds_order_by_time() {
        for mut ids in sources() {
            for _ in 0..100 {
                let early = OrderId::draw(&mut *ids, NOW).unwrap();
                let late = OrderId::draw(&mut *ids, NEXT_MS).unwrap();
                assert!(early < late && early.as_bytes() < late.as_bytes());
                assert_eq!((millis(early.0), millis(late.0)), (NOW_MS, NOW_MS + 1));
                assert_eq!(OrderId::from_bytes(*early.as_bytes()), Ok(early));
            }
        }
    }

    #[test]
    fn a_time_before_1970_is_refused_and_every_other_one_fits() {
        for mut ids in sources() {
            for before in [TsNs(-1), TsNs(i64::MIN)] {
                assert_eq!(ids.draw(before), Err(IdError::BeforeEpoch));
            }
            assert_eq!(ids.draw(TsNs(0)).map(millis), Ok(0));
            assert_eq!(ids.draw(TsNs(i64::MAX)).map(millis), Ok(9_223_372_036_854));
        }
    }

    #[test]
    fn t_a_012_the_seeded_source_repeats_a_run_and_continues_it() {
        let draw = |ids: &mut SeededIds| ids.draw(NOW).unwrap().as_u128();
        let mut first = SeededIds::new(42);
        // A refused time uses no position.
        assert_eq!(first.draw(TsNs(-1)), Err(IdError::BeforeEpoch));
        assert_eq!([(); 3].map(|()| draw(&mut first)), SEED_42);

        let mut restarted = SeededIds::new(42);
        restarted.continue_at(1);
        assert_eq!([(); 2].map(|()| draw(&mut restarted)), SEED_42[1..]);
        // It never goes back.
        restarted.continue_at(1);
        assert_eq!(draw(&mut restarted), draw(&mut first));
    }

    #[test]
    fn another_seed_position_or_time_gives_other_random_bits() {
        let random_bits = |seed, position, at| {
            let mut ids = SeededIds::new(seed);
            ids.continue_at(position);
            ids.draw(at).unwrap().as_u128() << 48
        };
        let base = random_bits(42, 0, NOW);
        for other in [(43, 0, NOW), (42, 1, NOW), (42, 0, NEXT_MS)] {
            assert_ne!(random_bits(other.0, other.1, other.2), base, "{other:?}");
        }
    }

    #[test]
    fn the_seeded_source_stops_after_its_last_position() {
        let mut ids = SeededIds::new(42);
        ids.continue_at(u64::MAX - 1);
        assert!(ids.draw(NOW).is_ok());
        assert_eq!(ids.draw(NOW), Err(IdError::PositionsUsedUp));
    }

    #[test]
    fn a_hash_is_the_sha_256_of_the_bytes() {
        let key: IdempotencyKey = ABC.parse().unwrap();
        assert_eq!(IdempotencyKey::of(b"abc"), key);
        assert_eq!(PayloadHash::of(b"abc").as_bytes(), key.as_bytes());
        let version = ConfigVersion::of(42, b"abc");
        assert_eq!((version.number, &version.hash), (42, key.as_bytes()));
    }

    #[test]
    fn a_key_and_a_hash_survive_their_bytes_and_a_key_its_text() {
        let key: IdempotencyKey = ABC.parse().unwrap();
        assert_eq!(key.to_string(), ABC);
        assert_eq!(IdempotencyKey::from_bytes(*key.as_bytes()), key);
        let hash = PayloadHash::of(b"abc");
        assert_eq!(PayloadHash::from_bytes(*hash.as_bytes()), hash);
    }

    #[test]
    fn a_key_is_64_lower_case_hexadecimal_characters() {
        let digits = "0123456789abcdef".repeat(4);
        let key: IdempotencyKey = digits.parse().unwrap();
        let expected = [0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef];
        assert_eq!(key.as_bytes()[..8], expected);

        let with_last = |last: &str| format!("{}{last}", &ABC[..63]);
        let mut refused = vec![String::new(), ABC[..62].into(), ABC[..63].into()];
        refused.extend([with_last("d0"), with_last("d00"), ABC.to_uppercase()]);
        // The neighbours of the accepted ranges, a sign, a space and a two-byte character.
        refused.extend(["/", ":", "`", "g", "A", "+", " "].map(with_last));
        refused.push(format!("{}é", &ABC[..62]));
        for text in refused {
            let parsed = text.parse::<IdempotencyKey>();
            assert_eq!(parsed, Err(IdError::NotAKey), "{text:?}");
        }
    }
}
