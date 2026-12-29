#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use vb_core::ids::{SlotIdx, StepIdx};
use vb_core::value::Taint;
use vb_core::{RunId, WorkflowDigest};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmitRunPayload {
    pub run_id: RunId,
    pub workflow: WorkflowDigest,
    pub input: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum IpcPayload {
    SubmitRun(SubmitRunPayload),
    SubmitRunInline(SubmitRunPayload),
    CancelRun {
        run_id: RunId,
    },
    InspectRun {
        run_id: RunId,
    },
    ListEvents {
        run_id: RunId,
        from_sequence: u64,
    },
    AnswerAsk {
        run_id: RunId,
        ticket: u64,
        answer: Vec<u8>,
        taint: Option<Taint>,
    },
    CompleteAction {
        run_id: RunId,
        ticket: u64,
        output: Vec<u8>,
    },
    FailAction {
        run_id: RunId,
        ticket: u64,
        error: Vec<u8>,
    },
    DrainTrace {
        run_id: RunId,
        max_records: u32,
    },
    Health,
    Shutdown,
    SubmitBoundGateDecision {
        run_id: RunId,
        input: vb_core::manual_gate::GateDecisionInput,
    },
    CompleteActionTicket {
        ticket: vb_core::ActionTicket,
        output: Vec<u8>,
    },
    FailActionTicket {
        ticket: vb_core::ActionTicket,
        error: Vec<u8>,
    },
    AnswerAskBound {
        run_id: RunId,
        ticket: u64,
        boundary_seq: u64,
        answer: Vec<u8>,
        taint: Option<Taint>,
    },
    InspectPendingAsk {
        run_id: RunId,
    },
    ListSetAside {
        from_run: RunId,
        limit: u32,
    },
    /// Query an accepted delivery by its original frame correlation. Choose a
    /// distinct correlation per run across cancels, answers, actions and gates.
    /// Reusing one key exposes the latest recorded state, not separate receipts.
    CommandOutcome {
        run_id: RunId,
        ticket: u64,
    },
    ListEventsWithStats {
        run_id: RunId,
        from_sequence: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetAsideEntry {
    pub run_id: RunId,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommandOutcome {
    Applied,
    Dropped { reason: String },
    Queued,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcTraceEvent {
    pub sequence: u64,
    pub kind: IpcTraceEventKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum IpcTraceEventKind {
    StepStarted {
        run: RunId,
        step: StepIdx,
    },
    StepEnded {
        run: RunId,
        step: StepIdx,
    },
    SlotWritten {
        run: RunId,
        slot: SlotIdx,
        value: Vec<u8>,
    },
    ActionScheduled {
        run: RunId,
        step: StepIdx,
    },
    ActionCompleted {
        run: RunId,
        step: StepIdx,
    },
    ActionFailed {
        run: RunId,
        step: StepIdx,
        code: vb_core::action::ActionFailureCode,
    },
    AskAnswered {
        run: RunId,
        step: StepIdx,
        slot: SlotIdx,
    },
    RunSubmitted {
        run: RunId,
    },
    RunFinished {
        run: RunId,
    },
    RunFailed {
        run: RunId,
    },
    RunCancelled {
        run: RunId,
    },
    #[doc(hidden)]
    Unknown,
}

#[cfg(test)]
#[path = "payloads/tests.rs"]
mod tests;
