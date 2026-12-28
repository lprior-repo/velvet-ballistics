#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The delay before the next attempt: twice the last one, never past `most`.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if delay * 2 <= most { (delay * 2) as u64 } else { most }),
))]
pub(super) const fn doubled(delay: u64, most: u64) -> u64 {
    match delay.checked_mul(2) {
        Some(next) if next <= most => next,
        _ => most,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Tries {
    Valid,
    TooManyLeft,
    Inconsistent,
    NoAttempt,
}

/// Whether attempt `attempt` with `left` tries, itself included, stays within `most`.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if left > most { Tries::TooManyLeft }
        else if left == 0 || attempt + left - 1 > most { Tries::Inconsistent }
        else if attempt == 0 { Tries::NoAttempt }
        else { Tries::Valid }),
))]
pub(super) const fn tries(attempt: u16, left: u16, most: u16) -> Tries {
    if left > most {
        return Tries::TooManyLeft;
    }
    if left == 0 {
        return Tries::Inconsistent;
    }
    match attempt.checked_add(left.saturating_sub(1)) {
        Some(last) if last <= most => {}
        _ => return Tries::Inconsistent,
    }
    if attempt == 0 {
        Tries::NoAttempt
    } else {
        Tries::Valid
    }
}

/// The next attempt and the tries left after it, or nothing after the last one.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if left <= 1 || attempt == u16::MAX { None }
        else { Some(((attempt + 1) as u16, (left - 1) as u16)) }),
))]
pub(super) const fn next_try(attempt: u16, left: u16) -> Option<(u16, u16)> {
    match attempt.checked_add(1) {
        Some(next) if left > 1 => Some((next, left.saturating_sub(1))),
        _ => None,
    }
}
