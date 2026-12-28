#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The UTC millisecond at which a timer of `full_ms`, armed at `now_ms`, is due.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if now_ms + full_ms <= u64::MAX { (now_ms + full_ms) as u64 } else { u64::MAX }),
))]
pub(crate) const fn due_at(now_ms: u64, full_ms: u64) -> u64 {
    now_ms.saturating_add(full_ms)
}

/// What is left of a timer of `full_ms` that is due at `deadline_ms`. The one extra
/// millisecond covers the fraction the wall clock drops, so the timer is never early.
/// A clock set back cannot leave more than the full length.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out <= full_ms,
    now_ms > deadline_ms ==> out == 0,
    now_ms <= deadline_ms ==> out == (if deadline_ms - now_ms < full_ms {
        deadline_ms - now_ms + 1
    } else {
        full_ms as int
    }),
))]
pub(crate) const fn remaining_ms(now_ms: u64, deadline_ms: u64, full_ms: u64) -> u64 {
    if now_ms > deadline_ms {
        return 0;
    }
    let left = deadline_ms.saturating_sub(now_ms);
    if left < full_ms {
        left.saturating_add(1)
    } else {
        full_ms
    }
}
