//! What each condition compares, with the bars that it needs (12 §9.2, §10). A new condition is an
//! entry of the catalogue and its one function here.

use super::Why;
use super::catalogue::Params;
use intellect_core::market_types::{Chart, Indicator};
use intellect_core::num::{Px, Reading};
use intellect_core::reason::{Evidence, EvidenceValue};
use intellect_core::rule::Relation::{
    self, Above, AtLeast, AtMost, Bearish, Below, Bullish, CrossesAbove, CrossesBelow, Down,
    Falling, Green, NoMoreThan, Red, Rising, Up,
};
use intellect_core::signal_types::{SkipReason, Verdict};

/// A condition with its parameters filled in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Rule {
    /// The completed bars that have to exist.
    pub(super) warmup_bars: u32,
    /// All of them have to hold.
    comparisons: Vec<Comparison>,
}

/// Two sides and their relation, as the definition writes it. Nothing turns it round, also not for
/// a put.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Comparison {
    left: Operand,
    relation: Relation,
    right: Operand,
    /// How many bars before the newest one the first of its bars lies.
    from: u32,
    /// It has to hold on `hits` of so many bars, from there back.
    bars: u32,
    hits: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Operand {
    /// Under which the record of a decision keeps the value.
    name: &'static str,
    what: What,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    Open,
    Close,
    /// The close less the open of the bar so many bars before it.
    Rise(u32),
    /// That open less the close.
    Fall(u32),
    Line(Indicator),
    /// The line on the bar before.
    LineBefore(Indicator),
    Number(Reading),
}

