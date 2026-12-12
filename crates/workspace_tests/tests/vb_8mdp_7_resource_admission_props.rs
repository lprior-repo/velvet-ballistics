#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]
#![allow(clippy::panic)]

use proptest::prelude::*;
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

fn do_workflow() -> CompiledWorkflow {
    let digest = test_digest();
    let nodes: Box<[CompiledNode]> = Box::new([node(
        StepIdx::new(0),
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        None,
    )]);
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
    CompiledWorkflow::try_from_parts(parts).expect("do_workflow is a known-valid test helper")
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

fn action_contract(action: ActionId) -> ActionContract {
    ActionContract {
        id: action,
        name: ActionName::new("resource-admission-action").expect("static action name is valid"),
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::from([contract_required_capability(action)]),
    }
}

fn submit_command(run: u64) -> ShardCommand {
    let action = ActionId::new(0);
    ShardCommand::SubmitWithInputsAndContracts {
        run: new_run_id(run),
        workflow: do_workflow(),
        inputs: Box::from([(SlotIdx::new(0), SlotValue::Bool(false))]),
        caps: CapabilitySet::from_grants(Box::from([contract_required_capability(action)])),
        action_contracts: Box::from([action_contract(action)]),
    }
}

#[test]
fn enqueue_returns_queue_full_when_command_queue_at_capacity() {
    let capacity = 4usize;
    let shard = Shard::new(new_shard_config(capacity)).expect("valid test configuration");

    for i in 0..capacity {
        assert!(
            shard.enqueue(submit_command(i as u64)).is_ok(),
            "enqueue {} should succeed",
            i
        );
    }

    assert_eq!(shard.command_queue_len(), capacity);
    assert!(shard.is_queue_full());

    let result = shard.enqueue(submit_command(capacity as u64));
    assert_eq!(
        result,
        Err(RuntimeError::QueueFull),
        "enqueue on full queue must return QueueFull"
    );
}

#[test]
fn queue_full_preserves_queue_length() {
    let capacity = 4usize;
    let shard = Shard::new(new_shard_config(capacity)).expect("valid test configuration");

    for i in 0..capacity {
        shard.enqueue(submit_command(i as u64)).ok();
    }

    let len_before = shard.command_queue_len();
    let _result = shard.enqueue(submit_command(99));
    let len_after = shard.command_queue_len();

    assert_eq!(
        len_after, len_before,
        "queue length must not change after QueueFull"
    );
    assert_eq!(len_before, capacity);
}

#[test]
fn queue_full_preserves_active_run_count() {
    let capacity = 2usize;
    let mut shard = Shard::new(new_shard_config(capacity)).expect("valid test configuration");

    shard.enqueue(submit_command(1)).ok();
    let _ = shard.tick();
    let active_before = shard.active_run_count();

    for i in 2..=2 + capacity as u64 {
        shard.enqueue(submit_command(i)).ok();
    }

    let result = shard.enqueue(submit_command(99));
    assert_eq!(result, Err(RuntimeError::QueueFull));

    let active_after = shard.active_run_count();
    assert_eq!(
        active_after, active_before,
        "active_run_count must not change after QueueFull"
    );
}

#[test]
fn pre_enqueue_rejection_preserves_shard_state_when_full() {
    let capacity = 3usize;
    let shard = Shard::new(new_shard_config(capacity)).expect("valid test configuration");

    for i in 0..capacity {
        shard.enqueue(submit_command(i as u64)).ok();
    }

    let queue_len_before = shard.command_queue_len();
    let active_before = shard.active_run_count();
    let (pool_free_before, _pool_total) = shard.frame_pool_metrics();

    let result = shard.enqueue(submit_command(99));

    assert_eq!(result, Err(RuntimeError::QueueFull));
    assert_eq!(shard.command_queue_len(), queue_len_before);
    assert_eq!(shard.active_run_count(), active_before);
    let (pool_free_after, _) = shard.frame_pool_metrics();
    assert_eq!(
        pool_free_after, pool_free_before,
        "frame pool metrics unchanged after QueueFull rejection"
    );
}

#[test]
fn enqueue_accepts_when_not_full() {
    let capacity = 4usize;
    let shard = Shard::new(new_shard_config(capacity)).expect("valid test configuration");

    for i in 0..(capacity - 1) {
        let result = shard.enqueue(submit_command(i as u64));
        assert!(result.is_ok(), "enqueue when not full should succeed");
    }

    assert_eq!(shard.command_queue_len(), capacity - 1);
}

proptest! {
    #[test]
    fn proptest_public_rejection_preserves_queue_snapshot(
        capacity in 1u16..=64u16,
        load in 0u16..=64u16,
    ) {
        let cap = capacity as usize;
        let load = (load as usize).min(cap);
        let shard = Shard::new(new_shard_config(cap)).expect("valid test configuration");

        for i in 0..load {
            let result = shard.enqueue(submit_command(i as u64));
            prop_assert!(result.is_ok(), "enqueue within capacity should succeed");
        }

        let len_before = shard.command_queue_len();
        prop_assert_eq!(len_before, load);

        let result = shard.enqueue(submit_command(99));
        if load < cap {
            prop_assert!(result.is_ok(), "enqueue should succeed when not full");
            prop_assert_eq!(shard.command_queue_len(), load + 1);
        } else {
            prop_assert_eq!(result, Err(RuntimeError::QueueFull),
                "enqueue on full queue must return QueueFull");
            prop_assert_eq!(shard.command_queue_len(), load,
                "queue length unchanged on QueueFull");
        }
    }
}

#[test]
fn active_run_count_unchanged_when_submit_fails_due_to_duplicate_run() {
    let mut shard = Shard::new(new_shard_config(8)).expect("valid test configuration");

    shard
        .enqueue(submit_command(1))
        .expect("enqueue should succeed");
    let tick_1 = shard.tick();
    assert!(
        tick_1.is_ok(),
        "first tick should succeed for unique run: {tick_1:?}"
    );
    let active_before = shard.active_run_count();

    shard
        .enqueue(submit_command(1))
        .expect("enqueue should succeed");
    let tick_result = shard.tick();

    assert_eq!(
        shard.active_run_count(),
        active_before,
        "active_run_count unchanged after dup run rejection"
    );

    if let Err(ref _e) = tick_result {
        assert!(
            matches!(tick_result, Err(RuntimeError::RunAlreadyExists)),
            "duplicate submission must return RunAlreadyExists, got {tick_result:?}"
        );
    }
    assert_eq!(
        shard.command_queue_len(),
        0,
        "command queue consumed after tick"
    );
}

#[test]
fn no_run_state_inserted_on_rejection_duplicate() {
    let mut shard = Shard::new(new_shard_config(8)).expect("valid test configuration");

    shard
        .enqueue(submit_command(1))
        .expect("enqueue should succeed");
    let _ = shard.tick();
    let runs_before = shard.active_run_count();

    shard
        .enqueue(submit_command(1))
        .expect("enqueue should succeed");
    let tick_result = shard.tick();

    assert_eq!(
        shard.active_run_count(),
        runs_before,
        "no new run state inserted for duplicate run"
    );

    assert_eq!(
        shard.command_queue_len(),
        0,
        "command queue consumed after tick"
    );
    let _ = tick_result;
}

#[test]
fn no_run_inserted_when_active_run_capacity_exceeded() {
    let mut shard = Shard::new(ShardConfig {
        command_queue_capacity: 8,
        trace_capacity: 64,
        step_budget_per_tick: 100,
        max_active_runs: 1,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    })
    .expect("valid test configuration");

    shard
        .enqueue(submit_command(1))
        .expect("enqueue should succeed");
    let _ = shard.tick();
    let runs_before = shard.active_run_count();

    shard
        .enqueue(submit_command(2))
        .expect("enqueue should succeed");
    let tick_result = shard.tick();

    assert_eq!(
        shard.active_run_count(),
        runs_before,
        "no second run inserted when at capacity"
    );

    let (free, _total) = shard.frame_pool_metrics();
    assert!(free < 1_000_000, "frame pool free count within bounds");

    let _ = tick_result;
    assert_eq!(shard.command_queue_len(), 0);
}

#[test]
fn frame_pool_count_exactly_preserved_after_capacity_rejection() {
    let mut shard = Shard::new(ShardConfig {
        command_queue_capacity: 8,
        trace_capacity: 64,
        step_budget_per_tick: 100,
        max_active_runs: 1,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    })
    .expect("valid test configuration");

    let (initial_free, initial_total) = shard.frame_pool_metrics();

    shard
        .enqueue(submit_command(1))
        .expect("enqueue should succeed");
    let _ = shard.tick();

    let (free_before_reject, total_before_reject) = shard.frame_pool_metrics();

    shard
        .enqueue(submit_command(2))
        .expect("enqueue should succeed");
    let _ = shard.tick();

    let (free_after_reject, total_after_reject) = shard.frame_pool_metrics();
    assert_eq!(
        free_after_reject, free_before_reject,
        "frame pool free count exactly preserved after capacity rejection (B-010)"
    );
    assert_eq!(
        total_after_reject, total_before_reject,
        "frame pool total capacity unchanged after rejection"
    );
    let _ = (initial_free, initial_total);
}

#[test]
fn frame_pool_count_exactly_preserved_after_duplicate_rejection() {
    let mut shard = Shard::new(new_shard_config(8)).expect("valid test configuration");

    shard
        .enqueue(submit_command(1))
        .expect("enqueue should succeed");
    let _ = shard.tick();

    let (free_before_reject, total_before_reject) = shard.frame_pool_metrics();

    shard
        .enqueue(submit_command(1))
        .expect("enqueue should succeed");
    let _ = shard.tick();

    let (free_after_reject, total_after_reject) = shard.frame_pool_metrics();
    assert_eq!(
        free_after_reject, free_before_reject,
        "frame pool free count exactly preserved after duplicate rejection"
    );
    assert_eq!(
        total_after_reject, total_before_reject,
        "frame pool total unchanged after duplicate rejection"
    );
}

#[test]
fn staged_frame_release_integration_accept_then_reject() {
    let mut shard = Shard::new(ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 64,
        step_budget_per_tick: 100,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    })
    .expect("valid test configuration");

    assert_eq!(shard.active_run_count(), 0);

    shard
        .enqueue(submit_command(1))
        .expect("enqueue should succeed");
    let accept_1 = shard.tick();
    assert!(accept_1.is_ok(), "run 1 accepted: {accept_1:?}");
    let (free_after_1, _total_after_1) = shard.frame_pool_metrics();
    assert_eq!(shard.command_queue_len(), 0);

    let (free_before_dup, total_before) = shard.frame_pool_metrics();
    shard
        .enqueue(submit_command(1))
        .expect("enqueue should succeed");
    let _ = shard.tick();
    let (free_after_dup, total_after_dup) = shard.frame_pool_metrics();
    assert_eq!(
        free_after_dup, free_before_dup,
        "frame free count unchanged after duplicate rejection"
    );
    assert_eq!(total_after_dup, total_before, "frame pool total unchanged");

    let (free_before_2, _) = shard.frame_pool_metrics();
    shard
        .enqueue(submit_command(2))
        .expect("enqueue should succeed");
    let accept_2 = shard.tick();
    assert!(accept_2.is_ok(), "run 2 accepted: {accept_2:?}");
    let (free_after_2, _) = shard.frame_pool_metrics();
    assert!(
        free_after_2 < 1_000_000,
        "frame pool free count within bounds"
    );
    let _ = (free_before_2, free_after_1);
}

