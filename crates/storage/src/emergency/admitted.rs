//! Which records `emergency.log` takes: the table of 10 §2, in one place.

use intellect_core::enums::Side;
use intellect_core::event::{Event, ModeChanged, OrderCreated, OrderReplaceRequested, Record};
use intellect_core::trading_types::{
    CancelCause, Management, OrderMark, OrderPurpose, TradeSource,
};
use std::fmt;

/// Why a record is admitted: one name for each row of the table in 10 §2, in its order.
///
/// A record names its order, but not what the order is, what the owner holds and which exit was
/// decided. So the trading core brings the reason, and answers for the part of it that the record
/// cannot show. That part stands at each name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    /// The order is an entry, or a buy that was found and that the owner ends (13 §1, ADR-0058). The
    /// wish alone is enough (08, "A wanted cancel"), as it is for each row of a sell (ADR-0060).
    CancelsEntry,
    /// The quantity is within the attributable long.
    SellsWithinLong,
    /// It closes an attributable short spread leg, or the short that a late sell left.
    BuysShortBack,
    /// The engine sent the sell, and the exit that it serves is decided.
    ServesExit,
    /// The engine sent the sell, and it is above the long or came back after its end.
    EndsExcess,
    /// The protective sell no longer fits the open quantity.
    FitsProtection,
    /// The new price is lower than the price in force, and one of the four rules has decided it.
    LowersStop,
    /// The owner asked for it, and the engine sent the sell.
    OwnerCancelsSell,
    /// The buyback of the short leg is decided.
    ServesBuyback,
    /// The order is the owner's buy that closes the short a late sell left.
    CancelsOwnersBuy,
    /// The create was withdrawn.
    RefusesCreate,
    Latches,
    EngagesKillSwitch,
    MarksPlannedStop,
    /// The engine's own order was found at the broker while the journal is dead, and only memory
    /// knows it. An exit that is decided, the excess rule or the owner ends it, and that cancel comes
    /// in the same append after it (ADR-0058).
    NamesFoundOrder,
    /// Only memory knows the trade, its contracts are held already, and the record that needs it
    /// comes in the same append after it.
    NamesHeldTrade,
    OwnerTakesOver,
    /// A flatten of the owner begins to stand, or one that is recorded stands no more.
    MarksFlatten,
}

/// A record that `emergency.log` may take. `new` is the only way to one, and the emergency writer
/// takes nothing else.
#[derive(Clone, Debug, PartialEq)]
pub struct Admitted(Record);

impl Admitted {
    /// Refuses a record that cannot be what the reason says.
    pub fn new(record: Record, ground: Ground) -> Result<Self, NotAdmitted> {
        if fits(ground, &record.event) {
            Ok(Self(record))
        } else {
            Err(NotAdmitted(ground))
        }
    }

    pub fn record(&self) -> &Record {
        &self.0
    }

    pub fn is_latch(&self) -> bool {
        matches!(self.0.event, Event::ModeChanged(ModeChanged::Halted(_)))
    }

    pub(super) fn into_record(self) -> Record {
        self.0
    }
}

