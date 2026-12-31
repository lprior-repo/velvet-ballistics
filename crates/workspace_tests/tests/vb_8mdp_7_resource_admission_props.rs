#![forbid(unsafe_code)]

use proptest::{prelude::*, test_runner::TestCaseResult};
use vb_core::action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::policy::RuntimePolicy;
use vb_core::value::SlotValue;
use vb_core::workflow::{
    CompiledNode, CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts, node,
};
use vb_runtime::RuntimeError;
use vb_runtime::shard::{Shard, ShardCommand, ShardConfig};

fn test_digest() -> WorkflowDigest {
    WorkflowDigest::from_bytes([0xAB; 32])
}

fn do_workflow() -> Result<CompiledWorkflow, vb_core::WorkflowError> {
    let digest = test_digest();
    let nodes: Box<[CompiledNode]> = Box::new([
        node(
            StepIdx::new(0),
            CompiledNodeKind::Do {
                action: ActionId::new(0),
                input: SlotIdx::new(0),
            },
            Some(SlotIdx::new(0)),
            Some(StepIdx::new(1)),
        ),
        vb_core::workflow::node(
            StepIdx::new(1),
            CompiledNodeKind::Finish {
                result: SlotIdx::ZERO,
            },
            None,
            None,
        ),
    ]);
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([vb_core::workflow::CompiledInputSlot {
            slot: SlotIdx::ZERO,
            kind: vb_core::workflow::InputSlotKind::Any,
            constraint: vb_core::workflow::CompiledInputConstraint::required(),
        }]),
        name: Box::from("do_wf"),
        digest,
        slot_count: 1,
        symbols_count: 0,
        nodes,
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([Box::from("do_step")]),
    };
    CompiledWorkflow::try_from_parts(parts)
}

fn new_shard_config(queue_capacity: usize) -> ShardConfig {
    ShardConfig {
        command_queue_capacity: queue_capacity,
        trace_capacity: 64,
        step_budget_per_tick: 100,
        max_active_runs: 16,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    }
}

fn new_run_id(n: u64) -> RunId {
    RunId::new(n)
}

fn contract_required_capability(action: ActionId) -> Capability {
    Capability::new("__resource_admission_contract__".into(), action)
}

fn action_contract(action: ActionId) -> Result<ActionContract, TestCaseError> {
    Ok(ActionContract {
        id: action,
        name: ActionName::new("resource-admission-action")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::from([contract_required_capability(action)]),
    })
}

fn submit_command(run: usize) -> Result<ShardCommand, TestCaseError> {
    let action = ActionId::new(0);
    Ok(ShardCommand::SubmitWithInputsAndContracts {
        run: new_run_id(u64::try_from(run)?),
        workflow: do_workflow()?,
        inputs: Box::from([(SlotIdx::new(0), SlotValue::Bool(false))]),
        caps: CapabilitySet::from_grants(Box::from([contract_required_capability(action)])),
        action_contracts: Box::from([action_contract(action)?]),
    })
}

#[test]
fn enqueue_returns_queue_full_when_command_queue_at_capacity() -> TestCaseResult {
    let capacity = 4usize;
    let shard = Shard::new(new_shard_config(capacity))?;

    for i in 0..capacity {
        prop_assert_eq!(
            shard.enqueue(submit_command(i)?),
            Ok(()),
            "enqueue {} should succeed",
            i
        );
    }

    prop_assert_eq!(shard.command_queue_len(), capacity);
    prop_assert!(shard.is_queue_full());

    let result = shard.enqueue(submit_command(capacity)?);
    prop_assert_eq!(
        result,
        Err(RuntimeError::QueueFull),
        "enqueue on full queue must return QueueFull"
    );
    Ok(())
}

#[test]
fn queue_full_preserves_queue_length() -> TestCaseResult {
    let capacity = 4usize;
    let shard = Shard::new(new_shard_config(capacity))?;

    for i in 0..capacity {
        shard.enqueue(submit_command(i)?)?;
    }

    let len_before = shard.command_queue_len();
    prop_assert_eq!(
        shard.enqueue(submit_command(99)?),
        Err(RuntimeError::QueueFull)
    );
    let len_after = shard.command_queue_len();

    prop_assert_eq!(
        len_after,
        len_before,
        "queue length must not change after QueueFull"
    );
    prop_assert_eq!(len_before, capacity);
    Ok(())
}

