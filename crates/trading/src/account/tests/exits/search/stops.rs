//! Scenario 88, `HARD_STOP_FROM_EVERY_PROTECTION_STATE` (26 §3): the hard stop is breached in each
//! state of the protection machine with quantity open and a policy that keeps the shields. The
//! ladder starts in each; every sell that can still fill is confirmed dead first; with none, RUNG0
//! leaves in the same decision (REQ-PRT-007, REQ-PRT-011, REQ-PRT-018).
//!
//! A search goes through the states that a trade reaches, and in each of them the stop is breached
//! on a copy. The run judges the step as it judges every other.
use super::super::choose::{RARE, Rare};
use super::*;
use std::collections::BTreeSet;

/// Each state of the protection machine (08 §Protection).
const EVERY: [&str; 8] = [
    "Obligated",
    "Placing",
    "Covered",
    "Gap",
    "Replacing",
    "OverlapDetected",
    "SlowRetry",
    "CannotPlace",
];

#[test]
fn scenario_88_a_hard_stop_starts_the_ladder_from_every_protection_state() {
    let mut rare = [false; RARE];
    for it in [Rare::Rejected, Rare::Rests, Rare::VenueCancel] {
        rare[it as usize] = true;
    }
    let start = Start {
        held: 1,
        further: 1,
        two: false,
        manual: false,
        in_place: false,
        orders: false,
        holds: false,
    };
    let row = Row {
        start,
        rare,
        cut: None,
    };
    let mut seen = BTreeSet::new();
    search(&row, &mut |node| {
        if let Some(state) = node.stops_from() {
            seen.insert(state);
        }
        seen.len() < EVERY.len()
    });
    assert_eq!(seen, BTreeSet::from(EVERY.map(str::to_owned)));
}

impl Run {
    /// Breaches the hard stop on a copy, at a fresh bid above it, where nothing else is in its way: the
    /// venue is there, records are durable, something is held, the engine keeps the shields and no
    /// exit runs. Gives the state of the protection that it started from.
    fn stops_from(&self) -> Option<String> {
        let mut copy = self.copy(3);
        let now = TsNs(START + copy.desk.now);
        let contract = CONTRACT.parse().unwrap();
        // Above the hard stop of the shield that the trade has (13 §4), so that the quote decides
        // nothing.
        let quote = bid_of(110, Some(now), now);
        copy.does(What::Quote { contract, quote });
        let account = &copy.desk.account;
        let share = account.trades.ledger.get(self.trade)?;
        let runs = account
            .exit(self.trade)
            .is_some_and(|it| it.state() != LadderState::Done);
        let is_free = copy.desk.connected && copy.desk.can_record && !copy.desk.only_less_risk;
        let keeps = matches!(share.management, Management::SystemManaged { .. });
        if runs || !is_free || !keeps || share.held() <= 0 {
            return None;
        }
        let protection = copy
            .desk
            .journal
            .iter()
            .rev()
            .find_map(|it| match &it.event {
                Event::ProtectionChanged(it) if it.allocation.trade_id == self.trade => {
                    Some(&it.state)
                }
                _ => None,
            });
        let state = short(format!("{:?}", protection?));
        let is_its = |it: &&Order| it.created().trade_id == self.trade;
        // One whose command has not left ends at once, NOT_SENT.
        let was_sent = |it: &&Order| it.state() != OrderState::Created;
        let mut sent = account.orders.sells().filter(is_its).filter(was_sent);
        let can_fill = sent.any(|it| it.open_qty() > 0);
        drop(sent);
        let made = copy.made.clone();
        copy.does(What::StopExit {
            trade_id: self.trade,
            stop: StopExit::HardStop,
            record: None,
        });
        let created = copy.made.keys().filter(|it| !made.contains_key(it));
        let mut created = created.filter_map(|it| copy.desk.account.order(*it));
        let rung =
            created.any(|it| it.created().purpose == OrderPurpose::Exit(OrderMark::HardStop));
        // From CLEARING the exit can be HELD at once, when nothing can go (T-FSM-280). Its cause is
        // judged by the run.
        let starts = match copy.state() {
            Some(LadderState::Clearing {
                next: LadderStep::Rung0,
            }) => can_fill && !rung,
            Some(LadderState::At(LadderStep::Rung0)) => !can_fill && rung,
            Some(LadderState::Held {
                next: LadderStep::Rung0,
                ..
            }) => !rung,
            _ => false,
        };
        assert!(
            starts,
            "from {state}, {can_fill}, {rung}: {:?}",
            copy.state()
        );
        Some(state)
    }
}
