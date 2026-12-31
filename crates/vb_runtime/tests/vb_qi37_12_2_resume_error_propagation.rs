#![forbid(unsafe_code)]
#![cfg(test)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::doc_lazy_continuation,
    clippy::get_first,
    clippy::indexing_slicing
)]

use std::sync::Arc;
use vb_core::action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::value::SlotValue;
use vb_core::workflow::{CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts};
use vb_runtime::RuntimeError;
use vb_runtime::journal::{RuntimeJournal, RuntimeJournalEvent, VolatileRuntimeJournal};
use vb_runtime::shard::{ResumeError, ResumeStatus, Shard, ShardCommand, ShardConfig};

fn contract_required_capability(action: ActionId) -> Capability {
    Capability::new("__contract_required__".into(), action)
}

fn suspended_action_contracts()
-> Result<Box<[ActionContract]>, proptest::test_runner::TestCaseError> {
    let action = ActionId::new(0);
    Ok(Box::from([ActionContract {
        id: action,
        name: ActionName::new("test-action")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::from([contract_required_capability(action)]),
    }]))
}

fn submit_suspended(
    shard: &Shard,
    run: RunId,
    workflow: CompiledWorkflow,
) -> proptest::test_runner::TestCaseResult {
    let action = ActionId::new(0);
    shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
        run,
        workflow,
        inputs: Box::from([(SlotIdx::new(0), SlotValue::Bool(false))]),
        caps: CapabilitySet::from_grants(Box::from([contract_required_capability(action)])),
        action_contracts: suspended_action_contracts()?,
    })?;
    Ok(())
}

#[derive(Clone, Copy)]
enum FailAt {
    AnyAppend,
    Drive,
    Resumed,
}

impl FailAt {
    fn matches(self, event: &RuntimeJournalEvent) -> bool {
        match self {
            Self::AnyAppend => true,
            Self::Drive => matches!(event, RuntimeJournalEvent::StepStarted { .. }),
            Self::Resumed => matches!(event, RuntimeJournalEvent::Resumed { .. }),
        }
    }
}

struct FailingRuntimeJournal {
    inner: VolatileRuntimeJournal,
    fail_at: FailAt,
}

struct SourceFailingRuntimeJournal {
    inner: VolatileRuntimeJournal,
    source: RuntimeError,
}

impl SourceFailingRuntimeJournal {
    fn shared(source: RuntimeError) -> Arc<Self> {
        Arc::new(Self {
            inner: VolatileRuntimeJournal::new(),
            source,
        })
    }
}

impl RuntimeJournal for SourceFailingRuntimeJournal {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.inner.durability_profile()
    }

    fn append(&self, event: RuntimeJournalEvent) -> vb_runtime::RuntimeResult<()> {
        if FailAt::Resumed.matches(&event) {
            return Err(self.source.clone());
        }
        self.inner.append(event)
    }

    fn probe(&self) -> vb_runtime::RuntimeResult<()> {
        self.inner.probe()
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        start_seq: vb_storage::EventSeq,
    ) -> vb_runtime::RuntimeResult<()> {
        if events.iter().any(|event| FailAt::Resumed.matches(event)) {
            return Err(self.source.clone());
        }
        self.inner.append_sequenced_batch(events, start_seq)
    }

    fn drain_for_shutdown(
        &self,
    ) -> vb_runtime::RuntimeResult<vb_storage::JournalWriterFlushReport> {
        self.inner.drain_for_shutdown()
    }
}

impl FailingRuntimeJournal {
    fn shared(fail_at: FailAt) -> Arc<Self> {
        Arc::new(Self {
            inner: VolatileRuntimeJournal::new(),
            fail_at,
        })
    }

    fn shared_for_resume_drive_failure() -> Arc<Self> {
        Self::shared(FailAt::Drive)
    }

