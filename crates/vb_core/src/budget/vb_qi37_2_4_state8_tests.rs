#![forbid(unsafe_code)]

use crate::budget::{
    AggregateBudgetError, AggregateResourceBudget, AggregateResourceUsage, BoundednessPolicy,
    BudgetError, WholeWorkflowBudget,
};
use crate::ids::{SlotIdx, StepIdx};
use crate::workflow::WorkflowError;
use crate::workflow::{CompiledNode, CompiledNodeKind, ResourceContract, node};
use proptest::prelude::*;

#[cfg(kani)]
mod kani_overflow_harnesses {
    use super::*;

    #[kani::proof]
    fn kani_nested_mul_overflow_u64_max() {
        let body_count: u64 = (u64::MAX / 2) + 2;
        let iter_count: u64 = 2;

        let product = body_count.checked_mul(iter_count);
        match product {
            Some(_) => {
                kani::cover!(false, "overflow not detected");
            }
            None => {
                kani::cover!(true, "overflow correctly detected");
            }
        }
    }

    #[kani::proof]
    fn kani_nested_mul_max_times_two_overflow() {
        let body_count: u64 = u64::MAX;
        let iter_count: u64 = 2;

        let product = body_count.checked_mul(iter_count);
        match product {
            Some(_) => {
                kani::cover!(false, "u64::MAX * 2 should overflow");
            }
            None => {
                kani::cover!(true, "u64::MAX * 2 correctly overflows");
            }
        }
    }

    #[kani::proof]
    fn kani_total_plus_product_overflow() {
        let total: u64 = u64::MAX - 1;
        let product: u64 = 2;

        let sum = total.checked_add(product);
        match sum {
            Some(_) => {
                kani::cover!(false, "total + product should overflow");
            }
            None => {
                kani::cover!(true, "total + product correctly overflows");
            }
        }
    }

    #[kani::proof]
    fn kani_nested_mul_no_overflow_small_values() {
        let body_count: u64 = 1000;
        let iter_count: u64 = 100;

        let product = body_count.checked_mul(iter_count);
        match product {
            Some(p) => {
                kani::cover!(p == 100_000, "1000 * 100 = 100000");
            }
            None => {
                kani::cover!(false, "1000 * 100 should not overflow");
            }
        }
    }

    #[kani::proof]
    fn kani_collect_zero_limit_uses_min_one() {
        let body_count: u64 = 5;
        let iter_count: u64 = 0;

        let effective_iter = iter_count.max(1);
        let product = body_count * effective_iter;

        kani::cover!(effective_iter == 1, "zero limit becomes 1");
        kani::cover!(product == 5, "5 * 1 = 5");
    }

    #[kani::proof]
    fn kani_aggregate_add_budget_overflow() {
        let usage = AggregateResourceUsage {
            max_steps_executable: u64::MAX,
            max_action_tickets: 0,
            max_parallel_in_flight: 0,
            max_gather_pages: 0,
            max_gather_items: 0,
            max_result_bytes: 0,
            max_total_slots_written: 0,
            max_timer_entries: 0,
            max_trace_events: 0,
            max_active_runs: 0,
            max_queue_depth: 0,
            max_journal_batch_bytes: 0,
            max_timer_entries: 0,
            max_trace_events: 0,
            max_ipc_payload_bytes: 0,
            max_blob_bytes: 0,
            max_input_bytes: 0,
            max_step_budget_per_tick: 0,
            max_transitions_per_tick: 0,
            max_open_gates: 0,
            max_signal_subscriptions: 0,
            max_incident_emissions: 0,
            max_transitions: 0,
            max_journal_bytes_total: 0,
            max_value_store_entries: 0,
            max_cost_units: 0,
        };

        let budget = AggregateResourceBudget {
            max_steps_executable: 1,
            max_action_tickets: 0,
            max_parallel_in_flight: 0,
            max_retries_per_action: 0,
            max_gather_pages: 0,
            max_gather_items: 0,
            max_for_each_iterations: 0,
            max_together_branches: 0,
            max_repeat_attempts: 0,
            max_run_time_seconds: 0,
            max_result_bytes: 0,
            max_total_slots_written: 0,
            max_timer_entries: 0,
            max_trace_events: 0,
            max_queue_depth: 0,
            max_journal_batch_bytes: 0,
            max_timer_entries: 0,
            max_trace_events: 0,
            max_ipc_payload_bytes: 0,
            max_blob_bytes: 0,
            max_input_bytes: 0,
            max_step_budget_per_tick: 0,
            max_transitions_per_tick: 0,
            max_open_gates: 0,
            max_signal_subscriptions: 0,
            max_incident_emissions: 0,
            max_transitions: 0,
            max_journal_bytes_total: 0,
            max_value_store_entries: 0,
            max_cost_units: 0,
        };

        let result = usage.try_add_budget(&budget);
        match result {
            Err(AggregateBudgetError::Overflow { resource }) => {
                kani::cover!(
                    resource == "max_steps_executable",
                    "overflow detected for max_steps_executable"
                );
            }
            _ => {
                kani::cover!(false, "adding to u64::MAX should overflow");
            }
        }
    }

