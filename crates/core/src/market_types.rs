//! What the market side hands on: quotes, bars, the chain, and the snapshot that the rules are
//! judged on (11 §3 to §5, 12 §10).
//!
//! `trading` reads these types and calls neither the feed nor the indicator library, so whatever a
//! rule compares is in the snapshot. A value that is not there is `None` and never zero.

use crate::calendar::{Session, SessionDate};
use crate::contract::{ContractError, ContractId, OptionSeries};
use crate::enums::{BarOrigin, FeedQuality, closed_enum};
use crate::num::{Px, Qty, Reading};
use crate::rule::{LookAt, TimeFrame};
use crate::scope::{InstrumentId, OptionClass, UnderlyingId};
use crate::time::TsNs;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

closed_enum! {
    /// Where market data comes from (REQ-MD-004). A recording keeps the provider it was taken from.
    Provider {
        Tastytrade = "tastytrade",
        Ibkr = "ibkr",
        /// A made-up day. It is no market data, and no series of it is ever joined to a real one.
        Synthetic = "synthetic",
    }
}

closed_enum! {
    /// What the prices of a bar are (11 §4). Bars of two bases are never compared.
    PriceBasis {
        /// Half of bid plus ask, from quotes that are good enough to act on.
        Mid = "MID",
        Trade = "TRADE",
        /// The provider's own mark, until it is shown to be the mid.
        Mark = "MARK",
    }
}

closed_enum! {
    /// What is known of the bars of one contract (08, Option history). It is computed from the
    /// stored bars and never stored itself.
    HistoryState {
        Unfilled = "UNFILLED",
        Filling = "FILLING",
        Complete = "COMPLETE",
        Gapped = "GAPPED",
        ListedLate = "LISTED_LATE",
        VendorUnavailable = "VENDOR_UNAVAILABLE",
    }
}

closed_enum! {
    /// Why a quote is not good enough to act on (08, Quote qualification; 11 §3a).
    Unqualified {
        Warming = "WARMING",
        SideMissing = "SIDE_MISSING",
        Crossed = "CROSSED",
        ZeroSize = "ZERO_SIZE",
        BidStale = "SIDE_STALE:bid",
        AskStale = "SIDE_STALE:ask",
        EpochChanged = "EPOCH_CHANGED",
        /// Unchanged, and nothing shows that the feed still lives.
        Unconfirmed = "UNCONFIRMED",
    }
}

/// What a quote or a bar is of. Its text is the `series_key` of `market.db` and of a recording
/// (10 §8, §9).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SeriesKey {
    Contract(ContractId),
    Instrument(InstrumentId),
}

impl fmt::Display for SeriesKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Contract(contract) => contract.fmt(f),
            Self::Instrument(instrument) => instrument.fmt(f),
        }
    }
}

impl FromStr for SeriesKey {
    type Err = ContractError;

    fn from_str(text: &str) -> Result<Self, ContractError> {
        if text.contains(':') {
            text.parse().map(Self::Contract)
        } else {
            let instrument = text.parse().map_err(ContractError::Scope)?;
            Ok(Self::Instrument(instrument))
        }
    }
}

/// Counts the connections of a feed. It grows when the feed connects again or subscribes again to
/// what it had, and never for a further series (11 §3a). A value of an earlier epoch does not
/// qualify (REQ-MD-014).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FeedEpoch(pub u32);

/// A value with its own times, so that a fresh one never hides the age of the one beside it
/// (REQ-MD-014).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timed<T> {
    pub value: T,
    /// The provider's time. Without one the age is counted from `recv_ts` and the value is marked
    /// `NO_SOURCE_TS`.
    pub source_ts: Option<TsNs>,
    pub recv_ts: TsNs,
    pub epoch: FeedEpoch,
    /// The provider's count of its messages, when it has one.
    pub seq: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuoteSide {
    pub price: Px,
    pub size: Option<Qty>,
}

/// Both sides, each with its own age. An index has neither.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quote {
    pub bid: Option<Timed<QuoteSide>>,
    pub ask: Option<Timed<QuoteSide>>,
}

/// The last trade, or the value of an index, which has no size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastPrice {
    pub price: Px,
    /// Contracts of an option, shares of an ETF.
    pub size: Option<Qty>,
    /// All that was traded of it on this session date.
    pub day_volume: Option<Qty>,
}

/// As the provider sent them. They choose strikes and are shown, and never enter money (05 §2).
///
/// The open interest is not one of them: it comes by itself and rarely, and must not make an old
/// delta look new.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Greeks {
    pub delta: Option<Reading>,
    pub gamma: Option<Reading>,
    pub theta: Option<Reading>,
    pub vega: Option<Reading>,
    pub iv: Option<Reading>,
}

