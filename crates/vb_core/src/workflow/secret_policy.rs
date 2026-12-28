#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !(output || error),
))]
pub(super) const fn untouched(output: bool, error: bool) -> bool {
    !output && !error
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    present ==> out == (expected && secret),
    runtime && out ==> present,
    !present ==> out == !runtime,
))]
pub(super) const fn root_valid(runtime: bool, present: bool, expected: bool, secret: bool) -> bool {
    if present {
        expected && secret
    } else {
        !runtime
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (!identity && destination),
))]
pub(super) const fn changes(destination: bool, identity: bool) -> bool {
    destination && !identity
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == ((destination || source) && !identity),
))]
pub(super) const fn moves(identity: bool, destination: bool, source: bool) -> bool {
    !identity && (destination || source)
}
