#[cfg(kani)]
mod kani_harnesses {
    use crate::budget::{
        AggregateBudgetError, AggregateResourceBudget, AggregateResourceCapacity,
        AggregateResourceUsage,
    };

    fn same_static_str(left: &'static str, right: &'static str) -> bool {
        left.len() == right.len() && core::ptr::eq(left.as_ptr(), right.as_ptr())
    }

    #[derive(Debug)]
    enum LocalError {
        Overflow { resource: &'static str },
        Underflow { resource: &'static str },
    }

    fn add_dim(current: u64, requested: u64, resource: &'static str) -> Result<u64, LocalError> {
        current
            .checked_add(requested)
            .ok_or(LocalError::Overflow { resource })
    }

    fn sub_dim(current: u64, requested: u64, resource: &'static str) -> Result<u64, LocalError> {
        current
            .checked_sub(requested)
            .ok_or(LocalError::Underflow { resource })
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
            Err(LocalError::Overflow { resource }) => kani::assert(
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
        kani::assert(result.unwrap() == a + b, "add result must equal a + b");
    }

    #[kani::proof]
    fn add_dim_one_plus_max_overflow() {
        let a = kani::any::<u64>();
        let b = kani::any::<u64>();
        kani::assume(a > 0);
        kani::assume(b > u64::MAX - a);
        let result = add_dim(a, b, "cpu");
        match result {
            Err(LocalError::Overflow { resource }) => kani::assert(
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
            Err(LocalError::Underflow { resource }) => kani::assert(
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
            result.unwrap() == current - requested,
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
        kani::assert(result.unwrap() == a + b, "add result must equal a + b");
    }

    #[kani::proof]
    fn sub_dim_non_underflow() {
        let current = kani::any::<u64>();
        let requested = kani::any::<u64>();
        kani::assume(current >= requested);
        let result = sub_dim(current, requested, "net");
        kani::assert(result.is_ok(), "bounded sub must return Ok");
        kani::assert(
            result.unwrap() == current - requested,
            "sub result must equal current - requested",
        );
    }

    #[kani::proof]
    fn aggregate_usage_try_add_budget_no_overflow_symbolic() {
        let usage = kani::any::<AggregateResourceUsage>();
        let budget = kani::any::<AggregateResourceBudget>();

        kani::assume(usage.max_steps_executable <= u64::MAX / 2);
        kani::assume(u64::from(budget.max_steps_executable) <= u64::MAX / 2);
        kani::assume(usage.max_action_tickets <= u64::MAX / 2);
        kani::assume(u64::from(budget.max_action_tickets) <= u64::MAX / 2);
        kani::assume(usage.max_parallel_in_flight <= u64::MAX / 2);
        kani::assume(u64::from(budget.max_parallel_in_flight) <= u64::MAX / 2);
        kani::assume(usage.max_gather_pages <= u64::MAX / 2);
        kani::assume(u64::from(budget.max_gather_pages) <= u64::MAX / 2);
        kani::assume(usage.max_gather_items <= u64::MAX / 2);
        kani::assume(u64::from(budget.max_gather_items) <= u64::MAX / 2);
        kani::assume(usage.max_result_bytes <= u64::MAX / 2);
        kani::assume(u64::from(budget.max_result_bytes) <= u64::MAX / 2);
        kani::assume(usage.max_total_slots_written <= u64::MAX / 2);
        kani::assume(u64::from(budget.max_total_slots_written) <= u64::MAX / 2);
        kani::assume(usage.max_active_runs <= u64::MAX / 2);
        kani::assume(usage.max_queue_depth <= u64::MAX / 2);
        kani::assume(u64::from(budget.max_queue_depth) <= u64::MAX / 2);
        kani::assume(usage.max_journal_batch_bytes <= u64::MAX / 2);
        kani::assume(u64::from(budget.max_journal_batch_bytes) <= u64::MAX / 2);
        kani::assume(usage.max_step_budget_per_tick <= u64::MAX / 2);
        kani::assume(budget.max_step_budget_per_tick <= u64::MAX / 2);
        kani::assume(usage.max_transitions_per_tick <= u64::MAX / 2);
        kani::assume(u64::from(budget.max_transitions_per_tick) <= u64::MAX / 2);

        let result = usage.try_add_budget(&budget);
        kani::assert(result.is_ok(), "bounded try_add_budget returns Ok");

        let next = result.unwrap();
        kani::assert(
            next.max_steps_executable
                == usage.max_steps_executable + u64::from(budget.max_steps_executable),
            "max_steps_executable sum matches",
        );
        kani::assert(
            next.max_action_tickets
                == usage.max_action_tickets + u64::from(budget.max_action_tickets),
            "max_action_tickets sum matches",
        );
        kani::assert(
            next.max_parallel_in_flight
                == usage.max_parallel_in_flight + u64::from(budget.max_parallel_in_flight),
            "max_parallel_in_flight sum matches",
        );
        kani::assert(
            next.max_gather_pages == usage.max_gather_pages + u64::from(budget.max_gather_pages),
            "max_gather_pages sum matches",
        );
        kani::assert(
            next.max_gather_items == usage.max_gather_items + u64::from(budget.max_gather_items),
            "max_gather_items sum matches",
        );
        kani::assert(
            next.max_result_bytes == usage.max_result_bytes + u64::from(budget.max_result_bytes),
            "max_result_bytes sum matches",
        );
        kani::assert(
            next.max_total_slots_written
                == usage.max_total_slots_written + u64::from(budget.max_total_slots_written),
            "max_total_slots_written sum matches",
        );
        kani::assert(
            next.max_active_runs == usage.max_active_runs + 1,
            "max_active_runs increments by one",
        );
        kani::assert(
            next.max_queue_depth == usage.max_queue_depth + u64::from(budget.max_queue_depth),
            "max_queue_depth sum matches",
        );
        kani::assert(
            next.max_journal_batch_bytes
                == usage.max_journal_batch_bytes + u64::from(budget.max_journal_batch_bytes),
            "max_journal_batch_bytes sum matches",
        );
        kani::assert(
            next.max_step_budget_per_tick
                == usage.max_step_budget_per_tick + budget.max_step_budget_per_tick,
            "max_step_budget_per_tick sum matches",
        );
        kani::assert(
            next.max_transitions_per_tick
                == usage.max_transitions_per_tick + u64::from(budget.max_transitions_per_tick),
            "max_transitions_per_tick sum matches",
        );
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