#[test]
fn queue_full_preserves_active_run_count() -> TestCaseResult {
    let capacity = 2usize;
    let mut shard = Shard::new(new_shard_config(capacity))?;

    shard.enqueue(submit_command(1)?)?;
    prop_assert_eq!(shard.tick(), Ok(true));
    let active_before = shard.active_run_count();

    for i in (2usize..).take(capacity) {
        shard.enqueue(submit_command(i)?)?;
    }
    prop_assert_eq!(
        shard.enqueue(submit_command(4)?),
        Err(RuntimeError::QueueFull)
    );

    let result = shard.enqueue(submit_command(99)?);
    prop_assert_eq!(result, Err(RuntimeError::QueueFull));

    let active_after = shard.active_run_count();
    prop_assert_eq!(
        active_after,
        active_before,
        "active_run_count must not change after QueueFull"
    );
    Ok(())
}

#[test]
fn pre_enqueue_rejection_preserves_shard_state_when_full() -> TestCaseResult {
    let capacity = 3usize;
    let shard = Shard::new(new_shard_config(capacity))?;

    for i in 0..capacity {
        shard.enqueue(submit_command(i)?)?;
    }

    let queue_len_before = shard.command_queue_len();
    let active_before = shard.active_run_count();
    let (pool_free_before, _pool_total) = shard.frame_pool_metrics();

    let result = shard.enqueue(submit_command(99)?);

    prop_assert_eq!(result, Err(RuntimeError::QueueFull));
    prop_assert_eq!(shard.command_queue_len(), queue_len_before);
    prop_assert_eq!(shard.active_run_count(), active_before);
    let (pool_free_after, _) = shard.frame_pool_metrics();
    prop_assert_eq!(
        pool_free_after,
        pool_free_before,
        "frame pool metrics unchanged after QueueFull rejection"
    );
    Ok(())
}

#[test]
fn enqueue_accepts_when_not_full() -> TestCaseResult {
    let capacity = 4usize;
    let shard = Shard::new(new_shard_config(capacity))?;

    let load = capacity
        .checked_sub(1)
        .ok_or_else(|| TestCaseError::fail("empty queue capacity"))?;
    for i in 0..load {
        let result = shard.enqueue(submit_command(i)?);
        prop_assert_eq!(result, Ok(()), "enqueue when not full should succeed");
    }

    prop_assert_eq!(shard.command_queue_len(), load);
    Ok(())
}

proptest! {
    #[test]
    fn proptest_public_rejection_preserves_queue_snapshot(
        capacity in 1u16..=64u16,
        load in 0u16..=64u16,
    ) {
        let cap = usize::from(capacity);
        let load = usize::from(load).min(cap);
        let shard = Shard::new(new_shard_config(cap))?;

        for i in 0..load {
            let result = shard.enqueue(submit_command(i)?);
            prop_assert_eq!(result, Ok(()), "enqueue within capacity should succeed");
        }

        let len_before = shard.command_queue_len();
        prop_assert_eq!(len_before, load);

        let result = shard.enqueue(submit_command(99)?);
        if load < cap {
            prop_assert_eq!(result, Ok(()), "enqueue should succeed when not full");
            prop_assert_eq!(Some(shard.command_queue_len()), load.checked_add(1));
        } else {
            prop_assert_eq!(result, Err(RuntimeError::QueueFull),
                "enqueue on full queue must return QueueFull");
            prop_assert_eq!(shard.command_queue_len(), load,
                "queue length unchanged on QueueFull");
        }
    }
}

