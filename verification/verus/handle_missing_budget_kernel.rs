#[path = "../../crates/vb_runtime/src/shard/handle_missing_budget_kernel.rs"]
mod handle_missing_budget_kernel;

use vstd::prelude::*;

verus! {

fn missing_capacity_is_allowed(has_capacity: bool) -> (out: bool)
    ensures out == !has_capacity,
{
    handle_missing_budget_kernel::handle_missing_budget(has_capacity)
}

fn configured_capacity_is_rejected() -> (out: bool)
    ensures !out,
{
    handle_missing_budget_kernel::handle_missing_budget(true)
}

}
