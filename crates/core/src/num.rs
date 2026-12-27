//! Prices, quantities, money, percentages and multipliers as fixed-point integers (05 §2).
//!
//! The text of a number is its wire form. Reading refuses what it cannot hold exactly; nothing is
//! rounded. A stored number is its whole number of units. The one rounding of the indicators
//! (11 §5a) stands here too: `fraction`, `root` and `Carried::read`.

// No float, tests included (REQ-A-016): a literal that would become one by default is refused
// here, and a test looks for the names of the float types.
#![deny(clippy::default_numeric_fallback)]

use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt;
use std::str::FromStr;

/// Why a number was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumError {
    /// The text is not written as a number of this type.
    NotANumber,
    /// More than six decimals, also when the extra ones are zeros.
    TooManyDecimals,
    /// The value, or the result of the arithmetic, does not fit the type.
    OutOfRange,
    /// Any currency but `USD`.
    UnsupportedCurrency,
    /// A fraction whose lower part is zero: it has no value.
    ZeroDivisor,
}

impl fmt::Display for NumError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotANumber => "the text is not a number of the expected form",
            Self::TooManyDecimals => "the number has more than six decimals",
            Self::OutOfRange => "the number is out of range",
            Self::UnsupportedCurrency => "the currency is not USD",
            Self::ZeroDivisor => "the divisor is zero",
        })
    }
}

impl Error for NumError {}

/// The one definition of the types that are a single `i64`.
macro_rules! i64_number {
    ($(#[$doc:meta])* $name:ident, $new:ident, $get:ident, $parse:ident, $write:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[derive(Serialize, Deserialize)]
        pub struct $name(i64);

        impl $name {
            pub const fn $new(value: i64) -> Self {
                Self(value)
            }

            pub const fn $get(self) -> i64 {
                self.0
            }

            pub fn checked_add(self, other: Self) -> Result<Self, NumError> {
                let sum = self.0.checked_add(other.0);
                sum.map(Self).ok_or(NumError::OutOfRange)
            }

            pub fn checked_sub(self, other: Self) -> Result<Self, NumError> {
                let difference = self.0.checked_sub(other.0);
                difference.map(Self).ok_or(NumError::OutOfRange)
            }

            pub fn checked_neg(self) -> Result<Self, NumError> {
                self.0.checked_neg().map(Self).ok_or(NumError::OutOfRange)
            }
        }

        impl FromStr for $name {
            type Err = NumError;

            fn from_str(text: &str) -> Result<Self, NumError> {
                $parse(text).map(Self)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                $write(f, self.0)
            }
        }
    };
}

i64_number!(
    /// A price in micro-units (1e-6) of the instrument's currency.
    Px,
    from_micros,
    micros,
    parse_decimal,
    write_decimal
);
i64_number!(
    /// A number of contracts: plus is long, minus is short.
    Qty,
    new,
    get,
    parse_integer,
    write_integer
);
i64_number!(
    /// A fraction in units of 1e-6 of 1.0: `0.03` is 3%.
    Pct,
    from_micros,
    micros,
    parse_decimal,
    write_decimal
);
i64_number!(
    /// The contract multiplier.
    Multiplier,
    new,
    get,
    parse_integer,
    write_integer
);
i64_number!(
    /// The value of an indicator as it is read, in millionths (05 §2). The unit is that of the
    /// indicator: an average has the unit of the price, an RSI of 70 is 70.
    Reading,
    from_millionths,
    millionths,
    parse_decimal,
    write_decimal
);

/// The currency of an amount. V2.0 accepts `USD` only (REQ-A-016).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CurrencyCode {
    #[serde(rename = "USD")]
    Usd,
}

impl FromStr for CurrencyCode {
    type Err = NumError;

    fn from_str(text: &str) -> Result<Self, NumError> {
        match text {
            "USD" => Ok(Self::Usd),
            _ => Err(NumError::UnsupportedCurrency),
        }
    }
}

impl fmt::Display for CurrencyCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Usd => "USD",
        })
    }
}

/// An amount in micro-units (1e-6) of its currency.
///
/// It has no `Display`, because the wire carries the amount and the currency as two texts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Money {
    micros: i128,
    currency: CurrencyCode,
}

