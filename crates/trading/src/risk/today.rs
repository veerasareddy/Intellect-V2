//! The loss counted today (30 §4), for the rails and for the pages. It is worked out here alone.

use super::approve::{Held, Seat, Sources, held};
use crate::account::{OpenLot, Realized};
use intellect_core::calendar::SessionDate;
use intellect_core::contract::Holding;
use intellect_core::enums::{Book, Environment};
use intellect_core::num::{CurrencyCode, Money, Px};
use intellect_core::scope::AccountRef;
use intellect_core::time::TsNs;

/// The loss of the accounts of one environment, or of its Dry Run book. Neither offsets the other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LossToday {
    pub environment: Environment,
    pub is_dry: bool,
    /// Over all of them. `None` when nobody can say it.
    pub loss: Option<Money>,
    /// By the account whose limit it is held against.
    pub accounts: Vec<(AccountRef, Option<Money>)>,
}

/// Those of every environment that has an account.
pub fn losses_today(seats: &[Seat], now: TsNs, sources: &Sources) -> Vec<LossToday> {
    let all = held(seats, sources);
    let counting = Counting { now, sources };
    let mut losses = Vec::new();
    for environment in [Environment::Live, Environment::Paper] {
        for is_dry in [false, true] {
            let is_in = |it: &&Held<'_>| {
                let seat = it.seat;
                (seat.book == Book::Dry) == is_dry && seat.capital.environment() == environment
            };
            let own = || all.iter().filter(is_in);
            if own().next().is_none() {
                continue;
            }
            let of_one = |it: &Held<'_>| {
                let account = it.seat.capital.clone();
                let same = own().filter(|other| other.seat.capital == account);
                let loss = counting.loss(same);
                (account, loss)
            };
            losses.push(LossToday {
                environment,
                is_dry,
                loss: counting.loss(own()),
                accounts: own().map(of_one).collect(),
            });
        }
    }
    losses
}

/// What the loss is worked out with.
pub(super) struct Counting<'a> {
    pub(super) now: TsNs,
    pub(super) sources: &'a Sources<'a>,
}

impl Counting<'_> {
    /// Of these accounts together. `None` when nobody can say it.
    pub(super) fn loss<'h>(&self, accounts: impl Iterator<Item = &'h Held<'h>>) -> Option<Money> {
        let today = (self.sources.day)(self.now)?;
        let mut counted: i128 = 0;
        for it in accounts {
            let account = it.seat.account.named();
            // The lots of a trade stand together. It holds one thing: delivered shares are a trade
            // of their own.
            let lots = it.at_risk.open.chunk_by(|a, b| a.trade_id == b.trade_id);
            for position in lots {
                counted = counted.checked_add(self.open_loss(position, account, today)?)?;
            }
            for closing in &it.at_risk.realized {
                if self.day_of(closing)? == today {
                    counted = counted.checked_sub(closing.result?.micros())?;
                }
            }
        }
        Some(Money::from_micros(counted.max(0), CurrencyCode::Usd))
    }

    /// The end at an expiry belongs to that day, whenever it is reported.
    fn day_of(&self, closing: &Realized) -> Option<SessionDate> {
        closing.expiry.or_else(|| (self.sources.day)(closing.ts))
    }

    /// What a position would lose now. A gain is none.
    fn open_loss(
        &self,
        lots: &[OpenLot],
        account: &AccountRef,
        today: SessionDate,
    ) -> Option<i128> {
        let mut loss: i128 = 0;
        for lot in lots {
            let price = (self.sources.price)(account, &lot.holding);
            let worth = match &lot.holding {
                // It waits for its settlement and belongs to an earlier day.
                Holding::Contract(contract) if contract.expiry() < today => return Some(0),
                // Nobody says what it takes to buy it back.
                Holding::Contract(_) if lot.qty.get() < 0 => return None,
                Holding::Contract(_) => {
                    let has_a_price = lot.last_trade.is_none_or(|end| self.now.0 < end.0);
                    // Without one the whole cost counts.
                    let price = price.filter(|_| has_a_price);
                    lot.worth(price.unwrap_or(Px::from_micros(0)))?
                }
                Holding::DeliveredStock(_) => lot.worth(price?)?,
            };
            let paid = lot.paid?.checked_add(lot.fees?).ok()?;
            loss = loss.checked_add(paid.checked_sub(worth).ok()?.micros())?;
        }
        Some(loss.max(0))
    }
}
