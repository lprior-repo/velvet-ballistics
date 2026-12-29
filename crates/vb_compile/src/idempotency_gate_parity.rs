#![forbid(unsafe_code)]

use crate::{CompileError, check_idempotency_gates};
use vb_validate::idempotency_contract::is_statically_idempotent_contract;
use vb_validate::verification::kani_idempotency_contract::contract;

#[kani::proof]
// One contract suffices for pointwise parity. Each iteration of the
// production scan consumes the only entry or exits at the next check.
#[kani::unwind(2)]
fn idempotency_gate_parity() {
    let input = contract();
    let static_result = is_statically_idempotent_contract(&input);
    let compile_result = check_idempotency_gates(std::slice::from_ref(&input));
    assert_eq!(
        static_result.is_ok(),
        compile_result.is_ok(),
        "compiler and validator must agree on all 45 combinations"
    );
    if let Err(errors) = &compile_result {
        assert!(matches!(
            errors.0.as_slice(),
            [CompileError::IdempotencyViolation { action, side_effect, .. }]
                if *action == input.id && *side_effect == input.side_effect
        ));
    }
    // Dropping unrelated CompileError variants expands every error payload.
    std::mem::forget(compile_result);
    std::mem::forget(input);
}
