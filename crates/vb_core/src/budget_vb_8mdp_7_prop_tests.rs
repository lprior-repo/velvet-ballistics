#![cfg(test)]
#![forbid(unsafe_code)]

use proptest::prelude::*;

use crate::budget::{
    AggregateResourceBudget, AggregateResourceCapacity, AggregateResourceUsage, BoundednessPolicy,
    WholeWorkflowBudget,
};
use crate::ids::{SlotIdx, StepIdx, WorkflowDigest};
use crate::workflow::{
    CompiledInputConstraint, CompiledInputSlot, CompiledNodeKind, CompiledWorkflow, InputSlotKind,
    ResourceContract, WorkflowError, WorkflowParts, node,
};

fn safe_u64() -> impl Strategy<Value = u64> {
    0u64..=u64::MAX / 4
}

fn safe_u32_max_u64() -> impl Strategy<Value = u64> {
    0u64..=u64::from(u32::MAX)
}

fn arb_usage() -> impl Strategy<Value = AggregateResourceUsage> {
    let l1 = (
        safe_u64(),
        safe_u64(),
        safe_u32_max_u64(),
        safe_u64(),
        safe_u64(),
        safe_u64(),
        safe_u64(),
    );
    let l2 = (safe_u64(), safe_u64(), safe_u64(), safe_u64(), safe_u64());
    let l3 = (safe_u64(), safe_u64(), safe_u64(), safe_u64(), safe_u64());

    (l1, l2, l3).prop_map(
        |((a1, a2, a3, a4, a5, a6, a7), (b1, b2, b3, b4, b5), (c1, c2, c3, c4, c5))| {
            AggregateResourceUsage {
                max_steps_executable: a1,
                max_action_tickets: a2,
                max_parallel_in_flight: a3,
                max_gather_pages: a4,
                max_gather_items: a5,
                max_result_bytes: a6,
                max_total_slots_written: a7,
                max_timer_entries: b1,
                max_trace_events: b2,
                max_active_runs: b3,
                max_queue_depth: b4,
                max_journal_batch_bytes: b5,
                max_ipc_payload_bytes: c1,
                max_blob_bytes: c2,
                max_input_bytes: c3,
                max_step_budget_per_tick: c4,
                max_transitions_per_tick: c5,
                max_open_gates: 0,
                max_signal_subscriptions: 0,
                max_incident_emissions: 0,
                max_transitions: 0,
                max_journal_bytes_total: 0,
                max_value_store_entries: 0,
                max_cost_units: 0,
            }
        },
    )
}

fn arb_budget() -> impl Strategy<Value = AggregateResourceBudget> {
    let l1 = (
        any::<u32>(),
        any::<u32>(),
        any::<u16>(),
        any::<u16>(),
        any::<u32>(),
        any::<u32>(),
        any::<u32>(),
    );
    let l2 = (
        any::<u16>(),
        any::<u16>(),
        safe_u64(),
        any::<u32>(),
        any::<u32>(),
        any::<u32>(),
        safe_u64(),
    );
    let l3 = (
        any::<u32>(),
        any::<u32>(),
        any::<u32>(),
        safe_u64(),
        any::<u32>(),
        (1u64..=1_000_000u64),
        (1u64..=1_000_000u64),
    );

    (l1, l2, l3).prop_map(
        |(
            (a1, a2, a3, a4, a5, a6, a7),
            (b1, b2, b3, b4, b5, b6, b7),
            (c1, c2, c3, c4, c5, c6, c7),
        )| {
            AggregateResourceBudget {
                max_steps_executable: a1,
                max_action_tickets: a2,
                max_parallel_in_flight: a3,
                max_retries_per_action: a4,
                max_gather_pages: a5,
                max_gather_items: a6,
                max_for_each_iterations: a7,
                max_together_branches: b1,
                max_repeat_attempts: b2,
                max_run_time_seconds: b3,
                max_result_bytes: b4,
                max_total_slots_written: b5,
                max_timer_entries: b6,
                max_trace_events: b7,
                max_queue_depth: c1,
                max_journal_batch_bytes: c2,
                max_ipc_payload_bytes: c3,
                max_blob_bytes: c4,
                max_input_bytes: c5,
                max_step_budget_per_tick: c6,
                max_transitions_per_tick: c7,
                max_open_gates: 0,
                max_signal_subscriptions: 0,
                max_incident_emissions: 0,
                max_transitions: 0,
                max_journal_bytes_total: 0,
                max_value_store_entries: 0,
                max_cost_units: 0,
            }
        },
    )
}

