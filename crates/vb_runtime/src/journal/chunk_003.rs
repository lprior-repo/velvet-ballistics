impl RuntimeJournal for QueuedStorageRuntimeJournal {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        Some(self.profile)
    }

    fn batch_room(&self) -> RuntimeResult<Option<usize>> {
        self.queue
            .free_event_room()
            .map(Some)
            .map_err(RuntimeError::from)
    }

    fn batch_capacity(&self) -> Option<usize> {
        Some(self.queue.event_capacity())
    }

    fn append(&self, _event: RuntimeJournalEvent) -> RuntimeResult<()> {
        Err(RuntimeError::UnsupportedOperation {
            operation: "unsequenced_storage_journal_append",
        })
    }

    fn append_sequenced(&self, event: RuntimeJournalEvent, seq: EventSeq) -> RuntimeResult<()> {
        if self.profile == DurabilityProfile::Strict {
            return Err(RuntimeError::UnsupportedAsyncStrictAck);
        }
        let storage_event = StorageRuntimeJournal::storage_event(event, seq)?;
        let result = self.queue.enqueue_journaled(storage_event);
        result.map_err(RuntimeError::from)?;
        Ok(())
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        start_seq: EventSeq,
    ) -> RuntimeResult<()> {
        if self.profile == DurabilityProfile::Strict {
            return Err(RuntimeError::UnsupportedAsyncStrictAck);
        }
        let mut storage_events = Vec::new();
        storage_events
            .try_reserve(events.len())
            .map_err(|_| RuntimeError::from(vb_storage::JournalError::QueueFull))?;
        for (offset, event) in events.iter().enumerate() {
            let seq = StorageRuntimeJournal::sequence_at_offset(start_seq, offset)?;
            let storage_event = StorageRuntimeJournal::storage_event(event.clone(), seq)?;
            storage_events.push(storage_event);
        }
        self.queue
            .enqueue_journaled_batch(storage_events)
            .map_err(RuntimeError::from)
    }

    fn append_attempt_batch(
        &self,
        events: &[RuntimeJournalEvent],
        start_seq: EventSeq,
        attempt: NonZeroU16,
    ) -> RuntimeResult<()> {
        if self.profile == DurabilityProfile::Strict {
            return Err(RuntimeError::UnsupportedAsyncStrictAck);
        }
        let rows = StorageRuntimeJournal::attempt_storage_events(events, start_seq, attempt)?;
        Ok(self.queue.enqueue_journaled_batch(rows)?)
    }

    fn append_admission_batch(
        &self,
        events: &[RuntimeJournalEvent],
        start_seq: EventSeq,
        inputs: vb_storage::RunInputsRecord,
    ) -> RuntimeResult<()> {
        if self.profile == DurabilityProfile::Strict {
            return Err(RuntimeError::UnsupportedAsyncStrictAck);
        }
        let mut storage_events = Vec::new();
        storage_events
            .try_reserve(events.len())
            .map_err(|_| RuntimeError::from(vb_storage::JournalError::QueueFull))?;
        for (offset, event) in events.iter().enumerate() {
            let seq = StorageRuntimeJournal::sequence_at_offset(start_seq, offset)?;
            storage_events.push(StorageRuntimeJournal::storage_event(event.clone(), seq)?);
        }
        self.queue
            .enqueue_journaled_admission_batch(storage_events, inputs)
            .map_err(RuntimeError::from)
    }

    fn probe(&self) -> RuntimeResult<()> {
        if self.profile == DurabilityProfile::Strict {
            return Err(RuntimeError::UnsupportedAsyncStrictAck);
        }
        self.journal.probe_health().map_err(RuntimeError::from)?;
        self.queue
            .probe_accepting_writes()
            .map_err(RuntimeError::from)
    }

    fn pending_high_water_for_run(&self, run: RunId) -> RuntimeResult<Option<EventSeq>> {
        self.queue
            .pending_high_water_for_run(run)
            .map_err(RuntimeError::from)
    }

    fn flush_run_prefix(&self, _run: RunId) -> RuntimeResult<()> {
        self.queue
            .drain_all(&self.journal)
            .map_err(RuntimeError::from)?;
        Ok(())
    }

    fn drain_for_shutdown(&self) -> RuntimeResult<JournalWriterFlushReport> {
        let report = self.queue.shutdown_durable(&self.journal)?;
        self.journal.persist_strict()?;
        Ok(report)
    }

    fn storage_journal(&self) -> Option<std::sync::Arc<vb_storage::FjallJournal>> {
        Some(self.journal.clone())
    }
    fn convert_to_storage_event(
        &self,
        event: RuntimeJournalEvent,
        seq: EventSeq,
    ) -> RuntimeResult<vb_storage::JournalEvent> {
        StorageRuntimeJournal::storage_event(event, seq)
    }

    fn append_policy_decision_strict(
        &self,
        decision: vb_core::policy::DecisionRecord,
        seq: EventSeq,
    ) -> RuntimeResult<()> {
        self.queue
            .probe_accepting_writes()
            .map_err(RuntimeError::from)?;
        self.queue
            .drain_all(self.journal.as_ref())
            .map_err(RuntimeError::from)?;
        let storage_event = JournalEvent::PolicyDecisionEvent {
            run: decision.ticket.run,
            seq,
            decision,
        };
        self.journal
            .append_strict(&storage_event)
            .map_err(RuntimeError::from)
    }

    fn append_gate_decision_strict(
        &self,
        record: vb_core::manual_gate::GateOutcomeRecord,
        seq: EventSeq,
    ) -> RuntimeResult<()> {
        self.queue
            .probe_accepting_writes()
            .map_err(RuntimeError::from)?;
        self.queue
            .drain_all(self.journal.as_ref())
            .map_err(RuntimeError::from)?;
        let storage_event = JournalEvent::GateDecisionEvent {
            run: record.run,
            seq,
            record: Box::new(record),
        };
        self.journal
            .append_strict(&storage_event)
            .map_err(RuntimeError::from)
    }

    fn append_gate_decision_failing_run_strict(
        &self,
        record: vb_core::manual_gate::GateOutcomeRecord,
        seq: EventSeq,
        attempt: u16,
    ) -> RuntimeResult<()> {
        let batch = legacy_gate_failure_batch(record, seq, attempt)?;
        self.queue
            .probe_accepting_writes()
            .map_err(RuntimeError::from)?;
        self.queue
            .drain_all(self.journal.as_ref())
            .map_err(RuntimeError::from)?;
        self.journal
            .append_strict_batch(&batch)
            .map_err(RuntimeError::from)
    }

    fn append_gate_opened_strict(
        &self,
        gate: vb_core::manual_gate::ManualGate,
        opened_at_ms: u64,
        requester: vb_core::manual_gate::ApproverId,
        seq: EventSeq,
    ) -> RuntimeResult<()> {
        self.queue
            .probe_accepting_writes()
            .map_err(RuntimeError::from)?;
        self.queue
            .drain_all(self.journal.as_ref())
            .map_err(RuntimeError::from)?;
        let storage_event = JournalEvent::GateOpenedEvent {
            run: gate.run,
            seq,
            gate,
            opened_at_ms,
            requester,
        };
        self.journal
            .append_strict(&storage_event)
            .map_err(RuntimeError::from)
    }

    fn append_gate_decision_bound_strict(
        &self,
        record: vb_core::manual_gate::BoundGateOutcomeRecord,
        seq: EventSeq,
    ) -> RuntimeResult<()> {
        self.queue
            .probe_accepting_writes()
            .map_err(RuntimeError::from)?;
        self.queue
            .drain_all(self.journal.as_ref())
            .map_err(RuntimeError::from)?;
        let storage_event = JournalEvent::GateDecisionBoundEvent {
            run: record.record.run,
            seq,
            record: Box::new(record),
        };
        self.journal
            .append_strict(&storage_event)
            .map_err(RuntimeError::from)
    }

    fn append_gate_decision_bound_failing_run_strict(
        &self,
        record: vb_core::manual_gate::BoundGateOutcomeRecord,
        seq: EventSeq,
        run_failed: RuntimeJournalEvent,
    ) -> RuntimeResult<()> {
        let run_failed_seq = StorageRuntimeJournal::sequence_at_offset(seq, 1)?;
        let run_failed_event = StorageRuntimeJournal::storage_event(run_failed, run_failed_seq)?;
        self.queue
            .probe_accepting_writes()
            .map_err(RuntimeError::from)?;
        self.queue
            .drain_all(self.journal.as_ref())
            .map_err(RuntimeError::from)?;
        let decision = JournalEvent::GateDecisionBoundEvent {
            run: record.record.run,
            seq,
            record: Box::new(record),
        };
        self.journal
            .append_strict_batch(&[decision, run_failed_event])
            .map_err(RuntimeError::from)
    }

    fn append_gate_opened_bound_strict(
        &self,
        gate: vb_core::manual_gate::BoundManualGate,
        opened_at_ms: u64,
        requester: vb_core::manual_gate::ApproverId,
        seq: EventSeq,
    ) -> RuntimeResult<()> {
        self.queue
            .probe_accepting_writes()
            .map_err(RuntimeError::from)?;
        self.queue
            .drain_all(self.journal.as_ref())
            .map_err(RuntimeError::from)?;
        let storage_event = JournalEvent::GateOpenedBoundEvent {
            run: gate.gate.run,
            seq,
            gate,
            opened_at_ms,
            requester,
        };
        self.journal
            .append_strict(&storage_event)
            .map_err(RuntimeError::from)
    }
}
