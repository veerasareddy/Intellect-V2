//! The market operations and topics of 19 and the session player (§2; §4 "Market queries" and
//! "Recorder and session player"; §5).
//!
//! A page works no figure out, so whatever it shows is here. What is not known is `null`, or
//! `Known::Unknown` where the page also shows the reason, and never zero. A time is an ISO text
//! with the offset of the exchange's zone. A `symbol` or a `contract_id` in a request is a plain
//! text, because one that this build does not trade has a refusal of its own.

use super::text::{NoFields, OptionSide, Text, Word, words};
use crate::envelope::Refusal;
use intellect_core::calendar::{SessionDate, ZoneName};
use intellect_core::config::VixBucket;
use intellect_core::contract::{ContractId, ExpiryDate};
use intellect_core::enums::{BarOrigin, FeedQuality};
use intellect_core::market_types::{HistoryState, Provider};
use intellect_core::num::{CurrencyCode, Money, NumError, Pct, Px, Reading};
use intellect_core::rule::TimeFrame;
use intellect_core::scope::InstrumentId;
use serde::de::value::MapAccessDeserializer;
use serde::de::{self, DeserializeOwned, DeserializeSeed, IntoDeserializer, MapAccess};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value, map};
use std::error::Error;
use std::fmt;
use std::num::NonZeroU32;
use std::str::FromStr;
use ts_rs::{Config, TS};

words! {
    FeedQuality { Warming, Live, Stale, Down, Recovering }
    TimeFrame { Min1, Min2, Min5, Min10, Min15, Min30, Hour1, Day1 }
    BarOrigin { Live, VendorHist, Snapshot }
    HistoryState { Unfilled, Filling, Complete, Gapped, ListedLate, VendorUnavailable }
    Provider { Tastytrade, Ibkr, Synthetic }
    VixBucket { Under15, From15To20, From20To25, From25 }
}

/// The request of `market.quotes`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct QuotesRequest {
    pub symbols: Vec<String>,
}

#[derive(Debug, Serialize, TS)]
pub struct Quotes {
    pub quotes: Vec<InstrumentQuote>,
}

/// Also the snapshot and each delta of the topic `quotes`.
#[derive(Debug, Serialize, TS)]
pub struct InstrumentQuote {
    pub symbol: Text<InstrumentId>,
    pub last: Option<Text<Px>>,
    // Against the close of the session before.
    pub change: Option<Text<Px>>,
    // The change as a share of that close: 0.01 is 1 %.
    pub change_pct: Option<Text<Pct>>,
    pub quality: Word<FeedQuality>,
    // The age of `last` when this was sent.
    pub age_ms: Option<u64>,
    // What put-call parity gives while `last` lags the option chain, else `null` (REQ-MD-013).
    pub implied: Option<Text<Px>>,
}

/// The answer to `market.feed_health`, whose request is `NoFields`.
#[derive(Debug, Serialize, TS)]
pub struct FeedHealth {
    pub instruments: Vec<InstrumentFeed>,
}

#[derive(Debug, Serialize, TS)]
pub struct InstrumentFeed {
    pub symbol: Text<InstrumentId>,
    pub quality: Word<FeedQuality>,
}

/// The request of each query about one instrument: `market.expiries`, `market.strikes`,
/// `market.context`, `market.intelligence` and `tracking.market_context`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct InstrumentRequest {
    pub symbol: String,
}

#[derive(Debug, Serialize, TS)]
pub struct Expiries {
    pub symbol: Text<InstrumentId>,
    pub expiries: Vec<Text<ExpiryDate>>,
}

/// The request of `market.chain`.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ChainRequest {
    pub symbol: String,
    pub expiry: Text<ExpiryDate>,
}

/// Also the snapshot of the topic `chain`. A delta has only the strikes that changed.
#[derive(Debug, Serialize, TS)]
pub struct OptionChain {
    pub symbol: Text<InstrumentId>,
    pub expiry: Text<ExpiryDate>,
    pub spot: Option<Text<Px>>,
    // The listed strike nearest to the spot.
    pub atm_strike: Option<Text<Px>>,
    pub quality: Word<FeedQuality>,
    // The age of the oldest Greeks of the chain when this was sent.
    pub greeks_age_ms: Option<u64>,
    pub strikes: Vec<ChainStrike>,
}

/// In a delta, a strike that left the chain has neither side.
#[derive(Debug, Serialize, TS)]
pub struct ChainStrike {
    pub strike: Text<Px>,
    pub call: Option<ChainOption>,
    pub put: Option<ChainOption>,
}

#[derive(Debug, Serialize, TS)]
pub struct ChainOption {
    pub contract_id: Text<ContractId>,
    pub bid: Option<Text<Px>>,
    pub ask: Option<Text<Px>>,
    pub mid: Option<Text<Px>>,
    pub delta: Option<Text<Reading>>,
    pub gamma: Option<Text<Reading>>,
    pub theta: Option<Text<Reading>>,
    pub vega: Option<Text<Reading>>,
    pub iv: Option<Text<Reading>>,
    // The age of the quote when this was sent.
    pub age_ms: Option<u64>,
    // `null` while the contract has too few bars.
    pub moxy: Option<Momentum>,
}

/// Reads one of two types by the field that only this one has, so that a refusal names what is
/// wrong in it. With `untagged` serde tries both, and then says only that none matched.
pub(super) fn read_either<T, A: DeserializeOwned, B: DeserializeOwned, E: de::Error>(
    fields: Map<String, Value>,
    (a_field, a): (&str, fn(A) -> T),
    (b_field, b): (&str, fn(B) -> T),
) -> Result<T, E> {
    if fields.contains_key(a_field) {
        read_fields(fields).map(a)
    } else if fields.contains_key(b_field) {
        read_fields(fields).map(b)
    } else {
        let problem = format_args!("missing field `{a_field}` or `{b_field}`");
        Err(E::custom(problem))
    }
}

