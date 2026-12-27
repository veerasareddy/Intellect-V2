//! The stored form of the shared types (10 §2, ADR-0031): one rule for each kind of type.
//!
//! The journal writes `postcard`, which holds no name of a field or a value. So a closed enum is
//! its position, and a new value goes at the end; in JSON the same enum is its text. An id is its
//! bytes, or its one text. What cannot be read is an error and never a default.

use serde::de::Error;
use serde::{Deserialize, Deserializer};

/// Stores a type as the text that `$text` gives, and reads it through the check of its `FromStr`.
macro_rules! stored_as_text {
    ($($name:ident: $text:path),+) => {$(
        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
                to.serialize_str(&$text(self))
            }
        }

        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
                let text = <String as serde::Deserialize>::deserialize(from)?;
                text.parse().map_err(serde::de::Error::custom)
            }
        }
    )+};
}
pub(crate) use stored_as_text;

/// Reads the id that a venue gave. An empty one identifies nothing.
pub(crate) fn native_id<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    let id = String::deserialize(from)?;
    if id.is_empty() {
        return Err(D::Error::custom("the venue's id is empty"));
    }
    Ok(id)
}

/// Proves that a record has the bytes of the committed sample, in hexadecimal digits, and that
/// they give the record again. A sample is never changed: a new version of a record gets a new one.
#[cfg(test)]
pub(crate) fn is_its_sample<T>(record: &T, sample: &str)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let bytes = postcard::to_allocvec(record).unwrap();
    let digits: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(digits, sample);
    let (read, rest) = postcard::take_from_bytes::<T>(&bytes).unwrap();
    assert_eq!((&read, rest), (record, &[][..]));
}

#[cfg(test)]
mod tests {
    use crate::config::VixBucket;
    use crate::contract::*;
    use crate::definition::*;
    use crate::enums::*;
    use crate::id::*;
    use crate::market_types::{HistoryState, PriceBasis, Provider, Unqualified};
    use crate::num::*;
    use crate::reason::ReasonCode;
    use crate::rule::TimeFrame;
    use crate::scope::*;
    use crate::signal_types::*;
    use crate::time::{MonoNs, TsNs};
    use serde::Serialize;
    use serde::de::DeserializeOwned;
    use std::fmt::Debug;
    use std::num::NonZeroU32;

    fn written<T: Serialize>(value: &T) -> Vec<u8> {
        postcard::to_allocvec(value).unwrap()
    }

    fn read<T: DeserializeOwned>(bytes: &[u8]) -> Option<T> {
        let (value, rest) = postcard::take_from_bytes(bytes).ok()?;
        rest.is_empty().then_some(value)
    }

    /// The value has exactly these bytes in the journal, and they give it back; so does its JSON.
    fn stored<T>(value: T, bytes: &[u8])
    where
        T: Serialize + DeserializeOwned + PartialEq + Debug,
    {
        assert_eq!(written(&value), bytes, "{value:?}");
        let json = serde_json::to_string(&value).unwrap();
        assert_eq!(serde_json::from_str::<T>(&json).unwrap(), value);
        assert_eq!(read(bytes), Some(value));
    }

    /// `texts` holds the values in their order.
    fn has_positions<T>(name: &str, texts: &str)
    where
        T: Serialize + DeserializeOwned + PartialEq + Debug,
    {
        let mut count = 0;
        for text in texts.split(' ') {
            let value: T = read(&[count]).unwrap_or_else(|| panic!("{name} {count}"));
            assert_eq!(
                serde_json::to_value(&value).unwrap(),
                text,
                "{name} {count}"
            );
            stored(value, &[count]);
            let other = serde_json::from_value::<T>(format!("{text} ").into());
            assert!(other.is_err(), "{name} {count}");
            count += 1;
        }
        for unknown in [count, 127] {
            assert_eq!(read::<T>(&[unknown]), None, "{name} {unknown}");
        }
    }

