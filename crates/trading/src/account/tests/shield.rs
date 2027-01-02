//! The two shields through the one entry of the account (08 §Shield, 13 §4): a test for each rule,
//! on both sides of its border.
//!
//! Every trade here has bought 10 at 1.20 and wants 25 % more, which is 1.50. Its entry is order
//! number 1 and its target number 2. The first fill is a second after the start of a test.

use super::create::of_a_strategy;
use super::hold::OTHER_CONTRACT;
use super::ladder::{Leaving, MINUTE, bid_of};
use super::ledger::{SECOND, heard_of};
use super::timeout::that_waits;
use super::trade::{NOTHING, fill};
use super::*;
use intellect_core::config::{Defined, Item, MANIFEST, SettingValue, fields};
use intellect_core::enums::Shield as Kind;
use intellect_core::event::ShieldStateChanged;
use intellect_core::market_types::{FeedEpoch, Timed};
use intellect_core::num::Pct;
use intellect_core::signal_types::Adjustment;
use intellect_core::trading_types::{
    Excursion, ProtectionState, ShieldState, StopPriceSource, TradeState,
};

const fn percent(percent: i64) -> Pct {
    Pct::from_micros(percent * 10_000)
}

const fn minutes(minutes: u64) -> Duration {
    Duration::from_secs(minutes * 60)
}

/// The defaults of 18 §Shields. The switches that are off there are off here.
pub(super) fn shipped(kind: Kind) -> ShieldSettings {
    let soft_stop = |loss, modify| {
        Some(SoftStop {
            loss: percent(loss),
            modify: percent(modify),
        })
    };
    match kind {
        Kind::Rapid => ShieldSettings {
            hard_stop: percent(20),
            last_valid_hard_stop: None,
            time_stop: minutes(6),
            time_stop_trail: percent(3),
            time_stop_negative_trail: percent(1),
            extension: minutes(2),
            extension_loss: None,
            soft_stop: soft_stop(25, 20),
            max_hold: minutes(10),
            max_hold_action: MaxHoldAction::MarketSell,
            stale_sell_gap: None,
        },
        Kind::Day => ShieldSettings {
            hard_stop: percent(60),
            last_valid_hard_stop: None,
            time_stop: minutes(15),
            time_stop_trail: percent(5),
            time_stop_negative_trail: percent(2),
            extension: minutes(5),
            extension_loss: None,
            soft_stop: soft_stop(30, 25),
            max_hold: minutes(60),
            max_hold_action: MaxHoldAction::MarketSell,
            stale_sell_gap: Some(percent(20)),
        },
    }
}

/// The Day Shield without the rescue, which would come before the rules after it.
pub(super) fn day(_: u64, _: Kind) -> ShieldSettings {
    ShieldSettings {
        stale_sell_gap: None,
        ..shipped(Kind::Day)
    }
}

pub(super) fn with_extension_loss(version: u64, kind: Kind) -> ShieldSettings {
    ShieldSettings {
        extension_loss: Some(percent(8)),
        ..day(version, kind)
    }
}

fn without_extension(version: u64, kind: Kind) -> ShieldSettings {
    ShieldSettings {
        extension: minutes(0),
        ..day(version, kind)
    }
}

pub(super) fn with_breakeven(version: u64, kind: Kind) -> ShieldSettings {
    ShieldSettings {
        max_hold_action: MaxHoldAction::BreakevenPlus,
        ..day(version, kind)
    }
}

pub(super) type Settings = fn(u64, Kind) -> ShieldSettings;

/// Holds 10, and their target works.
pub(super) fn guarded(settings: Settings) -> Leaving {
    let mut trade = Leaving::new();
    trade.desk.shield = settings;
    trade.desk.capabilities.replace_mode = ReplaceMode::CancelThenPlace;
    let of_the_engine = Intent {
        entry: of_a_strategy(),
        ..intent(10)
    };
    trade.does(entry(of_the_engine));
    trade.arrives(1);
    assert_eq!(trade.fills(1, "A", 10), ["sell 10 at 1.50"]);
    trade.arrives(2);
    trade
}

/// The time so long after the first fill. No input comes with it.
pub(super) fn is_at(trade: &mut Leaving, age: i64) {
    trade.desk.now = SECOND + age;
}

/// A bid of this price, so long after the first fill.
pub(super) fn bids_at(trade: &mut Leaving, age: i64, cents: i64) -> Vec<String> {
    is_at(trade, age);
    trade.bids(cents)
}

fn marks(trade: &mut Leaving, cents: i64, recv_ts: i64) -> Vec<String> {
    let mark = Timed {
        value: px(cents),
        source_ts: None,
        recv_ts: TsNs(START + recv_ts),
        epoch: FeedEpoch(1),
        seq: None,
    };
    trade.does(What::Mark {
        contract: CONTRACT.parse().unwrap(),
        mark: Some(mark),
    })
}

fn state(trade: &Leaving) -> ShieldState {
    trade.desk.account.shield(trade.trade()).unwrap().state()
}

fn missing(trade: &Leaving) -> Missing {
    trade.desk.account.shield(trade.trade()).unwrap().missing()
}

/// The records of the shield, the oldest first.
fn said(trade: &Leaving) -> Vec<(EventId, ShieldStateChanged)> {
    let journal = trade.desk.journal.iter();
    let of_a_shield = journal.filter_map(|it| match &it.event {
        Event::ShieldStateChanged(changed) => Some((it.event_id, changed.clone())),
        _ => None,
    });
    of_a_shield.collect()
}

fn states(trade: &Leaving) -> Vec<ShieldState> {
    said(trade).into_iter().map(|(_, it)| it.state).collect()
}

fn last(trade: &Leaving) -> ShieldStateChanged {
    said(trade).pop().unwrap().1
}

fn judged_at(trade: &Leaving) -> Option<(Px, StopPriceSource)> {
    last(trade).judged_at.map(|it| (it.price, it.source))
}

/// The exit that stands, by its rule, with whether its record is the last one of the shield.
fn exit(trade: &Leaving) -> Option<(StopExit, bool)> {
    let trade_id = trade.trade();
    let standing = trade.desk.account.trades.exits.get(&trade_id)?;
    let ladder = trade.desk.account.exit(trade_id).unwrap();
    let by = ladder.decided_by() == said(trade).pop().map(|it| it.0);
    Some((standing.exits.stop?, by))
}

/// The old target ends, and the new one works.
pub(super) fn target_moves(trade: &mut Leaving, number: usize) -> Vec<String> {
    assert_eq!(trade.leaves(), NOTHING);
    let placed = trade.is_cancelled(number, 0);
    trade.arrives(number + 1);
    placed
}

fn target_mark(trade: &Leaving, number: usize) -> OrderPurpose {
    trade.order(number).created().purpose
}

/// The code's own hard stop is the one that is shipped.
#[test]
fn t_l_012_the_hard_stop_of_the_code_is_the_shipped_one() {
    let shipped_values = fields(MANIFEST, &Defined::default());
    for kind in [Kind::Rapid, Kind::Day] {
        let id = format!("shield.{}.hard_stop_pct", Item::Shield(kind));
        let field = shipped_values.iter().find(|field| field.id == id).unwrap();
        let level = super::super::shield::shipped_hard_stop(kind);
        assert_eq!(field.default, SettingValue::Pct(level));
        assert_eq!(level, shipped(kind).hard_stop);
    }
}

/// T-FSM-057: the shield stands with the first fill, and says nothing twice.
#[test]
fn t_fsm_057_the_first_fill_arms_the_shield() {
    let mut trade = guarded(day);
    let armed = ShieldStateChanged {
        trade_id: trade.trade(),
        state: ShieldState::Armed,
        judged_at: None,
        excursion: None,
        adjustments: vec![],
        excursion_is_whole: true,
    };
    let all: Vec<_> = said(&trade).into_iter().map(|it| it.1).collect();
    assert_eq!(all, [armed]);
    let lacks_a_price = Missing {
        price: true,
        market_time: false,
    };
    assert_eq!(missing(&trade), lacks_a_price);
    assert_eq!(trade.bids(121), NOTHING);
    assert_eq!(missing(&trade), Missing::default());
    assert_eq!(states(&trade), [ShieldState::Armed]);

    // The trade of the owner has none.
    let trade = Leaving::covered(10, 10);
    assert!(trade.desk.account.shield(trade.trade()).is_none());
    assert_eq!(said(&trade), []);
}

