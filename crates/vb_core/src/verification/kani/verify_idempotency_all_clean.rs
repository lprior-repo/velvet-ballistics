use super::*;

// Four frame cells and at most four writes or key checks, plus loop exit.
#[kani::proof]
#[kani::unwind(5)]
fn verify_idempotency_all_clean() {
    check_key([Taint::Clean; 4], Ok(()));
}