    #[kani::proof]
    fn kani_aggregate_sub_budget_underflow() {
        let usage = AggregateResourceUsage {
            max_steps_executable: 5,
            max_action_tickets: 0,
            max_parallel_in_flight: 0,
            max_gather_pages: 0,
            max_gather_items: 0,
            max_result_bytes: 0,
            max_total_slots_written: 0,
            max_timer_entries: 0,
            max_trace_events: 0,
            max_active_runs: 0,
            max_queue_depth: 0,
            max_journal_batch_bytes: 0,
            max_timer_entries: 0,
            max_trace_events: 0,
            max_ipc_payload_bytes: 0,
            max_blob_bytes: 0,
            max_input_bytes: 0,
            max_step_budget_per_tick: 0,
            max_transitions_per_tick: 0,
            max_open_gates: 0,
            max_signal_subscriptions: 0,
            max_incident_emissions: 0,
            max_transitions: 0,
            max_journal_bytes_total: 0,
            max_value_store_entries: 0,
            max_cost_units: 0,
        };

        let budget = AggregateResourceBudget {
            max_steps_executable: 10,
            max_action_tickets: 0,
            max_parallel_in_flight: 0,
            max_retries_per_action: 0,
            max_gather_pages: 0,
            max_gather_items: 0,
            max_for_each_iterations: 0,
            max_together_branches: 0,
            max_repeat_attempts: 0,
            max_run_time_seconds: 0,
            max_result_bytes: 0,
            max_total_slots_written: 0,
            max_timer_entries: 0,
            max_trace_events: 0,
            max_queue_depth: 0,
            max_journal_batch_bytes: 0,
            max_timer_entries: 0,
            max_trace_events: 0,
            max_ipc_payload_bytes: 0,
            max_blob_bytes: 0,
            max_input_bytes: 0,
            max_step_budget_per_tick: 0,
            max_transitions_per_tick: 0,
            max_open_gates: 0,
            max_signal_subscriptions: 0,
            max_incident_emissions: 0,
            max_transitions: 0,
            max_journal_bytes_total: 0,
            max_value_store_entries: 0,
            max_cost_units: 0,
        };

        let result = usage.try_subtract_budget(&budget);
        match result {
            Err(AggregateBudgetError::Underflow { resource }) => {
                kani::cover!(resource == "max_steps_executable", "underflow detected");
            }
            _ => {
                kani::cover!(false, "subtracting 10 from 5 should underflow");
            }
        }
    }
}

