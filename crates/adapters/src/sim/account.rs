//! What the simulated account holds, and its two amounts of money. Its equity is the capital of the
//! run and the net results that were realized in it, and nothing of what is still open (30 §3).

use intellect_core::contract::{ContractId, Deliverable, Holding, OptionSeries, Right};
use intellect_core::enums::Side;
use intellect_core::fees::Fill;
use intellect_core::num::{Money, Multiplier, NumError, Px, Qty};
use intellect_core::trading_types::{Delivery, ExpiryOutcome};
use std::collections::VecDeque;

#[derive(Clone, Debug)]
pub(super) struct Account {
    /// The capital and what was paid and received since.
    cash: Money,
    /// The capital, the results of what was closed, and every fee.
    equity: Money,
    /// In the order in which they were opened, so that every run reports them alike.
    positions: Vec<Position>,
    /// Everything that was held in this run, in the same order, whether it still is or not.
    ever_held: Vec<Holding>,
}

#[derive(Clone, Debug)]
pub(super) struct Position {
    pub holding: Holding,
    lots: VecDeque<Lot>,
}

/// Bought contracts have a plus, sold ones a minus.
#[derive(Clone, Copy, Debug)]
struct Lot {
    qty: i64,
    px: Px,
}

impl Account {
    pub const fn new(capital: Money) -> Self {
        Self {
            cash: capital,
            equity: capital,
            positions: Vec::new(),
            ever_held: Vec::new(),
        }
    }

    pub const fn cash(&self) -> Money {
        self.cash
    }

    pub const fn equity(&self) -> Money {
        self.equity
    }

    pub fn positions(&self) -> &[Position] {
        &self.positions
    }

    /// What an answer about the positions names. One that it leaves out is not known to be closed
    /// (09 §5), so what was closed is named too.
    pub fn ever_held(&self) -> &[Holding] {
        &self.ever_held
    }

    /// What is held of it, plus when it was bought.
    pub fn qty(&self, holding: &Holding) -> i64 {
        self.position(holding).map_or(0, |held| held.qty().get())
    }

    pub fn position(&self, holding: &Holding) -> Option<&Position> {
        self.positions.iter().find(|held| held.holding == *holding)
    }

    /// Books an execution. What it closes leaves in the order in which it came (09 §2). After an
    /// error everything is as it was.
    pub fn trade(
        &mut self,
        holding: &Holding,
        multiplier: Multiplier,
        side: Side,
        fill: Fill,
    ) -> Result<(), NumError> {
        let bought = match side {
            Side::Buy => fill.qty.get(),
            Side::Sell => fill.qty.checked_neg()?.get(),
        };
        let value = |qty: i64, px: i128| {
            let micros = px.checked_mul(qty.into());
            let micros = micros.and_then(|micros| micros.checked_mul(multiplier.get().into()));
            let micros = micros.ok_or(NumError::OutOfRange)?;
            Ok(Money::from_micros(micros, self.cash.currency()))
        };
        let paid = value(bought, fill.px.micros().into())?;
        let cash = self.cash.checked_sub(paid)?;
        let mut equity = self.equity;
        let held = self.position(holding);
        let mut lots = held.map_or_else(VecDeque::new, |held| held.lots.clone());
        let mut left = bought;
        while let Some(lot) = lots.front_mut() {
            if lot.qty.signum() != -left.signum() {
                break;
            }
            let closed = lot.qty.signum() * lot.qty.abs().min(left.abs());
            let gain = i128::from(fill.px.micros()) - i128::from(lot.px.micros());
            equity = equity.checked_add(value(closed, gain)?)?;
            lot.qty -= closed;
            left += closed;
            if lot.qty == 0 {
                lots.pop_front();
            }
        }
        if left != 0 {
            lots.push_back(Lot {
                qty: left,
                px: fill.px,
            });
        }
        (self.cash, self.equity) = (cash, equity);
        if !self.ever_held.contains(holding) {
            self.ever_held.push(holding.clone());
        }
        let mut positions = self.positions.iter_mut();
        match positions.find(|held| held.holding == *holding) {
            Some(held) => held.lots = lots,
            None => self.positions.push(Position {
                holding: holding.clone(),
                lots,
            }),
        }
        self.positions.retain(|held| !held.lots.is_empty());
        Ok(())
    }

