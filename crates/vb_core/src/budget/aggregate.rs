#![forbid(unsafe_code)]

use crate::ids::{RunId, TenantId};
#[cfg(not(kani))]
use crate::workflow::WorkflowError;
use thiserror::Error;

mod release;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AggregateResourceBudget {
    pub max_steps_executable: u32,
    pub max_action_tickets: u32,
    pub max_parallel_in_flight: u16,
    pub max_retries_per_action: u16,
    pub max_gather_pages: u32,
    pub max_gather_items: u32,
    pub max_for_each_iterations: u32,
    pub max_together_branches: u16,
    pub max_repeat_attempts: u16,
    pub max_run_time_seconds: u64,
    pub max_result_bytes: u32,
    pub max_total_slots_written: u32,
    pub max_timer_entries: u32,
    pub max_trace_events: u64,
    pub max_queue_depth: u32,
    pub max_journal_batch_bytes: u32,
    pub max_ipc_payload_bytes: u32,
    pub max_blob_bytes: u64,
    pub max_input_bytes: u32,
    pub max_step_budget_per_tick: u64,
    pub max_transitions_per_tick: u64,
    pub max_open_gates: u32,
    pub max_signal_subscriptions: u32,
    pub max_incident_emissions: u64,
    pub max_transitions: u64,
    pub max_journal_bytes_total: u64,
    pub max_value_store_entries: u64,
    pub max_cost_units: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AggregateResourceCapacity {
    pub max_steps_executable: u64,
    pub max_action_tickets: u64,
    pub max_parallel_in_flight: u32,
    pub max_gather_pages: u64,
    pub max_gather_items: u64,
    pub max_result_bytes: u64,
    pub max_total_slots_written: u64,
    pub max_timer_entries: u64,
    pub max_trace_events: u64,
    pub max_active_runs: u64,
    pub max_queue_depth: u64,
    pub max_journal_batch_bytes: u64,
    pub max_ipc_payload_bytes: u64,
    pub max_blob_bytes: u64,
    pub max_input_bytes: u64,
    pub max_step_budget_per_tick: u64,
    pub max_transitions_per_tick: u64,
    pub max_open_gates: u64,
    pub max_signal_subscriptions: u64,
    pub max_incident_emissions: u64,
    pub max_transitions: u64,
    pub max_journal_bytes_total: u64,
    pub max_value_store_entries: u64,
    pub max_cost_units: u64,
    pub tenant_quota_cost_units: u64,
    pub global_quota_cost_units: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AggregateResourceUsage {
    pub max_steps_executable: u64,
    pub max_action_tickets: u64,
    pub max_parallel_in_flight: u64,
    pub max_gather_pages: u64,
    pub max_gather_items: u64,
    pub max_result_bytes: u64,
    pub max_total_slots_written: u64,
    pub max_timer_entries: u64,
    pub max_trace_events: u64,
    pub max_active_runs: u64,
    pub max_queue_depth: u64,
    pub max_journal_batch_bytes: u64,
    pub max_ipc_payload_bytes: u64,
    pub max_blob_bytes: u64,
    pub max_input_bytes: u64,
    pub max_step_budget_per_tick: u64,
    pub max_transitions_per_tick: u64,
    pub max_open_gates: u64,
    pub max_signal_subscriptions: u64,
    pub max_incident_emissions: u64,
    pub max_transitions: u64,
    pub max_journal_bytes_total: u64,
    pub max_value_store_entries: u64,
    pub max_cost_units: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShardUsageSnapshot {
    pub aggregate: AggregateResourceUsage,
    tenant_costs: Box<[(TenantId, u64)]>,
}

impl ShardUsageSnapshot {
    pub fn tenant_cost_usage(&self, tenant: TenantId) -> Result<u64, AggregateBudgetError> {
        let mut total = 0u64;
        for (entry_tenant, cost) in self.tenant_costs.iter() {
            if *entry_tenant == tenant {
                total = total
                    .checked_add(*cost)
                    .ok_or(AggregateBudgetError::Overflow {
                        resource: "tenant_quota_cost_units",
                    })?;
            }
        }
        Ok(total)
    }

    #[must_use]
    pub fn tenant_entries(&self) -> &[(TenantId, u64)] {
        &self.tenant_costs
    }

    pub fn record_tenant_cost(
        &mut self,
        tenant: TenantId,
        cost: u64,
    ) -> Result<(), AggregateBudgetError> {
        let mut entries: Vec<(TenantId, u64)> = self.tenant_costs.to_vec();
        for entry in entries.iter_mut() {
            if entry.0 == tenant {
                entry.1 = entry
                    .1
                    .checked_add(cost)
                    .ok_or(AggregateBudgetError::Overflow {
                        resource: "tenant_quota_cost_units",
                    })?;
                self.tenant_costs = entries.into_boxed_slice();
                return Ok(());
            }
        }
        entries.push((tenant, cost));
        self.tenant_costs = entries.into_boxed_slice();
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AggregateReservation {
    pub run: RunId,
    pub requested: AggregateResourceBudget,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum AggregateBudgetError {
    #[cfg(not(kani))]
    #[error("workflow budget error: {0}")]
    WorkflowBudget(#[source] WorkflowError),
    #[cfg(kani)]
    #[error("workflow budget error")]
    WorkflowBudget,
    #[error("policy exceeded: {resource} {actual} > {limit}")]
    PolicyExceeded {
        resource: &'static str,
        actual: u64,
        limit: u64,
    },
    #[error("capacity exceeded: {resource} requested {requested}, available {available}")]
    CapacityExceeded {
        resource: &'static str,
        requested: u64,
        available: u64,
    },
    #[error("overflow: {resource}")]
    Overflow { resource: &'static str },
    #[error("underflow: {resource}")]
    Underflow { resource: &'static str },
    #[error("invalid capacity: {resource}")]
    InvalidCapacity { resource: &'static str },
    #[error("reservation not found: run {run:?}")]
    ReservationNotFound { run: RunId },
    #[error("step ceiling exceeded: {requested} > {limit}")]
    StepCeilingExceeded { requested: u64, limit: u64 },
    #[error("per-tick ceiling exceeded: {requested} > {limit}")]
    PerTickCeilingExceeded { requested: u64, limit: u64 },
}

#[cfg(kani)]
impl Drop for AggregateBudgetError {
    fn drop(&mut self) {}
}