/// The identity of a series of bars. Bars of two series are never merged (REQ-MD-006).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BarSeries {
    pub key: SeriesKey,
    pub time_frame: TimeFrame,
    pub basis: PriceBasis,
    pub provider: Provider,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar {
    /// The time it opened.
    pub ts: TsNs,
    pub open: Px,
    pub high: Px,
    pub low: Px,
    pub close: Px,
    /// Contracts of an option, shares of an ETF. An index has none.
    pub volume: Option<Qty>,
    pub origin: BarOrigin,
    /// The session ended before the bar was full.
    pub partial: bool,
}

/// One line of the indicator library (11 §5) with its parameters. The owner chooses the lengths in
/// the condition catalogue (12 §9.2). Those that 11 §5 names are the lengths of the shipped content
/// and of the option figures, and no fixed set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Indicator {
    Ema {
        length: u32,
    },
    Sma {
        length: u32,
    },
    Hma {
        length: u32,
    },
    Vwap,
    HeikinAshiOpen,
    HeikinAshiClose,
    MoxyMomentum,
    MoxySignal,
    MoxyHistogram,
    Macd {
        fast: u32,
        slow: u32,
    },
    MacdSignal {
        fast: u32,
        slow: u32,
        signal: u32,
    },
    MacdHistogram {
        fast: u32,
        slow: u32,
        signal: u32,
    },
    Rsi {
        length: u32,
    },
    StochasticK {
        k: u32,
    },
    StochasticD {
        k: u32,
        d: u32,
    },
    Adx {
        length: u32,
    },
    PlusDi {
        length: u32,
    },
    MinusDi {
        length: u32,
    },
    /// The distance of the close from the EMA, in percent (`ema_distance`).
    EmaDistance {
        length: u32,
    },
    /// The height of the bar in units of the ATR before it (`atr_expansion`).
    AtrExpansion {
        length: u32,
    },
    /// The volume in units of the average before it (`rvol`).
    RelativeVolume {
        length: u32,
    },
    /// The range of the first minutes of the regular session.
    OpeningHigh {
        minutes: u32,
    },
    OpeningLow {
        minutes: u32,
    },
    /// The change of the close over so many bars, in percent.
    Roc {
        bars: u32,
    },
}

/// What a rule reads of one chart. The market side keeps this much ready from the moment the rule
/// is active.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChartNeed {
    pub look_at: LookAt,
    pub time_frame: TimeFrame,
    /// Completed bars that must exist before the rule can be judged (12 §9.2).
    pub warmup_bars: u32,
    /// How many of the newest bars it compares, with the lines on them.
    pub bars: u32,
    pub indicators: Vec<Indicator>,
}

/// One series at the moment of the snapshot. A bar that has not closed is not in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chart {
    pub series: BarSeries,
    /// All completed bars that are stored. The warm-up of a rule is counted against them.
    pub stored_bars: u32,
    /// Those of the current session among them.
    pub session_bars: u32,
    /// The newest completed bar is that of the latest bucket that ended. Otherwise no rule may read
    /// this chart: an older bar is never taken for the current one (11 §4).
    pub current: bool,
    /// The newest first, as many as the rules need.
    pub bars: Vec<Bar>,
    pub lines: Vec<Line>,
}

/// The values of one indicator as they are read, one for each bar of its chart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub indicator: Indicator,
    /// In the order of [`Chart::bars`]. `None`: the indicator has no value on that bar.
    pub values: Vec<Option<Reading>>,
}

/// Everything known of one contract. The trading core gets it too, for each contract that is held.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionState {
    pub contract: ContractId,
    pub quote: Quote,
    /// Whether the quote was good enough to act on at the moment of the snapshot.
    pub qualified: Result<(), Unqualified>,
    /// Whether its bid alone was good enough to price a rung of the stop ladder then (REQ-MD-015).
    pub bid_qualified: Result<(), Unqualified>,
    pub last: Option<Timed<LastPrice>>,
    pub greeks: Option<Timed<Greeks>>,
    pub open_interest: Option<Timed<Qty>>,
    pub history: HistoryState,
    pub charts: Vec<Arc<Chart>>,
}

/// The contracts of one series, by strike and the call before the put.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chain {
    pub series: Arc<OptionSeries>,
    pub contracts: Vec<Arc<OptionState>>,
}

