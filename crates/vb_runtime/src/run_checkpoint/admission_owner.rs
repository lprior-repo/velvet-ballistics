#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Owner {
    ForeignRun,
    ForeignArtifact,
    Bound,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is ForeignRun <==> admitted != run,
    out is ForeignArtifact <==> (admitted == run && !same_artifact),
    out is Bound <==> (admitted == run && same_artifact),
))]
pub(crate) fn bind(admitted: u64, run: u64, same_artifact: bool) -> Owner {
    if admitted != run {
        Owner::ForeignRun
    } else if !same_artifact {
        Owner::ForeignArtifact
    } else {
        Owner::Bound
    }
}
