// DRIFT POLICY: `crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs:67-89`
//                                 crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs:67-89
//                                          crates/vb_storage/src/admission/proof.rs:63-78;
//                                          crates/vb_storage/src/admission/verification.rs:61-108,
//                                          (crates/vb_runtime/src/admission/parts/chunk_003_stores.rs:59-76).
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

#[derive(Clone, Copy)]
pub enum SpecRuntimePolicy {
    Strict,
    Journaled,
    Relaxed,
    Other,
}

#[derive(Clone, Copy)]
pub enum SpecWitnessKind {
    StorageAcceptedArtifact,
    RawWorkflowParts,
    RawCompiledWorkflow,
    AlwaysPresentStore,
}

#[derive(Clone, Copy)]
pub enum SpecStrictWitnessResult {
    StrictAccepted,
    NotStrictLike,
    WitnessNotStorageBacked,
    GateCountInvalid,
    RequiredProofFlagMissing,
}

#[verifier::external]
pub fn production_strict_like(policy: SpecRuntimePolicy) -> bool {
    match policy {
        SpecRuntimePolicy::Strict => true,
        SpecRuntimePolicy::Journaled => true,
        SpecRuntimePolicy::Relaxed => false,
        SpecRuntimePolicy::Other => false,
    }
}

#[verifier::external]
pub fn production_storage_backed(witness: SpecWitnessKind) -> bool {
    match witness {
        SpecWitnessKind::StorageAcceptedArtifact => true,
        SpecWitnessKind::RawWorkflowParts => false,
        SpecWitnessKind::RawCompiledWorkflow => false,
        SpecWitnessKind::AlwaysPresentStore => false,
    }
}

#[verifier::external]
pub fn strict_admission_witness_decision(
    policy: SpecRuntimePolicy,
    witness: SpecWitnessKind,
    gate_count: u8,
    prepared_proof_shape: bool,
) -> SpecStrictWitnessResult {
    if !production_strict_like(policy) {
        SpecStrictWitnessResult::NotStrictLike
    } else if !production_storage_backed(witness) {
        SpecStrictWitnessResult::WitnessNotStorageBacked
    } else if gate_count != 0 {
        // (crates/vb_storage/src/admission/proof.rs:63-78). The literal is
        SpecStrictWitnessResult::GateCountInvalid
    } else if !prepared_proof_shape {
        SpecStrictWitnessResult::RequiredProofFlagMissing
    } else {
        SpecStrictWitnessResult::StrictAccepted
    }
}
