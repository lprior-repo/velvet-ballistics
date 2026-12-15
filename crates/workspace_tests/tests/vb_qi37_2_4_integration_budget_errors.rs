#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use vb_core::workflow::node;
use vb_core::{
    budget::{BoundednessPolicy, BudgetError, WholeWorkflowBudget},
    ids::{ActionId, SlotIdx, StepIdx},
    workflow::{
        CompiledNode, CompiledNodeKind, ResourceContract, SecretResultPolicy, WorkflowError,
    },
};

#[path = "vb_qi37_2_4_integration_budget_errors/depth_fixtures_tests.rs"]
mod depth_fixtures_tests;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn u16_add(a: u16, b: u16) -> TestResult<u16> {
    a.checked_add(b).ok_or_else(|| "u16 add overflow".into())
}

fn u16_sub(a: u16, b: u16) -> TestResult<u16> {
    a.checked_sub(b).ok_or_else(|| "u16 sub overflow".into())
}

fn test_contract(max_steps: u16, max_slots: u16) -> ResourceContract {
    ResourceContract {
        max_steps,
        max_slots,
        max_constants: 1,
        max_accessors: 0,
        max_expressions: 0,
        max_expr_stack: 0,
        max_step_budget_per_tick: 1000,
        max_transitions_per_tick: 1000,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        max_blob_bytes: 1024,
        max_ipc_payload_bytes: 1024,
        max_retry_attempts: 3,
        max_fanout: 64,
        max_collect_items: u32::MAX,
        max_queue_depth: 100,
        max_journal_batch_bytes: 1024,
        allows_secret_results: SecretResultPolicy::Deny,
    }
}

fn tight_policy(
    max_total_steps: u64,
    max_total_slots: u64,
    max_fanout: u16,
    max_nesting_depth: u16,
) -> BoundednessPolicy {
    BoundednessPolicy {
        max_total_steps,
        max_total_slots,
        max_fanout,
        max_nesting_depth,
        absolute_max_action_tickets: 100_000,
        absolute_max_parallel: 256,
        absolute_max_run_time_seconds: 2_592_000,
        absolute_max_result_bytes: 262_144,
        absolute_max_steps_executable: 1_000_000,
        absolute_max_timer_entries: 1_000_000,
        absolute_max_trace_events: 1_000_000,
        absolute_max_journal_batch_bytes: 1_048_576,
        absolute_max_queue_depth: 1_024,
        absolute_max_ipc_payload_bytes: 1_048_576,
        absolute_max_blob_bytes: 16_777_216,
        absolute_max_input_bytes: 1_048_576,
        absolute_max_open_gates: u32::MAX,
        absolute_max_signal_subscriptions: u32::MAX,
        absolute_max_incident_emissions: u64::MAX,
        absolute_max_transitions: u64::MAX,
        absolute_max_journal_bytes_total: u64::MAX,
        absolute_max_value_store_entries: u64::MAX,
        absolute_max_cost_units: u64::MAX,
    }
}

fn build_linear_workflow(node_count: u16) -> TestResult<(Vec<CompiledNode>, StepIdx)> {
    let mut nodes: Vec<CompiledNode> = Vec::with_capacity(usize::from(node_count));
    let last_idx = node_count.checked_sub(1);

    for i in 0..node_count {
        let is_last = last_idx.is_some_and(|last| i == last);
        let next = if is_last {
            None
        } else {
            Some(StepIdx::new(u16_add(i, 1)?))
        };

        nodes.push(node(
            StepIdx::new(i),
            if is_last {
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                }
            } else {
                CompiledNodeKind::Nop
            },
            None,
            next,
        ));
    }

    Ok((nodes, StepIdx::new(0)))
}

fn build_collect_workflow(
    limit: u32,
    body_node_count: u16,
) -> TestResult<(Vec<CompiledNode>, StepIdx)> {
    let body_end = u16_add(1, body_node_count)?;
    let collect_done = u16_add(body_end, 1)?;

    let mut nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::CollectStart {
            source: SlotIdx::new(0),
            limit: limit.into(),
            page_size: 1,
            body: StepIdx::new(1),
            done: StepIdx::new(collect_done),
        },
        None,
        None,
    )];

    for i in 1..=body_node_count {
        let next = if i < body_node_count {
            Some(StepIdx::new(u16_add(i, 1)?))
        } else {
            None
        };
        nodes.push(node(StepIdx::new(i), CompiledNodeKind::Nop, None, next));
    }

    nodes.push(node(
        StepIdx::new(collect_done),
        CompiledNodeKind::CollectFinish {
            collector_slot: SlotIdx::new(1),
        },
        None,
        None,
    ));

    let finish_idx = u16_add(collect_done, 1)?;
    nodes.push(node(
        StepIdx::new(finish_idx),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    ));

    Ok((nodes, StepIdx::new(0)))
}

fn build_repeat_workflow(
    max_attempts: u16,
    body_node_count: u16,
) -> TestResult<(Vec<CompiledNode>, StepIdx)> {
    let body_end = u16_add(1, body_node_count)?;
    let repeat_done = u16_add(body_end, 1)?;

    let mut nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::RepeatStart {
            max_attempts: max_attempts.into(),
            body: StepIdx::new(1),
            done: StepIdx::new(repeat_done),
        },
        None,
        None,
    )];

    for i in 1..=body_node_count {
        let next = if i < body_node_count {
            Some(StepIdx::new(u16_add(i, 1)?))
        } else {
            None
        };
        nodes.push(node(StepIdx::new(i), CompiledNodeKind::Nop, None, next));
    }

    nodes.push(node(
        StepIdx::new(repeat_done),
        CompiledNodeKind::RepeatFinish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    ));

    let finish_idx = u16_add(repeat_done, 1)?;
    nodes.push(node(
        StepIdx::new(finish_idx),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    ));

    Ok((nodes, StepIdx::new(0)))
}

