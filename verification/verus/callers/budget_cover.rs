const CALLS: [&str; 2] = ["budget_cover::judge", "budget_cover::covers"];

#[path = "crates/vb_runtime/src/recovery/full/admission.rs"]
mod admission {
fn validate_recovered_budget(
    admission: &crate::admission::RunAdmission,
    workflow: &CompiledWorkflow,
) -> RuntimeResult<()> {
    let Some(recorded) = admission.budget() else {
        return Err(cannot_resume_error("admission_budget_missing"));
    };
    let required = vb_core::AggregateResourceBudget::from_workflow(workflow)
        .map_err(|_| cannot_resume_error("admission_budget_invalid"))?;
    let recorded = recorded
        .with_loop_tickets(workflow)
        .map_err(|_| cannot_resume_error("admission_budget_invalid"))?;
    validate_recorded_budget_limits(&recorded, &required)
}

fn validate_recorded_budget_limits(
    recorded: &vb_core::AggregateResourceBudget,
    required: &vb_core::AggregateResourceBudget,
) -> RuntimeResult<()> {
    budget_cover::judge(&limits(recorded), &limits(required)).map_err(|refusal| {
        cannot_resume_error(match refusal {
            Refusal::RunTime => "admission_budget_lifetime_invalid",
            Refusal::Insufficient => "admission_budget_insufficient",
        })
    })
}

fn limits(budget: &vb_core::AggregateResourceBudget) -> Limits {
    macro_rules! all_of {
        ($($counted:ident)*) => {{
            let vb_core::AggregateResourceBudget { max_run_time_seconds, $($counted),* } = *budget;
            Limits { run_time: max_run_time_seconds, counted: [$(u64::from($counted)),*] }
        }};
    }
    all_of! {
        max_steps_executable max_action_tickets max_parallel_in_flight max_retries_per_action
        max_gather_pages max_gather_items max_for_each_iterations max_together_branches
        max_repeat_attempts max_result_bytes max_total_slots_written max_timer_entries
        max_trace_events max_queue_depth max_journal_batch_bytes max_ipc_payload_bytes
        max_blob_bytes max_input_bytes max_step_budget_per_tick max_transitions_per_tick
        max_open_gates max_signal_subscriptions max_incident_emissions max_transitions
        max_journal_bytes_total max_value_store_entries max_cost_units
    }
}

}