#[test]
fn active_run_count_unchanged_when_submit_fails_due_to_duplicate_run() -> TestCaseResult {
    let mut shard = Shard::new(new_shard_config(8))?;

    shard.enqueue(submit_command(1)?)?;
    let tick_1 = shard.tick();
    prop_assert_eq!(tick_1, Ok(true), "first tick should succeed for unique run");
    let active_before = shard.active_run_count();

    shard.enqueue(submit_command(1)?)?;
    let tick_result = shard.tick();

    prop_assert_eq!(
        shard.active_run_count(),
        active_before,
        "active_run_count unchanged after dup run rejection"
    );

    prop_assert_eq!(tick_result, Err(RuntimeError::RunAlreadyExists));
    prop_assert_eq!(
        shard.command_queue_len(),
        0,
        "command queue consumed after tick"
    );
    Ok(())
}

#[test]
fn no_run_state_inserted_on_rejection_duplicate() {
    assert_eq!(
        check_duplicate_keeps_original_run().map_err(|error| error.to_string()),
        Ok(())
    );
}

fn check_duplicate_keeps_original_run() -> TestCaseResult {
    let mut shard = Shard::new(new_shard_config(8))?;

    shard.enqueue(submit_command(1)?)?;
    prop_assert_eq!(shard.tick(), Ok(true));
    let runs_before = shard.active_run_count();
    prop_assert_eq!(runs_before, 1);
    let original_ticket = shard
        .pending_action_get(new_run_id(1))
        .ok_or_else(|| TestCaseError::fail("accepted run missing its action ticket"))?;

    shard.enqueue(submit_command(1)?)?;
    let tick_result = shard.tick();
    prop_assert_eq!(
        shard.pending_action_get(new_run_id(1)),
        Some(original_ticket)
    );

    prop_assert_eq!(
        shard.active_run_count(),
        runs_before,
        "no new run state inserted for duplicate run"
    );

    prop_assert_eq!(
        shard.command_queue_len(),
        0,
        "command queue consumed after tick"
    );
    prop_assert_eq!(tick_result, Err(RuntimeError::RunAlreadyExists));
    Ok(())
}

#[test]
fn no_run_inserted_when_active_run_capacity_exceeded() {
    assert_eq!(
        check_capacity_refuses_second_run().map_err(|error| error.to_string()),
        Ok(())
    );
}

fn check_capacity_refuses_second_run() -> TestCaseResult {
    let mut shard = Shard::new(ShardConfig {
        command_queue_capacity: 8,
        trace_capacity: 64,
        step_budget_per_tick: 100,
        max_active_runs: 1,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    })?;

    shard.enqueue(submit_command(1)?)?;
    prop_assert_eq!(shard.tick(), Ok(true));
    let runs_before = shard.active_run_count();
    prop_assert_eq!(runs_before, 1);
    let original_ticket = shard
        .pending_action_get(new_run_id(1))
        .ok_or_else(|| TestCaseError::fail("accepted run missing its action ticket"))?;

    shard.enqueue(submit_command(2)?)?;
    let tick_result = shard.tick();
    prop_assert_eq!(
        shard.pending_action_get(new_run_id(1)),
        Some(original_ticket)
    );

    prop_assert_eq!(
        shard.active_run_count(),
        runs_before,
        "no second run inserted when at capacity"
    );

    prop_assert!(!shard.run_state_contains(new_run_id(2)));
    prop_assert_eq!(shard.frame_pool_metrics(), (0, 1));

    prop_assert_eq!(
        tick_result,
        Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 1 })
    );
    prop_assert_eq!(shard.command_queue_len(), 0);
    Ok(())
}

#[test]
fn frame_pool_count_exactly_preserved_after_capacity_rejection() -> TestCaseResult {
    let mut shard = Shard::new(ShardConfig {
        command_queue_capacity: 8,
        trace_capacity: 64,
        step_budget_per_tick: 100,
        max_active_runs: 1,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    })?;

    prop_assert_eq!(shard.frame_pool_metrics(), (0, 0));

    shard.enqueue(submit_command(1)?)?;
    prop_assert_eq!(shard.tick(), Ok(true));

    let (free_before_reject, total_before_reject) = shard.frame_pool_metrics();

    shard.enqueue(submit_command(2)?)?;
    prop_assert_eq!(
        shard.tick(),
        Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 1 })
    );

    let (free_after_reject, total_after_reject) = shard.frame_pool_metrics();
    prop_assert_eq!(
        free_after_reject,
        free_before_reject,
        "frame pool free count exactly preserved after capacity rejection (B-010)"
    );
    prop_assert_eq!(
        total_after_reject,
        total_before_reject,
        "frame pool total capacity unchanged after rejection"
    );
    Ok(())
}

