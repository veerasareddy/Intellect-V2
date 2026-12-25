//! What the signal side hands on: the result of a condition, the signal, the proposal and the
//! Decision record (12 §2, §5, §10; 30 §1).
//!
//! A Decision is a record of the journal, so everything in it has a stored form that stays. What
//! was not reached or not known is not there, and is never a zero or a PASS.

use crate::config::SettingValue;
use crate::contract::{ContractId, Right};
use crate::definition::{DefinitionVersion, ScannerId, StrategyId};
use crate::enums::{Book, Shield, VogOutcome, WealthPlan, closed_enum};
use crate::id::{ConfigVersion, DecisionId};
use crate::market_types::{Greeks, HistoryState, OptionFigures, Quote, Timed, Unqualified};
use crate::num::{Pct, Px, Reading};
use crate::reason::{Evidence, Reason, ReasonCode};
use crate::rule::{LookAt, TimeFrame};
use crate::scope::{AccountRef, UnderlyingId};
use crate::time::{MonoNs, TsNs};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::num::NonZeroU32;

closed_enum! {
    /// Why a condition could not be judged (12 §10; 19 §4, Preview).
    SkipReason {
        /// Fewer completed bars than its warm-up, or an option history that is not COMPLETE.
        InsufficientBars = "INSUFFICIENT_BARS",
        /// The newest completed bar is an older one, or the feed is stale or down.
        Stale = "STALE",
        NoBars = "NO_BARS",
        /// The indicator has no value on the bar.
        NoValue = "NO_VALUE",
        NoVolume = "NO_VOLUME",
        FrameNotBuilt = "FRAME_NOT_BUILT",
        NotBuilt = "NOT_BUILT",
        /// The engine does not know the type of the condition.
        RuleUnsupported = "RULE_UNSUPPORTED",
    }
}

closed_enum! {
    /// How a group joins its members (12 §10).
    GroupKind { All = "ALL", Any = "ANY", Not = "NOT" }
}

/// What a condition, a group, a tree or a gate gave (12 §10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Verdict {
    Pass,
    Fail,
    /// It could not be judged. That is never a PASS, at no level.
    Skip(SkipReason),
}

/// The result at one place of a condition tree.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeResult {
    /// The position in each group from the outermost on. Empty: the tree itself.
    pub path: Vec<u16>,
    pub node: Node,
    /// `None` is NOT_EVALUATED: its group was decided before it.
    pub verdict: Option<Verdict>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Node {
    Group(GroupKind),
    Condition {
        look_at: LookAt,
        time_frame: TimeFrame,
        /// The `type` of the condition catalogue.
        rule_type: String,
        /// What it compared. A value that it could not read is not here: the verdict says why.
        values: Evidence,
    },
}

/// A scanner at the version that was evaluated.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScannerRef {
    pub id: ScannerId,
    pub version: DefinitionVersion,
}

/// A strategy at the version that was evaluated.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrategyRef {
    pub id: StrategyId,
    pub version: DefinitionVersion,
}

/// What a signal is about.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SignalOn {
    /// The strike that a scanner of option strikes chose.
    Contract(ContractId),
    /// No contract is named: the strategy that hears the signal selects the strike.
    Instrument {
        underlying: UnderlyingId,
        right: Right,
    },
}

/// Why the data gate or the strike filter left out a strike (12 §2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StrikeFault {
    /// Any state but COMPLETE.
    History(HistoryState),
    Quote(Unqualified),
    /// Its delta is too old to be compared with the delta range (`GREEKS_STALE`).
    GreeksStale,
    /// The newest completed bar of its own chart is not the bar at whose close it was to be judged.
    OtherBar,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedStrike {
    pub contract: ContractId,
    pub fault: StrikeFault,
}

/// What a scanner emits, once for a bar and a contract (12 §2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signal {
    pub scanner: ScannerRef,
    pub on: SignalOn,
    /// The price of the strike, or the value of the instrument when it has one.
    pub price: Option<Px>,
    /// The bar whose close it was judged at: its chart, and when it opened.
    pub time_frame: TimeFrame,
    pub bar_ts: TsNs,
    /// The time that the session and the trade windows are compared with (12 §4, §5).
    pub bar_close: TsNs,
    /// The completed bars that this chart had.
    pub bar_count: u32,
    pub conditions: Vec<NodeResult>,
    /// The strikes that were left out of the same evaluation.
    pub skipped: Vec<SkippedStrike>,
}