impl Money {
    pub const fn from_micros(micros: i128, currency: CurrencyCode) -> Self {
        Self { micros, currency }
    }

    pub const fn micros(self) -> i128 {
        self.micros
    }

    pub const fn currency(self) -> CurrencyCode {
        self.currency
    }

    /// Reads the two texts of the wire.
    pub fn parse(amount: &str, currency: &str) -> Result<Self, NumError> {
        let currency = currency.parse()?;
        Ok(Self::from_micros(parse_decimal(amount)?, currency))
    }

    /// The amount as the wire writes it, without the currency.
    pub fn amount_text(self) -> String {
        decimal_text(self.micros)
    }

    pub fn checked_add(self, other: Self) -> Result<Self, NumError> {
        let currency = self.common_currency(other);
        let sum = self.micros.checked_add(other.micros);
        sum.map(|micros| Self::from_micros(micros, currency))
            .ok_or(NumError::OutOfRange)
    }

    pub fn checked_sub(self, other: Self) -> Result<Self, NumError> {
        let currency = self.common_currency(other);
        let difference = self.micros.checked_sub(other.micros);
        difference
            .map(|micros| Self::from_micros(micros, currency))
            .ok_or(NumError::OutOfRange)
    }

    pub fn checked_neg(self) -> Result<Self, NumError> {
        let negated = self.micros.checked_neg();
        negated
            .map(|micros| Self::from_micros(micros, self.currency))
            .ok_or(NumError::OutOfRange)
    }

    /// Two currencies are never mixed: with a second one this pattern no longer compiles, and
    /// whoever adds it must write the refusal.
    fn common_currency(self, other: Self) -> CurrencyCode {
        let (CurrencyCode::Usd, CurrencyCode::Usd) = (self.currency, other.currency);
        CurrencyCode::Usd
    }
}

/// How many trillionths make one millionth.
const MILLIONTH: i128 = 1_000_000;

/// A value inside the indicator library, in trillionths (11 §5a). It is never stored: a condition,
/// a screen and a record get its `Reading`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Carried(i128);

impl Carried {
    /// The `S` of 11 §5a: one, in trillionths.
    pub const SCALE: i128 = 1_000_000_000_000;

    pub const fn from_trillionths(trillionths: i128) -> Self {
        Self(trillionths)
    }

    pub const fn trillionths(self) -> i128 {
        self.0
    }

    /// The value as it leaves the library: rounded once more, by the same rule.
    pub fn read(self) -> Result<Reading, NumError> {
        let millionths = rounded(self.0, MILLIONTH)?;
        let millionths = i64::try_from(millionths).map_err(|_| NumError::OutOfRange)?;
        Ok(Reading::from_millionths(millionths))
    }

    /// The trillionths, for the place below a fraction line. A value that would read as zero
    /// millionths counts as zero there (11 §5a, point 5).
    pub fn as_divisor(self) -> Result<i128, NumError> {
        if rounded(self.0, MILLIONTH)? == 0 {
            Err(NumError::ZeroDivisor)
        } else {
            Ok(self.0)
        }
    }
}

impl From<Px> for Carried {
    fn from(price: Px) -> Self {
        Self(i128::from(price.micros()) * MILLIONTH)
    }
}

impl From<Reading> for Carried {
    fn from(reading: Reading) -> Self {
        Self(i128::from(reading.millionths()) * MILLIONTH)
    }
}

/// The mean price of so many contracts each, a half of a micro-dollar upwards (09 §3): the one place
/// that rounds a price. `None` when there are none.
pub fn average_price(parts: impl Iterator<Item = (i64, Px)>) -> Option<Px> {
    let (qty, paid) = parts.fold((0, 0), |(all, paid), (qty, px)| {
        let qty = i128::from(qty);
        (all + qty, paid + qty * i128::from(px.micros()))
    });
    // Of a short position both are below zero.
    let (qty, paid) = (qty.abs(), paid * qty.signum());
    let average = (2 * paid + qty).checked_div_euclid(2 * qty)?;
    i64::try_from(average).ok().map(Px::from_micros)
}