fn fits(ground: Ground, event: &Event) -> bool {
    match ground {
        Ground::CancelsEntry => {
            let is_of_a_sell = |cause| {
                matches!(
                    cause,
                    CancelCause::OwnerTakesOver { .. } | CancelCause::ExcessRule
                )
            };
            matches!(event, Event::OrderCancelRequested(cancel) if !is_of_a_sell(cancel.cause))
        }
        Ground::SellsWithinLong => creates(event, Side::Sell),
        Ground::BuysShortBack => creates(event, Side::Buy),
        Ground::ServesExit | Ground::FitsProtection => {
            ends_a_sell(event, ends_no_entry) || changes(event, Side::Sell, |_| true)
        }
        Ground::EndsExcess => ends_a_sell(event, |cause| {
            matches!(cause, CancelCause::ExcessRule | CancelCause::CameBack)
        }),
        // Where the venue changes no order in place, its cancel comes first (13 §3, ADR-0058).
        Ground::LowersStop => {
            ends_a_sell(event, |cause| cause == CancelCause::Replacement)
                || changes(event, Side::Sell, |mark| {
                    matches!(
                        mark,
                        OrderMark::SoftStop
                            | OrderMark::TimeStopProfitLock
                            | OrderMark::ExtensionLoss
                            | OrderMark::MaxHold
                    )
                })
        }
        Ground::OwnerCancelsSell => ends_a_sell(event, |cause| {
            matches!(
                cause,
                CancelCause::Owner | CancelCause::OwnerTakesOver { .. }
            )
        }),
        Ground::ServesBuyback => {
            cancels(event, ends_no_entry) || changes(event, Side::Buy, |_| true)
        }
        Ground::CancelsOwnersBuy => cancels(event, ends_no_entry),
        Ground::RefusesCreate => matches!(event, Event::OrderNotSent(_)),
        Ground::Latches => matches!(event, Event::ModeChanged(ModeChanged::Halted(_))),
        Ground::EngagesKillSwitch => matches!(
            event,
            Event::ModeChanged(ModeChanged::KillSwitch { engaged: true })
        ),
        Ground::MarksPlannedStop => {
            matches!(event, Event::ModeChanged(ModeChanged::PlannedStop { .. }))
        }
        Ground::NamesFoundOrder => matches!(
            event,
            Event::OrderCreated(created) if created.purpose == OrderPurpose::Unknown
        ),
        Ground::NamesHeldTrade => matches!(
            event,
            Event::TradePlanned(trade)
                if trade.continuation_of.is_some() || trade.source == TradeSource::External
        ),
        Ground::OwnerTakesOver => matches!(
            event,
            Event::AllocationChanged(change)
                if change.execution.is_none()
                    && matches!(change.management, Management::UserManaged { .. })
        ),
        Ground::MarksFlatten => matches!(event, Event::ProtectionChanged(_)),
    }
}

/// A cancel that is decided, of a buy that closes a short: no row admits its wish alone.
fn cancels(event: &Event, may: impl Fn(CancelCause) -> bool) -> bool {
    matches!(event, Event::OrderCancelRequested(cancel) if !cancel.is_wish && may(cancel.cause))
}
/// The cancel of a sell, also as the wish alone while the state of the sell does not let the cancel
/// go yet (10 §2 "A cancel that can only be wished", ADR-0060).
fn ends_a_sell(event: &Event, may: impl Fn(CancelCause) -> bool) -> bool {
    matches!(event, Event::OrderCancelRequested(cancel) if may(cancel.cause))
}

/// The other causes are those of an entry alone.
fn ends_no_entry(cause: CancelCause) -> bool {
    match cause {
        CancelCause::Owner
        | CancelCause::OwnerTakesOver { .. }
        | CancelCause::Replacement
        | CancelCause::StopLadder
        | CancelCause::ExcessRule
        | CancelCause::CameBack => true,
        CancelCause::EntryTimeout
        | CancelCause::KillSwitch
        | CancelCause::TradeWindowClosed
        | CancelCause::PlatformStopping
        | CancelCause::StrategyNotActive
        | CancelCause::EntryRemainder => false,
    }
}

/// A new order of this side that the engine made and that is no entry.
fn creates(event: &Event, side: Side) -> bool {
    matches!(
        event,
        Event::OrderCreated(OrderCreated { purpose, terms, .. })
            if !matches!(purpose, OrderPurpose::Entry | OrderPurpose::Unknown) && terms.side == side
    )
}

/// The change of an order of this side that is no entry.
fn changes(event: &Event, side: Side, may: impl Fn(OrderMark) -> bool) -> bool {
    matches!(
        event,
        Event::OrderReplaceRequested(OrderReplaceRequested { terms, mark: Some(mark), .. })
            if terms.side == side && may(*mark)
    )
}

/// The record is not what this reason admits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAdmitted(pub Ground);

impl fmt::Display for NotAdmitted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(ground) = self;
        write!(
            f,
            "the emergency log does not take this record as {ground:?}"
        )
    }
}

impl std::error::Error for NotAdmitted {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projection::testing::{self, record, trading};
    use intellect_core::event::{
        AllocationChanged, OrderCancelRequested, OrderNotSent, TradePlanned,
    };
    use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
    use intellect_core::trading_types::{HaltCause, OrderTerms};

