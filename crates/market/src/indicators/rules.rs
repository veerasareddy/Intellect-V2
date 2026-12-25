//! Each indicator by its row of 11 §5a.

use super::average::{Average, Missing, Value, Window, difference, exact, quotient};
use intellect_core::market_types::{Bar, Indicator};
use intellect_core::num::{Carried, Px, fraction};
use intellect_core::rule::TimeFrame;
use intellect_core::time::TsNs;
use std::mem;

/// Takes the completed bars of a series one after the other, each with the open of the regular
/// session of its day, and gives the value on each.
pub type Rule = Box<dyn FnMut(&Bar, Option<TsNs>) -> Value + Send>;

const S: i128 = Carried::SCALE;
const PERCENT: i128 = 100 * S;

/// The lengths of Veera Moxy, which no condition changes (11 §5).
const MOXY: (u32, u32, u32) = (12, 26, 9);
const MOXY_ATR: u32 = 14;
/// Stochastic(14,3,3): the mean that makes %K of the raw value.
const SMOOTH_K: u32 = 3;

pub fn rule(indicator: Indicator, time_frame: TimeFrame) -> Rule {
    match indicator {
        Indicator::Ema { length } => {
            let mut average = Average::exponential(length);
            Box::new(move |bar, _| average.push(Ok(bar.close.into())))
        }
        Indicator::Sma { length } => {
            let mut window = Window::new(length);
            Box::new(move |bar, _| window.mean(Ok(bar.close.into())))
        }
        Indicator::Hma { length } => hull(length),
        Indicator::Vwap => vwap(time_frame),
        Indicator::HeikinAshiOpen => heikin_ashi(|(open, _)| open),
        Indicator::HeikinAshiClose => heikin_ashi(|(_, close)| close),
        Indicator::MoxyMomentum => moxy(Shown::Itself),
        Indicator::MoxySignal => moxy(Shown::Signal(Average::exponential(MOXY.2))),
        Indicator::MoxyHistogram => moxy(Shown::Histogram(Average::exponential(MOXY.2))),
        Indicator::Macd { fast, slow } => macd(fast, slow, Shown::Itself),
        Indicator::MacdSignal { fast, slow, signal } => {
            macd(fast, slow, Shown::Signal(Average::exponential(signal)))
        }
        Indicator::MacdHistogram { fast, slow, signal } => {
            macd(fast, slow, Shown::Histogram(Average::exponential(signal)))
        }
        Indicator::Rsi { length } => rsi(length),
        Indicator::StochasticK { k } => stochastic_k(k),
        Indicator::StochasticD { k, d } => {
            let (mut k, mut mean) = (stochastic_k(k), Window::new(d));
            Box::new(move |bar, open| mean.mean(k(bar, open)))
        }
        Indicator::Adx { length } => adx(length),
        Indicator::PlusDi { length } => di(length, |(plus, _)| plus),
        Indicator::MinusDi { length } => di(length, |(_, minus)| minus),
        Indicator::EmaDistance { length } => {
            let mut average = Average::exponential(length);
            Box::new(move |bar, _| {
                let average = average.push(Ok(bar.close.into()))?;
                let distance = (price(bar.close) - average.trillionths()).abs();
                quotient(PERCENT, distance, average)
            })
        }
        Indicator::AtrExpansion { length } => {
            let (mut atr, mut before) = (atr(length), Err(Missing::Unknown));
            Box::new(move |bar, _| {
                let before = mem::replace(&mut before, atr(bar));
                quotient(S, price(bar.high) - price(bar.low), before?)
            })
        }
        Indicator::RelativeVolume { length } => relative_volume(length),
        Indicator::OpeningHigh { minutes } => opening(
            minutes,
            time_frame,
            |bar| bar.high,
            |high, next| high.max(next),
        ),
        Indicator::OpeningLow { minutes } => opening(
            minutes,
            time_frame,
            |bar| bar.low,
            |low, next| low.min(next),
        ),
        Indicator::Roc { bars } => {
            let mut window = Window::new(bars.saturating_add(1));
            Box::new(move |bar, _| {
                window.push(Ok(price(bar.close)))?;
                let first = window.inputs().next().ok_or(Missing::Unknown)?;
                let moved = price(bar.close) - first;
                quotient(PERCENT, moved, Carried::from_trillionths(first))
            })
        }
    }
}

/// How many bars an opening range holds. `None`: no whole number of them fills it.
pub fn bars_in_range(minutes: u32, time_frame: TimeFrame) -> Option<i64> {
    let seconds = i64::from(minutes) * 60;
    let bars = seconds / time_frame.seconds();
    (bars > 0 && seconds % time_frame.seconds() == 0).then_some(bars)
}

