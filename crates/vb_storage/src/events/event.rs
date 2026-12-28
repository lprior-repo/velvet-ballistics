#![forbid(unsafe_code)]

use crate::EventSeq;
use vb_core::manual_gate::{ApproverId, BoundGateOutcomeRecord, BoundManualGate, ManualGate};
use vb_core::{
    ActionId, ActionTicket, AggregateResourceBudget, CapabilitySet, ConstValue, RunId,
    RuntimePolicy, SlotIdx, StepIdx, Taint, TenantId, UtcTimestamp, WorkflowDigest,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
#[non_exhaustive]
pub enum DurableActionOutcome {
    Ready = 1,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum JournalEvent {
    RetryTimerScheduled {
        run: RunId,
        seq: EventSeq,
        step: StepIdx,
        attempt: u16,
        timer: crate::retry_timer::RetryTimerV1,
    },
    RunAccepted {
        run: RunId,
        seq: EventSeq,
        workflow: WorkflowDigest,
    },
    RunAdmission {
        run: RunId,
        seq: EventSeq,
        artifact_digest: WorkflowDigest,
        input_digest: crate::RunInputBinding,
        policy_pin: crate::RunPolicyPin,
        granted_capabilities: CapabilitySet,
        policy: RuntimePolicy,
    },
    RetryCheckpoint {
        run: RunId,
        seq: EventSeq,
        attempt: u16,
        step: StepIdx,
        payload_digest: [u8; 32],
        payload: Vec<u8>,
    },
    StepStarted {
        run: RunId,
        seq: EventSeq,
        step: StepIdx,
        attempt: u16,
    },
    StepSucceeded {
        run: RunId,
        seq: EventSeq,
        step: StepIdx,
        output: SlotIdx,
    },
    StepFailed {
        run: RunId,
        seq: EventSeq,
        step: StepIdx,
        attempt: u16,
    },
    ActionScheduled {
        run: RunId,
        seq: EventSeq,
        step: StepIdx,
        action: ActionId,
        attempt: u16,
    },
    ActionCompletedEvent {
        run: RunId,
        seq: EventSeq,
        step: StepIdx,
        action: ActionId,
        attempt: u16,
    },
    ActionScheduledTicket {
        run: RunId,
        seq: EventSeq,
        ticket: ActionTicket,
        input: SlotIdx,
        output: SlotIdx,
        action_abi_digest: WorkflowDigest,
    },
    ActionCompletedEnvelope {
        run: RunId,
        seq: EventSeq,
        ticket: ActionTicket,
        output: SlotIdx,
        outcome: DurableActionOutcome,
        value: Vec<u8>,
        encoded_len: u32,
        taint: Taint,
        value_digest: [u8; 32],
        action_abi_digest: WorkflowDigest,
    },
    ActionFailedEvent {
        run: RunId,
        seq: EventSeq,
        step: StepIdx,
        action: ActionId,
        attempt: u16,
    },
    ActionAbandoned {
        run: RunId,
        seq: EventSeq,
        ticket: ActionTicket,
    },
    SlotWrittenEvent {
        run: RunId,
        seq: EventSeq,
        slot: SlotIdx,
        value: Option<Vec<u8>>,
        extra: Option<Vec<u8>>,
        attempt: u16,
    },
    WaitScheduledEvent {
        run: RunId,
        seq: EventSeq,
        step: StepIdx,
        attempt: u16,
    },
    AskScheduledEvent {
        run: RunId,
        seq: EventSeq,
        step: StepIdx,
        attempt: u16,
    },
    AskAnsweredEvent {
        run: RunId,
        seq: EventSeq,
        step: StepIdx,
        attempt: u16,
    },
    WaitResolvedEvent {
        run: RunId,
        seq: EventSeq,
        step: StepIdx,
        attempt: u16,
    },
    RetryScheduledEvent {
        run: RunId,
        seq: EventSeq,
        step: StepIdx,
        attempt: u16,
    },
    RunCancelled {
        run: RunId,
        seq: EventSeq,
        attempt: u16,
        reason: Option<String>,
    },
    RunKilled {
        run: RunId,
        seq: EventSeq,
        attempt: u16,
    },
    RunFinished {
        run: RunId,
        seq: EventSeq,
        result: SlotIdx,
        attempt: u16,
    },
    PolicyDecisionEvent {
        run: RunId,
        seq: EventSeq,
        decision: vb_core::policy::DecisionRecord,
    },
    RunFailedEvent {
        run: RunId,
        seq: EventSeq,
        attempt: u16,
    },
    RunResumed {
        run: RunId,
        seq: EventSeq,
        timestamp: UtcTimestamp,
    },
    RunRetried {
        run: RunId,
        seq: EventSeq,
        timestamp: UtcTimestamp,
    },
    RunAnswered {
        run: RunId,
        seq: EventSeq,
        slot_idx: SlotIdx,
        answer: ConstValue,
        timestamp: UtcTimestamp,
    },
    AskTimedOutEvent {
        run: RunId,
        seq: EventSeq,
        step: StepIdx,
        attempt: u16,
    },
    RunContinuation {
        carrier: crate::OwnedContinuationCarrier,
    },
    GateDecisionEvent {
        run: RunId,
        seq: EventSeq,
        record: Box<vb_core::manual_gate::GateOutcomeRecord>,
    },
    CompatibilityDecisionEvent {
        run: RunId,
        seq: EventSeq,
        decision: crate::compat::CompatDecision,
    },
    RunAdmissionBudget {
        run: RunId,
        seq: EventSeq,
        artifact_digest: WorkflowDigest,
        input_digest: crate::RunInputBinding,
        policy_pin: crate::RunPolicyPin,
        granted_capabilities: CapabilitySet,
        policy: RuntimePolicy,
        budget: AggregateResourceBudget,
    },
    GateOpenedEvent {
        run: RunId,
        seq: EventSeq,
        gate: ManualGate,
        opened_at_ms: u64,
        requester: ApproverId,
    },
    TenantAdmissionEvent {
        run: RunId,
        seq: EventSeq,
        tenant: TenantId,
        cost_units: u64,
    },
    GateOpenedBoundEvent {
        run: RunId,
        seq: EventSeq,
        gate: BoundManualGate,
        opened_at_ms: u64,
        requester: ApproverId,
    },
    GateDecisionBoundEvent {
        run: RunId,
        seq: EventSeq,
        record: Box<BoundGateOutcomeRecord>,
    },
    RunBudgetOriginEvent {
        run: RunId,
        seq: EventSeq,
        started_millis: u64,
    },
    /// The UTC instant at which the timed wait or ask scheduled by the next row is due.
    /// It counts only when that row is the schedule it names.
    SuspensionDeadlineEvent {
        run: RunId,
        seq: EventSeq,
        step: StepIdx,
        attempt: u16,
        schedule_seq: EventSeq,
        deadline_unix_ms: u64,
    },
}
