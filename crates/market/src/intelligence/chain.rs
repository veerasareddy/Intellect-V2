//! The figures over the strikes: put/call, gamma and its walls, the strike zones, max pain.

use super::{Known, Lean, OptionNow, Part, Unknown, Watched, beside, exact, ratio, share, total};
use crate::quotes::{Connection, Values, age, good_mid, reached};
use intellect_core::calendar::Session;
use intellect_core::contract::Right;
use intellect_core::market_types::{Greeks, LastPrice, Timed};
use intellect_core::num::{Carried, Multiplier, Pct, Px, Qty, Reading, fraction};
use intellect_core::time::TsNs;
use std::cmp::Reverse;
use std::ops::RangeInclusive;
use std::time::Duration;

/// So much an underlying may lag its options before they stand in for it (11 §3).
const LAG: Duration = Duration::from_secs(2);

/// Δ10 to Δ70, in millionths and without its sign.
const BAND: RangeInclusive<i64> = 100_000..=700_000;
/// As many strikes as the approved page shows.
const TOP_CALLS: usize = 5;
const ZONES: usize = 3;

/// Of the two strikes that are as near, the lower one.
pub fn at_the_money(strikes: impl IntoIterator<Item = Px>, spot: Px) -> Option<Px> {
    let strikes = strikes.into_iter();
    strikes.min_by_key(|strike| (strike.micros().abs_diff(spot.micros()), *strike))
}

/// What put-call parity gives for an underlying while it lags its options (REQ-MD-013). `pair` is
/// the call and the put of the strike at the money. `None`: it does not lag, or one of the two
/// quotes is not good enough to act on at this moment. What it gives stands in for a price, so an
/// old quote may not make one.
///
/// The lag is that behind the oldest of the four sides, so one option that is fresh says nothing by
/// itself.
pub fn implied(
    strike: Px,
    pair: [&Values; 2],
    connection: &Connection,
    underlying: &Timed<LastPrice>,
    now: TsNs,
    max_age: Duration,
) -> Option<Px> {
    let sides = pair.iter().filter_map(|option| option.quote);
    let sides = sides.flat_map(|quote| [quote.bid, quote.ask]).flatten();
    let oldest = sides.map(|side| age(&side, now)).max()?;
    if age(underlying, now) <= oldest + LAG {
        return None;
    }
    let [call, put] = pair.map(|option| good_mid(option, connection, now, max_age));
    strike.checked_add(call?).ok()?.checked_sub(put?).ok()
}

/// The options of the session's expiry, each side by its strikes from the lowest on.
pub(super) struct Chain<'a> {
    /// When the regular session opens.
    pub open: TsNs,
    pub calls: Vec<Listed<'a>>,
    pub puts: Vec<Listed<'a>>,
}

/// One of them, with its Greeks and its trades only when they are of this session. The books keep
/// the last value of a contract, however old it is.
#[derive(Clone, Copy)]
pub(super) struct Listed<'a> {
    pub option: OptionNow<'a>,
    greeks: Option<&'a Greeks>,
    /// The contracts that were traded today, and the price of the last one.
    traded: Option<(Qty, Px)>,
}

/// The premium that was paid today for the options of the band.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PutCall {
    /// That of the puts divided by that of the calls.
    pub ratio: Reading,
    pub calls: Reading,
    pub puts: Reading,
    /// That of the calls as a share of both.
    pub call_share: Pct,
    pub lean: Lean,
}

/// Whether the market trends (short) or is pinned (long). It is no direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GammaRegime {
    Short,
    Long,
}

/// In dollars for a move of one percent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GammaExposure {
    pub net: Reading,
    pub regime: Known<GammaRegime>,
    /// `None`: there is no exposure on that side of the spot.
    pub call_wall: Option<Px>,
    pub put_wall: Option<Px>,
    /// The strikes whose calls carry the most, the largest first.
    pub top_calls: Vec<(Px, Reading)>,
}

#[derive(Debug)]
pub struct Zones {
    pub max_pain: Known<Px>,
    pub atm_gamma: Known<Reading>,
    /// The strikes above the spot whose calls have the highest gamma.
    pub resistance: Known<Vec<(Px, Reading)>>,
    /// The strikes below the spot whose puts have the highest gamma.
    pub support: Known<Vec<(Px, Reading)>>,
    pub lean: Known<Lean>,
}

