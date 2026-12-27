use super::*;

// Four frame cells and at most four writes or key checks, plus loop exit.
#[kani::proof]
#[kani::unwind(5)]
fn verify_idempotency_random_in_key() {
    check_key([Taint::Random], Err(IdempotencyViolation::RandomInKey(0)));
}