/// `mom` of Veera Moxy.
pub fn momentum(difference: Value, atr: Value) -> Value {
    quotient(S, difference?.trillionths(), atr?)
}

/// A price in trillionths. The sum of a few of them always fits.
fn price(price: Px) -> i128 {
    Carried::from(price).trillionths()
}

/// What is shown of a value that has a signal line, the EMA of the value.
enum Shown {
    Itself,
    Signal(Average),
    Histogram(Average),
}

impl Shown {
    fn push(&mut self, value: Value) -> Value {
        match self {
            Self::Itself => value,
            Self::Signal(signal) => signal.push(value),
            Self::Histogram(signal) => difference(value, signal.push(value)),
        }
    }
}

/// The fast average of the closes less the slow one: MACD.
fn spread(fast: u32, slow: u32) -> impl FnMut(&Bar) -> Value + Send {
    let [mut fast, mut slow] = [fast, slow].map(Average::exponential);
    move |bar| {
        let close = Ok(bar.close.into());
        difference(fast.push(close), slow.push(close))
    }
}

fn macd(fast: u32, slow: u32, mut shown: Shown) -> Rule {
    let mut spread = spread(fast, slow);
    Box::new(move |bar, _| shown.push(spread(bar)))
}

fn moxy(mut shown: Shown) -> Rule {
    let (mut spread, mut atr) = (spread(MOXY.0, MOXY.1), atr(MOXY_ATR));
    Box::new(move |bar, _| shown.push(momentum(spread(bar), atr(bar))))
}

/// The Wilder average of the true range. The first bar of a series has no true range.
fn atr(length: u32) -> impl FnMut(&Bar) -> Value + Send {
    let (mut average, mut before) = (Average::wilder(length), None);
    move |bar| {
        let (high, low) = (price(bar.high), price(bar.low));
        let range = before.replace(price(bar.close)).map(|before: i128| {
            let gap = (high - before).abs().max((low - before).abs());
            Carried::from_trillionths(gap.max(high - low))
        });
        average.push(range.ok_or(Missing::Unknown))
    }
}

/// The Wilder averages of +DM and −DM. The first bar of a series has none.
fn directional(length: u32) -> impl FnMut(&Bar) -> (Value, Value) + Send {
    let [mut plus, mut minus] = [length; 2].map(Average::wilder);
    let mut before = None;
    move |bar| {
        let (high, low) = (price(bar.high), price(bar.low));
        let moved = before
            .replace((high, low))
            .map(|(high_before, low_before)| {
                let (up, down): (i128, i128) = (high - high_before, low_before - low);
                let wins = |own: i128, other: i128| if own > other { own.max(0) } else { 0 };
                (wins(up, down), wins(down, up))
            });
        let moved = moved.ok_or(Missing::Unknown);
        let up = moved.map(|(up, _)| Carried::from_trillionths(up));
        let down = moved.map(|(_, down)| Carried::from_trillionths(down));
        (plus.push(up), minus.push(down))
    }
}

fn di(length: u32, side: fn((Value, Value)) -> Value) -> Rule {
    let (mut directional, mut atr) = (directional(length), atr(length));
    Box::new(move |bar, _| {
        let (moved, atr) = (side(directional(bar)), atr(bar));
        quotient(PERCENT, moved?.trillionths(), atr?)
    })
}

/// The ATR cancels out of DX, so it comes straight from the two averages.
fn adx(length: u32) -> Rule {
    let (mut directional, mut average) = (directional(length), Average::wilder(length));
    Box::new(move |bar, _| {
        let (plus, minus) = directional(bar);
        average.push(share(difference(plus, minus), plus, minus))
    })
}

/// `100 × abs(part)` of the sum of two averages.
fn share(part: Value, one: Value, other: Value) -> Value {
    let whole = one?.trillionths().checked_add(other?.trillionths());
    let whole = Carried::from_trillionths(exact(whole)?);
    quotient(PERCENT, part?.trillionths().abs(), whole)
}

fn rsi(length: u32) -> Rule {
    let [mut gain, mut loss] = [length; 2].map(Average::wilder);
    let mut before = None;
    Box::new(move |bar, _| {
        let close = price(bar.close);
        let moved = before.replace(close).map(|before: i128| close - before);
        let moved = moved.ok_or(Missing::Unknown);
        let rise = moved.map(|moved| Carried::from_trillionths(moved.max(0)));
        let fall = moved.map(|moved| Carried::from_trillionths((-moved).max(0)));
        let (gain, loss) = (gain.push(rise), loss.push(fall));
        share(gain, gain, loss)
    })
}