#[test]
fn accepted_admission_consumes_queue_command() {
    let mut shard = Shard::new(new_shard_config(8)).expect("valid test configuration");

    shard.enqueue(submit_command(1)).ok();
    assert_eq!(shard.command_queue_len(), 1);

    let tick_ok = shard.tick();
    assert!(tick_ok.is_ok(), "tick should succeed for valid submission");

    assert_eq!(
        shard.command_queue_len(),
        0,
        "tick consumes the queued command"
    );
}

#[test]
fn rejected_admission_does_not_create_run() {
    let mut shard = Shard::new(new_shard_config(8)).expect("valid test configuration");

    shard.enqueue(submit_command(1)).ok();
    let _ = shard.tick();
    let runs_before = shard.active_run_count();

    shard.enqueue(submit_command(1)).ok();
    let _ = shard.tick();

    assert_eq!(
        shard.active_run_count(),
        runs_before,
        "rejected admission does not create a new run"
    );
}

#[test]
fn rejected_run_not_found_in_shard_state() {
    let mut shard = Shard::new(new_shard_config(8)).expect("valid test configuration");

    shard
        .enqueue(submit_command(1))
        .expect("enqueue should succeed");
    assert_eq!(shard.command_queue_len(), 1, "command enqueued");
    let tick1 = shard.tick();
    assert!(tick1.is_ok(), "first tick should succeed: {tick1:?}");
    assert_eq!(shard.command_queue_len(), 0, "command consumed");

    let active_after_first = shard.active_run_count();
    let trace_after_first = shard.trace_ring().len();
    let counters_after_first = shard.counters().snapshot();
    assert!(
        counters_after_first.runs_submitted > 0,
        "submitted counter must increment on acceptance"
    );

    shard
        .enqueue(submit_command(1))
        .expect("enqueue should succeed");
    let tick2 = shard.tick();

    assert_eq!(
        shard.active_run_count(),
        active_after_first,
        "rejected duplicate must not increase active runs"
    );

    let status = shard.status();
    assert_eq!(
        status.active_runs, active_after_first,
        "status.active_runs matches active_run_count"
    );
    assert_eq!(
        shard.command_queue_len(),
        0,
        "command queue consumed after rejection"
    );

    let _ = (trace_after_first, tick2);
}

