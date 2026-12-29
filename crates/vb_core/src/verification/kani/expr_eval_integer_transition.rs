use super::{EngineError, ExprOp, ExprStack, SlotValue, eval_scalar_operator};
use crate::value::Taint;

fn expected_label(a: Taint, b: Taint) -> Taint {
    use Taint::*;
    match (a, b) {
        (Secret, _) | (_, Secret) => Secret,
        (DerivedFromSecret, _) | (_, DerivedFromSecret) => DerivedFromSecret,
        (TimeDependent, _) | (_, TimeDependent) => TimeDependent,
        (Random, _) | (_, Random) => Random,
        (Clean, Clean) => Clean,
    }
}

// The two operands sit above a live value which must survive either outcome.
#[kani::proof]
#[kani::unwind(45)]
fn add_sub_stack_transition() {
    let Ok(mut stack) = ExprStack::new(3) else {
        unreachable!()
    };
    let (a, b): (i64, i64) = kani::any();
    let (left, right): (Taint, Taint) = kani::any();
    assert!(
        stack
            .push_tainted(SlotValue::Bool(true), Taint::Random)
            .is_ok()
    );
    assert!(stack.push_tainted(SlotValue::I64(a), left).is_ok());
    assert!(stack.push_tainted(SlotValue::I64(b), right).is_ok());
    let (result, exact) = if kani::any() {
        (
            eval_scalar_operator(ExprOp::Add, &mut stack),
            i128::from(a) + i128::from(b),
        )
    } else {
        (
            eval_scalar_operator(ExprOp::Sub, &mut stack),
            i128::from(a) - i128::from(b),
        )
    };
    if let Ok(n) = i64::try_from(exact) {
        kani::assert(
            result.is_ok() && stack.len() == 2,
            "two inputs reduce to one",
        );
        check_result(&mut stack, n, expected_label(left, right));
    } else {
        kani::assert(
            matches!(result, Err(EngineError::IntegerOverflow)),
            "integer overflow is typed",
        );
        kani::cover!(exact > i128::from(i64::MAX), "positive overflow");
        kani::cover!(exact < i128::from(i64::MIN), "negative overflow");
    }
    kani::assert(
        stack.len() == 1
            && matches!(
                stack.pop_tainted(),
                Ok((SlotValue::Bool(true), Taint::Random))
            ),
        "lower stack entry survives",
    );
}

fn check_result(stack: &mut ExprStack, n: i64, label: Taint) {
    kani::assert(
        stack.pending_operand_taint() == Taint::Clean,
        "result clears pending taint",
    );
    kani::assert(
        matches!(stack.result_taint(), Ok(t) if t == label),
        "result joins both labels",
    );
    kani::assert(
        matches!(stack.pop_tainted(), Ok((SlotValue::I64(value), t)) if value == n && t == label),
        "exact signed result and label",
    );
    kani::cover!(n < 0 && label == Taint::Secret, "secret signed result");
}
