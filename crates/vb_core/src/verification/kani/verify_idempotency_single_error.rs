use super::*;

// Four frame cells and at most four writes or key checks, plus loop exit.
#[kani::proof]
#[kani::unwind(5)]
fn verify_idempotency_single_error() {
    check_key(
        [Taint::Clean, Taint::Secret, Taint::Secret, Taint::Clean],
        Err(IdempotencyViolation::SecretInKey(1)),
    );
}
