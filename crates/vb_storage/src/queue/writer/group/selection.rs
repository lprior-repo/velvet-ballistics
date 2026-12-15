// One decision in selected_flush_len. A first group may exceed the target,
// but no group may extend past the queue, even when it would be deferred.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Selection {
    Overflow,
    Invalid,
    Stop,
    Advance(usize),
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if selected + span > usize::MAX {
        Selection::Overflow
    } else if selected + span > pending {
        Selection::Invalid
    } else if selected > 0 && selected + span > limit {
        Selection::Stop
    } else {
        Selection::Advance((selected + span) as usize)
    }),
))]
pub(super) fn select_group(
    selected: usize,
    span: usize,
    pending: usize,
    limit: usize,
) -> Selection {
    let Some(candidate) = selected.checked_add(span) else {
        return Selection::Overflow;
    };
    if candidate > pending {
        return Selection::Invalid;
    }
    if selected > 0 && candidate > limit {
        return Selection::Stop;
    }
    Selection::Advance(candidate)
}