    const GROUNDS: [Ground; 18] = [
        Ground::CancelsEntry,
        Ground::SellsWithinLong,
        Ground::BuysShortBack,
        Ground::ServesExit,
        Ground::EndsExcess,
        Ground::FitsProtection,
        Ground::LowersStop,
        Ground::OwnerCancelsSell,
        Ground::ServesBuyback,
        Ground::CancelsOwnersBuy,
        Ground::RefusesCreate,
        Ground::Latches,
        Ground::EngagesKillSwitch,
        Ground::MarksPlannedStop,
        Ground::NamesFoundOrder,
        Ground::NamesHeldTrade,
        Ground::OwnerTakesOver,
        Ground::MarksFlatten,
    ];

    /// The numbers of the rows of 10 §2, from 1, that admit this event.
    fn rows(event: &Event) -> Vec<usize> {
        let admits = |ground: &Ground| Admitted::new(record(1, event.clone()), *ground).is_ok();
        (1..)
            .zip(GROUNDS)
            .filter(|(_, ground)| admits(ground))
            .map(|(row, _)| row)
            .collect()
    }

    fn cancel(cause: CancelCause, is_wish: bool) -> Event {
        Event::OrderCancelRequested(OrderCancelRequested {
            order_id: trading::order_id(),
            cause,
            is_wish,
        })
    }

    fn terms(side: Side) -> OrderTerms {
        OrderTerms {
            side,
            ..trading::terms(4, 300)
        }
    }

    #[test]
    fn the_table_of_10_has_a_ground_for_each_row() {
        let spec = include_str!("../../../../docs/spec/data/10-storage.md");
        let (_, table) = spec.split_once("| Record | Why it is admitted |").unwrap();
        let (table, _) = table.split_once("\n\n").unwrap();
        assert_eq!(table.lines().skip(2).count(), GROUNDS.len());
    }

    /// A wish alone is admitted by the row of an entry and by each row of a sell (ADR-0060), never by
    /// the two rows of a buy that closes a short, 9 and 10.
    #[test]
    fn a_cancel_is_admitted_by_the_rows_of_its_cause_and_a_wish_by_those_of_an_entry_or_a_sell() {
        let took_over = CancelCause::OwnerTakesOver { target_pct: None };
        for (cause, expected) in [
            (CancelCause::Owner, vec![1, 4, 6, 8, 9, 10]),
            (took_over, vec![4, 6, 8, 9, 10]),
            (CancelCause::EntryTimeout, vec![1]),
            (CancelCause::KillSwitch, vec![1]),
            (CancelCause::TradeWindowClosed, vec![1]),
            (CancelCause::PlatformStopping, vec![1]),
            (CancelCause::StrategyNotActive, vec![1]),
            (CancelCause::EntryRemainder, vec![1]),
            (CancelCause::Replacement, vec![1, 4, 6, 7, 9, 10]),
            (CancelCause::StopLadder, vec![1, 4, 6, 9, 10]),
            (CancelCause::ExcessRule, vec![4, 5, 6, 9, 10]),
            // An entry can come back after its end too (08 T-FSM-312).
            (CancelCause::CameBack, vec![1, 4, 5, 6, 9, 10]),
        ] {
            assert_eq!(rows(&cancel(cause, false)), expected, "{cause}");
            let wished = expected.iter().filter(|row| **row < 9).copied();
            let wished: Vec<_> = wished.collect();
            assert_eq!(rows(&cancel(cause, true)), wished, "{cause}");
        }
    }

    #[test]
    fn no_entry_is_admitted_and_a_new_order_by_the_row_of_its_side() {
        let mark = OrderMark::HardStop;
        for (purpose, side, expected) in [
            (OrderPurpose::Entry, Side::Buy, vec![]),
            (OrderPurpose::Entry, Side::Sell, vec![]),
            (OrderPurpose::Protect(mark), Side::Sell, vec![2]),
            (OrderPurpose::Exit(mark), Side::Sell, vec![2]),
            (OrderPurpose::Exit(mark), Side::Buy, vec![3]),
            // One that the engine only found at the broker. It comes with its cancel (ADR-0058).
            (OrderPurpose::Unknown, Side::Sell, vec![15]),
            (OrderPurpose::Unknown, Side::Buy, vec![15]),
        ] {
            let created = OrderCreated {
                purpose,
                terms: terms(side),
                ..trading::created()
            };
            let event = Event::OrderCreated(created);
            assert_eq!(rows(&event), expected, "{purpose:?} {side}");
        }
    }