    fn failure(&self) -> RuntimeError {
        RuntimeError::StorageJournalAppend {
            source: Arc::new(vb_storage::JournalError::WriteLockPoisoned),
        }
    }
}

impl RuntimeJournal for FailingRuntimeJournal {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.inner.durability_profile()
    }

    fn append(&self, event: RuntimeJournalEvent) -> vb_runtime::RuntimeResult<()> {
        if self.fail_at.matches(&event) {
            return Err(self.failure());
        }
        self.inner.append(event)
    }

    fn probe(&self) -> vb_runtime::RuntimeResult<()> {
        self.inner.probe()
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        start_seq: vb_storage::EventSeq,
    ) -> vb_runtime::RuntimeResult<()> {
        if events.iter().any(|event| self.fail_at.matches(event)) {
            return Err(self.failure());
        }
        self.inner.append_sequenced_batch(events, start_seq)
    }

    fn drain_for_shutdown(
        &self,
    ) -> vb_runtime::RuntimeResult<vb_storage::JournalWriterFlushReport> {
        self.inner.drain_for_shutdown()
    }
}

#[test]
fn handle_resume_returns_error_when_drive_run_fails() -> proptest::test_runner::TestCaseResult {
    let journal = FailingRuntimeJournal::shared_for_resume_drive_failure();
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
    let source = RuntimeError::StorageJournalAppend {
        source: Arc::new(vb_storage::JournalError::WriteLockPoisoned),
    };
    let run_id = RunId::new(1);
    let wf = suspended_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("workflow must compile"))?;
    submit_suspended(&shard, run_id, wf)?;
    proptest::prop_assert_eq!(shard.tick(), Err(source.clone()));
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run_id),
        Some(vb_runtime::shard::RuntimeState::Resumable)
    );

    let before = journal.inner.snapshot()?;
    proptest::prop_assert!(
        !before
            .iter()
            .any(|event| matches!(event, RuntimeJournalEvent::StepStarted { .. })),
        "assertion failed: {}",
        stringify!(
            !before
                .iter()
                .any(|event| matches!(event, RuntimeJournalEvent::StepStarted { .. }))
        )
    );
    proptest::prop_assert_eq!(
        shard.handle_resume(run_id),
        Err(ResumeError::JournalAppendFailedWithSource {
            source: Box::new(source),
        })
    );
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run_id),
        Some(vb_runtime::shard::RuntimeState::Resumable)
    );
    let after = journal.inner.snapshot()?;
    proptest::prop_assert!(
        matches!(after.strip_prefix(before.as_slice()), Some([RuntimeJournalEvent::Resumed { run, .. }]) if *run == run_id),
        "assertion failed: {}",
        stringify!(
            matches!(after.strip_prefix(before.as_slice()), Some([RuntimeJournalEvent::Resumed { run, .. }]) if *run == run_id)
        )
    );
    Ok(())
}

#[test]
fn failed_resumed_append_restores_resumable_for_retry() -> proptest::test_runner::TestCaseResult {
    let journal = FailingRuntimeJournal::shared(FailAt::Resumed);
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;

    let run_id = RunId::new(6);
    let wf = suspended_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("workflow must compile"))?;
    submit_suspended(&shard, run_id, wf)?;
    shard.tick()?;

    let before = journal.inner.snapshot()?;
    let result = shard.handle_resume(run_id);
    proptest::prop_assert_eq!(&journal.inner.snapshot()?, &before);
    proptest::prop_assert!(
        matches!(
            &result,
            Err(ResumeError::JournalAppendFailedWithSource { .. })
        ) && matches!(
            result
                .as_ref()
                .err()
                .and_then(ResumeError::source_runtime_error),
            Some(RuntimeError::StorageJournalAppend { .. })
        ),
        "failed Resumed append must preserve source, got {result:?}"
    );

    let retry_result = shard.handle_resume(run_id);
    proptest::prop_assert_eq!(&journal.inner.snapshot()?, &before);
    proptest::prop_assert!(
        matches!(
            &retry_result,
            Err(ResumeError::JournalAppendFailedWithSource { .. })
        ) && matches!(
            retry_result
                .as_ref()
                .err()
                .and_then(ResumeError::source_runtime_error),
            Some(RuntimeError::StorageJournalAppend { .. })
        ),
        "failed Resumed append must restore Resumable; retry got {retry_result:?}"
    );
    Ok(())
}