impl<'a> Listed<'a> {
    /// `closed`: when the session before this one did. Before the open what came since then counts.
    fn of(option: OptionNow<'a>, open: TsNs, closed: TsNs, now: TsNs) -> Self {
        let begins = if now.0 < open.0 { closed } else { open };
        let greeks = option.values.greeks.as_ref();
        let greeks = greeks.filter(|it| begins.0 <= reached(it.source_ts, it.recv_ts).0);
        let traded = option.values.last.and_then(|last| {
            let volume = last.value.day_volume?;
            let of_today = if volume.get() == 0 {
                // The last trade is one of an earlier day, and its time says nothing of the zero.
                closed.0 <= last.recv_ts.0
            } else {
                open.0 <= reached(last.source_ts, last.recv_ts).0
            };
            of_today.then_some((volume, last.value.price))
        });
        Self {
            option,
            greeks: greeks.map(|it| &it.value),
            traded,
        }
    }

    fn strike(&self) -> Px {
        self.option.contract.strike()
    }

    fn delta(&self) -> Option<Reading> {
        self.greeks?.delta
    }

    /// `None`: without a delta nobody knows.
    pub(super) fn in_band(&self) -> Option<bool> {
        let delta = self.delta()?.millionths();
        Some(BAND.contains(&delta.saturating_abs()))
    }

    pub(super) fn greek(
        &self,
        part: Part,
        get: impl Fn(&Greeks) -> Option<Reading>,
    ) -> Known<Reading> {
        let value = self.greeks.and_then(get);
        value.ok_or(Unknown::Missing {
            part,
            have: 0,
            of: 1,
        })
    }

    pub(super) fn spread(&self) -> Known<Px> {
        let quote = self.option.values.quote;
        let sides = quote.and_then(|quote| quote.bid.zip(quote.ask));
        let prices = sides.map(|(bid, ask)| (bid.value.price, ask.value.price));
        let (bid, ask) = prices
            .filter(|(bid, ask)| bid <= ask)
            .ok_or(Unknown::NoQuote)?;
        Ok(ask.checked_sub(bid)?)
    }
}

/// One value of every option, with the strike. When one is missing there is no figure over them.
fn each<T>(
    options: &[Listed],
    part: Part,
    get: impl Fn(&Listed) -> Option<T>,
) -> Known<Vec<(Px, T)>> {
    let value = |it: &Listed| Some((it.strike(), get(it)?));
    let values: Vec<_> = options.iter().filter_map(value).collect();
    let (have, of) = (values.len(), options.len());
    if have == of {
        Ok(values)
    } else {
        Err(Unknown::Missing { part, have, of })
    }
}

fn gammas(options: &[Listed]) -> Known<Vec<(Px, Reading)>> {
    each(options, Part::Gamma, |it| it.greeks?.gamma)
}

fn interests(options: &[Listed]) -> Known<Vec<(Px, i128)>> {
    each(options, Part::OpenInterest, |it| {
        Some(it.option.values.open_interest?.value.get().into())
    })
}

/// The options with a delta from 0.10 to 0.70.
fn band<'a>(options: &[Listed<'a>]) -> Known<Vec<Listed<'a>>> {
    let inside = each(options, Part::Delta, |it| it.in_band())?;
    let all = options.iter().zip(inside);
    let band = all.filter(|(_, (_, inside))| *inside);
    let band: Vec<_> = band.map(|(option, _)| *option).collect();
    if band.is_empty() {
        Err(Unknown::NoneInTheBand)
    } else {
        Ok(band)
    }
}

/// The IV of the option at Δ50: the nearest to it of all neighbours that have it between them, and
/// of two as near the lower strike. Deltas that jump can have it between more than one pair.
pub(super) fn iv_at_fifty(options: &[Listed]) -> Known<Reading> {
    let above_fifty =
        |option: &Listed| Some(option.delta()?.millionths().saturating_abs() - 500_000);
    let neighbours = options.iter().zip(options.iter().skip(1));
    let around = neighbours.filter_map(|(lower, higher)| {
        let (first, second) = (above_fifty(lower)?, above_fifty(higher)?);
        let between = first.signum() * second.signum() <= 0;
        between.then_some([(first.abs(), lower), (second.abs(), higher)])
    });
    let nearest = around.flatten().min_by_key(|(away, _)| *away);
    let Some((_, nearest)) = nearest else {
        // One without a delta may be the one.
        each(options, Part::Delta, |it| it.delta())?;
        return Err(Unknown::NotAtTheMoney);
    };
    // A provider that has none may send a zero.
    let iv = |greeks: &Greeks| greeks.iv.filter(|iv| iv.millionths() > 0);
    nearest.greek(Part::Iv, iv)
}

