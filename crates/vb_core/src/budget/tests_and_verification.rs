#[cfg(kani)]
mod kani_harnesses {
    use crate::budget::{
        AggregateBudgetError, AggregateResourceBudget, AggregateResourceCapacity,
        AggregateResourceUsage, add_dim, sub_dim,
    };

    impl super::super::WholeWorkflowBudget {
        // Full traversal can succeed even if the small graph constructor stops
        // recognizing a focused kind. Check eligibility independently of success.
        pub(crate) fn assert_small_graph_eligible(nodes: &[crate::workflow::CompiledNode]) {
            assert!(
                super::super::small_linear::SmallLinearGraph::new(nodes).is_some(),
                "focused nonempty graph must qualify for the small linear route"
            );
        }
    }

    fn same_static_str(left: &'static str, right: &'static str) -> bool {
        left.len() == right.len() && core::ptr::eq(left.as_ptr(), right.as_ptr())
    }

    #[kani::proof]
    fn add_dim_no_panic() {
        let current: u64 = kani::any();
        let requested: u64 = kani::any();
        kani::assume(current <= u64::MAX / 2);
        kani::assume(requested <= u64::MAX / 2);
        let result = add_dim(current, requested, "cpu");
        assert!(result.is_ok());
    }

    #[kani::proof]
    fn sub_dim_no_panic() {
        let current: u64 = kani::any();
        let requested: u64 = kani::any();
        kani::assume(requested <= current);
        let result = sub_dim(current, requested, "disk");
        assert!(result.is_ok());
    }

    #[kani::proof]
    fn add_dim_max_plus_max_overflow() {
        let a = kani::any::<u64>();
        let b = kani::any::<u64>();
        kani::assume(a > u64::MAX / 2);
        kani::assume(b > u64::MAX / 2);
        let result = add_dim(a, b, "cpu");
        match result {
            Err(AggregateBudgetError::Overflow { resource }) => kani::assert(
                same_static_str(resource, "cpu"),
                "overflow resource identifies cpu",
            ),
            Ok(_) => kani::assert(false, "overflowing add must return Err"),
            Err(_) => kani::assert(false, "only Overflow valid here"),
        }
    }

    #[kani::proof]
    fn add_dim_zero_plus_zero() {
        let a = kani::any::<u64>();
        let b = kani::any::<u64>();
        kani::assume(a <= u64::MAX / 2);
        kani::assume(b <= u64::MAX / 2);
        let result = add_dim(a, b, "cpu");
        kani::assert(result.is_ok(), "bounded add must return Ok");
        kani::assert(
            matches!(result, Ok(value) if value == a + b),
            "add result must equal a + b",
        );
    }

    #[kani::proof]
    fn add_dim_one_plus_max_overflow() {
        let a = kani::any::<u64>();
        let b = kani::any::<u64>();
        kani::assume(a > 0);
        kani::assume(b > u64::MAX - a);
        let result = add_dim(a, b, "cpu");
        match result {
            Err(AggregateBudgetError::Overflow { resource }) => kani::assert(
                same_static_str(resource, "cpu"),
                "overflow resource identifies cpu",
            ),
            Ok(_) => kani::assert(false, "overflowing add must return Err"),
            Err(_) => kani::assert(false, "only Overflow valid here"),
        }
    }

    #[kani::proof]
    fn sub_dim_zero_minus_one_underflow() {
        let current = kani::any::<u64>();
        let requested = kani::any::<u64>();
        kani::assume(current < requested);
        let result = sub_dim(current, requested, "disk");
        match result {
            Err(AggregateBudgetError::Underflow { resource }) => kani::assert(
                same_static_str(resource, "disk"),
                "underflow resource identifies disk",
            ),
            Ok(_) => kani::assert(false, "underflowing sub must return Err"),
            Err(_) => kani::assert(false, "only Underflow valid here"),
        }
    }

    #[kani::proof]
    fn sub_dim_hundred_minus_fifty() {
        let current = kani::any::<u64>();
        let requested = kani::any::<u64>();
        kani::assume(current >= requested);
        let result = sub_dim(current, requested, "disk");
        kani::assert(result.is_ok(), "bounded sub must return Ok");
        kani::assert(
            matches!(result, Ok(value) if value == current - requested),
            "sub result must equal current - requested",
        );
    }

    #[kani::proof]
    fn add_dim_non_overflow() {
        let a = kani::any::<u64>();
        let b = kani::any::<u64>();
        kani::assume(a <= u64::MAX / 2);
        kani::assume(b <= u64::MAX / 2);
        let result = add_dim(a, b, "mem");
        kani::assert(result.is_ok(), "bounded add must return Ok");
        kani::assert(
            matches!(result, Ok(value) if value == a + b),
            "add result must equal a + b",
        );
    }