/// Why an instrument has no watched chain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoChain {
    /// It is read and never traded: the VIX.
    AnalyticsOnly,
    /// No series of the class expires on the session date (`NO_SERIES_TODAY`).
    NoSeriesToday(OptionClass),
    /// The calendar or the registry has no valid record of the day (`CALENDAR_UNKNOWN`). These are
    /// the first and the last date of the instrument's calendar.
    CalendarUnknown { from: SessionDate, to: SessionDate },
}

/// The option figures of an instrument that the record of an entry keeps (11 §6). `None`: the
/// figure is unknown, and why it is stands where it is computed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionFigures {
    pub atm_iv: Option<Reading>,
    /// From 0 to 100.
    pub iv_rank: Option<Reading>,
    /// In the unit of the price.
    pub expected_move: Option<Reading>,
    pub put_call: Option<Reading>,
    /// Dollars for a move of one percent.
    pub net_gex: Option<Reading>,
    pub max_pain: Option<Px>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstrumentState {
    pub instrument: InstrumentId,
    /// The session that runs, or the next one from the moment the regular hours end (11 §3).
    /// `None`: the calendar does not know it, and nothing is traded.
    pub session: Option<Session>,
    /// The date of the session before it.
    pub ended: Option<SessionDate>,
    pub feed: FeedQuality,
    pub quote: Quote,
    pub last: Option<Timed<LastPrice>>,
    pub charts: Vec<Arc<Chart>>,
    /// The series that expires on the session date.
    pub chain: Result<Chain, NoChain>,
    pub figures: OptionFigures,
}

/// What the market looked like at one moment. It never changes: the next one is another value that
/// shares what stayed the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarketSnapshot {
    pub at: TsNs,
    pub instruments: Vec<Arc<InstrumentState>>,
    /// A recorded day is played, and its last message has been taken in: nothing in it changes any
    /// more. In a run on live data it is never set, also not in Dry Run (M2), because there nobody
    /// knows which value is the last. So nothing settles by a price of the market there, and a
    /// trade that is held over its expiry waits.
    pub is_day_over: bool,
}

/// The payload of the journal record `FeedQualityChanged` (08, Feed quality).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedQualityChanged {
    pub instrument: InstrumentId,
    pub provider: Provider,
    /// `None` at the start of the subscription.
    pub from: Option<FeedQuality>,
    pub to: FeedQuality,
}

/// What a feed can do: the rows T-CONF-021 to T-CONF-029 of 31 §5. A recording keeps it, and the
/// replay declares it again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedCapabilities {
    pub provider: Provider,
    /// Option quotes in real time, with the size of each side.
    pub option_quotes: bool,
    /// The provider's own time for the bid and for the ask.
    pub side_times: bool,
    pub greeks: bool,
    /// How many series it can send at once. `None`: it has no limit.
    pub max_series: Option<u32>,
    /// The instruments whose value it sends.
    pub instruments: Vec<InstrumentId>,
    /// Its messages carry a count, which shows a lost one.
    pub sequence: bool,
    /// The price bases in which it has the past bars of a listed contract.
    pub history: Vec<PriceBasis>,
    pub expired_history: bool,
}

/// The bars of one series that open from `from` up to but without `to`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryRequest {
    pub series: BarSeries,
    pub from: TsNs,
    pub to: TsNs,
}

/// One message of a feed. Its times are the feed's and never the clock's, so a replay gives what
/// the live session gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeedMessage {
    pub recv_ts: TsNs,
    pub epoch: FeedEpoch,
    pub seq: Option<u64>,
    pub event: FeedEvent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FeedEvent {
    /// The connection stands, in the epoch of this message.
    Connected,
    Disconnected,
    /// The connection lives, though no value changed.
    Alive,
    /// Messages are missing from here until the whole state follows. Only a replay sends it. At it
    /// the engine forgets everything but the finished bars and counts the feed as not connected
    /// (10 §9, 33 §3).
    Gap,
    /// What the provider lists of an underlying, in no order.
    Chain {
        underlying: UnderlyingId,
        contracts: Vec<ContractId>,
    },
    Quote {
        key: SeriesKey,
        bid: SideChange,
        ask: SideChange,
    },
    Last {
        key: SeriesKey,
        last: LastPrice,
        source_ts: Option<TsNs>,
    },
    Greeks {
        contract: ContractId,
        greeks: Greeks,
        source_ts: Option<TsNs>,
    },
    OpenInterest {
        contract: ContractId,
        open_interest: Qty,
        source_ts: Option<TsNs>,
    },
    /// Bars of one series, live ones or an answer to a [`HistoryRequest`], from the oldest on.
    Bars {
        series: BarSeries,
        /// The span that was asked for, also when it comes in parts; of a live bar its own.
        from: TsNs,
        to: TsNs,
        bars: Vec<Bar>,
        /// The request is answered. Never set on a live bar.
        complete: bool,
    },
    /// The provider did not answer the request for this span, in its own words.
    HistoryFailed {
        series: BarSeries,
        from: TsNs,
        to: TsNs,
        problem: String,
    },
}

