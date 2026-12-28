#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Layer {
    Emergency,
    Deny,
    Rule,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == Layer::Emergency) == emergency,
    (out == Layer::Deny) == (!emergency && (secret || !matching)),
    (out == Layer::Rule) == (!emergency && !secret && matching),
))]
pub(super) const fn select(emergency: bool, secret: bool, matching: bool) -> Layer {
    if emergency {
        Layer::Emergency
    } else if secret || !matching {
        Layer::Deny
    } else {
        Layer::Rule
    }
}