#[test]
fn observe_resume_drive_result_does_not_drop_drive_run_error()
-> proptest::test_runner::TestCaseResult {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
    let run_id = RunId::new(4);
    let wf = suspended_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("workflow must compile"))?;
    submit_suspended(&shard, run_id, wf)?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard
            .handle_resume(run_id)
            .map(|result| (result.run_id, result.status)),
        Ok((run_id, ResumeStatus::Resumed)),
    );

    let failing_journal = FailingRuntimeJournal::shared_for_resume_drive_failure();
    let mut shard2 = Shard::new_with_journal(small_config(), failing_journal)?;
    let source = RuntimeError::StorageJournalAppend {
        source: Arc::new(vb_storage::JournalError::WriteLockPoisoned),
    };
    let run_id2 = RunId::new(5);
    let wf2 = suspended_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("workflow must compile"))?;
    submit_suspended(&shard2, run_id2, wf2)?;
    proptest::prop_assert_eq!(shard2.tick(), Err(source.clone()));
    proptest::prop_assert_eq!(
        shard2.handle_resume(run_id2),
        Err(ResumeError::JournalAppendFailedWithSource {
            source: Box::new(source),
        })
    );
    Ok(())
}

#[test]
fn resume_error_source_stays_bound_to_first_error_when_later_failure_occurs()
-> proptest::test_runner::TestCaseResult {
    let first_error =
        resume_error_from_resumed_append_failure(RunId::new(600), RuntimeError::QueueFull)?;
    proptest::prop_assert_eq!(
        first_error.source_runtime_error(),
        Some(RuntimeError::QueueFull),
        "first returned ResumeError must expose its own QueueFull source before any later failure"
    );

    let second_error =
        resume_error_from_resumed_append_failure(RunId::new(601), RuntimeError::JournalPoisoned)?;
    proptest::prop_assert_eq!(
        second_error.source_runtime_error(),
        Some(RuntimeError::JournalPoisoned),
        "second returned ResumeError must expose its own JournalPoisoned source"
    );

    proptest::prop_assert_eq!(
        first_error.source_runtime_error(),
        Some(RuntimeError::QueueFull),
        "first returned ResumeError must remain correlated to QueueFull after a later failure"
    );
    Ok(())
}

#[test]
fn manually_constructed_journal_append_failed_has_no_stale_source_after_prior_failure()
-> proptest::test_runner::TestCaseResult {
    let prior_error =
        resume_error_from_resumed_append_failure(RunId::new(602), RuntimeError::JournalPoisoned)?;
    proptest::prop_assert_eq!(
        prior_error.source_runtime_error(),
        Some(RuntimeError::JournalPoisoned),
        "prior returned ResumeError must expose its own source"
    );

    let fresh_error = ResumeError::JournalAppendFailed;

    proptest::prop_assert_eq!(
        fresh_error.source_runtime_error(),
        None,
        "fresh JournalAppendFailed must not inherit stale source from prior returned error"
    );
    Ok(())
}

#[test]
fn runtime_conversion_of_fresh_journal_append_failed_uses_no_stale_source()
-> proptest::test_runner::TestCaseResult {
    let prior_error =
        resume_error_from_resumed_append_failure(RunId::new(603), RuntimeError::QueueFull)?;
    proptest::prop_assert_eq!(
        prior_error.source_runtime_error(),
        Some(RuntimeError::QueueFull),
        "prior returned ResumeError must expose QueueFull before conversion regression check"
    );

    let converted = RuntimeError::from(ResumeError::JournalAppendFailed);

    proptest::prop_assert_eq!(
        converted,
        RuntimeError::StorageJournalAppend {
            source: Arc::new(vb_storage::JournalError::WriteLockPoisoned),
        },
        "fresh JournalAppendFailed conversion must use its own fallback, not stale QueueFull"
    );
    Ok(())
}

