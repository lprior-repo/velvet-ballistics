#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (approval && actor && gate && run && evidence && prompt)))]
pub(super) const fn plain(
    approval: bool,
    actor: bool,
    gate: bool,
    run: bool,
    evidence: bool,
    prompt: bool,
) -> bool {
    gate && run && approval && actor && evidence && prompt
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (valid && action && identities && authorized && risk && separation && binding)))]
pub(super) const fn bound(
    valid: bool,
    action: bool,
    identities: bool,
    authorized: bool,
    risk: bool,
    separation: bool,
    binding: bool,
) -> bool {
    valid && identities && binding && action && risk && separation && authorized
}