    pub fn charge(&mut self, fee: Money) -> Result<(), NumError> {
        let cash = self.cash.checked_sub(fee)?;
        self.equity = self.equity.checked_sub(fee)?;
        self.cash = cash;
        Ok(())
    }

    /// Ends a position at the settlement price of its underlying (09 §5a). The option goes at its
    /// value and the shares come at that price, so the cash of the two together moves at the
    /// strike. After an error the account is no longer to be used.
    pub fn expire(
        &mut self,
        contract: &ContractId,
        series: &OptionSeries,
        price: Px,
    ) -> Result<ExpiryOutcome, NumError> {
        let holding = Holding::Contract(contract.clone());
        let held = self.qty(&holding);
        let above_the_strike = price.checked_sub(contract.strike())?;
        let value = match contract.right() {
            Right::Call => above_the_strike,
            Right::Put => above_the_strike.checked_neg()?,
        };
        let value = value.max(Px::from_micros(0));
        let before = self.cash;
        let qty = Qty::new(held.checked_abs().ok_or(NumError::OutOfRange)?);
        let closing = if held > 0 { Side::Sell } else { Side::Buy };
        self.trade(
            &holding,
            series.multiplier,
            closing,
            Fill { qty, px: value },
        )?;
        if value.micros() == 0 {
            return Ok(ExpiryOutcome::Worthless);
        }
        if let Deliverable::Shares(each) = series.deliverable {
            let shares = qty.get().checked_mul(each.get().into());
            let shares = Fill {
                qty: Qty::new(shares.ok_or(NumError::OutOfRange)?),
                px: price,
            };
            let side = if (held > 0) == (contract.right() == Right::Call) {
                Side::Buy
            } else {
                Side::Sell
            };
            let stock = Holding::DeliveredStock(series.underlying);
            self.trade(&stock, Multiplier::new(1), side, shares)?;
        }
        let delivery = Delivery {
            cash: self.cash.checked_sub(before)?,
            settlement_px: Some(price),
        };
        Ok(match series.deliverable {
            Deliverable::Cash => ExpiryOutcome::CashSettled(delivery),
            Deliverable::Shares(_) if held > 0 => ExpiryOutcome::Exercised(delivery),
            Deliverable::Shares(_) => ExpiryOutcome::Assigned(delivery),
        })
    }
}

impl Position {
    pub fn qty(&self) -> Qty {
        Qty::new(self.lots.iter().map(|lot| lot.qty).sum())
    }

