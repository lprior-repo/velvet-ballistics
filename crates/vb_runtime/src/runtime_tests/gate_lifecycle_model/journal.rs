use super::*;

#[derive(Debug, Default)]
pub(super) struct GateLifecycleJournal {
    callback_calls: Mutex<Vec<&'static str>>,
    ordered_writes: Mutex<Vec<&'static str>>,
    bound_decisions: Mutex<Vec<BoundGateOutcomeRecord>>,
    legacy_decisions: Mutex<Vec<GateOutcomeRecord>>,
    opened: Mutex<Vec<&'static str>>,
    runtime_events: Mutex<Vec<RuntimeJournalEvent>>,
    pub(super) fallback_seq: Mutex<Option<(vb_storage::EventSeq, bool)>>,
    pub(super) fail_next_failing_pair: std::sync::atomic::AtomicBool,
}

impl GateLifecycleJournal {
    pub(super) fn shared() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn push<T>(mutex: &Mutex<Vec<T>>, value: T) -> crate::RuntimeResult<()> {
        mutex
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?
            .push(value);
        Ok(())
    }

    pub(super) fn ordered_writes(&self) -> crate::RuntimeResult<Vec<&'static str>> {
        self.ordered_writes
            .lock()
            .map(|items| items.clone())
            .map_err(|_| RuntimeError::JournalPoisoned)
    }

    pub(super) fn callback_calls(&self) -> crate::RuntimeResult<Vec<&'static str>> {
        self.callback_calls
            .lock()
            .map(|items| items.clone())
            .map_err(|_| RuntimeError::JournalPoisoned)
    }

    pub(super) fn bound_decisions(&self) -> crate::RuntimeResult<Vec<BoundGateOutcomeRecord>> {
        self.bound_decisions
            .lock()
            .map(|items| items.clone())
            .map_err(|_| RuntimeError::JournalPoisoned)
    }

    pub(super) fn legacy_decisions(&self) -> crate::RuntimeResult<Vec<GateOutcomeRecord>> {
        self.legacy_decisions
            .lock()
            .map(|items| items.clone())
            .map_err(|_| RuntimeError::JournalPoisoned)
    }

    pub(super) fn opened(&self) -> crate::RuntimeResult<Vec<&'static str>> {
        self.opened
            .lock()
            .map(|items| items.clone())
            .map_err(|_| RuntimeError::JournalPoisoned)
    }

    pub(super) fn write_projection(&self) -> crate::RuntimeResult<String> {
        self.ordered_writes().map(|items| items.concat())
    }

    pub(super) fn callback_projection(&self) -> crate::RuntimeResult<String> {
        self.callback_calls().map(|items| items.concat())
    }

    pub(super) fn assert_run_events(&self, run: RunId, now: u64) -> Result<(), String> {
        let writes = self
            .ordered_writes()
            .map_err(|error| format!("journal: {error:?}"))?;
        let events = self
            .runtime_events
            .lock()
            .map_err(|error| format!("journal events: {error:?}"))?;
        let mut expected = writes
            .iter()
            .filter(|marker| **marker == "F" || **marker == "R");
        let mut observed = events.iter().filter_map(|event| match event {
            RuntimeJournalEvent::RunFailed {
                run: event_run,
                attempt,
            } => Some(("F", *event_run, *attempt, None)),
            RuntimeJournalEvent::Resumed {
                run: event_run,
                timestamp,
            } => Some(("R", *event_run, 0, Some(*timestamp))),
            _ => None,
        });
        loop {
            match (expected.next(), observed.next()) {
                (None, None) => break,
                (Some(marker), Some((observed_marker, event_run, attempt, timestamp))) => {
                    let marker = *marker;
                    if marker != observed_marker
                        || event_run != run
                        || marker == "F" && attempt != 1
                        || marker == "R" && timestamp != Some(now / 1_000)
                    {
                        return Err(format!(
                            "ordered write {marker} mismatched runtime event {observed_marker}:{event_run:?}:{attempt}:{timestamp:?}"
                        ));
                    }
                }
                _ => {
                    return Err(
                        "ordered failure/resume writes lack matching runtime events".to_owned()
                    );
                }
            }
        }
        Ok(())
    }

    fn append_failure(&self, failure: &[RuntimeJournalEvent]) -> crate::RuntimeResult<()> {
        if !is_failure_with_checkpoint(failure) {
            return Err(RuntimeError::InvalidGateDecisionRecord);
        }
        for event in failure {
            self.append(event.clone())?;
        }
        Ok(())
    }
}