/// ADR-0054: the loss counts from the mean price of everything the trade has bought, also of what it
/// has sold since. That is 1.38 here, and 60 % below it is 0.552. What is still open cost 1.425.
#[test]
fn t_fsm_058_a_stop_counts_from_everything_that_was_bought() {
    let mut trade = Leaving::new();
    trade.desk.shield = day;
    trade.does(entry(Intent {
        entry: of_a_strategy(),
        ..intent(10)
    }));
    trade.arrives(1);
    trade.fills(1, "A", 4);
    trade.arrives(2);
    trade.does(heard_of(fill(2, "S", -2, 150, 2)));
    trade.does(heard_of(fill(1, "B", 6, 150, 3)));
    let newest = trade.desk.journal.iter().rev();
    let cost = newest.filter_map(|it| match &it.event {
        Event::AllocationChanged(changed) => Some(changed.avg_cost),
        _ => None,
    });
    assert_eq!(
        cost.take(1).collect::<Vec<_>>(),
        [Some(Px::from_micros(1_425_000))]
    );
    trade.bids(56);
    assert_eq!(exit(&trade), None);
    trade.bids(55);
    assert_eq!(exit(&trade), Some((StopExit::HardStop, true)));
}

/// T-FSM-058, with the sign and the border: 20 % below 1.20 is 0.96, and 60 % is 0.48.
#[test]
fn t_fsm_058_the_hard_stop_exits_at_its_level_and_not_before() {
    for (settings, holds, exits) in [
        ((|_, _| shipped(Kind::Rapid)) as Settings, 97, 96),
        (day, 49, 48),
    ] {
        let mut trade = guarded(settings);
        // A gain of the same size is no loss.
        assert_eq!(trade.bids(240 - exits), NOTHING);
        assert_eq!(trade.bids(holds), NOTHING);
        assert_eq!(exit(&trade), None);
        assert_eq!(states(&trade), [ShieldState::Armed]);

        let exited = trade.bids(exits);
        assert_eq!(exited, ["cancel 2 STOP_LADDER", "CLEARING RUNG0"]);
        assert_eq!(exit(&trade), Some((StopExit::HardStop, true)));
        // From the decision on (T-FSM-013).
        assert_eq!(trade.trade_state(), TradeState::Exiting);
        assert_eq!(states(&trade), [ShieldState::Armed, ShieldState::Exiting]);
        assert_eq!(
            judged_at(&trade),
            Some((px(exits), StopPriceSource::FreshBid))
        );
        // It is decided once.
        trade.bids(exits - 1);
        assert_eq!(said(&trade).len(), 2);
    }
}

/// The strategy names one of the two, and its hard stop is the one that sells: 20 % below 1.20 for
/// the Rapid Shield, and 60 % for the Day Shield.
#[test]
fn t_fsm_058_a_trade_has_the_shield_that_its_strategy_names() {
    for (kind, holds, exits) in [(Kind::Rapid, 97, 96), (Kind::Day, 49, 48)] {
        let mut trade = Leaving::new();
        // Without the rescue, which would come first.
        trade.desk.shield = |_, kind| ShieldSettings {
            stale_sell_gap: None,
            ..shipped(kind)
        };
        let mut of_the_engine = of_a_strategy();
        if let Entry::Strategy { proposal, .. } = &mut of_the_engine {
            proposal.exit.shield = kind;
        }
        trade.does(entry(Intent {
            entry: of_the_engine,
            ..intent(10)
        }));
        trade.arrives(1);
        trade.fills(1, "A", 10);
        trade.arrives(2);
        trade.bids(holds);
        assert_eq!(exit(&trade), None, "{kind:?}");
        trade.bids(exits);
        let stopped = Some((StopExit::HardStop, true));
        assert_eq!(exit(&trade), stopped, "{kind:?}");
    }
}

/// T-L-013: a fresh bid comes before the mark, the mark before a stale bid, and each is named.
#[test]
fn t_l_013_the_stop_reads_a_fresh_bid_then_the_mark_then_a_stale_bid() {
    let fresh = 15 * SECOND;
    // A bid at the border of its age is fresh, whatever the mark says.
    let mut trade = guarded(day);
    bids_at(&mut trade, SECOND, 100);
    is_at(&mut trade, SECOND + fresh);
    assert_eq!(marks(&mut trade, 40, SECOND + SECOND + fresh), NOTHING);
    assert_eq!(exit(&trade), None);
    // Then the mark counts.
    trade.waits(1);
    assert_eq!(exit(&trade), Some((StopExit::HardStop, true)));
    assert_eq!(judged_at(&trade), Some((px(40), StopPriceSource::Mark)));

    // Without a mark it is the stale bid.
    let mut trade = guarded(day);
    bids_at(&mut trade, SECOND, 100);
    trade.waits(fresh + 1);
    assert_eq!(exit(&trade), None);
    let now = TsNs(START + trade.desk.now);
    trade.quotes(bid_of(48, Some(TsNs(now.0 - fresh - 1)), now));
    assert_eq!(exit(&trade), Some((StopExit::HardStop, true)));
    assert_eq!(judged_at(&trade), Some((px(48), StopPriceSource::StaleBid)));

    // A bid that comes back takes the word from the mark.
    let mut trade = guarded(day);
    is_at(&mut trade, SECOND);
    marks(&mut trade, 60, 2 * SECOND);
    assert_eq!(trade.bids(48), ["cancel 2 STOP_LADDER", "CLEARING RUNG0"]);
}

/// 13 §4 and §5 (ADR-0060): a bid older than `md.exec_quote_max_age_ms` still judges a breach, and
/// the stop that it decides sets no limit by it: the market order follows the clearing.
#[test]
fn t_fsm_069_a_bid_that_judges_a_breach_is_too_old_for_a_rung() {
    let mut trade = guarded(day);
    is_at(&mut trade, SECOND);
    let now = TsNs(START + trade.desk.now);
    let old = bid_of(48, Some(TsNs(now.0 - EXEC - 1)), now);
    assert_eq!(
        trade.quotes(old),
        ["cancel 2 STOP_LADDER", "CLEARING RUNG0"]
    );
    assert_eq!(exit(&trade), Some((StopExit::HardStop, true)));
    assert_eq!(judged_at(&trade), Some((px(48), StopPriceSource::FreshBid)));
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at the market", "MKT"]);
}
/// 11 §3a: a qualified quote has "sizes > 0". A bid for no contracts is no bid: it judges no breach
/// and takes the place of the bid before it, so no price is left. One for one contract is a bid, and
/// so is one whose size the feed does not send. The stop price is the one reader of the bids that the
/// ladder keeps; a rung is priced from the market's qualified bid (`t_fsm_069` in `ladder`).
#[test]
fn t_l_013_a_bid_for_no_contracts_is_no_bid() {
    for (size, is_bid) in [(Some(0), false), (Some(1), true), (None, true)] {
        let mut trade = guarded(day);
        bids_at(&mut trade, SECOND, 100);
        let now = TsNs(START + trade.desk.now);
        let mut quote = bid_of(48, Some(now), now);
        quote.bid.as_mut().unwrap().value.size = size.map(Qty::new);
        let said = trade.quotes(quote);
        if is_bid {
            assert_eq!(said, ["cancel 2 STOP_LADDER", "CLEARING RUNG0"], "{size:?}");
            let fresh = Some((px(48), StopPriceSource::FreshBid));
            assert_eq!(judged_at(&trade), fresh, "{size:?}");
        } else {
            assert_eq!(said, NOTHING, "{size:?}");
            assert_eq!(exit(&trade), None);
            assert!(missing(&trade).price);
        }
    }
}
/// A mark from before the entry says nothing about the trade, and neither does one that is gone.
#[test]
fn t_l_013_a_mark_counts_only_from_after_the_entry() {
    let mut trade = guarded(day);
    is_at(&mut trade, SECOND);
    assert_eq!(marks(&mut trade, 40, SECOND - 1), NOTHING);
    assert!(missing(&trade).price);
    assert_eq!(marks(&mut trade, 60, SECOND), NOTHING);
    assert!(!missing(&trade).price);
    let contract: ContractId = CONTRACT.parse().unwrap();
    let gone = What::Mark {
        contract,
        mark: None,
    };
    // Nobody can say what it was, so it is not judged by it any more.
    trade.does(gone);
    trade.waits(SECOND);
    assert!(missing(&trade).price);
    assert_eq!(exit(&trade), None);
}

/// A contract can live longer than one session, and a mark of the one before is no price of now.
#[test]
fn t_l_013_a_mark_of_the_session_before_does_not_count() {
    let mut trade = guarded(day);
    marks(&mut trade, 60, SECOND);
    assert!(!missing(&trade).price);
    trade.desk.next_session = Some(TsNs(START + MINUTE));
    is_at(&mut trade, 2 * MINUTE);
    trade.waits(0);
    assert!(missing(&trade).price);
    marks(&mut trade, 60, MINUTE);
    assert!(!missing(&trade).price);
}

