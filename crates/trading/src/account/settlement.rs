//! What becomes of a position at the expiry of its contract (09 §5a). Only the broker says it, and
//! it says it of a contract and never of a trade. So its reports wait until they fit what the
//! trades hold of the contract together (ADR-0051).

use super::ledger::Ledger;
use intellect_core::contract::{
    ContractId, Deliverable, ExposureKey, Holding, OptionSeries, Right,
};
use intellect_core::fees::FeeSchedule;
use intellect_core::id::{EventId, TradeId};
use intellect_core::num::{Money, Px, Qty};
use intellect_core::scope::ExecKey;
use intellect_core::time::TsNs;
use intellect_core::trading_types::{
    Delivery, ExpiryOutcome, ExpiryReport, SettlementPrice, SettlementSource,
};
use std::slice;

/// What the broker has said about a position that ended.
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub(super) struct Outcome {
    pub(super) report: ExpiryReport,
    pub(super) ts: TsNs,
    /// The record of the report. What is booked later follows from it.
    pub(super) record: EventId,
}

/// At what a position is closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ending {
    /// For one share of each contract. Below zero when shares were delivered out of the money.
    pub(super) value: Px,
    /// The settlement price that the value comes from. `None` when it needs none.
    pub(super) underlying: Option<SettlementPrice>,
    pub(super) shares: Option<Shares>,
}

/// The two prices of the shares that a contract delivers. Both are minus for a put, whose holder
/// gives the shares, so the price less the strike is the value of either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shares {
    pub(super) strike: Px,
    pub(super) price: Px,
}

/// So much of an outcome belongs to this trade: plus of a long position, minus of a short one.
#[derive(Clone, Debug)]
pub(super) struct Part {
    pub(super) trade_id: TradeId,
    pub(super) outcome: Outcome,
    pub(super) ending: Ending,
    pub(super) qty: i64,
}

impl Outcome {
    pub(super) fn new(report: ExpiryReport, heard: TsNs, record: EventId) -> Self {
        Self {
            ts: report.venue_ts.unwrap_or(heard),
            report,
            record,
        }
    }

    /// `None` when the venue's name of the contract belongs to none that the engine knows.
    pub(super) fn exposure(&self) -> Option<ExposureKey> {
        exposure_of(&self.report)
    }
}

pub(super) fn exposure_of(report: &ExpiryReport) -> Option<ExposureKey> {
    Some(ExposureKey {
        account: report.key.account().clone(),
        holding: report.contract.holding.clone()?,
    })
}

impl Ending {
    const WORTHLESS: Self = Self {
        value: Px::from_micros(0),
        underlying: None,
        shares: None,
    };

    /// `None` while the settlement price is not known, and when the report contradicts itself or
    /// its contract. Then nobody knows the value, and none is made up.
    pub(super) fn of(
        report: &ExpiryReport,
        series: &OptionSeries,
        official_close: Option<Px>,
    ) -> Option<Self> {
        let Some(Holding::Contract(contract)) = &report.contract.holding else {
            return None;
        };
        let of_shares = matches!(series.deliverable, Deliverable::Shares(_));
        let contracts = i128::from(report.qty.get()) * i128::from(series.multiplier.get());
        // What is received for one share.
        let (delivery, ending, received) = match report.outcome {
            ExpiryOutcome::Worthless => return Some(Self::WORTHLESS),
            ExpiryOutcome::CashSettled(delivery) if !of_shares => {
                let ending = Self::in_cash(delivery, contract, contracts)?;
                (delivery, ending, ending.value)
            }
            ExpiryOutcome::Exercised(delivery) if of_shares && contracts > 0 => {
                let (ending, received) = Self::in_shares(delivery, contract, official_close)?;
                (delivery, ending, received)
            }
            ExpiryOutcome::Assigned(delivery) if of_shares && contracts < 0 => {
                let (ending, received) = Self::in_shares(delivery, contract, official_close)?;
                (delivery, ending, received)
            }
            _ => return None,
        };
        let cash = i128::from(received.micros()) * contracts;
        let is_a_price = |it: SettlementPrice| it.price.micros() > 0;
        let is_consistent = delivery.cash == Money::from_micros(cash, series.currency)
            && ending.underlying.is_none_or(is_a_price);
        is_consistent.then_some(ending)
    }

