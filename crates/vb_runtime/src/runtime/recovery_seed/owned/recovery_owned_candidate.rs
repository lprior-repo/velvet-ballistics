#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(hit => ensures
    hit == (action && delay == Some(0u64)),
))]
pub(super) fn immediate(action: bool, delay: Option<u64>) -> bool {
    action && matches!(delay, Some(0))
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(ok => ensures
    ok == (controls || inputs || retry),
))]
pub(super) fn eligible(controls: bool, inputs: bool, retry: bool) -> bool {
    controls || inputs || retry
}