fn read_fields<T: DeserializeOwned, E: de::Error>(fields: Map<String, Value>) -> Result<T, E> {
    let fields = Fields {
        rest: fields.into_iter(),
        name: String::new(),
        value: Value::Null,
    };
    T::deserialize(MapAccessDeserializer::new(fields)).map_err(E::custom)
}

/// The fields of an object, one after the other. serde names a field that is missing or not known;
/// this also names the one whose value is refused.
struct Fields {
    rest: map::IntoIter,
    name: String,
    value: Value,
}

impl<'de> MapAccess<'de> for Fields {
    type Error = serde_json::Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, Self::Error> {
        let Some((name, value)) = self.rest.next() else {
            return Ok(None);
        };
        (self.name, self.value) = (name, value);
        let name = self.name.as_str().into_deserializer();
        seed.deserialize(name).map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(
        &mut self,
        seed: V,
    ) -> Result<V::Value, Self::Error> {
        let value = std::mem::take(&mut self.value);
        seed.deserialize(value)
            .map_err(|problem| de::Error::custom(format_args!("`{}`: {problem}", self.name)))
    }
}

/// The request of `market.bars`: the chart of an instrument, or that of one option.
#[derive(Debug, TS)]
#[ts(untagged)]
pub enum BarsRequest {
    Instrument(InstrumentBars),
    Contract(ContractBars),
}

impl<'de> Deserialize<'de> for BarsRequest {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        read_either(
            Map::deserialize(from)?,
            ("symbol", Self::Instrument),
            ("contract_id", Self::Contract),
        )
    }
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct InstrumentBars {
    pub symbol: String,
    pub tf: Word<TimeFrame>,
    pub sessions: NonZeroU32,
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ContractBars {
    pub contract_id: String,
    pub tf: Word<TimeFrame>,
    pub sessions: NonZeroU32,
}

/// One value for each bar, `null` before the first one that the line has.
type ChartLine = Vec<Option<Text<Reading>>>;

/// Also the snapshot of the topic `bars`. A delta has only the bars that are new or replaced.
///
/// Every list has one value for each bar, in the order of `bars`.
#[derive(Debug, Serialize, TS)]
pub struct ChartBars {
    pub symbol: Text<InstrumentId>,
    // `null` for the chart of the instrument itself.
    pub contract_id: Option<Text<ContractId>>,
    pub tf: Word<TimeFrame>,
    pub bars: Vec<ChartBar>,
    pub origins: Vec<Word<BarOrigin>>,
    pub heikin_ashi: Vec<HeikinAshi>,
    pub ema_8: ChartLine,
    pub ema_21: ChartLine,
    pub ema_50: ChartLine,
    pub ema_100: ChartLine,
    pub sma_18: ChartLine,
    pub hma_21: ChartLine,
    // `null` for a series without volume.
    pub vwap: Option<ChartLine>,
    pub moxy: Vec<Option<MoxyPoint>>,
    // At the last bar.
    pub moxy_state: Option<MoxyState>,
}

#[derive(Debug, Serialize, TS)]
pub struct ChartBar {
    // When the bar begins.
    pub start: String,
    pub open: Text<Px>,
    pub high: Text<Px>,
    pub low: Text<Px>,
    pub close: Text<Px>,
}

#[derive(Debug, Serialize, TS)]
pub struct HeikinAshi {
    pub open: Text<Reading>,
    pub high: Text<Reading>,
    pub low: Text<Reading>,
    pub close: Text<Reading>,
}

#[derive(Debug, Serialize, TS)]
pub struct MoxyPoint {
    pub momentum: Text<Reading>,
    pub signal: Text<Reading>,
    pub histogram: Text<Reading>,
}

#[derive(Debug, Serialize, TS)]
pub struct MoxyState {
    pub momentum: Momentum,
    pub acceleration: Acceleration,
    pub zero_line: ZeroLine,
}

/// The momentum against its signal line.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum Momentum {
    Bull,
    Bear,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum Acceleration {
    Up,
    Down,
}

/// The momentum against zero.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum ZeroLine {
    Above,
    Below,
}

/// The answer to `market.history_readiness`, whose request is `NoFields`.
#[derive(Debug, Serialize, TS)]
pub struct HistoryReadiness {
    pub instruments: Vec<InstrumentReadiness>,
}

/// How much of the option history of an instrument is there (11 §4a, §6b).
#[derive(Debug, Serialize, TS)]
pub struct InstrumentReadiness {
    pub symbol: Text<InstrumentId>,
    // `complete` as a share of `fillable`. `null` without a chain.
    pub ready_pct: Option<Text<Pct>>,
    // The share that opens the entries.
    pub gate_pct: Text<Pct>,
    pub entries_open: bool,
    pub complete: u32,
    // Every contract but those listed late or unavailable at the vendor.
    pub fillable: u32,
    pub filling: Vec<Text<ContractId>>,
    pub gapped: Vec<Text<ContractId>>,
    pub listed_late: Vec<Text<ContractId>>,
    pub vendor_unavailable: Vec<Text<ContractId>>,
    pub unfilled: Vec<Text<ContractId>>,
    // They are no gaps and count against nothing: the mark of the contract did not change.
    pub quiet: Vec<QuietStretch>,
    pub oldest_incomplete: Option<Text<ContractId>>,
    pub source: Option<Word<Provider>>,
    pub last_topup: Option<String>,
    pub next_topup: Option<String>,
    // The contracts with the bars that VOG asks for.
    pub vog_ready: u32,
    pub vog_min_bars: u32,
    // The contracts with the bars that Moxy asks for.
    pub moxy_ready: u32,
    pub moxy_min_bars: u32,
    // The contracts with every bar of the last `window_sessions` sessions.
    pub full_history: u32,
    pub window_sessions: u32,
}

/// More than ten minutes of today in which the mark of a contract did not change. A contract can
/// have several.
#[derive(Debug, Serialize, TS)]
pub struct QuietStretch {
    pub contract_id: Text<ContractId>,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Serialize, TS)]