/// One named value of 11 §5a: a fraction whose two parts are exact, in trillionths. It is divided
/// once and rounded once.
///
/// `ZeroDivisor` says that there is no value. `OutOfRange` says so too, but is a defect that the
/// caller logs.
pub fn fraction(numerator: i128, denominator: i128) -> Result<Carried, NumError> {
    rounded(numerator, denominator).map(Carried)
}

/// The root of the whole fraction, rounded as `fraction` rounds. A part below zero is a defect:
/// `OutOfRange`.
pub fn root(numerator: i128, denominator: i128) -> Result<Carried, NumError> {
    if denominator == 0 {
        return Err(NumError::ZeroDivisor);
    }
    if numerator < 0 || denominator < 0 {
        return Err(NumError::OutOfRange);
    }
    let four_times = numerator.checked_mul(4).ok_or(NumError::OutOfRange)?;
    // Twice the root, without its rest: an odd one lies at a half or above it.
    let twice = (four_times / denominator).isqrt();
    Ok(Carried((twice + 1) / 2))
}

/// The one rounding of 11 §5a: to the nearest whole number, exactly half away from zero.
fn rounded(numerator: i128, denominator: i128) -> Result<i128, NumError> {
    if denominator == 0 {
        return Err(NumError::ZeroDivisor);
    }
    let whole = numerator.checked_div(denominator);
    let whole = whole.ok_or(NumError::OutOfRange)?;
    let rest = (numerator % denominator).unsigned_abs();
    if rest < denominator.unsigned_abs() - rest {
        return Ok(whole);
    }
    // Only a divisor of at least 2 leaves a rest, so there is room for one more.
    let same_sign = (numerator < 0) == (denominator < 0);
    Ok(if same_sign { whole + 1 } else { whole - 1 })
}

/// Reads `-`, digits, and up to six decimals after a point, as micro-units.
fn parse_decimal<T: FromStr>(text: &str) -> Result<T, NumError> {
    let (whole, fraction) = match text.split_once('.') {
        Some((whole, fraction)) if is_digits(fraction) => (whole, fraction),
        Some(_) => return Err(NumError::NotANumber),
        None => (text, ""),
    };
    if !is_integer(whole) {
        return Err(NumError::NotANumber);
    }
    if fraction.len() > 6 {
        return Err(NumError::TooManyDecimals);
    }
    // The digits are checked, so the only failure left is a value that does not fit.
    let micros = format!("{whole}{fraction:0<6}");
    micros.parse().map_err(|_| NumError::OutOfRange)
}

fn parse_integer(text: &str) -> Result<i64, NumError> {
    if !is_integer(text) {
        return Err(NumError::NotANumber);
    }
    text.parse().map_err(|_| NumError::OutOfRange)
}

fn is_integer(text: &str) -> bool {
    is_digits(text.strip_prefix('-').unwrap_or(text))
}

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// At least two decimals, and beyond the second no trailing zero.
fn decimal_text(micros: i128) -> String {
    let sign = if micros < 0 { "-" } else { "" };
    let size = micros.unsigned_abs();
    let (whole, fraction) = (size / 1_000_000, format!("{:06}", size % 1_000_000));
    let fraction = fraction.trim_end_matches('0');
    format!("{sign}{whole}.{fraction:0<2}")
}

// Both ignore the width, sign and precision of a format string: a number has one text.
fn write_decimal(f: &mut fmt::Formatter<'_>, micros: i64) -> fmt::Result {
    f.write_str(&decimal_text(i128::from(micros)))
}

fn write_integer(f: &mut fmt::Formatter<'_>, value: i64) -> fmt::Result {
    write!(f, "{value}")
}

#[cfg(test)]
mod tests {
    use super::NumError::{
        NotANumber, OutOfRange, TooManyDecimals, UnsupportedCurrency, ZeroDivisor,
    };
    use super::*;
    use proptest::prelude::*;

    const USD: CurrencyCode = CurrencyCode::Usd;
    const ONE: i128 = Carried::SCALE;

    /// The limits, small values (where the zeros of the text matter) and the whole range.
    fn every_i64() -> impl Strategy<Value = i64> {
        let small = -20_000_000..=20_000_000_i64;
        prop_oneof![Just(i64::MIN), Just(i64::MAX), small, any::<i64>()]
    }

    fn every_i128() -> impl Strategy<Value = i128> {
        let small = -20_000_000..=20_000_000_i128;
        prop_oneof![Just(i128::MIN), Just(i128::MAX), small, any::<i128>()]
    }

