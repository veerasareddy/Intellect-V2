//! The averages under the indicators, and the few steps that every one of them is made of
//! (11 §5a). The one rounding stands in `core`.

use intellect_core::num::{Carried, NumError, Reading, fraction};
use std::collections::VecDeque;

/// Why an indicator has no value on a bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    /// There are too few bars, an input has no value, or a divisor reads as zero.
    Unknown,
    /// A step does not fit its number: a defect that the log names.
    Overflow,
}

impl From<NumError> for Missing {
    fn from(error: NumError) -> Self {
        match error {
            NumError::ZeroDivisor => Self::Unknown,
            _ => Self::Overflow,
        }
    }
}

pub type Value = Result<Carried, Missing>;

/// An exact step. One that does not fit never wraps round.
pub fn exact(step: Option<i128>) -> Result<i128, Missing> {
    step.ok_or(Missing::Overflow)
}

pub fn difference(value: Value, less: Value) -> Value {
    let step = value?.trillionths().checked_sub(less?.trillionths());
    Ok(Carried::from_trillionths(exact(step)?))
}

/// `factor × part ÷ whole`, of carried values.
pub fn quotient(factor: i128, part: i128, whole: Carried) -> Value {
    let whole = whole.as_divisor()?;
    Ok(fraction(exact(factor.checked_mul(part))?, whole)?)
}

pub fn read(value: Value) -> Result<Reading, Missing> {
    Ok(value?.read()?)
}

/// The last n inputs. All of them have a value: one without empties the window.
#[derive(Debug)]
pub struct Window {
    length: u32,
    inputs: VecDeque<i128>,
    sum: i128,
}

impl Window {
    pub fn new(length: u32) -> Self {
        Self {
            length,
            inputs: VecDeque::new(),
            sum: 0,
        }
    }

    /// The sum of the last n inputs, as soon as there are so many.
    pub fn push(&mut self, input: Result<i128, Missing>) -> Result<i128, Missing> {
        match input.and_then(|input| self.slide(input)) {
            Ok(true) => Ok(self.sum),
            Ok(false) => Err(Missing::Unknown),
            Err(missing) => {
                *self = Self::new(self.length);
                Err(missing)
            }
        }
    }

    fn slide(&mut self, input: i128) -> Result<bool, Missing> {
        let length = usize::try_from(self.length).unwrap_or(usize::MAX);
        self.inputs.push_back(input);
        self.sum = exact(self.sum.checked_add(input))?;
        if self.inputs.len() > length {
            let oldest = self.inputs.pop_front().unwrap_or_default();
            self.sum = exact(self.sum.checked_sub(oldest))?;
        }
        Ok(self.inputs.len() == length)
    }

    /// The oldest first.
    pub fn inputs(&self) -> impl Iterator<Item = i128> {
        self.inputs.iter().copied()
    }

    /// SMA(n), and the seed of every average.
    pub fn mean(&mut self, input: Value) -> Value {
        let sum = self.push(input.map(Carried::trillionths))?;
        Ok(fraction(sum, self.length.into())?)
    }

    /// WMA(n): the newest input counts n times and the oldest once.
    pub fn weighted_mean(&mut self, input: Value) -> Value {
        self.push(input.map(Carried::trillionths))?;
        let mut sum: i128 = 0;
        for (weight, input) in (1..).zip(self.inputs()) {
            let part = exact(input.checked_mul(weight))?;
            sum = exact(sum.checked_add(part))?;
        }
        let length = i128::from(self.length);
        Ok(fraction(sum, length * (length + 1) / 2)?)
    }
}

/// An average that feeds on its own last value. After an input without a value it begins again from
/// its seed.
#[derive(Debug)]
pub struct Average {
    length: u32,
    /// How often the newest input counts beside `n − 1` times the last value.
    weight: i128,
    seed: Window,
    last: Option<Carried>,
}

impl Average {
    /// EMA(n).
    pub fn exponential(length: u32) -> Self {
        Self::new(length, 2)
    }

    pub fn wilder(length: u32) -> Self {
        Self::new(length, 1)
    }

    fn new(length: u32, weight: i128) -> Self {
        Self {
            length,
            weight,
            seed: Window::new(length),
            last: None,
        }
    }

    pub fn push(&mut self, input: Value) -> Value {
        let value = match self.last {
            Some(last) => input.and_then(|input| self.next(input, last)),
            None => self.seed.mean(input),
        };
        if value.is_ok() {
            self.seed = Window::new(self.length);
        }
        self.last = value.ok();
        value
    }

    fn next(&self, input: Carried, last: Carried) -> Value {
        let of_last = i128::from(self.length) - 1;
        let new = exact(input.trillionths().checked_mul(self.weight))?;
        let old = exact(last.trillionths().checked_mul(of_last))?;
        let sum = exact(new.checked_add(old))?;
        Ok(fraction(sum, of_last + self.weight)?)
    }
}