    // A line of this list is permanent: a value is only ever added at its end. A changed or a moved
    // one would give every stored record another meaning.
    #[test]
    fn every_closed_enum_keeps_its_positions() {
        macro_rules! check {
            ($($name:ident: $texts:literal;)+) => {$(
                has_positions::<$name>(stringify!($name), $texts);
            )+};
        }
        check! {
            TradeOrigin: "STRATEGY MANUAL EXTERNAL";
            ManagementPolicy: "SYSTEM_MANAGED USER_MANAGED PROTECTION_ONLY UNRESOLVED";
            Book: "LIVE PAPER DRY";
            Environment: "paper live";
            Shield: "RAPID DAY";
            Side: "BUY SELL";
            OrderType: "LMT MKT";
            OrderRole: "ENTRY PROTECT EXIT LEG UNKNOWN";
            Structure: "SINGLE CREDIT_SPREAD DEBIT_SPREAD IRON_CONDOR STRADDLE STRANGLE";
            FeedQuality: "WARMING LIVE STALE DOWN RECOVERING";
            BarOrigin: "live vendor_hist snapshot";
            VogOutcome: "GO NO_GO INSUFFICIENT_DATA BYPASSED";
            InvariantTier: "HALT SCOPE REPORT HEAL";
            SafetyState: "NORMAL DEGRADED HALTED";
            DefinitionState: "DRAFT ACTIVE PAUSED ARCHIVED";
            VenueId: "ibkr tastytrade sim";
            InstrumentId: "SPX SPY QQQ VIX";
            UnderlyingId: "SPX SPY QQQ";
            CurrencyCode: "USD";
            Right: "C P";
            Settlement: "AM PM";
            ExerciseStyle: "EUROPEAN AMERICAN";
            TimeFrame: "1m 2m 5m 10m 15m 30m 1h 1d";
            WealthPlan: "WM231K WM232K WM235K WM2310K WM2320K";
            VixBucket: "under_15 15_to_20 20_to_25 from_25";
            Provider: "tastytrade ibkr synthetic";
            PriceBasis: "MID TRADE MARK";
            HistoryState: "UNFILLED FILLING COMPLETE GAPPED LISTED_LATE VENDOR_UNAVAILABLE";
            Unqualified: "WARMING SIDE_MISSING CROSSED ZERO_SIZE SIDE_STALE:bid SIDE_STALE:ask \
                EPOCH_CHANGED UNCONFIRMED";
            SkipReason: "INSUFFICIENT_BARS STALE NO_BARS NO_VALUE NO_VOLUME FRAME_NOT_BUILT \
                NOT_BUILT RULE_UNSUPPORTED";
            GroupKind: "ALL ANY NOT";
            EntryBasis: "BID MID ASK";
            TargetSource: "TICKET LANE_VIX_BUCKET LANE_INSTRUMENT LANE INSTRUMENT MANUAL";
            Gate: "session_window signal_cooling strategy_rules strike_selection vog plan_version \
                live_approval sizing bounds risk_rails plan_step reservation mode quote_qualified \
                price_band venue_ready intent_valid liquidation_window";
            Judge: "SIGNAL_ENGINE TRADING_CORE RISK_AUTHORITY ACCOUNT_AUTHORITY";
            Stage: "feed_rx book_published indicators rules vog proposed sized approved \
                order_built journal_committed socket_written venue_ack first_fill protect_written \
                protect_ack";
        }
    }

    /// The length before the bytes, as `postcard` writes a text of up to 127 bytes.
    fn text(text: &str) -> Vec<u8> {
        let length = u8::try_from(text.len()).unwrap();
        [&[length], text.as_bytes()].concat()
    }

    fn is_its_text<T>(value: &str, refused: &[&str])
    where
        T: std::str::FromStr + Serialize + DeserializeOwned + PartialEq + Debug,
    {
        stored(value.parse::<T>().ok().unwrap(), &text(value));
        for other in refused {
            assert_eq!(read::<T>(&text(other)), None, "{other:?}");
        }
    }

    #[test]
    fn a_named_identity_is_its_one_text() {
        is_its_text::<OptionClass>("SPXW", &["", "spxw", "ABCDEFG"]);
        is_its_text::<ExpiryDate>("20261112", &["", "20261131", "2026111"]);
        let contract = "SPXW:SPX:20261112:5902.5:C";
        let other_forms = [
            "",
            "SPXW:SPX:20261112:5902.50:C",
            "SPXW:VIX:20261112:5902.5:C",
        ];
        is_its_text::<ContractId>(contract, &other_forms);
        is_its_text::<ScannerId>("spx_oss_call_2m", &["", "ab", "Abc"]);
        is_its_text::<StrategyId>("st_m2x9d1ab", &["", "ab", "Abc"]);
        is_its_text::<ReasonCode>(
            "OUT_OF_SCOPE",
            &["", "WEALTH_EXCLUDED_BOOK", "out_of_scope"],
        );
        let accounts = [
            "",
            "ibkr:paper",
            "ibkr:PAPER:DU1",
            "ibkr:paper:du1",
            "x:paper:DU1",
        ];
        is_its_text::<AccountRef>("ibkr:paper:DU1234567", &accounts);
    }

