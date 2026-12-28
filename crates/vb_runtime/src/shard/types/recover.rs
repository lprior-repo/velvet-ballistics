#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoverRunCommand {
    pub run: RunId,
    pub frame: RunFrame,
    pub artifact_digest: WorkflowDigest,
    pub workflow_digest: WorkflowDigest,
    pub next_seq: EventSeq,
    pub collect_states: CollectStates,
    pub retry_checkpoint: Option<crate::run_checkpoint::RunCheckpointV1>,
    pub boundary: crate::recovery::RecoveredRunBoundary,
    pub(crate) open_gates: Vec<OpenGate>,
    pub(crate) bound_open_gates: Vec<crate::shard::types::BoundOpenGate>,
    pub(crate) admission: RecoveredAdmissionKind,
    pub(crate) restored_store: Option<vb_core::value_store::ValueStoreCheckpointV1>,
    /// The attempt this frame belongs to. A retry checkpoint names its own.
    pub(crate) run_attempt: NonZeroU16,
    pub(crate) run_started_millis: Option<u64>,
    pub(crate) recovered_action_attempts: Option<Box<[u16]>>,
    pub(crate) recovered_journal_bytes_written: Option<u64>,
    pub(crate) recovered_issued: crate::shard::Issued,
    pub(crate) recovered_tenant: Option<vb_core::ids::TenantId>,
    /// The policy this run is held to. Nothing means the policy of the shard.
    pub(crate) policy: Option<vb_core::RuntimePolicy>,
    pub(crate) recovered_fencing_token: Option<u64>,
}

impl RecoverRunCommand {
    #[must_use]
    pub fn new(
        run: RunId,
        frame: RunFrame,
        artifact_digest: WorkflowDigest,
        workflow_digest: WorkflowDigest,
        next_seq: EventSeq,
        collect_states: CollectStates,
        boundary: crate::recovery::RecoveredRunBoundary,
    ) -> Self {
        Self::from_seed(RecoverCommandSeed {
            run,
            frame,
            artifact_digest,
            workflow_digest,
            next_seq,
            collect_states,
            boundary,
        })
    }

    fn from_seed(seed: RecoverCommandSeed) -> Self {
        Self {
            run: seed.run,
            frame: seed.frame,
            artifact_digest: seed.artifact_digest,
            workflow_digest: seed.workflow_digest,
            next_seq: seed.next_seq,
            collect_states: seed.collect_states,
            retry_checkpoint: None,
            boundary: seed.boundary,
            open_gates: Vec::new(),
            bound_open_gates: Vec::new(),
            admission: Self::unverified_admission(seed.run, seed.artifact_digest),
            restored_store: None,
            run_attempt: NonZeroU16::MIN,
            run_started_millis: None,
            recovered_action_attempts: None,
            recovered_journal_bytes_written: None,
            recovered_issued: crate::shard::Issued::default(),
            recovered_tenant: None,
            policy: None,
            recovered_fencing_token: None,
        }
    }

    fn unverified_admission(run: RunId, artifact_digest: WorkflowDigest) -> RecoveredAdmissionKind {
        RecoveredAdmissionKind::Unverified {
            run_id: run,
            artifact_digest,
        }
    }

    #[must_use]
    pub(crate) fn with_open_gates(mut self, open_gates: Vec<OpenGate>) -> Self {
        self.open_gates = open_gates;
        self
    }

    #[must_use]
    pub(crate) fn with_bound_open_gates(
        mut self,
        bound_open_gates: Vec<crate::shard::types::BoundOpenGate>,
    ) -> Self {
        self.bound_open_gates = bound_open_gates;
        self
    }

    #[must_use]
    #[cold]
    pub(crate) fn with_validated_admission(
        mut self,
        admission: crate::admission::RunAdmission,
    ) -> Self {
        self.admission = RecoveredAdmissionKind::Historical(Box::new(admission));
        self
    }

    #[must_use]
    pub(crate) fn with_restored_store(
        mut self,
        store: Option<vb_core::value_store::ValueStoreCheckpointV1>,
    ) -> Self {
        self.restored_store = store;
        self
    }

    #[must_use]
    pub(crate) fn with_recovered_fencing_token(mut self, token: Option<u64>) -> Self {
        self.recovered_fencing_token = token;
        self
    }