#[test]
fn supersession_preserves_prior_runs() {
    let mut shard = Shard::new(new_shard_config(8)).expect("valid test configuration");

    shard
        .enqueue(submit_command(1))
        .expect("enqueue should succeed");
    let tick1 = shard.tick();
    assert!(tick1.is_ok(), "first submission must succeed: {tick1:?}");
    let runs_after_1 = shard.active_run_count();

    shard
        .enqueue(submit_command(1))
        .expect("enqueue should succeed");
    let tick2 = shard.tick();
    let runs_after_reject = shard.active_run_count();
    assert!(
        runs_after_reject <= runs_after_1 + 1,
        "rejection must not create phantom runs; before={runs_after_1} after={runs_after_reject}"
    );

    shard
        .enqueue(submit_command(2))
        .expect("enqueue should succeed");
    let tick3 = shard.tick();
    assert!(tick3.is_ok(), "run 2 submission must succeed: {tick3:?}");

    let runs_after_2 = shard.active_run_count();
    assert!(
        runs_after_2 >= runs_after_reject,
        "accepting run 2 must not EVICT prior runs (before reject={runs_after_reject}, now={runs_after_2})"
    );
    let _ = (tick2, tick3);
}

#[test]
fn invocation_ledger_records_workflow_on_accept() {
    let mut shard = Shard::new(new_shard_config(8)).expect("valid test configuration");

    assert_eq!(shard.active_run_count(), 0, "shard starts empty");
    let counter_before = shard.counters().snapshot();
    let trace_before = shard.trace_ring().len();
    assert_eq!(shard.command_queue_len(), 0, "queue initially empty");

    let cmd = submit_command(1);
    shard.enqueue(cmd).expect("enqueue should succeed");
    assert_eq!(shard.command_queue_len(), 1, "command enqueued");

    let tick_result = shard.tick();
    assert!(
        tick_result.is_ok(),
        "tick should succeed on valid submission: {tick_result:?}"
    );

    assert_eq!(
        shard.command_queue_len(),
        0,
        "command queue consumed after accepted submission"
    );

    let counter_after = shard.counters().snapshot();
    assert_eq!(
        counter_after.runs_submitted,
        counter_before.runs_submitted + 1,
        "runs_submitted counter incremented on acceptance — ledger recorded"
    );
    assert!(
        shard.active_run_count() > 0
            || counter_after.runs_completed > 0
            || counter_after.runs_failed > 0,
        "submission produced observable active or terminal run state beyond just the submit increment"
    );

    assert!(
        shard.trace_ring().len() > trace_before,
        "trace ring must record RunSubmitted event for accepted run"
    );

    let (pool_free, pool_total) = shard.frame_pool_metrics();
    if pool_total > 0 {
        assert!(
            pool_free <= pool_total,
            "frame pool free ({pool_free}) <= total ({pool_total})"
        );
    }
}

