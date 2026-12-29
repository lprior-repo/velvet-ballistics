use super::*;

const HISTORICAL_VERIFIERS: [[u8; 32]; 4] = [
    [
        0x63, 0x99, 0xd3, 0x46, 0x35, 0xe7, 0xcf, 0x7c, 0xe6, 0x1d, 0xaa, 0x44, 0x10, 0xce, 0x8b,
        0x0c, 0x7a, 0x68, 0xb7, 0xc8, 0x9e, 0x87, 0x01, 0x9b, 0xdf, 0x88, 0x6e, 0x8f, 0xa2, 0x9e,
        0x18, 0x48,
    ],
    [
        0x91, 0x54, 0x4c, 0x6c, 0xa0, 0xb1, 0x3b, 0xd8, 0x5f, 0x62, 0xe6, 0x2c, 0xc0, 0x3a, 0xdb,
        0xe5, 0xc6, 0xeb, 0x10, 0x34, 0x49, 0xcd, 0xec, 0xb2, 0x32, 0xe7, 0xe0, 0x8c, 0x60, 0xcd,
        0x52, 0x3e,
    ],
    // Allowed a lane of a parallel group to write a slot that its parent assigns.
    [
        0xce, 0x80, 0x9c, 0x2c, 0x9b, 0x4f, 0xbb, 0x97, 0xea, 0x06, 0x4e, 0x31, 0x47, 0x50, 0x1c,
        0x2b, 0x96, 0x4f, 0x73, 0x8e, 0x6f, 0x9d, 0xf5, 0x6d, 0x1a, 0x29, 0xc8, 0xa1, 0x47, 0xf5,
        0x63, 0x05,
    ],
    // Before VB-147, a terminal Nop could pass admission. Recheck retained IR.
    [
        0x4e, 0xda, 0x7d, 0xfe, 0xf2, 0x47, 0x10, 0x34, 0xf2, 0x10, 0xdb, 0xeb, 0x4d, 0x93, 0xdc,
        0x8a, 0x84, 0x29, 0x59, 0x14, 0x77, 0x53, 0x3b, 0xa0, 0xec, 0xb9, 0x82, 0xeb, 0x62, 0x4f,
        0x5e, 0xa3,
    ],
];

pub(super) fn expected_proof(
    actual: &AcceptedArtifact,
    expected: &AcceptedArtifact,
) -> Result<VerificationProof, JournalError> {
    let held = base(&actual.verification.evidence)?;
    let current = base(&expected.verification.evidence)?;
    if held.schema_version != EVIDENCE_VERSION || current.schema_version != EVIDENCE_VERSION {
        return Err(JournalError::ArtifactMalformed);
    }
    let historical = held.verifier_digest != current.verifier_digest;
    if historical && !known_verifier(held.verifier_digest) {
        return Err(JournalError::ArtifactMalformed);
    }
    let mut proof = expected.verification.clone();
    if historical {
        let rebuilt = base_mut(&mut proof.evidence)?;
        rebuilt.verifier_digest = held.verifier_digest;
        rebuilt.ledger = obligation_ledger(
            rebuilt.policy_digest,
            held.verifier_digest,
            effect_closure(&expected.action_contracts, held.verifier_digest)?,
        )?;
    }
    proof.digest = actual.verification.digest;
    Ok(proof)
}

fn known_verifier(verifier: WorkflowDigest) -> bool {
    HISTORICAL_VERIFIERS
        .iter()
        .any(|bytes| verifier == WorkflowDigest::from_bytes(*bytes))
}

fn base(evidence: &ArtifactEvidence) -> Result<&ArtifactVerificationEvidence, JournalError> {
    match evidence {
        ArtifactEvidence::Verified(evidence) => Ok(evidence),
        ArtifactEvidence::Packed(evidence) => Ok(&evidence.base),
        ArtifactEvidence::Unverified => Err(JournalError::ArtifactMalformed),
    }
}

fn base_mut(
    evidence: &mut ArtifactEvidence,
) -> Result<&mut ArtifactVerificationEvidence, JournalError> {
    match evidence {
        ArtifactEvidence::Verified(evidence) => Ok(evidence),
        ArtifactEvidence::Packed(evidence) => Ok(&mut evidence.base),
        ArtifactEvidence::Unverified => Err(JournalError::ArtifactMalformed),
    }
}