#[test]
fn fresh_journal_append_failed_cannot_steal_unobserved_pending_source()
-> proptest::test_runner::TestCaseResult {
    let unobserved_error =
        resume_error_from_resumed_append_failure(RunId::new(604), RuntimeError::QueueFull)?;

    let unrelated_error = ResumeError::JournalAppendFailed;

    proptest::prop_assert_eq!(
        unrelated_error.source_runtime_error(),
        None,
        "fresh JournalAppendFailed must not steal QueueFull from an unobserved prior failure"
    );
    proptest::prop_assert_eq!(
        unobserved_error.source_runtime_error(),
        Some(RuntimeError::QueueFull),
        "unobserved prior failure must retain its own QueueFull source after unrelated lookup"
    );
    Ok(())
}

#[test]
fn runtime_conversion_of_fresh_error_cannot_steal_unobserved_pending_source()
-> proptest::test_runner::TestCaseResult {
    let unobserved_error =
        resume_error_from_resumed_append_failure(RunId::new(605), RuntimeError::JournalPoisoned)?;

    let converted = RuntimeError::from(ResumeError::JournalAppendFailed);

    proptest::prop_assert_eq!(
        converted,
        RuntimeError::StorageJournalAppend {
            source: Arc::new(vb_storage::JournalError::WriteLockPoisoned),
        },
        "fresh JournalAppendFailed conversion must not steal unobserved JournalPoisoned source"
    );
    proptest::prop_assert_eq!(
        unobserved_error.source_runtime_error(),
        Some(RuntimeError::JournalPoisoned),
        "unobserved prior failure must retain JournalPoisoned after unrelated conversion"
    );
    Ok(())
}

#[test]
fn handle_submit_journal_before_state_insert_noorphan_journal_record()
-> proptest::test_runner::TestCaseResult {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;

    let run_id = RunId::new(100);
    let wf = suspended_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("workflow must compile"))?;

    submit_suspended(&shard, run_id, wf)?;
    shard.tick()?;

    let events = journal.snapshot()?;
    let has_submitted = events
        .iter()
        .any(|e| matches!(e, RuntimeJournalEvent::RunSubmitted { run, .. } if *run == run_id));
    proptest::prop_assert!(
        has_submitted,
        "journal must contain RunSubmitted event for run_id={run_id:?}",
    );

    proptest::prop_assert_eq!(
        shard.active_run_count(),
        1,
        "run must exist in state after successful submit"
    );
    Ok(())
}

#[test]
fn handle_submit_propagates_journal_failure_before_drive_run()
-> proptest::test_runner::TestCaseResult {
    let failing_journal: Arc<dyn RuntimeJournal> = FailingRuntimeJournal::shared(FailAt::AnyAppend);
    let mut shard = Shard::new_with_journal(small_config(), failing_journal.clone())?;

    let run_id = RunId::new(200);
    let wf = finished_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("workflow must compile"))?;

    shard.enqueue(ShardCommand::Submit {
        run: run_id,
        workflow: wf,
        caps: CapabilitySet::empty(),
    })?;

    let tick_result = shard.tick();

    proptest::prop_assert!(
        matches!(
            tick_result,
            Err(RuntimeError::AdmissionHeaderPersistenceFailed { ref source })
                if matches!(source.as_ref(), vb_storage::JournalError::WriteLockPoisoned)
        ),
        "BUG: tick() returned {:?} but journal append failed. \
         Expected Err(RuntimeError::AdmissionHeaderPersistenceFailed). \
         Journal failure must propagate before drive_run is called.",
        tick_result
    );
    Ok(())
}

