#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(flux, flux_rs::reflect)]
pub(crate) enum Identity {
    Version,
    Workflow,
    Artifact,
    Run,
    Dimensions,
    Matches,
}

/// Both pairs are (steps, slots). The caller widens the plan instead of narrowing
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
#[cfg_attr(flux, flux_rs::sig(fn(version: u16, workflow: bool, artifact: bool, run: bool,
       (usize[@steps], usize[@slots]), (usize[@nodes], usize[@values]))
    -> Identity[if version != 3 { Identity::Version } else if workflow == false { Identity::Workflow }
        else if !artifact { Identity::Artifact } else if !run { Identity::Run }
        else if steps != nodes || slots != values { Identity::Dimensions } else { Identity::Matches }]))]
pub(crate) fn classify(
    version: u16,
    workflow: bool,
    artifact: bool,
    run: bool,
    frame: (usize, usize),
    plan: (usize, usize),
) -> Identity {
    if version != 3 {
        Identity::Version
    } else if !workflow {
        Identity::Workflow
    } else if !artifact {
        Identity::Artifact
    } else if !run {
        Identity::Run
    } else if frame.0 != plan.0 || frame.1 != plan.1 {
        Identity::Dimensions
    } else {
        Identity::Matches
    }
}
