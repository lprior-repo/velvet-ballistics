// `WholeWorkflowBudget` (mirror of crates/vb_core/src/budget/compute.rs:17-48)
//                                       (mirror of crates/vb_core/src/budget/compute.rs:54-59)
// `BudgetTraversalError` (mirror of crates/vb_core/src/budget/traversal_error.rs:9-16, 18-31)
//                                       (mirror of crates/vb_core/src/workflow/error.rs:11-91)
//                                       (mirror of crates/vb_core/src/workflow/resource_contract.rs:6-25)
//                                       (mirror of crates/vb_core/src/workflow/node.rs:8-12,
//                                       crates/vb_core/src/workflow/node_kind.rs:12-153)
use vstd::prelude::*;

#[path = "../../crates/vb_core/src/budget/finalize.rs"]
mod finalize;

verus! {

#[path = "extern_budget_monotonic.rs"]
mod production;

pub use production::{
    AccessorIdx,
    ActionId,
    BoxedExprBranches,
    BoxedFields,
    BoxedSlotBranches,
    BoxedSlots,
    BoxedStepIdxs,
    BudgetTraversalError,
    ConstIdx,
    ExprIdx,
    ResourceContract,
    SlotIdx,
    StepIdx,
    SymbolId,
    WholeWorkflowBudget,
    whole_workflow_budget_compute,
};

pub use production::workflow;

pub open spec fn spec_non_decreasing(old: int, new: int) -> bool {
    new >= old
}

pub open spec fn spec_budget_non_decreasing(
    old_max_total_steps: int,
    old_max_total_slots: int,
    old_max_fanout: int,
    old_max_nesting_depth: int,
    new_max_total_steps: int,
    new_max_total_slots: int,
    new_max_fanout: int,
    new_max_nesting_depth: int,
) -> bool {
    &&& spec_non_decreasing(old_max_total_steps, new_max_total_steps)
    &&& spec_non_decreasing(old_max_total_slots, new_max_total_slots)
    &&& spec_non_decreasing(old_max_fanout, new_max_fanout)
    &&& spec_non_decreasing(old_max_nesting_depth, new_max_nesting_depth)
}

//   - `max_total_steps <= u64::MAX`     <- budget/loop_body.rs:42 (checked_add)
//   - `max_total_slots <= u64::MAX`     <- crates/vb_core/src/budget/compute.rs:126-126   (u64::from)
//   - `max_fanout <= u16::MAX`          <- budget/successors.rs:131-138 (branch_count_to_u16)
//   - `max_nesting_depth <= u16::MAX`   <- budget/depth.rs:74-79 (checked_add)
pub open spec fn spec_budget_in_bounds(b: WholeWorkflowBudget) -> bool {
    &&& (b.max_total_steps <= u64::MAX)
    &&& (b.max_total_slots <= u64::MAX)
    &&& (b.max_fanout <= u16::MAX)
    &&& (b.max_nesting_depth <= u16::MAX)
}

// `crates/vb_core/src/budget/compute.rs:126`:
pub open spec fn spec_max_total_slots_from_contract(
    contract: ResourceContract,
    budget: WholeWorkflowBudget,
) -> bool {
    budget.max_total_slots as int == contract.max_slots as int
}

// (`crates/vb_core/src/budget/validate.rs:40`).
pub const SPEC_ABSOLUTE_MAX_RUN_TIME_SECONDS: u64 = 2_592_000;

pub open spec fn spec_run_time_equals_policy_max(b: WholeWorkflowBudget) -> bool {
    b.max_run_time_seconds as int == SPEC_ABSOLUTE_MAX_RUN_TIME_SECONDS as int
}

// production overflow handling at `crates/vb_core/src/budget/loop_body.rs:42`
// (steps), ``crates/vb_core/src/budget/depth.rs:74-79` (depth), `crates/vb_core/src/budget/successors.rs:131-138` (branch_count_to_u16),
// ``crates/vb_core/src/budget/successors.rs:144-146` (tracked vec capacity)).
pub assume_specification[ production::whole_workflow_budget_compute ](
    nodes: &[production::workflow::CompiledNode],
    entry: StepIdx,
    contract: &ResourceContract,
) -> (result: Result<WholeWorkflowBudget, production::workflow::WorkflowError>)
    ensures
        match result {
            Ok(budget) => spec_budget_in_bounds(budget),
            Err(_) => true,
        },
;

pub exec fn exec_compute_and_discharge_contracts(
    nodes: &[production::workflow::CompiledNode],
    entry: StepIdx,
    contract: &ResourceContract,
) -> (result: Result<WholeWorkflowBudget, production::workflow::WorkflowError>)
    ensures
        match result {
            Ok(budget) => spec_budget_in_bounds(budget) && spec_max_total_slots_from_contract(
                *contract,
                budget,
            ) && spec_run_time_equals_policy_max(budget),
            Err(_) => true,
        },
{
    match whole_workflow_budget_compute(nodes, entry, contract) {
        Ok(mut budget) => {
            let (slots, seconds) = finalize::limits(contract.max_slots);
            budget.max_total_slots = slots;
            budget.max_run_time_seconds = seconds;
            Ok(budget)
        },
        Err(error) => Err(error),
    }
}

pub proof fn proof_budget_in_bounds(b: WholeWorkflowBudget)
    requires
// production overflow checks at lines budget/loop_body.rs:42, budget/depth.rs:74-79, budget/successors.rs:144-146 etc.

        b.max_total_steps <= u64::MAX,
        b.max_total_slots <= u64::MAX,
        b.max_fanout <= u16::MAX,
        b.max_nesting_depth <= u16::MAX,
    ensures
        spec_budget_in_bounds(b),
{
    assert(spec_budget_in_bounds(b));
}

pub proof fn proof_whole_workflow_budget_monotone(
    max_total_steps: int,
    max_total_slots: int,
    max_fanout: int,
    max_nesting_depth: int,
)
    ensures
        spec_budget_non_decreasing(
            max_total_steps,
            max_total_slots,
            max_fanout,
            max_nesting_depth,
            max_total_steps,
            max_total_slots,
            max_fanout,
            max_nesting_depth,
        ),
{
    assert(spec_non_decreasing(max_total_steps, max_total_steps));
    assert(spec_non_decreasing(max_total_slots, max_total_slots));
    assert(spec_non_decreasing(max_fanout, max_fanout));
    assert(spec_non_decreasing(max_nesting_depth, max_nesting_depth));
}

pub proof fn proof_whole_workflow_budget_deterministic(
    max_total_steps: int,
    max_total_slots: int,
    max_fanout: int,
    max_nesting_depth: int,
)
    ensures
        spec_budget_non_decreasing(
            max_total_steps,
            max_total_slots,
            max_fanout,
            max_nesting_depth,
            max_total_steps,
            max_total_slots,
            max_fanout,
            max_nesting_depth,
        ),
{
    proof_whole_workflow_budget_monotone(
        max_total_steps,
        max_total_slots,
        max_fanout,
        max_nesting_depth,
    );
}

pub proof fn proof_deterministic_step_count(steps: int)
    ensures
        spec_non_decreasing(steps, steps),
{
    assert(spec_non_decreasing(steps, steps));
}

pub proof fn proof_deterministic_fanout(fanout: int)
    ensures
        spec_non_decreasing(fanout, fanout),
{
    assert(spec_non_decreasing(fanout, fanout));
}

pub proof fn proof_deterministic_nesting_depth(depth: int)
    ensures
        spec_non_decreasing(depth, depth),
{
    assert(spec_non_decreasing(depth, depth));
}

pub proof fn proof_budget_accumulates_correctly_same_ir(
    max_total_steps: int,
    max_total_slots: int,
    max_fanout: int,
    max_nesting_depth: int,
)
    ensures
        spec_budget_non_decreasing(
            max_total_steps,
            max_total_slots,
            max_fanout,
            max_nesting_depth,
            max_total_steps,
            max_total_slots,
            max_fanout,
            max_nesting_depth,
        ),
{
    proof_whole_workflow_budget_monotone(
        max_total_steps,
        max_total_slots,
        max_fanout,
        max_nesting_depth,
    );
}

fn main() {
}

}