fn stochastic_k(k: u32) -> Rule {
    let [mut highs, mut lows] = [k; 2].map(Window::new);
    let mut mean = Window::new(SMOOTH_K);
    Box::new(move |bar, _| {
        let full = highs
            .push(Ok(price(bar.high)))
            .and(lows.push(Ok(price(bar.low))));
        let raw = full.and_then(|_| {
            let highest = highs.inputs().max().ok_or(Missing::Unknown)?;
            let lowest = lows.inputs().min().ok_or(Missing::Unknown)?;
            let range = Carried::from_trillionths(highest - lowest);
            quotient(PERCENT, price(bar.close) - lowest, range)
        });
        mean.mean(raw)
    })
}

/// The first open is that of its bar with its close; every other one feeds on the candle before.
fn heikin_ashi(side: fn((Carried, Carried)) -> Carried) -> Rule {
    let mut before: Option<(Carried, Carried)> = None;
    Box::new(move |bar, _| {
        let [open, high, low, close] = [bar.open, bar.high, bar.low, bar.close].map(price);
        let (one, other) = before.map_or((open, close), |(open, close)| {
            (open.trillionths(), close.trillionths())
        });
        let candle = (
            fraction(one + other, 2)?,
            fraction(open + high + low + close, 4)?,
        );
        before = Some(candle);
        Ok(side(candle))
    })
}

fn hull(length: u32) -> Rule {
    let [mut half, mut whole] = [length / 2, length].map(Window::new);
    let mut root = Window::new(length.isqrt());
    Box::new(move |bar, _| {
        let close = Ok(bar.close.into());
        let (half, whole) = (half.weighted_mean(close), whole.weighted_mean(close));
        let twice = half.and_then(|half| {
            let twice = half.trillionths().checked_mul(2);
            Ok(Carried::from_trillionths(exact(twice)?))
        });
        root.weighted_mean(difference(twice, whole))
    })
}

/// Begins with the bar of the regular open and goes on after the close. The sum of a part of the
/// day must not pass as that of the day: when a bar is missing or its volume is not known, there is
/// none until the next open. The night is such a hole too.
fn vwap(time_frame: TimeFrame) -> Rule {
    let length = time_frame.seconds() * 1_000_000_000;
    let mut sums: Result<(i128, i128), Missing> = Err(Missing::Unknown);
    let mut ends = i64::MIN;
    Box::new(move |bar, open| {
        if open == Some(bar.ts) {
            sums = Ok((0, 0));
        } else if ends < bar.ts.0 {
            sums = Err(Missing::Unknown);
        }
        // A bar that the close cuts short is followed earlier, and that is no hole.
        ends = bar.ts.0.saturating_add(length);
        sums = sums.and_then(|(priced, volume)| {
            let new = i128::from(bar.volume.ok_or(Missing::Unknown)?.get());
            let prices = price(bar.high) + price(bar.low) + price(bar.close);
            let new_priced = exact(prices.checked_mul(new))?;
            Ok((exact(priced.checked_add(new_priced))?, volume + new))
        });
        let (priced, volume) = sums?;
        Ok(fraction(priced, 3 * volume)?)
    })
}

/// The bar against the mean of the n bars before it.
fn relative_volume(length: u32) -> Rule {
    let (mut window, mut before) = (Window::new(length), Err(Missing::Unknown));
    Box::new(move |bar, _| {
        let volume = bar.volume.map(|volume| i128::from(volume.get()));
        let volume = volume.ok_or(Missing::Unknown);
        let sum = mem::replace(&mut before, window.push(volume));
        let own = exact((i128::from(length) * S).checked_mul(volume?))?;
        Ok(fraction(own, sum?)?)
    })
}

/// The highest or the lowest price of the first minutes of the regular session, from the bar on
/// that opens at their end. With a bar missing there is no range on that day.
fn opening(
    minutes: u32,
    time_frame: TimeFrame,
    side: fn(&Bar) -> Px,
    further: fn(Px, Px) -> Px,
) -> Rule {
    const MINUTE: i128 = 60_000_000_000;
    let (all, length) = (
        bars_in_range(minutes, time_frame),
        i128::from(minutes) * MINUTE,
    );
    let (mut day, mut seen, mut range) = (None, 0, None);
    Box::new(move |bar, open| {
        if mem::replace(&mut day, open) != open {
            (seen, range) = (0, None);
        }
        let open = open.ok_or(Missing::Unknown)?;
        let since = i128::from(bar.ts.0) - i128::from(open.0);
        if (0..length).contains(&since) {
            seen += 1;
            range = Some(range.map_or(side(bar), |range| further(range, side(bar))));
        }
        let over = since >= length && all == Some(seen);
        range
            .filter(|_| over)
            .map(Carried::from)
            .ok_or(Missing::Unknown)
    })
}
