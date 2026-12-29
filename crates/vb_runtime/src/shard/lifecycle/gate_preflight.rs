#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Both registries spend the same budget. Overfull registries leave no room.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out as int == if legacy as int + (bound as int) < capacity as int {
        capacity as int - legacy as int - bound as int
    } else { 0int },
))]
pub(super) const fn remaining(capacity: usize, legacy: usize, bound: usize) -> usize {
    capacity.saturating_sub(legacy.saturating_add(bound))
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Decision {
    Conflict,
    Full,
    Accept,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == Decision::Conflict) == (registered || repeated),
    (out == Decision::Full) == (!registered && !repeated && staged >= slots),
    (out == Decision::Accept) == (!registered && !repeated && staged < slots),
))]
pub(super) const fn decide(
    registered: bool,
    repeated: bool,
    staged: usize,
    slots: usize,
) -> Decision {
    if registered || repeated {
        Decision::Conflict
    } else if staged >= slots {
        Decision::Full
    } else {
        Decision::Accept
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gate_restore_overflow_cannot_create_room() {
        let full = remaining(usize::MAX, usize::MAX, 1);
        assert_eq!(decide(false, false, 0, full), Decision::Full);
        assert_eq!(decide(false, true, 0, full), Decision::Conflict);
        let one = remaining(usize::MAX, usize::MAX - 2, 1);
        assert_eq!(decide(false, false, 0, one), Decision::Accept);
        assert_eq!(decide(false, false, 1, one), Decision::Full);
    }
}
