//! Binary64 arithmetic with outward-rounded interval endpoints.

use super::{Interval, canonical_zero};

/// A reason that a floating-point operation cannot be admitted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArithmeticError {
    /// A rounded result is infinite.
    Overflow,
    /// The divisor interval contains zero.
    ZeroDivisor,
}

impl From<ArithmeticError> for String {
    fn from(error: ArithmeticError) -> Self {
        match error {
            ArithmeticError::Overflow => "arithmetic overflow".into(),
            ArithmeticError::ZeroDivisor => "zero divisor".into(),
        }
    }
}

#[derive(Clone, Copy)]
struct Rounded {
    value: f64,
    exact: bool,
}

impl Rounded {
    fn interval(self, lower: bool) -> Interval {
        let endpoint = if self.exact {
            canonical_zero(self.value)
        } else {
            let adjacent = if lower {
                self.value.next_down()
            } else {
                self.value.next_up()
            };
            if adjacent.is_finite() {
                canonical_zero(adjacent)
            } else {
                canonical_zero(self.value)
            }
        };
        match Interval::singleton(endpoint) {
            Some(interval) => interval,
            None => Interval::EMPTY,
        }
    }
}

fn addition(a: f64, b: f64) -> Result<Rounded, ArithmeticError> {
    let value = a + b;
    if !value.is_finite() {
        return Err(ArithmeticError::Overflow);
    }
    // TwoSum's error is zero exactly when the rounded sum is the exact sum.
    let b_virtual = value - a;
    let error = (a - (value - b_virtual)) + (b - b_virtual);
    Ok(Rounded {
        value,
        exact: error == 0.0,
    })
}

fn binary_parts(value: f64) -> Option<(u64, i32)> {
    let bits = value.abs().to_bits();
    let encoded_exponent = (bits >> 52) & 0x7ff;
    let fraction = bits & 0x000f_ffff_ffff_ffff;
    if encoded_exponent == 0 {
        return Some((fraction, -1074));
    }
    let mantissa = (1_u64 << 52) | fraction;
    let exponent = i32::try_from(encoded_exponent)
        .ok()?
        .checked_sub(1023)?
        .checked_sub(52)?;
    Some((mantissa, exponent))
}

fn canonical_parts(mantissa: u128, exponent: i32) -> Option<(u128, i32)> {
    if mantissa == 0 {
        return Some((0, 0));
    }
    let zeros = mantissa.trailing_zeros();
    let shift = i32::try_from(zeros).ok()?;
    Some((mantissa >> zeros, exponent.checked_add(shift)?))
}

/// Tests the exact real identity `a * b == expected`, without a rounded residual.
fn product_equals(a: f64, b: f64, expected: f64) -> bool {
    let (Some((ma, ea)), Some((mb, eb)), Some((m, e))) =
        (binary_parts(a), binary_parts(b), binary_parts(expected))
    else {
        return false;
    };
    let Some(product) = u128::from(ma).checked_mul(u128::from(mb)) else {
        return false;
    };
    let Some(exponent) = ea.checked_add(eb) else {
        return false;
    };
    match (
        canonical_parts(product, exponent),
        canonical_parts(u128::from(m), e),
    ) {
        (Some(left), Some(right)) => left == right,
        _ => false,
    }
}

fn multiplication(a: f64, b: f64) -> Result<Rounded, ArithmeticError> {
    let value = a * b;
    if !value.is_finite() {
        return Err(ArithmeticError::Overflow);
    }
    let exact = product_equals(a, b, value);
    Ok(Rounded { value, exact })
}

fn division(a: f64, b: f64) -> Result<Rounded, ArithmeticError> {
    let value = a / b;
    if !value.is_finite() {
        return Err(ArithmeticError::Overflow);
    }
    let exact = product_equals(value, b, a);
    Ok(Rounded { value, exact })
}

impl Interval {
    /// Adds two intervals, rounding each extreme outward to binary64.
    pub fn add_interval(self, rhs: Self) -> Result<Self, ArithmeticError> {
        let (Some((a, b)), Some((c, d))) = (self.endpoints(), rhs.endpoints()) else {
            return Ok(Self::EMPTY);
        };
        let lo = addition(a, c)?.interval(true);
        let hi = addition(b, d)?.interval(false);
        Ok(lo.join(hi))
    }