/// Nothing follows from the mark of a contract that nobody holds, not even what is due by now.
#[test]
fn a_mark_of_a_contract_that_nobody_holds_changes_nothing() {
    let mark = Timed {
        value: px(100),
        source_ts: None,
        recv_ts: TsNs(START),
        epoch: FeedEpoch(1),
        seq: None,
    };
    let of = |contract: &str| What::Mark {
        contract: contract.parse().unwrap(),
        mark: Some(mark),
    };
    let mut trade = guarded(day);
    is_at(&mut trade, 60 * MINUTE);
    assert_eq!(trade.does(of(OTHER_CONTRACT)), NOTHING);
    assert_eq!(exit(&trade), None);
    trade.does(of(CONTRACT));
    assert_eq!(exit(&trade), Some((StopExit::MaxHold, true)));

    // The trade has sold what it had.
    let mut trade = Leaving::holding(4, 10);
    let is_held = |trade: &mut Leaving| {
        let account = &mut trade.desk.account;
        let contract = CONTRACT.parse().unwrap();
        let shields = &mut account.shields;
        shields.hears(contract, Some(mark), &account.trades)
    };
    assert!(is_held(&mut trade));
    trade.bids(50);
    trade.stops();
    trade.arrives(2);
    trade.fills(2, "S", 4);
    assert!(!is_held(&mut trade));
}

/// Neither of the two prices, and no proof of an age: the rules decide nothing and say so.
#[test]
fn t_fsm_058_a_rule_without_its_evidence_decides_nothing_and_names_it() {
    let mut trade = guarded(day);
    is_at(&mut trade, 20 * MINUTE);
    assert_eq!(trade.waits(0), NOTHING);
    assert!(missing(&trade).price);
    assert_eq!(state(&trade), ShieldState::Armed);

    let mut trade = guarded(day);
    trade.desk.market_time = |_, _| None;
    assert_eq!(bids_at(&mut trade, 90 * MINUTE, 60), NOTHING);
    let lacks_the_time = Missing {
        price: false,
        market_time: true,
    };
    assert_eq!(missing(&trade), lacks_the_time);
    assert_eq!(states(&trade), [ShieldState::Armed]);
    // The hard stop reads no age.
    trade.bids(48);
    assert_eq!(exit(&trade), Some((StopExit::HardStop, true)));
}

/// T-L-012: a level that is not valid gives way to the last valid one, or else to the shipped one,
/// and the record names which. The level of the owner is never replaced otherwise.
#[test]
fn t_l_012_a_hard_stop_level_that_is_not_valid_gives_way_and_is_named() {
    fn none_valid(_: u64, kind: Kind) -> ShieldSettings {
        ShieldSettings {
            hard_stop: percent(100),
            last_valid_hard_stop: Some(percent(0)),
            ..day(0, kind)
        }
    }
    fn zero(_: u64, kind: Kind) -> ShieldSettings {
        ShieldSettings {
            hard_stop: percent(0),
            last_valid_hard_stop: Some(percent(50)),
            ..day(0, kind)
        }
    }
    fn widest(_: u64, kind: Kind) -> ShieldSettings {
        ShieldSettings {
            hard_stop: Pct::from_micros(999_999),
            last_valid_hard_stop: Some(percent(50)),
            ..day(0, kind)
        }
    }
    fn narrowest(_: u64, kind: Kind) -> ShieldSettings {
        ShieldSettings {
            hard_stop: Pct::from_micros(1),
            last_valid_hard_stop: Some(percent(50)),
            ..day(0, kind)
        }
    }
    let mut trade = guarded(none_valid);
    let replaced = |which: &str, configured, applied| Adjustment {
        field: format!("shield.rapid.hard_stop_pct ({which})"),
        configured: SettingValue::Pct(percent(configured)),
        applied: SettingValue::Pct(percent(applied)),
        reason_code: ReasonCode::ShieldHardStopLevelInvalid,
    };
    let by_the_code = replaced("the shipped level", 100, 20);
    assert_eq!(last(&trade).adjustments, [by_the_code]);
    assert_eq!(trade.bids(97), NOTHING);
    trade.bids(96);
    assert_eq!(exit(&trade), Some((StopExit::HardStop, true)));
    // It is said once.
    assert_eq!(last(&trade).adjustments, []);

    let mut trade = guarded(zero);
    let by_the_last = replaced("the last valid level", 0, 50);
    assert_eq!(last(&trade).adjustments, [by_the_last]);
    assert_eq!(trade.bids(61), NOTHING);
    trade.bids(60);
    assert_eq!(exit(&trade), Some((StopExit::HardStop, true)));

    let mut trade = guarded(widest);
    assert_eq!(last(&trade).adjustments, []);
    assert_eq!(trade.bids(1), NOTHING);
    assert_eq!(exit(&trade), None);

    let mut trade = guarded(narrowest);
    assert_eq!(last(&trade).adjustments, []);
    assert_eq!(trade.bids(120), NOTHING);
    trade.bids(119);
    assert_eq!(exit(&trade), Some((StopExit::HardStop, true)));
}

/// T-FSM-059: the longest hold sells at its age, also without any price.
#[test]
fn t_fsm_059_the_longest_hold_sells_at_its_age_and_not_before() {
    let mut trade = guarded(day);
    // At a loss at the time stop, so nothing makes the hold longer.
    bids_at(&mut trade, 15 * MINUTE, 119);
    assert_eq!(state(&trade), ShieldState::TimeStopRed);
    bids_at(&mut trade, 60 * MINUTE - 1, 119);
    assert_eq!(exit(&trade), None);
    trade.waits(1);
    assert_eq!(exit(&trade), Some((StopExit::MaxHold, true)));
    assert_eq!(state(&trade), ShieldState::Exiting);
    assert_eq!(judged_at(&trade), None);

    let mut trade = guarded(day);
    is_at(&mut trade, 60 * MINUTE);
    trade.waits(0);
    assert_eq!(exit(&trade), Some((StopExit::MaxHold, true)));
}

/// ADR-0046 (CR-42): with the profit locked the longest hold does not end inside the extension, and
/// the extension never makes it shorter.
#[test]
fn t_fsm_059_a_profit_lock_holds_to_the_end_of_the_extension() {
    fn short(_: u64, kind: Kind) -> ShieldSettings {
        ShieldSettings {
            max_hold: minutes(17),
            ..day(0, kind)
        }
    }
    for (cents, ends) in [(120, 20), (119, 17)] {
        let mut trade = guarded(short);
        bids_at(&mut trade, 15 * MINUTE, cents);
        bids_at(&mut trade, ends * MINUTE - 1, cents);
        assert_eq!(exit(&trade), None, "{cents}");
        trade.waits(1);
        assert_eq!(exit(&trade), Some((StopExit::MaxHold, true)), "{cents}");
    }
    // The loss inside the extension lowers the target and ends no lock.
    let mut trade = guarded(|_, kind| ShieldSettings {
        max_hold: minutes(17),
        ..with_extension_loss(0, kind)
    });
    for (age, cents) in [(15, 120), (16, 120), (16, 119), (19, 119)] {
        bids_at(&mut trade, age * MINUTE, cents);
    }
    assert_eq!(state(&trade), ShieldState::ExtensionLossDone);
    assert_eq!(exit(&trade), None);
    bids_at(&mut trade, 20 * MINUTE, 119);
    assert_eq!(exit(&trade), Some((StopExit::MaxHold, true)));

    let mut trade = guarded(day);
    bids_at(&mut trade, 15 * MINUTE, 120);
    bids_at(&mut trade, 60 * MINUTE - 1, 120);
    assert_eq!(exit(&trade), None);
    trade.waits(1);
    assert_eq!(exit(&trade), Some((StopExit::MaxHold, true)));
}

/// The other two actions move the target once and sell nothing: the word EXITING of the shield is
/// no exit, and protection goes on.
#[test]
fn t_fsm_059_an_action_that_moves_the_target_is_no_exit() {
    fn custom(_: u64, kind: Kind) -> ShieldSettings {
        ShieldSettings {
            max_hold_action: MaxHoldAction::CustomPct(percent(-10)),
            ..day(0, kind)
        }
    }
    // 1 % above 1.20 is 1.212, and the next cent is 1.22.
    for (settings, placed) in [
        (with_breakeven as Settings, "sell 10 at 1.22"),
        (custom, "sell 10 at 1.08"),
    ] {
        let mut trade = guarded(settings);
        is_at(&mut trade, 60 * MINUTE - 1);
        assert_eq!(trade.waits(0), NOTHING);
        is_at(&mut trade, 60 * MINUTE);
        assert_eq!(trade.waits(0), ["cancel 2 REPLACEMENT"]);
        assert_eq!(target_moves(&mut trade, 2), [placed]);
        assert_eq!(state(&trade), ShieldState::Exiting);
        assert_eq!(judged_at(&trade), None);
        assert_eq!(exit(&trade), None);
        assert_eq!(trade.protection().state, ProtectionState::Covered);
        // A lower price for this reason leaves also when the journal does not write (10 §2).
        let purpose = OrderPurpose::Protect(OrderMark::MaxHold);
        assert_eq!(target_mark(&trade, 3), purpose);

        // No other rule moves it after that, and the hard stop stands.
        for (after, cents) in [(61, 130), (62, 80), (63, 49)] {
            assert_eq!(bids_at(&mut trade, after * MINUTE, cents), NOTHING);
        }
        assert_eq!(states(&trade), [ShieldState::Armed, ShieldState::Exiting]);
        trade.bids(48);
        assert_eq!(exit(&trade), Some((StopExit::HardStop, true)));
    }
}