pub struct Strikes {
    pub symbol: Text<InstrumentId>,
    pub currency: Text<CurrencyCode>,
    pub zone: Text<ZoneName>,
    pub atm_strike: Option<Text<Px>>,
    // The two-minute bars that VOG asks for.
    pub min_bars: u32,
    // The instruments that are watched.
    pub instruments: Vec<Text<InstrumentId>>,
    pub strikes: Vec<StrikeHistory>,
}

#[derive(Debug, Serialize, TS)]
pub struct StrikeHistory {
    pub contract_id: Text<ContractId>,
    pub side: OptionSide,
    pub strike: Text<Px>,
    pub state: Word<HistoryState>,
    // The two-minute bars that are stored.
    pub bars: u32,
}

/// The answer to `market.context` and to `tracking.market_context`.
#[derive(Debug, Serialize, TS)]
pub struct MarketContext {
    pub symbol: Text<InstrumentId>,
    pub vix: Option<VixLevel>,
    pub expected_move: Option<ExpectedMove>,
    pub moxy_calls: Option<MoxyState>,
    pub moxy_puts: Option<MoxyState>,
    pub strikes_ready: u32,
    pub strikes_total: u32,
}

#[derive(Debug, Serialize, TS)]
pub struct VixLevel {
    pub value: Text<Px>,
    pub regime: Word<VixBucket>,
}

/// The move of the day and the range that it gives.
#[derive(Debug, Serialize, TS)]
pub struct ExpectedMove {
    pub amount: Text<Px>,
    pub low: Text<Px>,
    pub high: Text<Px>,
}

/// A figure, or the reason in words why there is none (REQ-UI-055).
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Known<T> {
    Value(T),
    Unknown(String),
}

