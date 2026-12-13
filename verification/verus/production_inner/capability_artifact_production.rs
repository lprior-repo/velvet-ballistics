//   - `vb_core::capability::Capability`     (crates/vb_core/src/capability.rs:7-24)
//   - `vb_runtime::admission::AdmissionError` (crates/vb_runtime/src/admission/parts/chunk_001_types_errors_traits.rs:43-131)
//                                              (crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs:67-89)
//   - `admit_artifact_run_with_certificate_floor` projected to a pure decision fn.
// DRIFT POLICY: `crates/vb_runtime/src/admission/parts/chunk_001_types_errors_traits.rs:43-131`
//                + `crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs:67-89`
//   - `Capability`            <- crates/vb_core/src/capability.rs:7-24
//   - `RuntimePolicy`         <- crates/vb_core/src/policy.rs
//   - `AdmissionError`        <- crates/vb_runtime/src/admission/parts/chunk_001_types_errors_traits.rs:43-131
//   - `admit_artifact_run_with_certificate_floor`
//                                  <- crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs:67-89
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

#[derive(Clone, Copy)]
pub struct SpecCapability {
    pub name: u64,
    pub action: u16,
}

#[derive(Clone, Copy)]
pub enum SpecRuntimePolicy {
    Strict,
    Journaled,
    Relaxed,
    Other,
}

#[derive(Clone, Copy)]
pub enum SpecAdmitError {
    Ok,
    CapabilityCountMismatch {
        required_count: u64,
        granted_count: u64,
    },
    CapabilityDenied,
    ArtifactNotFound,
    ArtifactEnvelopeDecodeFailed,
    ArtifactInvalidGateCount,
    ArtifactInvalidProofFlag,
    ArtifactDigestMismatch,
    ArtifactCertificateStale,
}

#[verifier::external]
pub fn admit_artifact_run_with_certificate_floor(
    policy: SpecRuntimePolicy,
    required_count: u64,
    granted_count: u64,
    all_required_granted: bool,
    earlier_gates_passed: bool,
) -> SpecAdmitError {
    match policy {
        SpecRuntimePolicy::Strict | SpecRuntimePolicy::Journaled => {
            if !earlier_gates_passed {
                SpecAdmitError::ArtifactDigestMismatch
            } else if !all_required_granted {
                SpecAdmitError::CapabilityDenied
            } else if required_count != granted_count {
                SpecAdmitError::CapabilityCountMismatch {
                    required_count,
                    granted_count,
                }
            } else {
                SpecAdmitError::Ok
            }
        }
        SpecRuntimePolicy::Relaxed => SpecAdmitError::Ok,
        SpecRuntimePolicy::Other => SpecAdmitError::ArtifactInvalidProofFlag,
    }
}
