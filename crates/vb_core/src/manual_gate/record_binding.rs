#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (gate && run && action && evidence && prompt && escalation)))]
pub(super) const fn same_gate(
    gate: bool,
    run: bool,
    action: bool,
    evidence: bool,
    prompt: bool,
    escalation: bool,
) -> bool {
    gate && run && action && evidence && prompt && escalation
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (valid && binding)))]
pub(super) const fn paired(valid: bool, binding: bool) -> bool {
    binding && valid
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (record && binding && risk && separation)))]
pub(super) const fn extend(record: bool, binding: bool, risk: bool, separation: bool) -> bool {
    paired(record, binding) && risk && separation
}
