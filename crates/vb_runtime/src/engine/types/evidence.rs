#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EvidenceEvent {
    StepStarted {
        step: StepIdx,
    },
    StepSucceeded {
        step: StepIdx,
        output: Option<SlotIdx>,
    },
    StepFailed {
        step: StepIdx,
    },
    SlotWritten {
        slot: SlotIdx,
        value: SlotValue,
        taint: Taint,
        extra: Option<CollectFrameExtra>,
    },
}

const DEFAULT_EVIDENCE_CAPACITY: usize = 3 * 1024;

/// The failure of an action whose batch the evidence of its handler completes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FailedAction {
    pub(crate) step: StepIdx,
    pub(crate) action: vb_core::ActionId,
    pub(crate) attempt: u16,
    pub(crate) code: vb_core::ActionFailureCode,
}

#[derive(Debug, Clone)]
pub struct EvidenceCollector {
    failed: Option<FailedAction>,
    events: Vec<EvidenceEvent>,
    capacity: usize,
    tick_row_limit: usize,
}

impl EvidenceCollector {
    #[must_use]
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_EVIDENCE_CAPACITY)
    }

    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            failed: None,
            events: Vec::new(),
            capacity,
            tick_row_limit: usize::MAX,
        }
    }

    /// The row of `failed` goes in front of everything the drive collects.
    pub(crate) fn behind_failure(failed: FailedAction) -> Self {
        Self {
            failed: Some(failed),
            ..Self::new()
        }
    }

    pub(crate) fn is_failure_alone(&self) -> bool {
        self.failed.is_some() && self.events.is_empty()
    }

    pub(crate) fn take_failure(&mut self) -> Option<FailedAction> {
        self.failed.take()
    }

    /// Caps the rows one drive tick may add, so the drive loop stops before a
    /// step that might not fit. The shard sets this from the journal's batch room.
    pub fn limit_tick_rows(&mut self, limit: usize) {
        self.tick_row_limit = limit;
    }

    #[must_use]
    pub const fn tick_row_limit(&self) -> usize {
        self.tick_row_limit
    }

    pub fn push_step_started(&mut self, step: StepIdx) -> Result<(), EngineError> {
        if self.events.len() >= self.capacity {
            return Err(EngineError::EvidenceCapacityExceeded {
                step,
                slot: SlotIdx::ZERO,
                capacity: self.capacity,
                len: self.events.len(),
                required: REQUIRED_STEP_STARTED,
            });
        }
        self.events.push(EvidenceEvent::StepStarted { step });
        Ok(())
    }

    pub fn push_step_succeeded(
        &mut self,
        step: StepIdx,
        output: Option<SlotIdx>,
    ) -> Result<(), EngineError> {
        if self.events.len() >= self.capacity {
            return Err(EngineError::EvidenceCapacityExceeded {
                step,
                slot: SlotIdx::ZERO,
                capacity: self.capacity,
                len: self.events.len(),
                required: REQUIRED_STEP_SUCCEEDED,
            });
        }
        self.events
            .push(EvidenceEvent::StepSucceeded { step, output });
        Ok(())
    }

    pub fn push_step_failed(&mut self, step: StepIdx) -> Result<(), EngineError> {
        if self.events.len() >= self.capacity {
            return Err(EngineError::EvidenceCapacityExceeded {
                step,
                slot: SlotIdx::ZERO,
                capacity: self.capacity,
                len: self.events.len(),
                required: "step_failed",
            });
        }
        self.events.push(EvidenceEvent::StepFailed { step });
        Ok(())
    }

    pub fn push_slot_written_with_taint(
        &mut self,
        slot: SlotIdx,
        value: SlotValue,
        taint: Taint,
    ) -> Result<(), EngineError> {
        if self.events.len() >= self.capacity {
            return Err(EngineError::EvidenceCapacityExceeded {
                step: StepIdx::ZERO,
                slot,
                capacity: self.capacity,
                len: self.events.len(),
                required: REQUIRED_SLOT_WRITTEN,
            });
        }
        self.events.push(EvidenceEvent::SlotWritten {
            slot,
            value,
            taint,
            extra: None,
        });
        Ok(())
    }

    pub fn push_slot_written_with_extra(
        &mut self,
        slot: SlotIdx,
        value: SlotValue,
        taint: Taint,
        extra: Option<CollectFrameExtra>,
    ) -> Result<(), EngineError> {
        if self.events.len() >= self.capacity {
            return Err(self.slot_written_capacity_error(slot, extra));
        }
        self.events.push(EvidenceEvent::SlotWritten {
            slot,
            value,
            taint,
            extra,
        });
        Ok(())
    }

    fn slot_written_capacity_error(
        &self,
        slot: SlotIdx,
        extra: Option<CollectFrameExtra>,
    ) -> EngineError {
        match extra {
            Some(CollectFrameExtra::Finalization { run_id, .. })
            | Some(CollectFrameExtra::Pagination(CollectPaginationState { run_id, .. })) => {
                EngineError::CollectEvidenceCapacityExceeded {
                    run_id,
                    slot,
                    capacity: self.capacity,
                    len: self.events.len(),
                    required: REQUIRED_COLLECT_SLOT_EXTRA,
                }
            }
            None => EngineError::EvidenceCapacityExceeded {
                step: StepIdx::ZERO,
                slot,
                capacity: self.capacity,
                len: self.events.len(),
                required: REQUIRED_SLOT_WRITTEN,
            },
        }
    }

    pub fn drain(&mut self) -> Vec<EvidenceEvent> {
        core::mem::take(&mut self.events)
    }

    /// The rows of the drive. The failure in front of them is not one.
    #[must_use]
    pub fn len(&self) -> usize {
        self.events.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty() && self.failed.is_none()
    }

    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }
}

impl Default for EvidenceCollector {
    fn default() -> Self {
        Self::new()
    }
}
