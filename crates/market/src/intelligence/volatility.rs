//! What options cost against how much the instrument has moved, and the move that they expect.

use super::chain::{Chain, iv_at_fifty};
use super::{Known, Lean, Part, Unknown, beside, exact, ratio, share};
use intellect_core::calendar::Session;
use intellect_core::num::{Carried, Pct, Px, Reading, fraction, root};
use intellect_core::time::TsNs;

/// HV20 reads 20 moves from close to close.
const MOVES: usize = 20;
/// Two moves are the least that have a spread.
pub(super) const CLOSES_NEEDED: usize = 3;
const MINUTE: i64 = 60_000_000_000;
const MINUTES_OF_A_YEAR: i128 = 365 * 1440;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Realised {
    pub value: Reading,
    /// The moves from close to close that it was worked out from. Only with 20 it is HV20.
    pub sessions: u32,
}

/// Whom the price of options favours. It is no direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Favours {
    Buyers,
    Sellers,
    Fair,
}

#[derive(Debug)]
pub struct Volatility {
    pub call_iv: Known<Reading>,
    pub put_iv: Known<Reading>,
    pub atm_iv: Known<Reading>,
    /// `atm_iv` before it was rounded to be read.
    pub(super) carried: Known<Carried>,
    pub realised: Known<Realised>,
    /// `atm_iv` divided by the realised volatility.
    pub to_realised: Known<Reading>,
    pub favours: Known<Favours>,
    pub rank: Known<Reading>,
    /// This one and those below are of the call at the money.
    pub spread: Known<Px>,
    pub gamma: Known<Reading>,
    pub theta: Known<Reading>,
    pub vega: Known<Reading>,
}

impl Volatility {
    /// `closes`: those of the sessions before this one, the newest first.
    pub(super) fn of(chain: Known<&Chain>, spot: Known<Px>, closes: &[Px]) -> Self {
        let call_iv = chain.and_then(|chain| iv_at_fifty(&chain.calls));
        let put_iv = chain.and_then(|chain| iv_at_fifty(&chain.puts));
        let mean = |call: Reading, put: Reading| {
            let [call, put] = [call, put].map(|iv| Carried::from(iv).trillionths());
            fraction(call + put, 2)
        };
        let carried = call_iv.and_then(|call| Ok(mean(call, put_iv?)?));
        let realised = realised(closes);
        let to_realised = carried.and_then(|iv| ratio(iv, realised?.0));
        let favours = [Favours::Buyers, Favours::Fair, Favours::Sellers];
        let call = chain.and_then(|chain| chain.call_at_the_money(spot?));
        Self {
            call_iv,
            put_iv,
            atm_iv: carried.and_then(|iv| Ok(iv.read()?)),
            carried,
            realised: realised.and_then(|(value, sessions)| {
                let value = value.read()?;
                Ok(Realised { value, sessions })
            }),
            to_realised,
            favours: to_realised.map(|it| beside(it, [950_000, 1_050_000], favours)),
            rank: Err(Unknown::NoIvHistory),
            spread: call.and_then(|call| call.spread()),
            gamma: call.and_then(|call| call.greek(Part::Gamma, |it| it.gamma)),
            theta: call.and_then(|call| call.greek(Part::Theta, |it| it.theta)),
            vega: call.and_then(|call| call.greek(Part::Vega, |it| it.vega)),
        }
    }
}

/// The realised volatility, and the number of moves in it.
pub(super) fn realised(closes: &[Px]) -> Known<(Carried, u32)> {
    if closes.len() < CLOSES_NEEDED {
        return Err(Unknown::FewDays { have: closes.len() });
    }
    let (mut count, mut sum, mut squares) = (0, 0_i128, 0_i128);
    for (close, before) in closes.iter().zip(closes.iter().skip(1)).take(MOVES) {
        let [close, before] = [close, before].map(|it| i128::from(it.micros()));
        let step = fraction((close - before) * Carried::SCALE, before)?.trillionths();
        count += 1;
        sum = exact(sum.checked_add(step))?;
        let square = step.checked_mul(step);
        squares = exact(square.and_then(|square| squares.checked_add(square)))?;
    }
    let n = i128::from(count);
    let spread = n.checked_mul(squares).zip(sum.checked_mul(sum));
    let spread = spread.and_then(|(all, mean)| all.checked_sub(mean)?.checked_mul(252));
    Ok((root(exact(spread)?, n * (n - 1))?, count))
}

/// The move of one standard deviation in so many minutes of the regular session.
pub(super) fn expected(spot: Px, atm_iv: Carried, minutes: i64) -> Known<Carried> {
    let spot = Carried::from(spot).trillionths();
    let year = exact(spot.checked_mul(atm_iv.trillionths()))?;
    let year = fraction(year, Carried::SCALE)?.trillionths();
    let square = year.checked_mul(year);
    let of_minutes = square.and_then(|square| square.checked_mul(minutes.into()));
    Ok(root(exact(of_minutes)?, MINUTES_OF_A_YEAR)?)
}

#[derive(Clone, Copy)]
pub(super) struct Moves {
    /// Up to the close.
    left: Carried,
    /// Of the whole session. The leans are measured with it.
    pub of_the_day: Carried,
}

/// The move that the options expect up to the close, around the spot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoveCard {
    pub amount: Px,
    pub low: Px,
    pub high: Px,
    /// The amount as a share of the spot.
    pub share: Pct,
    pub prior_close: Known<Px>,
    pub lean: Known<Lean>,
}

impl Moves {
    /// A started minute counts, and before the open all of them do.
    pub fn of(spot: Px, atm_iv: Carried, session: &Session, now: TsNs) -> Known<Self> {
        let regular = session.regular;
        let until_close = |from: i64| {
            let minutes = (regular.close.0 - from + MINUTE - 1) / MINUTE;
            expected(spot, atm_iv, minutes)
        };
        Ok(Self {
            left: until_close(now.0.max(regular.open.0))?,
            of_the_day: until_close(regular.open.0)?,
        })
    }

    pub fn card(&self, spot: Px, closes: &[Px]) -> Known<MoveCard> {
        let amount = Px::from_micros(self.left.read()?.millionths());
        let prior_close = closes.first().copied().ok_or(Unknown::NoPriorClose);
        let leans = [Lean::Bear, Lean::Neutral, Lean::Bull];
        let lean = prior_close.and_then(|close| {
            let moved = ratio(spot.checked_sub(close)?.into(), self.of_the_day)?;
            Ok(beside(moved, [-500_000, 500_000], leans))
        });
        Ok(MoveCard {
            amount,
            low: spot.checked_sub(amount)?,
            high: spot.checked_add(amount)?,
            share: share(self.left, spot.into())?,
            prior_close,
            lean,
        })
    }
}
