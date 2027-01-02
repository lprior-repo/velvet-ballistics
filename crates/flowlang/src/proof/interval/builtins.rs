//! Interval forms of the numeric built-ins in "Facts about results".

use super::{ArithmeticError, Interval, canonical_zero};

/// A numeric built-in cannot produce an admissible result.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BuiltinError {
    /// A result is outside its required finite kind.
    Overflow,
    /// An operand is outside the built-in's domain.
    Range,
    /// A divisor can be zero.
    ZeroDivisor,
}

impl From<ArithmeticError> for BuiltinError {
    fn from(error: ArithmeticError) -> Self {
        match error {
            ArithmeticError::Overflow => Self::Overflow,
            ArithmeticError::ZeroDivisor => Self::ZeroDivisor,
        }
    }
}

impl From<BuiltinError> for String {
    fn from(error: BuiltinError) -> Self {
        match error {
            BuiltinError::Overflow => "built-in overflow".into(),
            BuiltinError::Range => "built-in operand range".into(),
            BuiltinError::ZeroDivisor => "built-in zero divisor".into(),
        }
    }
}

fn finite_endpoint(value: f64) -> Result<f64, BuiltinError> {
    if value.is_finite() {
        Ok(canonical_zero(value))
    } else {
        Err(BuiltinError::Overflow)
    }
}

fn decimal_float(text: String) -> Result<f64, BuiltinError> {
    match text.parse::<f64>() {
        Ok(value) => finite_endpoint(value),
        Err(_) => Err(BuiltinError::Overflow),
    }
}

fn integer(value: f64) -> Result<i64, BuiltinError> {
    // Fixed notation with zero places is exact for an already integral binary64.
    match format!("{value:.0}").parse::<i64>() {
        Ok(value) => Ok(value),
        Err(_) => Err(BuiltinError::Overflow),
    }
}

fn integer_interval(lo: f64, hi: f64) -> Result<(i64, i64), BuiltinError> {
    Ok((integer(lo)?, integer(hi)?))
}

fn scientific_exponent(value: f64) -> Result<i32, BuiltinError> {
    let text = format!("{value:e}");
    let (_, exponent) = text.split_once('e').ok_or(BuiltinError::Range)?;
    exponent.parse::<i32>().map_err(|_| BuiltinError::Range)
}

impl Interval {
    /// Correctly rounded square root at both endpoints.
    pub fn sqrt_interval(self) -> Result<Self, BuiltinError> {
        let Some((lo, hi)) = self.endpoints() else {
            return Ok(Self::EMPTY);
        };
        if lo < 0.0 {
            return Err(BuiltinError::Range);
        }
        Self::new(finite_endpoint(lo.sqrt())?, finite_endpoint(hi.sqrt())?)
            .ok_or(BuiltinError::Range)
    }

    /// Converts an inclusive signed 64-bit integer range to nearest binary64.
    pub fn to_float(lo: i64, hi: i64) -> Result<Self, BuiltinError> {
        if lo > hi {
            return Ok(Self::EMPTY);
        }
        let lower = decimal_float(lo.to_string())?;
        let upper = decimal_float(hi.to_string())?;
        Self::new(lower, upper).ok_or(BuiltinError::Range)
    }

    /// Floors both endpoints and checks that every result fits `int`.
    pub fn floor_interval(self) -> Result<(i64, i64), BuiltinError> {
        let Some((lo, hi)) = self.endpoints() else {
            return Err(BuiltinError::Range);
        };
        integer_interval(lo.floor(), hi.floor())
    }

    /// Ceils both endpoints and checks that every result fits `int`.
    pub fn ceil_interval(self) -> Result<(i64, i64), BuiltinError> {
        let Some((lo, hi)) = self.endpoints() else {
            return Err(BuiltinError::Range);
        };
        integer_interval(lo.ceil(), hi.ceil())
    }

    /// Rounds both endpoints to nearest integers, ties to even.
    pub fn round_interval(self) -> Result<(i64, i64), BuiltinError> {
        let Some((lo, hi)) = self.endpoints() else {
            return Err(BuiltinError::Range);
        };
        integer_interval(lo.round_ties_even(), hi.round_ties_even())
    }

    /// Rounds to `d` decimal places, ties to even on the exact value.
    pub fn round_to_interval(self, d: i32) -> Result<Self, BuiltinError> {
        if !(-15..=15).contains(&d) {
            return Err(BuiltinError::Range);
        }
        let Some((lo, hi)) = self.endpoints() else {
            return Ok(Self::EMPTY);
        };
        let round = |value: f64| -> Result<f64, BuiltinError> {
            if d >= 0 {
                let precision = usize::try_from(d).map_err(|_| BuiltinError::Range)?;
                return decimal_float(format!("{value:.precision$}"));
            }
            if value == 0.0 {
                return Ok(0.0);
            }
            let precision = scientific_exponent(value)?
                .checked_add(d)
                .ok_or(BuiltinError::Range)?;
            if precision < 0 {
                return Ok(0.0);
            }
            let precision = usize::try_from(precision).map_err(|_| BuiltinError::Range)?;
            decimal_float(format!("{value:.precision$e}"))
        };
        Self::new(round(lo)?, round(hi)?).ok_or(BuiltinError::Range)
    }