    /// Splits a decimal text into sign, whole part and fraction, and checks it is the canonical
    /// one: two to six decimals, no zero that could be left out, no negative zero.
    fn canonical_parts(text: &str) -> (&str, &str, &str) {
        let (sign, digits) = text.split_at(usize::from(text.starts_with('-')));
        let (whole, fraction) = digits.split_once('.').expect("a decimal point");
        assert!(whole == "0" || !whole.starts_with('0'), "{text}");
        assert!((2..=6).contains(&fraction.len()), "{text}");
        assert!(fraction.len() == 2 || !fraction.ends_with('0'), "{text}");
        assert_ne!(text, "-0.00");
        (sign, whole, fraction)
    }

    /// The same value with every zero that may be written.
    fn padded(text: &str) -> String {
        let (sign, whole, fraction) = canonical_parts(text);
        format!("{sign}00{whole}.{fraction:0<6}")
    }

    proptest! {
        #[test]
        fn t_a_016_px_and_pct_round_trip(micros in every_i64()) {
            let px = Px::from_micros(micros);
            prop_assert_eq!(px.micros(), micros);
            prop_assert_eq!(px.to_string().parse(), Ok(px));
            prop_assert_eq!(padded(&px.to_string()).parse(), Ok(px));
            let pct = Pct::from_micros(micros);
            prop_assert_eq!(pct.micros(), micros);
            prop_assert_eq!(pct.to_string(), px.to_string());
            prop_assert_eq!(pct.to_string().parse(), Ok(pct));
        }

        #[test]
        fn t_a_016_money_round_trips(micros in every_i128()) {
            let money = Money::from_micros(micros, USD);
            prop_assert_eq!((money.micros(), money.currency()), (micros, USD));
            let text = money.amount_text();
            prop_assert_eq!(Money::parse(&text, "USD"), Ok(money));
            prop_assert_eq!(Money::parse(&padded(&text), "USD"), Ok(money));
        }

        #[test]
        fn t_a_016_qty_and_multiplier_round_trip(value in every_i64()) {
            let (qty, multiplier) = (Qty::new(value), Multiplier::new(value));
            prop_assert_eq!((qty.get(), multiplier.get()), (value, value));
            prop_assert_eq!(qty.to_string(), value.to_string());
            prop_assert_eq!(qty.to_string().parse(), Ok(qty));
            prop_assert_eq!(multiplier.to_string(), value.to_string());
            prop_assert_eq!(multiplier.to_string().parse(), Ok(multiplier));
        }

        /// The exact result where it fits, the error where it does not.
        #[test]
        fn t_a_016_i64_arithmetic_is_exact_or_an_error(a in every_i64(), b in every_i64()) {
            let (wide_a, wide_b) = (i128::from(a), i128::from(b));
            let fits = |wide: i128| i64::try_from(wide).map_err(|_| OutOfRange);
            macro_rules! exact_or_error {
                ($($new:expr),*) => {$(
                    let (x, y) = ($new(a), $new(b));
                    prop_assert_eq!(x.checked_add(y), fits(wide_a + wide_b).map($new));
                    prop_assert_eq!(x.checked_sub(y), fits(wide_a - wide_b).map($new));
                    prop_assert_eq!(x.checked_neg(), fits(-wide_a).map($new));
                )*};
            }
            exact_or_error!(Px::from_micros, Pct::from_micros, Qty::new, Multiplier::new);
        }
    }

    #[test]
    fn t_a_016_decimal_text_and_micro_units() {
        for (micros, text) in [
            (2_400_000, "2.40"),
            (4_250_000, "4.25"),
            (-1_240_000_000, "-1240.00"),
            (30_000, "0.03"),
            (125_000, "0.125"),
            (1, "0.000001"),
            (-1, "-0.000001"),
            (0, "0.00"),
            (i64::MAX, "9223372036854.775807"),
            (i64::MIN, "-9223372036854.775808"),
        ] {
            assert_eq!(text.parse(), Ok(Px::from_micros(micros)));
            assert_eq!(Px::from_micros(micros).to_string(), text);
        }
        for (micros, text) in [
            (i128::MAX, "170141183460469231731687303715884.105727"),
            (i128::MIN, "-170141183460469231731687303715884.105728"),
        ] {
            let money = Money::from_micros(micros, USD);
            assert_eq!(Money::parse(text, "USD"), Ok(money));
            assert_eq!(money.amount_text(), text);
        }
        assert_eq!(format!("{:+.1}", Px::from_micros(4_250_000)), "4.25");
        assert_eq!(format!("{:+04}", Qty::new(5)), "5");
        for (text, micros) in [("5", 5_000_000), ("2.4", 2_400_000), ("-0.00", 0)] {
            assert_eq!(text.parse(), Ok(Px::from_micros(micros)));
        }
    }

