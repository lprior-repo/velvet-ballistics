use super::*;

// Four frame cells and at most four writes or key checks, plus loop exit.
#[kani::proof]
#[kani::unwind(5)]
fn verify_idempotency_secret_in_key() {
    check_key(
        [
            Taint::Clean,
            Taint::Secret,
            Taint::Clean,
            Taint::DerivedFromSecret,
        ],
        Err(IdempotencyViolation::SecretInKey(1)),
    );
}
