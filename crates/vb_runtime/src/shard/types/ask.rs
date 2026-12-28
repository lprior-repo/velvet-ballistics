#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AskTicket {
    pub(crate) run: RunId,
    pub(crate) ask_step: StepIdx,
    pub(crate) resume_step: StepIdx,
    pub(crate) answer_slot: SlotIdx,
    pub(crate) boundary_seq: EventSeq,
}

impl AskTicket {
    #[must_use]
    pub const fn run(self) -> RunId {
        self.run
    }

    #[must_use]
    pub const fn ask_step(self) -> StepIdx {
        self.ask_step
    }

    #[must_use]
    pub const fn resume_step(self) -> StepIdx {
        self.resume_step
    }

    #[must_use]
    pub const fn answer_slot(self) -> SlotIdx {
        self.answer_slot
    }

    /// Sequence of the Ask schedule record for this occurrence.
    #[must_use]
    pub const fn boundary_seq(self) -> EventSeq {
        self.boundary_seq
    }

    pub(crate) const fn issued(
        run: RunId,
        ask_step: StepIdx,
        resume_step: StepIdx,
        answer_slot: SlotIdx,
        boundary_seq: EventSeq,
    ) -> Self {
        Self {
            run,
            ask_step,
            resume_step,
            answer_slot,
            boundary_seq,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PendingAskAuthority {
    pub(crate) step: StepIdx,
    pub(crate) boundary_seq: EventSeq,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct OpenGate {
    pub(crate) gate: ManualGate,
    pub(crate) opened_at_ms: u64,
    pub(crate) requester: ApproverId,
    pub(crate) delegated_to: Option<ApproverId>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct BoundOpenGate {
    pub(crate) gate: vb_core::manual_gate::BoundManualGate,
    pub(crate) opened_at_ms: u64,
    pub(crate) opening_seq: u64,
    pub(crate) requester: ApproverId,
    pub(crate) delegated_to: Option<ApproverId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AskAnswer {
    pub ticket: AskTicket,
    pub answer_slot: SlotIdx,
    pub value: SlotValue,
    pub taint: Taint,
    pub encoded_len: u32,
}

impl AskAnswer {
    #[must_use]
    pub fn new(ticket: AskTicket, answer_slot: SlotIdx, value: SlotValue, taint: Taint) -> Self {
        Self {
            ticket,
            answer_slot,
            value,
            taint,
            encoded_len: 0,
        }
    }

    #[must_use]
    pub fn with_encoded_len(
        ticket: AskTicket,
        answer_slot: SlotIdx,
        value: SlotValue,
        taint: Taint,
        encoded_len: u32,
    ) -> Self {
        Self {
            ticket,
            answer_slot,
            value,
            taint,
            encoded_len,
        }
    }
}
