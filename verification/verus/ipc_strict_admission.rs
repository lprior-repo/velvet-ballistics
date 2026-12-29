#[path = "../../crates/vb_runtime/src/recovery/full/admission/identity.rs"]
mod identity;

use identity::Mismatch;
use vstd::prelude::*;

verus! {

exec fn recovery_authority(
    run: bool,
    policy: bool,
    artifact: bool,
    source: bool,
    workflow: bool,
) -> (out: bool)
    ensures
        out == ((run && policy) && artifact && source && workflow),
{
    identity::validate(run, policy, artifact, source, workflow).is_ok()
}

exec fn first_refusal(
    run: bool,
    policy: bool,
    artifact: bool,
    source: bool,
    workflow: bool,
) -> (out: Result<(), Mismatch>)
    ensures
        !run ==> out == Err::<(), Mismatch>(Mismatch::Run),
        run && !policy ==> out == Err::<(), Mismatch>(Mismatch::Policy),
        run && policy && !artifact ==> out == Err::<(), Mismatch>(Mismatch::Artifact),
        run && policy && artifact && (!source || !workflow) ==> out == Err::<(), Mismatch>(Mismatch::Workflow),
{
    identity::validate(run, policy, artifact, source, workflow)
}

} // verus!
