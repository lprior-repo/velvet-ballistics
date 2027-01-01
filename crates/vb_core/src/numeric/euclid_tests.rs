use super::{NumericError, quotient, remainder};
use crate::numeric::{div, div_euclid, rem_euclid};
use crate::value::{FiniteF64, SlotValue};
use proptest::prelude::*;

const EDGES: [i64; 9] = [
    i64::MIN,
    i64::MIN + 1,
    -7,
    -1,
    0,
    1,
    3,
    i64::MAX - 1,
    i64::MAX,
];

fn check(left: i64, right: i64) -> Result<(), TestCaseError> {
    let (q, r) = (quotient(left, right), remainder(left, right));
    if right == 0 {
        prop_assert_eq!(q, Err(NumericError::DivisionByZero));
        prop_assert_eq!(r, Err(NumericError::DivisionByZero));
        return Ok(());
    }
    let (a, b) = (i128::from(left), i128::from(right));
    let rest = match r {
        Ok(rest) => i128::from(rest),
        Err(error) => return Err(TestCaseError::fail(format!("{error:?}"))),
    };
    prop_assert!(0 <= rest && rest < b.abs());
    let exact = a.checked_sub(rest).and_then(|n| n.checked_div(b));
    let whole = exact.and_then(|n| n.checked_mul(b));
    prop_assert_eq!(whole.and_then(|n| n.checked_add(rest)), Some(a));
    let fits = exact.and_then(|n| i64::try_from(n).ok());
    prop_assert_eq!(q, fits.ok_or(NumericError::Overflow));
    Ok(())
}

proptest! {
    #[test]
    fn quotient_and_remainder_satisfy_the_euclidean_law(left: i64, right: i64) {
        check(left, right)?;
        check(left, right.checked_rem(64).unwrap_or(1))?;
    }
}

#[test]
fn every_edge_pair_satisfies_the_euclidean_law() -> Result<(), TestCaseError> {
    for left in EDGES {
        for right in EDGES {
            check(left, right)?;
        }
    }
    Ok(())
}

#[test]
fn negative_operands_differ_from_truncating_division() -> Result<(), String> {
    let int = SlotValue::I64;
    check_assert_eq!(div_euclid(int(-7), int(3)), Ok(int(-3)));
    check_assert_eq!(rem_euclid(int(-7), int(3)), Ok(int(2)));
    check_assert_eq!(div(int(-7), int(3)), Ok(int(-2)));
    check_assert_eq!(
        div_euclid(int(i64::MIN), int(-1)),
        Err(NumericError::Overflow)
    );
    check_assert_eq!(rem_euclid(int(i64::MIN), int(-1)), Ok(int(0)));
    Ok(())
}

#[test]
fn only_integers_are_accepted() -> Result<(), Box<dyn std::error::Error>> {
    let float = SlotValue::F64(FiniteF64::new(1.5)?);
    for (left, right) in [(float, SlotValue::I64(1)), (SlotValue::I64(1), float)] {
        let refused = Err(NumericError::NotNumeric { found: "float" });
        check_assert_eq!(div_euclid(left, right), refused);
        check_assert_eq!(rem_euclid(left, right), refused);
    }
    check_assert_eq!(
        div_euclid(SlotValue::Null, SlotValue::I64(1)),
        Err(NumericError::NotNumeric { found: "null" })
    );
    Ok(())
}
