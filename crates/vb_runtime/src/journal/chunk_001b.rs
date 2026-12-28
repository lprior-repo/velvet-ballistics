#[must_use]
pub(crate) fn tenant_admission_event(
    admission: &crate::admission::RunAdmission,
    run: RunId,
) -> Option<RuntimeJournalEvent> {
    let tenant = admission.tenant()?;
    let budget = admission.budget()?;
    Some(RuntimeJournalEvent::TenantAdmission {
        run,
        tenant,
        cost_units: budget.max_cost_units,
    })
}

impl RuntimeJournalEvent {
    #[must_use]
    pub fn run_id(&self) -> RunId {
        use RuntimeJournalEvent::*;
        match self {
            RunSubmitted { run, .. } | RunBudgetOrigin { run, .. } => *run,
            RunFinished { run, .. } | RunFailed { run, .. } => *run,
            RunCancelled { run, .. } | RunKilled { run, .. } => *run,
            CompatibilityDecision { run, .. } | TenantAdmission { run, .. } => *run,
            RetryCheckpoint { run, .. } | RetryTimerScheduled { run, .. } => *run,
            StepStarted { run, .. } | StepSucceeded { run, .. } | StepFailed { run, .. } => *run,
            ActionScheduled { run, .. }
            | ActionCompleted { run, .. }
            | ActionFailed { run, .. } => *run,
            ActionScheduledTicket { ticket, .. }
            | ActionCompletedEnvelope { ticket, .. }
            | ActionAbandoned { ticket } => ticket.run,
            WaitScheduled { run, .. } | WaitResolved { run, .. } => *run,
            SuspensionDeadline { run, .. } => *run,
            AskScheduled { run, .. } | AskAnswered { run, .. } | AskTimedOut { run, .. } => *run,
            SlotWritten { run, .. } => *run,
            Resumed { run, .. } => *run,
            RunAdmission { admission } => admission.run_id(),
        }
    }

    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::RunSubmitted { .. } => "RunSubmitted",
            Self::RunAdmission { .. } => "RunAdmission",
            Self::CompatibilityDecision { .. } => "CompatibilityDecision",
            Self::TenantAdmission { .. } => "TenantAdmission",
            Self::RunBudgetOrigin { .. } => "RunBudgetOrigin",
            Self::RetryCheckpoint { .. } => "RetryCheckpoint",
            Self::RetryTimerScheduled { .. } => "RetryTimerScheduled",
            Self::RunFinished { .. } => "RunFinished",
            Self::RunFailed { .. } => "RunFailed",
            Self::RunCancelled { .. } => "RunCancelled",
            Self::RunKilled { .. } => "RunKilled",
            Self::ActionScheduled { .. } => "ActionScheduled",
            Self::ActionCompleted { .. } => "ActionCompleted",
            Self::ActionScheduledTicket { .. } => "ActionScheduledTicket",
            Self::ActionCompletedEnvelope { .. } => "ActionCompletedEnvelope",
            Self::ActionFailed { .. } => "ActionFailed",
            Self::ActionAbandoned { .. } => "ActionAbandoned",
            _ => self.kind_tail(),
        }
    }

    const fn kind_tail(&self) -> &'static str {
        match self {
            Self::SuspensionDeadline { .. } => "SuspensionDeadline",
            Self::WaitScheduled { .. } => "WaitScheduled",
            Self::WaitResolved { .. } => "WaitResolved",
            Self::AskScheduled { .. } => "AskScheduled",
            Self::AskAnswered { .. } => "AskAnswered",
            Self::AskTimedOut { .. } => "AskTimedOut",
            Self::SlotWritten { .. } => "SlotWritten",
            Self::StepStarted { .. } => "StepStarted",
            Self::StepSucceeded { .. } => "StepSucceeded",
            Self::StepFailed { .. } => "StepFailed",
            Self::Resumed { .. } => "Resumed",
            _ => "",
        }
    }
}

