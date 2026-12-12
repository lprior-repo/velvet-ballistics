use vstd::prelude::*;

verus! {

#[path = "extern_strict_admission_witness.rs"]
mod production;

pub use production::{
    production_strict_like,
    production_storage_backed,
    SpecRuntimePolicy,
    SpecStrictWitnessResult,
    SpecWitnessKind,
    strict_admission_witness_decision,
};

pub const REQUIRED_GATE_COUNT: u8 = 15;

pub open spec fn strict_like(policy: SpecRuntimePolicy) -> bool {
    production_strict_like_spec(policy)
}

pub open spec fn production_strict_like_spec(policy: SpecRuntimePolicy) -> bool {
    match policy {
        SpecRuntimePolicy::Strict => true,
        SpecRuntimePolicy::Journaled => true,
        SpecRuntimePolicy::Relaxed => false,
        SpecRuntimePolicy::Other => false,
    }
}

pub open spec fn storage_backed(witness: SpecWitnessKind) -> bool {
    production_storage_backed_spec(witness)
}

pub open spec fn production_storage_backed_spec(witness: SpecWitnessKind) -> bool {
    match witness {
        SpecWitnessKind::StorageAcceptedArtifact => true,
        SpecWitnessKind::RawWorkflowParts => false,
        SpecWitnessKind::RawCompiledWorkflow => false,
        SpecWitnessKind::AlwaysPresentStore => false,
    }
}

pub open spec fn valid_admission_witness(
    policy: SpecRuntimePolicy,
    witness: SpecWitnessKind,
) -> bool {
    strict_like(policy) ==> storage_backed(witness)
}

pub const PREPARED_GATE_COUNT: u8 = 0;

pub open spec fn spec_strict_admission_witness_decision(
    policy: SpecRuntimePolicy,
    witness: SpecWitnessKind,
    gate_count: int,
    prepared_proof_shape: bool,
) -> SpecStrictWitnessResult {
    if !strict_like(policy) {
        SpecStrictWitnessResult::NotStrictLike
    } else if !storage_backed(witness) {
        SpecStrictWitnessResult::WitnessNotStorageBacked
    } else if gate_count != PREPARED_GATE_COUNT as int {
        SpecStrictWitnessResult::GateCountInvalid
    } else if !prepared_proof_shape {
        SpecStrictWitnessResult::RequiredProofFlagMissing
    } else {
        SpecStrictWitnessResult::StrictAccepted
    }
}

pub assume_specification[ production::production_strict_like ](
    policy: SpecRuntimePolicy,
) -> (result: bool)
    ensures
        result == strict_like(policy),
;

pub assume_specification[ production::production_storage_backed ](
    witness: SpecWitnessKind,
) -> (result: bool)
    ensures
        result == storage_backed(witness),
;

pub assume_specification[ production::strict_admission_witness_decision ](
    policy: SpecRuntimePolicy,
    witness: SpecWitnessKind,
    gate_count: u8,
    prepared_proof_shape: bool,
) -> (result: SpecStrictWitnessResult)
    ensures
        result == spec_strict_admission_witness_decision(
            policy,
            witness,
            gate_count as int,
            prepared_proof_shape,
        ),
;

pub exec fn checked_strict_like(policy: SpecRuntimePolicy) -> (result: bool)
    ensures
        result == strict_like(policy),
{
    let result = production_strict_like(policy);
    assert(result == strict_like(policy));
    result
}

pub exec fn checked_storage_backed(witness: SpecWitnessKind) -> (result: bool)
    ensures
        result == storage_backed(witness),
{
    let result = production_storage_backed(witness);
    assert(result == storage_backed(witness));
    result
}

pub exec fn checked_strict_admission_witness_decision(
    policy: SpecRuntimePolicy,
    witness: SpecWitnessKind,
    gate_count: u8,
    prepared_proof_shape: bool,
) -> (result: SpecStrictWitnessResult)
    ensures
        result == spec_strict_admission_witness_decision(
            policy,
            witness,
            gate_count as int,
            prepared_proof_shape,
        ),
{
    let result = strict_admission_witness_decision(
        policy,
        witness,
        gate_count,
        prepared_proof_shape,
    );
    assert(result == spec_strict_admission_witness_decision(
        policy,
        witness,
        gate_count as int,
        prepared_proof_shape,
    ));
    result
}

pub proof fn proof_strict_requires_storage(witness: SpecWitnessKind)
    requires
        valid_admission_witness(SpecRuntimePolicy::Strict, witness),
    ensures
        storage_backed(witness),
{
    reveal(valid_admission_witness);
    reveal(strict_like);
    reveal(storage_backed);
    assert(strict_like(SpecRuntimePolicy::Strict));
    assert(strict_like(SpecRuntimePolicy::Strict) ==> storage_backed(witness));
    assert(storage_backed(witness));
}

pub proof fn proof_journaled_requires_storage(witness: SpecWitnessKind)
    requires
        valid_admission_witness(SpecRuntimePolicy::Journaled, witness),
    ensures
        storage_backed(witness),
{
    reveal(valid_admission_witness);
    reveal(strict_like);
    reveal(storage_backed);
    assert(strict_like(SpecRuntimePolicy::Journaled));
    assert(strict_like(SpecRuntimePolicy::Journaled) ==> storage_backed(witness));
    assert(storage_backed(witness));
}

pub proof fn proof_raw_parts_not_strict_witness()
    ensures
        !valid_admission_witness(SpecRuntimePolicy::Strict, SpecWitnessKind::RawWorkflowParts),
        !valid_admission_witness(SpecRuntimePolicy::Journaled, SpecWitnessKind::RawWorkflowParts),
{
    reveal(valid_admission_witness);
    reveal(strict_like);
    reveal(storage_backed);
    assert(strict_like(SpecRuntimePolicy::Strict));
    assert(!storage_backed(SpecWitnessKind::RawWorkflowParts));
    assert(!(strict_like(SpecRuntimePolicy::Strict) ==> storage_backed(
        SpecWitnessKind::RawWorkflowParts,
    )));
    assert(!valid_admission_witness(SpecRuntimePolicy::Strict, SpecWitnessKind::RawWorkflowParts));
    assert(strict_like(SpecRuntimePolicy::Journaled));
    assert(!(strict_like(SpecRuntimePolicy::Journaled) ==> storage_backed(
        SpecWitnessKind::RawWorkflowParts,
    )));
    assert(!valid_admission_witness(
        SpecRuntimePolicy::Journaled,
        SpecWitnessKind::RawWorkflowParts,
    ));
}

pub proof fn proof_raw_compiled_not_strict_witness()
    ensures
        !valid_admission_witness(SpecRuntimePolicy::Strict, SpecWitnessKind::RawCompiledWorkflow),
        !valid_admission_witness(
            SpecRuntimePolicy::Journaled,
            SpecWitnessKind::RawCompiledWorkflow,
        ),
{
    reveal(valid_admission_witness);
    reveal(strict_like);
    reveal(storage_backed);
    assert(strict_like(SpecRuntimePolicy::Strict));
    assert(!storage_backed(SpecWitnessKind::RawCompiledWorkflow));
    assert(!(strict_like(SpecRuntimePolicy::Strict) ==> storage_backed(
        SpecWitnessKind::RawCompiledWorkflow,
    )));
    assert(!valid_admission_witness(
        SpecRuntimePolicy::Strict,
        SpecWitnessKind::RawCompiledWorkflow,
    ));
    assert(strict_like(SpecRuntimePolicy::Journaled));
    assert(!(strict_like(SpecRuntimePolicy::Journaled) ==> storage_backed(
        SpecWitnessKind::RawCompiledWorkflow,
    )));
    assert(!valid_admission_witness(
        SpecRuntimePolicy::Journaled,
        SpecWitnessKind::RawCompiledWorkflow,
    ));
}

pub proof fn proof_always_present_not_strict_witness()
    ensures
        !valid_admission_witness(SpecRuntimePolicy::Strict, SpecWitnessKind::AlwaysPresentStore),
        !valid_admission_witness(SpecRuntimePolicy::Journaled, SpecWitnessKind::AlwaysPresentStore),
{
    reveal(valid_admission_witness);
    reveal(strict_like);
    reveal(storage_backed);
    assert(strict_like(SpecRuntimePolicy::Strict));
    assert(!storage_backed(SpecWitnessKind::AlwaysPresentStore));
    assert(!(strict_like(SpecRuntimePolicy::Strict) ==> storage_backed(
        SpecWitnessKind::AlwaysPresentStore,
    )));
    assert(!valid_admission_witness(
        SpecRuntimePolicy::Strict,
        SpecWitnessKind::AlwaysPresentStore,
    ));
    assert(strict_like(SpecRuntimePolicy::Journaled));
    assert(!(strict_like(SpecRuntimePolicy::Journaled) ==> storage_backed(
        SpecWitnessKind::AlwaysPresentStore,
    )));
    assert(!valid_admission_witness(
        SpecRuntimePolicy::Journaled,
        SpecWitnessKind::AlwaysPresentStore,
    ));
}

pub proof fn proof_storage_artifact_satisfies_strict_witness()
    ensures
        valid_admission_witness(
            SpecRuntimePolicy::Strict,
            SpecWitnessKind::StorageAcceptedArtifact,
        ),
        valid_admission_witness(
            SpecRuntimePolicy::Journaled,
            SpecWitnessKind::StorageAcceptedArtifact,
        ),
{
    reveal(valid_admission_witness);
    reveal(strict_like);
    reveal(storage_backed);
    assert(strict_like(SpecRuntimePolicy::Strict));
    assert(storage_backed(SpecWitnessKind::StorageAcceptedArtifact));
    assert(strict_like(SpecRuntimePolicy::Strict) ==> storage_backed(
        SpecWitnessKind::StorageAcceptedArtifact,
    ));
    assert(valid_admission_witness(
        SpecRuntimePolicy::Strict,
        SpecWitnessKind::StorageAcceptedArtifact,
    ));
    assert(strict_like(SpecRuntimePolicy::Journaled));
    assert(strict_like(SpecRuntimePolicy::Journaled) ==> storage_backed(
        SpecWitnessKind::StorageAcceptedArtifact,
    ));
    assert(valid_admission_witness(
        SpecRuntimePolicy::Journaled,
        SpecWitnessKind::StorageAcceptedArtifact,
    ));
}

pub proof fn proof_legacy_fifteen_gate_count_denied(
    policy: SpecRuntimePolicy,
    witness: SpecWitnessKind,
    prepared_proof_shape: bool,
)
    requires
        strict_like(policy),
        storage_backed(witness),
        prepared_proof_shape,
    ensures
        spec_strict_admission_witness_decision(policy, witness, 15, prepared_proof_shape)
            == SpecStrictWitnessResult::GateCountInvalid,
{
    reveal(spec_strict_admission_witness_decision);
    assert(PREPARED_GATE_COUNT == 0);
    let result = spec_strict_admission_witness_decision(policy, witness, 15, prepared_proof_shape);
    assert(result == SpecStrictWitnessResult::GateCountInvalid);
}

pub proof fn proof_prepared_gate_count_accepted(
    policy: SpecRuntimePolicy,
    witness: SpecWitnessKind,
    prepared_proof_shape: bool,
)
    requires
        strict_like(policy),
        storage_backed(witness),
        prepared_proof_shape,
    ensures
        spec_strict_admission_witness_decision(policy, witness, 0, prepared_proof_shape)
            == SpecStrictWitnessResult::StrictAccepted,
{
    reveal(spec_strict_admission_witness_decision);
    assert(PREPARED_GATE_COUNT == 0);
    let result = spec_strict_admission_witness_decision(policy, witness, 0, prepared_proof_shape);
    assert(result == SpecStrictWitnessResult::StrictAccepted);
}

}
fn main() {}
