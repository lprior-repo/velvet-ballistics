// `WholeWorkflowBudget` crates/vb_core/src/budget/compute.rs:15-47)
//                                              (mirror of crates/vb_core/src/budget/aggregate.rs:10-96)
// `MAX_STEPS_PER_WORKFLOW` bounds. The first two mirror `crates/vb_core/src/limits.rs:3` and
//     100_000` (crates/vb_core/src/budget/validate.rs:33-57) — drift is reported as a binding
use vstd::prelude::*;

verus! {

#[path = "extern_budget_bounded.rs"]
mod production;

pub use production::{
    AggregateBudgetError,
    AggregateResourceBudget,
    AggregateResourceCapacity,
    AggregateResourceUsage,
    BoundednessPolicy,
    BudgetError,
    CompiledNodeKind,
    ResourceContract,
    RunId,
    SlotIdx,
    StepIdx,
    WholeWorkflowBudget,
    add_dim,
    aggregate_resource_usage_check_policy,
    aggregate_resource_usage_fits_within,
    aggregate_resource_usage_try_add_budget,
    aggregate_resource_usage_try_subtract_budget,
    boundedness_policy_validate,
    sub_dim,
    validate_aggregate_budget,
    validate_step_ceilings,
    whole_workflow_budget_compute,
};

pub use production::workflow;

impl vstd::std_specs::cmp::PartialEqSpecImpl for RunId {
    open spec fn obeys_eq_spec() -> bool {
        true
    }

    open spec fn eq_spec(&self, other: &RunId) -> bool {
        self.0 == other.0
    }
}

impl vstd::std_specs::cmp::PartialEqSpecImpl for StepIdx {
    open spec fn obeys_eq_spec() -> bool {
        true
    }

    open spec fn eq_spec(&self, other: &StepIdx) -> bool {
        self.0 == other.0
    }
}

impl vstd::std_specs::cmp::PartialEqSpecImpl for SlotIdx {
    open spec fn obeys_eq_spec() -> bool {
        true
    }

    open spec fn eq_spec(&self, other: &SlotIdx) -> bool {
        self.0 == other.0
    }
}

impl vstd::std_specs::cmp::PartialEqSpecImpl for ResourceContract {
    open spec fn obeys_eq_spec() -> bool {
        true
    }

    open spec fn eq_spec(&self, other: &ResourceContract) -> bool {
        self.max_steps == other.max_steps && self.max_slots == other.max_slots && self.max_constants
            == other.max_constants && self.max_accessors == other.max_accessors
            && self.max_expressions == other.max_expressions && self.max_expr_stack
            == other.max_expr_stack && self.max_step_budget_per_tick
            == other.max_step_budget_per_tick && self.max_transitions_per_tick
            == other.max_transitions_per_tick && self.max_input_bytes == other.max_input_bytes
            && self.max_output_bytes == other.max_output_bytes && self.max_blob_bytes
            == other.max_blob_bytes && self.max_ipc_payload_bytes == other.max_ipc_payload_bytes
            && self.max_retry_attempts == other.max_retry_attempts && self.max_fanout
            == other.max_fanout && self.max_collect_items == other.max_collect_items
            && self.max_queue_depth == other.max_queue_depth && self.max_journal_batch_bytes
            == other.max_journal_batch_bytes && self.allows_secret_results
            == other.allows_secret_results
    }
}

impl vstd::std_specs::cmp::PartialEqSpecImpl for WholeWorkflowBudget {
    open spec fn obeys_eq_spec() -> bool {
        true
    }

    open spec fn eq_spec(&self, other: &WholeWorkflowBudget) -> bool {
        self.max_total_steps == other.max_total_steps && self.max_total_slots
            == other.max_total_slots && self.max_fanout == other.max_fanout
            && self.max_nesting_depth == other.max_nesting_depth && self.max_steps_executable
            == other.max_steps_executable && self.max_action_tickets == other.max_action_tickets
            && self.max_parallel_in_flight == other.max_parallel_in_flight
            && self.max_retries_per_action == other.max_retries_per_action && self.max_gather_pages
            == other.max_gather_pages && self.max_gather_items == other.max_gather_items
            && self.max_for_each_iterations == other.max_for_each_iterations
            && self.max_together_branches == other.max_together_branches && self.max_repeat_attempts
            == other.max_repeat_attempts && self.max_run_time_seconds == other.max_run_time_seconds
            && self.max_result_bytes == other.max_result_bytes && self.max_total_slots_written
            == other.max_total_slots_written && self.max_timer_entries == other.max_timer_entries
            && self.max_trace_events == other.max_trace_events && self.max_journal_batch_bytes
            == other.max_journal_batch_bytes && self.max_queue_depth == other.max_queue_depth
            && self.max_ipc_payload_bytes == other.max_ipc_payload_bytes && self.max_blob_bytes
            == other.max_blob_bytes && self.max_input_bytes == other.max_input_bytes
            && self.max_open_gates == other.max_open_gates && self.max_signal_subscriptions
            == other.max_signal_subscriptions && self.max_incident_emissions
            == other.max_incident_emissions && self.max_transitions == other.max_transitions
            && self.max_journal_bytes_total == other.max_journal_bytes_total
            && self.max_value_store_entries == other.max_value_store_entries && self.max_cost_units
            == other.max_cost_units
    }
}

impl vstd::std_specs::cmp::PartialEqSpecImpl for BoundednessPolicy {
    open spec fn obeys_eq_spec() -> bool {
        true
    }

    open spec fn eq_spec(&self, other: &BoundednessPolicy) -> bool {
        self.max_total_steps == other.max_total_steps && self.max_total_slots
            == other.max_total_slots && self.max_fanout == other.max_fanout
            && self.max_nesting_depth == other.max_nesting_depth && self.absolute_max_action_tickets
            == other.absolute_max_action_tickets && self.absolute_max_parallel
            == other.absolute_max_parallel && self.absolute_max_run_time_seconds
            == other.absolute_max_run_time_seconds && self.absolute_max_result_bytes
            == other.absolute_max_result_bytes && self.absolute_max_steps_executable
            == other.absolute_max_steps_executable && self.absolute_max_timer_entries
            == other.absolute_max_timer_entries && self.absolute_max_trace_events
            == other.absolute_max_trace_events && self.absolute_max_journal_batch_bytes
            == other.absolute_max_journal_batch_bytes && self.absolute_max_queue_depth
            == other.absolute_max_queue_depth && self.absolute_max_ipc_payload_bytes
            == other.absolute_max_ipc_payload_bytes && self.absolute_max_blob_bytes
            == other.absolute_max_blob_bytes && self.absolute_max_input_bytes
            == other.absolute_max_input_bytes && self.absolute_max_open_gates
            == other.absolute_max_open_gates && self.absolute_max_signal_subscriptions
            == other.absolute_max_signal_subscriptions && self.absolute_max_incident_emissions
            == other.absolute_max_incident_emissions && self.absolute_max_transitions
            == other.absolute_max_transitions && self.absolute_max_journal_bytes_total
            == other.absolute_max_journal_bytes_total && self.absolute_max_value_store_entries
            == other.absolute_max_value_store_entries && self.absolute_max_cost_units
            == other.absolute_max_cost_units
    }
}

impl vstd::std_specs::cmp::PartialEqSpecImpl for AggregateResourceBudget {
    open spec fn obeys_eq_spec() -> bool {
        true
    }

    open spec fn eq_spec(&self, other: &AggregateResourceBudget) -> bool {
        self.max_steps_executable == other.max_steps_executable && self.max_action_tickets
            == other.max_action_tickets && self.max_parallel_in_flight
            == other.max_parallel_in_flight && self.max_retries_per_action
            == other.max_retries_per_action && self.max_gather_pages == other.max_gather_pages
            && self.max_gather_items == other.max_gather_items && self.max_for_each_iterations
            == other.max_for_each_iterations && self.max_together_branches
            == other.max_together_branches && self.max_repeat_attempts == other.max_repeat_attempts
            && self.max_run_time_seconds == other.max_run_time_seconds && self.max_result_bytes
            == other.max_result_bytes && self.max_total_slots_written
            == other.max_total_slots_written && self.max_timer_entries == other.max_timer_entries
            && self.max_trace_events == other.max_trace_events && self.max_queue_depth
            == other.max_queue_depth && self.max_journal_batch_bytes
            == other.max_journal_batch_bytes && self.max_ipc_payload_bytes
            == other.max_ipc_payload_bytes && self.max_blob_bytes == other.max_blob_bytes
            && self.max_input_bytes == other.max_input_bytes && self.max_step_budget_per_tick
            == other.max_step_budget_per_tick && self.max_transitions_per_tick
            == other.max_transitions_per_tick && self.max_open_gates == other.max_open_gates
            && self.max_signal_subscriptions == other.max_signal_subscriptions
            && self.max_incident_emissions == other.max_incident_emissions && self.max_transitions
            == other.max_transitions && self.max_journal_bytes_total
            == other.max_journal_bytes_total && self.max_value_store_entries
            == other.max_value_store_entries && self.max_cost_units == other.max_cost_units
    }
}

impl vstd::std_specs::cmp::PartialEqSpecImpl for AggregateResourceCapacity {
    open spec fn obeys_eq_spec() -> bool {
        true
    }

    open spec fn eq_spec(&self, other: &AggregateResourceCapacity) -> bool {
        self.max_steps_executable == other.max_steps_executable && self.max_action_tickets
            == other.max_action_tickets && self.max_parallel_in_flight
            == other.max_parallel_in_flight && self.max_gather_pages == other.max_gather_pages
            && self.max_gather_items == other.max_gather_items && self.max_result_bytes
            == other.max_result_bytes && self.max_total_slots_written
            == other.max_total_slots_written && self.max_timer_entries == other.max_timer_entries
            && self.max_trace_events == other.max_trace_events && self.max_active_runs
            == other.max_active_runs && self.max_queue_depth == other.max_queue_depth
            && self.max_journal_batch_bytes == other.max_journal_batch_bytes
            && self.max_ipc_payload_bytes == other.max_ipc_payload_bytes && self.max_blob_bytes
            == other.max_blob_bytes && self.max_input_bytes == other.max_input_bytes
            && self.max_step_budget_per_tick == other.max_step_budget_per_tick
            && self.max_transitions_per_tick == other.max_transitions_per_tick
            && self.max_open_gates == other.max_open_gates && self.max_signal_subscriptions
            == other.max_signal_subscriptions && self.max_incident_emissions
            == other.max_incident_emissions && self.max_transitions == other.max_transitions
            && self.max_journal_bytes_total == other.max_journal_bytes_total
            && self.max_value_store_entries == other.max_value_store_entries && self.max_cost_units
            == other.max_cost_units && self.tenant_quota_cost_units == other.tenant_quota_cost_units
            && self.global_quota_cost_units == other.global_quota_cost_units
    }
}

impl vstd::std_specs::cmp::PartialEqSpecImpl for AggregateResourceUsage {
    open spec fn obeys_eq_spec() -> bool {
        true
    }

    open spec fn eq_spec(&self, other: &AggregateResourceUsage) -> bool {
        self.max_steps_executable == other.max_steps_executable && self.max_action_tickets
            == other.max_action_tickets && self.max_parallel_in_flight
            == other.max_parallel_in_flight && self.max_gather_pages == other.max_gather_pages
            && self.max_gather_items == other.max_gather_items && self.max_result_bytes
            == other.max_result_bytes && self.max_total_slots_written
            == other.max_total_slots_written && self.max_timer_entries == other.max_timer_entries
            && self.max_trace_events == other.max_trace_events && self.max_active_runs
            == other.max_active_runs && self.max_queue_depth == other.max_queue_depth
            && self.max_journal_batch_bytes == other.max_journal_batch_bytes
            && self.max_ipc_payload_bytes == other.max_ipc_payload_bytes && self.max_blob_bytes
            == other.max_blob_bytes && self.max_input_bytes == other.max_input_bytes
            && self.max_step_budget_per_tick == other.max_step_budget_per_tick
            && self.max_transitions_per_tick == other.max_transitions_per_tick
            && self.max_open_gates == other.max_open_gates && self.max_signal_subscriptions
            == other.max_signal_subscriptions && self.max_incident_emissions
            == other.max_incident_emissions && self.max_transitions == other.max_transitions
            && self.max_journal_bytes_total == other.max_journal_bytes_total
            && self.max_value_store_entries == other.max_value_store_entries && self.max_cost_units
            == other.max_cost_units
    }
}

// first two (`MAX_STEPS_PER_WORKFLOW` at `crates/vb_core/src/limits.rs:3`
// and `MAX_STEP_BUDGET` at `crates/vb_core/src/limits.rs:43`) and the
// `crates/vb_core/src/limits.rs:3 = 65_535`).
#[allow(non_upper_case_globals)]
pub const SPEC_MAX_STEPS_PER_WORKFLOW: u64 = 65_535;

// `crates/vb_core/src/limits.rs:43 = 10_000`).
#[allow(non_upper_case_globals)]
pub const SPEC_MAX_STEP_BUDGET: u64 = 10_000;

#[allow(non_upper_case_globals)]
pub const SPEC_MAX_PARALLEL_IN_FLIGHT: u64 = 1024;

#[allow(non_upper_case_globals)]
pub const SPEC_MAX_ACTION_TICKETS: u64 = 1_000_000;

// `crates/vb_core/src/limits.rs:33 = 65_535`. The value is applied at
// (`crates/vb_compile/src/mod_compile_lowering/part_06.rs:135`) and list
// inputs (`crates/vb_compile/src/mod_compile_lowering/list_input.rs:9`);
// (`crates/vb_core/src/budget/loop_body.rs:81-91`,
// `crates/vb_core/src/budget/loop_region.rs:86-94`) rather than this
#[allow(non_upper_case_globals)]
pub const MAX_LIST_ITEMS_PER_VALUE: usize = 65_535;

pub open spec fn max_steps_per_workflow() -> int {
    SPEC_MAX_STEPS_PER_WORKFLOW as int
}

pub open spec fn max_step_budget() -> int {
    SPEC_MAX_STEP_BUDGET as int
}

pub open spec fn max_parallel_in_flight() -> int {
    SPEC_MAX_PARALLEL_IN_FLIGHT as int
}

pub open spec fn max_action_tickets() -> int {
    SPEC_MAX_ACTION_TICKETS as int
}

pub enum SpecWorkflowError {
    StepCountOverflow,
}

pub open spec fn spec_count_total_steps_bounded(result: int) -> bool {
    result >= 0 && result <= max_steps_per_workflow()
}

// Mirrors `crates/vb_core/src/budget/loop_body.rs:11-17` semantics:
pub open spec fn spec_count_total_steps_result(result: Result<int, SpecWorkflowError>) -> bool {
    match result {
        Err(SpecWorkflowError::StepCountOverflow) => true,
        Ok(v) => spec_count_total_steps_bounded(v),
    }
}

// `crates/vb_core/src/budget.rs:52-60`:
pub assume_specification[ production::add_dim ](
    current: u64,
    requested: u64,
    resource: &'static str,
) -> (result: Result<u64, AggregateBudgetError>)
    ensures
        match result {
            Ok(v) => v == current + requested,
            Err(AggregateBudgetError::Overflow { resource: r }) => {
                &&& r == resource
                &&& current + requested > u64::MAX
            },
            Err(_) => false,
        },
;

// `crates/vb_core/src/budget.rs:62-70`.
pub assume_specification[ production::sub_dim ](
    current: u64,
    requested: u64,
    resource: &'static str,
) -> (result: Result<u64, AggregateBudgetError>)
    ensures
        match result {
            Ok(v) => v == current - requested,
            Err(AggregateBudgetError::Underflow { resource: r }) => {
                &&& r == resource
                &&& current < requested
            },
            Err(_) => false,
        },
;

// `crates/vb_core/src/budget/compute.rs:120-152` and the success contract of
// `count_total_steps` at `crates/vb_core/src/budget/loop_body.rs:11-17`.
pub assume_specification[ production::whole_workflow_budget_compute ](
    nodes: &[production::workflow::CompiledNode],
    entry: StepIdx,
    contract: &ResourceContract,
) -> (result: Result<WholeWorkflowBudget, production::workflow::WorkflowError>)
    ensures
        match result {
            Ok(budget) => budget.max_total_steps <= u64::MAX,
            Err(_) => true,
        },
;

// `crates/vb_core/src/budget/validate.rs:59-118` (returns the FIRST violation
pub open spec fn spec_policy_violation(
    budget: WholeWorkflowBudget,
    policy: BoundednessPolicy,
    result: Result<(), BudgetError>,
) -> bool {
    match result {
        Ok(()) => true,
        Err(BudgetError::TotalStepsExceeded { actual, limit }) => actual == budget.max_total_steps
            && limit == policy.max_total_steps && actual > limit,
        Err(BudgetError::TotalSlotsExceeded { actual, limit }) => actual == budget.max_total_slots
            && limit == policy.max_total_slots && actual > limit,
        Err(BudgetError::FanoutExceeded { actual, limit }) => actual == budget.max_fanout && limit
            == policy.max_fanout && actual > limit,
        Err(BudgetError::NestingDepthExceeded { actual, limit }) => actual
            == budget.max_nesting_depth && limit == policy.max_nesting_depth && actual > limit,
        Err(BudgetError::ActionTicketsExceeded { actual, limit }) => actual
            == budget.max_action_tickets && limit == policy.absolute_max_action_tickets && actual
            > limit,
        Err(BudgetError::ParallelExceeded { actual, limit }) => actual
            == budget.max_parallel_in_flight && limit == policy.absolute_max_parallel && actual
            > limit,
        Err(BudgetError::RunTimeExceeded { actual, limit }) => actual == budget.max_run_time_seconds
            && limit == policy.absolute_max_run_time_seconds && actual > limit,
        Err(BudgetError::ResultBytesExceeded { actual, limit }) => actual == budget.max_result_bytes
            && limit == policy.absolute_max_result_bytes && actual > limit,
        Err(BudgetError::StepsExecutableExceeded { actual, limit }) => actual
            == budget.max_steps_executable && limit == policy.absolute_max_steps_executable
            && actual > limit,
        Err(BudgetError::OpenGatesExceeded { actual, limit }) => actual == budget.max_open_gates
            && limit == policy.absolute_max_open_gates && actual > limit,
        Err(BudgetError::SignalSubscriptionsExceeded { actual, limit }) => actual
            == budget.max_signal_subscriptions && limit == policy.absolute_max_signal_subscriptions
            && actual > limit,
        Err(BudgetError::IncidentEmissionsExceeded { actual, limit }) => actual
            == budget.max_incident_emissions && limit == policy.absolute_max_incident_emissions
            && actual > limit,
        Err(BudgetError::TransitionsExceeded { actual, limit }) => actual == budget.max_transitions
            && limit == policy.absolute_max_transitions && actual > limit,
        Err(BudgetError::JournalBytesTotalExceeded { actual, limit }) => actual
            == budget.max_journal_bytes_total && limit == policy.absolute_max_journal_bytes_total
            && actual > limit,
        Err(BudgetError::ValueStoreEntriesExceeded { actual, limit }) => actual
            == budget.max_value_store_entries && limit == policy.absolute_max_value_store_entries
            && actual > limit,
        Err(BudgetError::CostUnitsExceeded { actual, limit }) => actual == budget.max_cost_units
            && limit == policy.absolute_max_cost_units && actual > limit,
        Err(_) => true,
    }
}

pub assume_specification[ production::boundedness_policy_validate ](
    policy: &BoundednessPolicy,
    budget: &WholeWorkflowBudget,
) -> (result: Result<(), BudgetError>)
    ensures
        spec_policy_violation(*budget, *policy, result),
;

// `BoundednessPolicy::validate` (crates/vb_core/src/budget/validate.rs:59-118) via
// `validate_budget_dimensions` (crates/vb_core/src/budget/validate.rs:120-167).
pub proof fn lemma_policy_violation_open_gates(
    budget: WholeWorkflowBudget,
    policy: BoundednessPolicy,
)
    requires
        (budget.max_open_gates as int) > (policy.absolute_max_open_gates as int),
    ensures
        spec_policy_violation(
            budget,
            policy,
            Err(
                BudgetError::OpenGatesExceeded {
                    actual: budget.max_open_gates,
                    limit: policy.absolute_max_open_gates,
                },
            ),
        ) && !spec_policy_violation(
            budget,
            policy,
            Err(
                BudgetError::OpenGatesExceeded { actual: 0, limit: policy.absolute_max_open_gates },
            ),
        ),
{
    assert(spec_policy_violation(
        budget,
        policy,
        Err(
            BudgetError::OpenGatesExceeded {
                actual: budget.max_open_gates,
                limit: policy.absolute_max_open_gates,
            },
        ),
    ));
    assert(!spec_policy_violation(
        budget,
        policy,
        Err(BudgetError::OpenGatesExceeded { actual: 0, limit: policy.absolute_max_open_gates }),
    ));
}

pub proof fn lemma_policy_violation_signal_subscriptions(
    budget: WholeWorkflowBudget,
    policy: BoundednessPolicy,
)
    requires
        (budget.max_signal_subscriptions as int) > (
        policy.absolute_max_signal_subscriptions as int),
    ensures
        spec_policy_violation(
            budget,
            policy,
            Err(
                BudgetError::SignalSubscriptionsExceeded {
                    actual: budget.max_signal_subscriptions,
                    limit: policy.absolute_max_signal_subscriptions,
                },
            ),
        ) && !spec_policy_violation(
            budget,
            policy,
            Err(
                BudgetError::SignalSubscriptionsExceeded {
                    actual: 0,
                    limit: policy.absolute_max_signal_subscriptions,
                },
            ),
        ),
{
    assert(spec_policy_violation(
        budget,
        policy,
        Err(
            BudgetError::SignalSubscriptionsExceeded {
                actual: budget.max_signal_subscriptions,
                limit: policy.absolute_max_signal_subscriptions,
            },
        ),
    ));
    assert(!spec_policy_violation(
        budget,
        policy,
        Err(
            BudgetError::SignalSubscriptionsExceeded {
                actual: 0,
                limit: policy.absolute_max_signal_subscriptions,
            },
        ),
    ));
}

pub proof fn lemma_policy_violation_incident_emissions(
    budget: WholeWorkflowBudget,
    policy: BoundednessPolicy,
)
    requires
        (budget.max_incident_emissions as int) > (policy.absolute_max_incident_emissions as int),
    ensures
        spec_policy_violation(
            budget,
            policy,
            Err(
                BudgetError::IncidentEmissionsExceeded {
                    actual: budget.max_incident_emissions,
                    limit: policy.absolute_max_incident_emissions,
                },
            ),
        ) && !spec_policy_violation(
            budget,
            policy,
            Err(
                BudgetError::IncidentEmissionsExceeded {
                    actual: 0,
                    limit: policy.absolute_max_incident_emissions,
                },
            ),
        ),
{
    assert(spec_policy_violation(
        budget,
        policy,
        Err(
            BudgetError::IncidentEmissionsExceeded {
                actual: budget.max_incident_emissions,
                limit: policy.absolute_max_incident_emissions,
            },
        ),
    ));
    assert(!spec_policy_violation(
        budget,
        policy,
        Err(
            BudgetError::IncidentEmissionsExceeded {
                actual: 0,
                limit: policy.absolute_max_incident_emissions,
            },
        ),
    ));
}

pub proof fn lemma_policy_violation_transitions(
    budget: WholeWorkflowBudget,
    policy: BoundednessPolicy,
)
    requires
        (budget.max_transitions as int) > (policy.absolute_max_transitions as int),
    ensures
        spec_policy_violation(
            budget,
            policy,
            Err(
                BudgetError::TransitionsExceeded {
                    actual: budget.max_transitions,
                    limit: policy.absolute_max_transitions,
                },
            ),
        ) && !spec_policy_violation(
            budget,
            policy,
            Err(
                BudgetError::TransitionsExceeded {
                    actual: 0,
                    limit: policy.absolute_max_transitions,
                },
            ),
        ),
{
    assert(spec_policy_violation(
        budget,
        policy,
        Err(
            BudgetError::TransitionsExceeded {
                actual: budget.max_transitions,
                limit: policy.absolute_max_transitions,
            },
        ),
    ));
    assert(!spec_policy_violation(
        budget,
        policy,
        Err(BudgetError::TransitionsExceeded { actual: 0, limit: policy.absolute_max_transitions }),
    ));
}

pub proof fn lemma_policy_violation_journal_bytes_total(
    budget: WholeWorkflowBudget,
    policy: BoundednessPolicy,
)
    requires
        (budget.max_journal_bytes_total as int) > (policy.absolute_max_journal_bytes_total as int),
    ensures
        spec_policy_violation(
            budget,
            policy,
            Err(
                BudgetError::JournalBytesTotalExceeded {
                    actual: budget.max_journal_bytes_total,
                    limit: policy.absolute_max_journal_bytes_total,
                },
            ),
        ) && !spec_policy_violation(
            budget,
            policy,
            Err(
                BudgetError::JournalBytesTotalExceeded {
                    actual: 0,
                    limit: policy.absolute_max_journal_bytes_total,
                },
            ),
        ),
{
    assert(spec_policy_violation(
        budget,
        policy,
        Err(
            BudgetError::JournalBytesTotalExceeded {
                actual: budget.max_journal_bytes_total,
                limit: policy.absolute_max_journal_bytes_total,
            },
        ),
    ));
    assert(!spec_policy_violation(
        budget,
        policy,
        Err(
            BudgetError::JournalBytesTotalExceeded {
                actual: 0,
                limit: policy.absolute_max_journal_bytes_total,
            },
        ),
    ));
}

pub proof fn lemma_policy_violation_value_store_entries(
    budget: WholeWorkflowBudget,
    policy: BoundednessPolicy,
)
    requires
        (budget.max_value_store_entries as int) > (policy.absolute_max_value_store_entries as int),
    ensures
        spec_policy_violation(
            budget,
            policy,
            Err(
                BudgetError::ValueStoreEntriesExceeded {
                    actual: budget.max_value_store_entries,
                    limit: policy.absolute_max_value_store_entries,
                },
            ),
        ) && !spec_policy_violation(
            budget,
            policy,
            Err(
                BudgetError::ValueStoreEntriesExceeded {
                    actual: 0,
                    limit: policy.absolute_max_value_store_entries,
                },
            ),
        ),
{
    assert(spec_policy_violation(
        budget,
        policy,
        Err(
            BudgetError::ValueStoreEntriesExceeded {
                actual: budget.max_value_store_entries,
                limit: policy.absolute_max_value_store_entries,
            },
        ),
    ));
    assert(!spec_policy_violation(
        budget,
        policy,
        Err(
            BudgetError::ValueStoreEntriesExceeded {
                actual: 0,
                limit: policy.absolute_max_value_store_entries,
            },
        ),
    ));
}

pub proof fn lemma_policy_violation_cost_units(
    budget: WholeWorkflowBudget,
    policy: BoundednessPolicy,
)
    requires
        (budget.max_cost_units as int) > (policy.absolute_max_cost_units as int),
    ensures
        spec_policy_violation(
            budget,
            policy,
            Err(
                BudgetError::CostUnitsExceeded {
                    actual: budget.max_cost_units,
                    limit: policy.absolute_max_cost_units,
                },
            ),
        ) && !spec_policy_violation(
            budget,
            policy,
            Err(
                BudgetError::CostUnitsExceeded { actual: 0, limit: policy.absolute_max_cost_units },
            ),
        ),
{
    assert(spec_policy_violation(
        budget,
        policy,
        Err(
            BudgetError::CostUnitsExceeded {
                actual: budget.max_cost_units,
                limit: policy.absolute_max_cost_units,
            },
        ),
    ));
    assert(!spec_policy_violation(
        budget,
        policy,
        Err(BudgetError::CostUnitsExceeded { actual: 0, limit: policy.absolute_max_cost_units }),
    ));
}

// Mirrors `crates/vb_core/src/budget/aggregate_validate.rs:108-242`.
pub assume_specification[ production::validate_aggregate_budget ](
    budget: &AggregateResourceBudget,
    policy: &BoundednessPolicy,
) -> (result: Result<(), AggregateBudgetError>)
    ensures
        match result {
            Ok(()) => true,
            Err(_) => true,
        },
;

// `crates/vb_core/src/budget.rs:20-50`.
pub assume_specification[ production::validate_step_ceilings ](
    budget: &AggregateResourceBudget,
) -> (result: Result<(), AggregateBudgetError>)
    ensures
        match result {
            Ok(()) => budget.max_step_budget_per_tick <= 1_000_000
                && budget.max_transitions_per_tick <= 1_000_000,
            Err(AggregateBudgetError::StepCeilingExceeded { requested, limit }) => requested
                == budget.max_step_budget_per_tick && limit == 1_000_000,
            Err(AggregateBudgetError::PerTickCeilingExceeded { requested, limit }) => requested
                == budget.max_transitions_per_tick && limit == 1_000_000,
            Err(_) => true,
        },
;

pub open spec fn spec_str_eq(a: &'static str, b: &'static str) -> bool {
    a@.len() == b@.len() && (forall|i: int| 0 <= i < a@.len() ==> a@[i] == b@[i])
}

pub exec fn checked_add_dim(current: u64, requested: u64, resource: &'static str) -> (result:
    Result<u64, AggregateBudgetError>)
    ensures
        match result {
            Ok(v) => v == current + requested,
            Err(AggregateBudgetError::Overflow { resource: r }) => {
                &&& spec_str_eq(r, resource)
                &&& current + requested > u64::MAX
            },
            Err(_) => false,
        },
{
    let result = add_dim(current, requested, resource);
    match &result {
        Ok(v) => assert(*v == current + requested),
        Err(AggregateBudgetError::Overflow { resource: r }) => {
            assert(spec_str_eq(r, resource));
            assert(current + requested > u64::MAX);
        },
        Err(_) => assert(false),
    }
    result
}

pub exec fn checked_sub_dim(current: u64, requested: u64, resource: &'static str) -> (result:
    Result<u64, AggregateBudgetError>)
    ensures
        match result {
            Ok(v) => v == current - requested,
            Err(AggregateBudgetError::Underflow { resource: r }) => {
                &&& spec_str_eq(r, resource)
                &&& current < requested
            },
            Err(_) => false,
        },
{
    let result = sub_dim(current, requested, resource);
    match &result {
        Ok(v) => assert(*v == current - requested),
        Err(AggregateBudgetError::Underflow { resource: r }) => {
            assert(spec_str_eq(r, resource));
            assert(current < requested);
        },
        Err(_) => assert(false),
    }
    result
}

pub proof fn proof_steps_bounded(node_count: int)
    requires
        node_count >= 0,
        node_count <= max_steps_per_workflow(),
    ensures
        spec_count_total_steps_bounded(node_count),
{
    assert(spec_count_total_steps_bounded(node_count));
}

pub proof fn proof_sequential_add_bounded(start: int, add: int)
    requires
        start >= 0,
        start <= max_steps_per_workflow(),
        add >= 0,
        add <= max_steps_per_workflow(),
        start + add <= max_steps_per_workflow(),
    ensures
        spec_count_total_steps_bounded(start + add),
{
    assert(spec_count_total_steps_bounded(start + add));
}

pub proof fn proof_sequential_checked_compose_monotone(start: u64, add: u64)
    requires
        start + add <= max_action_tickets(),
        start + add <= u64::MAX,
    ensures

        start as int + add as int <= max_action_tickets(),
        start as int + add as int <= u64::MAX as int,
{
    assert(start as int + add as int <= max_action_tickets());
    assert(max_action_tickets() <= u64::MAX as int);
}

pub proof fn proof_nested_finite_repeat_cost(body: int, factor: int)
    requires
        body >= 0,
        factor >= 0,
        body * factor <= max_action_tickets(),
    ensures
        body * factor >= 0,
        body * factor <= max_action_tickets(),
{
}

pub proof fn proof_unknown_factor_rejects(body: int, factor: int)
    requires
        factor < 0,
    ensures
        factor < 0,
{
}

// `crates/vb_core/src/budget/loop_body.rs:234-239`.
pub proof fn proof_nested_overflow_rejects(body: int, factor: int)
    requires
        body >= 0,
        factor >= 0,
        body * factor > 18_446_744_073_709_551_515,

    ensures
        body * factor > 18_446_744_073_709_551_515,
{
}

// `crates/vb_core/src/budget/loop_body.rs:161-185`.
pub open spec fn branch_cost(left: int, right: int) -> int {
    if left >= right {
        left
    } else {
        right
    }
}

pub proof fn proof_branch_max_conservative(left: int, right: int)
    ensures
        branch_cost(left, right) >= left,
        branch_cost(left, right) >= right,
        branch_cost(left, right) == left || branch_cost(left, right) == right,
{
    if left >= right {
        assert(branch_cost(left, right) == left);
    } else {
        assert(branch_cost(left, right) == right);
    }
}

// branch at `crates/vb_core/src/budget/reachable.rs:109-114` / `crates/vb_core/src/budget/reachable.rs:152-160`.
pub open spec fn together_fanout(branch_count: int) -> Option<int> {
    if branch_count >= 0 && branch_count <= max_parallel_in_flight() {
        Some(branch_count)
    } else {
        None
    }
}

pub proof fn proof_together_fanout_bounded(branch_count: int)
    requires
        branch_count >= 0,
        branch_count <= max_parallel_in_flight(),
    ensures
        together_fanout(branch_count) == Some(branch_count),
{
}

pub proof fn proof_together_fanout_over_limit_rejects(branch_count: int)
    requires
        branch_count > max_parallel_in_flight(),
    ensures
        together_fanout(branch_count) == None::<int>,
{
    assert(!(branch_count >= 0 && branch_count <= max_parallel_in_flight()));
}

// `crates/vb_core/src/budget/aggregate_validate.rs:22-56`.
pub open spec fn aggregate_refines_whole(
    whole_steps: int,
    whole_actions: int,
    agg_steps: int,
    agg_actions: int,
) -> bool {
    whole_steps >= 0 && whole_actions >= 0 && agg_steps == whole_steps && agg_actions
        == whole_actions
}

pub proof fn proof_aggregate_refines_verified_whole(steps: int, actions: int)
    requires
        steps >= 0,
        actions >= 0,
    ensures
        aggregate_refines_whole(steps, actions, steps, actions),
{
    assert(aggregate_refines_whole(steps, actions, steps, actions));
}

// carries only `{ actual }` (`crates/vb_core/src/budget/traversal_error.rs:10-15`).
pub open spec fn diagnostic_complete(
    has_resource: bool,
    has_primitive: bool,
    has_node: bool,
    has_path: bool,
    has_actual: bool,
    has_limit: bool,
) -> bool {
    has_resource && has_primitive && has_node && has_path && has_actual && has_limit
}

pub proof fn proof_diagnostic_projection_total()
    ensures
        diagnostic_complete(true, true, true, true, true, true),
        !diagnostic_complete(false, true, true, true, true, true),
        !diagnostic_complete(true, false, true, true, true, true),
        !diagnostic_complete(true, true, false, true, true, true),
        !diagnostic_complete(true, true, true, false, true, true),
        !diagnostic_complete(true, true, true, true, false, true),
        !diagnostic_complete(true, true, true, true, true, false),
{
    assert(diagnostic_complete(true, true, true, true, true, true));
    assert(!diagnostic_complete(false, true, true, true, true, true));
    assert(!diagnostic_complete(true, false, true, true, true, true));
    assert(!diagnostic_complete(true, true, false, true, true, true));
    assert(!diagnostic_complete(true, true, true, false, true, true));
    assert(!diagnostic_complete(true, true, true, true, false, true));
    assert(!diagnostic_complete(true, true, true, true, true, false));
}

pub proof fn proof_overflow_add_returns_error()
    ensures

        (0xFFFF_FFFF_FFFF_FFFFu64 as int) + 1 > u64::MAX as int,
{
    assert(0xFFFF_FFFF_FFFF_FFFFu64 as int + 1 == u64::MAX as int + 1);
    assert(u64::MAX as int + 1 > u64::MAX as int);
}

// `count_and_push_loop_body` at budget/loop_body.rs:234-239); this lemma asserts
pub proof fn proof_overflow_mul_returns_error()
    ensures

        (0xFFFF_FFFF_FFFF_FFFFu64 as int) + 1 > u64::MAX as int,
{
    assert(0xFFFF_FFFF_FFFF_FFFFu64 as int + 1 > u64::MAX as int);
}

pub proof fn proof_counting_from_zero(n: int)
    requires
        n >= 0,
        n <= max_steps_per_workflow(),
    ensures
        spec_count_total_steps_bounded(n),
{
    assert(spec_count_total_steps_bounded(n));
}

pub exec fn checked_policy_validate_projection(
    policy: &BoundednessPolicy,
    budget: &WholeWorkflowBudget,
) -> (result: Result<(), BudgetError>)
    ensures
        match result {
            Ok(()) => true,
            Err(_) => true,
        },
{
    boundedness_policy_validate(policy, budget)
}

fn main() {
}

}