    const ID: [u8; 16] = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc5_u128.to_be_bytes();

    #[test]
    fn a_drawn_id_is_its_16_bytes() {
        macro_rules! check {
            ($($id:ident),+) => {$(
                stored($id::from_bytes(ID).unwrap(), &ID);
                assert_eq!(read::<$id>(&[0; 16]), None);
            )+};
        }
        check!(
            EventId, CommandId, DecisionId, OrderId, TradeId, ReceiptId, InstallId
        );
        let receipt_id = ReceiptId::from_bytes(ID).unwrap();
        let revision = ReceiptRevision {
            receipt_id,
            revision: 2,
        };
        stored(revision, &[&ID[..], &[2]].concat());
    }

    #[test]
    fn a_hash_is_its_32_bytes_and_a_version_starts_at_1() {
        let bytes: [u8; 32] = std::array::from_fn(|at| at as u8);
        stored(PayloadHash::from_bytes(bytes), &bytes);
        stored(IdempotencyKey::from_bytes(bytes), &bytes);
        let version = ConfigVersion {
            number: 42,
            hash: bytes,
        };
        stored(version, &[&[42], &bytes[..]].concat());
        stored(DefinitionVersion::new(3).unwrap(), &[3]);
        assert_eq!(read::<DefinitionVersion>(&[0]), None);
    }

    /// A signed number is written with its sign in the lowest bit: -1 is 1, 1 is 2.
    #[test]
    fn a_number_and_a_time_are_whole_numbers_of_their_unit() {
        stored(Px::from_micros(-1), &[1]);
        stored(Px::from_micros(4_250_000), &[0xa0, 0xe6, 0x86, 0x04]);
        stored(Qty::new(-200), &[0x8f, 0x03]);
        stored(Pct::from_micros(30_000), &[0xe0, 0xd4, 0x03]);
        stored(Multiplier::new(100), &[0xc8, 0x01]);
        stored(Reading::from_millionths(-654_167), &[0xad, 0xed, 0x4f]);
        stored(Money::from_micros(-3, CurrencyCode::Usd), &[5, 0]);
        stored(TsNs(1), &[2]);
        stored(MonoNs(-2), &[3]);
    }

    #[test]
    fn a_key_holds_its_whole_account_and_a_venue_id_that_is_not_empty() {
        let first = NonZeroU32::MIN;
        let account: AccountRef = "ibkr:live:DU1234567".parse().unwrap();
        let account_bytes = text("ibkr:live:DU1234567");

        let key = ExecKey::new(account.clone(), "0000e0d5.01", first).unwrap();
        stored(
            key,
            &[&account_bytes[..], &text("0000e0d5.01"), &[1]].concat(),
        );
        for (id, correction) in [("", 1), ("0000e0d5.01", 0)] {
            let bytes = [&account_bytes[..], &text(id), &[correction]].concat();
            assert_eq!(read::<ExecKey>(&bytes), None);
        }

        let reference = VenueContractRef::new(VenueId::Tastytrade, ".SPXW", first).unwrap();
        stored(reference, &[&[1], &text(".SPXW")[..], &[1]].concat());
        assert_eq!(read::<VenueContractRef>(&[1, 0, 1]), None);

        let contract = "SPY:SPY:20261112:590:P";
        for (holding, bytes) in [
            (
                Holding::Contract(contract.parse().unwrap()),
                [&[0], &text(contract)[..]].concat(),
            ),
            (Holding::DeliveredStock(UnderlyingId::Spy), vec![1, 1]),
        ] {
            let account = account.clone();
            let exposure = ExposureKey { account, holding };
            let bytes = [&account_bytes[..], &bytes].concat();
            stored(exposure.clone(), &bytes);
            let trade_id = TradeId::from_bytes(ID).unwrap();
            let allocation = AllocationId { exposure, trade_id };
            stored(allocation, &[&bytes[..], &ID].concat());
        }
    }

    /// The error of a refused account reaches a log, so it must not repeat the number.
    #[test]
    fn a_refused_account_is_not_repeated() {
        for account in [
            "ibkr:live:du1234567",
            "DU1234567",
            "DU1234567:live:DU1234567",
        ] {
            let refused = serde_json::from_value::<AccountRef>(account.into());
            let shown = refused.unwrap_err().to_string().to_uppercase();
            assert!(!shown.contains("1234567"), "{shown}");
        }
    }
}
