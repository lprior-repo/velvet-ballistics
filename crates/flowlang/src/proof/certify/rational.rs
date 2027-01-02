//! Checked exact rational arithmetic for certificate search.

use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Rational {
    numerator: i128,
    denominator: i128,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Arithmetic;

impl Rational {
    pub(crate) const ZERO: Self = Self::new_const(0, 1);
    const fn new_const(numerator: i128, denominator: i128) -> Self {
        Self {
            numerator,
            denominator,
        }
    }

    pub(crate) fn new(numerator: i128, denominator: i128) -> Result<Self, Arithmetic> {
        if denominator == 0 {
            return Err(Arithmetic);
        }
        let (numerator, denominator) = if denominator < 0 {
            (
                numerator.checked_neg().ok_or(Arithmetic)?,
                denominator.checked_neg().ok_or(Arithmetic)?,
            )
        } else {
            (numerator, denominator)
        };
        if numerator == 0 {
            return Ok(Self::ZERO);
        }
        let divisor = gcd(numerator.unsigned_abs(), denominator.unsigned_abs())?;
        let divisor = i128::try_from(divisor).map_err(|_| Arithmetic)?;
        Ok(Self {
            numerator: numerator.checked_div(divisor).ok_or(Arithmetic)?,
            denominator: denominator.checked_div(divisor).ok_or(Arithmetic)?,
        })
    }

    pub(crate) fn from_int(value: i128) -> Self {
        Self::new_const(value, 1)
    }

    pub(crate) fn numerator(self) -> i128 {
        self.numerator
    }

    pub(crate) fn denominator(self) -> i128 {
        self.denominator
    }

    pub(crate) fn is_zero(self) -> bool {
        self.numerator == 0
    }

    pub(crate) fn checked_add(self, rhs: Self) -> Result<Self, Arithmetic> {
        let numerator = self
            .numerator
            .checked_mul(rhs.denominator)
            .and_then(|left| {
                rhs.numerator
                    .checked_mul(self.denominator)
                    .and_then(|right| left.checked_add(right))
            })
            .ok_or(Arithmetic)?;
        let denominator = self
            .denominator
            .checked_mul(rhs.denominator)
            .ok_or(Arithmetic)?;
        Self::new(numerator, denominator)
    }

    #[cfg(test)]
    pub(crate) fn checked_neg(self) -> Result<Self, Arithmetic> {
        Self::new(
            self.numerator.checked_neg().ok_or(Arithmetic)?,
            self.denominator,
        )
    }

    pub(crate) fn checked_mul(self, rhs: Self) -> Result<Self, Arithmetic> {
        Self::new(
            self.numerator
                .checked_mul(rhs.numerator)
                .ok_or(Arithmetic)?,
            self.denominator
                .checked_mul(rhs.denominator)
                .ok_or(Arithmetic)?,
        )
    }

    pub(crate) fn checked_div(self, rhs: Self) -> Result<Self, Arithmetic> {
        if rhs.is_zero() {
            return Err(Arithmetic);
        }
        Self::new(
            self.numerator
                .checked_mul(rhs.denominator)
                .ok_or(Arithmetic)?,
            self.denominator
                .checked_mul(rhs.numerator)
                .ok_or(Arithmetic)?,
        )
    }

    pub(crate) fn floor(self) -> Result<i128, Arithmetic> {
        let quotient = self
            .numerator
            .checked_div(self.denominator)
            .ok_or(Arithmetic)?;
        let remainder = self
            .numerator
            .checked_rem(self.denominator)
            .ok_or(Arithmetic)?;
        if remainder < 0 {
            quotient.checked_sub(1).ok_or(Arithmetic)
        } else {
            Ok(quotient)
        }
    }

    pub(crate) fn cmp(self, other: Self) -> Result<Ordering, Arithmetic> {
        match (self.numerator < 0, other.numerator < 0) {
            (true, false) => Ok(Ordering::Less),
            (false, true) => Ok(Ordering::Greater),
            (false, false) => compare_magnitudes(
                self.numerator.unsigned_abs(),
                self.denominator.unsigned_abs(),
                other.numerator.unsigned_abs(),
                other.denominator.unsigned_abs(),
            ),
            (true, true) => compare_magnitudes(
                other.numerator.unsigned_abs(),
                other.denominator.unsigned_abs(),
                self.numerator.unsigned_abs(),
                self.denominator.unsigned_abs(),
            ),
        }
    }
}

/// Compare nonnegative fractions by continued fraction, without cross multiplication.
fn compare_magnitudes(
    mut left_numerator: u128,
    mut left_denominator: u128,
    mut right_numerator: u128,
    mut right_denominator: u128,
) -> Result<Ordering, Arithmetic> {
    let mut reverse = false;
    loop {
        let (Some(left_quotient), Some(right_quotient)) = (
            left_numerator.checked_div(left_denominator),
            right_numerator.checked_div(right_denominator),
        ) else {
            return Err(Arithmetic);
        };
        let ordering = left_quotient.cmp(&right_quotient);
        if ordering != Ordering::Equal {
            return Ok(if reverse {
                ordering.reverse()
            } else {
                ordering
            });
        }
        let (Some(left_remainder), Some(right_remainder)) = (
            left_numerator.checked_rem(left_denominator),
            right_numerator.checked_rem(right_denominator),
        ) else {
            return Err(Arithmetic);
        };
        match (left_remainder == 0, right_remainder == 0) {
            (true, true) => return Ok(Ordering::Equal),
            (true, false) => {
                return Ok(if reverse {
                    Ordering::Greater
                } else {
                    Ordering::Less
                });
            }
            (false, true) => {
                return Ok(if reverse {
                    Ordering::Less
                } else {
                    Ordering::Greater
                });
            }
            (false, false) => {}
        }
        left_numerator = left_denominator;
        left_denominator = left_remainder;
        right_numerator = right_denominator;
        right_denominator = right_remainder;
        reverse = !reverse;
    }
}

fn gcd(mut left: u128, mut right: u128) -> Result<u128, Arithmetic> {
    while right != 0 {
        let Some(remainder) = left.checked_rem(right) else {
            return Err(Arithmetic);
        };
        left = right;
        right = remainder;
    }
    Ok(left)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn must<T>(result: Result<T, Arithmetic>) -> T {
        match result {
            Ok(value) => value,
            Err(_) => std::process::abort(),
        }
    }

    #[test]
    fn arithmetic_is_exact_and_checked() {
        let half = must(Rational::new(1, 2));
        let third = must(Rational::new(1, 3));
        assert_eq!(must(half.checked_add(third)), must(Rational::new(5, 6)));
        assert_eq!(must(half.floor()), 0);
        let negative_half = match half.checked_neg() {
            Ok(value) => value,
            Err(_) => std::process::abort(),
        };
        assert_eq!(must(negative_half.floor()), -1);
        assert_eq!(must(Rational::new(6, 8)), half);
        assert_eq!(Rational::new(1, 0), Err(Arithmetic));
    }

    #[test]
    fn ordering_does_not_overflow() {
        let huge = must(Rational::new(i128::MAX, i128::MAX - 1));
        let one = Rational::from_int(1);
        assert_eq!(huge.cmp(one), Ok(Ordering::Greater));
        assert_eq!(one.cmp(huge), Ok(Ordering::Less));
        let negative = must(huge.checked_neg());
        assert_eq!(negative.cmp(one), Ok(Ordering::Less));
        assert_eq!(huge.cmp(huge), Ok(Ordering::Equal));
    }
}