/// A failed gate run is one batch that ends with its retry checkpoint.
fn is_failure_with_checkpoint(events: &[RuntimeJournalEvent]) -> bool {
    matches!(
        events,
        [
            RuntimeJournalEvent::RunFailed { run: failed, attempt },
            RuntimeJournalEvent::RetryCheckpoint { run, attempt: next, .. },
        ] if failed == run && attempt.checked_add(1) == Some(*next)
    )
}

impl RuntimeJournal for GateLifecycleJournal {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        Some(vb_storage::DurabilityProfile::Volatile)
    }

    fn append(&self, event: RuntimeJournalEvent) -> crate::RuntimeResult<()> {
        match event {
            RuntimeJournalEvent::RunFailed { .. } => Self::push(&self.ordered_writes, "F")?,
            RuntimeJournalEvent::Resumed { .. } => Self::push(&self.ordered_writes, "R")?,
            _ => {}
        }
        Self::push(&self.runtime_events, event)
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        start_seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        if let Some((seq, refuse)) = self
            .fallback_seq
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?
            .as_mut()
        {
            if !is_failure_with_checkpoint(events) || *seq != start_seq {
                return Err(RuntimeError::InvalidGateDecisionRecord);
            }
            Self::push(&self.callback_calls, "F")?;
            if std::mem::take(refuse) {
                return Err(RuntimeError::JournalFull { capacity: 0 });
            }
        }
        for event in events {
            self.append(event.clone())?;
        }
        Ok(())
    }

    fn append_gate_decision_strict(
        &self,
        record: GateOutcomeRecord,
        _seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        Self::push(&self.callback_calls, "D")?;
        Self::push(&self.ordered_writes, "D")?;
        Self::push(&self.legacy_decisions, record)
    }

    fn append_gate_decision_failing_run_strict(
        &self,
        record: GateOutcomeRecord,
        _seq: vb_storage::EventSeq,
        failure: &[RuntimeJournalEvent],
    ) -> crate::RuntimeResult<()> {
        Self::push(&self.callback_calls, "P")?;
        if self
            .fail_next_failing_pair
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(RuntimeError::JournalFull { capacity: 0 });
        }
        Self::push(&self.ordered_writes, "D")?;
        Self::push(&self.legacy_decisions, record)?;
        self.append_failure(failure)
    }

    fn append_gate_opened_strict(
        &self,
        _gate: ManualGate,
        _opened_at_ms: u64,
        _requester: ApproverId,
        _seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        Self::push(&self.callback_calls, "O")?;
        Self::push(&self.opened, "O")?;
        Self::push(&self.ordered_writes, "O")
    }

    fn append_gate_decision_bound_strict(
        &self,
        record: BoundGateOutcomeRecord,
        _seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        Self::push(&self.callback_calls, "D")?;
        Self::push(&self.ordered_writes, "D")?;
        Self::push(&self.bound_decisions, record)
    }

    fn append_gate_decision_bound_failing_run_strict(
        &self,
        record: BoundGateOutcomeRecord,
        _seq: vb_storage::EventSeq,
        failure: &[RuntimeJournalEvent],
    ) -> crate::RuntimeResult<()> {
        Self::push(&self.callback_calls, "P")?;
        if self
            .fail_next_failing_pair
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(RuntimeError::JournalFull { capacity: 0 });
        }
        Self::push(&self.ordered_writes, "D")?;
        Self::push(&self.bound_decisions, record)?;
        self.append_failure(failure)
    }

    fn append_gate_opened_bound_strict(
        &self,
        _gate: BoundManualGate,
        _opened_at_ms: u64,
        _requester: ApproverId,
        _seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        Self::push(&self.callback_calls, "B")?;
        Self::push(&self.opened, "B")?;
        Self::push(&self.ordered_writes, "B")
    }

    fn probe(&self) -> crate::RuntimeResult<()> {
        Ok(())
    }
}