closed_enum! {
    /// The quote that an entry limit is priced from (12 §4).
    EntryBasis { Bid = "BID", Mid = "MID", Ask = "ASK" }
}

closed_enum! {
    /// Which place gave the profit target. The first one with a value wins, in this order (12 §4).
    TargetSource {
        Ticket = "TICKET",
        LaneVixBucket = "LANE_VIX_BUCKET",
        LaneInstrument = "LANE_INSTRUMENT",
        Lane = "LANE",
        Instrument = "INSTRUMENT",
        Manual = "MANUAL",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryTerms {
    pub basis: EntryBasis,
    /// On the price grid of the contract.
    pub limit: Px,
    /// What has not filled by then is cancelled.
    pub timeout_s: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderPrice {
    Limit(Px),
    Market,
}

/// The profit target. It is resolved once: no later change of a setting reaches the trade
/// (REQ-A-020, REQ-CFG-005).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub pct: Pct,
    pub source: TargetSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExitTerms {
    pub shield: Shield,
    pub target: Target,
}

/// What the market looked like when an entry was decided. It is never worked out again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryMarket {
    pub at: TsNs,
    /// The last price of the underlying.
    pub underlying: Option<Px>,
    /// The listed strike nearest to it.
    pub atm_strike: Option<Px>,
    /// The quote and the Greeks of the contract.
    pub quote: Quote,
    pub greeks: Option<Timed<Greeks>>,
    /// Only while the feed of the VIX is LIVE (10 §3).
    pub vix: Option<Px>,
    pub figures: OptionFigures,
}

/// What a strategy proposes (30 §1). It makes no claim about a quantity or a risk, and only the
/// RiskAuthority turns it into an approved intent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TradeProposal {
    pub decision_id: DecisionId,
    pub strategy: StrategyRef,
    pub scanner: ScannerRef,
    pub config: ConfigVersion,
    /// A strategy buys calls or puts, so the right of the contract is the direction.
    pub contract: ContractId,
    /// The version of the option series that the proposal was made with (REQ-A-030).
    pub series_version: NonZeroU32,
    pub entry: EntryTerms,
    pub exit: ExitTerms,
    pub market: EntryMarket,
}

/// What the owner's ticket proposes (30 §1, §6). It has no side: a ticket that sells is an exit,
/// and an exit asks nobody for approval (REQ-SAF-004).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ticket {
    /// The account that the ticket names. Whether the order goes there or to the simulator, the
    /// approval says.
    pub account: AccountRef,
    pub contract: ContractId,
    /// The version of the option series that the ticket was made with (REQ-A-030).
    pub series_version: NonZeroU32,
    /// The owner's quantity. The rails check it, and nothing changes it.
    pub qty: NonZeroU32,
    pub price: OrderPrice,
    /// `None`: the owner turned the target off.
    pub target: Option<Target>,
    /// `None`: the trade counts toward no plan.
    pub wealth_plan: Option<WealthPlan>,
    pub market: EntryMarket,
}

closed_enum! {
    /// The gates of a Decision in the order in which they are judged (12 §5, 30 §2).
    Gate {
        SessionWindow = "session_window",
        SignalCooling = "signal_cooling",
        StrategyRules = "strategy_rules",
        StrikeSelection = "strike_selection",
        Vog = "vog",
        /// The versions of the strategy and the scanner are ACTIVE in the plan in force.
        PlanVersion = "plan_version",
        LiveApproval = "live_approval",
        Sizing = "sizing",
        Bounds = "bounds",
        RiskRails = "risk_rails",
        /// The stage of the wealth plan as the upper bound of the size (30 §3a).
        PlanStep = "plan_step",
        Reservation = "reservation",
        Mode = "mode",
        QuoteQualified = "quote_qualified",
        PriceBand = "price_band",
        VenueReady = "venue_ready",
        /// The intent has not expired and its reservation is held.
        IntentValid = "intent_valid",
        /// The open liquidation window would not sell the position at once (13 §5d).
        LiquidationWindow = "liquidation_window",
    }
}

closed_enum! {
    /// The component that judges a gate.
    Judge {
        SignalEngine = "SIGNAL_ENGINE",
        TradingCore = "TRADING_CORE",
        RiskAuthority = "RISK_AUTHORITY",
        AccountAuthority = "ACCOUNT_AUTHORITY",
    }
}