    #[test]
    fn t_a_016_refused_decimal_text() {
        let refused = |text: &str, error| {
            assert_eq!(text.parse::<Px>(), Err(error), "{text:?}");
            assert_eq!(text.parse::<Pct>(), Err(error), "{text:?}");
            assert_eq!(Money::parse(text, "USD"), Err(error), "{text:?}");
        };
        for text in [
            "",
            "-",
            ".",
            "+1",
            "--1",
            "-+1",
            " 1",
            "1 ",
            "- 1",
            "1e3",
            "1,000",
            "1_000",
            ".5",
            "-.5",
            "5.",
            "1.2.3",
            "1.-2",
            "1.+2",
            "1.1234567x",
            "NaN",
            "inf",
            "0x10",
            "١",
        ] {
            refused(text, NotANumber);
        }
        for text in ["2.4000000", "0.0000001", "-1.1234567"] {
            refused(text, TooManyDecimals);
        }
        for text in [
            "170141183460469231731687303715884.105728",
            "-170141183460469231731687303715884.105729",
        ] {
            refused(text, OutOfRange);
        }
        for text in ["9223372036854.775808", "-9223372036854.775809"] {
            assert_eq!(text.parse::<Px>(), Err(OutOfRange));
            assert_eq!(text.parse::<Pct>(), Err(OutOfRange));
        }
    }

    #[test]
    fn t_a_016_refused_integer_text() {
        let refused = |text: &str, error| {
            assert_eq!(text.parse::<Qty>(), Err(error), "{text:?}");
            assert_eq!(text.parse::<Multiplier>(), Err(error), "{text:?}");
        };
        for text in [
            "", "-", "+1", "--1", "-+1", " 1", "1 ", "1.0", "1e3", "1,000", "١",
        ] {
            refused(text, NotANumber);
        }
        for text in ["9223372036854775808", "-9223372036854775809"] {
            refused(text, OutOfRange);
        }
    }

    #[test]
    fn t_a_016_any_currency_but_usd_is_refused() {
        assert_eq!(USD.to_string().parse(), Ok(USD));
        for text in ["", "usd", "USD ", "US", "USDT", "EUR"] {
            assert_eq!(text.parse::<CurrencyCode>(), Err(UnsupportedCurrency));
            assert_eq!(Money::parse("1.00", text), Err(UnsupportedCurrency));
        }
    }

    #[test]
    fn t_a_016_money_arithmetic_is_exact_or_an_error() {
        let money = |micros| Money::from_micros(micros, USD);
        let (one, min, max) = (money(1), money(i128::MIN), money(i128::MAX));
        assert_eq!(money(5).checked_add(money(3)), Ok(money(8)));
        assert_eq!(money(5).checked_sub(money(3)), Ok(money(2)));
        assert_eq!(money(5).checked_neg(), Ok(money(-5)));
        assert_eq!(max.checked_add(one), Err(OutOfRange));
        assert_eq!(min.checked_sub(one), Err(OutOfRange));
        assert_eq!(min.checked_neg(), Err(OutOfRange));
    }

    const fn carried(trillionths: i128) -> Carried {
        Carried::from_trillionths(trillionths)
    }

    fn price(text: &str) -> i128 {
        Carried::from(text.parse::<Px>().unwrap()).trillionths()
    }

    /// The carried digits and the text that is read.
    fn digits(value: Result<Carried, NumError>) -> (i128, String) {
        let value = value.unwrap();
        (value.trillionths(), value.read().unwrap().to_string())
    }