    #[test]
    fn a_lower_stop_has_one_of_four_marks_and_the_change_of_an_entry_is_not_admitted() {
        let change = |side, mark| {
            Event::OrderReplaceRequested(OrderReplaceRequested {
                order_id: trading::order_id(),
                terms: terms(side),
                mark,
                reservation: trading::usd(0),
                adds_exposure: Some(false),
            })
        };
        for (mark, lowers) in [
            (OrderMark::FillProtection, false),
            (OrderMark::ShieldReprice, false),
            (OrderMark::SoftStop, true),
            (OrderMark::TimeStopProfitLock, true),
            (OrderMark::ExtensionLoss, true),
            (OrderMark::HardStop, false),
            (OrderMark::MaxHold, true),
            (OrderMark::StaleSellRescue, false),
            (OrderMark::LiquidationWindow, false),
            (OrderMark::OwnerModify, false),
            (OrderMark::OwnerFlatten, false),
            (OrderMark::OwnerLimitExit, false),
        ] {
            let expected = if lowers { vec![4, 6, 7] } else { vec![4, 6] };
            assert_eq!(rows(&change(Side::Sell, Some(mark))), expected, "{mark}");
            assert_eq!(rows(&change(Side::Buy, Some(mark))), [9], "{mark}");
        }
        for side in [Side::Buy, Side::Sell] {
            assert_eq!(rows(&change(side, None)), [0; 0]);
        }
    }

    #[test]
    fn a_trade_is_admitted_when_its_contracts_are_held_already() {
        let planned = trading::planned();
        let continued = TradePlanned {
            continuation_of: Some(planned.trade_id),
            ..planned.clone()
        };
        let external = trading::external(planned.trade_id);
        assert_eq!(rows(&Event::TradePlanned(planned)), [0; 0]);
        assert_eq!(rows(&Event::TradePlanned(continued)), [16]);
        assert_eq!(rows(&Event::TradePlanned(external)), [16]);
    }

    #[test]
    fn a_position_is_admitted_when_the_owner_takes_it_over() {
        let changed = |management, execution| {
            Event::AllocationChanged(AllocationChanged {
                management,
                execution,
                ..trading::holds(4, None, vec![])
            })
        };
        let taken_over = Management::UserManaged { target_pct: None };
        assert_eq!(rows(&changed(taken_over, None)), [17]);
        let of_a_fill = Some(trading::exec("E1", 1));
        assert_eq!(rows(&changed(taken_over, of_a_fill)), [0; 0]);
        let handed_back = trading::planned().management;
        assert_eq!(rows(&changed(handed_back, None)), [0; 0]);
        assert_eq!(rows(&changed(Management::Unresolved, None)), [0; 0]);
    }

    #[test]
    fn nothing_else_is_admitted() {
        let evidence = [("kind", EvidenceValue::Text("order".to_owned()))];
        let refusal = Event::OrderNotSent(OrderNotSent {
            order_id: trading::order_id(),
            reason: Reason::new(ReasonCode::UnknownId, evidence),
        });
        let mark = ModeChanged::PlannedStop {
            positions: vec![],
            orders: vec![],
        };
        let latch = ModeChanged::Halted(HaltCause::EngineHeartbeatAge);
        assert_eq!(rows(&refusal), [11]);
        assert_eq!(rows(&Event::ModeChanged(latch)), [12]);
        let kill_switch = |engaged| Event::ModeChanged(ModeChanged::KillSwitch { engaged });
        assert_eq!(rows(&kill_switch(true)), [13]);
        assert_eq!(rows(&kill_switch(false)), [0; 0]);
        assert_eq!(rows(&Event::ModeChanged(mark)), [14]);
        assert_eq!(rows(&Event::ModeChanged(ModeChanged::Resume)), [0; 0]);
        // One of every other kind. Four of them have a row.
        for event in testing::examples() {
            let expected = match &event {
                Event::ModeChanged(ModeChanged::Halted(_)) => vec![12],
                Event::ProtectionChanged(_) => vec![18],
                _ => vec![],
            };
            assert_eq!(rows(&event), expected, "{event:?}");
        }
        let error = Admitted::new(record(1, refusal), Ground::Latches).unwrap_err();
        let message = "the emergency log does not take this record as Latches";
        assert_eq!(error.to_string(), message);
    }
}