/// The rescue only gets the owner out sooner, so it stays after the end of the longest hold.
#[test]
fn t_fsm_065_the_rescue_stays_after_the_longest_hold() {
    fn with_the_rescue(_: u64, kind: Kind) -> ShieldSettings {
        ShieldSettings {
            stale_sell_gap: Some(percent(20)),
            ..with_breakeven(0, kind)
        }
    }
    let mut trade = guarded(with_the_rescue);
    is_at(&mut trade, 60 * MINUTE);
    trade.waits(0);
    target_moves(&mut trade, 2);
    // 1.22 is 20 % above 1.0167.
    assert_eq!(trade.bids(102), NOTHING);
    trade.bids(101);
    assert_eq!(exit(&trade), Some((StopExit::StaleSellRescue, true)));
}

/// T-FSM-060 and 061 at their border: no loss is green, and one cent of loss is red.
#[test]
fn t_fsm_060_the_time_stop_goes_by_the_sign_of_the_result() {
    // 5 % and 2 % above 1.20.
    for (cents, expected, placed, mark) in [
        (
            121,
            ShieldState::TimeStopGreen,
            "sell 10 at 1.26",
            OrderMark::TimeStopProfitLock,
        ),
        (
            120,
            ShieldState::TimeStopGreen,
            "sell 10 at 1.26",
            OrderMark::TimeStopProfitLock,
        ),
        (
            119,
            ShieldState::TimeStopRed,
            "sell 10 at 1.23",
            OrderMark::ShieldReprice,
        ),
    ] {
        let mut trade = guarded(day);
        assert_eq!(bids_at(&mut trade, 15 * MINUTE - 1, cents), NOTHING);
        assert_eq!(state(&trade), ShieldState::Armed);
        assert_eq!(trade.waits(1), ["cancel 2 REPLACEMENT"]);
        assert_eq!(state(&trade), expected);
        let price = Some((px(cents), StopPriceSource::FreshBid));
        assert_eq!(judged_at(&trade), price);
        assert_eq!(target_moves(&mut trade, 2), [placed]);
        assert_eq!(target_mark(&trade, 3), OrderPurpose::Protect(mark));
        assert_eq!(exit(&trade), None);
    }
}

/// T-FSM-061: it fires once. A price that comes back makes no green of a red.
#[test]
fn t_fsm_061_the_time_stop_fires_once() {
    let mut trade = guarded(day);
    bids_at(&mut trade, 15 * MINUTE, 119);
    target_moves(&mut trade, 2);
    assert_eq!(bids_at(&mut trade, 16 * MINUTE, 140), NOTHING);
    assert_eq!(state(&trade), ShieldState::TimeStopRed);
}

/// Nobody sells for nothing, so a target that far below the entry is the lowest price there is. The
/// record names what the setting asked for.
#[test]
fn t_fsm_062_a_target_of_nothing_is_the_lowest_price() {
    fn whole(_: u64, kind: Kind) -> ShieldSettings {
        let soft_stop = SoftStop {
            loss: percent(30),
            modify: percent(100),
        };
        ShieldSettings {
            soft_stop: Some(soft_stop),
            ..day(0, kind)
        }
    }
    fn below(_: u64, kind: Kind) -> ShieldSettings {
        ShieldSettings {
            max_hold_action: MaxHoldAction::CustomPct(percent(-150)),
            ..day(0, kind)
        }
    }
    for (settings, age, asked) in [(whole as Settings, 15, 0), (below, 60, -60)] {
        let mut trade = guarded(settings);
        let moves = bids_at(&mut trade, age * MINUTE, 80);
        assert_eq!(moves, ["cancel 2 REPLACEMENT"]);
        assert_eq!(target_moves(&mut trade, 2), ["sell 10 at 0.01"]);
        assert_eq!(trade.protection().state, ProtectionState::Covered);
        let mut records = trade.desk.journal.iter().rev();
        let adjusted = records.find_map(|it| match &it.event {
            Event::ProtectionChanged(it) => it.adjustments.first().cloned(),
            _ => None,
        });
        let adjusted = adjusted.unwrap();
        assert_eq!(adjusted.configured, SettingValue::Px(px(asked)));
        assert_eq!(adjusted.applied, SettingValue::Px(px(1)));
    }
}

/// The rule names the target, whether that is above the old one or below it (13 §4).
#[test]
fn t_fsm_060_the_time_stop_can_raise_the_target() {
    fn far(_: u64, kind: Kind) -> ShieldSettings {
        ShieldSettings {
            time_stop_trail: percent(40),
            ..day(0, kind)
        }
    }
    let mut trade = guarded(far);
    let moves = bids_at(&mut trade, 15 * MINUTE, 120);
    assert_eq!(moves, ["cancel 2 REPLACEMENT"]);
    assert_eq!(target_moves(&mut trade, 2), ["sell 10 at 1.68"]);
}

/// T-FSM-062, with its border: 30 % below 1.20 is 0.84. The target goes 25 % below the entry.
#[test]
fn t_fsm_062_the_soft_stop_lowers_the_target_at_its_level() {
    // From ARMED.
    let mut trade = guarded(day);
    assert_eq!(bids_at(&mut trade, 15 * MINUTE - 1, 84), NOTHING);
    assert_eq!(state(&trade), ShieldState::Armed);
    assert_eq!(trade.waits(1), ["cancel 2 REPLACEMENT"]);
    assert_eq!(state(&trade), ShieldState::SoftStopDone);
    assert_eq!(target_moves(&mut trade, 2), ["sell 10 at 0.90"]);
    let purpose = OrderPurpose::Protect(OrderMark::SoftStop);
    assert_eq!(target_mark(&trade, 3), purpose);

    // From TIME_STOP_RED.
    let mut trade = guarded(day);
    bids_at(&mut trade, 15 * MINUTE, 85);
    assert_eq!(state(&trade), ShieldState::TimeStopRed);
    target_moves(&mut trade, 2);
    assert_eq!(trade.bids(85), NOTHING);
    assert_eq!(trade.bids(84), ["cancel 3 REPLACEMENT"]);
    assert_eq!(state(&trade), ShieldState::SoftStopDone);
    // No profit was locked, so nothing was refused.
    assert_eq!(last(&trade).adjustments, []);
    // Nothing undoes it.
    target_moves(&mut trade, 3);
    assert_eq!(trade.bids(140), NOTHING);
    assert_eq!(state(&trade), ShieldState::SoftStopDone);

    // It can be off.
    let mut trade = guarded(|_, kind| ShieldSettings {
        soft_stop: None,
        ..day(0, kind)
    });
    bids_at(&mut trade, 15 * MINUTE, 70);
    assert_eq!(state(&trade), ShieldState::TimeStopRed);
    assert_eq!(trade.bids(60), NOTHING);
}

/// T-FSM-063: the extension starts with the time stop, and none of no length does.
#[test]
fn t_fsm_063_the_extension_follows_a_green_time_stop() {
    let mut trade = guarded(day);
    bids_at(&mut trade, 15 * MINUTE, 120);
    assert_eq!(state(&trade), ShieldState::TimeStopGreen);
    assert_eq!(target_moves(&mut trade, 2), ["sell 10 at 1.26"]);
    assert_eq!(state(&trade), ShieldState::Extended);
    // The target stays where it is.
    assert_eq!(trade.waits(SECOND), NOTHING);

    let mut trade = guarded(without_extension);
    bids_at(&mut trade, 15 * MINUTE, 120);
    trade.waits(SECOND);
    assert_eq!(state(&trade), ShieldState::TimeStopGreen);
}

/// T-FSM-064: a loss inside the extension, when the rule is on. 8 % below 1.20 is 1.104.
#[test]
fn t_fsm_064_a_loss_inside_the_extension_lowers_the_target_once() {
    let mut trade = guarded(with_extension_loss);
    bids_at(&mut trade, 15 * MINUTE, 120);
    target_moves(&mut trade, 2);
    assert_eq!(bids_at(&mut trade, 20 * MINUTE - 1, 120), NOTHING);
    assert_eq!(trade.bids(119), ["cancel 3 REPLACEMENT"]);
    assert_eq!(state(&trade), ShieldState::ExtensionLossDone);
    assert_eq!(target_moves(&mut trade, 3), ["sell 10 at 1.11"]);
    let purpose = OrderPurpose::Protect(OrderMark::ExtensionLoss);
    assert_eq!(target_mark(&trade, 4), purpose);
    assert_eq!(trade.bids(118), NOTHING);

    // After the window, and when it is off.
    for (settings, age) in [(with_extension_loss as Settings, 20), (day, 16)] {
        let mut trade = guarded(settings);
        bids_at(&mut trade, 15 * MINUTE, 120);
        target_moves(&mut trade, 2);
        assert_eq!(bids_at(&mut trade, age * MINUTE, 119), NOTHING);
        assert_eq!(state(&trade), ShieldState::Extended);
    }
}