fn build_together_workflow(branch_count: u16) -> TestResult<(Vec<CompiledNode>, StepIdx)> {
    let mut nodes = Vec::new();
    let join_idx = u16_add(branch_count, 1)?;

    nodes.push(node(
        StepIdx::new(0),
        CompiledNodeKind::TogetherStart {
            branches: (1u16..=branch_count)
                .map(StepIdx::new)
                .collect::<Vec<_>>()
                .into_boxed_slice(),
            join: StepIdx::new(join_idx),
        },
        None,
        None,
    ));

    for i in 1..=branch_count {
        nodes.push(node(StepIdx::new(i), CompiledNodeKind::Nop, None, None));
    }

    nodes.push(node(
        StepIdx::new(join_idx),
        CompiledNodeKind::TogetherJoin {
            branch_count: branch_count.into(),
            accumulator: SlotIdx::new(0),
        },
        None,
        None,
    ));

    let finish_idx = u16_add(join_idx, 1)?;
    nodes.push(node(
        StepIdx::new(finish_idx),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    ));

    Ok((nodes, StepIdx::new(0)))
}

fn build_workflow_with_do_nodes(do_count: u16) -> TestResult<(Vec<CompiledNode>, StepIdx)> {
    let cap = usize::from(do_count)
        .checked_add(2)
        .ok_or("capacity overflow")?;
    let mut nodes: Vec<CompiledNode> = Vec::with_capacity(cap);

    nodes.push(node(
        StepIdx::new(0),
        CompiledNodeKind::Nop,
        None,
        Some(StepIdx::new(1)),
    ));

    let last_i = do_count.checked_sub(1);

    for i in 0..do_count {
        let step_idx = u16_add(1, i)?;
        let next = if last_i.is_some_and(|last| i < last) {
            Some(StepIdx::new(u16_add(2, i)?))
        } else {
            None
        };
        nodes.push(node(
            StepIdx::new(step_idx),
            CompiledNodeKind::Do {
                action: ActionId::new(i),
                input: SlotIdx::new(0),
            },
            None,
            next,
        ));
    }

    let finish_idx = u16_add(1, do_count)?;
    nodes.push(node(
        StepIdx::new(finish_idx),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    ));

    Ok((nodes, StepIdx::new(0)))
}

#[test]
fn integration_policy_returns_total_slots_exceeded_when_slots_cross_limit() -> TestResult {
    let node_count: u16 = 10;
    let (nodes, entry) = build_linear_workflow(node_count)?;

    let contract = ResourceContract {
        max_steps: u16_add(node_count, 10)?,
        max_slots: 1000,
        max_constants: 1,
        max_accessors: 0,
        max_expressions: 0,
        max_expr_stack: 0,
        max_step_budget_per_tick: 1000,
        max_transitions_per_tick: 1000,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        max_blob_bytes: 1024,
        max_ipc_payload_bytes: 1024,
        max_retry_attempts: 3,
        max_fanout: 64,
        max_collect_items: u32::MAX,
        max_queue_depth: 100,
        max_journal_batch_bytes: 1024,
        allows_secret_results: SecretResultPolicy::Deny,
    };

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = tight_policy(1_000_000, 500, 64, 8);

    let result = policy.validate(&budget);

    match result {
        Err(BudgetError::TotalSlotsExceeded { actual, limit }) => {
            try_assert_eq!(
                actual,
                1000,
                "actual slots should be 1000 (from contract.max_slots)"
            )?;
            try_assert_eq!(limit, 500, "limit should be 500")?;
        }
        other => {
            return Err(format!(
                "Expected TotalSlotsExceeded {{ actual: 1000, limit: 500 }}, got {:?}",
                other
            )
            .into());
        }
    }
    Ok(())
}

#[test]
fn integration_policy_returns_nesting_depth_exceeded_when_depth_crosses_limit()
-> Result<(), Box<dyn std::error::Error>> {
    depth_fixtures_tests::assert_depth_case(10, 5)?;
    Ok(())
}

