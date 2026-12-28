#[derive(Debug, Default)]
pub struct AlwaysPresentArtifactStore;

#[derive(Debug, Default)]
pub struct MissingAcceptedArtifactStore;

impl AlwaysPresentArtifactStore {
    #[must_use]
    pub fn shared_artifact() -> SharedArtifactStore {
        Arc::new(Self)
    }

    #[must_use]
    pub fn shared() -> SharedAcceptedArtifactStore {
        Arc::new(Self)
    }
}

impl ArtifactStore for AlwaysPresentArtifactStore {
    fn compiled_ir_exists(&self, _digest: WorkflowDigest) -> bool {
        true
    }
}

pub trait AcceptedArtifactStore: Send + Sync {
    fn executor_catalog(&self) -> Option<&vb_storage::executor::ExecutorCatalog> {
        None
    }

    fn load_accepted_artifact(
        &self,
        artifact_digest: WorkflowDigest,
    ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError>;

    /// The artifact that a run under `policy` is admitted with. `digest` may name the
    /// workflow, and a workflow has one artifact for each policy it was accepted under.
    fn load_artifact_for_admission(
        &self,
        digest: WorkflowDigest,
        _policy: RuntimePolicy,
    ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
        self.load_accepted_artifact(digest)
    }

    /// Names the artifact that a run of the workflow `digest` with these contracts is admitted
    /// with. An admission asks once and then loads the artifact by this name, so that all of
    /// its steps judge the same one.
    fn artifact_for_admission(
        &self,
        digest: WorkflowDigest,
        _policy: RuntimePolicy,
        _contracts: &[vb_core::ActionContract],
    ) -> Result<WorkflowDigest, ArtifactEnvelopeError> {
        Ok(digest)
    }
}

impl AcceptedArtifactStore for AlwaysPresentArtifactStore {
    fn load_accepted_artifact(
        &self,
        artifact_digest: WorkflowDigest,
    ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
        Ok(always_present_accepted_artifact(artifact_digest))
    }
}

fn always_present_accepted_artifact(
    artifact_digest: WorkflowDigest,
) -> vb_storage::admission::AcceptedArtifact {
    vb_storage::admission::AcceptedArtifact {
        digest: artifact_digest,
        source_digest: artifact_digest,
        policy_digest: artifact_digest,
        ir: Vec::new(),
        verification: always_present_verification_proof(artifact_digest),
        accepted_at_seq: vb_storage::types::EventSeq::new(0),
        required_capabilities: Box::new([]),
        action_contracts: Box::new([]),
        artifact_version: vb_storage::compat::CURRENT_IR_VERSION,
    }
}

fn always_present_verification_proof(
    artifact_digest: WorkflowDigest,
) -> vb_storage::admission::VerificationProof {
    vb_storage::admission::VerificationProof {
        digest: artifact_digest,
        gate_count: REQUIRED_GATE_COUNT,
        durable: true,
        bounded_claimed: true,
        taint_safe_claimed: true,
        retry_safe_claimed: true,
        idempotency_verified_claimed: true,
        replayable_claimed: true,
        idempotency_keyed: Box::new([]),
        idempotency_attested: Box::new([]),
        warnings: Vec::new(),
        evidence: vb_core::artifact::ArtifactEvidence::Unverified,
    }
}

impl MissingAcceptedArtifactStore {
    #[must_use]
    pub fn shared() -> SharedAcceptedArtifactStore {
        Arc::new(Self)
    }
}

impl AcceptedArtifactStore for MissingAcceptedArtifactStore {
    fn load_accepted_artifact(
        &self,
        artifact_digest: WorkflowDigest,
    ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
        Err(ArtifactEnvelopeError::ArtifactNotFound {
            digest: artifact_digest,
        })
    }
}

pub struct StorageArtifactStore {
    journal: Arc<vb_storage::FjallJournal>,
    catalog: Option<Arc<vb_storage::executor::ExecutorCatalog>>,
}

impl StorageArtifactStore {
    pub fn with_catalog(
        journal: Arc<vb_storage::FjallJournal>,
        catalog: Option<Arc<vb_storage::executor::ExecutorCatalog>>,
    ) -> Self {
        Self { journal, catalog }
    }

    #[must_use]
    pub fn new(journal: Arc<vb_storage::FjallJournal>) -> Self {
        Self {
            journal,
            catalog: None,
        }
    }

