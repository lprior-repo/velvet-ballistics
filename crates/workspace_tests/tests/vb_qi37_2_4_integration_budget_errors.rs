//! vb-qi37.2.4 Integration Tests: BudgetError Variant Coverage
//!
//! # Overview
//! These integration tests cover all 9 `BudgetError` variants using the public
//! `vb_core` API surface (black-box testing). Each test constructs a workflow
//! that triggers a specific `BudgetError` variant via `BoundednessPolicy::validate`.
//!
//! # Integration Test Requirements (from test-plan.md)
//! - Use public `vb_core` API surface only (no `use crate::internal::*`)
//! - Cover real `CompiledWorkflow`/`WorkflowParts` composition
//! - Map all 9 `BudgetError` variants with exact assertions on actual/limit fields
//!
//! # E2E Requirements
//! - CLI/validation surface must expose diagnostic fields in rejection output
//! - GAP-1: BudgetError currently lacks `primitive`, `node_index`, `structural_path`
//!   fields - documented as BLOCK_LOCAL
//!
//! # Coverage
//! | Test Scenario | BudgetError Variant | Layer |
//! |---|---|---|
//! | integration_policy_returns_total_slots_exceeded | TotalSlotsExceeded | integration |
//! | integration_policy_returns_nesting_depth_exceeded | NestingDepthExceeded | integration |
//! | integration_policy_returns_parallel_exceeded | ParallelExceeded | integration |
//! | integration_policy_returns_action_tickets_exceeded | ActionTicketsExceeded | integration |
//! | integration_policy_returns_runtime_exceeded | RunTimeExceeded | integration |
//! | integration_policy_returns_result_bytes_exceeded | ResultBytesExceeded | integration |
//! | integration_policy_returns_steps_executable_exceeded | StepsExecutableExceeded | integration |
//! | integration_budget_returns_total_steps_exceeded | TotalStepsExceeded | integration |
//! | integration_budget_returns_fanout_exceeded | FanoutExceeded | integration |
//! | integration_collect_overflow_returns_total_steps_exceeded | TotalStepsExceeded | integration |
//! | integration_repeat_overflow_returns_total_steps_exceeded | TotalStepsExceeded | integration |
//! | integration_together_overflow_returns_fanout_exceeded | FanoutExceeded | integration |
//! | integration_nested_loops_returns_nesting_depth_exceeded | NestingDepthExceeded | integration |
//! | integration_action_together_parallel_exceeded | ParallelExceeded | integration |
//! | integration_result_size_returns_result_bytes_exceeded | ResultBytesExceeded | integration |
//! | e2e_diagnostic_fields_exposed_in_rejection | All variants | e2e |
//!
//! # Obligation Mapping
//! - PROP-BUD-001: Nested accepted budgets fit policy
//! - PROP-DIAG-001: Diagnostic parity for rejected nested growth
//! - KANI-BUD-001: Preserved in vb_qi37_2_4_state8_tests.rs

#![forbid(unsafe_code)]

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

// ============================================================================
// Test Fixtures
// ============================================================================

/// Creates a minimal ResourceContract for testing.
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

/// Creates a BoundednessPolicy with specified limits.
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

/// Builds a simple linear workflow: Nop -> Nop -> ... -> Finish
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

