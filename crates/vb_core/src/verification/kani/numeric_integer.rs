use super::{NumericError, SlotValue, add, compare, div, mul, sub};

fn exact(result: Result<SlotValue, NumericError>, wide: i128) -> bool {
    match i64::try_from(wide) {
        Ok(n) => matches!(result, Ok(SlotValue::I64(value)) if value == n),
        Err(_) => matches!(result, Err(NumericError::Overflow)),
    }
}

#[kani::proof]
fn signed_arithmetic() {
    let (a, b): (i64, i64) = kani::any();
    let (left, right) = (SlotValue::I64(a), SlotValue::I64(b));
    let x = i128::from(a);
    let y = i128::from(b);
    kani::assert(exact(add(left, right), x + y), "signed sum or overflow");
    kani::assert(
        exact(sub(left, right), x - y),
        "signed difference or overflow",
    );
    kani::assert(
        compare(left, right) == Ok((x - y).cmp(&0)),
        "order survives opposite signs",
    );
    kani::cover!(a == i64::MAX && b == 1, "addition exceeds maximum");
    kani::cover!(a == i64::MIN && b == 1, "subtraction crosses minimum");
    kani::cover!(a == b && a < 0, "equal negative operands");
}

// Full dividend domain. Exercise the asymmetric signed endpoint and truncation
// toward zero without asking the solver for a symbolic 64-bit divisor.
#[kani::proof]
fn signed_scaling() {
    let a: i64 = kani::any();
    let left = SlotValue::I64(a);
    let x = i128::from(a);
    let minus_one = SlotValue::I64(-1);
    let two = SlotValue::I64(2);
    kani::assert(exact(mul(left, minus_one), -x), "negative scaling");
    kani::assert(exact(div(left, minus_one), -x), "negating quotient");
    kani::assert(exact(mul(left, two), x + x), "doubling boundary");
    kani::assert(exact(div(left, two), x / 2), "halving toward zero");
    kani::assert(
        matches!(
            div(left, SlotValue::I64(0)),
            Err(NumericError::DivisionByZero)
        ),
        "zero divisor",
    );
    kani::cover!(a == i64::MIN, "negation overflows");
    kani::cover!(a == -3, "odd negative quotient");
}