pub trait RuntimeJournal: Send + Sync {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        None
    }

    /// Events one batch append can add right now, or `None` when the journal does not bound batches.
    fn batch_room(&self) -> RuntimeResult<Option<usize>> {
        Ok(None)
    }

    /// Largest number of events one batch append can ever add, or `None` when unbounded.
    fn batch_capacity(&self) -> Option<usize> {
        None
    }

    fn executor_catalog(&self) -> Option<Arc<vb_storage::executor::ExecutorCatalog>> {
        None
    }

    fn append(&self, event: RuntimeJournalEvent) -> RuntimeResult<()>;

    fn storage_journal(&self) -> Option<std::sync::Arc<vb_storage::FjallJournal>> {
        None
    }

    fn append_sequenced(&self, event: RuntimeJournalEvent, _seq: EventSeq) -> RuntimeResult<()> {
        self.append(event)
    }
    fn convert_to_storage_event(
        &self,
        _event: RuntimeJournalEvent,
        _seq: EventSeq,
    ) -> RuntimeResult<vb_storage::JournalEvent> {
        Err(RuntimeError::UnsupportedOperation {
            operation: "storage_event_conversion",
        })
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        start_seq: EventSeq,
    ) -> RuntimeResult<()> {
        let Some((event, rest)) = events.split_first() else {
            return Ok(());
        };
        if !rest.is_empty() {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "runtime_journal_batch_append",
            });
        }
        self.append_sequenced(event.clone(), start_seq)
    }

    /// Appends rows written by a run attempt after the first.
    ///
    /// # Errors
    /// Refuses when a durable journal cannot record the attempt with its rows.
    fn append_attempt_batch(
        &self,
        events: &[RuntimeJournalEvent],
        start_seq: EventSeq,
        attempt: NonZeroU16,
    ) -> RuntimeResult<()> {
        if attempt == NonZeroU16::MIN || self.storage_journal().is_none() {
            return self.append_sequenced_batch(events, start_seq);
        }
        Err(RuntimeError::UnsupportedOperation {
            operation: "runtime_journal_attempt_append",
        })
    }

    fn append_admission_batch(
        &self,
        events: &[RuntimeJournalEvent],
        start_seq: EventSeq,
        _inputs: vb_storage::RunInputsRecord,
    ) -> RuntimeResult<()> {
        if self.durability_profile() != Some(vb_storage::DurabilityProfile::Volatile)
            || self.storage_journal().is_some()
        {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "runtime_journal_admission_batch",
            });
        }
        self.append_sequenced_batch(events, start_seq)
    }

    fn append_policy_decision_strict(
        &self,
        _decision: vb_core::policy::DecisionRecord,
        _seq: EventSeq,
    ) -> RuntimeResult<()> {
        Err(RuntimeError::UnsupportedOperation {
            operation: "append_policy_decision_strict",
        })
    }

    fn append_gate_decision_strict(
        &self,
        _record: vb_core::manual_gate::GateOutcomeRecord,
        _seq: EventSeq,
    ) -> RuntimeResult<()> {
        Err(RuntimeError::UnsupportedOperation {
            operation: "append_gate_decision_strict",
        })
    }

    /// Commit a legacy gate decision and the run failure events that follow it
    /// as one strict batch.
    ///
    /// # Errors
    /// Returns a journal error if the batch cannot be committed atomically.
    fn append_gate_decision_failing_run_strict(
        &self,
        _record: vb_core::manual_gate::GateOutcomeRecord,
        _seq: EventSeq,
        _failure: &[RuntimeJournalEvent],
    ) -> RuntimeResult<()> {
        Err(RuntimeError::UnsupportedOperation {
            operation: "append_gate_decision_failing_run_strict",
        })
    }

    fn append_gate_opened_strict(
        &self,
        _gate: vb_core::manual_gate::ManualGate,
        _opened_at_ms: u64,
        _requester: vb_core::manual_gate::ApproverId,
        _seq: EventSeq,
    ) -> RuntimeResult<()> {
        Err(RuntimeError::UnsupportedOperation {
            operation: "append_gate_opened_strict",
        })
    }

    fn append_gate_decision_bound_strict(
        &self,
        _record: vb_core::manual_gate::BoundGateOutcomeRecord,
        _seq: EventSeq,
    ) -> RuntimeResult<()> {
        Err(RuntimeError::UnsupportedOperation {
            operation: "append_gate_decision_bound_strict",
        })
    }

    fn append_gate_decision_bound_failing_run_strict(
        &self,
        _record: vb_core::manual_gate::BoundGateOutcomeRecord,
        _seq: EventSeq,
        _failure: &[RuntimeJournalEvent],
    ) -> RuntimeResult<()> {
        Err(RuntimeError::UnsupportedOperation {
            operation: "append_gate_decision_bound_failing_run_strict",
        })
    }

    fn append_gate_opened_bound_strict(
        &self,
        _gate: vb_core::manual_gate::BoundManualGate,
        _opened_at_ms: u64,
        _requester: vb_core::manual_gate::ApproverId,
        _seq: EventSeq,
    ) -> RuntimeResult<()> {
        Err(RuntimeError::UnsupportedOperation {
            operation: "append_gate_opened_bound_strict",
        })
    }

    fn probe(&self) -> RuntimeResult<()>;

    fn drain_for_shutdown(&self) -> RuntimeResult<JournalWriterFlushReport> {
        Ok(JournalWriterFlushReport {
            drained: 0,
            written: 0,
        })
    }

    /// Writes every queued event out, so the queue has room for the next command.
    fn write_out_queued(&self) -> RuntimeResult<JournalWriterFlushReport> {
        Ok(JournalWriterFlushReport {
            drained: 0,
            written: 0,
        })
    }

    fn pending_high_water_for_run(&self, _run: RunId) -> RuntimeResult<Option<EventSeq>> {
        Ok(None)
    }

    fn flush_run_prefix(&self, _run: RunId) -> RuntimeResult<()> {
        Ok(())
    }
}

pub type SharedRuntimeJournal = Arc<dyn RuntimeJournal>;