    // Provenance of the four examples: 11 §5a, worked by hand.
    #[test]
    fn example_1_of_11_an_ema_of_3() {
        let seed = fraction(price("4.00") + price("4.05") + price("4.15"), 3);
        assert_eq!(digits(seed), (4_066_666_666_667, "4.066667".to_owned()));
        let next = |close, previous: Result<Carried, NumError>| {
            fraction(2 * price(close) + 2 * previous.unwrap().trillionths(), 4)
        };
        let fourth = next("4.10", seed);
        assert_eq!(digits(fourth), (4_083_333_333_334, "4.083333".to_owned()));
        let fifth = next("4.00", fourth);
        assert_eq!(digits(fifth), (4_041_666_666_667, "4.041667".to_owned()));
    }

    #[test]
    fn example_2_of_11_moxy() {
        let difference = price("4.0215") - price("4.10");
        let atr = carried(price("0.12"));
        let mom = fraction(difference * ONE, atr.as_divisor().unwrap());
        assert_eq!(digits(mom), (-654_166_666_667, "-0.654167".to_owned()));
    }

    #[test]
    fn example_3_of_11_the_expected_move() {
        let year = fraction(price("6000.00") * price("0.15"), ONE).unwrap();
        assert_eq!(year.trillionths(), 900 * ONE);
        for (minutes, trillionths, shown) in [
            (390, 24_515_860_116_673, "24.51586"),
            (97, 12_226_459_069_161, "12.226459"),
        ] {
            let moved = root(year.trillionths().pow(2) * minutes, 365 * 1440);
            assert_eq!(digits(moved), (trillionths, shown.to_owned()));
        }
    }

    #[test]
    fn example_4_of_11_moxy_with_a_very_small_atr() {
        let difference = 4_000_000;
        let atr = carried(500_000);
        assert_eq!(atr.read(), Ok(Reading::from_millionths(1)));
        let mom = fraction(difference * ONE, atr.as_divisor().unwrap());
        assert_eq!(digits(mom), (8 * ONE, "8.00".to_owned()));
        let atr = carried(499_999);
        assert_eq!(atr.read(), Ok(Reading::from_millionths(0)));
        assert_eq!(atr.as_divisor(), Err(ZeroDivisor));
    }

    #[test]
    fn a_mean_price_goes_to_the_nearest_and_a_half_upwards() {
        for (parts, mean) in [
            (&[][..], None),
            (&[(0, 5)], None),
            (&[(3, 4_000_000)], Some(4_000_000)),
            (&[(1, 1), (1, 2)], Some(2)),
            (&[(2, 1), (1, 2)], Some(1)),
            (&[(1, 1), (2, 2)], Some(2)),
            // A short, and prices below zero.
            (&[(-1, 1), (-1, 2)], Some(2)),
            (&[(1, -1), (1, -2)], Some(-1)),
        ] {
            let of = parts.iter().map(|&(qty, px)| (qty, Px::from_micros(px)));
            assert_eq!(average_price(of), mean.map(Px::from_micros), "{parts:?}");
        }
    }

    #[test]
    fn a_fraction_goes_to_the_nearest_and_a_half_away_from_zero() {
        for (numerator, denominator, rounded) in [
            (0, 7, 0),
            (6, 3, 2),
            (7, 3, 2),
            (8, 3, 3),
            (1, 2, 1),
            (3, 2, 2),
            (5, 2, 3),
            (499, 1000, 0),
            (500, 1000, 1),
            (501, 1000, 1),
        ] {
            for (n, d, expected) in [
                (numerator, denominator, rounded),
                (-numerator, denominator, -rounded),
                (numerator, -denominator, -rounded),
                (-numerator, -denominator, rounded),
            ] {
                assert_eq!(fraction(n, d), Ok(carried(expected)), "{n} / {d}");
            }
        }
    }

    #[test]
    fn a_carried_value_is_rounded_once_more_when_it_is_read() {
        for (trillionths, millionths) in [
            (0, 0),
            (499_999, 0),
            (500_000, 1),
            (1_499_999, 1),
            (1_500_000, 2),
        ] {
            for sign in [1, -1] {
                let read = carried(sign * trillionths).read();
                let expected = i64::try_from(sign).unwrap() * millionths;
                assert_eq!(read, Ok(Reading::from_millionths(expected)));
            }
        }
    }