#[test]
fn handle_submit_journal_event_ordering_run_submitted_before_admission()
-> proptest::test_runner::TestCaseResult {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;

    let run_id = RunId::new(300);
    let wf = finished_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("workflow must compile"))?;

    shard.enqueue(ShardCommand::SubmitWithContracts {
        run: run_id,
        workflow: wf,
        caps: CapabilitySet::empty(),
        action_contracts: Box::new([]),
    })?;
    shard.tick()?;

    let events = journal.snapshot()?;

    let submitted_pos = events
        .iter()
        .position(|e| matches!(e, RuntimeJournalEvent::RunSubmitted { run, .. } if *run == run_id));
    let admission_pos = events.iter().position(|e| {
        matches!(e, RuntimeJournalEvent::RunAdmission { admission } if admission.run_id() == run_id)
    });

    proptest::prop_assert!(
        submitted_pos.is_some(),
        "journal must contain RunSubmitted for run_id={run_id:?}",
    );
    proptest::prop_assert!(
        admission_pos.is_some(),
        "journal must contain RunAdmission for run_id={run_id:?}",
    );

    let submitted_pos = submitted_pos.ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("RunSubmitted must be in journal")
    })?;
    let admission_pos = admission_pos.ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("RunAdmission must be in journal")
    })?;
    proptest::prop_assert!(
        submitted_pos < admission_pos,
        "RunSubmitted (pos {submitted_pos}) must appear before RunAdmission (pos {admission_pos}) \
         in journal. Current ordering violates durability contract: admission must not \
         be recorded before submission is durable."
    );
    Ok(())
}

#[test]
fn handle_resume_propagates_flush_evidence_failure() -> proptest::test_runner::TestCaseResult {
    let failing_journal: Arc<dyn RuntimeJournal> = FailingRuntimeJournal::shared(FailAt::Drive);
    let config = small_config();
    let mut shard = Shard::new_with_journal(config, failing_journal)?;

    let run_id = RunId::new(500);
    let wf = suspended_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("workflow must compile"))?;
    submit_suspended(&shard, run_id, wf)?;

    let tick_result = shard.tick();
    proptest::prop_assert!(
        matches!(tick_result, Err(RuntimeError::StorageJournalAppend { .. })),
        "drive failure must propagate through tick, got {tick_result:?}"
    );

    let run_exists = shard.run_state_contains(run_id);
    proptest::prop_assert!(
        run_exists,
        "drive failure must leave an inspectable pre-drive run state instead of orphaning it"
    );
    Ok(())
}

fn small_config() -> ShardConfig {
    ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    }
}

fn resume_error_from_resumed_append_failure(
    run_id: RunId,
    source: RuntimeError,
) -> Result<ResumeError, proptest::test_runner::TestCaseError> {
    let journal = SourceFailingRuntimeJournal::shared(source);
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
    let wf = suspended_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("workflow must compile"))?;
    submit_suspended(&shard, run_id, wf)?;
    shard.tick()?;

    let before = journal.inner.snapshot()?;
    let result = shard.handle_resume(run_id);
    proptest::prop_assert_eq!(&journal.inner.snapshot()?, &before);
    Ok(match result {
        Err(error @ ResumeError::JournalAppendFailedWithSource { .. }) => error,
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "resume append failure must return JournalAppendFailed with preserved source, got {other:?}"
            )));
        }
    })
}

fn suspended_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: vb_core::ids::ActionId::new(0),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("suspended"),
        digest: WorkflowDigest::from_bytes([1; 32]),
        nodes: Box::from([
            node,
            vb_core::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                None,
            ),
        ]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

fn finished_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_const = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: vb_core::ids::ConstIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(1)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("finished"),
        digest: WorkflowDigest::from_bytes([2; 32]),
        nodes: Box::from([set_const, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([vb_core::value::ConstValue::Bool(true)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::new([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}