fn arb_capacity_larger_than(usage: &AggregateResourceUsage) -> AggregateResourceCapacity {
    AggregateResourceCapacity {
        max_steps_executable: usage.max_steps_executable.saturating_add(1_000_000),
        max_action_tickets: usage.max_action_tickets.saturating_add(1_000_000),
        max_parallel_in_flight: u32::try_from(
            usage.max_parallel_in_flight.saturating_add(1_000_000),
        )
        .unwrap_or(u32::MAX),
        max_gather_pages: usage.max_gather_pages.saturating_add(1_000_000),
        max_gather_items: usage.max_gather_items.saturating_add(1_000_000),
        max_result_bytes: usage.max_result_bytes.saturating_add(1_000_000),
        max_total_slots_written: usage.max_total_slots_written.saturating_add(1_000_000),
        max_timer_entries: usage.max_timer_entries.saturating_add(1_000_000),
        max_trace_events: usage.max_trace_events.saturating_add(1_000_000),
        max_active_runs: usage.max_active_runs.saturating_add(1_000_000),
        max_queue_depth: usage.max_queue_depth.saturating_add(1_000_000),
        max_journal_batch_bytes: usage.max_journal_batch_bytes.saturating_add(1_000_000),
        max_ipc_payload_bytes: usage.max_ipc_payload_bytes.saturating_add(1_000_000),
        max_blob_bytes: usage.max_blob_bytes.saturating_add(1_000_000),
        max_input_bytes: usage.max_input_bytes.saturating_add(1_000_000),
        max_step_budget_per_tick: usage.max_step_budget_per_tick.saturating_add(1_000_000),
        max_transitions_per_tick: usage.max_transitions_per_tick.saturating_add(1_000_000),
        max_open_gates: u64::MAX,
        max_signal_subscriptions: u64::MAX,
        max_incident_emissions: u64::MAX,
        max_transitions: u64::MAX,
        max_journal_bytes_total: u64::MAX,
        max_value_store_entries: u64::MAX,
        max_cost_units: u64::MAX,
        tenant_quota_cost_units: u64::MAX,
        global_quota_cost_units: u64::MAX,
    }
}

fn arb_capacity_smaller_than(usage: &AggregateResourceUsage) -> AggregateResourceCapacity {
    AggregateResourceCapacity {
        max_steps_executable: usage.max_steps_executable.saturating_sub(1),
        max_action_tickets: usage.max_action_tickets,
        max_parallel_in_flight: u32::try_from(usage.max_parallel_in_flight).unwrap_or(u32::MAX),
        max_gather_pages: usage.max_gather_pages,
        max_gather_items: usage.max_gather_items,
        max_result_bytes: usage.max_result_bytes,
        max_total_slots_written: usage.max_total_slots_written,
        max_timer_entries: usage.max_timer_entries,
        max_trace_events: usage.max_trace_events,
        max_active_runs: usage.max_active_runs,
        max_queue_depth: usage.max_queue_depth,
        max_journal_batch_bytes: usage.max_journal_batch_bytes,
        max_ipc_payload_bytes: usage.max_ipc_payload_bytes,
        max_blob_bytes: usage.max_blob_bytes,
        max_input_bytes: usage.max_input_bytes,
        max_step_budget_per_tick: usage.max_step_budget_per_tick,
        max_transitions_per_tick: usage.max_transitions_per_tick,
        max_open_gates: u64::MAX,
        max_signal_subscriptions: u64::MAX,
        max_incident_emissions: u64::MAX,
        max_transitions: u64::MAX,
        max_journal_bytes_total: u64::MAX,
        max_value_store_entries: u64::MAX,
        max_cost_units: u64::MAX,
        tenant_quota_cost_units: u64::MAX,
        global_quota_cost_units: u64::MAX,
    }
}