    /// Absolute value by sign cases.
    pub fn abs_interval(self) -> Self {
        let Some((lo, hi)) = self.endpoints() else {
            return Self::EMPTY;
        };
        if lo >= 0.0 {
            return self;
        }
        if hi <= 0.0 {
            return self.neg_interval();
        }
        match Self::new(0.0, (-lo).max(hi)) {
            Some(interval) => interval,
            None => Self::EMPTY,
        }
    }

    /// The lesser of two values at every pair of operands.
    pub fn min_interval(self, rhs: Self) -> Self {
        match (self.endpoints(), rhs.endpoints()) {
            (Some((a, b)), Some((c, d))) => match Self::new(a.min(c), b.min(d)) {
                Some(interval) => interval,
                None => Self::EMPTY,
            },
            _ => Self::EMPTY,
        }
    }

    /// The greater of two values at every pair of operands.
    pub fn max_interval(self, rhs: Self) -> Self {
        match (self.endpoints(), rhs.endpoints()) {
            (Some((a, b)), Some((c, d))) => match Self::new(a.max(c), b.max(d)) {
                Some(interval) => interval,
                None => Self::EMPTY,
            },
            _ => Self::EMPTY,
        }
    }

    /// Clamps an interval to ordered inclusive bounds.
    pub fn clamp_interval(self, lo: Self, hi: Self) -> Result<Self, BuiltinError> {
        let (Some((_, lo_hi)), Some((hi_lo, _))) = (lo.endpoints(), hi.endpoints()) else {
            return Ok(Self::EMPTY);
        };
        if lo_hi > hi_lo {
            return Err(BuiltinError::Range);
        }
        Ok(self.max_interval(lo).min_interval(hi))
    }

    /// Bounds an average by the item extrema and checks the total for overflow.
    pub fn average_interval(self, count: u32) -> Result<Self, BuiltinError> {
        if count == 0 {
            return Err(BuiltinError::Range);
        }
        let count_float = f64::from(count);
        let count_interval = Self::singleton(count_float).ok_or(BuiltinError::Range)?;
        let total = self.mul_interval(count_interval)?;
        let average = total.div_interval(count_interval)?;
        // The specified extremum fact is tighter than a generic total/division bound.
        Ok(average.meet(self))
    }
}

#[cfg(test)]
mod tests {
    use super::{BuiltinError, Interval};

    fn interval(lo: f64, hi: f64) -> Result<Interval, String> {
        Interval::new(lo, hi).ok_or_else(|| "valid test interval".into())
    }

    #[test]
    fn monotonic_builtins_cover_both_endpoints() -> Result<(), String> {
        let values = interval(0.0, 9.0)?;
        if values.sqrt_interval()?.endpoints() != Some((0.0, 3.0)) {
            return Err("sqrt".into());
        }
        if values.floor_interval()? != (0, 9) || values.ceil_interval()? != (0, 9) {
            return Err("integer rounding".into());
        }
        let halves = interval(0.5, 2.5)?;
        if halves.round_interval()? != (0, 2) {
            return Err("ties to even".into());
        }
        if Interval::to_float(i64::MAX, i64::MAX)?.endpoints()
            != Some((9_223_372_036_854_775_808.0, 9_223_372_036_854_775_808.0))
        {
            return Err("to_float ties to even".into());
        }
        Ok(())
    }

    #[test]
    fn decimal_rounding_uses_the_exact_value() -> Result<(), String> {
        let values = interval(2.5, 3.5)?;
        if values.round_to_interval(0)?.endpoints() != Some((2.0, 4.0)) {
            return Err("decimal ties to even".into());
        }
        let values = interval(250.0, 350.0)?;
        if values.round_to_interval(-2)?.endpoints() != Some((200.0, 400.0)) {
            return Err("negative decimal places".into());
        }
        // The exact value is below 1.005, although multiplying first can round it up.
        let below = f64::from_bits(0x3ff0_147a_e147_ae13);
        let rounded = interval(below, below)?.round_to_interval(2)?;
        if rounded.endpoints() != Some((1.0, 1.0)) {
            return Err("exact decimal rounding".into());
        }
        Ok(())
    }

    #[test]
    fn domains_and_integer_fit_are_refused() -> Result<(), String> {
        if interval(-1.0, 1.0)?.sqrt_interval() != Err(BuiltinError::Range) {
            return Err("negative sqrt".into());
        }
        if interval(0.0, 1.0)?.round_to_interval(16) != Err(BuiltinError::Range) {
            return Err("decimal range".into());
        }
        let huge = interval(9_223_372_036_854_775_808.0, 9_223_372_036_854_775_808.0)?;
        if huge.floor_interval() != Err(BuiltinError::Overflow) {
            return Err("integer fit".into());
        }
        Ok(())
    }

    #[test]
    fn case_builtins_cover_extrema() -> Result<(), String> {
        let values = interval(-3.0, 2.0)?;
        if values.abs_interval().endpoints() != Some((0.0, 3.0)) {
            return Err("abs".into());
        }
        if values.min_interval(interval(0.0, 4.0)?).endpoints() != Some((-3.0, 2.0)) {
            return Err("min".into());
        }
        if values.max_interval(interval(0.0, 4.0)?).endpoints() != Some((0.0, 4.0)) {
            return Err("max".into());
        }
        let clamped = values.clamp_interval(interval(-1.0, -1.0)?, interval(1.0, 1.0)?)?;
        if clamped.endpoints() != Some((-1.0, 1.0)) {
            return Err("clamp".into());
        }
        if values.average_interval(2)?.endpoints() != Some((-3.0, 2.0)) {
            return Err("average extrema".into());
        }
        Ok(())
    }
}
