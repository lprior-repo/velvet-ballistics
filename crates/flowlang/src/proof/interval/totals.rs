//! Bounds for totals of binary64 values.

use super::{ArithmeticError, BuiltinError, Interval};

/// The greatest number of floats in the total rule.
pub const MAX_TOTAL_COUNT: u32 = 1 << 20;

/// Exactly `1 + 2^-32`, the allowance in "Symbolic values".
const TOTAL_FACTOR: f64 = f64::from_bits(0x3ff0_0000_0010_0000);

/// A total violates the count or finite-result rule.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TotalError {
    /// More than 2^20 floats.
    TooMany,
    /// The bound is not finite.
    Overflow,
    /// The magnitude is negative or not finite.
    Range,
}

impl From<TotalError> for BuiltinError {
    fn from(error: TotalError) -> Self {
        match error {
            TotalError::TooMany | TotalError::Range => Self::Range,
            TotalError::Overflow => Self::Overflow,
        }
    }
}

impl From<TotalError> for String {
    fn from(error: TotalError) -> Self {
        match error {
            TotalError::TooMany => "float total count".into(),
            TotalError::Overflow => "float total overflow".into(),
            TotalError::Range => "float total magnitude".into(),
        }
    }
}

impl From<ArithmeticError> for TotalError {
    fn from(error: ArithmeticError) -> Self {
        match error {
            ArithmeticError::Overflow | ArithmeticError::ZeroDivisor => Self::Overflow,
        }
    }
}

impl Interval {
    /// The symmetric bound for every partial total of `count` floats of magnitude at most `m`.
    ///
    /// The result contains `-count*m*(1+2^-32)` through the positive bound.
    pub fn bounded_total(m: f64, count: u32) -> Result<Self, TotalError> {
        if count > MAX_TOTAL_COUNT {
            return Err(TotalError::TooMany);
        }
        if !m.is_finite() || m < 0.0 {
            return Err(TotalError::Range);
        }
        if count == 0 || m == 0.0 {
            return Self::singleton(0.0).ok_or(TotalError::Range);
        }
        let count_value = f64::from(count);
        let product = Self::singleton(m)
            .ok_or(TotalError::Range)?
            .mul_interval(Self::singleton(count_value).ok_or(TotalError::Range)?)?;
        let factor = Self::singleton(TOTAL_FACTOR).ok_or(TotalError::Range)?;
        let bound = product.mul_interval(factor)?;
        let Some((_, upper)) = bound.endpoints() else {
            return Ok(Self::EMPTY);
        };
        Self::new(-upper, upper).ok_or(TotalError::Overflow)
    }
}

#[cfg(test)]
mod tests {
    use super::{Interval, MAX_TOTAL_COUNT, TotalError};

    #[test]
    fn total_bound_contains_repeated_addition() -> Result<(), String> {
        let bound = Interval::bounded_total(1.0, 2)?;
        let one = Interval::singleton(1.0).ok_or("one")?;
        let total = one.add_interval(one)?;
        let endpoints = bound.endpoints().ok_or("nonempty bound")?;
        if !bound.contains(2.0 + 2.0 * 2.0_f64.powi(-32)) {
            return Err("specified bound".into());
        }
        if endpoints.0 > 0.0 || !bound.contains(total.endpoints().ok_or("total")?.0) {
            return Err("partial total containment".into());
        }
        Ok(())
    }

    #[test]
    fn total_count_limit_and_overflow_are_refused() -> Result<(), String> {
        if Interval::bounded_total(1.0, MAX_TOTAL_COUNT).is_err() {
            return Err("count at limit".into());
        }
        if Interval::bounded_total(1.0, MAX_TOTAL_COUNT + 1) != Err(TotalError::TooMany) {
            return Err("count past limit".into());
        }
        if Interval::bounded_total(f64::MAX, 2) != Err(TotalError::Overflow) {
            return Err("infinite bound".into());
        }
        if Interval::bounded_total(-1.0, 1) != Err(TotalError::Range) {
            return Err("negative magnitude".into());
        }
        if Interval::bounded_total(1.0, 0)?.endpoints() != Some((0.0, 0.0)) {
            return Err("empty total".into());
        }
        Ok(())
    }
}
