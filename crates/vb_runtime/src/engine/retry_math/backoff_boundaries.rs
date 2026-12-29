use super::backoff::{Tries, next_try, tries};

#[test]
fn backoff_zero_attempt_preserves_more_specific_window_errors() {
    assert_eq!(tries(0, 0, 0), Tries::Inconsistent);
    assert_eq!(tries(0, 1, 0), Tries::TooManyLeft);
    assert_eq!(tries(0, u16::MAX, u16::MAX), Tries::NoAttempt);
}

#[test]
fn backoff_last_window_and_successor_have_independent_bounds() {
    let max = u16::MAX;
    // A successor can fit even when the complete remaining window cannot.
    assert_eq!(tries(2, max, max), Tries::Inconsistent);
    assert_eq!(next_try(2, max), Some((3, max - 1)));
    assert_eq!(tries(max - 1, 2, max), Tries::Valid);
    assert_eq!(next_try(max - 1, 2), Some((max, 1)));
    assert_eq!(next_try(max - 1, 1), None);
    assert_eq!(next_try(max, 2), None);
}
