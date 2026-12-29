#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (!blank && bytes <= cap)))]
#[cfg_attr(flux, flux_rs::sig(fn(blank: bool, bytes: usize, cap: usize) -> bool[!blank && bytes <= cap]))]
pub(super) const fn text(blank: bool, bytes: usize, cap: usize) -> bool {
    !blank && bytes <= cap
}

/// Public fields and decoded identities must already have the canonical bytes
/// produced by the constructors. Never normalize an identity inside a receipt.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out <==> (bytes == trimmed && 0 < bytes <= cap),
))]
pub(super) const fn canonical(bytes: usize, trimmed: usize, cap: usize) -> bool {
    bytes == trimmed && text(trimmed == 0, trimmed, cap)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (high && !reversible)))]
pub(super) const fn display(high: bool, reversible: bool) -> bool {
    high && !reversible
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (gate && run && action && actor)))]
pub(super) const fn identified(gate: bool, run: bool, action: bool, actor: bool) -> bool {
    gate && run && action && actor
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (!artifact_zero && !policy_zero && !input_zero && attempt)))]
pub(super) const fn binding(
    artifact_zero: bool,
    policy_zero: bool,
    input_zero: bool,
    attempt: bool,
) -> bool {
    attempt && !(artifact_zero || policy_zero || input_zero)
}