/// T-FSM-065, with its border: 1.50 is exactly 20 % above 1.25, and more than that above 1.24.
#[test]
fn t_fsm_065_a_target_out_of_reach_is_sold_at_the_market() {
    fn with_the_rescue(_: u64, _: Kind) -> ShieldSettings {
        shipped(Kind::Day)
    }
    let mut trade = guarded(with_the_rescue);
    assert_eq!(bids_at(&mut trade, 15 * MINUTE - 1, 100), NOTHING);
    trade.waits(1);
    assert_eq!(exit(&trade), Some((StopExit::StaleSellRescue, true)));
    let price = Some((px(100), StopPriceSource::FreshBid));
    assert_eq!(judged_at(&trade), price);

    let mut trade = guarded(with_the_rescue);
    bids_at(&mut trade, 15 * MINUTE, 125);
    assert_eq!(exit(&trade), None);
    assert_eq!(state(&trade), ShieldState::TimeStopGreen);
    let mut trade = guarded(with_the_rescue);
    bids_at(&mut trade, 15 * MINUTE, 124);
    assert_eq!(exit(&trade), Some((StopExit::StaleSellRescue, true)));

    // The new target is in reach, whatever becomes of the old one.
    let mut trade = guarded(with_the_rescue);
    bids_at(&mut trade, 15 * MINUTE, 125);
    assert_eq!(target_moves(&mut trade, 2), ["sell 10 at 1.26"]);
    trade.works(2, 0);
    trade.bids(124);
    assert_eq!(trade.order(2).state(), OrderState::Acked);
    assert_eq!(exit(&trade), None);

    // Until its cancel is confirmed, the old one still waits there.
    let mut trade = guarded(with_the_rescue);
    bids_at(&mut trade, 15 * MINUTE, 125);
    trade.leaves();
    assert_eq!(trade.order(2).state(), OrderState::CancelPending);
    trade.bids(124);
    assert_eq!(exit(&trade), Some((StopExit::StaleSellRescue, true)));

    // A target that has not reached the venue is no sell that waits.
    let mut trade = Leaving::new();
    trade.desk.shield = with_the_rescue;
    trade.does(entry(Intent {
        entry: of_a_strategy(),
        ..intent(10)
    }));
    trade.arrives(1);
    trade.fills(1, "A", 10);
    bids_at(&mut trade, 15 * MINUTE, 100);
    assert_eq!(exit(&trade), None);
}

/// T-FSM-066: the soft stop may not lower a target that locks a profit, and the refusal says so
/// once with both prices, in each of the states of the lock.
#[test]
fn t_fsm_066_a_profit_lock_refuses_the_soft_stop() {
    let refused = Adjustment {
        field: "target_px".to_owned(),
        configured: SettingValue::Px(px(90)),
        applied: SettingValue::Px(px(126)),
        reason_code: ReasonCode::ProfitLocked,
    };
    // TIME_STOP_GREEN stays when there is no extension.
    for (settings, expected) in [
        (day as Settings, ShieldState::Extended),
        (without_extension, ShieldState::TimeStopGreen),
    ] {
        let mut trade = guarded(settings);
        bids_at(&mut trade, 15 * MINUTE, 120);
        target_moves(&mut trade, 2);
        assert_eq!(trade.bids(85), NOTHING);
        assert_eq!(last(&trade).adjustments, []);
        assert_eq!(trade.bids(84), NOTHING);
        assert_eq!(state(&trade), expected);
        assert_eq!(last(&trade).adjustments, std::slice::from_ref(&refused));
        let records = said(&trade).len();
        assert_eq!(trade.bids(80), NOTHING);
        assert_eq!(said(&trade).len(), records);
        // It locks a profit and does not stand in the way of the hard stop.
        trade.bids(48);
        assert_eq!(exit(&trade), Some((StopExit::HardStop, true)));
    }
}

/// It names what the setting asked for, also when no order can have that price.
#[test]
fn t_fsm_066_a_refusal_names_the_price_that_was_asked_for() {
    let mut trade = guarded(|_, kind| {
        let soft_stop = SoftStop {
            loss: percent(30),
            modify: percent(100),
        };
        ShieldSettings {
            soft_stop: Some(soft_stop),
            ..day(0, kind)
        }
    });
    bids_at(&mut trade, 15 * MINUTE, 120);
    trade.bids(84);
    let refused = last(&trade).adjustments.pop().unwrap();
    assert_eq!(refused.configured, SettingValue::Px(px(0)));
    assert_eq!(refused.applied, SettingValue::Px(px(126)));
}

/// The refusal is said once for a trade, also when its prices have changed since, and after a
/// restart.
#[test]
fn t_fsm_066_a_refusal_is_said_once_for_a_trade() {
    let mut trade = Leaving::new();
    trade.desk.shield = day;
    // What is left of the entry still waits when the time stop comes.
    trade.desk.timeouts = vec![(1, 3_600)];
    trade.does(entry(that_waits(10, 3_600)));
    trade.arrives(1);
    trade.fills(1, "A", 4);
    trade.arrives(2);
    bids_at(&mut trade, 15 * MINUTE, 120);
    target_moves(&mut trade, 2);
    trade.bids(80);
    trade.bids(80);
    assert_eq!(last(&trade).adjustments.len(), 1);
    let records = said(&trade).len();
    trade.restarts();
    trade.bids(80);
    assert_eq!(said(&trade).len(), records);
    // Now the mean price of the entry is 1.32.
    trade.does(heard_of(fill(1, "B", 6, 140, 60)));
    trade.bids(80);
    assert_eq!(said(&trade).len(), records);
}

/// T-L-022 and T-PRT-010: after a restart the state stands before the first rule is judged, so no
/// time stop runs over a profit lock.
#[test]
fn t_l_022_a_restart_never_runs_a_time_stop_over_a_profit_lock() {
    let mut trade = guarded(day);
    bids_at(&mut trade, 15 * MINUTE, 120);
    target_moves(&mut trade, 2);
    assert_eq!(state(&trade), ShieldState::Extended);
    let before = states(&trade);
    trade.restarts();
    assert_eq!(state(&trade), ShieldState::Extended);
    // At a loss it would be red, had it forgotten.
    bids_at(&mut trade, 30 * MINUTE, 85);
    assert_eq!(states(&trade), before);
    let trade_id = trade.trade();
    let moved = trade.desk.account.trades.moved[&trade_id];
    assert_eq!(moved.pct, percent(5));
    // The extremes in between are not in any record.
    bids_at(&mut trade, 60 * MINUTE, 85);
    assert!(!last(&trade).excursion_is_whole);
}

/// T-FSM-067: every state comes back as it was.
#[test]
fn t_fsm_067_each_state_comes_back_from_the_records() {
    for (settings, prices, expected) in [
        (day as Settings, vec![], ShieldState::Armed),
        (day, vec![(15, 119)], ShieldState::TimeStopRed),
        (day, vec![(15, 80)], ShieldState::SoftStopDone),
        (
            without_extension,
            vec![(15, 120)],
            ShieldState::TimeStopGreen,
        ),
        (day, vec![(15, 120), (16, 120)], ShieldState::Extended),
        (
            with_extension_loss,
            vec![(15, 120), (16, 120), (17, 119)],
            ShieldState::ExtensionLossDone,
        ),
        (with_breakeven, vec![(60, 100)], ShieldState::Exiting),
    ] {
        let mut trade = guarded(settings);
        for (age, cents) in prices {
            bids_at(&mut trade, age * MINUTE, cents);
        }
        assert_eq!(state(&trade), expected);
        let records = said(&trade).len();
        let moved = trade.desk.account.trades.moved.clone();
        trade.restarts();
        assert_eq!(state(&trade), expected);
        assert_eq!(said(&trade).len(), records, "{expected}");
        assert_eq!(trade.desk.account.trades.moved, moved, "{expected}");
    }
}

/// A stop that stands is judged again before anything is sold (13 §4, ADR-0041): still breached, it
/// goes on by its old record. No longer breached, the rules are where they were.
#[test]
fn t_fsm_067_an_exit_is_judged_again_after_a_restart() {
    let exiting = || {
        let mut trade = guarded(day);
        bids_at(&mut trade, 15 * MINUTE, 120);
        target_moves(&mut trade, 2);
        trade.bids(48);
        assert_eq!(state(&trade), ShieldState::Exiting);
        trade.restarts();
        // Without a price nobody knows, and the word stays.
        assert_eq!(exit(&trade), None);
        assert_eq!(state(&trade), ShieldState::Exiting);
        trade
    };
    let mut trade = exiting();
    let records = said(&trade).len();
    trade.bids(48);
    assert_eq!(exit(&trade), Some((StopExit::HardStop, true)));
    assert_eq!(said(&trade).len(), records);

    let mut trade = exiting();
    trade.bids(49);
    assert_eq!(exit(&trade), None);
    assert_eq!(state(&trade), ShieldState::Extended);
    // That exit is over. A later one has a record of its own, also after one more restart.
    trade.restarts();
    trade.bids(48);
    assert_eq!(exit(&trade), Some((StopExit::HardStop, true)));
    assert_eq!(said(&trade).len(), records + 2);
}

