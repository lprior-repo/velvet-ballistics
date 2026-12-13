// `action_completion_before_frame_mutation` (contracts/invariants.yaml): an action
// completion must not mutate the frame or report terminal success until its durable
// envelope commits; on append failure the output stays invisible and retryable.

use std::sync::atomic::{AtomicBool, Ordering};

/// Journal that fails the first `ActionCompletedEnvelope` append, then accepts later ones.
struct CompletionEnvelopeFailsOnceJournal {
    events: Mutex<Vec<RuntimeJournalEvent>>,
    failed_first: AtomicBool,
}

impl CompletionEnvelopeFailsOnceJournal {
    fn shared() -> Arc<Self> {
        Arc::new(Self {
            events: Mutex::new(Vec::new()),
            failed_first: AtomicBool::new(false),
        })
    }

    fn snapshot(&self) -> crate::RuntimeResult<Vec<RuntimeJournalEvent>> {
        self.events
            .lock()
            .map(|events| events.clone())
            .map_err(|_| RuntimeError::JournalPoisoned)
    }

    fn reject_first_envelope(&self, is_envelope: bool) -> crate::RuntimeResult<()> {
        if is_envelope && !self.failed_first.swap(true, Ordering::SeqCst) {
            return Err(RuntimeError::JournalFull { capacity: 0 });
        }
        Ok(())
    }
}

impl RuntimeJournal for CompletionEnvelopeFailsOnceJournal {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        Some(vb_storage::DurabilityProfile::Volatile)
    }

    fn append(&self, event: RuntimeJournalEvent) -> crate::RuntimeResult<()> {
        self.reject_first_envelope(
            matches!(event, RuntimeJournalEvent::ActionCompletedEnvelope { .. }),
        )?;
        self.events
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?
            .push(event);
        Ok(())
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        _start_seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        let has_envelope = events
            .iter()
            .any(|event| matches!(event, RuntimeJournalEvent::ActionCompletedEnvelope { .. }));
        self.reject_first_envelope(has_envelope)?;
        self.events
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?
            .extend(events.iter().cloned());
        Ok(())
    }

    fn probe(&self) -> crate::RuntimeResult<()> {
        Ok(())
    }
}

#[test]
fn action_completion_before_frame_mutation_defers_output_until_journal_commit() {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return;
    };
    let journal = CompletionEnvelopeFailsOnceJournal::shared();
    let mut runtime = Runtime::new(shard_count, runtime_config(), journal.clone())
        .expect("valid test configuration");
    let Some(wf) = action_then_finish_workflow() else {
        return;
    };
    let run = RunId::new(21);
    assert_eq!(submit_action_then_finish(&runtime, run, wf), Ok(()));
    assert_eq!(runtime.tick_all(), Ok(true));

    let before = active_frame(&runtime, run);
    assert!(matches!(
        &before,
        Some(frame) if frame.read_slot(SlotIdx::new(1)).is_err()
    ));

    let value = SlotValue::I64(99);
    let expected_value = postcard::to_allocvec(&value).expect("postcard encode");
    let output = ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value,
        taint: Taint::Clean,
        encoded_len: encoded_len(&value),
    };
    let ticket = ActionTicket {
        run,
        step: StepIdx::ZERO,
        seq: SeqNo::ZERO,
        action: ActionId::new(7),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: compute_idempotency_key(run, 1, SeqNo::ZERO, ActionId::new(7)),
        capacity: 1,
        fencing_token: 0,
    };

    // First attempt: the envelope append fails; frame unchanged, no terminal success.
    assert_eq!(runtime.complete_action_with_output(ticket, output), Ok(()));
    assert_eq!(
        runtime.tick_all(),
        Err(RuntimeError::JournalFull { capacity: 0 })
    );
    assert_eq!(active_frame(&runtime, run), before);
    assert_eq!(runtime.counters_snapshot().runs_completed, 0);
    let trace = runtime.list_events(run);
    assert!(matches!(
        &trace,
        Ok(evts) if !evts.iter().any(|event| matches!(
            event,
            TraceEvent::SlotWritten { run: r, slot, .. }
                if r.get() == run.get() && slot.get() == SlotIdx::new(1).get()
        )) && !evts.contains(&TraceEvent::ActionCompleted {
            run,
            step: StepIdx::ZERO,
        }) && !evts.contains(&TraceEvent::RunFinished { run })
    ));
    let journal_events = journal.snapshot();
    assert!(matches!(
        &journal_events,
        Ok(evts) if evts.iter().any(|event| matches!(
            event,
            RuntimeJournalEvent::ActionScheduledTicket { ticket: t, .. }
                if t.run == run && t.action == ActionId::new(7)
        )) && !evts.iter().any(|event| matches!(
            event,
            RuntimeJournalEvent::ActionCompletedEnvelope { ticket: t, .. }
                if t.run == run && t.action == ActionId::new(7)
        ))
    ));

    // Retry: the second attempt commits the envelope, then the output is visible.
    assert_eq!(runtime.complete_action_with_output(ticket, output), Ok(()));
    assert_eq!(runtime.tick_all(), Ok(true));
    assert_eq!(runtime.counters_snapshot().runs_completed, 1);

    let trace = runtime.list_events(run);
    assert!(matches!(
        &trace,
        Ok(evts) if evts.iter().any(|event| matches!(
            event,
            TraceEvent::SlotWritten { run: r, slot, .. }
                if r.get() == run.get() && slot.get() == SlotIdx::new(1).get()
        )) && evts.contains(&TraceEvent::ActionCompleted {
            run,
            step: StepIdx::ZERO,
        }) && evts.contains(&TraceEvent::RunFinished { run })
    ));
    let journal_events = journal.snapshot();
    assert!(matches!(
        &journal_events,
        Ok(evts) if evts.iter().any(|event| matches!(
            event,
            RuntimeJournalEvent::ActionCompletedEnvelope {
                ticket: t,
                output: slot,
                value: bytes,
                encoded_len: len,
                ..
            } if t.run == run && t.step == StepIdx::ZERO && t.action == ActionId::new(7)
                && *slot == SlotIdx::new(1) && *len == encoded_len(&value)
                && *bytes == expected_value
        ))
    ));
}