/// The highest first. Of two alike the lower strike.
fn highest<T: Copy + Ord>(mut strikes: Vec<(Px, T)>, count: usize) -> Vec<(Px, T)> {
    strikes.sort_by_key(|(strike, value)| (Reverse(*value), *strike));
    strikes.truncate(count);
    strikes
}

/// The strikes of a side with the highest gamma among those that lie beyond the spot.
fn zone(options: &[Listed], beyond: impl Fn(Px) -> bool) -> Known<Vec<(Px, Reading)>> {
    let gammas = gammas(options)?.into_iter();
    let gammas = gammas.filter(|(strike, _)| beyond(*strike));
    Ok(highest(gammas.collect(), ZONES))
}

/// The strike with the largest exposure, and of two alike the first.
fn wall(exposures: impl Iterator<Item = (Px, i128)>) -> Option<Px> {
    let some = exposures.filter(|(_, exposure)| 0 < *exposure);
    let largest = some.reduce(|best, it| if best.1 < it.1 { it } else { best });
    largest.map(|(strike, _)| strike)
}

/// `gamma × open interest × multiplier × spot² × 0.01` of each option (11 §6), exact: gamma counts
/// millionths, the square of the spot trillionths, and the last factor hundredths.
fn exposures(options: &[Listed], spot: Px, multiplier: Multiplier) -> Known<Vec<(Px, i128)>> {
    let of_all = gammas(options)?.into_iter().zip(interests(options)?);
    let exposure = |((strike, gamma), (_, interest)): ((Px, Reading), (Px, i128))| {
        let spot = spot.micros();
        let factors = [gamma.millionths(), multiplier.get(), spot, spot];
        let mut factors = factors.into_iter().map(i128::from);
        let product = factors.try_fold(interest, |product, it| product.checked_mul(it));
        Ok((strike, exact(product)?))
    };
    of_all.map(exposure).collect()
}

fn in_dollars(exposure: i128) -> Known<Reading> {
    Ok(fraction(exposure, 100_000_000)?.read()?)
}

impl<'a> Chain<'a> {
    pub fn of(watched: &Watched<'a>, session: &Session) -> Known<Self> {
        let open = session.regular.open;
        let mut sessions = watched.registry.sessions(watched.instrument()).rev();
        let before = sessions.find(|it| it.date < session.date);
        // The calendar begins with this session: then nothing before its open is known to be new.
        let closed = before.map_or(open, |it| it.regular.close);
        let side = |right| {
            let ours = |it: &&OptionNow| {
                it.contract.expiry() == session.date && it.contract.right() == right
            };
            let ours = watched.options.iter().filter(ours);
            let ours = ours.map(|it| Listed::of(*it, open, closed, watched.now));
            let mut side: Vec<_> = ours.collect();
            side.sort_by_key(Listed::strike);
            Some(side).filter(|side| !side.is_empty())
        };
        let sides = side(Right::Call).zip(side(Right::Put));
        let (calls, puts) = sides.ok_or(Unknown::NoOptions)?;
        Ok(Self { open, calls, puts })
    }