    fn in_cash(delivery: Delivery, contract: &ContractId, contracts: i128) -> Option<Self> {
        let underlying = reported(delivery);
        let value = match underlying {
            Some(underlying) => {
                let above = of_right(contract, underlying.price)?;
                above.checked_sub(of_right(contract, contract.strike())?)
            }
            // The cash alone says it. When it is no whole number for a share, it does not come out.
            None => {
                let value = delivery.cash.micros().checked_div(contracts)?;
                Ok(Px::from_micros(i64::try_from(value).ok()?))
            }
        };
        Some(Self {
            value: value.ok()?.max(Px::from_micros(0)),
            underlying,
            shares: None,
        })
    }

    /// With what is received for one share: the strike, less than zero when it is paid.
    fn in_shares(
        delivery: Delivery,
        contract: &ContractId,
        official_close: Option<Px>,
    ) -> Option<(Self, Px)> {
        let at_close = || {
            official_close.map(|price| SettlementPrice {
                price,
                source: SettlementSource::OfficialClose,
            })
        };
        let underlying = reported(delivery).or_else(at_close)?;
        let shares = Shares {
            strike: of_right(contract, contract.strike())?,
            price: of_right(contract, underlying.price)?,
        };
        let ending = Self {
            value: shares.price.checked_sub(shares.strike).ok()?,
            underlying: Some(underlying),
            shares: Some(shares),
        };
        Some((ending, shares.strike.checked_neg().ok()?))
    }

    /// The value, with the source of the price behind it.
    pub(super) fn closed_at(&self) -> SettlementPrice {
        let source = self.underlying.map(|price| price.source);
        SettlementPrice {
            price: self.value,
            source: source.unwrap_or(SettlementSource::BrokerReport),
        }
    }

    /// What the broker takes for it by its fee table.
    pub(super) const fn fee(&self, schedule: &FeeSchedule) -> Money {
        if self.value.micros() == 0 && self.shares.is_none() {
            Money::from_micros(0, schedule.exercise.currency())
        } else {
            schedule.exercise
        }
    }
}

fn reported(delivery: Delivery) -> Option<SettlementPrice> {
    delivery.settlement_px.map(|price| SettlementPrice {
        price,
        source: SettlementSource::BrokerReport,
    })
}

/// A price of the underlying as the holder of the contract sees it: minus for a put.
fn of_right(contract: &ContractId, price: Px) -> Option<Px> {
    match contract.right() {
        Right::Call => Some(price),
        Right::Put => price.checked_neg().ok(),
    }
}

/// What the reports about one contract come to.
pub(super) struct Judged {
    /// What can be booked now.
    pub(super) parts: Vec<Part>,
    /// How many contracts have ended by the reports that wait, when the trades hold another number.
    pub(super) differs: Option<Qty>,
}

/// An outcome that is not booked, or not all of it.
#[derive(Clone, Copy)]
struct Open<'a> {
    outcome: &'a Outcome,
    ending: Option<Ending>,
    /// What no trade has of it.
    qty: i64,
}