/// The option figures of an instrument, card by card (11 §6b).
#[derive(Debug, Serialize, TS)]
pub struct Intelligence {
    pub symbol: Text<InstrumentId>,
    // The instruments that are watched.
    pub instruments: Vec<Text<InstrumentId>>,
    // The time that the figures are of.
    pub now: String,
    pub expiry: Option<Text<ExpiryDate>>,
    pub spot: Option<Text<Px>>,
    // Of every price and premium here.
    pub currency: Text<CurrencyCode>,
    pub signal: SignalVote,
    pub iv: IvRegime,
    pub expected_move: Known<MoveCard>,
    pub put_call: Known<PutCall>,
    pub gamma: Known<GammaExposure>,
    pub zones: StrikeZones,
    pub moxy: MoxyAggregate,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum Lean {
    Bull,
    Bear,
    Neutral,
}

/// The vote of the cards that can lean.
#[derive(Debug, Serialize, TS)]
pub struct SignalVote {
    pub lean: Lean,
    // False when too few cards have a value to say anything.
    pub enough: bool,
    pub voted: u32,
    pub up: u32,
    pub neither: u32,
    pub down: u32,
}

/// What options cost, and who that favours. It is no direction.
#[derive(Debug, Serialize, TS)]
pub struct IvRegime {
    pub call_iv: Known<Text<Reading>>,
    pub put_iv: Known<Text<Reading>>,
    pub atm_iv: Known<Text<Reading>>,
    pub realised: Known<RealisedVolatility>,
    // `atm_iv` divided by the realised volatility.
    pub iv_to_realised: Known<Text<Reading>>,
    pub favours: Known<Favours>,
    // From 0 to 100.
    pub iv_rank: Known<Text<Reading>>,
    // The four below are of the strike at the money.
    pub spread: Known<Text<Px>>,
    pub gamma: Known<Text<Reading>>,
    pub theta: Known<Text<Reading>>,
    pub vega: Known<Text<Reading>>,
}

#[derive(Debug, Serialize, TS)]
pub struct RealisedVolatility {
    pub value: Text<Reading>,
    // How many sessions it was worked out from.
    pub sessions: u32,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum Favours {
    Buyers,
    Sellers,
    Fair,
}

#[derive(Debug, Serialize, TS)]
pub struct MoveCard {
    #[serde(flatten)]
    pub range: ExpectedMove,
    // The amount as a share of the spot.
    pub pct: Text<Pct>,
    pub prior_close: Known<Text<Px>>,
    pub lean: Known<Lean>,
}

#[derive(Debug, Serialize, TS)]
pub struct PutCall {
    // The premium of the puts divided by that of the calls.
    pub ratio: Text<Reading>,
    pub call_premium: Text<Reading>,
    pub put_premium: Text<Reading>,
    // The premium of the calls as a share of both.
    pub call_share: Text<Pct>,
    pub lean: Lean,
}

/// Whether the market trends or is pinned. It is no direction.
#[derive(Debug, Serialize, TS)]
pub struct GammaExposure {
    // Of `net_gex` and each `gex`: plain amounts, not in millions, for a move of 1 % (11 §6).
    pub currency: Text<CurrencyCode>,
    pub net_gex: Text<Reading>,
    // Unknown when the net exposure is exactly zero.
    pub regime: Known<GammaRegime>,
    pub call_wall: Option<Text<Px>>,
    pub put_wall: Option<Text<Px>>,
    // The strikes whose calls carry the most, the largest first.
    pub top_calls: Vec<StrikeExposure>,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum GammaRegime {
    Short,
    Long,
}

#[derive(Debug, Serialize, TS)]
pub struct StrikeExposure {
    pub strike: Text<Px>,
    pub gex: Text<Reading>,
}

#[derive(Debug, Serialize, TS)]
pub struct StrikeZones {
    pub max_pain: Known<Text<Px>>,
    pub atm_gamma: Known<Text<Reading>>,
    // The strikes above the spot whose calls have the highest gamma.
    pub resistance: Known<Vec<StrikeGamma>>,
    // The strikes below the spot whose puts have the highest gamma.
    pub support: Known<Vec<StrikeGamma>>,
    pub lean: Known<Lean>,
}

#[derive(Debug, Serialize, TS)]
pub struct StrikeGamma {
    pub strike: Text<Px>,
    pub gamma: Text<Reading>,
}

#[derive(Debug, Serialize, TS)]
pub struct MoxyAggregate {
    pub calls: Known<MoxySide>,
    pub puts: Known<MoxySide>,
    pub lean: Known<Lean>,
}

/// Moxy of the summed bars of one side.
#[derive(Debug, Serialize, TS)]
pub struct MoxySide {
    pub points: Vec<AggregatePoint>,
    pub state: MoxyState,
    pub strikes: u32,
    // Those that are not read: a strike of the band without a complete history, and one without a
    // delta.
    pub left_out: u32,
}

#[derive(Debug, Serialize, TS)]
pub struct AggregatePoint {
    // When the bar begins.
    pub start: String,
    #[serde(flatten)]
    pub values: MoxyPoint,
}

/// The answer to `player.sessions`, whose request is `NoFields`.
#[derive(Debug, Serialize, TS)]
pub struct PlayerSessions {
    pub sessions: Vec<PlayerSession>,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct PlayerSession {
    // The name that a LOAD gives.
    pub session: String,
    pub kind: SessionKind,
    pub date: Text<SessionDate>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum SessionKind {
    Recorded,
    Synthetic,
}

/// The body of `player.control`.
// The variants hold types of their own: `ts-rs` warns about `deny_unknown_fields` on an enum.
#[derive(Debug, Deserialize, TS)]
#[serde(tag = "action", rename_all = "UPPERCASE")]
pub enum PlayerControl {
    Load(PlayerLoad),
    Play(NoFields),
    Pause(NoFields),
    Step(NoFields),
    Leave(PlayerLeave),
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct PlayerLoad {
    pub session: String,
    // In USD.
    pub start_capital: Text<StartCapital>,
    pub runs: PlayedWith,
    // Of the confirmation of a restart, where one was asked for.
    pub token: Option<String>,
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct PlayerLeave {
    // Of the confirmation of a restart, where one was asked for.
    pub token: Option<String>,
}

/// Whose settings and definitions play: the shipped ones, or a copy of the owner's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "UPPERCASE")]
pub enum PlayedWith {
    Shipped,
    Own,
}

/// The capital that a played session starts with: an amount of USD above zero (33 §5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartCapital(Money);

impl StartCapital {
    /// The money of a run is stored in micro-dollars in an i64 (10), which ends at nine million
    /// millions of USD. No day gains or loses its way from here to there.
    const MOST: Money = Money::from_micros(1_000_000_000_000_000, CurrencyCode::Usd);

    pub const fn money(self) -> Money {
        self.0
    }
}

impl FromStr for StartCapital {
    type Err = StartCapitalError;

    fn from_str(text: &str) -> Result<Self, StartCapitalError> {
        let currency = CurrencyCode::Usd.to_string();
        let money = Money::parse(text, &currency).map_err(StartCapitalError::NotAnAmount)?;
        if money.micros() <= 0 {
            Err(StartCapitalError::NotAboveZero)
        } else if money.micros() > Self::MOST.micros() {
            Err(StartCapitalError::TooLarge)
        } else {
            Ok(Self(money))
        }
    }
}

impl fmt::Display for StartCapital {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.amount_text())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartCapitalError {
    NotAnAmount(NumError),
    NotAboveZero,
    TooLarge,
}

impl fmt::Display for StartCapitalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAnAmount(error) => error.fmt(f),
            Self::NotAboveZero => f.write_str("the starting capital is not above zero"),
            Self::TooLarge => {
                let most = StartCapital::MOST;
                let (amount, currency) = (most.amount_text(), most.currency());
                write!(f, "the starting capital is above {amount} {currency}")
            }
        }
    }
}

impl Error for StartCapitalError {}

/// The snapshot of the topic `player` and each delta.
#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
pub struct PlayerState {
    pub loaded: Option<LoadedSession>,
    // Why the last LOAD did not load its session. It is left out otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub not_loaded: Option<Refusal>,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct LoadedSession {
    #[serde(flatten)]
    pub session: PlayerSession,
    // In USD.
    pub start_capital: Text<StartCapital>,
    pub runs: PlayedWith,
    // The time that the session has reached.
    pub position: String,
    pub playing: bool,
    // The last message of the day has been played.
    pub over: bool,
    // A broker is linked, and nobody watches it while the session is loaded.
    pub broker_unwatched: bool,
}

pub(crate) fn declarations(cfg: &Config) -> Vec<String> {
    vec![
        QuotesRequest::decl(cfg),
        Quotes::decl(cfg),
        InstrumentQuote::decl(cfg),
        FeedHealth::decl(cfg),
        InstrumentFeed::decl(cfg),
        InstrumentRequest::decl(cfg),
        Expiries::decl(cfg),
        ChainRequest::decl(cfg),
        OptionChain::decl(cfg),
        ChainStrike::decl(cfg),
        ChainOption::decl(cfg),
        BarsRequest::decl(cfg),
        InstrumentBars::decl(cfg),
        ContractBars::decl(cfg),
        ChartBars::decl(cfg),
        ChartBar::decl(cfg),
        HeikinAshi::decl(cfg),
        MoxyPoint::decl(cfg),
        MoxyState::decl(cfg),
        Momentum::decl(cfg),
        Acceleration::decl(cfg),
        ZeroLine::decl(cfg),
        HistoryReadiness::decl(cfg),
        InstrumentReadiness::decl(cfg),
        QuietStretch::decl(cfg),
        Strikes::decl(cfg),
        StrikeHistory::decl(cfg),
        MarketContext::decl(cfg),
        VixLevel::decl(cfg),
        ExpectedMove::decl(cfg),
        Known::<()>::decl(cfg),
        Intelligence::decl(cfg),
        Lean::decl(cfg),
        SignalVote::decl(cfg),
        IvRegime::decl(cfg),
        RealisedVolatility::decl(cfg),
        Favours::decl(cfg),
        MoveCard::decl(cfg),
        PutCall::decl(cfg),
        GammaExposure::decl(cfg),
        GammaRegime::decl(cfg),
        StrikeExposure::decl(cfg),
        StrikeZones::decl(cfg),
        StrikeGamma::decl(cfg),
        MoxyAggregate::decl(cfg),
        MoxySide::decl(cfg),
        AggregatePoint::decl(cfg),
        PlayerSessions::decl(cfg),
        PlayerSession::decl(cfg),
        SessionKind::decl(cfg),
        PlayerControl::decl(cfg),
        PlayerLoad::decl(cfg),
        PlayerLeave::decl(cfg),
        PlayedWith::decl(cfg),
        PlayerState::decl(cfg),
        LoadedSession::decl(cfg),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::de::DeserializeOwned;
    use serde_json::{Value, from_str, from_value, json, to_value};
    use std::fmt::Debug;

    const SPEC: &str = include_str!("../../../../docs/spec/interface/19-ui-contract.md");
    const METRICS: &str = include_str!("../../../../docs/spec/data/11-market-data.md");
    const CALL: &str = "SPXW:SPX:20261112:5900:C";
    const PUT: &str = "SPXW:SPX:20261112:5900:P";

    fn text<T: FromStr<Err: Debug>>(text: &str) -> Text<T> {
        Text(text.parse().unwrap())
    }

    fn some<T: FromStr<Err: Debug>>(value: &str) -> Option<Text<T>> {
        Some(text(value))
    }

    fn problem<T: DeserializeOwned + Debug>(request: Value) -> String {
        from_value::<T>(request).unwrap_err().to_string()
    }

    #[test]
    fn a_request_names_its_symbols_its_expiry_and_nothing_else() {
        let quotes: QuotesRequest = from_value(json!({"symbols": ["SPX", "ES"]})).unwrap();
        assert_eq!(quotes.symbols, ["SPX", "ES"]);
        let one: InstrumentRequest = from_value(json!({"symbol": "SPX"})).unwrap();
        assert_eq!(one.symbol, "SPX");
        let chain = json!({"symbol": "SPX", "expiry": "20261112"});
        let chain: ChainRequest = from_value(chain).unwrap();
        assert_eq!(
            (chain.symbol.as_str(), chain.expiry),
            ("SPX", text("20261112"))
        );
        let date = json!({"symbol": "SPX", "expiry": "2026-11-12"});
        assert!(from_value::<ChainRequest>(date).is_err());
    }

    #[test]
    fn a_quote_that_is_not_known_is_null() {
        let quote = InstrumentQuote {
            symbol: text("SPX"),
            last: some("5901.25"),
            change: some("-12.50"),
            change_pct: some("-0.002114"),
            quality: Word(FeedQuality::Live),
            age_ms: Some(2400),
            implied: some("5902.05"),
        };
        let silent = InstrumentQuote {
            symbol: text("VIX"),
            last: None,
            change: None,
            change_pct: None,
            quality: Word(FeedQuality::Warming),
            age_ms: None,
            implied: None,
        };
        let written = to_value(Quotes {
            quotes: vec![quote, silent],
        });
        let expected = json!({"quotes": [
            {"symbol": "SPX", "last": "5901.25", "change": "-12.50", "change_pct": "-0.002114",
             "quality": "LIVE", "age_ms": 2400, "implied": "5902.05"},
            {"symbol": "VIX", "last": null, "change": null, "change_pct": null,
             "quality": "WARMING", "age_ms": null, "implied": null},
        ]});
        assert_eq!(written.unwrap(), expected);
    }

    #[test]
    fn a_strike_has_both_its_sides_and_a_side_all_its_greeks() {
        let call = ChainOption {
            contract_id: text(CALL),
            bid: some("4.20"),
            ask: some("4.30"),
            mid: some("4.25"),
            delta: some("0.30"),
            gamma: some("0.004"),
            theta: some("-9.10"),
            vega: some("0.50"),
            iv: some("0.142"),
            age_ms: Some(80),
            moxy: Some(Momentum::Bull),
        };
        let written = to_value(OptionChain {
            symbol: text("SPX"),
            expiry: text("20261112"),
            spot: some("5901.25"),
            atm_strike: some("5900.00"),
            quality: Word(FeedQuality::Live),
            greeks_age_ms: Some(900),
            strikes: vec![ChainStrike {
                strike: text("5900.00"),
                call: Some(call),
                put: None,
            }],
        });
        let expected = json!({
            "symbol": "SPX", "expiry": "20261112", "spot": "5901.25", "atm_strike": "5900.00",
            "quality": "LIVE", "greeks_age_ms": 900,
            "strikes": [{"strike": "5900.00", "put": null, "call": {
                "contract_id": CALL, "bid": "4.20", "ask": "4.30", "mid": "4.25",
                "delta": "0.30", "gamma": "0.004", "theta": "-9.10", "vega": "0.50", "iv": "0.142",
                "age_ms": 80, "moxy": "BULL",
            }}],
        });
        assert_eq!(written.unwrap(), expected);
    }

    #[test]
    fn a_chart_is_asked_for_by_an_instrument_or_a_contract_and_never_by_both() {
        assert!(SPEC.contains(r#"takes `{ "symbol" | "contract_id", "tf", "sessions" }`"#));
        let symbol = json!({"symbol": "SPX", "tf": "5m", "sessions": 5});
        let BarsRequest::Instrument(read) = from_value(symbol.clone()).unwrap() else {
            panic!("not the chart of an instrument");
        };
        assert_eq!(
            (read.symbol.as_str(), read.tf),
            ("SPX", Word(TimeFrame::Min5))
        );
        assert_eq!(read.sessions.get(), 5);
        let contract = json!({"contract_id": CALL, "tf": "2m", "sessions": 1});
        let BarsRequest::Contract(read) = from_value(contract.clone()).unwrap() else {
            panic!("not the chart of a contract");
        };
        assert_eq!(
            (read.contract_id.as_str(), read.tf),
            (CALL, Word(TimeFrame::Min2))
        );

        let of_symbol = "unknown field `limit`, expected one of `symbol`";
        let of_contract = "unknown field `limit`, expected one of `contract_id`";
        let both = "unknown field `contract_id`";
        for (request, field, value, expected) in [
            (&symbol, "contract_id", json!(CALL), both),
            (&symbol, "limit", json!(1), of_symbol),
            (&contract, "limit", json!(1), of_contract),
            (&symbol, "symbol", json!(null), "`symbol`: invalid type"),
            (&symbol, "tf", json!("3m"), "`tf`: unknown variant `3m`"),
            (&contract, "sessions", json!(0), "`sessions`: invalid value"),
        ] {
            let mut other = request.clone();
            other[field] = value;
            let problem = problem::<BarsRequest>(other);
            assert!(problem.starts_with(expected), "{problem}");
        }
        for (request, field, expected) in [
            (&symbol, "symbol", "missing field `symbol` or `contract_id`"),
            (&symbol, "tf", "missing field `tf`"),
            (&contract, "sessions", "missing field `sessions`"),
        ] {
            let mut without = request.clone();
            without.as_object_mut().unwrap().remove(field);
            assert_eq!(problem::<BarsRequest>(without), expected);
        }
    }

    #[test]
    fn a_chart_has_a_value_of_each_line_for_each_bar() {
        let line = || vec![None, some("5901.10")];
        let chart = |contract_id, vwap| ChartBars {
            symbol: text("SPX"),
            contract_id,
            tf: Word(TimeFrame::Min5),
            bars: vec![ChartBar {
                start: "2026-11-12T09:30:00-05:00".to_owned(),
                open: text("5900.00"),
                high: text("5903.50"),
                low: text("5899.75"),
                close: text("5902.00"),
            }],
            origins: vec![Word(BarOrigin::VendorHist)],
            heikin_ashi: vec![HeikinAshi {
                open: text("5900.50"),
                high: text("5903.50"),
                low: text("5899.75"),
                close: text("5901.3125"),
            }],
            ema_8: line(),
            ema_21: line(),
            ema_50: line(),
            ema_100: line(),
            sma_18: line(),
            hma_21: line(),
            vwap,
            moxy: vec![
                None,
                Some(MoxyPoint {
                    momentum: text("0.80"),
                    signal: text("0.50"),
                    histogram: text("0.30"),
                }),
            ],
            moxy_state: Some(MoxyState {
                momentum: Momentum::Bull,
                acceleration: Acceleration::Up,
                zero_line: ZeroLine::Above,
            }),
        };
        let expected = json!({
            "symbol": "SPX", "contract_id": null, "tf": "5m",
            "bars": [{"start": "2026-11-12T09:30:00-05:00", "open": "5900.00", "high": "5903.50",
                      "low": "5899.75", "close": "5902.00"}],
            "origins": ["vendor_hist"],
            "heikin_ashi": [{"open": "5900.50", "high": "5903.50", "low": "5899.75",
                             "close": "5901.3125"}],
            "ema_8": [null, "5901.10"], "ema_21": [null, "5901.10"], "ema_50": [null, "5901.10"],
            "ema_100": [null, "5901.10"], "sma_18": [null, "5901.10"], "hma_21": [null, "5901.10"],
            "vwap": null,
            "moxy": [null, {"momentum": "0.80", "signal": "0.50", "histogram": "0.30"}],
            "moxy_state": {"momentum": "BULL", "acceleration": "UP", "zero_line": "ABOVE"},
        });
        assert_eq!(to_value(chart(None, None)).unwrap(), expected);
        let option = to_value(chart(some(CALL), Some(line()))).unwrap();
        assert_eq!(option["contract_id"], CALL);
        assert_eq!(option["vwap"], json!([null, "5901.10"]));
    }

    #[test]
    fn the_readiness_names_every_contract_that_is_not_complete_or_was_quiet() {
        let written = to_value(HistoryReadiness {
            instruments: vec![InstrumentReadiness {
                symbol: text("SPX"),
                ready_pct: some("0.95"),
                gate_pct: text("1"),
                entries_open: false,
                complete: 76,
                fillable: 80,
                filling: vec![text(CALL)],
                gapped: vec![text(PUT)],
                listed_late: vec![],
                vendor_unavailable: vec![],
                unfilled: vec![],
                quiet: vec![QuietStretch {
                    contract_id: text(CALL),
                    from: "2026-11-12T11:00:00-05:00".to_owned(),
                    to: "2026-11-12T11:12:00-05:00".to_owned(),
                }],
                oldest_incomplete: some(PUT),
                source: Some(Word(Provider::Tastytrade)),
                last_topup: Some("2026-11-12T10:00:00-05:00".to_owned()),
                next_topup: None,
                vog_ready: 78,
                vog_min_bars: 200,
                moxy_ready: 79,
                moxy_min_bars: 60,
                full_history: 76,
                window_sessions: 10,
            }],
        });
        let expected = json!({"instruments": [{
            "symbol": "SPX", "ready_pct": "0.95", "gate_pct": "1.00", "entries_open": false,
            "complete": 76, "fillable": 80,
            "filling": [CALL], "gapped": [PUT], "listed_late": [], "vendor_unavailable": [],
            "unfilled": [],
            "quiet": [{"contract_id": CALL, "from": "2026-11-12T11:00:00-05:00",
                       "to": "2026-11-12T11:12:00-05:00"}],
            "oldest_incomplete": PUT, "source": "tastytrade",
            "last_topup": "2026-11-12T10:00:00-05:00", "next_topup": null,
            "vog_ready": 78, "vog_min_bars": 200, "moxy_ready": 79, "moxy_min_bars": 60,
            "full_history": 76, "window_sessions": 10,
        }]});
        assert_eq!(written.unwrap(), expected);
    }

    #[test]
    fn the_strikes_and_the_context_have_the_parts_that_19_names() {
        let strikes = to_value(Strikes {
            symbol: text("SPX"),
            currency: text("USD"),
            zone: text("America/New_York"),
            atm_strike: some("5900.00"),
            min_bars: 200,
            instruments: vec![text("SPX"), text("VIX")],
            strikes: vec![StrikeHistory {
                contract_id: text(PUT),
                side: OptionSide::Put,
                strike: text("5900.00"),
                state: Word(HistoryState::ListedLate),
                bars: 142,
            }],
        });
        let expected = json!({
            "symbol": "SPX", "currency": "USD", "zone": "America/New_York", "atm_strike": "5900.00",
            "min_bars": 200, "instruments": ["SPX", "VIX"],
            "strikes": [{"contract_id": PUT, "side": "PUT", "strike": "5900.00",
                         "state": "LISTED_LATE", "bars": 142}],
        });
        assert_eq!(strikes.unwrap(), expected);

        let context = to_value(MarketContext {
            symbol: text("SPX"),
            vix: Some(VixLevel {
                value: text("17.40"),
                regime: Word(VixBucket::From15To20),
            }),
            expected_move: Some(ExpectedMove {
                amount: text("38.20"),
                low: text("5863.05"),
                high: text("5939.45"),
            }),
            moxy_calls: None,
            moxy_puts: Some(MoxyState {
                momentum: Momentum::Bear,
                acceleration: Acceleration::Down,
                zero_line: ZeroLine::Below,
            }),
            strikes_ready: 76,
            strikes_total: 80,
        });
        let expected = json!({
            "symbol": "SPX", "vix": {"value": "17.40", "regime": "15_to_20"},
            "expected_move": {"amount": "38.20", "low": "5863.05", "high": "5939.45"},
            "moxy_calls": null,
            "moxy_puts": {"momentum": "BEAR", "acceleration": "DOWN", "zero_line": "BELOW"},
            "strikes_ready": 76, "strikes_total": 80,
        });
        assert_eq!(context.unwrap(), expected);
    }

    #[test]
    fn a_figure_that_is_not_known_has_its_reason_and_is_never_zero() {
        let why = || Known::<Text<Reading>>::Unknown("12 of 252 sessions".to_owned());
        assert_eq!(
            to_value(why()).unwrap(),
            json!({"unknown": "12 of 252 sessions"})
        );
        let known = Known::Value(RealisedVolatility {
            value: text("0.118"),
            sessions: 7,
        });
        let expected = json!({"value": {"value": "0.118", "sessions": 7}});
        assert_eq!(to_value(known).unwrap(), expected);
    }

    #[test]
    fn the_gamma_exposure_is_a_plain_amount_beside_its_currency() {
        // Dollars, which nothing divides by a million.
        assert!(METRICS.contains("`gamma × open interest × 100 × spot² × 0.01`, calls positive"));
        // How 19 writes money: the amounts are texts, and their object has the currency.
        assert!(SPEC.contains(r#""currency": "USD","#));
        let written = to_value(GammaExposure {
            currency: text("USD"),
            net_gex: text("-2000000"),
            regime: Known::Value(GammaRegime::Short),
            call_wall: some("5950"),
            put_wall: None,
            top_calls: vec![StrikeExposure {
                strike: text("5900"),
                gex: text("1250000.5"),
            }],
        });
        let expected = json!({
            "currency": "USD", "net_gex": "-2000000.00", "regime": {"value": "SHORT"},
            "call_wall": "5950.00", "put_wall": null,
            "top_calls": [{"strike": "5900.00", "gex": "1250000.50"}],
        });
        assert_eq!(written.unwrap(), expected);
    }

    #[test]
    fn a_point_of_the_moxy_aggregate_has_its_time_beside_its_values() {
        let point = AggregatePoint {
            start: "2026-11-12T10:00:00-05:00".to_owned(),
            values: MoxyPoint {
                momentum: text("0.80"),
                signal: text("0.50"),
                histogram: text("0.30"),
            },
        };
        let expected = json!({"start": "2026-11-12T10:00:00-05:00", "momentum": "0.80",
                              "signal": "0.50", "histogram": "0.30"});
        assert_eq!(to_value(point).unwrap(), expected);
    }

    #[test]
    fn the_player_is_driven_as_19_writes_it() {
        let (_, after) = SPEC.split_once("player.control` `").unwrap();
        let mut spans = after.split('`').step_by(2);
        let load = spans.next().unwrap();
        let load = load.replacen(r#""…""#, r#""2026-11-12""#, 1);
        let load = load.replacen(r#""…""#, r#""25000.5""#, 1);
        let [shipped, own] = [r#" | "OWN""#, r#""SHIPPED" | "#].map(|other| {
            let PlayerControl::Load(load) = from_str(&load.replace(other, "")).unwrap() else {
                panic!("not a LOAD");
            };
            assert_eq!(load.session, "2026-11-12");
            assert_eq!(load.start_capital.0.money().micros(), 25_000_500_000);
            assert_eq!(load.token, None);
            load.runs
        });
        assert_eq!((shipped, own), (PlayedWith::Shipped, PlayedWith::Own));

        let actions = spans.next().unwrap();
        let actions = actions
            .trim_start_matches("{ \"action\": ")
            .trim_end_matches(" }");
        let read = |action: &str| {
            let control = format!(r#"{{"action": {action}}}"#);
            from_str::<PlayerControl>(&control).unwrap()
        };
        let read: Vec<_> = actions.split(" | ").map(read).collect();
        assert!(matches!(
            read[..],
            [
                PlayerControl::Play(NoFields {}),
                PlayerControl::Pause(NoFields {}),
                PlayerControl::Step(NoFields {}),
                PlayerControl::Leave(PlayerLeave { token: None }),
            ]
        ));
    }

    #[test]
    fn a_session_is_loaded_with_a_capital_above_zero_and_no_other_word() {
        let load = |field: &str, value: Value| {
            let mut load = json!({"action": "LOAD", "session": "a", "start_capital": "0.000001",
                                  "runs": "SHIPPED", "token": "t"});
            load[field] = value;
            from_value::<PlayerControl>(load).map_err(|error| error.to_string())
        };
        let PlayerControl::Load(loaded) = load("runs", json!("OWN")).unwrap() else {
            panic!("not a LOAD");
        };
        assert_eq!(loaded.token.as_deref(), Some("t"));
        assert_eq!(loaded.start_capital.0.to_string(), "0.000001");
        // Thousands of times this still fits a column of micro-dollars (10).
        let most: StartCapital = "1000000000".parse().unwrap();
        assert!(i64::try_from(most.money().micros() * 9_000).is_ok());
        for (field, value, expected) in [
            (
                "start_capital",
                json!("0"),
                "the starting capital is not above zero",
            ),
            (
                "start_capital",
                json!("-5"),
                "the starting capital is not above zero",
            ),
            (
                "start_capital",
                json!("1000000000.000001"),
                "the starting capital is above 1000000000.00 USD",
            ),
            (
                "start_capital",
                json!("9".repeat(29)),
                "the starting capital is above 1000000000.00 USD",
            ),
            (
                "start_capital",
                json!("9".repeat(40)),
                &NumError::OutOfRange.to_string(),
            ),
            (
                "start_capital",
                json!("5.0000001"),
                &NumError::TooManyDecimals.to_string(),
            ),
            ("start_capital", json!(25000), "invalid type"),
            ("runs", json!("BOTH"), "unknown variant `BOTH`"),
            ("speed", json!(2), "unknown field `speed`"),
        ] {
            let problem = load(field, value).unwrap_err();
            assert!(problem.starts_with(expected), "{problem}");
        }
        let without = json!({"action": "LOAD", "session": "a", "runs": "OWN"});
        assert_eq!(
            problem::<PlayerControl>(without),
            "missing field `start_capital`"
        );
        for action in ["PLAY", "PAUSE", "STEP", "LEAVE"] {
            let problem = problem::<PlayerControl>(json!({"action": action, "speed": 2}));
            assert!(problem.starts_with("unknown field `speed`"), "{problem}");
        }
        let resume = problem::<PlayerControl>(json!({"action": "RESUME"}));
        assert!(resume.starts_with("unknown variant `RESUME`"), "{resume}");
    }

    #[test]
    fn the_player_says_what_it_plays_or_that_nothing_is_loaded() {
        let nothing = |not_loaded| {
            let loaded = None;
            to_value(PlayerState { loaded, not_loaded }).unwrap()
        };
        assert_eq!(nothing(None), json!({"loaded": null}));
        let refusal = Refusal::invalid_shape("runs", "why");
        assert_eq!(
            nothing(Some(refusal.clone())),
            json!({"loaded": null, "not_loaded": refusal})
        );
        let session = || PlayerSession {
            session: "sample".to_owned(),
            kind: SessionKind::Synthetic,
            date: text("20261112"),
        };
        let written = to_value(PlayerState {
            loaded: Some(LoadedSession {
                session: session(),
                start_capital: text("25000"),
                runs: PlayedWith::Shipped,
                position: "2026-11-12T10:31:00-05:00".to_owned(),
                playing: true,
                over: false,
                broker_unwatched: false,
            }),
            not_loaded: None,
        });
        let expected = json!({"loaded": {
            "session": "sample", "kind": "SYNTHETIC", "date": "20261112",
            "start_capital": "25000.00", "runs": "SHIPPED",
            "position": "2026-11-12T10:31:00-05:00", "playing": true, "over": false,
            "broker_unwatched": false,
        }});
        assert_eq!(written.unwrap(), expected);
        let list = PlayerSessions {
            sessions: vec![session()],
        };
        let expected = json!({"sessions": [
            {"session": "sample", "kind": "SYNTHETIC", "date": "20261112"},
        ]});
        assert_eq!(to_value(list).unwrap(), expected);
    }
}
