use super::{NumericError, quotient, remainder};

/// The law and its refusals, for one dividend domain against one divisor.
fn law(left: i64, right: i64) {
    let (q, r) = (quotient(left, right), remainder(left, right));
    let b = i128::from(right);
    let Ok(rest) = r else {
        kani::assert(false, "a remainder exists for every nonzero divisor");
        return;
    };
    let rest = i128::from(rest);
    kani::assert(0 <= rest && rest < b.abs(), "remainder range");
    match q {
        Ok(q) => kani::assert(
            i128::from(left) == i128::from(q) * b + rest,
            "dividend is restored",
        ),
        Err(error) => kani::assert(
            matches!(error, NumericError::Overflow) && left == i64::MIN && right == -1,
            "only MIN / -1 overflows",
        ),
    }
}

// Small divisors of both signs against every dividend. A symbolic 64-bit divisor
// is beyond the solver, so the full domain is sampled by the property tests.
#[kani::proof]
fn small_divisors_satisfy_the_euclidean_law() {
    let left: i64 = kani::any();
    for right in [-3_i64, -2, -1, 1, 2, 3] {
        law(left, right);
    }
    kani::cover!(left == i64::MIN, "least dividend");
    kani::cover!(left == -7, "negative dividend with a remainder");
}

#[kani::proof]
fn narrow_operands_satisfy_the_euclidean_law() {
    let (left, right): (i8, i8) = kani::any();
    kani::assume(right != 0);
    law(i64::from(left), i64::from(right));
    kani::cover!(left < 0 && right < 0, "both negative");
}

#[kani::proof]
fn zero_divisor_is_refused() {
    let left: i64 = kani::any();
    kani::assert(
        matches!(quotient(left, 0), Err(NumericError::DivisionByZero)),
        "no quotient by zero",
    );
    kani::assert(
        matches!(remainder(left, 0), Err(NumericError::DivisionByZero)),
        "no remainder by zero",
    );
}
