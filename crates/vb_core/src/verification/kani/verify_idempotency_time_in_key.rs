use super::*;

// Four frame cells and at most four writes or key checks, plus loop exit.
#[kani::proof]
#[kani::unwind(5)]
fn verify_idempotency_time_in_key() {
    check_key(
        [Taint::TimeDependent],
        Err(IdempotencyViolation::TimeInKey(0)),
    );
}
