#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(ok => ensures
    ok == (enabled && !shadow && selected),
))]
pub(super) fn use_image(enabled: bool, shadow: bool, selected: bool) -> bool {
    enabled && !shadow && selected
}