    #[test]
    fn a_divisor_that_reads_as_zero_is_zero() {
        for trillionths in [0, 1, 499_999, -499_999] {
            assert_eq!(carried(trillionths).as_divisor(), Err(ZeroDivisor));
        }
        // One that is too large to be read still divides.
        for trillionths in [500_000, -500_000, ONE, i128::MAX, i128::MIN] {
            assert_eq!(carried(trillionths).as_divisor(), Ok(trillionths));
        }
        assert_eq!(fraction(1, 0), Err(ZeroDivisor));
        assert_eq!(root(1, 0), Err(ZeroDivisor));
        assert_eq!(root(i128::MAX, 0), Err(ZeroDivisor));
    }

    /// An overflow is a defect and never the same answer as a market in which nothing moves.
    #[test]
    fn what_does_not_fit_is_out_of_range_and_never_wraps() {
        assert_eq!(fraction(i128::MIN, -1), Err(OutOfRange));
        assert_eq!(fraction(i128::MIN, 1), Ok(carried(i128::MIN)));
        assert_eq!(fraction(i128::MAX, 1), Ok(carried(i128::MAX)));
        assert_eq!(fraction(i128::MIN, i128::MIN), Ok(carried(1)));
        assert_eq!(fraction(i128::MAX, i128::MIN), Ok(carried(-1)));

        let last = i128::from(i64::MAX) * 1_000_000;
        let first = i128::from(i64::MIN) * 1_000_000;
        assert_eq!(
            carried(last + 499_999).read(),
            Ok(Reading::from_millionths(i64::MAX))
        );
        assert_eq!(carried(last + 500_000).read(), Err(OutOfRange));
        assert_eq!(
            carried(first - 499_999).read(),
            Ok(Reading::from_millionths(i64::MIN))
        );
        assert_eq!(carried(first - 500_000).read(), Err(OutOfRange));

        assert!(root(i128::MAX / 4, 1).is_ok());
        assert_eq!(root(i128::MAX / 4 + 1, 1), Err(OutOfRange));
        for (n, d) in [(-1, 1), (-1, 100), (4, -1), (-4, -1), (i128::MIN, 1)] {
            assert_eq!(root(n, d), Err(OutOfRange), "{n} / {d}");
        }
    }

    proptest! {
        /// Against the definition: no whole number is nearer, and a half went away from zero.
        #[test]
        fn a_fraction_is_the_nearest_whole_number(
            n in -1_000_000_000_000_i128..=1_000_000_000_000,
            d in prop_oneof![1..=50_i128, 1..=1_000_000_000_i128],
        ) {
            let quotient = fraction(n, d).unwrap().trillionths();
            let twice_the_rest = 2 * (n - quotient * d);
            prop_assert!(twice_the_rest.abs() <= d);
            if twice_the_rest.abs() == d {
                prop_assert!(quotient.abs() * d > n.abs());
            }
        }

        /// Against the definition: `r` is the root rounded when (2r - 1)² <= 4n/d < (2r + 1)².
        #[test]
        fn a_root_is_the_nearest_whole_number(
            n in prop_oneof![0..=200_i128, 0..=1_000_000_000_000_000_000_000_i128],
            d in prop_oneof![1..=9_i128, 1..=1_000_000_i128],
        ) {
            let r = root(n, d).unwrap().trillionths();
            prop_assert!(r == 0 || (2 * r - 1).pow(2) * d <= 4 * n);
            prop_assert!(4 * n < (2 * r + 1).pow(2) * d);
        }

        #[test]
        fn a_price_enters_exactly(micros in every_i64()) {
            let value = Carried::from(Px::from_micros(micros));
            prop_assert_eq!(value.trillionths(), i128::from(micros) * 1_000_000);
            prop_assert_eq!(value.read(), Ok(Reading::from_millionths(micros)));
            prop_assert_eq!(Carried::from(Reading::from_millionths(micros)), value);
        }
    }

    /// With the lint at the top of the file, every float needs one of these names.
    #[test]
    fn t_a_016_no_float_type_in_this_file() {
        for bits in [32_u8, 64] {
            assert!(!include_str!("num.rs").contains(&format!("f{bits}")));
        }
    }
}
