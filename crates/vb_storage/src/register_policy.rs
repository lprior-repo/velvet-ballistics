#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (ins == 1 && outs == 1 && input >= 11 && output >= 11 && 0 < timeout <= 60000),
))]
#[cfg_attr(flux, flux_rs::sig(fn(ins: u16, outs: u16, input: u32, output: u32, timeout: u64) -> bool[ins == 1 && outs == 1 && input >= 11 && output >= 11 && timeout > 0 && timeout <= 60000]))]
pub(crate) const fn shape(ins: u16, outs: u16, input: u32, output: u32, timeout: u64) -> bool {
    ins == 1 && outs == 1 && input >= 11 && output >= 11 && timeout != 0 && timeout <= 60_000
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (writes && external && key && capability && sized),
))]
pub(crate) const fn contract(
    writes: bool,
    external: bool,
    key: bool,
    capability: bool,
    sized: bool,
) -> bool {
    writes && external && key && capability && sized
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (action && executor && version && schema),
))]
pub(crate) const fn identity(action: bool, executor: bool, version: bool, schema: bool) -> bool {
    action && executor && version && schema
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (manifest && tested && timeout && enforced && recovery),
))]
pub(crate) const fn evidence(
    manifest: bool,
    tested: bool,
    timeout: bool,
    enforced: bool,
    recovery: bool,
) -> bool {
    manifest && tested && timeout && enforced && recovery
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (receipt || (!reconcile && blocked)),
))]
pub(crate) const fn recovery(blocked: bool, receipt: bool, reconcile: bool) -> bool {
    receipt || (blocked && !reconcile)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (namespace == requested && key == target),
))]
pub(crate) const fn scoped(namespace: u64, key: u64, requested: u64, target: u64) -> bool {
    namespace == requested && key == target
}
