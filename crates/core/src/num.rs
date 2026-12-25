//! Prices, quantities, money, percentages and multipliers as fixed-point integers (05 §2).
//!
//! The text of a number is its wire form. Reading refuses what it cannot hold exactly; nothing is
//! rounded.

// No float, tests included (REQ-A-016): a literal that would become one by default is refused
// here, and a test looks for the names of the float types.
#![deny(clippy::default_numeric_fallback)]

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
}

impl fmt::Display for NumError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotANumber => "the text is not a number of the expected form",
            Self::TooManyDecimals => "the number has more than six decimals",
            Self::OutOfRange => "the number is out of range",
            Self::UnsupportedCurrency => "the currency is not USD",
        })
    }
}

impl Error for NumError {}

/// Half of an amount.
pub fn half(amount: f64) -> f64 {
    amount / 2.0
}

/// The one definition of the types that are a single `i64`.
macro_rules! i64_number {
    ($(#[$doc:meta])* $name:ident, $new:ident, $get:ident, $parse:ident, $write:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

/// The currency of an amount. V2.0 accepts `USD` only (REQ-A-016).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CurrencyCode {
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    use super::NumError::{NotANumber, OutOfRange, TooManyDecimals, UnsupportedCurrency};
    use super::*;
    use proptest::prelude::*;

    const USD: CurrencyCode = CurrencyCode::Usd;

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

    /// With the lint at the top of the file, every float needs one of these names.
    #[test]
    fn t_a_016_no_float_type_in_this_file() {
        for bits in [32_u8, 64] {
            assert!(!include_str!("num.rs").contains(&format!("f{bits}")));
        }
    }
}
