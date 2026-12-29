#![forbid(unsafe_code)]

#[path = "../src/budget/retry_envelope.rs"]
mod retry_envelope;

// At most 64 + 16 + 32 bits. Narrow the event count independently, even
// when a zero-byte batch would hide an unrepresentable number of events.
fn wide_counts(steps: u64, retries: u16, batch: u32) -> Option<(u64, u64)> {
    let first = u128::from(steps);
    let events = first + first * u128::from(retries);
    let bytes = events * u128::from(batch);
    Some((u64::try_from(events).ok()?, u64::try_from(bytes).ok()?))
}

#[test]
fn maximum_retries_straddle_independent_event_and_byte_limits() {
    let attempts = retry_envelope::factor(u16::MAX);
    // Last fitting step count and its successor at each boundary.
    for (steps, batch) in [
        ((1 << 48) - 1, 0),
        (1 << 48, 0),
        (65_536, u32::MAX),
        (65_537, u32::MAX),
    ] {
        assert_eq!(
            retry_envelope::limits(steps, attempts, batch),
            wide_counts(steps, u16::MAX, batch),
            "steps={steps}, batch={batch}"
        );
    }
}

#[test]
fn mixed_counts_charge_only_attempts_above_the_initial_tickets() {
    let steps = u64::MAX - 2;
    let exact = retry_envelope::mixed(steps, 2, 4, 1);
    assert_eq!(exact, Some((u64::MAX, u64::MAX)));
    assert_eq!(retry_envelope::mixed(steps, 2, 5, 0), None);
}
