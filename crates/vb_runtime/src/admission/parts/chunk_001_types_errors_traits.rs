pub const REQUIRED_GATE_COUNT: u8 = 15;

/// A storage error that concerns the store, not one record.
#[derive(Debug, Clone, Error)]
#[error(transparent)]
pub struct StoreReadFailure(Arc<vb_storage::JournalError>);

impl PartialEq for StoreReadFailure {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_string() == other.0.to_string()
    }
}

impl Eq for StoreReadFailure {}

impl From<StoreReadFailure> for crate::RuntimeError {
    fn from(failure: StoreReadFailure) -> Self {
        Self::StorageJournalAppend { source: failure.0 }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum ArtifactEnvelopeError {
    #[error("artifact not found: {digest:?}")]
    ArtifactNotFound { digest: WorkflowDigest },
    /// The store failed. The artifact may well be there.
    #[error("artifact {digest:?} cannot be read: {source}")]
    StoreUnreadable {
        digest: WorkflowDigest,
        source: StoreReadFailure,
    },
    #[error("artifact envelope decode failed")]
    PostcardDecodeFailed,
    #[error("artifact evidence verification failed")]
    ArtifactEvidenceInvalid,
    /// The artifact is as it was accepted, by a release with fewer rules for a plan.
    #[error("plan refused: {rule}")]
    PlanRefused {
        rule: Box<vb_core::workflow::WorkflowError>,
    },
    #[error("invalid gate count: found {found}, required {required}")]
    InvalidGateCount { found: u8, required: u8 },
    #[error("missing required proof flag: bounded")]
    MissingRequiredProofFlagBounded,
    #[error("missing required proof flag: taint_safe")]
    MissingRequiredProofFlagTaintSafe,
    #[error("missing required proof flag: retry_safe")]
    MissingRequiredProofFlagRetrySafe,
    #[error("missing required proof flag: durable")]
    MissingRequiredProofFlagDurable,
    #[error("missing required proof flag: replayable")]
    MissingRequiredProofFlagReplayable,
    #[error("missing required proof flag: idempotency_verified")]
    MissingRequiredProofFlagIdempotencyVerified,
    #[error("missing idempotency attestation for action {action:?}")]
    MissingIdempotencyAttestation { action: ActionId },
    #[error("artifact verification digest mismatch: requested {requested:?}, found {found:?}")]
    ArtifactDigestMismatch {
        requested: WorkflowDigest,
        found: WorkflowDigest,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum AdmissionError {
    #[error("admission rejected: compiled artifact not found for digest {digest:?}")]
    ArtifactNotFound { digest: WorkflowDigest },
    #[error("admission rejected: capability denied for action {action:?}")]
    CapabilityDenied {
        action: ActionId,
        required: Capability,
        granted: CapabilitySet,
    },
    #[error(
        "admission rejected: capability count mismatch: required {required_count}, granted {granted_count}"
    )]
    CapabilityCountMismatch {
        required_count: usize,
        granted_count: usize,
    },
    #[error(
        "admission rejected: resource capacity exceeded for {resource}: {requested} > {available}"
    )]
    ResourceCapacityExceeded {
        resource: &'static str,
        requested: u64,
        available: u64,
    },
    #[error("admission rejected: budget policy exceeded for {resource}: {actual} > {limit}")]
    BudgetPolicyExceeded {
        resource: &'static str,
        actual: u64,
        limit: u64,
    },
    #[error("admission rejected: aggregate budget overflow for {resource}")]
    ResourceBudgetOverflow { resource: &'static str },
    #[error("admission rejected: aggregate budget underflow for {resource}")]
    ResourceBudgetUnderflow { resource: &'static str },
    #[error("admission rejected: invalid aggregate capacity for {resource}")]
    ResourceBudgetInvalidCapacity { resource: &'static str },
    #[error("admission rejected: step ceiling exceeded: {requested} > {limit}")]
    ResourceStepCeilingExceeded { requested: u64, limit: u64 },
    #[error("admission rejected: transition ceiling exceeded: {requested} > {limit}")]
    ResourcePerTickCeilingExceeded { requested: u64, limit: u64 },
    #[error("admission rejected: artifact envelope decode failed")]
    ArtifactEnvelopeDecodeFailed,
    #[error("admission rejected: artifact gate count {found} != {required}")]
    ArtifactInvalidGateCount { found: u8, required: u8 },
    #[error("admission rejected: artifact proof flag {flag} is false")]
    ArtifactInvalidProofFlag { flag: &'static str },
    #[error(
        "admission rejected: artifact digest mismatch: requested {requested:?}, found {found:?}"
    )]
    ArtifactDigestMismatch {
        requested: WorkflowDigest,
        found: WorkflowDigest,
    },
    #[error(
        "admission rejected: artifact IR version incompatible: held {held:?}, required {required:?}, decision code {code}"
    )]
    ArtifactVersionIncompatible {
        held: vb_storage::compat::SchemaVersion,
        required: vb_storage::compat::SchemaVersion,
        code: u16,
    },
    #[error(
        "admission rejected: artifact certificate stale for digest {digest:?}: accepted_at_seq {accepted_at_seq:?} < required_at_least {required_at_least:?}"
    )]
    ArtifactCertificateStale {
        digest: WorkflowDigest,
        accepted_at_seq: EventSeq,
        required_at_least: EventSeq,
    },
}

pub trait ArtifactStore: Send + Sync {
    fn compiled_ir_exists(&self, digest: WorkflowDigest) -> bool;
}

pub type SharedArtifactStore = Arc<dyn ArtifactStore>;

pub type SharedAcceptedArtifactStore = Arc<dyn AcceptedArtifactStore>;
