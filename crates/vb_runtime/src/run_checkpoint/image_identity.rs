#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Identity {
    Version,
    Workflow,
    Artifact,
    Run,
    Dimensions,
    Matches,
}

/// Both pairs are (steps, slots). Widen the plan counts instead of narrowing
/// an untrusted length, so a frame larger than u16::MAX cannot wrap to fit.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is Version <==> version != 3,
    out is Workflow <==> (version == 3 && !workflow),
    out is Artifact <==> (version == 3 && workflow && !artifact),
    out is Run <==> (version == 3 && workflow && artifact && !run),
    out is Dimensions <==> (version == 3 && workflow && artifact && run
        && (frame.0 != plan.0 || frame.1 != plan.1)),
    out is Matches <==> (version == 3 && workflow && artifact && run
        && frame.0 == plan.0 && frame.1 == plan.1),
))]
pub(crate) fn classify(
    version: u16,
    workflow: bool,
    artifact: bool,
    run: bool,
    frame: (usize, usize),
    plan: (u16, u16),
) -> Identity {
    if version != 3 {
        Identity::Version
    } else if !workflow {
        Identity::Workflow
    } else if !artifact {
        Identity::Artifact
    } else if !run {
        Identity::Run
    } else if frame.0 != usize::from(plan.0) || frame.1 != usize::from(plan.1) {
        Identity::Dimensions
    } else {
        Identity::Matches
    }
}