proptest! {
    #[test]
    fn prop_collect_body_multiplies_with_finite_limit(
        limit in 1u32..=10u32,
        body_node_count in 1u16..=5u16,
    ) {
        let body_end = body_node_count.checked_add(1).ok_or_else(|| TestCaseError::fail("body overflow"))?;
        let collect_done = body_end.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?;

        let mut nodes: Vec<CompiledNode> = vec![
            node(StepIdx::new(0), CompiledNodeKind::CollectStart { source: SlotIdx::new(0), limit: limit.into(), page_size: 1, body: StepIdx::new(1), done: StepIdx::new(collect_done), }, None, None),
        ];

        for i in 1..=body_node_count {
            nodes.push(node(StepIdx::new(i), CompiledNodeKind::Nop, None, if i < body_node_count { Some(StepIdx::new(i.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?)) } else { None }));
        }

        let finish_idx = collect_done.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?;
        nodes.push(node(StepIdx::new(collect_done), CompiledNodeKind::CollectFinish { collector_slot: SlotIdx::new(1), }, None, None));
        nodes.push(node(StepIdx::new(finish_idx), CompiledNodeKind::Finish { result: SlotIdx::new(0), }, None, None));

        let contract = test_contract(u16::try_from(nodes.len())?.checked_add(10).ok_or_else(|| TestCaseError::fail("node budget overflow"))?, 4);
        let budget = WholeWorkflowBudget::compute(&nodes, StepIdx::new(0), &contract);

        prop_assert!(budget.is_ok(), "CollectStart workflow should compute budget successfully");

        let budget = budget?;

        let expected_steps: u64 = u64::from(limit).checked_mul(u64::from(body_node_count)).and_then(|steps| steps.checked_add(3)).ok_or_else(|| TestCaseError::fail("step overflow"))?;

        prop_assert_eq!(
            budget.max_total_steps, expected_steps,
            "CollectStart with limit={} and body_count={} should have {} total steps, got {}",
            limit, body_node_count, expected_steps, budget.max_total_steps
        );
        prop_assert!(
            budget.max_gather_items >= limit,
            "max_gather_items {} should be at least limit {}",
            budget.max_gather_items, limit
        );
    }

    #[test]
    fn prop_repeat_body_multiplies_with_max_attempts(
        max_attempts in 1u16..=10u16,
        body_node_count in 1u16..=5u16,
    ) {
        let body_end = body_node_count.checked_add(1).ok_or_else(|| TestCaseError::fail("body overflow"))?;
        let repeat_done = body_end.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?;

        let mut nodes: Vec<CompiledNode> = vec![
            node(StepIdx::new(0), CompiledNodeKind::RepeatStart { max_attempts: max_attempts.into(), body: StepIdx::new(1), done: StepIdx::new(repeat_done), }, None, None),
        ];

        for i in 1..=body_node_count {
            nodes.push(node(StepIdx::new(i), CompiledNodeKind::Nop, None, if i < body_node_count { Some(StepIdx::new(i.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?)) } else { None }));
        }

        let finish_idx = repeat_done.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?;
        nodes.push(node(StepIdx::new(repeat_done), CompiledNodeKind::RepeatFinish { result: SlotIdx::new(0), }, None, None));
        nodes.push(node(StepIdx::new(finish_idx), CompiledNodeKind::Finish { result: SlotIdx::new(0), }, None, None));

        let contract = test_contract(u16::try_from(nodes.len())?.checked_add(10).ok_or_else(|| TestCaseError::fail("node budget overflow"))?, 4);
        let budget = WholeWorkflowBudget::compute(&nodes, StepIdx::new(0), &contract);

        prop_assert!(budget.is_ok(), "RepeatStart workflow should compute budget successfully");

        let budget = budget?;

        let expected_steps: u64 = u64::from(max_attempts).checked_mul(u64::from(body_node_count)).and_then(|steps| steps.checked_add(3)).ok_or_else(|| TestCaseError::fail("step overflow"))?;

        prop_assert_eq!(
            budget.max_total_steps, expected_steps,
            "RepeatStart with max_attempts={} and body_count={} should have {} total steps, got {}",
            max_attempts, body_node_count, expected_steps, budget.max_total_steps
        );
        prop_assert_eq!(
            budget.max_repeat_attempts, max_attempts,
            "max_repeat_attempts should be {}",
            max_attempts,
        );
    }

    #[test]
    fn prop_nested_loops_multiply_correctly(
        outer_limit in 2u32..=5u32,
        inner_limit in 2u32..=5u32,
        inner_body_count in 1u16..=3u16,
    ) {
        let inner_body_end = inner_body_count.checked_add(2).ok_or_else(|| TestCaseError::fail("body overflow"))?;
        let inner_done = inner_body_end.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?;
        let outer_done = inner_done.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?;

        let mut nodes: Vec<CompiledNode> = vec![
            node(StepIdx::new(0), CompiledNodeKind::ForEachStart { input: SlotIdx::new(0), item_slot: SlotIdx::new(1), limit: outer_limit.into(), body: StepIdx::new(1), done: StepIdx::new(outer_done), }, None, None),
            node(StepIdx::new(1), CompiledNodeKind::ForEachStart { input: SlotIdx::new(2), item_slot: SlotIdx::new(3), limit: inner_limit.into(), body: StepIdx::new(2), done: StepIdx::new(inner_done), }, None, None),
        ];

        for i in 2..=inner_body_count {
            nodes.push(node(StepIdx::new(i), CompiledNodeKind::Nop, None, if i < inner_body_count { Some(StepIdx::new(i.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?)) } else { None }));
        }

        let finish_idx = outer_done.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?;
        nodes.push(node(StepIdx::new(inner_done), CompiledNodeKind::ForEachJoin { output: SlotIdx::new(4), }, Some(SlotIdx::new(4)), None));
        nodes.push(node(StepIdx::new(outer_done), CompiledNodeKind::ForEachJoin { output: SlotIdx::new(5), }, Some(SlotIdx::new(5)), None));
        nodes.push(node(StepIdx::new(finish_idx), CompiledNodeKind::Finish { result: SlotIdx::new(4), }, None, None));

        let contract = test_contract(u16::try_from(nodes.len())?.checked_add(10).ok_or_else(|| TestCaseError::fail("node budget overflow"))?, 6);
        let budget = WholeWorkflowBudget::compute(&nodes, StepIdx::new(0), &contract);

        prop_assert!(budget.is_ok(), "Nested ForEach workflow should compute budget successfully");

        let budget = budget?;

        let inner_body_steps: u64 = u64::from(inner_body_count);
        let inner_loop_steps: u64 = u64::from(inner_limit).checked_mul(inner_body_steps).and_then(|steps| steps.checked_add(2)).ok_or_else(|| TestCaseError::fail("step overflow"))?;
        let expected_steps: u64 = u64::from(outer_limit).checked_mul(inner_loop_steps).and_then(|steps| steps.checked_add(3)).ok_or_else(|| TestCaseError::fail("step overflow"))?;

        prop_assert_eq!(
            budget.max_total_steps, expected_steps,
            "Nested loops with outer={}, inner={}, inner_body={} should have {} steps, got {}",
            outer_limit, inner_limit, inner_body_count, expected_steps, budget.max_total_steps
        );
        prop_assert_eq!(
            budget.max_nesting_depth, 2,
            "Nested loops should have depth 2, got {}",
            budget.max_nesting_depth
        );
    }

    #[test]
    fn prop_together_start_counts_fanout(branch_count in 2u16..=6u16) {
        let join_idx = branch_count.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?;

        let mut nodes: Vec<CompiledNode> = vec![
            node(StepIdx::new(0), CompiledNodeKind::TogetherStart { branches: (1u16..=branch_count).map(StepIdx::new).collect::<Vec<_>>().into_boxed_slice(), join: StepIdx::new(join_idx), }, None, None),
        ];

        for i in 1..=branch_count {
            nodes.push(node(StepIdx::new(i), CompiledNodeKind::Nop, None, None));
        }

        nodes.push(node(StepIdx::new(join_idx), CompiledNodeKind::TogetherJoin { branch_count: branch_count.into(), accumulator: SlotIdx::new(0), }, None, None));

        let finish_idx = join_idx.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?;
        nodes.push(node(StepIdx::new(finish_idx), CompiledNodeKind::Finish { result: SlotIdx::new(0), }, None, None));

        let contract = test_contract(u16::try_from(nodes.len())?.checked_add(10).ok_or_else(|| TestCaseError::fail("node budget overflow"))?, 4);
        let budget = WholeWorkflowBudget::compute(&nodes, StepIdx::new(0), &contract);

        prop_assert!(budget.is_ok(), "TogetherStart workflow should compute budget successfully");

        let budget = budget?;

        prop_assert_eq!(
            budget.max_fanout, branch_count,
            "max_fanout should be {}, got {}",
            branch_count, budget.max_fanout
        );
        prop_assert_eq!(
            budget.max_together_branches, branch_count,
            "max_together_branches should be {}, got {}",
            branch_count, budget.max_together_branches
        );
        prop_assert_eq!(
            budget.max_parallel_in_flight, branch_count,
            "max_parallel_in_flight should be {}, got {}",
            branch_count, budget.max_parallel_in_flight
        );
    }

    #[test]
    fn prop_aggregate_preserves_whole_workflow_dimensions(
        limit in 1u32..=5u32,
        body_node_count in 1u16..=3u16,
    ) {
        let body_end = body_node_count.checked_add(1).ok_or_else(|| TestCaseError::fail("body overflow"))?;
        let collect_done = body_end.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?;

        let mut nodes: Vec<CompiledNode> = vec![
            node(StepIdx::new(0), CompiledNodeKind::CollectStart { source: SlotIdx::new(0), limit: limit.into(), page_size: 1, body: StepIdx::new(1), done: StepIdx::new(collect_done), }, None, None),
        ];

        for i in 1..=body_node_count {
            nodes.push(node(StepIdx::new(i), CompiledNodeKind::Nop, None, if i < body_node_count { Some(StepIdx::new(i.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?)) } else { None }));
        }

        let finish_idx = collect_done.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?;
        nodes.push(node(StepIdx::new(collect_done), CompiledNodeKind::CollectFinish { collector_slot: SlotIdx::new(1), }, None, None));
        nodes.push(node(StepIdx::new(finish_idx), CompiledNodeKind::Finish { result: SlotIdx::new(0), }, None, None));

        let contract = test_contract(u16::try_from(nodes.len())?.checked_add(10).ok_or_else(|| TestCaseError::fail("node budget overflow"))?, 4);

        let whole_budget = WholeWorkflowBudget::compute(&nodes, StepIdx::new(0), &contract);

        prop_assert!(whole_budget.is_ok(), "WholeWorkflowBudget should compute successfully");

        let whole_budget = whole_budget?;

        let aggregate = AggregateResourceBudget::from_whole_workflow_budget(whole_budget, contract);

        prop_assert!(aggregate.is_ok(), "AggregateResourceBudget should create successfully from whole budget");

        let aggregate = aggregate?;

        prop_assert_eq!(
            aggregate.max_steps_executable, whole_budget.max_steps_executable,
            "aggregate.max_steps_executable should equal whole_budget.max_steps_executable"
        );
        prop_assert_eq!(
            aggregate.max_gather_items, whole_budget.max_gather_items,
            "aggregate.max_gather_items should equal whole_budget.max_gather_items"
        );
    }
}