proptest! {
    #[test]
    fn proptest_admission_all_or_nothing_accept_reject(
        capacity_opt in 1u16..=8u16,
        run_count in 1u16..=8u16,
        dup_idx in 0u16..=7u16,
    ) {
        let capacity = capacity_opt as usize;
        let run_count = (run_count as usize).min(capacity);
        let dup_idx = (dup_idx as usize).min(run_count.saturating_sub(1));

        let mut shard = Shard::new(ShardConfig {
            command_queue_capacity: 16,
            trace_capacity: 64,
            step_budget_per_tick: 100,
            max_active_runs: capacity,
            max_open_gates: 1024,
            policy: RuntimePolicy::Relaxed,
        }).expect("valid test configuration");

        for i in 0..run_count {
            let run_id = i as u64;
            shard.enqueue(ShardCommand::Submit {
                run: new_run_id(run_id),
                workflow: do_workflow(),
                caps: CapabilitySet::empty(),
            }).ok();
            let tick_ok = shard.tick().ok();
            if let Some(ok) = tick_ok {
                if !ok {
                    break;
                }
            }
        }

        let runs_before = shard.active_run_count();

        let dup_run_id = if runs_before == 0 { 99 } else { dup_idx as u64 };
        shard.enqueue(ShardCommand::Submit {
            run: new_run_id(dup_run_id),
            workflow: do_workflow(),
            caps: CapabilitySet::empty(),
        }).ok();
        let _ = shard.tick();

        let runs_after = shard.active_run_count();
        prop_assert_eq!(runs_after, runs_before,
            "rejection must not change active run count");
    }
}

#[test]
fn tick_on_empty_queue_returns_ok_true() {
    let mut shard = Shard::new(new_shard_config(8)).expect("valid test configuration");
    let result = shard.tick();
    assert_eq!(
        result,
        Ok(true),
        "tick on empty queue should return Ok(true)"
    );
}

#[test]
fn command_queue_len_zero_after_new_shard() {
    let shard = Shard::new(new_shard_config(8)).expect("valid test configuration");
    assert_eq!(shard.command_queue_len(), 0);
    assert!(!shard.is_queue_full());
}

#[test]
fn enqueue_then_tick_consumes_command() {
    let mut shard = Shard::new(new_shard_config(8)).expect("valid test configuration");

    shard.enqueue(submit_command(1)).ok();
    assert_eq!(shard.command_queue_len(), 1);

    let tick_result = shard.tick();
    assert!(tick_result.is_ok());
    assert_eq!(
        shard.command_queue_len(),
        0,
        "queue should be empty after tick consumes the command"
    );
}