/// A longest hold that sells fires again by its age after a restart.
#[test]
fn t_fsm_067_the_longest_hold_sells_again_after_a_restart() {
    let mut trade = guarded(day);
    is_at(&mut trade, 60 * MINUTE);
    trade.waits(0);
    let records = said(&trade).len();
    trade.restarts();
    assert_eq!(exit(&trade), Some((StopExit::MaxHold, true)));
    assert_eq!(said(&trade).len(), records);
}

/// Once the records say that an exit is over, nothing waits for a price to judge it.
#[test]
fn t_fsm_067_an_exit_that_is_over_does_not_come_back() {
    let mut trade = guarded(with_breakeven);
    trade.bids(48);
    trade.restarts();
    trade.bids(49);
    assert_eq!(state(&trade), ShieldState::Armed);
    let records = said(&trade).len();
    trade.restarts();
    is_at(&mut trade, 60 * MINUTE);
    trade.waits(0);
    assert_eq!(said(&trade).len(), records + 1);
    assert_eq!(state(&trade), ShieldState::Exiting);
}

/// Where the longest hold has moved the target stands in the records, so it needs no age.
#[test]
fn t_fsm_067_a_moved_target_stays_without_the_market_time() {
    let mut trade = guarded(with_breakeven);
    is_at(&mut trade, 60 * MINUTE);
    trade.waits(0);
    trade.desk.market_time = |_, _| None;
    trade.restarts();
    let trade_id = trade.trade();
    let moved = trade.desk.account.trades.moved[&trade_id];
    assert_eq!(moved.pct, percent(1));
}

/// While nobody knows whether an exit from before a restart still stands, no other rule moves the
/// target. Its record follows when that exit is over, so the next restart knows of it.
#[test]
fn t_fsm_067_a_rule_that_fires_after_an_old_exit_is_in_the_records() {
    let after_the_hard_stop = |settings, age| {
        let mut trade = guarded(settings);
        bids_at(&mut trade, 15 * MINUTE, 120);
        trade.bids(48);
        trade.restarts();
        is_at(&mut trade, age);
        trade.waits(0);
        assert_eq!(state(&trade), ShieldState::Exiting);
        trade.bids(100);
        assert_eq!(exit(&trade), None);
        let price = Some((px(100), StopPriceSource::FreshBid));
        assert_eq!(judged_at(&trade), price);
        assert_eq!(state(&trade), ShieldState::TimeStopGreen);
        trade.waits(100 * MS);
        trade
    };
    let trades = [
        (
            after_the_hard_stop(day, 16 * MINUTE),
            ShieldState::Extended,
            5,
        ),
        (
            after_the_hard_stop(with_breakeven, 60 * MINUTE),
            ShieldState::Exiting,
            1,
        ),
    ];
    for (mut trade, expected, pct) in trades {
        assert_eq!(state(&trade), expected);
        let records = said(&trade).len();
        trade.desk.market_time = |_, _| None;
        trade.restarts();
        trade.bids(100);
        assert_eq!(state(&trade), expected);
        assert_eq!(said(&trade).len(), records);
        let moved = trade.desk.account.trades.moved[&trade.trade()];
        assert_eq!(moved.pct, percent(pct));
    }
}

/// The same when the session has ended the exit, and the next one begins without a restart.
#[test]
fn t_fsm_067_a_rule_that_fires_after_a_session_has_ended_an_exit_is_in_the_records() {
    let mut trade = guarded(with_breakeven);
    trade.bids(48);
    assert_eq!(state(&trade), ShieldState::Exiting);
    trade.desk.closed = Some(Closed {
        ended: None,
        next_open: None,
    });
    trade.bids(100);
    assert_eq!(exit(&trade), None);
    trade.desk.closed = None;
    is_at(&mut trade, 60 * MINUTE);
    trade.waits(0);
    assert_eq!(state(&trade), ShieldState::Armed);
    trade.waits(100 * MS);
    let expected = [
        ShieldState::Armed,
        ShieldState::Exiting,
        ShieldState::Armed,
        ShieldState::Exiting,
    ];
    assert_eq!(states(&trade), expected);
    assert_eq!(judged_at(&trade), None);
    trade.desk.market_time = |_, _| None;
    trade.restarts();
    let moved = trade.desk.account.trades.moved[&trade.trade()];
    assert_eq!(moved.pct, percent(1));
}

/// A rescue has ended the target that it is judged by, and the engine is started again.
fn with_an_old_rescue(has_moved: bool) -> Leaving {
    let mut trade = guarded(|_, _| shipped(Kind::Day));
    if has_moved {
        bids_at(&mut trade, 15 * MINUTE, 125);
        target_moves(&mut trade, 2);
    }
    bids_at(&mut trade, 16 * MINUTE, 100);
    assert_eq!(exit(&trade), Some((StopExit::StaleSellRescue, true)));
    trade.leaves();
    trade.is_cancelled(if has_moved { 3 } else { 2 }, 0);
    trade.restarts();
    assert_eq!(exit(&trade), None);
    trade
}

/// So it is judged by the price that the rules ask for, until the bid has that in reach.
#[test]
fn t_fsm_067_a_rescue_stands_after_a_restart() {
    // 1.50 is 20 % above 1.25, and 1.26 is 20 % above 1.05.
    for (has_moved, stands, over) in [(false, 124, 125), (true, 104, 105)] {
        for restarts in 1..=2 {
            let started = || {
                let mut trade = with_an_old_rescue(has_moved);
                for _ in 1..restarts {
                    trade.waits(SECOND);
                    trade.restarts();
                }
                trade
            };
            let mut trade = started();
            let records = said(&trade).len();
            trade.bids(stands);
            assert_eq!(exit(&trade), Some((StopExit::StaleSellRescue, true)));
            assert_eq!(said(&trade).len(), records);

            let mut trade = started();
            trade.bids(over);
            assert_eq!(exit(&trade), None);
            assert_ne!(state(&trade), ShieldState::Exiting);
            // It is over for good.
            trade.bids(stands);
            assert_eq!(exit(&trade), None);
        }
    }
}

/// The rules ask for 1.26, and after all the venue still has the old target of 1.50. What rests is
/// what counts.
#[test]
fn t_fsm_067_an_old_rescue_goes_by_the_target_that_rests() {
    let mut trade = guarded(|_, _| shipped(Kind::Day));
    bids_at(&mut trade, 15 * MINUTE, 125);
    assert_eq!(state(&trade), ShieldState::TimeStopGreen);
    trade.leaves();
    trade.bids(124);
    assert_eq!(exit(&trade), Some((StopExit::StaleSellRescue, true)));
    trade.restarts();
    trade.works(2, 0);
    assert_eq!(trade.order(2).state(), OrderState::Acked);
    let mut in_reach = trade.copy();
    in_reach.bids(125);
    assert_eq!(exit(&in_reach), None);
    trade.bids(124);
    assert_eq!(exit(&trade), Some((StopExit::StaleSellRescue, true)));
}

/// Another exit from before a restart says nothing about a target that does not rest.
#[test]
fn t_fsm_067_an_old_hard_stop_is_no_rescue() {
    let mut trade = guarded(|_, _| shipped(Kind::Day));
    trade.bids(48);
    trade.leaves();
    trade.is_cancelled(2, 0);
    trade.restarts();
    bids_at(&mut trade, 15 * MINUTE, 100);
    assert_eq!(exit(&trade), None);
}

pub(super) fn night_begins(trade: &mut Leaving) {
    trade.desk.closed = Some(Closed {
        ended: None,
        next_open: None,
    });
    trade.waits(SECOND);
}

/// The ways through a night: without a restart, with one before the close and no price until it,
/// with one after the close, and with an engine that did not run at the close.
const NIGHTS: [fn(&mut Leaving); 4] = [
    night_begins,
    |trade| {
        trade.restarts();
        night_begins(trade);
    },
    |trade| {
        night_begins(trade);
        trade.restarts();
    },
    |_| {},
];

/// Goes through the night. The next session opens so long after the first fill.
pub(super) fn over_night(trade: &mut Leaving, night: fn(&mut Leaving), opens: i64) {
    night(trade);
    is_at(trade, opens);
    trade.desk.next_session = Some(TsNs(START + trade.desk.now));
    if trade.desk.closed.take().is_none() {
        trade.restarts();
    }
}

