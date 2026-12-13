// `WorkflowDigest` crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:191-193;
//                                               crates/vb_storage/src/admission/proof.rs:36-49;
// `VerificationWarning` crates/vb_storage/src/admission/proof.rs:4-8)
// `ObligationKind` crates/vb_core/src/artifact.rs:7-18,
//   - `PackedArtifactEvidence` (mirror of crates/vb_core/src/action_pack.rs:81-84),
//     `ActionId` (mirror of crates/vb_core/src/ids/mod.rs:52),
//     `RuntimePolicy` (mirror of crates/vb_core/src/policy.rs:128-132)
// `EVIDENCE_VERSION` crates/vb_storage/src/admission/verification.rs:9)
//                                               crates/vb_storage/src/admission.rs:24-35;
// `verification_proof_core` crates/vb_storage/src/admission/proof.rs:63-78)
//                                               at crates/vb_storage/src/admission/proof.rs:63-78 plus
// `prepare_with_profile` crates/vb_storage/src/admission/verification.rs:33-45;
//                                               verification.rs:56-84 via
//                                               at verification.rs:147-162)
// `WorkflowDigest` crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:193)
//                                               crates/vb_storage/src/admission/digest.rs:21-26)
use vstd::prelude::*;

verus! {

#[path = "extern_admission_artifact_model.rs"]
mod production;

pub use production::{
    AcceptedArtifact,
    ActionId,
    ArtifactEvidence,
    ArtifactVerificationEvidence,
    AssumptionId,
    ObligationClosure,
    ObligationKind,
    PackedArtifactEvidence,
    RuntimePolicy,
    VerificationLedgerEntry,
    VerificationProof,
    VerificationWarning,
    WorkflowDigest,
    artifact_digest_bound,
    digest_eq,
    proof_matches_prepared_shape,
};

// (`crates/vb_storage/src/admission/proof.rs:63-78`).
pub const PREPARED_GATE_COUNT: u8 = 0;

// (`crates/vb_storage/src/admission/verification.rs:9`).
pub const PREPARED_EVIDENCE_VERSION: u16 = 3;

pub open spec fn prepared_gate_count() -> int {
    PREPARED_GATE_COUNT as int
}

pub open spec fn prepared_evidence_version() -> int {
    PREPARED_EVIDENCE_VERSION as int
}

// (`crates/vb_storage/src/admission/proof.rs:63-78`), `VerificationProof::new`
// `Unverified` (crates/vb_storage/src/admission/proof.rs:82-98), and
// (`crates/vb_storage/src/admission/verification.rs:33-45`).
pub fn proof_matches_prepared_shape_exec(proof: &production::VerificationProof) -> bool {
    production::proof_matches_prepared_shape(proof)
}

// `crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:193`.
pub fn digest_eq_exec(a: &production::WorkflowDigest, b: &production::WorkflowDigest) -> bool {
    production::digest_eq(a, b)
}

// `crates/vb_storage/src/admission/digest.rs:21-26`.
pub fn artifact_digest_bound_exec(artifact: &production::AcceptedArtifact) -> bool {
    production::artifact_digest_bound(artifact)
}

// `crates/vb_storage/src/admission/proof.rs:63-78`, the empty collections
// crates/vb_storage/src/admission/proof.rs:82-98, plus the flag assignments and evidence wrap
// `crates/vb_storage/src/admission/verification.rs:33-45`.
pub assume_specification[ production::proof_matches_prepared_shape ](
    proof: &production::VerificationProof,
) -> (r: bool)
    ensures
        r == prepared_proof_shape(
            proof.gate_count as int,
            proof.bounded_claimed,
            proof.taint_safe_claimed,
            proof.retry_safe_claimed,
            proof.durable,
            proof.replayable_claimed,
            proof.idempotency_verified_claimed,
            proof.idempotency_keyed@.len() == 0,
            proof.idempotency_attested@.len() == 0,
            proof.warnings@.len() == 0,
            &proof.evidence,
        ),
;

// `crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:193`.
pub assume_specification[ production::digest_eq ](
    a: &production::WorkflowDigest,
    b: &production::WorkflowDigest,
) -> (r: bool)
    ensures
        r == (a.0 == b.0),
;

// `crates/vb_storage/src/admission/digest.rs:21-26`, which sets both
pub assume_specification[ production::artifact_digest_bound ](
    artifact: &production::AcceptedArtifact,
) -> (r: bool)
    ensures
        r == (artifact.digest.0 == artifact.verification.digest.0),
;

// at `crates/vb_storage/src/admission/proof.rs:63-78` plus the flag
// `crates/vb_storage/src/admission/verification.rs:33-45`).
pub open spec fn prepared_proof_flags(
    bounded: bool,
    taint_safe: bool,
    retry_safe: bool,
    durable: bool,
    replayable: bool,
    idempotency_verified: bool,
) -> bool {
    &&& bounded
    &&& idempotency_verified
    &&& !taint_safe
    &&& !retry_safe
    &&& !durable
    &&& !replayable
}

// `crates/vb_storage/src/admission/proof.rs:82-98` leaves them empty and
pub open spec fn prepared_proof_collections(
    keyed_empty: bool,
    attested_empty: bool,
    warnings_empty: bool,
) -> bool {
    &&& keyed_empty
    &&& attested_empty
    &&& warnings_empty
}

// `crates/vb_storage/src/admission/verification.rs:98-110` rejects
pub open spec fn evidence_is_verified_v3(evidence: &production::ArtifactEvidence) -> bool {
    match evidence {
        production::ArtifactEvidence::Verified(inner) => {
            inner.schema_version as int == prepared_evidence_version()
        },
        _ => false,
    }
}

pub open spec fn prepared_proof_shape(
    gate_count: int,
    bounded: bool,
    taint_safe: bool,
    retry_safe: bool,
    durable: bool,
    replayable: bool,
    idempotency_verified: bool,
    keyed_empty: bool,
    attested_empty: bool,
    warnings_empty: bool,
    evidence: &production::ArtifactEvidence,
) -> bool {
    &&& gate_count == prepared_gate_count()
    &&& prepared_proof_flags(
        bounded,
        taint_safe,
        retry_safe,
        durable,
        replayable,
        idempotency_verified,
    )
    &&& prepared_proof_collections(keyed_empty, attested_empty, warnings_empty)
    &&& evidence_is_verified_v3(evidence)
}

pub open spec fn digest_binding_valid(
    accepted_digest: int,
    compiled_digest: int,
    header_digest: int,
    admission_digest: int,
) -> bool {
    &&& accepted_digest == compiled_digest
    &&& compiled_digest == header_digest
    &&& header_digest == admission_digest
}

pub open spec fn strict_admission_valid(
    gate_count: int,
    bounded: bool,
    taint_safe: bool,
    retry_safe: bool,
    durable: bool,
    replayable: bool,
    idempotency_verified: bool,
    keyed_empty: bool,
    attested_empty: bool,
    warnings_empty: bool,
    evidence: &production::ArtifactEvidence,
    accepted_digest: int,
    compiled_digest: int,
    header_digest: int,
    admission_digest: int,
) -> bool {
    &&& prepared_proof_shape(
        gate_count,
        bounded,
        taint_safe,
        retry_safe,
        durable,
        replayable,
        idempotency_verified,
        keyed_empty,
        attested_empty,
        warnings_empty,
        evidence,
    )
    &&& digest_binding_valid(accepted_digest, compiled_digest, header_digest, admission_digest)
}

pub proof fn proof_prepared_shape_requires_zero_gate_count_and_flags(
    proof: &production::VerificationProof,
)
    requires
        prepared_proof_shape(
            proof.gate_count as int,
            proof.bounded_claimed,
            proof.taint_safe_claimed,
            proof.retry_safe_claimed,
            proof.durable,
            proof.replayable_claimed,
            proof.idempotency_verified_claimed,
            proof.idempotency_keyed@.len() == 0,
            proof.idempotency_attested@.len() == 0,
            proof.warnings@.len() == 0,
            &proof.evidence,
        ),
    ensures
        proof.gate_count as int == prepared_gate_count(),
        proof.bounded_claimed,
        proof.idempotency_verified_claimed,
        !proof.taint_safe_claimed,
        !proof.retry_safe_claimed,
        !proof.durable,
        !proof.replayable_claimed,
        proof.idempotency_keyed@.len() == 0,
        proof.idempotency_attested@.len() == 0,
        proof.warnings@.len() == 0,
        evidence_is_verified_v3(&proof.evidence),
{
    reveal(prepared_proof_shape);
    reveal(prepared_gate_count);
    reveal(prepared_proof_flags);
    reveal(prepared_proof_collections);
    reveal(evidence_is_verified_v3);
    assert(proof.gate_count as int == prepared_gate_count());
    assert(proof.bounded_claimed);
    assert(proof.idempotency_verified_claimed);
    assert(!proof.taint_safe_claimed);
    assert(!proof.retry_safe_claimed);
    assert(!proof.durable);
    assert(!proof.replayable_claimed);
    assert(proof.idempotency_keyed@.len() == 0);
    assert(proof.idempotency_attested@.len() == 0);
    assert(proof.warnings@.len() == 0);
    assert(evidence_is_verified_v3(&proof.evidence));
}

pub proof fn proof_nonzero_gate_count_denies(
    gate_count: int,
    bounded: bool,
    taint_safe: bool,
    retry_safe: bool,
    durable: bool,
    replayable: bool,
    idempotency_verified: bool,
    keyed_empty: bool,
    attested_empty: bool,
    warnings_empty: bool,
    evidence: &production::ArtifactEvidence,
)
    requires
        gate_count != prepared_gate_count(),
    ensures
        !prepared_proof_shape(
            gate_count,
            bounded,
            taint_safe,
            retry_safe,
            durable,
            replayable,
            idempotency_verified,
            keyed_empty,
            attested_empty,
            warnings_empty,
            evidence,
        ),
{
    reveal(prepared_proof_shape);
    reveal(prepared_gate_count);
    let valid = prepared_proof_shape(
        gate_count,
        bounded,
        taint_safe,
        retry_safe,
        durable,
        replayable,
        idempotency_verified,
        keyed_empty,
        attested_empty,
        warnings_empty,
        evidence,
    );
    assert(!valid);
}

pub proof fn proof_missing_required_flag_denies(
    gate_count: int,
    bounded: bool,
    taint_safe: bool,
    retry_safe: bool,
    durable: bool,
    replayable: bool,
    idempotency_verified: bool,
    keyed_empty: bool,
    attested_empty: bool,
    warnings_empty: bool,
    evidence: &production::ArtifactEvidence,
)
    requires
        !bounded || !idempotency_verified,
    ensures
        !prepared_proof_shape(
            gate_count,
            bounded,
            taint_safe,
            retry_safe,
            durable,
            replayable,
            idempotency_verified,
            keyed_empty,
            attested_empty,
            warnings_empty,
            evidence,
        ),
{
    reveal(prepared_proof_shape);
    reveal(prepared_proof_flags);
    let valid = prepared_proof_shape(
        gate_count,
        bounded,
        taint_safe,
        retry_safe,
        durable,
        replayable,
        idempotency_verified,
        keyed_empty,
        attested_empty,
        warnings_empty,
        evidence,
    );
    assert(!valid);
}

pub proof fn proof_forbidden_flag_denies(
    gate_count: int,
    bounded: bool,
    taint_safe: bool,
    retry_safe: bool,
    durable: bool,
    replayable: bool,
    idempotency_verified: bool,
    keyed_empty: bool,
    attested_empty: bool,
    warnings_empty: bool,
    evidence: &production::ArtifactEvidence,
)
    requires
        taint_safe || retry_safe || durable || replayable,
    ensures
        !prepared_proof_shape(
            gate_count,
            bounded,
            taint_safe,
            retry_safe,
            durable,
            replayable,
            idempotency_verified,
            keyed_empty,
            attested_empty,
            warnings_empty,
            evidence,
        ),
{
    reveal(prepared_proof_shape);
    reveal(prepared_proof_flags);
    let valid = prepared_proof_shape(
        gate_count,
        bounded,
        taint_safe,
        retry_safe,
        durable,
        replayable,
        idempotency_verified,
        keyed_empty,
        attested_empty,
        warnings_empty,
        evidence,
    );
    assert(!valid);
}

pub proof fn proof_nonempty_keyed_denies(proof: &production::VerificationProof)
    requires
        proof.idempotency_keyed@.len() != 0,
    ensures
        !prepared_proof_shape(
            proof.gate_count as int,
            proof.bounded_claimed,
            proof.taint_safe_claimed,
            proof.retry_safe_claimed,
            proof.durable,
            proof.replayable_claimed,
            proof.idempotency_verified_claimed,
            proof.idempotency_keyed@.len() == 0,
            proof.idempotency_attested@.len() == 0,
            proof.warnings@.len() == 0,
            &proof.evidence,
        ),
{
    reveal(prepared_proof_shape);
    reveal(prepared_proof_collections);
    let valid = prepared_proof_shape(
        proof.gate_count as int,
        proof.bounded_claimed,
        proof.taint_safe_claimed,
        proof.retry_safe_claimed,
        proof.durable,
        proof.replayable_claimed,
        proof.idempotency_verified_claimed,
        proof.idempotency_keyed@.len() == 0,
        proof.idempotency_attested@.len() == 0,
        proof.warnings@.len() == 0,
        &proof.evidence,
    );
    assert(!valid);
}

pub proof fn proof_nonempty_attested_denies(proof: &production::VerificationProof)
    requires
        proof.idempotency_attested@.len() != 0,
    ensures
        !prepared_proof_shape(
            proof.gate_count as int,
            proof.bounded_claimed,
            proof.taint_safe_claimed,
            proof.retry_safe_claimed,
            proof.durable,
            proof.replayable_claimed,
            proof.idempotency_verified_claimed,
            proof.idempotency_keyed@.len() == 0,
            proof.idempotency_attested@.len() == 0,
            proof.warnings@.len() == 0,
            &proof.evidence,
        ),
{
    reveal(prepared_proof_shape);
    reveal(prepared_proof_collections);
    let valid = prepared_proof_shape(
        proof.gate_count as int,
        proof.bounded_claimed,
        proof.taint_safe_claimed,
        proof.retry_safe_claimed,
        proof.durable,
        proof.replayable_claimed,
        proof.idempotency_verified_claimed,
        proof.idempotency_keyed@.len() == 0,
        proof.idempotency_attested@.len() == 0,
        proof.warnings@.len() == 0,
        &proof.evidence,
    );
    assert(!valid);
}

pub proof fn proof_nonempty_warnings_denies(proof: &production::VerificationProof)
    requires
        proof.warnings@.len() != 0,
    ensures
        !prepared_proof_shape(
            proof.gate_count as int,
            proof.bounded_claimed,
            proof.taint_safe_claimed,
            proof.retry_safe_claimed,
            proof.durable,
            proof.replayable_claimed,
            proof.idempotency_verified_claimed,
            proof.idempotency_keyed@.len() == 0,
            proof.idempotency_attested@.len() == 0,
            proof.warnings@.len() == 0,
            &proof.evidence,
        ),
{
    reveal(prepared_proof_shape);
    reveal(prepared_proof_collections);
    let valid = prepared_proof_shape(
        proof.gate_count as int,
        proof.bounded_claimed,
        proof.taint_safe_claimed,
        proof.retry_safe_claimed,
        proof.durable,
        proof.replayable_claimed,
        proof.idempotency_verified_claimed,
        proof.idempotency_keyed@.len() == 0,
        proof.idempotency_attested@.len() == 0,
        proof.warnings@.len() == 0,
        &proof.evidence,
    );
    assert(!valid);
}

pub proof fn proof_unverified_evidence_denies(proof: &production::VerificationProof)
    requires
        !evidence_is_verified_v3(&proof.evidence),
    ensures
        !prepared_proof_shape(
            proof.gate_count as int,
            proof.bounded_claimed,
            proof.taint_safe_claimed,
            proof.retry_safe_claimed,
            proof.durable,
            proof.replayable_claimed,
            proof.idempotency_verified_claimed,
            proof.idempotency_keyed@.len() == 0,
            proof.idempotency_attested@.len() == 0,
            proof.warnings@.len() == 0,
            &proof.evidence,
        ),
{
    reveal(prepared_proof_shape);
    reveal(evidence_is_verified_v3);
    let valid = prepared_proof_shape(
        proof.gate_count as int,
        proof.bounded_claimed,
        proof.taint_safe_claimed,
        proof.retry_safe_claimed,
        proof.durable,
        proof.replayable_claimed,
        proof.idempotency_verified_claimed,
        proof.idempotency_keyed@.len() == 0,
        proof.idempotency_attested@.len() == 0,
        proof.warnings@.len() == 0,
        &proof.evidence,
    );
    assert(!valid);
}

pub proof fn proof_success_preserves_digest_binding(
    gate_count: int,
    bounded: bool,
    taint_safe: bool,
    retry_safe: bool,
    durable: bool,
    replayable: bool,
    idempotency_verified: bool,
    keyed_empty: bool,
    attested_empty: bool,
    warnings_empty: bool,
    evidence: &production::ArtifactEvidence,
    accepted_digest: int,
    compiled_digest: int,
    header_digest: int,
    admission_digest: int,
)
    requires
        strict_admission_valid(
            gate_count,
            bounded,
            taint_safe,
            retry_safe,
            durable,
            replayable,
            idempotency_verified,
            keyed_empty,
            attested_empty,
            warnings_empty,
            evidence,
            accepted_digest,
            compiled_digest,
            header_digest,
            admission_digest,
        ),
    ensures
        accepted_digest == compiled_digest,
        accepted_digest == header_digest,
        accepted_digest == admission_digest,
{
    reveal(strict_admission_valid);
    reveal(digest_binding_valid);
    assert(accepted_digest == compiled_digest);
    assert(accepted_digest == header_digest);
    assert(accepted_digest == admission_digest);
}

pub proof fn proof_digest_mismatch_denies(
    accepted_digest: int,
    compiled_digest: int,
    header_digest: int,
    admission_digest: int,
)
    requires
        accepted_digest != compiled_digest || compiled_digest != header_digest || header_digest
            != admission_digest,
    ensures
        !digest_binding_valid(accepted_digest, compiled_digest, header_digest, admission_digest),
{
    reveal(digest_binding_valid);
    let valid = digest_binding_valid(
        accepted_digest,
        compiled_digest,
        header_digest,
        admission_digest,
    );
    assert(!valid);
}

// `crates/vb_storage/src/admission/verification/ledger.rs:20-55`), in the
fn prepared_verification_evidence() -> (result: production::ArtifactVerificationEvidence)
    ensures
        result.schema_version as int == prepared_evidence_version(),
{
    let policy_digest = production::WorkflowDigest(4);
    let verifier_digest = production::WorkflowDigest(5);
    production::ArtifactVerificationEvidence {
        schema_version: PREPARED_EVIDENCE_VERSION,
        payload_digest: production::WorkflowDigest(1),
        workflow_digest: production::WorkflowDigest(2),
        action_contract_digest: production::WorkflowDigest(3),
        policy_digest,
        admission_policy: production::RuntimePolicy::Relaxed,
        verifier_digest,
        ledger: [
            production::VerificationLedgerEntry {
                obligation: production::ObligationKind::Determinism,
                closure: production::ObligationClosure::RuntimeValidated { verifier_digest },
                policy_digest,
            },
            production::VerificationLedgerEntry {
                obligation: production::ObligationKind::EffectSafety,
                closure: production::ObligationClosure::RuntimeValidated { verifier_digest },
                policy_digest,
            },
            production::VerificationLedgerEntry {
                obligation: production::ObligationKind::CapabilityNonMinting,
                closure: production::ObligationClosure::RuntimeValidated { verifier_digest },
                policy_digest,
            },
            production::VerificationLedgerEntry {
                obligation: production::ObligationKind::Boundedness,
                closure: production::ObligationClosure::RuntimeValidated { verifier_digest },
                policy_digest,
            },
            production::VerificationLedgerEntry {
                obligation: production::ObligationKind::ReplayEffectSeparation,
                closure: production::ObligationClosure::ExternalAssumption {
                    assumption_id: production::AssumptionId::RuntimeReplayEffectSeparation,
                    evidence_digest: verifier_digest,
                },
                policy_digest,
            },
            production::VerificationLedgerEntry {
                obligation: production::ObligationKind::ArtifactValidity,
                closure: production::ObligationClosure::RuntimeValidated { verifier_digest },
                policy_digest,
            },
            production::VerificationLedgerEntry {
                obligation: production::ObligationKind::IdempotencyClassification,
                closure: production::ObligationClosure::RuntimeValidated { verifier_digest },
                policy_digest,
            },
            production::VerificationLedgerEntry {
                obligation: production::ObligationKind::RecoveryClassification,
                closure: production::ObligationClosure::ExternalAssumption {
                    assumption_id: production::AssumptionId::RuntimeRecoverySemantics,
                    evidence_digest: verifier_digest,
                },
                policy_digest,
            },
            production::VerificationLedgerEntry {
                obligation: production::ObligationKind::TaintHandling,
                closure: production::ObligationClosure::ExternalAssumption {
                    assumption_id: production::AssumptionId::RuntimeTaintEnforcement,
                    evidence_digest: verifier_digest,
                },
                policy_digest,
            },
            production::VerificationLedgerEntry {
                obligation: production::ObligationKind::PolicyBinding,
                closure: production::ObligationClosure::RuntimeValidated { verifier_digest },
                policy_digest,
            },
        ],
    }
}

fn prepared_evidence() -> (result: production::ArtifactEvidence)
    ensures
        evidence_is_verified_v3(&result),
{
    production::ArtifactEvidence::Verified(Box::new(prepared_verification_evidence()))
}

pub fn exec_witness_prepared_proof_shape_valid() -> (result: bool)
    ensures
        result == true,
{
    let proof = production::VerificationProof {
        digest: production::WorkflowDigest(0),
        gate_count: 0,
        durable: false,
        bounded_claimed: true,
        taint_safe_claimed: false,
        retry_safe_claimed: false,
        idempotency_verified_claimed: true,
        replayable_claimed: false,
        idempotency_keyed: vec![],
        idempotency_attested: vec![],
        warnings: vec![],
        evidence: prepared_evidence(),
    };
    let r = production::proof_matches_prepared_shape(&proof);
    assert(r == true);
    r
}

pub fn exec_witness_legacy_gate_count_denied() -> (result: bool)
    ensures
        result == false,
{
    let proof = production::VerificationProof {
        digest: production::WorkflowDigest(0),
        gate_count: 15,
        durable: false,
        bounded_claimed: true,
        taint_safe_claimed: false,
        retry_safe_claimed: false,
        idempotency_verified_claimed: true,
        replayable_claimed: false,
        idempotency_keyed: vec![],
        idempotency_attested: vec![],
        warnings: vec![],
        evidence: prepared_evidence(),
    };
    let r = production::proof_matches_prepared_shape(&proof);
    assert(r == false);
    r
}

pub fn exec_witness_missing_required_flag_denied() -> (result: bool)
    ensures
        result == false,
{
    let proof = production::VerificationProof {
        digest: production::WorkflowDigest(0),
        gate_count: 0,
        durable: false,
        bounded_claimed: false,
        taint_safe_claimed: false,
        retry_safe_claimed: false,
        idempotency_verified_claimed: true,
        replayable_claimed: false,
        idempotency_keyed: vec![],
        idempotency_attested: vec![],
        warnings: vec![],
        evidence: prepared_evidence(),
    };
    let r = production::proof_matches_prepared_shape(&proof);
    assert(r == false);
    r
}

pub fn exec_witness_forbidden_flag_denied() -> (result: bool)
    ensures
        result == false,
{
    let proof = production::VerificationProof {
        digest: production::WorkflowDigest(0),
        gate_count: 0,
        durable: false,
        bounded_claimed: true,
        taint_safe_claimed: true,
        retry_safe_claimed: false,
        idempotency_verified_claimed: true,
        replayable_claimed: false,
        idempotency_keyed: vec![],
        idempotency_attested: vec![],
        warnings: vec![],
        evidence: prepared_evidence(),
    };
    let r = production::proof_matches_prepared_shape(&proof);
    assert(r == false);
    r
}

pub fn exec_witness_nonempty_keyed_denied() -> (result: bool)
    ensures
        result == false,
{
    let proof = production::VerificationProof {
        digest: production::WorkflowDigest(0),
        gate_count: 0,
        durable: false,
        bounded_claimed: true,
        taint_safe_claimed: false,
        retry_safe_claimed: false,
        idempotency_verified_claimed: true,
        replayable_claimed: false,
        idempotency_keyed: vec![production::ActionId(1)],
        idempotency_attested: vec![],
        warnings: vec![],
        evidence: prepared_evidence(),
    };
    let r = production::proof_matches_prepared_shape(&proof);
    assert(r == false);
    r
}

pub fn exec_witness_nonempty_attested_denied() -> (result: bool)
    ensures
        result == false,
{
    let proof = production::VerificationProof {
        digest: production::WorkflowDigest(0),
        gate_count: 0,
        durable: false,
        bounded_claimed: true,
        taint_safe_claimed: false,
        retry_safe_claimed: false,
        idempotency_verified_claimed: true,
        replayable_claimed: false,
        idempotency_keyed: vec![],
        idempotency_attested: vec![production::ActionId(2)],
        warnings: vec![],
        evidence: prepared_evidence(),
    };
    let r = production::proof_matches_prepared_shape(&proof);
    assert(r == false);
    r
}

pub fn exec_witness_nonempty_warnings_denied() -> (result: bool)
    ensures
        result == false,
{
    let proof = production::VerificationProof {
        digest: production::WorkflowDigest(0),
        gate_count: 0,
        durable: false,
        bounded_claimed: true,
        taint_safe_claimed: false,
        retry_safe_claimed: false,
        idempotency_verified_claimed: true,
        replayable_claimed: false,
        idempotency_keyed: vec![],
        idempotency_attested: vec![],
        warnings:
            vec![production::VerificationWarning {
            code: 1,
            message: String::new(),
            gate: 1,
        }],
        evidence: prepared_evidence(),
    };
    let r = production::proof_matches_prepared_shape(&proof);
    assert(r == false);
    r
}

pub fn exec_witness_unverified_evidence_denied() -> (result: bool)
    ensures
        result == false,
{
    let proof = production::VerificationProof {
        digest: production::WorkflowDigest(0),
        gate_count: 0,
        durable: false,
        bounded_claimed: true,
        taint_safe_claimed: false,
        retry_safe_claimed: false,
        idempotency_verified_claimed: true,
        replayable_claimed: false,
        idempotency_keyed: vec![],
        idempotency_attested: vec![],
        warnings: vec![],
        evidence: production::ArtifactEvidence::Unverified,
    };
    let r = production::proof_matches_prepared_shape(&proof);
    assert(r == false);
    r
}

pub fn exec_witness_wrong_schema_version_denied() -> (result: bool)
    ensures
        result == false,
{
    let mut evidence = prepared_verification_evidence();
    evidence.schema_version = 2;
    let proof = production::VerificationProof {
        digest: production::WorkflowDigest(0),
        gate_count: 0,
        durable: false,
        bounded_claimed: true,
        taint_safe_claimed: false,
        retry_safe_claimed: false,
        idempotency_verified_claimed: true,
        replayable_claimed: false,
        idempotency_keyed: vec![],
        idempotency_attested: vec![],
        warnings: vec![],
        evidence: production::ArtifactEvidence::Verified(Box::new(evidence)),
    };
    let r = production::proof_matches_prepared_shape(&proof);
    assert(r == false);
    r
}

pub fn exec_witness_packed_evidence_denied() -> (result: bool)
    ensures
        result == false,
{
    let proof = production::VerificationProof {
        digest: production::WorkflowDigest(0),
        gate_count: 0,
        durable: false,
        bounded_claimed: true,
        taint_safe_claimed: false,
        retry_safe_claimed: false,
        idempotency_verified_claimed: true,
        replayable_claimed: false,
        idempotency_keyed: vec![],
        idempotency_attested: vec![],
        warnings: vec![],
        evidence: production::ArtifactEvidence::Packed(
            Box::new(
                production::PackedArtifactEvidence {
                    base: prepared_verification_evidence(),
                    packs: vec![],
                },
            ),
        ),
    };
    let r = production::proof_matches_prepared_shape(&proof);
    assert(r == false);
    r
}

pub fn exec_witness_digest_eq_true() -> (result: bool)
    ensures
        result == true,
{
    let a = production::WorkflowDigest(42);
    let b = production::WorkflowDigest(42);
    let r = production::digest_eq(&a, &b);
    assert(r == true);
    r
}

pub fn exec_witness_digest_eq_false() -> (result: bool)
    ensures
        result == false,
{
    let a = production::WorkflowDigest(1);
    let b = production::WorkflowDigest(2);
    let r = production::digest_eq(&a, &b);
    assert(r == false);
    r
}

pub fn exec_witness_artifact_digest_bound_true() -> (result: bool)
    ensures
        result == true,
{
    let proof = production::VerificationProof {
        digest: production::WorkflowDigest(7),
        gate_count: 0,
        durable: false,
        bounded_claimed: true,
        taint_safe_claimed: false,
        retry_safe_claimed: false,
        idempotency_verified_claimed: true,
        replayable_claimed: false,
        idempotency_keyed: vec![],
        idempotency_attested: vec![],
        warnings: vec![],
        evidence: prepared_evidence(),
    };
    let artifact = production::AcceptedArtifact {
        digest: production::WorkflowDigest(7),
        source_digest: production::WorkflowDigest(8),
        policy_digest: production::WorkflowDigest(9),
        verification: proof,
    };
    let r = production::artifact_digest_bound(&artifact);
    assert(r == true);
    r
}

pub fn exec_witness_artifact_digest_bound_false() -> (result: bool)
    ensures
        result == false,
{
    let proof = production::VerificationProof {
        digest: production::WorkflowDigest(7),
        gate_count: 0,
        durable: false,
        bounded_claimed: true,
        taint_safe_claimed: false,
        retry_safe_claimed: false,
        idempotency_verified_claimed: true,
        replayable_claimed: false,
        idempotency_keyed: vec![],
        idempotency_attested: vec![],
        warnings: vec![],
        evidence: prepared_evidence(),
    };
    let artifact = production::AcceptedArtifact {
        digest: production::WorkflowDigest(8),
        source_digest: production::WorkflowDigest(8),
        policy_digest: production::WorkflowDigest(9),
        verification: proof,
    };
    let r = production::artifact_digest_bound(&artifact);
    assert(r == false);
    r
}

pub proof fn proof_compose_prepared_proof_shape(proof: &production::VerificationProof)
    requires
        proof.gate_count as int == prepared_gate_count(),
        proof.bounded_claimed,
        proof.idempotency_verified_claimed,
        !proof.taint_safe_claimed,
        !proof.retry_safe_claimed,
        !proof.durable,
        !proof.replayable_claimed,
        proof.idempotency_keyed@.len() == 0,
        proof.idempotency_attested@.len() == 0,
        proof.warnings@.len() == 0,
        evidence_is_verified_v3(&proof.evidence),
    ensures

        proof.gate_count as int == prepared_gate_count(),
        proof.bounded_claimed,
        proof.idempotency_verified_claimed,
        !proof.taint_safe_claimed,
        !proof.retry_safe_claimed,
        !proof.durable,
        !proof.replayable_claimed,
        proof.idempotency_keyed@.len() == 0,
        proof.idempotency_attested@.len() == 0,
        proof.warnings@.len() == 0,
        evidence_is_verified_v3(&proof.evidence),
{
    assert(proof.gate_count as int == prepared_gate_count());
}

fn main() {
}

}
