#![forbid(unsafe_code)]
//! Division with a remainder that is never negative.

use super::NumericError;

pub(super) const fn quotient(left: i64, right: i64) -> Result<i64, NumericError> {
    if right == 0 {
        return Err(NumericError::DivisionByZero);
    }
    match left.checked_div_euclid(right) {
        Some(value) => Ok(value),
        None => Err(NumericError::Overflow),
    }
}

pub(super) const fn remainder(left: i64, right: i64) -> Result<i64, NumericError> {
    if right == 0 {
        return Err(NumericError::DivisionByZero);
    }
    match left.checked_rem_euclid(right) {
        Some(value) => Ok(value),
        // Only MIN % -1 has no quotient. Its remainder is still exact.
        None => Ok(0),
    }
}

#[cfg(test)]
#[path = "euclid_tests.rs"]
mod tests;

#[cfg(kani)]
#[path = "../verification/kani/numeric_euclid.rs"]
mod proofs;
