//! What a trade that holds nothing any more came to: the figures of its receipt (09 §3, §4, §7).

use super::ledger::{Allocation, Amount, Closing, WorkedOut, average_price, times};
use intellect_core::num::{Pct, Px};
use intellect_core::time::TsNs;
use intellect_core::trading_types::{Lot, ReceiptFigures, ReceiptLot, ReceiptReturn};

/// The figures of a single-leg trade: what it bought is its entry, and what it sold is its exit.
/// When the venue has taken every execution back, there are no such prices, and the fees are the
/// loss. `None` while the money of an execution is not in the books.
pub(super) fn figures(allocation: &Allocation) -> Option<ReceiptFigures> {
    let WorkedOut {
        lots,
        closings,
        is_booked: true,
        ..
    } = allocation.work_out()
    else {
        return None;
    };
    let money = |amount| allocation.money(amount);
    let bought = || allocation.fills().filter(|(qty, ..)| *qty > 0);
    let sold = || allocation.fills().filter(|(qty, ..)| *qty < 0);
    let value = |fills: &mut dyn Iterator<Item = (i64, Px, TsNs)>| {
        allocation.at_multiplier(fills.map(|(qty, px, _)| times(qty, px)).sum())
    };
    let premium = value(&mut bought());
    let gross = -value(&mut allocation.fills());
    let (fees, fees_estimated) = allocation.fees();
    let net = gross - fees;
    let (first, last) = allocation.span()?;
    let first_entry_ts = bought().next().map_or(first, |(_, _, ts)| ts);
    let last_exit_ts = sold().last().map_or(last, |(_, _, ts)| ts);
    let lots = lots
        .iter()
        .map(|lot| receipt_lot(allocation, lot, &closings));
    Some(ReceiptFigures {
        lots: lots.collect::<Option<_>>()?,
        entry_vwap: average_price(bought().map(|(qty, px, _)| (qty, px))),
        exit_vwap: average_price(sold().map(|(qty, px, _)| (qty, px))),
        gross: money(gross),
        fees: money(fees),
        fees_estimated: money(fees_estimated),
        net: money(net),
        returns: ReceiptReturn::OnPremium {
            premium: money(premium),
            net_pct: part_of(premium, net),
            gross_pct: part_of(premium, gross),
        },
        first_entry_ts,
        last_exit_ts,
        cycle_hold_s: seconds(first_entry_ts, last_exit_ts),
    })
}

/// `None` while a part of the lot is open.
fn receipt_lot(allocation: &Allocation, lot: &Lot, closings: &[Closing]) -> Option<ReceiptLot> {
    let own = || closings.iter().filter(|it| it.opened_by == lot.opened_by);
    let realized = own().map(|it| it.realized).sum();
    Some(ReceiptLot {
        opened_by: lot.opened_by.clone(),
        closed_by: own().map(|it| it.closed_by.clone()).collect(),
        qty: lot.qty_open,
        cost: lot.cost?,
        exit_vwap: average_price(own().map(|it| (it.qty, it.px)))?,
        realized: allocation.money(allocation.at_multiplier(realized)),
        hold_s: seconds(lot.opened_ts, own().next_back()?.ts),
    })
}

/// Whole seconds, whichever comes first: the venue can have a sell before its buy.
const fn seconds(from: TsNs, to: TsNs) -> u64 {
    to.0.abs_diff(from.0) / 1_000_000_000
}

/// The result as a part of the premium, to a hundredth of a percent and half away from zero. It is
/// worked out from the two amounts, and nothing rounds it again (09 §3).
fn part_of(premium: Amount, result: Amount) -> Option<Pct> {
    let doubled = 2 * 10_000 * result.abs() + premium;
    let hundredths = doubled.checked_div(2 * premium)? * result.signum();
    i64::try_from(hundredths * 100).ok().map(Pct::from_micros)
}