    /// The mean price of its lots, rounded down to a millionth.
    pub fn cost(&self) -> Option<Px> {
        let paid = |lot: &Lot| i128::from(lot.px.micros()) * i128::from(lot.qty);
        let paid: i128 = self.lots.iter().map(paid).sum();
        let mean = paid.checked_div(self.qty().get().into())?;
        i64::try_from(mean).ok().map(Px::from_micros)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::enums::Side::{Buy, Sell};
    use intellect_core::num::CurrencyCode;

    const HUNDRED: Multiplier = Multiplier::new(100);

    fn px(text: &str) -> Px {
        text.parse().unwrap()
    }

    fn usd(text: &str) -> Money {
        Money::parse(text, "USD").unwrap()
    }

    fn call() -> Holding {
        Holding::Contract("SPXW:SPX:20261224:5900:C".parse().unwrap())
    }

    fn put() -> Holding {
        Holding::Contract("SPXW:SPX:20261224:5900:P".parse().unwrap())
    }

    fn account() -> Account {
        Account::new(usd("10000.00"))
    }

    fn trade(account: &mut Account, holding: &Holding, side: Side, qty: i64, price: &str) {
        let fill = Fill {
            qty: Qty::new(qty),
            px: px(price),
        };
        account.trade(holding, HUNDRED, side, fill).unwrap();
    }

    #[track_caller]
    fn is(account: &Account, cash: &str, equity: &str) {
        assert_eq!(account.cash(), usd(cash));
        assert_eq!(account.equity(), usd(equity));
    }

    #[test]
    fn a_purchase_costs_cash_and_no_equity_until_it_is_sold() {
        let mut account = account();
        is(&account, "10000.00", "10000.00");
        trade(&mut account, &call(), Buy, 3, "4.00");
        is(&account, "8800.00", "10000.00");
        assert_eq!(account.qty(&call()), 3);
        trade(&mut account, &call(), Sell, 2, "4.50");
        is(&account, "9700.00", "10100.00");
        trade(&mut account, &call(), Sell, 1, "3.00");
        is(&account, "10000.00", "10000.00");
        assert_eq!(account.qty(&call()), 0);
        // Nothing is left of it, not even a line with a zero.
        assert!(account.positions().is_empty());
    }

    #[test]
    fn what_came_first_is_closed_first() {
        let mut account = account();
        trade(&mut account, &call(), Buy, 2, "4.00");
        trade(&mut account, &call(), Buy, 2, "5.00");
        trade(&mut account, &call(), Sell, 3, "6.00");
        // 2 × 2.00 and 1 × 1.00, times 100.
        is(&account, "10000.00", "10500.00");
        let left = &account.positions()[0];
        assert_eq!((left.qty(), left.cost()), (Qty::new(1), Some(px("5.00"))));
    }

    #[test]
    fn a_sale_beyond_the_position_is_short_and_a_purchase_closes_it() {
        let mut account = account();
        trade(&mut account, &call(), Buy, 1, "4.00");
        trade(&mut account, &call(), Sell, 3, "5.00");
        is(&account, "11100.00", "10100.00");
        assert_eq!(account.qty(&call()), -2);
        assert_eq!(account.positions()[0].qty(), Qty::new(-2));
        trade(&mut account, &call(), Buy, 3, "4.50");
        // 2 × 0.50, and one that is open now.
        is(&account, "9750.00", "10200.00");
        assert_eq!(account.qty(&call()), 1);
        assert_eq!(account.positions()[0].cost(), Some(px("4.50")));
    }

    #[test]
    fn a_fee_is_a_loss_at_once() {
        let mut account = account();
        account.charge(usd("1.30")).unwrap();
        is(&account, "9998.70", "9998.70");
    }

    #[test]
    fn every_holding_has_its_own_lots_and_the_order_in_which_it_came() {
        let mut account = account();
        trade(&mut account, &put(), Buy, 1, "1.00");
        trade(&mut account, &call(), Buy, 2, "2.00");
        trade(&mut account, &put(), Buy, 3, "2.00");
        assert_eq!((account.qty(&put()), account.qty(&call())), (4, 2));
        let holdings: Vec<_> = account.positions().iter().map(|p| &p.holding).collect();
        assert_eq!(holdings, [&put(), &call()]);
        // (1 × 1.00 + 3 × 2.00) ÷ 4.
        assert_eq!(account.positions()[0].cost(), Some(px("1.75")));
    }

    #[test]
    fn an_execution_that_no_amount_can_hold_changes_nothing() {
        let mut account = Account::new(Money::from_micros(i128::MAX, CurrencyCode::Usd));
        trade(&mut account, &call(), Buy, 1, "4.00");
        let fill = Fill {
            qty: Qty::new(1),
            px: px("5.00"),
        };
        // The sale would close the lot before its proceeds go beyond the largest amount.
        assert!(account.trade(&call(), HUNDRED, Sell, fill).is_err());
        assert_eq!(account.qty(&call()), 1);
        assert_eq!(account.equity().micros(), i128::MAX);
        let mut account = Account::new(Money::from_micros(i128::MIN, CurrencyCode::Usd));
        assert!(account.charge(usd("0.01")).is_err());
        assert_eq!(account.cash().micros(), i128::MIN);
    }
}