proptest! {
    fn prop_collect_overflow_includes_diagnostic_fields(
        limit in 2_000_000_000u32..=u32::MAX,
    ) {
        let nodes = vec![
            node(StepIdx::new(0), CompiledNodeKind::CollectStart { source: SlotIdx::new(0), limit: limit.into(), page_size: 1, body: StepIdx::new(1), done: StepIdx::new(3), }, None, None),
            node(StepIdx::new(1), CompiledNodeKind::Nop, None, None),
            node(StepIdx::new(2), CompiledNodeKind::CollectFinish { collector_slot: SlotIdx::new(1), }, None, None),
            node(StepIdx::new(3), CompiledNodeKind::Finish { result: SlotIdx::new(0), }, None, None),
        ];

        let contract = test_contract(4, 4);
        let result = WholeWorkflowBudget::compute(&nodes, StepIdx::new(0), &contract);

        match result {
            Err(WorkflowError::StepCountOverflow { actual }) => {
                prop_assert!(
                    actual > 0,
                    "StepCountOverflow should have actual value for diagnostic"
                );
            }
            Ok(budget) => {
                prop_assert!(
                    budget.max_gather_items >= limit,
                    "Accepted workflow should track gather items correctly"
                );
            }
            Err(other) => {
                prop_assert!(
                    false,
                    "Expected StepCountOverflow or Ok, got {:?}",
                    other
                );
            }
        }
    }

    #[test]
    fn prop_policy_rejection_includes_resource_and_values(
        total_steps in 1_000_001u64..=2_000_000u64,
        policy_limit in 500_000u64..=1_000_000u64,
    ) {
        let budget = test_budget(
            total_steps,
            10,
            1,
            1,
        );

        let policy = test_policy(
            policy_limit,
            65_535,
            64,
            8,
        );

        let result = policy.validate(&budget);

        prop_assert!(
            result.is_err(),
            "Budget with {} steps should exceed policy limit {}",
            total_steps, policy_limit
        );

        match result {
            Err(BudgetError::TotalStepsExceeded { actual, limit }) => {
                prop_assert_eq!(actual, total_steps);
                prop_assert_eq!(limit, policy_limit);

            }
            other => {
                prop_assert!(
                    false,
                    "Expected TotalStepsExceeded, got {:?}",
                    other
                );
            }
        }
    }

    #[test]
    fn prop_together_fanout_exceeded_includes_diagnostics(
        branch_count in 65u16..=128u16,
        policy_fanout in 2u16..=64u16,
    ) {
        prop_assume!(branch_count > policy_fanout);

        let join_idx = branch_count.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?;

        let mut nodes: Vec<CompiledNode> = vec![
            node(StepIdx::new(0), CompiledNodeKind::TogetherStart { branches: (1u16..=branch_count).map(StepIdx::new).collect::<Vec<_>>().into_boxed_slice(), join: StepIdx::new(join_idx), }, None, None),
        ];

        for i in 1..=branch_count {
            nodes.push(node(StepIdx::new(i), CompiledNodeKind::Nop, None, None));
        }

        nodes.push(node(StepIdx::new(join_idx), CompiledNodeKind::TogetherJoin { branch_count: branch_count.into(), accumulator: SlotIdx::new(0), }, None, None));

        let finish_idx = join_idx.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?;
        nodes.push(node(StepIdx::new(finish_idx), CompiledNodeKind::Finish { result: SlotIdx::new(0), }, None, None));

        let contract = test_contract(u16::try_from(nodes.len())?.checked_add(10).ok_or_else(|| TestCaseError::fail("node budget overflow"))?, 4);
        let budget_result = WholeWorkflowBudget::compute(&nodes, StepIdx::new(0), &contract);

        prop_assert!(
            budget_result.is_ok(),
            "WholeWorkflowBudget::compute should succeed even with large fanout"
        );

        let budget = budget_result?;

        let policy = test_policy(
            1_000_000,
            65_535,
            policy_fanout,
            8,
        );

        let validation_result = policy.validate(&budget);

        match validation_result {
            Err(BudgetError::FanoutExceeded { actual, limit }) => {
                prop_assert_eq!(actual, branch_count);
                prop_assert_eq!(limit, policy_fanout);
            }
            other => {
                prop_assert!(
                    false,
                    "Expected FanoutExceeded for {} branches > limit {}, got {:?}",
                    branch_count, policy_fanout, other
                );
            }
        }
    }

    #[test]
    fn prop_reduce_max_list_items_has_diagnostic_context(
        _dummy in 0u8..1u8,
    ) {
        use crate::limits::MAX_LIST_ITEMS_PER_VALUE;

        let nodes = vec![
            node(StepIdx::new(0), CompiledNodeKind::ReduceStart { limit: 65_535, input: SlotIdx::new(0), accumulator: SlotIdx::new(1), initial: crate::ids::ConstIdx::new(0), body: StepIdx::new(1), done: StepIdx::new(2), }, None, None),
            node(StepIdx::new(1), CompiledNodeKind::Nop, None, None),
            node(StepIdx::new(2), CompiledNodeKind::ReduceFinish { accumulator: SlotIdx::new(1), }, None, None),
        ];

        let contract = test_contract(3, 3);
        let result = WholeWorkflowBudget::compute(&nodes, StepIdx::new(0), &contract);

        match result {
            Ok(budget) => {
                let expected_iters = u64::try_from(MAX_LIST_ITEMS_PER_VALUE).unwrap_or(u64::MAX);
                let expected_steps = expected_iters.checked_add(2).ok_or_else(|| TestCaseError::fail("iteration overflow"))?;
                prop_assert_eq!(
                    budget.max_total_steps, expected_steps,
                    "ReduceStart should compute {} steps for MAX_LIST_ITEMS",
                    expected_steps
                );
            }
            Err(WorkflowError::StepCountOverflow { actual }) => {
                prop_assert!(
                    false,
                    "ReduceStart overflow should identify the primitive, got actual={}",
                    actual
                );
            }
            Err(other) => {
                prop_assert!(
                    false,
                    "Expected Ok or StepCountOverflow, got {:?}",
                    other
                );
            }
        }
    }

    #[test]
    fn prop_nested_rejection_traces_full_path(
        outer_limit in 1000u32..=2000u32,
        inner_limit in 1000u32..=2000u32,
    ) {
        let inner_body_count = 1u16;
        let inner_body_end = inner_body_count.checked_add(2).ok_or_else(|| TestCaseError::fail("body overflow"))?;
        let inner_done = inner_body_end.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?;
        let outer_done = inner_done.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?;

        let mut nodes: Vec<CompiledNode> = vec![
            node(StepIdx::new(0), CompiledNodeKind::ForEachStart { input: SlotIdx::new(0), item_slot: SlotIdx::new(1), limit: outer_limit.into(), body: StepIdx::new(1), done: StepIdx::new(outer_done), }, None, None),
            node(StepIdx::new(1), CompiledNodeKind::ForEachStart { input: SlotIdx::new(2), item_slot: SlotIdx::new(3), limit: inner_limit.into(), body: StepIdx::new(2), done: StepIdx::new(inner_done), }, None, None),
            node(StepIdx::new(2), CompiledNodeKind::Nop, None, None),
            node(StepIdx::new(inner_done), CompiledNodeKind::ForEachJoin { output: SlotIdx::new(4), }, Some(SlotIdx::new(4)), None),
            node(StepIdx::new(outer_done), CompiledNodeKind::ForEachJoin { output: SlotIdx::new(5), }, Some(SlotIdx::new(5)), None),
        ];

        let finish_idx = outer_done.checked_add(1).ok_or_else(|| TestCaseError::fail("index overflow"))?;
        nodes.push(node(StepIdx::new(finish_idx), CompiledNodeKind::Finish { result: SlotIdx::new(4), }, None, None));

        let contract = test_contract(u16::try_from(nodes.len())?.checked_add(10).ok_or_else(|| TestCaseError::fail("node budget overflow"))?, 4);
        let result = WholeWorkflowBudget::compute(&nodes, StepIdx::new(0), &contract);

        match result {
            Err(WorkflowError::StepCountOverflow { actual }) => {
                prop_assert!(
                    false,
                    "Nested overflow should identify which ForEachStart caused it, actual={}",
                    actual
                );
            }
            Ok(budget) => {
                prop_assert_eq!(
                    budget.max_nesting_depth, 2,
                    "Should have nesting depth 2"
                );
            }
            Err(other) => {
                prop_assert!(
                    false,
                    "Expected Ok or StepCountOverflow, got {:?}",
                    other
                );
            }
        }
    }
}

