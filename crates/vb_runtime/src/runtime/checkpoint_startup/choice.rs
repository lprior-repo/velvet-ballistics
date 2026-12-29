#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(ok => ensures
    ok == (enabled && !shadow && selected),
))]
#[cfg_attr(flux, flux_rs::sig(fn(enabled: bool, shadow: bool, selected: bool)
    -> bool[selected && enabled && !shadow]))]
pub(super) fn use_image(enabled: bool, shadow: bool, selected: bool) -> bool {
    enabled && !shadow && selected
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(retry => ensures
    retry == (on && selected && refused && clean),
))]
#[cfg_attr(flux, flux_rs::sig(fn(on: bool, selected: bool, refused: bool, clean: bool)
    -> bool[clean && refused && selected && on]))]
pub(super) fn retry_full(on: bool, selected: bool, refused: bool, clean: bool) -> bool {
    on && selected && refused && clean
}
