#![forbid(unsafe_code)]

//! Exercise every additive dimension independently. A reservation also consumes
//! one active-run slot, even when the budget has no other charges.

use vb_core::{
    AggregateBudgetError as Error, AggregateResourceBudget as Budget,
    AggregateResourceCapacity as Capacity, AggregateResourceUsage as Usage,
};

#[path = "aggregate_usage_dimensions/reserve_pair.rs"]
mod reserve_pair;

fn check_limit(usage: &Usage, resource: &'static str, exact: &Capacity, short: &Capacity) {
    assert_eq!(usage.fits_within(exact), Ok(()));
    assert_eq!(
        usage.fits_within(short),
        Err(Error::CapacityExceeded {
            resource,
            requested: 5,
            available: 4,
        })
    );
}

// The exhaustive literals make new dimensions a compile-time decision. The
// tenant quota belongs to the shared ledger and must not constrain local cost.
macro_rules! dimensions {
    ($($field:ident),+ $(,)?) => {
        const ZERO: Budget = Budget {
            $($field: 0,)+
            max_retries_per_action: 0,
            max_for_each_iterations: 0,
            max_together_branches: 0,
            max_repeat_attempts: 0,
            max_run_time_seconds: 0,
        };
        const ROOM: Capacity = Capacity {
            $($field: 6,)+
            max_active_runs: 6,
            global_quota_cost_units: 6,
            tenant_quota_cost_units: 0,
        };

        $(
            #[test]
            fn $field() {
                let resource = stringify!($field);
                let budget = Budget { $field: 3, ..ZERO };
                let before = Usage { $field: 2, max_active_runs: 1, ..Usage::default() };
                let after = Usage { $field: 5, max_active_runs: 2, ..Usage::default() };
                assert_eq!(before.try_add_budget(&budget), Ok(after));
                assert_eq!(after.try_subtract_budget(&budget), Ok(before));
                assert_eq!(before.try_subtract_budget(&budget), Err(Error::Underflow { resource }));
                let full = Usage { $field: u64::MAX, ..before };
                assert_eq!(full.try_add_budget(&budget), Err(Error::Overflow { resource }));
                check_limit(
                    &after,
                    resource,
                    &Capacity { $field: 5, ..ROOM },
                    &Capacity { $field: 4, ..ROOM },
                );
            }
        )+
    };
}

dimensions!(
    max_steps_executable,
    max_action_tickets,
    max_parallel_in_flight,
    max_gather_pages,
    max_gather_items,
    max_result_bytes,
    max_total_slots_written,
    max_timer_entries,
    max_trace_events,
    max_queue_depth,
    max_journal_batch_bytes,
    max_ipc_payload_bytes,
    max_blob_bytes,
    max_input_bytes,
    max_step_budget_per_tick,
    max_transitions_per_tick,
    max_open_gates,
    max_signal_subscriptions,
    max_incident_emissions,
    max_transitions,
    max_journal_bytes_total,
    max_value_store_entries,
    max_cost_units,
);

#[test]
fn max_active_runs() {
    let resource = "max_active_runs";
    let before = Usage {
        max_active_runs: 4,
        ..Usage::default()
    };
    let after = Usage {
        max_active_runs: 5,
        ..before
    };
    assert_eq!(before.try_add_budget(&ZERO), Ok(after));
    assert_eq!(after.try_subtract_budget(&ZERO), Ok(before));
    assert_eq!(
        Usage::default().try_subtract_budget(&ZERO),
        Err(Error::Underflow { resource })
    );
    let full = Usage {
        max_active_runs: u64::MAX,
        ..before
    };
    assert_eq!(
        full.try_add_budget(&ZERO),
        Err(Error::Overflow { resource })
    );
    check_limit(
        &after,
        resource,
        &Capacity {
            max_active_runs: 5,
            ..ROOM
        },
        &Capacity {
            max_active_runs: 4,
            ..ROOM
        },
    );
}

#[test]
fn global_quota_cost_units() {
    check_limit(
        &Usage {
            max_cost_units: 5,
            ..Usage::default()
        },
        "global_quota_cost_units",
        &Capacity {
            global_quota_cost_units: 5,
            ..ROOM
        },
        &Capacity {
            global_quota_cost_units: 4,
            ..ROOM
        },
    );
}