/// An exit ends with its session (T-FSM-297), with a restart or without one. At the same bid the
/// rescue would still stand in its own session.
#[test]
fn t_fsm_297_an_old_rescue_ends_with_its_session() {
    for (number, night) in NIGHTS.into_iter().enumerate() {
        let mut trade = guarded(|_, _| shipped(Kind::Day));
        bids_at(&mut trade, 16 * MINUTE, 100);
        assert_eq!(exit(&trade), Some((StopExit::StaleSellRescue, true)));
        trade.leaves();
        trade.is_cancelled(2, 0);
        trade.leaves();
        trade.is_said(3, ReportedStatus::Expired, 0);
        over_night(&mut trade, night, 20 * MINUTE);
        trade.bids(124);
        assert_eq!(exit(&trade), None, "night {number}");
        trade.waits(100 * MS);
        assert_eq!(exit(&trade), None, "night {number}");
        let expected = [
            ShieldState::Armed,
            ShieldState::Exiting,
            ShieldState::Armed,
            ShieldState::TimeStopGreen,
        ];
        assert_eq!(states(&trade), expected, "night {number}");
    }
}

/// The close itself ends it. The date of the session afterwards is not asked.
#[test]
fn t_fsm_297_an_old_rescue_is_over_at_the_close() {
    let mut trade = with_an_old_rescue(false);
    night_begins(&mut trade);
    trade.desk.closed = None;
    trade.bids(124);
    assert_eq!(exit(&trade), None);
}

/// The hard stop of the next session is another exit than the one of the session before, so it has
/// a record of its own.
#[test]
fn t_fsm_297_a_stop_of_the_next_session_has_its_own_record() {
    for (number, night) in NIGHTS.into_iter().enumerate() {
        let mut trade = guarded(day);
        trade.bids(48);
        let first = trade.exit().decided_by();
        over_night(&mut trade, night, 5 * MINUTE);
        trade.bids(48);
        assert_eq!(
            exit(&trade),
            Some((StopExit::HardStop, true)),
            "night {number}"
        );
        assert_ne!(trade.exit().decided_by(), first, "night {number}");
        assert_eq!(said(&trade).len(), 3, "night {number}");
    }
}

/// Each exit goes by its own record, also when nothing was said between two of them.
#[test]
fn t_fsm_067_an_exit_after_another_one_has_its_own_record() {
    let mut trade = guarded(day);
    trade.bids(48);
    trade.restarts();
    is_at(&mut trade, 60 * MINUTE);
    trade.waits(0);
    assert_eq!(exit(&trade), Some((StopExit::MaxHold, true)));
    let exits = [ShieldState::Exiting; 2];
    assert_eq!(states(&trade), [&[ShieldState::Armed][..], &exits].concat());
    trade.restarts();
    assert_eq!(exit(&trade), Some((StopExit::MaxHold, true)));
    assert_eq!(said(&trade).len(), 3);
}

/// The last word after an exit is not the end of the longest hold, although it names no price
/// either. So the target of what is bought later stays where the entry has it.
#[test]
fn t_fsm_067_the_last_word_on_an_exit_moves_no_target() {
    let mut trade = Leaving::new();
    trade.desk.shield = with_breakeven;
    trade.does(entry(Intent {
        entry: of_a_strategy(),
        ..intent(10)
    }));
    trade.arrives(1);
    assert_eq!(trade.fills(1, "A", 4), ["sell 4 at 1.50"]);
    trade.bids(48);
    trade.leaves();
    trade.is_cancelled(2, 0);
    trade.arrives(3);
    trade.bids(40);
    trade.fills(3, "S", 4);
    assert_eq!(last(&trade).judged_at, None);
    assert_eq!(last(&trade).state, ShieldState::Exiting);
    trade.restarts();
    trade.fills(1, "B", 6);
    trade.bids(120);
    assert_eq!(trade.desk.account.trades.moved.len(), 0);
    assert_eq!(state(&trade), ShieldState::Armed);
}

fn protection(trade: &Leaving) -> ProtectionState {
    let mut newest = trade.desk.journal.iter().rev();
    let state = newest.find_map(|it| match &it.event {
        Event::ProtectionChanged(changed) => Some(changed.state.clone()),
        _ => None,
    });
    state.unwrap()
}

/// The first rung of the hard stop works at 0.46 when the engine starts again, and the venue has
/// said so.
fn with_an_old_rung() -> Leaving {
    let mut trade = guarded(day);
    trade.bids(48);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at 0.46", "RUNG0"]);
    trade.arrives(3);
    trade.restarts();
    assert_eq!(trade.is_there(3, 0), NOTHING);
    assert_eq!(exit(&trade), None);
    trade
}

/// T-FSM-272: what is left of an exit after a start is no exit. It stays for as long as a rule can
/// still want it, and is cancelled when all of them have been judged now.
#[test]
fn t_fsm_272_an_old_rung_stays_until_every_stop_rule_is_judged() {
    // Without a price nothing is certain, and the protection is owed.
    let mut trade = with_an_old_rung();
    assert_eq!(trade.waits(MINUTE), NOTHING);
    let is_owed = |trade: &Leaving| matches!(protection(trade), ProtectionState::Obligated { .. });
    assert!(is_owed(&trade), "{:?}", protection(&trade));
    // A stale bid that shows no breach does not rule one out.
    let now = TsNs(START + trade.desk.now);
    let old = bid_of(60, Some(TsNs(now.0 - 16 * SECOND)), now);
    assert_eq!(trade.quotes(old), NOTHING);

    // An exit that is held ends nothing, whatever is known.
    let mut is_held = trade.copy();
    is_held.desk.can_record = false;
    is_held.bids(48);
    assert_eq!(is_held.stood(), "HELD RUNG0 NO_DURABLE_RECORD");
    assert_eq!(is_held.order(3).wanted_dead_by(), None);

    // Nobody knows the rules of the trade.
    let mut unresolved = trade.copy();
    unresolved.desk.reads_back = false;
    let trade_id = unresolved.trade();
    let ledger = &mut unresolved.desk.account.trades.ledger;
    ledger.get_mut(trade_id).unwrap().management = Management::Unresolved;
    unresolved.bids(100);
    assert_eq!(unresolved.order(3).wanted_dead_by(), None);

    // Still breached: the ladder takes it over.
    let mut breached = trade.copy();
    let takes_over = ["cancel 3 STOP_LADDER", "CLEARING RUNG0"];
    assert_eq!(breached.bids(48), takes_over);
    assert_eq!(exit(&breached), Some((StopExit::HardStop, true)));

    // Nobody knows the age: the longest hold can still want it.
    let mut ageless = trade.copy();
    ageless.desk.market_time = |_, _| None;
    assert_eq!(ageless.bids(49), NOTHING);

    // Only `emergency.log` takes records, and not this one (10 §2). It works on, and a stop has it.
    let mut unrecorded = trade.copy();
    unrecorded.desk.only_less_risk = true;
    assert_eq!(unrecorded.bids(49), NOTHING);
    assert_eq!(unrecorded.bids(48), takes_over);

    // No rule asks for it any more.
    assert_eq!(trade.bids(49), ["cancel 3 REPLACEMENT"]);
    assert!(is_owed(&trade), "{:?}", protection(&trade));
    trade.leaves();
    // A part of it fills while the cancel runs, and the target is for the rest.
    trade.fills(3, "R", 4);
    assert_eq!(trade.is_cancelled(3, 4), ["sell 6 at 1.50"]);
}

/// The rung of a rescue is no protective sell, so its distance from the price rescues nothing: it
/// is one more sell of a stop that no rule asks for now. And it is not cancelled before the venue
/// has said that it is there.
#[test]
fn t_fsm_272_the_rung_of_an_old_rescue_goes_too() {
    let mut trade = guarded(|_, _| shipped(Kind::Day));
    bids_at(&mut trade, 15 * MINUTE, 120);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at 1.18", "RUNG0"]);
    trade.arrives(3);
    trade.restarts();
    // The rung of 1.18 is no target: 1.50 is out of reach of 1.00, and 1.18 would not be.
    let mut stands = trade.copy();
    stands.is_there(3, 0);
    stands.bids(100);
    assert_eq!(exit(&stands), Some((StopExit::StaleSellRescue, true)));
    // 1.50 is 20 % above 1.25, so the rescue is over.
    assert_eq!(trade.bids(125), NOTHING);
    assert_eq!(trade.order(3).wanted_dead_by(), None);
    assert_eq!(trade.is_there(3, 0), ["cancel 3 REPLACEMENT"]);
    assert_eq!(exit(&trade), None);
}

