// `REQUIRED_GATE_COUNT` at crates/vb_runtime/src/admission/parts/chunk_001_types_errors_traits.rs:1
// `VerificationProof::new` at crates/vb_storage/src/admission/proof.rs:82-98: supplied counts and
// `verification_proof_core` (crates/vb_storage/src/admission/proof.rs:63-78).
// `prepare_with_profile` crates/vb_storage/src/admission/verification.rs:33-45: sets exactly
// `submit_artifact_with_contracts` crates/vb_storage/src/admission.rs:51-59: prepares then calls private
//     crates/vb_storage/src/admission.rs:61-78: owns the Strict tag check,
//     crates/vb_storage/src/admission/verification.rs:56-84: recomputes the
// `verify_expected_bindings` (crates/vb_storage/src/admission/verification.rs:147-162); the runtime
//     (crates/vb_runtime/src/admission/registered_verification.rs:15-22).
//     crates/vb_runtime/src/admission/registered_verification.rs:24-49
//     (crates/vb_runtime/src/admission/parts/chunk_003_stores.rs:59-76).
//     crates/vb_runtime/src/admission/artifact_envelope_tests.rs:183-278.
use vstd::prelude::*;

verus! {

#[path = "extern_accepted_envelope.rs"]
mod production;

// `verification_proof_core` forces, crates/vb_storage/src/admission/proof.rs:63-78)
pub open spec fn PREPARED_GATE_COUNT() -> int {
    0
}

// (crates/vb_storage/src/admission/proof.rs:63-78) forces gate_count 0,
// (crates/vb_storage/src/admission/verification.rs:33-45) then sets
// (crates/vb_storage/src/admission/verification.rs:56-84), which
pub fn proof_matches_prepared_shape(
    gate_count: u8,
    bounded_claimed: bool,
    taint_safe_claimed: bool,
    retry_safe_claimed: bool,
    durable: bool,
    replayable_claimed: bool,
    idempotency_verified_claimed: bool,
    artifact_digest_matches: bool,
    idempotency_attestation_absent: bool,
) -> Result<(), production::SpecArtifactEnvelopeError> {
    production::proof_matches_prepared_shape(
        gate_count,
        bounded_claimed,
        taint_safe_claimed,
        retry_safe_claimed,
        durable,
        replayable_claimed,
        idempotency_verified_claimed,
        artifact_digest_matches,
        idempotency_attestation_absent,
    )
}

// `crates/vb_storage/src/admission/proof.rs:63-78` plus the flag
// `crates/vb_storage/src/admission/verification.rs:33-45`, enforced by
// `crates/vb_storage/src/admission/verification.rs:56-84`.
pub assume_specification[ production::proof_matches_prepared_shape ](
    gate_count: u8,
    bounded_claimed: bool,
    taint_safe_claimed: bool,
    retry_safe_claimed: bool,
    durable: bool,
    replayable_claimed: bool,
    idempotency_verified_claimed: bool,
    artifact_digest_matches: bool,
    idempotency_attestation_absent: bool,
) -> (r: Result<(), production::SpecArtifactEnvelopeError>)
    ensures
        r.is_ok() == spec_proof_matches_prepared_shape(
            gate_count as int,
            bounded_claimed,
            taint_safe_claimed,
            retry_safe_claimed,
            durable,
            replayable_claimed,
            idempotency_verified_claimed,
            artifact_digest_matches,
            idempotency_attestation_absent,
        ),
;

pub open spec fn spec_proof_matches_prepared_shape(
    gate_count: int,
    bounded_claimed: bool,
    taint_safe_claimed: bool,
    retry_safe_claimed: bool,
    durable: bool,
    replayable_claimed: bool,
    idempotency_verified_claimed: bool,
    artifact_digest_matches: bool,
    idempotency_attestation_absent: bool,
) -> bool {
    &&& gate_count == PREPARED_GATE_COUNT()
    &&& bounded_claimed
    &&& !taint_safe_claimed
    &&& !retry_safe_claimed
    &&& !durable
    &&& !replayable_claimed
    &&& idempotency_verified_claimed
    &&& artifact_digest_matches
    &&& idempotency_attestation_absent
}

pub open spec fn supported_schema(schema_version: int) -> bool {
    schema_version == 1
}

pub open spec fn prepared_gate_count(gate_count: int) -> bool {
    gate_count == PREPARED_GATE_COUNT()
}

pub open spec fn accepted_gate_status(all_required_gate_proofs_accepted: bool) -> bool {
    all_required_gate_proofs_accepted
}

pub open spec fn prepared_durable_flag(durable: bool) -> bool {
    !durable
}

pub open spec fn fresh_evidence(stale: bool) -> bool {
    !stale
}

pub open spec fn accepted_envelope_valid(
    schema_version: int,
    gate_count: int,
    durable: bool,
    stale: bool,
    all_required_gate_proofs_accepted: bool,
) -> bool {
    &&& supported_schema(schema_version)
    &&& prepared_gate_count(gate_count)
    &&& prepared_durable_flag(durable)
    &&& fresh_evidence(stale)
    &&& accepted_gate_status(all_required_gate_proofs_accepted)
}

pub proof fn proof_valid_envelope_requires_schema_v1(
    schema_version: int,
    gate_count: int,
    durable: bool,
    stale: bool,
    all_required_gate_proofs_accepted: bool,
)
    requires
        accepted_envelope_valid(
            schema_version,
            gate_count,
            durable,
            stale,
            all_required_gate_proofs_accepted,
        ),
    ensures
        schema_version == 1,
{
    reveal(accepted_envelope_valid);
    reveal(supported_schema);
    assert(supported_schema(schema_version));
    assert(schema_version == 1);
}

pub proof fn proof_valid_envelope_requires_prepared_gate(
    schema_version: int,
    gate_count: int,
    durable: bool,
    stale: bool,
    all_required_gate_proofs_accepted: bool,
)
    requires
        accepted_envelope_valid(
            schema_version,
            gate_count,
            durable,
            stale,
            all_required_gate_proofs_accepted,
        ),
    ensures
        gate_count == 0,
        gate_count == PREPARED_GATE_COUNT(),
{
    reveal(accepted_envelope_valid);
    reveal(prepared_gate_count);
    assert(prepared_gate_count(gate_count));
    assert(gate_count == 0);
    assert(PREPARED_GATE_COUNT() == 0);
    assert(gate_count == PREPARED_GATE_COUNT());
}

pub proof fn proof_valid_envelope_requires_prepared_durable_fresh_accepted(
    schema_version: int,
    gate_count: int,
    durable: bool,
    stale: bool,
    all_required_gate_proofs_accepted: bool,
)
    requires
        accepted_envelope_valid(
            schema_version,
            gate_count,
            durable,
            stale,
            all_required_gate_proofs_accepted,
        ),
    ensures
        !durable,
        !stale,
        all_required_gate_proofs_accepted,
{
    reveal(accepted_envelope_valid);
    reveal(prepared_durable_flag);
    reveal(fresh_evidence);
    reveal(accepted_gate_status);
    assert(prepared_durable_flag(durable));
    assert(fresh_evidence(stale));
    assert(accepted_gate_status(all_required_gate_proofs_accepted));
    assert(!durable);
    assert(!stale);
    assert(all_required_gate_proofs_accepted);
}

pub proof fn proof_invalid_schema_denies(
    schema_version: int,
    gate_count: int,
    durable: bool,
    stale: bool,
    all_required_gate_proofs_accepted: bool,
)
    requires
        schema_version != 1,
    ensures
        !accepted_envelope_valid(
            schema_version,
            gate_count,
            durable,
            stale,
            all_required_gate_proofs_accepted,
        ),
{
    reveal(accepted_envelope_valid);
    reveal(supported_schema);
    assert(!supported_schema(schema_version));
    let valid = accepted_envelope_valid(
        schema_version,
        gate_count,
        durable,
        stale,
        all_required_gate_proofs_accepted,
    );
    assert(!valid);
}

pub proof fn proof_invalid_gate_denies(
    schema_version: int,
    gate_count: int,
    durable: bool,
    stale: bool,
    all_required_gate_proofs_accepted: bool,
)
    requires
        gate_count != 0,
    ensures
        !accepted_envelope_valid(
            schema_version,
            gate_count,
            durable,
            stale,
            all_required_gate_proofs_accepted,
        ),
{
    reveal(accepted_envelope_valid);
    reveal(prepared_gate_count);
    assert(!prepared_gate_count(gate_count));
    let valid = accepted_envelope_valid(
        schema_version,
        gate_count,
        durable,
        stale,
        all_required_gate_proofs_accepted,
    );
    assert(!valid);
}

pub proof fn proof_durable_or_stale_denies(
    schema_version: int,
    gate_count: int,
    durable: bool,
    stale: bool,
    all_required_gate_proofs_accepted: bool,
)
    requires
        durable || stale,
    ensures
        !accepted_envelope_valid(
            schema_version,
            gate_count,
            durable,
            stale,
            all_required_gate_proofs_accepted,
        ),
{
    reveal(accepted_envelope_valid);
    reveal(prepared_durable_flag);
    reveal(fresh_evidence);
    let valid = accepted_envelope_valid(
        schema_version,
        gate_count,
        durable,
        stale,
        all_required_gate_proofs_accepted,
    );
    if durable {
        assert(!prepared_durable_flag(durable));
        assert(!valid);
    } else {
        assert(stale);
        assert(!fresh_evidence(stale));
        assert(!valid);
    }
}

pub proof fn proof_unaccepted_gate_status_denies(
    schema_version: int,
    gate_count: int,
    durable: bool,
    stale: bool,
    all_required_gate_proofs_accepted: bool,
)
    requires
        !all_required_gate_proofs_accepted,
    ensures
        !accepted_envelope_valid(
            schema_version,
            gate_count,
            durable,
            stale,
            all_required_gate_proofs_accepted,
        ),
{
    reveal(accepted_envelope_valid);
    reveal(accepted_gate_status);
    assert(!accepted_gate_status(all_required_gate_proofs_accepted));
    let valid = accepted_envelope_valid(
        schema_version,
        gate_count,
        durable,
        stale,
        all_required_gate_proofs_accepted,
    );
    assert(!valid);
}

pub proof fn proof_legacy_fifteen_gate_shape_denied(
    bounded_claimed: bool,
    taint_safe_claimed: bool,
    retry_safe_claimed: bool,
    durable: bool,
    replayable_claimed: bool,
    idempotency_verified_claimed: bool,
    artifact_digest_matches: bool,
    idempotency_attestation_absent: bool,
)
    requires
        bounded_claimed,
        taint_safe_claimed,
        retry_safe_claimed,
        durable,
        replayable_claimed,
        idempotency_verified_claimed,
        artifact_digest_matches,
        !idempotency_attestation_absent,
    ensures
        !spec_proof_matches_prepared_shape(
            15,
            bounded_claimed,
            taint_safe_claimed,
            retry_safe_claimed,
            durable,
            replayable_claimed,
            idempotency_verified_claimed,
            artifact_digest_matches,
            idempotency_attestation_absent,
        ),
{
    reveal(spec_proof_matches_prepared_shape);
    assert(PREPARED_GATE_COUNT() == 0);
    let valid = spec_proof_matches_prepared_shape(
        15,
        bounded_claimed,
        taint_safe_claimed,
        retry_safe_claimed,
        durable,
        replayable_claimed,
        idempotency_verified_claimed,
        artifact_digest_matches,
        idempotency_attestation_absent,
    );
    assert(!valid);
}

pub fn exec_witness_prepared_proof_shape_accepted() -> (result: Result<
    (),
    production::SpecArtifactEnvelopeError,
>)
    ensures
        result.is_ok(),
{
    let r = production::proof_matches_prepared_shape(
        0,
        true,
        false,
        false,
        false,
        false,
        true,
        true,
        true,
    );
    assert(spec_proof_matches_prepared_shape(
        0,
        true,
        false,
        false,
        false,
        false,
        true,
        true,
        true,
    ));
    assert(r.is_ok());
    r
}

pub fn exec_witness_legacy_gate_count_denied() -> (result: Result<
    (),
    production::SpecArtifactEnvelopeError,
>)
    ensures
        result.is_err(),
{
    let r = production::proof_matches_prepared_shape(
        15,
        true,
        true,
        true,
        true,
        true,
        true,
        true,
        false,
    );
    assert(!spec_proof_matches_prepared_shape(15, true, true, true, true, true, true, true, false));
    assert(r.is_err());
    r
}

fn main() {
}

}