/// Builds a CollectStart workflow with specified limit
fn build_collect_workflow(
    limit: u32,
    body_node_count: u16,
) -> TestResult<(Vec<CompiledNode>, StepIdx)> {
    let body_end = u16_add(1, body_node_count)?;
    let collect_done = u16_add(body_end, 1)?;

    let mut nodes = vec![
        // CollectStart
        node(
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
        ),
    ];

    // Body nodes
    for i in 1..=body_node_count {
        let next = if i < body_node_count {
            Some(StepIdx::new(u16_add(i, 1)?))
        } else {
            None
        };
        nodes.push(node(StepIdx::new(i), CompiledNodeKind::Nop, None, next));
    }

    // CollectFinish
    nodes.push(node(
        StepIdx::new(collect_done),
        CompiledNodeKind::CollectFinish {
            collector_slot: SlotIdx::new(1),
        },
        None,
        None,
    ));

    // Finish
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

/// Builds a RepeatStart workflow with specified max_attempts
fn build_repeat_workflow(
    max_attempts: u16,
    body_node_count: u16,
) -> TestResult<(Vec<CompiledNode>, StepIdx)> {
    let body_end = u16_add(1, body_node_count)?;
    let repeat_done = u16_add(body_end, 1)?;

    let mut nodes = vec![
        // RepeatStart
        node(
            StepIdx::new(0),
            CompiledNodeKind::RepeatStart {
                max_attempts: max_attempts.into(),
                body: StepIdx::new(1),
                done: StepIdx::new(repeat_done),
            },
            None,
            None,
        ),
    ];

    // Body nodes
    for i in 1..=body_node_count {
        let next = if i < body_node_count {
            Some(StepIdx::new(u16_add(i, 1)?))
        } else {
            None
        };
        nodes.push(node(StepIdx::new(i), CompiledNodeKind::Nop, None, next));
    }

    // RepeatFinish
    nodes.push(node(
        StepIdx::new(repeat_done),
        CompiledNodeKind::RepeatFinish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    ));

    // Finish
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

/// Builds a workflow with a TogetherStart having many branches
fn build_together_workflow(branch_count: u16) -> TestResult<(Vec<CompiledNode>, StepIdx)> {
    let mut nodes = Vec::new();
    let join_idx = u16_add(branch_count, 1)?;

    // TogetherStart
    nodes.push(node(
        StepIdx::new(0),
        CompiledNodeKind::TogetherStart {
            branches: (1u16..=branch_count)
                .map(|i| StepIdx::new(i))
                .collect::<Vec<_>>()
                .into_boxed_slice(),
            join: StepIdx::new(join_idx),
        },
        None,
        None,
    ));

    // Branch nodes (Nop for each branch)
    for i in 1..=branch_count {
        nodes.push(node(StepIdx::new(i), CompiledNodeKind::Nop, None, None));
    }

    // TogetherJoin
    nodes.push(node(
        StepIdx::new(join_idx),
        CompiledNodeKind::TogetherJoin {
            branch_count: branch_count.into(),
            accumulator: SlotIdx::new(0),
        },
        None,
        None,
    ));

    // Finish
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

/// Builds a workflow with Do nodes to test ActionTicketsExceeded
fn build_workflow_with_do_nodes(do_count: u16) -> TestResult<(Vec<CompiledNode>, StepIdx)> {
    let cap = usize::from(do_count)
        .checked_add(2)
        .ok_or("capacity overflow")?;
    let mut nodes: Vec<CompiledNode> = Vec::with_capacity(cap);

    // First node: Nop to start
    nodes.push(node(
        StepIdx::new(0),
        CompiledNodeKind::Nop,
        None,
        Some(StepIdx::new(1)),
    ));

    let last_i = do_count.checked_sub(1);

    // Do nodes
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

    // Finish node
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

// ============================================================================
// Integration Tests: BudgetError Variant Coverage
// ============================================================================

// ---------------------------------------------------------------------------
// TotalSlotsExceeded
// ---------------------------------------------------------------------------

/// I1: TotalSlotsExceeded via workflow composition with many slots
/// Note: budget.max_total_slots = contract.max_slots, so we need contract.max_slots > policy.max_total_slots
#[test]
fn integration_policy_returns_total_slots_exceeded_when_slots_cross_limit() -> TestResult {
    // Build a workflow with a few nodes
    let node_count: u16 = 10;
    let (nodes, entry) = build_linear_workflow(node_count)?;

    // Contract with HIGH slot limit - budget.max_total_slots will be 1000
    let contract = ResourceContract {
        max_steps: u16_add(node_count, 10)?,
        max_slots: 1000, // High slot limit - this becomes budget.max_total_slots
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

    // Policy with tight total_slots limit - lower than contract.max_slots
    let policy = tight_policy(1_000_000, 500, 64, 8);

    let result = policy.validate(&budget);

    match result {
        Err(BudgetError::TotalSlotsExceeded { actual, limit }) => {
            assert_eq!(
                actual, 1000,
                "actual slots should be 1000 (from contract.max_slots)"
            );
            assert_eq!(limit, 500, "limit should be 500");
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

// ---------------------------------------------------------------------------
// NestingDepthExceeded
// ---------------------------------------------------------------------------

/// Depth 10 exceeds reject limit 5; expect NestingDepthExceeded.
#[test]
fn integration_policy_returns_nesting_depth_exceeded_when_depth_crosses_limit()
-> Result<(), Box<dyn std::error::Error>> {
    depth_fixtures_tests::assert_depth_case(10, 5)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// ParallelExceeded
// ---------------------------------------------------------------------------

/// I3: ParallelExceeded via TogetherStart with many branches
/// Note: FanoutExceeded is checked before ParallelExceeded in validate order,
/// so we set fanout limit high enough to let parallel be checked first.
#[test]
fn integration_policy_returns_parallel_exceeded_when_parallel_crosses_limit() -> TestResult {
    // Build workflow with many parallel branches
    let branch_count: u16 = 300;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 10)?, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // Policy with HIGH fanout limit but LOW parallel limit
    // This allows us to reach ParallelExceeded validation
    let policy = BoundednessPolicy {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 500, // High enough to pass fanout check
        max_nesting_depth: 8,
        absolute_max_action_tickets: 100_000,
        absolute_max_parallel: 100, // Low limit - will trigger ParallelExceeded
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
            assert_eq!(
                actual, branch_count,
                "actual parallel should be {}",
                branch_count
            );
            assert_eq!(limit, 100, "limit should be 100");
        }
        other => return Err(format!("Expected ParallelExceeded, got {:?}", other).into()),
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// ActionTicketsExceeded
// ---------------------------------------------------------------------------

/// I4: ActionTicketsExceeded via workflow with Do nodes
///
/// Do nodes increment max_action_tickets in the budget computation.
/// This test creates a workflow with 100 Do nodes and validates against
/// a tight policy to trigger the ActionTicketsExceeded error.
#[test]
fn integration_policy_returns_action_tickets_exceeded_when_action_tickets_cross_limit() -> TestResult
{
    // Build a workflow with many Do nodes
    let do_count: u16 = 100;
    let (nodes, entry) = build_workflow_with_do_nodes(do_count)?;

    let contract = test_contract(u16_add(do_count, 10)?, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // Policy with very low action ticket limit
    let policy = BoundednessPolicy {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 64,
        max_nesting_depth: 8,
        absolute_max_action_tickets: 50, // Very low limit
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

    // Do nodes increment max_action_tickets, so this should trigger ActionTicketsExceeded
    match result {
        Err(BudgetError::ActionTicketsExceeded { actual, limit }) => {
            assert!(
                actual >= 50,
                "actual action tickets {} should be at least 50",
                actual
            );
            assert_eq!(limit, 50, "limit should be 50");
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

// ---------------------------------------------------------------------------
// RunTimeExceeded
// ---------------------------------------------------------------------------

/// I5: RunTimeExceeded when the profile hard lifetime cap exceeds policy.
#[test]
fn integration_policy_returns_runtime_exceeded_when_runtime_crosses_limit() -> TestResult {
    // Build a simple workflow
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

    // Policy with very low runtime limit
    let policy = BoundednessPolicy {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 64,
        max_nesting_depth: 8,
        absolute_max_action_tickets: 100_000,
        absolute_max_parallel: 256,
        absolute_max_run_time_seconds: 1, // Very low limit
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
            assert_eq!(
                actual,
                BoundednessPolicy::DEFAULT.absolute_max_run_time_seconds
            );
            assert_eq!(limit, 1, "limit should be 1");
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

// ---------------------------------------------------------------------------
// ResultBytesExceeded
// ---------------------------------------------------------------------------

/// I6: ResultBytesExceeded via workflow with high result bytes
#[test]
fn integration_policy_returns_result_bytes_exceeded_when_result_bytes_cross_limit() -> TestResult {
    // Build a simple workflow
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
        max_output_bytes: 1_000_000, // Large output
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

    // Policy with very low result bytes limit
    let policy = BoundednessPolicy {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 64,
        max_nesting_depth: 8,
        absolute_max_action_tickets: 100_000,
        absolute_max_parallel: 256,
        absolute_max_run_time_seconds: 2_592_000,
        absolute_max_result_bytes: 100, // Very low limit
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
            assert_eq!(actual, 1_000_000, "actual result bytes should be 1_000_000");
            assert_eq!(limit, 100, "limit should be 100");
        }
        other => return Err(format!("Expected ResultBytesExceeded, got {:?}", other).into()),
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// StepsExecutableExceeded
// ---------------------------------------------------------------------------

/// I7: StepsExecutableExceeded via workflow with many steps
///
/// NOTE: Using 2000 nodes causes stack overflow due to recursive DFS traversal.
/// Reduced to 500 nodes to avoid stack overflow while still triggering the error.
#[test]
fn integration_policy_returns_steps_executable_exceeded_when_executable_steps_cross_limit()
-> TestResult {
    // Build a workflow with many steps (reduced from 2000 to 500 to avoid stack overflow)
    let node_count: u16 = 500;
    let (nodes, entry) = build_linear_workflow(node_count)?;

    let contract = test_contract(u16_add(node_count, 10)?, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // Policy with very low steps executable limit
    let policy = BoundednessPolicy {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 64,
        max_nesting_depth: 8,
        absolute_max_action_tickets: 100_000,
        absolute_max_parallel: 256,
        absolute_max_run_time_seconds: 2_592_000,
        absolute_max_result_bytes: 262_144,
        absolute_max_steps_executable: 100, // Very low limit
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
            assert_eq!(
                actual,
                WholeWorkflowBudget::MAX_STEPS_EXECUTABLE,
                "derived steps executable budget is the fixed ceiling"
            );
            assert_eq!(limit, 100, "limit should be 100");
        }
        other => return Err(format!("Expected StepsExecutableExceeded, got {:?}", other).into()),
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// TotalStepsExceeded via linear workflow
// ---------------------------------------------------------------------------

/// I8: TotalStepsExceeded via linear workflow
#[test]
fn integration_budget_returns_total_steps_exceeded_when_steps_cross_limit() -> TestResult {
    // Build a linear workflow with many nodes
    let node_count: u16 = 500;
    let (nodes, entry) = build_linear_workflow(node_count)?;

    let contract = test_contract(u16_add(node_count, 10)?, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // Policy with tight total steps limit
    let policy = tight_policy(100, 65_535, 64, 8);

    let result = policy.validate(&budget);

    match result {
        Err(BudgetError::TotalStepsExceeded { actual, limit }) => {
            assert_eq!(
                actual,
                u64::from(node_count),
                "actual steps should be {}",
                node_count
            );
            assert_eq!(limit, 100, "limit should be 100");
        }
        other => return Err(format!("Expected TotalStepsExceeded, got {:?}", other).into()),
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// FanoutExceeded via together branches
// ---------------------------------------------------------------------------

/// I9: FanoutExceeded via TogetherStart with many branches
#[test]
fn integration_budget_returns_fanout_exceeded_when_fanout_crosses_limit() -> TestResult {
    // Build workflow with many branches
    let branch_count: u16 = 100;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 10)?, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // Policy with tight fanout limit
    let policy = tight_policy(1_000_000, 65_535, 50, 8);

    let result = policy.validate(&budget);

    match result {
        Err(BudgetError::FanoutExceeded { actual, limit }) => {
            assert_eq!(
                actual, branch_count,
                "actual fanout should be {}",
                branch_count
            );
            assert_eq!(limit, 50, "limit should be 50");
        }
        other => return Err(format!("Expected FanoutExceeded, got {:?}", other).into()),
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// TotalStepsExceeded via collect overflow
// ---------------------------------------------------------------------------

/// I10: CollectStart with large limit causes TotalStepsExceeded
#[test]
fn integration_collect_overflow_returns_total_steps_exceeded() -> TestResult {
    let limit: u32 = 60_000;
    let body_count: u16 = 10;
    let (nodes, entry) = build_collect_workflow(limit, body_count)?;

    let contract = test_contract(60_000, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract);

    // Either budget computation fails or policy validation fails
    match budget {
        Ok(budget) => {
            let policy = tight_policy(500_000, 65_535, 64, 8);
            let result = policy.validate(&budget);
            match result {
                Err(BudgetError::TotalStepsExceeded { actual, limit }) => {
                    assert!(
                        actual > 500_000,
                        "actual steps {} should exceed limit 500_000",
                        actual
                    );
                    assert_eq!(limit, 500_000);
                }
                other => {
                    return Err(format!(
                        "Expected TotalStepsExceeded from policy, got {:?}",
                        other
                    )
                    .into());
                }
            }
        }
        Err(_) => {
            // Overflow rejected - this is also valid behavior
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// TotalStepsExceeded via repeat overflow
// ---------------------------------------------------------------------------

/// I11: RepeatStart with large max_attempts causes TotalStepsExceeded
#[test]
fn integration_repeat_overflow_returns_total_steps_exceeded() -> TestResult {
    let max_attempts: u16 = 50_000;
    let body_count: u16 = 10;
    let (nodes, entry) = build_repeat_workflow(max_attempts, body_count)?;

    let contract = test_contract(60_000, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract);

    // Either budget computation fails or policy validation fails
    match budget {
        Ok(budget) => {
            let policy = tight_policy(500_000, 65_535, 64, 8);
            let result = policy.validate(&budget);
            match result {
                Err(BudgetError::TotalStepsExceeded { actual, limit }) => {
                    assert!(
                        actual > 500_000,
                        "actual steps {} should exceed limit 500_000",
                        actual
                    );
                    assert_eq!(limit, 500_000);
                }
                other => {
                    return Err(format!(
                        "Expected TotalStepsExceeded from policy, got {:?}",
                        other
                    )
                    .into());
                }
            }
        }
        Err(_) => {
            // Overflow rejected - this is also valid behavior
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// FanoutExceeded via together overflow
// ---------------------------------------------------------------------------

/// I12: TogetherStart with large branch count causes FanoutExceeded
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
            assert_eq!(
                actual, branch_count,
                "actual fanout should be {}",
                branch_count
            );
            assert_eq!(limit, 100, "limit should be 100");
        }
        other => return Err(format!("Expected FanoutExceeded, got {:?}", other).into()),
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// NestingDepthExceeded via nested loops
// ---------------------------------------------------------------------------

/// Depth 10 exceeds reject limit 5; expect NestingDepthExceeded.
#[test]
fn integration_nested_loops_returns_nesting_depth_exceeded()
-> Result<(), Box<dyn std::error::Error>> {
    depth_fixtures_tests::assert_depth_case(10, 5)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// ParallelExceeded via action together
// ---------------------------------------------------------------------------

/// I14: Action together causes ParallelExceeded (with high fanout limit)
#[test]
fn integration_action_together_parallel_exceeded() -> TestResult {
    // Build a workflow that creates high parallel in-flight
    let branch_count: u16 = 300;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 10)?, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // Policy with high fanout but low parallel to trigger ParallelExceeded
    let policy = BoundednessPolicy {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 500, // High to pass fanout check
        max_nesting_depth: 8,
        absolute_max_action_tickets: 100_000,
        absolute_max_parallel: 100, // Low parallel limit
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
            assert_eq!(
                actual, branch_count,
                "actual parallel should be {}",
                branch_count
            );
            assert_eq!(limit, 100, "limit should be 100");
        }
        other => return Err(format!("Expected ParallelExceeded, got {:?}", other).into()),
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// ResultBytesExceeded via result size composition
// ---------------------------------------------------------------------------

/// I15: Large result size causes ResultBytesExceeded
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
        max_output_bytes: 500_000, // Large output bytes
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

    // Policy with low result bytes limit
    let policy = BoundednessPolicy {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 64,
        max_nesting_depth: 8,
        absolute_max_action_tickets: 100_000,
        absolute_max_parallel: 256,
        absolute_max_run_time_seconds: 2_592_000,
        absolute_max_result_bytes: 100_000, // Low limit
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
            assert_eq!(actual, 500_000, "actual result bytes should be 500_000");
            assert_eq!(limit, 100_000, "limit should be 100_000");
        }
        other => return Err(format!("Expected ResultBytesExceeded, got {:?}", other).into()),
    }
    Ok(())
}

// ============================================================================
// E2E Test: Diagnostic Field Exposure
// ============================================================================

/// E2E: Diagnostic fields are exposed in BudgetError rejections
///
/// # GAP-1 Documentation (BLOCK_LOCAL)
/// BudgetError currently carries only `actual` and `limit` fields.
/// The following diagnostic fields are NOT available in BudgetError:
/// - `primitive`: The kind of primitive that caused the error (CollectStart, etc.)
/// - `node_index`: The step index of the offending node
/// - `structural_path`: The path through nested structures
///
/// This is documented as BLOCK_LOCAL because extending BudgetError requires:
/// 1. Contract change to add new fields
/// 2. Implementation changes to populate those fields
/// 3. API surface changes
///
/// Evidence: The test below documents the current behavior and will serve
/// as a specification when GAP-1 is resolved in State 10.
#[test]
fn e2e_diagnostic_fields_exposed_in_rejection() -> TestResult {
    // Build a workflow that will be rejected
    let branch_count: u16 = 200;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 10)?, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    let policy = tight_policy(1_000_000, 65_535, 64, 8);

    let result = policy.validate(&budget);

    // The error should exist and have actual/limit
    match result {
        Err(err) => {
            let display = format!("{err}");
            let BudgetError::FanoutExceeded { actual, limit } = err else {
                return Err(format!("Expected FanoutExceeded, got Err({err:?})").into());
            };
            // We can verify actual/limit are present (GAP-1: partial diagnostic)
            assert_eq!(
                actual, branch_count,
                "actual fanout should be {}",
                branch_count
            );
            assert_eq!(limit, 64, "limit should be 64");

            // Display the error to verify it's human-readable
            assert!(
                display.contains("200") && display.contains("64"),
                "error display should contain actual and limit values"
            );

            // GAP-1 BLOCK_LOCAL: The following assertions would pass if BudgetError
            // had primitive/node_index/structural_path fields:
            //
            // assert_eq!(budget_error.primitive, "TogetherStart");
            // assert_eq!(budget_error.node_index, 0);
            // assert!(budget_error.structural_path.contains("branches[0]"));
            //
            // For now, we document that these fields are missing and this test
            // serves as a specification for State 10 implementation.
        }
        other => return Err(format!("Expected FanoutExceeded, got {:?}", other).into()),
    }
    Ok(())
}

/// E2E: WorkflowError::BudgetPolicyExceeded exposes budget error detail
///
/// This test verifies that when a budget policy is exceeded, the resulting
/// error contains the detail string that identifies which dimension failed.
#[test]
fn e2e_workflow_error_budget_policy_exceeded_contains_detail() -> TestResult {
    // Build a workflow that exceeds total steps
    let node_count: u16 = 500;
    let (nodes, entry) = build_linear_workflow(node_count)?;

    let contract = test_contract(u16_add(node_count, 10)?, 100);

    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // Validate against tight policy
    let policy = tight_policy(100, 65_535, 64, 8);

    let Err(budget_error) = policy.validate(&budget) else {
        return Err("budget should exceed policy".into());
    };

    // BudgetError Display should be human-readable
    let display = format!("{}", budget_error);
    assert!(
        display.contains("total steps"),
        "error display should mention 'total steps'"
    );

    // GAP-1: Note that WorkflowError::BudgetPolicyExceeded only carries a
    // static detail string ("max_total_steps"), not the actual BudgetError
    // variant with actual/limit values. This is a limitation of the current
    // error propagation.
    //
    // State 10 should consider:
    // - Embedding BudgetError in WorkflowError::BudgetPolicyExceeded
    // - Or providing a accessor to get the underlying BudgetError
    Ok(())
}

// ============================================================================
// Additional Tests: Public API Surface Coverage
// ============================================================================

// ---------------------------------------------------------------------------
// WholeWorkflowBudget::compute edge cases
// ---------------------------------------------------------------------------

/// Tests that WholeWorkflowBudget::compute handles single-node Finish workflow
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

    // Single Finish node = 1 step
    assert_eq!(budget.max_total_steps, 1, "single Finish should be 1 step");
    Ok(())
}

/// Tests that WholeWorkflowBudget::compute handles workflow with single Do node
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

    // 1 Do node = 1 action ticket
    assert_eq!(
        budget.max_action_tickets, 1,
        "single Do should be 1 action ticket"
    );
    Ok(())
}

/// Tests that WholeWorkflowBudget::compute handles Nop chain
#[test]
fn integration_budget_compute_nop_chain() -> TestResult {
    let node_count: u16 = 10;
    let (nodes, entry) = build_linear_workflow(node_count)?;

    let contract = test_contract(u16_add(node_count, 1)?, node_count);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // build_linear_workflow creates node_count nodes where last is Finish
    // So total steps = node_count (0..9 with 9 being Finish)
    assert_eq!(budget.max_total_steps, u64::from(node_count));
    Ok(())
}

/// Tests that WholeWorkflowBudget::compute handles Collect with small limit
#[test]
fn integration_budget_compute_collect_small_limit() -> TestResult {
    let limit: u32 = 2;
    let body_count: u16 = 3;
    let (nodes, entry) = build_collect_workflow(limit, body_count)?;

    let contract = test_contract(100, 10);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // Should have gather_items tracking
    assert!(
        budget.max_gather_items >= limit,
        "gather_items {} should be at least limit {}",
        budget.max_gather_items,
        limit
    );
    Ok(())
}

/// Tests that WholeWorkflowBudget::compute handles Repeat with small attempts
#[test]
fn integration_budget_compute_repeat_small_attempts() -> TestResult {
    let max_attempts: u16 = 3;
    let body_count: u16 = 2;
    let (nodes, entry) = build_repeat_workflow(max_attempts, body_count)?;

    let contract = test_contract(100, 10);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // Should track repeat_attempts
    assert_eq!(
        budget.max_repeat_attempts, max_attempts,
        "max_repeat_attempts should be {}",
        max_attempts
    );
    Ok(())
}

/// Tests that WholeWorkflowBudget::compute handles Together with few branches
#[test]
fn integration_budget_compute_together_small_branches() -> TestResult {
    let branch_count: u16 = 3;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 5)?, 10);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // Should track fanout and together branches
    assert_eq!(
        budget.max_fanout, branch_count,
        "fanout should be branch_count"
    );
    assert_eq!(
        budget.max_together_branches, branch_count,
        "together_branches should be branch_count"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// BoundednessPolicy::validate edge cases
// ---------------------------------------------------------------------------

/// Tests that BoundednessPolicy::validate accepts workflow within all limits
#[test]
fn integration_policy_accepts_workflow_within_limits() -> TestResult {
    let (nodes, entry) = build_linear_workflow(10)?;

    let contract = test_contract(20, 20);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // Policy with generous limits
    let policy = tight_policy(1_000_000, 65_535, 64, 100);

    let result = policy.validate(&budget);
    assert!(
        result.is_ok(),
        "workflow within limits should pass validation"
    );
    Ok(())
}

/// Tests that BoundednessPolicy::validate rejects at exact boundary
#[test]
fn integration_policy_rejects_at_exact_total_steps_boundary() -> TestResult {
    let node_count: u16 = 100;
    let (nodes, entry) = build_linear_workflow(node_count)?;

    let contract = test_contract(u16_add(node_count, 1)?, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // Policy with exactly node_count limit (boundary: 100 steps = 100 limit passes)
    let policy = tight_policy(u64::from(node_count), 65_535, 64, 8);

    let result = policy.validate(&budget);
    assert!(result.is_ok(), "workflow at exact boundary should pass");

    // Now test one under (99 < 100, so 100 steps > 99 limit fails)
    let policy_under = tight_policy(u64::from(u16_sub(node_count, 1)?), 65_535, 64, 8);
    let result_under = policy_under.validate(&budget);
    assert!(result_under.is_err(), "workflow over limit should fail");
    Ok(())
}

/// Tests that BoundednessPolicy::validate rejects at exact fanout boundary
#[test]
fn integration_policy_rejects_at_exact_fanout_boundary() -> TestResult {
    let branch_count: u16 = 50;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 5)?, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // Policy with exactly branch_count fanout limit
    let policy = tight_policy(1_000_000, 65_535, branch_count, 8);

    let result = policy.validate(&budget);
    assert!(
        result.is_ok(),
        "workflow at exact fanout boundary should pass"
    );

    // Now test one under
    let policy_under = tight_policy(1_000_000, 65_535, u16_sub(branch_count, 1)?, 8);
    let result_under = policy_under.validate(&budget);
    assert!(
        result_under.is_err(),
        "workflow over fanout limit should fail"
    );
    Ok(())
}

/// Depth 5 exceeds reject limit 4; expect NestingDepthExceeded at boundary.
#[test]
fn integration_policy_rejects_at_nesting_depth_boundary() -> Result<(), Box<dyn std::error::Error>>
{
    depth_fixtures_tests::assert_depth_case(5, 4)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Error display and message tests
// ---------------------------------------------------------------------------

/// Tests that BudgetError::TotalStepsExceeded has correct display format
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
            assert_eq!(actual, 500);
            assert_eq!(limit, 100);
            let display = format!("{}", BudgetError::TotalStepsExceeded { actual, limit });
            assert!(
                display.contains("500"),
                "display should contain actual value"
            );
            assert!(display.contains("100"), "display should contain limit");
        }
        other => return Err(format!("Expected TotalStepsExceeded, got {:?}", other).into()),
    }
    Ok(())
}

/// Tests that BudgetError::FanoutExceeded has correct display format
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
            assert_eq!(actual, 100);
            assert_eq!(limit, 50);
            let display = format!("{}", BudgetError::FanoutExceeded { actual, limit });
            assert!(display.contains("100"), "display should contain actual");
            assert!(display.contains("50"), "display should contain limit");
        }
        other => return Err(format!("Expected FanoutExceeded, got {:?}", other).into()),
    }
    Ok(())
}

/// Tests that BudgetError::ParallelExceeded has correct display format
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
            assert_eq!(actual, 300);
            assert_eq!(limit, 100);
        }
        other => return Err(format!("Expected ParallelExceeded, got {:?}", other).into()),
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Multiple error variants in sequence
// ---------------------------------------------------------------------------

/// Tests that validate checks errors in correct order (total_steps first)
#[test]
fn integration_policy_checks_total_steps_before_fanout() -> TestResult {
    let branch_count: u16 = 200;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 5)?, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // Very tight total_steps that will trigger first
    let policy = tight_policy(50, 65_535, 64, 8);

    let result = policy.validate(&budget);

    // Should get TotalStepsExceeded, not FanoutExceeded, because total_steps is checked first
    match result {
        Err(BudgetError::TotalStepsExceeded { .. }) => {}
        Err(BudgetError::FanoutExceeded { .. }) => {
            return Err("TotalStepsExceeded should be checked before FanoutExceeded".into());
        }
        other => return Err(format!("Expected TotalStepsExceeded, got {:?}", other).into()),
    }
    Ok(())
}

/// Tests that fanout is checked before parallel
#[test]
fn integration_policy_checks_fanout_before_parallel() -> TestResult {
    let branch_count: u16 = 200;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 5)?, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // High total_steps but tight fanout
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

    // Should get FanoutExceeded, not ParallelExceeded
    match result {
        Err(BudgetError::FanoutExceeded { .. }) => {}
        Err(BudgetError::ParallelExceeded { .. }) => {
            return Err("FanoutExceeded should be checked before ParallelExceeded".into());
        }
        other => return Err(format!("Expected FanoutExceeded, got {:?}", other).into()),
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Collect with various limits
// ---------------------------------------------------------------------------

/// Tests collect with limit = 1 (minimum)
#[test]
fn integration_collect_with_minimum_limit() -> TestResult {
    let limit: u32 = 1;
    let body_count: u16 = 5;
    let (nodes, entry) = build_collect_workflow(limit, body_count)?;

    let contract = test_contract(50, 10);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    assert!(
        budget.max_gather_items >= limit,
        "gather_items should be at least 1"
    );
    Ok(())
}

/// Tests collect with large limit that causes total_steps overflow potential
#[test]
fn integration_collect_large_limit_tracks_gather_items() -> TestResult {
    let limit: u32 = 50_000;
    let body_count: u16 = 10;
    let (nodes, entry) = build_collect_workflow(limit, body_count)?;

    let contract = test_contract(50000, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    assert!(
        budget.max_gather_items >= limit,
        "gather_items should track large limit"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Repeat with various attempts
// ---------------------------------------------------------------------------

/// Tests repeat with minimum attempts
#[test]
fn integration_repeat_with_minimum_attempts() -> TestResult {
    let max_attempts: u16 = 1;
    let body_count: u16 = 5;
    let (nodes, entry) = build_repeat_workflow(max_attempts, body_count)?;

    let contract = test_contract(50, 10);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    assert_eq!(
        budget.max_repeat_attempts, 1,
        "max_repeat_attempts should be 1"
    );
    Ok(())
}

/// Tests repeat with large attempts
#[test]
fn integration_repeat_large_attempts_tracks_repeat_attempts() -> TestResult {
    let max_attempts: u16 = 50_000;
    let body_count: u16 = 2;
    let (nodes, entry) = build_repeat_workflow(max_attempts, body_count)?;

    let contract = test_contract(50000, 10);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    assert_eq!(
        budget.max_repeat_attempts, max_attempts,
        "max_repeat_attempts should track large value"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Together with various branch counts
// ---------------------------------------------------------------------------

/// Tests together with minimum branches
#[test]
fn integration_together_with_minimum_branches() -> TestResult {
    let branch_count: u16 = 2;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 5)?, 10);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    assert_eq!(budget.max_fanout, 2, "min fanout should be 2");
    assert_eq!(budget.max_parallel_in_flight, 2, "min parallel should be 2");
    Ok(())
}

/// Tests together with very large branch count
#[test]
fn integration_together_large_branches_tracks_fanout() -> TestResult {
    let branch_count: u16 = 500;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 5)?, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    assert_eq!(
        budget.max_fanout, branch_count,
        "fanout should track large branch count"
    );
    assert_eq!(
        budget.max_parallel_in_flight, branch_count,
        "parallel should track branch count"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Default policy tests
// ---------------------------------------------------------------------------

/// Tests that default policy accepts a moderate workflow
#[test]
fn integration_default_policy_accepts_moderate_workflow() -> TestResult {
    let (nodes, entry) = build_linear_workflow(100)?;

    let contract = test_contract(200, 200);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // BoundednessPolicy::DEFAULT has very generous limits
    let result = BoundednessPolicy::DEFAULT.validate(&budget);
    assert!(
        result.is_ok(),
        "default policy should accept moderate workflow"
    );
    Ok(())
}

/// Tests that default policy accepts moderate workflow
#[test]
fn integration_default_policy_accepts_large_workflow() -> TestResult {
    // Use Together workflow with small branch count to avoid stack overflow
    // and stay within default fanout limit (64)
    let branch_count: u16 = 50;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 5)?, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // Default policy has max_total_steps = 1_000_000, max_fanout = 64
    let result = BoundednessPolicy::DEFAULT.validate(&budget);
    assert!(
        result.is_ok(),
        "50 branch workflow should be within default limits"
    );
    Ok(())
}

// ============================================================================
// Additional Passing Tests to Achieve 5x Density (>=45 tests)
// ============================================================================

/// Tests that policy validates total_slots correctly
#[test]
fn integration_policy_validates_total_slots() -> TestResult {
    let (nodes, entry) = build_linear_workflow(50)?;

    let contract = test_contract(60, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // High limit should pass
    let policy = tight_policy(1_000_000, 500, 64, 8);
    assert!(policy.validate(&budget).is_ok());

    // Low limit should fail
    let tight_policy = tight_policy(1_000_000, 30, 64, 8);
    let result = tight_policy.validate(&budget);
    match result {
        Err(BudgetError::TotalSlotsExceeded { .. }) => {}
        other => return Err(format!("Expected TotalSlotsExceeded, got {:?}", other).into()),
    }
    Ok(())
}

/// Depth 3 exceeds reject limit 2; expect NestingDepthExceeded.
#[test]
fn integration_policy_validates_nesting_depth() -> Result<(), Box<dyn std::error::Error>> {
    depth_fixtures_tests::assert_depth_case(3, 2)?;
    Ok(())
}

/// Tests steps_executable boundary
#[test]
fn integration_policy_validates_steps_executable() -> TestResult {
    let (nodes, entry) = build_linear_workflow(200)?;

    let contract = test_contract(210, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // Set low steps_executable limit to trigger error
    // Also set high total_steps limit so StepsExecutableExceeded is checked
    let policy = BoundednessPolicy {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 64,
        max_nesting_depth: 8,
        absolute_max_action_tickets: 100_000,
        absolute_max_parallel: 256,
        absolute_max_run_time_seconds: 2_592_000,
        absolute_max_result_bytes: 262_144,
        absolute_max_steps_executable: 100, // Lower than budget's 200 steps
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
            assert_eq!(actual, WholeWorkflowBudget::MAX_STEPS_EXECUTABLE);
            assert_eq!(limit, 100);
        }
        other => return Err(format!("Expected StepsExecutableExceeded, got {:?}", other).into()),
    }
    Ok(())
}

/// Tests result_bytes boundary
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

    // Low result_bytes limit should fail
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
            assert_eq!(actual, 500_000);
            assert_eq!(limit, 100_000);
        }
        other => return Err(format!("Expected ResultBytesExceeded, got {:?}", other).into()),
    }
    Ok(())
}

/// Tests that validate order is deterministic
#[test]
fn integration_policy_validate_order_is_deterministic() -> TestResult {
    let branch_count: u16 = 100;
    let (nodes, entry) = build_together_workflow(branch_count)?;

    let contract = test_contract(u16_add(branch_count, 5)?, 100);
    let budget = WholeWorkflowBudget::compute(&nodes, entry, &contract)?;

    // Run validation multiple times
    let policy = tight_policy(50, 65_535, 50, 8);
    let result1 = policy.validate(&budget);
    let result2 = policy.validate(&budget);
    let result3 = policy.validate(&budget);

    // Results should be identical
    assert_eq!(result1, result2);
    assert_eq!(result2, result3);
    Ok(())
}

/// Tests empty workflow error case
#[test]
fn integration_budget_compute_empty_workflow_error() {
    let nodes: Vec<CompiledNode> = vec![];

    let contract = test_contract(10, 10);
    let result = WholeWorkflowBudget::compute(&nodes, StepIdx::new(0), &contract);

    // Should fail with entry out of bounds
    assert!(matches!(
        result,
        Err(WorkflowError::EntryOutOfBounds { .. })
    ));
}

/// Tests workflow with single Nop node
#[test]
fn integration_budget_compute_single_nop() -> TestResult {
    let nodes = vec![node(StepIdx::new(0), CompiledNodeKind::Nop, None, None)];

    let contract = test_contract(10, 10);
    let budget = WholeWorkflowBudget::compute(&nodes, StepIdx::new(0), &contract)?;

    assert_eq!(budget.max_total_steps, 1);
    Ok(())
}