#[test]
fn frame_pool_count_exactly_preserved_after_duplicate_rejection() -> TestCaseResult {
    let mut shard = Shard::new(new_shard_config(8))?;

    shard.enqueue(submit_command(1)?)?;
    prop_assert_eq!(shard.tick(), Ok(true));

    let (free_before_reject, total_before_reject) = shard.frame_pool_metrics();

    shard.enqueue(submit_command(1)?)?;
    prop_assert_eq!(shard.tick(), Err(RuntimeError::RunAlreadyExists));

    let (free_after_reject, total_after_reject) = shard.frame_pool_metrics();
    prop_assert_eq!(
        free_after_reject,
        free_before_reject,
        "frame pool free count exactly preserved after duplicate rejection"
    );
    prop_assert_eq!(
        total_after_reject,
        total_before_reject,
        "frame pool total unchanged after duplicate rejection"
    );
    Ok(())
}

#[test]
fn staged_frame_release_integration_accept_then_reject() -> TestCaseResult {
    let mut shard = Shard::new(ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 64,
        step_budget_per_tick: 100,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    })?;

    prop_assert_eq!(shard.active_run_count(), 0);

    shard.enqueue(submit_command(1)?)?;
    let accept_1 = shard.tick();
    prop_assert_eq!(accept_1, Ok(true), "run 1 accepted");
    let (free_after_1, _total_after_1) = shard.frame_pool_metrics();
    prop_assert_eq!(shard.command_queue_len(), 0);

    let (free_before_dup, total_before) = shard.frame_pool_metrics();
    shard.enqueue(submit_command(1)?)?;
    prop_assert_eq!(shard.tick(), Err(RuntimeError::RunAlreadyExists));
    let (free_after_dup, total_after_dup) = shard.frame_pool_metrics();
    prop_assert_eq!(
        free_after_dup,
        free_before_dup,
        "frame free count unchanged after duplicate rejection"
    );
    prop_assert_eq!(total_after_dup, total_before, "frame pool total unchanged");

    let (free_before_2, _) = shard.frame_pool_metrics();
    shard.enqueue(submit_command(2)?)?;
    let accept_2 = shard.tick();
    prop_assert_eq!(accept_2, Ok(true), "run 2 accepted");
    let (free_after_2, total_after_2) = shard.frame_pool_metrics();
    prop_assert_eq!((free_after_2, total_after_2), (2, 4));
    prop_assert_eq!(free_before_2, free_after_1);
    prop_assert_eq!(free_after_2.checked_add(1), Some(free_before_2));
    Ok(())
}

#[test]
fn accepted_admission_consumes_queue_command() -> TestCaseResult {
    let mut shard = Shard::new(new_shard_config(8))?;

    shard.enqueue(submit_command(1)?)?;
    prop_assert_eq!(shard.command_queue_len(), 1);

    let tick_ok = shard.tick();
    prop_assert_eq!(
        tick_ok,
        Ok(true),
        "tick should succeed for valid submission"
    );

    prop_assert_eq!(
        shard.command_queue_len(),
        0,
        "tick consumes the queued command"
    );
    Ok(())
}

#[test]
fn rejected_admission_does_not_create_run() -> TestCaseResult {
    let mut shard = Shard::new(new_shard_config(8))?;

    shard.enqueue(submit_command(1)?)?;
    prop_assert_eq!(shard.tick(), Ok(true));
    let runs_before = shard.active_run_count();
    prop_assert_eq!(runs_before, 1);
    let original_ticket = shard
        .pending_action_get(new_run_id(1))
        .ok_or_else(|| TestCaseError::fail("accepted run missing its action ticket"))?;

    shard.enqueue(submit_command(1)?)?;
    prop_assert_eq!(shard.tick(), Err(RuntimeError::RunAlreadyExists));
    prop_assert_eq!(
        shard.pending_action_get(new_run_id(1)),
        Some(original_ticket)
    );

    prop_assert_eq!(
        shard.active_run_count(),
        runs_before,
        "rejected admission does not create a new run"
    );
    Ok(())
}

