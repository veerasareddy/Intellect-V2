//! What the signal side hands on: the result of a condition, the signal, the proposal and the
//! Decision record (12 §2, §5, §10; 30 §1).
//!
//! A Decision is a record of the journal, so everything in it has a stored form that stays. What
//! was not reached or not known is not there, and is never a zero or a PASS.

use crate::config::SettingValue;
use crate::contract::{ContractId, Right};
use crate::definition::{DefinitionVersion, ScannerId, StrategyId};
use crate::enums::{Book, Shield, VogOutcome, closed_enum};
use crate::id::{ConfigVersion, DecisionId};
use crate::market_types::{Greeks, HistoryState, Quote, Timed, Unqualified};
use crate::num::{Pct, Px};
use crate::reason::{Evidence, Reason, ReasonCode};
use crate::rule::{LookAt, TimeFrame};
use crate::scope::UnderlyingId;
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
pub struct ExitTerms {
    pub shield: Shield,
    /// Resolved once. A later change of a setting never reaches the trade (REQ-A-020).
    pub target_pct: Pct,
    pub target_source: TargetSource,
}

/// What the market looked like when an entry was decided. It is never worked out again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryMarket {
    pub at: TsNs,
    /// The last price of the underlying.
    pub underlying: Option<Px>,
    /// The quote and the Greeks of the contract.
    pub quote: Quote,
    pub greeks: Option<Timed<Greeks>>,
    /// Only while the feed of the VIX is LIVE (10 §3).
    pub vix: Option<Px>,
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
    pub reason: ReasonCode,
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
        signal: Signal,
        /// `None`: the signal pipeline ended it.
        proposal: Option<Box<TradeProposal>>,
    },
    /// The owner's order from the ticket (30 §6).
    Manual {
        contract: ContractId,
        market: EntryMarket,
    },
}

/// How a Decision ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Approved,
    /// The rules worked and nothing is traded, for example below one contract.
    NoTrade(Reason),
    Suppressed(Reason),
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market_types::{FeedEpoch, QuoteSide};
    use crate::num::{CurrencyCode, Money, Qty, Reading};
    use crate::reason::EvidenceValue;
    use crate::scope::InstrumentId;

    /// 12 §5 and 30 §2 name the gates and their judges in this order.
    #[test]
    fn t_a_009_the_gates_stand_in_their_order_with_the_component_that_judges_them() {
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

    fn market() -> EntryMarket {
        let timed = |seq| Timed {
            value: (),
            source_ts: Some(TsNs(100)),
            recv_ts: TsNs(101),
            epoch: FeedEpoch(2),
            seq,
        };
        let side = |price, size| {
            let Timed {
                source_ts,
                recv_ts,
                epoch,
                seq,
                ..
            } = timed(Some(9));
            Some(Timed {
                value: QuoteSide {
                    price: Px::from_micros(price),
                    size,
                },
                source_ts,
                recv_ts,
                epoch,
                seq,
            })
        };
        let greeks = Greeks {
            delta: Some(Reading::from_millionths(300_000)),
            gamma: None,
            theta: Some(Reading::from_millionths(-1_500_000)),
            vega: None,
            iv: Some(Reading::from_millionths(145_000)),
        };
        EntryMarket {
            at: TsNs(110),
            underlying: Some(Px::from_micros(5_890_250_000)),
            quote: Quote {
                bid: side(4_000_000, Some(Qty::new(12))),
                ask: side(4_100_000, None),
            },
            greeks: Some(Timed {
                value: greeks,
                source_ts: None,
                recv_ts: TsNs(105),
                epoch: FeedEpoch(2),
                seq: None,
            }),
            vix: Some(Px::from_micros(15_600_000)),
        }
    }

    fn conditions() -> Vec<NodeResult> {
        let values = |values: &[(&str, i64)]| -> Evidence {
            let reading = |value| EvidenceValue::Reading(Reading::from_millionths(value));
            let named = values
                .iter()
                .map(|(name, value)| ((*name).to_owned(), reading(*value)));
            named.collect()
        };
        let condition = |look_at, rule_type: &str, values| Node::Condition {
            look_at,
            time_frame: TimeFrame::Min2,
            rule_type: rule_type.to_owned(),
            values,
        };
        let vix = LookAt::Instrument(InstrumentId::Vix);
        let nodes = [
            (
                vec![],
                Node::Group(GroupKind::Any),
                Some(Verdict::Pass),
            ),
            (
                vec![0],
                condition(LookAt::OptionStrike, "volume_ratio", values(&[])),
                Some(Verdict::Skip(SkipReason::NoVolume)),
            ),
            (
                vec![1],
                condition(vix, "price_vs_ema", values(&[("ema", 2), ("price", 1)])),
                Some(Verdict::Fail),
            ),
            (
                vec![2],
                condition(LookAt::OptionStrike, "ema_cross", values(&[("fast", 3)])),
                Some(Verdict::Pass),
            ),
            (vec![3, 0], Node::Group(GroupKind::Not), None),
        ];
        nodes
            .map(|(path, node, verdict)| NodeResult {
                path,
                node,
                verdict,
            })
            .into()
    }

    fn gate(gate: Gate, verdict: Verdict, conditions: Vec<NodeResult>) -> GateRecord {
        let count = EvidenceValue::Integer(200);
        GateRecord {
            gate,
            verdict,
            values: [("bars".to_owned(), count)].into(),
            conditions,
        }
    }

    fn config() -> ConfigVersion {
        ConfigVersion::of(43, b"{}")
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
                target_pct: Pct::from_micros(250_000),
                target_source: TargetSource::LaneVixBucket,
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
            reason: ReasonCode::OutOfScope,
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
                signal,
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
        }
    }

    /// A manual order that a gate refused.
    fn refused() -> Decision {
        let evidence = [("kind", EvidenceValue::Text("book".to_owned()))];
        Decision {
            decision_id: id(),
            plan_epoch: None,
            book: Book::Dry,
            judged: Judged::Manual {
                contract: contract(),
                market: EntryMarket {
                    at: TsNs(110),
                    underlying: None,
                    quote: Quote::default(),
                    greeks: None,
                    vix: None,
                },
            },
            gates: vec![gate(Gate::RiskRails, Verdict::Fail, vec![])],
            vog: None,
            receipt: None,
            outcome: Outcome::Suppressed(Reason::new(ReasonCode::UnknownId, evidence)),
            trace: vec![],
        }
    }

    /// The records as the first version wrote them. Every later version reads these bytes.
    const APPROVED: &str = "";
    const REFUSED: &str = "";

    #[test]
    fn a_decision_is_stored_in_the_bytes_of_its_first_version_and_read_back() {
        for (decision, expected) in [(approved(), APPROVED), (refused(), REFUSED)] {
            let bytes = postcard::to_allocvec(&decision).unwrap();
            let written: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            assert_eq!(written, expected);
            let (read, rest) = postcard::take_from_bytes::<Decision>(&bytes).unwrap();
            assert_eq!((read, rest), (decision, &[][..]));
        }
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
        let reason = || Reason::new(ReasonCode::UnknownId, []);
        starts(&Outcome::Approved, 0);
        starts(&Outcome::NoTrade(reason()), 1);
        starts(&Outcome::Suppressed(reason()), 2);
    }
}
