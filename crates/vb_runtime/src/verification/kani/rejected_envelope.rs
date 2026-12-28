use super::{AcceptedArtifactStore, AdmissionError, RunAdmission, route_admission};
use vb_core::{CapabilitySet, RunId, RuntimePolicy, WorkflowDigest};

// These fixtures must reject before decoding any workflow. Reaching the
// verification continuation would itself violate the stronger ordering claim.
pub(crate) fn admit_rejected_envelope(
    store: &dyn AcceptedArtifactStore,
    policy: RuntimePolicy,
    run: RunId,
    digest: WorkflowDigest,
    caps: CapabilitySet,
) -> Result<RunAdmission, AdmissionError> {
    route_admission(store, policy, run, digest, caps, |_, _| {
        panic!("invalid envelope reached workflow verification")
    })
}