impl Gate {
    pub const fn judge(self) -> Judge {
        match self {
            Self::SessionWindow
            | Self::SignalCooling
            | Self::StrategyRules
            | Self::StrikeSelection
            | Self::Vog => Judge::SignalEngine,
            Self::PlanVersion | Self::LiveApproval => Judge::TradingCore,
            Self::Sizing | Self::Bounds | Self::RiskRails | Self::PlanStep | Self::Reservation => {
                Judge::RiskAuthority
            }
            Self::Mode
            | Self::QuoteQualified
            | Self::PriceBand
            | Self::VenueReady
            | Self::IntentValid
            | Self::LiquidationWindow => Judge::AccountAuthority,
        }
    }
}

/// What one gate gave. Only the last gate of a Decision can be anything but PASS, and its reason
/// is that of the Decision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateRecord {
    pub gate: Gate,
    pub verdict: Verdict,
    /// What it compared, whatever it gave.
    pub values: Evidence,
    /// The condition tree of "Only if" and of Confirm. Empty for every other gate.
    pub conditions: Vec<NodeResult>,
}

/// One value that mattered to an entry, as it was in force (REQ-CFG-009).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolved {
    pub value: SettingValue,
    /// Where it came from: the id of a field, or words such as "account equity".
    pub source: String,
}

/// A configured value that the engine changed to a legal one (REQ-CFG-010).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Adjustment {
    pub field: String,
    pub configured: SettingValue,
    pub applied: SettingValue,
    pub reason_code: ReasonCode,
}

/// What the configuration said when an entry was decided (REQ-CFG-009). What the gates compared
/// with it is in their records beside it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigReceipt {
    pub config: ConfigVersion,
    /// By the id of the field. A value that several places can give, such as `target_pct` or
    /// `risk_capital`, stands under its own name.
    pub resolved: BTreeMap<String, Resolved>,
    /// The fields whose value in this version was still waiting.
    pub waiting: Vec<String>,
    pub adjustments: Vec<Adjustment>,
}

closed_enum! {
    /// The stages of the way from a quote to the protection of a fill (03 §3).
    Stage {
        FeedRx = "feed_rx",
        BookPublished = "book_published",
        Indicators = "indicators",
        Rules = "rules",
        Vog = "vog",
        Proposed = "proposed",
        Sized = "sized",
        Approved = "approved",
        OrderBuilt = "order_built",
        JournalCommitted = "journal_committed",
        SocketWritten = "socket_written",
        VenueAck = "venue_ack",
        FirstFill = "first_fill",
        ProtectWritten = "protect_written",
        ProtectAck = "protect_ack",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub stage: Stage,
    /// When it was done.
    pub at: MonoNs,
    /// How long the work stood in the queue in front of the stage. `None`: there is no queue.
    pub queued_ns: Option<u64>,
}

/// The stages that a Decision or an order has passed, in their order (REQ-PERF-005).
pub type PipelineTrace = Vec<Stamp>;

/// What a Decision judges.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Judged {
    /// What one strategy heard from one scanner. Each ACTIVE strategy on it has a Decision of its
    /// own (12 §9.3).
    Signal {
        strategy: StrategyRef,
        signal: Box<Signal>,
        /// The strike that the strategy chose. `None`: the selection was not reached or found none.
        contract: Option<ContractId>,
        /// `None`: the signal pipeline ended it.
        proposal: Option<Box<TradeProposal>>,
    },
    /// The owner's order (30 §6).
    Manual(Box<Ticket>),
}

/// How a Decision ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Outcome {
    Approved,
    /// The rules worked and nothing is traded, for example below one contract.
    NoTrade(Reason),
    Suppressed(Reason),
}

/// How the chosen strike stood at the signal, on its own chart of 2 minutes (10 §2, ADR-0050). It
/// judges nothing. `None`: the snapshot did not hold the value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrikeState {
    pub ema_8: Option<Reading>,
    pub ema_21: Option<Reading>,
    pub ema_50: Option<Reading>,
    pub sma_18: Option<Reading>,
    /// The states of Moxy (11 §5). MOM: bull.
    pub moxy_bullish: Option<bool>,
    /// ACCEL: up.
    pub moxy_up: Option<bool>,
    /// ZERO: above.
    pub moxy_above_zero: Option<bool>,
    /// The last Heikin-Ashi bars.
    pub candles: Option<Candles>,
    /// All completed bars that its chart had.
    pub bars: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candles {
    /// Those that closed above their open.
    pub green: u32,
    pub of: u32,
}