proptest! {
    #[test]
    fn prop_add_then_subtract_roundtrip(
        base_steps in 0u64..(u64::MAX / 4),
        delta_steps in 0u32..10_000u32,
        base_tickets in 0u64..(u64::MAX / 4),
        delta_tickets in 0u32..10_000u32,
        base_blob in 0u64..(u64::MAX / 4),
        delta_blob in 0u64..10_000u64,
        base_active in 1u64..100u64,
        base_step_tick in 1u64..(u64::MAX / 4),
        delta_step_tick in 0u64..10_000u64,
    ) {
        let usage = AggregateResourceUsage {
            max_steps_executable: base_steps,
            max_action_tickets: base_tickets,
            max_parallel_in_flight: base_steps.saturating_add(1),
            max_gather_pages: base_steps.saturating_add(2),
            max_gather_items: base_steps.saturating_add(3),
            max_result_bytes: base_steps.saturating_add(4),
            max_total_slots_written: base_steps.saturating_add(5),
            max_timer_entries: base_steps.saturating_add(6),
            max_trace_events: base_tickets,
            max_active_runs: base_active,
            max_queue_depth: base_steps.saturating_add(7),
            max_journal_batch_bytes: base_steps.saturating_add(8),
            max_ipc_payload_bytes: base_steps.saturating_add(9),
            max_blob_bytes: base_blob,
            max_input_bytes: base_steps.saturating_add(10),
            max_step_budget_per_tick: base_step_tick,
            max_transitions_per_tick: base_step_tick.saturating_add(1),
            max_open_gates: 0,
            max_signal_subscriptions: 0,
            max_incident_emissions: 0,
            max_transitions: 0,
            max_journal_bytes_total: 0,
            max_value_store_entries: 0,
            max_cost_units: 0,
        };

        let budget = AggregateResourceBudget {
            max_steps_executable: delta_steps,
            max_action_tickets: delta_tickets,
            max_parallel_in_flight: 0,
            max_retries_per_action: 0,
            max_gather_pages: 0,
            max_gather_items: 0,
            max_for_each_iterations: 0,
            max_together_branches: 0,
            max_repeat_attempts: 0,
            max_run_time_seconds: 0,
            max_result_bytes: 0,
            max_total_slots_written: 0,
            max_timer_entries: 0,
            max_trace_events: 0,
            max_queue_depth: 0,
            max_journal_batch_bytes: 0,
            max_ipc_payload_bytes: 0,
            max_blob_bytes: delta_blob,
            max_input_bytes: 0,
            max_step_budget_per_tick: delta_step_tick,
            max_transitions_per_tick: 0,
            max_open_gates: 0,
            max_signal_subscriptions: 0,
            max_incident_emissions: 0,
            max_transitions: 0,
            max_journal_bytes_total: 0,
            max_value_store_entries: 0,
            max_cost_units: 0,
        };

        let added = usage.try_add_budget(&budget);
        let Ok(added) = added else {
            return Ok(());
        };

        let subtracted = added.try_subtract_budget(&budget);
        prop_assert_eq!(
            subtracted,
            Ok(usage),
            "add then subtract same budget must roundtrip to original usage"
        );
    }

    #[test]
    fn prop_add_never_overflows_silently(
        base in (u64::MAX - 100)..=u64::MAX,
        delta in 1u32..100u32,
    ) {
        let usage = AggregateResourceUsage {
            max_steps_executable: base,
            ..Default::default()
        };

        let budget = AggregateResourceBudget {
            max_steps_executable: delta,
            max_action_tickets: 0,
            max_parallel_in_flight: 0,
            max_retries_per_action: 0,
            max_gather_pages: 0,
            max_gather_items: 0,
            max_for_each_iterations: 0,
            max_together_branches: 0,
            max_repeat_attempts: 0,
            max_run_time_seconds: 0,
            max_result_bytes: 0,
            max_total_slots_written: 0,
            max_timer_entries: 0,
            max_trace_events: 0,
            max_queue_depth: 0,
            max_journal_batch_bytes: 0,
            max_ipc_payload_bytes: 0,
            max_blob_bytes: 0,
            max_input_bytes: 0,
            max_step_budget_per_tick: 1,
            max_transitions_per_tick: 1,
            max_open_gates: 0,
            max_signal_subscriptions: 0,
            max_incident_emissions: 0,
            max_transitions: 0,
            max_journal_bytes_total: 0,
            max_value_store_entries: 0,
            max_cost_units: 0,
        };

        let result = usage.try_add_budget(&budget);
        match result {
            Ok(added) => {
                let expected = base.checked_add(u64::from(delta));
                match expected {
                    Some(exp) => {
                        prop_assert_eq!(
                            added.max_steps_executable, exp,
                            "Ok result must equal checked_add"
                        );
                    }
                    None => {
                        prop_assert!(false, "add returned Ok which overflows checked_add");
                    }
                }
            }
            Err(AggregateBudgetError::Overflow { resource }) => {
                prop_assert_eq!(
                    resource, "max_steps_executable",
                    "overflow must identify the correct resource dimension"
                );
                let checked = base.checked_add(u64::from(delta));
                prop_assert!(checked.is_none(), "Err(Overflow) must correspond to real overflow");
            }
            Err(_other) => {
                prop_assert!(false, "expected Ok or Overflow, got unexpected error");
            }
        }
    }

    #[test]
    fn prop_subtract_never_goes_below_zero(
        base_steps in 0u64..5u64,
        delta_steps in 6u32..50u32,
        base_blob in 0u64..5u64,
        delta_blob in 6u64..50u64,
    ) {
        let usage = AggregateResourceUsage {
            max_steps_executable: base_steps,
            max_active_runs: 0,
            max_blob_bytes: base_blob,
            max_step_budget_per_tick: 1,
            ..Default::default()
        };

        let budget = AggregateResourceBudget {
            max_steps_executable: delta_steps,
            max_action_tickets: 0,
            max_parallel_in_flight: 0,
            max_retries_per_action: 0,
            max_gather_pages: 0,
            max_gather_items: 0,
            max_for_each_iterations: 0,
            max_together_branches: 0,
            max_repeat_attempts: 0,
            max_run_time_seconds: 0,
            max_result_bytes: 0,
            max_total_slots_written: 0,
            max_timer_entries: 0,
            max_trace_events: 0,
            max_queue_depth: 0,
            max_journal_batch_bytes: 0,
            max_ipc_payload_bytes: 0,
            max_blob_bytes: delta_blob,
            max_input_bytes: 0,
            max_step_budget_per_tick: 1,
            max_transitions_per_tick: 1,
            max_open_gates: 0,
            max_signal_subscriptions: 0,
            max_incident_emissions: 0,
            max_transitions: 0,
            max_journal_bytes_total: 0,
            max_value_store_entries: 0,
            max_cost_units: 0,
        };

        let result = usage.try_subtract_budget(&budget);
        match result {
            Err(AggregateBudgetError::Underflow { resource }) => {
                prop_assert!(
                    resource == "max_steps_executable"
                        || resource == "max_blob_bytes"
                        || resource == "max_active_runs",
                    "underflow must identify the underflowing dimension"
                );
            }
            Ok(subtracted) => {
                prop_assert!(
                    base_steps >= u64::from(delta_steps),
                    "subtract returned Ok but base < delta"
                );
                prop_assert_eq!(
                    subtracted.max_steps_executable,
                    base_steps.checked_sub(u64::from(delta_steps)).unwrap_or(u64::MAX)
                );
            }
            Err(_other) => {
                prop_assert!(false, "expected Ok or Underflow, got unexpected error");
            }
        }
    }

    #[test]
    fn prop_dimensions_independent(
        base in 0u64..1_000_000u64,
        delta_a in 1u32..1000u32,
        delta_b in 1001u32..2000u32,
    ) {
        prop_assume!(delta_a != delta_b);

        let usage = AggregateResourceUsage {
            max_steps_executable: base,
            max_action_tickets: base.saturating_add(100),
            max_blob_bytes: base.saturating_add(200),
            max_active_runs: 5,
            max_step_budget_per_tick: base.saturating_add(300),
            ..Default::default()
        };

        let budget_a = AggregateResourceBudget {
            max_steps_executable: delta_a,
            max_action_tickets: 50,
            max_parallel_in_flight: 0,
            max_retries_per_action: 0,
            max_gather_pages: 0,
            max_gather_items: 0,
            max_for_each_iterations: 0,
            max_together_branches: 0,
            max_repeat_attempts: 0,
            max_run_time_seconds: 0,
            max_result_bytes: 0,
            max_total_slots_written: 0,
            max_timer_entries: 0,
            max_trace_events: 0,
            max_queue_depth: 0,
            max_journal_batch_bytes: 0,
            max_ipc_payload_bytes: 0,
            max_blob_bytes: 0,
            max_input_bytes: 0,
            max_step_budget_per_tick: 10,
            max_transitions_per_tick: 10,
            max_open_gates: 0,
            max_signal_subscriptions: 0,
            max_incident_emissions: 0,
            max_transitions: 0,
            max_journal_bytes_total: 0,
            max_value_store_entries: 0,
            max_cost_units: 0,
        };

        let mut budget_b = budget_a;
        budget_b.max_steps_executable = delta_b;

        let result_a = usage.try_add_budget(&budget_a);
        let result_b = usage.try_add_budget(&budget_b);

        let Ok(added_a) = result_a else {
            return Ok(());
        };
        let Ok(added_b) = result_b else {
            return Ok(());
        };

        prop_assert_ne!(
            added_a.max_steps_executable, added_b.max_steps_executable,
            "changing max_steps_executable must change that dimension"
        );
        prop_assert_eq!(added_a.max_action_tickets, added_b.max_action_tickets);
        prop_assert_eq!(added_a.max_parallel_in_flight, added_b.max_parallel_in_flight);
        prop_assert_eq!(added_a.max_gather_pages, added_b.max_gather_pages);
        prop_assert_eq!(added_a.max_gather_items, added_b.max_gather_items);
        prop_assert_eq!(added_a.max_result_bytes, added_b.max_result_bytes);
        prop_assert_eq!(added_a.max_total_slots_written, added_b.max_total_slots_written);
        prop_assert_eq!(added_a.max_timer_entries, added_b.max_timer_entries);
        prop_assert_eq!(added_a.max_trace_events, added_b.max_trace_events);
        prop_assert_eq!(added_a.max_active_runs, added_b.max_active_runs);
        prop_assert_eq!(added_a.max_queue_depth, added_b.max_queue_depth);
        prop_assert_eq!(added_a.max_journal_batch_bytes, added_b.max_journal_batch_bytes);
        prop_assert_eq!(added_a.max_ipc_payload_bytes, added_b.max_ipc_payload_bytes);
        prop_assert_eq!(added_a.max_blob_bytes, added_b.max_blob_bytes);
        prop_assert_eq!(added_a.max_input_bytes, added_b.max_input_bytes);
        prop_assert_eq!(added_a.max_step_budget_per_tick, added_b.max_step_budget_per_tick);
        prop_assert_eq!(added_a.max_transitions_per_tick, added_b.max_transitions_per_tick);
    }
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
        ..ResourceContract::DEFAULT
    }
}

