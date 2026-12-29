#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == retries + 1, 1 <= out <= 65_536,
))]
pub(crate) fn factor(retries: u16) -> u64 {
    u64::from(retries) + 1
}

/// Each transition reserves one trace event and one journal batch, including retries.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if steps * factor > u64::MAX || steps * factor * batch > u64::MAX {
        None
    } else {
        Some(((steps * factor) as u64, (steps * factor * batch) as u64))
    }),
))]
pub(crate) fn limits(steps: u64, factor: u64, batch: u32) -> Option<(u64, u64)> {
    let transitions = steps.checked_mul(factor)?;
    Some((transitions, transitions.checked_mul(u64::from(batch))?))
}

#[cfg(kani)]
#[kani::proof]
fn retry_envelope_exact_cap() {
    // 6_700_417 * 641 = 2^32 + 1, so the last batch exactly fills u64.
    assert!(limits(6_700_417, factor(640), u32::MAX) == Some((4_294_967_297, u64::MAX)));
    assert!(limits(6_700_418, factor(640), u32::MAX).is_none());
    assert!(limits(1 << 63, factor(1), 0).is_none());
}

#[cfg(kani)]
#[kani::proof]
fn retry_envelope_small_batches() {
    let steps = u64::from(kani::any::<u8>());
    let input = kani::any::<u8>();
    let retries = u64::from(input);
    let batch = kani::any::<u8>();
    let events = steps * (retries + 1);
    assert!(events == steps + steps * retries);
    assert!(
        limits(steps, factor(input.into()), batch.into())
            == Some((events, events * u64::from(batch)))
    );
}