/// The payload of the journal record `DecisionRecorded`: one for each signal and each manual order
/// (12 §5, REQ-SIG-006).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    pub decision_id: DecisionId,
    /// The evaluation plan in force. Nothing compares it (10 §3).
    pub plan_epoch: Option<u64>,
    pub book: Book,
    pub judged: Judged,
    /// In the order in which they were judged, up to the one that ended it.
    pub gates: Vec<GateRecord>,
    /// `None`: the gate was off or not reached.
    pub vog: Option<VogOutcome>,
    /// `None`: no trade follows.
    pub receipt: Option<ConfigReceipt>,
    pub outcome: Outcome,
    pub trace: PipelineTrace,
    /// `None`: no strike was chosen.
    pub strike: Option<StrikeState>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market_types::{FeedEpoch, QuoteSide};
    use crate::num::{CurrencyCode, Money, Qty};
    use crate::reason::EvidenceValue;
    use crate::scope::InstrumentId;
    use crate::stored::is_its_sample;

    /// 12 §5 and 30 §2 name the gates and their judges in this order (REQ-SIG-006).
    #[test]
    fn the_gates_stand_in_their_order_with_the_component_that_judges_them() {
        let judged = [
            (
                Judge::SignalEngine,
                "session_window signal_cooling strategy_rules strike_selection vog",
            ),
            (Judge::TradingCore, "plan_version live_approval"),
            (
                Judge::RiskAuthority,
                "sizing bounds risk_rails plan_step reservation",
            ),
            (
                Judge::AccountAuthority,
                "mode quote_qualified price_band venue_ready intent_valid liquidation_window",
            ),
        ];
        let mut position = 0;
        for (judge, names) in judged {
            for name in names.split(' ') {
                let gate: Gate = name.parse().unwrap();
                assert_eq!((gate as u8, gate.judge()), (position, judge), "{name}");
                position += 1;
            }
        }
        assert!(postcard::from_bytes::<Gate>(&[position]).is_err());
    }

    fn id() -> DecisionId {
        let bytes = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc5_u128.to_be_bytes();
        DecisionId::from_bytes(bytes).unwrap()
    }

    fn contract() -> ContractId {
        "SPXW:SPX:20261112:5900:C".parse().unwrap()
    }

    fn strategy() -> StrategyRef {
        StrategyRef {
            id: "spx_oss_2m".parse().unwrap(),
            version: DefinitionVersion::new(3).unwrap(),
        }
    }

    fn scanner() -> ScannerRef {
        ScannerRef {
            id: "spx_oss_call_2m".parse().unwrap(),
            version: DefinitionVersion::FIRST,
        }
    }

    /// Everything that can be there, and no two values alike: exchanged fields change the bytes.
    fn market() -> EntryMarket {
        fn timed<T>(value: T, source_ts: Option<TsNs>) -> Option<Timed<T>> {
            Some(Timed {
                value,
                source_ts,
                recv_ts: TsNs(105),
                epoch: FeedEpoch(2),
                seq: Some(9),
            })
        }
        let price = Px::from_micros;
        let reading = |value| Some(Reading::from_millionths(value));
        let bid = QuoteSide {
            price: price(4_000_000),
            size: Some(Qty::new(12)),
        };
        let ask = QuoteSide {
            price: price(4_100_000),
            size: None,
        };
        let greeks = Greeks {
            delta: reading(300_000),
            gamma: reading(4_000),
            theta: reading(-1_500_000),
            vega: reading(210_000),
            iv: reading(145_000),
        };
        EntryMarket {
            at: TsNs(110),
            underlying: Some(price(5_890_250_000)),
            atm_strike: Some(price(5_890_000_000)),
            quote: Quote {
                bid: timed(bid, Some(TsNs(101))),
                ask: timed(ask, None),
            },
            greeks: timed(greeks, Some(TsNs(99))),
            vix: Some(price(15_600_000)),
            figures: OptionFigures {
                atm_iv: reading(150_000),
                iv_rank: reading(38_000_000),
                expected_move: reading(24_515_860),
                put_call: reading(910_000),
                net_gex: reading(-2_000_000),
                max_pain: Some(price(5_900_000_000)),
            },
        }
    }

    fn conditions() -> Vec<NodeResult> {
        let result = |path: &[u16], node, verdict| NodeResult {
            path: path.to_vec(),
            node,
            verdict,
        };
        let condition = |look_at, rule_type: &str, values| Node::Condition {
            look_at,
            time_frame: TimeFrame::Min2,
            rule_type: rule_type.to_owned(),
            values,
        };
        let ema = EvidenceValue::Reading(Reading::from_millionths(15_250_000));
        let values = Evidence::from([("ema".to_owned(), ema)]);
        let vix = condition(
            LookAt::Instrument(InstrumentId::Vix),
            "price_vs_ema",
            values,
        );
        let strike = condition(LookAt::OptionStrike, "rvol", Evidence::new());
        let no_volume = Verdict::Skip(SkipReason::NoVolume);
        vec![
            result(&[], Node::Group(GroupKind::Any), Some(Verdict::Pass)),
            result(&[0], strike, Some(no_volume)),
            result(&[1], vix, Some(Verdict::Pass)),
            result(&[2, 0], Node::Group(GroupKind::Not), None),
        ]
    }

    fn gate(gate: Gate, verdict: Verdict, conditions: Vec<NodeResult>) -> GateRecord {
        GateRecord {
            gate,
            verdict,
            values: [("bars".to_owned(), EvidenceValue::Integer(200))].into(),
            conditions,
        }
    }

    fn config() -> ConfigVersion {
        ConfigVersion::of(43, b"{}")
    }

    fn target(source: TargetSource) -> Target {
        let pct = Pct::from_micros(250_000);
        Target { pct, source }
    }

    /// An approved entry of a strategy, with something at every place that can hold it.
    fn approved() -> Decision {
        let strike = |strike: &str, fault| SkippedStrike {
            contract: format!("SPXW:SPX:20261112:{strike}:C").parse().unwrap(),
            fault,
        };
        let signal = Signal {
            scanner: scanner(),
            on: SignalOn::Contract(contract()),
            price: Some(Px::from_micros(4_050_000)),
            time_frame: TimeFrame::Min2,
            bar_ts: TsNs(1_000),
            bar_close: TsNs(121_000),
            bar_count: 1_950,
            conditions: conditions(),
            skipped: vec![
                strike("5905", StrikeFault::History(HistoryState::Gapped)),
                strike("5910", StrikeFault::Quote(Unqualified::AskStale)),
                strike("5915", StrikeFault::GreeksStale),
            ],
        };
        let proposal = TradeProposal {
            decision_id: id(),
            strategy: strategy(),
            scanner: scanner(),
            config: config(),
            contract: contract(),
            series_version: NonZeroU32::MIN,
            entry: EntryTerms {
                basis: EntryBasis::Bid,
                limit: Px::from_micros(4_000_000),
                timeout_s: 300,
            },
            exit: ExitTerms {
                shield: Shield::Day,
                target: target(TargetSource::LaneVixBucket),
            },
            market: market(),
        };
        let resolved = [
            (
                "risk_capital",
                SettingValue::Money(Money::from_micros(5_000_000_000, CurrencyCode::Usd)),
                "account equity",
            ),
            (
                "target_pct",
                SettingValue::Pct(Pct::from_micros(250_000)),
                "lane.spx_oss_2m.target_pct",
            ),
        ];
        let resolved = resolved.map(|(name, value, source)| {
            let source = source.to_owned();
            (name.to_owned(), Resolved { value, source })
        });
        let adjustment = Adjustment {
            field: "entry_limit".to_owned(),
            configured: SettingValue::Px(Px::from_micros(4_020_000)),
            applied: SettingValue::Px(Px::from_micros(4_000_000)),
            reason_code: ReasonCode::OutOfScope,
        };
        let stamp = |stage, at, queued_ns| Stamp {
            stage,
            at: MonoNs(at),
            queued_ns,
        };
        Decision {
            decision_id: id(),
            plan_epoch: Some(7),
            book: Book::Paper,
            judged: Judged::Signal {
                strategy: strategy(),
                signal: Box::new(signal),
                contract: Some(contract()),
                proposal: Some(Box::new(proposal)),
            },
            gates: vec![
                gate(Gate::SessionWindow, Verdict::Pass, vec![]),
                gate(Gate::Vog, Verdict::Pass, conditions()),
            ],
            vog: Some(VogOutcome::Bypassed),
            receipt: Some(ConfigReceipt {
                config: config(),
                resolved: resolved.into(),
                waiting: vec!["instrument.SPX.strike_window".to_owned()],
                adjustments: vec![adjustment],
            }),
            outcome: Outcome::Approved,
            trace: vec![
                stamp(Stage::FeedRx, 1, None),
                stamp(Stage::Rules, 40, Some(3)),
            ],
            strike: Some(StrikeState {
                ema_8: Some(Reading::from_millionths(1)),
                ema_21: Some(Reading::from_millionths(2)),
                ema_50: Some(Reading::from_millionths(3)),
                sma_18: Some(Reading::from_millionths(4)),
                moxy_bullish: Some(true),
                moxy_up: Some(false),
                moxy_above_zero: None,
                candles: Some(Candles { green: 5, of: 6 }),
                bars: Some(7),
            }),
        }
    }

    /// A signal without a contract. The strategy chose the strike, and Confirm refused it.
    fn no_go() -> Decision {
        let signal = Signal {
            scanner: scanner(),
            on: SignalOn::Instrument {
                underlying: UnderlyingId::Qqq,
                right: Right::Put,
            },
            price: None,
            time_frame: TimeFrame::Min5,
            bar_ts: TsNs(1_000),
            bar_close: TsNs(301_000),
            bar_count: 780,
            conditions: vec![],
            skipped: vec![],
        };
        Decision {
            decision_id: id(),
            plan_epoch: Some(7),
            book: Book::Live,
            judged: Judged::Signal {
                strategy: strategy(),
                signal: Box::new(signal),
                contract: Some("QQQ:QQQ:20261112:610:P".parse().unwrap()),
                proposal: None,
            },
            gates: vec![gate(Gate::Vog, Verdict::Fail, vec![])],
            vog: Some(VogOutcome::NoGo),
            receipt: None,
            outcome: Outcome::Suppressed(Reason::new(ReasonCode::UnknownId, [])),
            trace: vec![],
            strike: Some(StrikeState {
                moxy_above_zero: Some(true),
                ..StrikeState::default()
            }),
        }
    }

    /// A manual order that a gate refused, with nothing known of the market.
    fn refused() -> Decision {
        let evidence = [("kind", EvidenceValue::Text("book".to_owned()))];
        let market = EntryMarket {
            at: TsNs(110),
            underlying: None,
            atm_strike: None,
            quote: Quote::default(),
            greeks: None,
            vix: None,
            figures: OptionFigures::default(),
        };
        let ticket = Ticket {
            account: "ibkr:paper:DU1234567".parse().unwrap(),
            contract: contract(),
            series_version: NonZeroU32::new(2).unwrap(),
            qty: NonZeroU32::new(10).unwrap(),
            price: OrderPrice::Limit(Px::from_micros(4_000_000)),
            target: Some(target(TargetSource::Ticket)),
            wealth_plan: Some(WealthPlan::Wm235k),
            market,
        };
        Decision {
            decision_id: id(),
            plan_epoch: None,
            book: Book::Dry,
            judged: Judged::Manual(Box::new(ticket)),
            gates: vec![gate(Gate::RiskRails, Verdict::Fail, vec![])],
            vog: None,
            receipt: None,
            outcome: Outcome::Suppressed(Reason::new(ReasonCode::UnknownId, evidence)),
            trace: vec![],
            strike: None,
        }
    }

    #[test]
    fn a_refused_ticket_is_stored_in_the_bytes_of_its_first_version() {
        is_its_sample(&refused(), REFUSED);
    }

    #[test]
    fn a_strike_that_confirm_refused_is_stored_in_the_bytes_of_its_first_version() {
        is_its_sample(&no_go(), NO_GO);
    }

    #[test]
    fn an_approved_decision_is_stored_in_the_bytes_of_its_first_version() {
        is_its_sample(&approved(), APPROVED);
    }

    // The records as the first version wrote them. Every later version reads these bytes.
    const REFUSED: &str = "\
        019b76daa87b7f5a875ca9ea93f1edc50002011469626b723a70617065723a44553132333435363718535058\
        573a5350583a32303236313131323a353930303a43020a0080a4e80301a0c21e000102dc0100000000000000\
        0000000000010901010462617273019003000000020a554e4b4e4f574e5f494401046b696e640004626f6f6b00\
        00";
    const NO_GO: &str = "\
        019b76daa87b7f5a875ca9ea93f1edc5010700000a7370785f6f73735f326d030f7370785f6f73735f63616c\
        6c5f326d010102010002d00f90df248c06000001165151513a5151513a32303236313131323a3631303a5000\
        01040101046261727301900300010100020a554e4b4e4f574e5f49440000010000000000000101\
        0000";
    const APPROVED: &str = "\
        019b76daa87b7f5a875ca9ea93f1edc5010701000a7370785f6f73735f326d030f7370785f6f73735f63616c\
        6c5f326d010018535058573a5350583a32303236313131323a353930303a4301a0b1ee0301d00fd0e20e9e0f\
        0400000101000100010d4f5054494f4e5f535452494b45010472766f6c0001020401010103564958010c7072\
        6963655f76735f656d610103656d6105a0c9c50e01000202000002000318535058573a5350583a3230323631\
        3131323a353930353a43000318535058573a5350583a32303236313131323a353931303a4301051853505857\
        3a5350583a32303236313131323a353931353a43020118535058573a5350583a32303236313131323a353930\
        303a4301019b76daa87b7f5a875ca9ea93f1edc50a7370785f6f73735f326d030f7370785f6f73735f63616c\
        6c5f326d012b44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a18535058573a\
        5350583a32303236313131323a353930303a43010080a4e803ac0201a0c21e01dc0101a0d4b0f12b01809292\
        f12b0180a4e803011801ca01d20102010901c0bef4030000d2010201090101c0cf2401c03e01bf8db70101a0\
        d11901d0d91101c601d2010201090180a6f00e01e0a7120180d69e2401a8d4b01701e08a6f01ff91f4010180\
        ecd6fa2b0200000104626172730190030004000104626172730190030400000101000100010d4f5054494f4e\
        5f535452494b45010472766f6c0001020401010103564958010c70726963655f76735f656d610103656d6105\
        a0c9c50e01000202000002000103012b44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f6\
        1caaff8a020c7269736b5f6361706974616c0480c8afa025000e6163636f756e74206571756974790a746172\
        6765745f70637402a0c21e1a6c616e652e7370785f6f73735f326d2e7461726765745f706374011c696e7374\
        72756d656e742e5350582e737472696b655f77696e646f77010b656e7472795f6c696d697403c0dcea030380\
        a4e8030c4f55545f4f465f53434f504500020002000350010301010201040106010801010100000105060107";

    #[test]
    fn a_verdict_and_an_outcome_are_their_registered_texts_in_json() {
        fn json<T: Serialize>(value: &T) -> String {
            serde_json::to_string(value).unwrap()
        }
        assert_eq!(json(&Verdict::Pass), r#""PASS""#);
        assert_eq!(json(&Verdict::Fail), r#""FAIL""#);
        let stale = Verdict::Skip(SkipReason::Stale);
        assert_eq!(json(&stale), r#"{"SKIP":"STALE"}"#);
        let reason = || Reason::new(ReasonCode::UnknownId, []);
        assert_eq!(json(&Outcome::Approved), r#""APPROVED""#);
        assert!(json(&Outcome::NoTrade(reason())).starts_with(r#"{"NO_TRADE":{"#));
        assert!(json(&Outcome::Suppressed(reason())).starts_with(r#"{"SUPPRESSED":{"#));
    }

    /// The samples do not hold every case, so the position of each is written here. It is
    /// permanent: a new case goes at the end.
    #[test]
    fn a_case_with_content_keeps_its_position() {
        fn starts<T: Serialize>(value: &T, position: u8) {
            assert_eq!(postcard::to_allocvec(value).unwrap()[0], position);
        }
        starts(&Verdict::Pass, 0);
        starts(&Verdict::Fail, 1);
        starts(&Verdict::Skip(SkipReason::InsufficientBars), 2);
        starts(&SignalOn::Contract(contract()), 0);
        let underlying = UnderlyingId::Spx;
        let right = Right::Put;
        starts(&SignalOn::Instrument { underlying, right }, 1);
        starts(&StrikeFault::History(HistoryState::Unfilled), 0);
        starts(&StrikeFault::Quote(Unqualified::Warming), 1);
        starts(&StrikeFault::GreeksStale, 2);
        starts(&StrikeFault::OtherBar, 3);
        starts(&OrderPrice::Limit(Px::from_micros(1)), 0);
        starts(&OrderPrice::Market, 1);
        let reason = || Reason::new(ReasonCode::UnknownId, []);
        starts(&Outcome::Approved, 0);
        starts(&Outcome::NoTrade(reason()), 1);
        starts(&Outcome::Suppressed(reason()), 2);
    }
}