#[test]
fn rejected_run_not_found_in_shard_state() -> TestCaseResult {
    let mut shard = Shard::new(new_shard_config(8))?;

    shard.enqueue(submit_command(1)?)?;
    prop_assert_eq!(shard.command_queue_len(), 1, "command enqueued");
    let tick1 = shard.tick();
    prop_assert_eq!(tick1, Ok(true), "first tick should succeed");
    prop_assert_eq!(shard.command_queue_len(), 0, "command consumed");

    let active_after_first = shard.active_run_count();
    let counters_after_first = shard.counters().snapshot();
    prop_assert!(
        counters_after_first.runs_submitted > 0,
        "submitted counter must increment on acceptance"
    );

    shard.enqueue(submit_command(1)?)?;
    prop_assert_eq!(shard.tick(), Err(RuntimeError::RunAlreadyExists));

    prop_assert_eq!(
        shard.active_run_count(),
        active_after_first,
        "rejected duplicate must not increase active runs"
    );

    let status = shard.status();
    prop_assert_eq!(
        status.active_runs,
        active_after_first,
        "status.active_runs matches active_run_count"
    );
    prop_assert_eq!(
        shard.command_queue_len(),
        0,
        "command queue consumed after rejection"
    );
    Ok(())
}

#[test]
fn supersession_preserves_prior_runs() -> TestCaseResult {
    let mut shard = Shard::new(new_shard_config(8))?;

    shard.enqueue(submit_command(1)?)?;
    let tick1 = shard.tick();
    prop_assert_eq!(tick1, Ok(true), "first submission must succeed");
    let runs_after_1 = shard.active_run_count();

    shard.enqueue(submit_command(1)?)?;
    prop_assert_eq!(shard.tick(), Err(RuntimeError::RunAlreadyExists));
    let runs_after_reject = shard.active_run_count();
    prop_assert!(
        runs_after_reject == runs_after_1,
        "rejection must not create phantom runs; before={runs_after_1} after={runs_after_reject}"
    );

    shard.enqueue(submit_command(2)?)?;
    let tick3 = shard.tick();
    prop_assert_eq!(tick3, Ok(true), "run 2 submission must succeed");

    let runs_after_2 = shard.active_run_count();
    prop_assert!(
        runs_after_2 == 2 && runs_after_reject == 1,
        "accepting run 2 must not EVICT prior runs (before reject={runs_after_reject}, now={runs_after_2})"
    );
    Ok(())
}

#[test]
fn invocation_ledger_records_workflow_on_accept() -> TestCaseResult {
    let mut shard = Shard::new(new_shard_config(8))?;

    prop_assert_eq!(shard.active_run_count(), 0, "shard starts empty");
    let counter_before = shard.counters().snapshot();
    let trace_before = shard.trace_ring().len();
    prop_assert_eq!(shard.command_queue_len(), 0, "queue initially empty");

    let cmd = submit_command(1)?;
    shard.enqueue(cmd)?;
    prop_assert_eq!(shard.command_queue_len(), 1, "command enqueued");

    let tick_result = shard.tick();
    prop_assert_eq!(
        tick_result,
        Ok(true),
        "tick should succeed on valid submission"
    );

    prop_assert_eq!(
        shard.command_queue_len(),
        0,
        "command queue consumed after accepted submission"
    );

    let counter_after = shard.counters().snapshot();
    prop_assert_eq!(
        counter_after.runs_submitted,
        counter_before
            .runs_submitted
            .checked_add(1)
            .ok_or_else(|| TestCaseError::fail("counter overflow"))?,
        "runs_submitted counter incremented on acceptance — ledger recorded"
    );
    prop_assert!(
        shard.active_run_count() > 0
            || counter_after.runs_completed > 0
            || counter_after.runs_failed > 0,
        "submission produced observable active or terminal run state beyond just the submit increment"
    );

    prop_assert!(
        shard.trace_ring().len() > trace_before,
        "trace ring must record RunSubmitted event for accepted run"
    );

    let (pool_free, pool_total) = shard.frame_pool_metrics();
    if pool_total > 0 {
        prop_assert!(
            pool_free <= pool_total,
            "frame pool free ({pool_free}) <= total ({pool_total})"
        );
    }
    Ok(())
}

