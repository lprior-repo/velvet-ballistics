use crate::budget::{
    AggregateBudgetError, AggregateResourceUsage, BudgetTraversalError,
    compute::derive_budget_dimensions,
};
use crate::workflow::ResourceContract;

fn contract(retries: u16) -> ResourceContract {
    ResourceContract {
        max_retry_attempts: retries,
        max_journal_batch_bytes: 0,
        max_slots: 0,
        max_constants: 0,
        ..ResourceContract::DEFAULT
    }
}

#[kani::proof]
fn kani_nested_mul_overflow_u64_max() {
    let count = kani::any::<u64>() | (1u64 << 63);
    assert!(matches!(
        derive_budget_dimensions(count, 0, &contract(1)),
        Err(BudgetTraversalError::StepCountOverflow { actual: u64::MAX })
    ));
}

#[kani::proof]
fn kani_nested_mul_max_times_two_overflow() {
    assert!(matches!(
        derive_budget_dimensions(u64::MAX, 0, &contract(1)),
        Err(BudgetTraversalError::StepCountOverflow { actual: u64::MAX })
    ));
}

#[kani::proof]
fn kani_total_plus_product_overflow() {
    let mut limits = contract(0);
    limits.max_slots = 2;
    assert!(matches!(
        derive_budget_dimensions(u64::MAX - 1, 0, &limits),
        Err(BudgetTraversalError::StepCountOverflow { actual: u64::MAX })
    ));
}

#[kani::proof]
fn kani_nested_mul_no_overflow_small_values() {
    let steps = u64::from(kani::any::<u32>());
    let retries: u16 = kani::any();
    let result = derive_budget_dimensions(steps, 0, &contract(retries));
    assert!(matches!(result, Ok(d) if d.max_transitions == steps * (u64::from(retries) + 1)));
}

#[kani::proof]
// The error label is exactly 20 bytes. Allow one further memcmp exit check.
#[kani::unwind(21)]
fn kani_aggregate_add_budget_overflow() {
    let usage = AggregateResourceUsage {
        max_steps_executable: u64::MAX,
        ..AggregateResourceUsage::default()
    };
    let mut budget: crate::budget::AggregateResourceBudget = kani::any();
    budget.max_steps_executable = 1;
    assert!(matches!(
        usage.try_add_budget(&budget),
        Err(AggregateBudgetError::Overflow {
            resource: "max_steps_executable"
        })
    ));
}

#[kani::proof]
// The error label is exactly 20 bytes. Allow one further memcmp exit check.
#[kani::unwind(21)]
fn kani_aggregate_sub_budget_underflow() {
    let usage = AggregateResourceUsage {
        max_steps_executable: 5,
        ..AggregateResourceUsage::default()
    };
    let mut budget: crate::budget::AggregateResourceBudget = kani::any();
    budget.max_steps_executable = 10;
    assert!(matches!(
        usage.try_subtract_budget(&budget),
        Err(AggregateBudgetError::Underflow {
            resource: "max_steps_executable"
        })
    ));
}