    pub fn call_at_the_money(&self, spot: Px) -> Known<&Listed<'a>> {
        let strike = at_the_money(self.calls.iter().map(Listed::strike), spot);
        let mut calls = self.calls.iter();
        let call = calls.find(|call| Some(call.strike()) == strike);
        call.ok_or(Unknown::NoOptions)
    }

    /// What was paid today for the options of one side in the band: of each the contracts of the
    /// day times the price of its last trade. The specification names no price; it is chosen here
    /// and nowhere else.
    fn premium(side: &[Listed], multiplier: Multiplier) -> Known<Carried> {
        let paid = each(&band(side)?, Part::Volume, |option| {
            let (volume, price) = option.traded?;
            Some(i128::from(volume.get()) * i128::from(price.micros()))
        })?;
        let paid = total(paid.into_iter().map(|(_, paid)| paid))?;
        let paid = paid.checked_mul(multiplier.get().into());
        // From the micro-units of a price to trillionths.
        let paid = paid.and_then(|paid| paid.checked_mul(1_000_000));
        Ok(Carried::from_trillionths(exact(paid)?))
    }

    pub fn put_call(&self, multiplier: Multiplier) -> Known<PutCall> {
        let calls = Self::premium(&self.calls, multiplier)?;
        let puts = Self::premium(&self.puts, multiplier)?;
        if calls.trillionths() == 0 {
            return Err(Unknown::NoCallsTraded);
        }
        let both = total([calls.trillionths(), puts.trillionths()])?;
        let ratio = ratio(puts, calls)?;
        let leans = [Lean::Bull, Lean::Neutral, Lean::Bear];
        Ok(PutCall {
            ratio,
            calls: calls.read()?,
            puts: puts.read()?,
            call_share: share(calls, Carried::from_trillionths(both))?,
            lean: beside(ratio, [800_000, 1_250_000], leans),
        })
    }

    pub fn gamma(&self, spot: Px, multiplier: Multiplier) -> Known<GammaExposure> {
        let calls = exposures(&self.calls, spot, multiplier)?;
        let puts = exposures(&self.puts, spot, multiplier)?;
        let sum = |side: &[(Px, i128)]| total(side.iter().map(|(_, exposure)| *exposure));
        let net = in_dollars(exact(sum(&calls)?.checked_sub(sum(&puts)?))?)?;
        let regime = match net.millionths() {
            0 => Err(Unknown::EvenGamma),
            ..0 => Ok(GammaRegime::Short),
            1.. => Ok(GammaRegime::Long),
        };
        let above = calls.iter().filter(|(strike, _)| spot <= *strike);
        // From the spot down, so that of two alike the nearer one is the wall.
        let below = puts.iter().rev().filter(|(strike, _)| *strike <= spot);
        let (call_wall, put_wall) = (wall(above.copied()), wall(below.copied()));
        let carrying = calls.into_iter().filter(|(_, exposure)| 0 < *exposure);
        let top_calls = highest(carrying.collect(), TOP_CALLS).into_iter();
        let top_calls = top_calls.map(|(strike, exposure)| Ok((strike, in_dollars(exposure)?)));
        Ok(GammaExposure {
            net,
            regime,
            call_wall,
            put_wall,
            top_calls: top_calls.collect::<Known<_>>()?,
        })
    }

    /// The strike at which all options together are worth the least when the session ends there. Of
    /// two alike the lower one.
    fn max_pain(&self) -> Known<Px> {
        // A call gains with the price and a put against it.
        let side = |options, gains: i128| -> Known<_> {
            let held = interests(options)?.into_iter();
            Ok(held.map(move |(strike, held)| (i128::from(strike.micros()), held, gains)))
        };
        let all: Vec<_> = side(&self.calls, 1)?.chain(side(&self.puts, -1)?).collect();
        if all.iter().all(|(_, held, _)| *held == 0) {
            return Err(Unknown::NoOpenInterest);
        }
        let worth = |end: Px| {
            let end = i128::from(end.micros());
            let of_each = all.iter();
            total(of_each.map(|(strike, held, gains)| (gains * (end - strike)).max(0) * held))
        };
        let ends = self.calls.iter().chain(&self.puts).map(Listed::strike);
        let worths = ends.map(|end| Ok((worth(end)?, end)));
        let worths = worths.collect::<Known<Vec<_>>>()?.into_iter();
        worths.min().map(|(_, end)| end).ok_or(Unknown::NoOptions)
    }
}

impl Zones {
    pub(super) fn of(chain: Known<&Chain>, spot: Known<Px>, of_the_day: Known<Carried>) -> Self {
        let max_pain = chain.and_then(Chain::max_pain);
        let resistance = chain.and_then(|chain| {
            let spot = spot?;
            zone(&chain.calls, |strike| spot < strike)
        });
        let support = chain.and_then(|chain| {
            let spot = spot?;
            zone(&chain.puts, |strike| strike < spot)
        });
        let leans = [Lean::Bull, Lean::Neutral, Lean::Bear];
        let lean = max_pain.and_then(|pain| {
            let away = ratio(spot?.checked_sub(pain)?.into(), of_the_day?)?;
            Ok(beside(away, [-250_000, 250_000], leans))
        });
        let call = chain.and_then(|chain| chain.call_at_the_money(spot?));
        Self {
            max_pain,
            atm_gamma: call.and_then(|call| call.greek(Part::Gamma, |it| it.gamma)),
            resistance,
            support,
            lean,
        }
    }
}