/// What a message says of one side of a quote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideChange {
    /// Nothing: the side keeps its value and its age.
    Unchanged,
    /// Nobody quotes this side any more.
    Gone,
    Now {
        side: QuoteSide,
        source_ts: Option<TsNs>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stored::is_its_sample;

    /// The records as the first version wrote them. Every later version reads these bytes.
    #[test]
    fn a_change_of_the_feed_quality_is_stored_in_the_bytes_of_its_first_version() {
        let change = |from| FeedQualityChanged {
            instrument: InstrumentId::Vix,
            provider: Provider::Ibkr,
            from,
            to: FeedQuality::Stale,
        };
        is_its_sample(&change(Some(FeedQuality::Live)), "0301010102");
        is_its_sample(&change(None), "03010002");
    }

    /// A recording keeps this JSON, so every later version reads it.
    #[test]
    fn a_declaration_is_stored_in_the_json_of_its_first_version() {
        let declared = FeedCapabilities {
            provider: Provider::Tastytrade,
            option_quotes: true,
            side_times: false,
            greeks: true,
            max_series: Some(100),
            instruments: vec![InstrumentId::Spx, InstrumentId::Vix],
            sequence: false,
            history: vec![PriceBasis::Trade, PriceBasis::Mark],
            expired_history: true,
        };
        let limitless = FeedCapabilities {
            max_series: None,
            ..declared.clone()
        };
        let json = concat!(
            r#"{"provider":"tastytrade","option_quotes":true,"side_times":false,"greeks":true,"#,
            r#""max_series":100,"instruments":["SPX","VIX"],"sequence":false,"#,
            r#""history":["TRADE","MARK"],"expired_history":true}"#,
        );
        for (declared, json) in [
            (declared, json.to_owned()),
            (limitless, json.replace("100", "null")),
        ] {
            assert_eq!(serde_json::to_string(&declared).unwrap(), json);
            let read: FeedCapabilities = serde_json::from_str(&json).unwrap();
            assert_eq!(read, declared);
        }
    }

    /// Two requests of one series can wait at once, and only the span tells their answers apart.
    #[test]
    fn an_answer_names_the_whole_request() {
        let request = HistoryRequest {
            series: BarSeries {
                key: SeriesKey::Instrument(InstrumentId::Spx),
                time_frame: TimeFrame::Min2,
                basis: PriceBasis::Trade,
                provider: Provider::Ibkr,
            },
            from: TsNs(100),
            to: TsNs(200),
        };
        let HistoryRequest { series, from, to } = request.clone();
        let bars = FeedEvent::Bars {
            series: series.clone(),
            from,
            to,
            bars: vec![],
            complete: true,
        };
        let failed = FeedEvent::HistoryFailed {
            series,
            from,
            to,
            problem: "no permission".to_owned(),
        };
        let answered = |event| match event {
            FeedEvent::Bars {
                series, from, to, ..
            }
            | FeedEvent::HistoryFailed {
                series, from, to, ..
            } => Some(HistoryRequest { series, from, to }),
            _ => None,
        };
        assert_eq!(answered(bars), Some(request.clone()));
        assert_eq!(answered(failed), Some(request));
        assert_eq!(answered(FeedEvent::Gap), None);
    }

    #[test]
    fn a_series_key_is_the_contract_or_the_instrument() {
        for (text, is_contract) in [
            ("SPXW:SPX:20261112:5902.5:C", true),
            ("SPX", false),
            ("VIX", false),
        ] {
            let key: SeriesKey = text.parse().unwrap();
            assert_eq!(matches!(key, SeriesKey::Contract(_)), is_contract);
            assert_eq!(key.to_string(), text);
        }
        for text in ["SPXW", ""] {
            let refused = text.parse::<SeriesKey>().unwrap_err();
            let out_of_scope = ContractError::Scope(text.parse::<InstrumentId>().unwrap_err());
            assert_eq!(refused, out_of_scope);
        }
        let refused = "SPX:SPX".parse::<SeriesKey>().unwrap_err();
        assert_eq!(refused, ContractError::NotFiveParts);
    }
}