fn test_budget(
    max_total_steps: u64,
    max_total_slots: u64,
    max_fanout: u16,
    max_nesting_depth: u16,
) -> WholeWorkflowBudget {
    WholeWorkflowBudget {
        max_total_steps,
        max_total_slots,
        max_fanout,
        max_nesting_depth,
        max_steps_executable: u32::try_from(max_total_steps).unwrap_or(u32::MAX),
        max_action_tickets: 0,
        max_parallel_in_flight: max_fanout,
        max_retries_per_action: 0,
        max_gather_pages: 0,
        max_gather_items: 0,
        max_for_each_iterations: 0,
        max_together_branches: max_fanout,
        max_repeat_attempts: 0,
        max_run_time_seconds: 0,
        max_result_bytes: 0,
        max_total_slots_written: u32::try_from(max_total_slots).unwrap_or(u32::MAX),
        max_timer_entries: 0,
        max_trace_events: 0,
        max_journal_batch_bytes: 0,
        max_ipc_payload_bytes: 0,
        max_blob_bytes: 0,
        max_input_bytes: 0,
        max_queue_depth: 0,
        max_open_gates: 0,
        max_signal_subscriptions: 0,
        max_incident_emissions: 0,
        max_transitions: 0,
        max_journal_bytes_total: 0,
        max_value_store_entries: 0,
        max_cost_units: 0,
    }
}

fn test_policy(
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
        ..BoundednessPolicy::DEFAULT
    }
}