/// An order of a flatten or of the window that nothing asks for any more. One that stands takes its
/// order over (`owner_exit` and `window`).
#[test]
fn t_fsm_272_the_order_of_a_flatten_that_no_record_names_goes_too() {
    for mark in [OrderMark::OwnerFlatten, OrderMark::LiquidationWindow] {
        let mut trade = Leaving::new();
        trade.desk.shield = day;
        trade.does(entry(Intent {
            entry: of_a_strategy(),
            ..intent(10)
        }));
        trade.arrives(1);
        // While the connection is lost no target comes, so the sell has the room.
        trade.connection(ConnectionChange::Lost);
        trade.fills(1, "A", 10);
        let trade_id = trade.trade();
        let step = trade.desk.sell_of(trade_id, OrderPurpose::Exit(mark), 10);
        trade.reads(&step);
        trade.connection(ConnectionChange::SignedIn);
        trade.arrives(2);
        trade.restarts();
        assert_eq!(trade.is_there(2, 0), NOTHING);
        // First the shield is judged, for which it needs a price.
        assert_eq!(trade.bids(100), ["cancel 2 REPLACEMENT"]);
        assert_eq!(trade.is_cancelled(2, 0), ["sell 10 at 1.50"]);
    }
}

/// A trade of the owner without a target requires nothing, and no shield watches over it.
#[test]
fn t_fsm_272_an_old_rung_goes_also_where_nothing_is_required() {
    let mut trade = Leaving::at_the_first_rung();
    trade.restarts();

    // After the close nothing more leaves (T-FSM-297).
    let mut closed = trade.copy();
    closed.desk.now = CLOSE;
    assert_eq!(closed.is_there(2, 0), NOTHING);
    assert_eq!(closed.order(2).wanted_dead_by(), None);

    assert_eq!(trade.is_there(2, 0), ["cancel 2 REPLACEMENT"]);
    trade.leaves();
    assert_eq!(trade.is_cancelled(2, 0), NOTHING);
    assert!(trade.order(2).has_ended());
    assert_eq!(protection(&trade), ProtectionState::None);
    assert!(trade.desk.account.shield(trade.trade()).is_none());
}

/// The highest and the lowest price stand in the record that follows them, and in one more when the
/// trade is flat.
#[test]
fn t_fsm_057_the_extremes_are_stored_with_each_record_and_at_the_end() {
    let mut trade = guarded(day);
    for cents in [130, 110, 125] {
        trade.bids(cents);
    }
    assert_eq!(states(&trade), [ShieldState::Armed]);
    let sold = fill(2, "B", -10, 150, 2);
    trade.does(heard_of(sold));
    let seen = Excursion {
        max: px(130),
        min: px(110),
    };
    assert_eq!(last(&trade).excursion, Some(seen));
    assert!(last(&trade).excursion_is_whole);
    assert_eq!(states(&trade), [ShieldState::Armed, ShieldState::Armed]);
    let records = said(&trade).len();
    trade.waits(SECOND);
    assert_eq!(said(&trade).len(), records);
}

/// After a restart the extremes go on from the last record, and what was said is not said again.
#[test]
fn t_fsm_067_the_extremes_go_on_after_a_restart() {
    let mut trade = Leaving::new();
    trade.desk.shield = day;
    trade.does(entry(Intent {
        entry: of_a_strategy(),
        ..intent(10)
    }));
    trade.arrives(1);
    trade.fills(1, "A", 4);
    trade.arrives(2);
    trade.bids(130);
    trade.does(heard_of(fill(2, "S", -4, 150, 2)));
    let records = said(&trade).len();
    trade.restarts();
    trade.waits(SECOND);
    assert_eq!(said(&trade).len(), records);

    trade.fills(1, "B", 2);
    trade.bids(110);
    trade.arrives(3);
    trade.does(heard_of(fill(3, "T", -2, 150, 3)));
    let seen = Excursion {
        max: px(130),
        min: px(110),
    };
    assert_eq!(last(&trade).excursion, Some(seen));
    assert!(!last(&trade).excursion_is_whole);
}

/// The first judgement can already decide, and the record that the shield is armed comes first.
#[test]
fn t_fsm_057_a_shield_is_armed_before_it_decides() {
    let mut trade = Leaving::new();
    trade.desk.shield = day;
    trade.does(entry(Intent {
        entry: of_a_strategy(),
        ..intent(10)
    }));
    trade.arrives(1);
    trade.bids(40);
    trade.fills(1, "A", 10);
    assert_eq!(states(&trade), [ShieldState::Armed, ShieldState::Exiting]);
}

/// L11: a shield makes no order. What it decides goes through the ladder or the protection.
#[test]
fn t_a_009_a_shield_makes_no_order() {
    let source = include_str!("../shield.rs");
    for word in [
        "NewOrder",
        "VenueCommand",
        ".cancel(",
        ".create(",
        "&mut Orders",
    ] {
        assert!(!source.contains(word), "{word}");
    }
}

/// Outside the session of the contract nothing is judged.
#[test]
fn t_fsm_058_no_rule_is_judged_outside_the_session() {
    let mut trade = guarded(day);
    trade.desk.now = CLOSE;
    trade.bids(40);
    assert_eq!(states(&trade), [ShieldState::Armed]);
    assert_eq!(exit(&trade), None);
}

/// An age counts from the first fill of the entry, and a later one does not start it anew.
#[test]
fn t_fsm_060_the_age_counts_from_the_first_fill() {
    let mut trade = Leaving::new();
    trade.desk.shield = day;
    trade.does(entry(Intent {
        entry: of_a_strategy(),
        ..intent(10)
    }));
    trade.arrives(1);
    trade.fills(1, "A", 4);
    trade.does(heard_of(fill(1, "B", 6, 120, 60)));
    bids_at(&mut trade, 15 * MINUTE - 1, 120);
    assert_eq!(state(&trade), ShieldState::Armed);
    trade.waits(1);
    assert_eq!(state(&trade), ShieldState::TimeStopGreen);
}

/// What the pages show of a shield: the price of its hard stop and the rule that comes next, with
/// the minutes from the first fill to it. The hard stop is no next rule, because it comes at any
/// time.
#[test]
fn a_shield_says_where_it_sells_and_which_rule_comes_next() {
    let says = |trade: &Leaving| {
        let shield = trade.desk.account.shield(trade.trade()).unwrap();
        let next = shield.next_rule().map(|next| {
            let minutes = next.due.map(|due| (due.0 - START - SECOND) / MINUTE);
            (next.mark, minutes)
        });
        (shield.hard_stop_px(), next)
    };
    // 60 % below 1.20.
    let at = |mark, minutes| (Some(px(48)), Some((mark, minutes)));
    let longest = at(OrderMark::MaxHold, Some(60));
    let mut trade = guarded(day);
    bids_at(&mut trade, MINUTE, 120);
    assert_eq!(says(&trade), at(OrderMark::TimeStopProfitLock, Some(15)));
    bids_at(&mut trade, 7 * MINUTE, 119);
    assert_eq!(says(&trade), at(OrderMark::ShieldReprice, Some(15)));
    trade.bids(84);
    assert_eq!(says(&trade), at(OrderMark::SoftStop, Some(15)));
    // Red: the soft stop waits for a price.
    bids_at(&mut trade, 15 * MINUTE, 119);
    assert_eq!(says(&trade), at(OrderMark::SoftStop, None));
    // 30 % below 1.20 is 0.84.
    trade.bids(84);
    assert_eq!(says(&trade), longest);
    // An exit runs.
    trade.bids(48);
    assert_eq!(says(&trade), (Some(px(48)), None));

    // Green: the loss inside the extension, as long as that lasts and where the rule is on.
    for (settings, inside) in [
        (
            with_extension_loss as Settings,
            at(OrderMark::ExtensionLoss, None),
        ),
        (day, longest),
    ] {
        let mut trade = guarded(settings);
        bids_at(&mut trade, 15 * MINUTE, 120);
        target_moves(&mut trade, 2);
        bids_at(&mut trade, 16 * MINUTE, 121);
        assert_eq!(says(&trade), inside);
        bids_at(&mut trade, 20 * MINUTE, 121);
        assert_eq!(says(&trade), longest);
    }

    // A time stop at the same time as the longest hold is none.
    let at_once = |version, kind| ShieldSettings {
        max_hold: minutes(15),
        ..day(version, kind)
    };
    let mut trade = guarded(at_once);
    bids_at(&mut trade, MINUTE, 120);
    assert_eq!(says(&trade), at(OrderMark::MaxHold, Some(15)));

    // At the time stop nobody knows the price, so it stays armed. It is not announced again.
    let mut trade = guarded(day);
    is_at(&mut trade, 15 * MINUTE);
    trade.waits(0);
    assert_eq!(state(&trade), ShieldState::Armed);
    assert_eq!(says(&trade).1, Some((OrderMark::MaxHold, Some(60))));

    // The longest hold only moved the target, so nothing is left but the hard stop.
    let mut trade = guarded(with_breakeven);
    bids_at(&mut trade, 60 * MINUTE, 119);
    trade.waits(0);
    assert_eq!(says(&trade), (Some(px(48)), None));
}
