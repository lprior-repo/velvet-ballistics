#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Mismatch {
    Run,
    Policy,
    Artifact,
    Workflow,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == Ok::<(), Mismatch>(())) == (run && policy && artifact && source && workflow),
    (out == Err::<(), Mismatch>(Mismatch::Run)) == !run,
    (out == Err::<(), Mismatch>(Mismatch::Policy)) == (run && !policy),
    (out == Err::<(), Mismatch>(Mismatch::Artifact)) == (run && policy && !artifact),
    (out == Err::<(), Mismatch>(Mismatch::Workflow)) == (run && policy && artifact && !(source && workflow)),
))]
pub(super) fn validate(
    run: bool,
    policy: bool,
    artifact: bool,
    source: bool,
    workflow: bool,
) -> Result<(), Mismatch> {
    if !run {
        Err(Mismatch::Run)
    } else if !policy {
        Err(Mismatch::Policy)
    } else if !artifact {
        Err(Mismatch::Artifact)
    } else if !source || !workflow {
        Err(Mismatch::Workflow)
    } else {
        Ok(())
    }
}