proptest! {
    #[test]
    fn proptest_admission_all_or_nothing_accept_reject(
        capacity_opt in 1u16..=8u16,
        run_count in 1u16..=8u16,
        dup_idx in 0u16..=7u16,
    ) {
        let capacity = usize::from(capacity_opt);
        let run_count = usize::from(run_count).min(capacity);
        let dup_idx = usize::from(dup_idx).min(run_count.saturating_sub(1));

        let mut shard = Shard::new(ShardConfig {
            command_queue_capacity: 16,
            trace_capacity: 64,
            step_budget_per_tick: 100,
            max_active_runs: capacity,
            max_open_gates: 1024,
            policy: RuntimePolicy::Relaxed,
        })?;

        // This workflow requires an input. Reject malformed submissions before
        // filling the shard, so a failed setup cannot masquerade as a duplicate.
        for i in (0..run_count).chain([99]) {
            prop_assert_eq!(shard.enqueue(ShardCommand::Submit {
                run: new_run_id(u64::try_from(i)?),
                workflow: do_workflow()?,
                caps: CapabilitySet::empty(),
            }), Err(RuntimeError::UnsupportedOperation { operation: "input_schema_mismatch" }));
            prop_assert_eq!(shard.command_queue_len(), 0);
            prop_assert_eq!(shard.tick(), Ok(true));
            prop_assert_eq!(shard.active_run_count(), 0);
        }
        for i in 0..run_count {
            shard.enqueue(submit_command(i)?)?;
            prop_assert_eq!(shard.tick(), Ok(true));
        }
        let runs_before = shard.active_run_count();
        prop_assert_eq!(runs_before, run_count);
        let pool_before = shard.frame_pool_metrics();
        let submitted_before = shard.counters().snapshot().runs_submitted;
        let tickets_before = shard.pending_action_clone();
        prop_assert_eq!(tickets_before.len(), run_count);
        shard.enqueue(submit_command(dup_idx)?)?;
        prop_assert_eq!(shard.tick(), Err(RuntimeError::RunAlreadyExists));
        prop_assert_eq!(shard.command_queue_len(), 0);
        prop_assert_eq!(shard.frame_pool_metrics(), pool_before);
        prop_assert_eq!(shard.pending_action_clone(), tickets_before);
        prop_assert_eq!(shard.counters().snapshot().runs_submitted, submitted_before);
        let runs_after = shard.active_run_count();
        prop_assert_eq!(runs_after, runs_before,
            "rejection must not change active run count");
    }
}

#[test]
fn tick_on_empty_queue_returns_ok_true() -> TestCaseResult {
    let mut shard = Shard::new(new_shard_config(8))?;
    let result = shard.tick();
    prop_assert_eq!(
        result,
        Ok(true),
        "tick on empty queue should return Ok(true)"
    );
    Ok(())
}

#[test]
fn command_queue_len_zero_after_new_shard() -> TestCaseResult {
    let shard = Shard::new(new_shard_config(8))?;
    prop_assert_eq!(shard.command_queue_len(), 0);
    prop_assert!(!shard.is_queue_full());
    Ok(())
}

#[test]
fn enqueue_then_tick_consumes_command() -> TestCaseResult {
    let mut shard = Shard::new(new_shard_config(8))?;

    shard.enqueue(submit_command(1)?)?;
    prop_assert_eq!(shard.command_queue_len(), 1);

    let tick_result = shard.tick();
    prop_assert_eq!(tick_result, Ok(true));
    prop_assert_eq!(
        shard.command_queue_len(),
        0,
        "queue should be empty after tick consumes the command"
    );
    Ok(())
}