    /// Subtracts two intervals, rounding each extreme outward to binary64.
    pub fn sub_interval(self, rhs: Self) -> Result<Self, ArithmeticError> {
        let (Some((a, b)), Some((c, d))) = (self.endpoints(), rhs.endpoints()) else {
            return Ok(Self::EMPTY);
        };
        let lo = addition(a, -d)?.interval(true);
        let hi = addition(b, -c)?.interval(false);
        Ok(lo.join(hi))
    }

    /// Multiplies two intervals using all four endpoint products.
    pub fn mul_interval(self, rhs: Self) -> Result<Self, ArithmeticError> {
        let (Some((a, b)), Some((c, d))) = (self.endpoints(), rhs.endpoints()) else {
            return Ok(Self::EMPTY);
        };
        let mut result = Self::EMPTY;
        for (x, y) in [(a, c), (a, d), (b, c), (b, d)] {
            let rounded = multiplication(x, y)?;
            result = result
                .join(rounded.interval(true))
                .join(rounded.interval(false));
        }
        Ok(result)
    }

    /// Divides two intervals. A divisor interval containing zero is refused.
    pub fn div_interval(self, rhs: Self) -> Result<Self, ArithmeticError> {
        let (Some((a, b)), Some((c, d))) = (self.endpoints(), rhs.endpoints()) else {
            return Ok(Self::EMPTY);
        };
        if c <= 0.0 && 0.0 <= d {
            return Err(ArithmeticError::ZeroDivisor);
        }
        let mut result = Self::EMPTY;
        for (x, y) in [(a, c), (a, d), (b, c), (b, d)] {
            let rounded = division(x, y)?;
            result = result
                .join(rounded.interval(true))
                .join(rounded.interval(false));
        }
        Ok(result)
    }

    /// Negates an interval exactly, exchanging its endpoints.
    pub fn neg_interval(self) -> Self {
        match self.endpoints() {
            Some((lo, hi)) => match Self::new(-hi, -lo) {
                Some(interval) => interval,
                None => Self::EMPTY,
            },
            None => Self::EMPTY,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ArithmeticError, Interval};

    fn interval(lo: f64, hi: f64) -> Result<Interval, String> {
        Interval::new(lo, hi).ok_or_else(|| "valid test interval".into())
    }

    #[test]
    fn exact_arithmetic_accepts_spec_examples() -> Result<(), String> {
        let one = interval(1.0, 1.0)?;
        let two = interval(2.0, 2.0)?;
        let six = interval(6.0, 6.0)?;
        if one.add_interval(two)? != interval(3.0, 3.0)? {
            return Err("exact addition".into());
        }
        if six.sub_interval(two)? != interval(4.0, 4.0)? {
            return Err("exact subtraction".into());
        }
        if two.mul_interval(interval(3.0, 3.0)?)? != six {
            return Err("exact multiplication".into());
        }
        if six.div_interval(interval(3.0, 3.0)?)? != two {
            return Err("exact division".into());
        }
        Ok(())
    }

    #[test]
    fn overflow_and_zero_divisor_are_refused() -> Result<(), String> {
        let max = interval(f64::MAX, f64::MAX)?;
        if max.add_interval(max) != Err(ArithmeticError::Overflow) {
            return Err("addition overflow".into());
        }
        if max.mul_interval(interval(2.0, 2.0)?) != Err(ArithmeticError::Overflow) {
            return Err("multiplication overflow".into());
        }
        let one = interval(1.0, 1.0)?;
        if one.div_interval(interval(-1.0, 1.0)?) != Err(ArithmeticError::ZeroDivisor) {
            return Err("zero divisor".into());
        }
        if one.div_interval(interval(0.0, 0.0)?) != Err(ArithmeticError::ZeroDivisor) {
            return Err("literal zero divisor".into());
        }
        Ok(())
    }

    #[test]
    fn inexact_results_are_rounded_outward() -> Result<(), String> {
        let one = interval(1.0, 1.0)?;
        let tiny = interval(f64::from_bits(1), f64::from_bits(1))?;
        let sum = one.add_interval(
            one.div_interval(interval(2.0, 2.0)?)?
                .div_interval(interval(4_503_599_627_370_496.0, 4_503_599_627_370_496.0)?)?,
        )?;
        if !sum.contains(1.0) {
            return Err("rounded result escaped".into());
        }
        let third = one.div_interval(interval(3.0, 3.0)?)?;
        if !third.contains(1.0 / 3.0) || third.endpoints() == Some((1.0 / 3.0, 1.0 / 3.0)) {
            return Err("inexact division was not widened".into());
        }
        if tiny.mul_interval(tiny)?.endpoints().is_none() {
            return Err("underflow became empty".into());
        }
        Ok(())
    }
}