type Build = fn(&Params<'_>) -> Result<Rule, Why>;

/// The function of a type key. `None`: the engine cannot evaluate such a condition.
pub(super) fn function(rule_type: &str) -> Option<Build> {
    Some(match rule_type {
        "ema_cross" => ema_cross,
        "ema_cross_sustained" => ema_cross_sustained,
        "ema_relation" => ema_relation,
        "ema_slope" => ema_slope,
        "price_vs_ema" => price_vs_ema,
        "sma_relation" => sma_relation,
        "hull_direction" => hull_direction,
        "ema_distance" => ema_distance,
        "vwap_relation" => vwap_relation,
        "moxy_momentum" => moxy_momentum,
        "moxy_accel" => moxy_accel,
        "moxy_zero" => moxy_zero,
        "moxy_cross_zero" => moxy_cross_zero,
        "moxy_cross_signal" => moxy_cross_signal,
        "macd_cross" => macd_cross,
        "macd_relation" => macd_relation,
        "rsi_threshold" => rsi_threshold,
        "rsi_cross" => rsi_cross,
        "stoch_cross" => stoch_cross,
        "stoch_relation" => stoch_relation,
        "adx_threshold" => adx_threshold,
        "ha_candles" => ha_candles,
        "consecutive_candles" => consecutive_candles,
        "price_level" => price_level,
        "price_vs_orb" => price_vs_orb,
        "atr_expansion" => atr_expansion,
        "price_move" => price_move,
        "rvol" => rvol,
        _ => return None,
    })
}

const SIDES: &[(&str, Relation)] = &[("above", Above), ("below", Below)];
const CROSSES: &[(&str, Relation)] = &[("above", CrossesAbove), ("below", CrossesBelow)];
const SLOPES: &[(&str, Relation)] = &[("rising", Rising), ("falling", Falling)];
const COLOURS: &[(&str, Relation)] = &[("green", Green), ("red", Red)];

const OPEN: Operand = operand("open", What::Open);
const CLOSE: Operand = operand("close", What::Close);
const ZERO: Operand = number("zero", Reading::from_millionths(0));
/// Below it the stochastic is oversold, above the next one overbought.
const OVERSOLD: Operand = number("oversold", Reading::from_millionths(20_000_000));
const OVERBOUGHT: Operand = number("overbought", Reading::from_millionths(80_000_000));
const MOMENTUM: Operand = line("momentum", Indicator::MoxyMomentum);
const MOMENTUM_SIGNAL: Operand = line("signal", Indicator::MoxySignal);
/// Moxy has values from its 34th bar on. By this one its averages have left behind the simple means
/// with which they begin.
const MOXY_BARS: u32 = 60;

fn ema_cross(params: &Params<'_>) -> Result<Rule, Why> {
    let (fast, slow) = rising(params, "fast", "slow")?;
    let relation = params.choice("direction", CROSSES)?;
    let (left, right) = (exponential("fast", fast), exponential("slow", slow));
    Ok(rule(1 + slow, [now(left, relation, right)]))
}

/// The cross is on the oldest of the bars, and on each of them the fast average is on the new side.
fn ema_cross_sustained(params: &Params<'_>) -> Result<Rule, Why> {
    let (fast, slow) = rising(params, "fast", "slow")?;
    let bars = params.int("bars")?;
    let crosses = params.choice("direction", CROSSES)?;
    let stays = params.choice("direction", SIDES)?;
    let (left, right) = (exponential("fast", fast), exponential("slow", slow));
    let cross = Comparison {
        from: bars.saturating_sub(1),
        ..now(left, crosses, right)
    };
    let stay = on_each_of(bars, now(left, stays, right));
    Ok(rule(1 + slow + bars, [cross, stay]))
}

fn ema_relation(params: &Params<'_>) -> Result<Rule, Why> {
    let (fast, slow) = rising(params, "fast", "slow")?;
    let relation = params.choice("relation", SIDES)?;
    let (left, right) = (exponential("fast", fast), exponential("slow", slow));
    Ok(rule(slow, [now(left, relation, right)]))
}

fn ema_slope(params: &Params<'_>) -> Result<Rule, Why> {
    let (length, bars) = (params.int("length")?, params.int("bars")?);
    let relation = params.choice("direction", SLOPES)?;
    let step = against_before("ema", Indicator::Ema { length }, relation);
    Ok(rule(1 + length + bars, [on_each_of(bars, step)]))
}

fn price_vs_ema(params: &Params<'_>) -> Result<Rule, Why> {
    let length = params.int("length")?;
    let relation = params.choice("relation", SIDES)?;
    let average = exponential("ema", length);
    Ok(rule(length, [now(CLOSE, relation, average)]))
}

fn sma_relation(params: &Params<'_>) -> Result<Rule, Why> {
    let length = params.int("length")?;
    let relation = params.choice("relation", SIDES)?;
    let average = line("sma", Indicator::Sma { length });
    Ok(rule(length, [now(CLOSE, relation, average)]))
}

/// The line is an average of an average, and the second one is as long as the root of the length.
fn hull_direction(params: &Params<'_>) -> Result<Rule, Why> {
    let length = params.int("length")?;
    let relation = params.choice("direction", SLOPES)?;
    let step = against_before("hma", Indicator::Hma { length }, relation);
    Ok(rule(length + length.isqrt(), [step]))
}

fn ema_distance(params: &Params<'_>) -> Result<Rule, Why> {
    let length = params.int("length")?;
    let limit = number("pct", params.decimal("pct")?);
    let distance = line("distance", Indicator::EmaDistance { length });
    Ok(rule(length, [now(distance, NoMoreThan, limit)]))
}

fn vwap_relation(params: &Params<'_>) -> Result<Rule, Why> {
    let relation = params.choice("relation", SIDES)?;
    let average = line("vwap", Indicator::Vwap);
    Ok(rule(1, [now(CLOSE, relation, average)]))
}

fn moxy_momentum(params: &Params<'_>) -> Result<Rule, Why> {
    let relation = params.choice("state", &[("bullish", Bullish), ("bearish", Bearish)])?;
    let state = now(MOMENTUM, relation, MOMENTUM_SIGNAL);
    Ok(rule(MOXY_BARS, [state]))
}

fn moxy_accel(params: &Params<'_>) -> Result<Rule, Why> {
    let relation = params.choice("state", &[("up", Up), ("down", Down)])?;
    let step = against_before("histogram", Indicator::MoxyHistogram, relation);
    Ok(rule(MOXY_BARS, [step]))
}

fn moxy_zero(params: &Params<'_>) -> Result<Rule, Why> {
    let relation = params.choice("relation", SIDES)?;
    Ok(rule(MOXY_BARS, [now(MOMENTUM, relation, ZERO)]))
}

fn moxy_cross_zero(params: &Params<'_>) -> Result<Rule, Why> {
    moxy_crosses(params, ZERO)
}

fn moxy_cross_signal(params: &Params<'_>) -> Result<Rule, Why> {
    moxy_crosses(params, MOMENTUM_SIGNAL)
}

fn moxy_crosses(params: &Params<'_>, right: Operand) -> Result<Rule, Why> {
    let bars = params.int("bars")?;
    let relation = params.choice("direction", CROSSES)?;
    let on_one = Comparison {
        bars,
        ..now(MOMENTUM, relation, right)
    };
    Ok(rule(MOXY_BARS + bars, [on_one]))
}

fn macd_cross(params: &Params<'_>) -> Result<Rule, Why> {
    let (fast, slow) = rising(params, "fast", "slow")?;
    let signal = params.int("signal")?;
    let relation = params.choice("direction", CROSSES)?;
    let left = line("macd", Indicator::Macd { fast, slow });
    let right = line("signal", Indicator::MacdSignal { fast, slow, signal });
    Ok(rule(1 + slow + signal, [now(left, relation, right)]))
}

fn macd_relation(params: &Params<'_>) -> Result<Rule, Why> {
    let (fast, slow) = rising(params, "fast", "slow")?;
    let signal = params.int("signal")?;
    let itself = line("macd", Indicator::Macd { fast, slow });
    let its_signal = line("signal", Indicator::MacdSignal { fast, slow, signal });
    let histogram = Indicator::MacdHistogram { fast, slow, signal };
    let histogram = line("histogram", histogram);
    let states = [
        ("above_signal", now(itself, Above, its_signal)),
        ("below_signal", now(itself, Below, its_signal)),
        ("hist_positive", now(histogram, Above, ZERO)),
        ("hist_negative", now(histogram, Below, ZERO)),
        ("above_zero", now(itself, Above, ZERO)),
        ("below_zero", now(itself, Below, ZERO)),
    ];
    Ok(rule(slow + signal, [params.choice("relation", &states)?]))
}

fn rsi_threshold(params: &Params<'_>) -> Result<Rule, Why> {
    let length = params.int("length")?;
    let relation = params.choice("relation", SIDES)?;
    let level = number("level", params.decimal("level")?);
    let strength = line("rsi", Indicator::Rsi { length });
    Ok(rule(1 + length, [now(strength, relation, level)]))
}

fn rsi_cross(params: &Params<'_>) -> Result<Rule, Why> {
    let length = params.int("length")?;
    let relation = params.choice("direction", CROSSES)?;
    let level = number("level", params.decimal("level")?);
    let strength = line("rsi", Indicator::Rsi { length });
    Ok(rule(2 + length, [now(strength, relation, level)]))
}

/// %K is itself a mean of three.
fn stoch_cross(params: &Params<'_>) -> Result<Rule, Why> {
    let (k, d) = (params.int("k")?, params.int("d")?);
    let relation = params.choice("direction", CROSSES)?;
    let left = line("k", Indicator::StochasticK { k });
    let right = line("d", Indicator::StochasticD { k, d });
    Ok(rule(2 + k + d, [now(left, relation, right)]))
}

fn stoch_relation(params: &Params<'_>) -> Result<Rule, Why> {
    let (k, d) = (params.int("k")?, params.int("d")?);
    let left = line("k", Indicator::StochasticK { k });
    let right = line("d", Indicator::StochasticD { k, d });
    let states = [
        ("k_above_d", now(left, Above, right)),
        ("k_below_d", now(left, Below, right)),
        ("oversold", now(left, Below, OVERSOLD)),
        ("overbought", now(left, Above, OVERBOUGHT)),
    ];
    Ok(rule(1 + k + d, [params.choice("relation", &states)?]))
}

fn adx_threshold(params: &Params<'_>) -> Result<Rule, Why> {
    let length = params.int("length")?;
    let level = number("min", params.decimal("min")?);
    let strength = line("adx", Indicator::Adx { length });
    let plus = line("plus_di", Indicator::PlusDi { length });
    let minus = line("minus_di", Indicator::MinusDi { length });
    let leans = [
        ("any", None),
        ("plus_above", Some(now(plus, Above, minus))),
        ("minus_above", Some(now(minus, Above, plus))),
    ];
    let leans = params.choice("di", &leans)?;
    let strong = [now(strength, AtLeast, level)];
    Ok(rule(1 + 2 * length, strong.into_iter().chain(leans)))
}

fn ha_candles(params: &Params<'_>) -> Result<Rule, Why> {
    let (hits, bars) = (params.int("n")?, params.int("m")?);
    if hits > bars {
        return Err(params.not_allowed("n", format!("at most {bars}")));
    }
    let relation = params.choice("colour", COLOURS)?;
    let close = line("close", Indicator::HeikinAshiClose);
    let open = line("open", Indicator::HeikinAshiOpen);
    let candles = Comparison {
        bars,
        hits,
        ..now(close, relation, open)
    };
    Ok(rule(1 + bars, [candles]))
}

fn consecutive_candles(params: &Params<'_>) -> Result<Rule, Why> {
    let bars = params.int("count")?;
    let relation = params.choice("colour", COLOURS)?;
    Ok(rule(bars, [on_each_of(bars, now(CLOSE, relation, OPEN))]))
}

fn price_level(params: &Params<'_>) -> Result<Rule, Why> {
    let relation = params.choice("relation", SIDES)?;
    let level = number("level", params.decimal("level")?);
    Ok(rule(1, [now(CLOSE, relation, level)]))
}

/// The range is known from the first bar after it, and it is never rounded to the bars.
fn price_vs_orb(params: &Params<'_>) -> Result<Rule, Why> {
    let minutes = params.int("minutes")?;
    let high = line("high", Indicator::OpeningHigh { minutes });
    let low = line("low", Indicator::OpeningLow { minutes });
    let outside = [
        ("above_high", now(CLOSE, Above, high)),
        ("below_low", now(CLOSE, Below, low)),
    ];
    let outside = params.choice("relation", &outside)?;
    let bars = params.time_frame.bars_in(minutes).ok_or_else(|| {
        let of_a_bar = params.time_frame.seconds() / 60;
        let allowed = format!("a whole number of bars of {of_a_bar} minutes");
        params.not_allowed("minutes", allowed)
    })?;
    Ok(rule(1 + bars, [outside]))
}

/// The average is that of the bars before, and the first bar has no true range.
fn atr_expansion(params: &Params<'_>) -> Result<Rule, Why> {
    let length = params.int("length")?;
    let relation = params.choice("relation", &[("at_least", AtLeast), ("at_most", AtMost)])?;
    let multiple = number("multiple", params.decimal("multiple")?);
    let size = line("bar_size", Indicator::AtrExpansion { length });
    Ok(rule(2 + length, [now(size, relation, multiple)]))
}

fn price_move(params: &Params<'_>) -> Result<Rule, Why> {
    let bars = params.int("bars")?;
    let points = number("points", params.decimal("points")?);
    let back = bars.saturating_sub(1);
    let moved = [
        ("up", operand("up", What::Rise(back))),
        ("down", operand("down", What::Fall(back))),
    ];
    let moved = params.choice("direction", &moved)?;
    Ok(rule(1 + bars, [now(moved, AtLeast, points)]))
}

fn rvol(params: &Params<'_>) -> Result<Rule, Why> {
    let length = params.int("length")?;
    let multiple = number("multiple", params.decimal("multiple")?);
    let volume = line("volume", Indicator::RelativeVolume { length });
    Ok(rule(1 + length, [now(volume, AtLeast, multiple)]))
}

/// Two lengths, the first of which has to be the shorter one.
fn rising(params: &Params<'_>, fast: &str, slow: &str) -> Result<(u32, u32), Why> {
    let (shorter, longer) = (params.int(fast)?, params.int(slow)?);
    if shorter < longer {
        Ok((shorter, longer))
    } else {
        Err(params.not_allowed(fast, format!("less than {longer}")))
    }
}

fn rule(warmup_bars: u32, comparisons: impl IntoIterator<Item = Comparison>) -> Rule {
    Rule {
        warmup_bars,
        comparisons: comparisons.into_iter().collect(),
    }
}

/// On the newest bar.
const fn now(left: Operand, relation: Relation, right: Operand) -> Comparison {
    Comparison {
        left,
        relation,
        right,
        from: 0,
        bars: 1,
        hits: 1,
    }
}

const fn on_each_of(bars: u32, comparison: Comparison) -> Comparison {
    Comparison {
        bars,
        hits: bars,
        ..comparison
    }
}

/// A line now and the same one on the bar before.
const fn against_before(
    name: &'static str,
    indicator: Indicator,
    relation: Relation,
) -> Comparison {
    let before = operand(name, What::LineBefore(indicator));
    now(line(name, indicator), relation, before)
}

const fn operand(name: &'static str, what: What) -> Operand {
    Operand { name, what }
}

const fn line(name: &'static str, indicator: Indicator) -> Operand {
    operand(name, What::Line(indicator))
}

const fn exponential(name: &'static str, length: u32) -> Operand {
    line(name, Indicator::Ema { length })
}

const fn number(name: &'static str, number: Reading) -> Operand {
    operand(name, What::Number(number))
}

impl Rule {
    /// The result on a chart with enough bars, and every value that was read.
    ///
    /// All values are read before anything counts. So a missing one is a SKIP, also when the others
    /// alone would settle it: under a NOT such a FAIL would let an entry through.
    pub(super) fn judge(&self, chart: &Chart) -> (Verdict, Evidence) {
        let (mut values, mut missing) = (Evidence::new(), None);
        let mut read = |operand: Operand, back| match operand.read(chart, back) {
            Ok(value) => {
                values.insert(operand.name_at(back), EvidenceValue::Reading(value));
                Some(value)
            }
            Err(reason) => {
                // An error of the engine is said before a value that the market did not give.
                if reason == SkipReason::NotBuilt {
                    missing = Some(reason);
                }
                missing.get_or_insert(reason);
                None
            }
        };
        let mut all = true;
        for comparison in &self.comparisons {
            all &= comparison.holds(&mut read);
        }
        let verdict = match missing {
            Some(reason) => Verdict::Skip(reason),
            None if all => Verdict::Pass,
            None => Verdict::Fail,
        };
        (verdict, values)
    }

    /// How many of the newest bars it reads.
    pub(super) fn bars(&self) -> u32 {
        let comparisons = self.comparisons.iter();
        comparisons.map(Comparison::reach).max().unwrap_or(0)
    }

    pub(super) fn indicators(&self) -> impl Iterator<Item = Indicator> {
        let comparisons = self.comparisons.iter();
        let operands = comparisons.flat_map(|it| [it.left.what, it.right.what]);
        operands.filter_map(|what| match what {
            What::Line(indicator) | What::LineBefore(indicator) => Some(indicator),
            _ => None,
        })
    }

    pub(super) fn relations(&self) -> impl Iterator<Item = Relation> {
        self.comparisons.iter().map(|it| it.relation)
    }
}

impl Comparison {
    /// It reads every value that it needs, also when the first ones settle it. A value that `read`
    /// does not have makes the condition a SKIP, whatever is returned here.
    fn holds(&self, read: &mut impl FnMut(Operand, u32) -> Option<Reading>) -> bool {
        let mut both = |back| {
            let (left, right) = (read(self.left, back), read(self.right, back));
            left.zip(right)
        };
        let mut hits = 0;
        for back in self.from..self.from + self.bars {
            let sides = both(back);
            let before = if self.is_cross() {
                both(back + 1)
            } else {
                None
            };
            let holds = sides.is_some_and(|sides| self.relation_holds(sides, before));
            hits += u32::from(holds);
        }
        hits >= self.hits
    }

    /// `before`: the two sides on the bar before, for a cross. Touching counts as the old side, on
    /// either of the two bars (12 §10).
    fn relation_holds(
        &self,
        (left, right): (Reading, Reading),
        before: Option<(Reading, Reading)>,
    ) -> bool {
        match self.relation {
            Above | Bullish | Up | Rising | Green => left > right,
            Below | Bearish | Down | Falling | Red => left < right,
            AtLeast => left >= right,
            AtMost | NoMoreThan => left <= right,
            CrossesAbove => left > right && before.is_some_and(|(left, right)| left <= right),
            CrossesBelow => left < right && before.is_some_and(|(left, right)| left >= right),
        }
    }

    const fn is_cross(&self) -> bool {
        matches!(self.relation, CrossesAbove | CrossesBelow)
    }

    /// How many of the newest bars it reads.
    fn reach(&self) -> u32 {
        let further = |operand: Operand| match operand.what {
            What::Rise(bars) | What::Fall(bars) => bars,
            What::LineBefore(_) => 1,
            _ => 0,
        };
        let further = further(self.left).max(further(self.right));
        self.from + self.bars + u32::from(self.is_cross()) + further
    }
}

impl Operand {
    fn read(self, chart: &Chart, back: u32) -> Result<Reading, SkipReason> {
        let bar = |back| at(&chart.bars, back).ok_or(SkipReason::InsufficientBars);
        let since = |bars| -> Result<_, SkipReason> {
            Ok((price(bar(back)?.close), price(bar(back + bars)?.open)))
        };
        // Both prices are there. That no number holds their difference is no missing value.
        let less = |one: Reading, other| one.checked_sub(other).map_err(|_| SkipReason::NotBuilt);
        match self.what {
            What::Open => Ok(price(bar(back)?.open)),
            What::Close => Ok(price(bar(back)?.close)),
            What::Rise(bars) => since(bars).and_then(|(close, open)| less(close, open)),
            What::Fall(bars) => since(bars).and_then(|(close, open)| less(open, close)),
            What::Line(indicator) => value(chart, indicator, back),
            What::LineBefore(indicator) => value(chart, indicator, back + 1),
            What::Number(number) => Ok(number),
        }
    }

    /// `fast` on the newest bar and `fast_1_back` on the one before. A number belongs to no bar.
    fn name_at(self, back: u32) -> String {
        let back = match self.what {
            What::Number(_) => 0,
            What::LineBefore(_) => back + 1,
            _ => back,
        };
        if back == 0 {
            self.name.to_owned()
        } else {
            format!("{}_{back}_back", self.name)
        }
    }
}

fn at<T>(newest_first: &[T], back: u32) -> Option<&T> {
    newest_first.get(usize::try_from(back).ok()?)
}

/// Both are millionths.
const fn price(price: Px) -> Reading {
    Reading::from_millionths(price.micros())
}

fn value(chart: &Chart, indicator: Indicator, back: u32) -> Result<Reading, SkipReason> {
    let mut lines = chart.lines.iter();
    let line = lines.find(|line| line.indicator == indicator);
    let line = line.ok_or(SkipReason::NotBuilt)?;
    if let Some(value) = at(&line.values, back).copied().flatten() {
        return Ok(value);
    }
    let volume = at(&chart.bars, back).and_then(|bar| bar.volume);
    match indicator {
        Indicator::Vwap | Indicator::RelativeVolume { .. } if volume.is_none() => {
            Err(SkipReason::NoVolume)
        }
        _ => Err(SkipReason::NoValue),
    }
}
