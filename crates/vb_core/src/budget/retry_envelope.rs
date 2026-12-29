#![forbid(unsafe_code)]

/// Each transition reserves one trace event and one journal batch, including retries.
pub(crate) fn limits(steps: u64, factor: u64, batch: u32) -> Option<(u64, u64)> {
    let transitions = steps.checked_mul(factor)?;
    Some((transitions, transitions.checked_mul(u64::from(batch))?))
}

#[cfg(kani)]
#[kani::proof]
fn retry_envelope_exact_cap() {
    // 6_700_417 * 641 = 2^32 + 1, so the last batch exactly fills u64.
    assert!(limits(6_700_417, 641, u32::MAX) == Some((4_294_967_297, u64::MAX)));
    assert!(limits(6_700_418, 641, u32::MAX).is_none());
    assert!(limits(1 << 63, 2, 0).is_none());
}

#[cfg(kani)]
#[kani::proof]
fn retry_envelope_small_batches() {
    let steps = u64::from(kani::any::<u8>());
    let retries = u64::from(kani::any::<u8>());
    let batch = kani::any::<u8>();
    let events = steps * (retries + 1);
    assert!(events == steps + steps * retries);
    assert!(limits(steps, retries + 1, batch.into()) == Some((events, events * u64::from(batch))));
}
