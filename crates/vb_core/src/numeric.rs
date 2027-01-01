#![forbid(unsafe_code)]

use core::cmp::Ordering;

use crate::value::{FiniteF64, SlotValue};

mod euclid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumericError {
    NotNumeric { found: &'static str },
    Overflow,
    DivisionByZero,
    NonFinite,
}

pub fn add(left: SlotValue, right: SlotValue) -> Result<SlotValue, NumericError> {
    match coerce_pair(left, right)? {
        NumericPair::I64(left, right) => left
            .checked_add(right)
            .map(SlotValue::I64)
            .ok_or(NumericError::Overflow),
        NumericPair::F64(left, right) => finite(left + right).map(SlotValue::F64),
    }
}

pub fn sub(left: SlotValue, right: SlotValue) -> Result<SlotValue, NumericError> {
    match coerce_pair(left, right)? {
        NumericPair::I64(left, right) => left
            .checked_sub(right)
            .map(SlotValue::I64)
            .ok_or(NumericError::Overflow),
        NumericPair::F64(left, right) => finite(left - right).map(SlotValue::F64),
    }
}

pub fn mul(left: SlotValue, right: SlotValue) -> Result<SlotValue, NumericError> {
    match coerce_pair(left, right)? {
        NumericPair::I64(left, right) => left
            .checked_mul(right)
            .map(SlotValue::I64)
            .ok_or(NumericError::Overflow),
        NumericPair::F64(left, right) => finite(left * right).map(SlotValue::F64),
    }
}

pub fn div(left: SlotValue, right: SlotValue) -> Result<SlotValue, NumericError> {
    match coerce_pair(left, right)? {
        NumericPair::I64(left, right) => {
            if right == 0 {
                return Err(NumericError::DivisionByZero);
            }
            left.checked_div(right)
                .map(SlotValue::I64)
                .ok_or(NumericError::Overflow)
        }
        NumericPair::F64(left, right) => finite(left / right).map(SlotValue::F64),
    }
}

pub fn compare(left: SlotValue, right: SlotValue) -> Result<Ordering, NumericError> {
    match coerce_pair(left, right)? {
        NumericPair::I64(left, right) => Ok(left.cmp(&right)),
        NumericPair::F64(left, right) => left.partial_cmp(&right).ok_or(NumericError::NonFinite),
    }
}

/// The quotient `q` with `left == q * right + r` and `0 <= r < abs(right)`.
pub fn div_euclid(left: SlotValue, right: SlotValue) -> Result<SlotValue, NumericError> {
    let (left, right) = integer_pair(left, right)?;
    euclid::quotient(left, right).map(SlotValue::I64)
}

/// The remainder `r` with `left == q * right + r` and `0 <= r < abs(right)`.
pub fn rem_euclid(left: SlotValue, right: SlotValue) -> Result<SlotValue, NumericError> {
    let (left, right) = integer_pair(left, right)?;
    euclid::remainder(left, right).map(SlotValue::I64)
}

enum NumericPair {
    I64(i64, i64),
    F64(f64, f64),
}

fn is_numeric(value: SlotValue) -> bool {
    matches!(value, SlotValue::I64(_) | SlotValue::F64(_))
}

fn coerce_pair(left: SlotValue, right: SlotValue) -> Result<NumericPair, NumericError> {
    match (left, right) {
        (SlotValue::I64(left), SlotValue::I64(right)) => Ok(NumericPair::I64(left, right)),
        (SlotValue::F64(left), SlotValue::F64(right)) => {
            Ok(NumericPair::F64(left.get(), right.get()))
        }
        (SlotValue::I64(number), SlotValue::F64(float)) => {
            Ok(NumericPair::F64(promote_i64(number)?, float.get()))
        }
        (SlotValue::F64(float), SlotValue::I64(number)) => {
            Ok(NumericPair::F64(float.get(), promote_i64(number)?))
        }
        (other_left, other_right) => {
            if is_numeric(other_left) {
                Err(NumericError::NotNumeric {
                    found: other_right.type_name(),
                })
            } else {
                Err(NumericError::NotNumeric {
                    found: other_left.type_name(),
                })
            }
        }
    }
}

fn integer_pair(left: SlotValue, right: SlotValue) -> Result<(i64, i64), NumericError> {
    match coerce_pair(left, right)? {
        NumericPair::I64(left, right) => Ok((left, right)),
        NumericPair::F64(..) => Err(NumericError::NotNumeric { found: "float" }),
    }
}

fn finite(value: f64) -> Result<FiniteF64, NumericError> {
    FiniteF64::new(value).map_err(|_| NumericError::NonFinite)
}

fn promote_i64(value: i64) -> Result<f64, NumericError> {
    let high = value.checked_shr(32).ok_or(NumericError::Overflow)?;
    let high = i32::try_from(high).map_err(|_| NumericError::Overflow)?;
    let low = u32::try_from(value & 0xFFFF_FFFF).map_err(|_| NumericError::Overflow)?;
    Ok(f64::from(high).mul_add(4_294_967_296.0, f64::from(low)))
}

#[cfg(test)]
#[path = "numeric_tests.rs"]
mod tests;

#[cfg(kani)]
#[path = "verification/kani/numeric_integer.rs"]
mod integer_proofs;
