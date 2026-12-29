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

/// Each ticket's first attempt is in `steps`. Reserve only the extra calls
/// permitted by the attempt budget, which may already include a loop ceiling.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if cost < tickets || steps + (cost - tickets) > u64::MAX
        || (steps + (cost - tickets)) * batch > u64::MAX {
        None
    } else {
        Some(((steps + (cost - tickets)) as u64,
            ((steps + (cost - tickets)) * batch) as u64))
    }),
))]
pub(crate) fn mixed(steps: u64, tickets: u32, cost: u64, batch: u32) -> Option<(u64, u64)> {
    let extra = cost.checked_sub(u64::from(tickets))?;
    limits(steps.checked_add(extra)?, 1, batch)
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

#[cfg(kani)]
#[kani::proof]
fn retry_envelope_mixed_counts() {
    let retries = kani::any::<u16>();
    let batch = kani::any::<u32>();
    let events = 14 + 3 * u64::from(retries);
    let cost = 3 * factor(retries);
    assert!(mixed(14, 3, cost, batch) == Some((events, events * u64::from(batch))));
    assert!(mixed(250_002, 0, 0, batch) == Some((250_002, 250_002 * u64::from(batch))));
    assert!(mixed(u64::MAX, 1, 2, 0).is_none());
    assert!(mixed(1 << 63, 1, 1, 2).is_none());
    assert!(mixed(1, 1, 0, 0).is_none());
}
