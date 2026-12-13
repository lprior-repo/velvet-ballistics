use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct VerificationWarning {
    pub code: u32,
    pub message: Box<str>,
    pub gate: u8,
}

impl VerificationWarning {
    pub const MIN_GATE: u8 = 1;
    pub const MAX_GATE: u8 = 15;

    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.gate >= Self::MIN_GATE && self.gate <= Self::MAX_GATE
    }
}

impl fmt::Display for VerificationWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "gate {}: [{}] {}", self.gate, self.code, self.message)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub enum ProofFlag {
    Bounded,
    TaintSafe,
    RetrySafe,
    Replayable,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct VerificationProof {
    pub digest: vb_core::WorkflowDigest,
    pub gate_count: u8,
    pub durable: bool,
    pub bounded_claimed: bool,
    pub taint_safe_claimed: bool,
    pub retry_safe_claimed: bool,
    pub idempotency_verified_claimed: bool,
    pub replayable_claimed: bool,
    pub idempotency_keyed: Box<[vb_core::ActionId]>,
    pub idempotency_attested: Box<[vb_core::ActionId]>,
    pub warnings: Vec<VerificationWarning>,
    pub evidence: vb_core::artifact::ArtifactEvidence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VerificationProofCore {
    pub(crate) digest: vb_core::WorkflowDigest,
    pub(crate) gate_count: u8,
    pub(crate) durable: bool,
    pub(crate) bounded_claimed: bool,
    pub(crate) taint_safe_claimed: bool,
    pub(crate) retry_safe_claimed: bool,
    pub(crate) idempotency_verified_claimed: bool,
    pub(crate) replayable_claimed: bool,
}

pub(crate) const fn verification_proof_core(
    digest: vb_core::WorkflowDigest,
    _gate_count: u8,
    _durable: bool,
) -> VerificationProofCore {
    VerificationProofCore {
        digest,
        gate_count: 0,
        durable: false,
        bounded_claimed: false,
        taint_safe_claimed: false,
        retry_safe_claimed: false,
        idempotency_verified_claimed: false,
        replayable_claimed: false,
    }
}

impl VerificationProof {
    #[must_use]
    pub fn new(digest: vb_core::WorkflowDigest, gate_count: u8, durable: bool) -> Self {
        let core = verification_proof_core(digest, gate_count, durable);
        Self {
            digest: core.digest,
            gate_count: core.gate_count,
            durable: core.durable,
            bounded_claimed: core.bounded_claimed,
            taint_safe_claimed: core.taint_safe_claimed,
            retry_safe_claimed: core.retry_safe_claimed,
            idempotency_verified_claimed: core.idempotency_verified_claimed,
            replayable_claimed: core.replayable_claimed,
            idempotency_keyed: Box::new([]),
            idempotency_attested: Box::new([]),
            warnings: Vec::new(),
            evidence: vb_core::artifact::ArtifactEvidence::Unverified,
        }
    }
}
