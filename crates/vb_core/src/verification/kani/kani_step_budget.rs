#![forbid(unsafe_code)]

#[kani::proof]
// The error label is exactly 5 bytes. Allow one further memcmp exit check.
#[kani::unwind(6)]
fn kani_add_dim_max_plus_max_overflow() {
    assert!(matches!(
        crate::budget::add_dim(u64::MAX, u64::MAX, "steps"),
        Err(crate::budget::AggregateBudgetError::Overflow { resource: "steps" })
    ));
}

#[kani::proof]
fn kani_add_dim_half_plus_half_no_overflow() {
    let half = u64::MAX / 2;
    assert!(matches!(crate::budget::add_dim(half, half, "steps"), Ok(v) if v == u64::MAX - 1));
}

#[kani::proof]
fn kani_add_dim_max_minus_one_plus_one() {
    assert!(matches!(crate::budget::add_dim(u64::MAX - 1, 1u64, "steps"), Ok(v) if v == u64::MAX));
}

#[kani::proof]
// The error label is exactly 5 bytes. Allow one further memcmp exit check.
#[kani::unwind(6)]
fn kani_add_dim_max_plus_one_overflow() {
    assert!(matches!(
        crate::budget::add_dim(u64::MAX, 1u64, "steps"),
        Err(crate::budget::AggregateBudgetError::Overflow { resource: "steps" })
    ));
}

#[kani::proof]
// The error label is exactly 5 bytes. Allow one further memcmp exit check.
#[kani::unwind(6)]
fn kani_sub_dim_zero_minus_one_underflow() {
    assert!(matches!(
        crate::budget::sub_dim(0u64, 1u64, "steps"),
        Err(crate::budget::AggregateBudgetError::Underflow { resource: "steps" })
    ));
}

#[kani::proof]
fn kani_sub_dim_max_minus_max() {
    assert!(matches!(crate::budget::sub_dim(u64::MAX, u64::MAX, "steps"), Ok(v) if v == 0));
}

#[kani::proof]
fn kani_sub_dim_max_minus_max_minus_one() {
    assert!(matches!(crate::budget::sub_dim(u64::MAX, u64::MAX - 1, "steps"), Ok(v) if v == 1));
}

#[kani::proof]
fn kani_checked_mul_boundaries() {
    use crate::budget::{LifetimeBudgetError, RunLifetimeBudget};
    let start: u64 = kani::any();
    let seconds: u64 = kani::any();
    let now: u64 = kani::any();
    let limit = u128::from(seconds) * 1000;
    let deadline = u128::from(start) + limit;
    let max = u128::from(u64::MAX);
    match RunLifetimeBudget::try_new(start, seconds) {
        Ok(budget) => {
            assert!(deadline <= max);
            assert_eq!(budget.is_expired(now), u128::from(now) > deadline);
        }
        Err(LifetimeBudgetError::LimitOverflow {
            max_run_time_seconds,
        }) => {
            assert!(limit > max);
            assert_eq!(max_run_time_seconds, seconds);
        }
        Err(LifetimeBudgetError::DeadlineOverflow {
            started_millis,
            limit_millis,
        }) => {
            assert_eq!(started_millis, start);
            assert_eq!(u128::from(limit_millis), limit);
            assert!(deadline > max);
        }
        Err(_) => panic!("unexpected lifetime error"),
    }
    kani::cover!(limit > max, "milliseconds overflow");
}

#[kani::proof]
// The only string comparison checks the five bytes of "steps" plus loop exit.
#[kani::unwind(6)]
fn kani_checked_add_boundaries() {
    let left: u64 = kani::any();
    let right: u64 = kani::any();
    let sum = u128::from(left) + u128::from(right);
    match crate::budget::add_dim(left, right, "steps") {
        Ok(value) => assert_eq!(u128::from(value), sum),
        Err(crate::budget::AggregateBudgetError::Overflow { resource }) => {
            assert!(sum > u128::from(u64::MAX));
            assert_eq!(resource, "steps");
        }
        Err(_) => panic!("unexpected addition error"),
    }
    kani::cover!(sum > u128::from(u64::MAX), "overflow occurs");
}
