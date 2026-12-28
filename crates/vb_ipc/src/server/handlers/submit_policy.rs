#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum Kind {
    Named,
    Inline,
    Other,
}

/// Only an already typed submission lacks an envelope to check.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(ok => ensures
    ok == (command != Kind::Other && (envelope is Some ==> envelope->0 == command)),
))]
pub(crate) const fn accepts(command: Kind, envelope: Option<Kind>) -> bool {
    matches!(
        (command, envelope),
        (Kind::Named, None | Some(Kind::Named)) | (Kind::Inline, None | Some(Kind::Inline))
    )
}