    #[must_use]
    pub(crate) fn with_recovered_accounting(
        mut self,
        run_started_millis: Option<u64>,
        action_attempts: Option<Box<[u16]>>,
        journal_bytes_written: Option<u64>,
    ) -> Self {
        self.run_started_millis = run_started_millis;
        self.recovered_action_attempts = action_attempts;
        self.recovered_journal_bytes_written = journal_bytes_written;
        self
    }

    #[must_use]
    pub(crate) fn with_recovered_issued(mut self, issued: crate::shard::Issued) -> Self {
        self.recovered_issued = issued;
        self
    }

    #[must_use]
    pub(crate) fn with_run_attempt(mut self, attempt: NonZeroU16) -> Self {
        self.run_attempt = attempt;
        self
    }

    #[must_use]
    pub(crate) fn with_recovered_tenant(mut self, tenant: Option<vb_core::ids::TenantId>) -> Self {
        self.recovered_tenant = tenant;
        self
    }

    #[must_use]
    pub(crate) fn admitted_policy(&self) -> Option<vb_core::RuntimePolicy> {
        match &self.admission {
            RecoveredAdmissionKind::Historical(admission) => Some(admission.policy()),
            RecoveredAdmissionKind::Unverified { .. } => None,
        }
    }

    #[must_use]
    pub(crate) fn admitted_queue_depth(&self) -> Option<u32> {
        match &self.admission {
            RecoveredAdmissionKind::Historical(admission) => {
                admission.budget().map(|budget| budget.max_queue_depth)
            }
            RecoveredAdmissionKind::Unverified { .. } => None,
        }
    }

    #[must_use]
    pub fn with_retry_checkpoint(
        mut self,
        checkpoint: crate::run_checkpoint::RunCheckpointV1,
    ) -> Self {
        self.retry_checkpoint = Some(checkpoint);
        self
    }

    #[cold]
    fn restore_retry_frame(frame_data: RunFrameCheckpointV1) -> RuntimeResult<RunFrame> {
        RunFrame::from_checkpoint_v1(frame_data).map_err(|error| crate::RuntimeError::Recovery {
            error: format!("retry checkpoint frame restore failed: {error:?}"),
        })
    }

    #[cold]
    fn restore_retry_collect_states(
        data: CollectStatesCheckpointV1,
    ) -> RuntimeResult<CollectStates> {
        CollectStates::from_checkpoint_v1(data).map_err(|error| crate::RuntimeError::Recovery {
            error: format!("retry checkpoint collect restore failed: {error:?}"),
        })
    }

    #[cold]
    fn retry_admission(
        checkpoint: &crate::run_checkpoint::RunCheckpointV1,
    ) -> RecoveredAdmissionKind {
        checkpoint.admission.clone().map_or(
            Self::unverified_admission(checkpoint.run_id, checkpoint.artifact_digest),
            |admission| RecoveredAdmissionKind::Historical(Box::new(admission)),
        )
    }

    pub fn for_retry(
        checkpoint: crate::run_checkpoint::RunCheckpointV1,
        next_seq: EventSeq,
    ) -> RuntimeResult<Self> {
        let frame = Self::restore_retry_frame(checkpoint.frame.clone())?;
        let collect_states = Self::restore_retry_collect_states(checkpoint.collect_states.clone())?;
        let admission = Self::retry_admission(&checkpoint);
        let run_attempt = checkpoint.run_attempt;
        Ok(Self {
            run: checkpoint.run_id,
            frame,
            artifact_digest: checkpoint.artifact_digest,
            workflow_digest: checkpoint.workflow_digest,
            next_seq,
            collect_states,
            retry_checkpoint: Some(checkpoint),
            boundary: crate::recovery::RecoveredRunBoundary::none(),
            open_gates: Vec::new(),
            bound_open_gates: Vec::new(),
            admission,
            restored_store: None,
            run_attempt,
            run_started_millis: None,
            recovered_action_attempts: None,
            recovered_journal_bytes_written: None,
            recovered_issued: crate::shard::Issued::default(),
            recovered_tenant: None,
            policy: None,
            recovered_fencing_token: None,
        })
    }
}

struct RecoverCommandSeed {
    run: RunId,
    frame: RunFrame,
    artifact_digest: WorkflowDigest,
    workflow_digest: WorkflowDigest,
    next_seq: EventSeq,
    collect_states: CollectStates,
    boundary: crate::recovery::RecoveredRunBoundary,
}