#[test]
fn integration_policy_returns_parallel_exceeded_when_parallel_crosses_limit() -> TestResult {
    let branch_count: u16 = 300;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 10)?, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = BoundednessPolicy {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 500,
        max_nesting_depth: 8,
        absolute_max_action_tickets: 100_000,
        absolute_max_parallel: 100,
        absolute_max_run_time_seconds: 2_592_000,
        absolute_max_result_bytes: 262_144,
        absolute_max_steps_executable: 1_000_000,
        absolute_max_timer_entries: 1_000_000,
        absolute_max_trace_events: 1_000_000,
        absolute_max_journal_batch_bytes: 1_048_576,
        absolute_max_queue_depth: 1_024,
        absolute_max_ipc_payload_bytes: 1_048_576,
        absolute_max_blob_bytes: 16_777_216,
        absolute_max_input_bytes: 1_048_576,
        absolute_max_open_gates: u32::MAX,
        absolute_max_signal_subscriptions: u32::MAX,
        absolute_max_incident_emissions: u64::MAX,
        absolute_max_transitions: u64::MAX,
        absolute_max_journal_bytes_total: u64::MAX,
        absolute_max_value_store_entries: u64::MAX,
        absolute_max_cost_units: u64::MAX,
    };

    let result = policy.validate(&budget);

    match result {
        Err(BudgetError::ParallelExceeded { actual, limit }) => {
            try_assert_eq!(
                actual,
                branch_count,
                "actual parallel should be {}",
                branch_count
            )?;
            try_assert_eq!(limit, 100, "limit should be 100")?;
        }
        other => return Err(format!("Expected ParallelExceeded, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn integration_policy_returns_action_tickets_exceeded_when_action_tickets_cross_limit() -> TestResult
{
    let do_count: u16 = 100;
    let (nodes, entry) = build_workflow_with_do_nodes(do_count)?;

    let contract = test_contract(u16_add(do_count, 10)?, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = BoundednessPolicy {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 64,
        max_nesting_depth: 8,
        absolute_max_action_tickets: 50,
        absolute_max_parallel: 256,
        absolute_max_run_time_seconds: 2_592_000,
        absolute_max_result_bytes: 262_144,
        absolute_max_steps_executable: 1_000_000,
        absolute_max_timer_entries: 1_000_000,
        absolute_max_trace_events: 1_000_000,
        absolute_max_journal_batch_bytes: 1_048_576,
        absolute_max_queue_depth: 1_024,
        absolute_max_ipc_payload_bytes: 1_048_576,
        absolute_max_blob_bytes: 16_777_216,
        absolute_max_input_bytes: 1_048_576,
        absolute_max_open_gates: u32::MAX,
        absolute_max_signal_subscriptions: u32::MAX,
        absolute_max_incident_emissions: u64::MAX,
        absolute_max_transitions: u64::MAX,
        absolute_max_journal_bytes_total: u64::MAX,
        absolute_max_value_store_entries: u64::MAX,
        absolute_max_cost_units: u64::MAX,
    };

    let result = policy.validate(&budget);

    match result {
        Err(BudgetError::ActionTicketsExceeded { actual, limit }) => {
            ensure!(
                actual >= 50,
                "actual action tickets {} should be at least 50",
                actual
            )?;
            try_assert_eq!(limit, 50, "limit should be 50")?;
        }
        Ok(()) => {
            return Err(
                "ActionTicketsExceeded expected but validation passed. Do nodes should increment max_action_tickets."
                    .into(),
            );
        }
        other => return Err(format!("Expected ActionTicketsExceeded, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn integration_policy_returns_runtime_exceeded_when_runtime_crosses_limit() -> TestResult {
    let (nodes, entry) = build_linear_workflow(10)?;

    let contract = ResourceContract {
        max_steps: 20,
        max_slots: 10,
        max_constants: 1,
        max_accessors: 0,
        max_expressions: 0,
        max_expr_stack: 0,
        max_step_budget_per_tick: 1000,
        max_transitions_per_tick: 1000,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        max_blob_bytes: 1024,
        max_ipc_payload_bytes: 1024,
        max_retry_attempts: 3,
        max_fanout: 64,
        max_collect_items: u32::MAX,
        max_queue_depth: 100,
        max_journal_batch_bytes: 1024,
        allows_secret_results: SecretResultPolicy::Deny,
    };

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = BoundednessPolicy {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 64,
        max_nesting_depth: 8,
        absolute_max_action_tickets: 100_000,
        absolute_max_parallel: 256,
        absolute_max_run_time_seconds: 1,
        absolute_max_result_bytes: 262_144,
        absolute_max_steps_executable: 1_000_000,
        absolute_max_timer_entries: 1_000_000,
        absolute_max_trace_events: 1_000_000,
        absolute_max_journal_batch_bytes: 1_048_576,
        absolute_max_queue_depth: 1_024,
        absolute_max_ipc_payload_bytes: 1_048_576,
        absolute_max_blob_bytes: 16_777_216,
        absolute_max_input_bytes: 1_048_576,
        absolute_max_open_gates: u32::MAX,
        absolute_max_signal_subscriptions: u32::MAX,
        absolute_max_incident_emissions: u64::MAX,
        absolute_max_transitions: u64::MAX,
        absolute_max_journal_bytes_total: u64::MAX,
        absolute_max_value_store_entries: u64::MAX,
        absolute_max_cost_units: u64::MAX,
    };

    let result = policy.validate(&budget);

    match result {
        Err(BudgetError::RunTimeExceeded { actual, limit }) => {
            try_assert_eq!(
                actual,
                BoundednessPolicy::DEFAULT.absolute_max_run_time_seconds
            )?;
            try_assert_eq!(limit, 1, "limit should be 1")?;
        }
        Ok(()) => {
            return Err(
                "the bounded profile lifetime must exceed the one-second test policy".into(),
            );
        }
        other => return Err(format!("Expected RunTimeExceeded, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn integration_policy_returns_result_bytes_exceeded_when_result_bytes_cross_limit() -> TestResult {
    let (nodes, entry) = build_linear_workflow(10)?;

    let contract = ResourceContract {
        max_steps: 20,
        max_slots: 10,
        max_constants: 1,
        max_accessors: 0,
        max_expressions: 0,
        max_expr_stack: 0,
        max_step_budget_per_tick: 1000,
        max_transitions_per_tick: 1000,
        max_input_bytes: 1024,
        max_output_bytes: 1_000_000,
        max_blob_bytes: 1024,
        max_ipc_payload_bytes: 1024,
        max_retry_attempts: 3,
        max_fanout: 64,
        max_collect_items: u32::MAX,
        max_queue_depth: 100,
        max_journal_batch_bytes: 1024,
        allows_secret_results: SecretResultPolicy::Deny,
    };

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = BoundednessPolicy {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 64,
        max_nesting_depth: 8,
        absolute_max_action_tickets: 100_000,
        absolute_max_parallel: 256,
        absolute_max_run_time_seconds: 2_592_000,
        absolute_max_result_bytes: 100,
        absolute_max_steps_executable: 1_000_000,
        absolute_max_timer_entries: 1_000_000,
        absolute_max_trace_events: 1_000_000,
        absolute_max_journal_batch_bytes: 1_048_576,
        absolute_max_queue_depth: 1_024,
        absolute_max_ipc_payload_bytes: 1_048_576,
        absolute_max_blob_bytes: 16_777_216,
        absolute_max_input_bytes: 1_048_576,
        absolute_max_open_gates: u32::MAX,
        absolute_max_signal_subscriptions: u32::MAX,
        absolute_max_incident_emissions: u64::MAX,
        absolute_max_transitions: u64::MAX,
        absolute_max_journal_bytes_total: u64::MAX,
        absolute_max_value_store_entries: u64::MAX,
        absolute_max_cost_units: u64::MAX,
    };

    let result = policy.validate(&budget);

    match result {
        Err(BudgetError::ResultBytesExceeded { actual, limit }) => {
            try_assert_eq!(actual, 1_000_000, "actual result bytes should be 1_000_000")?;
            try_assert_eq!(limit, 100, "limit should be 100")?;
        }
        other => return Err(format!("Expected ResultBytesExceeded, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn integration_policy_returns_steps_executable_exceeded_when_executable_steps_cross_limit()
-> TestResult {
    let node_count: u16 = 500;
    let (nodes, entry) = build_linear_workflow(node_count)?;

    let contract = test_contract(u16_add(node_count, 10)?, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = BoundednessPolicy {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 64,
        max_nesting_depth: 8,
        absolute_max_action_tickets: 100_000,
        absolute_max_parallel: 256,
        absolute_max_run_time_seconds: 2_592_000,
        absolute_max_result_bytes: 262_144,
        absolute_max_steps_executable: 100,
        absolute_max_timer_entries: 1_000_000,
        absolute_max_trace_events: 1_000_000,
        absolute_max_journal_batch_bytes: 1_048_576,
        absolute_max_queue_depth: 1_024,
        absolute_max_ipc_payload_bytes: 1_048_576,
        absolute_max_blob_bytes: 16_777_216,
        absolute_max_input_bytes: 1_048_576,
        absolute_max_open_gates: u32::MAX,
        absolute_max_signal_subscriptions: u32::MAX,
        absolute_max_incident_emissions: u64::MAX,
        absolute_max_transitions: u64::MAX,
        absolute_max_journal_bytes_total: u64::MAX,
        absolute_max_value_store_entries: u64::MAX,
        absolute_max_cost_units: u64::MAX,
    };

    let result = policy.validate(&budget);

    match result {
        Err(BudgetError::StepsExecutableExceeded { actual, limit }) => {
            try_assert_eq!(
                actual,
                WholeWorkflowBudget::MAX_STEPS_EXECUTABLE,
                "derived steps executable budget is the fixed ceiling"
            )?;
            try_assert_eq!(limit, 100, "limit should be 100")?;
        }
        other => return Err(format!("Expected StepsExecutableExceeded, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn integration_budget_returns_total_steps_exceeded_when_steps_cross_limit() -> TestResult {
    let node_count: u16 = 500;
    let (nodes, entry) = build_linear_workflow(node_count)?;

    let contract = test_contract(u16_add(node_count, 10)?, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = tight_policy(100, 65_535, 64, 8);

    let result = policy.validate(&budget);

    match result {
        Err(BudgetError::TotalStepsExceeded { actual, limit }) => {
            try_assert_eq!(
                actual,
                u64::from(node_count),
                "actual steps should be {}",
                node_count
            )?;
            try_assert_eq!(limit, 100, "limit should be 100")?;
        }
        other => return Err(format!("Expected TotalStepsExceeded, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn integration_budget_returns_fanout_exceeded_when_fanout_crosses_limit() -> TestResult {
    let branch_count: u16 = 100;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 10)?, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = tight_policy(1_000_000, 65_535, 50, 8);

    let result = policy.validate(&budget);

    match result {
        Err(BudgetError::FanoutExceeded { actual, limit }) => {
            try_assert_eq!(
                actual,
                branch_count,
                "actual fanout should be {}",
                branch_count
            )?;
            try_assert_eq!(limit, 50, "limit should be 50")?;
        }
        other => return Err(format!("Expected FanoutExceeded, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn integration_collect_overflow_returns_total_steps_exceeded() -> TestResult {
    let limit: u32 = 60_000;
    let body_count: u16 = 10;
    let (nodes, entry) = build_collect_workflow(limit, body_count)?;

    let contract = test_contract(60_000, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract);

    if let Ok(budget) = budget {
        let policy = tight_policy(500_000, 65_535, 64, 8);
        let result = policy.validate(&budget);
        match result {
            Err(BudgetError::TotalStepsExceeded { actual, limit }) => {
                ensure!(
                    actual > 500_000,
                    "actual steps {} should exceed limit 500_000",
                    actual
                )?;
                try_assert_eq!(limit, 500_000)?;
            }
            other => {
                return Err(
                    format!("Expected TotalStepsExceeded from policy, got {:?}", other).into(),
                );
            }
        }
    }
    Ok(())
}

#[test]
fn integration_repeat_overflow_returns_total_steps_exceeded() -> TestResult {
    let max_attempts: u16 = 50_000;
    let body_count: u16 = 10;
    let (nodes, entry) = build_repeat_workflow(max_attempts, body_count)?;

    let contract = test_contract(60_000, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract);

    if let Ok(budget) = budget {
        let policy = tight_policy(500_000, 65_535, 64, 8);
        let result = policy.validate(&budget);
        match result {
            Err(BudgetError::TotalStepsExceeded { actual, limit }) => {
                ensure!(
                    actual > 500_000,
                    "actual steps {} should exceed limit 500_000",
                    actual
                )?;
                try_assert_eq!(limit, 500_000)?;
            }
            other => {
                return Err(
                    format!("Expected TotalStepsExceeded from policy, got {:?}", other).into(),
                );
            }
        }
    }
    Ok(())
}

#[test]
fn integration_together_overflow_returns_fanout_exceeded() -> TestResult {
    let branch_count: u16 = 500;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 10)?, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = tight_policy(1_000_000, 65_535, 100, 8);

    let result = policy.validate(&budget);

    match result {
        Err(BudgetError::FanoutExceeded { actual, limit }) => {
            try_assert_eq!(
                actual,
                branch_count,
                "actual fanout should be {}",
                branch_count
            )?;
            try_assert_eq!(limit, 100, "limit should be 100")?;
        }
        other => return Err(format!("Expected FanoutExceeded, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn integration_nested_loops_returns_nesting_depth_exceeded()
-> Result<(), Box<dyn std::error::Error>> {
    depth_fixtures_tests::assert_depth_case(10, 5)?;
    Ok(())
}

#[test]
fn integration_action_together_parallel_exceeded() -> TestResult {
    let branch_count: u16 = 300;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 10)?, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = BoundednessPolicy {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 500,
        max_nesting_depth: 8,
        absolute_max_action_tickets: 100_000,
        absolute_max_parallel: 100,
        absolute_max_run_time_seconds: 2_592_000,
        absolute_max_result_bytes: 262_144,
        absolute_max_steps_executable: 1_000_000,
        absolute_max_timer_entries: 1_000_000,
        absolute_max_trace_events: 1_000_000,
        absolute_max_journal_batch_bytes: 1_048_576,
        absolute_max_queue_depth: 1_024,
        absolute_max_ipc_payload_bytes: 1_048_576,
        absolute_max_blob_bytes: 16_777_216,
        absolute_max_input_bytes: 1_048_576,
        absolute_max_open_gates: u32::MAX,
        absolute_max_signal_subscriptions: u32::MAX,
        absolute_max_incident_emissions: u64::MAX,
        absolute_max_transitions: u64::MAX,
        absolute_max_journal_bytes_total: u64::MAX,
        absolute_max_value_store_entries: u64::MAX,
        absolute_max_cost_units: u64::MAX,
    };

    let result = policy.validate(&budget);

    match result {
        Err(BudgetError::ParallelExceeded { actual, limit }) => {
            try_assert_eq!(
                actual,
                branch_count,
                "actual parallel should be {}",
                branch_count
            )?;
            try_assert_eq!(limit, 100, "limit should be 100")?;
        }
        other => return Err(format!("Expected ParallelExceeded, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn integration_result_size_returns_result_bytes_exceeded() -> TestResult {
    let (nodes, entry) = build_linear_workflow(10)?;

    let contract = ResourceContract {
        max_steps: 20,
        max_slots: 10,
        max_constants: 1,
        max_accessors: 0,
        max_expressions: 0,
        max_expr_stack: 0,
        max_step_budget_per_tick: 1000,
        max_transitions_per_tick: 1000,
        max_input_bytes: 1024,
        max_output_bytes: 500_000,
        max_blob_bytes: 1024,
        max_ipc_payload_bytes: 1024,
        max_retry_attempts: 3,
        max_fanout: 64,
        max_collect_items: u32::MAX,
        max_queue_depth: 100,
        max_journal_batch_bytes: 1024,
        allows_secret_results: SecretResultPolicy::Deny,
    };

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = BoundednessPolicy {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 64,
        max_nesting_depth: 8,
        absolute_max_action_tickets: 100_000,
        absolute_max_parallel: 256,
        absolute_max_run_time_seconds: 2_592_000,
        absolute_max_result_bytes: 100_000,
        absolute_max_steps_executable: 1_000_000,
        absolute_max_timer_entries: 1_000_000,
        absolute_max_trace_events: 1_000_000,
        absolute_max_journal_batch_bytes: 1_048_576,
        absolute_max_queue_depth: 1_024,
        absolute_max_ipc_payload_bytes: 1_048_576,
        absolute_max_blob_bytes: 16_777_216,
        absolute_max_input_bytes: 1_048_576,
        absolute_max_open_gates: u32::MAX,
        absolute_max_signal_subscriptions: u32::MAX,
        absolute_max_incident_emissions: u64::MAX,
        absolute_max_transitions: u64::MAX,
        absolute_max_journal_bytes_total: u64::MAX,
        absolute_max_value_store_entries: u64::MAX,
        absolute_max_cost_units: u64::MAX,
    };

    let result = policy.validate(&budget);

    match result {
        Err(BudgetError::ResultBytesExceeded { actual, limit }) => {
            try_assert_eq!(actual, 500_000, "actual result bytes should be 500_000")?;
            try_assert_eq!(limit, 100_000, "limit should be 100_000")?;
        }
        other => return Err(format!("Expected ResultBytesExceeded, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn e2e_diagnostic_fields_exposed_in_rejection() -> TestResult {
    let branch_count: u16 = 200;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 10)?, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = tight_policy(1_000_000, 65_535, 64, 8);

    let result = policy.validate(&budget);

    match result {
        Err(err) => {
            let display = format!("{err}");
            let BudgetError::FanoutExceeded { actual, limit } = err else {
                return Err(format!("Expected FanoutExceeded, got Err({err:?})").into());
            };
            try_assert_eq!(
                actual,
                branch_count,
                "actual fanout should be {}",
                branch_count
            )?;
            try_assert_eq!(limit, 64, "limit should be 64")?;

            ensure!(
                display.contains("200") && display.contains("64"),
                "error display should contain actual and limit values"
            )?;
        }
        other => return Err(format!("Expected FanoutExceeded, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn e2e_workflow_error_budget_policy_exceeded_contains_detail() -> TestResult {
    let node_count: u16 = 500;
    let (nodes, entry) = build_linear_workflow(node_count)?;

    let contract = test_contract(u16_add(node_count, 10)?, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = tight_policy(100, 65_535, 64, 8);

    let Err(budget_error) = policy.validate(&budget) else {
        return Err("budget should exceed policy".into());
    };

    let display = format!("{}", budget_error);
    ensure!(
        display.contains("total steps"),
        "error display should mention 'total steps'"
    )?;

    Ok(())
}

#[test]
fn integration_budget_compute_single_finish_node() -> TestResult {
    let nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    )];

    let contract = test_contract(10, 10);
    let budget = WholeWorkflowBudget::compute(&nodes, StepIdx::new(0), &contract)?;

    try_assert_eq!(budget.max_total_steps, 1, "single Finish should be 1 step")?;
    Ok(())
}

#[test]
fn integration_budget_compute_single_do_node() -> TestResult {
    let nodes = vec![
        node(
            StepIdx::new(0),
            CompiledNodeKind::Do {
                action: ActionId::new(1),
                input: SlotIdx::new(0),
            },
            None,
            None,
        ),
        node(
            StepIdx::new(1),
            CompiledNodeKind::Finish {
                result: SlotIdx::new(0),
            },
            None,
            None,
        ),
    ];

    let contract = test_contract(10, 10);
    let budget = WholeWorkflowBudget::compute(&nodes, StepIdx::new(0), &contract)?;

    try_assert_eq!(
        budget.max_action_tickets,
        1,
        "single Do should be 1 action ticket"
    )?;
    Ok(())
}

#[test]
fn integration_budget_compute_nop_chain() -> TestResult {
    let node_count: u16 = 10;
    let (nodes, entry) = build_linear_workflow(node_count)?;

    let contract = test_contract(u16_add(node_count, 1)?, node_count);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    try_assert_eq!(budget.max_total_steps, u64::from(node_count))?;
    Ok(())
}

#[test]
fn integration_budget_compute_collect_small_limit() -> TestResult {
    let limit: u32 = 2;
    let body_count: u16 = 3;
    let (nodes, entry) = build_collect_workflow(limit, body_count)?;

    let contract = test_contract(100, 10);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    ensure!(
        budget.max_gather_items >= limit,
        "gather_items {} should be at least limit {}",
        budget.max_gather_items,
        limit
    )?;
    Ok(())
}

#[test]
fn integration_budget_compute_repeat_small_attempts() -> TestResult {
    let max_attempts: u16 = 3;
    let body_count: u16 = 2;
    let (nodes, entry) = build_repeat_workflow(max_attempts, body_count)?;

    let contract = test_contract(100, 10);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    try_assert_eq!(
        budget.max_repeat_attempts,
        max_attempts,
        "max_repeat_attempts should be {}",
        max_attempts
    )?;
    Ok(())
}

#[test]
fn integration_budget_compute_together_small_branches() -> TestResult {
    let branch_count: u16 = 3;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 5)?, 10);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    try_assert_eq!(
        budget.max_fanout,
        branch_count,
        "fanout should be branch_count"
    )?;
    try_assert_eq!(
        budget.max_together_branches,
        branch_count,
        "together_branches should be branch_count"
    )?;
    Ok(())
}

#[test]
fn integration_policy_accepts_workflow_within_limits() -> TestResult {
    let (nodes, entry) = build_linear_workflow(10)?;

    let contract = test_contract(20, 20);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = tight_policy(1_000_000, 65_535, 64, 100);

    let result = policy.validate(&budget);
    ensure!(
        result.is_ok(),
        "workflow within limits should pass validation"
    )?;
    Ok(())
}

#[test]
fn integration_policy_rejects_at_exact_total_steps_boundary() -> TestResult {
    let node_count: u16 = 100;
    let (nodes, entry) = build_linear_workflow(node_count)?;

    let contract = test_contract(u16_add(node_count, 1)?, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = tight_policy(u64::from(node_count), 65_535, 64, 8);

    let result = policy.validate(&budget);
    ensure!(result.is_ok(), "workflow at exact boundary should pass")?;

    let policy_under = tight_policy(u64::from(u16_sub(node_count, 1)?), 65_535, 64, 8);
    let result_under = policy_under.validate(&budget);
    ensure!(result_under.is_err(), "workflow over limit should fail")?;
    Ok(())
}

#[test]
fn integration_policy_rejects_at_exact_fanout_boundary() -> TestResult {
    let branch_count: u16 = 50;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 5)?, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = tight_policy(1_000_000, 65_535, branch_count, 8);

    let result = policy.validate(&budget);
    ensure!(
        result.is_ok(),
        "workflow at exact fanout boundary should pass"
    )?;

    let policy_under = tight_policy(1_000_000, 65_535, u16_sub(branch_count, 1)?, 8);
    let result_under = policy_under.validate(&budget);
    ensure!(
        result_under.is_err(),
        "workflow over fanout limit should fail"
    )?;
    Ok(())
}

#[test]
fn integration_policy_rejects_at_nesting_depth_boundary() -> Result<(), Box<dyn std::error::Error>>
{
    depth_fixtures_tests::assert_depth_case(5, 4)?;
    Ok(())
}

#[test]
fn integration_budget_error_total_steps_exceeded_display() -> TestResult {
    let budget = WholeWorkflowBudget {
        max_total_steps: 500,
        max_total_slots: 100,
        max_fanout: 10,
        max_nesting_depth: 3,
        max_steps_executable: 500,
        max_action_tickets: 0,
        max_parallel_in_flight: 10,
        max_retries_per_action: 3,
        max_gather_pages: 0,
        max_gather_items: 0,
        max_for_each_iterations: 0,
        max_together_branches: 10,
        max_repeat_attempts: 0,
        max_run_time_seconds: 0,
        max_result_bytes: 1024,
        max_total_slots_written: 100,
        max_timer_entries: 0,
        max_trace_events: 0,
        max_journal_batch_bytes: 0,
        max_queue_depth: 0,
        max_ipc_payload_bytes: 0,
        max_blob_bytes: 0,
        max_input_bytes: 0,
        max_open_gates: 0,
        max_signal_subscriptions: 0,
        max_incident_emissions: 0,
        max_transitions: 0,
        max_journal_bytes_total: 0,
        max_value_store_entries: 0,
        max_cost_units: 0,
    };

    let policy = tight_policy(100, 65_535, 64, 8);
    let result = policy.validate(&budget);

    match result {
        Err(BudgetError::TotalStepsExceeded { actual, limit }) => {
            try_assert_eq!(actual, 500)?;
            try_assert_eq!(limit, 100)?;
            let display = format!("{}", BudgetError::TotalStepsExceeded { actual, limit });
            ensure!(
                display.contains("500"),
                "display should contain actual value"
            )?;
            ensure!(display.contains("100"), "display should contain limit")?;
        }
        other => return Err(format!("Expected TotalStepsExceeded, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn integration_budget_error_fanout_exceeded_display() -> TestResult {
    let budget = WholeWorkflowBudget {
        max_total_steps: 100,
        max_total_slots: 100,
        max_fanout: 100,
        max_nesting_depth: 3,
        max_steps_executable: 100,
        max_action_tickets: 0,
        max_parallel_in_flight: 100,
        max_retries_per_action: 3,
        max_gather_pages: 0,
        max_gather_items: 0,
        max_for_each_iterations: 0,
        max_together_branches: 100,
        max_repeat_attempts: 0,
        max_run_time_seconds: 0,
        max_result_bytes: 1024,
        max_total_slots_written: 100,
        max_timer_entries: 0,
        max_trace_events: 0,
        max_journal_batch_bytes: 0,
        max_queue_depth: 0,
        max_ipc_payload_bytes: 0,
        max_blob_bytes: 0,
        max_input_bytes: 0,
        max_open_gates: 0,
        max_signal_subscriptions: 0,
        max_incident_emissions: 0,
        max_transitions: 0,
        max_journal_bytes_total: 0,
        max_value_store_entries: 0,
        max_cost_units: 0,
    };

    let policy = tight_policy(1_000_000, 65_535, 50, 8);
    let result = policy.validate(&budget);

    match result {
        Err(BudgetError::FanoutExceeded { actual, limit }) => {
            try_assert_eq!(actual, 100)?;
            try_assert_eq!(limit, 50)?;
            let display = format!("{}", BudgetError::FanoutExceeded { actual, limit });
            ensure!(display.contains("100"), "display should contain actual")?;
            ensure!(display.contains("50"), "display should contain limit")?;
        }
        other => return Err(format!("Expected FanoutExceeded, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn integration_budget_error_parallel_exceeded_display() -> TestResult {
    let budget = WholeWorkflowBudget {
        max_total_steps: 100,
        max_total_slots: 100,
        max_fanout: 300,
        max_nesting_depth: 3,
        max_steps_executable: 100,
        max_action_tickets: 0,
        max_parallel_in_flight: 300,
        max_retries_per_action: 3,
        max_gather_pages: 0,
        max_gather_items: 0,
        max_for_each_iterations: 0,
        max_together_branches: 300,
        max_repeat_attempts: 0,
        max_run_time_seconds: 0,
        max_result_bytes: 1024,
        max_total_slots_written: 100,
        max_timer_entries: 0,
        max_trace_events: 0,
        max_journal_batch_bytes: 0,
        max_queue_depth: 0,
        max_ipc_payload_bytes: 0,
        max_blob_bytes: 0,
        max_input_bytes: 0,
        max_open_gates: 0,
        max_signal_subscriptions: 0,
        max_incident_emissions: 0,
        max_transitions: 0,
        max_journal_bytes_total: 0,
        max_value_store_entries: 0,
        max_cost_units: 0,
    };

    let policy = BoundednessPolicy {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 500,
        max_nesting_depth: 8,
        absolute_max_action_tickets: 100_000,
        absolute_max_parallel: 100,
        absolute_max_run_time_seconds: 2_592_000,
        absolute_max_result_bytes: 262_144,
        absolute_max_steps_executable: 1_000_000,
        absolute_max_timer_entries: 1_000_000,
        absolute_max_trace_events: 1_000_000,
        absolute_max_journal_batch_bytes: 1_048_576,
        absolute_max_queue_depth: 1_024,
        absolute_max_ipc_payload_bytes: 1_048_576,
        absolute_max_blob_bytes: 16_777_216,
        absolute_max_input_bytes: 1_048_576,
        absolute_max_open_gates: u32::MAX,
        absolute_max_signal_subscriptions: u32::MAX,
        absolute_max_incident_emissions: u64::MAX,
        absolute_max_transitions: u64::MAX,
        absolute_max_journal_bytes_total: u64::MAX,
        absolute_max_value_store_entries: u64::MAX,
        absolute_max_cost_units: u64::MAX,
    };

    let result = policy.validate(&budget);

    match result {
        Err(BudgetError::ParallelExceeded { actual, limit }) => {
            try_assert_eq!(actual, 300)?;
            try_assert_eq!(limit, 100)?;
        }
        other => return Err(format!("Expected ParallelExceeded, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn integration_policy_checks_total_steps_before_fanout() -> TestResult {
    let branch_count: u16 = 200;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 5)?, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = tight_policy(50, 65_535, 64, 8);

    let result = policy.validate(&budget);

    match result {
        Err(BudgetError::TotalStepsExceeded { .. }) => {}
        Err(BudgetError::FanoutExceeded { .. }) => {
            return Err("TotalStepsExceeded should be checked before FanoutExceeded".into());
        }
        other => return Err(format!("Expected TotalStepsExceeded, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn integration_policy_checks_fanout_before_parallel() -> TestResult {
    let branch_count: u16 = 200;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 5)?, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = BoundednessPolicy {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 50,
        max_nesting_depth: 8,
        absolute_max_action_tickets: 100_000,
        absolute_max_parallel: 500,
        absolute_max_run_time_seconds: 2_592_000,
        absolute_max_result_bytes: 262_144,
        absolute_max_steps_executable: 1_000_000,
        absolute_max_timer_entries: 1_000_000,
        absolute_max_trace_events: 1_000_000,
        absolute_max_journal_batch_bytes: 1_048_576,
        absolute_max_queue_depth: 1_024,
        absolute_max_ipc_payload_bytes: 1_048_576,
        absolute_max_blob_bytes: 16_777_216,
        absolute_max_input_bytes: 1_048_576,
        absolute_max_open_gates: u32::MAX,
        absolute_max_signal_subscriptions: u32::MAX,
        absolute_max_incident_emissions: u64::MAX,
        absolute_max_transitions: u64::MAX,
        absolute_max_journal_bytes_total: u64::MAX,
        absolute_max_value_store_entries: u64::MAX,
        absolute_max_cost_units: u64::MAX,
    };

    let result = policy.validate(&budget);

    match result {
        Err(BudgetError::FanoutExceeded { .. }) => {}
        Err(BudgetError::ParallelExceeded { .. }) => {
            return Err("FanoutExceeded should be checked before ParallelExceeded".into());
        }
        other => return Err(format!("Expected FanoutExceeded, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn integration_collect_with_minimum_limit() -> TestResult {
    let limit: u32 = 1;
    let body_count: u16 = 5;
    let (nodes, entry) = build_collect_workflow(limit, body_count)?;

    let contract = test_contract(50, 10);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    ensure!(
        budget.max_gather_items >= limit,
        "gather_items should be at least 1"
    )?;
    Ok(())
}

#[test]
fn integration_collect_large_limit_tracks_gather_items() -> TestResult {
    let limit: u32 = 50_000;
    let body_count: u16 = 10;
    let (nodes, entry) = build_collect_workflow(limit, body_count)?;

    let contract = test_contract(50000, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    ensure!(
        budget.max_gather_items >= limit,
        "gather_items should track large limit"
    )?;
    Ok(())
}

#[test]
fn integration_repeat_with_minimum_attempts() -> TestResult {
    let max_attempts: u16 = 1;
    let body_count: u16 = 5;
    let (nodes, entry) = build_repeat_workflow(max_attempts, body_count)?;

    let contract = test_contract(50, 10);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    try_assert_eq!(
        budget.max_repeat_attempts,
        1,
        "max_repeat_attempts should be 1"
    )?;
    Ok(())
}

#[test]
fn integration_repeat_large_attempts_tracks_repeat_attempts() -> TestResult {
    let max_attempts: u16 = 50_000;
    let body_count: u16 = 2;
    let (nodes, entry) = build_repeat_workflow(max_attempts, body_count)?;

    let contract = test_contract(50000, 10);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    try_assert_eq!(
        budget.max_repeat_attempts,
        max_attempts,
        "max_repeat_attempts should track large value"
    )?;
    Ok(())
}

#[test]
fn integration_together_with_minimum_branches() -> TestResult {
    let branch_count: u16 = 2;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 5)?, 10);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    try_assert_eq!(budget.max_fanout, 2, "min fanout should be 2")?;
    try_assert_eq!(budget.max_parallel_in_flight, 2, "min parallel should be 2")?;
    Ok(())
}

#[test]
fn integration_together_large_branches_tracks_fanout() -> TestResult {
    let branch_count: u16 = 500;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 5)?, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    try_assert_eq!(
        budget.max_fanout,
        branch_count,
        "fanout should track large branch count"
    )?;
    try_assert_eq!(
        budget.max_parallel_in_flight,
        branch_count,
        "parallel should track branch count"
    )?;
    Ok(())
}

#[test]
fn integration_default_policy_accepts_moderate_workflow() -> TestResult {
    let (nodes, entry) = build_linear_workflow(100)?;

    let contract = test_contract(200, 200);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let result = BoundednessPolicy::DEFAULT.validate(&budget);
    ensure!(
        result.is_ok(),
        "default policy should accept moderate workflow"
    )?;
    Ok(())
}

#[test]
fn integration_default_policy_accepts_large_workflow() -> TestResult {
    let branch_count: u16 = 50;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 5)?, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let result = BoundednessPolicy::DEFAULT.validate(&budget);
    ensure!(
        result.is_ok(),
        "50 branch workflow should be within default limits"
    )?;
    Ok(())
}

#[test]
fn integration_policy_validates_total_slots() -> TestResult {
    let (nodes, entry) = build_linear_workflow(50)?;

    let contract = test_contract(60, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = tight_policy(1_000_000, 500, 64, 8);
    ensure!(policy.validate(&budget).is_ok())?;

    let tight_policy = tight_policy(1_000_000, 30, 64, 8);
    let result = tight_policy.validate(&budget);
    match result {
        Err(BudgetError::TotalSlotsExceeded { .. }) => {}
        other => return Err(format!("Expected TotalSlotsExceeded, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn integration_policy_validates_nesting_depth() -> Result<(), Box<dyn std::error::Error>> {
    depth_fixtures_tests::assert_depth_case(3, 2)?;
    Ok(())
}

#[test]
fn integration_policy_validates_steps_executable() -> TestResult {
    let (nodes, entry) = build_linear_workflow(200)?;

    let contract = test_contract(210, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = BoundednessPolicy {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 64,
        max_nesting_depth: 8,
        absolute_max_action_tickets: 100_000,
        absolute_max_parallel: 256,
        absolute_max_run_time_seconds: 2_592_000,
        absolute_max_result_bytes: 262_144,
        absolute_max_steps_executable: 100,
        absolute_max_timer_entries: 1_000_000,
        absolute_max_trace_events: 1_000_000,
        absolute_max_journal_batch_bytes: 1_048_576,
        absolute_max_queue_depth: 1_024,
        absolute_max_ipc_payload_bytes: 1_048_576,
        absolute_max_blob_bytes: 16_777_216,
        absolute_max_input_bytes: 1_048_576,
        absolute_max_open_gates: u32::MAX,
        absolute_max_signal_subscriptions: u32::MAX,
        absolute_max_incident_emissions: u64::MAX,
        absolute_max_transitions: u64::MAX,
        absolute_max_journal_bytes_total: u64::MAX,
        absolute_max_value_store_entries: u64::MAX,
        absolute_max_cost_units: u64::MAX,
    };

    let result = policy.validate(&budget);
    match result {
        Err(BudgetError::StepsExecutableExceeded { actual, limit }) => {
            try_assert_eq!(actual, WholeWorkflowBudget::MAX_STEPS_EXECUTABLE)?;
            try_assert_eq!(limit, 100)?;
        }
        other => return Err(format!("Expected StepsExecutableExceeded, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn integration_policy_validates_result_bytes() -> TestResult {
    let (nodes, entry) = build_linear_workflow(10)?;

    let contract = ResourceContract {
        max_steps: 20,
        max_slots: 10,
        max_constants: 1,
        max_accessors: 0,
        max_expressions: 0,
        max_expr_stack: 0,
        max_step_budget_per_tick: 1000,
        max_transitions_per_tick: 1000,
        max_input_bytes: 1024,
        max_output_bytes: 500_000,
        max_blob_bytes: 1024,
        max_ipc_payload_bytes: 1024,
        max_retry_attempts: 3,
        max_fanout: 64,
        max_collect_items: u32::MAX,
        max_queue_depth: 100,
        max_journal_batch_bytes: 1024,
        allows_secret_results: SecretResultPolicy::Deny,
    };

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = BoundednessPolicy {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 64,
        max_nesting_depth: 8,
        absolute_max_action_tickets: 100_000,
        absolute_max_parallel: 256,
        absolute_max_run_time_seconds: 2_592_000,
        absolute_max_result_bytes: 100_000,
        absolute_max_steps_executable: 1_000_000,
        absolute_max_timer_entries: 1_000_000,
        absolute_max_trace_events: 1_000_000,
        absolute_max_journal_batch_bytes: 1_048_576,
        absolute_max_queue_depth: 1_024,
        absolute_max_ipc_payload_bytes: 1_048_576,
        absolute_max_blob_bytes: 16_777_216,
        absolute_max_input_bytes: 1_048_576,
        absolute_max_open_gates: u32::MAX,
        absolute_max_signal_subscriptions: u32::MAX,
        absolute_max_incident_emissions: u64::MAX,
        absolute_max_transitions: u64::MAX,
        absolute_max_journal_bytes_total: u64::MAX,
        absolute_max_value_store_entries: u64::MAX,
        absolute_max_cost_units: u64::MAX,
    };

    let result = policy.validate(&budget);
    match result {
        Err(BudgetError::ResultBytesExceeded { actual, limit }) => {
            try_assert_eq!(actual, 500_000)?;
            try_assert_eq!(limit, 100_000)?;
        }
        other => return Err(format!("Expected ResultBytesExceeded, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn integration_policy_validate_order_is_deterministic() -> TestResult {
    let branch_count: u16 = 100;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 5)?, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = tight_policy(50, 65_535, 50, 8);
    let result1 = policy.validate(&budget);
    let result2 = policy.validate(&budget);
    let result3 = policy.validate(&budget);

    try_assert_eq!(result1, result2)?;
    try_assert_eq!(result2, result3)?;
    Ok(())
}

#[test]
fn integration_budget_compute_empty_workflow_error() {
    let nodes: Vec<CompiledNode> = vec![];

    let contract = test_contract(10, 10);
    let result = WholeWorkflowBudget::compute(&nodes, StepIdx::new(0), &contract);

    assert!(matches!(
        result,
        Err(WorkflowError::EntryOutOfBounds { .. })
    ));
}

#[test]
fn integration_budget_compute_single_nop() -> TestResult {
    let nodes = vec![node(StepIdx::new(0), CompiledNodeKind::Nop, None, None)];

    let contract = test_contract(10, 10);
    let budget = WholeWorkflowBudget::compute(&nodes, StepIdx::new(0), &contract)?;

    try_assert_eq!(budget.max_total_steps, 1)?;
    Ok(())
}
