use super::{compute, group};
use vb_core::budget::WholeWorkflowBudget;

const EXPECTED: WholeWorkflowBudget = WholeWorkflowBudget {
    max_total_steps: 9,
    max_total_slots: 1024,
    max_fanout: 2,
    max_nesting_depth: 1,
    max_steps_executable: 32768,
    max_action_tickets: 3,
    max_parallel_in_flight: 2,
    max_retries_per_action: 3,
    max_gather_pages: 0,
    max_gather_items: 0,
    max_for_each_iterations: 3,
    max_together_branches: 0,
    max_repeat_attempts: 0,
    max_run_time_seconds: 2_592_000,
    max_result_bytes: 262144,
    max_total_slots_written: 1024,
    max_timer_entries: 0,
    max_trace_events: 36,
    max_journal_batch_bytes: 1048576,
    max_queue_depth: 1024,
    max_ipc_payload_bytes: 1048576,
    max_blob_bytes: 16777216,
    max_input_bytes: 1048576,
    max_open_gates: 0,
    max_signal_subscriptions: 0,
    max_incident_emissions: 9,
    max_transitions: 36,
    max_journal_bytes_total: 37748736,
    max_value_store_entries: 66568,
    max_cost_units: 12,
};

#[test]
fn complete_budget_dimensions_match_contract() -> Result<(), Box<dyn std::error::Error>> {
    check_assert_eq!(compute(&group(Some(3), 2))?, EXPECTED);
    Ok(())
}

#[test]
fn retry_caps_accept_equality_and_reject_one_less() -> Result<(), Box<dyn std::error::Error>> {
    use super::{BoundednessPolicy, BudgetError};
    let budget = compute(&group(Some(3), 2))?;
    let mut policy = BoundednessPolicy {
        absolute_max_trace_events: 36,
        absolute_max_journal_bytes_total: 37_748_736,
        ..BoundednessPolicy::DEFAULT
    };
    check_assert_eq!(policy.validate(&budget), Ok(()));
    policy.absolute_max_trace_events = 35;
    check_assert_eq!(
        policy.validate(&budget),
        Err(BudgetError::TraceEventsExceeded {
            actual: 36,
            limit: 35
        })
    );
    policy.absolute_max_trace_events = 36;
    policy.absolute_max_journal_bytes_total = 37_748_735;
    check_assert_eq!(
        policy.validate(&budget),
        Err(BudgetError::JournalBytesTotalExceeded {
            actual: 37_748_736,
            limit: 37_748_735
        })
    );
    Ok(())
}

#[test]
fn retry_envelope_exact_u64_and_typed_overflow() -> Result<(), Box<dyn std::error::Error>> {
    use super::{ResourceContract, StepIdx, WorkflowError};
    let contract = ResourceContract {
        max_retry_attempts: 640,
        max_journal_batch_bytes: u32::MAX,
        ..ResourceContract::DEFAULT
    };
    // This group has 2 * limit + 3 steps. 6_700_417 * 641 = 2^32 + 1.
    let run =
        |limit| WholeWorkflowBudget::compute(&group(Some(limit), 1), StepIdx::new(0), &contract);
    check_assert_eq!(
        run(3_350_207).map(|b| (b.max_trace_events, b.max_journal_bytes_total)),
        Ok((4_294_967_297, u64::MAX))
    );
    check_assert_eq!(
        run(3_350_208),
        Err(WorkflowError::StepCountOverflow { actual: u64::MAX })
    );
    Ok(())
}
