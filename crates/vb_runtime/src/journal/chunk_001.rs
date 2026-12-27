use std::num::{NonZeroU16, NonZeroUsize};
use std::sync::{Arc, Mutex};
use vb_core::Taint;
use vb_core::ids::{ActionId, RunId, SlotIdx, StepIdx, TenantId, WorkflowDigest};
use vb_storage::{
    DurabilityProfile, EventSeq, FjallJournal, JournalEvent, JournalWriterFlushReport,
    JournalWriterQueue,
};

use crate::{RuntimeError, RuntimeResult};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub enum RuntimeJournalEvent {
    RunSubmitted {
        run: RunId,
        workflow: WorkflowDigest,
    },
    RunAdmission {
        admission: crate::admission::RunAdmission,
    },
    CompatibilityDecision {
        run: RunId,
        decision: vb_storage::compat::CompatDecision,
    },
    TenantAdmission {
        run: RunId,
        tenant: TenantId,
        cost_units: u64,
    },
    RunBudgetOrigin {
        run: RunId,
        started_millis: u64,
    },
    RetryCheckpoint {
        run: RunId,
        attempt: u16,
        step: StepIdx,
        payload_digest: [u8; 32],
        payload: Vec<u8>,
    },
    RunFinished {
        run: RunId,
        result: SlotIdx,
        attempt: u16,
    },
    RunFailed {
        run: RunId,
        attempt: u16,
    },
    RunCancelled {
        run: RunId,
        reason: Option<String>,
        attempt: u16,
    },
    RunKilled {
        run: RunId,
        attempt: u16,
    },
    ActionScheduled {
        run: RunId,
        step: StepIdx,
        action: ActionId,
    },
    ActionCompleted {
        run: RunId,
        step: StepIdx,
        action: ActionId,
    },
    ActionScheduledTicket {
        ticket: vb_core::action::ActionTicket,
        input: SlotIdx,
        output: SlotIdx,
        action_abi_digest: WorkflowDigest,
    },
    ActionCompletedEnvelope {
        ticket: vb_core::action::ActionTicket,
        output: SlotIdx,
        value: Vec<u8>,
        encoded_len: u32,
        taint: Taint,
        value_digest: [u8; 32],
        action_abi_digest: WorkflowDigest,
    },
    ActionFailed {
        run: RunId,
        step: StepIdx,
        action: ActionId,
        attempt: u16,
    },
    ActionAbandoned {
        ticket: vb_core::action::ActionTicket,
    },
    WaitScheduled {
        run: RunId,
        step: StepIdx,
    },
    WaitResolved {
        run: RunId,
        step: StepIdx,
    },
    AskScheduled {
        run: RunId,
        step: StepIdx,
    },
    AskAnswered {
        run: RunId,
        step: StepIdx,
        slot: SlotIdx,
    },
    AskTimedOut {
        run: RunId,
        step: StepIdx,
    },
    SlotWritten {
        run: RunId,
        slot: SlotIdx,
        value: Vec<u8>,
        taint: Taint,
        extra: Option<Vec<u8>>,
    },
    StepStarted {
        run: RunId,
        step: StepIdx,
        attempt: u16,
    },
    StepSucceeded {
        run: RunId,
        step: StepIdx,
        output: SlotIdx,
        attempt: u16,
    },
    StepFailed {
        run: RunId,
        step: StepIdx,
        attempt: u16,
    },
    Resumed {
        run: RunId,
        timestamp: u64,
    },
    RetryTimerScheduled {
        run: RunId,
        step: StepIdx,
        timer: vb_storage::retry_timer::RetryTimerV1,
    },
    SuspensionDeadline {
        run: RunId,
        step: StepIdx,
        deadline_unix_ms: u64,
    },
}