    #[must_use]
    pub fn shared_artifact(journal: Arc<vb_storage::FjallJournal>) -> SharedArtifactStore {
        Arc::new(Self::new(journal))
    }

    #[must_use]
    pub fn shared(journal: Arc<vb_storage::FjallJournal>) -> SharedAcceptedArtifactStore {
        Arc::new(Self::new(journal))
    }
}
impl StorageArtifactStore {
    fn load_compiled_ir_payload(
        &self,
        artifact_digest: WorkflowDigest,
        policy: Option<RuntimePolicy>,
    ) -> Result<Vec<u8>, ArtifactEnvelopeError> {
        let refused = |error| unreadable_artifact(artifact_digest, error);
        let direct = self.journal.compiled_ir(artifact_digest).map_err(refused)?;
        let record = match direct {
            Some(record) => Some(record),
            None => match policy {
                Some(policy) => self
                    .journal
                    .compiled_ir_accepted_under(artifact_digest, policy),
                None => self.journal.compiled_ir_for_source_digest(artifact_digest),
            }
            .map_err(refused)?,
        };
        record
            .map(|record| record.ir)
            .ok_or(ArtifactEnvelopeError::ArtifactNotFound {
                digest: artifact_digest,
            })
    }
}

fn unreadable_artifact(
    digest: WorkflowDigest,
    error: vb_storage::JournalError,
) -> ArtifactEnvelopeError {
    match error.fault() {
        vb_storage::JournalFault::Record => ArtifactEnvelopeError::ArtifactNotFound { digest },
        vb_storage::JournalFault::Store => ArtifactEnvelopeError::StoreUnreadable {
            digest,
            source: StoreReadFailure(Arc::new(error)),
        },
    }
}

impl ArtifactStore for StorageArtifactStore {
    fn compiled_ir_exists(&self, digest: WorkflowDigest) -> bool {
        matches!(self.journal.compiled_ir(digest), Ok(Some(_)))
            || matches!(
                self.journal.compiled_ir_for_source_digest(digest),
                Ok(Some(_))
            )
    }
}

impl AcceptedArtifactStore for StorageArtifactStore {
    fn executor_catalog(&self) -> Option<&vb_storage::executor::ExecutorCatalog> {
        self.catalog.as_deref()
    }

    fn load_accepted_artifact(
        &self,
        artifact_digest: WorkflowDigest,
    ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
        self.load_checked(artifact_digest, None)
    }

    fn load_artifact_for_admission(
        &self,
        digest: WorkflowDigest,
        policy: RuntimePolicy,
    ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
        self.load_checked(digest, Some(policy))
    }

    fn artifact_for_admission(
        &self,
        digest: WorkflowDigest,
        policy: RuntimePolicy,
        contracts: &[vb_core::ActionContract],
    ) -> Result<WorkflowDigest, ArtifactEnvelopeError> {
        let refused = |error| unreadable_artifact(digest, error);
        if self.journal.compiled_ir(digest).map_err(refused)?.is_some() {
            return Ok(digest);
        }
        self.journal
            .compiled_ir_accepted_for(digest, policy, contracts)
            .map_err(refused)?
            .map(|record| record.digest)
            .ok_or(ArtifactEnvelopeError::ArtifactNotFound { digest })
    }
}

impl StorageArtifactStore {
    fn load_checked(
        &self,
        artifact_digest: WorkflowDigest,
        policy: Option<RuntimePolicy>,
    ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
        let payload = self.load_compiled_ir_payload(artifact_digest, policy)?;
        let (artifact, trailing): (vb_storage::admission::AcceptedArtifact, &[u8]) =
            postcard::take_from_bytes(&payload)
                .map_err(|_decode_err| ArtifactEnvelopeError::PostcardDecodeFailed)?;
        if !trailing.is_empty() {
            return Err(ArtifactEnvelopeError::PostcardDecodeFailed);
        }

        if artifact.digest != artifact_digest && artifact.source_digest != artifact_digest {
            return Err(ArtifactEnvelopeError::ArtifactDigestMismatch {
                requested: artifact_digest,
                found: artifact.digest,
            });
        }
        validate_accepted_artifact_envelope(self, &artifact)?;

        Ok(artifact)
    }
}