/// Judges the outcomes of a contract that are not booked yet, the long side and the short one each
/// by itself.
pub(super) fn judge(
    exposure: &ExposureKey,
    ledger: &Ledger,
    series: &OptionSeries,
    official_close: Option<Px>,
) -> Judged {
    let mut parts = Vec::new();
    let mut open = Vec::new();
    for outcome in ledger.outcomes() {
        if outcome.exposure().as_ref() != Some(exposure) {
            continue;
        }
        let ending = Ending::of(&outcome.report, series, official_close);
        if ledger.is_nothing(&outcome.report) {
            continue;
        }
        let booked = ledger.ended_by(&outcome.report.key);
        let ended: i64 = booked.iter().map(|(_, qty)| qty).sum();
        if booked.is_empty() || ended != outcome.report.qty.get() {
            open.push(Open {
                outcome,
                ending,
                qty: ledger.left_of(&outcome.report),
            });
            continue;
        }
        // It corrects the price of what is booked, and takes nothing from anybody.
        let ending = ending.into_iter();
        parts.extend(ending.flat_map(|ending| {
            let part = move |(trade_id, qty): &(TradeId, i64)| Part {
                trade_id: *trade_id,
                outcome: outcome.clone(),
                ending,
                qty: *qty,
            };
            booked.iter().map(part)
        }));
    }
    let mut fits = true;
    // One of nothing takes back what is booked, and nobody can say of whom.
    for side in [1, -1, 0] {
        let is_of_side = |qty: i64| qty.signum() == side;
        let mut holders = ledger.holders(exposure);
        holders.retain(|(_, qty)| is_of_side(*qty));
        let mut ended = open.clone();
        ended.retain(|it| is_of_side(it.qty));
        if !ended.is_empty() {
            let divided = divide(&holders, &ended);
            fits &= divided.is_some() && side != 0;
            parts.extend(divided.unwrap_or_default());
        }
    }
    if !ledger.can_end(&parts) {
        parts.clear();
    }
    let ended = open.iter().map(|it| it.qty);
    let ended = Qty::new(ended.fold(0, i64::saturating_add));
    Judged {
        parts,
        differs: (!fits).then_some(ended),
    }
}

/// The part of this outcome that a trade gets because the owner says that it was its: no more than
/// it holds and than is left. `None` while the outcomes do not fit what the trades hold, or the
/// value of this one is not known: then nothing is booked, whoever says it (ADR-0051, point 6).
pub(super) fn named(
    (key, trade_id): (&ExecKey, TradeId),
    exposure: &ExposureKey,
    ledger: &Ledger,
    series: &OptionSeries,
    official_close: Option<Px>,
) -> Option<Part> {
    let judged = judge(exposure, ledger, series, official_close);
    if judged.differs.is_some() {
        return None;
    }
    let mut outcomes = ledger.outcomes().iter();
    let outcome = outcomes.find(|it| it.report.key == *key)?;
    if outcome.exposure().as_ref() != Some(exposure) {
        return None;
    }
    let mut holders = ledger.holders(exposure).into_iter();
    let (_, held) = holders.find(|(holder, _)| *holder == trade_id)?;
    let left = ledger.left_of(&outcome.report);
    if held.signum() != left.signum() {
        return None;
    }
    let part = Part {
        trade_id,
        outcome: outcome.clone(),
        ending: Ending::of(&outcome.report, series, official_close)?,
        qty: left.signum() * left.abs().min(held.abs()),
    };
    ledger.can_end(slice::from_ref(&part)).then_some(part)
}

/// Divides the outcomes of one side among the trades that hold it: each closes its own quantity at
/// the same price. `None` when the quantities differ. Nobody has a part while a value is not known,
/// or while several trades hold the contract and it did not end alike for all: then only the owner
/// can say whose which is (ADR-0051).
fn divide(holders: &[(TradeId, i64)], outcomes: &[Open<'_>]) -> Option<Vec<Part>> {
    let held: i64 = holders.iter().map(|(_, qty)| qty).sum();
    let ended = outcomes.iter().map(|it| it.qty);
    if ended.fold(0, i64::saturating_add) != held {
        return None;
    }
    let mut parts = Vec::new();
    let first = outcomes.first().and_then(|it| it.ending);
    if holders.len() > 1 && outcomes.iter().any(|it| it.ending != first) {
        return Some(parts);
    }
    let mut holders = holders.to_vec();
    for it in outcomes {
        let Some(ending) = it.ending else {
            return Some(Vec::new());
        };
        let mut left = it.qty;
        for (trade_id, holds) in &mut holders {
            let qty = left.signum() * left.abs().min(holds.abs());
            if qty == 0 {
                continue;
            }
            left -= qty;
            *holds -= qty;
            parts.push(Part {
                trade_id: *trade_id,
                outcome: it.outcome.clone(),
                ending,
                qty,
            });
        }
    }
    Some(parts)
}
