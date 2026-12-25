#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ShardCommand {
    ActivateOwnedSubmission {
        run: RunId,
        expected_source_digest: WorkflowDigest,
    },
    Submit {
        run: RunId,
        workflow: CompiledWorkflow,
        caps: CapabilitySet,
    },
    SubmitWithLifetimeCap {
        run: RunId,
        workflow: CompiledWorkflow,
        caps: CapabilitySet,
        max_run_time_seconds: std::num::NonZeroU64,
    },
    SubmitPrePersisted {
        run: RunId,
        workflow: CompiledWorkflow,
        caps: CapabilitySet,
    },
    SubmitTenantScoped {
        run: RunId,
        workflow: CompiledWorkflow,
        caps: CapabilitySet,
        tenant: vb_core::ids::TenantId,
    },
    SubmitTenantWithInputsAndContracts {
        run: RunId,
        workflow: CompiledWorkflow,
        inputs: Box<[(SlotIdx, SlotValue)]>,
        caps: CapabilitySet,
        action_contracts: Box<[ActionContract]>,
        tenant: vb_core::ids::TenantId,
    },
    SubmitWithInputs {
        run: RunId,
        workflow: CompiledWorkflow,
        inputs: Box<[(SlotIdx, SlotValue)]>,
        caps: CapabilitySet,
    },
    SubmitWithContracts {
        run: RunId,
        workflow: CompiledWorkflow,
        caps: CapabilitySet,
        action_contracts: Box<[ActionContract]>,
    },
    SubmitWithInputsAndContracts {
        run: RunId,
        workflow: CompiledWorkflow,
        inputs: Box<[(SlotIdx, SlotValue)]>,
        caps: CapabilitySet,
        action_contracts: Box<[ActionContract]>,
    },
    Resume {
        run: RunId,
    },
    OpenGate {
        gate: ManualGate,
        opened_at_ms: u64,
        requester: ApproverId,
    },
    SubmitGateDecision {
        run: RunId,
        input: GateDecisionInput,
    },
    OpenBoundGate {
        gate: BoundManualGate,
        opened_at_ms: u64,
        requester: ApproverId,
    },
    SubmitBoundGateDecision {
        run: RunId,
        input: GateDecisionInput,
        operator_trust: OperatorTrust,
    },
    EscalateBoundGate {
        run: RunId,
        gate: GateId,
        now_ms: u64,
    },
    EscalateGate {
        run: RunId,
        gate: GateId,
        now_ms: u64,
    },
    ActionCompleted {
        ticket: vb_core::action::ActionTicket,
        output: vb_core::action::ActionOutputReady,
    },
    RegisteredActionCompleted {
        ticket: vb_core::action::ActionTicket,
        receipt: vb_storage::executor::RegisterReceipt,
        output: vb_core::action::ActionOutputReady,
    },
    ActionCompletedLegacy {
        run: RunId,
        step: StepIdx,
    },
    ActionFailed {
        ticket: vb_core::action::ActionTicket,
        failure: vb_core::action::ActionFailure,
    },
    RuntimeActionFailed {
        ticket: vb_core::action::ActionTicket,
        failure: vb_core::action::ActionFailure,
    },
    IpcActionCompleted {
        ticket: vb_core::action::ActionTicket,
        output: vb_core::action::ActionOutputReady,
    },
    IpcActionFailed {
        ticket: vb_core::action::ActionTicket,
        failure: vb_core::action::ActionFailure,
    },
    AskAnswered {
        answer: AskAnswer,
    },
    IpcAskAnswered {
        answer: AskAnswer,
    },
    TimerFired {
        run: RunId,
        generation: u64,
        deadline: Instant,
        kind: PendingTimerKind,
    },
    Cancel {
        run: RunId,
        reason: Option<String>,
    },
    IpcCancel {
        run: RunId,
    },
    Kill {
        run: RunId,
        reason: Option<String>,
    },
    Inspect {
        run: RunId,
        correlation: u64,
    },
    Shutdown,
    Recover { command: Box<RecoverRunCommand> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RecoveredAdmissionKind {
    Unverified {
        run_id: RunId,
        artifact_digest: WorkflowDigest,
    },
    Historical(Box<crate::admission::RunAdmission>),
}
