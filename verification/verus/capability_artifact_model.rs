// at crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs:67-89.
// `verify_admission_capabilities` production cardinality-exact branch (chunk_005_admit_core.rs:166-182) plus the policy
// dispatch (chunk_005_admit_core.rs:67-89). The spec file attaches an exec contract
// (chunk_005_admit_core.rs:67-89) depends on `vb_storage::AcceptedArtifactStore`,
use vstd::prelude::*;

verus! {

#[path = "extern_capability_artifact_model.rs"]
mod production;

pub use production::{
    SpecAdmitError,
    SpecCapability,
    SpecRuntimePolicy,
    admit_artifact_run_with_certificate_floor,
};

pub open spec fn valid_capability_name(name_len: int) -> bool {
    0 < name_len && name_len <= 128
}

// membership check at crates/vb_core/src/capability.rs:42-65.
pub open spec fn spec_exact_capability_match(
    required: SpecCapability,
    granted: SpecCapability,
) -> bool {
    required.name == granted.name && required.action == granted.action
}

// crates/vb_core/src/capability.rs:42-65.
pub open spec fn exact_capability_match(
    required_name: int,
    required_action: int,
    granted_name: int,
    granted_action: int,
) -> bool {
    required_name == granted_name && required_action == granted_action
}

pub open spec fn exact_profile(
    required_count: int,
    granted_count: int,
    every_required_has_exact_grant: bool,
) -> bool {
    0 <= required_count && required_count == granted_count && every_required_has_exact_grant
}

pub open spec fn accepted_certificate_preserves_profile(
    contract_required_count: int,
    accepted_required_count: int,
) -> bool {
    0 <= contract_required_count && accepted_required_count == contract_required_count
}

// per-required subset check at crates/vb_runtime/src/admission/parts/chunk_005_admit_core.rs:170-172.
pub open spec fn all_required_granted(
    required: Seq<SpecCapability>,
    granted: Seq<SpecCapability>,
) -> bool {
    forall|i: int|
        #![trigger required[i]]
        0 <= i < required.len() ==> exists|j: int|
            #![trigger granted[j]]
            0 <= j < granted.len() && spec_exact_capability_match(required[i], granted[j])
}

pub open spec fn gate12_schema_valid(
    name_len: int,
    action_matches_contract: bool,
    duplicate_requirement: bool,
) -> bool {
    valid_capability_name(name_len) && action_matches_contract && !duplicate_requirement
}

// branch (chunk_005_admit_core.rs:166-182) plus the policy dispatch
// (chunk_005_admit_core.rs:67-89). This is the mathematical model the bridge
pub open spec fn spec_admit_decision(
    policy: SpecRuntimePolicy,
    required_count: int,
    granted_count: int,
    all_required_granted_flag: bool,
    earlier_gates_passed: bool,
) -> SpecAdmitError {
    match policy {
        SpecRuntimePolicy::Strict | SpecRuntimePolicy::Journaled => {
            if !earlier_gates_passed {
                SpecAdmitError::ArtifactDigestMismatch
            } else if !all_required_granted_flag {
                SpecAdmitError::CapabilityDenied
            } else if required_count != granted_count {
                SpecAdmitError::CapabilityCountMismatch {
                    required_count: required_count as u64,
                    granted_count: granted_count as u64,
                }
            } else {
                SpecAdmitError::Ok
            }
        },
        SpecRuntimePolicy::Relaxed => SpecAdmitError::Ok,
        SpecRuntimePolicy::Other => SpecAdmitError::ArtifactInvalidProofFlag,
    }
}

pub open spec fn spec_cardinality_exact_admit(
    required: Seq<SpecCapability>,
    granted: Seq<SpecCapability>,
) -> Result<(), SpecAdmitError> {
    if required.len() != granted.len() {
        Err(
            SpecAdmitError::CapabilityCountMismatch {
                required_count: required.len() as u64,
                granted_count: granted.len() as u64,
            },
        )
    } else if forall|i: int|
        #![trigger required[i]]
        0 <= i < required.len() ==> exists|j: int|
            #![trigger granted[j]]
            0 <= j < granted.len() && spec_exact_capability_match(required[i], granted[j]) {
        Ok(())
    } else {
        Err(SpecAdmitError::CapabilityDenied)
    }
}

// RA-023 behavior recorded in chunk_005_admit_core.rs:166-182.
// chunk_005_admit_core.rs:67-89.
pub assume_specification[ production::admit_artifact_run_with_certificate_floor ](
    policy: SpecRuntimePolicy,
    required_count: u64,
    granted_count: u64,
    all_required_granted_flag: bool,
    earlier_gates_passed: bool,
) -> (result: SpecAdmitError)
    ensures

        result == spec_admit_decision(
            policy,
            required_count as int,
            granted_count as int,
            all_required_granted_flag,
            earlier_gates_passed,
        ),
;

pub exec fn checked_admit_artifact_run_with_certificate_floor(
    policy: SpecRuntimePolicy,
    required_count: u64,
    granted_count: u64,
    all_required_granted_flag: bool,
    earlier_gates_passed: bool,
) -> (result: SpecAdmitError)
    ensures

        result == spec_admit_decision(
            policy,
            required_count as int,
            granted_count as int,
            all_required_granted_flag,
            earlier_gates_passed,
        ),
{
    let first = admit_artifact_run_with_certificate_floor(
        policy,
        required_count,
        granted_count,
        all_required_granted_flag,
        earlier_gates_passed,
    );
    let second = admit_artifact_run_with_certificate_floor(
        policy,
        required_count,
        granted_count,
        all_required_granted_flag,
        earlier_gates_passed,
    );
    assert(first == second);
    assert(first == spec_admit_decision(
        policy,
        required_count as int,
        granted_count as int,
        all_required_granted_flag,
        earlier_gates_passed,
    ));
    first
}

pub proof fn proof_exact_match_requires_name_and_action(
    required_name: int,
    required_action: int,
    granted_name: int,
    granted_action: int,
)
    requires
        exact_capability_match(required_name, required_action, granted_name, granted_action),
    ensures
        required_name == granted_name,
        required_action == granted_action,
{
    assert(required_name == granted_name);
    assert(required_action == granted_action);
}

pub proof fn proof_prefix_or_action_mismatch_denies(
    required_name: int,
    required_action: int,
    granted_name: int,
    granted_action: int,
)
    requires
        required_name != granted_name || required_action != granted_action,
    ensures
        !exact_capability_match(required_name, required_action, granted_name, granted_action),
{
    assert(!exact_capability_match(required_name, required_action, granted_name, granted_action));
}

pub proof fn proof_exact_profile_requires_cardinality(
    required_count: int,
    granted_count: int,
    every_required_has_exact_grant: bool,
)
    requires
        exact_profile(required_count, granted_count, every_required_has_exact_grant),
    ensures
        required_count == granted_count,
        every_required_has_exact_grant,
{
    assert(required_count == granted_count);
    assert(every_required_has_exact_grant);
}

pub proof fn proof_missing_or_excess_grants_deny(required_count: int, granted_count: int)
    requires
        0 <= required_count,
        required_count != granted_count,
    ensures
        !exact_profile(required_count, granted_count, true),
{
    assert(!exact_profile(required_count, granted_count, true));
}

pub proof fn proof_certificate_preserves_required_capabilities(
    contract_required_count: int,
    accepted_required_count: int,
)
    requires
        accepted_certificate_preserves_profile(contract_required_count, accepted_required_count),
    ensures
        accepted_required_count == contract_required_count,
        contract_required_count >= 0,
{
    assert(accepted_required_count == contract_required_count);
    assert(contract_required_count >= 0);
}

pub proof fn proof_cardinality_mismatch_carries_raw_counts(
    policy: SpecRuntimePolicy,
    required_count: u64,
    granted_count: u64,
    all_required_granted_flag: bool,
    earlier_gates_passed: bool,
)
    requires
        policy == SpecRuntimePolicy::Strict || policy == SpecRuntimePolicy::Journaled,
        earlier_gates_passed,
        all_required_granted_flag,
        required_count != granted_count,
    ensures

        match spec_admit_decision(
            policy,
            required_count as int,
            granted_count as int,
            all_required_granted_flag,
            earlier_gates_passed,
        ) {
            SpecAdmitError::CapabilityCountMismatch { required_count: rc, granted_count: gc } => {
                rc == required_count && gc == granted_count
            },
            _ => false,
        },
{
    let decision = spec_admit_decision(
        policy,
        required_count as int,
        granted_count as int,
        all_required_granted_flag,
        earlier_gates_passed,
    );
    assert(decision == SpecAdmitError::CapabilityCountMismatch { required_count, granted_count });
}

pub proof fn proof_cardinality_match_admits_success(
    policy: SpecRuntimePolicy,
    required_count: u64,
    granted_count: u64,
    all_required_granted_flag: bool,
    earlier_gates_passed: bool,
)
    requires
        policy == SpecRuntimePolicy::Strict || policy == SpecRuntimePolicy::Journaled,
        earlier_gates_passed,
        all_required_granted_flag,
        required_count == granted_count,
    ensures

        spec_admit_decision(
            policy,
            required_count as int,
            granted_count as int,
            all_required_granted_flag,
            earlier_gates_passed,
        ) == SpecAdmitError::Ok,
{
    let decision = spec_admit_decision(
        policy,
        required_count as int,
        granted_count as int,
        all_required_granted_flag,
        earlier_gates_passed,
    );
    assert(decision == SpecAdmitError::Ok);
}

// per-required subset check at chunk_005_admit_core.rs:170-172 to its correct
pub proof fn proof_missing_required_returns_capability_denied(
    policy: SpecRuntimePolicy,
    required_count: u64,
    granted_count: u64,
    earlier_gates_passed: bool,
)
    requires
        policy == SpecRuntimePolicy::Strict || policy == SpecRuntimePolicy::Journaled,
        earlier_gates_passed,
    ensures
        match spec_admit_decision(
            policy,
            required_count as int,
            granted_count as int,
            false,
            earlier_gates_passed,
        ) {
            SpecAdmitError::CapabilityDenied => true,
            _ => false,
        },
{
    let decision = spec_admit_decision(
        policy,
        required_count as int,
        granted_count as int,
        false,
        earlier_gates_passed,
    );
    assert(decision == SpecAdmitError::CapabilityDenied);
}

// loading and capability checking at chunk_005_admit_core.rs:84).
pub proof fn proof_relaxed_policy_always_admits(
    required_count: u64,
    granted_count: u64,
    all_required_granted_flag: bool,
    earlier_gates_passed: bool,
)
    ensures
        spec_admit_decision(
            SpecRuntimePolicy::Relaxed,
            required_count as int,
            granted_count as int,
            all_required_granted_flag,
            earlier_gates_passed,
        ) == SpecAdmitError::Ok,
{
    let decision = spec_admit_decision(
        SpecRuntimePolicy::Relaxed,
        required_count as int,
        granted_count as int,
        all_required_granted_flag,
        earlier_gates_passed,
    );
    assert(decision == SpecAdmitError::Ok);
}

// ArtifactInvalidProofFlag (chunk_005_admit_core.rs:85-87 catch-all).
pub proof fn proof_other_policy_returns_invalid_proof_flag(
    required_count: u64,
    granted_count: u64,
    all_required_granted_flag: bool,
    earlier_gates_passed: bool,
)
    ensures
        spec_admit_decision(
            SpecRuntimePolicy::Other,
            required_count as int,
            granted_count as int,
            all_required_granted_flag,
            earlier_gates_passed,
        ) == SpecAdmitError::ArtifactInvalidProofFlag,
{
    let decision = spec_admit_decision(
        SpecRuntimePolicy::Other,
        required_count as int,
        granted_count as int,
        all_required_granted_flag,
        earlier_gates_passed,
    );
    assert(decision == SpecAdmitError::ArtifactInvalidProofFlag);
}

// projection, mirroring the production surface at chunk_005_admit_core.rs:132-164.
pub proof fn proof_earlier_gate_failure_collapses_to_digest_mismatch(
    policy: SpecRuntimePolicy,
    required_count: u64,
    granted_count: u64,
    all_required_granted_flag: bool,
)
    requires
        policy == SpecRuntimePolicy::Strict || policy == SpecRuntimePolicy::Journaled,
    ensures
        spec_admit_decision(
            policy,
            required_count as int,
            granted_count as int,
            all_required_granted_flag,
            false,
        ) == SpecAdmitError::ArtifactDigestMismatch,
{
    let decision = spec_admit_decision(
        policy,
        required_count as int,
        granted_count as int,
        all_required_granted_flag,
        false,
    );
    assert(decision == SpecAdmitError::ArtifactDigestMismatch);
}

pub proof fn proof_spec_cardinality_mismatch_returns_typed_count(
    required: Seq<SpecCapability>,
    granted: Seq<SpecCapability>,
)
    requires
        required.len() != granted.len(),
    ensures
        match spec_cardinality_exact_admit(required, granted) {
            Err(SpecAdmitError::CapabilityCountMismatch { required_count, granted_count }) => {
                required_count == required.len() as u64 && granted_count == granted.len() as u64
            },
            _ => false,
        },
{
    assert(spec_cardinality_exact_admit(required, granted).is_err());
}

pub proof fn proof_spec_cardinality_match_admits(
    required: Seq<SpecCapability>,
    granted: Seq<SpecCapability>,
)
    requires
        required.len() == granted.len(),
        all_required_granted(required, granted),
    ensures
        match spec_cardinality_exact_admit(required, granted) {
            Err(SpecAdmitError::CapabilityCountMismatch { .. }) => false,
            _ => true,
        },
{
}

fn main() {
}

}