    #[kani::proof]
    fn sub_dim_non_underflow() {
        let current = kani::any::<u64>();
        let requested = kani::any::<u64>();
        kani::assume(current >= requested);
        let result = sub_dim(current, requested, "net");
        kani::assert(result.is_ok(), "bounded sub must return Ok");
        kani::assert(
            matches!(result, Ok(value) if value == current - requested),
            "sub result must equal current - requested",
        );
    }

    #[kani::proof]
    fn aggregate_usage_try_add_budget_no_overflow_symbolic() {
        let usage = kani::any::<AggregateResourceUsage>();
        let budget = kani::any::<AggregateResourceBudget>();

        // Check each mathematical sum in a wider type. An overflow in any
        // dimension invalidates the entire reservation.
        let result = usage.try_add_budget(&budget);
        let mut fits = true;
        macro_rules! dimension {
            ($field:ident, $increment:expr) => {{
                let sum = u128::from(usage.$field) + u128::from($increment);
                fits &= sum <= u128::from(u64::MAX);
                if let Ok(next) = &result {
                    assert_eq!(u128::from(next.$field), sum);
                }
            }};
        }
        dimension!(max_steps_executable, budget.max_steps_executable);
        dimension!(max_action_tickets, budget.max_action_tickets);
        dimension!(max_parallel_in_flight, budget.max_parallel_in_flight);
        dimension!(max_gather_pages, budget.max_gather_pages);
        dimension!(max_gather_items, budget.max_gather_items);
        dimension!(max_result_bytes, budget.max_result_bytes);
        dimension!(max_total_slots_written, budget.max_total_slots_written);
        dimension!(max_timer_entries, budget.max_timer_entries);
        dimension!(max_trace_events, budget.max_trace_events);
        dimension!(max_active_runs, 1u64);
        dimension!(max_queue_depth, budget.max_queue_depth);
        dimension!(max_journal_batch_bytes, budget.max_journal_batch_bytes);
        dimension!(max_ipc_payload_bytes, budget.max_ipc_payload_bytes);
        dimension!(max_blob_bytes, budget.max_blob_bytes);
        dimension!(max_input_bytes, budget.max_input_bytes);
        dimension!(max_step_budget_per_tick, budget.max_step_budget_per_tick);
        dimension!(max_transitions_per_tick, budget.max_transitions_per_tick);
        dimension!(max_open_gates, budget.max_open_gates);
        dimension!(max_signal_subscriptions, budget.max_signal_subscriptions);
        dimension!(max_incident_emissions, budget.max_incident_emissions);
        dimension!(max_transitions, budget.max_transitions);
        dimension!(max_journal_bytes_total, budget.max_journal_bytes_total);
        dimension!(max_value_store_entries, budget.max_value_store_entries);
        dimension!(max_cost_units, budget.max_cost_units);
        assert_eq!(result.is_ok(), fits);
    }

    #[kani::proof]
    fn aggregate_usage_try_add_budget_overflow_symbolic() {
        let mut usage = kani::any::<AggregateResourceUsage>();
        let budget = kani::any::<AggregateResourceBudget>();

        usage.max_steps_executable = u64::MAX;
        kani::assume(budget.max_steps_executable > 0);

        let result = usage.try_add_budget(&budget);
        kani::assert(result.is_err(), "try_add_budget must reject overflow");

        match &result {
            Err(AggregateBudgetError::Overflow { resource }) => {
                kani::assert(
                    same_static_str(resource, "max_steps_executable"),
                    "overflow resource identifies max_steps_executable",
                );
            }
            Ok(_) => kani::assert(false, "overflow must return Err"),
            Err(_) => kani::assert(false, "only Overflow valid here"),
        }
    }

    #[kani::proof]
    fn aggregate_usage_fits_within_rejects_over_capacity_fields() {
        let usage = kani::any::<AggregateResourceUsage>();
        let capacity = kani::any::<AggregateResourceCapacity>();

        kani::assume(usage.max_steps_executable > capacity.max_steps_executable);

        let result = usage.fits_within(&capacity);
        kani::assert(result.is_err(), "fits_within must reject over-capacity");

        match &result {
            Err(AggregateBudgetError::CapacityExceeded {
                resource,
                requested,
                available,
            }) => {
                kani::assert(
                    same_static_str(resource, "max_steps_executable"),
                    "capacity resource identifies max_steps_executable",
                );
                kani::assert(
                    *requested == usage.max_steps_executable,
                    "capacity requested value matches usage",
                );
                kani::assert(
                    *available == capacity.max_steps_executable,
                    "capacity available value matches capacity",
                );
            }
            Ok(()) => kani::assert(false, "over-capacity must return Err"),
            Err(_) => kani::assert(false, "only CapacityExceeded valid here"),
        }
        core::mem::forget(result);
    }
}

#[cfg(kani)]
#[path = "kani_overflow.rs"]
mod kani_overflow;