fn budget_zero() -> AggregateResourceBudget {
    AggregateResourceBudget {
        max_steps_executable: 0,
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
    }
}

fn minimal_nop_workflow() -> Result<CompiledWorkflow, WorkflowError> {
    let digest = WorkflowDigest::from_bytes([0x11; 32]);
    let finish = StepIdx::new(1);
    let nodes = Box::new([
        node(StepIdx::ZERO, CompiledNodeKind::Nop, None, Some(finish)),
        node(
            finish,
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
        name: Box::from("minimal_nop"),
        digest,
        slot_count: 1,
        symbols_count: 0,
        nodes,
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([Box::from("nop"), Box::from("finish")]),
        input_slots: Box::new([CompiledInputSlot {
            slot: SlotIdx::ZERO,
            kind: InputSlotKind::I64,
            constraint: CompiledInputConstraint::required(),
        }]),
    };
    CompiledWorkflow::try_from_parts(parts)
}

proptest! {

    #[test]
    fn try_add_budget_returns_ok_or_overflow(
        usage in arb_usage(),
        budget in arb_budget(),
    ) {
        let original = usage;
        let result = original.try_add_budget(&budget);
        match result {
            Ok(_new) => {
            }
            Err(ref e) => {
                prop_assert!(
                    matches!(e, crate::budget::AggregateBudgetError::Overflow { .. }),
                    "try_add_budget on reasonable values should only error with Overflow, got {e:?}"
                );
            }
        }
    }


    #[test]
    fn try_subtract_budget_returns_ok_or_underflow(
        usage in arb_usage(),
        budget in arb_budget(),
    ) {
        let original = usage;
        let result = original.try_subtract_budget(&budget);
        match result {
            Ok(_new) => {}
            Err(ref e) => {
                prop_assert!(
                    matches!(e, crate::budget::AggregateBudgetError::Underflow { .. }),
                    "try_subtract_budget should only error with Underflow, got {e:?}"
                );
            }
        }
    }


    #[test]
    fn usage_unchanged_on_add_overflow(
        usage in arb_usage(),
        budget in arb_budget(),
    ) {
        let budget = AggregateResourceBudget {
            max_steps_executable: budget.max_steps_executable.max(1),
            ..budget
        };
        let safe = AggregateResourceUsage {
            max_steps_executable: u64::MAX.saturating_sub(u64::from(budget.max_steps_executable)),
            ..usage
        };
        prop_assert_eq!(safe.try_add_budget(&budget)?.max_steps_executable, u64::MAX);

        let usage = AggregateResourceUsage {
            max_steps_executable: safe.max_steps_executable.saturating_add(1),
            ..safe
        };
        let original = usage;
        prop_assert_eq!(
            original.try_add_budget(&budget),
            Err(crate::budget::AggregateBudgetError::Overflow {
                resource: "max_steps_executable",
            })
        );
        prop_assert_eq!(original, usage, "original usage must be unchanged on Overflow");
    }

    #[test]
    fn usage_unchanged_on_sub_underflow(
        usage in arb_usage(),
        budget in arb_budget(),
    ) {
        let original = usage;
        let result = original.try_subtract_budget(&budget);
        if result.is_err() {
            prop_assert_eq!(original, usage,
                "original usage must be unchanged on Underflow");
        }
    }


    #[test]
    fn fits_within_ok_when_within_capacity(
        usage in arb_usage(),
    ) {
        let capacity = arb_capacity_larger_than(&usage);
        let result = usage.fits_within(&capacity);
        prop_assert!(result.is_ok(),
            "fits_within should be Ok when all dims are within capacity");
    }


    #[test]
    fn fits_within_err_when_usage_exceeds_capacity(
        usage in arb_usage(),
    ) {
        let usage_with_some = AggregateResourceUsage {
            max_active_runs: usage.max_active_runs.max(5),
            ..usage
        };
        let capacity = arb_capacity_smaller_than(&usage_with_some);
        if usage_with_some.max_steps_executable > capacity.max_steps_executable {
            let result = usage_with_some.fits_within(&capacity);
            prop_assert!(
                matches!(result, Err(crate::budget::AggregateBudgetError::CapacityExceeded { .. })),
                "fits_within should return CapacityExceeded when a dim exceeds"
            );
        }
    }


    #[test]
    fn whole_workflow_budget_compute_is_deterministic(
        seed_contract in arb_resource_contract_seed(),
    ) {
        let workflow = minimal_nop_workflow()
            .map_err(|err| TestCaseError::fail(format!("invalid Nop fixture: {err:?}")))?;
        let contract = ResourceContract {
            max_steps: seed_contract.max_steps,
            max_slots: seed_contract.max_slots,
            max_fanout: seed_contract.max_fanout,
            ..ResourceContract::DEFAULT
        };
        let result1 = WholeWorkflowBudget::compute(
            &workflow.to_parts().nodes,
            workflow.entry(),
            &contract,
        );
        let result2 = WholeWorkflowBudget::compute(
            &workflow.to_parts().nodes,
            workflow.entry(),
            &contract,
        );
        assert_eq!(result1, result2,
            "WholeWorkflowBudget::compute must be deterministic");
    }
}

#[derive(Debug)]
struct ResourceContractSeed {
    max_steps: u16,
    max_slots: u16,
    max_fanout: u16,
}

fn arb_resource_contract_seed() -> impl Strategy<Value = ResourceContractSeed> {
    ((1u16..=1000u16), (1u16..=1024u16), (1u16..=64u16)).prop_map(
        |(max_steps, max_slots, max_fanout)| ResourceContractSeed {
            max_steps,
            max_slots,
            max_fanout,
        },
    )
}

#[test]
fn try_add_budget_overflow_specific_dim() {
    let usage = AggregateResourceUsage {
        max_steps_executable: u64::MAX,
        ..AggregateResourceUsage::default()
    };
    let budget = AggregateResourceBudget {
        max_steps_executable: 1,
        max_step_budget_per_tick: 1,
        max_transitions_per_tick: 1,
        ..budget_zero()
    };
    let original = usage;
    let result = original.try_add_budget(&budget);
    assert!(
        matches!(
            result,
            Err(crate::budget::AggregateBudgetError::Overflow {
                resource: "max_steps_executable"
            })
        ),
        "expected Overflow on max_steps_executable, got {result:?}"
    );
    assert_eq!(original, usage, "original usage unchanged on overflow");
}

#[test]
fn try_subtract_budget_underflow_specific_dim() {
    let usage = AggregateResourceUsage::default();
    let budget = AggregateResourceBudget {
        max_steps_executable: 1,
        max_step_budget_per_tick: 1,
        max_transitions_per_tick: 1,
        ..budget_zero()
    };
    let original = usage;
    let result = original.try_subtract_budget(&budget);
    assert_eq!(
        result,
        Err(crate::budget::AggregateBudgetError::Underflow {
            resource: "max_steps_executable",
        }),
        "expected Underflow on max_steps_executable, got {result:?}"
    );
    assert_eq!(original, usage, "original usage unchanged on underflow");
}

#[test]
fn fits_within_capacity_exceeded_exact_fields() {
    let usage = AggregateResourceUsage {
        max_active_runs: 5,
        ..AggregateResourceUsage::default()
    };
    let capacity = AggregateResourceCapacity {
        max_steps_executable: u64::MAX,
        max_action_tickets: u64::MAX,
        max_parallel_in_flight: u32::MAX,
        max_gather_pages: u64::MAX,
        max_gather_items: u64::MAX,
        max_result_bytes: u64::MAX,
        max_total_slots_written: u64::MAX,
        max_timer_entries: u64::MAX,
        max_trace_events: u64::MAX,
        max_active_runs: 2,
        max_queue_depth: u64::MAX,
        max_journal_batch_bytes: u64::MAX,
        max_ipc_payload_bytes: u64::MAX,
        max_blob_bytes: u64::MAX,
        max_input_bytes: u64::MAX,
        max_step_budget_per_tick: u64::MAX,
        max_transitions_per_tick: u64::MAX,
        max_open_gates: u64::MAX,
        max_signal_subscriptions: u64::MAX,
        max_incident_emissions: u64::MAX,
        max_transitions: u64::MAX,
        max_journal_bytes_total: u64::MAX,
        max_value_store_entries: u64::MAX,
        max_cost_units: u64::MAX,
        tenant_quota_cost_units: u64::MAX,
        global_quota_cost_units: u64::MAX,
    };
    let result = usage.fits_within(&capacity);
    assert_eq!(
        result,
        Err(crate::budget::AggregateBudgetError::CapacityExceeded {
            resource: "max_active_runs",
            requested: 5,
            available: 2,
        }),
        "fits_within should report exact CapacityExceeded with correct dimensions"
    );
}

#[test]
fn try_add_budget_happy_path_increments_all_dims() -> Result<(), String> {
    let usage = AggregateResourceUsage::default();
    let budget = AggregateResourceBudget {
        max_steps_executable: 10,
        max_action_tickets: 5,
        max_step_budget_per_tick: 1,
        max_transitions_per_tick: 1,
        ..budget_zero()
    };
    let result = usage.try_add_budget(&budget);
    check_condition!(result.is_ok(), "try_add_budget should succeed: {result:?}");
    let new_usage = match result {
        Ok(u) => u,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    check_assert_eq!(
        new_usage.max_steps_executable,
        10,
        "max_steps_executable incremented"
    );
    check_assert_eq!(
        new_usage.max_action_tickets,
        5,
        "max_action_tickets incremented"
    );
    check_assert_eq!(
        new_usage.max_active_runs,
        1,
        "max_active_runs incremented by 1"
    );
    Ok(())
}

#[test]
fn budget_from_contract_default_is_constant() {
    let result_a = AggregateResourceBudget::from_whole_workflow_budget(
        WholeWorkflowBudget {
            max_total_steps: 0,
            max_total_slots: 0,
            max_fanout: 0,
            max_nesting_depth: 0,
            max_steps_executable: 0,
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
        },
        ResourceContract::DEFAULT,
    );
    let result_b = AggregateResourceBudget::from_whole_workflow_budget(
        WholeWorkflowBudget {
            max_total_steps: 0,
            max_total_slots: 0,
            max_fanout: 0,
            max_nesting_depth: 0,
            max_steps_executable: 0,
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
        },
        ResourceContract::DEFAULT,
    );
    assert_eq!(
        result_a, result_b,
        "from_whole_workflow_budget must be deterministic given same inputs"
    );
}

#[test]
fn whole_workflow_budget_compute_deterministic() -> Result<(), Box<dyn std::error::Error>> {
    let workflow = minimal_nop_workflow()?;
    let contract = ResourceContract::DEFAULT;
    let parts = workflow.to_parts();
    let r1 = WholeWorkflowBudget::compute(&parts.nodes, workflow.entry(), &contract);
    let r2 = WholeWorkflowBudget::compute(&parts.nodes, workflow.entry(), &contract);
    check_assert_eq!(r1, r2, "compute must be deterministic");
    check_assert_eq!(r1?.max_total_steps, 2);
    Ok(())
}

#[test]
fn check_policy_ok_when_within_bounds() {
    let usage = AggregateResourceUsage::default();
    let policy = BoundednessPolicy::DEFAULT;
    let result = usage.check_policy(&policy);
    assert!(
        result.is_ok(),
        "empty usage should be within default policy"
    );
}

#[test]
fn check_policy_policy_exceeded_when_over_limit() {
    let usage = AggregateResourceUsage {
        max_trace_events: BoundednessPolicy::DEFAULT.absolute_max_trace_events + 1,
        ..AggregateResourceUsage::default()
    };
    let policy = BoundednessPolicy::DEFAULT;
    let result = usage.check_policy(&policy);
    assert!(
        matches!(
            result,
            Err(crate::budget::AggregateBudgetError::PolicyExceeded { .. })
        ),
        "should return PolicyExceeded"
    );
}

#[test]
fn validate_aggregate_budget_ok_for_small_budget() {
    let budget = AggregateResourceBudget {
        max_steps_executable: 100,
        max_step_budget_per_tick: 100,
        max_transitions_per_tick: 100,
        ..budget_zero()
    };
    let policy = BoundednessPolicy::DEFAULT;
    let result = crate::budget::validate_aggregate_budget(&budget, &policy);
    assert!(result.is_ok(), "small budget should pass validation");
}
